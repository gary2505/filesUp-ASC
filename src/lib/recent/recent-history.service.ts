/**
 * FILE: src/lib/recent/recent-history.service.ts
 * USED BY: P2/P3 navigation (ephemeral.ts push), P3 preview opens (p3.store.ts),
 *          external opens (howToOpenFile.ts), P2 recent-view.svelte
 * PURPOSE: Single MRU service for Recent Files & Folders — two independent
 *          newest-first lists (max 50 each), deduped by normalized path,
 *          persisted to recent-session.json via the module-settings system.
 * TRIGGER: Self-initializes on import (hydrate + OneDrive roots); recordOpen()
 *          is called by the open funnels whenever an item is successfully opened.
 * EVENT FLOW: open funnel → recordOpen → store update → debounced saveSession;
 *             recent-view → remove/restore/clearAll → same persist path.
 * FUNCTIONS: recentHistory (recordOpen, remove, restore, clearAll), recentFolders,
 *            recentFiles, cloudProviderOf
 * CRITICAL: Removing an entry only edits the recent lists — it NEVER touches the
 *           file/folder on disk. History is never auto-pruned when paths go
 *           missing (view marks them "Not found" instead). Dedup key is
 *           case-insensitive on Windows-style paths; original casing is preserved.
 */

import { writable, get } from 'svelte/store';
import { invoke } from '$lib/tauri/ipc';
import { recentModule } from '$lib/settings/registry';
import {
	bookmarkGroupsStore,
	createGroup,
	deleteGroup,
	setGroupItems,
	DEFAULT_GROUP_OPACITY,
	DEFAULT_GROUP_HOVER_OPACITY,
	type GroupItem
} from '$lib/features/bookmarks/bookmarks-groups-store';

export interface RecentEntry {
	/** Original-casing path as used by the app (backslashes on Windows) */
	path: string;
	/** Display name (file/folder name, or drive root like "C:") */
	name: string;
	isDirectory: boolean;
	/** Epoch ms of the last successful open */
	openedAt: number;
	/** Cloud provider backing this path, from OneDrive env roots (null = local) */
	cloud: 'onedrive' | null;
}

/** Max entries kept per type (matches the view's max expanded rows) */
export const RECENT_MAX = 50;

/** Stable ids for the optional linked top-bar groups (★ toggle in Recent
    headers). Fixed ids let the star reflect link state and survive restarts. */
export const RECENT_GROUP_ID_FOLDERS = 'recent-folders-group';
export const RECENT_GROUP_ID_FILES = 'recent-files-group';

// 🔍 SEARCH: "recent-history stores" - consumed by recent-view.svelte
export const recentFolders = writable<RecentEntry[]>([]);
export const recentFiles = writable<RecentEntry[]>([]);

// ─── Path helpers ─────────────────────────────────────────────────────────────

/**
 * Dedup/identity key: case-insensitive (Windows paths), trailing slashes
 * trimmed except drive roots ("C:\" stays "C:\" so it never collapses to "c:").
 */
export function normKey(path: string): string {
	const lower = path.toLowerCase();
	if (/^[a-z]:\\?$/.test(lower)) return lower.endsWith('\\') ? lower : `${lower}\\`;
	return lower.replace(/[\\/]+$/, '');
}

/** Last path segment; drive roots resolve to "C:"-style, unc paths keep share */
function baseName(path: string): string {
	if (/^[a-z]:\\?$/i.test(path)) return path.replace(/\\+$/, '');
	const parts = path.split(/[\\/]/).filter(Boolean);
	return parts.length ? parts[parts.length - 1] : path;
}

// ─── Cloud detection (OneDrive env roots via Rust) ────────────────────────────

let onedriveRoots: string[] | null = null;

async function ensureCloudRoots(): Promise<void> {
	if (onedriveRoots) return;
	try {
		const roots = await invoke<string[]>('get_onedrive_roots');
		onedriveRoots = roots.map((r) => r.toLowerCase().replace(/\\+$/, ''));
	} catch {
		onedriveRoots = [];
	}
}

/** Sync prefix check against cached roots (mirrors pinned.rs is_under_onedrive) */
export function cloudProviderOf(path: string): 'onedrive' | null {
	if (!onedriveRoots || onedriveRoots.length === 0) return null;
	const p = normKey(path).replace(/\\+$/, '').toLowerCase();
	return onedriveRoots.some((r) => p === r || p.startsWith(`${r}\\`)) ? 'onedrive' : null;
}

// ─── Persistence ──────────────────────────────────────────────────────────────

function persist(): void {
	recentModule.saveSession({
		folders: get(recentFolders) as unknown[],
		files: get(recentFiles) as unknown[]
	});
	syncLinkedGroups();
}

// ─── Linked top-bar groups (★ toggle in the Recent view headers) ─────────────

/** Mirror entries as group items with STABLE ids (normKey-based) so repeated
    syncs don't churn the groups store. */
function toGroupItems(entries: RecentEntry[]): GroupItem[] {
	return entries.map((e) => ({
		id: `recent:${normKey(e.path)}`,
		type: 'BOOKMARK',
		path: e.path,
		name: e.name,
		isDir: e.isDirectory,
		order: 0,
		addedAt: e.openedAt
	}));
}

/**
 * Refresh the linked bookmark groups from the current recent lists. Linked
 * groups are a LIVE MIRROR: manual item removals inside the group dropdown are
 * re-added on the next sync — manage membership from the Recent view instead.
 * Idempotent: skips the write when the id sequence already matches, so the
 * groups-store subscription below can never loop.
 */
function syncLinkedGroups(): void {
	const groups = bookmarkGroupsStore.list();
	const linked: ReadonlyArray<readonly [string, RecentEntry[]]> = [
		[RECENT_GROUP_ID_FOLDERS, get(recentFolders)],
		[RECENT_GROUP_ID_FILES, get(recentFiles)]
	];
	for (const [id, entries] of linked) {
		const group = groups.find((g) => g.id === id);
		if (!group) continue;
		const desired = toGroupItems(entries);
		const same =
			group.items.length === desired.length &&
			group.items.every((it, i) => it.id === desired[i].id);
		if (same) continue;
		setGroupItems(id, desired);
	}
}

// Groups hydrate from disk independently of the recent lists — refresh the
// mirror once they land (equality guard keeps this write-free when in sync).
bookmarkGroupsStore.subscribe(() => syncLinkedGroups());

/** Defensive parse of disk data — malformed entries are dropped, not fatal */
function sanitizeList(raw: unknown, isDirectory: boolean): RecentEntry[] {
	if (!Array.isArray(raw)) return [];
	const out: RecentEntry[] = [];
	for (const item of raw) {
		if (!item || typeof item !== 'object') continue;
		const e = item as Partial<RecentEntry>;
		if (typeof e.path !== 'string' || !e.path) continue;
		out.push({
			path: e.path,
			name: typeof e.name === 'string' && e.name ? e.name : baseName(e.path),
			isDirectory,
			openedAt: typeof e.openedAt === 'number' && e.openedAt > 0 ? e.openedAt : Date.now(),
			cloud: e.cloud === 'onedrive' ? 'onedrive' : null
		});
	}
	return out.slice(0, RECENT_MAX);
}

// 🔍 SEARCH: "recent-history init" - hydrate once on import (module is imported
// by ephemeral.ts at startup, so this runs early in app boot)
void (async () => {
	try {
		const session = await recentModule.loadSession();
		recentFolders.set(sanitizeList(session.folders, true));
		recentFiles.set(sanitizeList(session.files, false));
	} catch {
		/* defaults (empty lists) stay */
	}
	syncLinkedGroups(); // groups may have hydrated first — fill them now
	void ensureCloudRoots();
})();

// ─── Service ──────────────────────────────────────────────────────────────────

export const recentHistory = {
	/**
	 * Record a successful open. Dedups by normKey, bumps to top with a fresh
	 * timestamp, caps at RECENT_MAX. Safe to call frequently.
	 */
	recordOpen(path: string, isDirectory: boolean): void {
		if (!path || path === 'This PC') return;
		const key = normKey(path);
		const entry: RecentEntry = {
			path,
			name: baseName(path),
			isDirectory,
			openedAt: Date.now(),
			cloud: cloudProviderOf(path)
		};
		const store = isDirectory ? recentFolders : recentFiles;
		store.update((list) => [entry, ...list.filter((e) => normKey(e.path) !== key)].slice(0, RECENT_MAX));
		persist();

		// Roots may not be cached during the first moments after boot — patch the
		// cloud tag async once they arrive (persist is debounced, no double write).
		if (onedriveRoots === null) {
			void ensureCloudRoots().then(() => {
				const cloud = cloudProviderOf(path);
				if (!cloud) return;
				store.update((list) => list.map((e) => (normKey(e.path) === key ? { ...e, cloud } : e)));
				persist();
			});
		}
	},

	/**
	 * Remove one entry from Recent only. Returns the removed entry so the caller
	 * can offer Undo via restore(). Never touches the item on disk.
	 */
	remove(path: string, isDirectory: boolean): RecentEntry | null {
		const key = normKey(path);
		const store = isDirectory ? recentFolders : recentFiles;
		let removed: RecentEntry | null = null;
		store.update((list) => {
			removed = list.find((e) => normKey(e.path) === key) ?? null;
			return removed ? list.filter((e) => normKey(e.path) !== key) : list;
		});
		if (removed) persist();
		return removed;
	},

	/** Undo for remove(): reinsert keeping newest-first order */
	restore(entry: RecentEntry): void {
		const key = normKey(entry.path);
		const store = entry.isDirectory ? recentFolders : recentFiles;
		store.update((list) =>
			[list.filter((e) => normKey(e.path) !== key), entry]
				.flat()
				.sort((a, b) => b.openedAt - a.openedAt)
				.slice(0, RECENT_MAX)
		);
		persist();
	},

	/** Clear both lists (Recent only — disk contents are never modified) */
	clearAll(): void {
		recentFolders.set([]);
		recentFiles.set([]);
		persist();
	},

	/**
	 * ★ toggle from a Recent section header: create/remove the linked group in
	 * the top bookmarks bar. `name` is the localized section title, captured at
	 * creation (the group stays user-renameable afterwards). Returns the new
	 * linked state.
	 */
	toggleGroup(which: 'folders' | 'files', name: string): boolean {
		const id = which === 'folders' ? RECENT_GROUP_ID_FOLDERS : RECENT_GROUP_ID_FILES;
		if (bookmarkGroupsStore.getById(id)) {
			deleteGroup(id);
			return false;
		}
		createGroup({
			id,
			name,
			color: which === 'folders' ? '#3b82f6' : '#22c55e',
			opacity: DEFAULT_GROUP_OPACITY,
			hoverOpacity: DEFAULT_GROUP_HOVER_OPACITY
		});
		syncLinkedGroups();
		return true;
	}
};
