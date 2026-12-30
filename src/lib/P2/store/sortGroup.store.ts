import type { Writable } from 'svelte/store';
import { createDebugLogger } from '$lib/system/logging/unified-logger';
import { createTabPreferenceStore } from '$lib/folderTree/tab-preferences.store';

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

export function applySortGroupSelection(
	store: Writable<SortGroupState>,
	selection: { sortKey: string; direction: Direction; groupKey: string; mode: string }
) {
	store.update((state) => {
		const sortKey = VALID_SORT_KEYS.find((key) => key === selection.sortKey) ?? state.sortKey;
		const groupKey = VALID_SORT_KEYS.find((key) => key === selection.groupKey) ?? state.groupKey;
		const mode = VALID_MODES.find((value) => value === selection.mode) ?? state.mode;
		const direction = selection.direction;
		if (state.sortKey === sortKey && state.direction === direction && state.groupKey === groupKey && state.mode === mode) return state;
		return { ...state, sortKey, direction, groupKey, mode };
	});
}

export function createSortGroupStore(
	storageKey: 'p2SortGroupState' | 'p3SortGroupState'
): SortGroupStoreApi {
	function validateSortGroupState(raw: unknown): SortGroupState {
		if (!raw || typeof raw !== 'object') return HARD_DEFAULTS;
		const parsed = raw as SortGroupState;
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

	const store = createTabPreferenceStore(storageKey, HARD_DEFAULTS, validateSortGroupState);

	function setPreference<K extends 'sortKey' | 'groupKey' | 'direction' | 'mode'>(
		key: K,
		value: SortGroupState[K]
	) {
		store.update((state) => state[key] === value ? state : { ...state, [key]: value });
	}

	return {
		store,
		setSortKey(key) {
			if (VALID_SORT_KEYS.includes(key)) setPreference('sortKey', key);
		},
		setGroupKey(key) {
			if (VALID_SORT_KEYS.includes(key)) setPreference('groupKey', key);
		},
		setDirection(direction) {
			if (VALID_DIRECTIONS.includes(direction)) setPreference('direction', direction);
		},
		setMode(mode) {
			if (VALID_MODES.includes(mode)) setPreference('mode', mode);
		}
	};
}

// ——— P2 instance (persisted under 'p2SortGroupState') ———
const p2Store = createSortGroupStore('p2SortGroupState');

export const sortGroupStore = p2Store.store;
export const setSortKey = p2Store.setSortKey;
export const setGroupKey = p2Store.setGroupKey;
export const setDirection = p2Store.setDirection;
export const setMode = p2Store.setMode;
