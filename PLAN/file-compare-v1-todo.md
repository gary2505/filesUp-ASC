# File compare v1 — to-do list

Date: 2026-12-14 · Status: plan only, no code written. Based on the audit in `README/Current/folder-comparation.md` (static read, nothing was run).

## A. Decisions to confirm before coding

| # | Decision | Recommendation | Reason |
|---|---|---|---|
| D1 | Root folder: `src/lib/file-compare/compare-v1/` + `src-tauri/src/file-compare/compare-v1/` (empty folders already on disk, created today) **or** `src/lib/compare-v1/` + `src-tauri/src/compare_v1/` (your later naming rule) | The first one | Your message names both. The first keeps file compare visibly separate from the three existing folder-compare homes (`P3/compare`, `features/compare`, `src-tauri/src/compare`); the second repeats the word "compare" less but reads like a third folder-compare module |
| D2 | Name of the state file | `store.svelte.ts`, not `store.ts` | Svelte 5 compiles runes only in `.svelte.ts` files; the codebase already uses this (`compare-store.svelte.ts`) |
| D3 | Where the workspace lives | Its own `fileDiff` tab, one root `main.svelte` | Half-built already: `AppLayout.svelte:84,130-131` maps `fileDiff` → `Tab3Layout`, unreachable only because the tab list has no entry. P2/P3 state stays untouched, and a single root fits your file list. Alternative — left file in P2, right file in P3 (as in `PLAN/file-comparation-v1.txt`) — needs a new `P2Mode` + `P3Mode` value through ~10 files, its own save/restore of view modes (folder compare already fails to restore them), and no single root |
| D4 | Diff engine location | Rust crate, called through CoreBridge | One source of truth, filters applied where the diff runs, off the UI thread, cancellable, matches "Rust does heavy work". `@codemirror/merge` (not installed) would give a side-by-side view out of the box but computes diffs itself in JS and has no option for a precomputed diff or ignore-whitespace/case |
| D5 | v1 scope | Text files only, side-by-side, read-only | Matches the research doc's advice to make two-file text comparison good first. Merge, unified view, other formats go to V2 |
| D6 | i18n key prefix | `diff.*` | No locale defines it yet; the dead `diff-nav-bar.svelte` already expects it |
| D7 | UI font size of the workspace | Ask | Your rule: one size on the feature root, never assumed |

D4 crate choice (not verified on real files): `similar` as the starting point — line/word/char diffs with a simple API, which the inline word highlighting needs. `imara-diff` is the alternative (histogram/Myers, lower level, strong worst-case speed). Benchmark both on large real files before committing.

Reference checkout for behaviour only (Python, not code to port): `E:\meld` — `meld/matchers` for how Meld aligns chunks, `meld/filediff.py` for inline highlighting and the changes-only view.

## B. Target files (each ≤ 700 lines; names relative to the D1 root)

```
src/lib/…/compare-v1/
├── main.svelte          root layout: toolbar / left pane | navigation | right pane / minimap   (~250)
├── toolbar.svelte       file headers, swap, recompare, view + changes-only toggles, filters trigger (~300)
├── actions.svelte       per-file actions: select or replace file, drop hint, clear                 (~200)
├── placeholder.svelte   empty state: "Select a file", drop target, validation message            (~150)
├── panel.svelte         one read-only CodeMirror 6 pane with diff decorations + sync scroll       (~600)
├── filters.svelte       comparison filters popup                                                  (~200)
├── navigation.svelte    previous / next / first / last, "n of N"                                 (~120)
├── minimap.svelte       vertical strip of hunks, click to jump                                   (~180)
├── service.ts           every Rust call, through invokeOp + policies                              (~130)
├── store.svelte.ts      runes state + actions (D2)                                                (~300)
├── types.ts             mirrors of the Rust types + UI types                                      (~130)
└── utils.ts             pure helpers: decorations, alignment table, scroll mapping               (~450)

src-tauri/src/…/compare-v1/
├── mod.rs               module list
├── commands.rs          compare_text (cancellable), pick_compare_file_path
├── diff.rs              line diff + word-level inner diff + stats
├── types.rs             request, options, hunk, result (serde camelCase)
└── utils.rs             read + decode + binary check + line normalizers
```

If `panel.svelte` passes 700 lines, move more of the decoration logic into `utils.ts` first; do not add files before that.

## C. Phases

### Phase 0 — scaffolding
- [ ] Confirm D1–D7; delete the root pair that was not chosen (both are empty and untracked).
- [ ] Rust: `mod` declaration and command registration in `src-tauri/src/lib.rs` (next to `mod compare;` at `:121` and the handler list at `:457`).

### Phase 1 — Rust engine
- [ ] Add the diff crate to `src-tauri/Cargo.toml` (next to the `🔍 Compare` deps `blake3`/`globset`).
- [ ] `types.rs`: `DiffRequest { leftPath, rightPath, options }`, `DiffOptions { ignoreWhitespace: none|trim|all, ignoreEmptyLines, ignoreCase, ignoreLineEndings, maxFileBytes, maxLines }`, `DiffHunk { leftStart, leftEnd, rightStart, rightEnd, kind: insert|delete|change, changes: [{ leftFrom, leftTo, rightFrom, rightTo }] }` with line numbers + UTF-16 columns, `DiffResult { left, right, hunks, stats, identical, equalUnderOptions, truncated }`.
- [ ] `utils.rs`: size cap; binary check (NUL in the first 8 KB); decode UTF-8 (BOM stripped) and UTF-16 LE/BE by BOM, report anything else as unsupported; split into lines so line numbers map 1:1 to the text the UI shows. Ignore options apply to a comparison copy, never to the displayed text.
- [ ] `diff.rs`: line diff on normalized lines, word-level inner diff inside `change` hunks, index map back to original lines, stats. Check the cancel flag between hunks.
- [ ] `commands.rs`: `compare_text(request, op_id)` runs in `spawn_blocking`, registers with `crate::cancel::register_op` / `cleanup_op` (pattern: `commands/search.rs:584-589`). One round trip returns both texts and the hunks, so the UI can never show text that differs from what was diffed.
- [ ] `commands.rs`: `pick_compare_file_path(window, suggestedPath, extension)` — native picker, copy the pattern of `pick_open_pdf_path` (`commands/basic.rs:460-474`); make `seed_file_dialog_from_suggested_path` `pub(crate)` instead of duplicating it.
- [ ] Unit tests for `diff.rs` in `#[cfg(test)]`: identical, CRLF vs LF, whitespace only, insert/delete/change, ignore case, non-ASCII, caps hit.

### Phase 2 — bridge and state
- [ ] `types.ts`: mirror the Rust types (camelCase).
- [ ] `service.ts`: all calls through `invokeOp` (`src/lib/tauri/invoke-op.ts`). Do not copy `compare-client.ts`, which uses raw `invoke`.
- [ ] Add policies to `src/lib/system/async/policies.ts`: `compare.text` (long timeout, 0 retries) and `compare.pickFile` (no practical timeout, 0 retries — the native dialog blocks until closed, and the default policy would kill it after 4 s).
- [ ] `store.svelte.ts`: files (path, name, text, encoding, truncated) per side, result, phase, error, options, view mode, active hunk, changes-only; actions `setFile`, `run`, `cancel`, `swap`, `clear`, `setOptions`, `next`, `prev`, `goTo`, `reset`. Any new run cancels the previous op first.
- [ ] Remember options and view mode in localStorage (`filesup.fileCompare.prefs`), same shape as `global-search-v1/search-prefs.ts`.

### Phase 3 — host and shell
- [ ] Add `fileDiff` to `tabTypes` in `features/tabs/tab-bar.svelte:93-98` as the **last** entry (id 5) with `visible: false`, plus its flat label key next to `file_explorer` in all 7 locales.
- [ ] Extend the tab-id allow-lists from 1–4 to 1–5: `tab-bar.svelte:504` and `src-tauri/src/settings.rs:354`.
- [ ] Point the `fileDiff` mapping at `main.svelte` (`layout/AppLayout.svelte:84,130-131`); drop the dead form in `Tab3Layout.svelte`.
- [ ] Sidebar entry "Compare files" in `features/sidepanel/side-panel.svelte` (menu list `:75-77` → `openTopTab('fileDiff')`, `:93`).
- [ ] `main.svelte`: root element owns the keyboard (no `svelte:window`), one font size on the root (D7), DaisyUI classes.
- [ ] `toolbar.svelte`, `actions.svelte`, `placeholder.svelte` (drop target reuses `folderTree/parts/drag-drop.ts`: `getDragPaths`, `hasDragPaths`, `acceptDragOver`, `installForeignDropGuard`).
- [ ] Status bar: i18n the `fileDiff` label in `features/statusbar/status-bar.svelte:212-225`; show "N differences" / "identical" / "no differences under N filters" while the tab is active.
- [ ] Templates in Example → Contract → Source order: `popup`, `icon-btn`, `button`, `switcher`, `checkbox-group` (`src/lib/ui/examples/registry.ts`).

### Phase 4 — panes
- [ ] `panel.svelte`: one read-only `EditorView` per side, built from `languageForExtension` (`P3/Preview/codemirror/cm-language.ts`) and `codeEditorTheme` (`cm-theme.ts`). Not `P3-preview.svelte`, and not `code-editor.svelte` as-is: its mount calls `panelVisibilityActions.restoreAfterSearch()` (`code-editor.svelte:91-95, 207`) and it has no slot for extra extensions.
- [ ] `utils.ts`: decorations — soft line background per hunk, stronger inline mark for the word ranges, gutter glyph (never colour alone); spacer widgets so paired lines share a row; hunk index for navigation; scroll mapping table.
- [ ] Synchronised scrolling through the alignment table, with a re-entrancy guard. The folder compare's `scrollTop` copy (`compare-mode-controller.svelte.ts:257-269`) does not apply.
- [ ] Colours from DaisyUI tokens; DaisyUI 4 tokens need the `oklch(var(--x))` wrapper.

### Phase 5 — navigation, filters, minimap
- [ ] `navigation.svelte`: prev / next / first / last, "n of N", wraps around, disabled at 0 hunks. Shortcuts on the root element, `preventDefault` set; avoid plain arrows (CodeMirror owns them) and Alt (see E).
- [ ] `filters.svelte`: Ignore whitespace, Ignore empty lines, Ignore case, Ignore line endings; "N active filters" + Reset; a change reruns the diff (debounced, previous op cancelled).
- [ ] "Changes only": collapse unchanged blocks to a clickable "⋯ N unchanged lines" marker.
- [ ] `minimap.svelte`: one bar per hunk by line ratio, current hunk highlighted, click to jump, viewport indicator follows scroll.

### Phase 6 — entry points
- [ ] Replace the `select-for-compare` stub (`folderTree/contextMenu/contextMenuActions.ts:380-385`, buttons `ContextMenu.svelte:1019-1020, 1103-1104`; same stub in `P1/contextMenu/p1ContextMenu.ts:249-250`):
  - one file selected → **Compare with…** — picker opens in the file's folder, filtered to its extension;
  - two files selected in one panel → **Compare Selected Files**, in list order;
  - hidden for folders and for more than two files.
- [ ] Drop two files on the empty workspace → left and right in drop order.
- [ ] Validation messages from `PLAN/file-comparation-v1.txt`: multiple selected, none selected, different extension (v1 rule), same file, unsupported or binary, too large, unavailable.

### Phase 7 — i18n and finish
- [ ] Every label, tooltip and `aria-label` through `$_('diff.…', { values })`, keys added to all 7 locale files at once (`features/languages/{en,ru,es,fr,ja,zh,ar}.json`), `<!-- Search label: … -->` comment above each control.
- [ ] Loading, error and cancelled states; cancel the op on unmount and on tab switch.
- [ ] Line-count check of every new file (≤ 700).
- [ ] Optional, separate commit: delete dead code found by the audit — `P3/compare/*`, `P3Panel.svelte`, `features/compare/compare-session.svelte.ts`, `types.ts`, `CompareStatusBadge.svelte`, `features/panels/p23-*`, `Tab3Layout` form, `diff-nav-bar.svelte`, `commander-nav-bar.svelte`.

## D. V2 backlog

- Left file in P2 / right file in P3 mode; **Select for Compare** / **Compare with Selected** across folders; one checked file in each panel → **Compare Files**.
- Merge arrows (copy left → right) with save through `dirtyFiles` + `write_text_file`; undo.
- Unified view; three-way.
- Recent comparisons; live recompare on file change; moved-block detection; ignore comments.
- Folder compare → double-click a `diff` row opens file compare for the pair (paths = `compareStore.leftPath`/`rightPath` + `relPath`).
- Image, PDF and office-document comparison.

## E. Gotchas verified in this codebase

- Tauri matches argument keys by the camelCase name of the Rust parameter (`leftPath`, `opId`); snake_case keys are dropped silently.
- An op without a policy gets the default 4 s timeout and 1 retry (`system/async/request.ts:22-24`).
- `Tab1Layout` stays mounted on other tabs, and `P3-preview.svelte` has a window-level keydown that swallows `Alt` unconditionally (`:976-979`, `:3407`) whenever a preview is open.
- Tab ids 1–4 are hard-coded in TS and Rust (see Phase 3).
- Runes do not compile in a plain `.ts` file.
- After adding a Rust dependency the next build is long (about 24 min after a clean).
- Existing native pickers are called with raw `invoke` from components; do not copy that.

## F. Can the P3 file preview open inside P2?

Yes, but not as it is. `P3-preview.svelte` takes one `path` prop and already renders as a second instance (the floating preview window does it), so showing a file in P2 works today. What breaks is everything around it:

- 29 `p3Actions.*` calls hard-wire close, navigate and error paths to P3: `closePreview` ×10, `previewSibling` ×10, `openPreview` ×4, `clearPreviewFile` ×3, `previewFirst`, `previewLast`. In P2, Esc, ✕, arrows and a load error would act on P3's preview.
- The window keydown has no focus gate, so two instances both react to every key.
- The only focus check is the literal `'P3'` (`:960`), and `p3Actions.openPreview` moves focus to P3, auto-hides the sidebar and P1, and squeezes P2 to 20% (`p3.store.ts:339-345`, `Tab1Layout.svelte:973-983`).

Smallest fix: one optional controller prop (close, prev, next, first, last, open, clear, focus) defaulting to today's `p3Actions` behaviour, a focus gate on the keydown, and a P2-owned path state. Then mount it in a new `P2Mode` branch (`stores/p2Mode.store.ts:14`, `Tab1Layout.svelte:1070-1079`) the way THISPC and RECENT are mounted. File compare should not use it for its panes (see Phase 4).
