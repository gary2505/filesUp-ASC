// =============================================
// File Operations with Progress & Cancellation
// =============================================
//
// USED BY:
//   Frontend:
//   - src/lib/P2/parts/deleteWorkflow.ts (delete operations)
//   - src/lib/P2/parts/clipboard.ts (paste operations, pasteAndWait)
//   - src/lib/P2/parts/folderTreePanelClipboard.ts (paste orchestration)
//   - src/lib/P2/parts/deleteSnackbarStore.ts (progress tracking)
//   - src/lib/P2/parts/conflictService.ts (conflict resolution)
//
// PURPOSE:
//   Modern file operations backend with progress tracking, partial success handling,
//   and cancellation support. Handles:
//   - Delete operations (trash/permanent) with resilient error handling
//   - Clipboard paste operations with conflict resolution
//   - Progress event emission for frontend snackbars/dialogs
//   - Partial success tracking (some files succeed, some fail)
//
// TRIGGER:
//   1. User presses Delete key → deleteWorkflow.ts → delete_to_trash/delete_permanent
//   2. User pastes files → clipboard.ts → paste_from_clipboard
//   3. User cancels operation → cancel_file_operation
//   4. Conflict detection → probe_single_conflict
//
// EVENT FLOW:
//   Delete:
//     1. Frontend calls delete_to_trash(paths, jobId) or delete_permanent(paths, jobId)
//     2. Backend emits fu:ops:progress events (preparing → delete → done/error/cancelled)
//     3. Backend iterates through paths, classifies errors (fatal vs non-fatal)
//     4. Non-fatal errors (locked files, missing files) → push to failed[], continue
//     5. Fatal errors (disk I/O) → abort entire operation
//     6. Return DeleteSummary { deleted: Vec<String>, failed: Vec<FailedItem> }
//     7. Frontend shows partial success: toast for failures, snackbar for successes
//
//   Paste:
//     1. Frontend calls paste_from_clipboard(req) with target_dir and collision policy
//     2. Backend scans clipboard, emits progress (scan → copy/move → done)
//     3. Handles conflicts per policy (Overwrite, Skip, SmartRename)
//     4. Returns operation ID for tracking
//     5. Frontend listens to fu:ops:progress for updates
//
//   Cancel:
//     1. User clicks cancel during operation
//     2. Frontend calls cancel_file_operation(opId)
//     3. Backend sets abort flag in AbortFlags
//     4. Operation checks flag between items, emits 'cancelled' event if set
//     5. Note: Windows Shell operations cannot be interrupted mid-file
//
// FUNCTIONS:
//   Tauri Commands (exposed to frontend):
//   - probe_single_conflict(src_path, target_dir, desired_name)
//     → ConflictProbeResult: Check if paste would conflict
//   - paste_from_clipboard(app, clip, aborts, req)
//     → String: Execute paste operation, return op_id
//   - cancel_file_operation(aborts, op_id)
//     → (): Set abort flag for running operation
//   - delete_to_trash(app, aborts, paths, job_id)
//     → DeleteSummary: Move to Recycle Bin with partial success
//   - delete_permanent(app, aborts, paths, job_id)
//     → DeleteSummary: Permanently delete with partial success
//
//   Helper Functions (internal):
//   - classify_delete_error(path, msg) → (FailedItem, is_fatal)
//     Classify errors: access-denied, not-found, io-error, unknown
//   - clear_readonly_recursive(path) → io::Result<()>
//     Remove read-only flag on Windows for deletion
//   - delete_path_to_trash_windows(path) → Result<(), String>
//     Windows-specific Shell API for preserving folder structure
//   - delete_path_to_trash_with_retry(path) → Result<(), String>
//     Try delete with retry after clearing readonly flag
//   - smart_rename_path(dest) → PathBuf
//     Generate "file (1).txt", "file (2).txt" for conflicts
//   - resolve_destination(dst_dir, src, collision, override_name) → PathBuf
//     Determine final destination based on collision policy
//   - collect_file_facts(path) → Option<FileFacts>
//     Get size, modified time, dimensions for conflict dialogs
//   - modified_ms(meta) → Option<u64>
//     Extract modification timestamp
//   - ensure_dir(path) → Result<(), String>
//     Create directory recursively
//
// KEY FEATURES:
//   ✅ Partial success: Some files succeed even if others fail
//   ✅ Error classification: Fatal vs non-fatal errors
//   ✅ Progress tracking: Real-time updates via fu:ops:progress
//   ✅ Cancellation: Cooperative cancellation between items
//   ✅ Windows integration: SHFileOperation preserves folder structure
//   ✅ Conflict resolution: Overwrite, Skip, SmartRename policies
//   ✅ Retry logic: Clear readonly and retry on access denied
//
// TYPES:
//   - FailedItem: { path, code, message } - Failed operation details
//   - DeleteSummary: { deleted: Vec, failed: Vec } - Partial success result
//   - ConflictProbeResult: Conflict detection info for dialogs
//   - CollisionPolicy: Overwrite | Skip | SmartRename
//   - AbortFlags: Shared state for operation cancellation
//
// STATUS: ✅ ACTIVE (Current implementation, GPT5 refactored)
// =============================================
use crate::ops::clipboard::{ClipKind, Clipboard, ClipboardState};
use crate::ops::progress::{emit_progress, ProgressEvent};
use image::image_dimensions;
use parking_lot::Mutex;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::ffi::OsString;
use std::fs;
use std::io;
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::UNIX_EPOCH;
use tauri::Manager;
use tokio::sync::RwLock;
use trash::Error as TrashError;
use uuid::Uuid;
use walkdir::WalkDir;

#[cfg(windows)]
use crate::ops::win_delete;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FailedItem {
    pub path: String,
    /// 'access-denied' | 'not-found' | 'io-error' | 'unknown'
    pub code: String,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DeleteSummary {
    pub deleted: Vec<String>,
    pub failed: Vec<FailedItem>,
}

/// Classify an error string into (FailedItem, fatal?)
fn classify_delete_error(path: &Path, msg: &str) -> (FailedItem, bool) {
    let lower = msg.to_lowercase();

    let code = if lower.contains("already-missing")
        || lower.contains("not found")
        || lower.contains("no such file")
        || lower.contains("does not exist")
        || lower.contains("cannot find the file")
        || lower.contains("cannot find the path")
    {
        "not-found"
    } else if lower.contains("couldnotaccess")
        || lower.contains("access is denied")
        || lower.contains("permission denied")
        || lower.contains("in use")
        || lower.contains("being used")
        || lower.contains("share violation")
        || lower.contains("sharing violation")
        || lower.contains("locked")
    {
        "access-denied"
    } else if lower.contains("i/o error")
        || lower.contains("io error")
        || lower.contains("device is not ready")
        || lower.contains("crc error")
        || lower.contains("data error")
    {
        "io-error"
    } else {
        "unknown"
    }
    .to_string();

    // Only disk I/O style errors are treated as fatal
    let fatal = code == "io-error";

    let item = FailedItem {
        path: path.display().to_string(),
        code,
        message: msg.to_string(),
    };

    (item, fatal)
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub enum CollisionPolicy {
    Overwrite,
    Skip,
    SmartRename,
}

#[derive(Debug, Clone, Deserialize, Default)]
#[serde(rename_all = "kebab-case")]
pub enum RenamePattern {
    #[default]
    OsDefault,
    NameN,         // file(2).txt
    NameCopyN,     // fileCopy2.txt
    NameParenN,    // file2.txt
    NamePaddedN,   // file 001.txt
    NameDashN,     // file - 2.txt
}

#[derive(Debug, Deserialize)]
pub struct PasteRequest {
    pub target_dir: PathBuf,
    #[serde(default)]
    pub move_instead_of_copy: bool,
    pub collision: CollisionPolicy,
    #[serde(default)]
    pub target_name_override: Option<String>,
    #[serde(default)]
    pub rename_pattern: RenamePattern,
}

#[derive(Debug, Serialize)]
pub struct FileFacts {
    pub size: u64,
    pub modified_ms: u64,
    pub is_dir: bool,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub owner: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct ConflictProbeResult {
    pub filename: String,
    pub src_folder: String,
    pub dst_folder: String,
    pub exists: bool,
    pub src: Option<FileFacts>,
    pub dst: Option<FileFacts>,
    pub suggested_name: Option<String>,
}

#[derive(Default)]
pub struct AbortFlags(pub RwLock<HashSet<String>>);

impl AbortFlags {
    pub async fn set(&self, id: &str) {
        self.0.write().await.insert(id.to_string());
    }
    pub async fn is_set(&self, id: &str) -> bool {
        self.0.read().await.contains(id)
    }
    #[allow(dead_code)]
    pub async fn clear(&self, id: &str) {
        self.0.write().await.remove(id);
    }
}

#[cfg(windows)]
fn clear_readonly_recursive(path: &Path) -> io::Result<()> {
    let metadata = fs::symlink_metadata(path)?;
    let mut perms = metadata.permissions();
    if perms.readonly() {
        perms.set_readonly(false);
        fs::set_permissions(path, perms)?;
    }

    if metadata.is_dir() {
        for entry in fs::read_dir(path)? {
            let entry = entry?;
            clear_readonly_recursive(&entry.path())?;
        }
    }

    Ok(())
}

#[cfg(not(windows))]
fn clear_readonly_recursive(_path: &Path) -> io::Result<()> {
    Ok(())
}

/// Windows-specific implementation using Shell32 SHFileOperation
/// This preserves folder structure in Recycle Bin (unlike trash crate)
#[cfg(windows)]
fn delete_path_to_trash_windows(path: &Path) -> Result<(), String> {
    use std::os::windows::ffi::OsStrExt;
    use std::ffi::OsStr;
    use winapi::um::shellapi::{SHFileOperationW, SHFILEOPSTRUCTW, FO_DELETE, FOF_ALLOWUNDO, FOF_NOCONFIRMATION, FOF_SILENT};

    // Convert path to wide string (Windows UTF-16)
    let wide_path: Vec<u16> = OsStr::new(path.to_str().ok_or("Invalid path")?)
        .encode_wide()
        .chain(std::iter::once(0)) // Null terminator
        .chain(std::iter::once(0)) // Double null terminator (required by SHFileOperation)
        .collect();

    let mut file_op = SHFILEOPSTRUCTW {
        hwnd: std::ptr::null_mut(),
        wFunc: FO_DELETE as u32,
        pFrom: wide_path.as_ptr(),
        pTo: std::ptr::null(),
        fFlags: FOF_ALLOWUNDO | FOF_NOCONFIRMATION | FOF_SILENT,
        fAnyOperationsAborted: 0,
        hNameMappings: std::ptr::null_mut(),
        lpszProgressTitle: std::ptr::null(),
    };

    unsafe {
        let result = SHFileOperationW(&mut file_op);
        if result == 0 && file_op.fAnyOperationsAborted == 0 {
            eprintln!("[delete_to_trash] ✅ Windows Shell moved to Recycle Bin: {}", path.display());
            Ok(())
        } else {
            eprintln!("[delete_to_trash] ❌ SHFileOperation failed: code {}, aborted: {}, path: {}", result, file_op.fAnyOperationsAborted, path.display());
            Err(format!("SHFileOperation failed: code {}, aborted: {}", result, file_op.fAnyOperationsAborted))
        }
    }
}

fn delete_path_to_trash_with_retry(path: &Path) -> Result<(), String> {
    eprintln!("[delete_to_trash] 🔍 Attempting trash: {}", path.display());
    
    // ✅ Use Windows-specific implementation to preserve folder structure
    #[cfg(windows)]
    {
        match delete_path_to_trash_windows(path) {
            Ok(()) => return Ok(()),
            Err(err) => {
                eprintln!("[delete_to_trash] ⚠️ Windows Shell failed, trying trash crate: {}", err);
            }
        }
    }
    
    // Fallback: Use trash crate (for non-Windows or if Windows method fails)
    match trash::delete(path) {
        Ok(()) => Ok(()),
        Err(err) => {
            // Error logging disabled to reduce noise

            match &err {
                TrashError::CouldNotAccess { .. } => {
                    let exists_now = path.exists();
                    if !exists_now {
                        return Err(format!(
                            "CouldNotAccess:already-missing: {}",
                            path.display()
                        ));
                    }

                    #[cfg(windows)]
                    {
                        if let Err(attr_err) = clear_readonly_recursive(path) {
                            return Err(format!(
                                "CouldNotAccess:access-denied-clear-failed: {} ({})",
                                path.display(),
                                attr_err
                            ));
                        }

                        match trash::delete(path) {
                            Ok(()) => Ok(()),
                            Err(retry_err) => {
                                Err(format!(
                                    "CouldNotAccess:access-denied-after-retry: {} ({})",
                                    path.display(),
                                    retry_err
                                ))
                            }
                        }
                    }

                    #[cfg(not(windows))]
                    {
                        Err(format!(
                            "CouldNotAccess:access-denied: {} ({})",
                            path.display(),
                            err
                        ))
                    }
                }
                other => Err(format!(
                    "TrashError:{}: {} ({:?})",
                    std::any::type_name::<TrashError>(),
                    path.display(),
                    other
                )),
            }
        }
    }
}

fn modified_ms(meta: &fs::Metadata) -> Option<u64> {
    meta.modified()
        .ok()
        .and_then(|ts| ts.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_millis() as u64)
}

fn collect_file_facts(path: &Path) -> Option<FileFacts> {
    let meta = fs::metadata(path).ok()?;
    let is_dir = meta.is_dir();
    let mut width = None;
    let mut height = None;

    if !is_dir {
        if let Ok((w, h)) = image_dimensions(path) {
            width = Some(w);
            height = Some(h);
        }
    }

    Some(FileFacts {
        size: if is_dir { 0 } else { meta.len() },
        modified_ms: modified_ms(&meta).unwrap_or(0),
        is_dir,
        width,
        height,
        owner: None,
    })
}

#[tauri::command]
pub fn probe_single_conflict(
    src_path: String,
    target_dir: String,
    desired_name: Option<String>,
) -> Result<ConflictProbeResult, String> {
    let src_path_buf = PathBuf::from(&src_path);
    if !src_path_buf.exists() {
        return Err(format!("Source path does not exist: {src_path}"));
    }

    let dst_dir = PathBuf::from(&target_dir);

    let filename = desired_name
        .filter(|s| !s.is_empty())
        .or_else(|| {
            src_path_buf
                .file_name()
                .and_then(|s| s.to_str())
                .map(|s| s.to_string())
        })
        .ok_or_else(|| "Unable to determine filename".to_string())?;

    // Sanitize: strip drive-letter prefix (e.g. "D:big-5-7GB" → "big-5-7GB")
    // This can happen when clipboard stores drive-relative paths without backslash
    let filename = if filename.len() > 2 && filename.as_bytes()[1] == b':' {
        let ch = filename.as_bytes()[0];
        if ch.is_ascii_alphabetic() {
            filename[2..].to_string()
        } else {
            filename
        }
    } else {
        filename
    };

    let target_path = dst_dir.join(&filename);
    let exists = target_path.exists();
    let suggested_name = if exists {
        smart_rename_path(&target_path, &RenamePattern::OsDefault)
            .file_name()
            .and_then(|s| s.to_str())
            .map(|s| s.to_string())
    } else {
        None
    };

    let src_folder = src_path_buf
        .parent()
        .map(|p| p.to_string_lossy().to_string())
        .unwrap_or_else(|| String::new());
    let dst_folder = dst_dir.to_string_lossy().to_string();

    Ok(ConflictProbeResult {
        filename,
        src_folder,
        dst_folder,
        exists,
        src: collect_file_facts(&src_path_buf),
        dst: if exists {
            collect_file_facts(&target_path)
        } else {
            None
        },
        suggested_name,
    })
}

fn smart_rename_path(dest: &Path, pattern: &RenamePattern) -> PathBuf {
    let parent = dest.parent().unwrap_or_else(|| Path::new("."));
    let stem = dest.file_stem().and_then(|s| s.to_str()).unwrap_or("");
    let ext = dest.extension().and_then(|s| s.to_str()).unwrap_or("");

    for i in 1..10_000 {
        let new_stem = match pattern {
            RenamePattern::OsDefault | RenamePattern::NameN => {
                // Windows default: "file (2)" with space
                format!("{} ({})", stem, i)
            }
            RenamePattern::NameCopyN => {
                // Mac/Linux style: "fileCopy2"
                format!("{}Copy{}", stem, i)
            }
            RenamePattern::NameParenN => {
                // No space, no parens: "file2"
                format!("{}{}", stem, i)
            }
            RenamePattern::NamePaddedN => {
                // Padded: "file 001"
                format!("{} {:03}", stem, i)
            }
            RenamePattern::NameDashN => {
                // Dash: "file - 2"
                format!("{} - {}", stem, i)
            }
        };
        
        let candidate = if ext.is_empty() {
            parent.join(&new_stem)
        } else {
            parent.join(format!("{}.{}", new_stem, ext))
        };
        if !candidate.exists() {
            return candidate;
        }
    }
    dest.to_path_buf()
}

async fn ensure_dir(path: &Path) -> Result<(), String> {
    tokio::fs::create_dir_all(path)
        .await
        .map_err(|e| e.to_string())
}

fn resolve_destination(
    dst_dir: &Path,
    src: &Path,
    collision: &CollisionPolicy,
    override_name: Option<&str>,
    pattern: &RenamePattern,
) -> PathBuf {
    let base: OsString = match override_name {
        Some(name) => OsString::from(name),
        None => src
            .file_name()
            .map(|s| s.to_os_string())
            .unwrap_or_else(OsString::new),
    };

    let mut dest = dst_dir.join(base);

    if dest.exists() {
        match collision {
            CollisionPolicy::Overwrite => { /* keep dest, will overwrite */ }
            CollisionPolicy::Skip => { /* caller will skip */ }
            CollisionPolicy::SmartRename => {
                dest = smart_rename_path(&dest, pattern);
            }
        }
    }
    dest
}

fn parent_dir_for_common_ancestor<'a>(path: &'a Path) -> &'a Path {
    path.parent().unwrap_or(path)
}

fn shared_ancestor_dir(paths: &[&Path]) -> Option<PathBuf> {
    let first = *paths.first()?;
    let mut common_components: Vec<Component<'_>> = parent_dir_for_common_ancestor(first)
        .components()
        .collect();

    for path in paths.iter().skip(1) {
        let components: Vec<Component<'_>> = parent_dir_for_common_ancestor(path)
            .components()
            .collect();
        let keep_len = common_components
            .iter()
            .zip(components.iter())
            .take_while(|(left, right)| left.as_os_str() == right.as_os_str())
            .count();
        common_components.truncate(keep_len);
        if common_components.is_empty() {
            break;
        }
    }

    if common_components.is_empty() {
        return None;
    }

    let mut ancestor = PathBuf::new();
    for component in common_components {
        ancestor.push(component.as_os_str());
    }
    Some(ancestor)
}

fn sanitize_root_label(label: &str) -> String {
    label
        .trim_end_matches(['\\', '/', ':'])
        .replace(['\\', '/', ':', '$'], "_")
}

fn fallback_multi_item_relative_path(path: &Path) -> PathBuf {
    let mut relative = PathBuf::new();
    let mut components = path.components();

    if let Some(first) = components.next() {
        match first {
            Component::Prefix(prefix) => {
                let label = sanitize_root_label(&prefix.as_os_str().to_string_lossy());
                if !label.is_empty() {
                    relative.push(label);
                }
            }
            Component::RootDir => {}
            other => relative.push(other.as_os_str()),
        }
    }

    for component in components {
        match component {
            Component::RootDir => {}
            other => relative.push(other.as_os_str()),
        }
    }

    if relative.as_os_str().is_empty() {
        if let Some(name) = path.file_name() {
            relative.push(name);
        }
    }

    relative
}

// 🔍 SEARCH: "paste common ancestor" | "multi item relative dest"
// CRITICAL for next agent:
// 1) Multi-item paste must strip the shared ancestor DIRECTORY, not just the drive prefix.
// 2) Same-parent siblings paste flat; mixed-parent roots preserve only the folders below the shared ancestor.
// 3) The returned path here must stay relative so target_dir.join(...) never drops the destination root.
fn multi_item_relative_dest_path(src: &Path, common_ancestor: Option<&Path>) -> PathBuf {
    if let Some(ancestor) = common_ancestor {
        if let Ok(relative) = src.strip_prefix(ancestor) {
            if !relative.as_os_str().is_empty() {
                return relative.to_path_buf();
            }
        }
    }

    fallback_multi_item_relative_path(src)
}

#[tauri::command]
pub async fn paste_from_clipboard(
    app: tauri::AppHandle,
    clip: tauri::State<'_, ClipboardState>,
    req: PasteRequest,
) -> Result<String, String> {
    let op_id = Uuid::new_v4().to_string();
    let clipboard = clip.0.lock().clone();

    if clipboard.items.is_empty() || clipboard.kind.is_none() {
        return Err("Clipboard is empty".into());
    }

    // ðŸ” SEARCH: "paste background spawn" â€” return opId immediately, copy in background
    let clip_arc = clip.0.clone();
    let app_clone = app.clone();
    let op_id_clone = op_id.clone();
    let app_watcher = app.clone();
    let op_id_watcher = op_id.clone();

    let main_handle = tokio::spawn(async move {
        execute_paste_work(app_clone, clip_arc, op_id_clone, clipboard, req).await;
    });

    tokio::spawn(async move {
        match main_handle.await {
            Ok(()) => {}
            Err(e) => {
                let msg = if e.is_panic() {
                    let info = e.try_into_panic()
                        .ok()
                        .and_then(|p| p.downcast_ref::<String>().cloned())
                        .unwrap_or_else(|| "unknown panic".into());
                    format!("Paste task panicked: {}", info)
                } else {
                    format!("Paste task cancelled: {}", e)
                };
                emit_progress(&app_watcher, ProgressEvent {
                    op_id: op_id_watcher,
                    phase: "error".into(),
                    current: 0, total: 0,
                    item: None, message: Some(msg),
                    size_bytes: None,
                });
            }
        }
    });

    Ok(op_id)
}

fn copy_error_message(error: &io::Error, copying: bool) -> String {
    // Windows ERROR_CLOUD_FILE_PROVIDER_TERMINATED
    if copying && cfg!(windows) && error.raw_os_error() == Some(404) {
        return "OneDrive couldn’t download the file to copy it. Check that OneDrive is running and syncing, then try again.".into();
    }
    error.to_string()
}

async fn execute_paste_work(
    app: tauri::AppHandle,
    clip: Arc<Mutex<Clipboard>>,
    op_id: String,
    clipboard: Clipboard,
    req: PasteRequest,
) {
    let PasteRequest { target_dir, move_instead_of_copy, collision, target_name_override, rename_pattern } = req;

    if let Err(e) = ensure_dir(&target_dir).await {
        emit_progress(&app, ProgressEvent { op_id: op_id.clone(), phase: "error".into(), current: 0, total: 0, item: None, message: Some(format!("Failed to create target directory: {}", e)), size_bytes: None });
        return;
    }

    let mut total: u64 = 0;
    for it in &clipboard.items {
        if it.path.is_dir() {
            // 🔍 SEARCH: "follow_links(true) in total counting"
            // CRITICAL for next agent: must match copy-phase WalkDir which uses follow_links(true).
            // follow_links(true) ensures symlink/junction directory contents are counted AND copied.
            for (idx, entry) in WalkDir::new(&it.path).follow_links(true).into_iter().enumerate() {
                if let Some(a) = app.try_state::<AbortFlags>() { if a.is_set(&op_id).await {
                        emit_progress(&app, ProgressEvent { op_id: op_id.clone(), phase: "cancelled".into(), current: 0, total: 0, item: None, message: Some("Operation cancelled".into()), size_bytes: None });
                        return;
                    }
                }
                if let Ok(e) = entry {
                    if idx == 0 { continue; }
                    if e.path().is_file() || e.path().is_dir() { total += 1; }
                }
            }
            total += 1;
        } else {
            total += 1;
        }
    }

    emit_progress(&app, ProgressEvent { op_id: op_id.clone(), phase: "scan".into(), current: 0, total, item: None, message: None, size_bytes: None });

    let mut processed = 0u64;
    let move_mode = matches!(clipboard.kind, Some(ClipKind::Cut)) && move_instead_of_copy;
    let override_name = if clipboard.items.len() == 1 { target_name_override.as_deref() } else { None };

    let actual_paths: Vec<&Path> = clipboard.items.iter()
        .filter_map(|it| { let s = it.path.to_str()?; if !s.starts_with('-') { Some(it.path.as_path()) } else { None } })
        .collect();
    let common_ancestor = if actual_paths.len() > 1 { shared_ancestor_dir(&actual_paths) } else { None };

    // SEARCH: "emit_err macro" - avoids borrow-checker issues with capturing processed
    macro_rules! emit_err {
        ($msg:expr) => {
            emit_progress(&app, ProgressEvent { op_id: op_id.clone(), phase: "error".into(), current: processed, total, item: None, message: Some($msg), size_bytes: None });
        };
    }

    for it in &clipboard.items {
        if let Some(a) = app.try_state::<AbortFlags>() { if a.is_set(&op_id).await {
                emit_progress(&app, ProgressEvent { op_id: op_id.clone(), phase: "cancelled".into(), current: processed, total, item: None, message: Some("Operation cancelled".into()), size_bytes: None });
                return;
            }
        }
        if it.path.to_str().map(|s| s.starts_with('-')).unwrap_or(false) { continue; }

        let src = &it.path;
        let dest = if actual_paths.len() > 1 {
            let rel_path = multi_item_relative_dest_path(src, common_ancestor.as_deref());
            let final_dest = target_dir.join(&rel_path);
            // 🔍 SEARCH: "no pre-create parent dir" — removed redundant create_dir_all(parent)
            // CRITICAL for next agent:
            // Do NOT pre-create parent directories here. The dir/file copy branches below
            // already handle parent creation via create_dir_all(&dest) / create_dir_all(dest.parent()).
            // Pre-creating parents here creates empty directories NOT counted in `total`,
            // inflating the destination folder count (e.g. 6721 → 7433 = +712 empty dirs).
            // Also, pre-creation can cause subsequent clipboard items to see a conflict
            // (Skip/Overwrite) on a path that was only a transient parent.
            final_dest
        } else {
            resolve_destination(&target_dir, src, &collision, override_name, &rename_pattern)
        };

        if src.is_dir() {
            fn norm_str(p: &Path) -> String { p.to_string_lossy().to_lowercase().replace('/', "\\").trim_end_matches('\\').to_string() }
            let src_norm = norm_str(src);
            let tgt_norm = norm_str(&target_dir);
            if tgt_norm == src_norm || tgt_norm.starts_with(&format!("{}\\", src_norm)) { emit_err!(format!("Cannot paste folder into itself or a subfolder: {} -> {}", src.display(), target_dir.display())); return; }
        }
        if src.is_dir() {
            let base_name = match override_name { Some(n) => OsString::from(n), None => src.file_name().map(|s| s.to_os_string()).unwrap_or_else(OsString::new) };
            let potential_dest = target_dir.join(&base_name);
            if is_descendant(&potential_dest, src) { emit_err!(format!("Cannot paste folder into itself: {} -> {}", src.display(), potential_dest.display())); return; }
            if potential_dest.exists() && potential_dest.is_dir() && (is_descendant(&potential_dest, src) || is_descendant(src, &potential_dest)) { emit_err!(format!("Cannot create nested copies: {}", src.display())); return; }
        }
        if src.is_dir() && is_descendant(&dest, src) { emit_err!(format!("Cannot paste folder into itself: {}", src.display())); return; }
        if src.is_dir() {
            const MAX_D: usize = 20; let mut md: usize = 0; let mut _sc: usize = 0; const SL: usize = 1000;
            for entry in WalkDir::new(src).follow_links(false).into_iter().take(SL) {
                if let Ok(e) = entry { let d = e.depth(); if d > md { md = d; } _sc += 1; if md > MAX_D { emit_err!(format!("Corrupted source folder (depth {}): {}", md, src.display())); return; } }
            }
        }

        if src.is_file() {
            if dest.exists() && matches!(collision, CollisionPolicy::Skip) { continue; }
            if let Some(parent) = dest.parent() { if !parent.exists() { if let Err(e) = tokio::fs::create_dir_all(parent).await { emit_err!(e.to_string()); return; } } }
            let file_size = tokio::fs::metadata(src).await.map(|m| m.len()).unwrap_or(0);
            if let Err(e) = tokio::fs::copy(src, &dest).await { emit_err!(copy_error_message(&e, !move_mode)); return; }
            processed += 1;
            emit_progress(&app, ProgressEvent { op_id: op_id.clone(), phase: if move_mode { "move" } else { "copy" }.into(), current: processed, total, item: Some(dest.display().to_string()), message: None, size_bytes: Some(file_size) });
            if move_mode { let _ = tokio::fs::remove_file(src).await; }
        } else if src.is_dir() {
            if dest.exists() && matches!(collision, CollisionPolicy::Skip) { continue; }
            if dest.exists() && matches!(collision, CollisionPolicy::Overwrite) { if let Err(e) = tokio::fs::remove_dir_all(&dest).await { emit_err!(e.to_string()); return; } }
            if let Err(e) = tokio::fs::create_dir_all(&dest).await { emit_err!(e.to_string()); return; }
            // 🔍 SEARCH: "follow_links(true) in dir copy"
            // CRITICAL for next agent: follow_links(true) ensures symlink/junction directory
            // contents are walked and copied. Without this, symlinked dirs become empty at destination.
            for entry in WalkDir::new(src).follow_links(true) {
                if let Some(a) = app.try_state::<AbortFlags>() { if a.is_set(&op_id).await { emit_progress(&app, ProgressEvent { op_id: op_id.clone(), phase: "cancelled".into(), current: processed, total, item: None, message: Some("Operation cancelled".into()), size_bytes: None }); return; } }
                let entry = match entry { Ok(e) => e, Err(e) => { emit_err!(e.to_string()); return; } };
                let ep = entry.path(); let rp = ep.strip_prefix(src).unwrap_or(ep); let tp = dest.join(rp);
                if ep.is_dir() {
                    if let Err(e) = tokio::fs::create_dir_all(&tp).await { emit_err!(e.to_string()); return; }
                    processed += 1;
                    emit_progress(&app, ProgressEvent { op_id: op_id.clone(), phase: if move_mode { "move" } else { "copy" }.into(), current: processed, total, item: Some(tp.display().to_string()), message: None, size_bytes: None });
                } else if ep.is_file() {
                    if let Some(p) = tp.parent() { if let Err(e) = tokio::fs::create_dir_all(p).await { emit_err!(e.to_string()); return; } }
                    let fs = tokio::fs::metadata(ep).await.map(|m| m.len()).unwrap_or(0);
                    if let Err(e) = tokio::fs::copy(ep, &tp).await { emit_err!(copy_error_message(&e, !move_mode)); return; }
                    processed += 1;
                    emit_progress(&app, ProgressEvent { op_id: op_id.clone(), phase: if move_mode { "move" } else { "copy" }.into(), current: processed, total, item: Some(tp.display().to_string()), message: None, size_bytes: Some(fs) });
                }
            }
            if move_mode { let _ = tokio::fs::remove_dir_all(src).await; }
        }
    }

    if move_mode { let mut g = clip.lock(); g.kind = None; g.items.clear(); }
    emit_progress(&app, ProgressEvent { op_id: op_id.clone(), phase: "done".into(), current: processed, total, item: None, message: None, size_bytes: None });
}

#[tauri::command]
pub async fn cancel_file_operation(
    aborts: tauri::State<'_, AbortFlags>,
    op_id: String,
) -> Result<(), String> {
    aborts.set(&op_id).await;
    Ok(())
}

#[tauri::command]
pub async fn delete_to_trash(
    app: tauri::AppHandle,
    aborts: tauri::State<'_, AbortFlags>,
    paths: Vec<String>,
    job_id: Option<String>,
) -> Result<DeleteSummary, String> {
    let mut cnt = 0u64;
    let total = paths.len() as u64;  // Count top-level paths (frontend handles detailed estimation)
    let op_id = job_id.unwrap_or_else(|| Uuid::new_v4().to_string());
    
    let mut deleted_paths: Vec<String> = Vec::new();
    let mut failed_items: Vec<FailedItem> = Vec::new();

    // Debug logging disabled to reduce noise
    // eprintln!("[delete_to_trash] Job: {}, {} paths", op_id, total);

    // Note: Frontend handles detailed item counting via estimateDeleteSize
    // Backend reports path-level progress since trash operations are atomic
    emit_progress(
        &app,
        ProgressEvent {
            op_id: op_id.clone(),
            phase: "preparing".into(),
            current: 0,
            total,
            item: None,
            message: Some("Preparing…".into()),
        size_bytes: None,
        },
    );

    for p in paths {
        if aborts.is_set(&op_id).await {
            emit_progress(
                &app,
                ProgressEvent {
                    op_id: op_id.clone(),
                    phase: "cancelled".into(),
                    current: cnt,
                    total,
                    item: None,
                    message: Some("Deletion cancelled.".into()),
                size_bytes: None,
                },
            );
            aborts.clear(&op_id).await;
            eprintln!("[delete_to_trash] CANCELLED at {}/{}", cnt, total);
            return Err("Operation cancelled".into());
        }

        let pb = PathBuf::from(p);
        let path_for_task = pb.clone();
        let task_result =
            tokio::task::spawn_blocking(move || delete_path_to_trash_with_retry(&path_for_task)).await;

        match task_result {
            Ok(Ok(())) => {
                deleted_paths.push(pb.display().to_string());
            }
            Ok(Err(msg)) => {
                let (failed_item, fatal) = classify_delete_error(&pb, &msg);
                failed_items.push(failed_item);

                // Still emit an item-level error for logging/telemetry
                emit_progress(
                    &app,
                    ProgressEvent {
                        op_id: op_id.clone(),
                        phase: "error".into(), // now treated as *item* error on the frontend
                        current: cnt,
                        total,
                        item: Some(pb.display().to_string()),
                        message: Some(msg.clone()),
                    size_bytes: None,
                    },
                );
                // eprintln!("[delete_to_trash] FAILED: {}", pb.display());

                if fatal {
                    // Disk I/O style failure → abort whole operation
                aborts.clear(&op_id).await;
                return Err(msg);
                }

                // Non-fatal (locked / missing) → continue with next path
            }
            Err(join_err) => {
                // Spawn join failures are treated as fatal bugs
                let msg = join_err.to_string();
                let (failed_item, _fatal) = classify_delete_error(&pb, &msg);
                failed_items.push(failed_item);

                emit_progress(
                    &app,
                    ProgressEvent {
                        op_id: op_id.clone(),
                        phase: "error".into(),
                        current: cnt,
                        total,
                        item: Some(pb.display().to_string()),
                        message: Some(msg.clone()),
                    size_bytes: None,
                    },
                );
                // eprintln!("[delete_to_trash] TASK JOIN FAILED: {}", pb.display());
                aborts.clear(&op_id).await;
                return Err(msg);
            }
        }

        cnt += 1;

        emit_progress(
            &app,
            ProgressEvent {
                op_id: op_id.clone(),
                phase: "delete".into(),
                current: cnt,
                total,
                item: Some(pb.display().to_string()),
                message: None,
            size_bytes: None,
            },
        );
    }

    emit_progress(
        &app,
        ProgressEvent {
            op_id: op_id.clone(),
            phase: "done".into(),
            current: cnt,
            total,
            item: None,
            message: Some("Deletion complete.".into()),
        size_bytes: None,
        },
    );

    aborts.clear(&op_id).await;

    Ok(DeleteSummary {
        deleted: deleted_paths,
        failed: failed_items,
    })
}

#[tauri::command]
pub async fn delete_permanent(
    app: tauri::AppHandle,
    aborts: tauri::State<'_, AbortFlags>,
    paths: Vec<String>,
    job_id: Option<String>,
) -> Result<DeleteSummary, String> {
    let mut cnt = 0u64;
    let total = paths.len() as u64;
    let op_id = job_id.unwrap_or_else(|| Uuid::new_v4().to_string());
    
    eprintln!("[delete_permanent] START {} paths, op_id={}", total, &op_id[..8]);
    let start = std::time::Instant::now();
    
    let mut deleted_paths: Vec<String> = Vec::new();
    let mut failed_items: Vec<FailedItem> = Vec::new();

    emit_progress(
        &app,
        ProgressEvent {
            op_id: op_id.clone(),
            phase: "preparing".into(),
            current: 0,
            total,
            item: None,
            message: Some("Preparing permanent delete…".into()),
        size_bytes: None,
        },
    );

    for p in paths {
        if aborts.is_set(&op_id).await {
            emit_progress(
                &app,
                ProgressEvent {
                    op_id: op_id.clone(),
                    phase: "cancelled".into(),
                    current: cnt,
                    total,
                    item: None,
                    message: Some("Deletion cancelled.".into()),
                size_bytes: None,
                },
            );
            aborts.clear(&op_id).await;
            eprintln!("[delete_permanent] CANCELLED at {}/{}", cnt, total);
            return Err("Operation cancelled".into());
        }

        let pb = PathBuf::from(&p);
        eprintln!("[delete_permanent] 🔍 Processing: '{}' exists={} is_dir={}", 
            p, pb.exists(), pb.is_dir());
        
        // Windows: Use win_delete for directories (handles deep paths with \\?\)
        #[cfg(windows)]
        let op_res = {
            if pb.is_dir() {
                // Create cancellation flag - check it before starting
                // win_delete internally checks this flag periodically
                let cancel_flag = Arc::new(AtomicBool::new(false));
                
                // If already cancelled, set the flag
                if aborts.is_set(&op_id).await {
                    cancel_flag.store(true, Ordering::Relaxed);
                }
                
                win_delete::delete_tree_async(pb.clone(), cancel_flag).await
            } else {
                tokio::fs::remove_file(&pb).await.map_err(|e| e.to_string()).map(|_| 0u64)
            }
        };
        
        // Non-Windows: Use standard tokio fs operations
        #[cfg(not(windows))]
        let op_res: Result<u64, String> = if pb.is_dir() {
            tokio::fs::remove_dir_all(&pb)
                .await
                .map_err(|e| e.to_string())
                .map(|_| 0u64)
        } else {
            tokio::fs::remove_file(&pb).await.map_err(|e| e.to_string()).map(|_| 0u64)
        };

        // A successful OS call can leave a pending deletion while handles are open.
        // Only a confirmed missing entry counts as deleted. Never follow symlinks.
        let op_res = op_res.and_then(|count| match fs::symlink_metadata(&pb) {
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(count),
            Err(error) => Err(format!("Cannot verify deletion of {}: {error}", pb.display())),
            Ok(_) => Err(format!("Path still exists after deletion: {}", pb.display())),
        });
        match op_res {
            Ok(_count) => {
                deleted_paths.push(pb.display().to_string());
            }
            Err(msg) => {
                eprintln!("[delete_permanent] FAIL: {} - {}", pb.display(), msg);
                let (failed_item, fatal) = classify_delete_error(&pb, &msg);
                failed_items.push(failed_item);

            emit_progress(
                &app,
                ProgressEvent {
                    op_id: op_id.clone(),
                    phase: "error".into(),
                    current: cnt,
                    total,
                    item: Some(pb.display().to_string()),
                    message: Some(msg.clone()),
                size_bytes: None,
                },
            );

                if fatal {
            eprintln!("[delete_permanent] FATAL: {}", msg);
            aborts.clear(&op_id).await;
            return Err(msg);
                }

                // Non-fatal: keep going
            }
        }

        cnt += 1;

        emit_progress(
            &app,
            ProgressEvent {
                op_id: op_id.clone(),
                phase: "delete".into(),
                current: cnt,
                total,
                item: Some(pb.display().to_string()),
                message: Some("permanent".into()),
            size_bytes: None,
            },
        );
    }

    emit_progress(
        &app,
        ProgressEvent {
            op_id: op_id.clone(),
            phase: "done".into(),
            current: cnt,
            total,
            item: None,
            message: Some("Permanent delete complete.".into()),
        size_bytes: None,
        },
    );

    aborts.clear(&op_id).await;

    let elapsed = start.elapsed();
    eprintln!("[delete_permanent] DONE ok={} fail={} {:.1}s", deleted_paths.len(), failed_items.len(), elapsed.as_secs_f32());

    Ok(DeleteSummary {
        deleted: deleted_paths,
        failed: failed_items,
    })
}


// =============================================
// Copy/Move Operations (Migrated from fs_ops.rs)
// =============================================

#[derive(Debug, Deserialize, Serialize, Clone, Copy)]
#[serde(rename_all = "lowercase")]
pub enum ConflictStrategy {
    Skip,
    Overwrite,
    Rename,
}

#[derive(Debug, Deserialize, Serialize)]
pub struct FileOpItemResult {
    pub src: String,
    pub dest: String,
    pub success: bool,
    pub error: Option<String>,
}

#[derive(Debug, Deserialize, Serialize)]
pub struct BatchResult {
    pub batch_id: Option<String>,
    pub results: Vec<FileOpItemResult>,
}

#[derive(Debug, Deserialize, Serialize)]
pub struct ConflictEntry {
    pub src: String,
    pub default_dest: String,
    pub exists: bool,
    pub suggested_rename: Option<String>,
}

#[derive(Debug, Deserialize, Serialize)]
enum JItem {
    Copy { dest: String },
    Move { from: String, to: String },
    OverwriteBackup { dest: String, backup: String },
}

#[derive(Debug, Deserialize, Serialize)]
struct Journal {
    id: String,
    items: Vec<JItem>,
    ts: u64,
}

#[derive(Debug, Serialize)]
pub struct UndoResult {
    pub ok: bool,
    pub restored: usize,
    pub errors: usize,
    pub batch_id: Option<String>,
}

fn undo_root() -> PathBuf {
    std::env::temp_dir().join("filesup_undo")
}

fn now_id() -> String {
    let ts = std::time::SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_millis();
    format!("batch-{}", ts)
}

fn write_journal(j: &Journal) -> io::Result<()> {
    let dir = undo_root().join(&j.id);
    fs::create_dir_all(&dir)?;
    let path = dir.join("journal.json");
    fs::write(path, serde_json::to_vec(j).unwrap())
}

fn read_latest_journal() -> io::Result<Journal> {
    let root = undo_root();
    let mut latest: Option<(u64, PathBuf)> = None;
    if !root.exists() {
        return Err(io::Error::new(io::ErrorKind::NotFound, "No undo batches"));
    }
    for entry in fs::read_dir(&root)? {
        let e = entry?;
        let md = e.metadata()?;
        let ts = md.modified()?.duration_since(UNIX_EPOCH).unwrap().as_secs();
        if latest.as_ref().map(|(t, _)| ts > *t).unwrap_or(true) {
            latest = Some((ts, e.path()));
        }
    }
    let journal_path = latest
        .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "No undo batches"))?
        .1
        .join("journal.json");
    let bytes = fs::read(journal_path)?;
    Ok(serde_json::from_slice(&bytes)
        .map_err(|e| io::Error::new(io::ErrorKind::Other, e.to_string()))?)
}

fn remove_journal_dir(id: &str) -> io::Result<()> {
    let dir = undo_root().join(id);
    if dir.exists() {
        fs::remove_dir_all(dir)?;
    }
    Ok(())
}

fn remove_any(p: &Path) -> io::Result<()> {
    if p.is_dir() {
        fs::remove_dir_all(p)
    } else {
        fs::remove_file(p)
    }
}

fn unique_name(path: &Path) -> PathBuf {
    let mut i = 2u32;
    let parent = path.parent().unwrap_or_else(|| Path::new(""));
    let stem = path
        .file_stem()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_else(|| "".into());
    let ext = path
        .extension()
        .map(|s| format!(".{}", s.to_string_lossy()))
        .unwrap_or_default();
    loop {
        let candidate = parent.join(format!("{} ({}){}", stem, i, ext));
        if !candidate.exists() {
            return candidate;
        }
        i += 1;
    }
}

fn is_descendant(dir: &Path, of: &Path) -> bool {
    // Try canonical comparison first (works when both paths exist)
    if let (Ok(d), Ok(o)) = (dir.canonicalize(), of.canonicalize()) {
        return d.starts_with(&o);
    }

    // Fallback: string-based comparison for non-existent paths (e.g. dest not yet created).
    // Normalise separators to lowercase backslash, strip trailing separators.
    fn norm(p: &Path) -> String {
        let s = p.to_string_lossy().to_lowercase().replace('/', "\\");
        s.trim_end_matches('\\').to_string()
    }

    // If the *ancestor* (`of`) exists, canonicalize it so symlinks resolve,
    // but normalise `dir` purely by string (it may not exist yet).
    let of_str = match of.canonicalize() {
        Ok(p) => norm(&p),
        Err(_) => norm(of),
    };
    let dir_str = norm(dir);

    dir_str == of_str || dir_str.starts_with(&format!("{}\\", of_str))
}

fn backup_path_for(batch_id: &str, target: &Path) -> PathBuf {
    let rel = target
        .file_name()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_else(|| "backup".into());
    let mut p = undo_root().join(batch_id).join("backup");
    p.push(rel);
    let mut i = 2u32;
    let mut cand = p.clone();
    while cand.exists() {
        cand = p.with_file_name(format!(
            "{} ({})",
            p.file_name().unwrap().to_string_lossy(),
            i
        ));
        i += 1;
    }
    cand
}

fn resolve_conflict(target: &mut PathBuf, strategy: ConflictStrategy) -> io::Result<()> {
    if !target.exists() {
        return Ok(());
    }
    match strategy {
        ConflictStrategy::Skip => Err(io::Error::new(
            io::ErrorKind::AlreadyExists,
            "Target exists (skip)",
        )),
        ConflictStrategy::Overwrite => {
            if target.is_dir() {
                fs::remove_dir_all(&target)?;
            } else {
                fs::remove_file(&target)?;
            }
            Ok(())
        }
        ConflictStrategy::Rename => {
            *target = unique_name(target);
            Ok(())
        }
    }
}

fn resolve_conflict_with_backup(
    target: &mut PathBuf,
    strategy: ConflictStrategy,
    j: &mut Journal,
) -> io::Result<()> {
    if !target.exists() {
        return Ok(());
    }
    match strategy {
        ConflictStrategy::Skip => Err(io::Error::new(
            io::ErrorKind::AlreadyExists,
            "Target exists (skip)",
        )),
        ConflictStrategy::Overwrite => {
            let backup = backup_path_for(&j.id, target);
            if let Some(parent) = backup.parent() {
                fs::create_dir_all(parent)?;
            }
            fs::rename(&target, &backup)?;
            j.items.push(JItem::OverwriteBackup {
                dest: target.to_string_lossy().to_string(),
                backup: backup.to_string_lossy().to_string(),
            });
            Ok(())
        }
        ConflictStrategy::Rename => {
            *target = unique_name(target);
            Ok(())
        }
    }
}

fn copy_entry(src: &Path, target: &mut PathBuf, strategy: ConflictStrategy) -> io::Result<()> {
    if src.is_dir() {
        copy_dir(src, target, strategy)
    } else {
        copy_file(src, target, strategy).map(|_| ())
    }
}

fn copy_file(src: &Path, target: &mut PathBuf, strategy: ConflictStrategy) -> io::Result<u64> {
    resolve_conflict(target, strategy)?;
    if let Some(parent) = target.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::copy(src, target)
}

fn copy_dir(src: &Path, target: &mut PathBuf, strategy: ConflictStrategy) -> io::Result<()> {
    // Prevent copying folder into itself or its descendant (infinite recursion)
    if is_descendant(target, src) {
        return Err(io::Error::new(
            io::ErrorKind::Other,
            "Cannot copy folder into itself or a descendant",
        ));
    }
    resolve_conflict(target, strategy)?;

    // SAFETY: Snapshot all entries BEFORE creating the dest directory.
    // WalkDir is lazy — if we create dest first, it can discover the newly-created
    // directory and recurse infinitely.  Collecting into a Vec freezes the listing.
    const MAX_COPY_DEPTH: usize = 100;
    let entries: Vec<walkdir::DirEntry> = WalkDir::new(src)
        .max_depth(MAX_COPY_DEPTH)
        .follow_links(false)
        .into_iter()
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| io::Error::new(io::ErrorKind::Other, e.to_string()))?;

    fs::create_dir_all(&target)?;
    for entry in &entries {
        let path = entry.path();
        let rel = path.strip_prefix(src).unwrap();
        let dest_path = target.join(rel);
        if path.is_dir() {
            fs::create_dir_all(&dest_path)?;
        } else {
            if let Some(parent) = dest_path.parent() {
                fs::create_dir_all(parent)?;
            }
            fs::copy(path, &dest_path)?;
        }
    }
    Ok(())
}

fn move_entry(src: &Path, target: &mut PathBuf, strategy: ConflictStrategy) -> io::Result<()> {
    if is_descendant(target, src) {
        return Err(io::Error::new(
            io::ErrorKind::Other,
            "Cannot move into itself or a descendant",
        ));
    }
    resolve_conflict(target, strategy)?;
    if let Some(parent) = target.parent() {
        fs::create_dir_all(parent)?;
    }
    match fs::rename(src, &*target) {
        Ok(_) => Ok(()),
        Err(e) if e.raw_os_error() == Some(18) => {
            let mut tmp_target = target.clone();
            if src.is_dir() {
                copy_dir(src, &mut tmp_target, ConflictStrategy::Overwrite)?;
                fs::remove_dir_all(src)?;
            } else {
                copy_file(src, &mut tmp_target, ConflictStrategy::Overwrite)?;
                fs::remove_file(src)?;
            }
            Ok(())
        }
        Err(e) => Err(e),
    }
}

fn copy_entry_with_journal(
    src: &Path,
    target: &mut PathBuf,
    strategy: ConflictStrategy,
    j: &mut Journal,
) -> io::Result<()> {
    if src.is_dir() {
        copy_dir_with_journal(src, target, strategy, j)
    } else {
        copy_file_with_journal(src, target, strategy, j).map(|_| ())
    }
}

fn copy_file_with_journal(
    src: &Path,
    target: &mut PathBuf,
    strategy: ConflictStrategy,
    j: &mut Journal,
) -> io::Result<u64> {
    resolve_conflict_with_backup(target, strategy, j)?;
    if let Some(parent) = target.parent() {
        fs::create_dir_all(parent)?;
    }
    let n = fs::copy(src, &*target)?;
    j.items.push(JItem::Copy {
        dest: target.to_string_lossy().to_string(),
    });
    Ok(n)
}

fn copy_dir_with_journal(
    src: &Path,
    target: &mut PathBuf,
    strategy: ConflictStrategy,
    j: &mut Journal,
) -> io::Result<()> {
    // Prevent copying folder into itself or its descendant (infinite recursion)
    if is_descendant(target, src) {
        return Err(io::Error::new(
            io::ErrorKind::Other,
            "Cannot copy folder into itself or a descendant",
        ));
    }
    resolve_conflict_with_backup(target, strategy, j)?;

    // 🔍 SEARCH: "collect before create_dir_all" — freeze WalkDir listing before creating dest
    // CRITICAL for next agent:
    // WalkDir is lazy. If we create `target` first and it happens to be inside/under `src`,
    // the lazy iterator would discover the newly-created directory and recurse infinitely.
    // Collect all entries into a Vec first (same pattern as copy_dir above).
    const MAX_JOURNAL_COPY_DEPTH: usize = 100;
    let entries: Vec<walkdir::DirEntry> = WalkDir::new(src)
        .max_depth(MAX_JOURNAL_COPY_DEPTH)
        .follow_links(false)
        .into_iter()
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| io::Error::new(io::ErrorKind::Other, e.to_string()))?;

    fs::create_dir_all(&target)?;
    for entry in &entries {
        let path = entry.path();
        let rel = path.strip_prefix(src).unwrap();
        let dest_path = target.join(rel);
        if path.is_dir() {
            fs::create_dir_all(&dest_path)?;
        } else {
            if let Some(parent) = dest_path.parent() {
                fs::create_dir_all(parent)?;
            }
            fs::copy(path, &dest_path)?;
        }
    }
    j.items.push(JItem::Copy {
        dest: target.to_string_lossy().to_string(),
    });
    Ok(())
}

fn move_entry_with_journal(
    src: &Path,
    target: &mut PathBuf,
    strategy: ConflictStrategy,
    j: &mut Journal,
) -> io::Result<()> {
    if is_descendant(target, src) {
        return Err(io::Error::new(
            io::ErrorKind::Other,
            "Cannot move into itself or a descendant",
        ));
    }
    resolve_conflict_with_backup(target, strategy, j)?;
    if let Some(parent) = target.parent() {
        fs::create_dir_all(parent)?;
    }
    let target_str = target.to_string_lossy().to_string();
    match fs::rename(src, &*target) {
        Ok(_) => {
            j.items.push(JItem::Move {
                from: src.to_string_lossy().to_string(),
                to: target_str,
            });
            Ok(())
        }
        Err(e) if e.raw_os_error() == Some(18) => {
            if src.is_dir() {
                copy_dir_with_journal(src, target, ConflictStrategy::Overwrite, j)?;
                fs::remove_dir_all(src)?;
            } else {
                copy_file_with_journal(src, target, ConflictStrategy::Overwrite, j)?;
                fs::remove_file(src)?;
            }
            j.items.push(JItem::Move {
                from: src.to_string_lossy().to_string(),
                to: target_str,
            });
            Ok(())
        }
        Err(e) => Err(e),
    }
}

fn run_plan(
    kind: &str,
    items: Vec<String>,
    dests: Vec<String>,
    strategy: ConflictStrategy,
) -> Result<BatchResult, String> {
    if items.len() != dests.len() {
        return Err("items and dests length mismatch".into());
    }
    let mut results: Vec<FileOpItemResult> = Vec::with_capacity(items.len());
    let mut j = Journal {
        id: now_id(),
        items: Vec::new(),
        ts: std::time::SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_secs(),
    };
    for (src, dest) in items.into_iter().zip(dests.into_iter()) {
        let src_p = PathBuf::from(&src);
        let mut dest_p = PathBuf::from(&dest);
        let r = if kind == "copy" {
            copy_entry_with_journal(&src_p, &mut dest_p, strategy, &mut j)
        } else {
            move_entry_with_journal(&src_p, &mut dest_p, strategy, &mut j)
        };
        match r {
            Ok(_) => results.push(FileOpItemResult {
                src,
                dest: dest_p.to_string_lossy().to_string(),
                success: true,
                error: None,
            }),
            Err(e) => results.push(FileOpItemResult {
                src,
                dest: dest_p.to_string_lossy().to_string(),
                success: false,
                error: Some(copy_error_message(&e, kind == "copy")),
            }),
        }
    }
    if results.iter().any(|r| r.success) {
        write_journal(&j).map_err(|e| e.to_string())?;
        Ok(BatchResult {
            batch_id: Some(j.id),
            results,
        })
    } else {
        Ok(BatchResult {
            batch_id: None,
            results,
        })
    }
}

#[tauri::command]
pub fn preflight_conflicts(items: Vec<String>, dest_root: String) -> Vec<ConflictEntry> {
    let root = PathBuf::from(dest_root);
    items
        .into_iter()
        .map(|src| {
            let name = PathBuf::from(&src)
                .file_name()
                .map(|s| s.to_string_lossy().to_string())
                .unwrap_or_else(|| "".into());
            let default = root.join(&name);
            let exists = default.exists();
            let suggested = if exists {
                Some(unique_name(&default).to_string_lossy().to_string())
            } else {
                None
            };
            ConflictEntry {
                src,
                default_dest: default.to_string_lossy().to_string(),
                exists,
                suggested_rename: suggested,
            }
        })
        .collect()
}

#[tauri::command]
pub fn undo_last_batch() -> Result<UndoResult, String> {
    let journal = read_latest_journal().map_err(|e| e.to_string())?;
    let mut restored = 0usize;
    let mut errors = 0usize;
    for item in journal.items.iter().rev() {
        let r = match item {
            JItem::Copy { dest } => remove_any(Path::new(dest)),
            JItem::Move { from, to } => move_entry(
                Path::new(to),
                &mut PathBuf::from(from),
                ConflictStrategy::Overwrite,
            ),
            JItem::OverwriteBackup { dest, backup } => {
                if let Err(e) = remove_any(Path::new(dest)) {
                    eprintln!("undo remove failed: {}", e);
                }
                fs::create_dir_all(Path::new(dest).parent().unwrap_or(Path::new(".")))
                    .map_err(|e| e.to_string())?;
                fs::rename(backup, dest)
            }
        };
        match r {
            Ok(_) => restored += 1,
            Err(_) => errors += 1,
        }
    }
    remove_journal_dir(&journal.id).ok();
    Ok(UndoResult {
        ok: errors == 0,
        restored,
        errors,
        batch_id: Some(journal.id),
    })
}

#[tauri::command]
pub fn copy_paths_to(
    items: Vec<String>,
    dests: Vec<String>,
    strategy: ConflictStrategy,
) -> Result<BatchResult, String> {
    run_plan("copy", items, dests, strategy)
}

#[tauri::command]
pub fn move_paths_to(
    items: Vec<String>,
    dests: Vec<String>,
    strategy: ConflictStrategy,
) -> Result<BatchResult, String> {
    run_plan("move", items, dests, strategy)
}

#[tauri::command]
pub fn copy_paths(
    items: Vec<String>,
    dest: String,
    strategy: ConflictStrategy,
) -> Vec<FileOpItemResult> {
    let dest_root = PathBuf::from(dest);
    items
        .into_iter()
        .map(|src| {
            let src_path = PathBuf::from(&src);
            let name = src_path
                .file_name()
                .map(|s| s.to_string_lossy().to_string())
                .unwrap_or_else(|| "".into());
            let mut target = dest_root.join(&name);

            match copy_entry(&src_path, &mut target, strategy) {
                Ok(_) => FileOpItemResult {
                    src,
                    dest: target.to_string_lossy().to_string(),
                    success: true,
                    error: None,
                },
                Err(e) => FileOpItemResult {
                    src,
                    dest: target.to_string_lossy().to_string(),
                    success: false,
                    error: Some(copy_error_message(&e, true)),
                },
            }
        })
        .collect()
}

#[tauri::command]
pub fn move_paths(
    items: Vec<String>,
    dest: String,
    strategy: ConflictStrategy,
) -> Vec<FileOpItemResult> {
    let dest_root = PathBuf::from(dest);
    items
        .into_iter()
        .map(|src| {
            let src_path = PathBuf::from(&src);
            let name = src_path
                .file_name()
                .map(|s| s.to_string_lossy().to_string())
                .unwrap_or_else(|| "".into());
            let mut target = dest_root.join(&name);

            match move_entry(&src_path, &mut target, strategy) {
                Ok(_) => FileOpItemResult {
                    src,
                    dest: target.to_string_lossy().to_string(),
                    success: true,
                    error: None,
                },
                Err(e) => FileOpItemResult {
                    src,
                    dest: target.to_string_lossy().to_string(),
                    success: false,
                    error: Some(e.to_string()),
                },
            }
        })
        .collect()
}

