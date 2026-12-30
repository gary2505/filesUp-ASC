# Replace (v2) — per-file replace through the existing save flow

## Context
Global Search v1 shipped with Fright (preview pane) strictly read-only and no Replace row. v2 adds Replace that operates on **the previewed file only**, keeping the pane read-only until the user explicitly replaces, reusing the battle-tested CM find-widget replace session (preserve-case, replaced-range memory, `replaceLock`, atomic Undo All) and the existing save flow (`dirtyFiles` → `write_text_file` with success/error toasts). The affected file is always named (status bar + Fright header + toast).

**Safety rule (mirrors P3):** replace/unlock is only allowed when the FULL file was loaded — `read_text_slice` silently truncates. Size check via existing `get_file_info` (file_preview.rs); files > 2 MB stay read-only with a clear status message.

## Changes (no Rust changes — writes reuse `write_text_file` via `dirtyFiles.save`)

### 1. `src/lib/P3/Preview/codemirror/cm-find-widget.svelte` — expose the session
Three small exports next to `openFind/close/next/prev`:
- `seedReplace(q: { search; replace; caseSensitive; wholeWord; regexp })` — sets `findText`, `replaceText`, flags, then `openFind(true)`.
- `runReplaceAll(): number` — calls existing internal `replaceAllMatches()` (L786) and returns the replaced count.
- `undoReplaceAll(): void` — calls existing internal `undoAllReplacements()` (L893, atomic, history-bypassing).

### 2. `src/lib/P3/Preview/code-editor.svelte` — delegate exports
Extend `FindWidgetApi` (L22-29) + add delegating exports `seedReplace(...)`, `runReplaceAll(): number`, `undoReplaceAll()`. Editability needs no new code: the `readOnly` prop is already reactive (compartment `$effect` L315-329).

### 3. `src/lib/global-search-v1/search-preview.svelte` — reactive edit + save
- New props: `readOnly: boolean`, `dirty: boolean`, `onSave(): void`.
- Pass `readOnly` through to `CodeEditor` (compartment reconfigures in place); real `onChange` passthrough instead of the no-op.
- Header (already names the file): add a dirty dot + a small Save button when `dirty`.

### 4. `src/lib/global-search-v1/find-bar.svelte` — Replace row (mock parity)
Shown when not Quick mode; input + two buttons:
- **Replace all in {basename}** (Enter in the input does the same) — enabled only when the selected file is previewable AND fully loaded (≤ 2 MB).
- **Undo replace** — enabled after a replace session in this file.
Both act on the selected file only; the button label names the file.

### 5. `src/lib/global-search-v1/global-search.svelte` — orchestration
- `previewEditable`/`previewFullLoaded` $state: reset on every `loadPreview`; `previewFullLoaded` from `get_file_info` size ≤ `PREVIEW_MAX_BYTES`.
- Capture `originalContent` at ready; `latestContent` from onChange.
- `onPreviewChange(value)`: reuse `dirtyFiles` (`$lib/shared/dirtyFiles.store.ts`) — `markDirty(path, value, originalContent)` when changed vs original, `clear(path)` when reverted. (P3's `loadTextSmart` already serves dirty entries, so an unsaved replace shows up correctly if the same file is opened in P3.)
- `onPreviewSave()` → `dirtyFiles.save(path)` (CRLF restore + write + toasts, exactly P3's save path); after save, treat current content as the new original.
- `handleReplaceAll()`: guard no-selection / unsupported / not-full-loaded with clear status messages; else `previewEditable = true` → `editorRef.seedReplace({ query, options })` → `runReplaceAll()` → status `Replaced {n} in {basename} — unsaved (Ctrl+S)`.
- `handleUndoReplace()` → `undoReplaceAll()` (revert dispatch fires onChange → dirty auto-clears when back to original).
- Dirty indicator: subscribe `$dirtyFiles` + `isDirty(path, …)` (helper used by P3 toolbar) → pass `dirty`/`onSave` to Fright, enable Save button.
- Selecting a different file while dirty → status warning naming the still-unsaved file (fix #4 clarity).

### 6. i18n — `gs.replace.*` keys in all 7 `src/lib/features/languages/*.json`
placeholder, allIn ("Replace all in {name}"), undo, save, done ("Replaced {n} in {name} — unsaved (Ctrl+S)"), noSelection, unsupported, tooLarge, dirtyLeft ("Unsaved changes in {name}").

## Verification
- `pnpm check` (svelte-check) and `pnpm vitest run` — new tests: extract the dirty-marking decision into `replace-state.ts` (`shouldMarkDirty(latest, original)`, `canReplace(status, fullLoaded)`) and unit-test it; cargo untouched (no Rust change).
- Manual (`pnpm tauri dev`, after the icon blocker is resolved or with the temp-copy workaround): select a text match → Replace row → Replace all names the file, unlocks editor, highlights replaced; Ctrl+S saves with toast; Undo restore clears dirty; >2 MB file → replace disabled with message; unsaved selection switch → warning naming the file; opened again in P3, the dirty content is served and saves correctly.