// src/lib/global-search-v1/project-root.ts
// Nearest enclosing project root for the 0-result wider search: walk up from the
// searched folder to the first folder containing `.git`. `list_dir` needs
// showDotFolders — the shared listDir() helper defaults dots off.

import { dynamicInvoke } from '$lib/tauri/fs';
import type { FileItem } from '$lib/shared/core-types';
import { dirOf } from './path-utils';

export async function findProjectRoot(start: string): Promise<string | null> {
	let dir = start;
	for (let depth = 0; depth < 16; depth++) {
		try {
			const items = await dynamicInvoke<FileItem[]>('list_dir', { path: dir, showDotFolders: true });
			if (items.some((it) => it.name === '.git')) return dir;
		} catch {
			return null; // unreadable ancestor — no widening, the "no results" state stands
		}
		const parent = dirOf(dir);
		if (!parent || parent === dir) return null;
		dir = parent;
	}
	return null;
}
