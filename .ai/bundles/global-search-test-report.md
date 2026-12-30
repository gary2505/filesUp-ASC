# Global Search v1 — full UI test report (2026-12-09)

## Scope & method
- Target: `src/lib/global-search-v1` (popup UI + CoreBridge args), root `D:\filesUp\src\lib`, file cap <0.01–1MB as noted.
- Method: ZCode in-app browser on dev server :1430 with the Tauri bridge mocked (`static/gs-stub.js` VER 10) faithfully mirroring `search.rs` semantics. Expected values computed by an independent oracle (`.ai/gs-oracle.mjs`) reading the real tree with Rust-identical rules.
- **Rust backend NOT tested** (browser cannot reach it). Counts below are real-tree ground truth the real Rust code must reproduce.

## Results — all compared to oracle, counts matched EXACTLY
| Test | Result |
|---|---|
| T1 Text baseline `search`, sub on | PASS: 1057 read / 191 files / 2000 matches (cap) / trunc flag |
| T1b subfolders off | PASS: 0 files (src/lib has no direct files), scanned=27 |
| T2 Match case `search` | PASS: 92 files / 986 |
| T2 Whole word | PASS: 225 files / 2000; mode button disabled + forced Contains; Off restores previous mode |
| T2 Starts `se` / Ends `mode` | PASS: `\bse\w*` 82 files / `\w*mode\b` 176 files, useRegex:true |
| T2 Regex `s(earch|tored)` | PASS: 188 files / 2000 |
| T2 Invalid regex `se(` | PASS: bridge error, UI "Search error: Invalid search pattern…" |
| T3 Size cap custom 0.01MB | PASS: 797 read / 226 files / skipSize=260 |
| T4 Time range 24h (+0.01MB) | PASS: 7 read / 6 files / 150 / skipSize=9 (combined filters) |
| T5 Include `*.json` | PASS: 17 read / 7 files / 164 |
| T5 Exclude `*.json` + `P3/` | PASS: dir-scope prune exact (804 read / skip 6) |
| T5d Preset menus | PASS: 3 exclusion groups + file-type presets write globs into inputs |
| T6 File-only `store` | PASS: matchKind=file, 88 entries |
| T6 Folder-only `panel` | **BUG FOUND+FIXED**: matchKind was `both` (69 files leaked in); now folder, 3 entries |
| T7 Quick Largest/Recent | PASS w/ note: Largest minBytes=100MB default → empty in code trees |
| T8 Ignore rules panel | PASS: opens, 2 tabs, ignore_read ×2 + explain fired, Esc closes |
| T9 1–2 char gate / debounce / history / reset-on-close | PASS |
| T10 Result click → preview | PASS: get_file_info + read_text_file fired, content loaded |
| Fullscreen, "Results capped" chip, grouped rows, status line | PASS (visual) |

## Bug fixed (frontend)
- `global-search.svelte:185` — `folderOnly` tested `!modes.folder` instead of `!modes.file` → Folder-only mode always sent `matchKind:"both"` and never showed the Advanced section. Fixed + retested (3 folder entries exact; Advanced visible only in File-only/Folder-only).

## Environment notes (not app bugs)
- Vite error overlay `ENOENT …src\lib\.ignore`: my mock fetched missing files via `/@fs/...?raw`. Never do that; missing-file reads must be stubbed in JS.
- `static/` writes and svelte edits trigger reloads — reinstall stub (`window.__GS_VER__` guard) after any reload; the app's failed boot raises an alertdialog → Dismiss.

## TODO for next agent
1. Run `cargo check` in src-tauri (2026-12-08/09 Rust changes still uncompiled/untested); fix compile errors first.
2. `tauri dev` spot-check with real backend — reproduce 3 oracle runs and compare UI numbers: `node .ai/gs-oracle.mjs --q search --maxMb 1 --limit 2000` (expect 1057/191/2000 trunc), `--q store --names --kind file` (88), `--q panel --names --kind folder` (3).
3. Not covered by browser mock: cooperative cancel mid-search, `fu://ops/progress` scanning heartbeat, OS-hidden attribute filter, binary skip (src/lib has none). Test in tauri dev.
4. UX decision: unchecking the last remaining mode re-enables Text (guard at setMode) — checking File first then unchecking Text reaches File-only; confirm this order-dependence is intended.
5. Quick "Largest" preset defaults to minBytes=100MB → always empty for code trees; consider smaller default or reuse the size filter.
6. Preview error shows raw JS text ("Cannot read properties of null (reading 'size')") when the backend returns null — add a friendly message guard (low priority; real backend returns an object).
7. Cleanup when done: delete `static/gs-stub.js`, `static/gs-manifest.json`, `static/gs-content.json` (10.7 MB bundle of src/lib contents), `.ai/gs-oracle.mjs`.

## Test fixtures (kept for retest)
- `static/gs-stub.js` — mock bridge, VER-guarded, records `__GS_CALLS`/`__GS_LAST`/`__GS_ERRS`; reinstall with `window.eval(await (await fetch('/gs-stub.js?v=N')).text())`.
- `static/gs-manifest.json` — src/lib listing (rel/name/dir/size/mtime); `static/gs-content.json` — all file contents ≤1MB.
- `.ai/gs-oracle.mjs` — ground-truth generator (see header for flags).
