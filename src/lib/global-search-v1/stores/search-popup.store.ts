// src/lib/global-search-v1/stores/search-popup.store.ts
// Open/close state for the Global Search popup (global-search-v1).
// Pattern follows pdf-full-mode.store.ts: tiny writable store.
//
// STATE LIFETIME (supersedes fix #8): the popup's search state lives in the mounted
// component, but closing no longer throws it away — global-search.svelte snapshots it
// into search-session.ts and the tab-bar's search icon ("Open last search") reopens it
// verbatim without re-running the search. A fresh open (intent 'new') keeps the last
// path + settings but starts with an empty Find text and no results.

import { get, writable } from 'svelte/store';
import { seedFromActivePanel } from '../seed-path';
import type { SearchMode } from '../types';
import type { QuickScanRow } from '../search-session';

export type SearchOpenIntent = 'restore' | 'new';

interface SearchPopupState {
	open: boolean;
	/** Folder path the opener suggests (used only when the persisted last path is empty). */
	seedPath: string;
  /** True when the opener wants the Find field focused (repeat Ctrl+F / Ctrl+H). */
  focusFind: boolean;
  /** Replace row requested (Ctrl+H / chevron). Ctrl+F always clears it. */
  showReplace: boolean;
  /** 'restore' = put the last session back (snapshot, else persisted path/text);
   *  'new' = fresh search keeping the last path + reusable settings. */
  intent: SearchOpenIntent;
  /** Menu "New X Search": force this mode on open (null = the restored default). */
  initialMode: SearchMode | null;
  /** With initialMode 'quick': the scan row to start on. */
  initialQuickRow: QuickScanRow | null;
}

const initial: SearchPopupState = {
	open: false,
	seedPath: '',
	focusFind: false,
	showReplace: false,
	intent: 'new',
	initialMode: null,
	initialQuickRow: null
};

export const searchPopupStore = writable<SearchPopupState>(initial);

export interface SearchOpenOptions {
  intent?: SearchOpenIntent;
  initialMode?: SearchMode;
  initialQuickRow?: QuickScanRow | null;
}

/** Ctrl+F opens with the Find row only; Ctrl+H (`showReplace`) also reveals the Replace row.
 *  The tab-bar split button passes `{ intent: 'restore' }` for "Open last search" and
 *  `{ initialMode, initialQuickRow }` for its "New … Search" menu items. */
export function openGlobalSearch(seedPath = '', showReplace = false, opts?: SearchOpenOptions): void {
  searchPopupStore.set({
    open: true,
    seedPath,
    focusFind: false,
    showReplace,
    intent: opts?.intent ?? 'new',
    initialMode: opts?.initialMode ?? null,
    initialQuickRow: opts?.initialQuickRow ?? null
  });
}

/** Repeat Ctrl+F / Ctrl+H while open: keep state, focus the Find field, apply the Replace row mode. */
export function focusGlobalSearchFind(showReplace = false): void {
  searchPopupStore.update((s) => (s.open ? { ...s, focusFind: true, showReplace } : s));
}

/** Chevron before the Find field: reveal / hide the Replace row. */
export function toggleGlobalSearchReplace(): void {
  searchPopupStore.update((s) => (s.open ? { ...s, showReplace: !s.showReplace } : s));
}

/** Consume the one-shot focusFind request (component calls after focusing). */
export function clearFocusFind(): void {
	searchPopupStore.update((s) => (s.focusFind ? { ...s, focusFind: false } : s));
}

export function closeGlobalSearch(): void {
	searchPopupStore.set(initial);
}

export function showGlobalSearchFind(showReplace = false): void {
	if (get(searchPopupStore).open) focusGlobalSearchFind(showReplace);
	else openGlobalSearch(seedFromActivePanel(), showReplace);
}

export function toggleGlobalSearch(): void {
	if (get(searchPopupStore).open) closeGlobalSearch();
	else showGlobalSearchFind();
}
