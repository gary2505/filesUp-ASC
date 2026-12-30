<!--
====================================================================
FILE: src/lib/features/compare/ui/CompareBar.svelte
USED BY: src/lib/features/navbars/files-nav-bar.svelte
PURPOSE: Compact toolbar shown in files-nav-bar during compare mode.
         Replaces bookmarks bar with Exit/Rescan/Filter/Counts/Settings.
TRIGGER: Rendered when compareModeActive is true
====================================================================
-->
<script lang="ts">
	import { tFallback as uiText } from '$lib/features/languages/i18n';
	import { compareStore } from './compare-store.svelte';
	import { exitCompareMode, requestRescan } from './compare-mode-controller.svelte';
	import { appSettings } from '$lib/features/settings/settings-store';
	import { _ } from '$lib/features/languages/i18n';
	import type { CompareFilter } from './compare-types';

	let {
		comparison = compareStore,
		onexit = () => exitCompareMode(false),
		onrescan = handleRescan,
		ready = true
	}: {
		comparison?: typeof compareStore;
		onexit?: () => void;
		onrescan?: () => void;
		ready?: boolean;
	} = $props();

	// With runes, access compareStore properties directly (they're reactive)
	let totals = $derived(comparison.totals);
	let phase = $derived(comparison.phase);
	let filter = $derived(comparison.filter);
	let progress = $derived(comparison.progress);
	let isRunning = $derived(phase === 'running' || phase === 'starting');

	const filterOptions: { value: CompareFilter; label: string }[] = $derived([
		{ value: 'all', label: $uiText("ui.copy.all_2" /* All */, "All") },
		{ value: 'diffs', label: $uiText("ui.copy.diffs" /* Diffs */, "Diffs") },
		{ value: 'same', label: $uiText("ui.copy.same" /* Same */, "Same") },
		{ value: 'left-only', label: $uiText("ui.copy.l_only" /* L only */, "L only") },
		{ value: 'right-only', label: $uiText("ui.copy.r_only" /* R only */, "R only") },
		{ value: 'errors', label: $uiText("ui.common.errors" /* Errors */, "Errors") }
	]);

	function handleRescan() {
		requestRescan();
		exitCompareMode();
	}

	function handleFilterChange(e: Event) {
		const val = (e.target as HTMLSelectElement).value as CompareFilter;
		comparison.setFilter(val);
	}
</script>

<div class="compare-bar flex items-center gap-2 h-7 px-1 w-full text-xs select-none"
	style="
		--cmp-new: {$appSettings.compareNewColor};
		--cmp-missing: {$appSettings.compareMissingColor};
		--cmp-modified: {$appSettings.compareModifiedColor};
		--cmp-error: {$appSettings.compareErrorColor};
	"
>
	<!-- Exit -->
	<button
		class="btn btn-ghost btn-xs h-5 min-h-0 px-2 gap-1 text-error"
		onclick={onexit}
		title={$_('diff.toolbar.close')}
	>
		{$uiText("ui.compare.exit" /* ✕ Exit */, "✕ Exit")}
	</button>

	{#if ready}
		<div class="w-px h-4 bg-base-content/15"></div>

		<button
			class="btn btn-ghost btn-xs h-5 min-h-0 px-2 gap-1"
			onclick={onrescan}
			title={comparison === compareStore ? $uiText("ui.copy.stop_and_reopen_compare_panel_with_settings" /* Stop and reopen Compare panel with settings */, "Stop and reopen Compare panel with settings") : $uiText("ui.copy.rescan_folders" /* Rescan folders */, "Rescan folders")}
		>
			{$uiText("ui.compare.rescan" /* ↻ Rescan */, "↻ Rescan")}
		</button>

		<div class="w-px h-4 bg-base-content/15"></div>

		<select
			class="select select-xs h-5 min-h-0 text-xs bg-base-200 border-none focus:outline-none pr-5"
			aria-label={$uiText("ui.compare.filter_comparison_results" /* Filter comparison results */, "Filter comparison results")}
			value={filter}
			onchange={handleFilterChange}
		>
			{#each filterOptions as opt}
				<option value={opt.value}>{opt.label}</option>
			{/each}
		</select>

		<div class="w-px h-4 bg-base-content/15"></div>

		{#if isRunning}
			<span class="opacity-70">{$uiText("ui.copy.scanning_scanned_hashed" /* Scanning… {value1} scanned · {value2} hashed */, "Scanning… {value1} scanned · {value2} hashed", { value1: (progress.scanned), value2: (progress.hashed) })}</span>
		{:else if totals.total > 0}
			<span class="flex items-center gap-1.5 opacity-80">
				<span title={$uiText("compare.folder.status.same", "Same")}>{totals.same}=</span>
				<span title={$uiText("compare.folder.status.diff", "Different")} style="color: var(--cmp-modified)">{totals.diff}≠</span>
				<span title={$uiText("ui.compare.left_only" /* Left only */, "Left only")} style="color: var(--cmp-new)">L:{totals.leftOnly}</span>
				<span title={$uiText("ui.compare.right_only" /* Right only */, "Right only")} style="color: var(--cmp-missing)">R:{totals.rightOnly}</span>
				{#if totals.errors > 0}
					<span title={$uiText("ui.common.errors", "Errors")} style="color: var(--cmp-error)">!{totals.errors}</span>
				{/if}
			</span>
		{/if}

		<div class="flex-1"></div>

		{#if isRunning}
			<span class="loading loading-spinner loading-xs opacity-50"></span>
		{:else if phase === 'completed'}
			<span class="opacity-50 text-success" title={$uiText("system.scan_complete", "Scan complete")}>✓</span>
		{:else if phase === 'error'}
			<span class="text-error" title={comparison.error ?? ''}>{$_('compare.folder.failed')}</span>
		{/if}
	{/if}
</div>

<style>
	.compare-bar {
		font-variant-numeric: tabular-nums;
	}
</style>
