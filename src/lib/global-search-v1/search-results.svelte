<script lang="ts">
  // src/lib/global-search-v1/search-results.svelte
  // Fleft (fix #7): scrollable results. File/Folder modes → flat rows; Text mode →
  // matches grouped per file with expandable hit lines; Quick mode → stat rows.
  // Clicking a file selects + previews it in Fright; clicking a text match jumps to
  // the matching line. ↑↓ navigation highlights via navIndex and scrolls into view.
  // The first row shows the actual counts and the ignore-rules state (shared with the
  // Exclude row's Ignore icon): "240 results in 25 files · Ignore rules on · Turn off."
  import { _, number } from 'svelte-i18n';
  import { basenameOf, relOf } from './path-utils';
  import { HIT_KIND_ORDER, kindLabelKey, kindVisible } from './match-kind';
  import type { HitKind, NameEntry, StatEntry, TextMatchView } from './types';

  type NavItem = { path: string; line: number | null; match: TextMatchView | null; entry: NameEntry | StatEntry | null };

  type Props = {
    quickMode: boolean;
    nameEntries: NameEntry[];
    groupedText: { path: string; matches: TextMatchView[] }[];
    statEntries: StatEntry[];
    /** The text branch's "Search stopped at N matches…" notice when Rust stopped at its
     *  selected limit; empty while it finished below it (composed in global-search.svelte). */
    textCapped: string;
    /** The name branch's notice, same shape. */
    nameCapped: string;
    selectedPath: string | null;
    navList: NavItem[];
    navIndex: number;
    /** Per-file expanded state of the grouped text results: owned by the root (bound)
     *  so the last-search session snapshots and restores it (search-session.ts). */
    expandedFiles: Record<string, boolean>;
    /** Search folder root — same-named files display relative to it (advice #7). */
    searchFolder: string;
    /** Non-null: these text results are the wider project-root re-run that followed
     *  zero matches in the searched folder (value = that folder); the note above the
     *  chips says so. */
    widerFrom: string | null;
    /** Active kind chip (null = All): bound from the root so the ↑↓ navList walks the
     *  same rows this list renders (match-kind.ts kindVisible). */
    kindFilter: HitKind | null;
    /** Root ignore rules are honored — the same state as the Exclude row's Ignore icon. */
    ignoreOn: boolean;
    onToggleIgnore(): void;
    onSelectName(entry: NameEntry): void;
    onSelectMatch(match: TextMatchView): void;
    onSelectStat(entry: StatEntry): void;
    /** Right-click on a row (pointer coordinates included): the root opens the result
     *  context menu there. Selecting first is the row's own job. */
    onResultContext(ctx: { path: string; isFolder: boolean; match: { line: number; col: number; length: number } | null; x: number; y: number }): void;
  };

  let { quickMode, nameEntries, groupedText, statEntries, textCapped, nameCapped, selectedPath, navList, navIndex, expandedFiles = $bindable({}), searchFolder, widerFrom, kindFilter = $bindable(null), ignoreOn, onToggleIgnore, onSelectName, onSelectMatch, onSelectStat, onResultContext }: Props = $props();

  /** Right-click: select the row like a click does, then hand the row to the root's
   *  context menu (preventDefault keeps the WebView's own menu away). */
  function rowContext(item: NavItem, event: MouseEvent): void {
    event.preventDefault();
    if (item.match) onSelectMatch(item.match);
    else if (item.entry && 'kind' in item.entry) onSelectName(item.entry as NameEntry);
    else if (item.entry) onSelectStat(item.entry);
    onResultContext({
      path: item.path,
      isFolder: (item.entry as NameEntry | null)?.kind === 'folder',
      match: item.match ? { line: item.match.line, col: item.match.col, length: item.match.length } : null,
      x: event.clientX,
      y: event.clientY
    });
  }

  // Advice #7: when two or more results share a basename, show the folder-relative
  // path instead so the rows are distinguishable at a glance.
  const ambiguousBasenames = $derived.by(() => {
    const counts = new Map<string, number>();
    for (const p of [...nameEntries.map((e) => e.path), ...groupedText.map((g) => g.path), ...statEntries.map((s) => s.path)]) {
      const b = basenameOf(p).toLowerCase();
      counts.set(b, (counts.get(b) ?? 0) + 1);
    }
    return new Set([...counts.entries()].filter(([, n]) => n > 1).map(([b]) => b));
  });

  function displayPath(path: string): string {
    return ambiguousBasenames.has(basenameOf(path).toLowerCase()) ? relOf(path, searchFolder) : basenameOf(path);
  }

  let listEl: HTMLElement | null = $state(null);

  // Keep the nav-highlighted item visible (↑↓ from the Find bar).
  $effect(() => {
    if (navIndex < 0 || !listEl) return;
    const item = navList[navIndex];
    if (!item) return;
    const el = listEl.querySelector<HTMLElement>(`[data-nav-key="${cssEscape(navKey(item))}"]`);
    el?.scrollIntoView({ block: 'nearest' });
  });

  function navKey(item: NavItem): string {
    return item.match ? `${item.path}|${item.match.line}|${item.match.col}` : item.path;
  }

  function cssEscape(s: string): string {
    return s.replace(/["\\]/g, '\\$&');
  }

  function isOpen(path: string): boolean {
    return expandedFiles[path] ?? true;
  }

  function toggleFile(path: string): void {
    expandedFiles = { ...expandedFiles, [path]: !isOpen(path) };
  }

  function fmtSize(bytes: number | null | undefined): string {
    if (bytes == null || bytes <= 0) return '';
    const units = ['B', 'KB', 'MB', 'GB'];
    let v = bytes;
    let u = 0;
    while (v >= 1024 && u < units.length - 1) {
      v /= 1024;
      u++;
    }
    return `${v >= 10 || u === 0 ? Math.round(v) : v.toFixed(1)} ${units[u]}`;
  }

  const hasResults = $derived(!quickMode && (nameEntries.length > 0 || groupedText.length > 0));

  // First row, with the actual counts: text matches and the files they are in ("240
  // results in 25 files"); name hits and Quick rows count as results without a file count.
  const summary = $derived.by(() => {
    if (quickMode) return { results: statEntries.length, files: 0 };
    const matches = groupedText.reduce((n, group) => n + group.matches.length, 0);
    return { results: matches + nameEntries.length, files: groupedText.length };
  });
  const summaryText = $derived(
    summary.files > 0
      ? `${$_('gs.results.summary', { values: { n: summary.results } })} ${$_('gs.results.inFiles', { values: { n: summary.files } })}`
      : $_('gs.results.summary', { values: { n: summary.results } })
  );

  // ---- Match-kind chips + collapsed noise rows (match-kind.ts classifier) ----
  // "All" hides nothing but the collapsed kinds; a chip narrows the list to one kind.
  let openCollapsed = $state<Record<string, boolean>>({});

  const kindCounts = $derived.by(() => {
    const counts: Record<HitKind, number> = { 'ui-string': 0, string: 0, code: 0, comment: 0, test: 0 };
    for (const g of groupedText) for (const m of g.matches) counts[m.kind ?? 'code']++;
    return counts;
  });
  const textTotal = $derived(
    kindCounts['ui-string'] + kindCounts.string + kindCounts.code + kindCounts.comment + kindCounts.test
  );

  const chips = $derived.by(() => {
    const list: { kind: HitKind | null; label: string; count: number }[] = [{ kind: null, label: $_('gs.kind.all'), count: textTotal }];
    for (const k of HIT_KIND_ORDER) {
      if (kindCounts[k] > 0) list.push({ kind: k, label: $_(kindLabelKey(k)), count: kindCounts[k] });
    }
    return list;
  });

  /** The main-list groups: chip filter when one is active, otherwise the ranked kinds
   *  minus the collapsed comment/test kinds. Order comes from classifyAll's ranking. */
  const visibleGroups = $derived(
    groupedText
      .map((g) => ({ path: g.path, matches: g.matches.filter((m) => kindVisible(m.kind, kindFilter)) }))
      .filter((g) => g.matches.length > 0)
  );

  /** One collapsed row per noise kind with its groups; expanded in place on click. */
  const collapsedKinds = $derived.by(() => {
    const out: { kind: HitKind; count: number; files: number; groups: { path: string; matches: TextMatchView[] }[] }[] = [];
    if (kindFilter) return out;
    for (const k of ['comment', 'test'] as HitKind[]) {
      if (kindCounts[k] === 0) continue;
      const groups = groupedText
        .map((g) => ({ path: g.path, matches: g.matches.filter((m) => (m.kind ?? 'code') === k) }))
        .filter((g) => g.matches.length > 0);
      out.push({ kind: k, count: kindCounts[k], files: groups.length, groups });
    }
    return out;
  });
</script>

<div>
  {#if summary.results > 0}
    <!-- Stays in view while the list scrolls. The ignore action and the Exclude row's
         Ignore icon share one state. -->
    <div class="sticky top-0 z-[1] flex items-center gap-1 border-b border-base-300 bg-base-100 px-2 py-1 text-xs text-base-content/70">
      <!-- Search label: {n, plural, one {# result} other {# results}} in {n, plural, one {# file} other {# files}} (visible summary) -->
      <span class="min-w-0 truncate">{summaryText}</span>
      <span class="ml-auto flex shrink-0 items-center gap-1">
        <span class="text-base-content/30" aria-hidden="true">·</span>
        <!-- Search label: Ignore rules on | Ignore rules off (visible state) -->
        <span>{ignoreOn ? $_('gs.results.ignoreOn') : $_('gs.results.ignoreOff')}</span>
        <span class="text-base-content/30" aria-hidden="true">·</span>
        <!-- Search label: Turn off | Turn on (tooltip + aria-label) -->
        <button type="button" class="btn btn-link btn-xs h-auto min-h-0 px-1" onclick={onToggleIgnore}>
          {ignoreOn ? $_('gs.results.turnOff') : $_('gs.results.turnOn')}
        </button>
      </span>
    </div>
  {/if}
<div bind:this={listEl} class="p-1" role="listbox" aria-label={$_('gs.results')}>
  {#if quickMode}
    {#each statEntries as entry (entry.path)}
      <button
        type="button"
        role="option"
        aria-selected={selectedPath === entry.path}
        data-nav-key={navKey({ path: entry.path, line: null, match: null, entry })}
        class="flex w-full items-center gap-2 rounded-md px-2 py-1.5 text-left hover:bg-base-200/60 {selectedPath === entry.path ? 'bg-primary/10' : ''}"
        onclick={() => onSelectStat(entry)}
        oncontextmenu={(e) => rowContext({ path: entry.path, line: null, match: null, entry }, e)}
      >
        <span class="min-w-0 flex-1 truncate" title={entry.path}>{displayPath(entry.path)}</span>
        <span class="shrink-0 text-xs text-base-content/50">{fmtSize(entry.size)}</span>
      </button>
    {/each}
  {:else if hasResults}
    {#if groupedText.length > 0}
      {#snippet textGroups(groups: { path: string; matches: TextMatchView[] }[])}
        {#each groups as group (group.path)}
          <div>
            <button
              type="button"
              class="flex w-full items-center gap-2 rounded-md px-2 py-1.5 text-left hover:bg-base-200/60 {selectedPath === group.path ? 'bg-primary/10' : ''}"
              onclick={() => toggleFile(group.path)}
              oncontextmenu={(e) => rowContext({ path: group.path, line: null, match: null, entry: null }, e)}
            >
              <span class="text-xs text-base-content/50 {isOpen(group.path) ? 'rotate-0' : '-rotate-90'} transition-transform" aria-hidden="true">▼</span>
              <span class="min-w-0 flex-1 truncate font-medium" title={group.path}>{displayPath(group.path)}</span>
              <span class="shrink-0 text-xs text-base-content/50" title={$_('gs.status.matchCount', { values: { n: group.matches.length } })}>{$number(group.matches.length)}</span>
            </button>
            {#if isOpen(group.path)}
              {#each group.matches as match (match.line + ':' + match.col)}
                <button
                  type="button"
                  role="option"
                  aria-selected={selectedPath === match.path && navIndex >= 0 && navList[navIndex]?.match === match}
                  data-nav-key={navKey({ path: match.path, line: match.line, match, entry: null })}
                  class="flex w-full items-baseline gap-2 rounded-md py-0.5 pl-7 pr-2 text-left hover:bg-base-200/60"
                  onclick={() => onSelectMatch(match)}
                  oncontextmenu={(e) => rowContext({ path: match.path, line: match.line, match, entry: null }, e)}
                >
                  <span class="shrink-0 text-xs text-base-content/45 tabular-nums">{match.line}</span>
                  <span class="min-w-0 truncate font-mono" title={match.lineText}>
                    {match.lineText.slice(0, match.col)}<mark class="bg-primary/25 text-inherit">{match.lineText.slice(match.col, match.col + match.length)}</mark>{match.lineText.slice(match.col + match.length)}
                  </span>
                </button>
              {/each}
            {/if}
          </div>
        {/each}
      {/snippet}

      {#if widerFrom}
        <!-- Search label: No matches in {folder} — showing matches from the project root (wider-search note) -->
        <p class="px-2 py-1 text-xs text-base-content/50">{$_('gs.results.widerNote', { values: { folder: widerFrom } })}</p>
      {/if}
      {#if textTotal > 0}
        <!-- Search label: All | UI strings | Strings | Code | Comments | Tests — kind chips
             with visible counts; the active chip filters the list, clicking it again = All. -->
        <div class="flex flex-wrap items-center gap-1 px-2 pb-1">
          {#each chips as chip (chip.kind ?? 'all')}
            <button
              type="button"
              class="btn btn-xs h-auto min-h-0 gap-1 rounded-full px-2 font-normal {kindFilter === chip.kind ? 'btn-primary' : 'btn-ghost text-base-content/70'}"
              aria-pressed={kindFilter === chip.kind}
              onclick={() => (kindFilter = kindFilter === chip.kind ? null : chip.kind)}
            >
              {chip.label}
              <span class="tabular-nums opacity-60">{$number(chip.count)}</span>
            </button>
          {/each}
        </div>
      {/if}

      {@render textGroups(visibleGroups)}

      {#each collapsedKinds as c (c.kind)}
        <!-- Search label: Comments · 12 matches · in 4 files (collapsed noise kind; click expands its rows in place) -->
        <button
          type="button"
          class="flex w-full items-center gap-2 rounded-md px-2 py-1 text-left text-base-content/50 hover:bg-base-200/60"
          onclick={() => (openCollapsed[c.kind] = !openCollapsed[c.kind])}
        >
          <span class="text-xs {openCollapsed[c.kind] ? 'rotate-0' : '-rotate-90'} transition-transform" aria-hidden="true">▼</span>
          <span>{$_(kindLabelKey(c.kind))}</span>
          <span class="text-xs tabular-nums">{$_('gs.status.matchCount', { values: { n: c.count } })}</span>
          <span class="text-xs">{$_('gs.results.inFiles', { values: { n: c.files } })}</span>
        </button>
        {#if openCollapsed[c.kind]}
          {@render textGroups(c.groups)}
        {/if}
      {/each}
    {/if}

    {#if nameEntries.length > 0}
      {#each nameEntries as entry (entry.path)}
        <button
          type="button"
          role="option"
          aria-selected={selectedPath === entry.path}
          data-nav-key={navKey({ path: entry.path, line: null, match: null, entry })}
          class="flex w-full items-center gap-2 rounded-md px-2 py-1.5 text-left hover:bg-base-200/60 {selectedPath === entry.path ? 'bg-primary/10' : ''}"
          onclick={() => onSelectName(entry)}
          oncontextmenu={(e) => rowContext({ path: entry.path, line: null, match: null, entry }, e)}
        >
          <span class="shrink-0 text-xs {entry.kind === 'folder' ? 'text-warning' : 'text-base-content/30'}" aria-hidden="true">{entry.kind === 'folder' ? '📁' : '📄'}</span>
          <span class="min-w-0 flex-1 truncate" title={entry.path}>{displayPath(entry.path)}</span>
          <span class="shrink-0 text-xs text-base-content/50">{entry.kind === 'file' ? fmtSize(entry.size) : ''}</span>
        </button>
      {/each}
    {/if}

    {#if textCapped}
      <!-- Notice composed in global-search.svelte: Search stopped at {limit, number, integer} matches. Use a more specific search or choose a smaller folder. (visible notice) -->
      <p class="px-2 py-1 text-xs text-warning">{textCapped}</p>
    {/if}
    {#if nameCapped}
      <p class="px-2 py-1 text-xs text-warning">{nameCapped}</p>
    {/if}
  {/if}
</div>
</div>
