// filepath: src-tauri/src/compare_v1/commands.rs
//! PURPOSE: Tauri commands for the file compare engine (compare_v1).
//! CRITICAL:
//! 1) Tauri matches arguments by the camelCase Rust parameter name: `request`, `opId`,
//!    `suggestedPath`, `extension`. A snake_case key is dropped silently.
//! 2) Reading and diffing run on the blocking pool. `opId` registers the call with the
//!    cooperative cancel registry (src-tauri/src/cancel.rs).

use std::fs;
use std::io::Read;
use std::path::Path;

use tauri::Window;

use super::diff::{diff_texts, filters_active};
use super::types::{DiffError, DiffOptions, DiffRequest, DiffResult, SideInput, SideText};
use super::utils;
use crate::cancel::{is_canceled, OpHandle};
use crate::commands::document_text::{self, ExtractionError, ExtractionMode};

pub(crate) const MAX_DOCUMENT_FILE_BYTES: u64 = 32 * 1024 * 1024;

#[tauri::command]
pub async fn compare_text(request: DiffRequest, op_id: Option<String>) -> Result<DiffResult, DiffError> {
    let request_id = op_id.unwrap_or_else(|| uuid::Uuid::new_v4().to_string());
    let handle = crate::cancel::register_op(&request_id);
    let task_handle = handle.clone();
    let task = tauri::async_runtime::spawn_blocking(move || run(&request, &task_handle));
    let result = task.await;
    crate::cancel::cleanup_op(&request_id);
    match result {
        Ok(result) => result,
        Err(join) => Err(DiffError::new("internal", "left", format!("task join error: {join}"))),
    }
}

/// mtime and size of a file now, to compare with the stamp `compare_text` returned.
#[tauri::command]
pub async fn compare_stamp(path: String, op_id: Option<String>) -> Result<String, DiffError> {
    let _ = op_id;
    utils::file_stamp(&path).ok_or_else(|| DiffError::new("missing", "left", path))
}

#[derive(serde::Deserialize)]
pub struct FilePickerFilter {
    name: String,
    extensions: Vec<String>,
}

/// Native picker with an optional file-type filter. Cancel is `Ok(None)`.
#[tauri::command]
pub fn compare_pick_file(
    window: Window,
    suggested_path: Option<String>,
    extension: Option<String>,
    filter: Option<FilePickerFilter>,
) -> Result<Option<String>, String> {
    let mut dialog = rfd::FileDialog::new();
    let extension = extension
        .as_deref()
        .map(str::trim)
        .filter(|ext| !ext.is_empty())
        .map(|ext| ext.trim_start_matches('.').to_ascii_lowercase());
    if let Some(filter) = filter.filter(|filter| !filter.extensions.is_empty()) {
        dialog = dialog.add_filter(filter.name, &filter.extensions);
    } else if let Some(ext) = &extension {
        dialog = dialog.add_filter(format!("{ext} files"), &[ext.as_str()]);
    }
    dialog = dialog.set_parent(&window);
    dialog = crate::commands::basic::seed_file_dialog_from_suggested_path(dialog, suggested_path);

    Ok(dialog
        .pick_file()
        .map(|path| path.to_string_lossy().to_string()))
}

fn run(request: &DiffRequest, handle: &OpHandle) -> Result<DiffResult, DiffError> {
    if is_canceled(handle) {
        return Err(DiffError::canceled());
    }
    let left = load("left", &request.left, &request.options, handle)?;
    if is_canceled(handle) {
        return Err(DiffError::canceled());
    }
    let right = load("right", &request.right, &request.options, handle)?;
    if request.left.text.is_none()
        && request.right.text.is_none()
        && same_file(&request.left.path, &request.right.path)
    {
        return Err(DiffError::new("same_file", "right", "both sides are the same file"));
    }

    let outcome = diff_texts(&left.text, &right.text, &request.options, handle)?;
    Ok(DiffResult {
        left,
        right,
        hunks: outcome.hunks,
        stats: outcome.stats,
        identical: outcome.identical,
        equal: outcome.equal,
        filters_active: filters_active(&request.options),
    })
}

fn load(side: &str, input: &SideInput, opts: &DiffOptions, handle: &OpHandle) -> Result<SideText, DiffError> {
    if filesup_office::document_lock::artifact(Path::new(&input.path)) {
        return Err(DiffError::new("unreadable", side, "Temporary or lock file"));
    }
    let document = matches!(document_text::extension(Path::new(&input.path)).as_str(), "pdf" | "docx" | "odt");
    let too_large = if document { "document_too_large" } else { "too_large" };
    let (text, encoding, size, stamp) = match &input.text {
        // A cached comparison or an unsaved draft can supply its text directly.
        Some(text) => (
            text.clone(),
            "utf-8",
            text.len() as u64,
            utils::file_stamp(&input.path).unwrap_or_default(),
        ),
        None if document => {
            let (bytes, stamp) = read_file(side, &input.path, MAX_DOCUMENT_FILE_BYTES, too_large)?;
            let size = bytes.len() as u64;
            let text = document_text::extract_text(Path::new(&input.path), bytes, handle, ExtractionMode::Compare)
                .map_err(|error| match error {
                    ExtractionError::Unreadable(message) => DiffError::new("unreadable", side, message),
                    ExtractionError::TooLarge => DiffError::new(too_large, side, "extracted text exceeds the size limit"),
                    ExtractionError::NoText => DiffError::new("no_text", side, "no extractable text"),
                    ExtractionError::Canceled => DiffError::canceled(),
                })?;
            (text, "utf-8", size, stamp)
        }
        None => {
            let (bytes, stamp) = read_file(side, &input.path, opts.max_file_bytes, too_large)?;
            let (text, encoding) = utils::decode(&bytes, side)?;
            (text, encoding, bytes.len() as u64, stamp)
        }
    };
    let lines = utils::split_lines(&text);
    if lines.len() > utils::MAX_LINES {
        return Err(DiffError::new(
            too_large,
            side,
            format!("{} lines, the limit is {}", lines.len(), utils::MAX_LINES),
        ));
    }
    let final_newline = text.ends_with('\n');
    let line_ending = utils::line_ending(&lines).to_string();
    let line_count = lines.len();
    Ok(SideText {
        path: input.path.clone(),
        text,
        line_count,
        encoding: encoding.to_string(),
        line_ending,
        final_newline,
        size,
        stamp,
    })
}

fn read_file(side: &str, path: &str, limit: u64, too_large: &str) -> Result<(Vec<u8>, String), DiffError> {
    let file = fs::File::open(path).map_err(|e| {
        if e.kind() == std::io::ErrorKind::NotFound {
            DiffError::new("missing", side, path)
        } else {
            DiffError::new("unreadable", side, e.to_string())
        }
    })?;
    let meta = file.metadata().map_err(|e| DiffError::new("unreadable", side, e.to_string()))?;
    if !meta.is_file() {
        return Err(DiffError::new("unreadable", side, "not a regular file"));
    }
    if meta.len() > limit {
        return Err(DiffError::new(too_large, side, format!("{} bytes", meta.len())));
    }
    let mut bytes = Vec::new();
    let stamp = utils::metadata_stamp(&meta);
    (&file).take(limit.saturating_add(1)).read_to_end(&mut bytes)
        .map_err(|e| DiffError::new("unreadable", side, e.to_string()))?;
    let size = bytes.len() as u64;
    if size > limit {
        return Err(DiffError::new(too_large, side, format!("{size} bytes")));
    }
    if utils::file_stamp(path).as_deref() != Some(stamp.as_str()) {
        return Err(DiffError::new("changed_on_disk", side, path));
    }
    Ok((bytes, stamp))
}

pub(super) fn same_file(left: &str, right: &str) -> bool {
    match (fs::canonicalize(left), fs::canonicalize(right)) {
        (Ok(left), Ok(right)) => left == right,
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn request(left: &str, right: &str) -> DiffRequest {
        DiffRequest {
            left: SideInput {
                path: left.to_string(),
                text: None,
            },
            right: SideInput {
                path: right.to_string(),
                text: None,
            },
            options: DiffOptions::default(),
        }
    }

    fn diff(left: &str, right: &str) -> Result<DiffResult, DiffError> {
        let handle = crate::cancel::register_op("test-compare-command");
        let result = run(&request(left, right), &handle);
        crate::cancel::cleanup_op("test-compare-command");
        result
    }

    #[test]
    fn a_missing_file_is_reported() {
        let dir = tempfile::tempdir().unwrap();
        let missing = dir.path().join("missing.txt");
        let other = dir.path().join("other.txt");
        fs::write(&other, "x\n").unwrap();
        let error = diff(missing.to_str().unwrap(), other.to_str().unwrap()).unwrap_err();
        assert_eq!(error.code, "missing");
        assert_eq!(error.side.as_deref(), Some("left"));
    }

    #[test]
    fn the_same_file_on_both_sides_is_rejected() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("same.txt");
        fs::write(&file, "x\n").unwrap();
        let path = file.to_str().unwrap();
        assert_eq!(diff(path, path).unwrap_err().code, "same_file");
    }

    #[test]
    fn a_binary_file_is_not_compared_as_text() {
        let dir = tempfile::tempdir().unwrap();
        let text = dir.path().join("a.txt");
        let binary = dir.path().join("b.txt");
        fs::write(&text, "a\n").unwrap();
        fs::write(&binary, [0x61, 0x00, 0x62, 0x00]).unwrap();
        let error = diff(text.to_str().unwrap(), binary.to_str().unwrap()).unwrap_err();
        assert_eq!(error.code, "binary");
        assert_eq!(error.side.as_deref(), Some("right"));
    }

    fn write_pdf(path: &Path, text: Option<&str>) {
        use printpdf::{BuiltinFont, Mm, Op, PdfDocument, PdfPage, PdfSaveOptions, Point, Pt};

        let mut doc = PdfDocument::new("Comparison fixture");
        let ops = text.map_or_else(Vec::new, |text| {
            vec![
                Op::StartTextSection,
                Op::SetTextCursor { pos: Point::new(Mm(20.0), Mm(100.0)) },
                Op::SetFontSizeBuiltinFont { size: Pt(12.0), font: BuiltinFont::Helvetica },
                Op::WriteTextBuiltinFont { items: vec![text.into()], font: BuiltinFont::Helvetica },
                Op::EndTextSection,
            ]
        });
        doc.with_pages(vec![PdfPage::new(Mm(150.0), Mm(150.0), ops)]);
        fs::write(path, doc.save(&PdfSaveOptions::default(), &mut Vec::new())).unwrap();
    }

    #[test]
    fn compares_pdf_text() {
        let dir = tempfile::tempdir().unwrap();
        let left = dir.path().join("left.pdf");
        let right = dir.path().join("right.pdf");
        write_pdf(&left, Some("First version"));
        write_pdf(&right, Some("Second version"));

        let result = diff(left.to_str().unwrap(), right.to_str().unwrap()).unwrap();
        assert!(result.left.text.contains("First version"));
        assert!(result.right.text.contains("Second version"));
        assert_eq!(result.stats.modified, 1);
    }

    #[test]
    fn compares_docx_and_odt_text() {
        use crate::commands::pdf::{pdf_save_docx, pdf_save_odt};

        let dir = tempfile::tempdir().unwrap();
        for (extension, write) in [("docx", pdf_save_docx as fn(_, _) -> _), ("odt", pdf_save_odt)] {
            let left = dir.path().join(format!("left.{extension}")).to_string_lossy().into_owned();
            let right = dir.path().join(format!("right.{extension}")).to_string_lossy().into_owned();
            write(vec!["Shared\nFirst version".to_string()], left.clone()).unwrap();
            write(vec!["Shared\nSecond version".to_string()], right.clone()).unwrap();

            let result = diff(&left, &right).unwrap();
            assert_eq!(result.left.text, "Shared\nFirst version\n", "{extension}");
            assert_eq!(result.right.text, "Shared\nSecond version\n", "{extension}");
            assert_eq!(result.stats.modified, 1, "{extension}");
        }
    }

    #[test]
    fn pdf_without_extractable_text_is_reported_on_its_side() {
        let dir = tempfile::tempdir().unwrap();
        let left = dir.path().join("text.pdf");
        let right = dir.path().join("no-text.pdf");
        write_pdf(&left, Some("Searchable text"));
        write_pdf(&right, None);

        let error = diff(left.to_str().unwrap(), right.to_str().unwrap()).unwrap_err();
        assert_eq!(error.code, "no_text");
        assert_eq!(error.side.as_deref(), Some("right"));
    }

    #[test]
    fn texts_in_memory_are_compared_without_reading_the_files() {
        let dir = tempfile::tempdir().unwrap();
        let missing = dir.path().join("never-written.txt");
        let path = missing.to_str().unwrap();
        let request = DiffRequest {
            left: SideInput {
                path: path.to_string(),
                text: Some("a\nb\n".to_string()),
            },
            right: SideInput {
                path: path.to_string(),
                text: Some("a\nc\n".to_string()),
            },
            options: DiffOptions::default(),
        };
        let handle = crate::cancel::register_op("test-compare-memory");
        let result = run(&request, &handle);
        crate::cancel::cleanup_op("test-compare-memory");
        let result = result.unwrap();
        assert_eq!(result.hunks.len(), 1);
        assert_eq!(result.left.line_count, 2);
        assert!(!result.identical);
    }
}
