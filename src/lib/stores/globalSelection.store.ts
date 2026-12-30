/**
 * Global Selection Coordinator
 *
 * Tracks each panel's checked items independently - checking items in P2 and
 * P3 keeps BOTH panels checked (no cross-panel clearing).
 *
 * Rules:
 * 1. Only visible items can be selected (navigating away clears that panel's own selection)
 * 2. Panels keep their selections independently; `counts` holds each panel's size
 * 3. clearAll() is the only cross-panel reset (used after P23 transfers)
 * 4. Copy/cut/delete operate on the FOCUSED panel, which reads its own selection store
 */

import { writable, get } from 'svelte/store';
import { createDebugLogger } from '$lib/system/logging/unified-logger';

const log = createDebugLogger('GlobalSelection');
const SCOPE = 'selection' as const;

export type PanelId = 'P1' | 'P2' | 'P3';

export interface GlobalSelectionState {
	/** Which panel's selection changed last */
	activeSelectionPanel: PanelId | null;
	/** Count of the last-changed panel */
	selectionCount: number;
	/** Checked-item count per panel */
	counts: Record<PanelId, number>;
}

const initialState: GlobalSelectionState = {
	activeSelectionPanel: null,
	selectionCount: 0,
	counts: { P1: 0, P2: 0, P3: 0 }
};

// Create the store
const globalSelectionStore = writable<GlobalSelectionState>(initialState);

// Store references to panel selection stores
interface PanelSelectionStore {
	subscribe: (fn: (value: { selected: Set<string> }) => void) => () => void;
	clear: () => void;
}

const panelStores: Record<PanelId, PanelSelectionStore | null> = {
	P1: null,
	P2: null,
	P3: null
};

// Export the store and actions
export const globalSelection = {
	subscribe: globalSelectionStore.subscribe,

	/**
	 * Register a panel's selection store (only happens once per panel at startup)
	 */
	registerPanel(panelId: PanelId, selectionStore: PanelSelectionStore): void {
		log.info(SCOPE, 'register-panel', `✓ ${panelId}`);
		panelStores[panelId] = selectionStore;
	},

	/**
	 * Called when a panel's selection changes.
	 * Panels keep their selections independently - no cross-panel clearing.
	 */
	setActivePanel(panelId: PanelId, count: number): void {
		const currentState = get(globalSelectionStore);

		// If this panel is already active and count is 0, clear active panel
		if (count === 0 && currentState.activeSelectionPanel === panelId) {
			log.info(SCOPE, 'clear-active', `${panelId} selection cleared`);
			globalSelectionStore.set({
				activeSelectionPanel: null,
				selectionCount: 0,
				counts: { ...currentState.counts, [panelId]: 0 }
			});
			return;
		}

		// If count is 0, just track the per-panel count
		if (count === 0) {
			if (currentState.counts[panelId] === 0) return;
			globalSelectionStore.set({
				...currentState,
				counts: { ...currentState.counts, [panelId]: 0 }
			});
			return;
		}

		// Update active panel - other panels keep their checks
		log.info(SCOPE, 'set-active', `${panelId} is now active selection panel`, { count });
		globalSelectionStore.set({
			activeSelectionPanel: panelId,
			selectionCount: count,
			counts: { ...currentState.counts, [panelId]: count }
		});
	},

	/**
	 * Update selection count for a panel
	 */
	updateCount(panelId: PanelId, count: number): void {
		const currentState = get(globalSelectionStore);

		// If this panel is not the active panel and trying to add selection, switch to it
		if (count > 0 && currentState.activeSelectionPanel !== panelId) {
			this.setActivePanel(panelId, count);
			return;
		}

		// If this panel is active, just update the count
		if (currentState.activeSelectionPanel === panelId) {
			globalSelectionStore.update((state) => ({
				...state,
				selectionCount: count,
				activeSelectionPanel: count === 0 ? null : panelId,
				counts: { ...state.counts, [panelId]: count }
			}));
			return;
		}

		// Inactive panel: track the per-panel count (checks stay in every panel)
		if (currentState.counts[panelId] !== count) {
			globalSelectionStore.set({
				...currentState,
				counts: { ...currentState.counts, [panelId]: count }
			});
		}
	},

	/**
	 * Clear all selections across all panels
	 */
	clearAll(): void {
		log.info(SCOPE, 'clear-all', 'Clearing all panel selections');

		// Clear all panel stores
		Object.entries(panelStores).forEach(([panelId, store]) => {
			if (store) {
				store.clear();
			}
		});

		// Reset state
		globalSelectionStore.set(initialState);
	},

	/**
	 * Get current state (non-reactive)
	 */
	getState(): GlobalSelectionState {
		return get(globalSelectionStore);
	},

	/**
	 * Get the selected paths (keys) from a specific panel's ACTUAL selection store.
	 * This reads from the store registered via registerPanel(), which is the real
	 * component-level instance — NOT the unused module-level export.
	 */
	getSelectedPaths(panelId: PanelId): string[] {
		const store = panelStores[panelId];
		if (!store) return [];
		const state = get(store as { subscribe: (fn: (v: { selected: Set<string> }) => void) => () => void });
		return Array.from(state.selected);
	}
};

// Log state changes
if (typeof window !== 'undefined') {
	globalSelection.subscribe((state) => {});
}
