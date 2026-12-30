// src/lib/compare-v1/utils.ts
// Pure helpers of the file comparison: text ↔ lines, path parts, saved preferences and the
// alignment of two files into rows of equal length. No runes, no Tauri imports, so vitest
// can exercise it directly.

import type { CopiedLines, DiffHunk, DiffOptions, InlineChange, Side } from './types';

export const DEFAULT_OPTIONS: DiffOptions = {
	ignoreWhitespace: 'none',
	ignoreLineEndings: true,
	ignoreCase: false,
	ignoreEmptyLines: false,
	maxFileBytes: 2 * 1024 * 1024
};

/** Lines shown on each side of a collapsed block. */
const CONTEXT_ROWS = 3;
/** The shortest unchanged block that "Changes only" collapses. */
const MIN_COLLAPSE = 4;

const STORAGE_KEY = 'filesup.fileCompare.prefs';

export interface ComparePrefs {
	options: DiffOptions;
	changesOnly: boolean;
	legendExpanded: boolean;
	keepChangesVisible: boolean;
}

/** Lines of `text`, split on `\n` only. A text ending in `\n` has no extra empty last
 *  line; an empty text is one empty line. The engine splits the same way (utils.rs). */
export function splitLines(text: string): string[] {
	const lines = text.split('\n');
	if (text.endsWith('\n')) lines.pop();
	return lines;
}

export function joinLines(lines: readonly string[], finalNewline: boolean): string {
	return lines.join('\n') + (finalNewline ? '\n' : '');
}

/** LF-normalized text, the form CodeMirror and `dirtyFiles` work with. */
export function toLf(text: string): string {
	return text.replace(/\r\n/g, '\n');
}

/** The text as it goes to disk: the file's line ending instead of LF. */
export function toDisk(text: string, lineEnding: string): string {
	return lineEnding === '\r\n' ? text.replace(/\n/g, '\r\n') : text;
}

export function fileNameOf(path: string): string {
	return path.split(/[\\/]/).pop() || path;
}

export function parentOf(path: string): string {
	const cut = Math.max(path.lastIndexOf('\\'), path.lastIndexOf('/'));
	return cut > 0 ? path.slice(0, cut) : '';
}

/** Lower-cased extension without the dot; '' for a file without one ("README", ".gitignore"). */
export function extensionOf(path: string): string {
	const name = fileNameOf(path);
	const cut = name.lastIndexOf('.');
	return cut > 0 ? name.slice(cut + 1).toLowerCase() : '';
}

export function officeCompareFormat(path: string): 'docx' | 'odt' | null {
	const format = extensionOf(path);
	return format === 'docx' || format === 'odt' ? format : null;
}

export const documentCompareExtensions: readonly string[] = ['odt', 'docx', 'pdf'];

export function isDocumentComparePath(path: string): boolean {
	return documentCompareExtensions.includes(extensionOf(path));
}

export function samePath(a: string, b: string): boolean {
	const norm = (p: string) => p.replace(/\//g, '\\').replace(/\\+$/, '').toLowerCase();
	return norm(a) === norm(b);
}

export function activeFilterCount(options: DiffOptions): number {
	return (
		(options.ignoreWhitespace !== 'none' ? 1 : 0) +
		(options.ignoreLineEndings ? 1 : 0) +
		(options.ignoreCase ? 1 : 0) +
		(options.ignoreEmptyLines ? 1 : 0)
	);
}

export function loadPrefs(): ComparePrefs {
	const defaults = { options: { ...DEFAULT_OPTIONS }, changesOnly: true, legendExpanded: true, keepChangesVisible: true };
	try {
		const raw = localStorage.getItem(STORAGE_KEY);
		if (!raw) return defaults;
		const saved = JSON.parse(raw) as Partial<ComparePrefs>;
		return {
			options: { ...defaults.options, ...saved.options },
			changesOnly: typeof saved.changesOnly === 'boolean' ? saved.changesOnly : defaults.changesOnly,
			keepChangesVisible: typeof saved.keepChangesVisible === 'boolean' ? saved.keepChangesVisible : true,
			legendExpanded:
				typeof saved.legendExpanded === 'boolean' ? saved.legendExpanded : defaults.legendExpanded
		};
	} catch {
		return defaults;
	}
}

export function savePrefs(prefs: ComparePrefs): void {
	try {
		localStorage.setItem(STORAGE_KEY, JSON.stringify(prefs));
	} catch {
		// Storage can be unavailable (private mode, quota): the defaults apply next time.
	}
}

/** The same hunk seen from the other side. */
export function swapHunk(hunk: DiffHunk): DiffHunk {
	const swapRange = (range: InlineChange['left']): InlineChange['right'] =>
		range ? { start: range.start, end: range.end } : null;
	const kind = hunk.kind === 'insert' ? 'delete' : hunk.kind === 'delete' ? 'insert' : 'change';
	return {
		leftStart: hunk.rightStart,
		leftEnd: hunk.rightEnd,
		rightStart: hunk.leftStart,
		rightEnd: hunk.leftEnd,
		kind,
		changes: hunk.changes.map((change) => ({
			row: change.row,
			left: swapRange(change.right),
			right: swapRange(change.left)
		}))
	};
}

export type RowKind = 'same' | 'add' | 'del' | 'chg' | 'gap' | 'collapsed';

export interface CollapsedBlock {
	/** Stable on both files: the number of the difference the block sits before. */
	id: number;
	/** Display row of the marker line. */
	row: number;
	/** First real line that is hidden and how many follow it. */
	from: number;
	count: number;
}

/**
 * How one file is laid out in rows so that both files share every row: a line missing on
 * this side leaves a `gap` row under the other side's added line. Both layouts of one diff
 * have the same number of rows, which is what lets the two panes scroll together.
 */
export interface SideLayout {
	/** Text of every row; a gap or collapsed row is empty. */
	lines: string[];
	/** Real line of every row, -1 for a gap or collapsed row. */
	origin: number[];
	kinds: RowKind[];
	/** Hunk of every row, -1 outside the hunks. */
	hunkOf: number[];
	/** Display row of every real line; a hidden line points at its block's marker row. */
	rowOf: number[];
	/** First row of every hunk. */
	hunkRow: number[];
	collapsed: CollapsedBlock[];
}

export function buildLayout(
	hunks: readonly DiffHunk[],
	content: readonly string[],
	side: Side,
	changesOnly: boolean,
	expanded: ReadonlySet<number>,
	visible?: Record<Side, CopiedLines[]>
): SideLayout {
	const lines: string[] = [];
	const origin: number[] = [];
	const kinds: RowKind[] = [];
	const hunkOf: number[] = [];
	const rowOf: number[] = new Array(content.length).fill(-1);
	const hunkRow: number[] = [];
	const collapsed: CollapsedBlock[] = [];
	let cursor = 0;

	const emit = (text: string, real: number, kind: RowKind, hunk: number): void => {
		if (real >= 0) rowOf[real] = lines.length;
		lines.push(text);
		origin.push(real);
		kinds.push(kind);
		hunkOf.push(hunk);
	};

	// The unchanged lines from `cursor` on, collapsed in the middle when they are long.
	const emitSame = (count: number, id: number): void => {
		const start = cursor;
		const hide = count - CONTEXT_ROWS * 2;
		const emitLines = (from: number, to: number): void => {
			for (let k = from; k < to; k += 1) emit(content[start + k] ?? '', start + k, 'same', -1);
		};
		const emitCollapsed = (from: number, to: number): void => {
			if (to - from < MIN_COLLAPSE) {
				emitLines(from, to);
				return;
			}
			const row = lines.length;
			collapsed.push({ id, row, from: start + from, count: to - from });
			emit('', -1, 'collapsed', -1);
			rowOf.fill(row, start + from, start + to);
		};
		if (changesOnly && hide >= MIN_COLLAPSE && !expanded.has(id)) {
			let from = CONTEXT_ROWS;
			const end = count - CONTEXT_ROWS;
			emitLines(0, from);
			if (visible) {
				// Reveal the same aligned rows in both panes, even if only one side needs them.
				const previous = hunks[id - 1];
				const reveal = (['left', 'right'] as const).flatMap((pane) => {
					const offset = (pane === 'left' ? previous?.leftEnd : previous?.rightEnd) ?? 0;
					return visible[pane].map((span) => ({
						from: Math.max(CONTEXT_ROWS, span.from - offset),
						to: Math.min(end, Math.max(span.to, span.from + 1) - offset)
					})).filter((span) => span.from < span.to);
				}).sort((a, b) => a.from - b.from);
				for (const span of reveal) {
					emitCollapsed(from, span.from);
					emitLines(Math.max(from, span.from), span.to);
					from = Math.max(from, span.to);
				}
			}
			emitCollapsed(from, end);
			emitLines(end, count);
		} else {
			emitLines(0, count);
		}
		cursor = start + count;
	};

	hunks.forEach((hunk, index) => {
		const start = side === 'left' ? hunk.leftStart : hunk.rightStart;
		const end = side === 'left' ? hunk.leftEnd : hunk.rightEnd;
		emitSame(Math.max(0, start - cursor), index);

		const leftLen = hunk.leftEnd - hunk.leftStart;
		const rightLen = hunk.rightEnd - hunk.rightStart;
		const mine = side === 'left' ? leftLen : rightLen;
		const kind: RowKind | null =
			hunk.kind === 'change'
				? 'chg'
				: hunk.kind === 'insert'
					? side === 'right'
						? 'add'
						: null
					: side === 'left'
						? 'del'
						: null;
		const rows = Math.max(leftLen, rightLen);
		// Both panes share the row, so a hunk has a first row even on the side that only gaps.
		if (rows > 0) hunkRow[index] = lines.length;
		for (let k = 0; k < rows; k += 1) {
			const inside = k < mine && kind !== null;
			emit(
				inside ? (content[start + k] ?? '') : '',
				inside ? start + k : -1,
				inside ? (kind as RowKind) : 'gap',
				index
			);
		}
		cursor = Math.max(cursor, end);
	});
	emitSame(Math.max(0, content.length - cursor), hunks.length);

	return { lines, origin, kinds, hunkOf, rowOf, hunkRow, collapsed };
}
