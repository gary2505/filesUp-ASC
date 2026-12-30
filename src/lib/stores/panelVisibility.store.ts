/**
 * panelVisibility.store.ts
 * Controls visibility of Sidebar and P1 (MyPC) panels
 * Used by: files-nav-bar.svelte (toggle button), Tab1Layout.svelte (conditional rendering)
 *
 * Toggle cycle:
 * State 0: Both visible (app default)
 * State 1: Sidebar hidden, P1 visible
 * State 2: Both hidden
 * State 3: Both visible (user explicitly restored after auto-hide)
 * State 4: Sidebar visible, P1 hidden
 *
 * Cycle: 0|3 → 1 → 2 → 1 → 0
 */
import { writable, derived, get } from 'svelte/store';
import { activePanel } from '$lib/features/tabs/active-panel-store';
import { p2ModeActions } from '$lib/stores/p2Mode.store';
import { llog } from '$lib/system/logging/llog';

export type PanelVisibilityState = 0 | 1 | 2 | 3 | 4;
const visibilityState = writable<PanelVisibilityState>(0);

// Track whether panels were auto-hidden for preview (so we can restore on close)
let _autoHiddenForPreview = false;

// Whether we're currently in preview mode (set by p3.store openPreview/closePreview)
let _inPreview = false;

// User's preferred panel layout during preview (persists across preview sessions)
// null = no preference (use auto-hide), 0|1|2|3 = user explicitly chose this during a preview
let _previewPanelPreference: PanelVisibilityState | null = null;

// The state to restore when leaving preview (captured before auto-hide)
let _stateBeforePreview: PanelVisibilityState = 0;
let _p2HiddenForPreview = false;

// Track whether panels were auto-hidden for P23 (so we can restore on close)
let _autoHiddenForP23 = false;

// Whether P23 is currently open
let _p23Open = false;

// User's preferred panel layout during P23 (persists across P23 sessions)
// null = no preference (use auto-hide), 0|1|2|3 = user explicitly chose this during P23
let _p23PanelPreference: PanelVisibilityState | null = null;

// The state to restore when closing P23 (captured before auto-hide)
let _stateBeforeP23: PanelVisibilityState = 0;

// Track whether panels were auto-hidden for the find/replace popup (so we can restore on close)
let _autoHiddenForSearch = false;

// Whether the find/replace popup is currently open (set by code-editor.svelte find widget)
let _searchOpen = false;

// The state to restore when closing the find/replace popup (captured before auto-hide)
let _stateBeforeSearch: PanelVisibilityState = 0;

// Derived stores for individual panel visibility
export const sidebarVisible = derived(visibilityState, ($state) => $state !== 1 && $state !== 2);
export const p1Visible = derived(visibilityState, ($state) => $state !== 2 && $state !== 4);

// Current state for button icon display
export const panelVisibilityState = derived(visibilityState, ($state) => $state);

function updateUserVisibility(update: (state: PanelVisibilityState) => PanelVisibilityState) {
	visibilityState.update((state) => {
		const next = update(state);
		if (next === state) return state;
		if (_inPreview) {
			_autoHiddenForPreview = false;
			_previewPanelPreference = next;
		}
		if (_p23Open) {
			_autoHiddenForP23 = false;
			_p23PanelPreference = next;
		}
		if (_searchOpen) _autoHiddenForSearch = false;
		return next;
	});
}

function hideP1(state: PanelVisibilityState): PanelVisibilityState {
	if (state === 1) return 2;
	if (state === 0 || state === 3) return 4;
	return state;
}

// Actions
export const panelVisibilityActions = {
	/**
	 * Cycle through visibility states:
	 * 0|3 → 1 (hide sidebar)
	 * 1 → 2 (hide P1)
	 * 2 → 1 (show P1)
	 * 1 → 0 (show sidebar)
	 * 4 → 3 (show P1 while keeping the sidebar visible)
	 */
	toggle: () => {
		updateUserVisibility((state) => {
			const direction = (window as any).__panelVisDirection ?? 'hiding';

			let next = state;
			if (state === 0 || state === 3) {
				// Both visible (default or user-set) → hide sidebar
				(window as any).__panelVisDirection = 'hiding';
				next = 1;
			} else if (state === 4) {
				next = 3;
			} else if (state === 1 && direction === 'hiding') {
				// Sidebar hidden → hide P1 too
				next = 2;
			} else if (state === 2) {
				// Both hidden → show P1
				(window as any).__panelVisDirection = 'showing';
				next = 1;
			} else if (state === 1 && direction === 'showing') {
				// P1 visible, sidebar hidden → show sidebar
				(window as any).__panelVisDirection = 'hiding';
				next = 0;
			}

			return next;
		});
	},
	toggleP1: () => updateUserVisibility((state) => {
		if (state === 4) return 3;
		if (state === 2) return 1;
		return hideP1(state);
	}),
	hideP1: () => updateUserVisibility(hideP1),
	showSidebar: () => updateUserVisibility((state) => {
		if (state === 1) return 3;
		if (state === 2) return 4;
		return state;
	}),
	hideP2: () => {
		p2Visible.set(false);
		const { currentPanelFocus, isP3Open } = activePanel.get();
		if (currentPanelFocus !== 'P2') return;
		if (isP3Open) activePanel.setFocus('P3');
		else if (get(p1Visible)) activePanel.setFocus('P1');
	},
	focusP2Files: () => {
		p2ModeActions.setFilesMode();
		p2Visible.set(true);
		activePanel.setFocus('P2');
	},

	// Reset to all visible (app default)
	showAll: () => {
		(window as any).__panelVisDirection = 'hiding';
		visibilityState.set(0);
	},

	// Show all (user explicitly restored)
	showAllUser: () => {
		(window as any).__panelVisDirection = 'hiding';
		visibilityState.set(3);
	},

	// Hide all
	hideAll: () => {
		(window as any).__panelVisDirection = 'showing';
		visibilityState.set(2);
	},

	// Direct state setter (e.g. for session restore)
	setState: (state: PanelVisibilityState) => {
		visibilityState.set(state);
	},

	/**
	 * Auto-hide side panels when opening preview.
	 * - If user has a saved preview preference → apply that instead
	 * - If state === 0 (default) and no preference → auto-hide to state 2
	 * - If state > 0 (user already changed before preview) → don't touch
	 */
	autoHideForPreview: () => {
		const wasAlreadyInPreview = _inPreview;
		_inPreview = true;
		visibilityState.update((state) => {
			// Only capture restore-point on the FIRST call; ignore duplicate openPreview calls
			if (!wasAlreadyInPreview) {
				_stateBeforePreview = state;
			}
			let next: PanelVisibilityState;

			if (_previewPanelPreference !== null) {
				// User previously set a preferred layout during preview — apply it
				next = _previewPanelPreference;
				return next;
			}

			if (state === 0) {
				// Default all-visible → auto-hide for more preview space
				_autoHiddenForPreview = true;
				next = 2;
				
				return next;
			}
			// User already changed visibility before preview — keep it
			return state;
		});
	},

	// Document rows open in P3 with the sidebar as the only visible navigation panel.
	focusDocumentPreview: () => {
		_autoHiddenForPreview = true;
		visibilityState.set(4);
		if (get(p2Visible)) {
			_p2HiddenForPreview = true;
			panelVisibilityActions.hideP2();
		}
	},

	/**
	 * Restore side panels after closing preview.
	 * - If auto-hidden (user didn't touch during preview) → restore pre-preview state
	 * - If user changed panels during preview → keep their choice (don't restore)
	 */
	restoreAfterPreview: () => {
		_inPreview = false;
		if (_p2HiddenForPreview) {
			_p2HiddenForPreview = false;
			p2Visible.set(true);
		}
		if (_autoHiddenForPreview) {
			_autoHiddenForPreview = false;
			(window as any).__panelVisDirection = 'hiding';
			visibilityState.set(_stateBeforePreview);
		} else {
		}
		// If user changed panels during preview (_autoHiddenForPreview=false),
		// keep current state — user's choice persists
	},

	/**
	 * Auto-hide side panels when opening P23 actions panel.
	 * - If user has a saved P23 preference → apply that instead
	 * - If state === 0 (default) and no preference → auto-hide to state 2
	 * - If state > 0 (user already changed before P23) → don't touch
	 */
	autoHideForP23: () => {
		_p23Open = true;
		visibilityState.update((state) => {
			_stateBeforeP23 = state;

			if (_p23PanelPreference !== null) {
				// User previously set a preferred layout during P23 — apply it
				return _p23PanelPreference;
			}

			if (state === 0) {
				// Default all-visible → auto-hide for more P23 space
				_autoHiddenForP23 = true;
				return 2;
			}
			// User already changed visibility before P23 — keep it
			return state;
		});
	},

	/**
	 * Restore side panels after closing P23 actions panel.
	 * - If auto-hidden (user didn't touch during P23) → restore pre-P23 state
	 * - If user changed panels during P23 → keep their choice (don't restore)
	 */
	restoreAfterP23: () => {
		_p23Open = false;
		if (_autoHiddenForP23) {
			_autoHiddenForP23 = false;
			(window as any).__panelVisDirection = 'hiding';
			visibilityState.set(_stateBeforeP23);
		}
		// If user changed panels during P23 (_autoHiddenForP23=false),
		// keep current state — user's choice persists
	},

	/**
	 * Auto-hide P1 when the editor find/replace popup opens (code-editor.svelte).
	 * Hides the side panels when P1 is visible.
	 */
	autoHideForSearch: () => {
		const firstOpen = !_searchOpen;
		_searchOpen = true;
		visibilityState.update((state) => {
			// Only capture restore-point on the FIRST call; ignore duplicate opens
			if (firstOpen) _stateBeforeSearch = state;
			if (state !== 2 && state !== 4) {
				_autoHiddenForSearch = true;
				return 2;
			}
			return state;
		});
	},

	/**
	 * Restore panels after closing the find/replace popup.
	 * - If auto-hidden (user didn't toggle during search) → restore pre-search state
	 * - If user toggled during search → keep their choice (no restore)
	 */
	restoreAfterSearch: () => {
		if (!_searchOpen) return;
		_searchOpen = false;
		if (_autoHiddenForSearch) {
			_autoHiddenForSearch = false;
			(window as any).__panelVisDirection = 'hiding';
			visibilityState.set(_stateBeforeSearch);
		}
	}
};

// 🔍 SEARCH: "p4 visibility" - P4 Tools panel visibility (hidden by default)
export const p4Visible = writable(false);

// 🔍 SEARCH: "p2 visibility" - P2 Files panel column (hidden via context menu "Close the panel"; re-open via files-nav-bar toggle)
export const p2Visible = writable(true);

