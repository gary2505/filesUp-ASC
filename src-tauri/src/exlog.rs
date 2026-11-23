//! Compatibility commands backed by the bounded, app-data native diagnostic channel.
use tauri::{command, AppHandle, Manager};

#[command]
pub fn append_to_ex_log(
    _app_handle: AppHandle,
    message: String,
    type_: String,
) -> Result<(), String> {
    let _ = message;
    // Arbitrary frontend text never reaches native diagnostic buffers or disk.
    if type_ == "exception" {
        crate::debug::debug_bundle::append_exception();
    }
    Ok(())
}
#[command]
pub fn read_ex_log(
    _app_handle: AppHandle,
    type_: String,
    consent: Option<bool>,
) -> Result<String, String> {
    let _ = type_;
    crate::debug::debug_bundle::get_native_diagnostic_tail(consent.unwrap_or(false))
        .map(|tail| tail.content)
}
#[command]
pub fn clear_ex_log(_app_handle: AppHandle, type_: String) -> Result<(), String> {
    let _ = type_;
    crate::debug::debug_bundle::clear_for_refresh()
}
#[command]
pub fn get_log_directory_path(app_handle: AppHandle) -> Result<String, String> {
    app_handle
        .path()
        .app_data_dir()
        .map(|path| {
            path.join("diagnostics")
                .join("native")
                .to_string_lossy()
                .into_owned()
        })
        .map_err(|_| "app-data-unavailable".into())
}
