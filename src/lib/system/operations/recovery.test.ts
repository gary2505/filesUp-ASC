import { afterEach, describe, expect, it, vi } from 'vitest';
vi.mock('$lib/system/GPS', () => ({
	gps: { startProcess: vi.fn(), onCancel: vi.fn(() => () => {}), cancelProcess: vi.fn() }
}));
vi.mock('$lib/system/logging/logger-tauri', () => ({ logEx: vi.fn() }));
import { OperationManager, operationsStore } from './operation-manager';
import { get } from 'svelte/store';
afterEach(() => operationsStore.clear());
describe('fatal recovery operation checkpoints', () => {
	it('leaves active writes intact, pauses the queue and rejects new work', async () => {
		const manager = new OperationManager();
		let finish!: () => void;
		let signal: AbortSignal | undefined;
		const pending = new Promise<void>((resolve) => {
			finish = resolve;
		});
		const queued = vi.fn(async () => {});
		await manager.run('copy', { kind: 'copy', panel: 'P2' }, async (context) => {
			signal = context.signal;
			await pending;
		});
		await manager.run('delete', { kind: 'delete', panel: 'P2' }, queued);
		manager.enterRecovery();
		expect(signal?.aborted).toBe(false);
		expect(get(operationsStore).get('delete')?.phase).toBe('paused');
		finish();
		await pending;
		await Promise.resolve();
		await Promise.resolve();
		expect(queued).not.toHaveBeenCalled();
		await expect(manager.run('new', { kind: 'copy', panel: 'P2' }, queued)).rejects.toMatchObject({
			name: 'AbortError'
		});
	});
	it('uses cooperative cancellation for read operations', async () => {
		const manager = new OperationManager();
		let signal: AbortSignal | undefined;
		let finish!: () => void;
		const pending = new Promise<void>((resolve) => {
			finish = resolve;
		});
		await manager.run(
			'read',
			{ kind: 'folder-scan', panel: 'P2', group: 'scan' },
			async (context) => {
				signal = context.signal;
				await pending;
			}
		);
		manager.enterRecovery();
		expect(signal?.aborted).toBe(true);
		finish();
		await pending;
	});
});
