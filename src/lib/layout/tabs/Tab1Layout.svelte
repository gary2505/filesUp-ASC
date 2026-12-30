<script lang="ts">
	import { tFallback as uiText } from '$lib/features/languages/i18n';
	console.log('🚨🚨🚨 [Tab1Layout] SCRIPT BLOCK EXECUTING 🚨');

	import { p0Panels, type HomeDocument } from '$lib/features/sidepanel/p0-panels.svelte';
	import MyPCPanel from '$lib/P1/MyPCPanel.svelte';
	import type FolderTreePanel from '$lib/P2/FolderTreePanel.svelte';
	import NavigableFileViewPanel from '$lib/features/panels/NavigableFileViewPanel.svelte';
	import PanelCloseButton from '$lib/features/panels/panel-close-button.svelte';
	import type P3Preview from '$lib/P3/Preview/P3-preview.svelte';
	import { documentRoute } from '$lib/office-v1-2/documents/model';
	import ArrowBtn from '$lib/ui/tpl/arrow-btn.svelte';
	import { converter } from '$lib/file-converter/converter-v1-0/store.svelte';
	import SessionManager from '$lib/system/operations/session-manager.svelte';
	import ToolBar from '$lib/features/toolsbar/tool-bar.svelte';
	import Resizer, { type ResizedPanels } from '$lib/features/resizer/resizer.svelte';
	import { tabPanelSizes, tabPanelSizesActions, type PanelSizes } from '$lib/features/tabs/tab-panel-sizes.store';
	import SelectAllBar from '$lib/features/toolsbar/select-all-bar.svelte';
	import { P1_State, P2_State, panelStateActions } from '$lib/features/sidepanel/side-panel-store';
	import { createDebugLogger } from '$lib/system/logging/unified-logger';
	import { onMount, onDestroy, tick } from 'svelte';
	import { get } from 'svelte/store';
	import { sessionRestorationComplete } from '$lib/system/operations/startup-coordinator';

	// P2 Mode Store - controls what content shows in P2 area (FILES vs SYSWATCH vs THISPC vs RECENT)
	import { p2Mode, p2ModeActions } from '$lib/stores/p2Mode.store';

	// 🔖 Per-tab explorer paths: registry + live sync (active tab mirror) + isRestoringSession flag
	import { tabPathsActions } from '$lib/features/tabs/tab-paths.store';
	import { startTabPathsSync } from '$lib/features/tabs/tab-paths-sync';
	import { isRestoringSession } from '$lib/system/operations/restoration-context';
	import { isSessionLoaded, sessionState } from '$lib/system/operations/session-restore';
	import ThisPCView from '$lib/P2/this-PC.svelte';
	import RecentView from '$lib/P2/recent-view.svelte';

	// Session mode feature flag system
	import { getSessionMode, logSessionMode, type SessionMode } from '$lib/layout/tabs/featureFlags';
	import { beat } from '$lib/shared/heartbeat';

	// Import development monitoring (auto-start in dev mode)
	import '$lib/layout/tabs/loopLagProbe';
	import '$lib/layout/tabs/performanceMonitor';
	import { llog } from '$lib/system/logging/llog';

	// Cross-platform path classification (wrapped with generation + timeout guards)
	import { isFile, isDir } from '$lib/shared/fs.wrapped';
	import { setupLifecycleTokenHooks } from '$lib/shared/lifecycleToken';

	// 🔥 Day 8: Chunked delete for large operations
	import { deletePathsWithProgress } from '$lib/tauri/fs';

	// Clipboard sync after delete
	import { removeClipboardItem } from '$lib/features/clipboard/clipboard.store';

	// MDI Document System Integration
	import { windowedDocs } from '$lib/stores/openDocs';
	import DocumentWindow from '$lib/components/viewers/DocumentWindow.svelte';

	// P3 Store - for context menu "Open Preview" and "Open in Panel" actions
	import {
		p3PreviewPath,
		p3EmptyAfterImageDelete,
		p3PreviewSource,
		p3CurrentPath,
		p3Mode,
		p3Visible,
		p3NavigationKey,
		p3Actions
	} from '$lib/P3/Preview/stores/p3.store';
	import { fileName as extractFileName } from '$lib/P2/NavigationHistory/pathUtils';

	// Debug: Verify stores are loaded
	console.log('[Tab1Layout] P3 stores imported:', {
		p3Visible,
		p3Mode,
		p3CurrentPath,
		p3PreviewPath
	});

	import { previewWindows } from '$lib/P3/Preview/stores/previewWindows.store';

	// Global Properties Dialog (renders at root to escape panel stacking contexts)
	import PropertiesDialog from '$lib/folderTree/properties/properties-dialog.svelte';
	import {
		globalPropertiesDialog,
		closeGlobalPropertiesDialog
	} from '$lib/folderTree/properties/global-properties-dialog.store';

	// Global Rename Dialogs (renders at root to escape panel stacking contexts)
	import RenameErrorDialog from '$lib/folderTree/dialogs/RenameErrorDialog.svelte';
	import RenameConflictDialog from '$lib/folderTree/dialogs/RenameConflictDialog.svelte';

	// Global Clipboard List Snackbar (renders at root to escape stacking contexts)
	import ClipboardListSnackbar from '$lib/features/statusbar/clipboard-list-snackbar.svelte';

	// Global Rotate Menu (renders at root to escape overflow:hidden / stacking contexts)
	import GlobalRotateMenu from '$lib/P3/Preview/global-rotate-menu.svelte';
	import EnhancePanel from '$lib/P3/Preview/enhance-panel.svelte';
	import GlobalCropToolbar from '$lib/P3/Preview/global-crop-toolbar.svelte';

	// Active Panel State - for focus tracking and borders
	import {
		activePanel,
		currentPanelFocus,
		isP3Open,
		type PanelId
	} from '$lib/features/tabs/active-panel-store';
	import { activeTab } from '$lib/features/tabs/active-tab-store';

	// Panel visibility store - controls sidebar and P1 visibility via toggle button
	import { panelVisibilityActions, p1Visible, p4Visible, p2Visible } from '$lib/stores/panelVisibility.store';

	// P23 Actions panel (between P2 and P3)
	import P23ActionsPanel from '$lib/features/compare/p23-actions-panel.svelte';
	import { p23ShouldShow, p23CanAutoShow, p23Actions, p23SuppressAutoHide } from '$lib/stores/p23-panel.store';

	// File comparison (compare-v1): shown in place of P2, P23 and P3 while it is open
	import { folderComparison } from '$lib/features/compare/folder-comparison-store.svelte';
	import { comparisonFor } from '$lib/compare-v1/store.svelte';

	// Compare Results — no overlay in compare mode, P3 shows dets view with sync scroll
	import { canPaste } from '$lib/features/clipboard/clipboard.store';

	// 🔍 Import debug panel for development
	// import DebugPanel from '$lib/debug/DebugPanel.svelte'; // Removed - using console-based debug system

	// Create logger for this component
	const log = createDebugLogger('Tab1Layout');
	const SCOPE = 'ui' as const;
	log.debug(SCOPE, 'init', 'Files Tab 1 (Explorer) layout loading');

	// Initialize session mode and logging
	const sessionMode: SessionMode = getSessionMode();
	logSessionMode();
	beat('[Tab1Layout] init');

	// ------------ LIFECYCLE / HMR SAFETY -----------------
	// Guard to ignore late async callbacks during HMR reload or window unload
	let alive = true;
	let isUnloading = false;
	let lifecycleId = 0; // increment to invalidate stale async completions

	const safeSet = (fn: () => void) => {
		if (!alive || isUnloading) return;
		try {
			fn();
		} catch (err) {
			console.error('[Tab1Layout] safeSet error', err);
		}
	};

	function newCycle() {
		lifecycleId += 1;
		return lifecycleId;
	}

	onMount(() => {
		beat('[Tab1Layout] mount');
		console.log('[Tab1Layout] 🔥🔥🔥 COMPONENT MOUNTED 🔥🔥🔥');
		console.log('[Tab1Layout] Initial store values:', {
			p3Visible: $p3Visible,
			p3Mode: $p3Mode,
			p3CurrentPath: $p3CurrentPath,
			isP3Open: $isP3Open
		});

		// Ensure lifecycle hooks are active (idempotent)
		setupLifecycleTokenHooks();

		// Note: beforeunload/pagehide now handled centrally by SessionManager
		// to prevent duplicate listeners and ensure single point of session saving

		let bin: any = null;
		const cleanupFns: (() => void)[] = [];

		// Session mode-specific initialization
		if (sessionMode === 'legacy') {
			// Legacy mode: Simple timer-based fallback only
			beat('[Tab1Layout] legacy-mode-init');
			queueMicrotask(() => {
				setTimeout(() => {
					if (alive && !isUnloading) {
						beat('[Tab1Layout] legacy-watchdog-trigger');
						uiReadyLegacy = true;
						isFirstLoad = false;
						log.info(SCOPE, 'legacy.watchdog', 'Legacy mode: UI enabled via watchdog');
					}
				}, 800);
			});
		} else if (sessionMode === 'hybrid') {
			// Hybrid mode: Store primary + watchdog fallback (Patch 5)
			beat('[Tab1Layout] hybrid-mode-init');

			// Watchdog: ensure UI always renders within 900ms (Patch 5)
			const watchdogTimer = setTimeout(() => {
				if (alive && !isUnloading && !$sessionRestorationComplete && !uiReadyHybrid) {
					beat('[Tab1Layout] hybrid-watchdog-trigger');
					uiReadyHybrid = true;
					isFirstLoad = false;
					log.warn(
						SCOPE,
						'hybrid.timeout',
						'Session coordination timeout - enabling UI fallback (900ms)'
					);
				}
			}, 900);

			// Clear watchdog when coordination succeeds (Patch 5)
			const unsubscribe = sessionRestorationComplete.subscribe((complete) => {
				if (complete) {
					clearTimeout(watchdogTimer);
				}
			});

			// Store cleanup functions for hybrid mode (Patch 5)
			cleanupFns.push(() => clearTimeout(watchdogTimer), () => unsubscribe());
		} else {
			// Store mode: Pure store coordination, no fallbacks
			beat('[Tab1Layout] store-mode-init');
			log.info(SCOPE, 'store.init', 'Store mode: Relying purely on store coordination');
		}

		// Return cleanup function for onMount
		return () => {
			if (bin) bin.dispose();
			cleanupFns.forEach((fn) => fn());
		};
	});

	onDestroy(() => {
		alive = false;
		isUnloading = true;
	});
	// -----------------------------------------------------

	// ------------ STATE (P1 ↔ P2 ↔ P3) -------------------
	// P1 → selected folder/drive
	let { onnavigationchange, onreturntoworkspace, onfloatingpreviewfocus, oncomparisonback }: {
		onnavigationchange: (state: { ready: boolean; currentPath: string }) => void;
		onreturntoworkspace: (workspace: HomeDocument) => void;
		oncomparisonback: () => void;
		onfloatingpreviewfocus?: (path: string) => boolean;
	} = $props();
	let selectedFolderPath = $state('');
	let selectedFolderName = $state('');
	// Friendly breadcrumb label when the selection came from a pinned folder; null for any other route
	let selectedFolderPathAlias = $state<{ label: string; root: string } | null>(null);
	let p2NavigationKey = $state(0); // Force reactivity even when path is same
	let folderTreePanel: FolderTreePanel | undefined = $state();

	// P2/P3 navigation path
	let currentNavigationPath = $state('');
	let currentNavigationName = $state('');

	// ✅ DEBUG: Track selectedFolderPath changes to identify source
	$effect(() => {
		if (selectedFolderPath !== undefined) {
			console.log('🔍 [Tab1Layout] selectedFolderPath changed to:', selectedFolderPath, {
				source: 'P2_State subscription',
				timestamp: new Date().toISOString(),
				stack: new Error().stack?.split('\n').slice(0, 3).join('\n')
			});
		}
	});

	// ✅ DEBUG: Track P2_State changes specifically
	$effect(() => {
		if ($P2_State?.currentFolder) {
			console.log('🔍 [Tab1Layout] P2_State.currentFolder changed to:', $P2_State.currentFolder, {
				selectedFolder: $P2_State.selectedFolder,
				contextType: $P2_State.contextType
			});
		}
	});

	// P3 preview (file)
	let previewFilePath = '';
	let previewFileName = '';

	// Sync P3 store preview path to local preview state (for context menu "Open Preview" and close)
	$effect(() => {
		if ($p3PreviewPath) {
			console.log('[Tab1Layout] P3 store preview path changed:', $p3PreviewPath);
			previewFilePath = $p3PreviewPath;
			previewFileName = extractFileName($p3PreviewPath);
		} else if ($p3PreviewPath === null) {
			console.log('[Tab1Layout] P3 preview closed');
			previewFilePath = '';
			previewFileName = '';
		}
	});

	// Selection tracking for SelectAllBar
	let selectedFiles = $state<string[]>([]);
	let showSelectAllBar = $state(false);

	// Debug P3 rendering conditions - FORCE LOG ON EVERY STORE CHANGE
	$effect(() => {
		const visible = $p3Visible;
		const mode = $p3Mode;
		const currentPath = $p3CurrentPath;
		const previewPath = $p3PreviewPath;
		const isOpen = $isP3Open;
		const focus = $currentPanelFocus;

		console.log('[Tab1Layout] 🔥🔥🔥 REACTIVE STATEMENT TRIGGERED 🔥🔥🔥');
		console.log('[Tab1Layout] 🔍 p3Visible:', visible);
		console.log('[Tab1Layout] 🔍 p3Mode:', mode);
		console.log('[Tab1Layout] 🔍 p3CurrentPath:', currentPath);
		console.log('[Tab1Layout] 🔍 p3PreviewPath:', previewPath);
		console.log('[Tab1Layout] 🔍 isP3Open (activePanel store):', isOpen);
		console.log('[Tab1Layout] 🔍 currentPanelFocus (activePanel store):', focus);

		const willRenderBrowse = visible && mode === 'browse' && currentPath;
		const willRenderPreview = visible && mode === 'preview' && previewPath;
		console.log('[Tab1Layout] P3 render conditions:', {
			p3Visible: visible,
			p3Mode: mode,
			p3CurrentPath: currentPath,
			p3PreviewPath: previewPath,
			isP3Open_activePanel: isOpen,
			currentPanelFocus: focus,
			willRenderBrowse,
			willRenderPreview,
			activeCondition: willRenderBrowse ? 'browse' : willRenderPreview ? 'preview' : 'none'
		});
	});

	// Update selection state (will be bound to NavigableFileViewPanel)
	function updateSelection(paths: string[]) {
		selectedFiles = paths;
		showSelectAllBar = paths.length > 0;
	}

	// SelectAllBar handlers
	function handleCopySelected() {
		if (selectedFiles.length === 0) return;
		console.log('[Tab1Layout] Copy selected files:', selectedFiles);
		// TODO: Implement clipboard copy
		navigator.clipboard.writeText(selectedFiles.join('\n'));
	}

	function handleCutSelected() {
		if (selectedFiles.length === 0) return;
		console.log('[Tab1Layout] Cut selected files:', selectedFiles);
		// TODO: Implement clipboard cut
	}

	// 🔥 Day 8: Chunked delete with progress tracking
	let isDeleting = $state(false);
	let deleteProgress = $state(0);
	let deleteTotal = 0;
	let deleteCurrent = 0;

	async function handleDeleteSelected() {
		if (selectedFiles.length === 0) return;

		log.info(SCOPE, 'delete.request', 'Delete requested', { count: selectedFiles.length });

		// 🔥 Remove from clipboard IMMEDIATELY when user clicks delete (before backend call)
		selectedFiles.forEach((path) => removeClipboardItem(path));

		isDeleting = true;
		deleteProgress = 0;
		deleteTotal = selectedFiles.length;
		deleteCurrent = 0;

		try {
			const result = await deletePathsWithProgress(selectedFiles, {
				maxFiles: 10000,
				confirmLargeDelete: true, // Built-in confirmation for >100 files
				showToast: true,
				onProgress: (pct, current, total) => {
					deleteProgress = pct;
					deleteCurrent = current;
					deleteTotal = total;
				},
				onComplete: (deleted, failed) => {
					log.info(SCOPE, 'delete.complete', 'Delete complete', {
						deleted,
						failedCount: failed.length
					});
					if (failed.length > 0) {
						log.warn(SCOPE, 'delete.failed', 'Failed to delete some items', { failed });
					}

					// Clear selection and refresh
					handleDeselectAll();
					// Emit refresh event or update UI as needed
					// TODO: Trigger refresh of current folder view
				},
				onError: (error) => {
					log.error(SCOPE, 'delete.error', 'Delete error', { error: String(error) });
				}
			});

			log.info(SCOPE, 'delete.result', 'Delete result', { result });
		} catch (error) {
			log.error(SCOPE, 'delete.exception', 'Delete failed', { error: String(error) });
		} finally {
			isDeleting = false;
			deleteProgress = 0;
		}
	}

	function handleDeselectAll() {
		selectedFiles = [];
		showSelectAllBar = false;
		console.log('[Tab1Layout] Deselected all files');
	}

	// Prevent P3 updates when P1 is driving P2 changes
	let p1DrivenUpdate = false;

	// Session restoration gating - use store instead of local variable
	let isFirstLoad = $state(true);

	// Session mode-specific UI ready flags
	let uiReadyLegacy = $state(false);
	let uiReadyHybrid = $state(false);

	// MDI docs
	let mdiDocs = $derived($windowedDocs || []);

	// ✅ Deterministic UI gating based on session mode
	let canRenderPanels = $derived(
		sessionMode === 'legacy'
			? uiReadyLegacy
			: sessionMode === 'store'
				? $sessionRestorationComplete
				: /* hybrid */ uiReadyHybrid || $sessionRestorationComplete
	);
	$effect(() => onnavigationchange({ ready: canRenderPanels, currentPath: selectedFolderPath }));

	// Circuit breaker for reactive statement cascades
	let reactiveUpdateLock = false;
	let hasCompletedInitialSync = false; // Track if initial sync already done

	// ------------ PER-TAB PATH SWITCH (explorer tabs) --------------------
	// CRITICAL: Tab1Layout is a singleton shared by ALL explorer tabs. Each tab owns
	// its P1/P2/P3 paths in tab-paths.store (registry); this effect swaps the live
	// panels to the incoming tab's record whenever the active explorer tab changes
	// (select / duplicate / add / close-switch). The active tab's registry entry is
	// kept current by tab-paths-sync, so no snapshot is needed on the way out.
	startTabPathsSync(); // idempotent — mirrors panelStates/p3State into the active tab

	let lastAppliedTabId: string | null = null;

	$effect(() => {
		const tab = $activeTab;
		const restoring = $isRestoringSession;
		const loaded = $isSessionLoaded;
		const ready = $sessionRestorationComplete;
		if (!tab || tab.layoutType !== 'explorer' || restoring) return;
		if (!ready && !loaded) return; // wait for startup restore to own initial paths

		if (lastAppliedTabId === null) {
			// First run after startup: panels already hold the restored active-tab paths.
			// If the user switched tabs mid-restore (rare), still apply the incoming tab.
			if (tab.id === tabPathsActions.getSeededActiveTabId() || !tabPathsActions.getPaths(tab.id)) {
				// TSKIP: tmp - first run after startup: panels keep the restored paths
				llog('TBT', 'TSKIP', '', `active=${tab.id} seeded=${tabPathsActions.getSeededActiveTabId()}`);
				lastAppliedTabId = tab.id;
				return;
			}
		}
		if (lastAppliedTabId === tab.id) return;
		lastAppliedTabId = tab.id;

		const saved = tabPathsActions.getPaths(tab.id);
		if (!saved) return;
		// TAPL: tmp - per-tab paths applied on tab switch (P2 path + source tab)
		llog('TBT', 'TAPL', saved.p2Path, `tab=${tab.id} p3=${saved.p3Path ?? ''} mode=${saved.p3Mode}`);
		log.info(SCOPE, 'tab.paths.apply', 'Applying per-tab paths on tab switch', {
			tabId: tab.id,
			p2Path: saved.p2Path,
			p3Path: saved.p3Path,
			p3Mode: saved.p3Mode
		});

		// P1: mirror session-restore's P1 seeding (tree selection follows P1_State)
		if (saved.p1Path && saved.p1Path !== 'This PC') {
			const ctx = /[\\/]$/.test(saved.p1Path) ? 'drive' : 'folder';
			panelStateActions.setSelectedFolder('P1', saved.p1Path, ctx);
			panelStateActions.setCurrentFolder('P1', saved.p1Path, ctx);
		}

		// P2: prop-driven navigation (FolderTreePanel's folderPath effect does the rest)
		if (saved.p2Path) {
			if (get(p2Mode) === 'THISPC' || get(p2Mode) === 'RECENT') p2ModeActions.setFilesMode();
			p1DrivenUpdate = true;
			safeSet(() => {
				selectedFolderPath = saved.p2Path;
				selectedFolderName = saved.p2Path.split(/[/\\]/).pop() || saved.p2Path;
				selectedFolderPathAlias = null;
				p2NavigationKey++; // force re-navigation even for the same path
			});
		}

		// P3: browse / preview / empty
		if (!saved.p3Path) {
			p3Actions.resetToEmpty();
		} else if (saved.p3Mode === 'preview' && saved.p3PreviewPath) {
			p3Actions.restoreState({
				currentPath: saved.p3Path,
				previewPath: saved.p3PreviewPath,
				panelMode: 'preview'
			});
		} else {
			p3Actions.openFolder(saved.p3Path, { stealFocus: false });
		}
	});
	// ---------------------------------------------------------------------

	// ✅ Sync selectedFolderPath with P2_State for startup coordination (with circuit breaker)
	$effect(() => {
		// Skip sync during session restore - session already sets selectedFolderPath
		const isRestoringSession = !hasCompletedInitialSync && isFirstLoad;

		// 🔍 SEARCH: "p2 sync effect trace" - llog P2_State→selectedFolderPath sync
	(window as any).llog?.('Tab1-P2Sync', 'CHECK', `P2cur=${$P2_State?.currentFolder ?? 'EMPTY'}|selPath=${selectedFolderPath}|lock=${reactiveUpdateLock}|canRender=${canRenderPanels}|isRestoring=${isRestoringSession}`, 'effect eval');
	if (
			!reactiveUpdateLock &&
			$P2_State?.currentFolder &&
			!selectedFolderPath &&
			canRenderPanels &&
			!isRestoringSession
		) {
			reactiveUpdateLock = true;
			(window as any).llog?.('Tab1-P2Sync', 'SYNC', `path=${$P2_State.currentFolder}`, 'syncing to selectedFolderPath');
			beat('[Tab1Layout] P2-sync');
			log.info(SCOPE, 'p2.sync', 'Syncing P2 currentFolder to selectedFolderPath', {
				currentFolder: $P2_State.currentFolder
			});
			safeSet(() => {
				selectedFolderPath = $P2_State.currentFolder;
				selectedFolderName =
					$P2_State.currentFolder.split(/[/\\]/).pop() || $P2_State.currentFolder;
			});
			// Unlock after DOM update
			tick().then(() => {
				reactiveUpdateLock = false;
				hasCompletedInitialSync = true;
				beat('[Tab1Layout] P2-sync-complete');
			});
		}
	});

	// Conditional render check (kept for clarity)
	$effect(() => {
		log.debug(SCOPE, 'render.check', 'Conditional check', {
			canRenderPanels,
			isFirstLoad,
			sessionMode,
			sessionRestorationComplete: $sessionRestorationComplete,
			selectedFolderPath: !!selectedFolderPath,
			uiReadyLegacy,
			uiReadyHybrid
		});
	});
	// -----------------------------------------------------

	// ------------ SESSION MANAGER HANDLERS ---------------
	function handleSessionRestored(session: any) {
		const cycle = newCycle();
		beat('[Tab1Layout] session-restored');

		// Defensive check: ensure session exists and has panels structure
		if (!session || typeof session !== 'object') {
			log.debug(SCOPE, 'session.empty', 'No saved session data (first run or cleared)', {
				hasSession: !!session
			});
			return;
		}

		if (!session.panels || typeof session.panels !== 'object') {
			log.debug(SCOPE, 'session.nopanels', 'Session has no panels data', {
				hasPanels: !!session.panels
			});
			return;
		}

		log.debug(SCOPE, 'session.payload', 'Session restored payload', {
			P1: session.panels?.P1,
			P2: session.panels?.P2,
			selectedFolder: session.panels?.P1?.selectedFolder
		});

		// Apply restored session to panel navigation states
		const p1Sel = session?.panels?.P1?.selectedFolder;
		if (p1Sel && p1Sel !== 'This PC') {
			log.debug(SCOPE, 'session.p1', 'Restoring P1 selectedFolder', { p1Sel });
			safeSet(() => {
				selectedFolderPath = p1Sel;
				selectedFolderName = p1Sel.split(/[/\\]/).pop() || p1Sel;
			});
		} else {
			log.debug(SCOPE, 'session.p1.empty', 'Session has no valid P1 selectedFolder, keeping empty');
		}

		const p2Cur = session?.panels?.P2?.currentFolder;
		// 🔍 SEARCH: "p2 restore Tab1 path" - llog trace for P2 session restore
		(window as any).llog?.('Tab1-Restore', 'P2_DATA', `cur=${p2Cur ?? 'EMPTY'}|selectedFolderPath=${selectedFolderPath}`, 'P2 restore check');
		if (p2Cur) {
			log.debug(SCOPE, 'session.p2', 'Restoring P2 currentFolder from session', { p2Cur });
			(window as any).llog?.('Tab1-Restore', 'P2_SET', `path=${p2Cur}`, 'setting selectedFolderPath');
			safeSet(() => {
				selectedFolderPath = p2Cur;
				selectedFolderName = p2Cur.split(/[/\\]/).pop() || p2Cur;
			});
			(window as any).llog?.('Tab1-Restore', 'P2_AFTER_SET', `selectedFolderPath=${selectedFolderPath}`, 'after safeSet');
		} else {
			log.debug(SCOPE, 'session.p2.empty', 'Session has no valid P2 currentFolder, keeping empty');
			(window as any).llog?.('Tab1-Restore', 'P2_EMPTY', '', 'no P2 currentFolder in session');
		}

		safeSet(() => {
			isFirstLoad = false;
			// sessionRestorationComplete is now managed by startupCoordinator store
		});

		// Ignore any late continuations from older lifecycles
		if (cycle !== lifecycleId) {
			log.debug(SCOPE, 'session.stale', 'Ignored stale session restoration cycle', {
				cycle,
				lifecycleId
			});
		}

		log.debug(SCOPE, 'session.complete', 'Session restoration complete', {
			selectedFolderPath,
			selectedFolderName,
			currentNavigationPath,
			currentNavigationName,
			isFirstLoad,
			sessionRestorationComplete
		});
	}

	function handleFirstTimeLoad() {
		beat('[Tab1Layout] first-time-load');
		log.debug(SCOPE, 'first.load', 'First-time load detected');
		safeSet(() => {
			isFirstLoad = false;
			// sessionRestorationComplete is now managed by startupCoordinator store
		});
	}
	// -----------------------------------------------------

	// ------------ P1 HANDLERS ----------------------------
	function handleFolderSelected(
		detail: { path: string; name: string; isDirectory: boolean; isDrive: boolean; isPinned?: boolean }
	) {
		const { path, name, isDirectory, isDrive, isPinned } = detail;
		console.log('[Tab1Layout] handleFolderSelected:', { path, name, isDirectory, isDrive, isPinned });
		log.debug(SCOPE, 'p1.select', 'P1 handleFolderSelected', { path, name, isDirectory, isDrive, isPinned });

		// "This PC" special view: swap P2 content without touching the previous
		// folder path, so ✕ close (history back) restores the prior P2 panel.
		if (path === 'This PC') {
			if (get(p2Mode) === 'THISPC') return closeThisPcView();
			p2ModeActions.setThisPcMode();
			return;
		}

		// 🕐 CHANGED: 2026-11-20 00:00 — "Recent" sentinel from the P1 Recent row:
		// swap P2 to the Recent Files & Folders view (same pattern as "This PC").
		if (path === 'Recent') {
			p2ModeActions.setRecentMode();
			return;
		}

		if (isDirectory || isDrive) {
			// Leaving the This PC / Recent views: any real folder selection restores FILES mode
			// 🕐 CHANGED: 2026-11-20 00:00 — RECENT mode also yields to real folder navigation
			if (get(p2Mode) === 'THISPC' || get(p2Mode) === 'RECENT') p2ModeActions.setFilesMode();
			p1DrivenUpdate = true;
			safeSet(() => {
				selectedFolderPath = path;
				selectedFolderName = name;
				// Pin click: show the pin's friendly label in the breadcrumb; any other route clears it
				selectedFolderPathAlias = isPinned && name ? { label: name, root: path } : null;
				p2NavigationKey++; // Force P2 reactivity even if path unchanged
			});
			console.log('[Tab1Layout] P1 → P2: set FolderTreePanel path (P3 NOT updated)', {
				selectedFolderPath,
				selectedFolderName,
				p2NavigationKey
			});
			log.debug(SCOPE, 'p1.p2', 'P1 → P2: Setting FolderTreePanel path (P3 will NOT update)');
		}
	}

	export function openFolder(path: string, name: string) {
		p2ModeActions.setFilesMode();
		handleFolderSelected({ path, name, isDirectory: true, isDrive: path.endsWith(':\\') });
	}

	/** ✕ on the This PC view: history back — restore previous P2 FILES panel */
	function closeThisPcView() {
		p2ModeActions.setFilesMode();
	}

	// 🕐 CHANGED: 2026-11-20 00:00 — RECENT mode handlers (Recent Files & Folders view)
	/** ✕ on the Recent view: restore previous P2 FILES panel */
	function closeRecentView() {
		p2ModeActions.setFilesMode();
	}

	// Global window event (fallback)
	let _windowFolderSelectedHandler: (e: any) => void;
	onMount(() => {
		_windowFolderSelectedHandler = (e: CustomEvent<any>) => {
			handleFolderSelected(e.detail);
		};
		window.addEventListener('folderSelected', _windowFolderSelectedHandler as EventListener);
	});
	onDestroy(() => {
		if (_windowFolderSelectedHandler) {
			window.removeEventListener('folderSelected', _windowFolderSelectedHandler as EventListener);
		}
	});

	// Visible watcher to confirm selectedFolderPath changes in runtime console
	$effect(() => {
		if (selectedFolderPath) {
			console.log('[Tab1Layout] Reactive: selectedFolderPath changed →', {
				selectedFolderPath,
				selectedFolderName,
				p1DrivenUpdate
			});
		}
	});
	// -----------------------------------------------------

	// ------------ P2 HANDLERS ----------------------------
	function handlePathChanged(data: { path: string; name: string; displayPath: string }) {
		const { path, name, displayPath } = data;
		log.debug(SCOPE, 'p2.path', 'P2 handlePathChanged', {
			path,
			name,
			displayPath,
			p1DrivenUpdate
		});

		if (!p1DrivenUpdate) {
			log.debug(SCOPE, 'p2.update', 'P2 path changed, updating P2 only (P3 auto-load disabled)');
			safeSet(() => {
				// ✅ UPDATE ONLY P2 path (P3 no longer auto-loads folders)
				selectedFolderPath = path; // ← Update P2's folderPath prop
				selectedFolderName = name;
				// Update panel state for session persistence
				panelStateActions.setCurrentFolder('P2', path, 'folder');
				// ❌ REMOVED: P3 auto-load disabled, only file preview on explicit click
				// currentNavigationPath = path;
				// currentNavigationName = name;
			});
			console.log('✅ [Tab1Layout] pathChanged: Updated P2 only:', path);
		} else {
			log.debug(SCOPE, 'p1.driven', 'P1-driven update: P3 will NOT be updated');
			p1DrivenUpdate = false;
		}
	}

	async function handleP2FolderSelected(data: { path: string; name: string; isDirectory: boolean }) {
		const { path, name, isDirectory } = data;
		const cycle = newCycle();
		log.debug(SCOPE, 'p2.select', 'P2 handleFolderSelected', { path, name, isDirectory });

		let isActualFile = false;
		let isActualDir = false;

		try {
			// Prefer fast checks; guard with lifecycle
			const [f, d] = await Promise.all([isFile(path), isDir(path)]);
			if (cycle !== lifecycleId || !alive || isUnloading) return;
			isActualFile = !!f;
			isActualDir = !!d;
		} catch (err) {
			console.warn('[Tab1Layout] isFile/isDir failed → fallback to event flags', err);
		}

		log.debug(SCOPE, 'p2.classify', 'P2 selected classification', {
			path,
			name,
			isDirectory,
			nativeIsFile: isActualFile,
			nativeIsDir: isActualDir,
			finalDecision: isActualFile ? 'FILE' : isActualDir || isDirectory ? 'FOLDER' : 'UNKNOWN'
		});

		if (isActualFile) {
			log.debug(SCOPE, 'p2.p3.file', 'P2 → P3: File selected for preview', { path, name });
			safeSet(() => {
				previewFilePath = path;
				previewFileName = name;
			});
		} else if (isActualDir || isDirectory) {
			// ❌ REMOVED: P3 auto-load for folders disabled
			// Folders only toggle selection (checkbox), no P3 update
			log.debug(SCOPE, 'p2.folder', 'P2: Folder clicked (selection only, P3 auto-load disabled)', {
				path,
				name
			});
		} else {
			console.warn('[Tab1Layout] Filesystem API returned unexpected result; ignoring click');
		}
	}
	// -----------------------------------------------------

	// ------------ P3 HANDLERS ----------------------------
	function handleFolderNavigate(detail: { path: string; name: string }) {
		const { path, name } = detail;
		log.debug(SCOPE, 'p3.navigate', 'P3 handleFolderNavigate', { path, name });

		safeSet(() => {
			// Update BOTH P2 (FolderTree) AND P3 (FileView)
			selectedFolderPath = path;
			selectedFolderName = name;
			currentNavigationPath = path;
			currentNavigationName = name;
			// Clear preview on folder navigation
			previewFilePath = '';
			previewFileName = '';
		});
		log.debug(SCOPE, 'p3.applied', 'P3 → P2/P3 navigation applied');
	}

	// 🔍 SEARCH: "p23 auto show" - auto-open P23 only when P3 opens (not on clipboard change)
	// Track previous P3-open state to detect P3 opening transition
	let prevP3Open = $state($isP3Open);
	$effect(() => {
		const p3Open = $isP3Open;
		const wasP3Closed = !prevP3Open;
		prevP3Open = p3Open;
		// Only auto-show when P3 just opened AND clipboard already has items
		if (wasP3Closed && p3Open && $p23CanAutoShow) {
			p23Actions.show();
		}
	});

	// Auto-hide P23 when clipboard is cleared (e.g. user clicked clipboard bin)
	// Only react to canPaste transitioning false → prevents fighting with manual toggle
	let prevCanPaste = $state($canPaste);
	$effect(() => {
		const cur = $canPaste;
		if (prevCanPaste && !cur && $p23ShouldShow && !$p23SuppressAutoHide) {
			p23Actions.hide();
		}
		prevCanPaste = cur;
	});

	// P3 container element for debugging
	let p3Container = $state<HTMLDivElement | null>(null);

	const panelTabId = $derived($activeTab?.layoutType === 'explorer' ? $activeTab.id : '');
	let resizingTabId = '';
	let p1Container = $state<HTMLDivElement | null>(null);
	let p2Container = $state<HTMLDivElement | null>(null);
	let p23Container = $state<HTMLDivElement | null>(null);
	let p3FileviewContainer = $state<HTMLDivElement | null>(null);
	let p4Container = $state<HTMLDivElement | null>(null);
	let fileCompareContainer = $state<HTMLDivElement | null>(null);

	onMount(tabPanelSizesActions.init);
	$effect(() => {
		if (!$isSessionLoaded || !panelTabId) return;
		const restoredTab = $sessionState.tabs?.find((tab) => tab.id === $sessionState.activeTabId);
		tabPanelSizesActions.migrateLegacy(restoredTab?.layoutType === 'explorer' ? restoredTab.id : panelTabId);
	});

	// 🔍 SEARCH: "file compare host" — while a file comparison is open in THIS explorer tab,
	// P2, P23 and P3 stay mounted (their state is kept: selection, expansion, scroll, a folder
	// comparison) and only step aside for the comparison. The store's `active` flag and the
	// tab it belongs to are the single authority: in another explorer tab the panels are
	// shown as usual, and the comparison is back when the user returns.
	const converterDocked = $derived(converter.view === 'panel');
	const fileCompare = $derived(comparisonFor($activeTab?.id));
	const fileCompareActive = $derived(!converterDocked && !!fileCompare?.active);
	const folderCompareActive = $derived(!converterDocked && !!folderComparison.tabId && folderComparison.tabId === $activeTab?.id);
	const comparisonActive = $derived(fileCompareActive || folderCompareActive);
	const p3ColumnVisible = $derived($p3Visible || converterDocked);
	const canShowPreview = $derived($p3Visible && $p3Mode === 'preview' && !comparisonActive);
	const previewPath = $derived(canShowPreview ? $p3PreviewPath : null);
	const imagePreviewEmpty = $derived(canShowPreview && $p3EmptyAfterImageDelete);
	const showPreview = $derived(!!previewPath || imagePreviewEmpty);

	function backFromPreview() {
		const source = $p3PreviewSource;
		p3Actions.closePreview({ restoreVisibility: true });
		if (source && source !== 'P2' && source !== 'P3') onreturntoworkspace(source);
	}
	const splitMode = $derived(showPreview ? 'preview' : 'browse');

	function shouldBlockPanelTabCycle(target: EventTarget | null): boolean {
		const el = target as HTMLElement | null;
		if (!el || typeof el.closest !== 'function') return false;

		return !!el.closest(
			'input, textarea, select, [contenteditable=""], [contenteditable="true"], [role="textbox"], [role="dialog"], .modal, [data-rename-input="true"], [data-converter-panel], #SideBar'
		);
	}

	function getVisiblePanelCycle(): PanelId[] {
		const cycle: PanelId[] = [];
		if (get(p1Visible)) cycle.push('P1');
		if (get(p2Visible)) cycle.push('P2');
		if (get(isP3Open) || converterDocked) cycle.push('P3');
		return cycle;
	}

	function handleMainPanelTabCycle(event: KeyboardEvent): void {
		if (p0Panels.home || folderCompareActive || event.key !== 'Tab') return;
		if (event.ctrlKey || event.metaKey || event.altKey) return;
		if (event.defaultPrevented) return;
		if (shouldBlockPanelTabCycle(event.target)) return;

		// Keep-alive: Tab1Layout stays mounted (CSS-hidden) while other top-level tabs
		// are active — only cycle P1/P2/P3 focus when the explorer layout is visible
		const activeLayout = get(activeTab)?.layoutType ?? '';
		if (['transfer', 'fileDiff', 'dbhub', 'services', 'clear'].includes(activeLayout)) return;

		const visiblePanels = getVisiblePanelCycle();
		if (visiblePanels.length <= 1) return;

		const currentFocus = activePanel.get().currentPanelFocus;
		const currentIndex = visiblePanels.indexOf(currentFocus);
		const fallbackIndex = event.shiftKey ? visiblePanels.length - 1 : 0;
		const baseIndex = currentIndex >= 0 ? currentIndex : fallbackIndex;
		const nextIndex = event.shiftKey
			? (baseIndex - 1 + visiblePanels.length) % visiblePanels.length
			: (baseIndex + 1) % visiblePanels.length;
		const nextPanel = visiblePanels[nextIndex];

		if (!nextPanel) return;

		event.preventDefault();
		event.stopPropagation();

		// 🔍 SEARCH: "panel tab cycle" | "Tab switch P1 P2 P3"
		// CRITICAL for next agent: plain Tab/Shift+Tab in the main explorer must cycle only between visible P1/P2/P3 panels via activePanel, but dialogs and text inputs must keep their own native Tab handling.
		activePanel.setFocus(nextPanel);
	}

	onMount(() => {
		window.addEventListener('keydown', handleMainPanelTabCycle, true);
		return () => {
			window.removeEventListener('keydown', handleMainPanelTabCycle, true);
		};
	});

	let filePreview: P3Preview | undefined = $state();
	let previewPanel: HTMLDivElement | undefined = $state();

	$effect(() => {
		if ($currentPanelFocus !== 'P3' || !filePreview || converterDocked || p0Panels.home) return;
		if (previewPanel?.getClientRects().length && !previewPanel.contains(document.activeElement)) {
			p3Actions.requestPreviewFocus();
		}
	});

	function followTreeImage(path: string) {
		if (!onfloatingpreviewfocus?.(path)) void filePreview?.followTreeImage(path);
	}

	export async function refreshTab(id: string): Promise<void> {
		p2ModeActions.setFilesMode();
		p2Visible.set(true);
		await tick();
		if ($activeTab?.id === id) await folderTreePanel?.refreshCurrentView();
	}

	export function openFileFind(): boolean {
		return !converterDocked && (filePreview?.openFileFind() ?? false);
	}

	function startPanelResize() {
		resizingTabId = panelTabId;
		if (resizingTabId) tabPanelSizesActions.pause(resizingTabId);
	}

	function getFixedPanels() {
		return [
			['p1Width', p1Container],
			['actionsWidth', p23Container],
			['p4Width', p4Container]
		] as const;
	}

	function finishPanelResize(panels: ResizedPanels | null) {
		const tabId = resizingTabId || panelTabId;
		resizingTabId = '';
		if (!tabId) return;
		if (!panels || tabId !== panelTabId) {
			tabPanelSizesActions.resume(tabId);
			return;
		}

		const { previous, next } = panels;
		const patch: PanelSizes = {};
		for (const [key, panel] of getFixedPanels()) {
			if (panel && (panel === previous || panel === next)) patch[key] = panel.offsetWidth;
		}
		if (!converterDocked && [previous, next].some((panel) => panel === p2Container || panel === p3FileviewContainer)) {
			const p2Width = p2Container?.offsetWidth;
			const p3Width = p3FileviewContainer?.offsetWidth;
			if (p2Width && p3Width) patch[splitMode] = p2Width / (p2Width + p3Width);
		}

		if (Object.keys(patch).length) tabPanelSizesActions.save(tabId, { ...$tabPanelSizes[tabId], ...patch });
		else tabPanelSizesActions.resume(tabId);
	}

	function applyPanelFlex(panel: HTMLElement | null, flex: string) {
		if (!panel) return;
		panel.style.width = '';
		panel.style.flex = flex;
	}

	$effect(() => {
		const sizes: PanelSizes = $tabPanelSizes[panelTabId] ?? {};
		const split = sizes[splitMode];
		let p2Flex = '';
		let p3Flex = '';
		if (converterDocked) {
			if (converter.expanded) {
				p2Flex = '1 1 0%';
				p3Flex = '3 1 0%';
			}
		} else if (p2Container && p3ColumnVisible && typeof split === 'number' && split > 0 && split < 1) {
			p2Flex = `${split * 100} 1 0%`;
			p3Flex = `${(1 - split) * 100} 1 0%`;
		} else if (p2Container && splitMode === 'preview') {
			p2Flex = '1 1 0%';
			p3Flex = '4 1 0%';
		}
		applyPanelFlex(p2Container, p2Flex);
		applyPanelFlex(p3FileviewContainer, p3Flex);
		applyPanelFlex(fileCompareContainer, '');
		for (const [key, panel] of getFixedPanels()) {
			const width = sizes[key];
			applyPanelFlex(panel, typeof width === 'number' && Number.isFinite(width) && width > 0 ? `0 0 ${width}px` : '');
		}
	});

	// Log P3 container dimensions when mounted
	$effect(() => {
		if (p3Container) {
			const rect = p3Container.getBoundingClientRect();
			console.log('[Tab1Layout] 📐 P3 Container Dimensions:', {
				width: rect.width,
				height: rect.height,
				top: rect.top,
				left: rect.left,
				bottom: rect.bottom,
				right: rect.right
			});
		}
	});
	// -----------------------------------------------------
</script>

{#snippet loadingWorkspace()}
	<div class="flex h-full items-center justify-center gap-2 text-sm" role="status">
		<span class="loading loading-spinner loading-sm" aria-hidden="true"></span>
		{$uiText("diff.status.loading", "Loading…")}
	</div>
{/snippet}

{#snippet workspaceLoadError(message: string)}
	<p class="p-4 text-sm text-error" role="alert">{message}</p>
{/snippet}

{#snippet panelDivider()}
	{#key panelTabId}
		<Resizer direction="vertical" onresizestart={startPanelResize} onresizeend={finishPanelResize} />
	{/key}
{/snippet}

<!-- Session Manager - handles session restoration -->
<SessionManager onSessionRestored={handleSessionRestored} onFirstTimeLoad={handleFirstTimeLoad} />

<div class="tab1-layout h-full flex flex-col">
	<div class="main-container">
		<!-- P1: MyPC (Drives, Quick Access) -->
		{#if $p1Visible}
			<!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
			<div
				id="P1"
				bind:this={p1Container}
				class="mypc-container panel"
				class:panel-active={$currentPanelFocus === 'P1'}
				onmousedown={() => activePanel.setFocus('P1')}
				role="region"
				aria-label={$uiText("ui.layout.mypc_panel" /* MyPC Panel */, "MyPC Panel")}
			>
				{#if canRenderPanels}
					<MyPCPanel onfolderSelected={(d) => handleFolderSelected(d)} />
				{:else}
					<div class="panel-loading">
						<div class="loading loading-spinner loading-md"></div>
						<p>{$uiText("ui.layout.initializing_session" /* Initializing session... */, "Initializing session...")}</p>
					</div>
				{/if}
			</div>
			{#if $p2Visible || p3ColumnVisible || $p23ShouldShow || comparisonActive}
				{@render panelDivider()}
			{/if}
		{/if}

		<!-- P2: Folder tree or one of its alternate views -->
		{#if $p2Visible}
		<!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
		<div
			id="P2"
			bind:this={p2Container}
			class="foldertree-container panel"
			style:display={comparisonActive ? 'none' : ''}
			inert={comparisonActive}
			class:panel-active={$currentPanelFocus === 'P2'}
			onmousedown={() => activePanel.setFocus('P2')}
			role="region"
			aria-label={$p2Mode === 'SYSWATCH' ? $uiText("ui.copy.syswatch_panel" /* SysWatch Panel */, "SysWatch Panel") : $p2Mode === 'THISPC' ? $uiText("ui.copy.this_pc_panel" /* This PC Panel */, "This PC Panel") : $p2Mode === 'RECENT' ? $uiText("ui.copy.recent_panel" /* Recent Panel */, "Recent Panel") : $uiText("ui.copy.folder_tree_panel" /* Folder Tree Panel */, "Folder Tree Panel")}
		>
			{#if $p2Mode === 'SYSWATCH'}
				<!-- SysWatch Mode: Registry/System Monitoring -->
				{#await import('$lib/sysWatch/sys-watch-panel.svelte')}
					{@render loadingWorkspace()}
				{:then { default: SysWatchPanel }}
					<SysWatchPanel />
				{:catch}
					{@render workspaceLoadError('Could not load SysWatch.')}
				{/await}
			{:else if $p2Mode === 'THISPC'}
				<!-- This PC Mode: Device and Drives overview -->
				<ThisPCView onClose={closeThisPcView} onOpenDrive={openFolder} />
			{:else if $p2Mode === 'RECENT'}
				<!-- Recent Mode: Recent Files & Folders overview -->
				<RecentView onClose={closeRecentView} onOpenFolder={openFolder} />
			{/if}
			{#if $p2Mode === 'FILES' || $p2Mode === 'THISPC'}
				<!-- Keep the folder tree mounted so This PC preserves sorting, grouping and view mode. -->
				<div style:display={$p2Mode === 'FILES' ? 'contents' : 'none'} inert={$p2Mode === 'THISPC'}>
					<!-- FILES Mode: Standard FolderTreePanel -->
					{#if canRenderPanels}
						{#if $sessionRestorationComplete || sessionMode === 'legacy' || !isFirstLoad}
							{#if selectedFolderPath || !isFirstLoad}
								<!-- IMPORTANT: No {#key selectedFolderPath} to avoid destruction on folder change -->
								{#await import('$lib/P2/FolderTreePanel.svelte')}
									{@render loadingWorkspace()}
								{:then { default: FolderTree }}
									<FolderTree
										bind:this={folderTreePanel}
										panelId="P2"
										folderPath={selectedFolderPath}
										folderName={selectedFolderName}
										navigationKey={p2NavigationKey}
										pathAlias={selectedFolderPathAlias}
										keyboardEnabled={$p2Mode === 'FILES' && !comparisonActive && !p0Panels.home}
										onfilefocus={followTreeImage}
										onpathChanged={handlePathChanged}
										onfolderSelected={handleP2FolderSelected}
									/>
								{:catch}
									{@render workspaceLoadError('Could not load the folder tree.')}
								{/await}
							{:else}
								<div class="panel-placeholder">
									<PanelCloseButton class="absolute right-2 top-1" onclick={panelVisibilityActions.hideP2} />
									<div class="placeholder-content">
										<svg
											class="w-12 h-12 text-base-content/30"
											viewBox="0 0 24 24"
											fill="currentColor"
										>
											<path
												d="M10 4H4c-1.11 0-2 .89-2 2v12c0 1.11.89 2 2 2h16c1.11 0 2-.89 2-2V8c0-1.11-.89-2-2-2h-8l-2-2z"
											/>
										</svg>
										<p class="text-base-content/60">
											{$uiText("ui.layout.select_a_drive_or_folder_from_the_left_panel_to_explor" /* Select a drive or folder from the left panel to explore its contents */, "Select a drive or folder from the left panel to explore its contents")}
										</p>
									</div>
								</div>
							{/if}
						{:else}
							<div class="panel-loading">
								<div class="loading loading-spinner loading-md"></div>
								<p>{$uiText("ui.layout.restoring_session" /* Restoring session... */, "Restoring session...")}</p>
							</div>
						{/if}
					{:else}
						<div class="panel-loading">
							<div class="loading loading-spinner loading-md"></div>
							<p>{$uiText("ui.layout.initializing_session" /* Initializing session... */, "Initializing session...")}</p>
						</div>
					{/if}
				</div>
			{/if}
		</div>

		{#if !comparisonActive && (p3ColumnVisible || $p23ShouldShow)}
			{@render panelDivider()}
		{/if}
		{/if}

		<!-- P23: Actions Panel (between P2 and P3) -->
		{#if $p23ShouldShow && !comparisonActive}
			<div id="P23" bind:this={p23Container} class="p23-container">
				<P23ActionsPanel />
			</div>
			{#if p3ColumnVisible}
				{@render panelDivider()}
			{/if}
		{/if}

		<!-- P3: File View + Preview -->
		<div
			id="P3"
			bind:this={p3FileviewContainer}
			class="fileview-container relative"
			style:display={comparisonActive || !p3ColumnVisible ? 'none' : ''}
			inert={comparisonActive}
		>
			{#if canRenderPanels}
				<div class="absolute inset-0" class:hidden={converterDocked} inert={converterDocked}>
				<NavigableFileViewPanel
					folderPath={selectedFolderPath ? currentNavigationPath : ''}
					folderName={selectedFolderPath ? currentNavigationName : ''}
					onClose={!$p3CurrentPath && !showPreview ? () => p3Actions.setVisible(false) : undefined}
					onfolderNavigate={(d) => handleFolderNavigate(d)}
					onselectionChange={(d) => updateSelection(d.selectedPaths || [])}
				/>

				{#if showSelectAllBar}
					<div class="absolute top-4 left-1/2 transform -translate-x-1/2 z-50">
						<SelectAllBar
							total={selectedFiles.length}
							onCopy={handleCopySelected}
							onCut={handleCutSelected}
							onDelete={handleDeleteSelected}
							onDeselectAll={handleDeselectAll}
							{isDeleting}
							{deleteProgress}
						/>
					</div>
				{/if}

				<!-- P3 Folder Browser - always mounted when path exists, behind preview overlay -->
				{#if $p3Visible && $p3CurrentPath}
					{@const folderPath = $p3CurrentPath}
					<!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
					<div
						bind:this={p3Container}
						class="p3-browse-container panel"
						class:panel-active={$currentPanelFocus === 'P3'}
						inert={showPreview}
						onmousedown={() => activePanel.setFocus('P3')}
						role="region"
						aria-label={$uiText("ui.layout.p3_folder_panel" /* P3 Folder Panel */, "P3 Folder Panel")}
					>
						{#await import('$lib/P3/FolderTreePanel.svelte')}
							{@render loadingWorkspace()}
						{:then { default: P3FolderTreePanel }}
							<P3FolderTreePanel panelId="P3" {folderPath} navigationKey={$p3NavigationKey}
								keyboardEnabled={!showPreview && !comparisonActive && !converterDocked && !p0Panels.home}
								onfilefocus={followTreeImage} />
						{:catch}
							{@render workspaceLoadError('Could not load the folder panel.')}
						{/await}
					</div>
				{/if}

				<!-- Floating Preview Pane (file) - overlays P3 browse panel. It steps aside for a
				     file comparison: its window-level keys must not act on the hidden panel. -->
				{#if showPreview}
					{@const filePath = previewPath}
					<!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
					<div
						bind:this={previewPanel}
						class="absolute inset-0 border-l border-base-300 bg-base-100 flex flex-col z-50"
						style="position: absolute;"
						class:panel-active={$currentPanelFocus === 'P3'}
						onmousedown={() => activePanel.setFocus('P3')}
						role="region"
						aria-label={$uiText("ui.layout.p3_preview_panel" /* P3 Preview Panel */, "P3 Preview Panel")}
					>
						<!-- Preview content -->
						<div class="flex-1 flex flex-col min-h-0 overflow-hidden">
							{#if filePath && $p3PreviewSource === 'documents' && documentRoute(filePath) !== 'preview'}
								<div class="shrink-0 border-b border-base-300 p-2">
									<ArrowBtn id="p3-document-details-back" label={$uiText('system.go_back', 'Go back')}
										direction="left" onclick={backFromPreview} />
								</div>
								<div class="min-h-0 flex-1 overflow-auto p-2">
									{#await import('$lib/office-v1-2/documents/file-details.svelte')}
										{@render loadingWorkspace()}
									{:then { default: FileDetails }}
										<FileDetails path={filePath} opened />
									{:catch}
										{@render workspaceLoadError('Could not load the preview.')}
									{/await}
								</div>
							{:else}
								{#await import('$lib/P3/Preview/P3-preview.svelte')}
									{@render loadingWorkspace()}
								{:then { default: Preview }}
									<Preview bind:this={filePreview} path={filePath}
										suspended={converterDocked || !!p0Panels.home ||
											$previewWindows.some((window) => window.workspace === 'explorer' && window.fromDocuments && !window.minimized)}
										fromDocuments={$p3PreviewSource === 'documents'} onback={backFromPreview}
										imageTrashEnabled={$p3PreviewSource !== 'documents'} {imagePreviewEmpty}
										onclose={$p3PreviewSource === 'documents' ? backFromPreview : undefined} />
								{:catch}
									{@render workspaceLoadError('Could not load the preview.')}
								{/await}
							{/if}
						</div>
					</div>
				{/if}
				</div>
				{#if converterDocked}
					<div class="absolute inset-0 z-50 flex min-h-0 flex-col border-l border-base-300 bg-base-100">
						{#await import('$lib/file-converter/converter-v1-0/panel.svelte')}
							{@render loadingWorkspace()}
						{:then { default: ConverterPanel }}
							<ConverterPanel />
						{:catch}
							{@render workspaceLoadError('Could not load File Converter.')}
						{/await}
					</div>
				{/if}

				<!-- MDI windows rendered on top (stack, grid, tabs – your choice) -->
				{#if mdiDocs.length > 0}
					<div
						class="absolute inset-0 p-2 grid gap-2 pointer-events-none"
						class:grid-cols-1={mdiDocs.length === 1}
						class:grid-cols-2={mdiDocs.length === 2}
						class:grid-cols-3={mdiDocs.length >= 3}
					>
						{#each mdiDocs as d (d.id)}
							<div class="pointer-events-auto">
								<DocumentWindow id={d.id} title={d.title} path={d.path} />
							</div>
						{/each}
					</div>
				{/if}
			{:else}
				<div class="panel-loading">
					<div class="loading loading-spinner loading-md"></div>
					<p>{$uiText("ui.layout.initializing_session" /* Initializing session... */, "Initializing session...")}</p>
				</div>
		{/if}
	</div>

	<!-- File comparison (compare-v1): takes the place of P2, P23 and P3 while it is open in
	     this tab. In another explorer tab it only hides: a comparison still running goes on,
	     and the editors keep their place. -->
	{#if fileCompare?.active || folderComparison.tabId}
		<div
			id="FileCompare"
			bind:this={fileCompareContainer}
			class="file-compare-container"
			style:display={comparisonActive ? '' : 'none'}
		>
			{#if fileCompare?.active}
				<div class="h-full" hidden={!fileCompareActive || folderCompareActive}>
					{#await import('$lib/compare-v1/main.svelte')}
						{@render loadingWorkspace()}
					{:then { default: FileCompare }}
						{#key fileCompare}
							<FileCompare session={fileCompare} onback={oncomparisonback} />
						{/key}
					{:catch}
						{@render workspaceLoadError('Could not load file comparison.')}
					{/await}
				</div>
			{/if}
			{#if folderComparison.tabId}
				<div class="h-full" hidden={!folderCompareActive}>
					{#await import('$lib/features/compare/folder-comparison.svelte')}
						{@render loadingWorkspace()}
					{:then { default: FolderComparison }}
						<FolderComparison />
					{:catch}
						{@render workspaceLoadError('Could not load folder comparison.')}
					{/await}
				</div>
			{/if}
		</div>
	{/if}

	{#if $p4Visible}
			{@render panelDivider()}

			<!-- Right ToolBar (hidden by default) -->
			<div id="P4" bind:this={p4Container} class="toolbar-container">
				<ToolBar tabType="explorer" />
			</div>
		{/if}
	</div>
</div>

<!-- Global Properties Dialog (outside panel stacking contexts) -->
<PropertiesDialog
	visible={$globalPropertiesDialog.visible}
	path={$globalPropertiesDialog.path}
	name={$globalPropertiesDialog.name}
	isDirectory={$globalPropertiesDialog.isDirectory}
	onclose={closeGlobalPropertiesDialog}
/>

<!-- Global Rename Dialogs (outside panel stacking contexts) -->
<RenameErrorDialog />
<RenameConflictDialog />

<!-- Global Clipboard List Snackbar (outside panel stacking contexts) -->
<ClipboardListSnackbar />

<!-- Global Rotate/Flip Toolbar (outside panel stacking contexts — Dialog Pattern Rules) -->
<GlobalRotateMenu />
<!-- Global Search popup (Ctrl+F when no text preview owns the key); portals to body -->

<!-- Global Enhance Panel (outside panel stacking contexts — Dialog Pattern Rules) -->
<EnhancePanel />

<!-- Global Crop Toolbar (outside panel stacking contexts — Dialog Pattern Rules) -->
<GlobalCropToolbar />

<!-- 🔍 Debug Panel - only visible in development -->
<!-- DebugPanel removed - using console-based debug system (Ctrl+Alt+D or debugChevrons()) -->

<style>
	.main-container {
		display: flex;
		flex: 1 1 auto;
		min-height: 0;
		min-width: 0;
		overflow: hidden;
	}

	/* Panel focus indicator - light border on active panel */
	.panel {
		position: relative;
		transition: box-shadow 0.2s ease;
	}

	/* 🔍 SEARCH: "panel border z-index 45" — must be above content/nav but below dropdowns/popups.
	   CRITICAL for next agent:
	   z-index: 45 sits between Panel Nav (30–44) and Dropdowns (50–59).
	   All popups at z-50+ (dropdowns, modals, toasts, snackbars) correctly render above the border.
	   .panel has position:relative WITHOUT explicit z-index → no stacking context trap.
	   See README/border-issue.md for full steel-man analysis. */
	.panel-active::after {
		content: '';
		position: absolute;
		inset: 0;
		border: 2px solid rgba(59, 130, 246, 0.7);
		pointer-events: none;
		z-index: 45;
	}

	.mypc-container {
		flex: 0 0 16%;
		min-width: 140px; /* increased from 100px for better usability */
		max-width: 240px; /* increased from 200px for more space */

		display: flex;
		flex-direction: column;
		height: 100%;

		/* Allow vertical scrollbars from .panel-content, but still prevent horizontal bleed */
		overflow-x: hidden; /* ✅ keep horizontal clipping */
		overflow-y: visible; /* ✅ don't block child scrollbars */

		min-height: 0; /* 🔑 important in nested flex layouts so inner scroll works */
	}

	.foldertree-container {
		flex: 1 1 0%; /* equal share with P3 */
		min-width: 300px;
		overflow: hidden;
		position: relative;
		/* z-index removed: was creating stacking context that trapped
		   P2's position:fixed context menu (z-79) below P3 preview (z-50) */
	}

	/* P3 browse container - matches P2's foldertree-container */
	.p3-browse-container {
		position: absolute;
		inset: 0;
		display: flex;
		flex-direction: column;
		border-left: 1px solid hsl(var(--b3));
		background: hsl(var(--b1));
		z-index: 40;
		overflow: hidden;
	}

	.fileview-container {
		flex: 1 1 0%; /* equal share with P2 */
		min-width: 300px;
		overflow: hidden;
		height: 100%;
		position: relative;
	}

	.p23-container {
		flex: 0 0 7%;
		min-width: 80px;
		max-width: 120px;
		overflow: visible;
		position: relative;
		z-index: 55;
	}

	.toolbar-container {
		flex: 0 0 auto;
		min-width: 50px;
		max-width: 80px;
		width: 50px;
	}

	/* File comparison: the whole width P2 + P23 + P3 had (they are hidden meanwhile). */
	.file-compare-container {
		flex: 1 1 0%;
		min-width: 0;
		height: 100%;
		overflow: hidden;
		position: relative;
	}

	.panel-placeholder,
	.panel-loading {
		height: 100%;
		display: grid;
		place-items: center;
	}
	.placeholder-content {
		display: grid;
		gap: 0.5rem;
		place-items: center;
	}
</style>
