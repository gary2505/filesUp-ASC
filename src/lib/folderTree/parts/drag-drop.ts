/**
 * This is src/lib/folderTree/parts/drag-drop.ts
 * Used by: src/lib/app/main.ts, src/lib/P1/MyPCPanel.svelte, src/lib/P1/PinnedFoldersSection.svelte,
 *          src/lib/folderTree/parts/tree-row.svelte, src/lib/P2/FolderTreePanel.svelte,
 *          src/lib/P2/parts/folderTreePanelDragDrop.ts, src/lib/P3/FolderTreePanel.svelte | NOT USED (none)
 * Purpose: Shared payload helpers for dragging FilesUP items (rows, tiles, tree nodes) across P1/P2/P3,
 *          plus the app-wide guard against drops from outside the app
 * Trigger: Imported by row/tile/tree drag handlers and by the panels after a drop;
 *          installForeignDropGuard() runs once at app start
 * Event Flow: dragstart setDragPaths → dragover hasDragPaths/acceptDragOver → drop getDragPaths/validDropSources
 *             → panel executes the drop (P2 paste chain, P1/P3 fileOperations) → announceDropFolders → filesup:refresh-folders
 * List of functions: setDragPaths, getDragPaths, hasDragPaths, acceptDragOver, clearDragOver, parentFolder,
 *                    validDropSources, announceDropFolders, installForeignDropGuard
 * Critical: The drag only carries paths; the panel that receives the drop executes it.
 *           dragover cannot read drag data (only its types), so use hasDragPaths there.
 *           tauri.conf.json main window MUST keep dragDropEnabled false or no dragover/drop ever
 *           reaches the page on Windows (wry swaps the WebView2 drop target for a files-only one).
 */

/** Ctrl = copy, plain drag = move (same contract on every drop handler). */
export type DropOperation = 'copy' | 'move';

export interface DropItemsDetail {
	sourcePaths: string[];
	targetPath: string;
	operation: DropOperation;
}

const DRAG_MIME = 'application/x-filesup-paths';

/** Start a drag that carries `paths`. Must run synchronously inside dragstart. */
export function setDragPaths(e: DragEvent, paths: string[]): void {
	e.dataTransfer?.setData(DRAG_MIME, JSON.stringify(paths));
	if (e.dataTransfer) e.dataTransfer.effectAllowed = 'copyMove';
}

/** Paths carried by the drag, or null when it is not a FilesUP item drag. */
export function getDragPaths(e: DragEvent): string[] | null {
	const raw = e.dataTransfer?.getData(DRAG_MIME);
	if (!raw) return null;
	try {
		const paths: unknown = JSON.parse(raw);
		return Array.isArray(paths) ? paths.filter((p): p is string => typeof p === 'string') : null;
	} catch {
		return null;
	}
}

/** dragover cannot read drag data, only its types. */
export function hasDragPaths(e: DragEvent): boolean {
	return Array.from(e.dataTransfer?.types ?? []).includes(DRAG_MIME);
}

/** A preview target opens files in place. It never moves or copies them on disk. */
export function acceptPreviewDrag(e: DragEvent): boolean {
	if (!hasDragPaths(e)) return false;
	e.preventDefault();
	if (e.dataTransfer) e.dataTransfer.dropEffect = 'copy';
	return true;
}

/** Accept a FilesUP drag over a folder. */
export function acceptDragOver(e: DragEvent): void {
	e.preventDefault();
	if (e.dataTransfer) e.dataTransfer.dropEffect = e.ctrlKey ? 'copy' : 'move';
}

export function clearDragOver(e: DragEvent): void {
	(e.currentTarget as HTMLElement | null)?.classList.remove('drag-over');
}

const norm = (p: string) => p.replace(/\//g, '\\').replace(/\\+$/, '').toLowerCase();

/** Parent folder of a path; "C:\file" keeps its root slash ("C:\"), unlike a naive lastIndexOf cut. */
export function parentFolder(path: string): string {
	const p = path.replace(/\//g, '\\').replace(/\\+$/, '');
	const idx = p.lastIndexOf('\\');
	if (idx < 0) return '';
	return idx === 2 && p[1] === ':' ? p.slice(0, 3) : p.slice(0, idx);
}

/**
 * Sources that can be dropped into `targetPath`: never the target itself or a parent of it,
 * and a move never re-drops an item onto the folder it already lives in (accidental same-folder drop).
 */
export function validDropSources(
	sourcePaths: string[],
	targetPath: string,
	operation: DropOperation
): string[] {
	const target = norm(targetPath);
	return sourcePaths.filter((src) => {
		const source = norm(src);
		if (source === target || target.startsWith(source + '\\')) return false;
		return operation !== 'move' || norm(parentFolder(src)) !== target;
	});
}

/**
 * Tell the panels which folders changed after a drop so every view showing one of them reloads
 * (filesup:refresh-folders, tagged with the dropping panel). Returns those folders: on a move the
 * folders the items left, plus the target unless the dropping panel already reloaded its own view
 * of it (`includeTarget` false: P2's paste chain does that).
 */
export function announceDropFolders(
	detail: DropItemsDetail,
	source: string,
	includeTarget = true
): string[] {
	const folders = detail.operation === 'move' ? detail.sourcePaths.map(parentFolder) : [];
	if (includeTarget) folders.push(detail.targetPath);
	const changed = [...new Set(folders)];
	if (!changed.length) return changed;
	window.dispatchEvent(
		new CustomEvent('filesup:refresh-folders', {
			detail: { folders: changed, source }
		})
	);
	return changed;
}

/**
 * App-wide guard, installed once from $lib/app/main. In-app drag-and-drop needs Tauri's native
 * drag-drop switched off (dragDropEnabled in tauri.conf.json) on Windows, which lets the webview
 * see drags from outside the app again — and a dropped file or URL would navigate the webview away
 * from the app. Only FilesUP item drags may land; anything else has no default action.
 */
export function installForeignDropGuard(): void {
	const guard = (e: DragEvent) => {
		if (!hasDragPaths(e)) e.preventDefault();
	};
	window.addEventListener('dragover', guard);
	window.addEventListener('drop', guard);
}
