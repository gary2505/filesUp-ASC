// src-tauri/src/commands/file_preview.rs
use super::search_ignore::{Gitignore, GITIGNORE_FILE};
use crate::cancel::{self, OpHandle, E_CANCELED};
use std::fs;
use std::io::{BufReader, Read};
use std::path::Path;
use std::time::SystemTime;
use base64::{engine::general_purpose::STANDARD, Engine as _};
use tauri::{command, AppHandle};
use walkdir::WalkDir;

#[derive(serde::Serialize)]
pub struct FileInfo {
    pub size: u64,
}

#[derive(serde::Serialize)]
pub struct FileMetadata {
    pub size: u64,
    pub modified: Option<String>,
    pub created: Option<String>,
    pub dpi: Option<f64>,
}

#[derive(serde::Serialize)]
pub struct DirectoryItem {
    pub name: String,
    pub path: String,
    pub is_directory: bool,
    pub size: Option<u64>,
}

#[command]
pub async fn read_text_file(path: String) -> Result<String, String> {
    // Use tokio for async I/O to avoid blocking
    tokio::fs::read_to_string(&path)
        .await
        .map_err(|e| e.to_string())
}

/// Read entire file and return as base64-encoded string.
/// Used by docx-preview and other binary file viewers in the frontend.
#[command]
pub async fn read_file_bytes_base64(path: String) -> Result<String, String> {
    let bytes = tokio::fs::read(&path).await.map_err(|e| e.to_string())?;
    Ok(STANDARD.encode(&bytes))
}

#[command]
pub async fn read_text_slice(path: String, max_bytes: usize) -> Result<String, String> {
    let f = fs::File::open(&path).map_err(|e| e.to_string())?;
    let mut reader = BufReader::new(f);
    let mut buf = vec![0u8; max_bytes];
    let n = reader.read(&mut buf).map_err(|e| e.to_string())?;
    // naive UTF-8 fallback: replace invalids
    let s = String::from_utf8_lossy(&buf[..n]).to_string();
    Ok(s)
}

#[command]
pub async fn get_file_info(path: String) -> Result<FileInfo, String> {
    let meta = fs::metadata(&path).map_err(|e| e.to_string())?;
    Ok(FileInfo { size: meta.len() })
}

fn system_time_to_iso(time: SystemTime) -> String {
    let datetime: chrono::DateTime<chrono::Utc> = time.into();
    datetime.to_rfc3339()
}

/// Read DPI from JPEG JFIF APP0 segment if present.
fn read_jpeg_dpi(path: &str) -> Option<f64> {
    let bytes = fs::read(path).ok()?;
    if bytes.len() < 4 || bytes[0] != 0xFF || bytes[1] != 0xD8 {
        return None;
    }

    let mut i = 2usize;
    while i + 4 <= bytes.len() {
        if bytes[i] != 0xFF {
            i += 1;
            continue;
        }
        let marker = bytes[i + 1];
        if marker == 0xD9 || marker == 0xDA {
            break;
        }
        if i + 4 > bytes.len() {
            break;
        }
        let seg_len = u16::from_be_bytes([bytes[i + 2], bytes[i + 3]]) as usize;
        if seg_len < 2 || i + 2 + seg_len > bytes.len() {
            break;
        }

        if marker == 0xE0 {
            let start = i + 4;
            let end = i + 2 + seg_len;
            let seg = &bytes[start..end];
            if seg.len() >= 14 && &seg[0..5] == b"JFIF\0" {
                let units = seg[7];
                let x_density = u16::from_be_bytes([seg[8], seg[9]]) as f64;
                let y_density = u16::from_be_bytes([seg[10], seg[11]]) as f64;
                let base = if y_density > 0.0 { (x_density + y_density) / 2.0 } else { x_density };
                return match units {
                    1 => Some(base),
                    2 => Some(base * 2.54),
                    _ => None,
                };
            }
        }

        i += 2 + seg_len;
    }
    None
}

/// Read DPI from PNG pHYs chunk if present and unit is meter.
fn read_png_dpi(path: &str) -> Option<f64> {
    const PNG_SIG: &[u8; 8] = b"\x89PNG\r\n\x1a\n";
    let bytes = fs::read(path).ok()?;
    if bytes.len() < 8 || &bytes[0..8] != PNG_SIG {
        return None;
    }

    let mut i = 8usize;
    while i + 12 <= bytes.len() {
        let len = u32::from_be_bytes([bytes[i], bytes[i + 1], bytes[i + 2], bytes[i + 3]]) as usize;
        let ctype = &bytes[i + 4..i + 8];
        let data_start = i + 8;
        let data_end = data_start + len;
        let crc_end = data_end + 4;
        if crc_end > bytes.len() {
            break;
        }

        if ctype == b"pHYs" && len == 9 {
            let x_ppm = u32::from_be_bytes([
                bytes[data_start],
                bytes[data_start + 1],
                bytes[data_start + 2],
                bytes[data_start + 3],
            ]) as f64;
            let y_ppm = u32::from_be_bytes([
                bytes[data_start + 4],
                bytes[data_start + 5],
                bytes[data_start + 6],
                bytes[data_start + 7],
            ]) as f64;
            let unit = bytes[data_start + 8];
            if unit == 1 {
                let ppm = if y_ppm > 0.0 { (x_ppm + y_ppm) / 2.0 } else { x_ppm };
                return Some(ppm * 0.0254);
            }
            return None;
        }

        i = crc_end;
    }

    None
}

fn read_image_dpi(path: &str) -> Option<f64> {
    let lower = path.to_ascii_lowercase();
    if lower.ends_with(".jpg") || lower.ends_with(".jpeg") {
        return read_jpeg_dpi(path);
    }
    if lower.ends_with(".png") {
        return read_png_dpi(path);
    }
    None
}

#[command]
pub async fn get_file_metadata(path: String) -> Result<FileMetadata, String> {
    let meta = fs::metadata(&path).map_err(|e| e.to_string())?;
    
    let modified = meta.modified().ok().map(system_time_to_iso);
    let created = meta.created().ok().map(system_time_to_iso);
    
    Ok(FileMetadata {
        size: meta.len(),
        modified,
        created,
        dpi: read_image_dpi(&path),
    })
}

#[command]
pub async fn read_directory(path: String) -> Result<Vec<DirectoryItem>, String> {
    read_directory_items(Path::new(&path))
}

#[derive(serde::Serialize)]
pub struct PickerDirectory {
    path: String,
    parent: Option<String>,
    entries: Vec<DirectoryItem>,
}

#[derive(serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PickerFileKind {
    Documents,
    Images,
}

#[command]
pub async fn read_picker_directory(
    path: Option<String>,
    kind: PickerFileKind,
    extensions: Vec<String>,
    document_library: Option<bool>,
    op_id: Option<String>,
) -> Result<PickerDirectory, String> {
    let request_id = op_id.unwrap_or_else(|| uuid::Uuid::new_v4().to_string());
    let handle = cancel::register_op(&request_id);
    let result = tauri::async_runtime::spawn_blocking(move || {
        let path = path.map(std::path::PathBuf::from)
            .or_else(|| {
                let default = match kind {
                    PickerFileKind::Documents => dirs::document_dir(),
                    PickerFileKind::Images => dirs::picture_dir(),
                };
                default.filter(|path| path.is_dir())
            })
            .or_else(dirs::home_dir)
            .ok_or_else(|| "Could not find a starting folder".to_string())?;

        let entries = picker_directory_entries(&path, kind, &extensions, document_library.unwrap_or(false), &handle)?;

        Ok(PickerDirectory {
            path: path.to_string_lossy().into_owned(),
            parent: path.parent().map(|parent| parent.to_string_lossy().into_owned()),
            entries,
        })
    })
    .await;
    cancel::cleanup_op(&request_id);
    result.map_err(|error| error.to_string())?
}

fn picker_directory_entries(
    folder: &Path,
    kind: PickerFileKind,
    extensions: &[String],
    document_library: bool,
    handle: &OpHandle,
) -> Result<Vec<DirectoryItem>, String> {
    if cancel::is_canceled(handle) {
        return Err(E_CANCELED.into());
    }

    let mut rules = Vec::new();
    if document_library {
        rules.extend(folder.ancestors().filter_map(Gitignore::load));
    }
    let mut entries = Vec::new();
    for entry in read_directory_items(folder)? {
        if cancel::is_canceled(handle) {
            return Err(E_CANCELED.into());
        }
        let path = Path::new(&entry.path);
        let visible = if document_library && is_gitignore_file(path, entry.is_directory) {
            true
        } else if ignored_by(path, entry.is_directory, &rules) {
            false
        } else if entry.is_directory {
            !document_library || folder_has_files(path, &rules, handle)?
        } else {
            match path.extension() {
                Some(extension) => extension.to_str().is_some_and(|extension| {
                    extensions.iter().any(|allowed| allowed.eq_ignore_ascii_case(extension))
                }),
                None => matches!(kind, PickerFileKind::Documents) && is_extensionless_text(path),
            }
        };
        if visible {
            entries.push(entry);
        }
    }
    Ok(entries)
}

fn is_gitignore_file(path: &Path, is_dir: bool) -> bool {
    !is_dir && path.file_name().is_some_and(|name| name.eq_ignore_ascii_case(GITIGNORE_FILE))
}

fn ignored_by(path: &Path, is_dir: bool, rules: &[Gitignore]) -> bool {
    rules.iter().find_map(|rule| rule.decision(path, is_dir)).unwrap_or(false)
}

fn folder_has_files(folder: &Path, inherited: &[Gitignore], handle: &OpHandle) -> Result<bool, String> {
    let mut walk = WalkDir::new(folder).min_depth(1).into_iter();
    while let Some(entry) = walk.next() {
        if cancel::is_canceled(handle) {
            return Err(E_CANCELED.into());
        }
        let Ok(entry) = entry else {
            // An unreadable branch is still navigable in the grid.
            return Ok(true);
        };
        let path = entry.path();
        let is_link = entry.path_is_symlink();
        let is_dir = entry.file_type().is_dir() || (is_link && path.is_dir());
        // A reachable nested .gitignore is itself visible, so only inherited rules
        // are needed to decide whether this branch has any files.
        if !is_gitignore_file(path, is_dir) && ignored_by(path, is_dir, inherited) {
            if entry.file_type().is_dir() {
                walk.skip_current_dir();
            }
        } else if entry.file_type().is_file() || (is_link && (is_dir || path.is_file())) {
            return Ok(true);
        }
    }
    Ok(false)
}

fn is_extensionless_text(path: &Path) -> bool {
    const SAMPLE_BYTES: usize = 4096;
    if !path.is_file() {
        return false;
    }
    let Ok(file) = fs::File::open(path) else {
        return false;
    };
    let mut bytes = Vec::with_capacity(SAMPLE_BYTES);
    if file.take(SAMPLE_BYTES as u64).read_to_end(&mut bytes).is_err()
        || bytes.iter().any(|byte| byte.is_ascii_control() && !byte.is_ascii_whitespace())
        || image::guess_format(&bytes).is_ok()
        || std::str::from_utf8(&bytes).is_err_and(|error| {
            error.error_len().is_some() || bytes.len() < SAMPLE_BYTES
        })
    {
        return false;
    }

    let text = String::from_utf8_lossy(&bytes);
    let text = text.trim_start_matches('\u{feff}').trim_start();
    !(text.starts_with("<svg") || (text.starts_with("<?xml") && text.contains("<svg")))
}

fn read_directory_items(dir_path: &Path) -> Result<Vec<DirectoryItem>, String> {

    if !dir_path.exists() {
        return Err(format!("Directory does not exist: {}", dir_path.display()));
    }

    if !dir_path.is_dir() {
        return Err(format!("Path is not a directory: {}", dir_path.display()));
    }

    let entries = fs::read_dir(dir_path).map_err(|e| e.to_string())?;
    let mut items = Vec::new();

    for entry in entries {
        let entry = entry.map_err(|e| e.to_string())?;
        let path = entry.path();
        let name = path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("Unknown")
            .to_string();

        let is_directory = path.is_dir();
        let size = if is_directory {
            None
        } else {
            path.metadata().ok().map(|m| m.len())
        };

        items.push(DirectoryItem {
            name,
            path: path.to_string_lossy().to_string(),
            is_directory,
            size,
        });
    }

    // Sort: directories first, then by name
    items.sort_by(|a, b| match (a.is_directory, b.is_directory) {
        (true, false) => std::cmp::Ordering::Less,
        (false, true) => std::cmp::Ordering::Greater,
        _ => a.name.to_lowercase().cmp(&b.name.to_lowercase()),
    });

    Ok(items)
}

#[cfg(test)]
mod picker_tests {
    use super::*;

    #[tokio::test]
    async fn text_save_rejects_stale_and_locked_sources() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("source.rs");
        let save = |original: Option<&str>| {
            super::write_text_file(
                path.to_string_lossy().into_owned(),
                "edited".into(),
                original.map(str::to_owned),
                None,
            )
        };
        fs::write(&path, "external").unwrap();
        assert!(save(None).await.is_err());
        assert!(save(Some("old")).await.is_err());
        fs::write(dir.path().join("~$source.rs"), "owner").unwrap();
        assert!(save(Some("external")).await.is_err());
        assert_eq!(fs::read_to_string(&path).unwrap(), "external");
        fs::remove_file(dir.path().join("~$source.rs")).unwrap();
        save(Some("external")).await.unwrap();
        assert_eq!(fs::read_to_string(path).unwrap(), "edited");
    }

    #[test]
    fn document_library_prunes_folders_and_applies_nested_gitignore_rules() {
        let fixture = tempfile::tempdir().unwrap();
        let root = fixture.path();
        for folder in ["chain/deeper", "empty/deeper", "ignored", "ignored-files", "kept/deeper", "kept/sibling"] {
            fs::create_dir_all(root.join(folder)).unwrap();
        }
        for (path, content) in [
            (".gitignore", ".gitignore\n/ignored/\n*.log\n/kept/hidden.txt\n"),
            ("chain/deeper/blank.txt", ""),
            ("ignored/file.txt", "hidden"),
            ("ignored-files/only.log", "hidden"),
            ("root.log", "hidden"),
            ("kept/hidden.txt", "hidden"),
            ("kept/deeper/.gitignore", "!keep.log\n"),
            ("kept/deeper/keep.log", ""),
            ("kept/sibling/keep.log", "hidden"),
        ] {
            fs::write(root.join(path), content).unwrap();
        }

        let request_id = uuid::Uuid::new_v4().to_string();
        let handle = cancel::register_op(&request_id);
        let list = |folder: &Path, library| {
            picker_directory_entries(folder, PickerFileKind::Documents, &["txt".into(), "log".into()], library, &handle)
                .map(|entries| entries.into_iter().map(|entry| entry.name).collect::<Vec<_>>())
        };
        let root_entries = list(root, true);
        let kept_entries = list(&root.join("kept"), true);
        let nested_entries = list(&root.join("kept/deeper"), true);
        let picker_entries = list(root, false);
        cancel::cleanup_op(&request_id);

        assert_eq!(root_entries.unwrap(), ["chain", "kept", ".gitignore"]);
        assert_eq!(kept_entries.unwrap(), ["deeper"]);
        assert_eq!(nested_entries.unwrap(), [".gitignore", "keep.log"]);
        assert_eq!(picker_entries.unwrap(), ["chain", "empty", "ignored", "ignored-files", "kept", ".gitignore", "root.log"]);
    }
}

#[command]
pub async fn document_access(path: String) -> Result<bool, String> {
    tauri::async_runtime::spawn_blocking(move || {
        Ok(filesup_office::document_lock::check(Path::new(&path)).is_ok())
    }).await.map_err(|e| e.to_string())?
}

#[command]
pub async fn write_text_file(
    path: String,
    contents: String,
    original: Option<String>,
    replace_internal: Option<bool>,
) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        let path = Path::new(&path);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        let internal = replace_internal.unwrap_or(false);
        if internal {
            let root = dirs::config_dir().ok_or("Missing configuration directory")?.join("filesUP");
            let parent = path.parent().ok_or("Missing parent directory")?;
            if !parent.canonicalize().map_err(|e| e.to_string())?
                .starts_with(root.canonicalize().map_err(|e| e.to_string())?) {
                return Err("Internal writes require an app data path".into());
            }
        }
        let create_new = original.is_none() && !internal;
        super::document_drafts::atomic_document_write(path, |file| {
            std::io::Write::write_all(file, contents.as_bytes()).map_err(|e| e.to_string())
        }, || {
            if let Some(original) = original {
                let mut source = fs::File::open(path).map_err(|e| e.to_string())?;
                let mut digest = blake3::Hasher::new();
                std::io::copy(&mut source, &mut digest).map_err(|e| e.to_string())?;
                if digest.finalize() != blake3::hash(original.as_bytes()) {
                    return Err("The document changed on disk. Reload it before saving.".into());
                }
            }
            Ok(())
        }, create_new)
    }).await.map_err(|e| e.to_string())?
}
 
#[command]
pub async fn get_app_data_dir(_app: AppHandle) -> Result<String, String> {
    dirs::config_dir()
        .map(|mut p| { p.push("filesUP"); p })
        .ok_or_else(|| "Cannot resolve config dir".to_string())
        .map(|p| p.to_string_lossy().to_string())
}
