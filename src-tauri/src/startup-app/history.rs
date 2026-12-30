use std::{
    fs::{self, File},
    io,
    path::PathBuf,
};

use parking_lot::Mutex;
use tauri::{AppHandle, Manager};

use super::{Change, Entry, HistoryItem, Update};

pub(super) static CHANGES: Mutex<()> = Mutex::new(());
const MAX_ITEMS: usize = 100;

fn history_path(app: &AppHandle) -> Result<PathBuf, String> {
    app.path()
        .app_data_dir()
        .map(|path| path.join("startup-history.json"))
        .map_err(|error| format!("Could not find the startup history folder: {error}"))
}

pub(super) fn load(app: &AppHandle) -> Result<Vec<HistoryItem>, String> {
    match File::open(history_path(app)?) {
        Ok(file) => serde_json::from_reader(file)
            .map_err(|error| format!("Could not read startup history: {error}")),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(Vec::new()),
        Err(error) => Err(format!("Could not open startup history: {error}")),
    }
}

pub(super) fn record(app: &AppHandle, entry: Entry, change: Option<Change>) -> Update {
    let history_warning = change.and_then(|change| {
        append(app, &entry.label, change)
            .err()
            .map(|error| format!("Startup setting changed. Could not save history: {error}"))
    });
    Update {
        entry,
        history_warning,
    }
}

fn append(app: &AppHandle, label: &str, change: Change) -> Result<(), String> {
    let mut items = load(app)?;
    items.insert(
        0,
        HistoryItem {
            label: label.to_owned(),
            change,
            timestamp: chrono::Utc::now(),
        },
    );
    items.truncate(MAX_ITEMS);

    let path = history_path(app)?;
    let parent = path.parent().ok_or("Missing history folder")?;
    fs::create_dir_all(parent).map_err(|error| error.to_string())?;
    let mut file = tempfile::NamedTempFile::new_in(parent).map_err(|error| error.to_string())?;
    serde_json::to_writer(file.as_file_mut(), &items).map_err(|error| error.to_string())?;
    file.as_file()
        .sync_all()
        .map_err(|error| error.to_string())?;
    file.persist(&path).map_err(|error| error.to_string())?;
    Ok(())
}
