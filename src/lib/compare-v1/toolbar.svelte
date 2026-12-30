<!-- src/lib/compare-v1/toolbar.svelte
     The bar above the two files: what the comparison found, moving between the differences,
     the view options and closing the comparison.
     SEARCH: "file compare toolbar" -->
<script lang="ts">
	import type { Snippet } from 'svelte';
	import { _, tFallback as uiText } from '$lib/features/languages/i18n';
	import XIcon from '$lib/ui/icons/x.svelte';
	import ArrowBtn from '$lib/ui/tpl/arrow-btn.svelte';
	import Button from '$lib/ui/tpl/button.svelte';
	import IconButton from '$lib/ui/tpl/icon-btn.svelte';
	import Switcher from '$lib/ui/tpl/switcher.svelte';
	import Filters from './filters.svelte';
	import Navigation from './navigation.svelte';
	import { useComparison } from './store.svelte';

	const fileCompare = useComparison();
	let { onback, children }: { onback: () => void; children: Snippet } = $props();

	let filtersOpen = $state(false);
	let filtersAnchor = $state<HTMLElement | null>(null);
	const textMode = $derived(fileCompare.mode === 'text');
	const preview = $derived(fileCompare.mode === 'preview');

	let statusText = $derived.by(() => {
		const compare = fileCompare;
		if (!compare.left?.path || !compare.right?.path) return $_('diff.status.selectTwo');
		if (compare.status === 'loading' || compare.status === 'comparing')
			return $_('diff.status.comparing');
		if (compare.status === 'error') return $_('diff.status.failed');
		if (compare.status === 'cancelled') return $_('diff.status.cancelled');
		if (compare.identical) return $_(compare.documentText ? 'diff.status.identicalText' : 'diff.status.identical');
		if (compare.equal) return $_('diff.status.noDifferences');
		return $_('diff.status.differences', { values: { count: compare.hunkCount } });
	});
	let lineText = $derived.by(() => {
		const stats = fileCompare.stats;
		if (!stats || fileCompare.equal) return '';
		return $_('diff.status.lines', {
			values: { added: stats.added, removed: stats.removed, modified: stats.modified }
		});
	});
</script>

<header class="fc-toolbar">
	<ArrowBtn id="fc-back" label={$uiText('system.go_back', 'Go back')} direction="left"
		class="shrink-0" onclick={onback} />
	{#if fileCompare.visualAvailable || fileCompare.previewAvailable}
		<div class="join shrink-0" role="group" aria-label={$_('diff.mode.label')}>
			{#if fileCompare.previewAvailable}
				<Button id="fc-mode-preview" class="join-item btn-sm {preview ? 'btn-primary' : ''}"
					aria-pressed={preview} onclick={() => fileCompare.setMode('preview')}>{$uiText('diff.mode.preview', 'Preview')}</Button>
			{/if}
			<Button id="fc-mode-text" class="join-item btn-sm {textMode ? 'btn-primary' : ''}"
				aria-pressed={textMode} onclick={() => fileCompare.setMode('text')}>{$_('diff.mode.text')}</Button>
			{#if fileCompare.visualAvailable}
			<Button id="fc-mode-visual" class="join-item btn-sm {textMode || preview ? '' : 'btn-primary'}"
							aria-pressed={!textMode && !preview} disabled={fileCompare.dirtySides.length > 0} onclick={() => { filtersOpen = false; fileCompare.setMode('visual'); }}>{$_('diff.mode.visual')}</Button>
			{/if}
		</div>
	{/if}
	{#if textMode || preview}
		<span class="fc-toolbar-status" aria-live="polite">{statusText}</span>
		{#if lineText}<span class="fc-toolbar-lines">{lineText}</span>{/if}
		<Navigation />
	{/if}

	{@render children()}
	<div class="fc-toolbar-end">
		{#if textMode || preview}
		{#if fileCompare.busy}
			<!-- Search label: Cancel comparison -->
			<IconButton
				id="fc-cancel"
				label={$_('diff.toolbar.cancel')}
				onclick={() => fileCompare.cancel()}
			>
				<XIcon title="" />
			</IconButton>
		{/if}
		{#if textMode}
		<!-- Search label: Changes only -->
		<Switcher
			id="fc-changes-only"
			label={$_('diff.toolbar.changesOnly')}
			checked={fileCompare.changesOnly}
			onLabel={$_('diff.common.on')}
			offLabel={$_('diff.common.off')}
			onchange={(next) => fileCompare.setChangesOnly(next)}
		/>
		{/if}
		<span bind:this={filtersAnchor}>
			<!-- Search label: Comparison filters -->
			<IconButton
				id="fc-filters-button"
				label={$_('diff.toolbar.filters')}
				aria-pressed={filtersOpen}
				onclick={() => (filtersOpen = !filtersOpen)}
			>
				<svg
					width="16"
					height="16"
					viewBox="0 0 24 24"
					fill="none"
					stroke="currentColor"
					stroke-width="1.5"
					aria-hidden="true"
				>
					<path d="M3 5h18l-7 8v5l-4 2v-7L3 5Z" />
				</svg>
			</IconButton>
		</span>
		<Filters bind:open={filtersOpen} anchor={filtersAnchor} />
		{/if}
		<!-- Search label: Swap files -->
		<IconButton
			id="fc-swap"
			label={$_('diff.toolbar.swap')}
			disabled={!fileCompare.left || !fileCompare.right}
			onclick={() => fileCompare.swap()}
		>
			<svg
				width="16"
				height="16"
				viewBox="0 0 24 24"
				fill="none"
				stroke="currentColor"
				stroke-width="1.5"
				aria-hidden="true"
			>
				<path d="M4 8h15M15 4l4 4-4 4M20 16H5M9 12l-4 4 4 4" />
			</svg>
		</IconButton>
	</div>
</header>

<style>
	.fc-toolbar {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		gap: 0.75rem;
		padding: 0.25rem 0.5rem;
		border-bottom: 1px solid oklch(var(--b3));
		background: oklch(var(--b2));
		min-width: 0;
	}
	.fc-toolbar-status {
		font-weight: 600;
		white-space: nowrap;
	}
	.fc-toolbar-lines {
		color: oklch(var(--bc) / 0.6);
		white-space: nowrap;
	}
	.fc-toolbar-end {
		display: flex;
		align-items: center;
		gap: 0.5rem;
		margin-left: auto;
		flex-shrink: 0;
	}
</style>
