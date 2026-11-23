import { afterEach, describe, expect, it, vi } from 'vitest';
const mocks = vi.hoisted(() => ({ invoke: vi.fn(), toast: vi.fn() }));
vi.mock('@tauri-apps/api/core', () => ({ invoke: mocks.invoke }));
vi.mock('$lib/features/toast/toast-store', () => ({ addToast: mocks.toast }));
import { dirtyFiles } from './dirtyFiles.store';

afterEach(() => {
	dirtyFiles.clear('managed.docx');
	vi.clearAllMocks();
});
describe('managed Office dirty entries', () => {
	it('uses the native save handler and never writes binary documents as text', async () => {
		const save = vi.fn().mockResolvedValue(true);
		dirtyFiles.markManaged('managed.docx', save);
		expect(await dirtyFiles.save('managed.docx')).toBe(true);
		expect(save).toHaveBeenCalledOnce();
		expect(mocks.invoke).not.toHaveBeenCalled();
	});
	it('preserves a failed managed save without falling back to a text write', async () => {
		dirtyFiles.markManaged('managed.docx', async () => false);
		expect(await dirtyFiles.save('managed.docx')).toBe(false);
		expect(dirtyFiles.peek('managed.docx')?.managed).toBe(true);
		expect(mocks.invoke).not.toHaveBeenCalled();
	});
});
