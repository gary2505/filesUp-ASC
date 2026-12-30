use super::document_files::write_document;
use super::pdf::{pdf_export_highlights, pdf_reorder_pages, PdfHighlightAnnotationInput, PdfTextInput};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{
    collections::BTreeSet,
    fs,
    io::{self, Write},
    path::{Path, PathBuf},
    sync::Mutex,
};
use tauri::{AppHandle, Manager};
use uuid::Uuid;

static BACKUP_LOCK: Mutex<BTreeSet<Uuid>> = Mutex::new(BTreeSet::new());

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DraftMetadata {
    id: Uuid,
    display_name: String,
    format: String,
    mode: String,
    created_at: String,
    modified_at: String,
    revision: u64,
    #[serde(default)]
    generated: bool,
    editor_state: Value,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RecoveredDraft {
    metadata: DraftMetadata,
    text: Option<String>,
}

#[derive(Serialize, Default)]
pub struct DraftRecovery {
    drafts: Vec<RecoveredDraft>,
    damaged: Vec<String>,
}

#[derive(Serialize)]
pub struct DraftFiles {
    source: String,
    snapshot: String,
}

fn result<T>(value: io::Result<T>) -> Result<T, String> {
    value.map_err(|error| error.to_string())
}

fn backup_root() -> Result<PathBuf, String> {
    dirs::config_dir()
        .map(|path| path.join("filesUP").join("autosave"))
        .ok_or_else(|| "Cannot resolve config dir".into())
}

fn working_root(app: &AppHandle) -> Result<PathBuf, String> {
    Ok(app
        .path()
        .app_cache_dir()
        .map_err(|error| error.to_string())?
        .join("document-drafts")
        .join(std::process::id().to_string()))
}

fn working_dir(app: &AppHandle, id: Uuid) -> Result<PathBuf, String> {
    Ok(working_root(app)?.join(id.to_string()))
}

pub(crate) fn clean_working_files(app: &AppHandle) {
    if let Ok(root) = working_root(app) {
        let _ = fs::remove_dir_all(root);
    }
}

fn format_kind(format: &str) -> Result<&'static str, String> {
    match format {
        "pdf" => Ok("pdf"),
        "docx" | "odt" => Ok("office"),
        "txt" | "md" | "js" | "ts" | "json" | "html" | "xml" => Ok("text"),
        _ => Err("Unsupported document format".into()),
    }
}

fn content(dir: &Path, metadata: &DraftMetadata) -> PathBuf {
    dir.join(metadata.revision.to_string())
        .join(format!("content.{}", metadata.format))
}

fn atomic(
    path: &Path,
    write: impl FnOnce(&mut fs::File) -> Result<(), String>,
) -> Result<(), String> {
    atomic_document_write(path, write, || Ok(()), false)
}

pub(crate) fn atomic_document_write(
    path: &Path,
    write: impl FnOnce(&mut fs::File) -> Result<(), String>,
    before_commit: impl FnOnce() -> Result<(), String>,
    create_new: bool,
) -> Result<(), String> {
    let io_error = |message| filesup_office::OfficeError {
        code: filesup_office::ErrorCode::Io,
        message,
        assessment: None,
    };
    filesup_office::save_document_safely(
        path,
        |file| write(file).map_err(io_error),
        || before_commit().map_err(io_error),
        create_new,
    ).map_err(|error| error.to_string())
}

pub(crate) fn create_document_bytes(path: &Path, bytes: &[u8]) -> Result<(), String> {
    atomic_document_write(path, |file| result(file.write_all(bytes)), || Ok(()), true)
}

fn copy(source: &Path, dest: &mut fs::File) -> Result<(), String> {
    result(io::copy(&mut result(fs::File::open(source))?, dest))?;
    Ok(())
}

fn read_metadata(dir: &Path) -> Result<DraftMetadata, String> {
    let raw = result(fs::read(dir.join("metadata.json")))?;
    let data: DraftMetadata = serde_json::from_slice(&raw).map_err(|error| error.to_string())?;
    format_kind(&data.format)?;
    if data.revision == 0
        || dir.file_name().and_then(|name| name.to_str()) != Some(data.id.to_string().as_str())
    {
        return Err("Invalid draft metadata".into());
    }
    Ok(data)
}

#[tauri::command]
pub fn list_document_drafts(include_compare: Option<bool>) -> Result<DraftRecovery, String> {
    let _lock = BACKUP_LOCK.lock().map_err(|error| error.to_string())?;
    let mut recovered = read_drafts(&backup_root()?)?;
    recovered.drafts.retain(|draft| (draft.metadata.mode == "compare") == include_compare.unwrap_or(false));
    Ok(recovered)
}

fn read_drafts(root: &Path) -> Result<DraftRecovery, String> {
    let mut recovery = DraftRecovery::default();
    let entries = match fs::read_dir(root) {
        Ok(entries) => entries,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(recovery),
        Err(error) => return Err(error.to_string()),
    };
    for entry in entries {
        let entry = result(entry)?;
        if !result(entry.file_type())?.is_dir() {
            continue;
        }
        let dir = entry.path();
        let read = || -> Result<RecoveredDraft, String> {
            let metadata = read_metadata(&dir)?;
            let path = content(&dir, &metadata);
            let text = if format_kind(&metadata.format)? == "text" {
                Some(result(fs::read_to_string(path))?)
            } else {
                result(fs::File::open(path))?;
                None
            };
            Ok(RecoveredDraft { metadata, text })
        };
        match read() {
            Ok(draft) => recovery.drafts.push(draft),
            Err(_) => recovery
                .damaged
                .push(entry.file_name().to_string_lossy().into_owned()),
        }
    }
    Ok(recovery)
}

#[tauri::command]
pub fn prepare_document_draft(
    app: AppHandle,
    id: Uuid,
    work_id: Uuid,
    format: String,
    restore: bool,
    template_path: Option<String>,
) -> Result<DraftFiles, String> {
    let kind = format_kind(&format)?;
    let dir = working_dir(&app, work_id)?;
    result(fs::create_dir_all(&dir))?;
    let source = dir.join(format!("source.{format}"));
    let snapshot = dir.join(format!("snapshot.{format}"));
    atomic(&source, |file| {
        if !restore {
            return write_document(file, &format, template_path.as_deref());
        }
        let _lock = BACKUP_LOCK.lock().map_err(|error| error.to_string())?;
        let saved = backup_root()?.join(id.to_string());
        let metadata = read_metadata(&saved)?;
        if metadata.format != format || kind == "text" {
            return Err("Recovery format does not match the editor".into());
        }
        copy(&content(&saved, &metadata), file)
    })?;
    Ok(DraftFiles {
        source: source.to_string_lossy().into_owned(),
        snapshot: snapshot.to_string_lossy().into_owned(),
    })
}

#[tauri::command]
pub fn backup_document_draft(
    app: AppHandle,
    work_id: Uuid,
    metadata: DraftMetadata,
    text: Option<String>,
) -> Result<(), String> {
    let kind = format_kind(&metadata.format)?;
    if metadata.revision == 0 {
        return Err("Cannot back up an unmodified draft".into());
    }
    let removed = BACKUP_LOCK.lock().map_err(|error| error.to_string())?;
    if removed.contains(&work_id) {
        return Err("This draft was closed".into());
    }
    let dir = backup_root()?.join(metadata.id.to_string());
    commit_backup(&dir, &metadata, |file| match kind {
        "text" => result(file.write_all(text.as_deref().ok_or("Missing draft text")?.as_bytes())),
        _ => {
            let stem = if kind == "office" {
                "snapshot"
            } else {
                "source"
            };
            copy(
                &working_dir(&app, work_id)?.join(format!("{stem}.{}", metadata.format)),
                file,
            )
        }
    })
}

fn commit_backup(
    dir: &Path,
    metadata: &DraftMetadata,
    write: impl FnOnce(&mut fs::File) -> Result<(), String>,
) -> Result<(), String> {
    let metadata_path = dir.join("metadata.json");
    let previous = if metadata_path.exists() {
        Some(read_metadata(dir)?)
    } else {
        None
    };
    if previous
        .as_ref()
        .is_some_and(|previous| previous.revision >= metadata.revision)
    {
        return Ok(());
    }
    let next = content(dir, metadata);
    result(fs::create_dir_all(
        next.parent().ok_or("Missing draft directory")?,
    ))?;
    atomic(&next, write)?;
    let json = serde_json::to_vec(metadata).map_err(|error| error.to_string())?;
    atomic(&metadata_path, |file| result(file.write_all(&json)))?;
    if let Some(previous) = previous {
        let _ = fs::remove_dir_all(dir.join(previous.revision.to_string()));
    }
    Ok(())
}

#[tauri::command]
pub fn remove_document_draft(app: AppHandle, id: Uuid, work_id: Uuid) -> Result<(), String> {
    let mut removed = BACKUP_LOCK.lock().map_err(|error| error.to_string())?;
    match fs::remove_dir_all(backup_root()?.join(id.to_string())) {
        Ok(()) => {}
        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
        Err(error) => return Err(error.to_string()),
    }
    removed.insert(work_id);
    if let Ok(path) = working_dir(&app, work_id) {
        let _ = fs::remove_dir_all(path);
    }
    Ok(())
}

#[tauri::command]
pub fn save_document_draft_file(
    app: AppHandle,
    work_id: Uuid,
    format: String,
    destination: PathBuf,
    text: Option<String>,
    page_order: Option<Vec<u32>>,
    whiteouts: Option<Vec<PdfHighlightAnnotationInput>>,
    text_annotations: Option<Vec<PdfTextInput>>,
) -> Result<Vec<String>, String> {
    let kind = format_kind(&format)?;
    if destination
        .extension()
        .and_then(|ext| ext.to_str())
        .is_none_or(|ext| !ext.eq_ignore_ascii_case(&format))
    {
        return Err(format!("Use the .{format} extension for this document"));
    }
    if kind == "text" {
        return atomic_document_write(&destination, |file| {
            result(file.write_all(text.as_deref().ok_or("Missing draft text")?.as_bytes()))
        }, || Ok(()), true).map(|_| Vec::new());
    }
    if kind != "pdf" {
        return Err("Use the Office editor to save this draft".into());
    }
    let dir = working_dir(&app, work_id)?;
    let staging = dir.join("export.pdf");
    atomic(&staging, |file| copy(&dir.join("source.pdf"), file))?;
    let path = staging.to_string_lossy().into_owned();
    let whiteouts = whiteouts.unwrap_or_default();
    let mut warnings = Vec::new();
    if !whiteouts.is_empty() || text_annotations.as_ref().is_some_and(|items| !items.is_empty()) {
        warnings = pdf_export_highlights(path.clone(), whiteouts, Some(path), None, text_annotations, page_order)?.substitutions;
    } else if let Some(order) = page_order {
        pdf_reorder_pages(path, order, None)?;
    }
    atomic_document_write(&destination, |file| copy(&staging, file), || Ok(()), true)?;
    Ok(warnings)
}

#[cfg(test)]
mod tests {
    use super::*;
    use filesup_office::{
        EditCommand, EditRequest, FindingKind, OfficeEngine, Position, SaveAuthorization,
        SavePolicy, SaveRequest, TextRange,
    };

    fn draft(format: &str) -> DraftMetadata {
        DraftMetadata {
            id: Uuid::new_v4(),
            display_name: "Untitled 1".into(),
            format: format.into(),
            mode: format.into(),
            created_at: "2026-01-01T00:00:00Z".into(),
            modified_at: "2026-01-01T00:00:01Z".into(),
            revision: 1,
            generated: true,
            editor_state: Value::Null,
        }
    }

    #[test]
    fn backup_reopens_latest_committed_revision_after_interrupted_write() {
        let root = tempfile::tempdir().unwrap();
        let mut metadata = draft("txt");
        let dir = root.path().join(metadata.id.to_string());
        commit_backup(&dir, &metadata, |file| result(file.write_all(b"First"))).unwrap();

        metadata.revision = 2;
        assert!(commit_backup(&dir, &metadata, |file| {
            result(file.write_all(b"Partial"))?;
            Err("Disk error".into())
        })
        .is_err());
        let recovered = read_drafts(root.path()).unwrap();
        assert_eq!(recovered.drafts[0].metadata.id, metadata.id);
        assert_eq!(recovered.drafts[0].metadata.revision, 1);
        assert_eq!(recovered.drafts[0].text.as_deref(), Some("First"));

        commit_backup(&dir, &metadata, |file| result(file.write_all(b"Latest"))).unwrap();
        let recovered = read_drafts(root.path()).unwrap();
        assert_eq!(recovered.drafts[0].metadata.revision, 2);
        assert_eq!(recovered.drafts[0].text.as_deref(), Some("Latest"));
        assert!(!dir.join("1").exists());

        fs::write(dir.join("metadata.json"), b"damaged JSON").unwrap();
        let recovered = read_drafts(root.path()).unwrap();
        assert!(recovered.drafts.is_empty());
        assert_eq!(recovered.damaged, vec![metadata.id.to_string()]);
        assert!(content(&dir, &metadata).exists());
    }

    #[test]
    fn creates_editable_office_documents_and_restores_native_snapshots() {
        let root = tempfile::tempdir().unwrap();
        let engine = OfficeEngine::default();
        for format in ["docx", "odt"] {
            let metadata = draft(format);
            let source = root.path().join(format!("blank.{format}"));
            atomic(&source, |file| write_document(file, format, None)).unwrap();
            let mut office = engine.open_path(&source).unwrap();
            let paragraph = office.read_blocks(0, 1).unwrap().remove(0);
            assert!(paragraph.text.is_empty());
            let start = Position {
                paragraph: paragraph.id,
                utf8_offset: 0,
            };
            office
                .apply(EditRequest {
                    expected_revision: office.info().revision,
                    operation_id: format!("edit-{format}"),
                    command: EditCommand::ReplaceRange {
                        range: TextRange {
                            start: start.clone(),
                            end: start,
                        },
                        text: "Recovered draft".into(),
                    },
                })
                .unwrap();
            let request = SaveRequest {
                expected_revision: office.info().revision,
                format: office.info().format,
                policy: SavePolicy::Semantic,
                destination: None,
            };
            let assessment = office.assess_save(&request).unwrap();
            assert!(assessment
                .findings
                .iter()
                .filter(|finding| finding.kind == FindingKind::KnownLoss)
                .all(|finding| finding.code == "semantic-regeneration"));
            let snapshot = office
                .save_bytes(
                    &request,
                    Some(&SaveAuthorization {
                        assessment_id: assessment.assessment_id,
                        accept_known_losses: true,
                    }),
                )
                .unwrap();
            let dir = root.path().join(metadata.id.to_string());
            commit_backup(&dir, &metadata, |file| {
                result(file.write_all(&snapshot.bytes))
            })
            .unwrap();
            let reopened = engine.open_path(content(&dir, &metadata)).unwrap();
            assert_eq!(
                reopened.read_blocks(0, 1).unwrap()[0].text,
                "Recovered draft"
            );
        }
    }

    #[test]
    fn creates_a_valid_single_page_pdf() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("blank.pdf");
        atomic(&path, |file| write_document(file, "pdf", None)).unwrap();
        let pdf = lopdf::Document::load(&path).unwrap();
        assert_eq!(pdf.get_pages().len(), 1);
    }
}
