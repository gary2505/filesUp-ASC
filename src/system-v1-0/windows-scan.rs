use crate::cancel::{cleanup_op, is_canceled, register_op, OpHandle, E_CANCELED};

pub(super) fn check_cancel(handle: &OpHandle) -> Result<(), String> {
    if is_canceled(handle) {
        Err(E_CANCELED.into())
    } else {
        Ok(())
    }
}

pub(super) async fn run<T: Send + 'static>(
    op_id: String,
    work: impl FnOnce(&str, &OpHandle) -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    let handle = register_op(&op_id);
    let worker_id = op_id.clone();
    let result = tauri::async_runtime::spawn_blocking(move || {
        check_cancel(&handle)?;
        work(&worker_id, &handle)
    })
    .await;
    cleanup_op(&op_id);
    result.map_err(|error| error.to_string())?
}

pub(super) fn system_drive() -> Option<String> {
    let drive = std::env::var("SystemDrive").ok()?;
    match drive.as_bytes() {
        [letter, b':'] if letter.is_ascii_alphabetic() => Some(drive.to_ascii_uppercase()),
        _ => None,
    }
}
