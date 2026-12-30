import { uiMessage } from '$lib/features/languages/i18n';
/**
 * ═══════════════════════════════════════════════════════════════════════════════
 * P3 Panel Store - Independent State Management for Dual-Mode Panel
 * ═══════════════════════════════════════════════════════════════════════════════
 *
 * PURPOSE:
 * Manages all state for P3 panel which operates in two modes:
 * - Browse Mode: Full file browser (mirrors P2 functionality)
 * - Preview Mode: File preview (CodeMirror editor, media viewers)
 *
 * INDEPENDENCE:
 * P3 navigates independently from P2. Each panel maintains its own:
 * - Current path and navigation history
 * - Selection state
 * - View mode (list/grid/details)
 * - Sort/group settings
 *
 * TRIGGERS:
 * - User clicks mode toggle button in P3 navbar
 * - Double-click on file in P2 opens preview in P3
 * - "Open Preview" context menu item in P2
 *
 * ═══════════════════════════════════════════════════════════════════════════════
 */

import { writable, derived, get } from 'svelte/store';
import { preview } from '$lib/settings/registry';
import { isAppRefreshing } from '$lib/system/operations/restoration-context';
import type { ViewMode, IconSize } from '$lib/P3/store/view.store';
import type { SortKey, Direction } from '$lib/P3/store/sortGroup.store';
import { createDebugLogger } from '$lib/system/logging/unified-logger';
import { activePanel } from '$lib/features/tabs/active-panel-store';
import { llog } from '$lib/system/logging/llog';
import { kindOf } from '$lib/P3/Preview/filetypes';
import { imageParentFolder } from '$lib/P3/Preview/image-trash';
import { order as p2Order } from '$lib/P2/store/tree.order';
import { tree as p2Tree } from '$lib/P2/store/tree.store';
import { isFilesMode } from '$lib/stores/p2Mode.store';
import { deletedItems } from '$lib/shared/deletedItems.store';
import { pathEq } from '$lib/shared/path-id';
import { basename } from '$lib/shared/paths';
import type { FileRef } from '$lib/shared/core-types';
import { naturalCompare } from '$lib/folderTree/sort/buckets';
import { listDir } from '$lib/tauri/fs';
import { panelVisibilityActions, p1Visible, p2Visible } from '$lib/stores/panelVisibility.store';
import { closeRotateMenu } from '$lib/P3/Preview/rotate-menu.store';
import { invoke } from '@tauri-apps/api/core';
import { showSnackbar } from '$lib/features/ui/snackbar.store';
import { appSettings } from '$lib/features/settings/settings-store';
import { closeCropToolbar } from '$lib/P3/Preview/crop-toolbar.store';
import { recentHistory } from '$lib/recent/recent-history.service';
import type { HomeDocument } from '$lib/features/sidepanel/p0-panels.svelte';
import { documentRoute } from '$lib/office-v1-2/documents/model';

const log = createDebugLogger('P3Store');
const SCOPE = 'store' as const;

// ═══════════════════════════════════════════════════════════════════════════════
// TYPES
// ═══════════════════════════════════════════════════════════════════════════════

export type P3Mode = 'browse' | 'preview';

export interface P3ViewState {
	mode: ViewMode;
	size: IconSize;
}

export interface P3SortState {
	sortKey: SortKey;
	direction: Direction;
}

export type PreviewSource = 'P2' | 'P3' | HomeDocument | null;

export interface P3State {
	/** Current panel mode: browse (file browser) or preview (file viewer) */
	panelMode: P3Mode;

	/** Current folder path (for browse mode) */
	currentPath: string | null;

	/** File path being previewed (for preview mode) */
	previewPath: string | null;
	emptyAfterImageDelete?: boolean;

	/** P3 browse path saved before entering preview (restored on close) */
	prePreviewPath: string | null;
	/** Whether P3 was hidden when the preview opened */
	previewOpenedPanel?: boolean;

	/** Which panel or home workspace opened the preview */
	previewSource: PreviewSource;

	/** View settings (list/grid/details, icon size) */
	view: P3ViewState;

	/** Sort settings */
	sort: P3SortState;

	/** Whether P3 panel is visible */
	visible: boolean;

	/** Navigation key - incremented on every openFolder to force refresh */
	navigationKey: number;

	/** Which PDF viewer version to use ('v1' = pdf-workspace, 'v2' = pdf-js-v2) */
	pdfViewer: 'v1' | 'v2';
	pdfCommandDraft?: { text: string };
}

// ═══════════════════════════════════════════════════════════════════════════════
// DEFAULTS
// ═══════════════════════════════════════════════════════════════════════════════

const HARD_DEFAULTS: P3State = {
	panelMode: 'preview',
	currentPath: null,
	previewPath: null,
	prePreviewPath: null,
	previewSource: null,
	view: {
		mode: 'list',
		size: 'medium'
	},
	sort: {
		sortKey: 'name',
		direction: 'asc'
	},
	visible: true,
	navigationKey: 0,
	pdfViewer: 'v1'
};

// ═══════════════════════════════════════════════════════════════════════════════
// PERSISTENCE
// ═══════════════════════════════════════════════════════════════════════════════

const STORAGE_KEY = 'p3State'; // settings.ts key

// loadState removed — replaced by async hydration via getSetting

function saveState(state: P3State) {
	const persist = {
		panelMode: HARD_DEFAULTS.panelMode,
		currentPath: state.currentPath,
		previewPath: null,
		prePreviewPath: null,
		previewSource: null,
		view: state.view,
		sort: state.sort,
		visible: state.visible,
		navigationKey: state.navigationKey
	};
	void preview.saveSession({ p3State: persist });
}

// Debounce localStorage writes — only persist when browse-relevant fields change
let _lastPersistHash = '';

function maybeSaveState(state: P3State) {
	if (isAppRefreshing()) return;
	const hash = `${state.currentPath}|${state.view.mode}|${state.view.size}|${state.sort.sortKey}|${state.sort.direction}|${state.visible}|${state.navigationKey}`;
	if (hash === _lastPersistHash) return;
	_lastPersistHash = hash;
	saveState(state);
}

// ═══════════════════════════════════════════════════════════════════════════════
// MAIN STORE
// ═══════════════════════════════════════════════════════════════════════════════

// 🔍 SEARCH: p3 store state management via preview module session
// CRITICAL for next agent: async hydrate on init, fire-and-forget saveSession on writes
const _state = writable<P3State>({ ...HARD_DEFAULTS });

export const p3SessionReady = (async () => {
	try {
		const sf = await preview.loadSession();
		const stored = (sf.p3State as Partial<P3State>) ?? null;
		if (stored && typeof stored === 'object') {
			const validModes: P3Mode[] = ['browse', 'preview'];
			const validViewModes: ViewMode[] = ['grid', 'list', 'details'];
			const validSizes: IconSize[] = ['small', 'medium', 'large'];
			const validSortKeys: SortKey[] = ['name', 'dateModified', 'size', 'type', 'dateCreated'];
			const validDirections: Direction[] = ['asc', 'desc'];
			_state.set({
				panelMode: validModes.includes(stored.panelMode as P3Mode) ? (stored.panelMode as P3Mode) : HARD_DEFAULTS.panelMode,
				currentPath: typeof stored.currentPath === 'string' ? stored.currentPath : null,
				previewPath: typeof stored.previewPath === 'string' ? stored.previewPath : null,
				prePreviewPath: typeof stored.prePreviewPath === 'string' ? stored.prePreviewPath : null,
				previewSource: (stored.previewSource === 'P2' || stored.previewSource === 'P3') ? stored.previewSource : null,
				view: {
					mode: validViewModes.includes(stored.view?.mode as ViewMode) ? stored.view!.mode : HARD_DEFAULTS.view.mode,
					size: validSizes.includes(stored.view?.size as IconSize) ? stored.view!.size : HARD_DEFAULTS.view.size
				},
				sort: {
					sortKey: validSortKeys.includes(stored.sort?.sortKey as SortKey) ? stored.sort!.sortKey : HARD_DEFAULTS.sort.sortKey,
					direction: validDirections.includes(stored.sort?.direction as Direction) ? stored.sort!.direction : HARD_DEFAULTS.sort.direction
				},
				visible: typeof stored.visible === 'boolean' ? stored.visible : HARD_DEFAULTS.visible,
				navigationKey: typeof stored.navigationKey === 'number' ? stored.navigationKey : 0,
				pdfViewer: 'v1'
			});
		}
	} catch { /* keep defaults */ }
	_state.subscribe(maybeSaveState);
})();

let _lastOpenPreviewPath: string | null = null;
let _lastOpenPreviewSource: PreviewSource = null;
let _lastOpenPreviewAt = 0;

export const p3State = _state;

// ═══════════════════════════════════════════════════════════════════════════════
// DERIVED STORES
// ═══════════════════════════════════════════════════════════════════════════════

/** Current panel mode */
export const p3Mode = derived(_state, (s) => s.panelMode);

/** Current browse path */
export const p3CurrentPath = derived(_state, (s) => s.currentPath);

/** Current preview file path */
export const p3PreviewPath = derived(_state, (s) => s.previewPath);
export const p3PreviewImagePath = derived(_state, (s) =>
	s.visible && s.panelMode === 'preview' && s.previewPath && kindOf(s.previewPath) === 'image'
		? s.previewPath
		: null
);
export const p3EmptyAfterImageDelete = derived(_state, (s) => !s.previewPath && !!s.emptyAfterImageDelete);

export type PreviewNeighbors = { previous?: FileRef; next?: FileRef };

export function selectFileAfterDelete(files: readonly FileRef[], deletedPath: string, neighbors?: PreviewNeighbors | null): FileRef | undefined {
	const remaining = files.filter((file) => !pathEq(file.path, deletedPath));
	for (const neighbor of [neighbors?.next, neighbors?.previous]) {
		if (!neighbor) continue;
		const match = remaining.find((file) => pathEq(file.path, neighbor.path));
		if (match) return match;
	}
	const deletedName = basename(deletedPath);
	return remaining.find((file) => naturalCompare(file.name, deletedName) > 0) ?? remaining.at(-1);
}

export const p2PreviewImages = derived(
	[p2Visible, isFilesMode, p2Order, deletedItems],
	([$visible, $filesMode, $order, $deleted]) => {
		const files: FileRef[] = [];
		if (!$visible || !$filesMode) return files;
		const { nodes } = p2Tree.get();
		for (const id of $order.visible) {
			const item = nodes[id]?.item;
			if (!item || !('kind' in item) || item.kind !== 'file' || kindOf(item.path) !== 'image') continue;
			if (!deletedItems.isDeleted(item.path, $deleted)) files.push(item);
		}
		return files;
	}
);

/** Preview source panel */
export const p3PreviewSource = derived(_state, (s) => s.previewSource);

/** View mode (list/grid/details) */
export const p3ViewMode = derived(_state, (s) => s.view.mode);

/** Icon size */
export const p3IconSize = derived(_state, (s) => s.view.size);

/** Sort key */
export const p3SortKey = derived(_state, (s) => s.sort.sortKey);

/** Sort direction */
export const p3SortDirection = derived(_state, (s) => s.sort.direction);

/** Panel visibility */
export const p3Visible = derived(_state, (s) => s.visible);

/** Navigation key - forces refresh even when path doesn't change */
export const p3NavigationKey = derived(_state, (s) => s.navigationKey);

/** Which PDF viewer is active: 'v1' (pdf-workspace) or 'v2' (pdf-js-v2) */
export const p3PdfViewer = derived(_state, (s) => s.pdfViewer);
export const p3PdfCommandDraft = derived(_state, (s) => s.pdfCommandDraft);

/**
 * DOM-focus request for the preview content. activePanel.setFocus only flips
 * visual panel state; openers that want the keyboard IN the preview (e.g. P2
 * Recent file open) bump this tick and P3-preview focuses editor/root in reply.
 */
export const previewFocusTick = writable(0);

/**
 * Full-screen open request. P2/P3 file lists (Space key on the selected file row)
 * bump this right BEFORE opening a preview so the file lands directly in full
 * screen mode. The P3-preview instance showing p3PreviewPath consumes it (shared
 * handledFullModeTick counter in P3-preview.svelte, same pattern as previewFocusTick).
 */
export const previewFullModeTick = writable(0);

function previewOrigin(state: P3State) {
	return {
		prePreviewPath: state.panelMode === 'browse' ? state.currentPath : state.prePreviewPath,
		previewOpenedPanel: state.previewOpenedPanel ?? !state.visible
	};
}

// ═══════════════════════════════════════════════════════════════════════════════
// ACTIONS
// ═══════════════════════════════════════════════════════════════════════════════

export const p3Actions = {
	/**
	 * Switch between browse and preview modes
	 */
	setMode(mode: P3Mode) {
		log.info(SCOPE, 'setMode', 'Switching P3 mode', { mode });
		_state.update((s) => ({ ...s, panelMode: mode }));
	},

	/**
	 * Toggle between browse and preview modes
	 */
	toggleMode() {
		_state.update((s) => {
			const newMode: P3Mode = s.panelMode === 'browse' ? 'preview' : 'browse';
			log.info(SCOPE, 'toggleMode', 'Toggling P3 mode', { from: s.panelMode, to: newMode });
			return { ...s, panelMode: newMode, emptyAfterImageDelete: false };
		});
	},

	/**
	 * Navigate to a folder (browse mode)
	 */
	navigateTo(path: string) {
		log.info(SCOPE, 'navigateTo', 'Navigating to folder', { path });
		_state.update((s) => ({ ...s, currentPath: path }));
	},

	/**
	 * Clear P3 to the empty state (no browse path, no preview).
	 * Used when switching to a tab whose P3 has no paths (e.g. a new tab).
	 * Pure state update: no focus steal, no side-panel auto-hide.
	 */
	resetToEmpty() {
		log.info(SCOPE, 'resetToEmpty', 'Resetting P3 to empty state');
		_state.update((s) => ({
			...s,
			panelMode: 'browse' as P3Mode,
			currentPath: null,
			previewPath: null,
			emptyAfterImageDelete: false,
			prePreviewPath: null,
			previewOpenedPanel: undefined,
			previewSource: null,
			navigationKey: s.navigationKey + 1
		}));
	},

	/**
	 * Restore a saved P3 state without side effects (no focus steal, no
	 * recent-history entry, no panel auto-hide — unlike openPreview).
	 * Used by per-tab path restore on explorer tab switch.
	 */
	restoreState(patch: { currentPath: string | null; previewPath: string | null; panelMode: P3Mode }) {
		log.info(SCOPE, 'restoreState', 'Restoring P3 state for tab switch', { ...patch });
		_state.update((s) => ({
			...s,
			panelMode: patch.panelMode,
			currentPath: patch.currentPath,
			previewPath: patch.previewPath,
			emptyAfterImageDelete: false,
			pdfCommandDraft: undefined,
			prePreviewPath: null,
			previewOpenedPanel: undefined,
			previewSource: null,
			navigationKey: s.navigationKey + 1
		}));
	},

	/**
	 * Open file for preview (switches to preview mode)
	 */
	openPreview(path: string, source: PreviewSource = null, pdfCommand?: string) {
		const now = Date.now();
		if (!pdfCommand && _lastOpenPreviewPath === path && _lastOpenPreviewSource === source && now - _lastOpenPreviewAt < 150 && get(p3PreviewPath) === path) {
			
			return;
		}
		_lastOpenPreviewPath = path;
		_lastOpenPreviewSource = source;
		_lastOpenPreviewAt = now;
		log.info(SCOPE, 'openPreview', 'Opening file preview', { path, source });
		// 🕐 CHANGED: 2026-11-20 00:00 — record file open in Recent history.
		// CRITICAL for future agents: openPreview/openPdfV2 are the funnel for ALL
		// in-app double-click file opens (P2, P3 and the Recent view). syncPreviewPath
		// must stay unrecorded — passive single-click sync is not an "open".
		recentHistory.recordOpen(path, false);
		_state.update((s) => {
			const newState = {
				...s,
				...previewOrigin(s),
				panelMode: 'preview' as P3Mode,
				previewPath: path,
				emptyAfterImageDelete: false,
				previewSource: source ?? (s.previewSource === 'P2' || s.previewSource === 'P3' ? s.previewSource : null),
				visible: true,
				pdfViewer: 'v1' as const,
				pdfCommandDraft: pdfCommand ? { text: pdfCommand } : undefined
			};
				activePanel.setP3Open(true);
				activePanel.setFocus('P3');
				return newState;
			});
			previewFocusTick.update((n) => n + 1);
			// Auto-hide side panels to give more space to P2+P3 preview
		panelVisibilityActions.autoHideForPreview();
		// The document details view handles its own file reads.
		if (source === 'documents' && documentRoute(path) !== 'preview') return;
		// 🔍 SEARCH: "preview size guard" - warn immediately on file click, before P3-preview.svelte even mounts
		void (async () => {
			try {
				const kind = kindOf(path);
				if (kind === 'pdf') return; // PDF.js lazy-renders large documents — no size block
				const info = await invoke<{ size: number }>('get_file_info', { path });
				const s = get(appSettings);
				const m = (s as any)?.limitsMB || { text: 5, image: 50, video: 200, audio: 200, pdf: 50 };
				const lim = (kind === 'image' ? m.image : kind === 'video' ? m.video : kind === 'audio' ? m.audio : m.text) * 1024 * 1024;
				if (info.size > lim) {
					const mb = (info.size / (1024 * 1024)).toFixed(1);
					const name = path.split(/[\\/]/).pop() ?? '';
					showSnackbar({ message: uiMessage("ui.copy.is_too_large_to_preview_mb" /* {value1} is too large to preview ({value2} MB). */, "{value1} is too large to preview ({value2} MB).", { value1: (name), value2: (mb) }), kind: 'warning', actionLabel: uiMessage("ui.copy.open_externally" /* Open Externally */, "Open Externally"), onAction: () => { void invoke('open_with_default_app', { path }); }, timeoutMs: 8000 });
					// CRITICAL for next agent: revert to browse — don't show preview error panel for too-large files
					p3Actions.closePreview();
				}
			} catch { /* ignore — P3-preview.svelte will show its own error panel */ }
		})();
	},

	// 🔍 SEARCH: "pdf-v2 open action" - opens PDF in v2 viewer for default tree open flows while explicit menu actions can still force legacy v1.
	openPdfV2(path: string, source: PreviewSource = null) {
		// 🕐 CHANGED: 2026-11-20 00:00 — record file open in Recent history
		recentHistory.recordOpen(path, false);
		_state.update((s) => {
			return {
				...s,
				...previewOrigin(s),
				panelMode: 'preview' as P3Mode,
				previewPath: path,
				emptyAfterImageDelete: false,
				previewSource: source,
				visible: true,
				pdfViewer: 'v2' as const,
				pdfCommandDraft: undefined
			};
		});
		activePanel.setP3Open(true);
		activePanel.setFocus('P3');
		panelVisibilityActions.autoHideForPreview();
	},

	/**
	 * Update preview path without stealing keyboard focus (used for passive sync from P2)
	 */
	syncPreviewPath(path: string | null, source: PreviewSource = null) {
		log.info(SCOPE, 'syncPreviewPath', 'Syncing preview path without focus change', {
			path: path ?? undefined,
			source
		});
		_state.update((s) => {
			return {
				...s,
				...previewOrigin(s),
				panelMode: 'preview' as P3Mode,
				previewPath: path,
				emptyAfterImageDelete: false,
				pdfCommandDraft: path === s.previewPath ? s.pdfCommandDraft : undefined,
				previewSource: source ?? (s.previewSource === 'P2' || s.previewSource === 'P3' ? s.previewSource : null),
				visible: true
			};
		});
		activePanel.setP3Open(true);
		if (path) {
			panelVisibilityActions.autoHideForPreview();
		}
	},

	/**
	 * Close preview and return to browser mode
	 */
	closePreview({ restoreVisibility = false } = {}) {
		const s = get(_state);
		const restorePath = s.prePreviewPath;
		log.info(SCOPE, 'closePreview', 'Closing preview, restoring', { restorePath });
		_state.update((st) => ({
			...st,
			panelMode: 'browse' as P3Mode,
			previewPath: null,
			emptyAfterImageDelete: false,
			pdfCommandDraft: undefined,
			prePreviewPath: null,
			previewOpenedPanel: undefined,
			previewSource: null,
			// Restore the P3 browse path and bump navigationKey to force refresh
			currentPath: restorePath ?? st.currentPath,
			navigationKey: restorePath ? st.navigationKey + 1 : st.navigationKey
		}));
		if (restoreVisibility && s.previewOpenedPanel) p3Actions.setVisible(false);
		// Restore side panels if we auto-hid them
		panelVisibilityActions.restoreAfterPreview();
		// Close floating toolbars (rotate/crop) that belong to preview mode
		closeRotateMenu();
		closeCropToolbar();
	},

	/**
	 * Clear preview file but stay in preview mode (empty state after deleting last file)
	 */
	clearPreviewFile(emptyAfterImageDelete = false) {
		log.info(SCOPE, 'clearPreviewFile', 'Clearing preview file — no more files in folder');
		_state.update((s) => ({ ...s, previewPath: null, emptyAfterImageDelete, pdfCommandDraft: undefined }));
	},

	finishImageDelete(deletedPath: string, nextPath: string | undefined, fromPreview: boolean) {
		if (get(p3PreviewPath) !== deletedPath) return;
		if (nextPath) {
			p3Actions.replacePreviewPath(deletedPath, nextPath);
			if (fromPreview) {
				activePanel.setFocus('P3');
				p3Actions.requestPreviewFocus();
			}
			return;
		}
		p3Actions.closePreview({ restoreVisibility: true });
		panelVisibilityActions.focusP2Files();
	},

	/**
	 * List same-kind previewable files in the folder of the currently previewed file.
	 * Nav arrows stay within the current kind: image view flips images only
	 * (folders and non-image files are skipped); pdf view flips pdfs, etc.
	 */
	async listSameKindSiblings(previewPath: string, imageOrder?: readonly FileRef[]): Promise<{ files: FileRef[]; parentDir: string | null }> {
		const parentDir = imageParentFolder(previewPath);
		if (!parentDir) return { files: [], parentDir: null };

		const currentKind = kindOf(previewPath);
		if (currentKind === 'image') {
			const files = (imageOrder ?? get(p2PreviewImages))
				.filter((file) => pathEq(imageParentFolder(file.path), parentDir));
			if (files.some((file) => pathEq(file.path, previewPath))) return { files, parentDir };
		}

		const items = await listDir(parentDir, 'P3');
		const deleted = get(deletedItems);
		const files = items
			.filter((f) => f.kind !== 'folder' && !deletedItems.isDeleted(f.path, deleted) &&
				(currentKind === 'unknown' ? kindOf(f.path) !== 'unknown' : kindOf(f.path) === currentKind))
			.sort((a, b) => naturalCompare(a.name, b.name));
		return { files, parentDir };
	},

	async getPreviewNeighbors(path: string, imageOrder?: readonly FileRef[]): Promise<PreviewNeighbors> {
		const { files } = await p3Actions.listSameKindSiblings(path, imageOrder);
		const index = files.findIndex((file) => pathEq(file.path, path));
		return index < 0 ? {} : { previous: files[index - 1], next: files[index + 1] };
	},

	async findPreviewSibling(path: string, direction: 1 | -1): Promise<FileRef | undefined> {
		const neighbors = await p3Actions.getPreviewNeighbors(path);
		return direction === -1 ? neighbors.previous : neighbors.next;
	},

	async findImageAfterDelete(deletedPath: string, neighbors?: PreviewNeighbors | null): Promise<FileRef | undefined> {
		const { files } = await p3Actions.listSameKindSiblings(deletedPath, []);
		return selectFileAfterDelete(files, deletedPath, neighbors);
	},

	replacePreviewPath(currentPath: string, nextPath: string) {
		const state = get(_state);
		if (state.panelMode !== 'preview' || state.previewPath !== currentPath || pathEq(currentPath, nextPath)) return;
		_state.set({ ...state, previewPath: nextPath });
	},

	/**
	 * Navigate to the next/previous same-kind previewable file in the same folder
	 */
	async previewSibling(direction: 1 | -1) {
		const s = get(_state);
		if (s.panelMode !== 'preview' || !s.previewPath) return;

		try {
			const next = await p3Actions.findPreviewSibling(s.previewPath, direction);
			if (next) p3Actions.replacePreviewPath(s.previewPath, next.path);
		} catch (err) {
			log.error(SCOPE, 'previewSibling', 'Failed to list directory', { error: err });
		}
	},

	/**
	 * Jump to the first same-kind previewable file in the current folder (Home key)
	 */
	async previewFirst() {
		const s = get(_state);
		if (s.panelMode !== 'preview' || !s.previewPath) return;
		try {
			const { files } = await p3Actions.listSameKindSiblings(s.previewPath);
			if (files.length === 0) return;
			_state.update((st) => ({ ...st, previewPath: files[0].path }));
		} catch (err) {
			log.error(SCOPE, 'previewFirst', 'Failed to list directory', { error: err });
		}
	},

	/**
	 * Jump to the last same-kind previewable file in the current folder (End key)
	 */
	async previewLast() {
		const s = get(_state);
		if (s.panelMode !== 'preview' || !s.previewPath) return;
		try {
			const { files } = await p3Actions.listSameKindSiblings(s.previewPath);
			if (files.length === 0) return;
			_state.update((st) => ({ ...st, previewPath: files[files.length - 1].path }));
		} catch (err) {
			log.error(SCOPE, 'previewLast', 'Failed to list directory', { error: err });
		}
	},

	/**
	 * Open folder in P3 browser mode (folder tree view)
	 */
	openFolder(path: string, options: { stealFocus?: boolean } = {}) {
		const prevState = get(_state);
		const prevPath = prevState.currentPath;
		const prevKey = prevState.navigationKey;
		const newKey = prevKey + 1;
		const { stealFocus = true } = options;

		log.info(SCOPE, 'openFolder', 'Opening folder in P3', {
			path,
			prevPath,
			prevKey,
			newKey,
			stealFocus
		});

		_state.update((s) => {
			const newState = {
				...s,
				panelMode: 'browse' as P3Mode,
				currentPath: path,
				previewPath: null,
				emptyAfterImageDelete: false,
				previewOpenedPanel: undefined,
				previewSource: null,
				visible: true,
				navigationKey: newKey // Always increment to force refresh
			};
			return newState;
		});

		// 🔍 SEARCH: "P3 restore without focus steal" | "openFolder stealFocus"
		// CRITICAL for next agent: session restore must be able to reopen P3 browse state without changing the user's active keyboard panel; only user-triggered openFolder calls should steal focus.
		activePanel.setP3Open(true);
		if (stealFocus) {
			activePanel.setFocus('P3');
		}
	},

	/**
	 * Ask P3-preview to move DOM focus into the preview content (editor caret,
	 * or the preview root for non-editor kinds). No-op when P3 is closed.
	 */
	requestPreviewFocus() {
		previewFocusTick.update((n) => n + 1);
	},

	/**
	 * Ask the next preview open to land directly in FULL SCREEN mode (P2/P3
	 * file-list Space key). Call BEFORE openPreview/openPdfV2.
	 */
	requestPreviewFullMode() {
		previewFullModeTick.update((n) => n + 1);
	},

	/**
	 * Set view mode (list/grid/details)
	 */
	setViewMode(mode: ViewMode) {
		log.debug(SCOPE, 'setViewMode', 'Setting view mode', { mode });
		_state.update((s) => ({
			...s,
			view: { ...s.view, mode }
		}));
	},

	/**
	 * Set icon size
	 */
	setIconSize(size: IconSize) {
		log.debug(SCOPE, 'setIconSize', 'Setting icon size', { size });
		_state.update((s) => ({
			...s,
			view: { ...s.view, size }
		}));
	},

	/**
	 * Set sort key and direction
	 */
	setSort(sortKey: SortKey, direction?: Direction) {
		_state.update((s) => {
			const newDirection =
				direction ??
				(s.sort.sortKey === sortKey ? (s.sort.direction === 'asc' ? 'desc' : 'asc') : 'asc');
			log.debug(SCOPE, 'setSort', 'Setting sort', { sortKey, direction: newDirection });
			return {
				...s,
				sort: { sortKey, direction: newDirection }
			};
		});
	},

	/**
	 * Toggle panel visibility
	 */
	toggleVisibility() {
		_state.update((s) => {
			const newVisible = !s.visible;
			log.debug(SCOPE, 'toggleVisibility', 'Toggling visibility', { visible: newVisible });
			// Sync with global activePanel store
			activePanel.setP3Open(newVisible);
			if (newVisible) {
				activePanel.setFocus('P3');
			}
			return { ...s, visible: newVisible };
		});
	},

	/**
	 * Set panel visibility
	 */
	setVisible(visible: boolean) {
		log.debug(SCOPE, 'setVisible', 'Setting visibility', { visible });
		// Sync with global activePanel store
		const wasFocused = activePanel.get().currentPanelFocus === 'P3';
		activePanel.setP3Open(visible);
		if (visible) {
			activePanel.setFocus('P3');
		} else if (wasFocused && !get(p2Visible) && get(p1Visible)) {
			activePanel.setFocus('P1');
		}
		_state.update((s) => ({ ...s, visible }));
	},

	/**
	 * Reset to defaults
	 */
	reset() {
		log.info(SCOPE, 'reset', 'Resetting P3 state to defaults');
		_state.set({ ...HARD_DEFAULTS });
	},

	/**
	 * Get current state snapshot
	 */
	getState(): P3State {
		return get(_state);
	}
};

// ═══════════════════════════════════════════════════════════════════════════════
// SELECTION STORE (Independent from P2)
// ═══════════════════════════════════════════════════════════════════════════════

export type SelectionKey = string;

export interface P3Selection {
	selected: Set<SelectionKey>;
	anchorId: SelectionKey | null;
	focusedId: SelectionKey | null;
	last: SelectionKey | null;
}

const initialSelection: P3Selection = {
	selected: new Set(),
	anchorId: null,
	focusedId: null,
	last: null
};

function createP3Selection() {
	const { subscribe, update, set } = writable<P3Selection>(initialSelection);

	return {
		subscribe,

		/** Replace entire selection */
		replace(keys: SelectionKey[]) {
			const newSelection = new Set(keys);
			const lastKey = keys[keys.length - 1] ?? null;
			set({
				selected: newSelection,
				anchorId: lastKey,
				focusedId: lastKey,
				last: lastKey
			});
		},

		/** Clear all selections */
		clear() {
			set(initialSelection);
		},

		/** Select single item (clears others) */
		set(key: SelectionKey, clearOthers = true) {
			if (clearOthers) {
				set({
					selected: new Set([key]),
					anchorId: key,
					focusedId: key,
					last: key
				});
			} else {
				update((state) => {
					const newSelected = new Set(state.selected);
					newSelected.add(key);
					return {
						selected: newSelected,
						anchorId: key,
						focusedId: key,
						last: key
					};
				});
			}
		},

		/** Toggle single item selection */
		toggle(key: SelectionKey) {
			update((state) => {
				const newSelected = new Set(state.selected);
				if (newSelected.has(key)) {
					newSelected.delete(key);
				} else {
					newSelected.add(key);
				}
				return {
					selected: newSelected,
					anchorId: key,
					focusedId: key,
					last: key
				};
			});
		},

		/** Set anchor for range selection */
		setAnchor(key: SelectionKey) {
			update((state) => ({
				...state,
				anchorId: key,
				focusedId: key,
				last: key
			}));
		},

		/** Range select from anchor to key */
		rangeTo(key: SelectionKey, visibleKeys: SelectionKey[], additive = false) {
			update((state) => {
				const startKey = state.anchorId ?? key;
				const startIndex = visibleKeys.indexOf(startKey);
				const endIndex = visibleKeys.indexOf(key);

				if (startIndex === -1 || endIndex === -1) {
					return state;
				}

				const [lo, hi] = startIndex < endIndex ? [startIndex, endIndex] : [endIndex, startIndex];

				const rangeKeys = visibleKeys.slice(lo, hi + 1);
				const newSelected = additive
					? new Set([...state.selected, ...rangeKeys])
					: new Set(rangeKeys);

				return {
					selected: newSelected,
					anchorId: state.anchorId,
					focusedId: key,
					last: key
				};
			});
		},

		/** Select all items */
		selectAll(keys: SelectionKey[]) {
			set({
				selected: new Set(keys),
				anchorId: keys[0] ?? null,
				focusedId: keys[keys.length - 1] ?? null,
				last: keys[keys.length - 1] ?? null
			});
		},

		/** Check if item is selected */
		isSelected(key: SelectionKey): boolean {
			return get({ subscribe }).selected.has(key);
		},

		/** Get selected count */
		count(): number {
			return get({ subscribe }).selected.size;
		},

		/** Get all selected keys as array */
		getSelectedArray(): SelectionKey[] {
			return [...get({ subscribe }).selected];
		}
	};
}

export const p3Selection = createP3Selection();

// ═══════════════════════════════════════════════════════════════════════════════
// EXPORTS
// ═══════════════════════════════════════════════════════════════════════════════

export default {
	state: p3State,
	mode: p3Mode,
	currentPath: p3CurrentPath,
	previewPath: p3PreviewPath,
	viewMode: p3ViewMode,
	iconSize: p3IconSize,
	sortKey: p3SortKey,
	sortDirection: p3SortDirection,
	visible: p3Visible,
	actions: p3Actions,
	selection: p3Selection
};

