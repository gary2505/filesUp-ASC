use crate::{
    app_inventory::collect,
    cancel::OpHandle,
    metrics::{get_disk_free_space, DiskSpaceInfo},
    recent_changes::{ChangeEvent, ChangeKind},
    startup_app::windows_inventory,
    windows_scan::{check_cancel, system_drive},
};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Default, Deserialize, Serialize)]
pub(super) struct Snapshots {
    disk: Option<Sample<Disk>>,
    startup: Option<Sample<Inventory>>,
    apps: Option<Sample<Inventory>>,
}

#[derive(Deserialize, Serialize)]
struct Sample<T> {
    at: i64,
    value: T,
}

#[derive(Deserialize, Serialize)]
struct Disk {
    mount: String,
    total: u64,
    used: u64,
}

impl Sample<Disk> {
    fn capacity(at: i64, disk: DiskSpaceInfo) -> Option<Self> {
        (disk.total_bytes > 0).then(|| Self {
            at,
            value: Disk {
                mount: disk.mount_point,
                total: disk.total_bytes,
                used: disk.total_bytes.saturating_sub(disk.free_bytes),
            },
        })
    }
}

type Inventory = BTreeMap<String, Item>;

#[derive(Deserialize, Serialize)]
struct Item {
    name: String,
    value: Option<String>,
    bytes: Option<u64>,
}

pub(super) fn capture(handle: &OpHandle) -> Result<(Snapshots, Vec<String>), String> {
    let mut warnings = Vec::new();
    let disk = system_drive()
        .and_then(|drive| get_disk_free_space(format!("{drive}\\")).ok())
        .and_then(|disk| Sample::capacity(now(), disk));
    if disk.is_none() {
        warnings.push("Windows disk capacity could not be checked.".to_owned());
    }
    check_cancel(handle)?;
    let startup = windows_inventory();
    let startup = if startup.warnings.is_empty() {
        Some(Sample {
            at: now(),
            value: startup
                .entries
                .into_iter()
                .filter_map(|entry| {
                    let key = serde_json::to_string(&entry.key).ok()?.to_lowercase();
                    let value = entry
                        .enabled
                        .map(|enabled| if enabled { "Enabled" } else { "Disabled" }.into());
                    Some((
                        key,
                        Item {
                            name: entry.label,
                            value,
                            bytes: None,
                        },
                    ))
                })
                .collect(),
        })
    } else {
        warnings.push(
            "Some startup sources could not be checked. The previous startup snapshot was kept."
                .into(),
        );
        None
    };
    check_cancel(handle)?;
    let installed = collect(handle)?;
    let apps = if installed.warnings.is_empty() {
        Some(Sample {
            at: now(),
            value: installed
                .apps
                .into_iter()
                .map(|app| {
                    (
                        app.id,
                        Item {
                            name: app.name,
                            value: app.version,
                            bytes: app.estimated_bytes,
                        },
                    )
                })
                .collect(),
        })
    } else {
        warnings.push(
            "Some installed apps could not be checked. The previous app snapshot was kept.".into(),
        );
        None
    };
    check_cancel(handle)?;
    Ok((
        Snapshots {
            disk,
            startup,
            apps,
        },
        warnings,
    ))
}

fn now() -> i64 {
    chrono::Utc::now().timestamp_millis()
}

fn compare_inventory(
    before: &Sample<Inventory>,
    after: &Sample<Inventory>,
    startup: bool,
    events: &mut Vec<ChangeEvent>,
) {
    for (id, item) in &after.value {
        let (kind, detail) = match before.value.get(id) {
            None => (
                if startup {
                    ChangeKind::StartupAdded
                } else {
                    ChangeKind::AppInstalled
                },
                item.value.clone(),
            ),
            Some(previous) => {
                let (Some(old), Some(new)) = (&previous.value, &item.value) else {
                    continue;
                };
                if old == new {
                    continue;
                }
                if startup {
                    (
                        if new == "Enabled" {
                            ChangeKind::StartupEnabled
                        } else {
                            ChangeKind::StartupDisabled
                        },
                        Some(new.clone()),
                    )
                } else {
                    (ChangeKind::AppUpdated, Some(format!("{old} → {new}")))
                }
            }
        };
        let mut event =
            ChangeEvent::observation(kind, after.at, before.at, item.name.clone(), detail);
        if kind == ChangeKind::AppInstalled {
            event.bytes = item.bytes.unwrap_or_default().min(i64::MAX as u64) as i64;
        }
        events.push(event);
    }
    for (id, item) in &before.value {
        if after.value.contains_key(id) {
            continue;
        }
        let kind = if startup {
            ChangeKind::StartupRemoved
        } else {
            ChangeKind::AppRemoved
        };
        events.push(ChangeEvent::observation(
            kind,
            after.at,
            before.at,
            item.name.clone(),
            item.value.clone(),
        ));
    }
}

impl Snapshots {
    pub(super) fn disk_sample(at: i64, space: DiskSpaceInfo) -> Self {
        Self {
            disk: Sample::capacity(at, space),
            ..Self::default()
        }
    }

    pub(super) fn compare_and_replace(&mut self, next: Self) -> Vec<ChangeEvent> {
        let mut events = Vec::new();
        if let Some(current) = next.disk.filter(|current| {
            self.disk
                .as_ref()
                .is_none_or(|previous| previous.at <= current.at)
        }) {
            if let Some(previous) = &self.disk {
                let before = &previous.value;
                let after = &current.value;
                if before.mount == after.mount
                    && before.total == after.total
                    && before.used != after.used
                {
                    let mut event = ChangeEvent::observation(
                        ChangeKind::Disk,
                        current.at,
                        previous.at,
                        after.mount.clone(),
                        None,
                    );
                    event.bytes = (i128::from(after.used) - i128::from(before.used))
                        .clamp(i128::from(i64::MIN), i128::from(i64::MAX))
                        as i64;
                    events.push(event);
                }
            }
            self.disk = Some(current);
        }
        for (previous, current, startup) in [
            (&mut self.startup, next.startup, true),
            (&mut self.apps, next.apps, false),
        ] {
            if let Some(current) = current.filter(|current| {
                previous
                    .as_ref()
                    .is_none_or(|previous| previous.at <= current.at)
            }) {
                if let Some(previous) = previous.as_ref() {
                    compare_inventory(previous, &current, startup, &mut events);
                }
                *previous = Some(current);
            }
        }
        events
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample(at: i64, version: &str) -> Sample<Inventory> {
        Sample {
            at,
            value: BTreeMap::from([(
                "identity".into(),
                Item {
                    name: "Test application".into(),
                    value: Some(version.into()),
                    bytes: None,
                },
            )]),
        }
    }

    #[test]
    fn establishes_a_baseline_and_preserves_it_across_unavailable_checks() {
        let mut snapshots = Snapshots::default();
        assert!(snapshots
            .compare_and_replace(Snapshots {
                apps: Some(sample(1, "1")),
                ..Default::default()
            })
            .is_empty());
        assert!(snapshots
            .compare_and_replace(Snapshots::default())
            .is_empty());
        let changes = snapshots.compare_and_replace(Snapshots {
            apps: Some(sample(3, "2")),
            ..Default::default()
        });
        assert_eq!(changes.len(), 1);
        assert_eq!(changes[0].kind, ChangeKind::AppUpdated);
        assert_eq!(changes[0].since, Some(1));
        assert_eq!(changes[0].detail.as_deref(), Some("1 → 2"));
        assert!(snapshots
            .compare_and_replace(Snapshots {
                apps: Some(sample(4, "2")),
                ..Default::default()
            })
            .is_empty());
    }

    #[test]
    #[ignore = "reads live Windows disk, app and startup inventories"]
    fn captures_live_windows_observations() {
        let id = "recent-changes-live-test";
        let (samples, _) = capture(&crate::cancel::register_op(id)).unwrap();
        crate::cancel::cleanup_op(id);
        assert!(samples
            .disk
            .as_ref()
            .is_some_and(|disk| disk.value.total > 0));
        assert!(samples
            .apps
            .as_ref()
            .is_some_and(|apps| !apps.value.is_empty()));
    }
}
