import { uiMessage } from '$lib/features/languages/i18n';
/**
 * ═══════════════════════════════════════════════════════════════════════════════
 * FILE: src/lib/P2/contextMenu/contextMenuActions.ts
 * ═══════════════════════════════════════════════════════════════════════════════
 *
 * USED BY:
 *   - src/lib/P2/FolderTreePanel.svelte (handleContextMenuAction dispatcher)
 *
 * PURPOSE:
 *   Extracted context menu action handlers from FolderTreePanel.svelte.
 *   Contains all the business logic for each menu action (copy, cut, paste,
 *   delete, rename, zip, properties, new-folder, new-file, etc.)
 *
 * TRIGGER:
 *   - Called from FolderTreePanel when user selects a context menu item
 *   - Each action handler receives context and dependencies via ActionContext
 *
 * EVENT FLOW:
 *   1. User right-clicks → context menu opens
 *   2. User clicks action → FolderTreePanel.handleContextMenuAction dispatches
 *   3. This module's handler executes the action with provided context
 *   4. Returns result/throws error → FolderTreePanel handles UI feedback
 *
 * FUNCTIONS:
 *   - createContextMenuActionHandler(): Factory that creates action dispatcher
 *   - Action handlers: handleCopy, handleCut, handlePaste, handleRename,
 *     handleDelete, handleZip, handleProperties, handleNewFolder, handleNewFile,
 *     handleRevealInExplorer, handleCopyAsPath, handleOpenWith, etc.
 *
 * REPORT: Extracted context menu action handlers for cleaner FolderTreePanel code.
 * ═══════════════════════════════════════════════════════════════════════════════
 */

import type { ContextTarget } from './ContextMenu.svelte';
import type { ContextHit } from './contextHit';
import type { MenuAction } from './ContextMenu.svelte';
import type { TreeNode } from '$lib/shared/core-types';
import type { ClipboardOrigin } from '$lib/P2/parts/folderTreePanelClipboard';
import type { ViewMode, IconSize } from '$lib/P2/store/view.store';
import { toast } from '$lib/shared/toast';
import { statusBarActions } from '$lib/features/statusbar/statusbar.store';
import { notifyHint } from '$lib/shared/ui/notify';
import { copyToClipboard } from '$lib/shared/copyPathUtils';
import { clearClipboard as clearGlobalClipboard } from '$lib/features/clipboard/clipboard.store';
import { invoke } from '@tauri-apps/api/core';
import {
	addBookmark,
	removeBookmark,
	isBookmarked,
	bookmarksStore
} from '$lib/features/bookmarks/bookmarks-store';
import { getOSKey, normalizePinned, pinnedRaw } from '$lib/stores/pinned.store';
import type { PinnedListV1 } from '$lib/shared/core-types';
import * as fileOps from '$lib/P2/parts/fileOperations';
import { parentOf, folderName as extractFolderName } from '$lib/P2/NavigationHistory/pathUtils';
import {
	createNewFolderInstant,
	createNewFileInstant,
	type DirEntry,
	type NewItemCreateResult
} from '$lib/services/NewItemService';
import { alertMissingSelection, handleCreationResult } from '$lib/folderTree/contextMenu/NewFolderCommand';
import { p3Actions } from '$lib/P3/Preview/stores/p3.store';
import { previewWindowsActions } from '$lib/P3/Preview/stores/previewWindows.store';
import { globalSelection } from '$lib/stores/globalSelection.store';
import { compareStore } from '$lib/features/compare/compare-store.svelte';
import { getNodeForAbsPath } from '$lib/features/compare/compare-adapter';
import { openComparison, pickCompareFile } from '$lib/compare-v1/service';
import { fileCompare } from '$lib/compare-v1/store.svelte';
import { extensionOf } from '$lib/compare-v1/utils';

// ═══════════════════════════════════════════════════════════════════════════════
// Types
// ═══════════════════════════════════════════════════════════════════════════════

export type DeleteOrigin = 'keyboard' | 'context-menu' | 'inline-toolbar';

export interface ViewState {
	mode: ViewMode;
	size: IconSize;
}

export interface ActionContext {
	// Current state
	currentPath: string;
	folderPath: string;
	contextHit: ContextHit | null;
	panelId?: string;

	// Stores (passed as getters to avoid stale closures)
	getSelection: () => Set<string>;
	getClipboardStore: () => { kind: string | null; items: any[] } | null;
	getViewState: () => ViewState;

	// Node cache access
	getNodeFromCache: (path: string) => TreeNode | undefined;
	getFlatVisibleNodes: () => TreeNode[];

	// Actions from parent (clipboard, delete, etc.)
	clipboardActions: {
		handleCopyPaths: (paths: string[] | undefined, origin: ClipboardOrigin) => Promise<boolean>;
		handleCutPaths: (paths: string[] | undefined, origin: ClipboardOrigin) => Promise<boolean>;
		handlePasteAction: (
			target: ContextTarget | null,
			hit: ContextHit | null,
			origin: ClipboardOrigin
		) => Promise<boolean>;
	};
	executeDeleteCommand: (
		target: ContextTarget | null,
		hit: ContextHit | null,
		origin: DeleteOrigin,
		options?: { forceDeleteForever?: boolean }
	) => Promise<boolean>;

	// Navigation
	navigateTo: (path: string, name: string, skipHistory?: boolean) => Promise<void>;

	// UI callbacks
	beginInlineRename: (
		node: TreeNode | null,
		origin: 'context-menu' | 'new-item',
		skipSelection?: boolean
	) => void;
	showPropertiesDialog: (target: ContextTarget | null) => void;
	setViewState: (state: ViewState) => void;
	focusTree: () => void;

	// ZIP dialog
	openZipDialog: (jobId: string, sources: string[], destPath: string) => void;

	// New item creation
	buildDirEntriesFor: (parentPath: string) => DirEntry[];
	finalizeNewItemCreation: (
		parentPath: string,
		result: NewItemCreateResult,
		kind: 'folder' | 'file'
	) => Promise<void>;
}

export interface ActionResult {
	success: boolean;
	closeMenu?: boolean;
	error?: string;
}

// ═══════════════════════════════════════════════════════════════════════════════
// Helper Functions
// ═══════════════════════════════════════════════════════════════════════════════

/**
 * Resolve the parent folder for creating new items
 */
export function resolveCreationParent(
	target: ContextTarget | null,
	currentPath: string,
	folderPath: string
): string | null {
	// If right-clicked on specific item, use that as context
	if (target?.path) {
		if (target.isFolder) return target.path;
		return parentOf(target.path);
	}

	// Default: create in current P2 root folder
	if (currentPath) return currentPath;
	if (folderPath) return folderPath;
	return null;
}

// ═══════════════════════════════════════════════════════════════════════════════
// Action Handlers
// ═══════════════════════════════════════════════════════════════════════════════

async function handleCopy(target: ContextTarget | null, ctx: ActionContext): Promise<ActionResult> {
	const copyPaths = Array.from(ctx.getSelection());
	if (copyPaths.length === 0 && target?.path) copyPaths.push(target.path);
	await ctx.clipboardActions.handleCopyPaths(copyPaths, 'context-menu');
	return { success: true, closeMenu: true };
}

async function handleCut(target: ContextTarget | null, ctx: ActionContext): Promise<ActionResult> {
	const cutPaths = Array.from(ctx.getSelection());
	if (cutPaths.length === 0 && target?.path) cutPaths.push(target.path);
	await ctx.clipboardActions.handleCutPaths(cutPaths, 'context-menu');
	return { success: true, closeMenu: true };
}

async function handlePaste(
	target: ContextTarget | null,
	ctx: ActionContext
): Promise<ActionResult> {
	await ctx.clipboardActions.handlePasteAction(target, ctx.contextHit, 'context-menu');
	requestAnimationFrame(() => ctx.focusTree());
	return { success: true, closeMenu: true };
}

async function handleRename(
	target: ContextTarget | null,
	ctx: ActionContext
): Promise<ActionResult> {
	let renamePathCandidate = target?.path ?? null;

	if (!renamePathCandidate) {
		const selectedPaths = Array.from(ctx.getSelection());
		if (selectedPaths.length === 1) {
			renamePathCandidate = selectedPaths[0];
		} else if (selectedPaths.length > 1) {
			toast.warn(uiMessage("ui.copy.select_a_single_item_to_rename" /* Select a single item to rename. */, "Select a single item to rename."));
			return { success: false, closeMenu: true };
		}
	}

	if (!renamePathCandidate) {
		toast.warn(uiMessage("ui.copy.select_an_item_to_rename_first" /* Select an item to rename first. */, "Select an item to rename first."));
		return { success: false, closeMenu: true };
	}

	const renameNode =
		ctx.getNodeFromCache(renamePathCandidate) ||
		ctx.getFlatVisibleNodes().find((n) => n.item.path === renamePathCandidate) ||
		null;

	if (!renameNode) {
		toast.warn(uiMessage("ui.copy.unable_to_start_rename_for_this_item_try_again" /* Unable to start rename for this item. Try again. */, "Unable to start rename for this item. Try again."));
		return { success: false, closeMenu: true };
	}

	ctx.beginInlineRename(renameNode, 'context-menu');
	return { success: true, closeMenu: true };
}

async function handleDelete(
	target: ContextTarget | null,
	ctx: ActionContext,
	permanent: boolean = false
): Promise<ActionResult> {
	await ctx.executeDeleteCommand(target, ctx.contextHit, 'context-menu', {
		forceDeleteForever: permanent
	});
	requestAnimationFrame(() => ctx.focusTree());
	return { success: true, closeMenu: true };
}

async function handleOpenInPanel(target: ContextTarget | null): Promise<ActionResult> {
	console.log('[ContextMenu] 🔥 handleOpenInPanel() CALLED with target:', target);

	if (!target) {
		console.log('[ContextMenu] 🔥 handleOpenInPanel() No target, returning false');
		return { success: false, closeMenu: true };
	}

	if (target.isFolder) {
		console.log(
			'[ContextMenu] 🔥 handleOpenInPanel() Target is folder, calling p3Actions.openFolder():',
			target.path
		);
		p3Actions.openFolder(target.path);
		console.log('[ContextMenu] 🔥 handleOpenInPanel() p3Actions.openFolder() completed');
	} else {
		console.log('[ContextMenu] 🔥 handleOpenInPanel() Target is NOT folder, skipping:', {
			isFolder: target.isFolder,
			path: target.path
		});
	}

	console.log('[ContextMenu] 🔥 handleOpenInPanel() Returning success');
	return { success: true, closeMenu: true };
}

async function handleOpenPreview(target: ContextTarget | null): Promise<ActionResult> {
	if (!target?.path) return { success: false, closeMenu: true };
	try {
		p3Actions.openPreview(target.path);
	} catch (err) {
		console.error('[ContextMenu] p3Actions.openPreview() threw error:', err);
	}
	return { success: true, closeMenu: true };
}

// 🔍 SEARCH: "pdf-v1 context menu handler" - explicit legacy PDF viewer action keeps v1 reachable after default tree opens moved to v2.
// CRITICAL for next agent: this menu item must stay on openPreview() so users can force the old PDF viewer even though double-click/Enter now default to v2.
async function handleOpenPdfV1(target: ContextTarget | null): Promise<ActionResult> {
	if (!target?.path) return { success: false, closeMenu: true };
	try {
		p3Actions.openPreview(target.path);
	} catch (err) {
		console.error('[ContextMenu] legacy PDF viewer action threw error:', err);
	}
	return { success: true, closeMenu: true };
}

/**
 * Open file preview in a floating MDI-style window
 */
async function handlePreviewInWindow(target: ContextTarget | null): Promise<ActionResult> {
	console.log('[ContextMenu] handlePreviewInWindow called with target:', target);

	if (!target?.path) {
		console.warn('[ContextMenu] handlePreviewInWindow: No target path, returning early');
		return { success: false, closeMenu: true };
	}

	// Don't preview folders in floating window
	if (target.isFolder) {
		toast.info(uiMessage("ui.copy.preview_in_window_is_only_available_for_files" /* Preview in window is only available for files */, "Preview in window is only available for files"));
		return { success: false, closeMenu: true };
	}

	console.log('[ContextMenu] Opening preview window for:', target.path);

	try {
		previewWindowsActions.open(target.path);
		console.log('[ContextMenu] previewWindowsActions.open() called successfully');
	} catch (err) {
		console.error('[ContextMenu] previewWindowsActions.open() threw error:', err);
		notifyHint({ messageKey: 'preview.open_failed' });
	}

	return { success: true, closeMenu: true };
}

async function handleOpenInWindow(target: ContextTarget | null): Promise<ActionResult> {
	if (!target) return { success: false, closeMenu: true };
	console.log('[ContextMenu] Open in new window:', target.path);
	toast.info(uiMessage("ui.copy.new_window_feature_coming_soon" /* New window feature coming soon */, "New window feature coming soon"));
	return { success: true, closeMenu: true };
}

async function handleOpenWith(target: ContextTarget | null): Promise<ActionResult> {
	if (!target) return { success: false, closeMenu: true };
	try {
		await fileOps.revealInOS(target.path);
		toast.success(uiMessage("ui.copy.opened_with_default_application" /* Opened with default application */, "Opened with default application"));
		return { success: true, closeMenu: true };
	} catch (err: any) {
		console.error('[ContextMenu] Open with error:', err);
		notifyHint({ messageKey: 'file.open_failed' });
		return { success: false, closeMenu: true, error: err.message };
	}
}

async function handleOpenInTerminal(target: ContextTarget | null): Promise<ActionResult> {
	if (!target) return { success: false, closeMenu: true };
	try {
		// Rust resolves file paths to their parent folder
		await fileOps.openInTerminal(target.path);
		return { success: true, closeMenu: true };
	} catch (err: any) {
		console.error('[ContextMenu] Open in Terminal error:', err);
		toast.error(err?.message || uiMessage("ui.copy.failed_to_open_terminal" /* Failed to open terminal */, "Failed to open terminal"));
		return { success: false, closeMenu: true, error: err.message };
	}
}

async function handleRevealInExplorer(target: ContextTarget | null): Promise<ActionResult> {
	if (!target) return { success: false, closeMenu: true };
	try {
		// Opens the OS file manager with the file selected and focused
		await fileOps.revealInOS(target.path);
	} catch (err: any) {
		console.error('[ContextMenu] Reveal in File Explorer error:', err);
		notifyHint({ messageKey: 'file.open_failed' });
		return { success: false, closeMenu: true, error: err.message };
	}
	return { success: true, closeMenu: true };
}

async function handleZip(target: ContextTarget | null, ctx: ActionContext): Promise<ActionResult> {
	if (!target) return { success: false, closeMenu: true };

	const selectedForZip = Array.from(ctx.getSelection());
	const sources = selectedForZip.length > 0 ? selectedForZip : [target.path];
	const destZip = fileOps.getAutoZipName(sources[0]);

	console.log('[ContextMenu] ZIP action:', { sources, destZip });

	// Generate job ID and open dialog
	const jobId = crypto.randomUUID();
	ctx.openZipDialog(jobId, sources, destZip);

	console.log('[ContextMenu] ZIP dialog opened:', { jobId });
	return { success: true, closeMenu: true };
}

// ═══════════════════════════════════════════════════════════════════════════════
// File compare (compare-v1)
// Every entry ends in openComparison(): the comparison opens in place of P2, P23 and
// P3 and gives them back unchanged when it closes.
// ═══════════════════════════════════════════════════════════════════════════════

/** "Select for Compare" keeps the file until it is paired or replaced. */
async function handleSelectForCompare(target: ContextTarget | null): Promise<ActionResult> {
	if (!target?.path) return { success: false, closeMenu: true };
	fileCompare.remember(target.path);
	return { success: true, closeMenu: true };
}

async function handleCompareWithSelected(target: ContextTarget | null): Promise<ActionResult> {
	const first = target ? fileCompare.rememberedOtherThan(target.path) : null;
	if (!target?.path || !first) return { success: false, closeMenu: true };
	return { success: await openComparison(first, target.path), closeMenu: true };
}

/** The clicked file stays on the left; the file picker chooses the one on the right. */
async function handleCompareWith(target: ContextTarget | null): Promise<ActionResult> {
	if (!target?.path) return { success: false, closeMenu: true };
	const picked = await pickCompareFile(target.path, extensionOf(target.path));
	return { success: !!picked && await openComparison(target.path, picked), closeMenu: true };
}

/** The two checked files of one panel, in the order they were checked. */
async function handleCompareSelected(ctx: ActionContext): Promise<ActionResult> {
	const pair = Array.from(ctx.getSelection());
	if (pair.length !== 2) {
		notifyHint({ messageKey: 'diff.error.selection' });
		return { success: false, closeMenu: true };
	}
	return { success: await openComparison(pair[0], pair[1]), closeMenu: true };
}

/** The file checked in P2 goes left, the one checked in P3 goes right. */
async function handleComparePanels(): Promise<ActionResult> {
	const left = globalSelection.getSelectedPaths('P2');
	const right = globalSelection.getSelectedPaths('P3');
	const problem = left.length > 1 ? 'diff.error.multiple_left' : right.length > 1 ? 'diff.error.multiple_right' : null;
	if (problem || left.length === 0 || right.length === 0) {
		notifyHint({ messageKey: problem ?? 'diff.error.selection' });
		return { success: false, closeMenu: true };
	}
	return { success: await openComparison(left[0], right[0]), closeMenu: true };
}

/** A folder-comparison path (relative, with `/`) under one of the two compared folders. */
function joinUnder(root: string, relPath: string): string {
	return `${root.replace(/[\\/]+$/, '')}\\${relPath.replaceAll('/', '\\')}`;
}

/** Folder comparison: both sides of a file that differs, compared as text. */
async function handleCompareContents(target: ContextTarget | null, ctx: ActionContext): Promise<ActionResult> {
	const side = ctx.panelId === 'P2' ? 'left' : ctx.panelId === 'P3' ? 'right' : null;
	const node = target?.path && side ? getNodeForAbsPath(target.path, side) : null;
	if (!node || node.isDir || !compareStore.leftPath || !compareStore.rightPath) {
		return { success: false, closeMenu: true };
	}
	const success = await openComparison(joinUnder(compareStore.leftPath, node.relPath), joinUnder(compareStore.rightPath, node.relPath));
	return { success, closeMenu: true };
}

async function handleCopyAsPath(target: ContextTarget | null): Promise<ActionResult> {
	if (!target) return { success: false, closeMenu: true };
	await copyToClipboard(target.path);
	statusBarActions.setMessage('Path copied to clipboard', 'success', 3000);
	return { success: true, closeMenu: true };
}

async function handleProperties(
	target: ContextTarget | null,
	ctx: ActionContext
): Promise<ActionResult> {
	ctx.showPropertiesDialog(target);
	return { success: true, closeMenu: true };
}

async function handleBookmark(target: ContextTarget | null): Promise<ActionResult> {
	if (!target?.path) return { success: false, closeMenu: true };

	// 🔍 SEARCH: "context menu bookmark toggle"
	// CRITICAL for next agent: shared context-menu bookmark action toggles existing entries so P2/P3 stay consistent with inline toolbar behavior.
	if (isBookmarked(target.path)) {
		const existing = bookmarksStore.findByPath(target.path);
		if (existing) removeBookmark(existing.id);
	} else {
		addBookmark({
			path: target.path,
			name: extractFolderName(target.path),
			isDir: !!target.isFolder
		});
	}

	return { success: true, closeMenu: true };
}

function normalizeSidebarPinnedPath(path: string): string {
	return path.replace(/\//g, '\\').replace(/\\+$/g, '').toLowerCase();
}

async function handleSidebarPin(target: ContextTarget | null): Promise<ActionResult> {
	if (!target?.path) return { success: false, closeMenu: true };

	try {
		const osKey = getOSKey();
		const pinnedList = await invoke<PinnedListV1>('load_pinned_list', { osKey });
		const items = pinnedList?.items ? [...pinnedList.items] : [];
		const targetKey = normalizeSidebarPinnedPath(target.path);
		const existingIndex = items.findIndex(
			(item) => normalizeSidebarPinnedPath(item.path) === targetKey
		);

		// 🔍 SEARCH: "shared sidebar pin toggle"
		// CRITICAL for next agent: save_pinned_list requires isWindows from the frontend invoke payload or Tauri rejects the call.
		if (existingIndex >= 0) {
			if (items[existingIndex].locked) {
				toast.warn(uiMessage("ui.copy.pinned_item_is_locked_and_cannot_be_removed" /* Pinned item is locked and cannot be removed */, "Pinned item is locked and cannot be removed"));
				return { success: false, closeMenu: true };
			}
			items.splice(existingIndex, 1);
		} else {
			items.push({
				id: `pin-${Date.now()}`,
				name: extractFolderName(target.path),
				path: target.path,
				icon: target.isFolder ? 'folder' : 'documents',
				locked: false,
				checked: true
			});
		}

		const updatedList: PinnedListV1 = {
			version: pinnedList?.version ?? 1,
			items
		};

		await invoke<void>('save_pinned_list', {
			osKey,
			list: updatedList,
			isWindows: osKey === 'windows'
		});

		pinnedRaw.set(normalizePinned(updatedList.items));
		return { success: true, closeMenu: true };
	} catch (error) {
		console.error('[ContextMenuActions] Sidebar pin toggle failed', error);
		toast.error(uiMessage("ui.copy.failed_to_update_pinned_items" /* Failed to update pinned items */, "Failed to update pinned items"));
		return { success: false, closeMenu: true };
	}
}

async function handleNewFolder(
	target: ContextTarget | null,
	ctx: ActionContext
): Promise<ActionResult> {
	const parentFolder = resolveCreationParent(target, ctx.currentPath, ctx.folderPath);
	if (!parentFolder) {
		alertMissingSelection();
		return { success: false, closeMenu: true };
	}

	const entries = ctx.buildDirEntriesFor(parentFolder);
	const creation = await createNewFolderInstant(parentFolder, entries);
	const result = handleCreationResult(creation, 'folder');
	if (!result) return { success: false, closeMenu: true };

	await ctx.finalizeNewItemCreation(parentFolder, result, 'folder');
	return { success: true, closeMenu: true };
}

async function handleNewFile(
	target: ContextTarget | null,
	ctx: ActionContext
): Promise<ActionResult> {
	const parentFolder = resolveCreationParent(target, ctx.currentPath, ctx.folderPath);
	if (!parentFolder) {
		alertMissingSelection();
		return { success: false, closeMenu: true };
	}

	const entries = ctx.buildDirEntriesFor(parentFolder);
	const creation = await createNewFileInstant(parentFolder, entries);
	const result = handleCreationResult(creation, 'file');
	if (!result) return { success: false, closeMenu: true };

	await ctx.finalizeNewItemCreation(parentFolder, result, 'file');
	return { success: true, closeMenu: true };
}

// ═══════════════════════════════════════════════════════════════════════════════
// Tree Actions
// ═══════════════════════════════════════════════════════════════════════════════

async function handleRefresh(ctx: ActionContext): Promise<ActionResult> {
	// Dispatch refresh event for the current folder
	if (typeof window !== 'undefined') {
		// Invalidate cache for current path
		const { dirCache } = await import('$lib/folderTree/cache/dirCache');
		if (ctx.currentPath) {
			dirCache.invalidate(ctx.currentPath);
		}
		if (ctx.folderPath) {
			dirCache.invalidate(ctx.folderPath);
		}

		// Dispatch refresh event (only refresh-folders, not refresh-required to avoid double refresh)
		window.dispatchEvent(
			new CustomEvent('filesup:refresh-folders', {
				detail: { folders: [ctx.currentPath || ctx.folderPath].filter(Boolean) }
			})
		);
	}
	return { success: true, closeMenu: true };
}

async function handleCollapseAll(ctx: ActionContext): Promise<ActionResult> {
	// Dispatch collapse-all event
	if (typeof window !== 'undefined') {
		window.dispatchEvent(new CustomEvent('filesup:collapse-all', { detail: { panelId: ctx.panelId } }));
	}
	return { success: true, closeMenu: true };
}

async function handleClosePanel(ctx: ActionContext): Promise<ActionResult> {
	// P3 uses its own visibility (same as the ✕ in the P3 navbar); P2 hides its column (re-open via navbar toggle)
	if (ctx.panelId === 'P3') {
		p3Actions.setVisible(false);
	} else if (ctx.panelId === 'P2') {
		const { panelVisibilityActions } = await import('$lib/stores/panelVisibility.store');
		panelVisibilityActions.hideP2();
	}
	return { success: true, closeMenu: true };
}

async function handleSmartExpand(
	target: ContextTarget | null,
	ctx: ActionContext
): Promise<ActionResult> {
	// Get the target path or current folder
	const expandPath = target?.path || ctx.currentPath || ctx.folderPath;
	if (!expandPath) {
		notifyHint({ messageKey: 'folder.expand_none' });
		return { success: false, closeMenu: true };
	}

	// Dispatch smart-expand event with the target path
	if (typeof window !== 'undefined') {
		window.dispatchEvent(
			new CustomEvent('filesup:smart-expand', {
				detail: { path: expandPath, panelId: ctx.panelId }
			})
		);
	}
	return { success: true, closeMenu: true };
}

async function handleCancel(ctx: ActionContext): Promise<ActionResult> {
	await clearGlobalClipboard();
	if (typeof window !== 'undefined') {
		window.dispatchEvent(
			new CustomEvent('filesup:clipboard-clear', {
				detail: { source: 'context-menu' }
			})
		);
	}
	requestAnimationFrame(() => ctx.focusTree());
	return { success: true, closeMenu: true };
}

async function handleViewAction(
	action: 'view-grid' | 'view-gallery' | 'view-list' | 'view-details',
	ctx: ActionContext
): Promise<ActionResult> {
	const current = ctx.getViewState();
	const nextMode: ViewMode =
		action === 'view-grid'
			? 'grid'
			: action === 'view-gallery'
				? 'gallery'
				: action === 'view-details'
					? 'details'
					: 'list';
	ctx.setViewState({ ...current, mode: nextMode });
	return { success: true, closeMenu: true };
}

async function handleSizeAction(
	action: 'size-xl' | 'size-l' | 'size-m' | 'size-s',
	ctx: ActionContext
): Promise<ActionResult> {
	const current = ctx.getViewState();
	const nextSize: IconSize =
		action === 'size-xl'
			? 'xlarge'
			: action === 'size-l'
				? 'large'
				: action === 'size-m'
					? 'medium'
					: 'small';
	ctx.setViewState({ ...current, size: nextSize });
	return { success: true, closeMenu: true };
}

// ═══════════════════════════════════════════════════════════════════════════════
// Main Action Dispatcher
// ═══════════════════════════════════════════════════════════════════════════════

/**
 * Execute a context menu action
 * @returns ActionResult with success status and whether to close menu
 */
export async function executeContextMenuAction(
	action: MenuAction | 'cancel',
	target: ContextTarget | null,
	ctx: ActionContext
): Promise<ActionResult> {
	// console.log('[ContextMenuActions] 🎯 Executing action:', {
	//   action,
	//   targetPath: target?.path ?? null,
	//   hitZone: ctx.contextHit?.zone,
	// });

	try {
		switch (action) {
			// Clipboard Operations
			case 'copy':
				return await handleCopy(target, ctx);
			case 'cut':
				return await handleCut(target, ctx);
			case 'paste':
				return await handlePaste(target, ctx);

			// File Management
			case 'rename':
				return await handleRename(target, ctx);
			case 'delete':
				return await handleDelete(target, ctx, false);
			case 'delete-permanent':
				return await handleDelete(target, ctx, true);

			// Navigation
			case 'open-in-panel':
				console.log(
					'[ContextMenuActions] 🔥 executeContextMenuAction: open-in-panel action triggered'
				);
				return await handleOpenInPanel(target);
			case 'open-preview':
				return await handleOpenPreview(target);
			case 'open-pdf-v1':
				return await handleOpenPdfV1(target);
			case 'preview-in-window':
				return await handlePreviewInWindow(target);
			case 'open-in-window':
				return await handleOpenInWindow(target);
			case 'open-with':
				return await handleOpenWith(target);
			case 'reveal-in-explorer':
				return await handleRevealInExplorer(target);
			case 'open-in-terminal':
				return await handleOpenInTerminal(target);

			// Utilities
			case 'zip':
				return await handleZip(target, ctx);
			case 'select-for-compare':
				return await handleSelectForCompare(target);
			case 'compare-with-selected':
				return await handleCompareWithSelected(target);
			case 'compare-with':
				return await handleCompareWith(target);
			case 'compare-selected':
				return await handleCompareSelected(ctx);
			case 'compare-files':
				return await handleComparePanels();
			case 'compare-contents':
				return await handleCompareContents(target, ctx);
			case 'copy-as-path':
				return await handleCopyAsPath(target);
			case 'bookmark':
				return await handleBookmark(target);
			case 'add-to-pinned':
				return await handleSidebarPin(target);
			case 'properties':
				return await handleProperties(target, ctx);

			// Create New
			case 'new-folder':
				return await handleNewFolder(target, ctx);
			case 'new-file':
				return await handleNewFile(target, ctx);

			// Tree Actions
			case 'refresh':
				return await handleRefresh(ctx);
			case 'collapse-all':
				return await handleCollapseAll(ctx);
			case 'smart-expand':
				return await handleSmartExpand(target, ctx);
			case 'close-panel':
				return await handleClosePanel(ctx);

			// Cancel clipboard
			case 'cancel':
				return await handleCancel(ctx);

			// View modes
			case 'view-grid':
			case 'view-gallery':
			case 'view-list':
			case 'view-details':
				return await handleViewAction(action, ctx);

			// Icon sizes
			case 'size-xl':
			case 'size-l':
			case 'size-m':
			case 'size-s':
				return await handleSizeAction(action, ctx);

			default:
				console.warn('[ContextMenuActions] Unhandled action:', action);
				return { success: false, closeMenu: true };
		}
	} catch (err: any) {
		console.error('[ContextMenuActions] Action error:', err);
		notifyHint({ messageKey: 'common.action_failed' });
		return { success: false, closeMenu: true, error: err.message };
	}
}
