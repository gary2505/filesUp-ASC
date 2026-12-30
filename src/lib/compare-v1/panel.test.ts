// @vitest-environment jsdom
import { flushSync, mount, unmount } from 'svelte';
import { expect, it, vi } from 'vitest';
import { fileCompare } from './store.svelte';
import Panel from './panel.svelte';
import type { SideState } from './types';
import { buildLayout } from './utils';

it('mounts and tears down the comparison editor without repeating its setup effect', async () => {
	const file: SideState = {
		path: 'C:/compare/left.txt',
		content: 'left file',
		original: 'left file',
		encoding: 'utf-8',
		lineEnding: '\n',
		finalNewline: false,
		stamp: '',
		loaded: true
	};
	const panel = mount(Panel, {
		target: document.body,
		props: {
			side: 'left',
			file,
			layout: buildLayout([], [file.content], 'left', false, new Set()),
			hunks: [],
			current: -1,
			onscrolltop: vi.fn(),
			onselectgap: vi.fn()
		}
	});
	try {
		flushSync();
		expect(document.querySelector('.cm-content')?.textContent).toBe(file.content);
	} finally {
		await unmount(panel);
	}
	expect(document.querySelector('.cm-editor')).toBeNull();
});

const file = (content: string): SideState => ({
	path: content[0] + '.txt', content, original: content, encoding: 'utf-8',
	lineEnding: '\n', finalNewline: false, stamp: '', loaded: true
});

it('retains separate copies through navigation and fades them when visibility is disabled', () => {
	vi.useFakeTimers();
	const refresh = vi.spyOn(fileCompare, 'refresh').mockResolvedValue(undefined);
	const hunk = (line: number) => ({
		kind: 'change' as const, leftStart: line, leftEnd: line + 1,
		rightStart: line, rightEnd: line + 1, changes: []
	});
	try {
		fileCompare.left = file('a\nb\nc');
		fileCompare.right = file('x\ny\nz');
		fileCompare.status = 'ready';
		fileCompare.hunks = [hunk(0), hunk(1), hunk(2)];
		fileCompare.setKeepChangesVisible(true);
		fileCompare.apply(0, 'right');
		vi.advanceTimersByTime(600);
		expect(fileCompare.current).toBe(1);
		fileCompare.apply(1, 'right');
		vi.advanceTimersByTime(4000);
		expect(fileCompare.copiedBlocks).toHaveLength(2);
		fileCompare.undoBlock(fileCompare.copiedBlocks[0]);
		expect(fileCompare.right.content).toBe('x\nb\nz');
		expect(fileCompare.copiedBlocks).toHaveLength(1);
		fileCompare.setKeepChangesVisible(false);
		vi.advanceTimersByTime(2999);
		expect(fileCompare.copiedBlocks[0].fading).toBe(false);
		vi.advanceTimersByTime(1);
		expect(fileCompare.copiedBlocks[0].fading).toBe(true);
		vi.advanceTimersByTime(300);
		expect(fileCompare.copiedBlocks).toHaveLength(0);
	} finally {
		fileCompare.setKeepChangesVisible(true);
		refresh.mockRestore();
		vi.useRealTimers();
	}
});

it('undoes a multiline selection through the copied block arrow', async () => {
	const refresh = vi.spyOn(fileCompare, 'refresh').mockResolvedValue(undefined);
	const left = file('first\nsecond');
	const right = file('old');
	const hunks = [{
		kind: 'change' as const, leftStart: 0, leftEnd: 2,
		rightStart: 0, rightEnd: 1, changes: []
	}];
	fileCompare.left = left;
	fileCompare.right = right;
	fileCompare.status = 'ready';
	fileCompare.hunks = hunks;
	const layout = buildLayout(hunks, left.content.split('\n'), 'left', false, new Set());
	fileCompare.selection = {
		side: 'left', layout,
		ranges: [{ from: { row: 0, column: 0 }, to: { row: 1, column: 6 } }]
	};
	fileCompare.applySelection('right', layout, buildLayout(hunks, ['old'], 'right', false, new Set()));
	const panel = mount(Panel, {
		target: document.body,
		props: {
			side: 'right', file: fileCompare.right!,
			layout: buildLayout([], left.content.split('\n'), 'right', false, new Set()),
			hunks: [], current: -1, onscrolltop: vi.fn(), onselectgap: vi.fn()
		}
	});
	try {
		flushSync();
		expect(fileCompare.right!.content).toBe(left.content);
		document.querySelector<HTMLButtonElement>('.fc-copy-check')!.click();
		flushSync();
		expect(fileCompare.right!.content).toBe('old');
		expect(fileCompare.copiedBlocks).toHaveLength(0);
	} finally {
		await unmount(panel);
		refresh.mockRestore();
	}
});
