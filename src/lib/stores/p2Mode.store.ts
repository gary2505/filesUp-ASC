/**
 * P2 Mode Store
 *
 * Controls what content is shown in the P2 panel area.
 * - "FILES" = FolderTreePanel (default file explorer)
 * - "SYSWATCH" = SysWatchPanel (registry/system monitoring)
 * - "THISPC" = ThisPCView (Device and Drives overview)
 * - "RECENT" = RecentView (Recent Files & Folders overview)
 *
 * Driven by SideBar menu selection / P1 "This PC" title click.
 */
import { writable, derived } from 'svelte/store';

export type P2Mode = 'FILES' | 'SYSWATCH' | 'THISPC' | 'RECENT';

// Main store for P2 mode
export const p2Mode = writable<P2Mode>('FILES');

// Derived convenience stores
export const isFilesMode = derived(p2Mode, ($mode) => $mode === 'FILES');
export const isSysWatchMode = derived(p2Mode, ($mode) => $mode === 'SYSWATCH');
export const isThisPcMode = derived(p2Mode, ($mode) => $mode === 'THISPC');
export const isRecentMode = derived(p2Mode, ($mode) => $mode === 'RECENT');

// Actions
export const p2ModeActions = {
	setFilesMode: () => p2Mode.set('FILES'),
	setSysWatchMode: () => p2Mode.set('SYSWATCH'),
	setThisPcMode: () => p2Mode.set('THISPC'),
	// 🕐 CHANGED: 2026-11-20 00:00 — RECENT mode for the Recent Files & Folders view
	setRecentMode: () => p2Mode.set('RECENT'),
	toggle: () => p2Mode.update((m) => (m === 'FILES' ? 'SYSWATCH' : 'FILES'))
};
