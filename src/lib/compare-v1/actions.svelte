<!-- src/lib/compare-v1/actions.svelte
     The strip between the two files, where the P23 panel sits in the explorer: arrows that
     copy the text selection or every difference, plus the legend and copy undo. Arrows change
     the unsaved text; the file's own Save button writes it to disk.
     SEARCH: "file compare arrows" -->
<script lang="ts">
	import { _, tFallback as uiText } from '$lib/features/languages/i18n';
	import ChevronDown from '$lib/ui/icons/chevron-down.svelte';
	import UndoRedoIcon from '$lib/ui/icons/undo-redo.svelte';
	import ArrowBtn from '$lib/ui/tpl/arrow-btn.svelte';
	import Switcher from '$lib/ui/tpl/switcher.svelte';
	import Button from '$lib/ui/tpl/button.svelte';
	import IconButton from '$lib/ui/tpl/icon-btn.svelte';
	import { useComparison } from './store.svelte';
	import type { SideLayout } from './utils';

	const fileCompare = useComparison();

	let { leftLayout, rightLayout }: { leftLayout: SideLayout; rightLayout: SideLayout } = $props();

	const legendItems = [
		{ key: 'added', glyph: '+', style: 'bg-success/20 border-success/70 text-success' },
		{ key: 'deleted', glyph: '−', style: 'bg-error/20 border-error/70 text-error' },
		{ key: 'modified', glyph: '~', style: 'bg-warning/20 border-warning/70 text-warning' },
		{ key: 'changedText', glyph: '', style: 'bg-warning/50 border-warning/70' },
		{ key: 'unchanged', glyph: '=', style: 'bg-base-300 border-base-content/35' },
		{ key: 'noMatch', glyph: '', style: 'fc-legend-gap border-base-content/25' },
		{ key: 'current', glyph: '', style: 'fc-legend-current' },
		{ key: 'copiedFrom', glyph: '', style: 'fc-legend-source', tooltip: 'diff.legend.copiedFromHint' },
		{ key: 'copiedTo', glyph: '↶', style: 'fc-legend-target', tooltip: 'diff.legend.copiedToHint' }
	];

	const canCopyLeft = $derived(fileCompare.canCopyTo('left'));
	const canCopyRight = $derived(fileCompare.canCopyTo('right'));
	let selectedSide = $derived.by(() => {
		const selection = fileCompare.selection;
		if (!selection) return;
		const layout = selection.side === 'left' ? leftLayout : rightLayout;
		return selection.layout === layout ? selection.side : undefined;
	});
	let count = $derived(fileCompare.hunkCount);
	const preview = $derived(fileCompare.mode === 'preview');
	function copyDifference(target: 'left' | 'right') {
		if (preview) fileCompare.apply(fileCompare.current, target);
		else fileCompare.applySelection(target, leftLayout, rightLayout);
	}
	let modified = $derived(fileCompare.dirtySides);
	let saveLabel = $derived(modified.length === 2
		? $uiText('diff.save.all', 'Save All')
		: modified[0] === 'right' ? $uiText('diff.save.right', 'Save →') : $uiText('diff.save.left', 'Save ←'));
</script>

<div class="fc-actions">
	<div class="flex flex-col items-center gap-1">
		{#if !fileCompare.readOnlyDocument}
			<span class="fc-actions-title">{$_('diff.actions.difference')}</span>
			<!-- Search label: Copy selected text to the right file -->
			<ArrowBtn
				id="fc-copy-right"
				label={$_('diff.actions.copyRight')}
				direction="right"
				disabled={!(canCopyRight && (preview ? fileCompare.current >= 0 : selectedSide === 'left'))}
				onclick={() => copyDifference('right')}
			/>
			<!-- Search label: Copy selected text to the left file -->
			<ArrowBtn
				id="fc-copy-left"
				label={$_('diff.actions.copyLeft')}
				direction="left"
				disabled={!(canCopyLeft && (preview ? fileCompare.current >= 0 : selectedSide === 'right'))}
				onclick={() => copyDifference('left')}
			/>
			<div class="fc-actions-divider"></div>
			<span class="fc-actions-title">{$_('diff.actions.all')}</span>
			<!-- Search label: Copy every diff to the right file -->
			<ArrowBtn
				id="fc-copy-all-right"
				label={$_('diff.actions.allRight')}
				direction="right"
				thick
				disabled={!(canCopyRight && count > 0)}
				onclick={() => fileCompare.applyAll('right')}
			/>
			<!-- Search label: Copy every diff to the left file -->
			<ArrowBtn
				id="fc-copy-all-left"
				label={$_('diff.actions.allLeft')}
				direction="left"
				thick
				disabled={!(canCopyLeft && count > 0)}
				onclick={() => fileCompare.applyAll('left')}
			/>
			<div class="fc-actions-divider"></div>
		{/if}

		<!-- Search anchor: Keep changes visible -->
		<div title={$_('compare.keepChangesVisible')} class="flex justify-center">
			<Switcher
				id="compare-keep-changes-visible"
				label={$_('compare.keepChangesVisible')}
				ariaLabel={$_('compare.keepChangesVisible')}
				class="fc-visibility inline-flex items-center"
				checked={fileCompare.keepChangesVisible}
				onchange={(checked) => fileCompare.setKeepChangesVisible(checked)}
			/>
		</div>
		<Button
			id="fc-legend-toggle"
			class="btn-ghost btn-xs gap-1 px-1"
			aria-expanded={fileCompare.legendExpanded}
			aria-controls="fc-legend"
			onclick={() => fileCompare.toggleLegend()}
		>
			<ChevronDown
				size={14}
				title=""
				class={fileCompare.legendExpanded ? '' : '-rotate-90 rtl:rotate-90'}
			/>
			<span class="text-xs">{$_('diff.legend.title')}</span>
		</Button>
		<ul
			id="fc-legend"
			class="space-y-2"
			aria-labelledby="fc-legend-toggle"
			hidden={!fileCompare.legendExpanded}
		>
			{#each legendItems as { key, glyph, style, tooltip } (key)}
				{@const label = $_(`diff.legend.${key}`)}
				<li title={tooltip ? `${label}\n${$_(tooltip)}` : label}>
					<span
						class="flex h-5 w-6 shrink-0 items-center justify-center rounded border font-mono text-xs font-semibold {style}"
						aria-hidden="true"
					>{glyph}</span>
					<span class="sr-only">{label}</span>
				</li>
			{/each}
		</ul>
		{#if !fileCompare.readOnlyDocument}
			<div class="fc-actions-divider"></div>
			<div class="flex items-center gap-1">
				<IconButton
					id="fc-undo-copy"
					label={$_('common.undo')}
					title={$_('ui.copy.undo_ctrl_z')}
					aria-keyshortcuts="Control+Z"
					disabled={!fileCompare.canUndoCopy}
					onclick={() => fileCompare.undoCopy()}
				>
					<UndoRedoIcon />
				</IconButton>
				<IconButton
					id="fc-redo-copy"
					label={$_('common.redo')}
					title={$_('ui.copy.redo_ctrl_y')}
					aria-keyshortcuts="Control+Y"
					disabled={!fileCompare.canRedoCopy}
					onclick={() => fileCompare.redoCopy()}
				>
					<UndoRedoIcon redo />
				</IconButton>
			</div>
			{#if modified.length}
				<Button id="fc-save-all" class="btn-primary btn-xs whitespace-nowrap" disabled={fileCompare.saving}
					onclick={() => void fileCompare.saveSides(modified)}>
					{saveLabel}
				</Button>
			{/if}
		{/if}
	</div>
</div>

<style>
	.fc-actions :global(.fc-visibility span span) { display: none; }
	.fc-actions :global(.fc-visibility input) {
		background: #475569;
		border-color: #475569;
		color: white;
	}
	.fc-actions :global(.fc-visibility input:checked) {
		background: #22D3EE;
		border-color: #22D3EE;
	}

	.fc-actions {
		flex: 0 0 7%;
		min-width: 80px;
		max-width: 120px;
		overflow-y: auto;
		padding: 0.5rem 0;
		border-left: 1px solid oklch(var(--b3));
		border-right: 1px solid oklch(var(--b3));
		background: oklch(var(--b1));
	}
	.fc-actions-title {
		font-weight: 600;
		color: oklch(var(--bc) / 0.5);
		text-transform: uppercase;
		letter-spacing: 0.05em;
	}
	.fc-actions-divider {
		width: calc(100% - 8px);
		height: 1px;
		margin: 0.25rem 0;
		background: oklch(var(--bc) / 0.1);
	}
	.fc-actions :global(.fc-legend-gap) {
		background: repeating-linear-gradient(135deg, transparent 0 3px, oklch(var(--bc) / 0.22) 3px 4px)
			oklch(var(--b2));
	}
	.fc-legend-current { border-color: var(--fc-next-outline); }
	.fc-legend-source {
		background: var(--fc-copy-source-bg);
		border-color: var(--fc-copy-source-accent);
	}
	.fc-legend-target {
		background: var(--fc-copy-target-bg);
		border-color: var(--fc-copy-target-accent);
		color: var(--fc-copy-target-fg);
	}
</style>
