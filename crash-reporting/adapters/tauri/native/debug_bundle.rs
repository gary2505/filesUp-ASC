//! Native diagnostics collect categorical evidence only: no paths, panic messages or free text.
use super::report_storage::{self, WriteResult};
use once_cell::sync::OnceCell;
use serde::Serialize;
use std::{
    fs::{self, OpenOptions},
    io::{self, Read, Seek, SeekFrom, Write},
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, AtomicU8, Ordering},
        Mutex,
    },
    time::Instant,
};

const MAX_NATIVE_BYTES: u64 = 64 * 1024;
const MAX_NATIVE_FILES: usize = 6;
const MAX_TAIL_BYTES: usize = 24 * 1024;
// 0=off, 1=crashOnly, 2=crashPerf, 3=full; bit 2 enables telemetry.
static POLICY: AtomicU8 = AtomicU8::new(1);
static POLICY_LOCK: Mutex<()> = Mutex::new(());
static START: OnceCell<Instant> = OnceCell::new();
static SESSION: OnceCell<NativeSession> = OnceCell::new();
static PANIC_PATH: OnceCell<PathBuf> = OnceCell::new();
static PANIC_ENTERED: AtomicBool = AtomicBool::new(false);

struct NativeSession {
    directory: PathBuf,
    interrupted: bool,
    lock: Mutex<()>,
}

pub fn init() {
    START.get_or_init(Instant::now);
}

pub fn init_directory(base: &Path) -> Result<(), String> {
    if SESSION.get().is_some() {
        return Ok(());
    }
    report_storage::maintain(&base.join("reports")).map_err(|_| "report-maintenance-failed")?;
    let session = open_session(&base.join("native")).map_err(|_| "native-session-unavailable")?;
    let _ = PANIC_PATH.set(session.directory.join("panic-current.jsonl"));
    let _ = SESSION.set(session);
    Ok(())
}

fn open_session(directory: &Path) -> io::Result<NativeSession> {
    fs::create_dir_all(directory)?;
    let interrupted = directory.join("session-active").exists();
    // Rotation occurs before creation/truncation and retains the previous run on restart.
    for name in ["events-current.jsonl", "panic-current.jsonl"] {
        let current = directory.join(name);
        if current.is_file() {
            fs::rename(
                &current,
                directory.join(format!("previous-{}.jsonl", uuid::Uuid::new_v4())),
            )?;
        }
    }
    prune_native(directory)?;
    fs::write(
        directory.join("session-active"),
        b"interrupted-session-evidence-only\n",
    )?;
    Ok(NativeSession {
        directory: directory.to_owned(),
        interrupted,
        lock: Mutex::new(()),
    })
}

fn prune_native(directory: &Path) -> io::Result<()> {
    let mut files = Vec::new();
    for entry in fs::read_dir(directory)? {
        let entry = entry?;
        if entry.file_name().to_string_lossy().starts_with("previous-")
            && entry.path().extension().and_then(|x| x.to_str()) == Some("jsonl")
        {
            let metadata = entry.metadata()?;
            if metadata.is_file() {
                files.push((entry.path(), metadata.modified()?, metadata.len()));
            }
        }
    }
    files.sort_by(|a, b| b.1.cmp(&a.1));
    let mut retained = 0;
    let now = std::time::SystemTime::now();
    for (index, (path, modified, bytes)) in files.into_iter().enumerate() {
        if now.duration_since(modified).unwrap_or_default().as_secs() > 7 * 24 * 60 * 60
            || index >= MAX_NATIVE_FILES
            || bytes > MAX_NATIVE_BYTES
            || retained + bytes > MAX_NATIVE_BYTES * MAX_NATIVE_FILES as u64
        {
            fs::remove_file(path)?;
        } else {
            retained += bytes;
        }
    }
    Ok(())
}

pub fn clean_exit() {
    if let Some(session) = SESSION.get() {
        let _ = fs::remove_file(session.directory.join("session-active"));
    }
}

fn level() -> u8 {
    POLICY.load(Ordering::Acquire) & 3
}
fn full_enabled() -> bool {
    POLICY.load(Ordering::Acquire) == 7
}

/// Deliberately ignores arbitrary component/path/note input before any diagnostic allocation.
pub fn log_event(_component: &str, event: &str, _path: &Path, _note: &str) {
    if level() == 0 {
        return;
    }
    let category = match event {
        "PANIC" => "panic",
        "ERROR" | "FAIL" | "SETTINGS_LOAD_FAIL" => "error",
        "RUN_START" | "READY" | "SETUP_DONE" => "startup",
        _ => {
            if !full_enabled() {
                return;
            }
            "event"
        }
    };
    append_category(category);
}

pub fn append_exception() {
    if level() != 0 {
        append_category("error");
    }
}
fn append_category(category: &str) {
    let Some(session) = SESSION.get() else {
        return;
    };
    let Ok(_guard) = session.lock.try_lock() else {
        return;
    };
    if level() == 0 || (category == "event" && !full_enabled()) {
        return;
    }
    let path = session.directory.join("events-current.jsonl");
    if fs::metadata(&path)
        .map(|m| m.len() >= MAX_NATIVE_BYTES)
        .unwrap_or(false)
    {
        return;
    }
    let elapsed = START.get_or_init(Instant::now).elapsed().as_millis();
    let record = format!("{{\"category\":\"{category}\",\"elapsedMs\":{elapsed}}}\n");
    if let Ok(mut file) = OpenOptions::new().create(true).append(true).open(path) {
        let _ = file.write_all(record.as_bytes());
    }
}

/// Best effort, one attempt, no logger mutex, IPC, async work, payload formatting or source paths.
pub fn record_panic() {
    if level() == 0 {
        return;
    }
    let Some(path) = PANIC_PATH.get() else {
        return;
    };
    record_panic_at(path, &PANIC_ENTERED);
}
fn record_panic_at(path: &Path, entered: &AtomicBool) {
    if entered.swap(true, Ordering::AcqRel) {
        return;
    }
    if fs::metadata(path)
        .map(|m| m.len() >= MAX_NATIVE_BYTES)
        .unwrap_or(false)
    {
        return;
    }
    if let Ok(mut file) = OpenOptions::new().create(true).append(true).open(path) {
        let _ = file.write_all(b"{\"category\":\"panic\"}\n");
        let _ = file.sync_data();
    }
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NativeTail {
    pub interrupted_session: bool,
    pub content: String,
    pub truncated: bool,
}

fn safe_tail(directory: &Path, interrupted: bool) -> io::Result<NativeTail> {
    let mut files: Vec<_> = fs::read_dir(directory)?
        .filter_map(Result::ok)
        .filter(|e| e.path().extension().and_then(|x| x.to_str()) == Some("jsonl"))
        .collect();
    files.sort_by_key(|e| std::cmp::Reverse(e.metadata().and_then(|m| m.modified()).ok()));
    let mut content = String::new();
    let mut truncated = false;
    let mut budget = MAX_TAIL_BYTES;
    for entry in files.into_iter().take(MAX_NATIVE_FILES + 2) {
        if budget == 0 {
            truncated = true;
            break;
        }
        let mut file = fs::File::open(entry.path())?;
        let size = file.metadata()?.len();
        let take = size.min(budget as u64);
        if size > take {
            truncated = true;
            file.seek(SeekFrom::End(-(take as i64)))?;
        }
        let mut bytes = Vec::with_capacity(take as usize);
        file.take(take).read_to_end(&mut bytes)?;
        budget -= bytes.len();
        // Parse and rebuild only allowlisted categories and numeric timing; old/raw content is dropped.
        for line in String::from_utf8_lossy(&bytes).lines() {
            if let Ok(value) = serde_json::from_str::<serde_json::Value>(line) {
                if let Some(category @ ("panic" | "error" | "startup" | "event")) =
                    value.get("category").and_then(|v| v.as_str())
                {
                    let elapsed = value.get("elapsedMs").and_then(|v| v.as_u64()).unwrap_or(0);
                    content.push_str(&format!(
                        "{{\"category\":\"{category}\",\"elapsedMs\":{elapsed}}}\n"
                    ));
                }
            }
        }
    }
    Ok(NativeTail {
        interrupted_session: interrupted,
        content,
        truncated,
    })
}

pub fn get_native_diagnostic_tail(consent: bool) -> Result<NativeTail, String> {
    let _policy_guard = POLICY_LOCK
        .lock()
        .map_err(|_| "diagnostic-policy-unavailable")?;
    if !consent || !full_enabled() {
        return Err("native-review-requires-consent-and-full-policy".into());
    }
    let session = SESSION.get().ok_or("native-session-unavailable")?;
    safe_tail(&session.directory, session.interrupted).map_err(|_| "native-tail-unavailable".into())
}

pub fn set_diagnostic_policy(
    telemetry_enabled: bool,
    crash_report_level: String,
) -> Result<(), String> {
    let _policy_guard = POLICY_LOCK
        .lock()
        .map_err(|_| "diagnostic-policy-unavailable")?;
    let next = match crash_report_level.as_str() {
        "off" => 0,
        "crashOnly" => 1,
        "crashPerf" => 2,
        "full" => 3,
        _ => return Err("invalid-diagnostic-policy".into()),
    } | if telemetry_enabled { 4 } else { 0 };
    let previous = POLICY.swap(next, Ordering::AcqRel);
    if (next & 3) < (previous & 3) || (previous & 4 != 0 && next & 4 == 0) {
        if let Some(session) = SESSION.get() {
            let _session_guard = session.lock.lock().map_err(|_| "native-log-unavailable")?;
            // Report files are generated diagnostics only; lowering policy purges prior richer captures.
            if let Some(base) = session.directory.parent() {
                if let Ok(entries) = fs::read_dir(base.join("reports")) {
                    for entry in entries.flatten() {
                        let name = entry.file_name();
                        let name = name.to_string_lossy();
                        if name.starts_with("report-")
                            && [Some("json"), Some("tmp")]
                                .contains(&entry.path().extension().and_then(|x| x.to_str()))
                        {
                            fs::remove_file(entry.path())
                                .map_err(|_| "retained-diagnostic-purge-failed")?;
                        }
                    }
                }
            }
            if next & 3 == 0 {
                if let Ok(entries) = fs::read_dir(&session.directory) {
                    for entry in entries.flatten() {
                        if entry.path().extension().and_then(|x| x.to_str()) == Some("jsonl") {
                            fs::remove_file(entry.path())
                                .map_err(|_| "retained-diagnostic-purge-failed")?;
                        }
                    }
                }
            }
        }
    }
    Ok(())
}

pub fn create_debug_report_id() -> String {
    uuid::Uuid::new_v4().to_string()
}

pub fn write_debug_bundle(base: &Path, md: &str) -> WriteResult {
    let _policy_guard = match POLICY_LOCK.lock() {
        Ok(guard) => guard,
        Err(_) => return WriteResult::failure("diagnostic-policy-unavailable"),
    };
    if level() == 0 {
        return WriteResult::failure("diagnostic-policy-off");
    }
    if md.len() > report_storage::MAX_REPORT_BYTES {
        return WriteResult::failure("report-byte-limit");
    }
    // The frontend sends the frozen, redacted core JSON snapshot, never legacy raw markdown.
    if let Err(error) = validate_report(&md, POLICY.load(Ordering::Acquire)) {
        return WriteResult::failure(error);
    }
    let mut result = report_storage::write_report(&base, &md);
    if result.ok {
        if let Ok(value) = serde_json::from_str::<serde_json::Value>(&md) {
            result.report_id = value
                .get("reportId")
                .and_then(|v| v.as_str())
                .map(str::to_owned);
        }
    }
    result
}

fn validate_report(content: &str, policy: u8) -> Result<(), &'static str> {
    if policy & 3 == 0 {
        return Err("diagnostic-policy-off");
    }
    if content.len() > super::report_storage::MAX_REPORT_BYTES {
        return Err("report-byte-limit");
    }
    let value: serde_json::Value =
        serde_json::from_str(content).map_err(|_| "report-must-be-bounded-json")?;
    let object = value.as_object().ok_or("invalid-report-schema")?;
    const ENVELOPE: &[&str] = &[
        "schemaVersion",
        "reportId",
        "sessionId",
        "buildId",
        "capturedAt",
        "category",
        "firstCause",
        "logs",
        "telemetry",
        "activeOps",
        "recentCompletedOps",
        "native",
        "devTail",
        "captureStatus",
        "comment",
        "truncated",
    ];
    if object.keys().any(|key| !ENVELOPE.contains(&key.as_str()))
        || value.get("schemaVersion").and_then(|v| v.as_u64()) != Some(1)
    {
        return Err("invalid-report-schema");
    }
    if value
        .get("reportId")
        .and_then(|v| v.as_str())
        .filter(|id| {
            !id.is_empty()
                && id.len() <= 100
                && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
        })
        .is_none()
    {
        return Err("invalid-report-id");
    }
    if !matches!(
        value.get("category").and_then(|v| v.as_str()),
        Some("fatal" | "runtime" | "startup" | "resource" | "cancelled")
    ) {
        return Err("invalid-report-category");
    }
    for field in ["sessionId", "buildId"] {
        if let Some(text) = value.get(field).and_then(|v| v.as_str()) {
            if text.len() > 100
                || !text
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '.' || c == '_')
            {
                return Err("invalid-report-identity");
            }
        }
    }
    if let Some(cause) = value.get("firstCause").and_then(|v| v.as_object()) {
        if cause
            .keys()
            .any(|key| !["category", "name", "code", "message", "stack"].contains(&key.as_str()))
            || cause.get("category") != value.get("category")
        {
            return Err("invalid-first-cause");
        }
    } else {
        return Err("invalid-first-cause");
    }
    // Dev-channel tail: raw developer text by design (mirrors llog.md), shape-bounded.
    if let Some(tail) = value.get("devTail") {
        if !tail.is_null() {
            let tail_object = tail.as_object().ok_or("invalid-dev-tail")?;
            if !tail_object
                .keys()
                .all(|key| ["lines", "truncated"].contains(&key.as_str()))
            {
                return Err("invalid-dev-tail");
            }
            let lines = tail_object
                .get("lines")
                .and_then(|v| v.as_array())
                .ok_or("invalid-dev-tail")?;
            if lines.len() > 100 {
                return Err("dev-tail-entry-limit");
            }
            let mut bytes = 0usize;
            for line in lines {
                let text = line.as_str().ok_or("invalid-dev-tail")?;
                if text.len() > 512 {
                    return Err("dev-tail-string-limit");
                }
                bytes += text.len();
            }
            if bytes > 48 * 1024 {
                return Err("dev-tail-byte-limit");
            }
            if let Some(truncated) = tail_object.get("truncated") {
                if !truncated.is_boolean() {
                    return Err("invalid-dev-tail");
                }
            }
        }
    }
    if let Some(statuses) = value.get("captureStatus").and_then(|v| v.as_object()) {
        if statuses
            .keys()
            .any(|key| !["logs", "telemetry", "operations", "native", "devTail"].contains(&key.as_str()))
            || statuses.values().any(|v| {
                !matches!(
                    v.as_str(),
                    Some("captured" | "unavailable" | "disabled" | "failed" | "truncated")
                )
            })
        {
            return Err("invalid-capture-status");
        }
    }
    let diagnostics = policy & 4 != 0;
    for field in ["logs", "telemetry", "activeOps", "recentCompletedOps"] {
        let entries = value
            .get(field)
            .and_then(|v| v.as_array())
            .ok_or("invalid-report-schema")?;
        if field == "telemetry"
            && policy & 3 == 2
            && entries.iter().any(|event| {
                !event
                    .get("type")
                    .and_then(|v| v.as_str())
                    .map(|kind| {
                        kind.starts_with("perf.")
                            || kind.starts_with("perf:")
                            || kind.starts_with("performance.")
                            || kind.starts_with("performance:")
                    })
                    .unwrap_or(false)
            })
        {
            return Err("report-policy-mismatch");
        }
        let allowed = diagnostics && (field != "telemetry" || policy & 3 >= 2);
        if !allowed && !entries.is_empty() {
            return Err("report-policy-mismatch");
        }
    }
    if !value.get("native").map(|v| v.is_null()).unwrap_or(true) && policy != 7 {
        return Err("report-policy-mismatch");
    }
    if !diagnostics {
        if value.get("comment").and_then(|v| v.as_str()).unwrap_or("") != "" {
            return Err("report-policy-mismatch");
        }
        if let Some(cause) = value.get("firstCause").and_then(|v| v.as_object()) {
            if cause.keys().any(|key| key != "category") {
                return Err("report-policy-mismatch");
            }
        }
    }
    let mut nodes = 0;
    /// `free_text` permits reviewed free-text keys (firstCause message/stack);
    /// `raw_strings` permits dev-channel text (devTail) without redaction checks.
    fn walk(
        value: &serde_json::Value,
        depth: usize,
        nodes: &mut usize,
        evidence: bool,
        free_text: bool,
        raw_strings: bool,
    ) -> Result<(), &'static str> {
        *nodes += 1;
        if *nodes > 4000 || depth > 12 {
            return Err("report-traversal-limit");
        }
        const FIELDS: &[&str] = &[
            "ts",
            "timestamp",
            "createdAt",
            "updatedAt",
            "duration",
            "durationMs",
            "elapsedMs",
            "level",
            "scope",
            "type",
            "kind",
            "category",
            "name",
            "code",
            "panel",
            "phase",
            "status",
            "id",
            "opId",
            "progress",
            "folders",
            "files",
            "sizeBytes",
            "bytes",
            "count",
            "total",
            "flag",
            "ok",
            "success",
            "cancelled",
            "error",
            "message",
            "stack",
            "data",
            "details",
            "reason",
            "content",
            "interruptedSession",
            "truncated",
            "omitted",
        ];
        match value {
            serde_json::Value::Object(map) => {
                if map.len() > 100 {
                    return Err("report-entry-limit");
                }
                for (key, child) in map {
                    if evidence && !FIELDS.contains(&key.as_str()) {
                        return Err("report-field-not-allowed");
                    }
                    if evidence
                        && !free_text
                        && ["message", "error", "reason", "content", "details", "data"]
                            .contains(&key.as_str())
                        && child
                            .as_str()
                            .map(|s| !s.starts_with("[OMITTED:"))
                            .unwrap_or(false)
                    {
                        return Err("report-free-text-not-allowed");
                    }
                    let child_evidence = evidence
                        || [
                            "firstCause",
                            "logs",
                            "telemetry",
                            "activeOps",
                            "recentCompletedOps",
                            "native",
                        ]
                        .contains(&key.as_str());
                    let child_free_text = free_text || key == "firstCause";
                    let child_raw_strings = raw_strings || key == "devTail";
                    walk(child, depth + 1, nodes, child_evidence, child_free_text, child_raw_strings)?;
                }
            }
            serde_json::Value::Array(array) => {
                if array.len() > 101 {
                    return Err("report-entry-limit");
                }
                for child in array {
                    walk(child, depth + 1, nodes, evidence, free_text, raw_strings)?;
                }
            }
            serde_json::Value::String(string) => {
                if string.len() > 16 * 1024 {
                    return Err("report-string-limit");
                }
                if raw_strings {
                    return Ok(());
                }
                let lower = string.to_ascii_lowercase();
                if string.contains(":\\")
                    || string.contains(":/")
                    || string.contains("\\\\")
                    || string.contains('@')
                    || string.starts_with('/')
                    || [
                        "http:",
                        "https:",
                        "file:",
                        "mailto:",
                        "password=",
                        "password:",
                        "secret=",
                        "secret:",
                        "token=",
                        "token:",
                        "api_key=",
                        "apikey=",
                        "authorization=",
                        "bearer ",
                        "sk-",
                        "ghp_",
                        "github_pat_",
                    ]
                    .iter()
                    .any(|pattern| lower.contains(pattern))
                {
                    return Err("report-needs-redaction");
                }
            }
            _ => {}
        }
        Ok(())
    }
    walk(&value, 0, &mut nodes, false, false, false)
}
/// Internal test harness reads only the same redacted categorical stream.
/// Not wired into app commands: the app dev channel reads llog.md instead
/// (src-tauri/src/debug/llog_file.rs).
#[allow(dead_code)]
pub fn read_all() -> Option<String> {
    let session = SESSION.get()?;
    safe_tail(&session.directory, session.interrupted)
        .ok()
        .map(|tail| tail.content)
}
pub fn clear_for_refresh() -> Result<(), String> {
    let Some(session) = SESSION.get() else {
        return Ok(());
    };
    let _guard = session.lock.lock().map_err(|_| "native-log-unavailable")?;
    let path = session.directory.join("events-current.jsonl");
    match fs::remove_file(path) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(_) => Err("native-log-clear-failed".into()),
    }
}
pub fn log_frontend_event(component: String, event: String, context: String, note: String) {
    log_event(&component, &event, Path::new(&context), &note);
}
pub fn clear_debug_log() -> Result<(), String> {
    clear_for_refresh()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn accepts_actual_core_snapshots_without_changing_reviewed_evidence() {
        let cases: serde_json::Value =
            serde_json::from_str(include_str!("../../../tests/fixtures/native-contract.json"))
                .unwrap();
        let directory = super::super::test_directory().unwrap();
        for case in cases.as_array().unwrap() {
            let json = case["json"].as_str().unwrap();
            let accepted = validate_report(json, case["policy"].as_u64().unwrap() as u8).is_ok();
            assert_eq!(
                accepted,
                case["accepted"].as_bool().unwrap(),
                "{}",
                case["label"]
            );
            if accepted {
                let saved = super::super::report_storage::write_report(directory.path(), json);
                assert!(saved.ok);
                assert_eq!(fs::read_to_string(saved.path.unwrap()).unwrap(), json);
            }
        }
    }
    #[test]
    fn panic_path_ignores_the_normal_log_lock_and_reentrant_attempts() {
        let directory = super::super::test_directory().unwrap();
        let path = directory.path().join("panic.jsonl");
        let normal_logging = Mutex::new(());
        let _held = normal_logging.lock().unwrap();
        let entered = AtomicBool::new(false);
        record_panic_at(&path, &entered);
        record_panic_at(&path, &entered);
        assert_eq!(
            fs::read_to_string(path).unwrap(),
            "{\"category\":\"panic\"}\n"
        );
    }
    #[test]
    fn writer_policy_rejects_unminimized_and_unredacted_reports() {
        let mut report = serde_json::json!({"schemaVersion":1,"reportId":"test-report-1","category":"fatal","firstCause":{"category":"fatal"},"logs":[],"telemetry":[],"activeOps":[],"recentCompletedOps":[],"native":null,"comment":""});
        assert!(validate_report(&report.to_string(), 1).is_ok());
        assert!(validate_report(&report.to_string(), 0).is_err());
        report["logs"] = serde_json::json!([{"scope":"app","level":"error"}]);
        assert!(validate_report(&report.to_string(), 1).is_err());
        assert!(validate_report(&report.to_string(), 7).is_ok());
        report["logs"] = serde_json::json!([{"message":"password=private C:\\private\\file"}]);
        assert!(validate_report(&report.to_string(), 7).is_err());
        report["logs"] = serde_json::json!([{"scope":"https://private.example/token"}]);
        assert!(validate_report(&report.to_string(), 7).is_err());
    }
    #[test]
    fn dev_tail_is_raw_but_bounded_and_cause_text_stays_redacted() {
        let mut report = serde_json::json!({
            "schemaVersion":1,"reportId":"test-report-1","category":"fatal",
            "firstCause":{"category":"fatal","name":"TypeError","message":"Cannot read properties of undefined (reading items)","stack":"at loadChildren ([URL]) 118:42"},
            "logs":[],"telemetry":[],"activeOps":[],"recentCompletedOps":[],"native":null,"comment":"",
            "devTail":{"lines":["144|P2T|READDIR_START|D:\\|count=11 total=11","148090|P2T|TRFR|D:\\|TMPD full-refresh"],"truncated":true}
        });
        assert!(validate_report(&report.to_string(), 5).is_ok());
        // firstCause beyond category requires the diagnostics (telemetry) policy bit.
        assert!(validate_report(&report.to_string(), 1).is_err());
        report["firstCause"] = serde_json::json!({"category":"fatal"});
        assert!(validate_report(&report.to_string(), 1).is_ok());
        // Bounds: line count, per-line length and shape are enforced.
        report["devTail"]["lines"] = serde_json::json!(vec!["x"; 101]);
        assert!(validate_report(&report.to_string(), 5).is_err());
        report["devTail"]["lines"] = serde_json::json!(vec!["a".repeat(513)]);
        assert!(validate_report(&report.to_string(), 5).is_err());
        report["devTail"] = serde_json::json!({"lines":[{"not":"a string"}],"truncated":false});
        assert!(validate_report(&report.to_string(), 5).is_err());
        // firstCause redaction rules still apply outside the dev tail.
        report["devTail"] = serde_json::Value::Null;
        report["firstCause"] = serde_json::json!({"category":"fatal","stack":"at fn (http://localhost:1420/src/app.ts:1:2)"});
        assert!(validate_report(&report.to_string(), 5).is_err());
    }
    #[test]
    fn restart_retains_evidence_and_detects_interruption() {
        let dir = super::super::test_directory().unwrap();
        let first = open_session(dir.path()).unwrap();
        assert!(!first.interrupted);
        fs::write(
            dir.path().join("events-current.jsonl"),
            "{\"category\":\"panic\",\"secret\":\"password=secret C:\\\\private\"}\nraw secret\n",
        )
        .unwrap();
        let second = open_session(dir.path()).unwrap();
        assert!(second.interrupted);
        let tail = safe_tail(dir.path(), second.interrupted).unwrap();
        assert!(tail.content.contains("panic"));
        assert!(!tail.content.contains("secret"));
        assert!(!tail.content.contains("private"));
        fs::remove_file(dir.path().join("session-active")).unwrap();
        assert!(!open_session(dir.path()).unwrap().interrupted);
    }
    #[test]
    fn repeated_sessions_bound_native_retention() {
        let dir = super::super::test_directory().unwrap();
        for _ in 0..12 {
            open_session(dir.path()).unwrap();
            fs::write(
                dir.path().join("events-current.jsonl"),
                "{\"category\":\"startup\"}\n",
            )
            .unwrap();
        }
        assert!(
            fs::read_dir(dir.path())
                .unwrap()
                .filter_map(Result::ok)
                .filter(|e| e.file_name().to_string_lossy().starts_with("previous-"))
                .count()
                <= MAX_NATIVE_FILES
        );
    }
}
