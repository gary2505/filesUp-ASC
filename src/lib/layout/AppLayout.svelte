<!--
====================================================================
FILE: src/lib/layout/AppLayout.svelte
LINES: ~250
USED BY: src/lib/app/App.svelte
PURPOSE: Main application layout component that orchestrates tabs, panels, status bar, and global modals for the filesUp desktop app.
TRIGGER: Imported and mounted in src/lib/app/App.svelte as the root layout component.
EVENT FLOW: UI interactions → tab switches → layout updates → panel renders → clipboard events dispatched globally
FUNCTIONS: handleClipboardCopy, handleClipboardCut, handleClipboardPaste, handleClipboardDelete
CRITICAL:
- Maintain global event dispatching for clipboard operations without breaking panel isolation
- Ensure tab layout switching preserves panel state and doesn't cause re-renders
- Keep status bar and modals properly positioned relative to panels
====================================================================
-->
<script lang="ts">
	import { uiMessage } from '$lib/features/languages/i18n';
	import { tFallback as uiText } from '$lib/features/languages/i18n';
	import { _ } from 'svelte-i18n';
	import TabBar from '$lib/features/tabs/tab-bar.svelte';
	import { activeTab, tabs } from '$lib/features/tabs/active-tab-store';
	import { updateActiveTab } from '$lib/features/settings/settings-store';
	import StatusBar from '$lib/features/statusbar/status-bar.svelte';
	import ClipboardMenu from '$lib/features/clipboard/clipboard-tools.svelte';
	import { clipboardMenuPosition } from '$lib/features/clipboard/menu-position-store';
	import { createDebugLogger } from '$lib/system/logging/unified-logger';

	import type Tab1Layout from '$lib/layout/tabs/Tab1Layout.svelte';
	import { SYSTEM_NAVIGATION_HISTORY, SystemNavigationHistory } from '../../system-v1-0/navigation-history.svelte';
	import { basenameFromPath } from '$lib/P2/parts/folderTreePanelPathUtils';
	import FilesNavBar from '$lib/features/navbars/files-nav-bar.svelte';

	// Global modals and components
	import ExceptionLog from '$lib/system/logging/exception-log.svelte';

	// MDI Document System Components
	import StatusBarShelf from '$lib/features/statusbar/status-bar-shelf.svelte';
	import QuickLook from '$lib/components/viewers/QuickLook.svelte';
	import { closeGlobalSearch, searchPopupStore, showGlobalSearchFind } from '$lib/global-search-v1/stores/search-popup.store';
	import { findTopTab, toggleExplorer } from '$lib/features/sidepanel/p0-navigation';
	import { p0Panels, p0Rail, type DropWorkspace, type HomeDocument } from '$lib/features/sidepanel/p0-panels.svelte';
	import SideBar from '$lib/features/sidepanel/side-panel.svelte';
	import P0Preferences from '$lib/features/sidepanel/p0-preferences.svelte';
	import Resizer, { type ResizedPanels } from '$lib/features/resizer/resizer.svelte';
	import { tabPanelSizes, tabPanelSizesActions } from '$lib/features/tabs/tab-panel-sizes.store';
	import HomePage, { type HomeAction } from '$lib/home-page/homepage-v1-0/home-page.svelte';
	import DocumentPicker from '$lib/home-page/homepage-v1-0/document-picker.svelte';
	import DocumentsHome from '$lib/office-v1-2/documents-v1-1/home.svelte';
	import { documentDrafts } from '$lib/office-v1-2/documents-v1-1/drafts.svelte';
	import DropZone from '$lib/home-page/homepage-v1-0/drop-zone.svelte';
	import { uniquePaths } from '$lib/office-v1-2/documents/model';
	import { openDocumentPreview, openDocumentPreviews, type DocumentPreviewTarget } from '$lib/office-v1-2/documents/open';
	import { documentStats } from '$lib/office-v1-2/documents/service';
	import { normalizePathId } from '$lib/shared/path-id';
	import { openDocumentComparison, openEmptyComparison } from '$lib/compare-v1/service';
	import { comparisonFor, comparisons, confirmComparisons, FileCompareStore, flushComparisons } from '$lib/compare-v1/store.svelte';
	import SaveConfirmation from '$lib/compare-v1/save-confirmation.svelte';
	import ExportReview from '$lib/compare-v1/export-review.svelte';
	import { listCompareRecovery, type RecoveredComparison } from '$lib/compare-v1/recovery';
	import { folderComparison } from '$lib/features/compare/folder-comparison-store.svelte';
	import { p3Actions, p3Mode, p3PreviewSource } from '$lib/P3/Preview/stores/p3.store';
	import { previewWindows, previewWindowsActions } from '$lib/P3/Preview/stores/previewWindows.store';
	import { kindOf } from '$lib/P3/Preview/filetypes';
	import type PreviewWindowComponent from '$lib/P3/Preview/preview-window.svelte';
	import { p2ModeActions } from '$lib/stores/p2Mode.store';
	import { p2Visible, panelVisibilityActions, sidebarVisible } from '$lib/stores/panelVisibility.store';
	import { showSnackbar } from '$lib/features/ui/snackbar.store';
	import TerminalPanel from '$lib/features/sidepanel/terminal-panel.svelte';
	import ConverterHost from '$lib/file-converter/converter-v1-0/host.svelte';
	import { converter } from '$lib/file-converter/converter-v1-0/store.svelte';
	import { conversionPresets } from '$lib/file-converter/converter-v1-0/formats';
	import { panelLayout, toggleP4 } from '$lib/db1hub/stores/panel-layout.store';
	import Button from '$lib/ui/tpl/button.svelte';
	import { onMount, setContext, tick } from 'svelte';
	import { isTauri } from '@tauri-apps/api/core';

	// Create logger for this component
	const log = createDebugLogger('AppLayout');
	const SCOPE = 'app' as const;

	log.debug(SCOPE, 'init', 'AppLayout loading');

	// Get the current tab's layout type
	let layoutType = $derived($activeTab?.layoutType);
	const systemActive = $derived(layoutType === 'services' || layoutType === 'clear');
	const systemHistory = new SystemNavigationHistory(() => {
		p0Panels.home = 'home';
	});
	setContext(SYSTEM_NAVIGATION_HISTORY, systemHistory);
	const systemTool = $derived(systemHistory.current);
	const canGoForwardFromHomepage = $derived(systemHistory.homepageForwardPage !== undefined);

	// Clipboard menu position
	let menuPosition = $derived($clipboardMenuPosition);
	let isFloating = $derived(menuPosition.position === 'floating');
	let showStatusbarLeft = $derived(menuPosition.position === 'statusbar-left');
	let showStatusbarRight = $derived(menuPosition.position === 'statusbar-right');

	// Clipboard actions - dispatch to P2
	function handleClipboardCopy() {
		if (p0Panels.home) return;
		window.dispatchEvent(new CustomEvent('filesup:clipboard-copy'));
	}

	function handleClipboardCut() {
		if (p0Panels.home) return;
		window.dispatchEvent(new CustomEvent('filesup:clipboard-cut'));
	}

	function handleClipboardPaste() {
		if (p0Panels.home) return;
		window.dispatchEvent(new CustomEvent('filesup:clipboard-paste'));
	}

	function handleClipboardDelete(detail: { shiftKey?: boolean } | void) {
		if (p0Panels.home) return;
		const d = detail as { shiftKey?: boolean } | undefined;
		console.log('[AppLayout] Clipboard delete, detail:', d, 'shiftKey:', d?.shiftKey);
		window.dispatchEvent(
			new CustomEvent('filesup:clipboard-delete', {
				detail: { shiftKey: d?.shiftKey ?? false }
			})
		);
	}

	function handleClipboardRename() {
		if (p0Panels.home) return;
		window.dispatchEvent(new CustomEvent('filesup:clipboard-rename'));
	}

	// Explorer is the fallback layout: visible for 'explorer', missing, or unknown layout types
	const otherLayouts = new Set(['transfer', 'fileDiff', 'dbhub', 'services', 'clear']);
	let explorerVisible = $derived(!layoutType || !otherLayouts.has(layoutType));

	let railHidden = $state(false);
	const showRailForLayout = $derived(!!p0Panels.home || (layoutType === 'dbhub' ? !$panelLayout.focusMode
		: $sidebarVisible || layoutType === 'transfer' || layoutType === 'fileDiff'));
	const showRail = $derived(showRailForLayout && !railHidden);
	const railWidth = $derived(!p0Panels.home && $activeTab ? $tabPanelSizes[$activeTab.id]?.p0Width : undefined);
	let rail: HTMLDivElement | undefined = $state();
	let workspace: HTMLDivElement;
	let railResizeTab: string | undefined;
	let railOptionsOpen = $state(false);
	let railOptionsPoint = $state<{ x: number; y: number; align: 'left' | 'right' } | null>(null);

	function restoreRail() {
		if (!showRailForLayout && layoutType !== 'dbhub') panelVisibilityActions.showSidebar();
		railHidden = false;
	}

	function openRailOptions(event: MouseEvent) {
		event.preventDefault();
		const fromKeyboard = event.clientX === 0 && event.clientY === 0;
		const bounds = fromKeyboard && event.target instanceof Element ? event.target.getBoundingClientRect() : null;
		railOptionsPoint = {
			x: bounds ? (p0Rail.position === 'right' ? bounds.right : bounds.left) : event.clientX,
			y: bounds?.bottom ?? event.clientY,
			align: p0Rail.position
		};
		railOptionsOpen = true;
	}

	function finishRailResize(panels: ResizedPanels | null) {
		const tabId = railResizeTab ?? $activeTab?.id;
		railResizeTab = undefined;
		if (tabId && tabId === $activeTab?.id && panels && rail) {
			tabPanelSizesActions.save(tabId, { ...$tabPanelSizes[tabId], p0Width: rail.offsetWidth });
		}
		for (const panel of [workspace, rail]) {
			if (!panel) continue;
			panel.style.flex = '';
			panel.style.width = '';
		}
	}

	let explorerLayout: Tab1Layout | undefined = $state();
	let documentsHome: DocumentsHome | undefined = $state();
	let dragWorkspace = $state<DropWorkspace | null>(null);
	const activeHome = $derived(p0Panels.home ?? dragWorkspace);
	const documentsHomeVisible = $derived(activeHome === 'documents');
	const documentsPreviewOpen = $derived($p3Mode === 'preview' && $p3PreviewSource === 'documents');
	const previewWorkspace = $derived(p0Panels.home === 'documents' ? 'documents'
		: !p0Panels.home && explorerVisible ? 'explorer' : null);
	const visiblePreviews = $derived($previewWindows.filter((preview) => preview.workspace === previewWorkspace));
	const hasPanelPreview = $derived(visiblePreviews.some((preview) => !preview.fromDocuments));
	let previewWindowRefs = $state<Record<string, PreviewWindowComponent | undefined>>({});

	function followFloatingPreview(path: string): boolean {
		if (previewWorkspace !== 'explorer' || kindOf(path) !== 'image') return false;
		const frontWindow = visiblePreviews.filter((preview) => !preview.minimized)
			.sort((a, b) => b.zIndex - a.zIndex)[0];
		if (!frontWindow || frontWindow.fromDocuments || kindOf(frontWindow.path) !== 'image') return false;
		const preview = previewWindowRefs[frontWindow.id];
		if (!preview) return false;
		preview.followTreeImage(path);
		return true;
	}
	let dropRequest: AbortController | undefined;
	let explorerNavigation = $state({ ready: false, currentPath: '' });
	let openingExplorer = false;
	let openingHomeTab = false;

	async function selectExplorerTab(): Promise<string> {
		const tab = findTopTab('explorer');
		if (!tab) throw new Error('File Explorer tab is unavailable');
		if (tab.id !== $activeTab?.id) {
			await updateActiveTab(tab.id);
			await tick();
		}
		return tab.id;
	}

	const fileCompare = $derived(comparisonFor($activeTab?.id));
	const promptSession = $derived(comparisons().find((session) => session.closePrompt));
	const exportReview = $derived(comparisons().find((session) => session.copyReview)?.copyReview);

	async function closeExplorerTools(tabId: string, openingComparison = false): Promise<boolean> {
		const session = comparisonFor(tabId);
		if (!openingComparison && session && !await session.close()) return false;
		converter.view = null;
		if (folderComparison.tabId === tabId) folderComparison.close();
		return true;
	}

	async function openSystemLocation(path: string): Promise<void> {
		if (openingExplorer) return;
		openingExplorer = true;
		try {
			const tabId = await selectExplorerTab();
			if (!explorerLayout) throw new Error('File Explorer is still loading');
			if (!await closeExplorerTools(tabId)) return;
			p0Panels.home = null;
			p2Visible.set(true);
			explorerLayout.openFolder(path, basenameFromPath(path));
		} catch (error) {
			log.warn(SCOPE, 'system.open.location', String(error));
			showSnackbar({ message: uiMessage("ui.copy.could_not_open_the_folder_in_filesup" /* Could not open the folder in FilesUp. */, "Could not open the folder in FilesUp."), kind: 'error' });
		} finally {
			openingExplorer = false;
		}
	}

	const agentInDatabase = $derived(layoutType === 'dbhub' && !p0Panels.home);

	function toggleAgent() {
		if (agentInDatabase) toggleP4();
		else p0Panels.agent = !p0Panels.agent;
	}

	function showWorkspace(format: HomeDocument) {
		systemHistory.openWorkspace(p0Panels.home, format);
		p0Panels.home = format;
	}

	// Rail toggle: a second click on the same workspace icon goes back to the page
	// before it (Home or the explorer), like the workspace's own Back button.
	function toggleWorkspace(format: HomeDocument) {
		if (p0Panels.home === format) {
			const previous = systemHistory.backFromWorkspace(format);
			p0Panels.home = previous !== undefined ? previous : null;
			return;
		}
		showWorkspace(format);
	}

	function backFromDocuments() {
		const previous = systemHistory.backFromWorkspace('documents');
		if (previous !== undefined) p0Panels.home = previous;
	}

	async function backFromComparison() {
		if (!fileCompare) return;
		const page = fileCompare.returnTo;
		if (await fileCompare.close() && page) p0Panels.home = page;
	}

	function previewDropWorkspace(format: DropWorkspace | null) {
		// Keep P2 rendered until the drag ends. Removing its source cancels the native drag.
		if (!p0Panels.home && explorerVisible) dragWorkspace = format;
	}

	function dropInWorkspace(format: DropWorkspace, paths: string[]) {
		dropRequest?.abort();
		const request = new AbortController();
		dropRequest = request;
		showWorkspace(format);
		dragWorkspace = null;
		void openDocuments(format, paths, () => !request.signal.aborted, request.signal).catch((error) => {
			if (!request.signal.aborted && p0Panels.home === format) showSnackbar({ message: String(error), kind: 'error' });
		}).finally(() => { if (dropRequest === request) dropRequest = undefined; });
	}

	async function openHomeAction(action: HomeAction | 'system-forward'): Promise<void> {
		if (openingExplorer || openingHomeTab) return;
		if (action === 'agent') {
			toggleAgent();
			return;
		}
		if (action === 'dbhub' || typeof action === 'object' || action === 'system-forward') {
			if (action === 'system-forward' && !canGoForwardFromHomepage) return;
			const openingSystem = action !== 'dbhub';
			const layout = openingSystem ? 'services' : 'dbhub';
			const tab = findTopTab(layout) ?? (openingSystem ? findTopTab('clear') : undefined);
			openingHomeTab = true;
			try {
				if (!tab) throw new Error(`Tab layout ${layout} is unavailable`);
				if (tab.id !== $activeTab?.id) await updateActiveTab(tab.id);
				if (p0Panels.home !== 'home') return;
				if (action === 'system-forward') {
					if (!canGoForwardFromHomepage) return;
					systemHistory.move(1);
				} else if (typeof action === 'object') {
					systemHistory.open(action.systemTool, { fromHomepage: true });
				}
				p0Panels.home = null;
			} catch (error) {
				log.warn(SCOPE, openingSystem ? 'home.open.system' : 'home.open.database', String(error));
				const message = openingSystem
					? $_('system.could_not_load_system_tools' /* Could not load System Tools. */)
					: uiMessage("ui.copy.could_not_open_database_viewer" /* Could not open Database Viewer. */, "Could not open Database Viewer.");
				showSnackbar({ message, kind: 'error' });
			} finally {
				openingHomeTab = false;
			}
			return;
		}
		if (action === 'documents' || action === 'pdf' || action === 'docx' || action === 'image' ||
			action === 'compress' || action === 'merge' || action === 'split') {
			showWorkspace(action);
			return;
		}
		const view = p0Panels.home;
		openingExplorer = true;
		try {
			const tabId = await selectExplorerTab();
			if (p0Panels.home !== view) return;
			p2ModeActions.setFilesMode();
			if (action !== 'compare' && action !== 'explorer') {
				converter.clearFiles();
				converter.preset = conversionPresets[action];
				converter.addonsOpen = false;
				converter.open();
			} else if (action === 'compare') {
				if (!await closeExplorerTools(tabId, true) || !await openEmptyComparison(tabId, view === 'home' ? view : undefined)) return;
			} else {
				if (!await closeExplorerTools(tabId)) return;
				p2Visible.set(true);
			}
			p0Panels.home = null;
		} catch (error) {
			log.warn(SCOPE, 'home.open', String(error));
			showSnackbar({ message: uiMessage("ui.copy.could_not_open_file_explorer" /* Could not open File Explorer. */, "Could not open File Explorer."), kind: 'error' });
		} finally {
			openingExplorer = false;
		}
	}

	const pdfCommands = { compress: 'compress pdf', merge: 'merge pdf', split: 'split each page' };

	async function compareDocuments(left: string, right: string, isCurrent: () => boolean) {
		if (openingExplorer) return;
		openingExplorer = true;
		try {
			const tabId = await selectExplorerTab();
			if (!isCurrent() || p0Panels.home !== 'documents') return;
			if (!await closeExplorerTools(tabId, true) || !await openDocumentComparison(left, right, tabId)) return;
			p2ModeActions.setFilesMode();
			if (left && right) panelVisibilityActions.hideP1();
			p0Panels.home = null;
		} finally {
			openingExplorer = false;
		}
	}

	async function openDocuments(format: DropWorkspace, paths: string[], isCurrent: () => boolean, signal?: AbortSignal, target?: DocumentPreviewTarget) {
		const unique = uniquePaths(paths.map((path) => ({ path }))).map(({ path }) => path);
		const stats = await documentStats(unique, signal);
		if (!isCurrent() || p0Panels.home !== format) return;
		const files = unique.filter((path) => stats.has(normalizePathId(path)));
		if (!files.length) throw new Error('Select accessible files to open.');
		if (target === 'window') {
			openDocumentPreviews(files, true);
			return;
		}
		const tabId = await selectExplorerTab();
		if (!isCurrent() || p0Panels.home !== format) return;
		if (!await closeExplorerTools(tabId)) return;
		p2ModeActions.setFilesMode();
		if (target === 'panel') {
			openDocumentPreview(files[0], format);
			if (format === 'documents') documentsHome?.selectPreviewedFile(files[0]);
			panelVisibilityActions.focusDocumentPreview();
			railHidden = false;
		} else {
			openDocumentPreviews(files, false, format);
		}
		p0Panels.home = null;
	}

	async function openHomeDocument(format: HomeDocument, path: string, isCurrent: () => boolean): Promise<void> {
		const tabId = await selectExplorerTab();
		if (!isCurrent() || p0Panels.home !== format) return;
		if (!await closeExplorerTools(tabId)) return;
		p2ModeActions.setFilesMode();
		if (format === 'pdf') p3Actions.openPdfV2(path, format);
		else if (format === 'compress' || format === 'merge' || format === 'split') {
			p3Actions.openPreview(path, format, pdfCommands[format]);
		} else p3Actions.openPreview(path, format);
		p0Panels.home = null;
	}

	function handleP0Shortcut(event: KeyboardEvent): void {
		if (p0Panels.home === 'documents' && !event.defaultPrevented) {
			const inDialog = event.target instanceof Element && !!event.target.closest('[role="dialog"], dialog[open]');
			if (event.altKey && !event.ctrlKey && !event.shiftKey && !event.metaKey && !inDialog) {
				if (event.key === 'ArrowLeft') {
					event.preventDefault();
					backFromDocuments();
					return;
				}
				if (event.key === 'ArrowUp' && documentsHome?.goUp()) {
					event.preventDefault();
					event.stopPropagation();
					return;
				}
			}
			if (event.ctrlKey && !event.altKey && !event.shiftKey && !event.metaKey && (event.code === 'KeyF' || event.code === 'KeyO')) {
				if (inDialog) return;
				event.preventDefault();
				event.stopPropagation();
				if (event.code === 'KeyF') documentsHome?.focusSearch();
				else if (!event.repeat) void documentsHome?.pick();
				return;
			}
		}
		if (!event.ctrlKey || event.altKey || event.metaKey || event.defaultPrevented) return;
		const key = event.key.toLowerCase();
		const matches = (letter: string) => key === letter || event.code === `Key${letter.toUpperCase()}`;

		if (event.shiftKey && matches('e')) {
			event.preventDefault();
			event.stopPropagation();
			if (!event.repeat) {
				if (p0Panels.home) void openHomeAction('explorer');
				else void toggleExplorer().catch((error) => log.warn(SCOPE, 'explorer.toggle', String(error)));
			}
			return;
		}

		const replace = !event.shiftKey && matches('h');
		if (!replace && !matches('f')) return;
		if (event.shiftKey && layoutType === 'dbhub' && !p0Panels.home) return;
		const target = event.target;
		if (!event.shiftKey && target instanceof Element && target.closest('[data-file-find-editor] .cm-editor, .cmfw')) return;

		event.preventDefault();
		event.stopPropagation();
		if (!p0Panels.home && !event.shiftKey && !replace && layoutType === 'explorer' && explorerLayout?.openFileFind()) {
			if ($searchPopupStore.open) closeGlobalSearch();
		} else {
			showGlobalSearchFind(replace);
		}
	}

	let recoveredComparisons = $state.raw<RecoveredComparison[]>([]);
	let recoveryOffered = $state(false);
	let recoveringComparison = false;

	async function recoverComparison(): Promise<void> {
		const draft = recoveredComparisons[0];
		const available = $tabs.filter((item) => item.visible && item.layoutType === 'explorer' && !comparisonFor(item.id));
		const tab = available.find((item) => item.id === draft?.metadata.editorState.tabId) ?? available[0];
		if (!draft || !tab || recoveringComparison) return;
		recoveringComparison = true;
		recoveryOffered = true;
		try {
			if (tab.id !== $activeTab?.id) await updateActiveTab(tab.id);
			if (comparisonFor(tab.id) || !new FileCompareStore().restore(draft, tab.id)) return;
			folderComparison.close();
			converter.view = null;
			p0Panels.home = null;
			recoveredComparisons = recoveredComparisons.slice(1);
		} finally {
			recoveringComparison = false;
			recoveryOffered = false;
		}
	}

	$effect(() => {
		const tabId = promptSession?.tabId;
		if (!tabId) return;
		p0Panels.home = null;
		if (converter.view === 'panel') converter.view = null;
		if ($activeTab?.id !== tabId) {
			void updateActiveTab(tabId).catch((error) => log.warn(SCOPE, 'compare.tab', String(error)));
		}
	});

	$effect(() => {
		if (recoveredComparisons.length && $tabs.some((item) => item.visible && item.layoutType === 'explorer' && !comparisonFor(item.id)) && !recoveryOffered) {
			recoveryOffered = true;
			showSnackbar({
				message: uiMessage('diff.recovery.available', 'An unsaved Compare session is available.'),
				actionLabel: uiMessage('diff.recovery.open', 'Recover Compare'),
				onAction: recoverComparison,
				timeoutMs: -1
			});
		}
	});

	onMount(() => {
		const initialHome = p0Panels.home;
		documentDrafts.companion = {
			pending: () => comparisons().some((session) => session.saving || session.dirtySides.length > 0 ||
				['unsaved', 'saving', 'failed'].includes(session.recoveryStatus)),
			confirmClose: confirmComparisons,
			flush: flushComparisons
		};
		void documentDrafts.initialize().then(async () => {
			if (isTauri()) {
				try {
					recoveredComparisons = await listCompareRecovery();
					if (recoveredComparisons.length && p0Panels.home === initialHome) await recoverComparison();
				} catch (error) {
					log.warn(SCOPE, 'compare.recovery', String(error));
				}
			}
			if (!fileCompare?.active && documentDrafts.tabs.length && p0Panels.home === initialHome) {
				systemHistory.openWorkspace(initialHome, 'documents');
				p0Panels.home = 'documents';
			}
		});
		window.addEventListener('keydown', handleP0Shortcut, true);
		return () => {
			documentDrafts.companion = undefined;
			window.removeEventListener('keydown', handleP0Shortcut, true);
		};
	});

	// 🔍 SEARCH: "dbhub lazy-mount keep-alive" — mount DbHubLayout once, then hide via CSS on tab switch
	// CRITICAL for next agent: {#if} destroys DbHubLayout on every tab switch, which calls loadConnections()
	// inside DbHubShell.onMount → resets all statuses to disconnected → forces 15s MSSQL reconnect.
	// Fix: track first activation and keep the component mounted permanently via display:none.
	let dbhubEverActivated = $state(false);
	let searchEverOpened = $state(false);
	$effect(() => {
		if (layoutType === 'dbhub') dbhubEverActivated = true;
		if ($searchPopupStore.open) searchEverOpened = true;
	});

</script>

<svelte:window ondragend={() => dragWorkspace = null} ondrop={() => dragWorkspace = null} />

{#snippet railPanel()}
	<div class="p0-dock" class:right={p0Rail.position === 'right'} class:collapsed={!p0Rail.showText}
		style:--saved-width={railWidth && Number.isFinite(railWidth) ? `${railWidth}px` : undefined} bind:this={rail}>
		<SideBar onOpenExplorer={() => void openHomeAction('explorer')} oncontextmenu={openRailOptions}
			onWorkspace={toggleWorkspace} onWorkspaceDrag={previewDropWorkspace} onWorkspaceDrop={dropInWorkspace} />
	</div>
{/snippet}

{#snippet railDivider()}
	{#if p0Rail.showText && !p0Panels.home}
		<Resizer direction="vertical" onresizestart={() => (railResizeTab = $activeTab?.id)} onresizeend={finishRailResize} />
	{/if}
{/snippet}

<div class="app-shell h-screen flex flex-col bg-base-100">
	<!-- Top Tab Bar -->
	<div id="app-tab-bar" class="tab-bar-container">
		<TabBar {systemTool} onRefreshTab={(id) => void explorerLayout?.refreshTab(id)} />
	</div>

	{#if explorerNavigation.ready}
		<div class="shrink-0" class:hidden={!!p0Panels.home || !explorerVisible}>
			<FilesNavBar tabType="explorer" currentPath={explorerNavigation.currentPath}
				onShowSidebar={railHidden ? restoreRail : undefined} />
		</div>
	{/if}
	{#if layoutType === 'transfer' || layoutType === 'fileDiff'}
		<div class="shrink-0" class:hidden={!!p0Panels.home}>
			{#key layoutType}
				<FilesNavBar tabType={layoutType} onShowSidebar={railHidden ? restoreRail : undefined} />
			{/key}
		</div>
	{/if}
	{#if dbhubEverActivated && !$panelLayout.focusMode}
		<div class="shrink-0" class:hidden={!!p0Panels.home || layoutType !== 'dbhub'}>
			{#await import('$lib/db1hub/shell/TopBar.svelte') then { default: DbHubTopBar }}
				<DbHubTopBar />
			{/await}
		</div>
	{/if}

	<!-- Active Tab Layout - Use {#if} instead of svelte:component for Svelte 5 compatibility -->
	<div class="flex flex-1 min-h-0 overflow-hidden">
		{#if showRail && p0Rail.position === 'left'}
			{@render railPanel()}
			{@render railDivider()}
		{/if}
		<div bind:this={workspace} class="workspace relative flex flex-1 min-h-0 min-w-0 overflow-hidden">
			<div class="tab-content-container flex-1 min-w-0 overflow-hidden" class:hidden={!!p0Panels.home} inert={!!p0Panels.home}>
				<!-- DB1Hub: lazy-mount on first visit, then keep alive with CSS hide/show to preserve connection state -->
				{#if dbhubEverActivated}
					<div class="h-full" class:hidden={layoutType !== 'dbhub'}>
						{#await import('$lib/layout/tabs/DbHubLayout.svelte')}
							<p class="p-4 text-sm" role="status">{$uiText("ui.layout.loading_database_hub" /* Loading Database Hub… */, "Loading Database Hub…")}</p>
						{:then { default: DbHubLayout }}
							<DbHubLayout />
						{:catch}
							<p class="p-4 text-sm text-error" role="alert">{$uiText("ui.layout.could_not_load_database_hub" /* Could not load Database Hub. */, "Could not load Database Hub.")}</p>
						{/await}
					</div>
				{/if}
				<!-- Explorer: always mounted, hidden via CSS on tab switch (keep-alive pattern from DbHubLayout).
				     CRITICAL for next agent: unmounting Tab1Layout on every tab switch (1) re-runs SessionManager
				     restoration (loadSession → onSessionRestored), which overwrites in-memory panel state with the
				     stale disk session, and (2) drops the window 'folderSelected' fallback listener. -->
				<div class="h-full" class:hidden={!explorerVisible}>
					{#await import('$lib/layout/tabs/Tab1Layout.svelte')}
						<p class="p-4 text-sm" role="status">{$uiText("ui.layout.loading_explorer" /* Loading Explorer… */, "Loading Explorer…")}</p>
					{:then { default: ExplorerLayout }}
						<ExplorerLayout
							bind:this={explorerLayout}
							onnavigationchange={(state) => (explorerNavigation = state)}
							onfloatingpreviewfocus={followFloatingPreview}
							oncomparisonback={backFromComparison}
							onreturntoworkspace={(workspace) => (p0Panels.home = workspace)}
						/>
					{:catch}
						<p class="p-4 text-sm text-error" role="alert">{$uiText("ui.layout.could_not_load_explorer" /* Could not load Explorer. */, "Could not load Explorer.")}</p>
					{/await}
				</div>

				<!-- Other tabs conditionally mounted (no long-lived backend sessions to preserve) -->
				{#if layoutType === 'transfer' || layoutType === 'fileDiff'}
					{#await (layoutType === 'transfer'
						? import('$lib/layout/tabs/Tab2Layout.svelte')
						: import('$lib/layout/tabs/Tab3Layout.svelte'))}
						<p class="p-4 text-sm" role="status">{$uiText("ui.layout.loading_tab" /* Loading tab… */, "Loading tab…")}</p>
					{:then { default: TabLayout }}
						<TabLayout />
					{:catch}
						<p class="p-4 text-sm text-error" role="alert">{$uiText("ui.layout.could_not_load_the_tab" /* Could not load the tab. */, "Could not load the tab.")}</p>
					{/await}
				{:else if systemActive}
					{#await import('../../system-v1-0/workspace.svelte')}
						<p class="system-ui p-4" role="status">{$_('system.loading_system_tools' /* Loading System Tools… */)}</p>
					{:then { default: SystemTools }}
						<SystemTools onopenfolder={(path) => void openSystemLocation(path)} />
					{:catch}
						<p class="system-ui p-4 text-error" role="alert">{$_('system.could_not_load_system_tools' /* Could not load System Tools. */)}</p>
					{/await}
				{/if}
			</div>
			{#if documentsHomeVisible || documentsPreviewOpen || fileCompare?.returnTo === 'documents'}
				<div class="min-h-0 min-w-0 flex-1 {dragWorkspace && !p0Panels.home ? 'absolute inset-0 z-30 bg-base-100' : ''}"
					class:hidden={!documentsHomeVisible} inert={!documentsHomeVisible}>
					<DocumentsHome bind:this={documentsHome} explorerPath={explorerNavigation.ready ? explorerNavigation.currentPath : ''}
						dragged={dragWorkspace === 'documents'} canBack={systemHistory.workspaceBackPage('documents') !== undefined}
						onback={backFromDocuments} ondropfiles={(paths) => dropInWorkspace('documents', paths)}
						oncompare={compareDocuments}
						onopen={(paths, isCurrent, target) => openDocuments('documents', paths, isCurrent, undefined, target)} />
				</div>
			{/if}
			{#if activeHome && activeHome !== 'documents'}
				<div class="min-h-0 min-w-0 flex-1 {dragWorkspace && !p0Panels.home ? 'absolute inset-0 z-30 bg-base-100' : ''}">
					{#if activeHome === 'home'}
						<HomePage onaction={(action) => void openHomeAction(action)} onsearch={() => showGlobalSearchFind()}
							onforward={canGoForwardFromHomepage ? () => void openHomeAction('system-forward') : undefined} />
					{:else}
						{@const format = activeHome}
						{#key format}
							<div class="flex h-full min-h-0 flex-col">
								{#if dragWorkspace === 'image'}
									<div class="p-3"><DropZone label="Drag and drop photos and images here" onfiles={(paths) => dropInWorkspace('image', paths)} /></div>
								{/if}
								<div class="min-h-0 flex-1">
									<DocumentPicker {format} explorerPath={explorerNavigation.ready ? explorerNavigation.currentPath : ''}
										dragged={dragWorkspace === 'image'} onopen={(path, isCurrent) => openHomeDocument(format, path, isCurrent)} />
								</div>
								{#if format === 'image' && dragWorkspace !== 'image'}
									<div class="p-3"><DropZone label="Drag and drop photos and images here" onfiles={(paths) => dropInWorkspace('image', paths)} /></div>
								{/if}
							</div>
						{/key}
					{/if}
				</div>
			{/if}
			{#if p0Panels.agent && !agentInDatabase}
				{#await import('$lib/db1hub/panels/P4-AIPanel.svelte')}
					<p class="p-4 text-sm" role="status">{$uiText("ui.layout.loading_ai_agent" /* Loading AI Agent… */, "Loading AI Agent…")}</p>
				{:then { default: P4AIPanel }}
					<P4AIPanel open onToggle={() => (p0Panels.agent = false)} />
				{:catch}
					<p class="p-4 text-sm text-error" role="alert">{$uiText("ui.layout.could_not_load_ai_agent" /* Could not load AI Agent. */, "Could not load AI Agent.")}</p>
				{/await}
			{/if}
		</div>
		{#if showRail && p0Rail.position === 'right'}
			{@render railDivider()}
			{@render railPanel()}
		{/if}
	</div>

	<P0Preferences bind:open={railOptionsOpen} point={railOptionsPoint} onHideSidebar={() => (railHidden = true)} />
	<TerminalPanel />
	<ConverterHost />
	{#if exportReview}
		{#key exportReview}
			<ExportReview review={exportReview} />
		{/key}
	{:else if promptSession}
		{#key promptSession}
			<SaveConfirmation session={promptSession} />
		{/key}
	{/if}

	<!-- Global StatusBar with optional clipboard menu -->
	<div id="app-status-bar" class="status-bar-container"
		class:behind-preview={hasPanelPreview}>
		<div class="status-bar-wrapper">
			{#if railHidden}
				<Button id="show-p0-sidebar" class="btn-ghost btn-xs self-center shrink-0" onclick={restoreRail}>
					{$uiText("ui.common.show_sidebar", "Show Sidebar")}
				</Button>
			{/if}
			<!-- Clipboard menu on statusbar left -->
			{#if showStatusbarLeft}
				<div class="statusbar-clipboard-slot left">
					<ClipboardMenu
						variant="statusbar"
						oncopy={handleClipboardCopy}
						oncut={handleClipboardCut}
						onpaste={handleClipboardPaste}
						ondelete={handleClipboardDelete}
						onrename={handleClipboardRename}
					/>
				</div>
			{/if}

			<div class="status-bar-flex-fill">
				<StatusBar />
			</div>

			<!-- Clipboard menu on statusbar right -->
			{#if showStatusbarRight}
				<div class="statusbar-clipboard-slot right">
					<ClipboardMenu
						variant="statusbar"
						oncopy={handleClipboardCopy}
						oncut={handleClipboardCut}
						onpaste={handleClipboardPaste}
						ondelete={handleClipboardDelete}
						onrename={handleClipboardRename}
					/>
				</div>
			{/if}
		</div>
	</div>

	{#if $previewWindows.length}
		{#await import('$lib/P3/Preview/preview-window.svelte') then { default: PreviewWindow }}
			<div class:preview-layer={hasPanelPreview}>
				{#each $previewWindows as preview (preview.id)}
					{@const visible = preview.workspace === previewWorkspace}
					{@const closePreview = () => previewWindowsActions.close(preview.id)}
					<div hidden={!visible}>
						<PreviewWindow
							bind:this={previewWindowRefs[preview.id]}
							id={preview.id}
							path={preview.path}
							fromDocuments={preview.fromDocuments}
							suspended={!visible || visiblePreviews.some((other) => !other.minimized && other.zIndex > preview.zIndex)}
							title={preview.title}
							x={preview.x}
							y={preview.y}
							width={preview.width}
							height={preview.height}
							minimized={preview.minimized}
							maximized={preview.maximized}
							zIndex={preview.zIndex}
							onclose={closePreview}
							onback={() => {
								closePreview();
								if (preview.returnToWorkspace) p0Panels.home = preview.returnToWorkspace;
							}}
							onfocus={() => previewWindowsActions.focus(preview.id)}
							onpathchange={(current, next) => previewWindowsActions.replacePath(preview.id, current, next)}
							onminimize={() => previewWindowsActions.minimize(preview.id)}
							onmaximize={() => previewWindowsActions.maximize(preview.id)}
							onboundschange={(bounds) => previewWindowsActions.updateBounds(preview.id, bounds)}
							onresetbounds={() => previewWindowsActions.resetBounds(preview.id)}
						/>
					</div>
				{/each}
			</div>
		{:catch}
			{#if visiblePreviews.length}
				<p class="fixed bottom-10 right-4 z-50 rounded bg-base-200 p-3 text-sm text-error" role="alert">
					{$uiText('preview.window.loadFailed', 'Could not load the preview window.')}
				</p>
			{/if}
		{/await}
	{/if}

	<!-- Floating Clipboard Menu -->
	{#if isFloating}
		<ClipboardMenu
			variant="floating"
			oncopy={handleClipboardCopy}
			oncut={handleClipboardCut}
			onpaste={handleClipboardPaste}
			ondelete={handleClipboardDelete}
			onrename={handleClipboardRename}
		/>
	{/if}

	<!-- MDI Document Shelf -->
	<StatusBarShelf />

	<!-- Global Modals -->
	{#if searchEverOpened}
		{#await import('$lib/global-search-v1/global-search.svelte') then { default: GlobalSearch }}
			<GlobalSearch />
		{:catch}
			{#if $searchPopupStore.open}
				<p class="fixed bottom-10 right-4 z-50 rounded bg-base-200 p-3 text-sm text-error" role="alert">
					{$uiText("ui.layout.could_not_load_global_search" /* Could not load Global Search. */, "Could not load Global Search.")}
				</p>
			{/if}
		{/await}
	{/if}
	<ExceptionLog />

	<!-- MDI Quick Look Overlay -->
	<QuickLook />
</div>

<style>
	.app-shell {
		overflow-x: clip;
		font-family:
			'Inter',
			-apple-system,
			BlinkMacSystemFont,
			'Segoe UI',
			Roboto,
			sans-serif;
	}

	.tab-content-container {
		min-height: 0;
	}

	.p0-dock {
		flex: 0 0 var(--saved-width, 11.75rem);
		min-width: 9.5rem;
		max-width: 16rem;
		min-height: 0;
		border-inline-end: 1px solid oklch(var(--bc) / 0.12);
	}

	.p0-dock.right {
		border-inline-end: 0;
		border-inline-start: 1px solid oklch(var(--bc) / 0.12);
	}

	.p0-dock.collapsed { flex-basis: 3.15rem; min-width: 3.15rem; max-width: 3.15rem; }

	@media (max-width: 45rem) {
		.p0-dock { max-width: 11.75rem; }
	}

	.status-bar-container {
		flex-shrink: 0;
		border-top: 1px solid oklch(var(--bc) / 0.1);
		/* 🔍 SEARCH: "status bar always reachable" - keep the single app-wide theme switcher clickable
		   above the docked previews, QuickLook, and image/PDF full modes. */
		position: relative;
		z-index: 700;
	}

	.status-bar-container.behind-preview {
		z-index: 43;
	}

	.preview-layer {
		position: fixed;
		inset: 0;
		z-index: 68;
		pointer-events: none;
	}

	.status-bar-wrapper {
		display: flex;
		align-items: stretch;
		width: 100%;
	}

	.status-bar-flex-fill {
		flex: 1;
		display: flex;
		align-items: stretch;
	}

	.statusbar-clipboard-slot {
		display: flex;
		align-items: center;
		padding: 0 4px;
		background: oklch(var(--b2));
	}

	.statusbar-clipboard-slot.left {
		border-right: 1px solid oklch(var(--bc) / 0.1);
	}

	.statusbar-clipboard-slot.right {
		border-left: 1px solid oklch(var(--bc) / 0.1);
	}
</style>
