# Sections panel for the P3 CodeMirror editor (all CM files) — PDF-v2 thumbnails parity

Status 2026-12-10: IMPLEMENTED (uncompiled/untested). This prompt is the spec + follow-up list
for the next agent. Read AGENTS.md first. Follow UI → CoreBridge → Rust; never bypass.
Do NOT run pnpm check / svelte-check / tests or any verification probe (user rule).

## Concept mapping (PDF page → text section)
- Page/section model in `src/lib/P3/Preview/codemirror/cm-sections.ts` (`PAGE_LINES = 60`):
  - .md/.markdown → `headings`: one tile per H1/H2 heading (H3+ stays inside); optional
    non-empty preamble = first tile.
  - txt/log/extension-less → `blocks`: one tile per blank-line-separated block.
  - every other CodeMirror-opened file → `pages`: fixed 60-line pages (word wrap On ⇒
    one tile ≈ one printed A4 page) — the split/separate output granularity.
  - Fallback: < 2 tiles in a structured mode → `pages`.
- Tile = title (heading text / block first line / i18n "Page {n}" `cmsec.page`) +
  one-line preview + `L{from}–{to}` footer. Split/separate outputs are whole-line slices
  (blank gaps ride with the PRECEDING file → concatenating outputs reproduces the source).

## What is already implemented (verify on `tauri dev`, don't rebuild)
- `cm-sections.ts` — parse + `sectionText/splitAtSection/separateSections/insertPageText`
  + module-level section clipboard (survives panel close).
- `sections-panel.svelte` — 190px rail left of CodeEditor (Source/Split layouts only,
  hidden in Preview layout), click → scroll + highlight, checkbox multi-select + select-all,
  right-click → ContextMenu tpl (`$lib/ui/tpl/contex-menu.svelte`, first real caller):
  Copy / Cut / Paste before / Paste after / Delete / Insert page here /
  Split before this section… / Separate all sections… (destructive + paste disabled while
  the editor is read-only; split/separate disabled for untitled drafts and at tile 0).
- `sections-split-modal.svelte` — draggable modal, split (2 files) / separate (N files
  `_01.._NN`), folder list = recent (shared `recentSaveFolders` via `pdf.loadSession`) +
  Desktop/Documents/Downloads + `pick_folder_dialog` (**camelCase `suggestedPath`**).
  Writes via existing `invoke('write_text_file', { path, contents })` — one per file,
  original file NEVER modified. Success → snackbar + `filesup:refresh-folders`
  (detail `{ folders: [dir], reason: 'sections-split', source: 'P3' }`).
- `code-editor.svelte` — new prop `onCursorLineChange(line)` (selection/doc updates) +
  exported bridges `deleteLineRange(fromLine, toLineInclusive)` (consumes the removed
  lines' trailing newline, or the one before when the range ends the doc) and
  `insertLinesAfter(afterLine, text)` (0 = before first line; adds the separating `\n`
  itself). Each = one dispatch → one undo step → existing dirty-dot flow via onChange.
- `preview-toolbar.svelte` — sections toggle (PDF sidebar-toggle look) between the find
  toggle and full mode; props `onToggleSections` / `sectionsOpen`.
- `P3-preview.svelte` — `sectionsOpen` / `sectionsActiveLine` state, panel mount before
  `sourcePaneEl`, `onCursorLineChange` → active tile, toolbar props wired for text files.
- i18n: 31 `cmsec.*` keys in all 7 locales (en/es/fr/ja/ru/zh/ar) with Search-label comments.
- llog tag `SEC`.

## To-do (next agent)
1. Manual verify in `tauri dev`: toggle, md heading tiles vs txt blocks vs 60-line pages,
   click-nav + highlight override (cleared on caret move), select-all, copy/cut/paste round
   trip with one Ctrl+Z undoing each op, delete, insert page (md heading / txt blank block /
   60 blank lines), split→2 files, separate→N files, snackbar + P1/P2 refresh, Esc/outside
   close of menu and modal, panel hidden in Preview layout and for non-text kinds.
2. Check ContextMenu tpl with EMPTY `quickActions` — empty group + divider render; if the
   gap looks wrong, either give the menu a Copy quick action or hide the group in the tpl.
3. Deferred (was in scope, not built): drag-reorder of section tiles (moves text via the
   same bridges), per-section "Save page as…"/export, panel state persisted per session,
   panel width resizer (features/resizer).

## Hard rules (unchanged)
Svelte 5 runes only; DaisyUI; reuse tpl first (registry → contract → source); font sizes:
one size on the rail root (text-sm), inherit, explicit only on grey hints; i18n keys in all
7 locales with `<!-- Search label: … -->` above each control; camelCase Tauri invoke args;
no Tauri plugins; never modify the original file on split/separate; llog tag `SEC`.
