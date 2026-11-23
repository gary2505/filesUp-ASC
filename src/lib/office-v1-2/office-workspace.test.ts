import { expect, it, vi } from 'vitest';

const mocks = vi.hoisted(() => ({ close: vi.fn(), markManaged: vi.fn(), clear: vi.fn() }));
vi.mock('$lib/shared/dirtyFiles.store', () => ({ dirtyFiles: mocks }));
vi.mock('$lib/features/ui/ErrorModal.svelte', () => ({ showErrorModal: vi.fn() }));
vi.mock('@tauri-apps/api/window', () => ({
	getCurrentWindow: () => ({ onCloseRequested: vi.fn().mockResolvedValue(() => {}) })
}));
vi.mock('./office-client', () => ({
	OfficeClient: class {
		private text = 'Original';
		private modified = false;
		async open() {
			return { info: await this.info() };
		}
		async info() {
			return {
				revision: '1',
				format: 'docx',
				paragraphCount: 1,
				modified: this.modified,
				exactSourceEligible: !this.modified
			};
		}
		async blocks() {
			return [{ id: 'p1', text: this.text }];
		}
		async paragraphs() {
			return this.blocks();
		}
		async apply() {
			this.modified = true;
			this.text = 'Changed';
			return { changedNodes: ['p1'] };
		}
		async assess() {
			return { canSave: true };
		}
		async save() {
			this.modified = false;
		}
		async close() {
			mocks.close();
		}
	}
}));
import { acquireOfficeWorkspace, releaseOfficeWorkspace } from './office-workspace';

it('retains hidden drafts, then frees their native session after a managed save', async () => {
	const workspace = await acquireOfficeWorkspace('retained-session.docx');
	workspace.setDraft('Changed');
	releaseOfficeWorkspace(workspace);
	expect(mocks.close).not.toHaveBeenCalled();
	await workspace.saveOriginal();
	expect(mocks.close).toHaveBeenCalledOnce();
	const reopened = await acquireOfficeWorkspace('retained-session.docx');
	expect(reopened).not.toBe(workspace);
	releaseOfficeWorkspace(reopened);
});
