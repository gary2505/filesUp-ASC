// =============================================
// Progress Event Emission
// =============================================
use serde::Serialize;
use tauri::Emitter;

#[derive(Debug, Serialize, Clone)]
pub struct ProgressEvent {
    pub op_id: String,
    pub phase: String, // "scan" | "copy" | "move" | "delete" | "done" | "error" | "cancelled"
    pub current: u64,
    pub total: u64,
    pub item: Option<String>, // Use String instead of PathBuf for reliable serialization
    pub message: Option<String>,
    // 🔍 SEARCH: "per-file size progress" — size of the file being copied/moved (0 if dir or unknown)
    // CRITICAL: Frontend uses this to compute a per-file inactivity timeout so that
    // huge files (e.g. 10GB VM images) don't trigger the 60s watchdog mid-copy.
    pub size_bytes: Option<u64>,
}

pub fn emit_progress(app: &tauri::AppHandle, ev: ProgressEvent) {
    // Use app.emit directly (not window-specific, reaches all webviews)
    let _ = app.emit("fu:ops:progress", ev);
}
