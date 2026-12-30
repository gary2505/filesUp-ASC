import { expect, it, vi } from 'vitest';
import { executeDelete } from './delete-router';

const invokeOp = vi.hoisted(() => vi.fn());
vi.mock('$lib/tauri/invoke-op', () => ({ invokeOp }));
vi.mock('$lib/system/bug/recovery-state', () => ({ assertWorkAllowed: vi.fn() }));
vi.mock('@tauri-apps/api/core', () => ({ invoke: vi.fn() }));

it.each([1, 101])('awaits permanent deletion and preserves failures for %i targets', async count => {
	const paths = Array.from({ length: count }, (_, index) => '/fixture/' + index);
	const summary = {
		deleted: paths.slice(1),
		failed: [{ path: paths[0], code: 'io-error', message: 'locked' }]
	};
	invokeOp.mockReturnValueOnce({ promise: Promise.resolve(summary) });
	const result = await executeDelete(paths, { forceDelete: true, jobId: 'test' });
	expect(invokeOp).toHaveBeenLastCalledWith('delete_permanent', { paths, jobId: 'test' }, expect.anything());
	expect(result).toEqual(summary);
});

it('keeps mixed selections in recycle mode', async () => {
	const paths = ['/fixture/.filesUp-tmp/example', '/fixture/other'];
	invokeOp.mockReturnValueOnce({ promise: Promise.resolve({ deleted: paths, failed: [] }) });
	await executeDelete(paths, { jobId: 'test' });
	expect(invokeOp).toHaveBeenLastCalledWith('delete_to_trash', { paths, jobId: 'test' }, expect.anything());
});
