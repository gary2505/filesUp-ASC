#[cfg(windows)]
mod history;
#[cfg(windows)]
#[path = "impact-reader.rs"]
mod impact_reader;
#[cfg(target_os = "linux")]
mod linux;
#[cfg(windows)]
#[path = "../../../src/system-v1-0/startup-machine-change.rs"]
mod machine_change;
#[cfg(target_os = "macos")]
mod macos;
#[cfg(windows)]
mod measurements;
#[cfg(windows)]
mod packages;
#[cfg(windows)]
mod reports;
#[cfg(windows)]
mod sources;
#[cfg(windows)]
mod target;
#[cfg(windows)]
mod xml;

use serde::{Deserialize, Serialize};

#[cfg(windows)]
pub use impact_reader::run_if_requested as run_impact_reader;

#[derive(Clone, Copy, Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Source {
    UserRun,
    MachineRun,
    MachineRun32,
    UserFolder,
    MachineFolder,
    UserPackage,
    UserAutostart,
    MachineAutostart,
    UserLogin,
    UserBackground,
    MachineBackground,
}

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EntryKey {
    source: Source,
    name: String,
}

#[derive(Deserialize)]
pub struct ExpectedStartupTarget {
    path: Option<String>,
    command: Option<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "kebab-case")]
enum FileStatus {
    Available,
    Missing,
    Unresolved,
}

#[derive(Clone, Copy, Serialize)]
#[serde(rename_all = "camelCase")]
struct Measurement {
    cpu_us: u64,
    disk_bytes: u64,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Entry {
    pub(super) key: EntryKey,
    pub(super) label: String,
    publisher: Option<String>,
    description: Option<String>,
    path: Option<String>,
    file_status: FileStatus,
    location: String,
    command: Option<String>,
    pub(super) enabled: Option<bool>,
    can_change: bool,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    requires_administrator: bool,
    measurement: Option<Measurement>,
}

#[derive(Serialize)]
pub struct Snapshot {
    pub(super) entries: Vec<Entry>,
    pub(super) warnings: Vec<String>,
    #[serde(rename = "impactRequiresAccess")]
    impact_requires_access: bool,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub(super) enum Change {
    Added,
    Enabled,
    Disabled,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HistoryItem {
    pub(super) label: String,
    pub(super) change: Change,
    pub(super) timestamp: chrono::DateTime<chrono::Utc>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Update {
    entry: Entry,
    history_warning: Option<String>,
}

async fn run<T: Send + 'static>(
    work: impl FnOnce() -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    tauri::async_runtime::spawn_blocking(work)
        .await
        .map_err(|error| error.to_string())?
}

#[tauri::command]
pub async fn startup_list() -> Result<Snapshot, String> {
    #[cfg(windows)]
    return run(|| Ok(windows_snapshot())).await;
    #[cfg(target_os = "linux")]
    return run(|| Ok(linux::list())).await;
    #[cfg(target_os = "macos")]
    return run(|| Ok(macos::list())).await;
    #[cfg(not(any(windows, target_os = "linux", target_os = "macos")))]
    Err("Startup app data is unavailable on this platform.".into())
}

#[cfg(windows)]
pub(super) fn windows_inventory() -> Snapshot {
    let mut snapshot = sources::list();
    packages::append(&mut snapshot);
    snapshot
}

#[cfg(windows)]
fn windows_snapshot() -> Snapshot {
    let mut snapshot = windows_inventory();
    measurements::apply(&mut snapshot);
    snapshot
}

#[cfg(windows)]
pub(super) fn load_startup_history(app: &tauri::AppHandle) -> Result<Vec<HistoryItem>, String> {
    history::load(app)
}

#[tauri::command]
pub async fn startup_read_impact() -> Result<Snapshot, String> {
    #[cfg(windows)]
    return run(|| {
        measurements::read_elevated()?;
        Ok(windows_snapshot())
    })
    .await;
    #[cfg(not(windows))]
    Err("Windows startup impact is unavailable on this platform.".into())
}

#[tauri::command]
pub async fn startup_set_enabled(
    app: tauri::AppHandle,
    key: EntryKey,
    enabled: bool,
    expected_target: Option<ExpectedStartupTarget>,
    op_id: Option<String>,
) -> Result<Update, String> {
    #[cfg(windows)]
    return crate::windows_scan::run(
        op_id.unwrap_or_else(|| uuid::Uuid::new_v4().to_string()),
        move |_, handle| {
            let _guard = history::CHANGES.lock();
            crate::windows_scan::check_cancel(handle)?;
            let (entry, change) = if matches!(key.source, Source::UserPackage) {
                packages::set_enabled(key, enabled, expected_target)?
            } else {
                sources::set_enabled(key, enabled, expected_target, handle)?
            };
            Ok(history::record(&app, entry, change))
        },
    )
    .await;
    #[cfg(not(windows))]
    {
        let _ = (app, key, enabled, expected_target, op_id);
        Err("Startup apps are managed on Windows.".into())
    }
}

#[tauri::command]
pub async fn startup_add(
    app: tauri::AppHandle,
    path: String,
    name: String,
) -> Result<Update, String> {
    #[cfg(windows)]
    return run(move || {
        let _guard = history::CHANGES.lock();
        let entry = sources::add(path, name)?;
        Ok(history::record(&app, entry, Some(Change::Added)))
    })
    .await;
    #[cfg(not(windows))]
    {
        let _ = (app, path, name);
        Err("Startup apps are managed on Windows.".into())
    }
}

#[tauri::command]
pub async fn startup_history(app: tauri::AppHandle) -> Result<Vec<HistoryItem>, String> {
    #[cfg(windows)]
    return run(move || load_startup_history(&app)).await;
    #[cfg(not(windows))]
    {
        let _ = app;
        Err("Startup apps are managed on Windows.".into())
    }
}
