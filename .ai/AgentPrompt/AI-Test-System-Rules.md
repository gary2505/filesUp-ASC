# AI Test System Rules

**Machine-readable guide for AI agents testing FilesUp.**

## Workflow

Queue TOML cases with disposable targets and run `pnpm autotest` from the repository root. Each run processes the queue in numeric order until the first failure. Passing cases move to history. Fix a failed case and rerun the same command.

## File Locations

- **Test Queue:** `.ai/test-list/*.toml` (sorted by numeric prefix: 001, 003, 005, 007...)
- **Test History:** `.ai/test-history/*.toml` (passed tests)
- **Event Log:** `.ai/bundles/autotest.md` (pipe-separated format)
- **Rust Runners:** `src-tauri/src/testing/test_cases.rs`
- **Orchestrator:** `src-tauri/src/testing/test_orchestrator.rs`
- **Manual entry point:** `src-tauri/src/testing/mod.rs`

**Test naming convention:**

- Use odd numbers for main test sequence: `001-*.toml`, `003-*.toml`, `005-*.toml`, `007-*.toml`
- Use even numbers for inserted/priority tests: `002-*.toml`, `004-*.toml`, `006-*.toml`
- Tests execute in numeric order: 001 → 002 → 003 → 004 → 005...

## TOML Test Format

```toml
id = "Component.TestName"
name = "Human-readable test description"
runner = "rust_function_name"

[description]
what = "What is being tested"
how = "How the test works"
expected = "Expected outcome"

[target]
path = "W:\\Path\\To\\Test\\Target"
type = "dir"  # or "file"
```

## Log Format

`<t_ms>|<component>|<event>|<path>|<note>`

**Key Events:**

- `AppStartup|INIT_TEST` - Debug bundle initialized
- `AppStartup|READY` - App window ready (~1-2s)
- `TestRunner|START` - Test execution started
- `TestRunner|RESULT` - Test result (OK or FAIL <reason>)

## Creating New Tests

1. **Add Rust function** in `test_cases.rs`:

   ```rust
   pub fn test_name(target_path: &str) -> Result<(), String> {
       debug_bundle::log_event("Component", "EVENT", &PathBuf::from(target_path), "note");
       // Test logic
       Ok(())
   }
   ```

2. **Register runner** in `test_orchestrator.rs`:

   ```rust
   "test_name" => test_cases::test_name(&target_path),
   ```

3. **Create TOML** in `.ai/test-list/NNN-test-name.toml` (use odd numbers: 001, 003, 005...)

4. **Run and verify** - Terminal shows pass/fail, autotest.md shows events

## Reading Results

The terminal prints each pass and reports the first failure.

**autotest.md (detailed):**

```
0|TestRunner|START|Component.TestID|test-file.toml
36729|Component|EVENT_1|path|note
36730|Component|EVENT_2|path|note
7|TestRunner|RESULT|Component.TestID|OK
```
⚠️ Remove the noisy log statements from the code after fixed a bug.

## Error Handling

- **Empty queue:** The terminal reports that no tests are queued.
- **Test failed:** File stays in `.ai/test-list/` for re-run
- **Test passed:** File moves to `.ai/test-history/`
- **Runner not found:** `Unknown test runner: <name>` in terminal

## References

- Full workflow: `AI-test-workflow.md`
- Test checklist: `README/workflow/Test-Deleting.md`
- TOML template: `filesUp-vscode-ai-prompt.md` section 3.4
- Error modal system: `README/Current-changes-0202.md`
- Error path tests (15 total): Tests 067, 069, 070-082
