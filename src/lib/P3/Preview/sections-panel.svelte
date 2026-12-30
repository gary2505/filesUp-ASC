<!--
FILE: src/lib/P3/Preview/sections-panel.svelte
USED BY: P3-preview.svelte (text files, Source/Split layouts)
PURPOSE: PDF thumbnail-rail equivalent for CodeMirror files (cm-sections.ts):
         visual mini-page cards (60-line pages, PAGE_LINES; md pages also break at
         H1/H2), page-number badge bottom-center, per-page checkbox + "Select all"
         header + ＋ insert, lazy-painted via IntersectionObserver (pdf-v2 rule: only
         thumbs near the viewport render content). Click → scroll editor to page
         start; right-click → ContextMenu tpl (copy/cut/paste/delete/insert/split/
         separate). Buffer edits ride the CodeEditor bridge (one undoable CM
         transaction); split/separate create NEW sibling files only.
-->
<script lang="ts">
	import { onDestroy } from 'svelte';
	import { _ } from 'svelte-i18n';
	import ContextMenu from '$lib/ui/tpl/contex-menu.svelte';
	import type { ContextMenuItem } from '$lib/ui/tpl/context-menu';
	import { llog } from '$lib/system/logging/llog';
	import SectionsSplitModal from './sections-split-modal.svelte';
	import { thumbnailNavigation } from './thumbnail-navigation';
	import type { PageSlice } from './doc-pagination';
	import {
		parsePages,
		docLines,
		sectionText,
		insertPageText,
		setSectionClipboard,
		getSectionClipboard,
		type Section
	} from './codemirror/cm-sections';

	interface Props {
		content: string;
		ext: string;
		/** Real file path ('' for untitled drafts → split/separate disabled). */
		filePath: string;
		/** False while the editor is read-only → destructive actions disabled. */
		editable: boolean;
		activeLine: number;
		pageSlices?: PageSlice[];
		pageIndex?: number;
		onGotoLine: (line: number, pageIndex: number) => void;
		onDeleteLines: (fromLine: number, toLineInclusive: number) => void;
		onInsertLines: (afterLine: number, text: string) => void;
	}

	let { content, ext, filePath, editable, activeLine, pageSlices, pageIndex, onGotoLine, onDeleteLines, onInsertLines }: Props = $props();

	const isMd = $derived(['md', 'markdown'].includes(ext.toLowerCase().replace(/^\.+/, '')));
	const lines = $derived(docLines(content));
	const pages = $derived(pageSlices?.length ? pageSlices.map((page, index) => ({
		index, title: '', fromLine: page.start + 1, toLine: page.start + Math.max(1, page.count)
	})) : parsePages(content, ext));

	let selected = $state<Set<number>>(new Set());
	// Page highlighted by a click; cleared on any caret move / doc edit (see $effect)
	// so the caret-derived highlight wins once the user navigates in the editor.
	let activeOverride = $state<number | null>(null);

	const allSelected = $derived(pages.length > 0 && pages.every((p) => selected.has(p.index)));
	const activeIndex = $derived.by(() => {
		if (pageSlices?.length) return pageIndex ?? 0;
		if (activeOverride !== null) return activeOverride;
		return pages.findIndex((p) => activeLine >= p.fromLine && activeLine <= p.toLine);
	});
	// Clear stale selections when pagination changes, including after text edits.
	$effect(() => {
		void content;
		void pageSlices;
		selected = new Set<number>();
	});
	$effect(() => {
		void content;
		void activeLine;
		activeOverride = null;
	});

	// ── Lazy thumb painting (pdf-v2-thumbnails rule) ─────────────────────────────
	// Only thumbs near the viewport render their mini-page content; the rest are empty
	// cards. IntersectionObserver accounts for the scroller's clipping, so root=null works.
	let visiblePages = $state<Set<number>>(new Set());
	const thumbIndexByNode = new Map<Element, number>();
	const thumbObserver = typeof IntersectionObserver !== 'undefined'
		? new IntersectionObserver(
			(entries) => {
				const next = new Set(visiblePages);
				for (const entry of entries) {
					const idx = thumbIndexByNode.get(entry.target);
					if (idx === undefined) continue;
					if (entry.isIntersecting) next.add(idx);
					else next.delete(idx);
				}
				visiblePages = next;
			},
			{ rootMargin: '200px 0px' }
		)
		: null;
	onDestroy(() => thumbObserver?.disconnect());

	function trackThumb(node: HTMLElement, index: number) {
		thumbIndexByNode.set(node, index);
		thumbObserver?.observe(node);
		return {
			destroy() {
				thumbObserver?.unobserve(node);
				thumbIndexByNode.delete(node);
			}
		};
	}

	/** Lines of a page for the mini render (≤ PAGE_LINES by construction). */
	function pageLines(p: Section): string[] {
		return lines.slice(p.fromLine - 1, p.toLine);
	}

	function toggleTile(p: Section): void {
		const next = new Set(selected);
		if (next.has(p.index)) next.delete(p.index);
		else next.add(p.index);
		selected = next;
	}

	function toggleAll(): void {
		selected = allSelected ? new Set<number>() : new Set(pages.map((p) => p.index));
	}

	function clickTile(p: Section): void {
		activeOverride = p.index;
		onGotoLine(p.fromLine, p.index);
	}

	function insertAfter(p: Section): void {
		onInsertLines(p.toLine, insertPageText(isMd, $_('cmsec.menu.newSection')));
		llog('SEC', 'INSERT', filePath, `after page ${p.index + 1}`);
	}

	// Header ＋: new page after the active page (last page when none is active).
	function headerInsert(): void {
		const p = pages[activeIndex >= 0 ? activeIndex : pages.length - 1];
		if (p) insertAfter(p);
	}

	// Right-click page → context menu. Targets = the checkbox selection when the
	// right-clicked page is part of it, else the page alone (pdf-v2 thumb menu rule).
	function targetsFor(p: Section): number[] {
		return selected.size > 0 && selected.has(p.index) ? [...selected].sort((a, b) => a - b) : [p.index];
	}

	let menuOpen = $state(false);
	let menuPoint = $state<{ x: number; y: number } | null>(null);
	let menuAnchor = $state<HTMLElement | null>(null);
	let menuPage = $state<Section | null>(null);
	let menuItems = $state<ContextMenuItem[]>([]);
	// Open split/separate modal: { mode: 'split', index } | { mode: 'separate' } | null
	let splitState = $state<{ mode: 'split'; index: number } | { mode: 'separate' } | null>(null);

	function openMenu(p: Section, e: MouseEvent): void {
		e.preventDefault();
		const el = e.currentTarget as HTMLElement;
		el.focus();
		menuAnchor = el;
		menuPoint = { x: e.clientX, y: e.clientY };
		menuPage = p;
		const hasClip = getSectionClipboard() !== null;
		menuItems = [
			{ id: 'copy', label: $_('cmsec.menu.copy') },
			{ id: 'cut', label: $_('cmsec.menu.cut'), disabled: !editable },
			{ id: 'paste-before', label: $_('cmsec.menu.pasteBefore'), disabled: !hasClip || !editable, separatorBefore: true },
			{ id: 'paste-after', label: $_('cmsec.menu.pasteAfter'), disabled: !hasClip || !editable },
			{ id: 'delete', label: $_('cmsec.menu.delete'), danger: true, disabled: !editable, separatorBefore: true },
			{ id: 'insert-here', label: $_('cmsec.menu.insertHere'), disabled: !editable, separatorBefore: true },
			// Split before the FIRST page would create an empty part 1 → disabled there.
			{ id: 'split-before', label: $_('cmsec.menu.splitBefore'), disabled: !filePath || p.index === 0, separatorBefore: true },
			{ id: 'separate-all', label: $_('cmsec.menu.separateAll'), disabled: !filePath }
		];
		menuOpen = true;
	}

	function copyText(targets: number[]): string {
		return targets.map((i) => sectionText(lines, pages[i])).join('\n');
	}

	function deletePages(targets: number[]): void {
		// Bottom-up: deleting later ranges first keeps earlier line numbers valid.
		for (const i of [...targets].sort((a, b) => b - a)) {
			const p = pages[i];
			if (p) onDeleteLines(p.fromLine, p.toLine);
		}
		selected = new Set<number>();
		llog('SEC', 'DELETE', filePath, `pages=${targets.join(',')}`);
	}

	function handleAction(id: string): void {
		const p = menuPage;
		if (!p) return;
		const targets = targetsFor(p);
		switch (id) {
			case 'copy':
				setSectionClipboard(copyText(targets));
				llog('SEC', 'COPY', filePath, `pages=${targets.join(',')}`);
				break;
			case 'cut':
				setSectionClipboard(copyText(targets));
				deletePages(targets);
				break;
			case 'paste-before': {
				const clip = getSectionClipboard();
				if (clip !== null && clip !== '') onInsertLines(p.fromLine - 1, clip);
				break;
			}
			case 'paste-after': {
				const clip = getSectionClipboard();
				if (clip !== null && clip !== '') onInsertLines(p.toLine, clip);
				break;
			}
			case 'delete':
				deletePages(targets);
				break;
			case 'insert-here':
				insertAfter(p);
				break;
			case 'split-before':
				splitState = { mode: 'split', index: p.index };
				break;
			case 'separate-all':
				splitState = { mode: 'separate' };
				break;
		}
	}
</script>

<!-- 🔍 SEARCH: "sections panel layout" - fixed 190px rail left of the CodeEditor, dark
     rail + white mini-page cards (pdf-v2 thumbnail look); root carries the one font
     size (text-sm), elements inherit; explicit px only on glyph-sized thumb text and
     the badge per the font-size rule -->
<aside class="w-[190px] shrink-0 h-full min-h-0 flex flex-col border-r border-base-300 bg-base-200 text-sm" data-sections-panel>
	<!-- Header: [☐ Select all] … [＋] (pdf-v2 rail header pattern) -->
	<div class="flex items-center gap-1.5 px-2.5 py-1.5 border-b border-base-300 shrink-0">
		<!-- Search label: Select all sections | Deselect all sections (tooltip + aria-label) -->
		<input
			id="cmsec-selall"
			type="checkbox"
			class="checkbox checkbox-xs rounded-none"
			checked={allSelected}
			title={$_(allSelected ? 'cmsec.panel.deselectAll' : 'cmsec.panel.selectAll')}
			aria-label={$_(allSelected ? 'cmsec.panel.deselectAll' : 'cmsec.panel.selectAll')}
			onchange={toggleAll}
		/>
		<label for="cmsec-selall" class="cursor-pointer truncate">{$_('cmsec.panel.selectAll')}</label>
		<!-- Search label: Insert new page (tooltip) | Insert new page (aria-label) -->
		<button
			class="btn btn-ghost btn-xs btn-square ml-auto px-1"
			title={$_('cmsec.panel.insertPage')}
			aria-label={$_('cmsec.panel.insertPage')}
			onclick={headerInsert}
		>
			<svg class="w-3.5 h-3.5" fill="none" viewBox="0 0 16 16" stroke="currentColor">
				<path stroke-linecap="round" stroke-linejoin="round" stroke-width="2" d="M8 3v10m-5-5h10"/>
			</svg>
		</button>
	</div>

	<div class="flex-1 min-h-0 overflow-y-auto py-1">
		{#each pages as p (p.index)}
			<div class="px-2.5 pt-1 pb-1.5 flex items-start gap-1.5" use:trackThumb={p.index}>
				<input
					type="checkbox"
					class="checkbox checkbox-xs rounded-none mt-1 shrink-0"
					checked={selected.has(p.index)}
					onchange={() => toggleTile(p)}
					aria-label={p.title || $_('cmsec.page', { values: { n: p.index + 1 } })}
				/>
				<!-- svelte-ignore a11y_click_events_have_key_events -->
				<div
					role="button"
					tabindex="0"
					data-page-thumbnail
					aria-current={p.index === activeIndex ? 'page' : undefined}
					use:thumbnailNavigation={p.index === activeIndex}
					class="group relative flex-1 min-w-0 cursor-pointer focus:outline-none"
					onclick={() => clickTile(p)}
					onkeydown={(e) => { if (e.key === 'Enter') clickTile(p); }}
					oncontextmenu={(e) => openMenu(p, e)}
				>
					<!-- Mini A4 card: aspect 794×1123 (doc-pagination PAGE_W/PAGE_H); active =
					     cyan ring (pdf-v2 active-thumb look). Content paints only when visible. -->
					<div
						class="relative mx-auto w-full max-w-[124px] rounded-sm bg-white text-black shadow-md {p.index === activeIndex ? 'ring-4 ring-cyan-400' : ''}"
						style="aspect-ratio: 794 / 1123;"
					>
						<div class="absolute inset-1 flex flex-col overflow-hidden">
							{#if visiblePages.has(p.index)}
								{#each pageLines(p) as ln, i (i)}
									<div class="flex-1 min-h-0 whitespace-pre overflow-hidden" style="font-size: 3px; line-height: 1;">{ln}</div>
								{/each}
							{/if}
						</div>
						<!-- Page-number badge (pdf-v2 thumb badge look) -->
						<div class="absolute bottom-2 left-1/2 -translate-x-1/2 flex items-center justify-center min-w-6 h-5 px-1 rounded-full text-white text-xs font-bold leading-none {p.index === activeIndex ? 'bg-cyan-400' : 'bg-neutral'}">
							{p.index + 1}
						</div>
					</div>
				</div>
			</div>
		{/each}
	</div>

	<ContextMenu
		id="cmsec-menu"
		bind:open={menuOpen}
		anchorEl={menuAnchor}
		point={menuPoint}
		title={$_('cmsec.panel.title')}
		closeLabel={$_('common.close')}
		quickLabel={$_('cmsec.panel.title')}
		items={menuItems}
		onAction={handleAction}
	/>
</aside>

{#if splitState}
	<SectionsSplitModal
		mode={splitState.mode}
		splitIndex={splitState.mode === 'split' ? splitState.index : 0}
		{filePath}
		{content}
		pages={pages}
		onclose={() => (splitState = null)}
	/>
{/if}
