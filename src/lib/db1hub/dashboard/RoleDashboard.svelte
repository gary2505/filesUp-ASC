<!--
FILE: src/lib/db1hub/dashboard/RoleDashboard.svelte
PURPOSE: Role-adaptive home screen. Each role sees their own widget layout.
         Entry point when DB Hub tab is opened.
-->
<script lang="ts">
	import { tFallback as uiText } from '$lib/features/languages/i18n';
	import type { Role } from '../types/db1hub.types';

	interface Props {
		role?: Role;
	}

	let { role = 'developer' }: Props = $props();
</script>

<div class="dbhub-dashboard flex-1 overflow-y-auto p-4 bg-base-100">
	{#if role === 'developer'}
		<!-- 🔍 SEARCH: "developer dashboard" — query/schema/DDL focused -->
		<h2 class="text-sm font-semibold mb-3 opacity-60 uppercase tracking-widest">{$uiText("ui.db1hub.developer" /* Developer */, "Developer")}</h2>
		<div class="grid grid-cols-2 gap-3">
			<div class="dbhub-widget bg-base-200 rounded-lg p-3">
				<p class="text-xs font-semibold opacity-50 mb-2">{$uiText("ui.db1hub.recent_queries" /* Recent Queries */, "Recent Queries")}</p>
				<p class="text-xs opacity-30 italic">{$uiText("ui.db1hub.no_recent_queries" /* No recent queries */, "No recent queries")}</p>
			</div>
			<div class="dbhub-widget bg-base-200 rounded-lg p-3">
				<p class="text-xs font-semibold opacity-50 mb-2">{$uiText("ui.db1hub.favorite_connections" /* Favorite Connections */, "Favorite Connections")}</p>
				<p class="text-xs opacity-30 italic">{$uiText("ui.db1hub.no_connections_yet" /* No connections yet */, "No connections yet")}</p>
			</div>
			<div class="dbhub-widget bg-base-200 rounded-lg p-3">
				<p class="text-xs font-semibold opacity-50 mb-2">{$uiText("ui.db1hub.active_tabs_snippets" /* Active Tabs / Snippets */, "Active Tabs / Snippets")}</p>
				<p class="text-xs opacity-30 italic">—</p>
			</div>
			<div class="dbhub-widget bg-base-200 rounded-lg p-3">
				<p class="text-xs font-semibold opacity-50 mb-2">{$uiText("ui.db1hub.ai_suggestions" /* AI Suggestions */, "AI Suggestions")}</p>
				<p class="text-xs opacity-30 italic">{$uiText("ui.db1hub.connect_to_a_database_first" /* ✦ Connect to a database first */, "✦ Connect to a database first")}</p>
			</div>
		</div>
		<!-- Developer scope: Tables · Views · Procedures · Functions · Columns · Keys · Indexes · Foreign Keys · Constraints · Triggers · DDL -->
		<!-- Hidden by default: sys · INFORMATION_SCHEMA · Security · Permissions · Storage · System Objects · Service Broker · Replication -->

	{:else if role === 'admin'}
		<!-- 🔍 SEARCH: "admin dashboard" — DBA-style: schema + security + performance -->
		<h2 class="text-sm font-semibold mb-3 opacity-60 uppercase tracking-widest">{$uiText("ui.db1hub.admin" /* Admin */, "Admin")}</h2>
		<div class="grid grid-cols-2 gap-3">
			<div class="dbhub-widget bg-base-200 rounded-lg p-3">
				<p class="text-xs font-semibold opacity-50 mb-2">{$uiText("ui.db1hub.slow_queries_24h" /* Slow Queries (24h) */, "Slow Queries (24h)")}</p>
				<p class="text-xs opacity-30 italic">{$uiText("ui.db1hub.no_data" /* No data */, "No data")}</p>
			</div>
			<div class="dbhub-widget bg-base-200 rounded-lg p-3">
				<p class="text-xs font-semibold opacity-50 mb-2">{$uiText("ui.db1hub.active_connections" /* Active Connections */, "Active Connections")}</p>
				<p class="text-xs opacity-30 italic">— / —</p>
			</div>
			<div class="dbhub-widget bg-base-200 rounded-lg p-3">
				<p class="text-xs font-semibold opacity-50 mb-2">{$uiText("ui.db1hub.index_statistics" /* Index / Statistics */, "Index / Statistics")}</p>
				<p class="text-xs opacity-30 italic">—</p>
			</div>
			<div class="dbhub-widget bg-base-200 rounded-lg p-3">
				<p class="text-xs font-semibold opacity-50 mb-2">{$uiText("ui.db1hub.users_permissions" /* Users & Permissions */, "Users & Permissions")}</p>
				<p class="text-xs opacity-30 italic">—</p>
			</div>
			<div class="dbhub-widget col-span-2 bg-base-200 rounded-lg p-3">
				<p class="text-xs font-semibold opacity-50 mb-2">{$uiText("ui.db1hub.storage_summary" /* Storage Summary */, "Storage Summary")}</p>
				<p class="text-xs opacity-30 italic">{$uiText("ui.db1hub.connect_to_a_database_to_view_storage" /* Connect to a database to view storage */, "Connect to a database to view storage")}</p>
			</div>
		</div>
		<!-- Admin scope: everything Developer sees + Security · Users · Roles · Permissions · Schemas · Sequences · Types · Statistics · Dependencies · Database Triggers · Storage summary -->

	{:else if role === 'expert'}
		<!-- 🔍 SEARCH: "expert dashboard" — show everything, advanced internals -->
		<h2 class="text-sm font-semibold mb-3 opacity-60 uppercase tracking-widest">{$uiText("ui.db1hub.expert" /* Expert */, "Expert")}</h2>
		<div class="grid grid-cols-2 gap-3">
			<div class="dbhub-widget bg-base-200 rounded-lg p-3">
				<p class="text-xs font-semibold opacity-50 mb-2">{$uiText("ui.db1hub.recent_queries" /* Recent Queries */, "Recent Queries")}</p>
				<p class="text-xs opacity-30 italic">{$uiText("ui.db1hub.no_recent_queries" /* No recent queries */, "No recent queries")}</p>
			</div>
			<div class="dbhub-widget bg-base-200 rounded-lg p-3">
				<p class="text-xs font-semibold opacity-50 mb-2">{$uiText("ui.db1hub.active_connections" /* Active Connections */, "Active Connections")}</p>
				<p class="text-xs opacity-30 italic">— / —</p>
			</div>
			<div class="dbhub-widget bg-base-200 rounded-lg p-3">
				<p class="text-xs font-semibold opacity-50 mb-2">{$uiText("ui.db1hub.system_objects" /* System Objects */, "System Objects")}</p>
				<p class="text-xs opacity-30 italic">—</p>
			</div>
			<div class="dbhub-widget bg-base-200 rounded-lg p-3">
				<p class="text-xs font-semibold opacity-50 mb-2">{$uiText("ui.db1hub.replication_service_broker" /* Replication / Service Broker */, "Replication / Service Broker")}</p>
				<p class="text-xs opacity-30 italic">—</p>
			</div>
			<div class="dbhub-widget col-span-2 bg-base-200 rounded-lg p-3">
				<p class="text-xs font-semibold opacity-50 mb-2">{$uiText("ui.db1hub.advanced_internals" /* Advanced Internals */, "Advanced Internals")}</p>
				<p class="text-xs opacity-30 italic">{$uiText("ui.db1hub.all_objects_visible_sys_information_schema_advanced_in" /* All objects visible — sys · INFORMATION_SCHEMA · advanced internals */, "All objects visible — sys · INFORMATION_SCHEMA · advanced internals")}</p>
			</div>
		</div>
		<!-- Expert scope: everything — no filtering of any schema group -->
	{/if}
</div>
