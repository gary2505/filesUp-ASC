<!--
╔════════════════════════════════════════════════════════════════════════════════╗
║ lib/folderTree/contextMenu/ContextMenu.svelte - Right-Click Context Menu Component                       ║
╚════════════════════════════════════════════════════════════════════════════════╝

Used by: FolderTreePanel, FileListPanel, and other panels

Purpose: 
  Displays a right-click context menu with file/folder operations. Provides quick
  actions (copy/cut/paste/rename/delete/bookmark) and text menu items (open, reveal, zip, etc).
  Includes undo/redo history integration and keyboard navigation support.

Trigger: 
  - User right-clicks on a file/folder
  - Parent component sets visible=true and provides x/y coordinates + target

Event Flow:
  1. Parent shows menu via visible=true with x,y coordinates
  2. Menu measures itself and positions to avoid viewport overflow
  3. User clicks action → dispatches 'action' event to parent
  4. Menu auto-closes on outside click, Escape, or after action

Key Features:
  - Quick action buttons (emoji icons: Copy, Cut, Paste, Rename, Delete, Bookmark ⭐)
    with labels stacked under each icon
  - Text menu items (Open, Reveal, Zip, Properties, etc)
  - History integration (Undo/Redo with Ctrl+Z/Y)
  - Permanent Delete via Shift+hover/Shift+Click on the Delete quick button
    (tooltip shows both: "Delete" / "Permanently delete Shift+Click")
  - Keyboard navigation (Arrow keys, Enter, Escape)
  - Smart positioning (flips if overflowing viewport)
  - Clipboard detection for Paste button state

Functions:
  - detectClipboard(): Checks if clipboard has content
  - measureAndPlace(): Positions menu to fit viewport
  - fire(action): Dispatches action event and closes menu
  - handleUndoClick(): Executes undo operation
  - handleRedoClick(): Executes redo operation
  - safeClose(): Closes menu via 'close' event
  - setupFocusable(): Builds keyboard navigation list
  - focusFirst/Last/Next/Prev(): Keyboard navigation helpers
  - activateFocused(): Executes focused item

Events Dispatched:
  - action: { action: MenuAction, target: ContextTarget, ownerPanelId: string }
  - close: {}

Props:
  - visible: boolean - Show/hide menu
  - x, y: number - Screen coordinates for positioning
  - target: ContextTarget - File/folder being acted upon
  - canPaste: boolean | null - Override clipboard detection
  - extraItems: ExtraItem[] - Additional custom actions
  - ownerPanelId: string - ID of calling panel (P1/P2/P3)
  - show* flags: Control which actions to display
-->

<script lang="ts" module>
	// ——————————— Types ———————————
	export type MenuAction =
		| 'copy'
		| 'cut'
		| 'paste'
		| 'bookmark'
		| 'rename'
		| 'delete'
		| 'delete-permanent'
		| 'cancel'
		| 'open-in-panel'
		| 'open-in-p3'
		| 'open-in-window'
		| 'open-with'
		| 'open-preview'
		| 'open-pdf-v1'
		| 'preview-in-window'
		| 'reveal-in-explorer'
		| 'open-in-terminal'
		| 'zip'
		| 'select-for-compare'
		| 'compare-with-selected' // File compare: the clicked file against the one selected for compare
		| 'compare-with' // File compare: choose the other file
		| 'compare-selected' // File compare: the two checked files of the panel
		| 'compare-files' // File compare: the file checked in P2 against the one checked in P3
		| 'compare-contents' // Folder comparison: both sides of a file that differs
		| 'copy-as-path'
		| 'properties'
		| 'share' // generic (OneDrive/Share/etc.)
		| 'new-folder'
		| 'new-file'
		| 'refresh' // Refresh folder tree
		| 'collapse-all' // Collapse all tree nodes
		| 'smart-expand' // Smart expand (small folders fully, big folders 1-3 levels)
		| 'smart-expand-selected' // Smart expand only selected folders
		| 'close-panel' // Close the panel (P2 hides its column, P3 hides itself) — last menu item, P2/P3 only
		| 'add-to-pinned'
		| 'select-all'
		| 'unselect-all'
		| 'view-details'
		| 'view-list'
		| 'view-grid'
		| 'view-gallery'
		| 'size-xl'
		| 'size-l'
		| 'size-m'
		| 'size-s'
		| 'sort-by-name'
		| 'sort-by-date-modified'
		| 'sort-by-size'
		| 'sort-by-type'
		| 'sort-by-date-created'
		| 'group-by-name'
		| 'group-by-date-modified'
		| 'group-by-size'
		| 'group-by-type'
		| 'group-by-date-created'
		| { custom: string }; // for extensibility

	export type ContextTarget = {
		path: string;
		isFile?: boolean;
		isFolder?: boolean;
		// add anything else you need (drive, volumeId, etc.)
	};

	export type ExtraItem = {
		id: string;
		label: string;
		hotkey?: string;
		disabled?: boolean;
		action: MenuAction;
	};
</script>

<script lang="ts">
	import { tFallback as uiText } from '$lib/features/languages/i18n';
	import { onMount, onDestroy, tick } from 'svelte';
	import { get, type Readable } from 'svelte/store';
	import { llog } from '$lib/system/logging/llog';
	import { pinnedRaw } from '$lib/stores/pinned.store';
	import {
		historyState as p2HistoryState,
		undoLatest as p2UndoLatest,
		redoLatest as p2RedoLatest
	} from '$lib/P2/services/history.service';
	import { imageTrashBusy, imageTrashHistory, redoImageTrash, undoImageTrash } from '$lib/P3/Preview/image-trash';
	import { p3PreviewPath } from '$lib/P3/Preview/stores/p3.store';
	import { globalClipboard } from '$lib/features/clipboard/clipboard.store';
	import {
		openClipboardListSnackbar,
		closeClipboardListSnackbar,
		clipboardListSnackbarStore
	} from '$lib/features/statusbar/clipboard-list-snackbar.store';
	import { _ } from '$lib/features/languages/i18n';
	import { fileCompare } from '$lib/compare-v1/store.svelte';
	import { compareModeCtrl } from '$lib/features/compare/compare-mode-controller.svelte';
	import { getNodeForAbsPath } from '$lib/features/compare/compare-adapter';
	import { globalSelection, type PanelId } from '$lib/stores/globalSelection.store';
	import { converter } from '$lib/file-converter/converter-v1-0/store.svelte';

	// ——————————— History State Type ———————————
	type HistoryStateValue = {
		canUndo: boolean;
		canRedo: boolean;
		nextUndoLabel: string | null;
		nextUndoSummary: string | null;
		nextRedoLabel: string | null;
		nextRedoSummary: string | null;
	};

	// ——————————— Props ———————————
	let {
		visible = false,
		x = 0,
		y = 0,
		target = null,
		canPaste = null,
		extraItems = [],
		ownerPanelId = null,
		maxWidthPx = 320,
		showCopy = true,
		showCut = true,
		showPaste = true,
		showDelete = true,
		showBookmark = true,
		showRename = true,
		showCancel = false,
		showPermanentDelete = true,
		showCollapseAll = true,
		targetIsExpanded = false,
		showNewFolder = true,
		showNewFile = true,
		showEmptySelectionGroup = true,
		hasSelection = false,
		centerY = null as number | null,
		customHistoryState = null,
		customUndoLatest = null,
		customRedoLatest = null,
		onaction = undefined as ((detail: { action: MenuAction; target: ContextTarget | null; ownerPanelId: string | null }) => void) | undefined,
		onclose = undefined as (() => void) | undefined
	}: {
		visible?: boolean;
		x?: number;
		y?: number;
		centerY?: number | null;
		target?: ContextTarget | null;
		canPaste?: boolean | null;
		extraItems?: ExtraItem[];
		ownerPanelId?: string | null;
		maxWidthPx?: number;
		showCopy?: boolean;
		showCut?: boolean;
		showPaste?: boolean;
		showDelete?: boolean;
		showBookmark?: boolean;
		showRename?: boolean;
		showCancel?: boolean;
		showPermanentDelete?: boolean;
		showCollapseAll?: boolean;
		targetIsExpanded?: boolean;
		showNewFolder?: boolean;
		showNewFile?: boolean;
		showEmptySelectionGroup?: boolean;
		hasSelection?: boolean;
		customHistoryState?: Readable<HistoryStateValue> | null;
		customUndoLatest?: (() => Promise<void>) | null;
		customRedoLatest?: (() => Promise<void>) | null;
		onaction?: (detail: { action: MenuAction; target: ContextTarget | null; ownerPanelId: string | null }) => void;
		onclose?: () => void;
	} = $props();

	// Use custom history if provided, otherwise fall back to P2's
	let historyState = $derived(customHistoryState ?? p2HistoryState);
	let undoLatest = $derived(customUndoLatest ?? p2UndoLatest);
	let redoLatest = $derived(customRedoLatest ?? p2RedoLatest);
	const imageDeleteActions = $derived(ownerPanelId === 'P2' ? [
		$imageTrashHistory.canUndo ? {
			label: $uiText('preview.toolbar.undoImageDelete', 'Undo image delete'),
			summary: $imageTrashHistory.nextUndoSummary,
			run: undoImageTrash
		} : null,
		!$p3PreviewPath && $imageTrashHistory.canRedo ? {
			label: $uiText('preview.toolbar.redoImageDelete', 'Redo image delete'),
			summary: $imageTrashHistory.nextRedoSummary,
			run: redoImageTrash
		} : null
	].filter((action) => action !== null) : []);

	// ——————————— File compare (compare-v1): what the file menu offers ———————————
	/**
	 * Checked paths of a panel. The global selection is read first so that a $derived
	 * calling this re-evaluates whenever a selection changes.
	 */
	function checkedIn(panel: PanelId): string[] {
		void $globalSelection.counts;
		return globalSelection.getSelectedPaths(panel);
	}
	let conversionPaths = $derived.by(() => {
		if (ownerPanelId !== 'P2' || !target?.isFile) return [];
		const checked = checkedIn('P2');
		return checked.includes(target.path) ? checked : [target.path];
	});
	/** The file kept by "Select for Compare", when it is another one than the clicked file. */
	let compareRemembered = $derived(target?.isFile ? fileCompare.rememberedOtherThan(target.path) : null);
	/** Exactly two files checked in the panel the menu belongs to. */
	let compareTwoChecked = $derived(
		!!target?.isFile &&
			!!ownerPanelId &&
			ownerPanelId !== 'P1' &&
			checkedIn(ownerPanelId as PanelId).length === 2
	);
	/** One file checked in P2 and one in P3. */
	let compareOneEach = $derived(!!target?.isFile && checkedIn('P2').length === 1 && checkedIn('P3').length === 1);
	/** Folder comparison: the clicked file differs on both sides. */
	let compareContents = $derived.by(() => {
		if (!target?.isFile || !compareModeCtrl.compareModeActive) return false;
		const side = ownerPanelId === 'P2' ? 'left' : ownerPanelId === 'P3' ? 'right' : null;
		if (!side) return false;
		const node = getNodeForAbsPath(target.path, side);
		return !!node && !node.isDir && node.status === 'diff';
	});

	// ——————————— Internal state ———————————

	let rootEl: HTMLDivElement | null = $state(null);
	let menuEl: HTMLDivElement | null = $state(null);
	let quickRowEl: HTMLDivElement | null = $state(null);

	let computedLeft = $state(0);
	let computedTop = $state(0);
	let measured = $state(false);
	const CONTEXT_MENU_JUMP_TRACE_ID = 'CMJ1';

	// keyboard nav
	let focusable: HTMLElement[] = [];
	let focusIndex = 0;

	// paste visibility state (if not overridden)
	let _canPaste = false;
	let localPasteCleared = false;

	// clipboard summary for UI
	let clipState = $derived($globalClipboard);
	let clipboardCount = $derived(clipState.items?.length ?? 0);
	let hasClipboardItems = $derived(clipboardCount > 0);
	let clipboardPrimaryName = $derived(
		clipboardCount === 1 ? basename(clipState.items[0]?.path || '') : null);
	let clipboardLabel = $derived(
		clipboardCount === 1
			? truncateName(clipboardPrimaryName || 'item')
			: `${clipboardCount} items`);
	let showClipboardList = $derived($clipboardListSnackbarStore.visible);
	let renderLeft = $derived(measured ? computedLeft : x);
	let renderTop = $derived(measured ? computedTop : y);

	async function handleUndoClick() {
		const state = get(historyState);
		console.log('[ContextMenu] Undo clicked, state:', {
			canUndo: state.canUndo,
			label: state.nextUndoLabel,
			summary: state.nextUndoSummary
		});
		if (!state.canUndo) return;
		safeClose();
		try {
			await undoLatest();
			console.log('[ContextMenu] Undo completed successfully');
		} catch (err) {
			console.error('[ContextMenu] Undo failed', err);
		}
	}

	async function handleRedoClick() {
		const state = get(historyState);
		console.log('[ContextMenu] Redo clicked, state:', {
			canRedo: state.canRedo,
			label: state.nextRedoLabel,
			summary: state.nextRedoSummary
		});
		if (!state.canRedo) return;
		safeClose();
		try {
			await redoLatest();
			console.log('[ContextMenu] Redo completed successfully');
		} catch (err) {
			console.error('[ContextMenu] Redo failed', err);
		}
	}

	// ——————————— Clipboard detection (safe, fallback-first) ———————————
	async function detectClipboard(): Promise<boolean> {
		try {
			// Prefer the Web Clipboard API if available
			// (tauri v2 can also allow navigator.clipboard with proper permissions)
			// If blocked, we swallow errors and default to false.
			// NOTE: In prod you may replace with a tauri command returning OS clipboard file list.
			// We only need "any text" to show Paste button; parent can still decide actual paste feasibility.
			// This keeps UI snappy and platform code outside the component.
			if (navigator?.clipboard?.readText) {
				const t = await navigator.clipboard.readText();
				return typeof t === 'string' && t.length > 0;
			}
		} catch (_err) {
			// ignore
		}
		return false;
	}

	function basename(path: string): string {
		return path.split(/[/\\]/).pop() || path;
	}

	function truncateName(name: string, max = 20): string {
		return name.length > max ? `${name.slice(0, max)}...` : name;
	}

	function toggleClipboardList() {
		if (!hasClipboardItems) return;
		if (showClipboardList) {
			closeClipboardListSnackbar();
			return;
		}
		openClipboardListSnackbar();
	}

	// Log history state changes
	// $: {
	//   console.log('[ContextMenu] History state updated:', {
	//     canUndo: $historyState.canUndo,
	//     canRedo: $historyState.canRedo,
	//     nextUndoLabel: $historyState.nextUndoLabel,
	//     nextRedoLabel: $historyState.nextRedoLabel,
	//     nextUndoSummary: $historyState.nextUndoSummary,
	//     nextRedoSummary: $historyState.nextRedoSummary,
	//   });
	// }

	// react to visible changes → measure + place + check paste
	let abortController: AbortController | null = null;
	$effect(() => {
		if (visible) {
			localPasteCleared = false;
			deleteHovered = false;
			shiftHeld = false;
			computedLeft = x;
			computedTop = y;
			// 🔍 SEARCH: "centerY pre-estimate" - keep hidden (measured=false) until measureAndPlace
			// sets the correct position, then animate-in plays from the right spot (no jump).
			measured = false;
			/* LLOG-T:CMJ1:start */ llog('CM', 'ST', target?.path ?? ownerPanelId ?? '-', `T:${CONTEXT_MENU_JUMP_TRACE_ID} start=${x},${y}`); /* LLOG-T:CMJ1:end */

			if (abortController) abortController.abort();
			abortController = new AbortController();

			(async () => {
				await tick();
				if (abortController?.signal.aborted) return;

				measureAndPlace();
				setupDetailsListeners();
				if (canPaste == null && !abortController?.signal.aborted) {
					_canPaste = await detectClipboard();
				}
				setupFocusable();
				focusFirst();
			})();
			} else {
				if (abortController) {
					abortController.abort();
					abortController = null;
				}
				measured = false;
				deleteHovered = false;
				shiftHeld = false;
			}
	});

	// CRITICAL for next agent: measureAndPlace computes position for rootEl (which contains grip + menuEl).
	// Uses rootEl.getBoundingClientRect() to account for the full visual height including the grip bar.
	// Overflow detection uses rect.right/bottom against viewport, not x+width/y+height math.
	function measureAndPlace() {
		if (!rootEl || !menuEl) return;
		const vw = window.innerWidth;
		const vh = window.innerHeight;
		const rootRect = rootEl.getBoundingClientRect();
		const gripHeight = rootRect.height - (menuEl.getBoundingClientRect().height || 0);
		const totalHeight = rootRect.height || (menuEl.getBoundingClientRect().height + gripHeight);
		const totalWidth = rootRect.width || menuEl.getBoundingClientRect().width;

		let left = x;
		// 🔍 SEARCH: "centerY placement" - when centerY is provided, vertically center menu using actual height
		let top = centerY != null ? centerY - totalHeight / 2 : y;

		// flip horizontally if overflowing right edge
		if (left + totalWidth > vw) {
			left = Math.max(8, vw - totalWidth - 8);
			// if still overflowing (menu wider than viewport), clamp left and allow horizontal scroll
			if (left + totalWidth > vw) {
				left = 8;
				menuEl.style.maxWidth = `${vw - 16}px`;
				menuEl.style.overflowX = 'auto';
			}
		}
		// flip vertically if overflowing bottom edge
		if (top + totalHeight > vh) {
			top = Math.max(8, vh - totalHeight - 8);
			// if still overflowing (menu taller than viewport), clamp top and let max-height+scroll handle it
			if (top + totalHeight > vh) {
				top = 8;
			}
		}
		// guard: never let menu go above viewport top
		if (top < 8) top = 8;
		// guard: never let menu go left of viewport left edge
		if (left < 8) left = 8;

		computedLeft = left;
		computedTop = top;
		measured = true;
		/* LLOG-T:CMJ1:start */ llog('CM', 'PL', target?.path ?? ownerPanelId ?? '-', `T:${CONTEXT_MENU_JUMP_TRACE_ID} start=${x},${y} final=${left},${top} size=${Math.round(totalWidth)}x${Math.round(totalHeight)}`); /* LLOG-T:CMJ1:end */
	}

	function onWindowResize() {
		if (visible) measureAndPlace();
	}

	// ——————————— Outside click / Escape to close ———————————
	function onDocPointerDown(e: PointerEvent) {
		if (!visible) return;
		if (!rootEl) return;
		if (converter.menu?.anchorEl && rootEl.contains(converter.menu.anchorEl)) return;
		const targetEl = e.target as HTMLElement | null;
		if (targetEl?.closest?.('.clipboard-snackbar')) {
			return;
		}
		if (!rootEl.contains(e.target as Node)) {
			safeClose();
		}
	}
	function onKeydown(e: KeyboardEvent) {
		if (!visible) return;
		if (converter.menu?.anchorEl && rootEl?.contains(converter.menu.anchorEl)) return;
		const key = e.key;
		if (key === 'Shift') {
			shiftHeld = true;
			return;
		}
		if (key === 'Escape') {
			e.preventDefault();
			safeClose();
			return;
		}
		if (key === 'ArrowDown') {
			e.preventDefault();
			focusNext();
			return;
		}
		if (key === 'ArrowUp') {
			e.preventDefault();
			focusPrev();
			return;
		}
		if (key === 'Home') {
			e.preventDefault();
			focusFirst();
			return;
		}
		if (key === 'End') {
			e.preventDefault();
			focusLast();
			return;
		}
		if (key === 'Enter') {
			e.preventDefault();
			activateFocused();
			return;
		}
	}

	function onKeyupGlobal(e: KeyboardEvent) {
		if (e.key === 'Shift') shiftHeld = false;
	}

	function safeClose() {
		onclose?.();
	}

	// ——————————— Focus management ———————————
	function setupFocusable() {
		if (!menuEl) return;
		focusable = Array.from(
			menuEl.querySelectorAll<HTMLElement>('[data-menuitem="1"]:not([data-disabled="1"])')
		);
		focusIndex = Math.max(0, Math.min(focusIndex, focusable.length - 1));
	}
	function focusFirst() {
		if (focusable.length) {
			focusIndex = 0;
			focusable[0].focus();
		}
	}
	function focusLast() {
		if (focusable.length) {
			focusIndex = focusable.length - 1;
			focusable[focusIndex].focus();
		}
	}
	function focusNext() {
		if (!focusable.length) return;
		focusIndex = (focusIndex + 1) % focusable.length;
		focusable[focusIndex].focus();
	}
	function focusPrev() {
		if (!focusable.length) return;
		focusIndex = (focusIndex - 1 + focusable.length) % focusable.length;
		focusable[focusIndex].focus();
	}
	function activateFocused() {
		focusable[focusIndex]?.click();
	}

	// ——————————— Action dispatch ———————————
	function fire(action: MenuAction) {
		// Defensive: never throw from UI
		try {
			console.log('[ContextMenu] fire() called:', { action, target, ownerPanelId });
			onaction?.({ action, target, ownerPanelId });
			if (action === 'cancel') {
				localPasteCleared = true;
				_canPaste = false;
				return;
			}
		} catch (_err) {
			console.error('[ContextMenu] fire() error:', _err);
			// swallow to avoid breaking UI
		} finally {
			if (action !== 'cancel') safeClose();
		}
	}

	// Helpers for aria
	function dataAttrs(disabled = false) {
		return {
			'data-menuitem': '1',
			'data-disabled': disabled ? '1' : undefined,
			tabindex: disabled ? -1 : 0,
			role: 'menuitem' as const,
			'aria-disabled': disabled
		};
	}

	let detailsCleanups: (() => void)[] = [];

	function setupDetailsListeners() {
		detailsCleanups.forEach(fn => fn());
		detailsCleanups = [];
		if (!menuEl) return;
		menuEl.querySelectorAll('details').forEach(d => {
			const handler = () => { if (visible) measureAndPlace(); };
			d.addEventListener('toggle', handler);
			detailsCleanups.push(() => d.removeEventListener('toggle', handler));
		});
	}

	onMount(() => {
		window.addEventListener('resize', onWindowResize, { passive: true });
		document.addEventListener('pointerdown', onDocPointerDown, { capture: true });
		document.addEventListener('keydown', onKeydown, { capture: true });
		document.addEventListener('keyup', onKeyupGlobal, { capture: true });
	});
	onDestroy(() => {
		window.removeEventListener('resize', onWindowResize);
		document.removeEventListener('pointerdown', onDocPointerDown, { capture: true } as any);
		document.removeEventListener('keydown', onKeydown, { capture: true } as any);
		document.removeEventListener('keyup', onKeyupGlobal, { capture: true } as any);
		detailsCleanups.forEach(fn => fn());
		detailsCleanups = [];
	});

	// derived booleans
	let isFolder = $derived(!!target?.isFolder);
	let isFile = $derived(!!target?.isFile);
	let hasTarget = $derived(!!target);
	let showPasteActive = $derived((canPaste != null ? !!canPaste : _canPaste) && !localPasteCleared);
	let showPasteDisabled = $derived(localPasteCleared);
	let showPasteVisible = $derived(showPaste && (showPasteActive || showPasteDisabled));
	let showPasteLabel = $derived(showPasteActive && hasClipboardItems);
	let showCancelEffective = $derived(showCancel && !localPasteCleared);
	let showCopyEffective = $derived(localPasteCleared ? hasTarget : showCopy);
	let showCutEffective = $derived(localPasteCleared ? hasTarget : showCut);
	let showRenameEffective = $derived(localPasteCleared ? hasTarget : showRename);
	let showDeleteEffective = $derived(localPasteCleared ? hasTarget : showDelete);
	let showBookmarkEffective = $derived(localPasteCleared ? hasTarget : showBookmark);
	let showPermanentDeleteEffective = $derived(localPasteCleared ? hasTarget : showPermanentDelete);

	// 🔍 SEARCH: "shift hover delete" - holding Shift while hovering the Delete quick button
	// arms permanent delete: label swaps to "Permanently delete" and click fires 'delete-permanent'.
	let deleteHovered = $state(false);
	let shiftHeld = $state(false);
	let permanentDeleteArmed = $derived(
		deleteHovered && shiftHeld && showPermanentDeleteEffective && hasTarget
	);

	function normalizePinnedPath(path: string): string {
		const normalized = (path ?? '').trim().replace(/\//g, '\\').replace(/\\+$/g, '');
		return normalized.toLowerCase();
	}

	let targetIsPinned = $derived(
		!!(
			target?.path &&
			$pinnedRaw.some((item) => normalizePinnedPath(item.path) === normalizePinnedPath(target.path))
		)
	);
	let sidebarPinLabel = $derived(targetIsPinned ? 'Unpin from Sidebar' : 'Pin to Sidebar');

	// 🔍 SEARCH: "context menu dragging" - drag via dedicated grip handle only
	// CRITICAL for next agent: plain mouse-based drag using document mousemove/mouseup.
	// computedLeft/computedTop are $state, so DOM updates automatically when they change.
	let dragOffsetX = 0;
	let dragOffsetY = 0;
	let dragRootW = 0;
	let dragRootH = 0;

	function handleDragStart(e: MouseEvent) {
		// Must originate on the grip bar itself
		const tgt = e.target as HTMLElement;
		if (!tgt.closest('.ctx-menu-grip')) return;

		e.preventDefault();
		e.stopPropagation();

		if (rootEl) {
			const r = rootEl.getBoundingClientRect();
			dragRootW = r.width;
			dragRootH = r.height;
		}

		dragOffsetX = e.clientX - computedLeft;
		dragOffsetY = e.clientY - computedTop;

		function onMove(ev: MouseEvent) {
			const vw = window.innerWidth;
			const vh = window.innerHeight;
			computedLeft = Math.max(20 - dragRootW, Math.min(vw - 20, ev.clientX - dragOffsetX));
			computedTop  = Math.max(20 - dragRootH, Math.min(vh - 20, ev.clientY - dragOffsetY));
		}

		function onUp() {
			document.removeEventListener('mousemove', onMove);
			document.removeEventListener('mouseup', onUp);
		}

		document.addEventListener('mousemove', onMove);
		document.addEventListener('mouseup', onUp);
	}

	// accessibility label
	let menuLabel = $derived(target?.path
		? `Context menu for ${target.isFolder ? 'folder' : 'item'} ${target.path}`
		: 'Context menu');
</script>

{#if visible}
	<div
		bind:this={rootEl}
		class="fixed z-[79] rounded-2xl bg-base-100 border border-base-content/30 shadow-xl overflow-hidden"
		style="left: {`${renderLeft}px`}; top: {`${renderTop}px`}; visibility: {measured ? 'visible' : 'hidden'};"
		aria-hidden={visible ? 'false' : 'true'}
		role="dialog"
		aria-label={menuLabel}
		aria-modal="true"
	>
		<!-- 🔍 SEARCH: "context menu grip handle" - dedicated drag handle at top -->
		<div
			class="ctx-menu-grip flex justify-center items-center py-1 cursor-grab active:cursor-grabbing select-none hover:bg-base-200/50 transition-colors"
			onmousedown={handleDragStart}
			title={$uiText("ui.foldertree.drag_to_move_menu" /* Drag to move menu */, "Drag to move menu")}
			role="button"
			tabindex="-1"
		>
			<div class="flex gap-1">
				<span class="block w-1.5 h-1.5 rounded-full bg-base-content/30"></span>
				<span class="block w-1.5 h-1.5 rounded-full bg-base-content/30"></span>
				<span class="block w-1.5 h-1.5 rounded-full bg-base-content/30"></span>
				<span class="block w-1.5 h-1.5 rounded-full bg-base-content/30"></span>
				<span class="block w-1.5 h-1.5 rounded-full bg-base-content/30"></span>
			</div>
		</div>
		<!-- Card shell -->
		<div
			bind:this={menuEl}
			class="bg-base-100"
			style="max-width: {maxWidthPx * 1.2}px; min-width: 352px; max-height: min(calc(100vh - 24px), 660px); overflow-y: auto; overflow-x: hidden;"
		>
			<!-- 🔍 SEARCH: "quick actions padding" - minimal gap around Copy/Cut/Delete buttons -->
			<!-- Quick Actions Row - Decision Logic: icon on top, label under it (vertical stack) -->
			<div bind:this={quickRowEl} class="px-2 pt-2 pb-2">
				<div class="flex gap-1 items-center">
					{#if showCopyEffective}
						<button
							class="btn btn-ghost btn-sm rounded-xl flex-1 min-w-0 h-14 flex flex-col flex-nowrap items-center justify-center gap-0.5 px-1"
							onclick={() => fire('copy')}
							{...dataAttrs()}
							title={$uiText("gs.menu.copy" /* Copy */, "Copy")}
						>
							<span class="inline-flex shrink-0 items-center justify-center w-4 h-4 text-lg leading-none">📋</span>
							<span class="text-[10px] leading-none tracking-tight whitespace-nowrap">{$uiText("gs.menu.copy" /* Copy */, "Copy")}</span>
						</button>
					{/if}

					{#if showCutEffective}
						<button
							class="btn btn-ghost btn-sm rounded-xl flex-1 min-w-0 h-14 flex flex-col flex-nowrap items-center justify-center gap-0.5 px-1"
							onclick={() => fire('cut')}
							{...dataAttrs()}
							title={$uiText("gs.menu.cut" /* Cut */, "Cut")}
						>
							<span class="inline-flex shrink-0 items-center justify-center w-4 h-4 text-lg leading-none">✂️</span>
							<span class="text-[10px] leading-none tracking-tight whitespace-nowrap">{$uiText("gs.menu.cut" /* Cut */, "Cut")}</span>
						</button>
					{/if}

					{#if showPasteVisible}
						{#if showPasteActive && showCancelEffective}
							<!-- Active paste with bin (clear clipboard) icon -->
							<div class="paste-group flex-1 min-w-0 flex flex-col">
								<button
									class="btn btn-ghost btn-sm rounded-xl w-full min-w-0 h-14 flex flex-col flex-nowrap items-center justify-center gap-0.5 px-1"
									onclick={() => fire('paste')}
									{...dataAttrs()}
									title={$uiText("gs.menu.paste" /* Paste */, "Paste")}
								>
									<span class="inline-flex shrink-0 items-center justify-center w-4 h-4 text-lg leading-none">📥</span>
									<span class="text-[10px] leading-none tracking-tight whitespace-nowrap">{$uiText("gs.menu.paste" /* Paste */, "Paste")}</span>
									{#if showPasteLabel}
										<span
											class="w-full text-center truncate text-[10px] leading-none opacity-70 px-0.5"
											title={clipboardPrimaryName || clipboardLabel}
										>
											{clipboardLabel}
										</span>
									{/if}
								</button>
								<div class="flex items-center justify-center gap-0.5 pt-0.5">
									{#if showPasteLabel}
										<button
											class="btn btn-ghost btn-sm btn-circle kebab-btn"
											onclick={(e) => { e.stopPropagation(); toggleClipboardList(); }}
											{...dataAttrs()}
											title={$uiText("ui.clipboard.show_clipboard_items" /* Show clipboard items */, "Show clipboard items")}
										>
											⋮
										</button>
									{/if}
									<button
										class="btn btn-ghost btn-sm btn-circle clear-btn"
										onclick={() => fire('cancel')}
										{...dataAttrs()}
										title={$uiText("ui.foldertree.clear_clipboard" /* Clear Clipboard */, "Clear Clipboard")}
									>
										<svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
											<path d="M7 14l-3 8h4l1-4"/>
											<path d="M10 14l0 8"/>
											<path d="M13 14l0 8"/>
											<path d="M16 14l2 8"/>
											<rect x="5" y="12" width="13" height="3" rx="1"/>
											<line x1="11.5" y1="2" x2="11.5" y2="12"/>
										</svg>
									</button>
								</div>
							</div>
						{:else}
							<!-- Normal paste button (active or disabled/grayed) -->
							{#if showPasteLabel}
								<div class="paste-group flex-1 min-w-0 flex flex-col">
									<button
										class="btn btn-ghost btn-sm rounded-xl w-full min-w-0 h-14 flex flex-col flex-nowrap items-center justify-center gap-0.5 px-1"
										class:opacity-30={showPasteDisabled}
										onclick={() => {
											if (!showPasteDisabled) fire('paste');
										}}
										{...dataAttrs(showPasteDisabled)}
										title={$uiText("gs.menu.paste" /* Paste */, "Paste")}
									>
										<span class="inline-flex shrink-0 items-center justify-center w-4 h-4 text-lg leading-none">📥</span>
										<span class="text-[10px] leading-none tracking-tight whitespace-nowrap">{$uiText("gs.menu.paste" /* Paste */, "Paste")}</span>
										<span
											class="w-full text-center truncate text-[10px] leading-none opacity-70 px-0.5"
											title={clipboardPrimaryName || clipboardLabel}
										>
											{clipboardLabel}
										</span>
									</button>
									<div class="flex items-center justify-center gap-0.5 pt-0.5">
										<button
											class="btn btn-ghost btn-sm btn-circle kebab-btn"
											onclick={(e) => { e.stopPropagation(); toggleClipboardList(); }}
											{...dataAttrs()}
											title={$uiText("ui.clipboard.show_clipboard_items" /* Show clipboard items */, "Show clipboard items")}
										>
											⋮
										</button>
									</div>
								</div>
							{:else}
								<button
										class="btn btn-ghost btn-sm rounded-xl flex-1 min-w-0 h-14 flex flex-col flex-nowrap items-center justify-center gap-0.5 px-1"
										class:opacity-30={showPasteDisabled}
										onclick={() => {
											if (!showPasteDisabled) fire('paste');
										}}
										{...dataAttrs(showPasteDisabled)}
										title={$uiText("gs.menu.paste" /* Paste */, "Paste")}
									>
										<span class="inline-flex shrink-0 items-center justify-center w-4 h-4 text-lg leading-none">📥</span>
										<span class="text-[10px] leading-none tracking-tight whitespace-nowrap">{$uiText("gs.menu.paste" /* Paste */, "Paste")}</span>
									</button>
							{/if}
						{/if}
					{/if}

					{#if showRenameEffective}
						<button
							class="btn btn-ghost btn-sm rounded-xl flex-1 min-w-0 h-14 flex flex-col flex-nowrap items-center justify-center gap-0.5 px-1"
							onclick={() => fire('rename')}
							{...dataAttrs()}
							title={$uiText("ui.common.rename" /* Rename */, "Rename")}
						>
							<span class="inline-flex shrink-0 items-center justify-center w-4 h-4 text-lg leading-none">✏️</span>
							<span class="text-[10px] leading-none tracking-tight whitespace-nowrap">{$uiText("ui.common.rename", "Rename")}</span>
						</button>
					{/if}

					{#if showDeleteEffective}
						<button
							class="btn btn-ghost btn-sm rounded-xl flex-1 min-w-0 h-14 flex flex-col flex-nowrap items-center justify-center gap-0.5 px-1"
							class:text-error={permanentDeleteArmed}
							onclick={(e) => fire(e.shiftKey && showPermanentDeleteEffective && hasTarget ? 'delete-permanent' : 'delete')}
							onmouseenter={() => (deleteHovered = true)}
							onmouseleave={() => (deleteHovered = false)}
							{...dataAttrs()}
							title={$uiText("ui.copy.delete_permanently_delete_shift_click" /* Delete Permanently delete Shift+Click */, "Delete\nPermanently delete Shift+Click")}
						>
							<span class="inline-flex shrink-0 items-center justify-center w-4 h-4 text-lg leading-none">🗑️</span>
							{#if permanentDeleteArmed}
								<span class="text-[9px] leading-tight tracking-tight text-center max-w-full">{$uiText("ui.foldertree.permanently_delete" /* Permanently delete */, "Permanently delete")}</span>
							{:else}
								<span class="text-[10px] leading-none tracking-tight whitespace-nowrap">{$uiText("common.delete" /* Delete */, "Delete")}</span>
							{/if}
						</button>
					{/if}

					{#if showBookmarkEffective}
						<button
							class="btn btn-ghost btn-sm rounded-xl flex-1 min-w-0 h-14 flex flex-col flex-nowrap items-center justify-center gap-0.5 px-1"
							onclick={() => fire('bookmark')}
							{...dataAttrs()}
							title={$uiText("ui.foldertree.bookmark" /* Bookmark */, "Bookmark")}
						>
							<span class="inline-flex shrink-0 items-center justify-center w-4 h-4 text-lg leading-none">⭐</span>
							<span class="text-[10px] leading-none tracking-tight whitespace-nowrap">{$uiText("ui.foldertree.bookmark" /* Bookmark */, "Bookmark")}</span>
						</button>
					{/if}
				</div>
			</div>

			<!-- 🔍 SEARCH: "divider spacing" - draggable divider between quick actions and menu items -->
			<!-- Divider (only show if any quick actions are visible) -->
			{#if showCopyEffective || showCutEffective || showPasteVisible || showRenameEffective || showDeleteEffective || showBookmarkEffective || showCancelEffective}
				<div
					class="ctx-menu-grip px-2 py-1 cursor-grab active:cursor-grabbing select-none hover:bg-base-200/40 transition-colors"
					onmousedown={handleDragStart}
					title={$uiText("ui.foldertree.drag_to_move_menu" /* Drag to move menu */, "Drag to move menu")}
					role="button"
					tabindex="-1"
				>
					<div class="divider my-0"></div>
				</div>
			{/if}

			<!-- Text Menu Items -->
			<div class="px-1 pb-0.5">
				<ul class="menu menu-compact bg-base-100 bg-opacity-100">
					{#if !target}
						{#if showEmptySelectionGroup}
							<li>
								<button
									class="justify-between"
									{...dataAttrs()}
									onclick={() => fire('select-all')}
								>
									<span>{$uiText("ui.foldertree.select_all_unselect_all" /* Select All / Unselect All */, "Select All / Unselect All")}</span>
								</button>
							</li>
							<li>
								<details>
									<summary class="justify-between">{$uiText("ui.foldertree.view" /* View */, "View")}</summary>
									<ul>
										<li><button class="justify-between" {...dataAttrs()} onclick={() => fire('view-details')}><span>{$uiText("system.details", "Details")}</span></button></li>
										<li><button class="justify-between" {...dataAttrs()} onclick={() => fire('view-list')}><span>{$uiText("ui.foldertree.list" /* List */, "List")}</span></button></li>
										<li><button class="justify-between" {...dataAttrs()} onclick={() => fire('view-grid')}><span>{$uiText("preview.toolbar.grid", "Grid")}</span></button></li>
										<li><button class="justify-between" {...dataAttrs()} onclick={() => fire('view-gallery')}><span>{$uiText("ui.foldertree.gallery" /* Gallery */, "Gallery")}</span></button></li>
									</ul>
								</details>
							</li>
							<li>
								<details>
									<summary class="justify-between">{$uiText("sortGroup.size", "Size")}</summary>
									<ul>
										<li><button class="justify-between" {...dataAttrs()} onclick={() => fire('size-xl')}><span>{$uiText("ui.foldertree.xl_extra_large" /* XL - Extra-large */, "XL - Extra-large")}</span></button></li>
										<li><button class="justify-between" {...dataAttrs()} onclick={() => fire('size-l')}><span>{$uiText("ui.foldertree.l_large" /* L - Large */, "L - Large")}</span></button></li>
										<li><button class="justify-between" {...dataAttrs()} onclick={() => fire('size-m')}><span>{$uiText("ui.foldertree.m_medium" /* M - Medium */, "M - Medium")}</span></button></li>
										<li><button class="justify-between" {...dataAttrs()} onclick={() => fire('size-s')}><span>{$uiText("ui.foldertree.s_small" /* S - Small */, "S - Small")}</span></button></li>
									</ul>
								</details>
							</li>
							<li>
								<details>
									<summary class="justify-between">{$uiText("recent.sortBy", "Sort by")}</summary>
									<ul>
										<li><button class="justify-between" {...dataAttrs()} onclick={() => fire('sort-by-name')}><span>{$uiText("sortGroup.name", "Name")}</span></button></li>
										<li><button class="justify-between" {...dataAttrs()} onclick={() => fire('sort-by-date-modified')}><span>{$uiText("sortGroup.dateModified", "Date modified")}</span></button></li>
										<li><button class="justify-between" {...dataAttrs()} onclick={() => fire('sort-by-size')}><span>{$uiText("sortGroup.size", "Size")}</span></button></li>
										<li><button class="justify-between" {...dataAttrs()} onclick={() => fire('sort-by-type')}><span>{$uiText("sortGroup.type", "Type")}</span></button></li>
										<li><button class="justify-between" {...dataAttrs()} onclick={() => fire('sort-by-date-created')}><span>{$uiText("sortGroup.dateCreated", "Date created")}</span></button></li>
									</ul>
								</details>
							</li>
							<li>
								<details>
									<summary class="justify-between">{$uiText("ui.foldertree.group_by" /* Group by */, "Group by")}</summary>
									<ul>
										<li><button class="justify-between" {...dataAttrs()} onclick={() => fire('group-by-name')}><span>{$uiText("sortGroup.name", "Name")}</span></button></li>
										<li><button class="justify-between" {...dataAttrs()} onclick={() => fire('group-by-date-modified')}><span>{$uiText("sortGroup.dateModified", "Date modified")}</span></button></li>
										<li><button class="justify-between" {...dataAttrs()} onclick={() => fire('group-by-size')}><span>{$uiText("sortGroup.size", "Size")}</span></button></li>
										<li><button class="justify-between" {...dataAttrs()} onclick={() => fire('group-by-type')}><span>{$uiText("sortGroup.type", "Type")}</span></button></li>
										<li><button class="justify-between" {...dataAttrs()} onclick={() => fire('group-by-date-created')}><span>{$uiText("sortGroup.dateCreated", "Date created")}</span></button></li>
									</ul>
								</details>
							</li>
						{/if}
						<li>
							<button class="justify-between" {...dataAttrs()} onclick={() => fire('properties')}>
								<span>{$uiText("gs.ctx.properties", "Properties")}</span><kbd class="kbd kbd-xs opacity-60">Alt+Enter</kbd>
							</button>
						</li>
						<li>
							<button
								type="button"
								class="justify-between items-center gap-2"
								class:opacity-40={!hasSelection && targetIsExpanded}
								{...dataAttrs(!hasSelection && targetIsExpanded)}
								onclick={() => { if (hasSelection || !targetIsExpanded) fire(hasSelection ? 'smart-expand-selected' : 'smart-expand'); }}
							>
								<span>{hasSelection ? $uiText("ui.copy.smart_expand_selection" /* Smart Expand Selection */, "Smart Expand Selection") : $uiText("ui.copy.smart_expand" /* Smart Expand */, "Smart Expand")}</span>
								<span class="tooltip tooltip-left" data-tip={$uiText("ui.foldertree.expands_up_to_5_screens_skips_folders_that_only_contain_files_an" /* Expands up to 5 screens. Skips folders that only contain files and folders with lots of files (>10) plus subfolders. */, "Expands up to 5 screens. Skips folders that only contain files and folders with lots of files (>10) plus subfolders.")}>
									<span class="info-bubble" style="background: rgb(59 130 246); color: white;" aria-label={$uiText("ui.foldertree.smart_expand_rules" /* Smart Expand rules */, "Smart Expand rules")}>?</span>
								</span>
							</button>
						</li>
						<li>
							<button class="justify-between" class:opacity-40={!showCollapseAll} {...dataAttrs(!showCollapseAll)} onclick={() => { if (showCollapseAll) fire('collapse-all'); }}>
								<span>{$uiText("gs.ctx.collapseAll", "Collapse All")}</span>
							</button>
						</li>
						<li>
							<button class="justify-between" {...dataAttrs()} onclick={() => fire('refresh')}>
								<span>{$uiText("system.refresh", "Refresh")}</span><kbd class="kbd kbd-xs opacity-60">F5</kbd>
							</button>
						</li>
					{:else if target?.isFolder}
						<li>
							<button class="justify-between" {...dataAttrs()} onclick={() => fire('open-in-panel')}>
								<span>
									{#if ownerPanelId === 'P1'}
										{$uiText("ui.foldertree.open_in_left_panel" /* Open in Left Panel */, "Open in Left Panel")}
									{:else if ownerPanelId === 'P3'}
										{$uiText("ui.foldertree.open_in_this_panel" /* Open in this Panel */, "Open in this Panel")}
									{:else}
										{$uiText("ui.foldertree.open_in_panel" /* Open in Panel */, "Open in Panel")}
									{/if}
								</span>
								<kbd class="kbd kbd-xs opacity-60">Space</kbd>
							</button>
						</li>
						{#if ownerPanelId === 'P1'}
							<li>
								<button class="justify-between" {...dataAttrs()} onclick={() => fire('open-in-p3')}>
									<span>{$uiText("ui.foldertree.open_in_right_panel" /* Open in Right Panel */, "Open in Right Panel")}</span><kbd class="kbd kbd-xs opacity-60">Alt+Space</kbd>
								</button>
							</li>
						{/if}
						<li>
							<button class="justify-between" {...dataAttrs()} onclick={() => fire('open-in-window')}>
								<span>{$uiText("ui.foldertree.open_in_window" /* Open in Window */, "Open in Window")}</span><kbd class="kbd kbd-xs opacity-60">Ctrl+Space</kbd>
							</button>
						</li>
						<li>
							<button class="justify-between" {...dataAttrs()} onclick={() => fire('reveal-in-explorer')}>
								<span>{$uiText("gs.ctx.revealInExplorer", "Reveal in File Explorer")}</span>
							</button>
						</li>
						<li>
							<button class="justify-between" {...dataAttrs()} onclick={() => fire('copy-as-path')}>
								<span>{$uiText("ui.foldertree.copy_as_path" /* Copy as path */, "Copy as path")}</span><kbd class="kbd kbd-xs opacity-60">Ctrl+Shift+C</kbd>
							</button>
						</li>
						<li>
							<button class="justify-between" {...dataAttrs()} onclick={() => fire('properties')}>
								<span>{$uiText("gs.ctx.properties", "Properties")}</span><kbd class="kbd kbd-xs opacity-60">Alt+Enter</kbd>
							</button>
						</li>
						<li>
							<button class="justify-between" {...dataAttrs()} onclick={() => fire('add-to-pinned')}>
								<span>{sidebarPinLabel}</span>
							</button>
						</li>
						<li>
							<button class="justify-between" {...dataAttrs()} onclick={() => fire('zip')}>
								<span>{$uiText("ui.foldertree.compress_to_zip" /* Compress to ZIP */, "Compress to ZIP")}</span>
							</button>
						</li>
						<li>
							<button
								type="button"
								class="justify-between items-center gap-2"
								class:opacity-40={!hasSelection && targetIsExpanded}
								{...dataAttrs(!hasSelection && targetIsExpanded)}
								onclick={() => { if (hasSelection || !targetIsExpanded) fire(hasSelection ? 'smart-expand-selected' : 'smart-expand'); }}
							>
								<span>{hasSelection ? $uiText("ui.copy.smart_expand_selection" /* Smart Expand Selection */, "Smart Expand Selection") : $uiText("ui.copy.smart_expand" /* Smart Expand */, "Smart Expand")}</span>
								<span class="tooltip tooltip-left" data-tip={$uiText("ui.foldertree.expands_up_to_5_screens_skips_folders_that_only_contain_files_an" /* Expands up to 5 screens. Skips folders that only contain files and folders with lots of files (>10) plus subfolders. */, "Expands up to 5 screens. Skips folders that only contain files and folders with lots of files (>10) plus subfolders.")}>
									<span class="info-bubble" style="background: rgb(59 130 246); color: white;" aria-label={$uiText("ui.foldertree.smart_expand_rules" /* Smart Expand rules */, "Smart Expand rules")}>?</span>
								</span>
							</button>
						</li>
						<li>
							<button class="justify-between" class:opacity-40={!showCollapseAll} {...dataAttrs(!showCollapseAll)} onclick={() => { if (showCollapseAll) fire('collapse-all'); }}>
								<span>{$uiText("gs.ctx.collapseAll", "Collapse All")}</span>
							</button>
						</li>
						<li>
							<button class="justify-between" {...dataAttrs()} onclick={() => fire('refresh')}>
								<span>{$uiText("system.refresh", "Refresh")}</span><kbd class="kbd kbd-xs opacity-60">F5</kbd>
							</button>
						</li>
						<li>
							<button class="justify-between" {...dataAttrs()} onclick={() => fire('open-in-terminal')}>
								<span>{$uiText("ui.foldertree.open_in_terminal" /* Open in Terminal */, "Open in Terminal")}</span>
							</button>
						</li>
					{:else if target?.isFile}
						<li>
							<button class="justify-between" {...dataAttrs()} onclick={() => fire('open-preview')}>
								<span>{$uiText("gs.preview.title" /* Preview */, "Preview")}</span><kbd class="kbd kbd-xs opacity-60">Space</kbd>
							</button>
						</li>
						{#if target?.path?.toLowerCase().endsWith('.pdf')}
						<!-- 🔍 SEARCH: "pdf viewer 1 context menu item" - explicit legacy PDF viewer entry remains available after default PDF open moved to viewer v2. -->
						<li>
							<button class="justify-between" {...dataAttrs()} onclick={() => fire('open-pdf-v1')}>
								<span>{$uiText("ui.foldertree.pdf_viewer_1" /* PDF Viewer 1 */, "PDF Viewer 1")}</span>
							</button>
						</li>
						{/if}
						<li>
							<button class="justify-between" {...dataAttrs()} onclick={() => fire('preview-in-window')}>
								<span>{$uiText("ui.foldertree.preview_in_window" /* Preview in Window */, "Preview in Window")}</span><kbd class="kbd kbd-xs opacity-60">Ctrl+Space</kbd>
							</button>
						</li>
						<li>
							<button class="justify-between" {...dataAttrs()} onclick={() => fire('open-with')}>
								<span>{$uiText("ui.foldertree.open_with" /* Open with */, "Open with")}</span><kbd class="kbd kbd-xs opacity-60">Shift+Enter</kbd>
							</button>
						</li>
						{#if conversionPaths.some((path) => converter.targets(path).length)}
							<li>
								<button class="justify-between" {...dataAttrs()} aria-haspopup="dialog"
									onclick={(event) => {
										const anchorEl = event.currentTarget;
										const rect = anchorEl.getBoundingClientRect();
										anchorEl.focus();
										converter.showMenu({
											paths: conversionPaths,
											anchorEl,
											point: { x: rect.right + 4, y: rect.top },
											optionsInPreview: false,
											onSelect: safeClose
										});
									}}
								>
									<span>{$_('converter.convertTo')}</span><span aria-hidden="true">›</span>
								</button>
							</li>
						{/if}
						<li>
							<button class="justify-between" {...dataAttrs()} onclick={() => fire('reveal-in-explorer')}>
								<span>{$uiText("gs.ctx.revealInExplorer", "Reveal in File Explorer")}</span>
							</button>
						</li>
						<li>
							<button class="justify-between" {...dataAttrs()} onclick={() => fire('copy-as-path')}>
								<span>{$uiText("ui.foldertree.copy_as_path" /* Copy as path */, "Copy as path")}</span><kbd class="kbd kbd-xs opacity-60">Ctrl+Shift+C</kbd>
							</button>
						</li>
						<li>
							<button class="justify-between" {...dataAttrs()} onclick={() => fire('properties')}>
								<span>{$uiText("gs.ctx.properties", "Properties")}</span><kbd class="kbd kbd-xs opacity-60">Alt+Enter</kbd>
							</button>
						</li>
						<li>
							<button class="justify-between" {...dataAttrs()} onclick={() => fire('add-to-pinned')}>
								<span>{sidebarPinLabel}</span>
							</button>
						</li>
						<!-- 🔍 File compare (compare-v1) -->
						{#if compareRemembered}
							<li>
								<button class="justify-between" {...dataAttrs()} onclick={() => fire('compare-with-selected')}>
									<!-- Search label: Compare with Selected -->
									<span>{$_('diff.menu.withSelected')}</span>
								</button>
							</li>
						{/if}
						<li>
							<button class="justify-between" {...dataAttrs()} onclick={() => fire('select-for-compare')}>
								<!-- Search label: Select for Compare -->
								<span>{$_('diff.menu.select')}</span>
							</button>
						</li>
						{#if compareTwoChecked}
							<li>
								<button class="justify-between" {...dataAttrs()} onclick={() => fire('compare-selected')}>
									<!-- Search label: Compare Selected Files -->
									<span>{$_('diff.menu.selected')}</span>
								</button>
							</li>
						{/if}
						{#if compareOneEach}
							<li>
								<button class="justify-between" {...dataAttrs()} onclick={() => fire('compare-files')}>
									<!-- Search label: Compare Files -->
									<span>{$_('diff.menu.files')}</span>
								</button>
							</li>
						{/if}
						<li>
							<button class="justify-between" {...dataAttrs()} onclick={() => fire('compare-with')}>
								<!-- Search label: Compare with… -->
								<span>{$_('diff.menu.with')}</span>
							</button>
						</li>
						{#if compareContents}
							<li>
								<button class="justify-between" {...dataAttrs()} onclick={() => fire('compare-contents')}>
									<!-- Search label: Compare File Contents -->
									<span>{$_('diff.menu.contents')}</span>
								</button>
							</li>
						{/if}
						<li>
							<button class="justify-between" {...dataAttrs()} onclick={() => fire('zip')}>
								<span>{$uiText("ui.foldertree.compress_to_zip" /* Compress to ZIP */, "Compress to ZIP")}</span>
							</button>
						</li>
						<li>
							<button class="justify-between" {...dataAttrs()} onclick={() => fire('refresh')}>
								<span>{$uiText("system.refresh", "Refresh")}</span><kbd class="kbd kbd-xs opacity-60">F5</kbd>
							</button>
						</li>
						<li>
							<button class="justify-between" {...dataAttrs()} onclick={() => fire('open-in-terminal')}>
								<span>{$uiText("ui.foldertree.open_in_terminal" /* Open in Terminal */, "Open in Terminal")}</span>
							</button>
						</li>
					{/if}

					{#if $historyState.canUndo || $historyState.canRedo || imageDeleteActions.length}
						<li class="menu-title mt-1 opacity-60"><span>{$uiText("converter.historyAction", "History")}</span></li>
					{/if}

					{#if $historyState.canUndo}
						<li>
							<button
								class="justify-between items-center gap-2"
								onclick={(e) => { e.stopPropagation(); handleUndoClick(); }}
								{...dataAttrs()}
							>
								<span>{$historyState.nextUndoLabel ?? $uiText("common.undo" /* Undo */, "Undo")}</span>
								<span class="flex items-center gap-2">
									<kbd class="kbd kbd-xs opacity-60">Ctrl+Z</kbd>
									{#if $historyState.nextUndoSummary}
										<span
											class="tooltip tooltip-left"
											data-tip={$historyState.nextUndoSummary}
											aria-label={$historyState.nextUndoSummary}
										>
											<span class="info-bubble" aria-hidden="true">i</span>
										</span>
									{/if}
								</span>
							</button>
						</li>
					{/if}

					{#each imageDeleteActions as action (action.run)}
						<li>
							<button class="justify-between" {...dataAttrs($imageTrashBusy)} disabled={$imageTrashBusy}
								title={action.summary ?? undefined}
								onclick={(event) => { event.stopPropagation(); safeClose(); void action.run(); }}>
								<span>{action.label}</span>
							</button>
						</li>
					{/each}

					{#if $historyState.canRedo}
						<li>
							<button
								class="justify-between items-center gap-2"
								onclick={(e) => { e.stopPropagation(); handleRedoClick(); }}
								{...dataAttrs()}
							>
								<span>{$historyState.nextRedoLabel ?? $uiText("common.redo" /* Redo */, "Redo")}</span>
								<span class="flex items-center gap-2">
									<kbd class="kbd kbd-xs opacity-60">Ctrl+Y</kbd>
									{#if $historyState.nextRedoSummary}
										<span
											class="tooltip tooltip-left"
											data-tip={$historyState.nextRedoSummary}
											aria-label={$historyState.nextRedoSummary}
										>
											<span class="info-bubble" aria-hidden="true">i</span>
										</span>
									{/if}
								</span>
							</button>
						</li>
					{/if}


				{#if extraItems?.length}
					<li class="menu-title mt-1 opacity-60"><span>{$uiText("ui.foldertree.integrations" /* Integrations */, "Integrations")}</span></li>
					{#each extraItems as item (item.id)}
							<li>
								<button
									class="justify-between"
									{...dataAttrs(!!item.disabled)}
									disabled={!!item.disabled}
									onclick={() => fire(item.action)}
								>
									<span>{item.label}</span>
									{#if item.hotkey}<kbd class="kbd kbd-xs opacity-60">{item.hotkey}</kbd>{/if}
								</button>
							</li>
						{/each}
					{/if}

					{#if ownerPanelId === 'P2' || ownerPanelId === 'P3'}
						<li class="menu-title mt-1 opacity-60"><span>{$uiText("ui.foldertree.panel" /* Panel */, "Panel")}</span></li>
						<li>
							<button class="justify-between" {...dataAttrs()} onclick={() => fire('close-panel')}>
								<span>{$uiText("ui.foldertree.close_the_panel" /* Close the panel */, "Close the panel")}</span>
							</button>
						</li>
					{/if}
				</ul>
			</div>

			<!-- Footer (+New …) -->
			{#if showNewFolder || showNewFile}
				<div class="px-2 py-2">
					<div class="flex gap-1.5">
						{#if showNewFolder}
							<button
							class="btn btn-outline btn-xs rounded-lg grow justify-start text-xs h-7"
							{...dataAttrs()}
							onclick={() => fire('new-folder')}
							>{$uiText("ui.foldertree.new_folder" /* + New Folder */, "+ New Folder")}
							</button>
						{/if}
						{#if showNewFile}
							<button
							class="btn btn-outline btn-xs rounded-lg grow justify-start text-xs h-7"
							{...dataAttrs()}
							onclick={() => fire('new-file')}
							>{$uiText("ui.foldertree.new_file" /* + New File */, "+ New File")}
							</button>
						{/if}
					</div>
				</div>
			{/if}
		</div>
	</div>
{/if}

<style>
	/* 🔍 SEARCH: "paste mini controls" - kebab/clear sit in a small row under the Paste button */
	.paste-group {
		display: flex;
		flex-direction: column;
		flex: 1;
		min-width: 0;
	}

	.clear-btn {
		width: 22px;
		height: 22px;
		min-height: 22px;
		padding: 0;
		font-size: 14px;
		line-height: 1;
		opacity: 0.6;
		border: 1px solid hsl(var(--bc) / 0.2);
		background: hsl(var(--b1));
	}

	.kebab-btn {
		width: 22px;
		height: 22px;
		min-height: 22px;
		padding: 0;
		font-size: 14px;
		line-height: 1;
		opacity: 0.6;
		border: 1px solid hsl(var(--bc) / 0.2);
		background: hsl(var(--b1));
	}

	.kebab-btn:hover {
		opacity: 1;
		background: hsl(var(--b3) / 0.35);
		border-color: hsl(var(--bc) / 0.35);
	}

	:global(.menu-compact :where(li > button)) {
		padding-top: 0.25rem;
		padding-bottom: 0.25rem;
		min-height: 1.75rem;
	}

	.clear-btn:hover {
		opacity: 1;
		background: hsl(var(--er) / 0.15);
		border-color: hsl(var(--er));
		color: hsl(var(--er));
	}

	.info-bubble {
		display: inline-flex;
		align-items: center;
		justify-content: center;
		width: 16px;
		height: 16px;
		border-radius: 9999px;
		font-size: 10px;
		font-weight: 600;
		background: hsl(var(--b3) / 0.4);
		color: hsl(var(--bc) / 0.7);
	}

	.info-bubble:hover {
		background: hsl(var(--b3) / 0.6);
		color: hsl(var(--bc));
	}

	/* ✅ Enable multi-line tooltips with \n line breaks */
	.tooltip::before,
	.tooltip::after {
		white-space: pre-line;
		max-width: 250px;
		text-align: left;
	}
</style>
