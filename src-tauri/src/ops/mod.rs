// =============================================
// Operations Module
// =============================================
pub mod clipboard;
pub mod fs_ops;
pub mod folder_stats;
pub mod progress;
pub mod preview_trash;

#[cfg(windows)]
pub mod win_delete;
