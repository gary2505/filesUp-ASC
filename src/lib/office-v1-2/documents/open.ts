import { get } from 'svelte/store';
import { kindOf } from '$lib/P3/Preview/filetypes';
import { p3Actions } from '$lib/P3/Preview/stores/p3.store';
import { isFileOpen, previewWindowsActions } from '$lib/P3/Preview/stores/previewWindows.store';
import type { DropWorkspace } from '$lib/features/sidepanel/p0-panels.svelte';
import { recentHistory } from '$lib/recent/recent-history.service';
import { documentRoute } from './model';

export type DocumentPreviewTarget = 'panel' | 'window';

export function openDocumentPreview(path: string, source: DropWorkspace = 'documents') {
	if (kindOf(path) === 'pdf') p3Actions.openPdfV2(path, source);
	else p3Actions.openPreview(path, source);
}

export function openDocumentPreviews(paths: string[], previewInWindow = false, source: DropWorkspace = 'documents') {
	if (!previewInWindow && paths.length === 1 && documentRoute(paths[0]) === 'preview' && !get(isFileOpen(paths[0]))) {
		openDocumentPreview(paths[0], source);
		return;
	}
	if (!previewInWindow) p3Actions.setVisible(true);
	const workspace = previewInWindow ? 'documents' : 'explorer';
	for (const path of paths) {
		if (!previewInWindow && documentRoute(path) !== 'info') recentHistory.recordOpen(path, false);
		previewWindowsActions.open(path, !previewInWindow, workspace, previewInWindow ? undefined : source);
	}
}
