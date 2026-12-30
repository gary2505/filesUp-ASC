// src/lib/global-search-v1/search-prefs.ts
// Last user search preferences for the Global Search popup, persisted in localStorage
// (same pattern as the find history: cm-find-history.ts). Restored on every fresh open
// so a restart keeps the way the user last searched. Pure helpers: no component state.
//
// The Subfolders toggle is NOT persisted: every new root starts checked again
// ("search as is", global-search.svelte), and the Replace row stays owned by the
// opener (Ctrl+F hides it / Ctrl+H shows it, search-popup.store.ts).

import { defaultFilterSelection, type FilterSelection } from './search-filters';
import { NAMES_LIMIT, TEXT_LIMIT } from './services/search.service';
import type { MatchMode } from '$lib/P3/Preview/codemirror/cm-match-mode';
import type { SearchMode } from './types';

const STORAGE_KEY = 'filesup.globalSearch.prefs';

export type SearchPosition = 'default' | 'left' | 'center' | 'right';
export type ResultPanelMode = 'auto' | 'always';

export interface SearchPrefs {
  modes: Record<SearchMode, boolean>;
  caseSensitive: boolean;
  wholeWord: boolean;
  useRegex: boolean;
  matchMode: MatchMode;
  popupPosition: SearchPosition;
  resultPanelMode: ResultPanelMode;
  /** The search details block (Include / Exclude) is shown. */
  detailsOpen: boolean;
  filterSel: FilterSelection;
  nameLimit: number;
  textLimit: number;
  quickSizeMb: number;
  /** The first-time "switched to Files" hint has been shown (never again after it). */
  autoSwitchHintSeen: boolean;
  /** The last search's root folder: every new search (and an app restart) keeps it. */
  lastPath: string;
  /** The last Find text: restored by "Open last search" after a restart (results are
   *  memory-only and never persisted). */
  lastQuery: string;
}

function bool(v: unknown, fallback: boolean): boolean {
  return typeof v === 'boolean' ? v : fallback;
}

function num(v: unknown, fallback: number): number {
  return typeof v === 'number' && Number.isFinite(v) && v > 0 ? v : fallback;
}

function strArr(v: unknown): string[] {
  return Array.isArray(v) ? v.filter((x): x is string => typeof x === 'string') : [];
}

/** Saved preferences merged over the defaults; every unknown or invalid value falls
 *  back so a corrupted or older JSON can never break the popup. */
export function loadSearchPrefs(): SearchPrefs {
  const defaults: SearchPrefs = {
    modes: { text: true, file: false, folder: false, quick: false },
    caseSensitive: false,
    wholeWord: false,
    useRegex: false,
    matchMode: 'contains',
    popupPosition: 'default',
    resultPanelMode: 'auto',
    detailsOpen: true,
    filterSel: defaultFilterSelection(),
    nameLimit: NAMES_LIMIT,
    textLimit: TEXT_LIMIT,
    quickSizeMb: 100,
    autoSwitchHintSeen: false,
    lastPath: '',
    lastQuery: ''
  };
  try {
    if (typeof localStorage === 'undefined') return defaults;
    const raw = localStorage.getItem(STORAGE_KEY);
    if (!raw) return defaults;
    const s = JSON.parse(raw) as Partial<SearchPrefs> | null;
    if (!s || typeof s !== 'object') return defaults;
    const modes = { ...defaults.modes };
    if (s.modes && typeof s.modes === 'object') {
      for (const m of Object.keys(modes) as SearchMode[]) modes[m] = bool(s.modes[m], modes[m]);
    }
    // At least one mode must stay on (same invariant as setMode).
    if (!modes.text && !modes.file && !modes.folder && !modes.quick) modes.text = true;
    // Untyped view of the stored selection: old saves carry keys the current
    // FilterSelection no longer has (the deleted Advanced categories).
    const storedSel = (s.filterSel && typeof s.filterSel === 'object' ? s.filterSel : {}) as Record<string, unknown>;
    const filterSel: FilterSelection = {
      ...defaults.filterSel,
      ...(storedSel as Partial<FilterSelection>),
      manualInclude: strArr(storedSel.manualInclude),
      manualExclude: strArr(storedSel.manualExclude),
      subfolders: true
    };
    // Old-schema migration: the deleted "Dot folders" category hid dot-named entries
    // behind the includeDotFolders wire flag, which is now permissive — carry that
    // exclusion over as the seeded dot globs in front of the user's own patterns.
    // New-schema saves are taken verbatim (an empty Exclude input means the user
    // cleared it to search dot entries).
    delete (filterSel as unknown as Record<string, unknown>).includeCats;
    delete (filterSel as unknown as Record<string, unknown>).excludeCats;
    if (Array.isArray(storedSel.excludeCats) && storedSel.excludeCats.includes('dot-folders')) {
      filterSel.manualExclude = [...defaults.filterSel.manualExclude, ...filterSel.manualExclude];
    }
    return {
      modes,
      caseSensitive: bool(s.caseSensitive, defaults.caseSensitive),
      wholeWord: bool(s.wholeWord, defaults.wholeWord),
      useRegex: bool(s.useRegex, defaults.useRegex),
      matchMode: s.matchMode === 'starts' || s.matchMode === 'ends' ? s.matchMode : 'contains',
      popupPosition: s.popupPosition === 'left' || s.popupPosition === 'center' || s.popupPosition === 'right'
        ? s.popupPosition : defaults.popupPosition,
      resultPanelMode: s.resultPanelMode === 'always' ? 'always' : defaults.resultPanelMode,
      detailsOpen: bool(s.detailsOpen, defaults.detailsOpen),
      filterSel,
      nameLimit: num(s.nameLimit, defaults.nameLimit),
      textLimit: num(s.textLimit, defaults.textLimit),
      quickSizeMb: num(s.quickSizeMb, defaults.quickSizeMb),
      autoSwitchHintSeen: bool(s.autoSwitchHintSeen, defaults.autoSwitchHintSeen),
      lastPath: typeof s.lastPath === 'string' ? s.lastPath : defaults.lastPath,
      lastQuery: typeof s.lastQuery === 'string' ? s.lastQuery : defaults.lastQuery
    };
  } catch {
    return defaults;
  }
}

export function saveSearchPrefs(prefs: SearchPrefs): void {
  try {
    if (typeof localStorage === 'undefined') return;
    localStorage.setItem(STORAGE_KEY, JSON.stringify(prefs));
  } catch {
    // Ignore storage quota / private mode errors.
  }
}
