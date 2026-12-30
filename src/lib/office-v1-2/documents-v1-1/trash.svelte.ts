import { PREVIEW_TRASH_ITEM_MISSING, recyclePreviewFile, restorePreviewFile } from '$lib/features/delete/delete-router';
import { isAbsolutePath } from '$lib/shared/path-id';
import { safeLocalStorageGet, safeLocalStorageSet } from '$lib/shared/safe-storage';

type TrashEntry = { path: string; name: string; trashId: string | null };
type TrashChange = { path: string; removed: boolean };
const storageKey = 'filesup-documents-trash';
const historyLimit = 50;

function isTrashEntry(value: unknown): value is TrashEntry {
	if (!value || typeof value !== 'object') return false;
	const { path, name, trashId } = value as Partial<TrashEntry>;
	return typeof path === 'string' && isAbsolutePath(path) && typeof name === 'string' && !!name &&
		(trashId === null || (typeof trashId === 'string' && !!trashId));
}

const saved = safeLocalStorageGet<unknown>(storageKey, null);
let entries = $state.raw(Array.isArray(saved) ? saved.filter(isTrashEntry).slice(-historyLimit) : []);
let change = $state.raw<TrashChange>();
let busy = $state(false);

function saveEntries(next: TrashEntry[]) {
	entries = next;
	safeLocalStorageSet(storageKey, entries);
}

export const documentTrash = {
	get next() { return entries.at(-1); },
	get change() { return change; },
	get busy() { return busy; },
	async remove(path: string, name: string) {
		if (busy) return;
		busy = true;
		try {
			const trashId = await recyclePreviewFile(path);
			saveEntries([...entries, { path, name, trashId }].slice(-historyLimit));
			change = { path, removed: true };
		} finally {
			busy = false;
		}
	},
	async undo() {
		const entry = entries.at(-1);
		if (!entry || busy) return;
		const { path, trashId } = entry;
		busy = true;
		try {
			await restorePreviewFile(path, trashId);
			saveEntries(entries.slice(0, -1));
			change = { path, removed: false };
		} catch (error) {
			if (error === PREVIEW_TRASH_ITEM_MISSING) saveEntries(entries.slice(0, -1));
			throw error;
		} finally {
			busy = false;
		}
	}
};
