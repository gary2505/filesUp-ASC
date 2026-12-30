<!--
FILE: src/lib/db1hub/workspace/WorkspacePropertiesPanel.svelte
PURPOSE: P2 tab — Properties for a database connection.
         Shows ConnectionProfile fields + SQLite PRAGMA page_count*page_size for file size.
-->
<script lang="ts">
	import { tFallback as uiText } from '$lib/features/languages/i18n';
	// 🔍 SEARCH: "workspace properties panel"
	import { connections } from '../stores/connection.store';
	import { safeInvoke } from '../system/ipc';
	import type { ConnectionProfile } from '../types/db1hub.types';

	interface Props { dbId: string; connectionLabel?: string; }
	let { dbId, connectionLabel = '' }: Props = $props();

	let profile = $derived($connections.find((c) => c.id === dbId) ?? null);

	// SQLite-specific: page_count * page_size = bytes
	let dbSizeBytes = $state<number | null>(null);
	let sizeLoading = $state(false);

	$effect(() => {
		const id = dbId;
		const p = profile;
		if (!id || !p || p.status !== 'connected') return;
		if (p.driver === 'sqlite') void loadSize(id);
	});

	async function loadSize(id: string) {
		sizeLoading = true;
		const raw = await safeInvoke<{
			columns: string[];
			rows: Record<string, unknown>[];
			row_count: number;
			duration_ms: number;
		} | null>(
			'db_query',
			{ connectionId: id, sql: 'SELECT page_count * page_size as size FROM pragma_page_count(), pragma_page_size()' },
			() => null
		);
		if (raw && raw.rows.length > 0) {
			const v = raw.rows[0]?.size;
			dbSizeBytes = typeof v === 'number' ? v : null;
		}
		sizeLoading = false;
	}

	function fmtBytes(n: number): string {
		if (n < 1024) return `${n} B`;
		if (n < 1024 * 1024) return `${(n / 1024).toFixed(1)} KB`;
		return `${(n / (1024 * 1024)).toFixed(2)} MB`;
	}

	const PRAGMA_LABEL: Record<string, string> = {
		default: 'Default', wal: 'WAL (Recommended)', readonly: 'Read-Only', bulk_insert: 'Bulk Insert',
	};
</script>

<div class="flex flex-col h-full overflow-hidden bg-base-100">
	<div class="flex items-center gap-2 px-3 py-1.5 border-b border-base-300 shrink-0 bg-base-200">
		<svg class="w-3.5 h-3.5 opacity-50 shrink-0" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" aria-hidden="true">
			<ellipse cx="12" cy="5" rx="9" ry="3"/><path d="M3 5v14c0 1.66 4 3 9 3s9-1.34 9-3V5"/>
		</svg>
		<span class="text-sm font-medium">{profile?.label || connectionLabel || dbId}</span>
		<span class="text-xs opacity-40">{$uiText("gs.ctx.properties", "Properties")}</span>
		<span class="ml-auto">
			{#if profile?.status === 'connected'}
				<span class="badge badge-success badge-xs">{$uiText("ui.common.connected", "Connected")}</span>
			{:else if profile?.status === 'error'}
				<span class="badge badge-error badge-xs">{$uiText("compare.folder.status.error", "Error")}</span>
			{:else}
				<span class="badge badge-ghost badge-xs">{$uiText("ui.db1hub.disconnected" /* Disconnected */, "Disconnected")}</span>
			{/if}
		</span>
	</div>

	{#if !profile}
		<p class="p-4 text-xs opacity-40 italic">{$uiText("ui.db1hub.connection_not_found" /* Connection not found. */, "Connection not found.")}</p>
	{:else}
		<div class="flex-1 overflow-y-auto p-3 flex flex-col gap-4">

			<!-- Connection info -->
			<section>
				<h3 class="text-xs font-semibold opacity-60 uppercase tracking-wide mb-2">{$uiText("ui.common.connection", "Connection")}</h3>
				<div class="flex flex-col gap-1 text-sm">
					<div class="flex gap-2"><span class="w-28 shrink-0 text-xs opacity-50">{$uiText("ui.db1hub.driver" /* Driver */, "Driver")}</span><span class="font-mono">{profile.driver}</span></div>
					{#if profile.driver === 'sqlite'}
						<div class="flex gap-2"><span class="w-28 shrink-0 text-xs opacity-50">{$uiText("system.file_path", "File path")}</span><span class="font-mono text-xs break-all">{profile.database}</span></div>
						<div class="flex gap-2"><span class="w-28 shrink-0 text-xs opacity-50">{$uiText("ui.common.mode", "Mode")}</span><span>{profile.sqliteMode ?? $uiText("ui.copy.open_2" /* open */, "open")}</span></div>
						<div class="flex gap-2"><span class="w-28 shrink-0 text-xs opacity-50">{$uiText("ui.db1hub.read_only_3" /* Read-only */, "Read-only")}</span><span>{profile.readOnly ? $uiText("ui.copy.yes" /* Yes */, "Yes") : $uiText("ui.copy.no" /* No */, "No")}</span></div>
						<div class="flex gap-2"><span class="w-28 shrink-0 text-xs opacity-50">{$uiText("ui.db1hub.encryption" /* Encryption */, "Encryption")}</span><span>{profile.encryptionMode ?? $uiText("ui.copy.none" /* none */, "none")}</span></div>
						<div class="flex gap-2"><span class="w-28 shrink-0 text-xs opacity-50">{$uiText("ui.db1hub.pragma_profile" /* PRAGMA profile */, "PRAGMA profile")}</span><span>{PRAGMA_LABEL[profile.pragmaProfileId ?? 'default'] ?? profile.pragmaProfileId}</span></div>
					{:else}
						<div class="flex gap-2"><span class="w-28 shrink-0 text-xs opacity-50">{$uiText("ui.db1hub.host" /* Host */, "Host")}</span><span class="font-mono">{profile.host}:{profile.port}</span></div>
						<div class="flex gap-2"><span class="w-28 shrink-0 text-xs opacity-50">{$uiText("p0.label.database", "Database")}</span><span class="font-mono">{profile.database}</span></div>
						{#if profile.username}<div class="flex gap-2"><span class="w-28 shrink-0 text-xs opacity-50">{$uiText("ui.common.username", "Username")}</span><span>{profile.username}</span></div>{/if}
						{#if profile.sslMode}<div class="flex gap-2"><span class="w-28 shrink-0 text-xs opacity-50">{$uiText("ui.db1hub.ssl_mode" /* SSL mode */, "SSL mode")}</span><span>{profile.sslMode}</span></div>{/if}
					{/if}
				</div>
			</section>

			<!-- Size (SQLite only) -->
			{#if profile.driver === 'sqlite'}
				<section>
					<h3 class="text-xs font-semibold opacity-60 uppercase tracking-wide mb-2">{$uiText("ui.db1hub.storage" /* Storage */, "Storage")}</h3>
					<div class="flex gap-2 text-sm">
						<span class="w-28 shrink-0 text-xs opacity-50">{$uiText("ui.db1hub.db_size" /* DB size */, "DB size")}</span>
						{#if sizeLoading}
							<span class="loading loading-spinner loading-xs"></span>
						{:else if dbSizeBytes !== null}
							<span class="font-mono">{fmtBytes(dbSizeBytes)}</span>
						{:else if profile.status !== 'connected'}
							<span class="opacity-40 text-xs italic">{$uiText("ui.db1hub.connect_to_measure" /* connect to measure */, "connect to measure")}</span>
						{:else}
							<span class="opacity-40 text-xs italic">{$uiText("ui.db1hub.unavailable" /* unavailable */, "unavailable")}</span>
						{/if}
					</div>
				</section>
			{/if}

			<!-- Error -->
			{#if profile.lastError}
				<section>
					<h3 class="text-xs font-semibold text-error uppercase tracking-wide mb-2">{$uiText("ui.db1hub.last_error" /* Last Error */, "Last Error")}</h3>
					<p class="text-xs font-mono text-error bg-error/10 rounded p-2 break-all">{profile.lastError}</p>
				</section>
			{/if}

			<!-- ID -->
			<section>
				<h3 class="text-xs font-semibold opacity-60 uppercase tracking-wide mb-2">{$uiText("ui.db1hub.internal" /* Internal */, "Internal")}</h3>
				<div class="flex gap-2 text-sm">
					<span class="w-28 shrink-0 text-xs opacity-50">ID</span>
					<span class="font-mono text-xs opacity-60 break-all">{profile.id}</span>
				</div>
			</section>

		</div>
	{/if}
</div>
