<!-- 🔍 SEARCH: "code editor" | "CodeMirror" - P3 code file preview editor (replaced monaco-editor.svelte)
     UI → CoreBridge → Rust note: this component is pure presentation; it receives already-loaded
     text and never touches the file system.
-->
<script lang="ts">
	import { defaultFontPx, fontDefaults, fontFamily } from '$lib/office-v1-2/font-defaults';
	import { onDestroy, onMount } from 'svelte';
	import { Compartment, EditorState, type Extension } from '@codemirror/state';
	import { highlightActiveLineGutter, keymap, lineNumbers, type ViewUpdate } from '@codemirror/view';
	import { EditorView, basicSetup } from 'codemirror';
	import { previewSettings } from '$lib/features/settings/settings-preview';
	import { showWarningPreviewEditorFailed } from '$lib/features/ui/warning-modals';
	import { panelVisibilityActions } from '$lib/stores/panelVisibility.store';
	import { configureEditorLanguage } from './codemirror/cm-language';
	import { editorSaveKeymap } from './codemirror/cm-keymap';
	import { editorLineSelection } from './codemirror/cm-line-selection';
	import { codeEditorTheme } from './codemirror/cm-theme';
	import { cmSearch } from './codemirror/cm-search';
	import type { MatchMode } from './codemirror/cm-match-mode';
	import CmFindWidget from './codemirror/cm-find-widget.svelte';
	import { get } from 'svelte/store';

	// API surface exported by cm-find-widget.svelte via bind:this.
	interface FindWidgetApi {
		isOpen(): boolean;
		openFind(withReplace?: boolean): void;
		close(): void;
		next(): void;
		prev(): void;
		onEditorUpdate(update: ViewUpdate): void;
		seedReplace(q: { search: string; replace: string; caseSensitive: boolean; wholeWord: boolean; regexp: boolean }): void;
		runReplaceAllNow(): number;
		undoReplaceAllNow(): void;
		canUndoReplace(): boolean;
	}

	let {
		content = '',
		readOnly = true,
		fileExtension = '',
		onChange = () => {},
		onSave = () => {},
		onFindOpenChange = () => {},
		/** Cursor line reports for the sections rail's active-tile highlight. */
		onCursorLineChange = () => {},
		onVisibleLineChange,
		findAnchorEl = null,
		lean = false,
		lineNumberOffset = 0,
		fontSize = defaultFontPx
	}: {
		content?: string;
		readOnly?: boolean;
		fileExtension?: string;
		onChange?: (value: string, boundary: boolean) => void;
		onSave?: () => void;
		/** Forwards the find widget's open/close so the toolbar toggle can show state. */
		onFindOpenChange?: (open: boolean) => void;
		/** 1-based caret line reports (selection moves) — sections rail highlight. */
		onCursorLineChange?: (line: number) => void;
		onVisibleLineChange?: (line: number) => void;
		/** Initial-placement anchor for the find widget — the preview root (docks on its navbar). */
		findAnchorEl?: HTMLElement | null;
		/** 🔍 SEARCH: "lean page editor" - read-only CodeMirror for pagination (ruler + page
		 *  slices): no basicSetup interactive extras (history/autocomplete/closeBrackets),
		 *  always word-wrapped (pagination math depends on the fixed content column). */
		lean?: boolean;
		/** 0-based offset added to line numbers — page slices keep global numbering. */
		lineNumberOffset?: number;
		/** Editor font size in px (cm-theme base is 13). Doc-view zoom drives this in
		 *  Normal view (font-size zoom) and Source layout — paginated views scale instead. */
		fontSize?: number;
	} = $props();

	let host: HTMLDivElement;
	let view = $state<EditorView | null>(null);
	// Imperative widget handle (bind:this), never rendered — $state so the
	// compiler accepts the bind:this write (non_reactive_update).
	let findWidget: FindWidgetApi | null = $state(null);
	const editable = new Compartment();
	const language = new Compartment();
	const wrapping = new Compartment();
	const fontTheme = new Compartment();
	// Plain lets on purpose: previous-value memory only, never rendered (best-practice rule 5).
	let lastValue = '';
	let applyingExternalValue = false;
	let lastFontSize = Number.NaN;
	let pendingFocus = false;

	// Find popup ↔ P1 panel: auto-hide P1 while the popup is open, restore on close. A user
	// toggle during search wins (store keeps their layout, no auto-restore). Single wiring
	// point for every entry path (Ctrl+F / F3 / toolbar / Esc) and every non-lean host.
	function handleFindOpenChange(open: boolean): void {
		onFindOpenChange?.(open);
		if (open) panelVisibilityActions.autoHideForSearch();
		else panelVisibilityActions.restoreAfterSearch();
	}

	// '&.cm-editor' (0,2,0) out-ranks cm-theme's equal-value 13px on plain '&' (0,1,0)
	// regardless of style mounting order — a plain '&' theme does NOT override it
	// (verified empirically; extension order is not a precedence guarantee).
	const editorFont = { fontFamily: fontFamily('text'), fontWeight: String(fontDefaults.weight) };
	const fontSizeTheme = (px: number) =>
		EditorView.theme({
			'&.cm-editor': { fontSize: `${px}px` },
			'.cm-scroller': editorFont
		}, { dark: false });

	function makeExtensions(): Extension[] {
		if (lean) {
			return [
				// Own lineNumbers() BEFORE anything else — lean never includes basicSetup,
				// so there is exactly one number gutter and it can apply the page offset.
				lineNumbers({ formatNumber: (n) => String(n + lineNumberOffset) }),
				highlightActiveLineGutter(),
				codeEditorTheme(),
				fontTheme.of(fontSizeTheme(fontSize)),
				editorLineSelection,
				EditorView.lineWrapping,
				editable.of([EditorState.readOnly.of(readOnly), EditorView.editable.of(!readOnly)]),
				language.of([])
			];
		}
		return [
			// Must precede basicSetup: shadows its searchKeymap so Mod-f opens the custom
			// find widget (cm-find-widget.svelte) instead of the stock bottom panel.
			keymap.of([
				{
					key: 'Mod-f',
					preventDefault: true,
					run() {
						findWidget?.openFind(false);
						return true;
					}
				},
				{
					key: 'Mod-h',
					preventDefault: true,
					run() {
						findWidget?.openFind(true);
						return true;
					}
				},
				{
					key: 'F3',
					preventDefault: true,
					shift: () => {
						findWidget?.prev();
						return true;
					},
					run() {
						if (findWidget?.isOpen()) findWidget.next();
						else findWidget?.openFind(false);
						return true;
					}
				},
				{
					key: 'Escape',
					run() {
						if (findWidget?.isOpen()) {
							findWidget.close();
							return true;
						}
						return false;
					}
				}
			]),
			basicSetup,
			// Headless search state + query-driven match highlighting (see cm-search.ts);
			// the update listener keeps the widget's match count fresh.
			cmSearch((update) => findWidget?.onEditorUpdate(update)),
			codeEditorTheme(),
			// Must be present at mount: CM6's reconfigure only swaps content at existing
			// CompartmentInstance sites (@codemirror/state flatten) — without this entry
			// the zoom-driven fontTheme.reconfigure() is a silent no-op.
			fontTheme.of(fontSizeTheme(fontSize)),
			editorLineSelection,
			// Word wrap preference lives in previewSettings.code.wordWrap (Alt+Z toggles it).
			wrapping.of(get(previewSettings).code.wordWrap ? EditorView.lineWrapping : []),
			keymap.of([
				{
					key: 'Alt-z',
					preventDefault: true,
					run() {
						previewSettings.update((s) => ({
							...s,
							code: { ...s.code, wordWrap: !s.code.wordWrap }
						}));
						return true;
					}
				}
			]),
			editable.of([EditorState.readOnly.of(readOnly), EditorView.editable.of(!readOnly)]),
			editorSaveKeymap(() => onSave()),
			EditorView.updateListener.of((update) => {
				if (update.docChanged && !applyingExternalValue) {
					lastValue = update.state.doc.toString();
					// LF-normalized: CM6 stores \n internally. The P3 preview is read-only and
					// never writes text back, so no CRLF raw-shadow mapping is needed here.
					let boundary = false;
					update.changes.iterChanges((_from, _to, _start, _end, inserted) => {
						boundary = /[\s\p{P}]$/u.test(inserted.toString());
					});
					onChange(lastValue, boundary);
				}
				if (update.selectionSet || update.docChanged) {
					// 🔍 SEARCH: "sections panel active line" - caret line → rail's active tile.
					onCursorLineChange(update.state.doc.lineAt(update.state.selection.main.head).number);
				}
			}),
			language.of([])
		];
	}

	function reportVisibleLine() {
		onVisibleLineChange?.(firstVisibleLine());
	}

	onMount(() => {
		// Fresh editor → widget starts closed; clear any stale toolbar toggle state.
		handleFindOpenChange(false);
		try {
			if (!host) return;
			view = new EditorView({
				parent: host,
				state: EditorState.create({ doc: content, extensions: makeExtensions() })
			});
			view.scrollDOM.addEventListener('scroll', reportVisibleLine);
			lastValue = content;
			lastFontSize = fontSize;
			if (pendingFocus) {
				pendingFocus = false;
				view.focus();
			}
			if (pendingMatch) {
				const m = pendingMatch;
				pendingMatch = null;
				applyReveal(view, m.line, m.col, m.length);
			}
		} catch (error) {
			console.warn('Failed to load code editor:', error);
			showWarningPreviewEditorFailed(error);
			// Plain textarea fallback so the file stays readable.
			const textarea = document.createElement('textarea');
			textarea.value = content;
			textarea.readOnly = readOnly;
			textarea.style.fontSize = `${fontSize}px`;
			Object.assign(textarea.style, editorFont);
			textarea.className =
				'w-full h-full bg-base-200 text-base-content font-mono text-sm p-4 border-none outline-none resize-none';
			host.appendChild(textarea);
		}
	});

	onDestroy(() => {
		view?.scrollDOM.removeEventListener('scroll', reportVisibleLine);
		view?.destroy();
		view = null;
	});

	// Preview toolbar "Find" button entry point — same popup the Mod-f keymap opens.
	export function openFindWidget(withReplace = false): boolean {
		if (!view || !findWidget) return false;
		findWidget.openFind(withReplace);
		return true;
	}

	// 🔍 SEARCH: "global search replace bridge" - global-search-v2 per-file replace:
	// seed the widget's replace session and run/undo its replace-all (preserve-case,
	// replaced-range memory and the atomic Undo All stay inside cm-find-widget.svelte).
	// CRITICAL: flip the `readOnly` prop first and await a tick so the editable
	// compartment and the widget's replace row are active before seedReplace.
	export function seedReplace(q: {
		search: string;
		replace: string;
		caseSensitive: boolean;
		wholeWord: boolean;
		regexp: boolean;
		preserveCase?: boolean;
		matchMode?: MatchMode;
	}): void {
		findWidget?.seedReplace(q);
	}

	export function runReplaceAllNow(): number {
		return findWidget?.runReplaceAllNow() ?? 0;
	}

	export function undoReplaceAllNow(): void {
		findWidget?.undoReplaceAllNow();
	}

	export function canUndoReplace(): boolean {
		return findWidget?.canUndoReplace() ?? false;
	}

	// Move DOM focus into the editor (caret) — used when a file opened from
	// another panel should own the keyboard (P2 Recent/Tree → P3 preview).
	export function focusEditor(): void {
		if (view) view.focus();
		else pendingFocus = true;
	}

	export function viewPosition() {
		if (!view) return undefined;
		const { anchor, head } = view.state.selection.main;
		return { anchor, head, left: view.scrollDOM.scrollLeft, top: view.scrollDOM.scrollTop };
	}

	export function restorePosition(position: NonNullable<ReturnType<typeof viewPosition>>): void {
		if (!view) return;
		const limit = view.state.doc.length;
		view.dispatch({ selection: { anchor: Math.min(limit, position.anchor), head: Math.min(limit, position.head) } });
		view.scrollDOM.scrollTo(position.left, position.top);
	}

	// Toolbar toggle behavior: lit button closes, dark button opens.
	export function toggleFindWidget(): void {
		const w = findWidget;
		if (!w) return;
		if (w.isOpen()) w.close();
		else w.openFind(false);
	}

	// 🔍 SEARCH: "position preservation" - scroll bridge between the editable editor /
	// preview Normal view and the paginated Single/Two Page views (doc-pages.svelte).
	export function firstVisibleLine(): number {
		const v = view;
		if (!v) return 1;
		const block = v.lineBlockAtHeight(v.scrollDOM.scrollTop + 1);
		return v.state.doc.lineAt(block.from).number;
	}

	export function scrollToLine(line: number): void {
		const v = view;
		if (!v) return;
		const clamped = Math.max(1, Math.min(line, v.state.doc.lines));
		v.dispatch({
			effects: EditorView.scrollIntoView(v.state.doc.line(clamped).from, { y: 'start' })
		});
	}

	// 🔍 SEARCH: "sections panel edit bridge" - line-range edits from the sections rail
	// (sections-panel.svelte). One dispatch per action → one undo step; the updateListener
	// fires onChange so the dirty-dot flow runs. deleteLineRange consumes the removed
	// lines' trailing newline (or the newline before them when the range ends the
	// document) so the neighbouring lines join without an empty line left behind.
	export function deleteLineRange(fromLine: number, toLineInclusive: number): void {
		const v = view;
		if (!v) return;
		const doc = v.state.doc;
		const a = Math.max(1, Math.min(fromLine, doc.lines));
		const b = Math.max(a, Math.min(toLineInclusive, doc.lines));
		let from = doc.line(a).from;
		let to = doc.line(b).to;
		if (b < doc.lines) to = doc.line(b + 1).from;
		else if (a > 1) from = doc.line(a - 1).to;
		v.dispatch({ changes: { from, to, insert: '' } });
	}

	// Insert `text` (WITHOUT a leading newline) after the end of `afterLine`
	// (0 = before the first line; the text then gets the trailing newline).
	// One transaction → single undo step.
	export function insertLinesAfter(afterLine: number, text: string): void {
		const v = view;
		if (!v) return;
		const doc = v.state.doc;
		if (afterLine <= 0) {
			v.dispatch({ changes: { from: 0, to: 0, insert: text + '\n' } });
			return;
		}
		const at = doc.line(Math.min(afterLine, doc.lines)).to;
		v.dispatch({ changes: { from: at, to: at, insert: '\n' + text } });
	}

	// 🔍 SEARCH: "global search reveal" - global-search-v1 selects an in-file match:
	// select the range and scroll to it so a following openFindWidget() seeds the
	// find query from that selection (VS Code parity), keeping in-file Find in CM.
	let pendingMatch: { line: number; col: number; length: number } | null = null;
	export function revealMatch(line: number, col: number, length: number): void {
		const v = view;
		if (!v) {
			pendingMatch = { line, col, length };
			return;
		}
		applyReveal(v, line, col, length);
	}

	function applyReveal(v: EditorView, line: number, col: number, length: number): void {
		const doc = v.state.doc;
		const lineObj = doc.line(Math.max(1, Math.min(line, doc.lines)));
		const from = lineObj.from + Math.max(0, Math.min(col, lineObj.length));
		const to = Math.min(from + Math.max(0, length), lineObj.to);
		v.dispatch({
			selection: { anchor: from, head: to },
			effects: EditorView.scrollIntoView(from, { y: 'center' })
		});
	}

	// Per-logical-line rendered heights (wrapped lines included), measured by the hidden
	// pagination ruler. Forces full-doc layout — call once per (content, width) change.
	export function measureLineHeights(): number[] {
		const v = view;
		if (!v) return [];
		const heights: number[] = [];
		const doc = v.state.doc;
		for (let i = 1; i <= doc.lines; i++) heights.push(v.lineBlockAt(doc.line(i).from).height);
		return heights;
	}

	// Word-wrap compartment follows the persisted preference — EXCEPT lean editors:
	// page slices and the pagination ruler must always wrap, otherwise page math
	// (fixed content column, per-line wrapped heights) breaks.
	$effect(() => {
		if (lean) return;
		const enabled = $previewSettings.code.wordWrap;
		const v = view;
		if (!v) return;
		v.dispatch({ effects: wrapping.reconfigure(enabled ? EditorView.lineWrapping : []) });
		if (enabled) v.scrollDOM.scrollLeft = 0;
	});

	$effect(() => {
		if (view) return configureEditorLanguage(view, language, fileExtension);
	});

	// Readonly changes reconfigure in place.
	$effect(() => {
		const v = view;
		if (!v) return;
		if (readOnly !== v.state.readOnly)
			v.dispatch({
				effects: editable.reconfigure([
					EditorState.readOnly.of(readOnly),
					EditorView.editable.of(!readOnly)
				])
			});
	});

	// Doc-view zoom → font size (Normal view / Source layout): reconfigure in place so
	// undo, selection and scroll survive. Number.NaN guard skips the mount pass.
	$effect(() => {
		const v = view;
		if (!v || fontSize === lastFontSize) return;
		v.dispatch({ effects: fontTheme.reconfigure(fontSizeTheme(fontSize)) });
		lastFontSize = fontSize;
	});

	// External value changes (new file loaded into the same mounted branch): apply a
	// minimal diff so undo, selection, and scroll survive.
	// CRITICAL for next agent:
	// 1) Guard with applyingExternalValue or every reload re-triggers onChange loops.
	// 2) Never swap the whole doc via remount — rebuilds discard editor state.
	$effect(() => {
		const v = view;
		const value = content;
		if (!v || value === lastValue) return;
		applyingExternalValue = true;
		let from = 0,
			suffix = 0;
		while (from < lastValue.length && from < value.length && lastValue[from] === value[from]) from++;
		while (
			suffix < lastValue.length - from &&
			suffix < value.length - from &&
			lastValue[lastValue.length - 1 - suffix] === value[value.length - 1 - suffix]
		)
			suffix++;
		const oldFrom = v.state.toText(lastValue.slice(0, from)).length;
		const oldTo = v.state.toText(lastValue.slice(0, lastValue.length - suffix)).length;
		v.dispatch({ changes: { from: oldFrom, to: oldTo, insert: value.slice(from, value.length - suffix) } });
		// Completely different file loaded: reset caret/scroll instead of keeping the
		// previous file's viewport.
		const changed = (oldTo - oldFrom) + (value.length - from - suffix);
		if (changed > Math.max(lastValue.length, value.length) / 2) {
			v.dispatch({ selection: { anchor: 0 } });
			v.scrollDOM.scrollTop = 0;
			v.scrollDOM.scrollLeft = 0;
		}
		applyingExternalValue = false;
		lastValue = value;
	});
</script>

<div bind:this={host} data-file-find-editor={!lean && view ? '' : undefined}
	class="relative w-full h-full min-h-[200px]" style="height: 100%;">
	{#if !lean}
		<CmFindWidget bind:this={findWidget} {view} {readOnly} onOpenChange={handleFindOpenChange} anchorEl={findAnchorEl} />
	{/if}
</div>

<style>
	/* Keep the scroller inside the preview panel width (long lines scroll, never overflow). */
	:global(.cm-scroller) {
		min-width: 0;
		max-width: 100%;
		overflow: auto;
	}
</style>
