import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { DraftAutosave, type DraftStatus } from './draft-autosave';

describe('draft autosave', () => {
	beforeEach(() => vi.useFakeTimers());
	afterEach(() => vi.useRealTimers());

	it('waits for typing to stop, and shortens the delay for a word boundary', async () => {
		const write = vi.fn(async (_revision: number) => {});
		const draft = new DraftAutosave(0, write, vi.fn());
		await draft.flush();
		expect(write).not.toHaveBeenCalled();
		draft.change();
		await vi.advanceTimersByTimeAsync(1499);
		expect(write).not.toHaveBeenCalled();
		draft.change(true);
		await vi.advanceTimersByTimeAsync(499);
		expect(write).not.toHaveBeenCalled();
		await vi.advanceTimersByTimeAsync(1);
		expect(write).toHaveBeenCalledExactlyOnceWith(2);
	});

	it('writes during continuous typing and keeps independent deadlines', async () => {
		const first = vi.fn(async (_revision: number) => {});
		const second = vi.fn(async (_revision: number) => {});
		const a = new DraftAutosave(0, first, vi.fn());
		const b = new DraftAutosave(5, second, vi.fn());
		b.change(true);
		for (let i = 0; i < 15; i++) {
			a.change();
			await vi.advanceTimersByTimeAsync(1000);
		}
		expect(first).toHaveBeenCalledExactlyOnceWith(15);
		expect(second).toHaveBeenCalledExactlyOnceWith(6);
	});

	it('serializes writes and saves the latest queued revision', async () => {
		let release!: () => void;
		const first = new Promise<void>((resolve) => { release = resolve; });
		const write = vi.fn(async (_revision: number) => {}).mockReturnValueOnce(first);
		const draft = new DraftAutosave(0, write, vi.fn());
		draft.change();
		const flushing = draft.flush();
		await vi.advanceTimersByTimeAsync(0);
		draft.change();
		draft.change();
		await vi.advanceTimersByTimeAsync(1500);
		expect(write).toHaveBeenCalledExactlyOnceWith(1);
		release();
		await flushing;
		await vi.advanceTimersByTimeAsync(0);
		expect(write.mock.calls).toEqual([[1], [3]]);
	});

	it('retries failed writes and cancels a scheduled write when the draft closes', async () => {
		const write = vi.fn(async (_revision: number) => {}).mockRejectedValueOnce(new Error('Disk full'));
		const statuses: DraftStatus[] = [];
		const draft = new DraftAutosave(3, write, (status) => statuses.push(status));
		draft.change();
		expect(await draft.flush()).toBe(false);
		expect(statuses.at(-1)).toBe('failed');
		await vi.advanceTimersByTimeAsync(1500);
		expect(write.mock.calls).toEqual([[4], [4]]);
		expect(statuses.at(-1)).toBe('saved');
		draft.change();
		await draft.pause();
		await vi.advanceTimersByTimeAsync(15000);
		expect(write).toHaveBeenCalledTimes(2);
	});
});
