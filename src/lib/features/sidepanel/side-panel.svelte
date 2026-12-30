<!--
====================================================================
FILE: src/lib/features/sidepanel/side-panel.svelte
USED BY: src/lib/layout/AppLayout.svelte
PURPOSE: Vertical navigation sidebar providing menu items for section switching, settings access, and app refresh controls
TRIGGER: AppLayout renders the shared rail on the selected side
EVENT FLOW: User clicks menu → selectSection → P2 mode switch/modal open → UI updates
FUNCTIONS: selectSection, handleSettingsClose, handleQuickReload, handleAppRefresh, handleRefreshConfirm, handleRefreshCancel, performFullReset
CRITICAL: Manages P2 mode switching between Files/SysWatch, handles refresh modal state, performs comprehensive app data reset operations
====================================================================
-->
<script lang="ts">
	import { uiMessage } from '$lib/features/languages/i18n';
	import { tFallback as uiText } from '$lib/features/languages/i18n';
	import { createDebugLogger } from '$lib/system/logging/unified-logger';
	import { clearLocalStorageWithPrefix, isLocalStorageAvailable } from '$lib/shared/safe-storage';
	import { panelStateActions } from '$lib/features/sidepanel/side-panel-store';
	import { sessionActions } from '$lib/system/operations/session-restore';
	import { startupCoordinator } from '$lib/system/operations/startup-coordinator';
	import { resetSettings, invalidateSettingsCache } from '$lib/features/settings/settings-io';
	import { logViewerOpen } from '$lib/system/logging/log-viewer-store';
	import {
		clearAll as clearFolderStatsCache,
		saveCacheToStorage
	} from '$lib/folderTree/properties/folder-stats-cache';
	import { p2Mode, p2ModeActions } from '$lib/stores/p2Mode.store';
	import { get } from 'svelte/store';
	import { activeTab } from '$lib/features/tabs/active-tab-store';
	import { updateActiveTab } from '$lib/features/settings/settings-store';
	import { invoke } from '@tauri-apps/api/core';
	import { dev } from '$app/environment';
	import { preview } from '$lib/settings/registry';
	import { _ } from '$lib/features/languages/i18n';
	import { openComparison, openEmptyComparison } from '$lib/compare-v1/service';
	import { comparisonFor, flushComparisons } from '$lib/compare-v1/store.svelte';
	import { folderComparison } from '$lib/features/compare/folder-comparison-store.svelte';
	import { globalSelection } from '$lib/stores/globalSelection.store';
	import { tree as p2Tree } from '$lib/P2/store/tree.store';
	import { tree as p3Tree } from '$lib/P3/store/tree.store';
	import { p3Mode, p3Visible } from '$lib/P3/Preview/stores/p3.store';
	import { pathEq } from '$lib/shared/path-id';
	import { notifyHint } from '$lib/shared/ui/notify';
	import { showSnackbar } from '$lib/features/ui/snackbar.store';
	import Button from '$lib/ui/tpl/button.svelte';
	import WorkspaceIcon from '$lib/home-page/homepage-v1-0/workspace-icon.svelte';
	import { converter } from '$lib/file-converter/converter-v1-0/store.svelte';
	import { findTopTab, toggleExplorer } from './p0-navigation';
	import { p0Panels, p0Rail, type DropWorkspace } from './p0-panels.svelte';
	import { acceptPreviewDrag, getDragPaths, hasDragPaths } from '$lib/folderTree/parts/drag-drop';
	import { p1Visible, p2Visible } from '$lib/stores/panelVisibility.store';
	import { flushBookmarks } from '$lib/features/bookmarks/bookmarks-store';
	import { flushBookmarkGroups } from '$lib/features/bookmarks/bookmarks-groups-store';

	let { onOpenExplorer, oncontextmenu, onWorkspace, onWorkspaceDrag, onWorkspaceDrop }: {
		onOpenExplorer: () => void;
		oncontextmenu: (event: MouseEvent) => void;
		onWorkspace: (workspace: DropWorkspace) => void;
		onWorkspaceDrag: (workspace: DropWorkspace | null) => void;
		onWorkspaceDrop: (workspace: DropWorkspace, paths: string[]) => void;
	} = $props();

	// Create logger for this component
	const log = createDebugLogger('SideBar');
	const SCOPE = 'ui' as const;

	// SideBar vertical menu
	log.debug(SCOPE, 'load', 'Loading vertical menu sidebar');

	/** Clear debug log file (dev mode only) */
	async function clearDebugLog(): Promise<void> {
		if (!dev) return;
		try {
			await invoke('clear_debug_log');
			log.debug(SCOPE, 'debug.clear', 'Cleared .ai/bundles/llog.md');
		} catch (e) {
			log.warn(SCOPE, 'debug.clear.failed', 'Failed to clear debug log', { error: e });
		}
	}

	const id = $props.id();
	let showSettingsModal = $state(false);
	let settingsModal = $state<Promise<typeof import('$lib/features/settings/settings-modal.svelte') | null>>();
	let isRefreshing = $state(false);
	let showRefreshModal = $state(false);
	let fullResetChecked = $state(false);

	// While a top-level tab screen owns the view (System/Transfer/DB1Hub), its icon
	// stays highlighted instead of the local section selection.
	const tabOwnedSection = $derived(
		$activeTab?.layoutType === 'services'
			? 'system'
			: $activeTab?.layoutType === 'transfer'
				? 'transfer'
				: $activeTab?.layoutType === 'dbhub'
					? 'dbhub'
					: ''
	);

	function isSectionActive(id: string): boolean {
		if (id === 'home') return p0Panels.home === 'home';
		if (p0Panels.home) return p0Panels.home === id;
		if (tabOwnedSection) return id === tabOwnedSection;
		if (id === 'syswatch') return $p2Mode === 'SYSWATCH';
		if (id === 'history') return $p2Mode === 'RECENT';
		if (id === 'convert') {
			return $activeTab?.layoutType === 'explorer' && converter.view === 'panel' && !converter.addonsOpen;
		}
		if (id === 'explorer') {
			return $p1Visible && $p2Mode === 'FILES' && converter.view !== 'panel' && !isSectionActive('compare');
		}
		// The comparison icon is on only while the active explorer tab shows it.
		if (id === 'compare') {
			return folderComparison.tabId === $activeTab?.id ||
				!!comparisonFor($activeTab?.id);
		}
		return false;
	}

	const menuItems = $derived([
		[
			{ id: 'home', icon: 'home', label: $_('system.home'), tooltip: $_('p0.tooltip.home') },
			{ id: 'explorer', icon: 'explorer', label: $_('p0.label.explorer'), tooltip: $_('p0.tooltip.explorer'), shortcut: 'Control+Shift+E' },
			{ id: 'compare', icon: 'compare', label: $_('diff.sidebar.label'), tooltip: $_('diff.sidebar.tooltip') },
			{ id: 'convert', icon: 'refresh', label: $_('converter.entry'), tooltip: $_('p0.tooltip.convert') }
		],
		[
			{ id: 'documents', icon: 'documents', label: $_('p0.label.documents'), tooltip: $_('p0.tooltip.documents') },
			{ id: 'image', icon: 'images', label: $_('p0.label.images'), tooltip: $_('p0.tooltip.images') }
		],
		[
			{ id: 'dbhub', icon: 'database', label: $_('p0.label.database'), tooltip: $_('system.browse_and_manage_databases') },
			{ id: 'system', icon: 'system', label: $_('system.system'), tooltip: $_('p0.tooltip.system') }
		],
		[
			{ id: 'settings', icon: 'settings', label: $_('settings'), tooltip: $_('p0.tooltip.settings') },
			{ id: 'refresh', icon: 'refresh', label: $_('p0.label.refresh'), tooltip: $_('p0.tooltip.refresh') }
		],
		[
			{ id: 'history', icon: '🕒', label: $_('ui.sidebar.recent' /* Recent */), tooltip: $_('ui.sidebar.recent_files' /* Recent files and folders */) },
			{ id: 'logs', icon: '🧾', label: $_('log' /* Log */), tooltip: $_('ui.sidebar.open_log' /* Open Log Viewer */) },
			{ id: 'syswatch', icon: '🛡️', label: 'SysWatch', tooltip: $_('ui.sidebar.system_monitor' /* System Monitor */) },
			{ id: 'transfer', icon: '⇆', label: $_('ui.sidebar.transfer' /* Transfer */), tooltip: $_('ui.sidebar.file_transfer' /* File transfer */) }
		]
	]);

	// Open a top-level tab by layoutType — same path as clicking the tab in TabBar
	// (updateActiveTab persists and sets the shared activeTabId store).
	function openTopTab(layoutType: string) {
		const tab = findTopTab(layoutType);
		if (!tab) {
			log.warn(SCOPE, 'tab.missing', 'No top-level tab for layoutType', { layoutType });
			return;
		}
		if (get(activeTab)?.id !== tab.id) {
			updateActiveTab(tab.id).catch((e) =>
				log.warn(SCOPE, 'tab.error', 'Failed to save activeTabId', { error: String(e) })
			);
		}
		return tab.id;
	}

	async function toggleComparison() {
		const current = get(activeTab);
		if (!p0Panels.home && folderComparison.tabId && folderComparison.tabId === current?.id) {
			folderComparison.close();
			return;
		}
		const fileCompare = comparisonFor(current?.id);
		// Toggle off: closing returns to the page the comparison was opened from
		// (Home or a workspace page) instead of dropping into the plain explorer.
		if (!p0Panels.home && fileCompare) {
			const page = fileCompare.returnTo;
			if (await fileCompare.close() && page) p0Panels.home = page;
			return;
		}
		// Toggle on: the comparison is already open in this tab, only hidden behind a
		// workspace page — reveal it instead of opening another one.
		if (p0Panels.home && (fileCompare || folderComparison.tabId === current?.id)) {
			p0Panels.home = null;
			return;
		}

		const explorer = current?.layoutType === 'explorer' && !p0Panels.home ? current : findTopTab('explorer');
		if (!explorer) return;
		const showExplorerSelections = current?.layoutType === 'explorer' && !p0Panels.home;
		const left = showExplorerSelections && get(p2Visible) && get(p2Mode) === 'FILES'
			? globalSelection.getSelectedPaths('P2') : [];
		const right = showExplorerSelections && converter.view !== 'panel' && get(p3Visible) && get(p3Mode) === 'browse'
			? globalSelection.getSelectedPaths('P3') : [];
		if (left.length > 1 || right.length > 1) {
			notifyHint({ messageKey: 'compare.selection.multiple' });
			return;
		}

		function selectedItem(path: string | undefined, tree: typeof p2Tree | typeof p3Tree) {
			if (!path) return;
			return Object.values(tree.get().nodes).find((node) => node?.item?.path && pathEq(node.item.path, path))?.item;
		}
		const leftItem = selectedItem(left[0], p2Tree);
		const rightItem = selectedItem(right[0], p3Tree);
		if ((left.length && !leftItem) || (right.length && !rightItem)) {
			notifyHint({ messageKey: 'compare.selection.unavailable' });
			return;
		}
		if (leftItem && rightItem && leftItem.is_directory !== rightItem.is_directory) {
			notifyHint({ messageKey: 'compare.selection.mixed' });
			return;
		}

		if (leftItem?.is_directory || rightItem?.is_directory) {
			const session = comparisonFor(explorer.id);
			if (session && !await session.close()) return;
			folderComparison.open(leftItem?.path ?? null, rightItem?.path ?? null, explorer.id);
		} else {
			// Opened from a workspace page → closing the comparison returns to it.
			const opened = !leftItem && !rightItem ? await openEmptyComparison(explorer.id, p0Panels.home ?? undefined)
				: await openComparison(leftItem, rightItem, explorer.id);
			if (!opened) return;
			if (folderComparison.tabId === explorer.id) folderComparison.close();
		}
		p0Panels.home = null;
		if (converter.view === 'panel') converter.view = null;
		if (get(activeTab)?.layoutType !== 'explorer') openTopTab('explorer');
	}

	function selectSection(section: string) {
		if (section === 'refresh') {
			handleAppRefresh();
			return;
		}
		if (section === 'home') {
			p0Panels.home = p0Panels.home === 'home' ? null : 'home';
			return;
		}
		if (section === 'documents' || section === 'image') {
			onWorkspace(section);
			return;
		}
		if (section === 'explorer') {
			if (p0Panels.home) onOpenExplorer();
			else void toggleExplorer().catch((error) => log.warn(SCOPE, 'explorer.toggle', String(error)));
			return;
		}
		if (section === 'convert') {
			// Toggle off: the panel is showing in the active explorer tab → close it
			// (same close the compare flow uses) instead of opening it again.
			if (!p0Panels.home && $activeTab?.layoutType === 'explorer' &&
				converter.view === 'panel' && !converter.addonsOpen) {
				converter.view = null;
				return;
			}
			if (!openTopTab('explorer')) return;
			p0Panels.home = null;
			p2ModeActions.setFilesMode();
			converter.preset = null;
			converter.open();
			converter.addonsOpen = false;
			return;
		}
		if (section === 'compare') {
			void toggleComparison();
			return;
		}
		if (section === 'system') {
			const showingSystem = !p0Panels.home && $activeTab?.layoutType === 'services';
			p0Panels.home = null;
			openTopTab(showingSystem ? 'explorer' : 'services');
			return;
		}
		if (section !== 'settings' && section !== 'logs') p0Panels.home = null;
		if (section === 'settings') {
			settingsModal ??= import('$lib/features/settings/settings-modal.svelte').catch((error) => {
				log.warn(SCOPE, 'settings.open', String(error));
				showSettingsModal = false;
				settingsModal = undefined;
				showSnackbar({ message: uiMessage("ui.copy.could_not_load_settings" /* Could not load Settings. */, "Could not load Settings."), kind: 'error' });
				return null;
			});
			showSettingsModal = true;
		} else if (section === 'logs') {
			logViewerOpen.set(true);
		} else if (section === 'syswatch') {
			// Switch P2 to SysWatch mode (lives in the explorer tab)
			// Toggle: a second click while the explorer tab shows SysWatch goes back to Files.
			if ($p2Mode === 'SYSWATCH' && get(activeTab)?.layoutType === 'explorer') {
				p2ModeActions.setFilesMode();
				console.log('[SideBar] Switched back from SysWatch mode');
			} else {
				p2Visible.set(true);
				p2ModeActions.setSysWatchMode();
				openTopTab('explorer');
				console.log('[SideBar] Switched to SysWatch mode');
			}
		} else if (section === 'history') {
			// 🕐 CHANGED: 2026-11-20 00:00 — open the Recent Files & Folders view in P2
			// (same pattern as syswatch: P2 mode swap inside the explorer tab).
			// Toggle: a second click while the explorer tab shows Recent goes back to Files.
			if ($p2Mode === 'RECENT' && get(activeTab)?.layoutType === 'explorer') {
				p2ModeActions.setFilesMode();
				console.log('[SideBar] Switched back from Recent mode');
			} else {
				p2Visible.set(true);
				p2ModeActions.setRecentMode();
				openTopTab('explorer');
				console.log('[SideBar] Switched to Recent mode');
			}
		} else if (section === 'transfer') {
			// ⇄ Toggle: a second click while the transfer tab is already showing
			// goes back to the explorer tab.
			if ($activeTab?.layoutType === 'transfer') {
				openTopTab('explorer');
			} else {
				openTopTab('transfer');
			}
		} else if (section === 'dbhub') {
			// Open the matching top-level tab; explorer stays mounted (AppLayout
			// keep-alive) and SideBar keeps showing on that screen
			openTopTab('dbhub');
		}
	}

	function handleSettingsClose() {
		showSettingsModal = false;
		// console.log('[SideBar] Settings modal closed');
	}

	// 🚀 NEW: Quick reload handler - just reloads with cache bust (for dev/HMR issues)
	// Flush pending bookmark/group writes so they survive the reload (best-effort —
	// save failures are already reported via llog in module-settings).
	async function flushBookmarkWrites(): Promise<void> {
		try {
			await Promise.all([flushBookmarks(), flushBookmarkGroups()]);
		} catch {
			/* best-effort */
		}
	}

	async function handleQuickReload() {
		if (isRefreshing) return;

		isRefreshing = true;
		if (!await flushComparisons()) {
			isRefreshing = false;
			return;
		}
		const saves = await Promise.allSettled([
			sessionActions.flushSave(),
			preview.flushSession(),
			flushBookmarkWrites(),
			saveCacheToStorage(true)
		]);
		for (const save of saves) {
			if (save.status === 'rejected') log.warn(SCOPE, 'reload.quick.save.failed', 'Save before refresh failed', { error: save.reason });
		}
		window.__FILESUP_REFRESHING__ = true;
		try {
			window.location.reload();
		} catch (error) {
			window.__FILESUP_REFRESHING__ = false;
			isRefreshing = false;
			log.error(SCOPE, 'reload.quick.failed', 'Quick reload failed', { error });
		}
	}

	// App refresh handler - opens modal for user choice
	function handleAppRefresh() {
		console.log('🚨 REFRESH BUTTON CLICKED!');
		console.log('🔍 isRefreshing state:', isRefreshing);

		if (isRefreshing) {
			console.log('🚫 Refresh already in progress, aborting');
			return;
		}

		// Reset checkbox state and show modal
		fullResetChecked = false;
		showRefreshModal = true;
	}

	// Handle refresh modal confirm
	async function handleRefreshConfirm() {
		showRefreshModal = false;

		if (fullResetChecked) {
			// Full reset path
			if (await flushComparisons()) await performFullReset();
		} else {
			// Quick reload path
			await handleQuickReload();
		}
	}

	// Handle refresh modal cancel
	function handleRefreshCancel() {
		showRefreshModal = false;
		fullResetChecked = false;
	}

	// 🔍 SEARCH: "manual crash trigger" - intentional unhandled fatal error to test full-screen fallback and crash report flow
	// Intent: Provide deterministic QA trigger for crash-report UX without needing random production failures.
	function handleCrashApp(): void {
		showRefreshModal = false;
		log.warn(SCOPE, 'crash.test.trigger', 'Manual crash test requested from refresh modal');

		setTimeout(() => {
			const x = 1;
			const y = 0;
			const c = x / y;
			throw new Error(`FILESUP_MANUAL_CRASH_TEST: x=${x}, y=${y}, c=${c}`);
		}, 0);
	}

	// Perform full reset operation
	async function performFullReset() {
		// Only set isRefreshing if user confirms
		isRefreshing = true;

		// 🔧 FIX: Set flag early to prevent SessionManager from saving stale session on destroy
		if (typeof window !== 'undefined') {
			(window as any).__FILESUP_REFRESHING__ = true;
		}
		console.log('✅ User confirmed full reset, clearing ALL localStorage...');
		
		log.info(
			SCOPE,
			'reset.full',
			'Full reset requested - clearing all data including settings and reloading'
		);

		// --- CRITICAL: Clear legacy settings (contains sessionState) ---
		try {
			// ✅ CRITICAL FIX: Invalidate settings cache BEFORE reset so next load reads fresh from disk
			invalidateSettingsCache();
			await invoke('legacy_reset_settings');
		} catch (e) {
			console.warn('[Reset] legacy_reset_settings failed:', e);
		}

		// --- Clear all module settings/session files (drawing, pdf, preview, core, db1hub, etc.) ---
		// 🔍 SEARCH: "reset all module data" - deletes drawing-settings, pdf-session, core-*, db1hub-*, etc.
		await preview.flushSession().catch(() => { /* logged by the write queue */ });
		try {
			await invoke('reset_all_module_data');
		} catch (e) {
			console.warn('[Reset] reset_all_module_data failed:', e);
		}

		// --- Optional: Reset new Tauri settings system too ---
		try {
			await resetSettings();
		} catch (e) {
			console.warn('[Reset] resetSettings() failed:', e);
		}

		// 🗑️ Clear debug log in dev mode
		await clearDebugLog();

		// 🗑️ Clear folder stats cache (memory + immediately save empty cache to disk)
		clearFolderStatsCache();
		try {
			await saveCacheToStorage(true); // Force immediate save to persist empty cache
			console.log('✅ Folder stats cache cleared and saved to disk');
		} catch (e) {
			console.warn('⚠️ Failed to save empty folder stats cache:', e);
		}

		try {

			// --- Targeted clear: localStorage (FilesUP-only) ---
			const prefixRE = /^filesup/i; // matches anything starting with "filesup"
			// 🔍 SEARCH: "preserveKeys local storage reset" — keys exempt from reset (currently none)
			const preserveKeys: string[] = [];
			let clearedLocal = 0;

			if (isLocalStorageAvailable()) {
				// Copy keys first to avoid mutating while iterating
				const keys = [];
				for (let i = 0; i < localStorage.length; i++) {
					const key = localStorage.key(i);
					if (key) keys.push(key);
				}

				// First, explicitly clear known session keys
				const knownSessionKeys = [
					'filesup-session',
					'filesup-panel-states',
					'filesup_session_data'
				];

				for (const key of knownSessionKeys) {
					try {
						if (preserveKeys.includes(key as any)) continue;
						if (localStorage.getItem(key) !== null) {
							localStorage.removeItem(key);
							clearedLocal++;
							log.debug(SCOPE, 'reset.session', 'Cleared known session key', { key });
						}
					} catch (e) {
						log.warn(SCOPE, 'reset.session.failed', 'Failed to remove known session key', {
							key,
							error: e
						});
					}
				}

				// Then clear any other keys starting with "filesup"
				for (const key of keys) {
					try {
						// Skip preserved keys explicitly
						if (preserveKeys.includes(key as any)) continue;

						// Skip keys we already cleared
						if (knownSessionKeys.includes(key)) continue;

						// If key looks like ours, remove it
						if (prefixRE.test(key)) {
							localStorage.removeItem(key);
							clearedLocal++;
						}
					} catch (e) {
						log.warn(SCOPE, 'reset.local.failed', 'Failed to remove localStorage key', {
							key,
							error: e
						});
					}
				}
			}

			// --- Clear sessionStorage (safe to nuke fully) ---
			try {
				sessionStorage?.clear();
				log.debug(SCOPE, 'reset.session', 'sessionStorage cleared');
			} catch (e) {
				log.warn(SCOPE, 'reset.session.failed', 'Failed to clear sessionStorage', { error: e });
			}

			// --- Clear Cache Storage entries that look like ours ---
			try {
				if ('caches' in window) {
					const names = await caches.keys();
					for (const name of names) {
						if (prefixRE.test(name)) {
							await caches.delete(name);
							log.debug(SCOPE, 'reset.cache', 'Cache deleted', { name });
						}
					}
				}
			} catch (e) {
				log.warn(SCOPE, 'reset.cache.failed', 'Failed to clear Cache Storage', { error: e });
			}

			// --- Clear IndexedDB databases that look like ours (where supported) ---
			try {
				// Chromium (incl. Tauri WebView2) usually supports indexedDB.databases()
				const anyIDB: any = indexedDB as any;
				if (anyIDB?.databases) {
					const dbs = await anyIDB.databases();
					for (const db of dbs as Array<{ name?: string }>) {
						const name = db?.name;
						if (name && prefixRE.test(name)) {
							await new Promise<void>((resolve, reject) => {
								const req = indexedDB.deleteDatabase(name);
								req.onsuccess = () => resolve();
								req.onerror = () => reject(req.error);
								req.onblocked = () => {
									log.warn(SCOPE, 'reset.indexeddb.blocked', 'Delete blocked for IndexedDB', {
										name
									});
									resolve(); // don't stall reload
								};
							});
							log.debug(SCOPE, 'reset.indexeddb', 'IndexedDB deleted', { name });
						}
					}
				}
			} catch (e) {
				log.warn(SCOPE, 'reset.indexeddb.failed', 'IndexedDB cleanup skipped/failed', { error: e });
			}

			// --- Reset all panel states to initial values ---
			try {
				panelStateActions.resetPanel('P1');
				panelStateActions.resetPanel('P2');
				panelStateActions.resetPanel('P3');
				log.info(SCOPE, 'reset.panels', 'All panel states reset to initial values');
			} catch (e) {
				log.warn(SCOPE, 'reset.panels.failed', 'Failed to reset panel states', { error: e });
			}

			// --- Reset startup coordination and enable skip P2 auto-population ---
			try {
				startupCoordinator.reset();
				startupCoordinator.enableSkipP2AutoPopulation(); // ← KEY: Prevent P2 auto-fill
				log.info(SCOPE, 'reset.startup', 'Startup coordination reset with P2 skip mode enabled');
			} catch (e) {
				log.warn(SCOPE, 'reset.startup.failed', 'Failed to reset startup coordination', {
					error: e
				});
			}

		log.info(SCOPE, 'reset.complete', 'COMPLETE CLEANUP SUMMARY', {
			localStorageCleared: `${clearedLocal} keys`,
			panelStatesReset: 'P1, P2, P3',
			startupCoordinationReset: true,
			browserStorageCleared: true,
			folderStatsCacheCleared: true,
			message: 'All FilesUP data cleared - app will restart with clean state'
		});

		// Small delay to let logs flush
		await new Promise((r) => setTimeout(r, 50));

		// 🔧 FIX: Set flag to prevent SessionManager from saving on destroy
		if (typeof window !== 'undefined') {
			(window as any).__FILESUP_REFRESHING__ = true;
		}

		// Reload app
		window.location.reload();
	} catch (error) {
			log.error(SCOPE, 'reset.failed', 'Failed during refresh flow', { error });
			try {
				window.location.reload();
			} catch (reloadError) {
				log.error(SCOPE, 'reset.reload.failed', 'Fallback reload failed', { reloadError });
				alert(uiMessage("ui.copy.failed_to_refresh_the_application_please_manually_refresh_the_page" /* Failed to refresh the application. Please manually refresh the page. */, "Failed to refresh the application. Please manually refresh the page."));
			}
		} finally {
			// In practice we're navigating away, but keep this clean anyway
			isRefreshing = false;
		}
	}
</script>

<nav id="SideBar" aria-label={$uiText("ui.sidepanel.p0_navigation" /* P0 navigation */, "P0 navigation")} class="p0-rail" class:icon-only={!p0Rail.showText} {oncontextmenu}>
	{#each menuItems as group, index (index)}
		<div class="rail-group">
			{#each group as item (item.id)}
				{@const active = isSectionActive(item.id)}
				{@const target = item.id === 'documents' || item.id === 'image' ? item.id : null}
				<Button id={item.id === 'settings' ? 'settings-button' : `${id}-${item.id}`}
					class="rail-button btn-ghost"
					title={item.tooltip} aria-label={item.label}
					aria-current={active ? 'page' : undefined} aria-keyshortcuts={item.shortcut}
					loading={item.id === 'refresh' && isRefreshing}
					onclick={() => selectSection(item.id)}
					ondragover={target ? (event) => { if (acceptPreviewDrag(event)) onWorkspaceDrag(target); }
						: item.id === 'explorer' ? (event) => { if (hasDragPaths(event)) onWorkspaceDrag(null); } : undefined}
					ondrop={target ? (event) => {
						const paths = getDragPaths(event);
						if (!paths?.length) return;
						event.preventDefault();
						onWorkspaceDrop(target, paths);
					} : undefined}>
					<span class="rail-icon">
						<WorkspaceIcon name={item.icon} />
					</span>
					{#if p0Rail.showText}<span class="rail-label">{item.label}</span>{/if}
				</Button>
			{/each}
		</div>
	{/each}
</nav>

<!-- Refresh Modal -->
{#if showRefreshModal}
	<div class="modal modal-open">
		<div class="modal-box">
			<h3 class="font-bold text-lg">{$uiText("ui.sidepanel.refresh_app" /* Refresh app */, "Refresh app")}</h3>
			<p class="py-4">{$uiText("ui.sidepanel.for_ui_issue_use_quick_reload_just_press_ok" /* For UI issue use quick reload. Just press OK */, "For UI issue use quick reload. Just press OK")}</p>

			<div class="form-control">
				<label class="label cursor-pointer flex items-center gap-0 justify-start">
					<input
						type="checkbox"
						class="checkbox checkbox-primary mr-0"
						bind:checked={fullResetChecked}
					/>
					<span class="label-text px-2 py-1 rounded select-text"
						>{$uiText("ui.sidepanel.full_reset_clean_all_data_and_refresh" /* Full Reset (clean all data and refresh) */, "Full Reset (clean all data and refresh)")}</span
					>
				</label>
			</div>

			{#if fullResetChecked}
				<div class="alert alert-warning mt-4">
					<svg
						xmlns="http://www.w3.org/2000/svg"
						class="stroke-current shrink-0 h-6 w-6"
						fill="none"
						viewBox="0 0 24 24"
					>
						<path
							stroke-linecap="round"
							stroke-linejoin="round"
							stroke-width="2"
							d="M12 9v2m0 4h.01m-6.938 4h13.856c1.54 0 2.502-1.667 1.732-2.5L13.732 4c-.77-.833-1.964-.833-2.732 0L3.732 16.5c-.77.833.192 2.5 1.732 2.5z"
						/>
					</svg>
					<div>
						<h4 class="font-bold">{$uiText("ui.sidepanel.full_reset" /* FULL RESET */, "FULL RESET")}</h4>
						<div class="text-sm">
							{$uiText("ui.sidepanel.this_will" /* This will: */, "This will:")}<br />
							{$uiText("ui.sidepanel.clear_all_filesup_data_sessions_cache_settings" /* • Clear all FilesUP data (sessions, cache, settings) */, "• Clear all FilesUP data (sessions, cache, settings)")}<br />
							{$uiText("ui.sidepanel.preserve_only_theme_and_language" /* • Preserve only theme and language */, "• Preserve only theme and language")}<br />
							{$uiText("ui.sidepanel.refresh_the_app" /* • Refresh the app */, "• Refresh the app")}
						</div>
					</div>
				</div>
			{/if}

			<div class="modal-action !grid grid-cols-2 items-center w-full">
				<div class="justify-self-start">
					<button
						class="btn hover:bg-warning hover:text-warning-content hover:border-warning"
						onclick={handleCrashApp}
						title={$uiText("ui.sidepanel.use_this_to_test_app_crash_handling_and_view_a_crash_r" /* Use this to test app crash handling and view a crash report example. */, "Use this to test app crash handling and view a crash report example.")}
						aria-label={$uiText("ui.sidepanel.use_this_to_test_app_crash_handling_and_view_a_crash_r" /* Use this to test app crash handling and view a crash report example. */, "Use this to test app crash handling and view a crash report example.")}
					>
						{$uiText("ui.sidepanel.crash_app" /* Crash App */, "Crash App")}
					</button>
				</div>
				<div class="justify-self-end flex gap-2">
					<button class="btn" onclick={handleRefreshCancel}>{$uiText("recent.cancel", "Cancel")}</button>
					<button class="btn btn-primary" onclick={handleRefreshConfirm}> {$uiText("ui.common.ok", "OK")} </button>
				</div>
			</div>
		</div>
	</div>
{/if}

<!-- Settings Modal -->
{#if settingsModal}
	{#await settingsModal then module}
		{#if module}
			{@const SettingsModal = module.default}
			<SettingsModal bind:open={showSettingsModal} onclose={handleSettingsClose} />
		{/if}
	{/await}
{/if}

<style>
	.p0-rail {
		display: flex;
		flex-direction: column;
		height: 100%;
		overflow: auto;
		padding: 0.55rem 0.45rem;
		scrollbar-width: thin;
		color: oklch(var(--bc));
		background: linear-gradient(150deg, color-mix(in srgb, oklch(var(--b1)) 87%, #97c6fb),
			color-mix(in srgb, oklch(var(--b2)) 91%, #7cacdf));
	}

	.rail-group {
		display: grid;
		gap: 0.12rem;
	}

	.rail-group + .rail-group {
		margin-top: 0.35rem;
		padding-top: 0.35rem;
		border-top: 1px solid oklch(var(--bc) / 0.13);
	}

	.p0-rail :global(.rail-button) {
		width: 100%;
		min-height: 2.05rem;
		height: auto;
		justify-content: flex-start;
		padding: 0.28rem 0.62rem;
		border-radius: 0.55rem;
		font-size: 0.89rem;
		line-height: 1.2;
		font-weight: 620;
		text-align: start;
	}

	.p0-rail :global(.rail-button > span) { justify-content: flex-start; gap: 0.62rem; }
	.p0-rail :global(.rail-button:is([aria-current='page'], [aria-pressed='true'])) {
		background: linear-gradient(120deg, #0089f4, #0069e5);
		color: white;
		box-shadow: 0 1px 3px #064f9c35;
	}

	.rail-icon {
		display: grid;
		flex: none;
		place-items: center;
		width: 1.55rem;
		height: 1.36rem;
		font-size: 1.36rem;
		color: oklch(var(--bc) / 0.77);
		--workspace-compare: color-mix(in srgb, #9dd3f3 65%, currentColor);
		--workspace-refresh: color-mix(in srgb, #30c6ef 78%, currentColor);
		--workspace-neutral: color-mix(in srgb, #adbccd 65%, currentColor);
	}

	:global(.rail-button:is([aria-current='page'], [aria-pressed='true'])) .rail-icon { color: inherit; }
	.rail-label { white-space: normal; }
	.icon-only { padding-inline: 0.2rem; }
	.icon-only :global(.rail-button), .icon-only :global(.rail-button > span) { justify-content: center; }
	.icon-only :global(.rail-button) { padding-inline: 0; }
</style>
