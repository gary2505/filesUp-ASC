import { get, writable } from 'svelte/store';
import { PREVIEW_REDO_FILE_CHANGED, PREVIEW_TRASH_ITEM_MISSING, recyclePreviewFile, restorePreviewFile } from '$lib/features/delete/delete-router';
import { getClipboard, removeClipboardItem } from '$lib/features/clipboard/clipboard.store';
import { showSnackbar } from '$lib/features/ui/snackbar.store';
import { uiMessage } from '$lib/features/languages/i18n';
import { dirCache } from '$lib/folderTree/cache/dirCache';
import { deletedItems } from '$lib/shared/deletedItems.store';
import { isAbsolutePath, pathEq } from '$lib/shared/path-id';
import { basename } from '$lib/shared/paths';
import { safeLocalStorageGet, safeLocalStorageSet } from '$lib/shared/safe-storage';
import { createHistory, type HistoryEntry } from '$lib/P3/services/history.service';

type ImageDeleteRecord = { id: string; path: string; trashId: string | null; restoredIdentity?: string | null };
type ImageDeleteEntry = HistoryEntry & { record: ImageDeleteRecord };

const HISTORY_KEY = 'filesup:image-delete-history-v1';
const HISTORY_LIMIT = 50;
const history = createHistory<ImageDeleteEntry>({
	limit: HISTORY_LIMIT,
	initialHistory: loadHistory(),
	keepFailed: (error) => !isExpiredEntry(error)
});
const busy = writable(false);

export const imageTrashHistory = history.historyState;
export const imageTrashBusy = { subscribe: busy.subscribe };

function isImageDeleteRecord(value: unknown): value is ImageDeleteRecord {
	if (!value || typeof value !== 'object') return false;
	const { id, path, trashId, restoredIdentity } = value as Partial<ImageDeleteRecord>;
	return typeof id === 'string' && id.length > 0 &&
		typeof path === 'string' && isAbsolutePath(path) &&
		(trashId === null || (typeof trashId === 'string' && trashId.length > 0)) &&
		(restoredIdentity == null || (typeof restoredIdentity === 'string' && restoredIdentity.length > 0));
}

function loadEntries(records: unknown): ImageDeleteEntry[] {
	return Array.isArray(records)
		? records.slice(-HISTORY_LIMIT).filter(isImageDeleteRecord).map(createImageDeleteEntry)
		: [];
}

function loadHistory() {
	const stored = typeof window === 'undefined' ? null : safeLocalStorageGet<unknown>(HISTORY_KEY, null);
	// The previous format stored only the Undo stack as an array.
	if (Array.isArray(stored)) return { undoStack: loadEntries(stored), redoStack: [] };
	const snapshot: Record<string, unknown> = stored && typeof stored === 'object'
		? stored as Record<string, unknown>
		: {};
	return { undoStack: loadEntries(snapshot.undo), redoStack: loadEntries(snapshot.redo) };
}

function saveHistory() {
	const { undoStack, redoStack } = history.getSnapshot();
	const snapshot = { undo: undoStack.map(({ record }) => record), redo: redoStack.map(({ record }) => record) };
	if (!safeLocalStorageSet(HISTORY_KEY, snapshot)) {
		showSnackbar({
			message: uiMessage('preview.imageTrash.historySaveFailed', 'Could not save image delete history for the next restart.'),
			kind: 'warning'
		});
	}
}

function isExpiredEntry(error: unknown) {
	return error === PREVIEW_TRASH_ITEM_MISSING || error === PREVIEW_REDO_FILE_CHANGED;
}

async function run<T>(action: () => Promise<T>): Promise<T | undefined> {
	if (get(busy)) return;
	busy.set(true);
	try {
		return await action();
	} catch (error) {
		const message = error === PREVIEW_TRASH_ITEM_MISSING
			? uiMessage('preview.imageTrash.missing', 'The image is no longer in the Recycle Bin.')
			: error === PREVIEW_REDO_FILE_CHANGED
				? uiMessage('preview.imageTrash.redoChanged', 'Redo could not verify the restored image.')
				: error instanceof Error ? error.message : String(error);
		showSnackbar({ message, kind: 'error' });
	} finally {
		busy.set(false);
	}
}

export function imageParentFolder(path: string): string {
	const parent = path.replace(/[^\\/]+$/, '');
	return /^[a-z]:[\\/]$|^\/$/i.test(parent) ? parent : parent.replace(/[\\/]+$/, '');
}

function refreshAfterTrashChange(path: string, deleted: boolean) {
	if (deleted) {
		deletedItems.add([path]);
		const item = getClipboard().items.find((item) => pathEq(item.path, path));
		if (item) void removeClipboardItem(item.path).catch(console.error);
	} else {
		deletedItems.remove([path]);
	}
	const parent = imageParentFolder(path);
	dirCache.invalidate(parent);
	window.dispatchEvent(new CustomEvent('filesup:refresh-folders', {
		detail: { folders: [parent], source: 'preview', reason: deleted ? 'image-delete' : 'image-restore' }
	}));
}

function createImageDeleteEntry(record: ImageDeleteRecord): ImageDeleteEntry {
	const { id, path } = record;
	return {
		id, kind: 'delete', summary: basename(path), record,
		apply: async () => {
			if (!record.restoredIdentity) throw PREVIEW_REDO_FILE_CHANGED;
			record.trashId = await recyclePreviewFile(path, record.restoredIdentity);
			record.restoredIdentity = null;
			refreshAfterTrashChange(path, true);
		},
		revert: async () => {
			record.restoredIdentity = await restorePreviewFile(path, record.trashId);
			refreshAfterTrashChange(path, false);
		}
	};
}

export function trashImage(path: string) {
	return run(async () => {
		const id = crypto.randomUUID();
		const trashId = await recyclePreviewFile(path);
		history.pushHistory(createImageDeleteEntry({ id, path, trashId }));
		saveHistory();
		refreshAfterTrashChange(path, true);
		return true;
	});
}

function runHistory(action: typeof history.undoLatest) {
	return run(async () => {
		try {
			const entry = await action();
			if (!entry) return;
			saveHistory();
			return entry.record.path;
		} catch (error) {
			if (isExpiredEntry(error)) saveHistory();
			throw error;
		}
	});
}

export const undoImageTrash = () => runHistory(history.undoLatest);
export const redoImageTrash = () => runHistory(history.redoLatest);
