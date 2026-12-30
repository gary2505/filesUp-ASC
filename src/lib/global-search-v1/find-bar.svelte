<script lang="ts">
  // src/lib/global-search-v1/find-bar.svelte
  // Ftop Find + Replace rows. Find searches the FOLDER scope — Aa / ab / .* toggles
  // drive the global search; ↑↓ navigate GLOBAL results across files (NOT the CM
  // in-file find, which lives in Fright). Replace (v2) acts on the SELECTED file only
  // through the widget's replace session; the affected file is named in the button.
  // The chevron inside the Find input lists the recent searches (same store and rules
  // as the CM find widget's history: cm-find-history.ts).
  import { onDestroy, tick, type Snippet } from 'svelte';
  import { _ } from 'svelte-i18n';
  import Input from '$lib/ui/tpl/input.svelte';
  import XIcon from '$lib/ui/icons/x.svelte';
  import ArrowUpIcon from '$lib/ui/icons/arrow-up.svelte';
  import ArrowDownIcon from '$lib/ui/icons/arrow-down.svelte';
  import ChevronDownIcon from '$lib/ui/icons/chevron-down.svelte';
  import StarIcon from '$lib/ui/icons/star.svelte';
  import { MATCH_MODE_ICON, type MatchMode } from '$lib/P3/Preview/codemirror/cm-match-mode';
  import {
    type FindHistoryItem,
    loadFindHistory,
    recordFindTerm,
    saveFindHistory
  } from '$lib/P3/Preview/codemirror/cm-find-history';
  import Popup from '$lib/ui/tpl/popup.svelte';
  import { clickOutside } from '$lib/shared/clickOutside';
  import { basenameOf } from './path-utils';
  import { trackOverlayWidth } from './input-overlay';

  type Props = {
    query: string;
    caseSensitive: boolean;
    wholeWord: boolean;
    useRegex: boolean;
    /** Contains / Starts with / Ends with — Text search only (same modes as the CM find widget). */
    matchMode: MatchMode;
    disabled: boolean;
    /** Refresh / Clear result buttons shared with Quick mode (rendered after the input). */
    resultActions?: Snippet;
    canNav: boolean;
    onNav(dir: 1 | -1): void;
    /** Enter in the Find input: run the current query now (past the debounce and the minimum length). */
    onRunNow(): void;
    /** Replace row revealed (Ctrl+H / chevron; Ctrl+F hides it). Always toggleable: the
     *  row is ready in every mode; the Replace-all button itself stays guarded. */
    showReplace: boolean;
    onToggleReplace(): void;
    /** Match mode enabled: it applies only while the Text search mode is active. */
    canMatchMode: boolean;
    /** Replace row (v2): */
    replaceText: string;
    /** Selected file can be replaced (previewable + fully loaded). */
    canReplace: boolean;
    /** Replace target file name, shown in the button so the affected file is explicit. */
    replaceTarget: string;
    /** An undoable replace session exists for the current preview. */
    canUndo: boolean;
    onReplaceAll(): void;
    onUndoReplace(): void;
  };

  let {
    query = $bindable(''),
    caseSensitive = $bindable(false),
    wholeWord = $bindable(false),
    useRegex = $bindable(false),
    matchMode = $bindable<MatchMode>('contains'),
    disabled,
    resultActions,
    canNav,
    onNav,
    onRunNow,
    showReplace,
    onToggleReplace,
    canMatchMode,
    replaceText = $bindable(''),
    canReplace,
    replaceTarget,
    canUndo,
    onReplaceAll,
    onUndoReplace
  }: Props = $props();

  let matchMenuOpen = $state(false);
  // ---- Recent searches (same store + rules as the CM find widget) -------------------
  // Items keep a favorite flag; favorites survive the 20-item recency trim.
  const HISTORY_STORAGE_KEY = 'filesup.globalSearch.findHistory';
  let history = $state<FindHistoryItem[]>([]);
  let historyOpen = $state(false);
  let historyActiveIdx = $state(-1);
  /** The chevron the history popup anchors to (the list opens beside the icon, tops
   *  aligned). tpl Popup portals the list over the search popup — an inline absolute
   *  list is clipped by the popup's scroll body. */
  let historyAnchor: HTMLElement | null = $state(null);
  /** When dismissal came from a pointer outside the popup (the chevron itself, any
   *  input of the search popup), that click is already answered — the chevron's own
   *  click must not immediately reopen the list. */
  let outsideClosedAt = 0;
  /** Match mode: Text search only, and locked while Whole word is on (it implies Contains). */
  const canPickMatchMode = $derived(canMatchMode && !wholeWord);
  const replaceAllLabel = $derived(replaceTarget
    ? $_('gs.replace.allIn' /* Replace all matches in {name} */, { values: { name: basenameOf(replaceTarget) } })
    : $_('gs.replace.all'));

  // 🔍 SEARCH: "find option state labels" - Aa/ab/.* toggles show a translated ":On" suffix
  // while on and a per-state tooltip (i18n keys gs.opt.*).
  const OPT_TITLE = {
    caseSensitive: ['gs.opt.matchCase.off', 'gs.opt.matchCase.on'],
    wholeWord: ['gs.opt.wholeWord.off', 'gs.opt.wholeWord.on'],
    useRegex: ['gs.opt.regex.off', 'gs.opt.regex.on']
  } as const;
  function optState(on: boolean): string {
    return on ? $_('gs.opt.on') : '';
  }
  function optTitle(opt: keyof typeof OPT_TITLE, on: boolean): string {
    return $_(on ? OPT_TITLE[opt][1] : OPT_TITLE[opt][0]);
  }

  /** The tpl Input renders the id on the native input; ref-binding isn't exposed. */
  function findInput(): HTMLInputElement | null {
    return document.getElementById('gs-find-input') as HTMLInputElement | null;
  }

  export function focus(): void {
    const el = findInput();
    el?.focus();
    el?.select();
  }

  function closeHistoryMenu(): void {
    historyOpen = false;
    historyActiveIdx = -1;
  }

  function toggleHistoryMenu(): void {
    if (Date.now() - outsideClosedAt < 250) return;
    if (historyOpen) {
      closeHistoryMenu();
    } else {
      history = loadFindHistory(HISTORY_STORAGE_KEY);
      historyActiveIdx = -1;
      matchMenuOpen = false;
      historyOpen = true;
    }
    // ↑↓ / Enter for the list are handled by the Find input: keep the focus there.
    findInput()?.focus();
  }

  /** Records against the STORED list: it is only loaded into the component when the list opens. */
  function recordHistory(term: string): void {
    const stored = loadFindHistory(HISTORY_STORAGE_KEY);
    const next = recordFindTerm(stored, term);
    if (next === stored) return;
    saveFindHistory(HISTORY_STORAGE_KEY, next);
  }

  function selectHistoryItem(term: string): void {
    closeHistoryMenu();
    query = term;
    recordHistory(term);
    // The new query re-arms the search debounce: run right after that effect pass.
    void tick().then(() => onRunNow());
    findInput()?.focus();
  }

  function toggleFavorite(term: string): void {
    history = history.map((h) => (h.term === term ? { ...h, fav: !h.fav } : h));
    saveFindHistory(HISTORY_STORAGE_KEY, history);
    findInput()?.focus();
  }

  function removeHistoryItem(term: string): void {
    history = history.filter((h) => h.term !== term);
    saveFindHistory(HISTORY_STORAGE_KEY, history);
    if (historyActiveIdx >= history.length) historyActiveIdx = history.length - 1;
    findInput()?.focus();
  }

  function clearHistory(): void {
    history = [];
    saveFindHistory(HISTORY_STORAGE_KEY, []);
    closeHistoryMenu();
    findInput()?.focus();
  }

  function toggleMatchMenu(): void {
    closeHistoryMenu();
    matchMenuOpen = !matchMenuOpen;
  }

  // Esc closes the list alone. Captured on window: the popup's own Escape handler listens
  // on the document and would otherwise close the whole search.
  $effect(() => {
    if (!historyOpen) return;
    const onEscape = (e: KeyboardEvent): void => {
      if (e.key !== 'Escape') return;
      e.preventDefault();
      e.stopPropagation();
      closeHistoryMenu();
      findInput()?.focus();
    };
    window.addEventListener('keydown', onEscape, true);
    return () => window.removeEventListener('keydown', onEscape, true);
  });

  // Dismiss on pointerdown / contextmenu outside the portaled list. The tpl handles its
  // own overlay, but the search popup paints above that overlay (z-50 over z-40), so its
  // clicks — inputs included — and right-clicks never reach the tpl. This capture handler
  // answers them; inside the list nothing is dismissed (star / × keep working).
  $effect(() => {
    if (!historyOpen) return;
    const outside = (target: EventTarget | null): boolean => {
      const el = target instanceof Element ? target : null;
      if (el?.closest('#gs-find-history-popup')) return false;
      closeHistoryMenu();
      outsideClosedAt = Date.now();
      return true;
    };
    const onPointerDown = (e: PointerEvent): void => {
      outside(e.target);
    };
    const onContextMenu = (e: MouseEvent): void => {
      if (outside(e.target)) e.preventDefault();
    };
    window.addEventListener('pointerdown', onPointerDown, true);
    window.addEventListener('contextmenu', onContextMenu, true);
    return () => {
      window.removeEventListener('pointerdown', onPointerDown, true);
      window.removeEventListener('contextmenu', onContextMenu, true);
    };
  });

  // Leaving (popup closed, Quick mode replaces the Find bar) records the query like the widget.
  onDestroy(() => recordHistory(query));

  // Clear (x) inside the Find input: empties the query and returns focus to the field.
  function clearFind(): void {
    query = '';
    focus();
  }

  function setMatchMode(mode: MatchMode): void {
    matchMode = mode;
    matchMenuOpen = false;
    findInput()?.focus();
  }

  // Whole word only pairs with the Contains match mode (Starts/Ends already wrap the term in
  // word boundaries): turning it on falls back to Contains and locks the control; turning it
  // off restores the mode that was active before.
  let matchModeBeforeWholeWord: MatchMode | null = null;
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

  function onInputKeydown(e: KeyboardEvent): void {
    // History list open: ↑↓ move its highlight and Enter picks that row; the results
    // navigation waits until the list is closed.
    if (historyOpen && (e.key === 'ArrowDown' || e.key === 'ArrowUp')) {
      e.preventDefault();
      if (history.length > 0) {
        historyActiveIdx =
          e.key === 'ArrowDown'
            ? historyActiveIdx < history.length - 1
              ? historyActiveIdx + 1
              : 0
            : historyActiveIdx > 0
              ? historyActiveIdx - 1
              : history.length - 1;
      }
      return;
    }
    if (e.key === 'ArrowDown') {
      e.preventDefault();
      if (canNav) onNav(1);
    } else if (e.key === 'ArrowUp') {
      e.preventDefault();
      if (canNav) onNav(-1);
    } else if (e.key === 'Enter' && !e.isComposing && e.keyCode !== 229) {
      // Runs the query at once. The Enter that confirms an IME composition is not a
      // search command, and a result keeps its own Enter (the handler lives on this input).
      e.preventDefault();
      if (historyOpen && historyActiveIdx >= 0 && historyActiveIdx < history.length) {
        selectHistoryItem(history[historyActiveIdx].term);
        return;
      }
      closeHistoryMenu();
      recordHistory(query);
      onRunNow();
    }
  }

  function onReplaceKeydown(e: KeyboardEvent): void {
    if (e.key === 'Enter') {
      e.preventDefault();
      if (canReplace) onReplaceAll();
    }
  }
</script>

<div class="flex items-center gap-1 rounded-md bg-base-100 px-2 py-1">
  <!-- Replace chevron (VS Code layout): right = collapsed, down = Replace row shown.
       Never disabled — a wildcard auto-switch to Files mode must not dead-end the click. -->
  <!-- Search label: Toggle Replace to Show replace (Ctrl+H) | Hide replace (Ctrl+H) -->
  <button
    type="button"
    class="btn btn-ghost btn-xs h-6 min-h-6 w-6 px-1 shadow-none text-base-content/70"
    aria-expanded={showReplace}
    aria-label={$_(showReplace ? 'gs.replace.hide' /* Hide replace (Ctrl+H) */ : 'gs.replace.toggle' /* Toggle Replace to Show replace (Ctrl+H) */)}
    title={$_(showReplace ? 'gs.replace.hide' /* Hide replace (Ctrl+H) */ : 'gs.replace.toggle' /* Toggle Replace to Show replace (Ctrl+H) */)}
    onclick={onToggleReplace}
  >
    <svg class="icon-app-md shrink-0 transition-transform {showReplace ? '' : '-rotate-90'}" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.5" aria-hidden="true"><path d="m6 9 6 6 6-6" /></svg>
  </button>
  <div class="min-w-0 flex-1">
    <!-- Option toggles + match mode + clear live INSIDE the Find input (VS Code layout,
         same as the CM find widget): absolute overlay on its right end; the input's right
         padding keeps typed text clear of them: the toggles widen with their ":On" suffix
         (and per language), so it tracks the measured overlay width (--gs-ctrl-w). Plain
         text input on purpose — type="search" would render a native clear button under
         the overlay. -->
    <!-- clickOutside keeps only the inline match-mode menu: the history list portals
         outside this node, so a click inside it is "outside" here — its dismissal is
         the window capture handler below. -->
    <div
      class="relative [&>input]:pr-[var(--gs-ctrl-w,11rem)] [&>input]:pl-8"
      use:clickOutside={() => (matchMenuOpen = false)}
    >
      <Input
        id="gs-find-input"
        type="text"
        bind:value={query}
        ariaLabel={$_('gs.findPlaceholder' /* Find */)}
        placeholder={$_('gs.findPlaceholder' /* Find */)}
        {disabled}
        initialFocus
        oninput={closeHistoryMenu}
        onkeydown={onInputKeydown}
      />
      <!-- Recent searches: a chevron INSIDE the Find input's left end (same as the CM find
           widget's history chevron); the input's left padding keeps typed text clear of it. -->
      <div class="pointer-events-none absolute inset-y-0 left-1 flex items-center">
        <!-- Search label: Search history (tooltip + aria-label) -->
        <button
          type="button"
          bind:this={historyAnchor}
          class="btn btn-ghost btn-xs h-6 min-h-6 w-6 px-0 shadow-none pointer-events-auto {historyOpen ? 'bg-primary/20 text-primary' : 'text-base-content/70'}"
          aria-haspopup="dialog"
          aria-expanded={historyOpen}
          aria-controls={historyOpen ? 'gs-find-history-popup' : undefined}
          aria-label={$_('gs.history.open')}
          title={$_('gs.history.open')}
          disabled={disabled}
          onclick={toggleHistoryMenu}
        >
          <ChevronDownIcon title="" />
        </button>
      </div>
      <!-- Search label: Recent searches (popup title + menu aria-label) | No recent searches -->
      <!-- tpl Popup anchored to the chevron (placement right: the list's left edge sits
           4px right of the icon, tops aligned — it opens beside the icon, never covering
           it): portals OVER the search popup, compact draggable header, Esc / outside
           click / right-click close. Keyboard ↑↓ / Enter stay on the input (trapFocus
           false). [&_.btn]:[font-size:inherit] keeps DaisyUI btn sizes at the root
           cascade — the portal lands outside the search popup's own font root (the
           text-sm wrapper does the same for the rows). -->
      <Popup
        id="gs-find-history-popup"
        bind:open={historyOpen}
        title={$_('gs.history.menu')}
        compact
        trapFocus={false}
        width="360px"
        anchorEl={historyAnchor}
        placement="right"
        bodyClass="!p-1 [&_.btn]:[font-size:inherit]"
        onClose={closeHistoryMenu}
      >
        <div class="text-sm" role="menu" aria-label={$_('gs.history.menu')}>
          {#if history.length === 0}
            <div class="px-3 py-1.5 text-base-content/60">{$_('gs.history.empty')}</div>
          {:else}
            {#each history as item, idx (item.term)}
              <!-- The row is the search term; star (favorite) + × (delete) show on row hover only. -->
              <div class="group flex items-center {idx === historyActiveIdx ? 'bg-base-200' : 'hover:bg-base-200'}">
                <button
                  type="button"
                  role="menuitem"
                  class="min-w-0 flex-1 truncate px-3 py-1.5 text-left"
                  title={item.term}
                  onclick={() => selectHistoryItem(item.term)}
                >
                  {item.term}
                </button>
                <span class="hidden shrink-0 items-center gap-0.5 pr-1 group-hover:flex">
                  <!-- Search label: Add to favorites | Remove from favorites -->
                  <button
                    type="button"
                    class="btn btn-ghost btn-xs h-6 min-h-6 w-6 px-0 shadow-none {item.fav ? 'text-warning' : 'text-base-content/60'}"
                    aria-pressed={item.fav}
                    aria-label={$_(item.fav ? 'gs.history.removeFavorite' : 'gs.history.addFavorite')}
                    title={$_(item.fav ? 'gs.history.removeFavorite' : 'gs.history.addFavorite')}
                    onclick={() => toggleFavorite(item.term)}
                  >
                    <StarIcon size={12} filled={item.fav} title="" />
                  </button>
                  <!-- Search label: Delete (tooltip) | Delete from history (aria-label) -->
                  <button
                    type="button"
                    class="btn btn-ghost btn-xs h-6 min-h-6 w-6 px-0 shadow-none text-base-content/60"
                    aria-label={$_('gs.history.deleteAria')}
                    title={$_('common.delete')}
                    onclick={() => removeHistoryItem(item.term)}
                  >
                    <XIcon size={12} title="" />
                  </button>
                </span>
              </div>
            {/each}
            <div class="my-1 h-px bg-base-300" role="separator"></div>
            <!-- Search label: Clear history -->
            <button
              type="button"
              role="menuitem"
              class="block w-full px-3 py-1.5 text-left text-base-content/60 hover:bg-base-200 hover:text-base-content"
              onclick={clearHistory}
            >
              {$_('gs.history.clear')}
            </button>
          {/if}
        </div>
      </Popup>
      <div use:trackOverlayWidth={'--gs-ctrl-w'} class="pointer-events-none absolute inset-y-0 right-1 flex items-center gap-0.5" role="group" aria-label={$_('gs.findOptions' /* Find options */)}>
        <button
          type="button"
          class="btn btn-ghost btn-xs h-6 min-h-6 px-1.5 font-semibold whitespace-nowrap shadow-none {caseSensitive ? 'bg-primary/20 text-primary' : 'text-base-content/70'} pointer-events-auto"
          aria-pressed={caseSensitive}
          aria-label={optTitle('caseSensitive', caseSensitive)}
          title={optTitle('caseSensitive', caseSensitive)}
          onclick={() => (caseSensitive = !caseSensitive)}>Aa{optState(caseSensitive)}</button
        >
        <button
          type="button"
          class="btn btn-ghost btn-xs h-6 min-h-6 px-1.5 font-semibold whitespace-nowrap shadow-none {wholeWord ? 'bg-primary/20 text-primary' : 'text-base-content/70'} pointer-events-auto"
          aria-pressed={wholeWord}
          aria-label={optTitle('wholeWord', wholeWord)}
          title={optTitle('wholeWord', wholeWord)}
          onclick={toggleWholeWord}>ab{optState(wholeWord)}</button
        >
        <button
          type="button"
          class="btn btn-ghost btn-xs h-6 min-h-6 px-1.5 font-mono whitespace-nowrap shadow-none {useRegex ? 'bg-primary/20 text-primary' : 'text-base-content/70'} pointer-events-auto"
          aria-pressed={useRegex}
          aria-label={optTitle('useRegex', useRegex)}
          title={optTitle('useRegex', useRegex)}
          onclick={() => (useRegex = !useRegex)}>.*{optState(useRegex)}</button
        >
        <span class="mx-1 h-4 w-px bg-base-300" aria-hidden="true"></span>
        <!-- Match mode: drops below the input, right-aligned to its control. -->
        <div class="pointer-events-auto relative flex items-center">
          <button
            type="button"
            class="btn btn-ghost btn-xs h-6 min-h-6 px-1.5 font-mono shadow-none {matchMode !== 'contains' ? 'bg-primary/20 text-primary' : 'text-base-content/70'} {canPickMatchMode ? '' : 'btn-disabled opacity-50'}"
            aria-haspopup="menu"
            aria-expanded={matchMenuOpen}
            aria-label="{$_('gs.matchMode' /* Match mode */)}: {$_(`gs.match.${matchMode}`)}"
            title="{$_('gs.matchMode' /* Match mode */)}: {$_(`gs.match.${matchMode}`)}"
            disabled={!canPickMatchMode}
            onclick={toggleMatchMenu}
          >
            {MATCH_MODE_ICON[matchMode]}
          </button>
          {#if matchMenuOpen}
            <div
              class="absolute right-0 top-full z-50 mt-1 w-max min-w-36 rounded-lg border border-base-300 bg-base-100 py-1 shadow-lg"
              role="menu"
              aria-label={$_('gs.matchMode' /* Match mode */)}
            >
              {#each Object.entries(MATCH_MODE_ICON) as [mode, icon] (mode)}
                {@const label = $_(`gs.match.${mode}`)}
                <button
                  type="button"
                  role="menuitemradio"
                  aria-checked={matchMode === mode}
                  title={label}
                  class="flex w-full items-center gap-2 px-3 py-1.5 text-left whitespace-nowrap hover:bg-base-200 {matchMode === mode ? 'bg-primary/20 text-primary' : ''}"
                  onclick={() => setMatchMode(mode as MatchMode)}
                >
                  <span class="w-7 shrink-0 font-mono {matchMode === mode ? '' : 'text-base-content/70'}" aria-hidden="true">{icon}</span>
                  <span>{label}</span>
                </button>
              {/each}
            </div>
          {/if}
        </div>
        <!-- Clear ✕ sits AFTER the match-mode control (same order as the CM find widget);
             32×32 hit target inside the 40px input row. -->
        {#if query}
          <!-- Search label: Clear find text (tooltip + aria-label) -->
          <button
            type="button"
            class="btn btn-ghost btn-xs h-8 min-h-8 w-8 px-0 shadow-none text-base-content/70 pointer-events-auto"
            aria-label={$_('gs.find.clear' /* Clear find text */)}
            title={$_('gs.find.clear' /* Clear find text */)}
            onclick={clearFind}
          >
            <XIcon size={12} title="" />
          </button>
        {/if}
      </div>
    </div>
  </div>

  <!-- Result-action cluster (Refresh / Clear / ↑↓). Clear and the ↑↓ pair render only
       once results exist (a fresh popup shows no dead icons); Refresh always. The FIXED
       108px width keeps the Find input's right end vertically aligned with the header
       row's folder-input end in both states: the header's three 32px buttons + two 8px
       gaps span 120px from its input's end, and the 4px row gap + this 108px cluster +
       the row's 8px right padding span the same 120px. -->
  <div class="flex w-[108px] shrink-0 items-center justify-end gap-1">
    {#if resultActions}
      <div class="flex shrink-0 items-center gap-0.5">
        {@render resultActions()}
      </div>
    {/if}
    {#if canNav}
      <div class="flex shrink-0 items-center gap-0.5">
        <button
          type="button"
          class="btn btn-ghost btn-xs h-6 min-h-6 px-1 shadow-none text-base-content/70"
          aria-label={$_('gs.nav.prev' /* Previous result */)}
          title={$_('gs.nav.prev' /* Previous result */)}
          onclick={() => onNav(-1)}
        >
          <ArrowUpIcon title="" />
        </button>
        <button
          type="button"
          class="btn btn-ghost btn-xs h-6 min-h-6 px-1 shadow-none text-base-content/70"
          aria-label={$_('gs.nav.next' /* Next result */)}
          title={$_('gs.nav.next' /* Next result */)}
          onclick={() => onNav(1)}
        >
          <ArrowDownIcon title="" />
        </button>
      </div>
    {/if}
  </div>
</div>

<!-- Replace row: operates on the SELECTED preview file only (fix #4); shown whenever
     the chevron / Ctrl+H revealed it (any mode — the Replace-all button stays guarded).
     Uses the CURRENT Find options (Aa/ab/.*) across
     the entire selected file; the target file name is always visible on the button and
     the file stays unsaved until an explicit save (Ctrl+S in the editor or header Save). -->
{#if showReplace}
<div class="flex items-center gap-1 rounded-md bg-base-100 px-2 py-1">
  <!-- Spacer = chevron width: keeps the Replace input aligned under the Find input. -->
  <span class="w-6 shrink-0" aria-hidden="true"></span>
  <div class="min-w-0 flex-1">
    <Input
      id="gs-replace-input"
      type="text"
      bind:value={replaceText}
      ariaLabel={$_('gs.replace.placeholder' /* Replace with */)}
      placeholder={$_('gs.replace.placeholder' /* Replace with */)}
      onkeydown={onReplaceKeydown}
    />
  </div>
  <div class="flex shrink-0 items-center gap-1">
    <button
      type="button"
      class="btn btn-ghost btn-xs h-6 min-h-6 max-w-56 truncate px-2 shadow-none text-primary {canReplace ? '' : 'btn-disabled opacity-50'}"
      aria-label={replaceAllLabel}
      title="{replaceAllLabel} — {$_('gs.replace.scopeHint' /* Uses the current Find options across the entire selected file */)}"
      disabled={!canReplace}
      onclick={onReplaceAll}
    >
      {replaceAllLabel}
    </button>
    <button
      type="button"
      class="btn btn-ghost btn-xs h-6 min-h-6 px-2 shadow-none text-base-content/70 {canUndo ? '' : 'btn-disabled opacity-50'}"
      aria-label={$_('gs.replace.undo' /* Undo replace */)}
      title={$_('gs.replace.undo' /* Undo replace */)}
      disabled={!canUndo}
      onclick={onUndoReplace}
    >
      {$_('gs.replace.undo' /* Undo replace */)}
    </button>
  </div>
</div>
{/if}
