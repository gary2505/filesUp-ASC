<!--
FILE: src/lib/db1hub/shell/TopBar.svelte
PURPOSE: Global top bar — connection switcher, role selector, command bar, env badge.
-->
<script lang="ts">
	import { tFallback as uiText } from '$lib/features/languages/i18n';
	import BookmarksBar from '../bookmarks/bookmarks-bar.svelte';
	import type { Role } from '../types/db1hub.types';
	import AddConnectionModal from '../connection-hub/AddConnectionModal.svelte';
	import { removeConnection, ensureConnectionOpen, setActiveConnection } from '../connection-hub/connection-hub.service';
	import { activeConnection, connections } from '../stores/connection.store';
	import { activeRole, setRole } from '../stores/role.store';
	import { db1hubSettings } from '../stores/settings.store';
	import { invalidateForDb } from '../stores/workspace.store';
	import {
		activeTabs,
		activeTabId,
		selectedNodeId,
		buildDb1HubBookmarkEntry,
		parseDb1HubBookmarkPath,
		navigateToDb1HubBookmarkPath,
		openNodeTab,
		openTableContext
	} from '../stores/workspace.store';

	let connection = $derived($activeConnection);
	let showConnectModal = $state(false);

	const roles: { value: Role; label: string }[] = $derived([
		{ value: 'expert',    label: $uiText("ui.copy.expert" /* 🔬 Expert */, "🔬 Expert") },
		{ value: 'admin',     label: $uiText("ui.copy.admin" /* 🛠 Admin */, "🛠 Admin") },
		{ value: 'developer', label: $uiText("ui.copy.developer" /* 👨‍💻 Developer */, "👨‍💻 Developer") },
	]);

	// 🔍 SEARCH: "topbar disconnect" — removes active connection + clears P2 tabs
	function handleDisconnect() {
		if (!connection) return;
		invalidateForDb(connection.id);
		removeConnection(connection.id);
	}

	let activeTab = $derived($activeTabs.find((tab) => tab.tabId === $activeTabId) ?? null);
	let currentBookmark = $derived.by(() => {
		if (activeTab?.kind === 'table') {
			return buildDb1HubBookmarkEntry({
				kind: 'table',
				connectionId: activeTab.dbId,
				connectionLabel: $connections.find((item) => item.id === activeTab.dbId)?.label,
				databaseName: activeTab.objectSchema || undefined,
				sqlSchema: activeTab.objectSqlSchema || undefined,
				name: activeTab.objectName
			});
		}

		if (activeTab?.kind === 'db') {
			const dbLabel = activeTab.objectSchema?.trim() || $connections.find((item) => item.id === activeTab.dbId)?.label || 'Database';
			return buildDb1HubBookmarkEntry({
				kind: 'database',
				connectionId: activeTab.dbId,
				connectionLabel: $connections.find((item) => item.id === activeTab.dbId)?.label,
				databaseName: activeTab.objectSchema?.trim() || undefined,
				name: dbLabel
			});
		}

		if (connection && $selectedNodeId === `db:${connection.id}`) {
			return buildDb1HubBookmarkEntry({
				kind: 'database',
				connectionId: connection.id,
				connectionLabel: connection.label,
				databaseName: connection.driver === 'mssql' ? undefined : connection.label,
				name: connection.label
			});
		}

		return null;
	});

	async function focusBookmarkTarget(path: string) {
		const target = parseDb1HubBookmarkPath(path);
		if (!target) return null;
		const profile = $connections.find((item) => item.id === target.connectionId) ?? null;
		if (profile) {
			setActiveConnection(profile.id);
			await ensureConnectionOpen(profile);
		}
		window.dispatchEvent(
			new CustomEvent('db1hub:bookmark-reveal', {
				detail: {
					connectionId: target.connectionId,
					databaseName: target.databaseName || (target.kind === 'database' ? target.name : undefined)
				}
			})
		);
		return target;
	}

	async function handleBookmarkNavigate(detail: { path: string; name: string; isDir: boolean }) {
		const target = await focusBookmarkTarget(detail.path);
		if (!target) return;
		navigateToDb1HubBookmarkPath(detail.path);
	}

	async function handleBookmarkReveal(detail: { path: string }) {
		await focusBookmarkTarget(detail.path);
	}

	async function handleBookmarkProperties(detail: { path: string }) {
		const target = await focusBookmarkTarget(detail.path);
		if (!target) return;
		if (target.kind === 'table') {
			openTableContext(
				target.connectionId,
				target.name,
				'structure',
				target.databaseName || undefined,
				target.sqlSchema || undefined
			);
			return;
		}
		openNodeTab({ kind: 'db', dbId: target.connectionId, objectName: '', schema: target.databaseName || undefined });
	}
</script>

<header class="dbhub-topbar flex items-center gap-3 px-3 h-10 bg-base-300 border-b border-base-300 shrink-0 text-sm" class:dbhub-compact={$db1hubSettings.compactMode}>
	<!-- Role Selector — first in row -->
	<select
		class="select select-xs bg-base-200 border-base-300"
		value={$activeRole}
		onchange={(e) => setRole(e.currentTarget.value as Role)}
		aria-label={$uiText("ui.db1hub.role_selector" /* Role selector */, "Role selector")}
	>
		{#each roles as r}
			<option value={r.value}>{r.label}</option>
		{/each}
	</select>

	<!-- 🔍 SEARCH: "topbar connect icon" - electric plug icon; yellow bolt=connected, white bolt=disconnected -->
	{#if connection}
		<!-- Connected: plug icon with yellow bolt, click to disconnect -->
		<button
			type="button"
			class="btn btn-ghost btn-xs px-1 min-h-0 h-7 bg-base-200/50 hover:bg-warning/20"
			title={$uiText("ui.copy.disconnect_from" /* Disconnect from {value1} */, "Disconnect from {value1}", { value1: (connection.label) })}
			aria-label={$uiText("ui.db1hub.disconnect" /* Disconnect */, "Disconnect")}
			onclick={handleDisconnect}
		>
			<!-- 🔍 SEARCH: "topbar plug icon connected" — light body + yellow bolt -->
			<svg width="22" height="22" viewBox="0 0 64 64" xmlns="http://www.w3.org/2000/svg" aria-hidden="true">
				<g fill="#666666">
					<rect x="18.5" y="1" width="7" height="23" rx="2"/>
					<rect x="38.5" y="1" width="7" height="23" rx="2"/>
					<rect x="12" y="18" width="40" height="9.5" rx="2"/>
					<path d="M15 26.5H49V41C49 50.2 41.9 56.2 32 56.2C22.1 56.2 15 50.2 15 41V26.5Z"/>
					<rect x="28.5" y="54.5" width="7" height="8.5" rx="2"/>
				</g>
				<path d="M35.2 24.5L24.8 39.1H31.2L28.3 50.8L40.2 34.2H33.9L35.2 24.5Z" fill="#FFC21A"/>
			</svg>
		</button>
	{:else}
		<!-- Disconnected: plug icon with white bolt, click to connect -->
		<button
			type="button"
			class="btn btn-ghost btn-xs px-1 min-h-0 h-7 bg-base-200/50 hover:bg-base-300/70"
			title={$uiText("ui.common.connect", "Connect")}
			aria-label={$uiText("ui.db1hub.open_connect_dialog" /* Open connect dialog */, "Open connect dialog")}
			onclick={() => (showConnectModal = true)}
		>
			<!-- 🔍 SEARCH: "topbar plug icon disconnected" — light body + white bolt -->
			<svg width="22" height="22" viewBox="0 0 64 64" xmlns="http://www.w3.org/2000/svg" aria-hidden="true">
				<g fill="#666666">
					<rect x="18.5" y="1" width="7" height="23" rx="2"/>
					<rect x="38.5" y="1" width="7" height="23" rx="2"/>
					<rect x="12" y="18" width="40" height="9.5" rx="2"/>
					<path d="M15 26.5H49V41C49 50.2 41.9 56.2 32 56.2C22.1 56.2 15 50.2 15 41V26.5Z"/>
					<rect x="28.5" y="54.5" width="7" height="8.5" rx="2"/>
				</g>
				<path d="M35.2 24.5L24.8 39.1H31.2L28.3 50.8L40.2 34.2H33.9L35.2 24.5Z" fill="white"/>
			</svg>
		</button>
	{/if}

	<div class="min-w-0 flex-1">
		<BookmarksBar
			currentPath={currentBookmark?.path ?? ''}
			currentName={currentBookmark?.name ?? ''}
			currentIsDir={currentBookmark?.isDir ?? true}
			onnavigate={handleBookmarkNavigate}
			onrevealInTree={handleBookmarkReveal}
			onshowProperties={handleBookmarkProperties}
		/>
	</div>

	<!-- Universal Command Bar -->
	<div class="shrink-0">
		<input
			type="text"
			placeholder={$uiText("ui.db1hub.command_ctrl_k" /* ⌘ Command... (Ctrl+K) */, "⌘ Command... (Ctrl+K)")}
			class="input input-xs w-full max-w-[12rem] bg-base-200 border-base-300"
			aria-label={$uiText("ui.db1hub.universal_command_bar" /* Universal command bar */, "Universal command bar")}
		/>
	</div>

	<!-- Env Badge -->
	<span class="badge badge-xs badge-warning">DEV</span>
</header>

{#if showConnectModal}
	<AddConnectionModal onClose={() => (showConnectModal = false)} />
{/if}
