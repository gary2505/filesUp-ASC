/**
====================================================================
FILE: src/lib/features/tabs/tab-paths.store.ts
PURPOSE: Per-tab P1/P2/P3 path registry. Every explorer tab owns its own
paths; Tab1Layout's apply-on-switch effect swaps the live panels to the
incoming tab's record, and session-restore.ts persists the registry inside
core-session.json (sessionState.tabs) so tabs survive restart.
CRITICAL:
- Leaf module: imports only svelte/store + active-tab-store so
  session-restore.ts / session-manager.svelte can use it WITHOUT import
  cycles (side-panel-store imports session-restore).
- The ACTIVE tab's entry is kept continuously current by tab-paths-sync.ts
  (panelStates/p3State subscriptions), so session saves and duplicate
  snapshots are always fresh — no snapshot-on-switch needed.
====================================================================
*/
import { writable, get } from 'svelte/store';
import { activeTabId, tabs as tabsStore, type Tab } from './active-tab-store';
import { createDebugLogger } from '$lib/system/logging/unified-logger';

const log = createDebugLogger('TabPaths');
const SCOPE = 'session' as const;

/** Paths owned by one explorer tab */
export interface TabPaths {
	p1Path: string;
	p2Path: string;
	/** P3 folder path; null = P3 empty (no browse panel) */
	p3Path: string | null;
	p3Mode: 'browse' | 'preview';
	/** File being previewed (duplicate carries it; restore never persists it) */
	p3PreviewPath: string | null;
}

/** Per-tab entry persisted in SessionState.tabs */
export interface SavedTabPaths extends Tab {
	visible: boolean;
	paths: TabPaths;
}

/** Fallback paths for a new explorer tab. */
export const DEFAULT_TAB_PATHS: TabPaths = {
	p1Path: 'C:\\',
	p2Path: 'C:\\',
	p3Path: null,
	p3Mode: 'browse',
	p3PreviewPath: null
};

const registry = writable<Record<string, TabPaths>>({});
export const tabPaths = { subscribe: registry.subscribe };

// Active tab id the registry was seeded with at startup (session.activeTabId).
// The apply-on-switch effect uses it to detect "panels already hold this tab".
let seededActiveTabId = '';

/** Coerce unknown data (disk session, patch) into a valid TabPaths */
export function sanitizeTabPaths(p: Partial<TabPaths> | undefined | null): TabPaths {
	return {
		p1Path: typeof p?.p1Path === 'string' ? p.p1Path : '',
		p2Path: typeof p?.p2Path === 'string' ? p.p2Path : '',
		p3Path: typeof p?.p3Path === 'string' && p.p3Path ? p.p3Path : null,
		p3Mode: p?.p3Mode === 'preview' ? 'preview' : 'browse',
		p3PreviewPath:
			typeof p?.p3PreviewPath === 'string' && p.p3PreviewPath ? p.p3PreviewPath : null
	};
}

export const tabPathsActions = {
	getPaths(id: string): TabPaths | undefined {
		return get(registry)[id];
	},

	getSeededActiveTabId(): string {
		return seededActiveTabId;
	},

	/** New tab starts at the chosen drive root with an empty P3. */
	initDefaults(id: string, drivePath: string): void {
		registry.update((r) => ({
			...r,
			[id]: { ...DEFAULT_TAB_PATHS, p1Path: drivePath, p2Path: drivePath }
		}));
		log.debug(SCOPE, 'init.defaults', 'Tab seeded with drive paths', { id, drivePath });
	},

	/** Duplicate: carry the source tab's current paths into the new tab */
	clonePaths(fromId: string, toId: string): void {
		registry.update((r) => {
			const src = r[fromId];
			return { ...r, [toId]: src ? { ...src } : { ...DEFAULT_TAB_PATHS } };
		});
		log.debug(SCOPE, 'clone', 'Tab paths duplicated', { fromId, toId });
	},

	removeTab(id: string): void {
		registry.update((r) => {
			if (!(id in r)) return r;
			const next = { ...r };
			delete next[id];
			return next;
		});
	},

	/**
	 * Patch the ACTIVE tab's entry. Called by tab-paths-sync.ts on panel
	 * navigation and by Tab1Layout. Ignored for non-explorer tabs (transfer/
	 * dbhub/services) — they don't own panel paths.
	 */
	updateActive(patch: Partial<TabPaths>): void {
		const id = get(activeTabId);
		if (!id) return;
		// Ignore for non-explorer tabs (transfer/dbhub/services) — they don't own panel paths
		const tab = get(tabsStore).find((t) => t.id === id);
		if (tab && tab.layoutType !== 'explorer') return;
		registry.update((r) => {
			const cur = r[id] ?? sanitizeTabPaths(undefined);
			return { ...r, [id]: { ...cur, ...patch } };
		});
	},

	/**
	 * Seed the registry at startup, inside restorePanelStates. The active tab's
	 * entry comes from session.panels (the live restore source); other tabs from
	 * their saved session.tabs entries.
	 */
	seedFromSession(
		tabs: SavedTabPaths[] | undefined | null,
		panels: {
			P1?: { currentFolder?: string };
			P2?: { currentFolder?: string };
			P3?: { currentFolder?: string; panelMode?: string };
		},
		activeTabIdValue: string
	): void {
		seededActiveTabId = activeTabIdValue;
		const seeded: Record<string, TabPaths> = {};
		for (const t of tabs ?? []) {
			if (!t || typeof t.id !== 'string' || !t.id) continue;
			if (t.id === activeTabIdValue) continue; // seeded from live panels below
			seeded[t.id] = sanitizeTabPaths(t.paths);
		}
		seeded[activeTabIdValue] = sanitizeTabPaths({
			p1Path: panels?.P1?.currentFolder ?? '',
			p2Path: panels?.P2?.currentFolder ?? '',
			p3Path: panels?.P3?.currentFolder ?? null,
			p3Mode: panels?.P3?.panelMode === 'preview' ? 'preview' : 'browse',
			p3PreviewPath: null
		});
		registry.set(seeded);
		log.debug(SCOPE, 'seed', 'Registry seeded from session', {
			tabs: Object.keys(seeded),
			activeTabId: activeTabIdValue
		});
	},

	/** Serialize registry for session.tabs (tab meta merged by session-restore) */
	serialize(): Record<string, TabPaths> {
		return get(registry);
	}
};
