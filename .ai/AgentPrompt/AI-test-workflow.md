# Manual Rust Autotest

Run `pnpm autotest` from the repository root. The command runs the ignored Rust test `autotest` in the development test profile. Use disposable targets because some cases delete files.

The runner takes a snapshot of `.ai/test-list/*.toml`, sorts it by numeric prefix and moves each passing case to `.ai/test-history/`. It stops at the first failure and leaves that case and the remaining queue in place. Run the same command after correcting the failure. An empty queue prints a message and succeeds.

The Rust cases live in `src-tauri/src/testing/test_cases.rs` and the dispatch table in `test_orchestrator.rs`. Error cases validate the modal payload in Rust. Existing TOML files may include `restart`, which the runner ignores.

## 1. Log Format (autotest.md)

```
<t_ms>|<component>|<event>|<path>|<note>
```

| Field       | Description                                                                                       |
| ----------- | ------------------------------------------------------------------------------------------------- |
| `t_ms`      | Milliseconds since test log initialization                                                                      |
| `component` | Source: `DeleteEngine`, `CopyEngine`, `TestRunner`, `Workflow`                      |
| `event`     | Action: `TRY_BIN`, `BIN_OK`, `BIN_FAIL`, `START`, `RESULT`, `RESTART`, `EXIT_ON_FAIL`, `ALL_DONE` |
| `path`      | File path or logical ID                                                                           |
| `note`      | Extra info (single line)                                                                          |

**Key test events:**

- `AppStartup|INIT_TEST` - Debug bundle initialized (time: 0ms)
- `AppStartup|READY` - App window ready (time: ~1-2s)
- `TestRunner|START|<id>|<filename>` - Test execution begins
- `TestRunner|RESULT|<id>|OK` - Test passed
- `TestRunner|RESULT|<id>|FAIL <reason>` - Test failed with error

**Example output:**

```
0|TestRunner|START|DeleteEngine.Test1|001-delete-engine-test1.toml
1|DeleteEngine|TRY_BIN|W:\Atest\test-trash-1|test harness
1|DeleteEngine|BIN_OK|W:\Atest\test-trash-1|test harness
2|TestRunner|RESULT|DeleteEngine.Test1|OK
```

---

## 2. TOML Test File Samples

### Test 1: Normal Trash Delete

**File:** `.ai/test-list/001-delete-engine-test1.toml`

```toml
id = "DeleteEngine.Test1"
name = "Normal Trash (Local Drive) - P2 panel delete"
runner = "delete_engine_delete_to_bin"

[description]
what = "Create folder at W:\\Atest\\test-trash-1 and delete via Recycle Bin."
how = "Backend calls trash::delete(), logs TRY_BIN and BIN_OK."
expected = "autotest.md contains TRY_BIN and BIN_OK for target path."

[target]
path = "W:\\Atest\\test-trash-1"
type = "dir"
```

### Test 2: Fallback to Permanent Delete

**File:** `.ai/test-list/002-delete-engine-fallback.toml`

```toml
id = "DeleteEngine.Test2"
name = "Fallback to Permanent (Network/USB)"
runner = "delete_engine_fallback_permanent"

[description]
what = "Delete on path where Recycle Bin fails, fallback to permanent."
how = "Backend tries trash::delete(), fails, then fs::remove_dir_all()."
expected = "autotest.md contains TRY_BIN, BIN_FAIL, FALLBACK_PERMANENT, PERMANENT_OK."

[target]
path = "\\\\NetworkShare\\test-folder"
type = "dir"
```

### Test 3: Forced Permanent Delete (Checkbox ON)

**File:** `.ai/test-list/003-delete-flow-permanent.toml`

```toml
id = "DeleteFlow.Test1"
name = "Permanent Delete (Checkbox ON)"
runner = "delete_flow_permanent_checkbox"

[description]
what = "Delete with 'permanent' checkbox enabled, skips Recycle Bin."
how = "DeleteFlow receives mode=PermanentForced, calls delete_permanent()."
expected = "autotest.md contains CHOICE|mode=permanent_forced and PERMANENT_OK."

[target]
path = "W:\\Atest\\test-permanent-1"
type = "dir"
```

### Test 4: Big Folder Delete (Staging)

**File:** `.ai/test-list/007-delete-big-folder-staging.toml`

```toml
id = "DeleteFlow.Test2"
name = "Big Folder Delete with Staging"
runner = "delete_big_folder_staging"

[description]
what = "Delete large folder, uses staging folder .filesUp/tmp/del/."
how = "DeleteFlow detects size > threshold, moves to staging, workers delete."
expected = "autotest.md contains STAGING_MOVE, WORKER_START, WORKER_DONE events."

[target]
path = "W:\\Atest\\test-big-folder"
type = "dir"
```

**Note:** Use odd numbers (001, 003, 005, 007...) for main test sequence. Use even numbers (002, 004, 006...) for urgent inserts between tests.

---

## 3. Rust Test Function Template

**Location:** `src-tauri/src/testing/test_cases.rs`

```rust
/// Test: <description>
/// Expected logs: <events>
pub fn runner_name_here(target_path: &str) -> Result<(), String> {
    let path = PathBuf::from(target_path);

    // 1. CLEANUP: Remove leftover from previous runs
    if path.exists() {
        fs::remove_dir_all(&path)
            .map_err(|e| format!("cleanup failed: {e}"))?;
    }

    // 2. SETUP: Create test files/folders
    fs::create_dir_all(&path)
        .map_err(|e| format!("create failed: {e}"))?;

    // 3. ACTION: Call backend engine (same as UI would)
    // delete_engine::delete(&path)?;

    // 4. VERIFY: Check autotest.md for expected events
    let log = debug_bundle::read_all()
        .ok_or_else(|| "Failed to read log".to_string())?;

    let need_event = format!("|Component|EVENT|{}|", target_path);
    if !log.contains(&need_event) {
        return Err(format!("Missing expected event: {}", need_event));
    }

    Ok(())
}
```

---

## 4. Event Reference Table

| Component      | Event                | Meaning                                 |
| -------------- | -------------------- | --------------------------------------- |
| `AppStartup`   | `INIT_TEST`          | Debug bundle initialized (time: 0ms)    |
| `TestRunner`   | `START`              | Test execution starting |
| `TestRunner`   | `RESULT`             | Test completed (OK or FAIL <reason>)    |
| `DeleteEngine` | `TRY_BIN`            | Attempting Recycle Bin delete           |
| `DeleteEngine` | `BIN_OK`             | Recycle Bin delete succeeded            |
| `DeleteEngine` | `BIN_FAIL`           | Recycle Bin delete failed               |
| `DeleteEngine` | `FALLBACK_PERMANENT` | Falling back to permanent delete        |
| `DeleteEngine` | `PERMANENT_OK`       | Permanent delete succeeded              |
| `DeleteEngine` | `PERMANENT_FAIL`     | Permanent delete failed                 |
| `DeleteFlow`   | `CHOICE`             | Mode selected (normal/permanent_forced) |
| `DeleteFlow`   | `RESULT`             | Delete operation completed              |
| `DeleteFlow`   | `ERROR`              | Delete operation error                  |
| `WorkerPool`   | `WORKER_START`       | Worker thread started                   |
| `WorkerPool`   | `WORKER_DONE`        | Worker thread completed                 |
| `Staging`      | `STAGING_MOVE`       | File moved to staging folder            |
| `Staging`      | `STAGING_CLEAN`      | Staging folder cleaned up               |

---

## 5. Universal Error Modal System (Feb 2, 2026)

### Rust Frontend Error Display

Any Rust backend operation can show error modal to user:

```rust
use tauri::Emitter;
app.emit("fu:show-error-modal", serde_json::json!({
    "title": "Operation Failed",
    "message": "What happened to the user",
    "details": "Technical details (optional)"
}));
```

**ErrorModal.svelte** listens for u:show-error-modal event and displays consistent UI.

### Error Path Test Suite (15 tests)

| Test | Error Type           | Source         |
| ---- | -------------------- | -------------- |
| 067  | Permission Denied    | Rust simulated |
| 069  | File Locked          | Rust simulated |
| 070  | Clipboard Empty      | Rust simulated |
| 071  | Disk Full            | Rust simulated |
| 072  | Operation Cancelled  | Rust simulated |
| 073  | File Not Found       | Rust simulated |
| 074  | Invalid Path         | Rust simulated |
| 075  | Network Disconnected | Rust simulated |
| 076  | JS Disk Space        | JS catch block |
| 077  | JS Corrupted Folder  | JS catch block |
| 078  | JS Paste Timeout     | JS catch block |
| 079  | JS Paste Failed      | JS catch block |
| 080  | Job Cancelled        | worker_pool.rs |
| 081  | Unknown Job          | state.rs       |
| 082  | Read-Only File       | fs_ops.rs      |

These cases check the title, message and optional details in each error payload. Visual checks require a separate UI test.

### OpsToasts.svelte Fixes

- Errors no longer deleted instantly on display
- Multi-line error messages show properly (not truncated)
- Toasts remain visible until user dismisses
