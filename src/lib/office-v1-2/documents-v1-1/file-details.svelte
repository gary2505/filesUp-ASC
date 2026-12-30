<script lang="ts">
	import Button from '$lib/ui/tpl/button.svelte';
	import { basenameOf, dirOf } from '$lib/global-search-v1/path-utils';
	import { formatBytes } from '$lib/shared/format';
	import { fileUrl } from '$lib/P3/Preview/url';
	import ImagePreviewError from '$lib/P3/Preview/image-preview-error.svelte';
	import CodeEditor from '$lib/P3/Preview/code-editor.svelte';
	import { extOf, kindOf } from '$lib/P3/Preview/filetypes';
	import QuickDocx from '$lib/P3/Preview/quickview/previewers/QuickDocx.svelte';
	import FileName from './file-name.svelte';
	import Glyph from './glyph.svelte';
	import { documentFormat, documentImageMime, documentRoute, isDocumentImage, type Filter } from './model';
	import { documentThumbnail, fileProperties, readDocumentImage, readDocumentTextPreview, renderOfficePreview } from './service';

	let { path, busy, onopen, onreveal }: {
		path: string; busy: boolean; onopen: (path: string) => void; onreveal: (path: string) => void;
	} = $props();
	const id = $props.id();
	const dateFormat = new Intl.DateTimeFormat(undefined, { dateStyle: 'medium', timeStyle: 'short' });
	let properties = $state<{ size: number; modified: number | null }>();
	let thumbnail = $state('');
	let imageLoadFailed = $state(false);
	let previewText = $state<string | null>(null);
	let error = $state('');
	const typeLabels: Partial<Record<Filter, string>> = { pdf: 'PDF document', word: 'Word document', odt: 'OpenDocument text' };
	const name = $derived(basenameOf(path));
	const format = $derived(documentFormat(path));
	const isImage = $derived(isDocumentImage(path));
	const fitPageWidth = $derived(format === 'pdf' || format === 'word' || format === 'odt');
	const macroDocument = $derived(format === 'word' && extOf(name) === 'docm');
	const type = $derived(documentRoute(path) === 'rtf' ? 'RTF document' : typeLabels[format ?? 'all'] ??
		(name.includes('.') ? extOf(name).toUpperCase() : 'File'));

	async function loadThumbnail(file: string, current: AbortSignal) {
		if (documentFormat(file) === 'pdf') {
			const { loadPdfV2, renderPageToPngBase64 } = await import('$lib/features/pdf-js-v2/services/pdf-v2-loader');
			const pdf = await loadPdfV2(file, current);
			try {
				current.throwIfAborted();
				const image = await renderPageToPngBase64(pdf, 1, { maxDimension: 1200 });
				return 'data:image/png;base64,' + image;
			} finally {
				await pdf.destroy();
			}
		}
		const image = await documentThumbnail(file, current);
		return image.base64_png ? 'data:image/png;base64,' + image.base64_png : image.cached_path ? fileUrl(image.cached_path) : '';
	}

	$effect(() => {
		const file = path;
		const controller = new AbortController();
		const current = controller.signal;
		const office = format === 'word' || format === 'odt';
		const macro = macroDocument;
		const imageFile = isImage;
		let pageUrl = '';
		properties = undefined;
		thumbnail = '';
		imageLoadFailed = false;
		previewText = null;
		error = '';
		void fileProperties(file, current).then((value) => {
			if (!current.aborted) properties = value;
		}).catch(() => { if (!current.aborted) error = 'Could not load file information.'; });
		void (async () => {
			if (macro) return;
			if (office) {
				const bytes = await renderOfficePreview(file, current);
				if (current.aborted) return;
				pageUrl = URL.createObjectURL(new Blob([bytes], { type: 'image/png' }));
				thumbnail = pageUrl;
				return;
			}
			const mime = documentImageMime(file);
			if (mime) {
				const image = await readDocumentImage(file, mime, current).catch(() => '');
				if (current.aborted) return;
				if (image) {
					thumbnail = image;
					return;
				}
			}
			if (!imageFile && (kindOf(file) === 'text' || documentRoute(file) === 'rtf')) {
				const text = await readDocumentTextPreview(file, current).catch(() => null);
				if (current.aborted) return;
				if (text !== null) {
					previewText = text;
					return;
				}
			}
			const image = await loadThumbnail(file, current);
			if (!current.aborted) {
				thumbnail = image;
				imageLoadFailed = imageFile && !image;
			}
		})().catch(() => {
			if (!current.aborted && imageFile) imageLoadFailed = true;
		});
		return () => {
			controller.abort();
			if (pageUrl) URL.revokeObjectURL(pageUrl);
		};
	});
</script>

<aside aria-labelledby={id + '-file'} class="docs-surface min-w-0 space-y-3.5 p-4">
	<h2 id={id + '-file'} class="flex items-center gap-2.5 font-semibold">
		<span class="shrink-0 text-2xl text-[var(--docs-icon)]"><Glyph {path} /></span>
		<FileName {name} />
	</h2>
	{#if previewText !== null}
		<div role="region" aria-label={'Text preview of ' + name} class="h-52 overflow-hidden rounded-xl border border-[var(--docs-border)]">
			{#if previewText}
				<CodeEditor content={previewText} fileExtension={extOf(name)} lean readOnly fontSize={11} />
			{:else}
				<p class="p-3 text-sm text-base-content/70">Empty file</p>
			{/if}
		</div>
	{:else}
		<div class="grid overflow-hidden rounded-xl border border-[var(--docs-border)] bg-[var(--docs-tint)] {fitPageWidth ? 'h-52' : 'h-36'}">
			{#if macroDocument}
				<QuickDocx {path} fitWidth />
			{:else if imageLoadFailed}
				<ImagePreviewError />
			{:else if thumbnail}
				{#key thumbnail}
					<img src={thumbnail} alt={'Preview of ' + name}
						class={fitPageWidth ? 'block h-auto w-full self-start' : 'max-h-36 max-w-full place-self-center object-contain'}
						onerror={() => { thumbnail = ''; imageLoadFailed = isImage; }} />
				{/key}
			{:else}
				<span class="place-self-center text-5xl opacity-60"><Glyph {path} /></span>
			{/if}
		</div>
	{/if}
	<dl class="grid grid-cols-[auto_minmax(0,1fr)] gap-x-3 gap-y-1 text-sm">
		<dt>Type</dt><dd>{type}</dd>
		<dt>Size</dt><dd>{properties ? formatBytes(properties.size) : '—'}</dd>
		<dt>Modified</dt><dd>{properties?.modified ? dateFormat.format(properties.modified) : '—'}</dd>
		<dt>Location</dt><dd class="truncate" title={dirOf(path)}>{dirOf(path)}</dd>
	</dl>
	<div class="flex flex-wrap gap-2">
		<Button id={id + '-open'} class="docs-button docs-primary h-10 min-h-10" disabled={busy} onclick={() => onopen(path)}>
			Open <Glyph name="external" />
		</Button>
		<Button id={id + '-reveal'} class="docs-button h-10 min-h-10" disabled={busy} onclick={() => onreveal(path)}>
			<Glyph name="folder" /> Show in Explorer
		</Button>
	</div>
	{#if error}<p class="text-sm text-error" role="alert">{error}</p>{/if}
</aside>
