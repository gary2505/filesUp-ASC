import { writable } from 'svelte/store';
import { safeJSONParse, safeLocalStorageGet, safeLocalStorageSet } from '$lib/shared/safe-storage';
import { isAppRefreshing } from '$lib/system/operations/restoration-context';

export type PanelSizes = Partial<Record<
	'p0Width' | 'p1Width' | 'browse' | 'preview' | 'actionsWidth' | 'p4Width', number
>>;

type PendingSizes = { sizes: PanelSizes | null; saveAfter: number };
type ByTab<T> = Record<string, T>;
type Stored<T> = { byTab: ByTab<T> };

const STORAGE_KEY = 'filesup-explorer-panel-splits';
const SAVE_DELAY_MS = 5000;
const sizesByTab = writable<ByTab<PanelSizes>>({});
export const tabPanelSizes = { subscribe: sizesByTab.subscribe };

let loaded = false;
let saved: ByTab<PanelSizes> = {};
let pending: ByTab<PendingSizes> = {};
let legacySizes: PanelSizes | null = null;
let legacyPending: PendingSizes | null = null;
const timers = new Map<string, ReturnType<typeof setTimeout>>();

function writePending() {
	try {
		if (Object.keys(pending).length) {
			sessionStorage.setItem(STORAGE_KEY, JSON.stringify({ byTab: pending }));
		} else {
			sessionStorage.removeItem(STORAGE_KEY);
		}
	} catch { /* the deferred save can still run */ }
}

function pause(tabId: string) {
	clearTimeout(timers.get(tabId));
	timers.delete(tabId);
}

function resume(tabId: string) {
	pause(tabId);
	const change = pending[tabId];
	if (!change) return;
	timers.set(tabId, setTimeout(() => {
		timers.delete(tabId);
		if (isAppRefreshing()) return;
		const latest = safeLocalStorageGet<Stored<PanelSizes> | null>(STORAGE_KEY, null);
		const next = { ...(latest?.byTab ?? saved) };
		if (change.sizes) next[tabId] = change.sizes;
		else delete next[tabId];
		if (!safeLocalStorageSet(STORAGE_KEY, { byTab: next })) return;
		saved = next;
		delete pending[tabId];
		writePending();
	}, Math.max(0, change.saveAfter - Date.now())));
}

function init() {
	if (loaded || typeof window === 'undefined') return;
	loaded = true;
	const stored = safeLocalStorageGet<Stored<PanelSizes> | PanelSizes | null>(STORAGE_KEY, null);
	let draft: Stored<PendingSizes> | PendingSizes | null = null;
	try {
		const raw = sessionStorage.getItem(STORAGE_KEY);
		if (raw) draft = safeJSONParse<Stored<PendingSizes> | PendingSizes | null>(raw, null);
	} catch { /* use the saved layouts */ }

	if (draft && typeof draft === 'object') {
		if ('byTab' in draft) pending = draft.byTab ?? {};
		else if (draft.sizes && Number.isFinite(draft.saveAfter)) legacyPending = draft;
	}
	if (stored && typeof stored === 'object') {
		if ('byTab' in stored) saved = stored.byTab ?? {};
		else if (!Object.keys(pending).length) legacySizes = stored;
	}

	const current = { ...saved };
	for (const [tabId, change] of Object.entries(pending)) {
		if (!change || !Number.isFinite(change.saveAfter)) {
			delete pending[tabId];
			continue;
		}
		current[tabId] = change.sizes ?? {};
		resume(tabId);
	}
	sizesByTab.set(current);
}

function stage(tabId: string, sizes: PanelSizes | null, saveAfter = Date.now() + SAVE_DELAY_MS) {
	init();
	pending[tabId] = { sizes, saveAfter };
	sizesByTab.update((current) => ({ ...current, [tabId]: sizes ?? {} }));
	// Preserve a completed resize through reloads before the durable save.
	writePending();
	resume(tabId);
}

export const tabPanelSizesActions = {
	init,
	pause,
	resume,
	save: stage,
	reset(tabId: string) {
		stage(tabId, null);
	},
	migrateLegacy(tabId: string) {
		init();
		const sizes = legacyPending?.sizes ?? legacySizes;
		const saveAfter = legacyPending?.saveAfter;
		legacyPending = null;
		legacySizes = null;
		if (sizes && !pending[tabId] && !saved[tabId]) stage(tabId, sizes, saveAfter);
	}
};
