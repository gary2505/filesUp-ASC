<script lang="ts">
	import { tFallback as uiText } from '$lib/features/languages/i18n';
	import ContextMenu from '$lib/ui/tpl/contex-menu.svelte';
	import Popup from '$lib/ui/tpl/popup.svelte';
	import Input from '$lib/ui/tpl/input.svelte';
	import Checkbox from '$lib/ui/tpl/checkbox.svelte';
	import Button from '$lib/ui/tpl/button.svelte';
	import { thumbnailNavigation } from '$lib/P3/Preview/thumbnail-navigation';
	import type { OfficeWorkspace, PageAction } from './office-workspace';
	import type { PageInfo, Revision } from './office-types';
	import { exportPng, printPages } from './thumbnail-output';

	let { odt = false, canEditPages = false, workspace, revision, epoch, pages, urls, pageIndex, trackThumbnail, scrollId, saveCopy, navigateToPage }: {
		odt?: boolean;
		canEditPages?: boolean;
		workspace: OfficeWorkspace;
		revision: Revision;
		epoch: number;
		pages: PageInfo[];
		urls: Map<number, { url: string }>;
		pageIndex: number;
		trackThumbnail: (node: HTMLElement, index: number) => { destroy(): void };
		scrollId: string;
		saveCopy?: () => void;
		navigateToPage: (index: number) => void;
	} = $props();

	const selectedBackground = '#22d3ee';
	let splitting = $state(false);
	let actionRevision = $state<Revision>('');
	let actionEpoch = $state(0);
	let selected = $state<number[]>([]);
	let favorites = $state<number[]>([]);
	let all = $derived(selected.length === pages.length);
	let partial = $derived(!all && selected.length > 0);
	let open = $state(false);
	let anchorEl = $state<HTMLElement | null>(null);
	let point = $state({ x: 0, y: 0 });
	let indexClicked = $state(0);
	let targets = $derived(selected.includes(indexClicked) ? [...selected].sort((a,b) => a-b) : [indexClicked]);
	let starred = $derived(targets.every(i => favorites.includes(i)));
	let properties = $state(false);
	let exporting = $state(false);
	let busy = $state(false);
	let path = $state('');
	let error = $state('');
	let id = $derived(scrollId + '-thumbnails');
	let page = $derived(pages[indexClicked]);

	$effect(() => {
		if (selected.some(i => !pages[i])) selected = selected.filter(i => pages[i]);
		if (favorites.some(i => !pages[i])) favorites = favorites.filter(i => pages[i]);
		if (!page) open = properties = exporting = false;
	});

	function label(i: number) {
		return $uiText('ui.copy.page', 'Page {value1}', { value1: i + 1 });
	}

	function toggle(list: number[], i: number) {
		return list.includes(i) ? list.filter(n => n !== i) : [...list, i];
	}

	function show(event: MouseEvent, index: number) {
		event.preventDefault();
		event.stopPropagation();
		if (busy) return;
		anchorEl = event.currentTarget as HTMLElement;
		anchorEl.focus({ preventScroll: true });
		point = { x: event.clientX, y: event.clientY };
		indexClicked = index;
		actionRevision = revision;
		actionEpoch = epoch;
		error = '';
		open = true;
	}

	let clipboard = $derived(workspace.pageClipboard);
	let clip = $derived($clipboard?.epoch === epoch && ($clipboard.kind === 'copy' || $clipboard.revision === revision) ? $clipboard : null);
	let movingSelf = $derived(clip?.kind === 'cut' && clip.pages.includes(indexClicked));
	let quickActions = $derived(odt && clip ? [
		{ id: 'paste-before', label: $uiText('cmsec.menu.pasteBefore', 'Paste before'), disabled: !canEditPages || movingSelf,
			icon: 'M5 3v18M21 12H9m6-6-6 6 6 6' },
		{ id: 'paste-after', label: $uiText('cmsec.menu.pasteAfter', 'Paste after'), disabled: !canEditPages || movingSelf,
			icon: 'M19 3v18M3 12h12m-6-6 6 6-6 6' },
		{ id: 'clear-clipboard', label: $uiText('ui.foldertree.clear_clipboard', 'Clear Clipboard'),
			icon: 'M5 5l14 14M19 5 5 19' }
	] : [
		{ id: 'copy', label: $uiText('gs.menu.copy', 'Copy'), disabled: !odt && targets.length !== 1,
			icon: 'M9 9h12v12H9zM15 9V3H3v12h6' },
		{ id: 'cut', label: $uiText('gs.menu.cut', 'Cut'), disabled: !odt || !canEditPages,
			icon: 'M8 8L20 20M8 16L20 4M9 6a3 3 0 1 1-6 0 3 3 0 1 1 6 0M9 18a3 3 0 1 1-6 0 3 3 0 1 1 6 0' },
		{ id: 'delete', label: $uiText('common.delete', 'Delete'), disabled: !odt || !canEditPages,
			icon: 'M3 6h18M9 6V3h6v3M6 6l1 15h10l1-15M10 10v7m4-7v7' },
		{ id: 'favorite', label: starred ? $uiText('gs.history.removeFavorite', 'Remove from favorites') : $uiText('gs.history.addFavorite', 'Add to favorites'),
			icon: 'M12 2l3 6 7 1-5 5 1 7-6-3-6 3 1-7-5-5 7-1z' }
	]);
	let items = $derived([
		{ id: 'save', label: $uiText('preview.toolbar.office.saveCopy', 'Save copy…'), disabled: !saveCopy },
		{ id: 'split', label: $uiText('ui.pdf_js_v2.split_before_this_page', 'Split before this page…'), disabled: !odt || indexClicked === 0 },
		{ id: 'export', label: $uiText('ui.pdf_js_v2.export_page', 'Export page…') },
		{ id: 'print', label: $uiText('ui.pdf_js_v2.print_page', 'Print page…') },
		{ id: 'properties', label: $uiText('gs.ctx.properties', 'Properties'), separatorBefore: true }
	]);

	async function output(action: string) {
		const current = { workspace, epoch, revision };
		const indices = [...targets];
		const destination = path.trim().replace(/\.png$/i, '');
		async function render(i: number) {
			const bytes = await current.workspace.renderPage(current.epoch, current.revision, i);
			if (!bytes) throw new Error(label(i));
			return new Blob([bytes], { type: 'image/png' });
		}
		busy = true;
		error = '';
		try {
			if (action === 'copy') {
				await navigator.clipboard.write([new ClipboardItem({ 'image/png': render(indices[0]) })]);
			} else if (action === 'print') {
				await printPages(indices, render);
			} else {
				for (const i of indices) {
					const file = destination + (indices.length > 1 ? '-' + (i + 1) : '') + '.png';
					await exportPng(file, await render(i), $uiText('ui.foldertree.an_item_with_this_name_already_exists_here', 'An item with this name already exists here.'));
				}
				exporting = false;
			}
		} catch (cause) {
			error = String(cause);
		} finally {
			busy = false;
		}
	}

	async function runPageAction(action: PageAction) {
		if (busy) return;
		busy = true;
		error = '';
		try {
			await workspace.pageAction(action, action === 'split' || action.startsWith('paste-') ? [indexClicked] : [...targets], actionRevision, actionEpoch);
			if (action === 'copy' || action === 'cut') return;
			if (action === 'split') splitting = false;
			else {
				selected = [];
				favorites = [];
			}
		} catch (cause) {
			error = cause instanceof Error ? cause.message : String(cause);
		} finally {
			busy = false;
		}
	}

	function onAction(action: string) {
		switch (action) {
			case 'clear-clipboard': clipboard.set(null); break;
			case 'copy': if (odt) void runPageAction(action); else void output(action); break;
			case 'paste-before':
			case 'paste-after':
			case 'cut':
			case 'delete': void runPageAction(action); break;
			case 'split': splitting = true; break;
			case 'favorite':
				favorites = starred ? favorites.filter(i => !targets.includes(i)) : [...new Set([...favorites, ...targets])];
				break;
			case 'save': saveCopy?.(); break;
			case 'export':
				path = workspace.path.replace(/\.[^.\\/]+$/, '') + (targets.length === 1 ? '-' + (indexClicked + 1) : '') + '.png';
				exporting = true;
				break;
			case 'properties': properties = true; break;
			case 'print': void output(action); break;
		}
	}
</script>

	<aside data-sections-panel class="w-[190px] shrink-0 overflow-y-auto border-r border-base-300 bg-base-200 py-1"
		aria-label={$uiText("ui.office_v1_2.document_pages" /* Document pages */, "Document pages")}>
		<label class="sticky top-0 z-10 flex cursor-pointer items-center gap-2 border-b border-base-300 bg-base-200 px-3 py-2 text-sm">
			<Checkbox {selectedBackground} ariaLabel={$uiText('cmsec.panel.selectAll', 'Select all')} checked={all} indeterminate={partial}
				onchange={() => selected = all ? [] : pages.map((_, i) => i)} />
			{$uiText('cmsec.panel.selectAll', 'Select all')}
		</label>
		{#if error && !exporting && !splitting}<p role="alert" class="break-all text-error text-xs">{error}</p>{/if}
		{#each pages as page, index}
		<div class="flex items-start gap-2 px-3" class:opacity-50={clip?.kind === 'cut' && clip.pages.includes(index)}>
			<span class="mt-4 flex">
			<!-- Search label: Page {value1} -->
			<Checkbox {selectedBackground} ariaLabel={label(index)} checked={selected.includes(index)}
				onchange={() => selected = toggle(selected, index)} />
			</span>
			<!-- Search label: Page {value1} -->
			<button type="button" class="btn btn-ghost group h-auto min-w-0 flex-1 flex-col px-0 py-2 scroll-mt-12 focus:outline-none"
				data-page-thumbnail
				use:thumbnailNavigation={pageIndex === index}
				use:trackThumbnail={index}
				aria-current={pageIndex === index ? 'page' : undefined}
				aria-label={label(index)}
				oncontextmenu={(event) => show(event, index)} onclick={() => navigateToPage(index)}>
				<span class="relative block w-full max-w-[124px] rounded-sm bg-white shadow-md {pageIndex === index ? 'ring-4 ring-cyan-400' : ''}"
					style:aspect-ratio={page.widthPoints + ' / ' + page.heightPoints}>
					{#if favorites.includes(index)}<span class="absolute right-1 top-1 text-warning" aria-hidden="true">★</span>{/if}
					{#if urls.has(index)}
						<img src={urls.get(index)?.url} alt="" class="h-full w-full object-contain" loading="lazy" />
					{/if}
					<span class="absolute bottom-2 left-1/2 -translate-x-1/2 flex items-center justify-center min-w-6 h-5 px-1 rounded-full text-white text-xs font-bold leading-none {pageIndex === index ? 'bg-cyan-400' : 'bg-neutral'}">
						{index + 1}
					</span>
				</span>
			</button></div>
		{/each}
	</aside>

<ContextMenu quickIconSize={15} {id} bind:open {anchorEl} {point} dropdown {quickActions} {items} {onAction}
	title={label(indexClicked)} closeLabel={$uiText('common.close', 'Close')}
	quickLabel={$uiText('gs.ctx.quick', 'Quick actions')} />

<Popup id={id + '-split-dialog'} bind:open={splitting} title={$uiText('ui.pdf_js_v2.split_before_this_page', 'Split before this page…')}>
	<p>{label(indexClicked)}</p>
	<p>{$uiText('office.pages.splitNotice', 'Save two new ODT files. Unsupported formatting or content may be lost. The original stays unchanged.')}</p>
	{#each [1, 2] as part}
		<p class="break-all">{workspace.path.replace(/\.odt$/i, '')}-{part}.odt</p>
	{/each}
	{#if error}<p role="alert" class="break-all text-error">{error}</p>{/if}
	<Button id={id + '-split-save'} disabled={busy} onclick={() => runPageAction('split')}>{$uiText('common.save', 'Save')}</Button>
</Popup>

<Popup id={id + '-properties-dialog'} bind:open={properties} title={$uiText('gs.ctx.properties', 'Properties')}>
	{#if page}
		<p class="break-all">{workspace.path}</p>
		<p>{label(indexClicked)} / {pages.length} · {page.widthPoints} × {page.heightPoints} pt</p>
	{/if}
</Popup>
<Popup id={id + '-export-dialog'} bind:open={exporting} title={$uiText('ui.pdf_js_v2.export_page', 'Export page…')}>
	<label for={id + '-path'}>{$uiText('ui.office_v1_2.new_file_path', 'New file path')}</label>
	<Input id={id + '-path'} bind:value={path} initialFocus />
	{#if targets.length > 1}<p class="break-all">{path.replace(/\.png$/i, '')}-&#123;{targets.map(i => i+1).join(', ')}&#125;.png</p>{/if}
	{#if error}<p role="alert" class="break-all text-error">{error}</p>{/if}
	<Button id={id + '-export-save'} disabled={busy || !path.trim()} onclick={() => output('export')}>{$uiText('common.save', 'Save')}</Button>
</Popup>
