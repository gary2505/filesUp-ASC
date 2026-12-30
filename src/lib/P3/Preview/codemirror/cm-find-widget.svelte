<!-- 🔍 SEARCH: "find widget" | "VS Code find" - draggable VS Code-style find/replace popup
     replacing the stock CM6 bottom search panel. Portaled to document.body + position:fixed so
     it can be dragged anywhere over the app (document preview, navbar). Query state and
     find/replace commands come from cm-search.ts (library @codemirror/search); this component
     is pure presentation + drag + preserve-case replace.
-->
<script lang="ts">
	import { onDestroy, untrack } from 'svelte';
	import { _ } from 'svelte-i18n';
	import { EditorView, type ViewUpdate } from '@codemirror/view';
	import { redo, redoDepth, undo, undoDepth } from '@codemirror/commands';
	import { Transaction } from '@codemirror/state';
	import { MATCH_MODE_ICON, modePattern, type MatchMode } from './cm-match-mode';
	import { type FindHistoryItem, loadFindHistory, recordFindTerm, saveFindHistory } from './cm-find-history';
	import { syntaxSettings } from './syntax-colors';
	import {
		SearchQuery,
		findNext,
		findPrevious,
		getActiveMatch,
		getSearchScope,
		setActiveMatch,
		setSearchQuery,
		setSearchScope
	} from './cm-search';

	let {
		view = null,
		readOnly = true,
		onOpenChange = () => {},
		anchorEl = null
	}: {
		view?: EditorView | null;
		readOnly?: boolean;
		onOpenChange?: (open: boolean) => void;
		/** Initial-placement anchor — the preview panel root, so the popup docks on its navbar
		 *  instead of the top of the document (falls back to the editor host). */
		anchorEl?: HTMLElement | null;
	} = $props();

	let open = $state(false);
	let showReplace = $state(false);
	let findText = $state('');
	let replaceText = $state('');
	let caseSensitive = $state(false);
	let wholeWord = $state(false);
	let regexp = $state(false);
	let preserveCase = $state(false);
	let inSelection = $state(false);
	// 3+ selected lines: reveals the Find in Selection icon (hidden below that).
	let hasLongSelection = $state(false);
	// Tracks whether the user deliberately changed the editor selection while scoped search
	// was active; if false, clearing or closing search restores the original selection range.
	let selectionChangedByUser = false;
	// True while the editor selection is the user's OWN text selection (not a caret, not a match
	// the search selected): applying a query then leaves it alone so it stays selected.
	let userTextSelected = false;
	let countText = $state('');
	let noResults = $state(false);
	// Short-query hint: its own row directly under the Find input row (1–2 characters typed, the
	// search has not run yet). The count slot stays empty while it shows.
	let shortQueryHint = $state(false);
	let queryInvalid = $state(false);
	let pos = $state<{ x: number; y: number } | null>(null);

	let rootEl = $state<HTMLDivElement>();
	let findInput = $state<HTMLInputElement>();
	let historyMenuWrap = $state<HTMLDivElement>();
	let prevBtn = $state<HTMLButtonElement>();
	let nextBtn = $state<HTMLButtonElement>();
	// Find-row option toggles overlaying the find input; their width drives its right padding.
	let inControlsEl = $state<HTMLSpanElement>();
	// History items persist favorite status; favorites survive the 20-item recency trim.
	let history = $state<FindHistoryItem[]>([]);
	let historyOpen = $state(false);
	let historyActiveIdx = $state(-1);
	// Match mode: Contains (default substring), Starts with / Ends with (word-boundary prefix/suffix).
	let matchMode = $state<MatchMode>('contains');
	let matchMenuOpen = $state(false);
	let matchMenuWrap = $state<HTMLDivElement>();
	// ---- Replace session (one-pass sweep) -------------------------------------------------------
	// One session per popup open: scan position + remembered replaced ranges + counters. Replace
	// never wraps; matches inside ranges replaced this session are skipped so re-replacing
	// (click before replaced text, tal→tals-style edits) can't create duplicates.
	type SessionRange = { from: number; to: number; orig: string };
	let sessionRanges = $state<SessionRange[]>([]);
	let sessionCount = $state(0);
	let sessionDone = $state(false);
	let replaceLock = $state(false);
	let sessionStatus = $state('');
	// Live history availability from the editor's history field (drives undo/redo buttons).
	let canUndo = $state(false);
	let canRedo = $state(false);
	// Plain lets: scan position is read by replace logic, never rendered.
	let sessionScanPos = 0;
	let sessionQueryKey = '';
	// Plain lets on purpose: drag bookkeeping, timers and portal anchor, never rendered.
	let dragging = false;
	let dragStart = { px: 0, py: 0, x: 0, y: 0 };
	let applyTimer: ReturnType<typeof setTimeout> | undefined;
	let recountTimer: ReturnType<typeof setTimeout> | undefined;
	let skipNextLiveApply = false;
	// Short-query gate (plain lets, never rendered): the text the last explicit run (Enter,
	// Replace, history item, Ctrl+F prefill) covered, and whether matches are currently shown.
	let forcedQueryText = '';
	let resultsShown = false;
	// Editor host captured before the portal action moves the node to document.body.
	let anchorHost: HTMLElement | null = null;

	/** Teleport to document.body (escapes stacking contexts/transforms) — bookmarks-bar pattern. */
	function portal(node: HTMLElement) {
		anchorHost = node.parentElement;
		document.body.appendChild(node);
		return {
			destroy() {
				anchorHost = null;
				node.remove();
			}
		};
	}

	const dark = $derived($syntaxSettings.editorSyntaxPalette === 'dark-modern');
	const replaceVisible = $derived(showReplace && !readOnly);
	// Preserve Case only makes sense while Match case is off (VS Code parity).
	const preserveVisible = $derived(replaceVisible && !caseSensitive);
	// Drives both visibility and Alt+L: the icon only exists while it can be toggled.
	const canToggleInSelection = $derived(inSelection || hasLongSelection);

	const COUNT_LIMIT = 1000;
	const APPLY_DEBOUNCE_MS = 400;
	const HISTORY_STORAGE_KEY = 'filesup.preview.findHistory';
	// Find in Selection needs more than two selected lines.
	const IN_SELECTION_MIN_LINES = 3;
	// Typing 1–2 characters never auto-searches: once the user pauses, the count slot only shows
	// a hint — Enter (or Replace) runs the search at once. 3+ characters search after the debounce.
	const MIN_AUTO_SEARCH_CHARS = 3;
	const SHORT_QUERY_HINT_MS = 1000;

	// Storage, trim rules and the sensitive-term filter are shared with the Global Search
	// find bar (cm-find-history.ts).
	function loadHistory(): FindHistoryItem[] {
		return loadFindHistory(HISTORY_STORAGE_KEY);
	}

	function saveHistory(items: FindHistoryItem[]): void {
		saveFindHistory(HISTORY_STORAGE_KEY, items);
	}

	function recordHistory(term: string): void {
		// Re-recording keeps favorite status; favorites never fall out of the 20-item trim.
		const next = recordFindTerm(history, term);
		if (next === history) return;
		history = next;
		saveHistory(next);
	}

	function toggleFavorite(term: string): void {
		history = history.map((h) => (h.term === term ? { ...h, fav: !h.fav } : h));
		saveHistory(history);
	}

	function removeHistoryItem(term: string): void {
		history = history.filter((h) => h.term !== term);
		saveHistory(history);
		if (historyActiveIdx >= history.length) historyActiveIdx = history.length - 1;
	}

	function toggleHistoryMenu(): void {
		if (!historyOpen) {
			history = loadHistory();
			historyActiveIdx = -1;
		}
		historyOpen = !historyOpen;
	}

	function selectHistoryItem(term: string): void {
		historyOpen = false;
		historyActiveIdx = -1;
		clearTimeout(applyTimer);
		applyTimer = undefined;
		skipNextLiveApply = true;
		findText = term;
		forcedQueryText = term;
		recordHistory(term);
		applyNow();
		findInput?.focus();
	}

	function clearHistory(): void {
		history = [];
		saveHistory([]);
		historyOpen = false;
		historyActiveIdx = -1;
		findInput?.focus();
	}

	// ---- Match mode (Contains / Starts with / Ends with) ---------------------------------------
	// Search label: Contains / Starts with / Ends with (match-mode menu rows, i18n cmfw.matchMode.*)
	const MODE_META: Record<MatchMode, { icon: string; labelKey: string }> = {
		contains: { icon: MATCH_MODE_ICON.contains, labelKey: 'cmfw.matchMode.contains' },
		starts: { icon: MATCH_MODE_ICON.starts, labelKey: 'cmfw.matchMode.starts' },
		ends: { icon: MATCH_MODE_ICON.ends, labelKey: 'cmfw.matchMode.ends' }
	};

	// Whole word only pairs with the Contains match mode (Starts/Ends already wrap the term in
	// word boundaries): turning it on falls back to Contains and hides the control; turning it
	// off restores the mode that was active before.
	let matchModeBeforeWholeWord: MatchMode | null = null;
	// Also the icon's visibility: rendered only while a mode can be picked.
	const canPickMatchMode = $derived(!wholeWord);
	// Search label: Match mode: {mode} (Alt+M)
	const matchModeTitle = $derived(
		$_('cmfw.matchMode.title', { values: { mode: $_(MODE_META[matchMode].labelKey) } })
	);
	function toggleWholeWord(): void {
		wholeWord = !wholeWord;
		if (wholeWord) {
			matchModeBeforeWholeWord = matchMode;
			matchMode = 'contains';
			matchMenuOpen = false;
		} else if (matchModeBeforeWholeWord) {
			matchMode = matchModeBeforeWholeWord;
			matchModeBeforeWholeWord = null;
		}
	}

	function cycleMatchMode(): void {
		setMatchMode(matchMode === 'contains' ? 'starts' : matchMode === 'starts' ? 'ends' : 'contains');
	}

	function setMatchMode(mode: MatchMode): void {
		if (!canPickMatchMode || matchMode === mode) return;
		matchMode = mode;
		matchMenuOpen = false;
		// Mode change rides the live-query path so the query/count/highlights refresh at once
		// (a short query that was never run keeps waiting for Enter).
		if (open && findText && !shortQueryUnapplied()) {
			clearTimeout(applyTimer);
			applyTimer = undefined;
			applyNow();
		}
		findInput?.focus();
	}

	function toggleMatchMenu(): void {
		matchMenuOpen = !matchMenuOpen;
	}

	// ---- Replace-session helpers ----------------------------------------------------------------
	function queryKey(): string {
		return [findText, caseSensitive, wholeWord, regexp, matchMode, preserveCase, inSelection].join('|');
	}

	/** A query/option change starts a fresh sweep: replaced-range memory + guard reset. */
	function resetSession(): void {
		sessionRanges = [];
		sessionCount = 0;
		sessionDone = false;
		replaceLock = false;
		sessionStatus = '';
	}

	function isReplaced(from: number, to: number): boolean {
		return sessionRanges.some((r) => from < r.to && r.from < to);
	}

	/** First match at/after `from` (scoped) that is not inside an already-replaced range. */
	function findSessionMatch(v: EditorView, from: number): CursorMatch | null {
		const query = currentQuery();
		if (!query) return null;
		const range = scopeRange(v);
		const cursor = query.getCursor(
			v.state,
			range ? Math.max(from, range.from) : from,
			range?.to ?? v.state.doc.length
		);
		for (let step = cursor.next(); !step.done; step = cursor.next()) {
			const m = step.value as CursorMatch;
			if (m.to <= from) continue;
			if (!isReplaced(m.from, m.to)) return m;
		}
		return null;
	}

	/** The query match exactly spanning `from..to`, if there is one. */
	function matchAt(v: EditorView, query: SearchQuery, from: number, to: number): CursorMatch | null {
		const cursor = query.getCursor(v.state, from, to);
		for (let step = cursor.next(); !step.done; step = cursor.next()) {
			const m = step.value as CursorMatch;
			// Matches are sorted: once one starts past `from`, none can span the exact range.
			if (m.from > from) break;
			if (m.from === from && m.to === to) return m;
		}
		return null;
	}

	/** Forward-only match counts from a position: fresh vs already-replaced-in-session. */
	function countForward(v: EditorView, from: number): { remaining: number; already: number } {
		const query = currentQuery();
		if (!query) return { remaining: 0, already: 0 };
		const range = scopeRange(v);
		let remaining = 0;
		let already = 0;
		const cursor = query.getCursor(
			v.state,
			range ? Math.max(from, range.from) : from,
			range?.to ?? v.state.doc.length
		);
		for (let step = cursor.next(); !step.done; step = cursor.next()) {
			const m = step.value as CursorMatch;
			if (m.to <= from) continue;
			if (isReplaced(m.from, m.to)) already++;
			else remaining++;
		}
		return { remaining, already };
	}

	/** Shared replacement-text construction (literal escapes / $-groups + preserve-case). */
	function insertForMatch(v: EditorView, m: CursorMatch): string {
		const raw = replacementFor(m);
		return preserveCase ? preserveCaseOf(v.state.sliceDoc(m.from, m.to), raw) : raw;
	}

	function clamp(v: number, lo: number, hi: number): number {
		return Math.min(Math.max(v, lo), hi);
	}

	/** Selection long enough for "Find in Selection" (IN_SELECTION_MIN_LINES lines or more). */
	function isLongSelection(v: EditorView): boolean {
		const sel = v.state.selection.main;
		if (sel.empty) return false;
		const doc = v.state.doc;
		const end = doc.lineAt(sel.to);
		// A selection ending exactly at a line start doesn't include that line.
		const lastLine = sel.to === end.from ? end.number - 1 : end.number;
		return lastLine - doc.lineAt(sel.from).number + 1 >= IN_SELECTION_MIN_LINES;
	}

	function syncSelectionState(): void {
		hasLongSelection = view ? isLongSelection(view) : false;
	}

	/** Active selection-scope bounds from CM state (mapped across document edits). */
	function scopeRange(v: EditorView): { from: number; to: number } | null {
		if (!inSelection) return null;
		const scope = getSearchScope(v.state);
		if (!scope || scope.from >= scope.to) return null;
		return scope;
	}

	/** The editor selection is the user's own text selection: queries are applied without
	 *  moving it, so what they selected stays selected. */
	function isUserText(v: EditorView): boolean {
		const sel = v.state.selection.main;
		return userTextSelected && sel.from !== sel.to;
	}

	/** The match exactly spanning `at`, if it is among `matches`. */
	function matchAmong(matches: CursorMatch[], at?: { from: number; to: number } | null): CursorMatch | null {
		return (at && matches.find((m) => m.from === at.from && m.to === at.to)) || null;
	}

	/** Scoped mode's current match: the tracked one, else the user's own selection when it sits
	 *  exactly on a match (e.g. a word double-clicked inside the scope). */
	function scopedCurrent(v: EditorView, matches: CursorMatch[]): CursorMatch | null {
		return matchAmong(matches, getActiveMatch(v.state)) ?? matchAmong(matches, v.state.selection.main);
	}

	/** Scoped mode's way to step: move the tracked current match and bring it into view — the
	 *  editor selection is never touched, so the selected text stays selected. */
	function trackCurrent(v: EditorView, m: CursorMatch): void {
		v.dispatch({
			effects: [setActiveMatch.of({ from: m.from, to: m.to }), EditorView.scrollIntoView(m.from)]
		});
	}

	/** Toggle "Find in Selection": captures exact multi-line selection as the search scope. The
	 *  selection stays selected for the whole scoped search (stepping = `trackCurrent`). */
	function toggleInSelection(): void {
		const v = view;
		if (!v) return;
		if (inSelection) {
			const prevScope = getSearchScope(v.state);
			inSelection = false;
			const restore = !findText && prevScope && !selectionChangedByUser ? prevScope : null;
			selectionChangedByUser = false;
			v.dispatch({
				...(restore ? { selection: { anchor: restore.from, head: restore.to } } : {}),
				effects: [setSearchScope.of(null), setActiveMatch.of(null)],
				...(restore ? { userEvent: 'select.search' } : {})
			});
			syncSelectionState();
			// A short query that was never run has nothing to re-run — the hint stays.
			if (shortQueryUnapplied()) return;
			if (findText) applyNow();
			else {
				countText = '';
				noResults = false;
			}
			return;
		}
		if (!isLongSelection(v)) return;
		const sel = v.state.selection.main;
		inSelection = true;
		selectionChangedByUser = false;
		v.dispatch({ effects: setSearchScope.of({ from: sel.from, to: sel.to }) });
		// The scoped replace sweep starts at the top of the range (the caret sits at its end).
		sessionScanPos = sel.from;
		// A short query that was never run stays unrun: the scope is set, Enter searches.
		if (shortQueryUnapplied()) return;
		applyNow();
	}

	function currentQuery(): SearchQuery | null {
		const search = findText;
		if (!search) return null;
		// Starts/Ends modes build a word-boundary regexp from the literal term; the regexp
		// toggle only applies in Contains mode (combining both would be ambiguous).
		if (matchMode !== 'contains') {
			return new SearchQuery({
				search: modePattern(search, matchMode),
				replace: replaceText,
				caseSensitive,
				literal: false,
				regexp: true,
				wholeWord: false
			});
		}
		// The SearchQuery constructor does not throw on a bad regex — it just marks the spec
		// invalid — so probe-compile first to drive the red-border feedback.
		if (regexp) {
			try {
				void new RegExp(search);
			} catch {
				return null;
			}
		}
		return new SearchQuery({
			search,
			replace: replaceText,
			caseSensitive,
			literal: !regexp,
			regexp,
			wholeWord
		});
	}

	function applyNow(): void {
		const v = view;
		if (!v) return;
		// Query/options changed → new sweep: fresh replaced-range memory, replace guard released.
		const key = queryKey();
		if (key !== sessionQueryKey) {
			sessionQueryKey = key;
			resetSession();
		}
		const query = currentQuery();
		if (!query) {
			// Empty/cleared text: drop match highlights and restore ordinary selection appearance
			// for the captured scope unless the user deliberately moved the selection.
			const restore = !findText && inSelection && !selectionChangedByUser ? scopeRange(v) : null;
			v.dispatch({
				...(restore ? { selection: { anchor: restore.from, head: restore.to } } : {}),
				effects: setSearchQuery.of(new SearchQuery({ search: '' })),
				...(restore ? { userEvent: 'select.search' } : {})
			});
			countText = '';
			noResults = false;
			resultsShown = false;
			shortQueryHint = false;
			return;
		}
		v.dispatch({ effects: setSearchQuery.of(query) });
		resultsShown = true;
		shortQueryHint = false;
		const sel = v.state.selection.main;
		// Scoped mode: the selection IS the range being searched and stays put — the current match
		// is tracked in editor state instead, never selected.
		const range = scopeRange(v);
		if (range) {
			const matches = collectMatches(v, query, range.from, range.to);
			const active = getActiveMatch(v.state);
			if (!matchAmong(matches, active)) {
				// Tracked match gone with the new query: restart at the first in-scope match at/after
				// where it last stood (wrap to first), unless the user's selection sits on a match.
				const m = matchAmong(matches, sel)
					? null
					: (matches.find((x) => x.from >= (active?.from ?? sel.from)) ?? matches[0]);
				if (m) trackCurrent(v, m);
				else if (active) v.dispatch({ effects: setActiveMatch.of(null) });
			}
			scheduleRecount();
			return;
		}
		// Select + scroll to the first match at/after the caret so the count shows "1 of N". The
		// user's own text selection is left where it is — its matches are highlighted and counted.
		const cursor = query.getCursor(v.state, sel.from, v.state.doc.length);
		const onMatch =
			sel.from !== sel.to &&
			(() => {
				for (let step = cursor.next(); !step.done; step = cursor.next())
					if (step.value.from === sel.from && step.value.to === sel.to) return true;
				return false;
			})();
		if (!onMatch && !isUserText(v)) findNext(v);
		scheduleRecount();
	}

		/** 1–2 characters typed but not run yet: typing never searches these, Enter / Replace do. */
		function shortQueryUnapplied(): boolean {
			return (
				findText.length > 0 && findText.length < MIN_AUTO_SEARCH_CHARS && findText !== forcedQueryText
			);
		}

		/** Drop highlights + count without running anything (the query is too short to auto-search). */
		function clearResults(): void {
			view?.dispatch({ effects: setSearchQuery.of(new SearchQuery({ search: '' })) });
			countText = '';
			noResults = false;
			resultsShown = false;
			shortQueryHint = false;
		}

		// 🔍 SEARCH: "short query gate" - 1–2 characters never auto-search: stale matches go at
		// once and after a longer pause (SHORT_QUERY_HINT_MS) the hint row shows under the find row.
		function applyDebounced(): void {
			// A forced run (Enter, Replace, history, prefill) only covers the exact text it ran for.
			if (findText !== forcedQueryText) forcedQueryText = '';
			clearTimeout(applyTimer);
			applyTimer = undefined;
			// Clearing the field applies immediately; typing waits for a pause.
			if (!findText) {
				applyNow();
				return;
			}
			if (shortQueryUnapplied()) {
				// Stale matches of the previous (longer) query go at once; the hint waits for the pause.
				if (resultsShown) clearResults();
				applyTimer = setTimeout(() => {
					applyTimer = undefined;
					shortQueryHint = true;
				}, SHORT_QUERY_HINT_MS);
				return;
			}
			// 3+ characters again: the hint goes at once, the search follows after the debounce.
			shortQueryHint = false;
			applyTimer = setTimeout(() => {
				applyTimer = undefined;
				applyNow();
			}, APPLY_DEBOUNCE_MS);
		}

		/** Flush a pending debounced query; true when a flush actually applied a new query. Enter
		 *  and Replace run the search even for 1–2 characters (typing never does). */
		function flushQuery(): boolean {
			if (applyTimer === undefined && !shortQueryUnapplied()) return false;
			clearTimeout(applyTimer);
			applyTimer = undefined;
			forcedQueryText = findText;
			applyNow();
			return true;
		}

	// Debounced whole-document pass (capped): "1 of 3" / "No results" / "1000+".
	function scheduleRecount(): void {
		clearTimeout(recountTimer);
		recountTimer = setTimeout(recount, 120);
	}

	function recount(): void {
		const v = view;
		if (!v || !open) return;
		// A short query that was never run has nothing to count (the count slot stays empty; the
		// hint row under the find row owns the message).
		if (shortQueryUnapplied()) return;
		const query = currentQuery();
		if (!query) {
			countText = '';
			noResults = false;
			return;
		}
		const sel = v.state.selection.main;
		// Scoped mode's current match is the tracked one, not the editor selection.
		const curFrom = getActiveMatch(v.state)?.from ?? sel.from;
		const curTo = getActiveMatch(v.state)?.to ?? sel.to;
		let n = 0;
		let current = -1;
		let over = false;
		const range = scopeRange(v);
		const cursor = query.getCursor(v.state, range?.from ?? 0, range?.to ?? v.state.doc.length);
		for (let step = cursor.next(); !step.done; step = cursor.next()) {
			if (n === COUNT_LIMIT) {
				over = true;
				break;
			}
			if (current === -1 && step.value.from === curFrom && step.value.to === curTo) current = n + 1;
			n++;
		}
		noResults = n === 0;
		// Search label: {limit}+ results | No results | {current} of {total} | {n} result / {n} results
		const values = { values: { n, current, total: n, limit: COUNT_LIMIT } };
		countText = over
			? $_('cmfw.count.capped', values)
			: n === 0
				? $_('cmfw.count.none')
				: current > 0
					? $_('cmfw.count.of', values)
					: $_('cmfw.count.results', values);
	}

	// Editor-side feedback loop: cmSearch()'s update listener routes doc/selection changes here
	// so the count, scope availability, session ranges and scan position stay synced.
	export function onEditorUpdate(update: ViewUpdate): void {
		if (!open) return;
		if (update.docChanged) {
			// Map replaced ranges through every edit so session memory survives reflows.
			for (const tr of update.transactions) {
				if (!tr.docChanged) continue;
				sessionRanges = sessionRanges
					.map((r) => ({ ...r, from: tr.changes.mapPos(r.from, 1), to: tr.changes.mapPos(r.to, -1) }))
					.filter((r) => r.from < r.to);
			}
			// A USER document change releases the replace guard (query unchanged, doc changed).
			// Our own replace transactions (input.replace) keep the session state intact.
			const userDocChange = update.transactions.some(
				(tr) => tr.docChanged && !tr.isUserEvent('input.replace')
			);
			if (userDocChange) {
				sessionDone = false;
				replaceLock = false;
				sessionStatus = '';
			}
			syncSelectionState();
		}
		if (update.selectionSet) {
			syncSelectionState();
			// Whose selection is it now — a match the search selected, or the user's own text?
			for (const tr of update.transactions) {
				if (!tr.selection) continue;
				const bySearch = tr.isUserEvent('select.search') || tr.isUserEvent('input.replace');
				userTextSelected = !bySearch && !tr.selection.main.empty;
			}
			// A user click/keyboard selection moves the scan position to the caret — the session
			// stays alive and the counter recalculates; search-driven selections don't move it.
			const userSel = update.transactions.some((tr) => tr.selection && tr.isUserEvent('select.pointer'));
			const v = view;
			if (userSel && v) {
				// A selection sweeps onward from where it starts (a bare caret: from itself).
				sessionScanPos = v.state.selection.main.from;
				if ((sessionCount > 0 || sessionRanges.length > 0) && currentQuery()) {
					const { remaining, already } = countForward(v, sessionScanPos);
					// Search label: {n} matches after cursor [· {replaced} already replaced]
					const counts = { values: { n: remaining, replaced: already } };
					sessionStatus = already > 0
						? $_('cmfw.status.afterCursorReplaced', counts)
						: $_('cmfw.status.afterCursor', counts);
				}
			}
			if (inSelection) {
				const isSearchSelection = update.transactions.every(
					(tr) => !tr.selection || tr.isUserEvent('select.search') || tr.isUserEvent('input.replace')
				);
				if (!isSearchSelection) selectionChangedByUser = true;
			}
		}
		if (update.docChanged || update.selectionSet) {
			// Sync undo/redo button availability with the real history stack counts.
			canUndo = undoDepth(update.state) > 0;
			canRedo = redoDepth(update.state) > 0;
			scheduleRecount();
		}
	}

	export function isOpen(): boolean {
		return open;
	}

	// Ctrl+F with an editor selection: seed the query from it (VS Code parity, max 5 words).
	// Selections longer than two lines additionally auto-enable Find in Selection with that exact range.
	function selectionPrefill(): { text: string; longSelection: boolean; from: number; to: number } | null {
		const v = view;
		if (!v) return null;
		const sel = v.state.selection.main;
		if (sel.empty) return null;
		const words = v.state.sliceDoc(sel.from, sel.to).split(/\s+/).filter(Boolean).slice(0, 5);
		return { text: words.join(' '), longSelection: isLongSelection(v), from: sel.from, to: sel.to };
	}

	// Seed the find input from the selection and search immediately; the live-query effect is
	// skipped (same flag openFind uses) because this applies the query synchronously.
	function applyPrefill(p: { text: string; longSelection: boolean; from: number; to: number }): void {
		const v = view;
		if (!v || !p.text) return;
		if (p.longSelection) {
			inSelection = true;
			selectionChangedByUser = false;
			v.dispatch({ effects: setSearchScope.of({ from: p.from, to: p.to }) });
			// The scoped replace sweep starts at the top of the range (the caret sits at its end).
			sessionScanPos = p.from;
		}
		clearTimeout(applyTimer);
		applyTimer = undefined;
		skipNextLiveApply = true;
		findText = p.text;
		forcedQueryText = p.text;
		applyNow();
	}

	export function openFind(withReplace = false): void {
		if (!view) return;
		// Ctrl+F → find row only; Ctrl+H → find + replace rows (editable docs only).
		showReplace = withReplace && !readOnly;
		const prefill = selectionPrefill();
		syncSelectionState();
		history = loadHistory();
		if (open) {
			if (prefill) applyPrefill(prefill);
			findInput?.focus();
			return;
		}
		// Always start with an empty query on reopen; previous searches stay in the chevron history menu.
		findText = '';
		forcedQueryText = '';
		resultsShown = false;
		shortQueryHint = false;
		queryInvalid = false;
		countText = '';
		noResults = false;
		// Fresh open → fresh replace session; scanning starts at the caret — or at the start of a
		// selection made before opening (it is the user's own: tracking runs only while open).
		sessionQueryKey = queryKey();
		resetSession();
		const start = view.state.selection.main;
		sessionScanPos = start.from;
		userTextSelected = !start.empty;
		canUndo = undoDepth(view.state) > 0;
		canRedo = redoDepth(view.state) > 0;
		historyOpen = false;
		historyActiveIdx = -1;
		matchMenuOpen = false;
		open = true;
		onOpenChange(true);
		clearTimeout(applyTimer);
		applyTimer = undefined;
		// Selection prefill searches synchronously; otherwise skip the initial live-query effect
		// so reopening never runs a search or clobbers selection.
		if (prefill) applyPrefill(prefill);
		else skipNextLiveApply = true;
	}

	export function close(): void {
		if (!open) return;
		const v = view;
		const restoreScope = inSelection && !selectionChangedByUser && v ? getSearchScope(v.state) : null;
		recordHistory(findText);
		open = false;
		onOpenChange(false);
		findText = '';
		queryInvalid = false;
		noResults = false;
		countText = '';
		forcedQueryText = '';
		resultsShown = false;
		shortQueryHint = false;
		inSelection = false;
		selectionChangedByUser = false;
		userTextSelected = false;
		historyOpen = false;
		historyActiveIdx = -1;
		matchMenuOpen = false;
		sessionQueryKey = '';
		resetSession();
		clearTimeout(applyTimer);
		applyTimer = undefined;
		// Clear search highlights & scope; restore ordinary selection unless user changed it.
		v?.dispatch({
			...(restoreScope ? { selection: { anchor: restoreScope.from, head: restoreScope.to } } : {}),
			effects: [
				setSearchScope.of(null),
				setActiveMatch.of(null),
				setSearchQuery.of(new SearchQuery({ search: '' }))
			],
			userEvent: 'select.search'
		});
		v?.focus();
	}

	// 🔍 SEARCH: "global search replace bridge" - global-search-v2 drives a per-file replace
	// through this widget so preserve-case, the one-pass session (replaced-range memory,
	// replaceLock) and the atomic Undo All stay in ONE implementation.
	// CRITICAL: callers must make the editor editable (readOnly=false) and await a tick
	// BEFORE seedReplace — openFind only reveals the replace row when !readOnly.
	export function seedReplace(q: {
		search: string;
		replace: string;
		caseSensitive: boolean;
		wholeWord: boolean;
		regexp: boolean;
		preserveCase?: boolean;
		matchMode?: MatchMode;
	}): void {
		if (!view || !q.search) return;
		openFind(true);
		// The caller's Find bar owns the match mode (Contains when omitted, and whenever whole word
		// is on — the two only pair in Contains mode).
		matchMode = q.wholeWord ? 'contains' : (q.matchMode ?? 'contains');
		findText = q.search;
		replaceText = q.replace;
		caseSensitive = q.caseSensitive;
		wholeWord = q.wholeWord;
		regexp = q.regexp;
		// Preserve-case only makes sense while Match case is off (VS Code parity, same
		// coupling as the widget's own Alt+P toggle).
		preserveCase = !q.caseSensitive && (q.preserveCase ?? false);
		queryInvalid = false;
		skipNextLiveApply = true;
		forcedQueryText = q.search;
		applyNow();
	}

	/** Replace-all sweep on the caller's seeded query; returns the number replaced this call. */
	export function runReplaceAllNow(): number {
		if (!view) return 0;
		const before = sessionCount;
		runReplace(true);
		return sessionCount - before;
	}

	/** Atomic Undo All of this session's replacements (no-op when the session is fresh). */
	export function undoReplaceAllNow(): void {
		if (!view || sessionRanges.length === 0) return;
		undoAllReplacements();
	}

	/** True while this session still holds replaced ranges (drives caller's Undo button). */
	export function canUndoReplace(): boolean {
		return sessionRanges.length > 0;
	}

	/** Flush a just-typed query; true when that already landed on a match (Enter again steps).
	 *  The user's own text selection in plain mode is left in place, so stepping goes right on. */
	function flushLanded(v: EditorView): boolean {
		return flushQuery() && (scopeRange(v) !== null || !isUserText(v));
	}

	/** Enter/↑/↓ from the user's own text selection: forward = first match at/after its start,
	 *  backward = last match before it (both wrap) — matches inside it aren't skipped. */
	function stepFromText(v: EditorView, query: SearchQuery, direction: 1 | -1): boolean {
		const from = v.state.selection.main.from;
		const end = v.state.doc.length;
		// First (forward) or last (backward) match inside [lo, hi).
		const edge = (lo: number, hi: number): CursorMatch | null => {
			const cursor = query.getCursor(v.state, lo, hi);
			let found: CursorMatch | null = null;
			for (let step = cursor.next(); !step.done; step = cursor.next()) {
				found = step.value as CursorMatch;
				if (direction > 0) break;
			}
			return found;
		};
		const m = (direction > 0 ? edge(from, end) : edge(0, from)) ?? edge(0, end);
		if (!m) return false;
		v.dispatch({
			selection: { anchor: m.from, head: m.to },
			effects: EditorView.scrollIntoView(m.from),
			userEvent: 'select.search'
		});
		return true;
	}

	export function next(): void {
		if (!open || !view) return;
		recordHistory(findText);
		// A just-typed pending query flushes and lands on its first match; Enter again steps.
		if (flushLanded(view)) return;
		const v = view;
		const q = currentQuery();
		if (!v || !q) return;
		if (scopeRange(v)) {
			stepScoped(1);
			return;
		}
		const sel = v.state.selection.main;
		// From the user's own text selection: start inside it (at its start), not after its end.
		if (isUserText(v) && !matchAt(v, q, sel.from, sel.to)) {
			// No match at/after the selection start ⇒ the step wrapped to the document top.
			// Search label: Wrapped to top
			const wraps = q.getCursor(v.state, sel.from, v.state.doc.length).next().done;
			if (stepFromText(v, q, 1) && wraps) sessionStatus = $_('cmfw.status.wrapped');
			return;
		}
		// Plain find next MAY wrap — show a hint when it does (replace itself never wraps).
		const hasForward = !q.getCursor(v.state, sel.to, v.state.doc.length).next().done;
		findNext(v);
		const after = v.state.selection.main;
		if (!hasForward && (after.from !== sel.from || after.to !== sel.to) && after.from < sel.to)
			sessionStatus = $_('cmfw.status.wrapped'); // Search label: Wrapped to top
	}

	export function prev(): void {
		if (!open || !view) return;
		recordHistory(findText);
		if (flushLanded(view)) return;
		const v = view;
		const q = currentQuery();
		if (!v || !q) return;
		if (scopeRange(v)) {
			stepScoped(-1);
			return;
		}
		const sel = v.state.selection.main;
		// From the user's own text selection: the last match before it, not before its end.
		if (isUserText(v) && !matchAt(v, q, sel.from, sel.to)) stepFromText(v, q, -1);
		else findPrevious(v);
	}

	/** In-scope Enter/Shift+Enter stepping: the library commands don't know about the scope. The
	 *  selection is never moved (the selected text stays selected) — the match stepped to becomes
	 *  the tracked current one. */
	function stepScoped(direction: 1 | -1): void {
		const v = view;
		const query = currentQuery();
		if (!v || !query) return;
		const range = scopeRange(v);
		if (!range) return;
		const matches = collectMatches(v, query, range.from, range.to);
		if (!matches.length) return;
		const sel = v.state.selection.main;
		const current = scopedCurrent(v, matches);
		let idx = current ? matches.indexOf(current) : -1;
		if (idx === -1) {
			// Not on a match: resume from the caret — forward = first at/after it, backward = last before.
			if (direction > 0) idx = matches.findIndex((m) => m.from >= sel.from);
			else for (let i = matches.length - 1; i >= 0; i--)
				if (matches[i].from < sel.from) {
					idx = i;
					break;
				}
			if (idx === -1) idx = direction > 0 ? 0 : matches.length - 1; // wrap inside the scope
		} else {
			idx = (idx + direction + matches.length) % matches.length;
		}
		trackCurrent(v, matches[idx]);
		// No selection change → the editor-update recount hook doesn't fire; count here.
		scheduleRecount();
	}

	function step(direction: 1 | -1): void {
		(direction > 0 ? next : prev)();
	}

	function toggleReplace(): void {
		if (!readOnly) showReplace = !showReplace;
	}

	// Clear button inside the find input; clearing applies immediately via the live-query effect.
	function clearFind(): void {
		findText = '';
		findInput?.focus();
	}

	// ---- Preserve-case replacement -------------------------------------------------------------
	// The library replace commands can't transform per-match; these reimplement only the
	// replacement text construction (literal escapes + $-groups) and case mapping.

	type CursorMatch = { from: number; to: number; match?: RegExpExecArray };

	function replacementFor(m: CursorMatch): string {
		if (!regexp) {
			return replaceText.replace(/\\[nrt]/g, (s) =>
				s === '\\n' ? '\n' : s === '\\r' ? '\r' : '\t'
			);
		}
		const re = m.match;
		if (!re) return replaceText;
		return replaceText.replace(/\$([&$]|\d{1,2})/g, (whole, tok: string) => {
			if (tok === '&') return re[0];
			if (tok === '$') return '$';
			const n = Number(tok);
			return n < re.length ? (re[n] ?? '') : whole;
		});
	}

	/** Mirror the case shape of the matched text: ALL CAPS / all lower / Capitalized → as typed. */
	function preserveCaseOf(source: string, replacement: string): string {
		if (!source) return replacement;
		const hasLower = source !== source.toUpperCase();
		const hasUpper = source !== source.toLowerCase();
		if (!hasLower && hasUpper) return replacement.toUpperCase();
		if (hasLower && !hasUpper) return replacement.toLowerCase();
		if (/^[A-Z]/.test(source) && source.slice(1) === source.slice(1).toLowerCase())
			return replacement.charAt(0).toUpperCase() + replacement.slice(1);
		return replacement;
	}

	function collectMatches(v: EditorView, query: SearchQuery, from = 0, to = v.state.doc.length): CursorMatch[] {
		const matches: CursorMatch[] = [];
		const cursor = query.getCursor(v.state, from, to);
		for (let step = cursor.next(); !step.done; step = cursor.next())
			matches.push(step.value as CursorMatch);
		return matches;
	}

	/** Replace-all sweep: scoped + preserve-case aware; records the session's replaced ranges
	 *  and locks further replacing until the query or document changes. */
	function replaceAllMatches(): void {
		const v = view;
		const query = currentQuery();
		if (!v || !query) return;
		const range = scopeRange(v);
		const matches = collectMatches(v, query, range?.from ?? 0, range?.to ?? v.state.doc.length).filter(
			(m) => !isReplaced(m.from, m.to)
		);
		if (!matches.length) return;
		const inserts = matches.map((m) => insertForMatch(v, m));
		const changes = matches.map((m, i) => ({ from: m.from, to: m.to, insert: inserts[i] }));
		// Post-change replaced ranges: lay out with a running shift (matches are sorted).
		const ranges: SessionRange[] = [];
		let shift = 0;
		for (let i = 0; i < matches.length; i++) {
			const from = matches[i].from + shift;
			ranges.push({
				from,
				to: from + inserts[i].length,
				orig: v.state.sliceDoc(matches[i].from, matches[i].to)
			});
			shift += inserts[i].length - (matches[i].to - matches[i].from);
		}
		v.dispatch({ changes, effects: setActiveMatch.of(null), userEvent: 'input.replace.all' });
		sessionRanges = [...sessionRanges, ...ranges].sort((a, b) => a.from - b.from);
		sessionCount += ranges.length;
		replaceLock = true;
		sessionDone = true;
		// Search label: All done: {n} replaced
		sessionStatus = $_('cmfw.status.allDone', { values: { n: sessionCount } });
		scheduleRecount();
	}

	/** One-by-one replace: never wraps, always resumes AFTER the replaced range, skips ranges
	 *  already replaced in this session, and ends the sweep at the last forward match. */
	function replaceOne(): void {
		const v = view;
		const query = currentQuery();
		if (!v || !query || replaceLock) return;
		const scoped = scopeRange(v);
		// Exact, not-yet-replaced match to replace in place: scoped mode's tracked current match
		// (else its selection), otherwise the current selection.
		const at = getActiveMatch(v.state) ?? v.state.selection.main;
		let m: CursorMatch | null = null;
		if (at.from < at.to && !isReplaced(at.from, at.to)) m = matchAt(v, query, at.from, at.to);
		// Otherwise scan forward from the session scan position (moves to the caret on click).
		if (!m) m = findSessionMatch(v, sessionScanPos);
		if (!m) {
			// Nothing forward: end the sweep — never wrap (wrapping + replace breeds duplicates).
			sessionDone = true;
			replaceLock = true;
			// Search label: End of document — {n} replaced, no more matches | No more matches
			sessionStatus =
				sessionCount > 0
					? $_('cmfw.status.endReplaced', { values: { n: sessionCount } })
					: $_('cmfw.status.noMore');
			return;
		}
		const target = m;
		const insert = insertForMatch(v, target);
		const delta = insert.length - (target.to - target.from);
		// Map prior replaced ranges past this edit, then record the new one.
		const mapped = sessionRanges.map((r) =>
			r.to <= target.from ? r : { ...r, from: r.from + delta, to: r.to + delta, orig: r.orig }
		);
		mapped.push({
			from: target.from,
			to: target.from + insert.length,
			orig: v.state.sliceDoc(target.from, target.to)
		});
		mapped.sort((a, b) => a.from - b.from);
		// Resume scanning AFTER the replacement — never re-match text just inserted.
		sessionScanPos = target.from + insert.length;
		v.dispatch({
			changes: { from: target.from, to: target.to, insert },
			// Scoped mode leaves the selection alone (it is the searched range).
			...(scoped ? {} : { selection: { anchor: sessionScanPos } }),
			effects: EditorView.scrollIntoView(sessionScanPos),
			userEvent: 'input.replace'
		});
		sessionRanges = mapped;
		sessionCount++;
		const { remaining } = countForward(v, sessionScanPos);
		// Scoped mode: the sweep's next unreplaced match becomes the tracked current one.
		if (scoped) {
			const next = findSessionMatch(v, sessionScanPos);
			v.dispatch({ effects: setActiveMatch.of(next ? { from: next.from, to: next.to } : null) });
		}
		if (remaining === 0) {
			sessionDone = true;
			replaceLock = true;
			sessionStatus = $_('cmfw.status.endReplaced', { values: { n: sessionCount } });
		} else {
			sessionStatus = $_('cmfw.status.progress', { values: { done: sessionCount, left: remaining } });
		}
		scheduleRecount();
	}

	function runReplace(all: boolean): void {
		if (!view || !currentQuery() || replaceLock) return;
		recordHistory(findText);
		flushQuery();
		if (all) replaceAllMatches();
		else replaceOne();
	}

	/** Atomic undo of every replacement made this session (one transaction; excluded from
	 *  history so the Undo button/Ctrl+Z correctly report nothing left to undo afterwards). */
	function undoAllReplacements(): void {
		const v = view;
		if (!v || !sessionRanges.length) return;
		const changes = [...sessionRanges]
			.sort((a, b) => a.from - b.from)
			.map((r) => ({ from: r.from, to: r.to, insert: r.orig }));
		v.dispatch({
			changes,
			userEvent: 'input.replace',
			annotations: Transaction.addToHistory.of(false)
		});
		sessionQueryKey = queryKey();
		resetSession();
		// Replace/Replace all are live again — restart the one-by-one sweep at the top of the
		// range (the old scan position may sit at the end and re-lock Replace on the next click).
		sessionScanPos = scopeRange(v)?.from ?? 0;
		// Search label: Replacements undone
		sessionStatus = $_('cmfw.status.undone');
		scheduleRecount();
	}

	function doUndo(): void {
		if (view && canUndo) undo(view);
	}

	function doRedo(): void {
		if (view && canRedo) redo(view);
	}

	// Focus + select the find field whenever the widget opens (VS Code behavior).
	$effect(() => {
		if (open) {
			findInput?.focus();
			findInput?.select();
		}
	});

	// Dock on the preview navbar (anchorEl = preview panel root, its top row) on first open —
	// falls back to the editor host's top-right — then keep the last dragged position across
	// close/reopen. Fixed viewport coords after the body portal.
	$effect(() => {
		if (!open || pos || !rootEl) return;
		const box = (anchorEl ?? anchorHost)?.getBoundingClientRect();
		if (!box) return;
		pos = {
			x: clamp(box.right - rootEl.offsetWidth - 12, 0, Math.max(0, window.innerWidth - rootEl.offsetWidth)),
			y: clamp(box.top + 4, 0, Math.max(0, window.innerHeight - rootEl.offsetHeight))
		};
	});

	// Conditional controls (Find in Selection / match-mode icon) change the width mid-session:
	// keep the right edge inside the window so the Close button never gets clipped. Rows that come
	// and go (short-query hint, replace) change the height: the bottom edge stays inside too.
	$effect(() => {
		const el = rootEl;
		if (!el) return;
		const keepInside = () =>
			untrack(() => {
				const p = pos;
				if (!p) return;
				const maxX = Math.max(0, window.innerWidth - el.offsetWidth);
				const maxY = Math.max(0, window.innerHeight - el.offsetHeight);
				if (p.x > maxX || p.y > maxY) pos = { x: Math.min(p.x, maxX), y: Math.min(p.y, maxY) };
			});
		keepInside();
		const ro = new ResizeObserver(keepInside);
		ro.observe(el);
		return () => ro.disconnect();
	});

	// Live query: typing debounces (~400ms); toggle/clear changes ride the same path.
	$effect(() => {
		if (!open) return;
		void findText;
		void replaceText;
		void caseSensitive;
		void wholeWord;
		void regexp;
		void preserveCase;
		const query = currentQuery();
		queryInvalid = !!findText && !query;
		if (skipNextLiveApply) {
			skipNextLiveApply = false;
			return;
		}
		applyDebounced();
	});

	// Close the history/match-mode menus on outside click while they are open.
	$effect(() => {
		if (!historyOpen && !matchMenuOpen) return;
		const onDocPointerDown = (e: PointerEvent) => {
			const target = e.target as Node;
			if (historyOpen && !historyMenuWrap?.contains(target)) {
				historyOpen = false;
				historyActiveIdx = -1;
			}
			if (matchMenuOpen && !matchMenuWrap?.contains(target)) matchMenuOpen = false;
		};
		window.addEventListener('pointerdown', onDocPointerDown, true);
		return () => window.removeEventListener('pointerdown', onDocPointerDown, true);
	});

	// 🔍 SEARCH: "find option state labels" - Aa/ab/.* toggles show a translated ":On" suffix
	// while on and a per-state tooltip (i18n keys cmfw.opt.*).
	const OPT_TITLE = {
		caseSensitive: ['cmfw.opt.matchCase.off', 'cmfw.opt.matchCase.on'],
		wholeWord: ['cmfw.opt.wholeWord.off', 'cmfw.opt.wholeWord.on'],
		regexp: ['cmfw.opt.regex.off', 'cmfw.opt.regex.on'],
		inSelection: ['cmfw.opt.inSelection.off', 'cmfw.opt.inSelection.on']
	} as const;
	function optState(on: boolean): string {
		return on ? $_('cmfw.opt.on') : '';
	}
	function optTitle(opt: keyof typeof OPT_TITLE, on: boolean): string {
		return $_(on ? OPT_TITLE[opt][1] : OPT_TITLE[opt][0]);
	}

	// The toggles widen with their ":On" suffix (and per language), so the find input's right
	// padding tracks the measured overlay width (--cmfw-ctrl-w) instead of a fixed value.
	$effect(() => {
		const el = inControlsEl;
		if (!el) return;
		const wrap = el.parentElement;
		const apply = () => {
			if (wrap) wrap.style.setProperty('--cmfw-ctrl-w', `${Math.ceil(el.getBoundingClientRect().width)}px`);
		};
		apply();
		const ro = new ResizeObserver(apply);
		ro.observe(el);
		return () => ro.disconnect();
	});

	function onRootKeyDown(e: KeyboardEvent): void {
		if (e.key === 'Escape') {
			e.preventDefault();
			e.stopPropagation();
			if (matchMenuOpen) {
				matchMenuOpen = false;
				findInput?.focus();
				return;
			}
			if (historyOpen) {
				historyOpen = false;
				historyActiveIdx = -1;
				findInput?.focus();
				return;
			}
			close();
		} else if ((e.ctrlKey || e.metaKey) && !e.altKey && !e.shiftKey && (e.key.toLowerCase() === 'f' || e.code === 'KeyF')) {
			e.preventDefault();
			e.stopPropagation();
			showReplace = false; // Ctrl+F → find row only
			historyOpen = false;
			historyActiveIdx = -1;
			matchMenuOpen = false;
			findInput?.focus();
			findInput?.select();
		} else if ((e.ctrlKey || e.metaKey) && !e.altKey && !e.shiftKey && (e.key.toLowerCase() === 'h' || e.code === 'KeyH')) {
			e.preventDefault();
			e.stopPropagation();
			if (!readOnly) showReplace = true; // Ctrl+H → reveal the replace row
			historyOpen = false;
			historyActiveIdx = -1;
			matchMenuOpen = false;
			findInput?.focus();
			findInput?.select();
		} else if (historyOpen && !e.altKey && !e.ctrlKey && !e.metaKey && (e.key === 'ArrowDown' || e.key === 'ArrowUp')) {
			e.preventDefault();
			if (!history.length) return;
			if (e.key === 'ArrowDown') {
				historyActiveIdx = historyActiveIdx < history.length - 1 ? historyActiveIdx + 1 : 0;
			} else {
				historyActiveIdx = historyActiveIdx > 0 ? historyActiveIdx - 1 : history.length - 1;
			}
		} else if (historyOpen && e.key === 'Enter' && historyActiveIdx >= 0 && historyActiveIdx < history.length) {
			e.preventDefault();
			selectHistoryItem(history[historyActiveIdx].term);
		} else if (!e.altKey && !e.ctrlKey && !e.metaKey && (e.key === 'ArrowDown' || e.key === 'ArrowUp')) {
			e.preventDefault();
			step(e.key === 'ArrowDown' ? 1 : -1);
		} else if (e.altKey && !e.ctrlKey && !e.metaKey) {
			const k = e.key.toLowerCase();
			if (k === 'c' || k === 'w' || k === 'r' || k === 'l' || k === 'm') {
				e.preventDefault();
				if (k === 'c') caseSensitive = !caseSensitive;
				else if (k === 'w') toggleWholeWord();
				else if (k === 'l') {
					if (canToggleInSelection) toggleInSelection();
				} else if (k === 'm') cycleMatchMode();
				else regexp = !regexp;
			}
		}
	}

	function onFindKeyDown(e: KeyboardEvent): void {
		if (e.key === 'Enter') {
			e.preventDefault();
			if (historyOpen && historyActiveIdx >= 0 && historyActiveIdx < history.length) {
				selectHistoryItem(history[historyActiveIdx].term);
				return;
			}
			step(e.shiftKey ? -1 : 1);
			// Focus lands on the arrow control so further Enter presses keep stepping.
			(e.shiftKey ? prevBtn : nextBtn)?.focus();
		}
	}

	function onReplaceKeyDown(e: KeyboardEvent): void {
		if (e.key === 'Enter') {
			e.preventDefault();
			runReplace(false);
		}
	}

	// Drag: whole widget is a handle except real controls (popup-template lesson: exempt
	// interactive children from the pointer drag handler). Fixed coords, clamped to the window
	// so the popup can roam over the document preview and the navbar.
	function onPointerDown(e: PointerEvent): void {
		if (!open || (e.target as HTMLElement).closest('button, input, [data-no-drag]')) return;
		const el = rootEl;
		const p = pos;
		if (!el || !p) return;
		dragStart = { px: e.clientX, py: e.clientY, x: p.x, y: p.y };
		dragging = true;
		e.preventDefault(); // keep focus where it was
		el.setPointerCapture(e.pointerId);
	}

	function onPointerMove(e: PointerEvent): void {
		if (!dragging || !rootEl) return;
		pos = {
			x: clamp(dragStart.x + e.clientX - dragStart.px, 0, Math.max(0, window.innerWidth - rootEl.offsetWidth)),
			y: clamp(dragStart.y + e.clientY - dragStart.py, 0, Math.max(0, window.innerHeight - rootEl.offsetHeight))
		};
	}

	function onPointerUp(): void {
		dragging = false;
	}

	onDestroy(() => {
		clearTimeout(applyTimer);
		clearTimeout(recountTimer);
	});
</script>

{#if open}
	<!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
	<!-- CRITICAL for future agents: data-popup-portal-root excludes this body-portaled
	     widget from tpl Popup outside-click/context-menu dismissal (see popup.contract.md). -->
	<!-- Search label: Find in file (aria-label of the popup) -->
	<div
		bind:this={rootEl}
		use:portal
		data-popup-portal-root="true"
		class="cmfw fixed z-[650] rounded-md border shadow-lg select-none cursor-grab text-[13px]"
		class:cmfw-dark={dark}
		class:cmfw-light={!dark}
		style={pos ? `left:${pos.x}px; top:${pos.y}px;` : 'left:-9999px; top:0;'}
		role="search"
		aria-label={$_('cmfw.find.region')}
		onkeydown={onRootKeyDown}
		onpointerdown={onPointerDown}
		onpointermove={onPointerMove}
		onpointerup={onPointerUp}
		onpointercancel={onPointerUp}
	>
		<div class="cmfw-row">
			<!-- Grip = drag affordance, leftmost (before the replace chevron). -->
			<span class="cmfw-grip" aria-hidden="true">
				<svg viewBox="0 0 24 24" fill="currentColor">
					<circle cx="9" cy="6" r="1.6" /><circle cx="15" cy="6" r="1.6" />
					<circle cx="9" cy="12" r="1.6" /><circle cx="15" cy="12" r="1.6" />
					<circle cx="9" cy="18" r="1.6" /><circle cx="15" cy="18" r="1.6" />
				</svg>
			</span>
			<!-- Search label: Toggle replace (Ctrl+H) | Hide replace (Ctrl+H) -->
			<button
				class="cmfw-toggle-replace"
				class:cmfw-hidden={readOnly}
				type="button"
				data-no-drag="true"
				aria-label={$_(replaceVisible ? 'cmfw.replace.hide' : 'cmfw.replace.toggle')}
				title={$_(replaceVisible ? 'cmfw.replace.hide' : 'cmfw.replace.toggle')}
				onclick={toggleReplace}
			>
				<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round">
					{#if replaceVisible}
						<polyline points="6 9 12 15 18 9" />
					{:else}
						<polyline points="9 6 15 12 9 18" />
					{/if}
				</svg>
			</button>
			<div class="cmfw-col">
				<div class="cmfw-row">
					<!-- Option toggles + clear live INSIDE the find input (VS Code layout);
					     history chevron sits at the start of the search row and opens recent searches. -->
						<div bind:this={historyMenuWrap} class="cmfw-findwrap">
							<!-- Search label: Search history -->
							<button
								class="cmfw-btn cmfw-history-btn"
								class:cmfw-on={historyOpen}
								type="button"
								data-no-drag="true"
								aria-haspopup="menu"
								aria-expanded={historyOpen}
								aria-label={$_('cmfw.history.open')}
								title={$_('cmfw.history.open')}
							onclick={toggleHistoryMenu}
						>
							<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round">
								<polyline points="6 9 12 15 18 9" />
							</svg>
						</button>
						<!-- Search label: Find (placeholder of the find input) -->
						<input
							bind:this={findInput}
							bind:value={findText}
							class="cmfw-input cmfw-input-find"
							class:cmfw-invalid={queryInvalid}
							type="text"
							placeholder={$_('cmfw.find.placeholder')}
							aria-label={$_('cmfw.find.placeholder')}
							spellcheck="false"
							oninput={() => {
								if (historyOpen) {
									historyOpen = false;
									historyActiveIdx = -1;
								}
							}}
							onkeydown={onFindKeyDown}
						/>
						{#if historyOpen}
							<!-- Search label: Recent searches (menu aria-label) | No recent searches -->
							<div class="cmfw-history-menu rounded-md border shadow-lg" role="menu" aria-label={$_('cmfw.history.menu')} data-no-drag="true">
								{#if history.length === 0}
									<div class="cmfw-history-empty">{$_('cmfw.history.empty')}</div>
								{:else}
								<div class="cmfw-history-list">
									{#each history as item, idx (item.term)}
										<!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
										<div class="cmfw-history-row" class:cmfw-history-active={idx === historyActiveIdx}>
											<button
												class="cmfw-history-item"
												type="button"
												role="menuitem"
												data-no-drag="true"
												title={item.term}
												onclick={() => selectHistoryItem(item.term)}
											>
												{item.term}
											</button>
											<!-- Star (favorite) + X (delete): revealed on row hover only. -->
												<span class="cmfw-history-actions">
													<!-- Search label: Add to favorites | Remove from favorites -->
													<button
														class="cmfw-btn cmfw-hist-act cmfw-hist-star"
														class:cmfw-fav={item.fav}
														type="button"
														data-no-drag="true"
														aria-label={$_(item.fav ? 'cmfw.history.removeFavorite' : 'cmfw.history.addFavorite')}
														title={$_(item.fav ? 'cmfw.history.removeFavorite' : 'cmfw.history.addFavorite')}
													onclick={() => toggleFavorite(item.term)}
												>
													<svg viewBox="0 0 24 24" fill={item.fav ? 'currentColor' : 'none'} stroke="currentColor" stroke-width="2" stroke-linejoin="round">
														<path d="M12 3l2.8 5.9 6.4.8-4.7 4.4 1.2 6.3L12 17.4l-5.7 3 1.2-6.3L2.8 9.7l6.4-.8z" />
													</svg>
												</button>
												<!-- Search label: Delete | aria-label: Delete from history -->
												<button
													class="cmfw-btn cmfw-hist-act cmfw-hist-del"
													type="button"
													data-no-drag="true"
													aria-label={$_('cmfw.history.deleteAria')}
													title={$_('common.delete')}
													onclick={() => removeHistoryItem(item.term)}
												>
													<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round"><line x1="6" y1="6" x2="18" y2="18" /><line x1="18" y1="6" x2="6" y2="18" /></svg>
												</button>
											</span>
										</div>
									{/each}
								</div>
									<div class="cmfw-history-sep" role="separator"></div>
									<!-- Search label: Clear history -->
									<button
										class="cmfw-history-item cmfw-history-clear"
										type="button"
										role="menuitem"
										data-no-drag="true"
										onclick={clearHistory}
									>
										{$_('cmfw.history.clear')}
									</button>
								{/if}
							</div>
						{/if}
						<!-- 🔍 SEARCH: "find option toggles" - Aa / ab / .* | match mode | clear ✕ ; ":On" suffix + per-state tooltip while on. -->
						<span bind:this={inControlsEl} class="cmfw-incontrols">
							<!-- Search label: Match case: Off (Alt+C) | Match case: On (Alt+C) -->
							<button class="cmfw-btn cmfw-opt cmfw-state" class:cmfw-on={caseSensitive} type="button" data-no-drag="true"
								aria-pressed={caseSensitive} aria-label={optTitle('caseSensitive', caseSensitive)} title={optTitle('caseSensitive', caseSensitive)}
								onclick={() => { caseSensitive = !caseSensitive; }}>Aa{optState(caseSensitive)}</button>
							<!-- Search label: Match whole word: Off (Alt+W) | Match whole word: On (Alt+W) -->
							<button class="cmfw-btn cmfw-opt cmfw-state" class:cmfw-on={wholeWord} type="button" data-no-drag="true"
								aria-pressed={wholeWord} aria-label={optTitle('wholeWord', wholeWord)} title={optTitle('wholeWord', wholeWord)}
								onclick={toggleWholeWord}>ab{optState(wholeWord)}</button>
							<!-- Search label: Use regular expression: Off (Alt+R) | Use regular expression: On (Alt+R) -->
							<button class="cmfw-btn cmfw-opt cmfw-state cmfw-regex" class:cmfw-on={regexp} type="button" data-no-drag="true"
								aria-pressed={regexp} aria-label={optTitle('regexp', regexp)} title={optTitle('regexp', regexp)}
								onclick={() => { regexp = !regexp; }}>.*{optState(regexp)}</button>
							{#if canPickMatchMode}
							<span class="cmfw-match-sep" aria-hidden="true"></span>
							<div bind:this={matchMenuWrap} class="cmfw-matchwrap">
								<!-- Search label: Match mode: Contains (Alt+M) | Starts with | Ends with — see MODE_META -->
								<button class="cmfw-btn cmfw-opt cmfw-regex" class:cmfw-on={matchMode !== 'contains'}
									type="button" data-no-drag="true"
									aria-haspopup="menu" aria-expanded={matchMenuOpen}
									aria-label={matchModeTitle}
									title={matchModeTitle}
									onclick={toggleMatchMenu}>{MODE_META[matchMode].icon}</button>
								{#if matchMenuOpen}
									<!-- Search label: Match mode (menu aria-label) · rows: Contains (default) / Starts with / Ends with -->
									<div class="cmfw-history-menu cmfw-match-menu rounded-md border shadow-lg" role="menu" aria-label={$_('cmfw.matchMode.menu')} data-no-drag="true">
										{#each Object.entries(MODE_META) as [mode, meta] (mode)}
											{@const label = $_(meta.labelKey)}
											<button class="cmfw-history-item" class:cmfw-history-active={matchMode === mode}
												type="button" role="menuitem" data-no-drag="true"
												title={label}
												onclick={() => setMatchMode(mode as MatchMode)}>
												<span class="cmfw-match-icon">{meta.icon}</span>
												<span>{label}{mode === 'contains' ? ` ${$_('cmfw.matchMode.default')}` : ''}</span>
												</button>
										{/each}
										</div>
									{/if}
							</div>
							{/if}
							<!-- 🔍 SEARCH: "clear find" - ✕ sits AFTER the match-mode icon. -->
							{#if findText}
								<!-- Search label: Clear search -->
								<button class="cmfw-btn cmfw-clear" type="button" data-no-drag="true" aria-label={$_('cmfw.clear')}
									title={$_('cmfw.clear')} onclick={clearFind}>
									<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round"><line x1="5" y1="5" x2="19" y2="19" /><line x1="19" y1="5" x2="5" y2="19" /></svg>
								</button>
							{/if}
						</span>
					</div>
					<span class="cmfw-count" class:cmfw-none={noResults}>{countText}</span>
						<!-- Search label: Previous match (Shift+Enter) -->
						<button bind:this={prevBtn} class="cmfw-btn cmfw-nav" type="button" data-no-drag="true" aria-label={$_('cmfw.nav.previous')}
							title={$_('cmfw.nav.previous')} onclick={() => step(-1)}>
							<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round">
								<path d="M12 19V5" />
								<path d="m5 12 7-7 7 7" />
							</svg>
						</button>
						<!-- Search label: Next match (Enter) -->
						<button bind:this={nextBtn} class="cmfw-btn cmfw-nav" type="button" data-no-drag="true" aria-label={$_('cmfw.nav.next')}
							title={$_('cmfw.nav.next')} onclick={() => step(1)}>
							<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round">
								<path d="M12 5v14" />
								<path d="m19 12-7 7-7-7" />
							</svg>
						</button>
						<!-- 🔍 SEARCH: "find in selection icon" - rendered only while togglable: 3+ selected
						     lines, or scoped search already on (so it can be switched off). Shows the ":On"
						     suffix while scoped; the selection stays selected and only matches inside it
						     are found (↑/↓ move the tracked current match, never the selection). -->
						{#if canToggleInSelection}
							<!-- Search label: Find in Selection: Off (Alt+L) | Find in Selection: On (Alt+L) -->
							<button class="cmfw-btn cmfw-opt cmfw-nav cmfw-state" class:cmfw-on={inSelection} type="button" data-no-drag="true"
								aria-pressed={inSelection}
								aria-label={optTitle('inSelection', inSelection)}
								title={optTitle('inSelection', inSelection)}
								onclick={toggleInSelection}>
								<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round">
									<rect x="4" y="5" width="16" height="14" rx="1" stroke-dasharray="3 2" />
									<line x1="8.5" y1="10" x2="15.5" y2="10" />
									<line x1="8.5" y1="14" x2="12.5" y2="14" />
								</svg>{optState(inSelection)}
							</button>
						{/if}
					<!-- Search label: Close (Esc) -->
					<button class="cmfw-btn" type="button" data-no-drag="true" aria-label={$_('cmfw.close')} title={$_('cmfw.close')}
						onclick={close}>
						<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round"><line x1="5" y1="5" x2="19" y2="19" /><line x1="19" y1="5" x2="5" y2="19" /></svg>
					</button>
					</div>
				{#if shortQueryHint}
					<!-- 🔍 SEARCH: "short query hint" - own row directly under the Find input row, shown after
					     a pause while the query has 1–2 characters: nothing is searched until 3+ characters
					     are typed or Enter / Replace runs it (the count slot stays empty meanwhile). -->
					<!-- Search label: Type more characters or press Enter -->
					<div class="cmfw-hint" data-no-drag="true">{$_('cmfw.find.tooShort')}</div>
				{/if}
				{#if replaceVisible}
					<div class="cmfw-row">
						<div class="cmfw-findwrap">
							<!-- Search label: Replace (placeholder of the replace input) -->
							<input
								bind:value={replaceText}
								class="cmfw-input cmfw-replace"
								type="text"
								placeholder={$_('cmfw.replace.placeholder')}
								aria-label={$_('cmfw.replace.placeholder')}
								spellcheck="false"
								onkeydown={onReplaceKeyDown}
							/>
							<span class="cmfw-incontrols">
								{#if preserveVisible}
									<!-- Search label: Preserve case -->
									<button class="cmfw-btn cmfw-opt" class:cmfw-on={preserveCase} type="button" data-no-drag="true"
										aria-pressed={preserveCase} aria-label={$_('cmfw.replace.preserveCase')} title={$_('cmfw.replace.preserveCase')}
										onclick={() => { preserveCase = !preserveCase; }}>AB</button>
								{/if}
							</span>
						</div>
						<!-- Search label: Replace (Enter in replace field) | locked: Replaced through end of document — change query or edit to continue -->
						<button class="cmfw-btn" type="button" data-no-drag="true" disabled={replaceLock}
							aria-label={$_('cmfw.replace.one')}
							title={$_(replaceLock ? 'cmfw.replace.oneLocked' : 'cmfw.replace.one')}
							onclick={() => runReplace(false)}>
							<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round">
								<line x1="4" y1="20" x2="20" y2="20" /><path d="M16 4v9" /><path d="M13 10l3 3 3-3" />
							</svg>
						</button>
						<!-- Search label: Replace all (Ctrl+Alt+Enter) | locked: All matches replaced — change query or edit to replace again -->
						<button class="cmfw-btn" type="button" data-no-drag="true" disabled={replaceLock}
							aria-label={$_('cmfw.replace.all')}
							title={$_(replaceLock ? 'cmfw.replace.allLocked' : 'cmfw.replace.all')}
							onclick={() => runReplace(true)}>
							<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round">
								<line x1="4" y1="20" x2="20" y2="20" /><path d="M9 4v9" /><path d="M6 10l3 3 3-3" /><path d="M15 4v9" /><path d="M12 10l3 3 3-3" />
							</svg>
						</button>
						<!-- Session undo block: step undo/redo + atomic undo of this replace session. -->
						<span class="cmfw-group-gap" aria-hidden="true"></span>
						<!-- Search label: Undo (Ctrl+Z) | disabled: Nothing to undo -->
						<button class="cmfw-btn" type="button" data-no-drag="true" disabled={!canUndo}
							aria-label={$_('cmfw.replace.undo')} aria-disabled={!canUndo}
							title={$_(canUndo ? 'cmfw.replace.undo' : 'cmfw.replace.undoEmpty')}
							onclick={doUndo}>
							<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round">
								<path d="M9 14 4 9l5-5" /><path d="M4 9h10.5a5.5 5.5 0 0 1 0 11H11" />
							</svg>
						</button>
						<!-- Search label: Redo (Ctrl+Y) | disabled: Nothing to redo -->
						<button class="cmfw-btn" type="button" data-no-drag="true" disabled={!canRedo}
							aria-label={$_('cmfw.replace.redo')} aria-disabled={!canRedo}
							title={$_(canRedo ? 'cmfw.replace.redo' : 'cmfw.replace.redoEmpty')}
							onclick={doRedo}>
							<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round">
								<path d="m15 14 5-5-5-5" /><path d="M20 9H9.5a5.5 5.5 0 0 0 0 11H13" />
							</svg>
						</button>
						<!-- Search label: Undo all replacements (this session) | aria-label: Undo all replacements -->
						<button class="cmfw-btn" type="button" data-no-drag="true" disabled={!sessionRanges.length}
							aria-label={$_('cmfw.replace.undoAll')}
							title={$_('cmfw.replace.undoAllTitle')}
							onclick={undoAllReplacements}>
							<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round">
								<path d="m11 17-5-5 5-5" /><path d="m18 17-5-5 5-5" />
							</svg>
						</button>
					</div>
					{/if}
				</div>
			</div>
			{#if sessionStatus}
				<!-- Replace-session feedback: step counts / end-of-document / wrapped hint. -->
				<div class="cmfw-status" data-no-drag="true">{sessionStatus}</div>
			{/if}
		</div>
	{/if}

<style>
	.cmfw {
		font-family: ui-sans-serif, system-ui, 'Segoe UI', sans-serif;
		line-height: 1;
	}
	.cmfw-dark {
		--cmfw-bg: #252526;
		--cmfw-border: #00bcd4;
		--cmfw-text: #cccccc;
		--cmfw-muted: #8b8b8b;
		--cmfw-input-bg: #313131;
		--cmfw-input-border: #3c3c3c;
		--cmfw-focus: #0078d4;
		--cmfw-hover: #ffffff14;
		--cmfw-opt-on: #0078d466;
		--cmfw-none: #f48771;
	}
	.cmfw-light {
		--cmfw-bg: #ffffff;
		--cmfw-border: #0097b8;
		--cmfw-text: #3b3b3b;
		--cmfw-muted: #616161;
		--cmfw-input-bg: #ffffff;
		--cmfw-input-border: #cecece;
		--cmfw-focus: #0090f1;
		--cmfw-hover: #00000014;
		--cmfw-opt-on: #0090f133;
		--cmfw-none: #e51400;
	}
	.cmfw {
		background: var(--cmfw-bg);
		border-color: var(--cmfw-border);
		color: var(--cmfw-text);
	}
	.cmfw-row {
		display: flex;
		align-items: center;
		gap: 3px;
		padding: 3px 4px;
	}
	.cmfw-col {
		display: flex;
		flex-direction: column;
		gap: 2px;
	}
	.cmfw-grip {
		display: flex;
		color: var(--cmfw-muted);
		padding: 0 0 0 4px;
		cursor: grab;
	}
	.cmfw-grip svg {
		width: 12px;
		height: 12px;
	}
	/* Wrapper carries the fixed width so both rows (find/replace) keep aligned left edges. */
	.cmfw-findwrap {
		position: relative;
		width: 300px;
	}
	/* Option toggles + clear overlay the find input's right side (VS Code layout). Their measured
	   width is published as --cmfw-ctrl-w on the find wrap so the input's right padding clears it. */
	.cmfw-incontrols {
		position: absolute;
		top: 0;
		right: 1px;
		bottom: 0;
		display: flex;
		align-items: center;
		gap: 2px;
	}
	.cmfw-input {
		width: 100%;
		height: 24px;
		/* 109px = controls with every toggle off + clear visible; +3px breathing room. */
		padding: 0 calc(var(--cmfw-ctrl-w, 109px) + 3px) 0 6px;
		border: 1px solid var(--cmfw-input-border);
		border-radius: 2px;
		background: var(--cmfw-input-bg);
		color: var(--cmfw-text);
		font-size: 13px;
		outline: none;
		cursor: text;
	}
	.cmfw-input-find {
		padding-left: 24px;
	}
	.cmfw-history-btn {
		position: absolute;
		top: 2px;
		left: 2px;
		width: 20px;
		height: 20px;
		color: var(--cmfw-muted);
	}
	.cmfw-history-btn:hover {
		color: var(--cmfw-text);
	}
	.cmfw-history-btn svg {
		width: 12px;
		height: 12px;
	}
	.cmfw-history-menu {
		position: absolute;
		top: calc(100% + 4px);
		left: 0;
		width: 100%;
		z-index: 660;
		padding: 4px 0;
		background: var(--cmfw-bg);
		border-color: var(--cmfw-input-border);
		color: var(--cmfw-text);
		cursor: default;
	}
	.cmfw-history-list {
		max-height: 260px;
		overflow-y: auto;
	}
	/* Row hover reveals the favorite-star + delete actions at the end of the row. */
	.cmfw-history-row {
		display: flex;
		align-items: center;
	}
	.cmfw-history-row.cmfw-history-active,
	.cmfw-history-row:hover {
		background: var(--cmfw-hover);
	}
	.cmfw-history-actions {
		display: none;
		align-items: center;
		gap: 1px;
		padding-right: 4px;
		flex: none;
	}
	.cmfw-history-row:hover .cmfw-history-actions {
		display: flex;
	}
	.cmfw-hist-act {
		width: 18px;
		height: 18px;
		color: var(--cmfw-muted);
	}
	.cmfw-hist-act:hover {
		color: var(--cmfw-text);
	}
	.cmfw-hist-act svg {
		width: 12px;
		height: 12px;
	}
	/* Favorite (filled star) uses the DaisyUI warning hue so it reads as gold. */
	.cmfw-hist-star.cmfw-fav {
		color: oklch(var(--wa));
	}
	.cmfw-history-item {
		display: block;
		flex: 1;
		min-width: 0;
		padding: 5px 8px;
		border: none;
		background: transparent;
		color: var(--cmfw-text);
		font-size: 12px;
		line-height: 1.3;
		text-align: left;
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
		cursor: pointer;
	}
	.cmfw-history-item:hover {
		background: transparent;
	}
	.cmfw-history-sep {
		height: 1px;
		margin: 4px 0;
		background: var(--cmfw-input-border);
	}
	.cmfw-history-clear {
		color: var(--cmfw-muted);
	}
	.cmfw-history-clear:hover {
		color: var(--cmfw-text);
	}
	.cmfw-history-empty {
		padding: 6px 8px;
		font-size: 12px;
		color: var(--cmfw-muted);
	}
	/* Gap separating the replace buttons from the undo/redo/undo-all block. */
	.cmfw-group-gap {
		width: 1px;
		height: 16px;
		margin: 0 4px;
		background: var(--cmfw-input-border);
	}
	.cmfw-status {
		padding: 3px 8px;
		font-size: 11px;
		line-height: 1.3;
		color: var(--cmfw-muted);
		border-top: 1px solid var(--cmfw-input-border);
		cursor: default;
	}
	/* Match-mode control: thin separator + mode button (icon) with dropdown, inside the input. */
	.cmfw-match-sep {
		width: 1px;
		height: 14px;
		margin: 0 1px;
		background: var(--cmfw-input-border);
	}
	.cmfw-matchwrap {
		position: relative;
		display: flex;
		align-items: center;
	}
	.cmfw-match-menu {
		top: calc(100% + 6px);
		right: 0;
		left: auto;
		width: 150px;
	}
	.cmfw-match-icon {
		display: inline-block;
		width: 26px;
		margin-right: 8px;
		font-family: ui-monospace, Consolas, monospace;
		font-weight: 600;
		color: var(--cmfw-muted);
	}
	.cmfw-input:focus {
		border-color: var(--cmfw-focus);
	}
	.cmfw-input.cmfw-invalid {
		border-color: var(--cmfw-none);
	}
	/* Replace input only ever hosts the small AB toggle → light padding. */
	.cmfw-input.cmfw-replace {
		padding-right: 28px;
	}
	.cmfw-btn {
		display: flex;
		align-items: center;
		justify-content: center;
		width: 20px;
		height: 20px;
		padding: 0;
		border: none;
		border-radius: 3px;
		background: transparent;
		color: var(--cmfw-text);
		cursor: pointer;
	}
	.cmfw-btn:hover {
		background: var(--cmfw-hover);
	}
	.cmfw-btn:disabled {
		opacity: 0.35;
		cursor: default;
	}
	.cmfw-btn:disabled:hover {
		background: transparent;
	}
	.cmfw-btn svg {
		width: 14px;
		height: 14px;
	}
	.cmfw-opt {
		font-size: 11px;
		font-weight: 600;
		height: 20px;
	}
	.cmfw-regex {
		font-family: ui-monospace, Consolas, monospace;
		font-size: 12px;
	}
	/* State toggles (Aa:On / ab:On / .*:On) size to their text instead of the fixed 20px. */
	.cmfw-opt.cmfw-state {
		width: auto;
		min-width: 20px;
		padding: 0 3px;
		white-space: nowrap;
	}
	/* Active toggles (Aa / ab / .* / AB) get a visible focus-colored border + tint. */
	.cmfw-opt.cmfw-on {
		border: 1px solid var(--cmfw-focus);
		background: var(--cmfw-opt-on);
	}
	/* Prev/next + find-in-selection: larger hit targets with bigger glyphs (after .cmfw-opt
	   so the selection toggle keeps its 24px size over the 20px opt default). */
	.cmfw-nav {
		width: 24px;
		height: 24px;
	}
	.cmfw-nav svg {
		width: 18px;
		height: 18px;
	}
	/* Find in Selection wears the state toggles' ":On" suffix but keeps its 24px box. */
	.cmfw-nav.cmfw-state {
		min-width: 24px;
		gap: 1px;
	}
	.cmfw-clear {
		width: 16px;
		height: 16px;
		color: var(--cmfw-muted);
	}
	.cmfw-clear:hover {
		color: var(--cmfw-text);
	}
	.cmfw-clear svg {
		width: 10px;
		height: 10px;
	}
	.cmfw-count {
		min-width: 48px;
		text-align: center;
		font-size: 12px;
		color: var(--cmfw-muted);
		white-space: nowrap;
	}
	.cmfw-count.cmfw-none {
		color: var(--cmfw-none);
	}
	/* Short-query hint: its own row directly under the Find input row. The text starts where the
	   typed text does (4px row padding + 1px input border + 24px history-chevron inset). */
	.cmfw-hint {
		/* width 0 + min-width 100%: a long translation wraps instead of widening the popup. */
		width: 0;
		min-width: 100%;
		padding: 0 4px 1px 29px;
		font-size: 11px;
		line-height: 1.3;
		color: var(--cmfw-muted);
		cursor: default;
	}
	/* 24×24 hit target (same as .cmfw-nav) inside the old 18px footprint: the negative side
	   margins make the button abut the grip and the find input, so the layout does not shift. */
	.cmfw-toggle-replace {
		display: flex;
		align-items: center;
		justify-content: center;
		width: 24px;
		height: 24px;
		margin: 0 -3px;
		padding: 0;
		border: none;
		background: transparent;
		color: var(--cmfw-muted);
		cursor: pointer;
	}
	.cmfw-toggle-replace:hover {
		color: var(--cmfw-text);
	}
	.cmfw-toggle-replace svg {
		width: 12px;
		height: 12px;
	}
	.cmfw-hidden {
		visibility: hidden;
	}
</style>
