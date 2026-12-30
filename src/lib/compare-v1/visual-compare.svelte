<script lang="ts">
	import { _, tFallback as uiText } from '$lib/features/languages/i18n';
	import Button from '$lib/ui/tpl/button.svelte';
	import Input from '$lib/ui/tpl/input.svelte';
	import Scrollbar from '$lib/ui/tpl/scrollbar.svelte';
	import { fileNameOf, parentOf } from './utils';
	import { openVisualDocument, renderVisualPair, type VisualDocument } from './visual-service';

	let { left, right, destination, onready }: {
		left: string;
		right: string;
		destination?: string;
		onready?: (ready: boolean) => void;
	} = $props();
	const first = $derived(left <= right ? left : right);
	const second = $derived(left <= right ? right : left);
	const leftIndex = $derived(left === first ? 0 : 1);
	const rightIndex = $derived(1 - leftIndex);
	let documents = $state.raw<[VisualDocument, VisualDocument] | null>(null);
	let frame = $state.raw<Awaited<ReturnType<typeof renderVisualPair>> | null>(null);
	let openError = $state('');
	let pageError = $state('');
	let reopen = $state(0);
	let rerender = $state(0);
	let page = $state(1);
	let pageInput = $state('1');
	let highlight = $state(true);
	const total = $derived(documents ? Math.max(documents[0].pageCount, documents[1].pageCount) : 0);
	const rendering = $derived(!!total && !frame && !pageError);
	const status = $derived.by(() => {
		if (!frame) return '';
		if (!frame.pages[leftIndex]) return $_('diff.visual.rightOnly');
		if (!frame.pages[rightIndex]) return $_('diff.visual.leftOnly');
		if (frame.sizeChanged) return $_('diff.visual.sizeChanged');
		return $_(frame.mask ? 'diff.visual.changed' : 'diff.visual.same');
	});

	$effect(() => {
		onready?.(!!frame && !openError && !pageError);
	});

	function details(error: unknown): string {
		return error instanceof Error ? error.message : String(error);
	}

	$effect(() => {
		const paths = [first, second] as const;
		void reopen;
		const request = new AbortController();
		documents = null;
		openError = '';
		page = 1;
		pageInput = '1';
		highlight = !destination;
		const open = (path: string) => openVisualDocument(path, request.signal).catch((error) => {
			const name = destination && path === right ? destination : path;
			throw new Error(`${fileNameOf(name)} — ${details(error)}`);
		});
		// Preview and Compare share the native Office import workers.
		const openPair = async (): Promise<[VisualDocument, VisualDocument]> => [await open(paths[0]), await open(paths[1])];
		void openPair().then((opened) => {
			if (!request.signal.aborted) documents = opened;
		}).catch((error) => {
			if (request.signal.aborted) return;
			openError = details(error);
			request.abort();
		});
		return () => request.abort();
	});

	$effect(() => {
		const pair = documents;
		const number = page;
		void rerender;
		frame = null;
		pageError = '';
		if (!pair || number > total) return;
		const request = new AbortController();
		void renderVisualPair(pair, number, request.signal).then((result) => {
			if (!request.signal.aborted) frame = result;
		}).catch((error) => {
			if (request.signal.aborted) return;
			pageError = details(error);
			request.abort();
		});
		return () => request.abort();
	});

	function goTo(number: number) {
		if (total && Number.isSafeInteger(number)) page = Math.max(1, Math.min(number, total));
		pageInput = String(page);
	}

	function paint(canvas: HTMLCanvasElement, initial: ImageData) {
		function draw(pixels: ImageData) {
			canvas.width = pixels.width;
			canvas.height = pixels.height;
			canvas.getContext('2d')?.putImageData(pixels, 0, 0);
		}
		draw(initial);
		return { update: draw, destroy: () => { canvas.width = canvas.height = 0; } };
	}
</script>

{#snippet paper(path: string, index: number, label: string)}
	<section class="min-w-0 flex-1" aria-label={label}>
		<header class="mb-3 flex min-w-0 items-baseline gap-2">
			{#if destination}
				<span class="shrink-0 font-semibold">{label}</span>
			{/if}
			<span class="truncate font-semibold" title={path}>{fileNameOf(path)}</span>
			{#if destination}
				<span class="ml-auto shrink-0 text-xs text-base-content/65">{documents ? $_('diff.visual.total', { values: { total: documents[index].pageCount } }) : '–'}</span>
			{:else}
				<span class="truncate text-xs text-base-content/65" title={path}>{parentOf(path)}</span>
			{/if}
		</header>
		{#if frame}
			{@const pixels = frame.pages[index]}
			{#if pixels}
				<div class="relative mx-auto w-full" role="img" aria-label={$_('diff.visual.renderedPage', { values: { page } })}
					style:aspect-ratio={`${frame.width} / ${frame.height}`}
					style:max-width={`${frame.width * 96 / frame.dpi}px`}>
					<canvas use:paint={pixels} class="absolute left-0 top-0 bg-white shadow-md"
						aria-hidden="true"
						style:width={`${100 * pixels.width / frame.width}%`} style:height={`${100 * pixels.height / frame.height}%`}></canvas>
					{#if highlight && frame.mask}
						<canvas use:paint={frame.mask} class="pointer-events-none absolute inset-0 h-full w-full" aria-hidden="true"></canvas>
					{/if}
				</div>
			{:else}
				<p class="rounded-box border border-dashed border-base-content/25 p-6 text-center text-base-content/70">{$_('diff.visual.missingPage')}</p>
			{/if}
		{/if}
	</section>
{/snippet}

<div class="flex min-h-0 min-w-0 flex-1 flex-col">
	{#if documents && total}
		<div class="flex flex-wrap items-center gap-3 border-b border-base-300 px-3 py-2">
			<div class="flex items-center gap-2" role="group" aria-label={$_('diff.visual.pages')}>
				<Button id="fc-visual-prev" class="btn-sm" disabled={rendering || page === 1} onclick={() => goTo(page - 1)}>
					{$_('ui.common.previous_page')}
				</Button>
				<div class="w-16">
					<Input id="fc-visual-page" ariaLabel={$_('diff.visual.pageNumber')} bind:value={pageInput} inputmode="numeric"
						disabled={rendering} onblur={() => pageInput = String(page)} onkeydown={(event) => {
							if (event.key === 'Enter') goTo(Number(pageInput));
						}} />
				</div>
				<span class="whitespace-nowrap text-base-content/65">{$_('diff.visual.total', { values: { total } })}</span>
				<Button id="fc-visual-next" class="btn-sm" disabled={rendering || page === total} onclick={() => goTo(page + 1)}>
					{$_('ui.common.next_page')}
				</Button>
			</div>
			{#if frame?.mask}
				<Button id="fc-visual-highlight" class="btn-sm" aria-pressed={highlight} onclick={() => highlight = !highlight}>
					<span class="h-2.5 w-2.5 rounded-full bg-[#ed1874]" aria-hidden="true"></span>
					{$_('diff.visual.highlight')}
				</Button>
			{/if}
			<span role="status" class="text-base-content/75">{status}</span>
		</div>
	{/if}
	<Scrollbar id="fc-visual-pages" as="section" ariaLabel={$_('diff.visual.pages')} class="min-h-0 flex-1 bg-base-200">
		<div class="flex items-start gap-4 px-4 pt-4" class:pb-4={!!frame}>
			{@render paper(left, leftIndex, destination ? $uiText('diff.review.original', 'Original') : $_('diff.file.left'))}
			{@render paper(destination ?? right, rightIndex, destination ? $uiText('diff.review.converted', 'Converted preview') : $_('diff.file.right'))}
		</div>
		{#if openError || pageError}
			<div class="px-4 pb-4">
				<p class="mb-2 text-error" role="alert">{$_('diff.visual.failed')} {openError || pageError}</p>
				<Button id="fc-visual-retry" class="btn-sm" onclick={() => { if (openError) reopen++; else rerender++; }}>
					{$_('diff.visual.retry')}
				</Button>
			</div>
		{:else if !documents || rendering}
			<p class="flex items-center justify-center gap-2 p-4" role="status">
				<span class="loading loading-spinner loading-sm" aria-hidden="true"></span>
				{$_(documents ? 'diff.visual.rendering' : 'diff.visual.opening')}
			</p>
		{:else if !total}
			<p class="px-4 pb-4" role="status">{$_('diff.visual.empty')}</p>
		{/if}
	</Scrollbar>
</div>
