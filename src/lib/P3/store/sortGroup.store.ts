/**
 * 🔥 2026-11-18: P3 owns its OWN sortGroupStore instance (persisted separately
 * under 'p3SortGroupState').
 *
 * Before: P3 re-exported P2's single sortGroupStore → both panels shared one
 * sort state; changing "Sort by" in one panel re-sorted the other.
 * After: each panel creates an independent instance via createSortGroupStore()
 * so P2 can sort by Name while P3 sorts the same folder by Date.
 *
 * Types and the factory live in P2's store (single source of truth, no dup).
 */

import { createSortGroupStore } from '$lib/P2/store/sortGroup.store';
export { applySortGroupSelection } from '$lib/P2/store/sortGroup.store';

// Re-export shared types
export type {
	SortKey,
	GroupKey,
	Direction,
	SortGroupState
} from '$lib/P2/store/sortGroup.store';

const p3Store = createSortGroupStore('p3SortGroupState');

export const sortGroupStore = p3Store.store;
export const setSortKey = p3Store.setSortKey;
export const setGroupKey = p3Store.setGroupKey;
export const setDirection = p3Store.setDirection;
export const setMode = p3Store.setMode;
