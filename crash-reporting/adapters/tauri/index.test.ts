import { describe, expect, it, vi } from 'vitest';
import { createTauriDiagnostics, type NativeInvoke } from './index';

const json = JSON.stringify({ schemaVersion: 1, reportId: 'report-1', category: 'fatal' });
describe('Tauri diagnostics adapter', () => {
	it('preserves the frozen JSON and returns only an explicitly successful publication', async () => {
		const invoke = vi.fn(async () => ({
			ok: true,
			path: 'app-data/report.json',
			bytes: new TextEncoder().encode(json).byteLength,
			error: null,
			reportId: 'report-1'
		}));
		const result = await createTauriDiagnostics(invoke as NativeInvoke).save(json);
		expect(result.ok).toBe(true);
		expect(invoke).toHaveBeenCalledWith('write_debug_bundle', { md: json });
		expect(json).not.toContain('app-data');
	});
	it('reports unavailable, refused and malformed writes honestly', async () => {
		expect(
			(
				await createTauriDiagnostics((async () => {
					throw new Error('private path');
				}) as NativeInvoke).save(json)
			).error
		).toBe('report-storage-unavailable');
		expect(
			(await createTauriDiagnostics((async () => undefined) as NativeInvoke).save(json)).ok
		).toBe(false);
		const invoke = vi.fn();
		expect(
			(await createTauriDiagnostics(invoke as NativeInvoke).save('raw paths and markdown')).ok
		).toBe(false);
		expect(invoke).not.toHaveBeenCalled();
	});
	it('does not request native evidence without explicit consent', async () => {
		const invoke = vi.fn();
		expect(await createTauriDiagnostics(invoke as NativeInvoke).nativeTail(false)).toBeNull();
		expect(invoke).not.toHaveBeenCalled();
	});
});
