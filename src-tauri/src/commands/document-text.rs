use crate::cancel::{is_canceled, OpHandle};
use std::io::Read;
use std::path::Path;

const MAX_DOCUMENT_BYTES: u64 = 8 * 1024 * 1024;

pub(crate) fn extension(path: &Path) -> String {
    path.extension()
        .and_then(|ext| ext.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase()
}

fn rtf_text(bytes: &[u8]) -> Result<String, String> {
    let source = String::from_utf8_lossy(bytes);
    if !source.trim_start().starts_with("{\\rtf") {
        return Err("The file does not contain an RTF document".into());
    }
    rtf_parser::RtfDocument::try_from(source.as_ref())
        .map(|document| document.get_text())
        .map_err(|error| error.to_string())
}

pub(super) fn extracts_text(path: &Path) -> bool {
    matches!(
        extension(path).as_str(),
        "docx" | "docm" | "doc" | "odt" | "pdf" | "rtf"
    )
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum ExtractionMode {
    Search,
    Compare,
}

pub(crate) enum ExtractionError {
    Unreadable(String),
    TooLarge,
    NoText,
    Canceled,
}

pub(crate) fn extract_text(
    path: &Path,
    bytes: Vec<u8>,
    handle: &OpHandle,
    mode: ExtractionMode,
) -> Result<String, ExtractionError> {
    let max = MAX_DOCUMENT_BYTES as usize;
    let mut text = String::new();
    let format = extension(path);
    match format.as_str() {
        "docx" | "docm" | "doc" | "odt" => {
            let document = filesup_office::OfficeEngine::default()
                .open(bytes, &path.to_string_lossy())
                .map_err(|error| ExtractionError::Unreadable(error.message))?;
            for offset in (0..document.info().paragraph_count).step_by(200) {
                if is_canceled(handle) {
                    return Err(ExtractionError::Canceled);
                }
                for paragraph in document
                    .read_blocks(offset, 200)
                    .map_err(|error| ExtractionError::Unreadable(error.message))?
                {
                    text.push_str(&paragraph.text);
                    text.push('\n');
                    if text.len() > max {
                        return Err(ExtractionError::TooLarge);
                    }
                }
            }
        }
        "pdf" => {
            let document = lopdf::Document::load_mem(&bytes)
                .map_err(|error| ExtractionError::Unreadable(error.to_string()))?;
            for page in document.get_pages().into_keys() {
                if is_canceled(handle) {
                    return Err(ExtractionError::Canceled);
                }
                let page_text = match document.extract_text(&[page]) {
                    Ok(page_text) => page_text,
                    Err(_) if mode == ExtractionMode::Search => continue,
                    Err(error) => return Err(ExtractionError::Unreadable(error.to_string())),
                };
                text.push_str(&page_text);
                text.push('\n');
                if text.len() > max {
                    return Err(ExtractionError::TooLarge);
                }
            }
        }
        "rtf" => return rtf_text(&bytes).map_err(ExtractionError::Unreadable),
        _ => return Err(ExtractionError::Unreadable("Unsupported document format".into())),
    }
    if text.trim().is_empty() && (mode == ExtractionMode::Search || format == "pdf") {
        return Err(ExtractionError::NoText);
    }
    Ok(text)
}

#[tauri::command]
pub async fn read_rtf_document(path: String) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let path = Path::new(&path);
        if extension(path) != "rtf" || !path.is_file() {
            return Err("Select an RTF file".into());
        }
        let mut bytes = Vec::new();
        std::fs::File::open(path)
            .map_err(|error| error.to_string())?
            .take(MAX_DOCUMENT_BYTES + 1)
            .read_to_end(&mut bytes)
            .map_err(|error| error.to_string())?;
        if bytes.len() as u64 > MAX_DOCUMENT_BYTES {
            return Err("RTF preview supports files up to 8 MB".into());
        }
        rtf_text(&bytes)
    })
    .await
    .map_err(|error| error.to_string())?
}
