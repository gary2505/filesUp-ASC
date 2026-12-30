use std::{
    fs,
    path::{Path, PathBuf},
};

use serde::Deserialize;

use crate::debug_bundle;
use super::{ai_root, test_cases};

#[allow(dead_code)] // Fields used for TOML parsing, may be used for enhanced logging later
#[derive(Debug, Deserialize)]
struct TestDescription {
    what: Option<String>,
    how: Option<String>,
    expected: Option<String>,
}

#[allow(dead_code)] // Fields used for TOML parsing
#[derive(Debug, Deserialize)]
struct TestTarget {
    path: String,
    #[serde(default = "default_target_type")]
    r#type: String,
}

fn default_target_type() -> String {
    "dir".to_string()
}

#[allow(dead_code)] // Fields used for TOML parsing, name/description for future logging
#[derive(Debug, Deserialize)]
struct TestFile {
    id: String,
    name: String,
    runner: String,
    #[serde(default)]
    description: Option<TestDescription>,
    #[serde(default)]
    target: Option<TestTarget>,
}

fn test_list_dir() -> PathBuf {
    ai_root().join("test-list")
}

fn test_history_dir() -> PathBuf {
    ai_root().join("test-history")
}

fn ensure_dirs() -> std::io::Result<()> {
    let test_list = test_list_dir();
    let test_history = test_history_dir();
    
    fs::create_dir_all(&test_list)?;
    fs::create_dir_all(&test_history)?;
    
    Ok(())
}

fn list_files_sorted(dir: &Path) -> std::io::Result<Vec<PathBuf>> {
    if !dir.exists() {
        let err_msg = format!("Directory does not exist: {}", dir.display());
        return Err(std::io::Error::new(std::io::ErrorKind::NotFound, err_msg));
    }
    
    let mut entries: Vec<_> = fs::read_dir(dir)?
        .filter_map(|entry| entry.ok())
        .map(|e| e.path())
        .filter(|p| p.is_file() && p.extension().map_or(false, |ext| ext == "toml"))
        .collect();

    // Sort by numeric prefix (001-, 003-, 005-...) extracted from filename
    entries.sort_by_key(|path| {
        let prefix = path.file_name()
            .and_then(|name| name.to_str())
            .and_then(|name| name.split('-').next())
            .and_then(|prefix| prefix.parse::<u32>().ok())
            .unwrap_or(u32::MAX);
        (prefix, path.clone())
    });
    
    Ok(entries)
}

fn parse_test_file(path: &Path) -> Result<TestFile, String> {
    let content = fs::read_to_string(path)
        .map_err(|e| format!("Failed to read test file {}: {e}", path.display()))?;
    toml::from_str(&content)
        .map_err(|e| format!("Failed to parse TOML in {}: {e}", path.display()))
}

fn execute_test(test: &TestFile) -> Result<(), String> {
    match test.runner.as_str() {
        "delete_engine_delete_to_bin" => {
            let target_path = test
                .target
                .as_ref()
                .map(|t| t.path.clone())
                .ok_or_else(|| "Test file missing [target].path".to_string())?;

            test_cases::delete_engine_delete_to_bin(&target_path)
        }

        "delete_engine_fallback_permanent" => {
            let target_path = test
                .target
                .as_ref()
                .map(|t| t.path.clone())
                .ok_or_else(|| "Test file missing [target].path".to_string())?;

            test_cases::delete_engine_fallback_permanent(&target_path)
        }

        "delete_to_trash_single_file" => {
            let target_path = test
                .target
                .as_ref()
                .map(|t| t.path.clone())
                .ok_or_else(|| "Test file missing [target].path".to_string())?;

            test_cases::delete_to_trash_single_file(&target_path)
        }

        "delete_to_trash_folder" => {
            let target_path = test
                .target
                .as_ref()
                .map(|t| t.path.clone())
                .ok_or_else(|| "Test file missing [target].path".to_string())?;

            test_cases::delete_to_trash_folder(&target_path)
        }

        "delete_fallback_network_path" => {
            let target_path = test
                .target
                .as_ref()
                .map(|t| t.path.clone())
                .ok_or_else(|| "Test file missing [target].path".to_string())?;

            test_cases::delete_fallback_network_path(&target_path)
        }

        "delete_permanent_direct" => {
            let target_path = test
                .target
                .as_ref()
                .map(|t| t.path.clone())
                .ok_or_else(|| "Test file missing [target].path".to_string())?;

            test_cases::delete_permanent_direct(&target_path)
        }

        "verify_metadata_json" => {
            let target_path = test
                .target
                .as_ref()
                .map(|t| t.path.clone())
                .ok_or_else(|| "Test file missing [target].path".to_string())?;

            test_cases::verify_metadata_json(&target_path)
        }

        "verify_staging_cleanup" => {
            let target_path = test
                .target
                .as_ref()
                .map(|t| t.path.clone())
                .ok_or_else(|| "Test file missing [target].path".to_string())?;

            test_cases::verify_staging_cleanup(&target_path)
        }

        "test_worker_pool_permits" => {
            let target_path = test
                .target
                .as_ref()
                .map(|t| t.path.clone())
                .ok_or_else(|| "Test file missing [target].path".to_string())?;

            test_cases::test_worker_pool_permits(&target_path)
        }

        "test_cancel_token_delete" => {
            let target_path = test
                .target
                .as_ref()
                .map(|t| t.path.clone())
                .ok_or_else(|| "Test file missing [target].path".to_string())?;

            test_cases::test_cancel_token_delete(&target_path)
        }

        "test_batch_cancel_check" => {
            let target_path = test
                .target
                .as_ref()
                .map(|t| t.path.clone())
                .ok_or_else(|| "Test file missing [target].path".to_string())?;

            test_cases::test_batch_cancel_check(&target_path)
        }

        "test_drive_detect_ssd" => {
            let target_path = test
                .target
                .as_ref()
                .map(|t| t.path.clone())
                .ok_or_else(|| "Test file missing [target].path".to_string())?;

            test_cases::test_drive_detect_ssd(&target_path)
        }

        "test_adaptive_cpu_high" => {
            let target_path = test
                .target
                .as_ref()
                .map(|t| t.path.clone())
                .ok_or_else(|| "Test file missing [target].path".to_string())?;

            test_cases::test_adaptive_cpu_high(&target_path)
        }

        "test_adaptive_ram_monitor" => {
            let target_path = test
                .target
                .as_ref()
                .map(|t| t.path.clone())
                .ok_or_else(|| "Test file missing [target].path".to_string())?;

            test_cases::test_adaptive_ram_monitor(&target_path)
        }

        "test_progress_events" => {
            let target_path = test
                .target
                .as_ref()
                .map(|t| t.path.clone())
                .ok_or_else(|| "Test file missing [target].path".to_string())?;

            test_cases::test_progress_events(&target_path)
        }

        "test_progress_bytes" => {
            let target_path = test
                .target
                .as_ref()
                .map(|t| t.path.clone())
                .ok_or_else(|| "Test file missing [target].path".to_string())?;

            test_cases::test_progress_bytes(&target_path)
        }

        "test_permission_denied" => {
            let target_path = test
                .target
                .as_ref()
                .map(|t| t.path.clone())
                .ok_or_else(|| "Test file missing [target].path".to_string())?;

            test_cases::test_permission_denied(&target_path)
        }

        "test_file_in_use" => {
            let target_path = test
                .target
                .as_ref()
                .map(|t| t.path.clone())
                .ok_or_else(|| "Test file missing [target].path".to_string())?;

            test_cases::test_file_in_use(&target_path)
        }

        "test_long_path" => {
            let target_path = test
                .target
                .as_ref()
                .map(|t| t.path.clone())
                .ok_or_else(|| "Test file missing [target].path".to_string())?;

            test_cases::test_long_path(&target_path)
        }

        "test_stress_10k_files" => {
            let target_path = test
                .target
                .as_ref()
                .map(|t| t.path.clone())
                .ok_or_else(|| "Test file missing [target].path".to_string())?;

            test_cases::test_stress_10k_files(&target_path)
        }

        "test_stress_nested_folders" => {
            let target_path = test
                .target
                .as_ref()
                .map(|t| t.path.clone())
                .ok_or_else(|| "Test file missing [target].path".to_string())?;

            test_cases::test_stress_nested_folders(&target_path)
        }

        "test_stress_large_file" => {
            let target_path = test
                .target
                .as_ref()
                .map(|t| t.path.clone())
                .ok_or_else(|| "Test file missing [target].path".to_string())?;

            test_cases::test_stress_large_file(&target_path)
        }

        "test_perf_5k_timing" => {
            let target_path = test
                .target
                .as_ref()
                .map(|t| t.path.clone())
                .ok_or_else(|| "Test file missing [target].path".to_string())?;

            test_cases::test_perf_5k_timing(&target_path)
        }

        "test_limits_concurrent" => {
            let target_path = test
                .target
                .as_ref()
                .map(|t| t.path.clone())
                .ok_or_else(|| "Test file missing [target].path".to_string())?;

            test_cases::test_limits_concurrent(&target_path)
        }

        "test_recovery_cancel" => {
            let target_path = test
                .target
                .as_ref()
                .map(|t| t.path.clone())
                .ok_or_else(|| "Test file missing [target].path".to_string())?;

            test_cases::test_recovery_cancel(&target_path)
        }

        "test_staging_growth" => {
            let target_path = test
                .target
                .as_ref()
                .map(|t| t.path.clone())
                .ok_or_else(|| "Test file missing [target].path".to_string())?;

            test_cases::test_staging_growth(&target_path)
        }

        "test_staging_threshold" => {
            let target_path = test
                .target
                .as_ref()
                .map(|t| t.path.clone())
                .ok_or_else(|| "Test file missing [target].path".to_string())?;

            test_cases::test_staging_threshold(&target_path)
        }

        "test_staging_metadata" => {
            let target_path = test
                .target
                .as_ref()
                .map(|t| t.path.clone())
                .ok_or_else(|| "Test file missing [target].path".to_string())?;

            test_cases::test_staging_metadata(&target_path)
        }

        "test_janitor_old_entries" => {
            let target_path = test
                .target
                .as_ref()
                .map(|t| t.path.clone())
                .ok_or_else(|| "Test file missing [target].path".to_string())?;

            test_cases::test_janitor_old_entries(&target_path)
        }

        "test_janitor_threshold" => {
            let target_path = test
                .target
                .as_ref()
                .map(|t| t.path.clone())
                .ok_or_else(|| "Test file missing [target].path".to_string())?;

            test_cases::test_janitor_threshold(&target_path)
        }

        "test_janitor_performance" => {
            let target_path = test
                .target
                .as_ref()
                .map(|t| t.path.clone())
                .ok_or_else(|| "Test file missing [target].path".to_string())?;

            test_cases::test_janitor_performance(&target_path)
        }

        "test_integration_single_file" => {
            let target_path = test
                .target
                .as_ref()
                .map(|t| t.path.clone())
                .ok_or_else(|| "Test file missing [target].path".to_string())?;

            test_cases::test_integration_single_file(&target_path)
        }

        "test_integration_folder_tree" => {
            let target_path = test
                .target
                .as_ref()
                .map(|t| t.path.clone())
                .ok_or_else(|| "Test file missing [target].path".to_string())?;

            test_cases::test_integration_folder_tree(&target_path)
        }

        "test_integration_cancel" => {
            let target_path = test
                .target
                .as_ref()
                .map(|t| t.path.clone())
                .ok_or_else(|| "Test file missing [target].path".to_string())?;

            test_cases::test_integration_cancel(&target_path)
        }

        "test_integration_metadata" => {
            let target_path = test
                .target
                .as_ref()
                .map(|t| t.path.clone())
                .ok_or_else(|| "Test file missing [target].path".to_string())?;

            test_cases::test_integration_metadata(&target_path)
        }

        "test_error_permission_denied" => {
            let target_path = test
                .target
                .as_ref()
                .map(|t| t.path.clone())
                .ok_or_else(|| "Test file missing [target].path".to_string())?;

            test_cases::test_error_permission_denied(&target_path)
        }

        "test_error_file_locked" => {
            let target_path = test
                .target
                .as_ref()
                .map(|t| t.path.clone())
                .ok_or_else(|| "Test file missing [target].path".to_string())?;

            test_cases::test_error_file_locked(&target_path)
        }

        "test_error_clipboard_empty" => {
            let target_path = test
                .target
                .as_ref()
                .map(|t| t.path.clone())
                .unwrap_or_else(|| ".".to_string());

            test_cases::test_error_clipboard_empty(&target_path)
        }

        "test_error_disk_full" => {
            let target_path = test
                .target
                .as_ref()
                .map(|t| t.path.clone())
                .ok_or_else(|| "Test file missing [target].path".to_string())?;

            test_cases::test_error_disk_full(&target_path)
        }

        "test_error_operation_cancelled" => {
            let target_path = test
                .target
                .as_ref()
                .map(|t| t.path.clone())
                .ok_or_else(|| "Test file missing [target].path".to_string())?;

            test_cases::test_error_operation_cancelled(&target_path)
        }

        "test_error_file_not_found" => {
            let target_path = test
                .target
                .as_ref()
                .map(|t| t.path.clone())
                .ok_or_else(|| "Test file missing [target].path".to_string())?;

            test_cases::test_error_file_not_found(&target_path)
        }

        "test_error_invalid_path" => {
            let target_path = test
                .target
                .as_ref()
                .map(|t| t.path.clone())
                .unwrap_or_else(|| ".".to_string());

            test_cases::test_error_invalid_path(&target_path)
        }

        "test_error_network_disconnected" => {
            let target_path = test
                .target
                .as_ref()
                .map(|t| t.path.clone())
                .unwrap_or_else(|| ".".to_string());

            test_cases::test_error_network_disconnected(&target_path)
        }

        "test_js_error_disk_space" => {
            let target_path = test
                .target
                .as_ref()
                .map(|t| t.path.clone())
                .unwrap_or_else(|| ".".to_string());

            test_cases::test_js_error_disk_space(&target_path)
        }

        "test_js_error_corrupted_folder" => {
            let target_path = test
                .target
                .as_ref()
                .map(|t| t.path.clone())
                .unwrap_or_else(|| ".".to_string());

            test_cases::test_js_error_corrupted_folder(&target_path)
        }

        "test_js_error_paste_timeout" => {
            let target_path = test
                .target
                .as_ref()
                .map(|t| t.path.clone())
                .unwrap_or_else(|| ".".to_string());

            test_cases::test_js_error_paste_timeout(&target_path)
        }

        "test_js_error_paste_failed" => {
            let target_path = test
                .target
                .as_ref()
                .map(|t| t.path.clone())
                .unwrap_or_else(|| ".".to_string());

            test_cases::test_js_error_paste_failed(&target_path)
        }

        "test_error_job_cancelled" => {
            let target_path = test
                .target
                .as_ref()
                .map(|t| t.path.clone())
                .unwrap_or_else(|| ".".to_string());

            test_cases::test_error_job_cancelled(&target_path)
        }

        "test_error_unknown_job" => {
            let target_path = test
                .target
                .as_ref()
                .map(|t| t.path.clone())
                .unwrap_or_else(|| ".".to_string());

            test_cases::test_error_unknown_job(&target_path)
        }

        "test_error_read_only" => {
            let target_path = test
                .target
                .as_ref()
                .map(|t| t.path.clone())
                .unwrap_or_else(|| ".".to_string());

            test_cases::test_error_read_only(&target_path)
        }

        "delete_flow_normal_bin" => {
            let target_path = test
                .target
                .as_ref()
                .map(|t| t.path.clone())
                .ok_or_else(|| "Test file missing [target].path".to_string())?;

            test_cases::delete_flow_normal_bin(&target_path)
        }

        "delete_flow_permanent_checkbox" => {
            let target_path = test
                .target
                .as_ref()
                .map(|t| t.path.clone())
                .ok_or_else(|| "Test file missing [target].path".to_string())?;

            test_cases::delete_flow_permanent_checkbox(&target_path)
        }

        "test_direct_permanent_delete" => {
            let target_path = test
                .target
                .as_ref()
                .map(|t| t.path.clone())
                .ok_or_else(|| "Test file missing [target].path".to_string())?;

            test_cases::test_direct_permanent_delete(&target_path)
        }

        "test_staging_delete" => {
            let target_path = test
                .target
                .as_ref()
                .map(|t| t.path.clone())
                .ok_or_else(|| "Test file missing [target].path".to_string())?;

            test_cases::test_staging_delete(&target_path)
        }

        "test_undo_staging_delete" => {
            let target_path = test
                .target
                .as_ref()
                .map(|t| t.path.clone())
                .ok_or_else(|| "Test file missing [target].path".to_string())?;

            test_cases::test_undo_staging_delete(&target_path)
        }

        "test_disk_space_logging" => {
            let target_path = test
                .target
                .as_ref()
                .map(|t| t.path.clone())
                .ok_or_else(|| "Test file missing [target].path".to_string())?;

            test_cases::test_disk_space_logging(&target_path)
        }

        "test_win32_idempotent_delete" => {
            let target_path = test
                .target
                .as_ref()
                .map(|t| t.path.clone())
                .ok_or_else(|| "Test file missing [target].path".to_string())?;

            test_cases::test_win32_idempotent_delete(&target_path)
        }

        "test_cross_platform_delete" => {
            let target_path = test
                .target
                .as_ref()
                .map(|t| t.path.clone())
                .ok_or_else(|| "Test file missing [target].path".to_string())?;

            test_cases::test_cross_platform_delete(&target_path)
        }

        "test_staging_cleanup" => {
            let target_path = test
                .target
                .as_ref()
                .map(|t| t.path.clone())
                .ok_or_else(|| "Test file missing [target].path".to_string())?;

            test_cases::test_staging_cleanup(&target_path)
        }

        "test_folder_size_logging" => {
            let target_path = test
                .target
                .as_ref()
                .map(|t| t.path.clone())
                .ok_or_else(|| "Test file missing [target].path".to_string())?;

            test_cases::test_folder_size_logging(&target_path)
        }

        other => Err(format!("Unknown test runner: {other}")),
    }
}

/// Run a snapshot of the queue once, stopping at the first failure.
pub(super) fn run_queue() -> Result<(), String> {
    ensure_dirs().map_err(|e| format!("Failed to create test directories: {e}"))?;
    debug_bundle::init_autotest(ai_root().join("bundles/autotest.md"));
    let tests = list_files_sorted(&test_list_dir()).map_err(|e| e.to_string())?;
    if tests.is_empty() {
        println!("No queued tests in .ai/test-list/");
        return Ok(());
    }

    for path in tests {
        let name = path.file_name().ok_or("Missing test filename")?;
        let test = parse_test_file(&path).map_err(|error| {
            debug_bundle::log_event("TestRunner", "PARSE_FAIL", &path, &error);
            error
        })?;
        let id = Path::new(&test.id);
        debug_bundle::log_event("TestRunner", "START", id, &name.to_string_lossy());
        if let Err(error) = execute_test(&test) {
            debug_bundle::log_event("TestRunner", "RESULT", id, &format!("FAIL {error}"));
            return Err(format!("{} ({}): {error}", test.name, test.id));
        }
        debug_bundle::log_event("TestRunner", "RESULT", id, "OK");
        fs::rename(&path, test_history_dir().join(name)).map_err(|error| {
            let note = format!("Failed to archive {}: {error}", path.display());
            debug_bundle::log_event("TestRunner", "HISTORY_FAIL", id, &note);
            note
        })?;
        println!("PASS: {} ({})", test.name, test.id);
    }
    Ok(())
}
