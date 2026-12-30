<!-- src/lib/compare-v1/panel.svelte
     One file of the comparison: a CodeMirror editor with the changed lines marked,
     word-level highlights, an arrow on every difference and the file's own actions.
     Reuses the P3 editor's language map and theme (cm-language.ts, cm-theme.ts). It is not
     P3-preview.svelte and never touches the P3 store.
     SEARCH: "file compare pane" -->
<script module lang="ts">
	import { RangeSet, StateEffect, StateField, type RangeValue, type StateEffectType } from '@codemirror/state';
	import { Decoration, GutterMarker, type DecorationSet } from '@codemirror/view';

	/** The diff text marks, gutter arrows, and independently updated current difference. */
	const setMarks = StateEffect.define<DecorationSet>();
	const setActive = StateEffect.define<DecorationSet>();
	const setArrows = StateEffect.define<RangeSet<GutterMarker>>();
	const setCopied = StateEffect.define<DecorationSet>();
	const setChecks = StateEffect.define<RangeSet<GutterMarker>>();

	function rangeField<T extends RangeValue>(effect: StateEffectType<RangeSet<T>>): StateField<RangeSet<T>> {
		return StateField.define<RangeSet<T>>({
			create: () => RangeSet.empty,
			update(value, transaction) {
				for (const change of transaction.effects) {
					if (change.is(effect)) return change.value;
				}
				// The marks address lines of one text and go with it. Kept over a replaced
				// document they point past its end and CodeMirror throws on the next update
				// ("Position N is out of range for changeset of length 0").
				return transaction.docChanged ? RangeSet.empty : value;
			}
		});
	}

	const marksField = rangeField(setMarks);
	const activeField = rangeField(setActive);
	const arrowsField = rangeField(setArrows);
	const copiedField = rangeField(setCopied);
	const checksField = rangeField(setChecks);

	import type { CopiedBlock } from './store.svelte';

	class CopyCheck extends GutterMarker {
		readonly fading: boolean;
		readonly block: CopiedBlock;
		readonly label: string;

		readonly undo: (block: CopiedBlock) => void;

		constructor(fading: boolean, block: CopiedBlock, label: string, undo: (block: CopiedBlock) => void) {
			super();
			this.undo = undo;
			this.fading = fading;
			this.block = block;
			this.label = label;
		}

		eq(other: CopyCheck): boolean {
			return this.fading === other.fading && this.block === other.block && this.label === other.label && this.undo === other.undo;
		}

		toDOM(): HTMLElement {
			const check = document.createElement('button');
			check.type = 'button';
			check.className = this.fading ? 'fc-copy-check fc-copy-fading' : 'fc-copy-check';
			check.title = this.label;
			check.setAttribute('aria-label', this.label);
			check.textContent = '↶';
			check.onclick = () => this.undo(this.block);
			return check;
		}
	}
</script>

<script lang="ts">
	import { untrack } from 'svelte';
	import { Compartment, EditorSelection, EditorState, Text, type Range } from '@codemirror/state';
	import {
		EditorView,
		drawSelection,
		gutter,
		highlightSpecialChars,
		keymap,
		lineNumbers
	} from '@codemirror/view';
	import { search, searchKeymap } from '@codemirror/search';
	import { _, tFallback as uiText } from '$lib/features/languages/i18n';
	import { codeEditorTheme } from '$lib/P3/Preview/codemirror/cm-theme';
	import { configureEditorLanguage } from '$lib/P3/Preview/codemirror/cm-language';
	import FolderIcon from '$lib/ui/icons/folder.svelte';
	import RefreshIcon from '$lib/ui/icons/refresh.svelte';
	import XIcon from '$lib/ui/icons/x.svelte';
	import IconButton from '$lib/ui/tpl/icon-btn.svelte';
	import Minimap from './minimap.svelte';
	import TextEditor from './text-editor.svelte';
	import DocumentPane from './document-pane.svelte';
	import { visibleTextRanges } from './selection';
	import { pickCompareFile } from './service';
	import { useComparison } from './store.svelte';
	import type { CopiedLines, DiffHunk, Side, SideState } from './types';
	import type { SideLayout } from './utils';
	import { extensionOf, fileNameOf, parentOf } from './utils';

	const fileCompare = useComparison();
	const undoBlock = (block: CopiedBlock) => fileCompare.undoBlock(block);

	interface Props {
		side: Side;
		/** The file shown here. Not called `state`: that name collides with the `$state` rune. */
		file: SideState;
		layout: SideLayout;
		hunks: DiffHunk[];
		/** Index of the current difference, -1 when there is none. */
		current: number;
		/** Reports the editor's scroll position so the other file can follow it. */
		onscrolltop: (top: number) => void;
		onscrollleft?: (left: number) => void;
		onselectgap: (index: number) => void;
	}

	let { side, file, layout, hunks, current, onscrolltop, onscrollleft, onselectgap }: Props = $props();

	/** The arrow at the first line of a difference: it copies the block to the other file. */
	class BlockArrow extends GutterMarker {
		readonly index: number;
		readonly target: Side;
		readonly label: string;

		constructor(index: number, target: Side, label: string) {
			super();
			this.index = index;
			this.target = target;
			this.label = label;
		}

		eq(other: BlockArrow): boolean {
			return (
				other.index === this.index && other.target === this.target && other.label === this.label
			);
		}

		toDOM(editor: EditorView): HTMLElement {
			const button = document.createElement('button');
			button.type = 'button';
			button.className = 'fc-block-arrow';
			button.title = this.label;
			button.setAttribute('aria-label', this.label);
			button.textContent = this.target === 'right' ? '→' : '←';
			button.addEventListener('click', () => {
				editor.focus();
				fileCompare.apply(this.index, this.target);
			});
			return button;
		}
	}

	const LINE_CLASS = {
		add: 'fc-line-add',
		del: 'fc-line-del',
		chg: 'fc-line-chg',
		gap: 'fc-line-gap'
	} as const;

	// The latest layout, for callbacks CodeMirror keeps from the moment the editor is built.
	let latestLayout: SideLayout = untrack(() => layout);
	let latestPath = '';
	let latestContent = '';
	let syncedTop: number | undefined;
	let lastLeft = 0;
	const language = new Compartment();
	const access = new Compartment();
	let caret: number | undefined;
	let host = $state<HTMLDivElement | null>(null);
	let editHost = $state<HTMLDivElement | null>(null);
	// Never rendered. It is $state so that the effects below wait for the editor to exist.
	let view = $state<EditorView | null>(null);
	/** The part of the file that is on screen, as fractions of its height. */
	let viewport = $state({ top: 0, height: 1 });

	let documentPane = $state<DocumentPane>();
	let officeDocument = $derived(fileCompare.document(file));
	let preview = $derived(fileCompare.mode === 'preview');
	let dirty = $derived(fileCompare.isDirty(side));
	let editing = $derived(!officeDocument && !!file.position?.editing && file.loaded && !fileCompare.readOnlyDocument);
	let focusEditor = $state(false);
	let name = $derived(fileNameOf(file.path));
	let folder = $derived(parentOf(file.path));
	let fileExtension = $derived(extensionOf(file.path));
	/** What the pane says above the text: why this file cannot be compared, or that it loads. */
	let notice = $derived.by(() => {
		const { error, status } = fileCompare;
		if (error && (!error.side || error.side === side))
			return { kind: 'error', text: $_('errors.diff.' + error.code) };
		if (file.loaded) return null;
		if (status === 'loading' || status === 'comparing')
			return { kind: 'info', text: $_('diff.status.loading') };
		if (status === 'idle') return { kind: 'info', text: $_('diff.status.oneMore') };
		return null;
	});

	function isPlainClick(event: MouseEvent): boolean {
		return event.button === 0 && event.detail === 1 &&
			!event.shiftKey && !event.ctrlKey && !event.metaKey && !event.altKey;
	}

	function clickedRow(event: MouseEvent, editor: EditorView): number {
		const line = event.target instanceof Element ? event.target.closest('.cm-line') : null;
		return line ? editor.state.doc.lineAt(editor.posAtDOM(line)).number - 1 : -1;
	}

	function selectRow(row: number): boolean {
		const index = latestLayout.hunkOf[row] ?? -1;
		if (index < 0 || fileCompare.status !== 'ready') return false;
		fileCompare.goTo(index);
		if (!selectBlock(index)) onselectgap(index);
		return true;
	}

	$effect(() => {
		if (!host) return;
		const mounted = new EditorView({
			parent: host,
			state: EditorState.create({
				doc: '',
				extensions: [
					lineNumbers({
						formatNumber: (n: number) => {
							const real = latestLayout.origin[n - 1] ?? -1;
							return real >= 0 ? String(real + 1) : '';
						},
						domEventHandlers: {
							click(editor, line, event) {
								if (!(event instanceof MouseEvent) || !isPlainClick(event)) return false;
								const selected = selectRow(editor.state.doc.lineAt(line.from).number - 1);
								if (selected) editor.focus();
								return selected;
							}
						}
					}),
					gutter({
						class: 'fc-block-gutter',
						markers: (editor) => [editor.state.field(checksField), editor.state.field(arrowsField)]
					}),
					highlightSpecialChars(),
					drawSelection(),
					access.of(EditorState.readOnly.of(true)),
					EditorView.contentAttributes.of({ 'data-compare-editor': '' }),
					search({ top: true }),
					keymap.of(searchKeymap),
					codeEditorTheme(),
					language.of([]),
					EditorView.decorations.from(marksField),
					EditorView.decorations.from(activeField),
					EditorView.decorations.from(copiedField),
					EditorView.updateListener.of((update) => {
						untrack(() => {
							const restored = update.transactions.some((tr) => tr.isUserEvent('select.compare-layout'));
							if (update.docChanged && !restored) {
								if (!update.transactions.some((tr) => tr.isUserEvent('compare-layout'))) {
									applyEdit(update.startState.doc, update.changes);
								}
								fileCompare.clearSelection(side);
								return;
							}
							if (!update.selectionSet || !update.transactions.some((tr) => tr.isUserEvent('select'))) return;
							const { main } = update.state.selection;
							if (main.empty) {
								fileCompare.clearSelection();
								return;
							}
							const start = update.state.doc.lineAt(main.from);
							const end = update.state.doc.lineAt(main.to);
							const ranges = visibleTextRanges(
								latestLayout,
								{ row: start.number - 1, column: main.from - start.from },
								{ row: end.number - 1, column: main.to - end.from }
							);
							if (!ranges.length) {
								fileCompare.clearSelection();
								return;
							}
							fileCompare.selection = { side, layout: latestLayout, ranges };
						});
					}),
					EditorView.domEventHandlers({
						scroll(_event, v) {
							const height = Math.max(1, v.scrollDOM.scrollHeight);
							const top = v.scrollDOM.scrollTop;
							if (!file.position?.editing) {
								fileCompare.recordPosition(file, {
									...file.position, top, left: v.scrollDOM.scrollLeft, editing: false
								});
							}
							viewport = {
								top: top / Math.max(1, height - v.scrollDOM.clientHeight),
								height: v.scrollDOM.clientHeight / height
							};
							const mirrored = syncedTop === top;
							syncedTop = undefined;
							if (!mirrored) onscrolltop(top);
							if (v.scrollDOM.scrollLeft !== lastLeft) {
								lastLeft = v.scrollDOM.scrollLeft;
								onscrollleft?.(lastLeft);
							}
							return false;
						},
						mousedown(event, v) {
							if (!isPlainClick(event)) return false;
							const row = clickedRow(event, v);
							if (latestLayout.kinds[row] === 'collapsed') {
								const block = latestLayout.collapsed.find((entry) => entry.row === row);
								if (block) fileCompare.expand(block.id);
								return true;
							}
							// Let a drag inside the current highlight start a fresh text selection.
							const { main } = v.state.selection;
							if (!main.empty) v.dispatch({ selection: { anchor: main.head } });
							return false;
						},
						click(event, v) {
							// A drag or a modified click keeps CodeMirror's text selection.
							if (!isPlainClick(event) || !v.state.selection.main.empty) return false;
							if (latestLayout.kinds[clickedRow(event, v)] === 'gap' && selectRow(clickedRow(event, v))) return true;
							fileCompare.clearSelection();
							return false;
						}
					}),
					marksField,
					activeField,
					arrowsField,
					copiedField,
					checksField
				]
			})
		});
		// Only the host controls the editor's lifetime. The other effects observe view.
		view = mounted;
		const position = untrack(() => file.position);
		const frame = requestAnimationFrame(() => {
			mounted.scrollDOM.scrollTop = position?.top ?? 0;
			mounted.scrollDOM.scrollLeft = position?.left ?? 0;
		});
		return () => {
			cancelAnimationFrame(frame);
			fileCompare.clearSelection(side);
			mounted.destroy();
			view = null;
		};
	});

	$effect(() => {
		if (!view) return;
		const writable = !officeDocument && fileCompare.loaded && !fileCompare.readOnlyDocument && !fileCompare.saving && !fileCompare.closePrompt;
		view.dispatch({ effects: access.reconfigure(EditorState.readOnly.of(!writable)) });
	});

	function applyEdit(display: Text, changes: import('@codemirror/state').ChangeSet): void {
		const state = fileCompare.editorState(file);
		const source = state.doc;
		const position = (offset: number): number => {
			const line = display.lineAt(offset);
			let row = line.number - 1;
			const real = latestLayout.origin[row];
			if (real >= 0) return source.line(real + 1).from + offset - line.from;
			while (row < latestLayout.origin.length) {
				const next = latestLayout.origin[row];
				if (next >= 0) return source.line(next + 1).from;
				row++;
			}
			return source.length;
		};
		const edits: { from: number; to: number; insert: string }[] = [];
		changes.iterChanges((start, end, _a, _b, inserted) => {
			const from = position(start);
			const to = position(end);
			let insert = inserted.toString();
			const row = display.lineAt(start).number - 1;
			const gap = latestLayout.kinds[row] === 'gap' && insert && from === to;
			if (gap) {
				if (from < source.length) insert += '\n';
				else if (from && !file.finalNewline) insert = '\n' + insert;
			}
			if (from !== to || insert) edits.push({ from, to, insert });
			caret = from + insert.length - Number(!!gap && from < source.length);
		});
		const transaction = state.update({ changes: edits, selection: { anchor: caret ?? 0 }, userEvent: 'input' });
		fileCompare.acceptEditor(file, transaction);
		if (!transaction.docChanged) {
			caret = undefined;
			queueMicrotask(() => view?.dispatch({
				changes: { from: 0, to: view.state.doc.length, insert: display },
				userEvent: 'compare-layout'
			}));
		}
	}

	// The text. This effect runs before the two below: they address lines of this document.
	$effect(() => {
		if (!view) return;
		const path = file.path;
		const content = file.content;
		const doc = Text.of(layout.lines.length ? layout.lines : ['']);
		const effects: StateEffect<unknown>[] = [];
		let preserved: { anchor: number; head: number } | undefined;
		const selected = untrack(() => fileCompare.selection);
		if (path === latestPath && content === latestContent && selected?.side === side && 'ranges' in selected) {
			const first = selected.ranges[0]?.from;
			const last = selected.ranges.at(-1)?.to;
			const position = ({ row, column }: { row: number; column: number }): number | undefined => {
				const real = latestLayout.origin[row];
				const nextRow = layout.rowOf[real] ?? -1;
				if (nextRow < 0 || layout.origin[nextRow] !== real) return;
				const line = doc.line(nextRow + 1);
				return line.from + Math.min(column, line.length);
			};
			const from = first && position(first);
			const to = last && position(last);
			if (from !== undefined && to !== undefined && from < to) {
				const main = view.state.selection.main;
				preserved = main.anchor <= main.head ? { anchor: from, head: to } : { anchor: to, head: from };
			}
		}
		// Keep the top file line in view when temporary reveals are folded again.
		if (side === 'left' && path === latestPath && view.scrollDOM.scrollTop > 0) {
			const top = view.scrollDOM.getBoundingClientRect().top - view.documentTop;
			const row = view.state.doc.lineAt(view.lineBlockAtHeight(top).from).number - 1;
			const real = latestLayout.origin[row] >= 0
				? latestLayout.origin[row]
				: latestLayout.collapsed.find((block) => block.row === row)?.from;
			const nextRow = real === undefined ? -1 : (layout.rowOf[real] ?? -1);
			if (nextRow >= 0 && nextRow !== row && nextRow < doc.lines) {
				effects.push(EditorView.scrollIntoView(doc.line(nextRow + 1).from, { y: 'start', yMargin: 0 }));
			}
		}
		if (path === latestPath && view.hasFocus && !preserved) {
			const old = view.state.doc.lineAt(view.state.selection.main.head);
			const source = Text.of(content.split('\n'));
			const offset = caret ?? (content !== latestContent ? untrack(() => file.position?.head) : undefined);
			const line = offset === undefined ? undefined : source.lineAt(Math.min(offset, source.length));
			const real = line ? line.number - 1 : latestLayout.origin[old.number - 1];
			const row = layout.rowOf[real] ?? doc.lines - 1;
			const next = doc.line(row + 1);
			const column = line ? offset! - line.from : view.state.selection.main.head - old.from;
			preserved = { anchor: next.from + Math.min(column, next.length), head: next.from + Math.min(column, next.length) };
		}
		caret = undefined;
		latestPath = path;
		latestContent = content;
		latestLayout = layout;
		view.dispatch({
			changes: { from: 0, to: view.state.doc.length, insert: doc },
			selection: preserved ?? { anchor: 0 },
			userEvent: preserved ? 'select.compare-layout' : 'compare-layout',
			effects
		});
	});

	$effect(() => {
		if (view) return configureEditorLanguage(view, language, fileExtension);
	});

	$effect(() => {
		if (!view || fileCompare.selection?.side === side) return;
		const { main } = view.state.selection;
		if (!main.empty) view.dispatch({ selection: { anchor: main.head } });
	});

	export function selectBlock(index: number): boolean {
		const hunk = hunks[index];
		const row = latestLayout.hunkRow[index] ?? -1;
		if (!view || !hunk || row < 0) return false;
		const count = side === 'left' ? hunk.leftEnd - hunk.leftStart : hunk.rightEnd - hunk.rightStart;
		if (count <= 0 || row + count > view.state.doc.lines) return false;
		const first = view.state.doc.line(row + 1);
		const last = view.state.doc.line(row + count);
		view.dispatch({ selection: { anchor: first.from, head: last.to } });
		fileCompare.selection = { side, layout: latestLayout, hunk: index };
		return true;
	}

	function buildMarks(editor: EditorView, layout: SideLayout, hunks: DiffHunk[]): DecorationSet {
		const ranges: Range<Decoration>[] = [];
		const doc = editor.state.doc;

		for (let row = 0; row < layout.lines.length && row < doc.lines; row += 1) {
			const kind = layout.kinds[row];
			if (kind === 'same' || kind === 'collapsed') continue;
			ranges.push(Decoration.line({ class: LINE_CLASS[kind] }).range(doc.line(row + 1).from));
		}
		for (const block of layout.collapsed) {
			if (block.row >= doc.lines) continue;
			const label = $_('diff.collapsed', { values: { count: block.count } });
			ranges.push(
				Decoration.line({
					class: 'fc-line-collapsed',
					attributes: { 'data-fc-label': label }
				}).range(doc.line(block.row + 1).from)
			);
		}

		// Word-level: the exact ranges that differ inside a pair of changed lines.
		hunks.forEach((hunk) => {
			if (hunk.kind !== 'change') return;
			const base = side === 'left' ? hunk.leftStart : hunk.rightStart;
			for (const change of hunk.changes) {
				const range = side === 'left' ? change.left : change.right;
				if (!range || range.end <= range.start) continue;
				const row = layout.rowOf[base + change.row] ?? -1;
				if (row < 0 || row >= doc.lines || layout.kinds[row] !== 'chg') continue;
				// Measured on the editor's line, never the layout's: a mark must not reach past the document.
				const line = doc.line(row + 1);
				const end = Math.min(range.end, line.length);
				if (end <= range.start) continue;
				ranges.push(Decoration.mark({ class: 'fc-inline' }).range(line.from + range.start, line.from + end));
			}
		});

		return Decoration.set(ranges, true);
	}

	function buildArrows(editor: EditorView, layout: SideLayout, hunks: DiffHunk[]): RangeSet<GutterMarker> {
		if (fileCompare.readOnlyDocument) return RangeSet.empty;
		const arrows: Range<GutterMarker>[] = [];
		const doc = editor.state.doc;
		const target: Side = side === 'left' ? 'right' : 'left';
		const label = target === 'right' ? $_('diff.block.copyRight') : $_('diff.block.copyLeft');
		hunks.forEach((hunk, index) => {
			const hasLines =
				side === 'left' ? hunk.leftEnd > hunk.leftStart : hunk.rightEnd > hunk.rightStart;
			const row = layout.hunkRow[index] ?? -1;
			if (!hasLines || row < 0 || row >= doc.lines) return;
			arrows.push(new BlockArrow(index, target, label).range(doc.line(row + 1).from));
		});

		return RangeSet.of(arrows);
	}

	$effect(() => {
		if (!view) return;
		view.dispatch({ effects: [
			setMarks.of(buildMarks(view, layout, hunks)),
			setArrows.of(buildArrows(view, layout, hunks))
		] });
	});

	// Both panes mark the current difference. The left pane drives the shared scroll position.
	$effect(() => {
		if (!view) return;
		const ranges: Range<Decoration>[] = [];
		const start = current >= 0 ? (layout.hunkRow[current] ?? -1) : -1;
		let row = start;
		while (
			row >= 0 &&
			row < layout.lines.length &&
			row < view.state.doc.lines &&
			layout.hunkOf[row] === current
		) {
			const first = row === start;
			const last = row + 1 >= view.state.doc.lines || layout.hunkOf[row + 1] !== current;
			const lineClass = `fc-line-active${first ? ' fc-line-active-start' : ''}${last ? ' fc-line-active-end' : ''}`;
			ranges.push(
				Decoration.line({ class: lineClass }).range(view.state.doc.line(row + 1).from)
			);
			row += 1;
		}
		view.dispatch({ effects: setActive.of(Decoration.set(ranges, true)) });
	});

	$effect(() => {
		const navigation = fileCompare.navigation;
		if (!view || side !== 'left') return;
		untrack(() => {
			if (!view) return;
			const doc = view.state.doc;
			const row = latestLayout.hunkRow[current] ?? -1;
			if (row < 0 || row >= doc.lines) return;
			const pos = doc.line(row + 1).from;
			if (!navigation.smooth || window.matchMedia('(prefers-reduced-motion: reduce)').matches) {
				view.dispatch({ effects: EditorView.scrollIntoView(pos, { y: 'center' }) });
				return;
			}
			view.requestMeasure({
				read(editor) {
					if (editor.state.doc !== doc) return null;
					const scroll = editor.scrollDOM;
					return scroll.scrollTop + editor.documentTop - scroll.getBoundingClientRect().top +
						editor.lineBlockAt(pos).top - scroll.clientHeight / 2;
				},
				write(top, editor) {
					if (top !== null && fileCompare.navigation === navigation) editor.scrollDOM.scrollTo({ top, behavior: 'smooth' });
				}
			});
		});
	});

	function copiedRow(line: number, layout: SideLayout, doc: Text): number {
		const real = Math.min(line, layout.rowOf.length - 1);
		return Math.min(doc.lines - 1, Math.max(0, layout.rowOf[real] ?? 0));
	}

	function copiedRows(span: CopiedLines, layout: SideLayout, doc: Text): { first: number; last: number } {
		return {
			first: copiedRow(span.from, layout, doc),
			last: copiedRow(Math.max(span.from, span.to - 1), layout, doc)
		};
	}

	$effect(() => {
		if (!view) return;
		const lines = new Map<number, string>();
		const checks = new Map<number, CopiedBlock>();
		const undoLabel = $_('common.undo');
		const doc = view.state.doc;
		for (const block of fileCompare.copiedBlocks) {
			const { feedback, fading } = block;
			const target = side === feedback.target;
			const style = `fc-copied-line ${target ? 'fc-copy-target' : 'fc-copy-source'}${fading ? ' fc-copy-fading' : ''}`;
			for (const span of feedback.ranges[side]) {
				const { first, last } = copiedRows(span, layout, doc);
				for (let row = first; row <= last; row += 1) lines.set(row, style);
				if (span.from === span.to) {
					const edge = span.from < layout.rowOf.length ? 'start' : 'end';
					lines.set(first, `${style} fc-copy-edge-${edge}`);
				} else if (target && span.removedAfter) {
					lines.set(last, `${style} fc-copy-edge-end`);
				}
				if (target && block.undo) checks.set(first, block);
			}
		}
		view.dispatch({ effects: [
			setCopied.of(Decoration.set(Array.from(lines, ([row, lineClass]) =>
				Decoration.line({ class: lineClass }).range(doc.line(row + 1).from)), true)),
			setChecks.of(RangeSet.of(Array.from(checks, ([row, block]) =>
				new CopyCheck(block.fading, block, undoLabel, undoBlock).range(doc.line(row + 1).from)), true))
		] });
	});

	$effect(() => {
		if (!view || !fileCompare.copyHolding) return;
		const feedback = fileCompare.copyFeedback;
		if (!feedback || side !== (feedback.kind === 'undo' ? feedback.target : 'left')) return;
		const spans = feedback.ranges[side];
		if (!spans.length) return;
		const doc = view.state.doc;
		let rows = copiedRows(spans[0], layout, doc);
		if (spans.length > 1) {
			const top = view.scrollDOM.getBoundingClientRect().top - view.documentTop;
			const topRow = doc.lineAt(view.lineBlockAtHeight(top).from).number - 1;
			for (const span of spans) {
				rows = copiedRows(span, layout, doc);
				if (rows.last >= topRow) break;
			}
		}
		const { first, last } = rows;
		const pos = doc.line(first + 1).from;
		const visibleLines = view.scrollDOM.clientHeight / view.defaultLineHeight;
		const range = last - first + 1 <= visibleLines
			? EditorSelection.range(pos, doc.line(last + 1).to)
			: pos;
		view.dispatch({ effects: EditorView.scrollIntoView(range, { y: 'nearest' }) });
	});

	/** Follow the other file: both show the same rows, so the same offset applies. */
	export function textFit(axis: 'width' | 'height'): number | undefined {
		const scroll = view?.scrollDOM ?? editHost?.querySelector<HTMLElement>('.cm-scroller');
		if (!scroll) return;
		const ratio = axis === 'width' ? scroll.clientWidth / scroll.scrollWidth : scroll.clientHeight / scroll.scrollHeight;
		return fileCompare.zoom * ratio;
	}

	export function setScrollLeft(left: number): void {
		if (documentPane) return documentPane.setScrollLeft(left);
		if (!view) return;
		view.scrollDOM.scrollLeft = left;
		// Remember the actual offset after the browser clamps it to the available width.
		lastLeft = view.scrollDOM.scrollLeft;
	}

	export function setScrollTop(top: number): void {
		if (documentPane) return documentPane.setScrollTop(top);
		if (!view || Math.abs(view.scrollDOM.scrollTop - top) <= 1) return;
		view.scrollDOM.scrollTop = top;
		syncedTop = view.scrollDOM.scrollTop;
	}

	async function pickAnother(): Promise<void> {
		const picked = await pickCompareFile(file.path, extensionOf(file.path));
		if (picked) await fileCompare.setFile(side, picked);
	}

	function toggleEdit(): void {
		focusEditor = !editing;
		fileCompare.recordPosition(file, { top: 0, left: 0, ...file.position, editing: !editing });
		fileCompare.clearSelection();
	}
</script>

<div class="fc-panel" style:--fc-text-size={13 * fileCompare.zoom + 'px'}>
	<header class="fc-file">
		{#if dirty}
			<span class="fc-file-dirty" title={$_('diff.file.dirty')} aria-label={$_('diff.file.dirty')}>●</span>
		{/if}
		<span class="fc-file-name" title={file.path}>{name}</span>
		<span class="fc-file-dir" title={file.path}>{folder}</span>
		<div class="fc-file-actions">
			{#if file.loaded && !fileCompare.readOnlyDocument && !preview && !officeDocument}
				<IconButton
					id="fc-edit-{side}"
					label={editing ? $uiText('diff.file.viewDiff', 'Show differences') : $uiText('diff.file.edit', 'Edit file')}
					aria-pressed={editing}
					disabled={fileCompare.saving}
					onclick={toggleEdit}
				>
					<svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.5" aria-hidden="true">
						<path d="m15 5 4 4M4 20l5-1L20 8a2.8 2.8 0 0 0-4-4L5 15l-1 5Z" />
					</svg>
				</IconButton>
			{/if}
			{#if dirty}
				<!-- Search label: Save -->
				<IconButton
					id="fc-save-{side}"
					label={$_('diff.toolbar.save')}
					aria-keyshortcuts="Control+S"
					disabled={fileCompare.saving}
					onclick={() => void fileCompare.save(side)}
				>
					<svg
						width="16"
						height="16"
						viewBox="0 0 24 24"
						fill="none"
						stroke="currentColor"
						stroke-width="1.5"
						aria-hidden="true"
					>
						<path d="M19 21H5a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2h11l5 5v11a2 2 0 0 1-2 2Z" />
						<path d="M17 21v-8H7v8M7 3v5h8" />
					</svg>
				</IconButton>
			{:else}
				<!-- Search label: Reload from disk -->
				<IconButton
					id="fc-reload-{side}"
					label={$_('diff.file.reload')}
					onclick={() => void fileCompare.reload(side)}
				>
					<RefreshIcon title="" />
				</IconButton>
			{/if}
			<!-- Search label: Select another file -->
			<IconButton
				id="fc-replace-{side}"
				label={$_('diff.file.replace')}
				onclick={() => void pickAnother()}
			>
				<FolderIcon title="" />
			</IconButton>
			<!-- Search label: Close file -->
			<IconButton
				id="fc-close-{side}"
				label={$_('diff.file.close')}
				onclick={() => void fileCompare.closeFile(side)}
			>
				<XIcon title="" />
			</IconButton>
		</div>
	</header>

	{#if notice}
		<p
			class="fc-notice fc-notice-{notice.kind}"
			role={notice.kind === 'error' ? 'alert' : 'status'}
		>
			{notice.text}
		</p>
	{/if}

	<div class="fc-body">
		{#if preview}
			{#if officeDocument}
				<DocumentPane bind:this={documentPane} document={officeDocument} {file} {side} {onscrolltop} {onscrollleft} />
			{/if}
		{:else if editing}
			<div class="fc-editor" bind:this={editHost}>
				<TextEditor {file} label={name} autofocus={focusEditor} />
			</div>
		{:else}
			<div class="fc-editor" class:fc-copy-visible={fileCompare.copyHolding} bind:this={host}></div>
			<Minimap {layout} {current} {viewport} />
		{/if}
	</div>
</div>

<style>
	.fc-panel {
		display: flex;
		flex-direction: column;
		flex: 1 1 auto;
		min-width: 0;
		min-height: 0;
	}

	.fc-file {
		display: flex;
		align-items: center;
		gap: 0.5rem;
		padding: 0.25rem 0.5rem;
		border-bottom: 1px solid oklch(var(--b3));
		background: oklch(var(--b2));
		min-width: 0;
	}
	.fc-file-dirty {
		color: #f59e0b;
		flex-shrink: 0;
	}
	.fc-file-name {
		font-weight: 600;
		white-space: nowrap;
		flex-shrink: 0;
		max-width: 45%;
		overflow: hidden;
		text-overflow: ellipsis;
	}
	.fc-file-dir {
		color: oklch(var(--bc) / 0.55);
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
		flex: 1 1 auto;
		min-width: 0;
	}
	.fc-file-actions {
		display: flex;
		align-items: center;
		gap: 0.125rem;
		flex-shrink: 0;
	}

	.fc-notice {
		margin: 0;
		padding: 0.375rem 0.75rem;
	}
	.fc-notice-error {
		background: oklch(var(--er) / 0.12);
	}
	.fc-notice-info {
		background: oklch(var(--b2));
		color: oklch(var(--bc) / 0.7);
	}

	.fc-body {
		display: flex;
		flex: 1 1 auto;
		min-height: 0;
		min-width: 0;
	}
	.fc-editor :global(.cm-editor) { font-size: var(--fc-text-size); }

	.fc-editor {
		flex: 1 1 auto;
		min-width: 0;
		overflow: hidden;
	}

	/* ── Difference colors: a soft line background, a stronger mark on what changed ── */
	.fc-editor :global(.cm-line.fc-line-add) {
		background-color: oklch(var(--su) / 0.16);
		box-shadow: inset 3px 0 0 oklch(var(--su) / 0.9);
	}
	.fc-editor :global(.cm-line.fc-line-del) {
		background-color: oklch(var(--er) / 0.13);
		box-shadow: inset 3px 0 0 oklch(var(--er) / 0.9);
	}
	.fc-editor :global(.cm-line.fc-line-chg) {
		background-color: oklch(var(--wa) / 0.16);
		box-shadow: inset 3px 0 0 oklch(var(--wa) / 0.9);
	}
	.fc-editor :global(.cm-line.fc-line-gap) {
		background-color: oklch(var(--b2));
		background-image: repeating-linear-gradient(
			135deg,
			transparent 0 6px,
			oklch(var(--bc) / 0.06) 6px 8px
		);
	}
	.fc-editor :global(.cm-line.fc-line-active) {
		box-shadow:
			inset 3px 0 0 var(--fc-next-outline),
			inset -1px 0 0 var(--fc-next-outline),
			inset 0 var(--fc-active-top, 0px) 0 var(--fc-next-outline),
			inset 0 var(--fc-active-bottom, 0px) 0 var(--fc-next-outline);
	}
	.fc-editor :global(.cm-line.fc-line-active-start) {
		--fc-active-top: 1px;
	}
	.fc-editor :global(.cm-line.fc-line-active-end) {
		--fc-active-bottom: -1px;
	}
	.fc-editor :global(.cm-line.fc-line-collapsed) {
		color: oklch(var(--bc) / 0.55);
		background-color: oklch(var(--b2));
		cursor: pointer;
		user-select: none;
	}
	.fc-editor :global(.cm-line.fc-line-collapsed::before) {
		content: attr(data-fc-label);
	}
	.fc-editor :global(.fc-inline) {
		border-radius: 2px;
	}
	.fc-editor :global(.cm-line.fc-line-add .fc-inline) {
		background-color: oklch(var(--su) / 0.45);
	}
	.fc-editor :global(.cm-line.fc-line-del .fc-inline) {
		background-color: oklch(var(--er) / 0.4);
	}
	.fc-editor :global(.cm-line.fc-line-chg .fc-inline) {
		background-color: oklch(var(--wa) / 0.5);
	}

	.fc-editor :global(.cm-line.fc-copy-source) {
		--fc-copy-bg: var(--fc-copy-source-bg);
		--fc-copy-fg: var(--fc-copy-source-fg);
		--fc-copy-accent: var(--fc-copy-source-accent);
	}
	.fc-editor :global(.cm-line.fc-copy-target) {
		--fc-copy-bg: var(--fc-copy-target-bg);
		--fc-copy-fg: var(--fc-copy-target-fg);
		--fc-copy-accent: var(--fc-copy-target-accent);
	}
	.fc-editor :global(.cm-line.fc-copied-line) {
		--fc-copy-shadow: inset 3px 0 0 var(--fc-copy-accent),
			inset 0 var(--fc-copy-edge, 0px) 0 var(--fc-copy-accent);
	}
	.fc-editor :global(.fc-copy-edge-start) {
		--fc-copy-edge: 2px;
	}
	.fc-editor :global(.fc-copy-edge-end) {
		--fc-copy-edge: -2px;
	}
	.fc-editor :global(.cm-line.fc-copied-line:not(.fc-copy-fading)) {
		background: var(--fc-copy-bg);
		color: var(--fc-copy-fg);
		box-shadow: var(--fc-copy-shadow);
	}
	.fc-editor :global(.cm-line.fc-copied-line:not(.fc-copy-fading) span) {
		color: inherit;
		background-color: transparent;
	}
	.fc-editor :global(.cm-line.fc-copied-line.fc-copy-fading) {
		animation: fc-copy-line-fade var(--fc-copy-fade) ease-out;
	}
	.fc-copy-visible :global(.cm-selectionLayer) {
		z-index: 1 !important;
		opacity: 0.45;
		pointer-events: none;
	}
	@keyframes fc-copy-line-fade {
		from {
			background-color: var(--fc-copy-bg);
			color: var(--fc-copy-fg);
			box-shadow: var(--fc-copy-shadow);
		}
	}

	.fc-editor :global(.fc-block-gutter) {
		min-width: 1.75rem;
	}
	.fc-editor :global(.fc-block-gutter .cm-gutterElement) {
		display: flex;
		align-items: center;
		justify-content: center;
		gap: 0.125rem;
	}
	.fc-editor :global(.fc-copy-check) {
		width: 1rem;
		cursor: pointer;
		border-radius: 0.25rem;
		background: var(--fc-copy-target-bg);
		color: var(--fc-copy-target-accent);
		font-weight: 700;
		font-size: 14px;
		line-height: 1rem;
		text-align: center;
	}
	.fc-editor :global(.fc-copy-check.fc-copy-fading) {
		animation: fc-copy-check-fade var(--fc-copy-fade) ease-out forwards;
	}
	@keyframes fc-copy-check-fade {
		to { opacity: 0; }
	}
	.fc-editor :global(.fc-block-arrow) {
		width: 1.125rem;
		height: 1.125rem;
		border: none;
		border-radius: 0.25rem;
		background: oklch(var(--p) / 0.15);
		color: oklch(var(--p));
		font-size: 14px;
		line-height: 1.125rem;
		text-align: center;
		cursor: pointer;
		padding: 0;
	}
	.fc-editor :global(.fc-block-arrow:hover) {
		background: oklch(var(--p) / 0.35);
	}
</style>
