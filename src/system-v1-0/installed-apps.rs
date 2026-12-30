use crate::{
    app_inventory::{collect, InstalledApp, Inventory},
    commands::os_integration::open_windows_item,
    settings_manager::{load_module_session, save_module_session},
    windows_scan::{check_cancel, run},
    winget_apps,
};
use serde::{Deserialize, Serialize};
use std::{collections::HashMap, ffi::OsStr, sync::Mutex};

const HISTORY: &str = "installed-apps";
const LIMIT: usize = 50;
static SNAPSHOT: Mutex<Option<Snapshot>> = Mutex::new(None);

struct Snapshot {
    id: String,
    inventory: Inventory,
    verified: HashMap<String, winget_apps::Match>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Scan {
    scan_id: String,
    apps: Vec<InstalledApp>,
    warnings: Vec<String>,
    can_check_updates: bool,
    history: Vec<UpdateRecord>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateMatch {
    app_id: String,
    available_version: Option<String>,
    can_uninstall: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppSummary {
    count: usize,
    updates: Option<usize>,
    warnings: Vec<String>,
}

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct UpdateRecord {
    pub name: String,
    pub from: String,
    pub to: String,
    pub at: i64,
}

#[derive(Clone, Copy, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum Change {
    Update,
    Uninstall,
}

#[derive(Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Details {
    Website,
    WindowsSettings,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ChangeResult {
    history_saved: bool,
}

pub(super) fn history() -> Vec<UpdateRecord> {
    load_module_session(HISTORY.into())
        .ok()
        .and_then(|value| serde_json::from_value(value).ok())
        .unwrap_or_default()
}

fn match_apps(
    apps: &[InstalledApp],
    rows: &[winget_apps::Match],
) -> HashMap<String, winget_apps::Match> {
    let mut matches = HashMap::new();
    for row in rows {
        // Compare the inventory identity and installed version, never the display name.
        let mut apps = apps.iter().filter(|app| {
            app.local_identifiers.iter().any(|id| id == &row.local_id)
                && app
                    .version
                    .as_deref()
                    .is_some_and(|version| version.eq_ignore_ascii_case(&row.installed))
        });
        let Some(app) = apps.next() else {
            continue;
        };
        if apps.next().is_some()
            || rows
                .iter()
                .filter(|other| {
                    other.local_id == row.local_id
                        || (other.package_id == row.package_id && other.scope == row.scope)
                })
                .count()
                != 1
        {
            continue;
        }
        matches.insert(app.id.clone(), row.clone());
    }
    matches
}

#[tauri::command]
pub async fn scan_installed_apps(op_id: String) -> Result<Scan, String> {
    run(op_id, |id, handle| {
        let mut slot = SNAPSHOT
            .try_lock()
            .map_err(|_| "Another Installed Apps operation is still running.")?;
        let inventory = collect(handle)?;
        let scan = Scan {
            scan_id: id.to_owned(),
            can_check_updates: inventory.winget.is_some(),
            apps: inventory.apps.clone(),
            warnings: inventory.warnings.clone(),
            history: history(),
        };
        *slot = Some(Snapshot {
            id: id.to_owned(),
            inventory,
            verified: HashMap::new(),
        });
        Ok(scan)
    })
    .await
}

#[tauri::command]
pub async fn scan_installed_app_summary(op_id: String) -> Result<AppSummary, String> {
    run(op_id, |_, handle| {
        let inventory = collect(handle)?;
        let mut warnings = inventory.warnings;
        let updates = match inventory.winget {
            Some(exe) => match winget_apps::updates(&exe, handle) {
                Ok(rows) => Some(
                    match_apps(&inventory.apps, &rows)
                        .values()
                        .filter(|row| row.available.is_some())
                        .count(),
                ),
                Err(error) => {
                    check_cancel(handle)?;
                    warnings.push(error);
                    None
                }
            },
            None => {
                warnings.push("WinGet is unavailable on this PC.".into());
                None
            }
        };
        Ok(AppSummary {
            count: inventory.apps.len(),
            updates,
            warnings,
        })
    })
    .await
}

#[tauri::command]
pub async fn check_installed_app_updates(
    scan_id: String,
    op_id: String,
) -> Result<Vec<UpdateMatch>, String> {
    run(op_id, move |_, handle| {
        let mut slot = SNAPSHOT
            .try_lock()
            .map_err(|_| "Another Installed Apps operation is still running.")?;
        let snapshot = slot
            .as_mut()
            .filter(|scan| scan.id == scan_id)
            .ok_or("Scan the installed apps again.")?;
        snapshot.verified.clear();
        let exe = snapshot
            .inventory
            .winget
            .as_deref()
            .ok_or("WinGet is unavailable on this PC.")?;
        let rows = winget_apps::updates(exe, handle)?;
        check_cancel(handle)?;
        snapshot.verified = match_apps(&snapshot.inventory.apps, &rows);
        let entries = snapshot
            .inventory
            .apps
            .iter()
            .filter_map(|app| {
                let row = snapshot.verified.get(&app.id)?;
                Some(UpdateMatch {
                    app_id: app.id.clone(),
                    available_version: row.available.clone(),
                    can_uninstall: !app.uninstall_blocked,
                })
            })
            .collect();
        Ok(entries)
    })
    .await
}

#[tauri::command]
pub async fn change_installed_app(
    scan_id: String,
    app_id: String,
    action: Change,
    op_id: String,
) -> Result<ChangeResult, String> {
    run(op_id, move |_, handle| {
        let mut slot = SNAPSHOT
            .try_lock()
            .map_err(|_| "Another Installed Apps operation is still running.")?;
        let snapshot = slot
            .as_mut()
            .filter(|scan| scan.id == scan_id)
            .ok_or("Scan the installed apps again.")?;
        let app = snapshot
            .inventory
            .apps
            .iter()
            .find(|app| app.id == app_id)
            .ok_or("The selected application was not found.")?;
        if action == Change::Uninstall && app.uninstall_blocked {
            return Err("Windows marks this application as non-removable.".into());
        }
        let exe = snapshot
            .inventory
            .winget
            .as_deref()
            .ok_or("WinGet is unavailable on this PC.")?;
        let entry = snapshot
            .verified
            .remove(&app_id)
            .ok_or("WinGet could not verify this application.")?;
        winget_apps::change(exe, &entry, action == Change::Update, handle)?;
        if action == Change::Uninstall {
            use crate::recent_changes::{record, ChangeEvent, ChangeKind};
            record(vec![ChangeEvent::action(
                ChangeKind::AppRemoved,
                chrono::Utc::now().timestamp_millis(),
                app.name.clone(),
                app.version.clone(),
            )]);
        }
        let history_saved = if let (Change::Update, Some(version)) = (action, entry.available) {
            let mut updated = history();
            updated.insert(
                0,
                UpdateRecord {
                    name: app.name.clone(),
                    from: entry.installed,
                    to: version,
                    at: chrono::Utc::now().timestamp_millis(),
                },
            );
            updated.truncate(LIMIT);
            serde_json::to_value(updated)
                .ok()
                .is_some_and(|value| save_module_session(HISTORY.into(), value).is_ok())
        } else {
            true
        };
        Ok(ChangeResult { history_saved })
    })
    .await
}

#[tauri::command]
pub async fn open_installed_app_details(
    scan_id: String,
    app_id: String,
    details: Details,
) -> Result<(), String> {
    let destination = {
        let slot = SNAPSHOT
            .try_lock()
            .map_err(|_| "Another Installed Apps operation is still running.")?;
        let app = slot
            .as_ref()
            .filter(|scan| scan.id == scan_id)
            .and_then(|scan| scan.inventory.apps.iter().find(|app| app.id == app_id))
            .ok_or("Scan the installed apps again.")?;
        match details {
            Details::Website => app
                .website
                .clone()
                .ok_or("This application does not have a registered website.")?,
            Details::WindowsSettings => match &app.family {
                Some(family)
                    if family.bytes().all(|byte| {
                        byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'-' | b'_')
                    }) =>
                {
                    format!("ms-settings:appsfeatures-app?{family}")
                }
                _ => "ms-settings:appsfeatures".into(),
            },
        }
    };
    open_windows_item(OsStr::new(&destination))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cancel::{cleanup_op, register_op};

    #[test]
    #[ignore = "reads installed Windows apps and checks the default WinGet catalog without installing anything"]
    fn live_inventory_and_catalog_match() {
        let id = "filesup-installed-apps-live-test";
        let handle = register_op(id);
        let inventory = collect(&handle).unwrap();
        assert!(!inventory.apps.is_empty());
        let winget = inventory
            .winget
            .as_deref()
            .expect("WinGet from App Installer");
        let updates = winget_apps::updates(winget, &handle).unwrap();
        let matched = match_apps(&inventory.apps, &updates);
        if let Some(entry) = matched
            .values()
            .find(|entry| entry.available.is_some() && entry.scope.is_some())
        {
            winget_apps::verify(winget, entry, &handle)
                .expect("verify the exact installed identity without running an installer");
        }
        cleanup_op(id);
        assert!(
            !matched.is_empty(),
            "the catalog and inventory must share exact identities"
        );
        let available = matched
            .values()
            .filter(|entry| entry.available.is_some())
            .count();
        println!("Inventoried {} installed apps, matched {} to WinGet, found {available} verified updates", inventory.apps.len(), matched.len());
    }
}
