// 🔍 SEARCH: "sections panel model" | "cm-sections" | "PAGE_LINES"
// Page model for the P3 sections panel (sections-panel.svelte) — the PDF thumbnail-rail
// equivalent for text. ONE page = PAGE_LINES logical lines (word wrap On ⇒ one tile ≈
// one printed A4 page); .md/.markdown pages additionally break at H1/H2 headings (a
// heading always starts a fresh page, H3+ stays inside its page). Split/separate output
// granularity = whole pages. Pure text module — no Svelte imports.

/** One page = 60 logical lines (word wrap On) ≈ one printed A4 page. */
export const PAGE_LINES = 60;

export interface Section {
	/** 0-based page order (badge number = index + 1). */
	index: number;
	/** Caption: heading text when the page starts with an H1/H2 (md), else ''. */
	title: string;
	/** 1-based inclusive first line. */
	fromLine: number;
	/** 1-based inclusive last line. */
	toLine: number;
}

const MD_HEADING = /^#{1,2}\s/;
const TITLE_MAX = 60;

function clipLine(line: string): string {
	const s = line.trim();
	return s.length > TITLE_MAX ? s.slice(0, TITLE_MAX - 1) + '…' : s;
}

/** Doc lines (no trailing empty element for a final newline; '' → []). */
export function docLines(text: string): string[] {
	if (text === '') return [];
	const lines = text.split('\n');
	if (lines.length > 0 && lines[lines.length - 1] === '') lines.pop();
	return lines;
}

function mkPage(index: number, lines: string[], from0: number, to0: number): Section {
	return {
		index,
		title: MD_HEADING.test(lines[from0]) ? clipLine(lines[from0]) : '',
		fromLine: from0 + 1,
		toLine: to0 + 1
	};
}

/**
 * Paginate the doc: hard break every PAGE_LINES lines; for md/markdown a page also
 * breaks BEFORE an H1/H2 heading (the heading then captions the new page). The first
 * line of the doc opens page 1; an empty doc yields one blank page.
 */
export function parsePages(text: string, ext: string): Section[] {
	const lines = docLines(text);
	const e = ext.toLowerCase().replace(/^\.+/, '');
	const breaksAtHeadings = e === 'md' || e === 'markdown';
	const pages: Section[] = [];
	let start = 0;
	const flush = (endExclusive: number) => {
		if (endExclusive > start) pages.push(mkPage(pages.length, lines, start, endExclusive - 1));
	};
	for (let i = 1; i < lines.length; i++) {
		if (i - start >= PAGE_LINES || (breaksAtHeadings && MD_HEADING.test(lines[i]))) {
			flush(i);
			start = i;
		}
	}
	flush(lines.length);
	if (pages.length === 0) pages.push({ index: 0, title: '', fromLine: 1, toLine: 1 });
	return pages;
}

// ── Split / separate text builders ─────────────────────────────────────────────
// Whole-line slices over the original doc: blank gaps between pages travel with the
// PRECEDING file, so concatenating all outputs reproduces the source exactly.

/** Lines of a page, joined with '\n' (no trailing newline). */
export function sectionText(lines: string[], s: Section): string {
	return lines.slice(s.fromLine - 1, s.toLine).join('\n');
}

/** Split before page s → [file1, file2]; trailing '\n' guaranteed on non-empty parts. */
export function splitAtSection(lines: string[], s: Section): [string, string] {
	const cut = s.fromLine - 1;
	const before = lines.slice(0, cut).join('\n');
	const after = lines.slice(cut).join('\n');
	return [before.length ? before + '\n' : '', after.length ? after + '\n' : ''];
}

/** One file per page, in page order (blank gaps ride with the preceding page). */
export function separateSections(lines: string[], pages: Section[]): string[] {
	return pages.map((p, i) => {
		const end = i + 1 < pages.length ? pages[i + 1].fromLine - 1 : lines.length;
		const text = lines.slice(p.fromLine - 1, end).join('\n');
		return text.length ? text + '\n' : text;
	});
}

/**
 * Text for "Insert page here", fed to insertLinesAfter() which adds the separating
 * newline itself. md → a heading line (opens a fresh captioned page); anything else
 * → one full blank PAGE_LINES-line page.
 */
export function insertPageText(isMd: boolean, headingLabel: string): string {
	if (isMd) return headingLabel;
	return '\n'.repeat(PAGE_LINES);
}

// ── Page clipboard (module state — survives panel close, like pdf-v2-page-clipboard) ──
let clipText: string | null = null;

export function setSectionClipboard(text: string): void {
	clipText = text;
}

export function getSectionClipboard(): string | null {
	return clipText;
}

export function clearSectionClipboard(): void {
	clipText = null;
}
