use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;
use tauri::AppHandle;

// LLOG-T:TPNV — trace why P1 pinned validation fails (e.g. Pictures "Can't access this path")
/* LLOG-T:TPNV:start */
use crate::debug::debug_bundle;
fn log_pin(ev: &str, path: &str, note: String) {
    debug_bundle::log_event("PIN", ev, std::path::Path::new(path), &note);
}
/* LLOG-T:TPNV:end */

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct PinnedItem {
    #[serde(default)]
    pub id: String,
    pub name: String,
    pub path: String,
    #[serde(default)]
    pub icon: String,
    #[serde(default)]
    pub locked: bool,
    #[serde(default = "default_checked")]
    pub checked: bool,
    /// Windows OneDrive known-folder item: re-resolved on every load, never persisted
    #[serde(default)]
    pub dynamic: bool,
}

// Default value for checked field - defaults to true (visible)
fn default_checked() -> bool {
    true
}

#[derive(Debug, Serialize, Deserialize)]
pub struct PinnedListV1 {
    #[serde(default = "default_version")]
    pub version: u32,
    #[serde(default)]
    pub items: Vec<PinnedItem>,
}

// Default version
fn default_version() -> u32 {
    1
}

fn get_pinned_file_path(_app_handle: &AppHandle, os_key: &str) -> Result<PathBuf, String> {
    let dir = dirs::config_dir()
        .map(|mut p| { p.push("filesUP"); p })
        .ok_or_else(|| "Cannot resolve config dir".to_string())?;
    if !dir.exists() {
        std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    }
    let filename = format!("pinned_{}.json", os_key);
    Ok(dir.join(filename))
}

fn defaults_json() -> String {
    // Load OS-specific defaults from embedded template files
    match std::env::consts::OS {
        "windows" => include_str!("../templates/pinned_windows.json").to_string(),
        "macos" => include_str!("../templates/pinned_macos.json").to_string(),
        _ => include_str!("../templates/pinned_linux.json").to_string(), // Default to Linux for other Unix-like systems
    }
}

fn expand_home_token(path: &str) -> Result<String, String> {
    if path.contains("${HOME}") {
        match dirs::home_dir() {
            Some(home) => {
                let expanded = path.replace("${HOME}", &home.to_string_lossy());
                // Normalize path separators for the current OS
                let normalized = if cfg!(windows) {
                    expanded.replace('/', "\\")
                } else {
                    expanded.replace('\\', "/")
                };
                Ok(normalized)
            }
            None => Err("Unable to determine home directory".to_string()),
        }
    } else {
        // Still normalize separators for consistency
        let normalized = if cfg!(windows) {
            path.replace('/', "\\")
        } else {
            path.replace('\\', "/")
        };
        Ok(normalized)
    }
}

fn enforce_rules(list: &mut PinnedListV1) {
    // Remove duplicates by path (case-insensitive on Windows)
    let is_windows = std::env::consts::OS == "windows";
    let mut seen_paths = std::collections::HashSet::new();

    list.items.retain(|item| {
        let normalized = if is_windows {
            item.path.to_lowercase().replace('\\', "/")
        } else {
            item.path.replace('\\', "/")
        };

        let normalized = if normalized.len() > 1 && normalized.ends_with('/') {
            &normalized[..normalized.len() - 1]
        } else {
            &normalized
        };

        seen_paths.insert(normalized.to_string())
    });

    // Locked items must be checked
    for item in &mut list.items {
        if item.locked {
            item.checked = true;
        }
    }
}

/// OneDrive root candidates from env vars (set by the OneDrive client when signed in).
/// Covers both consumer ("OneDrive", "OneDriveConsumer") and business ("OneDriveCommercial").
fn onedrive_roots() -> Vec<PathBuf> {
    let mut roots: Vec<PathBuf> = Vec::new();
    for key in ["OneDrive", "OneDriveConsumer", "OneDriveCommercial"] {
        if let Ok(v) = std::env::var(key) {
            if v.is_empty() {
                continue;
            }
            let candidate = PathBuf::from(&v);
            let already = roots
                .iter()
                .any(|r| r.to_string_lossy().to_lowercase() == v.to_lowercase());
            if !already {
                roots.push(candidate);
            }
        }
    }
    roots
}

fn is_under_onedrive(path: &std::path::Path, roots: &[PathBuf]) -> bool {
    let pl = path.to_string_lossy().to_lowercase();
    roots.iter().any(|r| {
        let rl = r.to_string_lossy().to_lowercase();
        let rl = rl.trim_end_matches('\\');
        pl == rl || pl.starts_with(&format!("{}\\", rl))
    })
}

/// Append OneDrive-synced known folders to the pinned list (Windows only).
/// dirs::*_dir() resolves via SHGetKnownFolderPath, so KFM-redirected folders
/// (Documents/Pictures/Music/Videos living inside OneDrive) are returned with
/// their real path. Items are dynamic: re-resolved on every load, never saved.
fn append_onedrive_items(list: &mut PinnedListV1) {
    if std::env::consts::OS != "windows" {
        return;
    }
    let roots = onedrive_roots();
    if roots.is_empty() {
        return; // OneDrive not signed in / not installed → nothing to add
    }
    let home = dirs::home_dir();
    let folders: [(&str, &str, Option<PathBuf>); 4] = [
        ("Documents", "documents", dirs::document_dir()),
        ("Pictures", "pictures", dirs::picture_dir()),
        ("Music", "music", dirs::audio_dir()),
        ("Videos", "videos", dirs::video_dir()),
    ];
    for (label, icon, resolved) in folders {
        let Some(dir) = resolved else { continue };
        if !dir.is_dir() || !is_under_onedrive(&dir, &roots) {
            continue; // not synced into OneDrive → not an OneDrive item
        }
        // When the local (non-redirected) twin still exists, disambiguate the label
        let name = match &home {
            Some(h) if h.join(label).is_dir() => format!("{} (OneDrive)", label),
            _ => label.to_string(),
        };
        log_pin(
            "TPN7",
            &dir.to_string_lossy(),
            format!("dynamic onedrive name={}", name),
        ); // LLOG-T:TPNV
        list.items.push(PinnedItem {
            id: format!("onedrive-{}", label.to_lowercase()),
            name,
            path: dir.to_string_lossy().to_string(),
            icon: icon.to_string(),
            locked: false,
            checked: true,
            dynamic: true,
        });
    }
}

/// OneDrive root paths for the frontend (cloud indicator on Recent items).
/// Same env-var sources as the dynamic pinned items — consumer + business.
#[tauri::command]
pub fn get_onedrive_roots() -> Vec<String> {
    onedrive_roots()
        .into_iter()
        .map(|p| p.to_string_lossy().to_string())
        .collect()
}

#[tauri::command]
pub async fn load_pinned_list(
    app_handle: AppHandle,
    os_key: String,
) -> Result<PinnedListV1, String> {
    let file_path = get_pinned_file_path(&app_handle, &os_key)?;

    let content = match fs::read_to_string(&file_path) {
        Ok(content) => content,
        Err(_) => {
            // File doesn't exist, create it with defaults
            let defaults = defaults_json();
            if let Some(parent) = file_path.parent() {
                let _ = fs::create_dir_all(parent);
            }
            let _ = fs::write(&file_path, &defaults);
            defaults
        }
    };

    let mut parsed: PinnedListV1 = serde_json::from_str(&content)
        .unwrap_or_else(|_| serde_json::from_str(&defaults_json()).unwrap());

    // Expand ${HOME} tokens in paths
    for item in &mut parsed.items {
        match expand_home_token(&item.path) {
            Ok(expanded) => item.path = expanded,
            Err(_) => {
                // Keep original path if expansion fails
            }
        }
    }

    // Windows: append OneDrive-synced known folders (KFM-aware, dynamic — never persisted)
    append_onedrive_items(&mut parsed);

    // Enforce business rules (also dedups dynamic items against pinned paths)
    enforce_rules(&mut parsed);

    Ok(parsed)
}

#[tauri::command]
pub async fn save_pinned_list(
    app_handle: AppHandle,
    os_key: String,
    mut list: PinnedListV1,
    _is_windows: bool, // For consistency with frontend
) -> Result<(), String> {
    let file_path = get_pinned_file_path(&app_handle, &os_key)?;

    // Enforce business rules before saving; dynamic (OneDrive) items are never persisted
    enforce_rules(&mut list);
    list.items.retain(|i| !i.dynamic);

    // Serialize and save atomically
    let json = serde_json::to_string_pretty(&list)
        .map_err(|e| format!("Failed to serialize pinned list: {}", e))?;

    // Atomic write using temp file
    let temp_path = file_path.with_extension("tmp");
    fs::write(&temp_path, json).map_err(|e| format!("Failed to write temp file: {}", e))?;

    fs::rename(&temp_path, &file_path).map_err(|e| format!("Failed to move temp file: {}", e))?;

    Ok(())
}

#[tauri::command]
pub async fn validate_pinned_path(path: String) -> Result<bool, String> {
    let expanded = expand_home_token(&path)?;
    log_pin("TPN1", &expanded, format!("raw={}", path)); // LLOG-T:TPNV

    if !std::path::Path::new(&expanded).exists() {
        log_pin("TPN4", &expanded, "NOT_EXISTS".to_string()); // LLOG-T:TPNV
        return Err("Folder not found".to_string());
    }

    if !std::path::Path::new(&expanded).is_dir() {
        log_pin("TPN5", &expanded, "NOT_A_DIR".to_string()); // LLOG-T:TPNV
        return Err("This is not a folder".to_string());
    }

    log_pin("TPN2", &expanded, "validate ok".to_string()); // LLOG-T:TPNV
    Ok(true)
}

/// Batch existence check for pinned paths.
/// Runs fs checks on a blocking thread so the async IPC handler never blocks.
#[tauri::command]
pub async fn validate_pinned_paths(paths: Vec<String>) -> Result<Vec<bool>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        paths
            .iter()
            .map(|p| {
                match expand_home_token(p) {
                    Ok(expanded) => {
                        let path = std::path::Path::new(&expanded);
                        let ok = path.exists() && path.is_dir();
                        log_pin(
                            if ok { "TPN2" } else { "TPN4" },
                            &expanded,
                            "batch".to_string(),
                        ); // LLOG-T:TPNV
                        ok
                    }
                    Err(_) => false,
                }
            })
            .collect()
    })
    .await
    .map_err(|e| e.to_string())
}
