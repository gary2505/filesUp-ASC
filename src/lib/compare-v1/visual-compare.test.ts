// @vitest-environment jsdom
import { flushSync, mount, unmount } from 'svelte';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import VisualCompare from './visual-compare.svelte';
import { comparePagePixels, comparisonDpi } from './visual-diff';
import { openVisualDocument } from './visual-service';

vi.mock('./visual-service', async (importOriginal) => ({
	...await importOriginal<typeof import('./visual-service')>(),
	openVisualDocument: vi.fn()
}));

function raster(width: number, height: number, red = 255): ImageData {
	const data = new Uint8ClampedArray(width * height * 4).fill(255);
	for (let offset = 0; offset < data.length; offset += 4) data[offset] = red;
	return { data, width, height, colorSpace: 'srgb' };
}

describe('visual page diff', () => {
	it('marks color changes at the same coordinates', () => {
		const left = raster(2, 2);
		const right = raster(2, 2);
		expect(comparePagePixels(left, right).mask).toBeNull();
		right.data[8] = 80;
		const mask = comparePagePixels(left, right).mask!;
		expect([mask[3], mask[7], mask[11], mask[15]]).toEqual([0, 0, 162, 0]);
	});

	it('highlights the paper outside the other page dimensions at the shared DPI', () => {
		expect(comparisonDpi([{ width: 600, height: 800 }, { width: 900, height: 1400 }])).toBe(82);
		const { width, height, mask } = comparePagePixels(raster(1, 2), raster(2, 1));
		expect([width, height]).toEqual([2, 2]);
		expect([mask![3], mask![7], mask![11], mask![15]]).toEqual([0, 162, 162, 0]);
	});
});

describe('visual comparison view', () => {
	let view: ReturnType<typeof mount> | undefined;

	beforeEach(() => {
		vi.stubGlobal('ImageData', class {
			constructor(public data: Uint8ClampedArray, public width: number, public height: number) {}
		});
		vi.stubGlobal('ResizeObserver', class {
			observe() {}
			unobserve() {}
			disconnect() {}
		});
		vi.spyOn(HTMLCanvasElement.prototype, 'getContext').mockReturnValue({ putImageData: vi.fn() } as unknown as CanvasRenderingContext2D);
	});

	afterEach(async () => {
		if (view) await unmount(view);
		view = undefined;
		document.body.replaceChildren();
		vi.restoreAllMocks();
		vi.unstubAllGlobals();
	});

	it('renders corresponding pages at one scale, toggles the mask and handles a missing page', async () => {
		const left = 'c:/sources/left.pdf';
		const right = 'c:/revisions/right.pdf';
		const renderLeft = vi.fn().mockResolvedValue(raster(2, 2));
		const renderRight = vi.fn().mockResolvedValue(raster(2, 2, 100));
		vi.mocked(openVisualDocument).mockImplementation(async (path) => ({
			pageCount: path === left ? 1 : 2,
			size: async () => ({ width: 612, height: 792 }),
			render: path === left ? renderLeft : renderRight
		}));
		view = mount(VisualCompare, { target: document.body, props: { left, right } });
		const button = (id: string) => document.querySelector<HTMLButtonElement>(`#fc-visual-${id}`)!;
		await vi.waitFor(() => expect(document.querySelectorAll('canvas')).toHaveLength(4));
		expect(renderLeft).toHaveBeenCalledExactlyOnceWith(1, 120, expect.any(AbortSignal));
		expect(renderRight).toHaveBeenCalledExactlyOnceWith(1, 120, expect.any(AbortSignal));
		flushSync(() => button('highlight').click());
		expect(document.querySelectorAll('canvas')).toHaveLength(2);
		flushSync(() => button('next').click());
		await vi.waitFor(() => expect(document.body.textContent).toContain('Page only in the right document'));
		expect(renderLeft).toHaveBeenCalledTimes(1);
		expect(renderRight).toHaveBeenLastCalledWith(2, 120, expect.any(AbortSignal));

		await unmount(view);
		view = undefined;
		for (const [, signal] of vi.mocked(openVisualDocument).mock.calls) expect(signal.aborted).toBe(true);
	});
});
