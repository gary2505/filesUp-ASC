<svelte:options runes={false} />

<script lang="ts">
	import { onDestroy, onMount, tick } from 'svelte';
	import Button from '$lib/ui/tpl/button.svelte';
	import Scrollbar from '$lib/ui/tpl/scrollbar.svelte';
	import type { OfficeWorkspace } from './office-workspace';
	import type { OfficeDocViewMode, PageInfo, PageRect, Revision, SurfaceState } from './office-types';
	import { officeSurface } from './office-surface';
	import { officePageCanvas } from './office-page-canvas';
	export let workspace: OfficeWorkspace;
	export let revision: Revision;
	export let epoch = 0;
	export let editable = false;
	export let zoom = 1;
	export let fit = true;
	export let viewMode: OfficeDocViewMode = 'single';
	export let pageIndex = 0;
	export let pageCount = 0;
	export let navInStatusBar = false;
	let active = false;
	let lastKey = '';
	let currentKey = '';
	let laidOutKey = '';
	let currentEpoch = epoch;
	let pages: PageInfo[] = [];
	let urls = new Map<number, { url: string; key: string; vector?: boolean }>();
	const pageKeys = new Map<number, string>();
	const fetching = new Map<number, string>();
	let visiblePages = new Set<number>();
	let renderFrame = 0;
	let loading = false;
	let layoutFrame = 0;
	let scrollPageIndex = pageIndex;
	let rootEl: HTMLElement;
	let pageList: HTMLDivElement;
	let viewportWidth = 0;
	let pageGap = 16;
	let input: HTMLTextAreaElement;
	let observer: IntersectionObserver | null = null;
	let resizeObserver: ResizeObserver | null = null;
	let controller: ReturnType<typeof officeSurface> | null = null;
	let surface: SurfaceState | null = null;
	let lastSurface: SurfaceState | null = null;
	let lastPreview: SurfaceState['preview'];
	let lastDamage: SurfaceState['damage'];
	let pendingDamage: SurfaceState['damage'];
	let pendingDamageEpoch = epoch;
	let pendingDirtyPages = new Set<number>();
	let focused = false;
	let composition = '';
	let inputStyle = 'left:-100px;top:0;height:16px;';
	const unsubscribe = workspace.state.subscribe((snapshot) => {
		surface = snapshot.surface;
		const damage = surface?.damage;
		if (!damage || damage === lastDamage) return;
		lastDamage = damage;
		if (pendingDamageEpoch !== snapshot.epoch) pendingDirtyPages = new Set();
		pendingDamageEpoch = snapshot.epoch;
		pendingDamage = damage;
		// Store subscribers run synchronously even when Svelte coalesces frames.
		// Retain damage from every committed edit, including skipped UI frames.
		pendingDirtyPages = new Set([...pendingDirtyPages, ...damage.changedPages]);
	});
	onDestroy(unsubscribe);
	const baseWidth = (page: PageInfo) => page.widthPoints * 96 / 72;
	function rectStyle(rect: PageRect, page: PageInfo) {
		return `left:${rect.x / page.widthPoints * 100}%;top:${rect.y / page.heightPoints * 100}%;width:${rect.width / page.widthPoints * 100}%;height:${Math.max(1, rect.height) / page.heightPoints * 100}%;`;
	}
	function updateInputPosition() {
		const caret = surface?.caret;
		const page = caret && rootEl?.querySelector<HTMLElement>(`[data-office-page="${caret.page}"]`);
		const info = caret && pages[caret.page];
		if (!caret || !page || !info) return;
		const box = page.getBoundingClientRect();
		inputStyle = `left:${box.left + caret.x / info.widthPoints * box.width}px;top:${box.top + caret.y / info.heightPoints * box.height}px;height:${Math.max(12, caret.height / info.heightPoints * box.height)}px;`;
	}
	async function revealCaret() {
		await tick();
		if (!active) return;
		updateInputPosition();
		if (focused && !composition) rootEl.querySelector('[data-office-focus]')?.scrollIntoView({ block: 'nearest', inline: 'nearest' });
	}
	async function render(page: number): Promise<void> {
		const key = pageKeys.get(page);
		const renderRevision = revision;
		const renderEpoch = epoch;
		if (!active || !key || laidOutKey !== currentKey || !pages[page] || urls.get(page)?.key === key || fetching.get(page) === key) return;
		fetching.set(page, key);
		let failed = false;
		try {
			const bytes = await workspace.renderPage(renderEpoch, renderRevision, page);
			if (!active || renderEpoch !== epoch || key !== pageKeys.get(page) || !bytes || !workspace.isCurrentRevision(renderEpoch, renderRevision)) return;
			const previous = urls.get(page);
			const url = URL.createObjectURL(new Blob([bytes], { type: 'image/png' }));
			urls.set(page, { url, key });
			if (previous) URL.revokeObjectURL(previous.url);
			urls = new Map(urls);
		} catch (e) {
			failed = true;
			if (active && renderEpoch === epoch && key === pageKeys.get(page)) workspace.reportError(e);
		} finally {
			if (fetching.get(page) === key) fetching.delete(page);
			if (!failed && active && visiblePages.has(page) && pages[page] && urls.get(page)?.key !== pageKeys.get(page)) scheduleVisiblePages();
		}
	}
	function resetEpoch() {
		if (currentEpoch === epoch) return;
		for (const entry of urls.values()) URL.revokeObjectURL(entry.url);
		urls = new Map(); pageKeys.clear(); fetching.clear();
		currentEpoch = epoch;
	}
	function scheduleVisiblePages() {
		if (!active || renderFrame) return;
		renderFrame = requestAnimationFrame(() => {
			renderFrame = 0;
			for (const page of visiblePages) void render(page);
		});
	}
	function previewPage(preview: SurfaceState['preview'], damage: SurfaceState['damage'], key: string) {
		if (!active) return;
		resetEpoch();
		if (damage && pendingDamageEpoch === epoch && `${epoch}:${damage.revision}` === key) {
			installPages(damage.pages, key);
			for (const page of pendingDirtyPages) if (pages[page]) pageKeys.set(page, key);
			pendingDamage = undefined;
			pendingDirtyPages = new Set();
			scheduleVisiblePages();
		}
		if (!preview || preview === lastPreview || `${epoch}:${preview.revision}` !== key) return;
		lastPreview = preview;
		if (laidOutKey !== key) {
			installPages(preview.pages, key);
			for (const page of pages) pageKeys.set(page.index, key);
		}
		const previous = urls.get(preview.page);
		const pageKey = pageKeys.get(preview.page) ?? key;
		pageKeys.set(preview.page, pageKey);
		// This is a complete native frame used as an offscreen comparison source.
		// The canvas action commits only changed pixels and keeps its DOM node.
		urls.set(preview.page, { url: URL.createObjectURL(new Blob([preview.svg], { type: 'image/svg+xml' })), key: pageKey, vector: true });
		if (previous) URL.revokeObjectURL(previous.url);
		urls = new Map(urls);
		scheduleVisiblePages();
	}
	function installPages(result: PageInfo[], key: string) {
		if (pages.length !== result.length || result.some((page, index) => page.index !== pages[index].index || page.widthPoints !== pages[index].widthPoints || page.heightPoints !== pages[index].heightPoints)) pages = result;
		laidOutKey = key;
		pageCount = pages.length;
		pageIndex = Math.min(pageIndex, Math.max(0, pages.length - 1));
		for (const [page, entry] of urls) if (page >= pages.length) { URL.revokeObjectURL(entry.url); urls.delete(page); pageKeys.delete(page); }
		for (const page of pageKeys.keys()) if (page >= pages.length) pageKeys.delete(page);
		for (const page of pages) if (!pageKeys.has(page.index)) pageKeys.set(page.index, key);
	}
	function canvasFrame(page: number, entry: { url: string; key: string; vector?: boolean } | undefined, info: PageInfo) {
		return {
			url: entry?.url, key: entry?.key ?? '', page,
			width: Math.ceil(baseWidth(info)), height: Math.ceil(info.heightPoints * 96 / 72),
			context: workspace.path,
			isCurrent: () => active && currentEpoch === epoch && !!entry && urls.get(page)?.url === entry.url && pageKeys.get(page) === entry.key,
			onError: (error: unknown) => {
				if (entry && urls.get(page)?.url === entry.url) {
					URL.revokeObjectURL(entry.url);
					urls.delete(page);
					urls = new Map(urls);
					if (entry.vector) { scheduleVisiblePages(); return; }
				}
				workspace.reportError(error);
			}
		};
	}
	async function layout(): Promise<void> {
		const key = currentKey;
		const layoutRevision = revision;
		const layoutEpoch = epoch;
		loading = true;
		resetEpoch();
		try {
			const result = await workspace.layoutPages(layoutEpoch, layoutRevision);
			if (!active || key !== currentKey || laidOutKey === key) return;
			if (!result) {
				if (!layoutFrame) layoutFrame = requestAnimationFrame(() => { layoutFrame = 0; if (active && key === currentKey) void layout(); });
				return;
			}
			installPages(result, key);
			for (const page of pages) pageKeys.set(page.index, key);
			scheduleVisiblePages();
		} catch (e) {
			if (active && key === currentKey) workspace.reportError(e);
		} finally {
			if (active && key === currentKey) loading = false;
		}
	}
	function observePages() {
		if (!observer || !active) return;
		observer.disconnect();
		for (const slot of rootEl.querySelectorAll('[data-office-page]')) observer.observe(slot);
		handleScroll();
	}
	function handleScroll() {
		updateInputPosition();
		const viewport = rootEl?.querySelector<HTMLElement>('#office-page-scroll');
		if (!viewport || !pages.length) return;
		const box = viewport.getBoundingClientRect();
		const threshold = box.top + Math.min(80, box.height / 3);
		const visible = Array.from(rootEl.querySelectorAll<HTMLElement>('[data-office-page]'))
			.find((page) => { const rect = page.getBoundingClientRect(); return rect.bottom > threshold && rect.top < box.bottom; });
		if (!visible) return;
		scrollPageIndex = Number(visible.dataset.officePage);
		pageIndex = scrollPageIndex;
	}
	async function navigateToPage(index: number) {
		await tick();
		if (!active || index !== pageIndex || index !== scrollPageIndex) return;
		const viewport = rootEl.querySelector<HTMLElement>('#office-page-scroll');
		const page = rootEl.querySelector<HTMLElement>(`[data-office-page="${index}"]`);
		if (!viewport || !page) return;
		viewport.scrollTop += page.getBoundingClientRect().top - viewport.getBoundingClientRect().top - 16;
		updateInputPosition();
	}
	function step(direction: 1 | -1) {
		pageIndex = Math.max(0, Math.min(pages.length - 1, pageIndex + direction * (viewMode === 'two' ? 2 : 1)));
	}
	export function navigateKey(event: KeyboardEvent): boolean {
		if (event.defaultPrevented || event.isComposing || event.altKey || event.shiftKey) return false;
		const target = event.target;
		if (target instanceof HTMLElement && target.closest('input, textarea, select, [contenteditable="true"], [role="dialog"]')) return false;
		const viewport = rootEl?.querySelector<HTMLElement>('#office-page-scroll');
		if (!viewport || !pages.length) return false;
		switch (event.key) {
			case 'PageUp':
			case 'PageDown':
				if (event.ctrlKey || event.metaKey) return false;
				viewport.scrollTop += (event.key === 'PageUp' ? -1 : 1) * viewport.clientHeight;
				break;
			case 'Home': viewport.scrollTop = 0; break;
			case 'End': viewport.scrollTop = viewport.scrollHeight; break;
			default: return false;
		}
		event.preventDefault();
		event.stopPropagation();
		handleScroll();
		return true;
	}
	$: if (active && `${epoch}:${revision}` !== lastKey) {
		lastKey = currentKey = `${epoch}:${revision}`;
		cancelAnimationFrame(layoutFrame);
		layoutFrame = requestAnimationFrame(() => {
			layoutFrame = 0;
			if (laidOutKey !== currentKey) void layout();
		});
	}
	$: previewPage(surface?.preview, pendingDamage, currentKey);
	$: displayPages = pages.map((_, index) => index);
	$: if (active && displayPages.length && pages.length) void tick().then(observePages);
	$: if (active && pages.length && pageIndex !== scrollPageIndex) {
		scrollPageIndex = pageIndex;
		void navigateToPage(pageIndex);
	}
	$: if (controller) controller.update({ workspace, enabled: editable, input, onComposition: (text) => composition = text, onFocus: (value) => focused = value });
	$: if (editable && surface && surface !== lastSurface) {
		lastSurface = surface;
		void revealCaret();
	}
	$: if (active && zoom && fit !== undefined && pages.length) void tick().then(updateInputPosition);
	$: if (active && fit && viewportWidth > 0 && pages.length) {
		const columns = viewMode === 'two' ? 2 : 1;
		const pageWidth = pages.reduce((width, page) => Math.max(width, baseWidth(page)), 0);
		zoom = Math.max(1, viewportWidth - (columns - 1) * pageGap) / (columns * pageWidth);
	}
	$: collapsed = !!surface?.selection && surface.selection.anchor.paragraph === surface.selection.focus.paragraph
		&& surface.selection.anchor.utf8Offset === surface.selection.focus.utf8Offset;
	onMount(() => {
		active = true;
		controller = officeSurface(rootEl, { workspace, enabled: editable, input, onComposition: (text) => composition = text, onFocus: (value) => focused = value });
		observer = new IntersectionObserver((entries) => {
			const visible = new Set(visiblePages);
			for (const entry of entries) if (entry.target instanceof HTMLElement) {
				const page = Number(entry.target.dataset.officePage);
				if (entry.isIntersecting) visible.add(page); else visible.delete(page);
			}
			visiblePages = visible;
			scheduleVisiblePages();
		}, { rootMargin: '150% 0px' });
		const viewport = rootEl.querySelector<HTMLElement>('#office-page-scroll');
		resizeObserver = new ResizeObserver(() => {
			viewportWidth = viewport?.clientWidth ?? 0;
			pageGap = Number.parseFloat(getComputedStyle(pageList).columnGap) || 0;
			handleScroll();
		});
		resizeObserver.observe(viewport ?? rootEl);
		rootEl.addEventListener('keydown', navigateKey);
		rootEl.addEventListener('scroll', handleScroll, true);
	});
	onDestroy(() => {
		active = false; cancelAnimationFrame(layoutFrame); cancelAnimationFrame(renderFrame); controller?.destroy(); observer?.disconnect(); resizeObserver?.disconnect();
		rootEl?.removeEventListener('scroll', handleScroll, true);
		rootEl?.removeEventListener('keydown', navigateKey);
		for (const entry of urls.values()) URL.revokeObjectURL(entry.url);
	});
</script>

<section bind:this={rootEl} tabindex="-1" class="relative flex min-h-0 min-w-[16rem] flex-1 flex-col bg-base-200" aria-label="Document pages">
	<textarea
		bind:this={input}
		class="office-input"
		style={inputStyle}
		tabindex={editable ? 0 : -1}
		readonly={!editable}
		aria-label="Document text editor"
		aria-multiline="true"
		autocomplete="off" autocapitalize="off" spellcheck={false}
	></textarea>
	{#if !navInStatusBar}
		<div class="flex items-center justify-center gap-2 border-b border-base-300 p-2">
			<Button id="office-page-prev" disabled={!pages.length || pageIndex === 0} onclick={() => step(-1)}>‹</Button>
			<span class="text-xs tabular-nums">{pages.length ? pageIndex + 1 : 0} / {pages.length}</span>
			<Button id="office-page-next" disabled={!pages.length || pageIndex >= pages.length - 1} onclick={() => step(1)}>›</Button>
		</div>
	{/if}
	<Scrollbar id="office-page-scroll" class="min-h-0 flex-1" x ariaLabel="Document pages">
		{#if loading && !pages.length}<p class="p-3 text-center text-xs" role="status">Rendering pages…</p>{/if}
		<div bind:this={pageList} class="mx-auto my-4 w-fit max-w-full gap-4" class:grid={viewMode === 'two'} class:grid-cols-2={viewMode === 'two'} class:flex={viewMode !== 'two'} class:flex-col={viewMode !== 'two'} class:items-center={viewMode !== 'two'}>
			{#each displayPages as index (index)}
				<div
					class="relative shrink-0 bg-white shadow-lg"
					class:cursor-text={editable}
					style={`width:${baseWidth(pages[index]) * zoom}px;max-width:${fit ? '100%' : 'none'};aspect-ratio:${pages[index].widthPoints} / ${pages[index].heightPoints};user-select:none;touch-action:${editable ? 'none' : 'auto'};`}
					data-office-page={index}
					data-width-points={pages[index].widthPoints}
					data-height-points={pages[index].heightPoints}
				>
					{#if visiblePages.has(index)}
						<!-- svelte-ignore a11y_no_interactive_element_to_noninteractive_role -->
						<canvas class="pointer-events-none absolute inset-0 h-full w-full" role="img" aria-label={`Document page ${index + 1}`} use:officePageCanvas={canvasFrame(index, urls.get(index), pages[index])}></canvas>
					{:else}<div class="flex h-full w-full items-center justify-center text-xs text-base-content/40">Page {index + 1}</div>{/if}
					{#if editable && surface}
						<div class="pointer-events-none absolute inset-0 overflow-hidden" aria-hidden="true">
							{#each surface.highlights.filter((rect) => rect.page === index) as rect}
								<div class="absolute bg-blue-500/25" style={rectStyle(rect, pages[index])}></div>
							{/each}
							{#if focused && surface.caret?.page === index}
								<div data-office-focus class="absolute" style={rectStyle(surface.caret, pages[index])}></div>
							{/if}
							{#if focused && surface.caret?.page === index && (collapsed || composition)}
								<div data-office-caret class="office-caret absolute border-l-2 border-black" style={rectStyle(surface.caret, pages[index])}></div>
								{#if composition}<span class="absolute whitespace-pre border-b border-black bg-white text-black" style={`${rectStyle(surface.caret, pages[index])}width:auto;font-size:${Math.max(12, surface.caret.height * zoom * 96 / 72)}px;`}>{composition}</span>{/if}
							{/if}
						</div>
					{/if}
				</div>
			{/each}
		</div>
	</Scrollbar>
</section>

<style>
	.office-input {
		position: fixed; width: 2px; min-width: 0; min-height: 0; margin: 0; padding: 0;
		border: 0; outline: none; resize: none; overflow: hidden; opacity: 0.01;
		color: transparent; background: transparent; caret-color: transparent; pointer-events: none;
	}
	.office-caret { width: 0 !important; animation: office-blink 1s step-end infinite; }
	@keyframes office-blink { 50% { opacity: 0; } }
	@media (prefers-reduced-motion: reduce) { .office-caret { animation: none; } }
</style>
