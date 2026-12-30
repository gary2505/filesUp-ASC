<!--
  FILE: src/lib/P3/Preview/preview-toolbar.svelte
  Action bar extracted from P3-preview.svelte.
  Owns the filename display, nav arrows, zoom block, crop toggle, RotateMenu,
  save-status badge, delete, open/reveal/reload/close buttons, and ℹ️ tooltip.
	Trigger callbacks for file navigation/close are delegated to parent guard logic.

  USED BY: P3-preview.svelte
-->
<script lang="ts">
	import PanelCloseButton from '$lib/features/panels/panel-close-button.svelte';
	import type { Snippet } from 'svelte';
	import { _ } from 'svelte-i18n';
	import type { ZoomController }     from './use-zoom.svelte.ts';
	import type { TransformController } from './use-transform.svelte.ts';
	import type { OfficeLayoutMode, OfficeToolbarActions } from '$lib/office-v1-2/office-types';
	import LockStatus from '$lib/office-v1-2/lock-status.svelte';
	import RotateMenu from './rotate-menu.svelte';
	import ResizePopover from './resize.svelte';
	import ColorMiniPalette from './drawing/color-mini-palette.svelte';
	import RenderModeToggle from './render-mode-toggle.svelte';
	import { rotateMenuStore, closeRotateMenu, rotateMenuAutoClosedAt } from './rotate-menu.store';
	import { cropToolbarStore } from './crop-toolbar.store';
	import ConverterEntry from '$lib/file-converter/converter-v1-0/entry.svelte';

import type { DrawingController } from './drawing/drawing-controller.svelte';

	interface Props {
		path:          string;
		kind:          string;
		url:           string | null;
		isProjectPreview?: boolean;
		projectDirty?: boolean;
		zoomCtl:       ZoomController;
		tfmCtl:        TransformController;
		canShowImageViewport: boolean;
		canDraw:       boolean;
		canSaveDrawingImage?: boolean;
		canSaveDrawingProject?: boolean;
		canUseNavigator: boolean;
		navPinned:     boolean;
		cropMode:      boolean;
		drawMode:      boolean;
		cropApplied:   boolean;
		isDeleting:    boolean;
		undoEnabled?:  boolean;
		redoEnabled?:  boolean;
		onUndoAction?: () => void;
		onRedoAction?: () => void;
		srcWidth?:     number;
		srcHeight?:    number;
		srcFilesize?:  number;
		srcDpi?:       number;
		showResize?:   boolean;
		onNavPin:      () => void;
		onCropToggle:  () => void;
		onDrawToggle:  () => void;
		onSaveDrawingImage?: () => void | Promise<void>;
		onSaveDrawingProject?: () => void | Promise<void>;
		/** Opens the drawing Save As Copy dialog (tpl save-copy) for the current image. */
		onSaveDrawingImageCopy?: () => void;
		onEnhanceOpen: () => void;
		onDelete:      () => void;
		/** Unsaved text edits in the code editor → warning circle after the file name. */
		codeDirty?:    boolean;
		/** Click on the warning circle saves the file without a dialog. */
		onSaveCode?:   () => void;
		/** Real on-disk text file in the code editor → File menu gets Save / Save As Copy. */
		canSaveCode?:  boolean;
		/** Opens the Save As Copy dialog (tpl save-copy) for the code editor text. */
		onSaveCodeCopy?: () => void;
		onOpenExternally: () => void;
		onOpenNewWindow:  () => void;
		onReveal:      () => void;
		onOpenNewDialog?: () => void;
		onReload:      () => void;
		onClose:       () => void;
		showCloseButton?: boolean;
		/** Drawing controller for ruler/grid state (single caller P3-preview always passes it) */
		drawingController: DrawingController;
		/** Bounding element for the rotate-menu drag (should be the full preview panel). */
		boundsEl?:     HTMLElement | null;
		/** Called by rotate trigger to deactivate crop mode before opening the rotate menu. */
		onCloseCrop?:  () => void;
		/** Preview full mode state (image + text/code) — toggle sits left of the >> overflow button. */
		fullMode?:     boolean;
		onToggleFullMode?: () => void;
		/** Toggle the code-editor find widget (txt/code preview) — button sits left of full mode. */
		onOpenSearch?: () => void;
		/** Find widget open state — lights the toolbar toggle up (also tracks Ctrl+F/Esc). */
		searchOpen?: boolean;
		/** 🔍 SEARCH: "sections toolbar toggle" - sections rail (md headings / txt blocks /
		 *  60-line pages) show-hide; button sits between the find toggle and full mode. */
		onToggleSections?: () => void;
		sectionsOpen?: boolean;
		/** 🔍 SEARCH: "render mode toggle" - Source/Preview/Split after the file name;
		 *  null hides the group (non-document kinds). */
		renderMode?: 'source' | 'preview' | 'split' | null;
		onSetRenderMode?: (mode: 'source' | 'preview' | 'split') => void;
		/** 🔍 SEARCH: "office navbar actions" - office-v1-2 editor actions lifted into this
		 *  navbar while the embedded editor runs chromeless; renders the button cluster
		 *  right of the tools row plus Save/Save Copy in the File menu. null = not an office doc. */
		officeActions?: OfficeToolbarActions | null;
		/** Absolute center slot of the toolbar row (pointer-events-none wrapper — the
		 *  dockable txt doc-view zoom bar re-enables pointer events itself). */
		center?:    Snippet;
		leading?:   Snippet;
		fileActions?: Snippet;
		/** Reports the toolbar root element when bound (doc-zoom-dock drop zone). */
		onRootEl?:  (el: HTMLDivElement | null) => void;
	}

	let {
		path, kind, url,
		zoomCtl, tfmCtl,
		canShowImageViewport, canDraw,
		isProjectPreview = false,
		projectDirty = false,
		canSaveDrawingImage = false,
		canSaveDrawingProject = false,
		canUseNavigator, navPinned,
		cropMode, drawMode, cropApplied, isDeleting,
		undoEnabled,
		redoEnabled,
		onUndoAction,
		onRedoAction,
		srcWidth = 0, srcHeight = 0,
		srcFilesize = 0,
		srcDpi = 300,
		showResize = $bindable(false),
		onNavPin, onCropToggle, onDrawToggle, onSaveDrawingImage, onSaveDrawingProject, onSaveDrawingImageCopy, onDelete,
		onEnhanceOpen, codeDirty = false, onSaveCode, canSaveCode = false, onSaveCodeCopy,
		onOpenExternally, onOpenNewWindow,
		onReveal, onOpenNewDialog, onReload, onClose, leading, fileActions,
		showCloseButton = true,
		boundsEl, onCloseCrop,
		drawingController,
		fullMode = false,
		onToggleFullMode,
		onOpenSearch,
		searchOpen = false,
		onToggleSections,
		sectionsOpen = false,
		renderMode = null,
		onSetRenderMode,
		officeActions = null,
		center,
		onRootEl,
	}: Props = $props();

	// Report the toolbar root element (doc-zoom-dock toolbar-center drop zone).
	$effect(() => {
		onRootEl?.(toolbarRootEl);
	});

	// 🔍 SEARCH: "office navbar actions" - office docs switch Source (extracted
	// text) / Preview (rendered pages); reuses RenderModeToggle with two items.
	// Search label: Source — extracted plain text | Preview — rendered document pages (office layout tooltips)

	const officeLayoutItems: { value: 'source' | 'preview'; titleKey: string }[] = [

		{ value: 'source', titleKey: 'preview.layout.officeSourceTitle' },

		{ value: 'preview', titleKey: 'preview.layout.officePreviewTitle' }

	];

	// ── Resize popover state ─────────────────────────────────────────────
	let resizeBtnEl: HTMLButtonElement | null = $state(null);
	let gridMenuOpen = $state(false);
	let gridAdvancedOpen = $state(false);
	let fileMenuOpen = $state(false);
	let isGridMenuDragging = $state(false);
	let gridMenuOffsetX = $state(-250);
	let gridMenuOffsetY = $state(0);
	let gridDragStartClientX = $state(0);
	let gridDragStartClientY = $state(0);
	let gridDragStartOffsetX = $state(0);
	let gridDragStartOffsetY = $state(0);
	let gridColorPaletteOpen = $state(false);
	let gridColorAnchorRect = $state<{ left: number; bottom: number } | null>(null);
	let gridColorTarget = $state<'minor' | 'major' | 'center' | 'guides'>('minor');
	let gridMinorColorBtnEl: HTMLButtonElement | null = $state(null);
	let gridMajorColorBtnEl: HTMLButtonElement | null = $state(null);
	let gridCenterColorBtnEl: HTMLButtonElement | null = $state(null);
	let gridGuidesColorBtnEl: HTMLButtonElement | null = $state(null);
	let gridMenuEl: HTMLDivElement | null = $state(null);
	let gridFirstControlEl: HTMLInputElement | null = $state(null);
	let rulesMenuOpen = $state(false);
	let isRulesMenuDragging = $state(false);
	let rulesMenuOffsetX = $state(-250);
	let rulesMenuOffsetY = $state(0);
	let rulesDragStartClientX = $state(0);
	let rulesDragStartClientY = $state(0);
	let rulesDragStartOffsetX = $state(0);
	let rulesDragStartOffsetY = $state(0);
	let rulesColorPaletteOpen = $state(false);
	let rulesColorAnchorRect = $state<{ left: number; bottom: number } | null>(null);
	let rulesColorTarget = $state<'bg' | 'guides'>('bg');
	let rulesBgColorBtnEl: HTMLButtonElement | null = $state(null);
	let rulesGuidesColorBtnEl: HTMLButtonElement | null = $state(null);
	let rulesMenuEl: HTMLDivElement | null = $state(null);
	let rulesFirstControlEl: HTMLInputElement | null = $state(null);
	let lastRulesPopupOpenRequestId = $state(0);
	let prevGridMenuOpen = $state(false);
	let prevRulesMenuOpen = $state(false);

	function closeGridMenu(): void {
		gridMenuOpen = false;
		isGridMenuDragging = false;
		gridAdvancedOpen = false;
		gridColorPaletteOpen = false;
	}

	function toggleGridMenu(): void {
		gridMenuOpen = !gridMenuOpen;
	}

	function closeRulesMenu(): void {
		rulesMenuOpen = false;
		isRulesMenuDragging = false;
		rulesColorPaletteOpen = false;
	}

	// 🔍 SEARCH: "popup viewport clamp" - Rules/Grid settings + Tools popups stay fully inside the window
	// Intent: popups anchored at right-side icons (or opened from the >> popup) overflow the right
	// window edge; shift drag offsets so every edge keeps POPUP_EDGE_GAP px from the window edge.
	const POPUP_EDGE_GAP = 8; // px gap between popup and window edge

	function clampMenuOffsetToViewport(el: HTMLElement | null, offsetX: number, offsetY: number): { x: number; y: number } {
		const rect = el?.getBoundingClientRect();
		if (!rect) return { x: offsetX, y: offsetY };
		let x = offsetX;
		let y = offsetY;
		const overRight = rect.right - (window.innerWidth - POPUP_EDGE_GAP);
		if (overRight > 0) x -= overRight;
		const overLeft = POPUP_EDGE_GAP - rect.left;
		if (overLeft > 0) x += overLeft;
		const overBottom = rect.bottom - (window.innerHeight - POPUP_EDGE_GAP);
		if (overBottom > 0) y -= overBottom;
		const overTop = POPUP_EDGE_GAP - rect.top;
		if (overTop > 0) y += overTop;
		return { x, y };
	}

	function clampSettingsMenus(): void {
		if (gridMenuOpen && gridMenuEl) {
			const c = clampMenuOffsetToViewport(gridMenuEl, gridMenuOffsetX, gridMenuOffsetY);
			gridMenuOffsetX = c.x;
			gridMenuOffsetY = c.y;
		}
		if (rulesMenuOpen && rulesMenuEl) {
			const c = clampMenuOffsetToViewport(rulesMenuEl, rulesMenuOffsetX, rulesMenuOffsetY);
			rulesMenuOffsetX = c.x;
			rulesMenuOffsetY = c.y;
		}
	}

	function openGridColorPalette(target: 'minor' | 'major' | 'center' | 'guides'): void {
		const anchorBtn = target === 'minor'
			? gridMinorColorBtnEl
			: target === 'major'
				? gridMajorColorBtnEl
				: target === 'center'
					? gridCenterColorBtnEl
					: gridGuidesColorBtnEl;
		if (!anchorBtn) return;
		if (gridColorPaletteOpen && gridColorTarget === target) { gridColorPaletteOpen = false; return; }
		gridColorTarget = target;
		const rect = anchorBtn.getBoundingClientRect();
		gridColorAnchorRect = { left: rect.left, bottom: rect.bottom + 4 };
		gridColorPaletteOpen = true;
	}

	function onGridMenuHeaderPointerDown(e: PointerEvent): void {
		if (e.button !== 0) return;
		const targetEl = e.target as HTMLElement | null;
		if (targetEl?.closest('[data-grid-header-control="1"]')) return;
		isGridMenuDragging = true;
		gridDragStartClientX = e.clientX;
		gridDragStartClientY = e.clientY;
		gridDragStartOffsetX = gridMenuOffsetX;
		gridDragStartOffsetY = gridMenuOffsetY;
		e.preventDefault();
	}

	function onRulesMenuHeaderPointerDown(e: PointerEvent): void {
		if (e.button !== 0) return;
		const targetEl = e.target as HTMLElement | null;
		if (targetEl?.closest('[data-rules-header-control="1"]')) return;
		isRulesMenuDragging = true;
		rulesDragStartClientX = e.clientX;
		rulesDragStartClientY = e.clientY;
		rulesDragStartOffsetX = rulesMenuOffsetX;
		rulesDragStartOffsetY = rulesMenuOffsetY;
		e.preventDefault();
	}

	function openRulesColorPalette(target: 'bg' | 'guides'): void {
		const anchorBtn = target === 'bg' ? rulesBgColorBtnEl : rulesGuidesColorBtnEl;
		if (!anchorBtn) return;
		if (rulesColorPaletteOpen && rulesColorTarget === target) { rulesColorPaletteOpen = false; return; }
		rulesColorTarget = target;
		const rect = anchorBtn.getBoundingClientRect();
		rulesColorAnchorRect = { left: rect.left, bottom: rect.bottom + 4 };
		rulesColorPaletteOpen = true;
	}

	function selectedScalePresetValue(): string {
		const factor = drawingController?.rulerScaleFactor ?? 1;
		if (Math.abs(factor - 1) < 0.0001) return '1';
		if (Math.abs(factor - 25) < 0.0001) return '25';
		if (Math.abs(factor - 50) < 0.0001) return '50';
		if (Math.abs(factor - 100) < 0.0001) return '100';
		if (Math.abs(factor - 200) < 0.0001) return '200';
		return 'custom';
	}

	function onScalePresetChange(value: string): void {
		if (!drawingController) return;
		drawingController.setRulerMode('scale');
		if (value === 'custom') return;
		const factor = Number(value);
		if (Number.isFinite(factor) && factor > 0) drawingController.setRulerScaleFactor(factor);
	}

	function displayPathLabel(inputPath: string): string {
		const fileName = inputPath.split(/[/\\]/).pop() || inputPath;
		return inputPath.startsWith('untitled:/')
			? fileName.replace(/\.flsup$/i, '')
			: fileName;
	}

	function onGlobalPointerMove(e: PointerEvent): void {
		if (isGridMenuDragging && gridMenuOpen) {
			gridMenuOffsetX = gridDragStartOffsetX + (e.clientX - gridDragStartClientX);
			gridMenuOffsetY = gridDragStartOffsetY + (e.clientY - gridDragStartClientY);
		}
		if (isRulesMenuDragging && rulesMenuOpen) {
			rulesMenuOffsetX = rulesDragStartOffsetX + (e.clientX - rulesDragStartClientX);
			rulesMenuOffsetY = rulesDragStartOffsetY + (e.clientY - rulesDragStartClientY);
		}
		if (isOverflowDragging && overflowOpen) {
			updateOverflowDrag(
				e.clientX,
				overflowDragStartLeft + (e.clientX - overflowDragStartClientX),
				overflowDragStartTop + (e.clientY - overflowDragStartClientY),
			);
		}
	}

	function onGlobalPointerUp(): void {
		if (isGridMenuDragging || isRulesMenuDragging) {
			isGridMenuDragging = false;
			isRulesMenuDragging = false;
			clampSettingsMenus(); // dropped popups keep the window-edge gap
		}
		if (isOverflowDragging) {
			isOverflowDragging = false;
			// release: clamp back into bounds so no tool button is hidden (crop pattern)
			overflowPos = snapOverflowPos(overflowPos.left, overflowPos.top, overflowOrient, overflowSide);
		}
	}

	function onGlobalKeydown(e: KeyboardEvent): void {
		if (!gridMenuOpen && !rulesMenuOpen && !overflowOpen && !fileMenuOpen) return;

		const activePopup = rulesMenuOpen ? rulesMenuEl : (gridMenuOpen ? gridMenuEl : null);
		if (activePopup) {
			const target = e.target as HTMLElement | null;
			if (target instanceof HTMLInputElement && target.type === 'number' && activePopup.contains(target)) {
				if (target.disabled || target.readOnly) return;
				if (e.key === 'ArrowUp' || e.key === 'ArrowRight' || e.key === 'ArrowDown' || e.key === 'ArrowLeft') {
					e.preventDefault();
					const stepRaw = target.step && target.step !== 'any' ? Number(target.step) : 1;
					const step = Number.isFinite(stepRaw) && stepRaw > 0 ? stepRaw : 1;
					const min = target.min !== '' ? Number(target.min) : -Infinity;
					const max = target.max !== '' ? Number(target.max) : Infinity;
					const cur = Number.isFinite(target.valueAsNumber) ? target.valueAsNumber : Number(target.value || 0);
					const dir = (e.key === 'ArrowUp' || e.key === 'ArrowRight') ? 1 : -1;
					const next = Math.max(min, Math.min(max, cur + dir * step));
					target.value = `${next}`;
					target.dispatchEvent(new Event('input', { bubbles: true }));
					return;
				}
			}

			if (e.key === 'Tab') {
				const focusable = Array.from(
					activePopup.querySelectorAll<HTMLElement>(
						'button:not([disabled]), input:not([disabled]), select:not([disabled]), textarea:not([disabled]), [tabindex]:not([tabindex="-1"])'
					)
				).filter((el) => el.offsetParent !== null || el === document.activeElement);
				if (focusable.length > 0) {
					const first = focusable[0];
					const last = focusable[focusable.length - 1];
					const active = document.activeElement as HTMLElement | null;
					const inPopup = !!active && activePopup.contains(active);
					if (!inPopup) {
						e.preventDefault();
						(e.shiftKey ? last : first).focus();
						return;
					}
					if (!e.shiftKey && active === last) {
						e.preventDefault();
						first.focus();
						return;
					}
					if (e.shiftKey && active === first) {
						e.preventDefault();
						last.focus();
						return;
					}
				}
			}
		}

		if (e.key === 'Escape') {
			// Priority: settings menus + File menu → global rotate/crop toolbars (close only those,
			// tools popup survives) → >> popup only (preview stays)
			if (gridMenuOpen || rulesMenuOpen || fileMenuOpen) {
				e.preventDefault();
				e.stopPropagation();
				e.stopImmediatePropagation();
				closeGridMenu();
				closeRulesMenu();
				// 🔍 SEARCH: "file menu esc close" - Esc closes only the File dropdown (Save/Save Copy…),
				// never the txt/doc preview itself
				fileMenuOpen = false;
			} else if (rotateMenuVisible || cropToolbarCallbacks) {
				// consume Esc here (must not reach the preview's own Esc) and close the global
				// toolbar ourselves — same close paths its own handlers use
				e.preventDefault();
				e.stopPropagation();
				e.stopImmediatePropagation();
				closeRotateMenu();
				cropToolbarCallbacks?.onCancel();
			} else {
				e.preventDefault();
				e.stopPropagation();
				e.stopImmediatePropagation();
				closeOverflow();
			}
		}
	}

	// Crop icon visual-state memoization to avoid redundant no-op updates
	let cropBtnBg = $state<'btn-warning' | 'btn-ghost'>('btn-ghost');
	let _lastCropIconTuple = '';
	$effect(() => {
		const bg: 'btn-warning' | 'btn-ghost' = cropMode ? 'btn-warning' : 'btn-ghost';
		const tuple = `${cropMode ? 1 : 0}|${cropApplied ? 1 : 0}|${bg}`;
		if (tuple === _lastCropIconTuple) return;
		_lastCropIconTuple = tuple;
		cropBtnBg = bg;
	});

	$effect(() => {
		if (!drawingController) return;
		const req = drawingController.rulesPopupOpenRequestId;
		if (req === lastRulesPopupOpenRequestId) return;
		lastRulesPopupOpenRequestId = req;
		if (req > 0) rulesMenuOpen = true;
	});

	$effect(() => {
		if (gridMenuOpen && !prevGridMenuOpen) {
			setTimeout(() => { gridFirstControlEl?.focus(); clampSettingsMenus(); }, 0);
		}
		prevGridMenuOpen = gridMenuOpen;
	});

	$effect(() => {
		if (rulesMenuOpen && !prevRulesMenuOpen) {
			setTimeout(() => { rulesFirstControlEl?.focus(); clampSettingsMenus(); }, 0);
		}
		prevRulesMenuOpen = rulesMenuOpen;
	});

	$effect(() => {
		const handler = (e: KeyboardEvent) => onGlobalKeydown(e);
		window.addEventListener('keydown', handler, true);
		return () => window.removeEventListener('keydown', handler, true);
	});

	// ── Toolbar overflow collapse ─────────────────────────────────────────
	// 🔍 SEARCH: "toolbar overflow collapse" - trailing tools that don't fit move into >> vertical popup
	// Intent: keep ✕ Close always visible; at high screen scale / narrow panel, hide overflow tools
	// behind a >> button that lists them in a vertical popup menu.
	let toolsRowEl: HTMLDivElement | null = $state(null);
	let moreBtnEl: HTMLButtonElement | null = $state(null);  // >> button (rendered only when collapsed)
	let closeControlEl: HTMLDivElement | null = $state(null); // pinned ✕ (always last)
	let collapsedCount = $state(0);
	let overflowOpen = $state(false);
	const OVERFLOW_EXPAND_SLACK = 64; // px of slack required before one tool moves back inline
	// tools whose own mode/submenu opens — clicking them must NOT auto-close the >> popup
	// (crop toggles crop mode with its own floating toolbar; rotate/rulers/grid open submenus)
	const OVERFLOW_KEEP_OPEN = new Set(['crop', 'rotate', 'rulers', 'grid']);

	// 🔍 SEARCH: "global edit toolbar visibility" - the global rotate/crop floating toolbars must
	// not take the >> tools popup down with them: Esc closes only the topmost one, and the
	// click that dismisses the rotate toolbar (outside-pointerdown close) must not hit our backdrop
	let rotateMenuVisible = $state(false);
	let cropToolbarCallbacks: { onCancel: () => void } | null = null;

	$effect(() => {
		const unsubR = rotateMenuStore.subscribe((s) => { rotateMenuVisible = s.visible; });
		const unsubC = cropToolbarStore.subscribe((s) => { cropToolbarCallbacks = s.visible ? s.callbacks : null; });
		return () => { unsubR(); unsubC(); };
	});

	// true when the current click is the tail of the interaction that auto-closed the rotate toolbar
	function rotateMenuJustAutoClosed(): boolean {
		return performance.now() - rotateMenuAutoClosedAt < 350;
	}

	// 🔍 SEARCH: "toolbar overflow popup dock" - popup is draggable with crop-toolbar orientation logic
	// (global-crop-toolbar.svelte): near the left/right edge of the preview panel it is a VERTICAL
	// column docked flush to that edge; free in the middle it flips to a HORIZONTAL row.
	let toolbarRootEl: HTMLDivElement | null = $state(null);
	let overflowPopupEl: HTMLDivElement | null = $state(null);
	let overflowOrient = $state<'h' | 'v'>('v');
	let overflowSide = $state<'left' | 'right'>('right');
	let overflowPos = $state<{ left: number; top: number }>({ left: 0, top: 0 });
	let isOverflowDragging = $state(false);
	let overflowDragStartClientX = $state(0);
	let overflowDragStartClientY = $state(0);
	let overflowDragStartLeft = $state(0);
	let overflowDragStartTop = $state(0);
	let overflowSnapPending = $state(false); // re-measure + re-snap after an orientation flip

	const OVERFLOW_MARGIN = 4;          // px gap between popup and panel edge (crop: MARGIN)
	const OVERFLOW_LEFT_ENTER = 48;     // pointer within 48px of left edge → vertical (crop: LEFT_ENTER)
	const OVERFLOW_LEFT_EXIT = 100;     // pointer past 100px from left → horizontal (crop: LEFT_EXIT)
	const OVERFLOW_RIGHT_OVFLOW = 0.1;  // ~10% of popup width past the right edge (last tool at the
	                                    // edge coordinate) → flip vertical (crop uses 0.7 — too late here)
	const OVERFLOW_RIGHT_EXIT = 200;    // pointer 200px inside from right → horizontal (crop: RIGHT_EXIT)

	function getOverflowBounds(): { left: number; top: number; right: number; bottom: number; width: number; height: number } {
		// Panel rect INTERSECTED with the window (minus edge gap): the panel can be clipped
		// off-screen by an ancestor overflow-hidden, and the popup must stay fully visible
		// with a gap from the window edge either way.
		const r = boundsEl?.getBoundingClientRect();
		let left = 0, top = 0, right = window.innerWidth, bottom = window.innerHeight;
		if (r && r.width > 0 && r.height > 0) {
			left = r.left; top = r.top; right = r.right; bottom = r.bottom;
		}
		left = Math.max(left, POPUP_EDGE_GAP);
		top = Math.max(top, POPUP_EDGE_GAP);
		right = Math.min(right, window.innerWidth - POPUP_EDGE_GAP);
		bottom = Math.min(bottom, window.innerHeight - POPUP_EDGE_GAP);
		if (right <= left || bottom <= top) {
			// degenerate panel (fully off-screen) → fall back to the window itself
			left = POPUP_EDGE_GAP; top = POPUP_EDGE_GAP;
			right = window.innerWidth - POPUP_EDGE_GAP; bottom = window.innerHeight - POPUP_EDGE_GAP;
		}
		return { left, top, right, bottom, width: right - left, height: bottom - top };
	}

	function overflowDims(): { w: number; h: number } {
		const r = overflowPopupEl?.getBoundingClientRect();
		if (r && r.width > 0 && r.height > 0) return { w: r.width, h: r.height };
		return { w: 60, h: 200 };
	}

	function estOverflowHWidth(): number {
		// estimated HORIZONTAL width — must OVER-estimate (needs est > 0.9 × real) so the
		// v→h re-anchor (flush inside the right edge) stays below the 10% re-entry threshold
		const n = Math.max(1, Math.min(collapsedCount, toolOrder.length));
		return 80 + n * 44; // popup padding/border + grip header + ✕ + icon slots (incl. menu-li padding)
	}

	function decideOverflowOrientation(pointerX: number, candidateLeft: number): { o: 'h' | 'v'; side: 'left' | 'right' } {
		const b = getOverflowBounds();
		const px = pointerX - b.left;
		const nearSide: 'left' | 'right' = px < b.width / 2 ? 'left' : 'right';
		const canFitH = b.width >= estOverflowHWidth() + OVERFLOW_MARGIN * 2;
		if (!canFitH) return { o: 'v', side: nearSide };
		const w = overflowDims().w;
		if (overflowOrient === 'h') {
			if (px <= OVERFLOW_LEFT_ENTER) return { o: 'v', side: 'left' };
			if (candidateLeft - b.left + w - b.width >= OVERFLOW_RIGHT_OVFLOW * w) return { o: 'v', side: 'right' };
			return { o: 'h', side: overflowSide };
		}
		if (overflowSide === 'left' && px >= OVERFLOW_LEFT_EXIT) return { o: 'h', side: 'left' };
		if (overflowSide === 'right' && px <= b.width - OVERFLOW_RIGHT_EXIT) return { o: 'h', side: 'right' };
		return { o: 'v', side: overflowSide };
	}

	function snapOverflowPos(left: number, top: number, o: 'h' | 'v', side: 'left' | 'right'): { left: number; top: number } {
		const b = getOverflowBounds();
		const d = overflowDims();
		const x = o === 'v'
			? (side === 'left' ? b.left + OVERFLOW_MARGIN : b.right - d.w - OVERFLOW_MARGIN)
			: Math.min(Math.max(left, b.left + OVERFLOW_MARGIN), Math.max(b.left + OVERFLOW_MARGIN, b.right - d.w - OVERFLOW_MARGIN));
		const yLo = b.top + OVERFLOW_MARGIN;
		const yHi = Math.max(yLo, b.bottom - d.h - OVERFLOW_MARGIN);
		return { left: x, top: Math.min(Math.max(top, yLo), yHi) };
	}

	// After an orientation flip the popup is laid out with the NEW orientation only on the next
	// DOM commit — a synchronous measure would return the old box (crop solves this with analytic
	// dims). Instead re-measure in a post-DOM $effect (runs before paint → no visible shake).
	$effect(() => {
		if (!overflowSnapPending) return;
		overflowSnapPending = false;
		const snapped = snapOverflowPos(overflowPos.left, overflowPos.top, overflowOrient, overflowSide);
		overflowPos = snapped;
		if (isOverflowDragging) {
			// keep the drag grip anchored to the snapped box (no jump on the next pointer move)
			overflowDragStartLeft = snapped.left;
			overflowDragStartTop = snapped.top;
		}
	});

	$effect(() => {
		// 🔍 SEARCH: "window resize popup reclamp" - on window resize keep every popup visible:
		// >> popup re-snaps (edge dock or in-bounds clamp), settings popups clamp inside the window,
		// toolbar re-measures so the navbar's >> + pinned ✕ stay visible.
		const onResize = () => {
			updateRightClip();
			if (overflowOpen) overflowPos = snapOverflowPos(overflowPos.left, overflowPos.top, overflowOrient, overflowSide);
			clampSettingsMenus();
			scheduleOverflowMeasure();
		};
		window.addEventListener('resize', onResize);
		return () => window.removeEventListener('resize', onResize);
	});

	$effect(() => {
		// panel resize (P2/P3 splitter) changes the clipped amount without a window resize
		const root = toolbarRootEl;
		if (!root) return;
		const ro = new ResizeObserver(() => updateRightClip());
		ro.observe(root);
		updateRightClip();
		return () => ro.disconnect();
	});

	$effect(() => {
		// panel resize (P2/P3 splitter drag): boundsEl moves/resizes without a window resize —
		// re-snap the open >> popup into the (intersected) bounds so it never drifts off screen
		if (!overflowOpen || !boundsEl) return;
		const ro = new ResizeObserver(() => {
			overflowPos = snapOverflowPos(overflowPos.left, overflowPos.top, overflowOrient, overflowSide);
		});
		ro.observe(boundsEl);
		return () => ro.disconnect();
	});

	function toggleOverflowPopup(): void {
		if (!overflowOpen) {
			const bar = toolbarRootEl?.getBoundingClientRect();
			overflowOrient = 'v';
			overflowSide = 'right';
			// provisional box (est. width 60) — snap-pending effect re-measures after mount;
			// anchor clamped to the visible window edge (toolbar may sit in a clipped panel)
			const anchorRight = Math.min(bar?.right ?? window.innerWidth, window.innerWidth - POPUP_EDGE_GAP);
			overflowPos = { left: anchorRight - 12 - 60, top: (bar?.bottom ?? 0) + 4 };
			overflowSnapPending = true;
			overflowOpen = true;
		} else {
			closeOverflow();
		}
	}

	function closeOverflow(): void {
		overflowOpen = false;
		isOverflowDragging = false;
		// settings menus render inside the popup snippet — reset their state so a
		// stale `gridMenuOpen/rulesMenuOpen = true` doesn't eat the next triangle click
		closeGridMenu();
		closeRulesMenu();
	}

	function onOverflowHeaderPointerDown(e: PointerEvent): void {
		if (e.button !== 0) return;
		const targetEl = e.target as HTMLElement | null;
		if (targetEl?.closest('[data-overflow-header-control="1"]')) return;
		const rect = overflowPopupEl?.getBoundingClientRect();
		if (!rect) return;
		isOverflowDragging = true;
		overflowDragStartClientX = e.clientX;
		overflowDragStartClientY = e.clientY;
		overflowDragStartLeft = rect.left;
		overflowDragStartTop = rect.top;
		e.preventDefault();
	}

	// crop-toolbar drag move: decide orientation from pointer + candidate box; re-anchor the
	// grip on v→h (right side placed flush INSIDE the edge — 0% overflow, far below the 10% threshold)
	function updateOverflowDrag(pointerX: number, candidateLeft: number, candidateTop: number): void {
		const b = getOverflowBounds();
		const { o, side } = decideOverflowOrientation(pointerX, candidateLeft);
		if (o !== overflowOrient) {
			if (o === 'h') {
				const targetLeft = side === 'right' ? b.right - estOverflowHWidth() : b.left + OVERFLOW_MARGIN;
				overflowDragStartLeft = targetLeft;
				overflowDragStartClientX = pointerX;
				overflowPos = { left: targetLeft, top: candidateTop };
			}
			overflowOrient = o;
			overflowSide = side;
			overflowSnapPending = true; // effect re-snaps with the flipped layout's real size
			return;
		}
		overflowSide = side;
		if (o === 'v') {
			overflowPos = snapOverflowPos(candidateLeft, candidateTop, 'v', side);
		} else {
			// horizontal during drag: right overflow allowed (no x clamp) so the 10%
			// right-edge rule can fire; pointerup clamps back into bounds (crop pattern)
			const d = overflowDims();
			const yLo = b.top + OVERFLOW_MARGIN;
			const yHi = Math.max(yLo, b.bottom - d.h - OVERFLOW_MARGIN);
			overflowPos = { left: candidateLeft, top: Math.min(Math.max(candidateTop, yLo), yHi) };
		}
	}

	// 🔍 SEARCH: "overflow popup rows" - triangles share the grid row of their rulers/grid icon

	const toolOrder = $derived.by<string[]>(() => {
		const t: string[] = [];
		if (kind === 'image') t.push('crop', 'rotate', 'enhance', 'resize');
		if (drawingController && canDraw) t.push('rulers', 'grid');
		if (canDraw) t.push('draw');
		if (!fileActions) t.push('delete');
		t.push('reveal');
		if (kind === 'image') t.push('undoredo'); // single undo↔redo toggle, last in list
		return t;
	});

	let measureRaf = 0;
	let lastRowWidth = -1;
	let blockedExpandAt = -1; // collapse count we already failed to expand past at current width

	// 🔍 SEARCH: "visible row limit" - collapse against the VISIBLE width, not the layout width.
	// The P3 panel keeps min-width (e.g. .fileview-container 300px) but can be CLIPPED at the
	// window edge by an ancestor overflow-hidden when the main window shrinks — measuring only
	// toolsRowEl.clientWidth would leave the >> button and pinned ✕ off screen.
	function visibleRowLimit(el: HTMLElement): number {
		const rowRect = el.getBoundingClientRect();
		// exact space after the row: gaps + palette hosts + (>>) + pinned ✕, up to ✕'s right edge
		const trailing = closeControlEl
			? Math.max(0, closeControlEl.getBoundingClientRect().right - rowRect.right)
			: 36;
		return Math.max(0, Math.min(el.clientWidth, window.innerWidth - POPUP_EDGE_GAP - rowRect.left - trailing));
	}

	// 🔍 SEARCH: "right cluster clip shift" - the >> + pinned ✕ cluster is justify-end glued to
	// the PANEL's right edge; when an ancestor overflow-hidden clips the panel at the window
	// edge, collapsing tools can never pull the cluster back into view (it only shrinks the row
	// leftward of it). Pull the whole cluster left by the clipped px via margin-right (NOT
	// transform — a transformed ancestor would become the containing block of the fixed >>
	// popup rendered inside it; see transform+fixed gotcha).
	let rightClip = $state(0);

	function updateRightClip(): void {
		const root = toolbarRootEl;
		if (!root) return;
		const next = Math.max(0, Math.round(root.getBoundingClientRect().right - (window.innerWidth - POPUP_EDGE_GAP)));
		if (next !== rightClip) rightClip = next;
	}

	function measureOverflow(): void {
		const el = toolsRowEl;
		if (!el || toolOrder.length === 0) return;
		const limit = visibleRowLimit(el);
		if (limit !== lastRowWidth) { lastRowWidth = limit; blockedExpandAt = -1; }
		const kids = Array.from(el.children) as HTMLElement[];
		let firstOver = kids.length;
		for (let i = 0; i < kids.length; i++) {
			if (kids[i].offsetLeft + kids[i].offsetWidth > limit) { firstOver = i; break; }
		}
		const target = Math.min(collapsedCount + (kids.length - firstOver), toolOrder.length);
		if (target !== collapsedCount) {
			collapsedCount = target;
			scheduleOverflowMeasure(); // re-verify after DOM settles
			return;
		}
		if (collapsedCount > 0 && limit - el.scrollWidth >= OVERFLOW_EXPAND_SLACK && blockedExpandAt !== collapsedCount) {
			blockedExpandAt = collapsedCount;
			collapsedCount--;
			scheduleOverflowMeasure();
		}
	}

	function scheduleOverflowMeasure(): void {
		cancelAnimationFrame(measureRaf);
		measureRaf = requestAnimationFrame(measureOverflow);
	}

	$effect(() => {
		const el = toolsRowEl;
		void toolOrder.length; // re-measure when the tool set changes
		if (!el) return;
		const ro = new ResizeObserver(() => scheduleOverflowMeasure());
		ro.observe(el);
		scheduleOverflowMeasure();
		return () => { ro.disconnect(); cancelAnimationFrame(measureRaf); };
	});
</script>

<svelte:window onpointermove={onGlobalPointerMove} onpointerup={onGlobalPointerUp} />

<div bind:this={toolbarRootEl} class="relative flex items-center justify-between px-3 py-2 border-b bg-base-200 shrink-0 min-w-0">
	<!-- 🔍 SEARCH: "toolbar center slot" - absolute center of the row (dockable txt zoom bar);
	     wrapper is pointer-events-none so the row stays clickable around the content.
	     NO translate centering: a transformed ancestor would break position:fixed in
	     doc-zoom-dock (ghost + drop zones would anchor to this div, not the viewport). -->
	{#if center}
		<div class="absolute inset-0 flex items-center justify-center pointer-events-none">
			{@render center()}
		</div>
	{/if}

	<!-- Left: sidebar toggle | File menu + filename (min-w-0 lets filename truncate when narrow) -->
	<div class="flex items-center gap-1 min-w-0 shrink">
		{@render leading?.()}
		<!-- 🔍 SEARCH: "toolbar sidebar toggle" - FIRST icon left of the File menu (pdf-v2-toolbar
		     sidebar-toggle look + divider); toggles the sections/pages rail -->
		{#if onToggleSections}
			<!-- Search label: Show sidebar | Hide sidebar (tooltip + aria-label) -->
			<button class="btn btn-xs btn-ghost rounded-sm px-1.5 shrink-0"
				class:btn-active={sectionsOpen}
				onclick={() => { onToggleSections?.(); }}
				title={$_(sectionsOpen ? 'cmsec.panel.hide' : 'cmsec.panel.show')}
				aria-label={$_(sectionsOpen ? 'cmsec.panel.hide' : 'cmsec.panel.show')}
				aria-pressed={sectionsOpen}
			>
				<svg class="w-4 h-4" viewBox="0 0 20 20" fill="currentColor">
					<rect x="2" y="3" width="5" height="14" rx="1" opacity={sectionsOpen ? '1' : '0.4'} />
					<rect x="9" y="3" width="9" height="14" rx="1" opacity="0.7" />
				</svg>
			</button>
			<div class="w-px h-5 bg-base-content/20 mx-0.5 shrink-0"></div>
		{/if}
		<!-- ─── File dropdown menu ────────────────────────────────────── -->
		<div class="relative">
			<!-- Search label: File (caption) | File menu (aria-label) -->
			<button
				class="btn btn-xs btn-ghost rounded-sm px-2 gap-1"
				onclick={() => { fileMenuOpen = !fileMenuOpen; }}
				aria-label={$_('preview.toolbar.fileMenu')}
			>
				<span class="text-xs">{$_('preview.toolbar.file')}</span>
				<svg class="w-2.5 h-2.5 opacity-60" viewBox="0 0 8 8"><polygon points="1,2 7,2 4,6" fill="currentColor"/></svg>
			</button>

			{#if fileMenuOpen}
				<!-- Backdrop to close on outside click -->
				<!-- svelte-ignore a11y_no_static_element_interactions -->
				<!-- svelte-ignore a11y_click_events_have_key_events -->
				<div class="fixed inset-0 z-[54]" onclick={() => { fileMenuOpen = false; }} oncontextmenu={(e) => { e.preventDefault(); fileMenuOpen = false; }}></div>

				<!-- Search label (File menu items): New (Create a new image) | Open (Open an image file) | Open in new MDI | Open with default app | Save | Save Copy | Reveal in File Explorer | Save | Save As Copy (drawing image / code) | Save Copy (project) | Reload | Close — tooltips in parentheses -->
				<ul class="absolute top-full left-0 mt-1 z-[55] menu menu-xs p-1 shadow-lg bg-base-100 rounded-box w-52 border border-base-300">
					<li><button class="w-full text-left" onclick={() => { fileMenuOpen = false; onOpenNewDialog?.(); }} title={$_('preview.toolbar.newTitle')}>{$_('preview.toolbar.new')}</button></li>
					<li><button class="w-full text-left" onclick={() => { fileMenuOpen = false; }} title={$_('preview.toolbar.openTitle')}>{$_('preview.toolbar.open')}</button></li>
					<li><button class="w-full text-left" onclick={() => { fileMenuOpen = false; onOpenNewWindow(); }}>{$_('preview.toolbar.openNewWindow')}</button></li>
					<li><button class="w-full text-left" onclick={() => { fileMenuOpen = false; onOpenExternally(); }}>{$_('preview.toolbar.openDefaultApp')}</button></li>
					{#if officeActions && !officeActions.readOnly}
						<!-- 🔍 SEARCH: "office navbar actions" - File-menu save entries for office-v1-2 docs -->
						<li><button class="w-full text-left {officeActions.modified ? 'font-bold' : ''}" disabled={officeActions.busy} onclick={() => { fileMenuOpen = false; officeActions.save(); }}>💾 {$_('common.save')}{officeActions.modified ? '*' : ''}</button></li>
						<li><button class="w-full text-left" disabled={officeActions.busy} onclick={() => { fileMenuOpen = false; officeActions.saveCopy(); }}>💾 {$_('preview.toolbar.saveCopy')}</button></li>
					{/if}
					<li><button class="w-full text-left" onclick={() => { fileMenuOpen = false; onReveal(); }}>{$_('preview.toolbar.reveal')}</button></li>
					{#if canSaveCode}
						<!-- 🔍 SEARCH: "file menu code save" - CM text entries after Reveal in File Explorer -->
						<li class="menu-title p-0"><div class="divider my-0"></div></li>
						<!-- Search label: Save -->
						<li><button class="w-full text-left {codeDirty ? 'font-bold' : ''}" onclick={() => { fileMenuOpen = false; onSaveCode?.(); }}>💾 {$_('common.save')}{codeDirty ? '*' : ''}</button></li>
						<!-- Search label: Save As Copy -->
						<li><button class="w-full text-left" onclick={() => { fileMenuOpen = false; onSaveCodeCopy?.(); }}>💾 {$_('preview.toolbar.saveAsCopy')}</button></li>
					{/if}
					<li class="menu-title p-0"><div class="divider my-0"></div></li>
				{#if canSaveDrawingImage}
					<li><button class="w-full text-left {projectDirty ? 'font-bold' : ''}" onclick={() => { fileMenuOpen = false; onSaveDrawingImage?.(); }}>💾 {$_('common.save')}{projectDirty ? '*' : ''}</button></li>
					<!-- Search label: Save As Copy -->
					<li><button class="w-full text-left" onclick={() => { fileMenuOpen = false; onSaveDrawingImageCopy?.(); }}>💾 {$_('preview.toolbar.saveAsCopy')}</button></li>
				{/if}
				{#if canSaveDrawingProject && !canSaveDrawingImage}
					<li><button class="w-full text-left" onclick={() => { fileMenuOpen = false; onSaveDrawingProject?.(); }}>💾 {$_('preview.toolbar.saveCopy')}</button></li>
				{/if}
					{#if canSaveDrawingImage || canSaveDrawingProject}
						<li class="menu-title p-0"><div class="divider my-0"></div></li>
					{/if}
					<li><button class="w-full text-left" onclick={() => { fileMenuOpen = false; onReload(); }}>🔄 {$_('preview.toolbar.reload')}</button></li>
					<li><button class="w-full text-left" onclick={() => { fileMenuOpen = false; onClose(); }}>{$_('common.close')}</button></li>
				</ul>
			{/if}
		</div>

		<ConverterEntry {path} />
		<div class="relative group min-w-0">
				<span class="text-sm truncate block max-w-[20ch] overflow-hidden cursor-default">
					{displayPathLabel(path)}
				</span>
				<div class="absolute top-full left-0 mt-1 z-50 hidden group-hover:block bg-base-100 border border-base-300 rounded shadow-md px-2.5 py-1.5 text-xs min-w-max max-w-xs break-all">
					{path.startsWith('untitled:/') ? displayPathLabel(path) : path}
				</div>
			</div>

			<!-- 🔍 SEARCH: "dirty save dot" - warning circle after the file name; click saves without dialog.
			     Name box shrink-wraps (max 20ch) so the dot hugs the name; ml-0.5 = tight to the name (the gap to the Source toggle lives on the toggle wrapper). -->
			{#if codeDirty}
				<!-- Search label: Unsaved changes — click to save (tooltip) | Save unsaved changes (aria-label) -->
				<button
					type="button"
					class="btn btn-circle btn-xs min-h-0 w-3.5 h-3.5 p-0 ml-0.5 bg-warning hover:bg-warning-focus border-none shadow-warning/40 shadow-sm"
					title={$_('preview.toolbar.dirtyTitle')}
					aria-label={$_('preview.toolbar.dirtyAria')}
					onclick={(e) => { e.stopPropagation(); onSaveCode?.(); }}
				></button>
			{/if}

			<!-- 🔍 SEARCH: "source preview split toggle" - document view layout group after the
			     file name (outside the measured tools row → always visible, never collapses).
			     ml-10 = same ~48px gap whether or not the dirty dot is shown. -->
			<div class="flex items-center gap-1 shrink-0 ml-10">
				{#if renderMode && onSetRenderMode}
					<RenderModeToggle mode={renderMode} onSelect={onSetRenderMode} />
				{/if}
				{#if officeActions}
					<RenderModeToggle
						mode={officeActions.layout}
						items={officeLayoutItems}
						onSelect={(mode) => officeActions?.setLayout(mode as OfficeLayoutMode)}
					/>
				{/if}
			</div>
		</div>

	<!-- 🔍 SEARCH: "toolbar tool snippet" - single markup source per tool; rendered inline or in >> overflow popup -->
	{#snippet renderTool(id: string, inPopup = false)}
		{#if id === 'undoredo'}
			{@const canUndo = undoEnabled ?? tfmCtl.canUndo}
			{@const canRedo = redoEnabled ?? tfmCtl.canRedo}
			<!-- 🔍 SEARCH: "preview undo redo" - one toggle button: Undo while history exists, then flips to Redo -->
			<!-- Intent: Let user undo transform edits from the toolbar; once nothing is left to undo, the same button redoes them again. -->
			<!-- Search label: Undo transform (Ctrl+Z) — enabled after rotate, flip, or crop | Redo transform (Ctrl+Y) — enabled after undo (tooltips) · Undo transform | Redo transform (aria-labels) -->
			<span title={$_(canUndo ? 'preview.toolbar.undoTitle' : 'preview.toolbar.redoTitle')}>
			<button
				class="btn btn-xs btn-ghost rounded-sm px-1.5 disabled:bg-transparent disabled:border-transparent disabled:shadow-none"
				aria-label={$_(canUndo ? 'preview.toolbar.undo' : 'preview.toolbar.redo')}
				onclick={() => {
					if (canUndo) (onUndoAction ? onUndoAction() : tfmCtl.undo());
					else (onRedoAction ? onRedoAction() : tfmCtl.redo());
				}}
				disabled={!canUndo && !canRedo}
			>
				{#if canUndo || !canRedo}
					<svg class="w-3.5 h-3.5 {!canUndo ? 'opacity-70' : ''}" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2">
						<path d="M9 14l-4-4 4-4"/>
						<path d="M5 10h8a6 6 0 1 1 0 12h-1"/>
					</svg>
				{:else}
					<svg class="w-3.5 h-3.5" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2">
						<path d="M15 14l4-4-4-4"/>
						<path d="M19 10h-8a6 6 0 1 0 0 12h1"/>
					</svg>
				{/if}
			</button>
			</span>
		{/if}
		{#if id === 'crop'}
			<!-- ─── Crop ────────────────────────────────────────────────── -->
			<!-- Search label: Crop image (C) or double-click (tooltip) | Crop (aria-label) -->
			<button
				class="btn btn-xs rounded-sm px-1.5 select-none {cropBtnBg}"
				onclick={(e: MouseEvent) => {
					if (e.detail > 1) {
						e.preventDefault();
						e.stopPropagation();
						return;
					}
					onCropToggle();
				}}
				ondblclick={(e: MouseEvent) => {
					e.preventDefault();
					e.stopPropagation();
				}}
				data-preview-tool="crop"
				title={$_('preview.toolbar.cropTitle')}
				aria-label={$_('preview.toolbar.crop')}
			>
				<svg class="w-3.5 h-3.5" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2">
					<polyline points="6 2 6 18 22 18"/>
					<polyline points="2 6 18 6 18 22"/>
				</svg>
			</button>
		{/if}
		{#if id === 'rotate'}
			<!-- ─── Rotate / Flip dropdown ─────────────────────────────── -->
			<RotateMenu
				{boundsEl}
				hasUndo={tfmCtl.hasUndo}
				{onCloseCrop}
				onRotateRight={() => tfmCtl.rotateRight()}
				onRotateLeft={() => tfmCtl.rotateLeft()}
				onRotate180={() => tfmCtl.rotate180()}
				onFlipH={() => tfmCtl.flipHorizontal()}
				onFlipV={() => tfmCtl.flipVertical()}
				onStraighten={() => tfmCtl.toggleStraighten()}
				onRevert={() => tfmCtl.revertToOriginal()}
			/>
		{/if}
		{#if id === 'enhance'}
			<!-- ─── Enhance ───────────────────────────────────────────────── -->
			<!-- 🔍 SEARCH: "enhance closes crop" - force crop toolbar teardown before opening enhance -->
			<!-- Intent: Prevent overlapping edit tools by exiting crop mode before entering enhance workflow. -->
			<!-- Search label: Quickly enhance the image using the most popular tools. (tooltip) | Enhance (aria-label) -->
			<button
				class="btn btn-xs btn-ghost rounded-sm px-1.5"
				title={$_('preview.toolbar.enhanceTitle')}
				aria-label={$_('preview.toolbar.enhance')}
				onclick={() => {
					onCloseCrop?.();
					onEnhanceOpen();
				}}
			>✨</button>
		{/if}
		{#if id === 'resize'}
			<!-- ─── Resize ───────────────────────────────────────────────── -->
			<!-- 🔍 SEARCH: "resize closes crop" - force crop toolbar teardown before opening resize -->
			<!-- Intent: Keep only one active edit mode; crop must close before resize popover appears. -->
			<!-- Search label: Change image size (pixels) and export a copy. (tooltip) | Resize (aria-label) -->
			<button
				bind:this={resizeBtnEl}
				class="btn btn-xs rounded-sm px-2 {showResize ? 'btn-primary' : 'btn-ghost'}"
				title={$_('preview.toolbar.resizeTitle')}
				aria-label={$_('preview.toolbar.resize')}
				onclick={() => { onCloseCrop?.(); showResize = !showResize; }}
				oncontextmenu={(e) => { e.preventDefault(); onCloseCrop?.(); showResize = true; }}
			>
				<svg class="w-3.5 h-3.5" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><polyline points="15 3 21 3 21 9"/><polyline points="9 21 3 21 3 15"/><line x1="21" y1="3" x2="14" y2="10"/><line x1="3" y1="21" x2="10" y2="14"/></svg>
			</button>
		{/if}
		{#if id === 'rulers'}
				<div class="relative grid">
					<!-- Rulers toggle: ring shows when rulers are visible (auto or explicit) -->
					<!-- Search label: Rulers (Ctrl+R / Cmd+R). Right-click for ruler settings. (tooltip) | Rulers (aria-label) -->
					<button
						class="btn btn-xs rounded-sm px-1.5 {drawingController.isShowRules ? 'btn-ghost ring-1 ring-info text-info' : 'btn-ghost'}"
						onclick={() => drawingController.toggleRulers()}
						oncontextmenu={(e) => { e.preventDefault(); e.stopPropagation(); rulesMenuOpen = !rulesMenuOpen; }}
						title={$_('preview.toolbar.rulersTitle')}
						aria-label={$_('preview.toolbar.rulers')}
					>
						<svg class="w-3.5 h-3.5" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M3 3h18v4H3zM3 3v18h4V3"/><path d="M7 7h1M7 11h1M7 15h1M7 19h1"/><path d="M11 7v-1M15 7v-1M19 7v-1"/></svg>
					</button>

					<!-- small triangle to open settings (hidden in >> popup; copy lives in popup right column) -->
					{#if !inPopup}
						<div
							role="button"
							tabindex="0"
							class="absolute -right-0.5 bottom-0 w-4 h-4 flex items-center justify-center cursor-pointer outline-none focus:outline-none"
							onclick={(e: MouseEvent) => { e.stopPropagation(); rulesMenuOpen = !rulesMenuOpen; }}
							onkeydown={(e) => { if (e.key === 'Enter') { rulesMenuOpen = !rulesMenuOpen; } }}
						>
							<svg class="w-2 h-2 opacity-60" viewBox="0 0 8 8"><polygon points="1,2 7,2 4,6" fill="currentColor"/></svg>
						</div>
					{/if}

					{#if rulesMenuOpen}
						<!-- Backdrop lives at top level (keeps z-order outside the >> popup's stacking context) -->
						<!-- svelte-ignore a11y_no_static_element_interactions -->
						<div
							bind:this={rulesMenuEl}
							class="absolute top-full left-0 mt-1 z-[55] bg-base-200/95 backdrop-blur rounded-lg shadow-xl p-3 min-w-[300px] text-xs"
							style={`transform: translate(${rulesMenuOffsetX}px, ${rulesMenuOffsetY}px);`}
							onpointerdown={(e: PointerEvent) => e.stopPropagation()}
							oncontextmenu={(e) => { e.preventDefault(); closeRulesMenu(); }}
						>
							<div
								class="flex items-center justify-between mb-2 text-base-content/80 cursor-move select-none"
								onpointerdown={onRulesMenuHeaderPointerDown}
							>
								<!-- Search label: Rules (popover title) -->
								<div class="flex items-center gap-3">
									<div class="font-semibold">{$_('preview.toolbar.rules.title')}</div>
									<label class="flex items-center gap-2 cursor-pointer" data-rules-header-control="1">
										<input
											bind:this={rulesFirstControlEl}
											type="checkbox"
											class="toggle toggle-xs toggle-info"
											data-rules-header-control="1"
											checked={drawingController.isShowRules}
											onchange={() => drawingController.toggleRulers()}
										/>
									</label>
								</div>
								<!-- Search label: Close (tooltip) | Close rules settings (aria-label) -->
								<button
									class="btn btn-ghost btn-xs btn-circle"
									data-rules-header-control="1"
									title={$_('common.close')}
									aria-label={$_('preview.toolbar.rules.closeAria')}
									onclick={(e: MouseEvent) => { e.stopPropagation(); closeRulesMenu(); }}
								>✕</button>
							</div>

							<!-- Search label: Font size -->
							<label class="flex items-center gap-1 mb-2">
								<span class="text-[11px] opacity-80 w-28 shrink-0">{$_('preview.toolbar.rules.fontSize')}</span>
								<input
									type="range"
									class="flex-1 min-w-0 rules-popup-slider"
									style={`--pct:${Math.max(0, Math.min(100, ((drawingController.rulerFontSize - 7) / 7) * 100))}%`}
									min="7"
									max="14"
									step="1"
									value={drawingController.rulerFontSize}
									oninput={(e) => drawingController.setRulerFontSize(+(e.target as HTMLInputElement).value)}
								/>
								<input
									type="number"
									min="7"
									max="14"
									step="1"
									class="input input-xs grid-popup-number w-16 text-right"
									value={drawingController.rulerFontSize}
									oninput={(e) => drawingController.setRulerFontSize(+(e.target as HTMLInputElement).value)}
								/>
							</label>

							<!-- Search label: Cursor label font size -->
							<label class="flex items-center gap-1 mb-2">
								<span class="text-[11px] opacity-80 w-28 shrink-0">{$_('preview.toolbar.rules.cursorFontSize')}</span>
								<input
									type="range"
									class="flex-1 min-w-0 rules-popup-slider"
									style={`--pct:${Math.max(0, Math.min(100, ((drawingController.rulerCursorFontSize - 10) / 26) * 100))}%`}
									min="10"
									max="36"
									step="1"
									value={drawingController.rulerCursorFontSize}
									oninput={(e) => drawingController.setRulerCursorFontSize(+(e.target as HTMLInputElement).value)}
								/>
								<input
									type="number"
									min="10"
									max="36"
									step="1"
									class="input input-xs grid-popup-number w-16 text-right"
									value={drawingController.rulerCursorFontSize}
									oninput={(e) => drawingController.setRulerCursorFontSize(+(e.target as HTMLInputElement).value)}
								/>
							</label>

							<!-- Search label: Background color | Pick ruler background color (tooltip) -->
							<label class="flex items-center justify-between mb-2">
								<span>{$_('preview.toolbar.rules.background')}</span>
								<button
									bind:this={rulesBgColorBtnEl}
									type="button"
									class="w-6 h-6 rounded-full border border-base-content/25"
									style={`background:${drawingController.rulerBgColor};`}
									title={$_('preview.toolbar.rules.backgroundTitle')}
									onclick={() => openRulesColorPalette('bg')}
								></button>
							</label>

							<div class="mb-2 rounded border border-base-content/10 p-2 space-y-2">
								<!-- Search label: Show cursor guides -->
								<div class="flex items-center justify-between">
									<span>{$_('preview.toolbar.rules.showCursorGuides')}</span>
									<input
										type="checkbox"
										class="toggle toggle-xs toggle-info"
										checked={drawingController.rulerCursorGuidesVisible}
										onchange={() => drawingController.toggleRulerCursorGuides()}
									/>
								</div>
								<!-- Search label: W (width) | Op: (opacity, tooltip "Opacity") | Pick cursor guides color (tooltip) -->
								<label class="flex items-center justify-between gap-2">
									<span class="w-5 shrink-0">{$_('preview.toolbar.line.width')}</span>
									<div class="flex items-center gap-1">
										<input
											type="number"
											min="0"
											max="1"
											step="1"
											class="input input-xs grid-popup-number w-[2.75rem] text-right"
											value={drawingController.rulerCursorGuideWidth}
											oninput={(e) => drawingController.setRulerCursorGuideWidth(+(e.target as HTMLInputElement).value)}
										/>
										<span class="opacity-60">px</span>
										<select
											class="select select-xs grid-popup-select w-20 font-mono"
											value={drawingController.rulerCursorGuideType}
											onchange={(e) => drawingController.setRulerCursorGuideType((e.target as HTMLSelectElement).value as 'solid' | 'dashed' | 'dash-dot' | 'dotted' | 'center' | 'phantom')}
										>
											<option value="solid">──────</option>
											<option value="dashed">— — —</option>
											<option value="dash-dot">— · — ·</option>
											<option value="dotted">······</option>
											<option value="center">—— · ——</option>
											<option value="phantom">—— · · ——</option>
										</select>
										<button
											bind:this={rulesGuidesColorBtnEl}
											type="button"
											class="w-6 h-6 rounded-full border border-base-content/25"
											style={`background:${drawingController.rulerCursorGuideColor};`}
											title={$_('preview.toolbar.rules.cursorGuidesTitle')}
											onclick={() => openRulesColorPalette('guides')}
										></button>
										<span class="opacity-70" title={$_('preview.toolbar.line.opacityTitle')}>{$_('preview.toolbar.line.opacity')}</span>
										<input
											type="number"
											min="0"
											max="100"
											step="1"
											class="input input-xs grid-popup-number w-[3rem] text-right"
											value={drawingController.rulerCursorGuideOpacity}
											oninput={(e) => drawingController.setRulerCursorGuideOpacity(+(e.target as HTMLInputElement).value)}
										/>
										<span class="opacity-60">%</span>
									</div>
								</label>

								<!-- Search label: Guide V | Toggle Guides visibility | on | off | tooltip: Toggle guides visibility only (Ctrl/Cmd+;). Guides are kept, not deleted. -->
								<div class="flex items-center justify-between gap-2">
									<span class="w-16 shrink-0">{$_('preview.toolbar.rules.guides')}</span>
									<div class="flex items-center gap-2">
										<span class="text-[11px] opacity-75">{$_('preview.toolbar.rules.guidesVisibility')}</span>
										<input
											type="checkbox"
											class="toggle toggle-xs toggle-info"
											disabled={drawingController.guides.length === 0}
											checked={drawingController.guidesVisible}
											onchange={() => drawingController.toggleGuidesVisibility()}
											title={$_('preview.toolbar.rules.guidesToggleTitle')}
										/>
										<span class="text-[11px] opacity-70 min-w-[2.2rem] text-right">{drawingController.guidesVisible ? $_('preview.toolbar.rules.on') : $_('preview.toolbar.rules.off')}</span>
									</div>
								</div>
							</div>

							<!-- Search label: Scale | Custom -->
							<label class="flex items-center justify-between mb-2 gap-2">
								<span>{$_('preview.toolbar.rules.scale')}</span>
								<select
									class="select select-xs grid-popup-select w-28"
									value={selectedScalePresetValue()}
									onchange={(e) => onScalePresetChange((e.target as HTMLSelectElement).value)}
								>
									<option value="1">1:1</option>
									<option value="25">1:25</option>
									<option value="50">1:50</option>
									<option value="100">1:100</option>
									<option value="200">1:200</option>
									<option value="custom">{$_('preview.toolbar.rules.scaleCustom')}</option>
								</select>
							</label>

							{#if selectedScalePresetValue() === 'custom'}
								<!-- Search label: 1 px = -->
								<label class="flex items-center justify-between mb-2 gap-2">
									<span>{$_('preview.toolbar.rules.pixelEquals')}</span>
									<input
										type="number"
										min="0.001"
										step="0.1"
										class="input input-xs grid-popup-number w-20 text-right"
										value={drawingController.rulerScaleFactor}
										oninput={(e) => {
											const v = +(e.target as HTMLInputElement).value;
											if (v > 0) {
												drawingController.setRulerMode('scale');
												drawingController.setRulerScaleFactor(v);
											}
										}}
									/>
								</label>
							{/if}

							<!-- Search label: Units | inch | yard -->
							<label class="flex items-center justify-between mb-2 gap-2">
								<span>{$_('preview.toolbar.rules.units')}</span>
								<select
									class="select select-xs grid-popup-select w-28"
									value={drawingController.rulerUnit}
									onchange={(e) => drawingController.setRulerUnit((e.target as HTMLSelectElement).value as 'px' | 'in' | 'mm' | 'ft' | 'cm' | 'yard' | 'm')}
								>
									<option value="px">px</option>
									<option value="in">{$_('preview.toolbar.rules.unit.inch')}</option>
									<option value="mm">mm</option>
									<option value="ft">ft</option>
									<option value="cm">cm</option>
									<option value="yard">{$_('preview.toolbar.rules.unit.yard')}</option>
									<option value="m">m</option>
								</select>
							</label>

							<!-- Search label: Photos/images: use 1:1. | Floor plan/CAD: use 1:25, 1:50, 1:100, or 1:200. -->
							<div class="text-[10px] opacity-65 mt-2 border-t border-base-content/10 pt-2 leading-tight">
								{$_('preview.toolbar.rules.hintPhotos')}<br />
								{$_('preview.toolbar.rules.hintCad')}
							</div>
					</div>
				{/if}
				</div>
		{/if}
		{#if id === 'grid'}

				<!-- Grid toggle + settings -->
				<div class="relative grid">
					<!-- Search label: Grid + (G). Right-click for grid settings. (tooltip) | Grid (aria-label) -->
					<button
						class="btn btn-xs rounded-sm px-1.5 {drawingController.isUserGridOn ? 'btn-ghost ring-1 ring-info text-info' : 'btn-ghost'}"
						onclick={() => drawingController.toggleGrid()}
						oncontextmenu={(e) => { e.preventDefault(); e.stopPropagation(); toggleGridMenu(); }}
						title={$_('preview.toolbar.gridTitle')}
						aria-label={$_('preview.toolbar.grid')}
					>
						<svg class="w-3.5 h-3.5" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><rect x="3" y="3" width="18" height="18" rx="1"/><line x1="3" y1="9" x2="21" y2="9"/><line x1="3" y1="15" x2="21" y2="15"/><line x1="9" y1="3" x2="9" y2="21"/><line x1="15" y1="3" x2="15" y2="21"/></svg>
					</button>
					<!-- small triangle to open settings (hidden in >> popup; copy lives in popup right column) -->
					{#if !inPopup}
						<div
							role="button"
							tabindex="0"
							class="absolute -right-0.5 bottom-0 w-4 h-4 flex items-center justify-center cursor-pointer outline-none focus:outline-none"
							onclick={(e: MouseEvent) => { e.stopPropagation(); toggleGridMenu(); }}
							onkeydown={(e) => { if (e.key === 'Enter') { toggleGridMenu(); } }}
						>
							<svg class="w-2 h-2 opacity-60" viewBox="0 0 8 8"><polygon points="1,2 7,2 4,6" fill="currentColor"/></svg>
						</div>
					{/if}

					{#if gridMenuOpen}
						<!-- Backdrop lives at top level (keeps z-order outside the >> popup's stacking context) -->
						<!-- svelte-ignore a11y_no_static_element_interactions -->
						<!-- absolute-anchored like the Rules menu — `fixed` breaks here because the >> popup's dock transform becomes the containing block for fixed descendants -->
						<div
							bind:this={gridMenuEl}
							class="absolute top-full left-0 mt-1 z-[55] bg-base-200/95 backdrop-blur rounded-lg shadow-xl p-3 min-w-[200px] text-xs"
							style={`transform: translate(${gridMenuOffsetX}px, ${gridMenuOffsetY}px);`}
							onpointerdown={(e: PointerEvent) => e.stopPropagation()}
							oncontextmenu={(e) => { e.preventDefault(); closeGridMenu(); }}
						>
							<div
								class="flex items-center justify-between mb-2 text-base-content/80 cursor-move select-none"
								onpointerdown={onGridMenuHeaderPointerDown}
							>
								<div class="flex items-center justify-between w-44">
									<!-- Search label: Grid Settings (popover title) | Show Grid -->
									<div class="flex items-center gap-2" data-grid-header-control="1">
										<div class="font-semibold">{$_('preview.toolbar.gridSettings.title')}</div>
										<span class="whitespace-nowrap text-left">{$_('preview.toolbar.gridSettings.show')}</span>
									</div>
									<div class="flex justify-start" data-grid-header-control="1">
										<input
											bind:this={gridFirstControlEl}
											type="checkbox"
											class="toggle toggle-xs toggle-info"
											data-grid-header-control="1"
											checked={drawingController.isUserGridOn}
											onchange={() => drawingController.toggleGrid()}
										/>
									</div>
								</div>
								<!-- Search label: Close (tooltip) | Close grid settings (aria-label) -->
								<button
									class="btn btn-ghost btn-xs btn-circle"
									data-grid-header-control="1"
									title={$_('common.close')}
									aria-label={$_('preview.toolbar.gridSettings.closeAria')}
									onclick={(e: MouseEvent) => { e.stopPropagation(); closeGridMenu(); }}
								>✕</button>
							</div>

							<div class="flex items-center justify-between mb-2 gap-3">
								<div class="flex items-center justify-between w-44">
									<!-- Search label: Show minor grid -->
									<div class="whitespace-nowrap text-left">{$_('preview.toolbar.gridSettings.showMinor')}</div>
									<div class="flex justify-start">
										<input
											type="checkbox"
											class="toggle toggle-xs toggle-info"
											checked={drawingController.gridShowMinor}
											onchange={() => drawingController.toggleGridMinor()}
										/>
									</div>
								</div>
								<div class="flex items-center gap-1 justify-end flex-1">
									<!-- Search label: Grid cell size (px) -->
									<span>{$_('preview.toolbar.gridSettings.cellSize')}</span>
									<input
										type="number"
										min="5"
										max="500"
										step="5"
										class="input input-xs grid-popup-number w-16 text-right"
										value={drawingController.gridSize}
										oninput={(e) => drawingController.setGridSize(+(e.target as HTMLInputElement).value)}
									/>
								</div>
							</div>

							<!-- Search label: Major lines every minor cells -->
							<label class="flex items-center justify-between mb-2">
								<span>{$_('preview.toolbar.gridSettings.majorEvery')}</span>
								<input type="number" min="1" max="20" step="1"
									class="input input-xs grid-popup-number w-16 text-right"
									value={drawingController.gridMajorEvery}
									oninput={(e) => drawingController.setGridMajorEvery(+(e.target as HTMLInputElement).value)}
								/>
							</label>

							<div class="mb-2 rounded border border-base-content/10 p-2 space-y-2">
								<!-- Search label: Minor line | W: (width, tooltip "Width") | Op: (opacity, tooltip "Opacity") | Pick minor line color (tooltip) -->
								<label class="flex items-center justify-between gap-2">
									<span class="w-16 shrink-0">{$_('preview.toolbar.gridSettings.minorLine')}</span>
									<div class="flex items-center gap-1">
										<span class="opacity-70" title={$_('preview.toolbar.line.widthTitle')}>{$_('preview.toolbar.line.widthColon')}</span>
										<input
											type="number"
											min="0"
											max="10"
											step="1"
											class="input input-xs grid-popup-number w-[2.75rem] text-right"
											value={drawingController.gridMinorLineWidth}
											oninput={(e) => drawingController.setGridMinorLineWidth(+(e.target as HTMLInputElement).value)}
										/>
										<span class="opacity-60">px</span>
										<select
											class="select select-xs grid-popup-select w-20 font-mono"
											value={drawingController.gridMinorLineType}
											onchange={(e) => drawingController.setGridMinorLineType((e.target as HTMLSelectElement).value as 'solid' | 'dashed' | 'dash-dot' | 'dotted' | 'center' | 'phantom')}
										>
											<option value="solid">──────</option>
											<option value="dashed">— — —</option>
											<option value="dash-dot">— · — ·</option>
											<option value="dotted">······</option>
											<option value="center">—— · ——</option>
											<option value="phantom">—— · · ——</option>
										</select>
										<button
											bind:this={gridMinorColorBtnEl}
											type="button"
											class="w-6 h-6 rounded-full border border-base-content/25"
											style={`background:${drawingController.gridMinorColor};`}
											title={$_('preview.toolbar.gridSettings.minorColorTitle')}
											onclick={() => openGridColorPalette('minor')}
										></button>
										<span class="opacity-70" title={$_('preview.toolbar.line.opacityTitle')}>{$_('preview.toolbar.line.opacity')}</span>
										<input
											type="number"
											min="0"
											max="100"
											step="1"
											class="input input-xs grid-popup-number w-[3rem] text-right"
											value={drawingController.gridMinorOpacity}
											oninput={(e) => drawingController.setGridMinorOpacity(+(e.target as HTMLInputElement).value)}
										/>
										<span class="opacity-60">%</span>
									</div>
								</label>

								<!-- Search label: Major line | W: (width) | Op: (opacity) | Pick major line color (tooltip) -->
								<label class="flex items-center justify-between gap-2">
									<span class="w-16 shrink-0">{$_('preview.toolbar.gridSettings.majorLine')}</span>
									<div class="flex items-center gap-1">
										<span class="opacity-70" title={$_('preview.toolbar.line.widthTitle')}>{$_('preview.toolbar.line.widthColon')}</span>
										<input
											type="number"
											min="0"
											max="10"
											step="1"
											class="input input-xs grid-popup-number w-[2.75rem] text-right"
											value={drawingController.gridMajorLineWidth}
											oninput={(e) => drawingController.setGridMajorLineWidth(+(e.target as HTMLInputElement).value)}
										/>
										<span class="opacity-60">px</span>
										<select
											class="select select-xs grid-popup-select w-20 font-mono"
											value={drawingController.gridMajorLineType}
											onchange={(e) => drawingController.setGridMajorLineType((e.target as HTMLSelectElement).value as 'solid' | 'dashed' | 'dash-dot' | 'dotted' | 'center' | 'phantom')}
										>
											<option value="solid">──────</option>
											<option value="dashed">— — —</option>
											<option value="dash-dot">— · — ·</option>
											<option value="dotted">······</option>
											<option value="center">—— · ——</option>
											<option value="phantom">—— · · ——</option>
										</select>
										<button
											bind:this={gridMajorColorBtnEl}
											type="button"
											class="w-6 h-6 rounded-full border border-base-content/25"
											style={`background:${drawingController.gridMajorColor};`}
											title={$_('preview.toolbar.gridSettings.majorColorTitle')}
											onclick={() => openGridColorPalette('major')}
										></button>
										<span class="opacity-70" title={$_('preview.toolbar.line.opacityTitle')}>{$_('preview.toolbar.line.opacity')}</span>
										<input
											type="number"
											min="0"
											max="100"
											step="1"
											class="input input-xs grid-popup-number w-[3rem] text-right"
											value={drawingController.gridMajorOpacity}
											oninput={(e) => drawingController.setGridMajorOpacity(+(e.target as HTMLInputElement).value)}
										/>
										<span class="opacity-60">%</span>
									</div>
								</label>

								<!-- Search label: Central lines | W: (width) | Op: (opacity) | Pick central lines color (tooltip) -->
								<label class="flex items-center justify-between gap-2">
									<span class="w-16 shrink-0">{$_('preview.toolbar.gridSettings.centerLines')}</span>
									<div class="flex items-center gap-1">
										<span class="opacity-70" title={$_('preview.toolbar.line.widthTitle')}>{$_('preview.toolbar.line.widthColon')}</span>
										<input
											type="number"
											min="0"
											max="10"
											step="1"
											class="input input-xs grid-popup-number w-[2.75rem] text-right"
											value={drawingController.gridCenterLineWidth}
											oninput={(e) => drawingController.setGridCenterLineWidth(+(e.target as HTMLInputElement).value)}
										/>
										<span class="opacity-60">px</span>
										<select
											class="select select-xs grid-popup-select w-20 font-mono"
											value={drawingController.gridCenterLineType}
											onchange={(e) => drawingController.setGridCenterLineType((e.target as HTMLSelectElement).value as 'solid' | 'dashed' | 'dash-dot' | 'dotted' | 'center' | 'phantom')}
										>
											<option value="solid">──────</option>
											<option value="dashed">— — —</option>
											<option value="dash-dot">— · — ·</option>
											<option value="dotted">······</option>
											<option value="center">—— · ——</option>
											<option value="phantom">—— · · ——</option>
										</select>
										<button
											bind:this={gridCenterColorBtnEl}
											type="button"
											class="w-6 h-6 rounded-full border border-base-content/25"
											style={`background:${drawingController.gridCenterLineColor};`}
											title={$_('preview.toolbar.gridSettings.centerColorTitle')}
											onclick={() => openGridColorPalette('center')}
										></button>
										<span class="opacity-70" title={$_('preview.toolbar.line.opacityTitle')}>{$_('preview.toolbar.line.opacity')}</span>
										<input
											type="number"
											min="0"
											max="100"
											step="1"
											class="input input-xs grid-popup-number w-[3rem] text-right"
											value={drawingController.gridCenterLineOpacity}
											oninput={(e) => drawingController.setGridCenterLineOpacity(+(e.target as HTMLInputElement).value)}
										/>
										<span class="opacity-60">%</span>
									</div>
								</label>

								<!-- Search label: Guides | W: (width) | Op: (opacity) | Pick guides color (tooltip) -->
								<label class="flex items-center justify-between gap-2">
									<span class="w-16 shrink-0">{$_('preview.toolbar.gridSettings.guides')}</span>
									<div class="flex items-center gap-1">
										<span class="opacity-70" title={$_('preview.toolbar.line.widthTitle')}>{$_('preview.toolbar.line.widthColon')}</span>
										<input
											type="number"
											min="0"
											max="10"
											step="1"
											class="input input-xs grid-popup-number w-[2.75rem] text-right"
											value={drawingController.guidesLineWidth}
											oninput={(e) => drawingController.setGuidesLineWidth(+(e.target as HTMLInputElement).value)}
										/>
										<span class="opacity-60">px</span>
										<select
											class="select select-xs grid-popup-select w-20 font-mono"
											value={drawingController.guidesLineType}
											onchange={(e) => drawingController.setGuidesLineType((e.target as HTMLSelectElement).value as 'solid' | 'dashed' | 'dash-dot' | 'dotted' | 'center' | 'phantom')}
										>
											<option value="solid">──────</option>
											<option value="dashed">— — —</option>
											<option value="dash-dot">— · — ·</option>
											<option value="dotted">······</option>
											<option value="center">—— · ——</option>
											<option value="phantom">—— · · ——</option>
										</select>
										<button
											bind:this={gridGuidesColorBtnEl}
											type="button"
											class="w-6 h-6 rounded-full border border-base-content/25"
											style={`background:${drawingController.guidesLineColor};`}
											title={$_('preview.toolbar.gridSettings.guidesColorTitle')}
											onclick={() => openGridColorPalette('guides')}
										></button>
										<span class="opacity-70" title={$_('preview.toolbar.line.opacityTitle')}>{$_('preview.toolbar.line.opacity')}</span>
										<input
											type="number"
											min="0"
											max="100"
											step="1"
											class="input input-xs grid-popup-number w-[3rem] text-right"
											value={drawingController.guidesLineOpacity}
											oninput={(e) => drawingController.setGuidesLineOpacity(+(e.target as HTMLInputElement).value)}
										/>
										<span class="opacity-60">%</span>
									</div>
								</label>
							</div>

							<div class="mb-2 rounded border border-base-content/10 p-2 space-y-2">
								<div class="flex items-center justify-between gap-3">
									<div class="flex items-center justify-between w-40">
										<!-- Search label: Smart Guides | tooltip: Show temporary alignment guides to help line up edges, centers, and spacing. · Distance | tooltip: How close you must be to an edge or center before Smart Guides appear or snap. -->
										<span class="whitespace-nowrap" title={$_('preview.toolbar.gridSettings.smartGuidesTitle')}>{$_('preview.toolbar.gridSettings.smartGuides')}</span>
										<input
											type="checkbox"
											class="toggle toggle-xs toggle-info"
											checked={drawingController.smartGuides.enabled}
											onchange={(e) => drawingController.setSmartGuidesEnabled((e.target as HTMLInputElement).checked)}
										/>
									</div>
									<div class="flex items-center gap-1 w-[6.5rem] justify-end">
										<span title={$_('preview.toolbar.gridSettings.smartDistanceTitle')}>{$_('preview.toolbar.gridSettings.distance')}</span>
										<input
											type="number"
											min="0"
											max="99"
											step="1"
											class="input input-xs grid-popup-number w-12 text-right"
											disabled={!drawingController.smartGuides.enabled}
											value={drawingController.smartGuides.tolerancePx}
											oninput={(e) => drawingController.setSmartGuidesTolerancePx(+(e.target as HTMLInputElement).value)}
										/>
										<span class="opacity-60">px</span>
									</div>
								</div>
								<div class="flex items-center justify-between gap-3">
									<div class="flex items-center justify-between w-40">
										<!-- Search label: Snap to grid | tooltip: Snap objects to the nearest grid line or grid point. · Distance | tooltip: How close you must be to the grid before snapping starts. -->
										<span class="whitespace-nowrap" title={$_('preview.toolbar.gridSettings.snapToGridTitle')}>{$_('preview.toolbar.gridSettings.snapToGrid')}</span>
										<input
											type="checkbox"
											class="toggle toggle-xs toggle-info"
											checked={drawingController.gridSnapEnabled}
											onchange={() => drawingController.toggleGridSnap()}
										/>
									</div>
									<div class="flex items-center gap-1 w-[6.5rem] justify-end">
										<span class="opacity-70" title={$_('preview.toolbar.gridSettings.gridDistanceTitle')}>{$_('preview.toolbar.gridSettings.distance')}</span>
										<input
											type="number"
											min="0"
											max="99"
											step="1"
											class="input input-xs grid-popup-number w-12 text-right"
											value={drawingController.gridSnapDistance}
											oninput={(e) => drawingController.setGridSnapDistance(+(e.target as HTMLInputElement).value)}
										/>
										<span class="opacity-60">px</span>
									</div>
								</div>
								<div class="flex items-center justify-between gap-3">
									<div class="flex items-center justify-between w-40">
										<!-- Search label: Snap to guide | Distance | tooltip: How close you must be to an edge or center before guide snapping starts. -->
										<span class="whitespace-nowrap">{$_('preview.toolbar.gridSettings.snapToGuide')}</span>
										<input
											type="checkbox"
											class="toggle toggle-xs toggle-info"
											checked={drawingController.smartGuides.snapEnabled}
											onchange={(e) => drawingController.setSmartGuidesSnapEnabled((e.target as HTMLInputElement).checked)}
										/>
									</div>
									<div class="flex items-center gap-1 w-[6.5rem] justify-end">
										<span title={$_('preview.toolbar.gridSettings.guideDistanceTitle')}>{$_('preview.toolbar.gridSettings.distance')}</span>
										<input
											type="number"
											min="0"
											max="99"
											step="1"
											class="input input-xs grid-popup-number w-12 text-right"
											value={drawingController.smartGuides.tolerancePx}
											oninput={(e) => drawingController.setSmartGuidesTolerancePx(+(e.target as HTMLInputElement).value)}
										/>
										<span class="opacity-60">px</span>
									</div>
								</div>
								<!-- Search label: Distance 0 = always snap when enabled. -->
								<div class="text-[10px] opacity-65">{$_('preview.toolbar.gridSettings.snapHint')}</div>
							</div>

							<div class="mt-2 pt-2 border-t border-base-content/10">
								<button
									class="btn btn-xs btn-ghost w-full justify-between"
									onclick={() => { gridAdvancedOpen = !gridAdvancedOpen; }}
								>
									<!-- Search label: Advanced | Grid Offset X (px) | Grid Offset Y (px) | Isometric Grid Type | Square | Trixels | Ramp Right | Ramp Left | Ramp Forward | Shards -->
									<span>{$_('preview.toolbar.gridSettings.advanced')}</span>
									<span class="opacity-70">{gridAdvancedOpen ? '▴' : '▾'}</span>
								</button>
								{#if gridAdvancedOpen}
									<div class="mt-2 space-y-2">
										<label class="flex items-center justify-between">
											<span>{$_('preview.toolbar.gridSettings.offsetX')}</span>
											<input
												type="number"
												min="-5000"
												max="5000"
												step="1"
												class="input input-xs grid-popup-number w-20 text-right"
												value={drawingController.gridOffsetX}
												oninput={(e) => drawingController.setGridOffset(+(e.target as HTMLInputElement).value, drawingController.gridOffsetY)}
											/>
										</label>
										<label class="flex items-center justify-between">
											<span>{$_('preview.toolbar.gridSettings.offsetY')}</span>
											<input
												type="number"
												min="-5000"
												max="5000"
												step="1"
												class="input input-xs grid-popup-number w-20 text-right"
												value={drawingController.gridOffsetY}
												oninput={(e) => drawingController.setGridOffset(drawingController.gridOffsetX, +(e.target as HTMLInputElement).value)}
											/>
										</label>
										<label class="flex items-center justify-between">
											<span>{$_('preview.toolbar.gridSettings.isometricType')}</span>
											<select
												class="select select-xs grid-popup-select w-28"
												value={drawingController.gridIsometricType}
												onchange={(e) => drawingController.setGridIsometricType((e.target as HTMLSelectElement).value as 'square' | 'trixels' | 'ramp-right' | 'ramp-left' | 'ramp-forward' | 'shards')}
											>
												<option value="square">{$_('preview.toolbar.gridSettings.iso.square')}</option>
												<option value="trixels">{$_('preview.toolbar.gridSettings.iso.trixels')}</option>
												<option value="ramp-right">{$_('preview.toolbar.gridSettings.iso.rampRight')}</option>
												<option value="ramp-left">{$_('preview.toolbar.gridSettings.iso.rampLeft')}</option>
												<option value="ramp-forward">{$_('preview.toolbar.gridSettings.iso.rampForward')}</option>
												<option value="shards">{$_('preview.toolbar.gridSettings.iso.shards')}</option>
											</select>
										</label>
									</div>
								{/if}
							</div>

							{#if drawingController.guides.length > 0}
								<div class="mt-2 pt-2 border-t border-base-content/10">
									<!-- Search label: Clear guides ({n}) -->
									<button class="btn btn-xs btn-ghost w-full text-warning"
										onclick={() => drawingController.clearGuides()}
									>{$_('preview.toolbar.gridSettings.clearGuides', { values: { n: drawingController.guides.length } })}</button>
								</div>
							{/if}
						</div>
					{/if}
				</div>
		{/if}
		{#if id === 'draw'}
			<!-- 🔍 SEARCH: "draw mode toggle" - toolbar entry point for non-destructive drawing overlay -->
			<!-- Intent: Keep draw action available for both plain images and image-backed `.flsup` previews. -->
			<!-- Search label: Draw + (D) (tooltip) | Draw (aria-label) -->
			<button
				class="btn btn-xs rounded-sm px-1.5 {drawMode ? 'btn-primary' : 'btn-ghost'}"
				onclick={onDrawToggle}
				title={$_('preview.toolbar.drawTitle')}
				aria-label={$_('preview.toolbar.draw')}
			>
				✏️
			</button>
		{/if}
		{#if id === 'delete'}
			<!-- ─── Delete ────────────────────────────────────────────────── -->
			<!-- Search label: Delete (Del) (tooltip) | Delete (aria-label) -->
			<button
				class="btn btn-xs btn-ghost rounded-sm px-1.5 disabled:opacity-40"
				onclick={onDelete}
				disabled={isDeleting}
				title={$_('preview.toolbar.deleteTitle')}
				aria-label={$_('common.delete')}
			>
				<svg class="w-3.5 h-3.5" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2">
					<polyline points="3 6 5 6 21 6"/>
					<path d="M19 6l-1 14a2 2 0 0 1-2 2H8a2 2 0 0 1-2-2L5 6"/>
					<path d="M10 11v6"/><path d="M14 11v6"/><path d="M9 6V4h6v2"/>
				</svg>
			</button>
		{/if}
		{#if id === 'reveal'}
			<!-- Search label: Show in file manager (tooltip) -->
			<button class="btn btn-xs" onclick={onReveal} title={$_('preview.toolbar.revealTitle')}>📁</button>
		{/if}
	{/snippet}

	{#snippet settingsTriangle(id: 'rulers' | 'grid', cls: string, gridRowStyle = '')}
		<!-- 🔍 SEARCH: "settings triangle snippet" - one markup source for the rulers/grid settings
		     triangle; vertical popup: col-start-2 + grid-row on its icon's row; horizontal: under the icon -->
		<!-- Search label: Ruler settings | Grid settings (tooltip of the ▾ settings triangle) -->
		<div
			role="button"
			tabindex="0"
			class="flex items-center justify-center cursor-pointer outline-none focus:outline-none {cls}"
			style={gridRowStyle}
			title={$_(id === 'rulers' ? 'preview.toolbar.rulerSettings' : 'preview.toolbar.gridSettings')}
			onclick={(e: MouseEvent) => { e.stopPropagation(); if (id === 'rulers') rulesMenuOpen = !rulesMenuOpen; else toggleGridMenu(); }}
			onkeydown={(e) => { if (e.key === 'Enter') { e.stopPropagation(); if (id === 'rulers') rulesMenuOpen = !rulesMenuOpen; else toggleGridMenu(); } }}
		>
			<svg class="w-2 h-2 opacity-60" viewBox="0 0 8 8"><polygon points="1,2 7,2 4,6" fill="currentColor"/></svg>
		</div>
	{/snippet}

	{#snippet overflowCloseBtn()}
		<!-- 🔍 SEARCH: "overflow close btn" - pinned ✕; vertical = header right, horizontal = row end (last) -->
		<!-- Search label: Close (tooltip) | Close tools popup (aria-label) -->
		<button
			class="btn btn-ghost btn-xs min-h-0 h-4 w-4 p-0 rounded-sm text-[10px] leading-none shrink-0"
			data-overflow-header-control="1"
			title={$_('common.close')}
			aria-label={$_('preview.toolbar.toolsClose')}
			onclick={(e: MouseEvent) => { e.stopPropagation(); closeOverflow(); }}
		>✕</button>
	{/snippet}

	<!-- Right: tools row + >> overflow popup + pinned ✕ Close (always visible).
	     margin-right = px the panel is clipped past the window edge — keeps the >>/✕ cluster
	     pinned to the VISIBLE right edge (see "right cluster clip shift" above). -->
	<div
		class="flex items-center gap-2 min-w-0 shrink justify-end"
		style={rightClip > 0 ? `margin-right:${rightClip}px` : undefined}
	>
		<!-- 🔍 SEARCH: "toolbar overflow row" - measured; trailing tools that don't fit collapse into the >> popup -->
		<div bind:this={toolsRowEl} class="flex items-center gap-2 min-w-0 overflow-hidden">
			{#each toolOrder.slice(0, toolOrder.length - collapsedCount) as id (id)}
				{@render renderTool(id)}
			{/each}
		</div>

		{#if drawingController && canDraw}
			<!-- Popup-only color palette hosts (no toolbar footprint) -->
			<!-- Search label (palette titles): Minor grid color | Major grid color | Center lines color | Guides color -->
			<ColorMiniPalette
				title={$_(gridColorTarget === 'minor' ? 'preview.toolbar.color.minorGrid' : (gridColorTarget === 'major' ? 'preview.toolbar.color.majorGrid' : (gridColorTarget === 'center' ? 'preview.toolbar.color.centerLines' : 'preview.toolbar.color.guides')))}
				storageKey="draw_grid_color_palette_v1"
				currentColor={(gridColorTarget === 'minor' ? drawingController.gridMinorColor : (gridColorTarget === 'major' ? drawingController.gridMajorColor : (gridColorTarget === 'center' ? drawingController.gridCenterLineColor : drawingController.guidesLineColor)))?.startsWith('#')
					? (gridColorTarget === 'minor' ? drawingController.gridMinorColor : (gridColorTarget === 'major' ? drawingController.gridMajorColor : (gridColorTarget === 'center' ? drawingController.gridCenterLineColor : drawingController.guidesLineColor)))
					: '#7f8799'}
				onchange={(c) => gridColorTarget === 'minor' ? drawingController.setGridMinorColor(c) : (gridColorTarget === 'major' ? drawingController.setGridMajorColor(c) : (gridColorTarget === 'center' ? drawingController.setGridCenterLineColor(c) : drawingController.setGuidesLineColor(c)))}
				allowTransparent={false}
				bind:open={gridColorPaletteOpen}
				anchorRect={gridColorAnchorRect}
				onclose={() => { gridColorPaletteOpen = false; }}
			/>
			<!-- Search label (palette titles): Ruler background color | Cursor guides color -->
			<ColorMiniPalette
				title={$_(rulesColorTarget === 'bg' ? 'preview.toolbar.color.rulerBackground' : 'preview.toolbar.color.cursorGuides')}
				storageKey="draw_ruler_bg_color_palette_v1"
				currentColor={
					rulesColorTarget === 'bg'
						? (drawingController.rulerBgColor?.startsWith('#') ? drawingController.rulerBgColor : '#616161')
						: (drawingController.rulerCursorGuideColor?.startsWith('#') ? drawingController.rulerCursorGuideColor : '#00d4ff')
				}
				onchange={(c) => {
					if (rulesColorTarget === 'bg') drawingController.setRulerBgColor(c);
					else drawingController.setRulerCursorGuideColor(c);
				}}
				allowTransparent={false}
				bind:open={rulesColorPaletteOpen}
				anchorRect={rulesColorAnchorRect}
				onclose={() => { rulesColorPaletteOpen = false; }}
			/>
		{/if}

		<!-- 🔍 SEARCH: "office navbar actions" - office-v1-2 editor buttons lifted one row up
		     into the navbar (the editor's own chrome row is suppressed via exposeToolbar);
		     pinned shrink-0 so they never collapse into the >> overflow popup. -->
		{#if officeActions}
			<div class="flex items-center gap-1 shrink-0">
				{#if officeActions.readOnly}
					<LockStatus readOnly={officeActions.readOnly} review={officeActions.reviewLock} />
				{:else}
				{#if !/\.odt$/i.test(path)}
					<!-- Search label: Edit text (caption) | Show/hide the paragraph editing sidebar (tooltip) -->
					<button
						id="office-toggle-editor"
						class="btn btn-xs rounded-sm px-2 {officeActions.editorOpen ? 'btn-primary' : 'btn-ghost'}"
						disabled={officeActions.busy}
						aria-pressed={officeActions.editorOpen}
						onclick={() => officeActions.toggleEditor()}
						title={$_('preview.toolbar.office.editTextTitle')}
					>{$_('preview.toolbar.office.editText')}</button>
				{/if}
				<!-- Search label: Undo (caption) | Undo document edit (tooltip) -->
				<button
					id="office-undo"
					class="btn btn-xs btn-ghost rounded-sm px-2"
					disabled={!officeActions.canUndo}
					onclick={() => officeActions.undo()}
					title={$_('preview.toolbar.office.undoTitle')}
				>{$_('common.undo')}</button>
				<!-- Search label: Redo (caption) | Redo document edit (tooltip) -->
				<button
					id="office-redo"
					class="btn btn-xs btn-ghost rounded-sm px-2"
					disabled={!officeActions.canRedo}
					onclick={() => officeActions.redo()}
					title={$_('preview.toolbar.office.redoTitle')}
				>{$_('common.redo')}</button>
				{/if}
				{#if !/\.odt$/i.test(path)}
					<!-- Search label: Save (caption) | Save changes to the original file (Ctrl+S) (tooltip) -->
					<button
						id="office-save"
						class="btn btn-xs btn-primary rounded-sm px-2"
						disabled={officeActions.busy || !!officeActions.readOnly}
						onclick={() => officeActions.save()}
						title={$_('preview.toolbar.office.saveTitle')}
					>{$_('common.save')}</button>
					{#if !officeActions.readOnly}
					<!-- Search label: Save copy… (caption) | Save a converted copy after a compatibility review (tooltip) -->
					<button
						id="office-copy"
						class="btn btn-xs btn-ghost rounded-sm px-2"
						disabled={officeActions.busy}
						onclick={() => officeActions.saveCopy()}
						title={$_('preview.toolbar.office.saveCopyTitle')}
					>{$_('preview.toolbar.office.saveCopy')}</button>
					<!-- Search label: Discard… (caption) | Discard in-memory edits and reopen the original (tooltip) -->
					<button
						id="office-discard"
						class="btn btn-xs btn-ghost rounded-sm px-2"
						disabled={!officeActions.canDiscard}
						onclick={() => officeActions.discard()}
						title={$_('preview.toolbar.office.discardTitle')}
					>{$_('preview.toolbar.office.discard')}</button>
					{/if}
				{/if}
				</div>
		{/if}

		<!-- 🔍 SEARCH: "toolbar find toggle" - txt/code preview only; toggles the same find popup
		     Ctrl+F opens (code-editor.svelte cm-find-widget); lit while open (btn-active); pinned
		     left of the full-mode button. -->
		{#if onOpenSearch}
			<!-- Search label: Find (Ctrl+F) | Close find (Ctrl+F) (tooltip + aria-label) -->
			<button class="btn btn-xs btn-ghost rounded-sm px-1.5 shrink-0"
				class:btn-active={searchOpen}
				onclick={() => { onOpenSearch?.(); }}
				title={$_(searchOpen ? 'preview.toolbar.findClose' : 'preview.toolbar.find')}
				aria-label={$_(searchOpen ? 'preview.toolbar.findClose' : 'preview.toolbar.find')}
				aria-pressed={searchOpen}
			>
				<svg class="w-4 h-4" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round">
					<circle cx="6.5" cy="6.5" r="4.5" />
					<line x1="10" y1="10" x2="14" y2="14" />
				</svg>
			</button>
		{/if}

		{@render fileActions?.()}
		<!-- 🔍 SEARCH: "toolbar full mode toggle" - image AND text/code previews; pinned left of the >>
		     overflow button (and left of ✕ when no tools are collapsed) so it never overflows.
		     Same icon set as the full-mode header's exit button in P3-preview.svelte. -->
		{#if onToggleFullMode}
			<!-- Search label: Full screen | Exit full screen (tooltip + aria-label) -->
			<button class="btn btn-xs btn-ghost rounded-sm px-1.5 shrink-0"
				onclick={() => { onToggleFullMode?.(); }}
				title={$_(fullMode ? 'preview.toolbar.fullscreenExit' : 'preview.toolbar.fullscreen')}
				aria-label={$_(fullMode ? 'preview.toolbar.fullscreenExit' : 'preview.toolbar.fullscreen')}
			>
				{#if fullMode}
					<!-- Inward arrows (collapse) -->
					<svg class="w-4 h-4" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round">
						<polyline points="6,2 6,6 2,6" />
						<line x1="2" y1="2" x2="6" y2="6" />
						<polyline points="10,2 10,6 14,6" />
						<line x1="14" y1="2" x2="10" y2="6" />
						<polyline points="6,14 6,10 2,10" />
						<line x1="2" y1="14" x2="6" y2="10" />
						<polyline points="10,14 10,10 14,10" />
						<line x1="14" y1="14" x2="10" y2="10" />
					</svg>
				{:else}
					<!-- Outward arrows (expand) -->
					<svg class="w-4 h-4" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round">
						<polyline points="2,6 2,2 6,2" />
						<line x1="2" y1="2" x2="6" y2="6" />
						<polyline points="14,6 14,2 10,2" />
						<line x1="14" y1="2" x2="10" y2="6" />
						<polyline points="2,10 2,14 6,14" />
						<line x1="2" y1="14" x2="6" y2="10" />
						<polyline points="14,10 14,14 10,14" />
						<line x1="14" y1="14" x2="10" y2="10" />
					</svg>
				{/if}
			</button>
		{/if}

		{#if collapsedCount > 0}
			<!-- 🔍 SEARCH: "toolbar overflow popup" - draggable tools panel; docks under bar middle/right; ✕/Esc/outside/right-click close -->
			<div class="relative shrink-0">
				{#if overflowOpen}
					{@const ovIds = toolOrder.slice(toolOrder.length - collapsedCount)}
					<!-- Backdrop to close on outside click / right-click.
					     Skips the click that just auto-closed the global rotate toolbar —
					     that click should only dismiss the rotate toolbar, not this popup. -->
					<!-- svelte-ignore a11y_no_static_element_interactions -->
					<!-- svelte-ignore a11y_click_events_have_key_events -->
					<div class="fixed inset-0 z-[54]" onclick={() => { if (!rotateMenuJustAutoClosed()) closeOverflow(); }} oncontextmenu={(e) => { e.preventDefault(); if (!rotateMenuJustAutoClosed()) closeOverflow(); }}></div>

					<!-- svelte-ignore a11y_no_static_element_interactions -->
					<!-- plain left/top only — NO transform (a transformed ancestor becomes the
					     containing block for fixed descendants; see grid-menu gotcha) -->
					<!-- horizontal = ONE row: grip header | tools (triangles inline) | ✕ last -->
					<div
						id="preview-toolbar"
						bind:this={overflowPopupEl}
						class="fixed z-[55] bg-base-100 border border-base-content/30 rounded-box shadow-lg p-1.5 min-w-[50px] text-xs {overflowOrient === 'h' ? 'flex items-center gap-1' : ''}"
						style={`left:${overflowPos.left}px; top:${overflowPos.top}px;`}
						onpointerdown={(e: PointerEvent) => e.stopPropagation()}
						oncontextmenu={(e) => { e.preventDefault(); closeOverflow(); }}
					>
						<!-- 🔍 SEARCH: "overflow popup header" - drag handle (grip + Tools);
						     vertical = title bar with ✕ right, horizontal = inline grip at row start -->
						<div
							class="flex items-center gap-1 px-1 text-base-content/70 cursor-move select-none {overflowOrient === 'v' ? 'justify-between mb-1' : 'shrink-0'}"
							onpointerdown={onOverflowHeaderPointerDown}
						>
							<!-- Search label: Tools (overflow popup title) -->
							<div class="flex items-center gap-1">
								<svg class="w-2.5 h-2.5 opacity-50" viewBox="0 0 24 24" fill="currentColor" aria-hidden="true">
									<circle cx="9" cy="6" r="1.5"/><circle cx="15" cy="6" r="1.5"/>
									<circle cx="9" cy="12" r="1.5"/><circle cx="15" cy="12" r="1.5"/>
									<circle cx="9" cy="18" r="1.5"/><circle cx="15" cy="18" r="1.5"/>
								</svg>
								<span class="text-[10px] uppercase tracking-wide">{$_('preview.toolbar.tools')}</span>
							</div>
							{#if overflowOrient === 'v'}
								{@render overflowCloseBtn()}
							{/if}
						</div>

						<!-- 🔍 SEARCH: "overflow popup rows" - vertical (edge-docked): 2-col grid, icons + triangles
						     on their icon's row; horizontal (mid-panel float): single row, triangle INLINE after its icon -->
						<ul
							class="menu menu-xs p-0 w-max"
							class:grid={overflowOrient === 'v'}
							class:flex={overflowOrient === 'h'}
							class:flex-row={overflowOrient === 'h'}
							class:items-center={overflowOrient === 'h'}
							style={overflowOrient === 'v' ? 'grid-template-columns: auto auto; column-gap: 0;' : ''}
						>
							{#each ovIds as id (id)}
								<!-- svelte-ignore a11y_click_events_have_key_events -->
								<!-- svelte-ignore a11y_no_static_element_interactions -->
								<!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
								<li
									class={overflowOrient === 'v' ? 'col-start-1' : 'flex flex-row flex-nowrap items-center'}
									onclick={() => { if (!OVERFLOW_KEEP_OPEN.has(id)) closeOverflow(); }}
								>
									{@render renderTool(id, true)}
									{#if overflowOrient === 'h' && (id === 'rulers' || id === 'grid')}
										{@render settingsTriangle(id, '-ml-1')}
									{/if}
								</li>
							{/each}

							{#if overflowOrient === 'v' && ovIds.includes('rulers')}
								{@render settingsTriangle('rulers', 'col-start-2', `grid-row: ${ovIds.indexOf('rulers') + 1}`)}
							{/if}
							{#if overflowOrient === 'v' && ovIds.includes('grid')}
								{@render settingsTriangle('grid', 'col-start-2', `grid-row: ${ovIds.indexOf('grid') + 1}`)}
							{/if}
						</ul>

						{#if overflowOrient === 'h'}
							<!-- pinned ✕ — LAST item of the single horizontal row -->
							{@render overflowCloseBtn()}
						{/if}
					</div>
				{/if}
				<!-- Search label: More tools (tooltip + aria-label) -->
				<button bind:this={moreBtnEl} class="btn btn-xs btn-ghost rounded-sm px-1.5" onclick={() => { toggleOverflowPopup(); }} title={$_('preview.toolbar.moreTools')} aria-label={$_('preview.toolbar.moreTools')}>
					<svg class="w-3.5 h-3.5" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.5"><polyline points="5 5 12 12 5 19"/><polyline points="12 5 19 12 12 19"/></svg>
				</button>
			</div>
		{/if}

			<!-- 🔍 SEARCH: "rules grid settings backdrop" - top-level so it stays BELOW the >> popup (z-55 stacking context), not above its contents -->
			{#if rulesMenuOpen || gridMenuOpen}
				<!-- svelte-ignore a11y_no_static_element_interactions -->
				<!-- svelte-ignore a11y_click_events_have_key_events -->
				<div class="fixed inset-0 z-[54]" onclick={() => { closeRulesMenu(); closeGridMenu(); }} oncontextmenu={(e) => { e.preventDefault(); closeRulesMenu(); closeGridMenu(); }}></div>
			{/if}

			<!-- ─── Close (pinned last — always visible, never overflows) ─── -->
			{#if showCloseButton}
				<div bind:this={closeControlEl} class="flex shrink-0">
					<PanelCloseButton label={$_('preview.toolbar.closePreview')} onclick={onClose} />
				</div>
			{/if}
	</div>
</div>

<!-- Resize popover — rendered outside the toolbar div so it can escape overflow:hidden -->
{#if kind === 'image' && showResize && url}
	<ResizePopover
		imagePath={path}
		{srcWidth}
		{srcHeight}
		srcFilesize={srcFilesize}
		srcDpi={srcDpi}
		onClose={() => (showResize = false)}
	/>
{/if}

<style>
	:global(.grid-popup-number) {
		border: none !important;
		box-shadow: none !important;
		background-color: var(--fallback-b1, oklch(var(--b1) / 1)) !important;
		color: var(--fallback-bc, oklch(var(--bc) / 1)) !important;
	}

	:global(.grid-popup-number::-webkit-outer-spin-button),
	:global(.grid-popup-number::-webkit-inner-spin-button) {
		margin: 0;
		position: relative;
		right: -1px;
	}

	:global(.grid-popup-select) {
		border: none !important;
		box-shadow: none !important;
		background-color: var(--fallback-b1, oklch(var(--b1) / 1)) !important;
		color: var(--fallback-bc, oklch(var(--bc) / 1)) !important;
	}

	:global(.rules-popup-slider[type='range']) {
		height: 14px;
		appearance: none;
		-webkit-appearance: none;
		--thumb-size: 11px;
		--track-h: 3px;
		--clr: #1e90e6;
		--bg: #dfe6eb;
		background: linear-gradient(90deg,
			var(--clr) 0%, var(--clr) var(--pct),
			var(--bg) var(--pct), var(--bg) 100%)
			no-repeat center / calc(100% - var(--thumb-size)) var(--track-h);
		border-radius: 9999px;
	}

	:global(.rules-popup-slider[type='range']::-webkit-slider-runnable-track) {
		height: var(--track-h);
		border-radius: 9999px;
		background: transparent;
	}

	:global(.rules-popup-slider[type='range']::-webkit-slider-thumb) {
		appearance: none;
		-webkit-appearance: none;
		width: var(--thumb-size);
		height: var(--thumb-size);
		border-radius: 9999px;
		background: var(--clr);
		border: none;
		box-shadow: none;
		margin-top: -4px;
	}

	:global(.rules-popup-slider[type='range']::-moz-range-track) {
		height: var(--track-h);
		border-radius: 9999px;
		background: var(--bg);
	}

	:global(.rules-popup-slider[type='range']::-moz-range-progress) {
		height: var(--track-h);
		border-radius: 9999px;
		background: var(--clr);
	}

	:global(.rules-popup-slider[type='range']::-moz-range-thumb) {
		width: var(--thumb-size);
		height: var(--thumb-size);
		border-radius: 9999px;
		background: var(--clr);
		border: none;
		box-shadow: none;
	}
</style>
