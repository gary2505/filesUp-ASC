import { derived, get, writable, type Writable } from 'svelte/store';
import { activeTabId } from '$lib/features/tabs/active-tab-store';
import { folderTree } from '$lib/settings/registry';
import { isTauriContext } from '$lib/shared/platform';
import {
	safeLocalStorageGet,
	safeLocalStorageRemove,
	safeLocalStorageSet
} from '$lib/shared/safe-storage';

type PreferenceKey = 'p2ViewState' | 'p3ViewState' | 'p2SortGroupState' | 'p3SortGroupState';
type TabPreferences = Partial<Record<PreferenceKey, unknown>>;
type PreferencesByTab = Record<string, TabPreferences>;
type TabChanges = TabPreferences & { reset?: true };
type PendingPreferences = Record<string, TabChanges | null>;

const DRAFT_KEY = 'filesup-folder-tree-tab-preferences';

function readPreferences(raw: unknown): PendingPreferences {
	if (!raw || typeof raw !== 'object' || Array.isArray(raw)) return {};
	return Object.fromEntries(
		Object.entries(raw).filter(([, tab]) => tab === null || (typeof tab === 'object' && !Array.isArray(tab)))
	);
}

function applyTabChanges(current: PreferencesByTab, changes: PendingPreferences): PreferencesByTab {
	const next = new Map(Object.entries(current));
	for (const [tabId, change] of Object.entries(changes)) {
		if (change === null) {
			next.delete(tabId);
			continue;
		}
		const { reset, ...values } = change;
		next.set(tabId, reset ? values : { ...next.get(tabId), ...values });
	}
	return Object.fromEntries(next);
}

let pending = readPreferences(safeLocalStorageGet<unknown>(DRAFT_KEY, null));
const preferences = writable(applyTabChanges({}, pending));
let sessionLoad: Promise<void> | undefined;

function loadPreferences(): Promise<void> {
	return sessionLoad ??= folderTree.loadSession().then(({ tabPreferences }) => {
		const restored = applyTabChanges({}, readPreferences(tabPreferences));
		preferences.set(applyTabChanges(restored, pending));
	}).catch((error: unknown) => {
		sessionLoad = undefined;
		throw error;
	});
}

async function flushPreferences(): Promise<void> {
	try {
		await loadPreferences();
		const draft = pending;
		if (!Object.keys(draft).length) return;
		await folderTree.flushSession({ tabPreferences: get(preferences) });
		if (pending === draft) {
			pending = {};
			safeLocalStorageRemove(DRAFT_KEY);
		}
	} catch (error) {
		console.warn('[FolderTree] Could not save tab preferences:', error);
	}
}

export async function restoreTabPreferences(): Promise<void> {
	if (!isTauriContext()) return;
	try {
		await loadPreferences();
	} catch (error) {
		console.warn('[FolderTree] Could not load tab preferences:', error);
		return;
	}
	if (Object.keys(pending).length) void flushPreferences();
}

function saveTabPreferences(tabId: string, changes: TabPreferences | null) {
	const tauri = isTauriContext();
	const previous = pending[tabId];
	// A tab reopened during a pending deletion starts with fresh preferences.
	const baseline: TabChanges | undefined = previous === null ? { reset: true } : previous;
	const next = { ...pending, [tabId]: changes === null ? null : { ...baseline, ...changes } };
	if (!tauri && changes === null) delete next[tabId];
	pending = next;
	// Keep edits and deletions pending if a reload interrupts the Rust write.
	if (Object.keys(pending).length) safeLocalStorageSet(DRAFT_KEY, pending);
	else safeLocalStorageRemove(DRAFT_KEY);
	preferences.update((current) => applyTabChanges(current, { [tabId]: changes }));
	if (tauri) void flushPreferences();
}

export function cloneTabPreferences(fromId: string, toId: string) {
	const source = get(preferences)[fromId];
	if (source) saveTabPreferences(toId, structuredClone(source));
}

export function removeTabPreferences(tabId: string) {
	saveTabPreferences(tabId, null);
}

export function createTabPreferenceStore<T>(
	key: PreferenceKey,
	defaults: T,
	validate: (raw: unknown) => T
): Writable<T> {
	let lastValue: unknown;
	const active = derived([activeTabId, preferences], ([tabId, byTab], set) => {
		const value = byTab[tabId]?.[key];
		if (value === lastValue) return;
		lastValue = value;
		set(value === undefined ? defaults : validate(value));
	}, defaults);

	function set(value: T) {
		const tabId = get(activeTabId);
		if (!tabId || value === get(active)) return;
		saveTabPreferences(tabId, { [key]: value });
	}

	return { subscribe: active.subscribe, set, update: (update) => set(update(get(active))) };
}
