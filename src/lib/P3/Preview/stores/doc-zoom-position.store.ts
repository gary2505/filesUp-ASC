/**
 * FILE: src/lib/P3/Preview/stores/doc-zoom-position.store.ts
 * USED BY: P3-preview.svelte (txt doc-view zoom bar), doc-zoom-dock.svelte
 * PURPOSE: Dock location of the txt doc-view controls bar (zoom cluster). Row-based
 *          only — the bar never overlays the text: 'toolbar-center' (center of the
 *          preview toolbar row: File name · Source/Preview/Split), 'statusbar-center'
 *          or 'statusbar-right' (default, the pre-dock position) of the bottom
 *          preview status bar. While dragging, the source host hides its bar and a
 *          ghost follows the cursor; dropping outside all zones snaps back.
 * TRIGGER: Imported by P3-preview at mount; hydrated once from preview-session.json.
 * EVENT FLOW: load → preview.loadSession().docZoomCtlPosition → hydrate
 *             pin() → preview.saveSession({ docZoomCtlPosition }) (500ms debounce)
 * PATTERN: Mirrors src/lib/features/clipboard/menu-position-store.ts (dock enum
 *          persisted via module session); drag bookkeeping stays component-local.
 */

import { writable } from 'svelte/store';
import { preview } from '$lib/settings/registry';

export type DocZoomDock = 'toolbar-center' | 'statusbar-center' | 'statusbar-right';

const DOCKS: DocZoomDock[] = ['toolbar-center', 'statusbar-center', 'statusbar-right'];
const DEFAULT_DOCK: DocZoomDock = 'statusbar-right';

function createDocZoomDockStore() {
	const { subscribe, set } = writable<DocZoomDock>(DEFAULT_DOCK);

	// 🔍 SEARCH: doc zoom dock hydration via preview module session
	void (async () => {
		try {
			const sf = await preview.loadSession();
			const stored = sf.docZoomCtlPosition as Partial<DocZoomDock> | { dock?: unknown } | null | undefined;
			const dock =
				typeof stored === 'string'
					? stored
					: stored && typeof stored === 'object' && typeof stored.dock === 'string'
						? stored.dock
						: null;
			// Unknown/legacy values (old 'floating'/'top-center'/'center') fall back to default.
			if (dock && DOCKS.includes(dock as DocZoomDock)) set(dock as DocZoomDock);
		} catch {
			/* keep default */
		}
	})();

	// Persist via preview module session — 500ms debounced fire-and-forget.
	let lastPersisted: DocZoomDock | null = null;
	subscribe((dock) => {
		if (dock === lastPersisted) return;
		lastPersisted = dock;
		preview.saveSession({ docZoomCtlPosition: { dock } });
	});

	return {
		subscribe,

		/** Dock the bar into a row slot. */
		pin(dock: DocZoomDock) {
			set(dock);
		},

		/** Back to the default status-bar right slot. */
		reset() {
			set(DEFAULT_DOCK);
		}
	};
}

export const docZoomDock = createDocZoomDockStore();
