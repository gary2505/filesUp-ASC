<!--
═══════════════════════════════════════════════════════════════════════════════
FILE: src/lib/P3/compare/CompareFilter.svelte
═══════════════════════════════════════════════════════════════════════════════

PURPOSE:
  Filter select for comparison results.
  All | Same | Diff | Left | Right

USED BY:
  - src/lib/P3/compare/P3Toolbar.svelte

PATTERN:
  - Svelte 5 WITHOUT runes (traditional $: reactive)
  - DaisyUI select component
  - Re-filters on change (no rescan)

═══════════════════════════════════════════════════════════════════════════════
-->
<script lang="ts">
	import { tFallback as uiText } from '$lib/features/languages/i18n';
	import { compareFilter, compareStats } from './store';
	import type { CompareFilter } from './types';

	// Reactive binding
	let currentFilter = $derived($compareFilter);
	let stats = $derived($compareStats);

	function handleFilterChange(e: Event) {
		const target = e.target as HTMLSelectElement;
		compareFilter.set(target.value as CompareFilter);
	}
</script>

<div class="flex flex-col items-center gap-1 w-full px-1">
	<span class="text-[9px] opacity-60 uppercase tracking-wider">{$uiText("system.filter", "Filter")}</span>

	<select
		class="select select-xs w-full max-w-[44px] text-[10px] px-1"
		value={currentFilter}
		onchange={handleFilterChange}
	>
		<option value="all" title={$uiText("ui.p3.show_all_items_in_both_folders" /* Show all items in both folders */, "Show all items in both folders")}>{$uiText("diff.actions.all", "All")}</option>
		<option value="same" title={$uiText("ui.p3.show_only_identical_items" /* Show only identical items */, "Show only identical items")}>{$uiText("compare.folder.status.same", "Same")}</option>
		<option value="diff" title={$uiText("ui.p3.show_only_items_that_are_missing_or_different" /* Show only items that are missing or different */, "Show only items that are missing or different")}>{$uiText("diff.actions.difference", "Diff")}</option>
		<option value="left" title={$uiText("ui.p3.show_items_that_exist_only_in_the_left_folder_p2" /* Show items that exist only in the left folder (P2) */, "Show items that exist only in the left folder (P2)")}>{$uiText("p0.menu.left", "Left")}</option>
		<option value="right" title={$uiText("ui.p3.show_items_that_exist_only_in_the_right_folder_p3" /* Show items that exist only in the right folder (P3) */, "Show items that exist only in the right folder (P3)")}>{$uiText("p0.menu.right", "Right")}</option>
	</select>

	<!-- Count badge -->
	{#if stats}
		<div class="badge badge-xs badge-ghost text-[9px]">
			{#if currentFilter === 'all'}
				{stats.total}
			{:else if currentFilter === 'same'}
				{stats.same}
			{:else if currentFilter === 'diff'}
				{stats.different}
			{:else if currentFilter === 'left'}
				{stats.leftOnly}
			{:else if currentFilter === 'right'}
				{stats.rightOnly}
			{/if}
		</div>
	{/if}
</div>

<style>
	select {
		text-align: center;
		text-align-last: center;
	}
</style>
