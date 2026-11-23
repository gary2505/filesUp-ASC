# AGENT-UiScale — Port fractalApp UI scale/zoom to filesUP

**Read first:** `README/1/workflow/Scale-workflow.md` (source spec). CSS rules: `.ai/skills/css-rules.md`.
**User decisions (locked):** Tailwind v4 + DaisyUI 5 migration FIRST (Phase 0). Preset menu matches fractalApp **incl. 140**: `50, 70, 90, 100, 110, 120, 130, 140, 150, 160, 180, 200`. Custom entry 50–200.

## Goal

Scale control in the top row **immediately before the Minimize button**: numeric % field + preset menu. Routes typed values, presets, and `Ctrl` `+`/`-`/`0` shortcuts through one controller → policy → Rust `set_zoom` (Tauri) or root CSS `zoom` (browser). Restores saved value on startup/reload; all app webviews stay in sync. Zoom is independent of font settings.

---

## Phase 0 — Tailwind v3.4 + DaisyUI 4.12 → v4 + DaisyUI 5 (prerequisite, own commit/PR)

Deps (`package.json`): `tailwindcss@4` + `@tailwindcss/vite` (add to `vite.config.ts` plugins) or `@tailwindcss/postcss`; `daisyui@5`. Drop: `autoprefixer`, `@tailwindcss/forms` (0 class usages), `@tailwindcss/typography` (1 usage — remove `prose prose-base-content` from `src/lib/P3/Preview/P3-preview.svelte:3377`). Update `postcss.config.js`; delete `tailwind.config.ts` (theme.extend is empty — nothing to port except plugin list).

**app.css** (`src/lib/app/app.css`, only global CSS; imported `main.ts:28`, `routes/+layout.svelte:3`): replace v3 skeleton with the user-approved v4 block (see below) **but keep ALL 13 themes** — the approved block's `themes: light --default, dark --prefersdark` is fractalApp's; filesUP switches 13 themes via `data-theme`, so use:
```css
@plugin "daisyui" {
  themes: light --default, dark --prefersdark, aqua, bumblebee, coffee, cupcake,
          halloween, garden, luxury, night, synthwave, valentine, winter;
}
```
`@source not "../.ai/idx"` lines: keep (defensive; `.ai/idx` doesn't exist yet). Then **port the existing custom CSS on top** (do not lose it): `--row-*` tokens block (:17-42), `.focus-indicator` + variants (:180-282), `.demo-panel`, `.panel-header`, `.fu-tab-btn*`, `.fu-list-row-*` (:283-324 — `@layer components` + `@apply` still work inside app.css itself), `select.select` overrides (:327-367), `.noise-shield`, `:global(.modal-box)`, `.draw-toolbar-panel .tooltip`, `.label:has(input.toggle)`, scrollbar rules, `.tab-bar` rules, `.core-scroll` — rewriting DaisyUI vars per the mapping below.

**DaisyUI v4→v5 variable mapping — ~922 refs in 81 files** (`oklch(var(--b1))` → `var(--color-base-100)`; v5 vars are complete colors, drop the wrapper; `hsl(var(--…))` (283×) same treatment):
`--b1→--color-base-100, --b2→--color-base-200, --b3→--color-base-300, --bc→--color-base-content, --p→--color-primary, --pc→--color-primary-content, --s→--color-secondary, --a→--color-accent, --n→--color-neutral, --in→--color-info, --su→--color-success, --wa→--color-warning, --er→--color-error` (+ `-content` variants: `--sc/--ac/--nc/--inc/--suc/--wac/--erc`). Do NOT rename custom vars: `--row-*, --fallback-*, --icon-*, --tooltip-*, --app-font-family`.
Hotspots (top): `db1hub/bookmarks/bookmarks-bar.svelte` (121), `features/bookmarks/bookmarks-bar.svelte` (115), `app.css` (34), `features/navbars/top-nav-bar.svelte` (29), `P2/P3/controls/FolderTreeNavBar.svelte` (26/22), pdf-js-v2 style-* components (19 each).

**Class renames (counts):** `outline-none`→`outline-hidden` (152); bare `shadow`→`shadow-sm` (241) and `shadow-sm`→`shadow-xs` (55); `rounded-sm`→`rounded-xs` (74); `flex-shrink-*`→`shrink-*` (74); DELETE removed `input-bordered` (135) / `select-bordered` (62) / `textarea-bordered` (13) — v5 borders are default. Spot-check bare `ring` width change (34).

**Theme probe fix:** `src/lib/app/main.ts:172-173` reads `--primary`/`--base-100` → change to `--color-primary`/`--color-base-100`. `[[data-theme=dark]_&]` variants in `src/lib/ui/tpl/{input,select,grid-view}.svelte` (6×) — verify still compile in v4. `app.html` `data-theme="light"` stays.

**@apply in Svelte `<style>` (52× in 5 files)** needs `@reference` (path relative to each file): `folderTree/selection/selection-status-indicator.svelte` (14), P2 + P3 `SelectionStatusIndicator.svelte` copies (14 each), `features/navigation/TypeAheadSearch.svelte` (7), `features/navigation/GridNavigationIndicator.svelte` (2).

**Verify Phase 0:** `pnpm check`, `pnpm build` (runs `validate:settings`), `pnpm tauri:dev` visual pass over all 13 themes, P2/P3 tree rows, settings modal, context menus, pdf preview.

---

## Phase 1 — Rust `ui_scale`

New `src-tauri/src/ui_scale.rs`:
- Pure fns (unit-testable, no AppHandle): `default_percent() -> f64` (100.0), `validate_percent(f64) -> bool` (50.0..=200.0, finite), `clamp/normalize`, `next_percent(current, request)` — `reset`→100, `set`→validated, `in`→min(+10, 200), `out`→max(−10, 50).
- `#[derive(Deserialize)] ScaleRequest { action: set|in|out|reset, percent: Option<f64> }`; `#[derive(Serialize,Clone)] UiScaleSnapshot { percent: f64, revision: u64 }`.
- Commands (take `app: tauri::AppHandle`, return `Result<UiScaleSnapshot, String>`):
  - `ui_scale_get` — read from Settings.
  - `ui_scale_change(request)` — serialize via `std::sync::Mutex` guard (rapid Ctrl+ presses); read-modify-write `Settings` using `settings.rs` helpers + atomic `write_settings_file` (`settings.rs:294-315`), preserving all other fields; then apply zoom to webviews; then `app.emit("fu:ui-scale", snapshot)` (pattern: `ops/progress.rs:21-24`); revision from atomic counter (static `AtomicU64`); on apply/write error attempt restore + return Err.
- Apply zoom: iterate `app.webview_windows()`, `window.set_zoom(percent / 100.0)` for labels `main` and `doc-*`; **skip `print-*`** (external print windows).
- `Settings` (`settings.rs:71-163`): add `#[serde(default = "ui_scale default", rename = "uiScalePercent")] pub ui_scale_percent: f64` + `Default` impl entry (settings.rs:165-251). `save_settings` validation (settings.rs:349-351) must not reject it.
- `lib.rs`: register both commands in `generate_handler!` (lib.rs:250-498); in `setup` after settings load (lib.rs:214) apply stored zoom to `main`.
- Doc windows: in `commands/document.rs` `open_doc_window` (line 178), after build apply stored zoom to the new `doc-{uuid}` window; `pdf_print_file` untouched.
- `tauri.conf.json` main window: set `"zoomHotkeys": false` explicitly (fractalApp parity).
- No capability entries needed (app commands bypass ACL; `set_zoom` is called from Rust only — never from JS).
- Tests: `#[cfg(test)] mod tests` in `ui_scale.rs` (validate/clamp/next_percent/serde round-trip), style per `commands/mypc.rs:395`. Run: `cargo test --offline --manifest-path src-tauri/Cargo.toml --lib ui_scale`.

## Phase 2 — Frontend controller (no runes — stores + `$:` only)

New `src/lib/features/settings/`:
- `ui-scale.ts` — writable `uiScale`/`uiScaleFailure` stores; `parseUiScaleInput` (trim, `/^\d+(\.\d+)?$/`, 50–200); `nextUiScale`; `changeUiScale(request)` serial queue; `accept(snapshot)` with revision-stale guard; after accept, 2×rAF then dispatch `fu:ui-scale-layout` event; `initializeUiScale()`.
- `ui-scale-keys.ts` — `scaleShortcut(event)` classifier (match `key`+`code`: `Digit0`/`Numpad0`→reset, `Equal`/`NumpadAdd`/`+`/`=`→in, `Minus`/`NumpadSubtract`→out; skip `isComposing`, `altKey`; consume repeats).
- `ui-scale-values.json` — `[50,70,90,100,110,120,130,140,150,160,180,200]`.

Routing (UI → bridge → policy → Rust, never bypass): follow `settings-io.ts:63-69` — `await waitTauriReady()` then `Request.run({ opName: 'settings.read'|'settings.write' }, () => invoke(...))`. Add `uiScale.read`/`uiScale.write` entries to `src/lib/system/async/policies.ts` `opPolicies` (settings.* values are fine).

- Tauri path: subscribe `fu:ui-scale` via existing event wrapper/eventRegistry BEFORE first `ui_scale_get`; snapshots from replies and broadcast go through the same `accept`.
- Browser path (`globalIsTauri === false`, guard like `settings-store.ts:90-93`): `document.documentElement.style.zoom = String(percent/100)`; persist `localStorage['filesUp.uiScalePercent']` in try/catch; no cross-tab sync.
- Global shortcut: install via `$lib/shared/eventRegistry` `onDocument('keydown', …, capture)`; `preventDefault` + `stopImmediatePropagation`, one action per press.
- Boot: call `initializeUiScale()` in `App.svelte` onMount near `initializeSettings()` (App.svelte:385). Doc windows (`doc-*`) load the same app → controller syncs them via broadcast.

## Phase 3 — Control component + placement

- New `src/lib/features/settings/ui-scale-control.svelte`: local `draft` store mirrored from `uiScale` via `$:`; text input `inputmode="decimal"`, select-on-focus, blur commits, Enter blurs, Escape restores applied value then blurs, invalid → restore; `%` suffix `aria-hidden`; failure `role="alert"`; tooltip lists `Ctrl + / − / 0`.
- Preset menu: `src/lib/ui/tpl/select.svelte` — follow order: example in `src/lib/ui/examples/registry.ts` (`SelectExample`) → `select.contract.md` → source. `value` empty when custom %; `onchange` → `changeUiScale({ action: 'set', percent })`.
- Placement: `src/lib/features/tabs/tab-bar.svelte` line 565, first child of `<div class="flex items-center gap-1 mr-2 select-none">`, BEFORE the Minimize button (:566). `.tab-bar button, .tab-bar input` no-drag CSS (:655-664) already covers it. Render unconditionally (works in browser mode too).
- **css-rules compliance:** NO explicit font-size/family classes on new elements (no `text-app-sm`); input + select use `[font-size:inherit]`; DaisyUI `size="sm"` allowed for dimensions.
- i18n: flat dotted keys in ALL locale JSONs (`en, ar, es, fr, ja, ru` in `src/lib/features/languages/`): `uiScale.label`, `uiScale.presets`, `uiScale.help`.

## Phase 4 — Remeasure/viewport audit (verify, fix only what breaks)

Native zoom shrinks the CSS viewport → `resize` fires; most widgets self-correct. At 50/100/200% verify: P2/P3 `FolderTreePanel` virtual rows (runtime `getBoundingClientRect` measure P2:1702-1705, `ROW_HEIGHT_PX` P2:3237), `virtual-list-host.svelte` (ResizeObserver), `P3/Preview/drawing/drawing-canvas.svelte`, `P3/Preview/resize.svelte` + `resizer.svelte` + `PanelResizer.svelte`, `pdf-v2-canvas.svelte` cssWidth, `tpl/select.svelte` portal positioning, `tpl/grid-view.svelte` sticky header, hover-preview clamps (`use-hover-preview.ts:312-333`). Subscribe to `fu:ui-scale-layout` only where broken.

## Phase 5 — Settings round-trip

- `src/lib/features/settings/settings.ts`: add `uiScalePercent` to `defaultSettings` + rustSettings mapping; `validateAndHealSettings` (settings-io.ts:93-100) must preserve the key. Scale is NOT in `settings_group.json` (no settings-modal entry) — confirm `pnpm validate:settings` still passes (it checks JSON keys ⊆ TS defaults only).
- Do NOT couple zoom with the (currently unconsumed) `fontSize` setting or `--font-size-root`.

## Verification checklist (acceptance)

- Field: type `112.5` + Enter and via blur; try `100%`, `125,5`, `201`, `49`, Escape. Menu selection empty on custom values. S-size behavior: text inherits root font.
- Shortcuts from 112.5%: in→122.5, out→102.5, reset→100; keypad variants; hold key = one action; works while focused in a text field, tree search, monaco editor; both limits.
- Set 112.5% → reload + restart: field, menu, actual zoom agree (disk `%APPDATA%\filesUP\settings.json`). Open a doc window, change zoom from both windows, reload the doc window. Change theme/font preference while scaled — independent.
- Failure indicator: force a save error (rename settings.json temp?), then recover.
- 50/100/200%: window controls, preset menu, virtual tree scrolling, drawing canvas, pdf zoom, panel resizers, context menus.
- Browser `pnpm dev`: CSS zoom fallback + localStorage restore.

## Commands

```powershell
pnpm exec vitest run src/lib/features/settings/ui-scale.test.ts
pnpm exec vitest run src/lib/features/settings/ui-scale-keys.test.ts
cargo test --offline --manifest-path src-tauri/Cargo.toml --lib ui_scale
pnpm check && pnpm build
```

Vitest tests colocated (`*.test.ts` next to source, style per `src/lib/P3/Preview/drawing/drawing-shortcuts.test.ts`): parse/validate, nextUiScale stepping + limits, shortcut classification matrix, queue serialization, stale-revision discard, browser localStorage restore (jsdom).
