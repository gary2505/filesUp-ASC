// src/lib/compare-v1/utils.test.ts
import { describe, expect, it, vi } from 'vitest';
import type { DiffHunk } from './types';
import {
	DEFAULT_OPTIONS,
	activeFilterCount,
	buildLayout,
	extensionOf,
	fileNameOf,
	joinLines,
	loadPrefs,
	parentOf,
	samePath,
	savePrefs,
	splitLines,
	swapHunk,
	toDisk,
	toLf
} from './utils';

const NONE: ReadonlySet<number> = new Set();

describe('compare preferences', () => {
	it('expands the legend by default and restores a saved collapse', () => {
		let saved: string | null = null;
		vi.stubGlobal('localStorage', {
			getItem: () => saved,
			setItem: (_key: string, value: string) => { saved = value; }
		});
		try {
			expect(loadPrefs().legendExpanded).toBe(true);
			saved = JSON.stringify({ changesOnly: false });
			const legacyPrefs = loadPrefs();
			expect(legacyPrefs).toEqual({ options: DEFAULT_OPTIONS, changesOnly: false, legendExpanded: true, keepChangesVisible: true });
			savePrefs({ ...legacyPrefs, legendExpanded: false, keepChangesVisible: false });
			expect(loadPrefs()).toEqual({ ...legacyPrefs, legendExpanded: false, keepChangesVisible: false });
		} finally {
			vi.unstubAllGlobals();
		}
	});
});

/** A hunk with only its ranges; the layout does not look at the inline changes. */
function hunk(kind: DiffHunk['kind'], left: [number, number], right: [number, number]): DiffHunk {
	return {
		kind,
		leftStart: left[0],
		leftEnd: left[1],
		rightStart: right[0],
		rightEnd: right[1],
		changes: []
	};
}

describe('text helpers', () => {
	it('splits on LF only: a final newline adds no line, an empty text is one empty line', () => {
		expect(splitLines('')).toEqual(['']);
		expect(splitLines('a\nb')).toEqual(['a', 'b']);
		expect(splitLines('a\nb\n')).toEqual(['a', 'b']);
		expect(splitLines('a\n\nb')).toEqual(['a', '', 'b']);
	});

	it('round-trips the lines and the final newline', () => {
		expect(joinLines(['a', 'b'], true)).toBe('a\nb\n');
		expect(joinLines(['a'], false)).toBe('a');
	});

	it('normalizes CRLF for the editor and puts it back for the disk', () => {
		expect(toLf('a\r\nb\r\n')).toBe('a\nb\n');
		expect(toDisk('a\nb\n', '\r\n')).toBe('a\r\nb\r\n');
		expect(toDisk('a\nb', '\n')).toBe('a\nb');
	});
});

describe('path helpers', () => {
	it('takes the extension case-insensitively and knows files without one', () => {
		expect(extensionOf('C:\\work\\Notes.TXT')).toBe('txt');
		expect(extensionOf('/work/notes.ts')).toBe('ts');
		expect(extensionOf('C:\\work\\README')).toBe('');
		expect(extensionOf('C:\\work\\.gitignore')).toBe('');
		expect(extensionOf('C:\\dir.v2\\file')).toBe('');
	});

	it('splits the name from the folder', () => {
		expect(fileNameOf('C:\\work\\a.txt')).toBe('a.txt');
		expect(parentOf('C:\\work\\a.txt')).toBe('C:\\work');
		expect(parentOf('a.txt')).toBe('');
	});

	it('compares paths without regard to case, slashes or a final slash', () => {
		expect(samePath('C:\\work\\a.txt', 'c:/work/a.txt')).toBe(true);
		expect(samePath('C:\\work', 'c:/work/')).toBe(true);
		expect(samePath('C:\\work\\a.txt', 'C:\\work\\b.txt')).toBe(false);
	});
});

describe('activeFilterCount', () => {
	it('counts the options that make the comparison less strict', () => {
		// Line endings are ignored by default, so they count as one active filter.
		expect(activeFilterCount(DEFAULT_OPTIONS)).toBe(1);
		expect(activeFilterCount({ ...DEFAULT_OPTIONS, ignoreLineEndings: false })).toBe(0);
		expect(
			activeFilterCount({
				...DEFAULT_OPTIONS,
				ignoreWhitespace: 'all',
				ignoreCase: true,
				ignoreEmptyLines: true
			})
		).toBe(4);
	});
});

describe('swapHunk', () => {
	it('sees an insertion as a deletion and swaps the ranges', () => {
		const swapped = swapHunk(hunk('insert', [1, 1], [1, 3]));
		expect(swapped.kind).toBe('delete');
		expect([swapped.leftStart, swapped.leftEnd, swapped.rightStart, swapped.rightEnd]).toEqual([
			1, 3, 1, 1
		]);
	});

	it('swaps the word ranges of a changed block and comes back when swapped twice', () => {
		const changed: DiffHunk = {
			kind: 'change',
			leftStart: 0,
			leftEnd: 1,
			rightStart: 0,
			rightEnd: 1,
			changes: [{ row: 0, left: { start: 0, end: 3 }, right: null }]
		};
		const swapped = swapHunk(changed);
		expect(swapped.changes).toEqual([{ row: 0, left: null, right: { start: 0, end: 3 } }]);
		expect(swapHunk(swapped)).toEqual(changed);
	});
});

describe('buildLayout: both files share the same rows', () => {
	const left = ['a', 'b', 'c'];
	const right = ['a', 'x', 'b', 'c'];
	const inserted = [hunk('insert', [1, 1], [1, 2])];

	it('leaves a gap under a line the other file does not have', () => {
		const l = buildLayout(inserted, left, 'left', false, NONE);
		const r = buildLayout(inserted, right, 'right', false, NONE);
		expect(l.lines).toEqual(['a', '', 'b', 'c']);
		expect(l.kinds).toEqual(['same', 'gap', 'same', 'same']);
		expect(l.origin).toEqual([0, -1, 1, 2]);
		expect(l.rowOf).toEqual([0, 2, 3]);
		expect(l.hunkOf).toEqual([-1, 0, -1, -1]);
		expect(r.lines).toEqual(['a', 'x', 'b', 'c']);
		expect(r.kinds).toEqual(['same', 'add', 'same', 'same']);
		expect(r.hunkRow).toEqual([1]);
		expect(l.hunkRow).toEqual(r.hunkRow);
		expect(l.lines).toHaveLength(r.lines.length);
	});

	it('pads the shorter side of a changed block', () => {
		const changed = [hunk('change', [0, 1], [0, 2])];
		const l = buildLayout(changed, ['old', 'tail'], 'left', false, NONE);
		const r = buildLayout(changed, ['new1', 'new2', 'tail'], 'right', false, NONE);
		expect(l.kinds).toEqual(['chg', 'gap', 'same']);
		expect(l.lines).toEqual(['old', '', 'tail']);
		expect(r.kinds).toEqual(['chg', 'chg', 'same']);
		expect(r.lines).toEqual(['new1', 'new2', 'tail']);
	});

	it('marks a deleted block on the left and gaps it on the right', () => {
		const deleted = [hunk('delete', [0, 2], [0, 0])];
		const l = buildLayout(deleted, ['x', 'y', 'z'], 'left', false, NONE);
		const r = buildLayout(deleted, ['z'], 'right', false, NONE);
		expect(l.kinds).toEqual(['del', 'del', 'same']);
		expect(r.kinds).toEqual(['gap', 'gap', 'same']);
		expect(r.hunkRow).toEqual([0]);
	});
});

describe('buildLayout: changes only', () => {
	const lines = (changed: string): string[] =>
		Array.from({ length: 20 }, (_, i) => (i === 10 ? changed : `line ${i}`));
	const left = lines('old');
	const right = lines('new');
	const changed = [hunk('change', [10, 11], [10, 11])];

	it('collapses the middle of a long unchanged block, 3 lines stay on each side', () => {
		const layout = buildLayout(changed, left, 'left', true, NONE);
		// 10 unchanged lines take 3 + 1 + 3 rows, then the changed line, then 9 unchanged rows.
		expect(layout.lines).toHaveLength(17);
		expect(layout.kinds.slice(0, 7)).toEqual([
			'same',
			'same',
			'same',
			'collapsed',
			'same',
			'same',
			'same'
		]);
		expect(layout.collapsed).toEqual([{ id: 0, row: 3, from: 3, count: 4 }]);
		expect(layout.lines[3]).toBe('');
		// The hidden lines point at the marker row, the shown ones at their own row.
		expect(layout.rowOf.slice(0, 10)).toEqual([0, 1, 2, 3, 3, 3, 3, 4, 5, 6]);
		expect(layout.origin.slice(0, 7)).toEqual([0, 1, 2, -1, 7, 8, 9]);
		expect(layout.kinds[7]).toBe('chg');
		expect(layout.hunkRow).toEqual([7]);
		// The other file collapses at the same rows.
		expect(buildLayout(changed, right, 'right', true, NONE).kinds).toEqual(layout.kinds);
	});

	it('shows the whole block once it is expanded', () => {
		const layout = buildLayout(changed, left, 'left', true, new Set([0]));
		expect(layout.collapsed).toEqual([]);
		expect(layout.lines).toHaveLength(20);
		expect(layout.rowOf[3]).toBe(3);
	});

	it('numbers the block after the last difference by the number of differences', () => {
		const early = [hunk('change', [2, 3], [2, 3])];
		const layout = buildLayout(early, left, 'left', true, NONE);
		expect(layout.collapsed.map((block) => block.id)).toEqual([1]);
		expect(buildLayout(early, left, 'left', true, new Set([1])).collapsed).toEqual([]);
	});

	it('leaves a short unchanged block alone', () => {
		const short = [hunk('change', [4, 5], [4, 5])];
		const layout = buildLayout(short, left.slice(0, 9), 'left', true, NONE);
		expect(layout.collapsed).toEqual([]);
		expect(layout.lines).toHaveLength(9);
	});

	it('does nothing when changes only is off', () => {
		const layout = buildLayout(changed, left, 'left', false, NONE);
		expect(layout.collapsed).toEqual([]);
		expect(layout.lines).toHaveLength(20);
	});
});
