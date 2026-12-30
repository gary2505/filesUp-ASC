import { get } from 'svelte/store';
import { kindOf } from '$lib/P3/Preview/filetypes';
import { p3Actions } from '$lib/P3/Preview/stores/p3.store';
import { isFileOpen, previewWindowsActions } from '$lib/P3/Preview/stores/previewWindows.store';
import { recentHistory } from '$lib/recent/recent-history.service';
import { documentRoute } from './model';

export function openDocumentPreviews(paths: string[]) {
	if (paths.length === 1 && documentRoute(paths[0]) === 'preview' && !get(isFileOpen(paths[0]))) {
		const path = paths[0];
		if (kindOf(path) === 'pdf') p3Actions.openPdfV2(path);
		else p3Actions.openPreview(path, 'documents');
		return;
	}
	p3Actions.setVisible(true);
	for (const path of paths) {
		if (documentRoute(path) !== 'info') recentHistory.recordOpen(path, false);
		previewWindowsActions.open(path, true);
	}
}
