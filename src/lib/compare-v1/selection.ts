import { Text } from '@codemirror/state';
import type { CopiedLines, DiffHunk, Side } from './types';
import type { SideLayout } from './utils';

interface Point {
	row: number;
	column: number;
}

interface SelectionRange {
	from: Point;
	to: Point;
}

type TextSelection = { side: Side; layout: SideLayout; ranges: SelectionRange[] };

export type CompareSelection = TextSelection | { side: Side; layout: SideLayout; hunk: number };

/** Converts displayed positions to ranges that contain visible file text. */
export function visibleTextRanges(layout: SideLayout, from: Point, to: Point): SelectionRange[] {
	const ranges: SelectionRange[] = [];
	// A collapsed marker separates the visible ranges on either side of it.
	for (let row = from.row; row <= to.row;) {
		if (layout.origin[row] < 0) {
			row += 1;
			continue;
		}
		const first = row;
		let last = row;
		while (++row <= to.row && layout.kinds[row] !== 'collapsed') {
			if (layout.origin[row] >= 0) last = row;
		}
		const start = { row: first, column: first === from.row ? from.column : 0 };
		const end = { row: last, column: last === to.row ? to.column : layout.lines[last].length };
		if (first < last || start.column < end.column) ranges.push({ from: start, to: end });
	}
	return ranges;
}

function targetColumn(
	column: number,
	targetLine: string,
	hunk: DiffHunk | undefined,
	rowInHunk: number,
	side: Side,
	isStart: boolean
): number {
	if (!isStart && column === 0) return 0;
	let offset = 0;
	const targetSide = side === 'left' ? 'right' : 'left';
	for (const change of hunk?.changes ?? []) {
		if (change.row !== rowInHunk) continue;
		const from = change[side];
		const to = change[targetSide];
		if (!from || !to || column < from.start) break;
		if (from.start === from.end && column === from.start) {
			return isStart ? to.end : to.start;
		}
		if (column < from.end) {
			const fraction = (column - from.start) / (from.end - from.start);
			offset = to.start + Math.round(fraction * (to.end - to.start)) - column;
			break;
		}
		offset = to.end - from.end;
	}
	const mapped = Math.min(targetLine.length, Math.max(0, column + offset));
	// A proportional match inside a changed word can land between UTF-16 surrogates.
	const code = targetLine.charCodeAt(mapped);
	const previous = targetLine.charCodeAt(mapped - 1);
	return code >= 0xdc00 && code <= 0xdfff && previous >= 0xd800 && previous <= 0xdbff
		? mapped - 1
		: mapped;
}

function linesAtOffsets(doc: Text, from: number, to: number): CopiedLines {
	const first = doc.lineAt(from).number - 1;
	return { from: first, to: from === to ? first : doc.lineAt(to - 1).number };
}

/** Applies visible selected text to the aligned range in the opposite file. */
export function copyTextSelection(
	selection: TextSelection,
	sourceContent: string,
	targetContent: string,
	hunks: readonly DiffHunk[]
): { content: string; sourceRanges: CopiedLines[]; targetRanges: CopiedLines[]; restoreRanges: CopiedLines[] } {
	const { ranges, side, layout } = selection;
	const source = Text.of(sourceContent.split('\n'));
	const target = Text.of(targetContent.split('\n'));
	const finalNewline = targetContent.endsWith('\n');
	const targetLineCount = target.lines - Number(finalNewline);
	const targetStart = (hunk: DiffHunk) => side === 'left' ? hunk.rightStart : hunk.leftStart;
	const targetEnd = (hunk: DiffHunk) => side === 'left' ? hunk.rightEnd : hunk.leftEnd;

	const targetPoint = (point: Point, isStart: boolean) => {
		const { row, column } = point;
		const hunkIndex = layout.hunkOf[row];
		const hunk = hunks[hunkIndex];
		const rowInHunk = row - layout.hunkRow[hunkIndex];
		let real: number;
		let limit: number;
		if (hunk) {
			real = targetStart(hunk) + rowInHunk;
			limit = targetEnd(hunk);
		} else {
			const next = layout.hunkRow.findIndex((start) => start > row);
			const previous = hunks[(next < 0 ? hunks.length : next) - 1];
			const sourceStart = previous ? (side === 'left' ? previous.leftEnd : previous.rightEnd) : 0;
			real = (previous ? targetEnd(previous) : 0) + layout.origin[row] - sourceStart;
			limit = next < 0 ? targetLineCount : targetStart(hunks[next]);
		}
		if (real >= limit) {
			return { offset: limit < target.lines ? target.line(limit + 1).from : target.length, missing: true };
		}
		const line = target.line(real + 1);
		const mapped = targetColumn(column, line.text, hunk, rowInHunk, side, isStart);
		return { offset: line.from + mapped, missing: false };
	};

	const parts: string[] = [];
	const sourceRanges: CopiedLines[] = [];
	const insertions: { from: number; to: number; removedRows: number; previous: CopiedLines }[] = [];
	let copiedThrough = 0;
	let delta = 0;
	for (const { from, to } of ranges) {
		const sourceFrom = source.line(layout.origin[from.row] + 1).from + from.column;
		const sourceTo = source.line(layout.origin[to.row] + 1).from + to.column;
		const mappedStart = targetPoint(from, true);
		const mappedEnd = targetPoint(to, false);
		const targetFrom = Math.max(copiedThrough, mappedStart.offset);
		const targetTo = Math.max(targetFrom, mappedEnd.offset);
		let text = source.sliceString(sourceFrom, sourceTo);
		const startsNewLine = mappedStart.missing && targetFrom === target.length &&
			targetFrom > 0 && !finalNewline && copiedThrough < target.length;
		if (startsNewLine) text = '\n' + text;
		if (mappedEnd.missing && (targetTo < target.length || finalNewline) && !text.endsWith('\n')) {
			text += '\n';
		}
		if (target.sliceString(targetFrom, targetTo) !== text) {
			const sourceRow = layout.origin[from.row];
			sourceRanges.push({ from: sourceRow, to: Math.max(sourceRow + 1, layout.origin[to.row] + Number(to.column > 0)) });
			insertions.push({
				from: targetFrom + delta + Number(startsNewLine),
				to: targetFrom + delta + text.length,
				removedRows: target.lineAt(targetTo).number - target.lineAt(targetFrom).number,
				previous: linesAtOffsets(target, targetFrom, targetTo)
			});
		}
		parts.push(target.sliceString(copiedThrough, targetFrom), text);
		delta += text.length - (targetTo - targetFrom);
		copiedThrough = targetTo;
	}
	parts.push(target.sliceString(copiedThrough));
	const content = parts.join('');
	const output = Text.of(content.split('\n'));
	const restoreRanges: CopiedLines[] = [];
	const targetRanges = insertions.map(({ from, to, removedRows, previous }) => {
		const range = linesAtOffsets(output, from, to);
		const addedRows = output.lineAt(to).number - range.from - 1;
		restoreRanges.push({ ...previous, removedAfter: addedRows > removedRows });
		return { ...range, removedAfter: removedRows > addedRows };
	});
	return { content, sourceRanges, targetRanges, restoreRanges };
}
