import { get, writable } from 'svelte/store';
import { invoke } from '@tauri-apps/api/core';
import { addToast } from '$lib/features/toast/toast-store';

// 🔍 SEARCH: "dirty files" | "unsaved text edits" - cross-panel unsaved-changes store
// Shared by P2 TreeRow, P3 TreeRow, preview-toolbar (dirty circles) and P3-preview (editor).

/**
 * Normalize path for consistent comparison (same scheme as deletedItems.store.ts)
 */
function normalize(path: string): string {
	// Remove extended path prefix and normalize to lowercase
	return path.replace(/^\\\\\?\\/, '').toLowerCase();
}

export interface DirtyFileEntry {
    /** Managed binary documents must be saved by their native engine, never write_text_file. */
    managed?: boolean;
	/** Display path (original casing, used for saving) */
	path: string;
	/** Current edited text, LF-normalized (CodeMirror internal form) */
	content: string;
	/** Text as originally loaded from disk (raw, may contain \r\n) */
	original: string;
	/** Whether the original file used CRLF line endings */
	hadCrlf: boolean;
}

const _store = writable<Map<string, DirtyFileEntry>>(new Map());
export const savedText = writable<{ path: string; contents: string } | null>(null);
const managedSavers = new Map<string, () => Promise<boolean>>();

// CRITICAL for next agent:
// 1) The dirty cache is the source of truth for unsaved text — reopening/reloading a
//    dirty file must serve `content` from this store, never re-read from disk.
// 2) Save restores CRLF when the original file had it (CodeMirror normalizes to \n;
//    mixed-EOL files get normalized to the dominant ending — acceptable trade-off).
// 3) Always create a new Map on update for Svelte reactivity.
export const dirtyFiles = {
	subscribe: _store.subscribe,

    markManaged: (path: string, save: () => Promise<boolean>) => {
        managedSavers.set(normalize(path), save);
        _store.update((map) => {
            const next = new Map(map);
            next.set(normalize(path), { path, content: '', original: '', hadCrlf: false, managed: true });
            return next;
        });
    },

	/** Get the dirty entry for a path (or null when clean) */
	peek: (path: string): DirtyFileEntry | null => {
		return get(_store).get(normalize(path)) ?? null;
	},

	/** Mark a file dirty (or update its edited content) */
	markDirty: (path: string, content: string, original: string) => {
		_store.update((map) => {
			const next = new Map(map);
			next.set(normalize(path), {
				path,
				content,
				original,
				hadCrlf: /\r\n/.test(original)
			});
			return next;
		});
	},

	/** Check if a path has unsaved changes (set passed in for $derived use) */
	isDirty: (path: string, map: Map<string, DirtyFileEntry>): boolean => {
		return map.has(normalize(path));
	},

	/** Remove the dirty mark (after save, or when edits revert to original) */
	clear: (path: string) => {
        managedSavers.delete(normalize(path));
		_store.update((map) => {
			if (!map.has(normalize(path))) return map;
			const next = new Map(map);
			next.delete(normalize(path));
			return next;
		});
	},

	/**
	 * Save a dirty file to disk without any dialog. Clicking the warning circle
	 * in the folder tree / preview tab calls this. Returns true on success.
	 *
	 * CRITICAL (revision handling): capture the entry snapshot when the save starts.
	 * Edits that arrive DURING the write replace the store entry with a NEW object —
	 * only clear the store when the saved snapshot is still the current one, and when
	 * a newer draft survived, advance its `original` to the written content so its
	 * baseline matches the new disk state (CRLF restore + clean-revert detection stay
	 * correct). Never wipe drafts saved from another pane mid-write.
	 */
	save: async (path: string): Promise<boolean> => {
		const entry = get(_store).get(normalize(path));
		if (!entry) return false;
		if (entry.managed) return managedSavers.get(normalize(path))?.() ?? false;
		const fileName = path.split(/[/\\]/).pop() ?? path;
		try {
			const disk = entry.hadCrlf ? entry.content.replace(/\n/g, '\r\n') : entry.content;
			await invoke('write_text_file', { path: entry.path, contents: disk, original: entry.original });
			savedText.set({ path: entry.path, contents: disk });
			const current = get(_store).get(normalize(path));
			if (current === entry) {
				dirtyFiles.clear(path);
			} else if (current) {
				// A newer draft arrived during the write: keep it, rebase on the new disk state.
				_store.update((map) => {
					const next = new Map(map);
					next.set(normalize(path), { ...current, original: disk, hadCrlf: /\r\n/.test(disk) });
					return next;
				});
			}
			addToast('success', `Saved "${fileName}"`, 2000);
			return true;
		} catch (error) {
			console.warn('[DirtyFiles] Failed to save:', path, error);
			addToast('error', `Failed to save "${fileName}": ${String(error)}`, 5000);
			return false;
		}
	}
};
