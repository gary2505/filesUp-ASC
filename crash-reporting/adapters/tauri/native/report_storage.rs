//! Bounded report storage. Files are published only after sync and close in app data.
use serde::Serialize;
use std::{
    fs::{self, OpenOptions},
    io::{self, Write},
    path::{Path, PathBuf},
    sync::Mutex,
    time::{Duration, SystemTime},
};

pub const MAX_REPORT_BYTES: usize = 256 * 1024;
const MAX_REPORTS: usize = 10;
const MAX_TOTAL_BYTES: u64 = 2 * 1024 * 1024;
const MAX_AGE: Duration = Duration::from_secs(7 * 24 * 60 * 60);
static WRITER: Mutex<()> = Mutex::new(());

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WriteResult {
    pub ok: bool,
    pub path: Option<String>,
    pub bytes: usize,
    pub error: Option<String>,
    pub report_id: Option<String>,
}
impl WriteResult {
    pub fn failure(error: &str) -> Self {
        Self {
            ok: false,
            path: None,
            bytes: 0,
            error: Some(error.into()),
            report_id: None,
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Fault {
    None,
    Write,
    Sync,
    Rename,
    Prune,
}

/// Error strings deliberately exclude local paths and supplied report text.
pub fn write_report(base: &Path, content: &str) -> WriteResult {
    write_report_inner(base, content, Fault::None)
}

fn write_report_inner(base: &Path, content: &str, fault: Fault) -> WriteResult {
    if content.len() > MAX_REPORT_BYTES {
        return WriteResult::failure("report-byte-limit");
    }
    let _guard = match WRITER.lock() {
        Ok(g) => g,
        Err(_) => return WriteResult::failure("storage-unavailable"),
    };
    let result = (|| -> io::Result<(PathBuf, String, bool)> {
        fs::create_dir_all(base)?;
        remove_abandoned_temps(base)?;
        let id = uuid::Uuid::new_v4().to_string();
        let temporary = base.join(format!("report-{id}.tmp"));
        let destination = base.join(format!("report-{id}.json"));
        let cleanup = TemporaryFile(temporary.clone());
        let mut file = OpenOptions::new()
            .create_new(true)
            .write(true)
            .open(&temporary)?;
        if fault == Fault::Write {
            return Err(io::Error::other("injected write failure"));
        }
        file.write_all(content.as_bytes())?;
        file.flush()?;
        if fault == Fault::Sync {
            return Err(io::Error::other("injected sync failure"));
        }
        file.sync_all()?;
        drop(file); // Windows requires closing the source before rename.
        if fault == Fault::Rename {
            return Err(io::Error::other("injected rename failure"));
        }
        // Same-directory rename publishes a complete record. UUID destinations are never reused.
        if destination.exists() {
            return Err(io::Error::new(
                io::ErrorKind::AlreadyExists,
                "report ID collision",
            ));
        }
        fs::rename(&temporary, &destination)?;
        drop(cleanup);
        // Retain the newest published record; previous records are touched only after publication.
        // Publication is successful even if a later retention cleanup fails.
        // Never report a failed write after publishing the reviewed record.
        let maintenance_ok = fault != Fault::Prune && prune_reports(base, &destination).is_ok();
        Ok((destination, id, maintenance_ok))
    })();
    match result {
        Ok((path, report_id, maintenance_ok)) => WriteResult {
            ok: true,
            path: Some(path.to_string_lossy().into_owned()),
            bytes: content.len(),
            error: if maintenance_ok {
                None
            } else {
                Some("report-retention-maintenance-failed".into())
            },
            report_id: Some(report_id),
        },
        Err(_) => WriteResult::failure("report-storage-failed"),
    }
}

struct TemporaryFile(PathBuf);
impl Drop for TemporaryFile {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}

fn report_files(base: &Path, extension: &str) -> io::Result<Vec<(PathBuf, u64, SystemTime)>> {
    let mut entries = Vec::new();
    for entry in fs::read_dir(base)? {
        let entry = entry?;
        let name = entry.file_name();
        let name = name.to_string_lossy();
        if !name.starts_with("report-")
            || entry.path().extension().and_then(|e| e.to_str()) != Some(extension)
        {
            continue;
        }
        let metadata = entry.metadata()?;
        if metadata.is_file() {
            entries.push((entry.path(), metadata.len(), metadata.modified()?));
        }
    }
    entries.sort_by(|a, b| b.2.cmp(&a.2).then_with(|| a.0.cmp(&b.0)));
    Ok(entries)
}

fn remove_abandoned_temps(base: &Path) -> io::Result<()> {
    // All writers in this process hold WRITER, so matching temp files are abandoned.
    for (path, _, _) in report_files(base, "tmp")? {
        fs::remove_file(path)?;
    }
    Ok(())
}

fn prune_reports(base: &Path, newest: &Path) -> io::Result<()> {
    let now = SystemTime::now();
    let mut count = 1;
    let mut bytes = fs::metadata(newest)?.len();
    for (path, size, modified) in report_files(base, "json")? {
        if path == newest {
            continue;
        }
        let expired = now.duration_since(modified).unwrap_or_default() > MAX_AGE;
        if expired || count >= MAX_REPORTS || bytes.saturating_add(size) > MAX_TOTAL_BYTES {
            fs::remove_file(path)?;
        } else {
            count += 1;
            bytes += size;
        }
    }
    Ok(())
}

/// Startup maintenance includes abandoned temporary files, without truncating valid reports.
pub fn maintain(base: &Path) -> io::Result<()> {
    let _guard = WRITER
        .lock()
        .map_err(|_| io::Error::other("storage unavailable"))?;
    fs::create_dir_all(base)?;
    remove_abandoned_temps(base)?;
    let now = SystemTime::now();
    for (path, _, modified) in report_files(base, "json")? {
        if now.duration_since(modified).unwrap_or_default() > MAX_AGE {
            fs::remove_file(path)?;
        }
    }
    if let Some((newest, _, _)) = report_files(base, "json")?.first() {
        prune_reports(base, newest)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reports_publication_success_when_later_retention_cleanup_fails() {
        let dir = super::super::test_directory().unwrap();
        let previous = write_report(dir.path(), "previous");
        let saved = write_report_inner(dir.path(), "reviewed", Fault::Prune);
        assert!(saved.ok);
        assert_eq!(
            saved.error.as_deref(),
            Some("report-retention-maintenance-failed")
        );
        assert_eq!(fs::read_to_string(saved.path.unwrap()).unwrap(), "reviewed");
        assert_eq!(
            fs::read_to_string(previous.path.unwrap()).unwrap(),
            "previous"
        );
    }
    #[test]
    fn restart_maintenance_expires_even_the_last_old_report() {
        let dir = super::super::test_directory().unwrap();
        let report = write_report(dir.path(), "old");
        let path = PathBuf::from(report.path.unwrap());
        OpenOptions::new()
            .write(true)
            .open(&path)
            .unwrap()
            .set_modified(SystemTime::now() - MAX_AGE - Duration::from_secs(1))
            .unwrap();
        maintain(dir.path()).unwrap();
        assert!(!path.exists());
    }
    #[test]
    fn publishes_unique_complete_records_and_survives_restart() {
        let dir = super::super::test_directory().unwrap();
        let results: Vec<_> = std::thread::scope(|scope| {
            let workers: Vec<_> = (0..8)
                .map(|i| {
                    let base = dir.path();
                    scope.spawn(move || write_report(base, &format!("{{\"index\":{i}}}")))
                })
                .collect();
            workers
                .into_iter()
                .map(|worker| worker.join().unwrap())
                .collect()
        });
        let mut ids = std::collections::HashSet::new();
        for result in results {
            assert!(result.ok);
            assert!(ids.insert(result.report_id.unwrap()));
            let path = result.path.unwrap();
            assert_eq!(fs::metadata(&path).unwrap().len(), result.bytes as u64);
            serde_json::from_str::<serde_json::Value>(&fs::read_to_string(path).unwrap()).unwrap();
        }
        maintain(dir.path()).unwrap();
        assert_eq!(report_files(dir.path(), "json").unwrap().len(), 8);
        assert!(report_files(dir.path(), "tmp").unwrap().is_empty());
    }
    #[test]
    fn failures_preserve_previous_record_and_remove_temporary() {
        let dir = super::super::test_directory().unwrap();
        let first = write_report(dir.path(), "previous");
        for fault in [Fault::Write, Fault::Sync, Fault::Rename] {
            let failed = write_report_inner(dir.path(), "new", fault);
            assert!(!failed.ok);
            assert_eq!(failed.bytes, 0);
            assert!(failed.path.is_none());
            assert_eq!(
                fs::read_to_string(first.path.as_ref().unwrap()).unwrap(),
                "previous"
            );
            assert!(report_files(dir.path(), "tmp").unwrap().is_empty());
        }
        let blocked = dir.path().join("file");
        fs::write(&blocked, "occupied").unwrap();
        assert!(!write_report(&blocked, "new").ok);
        assert!(!write_report(dir.path(), &"x".repeat(MAX_REPORT_BYTES + 1)).ok);
    }
    #[test]
    fn successful_publication_prunes_expired_evidence() {
        let dir = super::super::test_directory().unwrap();
        let previous = write_report(dir.path(), "old");
        let path = PathBuf::from(previous.path.unwrap());
        fs::OpenOptions::new()
            .write(true)
            .open(&path)
            .unwrap()
            .set_modified(SystemTime::now() - MAX_AGE - Duration::from_secs(1))
            .unwrap();
        let newest = write_report(dir.path(), "new");
        assert!(newest.ok);
        assert!(!path.exists());
        assert_eq!(fs::read_to_string(newest.path.unwrap()).unwrap(), "new");
    }
    #[test]
    fn retention_caps_count_bytes_and_abandoned_temporary_files() {
        let dir = super::super::test_directory().unwrap();
        fs::write(dir.path().join("report-abandoned.tmp"), "old partial").unwrap();
        for _ in 0..15 {
            assert!(write_report(dir.path(), &"x".repeat(MAX_REPORT_BYTES)).ok);
        }
        let files = report_files(dir.path(), "json").unwrap();
        assert!(files.len() <= MAX_REPORTS);
        assert!(files.iter().map(|e| e.1).sum::<u64>() <= MAX_TOTAL_BYTES);
        assert!(report_files(dir.path(), "tmp").unwrap().is_empty());
    }
}
