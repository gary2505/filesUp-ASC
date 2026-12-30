// @vitest-environment jsdom
import { afterEach, beforeEach, describe, expect, it, onTestFinished, vi } from 'vitest';
import { flushSync, mount, unmount } from 'svelte';
import { recentFiles } from '$lib/recent/recent-history.service';
import { recyclePreviewFile, restorePreviewFile } from '$lib/features/delete/delete-router';
import ComparePage from '$lib/compare-v1/main.svelte';
import { openDocumentComparison } from '$lib/compare-v1/service';
import { comparisonFor } from '$lib/compare-v1/store.svelte';
import Commands from './commands.svelte';
import FilterBar from './filter-bar.svelte';
import Home from './home.svelte';
import { documentExtensions, matchesFilter } from './model';
import { documentStats, loadLocations } from './service';
import { documentTrash } from './trash.svelte';

vi.mock('$lib/recent/recent-history.service', async () => {
	const { writable } = await import('svelte/store');
	return { recentFiles: writable([]) };
});
vi.mock('$lib/features/delete/delete-router', () => ({
	PREVIEW_TRASH_ITEM_MISSING: 'preview_trash_item_missing',
	recyclePreviewFile: vi.fn(),
	restorePreviewFile: vi.fn()
}));
vi.mock('./service', async (importOriginal) => ({
	...await importOriginal<typeof import('./service')>(),
	documentStats: vi.fn().mockResolvedValue(new Map()),
	loadLocations: vi.fn().mockResolvedValue([])
}));

const mounted: ReturnType<typeof mount>[] = [];
beforeEach(() => {
	localStorage.removeItem('filesup-documents-home');
	if (!Range.prototype.getClientRects) {
		Object.defineProperty(Range.prototype, 'getClientRects', { configurable: true, value: () => [] });
		onTestFinished(() => { Reflect.deleteProperty(Range.prototype, 'getClientRects'); });
	}
	vi.stubGlobal('IntersectionObserver', class { observe() {} unobserve() {} disconnect() {} });
	vi.stubGlobal('ResizeObserver', class {
		observe() {}
		unobserve() {}
		disconnect() {}
	});
});
afterEach(async () => {
	for (const component of mounted.splice(0)) await unmount(component);
	document.body.replaceChildren();
	recentFiles.set([]);
	vi.clearAllMocks();
	vi.unstubAllGlobals();
});

function mockTextComparison(left: string, right: string) {
	const info = {
		revision: '0', format: 'odt', paragraphCount: 1, modified: false,
		capabilities: { renderPages: true, editText: false }, findings: []
	};
	const invoke = vi.fn(async (command: string, args: { path?: string; sessionId?: string }) => {
		if (command === 'converter_capabilities') return { ocr: false };
		if (command === 'office_v2_open') return { sessionId: args.path, sourceStamp: 'stamp', info };
		if (command === 'office_v2_info') return info;
		if (command === 'office_v2_read_blocks') return [{ id: 'p1', text: args.sessionId === left ? 'Before' : 'After' }];
		if (command === 'office_v2_close' || command === 'office_v2_cancel_open') return;
		if (command === 'office_v2_surface') return { selection: null, caret: null, highlights: [], selectedText: '', goalX: null };
		if (command === 'office_v2_layout') return [];
		if (command !== 'compare_text') throw new Error(command);
		const side = (path: string, text: string) => ({
			path, text: text + '\n', lineCount: 1, encoding: 'utf-8', lineEnding: '\n', finalNewline: true, size: 100, stamp: 'stamp'
		});
		return {
			left: side(left, 'Before'), right: side(right, 'After'),
			hunks: [{ leftStart: 0, leftEnd: 1, rightStart: 0, rightEnd: 1, kind: 'change', changes: [] }],
			stats: { hunks: 1, added: 0, removed: 0, modified: 1 }, identical: false, equal: false, filtersActive: false
		};
	});
	vi.stubGlobal('__TAURI_INTERNALS__', { invoke });
	return invoke;
}

describe('Documents Homepage', () => {
	it('lists ODT between Word and Text & Code and excludes it from the other filters', () => {
		const onchange = vi.fn();
		mounted.push(mount(FilterBar, { target: document.body, props: { value: 'odt', onchange } }));
		const filters = Array.from(document.querySelectorAll('button'));
		expect(filters.map((button) => button.getAttribute('aria-label'))).toEqual(['All', 'PDF', 'Word', 'ODT', 'Text & Code', 'Others']);
		expect(filters[3].getAttribute('aria-pressed')).toBe('true');
		filters[3].click();
		expect(onchange).toHaveBeenCalledWith('odt');
		expect(matchesFilter('draft.ODT', 'odt')).toBe(true);
		expect(documentExtensions('all')).toContain('odt');
		expect(documentExtensions('word')).not.toContain('odt');
		expect(documentExtensions('other')).not.toContain('odt');
	});

	it.each([
		['pdf', 'pdf', 'Create a PDF document'],
		['word', 'docx', 'Create a Word document'],
		['odt', 'odt', 'Create an ODT document'],
		['text', 'txt', 'Create a text or code file']
	] as const)('creates a blank %s document directly', (filter, format, title) => {
		const oncreate = vi.fn();
		const onpick = vi.fn();
		mounted.push(mount(Commands, { target: document.body, props: {
			busy: false, filter, defaultType: '', onpick, oncreate, ontemplate: vi.fn(), ondefault: vi.fn()
		} }));
		const button = document.querySelector<HTMLButtonElement>('button[id$="-new"]')!;
		expect(button.title).toBe(title);
		expect(button.hasAttribute('aria-haspopup')).toBe(false);
		button.click();
		expect(oncreate).toHaveBeenCalledExactlyOnceWith(format);
		document.querySelector<HTMLButtonElement>('button[id$="-open"]')!.click();
		expect(onpick).toHaveBeenCalledOnce();
	});

	it.each([
		['all', 'Create a new file', 'Word document (.docx)'],
		['other', 'Choose a file type', 'Markdown (.md)']
	] as const)('opens the appropriate format menu for %s', (filter, title, item) => {
		const oncreate = vi.fn();
		mounted.push(mount(Commands, { target: document.body, props: {
			busy: false, filter, defaultType: '', onpick: vi.fn(), oncreate, ontemplate: vi.fn(), ondefault: vi.fn()
		} }));
		const button = document.querySelector<HTMLButtonElement>('button[id$="-new"]')!;
		expect(button.title).toBe(title);
		flushSync(() => button.click());
		expect(button.getAttribute('aria-expanded')).toBe('true');
		expect(document.body.textContent).toContain(item);
		expect(oncreate).not.toHaveBeenCalled();
	});

	it('compares exactly two checked files across folders without opening them from the grid', async () => {
		// Give the location tabs room to stay visible in jsdom, which has no layout.
		const measure = HTMLElement.prototype.getBoundingClientRect;
		const tabMeasurement = vi.spyOn(HTMLElement.prototype, 'getBoundingClientRect').mockImplementation(function (this: HTMLElement) {
			return this.getAttribute('role') === 'tablist' ? new DOMRect(0, 0, 800, 32) : measure.call(this);
		});
		onTestFinished(() => { tabMeasurement.mockRestore(); });
		const left = 'c:/docs/left.txt';
		const right = 'c:/downloads/right.txt';
		vi.mocked(loadLocations).mockResolvedValueOnce([
			{ path: 'c:/docs', label: 'Documents', tab: 'documents' },
			{ path: 'c:/downloads', label: 'Downloads', tab: 'downloads' }
		]);
		vi.stubGlobal('__TAURI_INTERNALS__', { invoke: vi.fn(async (command, { path }) => {
			if (command !== 'read_picker_directory') throw new Error(command);
			const entries = path === 'c:/docs'
				? [{ path: left, name: 'left.txt' }]
				: [{ path: right, name: 'right.txt' }, { path: 'c:/downloads/other.pdf', name: 'other.pdf' }];
			return { path, parent: 'c:/', entries: entries.map((entry) => ({ ...entry, is_directory: false })) };
		}) });
		const onopen = vi.fn();
		const oncompare = vi.fn(async () => {});
		mounted.push(mount(Home, { target: document.body, props: {
			explorerPath: '', canBack: false, onback: vi.fn(), onopen, oncompare, ondropfiles: vi.fn()
		} }));
		const selectTab = (id: string) => flushSync(() => document.querySelector<HTMLElement>(`[role="tab"][id$="-${id}"]`)!.click());
		const checkbox = (name: string) => document.querySelector<HTMLInputElement>(`input[aria-label="Select ${name} for comparison"]`);
		const compare = () => document.querySelector<HTMLButtonElement>('button[id$="-compare"]');

		selectTab('documents');
		await vi.waitFor(() => expect(checkbox('left.txt')).toBeTruthy());
		const first = checkbox('left.txt')!;
		flushSync(() => first.closest('label')!.click());
		expect(first.checked).toBe(true);
		first.dispatchEvent(new MouseEvent('dblclick', { bubbles: true }));
		expect(onopen).not.toHaveBeenCalled();
		expect(compare()).toBeNull();

		selectTab('downloads');
		await vi.waitFor(() => expect(checkbox('right.txt')).toBeTruthy());
		flushSync(() => checkbox('right.txt')!.click());
		expect(compare()?.previousElementSibling?.id).toMatch(/-new$/);
		flushSync(() => checkbox('other.pdf')!.click());
		expect(compare()).toBeNull();
		flushSync(() => checkbox('right.txt')!.click());
		const disabledCompare = compare()!;
		expect(disabledCompare.disabled).toBe(true);
		expect(disabledCompare.closest('[data-tip]')?.getAttribute('data-tip')).toContain('same extension');
		disabledCompare.click();
		expect(oncompare).not.toHaveBeenCalled();

		flushSync(() => checkbox('other.pdf')!.click());
		expect(checkbox('other.pdf')?.checked).toBe(false);
		flushSync(() => checkbox('right.txt')!.click());
		compare()!.click();
		expect(oncompare).toHaveBeenCalledExactlyOnceWith(left, right, expect.any(Function));

		await vi.waitFor(() => expect(compare()?.disabled).toBe(false));
		selectTab('documents');
		await vi.waitFor(() => expect(checkbox('left.txt')?.checked).toBe(true));
		flushSync(() => checkbox('left.txt')!.click());
		expect(compare()).toBeNull();
	});

	it.each(['pdf', 'docx', 'ODT'])('opens a read-only %s comparison through the existing bridge', async (extension) => {
		const left = `c:/docs/left.${extension}`;
		const right = `c:/downloads/right.${extension}`;
		const invoke = mockTextComparison(left, right);
		openDocumentComparison(left, right, 'explorer');
		const fileCompare = comparisonFor('explorer')!;
		try {
			await vi.waitFor(() => expect(fileCompare.status).toBe('ready'));
			expect(invoke).toHaveBeenCalledWith('compare_text', expect.objectContaining({
				request: expect.objectContaining({ left: { path: left, text: 'Before\n' }, right: { path: right, text: 'After\n' } })
			}), undefined);
			expect(fileCompare.documentText).toBe(true);
			expect(fileCompare.readOnlyDocument).toBe(true);
			expect(fileCompare.returnTo).toBe('documents');
			mounted.push(mount(ComparePage, { target: document.body, props: { session: fileCompare, onback: () => fileCompare.close() } }));
			const visual = document.querySelector<HTMLButtonElement>('#fc-mode-visual')!;
			const text = document.querySelector<HTMLButtonElement>('#fc-mode-text')!;
			flushSync(() => visual.click());
			expect(fileCompare.mode).toBe('visual');
			expect(visual.getAttribute('aria-pressed')).toBe('true');
			expect(document.querySelector('#fc-changes-only')).toBeNull();
			flushSync(() => text.click());
			expect(fileCompare.mode).toBe('text');
			expect(fileCompare.status).toBe('ready');
			fileCompare.apply(0, 'left');
			fileCompare.applyAll('right');
			expect(fileCompare.left?.content).toBe('Before\n');
			expect(fileCompare.right?.content).toBe('After\n');
			expect(await fileCompare.save('left')).toBe(false);
			flushSync(() => visual.click());
			document.querySelector<HTMLButtonElement>('#fc-back')!.click();
			await vi.waitFor(() => expect(fileCompare.active).toBe(false));
		} finally {
			await fileCompare.close();
			// Leaving the page also aborts the visual renderer’s independent sessions.
			for (const component of mounted.splice(0)) await unmount(component);
			await vi.waitFor(() => {
				const count = (op: string) => invoke.mock.calls.filter(([command]) => command === op).length;
				expect(count('office_v2_close')).toBe(count('office_v2_open'));
			});
		}
	});

	it('offers Undo only on the side the user closed and restores the comparison', async () => {
		const left = 'c:/docs/left.docx';
		const right = 'c:/downloads/right.docx';
		const invoke = mockTextComparison(left, right);
		openDocumentComparison(left, right, 'explorer');
		const fileCompare = comparisonFor('explorer')!;
		try {
			mounted.push(mount(ComparePage, { target: document.body, props: { session: fileCompare, onback: () => fileCompare.close() } }));
			await vi.waitFor(() => expect(fileCompare.status).toBe('ready'));
			const button = (id: string) => document.querySelector<HTMLButtonElement>(`#fc-${id}`);
			flushSync(() => button('close-left')!.click());
			await vi.waitFor(() => expect(fileCompare.left).toBeNull());
			expect(button('pick-left')?.textContent?.trim()).toBe('Select a file');
			expect(button('undo-close-left')?.textContent?.trim()).toBe('Undo');
			expect(button('undo-close-right')).toBeNull();
			expect(fileCompare.left).toBeNull();
			expect(fileCompare.right?.path).toBe(right);

			flushSync(() => button('undo-close-left')!.click());
			await vi.waitFor(() => expect(fileCompare.status).toBe('ready'));
			expect(fileCompare.left?.path).toBe(left);
			expect(button('undo-close-left')).toBeNull();
			expect(invoke.mock.calls.filter(([command]) => command === 'compare_text')).toHaveLength(2);

			flushSync(() => button('close-right')!.click());
			await vi.waitFor(() => expect(fileCompare.right).toBeNull());
			expect(button('undo-close-right')).not.toBeNull();
			await fileCompare.open(null, null, 'explorer', { resume: false });
			flushSync();
			expect(button('pick-right')).not.toBeNull();
			expect(button('undo-close-right')).toBeNull();
		} finally {
			await fileCompare.close();
		}
	});

	it('opens Compare with the chosen files and offers Go Back when the pair is unsupported', async () => {
		openDocumentComparison('c:/docs/left.png', 'c:/downloads/right.png', 'explorer');
		const fileCompare = comparisonFor('explorer')!;
		const onback = vi.fn(() => fileCompare.close());
		try {
			mounted.push(mount(ComparePage, { target: document.body, props: { session: fileCompare, onback } }));
			expect(fileCompare.active).toBe(true);
			expect(fileCompare.returnTo).toBe('documents');
			expect(fileCompare.left?.path).toBe('c:/docs/left.png');
			expect(fileCompare.right?.path).toBe('c:/downloads/right.png');
			expect(fileCompare.error?.code).toBe('kind');
			const back = document.querySelector<HTMLButtonElement>('#fc-back')!;
			expect(back.textContent?.trim()).toBe('');
			expect(back.querySelector('svg.arrow-icon-left')).not.toBeNull();
			expect(back.getAttribute('aria-label')).toBe('Go back');
			expect(back.title).toBe('Go back');
			back.click();
			expect(onback).toHaveBeenCalledOnce();
			await vi.waitFor(() => expect(fileCompare.active).toBe(false));
		} finally {
			await fileCompare.close();
		}
	});

	it('previews the selected image in the grid sidebar', async () => {
		const images = [
			['Photo.JPG', 'image/jpeg', 'read_file_bytes_base64'],
			['icon.ico', 'image/x-icon', 'read_file_bytes_base64'],
			['drawing.svg', 'image/svg+xml', 'read_file_bytes_base64'],
			['scan.tiff', 'image/png', 'fs_get_thumbnail']
		] as const;
		const base64 = 'dGVzdA==';
		const invoke = vi.fn(async (command: string) => {
			if (command === 'get_file_properties') return { size: 4, modified: null };
			if (command === 'read_file_bytes_base64') return base64;
			if (command === 'fs_get_thumbnail') return { base64_png: base64 };
			throw new Error(command);
		});
		vi.stubGlobal('__TAURI_INTERNALS__', { invoke });
		recentFiles.set(images.map(([name]) => ({
			path: `c:/docs/${name}`, name, isDirectory: false, openedAt: 1, cloud: null
		})));
		const onopen = vi.fn();
		mounted.push(mount(Home, { target: document.body, props: {
			explorerPath: '', canBack: false, onback: vi.fn(), onopen, oncompare: vi.fn(), ondropfiles: vi.fn()
		} }));

		for (const [name, mime, command] of images) {
			const path = `c:/docs/${name}`;
			document.querySelector<HTMLButtonElement>(`.docs-table button[title="${path}"]`)!.click();
			const preview = () => document.querySelector(`aside img[alt="Preview of ${name}"]`);
			const alert = () => document.querySelector('aside [role="alert"]');
			await vi.waitFor(() => expect(preview()?.getAttribute('src')).toBe(`data:${mime};base64,${base64}`));
			expect(invoke).toHaveBeenCalledWith(command, expect.objectContaining({ path }), undefined);
			expect(alert()).toBeNull();
			if (name === 'Photo.JPG') {
				flushSync(() => preview()?.dispatchEvent(new Event('error')));
				expect(alert()?.textContent?.trim()).toBe("This image can't be displayed because it appears to be corrupted.");
			}
		}
		expect(onopen).not.toHaveBeenCalled();
	});

	it('restores the last row without replacing the grid or losing its sort', async () => {
		const path = 'c:/docs/draft.odt';
		const name = 'draft.odt';
		let exists = true;
		vi.mocked(recyclePreviewFile).mockImplementation(async () => { exists = false; return 'trash-id'; });
		vi.mocked(restorePreviewFile).mockImplementation(async () => { exists = true; return null; });
		vi.mocked(documentStats).mockImplementation(async () => new Map([[path, exists ? { size: 512 } : null]]));
		recentFiles.set([{ path, name, isDirectory: false, openedAt: 1, cloud: null }]);
		mounted.push(mount(Home, { target: document.body, props: {
			explorerPath: '', canBack: false, onback: vi.fn(), onopen: vi.fn(), oncompare: vi.fn(), ondropfiles: vi.fn()
		} }));

		const grid = document.querySelector('.docs-table');
		const sort = grid?.querySelector<HTMLButtonElement>('button[id$="-sort-name"]');
		flushSync(() => sort?.click());
		const trash = grid?.querySelector<HTMLButtonElement>('[title="Move to Recycle Bin"]');
		expect(grid?.querySelector('[title="Add to favorites"]')?.nextElementSibling).toBe(trash);
		expect(trash?.nextElementSibling?.getAttribute('title')).toBe('More Actions');
		trash?.click();
		await vi.waitFor(() => expect(grid?.querySelector('tbody tr')).toBeNull());
		expect(recyclePreviewFile).toHaveBeenCalledExactlyOnceWith(path);

		const undo = document.querySelector<HTMLButtonElement>('[title="Restore draft.odt"]');
		expect(undo?.closest('.docs-hint')).toBeTruthy();
		undo?.click();
		await vi.waitFor(() => expect(grid?.querySelector('tbody tr')?.textContent).toContain(name));
		expect(restorePreviewFile).toHaveBeenCalledExactlyOnceWith(path, 'trash-id');
		expect(document.querySelector('.docs-table')).toBe(grid);
		expect(sort?.closest('th')?.getAttribute('aria-sort')).toBe('ascending');
	});

	it('keeps the last 50 successful deletes in restore order', async () => {
		vi.mocked(recyclePreviewFile).mockImplementation(async (path) => `trash:${path}`);
		vi.mocked(restorePreviewFile).mockResolvedValue(null);
		for (let index = 0; index < 51; index++) {
			await documentTrash.remove(`c:/docs/${index}.odt`, `${index}.odt`);
		}
		for (let index = 50; index > 0; index--) {
			const path = `c:/docs/${index}.odt`;
			expect(documentTrash.next?.path).toBe(path);
			await documentTrash.undo();
			expect(restorePreviewFile).toHaveBeenLastCalledWith(path, `trash:${path}`);
		}
		expect(documentTrash.next).toBeUndefined();
		expect(restorePreviewFile).toHaveBeenCalledTimes(50);
	});
});
