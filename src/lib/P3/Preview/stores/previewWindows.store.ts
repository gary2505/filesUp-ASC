/**
 * ═══════════════════════════════════════════════════════════════════════════════
 * FILE: src/lib/P3/stores/previewWindows.store.ts
 * ═══════════════════════════════════════════════════════════════════════════════
 *
 * USED BY:
 *   - src/lib/P3/PreviewWindow.svelte (window component)
 *   - src/lib/layout/AppLayout.svelte (renders windows)
 *   - src/lib/P2/contextMenu/contextMenuActions.ts (opens windows)
 *
 * PURPOSE:
 *   Manages state for floating preview windows (MDI-style).
 *   Supports multiple simultaneous preview windows with z-ordering.
 *
 * TRIGGER:
 *   - Context menu "Preview in New Window" action
 *   - openPreviewWindow(path) function call
 *
 * EVENT FLOW:
 *   1. User selects "Preview in New Window" from context menu
 *   2. contextMenuActions calls previewWindowsActions.open(path)
 *   3. Store creates new window entry with unique ID
 *   4. AppLayout subscribes to store and renders PreviewWindow components
 *   5. User interacts with window → actions update store
 *
 * FUNCTIONS:
 *   - open(path): Opens new preview window for file
 *   - close(id): Closes window by ID
 *   - focus(id): Brings window to front (updates z-index)
 *   - minimize(id): Toggles window minimized state
 *   - maximize(id): Toggles window maximized state
 *   - updateBounds(id, bounds): Updates and remembers panel preview bounds
 *
 * REPORT: MDI preview window state management with z-ordering support.
 * ═══════════════════════════════════════════════════════════════════════════════
 */

import { writable, derived, get } from 'svelte/store';
import { safeLocalStorageGet, safeLocalStorageRemove, safeLocalStorageSet } from '$lib/shared/safe-storage';
import { createDebugLogger } from '$lib/system/logging/unified-logger';
import { fileName } from '../../NavigationHistory/pathUtils';
import type { DropWorkspace } from '$lib/features/sidepanel/p0-panels.svelte';

const log = createDebugLogger('PreviewWindowsStore');
const SCOPE = 'store' as const;

// ═══════════════════════════════════════════════════════════════════════════════
// TYPES
// ═══════════════════════════════════════════════════════════════════════════════

type PreviewWorkspace = 'explorer' | 'documents';

export interface PreviewWindow {
	id: string;
	path: string;
	workspace: PreviewWorkspace;
	fromDocuments?: boolean;
	returnToWorkspace?: DropWorkspace;
	title: string;
	x: number;
	y: number;
	width: number;
	height: number;
	minimized: boolean;
	maximized: boolean;
	zIndex: number;
}

export type PreviewWindowBounds = Pick<PreviewWindow, 'x' | 'y' | 'width' | 'height'>;

interface PreviewWindowsState {
	windows: Map<string, PreviewWindow>;
	nextZIndex: number;
}

// ═══════════════════════════════════════════════════════════════════════════════
// DEFAULTS
// ═══════════════════════════════════════════════════════════════════════════════

const DEFAULT_WIDTH = 600;
const DEFAULT_HEIGHT = 500;
const WINDOW_OFFSET = 30; // Cascade offset for new windows
const BOUNDS_STORAGE_KEY = 'filesup-panel-preview-window-bounds';
let unsavedPanelBounds: PreviewWindowBounds | null | undefined;

// ═══════════════════════════════════════════════════════════════════════════════
// STORE
// ═══════════════════════════════════════════════════════════════════════════════

const initialState: PreviewWindowsState = {
	windows: new Map(),
	nextZIndex: 100
};

const _state = writable<PreviewWindowsState>(initialState);

// ═══════════════════════════════════════════════════════════════════════════════
// DERIVED STORES
// ═══════════════════════════════════════════════════════════════════════════════

/** Array of all preview windows (for rendering) */
export const previewWindows = derived(_state, (s) => Array.from(s.windows.values()));

/** Count of open windows */
export const previewWindowCount = derived(_state, (s) => s.windows.size);

/** Check if a specific file is already open in the workspace */
export const isFileOpen = (path: string, workspace: PreviewWorkspace = 'explorer') =>
	derived(_state, (s) => {
		for (const w of s.windows.values()) {
			if (w.path === path && w.workspace === workspace) return true;
		}
		return false;
	});

// ═══════════════════════════════════════════════════════════════════════════════
// ACTIONS
// ═══════════════════════════════════════════════════════════════════════════════

function generateId(): string {
	return `pw-${Date.now()}-${Math.random().toString(36).substr(2, 9)}`;
}

function readPanelBounds(): PreviewWindowBounds | undefined {
	const saved = unsavedPanelBounds === undefined
		? safeLocalStorageGet<PreviewWindowBounds | null>(BOUNDS_STORAGE_KEY, null)
		: unsavedPanelBounds;
	if (saved && Number.isFinite(saved.x) && Number.isFinite(saved.y) &&
		Number.isFinite(saved.width) && saved.width > 0 &&
		Number.isFinite(saved.height) && saved.height > 0) {
		return saved;
	}
}

export function panelPreviewMaxY(): number {
	return Math.max(0, window.innerHeight - 56);
}

function defaultPanelBounds(): PreviewWindowBounds {
	const width = window.innerWidth / 2;
	const y = document.getElementById('app-tab-bar')?.getBoundingClientRect().bottom ?? 0;
	const height = Math.min(window.innerHeight * 0.9, window.innerHeight - y);
	return { x: (window.innerWidth - width) / 2, y, width, height };
}

function initialBounds(state: PreviewWindowsState, fromDocuments: boolean): PreviewWindowBounds {
	if (!fromDocuments && typeof window !== 'undefined') {
		const saved = readPanelBounds();
		if (saved) {
			return {
				x: Math.max(0, Math.min(saved.x, window.innerWidth - 100)),
				y: Math.max(0, Math.min(saved.y, panelPreviewMaxY())),
				width: Math.min(saved.width, window.innerWidth),
				height: Math.min(saved.height, window.innerHeight)
			};
		}

		return defaultPanelBounds();
	}

	// Cascade document previews.
	const count = state.windows.size;
	return {
		x: 100 + ((count * WINDOW_OFFSET) % 200),
		y: 80 + ((count * WINDOW_OFFSET) % 150),
		width: DEFAULT_WIDTH,
		height: DEFAULT_HEIGHT
	};
}

export const previewWindowsActions = {
	replacePath(id: string, currentPath: string, nextPath: string): void {
		const state = get(_state);
		const window = state.windows.get(id);
		if (!window || window.minimized || window.path !== currentPath || currentPath === nextPath) return;
		const windows = new Map(state.windows);
		windows.set(id, { ...window, path: nextPath, title: fileName(nextPath) });
		_state.set({ ...state, windows });
	},

	/**
	 * Open a new preview window for a file
	 */
	open(path: string, fromDocuments = false, workspace: PreviewWorkspace = 'explorer',
		returnToWorkspace: DropWorkspace | undefined = fromDocuments ? 'documents' : undefined): string {
		log.info(SCOPE, 'open', 'Opening preview window', { path });

		const state = get(_state);

		// Reuse the window for this file in the same workspace and preview mode.
		for (const [id, w] of state.windows) {
			if (w.workspace === workspace && w.path === path && Boolean(w.fromDocuments) === fromDocuments) {
				if (w.minimized || w.returnToWorkspace !== returnToWorkspace) {
					_state.update((state) => ({ ...state, windows: new Map(state.windows).set(id, { ...w, minimized: false, returnToWorkspace }) }));
				}
				log.debug(SCOPE, 'open', 'File already open, focusing existing window', { id });
				this.focus(id);
				return id;
			}
		}

		const id = generateId();
		const bounds = initialBounds(state, fromDocuments);

		const newWindow: PreviewWindow = {
			id,
			path,
			workspace,
			fromDocuments,
			returnToWorkspace,
			title: fileName(path),
			...bounds,
			minimized: false,
			maximized: false,
			zIndex: state.nextZIndex
		};

		_state.update((s) => {
			const windows = new Map(s.windows);
			windows.set(id, newWindow);
			return {
				windows,
				nextZIndex: s.nextZIndex + 1
			};
		});

		log.debug(SCOPE, 'open', 'Preview window opened', { id, path, x: bounds.x, y: bounds.y });
		return id;
	},

	/**
	 * Close a preview window
	 */
	close(id: string): void {
		log.info(SCOPE, 'close', 'Closing preview window', { id });

		_state.update((s) => {
			const windows = new Map(s.windows);
			windows.delete(id);
			return { ...s, windows };
		});
	},

	/**
	 * Bring window to front (focus)
	 */
	focus(id: string): void {
		_state.update((s) => {
			const window = s.windows.get(id);
			if (!window) return s;

			const windows = new Map(s.windows);
			windows.set(id, { ...window, zIndex: s.nextZIndex });

			return {
				windows,
				nextZIndex: s.nextZIndex + 1
			};
		});

		log.debug(SCOPE, 'focus', 'Window focused', { id });
	},

	/**
	 * Toggle minimized state
	 */
	minimize(id: string): void {
		_state.update((s) => {
			const window = s.windows.get(id);
			if (!window) return s;

			const windows = new Map(s.windows);
			windows.set(id, { ...window, minimized: !window.minimized });

			return { ...s, windows };
		});

		log.debug(SCOPE, 'minimize', 'Window minimize toggled', { id });
	},

	/**
	 * Toggle maximized state
	 */
	maximize(id: string): void {
		_state.update((s) => {
			const window = s.windows.get(id);
			if (!window) return s;

			const windows = new Map(s.windows);
			windows.set(id, { ...window, maximized: !window.maximized });

			return { ...s, windows };
		});

		log.debug(SCOPE, 'maximize', 'Window maximize toggled', { id });
	},

	/**
	 * Update window bounds after dragging or resizing
	 */
	updateBounds(id: string, bounds: PreviewWindowBounds): void {
		_state.update((s) => {
			const preview = s.windows.get(id);
			if (!preview || preview.maximized) return s;
			if (preview.x === bounds.x && preview.y === bounds.y &&
				preview.width === bounds.width && preview.height === bounds.height) return s;

			if (!preview.fromDocuments) {
				unsavedPanelBounds = safeLocalStorageSet(BOUNDS_STORAGE_KEY, bounds) ? undefined : bounds;
			}

			const windows = new Map(s.windows);
			windows.set(id, { ...preview, ...bounds });

			return { ...s, windows };
		});
	},

	resetBounds(id: string): void {
		_state.update((s) => {
			const preview = s.windows.get(id);
			if (!preview || preview.fromDocuments) return s;

			unsavedPanelBounds = safeLocalStorageRemove(BOUNDS_STORAGE_KEY) ? undefined : null;
			const windows = new Map(s.windows);
			windows.set(id, { ...preview, ...defaultPanelBounds(), minimized: false, maximized: false });
			return { ...s, windows };
		});
	},

	/**
	 * Close all preview windows
	 */
	closeAll(): void {
		log.info(SCOPE, 'closeAll', 'Closing all preview windows');
		_state.set(initialState);
	}
};

// ═══════════════════════════════════════════════════════════════════════════════
// EXPORTS
// ═══════════════════════════════════════════════════════════════════════════════

export default {
	windows: previewWindows,
	count: previewWindowCount,
	isFileOpen,
	actions: previewWindowsActions
};
