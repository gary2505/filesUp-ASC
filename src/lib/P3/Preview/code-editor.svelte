<!-- 🔍 SEARCH: "code editor" | "CodeMirror" - P3 code file preview editor (replaced monaco-editor.svelte)
     UI → CoreBridge → Rust note: this component is pure presentation; it receives already-loaded
     text and never touches the file system.
-->
<script lang="ts">
	import { onDestroy, onMount } from 'svelte';
	import { Compartment, EditorState, type Extension } from '@codemirror/state';
	import { highlightActiveLineGutter, keymap, lineNumbers } from '@codemirror/view';
	import { EditorView, basicSetup } from 'codemirror';
	import { previewSettings } from '$lib/features/settings/settings-preview';
	import { showWarningPreviewEditorFailed } from '$lib/features/ui/warning-modals';
	import { languageForExtension } from './codemirror/cm-language';
	import { editorSaveKeymap } from './codemirror/cm-keymap';
	import { editorLineSelection } from './codemirror/cm-line-selection';
	import { codeEditorTheme } from './codemirror/cm-theme';
	import { cmSearch } from './codemirror/cm-search';
	import CmFindWidget from './codemirror/cm-find-widget.svelte';
	import { get } from 'svelte/store';

	// API surface exported by cm-find-widget.svelte via bind:this.
	interface FindWidgetApi {
		isOpen(): boolean;
		openFind(withReplace?: boolean): void;
		close(): void;
		next(): void;
		prev(): void;
		onEditorUpdate(update: { docChanged: boolean; selectionSet: boolean }): void;
	}

	let {
		content = '',
		readOnly = true,
		fileExtension = '',
		onChange = () => {},
		onSave = () => {},
		onFindOpenChange = () => {},
		findAnchorEl = null,
		lean = false,
		lineNumberOffset = 0,
		fontSize = 13
	}: {
		content?: string;
		readOnly?: boolean;
		fileExtension?: string;
		onChange?: (value: string) => void;
		onSave?: () => void;
		/** Forwards the find widget's open/close so the toolbar toggle can show state. */
		onFindOpenChange?: (open: boolean) => void;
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
	let lastExtension = '';
	let lastValue = '';
	let applyingExternalValue = false;
	let lastFontSize = Number.NaN;

	// '&.cm-editor' (0,2,0) out-ranks cm-theme's equal-value 13px on plain '&' (0,1,0)
	// regardless of style mounting order — a plain '&' theme does NOT override it
	// (verified empirically; extension order is not a precedence guarantee).
	const fontSizeTheme = (px: number) =>
		EditorView.theme({ '&.cm-editor': { fontSize: `${px}px` } }, { dark: false });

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
				language.of(languageForExtension(fileExtension))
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
					onChange(lastValue);
				}
			}),
			language.of(languageForExtension(fileExtension))
		];
	}

	onMount(() => {
		// Fresh editor → widget starts closed; clear any stale toolbar toggle state.
		onFindOpenChange?.(false);
		try {
			if (!host) return;
			view = new EditorView({
				parent: host,
				state: EditorState.create({ doc: content, extensions: makeExtensions() })
			});
			lastExtension = fileExtension;
			lastValue = content;
			lastFontSize = fontSize;
		} catch (error) {
			console.warn('Failed to load code editor:', error);
			showWarningPreviewEditorFailed(error);
			// Plain textarea fallback so the file stays readable.
			const textarea = document.createElement('textarea');
			textarea.value = content;
			textarea.readOnly = readOnly;
			textarea.style.fontSize = `${fontSize}px`;
			textarea.className =
				'w-full h-full bg-base-200 text-base-content font-mono text-sm p-4 border-none outline-none resize-none';
			host.appendChild(textarea);
		}
	});

	onDestroy(() => {
		view?.destroy();
		view = null;
	});

	// Preview toolbar "Find" button entry point — same popup the Mod-f keymap opens.
	export function openFindWidget(withReplace = false): void {
		findWidget?.openFind(withReplace);
	}

	// Move DOM focus into the editor (caret) — used when a file opened from
	// another panel should own the keyboard (P2 Recent → P3 preview).
	export function focusEditor(): void {
		view?.focus();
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

	// Extension / readonly changes reconfigure in place — no remount, no rebuild.
	$effect(() => {
		const v = view;
		if (!v) return;
		if (fileExtension !== lastExtension) {
			v.dispatch({ effects: language.reconfigure(languageForExtension(fileExtension)) });
			lastExtension = fileExtension;
		}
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

<div bind:this={host} class="relative w-full h-full min-h-[200px]" style="height: 100%;">
	{#if !lean}
		<CmFindWidget bind:this={findWidget} {view} {readOnly} onOpenChange={onFindOpenChange} anchorEl={findAnchorEl} />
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
