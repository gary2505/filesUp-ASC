<script lang="ts">
	import { SvelteMap } from 'svelte/reactivity';
	import Button from '$lib/ui/tpl/button.svelte';
	import PanelCloseButton from '$lib/features/panels/panel-close-button.svelte';
	import Select from '$lib/ui/tpl/select.svelte';
	import Refresh from '$lib/ui/icons/refresh.svelte';
	import { getDragPaths, hasDragPaths } from '$lib/folderTree/parts/drag-drop';
	import { basename } from '$lib/shared/paths';
	import { formatBytes } from '$lib/shared/format';
	import { isWindowsStore } from '$lib/stores/platform-store';
	import { _ } from 'svelte-i18n';
	import { converter } from './store.svelte';
	import PageDimensions from './page-dimensions.svelte';
	import { extension, formatLabel, isImage, isPdfImageExport, MAX_PDF_DPI, MIN_PDF_DPI } from './formats';
	import { pdfPageDimensions, type Addon, type Format, type PdfPagePreview } from './service';

	let { embedded = false }: { embedded?: boolean } = $props();
	const id = $props.id();
	const listLayer = $derived(embedded ? 231 : undefined);
	let addonsDetails = $state<HTMLDetailsElement>();

	$effect(() => {
		if (converter.addonsOpen) addonsDetails?.scrollIntoView({ block: 'nearest' });
	});

	let dragging = $state(false);
	let files = $derived(converter.files);
	let common = $derived(converter.commonTargets(files.map(({ path }) => path)));
	let combined = $derived(converter.combine && converter.canCombine);
	let sameTarget = $derived(common.find((format) => files.every((file) => file.target === format)) ?? '');
	let hasJpg = $derived(!combined && files.some(({ target }) => target === 'jpg'));
	let hasImageBackground = $derived(combined || files.some(({ path, target }) => isImage(path) && (target === 'jpg' || target === 'pdf')));
	let hasDocumentReflow = $derived(files.some(({ path, target }) => ['docx', 'odt'].includes(extension(path)) && target !== 'pdf'));
	let hasPdfSource = $derived(files.some(({ path }) => extension(path) === 'pdf'));
	let pdfImages = $derived(combined ? [] : files.filter(({ path, target }) => isPdfImageExport(path, target)));
	let hasPdfImages = $derived(pdfImages.length > 0);
	let invalidDpi = $derived(hasPdfImages && (converter.pdfDpi === undefined || !Number.isInteger(converter.pdfDpi)
		|| converter.pdfDpi < MIN_PDF_DPI || converter.pdfDpi > MAX_PDF_DPI));
	const previews = new SvelteMap<number, PdfPagePreview>();
	const pdfPreviews = $derived.by(() => {
		const current = new Map<number, { dimensions?: ReturnType<typeof pdfPageDimensions>[]; error?: string }>();
		const dpi = converter.pdfDpi;
		if (invalidDpi || dpi === undefined) return current;
		for (const { id } of pdfImages) {
			const preview = previews.get(id);
			if (preview?.pages !== converter.pages) continue;
			current.set(id, 'error' in preview
				? { error: preview.error }
				: { dimensions: preview.sizes.map((size) => pdfPageDimensions(size, dpi)) });
		}
		return current;
	});
	const checkingPdfSizes = $derived(pdfPreviews.size < pdfImages.length);
	const pdfSizeError = $derived([...pdfPreviews.values()].some(({ error }) => error !== undefined));
	const oversizedPdf = $derived([...pdfPreviews.values()].some(({ dimensions }) => dimensions?.some(({ tooLarge }) => tooLarge)));
	let hasPdfText = $derived(files.some(({ path, target }) => extension(path) === 'pdf' && ['txt', 'odt', 'docx'].includes(target)));
	let unavailable = $derived(!combined && files.some(({ path, target }) => !converter.targets(path).includes(target)));
	let ready = $derived(files.length > 0 && !unavailable && !invalidDpi && !checkingPdfSizes && !pdfSizeError && !oversizedPdf && !converter.probing);

	const addonItems: { id: Addon; name: string; help: string }[] = $derived([
		{ id: 'libreOffice', name: 'LibreOffice', help: $_('converter.addon.libreOffice') },
		{ id: 'poppler', name: 'Poppler', help: $_('converter.addon.poppler') },
		{ id: 'ffmpeg', name: 'FFmpeg', help: $_('converter.addon.ffmpeg') },
		{
			id: 'tesseract',
			name: 'Tesseract',
			help: $isWindowsStore
				? $_('converter.addon.tesseract.windows')
				: $_('converter.addon.tesseract')
		}
	]);
	const presets = $derived([
		{ value: 'default', label: $_('converter.preset.default') },
		{ value: 'web', label: $_('converter.preset.web') },
		{ value: 'high', label: $_('converter.preset.high') },
		{ value: 'small', label: $_('converter.preset.small') }
	]);
	const qualityLevels: Record<string, number> = { default: 90, web: 82, high: 98, small: 60 };
	let preset = $derived(presets.find(({ value }) => qualityLevels[value] === converter.quality)?.value ?? '');
	const options = (formats: Format[]) => formats.map((format) => ({ value: format, label: formatLabel(format) }));

	function dragOver(event: DragEvent) {
		if (!hasDragPaths(event)) return;
		event.preventDefault();
		if (event.dataTransfer) event.dataTransfer.dropEffect = 'copy';
		dragging = true;
	}

	function drop(event: DragEvent) {
		event.preventDefault();
		event.stopPropagation();
		dragging = false;
		const paths = getDragPaths(event);
		if (paths?.length) void converter.add(paths);
	}
</script>

<!-- Search label: File Converter (panel aria-label) -->
<section
	class="flex min-h-0 flex-1 flex-col overflow-hidden bg-base-100 text-sm"
	data-converter-panel
	aria-label={$_('converter.panel')}
>
	{#if !embedded}
		<header class="flex min-h-11 shrink-0 items-center gap-2 border-b border-base-300 bg-base-200 px-3">
			<span class="inline-flex h-4 w-4 text-primary" aria-hidden="true"><Refresh /></span>
			<h2 class="flex-1 font-semibold">{$_('converter.panel')}</h2>
			<!-- Search label: Restore | Expand (aria-pressed toggle button) -->
			<Button id={`${id}-expand`} class="btn-xs btn-ghost" aria-pressed={converter.expanded} onclick={() => (converter.expanded = !converter.expanded)}>
				{converter.expanded ? $_('converter.restore') : $_('converter.expand')}
			</Button>
			<PanelCloseButton id={`${id}-close`} onclick={() => (converter.view = null)} />
		</header>
	{/if}

	<div class="min-h-0 flex-1 space-y-4 overflow-auto p-4">
		{#if converter.preset}
			<div class="flex items-center justify-between gap-2 rounded-lg bg-base-200 px-3 py-2">
				<span class="font-medium">{converter.preset.label}</span>
				<Button id={`${id}-all-formats`} class="btn-ghost btn-xs" onclick={() => (converter.preset = null)}>{$_('converter.allFormats')}</Button>
			</div>
		{/if}
		<div
			role="region"
			aria-label={$_('converter.dropZone')}
			class={`rounded-lg border border-dashed px-4 py-5 text-center ${dragging ? 'border-primary bg-primary/10' : 'border-base-content/30'}`}
			ondragover={dragOver}
			ondragleave={(event) => {
				if (!(event.relatedTarget instanceof Node) || !event.currentTarget.contains(event.relatedTarget)) dragging = false;
			}}
			ondrop={drop}
		>
			<p class="mb-2 font-medium">{$_('converter.dropZone')}</p>
			<Button id={`${id}-browse`} class="btn-sm btn-outline" disabled={converter.probing} loading={converter.picking} onclick={() => converter.pickFiles()}>{$_('converter.addFiles')}</Button>
		</div>

		{#if converter.message}<p role="status" class="text-warning">{converter.message}</p>{/if}
		{#if converter.probeError}<p role="alert" class="text-error">{converter.probeError}</p>{/if}
		{#if files.length}
			<section aria-label={$_('converter.files', { values: { count: files.length } })} class="space-y-2">
				<div class="flex items-baseline justify-between">
					<h3 class="font-semibold">{$_('converter.files', { values: { count: files.length } })}</h3>
					<Button id={`${id}-clear`} class="btn-xs btn-ghost" onclick={() => converter.clearFiles()}>{$_('converter.clearAll')}</Button>
				</div>
				<ul class="divide-y divide-base-300 rounded-lg border border-base-300">
					{#each files as file (file.id)}
						<li class="flex min-w-0 flex-wrap items-center gap-x-2 gap-y-1 px-3 py-2">
							<div class="min-w-0 flex-1">
								<p class="truncate font-medium" title={file.path}>{basename(file.path)}</p>
								<p class="text-xs opacity-70">{formatBytes(file.size)} · {extension(file.path).toUpperCase()}</p>
							</div>
							<span aria-hidden="true">→</span>
							{#if combined}
								<span class="badge badge-outline">PDF</span>
							{:else}
								<!-- Search label: Target format for {name} (Select aria-label) -->
								<Select
									id={`${id}-format-${file.id}`}
									ariaLabel={$_('converter.targetFor', { values: { name: basename(file.path) } })}
									class="w-28"
									size="sm"
									layer={listLayer}
									value={file.target}
									placeholder={$_('converter.chooseFormat')}
									items={options(converter.targets(file.path))}
									onchange={(value) => { file.target = value as Format; }}
								/>
							{/if}
							<!-- Search label: Remove {name} (icon button aria-label) -->
							<Button
								id={`${id}-remove-${file.id}`}
								class="btn-xs btn-ghost"
								aria-label={$_('converter.removeFile', { values: { name: basename(file.path) } })}
								onclick={() => {
									converter.files = converter.files.filter(({ id }) => id !== file.id);
									if (!converter.canCombine) converter.combine = false;
								}}
							>✕</Button>
						</li>
					{/each}
				</ul>
			</section>

			<section aria-label={$_('converter.outputSettings')} class="space-y-3 border-t border-base-300 pt-3">
				{#if converter.canCombine}
					<label class="flex w-fit items-center gap-2">
						<input type="checkbox" class="checkbox checkbox-sm" bind:checked={converter.combine} />
						{$_('converter.combineImages')}
					</label>
				{/if}
				{#if common.length && !combined && files.length > 1}
					<div class="flex flex-wrap items-center justify-between gap-2">
						<span>{$_('converter.convertAllTo')}</span>
						<!-- Search label: Convert all to (Select aria-label), Mixed formats (placeholder) -->
						<Select id={`${id}-all-targets`} class="w-44" ariaLabel={$_('converter.convertAllTo')} size="sm" value={sameTarget}
							placeholder={$_('converter.mixedFormats')} items={options(common)} layer={listLayer}
							onchange={(format) => { for (const file of files) file.target = format as Format; }} />
					</div>
				{/if}
				{#if hasJpg}
					<div class="flex flex-wrap items-center justify-between gap-2">
						<span>{$_('converter.jpgPreset')}</span>
						<!-- Search label: JPG preset (Select aria-label), Custom (placeholder) -->
						<Select id={`${id}-preset`} class="w-52" ariaLabel={$_('converter.jpgPreset')} size="sm" items={presets} value={preset} placeholder={$_('converter.custom')} layer={listLayer}
							onchange={(value) => { converter.quality = qualityLevels[value] ?? converter.quality; }} />
					</div>
					<label class="block">
						<span class="mb-1 flex justify-between">{$_('converter.quality')} <span>{converter.quality}%</span></span>
						<input type="range" class="range range-primary range-xs block" min="1" max="100" bind:value={converter.quality} />
					</label>
				{/if}
				{#if hasImageBackground}
					<label class="flex flex-wrap items-center justify-between gap-2">
						{$_('converter.background')}
						<input type="color" class="h-7 w-12 cursor-pointer rounded border border-base-300 bg-base-200" bind:value={converter.background} />
					</label>
				{/if}
				{#if hasPdfSource}
					{#if hasPdfImages}
						<label class="flex flex-wrap items-center justify-between gap-2">
							{$_('converter.pdfDpi')}
							<input type="number" min={MIN_PDF_DPI} max={MAX_PDF_DPI} step="1"
								class="input input-sm input-bordered w-44" bind:value={converter.pdfDpi}
								aria-invalid={invalidDpi} aria-describedby={invalidDpi ? `${id}-dpi-error` : undefined} />
						</label>
						{#if invalidDpi}
							<p id={`${id}-dpi-error`} class="text-xs text-error">{$_('converter.dpiRange', { values: { min: MIN_PDF_DPI, max: MAX_PDF_DPI } })}</p>
						{/if}
					{/if}
					<label class="flex flex-wrap items-center justify-between gap-2">
						{$_('converter.pdfPages')}
						<input type="text" class="input input-sm input-bordered w-44" placeholder={$_('converter.pagesHint')} bind:value={converter.pages} />
					</label>
					{#if hasPdfImages && !invalidDpi && converter.pdfDpi !== undefined}
						<section aria-label={$_('converter.expectedDimensions')} class="space-y-2">
							<h3 class="font-medium">{$_('converter.expectedDimensions')}</h3>
							{#each pdfImages as file (file.id)}
								{@const preview = pdfPreviews.get(file.id)}
								<PageDimensions id={`${id}-dimensions-${file.id}`} path={file.path} pages={converter.pages}
									dimensions={preview?.dimensions} error={preview?.error} showFilename={pdfImages.length > 1} onpreview={(result) => {
										if (result) previews.set(file.id, result);
										else previews.delete(file.id);
									}} />
							{/each}
						</section>
					{/if}
					{#if hasPdfText}
						<p class="text-xs opacity-70">{$_('converter.editableNote')}</p>
						{#if converter.capabilities?.ocr}
							<label class="flex w-fit items-center gap-2">
								<input type="checkbox" class="checkbox checkbox-sm" bind:checked={converter.ocr} />
								{$isWindowsStore ? $_('converter.ocrWindows') : $_('converter.ocr')}
							</label>
						{:else if !$isWindowsStore && !converter.probing}
							<p class="text-xs opacity-70">{$_('converter.ocrHint')}</p>
						{/if}
					{/if}
				{/if}
				{#if files.some(({ target }) => target === 'csv')}
					<p class="text-xs opacity-70">{$_('converter.csvNote')}</p>
				{/if}
				{#if hasDocumentReflow}
					<p class="text-xs opacity-70">{$_('converter.reflowNote')}</p>
				{/if}
				<div class="space-y-1">
					<div class="flex flex-wrap items-center justify-between gap-2">
						<span>{$_('converter.saveTo')}</span>
						<Button id={`${id}-destination`} class="btn-xs" onclick={() => converter.pickOutputFolder()}>{$_('converter.chooseFolder')}</Button>
					</div>
					{#if converter.outputFolder}
						<div class="flex min-w-0 items-center justify-between gap-2">
							<span class="truncate text-xs" title={converter.outputFolder}>{converter.outputFolder}</span>
							<Button id={`${id}-same-folder`} class="btn-xs btn-ghost" onclick={() => (converter.outputFolder = null)}>{$_('converter.reset')}</Button>
						</div>
					{:else}
						<p class="text-xs opacity-70">{$_('converter.sameFolder')}</p>
					{/if}
				</div>
				<label class="flex w-fit items-center gap-2">
					<input type="checkbox" class="checkbox checkbox-sm" bind:checked={converter.openOutput} />
					{$_('converter.openOutput')}
				</label>
				<p class="text-xs opacity-70">{$_('converter.safetyNote')}</p>
			</section>
		{/if}

		{#if converter.recent}
			<Button id={`${id}-recent`} class="btn-xs btn-ghost" onclick={() => converter.useRecent()}>{$_('converter.useRecent')}</Button>
		{/if}

		{#if converter.history.length}
			<details class="rounded-lg border border-base-300 bg-base-200" bind:open={converter.historyOpen}>
				<summary class="cursor-pointer px-3 py-2 font-medium">{$_('converter.history')}</summary>
				<ul class="divide-y divide-base-300 px-3">
					{#each converter.history as entry (entry.id)}
						<li class="space-y-1 py-2 text-xs">
							<p class="font-medium">{basename(entry.job.paths[0])} → {formatLabel(entry.job.settings.target)}</p>
							{#if entry.error}
								<div class="flex flex-wrap items-center gap-2">
									<span class="text-error">{entry.error}</span>
									<Button id={`${id}-retry-${entry.id}`} class="btn-xs" onclick={() => converter.retry(entry)}>{$_('converter.retry')}</Button>
								</div>
							{:else}
								{#each entry.outputs as output, index (output)}
									<div class="flex flex-wrap items-center gap-1">
										<Button id={`${id}-result-${entry.id}-${index}`} class="btn-xs btn-ghost max-w-full" title={output}
											onclick={() => converter.act('open', output)}>{basename(output)}</Button>
										<Button id={`${id}-reveal-${entry.id}-${index}`} class="btn-xs btn-ghost"
											onclick={() => converter.act('reveal', output)}>{$_('converter.showInFolder')}</Button>
									</div>
								{/each}
							{/if}
						</li>
					{/each}
				</ul>
			</details>
		{/if}

		<details class="rounded-lg border border-base-300 bg-base-200" bind:this={addonsDetails} bind:open={converter.addonsOpen}>
			<summary class="cursor-pointer px-3 py-2 font-medium">{$_('converter.addons')}</summary>
			<div class="space-y-2 px-3 pb-3">
				<p class="text-xs opacity-70">{$_('converter.addonsHint')}</p>
				{#each addonItems as addon (addon.id)}
					{#if addon.id !== 'poppler' || !$isWindowsStore}
						<label class="flex items-center gap-2">
							<input type="checkbox" class="checkbox checkbox-sm" checked={converter.addons[addon.id]}
								disabled={!converter.capabilities?.installed[addon.id] || converter.probing}
								onchange={(event) => converter.setAddon(addon.id, event.currentTarget.checked)} />
							<span class="min-w-0 flex-1">{addon.name}<small class="block opacity-70">{addon.help}</small></span>
							{#if !converter.capabilities?.installed[addon.id]}<small class="opacity-70">{$_('converter.unavailable')}</small>{/if}
						</label>
					{/if}
				{/each}
				<Button id={`${id}-refresh`} class="btn-xs" loading={converter.probing} onclick={() => converter.refreshCapabilities()}>{$_('converter.refreshEngines')}</Button>
			</div>
		</details>
	</div>

	<footer class="flex min-h-12 shrink-0 flex-wrap items-center justify-between gap-2 border-t border-base-300 bg-base-200 px-4 py-2">
		<span class="text-xs opacity-70" aria-live="polite">
			{#if converter.pending}
				{$_('converter.jobsFinished', { values: { finished: converter.finished, total: converter.finished + converter.pending } })}
			{:else if unavailable}
				{$_('converter.chooseFormats')}
			{:else if oversizedPdf}
				{$_('converter.lowerDpi')}
			{:else if pdfSizeError}
				{$_('converter.checkPreview')}
			{:else if checkingPdfSizes && !invalidDpi}
				{$_('converter.checkingDimensions')}
			{:else}
				{$_('converter.ready', { values: { count: files.length } })}
			{/if}
		</span>
		<Button id={`${id}-run`} class="btn-primary btn-sm" disabled={!ready || !!converter.pending} onclick={() => converter.runPanel()}>
			{combined ? $_('converter.combineIntoPdf') : $_('converter.convert', { values: { count: files.length } })}
		</Button>
	</footer>
</section>
