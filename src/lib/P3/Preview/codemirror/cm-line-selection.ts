// 🔍 SEARCH: "gutter line selection" - click line numbers to select whole lines
// Click select / Ctrl+Cmd toggle / Shift range / double-click on an anchored line copies it.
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
		const anchor =
			value.anchor === null
				? null
				: transaction.state.doc.lineAt(transaction.changes.mapPos(value.anchor)).from;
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
				const copyLine =
					mouse.detail === 2 &&
					previous.anchor === clicked.from &&
					!mouse.ctrlKey &&
					!mouse.metaKey &&
					!mouse.shiftKey;
				const remove = !copyLine && previous.lines.includes(clicked.from);
				const lines = new Set(mouse.ctrlKey || mouse.metaKey || mouse.shiftKey ? previous.lines : []);

				if (mouse.shiftKey && previous.anchor !== null) {
					const anchor = state.doc.lineAt(previous.anchor).number;
					for (
						let number = Math.min(anchor, clicked.number);
						number <= Math.max(anchor, clicked.number);
						number++
					) {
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
					return EditorSelection.range(
						from,
						line.number < state.doc.lines ? line.to + 1 : line.to
					);
				});
				const mainIndex = Math.max(0, positions.indexOf(clicked.from));
				view.dispatch({
					selection: ranges.length
						? EditorSelection.create(ranges, mainIndex)
						: EditorSelection.cursor(clicked.from),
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
	EditorView.decorations.compute(['selection', 'doc', selectedLines], (state) => {
		const positions = new Set(state.field(selectedLines).lines);
		for (const range of state.selection.ranges) {
			if (range.empty) continue;
			const first = state.doc.lineAt(range.from).number;
			const last = state.doc.lineAt(range.to).number;
			for (let number = first; number <= last; number++) {
				const line = state.doc.line(number);
				if (
					range.from <= line.from &&
					range.to >= line.to &&
					(range.from < range.to || range.to === state.doc.length)
				)
					positions.add(line.from);
			}
		}
		return Decoration.set(
			[...positions]
				.sort((a, b) => a - b)
				.map((from) => Decoration.line({ class: 'cm-gutterSelectedLine' }).range(from))
		);
	}),
	EditorView.theme({
		// Selected lines must outrank the active-line background (compound selector).
		// Ctrl+A leaves the caret on the final line, which also receives cm-activeLine.
		'.cm-line.cm-gutterSelectedLine': {
			backgroundColor: 'var(--cm-gutter-selected, #264f78)'
		},
		'.cm-lineNumbers .cm-gutterElement': { cursor: 'pointer' }
	})
];
