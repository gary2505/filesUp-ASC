use crate::{
    browser_profiles::{profiles, Profile},
    cancel::OpHandle,
    cleanup_files::{database_files, local_path, walk_files, Candidate},
    commands::os_integration::CleanupBrowser,
    windows_scan::{check_cancel, run},
};
use serde::Serialize;
use std::{
    collections::BTreeSet,
    fs, io,
    path::{Path, PathBuf},
    sync::Mutex,
};

static CACHE_SCAN: Mutex<Option<CacheSnapshot>> = Mutex::new(None);

struct CacheSnapshot {
    scan_id: String,
    files: Vec<Candidate>,
}

#[derive(Clone, Copy, Serialize)]
#[serde(rename_all = "kebab-case")]
enum Category {
    Cache,
    Cookies,
    History,
    Autofill,
    Passwords,
}

#[derive(Default)]
struct Measurement {
    bytes: Option<u64>,
    skipped: u64,
}

impl Measurement {
    fn add(&mut self, bytes: u64) {
        self.bytes = Some(self.bytes.unwrap_or(0).saturating_add(bytes));
    }

    fn measure_files(&mut self, root: &Path, names: &[&str]) {
        // Only filesystem metadata is read, including for login and cookie stores.
        for name in names {
            for (_, metadata) in database_files(root, name) {
                match metadata {
                    Ok(metadata) if metadata.is_file() => self.add(metadata.len()),
                    Err(error) if error.kind() != io::ErrorKind::NotFound => self.skipped += 1,
                    _ => {}
                }
            }
        }
    }

    fn measure_directory(
        &mut self,
        path: &Path,
        handle: &OpHandle,
        mut file_found: impl FnMut(PathBuf),
    ) -> Result<(), String> {
        let root = match local_path(path) {
            Ok(root) if root.is_dir() => root,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(()),
            _ => {
                self.skipped += 1;
                return Ok(());
            }
        };
        self.add(0);
        walk_files(
            &root,
            handle,
            |_| false,
            |entry| match entry {
                Ok((entry, metadata)) => {
                    self.add(metadata.len());
                    file_found(entry.into_path());
                }
                Err(_) => self.skipped += 1,
            },
        )
    }

    fn row(self, id: Category) -> PrivacyRow {
        PrivacyRow {
            id,
            bytes: self.bytes,
            skipped: self.skipped,
        }
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct PrivacyRow {
    id: Category,
    bytes: Option<u64>,
    skipped: u64,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PrivacyScan {
    scan_id: String,
    rows: Vec<PrivacyRow>,
    sites: Vec<String>,
    removable_bytes: u64,
    removable_files: usize,
}

#[derive(Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CacheCleanup {
    removed_bytes: u64,
    removed_items: u64,
    skipped_items: u64,
}

fn chromium_site(name: &str) -> Option<String> {
    let tag = name
        .strip_suffix(".indexeddb.leveldb")
        .or_else(|| name.strip_suffix(".indexeddb.blob"))?;
    let (scheme, origin) = tag.split_once('_')?;
    if !matches!(scheme, "http" | "https") {
        return None;
    }
    let (host, port) = origin.rsplit_once('_')?;
    port.parse::<u16>().ok()?;
    url::Host::parse(host).ok().map(|host| host.to_string())
}

fn firefox_site(name: &str) -> Option<String> {
    let origin = name
        .strip_prefix("https+++")
        .or_else(|| name.strip_prefix("http+++"))?;
    let host = origin.split(['+', '^']).next()?;
    url::Host::parse(host).ok().map(|host| host.to_string())
}

fn storage_sites(
    browser: CleanupBrowser,
    path: &Path,
    handle: &OpHandle,
) -> Result<Vec<String>, String> {
    let (root, host): (PathBuf, fn(&str) -> Option<String>) = if browser == CleanupBrowser::Firefox
    {
        (path.join(r"storage\default"), firefox_site)
    } else {
        (path.join("IndexedDB"), chromium_site)
    };
    let mut sites = BTreeSet::new();
    if let Ok(entries) = local_path(&root).and_then(fs::read_dir) {
        for entry in entries.flatten() {
            check_cancel(handle)?;
            if !entry.file_type().is_ok_and(|kind| kind.is_dir()) {
                continue;
            }
            if let Some(name) = entry.file_name().to_str().and_then(host) {
                sites.insert(name);
            }
        }
    }
    Ok(sites.into_iter().collect())
}

fn measure_profile(
    browser: CleanupBrowser,
    profile: Profile,
    scan_id: &str,
    handle: &OpHandle,
) -> Result<(PrivacyScan, CacheSnapshot), String> {
    let mut files = Vec::new();
    let mut cache = Measurement::default();
    for path in profile.caches {
        cache.measure_directory(&path, handle, |path| {
            if let Ok((_, candidate)) = Candidate::probe(path) {
                files.push(candidate);
            }
        })?;
    }

    let root = &profile.directory;
    let mut cookies = Measurement::default();
    let mut history = Measurement::default();
    let mut autofill = Measurement::default();
    let mut passwords = Measurement::default();
    if browser == CleanupBrowser::Firefox {
        cookies.measure_files(root, &["cookies.sqlite"]);
        for directory in [r"storage\default", r"storage\permanent"] {
            cookies.measure_directory(&root.join(directory), handle, |_| {})?;
        }
        history.measure_files(root, &["places.sqlite"]);
        autofill.measure_files(root, &["formhistory.sqlite", "autofill-profiles.json"]);
        passwords.measure_files(root, &["logins.json"]);
    } else {
        cookies.measure_files(root, &[r"Network\Cookies", "Cookies"]);
        for directory in [
            "IndexedDB",
            "Local Storage",
            "Session Storage",
            "Service Worker",
            "WebStorage",
        ] {
            cookies.measure_directory(&root.join(directory), handle, |_| {})?;
        }
        history.measure_files(root, &["History"]);
        autofill.measure_files(root, &["Web Data", "Account Web Data"]);
        passwords.measure_files(root, &["Login Data", "Login Data For Account"]);
    }
    let sites = storage_sites(browser, root, handle)?;
    check_cancel(handle)?;
    let scan = PrivacyScan {
        scan_id: scan_id.to_owned(),
        rows: vec![
            cache.row(Category::Cache),
            cookies.row(Category::Cookies),
            history.row(Category::History),
            autofill.row(Category::Autofill),
            passwords.row(Category::Passwords),
        ],
        sites,
        removable_bytes: files
            .iter()
            .fold(0u64, |sum, file| sum.saturating_add(file.bytes())),
        removable_files: files.len(),
    };
    Ok((
        scan,
        CacheSnapshot {
            scan_id: scan_id.to_owned(),
            files,
        },
    ))
}

#[tauri::command]
pub async fn scan_browser_privacy(
    browser: CleanupBrowser,
    profile_id: String,
    op_id: String,
) -> Result<PrivacyScan, String> {
    run(op_id, move |id, handle| {
        let mut current = CACHE_SCAN
            .try_lock()
            .map_err(|_| "Another browser privacy operation is still running.")?;
        *current = None;
        let profile = profiles(browser)
            .into_iter()
            .find(|profile| profile.label.id == profile_id)
            .ok_or("The selected browser profile is no longer available.")?;
        let (scan, snapshot) = measure_profile(browser, profile, id, handle)?;
        *current = Some(snapshot);
        Ok(scan)
    })
    .await
}

fn clean_cache(
    snapshot: CacheSnapshot,
    handle: &OpHandle,
    result: &mut CacheCleanup,
) -> Result<(), String> {
    for file in snapshot.files {
        check_cancel(handle)?;
        if file.remove().is_ok() {
            result.removed_bytes = result.removed_bytes.saturating_add(file.bytes());
            result.removed_items += 1;
        } else {
            result.skipped_items += 1;
        }
    }
    Ok(())
}

#[tauri::command]
pub async fn clear_browser_cache(scan_id: String, op_id: String) -> Result<CacheCleanup, String> {
    run(op_id, move |_, handle| {
        let mut current = CACHE_SCAN
            .try_lock()
            .map_err(|_| "Another browser privacy operation is still running.")?;
        if !current
            .as_ref()
            .is_some_and(|snapshot| snapshot.scan_id == scan_id)
        {
            return Err(
                "This scan has expired. Scan again before clearing the browser cache.".into(),
            );
        }
        let snapshot = current.take().expect("validated cache scan");
        let mut result = CacheCleanup::default();
        let finished = clean_cache(snapshot, handle, &mut result);
        crate::recent_changes::record_cleanup(
            crate::recent_changes::ChangeKind::BrowserCleanup,
            "Browser cache cleared",
            result.removed_bytes,
            result.removed_items,
            result.skipped_items,
        );
        finished.map(|()| result)
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        browser_profiles::ProfileLabel,
        cancel::{cleanup_op, register_op},
    };

    #[test]
    fn measures_profile_stores_and_clears_cache_only() {
        let root = tempfile::tempdir().unwrap();
        let cache = root.path().join("Cache");
        let indexed_db = root
            .path()
            .join(r"IndexedDB\https_example.com_0.indexeddb.leveldb");
        fs::create_dir(&cache).unwrap();
        fs::create_dir_all(&indexed_db).unwrap();
        fs::write(cache.join("asset"), b"cache bytes").unwrap();
        fs::write(indexed_db.join("storage"), b"site storage").unwrap();
        fs::write(root.path().join("Cookies"), b"cookie storage").unwrap();
        fs::write(root.path().join("History"), b"history data").unwrap();
        fs::write(root.path().join("History-wal"), b"wal").unwrap();
        fs::write(root.path().join("Login Data"), b"login store").unwrap();

        let id = "browser-privacy-fixture";
        let handle = register_op(id);
        let profile = Profile {
            label: ProfileLabel {
                id: "Default".into(),
                name: "Default profile".into(),
            },
            directory: root.path().to_path_buf(),
            caches: vec![cache.clone()],
        };
        let (scan, snapshot) =
            measure_profile(CleanupBrowser::Chrome, profile, id, &handle).unwrap();
        assert_eq!(scan.sites, ["example.com"]);
        assert_eq!(scan.rows[0].bytes, Some(11));
        assert_eq!(scan.rows[1].bytes, Some(26));
        assert_eq!(scan.rows[2].bytes, Some(15));
        assert_eq!(scan.rows[4].bytes, Some(11));
        let mut removed = CacheCleanup::default();
        clean_cache(snapshot, &handle, &mut removed).unwrap();
        cleanup_op(id);
        assert_eq!(removed.removed_items, 1);
        assert!(!cache.join("asset").exists());
        assert!(root.path().join("Cookies").exists());
        assert!(root.path().join("History").exists());
        assert!(root.path().join("Login Data").exists());
        assert!(indexed_db.join("storage").exists());
    }

    #[test]
    fn site_names_come_only_from_supported_web_origins() {
        assert_eq!(
            chromium_site("https_example.com_0.indexeddb.leveldb").as_deref(),
            Some("example.com")
        );
        assert_eq!(
            firefox_site("https+++example.com+8443^partitionKey=example").as_deref(),
            Some("example.com")
        );
        assert!(chromium_site("chrome-extension_abc_0.indexeddb.leveldb").is_none());
        assert!(firefox_site("moz-extension+++abc").is_none());
    }

    #[test]
    #[ignore = "reads local browser profile and file metadata without deleting any files"]
    fn measures_live_browser_profiles() {
        let id = "browser-privacy-live";
        let handle = register_op(id);
        let mut measured = 0;
        for browser in [
            CleanupBrowser::Chrome,
            CleanupBrowser::Edge,
            CleanupBrowser::Firefox,
        ] {
            if browser.executable().is_none() {
                continue;
            }
            for profile in profiles(browser) {
                let (scan, _) = measure_profile(browser, profile, id, &handle).unwrap();
                assert_eq!(scan.rows.len(), 5);
                if scan.rows.iter().any(|row| row.bytes.is_some()) {
                    measured += 1;
                }
            }
        }
        cleanup_op(id);
        assert!(measured > 0);
        println!("Measured data-store sizes for {measured} live browser profiles");
    }
}
