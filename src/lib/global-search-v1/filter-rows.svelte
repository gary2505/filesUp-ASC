<script lang="ts">
  // src/lib/global-search-v1/filter-rows.svelte
  // Ftop Include / Exclude rows: label + pattern input whose leading file icon opens the
  // file-type presets (Documents / Images / Videos). A preset writes its globs into that
  // input; the text IS the manual glob list of the shared FilterSelection, so the Advanced
  // section and these rows always show the same patterns.
  // The right end of each input hosts its own controls (absolute; the input's padding
  // keeps typed text clear of them):
  // - Include: the search limit (1,000 / 2,000 matches, reruns the search on change),
  //   the maximum-file-size filter (on at 1 MB by default; the weight toggles it and
  //   the chevron picks the size) and the recently-modified filter. The clock
  //   toggles it (Regex-button logic: highlighted with the selected period while on)
  //   and the chevron picks the range.
  // - Exclude: the ignore-files toggle (on by default) and the chevron that opens the
  //   Search ignore rules editor, then the Hidden folders toggle (shown once the walk
  //   met a hidden folder; reruns the search) and the locked System folders icon (on
  //   whenever the search path contains or sits inside a known system folder). Two
  //   separately focusable buttons plus the two icons.
  // The preset lists (File types / Select exclusions) are tpl Popups portaled over the
  // search popup — an inline absolute list would be clipped by the popup's scroll body.
  import { tick, untrack } from 'svelte';
  import { _, number } from 'svelte-i18n';
  import Input from '$lib/ui/tpl/input.svelte';
  import Popup from '$lib/ui/tpl/popup.svelte';
  import FileIcon from '$lib/ui/icons/file.svelte';
  import ClockIcon from '$lib/ui/icons/clock.svelte';
  import WeightIcon from '$lib/ui/icons/weight.svelte';
  import IgnoreIcon from '$lib/ui/icons/ignore.svelte';
  import EyeOffIcon from '$lib/ui/icons/eye-off.svelte';
  import ShieldIcon from '$lib/ui/icons/shield.svelte';
  import XIcon from '$lib/ui/icons/x.svelte';
  import ChevronDownIcon from '$lib/ui/icons/chevron-down.svelte';
  import { trackOverlayWidth } from './input-overlay';
  import { systemFolderRelation } from './system-folders';
  import {
    COMMENT_PRESETS,
    DEFAULT_RECENT_HOURS,
    DEFAULT_SIZE_MB,
    EXCLUSION_PRESET_GROUPS,
    parseManualGlobs,
    parseRecentHours,
    parseSizeMb,
    RECENT_PRESETS,
    SEARCH_LIMITS,
    SIZE_PRESETS,
    TYPE_PRESETS,
    type ExclusionProbeView,
    type FilterCategory,
    type FilterSelection,
    type PresetGroup
  } from './search-filters';

  type Side = 'include' | 'exclude';
  type Row = { side: Side; id: string; labelKey: string; patternsKey: string };

  /** Both rows share one layout; only the keys differ per side. */
  const ROWS: Row[] = [
    {
      side: 'include',
      id: 'gs-include-input',
      labelKey: 'gs.advanced.include',
      patternsKey: 'gs.advanced.patterns'
    },
    {
      side: 'exclude',
      id: 'gs-exclude-input',
      labelKey: 'gs.advanced.exclude',
      patternsKey: 'gs.advanced.excludePatterns'
    }
  ];

  type Props = {
    sel: FilterSelection;
    /** The active branch's search limit (1,000 / 2,000): the text search's while Text is
     *  on, the name branches' otherwise (owned by global-search.svelte). */
    limit: number;
    onSetLimit(limit: number): void;
    /** The Search ignore rules editor is open (the Exclude row's chevron shows it). */
    ignoreRulesOpen: boolean;
    onToggleIgnoreRules(): void;
    /** The search root: decides the System folders icon (contains one, or is one /
     *  lives inside one). */
    searchFolder: string;
    /** The walk met a folder with the Windows Hidden attribute (reported by the search
     *  progress; reset when the root changes). Shows the Hidden folders toggle. */
    sawHiddenFolder: boolean;
    /** Which Select-exclusions presets have a target in the search folder (Rust probe;
     *  null = not answered yet). Presets without a target are hidden from the list. */
    probe?: ExclusionProbeView | null;
  };

  let {
    sel = $bindable(),
    limit,
    onSetLimit,
    ignoreRulesOpen = false,
    onToggleIgnoreRules,
    searchFolder,
    sawHiddenFolder,
    probe = null
  }: Props = $props();

  /** Look of the Find bar's option toggles (the Regex button): ghost, highlighted while on. */
  const TOGGLE = 'btn btn-ghost btn-xs h-6 min-h-6 shadow-none whitespace-nowrap pointer-events-auto';
  const ON = 'bg-primary/20 text-primary';
  const OFF = 'text-base-content/70';

  // ---- Hidden / System folders (right end of the Exclude input) --------------------
  /** Skip the OS-hidden folders the walk met. The toggle rides in the shared
   *  FilterSelection, so flipping it re-schedules every branch (the search reruns). */
  const hiddenOn = $derived(sel.skipHiddenFolders);
  /** The root's relation to the known system folders: 'contains' (drive root) shows
   *  the icon On and locked — they are skipped; 'inside' ("C:\Windows" picked
   *  directly) shows it Off and locked — the readable parts are searched instead. */
  const systemRel = $derived(systemFolderRelation(searchFolder));

  /** Typed text per row: kept raw while typing, never normalized under the cursor. */
  let text: Record<Side, string> = $state({ include: '', exclude: '' });
  /** Row whose preset list (File types / Select exclusions) is open. At most one at a time. */
  let presetMenuOpen: Record<Side, boolean> = $state({ include: false, exclude: false });

  // ---- Menu popups (tpl Popup, portaled over the search popup) ---------------------
  /** The elements the menu popups anchor to: the preset lists open beside their file
   *  icon (placement right: the popup's left edge sits 4px right of the icon, tops
   *  aligned) and the chevron menus below their chevron buttons. tpl Popup gives them
   *  a draggable compact header, Esc / outside-click / right-click dismissal and
   *  portal placement above the search popup (an inline list would be clipped by its
   *  scroll body). */
  let presetAnchor: Record<Side, HTMLElement | null> = $state({ include: null, exclude: null });
  let recentAnchor = $state<HTMLElement | null>(null);
  let sizeAnchor = $state<HTMLElement | null>(null);
  /** When dismissal came from a pointer outside the popup (the chevron itself, any input
   *  of the search popup), that click is already answered — the chevron's own click must
   *  not immediately reopen the menu. */
  let outsideClosedAt = 0;

  /** A preset list is open on either row. */
  function anyPresetMenuOpen(): boolean {
    return presetMenuOpen.include || presetMenuOpen.exclude;
  }

  function closePresetMenus(): void {
    presetMenuOpen.include = false;
    presetMenuOpen.exclude = false;
  }

  function closePresetMenu(side: Side): void {
    presetMenuOpen[side] = false;
  }

  /** Close on any pointerdown / contextmenu outside the four popups. The tpl handles its
   *  overlay, but the search popup paints above that overlay (z-50 over z-40), so its
   *  clicks — inputs included — and right-clicks never reach the tpl. This capture
   *  handler answers them; inside the popups (custom form) nothing is dismissed. */
  function closeFromOutside(target: EventTarget | null): boolean {
    const el = target instanceof Element ? target : null;
    if (el?.closest('#gs-recent-menu-popup, #gs-size-menu-popup, #gs-filetypes-popup, #gs-exclusions-popup')) return false;
    if (recentMenuOpen || sizeMenuOpen || anyPresetMenuOpen()) {
      closePresetMenus();
      closeRecentMenu();
      closeSizeMenu();
      outsideClosedAt = Date.now();
    }
    return true;
  }

  $effect(() => {
    if (!recentMenuOpen && !sizeMenuOpen && !anyPresetMenuOpen()) return;
    const onPointerDown = (e: PointerEvent): void => {
      closeFromOutside(e.target);
    };
    const onContextMenu = (e: MouseEvent): void => {
      if (closeFromOutside(e.target)) e.preventDefault();
    };
    window.addEventListener('pointerdown', onPointerDown, true);
    window.addEventListener('contextmenu', onContextMenu, true);
    return () => {
      window.removeEventListener('pointerdown', onPointerDown, true);
      window.removeEventListener('contextmenu', onContextMenu, true);
    };
  });

  // ---- Recently-modified filter (right end of the Include input) -------------------
  /** The selected range in hours. Kept while the filter is off — turning it off
   *  remembers the range for next time. Starts at Last 24 hours, filter off. */
  let recentHours = $state(DEFAULT_RECENT_HOURS);
  /** Range menu popup and its Custom form. */
  let recentMenuOpen = $state(false);
  let customOpen = $state(false);
  let customText = $state('');

  const recentOn = $derived(sel.modifiedWithinHours != null);
  const isPreset = $derived(RECENT_PRESETS.includes(recentHours));
  const customHours = $derived(parseRecentHours(customText));
  const recentTitle = $derived(
    recentOn
      ? $_('gs.recent.on', { values: { range: rangeLabel(recentHours) } })
      : $_('gs.recent.off')
  );

  /** "6 hours" / "hour" / "7 days" / "30 minutes": below one hour the range reads in
   *  minutes; whole days above 24 read in days (24 itself stays "24 hours"). */
  function rangeLabel(hours: number): string {
    if (hours < 1) {
      return $_('gs.recent.range.minutes', { values: { n: Math.max(1, Math.round(hours * 60)) } });
    }
    if (hours === 1) return $_('gs.recent.range.hour');
    if (hours > 24 && hours % 24 === 0) {
      return $_('gs.recent.range.days', { values: { n: Math.round(hours / 24) } });
    }
    return $_('gs.recent.range.hours', { values: { n: hours } });
  }

  /** Compact period for the active clock icon: "24h", "7d", "30m" (168h = 7d; whole
   *  days only above 24 so 24 itself reads "24h"). */
  function periodLabel(hours: number): string {
    if (hours < 1) return `${Math.max(1, Math.round(hours * 60))}m`;
    if (hours > 24 && hours % 24 === 0) return `${Math.round(hours / 24)}d`;
    return `${Number.isInteger(hours) ? hours : Math.round(hours * 10) / 10}h`;
  }

  /** Off → on with the remembered range; on → off (the range stays for next time). */
  function toggleRecent(): void {
    sel.modifiedWithinHours = recentOn ? null : recentHours;
  }

  /** Picking a preset (or applying a custom range) also turns the filter on. */
  function pickRecent(hours: number): void {
    recentHours = hours;
    sel.modifiedWithinHours = hours;
    closeRecentMenu();
  }

  function closeRecentMenu(): void {
    recentMenuOpen = false;
    customOpen = false;
  }

  function focusCustomInput(): void {
    void tick().then(() => (document.getElementById('gs-recent-custom') as HTMLInputElement | null)?.select());
  }

  function toggleRecentMenu(e: MouseEvent): void {
    if (Date.now() - outsideClosedAt < 250) return;
    if (recentMenuOpen) {
      closeRecentMenu();
      return;
    }
    closePresetMenus();
    if (sizeMenuOpen) closeSizeMenu();
    if (limitMenuOpen) closeLimitMenu();
    // A custom range opens its form right away, so the value can be corrected in place.
    customOpen = !isPreset;
    customText = customOpen ? String(recentHours) : '';
    recentAnchor = e.currentTarget as HTMLElement;
    recentMenuOpen = true;
    if (customOpen) focusCustomInput();
  }

  function openCustom(): void {
    customText = isPreset ? '' : String(recentHours);
    customOpen = true;
    focusCustomInput();
  }

  function applyCustom(): void {
    if (customHours !== null) pickRecent(customHours);
  }

  function onCustomKeydown(e: KeyboardEvent): void {
    if (e.key === 'Enter') {
      e.preventDefault();
      applyCustom();
    }
  }

  // ---- Search limit (left of the maximum file size) -------------------------------
  /** The dropdown's open state. No on/off toggle: a limit always applies — picking the
   *  other value reruns the current search (the parent owns the per-mode value). */
  let limitMenuOpen = $state(false);

  function closeLimitMenu(): void {
    limitMenuOpen = false;
  }

  function toggleLimitMenu(): void {
    if (limitMenuOpen) {
      closeLimitMenu();
      return;
    }
    closePresetMenus();
    if (recentMenuOpen) closeRecentMenu();
    if (sizeMenuOpen) closeSizeMenu();
    limitMenuOpen = true;
  }

  function pickLimit(matches: number): void {
    onSetLimit(matches);
    closeLimitMenu();
  }

  // ---- Maximum file size filter (left of the clock) -------------------------------
  /** The selected cap in MB. Kept while the toggle is off — turning it back on uses the
   *  remembered size. Follows the selection whenever it is on. */
  let sizeMb = $state(DEFAULT_SIZE_MB);
  /** Size menu and its Custom form. */
  let sizeMenuOpen = $state(false);
  let sizeCustomOpen = $state(false);
  let sizeCustomText = $state('');

  const sizeOn = $derived(sel.maxFileSizeMb != null);
  const sizeIsPreset = $derived(SIZE_PRESETS.includes(sizeMb));
  const customMb = $derived(parseSizeMb(sizeCustomText));
  const sizeTitle = $derived(
    sizeOn
      ? $_('gs.size.on', { values: { size: sizeLabel(sizeMb) } })
      : $_('gs.size.off')
  );

  /** "0.1" / "1" / "50": two decimals at most, no trailing zeros. */
  function sizeLabel(mb: number): string {
    return String(Math.round(mb * 100) / 100);
  }

  // A reset (or a preset) changed the cap: keep the remembered size in step while on.
  $effect(() => {
    if (sel.maxFileSizeMb != null) sizeMb = sel.maxFileSizeMb;
  });

  /** Off → on with the remembered size; on → off (the size stays for next time). */
  function toggleSize(): void {
    sel.maxFileSizeMb = sizeOn ? null : sizeMb;
  }

  /** Picking a preset (or applying a custom size) also turns the filter on. */
  function pickSize(mb: number): void {
    sizeMb = mb;
    sel.maxFileSizeMb = mb;
    closeSizeMenu();
  }

  function closeSizeMenu(): void {
    sizeMenuOpen = false;
    sizeCustomOpen = false;
  }

  function focusSizeCustomInput(): void {
    void tick().then(() => (document.getElementById('gs-size-custom') as HTMLInputElement | null)?.select());
  }

  function toggleSizeMenu(e: MouseEvent): void {
    if (Date.now() - outsideClosedAt < 250) return;
    if (sizeMenuOpen) {
      closeSizeMenu();
      return;
    }
    closePresetMenus();
    if (recentMenuOpen) closeRecentMenu();
    if (limitMenuOpen) closeLimitMenu();
    // A custom size opens its form right away, so the value can be corrected in place.
    sizeCustomOpen = !sizeIsPreset;
    sizeCustomText = sizeCustomOpen ? String(sizeMb) : '';
    sizeAnchor = e.currentTarget as HTMLElement;
    sizeMenuOpen = true;
    if (sizeCustomOpen) focusSizeCustomInput();
  }

  function openSizeCustom(): void {
    sizeCustomText = sizeIsPreset ? '' : String(sizeMb);
    sizeCustomOpen = true;
    focusSizeCustomInput();
  }

  /** ✕ cancels the form alone; the popup stays open with the Custom item back. */
  function closeSizeCustom(): void {
    sizeCustomOpen = false;
  }

  function applySize(): void {
    if (customMb !== null) pickSize(customMb);
  }

  function onSizeCustomKeydown(e: KeyboardEvent): void {
    if (e.key === 'Enter') {
      e.preventDefault();
      applySize();
    }
  }

  // Esc closes the limit, range or size menu alone — its Custom form first. Captured on
  // window: the popup's own Escape listens on the document and would close the whole search.
  $effect(() => {
    if (!recentMenuOpen && !sizeMenuOpen && !limitMenuOpen && !anyPresetMenuOpen()) return;
    const onEscape = (e: KeyboardEvent): void => {
      if (e.key !== 'Escape') return;
      e.preventDefault();
      e.stopPropagation();
      if (customOpen) {
        customOpen = false;
        document.getElementById('gs-recent-menu-button')?.focus();
      } else if (sizeCustomOpen) {
        closeSizeCustom();
      } else if (presetMenuOpen.include || presetMenuOpen.exclude) {
        const side: Side = presetMenuOpen.include ? 'include' : 'exclude';
        closePresetMenu(side);
        document.getElementById(side === 'include' ? 'gs-include-filetypes-button' : 'gs-exclude-filetypes-button')?.focus();
      } else if (recentMenuOpen) {
        closeRecentMenu();
        document.getElementById('gs-recent-menu-button')?.focus();
      } else if (sizeMenuOpen) {
        closeSizeMenu();
        document.getElementById('gs-size-menu-button')?.focus();
      } else {
        closeLimitMenu();
        document.getElementById('gs-limit-menu-button')?.focus();
      }
    };
    window.addEventListener('keydown', onEscape, true);
    return () => window.removeEventListener('keydown', onEscape, true);
  });

  function globs(side: Side): string[] {
    return side === 'include' ? sel.manualInclude : sel.manualExclude;
  }

  function setGlobs(side: Side, value: string[]): void {
    if (side === 'include') sel.manualInclude = value;
    else sel.manualExclude = value;
  }

  function onType(side: Side, value: string): void {
    text[side] = value;
    setGlobs(side, parseManualGlobs(value));
  }

  /** Preset checkbox: adds the globs it lacks, or removes its globs. */
  function setPreset(side: Side, preset: FilterCategory, checked: boolean): void {
    const list = globs(side);
    setGlobs(
      side,
      checked ? [...list, ...preset.globs.filter((g) => !list.includes(g))] : list.filter((g) => !preset.globs.includes(g))
    );
  }

  // A preset (or the Advanced section) changed the stored list: show it, unless the typed
  // text already parses to it.
  $effect(() => {
    for (const { side } of ROWS) {
      const list = globs(side);
      untrack(() => {
        const typed = parseManualGlobs(text[side]);
        if (typed.length === list.length && typed.every((g, i) => g === list[i])) return;
        text[side] = list.join(', ');
      });
    }
  });

  /** The file-type list and the range / size menus never show at the same time. The
   *  list drops from its row's input box (presetAnchor, bound on the container). */
  function togglePresets(side: Side): void {
    if (Date.now() - outsideClosedAt < 250) return;
    if (presetMenuOpen[side]) {
      closePresetMenu(side);
      return;
    }
    if (recentMenuOpen) closeRecentMenu();
    if (sizeMenuOpen) closeSizeMenu();
    if (limitMenuOpen) closeLimitMenu();
    presetMenuOpen[side] = true;
  }

  /** What the row's file icon opens: File types on the Include row, Select exclusions on
   *  the Exclude row (it covers folders, file types and filename patterns). */
  function presetsTitle(side: Side): string {
    return $_(side === 'exclude' ? 'gs.filter.addExclusions' : 'gs.filter.fileTypes');
  }

  /** The Exclude row's dropdown groups its presets (Name patterns / Development folders /
   *  File types); the Include row keeps its untitled three. The probe hides any preset
   *  whose target the search folder does not hold (no dot files → no "Dot files" row);
   *  while it has not answered yet every preset shows. Groups whose presets all hide
   *  lose their caption too. */
  function presetGroups(side: Side): PresetGroup[] {
    const groups = side === 'exclude' ? EXCLUSION_PRESET_GROUPS : [{ labelKey: null, presets: TYPE_PRESETS }];
    const available = (p: FilterCategory): boolean => !p.probeKey || !probe || probe[p.probeKey];
    return groups
      .map((g) => ({ ...g, presets: g.presets.filter(available) }))
      .filter((g) => g.presets.length > 0);
  }

  /** The row's icon shows the find-bar ":On" suffix while its input holds patterns, or
   *  on the Exclude row while a Comments toggle is checked (those never touch the input). */
  function hasPatterns(side: Side): boolean {
    return (
      globs(side).length > 0 ||
      (side === 'exclude' && (sel.skipHtmlComments || sel.skipLineComments || sel.skipBlockComments))
    );
  }

  /** Per-state tooltip (the Match-case button): "File types: On" / "Select exclusions: On"
   *  while the row has patterns, the plain title otherwise. */
  function presetsTooltip(side: Side): string {
    if (!hasPatterns(side)) return presetsTitle(side);
    return $_(side === 'exclude' ? 'gs.filter.addExclusions.on' : 'gs.filter.fileTypes.on');
  }

  /** The checked Comments toggles' constructs, echoed as grey text at the Exclude
   *  input's right end; '' while none is checked. The flags themselves never enter the
   *  input text (they ride in the FilterSelection, Rust-side detection). */
  function commentSnippets(): string {
    return COMMENT_PRESETS.filter((c) => sel[c.flag])
      .map((c) => c.snippet)
      .join(' ');
  }
</script>

<!-- Dismissal of the four menu popups is the window capture handler above: the lists
     portal outside this wrapper, so a click-outside here could never see them. -->
<div class="flex flex-col gap-2">
  {#each ROWS as row (row.side)}
    <div class="flex items-center gap-2">
      <!-- Search label: Include | Exclude (visible label) -->
      <label class="w-20 shrink-0 select-none text-base-content/70" for={row.id}>{$_(row.labelKey)}</label>
      <!-- Direct child only: the preset checkboxes are inputs too. -->
      <div class="relative min-w-0 flex-1 [&>input]:pl-[var(--gs-row-icon-w,2rem)] [&>input]:pr-[var(--gs-row-ctrl-w,6rem)]">
        <!-- Search label: Include patterns | Exclude patterns (aria-label) -->
        <Input
          id={row.id}
          type="text"
          value={text[row.side]}
          ariaLabel={$_(row.patternsKey)}
          oninput={(e) => onType(row.side, (e.currentTarget as HTMLInputElement).value)}
          onkeydown={(e) => {
            if (e.key === 'Enter') e.preventDefault();
          }}
        />
        <div use:trackOverlayWidth={'--gs-row-icon-w'} class="pointer-events-none absolute inset-y-0 left-1 flex items-center">
          <!-- Search label: File types (Include) | Select exclusions (Exclude) (tooltip + aria-label, per state; "File types: On" / "Select exclusions: On" while the row has patterns, plus the ":On" suffix) -->
          <button
            id={row.side === 'include' ? 'gs-include-filetypes-button' : 'gs-exclude-filetypes-button'}
            bind:this={presetAnchor[row.side]}
            type="button"
            class="btn btn-ghost btn-xs h-6 min-h-6 px-1.5 shadow-none pointer-events-auto {presetMenuOpen[row.side] ? 'bg-primary/20 text-primary' : hasPatterns(row.side) ? 'text-primary' : 'text-base-content/70'}"
            aria-expanded={presetMenuOpen[row.side]}
            aria-haspopup="dialog"
            aria-controls={presetMenuOpen[row.side] ? (row.side === 'include' ? 'gs-filetypes-popup' : 'gs-exclusions-popup') : undefined}
            aria-label={presetsTooltip(row.side)}
            title={presetsTooltip(row.side)}
            onclick={() => togglePresets(row.side)}
          >
            <FileIcon size={14} title="" />{hasPatterns(row.side) ? $_('gs.opt.on') : ''}
          </button>
        </div>
        <!-- Preset checkboxes: each one adds / removes its globs in this row's input. The
             Exclude row's list is grouped (Select exclusions); the Include row's is flat.
             tpl Popup portals it over the search popup, anchored right of the file icon
             (tops aligned, so it opens beside the button); text-sm keeps the root
             cascade off the portaled content. -->
        <Popup
          id={row.side === 'include' ? 'gs-filetypes-popup' : 'gs-exclusions-popup'}
          bind:open={presetMenuOpen[row.side]}
          title={presetsTitle(row.side)}
          compact
          trapFocus={false}
          width="320px"
          anchorEl={presetAnchor[row.side]}
          placement="right"
          bodyClass="!p-1 [&_.btn]:[font-size:inherit]"
          onClose={() => closePresetMenu(row.side)}
        >
          <div class="text-sm" role="group" aria-label="{presetsTitle(row.side)} — {$_(row.labelKey)}">
            {#each presetGroups(row.side) as group, gi (gi)}
              {#if group.labelKey}
                <!-- Search label: Name patterns | Development folders | File types (group caption) -->
                <div class="px-3 pb-0.5 pt-1.5 text-xs text-base-content/45">{$_(group.labelKey)}</div>
              {/if}
              {#each group.presets as preset (preset.id)}
                {@const checked = preset.globs.every((g) => globs(row.side).includes(g))}
                {@const globsText = preset.globs.join(', ')}
                <!-- Short glob lists share the label's row ("Dot files  .*"); long ones
                     (Images / Videos) stack under it, truncated. -->
                {@const inline = globsText.length <= 40}
                <label class="flex cursor-pointer gap-2 px-3 py-1.5 hover:bg-base-200 {inline ? 'items-center' : 'items-start'}">
                  <input
                    type="checkbox"
                    class="checkbox checkbox-sm checkbox-primary {inline ? '' : 'mt-0.5'}"
                    checked={checked}
                    onchange={(e) => setPreset(row.side, preset, e.currentTarget.checked)}
                  />
                  {#if inline}
                    <span class="flex min-w-0 items-baseline gap-2 whitespace-nowrap">
                      <span>{$_(preset.labelKey)}</span>
                      <span class="truncate text-xs text-base-content/45">{globsText}</span>
                    </span>
                  {:else}
                    <span class="min-w-0">
                      <span class="block whitespace-nowrap">{$_(preset.labelKey)}</span>
                      <span class="block max-w-[18rem] truncate text-xs text-base-content/45">{globsText}</span>
                    </span>
                  {/if}
                </label>
              {/each}
            {/each}
            {#if row.side === 'exclude'}
              <!-- Comments toggles: the Text search skips matches inside the checked
                   constructs (Rust-side detection). Unlike the glob presets these never
                   touch the Exclude input — the flags ride in the FilterSelection. -->
              <!-- Search label: Comments (group caption) -->
              <div class="px-3 pb-0.5 pt-1.5 text-xs text-base-content/45">{$_('gs.filter.comments')}</div>
              {#each COMMENT_PRESETS as cmt (cmt.id)}
                <!-- Search label: HTML comments | Single-line comments | Block comments (checkbox labels) -->
                <label class="flex cursor-pointer items-center gap-2 px-3 py-1.5 hover:bg-base-200">
                  <input
                    type="checkbox"
                    class="checkbox checkbox-sm checkbox-primary"
                    checked={sel[cmt.flag]}
                    onchange={(e) => (sel[cmt.flag] = e.currentTarget.checked)}
                  />
                  <span class="flex min-w-0 items-baseline gap-2 whitespace-nowrap">
                    <span>{$_(cmt.labelKey)}</span>
                    <span class="truncate text-xs text-base-content/45">{cmt.snippet}</span>
                  </span>
                </label>
              {/each}
            {/if}
          </div>
        </Popup>

        <!-- Right-end controls. Their measured width is the input's right padding. -->
        <div use:trackOverlayWidth={'--gs-row-ctrl-w'} class="pointer-events-none absolute inset-y-0 right-1 flex items-center gap-0.5">
          {#if row.side === 'exclude' && commentSnippets()}
            <!-- Checked Comments toggles echo their construct here (grey hint), inside the
                 input's right end just left of the toggles — the text itself stays clean. -->
            <span class="max-w-[9rem] truncate whitespace-nowrap text-xs text-base-content/45">{commentSnippets()}</span>
          {/if}
          {#if row.side === 'include'}
            <div class="pointer-events-auto flex items-center gap-0.5">
              <!-- Search limit dropdown, left of the maximum file size: picking the other
                   value reruns the current search at once. -->
              <div class="relative flex items-center">
                <!-- Search label: Search limit (menu aria-label) | Maximum number of matches to return. (tooltip + aria-label) -->
                <button
                  id="gs-limit-menu-button"
                  type="button"
                  class="{TOGGLE} px-1.5 {limitMenuOpen ? ON : OFF}"
                  aria-haspopup="menu"
                  aria-expanded={limitMenuOpen}
                  aria-label={$_('gs.limit.tooltip')}
                  title={$_('gs.limit.tooltip')}
                  onclick={toggleLimitMenu}
                >
                  {$number(limit)}<ChevronDownIcon size={12} title="" />
                </button>
                {#if limitMenuOpen}
                  <!-- Search label: Search limit (menu aria-label) -->
                  <div
                    class="absolute top-full right-0 z-50 mt-1 w-max min-w-48 rounded-lg border border-base-300 bg-base-100 py-1 shadow-lg"
                    role="menu"
                    aria-label="{$_('gs.limit.menu')}"
                  >
                    {#each SEARCH_LIMITS as matches (matches)}
                      <!-- Search label: {limit, number, integer} matches (menu item) -->
                      <button
                        type="button"
                        role="menuitemradio"
                        aria-checked={limit === matches}
                        class="flex w-full items-center gap-2 px-3 py-1.5 text-left whitespace-nowrap hover:bg-base-200 {limit === matches ? 'bg-primary/20 text-primary' : ''}"
                        onclick={() => pickLimit(matches)}
                      >
                        <span class="w-7 shrink-0 text-center {limit === matches ? '' : 'text-base-content/50'}" aria-hidden="true">{limit === matches ? '●' : '○'}</span>
                        <span>{$_('gs.limit.item', { values: { limit: matches } })}</span>
                      </button>
                    {/each}
                  </div>
                {/if}
              </div>
              <!-- Search label: Set maximum file size | Maximum file size: {size} MB (tooltip + aria-label, per state) -->
              <button
                id="max-file-size"
                type="button"
                class="{TOGGLE} px-1.5 {sizeOn ? ON : OFF}"
                aria-pressed={sizeOn}
                aria-label={sizeTitle}
                title={sizeTitle}
                onclick={toggleSize}
              >
                <WeightIcon size={14} title="" />{sizeOn ? `:${sizeLabel(sizeMb)}MB` : ''}
              </button>
              <div class="relative flex items-center">
                <!-- Search label: Select size (tooltip + aria-label) -->
                <button
                  id="gs-size-menu-button"
                  type="button"
                  class="{TOGGLE} w-5 px-0 {sizeMenuOpen ? ON : OFF}"
                  aria-haspopup="dialog"
                  aria-expanded={sizeMenuOpen}
                  aria-controls={sizeMenuOpen ? 'gs-size-menu-popup' : undefined}
                  aria-label={$_('gs.size.menu')}
                  title={$_('gs.size.menu')}
                  onclick={toggleSizeMenu}
                >
                  <ChevronDownIcon size={12} title="" />
                </button>
                <!-- Search label: Select size (popup title + menu aria-label) -->
                <!-- tpl Popup anchored below the chevron (placement below-end, so it never
                     covers the trigger): draggable compact header, Esc / outside click /
                     right-click close. Content-sized height (tpl Scrollbar bounds it);
                     [&_.btn]:[font-size:inherit] keeps DaisyUI btn sizes at the root cascade
                     — the portal lands outside the search popup's own font root. -->
                <Popup
                  id="gs-size-menu-popup"
                  bind:open={sizeMenuOpen}
                  title={$_('gs.size.menu')}
                  compact
                  trapFocus={false}
                  width="320px"
                  anchorEl={sizeAnchor}
                  placement="below-end"
                  bodyClass="!p-1 [&_.btn]:[font-size:inherit]"
                  onClose={closeSizeMenu}
                >
                  <!-- Search label: Select size (menu aria-label) -->
                  <div role="menu" aria-label="{$_('gs.size.menu')}">
                    {#each SIZE_PRESETS as mb (mb)}
                      <!-- Search label: {size} MB (menu item) -->
                      <button
                        type="button"
                        role="menuitemradio"
                        aria-checked={sizeMb === mb}
                        class="flex w-full items-center gap-2 px-3 py-1.5 text-left whitespace-nowrap hover:bg-base-200 {sizeMb === mb ? 'bg-primary/20 text-primary' : ''}"
                        onclick={() => pickSize(mb)}
                      >
                        <span class="w-7 shrink-0 text-center {sizeMb === mb ? '' : 'text-base-content/50'}" aria-hidden="true">{sizeMb === mb ? '●' : '○'}</span>
                        <span>{$_('gs.size.item', { values: { size: sizeLabel(mb) } })}</span>
                      </button>
                    {/each}
                    <div class="my-1 h-px bg-base-300" role="separator"></div>
                    {#if sizeCustomOpen}
                      <!-- Custom size: any number of MB above zero, decimals included. The unit
                           label overlays the input's right end (the padding follows its width). -->
                      <div class="flex items-center gap-2 px-3 py-1.5" role="group" aria-label="{$_('gs.size.custom')}">
                        <!-- Search label: Size in MB (aria-label) | MB unit | Cancel (tooltip + aria-label) | Apply -->
                        <div class="relative w-24 [&>input]:pr-[var(--gs-size-unit-w,2.5rem)]">
                          <div use:trackOverlayWidth={'--gs-size-unit-w'} class="pointer-events-none absolute inset-y-0 right-2 flex items-center">
                            <span class="text-xs text-base-content/60">{$_('gs.size.mb')}</span>
                          </div>
                          <Input
                            id="gs-size-custom"
                            type="text"
                            maxlength={5}
                            initialFocus
                            selectInitialValue
                            value={sizeCustomText}
                            invalid={sizeCustomText !== '' && customMb === null}
                            ariaLabel={$_('gs.size.customMb')}
                            oninput={(e) => (sizeCustomText = (e.currentTarget as HTMLInputElement).value)}
                            onkeydown={onSizeCustomKeydown}
                          />
                        </div>
                        <button
                          id="gs-size-custom-cancel"
                          type="button"
                          class="{TOGGLE} w-5 px-0"
                          aria-label={$_('gs.size.cancel')}
                          title={$_('gs.size.cancel')}
                          onclick={closeSizeCustom}
                        >
                          <XIcon size={12} title="" />
                        </button>
                        <button
                          type="button"
                          class="btn btn-primary btn-xs"
                          disabled={customMb === null}
                          onclick={applySize}
                        >
                          {$_('gs.size.customApply')}
                        </button>
                      </div>
                      <p class="px-3 pb-1.5 text-xs text-base-content/50">{$_('gs.size.customHint')}</p>
                    {:else}
                      <!-- Search label: Custom… | Custom… ({size} MB) (menu item) -->
                      <button
                        type="button"
                        role="menuitemradio"
                        aria-checked={!sizeIsPreset}
                        class="flex w-full items-center gap-2 px-3 py-1.5 text-left whitespace-nowrap hover:bg-base-200 {!sizeIsPreset ? 'bg-primary/20 text-primary' : ''}"
                        onclick={openSizeCustom}
                      >
                        <span class="w-7 shrink-0 text-center {!sizeIsPreset ? '' : 'text-base-content/50'}" aria-hidden="true">{!sizeIsPreset ? '●' : '○'}</span>
                        <span>{sizeIsPreset ? $_('gs.size.custom') : $_('gs.size.customValue', { values: { size: sizeLabel(sizeMb) } })}</span>
                      </button>
                    {/if}
                  </div>
                </Popup>
              </div>
              <!-- Search label: Set time range | Search only files modified in the last {range} (tooltip + aria-label, per state) -->
              <button
                type="button"
                class="{TOGGLE} px-1.5 {recentOn ? ON : OFF}"
                aria-pressed={recentOn}
                aria-label={recentTitle}
                title={recentTitle}
                onclick={toggleRecent}
              >
                <ClockIcon size={14} title="" />{recentOn ? `:${periodLabel(recentHours)}` : ''}
              </button>
              <div class="relative flex items-center">
                <!-- Search label: Last modified (tooltip + aria-label) -->
                <button
                  id="gs-recent-menu-button"
                  type="button"
                  class="{TOGGLE} w-5 px-0 {recentMenuOpen ? ON : OFF}"
                  aria-haspopup="dialog"
                  aria-expanded={recentMenuOpen}
                  aria-controls={recentMenuOpen ? 'gs-recent-menu-popup' : undefined}
                  aria-label={$_('gs.recent.menu')}
                  title={$_('gs.recent.menu')}
                  onclick={toggleRecentMenu}
                >
                  <ChevronDownIcon size={12} title="" />
                </button>
                <!-- Search label: Last modified (popup title + menu aria-label) -->
                <!-- tpl Popup anchored below the chevron (placement below-end, so it never
                     covers the trigger): draggable compact header, Esc / outside click /
                     right-click close. Content-sized height (tpl Scrollbar bounds it);
                     [&_.btn]:[font-size:inherit] keeps DaisyUI btn sizes at the root cascade
                     — the portal lands outside the search popup's own font root. -->
                <Popup
                  id="gs-recent-menu-popup"
                  bind:open={recentMenuOpen}
                  title={$_('gs.recent.menu')}
                  compact
                  trapFocus={false}
                  width="320px"
                  anchorEl={recentAnchor}
                  placement="below-end"
                  bodyClass="!p-1 [&_.btn]:[font-size:inherit]"
                  onClose={closeRecentMenu}
                >
                  <!-- Search label: Last modified (menu aria-label) -->
                  <div role="menu" aria-label="{$_('gs.recent.menu')}">
                    {#each RECENT_PRESETS as hours (hours)}
                      <!-- Search label: Last {range} (menu item) -->
                      <button
                        type="button"
                        role="menuitemradio"
                        aria-checked={recentHours === hours}
                        class="flex w-full items-center gap-2 px-3 py-1.5 text-left whitespace-nowrap hover:bg-base-200 {recentHours === hours ? 'bg-primary/20 text-primary' : ''}"
                        onclick={() => pickRecent(hours)}
                      >
                        <span class="w-7 shrink-0 text-center {recentHours === hours ? '' : 'text-base-content/50'}" aria-hidden="true">{recentHours === hours ? '●' : '○'}</span>
                        <span>{$_('gs.recent.last', { values: { range: rangeLabel(hours) } })}</span>
                      </button>
                    {/each}
                    <div class="my-1 h-px bg-base-300" role="separator"></div>
                    <!-- Search label: Custom… | Custom… ({range}) (menu item) -->
                    <button
                      type="button"
                      role="menuitemradio"
                      aria-checked={!isPreset}
                      class="flex w-full items-center gap-2 px-3 py-1.5 text-left whitespace-nowrap hover:bg-base-200 {!isPreset ? 'bg-primary/20 text-primary' : ''}"
                      onclick={openCustom}
                    >
                      <span class="w-7 shrink-0 text-center {!isPreset ? '' : 'text-base-content/50'}" aria-hidden="true">{!isPreset ? '●' : '○'}</span>
                      <span>{isPreset ? $_('gs.recent.custom') : $_('gs.recent.customValue', { values: { range: rangeLabel(recentHours) } })}</span>
                    </button>
                    {#if customOpen}
                      <!-- Custom range: any number of hours above zero, decimals included. -->
                      <div class="flex items-center gap-2 px-3 py-1.5" role="group" aria-label="{$_('gs.recent.custom')}">
                        <!-- Search label: Hours (aria-label) | Apply (tooltip + aria-label) -->
                        <div class="w-20">
                          <Input
                            id="gs-recent-custom"
                            type="text"
                            maxlength={5}
                            initialFocus
                            selectInitialValue
                            value={customText}
                            invalid={customText !== '' && customHours === null}
                            ariaLabel={$_('gs.recent.customHours')}
                            oninput={(e) => (customText = (e.currentTarget as HTMLInputElement).value)}
                            onkeydown={onCustomKeydown}
                          />
                        </div>
                        <span class="text-xs text-base-content/60">{$_('gs.recent.customHours')}</span>
                        <button
                          type="button"
                          class="btn btn-primary btn-xs"
                          disabled={customHours === null}
                          onclick={applyCustom}
                        >
                          {$_('gs.recent.customApply')}
                        </button>
                      </div>
                      <p class="px-3 pb-1.5 text-xs text-base-content/50">{$_('gs.recent.customHint')}</p>
                    {/if}
                  </div>
                </Popup>
              </div>
            </div>
          {:else}
            <div class="pointer-events-auto flex items-center gap-0.5">
              <!-- Search label: Use ignore files (tooltip + aria-label) -->
              <button
                type="button"
                class="{TOGGLE} px-1.5 {sel.useIgnoreFiles ? ON : OFF}"
                aria-pressed={sel.useIgnoreFiles}
                aria-label={$_('gs.ignore.use')}
                title={$_('gs.ignore.use')}
                onclick={() => (sel.useIgnoreFiles = !sel.useIgnoreFiles)}
              >
                <IgnoreIcon size={14} title="" />{sel.useIgnoreFiles ? $_('gs.opt.on') : ''}
              </button>
              <!-- Search label: Search ignore rules (tooltip + aria-label) -->
              <button
                type="button"
                class="{TOGGLE} w-5 px-0 {ignoreRulesOpen ? ON : OFF}"
                aria-haspopup="dialog"
                aria-expanded={ignoreRulesOpen}
                aria-label={$_('gs.ignore.rules')}
                title={$_('gs.ignore.rules')}
                onclick={onToggleIgnoreRules}
              >
                <ChevronDownIcon size={12} class="transition-transform {ignoreRulesOpen ? 'rotate-180' : ''}" title="" />
              </button>
              {#if sawHiddenFolder}
                <!-- Search label: Hidden folders | Skip hidden folders. (tooltip + aria-label) -->
                <button
                  type="button"
                  class="{TOGGLE} w-6 px-0 {hiddenOn ? ON : OFF}"
                  aria-pressed={hiddenOn}
                  aria-label={$_('gs.filter.skipHiddenFolders')}
                  title={$_('gs.filter.skipHiddenFolders')}
                  onclick={() => (sel.skipHiddenFolders = !sel.skipHiddenFolders)}
                >
                  <EyeOffIcon size={14} title="" />
                </button>
              {/if}
              {#if systemRel}
                <!-- Search label: System folders | Skip system folders. (tooltip + aria-label; locked: On at a drive root, Off inside a system folder) -->
                <button
                  type="button"
                  class="{TOGGLE} w-6 px-0 cursor-default {systemRel === 'contains' ? ON : OFF}"
                  aria-pressed={systemRel === 'contains'}
                  aria-disabled="true"
                  aria-label={$_('gs.filter.skipSystemFolders')}
                  title={$_('gs.filter.skipSystemFolders')}
                >
                  <ShieldIcon size={14} title="" />
                </button>
              {/if}
            </div>
          {/if}
        </div>
      </div>
    </div>
  {/each}
</div>
