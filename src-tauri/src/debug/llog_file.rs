//! Free-text dev debug channel: `.ai/bundles/llog.md`.
//!
//! Writes short, machine-parsable records:
//!
//!     <t_ms>|<component>|<event>|<path>|<note>
//!
//! - `t_ms`     - milliseconds since app startup
//! - `component`- logical source (e.g. "DeleteEngine", "ClipboardEngine", "TestRunner", "P2")
//! - `event`    - event name (e.g. "TRY_BIN", "BIN_OK", "RESULT", "STEP", "ERROR")
//! - `path`     - file path or logical id
//! - `note`     - single-line extra info (newlines are stripped)
//!
//! This module is used by:
//! - llog.ts (frontend bridge via `log_frontend_event` command)
//! - delete_engine.rs / clipboard_engine.rs
//! - test_orchestrator.rs / test_cases.rs (assert on log lines)
//!
//! The file is truncated exactly once per process lifetime (first use after
//! launch), so every app start begins with a clean log while renderer reloads
//! keep earlier events of the same session intact.
//!
//! Design goals:
//! - Safe to call from multiple threads (single Mutex around the file path).
//! - Never panic in normal operation: failures are logged to stderr.
//! - Idempotent initialization via `OnceCell`.

use once_cell::sync::OnceCell;
use std::{
    fs::{self, OpenOptions},
    io::Write,
    path::{Path, PathBuf},
    sync::Mutex,
    time::Instant,
};

/// Monotonic start time of the application.
static APP_START: OnceCell<Instant> = OnceCell::new();

/// Path to `.ai/bundles/llog.md`, protected by a Mutex.
static LOG_FILE: OnceCell<Mutex<PathBuf>> = OnceCell::new();

/// Marker to ensure we truncate the log file only once per process lifetime.
static LOG_TRUNCATED: OnceCell<()> = OnceCell::new();

/// Return (and lazily initialize) the app start instant.
fn app_start() -> Instant {
    *APP_START.get_or_init(Instant::now)
}

/// Return (and lazily initialize) the log file path wrapped in a Mutex.
///
/// This:
/// - Ensures `.ai/bundles` directory exists at PROJECT ROOT (not src-tauri/)
/// - Ensures `.ai/bundles/llog.md` exists
/// - Truncates the log file exactly once per process lifetime
fn log_file() -> &'static Mutex<PathBuf> {
    init_log_file(PathBuf::from("../.ai/bundles/llog.md"))
}

fn init_log_file(file_path: PathBuf) -> &'static Mutex<PathBuf> {
    LOG_FILE.get_or_init(|| {
        let base = file_path.parent().expect("Log path must include a directory");

        if let Err(e) = fs::create_dir_all(base) {
            eprintln!("[DebugBundle] ❌ failed to create .ai/bundles directory: {e}");
        }

        // Truncate once at process startup (or on first use)
        LOG_TRUNCATED.get_or_init(|| {
            if let Err(e) = OpenOptions::new()
                .create(true)
                .write(true)
                .truncate(true)
                .open(&file_path)
            {
                eprintln!("[DebugBundle] ❌ failed to truncate {} on init: {e}", file_path.display());
            } else {
                eprintln!("[DebugBundle] ✅ {} initialized", file_path.display());
            }
        });

        Mutex::new(file_path)
    })
}

/// Initialize the llog channel.
///
/// Safe to call multiple times (idempotent); invoked from `src-tauri/src/lib.rs`
/// at app startup.
#[cfg(test)]
pub fn init_autotest(path: PathBuf) {
    let _ = app_start();
    let _ = init_log_file(path);
}

#[allow(dead_code)]
pub fn init() {
    let _ = app_start();
    let _ = log_file();
}

/// Append a short, machine-parsable record to llog.md.
///
/// `component`, `event`, `path`, and `note` should be short and single-line.
/// Any embedded newlines will be replaced with spaces.
///
/// Safe to call from multiple threads.
pub fn log_event(component: &str, event: &str, path: &Path, note: &str) {
    let elapsed_ms = app_start().elapsed().as_millis();

    let record = format!(
        "{}|{}|{}|{}|{}\n",
        elapsed_ms,
        component.replace('\n', " "),
        event.replace('\n', " "),
        path.to_string_lossy().replace('\n', " "),
        note.replace('\n', " ")
    );

    let guard = match log_file().lock() {
        Ok(g) => g,
        Err(poisoned) => {
            eprintln!("[DebugBundle] ❌ failed to lock log file mutex (poisoned)");
            poisoned.into_inner()
        }
    };

    if let Err(e) = OpenOptions::new()
        .create(true)
        .append(true)
        .open(&*guard)
        .and_then(|mut f| f.write_all(record.as_bytes()))
    {
        eprintln!("[DebugBundle] ❌ failed to write debug record: {e}");
    }
}

/// Read the entire llog.md as a String.
///
/// Primarily intended for internal tests (`test_cases.rs`,
/// `delete_system_tests.rs`) that assert on specific events being logged.
#[cfg(test)]
pub fn read_all() -> Option<String> {
    let guard = match log_file().lock() {
        Ok(g) => g,
        Err(poisoned) => {
            eprintln!("[DebugBundle] ❌ failed to lock log file mutex in read_all");
            poisoned.into_inner()
        }
    };

    match fs::read_to_string(&*guard) {
        Ok(content) => Some(content),
        Err(e) => {
            eprintln!("[DebugBundle] ❌ failed to read llog.md: {e}");
            None
        }
    }
}

/// Clear llog.md on demand (e.g. "Logs → Refresh", new PDF debug session).
///
/// This does NOT reset the app start time; timestamps continue from the
/// original `APP_START`. Only the file contents are truncated.
#[allow(dead_code)]
pub fn clear_for_refresh() -> Result<(), String> {
    let guard = match log_file().lock() {
        Ok(g) => g,
        Err(poisoned) => {
            eprintln!("[DebugBundle] ❌ failed to lock log file mutex in clear_for_refresh");
            poisoned.into_inner()
        }
    };

    match OpenOptions::new()
        .create(true)
        .write(true)
        .truncate(true)
        .open(&*guard)
    {
        Ok(_) => {
            eprintln!("[DebugBundle] ✅ llog.md cleared on refresh");
            Ok(())
        }
        Err(e) => {
            eprintln!("[DebugBundle] ❌ failed to clear llog.md on refresh: {e}");
            Err(format!("Failed to clear debug log: {e}"))
        }
    }
}
