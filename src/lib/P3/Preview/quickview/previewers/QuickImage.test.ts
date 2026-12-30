// @vitest-environment jsdom
import { flushSync, mount, unmount } from 'svelte';
import { expect, it, vi } from 'vitest';
import QuickPreview from '$lib/components/viewers/QuickPreview.svelte';

vi.mock('../../url', () => ({ fileUrl: (path: string) => `file:///${path}` }));

it('shows the shared error when a quick preview image fails to load', async () => {
	const target = document.createElement('div');
	document.body.append(target);
	const preview = mount(QuickPreview, { target, props: { path: 'E:/Image2/133891279849974830.jpg' } });
	try {
		const image = await vi.waitFor(() => {
			const element = target.querySelector('img');
			expect(element).not.toBeNull();
			return element!;
		});
		flushSync(() => image.dispatchEvent(new Event('error')));
		expect(target.querySelector('[role="alert"]')?.textContent?.trim()).toBe(
			"This image can't be displayed because it appears to be corrupted."
		);
	} finally {
		await unmount(preview);
		target.remove();
	}
});
