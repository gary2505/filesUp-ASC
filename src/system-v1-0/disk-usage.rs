use crate::{
    cancel::OpHandle,
    metrics::{get_disk_free_space, DiskSpaceInfo},
    settings_manager::{load_module_session, save_module_session},
    volume_reader::{Entry, VolumeReader},
    windows_scan::{check_cancel, run, system_drive},
};
use serde::{Deserialize, Serialize};
use std::{
    cmp::Reverse,
    collections::{BinaryHeap, HashMap, HashSet},
    ffi::OsStr,
    path::{Path, PathBuf},
    sync::Mutex,
    time::{Duration, Instant},
};
use tauri::ipc::Channel;

const HISTORY_MODULE: &str = "disk-analyzer";
const HISTORY_VERSION: u32 = 1;
const RANK_LIMIT: usize = 100;
static SCAN_LOCK: Mutex<()> = Mutex::new(());

#[tauri::command]
pub async fn scan_system_disk_capacity(op_id: String) -> Result<DiskSpaceInfo, String> {
    run(op_id, |_, _| {
        let drive = system_drive().ok_or("Could not identify the Windows system drive.")?;
        get_disk_free_space(format!("{drive}\\"))
    })
    .await
}

#[derive(Clone, Copy, Serialize)]
#[serde(rename_all = "kebab-case")]
enum Bucket {
    Apps,
    Videos,
    System,
    Photos,
    Other,
}

impl Bucket {
    const ALL: [Self; 5] = [
        Self::Apps,
        Self::Videos,
        Self::System,
        Self::Photos,
        Self::Other,
    ];
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct UsageBucket {
    id: Bucket,
    bytes: u64,
}

#[derive(Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
struct RankedItem {
    name: String,
    path: String,
    bytes: u64,
    partial: bool,
}

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
struct Baseline {
    version: u32,
    volume: u32,
    drive: String,
    at: i64,
    used: u64,
    folders: Vec<RankedItem>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct FolderChange {
    name: String,
    path: String,
    delta: i64,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Changes {
    since: i64,
    used_delta: i64,
    folders: Vec<FolderChange>,
}

#[derive(Clone, Copy, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DiskScanProgress {
    files: u64,
    skipped_folders: u64,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DiskUsage {
    drive: String,
    total_bytes: u64,
    free_bytes: u64,
    categories: Vec<UsageBucket>,
    folders: Vec<RankedItem>,
    files: Vec<RankedItem>,
    progress: DiskScanProgress,
    changes: Option<Changes>,
    history_saved: bool,
}

struct Directory {
    path: PathBuf,
    depth: u32,
    in_users: bool,
    group: Option<usize>,
    category: Option<Bucket>,
}

#[derive(Default)]
struct Measured {
    categories: [u64; 5],
    folders: Vec<RankedItem>,
    files: BinaryHeap<Reverse<(u64, PathBuf)>>,
    file_ids: HashSet<[u8; 16]>,
    progress: DiskScanProgress,
}

fn display_path(path: &Path) -> Option<String> {
    let text = path.to_str()?;
    Some(text.strip_prefix(r"\\?\").unwrap_or(text).to_owned())
}

impl Directory {
    fn child(&self, name: &OsStr, groups: &mut Vec<RankedItem>) -> Self {
        let path = self.path.join(name);
        let in_users = self.in_users || (self.depth == 0 && name.eq_ignore_ascii_case("Users"));
        // Root folders and each user's immediate folders form non-overlapping groups.
        let group = if (self.depth == 0 && !in_users) || (self.depth == 2 && in_users) {
            display_path(&path).zip(name.to_str()).map(|(path, name)| {
                let index = groups.len();
                groups.push(RankedItem {
                    name: name.to_owned(),
                    path,
                    bytes: 0,
                    partial: false,
                });
                index
            })
        } else {
            self.group
        };

        let category = if self.depth == 0
            && ["Windows", "Recovery"]
                .iter()
                .any(|folder| name.eq_ignore_ascii_case(folder))
        {
            Some(Bucket::System)
        } else if (self.depth == 0
            && ["Program Files", "Program Files (x86)", "ProgramData"]
                .iter()
                .any(|folder| name.eq_ignore_ascii_case(folder)))
            || (self.depth == 2 && in_users && name.eq_ignore_ascii_case("AppData"))
        {
            Some(Bucket::Apps)
        } else {
            self.category
        };

        Self {
            path,
            depth: self.depth + 1,
            in_users,
            group,
            category,
        }
    }
}

fn media_category(name: &OsStr) -> Bucket {
    let extension = Path::new(name)
        .extension()
        .unwrap_or_default()
        .as_encoded_bytes();
    if [
        "mp4", "mov", "mkv", "avi", "wmv", "webm", "m4v", "mpeg", "mpg", "mts", "m2ts",
    ]
    .iter()
    .any(|kind| extension.eq_ignore_ascii_case(kind.as_bytes()))
    {
        Bucket::Videos
    } else if [
        "jpg", "jpeg", "png", "gif", "webp", "heic", "heif", "avif", "tif", "tiff", "bmp", "dng",
        "cr2", "nef", "arw",
    ]
    .iter()
    .any(|kind| extension.eq_ignore_ascii_case(kind.as_bytes()))
    {
        Bucket::Photos
    } else {
        Bucket::Other
    }
}

impl Measured {
    fn file(&mut self, entry: Entry, directory: &Directory) {
        if entry.id != [0; 16] && !self.file_ids.insert(entry.id) {
            return;
        }
        self.progress.files += 1;
        let category = directory.category.unwrap_or_else(|| {
            if directory.depth == 0
                && ["pagefile.sys", "hiberfil.sys", "swapfile.sys"]
                    .iter()
                    .any(|name| entry.name.eq_ignore_ascii_case(name))
            {
                Bucket::System
            } else {
                media_category(&entry.name)
            }
        });
        let total = &mut self.categories[category as usize];
        *total = total.saturating_add(entry.bytes);
        if let Some(index) = directory.group {
            let group = &mut self.folders[index];
            group.bytes = group.bytes.saturating_add(entry.bytes);
        }
        if entry.bytes > 0
            && entry.name.to_str().is_some()
            && (self.files.len() < RANK_LIMIT
                || self
                    .files
                    .peek()
                    .is_some_and(|Reverse((smallest, _))| entry.bytes > *smallest))
        {
            self.files
                .push(Reverse((entry.bytes, directory.path.join(entry.name))));
            if self.files.len() > RANK_LIMIT {
                self.files.pop();
            }
        }
    }
}

fn measure(
    root: PathBuf,
    handle: &OpHandle,
    mut report: impl FnMut(DiskScanProgress),
) -> Result<(u32, Measured), String> {
    let mut reader = VolumeReader::new(&root)
        .map_err(|error| format!("Could not open the Windows drive: {error}"))?;
    let mut measured = Measured::default();
    let mut pending = vec![Directory {
        path: root,
        depth: 0,
        in_users: false,
        group: None,
        category: None,
    }];
    let mut last_update = Instant::now();
    while let Some(directory) = pending.pop() {
        check_cancel(handle)?;
        let result = reader.read(&directory.path, handle, |entry| {
            if entry.reparse {
                return;
            }
            if entry.directory {
                pending.push(directory.child(&entry.name, &mut measured.folders));
            } else {
                measured.file(entry, &directory);
            }
        });
        if let Err(error) = result {
            check_cancel(handle)?;
            if directory.depth == 0 {
                return Err(format!("Could not enumerate the Windows drive: {error}"));
            }
            measured.progress.skipped_folders += 1;
            if let Some(index) = directory.group {
                measured.folders[index].partial = true;
            }
        }
        if last_update.elapsed() >= Duration::from_millis(300) {
            report(measured.progress);
            last_update = Instant::now();
        }
    }
    check_cancel(handle)?;
    Ok((reader.volume, measured))
}

fn delta(now: u64, then: u64) -> i64 {
    (i128::from(now) - i128::from(then)).clamp(i128::from(i64::MIN), i128::from(i64::MAX)) as i64
}

fn compare(now: &Baseline, then: &Baseline) -> Option<Changes> {
    if now.volume != then.volume
        || now.drive != then.drive
        || then.version != HISTORY_VERSION
        || now.at < then.at
    {
        return None;
    }
    let before: HashMap<_, _> = then
        .folders
        .iter()
        .filter(|folder| !folder.partial)
        .map(|folder| (folder.path.as_str(), folder.bytes))
        .collect();
    let mut folders: Vec<_> = now
        .folders
        .iter()
        .filter(|folder| !folder.partial)
        .filter_map(|folder| {
            let delta = delta(folder.bytes, *before.get(folder.path.as_str())?);
            (delta != 0).then(|| FolderChange {
                name: folder.name.clone(),
                path: folder.path.clone(),
                delta,
            })
        })
        .collect();
    folders.sort_by(|left, right| {
        right
            .delta
            .unsigned_abs()
            .cmp(&left.delta.unsigned_abs())
            .then(left.path.cmp(&right.path))
    });
    Some(Changes {
        since: then.at,
        used_delta: delta(now.used, then.used),
        folders,
    })
}

#[tauri::command]
pub async fn scan_disk_usage(
    op_id: String,
    on_progress: Channel<DiskScanProgress>,
) -> Result<DiskUsage, String> {
    run(op_id, move |_, handle| {
        let _scan = SCAN_LOCK
            .try_lock()
            .map_err(|_| "Another Disk Analyzer scan is still running.")?;
        let drive = system_drive().ok_or("Could not identify the Windows system drive.")?;
        let root = PathBuf::from(format!(r"\\?\{drive}\"));
        let (volume, measured) = measure(root, handle, |progress| {
            let _ = on_progress.send(progress);
        })?;
        let space = get_disk_free_space(format!("{drive}\\"))?;
        let free_bytes = space.free_bytes.min(space.total_bytes);
        let snapshot = Baseline {
            version: HISTORY_VERSION,
            volume,
            drive: drive.clone(),
            at: chrono::Utc::now().timestamp_millis(),
            used: space.total_bytes - free_bytes,
            folders: measured.folders,
        };
        let previous = load_module_session(HISTORY_MODULE.into())
            .ok()
            .and_then(|data| serde_json::from_value(data).ok());
        let changes = previous.as_ref().and_then(|last| compare(&snapshot, last));
        check_cancel(handle)?;
        let history_saved = serde_json::to_value(&snapshot)
            .ok()
            .is_some_and(|value| save_module_session(HISTORY_MODULE.into(), value).is_ok());
        let folder_events = changes
            .as_ref()
            .filter(|_| history_saved)
            .map(|changes| {
                use crate::recent_changes::{ChangeEvent, ChangeKind};
                changes
                    .folders
                    .iter()
                    .map(|folder| {
                        let mut event = ChangeEvent::observation(
                            ChangeKind::Folder,
                            snapshot.at,
                            changes.since,
                            folder.name.clone(),
                            Some(folder.path.clone()),
                        );
                        event.bytes = folder.delta;
                        event
                    })
                    .collect()
            })
            .unwrap_or_default();
        crate::recent_changes::record_disk(snapshot.at, &space, folder_events);
        let mut folders: Vec<_> = snapshot
            .folders
            .into_iter()
            .filter(|folder| folder.bytes > 0)
            .collect();
        folders.sort_by(|left, right| {
            right
                .bytes
                .cmp(&left.bytes)
                .then(left.path.cmp(&right.path))
        });
        folders.truncate(RANK_LIMIT);
        let files = measured
            .files
            .into_sorted_vec()
            .into_iter()
            .filter_map(|Reverse((bytes, path))| {
                Some(RankedItem {
                    name: path.file_name()?.to_str()?.to_owned(),
                    path: display_path(&path)?,
                    bytes,
                    partial: false,
                })
            })
            .collect();
        let categories = Bucket::ALL
            .into_iter()
            .zip(measured.categories)
            .map(|(id, bytes)| UsageBucket { id, bytes })
            .collect();
        Ok(DiskUsage {
            drive,
            total_bytes: space.total_bytes,
            free_bytes,
            categories,
            folders,
            files,
            progress: measured.progress,
            changes,
            history_saved,
        })
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cancel::{cleanup_op, register_op};
    use std::fs;

    #[test]
    fn measures_allocations_and_counts_a_hard_link_once() {
        let root = tempfile::tempdir().unwrap();
        let videos = root.path().join("Videos");
        let photos = root.path().join("Pictures");
        fs::create_dir_all(&videos).unwrap();
        fs::create_dir_all(&photos).unwrap();
        let movie = videos.join("movie.mp4");
        fs::write(&movie, vec![1; 10000]).unwrap();
        fs::hard_link(&movie, videos.join("movie-link.mp4")).unwrap();
        fs::write(photos.join("photo.png"), vec![2; 6000]).unwrap();
        let id = "disk-usage-fixture-test";
        let result = measure(
            fs::canonicalize(root.path()).unwrap(),
            &register_op(id),
            |_| {},
        );
        cleanup_op(id);
        let (_, result) = result.unwrap();
        assert_eq!(result.progress.files, 2);
        assert_eq!(result.progress.skipped_folders, 0);
        assert!(result.categories[Bucket::Videos as usize] >= 10000);
        assert!(result.categories[Bucket::Photos as usize] >= 6000);
        assert_eq!(result.files.len(), 2);
        assert_eq!(
            result
                .folders
                .iter()
                .map(|folder| folder.bytes)
                .sum::<u64>(),
            result.categories.iter().sum::<u64>()
        );
    }

    #[test]
    fn compares_completed_folder_measurements_on_the_same_volume() {
        let folder = |name: &str, bytes, partial| RankedItem {
            name: name.into(),
            path: format!("C:\\{name}"),
            bytes,
            partial,
        };
        let baseline = |volume, at, used, folders| Baseline {
            version: HISTORY_VERSION,
            volume,
            drive: "C:".into(),
            at,
            used,
            folders,
        };
        let before = baseline(
            1,
            1,
            90,
            vec![folder("Videos", 40, false), folder("Windows", 30, false)],
        );
        let now = baseline(
            1,
            2,
            100,
            vec![folder("Videos", 50, false), folder("Windows", 2, true)],
        );
        let changes = compare(&now, &before).unwrap();
        assert_eq!(changes.used_delta, 10);
        assert_eq!(changes.folders.len(), 1);
        assert_eq!(changes.folders[0].delta, 10);
        assert!(compare(&now, &baseline(2, 1, 90, Vec::new())).is_none());
    }

    #[test]
    #[ignore = "reads directory metadata from the live Windows system volume"]
    fn measures_the_live_windows_volume() {
        let drive = system_drive().expect("Windows drive letter");
        let id = "disk-usage-live-test";
        let result = measure(
            PathBuf::from(format!(r"\\?\{drive}\")),
            &register_op(id),
            |_| {},
        );
        cleanup_op(id);
        let (_, result) = result.unwrap();
        let capacity = get_disk_free_space(format!("{drive}\\")).unwrap();
        assert!(capacity.total_bytes >= capacity.free_bytes);
        assert!(result.progress.files > 0);
        assert!(result.categories.iter().sum::<u64>() > 0);
        println!(
            "Measured {} files on {drive}; Windows reports {} used bytes",
            result.progress.files,
            capacity.total_bytes - capacity.free_bytes
        );
    }
}
