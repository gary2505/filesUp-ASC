<!--
  FILE: src/lib/P3/Preview/doc-pages.svelte
  Paginated document viewport (Single Page / Two Pages) for the document view system.

  Owns: A4 page sheets in a vertical scroll (Two Pages = consecutive pairs), the hidden
  measurement pass (lean CodeMirror ruler for code, prose measurer for markdown), page
  zoom via CSS transform (pagination is computed at 100% and zoom-invariant), and
  windowed mounting (current spread ± 1 — only those page editors/DOM nodes exist).

  CRITICAL for next agent:
  1) Zoom never re-paginates: the sizer div carries natural×zoom, the layer scales.
  2) Code page slices and the ruler MUST share the lean extension recipe (always wrapped,
     same gutter) or wrap points drift and pages clip.
  3) Markdown blocks are MOVED from the measurer into their page (no cloning); every
     repagination re-renders markdown into the measurer first.

  USED BY: rendered-preview.svelte
-->
<script lang="ts">
	import CodeEditor from './code-editor.svelte';
	import { renderMarkdown } from './render-markdown';
	import {
		CONTENT_H,
		CONTENT_W,
		PAGE_GAP,
		PAGE_H,
		PAGE_W,
		PAGE_MARGIN,
		paginateByBlockHeights,
		pageOfIndex,
		type PageSlice
	} from './doc-pagination';

	let {
		source,
		ext,
		isMarkdown,
		mode,
		zoom,
		onPageChange,
		onPages
	}: {
		source: string;
		ext: string;
		isMarkdown: boolean;
		mode: 'single' | 'two';
		zoom: number;
		onPageChange?: (page: number) => void;
		onPages?: (pages: PageSlice[]) => void;
	} = $props();

	// Same classes as the legacy markdown branch in P3-preview.svelte so measurer and
	// page content render identically (width + typography → same block heights).
	import { defaultFontPx, fontFamily } from '$lib/office-v1-2/font-defaults';
	const PROSE_CLASSES = 'prose prose-base-content max-w-none';
	const proseFont = `font-family: ${fontFamily('preview')}; font-size: ${defaultFontPx}px`;
	// CM adds ~16px of vertical chrome (content padding) on top of summed line heights —
	// reserve it so the last line on a page is never clipped.
	const CODE_CONTENT_H = CONTENT_H - 16;

	let measurerEl: HTMLDivElement | null = $state(null);
	let rulerRef: any = $state(null);
	let scrollEl: HTMLDivElement | null = $state(null);

	let pages = $state<PageSlice[] | null>(null);
	let mdPageNodes = $state<Element[][]>([]);
	let codeLines = $state<string[]>([]);
	let currentSpread = $state(0);
	// Scroll target queued while pagination is still running; applied when pages land.
	let pendingPage: number | null = null;
	let prevZoom = 0;

	interface Spread {
		top: number;
		height: number;
		pages: PageSlice[];
	}

	const spreads = $derived.by(() => {
		const pgs = pages ?? [];
		const out: Spread[] = [];
		let top = 0;
		if (mode === 'two') {
			for (let i = 0; i < pgs.length; i += 2) {
				const pair = pgs.slice(i, i + 2);
				const h = pair.reduce((m, p) => Math.max(m, p.height), 0);
				out.push({ top, height: h + PAGE_GAP, pages: pair });
				top += h + PAGE_GAP;
			}
		} else {
			for (const p of pgs) {
				out.push({ top, height: p.height + PAGE_GAP, pages: [p] });
				top += p.height + PAGE_GAP;
			}
		}
		return out;
	});

	const naturalW = $derived(mode === 'two' ? 2 * PAGE_W + PAGE_GAP : PAGE_W);
	const naturalH = $derived(
		spreads.length ? spreads[spreads.length - 1].top + spreads[spreads.length - 1].height - PAGE_GAP : 0
	);

	// ── Measurement / pagination ─────────────────────────────────────────────
	// Generation guard: rapid source changes can interleave async measures (image
	// waits) — only the latest generation may write page state.
	let generation = 0;

	async function repaginate() {
		const gen = ++generation;
		// Double rAF: let the ruler's CodeMirror apply the new doc and lay out before
		// lineBlockAt forces measurement.
		await new Promise<void>((r) => requestAnimationFrame(() => requestAnimationFrame(() => r())));
		if (gen !== generation) return;
		if (isMarkdown) {
			if (!measurerEl) return;
			measurerEl.innerHTML = renderMarkdown(source);
			await waitForImages(measurerEl);
			if (gen !== generation) return;
			const children = Array.from(measurerEl.children) as HTMLElement[];
			const heights = children.map((el) => {
				const cs = getComputedStyle(el);
				return el.offsetHeight + parseFloat(cs.marginTop || '0') + parseFloat(cs.marginBottom || '0');
			});
			const pgs = paginateByBlockHeights(heights, CONTENT_H);
			pages = pgs;
			mdPageNodes = pgs.map((p) => children.slice(p.start, p.start + p.count));
		} else {
			codeLines = source.split('\n');
			const heights = rulerRef?.measureLineHeights?.() ?? [];
			if (gen !== generation) return;
			pages = paginateByBlockHeights(heights, CODE_CONTENT_H);
			mdPageNodes = [];
		}
		applyPendingScroll();
		// Content shrank (edit/delete): keep the window pointing at an existing spread,
		// otherwise nothing mounts and the viewport goes blank with no scroll to recover.
		if (currentSpread > spreads.length - 1) currentSpread = Math.max(0, spreads.length - 1);
		onPages?.(pages);
		onPageChange?.(getCurrentPage());
	}

	// Images change block heights once loaded — wait briefly so pagination is final.
	async function waitForImages(container: HTMLElement) {
		const imgs = Array.from(container.querySelectorAll('img'));
		if (imgs.length === 0) return;
		await Promise.race([
			Promise.all(imgs.map((img) => img.decode().catch(() => {}))),
			new Promise((r) => setTimeout(r, 1500))
		]);
	}

	$effect(() => {
		const src = source;
		const md = isMarkdown;
		void src;
		void md;
		const raf = requestAnimationFrame(() => void repaginate());
		return () => cancelAnimationFrame(raf);
	});

	// Keep the viewport anchored on the same content when zoom changes.
	$effect(() => {
		const z = zoom;
		if (prevZoom !== 0 && scrollEl && prevZoom !== z) {
			const natural = scrollEl.scrollTop / prevZoom;
			scrollEl.scrollTop = natural * z;
		}
		prevZoom = z;
	});

	// ── Scroll / page tracking ───────────────────────────────────────────────
	function spreadOfScroll(): number {
		if (!scrollEl || spreads.length === 0) return 0;
		const naturalTop = scrollEl.scrollTop / zoom;
		let found = 0;
		for (let i = 0; i < spreads.length; i++) {
			if (naturalTop + 1 >= spreads[i].top) found = i;
			else break;
		}
		return found;
	}

	function onScroll() {
		const found = spreadOfScroll();
		if (found !== currentSpread) {
			currentSpread = found;
			onPageChange?.(getCurrentPage());
		}
	}

	function applyPendingScroll() {
		if (pendingPage !== null && scrollEl && pages) {
			scrollToPage(pendingPage);
			pendingPage = null;
		}
	}

	// ── Public API (bind:this) — position preservation with the Normal views ──
	export function scrollToPage(pageIndex: number) {
		if (!pages || !scrollEl) {
			pendingPage = pageIndex;
			return;
		}
		const clamped = Math.max(0, Math.min(pageIndex, pages.length - 1));
		const spreadIndex = mode === 'two' ? Math.floor(clamped / 2) : clamped;
		const spread = spreads[spreadIndex];
		if (spread) {
			// Mount the target sheets before the next scroll event, even for long jumps.
			currentSpread = spreadIndex;
			scrollEl.scrollTop = (spread.top + 1) * zoom;
			onPageChange?.(clamped);
		}
	}

	export function getCurrentPage(): number {
		const spread = spreads[currentSpread];
		if (!spread) return 0;
		// Two Pages reports the LEFT (even) page of the spread.
		return mode === 'two' ? currentSpread * 2 : currentSpread;
	}

	export function getPageCount(): number {
		return pages?.length ?? 0;
	}

	/** 1-based source line → page index (code documents only). */
	export function pageOfLine(line: number): number {
		return pages ? pageOfIndex(pages, Math.max(0, line - 1)) : 0;
	}

	/** Page index → 1-based first source line on it (code documents only). */
	export function firstLineOfPage(pageIndex: number): number {
		const p = pages?.[pageIndex];
		return p ? p.start + 1 : 1;
	}

	// Moves measured markdown blocks into the page content container (they are rendered
	// exactly once — the measurer re-renders fresh nodes on every repagination).
	function adoptBlocks(node: HTMLElement, blocks: Element[]) {
		node.replaceChildren(...blocks);
		return {
			update(next: Element[]) {
				node.replaceChildren(...next);
			}
		};
	}
</script>

<div class="relative h-full">
	<!-- Offscreen measurement host: ruler (code) / prose measurer (markdown) at CONTENT_W -->
	<div class="absolute top-0" style="left: -9999px; width: {CONTENT_W}px;" aria-hidden="true">
		{#if isMarkdown}
			<div bind:this={measurerEl} class="{PROSE_CLASSES}" style={proseFont}></div>
		{:else}
			<CodeEditor bind:this={rulerRef} lean content={source} fileExtension={ext} readOnly={true} />
		{/if}
	</div>

	{#if pages && pages.length > 0}
		<!-- Sizer carries natural×zoom so the scrollbar matches the scaled layer. -->
		<div
			bind:this={scrollEl}
			class="h-full overflow-auto bg-base-300/40"
			style="scroll-snap-type: y proximity;"
			onscroll={onScroll}
		>
			<div class="relative mx-auto" style="width: {naturalW * zoom}px; height: {Math.max(1, naturalH * zoom)}px;">
				<div class="absolute top-0 left-0" style="transform: scale({zoom}); transform-origin: top left; width: {naturalW}px;">
					{#each spreads as spread, si (si)}
						{#if si >= currentSpread - 1 && si <= currentSpread + 1}
							<div
								class="absolute left-1/2 -translate-x-1/2 flex"
								style="top: {spread.top}px; gap: {PAGE_GAP}px; scroll-snap-align: start;"
							>
								{#each spread.pages as page, pi (mode === 'two' ? si * 2 + pi : si)}
									{#if page}
										<div
											class="bg-base-100 border border-base-300 shadow-sm overflow-hidden shrink-0"
											style="width: {PAGE_W}px; height: {page.height}px; padding: {PAGE_MARGIN}px;"
										>
											{#if isMarkdown}
												<div class="{PROSE_CLASSES} w-full" style={proseFont} use:adoptBlocks={mdPageNodes[mode === 'two' ? si * 2 + pi : si] ?? []}></div>
											{:else}
												{@const slice = codeLines.slice(page.start, page.start + page.count).join('\n')}
												<div class="w-full h-full">
													<CodeEditor lean content={slice} fileExtension={ext} readOnly={true} lineNumberOffset={page.start} />
												</div>
											{/if}
										</div>
									{:else}
										<!-- Odd page count in Two Pages: ghost sheet for a balanced spread. -->
										<div
											class="border border-dashed border-base-300/50 shrink-0"
											style="width: {PAGE_W}px; height: {PAGE_H}px;"
										></div>
									{/if}
								{/each}
							</div>
						{/if}
					{/each}
				</div>
			</div>
		</div>
	{/if}
</div>
