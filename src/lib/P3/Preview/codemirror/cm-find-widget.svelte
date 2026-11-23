<!-- 🔍 SEARCH: "find widget" | "VS Code find" - draggable VS Code-style find/replace popup
     replacing the stock CM6 bottom search panel. Portaled to document.body + position:fixed so
     it can be dragged anywhere over the app (document preview, navbar). Query state and
     find/replace commands come from cm-search.ts (library @codemirror/search); this component
     is pure presentation + drag + preserve-case replace.
-->
<script lang="ts">
	import { onDestroy } from 'svelte';
	import { EditorView } from '@codemirror/view';
	import { syntaxSettings } from './syntax-colors';
	import {
		SearchQuery,
		findNext,
		findPrevious,
		replaceAll,
		replaceNext,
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
	// Plain let on purpose: the captured scope lines never render; they are read on demand by
	// the apply/recount/replace paths. Kept as line numbers so edits can't drift the bounds.
	let scopeLines: { fromLine: number; toLine: number } | null = null;
	let countText = $state('');
	let noResults = $state(false);
	let queryInvalid = $state(false);
	let pos = $state<{ x: number; y: number } | null>(null);

	let rootEl = $state<HTMLDivElement>();
	let findInput = $state<HTMLInputElement>();
	let prevBtn = $state<HTMLButtonElement>();
	let nextBtn = $state<HTMLButtonElement>();
	// Plain lets on purpose: drag bookkeeping, timers and portal anchor, never rendered.
	let dragging = false;
	let dragStart = { px: 0, py: 0, x: 0, y: 0 };
	let applyTimer: ReturnType<typeof setTimeout> | undefined;
	let recountTimer: ReturnType<typeof setTimeout> | undefined;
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

	const COUNT_LIMIT = 1000;
	const APPLY_DEBOUNCE_MS = 400;

	function clamp(v: number, lo: number, hi: number): number {
		return Math.min(Math.max(v, lo), hi);
	}

	/** Selection-scope bounds as doc positions (whole lines), clamped to the live doc. */
	function scopeRange(v: EditorView): { from: number; to: number } | null {
		if (!inSelection || !scopeLines) return null;
		const doc = v.state.doc;
		return {
			from: doc.line(Math.min(scopeLines.fromLine, doc.lines)).from,
			to: doc.line(Math.min(scopeLines.toLine, doc.lines)).to
		};
	}

	/** Toggle "Find in Selection": captures the selection's lines (current line when empty). */
	function toggleInSelection(): void {
		const v = view;
		if (!v) return;
		if (inSelection) {
			inSelection = false;
			scopeLines = null;
		} else {
			const sel = v.state.selection.main;
			scopeLines = {
				fromLine: v.state.doc.lineAt(sel.from).number,
				toLine: v.state.doc.lineAt(sel.to).number
			};
			inSelection = true;
		}
		v.dispatch({ effects: setSearchScope.of(inSelection ? scopeLines : null) });
		applyNow();
	}

	function currentQuery(): SearchQuery | null {
		const search = findText;
		if (!search) return null;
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
		const query = currentQuery();
		if (!query) {
			// Empty/cleared text: drop the query so match highlights disappear immediately.
			v.dispatch({ effects: setSearchQuery.of(new SearchQuery({ search: '' })) });
			countText = '';
			noResults = false;
			return;
		}
		v.dispatch({ effects: setSearchQuery.of(query) });
		const sel = v.state.selection.main;
		// Scoped mode: jump to the first in-scope match at/after the caret (wrap to first).
		const range = scopeRange(v);
		if (range) {
			const matches = collectMatches(v, query, range.from, range.to);
			const onMatch = sel.from !== sel.to && matches.some((m) => m.from === sel.from && m.to === sel.to);
			if (!onMatch && matches.length) {
				const m = matches.find((x) => x.from >= sel.from) ?? matches[0];
				v.dispatch({
					selection: { anchor: m.from, head: m.to },
					effects: EditorView.scrollIntoView(m.from)
				});
			}
			scheduleRecount();
			return;
		}
		// Select + scroll to the first match at/after the caret so the count shows "1 of N".
		const cursor = query.getCursor(v.state, sel.from, v.state.doc.length);
		const onMatch =
			sel.from !== sel.to &&
			(() => {
				for (let step = cursor.next(); !step.done; step = cursor.next())
					if (step.value.from === sel.from && step.value.to === sel.to) return true;
				return false;
			})();
		if (!onMatch) findNext(v);
		scheduleRecount();
	}

	function applyDebounced(): void {
		// Clearing the field applies immediately; typing waits for a pause.
		if (!findText) {
			clearTimeout(applyTimer);
			applyNow();
			return;
		}
		clearTimeout(applyTimer);
		applyTimer = setTimeout(applyNow, APPLY_DEBOUNCE_MS);
	}

	/** Flush a pending debounced query; true when a flush actually applied a new query. */
	function flushQuery(): boolean {
		if (applyTimer === undefined) return false;
		clearTimeout(applyTimer);
		applyTimer = undefined;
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
		const query = currentQuery();
		if (!query) {
			countText = '';
			noResults = false;
			return;
		}
		const sel = v.state.selection.main;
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
			if (current === -1 && step.value.from === sel.from && step.value.to === sel.to) current = n + 1;
			n++;
		}
		noResults = n === 0;
		countText = over
			? `${COUNT_LIMIT}+ results`
			: n === 0
				? 'No results'
				: current > 0
					? `${current} of ${n}`
					: `${n} result${n === 1 ? '' : 's'}`;
	}

	// Editor-side feedback loop: cmSearch()'s update listener routes doc/selection changes here
	// so the count and "current" index stay fresh after next/prev/replace and external edits.
	export function onEditorUpdate(update: { docChanged: boolean; selectionSet: boolean }): void {
		if (open && (update.docChanged || update.selectionSet)) scheduleRecount();
	}

	export function isOpen(): boolean {
		return open;
	}

	export function openFind(withReplace = false): void {
		if (!view) return;
		if (withReplace && !readOnly) showReplace = true;
		if (open) {
			findInput?.focus();
			return;
		}
		// Prefill from selection like VS Code (short, single-line selections only).
		const sel = view.state.selection.main;
		if (!sel.empty && sel.to - sel.from <= 200) {
			const text = view.state.sliceDoc(sel.from, sel.to);
			if (text && !text.includes('\n')) findText = text;
		}
		open = true;
		onOpenChange(true);
		clearTimeout(applyTimer);
		applyTimer = undefined;
		applyNow();
	}

	export function close(): void {
		if (!open) return;
		open = false;
		onOpenChange(false);
		noResults = false;
		countText = '';
		inSelection = false;
		scopeLines = null;
		clearTimeout(applyTimer);
		applyTimer = undefined;
		// Match highlights follow the query; clear it (and any selection scope) so nothing is
		// left painted.
		view?.dispatch({
			effects: [setSearchScope.of(null), setSearchQuery.of(new SearchQuery({ search: '' }))]
		});
		view?.focus();
	}

	export function next(): void {
		if (!open || !view) return;
		// A just-typed pending query flushes and lands on its first match; Enter again steps.
		if (flushQuery()) return;
		if (!currentQuery()) return;
		if (scopeRange(view)) stepScoped(1);
		else findNext(view);
	}

	export function prev(): void {
		if (!open || !view) return;
		if (flushQuery()) return;
		if (!currentQuery()) return;
		if (scopeRange(view)) stepScoped(-1);
		else findPrevious(view);
	}

	/** In-scope Enter/Shift+Enter stepping: the library commands don't know about the scope. */
	function stepScoped(direction: 1 | -1): void {
		const v = view;
		const query = currentQuery();
		if (!v || !query) return;
		const range = scopeRange(v);
		if (!range) return;
		const matches = collectMatches(v, query, range.from, range.to);
		if (!matches.length) return;
		const sel = v.state.selection.main;
		let idx = matches.findIndex((m) => m.from === sel.from && m.to === sel.to);
		if (idx === -1) {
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
		const m = matches[idx];
		v.dispatch({
			selection: { anchor: m.from, head: m.to },
			effects: EditorView.scrollIntoView(m.from)
		});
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

	/** Preserve-case (and scoped) replacement: match collection honors the selection scope. */
	function replacePreserving(all: boolean): void {
		const v = view;
		const query = currentQuery();
		if (!v || !query) return;
		flushQuery();
		const range = scopeRange(v);
		const matches = collectMatches(v, query, range?.from ?? 0, range?.to ?? v.state.doc.length);
		if (!matches.length) return;
		const sel = v.state.selection.main;
		const insertFor = (m: CursorMatch): string => {
			const raw = replacementFor(m);
			return preserveCase ? preserveCaseOf(v.state.sliceDoc(m.from, m.to), raw) : raw;
		};
		if (all) {
			const changes = matches.map((m) => ({ from: m.from, to: m.to, insert: insertFor(m) }));
			v.dispatch({ changes, userEvent: 'input.replace.all' });
		} else {
			// Current selected match if any, else the first match at/after the caret.
			let m = matches.find((x) => x.from === sel.from && x.to === sel.to);
			if (!m) m = matches.find((x) => x.from >= sel.from) ?? matches[0];
			const matched = v.state.sliceDoc(m.from, m.to);
			const insert = insertFor(m);
			// Select the following match (positions in the post-change doc).
			const delta = insert.length - (m.to - m.from);
			const after = matches.find((x) => x.from >= m.to);
			const target = after
				? { from: after.from + delta, to: after.to + delta }
				:	{ from: matches[0].from, to: matches[0].to };
			v.dispatch({
				changes: { from: m.from, to: m.to, insert },
				selection: { anchor: target.from, head: target.to },
				effects: EditorView.scrollIntoView(target.from),
				userEvent: 'input.replace'
			});
		}
		scheduleRecount();
	}

	function runReplace(all: boolean): void {
		if (!view || !currentQuery()) return;
		// The library replace commands ignore the selection scope → route through the
		// in-widget replacement whenever a scope (or preserve-case) is active.
		if (preserveCase || (view && scopeRange(view))) replacePreserving(all);
		else if (all) replaceAll(view);
		else replaceNext(view);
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
		applyDebounced();
	});

	function onRootKeyDown(e: KeyboardEvent): void {
		if (e.key === 'Escape') {
			e.preventDefault();
			e.stopPropagation();
			close();
		} else if (e.altKey && !e.ctrlKey && !e.metaKey) {
			const k = e.key.toLowerCase();
			if (k === 'c' || k === 'w' || k === 'r' || k === 'l') {
				e.preventDefault();
				if (k === 'c') caseSensitive = !caseSensitive;
				else if (k === 'w') wholeWord = !wholeWord;
				else if (k === 'l') toggleInSelection();
				else regexp = !regexp;
			}
		}
	}

	function onFindKeyDown(e: KeyboardEvent): void {
		if (e.key === 'Enter') {
			e.preventDefault();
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
	<div
		bind:this={rootEl}
		use:portal
		class="cmfw fixed z-[650] rounded-md border shadow-lg select-none cursor-grab text-[13px]"
		class:cmfw-dark={dark}
		class:cmfw-light={!dark}
		style={pos ? `left:${pos.x}px; top:${pos.y}px;` : 'left:-9999px; top:0;'}
		role="search"
		aria-label="Find in file"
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
			<button
				class="cmfw-toggle-replace"
				class:cmfw-hidden={readOnly}
				type="button"
				data-no-drag="true"
				aria-label={replaceVisible ? 'Hide replace (Ctrl+H)' : 'Toggle replace (Ctrl+H)'}
				title={replaceVisible ? 'Hide replace (Ctrl+H)' : 'Toggle replace (Ctrl+H)'}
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
					     the count sits outside, right after the input. -->
					<div class="cmfw-findwrap">
						<input
							bind:this={findInput}
							bind:value={findText}
							class="cmfw-input"
							class:cmfw-invalid={queryInvalid}
							type="text"
							placeholder="Find"
							aria-label="Find"
							spellcheck="false"
							onkeydown={onFindKeyDown}
						/>
						<span class="cmfw-incontrols">
							<button class="cmfw-btn cmfw-opt" class:cmfw-on={caseSensitive} type="button" data-no-drag="true"
								aria-pressed={caseSensitive} aria-label="Match case (Alt+C)" title="Match case (Alt+C)"
								onclick={() => { caseSensitive = !caseSensitive; }}>Aa</button>
							<button class="cmfw-btn cmfw-opt" class:cmfw-on={wholeWord} type="button" data-no-drag="true"
								aria-pressed={wholeWord} aria-label="Match whole word (Alt+W)" title="Match whole word (Alt+W)"
								onclick={() => { wholeWord = !wholeWord; }}>ab</button>
							<button class="cmfw-btn cmfw-opt cmfw-regex" class:cmfw-on={regexp} type="button" data-no-drag="true"
								aria-pressed={regexp} aria-label="Use regular expression (Alt+R)" title="Use regular expression (Alt+R)"
								onclick={() => { regexp = !regexp; }}>.*</button>
							{#if findText}
								<button class="cmfw-btn cmfw-clear" type="button" data-no-drag="true" aria-label="Clear find text"
									title="Clear find text" onclick={clearFind}>
									<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round"><line x1="5" y1="5" x2="19" y2="19" /><line x1="19" y1="5" x2="5" y2="19" /></svg>
								</button>
							{/if}
						</span>
					</div>
					<span class="cmfw-count" class:cmfw-none={noResults}>{countText}</span>
					<button bind:this={prevBtn} class="cmfw-btn cmfw-nav" type="button" data-no-drag="true" aria-label="Previous match (Shift+Enter)"
						title="Previous match (Shift+Enter)" onclick={() => step(-1)}>
						<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round">
							<path d="M12 19V5" />
							<path d="m5 12 7-7 7 7" />
						</svg>
					</button>
					<button bind:this={nextBtn} class="cmfw-btn cmfw-nav" type="button" data-no-drag="true" aria-label="Next match (Enter)"
						title="Next match (Enter)" onclick={() => step(1)}>
						<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round">
							<path d="M12 5v14" />
							<path d="m19 12-7 7-7-7" />
						</svg>
					</button>
					<button class="cmfw-btn cmfw-opt cmfw-nav" class:cmfw-on={inSelection} type="button" data-no-drag="true"
						aria-pressed={inSelection} aria-label="Find in Selection (Alt+L)" title="Find in Selection (Alt+L)"
						onclick={toggleInSelection}>
						<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round">
							<rect x="4" y="5" width="16" height="14" rx="1" stroke-dasharray="3 2" />
							<line x1="8.5" y1="10" x2="15.5" y2="10" />
							<line x1="8.5" y1="14" x2="12.5" y2="14" />
						</svg>
					</button>
					<button class="cmfw-btn" type="button" data-no-drag="true" aria-label="Close (Esc)" title="Close (Esc)"
						onclick={close}>
						<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round"><line x1="5" y1="5" x2="19" y2="19" /><line x1="19" y1="5" x2="5" y2="19" /></svg>
					</button>
				</div>
				{#if replaceVisible}
					<div class="cmfw-row">
						<div class="cmfw-findwrap">
							<input
								bind:value={replaceText}
								class="cmfw-input cmfw-replace"
								type="text"
								placeholder="Replace"
								aria-label="Replace"
								spellcheck="false"
								onkeydown={onReplaceKeyDown}
							/>
							<span class="cmfw-incontrols">
								{#if preserveVisible}
									<button class="cmfw-btn cmfw-opt" class:cmfw-on={preserveCase} type="button" data-no-drag="true"
										aria-pressed={preserveCase} aria-label="Preserve case" title="Preserve case"
										onclick={() => { preserveCase = !preserveCase; }}>AB</button>
								{/if}
							</span>
						</div>
						<button class="cmfw-btn" type="button" data-no-drag="true" aria-label="Replace (Enter in replace field)"
							title="Replace (Enter in replace field)" onclick={() => runReplace(false)}>
							<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round">
								<line x1="4" y1="20" x2="20" y2="20" /><path d="M16 4v9" /><path d="M13 10l3 3 3-3" />
							</svg>
						</button>
						<button class="cmfw-btn" type="button" data-no-drag="true" aria-label="Replace all (Ctrl+Alt+Enter)"
							title="Replace all (Ctrl+Alt+Enter)" onclick={() => runReplace(true)}>
							<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round">
								<line x1="4" y1="20" x2="20" y2="20" /><path d="M9 4v9" /><path d="M6 10l3 3 3-3" /><path d="M15 4v9" /><path d="M12 10l3 3 3-3" />
							</svg>
						</button>
					</div>
				{/if}
			</div>
		</div>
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
		--cmfw-hover: #ffffff1a;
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
	/* Option toggles + clear overlay the find input's right side (VS Code layout). */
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
		padding: 0 88px 0 6px;
		border: 1px solid var(--cmfw-input-border);
		border-radius: 2px;
		background: var(--cmfw-input-bg);
		color: var(--cmfw-text);
		font-size: 13px;
		outline: none;
		cursor: text;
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
	.cmfw-toggle-replace {
		display: flex;
		align-items: center;
		justify-content: center;
		width: 16px;
		height: 16px;
		margin: 0 1px;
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
