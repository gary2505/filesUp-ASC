// @vitest-environment jsdom
import { afterEach, describe, expect, it, vi } from 'vitest';
import { mount, unmount, tick } from 'svelte';
import ReportDialog from './ReportDialog.svelte';
import { createReporter } from '../../core';
const cleanup: Array<ReturnType<typeof mount>> = [];
afterEach(async () => {
	for (const component of cleanup.splice(0)) await unmount(component);
	document.body.innerHTML = '';
	vi.restoreAllMocks();
});
async function setup() {
	const reporter = createReporter({ sessionId: 'test', buildId: 'test', id: () => 'report-1' });
	reporter.setPolicy({ settingsLoaded: true, telemetryEnabled: true, crashReportLevel: 'full' });
	const capture = vi.fn(() => reporter.capture(new Error('Example runtime error')));
	const saved: string[] = [];
	const copied: string[] = [];
	Object.defineProperty(navigator, 'clipboard', {
		configurable: true,
		value: {
			writeText: vi.fn(async (json: string) => {
				copied.push(json);
			})
		}
	});
	const target = document.createElement('div');
	document.body.appendChild(target);
	cleanup.push(
		mount(ReportDialog, {
			target,
			props: {
				open: true,
				capture,
				review: reporter.reviewComment.bind(reporter),
				isCurrent: reporter.isCurrent.bind(reporter),
				save: async (snapshot) => {
					saved.push(snapshot.json);
					return { ok: true, message: 'Saved.' };
				},
				allowComments: true,
				recipient: 'test@example.com'
			}
		})
	);
	await tick();
	await tick();
	const click = async (text: string) => {
		const button = [...target.querySelectorAll('button')].find((el) => el.textContent === text)!;
		button.click();
		await tick();
		await Promise.resolve();
		await tick();
		return button;
	};
	return { target, capture, saved, copied, click };
}
describe('reviewed recovery dialog', () => {
	it('uses one capture and identical reviewed preview for copy and save', async () => {
		const view = await setup();
		expect(view.capture).toHaveBeenCalledTimes(1);
		await view.click('Review report');
		const preview = (view.target.querySelector('#runtime-report-preview') as HTMLTextAreaElement)
			.value;
		await view.click('Copy full report');
		await view.click('Save locally');
		expect(view.copied).toEqual([preview]);
		expect(view.saved).toEqual([preview]);
		expect(view.capture).toHaveBeenCalledTimes(1);
	});
	it('invalidates actions on comment edits and reviews without recollecting providers', async () => {
		const view = await setup();
		await view.click('Review report');
		const comment = view.target.querySelector('#runtime-report-comment') as HTMLTextAreaElement;
		comment.value = 'password=secret C:\\Users\\private';
		comment.dispatchEvent(new Event('input', { bubbles: true }));
		await tick();
		expect(
			[...view.target.querySelectorAll('button')].find(
				(el) => el.textContent === 'Copy full report'
			)?.disabled
		).toBe(true);
		await view.click('Review report');
		await view.click('Copy full report');
		expect(view.copied[0]).not.toMatch(/password=secret|Users|private/);
		expect(view.capture).toHaveBeenCalledTimes(1);
	});
	it('keeps action failures visible and the dialog usable', async () => {
		const view = await setup();
		vi.mocked(navigator.clipboard.writeText).mockRejectedValue(new Error('denied'));
		await view.click('Review report');
		await view.click('Copy full report');
		expect(view.target.querySelector('[role=status]')?.textContent).toContain('Action failed');
		expect(view.target.querySelector('[role=alertdialog]')).not.toBeNull();
		vi.spyOn(window, 'open').mockReturnValue(null);
		await view.click('Open email draft');
		expect(view.target.querySelector('[role=status]')?.textContent).toContain('Action failed');
	});
	it('has labelled modal semantics, initial focus and keyboard focus containment', async () => {
		const view = await setup();
		const dialog = view.target.querySelector('[role=alertdialog]') as HTMLElement;
		expect(dialog.getAttribute('aria-labelledby')).toBe('runtime-report-title');
		expect(document.activeElement).toBe(dialog);
		dialog.dispatchEvent(
			new KeyboardEvent('keydown', { key: 'Tab', bubbles: true, cancelable: true })
		);
		expect(dialog.contains(document.activeElement)).toBe(true);
	});
});
