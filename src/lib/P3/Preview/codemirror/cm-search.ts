// 🔍 SEARCH: "cm search" | "find widget" - headless search wiring for the P3 preview editor.
// UI → CoreBridge → Rust note: pure editor-side feature, no file system access.
// The stock CM6 panel (bottom, text buttons) is replaced by cm-find-widget.svelte; the
// library query state + commands (findNext/replaceNext/…) are still used, never reimplemented.
import {
	search,
	getSearchQuery,
	setSearchQuery,
	searchPanelOpen,
	findNext,
	findPrevious,
	replaceNext,
	replaceAll,
	SearchQuery
} from '@codemirror/search';
import { EditorState, Prec, RangeSetBuilder, StateEffect, StateField, type Extension, type Range } from '@codemirror/state';
import { Decoration, type DecorationSet, EditorView, ViewPlugin, type ViewUpdate } from '@codemirror/view';

export { getSearchQuery, setSearchQuery, SearchQuery, findNext, findPrevious, replaceNext, replaceAll };

// The public typings hide `spec` (valid/search); read it through one narrow cast.
type QuerySpec = { valid: boolean; search: string };
function querySpec(query: SearchQuery): QuerySpec {
	return (query as unknown as { spec: QuerySpec }).spec;
}

// "Find in Selection": whole lines captured when the widget toggle is switched on. Stored as
// line numbers (not positions) so edits under the scope don't drift the bounds.
export type SearchScope = { fromLine: number; toLine: number };

export const setSearchScope = StateEffect.define<SearchScope | null>();

const searchScopeField = StateField.define<SearchScope | null>({
	create: () => null,
	update(value, tr) {
		for (const e of tr.effects) if (e.is(setSearchScope)) return e.value;
		return value;
	}
});

/** Active find-in-selection scope (null = whole document). */
export function getSearchScope(state: EditorState): SearchScope | null {
	return state.field(searchScopeField, false) ?? null;
}

function scopeChanged(a?: SearchScope | null, b?: SearchScope | null): boolean {
	return a?.fromLine !== b?.fromLine || a?.toLine !== b?.toLine;
}

const matchMark = Decoration.mark({ class: 'cm-searchMatch' });
const selectedMatchMark = Decoration.mark({ class: 'cm-searchMatch cm-searchMatch-selected' });
const currentMatchLine = Decoration.line({ class: 'cm-searchMatchLine' });

// Commands with an invalid/empty query fall back to openSearchPanel(), which would resurrect
// the stock bottom panel. createPanel must stay a valid Panel, so hand it a hidden one.
function hiddenPanel(): { dom: HTMLElement; destroy(): void } {
	const dom = document.createElement('div');
	dom.style.display = 'none';
	return { dom, destroy() {} };
}

// The stock highlighter only paints matches while the stock panel state is open; ours tracks
// the query itself so matches stay highlighted behind the custom widget. Same class names,
// so the palette styles in cm-theme.ts cover both.
const queryMatchHighlighter = ViewPlugin.fromClass(
	class {
		decorations: DecorationSet;
		constructor(view: EditorView) {
			this.decorations = this.highlight(view);
		}
		update(update: ViewUpdate) {
			const query = getSearchQuery(update.state);
			if (
				update.docChanged ||
				update.selectionSet ||
				update.viewportChanged ||
				!query.eq(getSearchQuery(update.startState)) ||
				searchPanelOpen(update.state) !== searchPanelOpen(update.startState) ||
				scopeChanged(update.state.field(searchScopeField, false), update.startState.field(searchScopeField, false))
			)
				this.decorations = this.highlight(update.view);
		}
		highlight(view: EditorView): DecorationSet {
			const query = getSearchQuery(view.state);
			const spec = querySpec(query);
			if (searchPanelOpen(view.state) || !spec.valid || !spec.search) return Decoration.none;
			// Restrict painted matches to the find-in-selection scope when one is active.
			const scope = view.state.field(searchScopeField, false);
			let lo = 0;
			let hi = view.state.doc.length;
			if (scope) {
				const lines = view.state.doc.lines;
				lo = view.state.doc.line(Math.min(scope.fromLine, lines)).from;
				hi = view.state.doc.line(Math.min(scope.toLine, lines)).to;
			}
			const builder = new RangeSetBuilder<Decoration>();
			for (const { from, to } of view.visibleRanges) {
				const fromC = Math.max(from, lo);
				const toC = Math.min(to, hi);
				if (fromC > toC) continue;
				const cursor = query.getCursor(view.state, fromC, toC);
				for (let step = cursor.next(); !step.done; step = cursor.next()) {
					const { from: mFrom, to: mTo } = step.value;
					const selected = view.state.selection.ranges.some(
						(r) => r.from === mFrom && r.to === mTo
					);
					builder.add(mFrom, mTo, selected ? selectedMatchMark : matchMark);
				}
			}
			return builder.finish();
		}
	},
	{ decorations: (plugin) => plugin.decorations }
);

// Row band for the CURRENT match: when the editor selection sits exactly on a match (how the
// find widget steps), the line(s) it spans get a cm-searchMatchLine line decoration — a
// base-200/300-style tint (cm-theme.ts) so the row stands out from its neighbors. Kept in its
// own plugin because line decorations live at line starts and can't share a sorted RangeSet
// with the match marks above.
const currentMatchLineHighlighter = ViewPlugin.fromClass(
	class {
		decorations: DecorationSet;
		constructor(view: EditorView) {
			this.decorations = this.highlight(view);
		}
		update(update: ViewUpdate) {
			const query = getSearchQuery(update.state);
			if (
				update.docChanged ||
				update.selectionSet ||
				update.viewportChanged ||
				!query.eq(getSearchQuery(update.startState)) ||
				searchPanelOpen(update.state) !== searchPanelOpen(update.startState) ||
				scopeChanged(update.state.field(searchScopeField, false), update.startState.field(searchScopeField, false))
			)
				this.decorations = this.highlight(update.view);
		}
		highlight(view: EditorView): DecorationSet {
			const query = getSearchQuery(view.state);
			const spec = querySpec(query);
			if (searchPanelOpen(view.state) || !spec.valid || !spec.search) return Decoration.none;
			const sel = view.state.selection.main;
			if (sel.empty) return Decoration.none;
			const cursor = query.getCursor(view.state, sel.from, sel.to);
			let onMatch = false;
			for (let step = cursor.next(); !step.done; step = cursor.next())
				if (step.value.from === sel.from && step.value.to === sel.to) {
					onMatch = true;
					break;
				}
			if (!onMatch) return Decoration.none;
			const doc = view.state.doc;
			const fromLine = doc.lineAt(sel.from).number;
			const toLine = doc.lineAt(sel.to).number;
			const lines: Range<Decoration>[] = [];
			for (let n = fromLine; n <= toLine; n++) {
				// Line decorations are point ranges: from === to === line start.
				const at = doc.line(n).from;
				lines.push({ from: at, to: at, value: currentMatchLine });
			}
			return Decoration.set(lines);
		}
	},
	{ decorations: (plugin) => plugin.decorations }
);

/**
 * Search extension for the custom find widget: stock search state/commands with the panel
 * suppressed and always-on query highlighting. `onUpdate` (optional) forwards editor updates
 * so the widget can refresh its match count after find/replace/document edits.
 */
export function cmSearch(onUpdate?: (update: ViewUpdate) => void): Extension {
	return [
		search({ createPanel: hiddenPanel }),
		searchScopeField,
		Prec.low(queryMatchHighlighter),
		Prec.low(currentMatchLineHighlighter),
		onUpdate ? EditorView.updateListener.of(onUpdate) : []
	];
}
