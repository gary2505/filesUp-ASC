<script lang="ts">
	import { _ } from '$lib/features/languages/i18n';
	import Button from '$lib/ui/tpl/button.svelte';
	import CompareBar from './CompareBar.svelte';
	import { folderComparison } from './folder-comparison-store.svelte';
	import type { UnifiedRow } from './compare-mode-controller.svelte';

	const { comparison, rows } = folderComparison;
	const sides = ['left', 'right'] as const;
	const statusSymbol = {
		same: '=', diff: '≠', 'left-only': '←', 'right-only': '→',
		'type-mismatch': '≠', error: '!', conflict: '!'
	};
	const expandable = $derived(new Set(rows.unifiedRows.flatMap(({ key }) => {
		const split = key.lastIndexOf('/');
		return split < 0 ? [] : [key.slice(0, split)];
	})));
</script>

{#snippet entry(row: UnifiedRow, side: 'left' | 'right')}
	{@const exists = side === 'left' ? row.leftExists : row.rightExists}
	<td class="truncate">
		{#if exists}
			<div class="truncate" style:padding-inline-start={`${row.key.split('/').length - 1}rem`} title={row.relPath}>
				{#if row.isDir && expandable.has(row.key)}
					<Button
						id={`folder-compare-${side}-${encodeURIComponent(row.key)}`}
						class="btn-ghost btn-xs max-w-full justify-start truncate"
						aria-expanded={rows.compareExpanded.has(row.key)}
						onclick={() => rows.toggleCompareExpand(row.key)}
					>
						{rows.compareExpanded.has(row.key) ? '▾' : '▸'} {row.name}
					</Button>
				{:else}
					{row.name}
				{/if}
			</div>
		{/if}
	</td>
{/snippet}

<div class="flex h-full min-w-0 flex-col">
	<CompareBar
		{comparison}
		ready={!!folderComparison.left && !!folderComparison.right}
		onexit={() => folderComparison.close()}
		onrescan={() => folderComparison.scan()}
	/>
	<div class="min-h-0 flex-1 overflow-auto">
		<table class="table table-xs table-pin-rows table-fixed">
			<colgroup><col /><col class="w-10" /><col /></colgroup>
			<thead>
				<tr>
					{#each sides as side, index (side)}
						{@const path = folderComparison[side]}
						{#if index === 1}<th scope="col" aria-label={$_('compare.folder.status')}></th>{/if}
						<th scope="col" aria-label={$_(`compare.folder.${side}`)}>
							{#if path}
								<div class="truncate" title={path}>{path}</div>
							{:else}
								<Button id={`folder-compare-pick-${side}`} class="btn-primary btn-xs"
									loading={folderComparison.picking} onclick={() => folderComparison.pick(side)}>
									{$_('compare.folder.pick')}
								</Button>
							{/if}
						</th>
					{/each}
				</tr>
			</thead>
			<tbody>
				{#each rows.visibleUnifiedRows as row (row.key)}
					<tr>
						{@render entry(row, 'left')}
						<td class="text-center" title={$_(`compare.folder.status.${row.status}`)}>
							<span aria-hidden="true">{statusSymbol[row.status]}</span>
							<span class="sr-only">{$_(`compare.folder.status.${row.status}`)}</span>
						</td>
						{@render entry(row, 'right')}
					</tr>
				{:else}
					{#if comparison.phase === 'completed'}
						<tr><td colspan="3" class="py-4 text-center">{$_('compare.folder.noResults')}</td></tr>
					{/if}
				{/each}
			</tbody>
		</table>
	</div>
</div>
