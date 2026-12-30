use std::{fs, io::Write, path::Path, time::Duration};

use similar::{Algorithm, TextDiff};
use filesup_office::{EditCommand, EditRequest, OfficeEngine, Position, SavePolicy, SaveRequest, TextRange};
use crate::commands::document_text::extension;

use super::{commands::same_file, types::DiffError, utils::file_stamp};
use crate::commands::document_drafts::atomic_document_write;

#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SaveInput {
    source: String,
    destination: String,
    other_path: Option<String>,
    destination_stamp: Option<String>,
    stamp: String,
    original: String,
    content: String,
    encoding: String,
    line_ending: String,
}

#[derive(serde::Serialize)]
pub struct SaveOutput {
    text: String,
    stamp: String,
}

#[tauri::command]
pub async fn compare_save(request: SaveInput) -> Result<SaveOutput, DiffError> {
    tauri::async_runtime::spawn_blocking(move || save(request))
        .await
        .map_err(|error| DiffError::new("internal", "left", error.to_string()))?
}

fn save(request: SaveInput) -> Result<SaveOutput, DiffError> {
    let SaveInput {
        source,
        destination,
        other_path,
        destination_stamp,
        stamp,
        original,
        content,
        encoding,
        line_ending,
    } = request;
    if other_path
        .as_deref()
        .is_some_and(|other| same_file(other, &destination))
    {
        return Err(DiffError::new("same_file", "left", destination));
    }
    if filesup_office::document_lock::artifact(Path::new(&source)) {
        return Err(DiffError::new("unreadable", "left", "Temporary or lock file"));
    }
    let in_place = source == destination || same_file(&source, &destination);
    let target =
        fs::canonicalize(&destination).unwrap_or_else(|_| Path::new(&destination).to_owned());
    let expected_stamp = if in_place {
        Some(stamp.as_str())
    } else {
        destination_stamp.as_deref()
    };
    let format = extension(Path::new(&source));
    if format != extension(Path::new(&destination)) || matches!(format.as_str(), "pdf" | "docx") {
        return Err(DiffError::new("kind", "left", destination));
    }
    let odt = format == "odt";
    let original_bytes = if odt {
        Some(fs::read(&source).map_err(|error| DiffError::new("unreadable", "left", error.to_string()))?)
    } else {
        in_place.then(|| encode(&original, &encoding)).transpose()?
    };
    let check = || {
        if file_stamp(&destination).as_deref() != expected_stamp
            || (expected_stamp.is_some()
                && fs::canonicalize(&destination).ok().as_ref() != Some(&target))
            || original_bytes
                .as_ref()
                .is_some_and(|expected| fs::read(&source).as_ref().ok() != Some(expected))
        {
            return Err("changed_on_disk".into());
        }
        Ok(())
    };
    let (text, bytes) = if odt {
        let source_bytes = original_bytes.as_ref().unwrap();
        save_odt(&source, source_bytes, &original, &content)?
    } else {
        let text = restore_endings(&content, &original, &line_ending);
        let bytes = encode(&text, &encoding)?;
        (text, bytes)
    };
    check().map_err(|message: String| DiffError::new("changed_on_disk", "left", message))?;
    atomic_document_write(
        &target,
        |file| {
            file.write_all(&bytes).map_err(|error| error.to_string())?;
            if expected_stamp.is_some() {
                let permissions = fs::metadata(&target)
                    .map_err(|error| error.to_string())?
                    .permissions();
                file.set_permissions(permissions)
                    .map_err(|error| error.to_string())?;
            }
            Ok(())
        },
        check,
        expected_stamp.is_none(),
    )
    .map_err(|message| {
        let code = if message == "changed_on_disk" {
            "changed_on_disk"
        } else {
            "unreadable"
        };
        DiffError::new(code, "left", message)
    })?;
    Ok(SaveOutput {
        text,
        stamp: file_stamp(&destination).unwrap_or_default(),
    })
}

pub(crate) fn commit_converted(
    source: &str,
    stamp: &str,
    destination: &str,
    destination_stamp: Option<&str>,
    other_path: &str,
    bytes: &[u8],
    handle: &crate::cancel::OpHandle,
) -> Result<String, String> {
    let path = Path::new(destination);
    if !path.is_absolute() || extension(path) != extension(Path::new(source)) || same_file(other_path, destination) {
        return Err("Choose a different destination with the original file extension".into());
    }
    if filesup_office::document_lock::artifact(Path::new(&source)) {
        return Err("Temporary or lock file".into());
    }
    let in_place = source == destination || same_file(source, destination);
    let expected = if in_place { Some(stamp) } else { destination_stamp };
    let target = path.canonicalize().unwrap_or_else(|_| path.to_owned());
    let check = || {
        if crate::cancel::is_canceled(handle) {
            return Err("Conversion canceled".into());
        }
        if file_stamp(source).as_deref() != Some(stamp)
            || file_stamp(destination).as_deref() != expected
            || (expected.is_some() && path.canonicalize().ok().as_ref() != Some(&target))
            || same_file(other_path, destination) {
            return Err("The document changed on disk. Reload it before saving.".into());
        }
        Ok(())
    };
    check()?;
    atomic_document_write(&target, |file| {
        file.write_all(bytes).map_err(|error| error.to_string())?;
        if expected.is_some() {
            let permissions = fs::metadata(&target).map_err(|error| error.to_string())?.permissions();
            file.set_permissions(permissions).map_err(|error| error.to_string())?;
        }
        Ok(())
    }, check, expected.is_none())?;
    file_stamp(destination).ok_or_else(|| "Cannot read saved document information".into())
}

fn save_odt(
    source: &str,
    bytes: &[u8],
    original: &str,
    content: &str,
) -> Result<(String, Vec<u8>), DiffError> {
    let failure = |message: String| DiffError::new("odt_preservation", "left", message);
    let engine = OfficeEngine::default();
    let mut document = engine.open(bytes.to_vec(), source).map_err(|error| failure(error.message))?;
    let mut paragraphs = Vec::new();
    let mut disk_text = String::new();
    for offset in (0..document.info().paragraph_count).step_by(200) {
        let blocks = document.read_blocks(offset, 200).map_err(|error| failure(error.message))?;
        for paragraph in blocks {
            disk_text.push_str(&paragraph.text);
            disk_text.push('\n');
            paragraphs.push(paragraph);
        }
    }
    if disk_text != original {
        return Err(DiffError::new("changed_on_disk", "left", source));
    }
    if content == original {
        return Ok((disk_text, bytes.to_vec()));
    }
    let lines: Vec<_> = content.strip_suffix('\n').unwrap_or(content).split('\n').collect();
    if lines.len() != paragraphs.len() {
        return Err(failure("Paragraph count changed".into()));
    }
    for (index, (paragraph, line)) in paragraphs.iter().zip(lines).enumerate() {
        if paragraph.text == line {
            continue;
        }
        let start = Position { paragraph: paragraph.id.clone(), utf8_offset: 0 };
        let end = Position { paragraph: paragraph.id.clone(), utf8_offset: paragraph.text.len() as u32 };
        document.apply(EditRequest {
            expected_revision: document.info().revision,
            operation_id: format!("compare-{index}"),
            command: EditCommand::ReplaceRange {
                range: TextRange { start, end },
                text: line.to_owned(),
            },
        }).map_err(|error| failure(error.message))?;
    }
    let request = SaveRequest {
        expected_revision: document.info().revision,
        format: document.info().format,
        policy: SavePolicy::PreserveWhenSafe,
        destination: None,
    };
    let saved = document.save_bytes(&request, None).map_err(|error| failure(error.message))?;
    let mut text = content.to_owned();
    if !text.ends_with('\n') {
        text.push('\n');
    }
    Ok((text, saved.bytes))
}

fn encode(text: &str, encoding: &str) -> Result<Vec<u8>, DiffError> {
    match encoding {
        "utf-8" => Ok(text.as_bytes().to_vec()),
        "utf-8-bom" => Ok([b"\xEF\xBB\xBF".as_slice(), text.as_bytes()].concat()),
        "utf-16le" | "utf-16be" => {
            let little = encoding == "utf-16le";
            let mut bytes = if little {
                vec![0xFF, 0xFE]
            } else {
                vec![0xFE, 0xFF]
            };
            for unit in text.encode_utf16() {
                bytes.extend(if little {
                    unit.to_le_bytes()
                } else {
                    unit.to_be_bytes()
                });
            }
            Ok(bytes)
        }
        _ => Err(DiffError::new("unsupported_encoding", "left", encoding)),
    }
}

fn restore_endings(content: &str, original: &str, preferred: &str) -> String {
    let old: Vec<_> = original.split_inclusive('\n').collect();
    let mixed = old.iter().any(|line| line.ends_with("\r\n"))
        && old
            .iter()
            .any(|line| line.ends_with('\n') && !line.ends_with("\r\n"));
    if !mixed {
        return if preferred == "\r\n" {
            content.replace('\n', "\r\n")
        } else {
            content.to_owned()
        };
    }
    let old_keys: Vec<_> = old
        .iter()
        .map(|line| {
            line.strip_suffix("\r\n")
                .or_else(|| line.strip_suffix('\n'))
                .unwrap_or(line)
        })
        .collect();
    let next: Vec<_> = content.split_inclusive('\n').collect();
    let new_keys: Vec<_> = next
        .iter()
        .map(|line| line.strip_suffix('\n').unwrap_or(line))
        .collect();
    let alignment = TextDiff::configure()
        .algorithm(Algorithm::Myers)
        .timeout(Duration::from_millis(300))
        .diff_slices(&old_keys, &new_keys);
    let mut endings = vec![preferred; next.len()];
    for op in alignment.ops() {
        for (old_index, new_index) in op.old_range().zip(op.new_range()) {
            let line = old[old_index];
            if line.ends_with('\n') {
                endings[new_index] = if line.ends_with("\r\n") { "\r\n" } else { "\n" };
            }
        }
    }
    let mut text = String::with_capacity(content.len());
    for (line, ending) in next.into_iter().zip(endings) {
        if let Some(line) = line.strip_suffix('\n') {
            text.push_str(line);
            text.push_str(ending);
        } else {
            text.push_str(line);
        }
    }
    text
}
