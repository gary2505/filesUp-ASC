import { expect, it, vi } from 'vitest';
import { get } from 'svelte/store';

const mocks = vi.hoisted(() => ({
	apply: vi.fn(), surface: vi.fn(), layout: vi.fn(), page: vi.fn(), info: vi.fn(), saved: '',
	pageResult: null as null | Promise<ArrayBuffer>
}));
vi.mock('$lib/shared/dirtyFiles.store', () => ({ dirtyFiles: { markManaged: vi.fn(), clear: vi.fn() } }));
vi.mock('$lib/features/ui/ErrorModal.svelte', () => ({ showErrorModal: vi.fn() }));
vi.mock('./office-typing-trace', () => ({ officeTrace: () => () => {}, officeTracePoint: vi.fn() }));
vi.mock('@tauri-apps/api/window', () => ({ getCurrentWindow: () => ({ onCloseRequested: vi.fn() }) }));
vi.mock('./office-client', () => ({
	OfficeClientError: class extends Error {}, isStaleOfficeRevision: () => false,
	OfficeClient: class {
		bold = false; text = 'Original'; revision = 0; selection = { anchor: { paragraph: 'p1', utf8Offset: 8 }, focus: { paragraph: 'p1', utf8Offset: 8 } };
		async open() { return { info: await this.info() }; }
		async info() {
			mocks.info();
			return { revision: String(this.revision), capabilities: { editText: true, inlineFormat: true }, paragraphCount: 1, format: 'docx', modified: this.revision > 0, exactSourceEligible: this.revision === 0 };
		}
		async blocks() { return [{ id: 'p1', text: this.text, bold: this.bold }]; }
		async paragraphs() { return this.blocks(); }
		async apply(revision: string, command: any) {
			mocks.apply(command);
			expect(revision).toBe(String(this.revision));
			if (['set-inline-format', 'undo', 'redo'].includes(command.type)) {
				this.bold = command.type !== 'undo';
				return { revision: String(++this.revision), changedNodes: ['p1'], selection: this.selection };
			}
			const bytes = new TextEncoder().encode(this.text);
			const start = Math.min(command.selection.anchor.utf8Offset, command.selection.focus.utf8Offset);
			const end = Math.max(command.selection.anchor.utf8Offset, command.selection.focus.utf8Offset);
			this.text = new TextDecoder().decode(bytes.slice(0, start)) + command.text + new TextDecoder().decode(bytes.slice(end));
			const focus = { paragraph: 'p1', utf8Offset: start + new TextEncoder().encode(command.text).length };
			this.selection = { anchor: focus, focus };
			return { revision: String(++this.revision), changedNodes: ['p1'], selection: this.selection };
		}
		async surface(_revision: string, request: any) {
			mocks.surface(request);
			if (request.type === 'selection' && request.selection) this.selection = request.selection;
			if (request.type === 'move') {
				const offset = Math.max(0, this.selection.focus.utf8Offset + (request.direction === 'left' ? -1 : 1));
				const focus = { paragraph: 'p1', utf8Offset: offset };
				this.selection = { anchor: request.extend ? this.selection.anchor : focus, focus };
			}
			return { selection: this.selection, caret: null, highlights: [], selectedText: '', goalX: null };
		}
		async layout() { mocks.layout(); return []; }
		async page() { mocks.page(); return mocks.pageResult ?? new ArrayBuffer(1); }
		async assess() { return { canSave: true }; }
		async save() { mocks.saved = this.text; }
		async close() {}
	}
}));
import { acquireOfficeWorkspace, releaseOfficeWorkspace } from './office-workspace';

async function opened(name: string) {
	const workspace = await acquireOfficeWorkspace(name);
	await workspace.interact({ type: 'selection', selection: null });
	return workspace;
}

it('preserves 150 rapid Unicode inputs exactly and saves only after the complete sequence', async () => {
	const workspace = await opened('rapid-input.docx');
	const sequence = Array.from({ length: 150 }, (_, index) => ['a', 'é', '👩‍💻', '中', ' '][index % 5]);
	mocks.apply.mockClear();
	const edits = sequence.map((text) => workspace.editText(text));
	await workspace.saveOriginal();
	await Promise.all(edits);
	expect(get(workspace.state).paragraphs[0].text).toBe(`Original${sequence.join('')}`);
	expect(mocks.saved).toBe(`Original${sequence.join('')}`);
	expect(mocks.apply).toHaveBeenCalledTimes(60);
	releaseOfficeWorkspace(workspace);
});

it('keeps navigation and deletion in order between typing batches', async () => {
	const workspace = await opened('ordered-input.docx');
	await Promise.all([
		workspace.editText('abc'),
		workspace.interact({ type: 'move', direction: 'left', extend: false, goalX: null }),
		workspace.editText('Z'),
		workspace.deleteText('left'),
		workspace.editText('!')
	]);
	expect(get(workspace.state).paragraphs[0].text).toBe('Originalab!c');
});

it('applies input while a previous PNG is still rendering and rejects that stale frame', async () => {
	const workspace = await opened('render-priority.docx');
	let finish!: (bytes: ArrayBuffer) => void;
	mocks.pageResult = new Promise((resolve) => { finish = resolve; });
	const revision = get(workspace.state).info!.revision;
	const epoch = get(workspace.state).epoch;
	const rendering = workspace.renderPage(epoch, revision, 0);
	await vi.waitFor(() => expect(mocks.page).toHaveBeenCalled());
	await workspace.editText('new');
	expect(get(workspace.state).paragraphs[0].text).toBe('Originalnew');
	finish(new ArrayBuffer(1));
	expect(await rendering).toBeNull();
	mocks.pageResult = null;
});

it('does no document refresh, layout, rendering or editing for caret navigation', async () => {
	const workspace = await opened('navigation.docx');
	for (const spy of [mocks.apply, mocks.layout, mocks.page, mocks.info]) spy.mockClear();
	for (const direction of ['up', 'down', 'pageUp', 'pageDown', 'lineStart', 'lineEnd'] as const) {
		await workspace.interact({ type: 'move', direction, extend: false, goalX: null });
	}
	await workspace.interact({ type: 'hit-test', page: 0, x: 10, y: 10, clicks: 1, extend: false });
	for (const spy of [mocks.apply, mocks.layout, mocks.page, mocks.info]) expect(spy).not.toHaveBeenCalled();
	expect(get(workspace.state).info!.revision).toBe('0');
});

it('preserves a reversed selection through formatting and uses workspace undo and redo', async () => {
	const workspace = await opened('helper-history.docx');
	const start = { paragraph: 'p1', utf8Offset: 0 };
	const end = { paragraph: 'p1', utf8Offset: 8 };
	const selection = { anchor: end, focus: start };
	const surface = await workspace.interact({ type: 'selection', selection });
	await workspace.selectionAction(surface, 'bold', { start, end }, true);
	expect(get(workspace.state).surface?.selection).toEqual(selection);
	expect(mocks.apply).toHaveBeenLastCalledWith({ type: 'set-inline-format', range: { start, end }, format: { bold: true, italic: null } });
	await workspace.selectionAction(surface, 'delete', { start, end }, false);
	expect(get(workspace.state).paragraphs[0].text).toBe('Original');
	await workspace.history('undo');
	expect(get(workspace.state).paragraphs[0]).toMatchObject({ bold: false });
	await workspace.history('redo');
	expect(get(workspace.state).paragraphs[0]).toMatchObject({ bold: true });
	releaseOfficeWorkspace(workspace);
});
