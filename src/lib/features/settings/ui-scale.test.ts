// @vitest-environment jsdom
import { afterEach, describe, expect, it, vi } from 'vitest';
import * as initialScale from './ui-scale.svelte';

vi.mock('$lib/tauri/ui-scale', () => ({}));

describe('app scale', () => {
	let cleanup: (() => void) | undefined;

	afterEach(() => {
		cleanup?.();
		cleanup = undefined;
		localStorage.clear();
		document.documentElement.style.zoom = '';
		vi.resetModules();
	});

	it('restores a custom percentage in browser preview and recovers with Ctrl+0', async () => {
		let scale = initialScale;
		cleanup = scale.initializeUiScale();
		const percent = scale.parseScaleInput('112.5');
		expect(percent).toBe(112.5);
		expect(scale.parseScaleInput('200.01')).toBeNull();
		expect(scale.parseScaleInput('125%')).toBeNull();
		await expect(scale.changeUiScale({ action: 'set', percent: percent! })).resolves.toBe(true);
		expect(document.documentElement.style.zoom).toBe('1.125');

		cleanup();
		vi.resetModules();
		scale = await import('./ui-scale.svelte');
		cleanup = scale.initializeUiScale();
		expect(scale.uiScale.percent).toBe(112.5);

		const input = document.createElement('input');
		const targetHandler = vi.fn();
		input.addEventListener('keydown', targetHandler);
		document.body.append(input);
		try {
			for (const repeat of [false, true]) {
				expect(
					input.dispatchEvent(
						new KeyboardEvent('keydown', {
							key: '+',
							code: 'Equal',
							ctrlKey: true,
							shiftKey: true,
							repeat,
							bubbles: true,
							cancelable: true
						})
					)
				).toBe(false);
			}
			await vi.waitFor(() => expect(scale.uiScale.percent).toBe(117.5));
			expect(targetHandler).not.toHaveBeenCalled();
			input.dispatchEvent(
				new KeyboardEvent('keydown', {
					key: '-',
					code: 'Minus',
					ctrlKey: true,
					bubbles: true,
					cancelable: true
				})
			);
			await vi.waitFor(() => expect(scale.uiScale.percent).toBe(112.5));

			input.dispatchEvent(
				new KeyboardEvent('keydown', {
					key: '0',
					code: 'Numpad0',
					ctrlKey: true,
					bubbles: true,
					cancelable: true
				})
			);
			await vi.waitFor(() => expect(scale.uiScale.percent).toBe(100));
			expect(document.documentElement.style.zoom).toBe('1');
		} finally {
			input.remove();
		}
	});
});
