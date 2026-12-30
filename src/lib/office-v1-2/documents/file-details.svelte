<script lang="ts">
	import Button from '$lib/ui/tpl/button.svelte';
	import FileIcon from '$lib/ui/icons/file.svelte';
	import { basenameOf, dirOf } from '$lib/global-search-v1/path-utils';
	import { formatBytes } from '$lib/shared/format';
	import { fileUrl } from '$lib/P3/Preview/url';
	import { extOf } from '$lib/P3/Preview/filetypes';
	import { recentHistory } from '$lib/recent/recent-history.service';
	import { documentFormat, documentRoute, type Filter } from './model';
	import { documentThumbnail, fileProperties, openExternally, readRtf, revealDocument } from './service';

	let { path, opened = false, onopen }: { path: string; opened?: boolean; onopen?: (path: string) => void } = $props();
	const id = $props.id();
	const dateFormat = new Intl.DateTimeFormat(undefined, { dateStyle: 'medium', timeStyle: 'short' });
	let properties = $state<{ size: number; modified: number | null }>();
	let thumbnail = $state('');
	let text = $state<string>();
	let notice = $state('');
	let error = $state('');
	let signal: AbortSignal;
	const typeLabels: Partial<Record<Filter, string>> = { pdf: 'PDF document', word: 'Word document', odt: 'OpenDocument text' };
	const type = $derived(documentRoute(path) === 'rtf' ? 'RTF document' : typeLabels[documentFormat(path) ?? 'all'] ??
		(basenameOf(path).includes('.') ? extOf(basenameOf(path)).toUpperCase() : 'File'));

	async function loadThumbnail(file: string, current: AbortSignal) {
		if (documentFormat(file) === 'pdf') {
			const { loadPdfV2, renderPageToPngBase64 } = await import('$lib/features/pdf-js-v2/services/pdf-v2-loader');
			const pdf = await loadPdfV2(file, current);
			try {
				current.throwIfAborted();
				return `data:image/png;base64,${await renderPageToPngBase64(pdf, 1, { maxDimension: 300 })}`;
			} finally {
				await pdf.destroy();
			}
		}
		const image = await documentThumbnail(file, current);
		return image.base64_png ? `data:image/png;base64,${image.base64_png}` : image.cached_path ? fileUrl(image.cached_path) : '';
	}

	$effect(() => {
		const file = path;
		const controller = new AbortController();
		const current = controller.signal;
		signal = current;
		properties = undefined;
		thumbnail = '';
		text = undefined;
		error = '';
		notice = '';
		void fileProperties(file, current).then((value) => {
			if (!current.aborted) properties = value;
		}).catch(() => { if (!current.aborted) error = 'Could not load file information.'; });
		if (opened && documentRoute(file) === 'rtf') {
			void readRtf(file, current).then((value) => {
				if (!current.aborted) text = value;
			}).catch(() => { if (!current.aborted) notice = 'Could not preview the RTF document.'; });
		} else if (!opened) {
			void loadThumbnail(file, current).then((image) => {
				if (!current.aborted) thumbnail = image;
			}).catch(() => {});
		}
		return () => controller.abort();
	});

	function fileAction(action: typeof revealDocument, failure: string) {
		const current = signal;
		if (!current || current.aborted) return;
		error = '';
		const file = path;
		void action(file, current).then(() => {
			if (action === openExternally) recentHistory.recordOpen(file, false);
		}).catch(() => { if (!current.aborted) error = failure; });
	}
</script>

<section aria-labelledby={`${id}-file`} class="min-w-0 space-y-3 rounded-box border border-base-300 bg-base-100 p-3">
	<h2 id={`${id}-file`} class="flex items-center gap-2 break-all font-semibold"><FileIcon title="" class="shrink-0 text-primary" /> {basenameOf(path)}</h2>
	{#if !opened}
		<div class="grid h-32 place-items-center overflow-hidden rounded-box border border-base-300 bg-base-200">
			{#if thumbnail}
				<img src={thumbnail} alt={`Preview of ${basenameOf(path)}`} class="max-h-full max-w-full object-contain" onerror={() => thumbnail = ''} />
			{:else}
				<FileIcon title="" size={40} class="text-base-content/35" />
			{/if}
		</div>
	{/if}
	<dl class="grid grid-cols-[auto_minmax(0,1fr)] gap-x-3 gap-y-1 text-xs">
		<dt>Type</dt><dd>{type}</dd>
		<dt>Size</dt><dd>{properties ? formatBytes(properties.size) : '—'}</dd>
		<dt>Modified</dt><dd>{properties?.modified ? dateFormat.format(properties.modified) : '—'}</dd>
		<dt>Location</dt><dd class="break-words" title={path}>{dirOf(path)}</dd>
	</dl>
	<div class="flex flex-wrap gap-2">
		{#if onopen}
			<Button id={`${id}-open`} class="btn-primary btn-xs" onclick={() => onopen?.(path)}>Open</Button>
		{/if}
		{#if opened}
			<Button id={`${id}-external`} class="btn-outline btn-xs"
				onclick={() => fileAction(openExternally, 'Could not open the default app.')}>Open with default app</Button>
		{/if}
		<Button id={`${id}-reveal`} class="btn-outline btn-xs"
			onclick={() => fileAction(revealDocument, 'Could not show the file in Explorer.')}>Show in Explorer</Button>
	</div>
	{#if error}<p class="text-sm text-error" role="alert">{error}</p>{/if}
	{#if notice}<p class="text-sm" role="status">{notice}</p>{/if}
	{#if text !== undefined}
		<p class="text-xs text-base-content/65">RTF · Read-only text preview</p>
		<article class="whitespace-pre-wrap break-words rounded-box border border-base-300 bg-base-200 p-3 text-sm">
			{text || 'This document contains no text.'}
		</article>
	{/if}
</section>
