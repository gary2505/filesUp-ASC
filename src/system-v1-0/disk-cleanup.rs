use crate::cancel::OpHandle;
use crate::cleanup_files::{database_files, local_path, walk_files, Candidate};
use crate::recent_changes::{record_cleanup, ChangeKind};
use crate::windows_scan::{check_cancel as cancel_check, run, system_drive};
use serde::{Deserialize, Serialize};
use std::{
    fs, io,
    path::Path,
    sync::Mutex,
    time::{Duration, SystemTime},
};
use winapi::um::shellapi::{
    SHEmptyRecycleBinW, SHQueryRecycleBinW, SHERB_NOCONFIRMATION, SHERB_NOPROGRESSUI,
    SHERB_NOSOUND, SHQUERYRBINFO,
};

const TEMP_MIN_AGE: Duration = Duration::from_secs(24 * 60 * 60);
static SCAN: Mutex<Option<Snapshot>> = Mutex::new(None);

#[derive(Clone, Copy, Deserialize, Serialize, PartialEq, Eq, Hash)]
#[serde(rename_all = "kebab-case")]
pub enum Category {
    Temporary,
    ChromeCache,
    AppCache,
    RecycleBin,
    Downloads,
    BrowserHistory,
    Cookies,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CategoryResult {
    id: Category,
    bytes: u64,
    items: u64,
    skipped: u64,
    available: bool,
    can_clean: bool,
    locations: Vec<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ScanResult {
    scan_id: String,
    system_drive: Option<String>,
    categories: Vec<CategoryResult>,
}

#[derive(Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CleanupResult {
    removed_bytes: u64,
    removed_items: u64,
    skipped_items: u64,
}

struct Snapshot {
    id: String,
    drive: Option<String>,
    groups: Vec<Group>,
}

struct Group {
    result: CategoryResult,
    candidates: Vec<Candidate>,
}

impl Group {
    fn new(id: Category, can_clean: bool) -> Self {
        Self {
            result: CategoryResult {
                id,
                bytes: 0,
                items: 0,
                skipped: 0,
                available: false,
                can_clean,
                locations: Vec::new(),
            },
            candidates: Vec::new(),
        }
    }

    fn add_location(&mut self, path: &Path) {
        self.result.available = true;
        let path = path.to_string_lossy();
        let path = path.strip_prefix(r"\\?\").unwrap_or(&path);
        if !self
            .result
            .locations
            .iter()
            .any(|existing| existing == path)
        {
            self.result.locations.push(path.to_owned());
        }
    }

    fn add_item(&mut self, bytes: u64) {
        self.result.bytes = self.result.bytes.saturating_add(bytes);
        self.result.items += 1;
    }
}

#[tauri::command]
pub async fn scan_disk_cleanup(op_id: String) -> Result<ScanResult, String> {
    run(op_id, |id, handle| {
        let mut slot = SCAN
            .try_lock()
            .map_err(|_| "Another disk cleanup operation is still running.")?;
        *slot = None;
        let snapshot = scan(id.to_owned(), handle, false)?;
        let result = ScanResult {
            scan_id: id.to_owned(),
            system_drive: snapshot.drive.clone(),
            categories: snapshot
                .groups
                .iter()
                .map(|group| group.result.clone())
                .collect(),
        };
        *slot = Some(snapshot);
        Ok(result)
    })
    .await
}

#[tauri::command]
pub async fn scan_cleanup_estimate(op_id: String) -> Result<Vec<CategoryResult>, String> {
    run(op_id, |_, handle| {
        let estimate = scan(String::new(), handle, true)?;
        Ok(estimate
            .groups
            .into_iter()
            .map(|group| group.result)
            .collect())
    })
    .await
}

#[tauri::command]
pub async fn clean_disk_categories(
    scan_id: String,
    categories: Vec<Category>,
    op_id: String,
) -> Result<CleanupResult, String> {
    run(op_id, move |_, handle| {
        let mut slot = SCAN
            .try_lock()
            .map_err(|_| "Another disk cleanup operation is still running.")?;
        let snapshot = slot
            .as_ref()
            .filter(|scan| scan.id == scan_id)
            .ok_or("This scan has expired. Scan again to review the current files.")?;
        if categories.is_empty()
            || categories.iter().any(|id| {
                !snapshot.groups.iter().any(|group| {
                    group.result.id == *id && group.result.can_clean && group.result.items > 0
                })
            })
        {
            return Err("Select categories with files from the current scan.".into());
        }
        let snapshot = slot.take().expect("validated scan");
        let mut result = CleanupResult::default();
        let finished = clean(snapshot, &categories, handle, &mut result);
        let label = match categories.as_slice() {
            [Category::Temporary] => "Temporary files cleared",
            [Category::ChromeCache] => "Chrome cache cleared",
            [Category::AppCache] => "App cache cleared",
            [Category::RecycleBin] => "Recycle Bin emptied",
            _ => "Disk cleanup removed files",
        };
        record_cleanup(
            ChangeKind::Cleanup,
            label,
            result.removed_bytes,
            result.removed_items,
            result.skipped_items,
        );
        finished.map(|()| result)
    })
    .await
}

fn scan_folder(
    group: &mut Group,
    path: &Path,
    older_than: Option<SystemTime>,
    handle: &OpHandle,
) -> Result<(), String> {
    let root = match local_path(path) {
        Ok(root) if root.is_dir() => root,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(()),
        _ => {
            group.result.skipped += 1;
            return Ok(());
        }
    };
    group.add_location(&root);
    let temporary = group.result.id == Category::Temporary;
    walk_files(
        &root,
        handle,
        |entry| {
            temporary
                && entry.depth() == 1
                && ["filesup", "filesup_undo"]
                    .iter()
                    .any(|name| entry.file_name().eq_ignore_ascii_case(name))
        },
        |entry| {
            let Ok((entry, metadata)) = entry else {
                group.result.skipped += 1;
                return;
            };
            if older_than
                .is_some_and(|cutoff| !metadata.modified().is_ok_and(|time| time <= cutoff))
            {
                return;
            }
            if group.result.can_clean {
                match Candidate::probe(entry.into_path()) {
                    Ok((file, candidate))
                        if older_than.is_none_or(|cutoff| {
                            file.metadata()
                                .and_then(|metadata| metadata.modified())
                                .is_ok_and(|time| time <= cutoff)
                        }) =>
                    {
                        group.add_item(candidate.bytes());
                        group.candidates.push(candidate);
                    }
                    Ok(_) => {}
                    Err(_) => group.result.skipped += 1,
                }
            } else {
                group.add_item(metadata.len());
            }
        },
    )
}

fn scan_browser_database(group: &mut Group, profile: &Path, filename: &str) {
    for (path, metadata) in database_files(profile, filename) {
        match metadata {
            Ok(metadata) if metadata.is_file() => {
                if let Some(parent) = path.parent() {
                    group.add_location(parent);
                }
                group.add_item(metadata.len());
            }
            Err(error) if error.kind() != io::ErrorKind::NotFound => group.result.skipped += 1,
            _ => {}
        }
    }
}

fn recycle_bin(drive: &str) -> Option<(u64, u64)> {
    let root: Vec<_> = format!("{drive}\\\0").encode_utf16().collect();
    let mut info = SHQUERYRBINFO {
        cbSize: size_of::<SHQUERYRBINFO>() as u32,
        i64Size: 0,
        i64NumItems: 0,
    };
    let result = unsafe { SHQueryRecycleBinW(root.as_ptr(), &mut info) };
    (result >= 0).then_some((info.i64Size.max(0) as u64, info.i64NumItems.max(0) as u64))
}

fn scan(id: String, handle: &OpHandle, estimate_only: bool) -> Result<Snapshot, String> {
    let mut temporary = Group::new(Category::Temporary, true);
    let mut chrome = Group::new(Category::ChromeCache, true);
    let mut apps = Group::new(Category::AppCache, true);
    let mut bin = Group::new(Category::RecycleBin, true);
    let mut downloads = Group::new(Category::Downloads, false);
    let mut history = Group::new(Category::BrowserHistory, false);
    let mut cookies = Group::new(Category::Cookies, false);

    if let Some(local) = dirs::data_local_dir() {
        scan_folder(
            &mut temporary,
            &local.join("Temp"),
            Some(SystemTime::now() - TEMP_MIN_AGE),
            handle,
        )?;
        scan_folder(&mut apps, &local.join("D3DSCache"), None, handle)?;
        let chrome_path = local.join(r"Google\Chrome\User Data");
        match local_path(&chrome_path).and_then(fs::read_dir) {
            Ok(profiles) => {
                for entry in profiles {
                    cancel_check(handle)?;
                    let Ok(entry) = entry else {
                        chrome.result.skipped += 1;
                        continue;
                    };
                    let name = entry.file_name();
                    let name = name.to_string_lossy();
                    if name != "Default"
                        && !name
                            .strip_prefix("Profile ")
                            .is_some_and(|id| id.parse::<u32>().is_ok())
                    {
                        continue;
                    }
                    let profile = entry.path();
                    for cache in ["Cache", "Code Cache", "GPUCache"] {
                        scan_folder(&mut chrome, &profile.join(cache), None, handle)?;
                    }
                    if estimate_only {
                        continue;
                    }
                    scan_browser_database(&mut history, &profile, "History");
                    scan_browser_database(&mut cookies, &profile, r"Network\Cookies");
                    scan_browser_database(&mut cookies, &profile, "Cookies");
                    for storage in [
                        "Local Storage",
                        "Session Storage",
                        "IndexedDB",
                        "Service Worker",
                        "WebStorage",
                    ] {
                        scan_folder(&mut cookies, &profile.join(storage), None, handle)?;
                    }
                }
            }
            Err(error) if error.kind() != io::ErrorKind::NotFound => {
                chrome.result.skipped += 1;
                history.result.skipped += 1;
                cookies.result.skipped += 1;
            }
            _ => {}
        }
    }
    let drive = system_drive();
    if estimate_only {
        cancel_check(handle)?;
        return Ok(Snapshot {
            id,
            drive,
            groups: vec![temporary, chrome, apps],
        });
    }
    if let Some(path) = dirs::download_dir() {
        scan_folder(&mut downloads, &path, None, handle)?;
    }
    if let Some((bytes, items)) = drive.as_deref().and_then(recycle_bin) {
        bin.result.available = true;
        bin.result.bytes = bytes;
        bin.result.items = items;
        bin.result.locations.push("shell:RecycleBinFolder".into());
    }
    cancel_check(handle)?;
    Ok(Snapshot {
        id,
        drive,
        groups: vec![temporary, chrome, apps, bin, downloads, history, cookies],
    })
}

fn empty_recycle_bin(drive: &str, bytes: u64, items: u64) -> bool {
    if recycle_bin(drive) != Some((bytes, items)) {
        return false;
    }
    let root: Vec<_> = format!("{drive}\\\0").encode_utf16().collect();
    let flags = SHERB_NOCONFIRMATION | SHERB_NOPROGRESSUI | SHERB_NOSOUND;
    // FilesUp has already shown the confirmation for the selected system-drive bin.
    (unsafe { SHEmptyRecycleBinW(std::ptr::null_mut(), root.as_ptr(), flags) }) >= 0
}

fn clean(
    snapshot: Snapshot,
    categories: &[Category],
    handle: &OpHandle,
    result: &mut CleanupResult,
) -> Result<(), String> {
    for group in snapshot
        .groups
        .into_iter()
        .filter(|group| categories.contains(&group.result.id))
    {
        cancel_check(handle)?;
        if group.result.id == Category::RecycleBin {
            let CategoryResult { bytes, items, .. } = group.result;
            if snapshot
                .drive
                .as_deref()
                .is_some_and(|drive| empty_recycle_bin(drive, bytes, items))
            {
                result.removed_bytes = result.removed_bytes.saturating_add(bytes);
                result.removed_items += items;
            } else {
                result.skipped_items += items;
            }
        }
        for candidate in group.candidates {
            cancel_check(handle)?;
            if candidate.remove().is_ok() {
                result.removed_bytes = result.removed_bytes.saturating_add(candidate.bytes());
                result.removed_items += 1;
            } else {
                result.skipped_items += 1;
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cancel::{cleanup_op, register_op};

    #[test]
    #[ignore = "reads live Windows file and Recycle Bin metadata"]
    fn scan_measures_live_windows_locations() {
        let id = "disk-cleanup-live-scan-test";
        let handle = register_op(id);
        let scanned = scan(id.into(), &handle, false);
        cleanup_op(id);
        let scanned = scanned.unwrap();
        assert_eq!(scanned.groups.len(), 7);
        assert!(scanned.groups.iter().any(|group| group.result.available));
        let estimate =
            tauri::async_runtime::block_on(scan_cleanup_estimate(format!("{id}-estimate")))
                .unwrap();
        assert_eq!(estimate.len(), 3);
        assert!(estimate.iter().all(|row| row.can_clean
            && matches!(
                row.id,
                Category::Temporary | Category::ChromeCache | Category::AppCache
            )));
        // Keep the diagnostic output free of file and directory names.
        let measured_items: u64 = scanned.groups.iter().map(|group| group.result.items).sum();
        println!("Measured {measured_items} items across Windows cleanup locations");
    }

    #[test]
    fn cleanup_removes_only_unchanged_files_from_the_scan() {
        let directory = tempfile::tempdir().unwrap();
        let removable = directory.path().join("old-cache");
        let changed = directory.path().join("changed-cache");
        let new = directory.path().join("new-cache");
        fs::write(&removable, b"existing cache").unwrap();
        fs::write(&changed, b"old version").unwrap();

        let id = "disk-cleanup-snapshot-test";
        let handle = register_op(id);
        let mut group = Group::new(Category::ChromeCache, true);
        scan_folder(&mut group, directory.path(), None, &handle).unwrap();
        assert_eq!(group.result.items, 2);
        assert_eq!(group.result.bytes, 25);

        fs::write(&changed, b"a replacement with a different size").unwrap();
        fs::write(&new, b"created after the scan").unwrap();
        let snapshot = Snapshot {
            id: id.into(),
            drive: None,
            groups: vec![group],
        };
        let mut result = CleanupResult::default();
        clean(snapshot, &[Category::ChromeCache], &handle, &mut result).unwrap();
        cleanup_op(id);

        assert_eq!(result.removed_items, 1);
        assert_eq!(result.removed_bytes, 14);
        assert_eq!(result.skipped_items, 1);
        assert!(!removable.exists());
        assert!(changed.exists());
        assert!(new.exists());
    }

    #[test]
    fn linked_files_are_excluded_from_cleanup() {
        let directory = tempfile::tempdir().unwrap();
        let outside = directory.path().join("original");
        let cache = directory.path().join("cache");
        fs::create_dir(&cache).unwrap();
        fs::write(&outside, b"keep this file").unwrap();
        fs::hard_link(&outside, cache.join("link")).unwrap();

        let id = "disk-cleanup-hard-link-test";
        let handle = register_op(id);
        let mut group = Group::new(Category::ChromeCache, true);
        scan_folder(&mut group, &cache, None, &handle).unwrap();
        cleanup_op(id);

        assert!(group.candidates.is_empty());
        assert_eq!(group.result.skipped, 1);
        assert!(outside.exists());
    }
}
