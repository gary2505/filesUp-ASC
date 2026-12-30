// @vitest-environment jsdom
import { expect, it, vi } from 'vitest';
import { DocumentDrafts } from './drafts.svelte';

const native = vi.hoisted(() => ({
	call: vi.fn(),
	error: vi.fn(),
	close: vi.fn(),
	listen: vi.fn()
}));

vi.mock('@tauri-apps/api/core', () => ({ isTauri: () => true }));
vi.mock('@tauri-apps/api/window', () => ({
	getCurrentWindow: () => ({ onCloseRequested: native.listen, close: native.close })
}));
vi.mock('$lib/tauri/invoke-op', () => ({
	invokeOp: (command: string, args: unknown) => ({ promise: native.call(command, args) })
}));
vi.mock('$lib/features/ui/ErrorModal.svelte', () => ({ showErrorModal: native.error }));
vi.mock('$lib/features/languages/i18n', () => ({
	uiMessage: (_key: string, fallback: string, values?: { number: number }) =>
		values ? fallback.replace('{number}', String(values.number)) : fallback
}));
vi.mock('../office-workspace', () => ({ OfficeWorkspace: vi.fn() }));

it('recovers separate drafts in tab order and removes backups after permanent save or discard', async () => {
	const backups = new Map<string, { text: string; metadata: { id: string } }>();
	const saved = new Map<string, string>();
	let destination: string | null = null;
	native.call.mockImplementation(async (command, args) => {
		switch (command) {
			case 'list_document_drafts': return { drafts: [...backups.values()], damaged: [] };
			case 'backup_document_draft':
				backups.set(args.metadata.id, { metadata: args.metadata, text: args.text });
				return;
			case 'pick_document_save': return destination;
			case 'save_document_draft_file':
				saved.set(args.destination, args.text);
				return;
			case 'remove_document_draft':
				backups.delete(args.id);
				return;
			default: throw new Error(command);
		}
	});

	const first = new DocumentDrafts();
	await first.create('txt');
	await first.create('md');
	await first.create('js');
	const [text, markdown, blank] = first.tabs;
	expect(first.tabs.map(({ name }) => name)).toEqual(['Untitled 1', 'Untitled 2', 'Untitled 3']);
	expect(native.call.mock.calls.map(([command]) => command)).toEqual(['list_document_drafts']);
	text.setText('First document', false);
	markdown.setText('# Second document', true);
	first.reorder([markdown.id, blank.id, text.id]);
	first.select(text.id);
	expect(await first.flush()).toBe(true);
	expect(backups.size).toBe(2);

	const reopened = new DocumentDrafts();
	await reopened.initialize();
	expect(reopened.tabs.map(({ id, text, format }) => [id, text, format])).toEqual([
		[markdown.id, '# Second document', 'md'],
		[blank.id, '', 'js'],
		[text.id, 'First document', 'txt']
	]);
	expect(reopened.active).toBe(text.id);
	const [restoredMarkdown, restoredBlank, restoredText] = reopened.tabs;
	expect(await restoredText.save(null)).toBeNull();
	expect(backups.has(text.id)).toBe(true);

	destination = 'C:/Documents/Draft.txt';
	expect(await restoredText.save(null)).toBe(destination);
	expect(saved.get(destination)).toBe('First document');
	await reopened.close(restoredText);
	await reopened.close(restoredMarkdown);
	await reopened.close(restoredBlank);
	expect(backups.size).toBe(0);
	const finalSession = new DocumentDrafts();
	await finalSession.initialize();
	expect(finalSession.tabs).toEqual([]);
});
