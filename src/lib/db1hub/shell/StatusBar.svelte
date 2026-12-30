<!--
FILE: src/lib/db1hub/shell/StatusBar.svelte
PURPOSE: Bottom status bar — connection, latency, health, execution status, AI hint.
-->
<script lang="ts">
	import { tFallback as uiText } from '$lib/features/languages/i18n';
	import type { ConnectionProfile } from '../types/db1hub.types';

	interface Props {
		connection?: ConnectionProfile | null;
		latencyMs?: number | null;
		queryRunning?: boolean;
	}

	let { connection = null, latencyMs = null, queryRunning = false }: Props = $props();

	const statusDot = $derived(
		connection?.status === 'connected' ? '🟢'
		: connection?.status === 'error'   ? '🔴'
		: '⚫'
	);
</script>

<footer class="dbhub-statusbar flex items-center gap-4 px-3 h-6 bg-base-300 border-t border-base-300 text-xs text-base-content/60 shrink-0">
	<span>{statusDot} {connection?.label ?? $uiText("ui.db1hub.disconnected" /* Disconnected */, "Disconnected")}</span>
	{#if latencyMs !== null}
		<span>{$uiText("ui.copy.ms_2" /* ⚡ {value1}ms */, "⚡ {value1}ms", { value1: (latencyMs) })}</span>
	{/if}
	{#if queryRunning}
		<span class="flex items-center gap-1 text-primary">
			<span class="loading loading-spinner loading-xs"></span> {$uiText("ui.db1hub.running" /* Running… */, "Running…")}
		</span>
	{/if}
	<span class="flex-1"></span>
	<span class="opacity-40 italic">{$uiText("ui.db1hub.ai_ready" /* ✦ AI ready */, "✦ AI ready")}</span>
</footer>
