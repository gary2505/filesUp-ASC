<script lang="ts">
	import { basename } from '$lib/shared/paths';
	import GridView from '$lib/ui/tpl/grid-view.svelte';
	import { _ } from 'svelte-i18n';
	import { bridge, type pdfPageDimensions, type PdfPagePreview } from './service';

	let { id, path, pages, dimensions, error, showFilename, onpreview }: {
		id: string;
		path: string;
		pages: string;
		dimensions?: ReturnType<typeof pdfPageDimensions>[];
		error?: string;
		showFilename: boolean;
		onpreview: (preview: PdfPagePreview | null) => void;
	} = $props();

	const filename = $derived(basename(path));
	const oversized = $derived(dimensions?.filter(({ tooLarge }) => tooLarge) ?? []);

	$effect(() => {
		const selection = { path, pages };
		const controller = new AbortController();
		const { signal } = controller;
		const timer = setTimeout(async () => {
			try {
				const sizes = await bridge.pdfPageSizes(selection.path, selection.pages, signal);
				if (!signal.aborted) onpreview({ pages: selection.pages, sizes });
			} catch (error) {
				if (!signal.aborted) onpreview({ pages: selection.pages, error: error instanceof Error ? error.message : String(error) });
			}
		}, 200);
		return () => {
			clearTimeout(timer);
			controller.abort();
			onpreview(null);
		};
	});
</script>

{#if showFilename}
	<p class="truncate text-xs font-medium" title={path}>{filename}</p>
{/if}
{#if error !== undefined}
	<p role="status" class="text-xs text-error">{error}</p>
{:else if !dimensions}
	<p role="status" class="text-xs opacity-70">{$_('converter.readingDimensions')}</p>
{:else}
	{#if oversized.length}
		<p role="status" class="text-xs text-error">
			{$_('converter.pagesTooLarge', { values: { count: oversized.length, page: oversized[0].page } })}
		</p>
	{/if}
	<!-- Search label: Expected dimensions for {name} (grid aria-label) -->
	<GridView {id} ariaLabel={$_('converter.dimensionsFor', { values: { name: filename } })} class="max-h-40 rounded-lg border border-base-300 text-xs" tableClass="w-full min-w-0">
		{#snippet headers()}
			<tr>
				<th scope="col">{$_('converter.pageColumn')}</th>
				<th scope="col" class="text-right">{$_('converter.dimensionsColumn')}</th>
			</tr>
		{/snippet}
		{#each dimensions as { page, width, height, tooLarge } (page)}
			<tr id={`${id}-page-${page}`} class:text-error={tooLarge}>
				<th scope="row">{page}{#if tooLarge}<span class="ml-2 font-normal">{$_('converter.tooLarge')}</span>{/if}</th>
				<td class="text-right tabular-nums">{width} × {height}</td>
			</tr>
		{/each}
	</GridView>
{/if}
