// 🔍 SEARCH: "page geometry" - document view pagination math (doc-pages.svelte).
// Fixed A4 @ 96dpi sheets; pagination runs at 100% and is zoom-invariant (page zoom is
// a CSS transform, see doc-pages.svelte). Letter/panel-adaptive sizes would start here.
//
// Blocks = logical code lines (wrapped heights measured via the lean CM ruler) or
// top-level markdown elements (measured in the hidden prose measurer).

/** A4 portrait at 96 dpi. */
export const PAGE_W = 794;
export const PAGE_H = 1123;
/** Page padding on every side (content column inset). */
export const PAGE_MARGIN = 48;
/** Text column width — the measurement width for both code and markdown. */
export const CONTENT_W = PAGE_W - PAGE_MARGIN * 2; // 698
/** Text column height — the pagination budget per page. */
export const CONTENT_H = PAGE_H - PAGE_MARGIN * 2; // 1027
/** Vertical gap between page rows / horizontal gap in a Two-Pages spread. */
export const PAGE_GAP = 24;

export interface PageSlice {
	/** 0-based index of the first block (code line / md element) on the page. */
	start: number;
	count: number;
	/** Natural page height in px (standard PAGE_H; grows for a single oversized block). */
	height: number;
}

function pageHeight(contentUsed: number): number {
	return Math.max(PAGE_H, contentUsed + PAGE_MARGIN * 2);
}

/**
 * Greedy keep-together pagination: blocks are never split across pages. A block taller
 * than the content column gets its own grown page (like an oversized attachment sheet)
 * instead of being clipped. Empty input yields one blank page.
 */
export function paginateByBlockHeights(heights: number[], contentH: number): PageSlice[] {
	const pages: PageSlice[] = [];
	if (heights.length === 0) return [{ start: 0, count: 0, height: PAGE_H }];
	let start = 0;
	let used = 0;
	const flush = (endExclusive: number) => {
		if (endExclusive > start) pages.push({ start, count: endExclusive - start, height: pageHeight(used) });
	};
	for (let i = 0; i < heights.length; i++) {
		const h = Math.max(1, heights[i]);
		if (used > 0 && used + h > contentH) {
			flush(i);
			start = i;
			used = 0;
		}
		if (h > contentH) {
			pages.push({ start: i, count: 1, height: pageHeight(h) });
			start = i + 1;
			used = 0;
			continue;
		}
		used += h;
	}
	flush(heights.length);
	if (pages.length === 0) pages.push({ start: 0, count: 0, height: PAGE_H });
	return pages;
}

/** Page index containing a 0-based block index (out-of-range → last page). Linear scan — page maps are small and this runs only on view switches. */
export function pageOfIndex(pages: PageSlice[], index: number): number {
	for (let i = 0; i < pages.length; i++) {
		const p = pages[i];
		if (index >= p.start && index < p.start + p.count) return i;
	}
	return Math.max(0, pages.length - 1);
}
