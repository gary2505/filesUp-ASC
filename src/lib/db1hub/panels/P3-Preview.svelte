<!--
FILE: src/lib/db1hub/panels/P3-Preview.svelte
PURPOSE: Context-aware preview panel. Auto-binds to P2 active content.
         Supports vertical (side) and horizontal (bottom) split.
-->
<script lang="ts">
	import { tFallback as uiText } from '$lib/features/languages/i18n';
	// 🔍 SEARCH: P3 context binding rules — content follows P2 active pack
	import type { PackId, SplitOrientation } from '../types/db1hub.types';
	import ResultGrid from '../query-lab/ResultGrid.svelte';
	import ExplainPlan from '../query-lab/ExplainPlan.svelte';
	import SchemaDiff from '../schema/SchemaDiff.svelte';
	import MigrationPreview from '../migration/MigrationPreview.svelte';
	import ClusterPreview from '../cluster/ClusterPreview.svelte';
	import InfraLogTail from '../infra/InfraLogTail.svelte';
	import AlertEngine from '../infra/AlertEngine.svelte';
	import { panelLayout, pinP3, toggleP3 } from '../stores/panel-layout.store';

	interface Props {
		activePack?: PackId;
		orientation?: SplitOrientation;
		width?: number;
	}

	let { activePack = 'dashboard', orientation = 'vertical', width = 300 }: Props = $props();

	// 🔍 SEARCH: P3 pin-to-pack override
	// CRITICAL for next agent: pinnedPack overrides activePack for P3 content
	let pinnedPack = $derived($panelLayout.p3PinnedPack);
	let displayPack = $derived(pinnedPack ?? activePack);
	let isPinned = $derived(pinnedPack !== null);

	function togglePin() {
		pinP3(isPinned ? null : activePack);
	}

	// 🔍 SEARCH: P3 context binding rules — content follows P2 active pack
	const contextLabel: Record<string, string> = {
		'query-lab':    'Result Grid / Explain Plan',
		'schema':       'Schema Diff / Dependencies',
		'migration':    'Visual Mapping / Dry-run',
		'cluster':      'Node Detail / Replication Lag',
		'infra-monitor':'Live Log Tail / Alert Detail',
		'dashboard':    'Details',
	};

	// 🔍 SEARCH: P3 query-lab tab switcher
	type QueryTab = 'results' | 'explain';
	let queryTab: QueryTab = $state('results');

	// 🔍 SEARCH: P3 infra-monitor tab switcher
	type InfraTab = 'logs' | 'alerts';
	let infraTab: InfraTab = $state('logs');
</script>

<aside
	class="dbhub-p3 flex flex-col h-full bg-base-200 border-l border-base-300 overflow-hidden"
	style="{orientation === 'vertical' ? `width:${width}px; min-width:${width}px;` : 'height:200px; width:100%;'}"
>
	<div class="flex items-center justify-between px-3 py-1 border-b border-base-300 text-xs font-semibold opacity-60">
		<span>{contextLabel[displayPack] ?? $uiText("ui.copy.preview" /* Preview */, "Preview")}</span>
		<div class="flex items-center gap-1">
			<!-- Pin toggle -->
			<button
				class="btn btn-ghost btn-xs px-1 {isPinned ? 'text-warning' : 'opacity-40 hover:opacity-80'}"
				onclick={togglePin}
				title={isPinned ? $uiText("ui.copy.unpin_pinned_to" /* Unpin (pinned to {value1}) */, "Unpin (pinned to {value1})", { value1: (pinnedPack) }) : $uiText("ui.copy.pin_to" /* Pin to {value1} */, "Pin to {value1}", { value1: (activePack) })}
				aria-label={$uiText("ui.db1hub.pin_p3_to_current_pack" /* Pin P3 to current pack */, "Pin P3 to current pack")}
			>📌</button>
			{#if displayPack === 'query-lab'}
				<div class="tabs tabs-boxed tabs-xs bg-transparent gap-0.5">
					<button class="tab tab-xs {queryTab === 'results' ? 'tab-active' : ''}" onclick={() => (queryTab = 'results')}>{$uiText("ui.db1hub.results" /* Results */, "Results")}</button>
					<button class="tab tab-xs {queryTab === 'explain' ? 'tab-active' : ''}" onclick={() => (queryTab = 'explain')}>{$uiText("ui.db1hub.explain" /* Explain */, "Explain")}</button>
				</div>
			{/if}
			{#if displayPack === 'infra-monitor'}
				<div class="tabs tabs-boxed tabs-xs bg-transparent gap-0.5">
					<button class="tab tab-xs {infraTab === 'logs' ? 'tab-active' : ''}" onclick={() => (infraTab = 'logs')}>{$uiText("ui.db1hub.logs" /* Logs */, "Logs")}</button>
					<button class="tab tab-xs {infraTab === 'alerts' ? 'tab-active' : ''}" onclick={() => (infraTab = 'alerts')}>{$uiText("ui.db1hub.alerts" /* Alerts */, "Alerts")}</button>
				</div>
			{/if}
			<!-- Close P3 panel -->
			<button
				class="btn btn-ghost btn-xs px-1 opacity-50 hover:opacity-100"
				onclick={toggleP3}
				title={$uiText("ui.db1hub.close_preview_panel" /* Close preview panel */, "Close preview panel")}
				aria-label={$uiText("ui.db1hub.close_preview_panel" /* Close preview panel */, "Close preview panel")}
			>
				<svg class="w-3 h-3" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.5" aria-hidden="true"><path d="M18 6L6 18M6 6l12 12"/></svg>
			</button>
		</div>
	</div>
	<div class="flex-1 overflow-hidden">
		{#if displayPack === 'query-lab'}
			{#if queryTab === 'results'}
				<ResultGrid />
			{:else}
				<ExplainPlan />
			{/if}
		{:else if displayPack === 'schema'}
			<SchemaDiff />
		{:else if displayPack === 'migration'}
			<MigrationPreview />
		{:else if displayPack === 'cluster'}
			<ClusterPreview />
		{:else if displayPack === 'infra-monitor'}
			{#if infraTab === 'logs'}
				<InfraLogTail />
			{:else}
				<AlertEngine />
			{/if}
		{:else}
			<div class="flex h-full items-center justify-center text-base-content/30 text-xs">
				{$uiText("ui.copy.preview_binds_to" /* Preview binds to {value1} */, "Preview binds to {value1}", { value1: (displayPack) })}
			</div>
		{/if}
	</div>
</aside>
