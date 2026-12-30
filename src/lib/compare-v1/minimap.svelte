<!-- src/lib/compare-v1/minimap.svelte
     A narrow strip beside one file: one bar per difference, placed where the difference is
     in the text, and the part of the file that is on screen. A click jumps to a difference.
     SEARCH: "file compare minimap" -->
<script lang="ts">
	import { _ } from '$lib/features/languages/i18n';
	import { useComparison } from './store.svelte';
	import type { SideLayout } from './utils';

	const fileCompare = useComparison();

	interface Props {
		layout: SideLayout;
		/** Index of the current difference, -1 when there is none. */
		current: number;
		/** The part of the file on screen, as fractions of its height. */
		viewport: { top: number; height: number };
	}

	let { layout, current, viewport }: Props = $props();

	/** Every difference with the share of the rows at which it starts. */
	let bars = $derived.by(() => {
		const total = Math.max(1, layout.lines.length);
		return layout.hunkRow.reduce<{ index: number; top: number }[]>((list, row, index) => {
			if (row >= 0) list.push({ index, top: (row / total) * 100 });
			return list;
		}, []);
	});
</script>

<!-- svelte-ignore a11y_no_noninteractive_element_to_interactive_role -->
<div class="fc-minimap" role="navigation" aria-label={$_('diff.minimap')}>
	{#each bars as bar (bar.index)}
		<!-- Search label: Diff {current} of {total} -->
		<button
			type="button"
			class="fc-minimap-bar"
			class:fc-minimap-current={bar.index === current}
			style="top: {bar.top}%"
			title={$_('diff.nav.position', {
				values: { current: bar.index + 1, total: bars.length }
			})}
			onclick={() => fileCompare.goTo(bar.index)}
		></button>
	{/each}
	<div
		class="fc-minimap-view"
		style="top: {viewport.top * 100}%; height: {Math.max(2, viewport.height * 100)}%"
	></div>
</div>

<style>
	.fc-minimap {
		position: relative;
		flex: 0 0 10px;
		width: 10px;
		margin: 4px 4px 4px 0;
		background: oklch(var(--b2));
		border-radius: 3px;
		overflow: hidden;
	}
	.fc-minimap-bar {
		position: absolute;
		left: 0;
		width: 100%;
		min-height: 3px;
		height: 0.6%;
		padding: 0;
		border: none;
		background: oklch(var(--wa) / 0.8);
		cursor: pointer;
	}
	.fc-minimap-bar.fc-minimap-current {
		background: oklch(var(--p));
		min-height: 5px;
	}
	.fc-minimap-view {
		position: absolute;
		left: 0;
		width: 100%;
		background: oklch(var(--bc) / 0.12);
		pointer-events: none;
	}
</style>
