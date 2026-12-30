// @vitest-environment jsdom
import { expect, it, vi } from 'vitest';
import { mount, tick, unmount } from 'svelte';
import { writable } from 'svelte/store';
import SmartHelper from './smart-helper.svelte';
import { actions, place, copySelection } from './smart-helper';
import type { OfficeSnapshot } from './office-workspace';

vi.mock('$lib/features/languages/i18n', () => ({ tFallback: writable((_: string, text: string) => text) }));

const anchor = { paragraph: 'p', utf8Offset: 3 };
const focus = { paragraph: 'p', utf8Offset: 0 };
const surface = { selection: { anchor, focus }, selectedText: 'éa', highlights: [], caret: null, goalX: null };
const snapshot: OfficeSnapshot = {
	surface, selected: 'p', draft: 'éa', offset: 0, busy: false, error: '', status: '', epoch: 0,
	originalFindingCount: 0, info: {
		apiVersion: 2, format: 'docx', revision: '0', modified: false, exactSourceEligible: true,
		canUndo: false, canRedo: false, paragraphCount: 1, findings: [],
		capabilities: {
			editText: true, inlineFormat: true, editStructure: true,
			preservingSave: true, semanticExport: true, renderPages: true
		}
	},
	paragraphs: [{ id: 'p', text: 'éa', styleId: null, canPreserveTextEdit: true, runs: [
		{ text: 'é', effectiveBold: true, sizeHalfPoints: 24, format: { bold: true, italic: false } },
		{ text: 'a', effectiveBold: false, sizeHalfPoints: 24, format: { bold: false, italic: false } }
	] }]
};

it('orders UTF-8 ranges without reversing the editor selection and reports mixed formatting', () => {
	expect(actions(snapshot)).toEqual({ edit: true, range: { start: focus, end: anchor }, states: { bold: 'mixed', italic: false } });
	expect(surface.selection.anchor).toBe(anchor);
	expect(actions({ ...snapshot, readOnly: 'possible' })).toMatchObject({ edit: false, states: {} });
	expect(actions({ ...snapshot, surface: { ...surface, selection: { anchor, focus: anchor } } })).toBeNull();
	expect(actions({ ...snapshot, surface: { ...surface, selection: { anchor, focus: { ...focus, paragraph: 'q' } } } })?.states).toEqual({});
});

it('flips below, clamps horizontally and hides when neither side fits', () => {
	const viewport = new DOMRect(0, 0, 200, 150);
	const line = new DOMRect(180, 1, 20, 20);
	expect(place([line], 80, 30, viewport)).toEqual({ left: 114, top: 27 });
	expect(place([line, new DOMRect(0, 110, 20, 30)], 80, 30, viewport)).toBeNull();
});

it('writes only selected text and propagates permission denial', async () => {
	const writeText = vi.fn().mockRejectedValue(new Error('Denied'));
	await expect(copySelection(surface, { writeText })).rejects.toThrow('Denied');
	expect(writeText).toHaveBeenCalledWith('éa');
});

it('opens with Shift+F10, preserves the selection and restores focus on Escape', async () => {
	const root = document.body.appendChild(document.createElement('section'));
	const input = root.appendChild(document.createElement('textarea'));
	const mark = root.appendChild(document.createElement('div'));
	mark.dataset.officeHighlight = '';
	mark.getBoundingClientRect = () => new DOMRect(100, 100, 40, 20);
	vi.stubGlobal('ResizeObserver', class { observe() {} disconnect() {} });
	HTMLElement.prototype.showPopover = HTMLElement.prototype.hidePopover = vi.fn();
	input.focus();
	const component = mount(SmartHelper, { target: root, props: {
		input, focused: true, scrollId: 'test', workspace: { state: writable(snapshot), selectionAction: vi.fn() }
	} });
	await tick();
	input.dispatchEvent(new KeyboardEvent('keydown', { key: 'F10', shiftKey: true, bubbles: true }));
	await tick();
	expect(document.activeElement?.tagName).toBe('BUTTON');
	document.activeElement?.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true }));
	expect(document.activeElement).toBe(input);
	expect(surface.selection).toEqual({ anchor, focus });
	await unmount(component);
	root.remove();
	vi.unstubAllGlobals();
});
