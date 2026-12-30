// @vitest-environment jsdom
import { beforeEach, expect, it, vi } from 'vitest';
import { openDocumentPreviews } from '$lib/office-v1-2/documents/open';
import { p3Actions, p3SessionReady } from './p3.store';

vi.mock('$lib/settings/registry', () => ({
	preview: { loadSession: async () => ({}), saveSession: vi.fn() }
}));
vi.mock('$lib/recent/recent-history.service', () => ({ recentHistory: { recordOpen: vi.fn() } }));
vi.mock('@tauri-apps/api/core', async (importOriginal) => ({
	...await importOriginal<typeof import('@tauri-apps/api/core')>(),
	invoke: vi.fn().mockResolvedValue({ size: 1 })
}));

beforeEach(async () => {
	await p3SessionReady;
	p3Actions.reset();
});

it.each(['notes.txt', 'notes.pdf', 'notes.docx', 'notes.odt'])(
	'keeps the Documents origin when opening %s',
	(file) => {
		const path = `C:/Documents/${file}`;
		openDocumentPreviews([path]);
		expect(p3Actions.getState()).toMatchObject({ previewPath: path, previewSource: 'documents' });
	}
);

it('restores a hidden P3 on Back and allows the same P2 file to reopen immediately', () => {
	const path = 'C:/Documents/p2-notes.txt';
	p3Actions.setVisible(false);
	p3Actions.openPreview(path, 'P2');
	p3Actions.closePreview({ restoreVisibility: true });
	expect(p3Actions.getState()).toMatchObject({ previewPath: null, previewSource: null, visible: false });

	p3Actions.openPreview(path, 'P2');
	expect(p3Actions.getState()).toMatchObject({ previewPath: path, previewSource: 'P2', visible: true });
});

it('reveals the existing P3 folder after returning from a P2 preview', () => {
	const currentPath = 'C:/Existing';
	p3Actions.openFolder(currentPath);
	p3Actions.openPreview('C:/Documents/p2-other.txt', 'P2');
	p3Actions.closePreview({ restoreVisibility: true });
	expect(p3Actions.getState()).toMatchObject({ currentPath, panelMode: 'browse', previewPath: null, visible: true });
});
