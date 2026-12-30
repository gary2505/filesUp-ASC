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
import {
	EditorState,
	Prec,
	RangeSetBuilder,
	StateEffect,
	StateField,
	type ChangeDesc,
	type Extension,
	type Range,
	type StateEffectType
} from '@codemirror/state';
import { Decoration, type DecorationSet, EditorView, ViewPlugin, type ViewUpdate } from '@codemirror/view';

export { getSearchQuery, setSearchQuery, SearchQuery, findNext, findPrevious, replaceNext, replaceAll };

// "Find in Selection": a tracked {from, to} document range — the selected range captured when the
// toggle is switched on, and the mode's current match. Both are mapped through document changes
// so edits/replacements keep them exact.
export type TrackedRange = { from: number; to: number };
export type SearchScope = TrackedRange;

export const setSearchScope = StateEffect.define<SearchScope | null>();
// Scoped mode never moves the editor selection (the selected text stays selected while it is
// searched), so the match Enter/↑/↓ step to is tracked in state instead.
export const setActiveMatch = StateEffect.define<TrackedRange | null>();

function mapTracked(range: TrackedRange | null, changes: ChangeDesc): TrackedRange | null {
	if (!range) return null;
	const from = changes.mapPos(range.from, 1);
	const to = changes.mapPos(range.to, -1);
	return from < to ? { from, to } : null;
}

function trackedRangeField(effect: StateEffectType<TrackedRange | null>): StateField<TrackedRange | null> {
	return StateField.define<TrackedRange | null>({
		create: () => null,
		update(value, tr) {
			for (const e of tr.effects) if (e.is(effect)) return e.value;
			return tr.docChanged ? mapTracked(value, tr.changes) : value;
		}
	});
}

const searchScopeField = trackedRangeField(setSearchScope);
const activeMatchField = trackedRangeField(setActiveMatch);

/** Active find-in-selection scope (null = whole document). */
export function getSearchScope(state: EditorState): SearchScope | null {
	return state.field(searchScopeField, false) ?? null;
}

/** Scoped mode's current match; null whenever no find-in-selection scope is active. */
export function getActiveMatch(state: EditorState): TrackedRange | null {
	if (!state.field(searchScopeField, false)) return null;
	return state.field(activeMatchField, false) ?? null;
}

function rangeChanged(a?: TrackedRange | null, b?: TrackedRange | null): boolean {
	return a?.from !== b?.from || a?.to !== b?.to;
}

const scopeMark = Decoration.mark({ class: 'cm-searchScope' });
const matchMark = Decoration.mark({ class: 'cm-searchMatch' });
const selectedMatchMark = Decoration.mark({ class: 'cm-searchMatch cm-searchMatch-selected' });
const currentMatchLine = Decoration.line({ class: 'cm-searchMatchLine' });

// Subtle scope highlight across the captured selection boundary while searching in selection.
// Hidden when the query is empty and the editor's ordinary selection already matches the scope,
// so clearing/opening restores the ordinary selection appearance cleanly.
const searchScopeHighlighter = ViewPlugin.fromClass(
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
				rangeChanged(getSearchScope(update.state), getSearchScope(update.startState))
			)
				this.decorations = this.highlight(update.view);
		}
		highlight(view: EditorView): DecorationSet {
			const scope = view.state.field(searchScopeField, false);
			if (!scope || scope.from >= scope.to) return Decoration.none;
			const query = getSearchQuery(view.state);
			const sel = view.state.selection.main;
			if (!query.search && sel.from === scope.from && sel.to === scope.to) return Decoration.none;
			const builder = new RangeSetBuilder<Decoration>();
			for (const { from, to } of view.visibleRanges) {
				const fromC = Math.max(from, scope.from);
				const toC = Math.min(to, scope.to);
				if (fromC < toC) builder.add(fromC, toC, scopeMark);
			}
			return builder.finish();
		}
	},
	{ decorations: (plugin) => plugin.decorations }
);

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
				rangeChanged(getSearchScope(update.state), getSearchScope(update.startState)) ||
				rangeChanged(getActiveMatch(update.state), getActiveMatch(update.startState))
			)
				this.decorations = this.highlight(update.view);
		}
			highlight(view: EditorView): DecorationSet {
				const query = getSearchQuery(view.state);
				if (searchPanelOpen(view.state) || !query.valid || !query.search) return Decoration.none;
				// Restrict painted matches to the find-in-selection scope when one is active.
				const scope = view.state.field(searchScopeField, false);
				const lo = scope ? Math.max(0, Math.min(scope.from, view.state.doc.length)) : 0;
				const hi = scope ? Math.max(lo, Math.min(scope.to, view.state.doc.length)) : view.state.doc.length;
				// The current match is scoped mode's tracked one, otherwise the editor selection.
				const { selection } = view.state;
				const active = getActiveMatch(view.state);
				const isCurrent = active
					? (from: number, to: number) => from === active.from && to === active.to
					: (from: number, to: number) =>
							selection.ranges.some((r) => r.from === from && r.to === to);
				const builder = new RangeSetBuilder<Decoration>();
				for (const { from, to } of view.visibleRanges) {
					const fromC = Math.max(from, lo);
					const toC = Math.min(to, hi);
					if (fromC > toC) continue;
					const cursor = query.getCursor(view.state, fromC, toC);
					for (let step = cursor.next(); !step.done; step = cursor.next()) {
						const { from: mFrom, to: mTo } = step.value;
						if (mFrom >= mTo) continue;
						builder.add(mFrom, mTo, isCurrent(mFrom, mTo) ? selectedMatchMark : matchMark);
					}
				}
				return builder.finish();
			}
	},
	{ decorations: (plugin) => plugin.decorations }
);

// Row band for the CURRENT match: when the editor selection sits exactly on a match (how the
// find widget steps), or on scoped mode's tracked match, the line(s) it spans get a
// cm-searchMatchLine line decoration — a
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
				rangeChanged(getSearchScope(update.state), getSearchScope(update.startState)) ||
				rangeChanged(getActiveMatch(update.state), getActiveMatch(update.startState))
			)
				this.decorations = this.highlight(update.view);
		}
			highlight(view: EditorView): DecorationSet {
				const query = getSearchQuery(view.state);
				if (searchPanelOpen(view.state) || !query.valid || !query.search) return Decoration.none;
				// Current match: scoped mode's tracked one, else the editor selection.
				const sel = view.state.selection.main;
				const active = getActiveMatch(view.state);
				const from = active?.from ?? sel.from;
				const to = active?.to ?? sel.to;
				if (from === to) return Decoration.none;
				const cursor = query.getCursor(view.state, from, to);
				let onMatch = false;
				for (let step = cursor.next(); !step.done; step = cursor.next()) {
					// Matches are sorted: once one starts past `from`, none can equal the range.
					if (step.value.from > from) break;
					if (step.value.from === from && step.value.to === to) {
						onMatch = true;
						break;
					}
				}
				if (!onMatch) return Decoration.none;
				const doc = view.state.doc;
				const fromLine = doc.lineAt(from).number;
				const toLine = doc.lineAt(to).number;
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
		activeMatchField,
		Prec.low(searchScopeHighlighter),
		Prec.low(queryMatchHighlighter),
		Prec.low(currentMatchLineHighlighter),
		onUpdate ? EditorView.updateListener.of(onUpdate) : []
	];
}
