<!--
  FILE: src/lib/P3/Preview/rendered-preview.svelte
  Preview pane of the document view system (right pane in Split, full pane in Preview).
  Dispatches by file type:
    md          → rendered markdown prose (Normal) / paginated DocPages (Single/Two)
    txt/code    → read-only CodeMirror (Normal) / paginated DocPages (Single/Two)
    html/htm    → sandboxed iframe (disk URL, or srcdoc+<base> when live/dirty)
    svg         → <img> (disk URL) / sandboxed iframe srcdoc (live)
  Owns the ~300 ms live-update debounce, the html/svg page-zoom wrapper, and position
  preservation across Normal ↔ Single ↔ Two switches. Zoom semantics: page scale in
  Single/Two views, font size in Normal view.

  CRITICAL for next agent:
  1) Page views are read-only display layouts — the editable editor lives in the source
     pane (P3-preview keeps it mounted); this component never writes files.
  2) Position carry uses $effect.pre to read the OUTGOING view's position before the
     DOM swaps, then applies it to the incoming view after tick().

  USED BY: P3-preview.svelte
-->
<script lang="ts">
	import { tFallback as uiText } from '$lib/features/languages/i18n';
	import { tick } from 'svelte';
	import type { DocViewMode } from '$lib/features/settings/settings-preview';
	import CodeEditor from './code-editor.svelte';
	import DocPages from './doc-pages.svelte';
	import ImagePreviewError from './image-preview-error.svelte';
	import { injectBaseHref, renderMarkdown } from './render-markdown';
	import { defaultFontPx, fontFamily } from '$lib/office-v1-2/font-defaults';
	import { fileUrlSlashed } from './url';

	let {
		ext,
		source,
		assetSrc = null,
		path = null,
		viewMode,
		zoom,
		live = false,
		onPages,
		onVisibleLineChange,
		onPageChange
	}: {
		ext: string;
		source: string;
		/** Disk-truth URL (asset protocol) for html/svg when not rendering live text. */
		assetSrc?: string | null;
		path?: string | null;
		viewMode: DocViewMode;
		zoom: number;
		/** true → render from `source` (unsaved edits honored); false → disk URL. */
		live?: boolean;
		onPages?: (pages: import('./doc-pagination').PageSlice[]) => void;
		onPageChange?: (index: number) => void;
		onVisibleLineChange?: (line: number) => void;
	} = $props();

	const PROSE_CLASSES = 'prose prose-base-content max-w-none';

	const isMarkdown = $derived(ext === 'md' || ext === 'markdown');
	const isHtml = $derived(ext === 'html' || ext === 'htm');
	const isSvg = $derived(ext === 'svg');
	const paginated = $derived(viewMode === 'single' || viewMode === 'two');

	// ── Live-update debounce (typing in Split must not re-render per keystroke) ──
	// Captures the initial text on purpose (instant first render); the debounce
	// effect below re-syncs on every change.
	// svelte-ignore state_referenced_locally
	let debouncedSource = $state(source);
	let debounceTimer: ReturnType<typeof setTimeout> | null = null;
	$effect(() => {
		const src = source;
		if (debounceTimer) clearTimeout(debounceTimer);
		debounceTimer = setTimeout(() => (debouncedSource = src), 300);
		return () => {
			if (debounceTimer) clearTimeout(debounceTimer);
		};
	});

	const mdHtml = $derived(renderMarkdown(debouncedSource));

	// <base> so relative sub-resources in srcdoc resolve on the asset protocol.
	const baseHref = $derived.by(() => {
		if (!path) return '';
		const idx = Math.max(path.lastIndexOf('/'), path.lastIndexOf('\\'));
		const dir = idx > 0 ? path.slice(0, idx) : path;
		return fileUrlSlashed(dir) + '/';
	});
	const htmlSrcDoc = $derived(live ? injectBaseHref(debouncedSource, baseHref) : '');
	const svgSrcDoc = $derived(debouncedSource);
	let failedSvgSrc = $state<string | null>(null);
	const svgLoadFailed = $derived.by(() => {
		if (!isSvg) return false;
		if (!live) return assetSrc !== null && failedSvgSrc === assetSrc;
		if (typeof DOMParser === 'undefined') return false;
		const svg = new DOMParser().parseFromString(svgSrcDoc, 'image/svg+xml');
		return svg.documentElement.localName !== 'svg' ||
			svg.getElementsByTagNameNS('http://www.mozilla.org/newlayout/xml/parsererror.xml', 'parsererror').length > 0;
	});

	// ── Refs ──────────────────────────────────────────────────────────────────
	let mdScrollEl: HTMLDivElement | null = $state(null);
	type CodeEditorApi = { firstVisibleLine(): number; scrollToLine(line: number): void };
	let normalCodeRef: CodeEditorApi | null = $state(null);
	type DocPagesApi = {
		scrollToPage(page: number): void;
		getCurrentPage(): number;
		getPageCount(): number;
		pageOfLine(line: number): number;
		firstLineOfPage(page: number): number;
	};
	let docPagesRef: DocPagesApi | null = $state(null);

	// ── html/svg zoom wrapper size (iframe viewport = container / zoom, then scaled) ──
	let wrapW = $state(0);
	let wrapH = $state(0);
	let svgNat = $state<{ w: number; h: number } | null>(null);

	function onSvgLoad(e: Event) {
		const img = e.currentTarget as HTMLImageElement;
		svgNat = { w: img.naturalWidth || 600, h: img.naturalHeight || 600 };
	}

	// ── Position preservation across Normal ↔ Single ↔ Two ─────────────────────
	let carry: { line?: number; fraction?: number } | null = null;
	let prevMode: DocViewMode | null = null;

	function frac(el: HTMLElement | null): number {
		if (!el || el.scrollHeight <= el.clientHeight) return 0;
		return el.scrollTop / (el.scrollHeight - el.clientHeight);
	}
	function setFrac(el: HTMLElement | null, f: number) {
		if (!el || el.scrollHeight <= el.clientHeight) return;
		el.scrollTop = f * (el.scrollHeight - el.clientHeight);
	}

	// Runs BEFORE the DOM swaps: read the outgoing view's position while it still exists.
	$effect.pre(() => {
		const m = viewMode;
		void m;
		if (prevMode === null || prevMode === m) {
			prevMode = m;
			return;
		}
		if (isMarkdown) {
			carry = {
				fraction:
					prevMode === 'normal'
						? frac(mdScrollEl)
						: (docPagesRef?.getCurrentPage() ?? 0) / Math.max(1, docPagesRef?.getPageCount() ?? 1)
			};
		} else {
			carry = {
				line:
					prevMode === 'normal'
						? (normalCodeRef?.firstVisibleLine() ?? 1)
						: (docPagesRef?.firstLineOfPage(docPagesRef?.getCurrentPage() ?? 0) ?? 1)
			};
		}
		prevMode = m;
	});

	// Runs AFTER the DOM swaps: apply the carried position to the incoming view.
	$effect(() => {
		const m = viewMode;
		void m;
		if (!carry) return;
		const c = carry;
		carry = null;
		void tick().then(() => {
			if (isMarkdown) {
				if (m === 'normal') setFrac(mdScrollEl, c.fraction ?? 0);
				else if (docPagesRef)
					docPagesRef.scrollToPage(Math.round((c.fraction ?? 0) * Math.max(0, docPagesRef.getPageCount() - 1)));
			} else {
				if (m === 'normal') normalCodeRef?.scrollToLine(c.line ?? 1);
				else if (docPagesRef) docPagesRef.scrollToPage(docPagesRef.pageOfLine(c.line ?? 1));
			}
		});
	});

	// ── Public API (bind:this) — Source ↔ Preview layout switches in P3-preview ──
	export function goToLine(line: number, pageIndex?: number) {
		if (viewMode === 'normal') normalCodeRef?.scrollToLine(line);
		else if (docPagesRef) docPagesRef.scrollToPage(pageIndex ?? docPagesRef.pageOfLine(line));
	}

	export function getFirstVisibleLine(): number {
		if (viewMode === 'normal') return normalCodeRef?.firstVisibleLine() ?? 1;
		if (docPagesRef) return docPagesRef.firstLineOfPage(docPagesRef.getCurrentPage());
		return 1;
	}
</script>

<div class="h-full min-h-0 flex flex-col">
	{#if isHtml}
		<!-- Zoomed iframe: logical viewport = container/zoom, scaled back up by `zoom`
		     (page-zoom semantics — no reflow, scrollbars stay on the panel). -->
		<div class="h-full overflow-hidden bg-white" bind:clientWidth={wrapW} bind:clientHeight={wrapH}>
			<div
				class="relative"
				style="width: {Math.max(1, Math.floor(wrapW / zoom))}px; height: {Math.max(1, Math.floor(wrapH / zoom))}px; transform: scale({zoom}); transform-origin: 0 0;"
			>
				{#if live}
					<iframe title={$uiText("ui.p3.html_preview" /* HTML preview */, "HTML preview")} sandbox="" srcdoc={htmlSrcDoc} class="absolute inset-0 w-full h-full border-none bg-white"></iframe>
				{:else if assetSrc}
					<iframe title={$uiText("ui.p3.html_preview" /* HTML preview */, "HTML preview")} sandbox="" src={assetSrc} class="absolute inset-0 w-full h-full border-none bg-white"></iframe>
				{/if}
			</div>
		</div>
	{:else if isSvg}
		{#if svgLoadFailed}
			<div class="grid h-full">
				<ImagePreviewError />
			</div>
		{:else if live}
			<div class="h-full overflow-hidden bg-base-100" bind:clientWidth={wrapW} bind:clientHeight={wrapH}>
				<div
					class="relative"
					style="width: {Math.max(1, Math.floor(wrapW / zoom))}px; height: {Math.max(1, Math.floor(wrapH / zoom))}px; transform: scale({zoom}); transform-origin: 0 0;"
				>
					<iframe title={$uiText("ui.p3.svg_preview" /* SVG preview */, "SVG preview")} sandbox="" srcdoc={svgSrcDoc} class="absolute inset-0 w-full h-full border-none bg-white"></iframe>
				</div>
			</div>
		{:else if assetSrc}
			<div class="h-full overflow-auto bg-base-100">
				<div class="min-h-full flex items-center justify-center">
					<!-- svelte-ignore a11y_img_redundant_alt -->
					<img
						src={assetSrc}
						alt={$uiText("ui.p3.svg_preview" /* SVG preview */, "SVG preview")}
						class="max-w-none"
						style={svgNat ? `width: ${svgNat.w * zoom}px; height: ${svgNat.h * zoom}px;` : 'visibility: hidden;'}
						onload={onSvgLoad}
						onerror={() => failedSvgSrc = assetSrc}
					/>
				</div>
			</div>
		{/if}
	{:else if paginated}
		<DocPages
			bind:this={docPagesRef}
			{onPages}
			{onPageChange}
			source={debouncedSource}
			{ext}
			{isMarkdown}
			mode={viewMode === 'two' ? 'two' : 'single'}
			{zoom}
		/>
	{:else if isMarkdown}
		<div bind:this={mdScrollEl} class="flex-1 min-h-0 overflow-auto bg-base-100">
			<!-- Normal view zoom = font-size zoom (prose children are em-based, so the
			     whole document scales); paginated views use scale-transform zoom instead. -->
			<article class="{PROSE_CLASSES} p-6" style:font-family={fontFamily('preview')} style:font-size="{(defaultFontPx * zoom).toFixed(1)}px">{@html mdHtml}</article>
		</div>
	{:else}
		<div class="flex-1 min-h-0">
			<CodeEditor bind:this={normalCodeRef} content={debouncedSource} fileExtension={ext} readOnly={true}
				{onVisibleLineChange} fontSize={Math.round(defaultFontPx * zoom * 10) / 10} />
		</div>
	{/if}
</div>
