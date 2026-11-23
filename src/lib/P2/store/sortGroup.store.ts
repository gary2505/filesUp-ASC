import { writable } from 'svelte/store';
import type { Writable } from 'svelte/store';
import { createDebugLogger } from '$lib/system/logging/unified-logger';
import { sessionActions } from '$lib/system/operations/session-restore';
import { getSetting, setSetting } from '$lib/features/settings/settings';

const log = createDebugLogger('SortGroupStore');
const SCOPE = 'store' as const;

export type SortKey =
	| 'name'
	| 'dateModified'
	| 'size'
	| 'type'
	| 'dateCreated'
	| 'tags'
	| 'authors'
	| 'title';
export type GroupKey = SortKey;
export type Direction = 'asc' | 'desc';

export interface SortGroupState {
	mode: 'sort' | 'group';
	sortKey: SortKey;
	groupKey: GroupKey;
	direction: Direction;
	availableOptions: {
		sort: SortKey[];
		group: GroupKey[];
	};
	groupOnlyFiles: {
		dateModified: boolean;
		dateCreated: boolean;
	};
	groupShowFiles: boolean;
	groupShowFolders: boolean;
	groupRecursive: boolean;
}

export interface SortGroupStoreApi {
	store: Writable<SortGroupState>;
	setSortKey: (key: SortKey) => void;
	setGroupKey: (key: GroupKey) => void;
	setDirection: (direction: Direction) => void;
	setMode: (mode: 'sort' | 'group') => void;
}

// ——— Hard-coded defaults (never depend on persisted storage) ———
const HARD_DEFAULTS: SortGroupState = {
	mode: 'sort',
	sortKey: 'name',
	groupKey: 'dateModified',
	direction: 'asc',
	availableOptions: {
		sort: ['name', 'dateModified', 'size', 'type', 'dateCreated'],
		group: ['name', 'dateModified', 'size', 'type', 'dateCreated']
	},
	groupOnlyFiles: {
		dateModified: false,
		dateCreated: false
	},
	groupShowFiles: true,
	groupShowFolders: false,
	groupRecursive: false
};

const VALID_MODES: ('sort' | 'group')[] = ['sort', 'group'];
const VALID_SORT_KEYS: SortKey[] = [
	'name',
	'dateModified',
	'size',
	'type',
	'dateCreated',
	'tags',
	'authors',
	'title'
];
const VALID_DIRECTIONS: Direction[] = ['asc', 'desc'];

/**
 * 🔥 Per-panel sort/group store factory (2026-11-18)
 *
 * Each panel (P2, P3) creates its OWN instance with its OWN persistence key,
 * so sorting the same folder in P2 by Name and in P3 by Date works
 * independently. Previously P3 re-exported P2's single store — one panel's
 * sort change visibly re-sorted the other.
 */
export function createSortGroupStore(storageKey: string): SortGroupStoreApi {
	function validateSortGroupState(parsed: any): SortGroupState {
		try {
			const validatedState: SortGroupState = {
				mode: VALID_MODES.includes(parsed.mode) ? parsed.mode : HARD_DEFAULTS.mode,
				sortKey: VALID_SORT_KEYS.includes(parsed.sortKey)
					? parsed.sortKey
					: HARD_DEFAULTS.sortKey,
				groupKey: VALID_SORT_KEYS.includes(parsed.groupKey)
					? parsed.groupKey
					: HARD_DEFAULTS.groupKey,
				direction: VALID_DIRECTIONS.includes(parsed.direction)
					? parsed.direction
					: HARD_DEFAULTS.direction,
				availableOptions: {
					sort: Array.isArray(parsed.availableOptions?.sort)
						? parsed.availableOptions.sort.filter((key: SortKey) =>
								VALID_SORT_KEYS.includes(key)
							)
						: HARD_DEFAULTS.availableOptions.sort,
					group: Array.isArray(parsed.availableOptions?.group)
						? parsed.availableOptions.group.filter((key: GroupKey) =>
								VALID_SORT_KEYS.includes(key)
							)
						: HARD_DEFAULTS.availableOptions.group
				},
				groupOnlyFiles: {
					dateModified:
						typeof parsed.groupOnlyFiles?.dateModified === 'boolean'
							? parsed.groupOnlyFiles.dateModified
							: HARD_DEFAULTS.groupOnlyFiles.dateModified,
					dateCreated:
						typeof parsed.groupOnlyFiles?.dateCreated === 'boolean'
							? parsed.groupOnlyFiles.dateCreated
							: HARD_DEFAULTS.groupOnlyFiles.dateCreated
				},
				groupShowFiles:
					typeof parsed.groupShowFiles === 'boolean'
						? parsed.groupShowFiles
						: HARD_DEFAULTS.groupShowFiles,
				groupShowFolders:
					typeof parsed.groupShowFolders === 'boolean'
						? parsed.groupShowFolders
						: HARD_DEFAULTS.groupShowFolders,
				groupRecursive:
					typeof parsed.groupRecursive === 'boolean'
						? parsed.groupRecursive
						: HARD_DEFAULTS.groupRecursive
			};

			log.debug(SCOPE, 'validateSortGroupState', 'Validated state', { validatedState });
			return validatedState;
		} catch (error) {
			log.warn(SCOPE, 'validateSortGroupState', 'Failed to validate state, using hard defaults', { error });
			return { ...HARD_DEFAULTS };
		}
	}

	async function saveSortGroupState(state: SortGroupState): Promise<void> {
		try {
			log.debug(SCOPE, 'saveSortGroupState', 'Attempting to save state', { state });

			// Validate state before saving
			if (
				!VALID_MODES.includes(state.mode) ||
				!VALID_SORT_KEYS.includes(state.sortKey) ||
				!VALID_SORT_KEYS.includes(state.groupKey) ||
				!VALID_DIRECTIONS.includes(state.direction)
			) {
				log.warn(SCOPE, 'saveSortGroupState', 'Invalid state, not saving', { state });
				return;
			}

			await setSetting(storageKey, state);
			log.debug(SCOPE, 'saveSortGroupState', 'Successfully saved state', { state });
		} catch (error) {
			log.warn(SCOPE, 'saveSortGroupState', 'Failed to save state (non-critical)', { error });
			// App continues to work, just loses persistence
		}
	}

	log.debug(SCOPE, 'init', `Initializing store (key=${storageKey})...`);
	const store = writable<SortGroupState>({ ...HARD_DEFAULTS });

	let persistEnabled = false;

	// 🔍 SEARCH: p2 sort/group hydration
	// CRITICAL for next agent: retain persistEnabled guard to avoid startup overwrite
	void (async () => {
		try {
			const loaded = await getSetting<SortGroupState>(storageKey, { ...HARD_DEFAULTS });
			store.set(validateSortGroupState(loaded));
		} catch (error) {
			log.warn(SCOPE, 'init', 'Failed to hydrate sort/group state from settings.ts', { error });
			store.set({ ...HARD_DEFAULTS });
		} finally {
			persistEnabled = true;
		}
	})();

	// ——— Auto-save on changes ———
	store.subscribe((state) => {
		if (!persistEnabled) return;
		log.debug(SCOPE, 'subscribe', 'Store state changed', { state });
		// 🔍 SEARCH: p2 sort/group persist
		// CRITICAL for next agent: all writes must remain via setSetting only
		void saveSortGroupState(state);
	});

	// ——— Bulletproof setter functions ———
	function setSortKey(key: SortKey) {
		try {
			console.debug('setSortKey() called with:', key);
			if (!VALID_SORT_KEYS.includes(key)) {
				console.warn('Invalid sort key:', key);
				return;
			}

			store.update((state) => {
				if (state.sortKey !== key) {
					// Save session when sort key actually changes
					sessionActions.saveSession().catch(err => console.error('[SortGroupStore] Failed to save session:', err));
				}
				return { ...state, sortKey: key };
			});
			console.debug('Sort key changed to:', key);
		} catch (error) {
			console.error('Failed to set sort key:', error);
		}
	}

	function setGroupKey(key: GroupKey) {
		try {
			console.debug('setGroupKey() called with:', key);
			if (!VALID_SORT_KEYS.includes(key)) {
				console.warn('Invalid group key:', key);
				return;
			}

			store.update((state) => {
				if (state.groupKey !== key) {
					// Save session when group key actually changes
					sessionActions.saveSession().catch(err => console.error('[SortGroupStore] Failed to save session:', err));
				}
				return { ...state, groupKey: key };
			});
			console.debug('Group key changed to:', key);
		} catch (error) {
			console.error('Failed to set group key:', error);
		}
	}

	function setDirection(direction: Direction) {
		try {
			console.debug('setDirection() called with:', direction);
			if (!VALID_DIRECTIONS.includes(direction)) {
				console.warn('Invalid direction:', direction);
				return;
			}

			store.update((state) => {
				if (state.direction !== direction) {
					// Save session when direction actually changes
					sessionActions.saveSession().catch(err => console.error('[SortGroupStore] Failed to save session:', err));
				}
				return { ...state, direction };
			});
			console.debug('Direction changed to:', direction);
		} catch (error) {
			console.error('Failed to set direction:', error);
		}
	}

	function setMode(mode: 'sort' | 'group') {
		try {
			console.debug('setMode() called with:', mode);
			if (!VALID_MODES.includes(mode)) {
				console.warn('Invalid mode:', mode);
				return;
			}

			store.update((state) => {
				if (state.mode !== mode) {
					// Save session when mode actually changes
					sessionActions.saveSession().catch(err => console.error('[SortGroupStore] Failed to save session:', err));
				}
				return { ...state, mode };
			});
			console.debug('Mode changed to:', mode);
		} catch (error) {
			console.error('Failed to set mode:', error);
		}
	}

	return { store, setSortKey, setGroupKey, setDirection, setMode };
}

// ——— P2 instance (persisted under 'p2SortGroupState') ———
const p2Store = createSortGroupStore('p2SortGroupState');

export const sortGroupStore = p2Store.store;
export const setSortKey = p2Store.setSortKey;
export const setGroupKey = p2Store.setGroupKey;
export const setDirection = p2Store.setDirection;
export const setMode = p2Store.setMode;
