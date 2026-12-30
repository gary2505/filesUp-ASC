<script lang="ts">
  // src/lib/global-search-v1/global-search.svelte
  // Global Search popup root (global-search-v1). Owns search/preview state, the
  // four-region layout (Ftop / Fleft / Fright / FstatusBar) and the supersede-cancel
  // guards (fix #8). Closing snapshots everything into search-session.ts: the tab-bar's
  // "Open last search" puts the exact session back (results included) without re-running.
  import { tick } from 'svelte';
  import { invoke } from '@tauri-apps/api/core';
  import Popup from '$lib/ui/tpl/popup.svelte';
  import { _, number } from 'svelte-i18n';
  import { dirtyFiles } from '$lib/shared/dirtyFiles.store';
  import XIcon from '$lib/ui/icons/x.svelte';
  import BroomIcon from '$lib/ui/icons/broom.svelte';
  import { basenameOf } from './path-utils';
  import { filePatternSignature } from './file-pattern';
  import { canReplace as canReplaceGuard, isFullLoad, shouldClearDirty, shouldMarkDirty, type ReplaceGuard } from './replace-state';
  import {
    onSearchProgress,
    probeExclusions,
    rootHasSubfolders,
    searchLargest,
    searchNames,
    searchRecent,
    searchText,
    NAMES_LIMIT,
    TEXT_LIMIT,
    type SearchCall
  } from './services/search.service';
  import { buildSearchFilters, defaultFilterSelection, type ExclusionProbeView, type FilterSelection } from './search-filters';
  import {
    narrowResults,
    planFilterRefresh,
    type BaseBranches,
    type FilterBase,
    type FilterRefreshPlan,
    type ResultLists
  } from './smart-refresh';
  import { SearchScheduler, type SearchBranches, type SearchHint, type SearchInput } from './search-schedule';
  import {
    closeGlobalSearch,
    clearFocusFind,
    searchPopupStore,
    toggleGlobalSearchReplace
  } from './stores/search-popup.store';
  import { loadSearchPrefs, saveSearchPrefs, type ResultPanelMode, type SearchPosition, type SearchPrefs } from './search-prefs';
  import {
    hasLastSearch,
    loadSearchSession,
    saveSearchSession,
    type QuickScanRow,
    type SearchSessionSnapshot
  } from './search-session';
  import RefreshIcon from '$lib/ui/icons/refresh.svelte';
  import { kindOf } from '$lib/P3/Preview/filetypes';
  import { modePattern, type MatchMode } from '$lib/P3/Preview/codemirror/cm-match-mode';
  import type {
    NameEntry,
    PreviewReveal,
    PreviewState,
    ReplaceRequest,
    SearchMode,
    SearchStatus,
    StatEntry,
    TextMatchView,
    HitKind
  } from './types';
  import { classifyAll, kindVisible } from './match-kind';
  import { findProjectRoot } from './project-root';
  import SearchHeader, { recordSearchPath } from './search-header.svelte';
  import FindBar from './find-bar.svelte';
  import FilterRows from './filter-rows.svelte';
  import QuickPanel from './quick-panel.svelte';
  import SearchResults from './search-results.svelte';
  import SearchContextMenus from './search-context-menus.svelte';
import SearchPreview from './search-preview.svelte';
import SearchStatusBar from './search-status-bar.svelte';
import IgnoreRulesPanel from './ignore-rules-panel.svelte';
import ContextMenu from '$lib/ui/tpl/contex-menu.svelte';
import type { ContextMenuItem } from '$lib/ui/tpl/context-menu';
import { p3Actions } from '$lib/P3/Preview/stores/p3.store';
import * as fileOps from '$lib/P2/parts/fileOperations';
import { showPropertiesDialog } from '$lib/folderTree/properties/folder-properties-store';

  interface FindBarApi {
    focus(): void;
  }
  interface PopupApi {
    toggleFullscreen(): void;
    requestClose(reason?: 'programmatic' | 'close-button'): void;
    isFullscreen(): boolean;
  }
  interface PreviewApi {
    seedReplace(q: ReplaceRequest): void;
    runReplaceAllNow(): number;
    undoReplaceAllNow(): void;
  }

  const PREVIEW_MAX_BYTES = 2 * 1024 * 1024;
  /** Expanded popup (results or ignore rules open) is this fraction of the viewport,
   *  ~95%: it must not fill the screen edge to edge. Collapsed (no results) hugs its rows. */
  const POPUP_HEIGHT_RATIO = 0.95;
  /** Hard cap for the expanded height: 95% of the old absolute cap (1360px). Without it
   *  a tall window made the plain viewport ratio TALLER than the pre-change popup (user:
   *  "it get longer") — the expanded height must stay below what the old code showed. */
  const POPUP_MAX_HEIGHT = Math.round(1360 * POPUP_HEIGHT_RATIO);
  /** Live viewport height — bounds the expanded popup (Popup clamps both min/max to
   *  calc(100dvh - 1rem) and repositions to the top) and stays correct across resizes. */
  let viewportHeight = $state(1080);
  let viewportWidth = $state(1280);
  /** Quick mode (recent/largest) only: the query search's debounce lives in search-schedule.ts. */
  const QUICK_DEBOUNCE_MS = 300;
  /** The subfolders check waits for the folder path to settle: it is typed character by character. */
  const SUBFOLDERS_CHECK_DEBOUNCE_MS = 200;

  // ---- popup plumbing -------------------------------------------------
  let open = $state(false);
  let fullscreen = $state(false);
  /** Open anchor: the tab-bar search icon (id gs-top-search) — looked up on every fresh
   *  open and used for the popup's top edge. When the P2 panel (id P2) exists the popup
   *  is positioned via tpl `point` with its left edge on P2's left edge and its top
   *  aligned with the icon; without P2 (or the icon) the Popup falls back to its
   *  centered placement. */
  let popupAnchor = $state<HTMLElement | null>(null);
  /** Viewport point for tpl `point` positioning: P2's left edge, icon's top. */
  let defaultPopupPoint = $state<{ x: number; y: number } | null>(null);
  let popupPosition = $state<SearchPosition>('default');
  let resultPanelMode = $state<ResultPanelMode>('auto');
  let contextMenus = $state<{ handleContextMenu: (event: MouseEvent) => void }>();
  const popupPoint = $derived.by(() => {
    if (popupPosition === 'default') return defaultPopupPoint;
    const x = popupPosition === 'left' ? 8 : popupPosition === 'right' ? viewportWidth - 8 : viewportWidth / 2;
    return { x, y: defaultPopupPoint?.y ?? 8, align: popupPosition };
  });
  let popupRef: PopupApi | null = $state(null);
  let findBarRef: FindBarApi | null = $state(null);
  let previewRef: PreviewApi | null = $state(null);
  const popupState = $derived($searchPopupStore);

  $effect(() => {
    if (popupState.open && !open) {
      const prefs = loadSearchPrefs();
      popupPosition = prefs.popupPosition;
      resultPanelMode = prefs.resultPanelMode;
      // Open. "Open last search" (intent 'restore') puts the snapshotted session back
      // verbatim — results, selection, scroll included — and never re-runs a search;
      // after a restart (memory gone) it rebuilds the context from the persisted last
      // path + Find text and waits for Refresh. A new search keeps the last path and
      // the reusable settings but starts with an empty Find text and no results.
      if (popupState.intent === 'restore' && hasLastSearch()) {
        suppressSearch.on = true;
        resetResults();
        const snap = loadSearchSession();
        if (snap) applySnapshot(snap);
        else {
          applyPrefs(prefs);
          searchFolder = prefs.lastPath;
          query = prefs.lastQuery;
        }
      } else {
        resetResults();
        applyPrefs(prefs);
        // Every new search keeps the last search path (prefs); the opener's seed (the
        // active panel) only fills in before the first search ever ran.
        searchFolder = prefs.lastPath || popupState.seedPath;
        if (popupState.initialMode) forceMode(popupState.initialMode, popupState.initialQuickRow);
      }
      popupAnchor = document.getElementById('gs-top-search');
      // Left edge at the P2 panel's left edge, top aligned with the tab-bar icon
      // (tpl `point` wins over anchorEl; null falls back to the anchor placement).
      const p2 = document.getElementById('P2');
      defaultPopupPoint =
        popupAnchor && p2
          ? {
              x: Math.round(p2.getBoundingClientRect().left),
              y: Math.round(popupAnchor.getBoundingClientRect().top)
            }
          : null;
      open = true;
      if (!searchFolder) void tick().then(chooseFolder);
      // The search effects fired by the restore pass must see the flag; the next genuine
      // user change re-runs them with it cleared (a plain holder never re-runs an
      // effect — object on purpose: reassigning a bare let inside an $effect trips the
      // non_reactive_update warning). One macrotask later is safely after this flush.
      setTimeout(() => (suppressSearch.on = false), 0);
    }
    if (!popupState.open && open) {
      // Snapshot BEFORE anything tears down: results, selection, preview, expanded
      // groups and the Fleft scroll go to search-session.ts verbatim.
      captureSession();
      open = false;
      // Closed: a query search nobody is looking at must not keep reading the disk.
      scheduler.stop();
      // The rules editor goes with the popup; its draft never outlives it.
      ignoreRulesOpen = false;
    }
    if (popupState.focusFind) {
      findBarRef?.focus();
      clearFocusFind();
    }
  });

  /** Restoring a session must not re-run anything: set while the open effect applies a
   *  snapshot or the persisted context, cleared one macrotask later. Plain (non-reactive)
   *  on purpose — flipping it must not re-trigger the very search effects it gates; the
   *  next genuine user change re-runs them with the flag already clear. Object holder so
   *  the mutation never looks like a reactive update. */
  const suppressSearch: { on: boolean } = { on: false };

  function handleClose(): void {
    // Fires for EVERY close path (✕ requestClose / Esc / overlay / context-menu) — but
    // always AFTER the Popup already flipped its bound `open` to false. The snapshot
    // must happen here: the open effect's close branch only ever sees both flags false
    // and never captures (it stays as the safety net for a direct store close).
    captureSession();
    // The same teardown the close branch would have done.
    scheduler.stop();
    ignoreRulesOpen = false;
    open = false;
    closeGlobalSearch();
  }

  /** Live Fleft scroll, tracked onscroll: the results pane is already unmounted by the
   *  time the close path runs, so captureSession cannot read its scrollTop there. */
  let fleftScroll = 0;

  // ---- search state ---------------------------------------------------
  let searchFolder = $state('');
  let modes: Record<SearchMode, boolean> = $state({ text: true, file: false, folder: false, quick: false });
  let query = $state('');
  let caseSensitive = $state(false);
  let wholeWord = $state(false);
  let useRegex = $state(false);
  /** Contains / Starts with / Ends with: Text search only (same modes as the CM find widget). */
  let matchMode = $state<MatchMode>('contains');
  let filterSel: FilterSelection = $state(defaultFilterSelection());
  /** Root ignore rules are read when a search starts. A save in the rules editor bumps
   *  this, so the current search runs again and picks the new rules up. */
  let rulesRevision = $state(0);
  let ignoreRulesOpen = $state(false);
  /** Folder the ignore-rules editor was opened for: its draft can only be saved there. */
  let ignoreDraftRoot = $state('');
  /** The editor has unsaved rules (the chevron then keeps it open). */
  let ignoreDraftDirty = $state(false);
  /** The search details block (Include / Exclude, block 2 of the top area) is shown.
   *  Toggled by the header's kebab icon or Ctrl+Shift+J; restored with the preferences. */
  let detailsOpen = $state(true);
  let quickSizeMb = $state(100);
  let quickRow = $state<'recent' | 'largest' | 'opened' | null>(null);
  /** Bumped by the Find row's Refresh while Quick mode is active: the quick effect reads
   *  it so the current row's scan runs again without a settings change. */
  let quickRefreshTick = $state(0);
  /** The walk met a folder with the Windows Hidden attribute (the Exclude row's icon
   *  shows it). Resets when the search root changes or the popup reopens. */
  let sawHiddenFolder = $state(false);
  /** Folders Windows refused to list in the latest search (the status bar's summary). */
  let skippedDenied = $state(0);

  // ---- File-pattern auto-switch -------------------------------------------
  // A glob-like query ("*.ico", "?.txt") means the user is hunting an entry NAME,
  // not text: the scope switches to File once per meaningful pattern (literal edits
  // share a signature and never re-trigger), and the user's own checkbox choice
  // stands until the query changes meaningfully (a new signature).
  /** Signature of the pattern the auto-switch last applied to (armed: no re-fire). */
  let autoSwitchSig = $state<string | null>(null);
  /** Modes before that switch — the inline hint's Undo puts them back. */
  let autoSwitchPrevModes: Record<SearchMode, boolean> | null = null;
  /** The first-time inline hint is showing under the Find input. */
  let autoSwitchHint = $state(false);
  /** The hint was shown once (persisted with the prefs; never shown again). */
  let autoSwitchHintSeen = $state(false);

  let nameEntries = $state<NameEntry[]>([]);
  let textMatches = $state<TextMatchView[]>([]);
  let statEntries = $state<StatEntry[]>([]);
  let nameTruncated = $state(false);
  let textInfo = $state<{ truncated: boolean; skippedSize: number; skippedBinary: number }>({
    truncated: false,
    skippedSize: 0,
    skippedBinary: 0
  });
  /** Search limit per branch (the Include row's limit dropdown): the file and folder
   *  name search starts at 1,000, the text search at 2,000; each keeps its own selection
   *  while the popup is open. */
  let nameLimit = $state(NAMES_LIMIT);
  let textLimit = $state(TEXT_LIMIT);
  /** The dropdown edits the text branch's limit while Text is on, else the name branches' one. */
  const activeLimit = $derived(modes.text ? textLimit : nameLimit);

  function setSearchLimit(limit: number): void {
    if (modes.text) textLimit = limit;
    else nameLimit = limit;
  }
  /** Each branch's "Search stopped at N matches…" notice when Rust stopped at its
   *  selected limit — truncated says so without claiming whether more matches exist —
   *  and empty while it finished below it (the normal counts show then). */
  const nameCapped = $derived(nameTruncated ? $_('gs.results.limitReached', { values: { limit: nameLimit } }) : '');
  const textCapped = $derived(textInfo.truncated ? $_('gs.results.limitReached', { values: { limit: textLimit } }) : '');
  /** Both notices in one string for the status bar's capped chip tooltip; empty while none. */
  const cappedText = $derived([nameCapped, textCapped].filter(Boolean).join('\n'));
  let status: SearchStatus = $state({ kind: 'idle' });
  /** True once any search branch actually ran this open: Refresh stays offered after
   *  the Find text is gone. */
  let hasSearched = $state(false);
  let selectedPath = $state<string | null>(null);
  let navIndex = $state(-1);
  /** Per-file expanded state of the grouped text results: owned here (bound into
   *  SearchResults) so the last-search session can snapshot and restore it. */
  let expandedFiles = $state<Record<string, boolean>>({});
  /** Kind chips filter (match-kind.ts): null = All; a kind shows only its rows. */
  let kindFilter = $state<HitKind | null>(null);
  /** Non-null when the shown text results are the wider project-root re-run that
   *  followed zero matches in the searched folder (value = that folder). */
  let widerFrom = $state<string | null>(null);
  let preview: PreviewState = $state({ status: 'none', path: null, content: null, reveal: null });

  // ---- Replace (v2) state ------------------------------------------------
  // Read-only until an explicit Replace-all; write path = dirtyFiles.save →
  // write_text_file (existing save flow, toasts included). Replace is only allowed
  // when the FULL file was loaded (read_text_slice truncation must never be saved).
  let previewEditable = $state(false);
  let previewFullLoaded = $state(false);
  let replaceInput = $state('');
  let replaceUndoable = $state(false);
  let originalContent = '';
  let latestContent = '';

  const quickMode = $derived(modes.quick);
  const hasResults = $derived(nameEntries.length + textMatches.length + statEntries.length > 0);
  /** The "Select a file to preview" hint shows only after a completed search returned results. */
  const showEmptyHint = $derived(status.kind === 'done' && hasResults);
  const fileOnly = $derived(modes.file && !modes.text && !modes.folder);
  const folderOnly = $derived(modes.folder && !modes.text && !modes.file);
  const matchKind = $derived<'file' | 'folder' | 'both'>(fileOnly ? 'file' : folderOnly ? 'folder' : 'both');
  const anyNameMode = $derived(modes.file || modes.folder);
  /** Replace row requested (Ctrl+H / chevron); Ctrl+F clears it. */
  const showReplace = $derived(popupState.showReplace);
  /** Replace row: shown whenever requested — the chevron must never dead-end, so the
   *  Text-mode gate is gone; the Replace-all button keeps its own guard instead. */
  const replaceVisible = $derived(showReplace);
  /** The one filter set for every disk search (names, text, quick): Advanced categories +
   *  the Include / Exclude rows. Defaults = hidden and dot folders excluded. */
  const effectiveFilters = $derived(buildSearchFilters(filterSel));

  /** Replace target availability: selected, queried, previewable, and fully loaded. */
  const replaceGuard: ReplaceGuard = $derived({
    hasSelection: selectedPath !== null,
    hasQuery: query.trim().length > 0,
    previewable: preview.status === 'ready',
    fullLoaded: previewFullLoaded
  });
  const replaceAllowed = $derived(canReplaceGuard(replaceGuard));
  const previewDirty = $derived(!!selectedPath && dirtyFiles.isDirty(selectedPath, $dirtyFiles));

  /** Text matches grouped per file for Fleft. */
  const groupedText = $derived.by(() => {
    const groups: { path: string; matches: TextMatchView[] }[] = [];
    const byPath = new Map<string, { path: string; matches: TextMatchView[] }>();
    for (const m of textMatches) {
      let g = byPath.get(m.path);
      if (!g) {
        g = { path: m.path, matches: [] };
        byPath.set(m.path, g);
        groups.push(g);
      }
      g.matches.push(m);
    }
    return groups;
  });

  /** Flat navigation list for the Find-bar ↑↓ (fix #4: GLOBAL results, across files). */
  const navList = $derived.by(() => {
    if (quickMode) return [] as { path: string; line: number | null; match: TextMatchView | null; entry: NameEntry | StatEntry | null }[];
    const list: { path: string; line: number | null; match: TextMatchView | null; entry: NameEntry | StatEntry | null }[] = [];
    if (modes.text) {
      if (textOnlyModes()) {
        // Same visibility rule as the results list (match-kind.ts): a chip filter narrows
        // the walk; "All" skips the collapsed comment/test rows so ↑↓ never lands on a
        // row that is not rendered.
        for (const m of textMatches) {
          if (!kindVisible(m.kind, kindFilter)) continue;
          list.push({ path: m.path, line: m.line, match: m, entry: null });
        }
      }
    }
    if (modes.file || modes.folder) {
      for (const e of nameEntries) list.push({ path: e.path, line: null, match: null, entry: e });
    }
    return list;
  });

  function textOnlyModes(): boolean {
    return modes.text && !modes.file && !modes.folder;
  }

  function resetResults(): void {
    cancelActiveSearch();
    scheduler.stop();
    nameEntries = [];
    textMatches = [];
    statEntries = [];
    nameTruncated = false;
    textInfo = { truncated: false, skippedSize: 0, skippedBinary: 0 };
    kindFilter = null;
    widerFrom = null;
    status = { kind: 'idle' };
    selectedPath = null;
    navIndex = -1;
    preview = { status: 'none', path: null, content: null, reveal: null };
    previewEditable = false;
    previewFullLoaded = false;
    replaceUndoable = false;
    replaceInput = '';
    originalContent = '';
    latestContent = '';
    quickRow = null;
    query = '';
    modes = { text: true, file: false, folder: false, quick: false };
    filterSel = defaultFilterSelection();
    nameLimit = NAMES_LIMIT;
    textLimit = TEXT_LIMIT;
    hasSearched = false;
    ignoreRulesOpen = false;
    ignoreDraftDirty = false;
    sawHiddenFolder = false;
    skippedDenied = 0;
    autoSwitchSig = null;
    autoSwitchPrevModes = null;
    autoSwitchHint = false;
    expandedFiles = {};
    clearBase();
  }

  // ---- last-search session (search-session.ts) -------------------------
  /** Everything on screen right now, saved for the next "Open last search". */
  function captureSession(): void {
    saveSearchSession({
      searchFolder,
      query,
      modes: { ...modes },
      caseSensitive,
      wholeWord,
      useRegex,
      matchMode,
      filterSel: { ...filterSel },
      detailsOpen,
      quickSizeMb,
      quickRow,
      nameLimit,
      textLimit,
      nameEntries: [...nameEntries],
      textMatches: [...textMatches],
      statEntries: [...statEntries],
      nameTruncated,
      textInfo: { ...textInfo },
      status: status.kind === 'searching' ? { kind: 'idle' } : { ...status },
      hasSearched,
      selectedPath,
      navIndex,
      preview: { ...preview },
      previewEditable,
      previewFullLoaded,
      replaceUndoable,
      replaceInput,
      originalContent,
      latestContent,
      sawHiddenFolder,
      skippedDenied,
      autoSwitchSig,
      autoSwitchHintSeen,
      expandedFiles: { ...expandedFiles },
      scrollTop: document.getElementById('Fleft')?.scrollTop ?? fleftScroll
    });
  }

  /** Put a snapshot back verbatim — no search runs (suppressSearch), the results,
   *  selection, preview, expanded groups and scroll come back as they were. */
  function applySnapshot(s: SearchSessionSnapshot): void {
    searchFolder = s.searchFolder;
    query = s.query;
    modes = { ...s.modes };
    caseSensitive = s.caseSensitive;
    wholeWord = s.wholeWord;
    useRegex = s.useRegex;
    matchMode = s.matchMode;
    filterSel = { ...s.filterSel };
    detailsOpen = s.detailsOpen;
    quickSizeMb = s.quickSizeMb;
    quickRow = s.quickRow;
    nameLimit = s.nameLimit;
    textLimit = s.textLimit;
    nameEntries = [...s.nameEntries];
    // Snapshots taken before the kind classifier lack `kind` — reclassify (idempotent
    // for current ones) so the chips and the ranking work on restored results too.
    textMatches = classifyAll(s.textMatches);
    statEntries = [...s.statEntries];
    nameTruncated = s.nameTruncated;
    textInfo = { ...s.textInfo };
    status = { ...s.status };
    hasSearched = s.hasSearched;
    selectedPath = s.selectedPath;
    navIndex = s.navIndex;
    preview = { ...s.preview };
    previewEditable = s.previewEditable;
    previewFullLoaded = s.previewFullLoaded;
    replaceUndoable = s.replaceUndoable;
    replaceInput = s.replaceInput;
    originalContent = s.originalContent;
    latestContent = s.latestContent;
    sawHiddenFolder = s.sawHiddenFolder;
    skippedDenied = s.skippedDenied;
    autoSwitchSig = s.autoSwitchSig;
    autoSwitchHintSeen = s.autoSwitchHintSeen;
    expandedFiles = { ...s.expandedFiles };
    // The restored results become the smart base: a later filter-only change narrows
    // them instead of re-running (the key comes from the restored inputs).
    captureBase(
      {
        text: s.modes.text,
        names: s.modes.file || s.modes.folder,
        quickRow: s.quickRow === 'recent' || s.quickRow === 'largest' ? s.quickRow : null
      },
      s.filterSel,
      s.modes.quick ? quickKeyOf(s.quickRow, s.quickSizeMb) : searchKey(),
      {
        nameEntries: s.nameEntries,
        textMatches, // the classified copies, not the raw snapshot arrays
        statEntries: s.statEntries,
        statTruncated: s.status.truncated
      }
    );
    // The results grid only exists after the popup re-renders.
    void tick().then(() => {
      const el = document.getElementById('Fleft');
      if (el) el.scrollTop = s.scrollTop;
    });
  }

  /** Menu "New X Search": start empty in the requested mode (Quick keeps its exclusive
   *  rule and starts on the requested scan row). Settings and the last path stay. */
  function forceMode(mode: SearchMode, quickRowId: QuickScanRow | null): void {
    if (mode === 'quick') {
      modes = { text: false, file: false, folder: false, quick: true };
      quickRow = quickRowId ?? 'recent';
    } else {
      modes = { text: mode === 'text', file: mode === 'file', folder: mode === 'folder', quick: false };
      quickRow = null;
    }
    statEntries = [];
  }

  /** Restart restore: the last user search preferences (search-prefs.ts) come back on
   *  every fresh open — modes, Find options, Include / Exclude filters, limits and the
   *  details block. Subfolders always starts checked again (per-root invariant). */
  function applyPrefs(p: SearchPrefs): void {
    modes = { ...p.modes };
    caseSensitive = p.caseSensitive;
    wholeWord = p.wholeWord;
    useRegex = p.useRegex;
    matchMode = p.matchMode;
    detailsOpen = p.detailsOpen;
    filterSel = { ...p.filterSel, subfolders: true };
    nameLimit = p.nameLimit;
    textLimit = p.textLimit;
    quickSizeMb = p.quickSizeMb;
    autoSwitchHintSeen = p.autoSwitchHintSeen;
    // Quick mode's row is not persisted: it starts on the default row.
    if (modes.quick && !quickRow) quickRow = 'recent';
  }

  /** Persist the preferences on every change while the popup is open; the next open
   *  (and the next app start) restores them. */
  $effect(() => {
    if (!open) return;
    const prefs: SearchPrefs = {
      modes: { ...modes },
      caseSensitive,
      wholeWord,
      useRegex,
      matchMode,
      popupPosition,
      resultPanelMode,
      detailsOpen,
      filterSel: { ...filterSel, subfolders: true },
      nameLimit,
      textLimit,
      quickSizeMb,
      autoSwitchHintSeen,
      // The last search path + Find text survive restarts ("Open last search" after one
      // rebuilds the context; every new search keeps the path). Results stay in memory.
      lastPath: searchFolder,
      lastQuery: query
    };
    saveSearchPrefs(prefs);
  });

  const resultsExpanded = $derived(hasResults || resultPanelMode === 'always');

  /** Expanded height: POPUP_HEIGHT_RATIO of the live viewport, capped by POPUP_MAX_HEIGHT.
   *  Drives the grid's animated min-height and caps Popup's maxHeight (a tall Ftop can't
   *  push past it); the leftover viewport keeps the app status bar clear. */
  const popupExpandedHeight = $derived(Math.min(Math.round(viewportHeight * POPUP_HEIGHT_RATIO), POPUP_MAX_HEIGHT));

  // ---- search orchestration (supersede-cancel, fix #8) ----------------
  // Quick mode (recent/largest) uses the single-call guard in this block; the query
  // search runs through `scheduler` (search-schedule.ts), which owns its debounce,
  // minimum lengths and request sequence.
  let searchSeq = 0;
  let activeSearch: SearchCall<unknown> | null = null;
  let progressUnsub: (() => void) | null = null;

  function cancelActiveSearch(): void {
    searchSeq++;
    activeSearch?.cancel();
    activeSearch = null;
    progressUnsub?.();
    progressUnsub = null;
  }

  /** Binds a call's progress heartbeat to the status while `isCurrent()` holds. */
  function watchProgress(call: SearchCall<unknown>, isCurrent: () => boolean): () => void {
    return onSearchProgress(call.opId, (p) => {
      if (!isCurrent()) return;
      // The Hidden folders icon lights up for the rest of the popup: any heartbeat or
      // the final "done" may carry the fact that the walk met a hidden folder.
      if (p.sawHidden) sawHiddenFolder = true;
      // The access-restrictions summary tracks the latest count the walk reported.
      if (p.denied) skippedDenied = p.denied;
      // Only the scanning heartbeats carry a count: a "done" emitted just before the
      // result must not pull a settled search back to "searching".
      if (p.phase !== 'scanning') return;
      status = { ...status, kind: 'searching', scanned: p.scanned };
    });
  }

  function isStale(seq: number): boolean {
    return seq !== searchSeq;
  }

  /** Status for a request that failed while it was still the current one. */
  function errorStatus(e: unknown): SearchStatus {
    const err = e as { name?: string; message?: string } | null;
    // Rust's E_CANCELED, or the frontend abort (GPS cancel / timeout) that asked for it.
    if (err?.message?.includes('E_CANCELED') || err?.name === 'AbortError' || err?.name === 'CanceledError') {
      return { kind: 'cancelled' };
    }
    // Windows denied the SELECTED search folder itself: its own line under the Search row.
    if (err?.message?.includes('E_ACCESS_DENIED')) {
      return { kind: 'error', accessDenied: true };
    }
    return { kind: 'error', message: e instanceof Error ? e.message : String(e) };
  }

  // ---- smart filter refresh: the base result stays in memory -------------
  // The last COMPLETED run keeps its results + the filter selection it used
  // (smart-refresh.ts): a filter-only change narrows that base on the client, and
  // removing the added filters brings the base back. Any other change re-runs the disk
  // search, which then becomes the new base. Plain module state: the effects read it
  // without tracking it — a completed run must not re-trigger them.
  let baseKey: string | null = null;
  let baseFilters: FilterBase | null = null;
  let baseNameEntries: NameEntry[] = [];
  let baseTextMatches: TextMatchView[] = [];
  let baseStatEntries: StatEntry[] = [];
  let baseStatTruncated = false;

  function cloneSel(sel: FilterSelection): FilterSelection {
    return { ...sel, manualInclude: [...sel.manualInclude], manualExclude: [...sel.manualExclude] };
  }

  /** Identity of the request the disk search would run — everything it depends on
   *  EXCEPT the filter selection, which the smart plan compares separately. */
  function searchKey(): string {
    void [caseSensitive, wholeWord, useRegex, matchMode, nameLimit, textLimit, rulesRevision];
    return [
      searchFolder,
      query,
      modes.text ? 1 : 0,
      modes.file ? 1 : 0,
      modes.folder ? 1 : 0,
      caseSensitive ? 1 : 0,
      wholeWord ? 1 : 0,
      useRegex ? 1 : 0,
      matchMode,
      nameLimit,
      textLimit,
      rulesRevision
    ].join('\u0001');
  }

  /** Identity of one quick scan: its row, its size bound, the rules revision and the
   *  Refresh tick (the query search ignores all of these — see searchKey). */
  function quickKeyOf(row: 'recent' | 'largest' | 'opened' | null, sizeMb: number): string {
    return [searchFolder, row ?? '', sizeMb, rulesRevision, quickRefreshTick].join('\u0001');
  }

  /** A completed run becomes the smart base: its results stay in memory for the next
   *  filter-only change. */
  function captureBase(
    branches: BaseBranches,
    sel: FilterSelection,
    key: string,
    lists: { nameEntries?: NameEntry[]; textMatches?: TextMatchView[]; statEntries?: StatEntry[]; statTruncated?: boolean }
  ): void {
    baseKey = key;
    baseFilters = { sel: cloneSel(sel), branches };
    baseNameEntries = lists.nameEntries ?? [];
    baseTextMatches = lists.textMatches ?? [];
    baseStatEntries = lists.statEntries ?? [];
    baseStatTruncated = lists.statTruncated ?? false;
  }

  /** Results are gone (reset / clear): nothing is left to narrow. */
  function clearBase(): void {
    baseKey = null;
    baseFilters = null;
    baseNameEntries = [];
    baseTextMatches = [];
    baseStatEntries = [];
    baseStatTruncated = false;
  }

  /** Done status for a base-derived display: the walk facts (truncation, skips) stay
   *  the base run's own. */
  function baseDoneStatus(): SearchStatus {
    return {
      kind: 'done',
      truncated: nameTruncated || textInfo.truncated,
      skippedSize: textInfo.skippedSize,
      skippedBinary: textInfo.skippedBinary,
      skippedDenied
    };
  }

  /** Put one set of result lists on screen (the base narrowed, or the base as-is). */
  function showBaseLists(lists: ResultLists): void {
    cancelActiveSearch();
    scheduler.stop();
    nameEntries = lists.nameEntries;
    textMatches = lists.textMatches;
    statEntries = lists.statEntries;
    // The list no longer says so itself (no "No results yet" row): a narrowing that
    // filters everything out reports it in the status bar, like a search that finds nothing.
    status = {
      ...baseDoneStatus(),
      message: lists.nameEntries.length + lists.textMatches.length + lists.statEntries.length === 0 ? { key: 'gs.status.noResults' } : undefined
    };
    navIndex = -1;
    hasSearched = true;
  }

  /** The smart path: narrow the kept base result with the added filters — no disk walk. */
  function applyNarrowing(plan: Extract<FilterRefreshPlan, { kind: 'client' }>): void {
    showBaseLists(
      narrowResults(
        { nameEntries: baseNameEntries, textMatches: baseTextMatches, statEntries: baseStatEntries },
        searchFolder,
        plan
      )
    );
  }

  /** The added filters are gone again: the kept base result shows unchanged. */
  function restoreBase(): void {
    showBaseLists({ nameEntries: baseNameEntries, textMatches: baseTextMatches, statEntries: baseStatEntries });
  }

  $effect(() => {
    // Quick mode runs through its own effect below.
    if (modes.quick) return;
    // A restored session reopens with its old results on screen: nothing re-runs until
    // the user changes something (suppressSearch is plain — see the open effect).
    if (suppressSearch.on) return;
    // Smart filter refresh: when ONLY the filter selection changed and every change is
    // a narrowing against the kept base result, re-shape that base on the client — no
    // disk walk. The key check makes sure query, scope, options, limits and rules did
    // not move (search-schedule.ts then never sees a filter-only change at all).
    const key = searchKey();
    const branches: BaseBranches = { text: modes.text, names: modes.file || modes.folder, quickRow: null };
    const plan = planFilterRefresh(baseFilters, filterSel, branches);
    if (plan.kind !== 'rerun' && baseFilters !== null && baseKey === key) {
      if (plan.kind === 'client') applyNarrowing(plan);
      else restoreBase(); // 'none': the added filters are gone — the base shows again
      return;
    }
    cancelActiveSearch();
    scheduler.schedule(currentInput());
    // Any change (query, scope, options) stops the previous request at once — both of
    // its branches, in Rust too — before the replacement is debounced.
    return () => scheduler.stop();
  });

  // ---- query search: debounce, minimum lengths, request sequence ----------
  // search-schedule.ts owns the timing; these hooks only touch Svelte state.
  const scheduler = new SearchScheduler({ start: startRequest, hold: holdRequest });

  /** What the user selected and typed right now (shared by the effect and Enter). */
  function currentInput(): SearchInput {
    // The options only shape the Rust call, not the schedule; reading them here makes
    // the effect re-run the query when one of them changes. `rulesRevision` does the
    // same after the ignore-rules editor saved.
    void [caseSensitive, wholeWord, useRegex, matchMode, effectiveFilters, rulesRevision, activeLimit];
    return { query: searchFolder ? query : '', text: modes.text, names: modes.file || modes.folder };
  }

  /** Enter in the Find input: the current non-empty query runs at once. */
  function runQueryNow(): void {
    scheduler.runNow(currentInput());
  }

  function clearResults(): void {
    nameEntries = [];
    textMatches = [];
    nameTruncated = false;
    textInfo = { truncated: false, skippedSize: 0, skippedBinary: 0 };
    kindFilter = null;
    widerFrom = null;
  }

  /** The preview pane follows the result list: whenever the list it was picked from is
   *  dropped (Refresh, a new search, Clear), the selection and the replace session go
   *  with it and the pane falls back to the "Select a file to preview" hint. */
  function clearPreview(): void {
    selectedPath = null;
    navIndex = -1;
    preview = { status: 'none', path: null, content: null, reveal: null };
    previewEditable = false;
    previewFullLoaded = false;
    replaceUndoable = false;
    originalContent = '';
    latestContent = '';
  }

  /** A selection and its preview only live as long as the result list. */
  $effect(() => {
    if (!hasResults && selectedPath !== null) clearPreview();
  });

  // ---- Refresh / Clear results (Find row buttons + Quick panel) --------
  /** Refresh Results: runs the current search again — query modes straight past the
   *  debounce, Quick mode via its effect (the tick bump). Also the way a restart-restore
   *  (path + Find text from prefs, results gone) runs its search on demand. */
  function refreshSearch(): void {
    if (modes.quick) quickRefreshTick++;
    else runQueryNow();
  }

  /** Clear search result: empties the list and the preview with it; the Find text, the
   *  modes and the filters stay untouched (clearing the Find text is the input's own ✕). */
  function clearAllResults(): void {
    cancelActiveSearch();
    scheduler.stop();
    clearResults();
    statEntries = [];
    status = { kind: 'idle' };
    clearPreview();
    replaceInput = '';
    hasSearched = false;
    clearBase();
  }

  /** Refresh is offered whenever a search could run again: a Find text or an earlier
   *  search in a folder, or an active quick row. */
  const canRefresh = $derived(
    !!searchFolder && (modes.quick ? quickRow !== null : query.trim().length > 0 || hasSearched)
  );
  /** Clear is offered while anything is on screen (or still scanning). */
  const canClearResults = $derived(
    hasResults || status.kind === 'searching'
  );

  /** Nothing runs for this input: no query (results cleared), or too short for every selected branch. */
  function holdRequest(hint: SearchHint | null): void {
    clearResults();
    status =
      hint === null
        ? { kind: 'idle' }
        : { kind: 'idle', message: { key: 'gs.status.tooShort', values: { min: hint.min } } };
  }

  function startRequest(seq: number, branches: SearchBranches, hint: SearchHint | null): (() => void)[] {
    // The filter selection + request identity at start: what this run searched with
    // becomes the smart base when it completes (mid-run changes cancel the run first).
    const keyAtStart = searchKey();
    const selAtStart = cloneSel(filterSel);
    const q = query.trim();
    const isCurrent = () => !scheduler.isStale(seq);
    let failed = false;
    const stops: (() => void)[] = [];
    const unbinds: (() => void)[] = [];
    const jobs: Promise<void>[] = [];
    /** A branch failed while still current: report it at once; the completion keeps it. */
    const fail = (e: unknown): void => {
      if (!isCurrent()) return;
      failed = true;
      status = errorStatus(e);
    };
    /** One Rust walk per branch, each unbound and stopped on its own. */
    const track = (call: SearchCall<unknown>): void => {
      const unbind = watchProgress(call, isCurrent);
      unbinds.push(unbind);
      stops.push(() => {
        unbind();
        call.cancel();
      });
    };

    status = { kind: 'searching', scanned: 0 };
    hasSearched = true;
    clearResults();
    clearPreview();
    skippedDenied = 0;
    // A path only enters the history when a search actually ran with it (query branch).
    if (searchFolder) recordSearchPath(searchFolder);

    if (branches.names) {
      const call = searchNames({
        root: searchFolder,
        pattern: q,
        matchKind,
        caseSensitive,
        filters: effectiveFilters,
        limit: nameLimit
      });
      track(call);
      jobs.push(
        call.promise
          .then((r) => {
            if (!isCurrent()) return;
            nameEntries = r.entries;
            nameTruncated = r.truncated;
          })
          .catch(fail)
      );
    }
    if (branches.text) {
      // Starts with / Ends with turn the literal term into a word-boundary regexp (CM
      // find widget parity): the ab / .* toggles only apply in Contains mode.
      const plain = matchMode === 'contains';
      const call = searchText({
        root: searchFolder,
        // Text keeps the raw query: leading/trailing spaces are part of the term
        // (" Preview " must not match "Preview"); only the Names branch trims.
        pattern: plain ? query : modePattern(query, matchMode),
        caseSensitive,
        wholeWord: plain && wholeWord,
        useRegex: !plain || useRegex,
        filters: effectiveFilters,
        limit: textLimit
      });
      track(call);
      jobs.push(
        call.promise
          .then((r) => {
            if (!isCurrent()) return;
            // Classified + kind-ranked (match-kind.ts): locale values first; the file
            // groups and the ↑↓ list inherit the order.
            textMatches = classifyAll(r.matches);
            textInfo = { truncated: r.truncated, skippedSize: r.filesSkippedSize, skippedBinary: r.filesSkippedBinary };
          })
          .catch(fail)
      );
    }

    void Promise.all(jobs).then(() => {
      if (!isCurrent()) return;
      for (const unbind of unbinds) unbind();
      scheduler.finish(seq);
      // A branch already reported the error or the cancel: "done" must not overwrite it.
      if (failed) return;
      const total = nameEntries.length + textMatches.length;
      status = {
        kind: 'done',
        truncated: nameTruncated || textInfo.truncated,
        skippedSize: textInfo.skippedSize,
        skippedBinary: textInfo.skippedBinary,
        skippedDenied,
        message: hint
          ? { key: 'gs.status.textNeedsMore', values: { min: hint.min } }
          : total === 0
            ? { key: 'gs.status.noResults' }
            : undefined
      };
      navIndex = -1;
      // This run becomes the smart base: its results stay in memory for filter-only
      // changes (smart-refresh.ts).
      captureBase({ text: branches.text, names: branches.names, quickRow: null }, selAtStart, keyAtStart, {
        nameEntries,
        textMatches
      });
      // ---- Wider search (0-result fallback, match-kind ranking makes it usable) ----
      // A text-only run found NOTHING in the searched folder: if the folder sits inside
      // a project (nearest .git ancestor), re-run the same query there once — texts that
      // live outside the scope (e.g. the i18n locale values under languages/) surface
      // anyway, and the kind chips + collapsed comment/test rows keep the noise navigable.
      // isCurrent() guards staleness (the scheduler's stops array is already detached
      // after finish(), so a replaced run lets this Rust walk finish on its own).
      if (branches.text && !branches.names && total === 0) {
        const origin = searchFolder;
        void findProjectRoot(origin).then((root) => {
          if (!isCurrent() || !root || root === origin) return;
          status = { kind: 'searching', scanned: 0, message: { key: 'gs.status.searchingWider' } };
          const plain = matchMode === 'contains';
          const call = searchText({
            root,
            // Same raw-query rule as the scoped run: leading/trailing spaces are part of
            // the term; Starts/Ends turn it into the word-boundary regexp.
            pattern: plain ? query : modePattern(query, matchMode),
            caseSensitive,
            wholeWord: plain && wholeWord,
            useRegex: !plain || useRegex,
            filters: effectiveFilters,
            limit: textLimit
          });
          track(call);
          void call.promise
            .then((r) => {
              if (!isCurrent()) return;
              widerFrom = origin;
              textMatches = classifyAll(r.matches);
              textInfo = { truncated: r.truncated, skippedSize: r.filesSkippedSize, skippedBinary: r.filesSkippedBinary };
              status = {
                kind: 'done',
                truncated: r.truncated,
                skippedSize: r.filesSkippedSize,
                skippedBinary: r.filesSkippedBinary,
                skippedDenied,
                message:
                  textMatches.length > 0
                    ? { key: 'gs.results.widerNote', values: { folder: origin } }
                    : { key: 'gs.status.noResults' }
              };
              navIndex = -1;
              captureBase({ text: true, names: false, quickRow: null }, selAtStart, keyAtStart, {
                nameEntries,
                textMatches
              });
            })
            .catch(() => {
              // Stays on the narrower "No results" state from the scoped run above.
            });
        });
      }
    });
    return stops;
  }

  function handleQuickError(seq: number, e: unknown): void {
    if (isStale(seq)) return;
    status = errorStatus(e);
  }

  // ---- quick mode (fix #5: folder-scanned "what changed" + size top-N) -
  $effect(() => {
    const folder = searchFolder;
    const isQuick = modes.quick;
    const row = quickRow;
    const sizeMb = quickSizeMb;
    // Read here only so a filter change re-runs the quick search too — and so a save in
    // the ignore-rules editor does, while ignore rules are on.
    const filters = effectiveFilters;
    void rulesRevision;
    // The Find row's Refresh bumps this so the active row's scan runs again.
    void quickRefreshTick;
    // A restored quick session waits the same way the query search does.
    if (suppressSearch.on) return;
    if (!isQuick || !folder) {
      if (isQuick && !folder) status = { kind: 'idle', message: { key: 'gs.status.pickFolder' } };
      return;
    }
    if (row === 'opened') return; // history comes from the recent-history store (QuickPanel)

    // Smart filter refresh: a pure filter change narrows the kept quick scan instead of
    // re-walking — the quick key covers every non-filter input of the scan (row, size
    // bound, rules revision, Refresh tick).
    const quickKey = quickKeyOf(row, sizeMb);
    const plan = planFilterRefresh(baseFilters, filterSel, { text: false, names: false, quickRow: row });
    if (plan.kind !== 'rerun' && baseFilters !== null && baseKey === quickKey) {
      // The kept scan shows again — narrowed by the added filters ('client') or as-is
      // once they are removed ('none'). No disk walk.
      cancelActiveSearch();
      statEntries =
        plan.kind === 'client'
          ? narrowResults({ nameEntries: [], textMatches: [], statEntries: baseStatEntries }, folder, plan).statEntries
          : baseStatEntries;
      status = {
        kind: 'done',
        truncated: baseStatTruncated,
        skippedDenied,
        message: statEntries.length === 0 ? { key: 'gs.status.noResults' } : undefined
      };
      hasSearched = true;
      return;
    }

    const seq = ++searchSeq;
    const timer = setTimeout(() => {
      if (isStale(seq)) return;
      activeSearch?.cancel();
      status = { kind: 'searching', scanned: 0 };
      hasSearched = true;
      statEntries = [];
      clearPreview();
      // Quick rows search the path too: it enters the history at the same moment.
      recordSearchPath(folder);
      const call =
        row === 'largest'
          ? searchLargest({ root: folder, filters, minBytes: Math.max(0, Math.round(sizeMb * 1024 * 1024)), topN: 50 })
          : row === 'recent'
            ? searchRecent({ root: folder, filters, topN: 50 })
            : null;
      if (!call) return;
      activeSearch = call as SearchCall<unknown>;
      progressUnsub?.();
      progressUnsub = watchProgress(call, () => !isStale(seq));
      void call.promise
        .then((r) => {
          if (isStale(seq)) return;
          statEntries = r.entries;
          status = {
            kind: 'done',
            truncated: r.truncated,
            skippedDenied,
            message: r.entries.length === 0 ? { key: 'gs.status.noResults' } : undefined
          };
          // The completed scan becomes the smart base for filter-only changes.
          captureBase({ text: false, names: false, quickRow: row }, filterSel, quickKey, {
            statEntries: r.entries,
            statTruncated: r.truncated
          });
        })
        .catch((e) => handleQuickError(seq, e));
    }, QUICK_DEBOUNCE_MS);
    return () => clearTimeout(timer);
  });

  function handleQuickRow(row: 'recent' | 'largest' | 'opened' | 'duplicates' | 'git'): void {
    if (row === 'duplicates' || row === 'git') {
      // Deferred to v2 (plan): rows stay disabled with a status message.
      status = { kind: 'idle', message: { key: 'gs.quick.deferred' } };
      return;
    }
    quickRow = row === 'opened' ? null : row;
    if (row === 'opened') {
      statEntries = [];
      status = { kind: 'idle' };
    }
  }

  // ---- Subfolders toggle (last checkbox of the header row) ----------------
  // `hasSubfolders` is the search root's own fact: Rust stops at the FIRST subfolder, so
  // the check stays cheap for a root with thousands of files, and the toggle shows only
  // while the root has one. Every new root starts checked again ("search as is"): an
  // unchecked box left over from the folder before must not silently shrink this search.
  let hasSubfolders = $state(false);
  let subfoldersSeq = 0;

  // `probe` is the same kind of root fact: which Select-exclusions presets have a
  // target here. null until the answer lands — the dropdown shows every preset, then
  // hides the ones the folder cannot use (a bounded Rust walk with early exit).
  let probe = $state<ExclusionProbeView | null>(null);

  $effect(() => {
    // Re-checked on every open, also for the folder that was open before.
    if (!open) return;
    const folder = searchFolder;
    const subfolders = filterSel.subfolders;
    hasSubfolders = false;
    probe = null;
    // A restored session keeps its own facts (hidden folders seen, denied count) and
    // its Subfolders choice — a restore is the same root, not a new one.
    if (!suppressSearch.on) {
      // A new root starts with a clean slate: the hidden-folder fact of the previous
      // walk says nothing about this one (it lights up again as soon as the walk meets one).
      sawHiddenFolder = false;
      skippedDenied = 0;
      filterSel.subfolders = true;
    }
    if (!folder) return;
    const seq = ++subfoldersSeq;
    const timer = setTimeout(() => {
      rootHasSubfolders(folder)
        .then((found) => {
          if (seq === subfoldersSeq) hasSubfolders = found;
        })
        .catch(() => {});
      // The exclusion probe re-runs whenever the Subfolders toggle changes (the effect
      // reads it): with the subfolders off only the root's own entries count.
      probeExclusions(folder, subfolders)
        .then((answer) => {
          if (seq === subfoldersSeq) probe = answer;
        })
        .catch(() => {});
    }, SUBFOLDERS_CHECK_DEBOUNCE_MS);
    return () => clearTimeout(timer);
  });

  // ---- selection + preview (latest-request guard, fix #8) -------------
  let previewSeq = 0;

  function selectPath(path: string, reveal: PreviewReveal | null = null): void {
    // Fix #4 clarity: leaving a file with unsaved replacements names it in the status bar.
    if (selectedPath && selectedPath !== path && dirtyFiles.isDirty(selectedPath, $dirtyFiles)) {
      status = { kind: 'idle', message: { key: 'gs.replace.dirtyLeft', values: { name: basenameOf(selectedPath) } } };
    }
    selectedPath = path;
    void loadPreview(path, reveal);
  }

  function onSelectName(entry: NameEntry): void {
    selectPath(entry.path);
  }

  function onSelectMatch(match: TextMatchView): void {
    selectPath(match.path, { line: match.line, col: match.col, length: match.length });
  }

  function onSelectStat(entry: StatEntry): void {
    selectPath(entry.path);
  }

  // ---- Result context menu (right-click on a results row) ----------------
  let ctxOpen = $state(false);
  let ctxPoint = $state<{ x: number; y: number } | null>(null);
  let ctxPath = $state<string | null>(null);
  let ctxIsFolder = $state(false);

  function openResultContext(ctx: {
    path: string;
    isFolder: boolean;
    match: PreviewReveal | null;
    x: number;
    y: number;
  }): void {
    ctxPath = ctx.path;
    ctxIsFolder = ctx.isFolder;
    ctxPoint = { x: ctx.x, y: ctx.y };
    // Windows-style: right-click selects the row first — a match jumps to its line,
    // an already-previewed file stays where it is (no reload flash).
    if (ctx.match) selectPath(ctx.path, ctx.match);
    else if (ctx.path !== selectedPath) selectPath(ctx.path);
    ctxOpen = true;
  }

  /** Menu rows for the right-clicked result: Open in Editor is a file action; Collapse
   *  All / Expand All only make sense while Text results are grouped per file. */
  const ctxItems = $derived.by<ContextMenuItem[]>(() => {
    if (!ctxOpen || !ctxPath) return [];
    const items: ContextMenuItem[] = [];
    if (!ctxIsFolder) items.push({ id: 'open-in-editor', label: $_('gs.ctx.openInEditor') });
    items.push({ id: 'reveal-in-explorer', label: $_('gs.ctx.revealInExplorer') });
    items.push({ id: 'copy-as-path', label: $_('gs.ctx.copyAsPath') });
    items.push({ id: 'properties', label: $_('gs.ctx.properties') });
    const grouped = groupedText.length > 0;
    if (grouped) {
      items.push({ id: 'collapse-all', label: $_('gs.ctx.collapseAll'), separatorBefore: true });
      items.push({ id: 'expand-all', label: $_('gs.ctx.expandAll') });
    }
    items.push({ id: 'clear-result', label: $_('gs.ctx.clearResult'), separatorBefore: !grouped });
    return items;
  });

  function onResultMenuAction(id: string): void {
    const path = ctxPath;
    if (!path) return;
    switch (id) {
      case 'open-in-editor':
        p3Actions.openPreview(path);
        break;
      case 'reveal-in-explorer':
        void fileOps.revealInOS(path);
        break;
      case 'copy-as-path':
        navigator.clipboard
          .writeText(path)
          .then(() => (status = { kind: 'idle', message: { key: 'gs.ctx.pathCopied' } }))
          .catch(() => {});
        break;
      case 'properties':
        showPropertiesDialog(path);
        break;
      case 'collapse-all':
      case 'expand-all':
        setAllExpanded(id === 'expand-all');
        break;
      case 'clear-result':
        clearAllResults();
        break;
    }
  }

  /** Expand / collapse every grouped Text result (the per-file expand state is bound
   *  into SearchResults, so writing it here re-renders the list). */
  function setAllExpanded(open: boolean): void {
    const next: Record<string, boolean> = {};
    for (const group of groupedText) next[group.path] = open;
    expandedFiles = next;
  }

  async function loadPreview(path: string, reveal: PreviewReveal | null): Promise<void> {
    const seq = ++previewSeq;
    // Replace (v2) state resets on every (re)load.
    previewEditable = false;
    previewFullLoaded = false;
    replaceUndoable = false;
    originalContent = '';
    latestContent = '';
    preview = { status: 'loading', path, content: null, reveal };
    // Word/LibreOffice documents render through the office-v1-2 surface (same as P3) —
    // no text read, no replace; the components self-load from `path`.
    const kind = kindOf(path);
    if (kind === 'docx' || kind === 'officeDoc') {
      if (seq !== previewSeq) return;
      preview = { status: 'office', path, content: null, reveal: null };
      return;
    }
    if (kind !== 'text') {
      if (seq !== previewSeq) return;
      preview = { status: 'unsupported', path, content: null, reveal: null, message: $_('gs.preview.unsupported' /* Only text and code files can be previewed here. */) };
      return;
    }
    try {
      const info = await invoke<{ size: number }>('get_file_info', { path }).catch(() => ({ size: Number.POSITIVE_INFINITY }));
      if (seq !== previewSeq) return; // a newer selection won (fix #8)
      // Advice #1: the full-load boundary is in bytes. Files within the cap are read
      // with the UNCAPPED reader so the loaded content is the whole file by
      // construction (no read_text_slice truncation risk); bigger files preview
      // sliced and stay read-only.
      previewFullLoaded = isFullLoad(info.size, PREVIEW_MAX_BYTES);
      const draft = dirtyFiles.peek(path);
      let content: string;
      if (draft) {
        // Advice #3: an existing draft (e.g. typed in P3) IS the current state —
        // serve it and keep its disk baseline so this pane can never erase it.
        content = draft.content;
        originalContent = draft.original;
      } else if (previewFullLoaded) {
        content = await invoke<string>('read_text_file', { path });
        originalContent = content;
      } else {
        content = await invoke<string>('read_text_slice', { path, maxBytes: PREVIEW_MAX_BYTES });
        originalContent = content;
      }
      if (seq !== previewSeq) return; // a newer selection won (fix #8)
      latestContent = content;
      preview = { status: 'ready', path, content, reveal };
    } catch (e) {
      if (seq !== previewSeq) return;
      preview = { status: 'error', path, content: null, reveal: null, message: e instanceof Error ? e.message : String(e) };
    }
  }

  // ---- Replace (v2): per-file replace through the widget session --------

  function onPreviewChange(value: string): void {
    latestContent = value;
    if (!preview.path) return;
    if (shouldMarkDirty(value, originalContent)) {
      dirtyFiles.markDirty(preview.path, value, originalContent);
    } else if (shouldClearDirty(value, originalContent)) {
      dirtyFiles.clear(preview.path);
    }
  }

  async function onPreviewSave(): Promise<void> {
    if (!preview.path) return;
    const ok = await dirtyFiles.save(preview.path);
    if (ok) {
      // Advice #5 (undo lifetime): a saved batch is final — no Undo Replace after save.
      replaceUndoable = false;
      // Advice #4: advance the baseline ONLY when the store is clean. If newer edits
      // arrived during the write, dirtyFiles.save kept them (rebased on the written
      // content) — the persisted baseline stays the store's `original`, not latestContent.
      if (!dirtyFiles.peek(preview.path)) {
        originalContent = latestContent;
      }
      status = { kind: 'idle', message: { key: 'gs.replace.saved', values: { name: basenameOf(preview.path) } } };
    }
  }

  async function handleReplaceAll(): Promise<void> {
    if (!selectedPath || preview.status !== 'ready') {
      status = { kind: 'idle', message: { key: 'gs.replace.noSelection' } };
      return;
    }
    if (!previewFullLoaded) {
      status = { kind: 'idle', message: { key: 'gs.replace.tooLarge', values: { name: basenameOf(selectedPath) } } };
      return;
    }
    // Unlock first; the editable compartment + widget replace row need a flushed
    // Svelte effect pass before the replace dispatch can run.
    previewEditable = true;
    await tick();
    // Advice #2: verify the mounted editor still owns the selected path — a newer
    // selection may have started loading during the tick.
    if (preview.status !== 'ready' || preview.path !== selectedPath) return;
    // Starts with / Ends with are built from the trimmed term, same as the global search.
    previewRef?.seedReplace({
      search: matchMode === 'contains' ? query : query.trim(),
      replace: replaceInput,
      caseSensitive,
      wholeWord,
      regexp: useRegex,
      matchMode
    });
    const n = previewRef?.runReplaceAllNow() ?? 0;
    if (n > 0) {
      replaceUndoable = true;
      // Fix #4: the affected file is always named.
      status = { kind: 'idle', message: { key: 'gs.replace.done', values: { n, name: basenameOf(selectedPath) } } };
    } else {
      status = { kind: 'idle', message: { key: 'gs.replace.none', values: { name: basenameOf(selectedPath) } } };
    }
  }

  function handleUndoReplace(): void {
    if (!selectedPath) return;
    previewRef?.undoReplaceAllNow();
    replaceUndoable = false;
    // The revert dispatch fires onChange → dirty auto-clears back to the original.
    status = { kind: 'idle', message: { key: 'gs.replace.undone', values: { name: basenameOf(selectedPath) } } };
  }

  // ---- Find-bar ↑↓ navigation across GLOBAL results -------------------
  function navStep(dir: 1 | -1): void {
    if (navList.length === 0) return;
    navIndex = navIndex < 0 ? (dir === 1 ? 0 : navList.length - 1) : (navIndex + dir + navList.length) % navList.length;
    const item = navList[navIndex];
    if (item.match) onSelectMatch(item.match);
    else if (item.entry) onSelectName(item.entry as NameEntry);
    else selectPath(item.path);
  }

  // ---- folder picker (reuse rfd-based Rust command) --------------------
  let picking = $state(false);
  async function chooseFolder(): Promise<void> {
    if (picking) return;
    picking = true;
    try {
      const raw = searchFolder.trim();
      const suggestedPath = raw
        ? (/^[a-zA-Z]:/.test(raw) || raw.startsWith('\\\\') ? raw.replace(/\//g, '\\').replace(/^([a-zA-Z]:)$/, '$1\\') : raw)
        : null;
      // Tauri 2 maps Rust `suggested_path` to camelCase `suggestedPath`.
      const selected = await invoke<string | null>('pick_folder_dialog', { suggestedPath });
      if (selected) searchFolder = selected;
    } catch {
      status = { kind: 'error', message: { key: 'gs.status.pickFailed' } };
    } finally {
      picking = false;
    }
  }

  function setMode(mode: SearchMode, checked: boolean): void {
    if (mode === 'quick') {
      // Quick is exclusive: selecting it clears the others; leaving restores Text (fix #2).
      if (checked) {
        modes = { text: false, file: false, folder: false, quick: true };
        quickRow = 'recent';
        cancelActiveSearch();
        nameEntries = [];
        textMatches = [];
        status = { kind: 'idle' };
      } else {
        modes = { text: true, file: false, folder: false, quick: false };
        quickRow = null;
        statEntries = [];
      }
      return;
    }
    const next = { ...modes, [mode]: checked, quick: false };
    // Quick was exclusive and got unchecked implicitly — restore the Text default.
    if (modes.quick && checked) next.text = mode === 'text';
    if (!next.text && !next.file && !next.folder) next.text = true;
    modes = next;
    statEntries = [];
  }

  /** The query looks like a file-name glob: switch the scope to File so the search
   *  matches what the user is clearly asking for. Fires once per meaningful pattern
   *  (the signature), so literal edits ("*.ico" → "*.docx") never flip the user's
   *  own checkbox choice back. Regex mode is an explicit Text intent and never
   *  switches; an already File-only scope has nothing to do (and shows no hint).
   *  Mode changes re-run the search through the scheduling effect above. */
  $effect(() => {
    if (!open || quickMode || useRegex) return;
    const sig = filePatternSignature(query);
    if (!sig || sig === autoSwitchSig) return;
    autoSwitchSig = sig;
    autoSwitchHint = false;
    if (!modes.text && !modes.folder && modes.file) return;
    autoSwitchPrevModes = { ...modes };
    modes = { text: false, file: true, folder: false, quick: false };
    if (!autoSwitchHintSeen) {
      autoSwitchHintSeen = true;
      autoSwitchHint = true;
    }
  });

  /** The hint's Undo: the pre-switch modes come back and stand for this pattern
   *  (its signature stays armed — no auto-switch again). */
  function undoAutoSwitch(): void {
    autoSwitchHint = false;
    if (autoSwitchPrevModes) modes = autoSwitchPrevModes;
    autoSwitchPrevModes = null;
  }

  /** The hint's ✕: nothing else changes. */
  function dismissAutoSwitchHint(): void {
    autoSwitchHint = false;
    autoSwitchPrevModes = null;
  }

  // ---- Search details block (kebab icon / Ctrl+Shift+J) ------------------------
  /** Shows / hides the search details block (Include / Exclude). */
  function toggleDetails(): void {
    detailsOpen = !detailsOpen;
  }

  // Ctrl+Shift+J while the popup is open does the same as the kebab icon.
  $effect(() => {
    if (!open) return;
    const onKey = (e: KeyboardEvent): void => {
      if (!e.ctrlKey || e.metaKey || e.altKey || !e.shiftKey) return;
      if (e.key !== 'j' && e.key !== 'J' && e.code !== 'KeyJ') return;
      e.preventDefault();
      e.stopPropagation();
      toggleDetails();
    };
    window.addEventListener('keydown', onKey, true);
    return () => window.removeEventListener('keydown', onKey, true);
  });

  // ---- Search ignore rules editor (chevron of the Exclude row) ----------------
  /** Opens the editor for the folder selected right now: its tree and its draft start at
   *  the search path. While it is open the popup opens down (`IGNORE_EDITOR_POPUP_HEIGHT`)
   *  and closes back to its own size. */
  function toggleIgnoreRules(): void {
    // Unsaved rules are never dropped from the chevron: they keep the editor open.
    if (ignoreRulesOpen) {
      if (!ignoreDraftDirty) ignoreRulesOpen = false;
      return;
    }
    // The draft belongs to the folder selected right now, and only to it.
    if (!searchFolder) return;
    ignoreDraftRoot = searchFolder;
    ignoreRulesOpen = true;
  }

  /** The editor saved: the current search runs again and picks the new rules up — only
   *  while ignore rules are on. Closing on Save without changes runs nothing. */
  function handleIgnoreRulesSaved(changed: boolean): void {
    ignoreRulesOpen = false;
    if (changed && filterSel.useIgnoreFiles) rulesRevision++;
  }
</script>

<!-- Live viewport size for the results height cap (tracks window resizes). -->
<svelte:window bind:innerHeight={viewportHeight} bind:innerWidth={viewportWidth} />

<Popup
  bind:this={popupRef}
  id="global-search"
  bind:open
  bind:fullscreen
  fullscreenable
  resizable
  trapFocus={false}
  hideHeader
  closeOnInsideContextMenu={false}
  onContextMenu={(event) => {
    contextMenus?.handleContextMenu(event);
    if (event.defaultPrevented) ctxOpen = false;
  }}
  title={$_('gs.title' /* Search */)}
  anchorEl={popupAnchor}
  placement="left"
  point={popupPoint}
  width="min(1000px, calc(100vw - 4rem))"
  maxHeight={popupExpandedHeight}
  bodyScrollY={false}
  bodyClass="!p-0 overflow-y-hidden"
  onClose={handleClose}
>
  <!-- CRITICAL: exactly four direct layout REGIONS (fix #7). Ftop spans both columns,
       Fleft | Fright are independently scrollable, FstatusBar spans both. The ignore
       rules editor is none of them: it only lies over row 2 (absolute, its own grid area).
       In Auto, row 2 collapses when the result list is empty. -->
  <!-- text-sm is the popup's ONE text size: labels and text inherit it (14px); only glyphs,
       the status bar, grey hint lines and the header's mode checkboxes (user request: 12px
       labels + 16px boxes) carry their own. DaisyUI's btn-xs would be 12px, so
       every .btn inherits too (same [font-size:inherit] as tpl/icon-btn). -->
  <div class="relative grid h-full min-h-0 flex-auto grid-cols-2 grid-rows-[auto_minmax(0,1fr)_auto] text-sm [&_.btn]:[font-size:inherit]" style:min-height={fullscreen ? undefined : (ignoreRulesOpen || resultsExpanded) ? Math.max(180, popupExpandedHeight) + "px" : undefined} style="grid-template-areas: 'top top' 'left right' 'status status';">
    <div id="Ftop" data-region="Ftop" class="flex flex-col gap-2 border-b border-base-300 px-3 pb-2 pt-2" style="grid-area: top;">
      <!-- Shared Refresh / Clear result buttons: rendered after the Find input (and above
           the Quick rows — Quick has no Find input). One snippet, one set of tooltips. -->
      {#snippet resultActions()}
        <!-- Search label: Refresh (run search again) (tooltip + aria-label) -->
        <button
          type="button"
          class="btn btn-ghost btn-xs h-6 min-h-6 px-1 shadow-none text-base-content/70"
          aria-label={$_('gs.find.refresh')}
          title={$_('gs.find.refresh')}
          disabled={!canRefresh}
          onclick={refreshSearch}
        >
          <RefreshIcon size={14} title="" />
        </button>
        <!-- Search label: Clear search results (tooltip + aria-label). Only after results
             exist — a fresh popup shows no dead clear icon. -->
        {#if hasResults}
          <button
            type="button"
            class="btn btn-ghost btn-xs h-6 min-h-6 px-1 shadow-none text-base-content/70"
            aria-label={$_('gs.results.clearResults' /* Clear the search result */)}
            title={$_('gs.results.clearResults' /* Clear the search result */)}
            disabled={!canClearResults}
            onclick={clearAllResults}
          >
            <BroomIcon size={14} title="" />
          </button>
        {/if}
      {/snippet}
      <!-- Block 1: the Search row (header) and the Find / Replace row. No frame on purpose:
           each input carries its own border and focus accent — the block's border read as a
           second border around the row. -->
      <section class="flex flex-col gap-2 p-2">
        <SearchHeader
          {fullscreen}
          bind:folder={searchFolder}
          {modes}
          onChooseFolder={chooseFolder}
          onToggleFullscreen={() => popupRef?.toggleFullscreen()}
          onClose={() => popupRef?.requestClose('close-button')}
          onSetMode={setMode}
          hasSubfolders={hasSubfolders}
          subfolders={filterSel.subfolders}
          onSetSubfolders={(checked) => (filterSel.subfolders = checked)}
          {detailsOpen}
          onToggleDetails={toggleDetails}
        />
        {#if quickMode}
          <!-- Quick mode has no Find input: the same Refresh / Clear sit above the rows. -->
          <div class="flex items-center justify-end gap-0.5 pr-1">
            {@render resultActions()}
          </div>
          <QuickPanel bind:sizeMb={quickSizeMb} active={quickRow} onRow={handleQuickRow} />
        {:else}
          <FindBar
            bind:this={findBarRef}
            bind:query
            bind:caseSensitive
            bind:wholeWord
            bind:useRegex
            bind:matchMode
            disabled={!searchFolder}
            {resultActions}
            canNav={navList.length > 0}
            onNav={navStep}
            onRunNow={runQueryNow}
            bind:replaceText={replaceInput}
            showReplace={replaceVisible}
            canMatchMode={modes.text}
            onToggleReplace={toggleGlobalSearchReplace}
            canReplace={replaceAllowed}
            replaceTarget={selectedPath ? basenameOf(selectedPath) : ''}
            canUndo={replaceUndoable}
            onReplaceAll={handleReplaceAll}
            onUndoReplace={handleUndoReplace}
          />
        {/if}
        {#if autoSwitchHint}
          <!-- Search label (inline hint, first time only): Looks like you're searching for a file. Switched to Files | Undo | Dismiss (grey hint under the Find input; Undo restores the modes the auto-switch replaced) -->
          <p class="flex items-center gap-2 text-xs text-base-content/60" role="status">
            <span>{$_('gs.autoSwitch.hint' /* Looks like you're searching for a file. Switched to Files */)}</span>
            <button type="button" class="link link-primary px-0.5" onclick={undoAutoSwitch}>{$_('gs.autoSwitch.undo' /* Undo */)}</button>
            <button
              type="button"
              class="btn btn-ghost btn-square ml-auto h-5 min-h-5 w-5 border-0 shadow-none"
              aria-label={$_('gs.autoSwitch.dismiss' /* Dismiss */)}
              title={$_('gs.autoSwitch.dismiss' /* Dismiss */)}
              onclick={dismissAutoSwitchHint}
            >
              <XIcon class="h-3 w-3" title={$_('gs.autoSwitch.dismiss' /* Dismiss */)} />
            </button>
          </p>
        {/if}
        {#if status.accessDenied}
          <!-- Search label: Access denied | Can't search this folder. Access denied. (under the Search row, DaisyUI error color) -->
          <p class="text-xs text-error">{$_('gs.status.accessDenied')}</p>
        {/if}
      </section>
      {#if detailsOpen}
        <!-- Block 2 (search details): the Include / Exclude rows, shown and hidden by the
             header's kebab icon / Ctrl+Shift+J. -->
        <section class="flex flex-col gap-2 rounded-lg border border-base-300 p-2">
          <!-- Include / Exclude rows: shown in every mode, applied to every search. -->
          <FilterRows bind:sel={filterSel} limit={activeLimit} onSetLimit={setSearchLimit} {ignoreRulesOpen} onToggleIgnoreRules={toggleIgnoreRules} {searchFolder} {sawHiddenFolder} {probe} />
        </section>
      {/if}
    </div>

    {#if resultsExpanded}
      <div id="Fleft" data-region="Fleft" onscroll={(e) => (fleftScroll = e.currentTarget.scrollTop)} class="min-h-0 min-w-0 overflow-y-auto border-r border-base-300" style="grid-area: left;">
        <SearchResults
          {quickMode}
          {nameEntries}
          {groupedText}
          {statEntries}
          {textCapped}
          {nameCapped}
          {selectedPath}
          {navList}
          {navIndex}
          bind:expandedFiles={expandedFiles}
          bind:kindFilter={kindFilter}
          {widerFrom}
          {searchFolder}
          ignoreOn={filterSel.useIgnoreFiles}
          onToggleIgnore={() => (filterSel.useIgnoreFiles = !filterSel.useIgnoreFiles)}
          onSelectName={onSelectName}
          onSelectMatch={onSelectMatch}
          onSelectStat={onSelectStat}
          onResultContext={openResultContext}
        />
      </div>

      <div id="Fright" data-region="Fright" class="min-h-0 min-w-0 overflow-hidden" style="grid-area: right;">
        <SearchPreview
          bind:this={previewRef}
          {preview}
          {showEmptyHint}
          readOnly={!previewEditable}
          dirty={previewDirty}
          onSave={onPreviewSave}
          onChange={onPreviewChange}
        />
      </div>
    {/if}

    {#if ignoreRulesOpen}
      <!-- Lies over the results area. The draft is bound to `ignoreDraftRoot`: if the
           search folder changes during an edit, it is prompted about and never saved
           into the new folder. -->
      <IgnoreRulesPanel
        draftRoot={ignoreDraftRoot}
        {searchFolder}
        bind:dirty={ignoreDraftDirty}
        onClose={() => (ignoreRulesOpen = false)}
        onSaved={handleIgnoreRulesSaved}
      />
    {/if}

    <!-- Right-click on a results row: the tpl context menu portals over the search
         popup and opens at the pointer (point wins over the absent anchorEl). -->
    <ContextMenu
      id="gs-result-context-menu"
      bind:open={ctxOpen}
      point={ctxPoint}
      items={ctxItems}
      title={$_('gs.ctx.menu')}
      closeLabel={$_('gs.ctx.close')}
      quickLabel={$_('gs.ctx.quick')}
      onAction={onResultMenuAction}
    />

    <SearchContextMenus bind:this={contextMenus} position={popupPosition} {resultPanelMode} {canRefresh}
      onPosition={(position) => { popupPosition = position; fullscreen = false; }}
      onResultPanelMode={(mode) => (resultPanelMode = mode)}
      onRefresh={refreshSearch} onClose={() => popupRef?.requestClose('close-button')} />

    <!-- pr-7 keeps status text clear of the popup's corner resize handle. -->
    <div id="FstatusBar" data-region="FstatusBar" class="border-t border-base-300 py-1 pr-7 pl-3 text-xs" style="grid-area: status;">
      <SearchStatusBar {status} nameCount={nameEntries.length} matchCount={textMatches.length} statCount={statEntries.length} {quickMode} {cappedText} />
    </div>
  </div>
</Popup>

<style>
  /* Open + expand animation (Bits UI remounts the content on every open, so the keyframes
     replay each time). The `scale` property composes with the centered -translate-x-1/2
     transform instead of overriding it, and the animated min-height grows the popup to
     its results and shrinks it back (Popup renders minHeight inline). */
  :global(#global-search) {
    animation: gs-pop-in 0.18s ease-out;
    transition: min-height 0.25s ease;
    transform-origin: top center;
  }
  @keyframes gs-pop-in {
    from {
      opacity: 0;
      scale: 0.97;
    }
    to {
      opacity: 1;
      scale: 1;
    }
  }
</style>
