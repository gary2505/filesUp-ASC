// @vitest-environment jsdom
import { expect, it, vi } from 'vitest';
import { flushSync, mount, unmount, tick } from 'svelte';
import { writable } from 'svelte/store';
import Thumbnails from './office-thumbnails.svelte';
import type { OfficeWorkspace } from './office-workspace';
import { printPages } from './thumbnail-output';

vi.mock('./thumbnail-output', () => ({ printPages: vi.fn(), exportPng: vi.fn() }));
vi.mock('$lib/features/languages/i18n', async () => ({
	tFallback: (await import('svelte/store')).readable((_: string, fallback: string) => fallback)
}));

it('uses checked pages only when the context target is checked', async () => {
	HTMLElement.prototype.scrollIntoView = vi.fn();
	const pageClipboard = writable<{ kind: string; pages: number[]; epoch: number; revision: string } | null>(null);
	const pageAction = vi.fn((kind: string, pages: number[]) => {
		if (kind === 'cut' || kind === 'copy') pageClipboard.set({ kind, pages, epoch: 1, revision: '1' });
		else if (kind.startsWith('paste-')) pageClipboard.update(c => c?.kind === 'cut' ? null : c);
	});
	const navigateToPage = vi.fn();
	const view = mount(Thumbnails, { target: document.body, props: {
		odt: true, canEditPages: true, workspace: { path: 'test.odt', pageAction, pageClipboard } as unknown as OfficeWorkspace, revision: '1', epoch: 1,
		pages: [0,1,2].map(index => ({ index, widthPoints: 100, heightPoints: 200 })),
		urls: new Map(), pageIndex: 0, trackThumbnail: () => ({ destroy() {} }),
		scrollId: 'office-page-scroll', navigateToPage
	} });
	try {
		flushSync();
		const [all, , second] = document.querySelectorAll<HTMLInputElement>('input[type=checkbox]');
		all.click();
		flushSync();
		expect(second.checked).toBe(true);
		expect(second.style.backgroundColor).toBe('rgb(34, 211, 238)');
		expect(all.style.backgroundColor).toBe(second.style.backgroundColor);
		expect(second.style.getPropertyValue('--chkbg')).toBe('#22d3ee');
		second.click();
		flushSync();
		expect(all.indeterminate).toBe(true);
		expect(navigateToPage).not.toHaveBeenCalled();
		for (const index of [2, 1]) {
			document.querySelectorAll('[data-page-thumbnail]')[index].dispatchEvent(new MouseEvent('contextmenu', { bubbles: true }));
			await tick();
			document.querySelector<HTMLButtonElement>('[id$="-print"]')!.click();
			await tick();
			expect(printPages).toHaveBeenLastCalledWith(index === 2 ? [0, 2] : [1], expect.any(Function));
		}
		const menu = async (index: number, action: string) => {
			document.querySelectorAll('[data-page-thumbnail]')[index].dispatchEvent(new MouseEvent('contextmenu', { bubbles: true }));
			await tick();
			const button = document.querySelector<HTMLButtonElement>('[id$="-' + action + '"]')!;
			expect(button.disabled).toBe(false);
			button.click();
			await tick();
		};
		await menu(2, 'split');
		document.querySelector<HTMLButtonElement>('[id$="-split-save"]')!.click();
		await tick();
		expect(pageAction).toHaveBeenLastCalledWith('split', [2], '1', 1);
		await menu(2, 'copy');
		expect(pageAction).toHaveBeenLastCalledWith('copy', [0, 2], '1', 1);
		await menu(1, 'paste-before');
		expect(pageAction).toHaveBeenLastCalledWith('paste-before', [1], '1', 1);
		await menu(0, 'paste-after');
		expect(pageAction).toHaveBeenLastCalledWith('paste-after', [0], '1', 1);
		await menu(0, 'clear-clipboard');
		all.click();
		flushSync();
		second.click();
		flushSync();
		await menu(2, 'cut');
		expect(pageAction).toHaveBeenLastCalledWith('cut', [0, 2], '1', 1);
		await menu(1, 'paste-after');
		expect(pageAction).toHaveBeenLastCalledWith('paste-after', [1], '1', 1);
		await menu(1, 'delete');
		expect(pageAction).toHaveBeenLastCalledWith('delete', [1], '1', 1);
	} finally {
		await unmount(view);
		// Bits UI releases its body scroll lock asynchronously after closing the dialog.
		await vi.waitFor(() => expect(document.body.style.overflow).not.toBe('hidden'));
	}
});
