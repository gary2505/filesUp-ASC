<!--
═══════════════════════════════════════════════════════════════════════════════
FILE: src/lib/P3/Preview/P3-preview.svelte
═══════════════════════════════════════════════════════════════════════════════

USED BY:
  - src/lib/P3/P3Panel.svelte
  - src/lib/layout/tabs/Tab1Layout.svelte
  - src/lib/components/panels/FileViewPreview.svelte

Logic is split across smaller files:
  - use-zoom.svelte.ts      → ZoomController (all zoom state + ops)
  - use-transform.svelte.ts → TransformController (rotate/flip/straighten + deferred save)
  - preview-toolbar.svelte  → action bar
  - render-mode-toggle.svelte → Source/Preview/Split group (navbar + full-mode header)
  - rendered-preview.svelte → document view preview pane (md/code/html/svg dispatcher)
  - doc-pages.svelte        → paginated Single/Two Pages viewport (A4, windowed, page zoom)
  - doc-pagination.ts       → page geometry constants + pagination math
  - doc-view-controls.svelte→ status-bar view mode buttons + zoom slider
  - rotate-menu.svelte      → rotate/flip dropdown (used inside toolbar)
  - straighten-ruler.svelte → ruler UI shown below image
  - enhanced-media-viewer.svelte → media viewer with custom controls, used for video/audio and optionally PDF
  -resize-overlay.svelte    → resize UI with live preview, shown when resizing an image
  
═══════════════════════════════════════════════════════════════════════════════
-->
<script module lang="ts">
	import { appNativeMessage } from "../../../system-v1-0/native-messages";
	// Shared across every mounted P3-preview (P3 panel, floating preview windows,
	// FileViewPreview) — all live in one window, so svelte:window keydown fires in
	// each instance. The last preview the user interacted with owns the Ctrl± zoom
	// hotkeys; no other instance reacts to the same keypress (TXT steps docZoom,
	// image kinds keep the fine zoom below).
	let zoomOwnerEl: HTMLElement | null = null;
	let handledPreviewFocusTick = 0;
	// 🔍 SEARCH: "space full screen open request" - shared consumption counter for
	// previewFullModeTick (p3.store): whichever mounted instance shows the p3 panel's
	// previewPath claims the tick, same one-instance-wins rule as handledPreviewFocusTick.
	let handledFullModeTick = 0;
	function ownsZoom(el: HTMLElement | null): boolean {
		return zoomOwnerEl === null || zoomOwnerEl === el;
	}
</script>
<script lang="ts">
	import { uiMessage } from '$lib/features/languages/i18n';
	import { tFallback as uiText } from '$lib/features/languages/i18n';
	import { fileUrl } from './url';
	import { kindOf, extOf, SAVE_FORMAT_EXTS, ALPHA_EXTS, CANVAS_NATIVE_EXTS } from './filetypes';
	import { previewSettings } from '$lib/features/settings/settings-preview';
	import { preview } from '$lib/settings/registry';
	import { LRU } from './cache';
	import { invoke } from '@tauri-apps/api/core';
	import { invokeOp } from '$lib/tauri/invoke-op';
	import { listen, type UnlistenFn } from '@tauri-apps/api/event';
	import CodeEditor from './code-editor.svelte';
	import { defaultFontPx, fontFamily } from '$lib/office-v1-2/font-defaults';
	import SectionsPanel from './sections-panel.svelte';
	import { dirtyFiles, savedText } from '$lib/shared/dirtyFiles.store';
	import type { OfficeStatusBarState, OfficeToolbarActions } from '$lib/office-v1-2/office-types';
	import { createDebugLogger } from '$lib/system/logging/unified-logger';
	import { p2PreviewImages, p3Actions, p3PdfCommandDraft, p3PdfViewer, p3PreviewPath, previewFocusTick, previewFullModeTick, selectFileAfterDelete, type PreviewNeighbors } from '$lib/P3/Preview/stores/p3.store';
	import { currentPanelFocus } from '$lib/features/tabs/active-panel-store';
	import { pdfFullModeStore, closePdfFullMode, openPdfFullMode, togglePdfFullMode } from '$lib/features/pdf-js-v2/stores/pdf-full-mode.store';
	import { llog } from '$lib/system/logging/llog';
	import NavigatorOverlay from '$lib/P3/Preview/navigator-overlay.svelte';
	import CropOverlay from '$lib/P3/Preview/crop-overlay.svelte';
	import { openCropToolbar, closeCropToolbar, updateCropApplied } from '$lib/P3/Preview/crop-toolbar.store';
	import { closeRotateMenu } from '$lib/P3/Preview/rotate-menu.store';
	import { notifyHint } from '$lib/shared/ui/notify';
	import { appSettings } from '$lib/features/settings/settings-store';
	import { runDeleteWorkflow, type DeleteSelectionSummary } from '$lib/P3/parts/deleteWorkflow';
	import { showMessageToast } from '$lib/features/toast/toast-center-store';
	import { showSnackbar } from '$lib/features/ui/snackbar.store';
	import { tWithFallback } from '$lib/features/languages/i18n';
	import { listDir } from '$lib/tauri/fs';
	import { suppressWatcherRefresh } from '$lib/services/fsWatcher';
	import { validatePortableName } from '$lib/shared/namePolicy';
	import LockStatus from '$lib/office-v1-2/lock-status.svelte';
	import { documentAccess, isDocumentArtifact } from '$lib/shared/document-lock';
	import { isFile } from '$lib/shared/fs.wrapped';
	import { deletedItems } from '$lib/shared/deletedItems.store';
	import { isAbsolutePath } from '$lib/shared/path-id';
	import { naturalCompare } from '$lib/folderTree/sort/buckets';
	import { imageParentFolder, imageTrashBusy, redoImageTrash, trashImage, undoImageTrash } from './image-trash';
	import ImageTrashButton from './image-trash-button.svelte';
	import ImagePreviewError from './image-preview-error.svelte';
	import ImageTrashHistoryButtons from './image-trash-history-buttons.svelte';
	import { ZoomController } from './use-zoom.svelte';
	import { TransformController } from './use-transform.svelte';
	import PreviewToolbar from './preview-toolbar.svelte';
	import PanelCloseButton from '$lib/features/panels/panel-close-button.svelte';
	import ArrowBtn from '$lib/ui/tpl/arrow-btn.svelte';
	import RenderModeToggle from './render-mode-toggle.svelte';
	import RenderedPreview from './rendered-preview.svelte';
	import DocViewControls from './doc-view-controls.svelte';
	import DocZoomDock from './doc-zoom-dock.svelte';
	import Resizer from '$lib/features/resizer/resizer.svelte';
	import { renderMarkdown } from './render-markdown';
	import { fileUrlSlashed } from './url';
	import { PAGE_W, PAGE_H, PAGE_GAP } from './doc-pagination';
	import type { DocViewMode } from '$lib/features/settings/settings-preview';
	import { tick, untrack } from 'svelte';
	import SaveDialog from '$lib/ui/tpl/save-dialog.svelte';
	import NewFileDialog from './new-file-dialog.svelte';
	import TextSaveCopy from './text-save-copy.svelte';
	import DrawingSaveCopy from './drawing-save-copy.svelte';
	import StraightenRuler from './straighten-ruler.svelte';
	import PreviewContextMenu from './preview-context-menu.svelte';
	import ConverterEntry from '$lib/file-converter/converter-v1-0/entry.svelte';
	import { converter } from '$lib/file-converter/converter-v1-0/store.svelte';
	import { openEnhancePanel } from './enhance-panel.store';
	import { PdfZoomController } from './use-pdf-zoom.svelte.ts';
	import { onMount } from 'svelte';
	import { onDestroy } from 'svelte';
	import { copyToClipboard } from '$lib/shared/copyPathUtils';
	import { DrawingController } from './drawing/drawing-controller.svelte';
	import { handleDrawingShortcut } from './drawing/drawing-shortcuts';
	import { buildDrawingSvgMarkup } from './drawing/drawing-export-svg';
	import { documentToSnapshot, type DrawingControllerDocumentSnapshot } from './drawing/document-serialize';
	import { getDefaultFilesUpProjectName, getDocumentBaseContentSavePath, isFilesUpProjectPath, loadFilesUpDocument, resolveDocumentBaseContentCandidates, resolveDocumentBaseContentPath, saveFilesUpDocument } from './drawing/document-io';
	import { createEmptyDocument, type FilesUpDocument } from './drawing/document-model';
	import { hasUnsavedDrawingProjectChanges } from './drawing/project-preview-state';
	import WorkspaceRulers from './drawing/workspace-rulers.svelte';
	import WorkspaceGrid from './drawing/workspace-grid.svelte';
	import WorkspaceGuides from './drawing/workspace-guides.svelte';
	import { applyBitmapEraseOpsToContext } from './drawing/tools/bitmap-erase';
	import { treeSelection } from '$lib/P2/store/selection.store';

	const WORKSPACE_RULER_SIZE = 20;

	const log = createDebugLogger('P3Preview');
	const SCOPE = 'ui' as const;

	let { path = null, suspended = false, fromDocuments = false, showCloseButton = true,
		imageTrashEnabled = false, imagePreviewEmpty = false, onclose, onback }: {
		path?: string | null; suspended?: boolean; fromDocuments?: boolean; showCloseButton?: boolean;
		imageTrashEnabled?: boolean; imagePreviewEmpty?: boolean;
		onclose?: () => void; onback?: () => void;
	} = $props();
	const instanceId = $props.id();

	// 🔍 SEARCH: "pdf compare other panel candidate" - resolves the focused PDF in P2 so PdfWorkspace can compare against the other panel without extra global lookups.
	// CRITICAL for next agent:
	// 1) This stays read-only and only passes a candidate path into the PDF workspace.
	// 2) The focused P2 item is the default "other panel" source; non-PDF and same-file targets are filtered out here.
	// 3) Do-not-break rule: keep compare-target resolution in the preview host so PdfWorkspace stays reusable and does not reach into P2 stores directly.
	let pdfCompareCandidatePath = $derived.by(() => {
		const focusedPath = $treeSelection.focusedId;
		if (typeof focusedPath !== 'string' || !focusedPath.trim()) return null;
		if (typeof path === 'string' && focusedPath.toLowerCase() === path.toLowerCase()) return null;
		return kindOf(focusedPath) === 'pdf' ? focusedPath : null;
	});

	// ── Composable controllers ───────────────────────────────────────────────
	const zoomCtl = new ZoomController(
		() => imgContainerEl,
		() => path ?? null
	);
	const tfmCtl = new TransformController(
		() => path ?? null,
		(_result, clearState) => {
			// Reload the image URL so the browser fetches saved pixels.
			// clearState() is called from onImageLoad after the new pixels arrive.
			_pendingClearState = clearState;
			reload();
		}
	);
	let _pendingClearState: (() => void) | null = null;

	// ── PDF zoom controller ──────────────────────────────────────────────────
	const pdfZoom = new PdfZoomController();
	const drawingCtl = new DrawingController();

	// ── Viewer state ─────────────────────────────────────────────────────────
	let s: any;
	const unsub = previewSettings.subscribe((v) => (s = v));
	let info: { size: number } | null = $state(null);
	let kind     = $state('unknown');
	let url:  string | null = $state(null);
	let text: string | null = $state(null);
	let html: string | null = $state(null);
	let error: string | null = $state(null);
	let useCodeEditor = $state(false);
	// CodeEditor instance (bind:this) — lets the toolbar Find button open its find popup.
	let codeEditorRef: {
		openFindWidget(withReplace?: boolean): boolean;
		toggleFindWidget(): void;
		focusEditor?(): void;
		scrollToLine(line: number): void;
		deleteLineRange(fromLine: number, toLineInclusive: number): void;
		insertLinesAfter(afterLine: number, text: string): void;
	} | null = $state(null);
	// Mirrors the find widget's open state so the toolbar toggle can light up (Ctrl+F too).
	let findOpen = $state(false);

	export function openFileFind(): boolean {
		return kind === 'text' && loadedTextPath === path && (codeEditorRef?.openFindWidget() ?? false);
	}
	// 🔍 SEARCH: "sections panel state" - left sections rail (md headings / txt blocks /
	// 60-line pages) + caret line for the active-tile highlight.
	let sectionsOpen = $state(false);
	let textPages = $state<import('./doc-pagination').PageSlice[]>([]);
	let textPageIndex = $state(0);
	function focusThumbnail(current: boolean) {
		const selector = current ? '[data-page-thumbnail][aria-current="page"]' : '[data-page-thumbnail]';
		const tile = previewRootEl?.querySelector<HTMLElement>(selector);
		if (!tile) return false;
		tile.focus({ preventScroll: true });
		tile.scrollIntoView({ block: 'nearest' });
		return true;
	}

	$effect(() => {
		if ($currentPanelFocus !== 'P3' || suspended) return;
		void tick().then(() => {
			if ($currentPanelFocus === 'P3' && sectionsOpen && !suspended) focusThumbnail(true);
		});
	});
	async function toggleSections() {
		sectionsOpen = !sectionsOpen;
		if (!sectionsOpen) return;
		await tick();
		if (!focusThumbnail(true)) focusThumbnail(false);
	}
	let sectionsActiveLine = $state(1);
	// 🔍 SEARCH: "editable text preview" - unsaved-changes tracking for the CodeMirror editor
	let originalText = $state('');
	// LF-normalized comparison copy (CodeMirror reports \n); computed once per load,
	// never per keystroke.
	let originalNormalized = '';
	let textLocked = $state(false);
	let textEditable = $state(false);
	let docxPath: string | null = $state(null);
	let officeDocPath: string | null = $state(null);
	let officePath = $derived.by(() => {
		if (kind === 'docx') return docxPath;
		if (kind === 'officeDoc') return officeDocPath;
		return null;
	});
	// Office-v1-2 navbar actions published by the embedded OfficeEditor (bound
	// through OfficePreview) — drives the toolbar cluster + File-menu save items.
	let officeActions = $state<OfficeToolbarActions | null>(null);
	// Office-v1-2 status-bar state (Ready text, page nav, view mode + zoom),
	// published the same way for the bottom status bar.
	let officeStatus = $state<OfficeStatusBarState | null>(null);
	let pendingDrawingDocument = $state<DrawingControllerDocumentSnapshot | null>(null);
	let pendingDrawingDocumentLoaded = $state(false);
	let savedDrawingDocument = $state<DrawingControllerDocumentSnapshot | null>(null);
	let drawingOriginal: string | undefined;
	let drawingProjectSavePath = $state<string | null>(null);
	let projectBaseImagePath = $state<string | null>(null);
	let projectMissingBaseImagePath = $state<string | null>(null);
	let projectLoadError = $state<string | null>(null);
	let shouldAutoEnterProjectDrawMode = $state(false);
	let drawingPrefsLoaded = $state(false);
	let drawingPrefsLoadInFlight = false;

	// ── UI state ─────────────────────────────────────────────────────────────
	let imgContainerEl: HTMLDivElement | null = $state(null);
	let imgEl:  HTMLImageElement | null = $state(null);
	// 🔍 SEARCH: "context menu" — right-click menu state
	let ctxMenuX     = $state(0);
	let ctxMenuY     = $state(0);
	let showCtxMenu  = $state(false);
	let showResize   = $state(false); // bound to toolbar; context menu can also open it
	// 🔍 SEARCH: "image full mode" - CSS-only root swap to fixed overlay (pdf-v2 full mode pattern)
	// 🔍 SEARCH: "preview full mode state" - covers image AND text/code previews (pdf uses pdfFullModeStore)
	let previewFullMode = $state(false);

	// ── Document view system (txt/md/code/html/svg) ──────────────────────────
	// 🔍 SEARCH: "document view state" - Source/Preview/Split navbar layout + Normal/
	// Single/Two Pages status-bar view + page zoom. Layout is transient (Source default
	// per file); view mode + zoom persist per file type in previewSettings.docView.
	type PreviewLayout = 'source' | 'preview' | 'split';
	let previewLayout = $state<PreviewLayout>('source');
	let docViewMode = $state<DocViewMode>('normal');
	let docZoom = $state(1);
	// Live mirror of the editor buffer — the preview pane renders unsaved edits (dirty wins).
	let liveText = $state<string | null>(null);
	// Cache-bust token for html/svg asset URLs (bumped on each load).
	let assetToken = $state(0);
	// Viewer area width (bind:clientWidth) — drives the Two-Pages "panel too narrow" fallback.
	let viewerWidth = $state(0);
	// Viewer-area height (excludes the status bar) — Fit to Height uses it in Page views.
	let viewerHeight = $state(0);
	// Pane wrappers for the font-zoom fit measurement: Source pane hosts the source
	// CodeEditor; preview pane hosts RenderedPreview (Normal-view CodeEditor/article).
	let sourcePaneEl: HTMLDivElement | null = $state(null);
	let previewPaneEl: HTMLDivElement | null = $state(null);
	// Dockable txt doc-view zoom bar (doc-zoom-dock.svelte): preview toolbar row =
	// toolbar-center drop zone, preview status bar = statusbar-center/-right zones.
	let docToolbarEl: HTMLDivElement | null = $state(null);
	let docStatusBarEl: HTMLDivElement | null = $state(null);
	let renderedPreviewRef: { goToLine(line: number, pageIndex?: number): void; getFirstVisibleLine(): number } | null = $state(null);

	const docExt = $derived(path ? extOf(path) : '');
	// html/svg render as one artifact — nothing to paginate; mode buttons hidden, zoom stays.
	const docPaginatable = $derived(!['html', 'htm', 'svg'].includes(docExt));
	// Two Pages is offered whenever the panel can fit both pages at the SMALLEST zoom
	// (50%, the setDocZoom clamp) — the click itself auto-fits zoom to the panel, so
	// gating on the current zoom would disable the button in exactly the case the
	// auto-fit exists for. Above that, zooming in past the fit falls back to Single.
	const MIN_DOC_ZOOM = 0.5;
	const twoPagesDisabled = $derived(viewerWidth > 0 && viewerWidth < (2 * PAGE_W + PAGE_GAP) * MIN_DOC_ZOOM + 24);
	// Narrow panel: fall back to Single Page WITHOUT overwriting the stored 'two' preference.
	const effectiveDocViewMode = $derived(docViewMode === 'two' && twoPagesDisabled ? 'single' : docViewMode);
	const useTextPages = $derived(previewLayout !== 'source' && effectiveDocViewMode !== 'normal' && extOf(path || '') === 'txt');
	// Source layout has no preview pane, so zoom switches meaning: text font size
	// (doc-zoom slider drives the CodeEditor/pre font). Preview/Split keep the
	// preview-pane semantics (font size in Normal, page scale in Single/Two).
	const sourceZoom = $derived(previewLayout === 'source' ? docZoom : 1);
	const docAssetSrc = $derived.by(() => {
		if (!path) return null;
		if (docExt === 'html' || docExt === 'htm') return fileUrlSlashed(path) + (assetToken ? `?v=${assetToken}` : '');
		if (docExt === 'svg') return fileUrl(path) + (assetToken ? `?v=${assetToken}` : '');
		return null;
	});
	let drawMode    = $state(false);
	let drawToolbarVisible = $state(true);
	let pdfInIframe = true;
	let isPanning   = $state(false);
	let isSpacePanHeld = $state(false);
	// 🔍 SEARCH: "space tap toggles full screen" - true when the current Space hold was
	// consumed by a viewport pan drag; a bare tap (no drag) toggles preview full screen on keyup.
	let spacePanUsed = false;
	let isHandToolPinned = $state(false);
	let panStartX   = 0;
	let panStartY   = 0;
	let panPointerStartX = 0;
	let panPointerStartY = 0;
	let panSpeedMultiplier = 1;
	let lastMiddleClickAt = 0;
	let zClickZoomArmed = false;
	let zClickZoomUsed = false;
	let navPinned   = $state(false);
	let isDeleting  = $state(false);
	let noMoreFiles = $state(false);
	let imageNavigation = $state<{ path: string; neighbors: PreviewNeighbors } | null>(null);
	const imageNeighbors = $derived(imageNavigation?.path === path ? imageNavigation?.neighbors : undefined);
	$effect(() => {
		const currentPath = path;
		if (suspended || !currentPath || kindOf(currentPath) !== 'image' || !isAbsolutePath(currentPath)) return;
		const imageOrder = $p2PreviewImages;
		let current = true;
		void p3Actions.getPreviewNeighbors(currentPath, imageOrder).then((neighbors) => {
			if (current) imageNavigation = { path: currentPath, neighbors };
		}).catch((error) => {
			if (!current) return;
			imageNavigation = null;
			log.error(SCOPE, 'imageNavigation', 'Failed to list adjacent images', { error });
		});
		return () => { current = false; };
	});
	const showImageTrash = $derived(imageTrashEnabled && (imagePreviewEmpty || (!!path && kindOf(path) === 'image')));
	let imgLoadStart = 0;
	let imageFallbackTried = $state(false);
	let imageLoadFailed = $state(false);
	let stylePopupAnchorX = $state(120);
	let stylePopupAnchorY = $state(120);
	let stylePopupOpenSignal = $state(0);
	let stylePopupInitialAnchorSet = $state(false);
	let drawingInspectorTab = $state<'style' | 'structure'>('style');
	let showNewFileDialog = $state(false);
	// 🔍 SEARCH: "text save as copy open" - File menu → Save As Copy for the CM text file
	let textSaveCopyOpen = $state(false);
	// 🔍 SEARCH: "drawing save as copy open" - File menu → Save As Copy for the drawing image
	let drawingSaveCopyOpen = $state(false);
	let imageSurfaceBgColor = $state('#ffffff');
	let imageWorkspaceBgColor = $state('#d1d5db');
	let imageHasTransparency = $state(false);

	type NewFileCreateDetail = {
		category: 'general' | 'image-photo' | 'diagram' | 'slides' | 'web-icon' | 'plan-cad';
		tile: 'image-photo' | 'diagram' | 'slides' | 'web-icon' | 'clipboard' | 'template';
		name: string;
		preset: string;
		width: number;
		height: number;
		unit: 'px' | 'Inches' | 'Millimeters';
		orientation: 'landscape' | 'portrait';
		background: 'White' | 'Transparent' | 'Black' | 'Gray' | 'Custom';
		backgroundColor: string;
		colorMode: 'RGB';
		bitDepth: 8;
	};

	type NewCanvasDraft = {
		virtualPath: string;
		fileName: string;
		canvasUrl: string;
		width: number;
		height: number;
		background: NewFileCreateDetail['background'];
		backgroundColor: string;
		colorMode: 'RGB';
		bitDepth: 8;
		snapshot: DrawingControllerDocumentSnapshot;
	};

	let newCanvasDraft = $state<NewCanvasDraft | null>(null);

	// Crop state
	interface CropRectLocal { x: number; y: number; w: number; h: number; }
	let cropMode  = $state(false);
	let cropApplied = $state(false);
	let cropApplyInFlight = $state(false);
	let cropToolbarOpened = $state(false);
	let skipNextReactiveReload = false;  // plain var — must NOT be $state to avoid re-triggering the $effect when consumed
	let suppressReactiveReloadUntil = 0; // one-shot window to avoid redundant post-crop reload (v=4)
	let skipReloadAfterCropClose = false; // one-shot skip to prevent loadPreview after CROP_CLOSE_ONLOAD
	let suspendAutoFit = false;  // plain var — freezes zoom/pan during crop apply+reload+close
	let cropViewSnapshot: {
		zoom: number;
		defaultZoom: number;
		scrollLeft: number;
		scrollTop: number;
		viewportW: number;
		viewportH: number;
		cropRect: CropRectLocal;
	} | null = null;
	let cropUndoInfo: { originalPath: string; backupPath: string } | null = $state(null);
	let cropRedoRect: CropRectLocal | null = $state(null);
	let drawingImageUndoInfo: { originalPath: string; backupPath: string } | null = $state(null);
	let drawingImageRedoInfo: { originalPath: string; backupPath: string } | null = $state(null);
	let cropLastAppliedRect: CropRectLocal | null = $state(null);
	let cropAutoCloseTimer: ReturnType<typeof setTimeout> | null = null;
	let cropOverlayRef: CropOverlay | null = $state(null);
	let cropWorkflowSeq = $state(0);
	let activeCropWorkflowId: number | null = $state(null);
	let activeCropJobId: string | null = $state(null);
	let cropJobUnlisten: UnlistenFn | null = null;
	// Drawing image undo map — ephemeral per-session, no persistence needed
	let _drawingUndoMap: Record<string, string> = $state({});
	// Editable copy pref — async hydrated from preview module settings on init
	let _editableCopyPref = $state(true);
	void preview.loadSettings().then((file) => { _editableCopyPref = (file.editableCopyPref as boolean) ?? true; }).catch(() => {});

	type CropResultPayload = {
		output_path: string;
		backup_path: string;
		warning: string;
	};

	type CropJobResultPayload = {
		job_id: string;
		ok: boolean;
		result?: CropResultPayload | null;
		error?: string | null;
	};
	type PreviewEditMode = 'view' | 'zoom' | 'transform' | 'resize' | 'draw';
	let editMode = $derived.by<PreviewEditMode>(() => {
		if (drawMode) return 'draw';
		if (showResize) return 'resize';
		if (cropMode || tfmCtl.straightenOpen) return 'transform';
		if (Math.abs(zoomCtl.zoom - zoomCtl.defaultZoom) > 0.0001) return 'zoom';
		return 'view';
	});

	// 🔍 SEARCH: "crop mode activation" - open crop toolbar and init crop area
	// Intent: When crop mode activates, always show crop tools with 90% crop area pre-selected
	// Open / close crop toolbar via store when cropMode changes
	$effect(() => {
		if (cropMode) {
			if (!cropToolbarOpened) {
				// Mutual exclusion: close the floating rotate menu when crop opens
				closeRotateMenu();
				// Find the crop button in the toolbar for triggerRect (stable attribute: its aria-label is translated)
				const cropBtn = document.querySelector('[data-preview-tool="crop"]') as HTMLElement | null;
				openCropToolbar({
					applied: cropApplied,
					callbacks: {
						onApply: () => cropOverlayRef?.apply(),
						onCancel: () => {
							if (cropAutoCloseTimer) { clearTimeout(cropAutoCloseTimer); cropAutoCloseTimer = null; }
							suspendAutoFit = false;
							cropViewSnapshot = null;
							cropMode = false; cropApplied = false;
						},
						onUndo: () => undoCrop(),
						onClear: () => cropOverlayRef?.clearSelection(),
					},
					triggerRect: cropBtn?.getBoundingClientRect() ?? null,
					boundsEl: previewRootEl,
				});
				cropToolbarOpened = true;
			}
		} else {
			if (cropToolbarOpened) {
				closeCropToolbar();
				cropToolbarOpened = false;
			}
		}
	});

	// Sync cropApplied to the global toolbar store
	let _lastSyncedCropApplied: boolean | null = null;
	$effect(() => {
		if (_lastSyncedCropApplied === cropApplied) return;
		_lastSyncedCropApplied = cropApplied;
		updateCropApplied(cropApplied);
	});

	// Outer preview panel element — passed to RotateMenu as drag bounds
	let previewRootEl: HTMLDivElement | null = $state(null);

	// 🔍 SEARCH: "preview focus request" - openers (P2/P3 openPreview, Recent) bump
	// previewFocusTick so DOM focus lands ON the text (editor caret), not the
	// clicked row. Text/code/md previews load asynchronously, so wait until the
	// current path's CodeEditor mounts before focusing.
	let pendingFocusTick = $state(0);
	let loadedTextPath: string | null = $state(null);
	$effect(() => {
		const t = $previewFocusTick;
		if (!t || t === handledPreviewFocusTick) return;
		if (path && $p3PreviewPath && path !== $p3PreviewPath) return;
		pendingFocusTick = t;
	});
	// 🔍 SEARCH: "space full screen open request" - P2/P3 file lists (Space on the selected
	// row) bump previewFullModeTick right before opening the preview; the instance showing
	// the p3 panel's file consumes it and enters full screen directly.
	// CRITICAL for next agent:
	// 1) Source order matters: this effect must run BEFORE the pendingFocus effect below —
	//    spaceOpenedFullMode decides editor-caret vs preview-root focus for text kinds,
	//    or the Space that opened full screen would type into the file on the next press.
	// 2) Always advance handledFullModeTick once claimed (shared module counter) even when
	//    suspended — a stale tick must never full-screen an unrelated later open.
	let spaceOpenedFullMode = false;
	$effect(() => {
		const t = $previewFullModeTick;
		if (!t || t === handledFullModeTick) return;
		if (!path || path !== $p3PreviewPath) return;
		handledFullModeTick = t;
		if (suspended) return;
		spaceOpenedFullMode = true;
		if (kind === 'pdf') {
			openPdfFullMode();
			return;
		}
		previewFullMode = true;
	});
	$effect(() => {
		const t = pendingFocusTick;
		if (!t || t === handledPreviewFocusTick || suspended || $currentPanelFocus !== 'P3') return;
		// spaceOpenedFullMode (set by the effect above): the Space that opened full screen
		// must land focus on the preview ROOT, not the text editor caret — or the next
		// Space would type into the file instead of toggling full screen.
		const wantsRootFocus = spaceOpenedFullMode;
		spaceOpenedFullMode = false;
		const expectsEditor = kind === 'text' && !error && !wantsRootFocus && (fromDocuments || $previewSettings?.code?.useCodeEditor !== false);
		if (expectsEditor) {
			if (text === null || loadedTextPath !== path || !useCodeEditor || !codeEditorRef?.focusEditor) return;
			handledPreviewFocusTick = t;
			pendingFocusTick = 0;
			const ed = codeEditorRef;
			const root = previewRootEl;
			void tick().then(() => {
				if (!root?.isConnected || suspended || $currentPanelFocus !== 'P3' || document.activeElement?.closest('[data-quick-view]')) return;
				zoomOwnerEl = root;
				if (!sectionsOpen || !focusThumbnail(true)) ed.focusEditor?.();
			});
			return;
		}
		if (kind === 'unknown' && path && !error) return;
		handledPreviewFocusTick = t;
		pendingFocusTick = 0;
		const root = previewRootEl;
		void tick().then(() => {
			if (!root?.isConnected || suspended || $currentPanelFocus !== 'P3' || document.activeElement?.closest('[data-quick-view]')) return;
			zoomOwnerEl = root;
			if (!sectionsOpen || !focusThumbnail(true)) root.focus({ preventScroll: true });
		});
	});

	// File metadata for status bar
	interface FileMetadata { size: number; modified?: string; created?: string; width?: number; height?: number; pages?: number; dpi?: number; bpp?: number; }
	let metadata: FileMetadata | null = $state(null);
	let forceResizeZoomPolicy = $state(false);

	/**
	 * Phase 2 migration helper: central place for deciding whether the current preview can
	 * host drawing. Today that still means plain raster-image preview, but callers stop
	 * depending on raw `kind === 'image'` checks directly.
	 */
	function canShowImageViewport(previewKind: string, previewUrl: string | null, projectImagePath: string | null): boolean {
		return !!previewUrl && (previewKind === 'image' || !!projectImagePath || (previewKind === 'flsup' && !!newCanvasDraft));
	}

	function canDrawOnPreview(previewKind: string, previewUrl: string | null, projectImagePath: string | null): boolean {
		return canShowImageViewport(previewKind, previewUrl, projectImagePath);
	}

	/**
	 * Crop/rotate/navigator remain raster-image-only for now, even while the drawing
	 * architecture moves toward document-aware flows.
	 */
	function isImageTransformable(previewKind: string): boolean {
		return previewKind === 'image';
	}

	function usesImageWorkspaceSurface(previewKind: string, projectImagePath: string | null): boolean {
		return previewKind === 'image' || !!projectImagePath;
	}

	async function ensureDrawingPrefsLoaded(): Promise<void> {
		if (drawingPrefsLoaded || drawingPrefsLoadInFlight) return;
		drawingPrefsLoadInFlight = true;
		try {
			await drawingCtl.loadPrefs();
			drawingPrefsLoaded = true;
		} finally {
			drawingPrefsLoadInFlight = false;
		}
	}

	function canOverwriteDrawingImage(previewKind: string, currentPath: string | null): boolean {
		if (previewKind !== 'image' || !currentPath) return false;
		return SAVE_FORMAT_EXTS.has(extOf(currentPath));
	}

	function getDrawingContextPath(currentPath: string | null, projectImagePath: string | null): string | null {
		return projectImagePath ?? currentPath;
	}

	function isVirtualDraftPath(input: string | null | undefined): boolean {
		return !!input && input.startsWith('untitled:/');
	}

	function toDraftProjectFileName(name: string): string {
		const trimmed = name.trim() || 'Untitled';
		return trimmed.toLowerCase().endsWith('.flsup') ? trimmed : `${trimmed}.flsup`;
	}

	function createBlankCanvasDataUrl(width: number, height: number, backgroundColor: string): string {
		const canvas = document.createElement('canvas');
		canvas.width = Math.max(1, Math.round(width));
		canvas.height = Math.max(1, Math.round(height));
		const ctx = canvas.getContext('2d');
		if (!ctx) return 'data:image/png;base64,';
		ctx.clearRect(0, 0, canvas.width, canvas.height);
		if (backgroundColor !== 'transparent') {
			ctx.fillStyle = backgroundColor;
			ctx.fillRect(0, 0, canvas.width, canvas.height);
		}
		return canvas.toDataURL('image/png');
	}

	function createNewCanvasDraft(detail: NewFileCreateDetail): NewCanvasDraft {
		const fileName = toDraftProjectFileName(detail.name);
		const doc = createEmptyDocument({
			kind: 'none',
			width: detail.width,
			height: detail.height,
			backgroundColor: detail.backgroundColor,
			colorMode: detail.colorMode,
			bitDepth: detail.bitDepth
		});
		const snapshot = documentToSnapshot(doc);
		return {
			virtualPath: `untitled:/${fileName}`,
			fileName,
			canvasUrl: createBlankCanvasDataUrl(detail.width, detail.height, detail.backgroundColor),
			width: detail.width,
			height: detail.height,
			background: detail.background,
			backgroundColor: detail.backgroundColor,
			colorMode: detail.colorMode,
			bitDepth: detail.bitDepth,
			snapshot
		};
	}

	function openNewCanvasDraft(detail: NewFileCreateDetail): void {
		const draft = createNewCanvasDraft(detail);
		newCanvasDraft = draft;
		drawingCtl.clear();
		pendingDrawingDocument = draft.snapshot;
		pendingDrawingDocumentLoaded = false;
		savedDrawingDocument = draft.snapshot;
		drawingProjectSavePath = null;
		projectBaseImagePath = null;
		projectMissingBaseImagePath = null;
		projectLoadError = null;
		showNewFileDialog = false;
		p3Actions.openPreview(draft.virtualPath);
	}

	function normalizeUndoPathKey(inputPath: string): string {
		return inputPath.toLowerCase().replace(/[\\/]+$/, '');
	}

	function readDrawingUndoMap(): Record<string, string> {
		return _drawingUndoMap;
	}

	function writeDrawingUndoMap(next: Record<string, string>): void {
		_drawingUndoMap = next;
	}

	function setPersistedDrawingUndoPath(originalPath: string, backupPath: string): void {
		const map = readDrawingUndoMap();
		map[normalizeUndoPathKey(originalPath)] = backupPath;
		writeDrawingUndoMap(map);
	}

	function clearPersistedDrawingUndoPath(originalPath: string): void {
		const map = readDrawingUndoMap();
		delete map[normalizeUndoPathKey(originalPath)];
		writeDrawingUndoMap(map);
	}

	function getPersistedDrawingUndoPath(originalPath: string): string | null {
		const map = readDrawingUndoMap();
		return map[normalizeUndoPathKey(originalPath)] ?? null;
	}

	async function hydrateDrawingUndoForPath(filePath: string): Promise<void> {
		drawingImageUndoInfo = null;
		drawingImageRedoInfo = null;

		const backupPath = getPersistedDrawingUndoPath(filePath);
		if (!backupPath) return;

		const exists = await invoke<boolean>('path_exists', { path: backupPath }).catch(() => false);
		if (!exists) {
			clearPersistedDrawingUndoPath(filePath);
			return;
		}

		drawingImageUndoInfo = {
			originalPath: filePath,
			backupPath
		};
	}

	function exitDrawMode(): void {
		drawMode = false;
		drawToolbarVisible = true;
		shouldAutoEnterProjectDrawMode = false;
		drawingInspectorTab = 'style';
	}

	// ── Derived ──────────────────────────────────────────────────────────────
	$effect(() => { if (path) noMoreFiles = false; });

	// 🔍 SEARCH: "preview error auto-close" - snackbar + revert for all errors except flsup (which has inline UI)
	// CRITICAL for next agent: kind/error are reactive; effect fires on any error change
	$effect(() => {
		if (!error || kind === 'flsup') return;
		const name = path?.split(/[\\/]/).pop() ?? '';
		showSnackbar({ message: name ? `${name}: ${error}` : error, kind: 'error', actionLabel: uiMessage("ui.copy.open_externally" /* Open Externally */, "Open Externally"), onAction: openExternally, timeoutMs: 8000 });
		p3Actions.closePreview();
	});

	$effect(() => {
		if (!canDrawOnPreview(kind, url, projectBaseImagePath)) exitDrawMode();
	});

	$effect(() => {
		const shouldEnable = drawMode && canDrawOnPreview(kind, url, projectBaseImagePath);
		if (drawingCtl.isEnabled !== shouldEnable) {
			drawingCtl.setEnabled(shouldEnable);
		}
	});

	$effect(() => {
		if (!s || typeof s.isUserRulesOff !== 'boolean') return;
		drawingCtl.setUserRulesOff(s.isUserRulesOff, false);
	});

	$effect(() => {
		drawingCtl.setUserRulesOffChangeListener((isUserRulesOff) => {
			previewSettings.update((curr) => (
				curr.isUserRulesOff === isUserRulesOff
					? curr
					: { ...curr, isUserRulesOff }
			));
		});
		return () => {
			drawingCtl.setUserRulesOffChangeListener(null);
		};
	});

	$effect(() => {
		if (drawingPrefsLoaded || drawingPrefsLoadInFlight) return;
		void ensureDrawingPrefsLoaded();
	});

	// 🔍 SEARCH: "preview edit mode gate" - enforces one active edit mode among crop/resize/straighten/draw
	// Intent: Prevent pointer/keyboard conflicts by keeping edit tools mutually exclusive.
	$effect(() => {
		if (!drawMode) return;
		if (cropMode) {
			if (cropAutoCloseTimer) { clearTimeout(cropAutoCloseTimer); cropAutoCloseTimer = null; }
			suspendAutoFit = false;
			cropViewSnapshot = null;
			cropMode = false;
			cropApplied = false;
		}
		if (showResize) showResize = false;
		if (tfmCtl.straightenOpen) tfmCtl.straightenOpen = false;
		if (showCtxMenu) showCtxMenu = false;
	});

	$effect(() => {
		if (navPinned && !canUseNavigator) navPinned = false;
	});
	let _lastDrawingContextSyncSig = '';

	// Keep drawing image context in sync whenever preview image dimensions are available.
	// This allows rulers visibility/toggle logic to work even before draw mode is entered.
	$effect(() => {
		const drawingContextPath = getDrawingContextPath(path, projectBaseImagePath);
		if (drawingContextPath && zoomCtl.natW > 0) {
			const sig = `${drawingContextPath}|${zoomCtl.natW}|${zoomCtl.natH}`;
			if (sig === _lastDrawingContextSyncSig) return;
			_lastDrawingContextSyncSig = sig;
			drawingCtl.setImageContext(drawingContextPath, zoomCtl.natW, zoomCtl.natH);
		}
	});

	$effect(() => {
		const el = imgEl;
		if (!el) return;
		const handleLoad = (e: Event) => onImageLoad(e);
		el.addEventListener('load', handleLoad);
		if (el.complete && el.naturalWidth > 0) {
			onImageLoad();
		}
		return () => {
			el.removeEventListener('load', handleLoad);
		};
	});

	let projectDirty = $derived.by(() => {
		if (!savedDrawingDocument) return false;
		return hasUnsavedDrawingProjectChanges(drawingCtl.serializeDocumentSnapshot(), savedDrawingDocument);
	});
	const imageEditPending = $derived(cropMode || projectDirty || tfmCtl.hasPendingChanges || tfmCtl.saveStatus === 'saving');
	const canTrashImage = $derived(!!path && isAbsolutePath(path) && kindOf(path) === 'image' && !imageEditPending);

	$effect(() => {
		if (!shouldAutoEnterProjectDrawMode) return;
		if (kind !== 'flsup') return;
		if (!pendingDrawingDocument) return;
		if (!canDrawOnPreview(kind, url, projectBaseImagePath)) return;
		if (zoomCtl.natW <= 0 || zoomCtl.natH <= 0) return;
		if (drawMode) {
			shouldAutoEnterProjectDrawMode = false;
			return;
		}

		shouldAutoEnterProjectDrawMode = false;
		void setDrawModeEnabled(true);
	});

	let canUseNavigator = $derived.by(() => {
		const el = imgContainerEl;
		return zoomCtl.natW > 0 && zoomCtl.natH > 0 && (
			zoomCtl.natW * zoomCtl.zoom > (el?.clientWidth  ?? 0) + 2 ||
			zoomCtl.natH * zoomCtl.zoom > (el?.clientHeight ?? 0) + 2
		);
	});

	let workspaceRulersVisible = $derived(
		drawingCtl.isShowRules && usesImageWorkspaceSurface(kind, projectBaseImagePath)
	);

	let hasDrawingOverlayContent = $derived(
		drawingCtl.renderItems.length > 0 || !!drawingCtl.draftItem || drawingCtl.isTextEditing || drawingCtl.hasBitmapEdits
	);
	// 🔍 SEARCH: "inspector tab visibility" | "selection state" - show Structure tab only when there is structure content
	// CRITICAL for next agent:
	// 1) Structure tab is available only with at least one object or multiple layers.
	// 2) Style tab stays default/fallback whenever Structure is unavailable.
	// 3) do-not-break rule: keep this gate in sync with style-popup structure button rendering.
	let canShowStructureInspectorTab = $derived(
		drawingCtl.items.length > 0 || drawingCtl.layers.length > 1
	);

	$effect(() => {
		if (drawingInspectorTab !== 'structure') return;
		if (canShowStructureInspectorTab) return;
		drawingInspectorTab = 'style';
	});

	// ── llog: container top-right corner coordinate ─────────────────────────
	let _lastContainerRectSig = '';
	let _containerRectRaf = 0;
	$effect(() => {
		const w = Math.round(zoomCtl.natW * zoomCtl.zoom);
		const h = Math.round(zoomCtl.natH * zoomCtl.zoom);
		// 🔍 SEARCH: "container rect guard" - skip zero-size and debounce via rAF
		if (w === 0 && h === 0) return;
		const sig = `${w}|${h}|${zoomCtl.natW}|${zoomCtl.natH}|${zoomCtl.zoom.toFixed(4)}|${cropMode}`;
		if (sig === _lastContainerRectSig) return;
		cancelAnimationFrame(_containerRectRaf);
		_containerRectRaf = requestAnimationFrame(() => {
			_lastContainerRectSig = sig;
		});
	});

	// ── Reactive: reload when path or settings change ────────────────────────
	let shouldReload = $derived(path && s);
	// Storm guard — one load per consecutive distinct path. Crash fc53fc32: this
	// effect re-entered loadPreview for the SAME path ~1/ms until Svelte threw
	// effect_update_depth_exceeded (>1000 sync flush iterations). Explicit reloads
	// (reloadAsync / reloadImageFast) bypass the effect and are unaffected.
	let _lastEffectLoadedPath: string | null = null;
	let _lastEffectFromDocuments = false;
	$effect(() => {
		if (!shouldReload) return;
		if (newCanvasDraft && path === newCanvasDraft.virtualPath) {
			if (path === _lastEffectLoadedPath) return;
			_lastEffectLoadedPath = path;
			loadPreview(path, s);
			return;
		}
		if (skipReloadAfterCropClose) {
			skipReloadAfterCropClose = false;
			return;
		}
		if (suppressReactiveReloadUntil > 0 && Date.now() < suppressReactiveReloadUntil) {
			return;
		}
		if (cropApplyInFlight) {
			return;
		}
		if (skipNextReactiveReload) {
			skipNextReactiveReload = false;
			return;
		}
		if (path === _lastEffectLoadedPath && fromDocuments === _lastEffectFromDocuments) return;
		_lastEffectLoadedPath = path;
		_lastEffectFromDocuments = fromDocuments;
		loadPreview(path, s);
	});

	// ── PDF: apply saved/default zoom when the previewed file changes ────────
	$effect(() => { if (kind === 'pdf') pdfZoom.onPathChange(path ?? null); });

	// ── PDF: resolved url with zoom hash ────────────────────────────────────
	const pdfSrcUrl = $derived(
		url && kind === 'pdf' ? `${url}#zoom=${pdfZoom.hash}` : url
	);

	// ── Flush transforms on component destroy (window/tab close, panel teardown) ──
	onDestroy(() => {
		const cur = path ?? null;
		if (cur) tfmCtl.flushOnExit(cur);
		if (cropJobUnlisten) {
			cropJobUnlisten();
			cropJobUnlisten = null;
		}
	});

	// ── Path change: flush pending transforms then reset controllers ─────────
	let _prevPath: string | null = null;
	$effect(() => {
		if (path !== _prevPath) {
			const oldPath = _prevPath;
			if (oldPath !== null) tfmCtl.flushOnExit(oldPath);
			// Cancel any in-flight crop job — user navigated away
			if (cropJobUnlisten) {
				cropJobUnlisten();
				cropJobUnlisten = null;
			}
			if (activeCropJobId) {
				activeCropJobId = null;
			}
			if (cropApplyInFlight) {
				cropApplyInFlight = false;
				suspendAutoFit = false;
				cropViewSnapshot = null;
				activeCropWorkflowId = null;
			}
			if (oldPath && newCanvasDraft?.virtualPath === oldPath) {
				newCanvasDraft = null;
			}
			// Best-effort backup unsaved drawing before clearing
			exitDrawMode();
			drawingCtl.clear();
			pendingDrawingDocument = null;
			pendingDrawingDocumentLoaded = false;
			savedDrawingDocument = null;
			drawingProjectSavePath = null;
			projectBaseImagePath = null;
			projectMissingBaseImagePath = null;
			projectLoadError = null;
			drawingImageUndoInfo = null;
			drawingImageRedoInfo = null;
			tfmCtl.resetForNewPath();
			zoomCtl.resetForNewPath(path ?? null);
			_prevPath = path ?? null;
		}
	});

	// ── Keyboard handler ─────────────────────────────────────────────────────
	// 🔍 SEARCH: "p3 preview key trace" - draw-mode arrow/nudge dispatch diagnostics
	// CRITICAL for next agent: temporary trace to verify whether window keydown reaches shortcut handler and fallback nudge path.
	const PREVIEW_NUDGE_TRACE_ID = 'NUD1';
	function logPreviewKey(event: string, note: string): void {
		llog('P3K', event, `mode=${editMode}`, `T:${PREVIEW_NUDGE_TRACE_ID} ${note}`);
	}

	function navigatePreviewSibling(direction: 1 | -1) {
		if (kind === 'image' && imageNeighbors && !(direction === -1 ? imageNeighbors.previous : imageNeighbors.next)) return;
		void guardUnsavedPreviewExit(() => p3Actions.previewSibling(direction), direction === -1 ? 'navigate-prev' : 'navigate-next');
	}

	// 🔍 SEARCH: "space toggle control guard" - interactive controls keep their native
	// Space activation (buttons, checkboxes, links); only the bare preview surface toggles full screen.
	function spaceToggleGuardTarget(target: EventTarget | null): boolean {
		const el = target as HTMLElement | null;
		return !!el?.closest?.('button, [role="button"], [role="checkbox"], a[href], label, input, textarea, select, [contenteditable="true"]');
	}

	function handlePreviewKeydown(e: KeyboardEvent) {
		if (suspended || converter.menu || converter.view === 'popup') return;
		const t = e.target as HTMLElement | null;
		if (t?.closest?.('[data-quick-view]')) return;
		if ((e.key === 'ArrowUp' || e.key === 'ArrowDown') && t?.closest?.('[data-folder-tree]')) return;
		const isEditable = !!t && (
			t.tagName === 'INPUT' ||
			t.tagName === 'TEXTAREA' ||
			t.tagName === 'SELECT' ||
			t.isContentEditable
		);
		if (isEditable) {
			if (editMode === 'draw' && (e.key === 'ArrowLeft' || e.key === 'ArrowRight' || e.key === 'ArrowUp' || e.key === 'ArrowDown')) {
				logPreviewKey('ED', `key=${e.key} target=${t?.tagName ?? 'unknown'} selected=${drawingCtl.selectedItemIds.length} isDrawing=${drawingCtl.isDrawing ? 1 : 0}`);
			}
			if (editMode === 'draw' && handleDrawingShortcut(e, drawingCtl)) return;
			// 🔍 SEARCH: "full mode escape in editor" - CodeMirror's cm-content is contentEditable, so
			// Esc with the caret inside the code editor returns here before the full-mode check below.
			// Layer-first rule: exit preview full mode first, unless an inner layer already consumed the key.
			if (e.key === 'Escape' && !e.defaultPrevented && previewFullMode) {
				e.preventDefault();
				previewFullMode = false;
				return;
			}
			// 🔍 SEARCH: "cm escape close preview" - Esc with the caret inside THIS preview's
			// CodeMirror closes the preview. Layer-first rule: CM's keymap (code-editor.svelte)
			// consumes Esc first to close the find widget / autocomplete (defaultPrevented),
			// so only the fall-through Esc lands here — same guardUnsavedPreviewExit close as
			// the non-editable path below.
			if (
				e.key === 'Escape' &&
				!e.defaultPrevented &&
				!previewFullMode &&
				previewRootEl?.contains(t) &&
				!!t?.closest('.cm-editor')
			) {
				e.preventDefault();
				closeCurrentPreview();
				return;
			}
			// TXT zoom with the caret inside THIS preview's editor: consume the key,
			// or the WebView applies its app-wide zoom instead. Editables elsewhere
			// (dialogs, other panels) are left untouched.
			if (previewRootEl?.contains(t) && txtZoomHotkey(e)) {
				e.preventDefault();
				docStepZoom(e.key === '-' ? -1 : 1);
				return;
			}
			// Ctrl+F fallback inside THIS preview's editable (e.g., non-Latin keyboard layout where
			// CodeMirror's key-based Mod-f doesn't match e.code === 'KeyF').
			if (!e.defaultPrevented && previewRootEl?.contains(t) && txtFindHotkey(e) && openFileFind()) {
				e.preventDefault();
				return;
			}
			return;
		}

		// Text/code/md preview Ctrl+F when focus is in P3 preview (toolbar, root, RenderedPreview,
		// or panel-active P3) rather than inside CodeMirror's contentEditable.
		if (
			!e.defaultPrevented &&
			txtFindHotkey(e) &&
			(previewRootEl?.contains(t) || $currentPanelFocus === 'P3') &&
			openFileFind()
		) {
			e.preventDefault();
			return;
		}

		// Reading navigation stays in this document, including after status-bar actions.
		if (
			(kind === 'docx' || kind === 'officeDoc') &&
			officeStatus?.layout === 'preview' &&
			previewRootEl?.contains(t) &&
			ownsZoom(previewRootEl) &&
			officeStatus.navigateKey(e)
		) return;

		if (e.key === 'Alt') {
			e.preventDefault();
			return;
		}

		// 🔍 SEARCH: "space toggles full screen" - bare Space toggles preview full screen,
		// same as the toolbar's Full Screen icon (Esc keeps its layered-exit role).
		// CRITICAL for next agent:
		// 1) Editable targets returned above, so the caret inside CodeMirror keeps typing
		//    spaces — full screen toggles only with focus on the preview surface itself.
		// 2) Buttons/checkboxes/links keep their native Space activation.
		// 3) Image kinds fall through to the space-pan arm below; tap-vs-hold is decided
		//    on keyup (handlePreviewKeyup) so hold+drag keeps panning.
		if (
			e.code === 'Space' &&
			!e.ctrlKey &&
			!e.metaKey &&
			!e.altKey &&
			!e.shiftKey &&
			!e.repeat &&
			path &&
			(previewRootEl?.contains(t) ||
				(t === document.body && $currentPanelFocus === 'P3' && ownsZoom(previewRootEl))) &&
			!spaceToggleGuardTarget(t)
		) {
			if (kind === 'pdf') {
				e.preventDefault();
				togglePdfFullMode();
				return;
			}
			if (kind === 'text' || kind === 'docx' || kind === 'officeDoc') {
				e.preventDefault();
				previewFullMode = !previewFullMode;
				return;
			}
		}

		if (
			e.code === 'Space' &&
			!e.ctrlKey &&
			!e.metaKey &&
			!e.altKey &&
			canShowImageViewport(kind, url, projectBaseImagePath)
		) {
			isSpacePanHeld = true;
			if (!e.repeat) spacePanUsed = false;
			e.preventDefault();
			return;
		}

		// 🔍 SEARCH: "hand tool shortcut" | "persistent hand pan" - bare H toggles viewport hand mode before draw shortcuts run
		// CRITICAL for next agent:
		// 1) Intercept before draw-mode shortcuts so H never leaks into tool-local bindings.
		// 2) Limit this to bare H with no modifiers.
		// 3) do-not-break rule: only image-viewport previews can enter this mode.
		if (
			(e.key === 'h' || e.key === 'H') &&
			!e.ctrlKey &&
			!e.metaKey &&
			!e.altKey &&
			canShowImageViewport(kind, url, projectBaseImagePath)
		) {
			isHandToolPinned = !isHandToolPinned;
			e.preventDefault();
			return;
		}

		const ctrlOrMeta = e.ctrlKey || e.metaKey;
		// 🔍 SEARCH: "z click zoom arm" - hold Z to arm click-based zoom while preserving plain Z fit on key release
		// CRITICAL: 1) Z key alone must still fit to screen on release. 2) Z+click / Alt+Z+click must consume the gesture and skip the plain Z action.
		if (!ctrlOrMeta && (e.key === 'z' || e.key === 'Z') && canShowImageViewport(kind, url, projectBaseImagePath)) {
			zClickZoomArmed = true;
			zClickZoomUsed = false;
			e.preventDefault();
			return;
		}
		if (ctrlOrMeta && (e.key === 'z' || e.key === 'Z')) {
			if (cropUndoInfo) {
				e.preventDefault();
				void undoCrop();
				return;
			}
			if (drawingImageUndoInfo) {
				e.preventDefault();
				void undoSavedDrawingImage();
				return;
			}
		}
		if (ctrlOrMeta && (e.key === 'y' || (e.shiftKey && (e.key === 'z' || e.key === 'Z')))) {
			if (cropRedoRect) {
				e.preventDefault();
				void redoCrop();
				return;
			}
			if (drawingImageRedoInfo) {
				e.preventDefault();
				void redoSavedDrawingImage();
				return;
			}
		}

		// 🔍 SEARCH: "step zoom hotkeys" - Shift+Plus / Shift+Minus jump through preset zoom levels
		// CRITICAL: 1) Step zoom must stay separate from Ctrl/Cmd fine zoom. 2) Support shifted minus underscore key variants.
		if (!ctrlOrMeta && e.shiftKey && (e.key === '+' || e.key === '=')) {
			e.preventDefault();
			zoomCtl.stepZoom(1);
			return;
		}
		if (!ctrlOrMeta && e.shiftKey && (e.key === '-' || e.key === '_')) {
			e.preventDefault();
			zoomCtl.stepZoom(-1);
			return;
		}

		// 🔍 SEARCH: "txt preview zoom hotkeys" - TXT previews: Ctrl/Cmd + / − steps the
		// document zoom ±10% instead of falling into the image fine zoom below. Only
		// the owning (last-interacted) text preview reacts — see ownsTxtZoom above.
		if (txtZoomHotkey(e)) {
			e.preventDefault();
			docStepZoom(e.key === '-' ? -1 : 1);
			return;
		}

		// 🔍 SEARCH: "keyboard zoom step" - keyboard zoom shortcuts use fine-grain increments across preview modes
		// CRITICAL: 1) Ctrl/Cmd +/- must stay independent from wheel zoom step. 2) Keep keyboard zoom working in draw mode too.
		// Ctrl+Plus / Ctrl+Minus zoom — works in ALL modes including draw
		// ownsZoom: only the last-interacted preview reacts (shared module scope) —
		// stops panel + floating preview from both zooming on one keypress.
		if (ctrlOrMeta && (e.key === '+' || e.key === '=' || e.key === '-') && ownsZoom(previewRootEl)) {
			e.preventDefault();
			const dir = (e.key === '+' || e.key === '=') ? 1 : -1;
			zoomCtl.setZoom(zoomCtl.zoom + dir * 0.02);
			return;
		}
		// Ctrl+0 = reset to fit
		if (ctrlOrMeta && e.key === '0') {
			e.preventDefault();
			zoomCtl.fitToScreen();
			return;
		}

		// Preview rulers toggle (Ctrl/Cmd+R)
		if (
			ctrlOrMeta &&
			!e.altKey &&
			!e.shiftKey &&
			(e.key === 'r' || e.key === 'R') &&
			canDrawOnPreview(kind, url, projectBaseImagePath)
		) {
			e.preventDefault();
			drawingCtl.toggleRulers();
			return;
		}

		// Toggle guide visibility only (Ctrl/Cmd+;) — keeps guides, hide/show overlay
		if (
			ctrlOrMeta &&
			!e.altKey &&
			!e.shiftKey &&
			(e.code === 'Semicolon' || e.key === ';') &&
			canDrawOnPreview(kind, url, projectBaseImagePath) &&
			drawingCtl.guides.length > 0
		) {
			e.preventDefault();
			drawingCtl.toggleGuidesVisibility();
			return;
		}

		// Draw-mode grid toggle (Ctrl/Cmd+')
		if (editMode === 'draw' && ctrlOrMeta && !e.altKey && !e.shiftKey) {
			if (e.key === "'") {
				e.preventDefault();
				drawingCtl.toggleGrid();
				return;
			}
		}

		if (editMode === 'draw') {
			const isArrowKey = e.key === 'ArrowLeft' || e.key === 'ArrowRight' || e.key === 'ArrowUp' || e.key === 'ArrowDown';
			if (isArrowKey) {
				logPreviewKey('KD', `key=${e.key} selected=${drawingCtl.selectedItemIds.length} areaSel=${drawingCtl.selectionAreaSelected ? 1 : 0} isDrawing=${drawingCtl.isDrawing ? 1 : 0} textEdit=${drawingCtl.isTextEditing ? 1 : 0}`);
			}
			if (handleDrawingShortcut(e, drawingCtl)) {
				if (isArrowKey) logPreviewKey('KS', `key=${e.key} via=shortcuts handled=1`);
				return;
			}
		}
		if (editMode === 'draw') {
			const isArrowKey = e.key === 'ArrowLeft' || e.key === 'ArrowRight' || e.key === 'ArrowUp' || e.key === 'ArrowDown';
			// 🔍 SEARCH: "selection state" | "popup close guard" - draw-mode arrows must nudge selection before preview navigation/close guards.
			// CRITICAL for next agent:
			// 1) In draw mode, Arrow keys first resolve through selection state nudge path.
			// 2) Preview sibling navigation is allowed only when there is no active drawing selection target.
			// 3) Do-not-break rule: if nudge succeeds, consume the key event and never leak to preview navigation.
			if (
				isArrowKey &&
				!e.altKey &&
				!e.ctrlKey &&
				!e.metaKey &&
				!drawingCtl.isDrawing &&
				!drawingCtl.isTextEditing
			) {
				const nudgePx = e.shiftKey ? 10 : 1;
				const didNudge =
					e.key === 'ArrowLeft'
						? drawingCtl.nudgeSelectedByPixels(-nudgePx, 0)
						: e.key === 'ArrowRight'
							? drawingCtl.nudgeSelectedByPixels(nudgePx, 0)
							: e.key === 'ArrowUp'
								? drawingCtl.nudgeSelectedByPixels(0, -nudgePx)
								: drawingCtl.nudgeSelectedByPixels(0, nudgePx);
				if (didNudge) {
					logPreviewKey('KN', `key=${e.key} via=fallback handled=1 step=${nudgePx}`);
					e.preventDefault();
					e.stopPropagation();
					return;
				} else {
					logPreviewKey('KB', `key=${e.key} via=fallback handled=0 selected=${drawingCtl.selectedItemIds.length} locked=${drawingCtl.isPositionLocked ? 1 : 0}`);
				}
			}
			if (
				isArrowKey &&
				!e.altKey &&
				drawingCtl.selectedItemIds.length === 0 &&
				!drawingCtl.selectionAreaSelected &&
				!drawingCtl.selectionArea &&
				drawingCtl.selectedGuideIndex === null &&
				!drawingCtl.isDrawing &&
				!drawingCtl.isTextEditing
			) {
				e.preventDefault();
				if (e.key === 'ArrowLeft' || e.key === 'ArrowUp') {
					navigatePreviewSibling(-1);
				} else {
					navigatePreviewSibling(1);
				}
				return;
			}
			if (e.key === 'Escape') {
				e.preventDefault();
				closeCurrentPreview();
			}
			return;
		}

		// 🔍 SEARCH: "preview key consumed guard" | "pdf arrow ownership"
		// CRITICAL for next agent:
		// 1) Inner viewers/overlays (especially PDF annotation overlay) may already handle Arrow keys and call preventDefault.
		// 2) Outer preview must respect consumed events so Arrow nudge never leaks into P2 sibling navigation.
		// 3) do-not-break rule: in PDF preview, plain Arrow keys are owned by the PDF surface (annotation nudge / page navigation), not file switching.
		if (e.defaultPrevented) {
			if (e.key === 'ArrowLeft' || e.key === 'ArrowRight' || e.key === 'ArrowUp' || e.key === 'ArrowDown') {
				logPreviewKey('KC', `key=${e.key} reason=defaultPrevented`);
			}
			return;
		}

		const isPlainArrowKey =
			(e.key === 'ArrowLeft' || e.key === 'ArrowRight' || e.key === 'ArrowUp' || e.key === 'ArrowDown') &&
			!e.altKey &&
			!e.ctrlKey &&
			!e.metaKey;
		if (kind === 'pdf' && isPlainArrowKey) {
			logPreviewKey('KP', `key=${e.key} reason=pdf-owns-arrows viewer=${$p3PdfViewer}`);
			return;
		}

		if (e.key === 'Escape') {
			// 🔍 SEARCH: "image full mode escape" - first Esc exits full screen, second closes preview
			// (editable-target case — caret inside CodeMirror — handled earlier in the isEditable branch)
			if (previewFullMode) {
				e.preventDefault();
				previewFullMode = false;
				return;
			}
			// 🔍 SEARCH: "pdf v2 full mode escape" - first Esc exits PDF full mode, second closes preview
			// CRITICAL for next agent: same layer-first rule as previewFullMode above; must run before the
			// closePreview fallthrough or Esc inside PDF full mode closes the whole doc.
			if ($pdfFullModeStore.visible && kind === 'pdf') {
				e.preventDefault();
				closePdfFullMode();
				return;
			}
			if (cropMode) {
				e.preventDefault();
				if (cropAutoCloseTimer) { clearTimeout(cropAutoCloseTimer); cropAutoCloseTimer = null; }
				suspendAutoFit = false;
				cropViewSnapshot = null;
				cropMode = false;
				cropApplied = false;
				return;
			}
			if (tfmCtl.straightenOpen) {
				// Esc inside straighten ruler → close + save
				e.preventDefault();
				tfmCtl.straightenOpen = false;
				tfmCtl.commitSave();
				return;
			}
			e.preventDefault();
			closeCurrentPreview();
		} else if ((e.key === 'm' || e.key === 'M') && usesImageWorkspaceSurface(kind, projectBaseImagePath) && canUseNavigator) {
			e.preventDefault();
			navPinned = !navPinned;
		} else if (e.key === 'ArrowLeft' && e.altKey) {
			e.preventDefault();
			zoomCtl.zoomBack();
		} else if (e.key === 'ArrowRight' && e.altKey) {
			e.preventDefault();
			zoomCtl.zoomForward();
		} else if (e.key === 'ArrowLeft' && !tfmCtl.straightenOpen) {
			e.preventDefault();
			navigatePreviewSibling(-1);
		} else if (e.key === 'ArrowRight' && !tfmCtl.straightenOpen) {
			e.preventDefault();
			navigatePreviewSibling(1);
		} else if (e.key === 'ArrowDown' && !e.altKey) {
			e.preventDefault();
			navigatePreviewSibling(1);
		} else if (e.key === 'ArrowUp' && !e.altKey) {
			e.preventDefault();
			navigatePreviewSibling(-1);
		} else if (e.key === 'Home') {
			e.preventDefault();
			void guardUnsavedPreviewExit(() => p3Actions.previewFirst(), 'navigate-first');
		} else if (e.key === 'End') {
			e.preventDefault();
			void guardUnsavedPreviewExit(() => p3Actions.previewLast(), 'navigate-last');
		} else if (e.key === '1' && e.ctrlKey) {
			e.preventDefault();
			zoomCtl.fitToScreen();
		} else if (e.key === 'Delete' && !cropMode && !e.shiftKey && !e.ctrlKey && !e.metaKey && !e.altKey &&
			(previewRootEl?.contains(t) || (t === document.body && $currentPanelFocus === 'P3' && ownsZoom(previewRootEl)))) {
			e.preventDefault();
			if (!e.repeat) void deleteCurrentImage();
		} else if ((e.key === 'd' || e.key === 'D') && !e.ctrlKey && !e.metaKey && !e.altKey && canDrawOnPreview(kind, url, projectBaseImagePath)) {
			e.preventDefault();
			if (drawMode) {
				drawToolbarVisible = true;
			} else {
				void setDrawModeEnabled(true);
			}
		} else if ((e.key === 'g' || e.key === 'G') && !e.ctrlKey && !e.metaKey && !e.altKey && canDrawOnPreview(kind, url, projectBaseImagePath)) {
			e.preventDefault();
			drawingCtl.toggleGrid();
		} else if ((e.key === 'c' || e.key === 'C') && !e.ctrlKey && !e.metaKey && !e.altKey && isImageTransformable(kind)) {
			e.preventDefault();
			toggleCropModeFromShortcut();
		} else if (e.key === 'r' && !e.ctrlKey && !e.shiftKey && !cropMode && isImageTransformable(kind)) {
			e.preventDefault();
			tfmCtl.rotateRight();
		} else if ((e.key === 's' || e.key === 'S') && !e.ctrlKey && !e.metaKey && !e.altKey && !cropMode && isImageTransformable(kind)) {
			e.preventDefault();
			showResize = !showResize;
		} else if ((e.key === 'z' || e.key === 'Z') && !e.ctrlKey && !e.metaKey && !e.altKey) {
			e.preventDefault();
			zoomCtl.fitToScreen();
		} else if ((e.key === 'l' || e.key === 'L') && !e.ctrlKey && !cropMode && isImageTransformable(kind)) {
			e.preventDefault();
			tfmCtl.rotateLeft();
		} else if (e.key === 'R' && e.shiftKey && !e.ctrlKey && !cropMode && isImageTransformable(kind)) {
			e.preventDefault();
			tfmCtl.rotate180();
		}
	}

	function handlePreviewKeyup(e: KeyboardEvent) {
		if (e.key === 'z' || e.key === 'Z') {
			const shouldFitToScreen = zClickZoomArmed && !zClickZoomUsed && !e.altKey && !e.ctrlKey && !e.metaKey;
			zClickZoomArmed = false;
			zClickZoomUsed = false;
			if (shouldFitToScreen) {
				e.preventDefault();
				zoomCtl.fitToScreen();
			}
			return;
		}
		if (e.code !== 'Space') return;
		const wasPanHold = isSpacePanHeld;
		isSpacePanHeld = false;
		// 🔍 SEARCH: "space tap toggles full screen" - image previews: hold Space+drag pans
		// (spacePanUsed set in beginViewportPan), a bare tap toggles full screen like the
		// toolbar icon. CRITICAL for next agent: containment on the keyup target keeps other
		// mounted P3-preview instances from toggling on the same keyup.
		const tapToggles =
			wasPanHold &&
			!spacePanUsed &&
			!e.ctrlKey &&
			!e.metaKey &&
			!e.altKey &&
			!e.shiftKey &&
			previewRootEl?.contains(e.target as Node | null) &&
			!spaceToggleGuardTarget(e.target) &&
			canShowImageViewport(kind, url, projectBaseImagePath);
		spacePanUsed = false;
		if (tapToggles) {
			e.preventDefault();
			previewFullMode = !previewFullMode;
		}
	}

	// 🔍 SEARCH: "hand tool pan mode" | "space drag middle drag" - unify temporary and persistent canvas pan affordances in the preview surface
	// CRITICAL for next agent:
	// 1) Space stays temporary pan, while H toggles a persistent hand-pan mode.
	// 2) Middle mouse drag must pan immediately; middle double-click still fits to screen.
	// 3) do-not-break rule: wheel / pinch zoom behavior must stay unchanged.
	function isHandPanActive(): boolean {
		return isSpacePanHeld || isHandToolPinned;
	}

	function beginViewportPan(e: PointerEvent, speedMultiplier = 2): boolean {
		if (!imgContainerEl) return false;
		e.preventDefault();
		e.stopPropagation();
		isPanning = true;
		// Pan drag during a Space hold consumes the key: its keyup must not toggle full screen.
		if (isSpacePanHeld) spacePanUsed = true;
		panSpeedMultiplier = speedMultiplier;
		panPointerStartX = e.clientX;
		panPointerStartY = e.clientY;
		panStartX = imgContainerEl.scrollLeft;
		panStartY = imgContainerEl.scrollTop;
		imgContainerEl.setPointerCapture(e.pointerId);
		return true;
	}

	function handlePointerDown(e: PointerEvent) {
		// 🔍 SEARCH: "z click zoom apply" - armed Z-click converts left click into zoom in/out on the preview surface
		// CRITICAL: 1) Only left click should trigger Z-click zoom. 2) Alt modifier flips the direction to zoom out without breaking pan/draw handlers.
		if (e.button === 0 && zClickZoomArmed && canShowImageViewport(kind, url, projectBaseImagePath)) {
			e.preventDefault();
			e.stopPropagation();
			zClickZoomUsed = true;
			zoomCtl.setZoom(zoomCtl.zoom + ((e.altKey ? -1 : 1) * 0.02));
			return;
		}
		// 🔍 SEARCH: "middle double click fit" - double middle click resets preview zoom to fit-screen
		// CRITICAL: 1) Middle-button fit must work before draw-mode early return. 2) Do not change right-click pan or side-button history behavior.
		if (e.button === 1) {
			const now = performance.now();
			if (now - lastMiddleClickAt <= 320) {
				e.preventDefault();
				e.stopPropagation();
				lastMiddleClickAt = 0;
				isPanning = false;
				zoomCtl.fitToScreen();
				return;
			}
			lastMiddleClickAt = now;
			if (beginViewportPan(e)) return;
		}
		if (e.button === 0 && isHandPanActive()) {
			if (beginViewportPan(e)) return;
		}
		if (editMode === 'draw') return;
		if (e.button === 3) { e.preventDefault(); zoomCtl.zoomBack(); }
		else if (e.button === 4) { e.preventDefault(); zoomCtl.zoomForward(); }
		else if (e.button === 2 && imgContainerEl) {
			beginViewportPan(e);
		}
	}

	function handlePointerMove(e: PointerEvent) {
		if (!isPanning || !imgContainerEl) return;
		const dx = e.clientX - panPointerStartX;
		const dy = e.clientY - panPointerStartY;
		imgContainerEl.scrollLeft = panStartX - (dx * panSpeedMultiplier);
		imgContainerEl.scrollTop  = panStartY - (dy * panSpeedMultiplier);
	}

	function handlePointerUp(e: PointerEvent) {
		if ((e.button === 2 || e.button === 1 || e.button === 0) && isPanning) {
			isPanning = false;
			panSpeedMultiplier = 1;
			if (imgContainerEl) imgContainerEl.releasePointerCapture(e.pointerId);
			return;
		}
		if (editMode === 'draw') return;
	}

	function handleWheelZoom(e: WheelEvent) { zoomCtl.handleWheel(e); }

	// 🔍 SEARCH: "zoom readout double click" - double-clicking the zoom readout resets preview to fit-screen
	// CRITICAL: 1) Double-click fit must not interfere with zoom buttons/dropdown. 2) Keep action available in all preview modes.
	function handleZoomReadoutDoubleClick(e: MouseEvent) {
		e.preventDefault();
		e.stopPropagation();
		zoomCtl.fitToScreen();
	}

	// 🔍 SEARCH: "crop shortcut toggle" - unified crop toggle for keyboard/double-click
	// Intent: Keep crop activation behavior identical to toolbar click (C key + double-click).
	function toggleCropModeFromShortcut() {
		exitDrawMode();
		if (cropAutoCloseTimer) { clearTimeout(cropAutoCloseTimer); cropAutoCloseTimer = null; }
		suspendAutoFit = false;
		cropViewSnapshot = null;
		cropMode = !cropMode;
		cropApplied = false;
	}

	// 🔍 SEARCH: "double click crop" - removed per user request

	function handleNavigatorSingleClick(): void {
		if (!drawMode) return;
		stylePopupOpenSignal += 1;
	}

	function handleNavigatorDoubleClick(): void {
		if (drawMode) {
			stylePopupOpenSignal += 1;
		}
	}
	function handleObjectsPanelPosition(pos: { x: number; y: number; w: number; h: number }): void {
		void pos;
	}
	$effect(() => {
		if (!drawMode) return;
		if (!imgEl) return;
		const r = imgEl.getBoundingClientRect();
		if (r.width <= 0 || r.height <= 0) return;
		const c = imgContainerEl?.getBoundingClientRect();
		const popupWidth = 220;
		const ax = Math.max(6, (c?.right ?? r.right) - popupWidth - 8);
		const ay = Math.max(6, (c?.top ?? r.top) + 8);
		if (stylePopupInitialAnchorSet) return;
		stylePopupAnchorX = ax;
		stylePopupAnchorY = ay;
		stylePopupInitialAnchorSet = true;
	});

	// 🔍 SEARCH: "draw mode toggle" - central draw-mode entry/exit handler
	// Intent: Phase 2 keeps current image behavior while routing callers through document-aware checks.
	async function setDrawModeEnabled(next: boolean): Promise<void> {
		if (!next) {
			exitDrawMode();
			return;
		}
		if (drawMode || !canDrawOnPreview(kind, url, projectBaseImagePath)) return;

		drawMode = true;
		drawToolbarVisible = true;
		drawingInspectorTab = 'style';
		if (cropAutoCloseTimer) { clearTimeout(cropAutoCloseTimer); cropAutoCloseTimer = null; }
		suspendAutoFit = false;
		cropViewSnapshot = null;
		cropMode = false;
		cropApplied = false;
		showResize = false;
		showCtxMenu = false;
		tfmCtl.straightenOpen = false;
		// Restore persisted tool properties (colors, width, opacity, font size, toggles…)
		await ensureDrawingPrefsLoaded();
		// Set image context: loads per-image prefs (guides, gridSize) + auto-detects ruler mode
		const drawingContextPath = getDrawingContextPath(path, projectBaseImagePath);
		if (drawingContextPath && zoomCtl.natW > 0) {
			drawingCtl.setImageContext(drawingContextPath, zoomCtl.natW, zoomCtl.natH);
		}
		if (pendingDrawingDocument && !pendingDrawingDocumentLoaded) {
			drawingCtl.loadDocumentSnapshot(pendingDrawingDocument);
			pendingDrawingDocumentLoaded = true;
		}
		if (!savedDrawingDocument) {
			savedDrawingDocument = drawingCtl.serializeDocumentSnapshot();
		}
	}

	async function toggleDrawMode() {
		if (drawMode && !drawToolbarVisible) {
			drawToolbarVisible = true;
			return;
		}
		await setDrawModeEnabled(!drawMode);
	}

	async function saveCurrentDrawingProject(): Promise<boolean> {
		if (!canDrawOnPreview(kind, url, projectBaseImagePath)) return false;
		const drawingContextPath = getDrawingContextPath(path, projectBaseImagePath);
		const draftDefaultName = newCanvasDraft?.fileName ?? 'Untitled.flsup';
		const isVirtualDraft = isVirtualDraftPath(path);
		if (!drawingContextPath && !isVirtualDraft) return false;

		const existingProjectPath = (path && isFilesUpProjectPath(path) && !isVirtualDraftPath(path) ? path : drawingProjectSavePath) ?? null;
		let dest = existingProjectPath;
		if (!dest) {
			dest = await invoke<string | null>('pick_save_path', {
				defaultName: isVirtualDraft ? draftDefaultName : getDefaultFilesUpProjectName(drawingContextPath)
			}).catch(() => null);
		}
		if (!dest) return false;
		const resolvedDrawingContextPath = drawingContextPath ?? dest;

		const project = drawingCtl.serializeDocument();
		if (project.baseContent?.kind === 'none') {
			const baseWidth = newCanvasDraft?.width ?? project.baseContent.width ?? drawingCtl.imageNatW;
			const baseHeight = newCanvasDraft?.height ?? project.baseContent.height ?? drawingCtl.imageNatH;
			project.baseContent.width = typeof baseWidth === 'number' && baseWidth > 0 ? baseWidth : undefined;
			project.baseContent.height = typeof baseHeight === 'number' && baseHeight > 0 ? baseHeight : undefined;
			project.baseContent.backgroundColor = newCanvasDraft?.backgroundColor ?? project.baseContent.backgroundColor;
			project.baseContent.colorMode = 'RGB';
			project.baseContent.bitDepth = 8;
			delete project.baseContent.sourcePath;
			delete project.baseContent.sourceName;
		} else if (project.baseContent) {
			project.baseContent.sourcePath = getDocumentBaseContentSavePath(dest, resolvedDrawingContextPath) ?? resolvedDrawingContextPath;
			project.baseContent.sourceName = project.baseContent.sourceName ?? resolvedDrawingContextPath.split(/[/\\]/).pop();
		} else {
			project.baseContent = {
				kind: 'image',
				sourcePath: getDocumentBaseContentSavePath(dest, resolvedDrawingContextPath) ?? resolvedDrawingContextPath,
				sourceName: resolvedDrawingContextPath.split(/[/\\]/).pop(),
				width: drawingCtl.imageNatW || undefined,
				height: drawingCtl.imageNatH || undefined
			};
		}

		drawingOriginal = await saveFilesUpDocument(dest, project, dest === existingProjectPath ? drawingOriginal : undefined);
		const currentSnapshot = documentToSnapshot(project);
		pendingDrawingDocument = currentSnapshot;
		pendingDrawingDocumentLoaded = true;
		savedDrawingDocument = currentSnapshot;
		drawingProjectSavePath = dest;
		projectMissingBaseImagePath = null;
		if (newCanvasDraft) {
			newCanvasDraft = {
				...newCanvasDraft,
				virtualPath: dest,
				fileName: dest.split(/[/\\]/).pop() ?? newCanvasDraft.fileName,
				snapshot: currentSnapshot
			};
		}

		// Backup after save
		const backupPath = getDrawingContextPath(dest, projectBaseImagePath);
		await saveTmpDrawingCopy(backupPath, project).catch(() => {});

		if (!existingProjectPath && typeof window !== 'undefined') {
			const lastSep = Math.max(dest.lastIndexOf('/'), dest.lastIndexOf('\\'));
			const parentPath = lastSep >= 0 ? dest.slice(0, lastSep) : '';
			const fileName = lastSep >= 0 ? dest.slice(lastSep + 1) : dest;
			if (parentPath && fileName) {
				suppressWatcherRefresh([parentPath, dest], 2500);
				window.dispatchEvent(new CustomEvent('filesup:item-created', {
					detail: {
						path: dest,
						name: fileName,
						kind: 'file',
						parentPath,
						source: 'drawing-project-save'
					}
				}));
			}
		}

		showMessageToast({
			message: existingProjectPath ? uiMessage("ui.copy.drawing_project_updated" /* Drawing project updated */, "Drawing project updated") : uiMessage("ui.copy.drawing_project_saved" /* Drawing project saved */, "Drawing project saved")
		});
		if (isVirtualDraft && path && path !== dest) {
			p3Actions.openPreview(dest);
		}
		return true;
	}

	function dataUrlToBase64(dataUrl: string): string {
		return dataUrl.replace(/^data:[^;]+;base64,/, '');
	}

	async function loadImageElement(src: string): Promise<HTMLImageElement> {
		const img = new Image();
		img.crossOrigin = 'anonymous';
		await new Promise<void>((resolve, reject) => {
			img.onload = () => resolve();
			img.onerror = reject;
			img.src = src;
		});
		return img;
	}

	async function createDrawingRestoreBackup(sourcePath: string, suffix: string): Promise<string | null> {
		try {
			const sep = sourcePath.includes('\\') ? '\\' : '/';
			const driveMatch = sourcePath.match(/^([A-Za-z]:)/);
			const volumeRoot = driveMatch ? driveMatch[1] + sep : sep;
			const tmpDir = `${volumeRoot}.filesUp-tmp${sep}draw`;
			await invoke('create_directory', { path: tmpDir });
			const srcName = sourcePath.split(/[\\/]/).pop() ?? 'image';
			const backupPath = `${tmpDir}${sep}${srcName}.${suffix}-${Date.now()}.bak`;
			await invoke('copy_file', { source: sourcePath, destination: backupPath });
			return backupPath;
		} catch (err) {
			log.error(SCOPE, 'drawing.restore.backup', 'Failed to create drawing restore backup', {
				error: err,
				path: sourcePath,
				suffix
			});
			return null;
		}
	}

	async function saveDrawingIntoCurrentImage(destPath?: string, options?: { flattenBg?: boolean; saveEditableCopy?: boolean }): Promise<boolean> {
		const targetPath = destPath ?? path;
		if (!targetPath || !canOverwriteDrawingImage(kind, targetPath)) {
			showMessageToast({ message: uiMessage("ui.copy.supported_formats_jpg_png_webp_tiff_gif_pdf" /* Supported formats: JPG, PNG, WEBP, TIFF, GIF, PDF */, "Supported formats: JPG, PNG, WEBP, TIFF, GIF, PDF") });
			return false;
		}

		const normalizePath = (p: string) => p.toLowerCase().replace(/[\\/]+$/, '');
		const isSameTargetAsCurrentPath = !!path && normalizePath(targetPath) === normalizePath(path);
		const targetExistsBeforeSave = await invoke<boolean>('path_exists', { path: targetPath }).catch(() => false);
		const shouldEnableRestoreUndo = isSameTargetAsCurrentPath || targetExistsBeforeSave;
		const restoreBackupPath = shouldEnableRestoreUndo
			? await createDrawingRestoreBackup(targetPath, 'pre-draw')
			: null;

		const drawingSnapshot = drawingCtl.serializeDocumentSnapshot();
		if (!hasUnsavedDrawingProjectChanges(drawingSnapshot, savedDrawingDocument)) {
			showMessageToast({ message: uiMessage("ui.copy.no_drawing_changes_to_save" /* No drawing changes to save */, "No drawing changes to save") });
			return true;
		}

		try {
			const stagedUrl = await buildEnhanceSourceUrl();
			if (!stagedUrl) {
				showMessageToast({ message: uiMessage("ui.copy.could_not_prepare_the_image_for_saving" /* Could not prepare the image for saving */, "Could not prepare the image for saving") });
				return false;
			}

			const baseImage = await loadImageElement(stagedUrl);
			const canvas = document.createElement('canvas');
			canvas.width = baseImage.naturalWidth;
			canvas.height = baseImage.naturalHeight;
			const ctx = canvas.getContext('2d');
			if (!ctx) {
				showMessageToast({ message: uiMessage("ui.copy.could_not_create_image_export_canvas" /* Could not create image export canvas */, "Could not create image export canvas") });
				return false;
			}

			const ext = extOf(targetPath);
			const targetSupportsTransparency = ALPHA_EXTS.has(ext);

			// Flatten transparent background to white when saving to JPEG
			if (options?.flattenBg) {
				ctx.fillStyle = '#ffffff';
				ctx.fillRect(0, 0, canvas.width, canvas.height);
			}
			ctx.drawImage(baseImage, 0, 0);

			if (drawingCtl.hasBitmapEdits) {
				// 🔍 SEARCH: "selection state" | "history commit" - keep non-alpha erase output aligned with runtime preview
				// CRITICAL for next agent:
				// 1) Non-alpha targets must render erased pixels using current background color fallback.
				// 2) Preserve same op snapshot order used in preview/history paths.
				// 3) do-not-break rule: transparency support is determined by destination extension.
				applyBitmapEraseOpsToContext(ctx, canvas.width, canvas.height, drawingCtl.bitmapEraseOpsSnapshot, {
					supportsTransparency: targetSupportsTransparency,
					backgroundColor: drawingCtl.bitmapEraserFallbackColor
				});
			}

			const svgMarkup = buildDrawingSvgMarkup(drawingCtl.serializeDocument(), canvas.width, canvas.height);
			const svgBlob = new Blob([svgMarkup], { type: 'image/svg+xml;charset=utf-8' });
			const svgUrl = URL.createObjectURL(svgBlob);
			try {
				const overlayImage = await loadImageElement(svgUrl);
				ctx.drawImage(overlayImage, 0, 0);
			} finally {
				URL.revokeObjectURL(svgUrl);
			}

			// Canvas-native formats: encode directly via toDataURL
			// Non-native formats (tiff, gif, pdf): save as PNG then invoke Tauri resize_image / save_image_as_pdf
			if (CANVAS_NATIVE_EXTS.has(ext)) {
				const mimeType = ext === 'png' ? 'image/png' : ext === 'webp' ? 'image/webp' : 'image/jpeg';
				const dataUrl = mimeType === 'image/jpeg'
					? canvas.toDataURL(mimeType, 0.92)
					: canvas.toDataURL(mimeType);

			suppressWatcherRefresh([targetPath], 5000);
			await invoke('save_file_base64', {
				path: targetPath,
				base64Data: dataUrlToBase64(dataUrl)
			});
			} else {
				// Non-native: export canvas as PNG temp, then convert via Tauri
				const tmpDataUrl = canvas.toDataURL('image/png');
				const tmpPath = targetPath + '.tmp.png';
				await invoke('save_file_base64', { path: tmpPath, base64Data: dataUrlToBase64(tmpDataUrl) });
				try {
					suppressWatcherRefresh([targetPath], 5000);
					if (ext === 'pdf') {
						await invoke('save_image_as_pdf', {
							srcPath: tmpPath, destPath: targetPath,
							width: canvas.width, height: canvas.height,
							quality: 'high'
						});
					} else {
						await invoke('resize_image', {
							srcPath: tmpPath, destPath: targetPath,
							width: canvas.width, height: canvas.height,
							format: ext.toUpperCase().replace('JPEG', 'JPG').replace('TIF', 'TIFF'),
							quality: 'high'
						});
					}
				} finally {
					invoke('delete_file', { path: tmpPath }).catch(() => {});
				}
			}

			// Backup based on checkbox choice
			const preDoc = drawingCtl.serializeDocument();
			if (options?.saveEditableCopy) {
				// Save .flsup next to the image
				const filesupPath = targetPath + '.flsup';
				const backupPath = getDrawingContextPath(targetPath, projectBaseImagePath);
				if (preDoc.baseContent) {
					preDoc.baseContent.kind = preDoc.baseContent.kind === 'none' ? 'image' : preDoc.baseContent.kind;
					preDoc.baseContent.sourcePath = backupPath ?? targetPath;
					preDoc.baseContent.sourceName = preDoc.baseContent.sourceName ?? targetPath.split(/[\\/]/).pop();
				} else {
					preDoc.baseContent = {
						kind: 'image',
						sourcePath: backupPath ?? targetPath,
						sourceName: targetPath.split(/[\\/]/).pop() ?? 'image',
						width: drawingCtl.imageNatW || undefined,
						height: drawingCtl.imageNatH || undefined
					};
				}
				await saveFilesUpDocument(filesupPath, preDoc).catch(() => {});
			} else {
				// Save to tmp folder (default)
				const backupPath = getDrawingContextPath(targetPath, projectBaseImagePath);
				await saveTmpDrawingCopy(backupPath, preDoc).catch(() => {});
			}

			drawingImageUndoInfo = shouldEnableRestoreUndo && restoreBackupPath
				? { originalPath: targetPath, backupPath: restoreBackupPath }
				: null;
			drawingImageRedoInfo = null;
			if (drawingImageUndoInfo) {
				setPersistedDrawingUndoPath(drawingImageUndoInfo.originalPath, drawingImageUndoInfo.backupPath);
			} else {
				clearPersistedDrawingUndoPath(targetPath);
			}

			tfmCtl.resetForNewPath();
			drawingCtl.clear();
			pendingDrawingDocument = null;
			pendingDrawingDocumentLoaded = false;
			if (!isSameTargetAsCurrentPath) {
				savedDrawingDocument = null;
				exitDrawMode();
				p3Actions.openPreview(targetPath);
			} else {
				savedDrawingDocument = drawingCtl.serializeDocumentSnapshot();
				reload();
			}
			return true;
		} catch (err) {
			showMessageToast({ message: uiMessage("ui.copy.could_not_save_drawing_into_the_image" /* Could not save drawing into the image */, "Could not save drawing into the image") });
			log.error(SCOPE, 'drawing.saveImage', 'Failed to save drawing into current image', {
				error: err,
				path: targetPath ?? undefined
			});
			return false;
		}
	}

	async function undoSavedDrawingImage() {
		if (!drawingImageUndoInfo) return;
		const undoInfo = drawingImageUndoInfo;
		try {
			const redoBackupPath = await createDrawingRestoreBackup(undoInfo.originalPath, 'redo-draw');
			suppressWatcherRefresh([undoInfo.originalPath], 5000);
			await invoke('crop_undo', {
				originalPath: undoInfo.originalPath,
				backupPath: undoInfo.backupPath
			});
			drawingImageUndoInfo = null;
			clearPersistedDrawingUndoPath(undoInfo.originalPath);
			drawingImageRedoInfo = redoBackupPath
				? { originalPath: undoInfo.originalPath, backupPath: redoBackupPath }
				: null;
			tfmCtl.resetForNewPath();
			reload();
		} catch (err) {
			showMessageToast({ message: uiMessage("ui.copy.could_not_restore_image_from_backup" /* Could not restore image from backup */, "Could not restore image from backup") });
			log.error(SCOPE, 'drawing.undo.restore', 'Failed to restore image from backup', {
				error: err,
				path: undoInfo.originalPath,
				backupPath: undoInfo.backupPath
			});
		}
	}

	async function redoSavedDrawingImage() {
		if (!drawingImageRedoInfo) return;
		const redoInfo = drawingImageRedoInfo;
		try {
			const undoBackupPath = await createDrawingRestoreBackup(redoInfo.originalPath, 'undo-draw');
			suppressWatcherRefresh([redoInfo.originalPath], 5000);
			await invoke('crop_undo', {
				originalPath: redoInfo.originalPath,
				backupPath: redoInfo.backupPath
			});
			drawingImageRedoInfo = null;
			drawingImageUndoInfo = undoBackupPath
				? { originalPath: redoInfo.originalPath, backupPath: undoBackupPath }
				: null;
			if (drawingImageUndoInfo) {
				setPersistedDrawingUndoPath(drawingImageUndoInfo.originalPath, drawingImageUndoInfo.backupPath);
			} else {
				clearPersistedDrawingUndoPath(redoInfo.originalPath);
			}
			tfmCtl.resetForNewPath();
			reload();
		} catch (err) {
			showMessageToast({ message: uiMessage("ui.copy.could_not_re_apply_restored_changes" /* Could not re-apply restored changes */, "Could not re-apply restored changes") });
			log.error(SCOPE, 'drawing.redo.restore', 'Failed to re-apply drawing restore from backup', {
				error: err,
				path: redoInfo.originalPath,
				backupPath: redoInfo.backupPath
			});
		}
	}

	// ── Helpers ──────────────────────────────────────────────────────────────
	function formatSize(bytes: number): string {
		if (bytes < 1024) return `${bytes}B`;
		if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(2)}KB`;
		if (bytes < 1024 * 1024 * 1024) return `${(bytes / (1024 * 1024)).toFixed(2)}MB`;
		return `${(bytes / (1024 * 1024 * 1024)).toFixed(2)}GB`;
	}

	function formatDiskSize(bytes: number): string {
		if (bytes < 1024) return `${bytes}B`;
		if (bytes < 1024 * 1024) return `${Math.round(bytes / 1024)}KB`;
		if (bytes < 1024 * 1024 * 1024) return `${(bytes / (1024 * 1024)).toFixed(1)}MB`;
		return `${(bytes / (1024 * 1024 * 1024)).toFixed(1)}GB`;
	}

	// 🔍 SEARCH: "preview memory estimate" - estimate decoded image footprint from dimensions + bpp
	// Intent: Show user approximate RAM usage for current image preview in status bar.
	function formatMemoryEstimate(width: number, height: number, bpp: number): string {
		const safeBpp = Math.max(1, bpp);
		const bytes = width * height * (safeBpp / 8);
		const mib = bytes / (1024 * 1024);
		if (mib >= 1024) return `${(mib / 1024).toFixed(1)} GB`;
		return `${mib.toFixed(1)} MB`;
	}

	function estimateImageBpp(filePath: string): number {
		const ext = extOf(filePath).toLowerCase();
		if (ext === 'gif') return 8;
		if (ext === 'png' || ext === 'tiff' || ext === 'tif' || ext === 'ico') return 32;
		return 24;
	}

	function detectImageHasTransparency(img: HTMLImageElement): boolean {
		const w = img.naturalWidth;
		const h = img.naturalHeight;
		if (w <= 0 || h <= 0) return false;
		const maxSide = 160;
		const scale = Math.min(1, maxSide / Math.max(w, h));
		const cw = Math.max(2, Math.round(w * scale));
		const ch = Math.max(2, Math.round(h * scale));
		const canvas = document.createElement('canvas');
		canvas.width = cw;
		canvas.height = ch;
		const ctx = canvas.getContext('2d', { willReadFrequently: true });
		if (!ctx) return false;
		ctx.drawImage(img, 0, 0, cw, ch);
		const data = ctx.getImageData(0, 0, cw, ch).data;
		let transparentCount = 0;
		for (let i = 3; i < data.length; i += 4) {
			if ((data[i] ?? 255) < 250) transparentCount += 1;
		}
		const pixelCount = cw * ch;
		if (pixelCount <= 0) return false;
		return transparentCount / pixelCount >= 0.005;
	}

	function updateImageSurfaceBackground(img: HTMLImageElement): void {
		try {
			const hasTransparency = detectImageHasTransparency(img);
			imageSurfaceBgColor = '#ffffff';
			imageWorkspaceBgColor = '#d1d5db';
			imageHasTransparency = hasTransparency;
		} catch {
			imageSurfaceBgColor = '#ffffff';
			imageWorkspaceBgColor = '#d1d5db';
			imageHasTransparency = false;
		}
	}

	function formatDate(dateStr: string | undefined): string {
		if (!dateStr) return '';
		try {
			const date = new Date(dateStr);
			return `${date.getMonth() + 1}/${date.getDate()}/${String(date.getFullYear()).slice(-2)}`;
		} catch { return dateStr; }
	}

	function formatDateFull(dateStr: string | undefined): string {
		if (!dateStr) return '';
		try {
			const date = new Date(dateStr);
			return `${date.getMonth() + 1}/${date.getDate()}/${date.getFullYear()}`;
		} catch { return dateStr; }
	}

	// Drawing selection info helpers for status bar
	function selectedTypeLabel(): string {
		if (!drawingCtl || drawingCtl.selectedItemIds.length !== 1) return '';
		const item = drawingCtl.selectedItem;
		if (!item) return '';
		return item.type.charAt(0).toUpperCase() + item.type.slice(1).replace(/-/g, ' ');
	}

	function selectedLayerLabel(): string {
		if (!drawingCtl || drawingCtl.selectedItemIds.length === 0) return '';
		const itemId = drawingCtl.selectedItemIds[0];
		const layer = drawingCtl.getLayerForItem(itemId);
		if (!layer) return '';
		return layer.locked ? `${layer.name} 🔒` : layer.name;
	}

	function lineEditStatusHint(): string | null {
		if (!drawMode || !drawingCtl.isLineToolEditModeActive) return null;
		return 'Esc / Enter / double-click to finish';
	}

	function onImageLoad(e?: Event) {
		const img = e?.target instanceof HTMLImageElement ? e.target : imgEl;
		if (!img) return;
		updateImageSurfaceBackground(img);
		if (metadata) metadata = { ...metadata, width: img.naturalWidth, height: img.naturalHeight };
		if (suspendAutoFit) {
			if (cropViewSnapshot) {
				zoomCtl.zoom = cropViewSnapshot.zoom;
				zoomCtl.defaultZoom = cropViewSnapshot.defaultZoom;
				if (imgContainerEl) {
					requestAnimationFrame(() => {
						if (!imgContainerEl || !cropViewSnapshot) return;
						imgContainerEl.scrollLeft = cropViewSnapshot.scrollLeft;
						imgContainerEl.scrollTop = cropViewSnapshot.scrollTop;
					});
				}
			}
			if (cropApplied && activeCropWorkflowId !== null) {
				cropMode = false;
				cropApplied = false;
				suspendAutoFit = false;
				suppressReactiveReloadUntil = Date.now() + 1200;
				skipReloadAfterCropClose = true;
				cropViewSnapshot = null;
				activeCropWorkflowId = null;
			}
		} else {
			zoomCtl.onImageLoad(img, path ?? null);
		}
		// 🔍 SEARCH: "resize overwrite zoom policy" - one-time zoom reset after overwrite save
		// Intent: After resize overwrite, use 100% when image fits; otherwise fit to screen.
		if (forceResizeZoomPolicy && imgContainerEl) {
			requestAnimationFrame(() => {
				requestAnimationFrame(() => {
					const el = imgContainerEl;
					if (!el) return;
					const fits = img.naturalWidth <= el.clientWidth && img.naturalHeight <= el.clientHeight;
					if (fits) {
						zoomCtl.setZoom(1, false, false);
					} else {
						const target = Math.min(1, Math.min(el.clientWidth / img.naturalWidth, el.clientHeight / img.naturalHeight));
						zoomCtl.setZoom(target, false, false);
					}
					forceResizeZoomPolicy = false;
				});
			});
		}
		// If a save just completed, clear CSS transforms now that the new pixels are visible
		if (_pendingClearState) {
			const fn = _pendingClearState;
			_pendingClearState = null;
			fn();
		}
		if (activeCropWorkflowId !== null) {
			// Lazy refresh file size/metadata for status bar (non-blocking)
			if (path) {
				invoke<{ size: number }>('get_file_info', { path }).then((fi) => {
					if (info) info = { ...info, size: fi.size };
					else info = fi;
					if (metadata) metadata = { ...metadata, size: fi.size };
				}).catch(() => {});
			}
		}
	}

	function showImageLoadError() {
		imageLoadFailed = true;
		url = null;
	}

	async function onImageError() {
		if (kind === 'flsup') {
			projectMissingBaseImagePath = projectBaseImagePath;
			projectLoadError = projectBaseImagePath
				? `The project base image could not be loaded: ${projectBaseImagePath}`
				: 'The project base image could not be loaded.';
			error = projectLoadError;
			url = null;
			return;
		}
		const filePath = path;
		if (!filePath || kind !== 'image') return;
		const ext = extOf(filePath);
		if (imageFallbackTried || (ext !== 'tiff' && ext !== 'tif')) {
			showImageLoadError();
			return;
		}

		imageFallbackTried = true;
		const token = currentToken;
		try {
			const thumb = await invokeOp<{ base64_png?: string; width?: number; height?: number }>(
				'fs_get_thumbnail', { path: filePath, maxSide: 2048 }, { opName: 'thumb.batch', panel: 'P3' }
			).promise;
			if (token !== currentToken || path !== filePath) return;
			const base64 = thumb.base64_png;
			if (!base64) throw new Error('TIFF fallback thumbnail is empty');

			url = `data:image/png;base64,${base64}`;
			if (metadata) {
				metadata = {
					...metadata,
					width: thumb.width ?? metadata.width,
					height: thumb.height ?? metadata.height
				};
			}
		} catch (fallbackErr) {
			log.error(SCOPE, 'load.image.tiffFallback', 'TIFF fallback render failed', {
				error: fallbackErr,
				path: filePath
			});
			if (token === currentToken && path === filePath) showImageLoadError();
		}
	}

	// Performance: caches and in-flight cancellation
	const textCache = new LRU<string, string>(32);
	let currentToken = 0; // monotonic to ignore stale async results

	function mb(n: number) {
		return Math.ceil(n / 1024 / 1024);
	}

	function limitBytes(kind: string) {
		const m = s?.limitsMB || { text: 5, image: 50, video: 200, audio: 200, pdf: 50 };
		const pick =
			kind === 'text'
				? m.text
				: kind === 'image'
					? m.image
					: kind === 'video'
						? m.video
						: kind === 'audio'
							? m.audio
							: kind === 'pdf'
								? m.pdf
								: m.text;
		return pick * 1024 * 1024;
	}

	async function loadTextSmart(p: string, maxBytes: number) {
		// CRITICAL for next agent: unsaved edits win over disk + textCache — reopening or
		// reloading a dirty file must never silently discard the user's changes.
		const dirty = dirtyFiles.peek(p);
		if (dirty) return dirty.content;
		const cached = textCache.get(p);
		if (cached) return cached;
		const result = await invoke<string>('read_text_slice', { path: p, maxBytes });
		textCache.set(p, result);
		return result;
	}

	// (shouldReload + loadPreview effect defined above near line 116)

	async function loadPreview(filePath: string | null, settings: any) {
		if (!settings) {
			log.debug(SCOPE, 'load', 'Settings not loaded yet, waiting');
			return;
		}

		if (!filePath) {
			log.debug(SCOPE, 'load', 'No path provided, aborting preview');
			// Clear state without triggering reactivity loops
			url = null;
			text = null;
			html = null;
			error = null;
			info = null;
			return;
		}

		log.debug(SCOPE, 'load', 'Starting preview load', {
			path: filePath,
			hasSettings: !!settings,
			token: currentToken + 1
		});

		// Clear previous state
		url = null;
		text = null;
		loadedTextPath = null;
		html = null;
		error = null;
		info = null;
		textLocked = false;
		textEditable = false;
		originalText = '';
		metadata = null;
		imageSurfaceBgColor = '#ffffff';
		imageWorkspaceBgColor = '#d1d5db';
		imageHasTransparency = false;
		docxPath = null;
		officeDocPath = null;
		officeActions = null;
		confirmOfficeClose = false;
		officeStatus = null;
		imageFallbackTried = false;
		imageLoadFailed = false;
		pendingDrawingDocument = null;
		pendingDrawingDocumentLoaded = false;
		projectBaseImagePath = null;
		projectMissingBaseImagePath = null;
		projectLoadError = null;
		shouldAutoEnterProjectDrawMode = false;
		// zoom state is managed by ZoomController; it restores memory zoom via onImageLoad
		pdfInIframe = settings.pdf?.openInIframe !== false;
		// Document view system: layout resets to Source per file; mode/zoom hydrate in the text branch.
		previewLayout = 'source';
		liveText = null;
		// Stale errors must not survive into a new load: the error auto-close $effect
		// reads error+kind, so a lingering error re-fires closePreview on every kind churn.
		error = null;

		if (!filePath) {
			log.debug(SCOPE, 'load', 'No path provided, aborting preview');
			return;
		}

		if (isDocumentArtifact(filePath)) {
			error = uiMessage('office.lock.artifact', 'Temporary and lock files cannot be previewed as documents.');
			return;
		}
		if (isVirtualDraftPath(filePath)) {
			const draft = newCanvasDraft && newCanvasDraft.virtualPath === filePath ? newCanvasDraft : null;
			if (!draft) {
				error = uiMessage("ui.copy.new_canvas_draft_is_no_longer_available" /* New canvas draft is no longer available. */, "New canvas draft is no longer available.");
				return;
			}
			kind = 'flsup';
			info = { size: 0 };
			metadata = {
				size: 0,
				width: draft.width,
				height: draft.height,
				bpp: 24
			};
			url = draft.canvasUrl;
			pendingDrawingDocument = draft.snapshot;
			pendingDrawingDocumentLoaded = false;
			savedDrawingDocument = draft.snapshot;
			drawingProjectSavePath = null;
			projectBaseImagePath = null;
			projectMissingBaseImagePath = null;
			projectLoadError = null;
			shouldAutoEnterProjectDrawMode = true;
			imgLoadStart = performance.now();
			return;
		}

		const token = ++currentToken;
		log.debug(SCOPE, 'load', 'Preview token assigned', { token });

		const rawKind = kindOf(filePath);
		try {
			// 🔍 SEARCH: "svg doc view routing" - svg joins the document view system
			// (source/preview/split). kindOf still reports 'image' globally (icons, sorting);
			// this override is local to the preview. Single write: assigning `kind` twice
			// per load (image→text) re-runs every kind-reader effect on each reload — a
			// feedback source for effect loops (crash fc53fc32, LI storm on driver.svg).
			kind = rawKind === 'image' && extOf(filePath) === 'svg' ? 'text' : rawKind;
			log.debug(SCOPE, 'load', 'File kind detected', { kind: rawKind });
			if (kind !== rawKind) {
				log.debug(SCOPE, 'load', 'SVG routed to document view (kind=text)');
			}

			log.debug(SCOPE, 'load', 'Getting file info');
			/* LLOG-T:PDF12:start */ llog('P3', 'LI', filePath ? filePath.replace(/\\/g, '/').split('/').pop() ?? '-' : '-', `kind=${kindOf(filePath)}`); /* LLOG-T:PDF12:end */
			info = await invoke<{ size: number }>('get_file_info', { path: filePath });
			log.debug(SCOPE, 'load', 'File info received', {
				size: info.size,
				sizeMB: mb(info.size),
				token,
				currentToken
			});

			// Fetch extended metadata for status bar
			try {
				const extMeta = await invoke<{ modified?: string; created?: string; dpi?: number }>('get_file_metadata', {
					path: filePath
				});
				metadata = {
					size: info.size,
					modified: extMeta?.modified,
					created: extMeta?.created,
						dpi: extMeta?.dpi,
					bpp: kind === 'image' ? estimateImageBpp(filePath) : undefined
				};
			} catch {
				// Fallback if extended metadata not available
				metadata = { size: info.size, bpp: kind === 'image' ? estimateImageBpp(filePath) : undefined };
			}

			if (token !== currentToken) {
				log.debug(SCOPE, 'load', 'Token mismatch, aborting (newer request started)');
				/* LLOG-T:PDF12:start */ llog('P3', 'LT', filePath ? filePath.replace(/\\/g, '/').split('/').pop() ?? '-' : '-', `tok=${token} cur=${currentToken}`); /* LLOG-T:PDF12:end */
				return;
			}

			// Offer external if huge (PDFs skip — PDF.js handles large documents with lazy rendering)
			if (
				kind !== 'pdf' &&
				settings.openExternallyIfBiggerMB &&
				info.size > settings.openExternallyIfBiggerMB * 1024 * 1024
			) {
				error = uiMessage("ui.copy.large_file_mb_consider_opening_externally" /* Large file ({value1} MB). Consider opening externally. */, "Large file ({value1} MB). Consider opening externally.", { value1: (mb(info.size)) });
				log.debug(SCOPE, 'load', 'File too large for preview', { error });
				return;
			}

			// DOCX uses the native Office API; DOCM retains its existing read-only viewer.
			if (kind === 'docx') {
				log.debug(SCOPE, 'load.docx', 'Word XML document detected');
				docxPath = filePath;
				return;
			}

			// DOC/ODT use the native FilesUP Office API v2.
			if (kind === 'officeDoc') {
				log.debug(SCOPE, 'load.officeDoc', 'Word-processing office doc detected, using office engine');
				officeDocPath = filePath;
				return;
			}

			if (kind === 'flsup') {
				const { doc, raw } = await loadFilesUpDocument(filePath);
				if (token !== currentToken) return;
				drawingOriginal = raw;
				const baseContent = doc.baseContent;
				if (baseContent?.kind === 'none') {
					const bg = baseContent.backgroundColor ?? '#ffffff';
					const width = baseContent.width ?? 1920;
					const height = baseContent.height ?? 1080;
					const snapshot = documentToSnapshot(doc);
					pendingDrawingDocument = snapshot;
					pendingDrawingDocumentLoaded = false;
					savedDrawingDocument = snapshot;
					drawingProjectSavePath = filePath;
					projectBaseImagePath = null;
					projectMissingBaseImagePath = null;
					projectLoadError = null;
					shouldAutoEnterProjectDrawMode = true;
					url = createBlankCanvasDataUrl(width, height, bg);
					metadata = {
						size: info.size,
						modified: metadata?.modified,
						created: metadata?.created,
						width,
						height,
						bpp: 24
					};
					imgLoadStart = performance.now();
					return;
				}
				if (!baseContent || !drawingCtl.canLoadDocumentKind(baseContent.kind)) {
					projectLoadError = 'This FilesUp drawing project does not contain a previewable image base.';
					error = projectLoadError;
					return;
				}
				const sourcePath = resolveDocumentBaseContentPath(filePath, baseContent.sourcePath);
				if (!sourcePath) {
					projectLoadError = 'This FilesUp drawing project is missing its source image path.';
					error = projectLoadError;
					return;
				}
				let existingSourcePath: string | null = null;
				for (const candidatePath of resolveDocumentBaseContentCandidates(filePath, baseContent.sourcePath)) {
					try {
						await invoke<{ size: number }>('get_file_info', { path: candidatePath });
						existingSourcePath = candidatePath;
						break;
					} catch {
						// try next fallback candidate
					}
				}
				if (!existingSourcePath) {
					projectMissingBaseImagePath = sourcePath;
					projectLoadError = `This FilesUp drawing project is missing its base image: ${sourcePath}`;
					error = projectLoadError;
					return;
				}
				const snapshot = documentToSnapshot(doc);
				pendingDrawingDocument = snapshot;
				pendingDrawingDocumentLoaded = false;
				savedDrawingDocument = snapshot;
				drawingProjectSavePath = filePath;
				projectBaseImagePath = existingSourcePath;
				projectMissingBaseImagePath = null;
				projectLoadError = null;
				shouldAutoEnterProjectDrawMode = true;
				url = fileUrl(existingSourcePath) + `?v=${token}`;
				metadata = {
					size: info.size,
					modified: metadata?.modified,
					created: metadata?.created,
					width: baseContent.width,
					height: baseContent.height,
					bpp: 24
				};
				imgLoadStart = performance.now();
				return;
			}

			// Office documents — binary, cannot be rendered inline
			if (kind === 'office') {
				log.debug(SCOPE, 'load.office', 'Office document detected, skipping inline preview');
				error = uiMessage("ui.copy.office_document_cannot_be_previewed_inline" /* Office document (.{value1}) cannot be previewed inline. */, "Office document (.{value1}) cannot be previewed inline.", { value1: (extOf(filePath)) });
				return;
			}

			// Media/PDF direct
			if (['image', 'video', 'audio'].includes(kind) || (kind === 'pdf' && pdfInIframe)) {
				log.debug(SCOPE, 'load.media', 'Loading media/PDF preview for kind', { kind });
				// PDFs skip size check — PDF.js lazy-renders so large documents are safe
				if (kind !== 'pdf') {
					const lim = limitBytes(kind);
					if (info.size > lim) {
						error = uiMessage("ui.copy.too_large_to_preview_mb" /* Too large to preview ({value1} MB). */, "Too large to preview ({value1} MB).", { value1: (mb(info.size)) });
						log.debug(SCOPE, 'load.media', 'Media file too large', { error });
						/* LLOG-T:PDF12:start */ llog('P3', 'LB', filePath ? filePath.replace(/\\/g, '/').split('/').pop() ?? '-' : '-', `bail=size mb=${mb(info.size)}`); /* LLOG-T:PDF12:end */
						return;
					}
				}
				const prevUrl = url;
				url = fileUrl(filePath) + `?v=${token}`;
				/* LLOG-T:PDF12:start */ llog('P3', 'LU', filePath ? filePath.replace(/\\/g, '/').split('/').pop() ?? '-' : '-', `url=set kind=${kind} tok=${token}`); /* LLOG-T:PDF12:end */
				if (kind === 'image') {
					await hydrateDrawingUndoForPath(filePath);
				}
				if (kind === 'image') imgLoadStart = performance.now();
				log.debug(SCOPE, 'load.media', 'Media URL set', { url });
				return;
			}

			// PDF pop-out (no iframe)
			if (kind === 'pdf' && !pdfInIframe) {
				error = uiMessage("ui.copy.pdf_iframe_disabled_by_settings" /* PDF iframe disabled by settings. */, "PDF iframe disabled by settings.");
				log.debug(SCOPE, 'load.pdf', 'PDF iframe disabled');
				/* LLOG-T:PDF12:start */ llog('P3', 'LB', filePath ? filePath.replace(/\\/g, '/').split('/').pop() ?? '-' : '-', 'bail=no-iframe'); /* LLOG-T:PDF12:end */
				return;
			}

			// Text-ish
			log.debug(SCOPE, 'load.text', 'Loading text content');
			const ext = extOf(filePath);
			const lim = limitBytes('text');
			log.debug(SCOPE, 'load.text', 'Text loading params', { ext, limit: lim, sizeMB: mb(lim) });

			const content = await loadTextSmart(filePath, lim);
			const access = await documentAccess(filePath).catch(() => false);
			log.debug(SCOPE, 'load.text', 'Text content loaded', {
				length: content.length,
				preview: content.substring(0, 100) + '...'
			});

			if (token !== currentToken) {
				log.debug(SCOPE, 'load.text', 'Token mismatch after text load, aborting');
				return;
			}

			// 🔍 SEARCH: "binary guard text fallback" - unknown extensions route to the text
			// editor (filetypes.kindOf), so binary files (.exe/.zip/…) arrive here too.
			// read_text_slice is lossy UTF-8: a NUL byte means binary — refuse the preview
			// instead of showing garbage the editor would happily save back over the file.
			if (content.includes('\u0000')) {
				if (rawKind === 'image') {
					showImageLoadError();
					return;
				}
				error = uiMessage("ui.copy.binary_file_cannot_preview_as_text" /* Binary file — cannot preview as text. */, "Binary file — cannot preview as text.");
				log.debug(SCOPE, 'load.text', 'Binary content detected, refusing text preview');
				return;
			}

			// 🔍 SEARCH: "doc view hydration" - live mirror for the preview pane + per-ext
			// view mode/zoom preferences (Source is always the default layout on open).
			liveText = content;
			assetToken = token;
			hydrateDocView(ext);
			if (fromDocuments && ext === 'svg') previewLayout = 'preview';

			// 🔍 SEARCH: "editable text routing" - md/text/code files open in the EDITABLE
			// CodeMirror editor; the legacy read-only <pre> only serves when the user
			// disabled the code editor in Preview Settings.
			// CRITICAL for next agent:
			// 1) Editable only when the FULL file was loaded — read_text_slice silently
			//    truncates at the byte limit; saving a truncated buffer would destroy data.
			// 2) `content` may come from the dirtyFiles cache (unsaved edits) — then
			//    originalText comes from the same cache entry so revert-detection works.
			if (fromDocuments || settings?.code?.useCodeEditor !== false) {
				const dirty = dirtyFiles.peek(filePath);
				originalText = dirty ? dirty.original : content;
				originalNormalized = originalText.replace(/\r\n/g, '\n');
				text = content;
				textLocked = !access;
				textEditable = !textLocked && (Boolean(dirty) || (info?.size ?? Infinity) <= lim);
				useCodeEditor = true;
				loadedTextPath = filePath;
				log.debug(SCOPE, 'load.codeEditor', 'Editable code editor mode', {
					ext,
					editable: textEditable
				});
			} else if (ext === 'md') {
				log.debug(SCOPE, 'load.markdown', 'Processing Markdown');
				// markdown-it via render-markdown.ts (html:false — safe for {@html} injection)
				html = renderMarkdown(content);
				log.debug(SCOPE, 'load.markdown', 'Markdown processed', { htmlLength: html.length });
			} else {
				log.debug(SCOPE, 'load.text', 'Using plain text mode');
				// Plain text fallback
				text = content;
				useCodeEditor = false;
			}

			log.debug(SCOPE, 'load', 'Preview load completed successfully');
		} catch (e) {
			if (token === currentToken && path === filePath) {
				const message = appNativeMessage(e, String(e));
				if (rawKind === 'image') showImageLoadError();
				else error = message;
				log.error(SCOPE, 'load.error', 'Preview load failed', { error: message });
				/* LLOG-T:PDF12:start */ llog('P3', 'LE', filePath ? filePath.replace(/\\/g, '/').split('/').pop() ?? '-' : '-', String(e).slice(0, 160)); /* LLOG-T:PDF12:end */
			} else {
				log.debug(SCOPE, 'load.error', 'Preview load failed but token outdated, ignoring');
			}
		}
	}

		// Actions
		// ── Document view system: preference hydration + persistence ────────────
		// Per file type (ext-keyed) in previewSettings.docView; layout itself stays transient.
		function hydrateDocView(ext: string) {
			const dv = s?.docView;
			const per = dv?.byExt?.[ext];
			docViewMode = per?.mode ?? dv?.defaultMode ?? 'normal';
			docZoom = per?.zoom ?? dv?.zoom ?? 1;
		}

		let docViewPersistTimer: ReturnType<typeof setTimeout> | null = null;
		function scheduleDocViewPersist() {
			if (docViewPersistTimer) clearTimeout(docViewPersistTimer);
			docViewPersistTimer = setTimeout(() => {
				docViewPersistTimer = null;
				const ext = path ? extOf(path) : '';
				if (!ext || kind !== 'text') return;
				previewSettings.update((st) => ({
					...st,
					docView: {
						...st.docView,
						byExt: { ...st.docView.byExt, [ext]: { mode: docViewMode, zoom: docZoom } }
					}
				}));
			}, 600);
		}

		function setDocViewMode(m: DocViewMode) {
			docViewMode = m;
			// Two Pages click → auto-fit both pages to the panel width (setDocZoom clamps 50–200%).
			if (m === 'two' && viewerWidth > 0) {
				const fit = (viewerWidth - 24) / (2 * PAGE_W + PAGE_GAP);
				setDocZoom(Math.round(fit * 100) / 100);
			}
			scheduleDocViewPersist();
		}

	function setDocZoom(z: number) {
		docZoom = Math.min(2, Math.max(0.5, z));
		scheduleDocViewPersist();
	}

	// 🔍 SEARCH: "txt preview zoom hotkeys" - Ctrl/Cmd + / − steps the TXT document
	// zoom ±10% (setDocZoom clamps 50–200%). Numpad + / − included — their e.key
	// values are '+' / '-' as well. Callers always preventDefault so the WebView's
	// app-wide Ctrl± page zoom never fires while a TXT preview is active.
	function docStepZoom(direction: 1 | -1) {
		setDocZoom((Math.round((docZoom * 100 + direction * 10) / 10) * 10) / 100);
	}

	// 🔍 SEARCH: "doc fit width height" - status-bar Fit to Width / Fit to Height.
	// Page views: zoom from the known page geometry (viewport minus the same 24px
	// margin the Two-Pages auto-fit in setDocViewMode uses). Normal view / Source
	// layout: zoom is font size and content px scale linearly with it, so measure
	// the live content at the current zoom and rescale by viewport/measure.
	function docFitZoom(axis: 'w' | 'h') {
		if (previewLayout !== 'source' && effectiveDocViewMode !== 'normal') {
			const avail = (axis === 'w' ? viewerWidth : viewerHeight) - 24;
			const natural =
				axis === 'w'
					? effectiveDocViewMode === 'two'
						? 2 * PAGE_W + PAGE_GAP
						: PAGE_W
					: PAGE_H;
			if (avail > 0) setDocZoom(Math.round((avail / natural) * 100) / 100);
			return;
		}
		const pane = previewLayout === 'source' ? sourcePaneEl : previewPaneEl;
		const scroller = pane?.querySelector<HTMLElement>('.cm-scroller');
		const content =
			pane?.querySelector<HTMLElement>('.cm-content') ??
			pane?.querySelector<HTMLElement>('article') ??
			pane?.querySelector<HTMLElement>('pre');
		const avail =
			axis === 'w'
				? scroller?.clientWidth ?? pane?.clientWidth ?? 0
				: scroller?.clientHeight ?? pane?.clientHeight ?? 0;
		const size = axis === 'w' ? content?.scrollWidth ?? 0 : content?.scrollHeight ?? 0;
		if (avail > 0 && size > 0) setDocZoom(Math.round(docZoom * (avail / size) * 100) / 100);
	}

	function txtZoomHotkey(e: KeyboardEvent): boolean {
		return (
			kind === 'text' &&
			text !== null &&
			(e.ctrlKey || e.metaKey) &&
			(e.key === '+' || e.key === '=' || e.key === '-') &&
			ownsZoom(previewRootEl)
		);
	}

	function txtFindHotkey(e: KeyboardEvent): boolean {
		return (
			kind === 'text' &&
			text !== null &&
			useCodeEditor &&
			(e.ctrlKey || e.metaKey) &&
			!e.altKey &&
			!e.shiftKey &&
			(e.key.toLowerCase() === 'f' || e.code === 'KeyF') &&
			ownsZoom(previewRootEl)
		);
	}

	// Claim hotkey ownership on first text mount (TXT previews get it for free)
	// and on any pointer/focus inside this preview (capture so child clicks count);
	// release on unmount so another preview can take over.
	$effect(() => {
		const root = previewRootEl;
		if (!root) return;
		if (zoomOwnerEl === null && kind === 'text' && text !== null) zoomOwnerEl = root;
		const claim = () => {
			zoomOwnerEl = root;
		};
		root.addEventListener('pointerdown', claim, true);
		root.addEventListener('focusin', claim, true);
		return () => {
			root.removeEventListener('pointerdown', claim, true);
			root.removeEventListener('focusin', claim, true);
			if (zoomOwnerEl === root) zoomOwnerEl = null;
		};
	});

		// 🔍 SEARCH: "layout switch position carry" - the source-pane CodeEditor stays mounted
		// across switches (panes toggle via CSS), so cursor/selection/undo always survive;
		// only the scroll position is carried between the editor and the preview pane.
		function setPreviewLayout(m: PreviewLayout) {
			if (!(kind === 'text' && text !== null)) return;
			if (m === previewLayout) return;
			let carryLine: number | null = null;
			if (previewLayout !== 'source' && m === 'source' && renderedPreviewRef) {
				carryLine = renderedPreviewRef.getFirstVisibleLine();
			}
			previewLayout = m;
			if (m !== 'source') {
				const line = (codeEditorRef as any)?.firstVisibleLine?.() ?? 1;
				void tick().then(() => renderedPreviewRef?.goToLine(line));
			} else if (carryLine !== null) {
				void tick().then(() => (codeEditorRef as any)?.scrollToLine?.(carryLine));
			}
		}

		// 🔍 SEARCH: "code editor dirty tracking" - every keystroke updates the shared
		// dirtyFiles store; reverting to the original text clears the dirty mark again.
		function onCodeChange(value: string) {
			const p = path;
			if (!p || text === null || !textEditable) return;
			liveText = value; // document view preview renders unsaved edits
			if (value === originalNormalized) {
				dirtyFiles.clear(p);
			} else {
				dirtyFiles.markDirty(p, value, originalText);
			}
		}

		function saveCodeFile() {
			const p = path;
			if (!p) return;
			void dirtyFiles.save(p);
		}

		$effect(() => {
			const saved = $savedText;
			if (!saved) return;
			textCache.set(saved.path, saved.contents);
			if (untrack(() => loadedTextPath) !== saved.path) return;
			originalText = saved.contents;
			originalNormalized = saved.contents.replace(/\r\n/g, '\n');
		});

		function openExternally() {
		const targetPath = path && !isVirtualDraftPath(path) ? path : drawingProjectSavePath;
		if (targetPath && !isVirtualDraftPath(targetPath)) {
			invoke('open_with_default_app', { path: targetPath }).catch((err) =>
				log.error(SCOPE, 'external', 'Failed to open externally', { error: err })
			);
			return;
		}
		showMessageToast({ message: uiMessage("ui.copy.save_the_project_first" /* Save the project first */, "Save the project first") });
	}

	async function openInNewWindow() {
		// TODO: Wire to existing MDI system
		log.debug(SCOPE, 'window', 'Open in new window', {
			path: (path as string | undefined) ?? undefined
		});
	}

	function revealInFolder() {
		const targetPath = path && !isVirtualDraftPath(path) ? path : drawingProjectSavePath;
		if (targetPath && !isVirtualDraftPath(targetPath)) {
			invoke('reveal_in_folder', { path: targetPath }).catch((err) =>
				log.error(SCOPE, 'reveal', 'Failed to reveal in folder', { error: err })
			);
			return;
		}
		showMessageToast({ message: uiMessage("ui.copy.save_the_project_first" /* Save the project first */, "Save the project first") });
	}

	function revealProjectAssetLocation() {
		const targetPath = projectMissingBaseImagePath ?? projectBaseImagePath ?? path;
		if (!targetPath) return;
		const lastSep = Math.max(targetPath.lastIndexOf('/'), targetPath.lastIndexOf('\\'));
		const revealPath = projectMissingBaseImagePath && lastSep >= 0 ? targetPath.slice(0, lastSep) : targetPath;
		invoke('reveal_in_folder', { path: revealPath }).catch((err) =>
			log.error(SCOPE, 'reveal.projectAsset', 'Failed to reveal project asset location', {
				error: err,
				targetPath: revealPath
			})
		);
	}

	async function copyMissingProjectBasePath() {
		const targetPath = projectMissingBaseImagePath ?? projectBaseImagePath;
		if (!targetPath) return;
		try {
			await copyToClipboard(targetPath);
			showMessageToast({ message: uiMessage("ui.copy.project_image_path_copied" /* Project image path copied */, "Project image path copied") });
		} catch (err) {
			showMessageToast({ message: uiMessage("ui.copy.could_not_copy_project_image_path" /* Could not copy project image path */, "Could not copy project image path") });
			log.error(SCOPE, 'clipboard.projectAsset', 'Failed to copy project image path', {
				error: err,
				targetPath
			});
		}
	}

	async function relinkMissingProjectBaseImage() {
		const projectPath = drawingProjectSavePath ?? (path && isFilesUpProjectPath(path) ? path : null);
		if (!projectPath) {
			showMessageToast({ message: uiMessage("ui.copy.save_the_drawing_as_a_project_before_relinking_the_base" /* Save the drawing as a project before relinking the base image */, "Save the drawing as a project before relinking the base image") });
			return;
		}

		const suggested = projectMissingBaseImagePath ?? projectBaseImagePath ?? '';
		const nextPath = (await invoke<string | null>('pick_open_image_path', {
			suggestedPath: suggested || null
		}).catch(() => null))?.trim();
		if (!nextPath) return;

		if (kindOf(nextPath) !== 'image') {
			showMessageToast({ message: uiMessage("ui.copy.please_enter_the_path_to_an_image_file" /* Please enter the path to an image file */, "Please enter the path to an image file") });
			return;
		}

		try {
			await invoke<{ size: number }>('get_file_info', { path: nextPath });
			const { doc: project, raw } = await loadFilesUpDocument(projectPath);
			project.baseContent = {
				...(project.baseContent ?? { kind: 'image' as const }),
				kind: project.baseContent?.kind === 'reference-image' ? 'reference-image' : 'image',
				sourcePath: getDocumentBaseContentSavePath(projectPath, nextPath) ?? nextPath,
				sourceName: nextPath.split(/[/\\]/).pop() ?? project.baseContent?.sourceName,
				width: project.baseContent?.width,
				height: project.baseContent?.height
			};

			drawingOriginal = await saveFilesUpDocument(projectPath, project, raw);
			projectBaseImagePath = nextPath;
			projectMissingBaseImagePath = null;
			projectLoadError = null;
			error = null;
			url = fileUrl(nextPath) + `?v=${Date.now()}`;
			showMessageToast({ message: uiMessage("ui.copy.project_base_image_relinked" /* Project base image relinked */, "Project base image relinked") });
			reload();
		} catch (err) {
			showMessageToast({ message: uiMessage("ui.copy.could_not_relink_project_base_image" /* Could not relink project base image */, "Could not relink project base image") });
			log.error(SCOPE, 'project.relink', 'Failed to relink project base image', {
				error: err,
				projectPath,
				nextPath
			});
		}
	}

	// 🔍 SEARCH: "crop reload trace" - tracks reload triggers and active crop workflow id
	// Intent: Diagnose delays between crop save completion and image refresh in preview.
	async function reloadAsync(reason: string = 'manual') {
		await loadPreview(path, s);
	}

	/**
	 * Fast-path reload for crop apply: just bump the cache-busting token on the URL.
	 * Avoids the full loadPreview dance (url=null flash, get_file_info, get_file_metadata IPC).
	 * Returns a promise that resolves when the <img> fires its onload event.
	 */
	function reloadImageFast(reason: string): Promise<void> {
		return new Promise((resolve) => {
			if (!path) { resolve(); return; }
			const token = ++currentToken;
			imageFallbackTried = false;
			imageLoadFailed = false;
			url = fileUrl(path) + `?v=${token}`;
			imgLoadStart = performance.now();
			// Resolve immediately — the <img> onload handler already runs via onImageLoad
			// We don't need to wait; the new URL is set and the browser will fetch it.
			resolve();
		});
	}

	function reload() {
		void reloadAsync('manual');
	}

	type UnsavedExitChoice = 'save' | 'save-copy' | 'discard' | 'cancel';

	type UnsavedDrawingResult =
		| { choice: 'save'; destPath: string; flattenBg?: boolean; saveEditableCopy?: boolean }
		| { choice: 'dont-save' }
		| { choice: 'cancel' };

	function revertUnsavedDrawingToSavedSnapshot(): void {
		if (!savedDrawingDocument) return;
		pendingDrawingDocument = savedDrawingDocument;
		pendingDrawingDocumentLoaded = true;
		drawingCtl.loadDocumentSnapshot(savedDrawingDocument);
		const drawingContextPath = getDrawingContextPath(path, projectBaseImagePath);
		if (drawingContextPath && zoomCtl.natW > 0) {
			drawingCtl.setImageContext(drawingContextPath, zoomCtl.natW, zoomCtl.natH);
		}
	}

	function promptUnsavedDrawingProjectChoice(): Promise<UnsavedDrawingResult> {
		return new Promise((resolve) => {
			const contextPath = getDrawingContextPath(path, projectBaseImagePath);
			const sep = contextPath?.includes('\\') ? '\\' : '/';
			const fileName = contextPath?.split(/[/\\]/).pop() ?? '';
			const folderPath = contextPath && fileName
				? contextPath.slice(0, contextPath.length - fileName.length - 1)
				: null;

			const isPlainImageDrawing = kind === 'image' && !isFilesUpProjectPath(path) && !projectBaseImagePath;
			const canOverwrite = canOverwriteDrawingImage(kind, path);

			// Load saved checkbox preference (default: true)
			// 🔍 SEARCH: editable copy pref via settings.ts (read from _editableCopyPref reactive state)
			const defaultChecked = _editableCopyPref;

			// Mutable $state ref shared between dialog and Save onClick
			const inputRef = $state({ value: fileName, error: null as string | null });
			const checkboxRef = $state({ checked: defaultChecked });
			const hideDialogRef = $state({ checked: false });
			
			let done = false;
			const finish = (result: UnsavedDrawingResult) => {
				if (done) return;
				done = true;
				// Save checkbox preference when user clicks Save
				if (result.choice === 'save') {
					_editableCopyPref = checkboxRef.checked;
					void preview.saveSettings({ editableCopyPref: checkboxRef.checked });
				}
				if (result.choice !== 'cancel' && hideDialogRef.checked) {
					previewSettings.update((curr) => ({ ...curr, showSaveChangesPreviewDialog: false }));
				}
				resolve(result);
			};
			let existsConfirmPending = false;
			let transparencyConfirmPending = false;
			const sourceExt = extOf(fileName).toLowerCase();

			showMessageToast({
				message: uiMessage("ui.copy.save_changes" /* Save changes? */, "Save changes?"),
				details: uiMessage("ui.copy.keep_changes_or_leave_without_saving" /* Keep changes or leave without saving? */, "Keep changes or leave without saving?"),
				extraLine: isPlainImageDrawing && canOverwrite ? 'Also Keep editable copy (.flsup)' : undefined,
				timeoutMs: 0,
				dismissible: true,
				input: isPlainImageDrawing && canOverwrite ? {
					valueRef: inputRef,
					placeholder: uiMessage("ui.pdf_js_v2.file_name" /* File name */, "File name"),
					validate: (v) => {
						const r = validatePortableName(v.trim(), 'file');
						const err = r.issues.find(i => i.severity === 'error');
						if (err?.code === 'empty') return $uiText("ui.copy.enter_the_file_name" /* Enter the file name. */, "Enter the file name.");
						if (err) return $uiText("ui.copy.the_name_is_restricted_use_another_name" /* The name is restricted. Use another name. */, "The name is restricted. Use another name.");
						const destExt = extOf(v.trim());
						if (destExt && !SAVE_FORMAT_EXTS.has(destExt)) return $uiText("ui.copy.unsupported_format_choose_another" /* Unsupported format. Choose another. */, "Unsupported format. Choose another.");
						return null;
					},
					onInput: () => { existsConfirmPending = false; transparencyConfirmPending = false; },
					autoSelectExtension: true
				} : undefined,
				checkbox: isPlainImageDrawing && canOverwrite ? {
					valueRef: checkboxRef,
					label: uiMessage("ui.copy.also_keep_editable_copy_flsup" /* Also Keep editable copy (.flsup) */, "Also Keep editable copy (.flsup)"),
					title: uiMessage("ui.copy.save_a_flsup_project_file_alongside_the_image_for_future" /* Save a .flsup project file alongside the image for future editing */, "Save a .flsup project file alongside the image for future editing")
				} : undefined,
				secondaryCheckbox: {
					valueRef: hideDialogRef,
					label: uiMessage("ui.copy.do_not_show_dialog_again" /* Do not show dialog again. */, "Do not show dialog again."),
					title: uiMessage("ui.copy.skip_this_save_changes_dialog_next_time_and_discard_unsaved" /* Skip this Save changes dialog next time and discard unsaved preview changes */, "Skip this Save changes dialog next time and discard unsaved preview changes")
				},
				actions: [
					{
						label: isPlainImageDrawing ? uiMessage("common.save" /* Save */, "Save") : (drawingProjectSavePath ? 'Save Project' : 'Save Project As'),
						intent: 'primary',
						autofocus: true,
						disabled: isPlainImageDrawing && !canOverwrite,
						title: isPlainImageDrawing ? uiMessage("ui.copy.save_the_image_with_markup_backup_to_filesup_tmp_draw" /* Save the image with markup (backup to .filesUp-tmp/draw/) */, "Save the image with markup (backup to .filesUp-tmp/draw/)") : uiMessage("ui.copy.save_the_drawing_project_file_backup_to_filesup_tmp_draw" /* Save the drawing project file (backup to .filesUp-tmp/draw/) */, "Save the drawing project file (backup to .filesUp-tmp/draw/)"),
						onClick: async () => {
							if (isPlainImageDrawing && canOverwrite) {
								const name = inputRef.value.trim();
								const vr = validatePortableName(name, 'file');
								const firstErr = vr.issues.find(i => i.severity === 'error');
								if (firstErr) {
									inputRef.error = firstErr.code === 'empty' ? 'Enter the file name.' : 'The name is restricted. Use another name.';
									return false;
								}
							const destPath = folderPath ? `${folderPath}${sep}${name}` : name;
						if (transparencyConfirmPending) {
							// User confirmed transparency flattening
							transparencyConfirmPending = false;
							inputRef.error = null;
							finish({ choice: 'save', destPath, flattenBg: true, saveEditableCopy: checkboxRef.checked });
							return;
						}
						if (existsConfirmPending) {
							existsConfirmPending = false;
							inputRef.error = null;
							// Check transparency on overwrite too
							const destExtOw = extOf(name).toLowerCase();
							if (ALPHA_EXTS.has(sourceExt) && (destExtOw === 'jpg' || destExtOw === 'jpeg')) {
								inputRef.error = 'JPEG does not support transparency. Export with white background?';
								transparencyConfirmPending = true;
								return false;
							}
							finish({ choice: 'save', destPath, saveEditableCopy: checkboxRef.checked });
							return;
						}
						if (name !== fileName) {
							// Different name — check if target already exists
							const exists = await invoke<boolean>('path_exists', { path: destPath }).catch(() => false);
							if (exists) {
								// Show inline under the input; keep toast open
								inputRef.error = `${name} already exists. Replace it?`;
								existsConfirmPending = true;
								return false;
							}
						}
						// Check transparency loss: alpha-capable source → JPEG target
						const destExtChk = extOf(name).toLowerCase();
						if (ALPHA_EXTS.has(sourceExt) && (destExtChk === 'jpg' || destExtChk === 'jpeg')) {
							inputRef.error = 'JPEG does not support transparency. Export with white background?';
							transparencyConfirmPending = true;
							return false;
						}
						// Same name (overwrite in place) or new name that doesn't exist
						finish({ choice: 'save', destPath, saveEditableCopy: checkboxRef.checked });
						} else {
							finish({ choice: 'save', destPath: path ?? '' });
						}
					}
				},
					{ label: uiMessage("ui.copy.don_t_save" /* Don't Save */, "Don't Save"), intent: 'neutral', title: uiMessage("ui.copy.exit_without_keeping_changes" /* Exit without keeping changes */, "Exit without keeping changes"), onClick: () => finish({ choice: 'dont-save' }) },
					{ label: uiMessage("common.cancel" /* Cancel */, "Cancel"), intent: 'neutral', title: uiMessage("ui.copy.stay_in_editor" /* Stay in editor */, "Stay in editor"), onClick: () => finish({ choice: 'cancel' }) }
				],
				onDismiss: () => finish({ choice: 'cancel' })
			});
		});
	}

	async function openDrawingSaveChangesDialog(): Promise<void> {
		const drawingChoice = await promptUnsavedDrawingProjectChoice();
		if (drawingChoice.choice !== 'save') return;

		if (kind === 'image' && !isFilesUpProjectPath(path) && !projectBaseImagePath) {
			await saveDrawingIntoCurrentImage(drawingChoice.destPath, {
				flattenBg: drawingChoice.flattenBg,
				saveEditableCopy: drawingChoice.saveEditableCopy
			});
			return;
		}

		await saveCurrentDrawingProject();
	}

	// 🔍 SEARCH: "drawing save from menu" - File-menu Save opens the Save-changes dialog when
	// there are unsaved drawing changes; a clean image saves directly (no-op toast when nothing changed).
	async function saveDrawingImageFromMenu(): Promise<void> {
		const snapshot = drawingCtl.serializeDocumentSnapshot();
		if (savedDrawingDocument && hasUnsavedDrawingProjectChanges(snapshot, savedDrawingDocument)) {
			await openDrawingSaveChangesDialog();
			return;
		}
		await saveDrawingIntoCurrentImage();
	}

	// 🔍 SEARCH: "drawing save copy as convert" - File-menu Save As Copy for drawing images
	// CRITICAL for next agent: unsaved drawing changes render through the existing save pipeline
	// (saveDrawingIntoCurrentImage encodes by destination extension — its own converter);
	// a clean image converts through the same Rust commands that pipeline already uses
	// (copy_file for same-format, save_image_as_pdf for PDF, resize_image for the rest).
	async function saveDrawingImageCopyAs(destPath: string, targetFormat: string): Promise<void> {
		const snapshot = drawingCtl.serializeDocumentSnapshot();
		if (savedDrawingDocument && hasUnsavedDrawingProjectChanges(snapshot, savedDrawingDocument)) {
			await saveDrawingIntoCurrentImage(destPath);
			return;
		}
		if (!path) return;
		const ext = targetFormat.toLowerCase();
		const sourceExt = extOf(path).toLowerCase();
		const sameFormat =
			ext === sourceExt || (ext === 'jpg' && sourceExt === 'jpeg') || (ext === 'tiff' && sourceExt === 'tif');
		try {
			if (sameFormat) {
				await invoke('copy_file', { source: path, destination: destPath });
				return;
			}
			const width = metadata?.width || zoomCtl.natW;
			const height = metadata?.height || zoomCtl.natH;
			if (!width || !height) {
				showMessageToast({ message: uiMessage("ui.copy.save_failed" /* Save failed */, "Save failed") });
				return;
			}
			if (ext === 'pdf') {
				await invoke('save_image_as_pdf', {
					srcPath: path,
					destPath: destPath,
					width,
					height,
					quality: 'high'
				});
			} else {
				await invoke('resize_image', {
					srcPath: path,
					destPath: destPath,
					width,
					height,
					format: ext.toUpperCase(),
					quality: 'high'
				});
			}
		} catch {
			showMessageToast({ message: uiMessage("ui.copy.save_failed" /* Save failed */, "Save failed") });
		}
	}

	async function promptSaveAfterGradientApply(): Promise<void> {
		if (!savedDrawingDocument) return;

		const currentDrawingSnapshot = drawingCtl.serializeDocumentSnapshot();
		const hasChanges = hasUnsavedDrawingProjectChanges(currentDrawingSnapshot, savedDrawingDocument);
		if (!hasChanges) return;

		const drawingChoice = await promptUnsavedDrawingProjectChoice();
		if (drawingChoice.choice === 'cancel') return;

		if (drawingChoice.choice === 'dont-save') {
			pendingDrawingDocument = savedDrawingDocument;
			pendingDrawingDocumentLoaded = true;
			drawingCtl.loadDocumentSnapshot(savedDrawingDocument);
			const drawingContextPath = getDrawingContextPath(path, projectBaseImagePath);
			if (drawingContextPath && zoomCtl.natW > 0) {
				drawingCtl.setImageContext(drawingContextPath, zoomCtl.natW, zoomCtl.natH);
			}
			return;
		}

		if (kind === 'image' && !isFilesUpProjectPath(path) && !projectBaseImagePath) {
			await saveDrawingIntoCurrentImage(drawingChoice.destPath, {
				flattenBg: drawingChoice.flattenBg,
				saveEditableCopy: drawingChoice.saveEditableCopy
			});
			return;
		}

		await saveCurrentDrawingProject();
	}

	// 🔍 SEARCH: "preview unsaved prompt" - action toast asking how to handle pending preview edits before leaving file
	// Intent: Prevent accidental loss by requiring Save / Save as Copy / Discard / Cancel when preview has pending transforms.
	function promptUnsavedPreviewChoice(): Promise<UnsavedExitChoice> {
		return new Promise((resolve) => {
			let done = false;
			const finish = (choice: UnsavedExitChoice) => {
				if (done) return;
				done = true;
				resolve(choice);
			};

			showMessageToast({
				message: tWithFallback('preview.unsaved.title' /* You have unsaved preview edits. */),
				details: tWithFallback('preview.unsaved.details' /* Choose what to do before leaving this file. */),
				timeoutMs: 0,
				dismissible: true,
				actions: [
					{ label: tWithFallback('preview.unsaved.action.save' /* Save */), intent: 'primary', autofocus: true, onClick: () => finish('save') },
					{ label: tWithFallback('preview.unsaved.action.save_copy' /* Save as copy */), intent: 'neutral', onClick: () => finish('save-copy') },
					{ label: tWithFallback('preview.unsaved.action.discard' /* Discard */), intent: 'danger', onClick: () => finish('discard') },
					{ label: tWithFallback('preview.unsaved.action.cancel' /* Cancel */), intent: 'neutral', onClick: () => finish('cancel') }
				],
				onDismiss: () => finish('cancel')
			});
		});
	}

	// 🔍 SEARCH: "drawing tmp backup" - silently writes editable .flsup copy to .filesUp-tmp/draw/ on don't-save
	// Intent: Preserve unsaved drawing work in a recoverable location without user action.
	async function saveTmpDrawingCopy(overridePath?: string | null, preSerializedProject?: FilesUpDocument): Promise<void> {
		try {
			const drawingContextPath = overridePath ?? getDrawingContextPath(path, projectBaseImagePath);
			if (!drawingContextPath) {
				return;
			}
			if (isVirtualDraftPath(drawingContextPath)) {
				return;
			}
			// Derive volume root (e.g. "W:\") from the context path
			const sep = drawingContextPath.includes('\\') ? '\\' : '/';
			const driveMatch = drawingContextPath.match(/^([A-Za-z]:)/);
			const volumeRoot = driveMatch ? driveMatch[1] + sep : sep;
			const tmpDir = `${volumeRoot}.filesUp-tmp${sep}draw`;
			await invoke('create_directory', { path: tmpDir });
			const srcName = drawingContextPath.split(/[\\/]/).pop() ?? 'drawing';
			const tmpPath = `${tmpDir}${sep}${srcName}.flsup`;
			const project = preSerializedProject ?? drawingCtl.serializeDocument();
			const itemCount = project.layers?.reduce((n, l) => n + (l.items?.length ?? 0), 0) ?? 0;
			if (project.baseContent) {
				if (project.baseContent.kind === 'none') {
					const baseWidth = project.baseContent.width ?? drawingCtl.imageNatW;
					const baseHeight = project.baseContent.height ?? drawingCtl.imageNatH;
					project.baseContent.width = typeof baseWidth === 'number' && baseWidth > 0 ? baseWidth : undefined;
					project.baseContent.height = typeof baseHeight === 'number' && baseHeight > 0 ? baseHeight : undefined;
					project.baseContent.colorMode = 'RGB';
					project.baseContent.bitDepth = 8;
					delete project.baseContent.sourcePath;
					delete project.baseContent.sourceName;
				} else {
					project.baseContent.sourcePath = drawingContextPath;
					project.baseContent.sourceName = project.baseContent.sourceName ?? srcName;
				}
			} else {
				project.baseContent = {
					kind: 'image',
					sourcePath: drawingContextPath,
					sourceName: srcName,
					width: drawingCtl.imageNatW || undefined,
					height: drawingCtl.imageNatH || undefined
				};
			}
			await saveFilesUpDocument(tmpPath, project);
		} catch (err) {
		}
	}

	function defaultEditedCopyName(sourcePath: string): string {
		const name = sourcePath.split(/[/\\]/).pop() ?? 'image';
		const dot = name.lastIndexOf('.');
		const stem = dot > 0 ? name.slice(0, dot) : name;
		const ext = dot > 0 ? name.slice(dot + 1) : 'png';
		return `${stem}_edited.${ext}`;
	}

	// 🔍 SEARCH: "preview save-as-copy transform" - writes transformed result to user-selected destination without overwriting current file
	// Intent: Save current unsaved transform work as a new file and continue navigation safely.
	async function savePendingTransformsAsCopy(): Promise<boolean> {
		if (!path || !tfmCtl.hasPendingChanges) return true;
		try {
			const dest = await invoke<string | null>('pick_save_path', { defaultName: defaultEditedCopyName(path) });
			if (!dest) return false;
			await invoke('copy_file', { source: path, destination: dest });
			await tfmCtl.commitSave(dest);
			showMessageToast({ message: tWithFallback('preview.unsaved.saved_copy_ok' /* Saved edited copy. */) });
			return true;
		} catch (e) {
			showMessageToast({ message: tWithFallback('preview.unsaved.saved_copy_failed' /* Could not save edited copy. */) });
			return false;
		}
	}

	// 🔍 SEARCH: "preview exit guard" - central guard for close/next/prev when unsaved preview edits exist
	// Intent: All exit paths share identical behavior and avoid duplicating save/discard logic.
	async function guardUnsavedPreviewExit(action: () => void | Promise<void>, reason: string) {
		if (savedDrawingDocument) {
			const currentDrawingSnapshot = drawingCtl.serializeDocumentSnapshot();
			const hasChanges = hasUnsavedDrawingProjectChanges(currentDrawingSnapshot, savedDrawingDocument);
		if (hasChanges) {
				if (s?.showSaveChangesPreviewDialog === false) {
					revertUnsavedDrawingToSavedSnapshot();
				} else {
				const drawingChoice = await promptUnsavedDrawingProjectChoice();
				if (drawingChoice.choice === 'cancel') return;
				if (drawingChoice.choice === 'dont-save') {
					revertUnsavedDrawingToSavedSnapshot();
				} else {
					const saved = kind === 'image' && !isFilesUpProjectPath(path) && !projectBaseImagePath
						? await saveDrawingIntoCurrentImage(drawingChoice.destPath, { flattenBg: drawingChoice.flattenBg, saveEditableCopy: drawingChoice.saveEditableCopy })
						: await saveCurrentDrawingProject();
					if (!saved) return;
				}
				}
			}
		}

		if (kind !== 'image' || !tfmCtl.hasPendingChanges) {
			await action();
			return;
		}

		const choice = await promptUnsavedPreviewChoice();

		if (choice === 'cancel') return;
		if (choice === 'discard') {
			await tfmCtl.revertToOriginal();
			await action();
			return;
		}
		if (choice === 'save') {
			await tfmCtl.commitSave();
			if (tfmCtl.hasPendingChanges) {
				showMessageToast({ message: tWithFallback('preview.unsaved.save_failed' /* Could not save changes. */) });
				return;
			}
			await action();
			return;
		}
		if (choice === 'save-copy') {
			const ok = await savePendingTransformsAsCopy();
			if (!ok) return;
			await action();
		}
	}

	let pendingTreeImagePath: string | null = null;

	export async function followTreeImage(nextPath: string, replacePath = p3Actions.replacePreviewPath) {
		const currentPath = path;
		if (suspended || fromDocuments || !currentPath) return;
		if (kindOf(currentPath) !== 'image' || kindOf(nextPath) !== 'image') return;
		if (pendingTreeImagePath !== null) {
			pendingTreeImagePath = nextPath;
			return;
		}
		if (nextPath === currentPath) return;

		pendingTreeImagePath = nextPath;
		try {
			await guardUnsavedPreviewExit(() => {
				if (pendingTreeImagePath && !suspended && previewRootEl?.isConnected) {
					replacePath(currentPath, pendingTreeImagePath);
				}
			}, 'tree-focus');
		} finally {
			pendingTreeImagePath = null;
		}
	}

	let confirmOfficeClose = $state(false);
	async function finishOfficeClose(choice: 'save' | 'discard'): Promise<boolean> {
		const actions = officeActions;
		const closingPath = path;
		if (!actions || !await actions.resolveClose(choice)) return false;
		if (path !== closingPath || !confirmOfficeClose) return false;
		confirmOfficeClose = false;
		closeCurrentPreview();
		return true;
	}

	export function closeCurrentPreview() {
		if (confirmOfficeClose) return;
		if (docExt === 'odt' && officeActions?.modified) {
			confirmOfficeClose = true;
			return;
		}
		void guardUnsavedPreviewExit(onclose ?? (() => p3Actions.closePreview()), 'close');
	}

	function backFromPreview() {
		if (!onback) return;
		const navigateBack = onback;
		void guardUnsavedPreviewExit(() => {
			if (kind === 'pdf' && $pdfFullModeStore.visible) closePdfFullMode();
			navigateBack();
		}, 'back');
	}

	// 🔍 SEARCH: "enhance staged source" - render current preview transforms into in-memory image for Enhance panel
	// Intent: Enhance must start from what user currently sees (unsaved flip/rotate/straighten), not stale disk pixels.
	async function buildEnhanceSourceUrl(): Promise<string | null> {
		if (!url || kind !== 'image') {
			return null;
		}
		if (!tfmCtl.hasPendingChanges || !imgEl || imgEl.naturalWidth <= 0 || imgEl.naturalHeight <= 0) {
			return url;
		}

		try {
			const natW = imgEl.naturalWidth;
			const natH = imgEl.naturalHeight;
			const canvas = document.createElement('canvas');
			canvas.width = natW;
			canvas.height = natH;
			const ctx = canvas.getContext('2d');
			if (!ctx) {
				return url;
			}

			ctx.save();
			ctx.translate(natW / 2, natH / 2);
			ctx.scale(tfmCtl.flipH ? -1 : 1, tfmCtl.flipV ? -1 : 1);
			if (tfmCtl.viewRotation) ctx.rotate((tfmCtl.viewRotation * Math.PI) / 180);
			if (tfmCtl.straightenAngle) ctx.rotate((tfmCtl.straightenAngle * Math.PI) / 180);
			ctx.drawImage(imgEl, -natW / 2, -natH / 2, natW, natH);
			ctx.restore();

			const staged = canvas.toDataURL('image/png');
			return staged;
		} catch (e) {
			return url;
		}
	}

	async function openEnhanceFromCurrentPreview() {
		if (!path || kind !== 'image' || !url) {
			return;
		}
		const stagedUrl = await buildEnhanceSourceUrl();
		if (!stagedUrl) {
			return;
		}
		const kindLabel = stagedUrl.startsWith('data:') ? 'data-url' : (stagedUrl.startsWith('blob:') ? 'blob-url' : 'file-url');
		const shouldCarryBaseTransform = tfmCtl.hasPendingChanges && kindLabel !== 'data-url';
		const baseTransformCss = shouldCarryBaseTransform ? tfmCtl.cssTransformStyle : 'none';
		openEnhancePanel({ imageUrl: stagedUrl, imagePath: path, baseTransformCss });
	}

	async function applyCrop(rect: CropRectLocal) {
		if (!path) return;
		if (cropApplyInFlight) {
			return;
		}
		const cropPath = path; // snapshot — immune to reactive path changes
		const wf = ++cropWorkflowSeq;
		activeCropWorkflowId = wf;
		cropViewSnapshot = {
			zoom: zoomCtl.zoom,
			defaultZoom: zoomCtl.defaultZoom,
			scrollLeft: imgContainerEl?.scrollLeft ?? 0,
			scrollTop: imgContainerEl?.scrollTop ?? 0,
			viewportW: imgContainerEl?.clientWidth ?? 0,
			viewportH: imgContainerEl?.clientHeight ?? 0,
			cropRect: { x: rect.x, y: rect.y, w: rect.w, h: rect.h }
		};
		cropApplyInFlight = true;
		suspendAutoFit = true;
		// Suppress watcher refresh — crop overwrites same file, no tree change needed
		suppressWatcherRefresh([cropPath], 5000);
		try {
			const jobId = `crop-${Date.now()}-${Math.random().toString(36).slice(2, 10)}`;
			const eventName = `fu:crop:result:${jobId}`;
			activeCropJobId = jobId;

			if (cropJobUnlisten) {
				cropJobUnlisten();
				cropJobUnlisten = null;
			}

			cropJobUnlisten = await listen<CropJobResultPayload>(eventName, (event) => {
				const payload = event.payload;
				if (!payload || payload.job_id !== jobId) return;

				if (cropJobUnlisten) {
					cropJobUnlisten();
					cropJobUnlisten = null;
				}
				if (activeCropJobId === jobId) {
					activeCropJobId = null;
				}

				void (async () => {
					if (activeCropWorkflowId !== wf || path !== cropPath) {
						// Workflow superseded or user navigated away — discard result silently
						cropApplyInFlight = false;
						suspendAutoFit = false;
						cropViewSnapshot = null;
						activeCropWorkflowId = null;
						return;
					}

					if (!payload.ok || !payload.result) {
						cropApplyInFlight = false;
						suspendAutoFit = false;
						cropViewSnapshot = null;
						if (activeCropWorkflowId === wf) {
							activeCropWorkflowId = null;
						}
						const err = String(payload.error ?? 'crop_failed');
						if (err.includes('animated_not_supported')) notifyHint({ messageKey: 'crop.animated_not_supported' });
						else if (err.includes('locked')) notifyHint({ messageKey: 'crop.locked' });
						else notifyHint({ messageKey: 'crop.failed' });
						return;
					}

					const result = payload.result;
					if (result.warning === 'no_space_for_backup') {
						notifyHint({ messageKey: 'crop.no_space_for_backup' });
					}
					cropUndoInfo = { originalPath: result.output_path, backupPath: result.backup_path };
					cropLastAppliedRect = { x: rect.x, y: rect.y, w: rect.w, h: rect.h };
					cropRedoRect = null;
					notifyHint({ messageKey: 'crop.saved' });
					// File was overwritten — discard any pending rotate/flip CSS transforms
					tfmCtl.resetForNewPath();
					void reloadImageFast('crop-apply');
					skipNextReactiveReload = true;
					cropApplyInFlight = false;
					cropApplied = true;
					if (cropAutoCloseTimer) { clearTimeout(cropAutoCloseTimer); cropAutoCloseTimer = null; }
				})();
			});

			await invoke('crop_image_start', {
				req: { path: cropPath, x: rect.x, y: rect.y, w: rect.w, h: rect.h, mode: 'overwrite' },
				jobId
			});
		} catch (e) {
			if (cropJobUnlisten) {
				cropJobUnlisten();
				cropJobUnlisten = null;
			}
			activeCropJobId = null;
			cropApplyInFlight = false;
			suspendAutoFit = false;
			cropViewSnapshot = null;
			if (activeCropWorkflowId === wf) {
				activeCropWorkflowId = null;
			}
			const err = String(e);
			if (err.includes('animated_not_supported')) notifyHint({ messageKey: 'crop.animated_not_supported' });
			else if (err.includes('locked')) notifyHint({ messageKey: 'crop.locked' });
			else notifyHint({ messageKey: 'crop.failed' });
		}
	}

	async function undoCrop() {
		if (!cropUndoInfo) return;
		const redoRect = cropLastAppliedRect ? { ...cropLastAppliedRect } : null;
		if (cropAutoCloseTimer) { clearTimeout(cropAutoCloseTimer); cropAutoCloseTimer = null; }
		// Suppress watcher refresh — undo restores same file, no tree change needed
		suppressWatcherRefresh([cropUndoInfo.originalPath], 5000);
		try {
			await invoke('crop_undo', { originalPath: cropUndoInfo.originalPath, backupPath: cropUndoInfo.backupPath });
			cropUndoInfo = null;
			cropRedoRect = redoRect;
			suspendAutoFit = false;
			cropViewSnapshot = null;
			cropApplied = false;
			cropMode = false;
			// File was restored — discard any pending rotate/flip CSS transforms
			tfmCtl.resetForNewPath();
			reload();
		} catch {
			notifyHint({ messageKey: 'crop.failed' });
		}
	}

	async function redoCrop() {
		if (!cropRedoRect) return;
		const rect = { ...cropRedoRect };
		cropRedoRect = null;
		await applyCrop(rect);
	}

	async function deleteCurrentImage() {
		if (!path || isDeleting) return;
		if (isVirtualDraftPath(path)) {
			await guardUnsavedPreviewExit(() => p3Actions.closePreview(), 'delete-draft');
			return;
		}
		const deletedPath = path;
		const neighbors = imageNeighbors;
		if (showImageTrash) {
			if (!canTrashImage || $imageTrashBusy) return;
			isDeleting = true;
			try {
				if (await trashImage(deletedPath)) await navigateAfterDelete(deletedPath, true, neighbors);
			} finally {
				isDeleting = false;
			}
			return;
		}
		isDeleting = true;
		const fileName = deletedPath.split(/[/\\]/).pop() ?? null;
		const summary: DeleteSelectionSummary = {
			paths: [deletedPath],
			fileCount: 1,
			folderCount: 0,
			firstFileName: fileName,
			firstFolderName: null
		};
		try {
			const outcome = await runDeleteWorkflow({
				summary,
				forceDeleteForever: false,
				context: { getNodeFromCache: () => undefined }
			});
			if (outcome.outcome === 'deleted') {
				await navigateAfterDelete(deletedPath, true, neighbors);
			}
		} finally {
			isDeleting = false;
		}
	}

	async function undoDeletedImage() {
		const restoredPath = await undoImageTrash();
		if (restoredPath && imagePreviewEmpty && previewRootEl?.isConnected) {
			p3Actions.openPreview(restoredPath);
		}
	}

	async function redoDeletedImage() {
		if (isDeleting || imageEditPending) return;
		const currentPath = path;
		const neighbors = imageNeighbors;
		isDeleting = true;
		try {
			const deletedPath = await redoImageTrash();
			if (deletedPath && currentPath === deletedPath) await navigateAfterDelete(deletedPath, true, neighbors);
		} finally {
			isDeleting = false;
		}
	}

	async function navigateAfterDelete(deletedPath: string, fromPreview = false, neighbors = imageNeighbors) {
		const dockedImage = $p3PreviewPath === deletedPath && kindOf(deletedPath) === 'image';
		let nextPath: string | undefined;
		try {
			if (dockedImage) {
				nextPath = (await p3Actions.findImageAfterDelete(deletedPath, neighbors))?.path;
			} else {
				const parentDir = imageParentFolder(deletedPath);
				const files = (parentDir ? await listDir(parentDir, 'P3') : [])
					.filter((file) => file.kind !== 'folder' && kindOf(file.path) !== 'unknown')
					.sort((a, b) => naturalCompare(a.name, b.name));
				nextPath = selectFileAfterDelete(files, deletedPath, neighbors)?.path;
			}
		} catch (err) {
			console.error('[P3-Preview] navigateAfterDelete error:', err);
			return;
		}
		if (path !== deletedPath || !previewRootEl?.isConnected) return;
		if (dockedImage) {
			p3Actions.finishImageDelete(deletedPath, nextPath, fromPreview);
		} else if (nextPath) {
			p3Actions.openPreview(nextPath);
		} else {
			noMoreFiles = true;
			p3Actions.clearPreviewFile();
		}
	}

	// 🔍 SEARCH: "preview resize saved listener" - reload preview on overwrite save from resize popup
	// Intent: Same-file resize save must refresh dimensions/metadata immediately, without full panel refresh.
	onMount(() => {
		const handleResizeSaved = (e: Event) => {
			const custom = e as CustomEvent<{ sourcePath?: string; destPath?: string; overwrite?: boolean; opId?: string; startedAtMs?: number }>;
			const detail = custom?.detail;
			if (!detail?.overwrite || !detail.destPath || !path) return;
			const normalize = (p: string) => p.toLowerCase().replace(/[\\/]+$/, '');
			if (normalize(detail.destPath) !== normalize(path)) return;
			const lagMs = detail.startedAtMs ? Math.max(0, Date.now() - detail.startedAtMs) : -1;
			forceResizeZoomPolicy = true;
			reload();
		};
		window.addEventListener('filesup:preview-resize-saved', handleResizeSaved);
		return () => window.removeEventListener('filesup:preview-resize-saved', handleResizeSaved);
	});

	// 🔍 SEARCH: "preview deletion navigation" - navigate to next file when current file is deleted
	// Intent: If user deletes current preview file from P2 panel, auto-advance to next file instead of showing error
	onMount(() => {
		// Subscribe to deletedItems store to detect when current preview file is deleted
		const unsubscribe = deletedItems.subscribe((deleted) => {
			if (path && !isDeleting && deletedItems.isDeleted(path, deleted)) {
				void navigateAfterDelete(path);
			}
		});
		
		return unsubscribe;
	});
</script>

<svelte:window onkeydown={handlePreviewKeydown} onkeyup={handlePreviewKeyup} />

{#snippet backButton()}
	{#if onback && (imagePreviewEmpty || kind === 'image' || kind === 'text' || kind === 'pdf' || kind === 'docx' || kind === 'officeDoc')}
		<ArrowBtn id={`${instanceId}-back`} label={$uiText('system.go_back', 'Go back')}
			direction="left" class="shrink-0" onclick={backFromPreview} />
	{/if}
{/snippet}

{#snippet siblingArrow(direction: 1 | -1, floating: boolean)}
	{@const previous = direction === -1}
	{#if kind !== 'image' || (previous ? imageNeighbors?.previous : imageNeighbors?.next)}
		{@const shortLabel = previous ? $uiText('system.previous', 'Previous') : $uiText('system.next', 'Next')}
		{@const fileLabel = previous ? $uiText('ui.common.previous_file', 'Previous file') : $uiText('ui.common.next_file', 'Next file')}
		{@const fileTitle = previous ? $uiText('ui.p3.previous_file', 'Previous file (←)') : $uiText('ui.p3.next_file', 'Next file (→)')}
		<button
			type="button"
			class={floating
				? `btn btn-circle absolute top-1/2 -translate-y-1/2 z-30 pointer-events-auto bg-base-100/75 hover:bg-base-100 backdrop-blur border border-base-300/60 shadow-lg w-9 h-9 min-h-0 p-0 ${previous ? 'left-3' : 'right-3'}`
				: 'btn btn-xs btn-ghost rounded-sm px-1.5 border-l border-base-300'}
			onclick={() => {
				if (kind === 'image') previewRootEl?.focus({ preventScroll: true });
				navigatePreviewSibling(direction);
			}}
			title={kind === 'image' ? shortLabel : fileTitle}
			aria-label={kind === 'image' ? shortLabel : fileLabel}
		>
			<svg class={floating ? 'w-4 h-4' : 'w-3.5 h-3.5'} viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width={floating ? 2 : 2.5} aria-hidden="true">
				<polyline points={previous ? '15 18 9 12 15 6' : '9 18 15 12 9 6'} />
			</svg>
		</button>
	{/if}
{/snippet}

{#snippet imageFileActions()}
	<ImageTrashHistoryButtons id={instanceId} disabled={isDeleting} redoDisabled={imageEditPending}
		onundo={undoDeletedImage} onredo={redoDeletedImage} />
	<ImageTrashButton id={`${instanceId}-trash-image`} disabled={isDeleting || $imageTrashBusy || !canTrashImage}
		onclick={deleteCurrentImage} />
{/snippet}

<!-- 🔍 SEARCH: "image full mode root" - fixed, top/left/right 0 + bottom-[25px] z-[200] when previewFullMode=true;
     CSS only, no remount. Applies to image AND text/code (txt/md/code) previews; CodeMirror remeasures via
     its ResizeObserver. bottom-[25px] = app status bar height (24px + 1px border, AppLayout z-700 paints
     above z-[200]) so this overlay's own status bar (zoom cluster) stays fully visible in full mode. -->
<!-- CRITICAL: style="-webkit-app-region: no-drag" prevents Tauri window drag bleeding through the fixed overlay -->
<div
	class={previewFullMode
		? 'fixed left-0 top-0 right-0 bottom-[25px] z-[200] flex flex-col overflow-hidden bg-base-200'
		: 'flex flex-col h-full'}
	style={previewFullMode ? '-webkit-app-region: no-drag' : undefined}
	tabindex="-1"
	bind:this={previewRootEl}
>
	<!-- 🔍 SEARCH: "image full mode header" - exit full screen + file name + close preview (pdf full mode pattern) -->
	{#if previewFullMode || imagePreviewEmpty}
		<!-- 🔍 SEARCH: "image full mode header" - filename left; exit full screen + close preview on the
		     RIGHT (exit immediately before ✕, mirroring the toolbar's fullscreen-then-close order). -->
		<div class="flex items-center gap-1 px-2 py-1.5 bg-base-300 border-b border-base-300 shrink-0 min-w-0 h-10">
			{@render backButton()}
			<div class="flex-1 text-center text-xs text-base-content/70 truncate min-w-0 font-mono" title={path ?? ''}>
				{path ? (path.startsWith('untitled:/') ? path.split('/').pop() : path.split(/[/\\]/).pop()) : ''}
			</div>
			{#if path}<ConverterEntry {path} />{/if}
			<!-- 🔍 SEARCH: "full mode render toggle" - Source/Preview/Split also reachable from
			     the full-mode header (PreviewToolbar is hidden in full mode). -->
			{#if kind === 'text' && text !== null}
				<RenderModeToggle mode={previewLayout} onSelect={setPreviewLayout} />
			{/if}
			{#if showImageTrash}{@render imageFileActions()}{/if}
			{#if previewFullMode}
			<button
				class="btn btn-xs btn-ghost rounded px-2 opacity-60 hover:opacity-100"
				onclick={() => (previewFullMode = false)}
				title={$uiText("ui.common.exit_full_screen", "Exit full screen")}
				aria-label={$uiText("ui.common.exit_full_screen", "Exit full screen")}
			>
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
			</button>
			{/if}
			{#if showCloseButton}
				<PanelCloseButton onclick={closeCurrentPreview} />
			{/if}
		</div>
	{/if}
	<!-- ─── Action toolbar ────────────────────────────────────────────────── -->
	{#if path && kind !== 'pdf' && !previewFullMode}
		<PreviewToolbar
			{path}
			{kind}
			leading={backButton}
			fileActions={showImageTrash ? imageFileActions : undefined}
			{url}
			isProjectPreview={kind === 'flsup' || !!drawingProjectSavePath}
			{projectDirty}
			zoomCtl={zoomCtl}
			tfmCtl={tfmCtl}
			canShowImageViewport={canShowImageViewport(kind, url, projectBaseImagePath)}
			canDraw={canDrawOnPreview(kind, url, projectBaseImagePath)}
			canSaveDrawingImage={canOverwriteDrawingImage(kind, path) && !isFilesUpProjectPath(path)}
			canSaveDrawingProject={canDrawOnPreview(kind, url, projectBaseImagePath)}
				boundsEl={previewRootEl}
				fullMode={previewFullMode}
				onToggleFullMode={() => (previewFullMode = !previewFullMode)}
				onOpenSearch={text !== null && useCodeEditor ? () => codeEditorRef?.toggleFindWidget() : undefined}
				searchOpen={text !== null && useCodeEditor && findOpen}
				onToggleSections={(kind === 'text' && text !== null && useCodeEditor) ||
					((kind === 'docx' || kind === 'officeDoc') && officeActions?.layout === 'preview' && officeStatus?.pageCount)
					? toggleSections : undefined}
				sectionsOpen={sectionsOpen}
				renderMode={kind === 'text' && text !== null ? previewLayout : null}
				onSetRenderMode={setPreviewLayout}
				{canUseNavigator}
			{navPinned}
			{cropMode}
			{drawMode}
			{cropApplied}
			{isDeleting}
			undoEnabled={cropMode ? !!cropUndoInfo : (drawMode ? drawingCtl.canUndo : (cropUndoInfo ? true : (drawingImageUndoInfo ? true : undefined)))}
			redoEnabled={cropMode ? !!cropRedoRect : (drawMode ? drawingCtl.canRedo : (cropRedoRect ? true : (drawingImageRedoInfo ? true : undefined)))}
			onUndoAction={cropUndoInfo ? (() => { void undoCrop(); }) : (drawMode ? (() => { drawingCtl.undo(); }) : (drawingImageUndoInfo ? (() => { void undoSavedDrawingImage(); }) : undefined))}
			onRedoAction={cropRedoRect ? (() => { void redoCrop(); }) : (drawMode ? (() => { drawingCtl.redo(); }) : (drawingImageRedoInfo ? (() => { void redoSavedDrawingImage(); }) : undefined))}
			srcWidth={metadata?.width ?? 0}
			srcHeight={metadata?.height ?? 0}
			srcFilesize={metadata?.size ?? 0}
			srcDpi={metadata?.dpi ?? 300}
			bind:showResize
			onNavPin={() => { if (canUseNavigator) navPinned = !navPinned; }}
			onCropToggle={() => {
				exitDrawMode();
				if (cropAutoCloseTimer) { clearTimeout(cropAutoCloseTimer); cropAutoCloseTimer = null; }
				cropMode = !cropMode;
				cropApplied = false;
			}}
			onDrawToggle={toggleDrawMode}
			onSaveDrawingImage={() => { void saveDrawingImageFromMenu(); }}
			onSaveDrawingProject={() => { void openDrawingSaveChangesDialog(); }}
			onSaveDrawingImageCopy={() => { drawingSaveCopyOpen = true; }}
			drawingController={drawingCtl}
			onEnhanceOpen={openEnhanceFromCurrentPreview}
			onDelete={deleteCurrentImage}
				codeDirty={(!!path && dirtyFiles.isDirty(path, $dirtyFiles)) || !!officeActions?.modified}
				onSaveCode={officeActions ? officeActions.save : saveCodeFile}
				canSaveCode={!officeActions && kind === 'text' && text !== null && !!path && !isVirtualDraftPath(path)}
				onSaveCodeCopy={() => { textSaveCopyOpen = true; }}
				officeActions={kind === 'docx' || kind === 'officeDoc' ? officeActions : null}
			onOpenExternally={openExternally}
			onOpenNewWindow={openInNewWindow}
			onReveal={revealInFolder}
			onOpenNewDialog={() => { showNewFileDialog = true; }}
			onReload={reload}
			onClose={closeCurrentPreview}
			{showCloseButton}
			onCloseCrop={() => {
				exitDrawMode();
				if (cropAutoCloseTimer) { clearTimeout(cropAutoCloseTimer); cropAutoCloseTimer = null; }
				cropMode = false;
				cropApplied = false;
			}}
			onRootEl={(el) => (docToolbarEl = el)}
		>
			{#snippet center()}
				<!-- 🔍 SEARCH: "doc zoom dock toolbar" - txt zoom bar while docked toolbar-center -->
				{#if kind === 'text' && text !== null}
					<DocZoomDock host="toolbar" toolbarEl={docToolbarEl} statusbarEl={docStatusBarEl}>
						{@render docControls()}
					</DocZoomDock>
				{/if}
			{/snippet}
		</PreviewToolbar>
	{/if}

	<SaveDialog
		id="office-save-dialog"
		bind:open={confirmOfficeClose}
		filename={path?.split(/[\\/]/).pop() ?? ''}
		onconfirm={finishOfficeClose}
	/>
	<NewFileDialog
		open={showNewFileDialog}
		onclose={() => { showNewFileDialog = false; }}
			oncreate={(detail) => { openNewCanvasDraft(detail); }}
	/>
	<!-- 🔍 SEARCH: "text save as copy host" - File menu → Save As Copy for CM text; reads the current draft from dirtyFiles.
	     Mounts only while open (same pattern as the pdf Save Copy dialog) so the flag can never go stale. -->
	{#if textSaveCopyOpen && path}
	<TextSaveCopy
		bind:open={textSaveCopyOpen}
		{path}
		getContent={() => { const p = path; if (!p) return ''; return dirtyFiles.peek(p)?.content ?? liveText ?? text ?? ''; }}
	/>
	{/if}
	<!-- 🔍 SEARCH: "drawing save as copy host" - File menu → Save As Copy for drawing images.
	     Mounts only while open (same pattern as the CM text host) so the flag can never go stale. -->
	{#if drawingSaveCopyOpen && path && kind === 'image'}
	<DrawingSaveCopy
		bind:open={drawingSaveCopyOpen}
		{path}
		onsave={(destination, targetFormat) => { void saveDrawingImageCopyAs(destination, targetFormat); }}
	/>
	{/if}

	<!-- ─── Viewer area ───────────────────────────────────────────────────── -->
	<!-- bind:clientWidth/clientHeight feed the Two-Pages "panel too narrow" fallback + Fit to Width/Height. -->
	<div class="flex-1 overflow-hidden min-h-0" bind:clientWidth={viewerWidth} bind:clientHeight={viewerHeight}>
		{#snippet loadingPreview()}
			<div class="flex h-full items-center justify-center gap-2 text-sm" role="status">
				<span class="loading loading-spinner loading-sm" aria-hidden="true"></span>
				{$uiText("ui.p3.loading_preview" /* Loading preview… */, "Loading preview…")}
			</div>
		{/snippet}
		{#snippet previewLoadError()}
			<p class="p-4 text-sm text-error" role="alert">{$uiText("ui.common.preview_load_failed", "Could not load the preview.")}</p>
		{/snippet}
		{#if !path}
			<div class="h-full flex items-center justify-center text-base-content/60">
				{#if noMoreFiles || imagePreviewEmpty}
					<div class="text-center">
						<div class="text-4xl mb-4">🗂️</div>
						{#if imagePreviewEmpty}
							<div class="font-medium">{$uiText('preview.noMoreImages', 'No more images in this folder')}</div>
						{:else}
							<div class="font-medium">{$uiText("ui.common.no_more_files", "No more files in this folder")}</div>
							<div class="text-sm mt-1 opacity-70">{$uiText("ui.common.no_preview_files", "All previewable files have been removed.")}</div>
						{/if}
					</div>
				{:else}
					<div class="text-center">
						<div class="text-4xl mb-4">👁️</div>
						<div class="font-medium">{$uiText("ui.common.select_file", "Select file to preview.")}</div>
					</div>
				{/if}
			</div>
		{:else if imageLoadFailed}
			<div class="relative grid h-full">
				<ImagePreviewError />
				{@render siblingArrow(-1, true)}
				{@render siblingArrow(1, true)}
			</div>
		{:else if error}
			{#if kind === 'flsup'}
				<div class="p-4 space-y-3">
					<div class="text-error font-medium">{$uiText("ui.p3.project_preview_error" /* Project Preview Error */, "Project Preview Error")}</div>
					<div class="text-sm">{projectLoadError ?? error}</div>
					{#if projectMissingBaseImagePath}
						<div class="text-xs font-mono opacity-80 break-all">{projectMissingBaseImagePath}</div>
					{/if}
					<div class="text-xs opacity-70">
						{$uiText("ui.p3.filesup_project_previews_currently_require_an_image_ba" /* FilesUp project previews currently require an image-backed base file that still exists on disk. */, "FilesUp project previews currently require an image-backed base file that still exists on disk.")}
					</div>
					<div class="flex gap-2">
						<button class="btn btn-sm" onclick={openExternally}>{$uiText("ui.p3.open_project_externally" /* Open Project Externally */, "Open Project Externally")}</button>
						<button class="btn btn-sm btn-primary" onclick={relinkMissingProjectBaseImage}>{$uiText("ui.p3.relink_image" /* Relink Image… */, "Relink Image…")}</button>
						<button class="btn btn-sm" onclick={revealProjectAssetLocation}>{$uiText("ui.p3.show_asset_folder" /* Show Asset Folder */, "Show Asset Folder")}</button>
						{#if projectMissingBaseImagePath}
							<button class="btn btn-sm" onclick={copyMissingProjectBasePath}>{$uiText("ui.p3.copy_missing_path" /* Copy Missing Path */, "Copy Missing Path")}</button>
						{/if}
						<button class="btn btn-sm" onclick={reload}>{$uiText("ui.p3.try_again" /* Try Again */, "Try Again")}</button>
					</div>
				</div>
			{:else}
				<!-- generic errors handled via snackbar + closePreview in $effect -->
			{/if}
		{:else if canShowImageViewport(kind, url, projectBaseImagePath)}
			<!-- ─── Image viewer ───────────────────────────────────────── -->
			<div class="w-full h-full relative overflow-hidden flex flex-col">
				{#if workspaceRulersVisible}
					<WorkspaceRulers
						containerEl={imgContainerEl}
						imageEl={imgEl}
						natW={zoomCtl.natW}
						natH={zoomCtl.natH}
						zoom={zoomCtl.zoom}
						controller={drawingCtl}
					/>
				{/if}
				<!-- 🔍 SEARCH: "crop viewport stability" - keep horizontal layout stable during crop ratio changes -->
				<!-- Intent: Reserve scrollbar gutter and avoid left-right image jump when overlay handles/toggles affect overflow metrics. -->
				<!-- Scroll container: flex centre when image fits, scrolls when it overflows -->
				<div class="flex-1 overflow-auto min-h-0"
					role="application"
					aria-label={$uiText("ui.p3.image_viewer" /* Image viewer */, "Image viewer")}
					style={`${isPanning && !cropMode ? 'cursor:grabbing;' : (isHandPanActive() && !cropMode ? 'cursor:grab;' : '')}scrollbar-gutter: stable both-edges;background-color:${imageWorkspaceBgColor};`}
					onwheel={handleWheelZoom}
					onpointerdown={!cropMode ? handlePointerDown : undefined}
					onpointermove={!cropMode ? handlePointerMove : undefined}
					onpointerup={!cropMode ? handlePointerUp : undefined}
						oncontextmenu={(e) => {
							if (drawMode) { e.preventDefault(); return; }
							if (isPanning) { e.preventDefault(); return; }
							e.preventDefault();
							ctxMenuX = e.clientX;
							ctxMenuY = e.clientY;
							showCtxMenu = true;
						}}
					bind:this={imgContainerEl}
				>
					<!-- Centring wrapper: vertically + horizontally centres when image < viewport -->
					<div
						class="min-h-full min-w-full w-fit flex items-center justify-center"
						style={workspaceRulersVisible ? `padding-top:${WORKSPACE_RULER_SIZE}px;padding-left:${WORKSPACE_RULER_SIZE}px;` : ''}
					>
						<div
							class={`relative overflow-hidden select-none image-preview-surface ${imageHasTransparency ? 'image-preview-surface--checker' : ''}`}
							role="group"
							aria-label={$uiText("ui.p3.image_surface" /* Image surface */, "Image surface")}
							onselectstart={(e) => e.preventDefault()}
							ondblclick={(e) => {
								e.preventDefault();
								window.getSelection()?.removeAllRanges();
							}}
							style={zoomCtl.natW
								? `width:${Math.round(zoomCtl.natW * zoomCtl.zoom)}px;height:${Math.round(zoomCtl.natH * zoomCtl.zoom)}px;background-color:${imageSurfaceBgColor};border:1px solid rgba(15,23,42,0.22);box-shadow:0 8px 24px rgba(2,6,23,0.16);`
								: `max-width:100%;background-color:${imageSurfaceBgColor};border:1px solid rgba(15,23,42,0.22);box-shadow:0 8px 24px rgba(2,6,23,0.16);`}
						>
							<img
								bind:this={imgEl}
								src={url}
								alt=""
								draggable={false}
								style={`display:block;width:100%;height:100%;max-width:none;transform:${tfmCtl.cssTransformStyle};transform-origin:center;opacity:${drawingCtl.hasBitmapEdits ? 0 : 1};`}
								class="shrink-0 select-none"
								loading="eager"
								decoding="sync"
								onerror={onImageError}
							/>
							{#if cropMode && zoomCtl.natW > 0}
								<CropOverlay
									bind:this={cropOverlayRef}
									zoom={zoomCtl.zoom}
									natW={zoomCtl.natW}
									natH={zoomCtl.natH}
									applied={cropApplied}
									onApply={(rect) => applyCrop(rect)}
									onCancel={() => {
										if (cropAutoCloseTimer) { clearTimeout(cropAutoCloseTimer); cropAutoCloseTimer = null; }
										cropMode = false; cropApplied = false;
									}}
									onUndo={undoCrop}
								/>
							{/if}
							{#if canDrawOnPreview(kind, url, projectBaseImagePath) && (drawMode || hasDrawingOverlayContent)}
								{#await import('./drawing/drawing-canvas.svelte') then { default: DrawingCanvas }}
									<DrawingCanvas
										controller={drawingCtl}
										active={drawMode}
										imageEl={imgEl}
										spacePanHeld={isHandPanActive()}
										panActive={isPanning}
										onGradientApplied={() => {
											void promptSaveAfterGradientApply();
										}}
									/>
								{/await}
								{#if drawMode}
									{#if drawToolbarVisible}
										{#await import('./drawing/drawing-toolbar-v2.svelte') then { default: DrawingToolbarV2 }}
											<DrawingToolbarV2
												controller={drawingCtl}
												anchorEl={imgEl}
												stylePopupAnchorX={stylePopupAnchorX}
												stylePopupAnchorY={stylePopupAnchorY}
												stylePopupOpenSignal={stylePopupOpenSignal}
												showStylePopup={drawingInspectorTab === 'style'}
												showStructureTab={canShowStructureInspectorTab}
												onOpenStyleTab={() => { drawingInspectorTab = 'style'; }}
												onOpenStructureTab={() => {
													if (!canShowStructureInspectorTab) return;
													drawingInspectorTab = 'structure';
												}}
												onClose={() => { drawToolbarVisible = false; }}
											/>
										{/await}
									{/if}
									{#if drawingInspectorTab === 'structure' && canShowStructureInspectorTab}
										{#await import('./drawing/drawing-objects-panel.svelte') then { default: DrawingObjectsPanel }}
											<DrawingObjectsPanel
												controller={drawingCtl}
												anchorEl={imgEl}
												initialX={stylePopupAnchorX}
												initialY={stylePopupAnchorY + 20}
												onOpenStyleTab={() => { drawingInspectorTab = 'style'; }}
												onPositionChange={handleObjectsPanelPosition}
											/>
										{/await}
									{/if}
								{/if}
							{/if}
							{#if drawingCtl.isUserGridOn && usesImageWorkspaceSurface(kind, projectBaseImagePath) && zoomCtl.natW > 0}
								<WorkspaceGrid
									natW={zoomCtl.natW}
									natH={zoomCtl.natH}
									gridSize={drawingCtl.gridSize}
									majorEvery={drawingCtl.gridMajorEvery}
									showMinor={drawingCtl.gridShowMinor}
									minorColor={drawingCtl.gridMinorColor}
									majorColor={drawingCtl.gridMajorColor}
									minorLineWidth={drawingCtl.gridMinorLineWidth}
									minorLineType={drawingCtl.gridMinorLineType}
									minorOpacity={drawingCtl.gridMinorOpacity}
									majorLineWidth={drawingCtl.gridMajorLineWidth}
									majorLineType={drawingCtl.gridMajorLineType}
									majorOpacity={drawingCtl.gridMajorOpacity}
									centerLineWidth={drawingCtl.gridCenterLineWidth}
									centerLineType={drawingCtl.gridCenterLineType}
									centerLineColor={drawingCtl.gridCenterLineColor}
									centerLineOpacity={drawingCtl.gridCenterLineOpacity}
									offsetX={drawingCtl.gridOffsetX}
									offsetY={drawingCtl.gridOffsetY}
									gridType={drawingCtl.gridIsometricType}
									zoom={zoomCtl.zoom}
								/>
							{/if}
							{#if workspaceRulersVisible && drawingCtl.guidesVisible && zoomCtl.natW > 0}
								<WorkspaceGuides
									natW={zoomCtl.natW}
									natH={zoomCtl.natH}
									zoom={zoomCtl.zoom}
									controller={drawingCtl}
								/>
							{/if}
						</div>
					</div>
				</div>
				<!-- Straighten ruler (shown below image when open) -->
				{#if tfmCtl.straightenOpen && !drawMode}
					<StraightenRuler
						angle={tfmCtl.straightenAngle}
						onchange={(deg) => tfmCtl.setStraightenAngle(deg)}
						onclose={() => { tfmCtl.straightenOpen = false; tfmCtl.commitSave(); }}
					/>
				{/if}
				<NavigatorOverlay
					containerEl={imgContainerEl}
					imgEl={imgEl}
					natW={zoomCtl.natW}
					natH={zoomCtl.natH}
					zoom={zoomCtl.zoom}
					isPanning={isPanning}
					zoomToRegion={(x, y, w, h) => zoomCtl.zoomToRegion(x, y, w, h)}
					onSingleClick={handleNavigatorSingleClick}
					onDoubleClick={handleNavigatorDoubleClick}
					bind:pinned={navPinned}
				/>
				<!-- 🔍 SEARCH: "sibling nav arrows" - on-screen < > buttons beside the image to list previous/next file in folder -->
				<!-- Intent: Same previewSibling action as keyboard/toolbar nav; hidden while an edit mode owns the surface. -->
				{#if editMode === 'view' || editMode === 'zoom'}
					{@render siblingArrow(-1, true)}
					{@render siblingArrow(1, true)}
				{/if}
				<!-- 🔍 SEARCH: "full mode zoom pill" - floating − %readout ⌄ + zoom control under the image, image full screen only -->
				<!-- Intent: full screen hides the toolbar and the status-bar zoom cluster is tiny; this pill duplicates that cluster's
				     − / readout / preset-dropdown / + core verbatim so zoom limits + fit presets stay driven by zoomCtl (image size). -->
				{#if previewFullMode}
					<div class="absolute bottom-3 left-1/2 -translate-x-1/2 z-30 pointer-events-auto flex items-stretch bg-base-100/75 hover:bg-base-100 backdrop-blur border border-base-300/60 shadow-lg rounded-full py-0.5 text-xs">
						<!-- Decrease -->
						<button class="btn btn-xs btn-ghost rounded-full px-2"
							onclick={() => zoomCtl.setZoom(zoomCtl.zoom - 0.1)} disabled={zoomCtl.zoom <= 0.05} title={$uiText("ui.p3.zoom_out_wheel_2_ctrl_wheel_1" /* Zoom out (Wheel ±2% / Ctrl+Wheel ±1%) */, "Zoom out (Wheel ±2% / Ctrl+Wheel ±1%)")}>−</button>
						<!-- % display -->
						<div class="relative group border-l border-base-300/60 flex items-center" ondblclick={handleZoomReadoutDoubleClick} onkeydown={(e) => { if (e.key === 'Enter' || e.key === ' ') { e.preventDefault(); zoomCtl.fitToScreen(); } }} role="button" tabindex="0" aria-label={$uiText("ui.p3.zoom_readout_double_click_to_fit_screen" /* Zoom readout. Double-click to fit screen. */, "Zoom readout. Double-click to fit screen.")} title={$uiText("ui.p3.double_click_to_fit_screen_wheel_2_ctrl_wheel_or_touch" /* Double-click to fit screen. Wheel ±2%. Ctrl+Wheel or touchpad pinch ±1%. Shift++/Shift+- step zoom levels. Z+Click zooms in. Alt+Z+Click zooms out. */, "Double-click to fit screen. Wheel ±2%. Ctrl+Wheel or touchpad pinch ±1%. Shift++/Shift+- step zoom levels. Z+Click zooms in. Alt+Z+Click zooms out.")}>
							<span class="flex items-center justify-center px-2 min-w-[2.8rem] tabular-nums cursor-default select-none">
								{Math.round(zoomCtl.zoom * 100)}%
							</span>
						</div>
						<!-- Zoom dropdown -->
						<div class="dropdown dropdown-top dropdown-end">
							<button tabindex="0" class="btn btn-xs btn-ghost rounded-none px-1.5 border-l border-base-300/60" title={$uiText("ui.common.zoom_presets", "Zoom presets")} aria-label={$uiText("ui.common.zoom_presets", "Zoom presets")}>
								<svg class="w-3 h-3" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.5"><polyline points="6 15 12 9 18 15"/></svg>
							</button>
							<!-- svelte-ignore a11y_no_noninteractive_tabindex -->
							<ul tabindex="0" class="dropdown-content z-50 menu menu-xs p-1 shadow-lg bg-base-100 rounded-box w-40 border border-base-300 mb-1"
								onmouseleave={() => (document.activeElement as HTMLElement)?.blur()}>
								<li><button class="w-full text-left" onclick={() => { zoomCtl.fitToScreen(); (document.activeElement as HTMLElement)?.blur(); }}>{$uiText("ui.p3.fit_to_screen" /* Fit to Screen */, "Fit to Screen")}</button></li>
								<li><button class="w-full text-left" onclick={() => { zoomCtl.fitToWidth(); (document.activeElement as HTMLElement)?.blur(); }}>{$uiText("ui.p3.fit_to_width" /* Fit to Width */, "Fit to Width")}</button></li>
								<li><button class="w-full text-left" onclick={() => { zoomCtl.fitToHeight(); (document.activeElement as HTMLElement)?.blur(); }}>{$uiText("ui.p3.fit_to_height" /* Fit to Height */, "Fit to Height")}</button></li>
								<li><button class="w-full text-left" onclick={() => { zoomCtl.setZoom(0.5); (document.activeElement as HTMLElement)?.blur(); }}>50%</button></li>
								<li><button class="w-full text-left" onclick={() => { zoomCtl.setZoom(1); (document.activeElement as HTMLElement)?.blur(); }}>100%</button></li>
								<li><button class="w-full text-left" onclick={() => { zoomCtl.setZoom(1.5); (document.activeElement as HTMLElement)?.blur(); }}>150%</button></li>
								<li><button class="w-full text-left" onclick={() => { zoomCtl.setZoom(2); (document.activeElement as HTMLElement)?.blur(); }}>200%</button></li>
								<li><button class="w-full text-left" onclick={() => { zoomCtl.setZoom(2.5); (document.activeElement as HTMLElement)?.blur(); }}>250%</button></li>
								<li><button class="w-full text-left" onclick={() => { zoomCtl.setZoom(3); (document.activeElement as HTMLElement)?.blur(); }}>300%</button></li>
								<li><button class="w-full text-left" onclick={() => { zoomCtl.setZoom(4); (document.activeElement as HTMLElement)?.blur(); }}>400%</button></li>
								<li><button class="w-full text-left" onclick={() => { zoomCtl.setZoom(5); (document.activeElement as HTMLElement)?.blur(); }}>500%</button></li>
								<li><button class="w-full text-left" onclick={() => { zoomCtl.setZoom(7); (document.activeElement as HTMLElement)?.blur(); }}>700%</button></li>
							</ul>
						</div>
						<!-- Increase -->
						<button class="btn btn-xs btn-ghost rounded-full px-2"
							onclick={() => zoomCtl.setZoom(zoomCtl.zoom + 0.1)} disabled={zoomCtl.zoom >= 7} title={$uiText("ui.p3.zoom_in_wheel_2_ctrl_wheel_1" /* Zoom in (Wheel ±2% / Ctrl+Wheel ±1%) */, "Zoom in (Wheel ±2% / Ctrl+Wheel ±1%)")}>+</button>
						<!-- Fit | 100% -->
						<div class="self-center flex items-center border-l border-base-300/60 rounded-md overflow-hidden ml-0.5">
							<button
								class="btn btn-xs min-h-0 h-6 rounded-none rounded-l-md px-2 text-[11px] {zoomCtl.isAtFit ? 'btn-primary' : 'btn-ghost'}"
								onclick={() => zoomCtl.fitToScreen()} title={$uiText("ui.p3.fit_to_screen_ctrl_0" /* Fit to screen (Ctrl+0) */, "Fit to screen (Ctrl+0)")}>{$uiText("preview.docView.fit", "Fit")}</button>
							<button
								class="btn btn-xs min-h-0 h-6 rounded-none rounded-r-md px-2 text-[11px] {zoomCtl.isAt100 ? 'btn-primary' : 'btn-ghost'}"
								onclick={() => zoomCtl.setZoom(1)} title={$uiText("ui.p3.100_actual_size" /* 100% — actual size */, "100% — actual size")}>100%</button>
						</div>
					</div>
				{/if}
			</div>
		{:else if officePath}
			{@const filePath = officePath}
			{#if kind === 'docx' && filePath.toLowerCase().endsWith('.docm')}
				{#await import('./quickview/previewers/QuickDocx.svelte')}
					{@render loadingPreview()}
				{:then { default: QuickDocx }}
					<QuickDocx path={filePath} />
				{:catch}
					{@render previewLoadError()}
				{/await}
			{:else}
				{#await import('$lib/office-v1-2/office-preview.svelte')}
					{@render loadingPreview()}
				{:then { default: OfficePreview }}
					<OfficePreview
						path={filePath}
						exposeToolbar
						{sectionsOpen}
						bind:toolbarActions={officeActions}
						bind:statusBar={officeStatus}
					/>
				{:catch}
					{@render previewLoadError()}
				{/await}
			{/if}
		{:else if kind === 'video' && url}
			<div class="w-full h-full overflow-auto p-2">
				<video src={url} controls class="w-full h-full">
					<track kind="captions" src="" srclang="en" label={$uiText("ui.p3.no_captions_available" /* No captions available */, "No captions available")} />
					{$uiText("ui.p3.your_browser_does_not_support_video_playback" /* Your browser does not support video playback. */, "Your browser does not support video playback.")}
				</video>
			</div>
		{:else if kind === 'audio' && url}
			<div class="p-4">
				<audio src={url} controls class="w-full">{$uiText("ui.p3.your_browser_does_not_support_audio_playback" /* Your browser does not support audio playback. */, "Your browser does not support audio playback.")}</audio>
			</div>
		{:else if kind === 'pdf' && url}
			<!-- 🔍 SEARCH: "pdf workspace mount" - P3 PDF previews now render through the dedicated pdf-workspace feature shell -->
			<!-- CRITICAL for next agent: swap PdfCanvas internals to pdf.js without changing this P3 mount contract. -->
			{#if ($p3PdfViewer === 'v2' || fromDocuments) && path}
				<!-- 🔍 SEARCH: "pdf-v2 mount" - default PDF tree open now routes here; explicit "PDF Viewer 1" context menu access still keeps legacy PdfWorkspace available. -->
				{@const filePath = path}
				{#await import('$lib/features/pdf-js-v2/components/pdf-v2-workspace.svelte')}
					{@render loadingPreview()}
				{:then { default: PdfV2Workspace }}
					<PdfV2Workspace {filePath} {suspended} {showCloseButton} onClose={closeCurrentPreview} leading={backButton} />
				{:catch}
					{@render previewLoadError()}
				{/await}
			{:else}
				{@const srcUrl = pdfSrcUrl ?? url}
				{#await import('$lib/features/pdf-workspace/pdf-workspace.svelte')}
					{@render loadingPreview()}
				{:then { default: PdfWorkspace }}
					<PdfWorkspace
						{path}
						{srcUrl}
						commandDraft={$p3PdfCommandDraft}
						comparisonCandidatePath={pdfCompareCandidatePath}
						{pdfZoom}
						leading={backButton}
						onReveal={revealInFolder}
						onOpenExternally={openExternally}
						onOpenNewWindow={openInNewWindow}
						onReload={reload}
						onClose={showCloseButton ? closeCurrentPreview : undefined}
					/>
				{:catch}
					{@render previewLoadError()}
				{/await}
			{/if}
		{:else if html !== null}
			<div class="h-full overflow-auto bg-base-100">
				<article class="prose prose-base-content max-w-none p-4" style:font-family={fontFamily('preview')}>{@html html}</article>
			</div>
		{:else if text !== null}
			<!-- 🔍 SEARCH: "document view panes" - source pane (ALWAYS mounted: cursor,
			     selection, undo and the find widget survive Source/Preview/Split switches —
			     panes toggle via CSS, never {#if}) + preview pane + shared Resizer in Split.
			     CRITICAL for next agent: keep the CodeEditor outside {#if previewLayout}. -->
			<div class="w-full h-full flex min-h-0" role="presentation" oncontextmenu={(event) => {
				if (event.defaultPrevented || !path || !converter.targets(path).length) return;
				event.preventDefault();
				const target = event.target;
				const anchorEl = target instanceof HTMLElement ? target.closest<HTMLElement>('.cm-content') : null;
				converter.showMenu({
					paths: [path],
					anchorEl,
					point: event.clientX || event.clientY ? { x: event.clientX, y: event.clientY } : null,
					optionsInPreview: true
				});
			}}>
				<!-- 🔍 SEARCH: "sections panel mount" - left rail for CodeMirror text files; stays
				     visible across Source/Preview/Split switches (click drives the visible pane).
				     Edits ride the CodeEditor bridge (code-editor.svelte deleteLineRange/
				     insertLinesAfter) so undo + dirty-dot flow. -->
				{#if sectionsOpen && useCodeEditor}
					<SectionsPanel
						content={liveText ?? text}
						ext={extOf(path || '')}
						filePath={path}
						editable={textEditable}
						activeLine={sectionsActiveLine}
						pageSlices={useTextPages ? textPages : undefined}
						pageIndex={textPageIndex}
						onGotoLine={(line, index) => {
							if (previewLayout !== 'preview') codeEditorRef?.scrollToLine(line);
							if (previewLayout !== 'source') renderedPreviewRef?.goToLine(line, useTextPages ? index : undefined);
						}}
						onDeleteLines={(a, b) => codeEditorRef?.deleteLineRange(a, b)}
						onInsertLines={(line, insert) => codeEditorRef?.insertLinesAfter(line, insert)}
					/>
				{/if}
				<div
					bind:this={sourcePaneEl}
					class="h-full min-w-[160px] {previewLayout === 'preview'
						? 'hidden'
						: previewLayout === 'split'
							? 'shrink-0'
							: 'flex-1'}"
					style={previewLayout === 'split' ? 'flex: 0 0 50%;' : ''}
				>
					{#if useCodeEditor}
						{#if textLocked}<LockStatus readOnly="possible" />{/if}
						<CodeEditor
						bind:this={codeEditorRef}
						onFindOpenChange={(v) => (findOpen = v)}
						onCursorLineChange={(line) => (sectionsActiveLine = line)}
						onVisibleLineChange={(line) => {
							if (previewLayout !== 'preview') sectionsActiveLine = line;
						}}
						findAnchorEl={previewRootEl}
						content={text}
						fileExtension={extOf(path || '')}
						readOnly={!textEditable}
						onChange={onCodeChange}
						onSave={saveCodeFile}
						fontSize={Math.round(defaultFontPx * sourceZoom * 10) / 10}
					/>
				{:else}
					<div class="w-full h-full overflow-auto bg-base-100">
						<pre class="p-3 text-sm whitespace-pre-wrap font-mono h-full text-base-content" style:font-family={fontFamily('text')} style:font-size="{(defaultFontPx * sourceZoom).toFixed(1)}px">{text}</pre>
					</div>
				{/if}
				</div>
				{#if previewLayout !== 'source'}
					{#if previewLayout === 'split'}
						<Resizer direction="vertical" />
					{/if}
				<div class="h-full flex-1 min-w-[160px]" bind:this={previewPaneEl}>
					<RenderedPreview
							bind:this={renderedPreviewRef}
							ext={extOf(path || '')}
							source={liveText ?? text}
							assetSrc={docAssetSrc}
							path={path}
							viewMode={effectiveDocViewMode}
							onPages={(pages) => (textPages = pages)}
							onPageChange={(index) => (textPageIndex = index)}
							onVisibleLineChange={(line) => (sectionsActiveLine = line)}
							zoom={docZoom}
							live={textEditable}
						/>
				</div>
			{/if}
		</div>
	{/if}
	</div>

	<!-- 🔍 SEARCH: "doc view controls snippet" - single source for the txt Normal/Single/Two +
	     − slider % cluster; rendered by DocZoomDock in all three dock slots (toolbar center,
	     status bar center, status bar right — see doc-zoom-dock.svelte). -->
	{#snippet docControls()}
		<DocViewControls
			viewMode={effectiveDocViewMode}
			zoom={docZoom}
			showPages={docPaginatable && previewLayout !== 'source'}
			twoPagesDisabled={twoPagesDisabled}
			onSelectMode={setDocViewMode}
			onZoom={setDocZoom}
			onFitWidth={() => docFitZoom('w')}
			onFitHeight={() => docFitZoom('h')}
		/>
	{/snippet}

	<!-- ─── Status bar ───────────────────────────────────────────────────── -->
	{#if path && metadata && !error && kind !== 'pdf'}
		<div bind:this={docStatusBarEl} class="relative shrink-0 flex items-center px-3 py-1 border-t border-base-300 bg-base-200 text-xs text-base-content/80 font-mono">
			{#if kind === 'text' && text !== null}
				<!-- 🔍 SEARCH: "doc zoom dock statusbar-center" - center slot (renders only while
				     docked there; wrapper pointer-events-none keeps the row clickable).
				     NO translate centering — a transformed ancestor breaks position:fixed
				     in doc-zoom-dock (ghost + zones would anchor to this div). -->
				<div class="absolute inset-0 flex items-center justify-center pointer-events-none">
					<DocZoomDock host="statusbar-center" toolbarEl={docToolbarEl} statusbarEl={docStatusBarEl}>
						{@render docControls()}
					</DocZoomDock>
				</div>
			{/if}
			<!-- Left: file info -->
			<div class="flex items-center gap-1">
				{#if (kind === 'docx' || kind === 'officeDoc') && officeStatus}
					{@const os = officeStatus}
					{#await Promise.all([import('$lib/office-v1-2/office-status.svelte'), import('$lib/office-v1-2/office-compat-button.svelte')]) then [{ default: OfficeStatus }, { default: OfficeCompatButton }]}
						<OfficeStatus id="office-status-p3" status={os.status} error={os.error} busy={os.busy} onDismiss={os.clearError} />
						<OfficeCompatButton id="office-compat-p3" originalFindingCount={os.originalFindingCount} findings={os.findings} />
					{:catch}
						<span class="text-error" role="alert">{$uiText("ui.p3.could_not_load_document_status" /* Could not load document status. */, "Could not load document status.")}</span>
					{/await}
				{/if}
				{#if (kind === 'image' || kind === 'flsup') && metadata.width && metadata.height}
				<span>{metadata.width}×{metadata.height}</span>
				<span>· {metadata.bpp ?? 24}bpp</span>
				<span title={$uiText("ui.p3.disk_memory" /* Disk / Memory */, "Disk / Memory")}>· {formatDiskSize(metadata.size)}/{formatMemoryEstimate(metadata.width, metadata.height, metadata.bpp ?? 24)}</span>
			{/if}
			{#if kind === 'pdf' && metadata.pages}
				<span>{$uiText("ui.copy.1_pages" /* 1/{value1} pages */, "1/{value1} pages", { value1: (metadata.pages) })}</span>
			{/if}
			{#if kind !== 'image' && kind !== 'flsup'}
				<span>{formatSize(metadata.size)}</span>
			{/if}
			{#if metadata.created}
				<span title={$uiText("ui.copy.created" /* Created: {value1} */, "Created: {value1}", { value1: (formatDateFull(metadata.created)) })}>· C {formatDate(metadata.created)}</span>
			{/if}
			{#if metadata.modified}
				<span title={$uiText("ui.copy.modified_2" /* Modified: {value1} */, "Modified: {value1}", { value1: (formatDateFull(metadata.modified)) })}>· M {formatDate(metadata.modified)}</span>
			{/if}
			{#if drawMode && drawingCtl && drawingCtl.selectedItemIds.length > 0}
				{#if drawingCtl.selectedItemIds.length === 1}
					<span>{$uiText("ui.copy.layer" /* · {value1} · Layer: {value2} */, "· {value1} · Layer: {value2}", { value1: (selectedTypeLabel()), value2: (selectedLayerLabel()) })}</span>
					{#if lineEditStatusHint()}
						<span>· {lineEditStatusHint()}</span>
					{/if}
				{:else}
					<span>{$uiText("ui.copy.objects_selected" /* · {value1} objects selected */, "· {value1} objects selected", { value1: (drawingCtl.selectedItemIds.length) })}</span>
				{/if}
			{/if}
			</div>
			<!-- Center: zoom control (left-aligned, capped at half the bar width) -->
			{#if canShowImageViewport(kind, url, projectBaseImagePath) || (kind === 'pdf' && url)}
			<div class="w-1/2 min-w-0 flex justify-start">
				<div class="flex items-stretch border border-transparent hover:border-base-300 rounded transition-colors text-xs">
					<!-- Navigator pin -->
					<div class="relative group">
						<button
							class="btn btn-xs rounded-sm px-1.5 border-l border-base-300 {canUseNavigator && navPinned ? 'btn-primary' : 'btn-ghost'} disabled:bg-transparent disabled:opacity-40"
							onclick={() => { if (canUseNavigator) navPinned = !navPinned; }}
							disabled={!canUseNavigator}
							aria-label={$uiText("ui.p3.toggle_navigator" /* Toggle navigator */, "Toggle navigator")}
						>
							<svg class="w-3.5 h-3.5" viewBox="0 0 24 24" fill="currentColor"><path d="M12 2C8.13 2 5 5.13 5 9c0 5.25 7 13 7 13s7-7.75 7-13c0-3.87-3.13-7-7-7zm0 9.5c-1.38 0-2.5-1.12-2.5-2.5s1.12-2.5 2.5-2.5 2.5 1.12 2.5 2.5-1.12 2.5-2.5 2.5z"/></svg>
						</button>
						<div class="absolute bottom-full left-1/2 -translate-x-1/2 mb-1 z-50 hidden group-hover:block bg-base-100 border border-base-300 rounded shadow-md px-2.5 py-1.5 text-xs min-w-max pointer-events-none">
							{canUseNavigator ? $uiText("ui.copy.navigator_m_pin_minimap_overlay" /* Navigator (M) — pin minimap overlay */, "Navigator (M) — pin minimap overlay") : $uiText("ui.copy.navigator_available_when_image_is_larger_than_the_screen" /* Navigator available when image is larger than the screen. */, "Navigator available when image is larger than the screen.")}
						</div>
					</div>
					<!-- 🔍 SEARCH: "sibling nav arrows status bar" - prev/next file nav, relocated from top toolbar -->
					{@render siblingArrow(-1, false)}
					{@render siblingArrow(1, false)}
					<!-- Decrease -->
					<button class="btn btn-xs btn-ghost rounded-sm px-2 border-l border-base-300"
						onclick={() => zoomCtl.setZoom(zoomCtl.zoom - 0.1)} disabled={zoomCtl.zoom <= 0.05} title={$uiText("ui.p3.zoom_out_wheel_2_ctrl_wheel_1" /* Zoom out (Wheel ±2% / Ctrl+Wheel ±1%) */, "Zoom out (Wheel ±2% / Ctrl+Wheel ±1%)")}>−</button>
					<!-- % display -->
					<div class="relative group border-l border-base-300 flex items-center" ondblclick={handleZoomReadoutDoubleClick} onkeydown={(e) => { if (e.key === 'Enter' || e.key === ' ') { e.preventDefault(); zoomCtl.fitToScreen(); } }} role="button" tabindex="0" aria-label={$uiText("ui.p3.zoom_readout_double_click_to_fit_screen" /* Zoom readout. Double-click to fit screen. */, "Zoom readout. Double-click to fit screen.")} title={$uiText("ui.p3.double_click_to_fit_screen_wheel_2_ctrl_wheel_or_touch" /* Double-click to fit screen. Wheel ±2%. Ctrl+Wheel or touchpad pinch ±1%. Shift++/Shift+- step zoom levels. Z+Click zooms in. Alt+Z+Click zooms out. */, "Double-click to fit screen. Wheel ±2%. Ctrl+Wheel or touchpad pinch ±1%. Shift++/Shift+- step zoom levels. Z+Click zooms in. Alt+Z+Click zooms out.")}>
						<span class="flex items-center justify-center px-2 min-w-[2.8rem] tabular-nums cursor-default select-none">
							{Math.round(zoomCtl.zoom * 100)}%
						</span>
						<div class="absolute bottom-full left-1/2 -translate-x-1/2 mb-1 z-50 hidden group-hover:block bg-base-100 border border-base-300 rounded shadow-md px-2.5 py-1.5 text-xs min-w-max">
							{$uiText("ui.p3.wheel_2" /* Wheel → ±2% */, "Wheel → ±2%")}<br>Ctrl+Wheel / Touchpad pinch → ±1%<br>Shift++ / Shift+- → Step zoom levels<br>{$uiText("ui.p3.z_click_zoom_in" /* Z+Click → Zoom in */, "Z+Click → Zoom in")}<br>Alt+Z+Click → Zoom out<br>{$uiText("ui.p3.double_click_fit_to_screen" /* Double-click → Fit to screen */, "Double-click → Fit to screen")}<br>Ctrl+1 → Fit to screen
						</div>
					</div>
					<!-- Zoom dropdown -->
					<div class="dropdown dropdown-top dropdown-end">
						<button tabindex="0" class="btn btn-xs btn-ghost rounded-none px-1.5 border-l border-base-300" title={$uiText("ui.common.zoom_presets", "Zoom presets")} aria-label={$uiText("ui.common.zoom_presets", "Zoom presets")}>
							<svg class="w-3 h-3" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.5"><polyline points="6 15 12 9 18 15"/></svg>
						</button>
						<!-- svelte-ignore a11y_no_noninteractive_tabindex -->
						<ul tabindex="0" class="dropdown-content z-50 menu menu-xs p-1 shadow-lg bg-base-100 rounded-box w-40 border border-base-300 mb-1"
							onmouseleave={() => (document.activeElement as HTMLElement)?.blur()}>
							<li><button class="w-full text-left" onclick={() => { zoomCtl.fitToScreen(); (document.activeElement as HTMLElement)?.blur(); }}>{$uiText("ui.p3.fit_to_screen" /* Fit to Screen */, "Fit to Screen")}</button></li>
							<li><button class="w-full text-left" onclick={() => { zoomCtl.fitToWidth(); (document.activeElement as HTMLElement)?.blur(); }}>{$uiText("ui.p3.fit_to_width" /* Fit to Width */, "Fit to Width")}</button></li>
							<li><button class="w-full text-left" onclick={() => { zoomCtl.fitToHeight(); (document.activeElement as HTMLElement)?.blur(); }}>{$uiText("ui.p3.fit_to_height" /* Fit to Height */, "Fit to Height")}</button></li>
							<li><button class="w-full text-left" onclick={() => { zoomCtl.setZoom(0.5); (document.activeElement as HTMLElement)?.blur(); }}>50%</button></li>
							<li><button class="w-full text-left" onclick={() => { zoomCtl.setZoom(1); (document.activeElement as HTMLElement)?.blur(); }}>100%</button></li>
							<li><button class="w-full text-left" onclick={() => { zoomCtl.setZoom(1.5); (document.activeElement as HTMLElement)?.blur(); }}>150%</button></li>
							<li><button class="w-full text-left" onclick={() => { zoomCtl.setZoom(2); (document.activeElement as HTMLElement)?.blur(); }}>200%</button></li>
							<li><button class="w-full text-left" onclick={() => { zoomCtl.setZoom(2.5); (document.activeElement as HTMLElement)?.blur(); }}>250%</button></li>
							<li><button class="w-full text-left" onclick={() => { zoomCtl.setZoom(3); (document.activeElement as HTMLElement)?.blur(); }}>300%</button></li>
							<li><button class="w-full text-left" onclick={() => { zoomCtl.setZoom(4); (document.activeElement as HTMLElement)?.blur(); }}>400%</button></li>
							<li><button class="w-full text-left" onclick={() => { zoomCtl.setZoom(5); (document.activeElement as HTMLElement)?.blur(); }}>500%</button></li>
							<li><button class="w-full text-left" onclick={() => { zoomCtl.setZoom(7); (document.activeElement as HTMLElement)?.blur(); }}>700%</button></li>
						</ul>
					</div>
					<!-- Increase -->
					<button class="btn btn-xs btn-ghost rounded-sm px-2 border-l border-base-300"
						onclick={() => zoomCtl.setZoom(zoomCtl.zoom + 0.1)} disabled={zoomCtl.zoom >= 7} title={$uiText("ui.p3.zoom_in_wheel_2_ctrl_wheel_1" /* Zoom in (Wheel ±2% / Ctrl+Wheel ±1%) */, "Zoom in (Wheel ±2% / Ctrl+Wheel ±1%)")}>+</button>
					<!-- Fit | 100% -->
					<div class="self-center flex items-center border-l border-base-300 rounded-md overflow-hidden">
						<button
							class="btn btn-xs min-h-0 h-5 rounded-none rounded-l-md px-1 text-[10px] {zoomCtl.isAtFit ? 'btn-primary' : 'btn-ghost'}"
							onclick={() => zoomCtl.setZoom(zoomCtl.defaultZoom)} title={$uiText("ui.p3.reset_to_smart_fit" /* Reset to smart-fit */, "Reset to smart-fit")}>{$uiText("preview.docView.fit", "Fit")}</button>
						<button
							class="btn btn-xs min-h-0 h-5 rounded-none rounded-r-md px-1 text-[10px] {zoomCtl.isAt100 ? 'btn-primary' : 'btn-ghost'}"
							onclick={() => zoomCtl.setZoom(1)} title="100%">100%</button>
					</div>
				<!-- Zoom back -->
				<button class="btn btn-xs btn-ghost rounded-sm px-1.5 border-l border-base-300 disabled:bg-transparent"
					onclick={() => zoomCtl.zoomBack()} disabled={!zoomCtl.canZoomBack} title={$uiText("ui.p3.zoom_back_alt_left_x1" /* Zoom back (Alt+Left / X1) */, "Zoom back (Alt+Left / X1)")}>
					<svg class="w-3.5 h-3.5" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.5"><polyline points="15 18 9 12 15 6"/></svg>
				</button>
				<!-- Zoom forward -->
				<button class="btn btn-xs btn-ghost rounded-sm px-1.5 border-l border-base-300 disabled:bg-transparent"
					onclick={() => zoomCtl.zoomForward()} disabled={!zoomCtl.canZoomForward} title={$uiText("ui.p3.zoom_forward_alt_right_x2" /* Zoom forward (Alt+Right / X2) */, "Zoom forward (Alt+Right / X2)")}>
					<svg class="w-3.5 h-3.5" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.5"><polyline points="9 18 15 12 9 6"/></svg>
				</button>
				<!-- 🔍 SEARCH: "image full mode toggle" - moved to the top toolbar, left of the >> button
				     (preview-toolbar.svelte "toolbar full mode toggle"); zoom cluster keeps zoom keys only. -->
			</div>
		</div>
		{:else if kind === 'text' && text !== null}
			<!-- 🔍 SEARCH: "doc view status controls" - Normal/Single/Two Pages icons +
			     − slider % — pinned to the row's RIGHT edge. Absolute right-3 (NOT ml-auto:
			     the save-status div's own ml-auto would split the free space and leave the
			     bar short of the edge). Source layout shows the zoom cluster only (no page
			     views there); its zoom drives the source editor font size via sourceZoom.
			     Wrapped in DocZoomDock: renders inline here only while docked
			     statusbar-right (default); the grip moves it to statusbar-center or the
			     toolbar row center (doc-zoom-dock.svelte). inset-y-0 + flex centers it
			     vertically; NO translate (transformed ancestor breaks position:fixed in
			     doc-zoom-dock). -->
			<div class="absolute inset-y-0 right-3 flex items-center shrink-0">
				<DocZoomDock host="statusbar-right" toolbarEl={docToolbarEl} statusbarEl={docStatusBarEl}>
					{@render docControls()}
				</DocZoomDock>
			</div>
		{:else if (kind === 'docx' || kind === 'officeDoc') && officeStatus}
			{@const os = officeStatus}
			<!-- 🔍 SEARCH: "office status bar" - page nav centered; Normal/Single/Two + − slider % right (DocViewControls reused from the txt doc-view system) -->
			<div class="flex-1 min-w-0 flex justify-center">
				{#if os.renderPages && os.layout === 'preview'}
					<div class="flex items-stretch border border-transparent hover:border-base-300 rounded transition-colors text-xs">
						<button
							class="btn btn-xs btn-ghost rounded-sm px-1.5"
							disabled={os.pageIndex === 0}
							onclick={() => os.setPage(os.pageIndex - (os.viewMode === 'two' ? 2 : 1))}
							title={$uiText("ui.common.previous_page", "Previous page")}
							aria-label={$uiText("ui.common.previous_page", "Previous page")}
						>
							<svg class="w-3.5 h-3.5" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.5"><polyline points="15 18 9 12 15 6"/></svg>
						</button>
						<span class="flex items-center px-2 tabular-nums select-none" title={$uiText("ui.p3.current_page" /* Current page */, "Current page")}>
							{os.pageCount ? os.pageIndex + 1 : 0} / {os.pageCount}
						</span>
						<button
							class="btn btn-xs btn-ghost rounded-sm px-1.5 border-l border-base-300"
							disabled={os.pageIndex >= os.pageCount - 1}
							onclick={() => os.setPage(os.pageIndex + (os.viewMode === 'two' ? 2 : 1))}
							title={$uiText("ui.common.next_page", "Next page")}
							aria-label={$uiText("ui.common.next_page", "Next page")}
						>
							<svg class="w-3.5 h-3.5" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.5"><polyline points="9 18 15 12 9 6"/></svg>
						</button>
					</div>
				{/if}
			</div>
			<div class="ml-auto shrink-0 flex items-center">
				<DocViewControls
					viewMode={os.viewMode}
					zoom={os.zoom}
					fit={os.fit}
					onFit={os.renderPages && os.layout === 'preview' ? os.fitToWidth : undefined}
					showPages={os.renderPages && os.layout === 'preview'}
					onSelectMode={os.setViewMode}
					onZoom={os.setZoom}
				/>
			</div>
		{/if}
			<!-- Right: save status -->
			<div class="ml-auto shrink-0 flex items-center gap-1">
			{#if kind === 'image' && tfmCtl.saveStatus !== 'idle'}
				<button
					class="ml-auto font-sans not-italic {
						tfmCtl.saveStatus === 'pending' ? 'text-warning' :
						tfmCtl.saveStatus === 'saving'  ? 'text-info' :
						'text-success'
					}"
					onclick={() => tfmCtl.commitSave()}
					title={$uiText("ui.p3.click_to_save_now" /* Click to save now */, "Click to save now")}
				>{
					tfmCtl.saveStatus === 'pending' ? $uiText("ui.copy.pending_changes" /* Pending changes… */, "Pending changes…") :
					tfmCtl.saveStatus === 'saving'  ? $uiText("ui.p3.saving" /* Saving… */, "Saving…") :
					$uiText("ui.copy.saved" /* Saved */, "Saved")
				}</button>
			{/if}
			</div>
		</div>
	{/if}
</div>

<style>
	.image-preview-surface--checker {
		background-image:
			linear-gradient(45deg, rgba(148, 163, 184, 0.42) 25%, transparent 25%),
			linear-gradient(-45deg, rgba(148, 163, 184, 0.42) 25%, transparent 25%),
			linear-gradient(45deg, transparent 75%, rgba(148, 163, 184, 0.42) 75%),
			linear-gradient(-45deg, transparent 75%, rgba(148, 163, 184, 0.42) 75%);
		background-size: 14px 14px;
		background-position: 0 0, 0 7px, 7px -7px, -7px 0;
	}
</style>

<!-- \ud83d\udd0d SEARCH: "context menu" \u2014 right-click image context menu -->
{#if showCtxMenu && path && url}
		<PreviewContextMenu
			x={ctxMenuX}
			y={ctxMenuY}
			imagePath={path}
			imageUrl={url}
			onClose={() => (showCtxMenu = false)}
			onResize={() => { showCtxMenu = false; showResize = true; }}
			onClosePreview={closeCurrentPreview}
		/>
{/if}
