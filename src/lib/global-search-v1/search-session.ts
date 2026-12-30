// src/lib/global-search-v1/search-session.ts
// Last-search session (in memory only). Closing the popup snapshots every bit of
// search state — path, Find text, modes/options/filters, the RESULTS themselves,
// the selected result and its preview, expanded groups and the Fleft scroll — so the
// next open ("Open last search") puts the exact same view back without running the
// search again. Results are deliberately NOT persisted: the disk only keeps the last
// path, Find text and settings (search-prefs.ts), which survive an app restart; the
// results come back through the Refresh button.
// Pure module state + helpers: no component code.

import { loadSearchPrefs } from './search-prefs';
import type { MatchMode } from '$lib/P3/Preview/codemirror/cm-match-mode';
import type {
  NameEntry,
  PreviewState,
  SearchMode,
  SearchStatus,
  StatEntry,
  TextMatchView
} from './types';
import type { FilterSelection } from './search-filters';

/** Quick-panel rows that run a real scan ('opened' lists history only). */
export type QuickScanRow = 'recent' | 'largest';

/** Everything the popup owned when it closed. Plain data only — i18n status messages
 *  keep their {key, values} shape so a language change still retranslates them. */
export interface SearchSessionSnapshot {
  searchFolder: string;
  query: string;
  modes: Record<SearchMode, boolean>;
  caseSensitive: boolean;
  wholeWord: boolean;
  useRegex: boolean;
  matchMode: MatchMode;
  filterSel: FilterSelection;
  detailsOpen: boolean;
  quickSizeMb: number;
  quickRow: 'recent' | 'largest' | 'opened' | null;
  nameLimit: number;
  textLimit: number;
  nameEntries: NameEntry[];
  textMatches: TextMatchView[];
  statEntries: StatEntry[];
  nameTruncated: boolean;
  textInfo: { truncated: boolean; skippedSize: number; skippedBinary: number };
  status: SearchStatus;
  hasSearched: boolean;
  selectedPath: string | null;
  navIndex: number;
  preview: PreviewState;
  previewEditable: boolean;
  previewFullLoaded: boolean;
  replaceUndoable: boolean;
  replaceInput: string;
  originalContent: string;
  latestContent: string;
  sawHiddenFolder: boolean;
  skippedDenied: number;
  autoSwitchSig: string | null;
  autoSwitchHintSeen: boolean;
  /** Per-file expanded state of the grouped text results (search-results.svelte). */
  expandedFiles: Record<string, boolean>;
  /** Fleft scroll position when the popup closed. */
  scrollTop: number;
}

/** The last closed popup's snapshot; null before the first search or after a restart. */
let memory: SearchSessionSnapshot | null = null;

export function saveSearchSession(snapshot: SearchSessionSnapshot): void {
  memory = snapshot;
}

export function loadSearchSession(): SearchSessionSnapshot | null {
  return memory;
}

/** A "Last Search" exists when the in-memory snapshot is there, or the persisted
 *  prefs still carry the last search path (app restart: results gone, context kept). */
export function hasLastSearch(): boolean {
  return memory !== null || loadSearchPrefs().lastPath !== '';
}
