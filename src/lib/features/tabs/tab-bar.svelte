<script lang="ts">
	import { tFallback } from '$lib/features/languages/i18n';
	import {
		tabs as tabsStore,
		activeTabId as activeTabIdStore,
		type Tab
	} from '$lib/features/tabs/active-tab-store';
	import { onMount, onDestroy, tick } from 'svelte';
	import { get } from 'svelte/store';
	import {
		activeTabId as activeTabIdSetting,
		updateActiveTab
	} from '$lib/features/settings/settings-store';
	import { sessionState, isSessionLoaded, sessionActions } from '$lib/system/operations/session-restore';
	import {
		DEFAULT_TAB_PATHS,
		tabPathsActions,
		type SavedTabPaths
	} from '$lib/features/tabs/tab-paths.store';
	import { cloneTabPreferences, removeTabPreferences } from '$lib/folderTree/tab-preferences.store';
	import { tabDriveNames, tabLabel } from '$lib/features/tabs/tab-label';
	import type { SystemToolView } from '../../../system-v1-0/disk-usage-model';
	import { globalSelection } from '$lib/stores/globalSelection.store';
	import { p2ModeActions } from '$lib/stores/p2Mode.store';
	import { p2Visible } from '$lib/stores/panelVisibility.store';
	import { isDriveRoot } from '$lib/P2/utils/breadcrumbPath';
	import { normalizeForCompare } from '$lib/P2/parts/folderTreePanelPathUtils';
	import { createDebugLogger } from '$lib/system/logging/unified-logger';
	import { p0Panels } from '$lib/features/sidepanel/p0-panels.svelte';
	import { comparisonFor } from '$lib/compare-v1/store.svelte';
	import { base } from '$app/paths';

	const log = createDebugLogger('TabBar');
	const SCOPE = 'ui' as const;

	// Tauri window controls - Use global platform detection
	import { globalIsTauri } from '$lib/stores/platform-store';
	import {
		initializeWindow,
		minimizeWindow,
		toggleMaximize,
		checkIsMaximized,
		isWindowMaximized,
		startDragging
	} from '$lib/tauri/window';
	import { safeCloseWindow } from '$lib/tauri/safe-close-window';
	import { requestPack } from '$lib/db1hub/stores/requested-pack.store';
	import { openGlobalSearch } from '$lib/global-search-v1/stores/search-popup.store';
	import { seedFromActivePanel } from '$lib/global-search-v1/seed-path';
	import { hasLastSearch } from '$lib/global-search-v1/search-session';
	import Popup from '$lib/ui/tpl/popup.svelte';
	import ContextMenu from '$lib/ui/tpl/contex-menu.svelte';
	import type { ContextMenuItem } from '$lib/ui/tpl/context-menu';
	import Button from '$lib/ui/tpl/button.svelte';
	import Input from '$lib/ui/tpl/input.svelte';
	import UiScaleControl from '$lib/features/settings/ui-scale-control.svelte';

	let { onRefreshTab, systemTool = null }: { onRefreshTab: (id: string) => void; systemTool?: SystemToolView } = $props();

	// Use global Tauri detection

	let isMaximized = $state(false);
	let mounted = false;
	let checkInterval: ReturnType<typeof setInterval> | null = null;

	// Initialize window state monitoring when Tauri is available
	$effect(() => {
		if (globalIsTauri && mounted) {
			initializeWindowState();
		}
	});

	async function initializeWindowState() {
		try {
			// Initialize window first
			await initializeWindow();

			// Get initial state
			isMaximized = await checkIsMaximized();

			// Clear any existing interval
			if (checkInterval) {
				clearInterval(checkInterval);
			}

			// Poll for maximize state changes (needed for external window changes)
			checkInterval = setInterval(async () => {
				if (mounted && globalIsTauri) {
					try {
						isMaximized = await checkIsMaximized();
					} catch (error) {
						console.warn('[TabBar] Failed to check maximized state:', error);
					}
				}
			}, 500);
		} catch (error) {
			console.error('[TabBar] Failed to initialize window state:', error);
		}
	}

	// Create default tabs matching existing structure
	// Transfer, DB1Hub and System Tools are reachable via P0 sidebar icons
	// (side-panel.svelte) or re-enabled in the Customize popup
	const tabTypes = [
		{ layoutType: 'explorer', labelKey: 'file_explorer', en: 'File Explorer', visible: true },
		{ layoutType: 'transfer', labelKey: 'file_transfer', en: 'Transfer', visible: false },
		{ layoutType: 'dbhub', labelKey: 'db_hub', en: 'DB1Hub', visible: false },
		{ layoutType: 'services', labelKey: 'services', en: 'System Tools', visible: false }
	];

	const defaultTabs: Tab[] = tabTypes.map((type, i) => ({
		id: String(i + 1),
		title: type.labelKey,
		layoutType: type.layoutType,
		visible: type.visible
	}));

	// Initialize tabs
	let tabs: Tab[] = $state([...defaultTabs]);
	const visibleTabs = $derived(tabs.filter((tab) => tab.visible));
	const displayedTabs = $derived(tabs.filter((tab) =>
		tab.visible || (tab.layoutType === 'services' && tab.id === $activeTabIdStore)
	));
	const systemDrive = DEFAULT_TAB_PATHS.p2Path;

	// 🔖 One-shot activeTabId from settings ("1"-"4" only; applied once in onMount).
	// CRITICAL: this must NOT be a reactive $effect — settings.json re-emits on every
	// theme/language save and would yank a dynamic active tab (duplicate/add) back
	// to the last persisted fixed id. Dynamic ids persist via sessionState instead.
	let tabsHydrated = false;

	// 🔖 One-shot restart restore: when the core session arrives, replace the default
	// tab list with the saved one (incl. dynamic explorer tabs) and restore the
	// saved active tab. Per-tab paths are applied by Tab1Layout's switch effect.
	$effect(() => {
		const session = $sessionState;
		const loaded = $isSessionLoaded;
		if (!loaded || tabsHydrated) return;
		tabsHydrated = true; // latch: local tabs becomes the source of truth after this

		const savedTabs = session.tabs as SavedTabPaths[] | undefined;
		if (!savedTabs?.length) return;

		const merged: Tab[] = savedTabs.map((st) => ({
			id: st.id,
			title: st.layoutType === 'explorer' ? 'file_explorer' : st.title,
			prefix: typeof st.prefix === 'string' ? st.prefix : undefined,
			layoutType: st.layoutType,
			visible: st.visible
		}));
		// Never lose a fixed layout tab (explorer/transfer/dbhub/services)
		for (const def of defaultTabs) {
			if (!merged.some((t) => t.id === def.id)) {
				merged.push({ ...def });
			}
		}
		// At least one visible tab must remain
		if (!merged.some((t) => t.visible)) merged[0].visible = true;

		tabs = merged;
		const savedActive = session.activeTabId;
		const activeTabId =
			typeof savedActive === 'string' && merged.some((t) => t.id === savedActive && t.visible)
				? savedActive
				: (merged.find((t) => t.visible)?.id ?? merged[0].id);

		log.debug(SCOPE, 'hydrate', 'Tabs hydrated from session', {
			count: tabs.length,
			activeTabId
		});
		tabsStore.set(tabs);
		activeTabIdStore.set(activeTabId);
	});

	// Customize popup state
	let showCustomize = $state(false);
	let popupRef: HTMLDivElement | null = $state(null);

	// Window control functions
	async function handleMinimize() {
		if (!globalIsTauri) {
			console.warn('[TabBar] Not in Tauri context, cannot minimize');
			return;
		}
		try {
			await minimizeWindow();
		} catch (error) {
			console.error('[TabBar] Failed to minimize window:', error);
		}
	}

	async function handleMaximize() {
		if (!globalIsTauri) {
			console.warn('[TabBar] Not in Tauri context, cannot maximize');
			return;
		}
		try {
			await toggleMaximize();
			isMaximized = await checkIsMaximized();
		} catch (error) {
			console.error('[TabBar] Failed to toggle maximize state:', error);
		}
	}

	async function handleClose() {
		log.debug(SCOPE, 'close', 'Close button clicked');
		if (!globalIsTauri) {
			log.warn(SCOPE, 'close.notauri', 'Not in Tauri context, cannot close');
			return;
		}
		try {
			log.debug(SCOPE, 'close.safe', 'Calling safeCloseWindow');
			await safeCloseWindow();
			log.debug(SCOPE, 'close.success', 'Window close initiated safely');
		} catch (error) {
			log.error(SCOPE, 'close.error', 'Failed to close window', { error: String(error) });
		}
	}

	// Window dragging functionality
	async function handleStartDrag(event: MouseEvent) {
		if (!globalIsTauri) return;

		// Don't start drag if clicking on buttons or interactive elements
		const target = event.target as HTMLElement;
		if (target.closest('button') || target.closest('input') || target.closest('select')) {
			return;
		}

		log.debug(SCOPE, 'drag', 'Starting window drag');

		try {
			await startDragging();
		} catch (error) {
			log.error(SCOPE, 'drag.error', 'Error starting drag', { error: String(error) });
		}
	}

	async function handleThemeChange(theme: string) {
		log.debug(SCOPE, 'theme.change', 'handleThemeChange called', { theme });

		document.documentElement.setAttribute('data-theme', theme);
		document.body.setAttribute('data-theme', theme);
		log.debug(SCOPE, 'theme.apply', 'Applied theme to HTML and body elements', { theme });
	}

	async function selectTab(tabId: string) {
		p0Panels.home = null;
		log.debug(SCOPE, 'tab.select', 'Selecting tab', { tabId });
		activeTabIdStore.set(tabId);

		// Save to settings using the store system
		try {
			await updateActiveTab(tabId);
			log.debug(SCOPE, 'tab.save', 'Saved activeTabId to settings', { tabId });
		} catch (error) {
			log.warn(SCOPE, 'tab.error', 'Failed to save activeTabId to settings', {
				error: String(error)
			});
		}
	}

	function toggleCustomizePopup() {
		showCustomize = !showCustomize;
	}

	// Ask AI: open DB1Hub tab and switch it to the AI Agent panel.
	// Same tab-switch path as clicking the DB1Hub tab (persist + store update);
	// requestPack works whether DbHubShell is mounted yet or not.
	async function handleAskAi() {
		requestPack('ai-panel');
		const tab = tabs.find((t) => t.layoutType === 'dbhub');
		if (tab) await selectTab(tab.id);
	}

	// 🔍 SEARCH: "top bar search button" — split button (global-search-v1). The icon
	// reopens the LAST search session (results included, nothing re-runs); without a
	// last search it starts a new Text search seeded from the active panel. The chevron
	// opens the menu for starting a new search (Last Search / New … / Quick submenu).
	function handleTopSearch() {
		if (hasLastSearch()) openGlobalSearch('', false, { intent: 'restore' });
		else openGlobalSearch(seedFromActivePanel());
	}

	let gsMenuOpen = $state(false);
	let gsQuickOpen = $state(false);
	/** "Last Search" availability, read when the menu opens (module state + localStorage:
	 *  not reactive). */
	let gsLastAvailable = $state(false);
	/** The chevron the search menu anchors to. */
	let gsMenuAnchor: HTMLElement | null = $state(null);

	function toggleGsMenu() {
		if (gsMenuOpen) {
			gsMenuOpen = false;
			return;
		}
		gsLastAvailable = hasLastSearch();
		gsQuickOpen = false;
		gsMenuOpen = true;
	}

	/** "Last Search" — same as the icon. */
	function openLastSearch() {
		gsMenuOpen = false;
		if (gsLastAvailable) openGlobalSearch('', false, { intent: 'restore' });
	}

	/** Menu "New … Search": keeps the last path + reusable settings, clears Find text and
	 *  results (popup side). Quick keeps its exclusive rule and starts on the scan row. */
	function openNewSearch(mode: 'text' | 'file' | 'folder' | 'quick', quickRow?: 'recent' | 'largest') {
		gsMenuOpen = false;
		openGlobalSearch(seedFromActivePanel(), false, {
			intent: 'new',
			initialMode: mode,
			initialQuickRow: quickRow ?? null
		});
	}

	function publishTabs(activeId = $activeTabIdStore) {
		tabsStore.set(tabs);
		activeTabIdStore.set(activeId);
		sessionActions.debouncedSave();
	}

	async function toggleTab(id: string): Promise<boolean> {
		const session = comparisonFor(id);
		if (tabs.find((tab) => tab.id === id)?.visible && session && !await session.close()) return false;
		tabs = tabs.map((tab) => tab.id === id ? { ...tab, visible: !tab.visible } : tab);
		publishTabs(visibleTabs.find((tab) => tab.id === $activeTabIdStore)?.id ?? visibleTabs[0]?.id);
		return true;
	}

	function insertTab(tab: Tab, afterId?: string) {
		const afterIndex = tabs.findIndex((item) => item.id === afterId);
		const index = afterIndex < 0 ? tabs.length : afterIndex + 1;
		tabs = [...tabs.slice(0, index), tab, ...tabs.slice(index)];
		p0Panels.home = null;
		publishTabs(tab.id);
	}

	function addTab(afterId?: string) {
		const drivePath = globalSelection.getSelectedPaths('P1').find((path) =>
			isDriveRoot(path) || $tabDriveNames.has(normalizeForCompare(path))
		) ?? systemDrive;
		const id = `explorer-${crypto.randomUUID()}`;
		tabPathsActions.initDefaults(id, drivePath);
		p2ModeActions.setFilesMode();
		p2Visible.set(true);
		insertTab({ id, title: 'file_explorer', layoutType: 'explorer', visible: true }, afterId);
	}

	function duplicateTab(id: string) {
		const source = tabs.find((tab) => tab.id === id);
		if (!source) return;

		const newId = `tab-${crypto.randomUUID()}`;
		tabPathsActions.clonePaths(id, newId);
		cloneTabPreferences(id, newId);
		insertTab({ ...source, id: newId, visible: true }, id);
	}

	async function closeTab(id: string) {
		const tab = displayedTabs.find((item) => item.id === id);
		if (!tab) return;
		if (!tab.visible) {
			const fallback = visibleTabs[0];
			if (fallback) void selectTab(fallback.id);
			return;
		}
		if (visibleTabs.length <= 1) return;

		if (defaultTabs.some((tab) => tab.id === id)) {
			if (!await toggleTab(id)) return;
		} else {
			const session = comparisonFor(id);
			if (session && !await session.close()) return;
			tabs = tabs.filter((tab) => tab.id !== id);
			tabPathsActions.removeTab(id);
			publishTabs($activeTabIdStore === id ? visibleTabs[0].id : $activeTabIdStore);
		}
		removeTabPreferences(id);
	}

	let contextOpen = $state(false);
	let contextTabId = $state('');
	let contextAnchor = $state<HTMLButtonElement | null>(null);
	let contextPoint = $state<{ x: number; y: number } | null>(null);
	const contextTab = $derived(tabs.find((tab) => tab.id === contextTabId));
	const contextItems: ContextMenuItem[] = $derived([
		{ id: 'prefix', label: $tFallback('tabbar.add_prefix', 'Add prefix') },
		{ id: 'duplicate', label: $tFallback('tabbar.duplicate_tab', 'Duplicate tab') },
		{ id: 'new-right', label: $tFallback('tabbar.new_tab_right', 'New tab to the right') },
		{ id: 'refresh', label: $tFallback('tabbar.refresh_tab', 'Refresh tab'), disabled: contextTab?.layoutType !== 'explorer' },
		{ id: 'close', label: $tFallback('tabbar.close_tab', 'Close tab'), disabled: visibleTabs.length <= 1 && contextTab?.visible !== false }
	]);

	function showTabContextMenu(event: MouseEvent & { currentTarget: HTMLButtonElement }, id: string) {
		event.preventDefault();
		event.currentTarget.focus();
		contextTabId = id;
		contextAnchor = event.currentTarget;
		contextPoint = event.detail === 0 && !event.clientX && !event.clientY
			? null
			: { x: event.clientX, y: event.clientY };
		contextOpen = true;
	}

	let prefixOpen = $state(false);
	let prefixTabId = $state('');
	let prefixDraft = $state('');
	let prefixPoint = $state<{ x: number; y: number } | null>(null);
	const prefixPlaceholder = $derived($tFallback('tabbar.prefix_placeholder', 'Prefix'));

	async function handleTabAction(action: string) {
		const tab = contextTab;
		if (!tab) return;
		switch (action) {
			case 'prefix': {
				const anchor = contextAnchor;
				if (!anchor) return;
				prefixTabId = tab.id;
				prefixDraft = tab.prefix ?? '';
				await tick();
				const { left, bottom } = anchor.getBoundingClientRect();
				prefixPoint = { x: left, y: bottom };
				prefixOpen = true;
				break;
			}
			case 'duplicate':
				duplicateTab(tab.id);
				break;
			case 'new-right':
				addTab(tab.id);
				break;
			case 'refresh':
				void selectTab(tab.id);
				onRefreshTab(tab.id);
				break;
			case 'close':
				await closeTab(tab.id);
				break;
		}
	}

	function savePrefix(event: SubmitEvent) {
		event.preventDefault();
		const prefix = prefixDraft.trim() || undefined;
		tabs = tabs.map((tab) => tab.id === prefixTabId ? { ...tab, prefix } : tab);
		publishTabs();
		prefixOpen = false;
	}

	function handleClickOutside(event: MouseEvent) {
		const customizeBtn = document.getElementById('customize-tabs-btn');
		if (
			showCustomize &&
			popupRef &&
			!popupRef.contains(event.target as Node) &&
			customizeBtn &&
			!customizeBtn.contains(event.target as Node)
		) {
			showCustomize = false;
		}
	}

	function handleEscape(event: KeyboardEvent) {
		if (showCustomize && event.key === 'Escape') {
			showCustomize = false;
		}
	}

	// ========================================================================
	// 🎹 Ctrl+T: New Tab Handler
	// ========================================================================
	function handleNewTab() {
		addTab();
	}

	// Initialize the stores on component mount
	onMount(async () => {
		log.debug(SCOPE, 'mount', 'onMount called - setting mounted = true');
		mounted = true;
		log.debug(SCOPE, 'mount.platform', 'globalIsTauri at mount', { globalIsTauri });

		// Settings are already initialized in App.svelte, just set initial values
		tabsStore.set(tabs);
		if (!get(activeTabIdStore)) activeTabIdStore.set('1');

		// 🔖 One-shot: apply persisted settings activeTabId ("1"-"4") if the session
		// hasn't already hydrated a different (dynamic) active tab
		if (!tabsHydrated) {
			const settingId = get(activeTabIdSetting);
			activeTabIdStore.set(visibleTabs.some((tab) => tab.id === settingId) ? settingId : '1');
		}
		// Use event registry to prevent duplicates
		import('$lib/shared/eventRegistry').then(({ on }) => {
			on(document, 'mousedown', 'tabBar:clickOutside', (e: Event) =>
				handleClickOutside(e as MouseEvent)
			);
			on(document, 'keydown', 'tabBar:escape', (e: Event) => handleEscape(e as KeyboardEvent));
		});

		// Listen for Ctrl+T new-tab event
		window.addEventListener('filesup:new-tab', handleNewTab);

		// Initialize window state if Tauri is available
		if (globalIsTauri) {
			log.debug(SCOPE, 'mount.tauri', 'Tauri is available, initializing window state');
			await initializeWindowState();
		} else {
			log.debug(SCOPE, 'mount.browser', 'Tauri not available - window controls will be disabled');
		}

		log.debug(SCOPE, 'mount.complete', 'Component initialized', { activeTabId: $activeTabIdStore });
	});

	onDestroy(() => {
		mounted = false;
		window.removeEventListener('filesup:new-tab', handleNewTab);
		if (checkInterval) {
			clearInterval(checkInterval);
			checkInterval = null;
		}
		document.removeEventListener('mousedown', handleClickOutside);
		document.removeEventListener('keydown', handleEscape);
	});
</script>

<ContextMenu id="explorer-tab-menu" bind:open={contextOpen} anchorEl={contextAnchor}
	point={contextPoint} items={contextItems} title={$tFallback('tabbar.actions', 'Tab actions')}
	closeLabel={$tFallback('tabbar.close_actions', 'Close tab actions')}
	quickLabel={$tFallback('tabbar.quick_actions', 'Quick actions')} onAction={handleTabAction} />

<Popup id="explorer-tab-prefix" bind:open={prefixOpen} point={prefixPoint}
	title={$tFallback('tabbar.add_prefix', 'Add prefix')} thinHeader compact width="320px" closeOnInsideContextMenu={false}>
	<form onsubmit={savePrefix} class="flex flex-col gap-3">
		<Input id="explorer-tab-prefix-input" placeholder={prefixPlaceholder} ariaLabel={prefixPlaceholder}
			bind:value={prefixDraft} initialFocus selectInitialValue />
		<div class="flex justify-end gap-2">
			<Button id="explorer-tab-prefix-cancel" variant="dialog" onclick={() => prefixOpen = false}>{$tFallback('common.cancel', 'Cancel')}</Button>
			<Button id="explorer-tab-prefix-save" variant="dialog-primary" type="submit">{$tFallback('common.save', 'Save')}</Button>
		</div>
	</form>
</Popup>

<div
	class="tab-bar bg-base-200 border-b border-base-content/10 px-4 py-2 flex items-center justify-between"
	class:home-mode={p0Panels.home === 'home'}
>
	<div class="flex min-w-0 items-center gap-2">
		{#if p0Panels.home === 'home'}
			<div class="home-brand flex shrink-0 items-center gap-2 pr-2 font-bold">
				<img class="h-7 w-7" src={`${base}/filesUp-cube-icon.png`} alt="" />
				<span>FilesUp</span>
			</div>
		{/if}
		<!-- Customize Tabs Button -->
		<button
			id="customize-tabs-btn"
			class="btn btn-xs btn-ghost mr-2 !rounded-none"
			aria-label={$tFallback("ui.tabs.customize_tabs_2" /* Customize tabs */, "Customize tabs")}
			title={$tFallback("ui.tabs.customize_tabs_2" /* Customize tabs */, "Customize tabs")}
			onclick={(e) => {
				e.stopPropagation();
				toggleCustomizePopup();
			}}
			aria-haspopup="dialog"
			aria-expanded={showCustomize}
			aria-controls="customize-popup"
		>
			<!-- 4 horizontal lines icon -->
			<svg
				width="16"
				height="16"
				viewBox="0 0 24 24"
				fill="none"
				stroke="currentColor"
				stroke-width="2"
				stroke-linecap="round"
				stroke-linejoin="round"
			>
				<line x1="4" y1="6" x2="20" y2="6" />
				<line x1="4" y1="10" x2="20" y2="10" />
				<line x1="4" y1="14" x2="20" y2="14" />
				<line x1="4" y1="18" x2="20" y2="18" />
			</svg>
		</button>

		{#if showCustomize}
			<div
				bind:this={popupRef}
				id="customize-popup"
				class="absolute z-50 left-2 top-12 bg-base-100 border border-base-300 rounded shadow p-4 w-56"
				role="dialog"
				tabindex="-1"
			>
				<div class="flex justify-between items-center mb-2">
					<span class="font-bold">{$tFallback("ui.tabs.customize_tabs" /* Customize Tabs */, "Customize Tabs")}</span>
					<button
						class="btn btn-xs btn-ghost"
						aria-label={$tFallback("gs.close" /* Close */, "Close")}
						title={$tFallback("gs.close" /* Close */, "Close")}
						onclick={() => {
							showCustomize = false;
						}}
					>
						<svg
							width="16"
							height="16"
							viewBox="0 0 24 24"
							fill="none"
							stroke="currentColor"
							stroke-width="2"
							stroke-linecap="round"
							stroke-linejoin="round"
						>
							<line x1="18" y1="6" x2="6" y2="18"></line>
							<line x1="6" y1="6" x2="18" y2="18"></line>
						</svg>
					</button>
				</div>
				{#each tabs as tab (tab.id)}
					<label class="flex items-center gap-2 mb-2">
						<input
							type="checkbox"
							checked={tab.visible}
							onchange={(event) => {
								const control = event.currentTarget;
								void toggleTab(tab.id).then((changed) => { if (!changed) control.checked = !!tab.visible; });
							}}
							disabled={visibleTabs.length === 1 && tab.visible}
						/>
						{$tabLabel(tab)}
					</label>
				{/each}
			</div>
		{/if}

		<div class="flex min-w-0 items-center gap-2 overflow-x-auto [-webkit-app-region:no-drag]">
			{#if p0Panels.home === 'home'}
				<div class="home-tab flex shrink-0 items-center gap-3 rounded-lg border border-base-300 px-3">
					<span aria-current="page" class="font-semibold"><span aria-hidden="true" class="text-primary">⌂</span> {$tFallback("system.home", "Home")}</span>
					<Button id="home-tab-close" class="btn-ghost btn-xs" aria-label={$tFallback("ui.tabs.close_home" /* Close Home */, "Close Home")}
						title={$tFallback("ui.tabs.close_home" /* Close Home */, "Close Home")} onclick={() => (p0Panels.home = null)}>×</Button>
				</div>
			{/if}
			{#each displayedTabs as tab (tab.id)}
				{@const tool = tab.layoutType === 'services' && tab.id === $activeTabIdStore ? systemTool : null}
				{@const label = tool === 'free-up-disk' ? $tFallback('free_up_disk', 'Free Up Disk')
					: tool === 'disk-analyzer' ? $tFallback('disk_analyzer', 'Disk Analyzer')
						: tool === 'browser-privacy' ? $tFallback('browser_privacy', 'Browser Privacy')
							: tool === 'installed-apps' ? $tFallback('installed_apps', 'Installed Apps')
							: tool === 'duplicate-files' ? $tFallback('duplicate_files', 'Duplicate Files')
								: tool === 'quick-scan' ? $tFallback('quick_scan', 'Quick Scan')
								: tool === 'recent-changes' ? $tFallback('recent_changes', 'Recent Changes')
								: tool === 'startup-apps' ? $tFallback('startup_apps', 'Startup Apps') : $tabLabel(tab)}
				<div class="relative flex shrink-0 items-center group">
					<button
						class="tab-btn fu-tab-btn max-w-64 truncate pr-20 {!p0Panels.home && $activeTabIdStore === tab.id ? 'fu-tab-btn-active' : 'fu-tab-btn-inactive'}"
						title={label}
						onclick={() => selectTab(tab.id)}
						oncontextmenu={(event) => showTabContextMenu(event, tab.id)}
						aria-haspopup="dialog"
						aria-expanded={contextOpen && contextTabId === tab.id}
					>
						{#if tab.layoutType === 'services'}<span aria-hidden="true">{tool === 'free-up-disk' ? '🧹' : tool === 'disk-analyzer' ? '📊' : tool === 'browser-privacy' ? '🛡️' : tool === 'installed-apps' ? '▦' : tool === 'duplicate-files' ? '📑' : tool === 'quick-scan' ? '🔍' : tool === 'recent-changes' ? '◴' : tool === 'startup-apps' ? '⏻' : '🖥️'}</span>{/if}
						{label}
					</button>

					<!-- Close button (X) — visible on hover only -->
					{#if !tab.visible || visibleTabs.length > 1}
						<button
							type="button"
							class="absolute right-2 top-1/2 -translate-y-1/2 text-xs text-gray-500 btn btn-ghost btn-xs p-0 z-[90] hover:text-red-600 hover:bg-transparent opacity-0 group-hover:opacity-100 transition-opacity"
							style="font-size: 1.1em; font-weight: bold;"
							aria-label={$tFallback("tabbar.close_tab", "Close tab")}
							title={$tFallback("tabbar.close_tab", "Close tab")}
							onclick={(e) => { e.stopPropagation(); void closeTab(tab.id); }}>&times;</button
						>
					{:else}
						<!-- Disabled close button for the last visible tab -->
						<button
							type="button"
							class="absolute right-2 top-1/2 -translate-y-1/2 text-xs text-gray-300 btn btn-ghost btn-xs p-0 z-[85] cursor-not-allowed opacity-0 group-hover:opacity-50 transition-opacity"
							style="font-size: 1.1em; font-weight: bold;"
							aria-label={$tFallback("ui.tabs.cannot_close_the_last_visible_tab" /* Cannot close the last visible tab */, "Cannot close the last visible tab")}
							disabled
							title={$tFallback("ui.tabs.cannot_close_the_last_visible_tab" /* Cannot close the last visible tab */, "Cannot close the last visible tab")}>&times;</button
						>
					{/if}

					<!-- Duplicate button (+) — visible on hover only -->
					<button
						type="button"
						class="absolute right-8 top-1/2 -translate-y-[45%] text-xs text-gray-500 btn btn-ghost btn-xs p-0 z-[85] hover:text-blue-600 hover:bg-transparent flex items-center justify-center opacity-0 group-hover:opacity-100 transition-opacity"
						aria-label={$tFallback('tabbar.duplicate_tab', 'Duplicate tab')}
						onclick={(e) => { e.stopPropagation(); duplicateTab(tab.id); }}
						title={$tFallback('tabbar.duplicate_tab', 'Duplicate tab')}
					>
						<svg width="16" height="16" viewBox="0 0 24 24" fill="currentColor"
							><path d="M19 13h-6v6h-2v-6H5v-2h6V5h2v6h6v2z" /></svg
						>
					</button>
				</div>
			{/each}
		</div>

		<!-- Add new tab button -->
		<button
			class="btn btn-sm btn-ghost ml-2 hover:bg-gray-200 hover:text-gray-700"
			onclick={handleNewTab}
			aria-label={$tFallback('tabbar.add_new_tab', 'Add new tab')}
			title={$tFallback('tabbar.add_new_tab', 'Add new tab')}>+</button
		>
	</div>

	<!-- Right Side Controls -->
	<div class="flex shrink-0 items-center gap-2">
		<!-- Search: split button. Icon = open the LAST search session (no last search yet:
		     new Text search). Chevron = menu: Last Search / New Text|File|Folder Search /
		     Quick Search submenu. id on the icon stays the Global Search popup's open anchor
		     (global-search-v1 places itself left of this button). -->
		<div class="flex items-center" role="group" aria-label={$tFallback('gs.menu.options', 'Search options')}>
			<button
				type="button"
				id="gs-top-search"
				class="btn btn-sm btn-ghost btn-square h-8 min-h-8 w-8 rounded-r-none"
				aria-label={$tFallback('gs.top.openLast', 'Open last search')}
				title={$tFallback('gs.top.openLast', 'Open last search')}
				onclick={handleTopSearch}
			>
				<svg
					class="h-4 w-4"
					viewBox="0 0 24 24"
					fill="none"
					stroke="currentColor"
					stroke-width="2"
					stroke-linecap="round"
					stroke-linejoin="round"
					aria-hidden="true"
				>
					<circle cx="11" cy="11" r="7" />
					<line x1="21" y1="21" x2="16.5" y2="16.5" />
				</svg>
			</button>
			<button
				type="button"
				bind:this={gsMenuAnchor}
				class="btn btn-sm btn-ghost btn-square h-8 min-h-8 w-5 rounded-l-none border-l border-base-300 px-0"
				aria-haspopup="dialog"
				aria-expanded={gsMenuOpen}
				aria-label={$tFallback('gs.menu.options', 'Search options')}
				title={$tFallback('gs.menu.options', 'Search options')}
				onclick={toggleGsMenu}
			>
				<svg
					class="h-3.5 w-3.5"
					viewBox="0 0 24 24"
					fill="none"
					stroke="currentColor"
					stroke-width="2"
					stroke-linecap="round"
					stroke-linejoin="round"
					aria-hidden="true"
				>
					<path d="m6 9 6 6 6-6" />
				</svg>
			</button>
		</div>

		<!-- Search options menu (tpl Popup anchored below the chevron): Last Search,
		     the three new-search modes and the Quick Search submenu (inline expandable;
		     rows without a backend stay disabled, same as the Quick panel). -->
		<Popup
			id="gs-search-menu-popup"
			bind:open={gsMenuOpen}
			title={$tFallback('gs.menu.options', 'Search options')}
			compact
			trapFocus={false}
			width="260px"
			anchorEl={gsMenuAnchor}
			placement="below-end"
			bodyClass="!p-1"
			onClose={() => (gsMenuOpen = false)}
		>
			<div class="text-sm" role="menu" aria-label={$tFallback('gs.menu.options', 'Search options')}>
				<!-- Search label: Last Search (menu item, disabled until a search ran) -->
				<button
					type="button"
					role="menuitem"
					class="flex w-full items-center gap-2 px-3 py-1.5 text-left whitespace-nowrap hover:bg-base-200 {gsLastAvailable ? '' : 'opacity-50 cursor-not-allowed'}"
					disabled={!gsLastAvailable}
					title={gsLastAvailable ? $tFallback('gs.top.openLast', 'Open last search') : ''}
					onclick={openLastSearch}
				>
					{$tFallback('gs.menu.last', 'Last Search')}
				</button>
				<div class="my-1 h-px bg-base-300" role="separator"></div>
				<!-- Search label: New Text Search | New File Search | New Folder Search (menu items) -->
				<button
					type="button"
					role="menuitem"
					class="flex w-full items-center gap-2 px-3 py-1.5 text-left whitespace-nowrap hover:bg-base-200"
					onclick={() => openNewSearch('text')}
				>
					{$tFallback('gs.menu.newText', 'New Text Search')}
				</button>
				<button
					type="button"
					role="menuitem"
					class="flex w-full items-center gap-2 px-3 py-1.5 text-left whitespace-nowrap hover:bg-base-200"
					onclick={() => openNewSearch('file')}
				>
					{$tFallback('gs.menu.newFile', 'New File Search')}
				</button>
				<button
					type="button"
					role="menuitem"
					class="flex w-full items-center gap-2 px-3 py-1.5 text-left whitespace-nowrap hover:bg-base-200"
					onclick={() => openNewSearch('folder')}
				>
					{$tFallback('gs.menu.newFolder', 'New Folder Search')}
				</button>
				<div class="my-1 h-px bg-base-300" role="separator"></div>
				<!-- Search label: Quick Search (menu item, toggles the submenu below) -->
				<button
					type="button"
					role="menuitem"
					aria-expanded={gsQuickOpen}
					class="flex w-full items-center gap-2 px-3 py-1.5 text-left whitespace-nowrap hover:bg-base-200"
					onclick={() => (gsQuickOpen = !gsQuickOpen)}
				>
					<span class="min-w-0 flex-1">{$tFallback('gs.menu.quick', 'Quick Search')}</span>
					<svg
						class="h-3.5 w-3.5 {gsQuickOpen ? 'rotate-0' : '-rotate-90'} transition-transform"
						viewBox="0 0 24 24"
						fill="none"
						stroke="currentColor"
						stroke-width="2"
						stroke-linecap="round"
						stroke-linejoin="round"
						aria-hidden="true"
					>
						<path d="m6 9 6 6 6-6" />
					</svg>
				</button>
				{#if gsQuickOpen}
					<!-- Search label: Largest files | Recent files (Quick submenu; same rows as the Quick panel) -->
					<button
						type="button"
						role="menuitem"
						class="flex w-full items-center gap-2 pl-6 pr-3 py-1.5 text-left whitespace-nowrap hover:bg-base-200"
						onclick={() => openNewSearch('quick', 'largest')}
					>
						{$tFallback('gs.quick.largestFiles' /* Largest files */, 'Largest files')}
					</button>
					<button
						type="button"
						role="menuitem"
						class="flex w-full items-center gap-2 pl-6 pr-3 py-1.5 text-left whitespace-nowrap hover:bg-base-200"
						onclick={() => openNewSearch('quick', 'recent')}
					>
						{$tFallback('gs.quick.recentFiles' /* Recent files */, 'Recent files')}
					</button>
					<!-- No backend yet (v2): same disabled rows as the Quick panel. -->
					<button
						type="button"
						role="menuitem"
						class="flex w-full items-center gap-2 pl-6 pr-3 py-1.5 text-left whitespace-nowrap opacity-50 cursor-not-allowed"
						disabled
						title={$tFallback('gs.quick.deferred' /* Coming in a later version */, '')}
					>
						{$tFallback('gs.menu.quick.created', 'Recently Created Files')}
					</button>
					<button
						type="button"
						role="menuitem"
						class="flex w-full items-center gap-2 pl-6 pr-3 py-1.5 text-left whitespace-nowrap opacity-50 cursor-not-allowed"
						disabled
						title={$tFallback('gs.quick.deferred' /* Coming in a later version */, '')}
					>
						{$tFallback('gs.menu.quick.emptyFolders', 'Empty Folders')}
					</button>
					<button
						type="button"
						role="menuitem"
						class="flex w-full items-center gap-2 pl-6 pr-3 py-1.5 text-left whitespace-nowrap opacity-50 cursor-not-allowed"
						disabled
						title={$tFallback('gs.quick.deferred' /* Coming in a later version */, '')}
					>
						{$tFallback('gs.menu.quick.emptyFiles', 'Empty Files')}
					</button>
					<button
						type="button"
						role="menuitem"
						class="flex w-full items-center gap-2 pl-6 pr-3 py-1.5 text-left whitespace-nowrap opacity-50 cursor-not-allowed"
						disabled
						title={$tFallback('gs.quick.deferred' /* Coming in a later version */, '')}
					>
						{$tFallback('gs.quick.duplicates' /* Duplicate files */, 'Duplicate files')}
					</button>
					<button
						type="button"
						role="menuitem"
						class="flex w-full items-center gap-2 pl-6 pr-3 py-1.5 text-left whitespace-nowrap opacity-50 cursor-not-allowed"
						disabled
						title={$tFallback('gs.quick.deferred' /* Coming in a later version */, '')}
					>
						{$tFallback('gs.quick.gitChanges' /* Git changes */, 'Git changes')}
					</button>
				{/if}
			</div>
		</Popup>

		<!-- Ask AI button -->
		<button
			class="btn btn-sm btn-ghost h-8 min-h-0 gap-1.5"
			onclick={handleAskAi}
			title={$tFallback("ui.tabs.ask_ai" /* Ask AI */, "Ask AI")}
			aria-label={$tFallback("ui.tabs.ask_ai" /* Ask AI */, "Ask AI")}
		>
			<svg width="16" height="16" viewBox="0 0 24 24" fill="currentColor" aria-hidden="true">
				<path
					d="M12 2l1.9 5.7L19.6 9.6l-5.7 1.9L12 17.2l-1.9-5.7L4.4 9.6l5.7-1.9L12 2z"
				/>
				<path
					d="M19 14l.95 2.85L22.8 17.8l-2.85.95L19 21.6l-.95-2.85-2.85-.95 2.85-.95L19 14z"
					opacity="0.7"
				/>
			</svg>
			<span class="hidden text-xs font-medium sm:inline">{$tFallback("ui.tabs.ask_ai" /* Ask AI */, "Ask AI")}</span>
		</button>
		<UiScaleControl id="top-row-scale" />

		<!-- Separator before window controls -->
		<div class="w-px h-5 bg-base-content/20 mx-1" aria-hidden="true"></div>

		<!-- Window Controls -->
		{#if globalIsTauri || import.meta.env.DEV}
			<div class="flex items-center gap-1 mr-2 select-none">
				<button
					class="w-8 h-8 flex items-center justify-center hover:bg-base-300 transition-colors border-none bg-transparent"
					aria-label={$tFallback("ui.common.minimize", "Minimize")}
					title={$tFallback("ui.common.minimize", "Minimize")}
					onclick={handleMinimize}
				>
					<svg width="12" height="12" viewBox="0 0 12 12" aria-hidden="true"
						><rect y="9" width="12" height="2" rx="1" fill="currentColor" /></svg
					>
				</button>
				<button
					class="w-8 h-8 flex items-center justify-center hover:bg-base-300 transition-colors border-none bg-transparent"
					aria-label={isMaximized ? $tFallback("ui.copy.restore" /* Restore */, "Restore") : $tFallback("ui.components.maximize" /* Maximize */, "Maximize")}
					title={isMaximized ? $tFallback("ui.copy.restore" /* Restore */, "Restore") : $tFallback("ui.components.maximize" /* Maximize */, "Maximize")}
					onclick={handleMaximize}
				>
					{#if isMaximized}
						<svg width="12" height="12" viewBox="0 0 12 12" aria-hidden="true">
							<rect
								x="2"
								y="2"
								width="8"
								height="8"
								rx="1"
								fill="none"
								stroke="currentColor"
								stroke-width="1.5"
							/>
							<rect
								x="1"
								y="1"
								width="8"
								height="8"
								rx="1"
								fill="none"
								stroke="currentColor"
								stroke-width="1.5"
							/>
						</svg>
					{:else}
						<svg width="12" height="12" viewBox="0 0 12 12" aria-hidden="true"
							><rect
								x="1"
								y="1"
								width="10"
								height="10"
								rx="1"
								fill="none"
								stroke="currentColor"
								stroke-width="1.5"
							/></svg
						>
					{/if}
				</button>
				<button
					class="w-8 h-8 flex items-center justify-center hover:bg-error hover:text-error-content transition-colors border-none bg-transparent"
					aria-label={$tFallback("gs.close" /* Close */, "Close")}
					title={$tFallback("gs.close" /* Close */, "Close")}
					onclick={handleClose}
				>
					<svg width="12" height="12" viewBox="0 0 12 12" aria-hidden="true"
						><line x1="2" y1="2" x2="10" y2="10" stroke="currentColor" stroke-width="1.5" /><line
							x1="10"
							y1="2"
							x2="2"
							y2="10"
							stroke="currentColor"
							stroke-width="1.5"
						/></svg
					>
				</button>
			</div>
		{:else}
			<div style="background-color: yellow; color: black; padding: 4px; margin-right: 8px;">
				NO TAURI: {globalIsTauri} | DEV: {import.meta.env.DEV}
			</div>
		{/if}
	</div>
</div>

<style>
	.tab-btn:hover {
		transform: translateY(-1px);
	}

	.tab-btn:active {
		transform: translateY(0);
	}

	/* Make tab bar draggable for window control */
	.tab-bar {
		-webkit-app-region: drag;
	}

	.home-mode {
		background: linear-gradient(115deg, color-mix(in srgb, oklch(var(--b2)) 84%, #a6c9ed),
			color-mix(in srgb, oklch(var(--b2)) 70%, #8fc9f8));
	}

	.home-tab { background: color-mix(in srgb, oklch(var(--b1)) 88%, #c5e6ff); }

	/* Make interactive elements non-draggable */
	.tab-bar button,
	.tab-bar input {
		-webkit-app-region: no-drag;
	}
</style>
