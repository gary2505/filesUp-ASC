import { afterEach, expect, it, vi } from 'vitest';
import { get } from 'svelte/store';
import type { SaveRequest } from './office-types';

const calls = vi.hoisted(() => ({
	assess: vi.fn(),
	save: vi.fn(),
	modified: false,
	canSave: true
}));
vi.mock('$lib/shared/dirtyFiles.store', () => ({
	dirtyFiles: { markManaged: vi.fn(), clear: vi.fn() }
}));
vi.mock('$lib/features/ui/ErrorModal.svelte', () => ({ showErrorModal: vi.fn() }));
vi.mock('@tauri-apps/api/window', () => ({
	getCurrentWindow: () => ({ onCloseRequested: vi.fn() })
}));
vi.mock('./office-client', () => ({
	OfficeClientError: class extends Error {
		code: string;
		constructor(error: { code: string; message: string }) {
			super(error.message);
			this.code = error.code;
		}
	},
	isStaleOfficeRevision: () => false,
	OfficeClient: class {
		async open(path: string) {
			return { info: { ...await this.info(), format: path.endsWith('.odt') ? 'odt' : 'docx' } };
		}
		async info() {
			return {
				revision: '1',
				format: 'docx',
				capabilities: { editText: true },
				paragraphCount: 1,
				modified: calls.modified,
				exactSourceEligible: !calls.modified
			};
		}
		async surface() { return { selectedText: 'Original' }; }
		async apply() { throw new Error('Unexpected edit'); }
		async blocks() {
			return [{ id: 'p1', text: 'Original' }];
		}
		async paragraphs() {
			return this.blocks();
		}
		async assess(request: SaveRequest) {
			calls.assess(request);
			return {
				canSave: calls.canSave,
				assessmentId: 'verified-output',
				findings: calls.canSave ? [] : [{ kind: 'risk', message: 'Unsupported source boundary' }]
			};
		}
		async save(request: SaveRequest, authorization: unknown) {
			calls.save(request, authorization);
		}
		async close() {}
	}
}));
import { OfficeWorkspace } from './office-workspace';

afterEach(() => {
	calls.assess.mockClear();
	calls.save.mockReset();
	calls.modified = false;
	calls.canSave = true;
});

it('defers moving ODT pages until paste and leaves the source untouched on clipboard failure', async () => {
	const workspace = new OfficeWorkspace('cut.odt');
	await workspace.ready;
	const apply = vi.spyOn(workspace.client, 'apply');
	const surface = vi.spyOn(workspace.client, 'surface');
	const epoch = get(workspace.state).epoch;
	surface.mockRejectedValueOnce(new Error('Clipboard unavailable'));
	await expect(workspace.pageAction('cut', [0], '1', epoch)).rejects.toThrow('Clipboard unavailable');
	expect(get(workspace.pageClipboard)).toBeNull();
	await workspace.pageAction('cut', [0], '1', epoch);
	expect(surface).toHaveBeenLastCalledWith('1', { type: 'copy-pages', pages: [0], cut: true });
	expect(get(workspace.pageClipboard)?.kind).toBe('cut');
	expect(apply).not.toHaveBeenCalled();
});

it('uses the same preserving policy for an edited DOCX original and copy', async () => {
	calls.modified = true;
	const workspace = new OfficeWorkspace('same-policy.docx');
	await workspace.ready;
	await workspace.saveOriginal();
	const { request, assessment } = await workspace.assessCopy('copy.docx', 'docx');
	expect(calls.assess.mock.calls.map(([request]) => request.policy)).toEqual([
		'preserve-when-safe',
		'preserve-when-safe'
	]);
	await workspace.saveCopy(request, assessment, false);
	expect(calls.save.mock.calls[1]).toEqual([
		request,
		{ assessmentId: 'verified-output', acceptKnownLosses: false }
	]);
});

it('uses exact retained bytes for a no-op DOCX copy, including signed sources', async () => {
	const workspace = new OfficeWorkspace('exact-copy.docx');
	await workspace.ready;
	expect((await workspace.assessCopy('exact.docx', 'docx')).request.policy).toBe(
		'exact-if-unchanged'
	);
});

it('keeps reconstruction behind explicit semantic export', async () => {
	calls.modified = true;
	const workspace = new OfficeWorkspace('explicit.docx');
	await workspace.ready;
	expect((await workspace.assessCopy('copy.docx', 'docx', true)).request.policy).toBe('semantic');
});

it('does not retry a refused original save through a rebuilding exporter', async () => {
	calls.modified = true;
	calls.canSave = false;
	const workspace = new OfficeWorkspace('refused.docx');
	await workspace.ready;
	await expect(workspace.saveOriginal()).rejects.toThrow('Unsupported source boundary');
	expect(calls.assess).toHaveBeenCalledOnce();
	expect(calls.save).not.toHaveBeenCalled();
	expect(get(workspace.state).info?.modified).toBe(true);
	expect(get(workspace.state).busy).toBe(false);
	workspace.setDraft('Still editable');
	expect(get(workspace.state).draft).toBe('Still editable');
});
