# CodeMirror 6 Integration Kit — Prompt for the filesUP Migration Agent

> **This entire file is the prompt.** Paste it to the AI agent working on the filesUP project.
> It was produced by auditing a production CodeMirror 6 integration (fractalApp: Svelte 5 +
> Tauri 2 + Vite 7 + TypeScript). All code below is copied from that working integration,
> with app-specific imports (Tauri bridge, bookmark store, i18n) stripped and marked.
> Everything else is verbatim, proven code.

---

## 0. Mission

The filesUP project currently uses the **Monaco editor**. Integrate **CodeMirror 6** as the
code editor, replicating the feature set and UX described below. The reference integration
comes from fractalApp (`src/editor/editor-v1-0/`). Where this document embeds code, prefer
copying it verbatim and renaming the `-v1-0` suffixes to filesUP conventions; only adapt the
`// APP-SPECIFIC` marked lines.

Target features (all present in the reference integration):

1. Code editor with syntax highlighting for TS/JS/JSX/TSX, HTML, CSS, JSON, Markdown, Svelte.
2. VS Code "Dark Modern" / "Light Modern" look: background `#1a2026`, gutter, active line,
   selection `#264f78`, 13px monospace.
3. VS Code Dark+/Light+ token color palettes, with **per-token user color overrides**
   (12 categories: keyword, control, string, comment, number, type, function, variable,
   property, tag, attribute, punctuation) persisted in app settings and applied **live,
   without rebuilding the editor** (undo/selection preserved).
4. Word wrap toggle (`Alt+Z`) persisted in `localStorage`.
5. `Ctrl/Cmd+S` save keymap.
6. Read-only viewer mode and a unified **diff/merge review** mode (`@codemirror/merge`).
7. Gutter line-number click multi-selection (click / Ctrl+click / Shift+click / double-click
   copies the line), full-line highlight.
8. A lightweight **overview ruler** (minimap alternative): fake code texture, viewport
   rectangle, drag-to-scroll, green/yellow/red line markers.
9. CRLF line-ending preservation (CodeMirror normalizes to `\n` internally — see §5).
10. Tab lifecycle: preserve scroll position and focus when hidden/shown; reveal-and-center
    a given line on request.

---

## 1. Reference architecture (audited from fractalApp)

```
src/editor/editor-v1-0/
├── codemirror/                       ← pure TS, framework-agnostic CM6 extensions
│   ├── cm-theme-v1-0.ts              (86 L)  layout + palette surfaces + live syntax reconfig
│   ├── cm-language-v1-0.ts           (20 L)  path → language extension mapping
│   ├── cm-keymap-v1-0.ts             (17 L)  Mod-S save binding
│   ├── cm-line-selection-v1-0.ts     (102 L) gutter multi-line selection StateField+decorations
│   └── cm-overview-ruler-v1-1.ts     (318 L) standalone ViewPlugin overview ruler + Facet config
├── components/
│   ├── code-editor-v1-0.svelte       (554 L) main editable editor (Svelte wrapper)
│   ├── code-readonly-editor-v1-0.svelte (48 L) read-only viewer
│   ├── code-diff-editor-v1-0.svelte  (56 L)  unified diff viewer
│   └── markdown-editor-v1-0.svelte   (192 L) WYSIWYG markdown (contenteditable, NOT CM6)
├── state/editor-preferences-v1-0.ts  (21 L)  word-wrap localStorage store
└── editor-v1-0.svelte                (284 L) tab host: doc cache, save, conflicts, review
src/shared/settings/
├── syntax-colors.ts                  (50 L)  palettes + settings store + validation
└── editor-settings-dialog.svelte     (96 L)  palette select + per-token color pickers
src/core/set/settings.ts                       persistence: settings_load / settings_save
```

**Design rules observed (keep them):**

- CM6 logic lives in pure `.ts` extension modules; Svelte components only mount/configure.
- All dynamic reconfiguration goes through `Compartment`s (language, readonly, wrap, theme)
  — **the `EditorView` is never rebuilt** after mount, so undo history, selection, and
  scroll survive every setting change.
- The tab host owns document state (text, dirty flag, hashes); the editor component is a
  controlled-ish component that receives `value` and reports `onChange`.
- Editor DOM is created inside a host `<div bind:this>`; component `onDestroy` must call
  `view.destroy()`.

---

## 2. Dependencies (exact versions used in the audited app)

```json
{
  "dependencies": {
    "@codemirror/commands": "^6.10.4",
    "@codemirror/lang-css": "^6.3.1",
    "@codemirror/lang-html": "^6.4.11",
    "@codemirror/lang-javascript": "^6.2.5",
    "@codemirror/lang-markdown": "^6.5.0",
    "@codemirror/language": "^6.12.4",
    "@codemirror/merge": "^6.12.2",
    "@codemirror/state": "^6.7.1",
    "@codemirror/view": "^6.43.5",
    "@lezer/highlight": "^1.2.3",
    "codemirror": "^6.0.2"
  }
}
```

Optional: `"codemirror-lang-svelte": "^2.1.0"` only if the target project edits `.svelte`
files. `codemirror` is the meta package providing `basicSetup` (line numbers, history,
highlighting, bracket matching, autocompletion, etc.). Install with the project's package
manager (pnpm in the reference app).

---

## 3. Portable module sources

### 3.1 Syntax color settings — `syntax-colors.ts`

Framework: Svelte store. In React/Vue replace `writable` with an equivalent observable;
the CM side (§3.3) only needs `subscribe` + `get`.

```ts
import { writable } from 'svelte/store';

export type SyntaxPalette = 'dark-modern' | 'light-modern';

// Modern inherits its token colors from VS Code's Dark+ and Light+ themes.
export const syntaxPresets = {
  'dark-modern': {
    keyword: '#569cd6', control: '#c586c0', string: '#ce9178', comment: '#6a9955',
    number: '#b5cea8', type: '#4ec9b0', function: '#dcdcaa', variable: '#9cdcfe',
    property: '#9cdcfe', tag: '#569cd6', attribute: '#9cdcfe', punctuation: '#808080'
  },
  'light-modern': {
    keyword: '#0000ff', control: '#af00db', string: '#a31515', comment: '#008000',
    number: '#098658', type: '#267f99', function: '#795e26', variable: '#001080',
    property: '#001080', tag: '#800000', attribute: '#e50000', punctuation: '#800000'
  }
} satisfies Record<SyntaxPalette, Record<string, string>>;

export type SyntaxColor = keyof typeof syntaxPresets['dark-modern'];
export type SyntaxColorOverrides = Partial<Record<SyntaxColor, string>>;
export const syntaxColors = Object.keys(syntaxPresets['dark-modern']) as SyntaxColor[];

export type SyntaxSettings = {
  editorSyntaxPalette: SyntaxPalette;
  editorSyntaxColors: SyntaxColorOverrides;
};

export const defaultSyntaxSettings: SyntaxSettings = {
  editorSyntaxPalette: 'dark-modern',
  editorSyntaxColors: {}
};

export const syntaxSettings = writable(defaultSyntaxSettings);
export const editorSettingsOpen = writable(false);

export function readSyntaxSettings(settings: {
  editorSyntaxPalette?: unknown;
  editorSyntaxColors?: unknown;
}): SyntaxSettings {
  const editorSyntaxPalette = settings.editorSyntaxPalette === 'light-modern' ? 'light-modern' : 'dark-modern';
  const source = settings.editorSyntaxColors;
  const editorSyntaxColors: SyntaxColorOverrides = {};
  if (source && typeof source === 'object' && !Array.isArray(source)) {
    for (const key of syntaxColors) {
      const color = (source as Record<string, unknown>)[key];
      if (typeof color === 'string' && /^#[0-9a-f]{6}$/i.test(color)) editorSyntaxColors[key] = color.toLowerCase();
    }
  }
  return { editorSyntaxPalette, editorSyntaxColors };
}
```

### 3.2 Language detection — `cm-language.ts` (verbatim)

```ts
import { css } from '@codemirror/lang-css';
import { html } from '@codemirror/lang-html';
import { javascript } from '@codemirror/lang-javascript';
import { markdown } from '@codemirror/lang-markdown';
import type { Extension } from '@codemirror/state';
// import { svelte } from 'codemirror-lang-svelte'; // only when editing .svelte files

export function languageForPath(path: string): Extension[] {
  const lower = path.toLowerCase();
  if (lower.endsWith('.ts') || lower.endsWith('.tsx')) return [javascript({ typescript: true, jsx: lower.endsWith('.tsx') })];
  if (lower.endsWith('.js') || lower.endsWith('.jsx') || lower.endsWith('.mjs') || lower.endsWith('.cjs')) return [javascript({ jsx: lower.endsWith('.jsx') })];
  // CRITICAL: HTML mode misses Svelte directives and expressions. Keep the Svelte
  // parser so those tokens and embedded TS/CSS receive the selected palette.
  // if (lower.endsWith('.svelte')) return [svelte()];
  if (lower.endsWith('.html') || lower.endsWith('.htm')) return [html()];
  if (lower.endsWith('.css')) return [css()];
  if (lower.endsWith('.md') || lower.endsWith('.markdown')) return [markdown()];
  if (lower.endsWith('.json')) return [javascript()];
  return [];
}
```

Extend the mapping with whatever languages filesUP needs (`@codemirror/lang-python`, `-xml`,
etc. follow the same one-line pattern). Returning `[]` gives plain text.

### 3.3 Theme + live recolor — `cm-theme.ts` (verbatim)

The trick that makes user color overrides apply live: an `appearanceSlot` `Compartment`
reconfigured by a `ViewPlugin` that subscribes to the settings store. The editor is never
rebuilt, so open buffers keep selection and undo state.

```ts
import { HighlightStyle, syntaxHighlighting } from '@codemirror/language';
import { Compartment, type Extension } from '@codemirror/state';
import { EditorView, ViewPlugin } from '@codemirror/view';
import { tags, type Tag } from '@lezer/highlight';
import { get } from 'svelte/store'; // APP-SPECIFIC: any sync read of current settings
import { syntaxPresets, syntaxSettings, type SyntaxColor, type SyntaxSettings } from './syntax-colors';

const syntaxTags: Record<SyntaxColor, Tag[]> = {
  keyword: [tags.keyword, tags.bool, tags.null, tags.atom],
  control: [tags.controlKeyword, tags.processingInstruction, tags.meta],
  string: [tags.string, tags.character, tags.regexp, tags.attributeValue, tags.url, tags.escape, tags.color],
  comment: [tags.comment],
  number: [tags.number, tags.unit],
  type: [tags.typeName, tags.className, tags.namespace],
  function: [tags.function(tags.variableName), tags.function(tags.propertyName), tags.macroName],
  variable: [tags.variableName, tags.name, tags.labelName],
  property: [tags.propertyName],
  tag: [tags.tagName, tags.heading],
  attribute: [tags.attributeName, tags.documentMeta],
  punctuation: [tags.angleBracket, tags.separator, tags.bracket]
};

const editorLayout = EditorView.theme({
  '&': {
    height: '100%',
    minWidth: '0',
    maxWidth: '100%',
    fontSize: '13px'
  },
  '.cm-scroller': {
    fontFamily: 'ui-monospace, SFMono-Regular, Menlo, Monaco, Consolas, "Liberation Mono", monospace'
  }
});

function paletteSurface(dark: boolean): Extension {
  // CRITICAL: Dark Modern uses #1a2026 for both the editor and gutter.
  const background = dark ? '#1a2026' : '#ffffff';
  const foreground = dark ? '#cccccc' : '#3b3b3b';
  const border = dark ? '#2b2b2b' : '#e5e5e5';
  const activeLine = dark ? '#282828' : '#f5f5f5';
  const selection = dark ? '#264f78' : '#add6ff';
  return EditorView.theme({
    '&': { backgroundColor: background, color: foreground },
    '.cm-gutters': { backgroundColor: background, color: '#6e7681', borderRight: `1px solid ${border}` },
    '.cm-activeLine, .cm-activeLineGutter': { backgroundColor: activeLine },
    '.cm-activeLineGutter': { color: foreground },
    '.cm-selectionBackground, &.cm-focused > .cm-scroller > .cm-selectionLayer .cm-selectionBackground': { backgroundColor: selection },
    '.cm-content ::selection, .cm-content::selection': { backgroundColor: selection },
    '.cm-cursor': { borderLeftColor: foreground }
  }, { dark });
}

const surfaces = { 'dark-modern': paletteSurface(true), 'light-modern': paletteSurface(false) };

function editorSyntaxHighlight({ editorSyntaxPalette, editorSyntaxColors }: SyntaxSettings) {
  const colors = { ...syntaxPresets[editorSyntaxPalette], ...editorSyntaxColors };
  return HighlightStyle.define(syntaxColors.map(key => ({ tag: syntaxTags[key], color: colors[key] })));
}

const appearances = new WeakMap<SyntaxSettings, Extension>();

function editorAppearance(settings: SyntaxSettings): Extension {
  let appearance = appearances.get(settings);
  if (!appearance) {
    appearance = [surfaces[settings.editorSyntaxPalette], syntaxHighlighting(editorSyntaxHighlight(settings))];
    appearances.set(settings, appearance);
  }
  return appearance;
}
const appearanceSlot = new Compartment();

// CRITICAL: replace the active palette in place. Rebuilding the editor when colors
// change would discard open buffers' selection and undo state.
const liveAppearance = ViewPlugin.define(view => {
  const unsubscribe = syntaxSettings.subscribe(settings => {
    const extension = editorAppearance(settings);
    if (appearanceSlot.get(view.state) !== extension) {
      view.dispatch({ effects: appearanceSlot.reconfigure(extension) });
    }
  });
  return { destroy: unsubscribe };
});

export function fractalEditorTheme(): Extension {
  return [editorLayout, appearanceSlot.of(editorAppearance(get(syntaxSettings))), liveAppearance];
}
```

If filesUP is not Svelte: keep everything, swap `get`/`subscribe` for your state solution,
and pass the initial settings value into `fractalEditorTheme(initialSettings)`.

### 3.4 Save keymap — `cm-keymap.ts` (verbatim)

```ts
import { keymap, type KeyBinding } from '@codemirror/view';
import type { Extension } from '@codemirror/state';

export function editorSaveKeyBinding(onSave: () => void): KeyBinding {
  return {
    key: 'Mod-s',
    preventDefault: true,
    run() {
      onSave();
      return true;
    }
  };
}

export function editorSaveKeymap(onSave: () => void): Extension {
  return keymap.of([editorSaveKeyBinding(onSave)]);
}
```

`Mod-s` covers Ctrl+S (Windows/Linux) and Cmd+S (macOS). Also register a global
`keydown` capture listener at the page level for when the editor is not focused.

### 3.5 Gutter line selection — `cm-line-selection.ts` (verbatim)

Click line numbers to select whole lines; Ctrl/Cmd+click toggles; Shift+click ranges;
double-click on an already-anchored line number selects **and copies** the line.

```ts
import { EditorSelection, EditorState, StateEffect, StateField, type Extension } from '@codemirror/state';
import { Decoration, EditorView, lineNumbers } from '@codemirror/view';

type LineSelection = { anchor: number | null; lines: number[] };

const toggleLines = StateEffect.define<LineSelection>();
const selectedLines = StateField.define<LineSelection>({
  create: () => ({ anchor: null, lines: [] }),
  update(value, transaction) {
    for (const effect of transaction.effects) {
      if (effect.is(toggleLines)) return effect.value;
    }
    const anchor = value.anchor === null ? null : transaction.state.doc.lineAt(
      transaction.changes.mapPos(value.anchor)
    ).from;
    // Ordinary text selections and edits end the gutter selection, but keep
    // the previous clicked line as the anchor for the next Shift-click.
    if (transaction.selection || transaction.docChanged) return { anchor, lines: [] };
    return value;
  }
});

export const editorLineSelection: Extension = [
  selectedLines,
  EditorState.allowMultipleSelections.of(true),
  lineNumbers({
    domEventHandlers: {
      mousedown(view, block, event) {
        const mouse = event as MouseEvent;
        if (mouse.button !== 0) return false;
        mouse.preventDefault();
        const { state } = view;
        const clicked = state.doc.lineAt(block.from);
        const previous = state.field(selectedLines);
        // CRITICAL: The second press on the same line number must select and copy
        // the line because the ordinary click would toggle it off.
        const copyLine = mouse.detail === 2 && previous.anchor === clicked.from &&
          !mouse.ctrlKey && !mouse.metaKey && !mouse.shiftKey;
        const remove = !copyLine && previous.lines.includes(clicked.from);
        const lines = new Set(mouse.ctrlKey || mouse.metaKey || mouse.shiftKey ? previous.lines : []);

        if (mouse.shiftKey && previous.anchor !== null) {
          const anchor = state.doc.lineAt(previous.anchor).number;
          for (let number = Math.min(anchor, clicked.number); number <= Math.max(anchor, clicked.number); number++) {
            const from = state.doc.line(number).from;
            if (remove) lines.delete(from);
            else lines.add(from);
          }
        } else if (remove) {
          lines.delete(clicked.from);
        } else {
          lines.add(clicked.from);
        }

        const positions = [...lines].sort((a, b) => a - b);
        const ranges = positions.map((from) => {
          const line = state.doc.lineAt(from);
          return EditorSelection.range(from, line.number < state.doc.lines ? line.to + 1 : line.to);
        });
        const mainIndex = Math.max(0, positions.indexOf(clicked.from));
        view.dispatch({
          selection: ranges.length ? EditorSelection.create(ranges, mainIndex) : EditorSelection.cursor(clicked.from),
          effects: toggleLines.of({ anchor: clicked.from, lines: positions }),
          userEvent: 'select.pointer'
        });
        view.focus();
        if (copyLine) {
          const { from, to } = view.state.selection.main;
          const text = view.state.sliceDoc(from, to);
          void navigator.clipboard?.writeText(text).catch(() => {});
        }
        return true;
      }
    }
  }),
  // Match full-line highlights to the actual selection, including a trailing
  // empty line selected by Ctrl+A. Gutter selections also include empty lines.
  EditorView.decorations.compute([selectedLines, 'selection', 'doc'], (state) => {
    const positions = new Set(state.field(selectedLines).lines);
    for (const range of state.selection.ranges) {
      if (range.empty) continue;
      const first = state.doc.lineAt(range.from).number;
      const last = state.doc.lineAt(range.to).number;
      for (let number = first; number <= last; number++) {
        const line = state.doc.line(number);
        if (range.from <= line.from && range.to >= line.to &&
            (line.from < range.to || range.to === state.doc.length)) positions.add(line.from);
      }
    }
    return Decoration.set([...positions].sort((a, b) => a - b).map(
      (from) => Decoration.line({ class: 'cm-gutterSelectedLine' }).range(from)
    ));
  }),
  EditorView.theme({
    // Selected lines must outrank the active-line background. Ctrl+A leaves
    // the caret on the final line, which also receives cm-activeLine.
    '.cm-line.cm-gutterSelectedLine': {
      backgroundColor: 'color-mix(in oklab, var(--color-info) 28%, var(--color-base-100))'
    },
    '.cm-lineNumbers .cm-gutterElement': { cursor: 'pointer' }
  })
];
```

The `color-mix(... var(--color-info) ...)` fallbacks assume CSS variables exist; replace
with fixed hexes if the target project has no design-token variables.

### 3.6 Overview ruler — `cm-overview-ruler.ts` (verbatim, 318 L)

A self-contained extension: appends a `div.cm-fractal-overview-ruler` to `view.dom`.
Configure via `editorOverviewRuler({ enabled, markers, maxMarkers })`; markers are
`{ line: number, severity: 'green' | 'yellow' | 'red' }[]`. Viewport box tracks scroll,
drag jumps to a line, markers clamp/prioritize/dedupe by line. Copy the full file from
fractalApp `src/editor/editor-v1-0/codemirror/cm-overview-ruler-v1-1.ts` — key API:

```ts
export function editorOverviewRuler(config?: Partial<{
  enabled: boolean;
  markers: readonly EditorOverviewMarker[];
  maxMarkers: number; // default 600
}>): Extension;

export function normalizeEditorOverviewMarkers(
  markers: readonly EditorOverviewMarker[], totalLines: number, maxMarkers?: number
): { line: number; severity: 'green'|'yellow'|'red'; topPercent: number }[];
```

Note: it uses `EditorView.baseTheme` (not Svelte `<style>`), so it works in any framework.
The fake "code texture" is pure CSS `repeating-linear-gradient`s — no rendering of actual
text. To feed markers reactively, dispatch a re-config of the extension or use a
`StateEffect` pattern like §3.5's `toggleLines` (in fractalApp, the Svelte wrapper instead
renders markers in its own absolutely-positioned layer — either approach is valid).

---

## 4. Editor components (Svelte 5)

### 4.1 Main editable editor (distilled from `code-editor-v1-0.svelte`)

The production file is 554 lines; below is the distillation containing every pattern you
must keep. Omitted here (present in the original, add only if filesUP needs them):
custom context menu with line copy/cut/paste/bookmark, "copy window" bridge call, Windows
`\\?\` path stripping, and the display-scale `requestMeasure` hook.

```svelte
<script lang="ts">
  import { onDestroy, onMount } from 'svelte';
  import { Compartment, EditorState, type Extension } from '@codemirror/state';
  import { undo, redo } from '@codemirror/commands';
  import { EditorView, basicSetup, keymap } from 'codemirror';
  import { languageForPath } from '../codemirror/cm-language';
  import { editorSaveKeymap } from '../codemirror/cm-keymap';
  import { fractalEditorTheme } from '../codemirror/cm-theme';
  import { editorLineSelection } from '../codemirror/cm-line-selection';
  import { editorWordWrap } from '../state/editor-preferences';

  let {
    path = '', value = '', readonly = false, active = true,
    focusRequest = 0, focusLine = 0,
    overviewMarkers = [],
    onChange = () => {}, onSave = () => {}
  }: {
    path?: string; value?: string; readonly?: boolean; active?: boolean;
    focusRequest?: number; focusLine?: number;
    overviewMarkers?: readonly { line: number; severity: 'green'|'yellow'|'red' }[];
    onChange?: (value: string) => void; onSave?: () => void;
  } = $props();

  let host: HTMLDivElement;
  let view: EditorView | null = $state(null);
  const editable = new Compartment();
  const language = new Compartment();
  const wrapping = new Compartment();
  let lastPath = $state('');
  let lastValue = $state('');
  let applyingExternalValue = false;

  function makeExtensions(): Extension[] {
    return [
      basicSetup,
      fractalEditorTheme(),
      editorLineSelection,
      wrapping.of($editorWordWrap ? EditorView.lineWrapping : []),
      keymap.of([{
        key: 'Alt-z', preventDefault: true,
        run() { editorWordWrap.update((enabled) => !enabled); return true; }
      }]),
      editable.of([EditorState.readOnly.of(readonly), EditorView.editable.of(!readonly)]),
      editorSaveKeymap(() => onSave()),
      EditorView.updateListener.of((update) => {
        if (update.docChanged && !applyingExternalValue) {
          lastValue = update.state.doc.toString();
          onChange(update.state.doc.toString()); // see §5 for CRLF-true value
        }
      }),
      language.of(languageForPath(path))
      // editorOverviewRuler({ markers: overviewMarkers }) // or Svelte-layer markers
    ];
  }

  function mountEditor() {
    view?.destroy();
    const state = EditorState.create({ doc: value, extensions: makeExtensions() });
    view = new EditorView({ state, parent: host });
    lastPath = path; lastValue = value;
  }

  onMount(mountEditor);

  // Reveal a line on demand (e.g. "go to definition" / chat citation click).
  let lastLineRequest: number | undefined;
  $effect(() => {
    const editor = view;
    const request = focusRequest;
    const line = focusLine;
    if (!active || !editor) return;
    const frame = requestAnimationFrame(() => {
      if (!active || view !== editor || !editor.dom.isConnected || !editor.dom.getClientRects().length) return;
      if (request !== lastLineRequest && Number.isSafeInteger(line) && line > 0) {
        const at = editor.state.doc.line(Math.min(line, editor.state.doc.lines)).from;
        editor.dispatch({ selection: { anchor: at }, effects: EditorView.scrollIntoView(at, { y: 'center' }) });
        lastLineRequest = request;
        editor.focus();
        return;
      }
      // Plain activation: restore focus without losing scroll position.
      const top = editor.scrollDOM.scrollTop;
      const left = editor.scrollDOM.scrollLeft;
      editor.focus();
      editor.scrollDOM.scrollTop = top;
      editor.scrollDOM.scrollLeft = left;
    });
    return () => cancelAnimationFrame(frame);
  });

  // Word-wrap compartment follows the preference store.
  $effect(() => {
    const enabled = $editorWordWrap;
    if (!view) return;
    view.dispatch({ effects: wrapping.reconfigure(enabled ? EditorView.lineWrapping : []) });
    if (enabled) view.scrollDOM.scrollLeft = 0;
  });

  // Path / readonly changes reconfigure in place — no remount.
  $effect(() => {
    if (!view) return;
    if (path !== lastPath) {
      view.dispatch({ effects: language.reconfigure(languageForPath(path)) });
      lastPath = path;
    }
    if (readonly !== view.state.readOnly)
      view.dispatch({ effects: editable.reconfigure([EditorState.readOnly.of(readonly), EditorView.editable.of(!readonly)]) });
  });

  // External value changes (reload, AI accept): apply a minimal diff so undo,
  // selection, and scroll survive. Never swap the whole doc for same-ish content.
  $effect(() => {
    if (!view || value === lastValue) return;
    applyingExternalValue = true;
    let from = 0, suffix = 0;
    while (from < lastValue.length && from < value.length && lastValue[from] === value[from]) from++;
    while (suffix < lastValue.length - from && suffix < value.length - from &&
           lastValue[lastValue.length - 1 - suffix] === value[value.length - 1 - suffix]) suffix++;
    view.dispatch({
      changes: {
        from: view.state.toText(lastValue.slice(0, from)).length,
        to: view.state.toText(lastValue.slice(0, lastValue.length - suffix)).length,
        insert: value.slice(from, value.length - suffix)
      }
    });
    applyingExternalValue = false;
    lastValue = value;
  });

  // Remember scroll across hide/show (tab switches), re-measure on re-show.
  let wasActive = false;
  let rememberedTop = 0;
  let rememberedLeft = 0;
  $effect.pre(() => {
    if (!view) return;
    if (wasActive && !active) { rememberedTop = view.scrollDOM.scrollTop; rememberedLeft = view.scrollDOM.scrollLeft; }
    if (active && !wasActive) requestAnimationFrame(() => {
      if (view) { view.requestMeasure(); view.scrollDOM.scrollTop = rememberedTop; view.scrollDOM.scrollLeft = rememberedLeft; }
    });
    wasActive = active;
  });

  onDestroy(() => view?.destroy());

  // Imperative API used by the host (bind:this):
  export function replaceRange(from: number, to: number, insert: string, force = false): void {
    if (!view || (view.state.readOnly && !force)) return;
    view.dispatch({ changes: { from, to, insert } });
  }
  export function undoEdit(): void { if (view && !view.state.readOnly) undo(view); }
  export function redoEdit(): void { if (view && !view.state.readOnly) redo(view); }
</script>

<div class="h-full min-h-0 min-w-0 w-full overflow-hidden" bind:this={host}></div>

<style>
  :global(.cm-scroller) { min-width: 0; max-width: 100%; overflow: auto; }
</style>
```

### 4.2 Read-only viewer — `code-readonly-editor-v1-0.svelte` (verbatim)

```svelte
<script lang="ts">
  import { onDestroy, onMount } from 'svelte';
  import { EditorState } from '@codemirror/state';
  import { EditorView, basicSetup } from 'codemirror';
  import { languageForPath } from '../codemirror/cm-language';
  import { fractalEditorTheme } from '../codemirror/cm-theme';

  export let path = '';
  export let value = '';

  let host: HTMLDivElement;
  let view: EditorView | null = null;
  let lastKey = '';

  function key() { return `${path}\u0000${value}`; }

  function mountEditor() {
    view?.destroy();
    view = new EditorView({
      parent: host,
      state: EditorState.create({
        doc: value,
        extensions: [
          basicSetup,
          fractalEditorTheme(),
          EditorState.readOnly.of(true),
          EditorView.editable.of(false),
          ...languageForPath(path)
        ]
      })
    });
    lastKey = key();
  }

  onMount(mountEditor);
  $: if (view && key() !== lastKey) mountEditor();
  onDestroy(() => view?.destroy());
</script>

<div class="h-full min-h-0 w-full overflow-hidden" bind:this={host}></div>
```

(Read-only viewers intentionally remount on content change — no history to preserve.
Note this file uses Svelte 4 `export let` syntax; convert with `$props()` if targeting Svelte 5.)

### 4.3 Unified diff viewer — `code-diff-editor-v1-0.svelte` (verbatim)

```svelte
<script lang="ts">
  import { onDestroy, onMount } from 'svelte';
  import { EditorState } from '@codemirror/state';
  import { EditorView, basicSetup } from 'codemirror';
  import { unifiedMergeView } from '@codemirror/merge';
  import { languageForPath } from '../codemirror/cm-language';
  import { fractalEditorTheme } from '../codemirror/cm-theme';

  export let path = '';
  export let originalText = '';
  export let proposedText = '';

  let host: HTMLDivElement;
  let view: EditorView | null = null;
  let lastKey = '';

  function key() { return `${path}\u0000${originalText}\u0000${proposedText}`; }

  function mountDiff() {
    view?.destroy();
    view = new EditorView({
      parent: host,
      state: EditorState.create({
        doc: proposedText,
        extensions: [
          basicSetup,
          fractalEditorTheme(),
          EditorState.readOnly.of(true),
          EditorView.editable.of(false),
          unifiedMergeView({
            original: originalText,
            gutter: true,
            highlightChanges: true,
            mergeControls: false
          }),
          ...languageForPath(path)
        ]
      })
    });
    lastKey = key();
  }

  onMount(mountDiff);
  $: if (view && key() !== lastKey) mountDiff();
  onDestroy(() => view?.destroy());
</script>

<div class="h-full min-h-0 w-full overflow-hidden" bind:this={host}></div>
```

For side-by-side review, `@codemirror/merge` also exports `MergeView` (two panes); the
reference app uses `unifiedMergeView` with `mergeControls: false` for AI-proposal review
(accept/reject is handled by app logic outside the editor, gated on the buffer being clean).

---

## 5. CRLF / line-ending preservation (critical for Windows files)

CodeMirror normalizes line breaks to `\n` inside `EditorState`. Monaco preserves EOL
style per model — so a naive migration **silently rewrites CRLF files to LF on save**.
The reference integration solves it by shadowing the raw text and mapping offsets:

```ts
// Inside the editor component (condensed from code-editor-v1-0.svelte):
let rawText = untrack(() => value);                    // true text with \r\n intact
const rawVersions = new Map<string, string>();         // normalized → raw (undo support)
const mixedEndings = rawText.includes('\r\n') && /(^|[^\r])\n/.test(rawText);

// CM6 position → raw-text position (CM6 counts \r\n as one character... it does NOT —
// CM6 strips \r, so offsets shift by one per preceding CRLF):
function rawOffset(text: string, offset: number): number {
  let at = 0, count = 0;
  while (at < text.length && count < offset) {
    if (text[at] === '\r' && text[at + 1] === '\n') at++;
    at++; count++;
  }
  return at;
}

// In updateListener on docChanged (non-external):
//   map each change through rawOffset, re-insert with original EOL style,
//   keep rawVersions[doc.toString()] = raw for undo/redo round-trips, then
//   onChange(rawText) — the host saves rawText, never state.doc.toString().
```

When applying an external `value`, diff against `rawText` (not the normalized doc) and
convert inserted text with `view.state.toText(...)` length mapping exactly as in §4.1 —
the production component (`code-editor-v1-0.svelte:181-234, 304-312`) is the authoritative
implementation; port it wholesale if filesUP touches CRLF files.

---

## 6. Settings persistence + settings UI

**Persistence flow (fractalApp):** settings live in the Rust/backend layer behind
`settings_load` / `settings_save` bridge commands; `saveSettings()` sends only a *partial
patch*, never a full stale snapshot; the merged result is pushed into `syntaxSettings`.
In filesUP use whatever store exists (electron-store, localStorage, backend API) — the
only contract is: on load and on change, call `syntaxSettings.set(readSyntaxSettings(loaded))`
and the editors recolor themselves (§3.3 does the rest).

**Word wrap** is simpler: a `writable` backed by `localStorage`
(`editor-preferences-v1-0.ts`, key `fractalapp:editor-word-wrap-v1`, default `false`),
subscribed to persist on change.

**Settings dialog** (`editor-settings-dialog.svelte`) layout:
- Word wrap toggle showing the `Alt + Z` shortcut hint.
- Palette `<select>`: Dark Modern / Light Modern.
- Fieldset "custom colors": one row per token category (12): label + `<input type="color">`
  + per-row reset button (disabled unless an override exists) + "reset all".
- Effective color = `{ ...syntaxPresets[palette], ...overrides }`; reset **deletes** the
  override key so the preset supplies the color again.
- Both palettes share one override set (switching palette keeps customizations).

---

## 7. Monaco → CodeMirror concept map

| Monaco (filesUP today) | CodeMirror 6 equivalent |
|---|---|
| `monaco.editor.create(host, opts)` | `new EditorView({ parent, state: EditorState.create({ doc, extensions }) })` |
| `editor.getModel()` / `ITextModel` | `view.state.doc` (`Text`); state is immutable, recreated per transaction |
| `model.setValue(v)` | `view.dispatch({ changes })` — use the minimal-diff pattern (§4.1), never rebuild |
| `editor.updateOptions({ readOnly })` | `Compartment.reconfigure([EditorState.readOnly.of(x), EditorView.editable.of(!x)])` |
| `monaco.editor.setTheme('vs-dark')` | `EditorView.theme(..., { dark })` + `HighlightStyle.define` (§3.3) |
| Custom token color rules | `syntaxHighlighting(HighlightStyle.define([{ tag: tags.keyword, color }]))` |
| `editor.onDidChangeModelContent` | `EditorView.updateListener.of(u => u.docChanged && ...)` |
| `editor.addAction({ keybindings })` / commands | `keymap.of([{ key: 'Mod-s', run }])` |
| `editor.setSelection/revealLineInCenter` | `view.dispatch({ selection, effects: EditorView.scrollIntoView(pos, { y: 'center' }) })` |
| `editor.getModel().getLanguageId()` + language registry | `languageForPath(path)` extension per file (§3.2); swap via `Compartment` |
| `IDisposable` + `editor.dispose()` | `view.destroy()` in `onDestroy`/unmount |
| Diff: `monaco.editor.createDiffEditor` | `unifiedMergeView({ original })` or `MergeView` from `@codemirror/merge` |
| Markers/decorations (`deltaDecorations`) | `StateField` + `Decoration` + `StateEffect` (§3.5 pattern) |
| Minimap | overview ruler extension (§3.6) — cheap CSS texture, not rendered text |
| `editor.onDidChangeModelLanguage` | not needed; language is per-`Compartment`, reconfigure on path change |
| Multi-model reuse across tabs | fractalApp keeps one view per tab, hidden with `class:hidden` (§4.1 preserves scroll) |

**Bundle size:** CM6 tree-shakes to roughly an order of magnitude smaller than Monaco's
amd/vs bundle; Monaco's web-worker setup (`MonacoEnvironment.getWorker`) disappears
entirely — CM6 runs on the main thread (fine for files < a few MB; the reference app's
file-size limit is enforced before load).

---

## 8. Pitfalls — "CRITICAL for future agents" notes found in the audited code

1. **Never rebuild the view to change theme/colors/readonly/language** — always
   `Compartment.reconfigure`. Rebuilding discards undo history, selection, and scroll
   (stated in `cm-theme-v1-0.ts:72-73`).
2. **Dark Modern palette uses the same `#1a2026` for editor and gutter** — don't
   introduce a separate gutter color (`cm-theme-v1-0.ts:36`).
3. **`.svelte` files must use the Svelte parser, not HTML** — HTML mode misses
   directives/expressions (`cm-language-v1-0.ts:12-13`).
4. **External value sync must be a minimal diff** guarded by an `applyingExternalValue`
   flag, or every reload nukes undo/selection and can re-trigger `onChange` loops.
5. **CRLF files get normalized to LF by CM6** — shadow raw text (§5) or Windows files
   will be rewritten on save.
6. **The overview-ruler layer must not cover popups** — the Svelte wrapper sets
   `isolation: isolate` on the container and gives the ruler `z-index: 80`
   (`code-editor-v1-0.svelte:421-425`); the standalone extension gives the scroller
   `padding-right: 60px` so long lines don't slide under the ruler.
7. **Focus/scroll restore needs `requestAnimationFrame` + `view.requestMeasure()`**
   after a hidden tab becomes visible, or CM6 measures against stale geometry.
8. **Double-click on a selected gutter line must copy, not toggle off**
   (`cm-line-selection-v1-0.ts:35-38`).
9. **`cm-gutterSelectedLine` must outrank `cm-activeLine`** in specificity, or the
   caret line paints over Ctrl+A selections (`cm-line-selection-v1-0.ts:95-99`).
10. **Partial settings saves**: never send a full stale settings snapshot when saving one
    preference (`settings.ts:42-44`) — send the patch, apply the server-merged result.
11. **`basicSetup` already includes line numbers, history, bracket matching, autocompletion,
    fold gutter** — don't double-add them; disable via `basicSetup.resolve([])` pieces if
    filesUP wants fewer features.
12. **`Mod-s` in the editor keymap only fires when focused** — add a window-level
    `keydown` capture for `Ctrl/Cmd+S` in the host page as well (the reference app does
    both, `editor-v1-0.svelte:239`).

---

## 9. Integration checklist for filesUP

1. [ ] Install §2 dependencies; verify `pnpm why @codemirror/state` shows a single version.
2. [ ] Port §3.1–§3.4 modules (pure TS, no framework deps beyond the settings store).
3. [ ] Port §3.5 and §3.6 if gutter multi-select / overview ruler are wanted.
4. [ ] Create the main editor component (§4.1) adapted to filesUP's framework.
5. [ ] Wire settings persistence: on load → `syntaxSettings.set(readSyntaxSettings(…))`;
       on dialog change → save patch → set merged.
6. [ ] Add the settings dialog (§6): palette select + 12 color rows + wrap toggle.
7. [ ] Port the CRLF shadow if filesUP opens Windows files (§5).
8. [ ] Replace Monaco call sites using the §7 map; remove the Monaco worker bootstrap.
9. [ ] Verify per pitfall §8 — especially 4 (external sync), 5 (CRLF), 7 (focus restore).
10. [ ] Acceptance test: open a `.ts` file → colors match Dark+; switch palette live →
    no selection/undo loss; toggle Alt+Z persists across restart; Ctrl+S saves; hidden tab
    round-trip keeps scroll + caret; CRLF file saves with CRLF intact; diff view renders
    `original` vs `proposed` with gutter marks.

*End of prompt.*
