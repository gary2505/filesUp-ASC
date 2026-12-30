use crate::{
    change_snapshots::{capture, Snapshots},
    installed_apps,
    metrics::DiskSpaceInfo,
    settings_manager::{load_module_session, save_module_session},
    startup_app::{load_startup_history, Change},
    windows_scan::{check_cancel, run},
};
use serde::{Deserialize, Serialize};
use std::sync::Mutex;
use tauri::AppHandle;

const MODULE: &str = "recent-changes";
const LIMIT: usize = 2000;
static STORE: Mutex<()> = Mutex::new(());
static REFRESH: Mutex<()> = Mutex::new(());

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub(super) enum ChangeKind {
    Disk,
    Folder,
    StartupAdded,
    StartupRemoved,
    StartupEnabled,
    StartupDisabled,
    AppInstalled,
    AppUpdated,
    AppRemoved,
    Cleanup,
    BrowserCleanup,
    Recycled,
}

#[derive(Deserialize, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct ChangeEvent {
    pub kind: ChangeKind,
    pub at: i64,
    pub since: Option<i64>,
    pub subject: String,
    pub detail: Option<String>,
    pub bytes: i64,
    pub items: Option<u64>,
}

impl ChangeEvent {
    pub fn action(kind: ChangeKind, at: i64, subject: String, detail: Option<String>) -> Self {
        Self {
            kind,
            at,
            since: None,
            subject,
            detail,
            bytes: 0,
            items: None,
        }
    }

    pub fn observation(
        kind: ChangeKind,
        at: i64,
        since: i64,
        subject: String,
        detail: Option<String>,
    ) -> Self {
        Self {
            since: Some(since),
            ..Self::action(kind, at, subject, detail)
        }
    }
}

#[derive(Default, Deserialize, Serialize)]
struct State {
    snapshots: Snapshots,
    events: Vec<ChangeEvent>,
    checked_at: Option<i64>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RecentChanges {
    events: Vec<ChangeEvent>,
    checked_at: Option<i64>,
    warnings: Vec<String>,
}

fn load() -> Result<State, String> {
    let value = load_module_session(MODULE.into())?;
    if value.is_null() {
        return Ok(State::default());
    }
    serde_json::from_value(value).map_err(|error| error.to_string())
}

fn save(state: &mut State) -> Result<(), String> {
    state.events.sort_by(|left, right| right.at.cmp(&left.at));
    state.events.dedup();
    state.events.truncate(LIMIT);
    let data = serde_json::to_value(state).map_err(|error| error.to_string())?;
    save_module_session(MODULE.into(), data)
}

pub(super) fn record(events: Vec<ChangeEvent>) {
    if !events.is_empty() {
        record_state(|state| state.events.extend(events));
    }
}

pub(super) fn record_disk(at: i64, space: &DiskSpaceInfo, events: Vec<ChangeEvent>) {
    record_state(|state| {
        let disk_events = state
            .snapshots
            .compare_and_replace(Snapshots::disk_sample(at, space.clone()));
        state.events.extend(disk_events);
        state.events.extend(events);
    });
}

fn record_state(update: impl FnOnce(&mut State)) {
    let append = || -> Result<(), String> {
        let _guard = STORE.lock().map_err(|error| error.to_string())?;
        let mut state = load()?;
        update(&mut state);
        save(&mut state)
    };
    if let Err(error) = append() {
        eprintln!("Could not save Recent Changes: {error}");
    }
}

pub(super) fn record_cleanup(
    kind: ChangeKind,
    subject: &str,
    bytes: u64,
    items: u64,
    skipped: u64,
) {
    if items > 0 {
        let detail = (skipped > 0).then(|| format!("{skipped} items skipped."));
        let mut event = ChangeEvent::action(
            kind,
            chrono::Utc::now().timestamp_millis(),
            subject.into(),
            detail,
        );
        event.bytes = bytes.min(i64::MAX as u64) as i64;
        event.items = Some(items);
        record(vec![event]);
    }
}

fn is_reported(event: &ChangeEvent, actions: &[ChangeEvent]) -> bool {
    event.since.is_some_and(|since| {
        actions.iter().any(|action| {
            action.kind == event.kind
                && action.subject.eq_ignore_ascii_case(&event.subject)
                && (event.kind != ChangeKind::AppUpdated || action.detail == event.detail)
                && since < action.at
                && action.at <= event.at
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hides_an_observed_update_only_when_the_same_action_was_already_recorded() {
        let observed = ChangeEvent::observation(
            ChangeKind::AppUpdated,
            300,
            100,
            "Sample App".into(),
            Some("1 → 2".into()),
        );
        let actions = [
            ChangeEvent::action(
                ChangeKind::AppUpdated,
                90,
                "Sample App".into(),
                Some("1 → 2".into()),
            ),
            ChangeEvent::action(
                ChangeKind::AppUpdated,
                200,
                "Sample App".into(),
                Some("2 → 3".into()),
            ),
            ChangeEvent::action(
                ChangeKind::AppUpdated,
                200,
                "sample app".into(),
                Some("1 → 2".into()),
            ),
        ];
        assert!(!is_reported(&observed, &actions[..2]));
        assert!(is_reported(&observed, &actions));
    }
}

fn report(app: &AppHandle, state: State, mut warnings: Vec<String>) -> RecentChanges {
    let mut actions: Vec<_> = installed_apps::history()
        .into_iter()
        .map(|item| {
            ChangeEvent::action(
                ChangeKind::AppUpdated,
                item.at,
                item.name,
                Some(format!("{} → {}", item.from, item.to)),
            )
        })
        .collect();
    match load_startup_history(app) {
        Ok(history) => actions.extend(history.into_iter().map(|item| {
            let (kind, detail) = match item.change {
                Change::Added => (ChangeKind::StartupAdded, None),
                Change::Enabled => (ChangeKind::StartupEnabled, Some("Enabled".into())),
                Change::Disabled => (ChangeKind::StartupDisabled, Some("Disabled".into())),
            };
            ChangeEvent::action(kind, item.timestamp.timestamp_millis(), item.label, detail)
        })),
        Err(_) => warnings.push("FilesUp startup action history could not be read.".into()),
    }
    let (observed, recorded): (Vec<_>, Vec<_>) = state
        .events
        .into_iter()
        .partition(|event| event.since.is_some());
    actions.extend(recorded);
    let mut events: Vec<_> = observed
        .into_iter()
        .filter(|event| !is_reported(event, &actions))
        .collect();
    events.extend(actions);
    events.sort_by(|left, right| right.at.cmp(&left.at));
    RecentChanges {
        events,
        checked_at: state.checked_at,
        warnings,
    }
}

#[tauri::command]
pub async fn read_recent_changes(app: AppHandle, op_id: String) -> Result<RecentChanges, String> {
    run(op_id, move |_, _| {
        let state = {
            let _guard = STORE.lock().map_err(|error| error.to_string())?;
            load()?
        };
        Ok(report(&app, state, Vec::new()))
    })
    .await
}

#[tauri::command]
pub async fn refresh_recent_changes(
    app: AppHandle,
    op_id: String,
) -> Result<RecentChanges, String> {
    run(op_id, move |_, handle| {
        let _refresh = REFRESH
            .try_lock()
            .map_err(|_| "Recent Changes is already refreshing.")?;
        let (snapshots, mut warnings) = capture(handle)?;
        let state = {
            let _guard = STORE.lock().map_err(|error| error.to_string())?;
            check_cancel(handle)?;
            let mut state = load()?;
            let events = state.snapshots.compare_and_replace(snapshots);
            state.events.extend(events);
            state.checked_at = Some(chrono::Utc::now().timestamp_millis());
            if save(&mut state).is_err() {
                warnings.push("Recent Changes could not save this refresh.".into());
            }
            state
        };
        Ok(report(&app, state, warnings))
    })
    .await
}
