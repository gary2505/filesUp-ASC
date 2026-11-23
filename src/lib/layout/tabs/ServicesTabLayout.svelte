<!--
====================================================================
FILE: src/lib/layout/tabs/ServicesTabLayout.svelte
USED BY: src/lib/layout/AppLayout.svelte
PURPOSE: System screen (Services tab) — keeps the left P0 rail (SideBar) and P1 (MyPC) visible,
  with the services list/details content on the right
TRIGGER: Mounted by AppLayout when the services ('System') top-level tab is active
EVENT FLOW: P1 folder click → switch to explorer tab + window 'folderSelected' event →
  Tab1Layout fallback listener navigates P2 (Tab1Layout stays mounted via AppLayout keep-alive)
FUNCTIONS: handleFolderSelected
CRITICAL: Keep the left-panel structure in sync with Tab1Layout (sidebar-container/mypc-container)
====================================================================
-->
<script lang="ts">
	import ServicesNavBar from '$lib/features/navbars/services-nav-bar.svelte';
	import ServiceListPanel from '$lib/features/panels/ServiceListPanel.svelte';
	import SideBar from '$lib/features/sidepanel/side-panel.svelte';
	import MyPCPanel from '$lib/P1/MyPCPanel.svelte';
	import Resizer from '$lib/features/resizer/resizer.svelte';
	import { createDebugLogger } from '$lib/system/logging/unified-logger';
	import { get } from 'svelte/store';
	import { sidebarVisible, p1Visible } from '$lib/stores/panelVisibility.store';
	import { tabs } from '$lib/features/tabs/active-tab-store';
	import { updateActiveTab } from '$lib/features/settings/settings-store';

	const log = createDebugLogger('ServicesTabLayout');
	const SCOPE = 'ui' as const;

	log.debug(SCOPE, 'init', 'Services tab layout loading...');

	// Folder click in P1 while on the System screen: switch to the File Explorer tab
	// and forward the selection through the global 'folderSelected' event — Tab1Layout's
	// fallback window listener (kept mounted via the AppLayout keep-alive) navigates P2.
	function handleFolderSelected(detail: {
		path: string;
		name: string;
		isDirectory: boolean;
		isDrive: boolean;
	}) {
		const tab = get(tabs).find((t) => t.layoutType === 'explorer');
		if (tab) {
			updateActiveTab(tab.id).catch((e) =>
				log.warn(SCOPE, 'tab.error', 'Failed to save activeTabId', { error: String(e) })
			);
		} else {
			log.warn(SCOPE, 'tab.missing', 'No explorer top-level tab found');
		}
		window.dispatchEvent(new CustomEvent('folderSelected', { detail }));
	}
</script>

<div class="services-tab-layout h-full flex flex-col">
	<!-- NavBar for this tab -->
	<div class="navbar-container">
		<ServicesNavBar />
	</div>

	<!-- Main content with resizable panels -->
	<div class="main-container flex-1 flex overflow-hidden">
		<!-- Left Sidebar (P0 rail) -->
		{#if $sidebarVisible}
			<div class="sidebar-container">
				<SideBar />
			</div>

			<Resizer direction="vertical" />
		{/if}

		<!-- P1: MyPC (Drives, Quick Access) — kept visible on the System screen -->
		{#if $p1Visible}
			<div class="mypc-container">
				<MyPCPanel onfolderSelected={handleFolderSelected} />
			</div>

			<Resizer direction="vertical" />
		{/if}

		<!-- Services List Panel -->
		<div class="services-list-container flex-1">
			<ServiceListPanel />
		</div>

		<Resizer direction="vertical" />

		<!-- Service Details Panel -->
		<div class="service-details-container flex-1">
			<div class="h-full p-4 bg-base-100 flex flex-col">
				<div class="flex items-center gap-4 mb-4">
					<h3 class="text-lg font-semibold">Service Details</h3>
				</div>

				<div class="bg-base-200 rounded p-4 h-full">
					<p class="text-base-content/70">Select a service to view details...</p>
					<p class="text-base-content/50 mt-2">Service management interface</p>
				</div>
			</div>
		</div>
	</div>
</div>

<style>
	/* Same left-panel sizing as Tab1Layout (keep in sync) */
	.sidebar-container {
		flex: 0 0 3%;
		min-width: 50px;
		max-width: 80px;
		overflow: hidden;
	}

	.mypc-container {
		flex: 0 0 16%;
		min-width: 140px;
		max-width: 240px;

		display: flex;
		flex-direction: column;
		height: 100%;

		overflow-x: hidden;
		overflow-y: visible;

		min-height: 0;
	}
</style>
