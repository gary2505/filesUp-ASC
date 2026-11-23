// Tauri command wrappers keep the extracted native reporting code framework neutral.
#[path = "../../../crash-reporting/adapters/tauri/native/mod.rs"]
mod diagnostics;

// Free-text dev debug channel (.ai/bundles/llog.md) — separate from the
// redacted native diagnostic channel used by crash reports.
mod llog_file;

pub mod debug_bundle {
    use super::diagnostics::{debug_bundle as native, report_storage::WriteResult};
    pub use native::{append_exception, clean_exit, record_panic, NativeTail};
    use super::llog_file;
    use std::path::Path;
    use tauri::Manager;

    /// Dual channel: redacted native categories (policy-gated) + free-text llog.md (dev/tests).
    pub fn log_event(component: &str, event: &str, path: &Path, note: &str) {
        native::log_event(component, event, path, note);
        llog_file::log_event(component, event, path, note);
    }

    /// Dual channel init: native start instant + llog.md truncate (once per process).
    pub fn init() {
        native::init();
        llog_file::init();
    }

    /// Dev/tests read llog.md; crash reports use `get_native_diagnostic_tail` instead.
    pub fn read_all() -> Option<String> {
        llog_file::read_all()
    }

    /// Dual channel clear: native events-current.jsonl + llog.md truncate.
    pub fn clear_for_refresh() -> Result<(), String> {
        native::clear_for_refresh()?;
        llog_file::clear_for_refresh()
    }

    pub fn init_app(app: &tauri::AppHandle) -> Result<(), String> {
        let base = app
            .path()
            .app_data_dir()
            .map_err(|_| "app-data-unavailable")?
            .join("diagnostics");
        native::init_directory(&base)
    }
    /// Dev channel only: the native panic category is recorded by `record_panic`.
    pub fn log_panic_info(info: &std::panic::PanicHookInfo<'_>) {
        let payload = if let Some(text) = info.payload().downcast_ref::<&str>() {
            (*text).to_string()
        } else if let Some(text) = info.payload().downcast_ref::<String>() {
            text.clone()
        } else {
            "non-string-panic".to_string()
        };
        let location = info
            .location()
            .map(|l| format!("{}:{}", l.file(), l.line()))
            .unwrap_or_else(|| "unknown".to_string());
        llog_file::log_event("Panic", "PANIC", Path::new(&location), &payload);
    }
    #[tauri::command]
    pub fn write_debug_bundle(app: tauri::AppHandle, md: String) -> WriteResult {
        match app.path().app_data_dir() {
            Ok(base) => native::write_debug_bundle(&base.join("diagnostics").join("reports"), &md),
            Err(_) => WriteResult::failure("app-data-unavailable"),
        }
    }
    #[tauri::command]
    pub fn create_debug_report_id() -> String {
        native::create_debug_report_id()
    }
    #[tauri::command]
    pub fn set_diagnostic_policy(
        telemetry_enabled: bool,
        crash_report_level: String,
    ) -> Result<(), String> {
        native::set_diagnostic_policy(telemetry_enabled, crash_report_level)
    }
    #[tauri::command]
    pub fn get_native_diagnostic_tail(consent: bool) -> Result<NativeTail, String> {
        native::get_native_diagnostic_tail(consent)
    }
    #[tauri::command]
    pub fn log_frontend_event(component: String, event: String, context: String, note: String) {
        llog_file::log_event(&component, &event, Path::new(&context), &note);
        native::log_frontend_event(component, event, context, note);
    }
    #[tauri::command]
    pub fn clear_debug_log() -> Result<(), String> {
        native::clear_debug_log()?;
        llog_file::clear_for_refresh()
    }
}
