/**
 * ====================================================================
 * FILE: src/lib/features/delete/delete-router.ts
 * LINES: ~100
 * USED BY: P1/MyPCPanel, P2/FolderTreePanel, P3/FolderTreePanel
 * PURPOSE: Routes delete operations to old (undo/redo) or new (smart delete) based on isSmartDeleting setting
 * TRIGGER: User presses Delete key or clicks Delete in context menu
 * EVENT FLOW: Panel → router → invoke old/new command → fu:ops:progress events
 * FUNCTIONS: executeDelete, cancelDelete, getTrashRoot
 * CRITICAL: Must preserve old undo/redo when isSmartDeleting=false
 * ====================================================================
 */

import { invoke } from '@tauri-apps/api/core';
import { assertWorkAllowed } from '$lib/system/bug/recovery-state';
import { invokeOp } from '$lib/tauri/invoke-op';

export const PREVIEW_TRASH_ITEM_MISSING = 'preview_trash_item_missing';
export const PREVIEW_REDO_FILE_CHANGED = 'preview_redo_file_changed';

export function recyclePreviewFile(path: string, expectedIdentity?: string): Promise<string | null> {
	assertWorkAllowed();
	return invokeOp<string | null>('recycle_preview_file', { path, expectedIdentity }, {
		opName: 'ops.delete', panel: 'P3'
	}).promise;
}

export function restorePreviewFile(path: string, trashId: string | null): Promise<string | null> {
	assertWorkAllowed();
	return invokeOp<string | null>('restore_from_trash', { paths: [path], trashId, captureIdentity: true }, {
		opName: 'ops.delete', panel: 'P3'
	}).promise;
}

export interface DeleteResult {
	deleted: string[];
	failed: { path: string; code: string; message: string }[];
}

// CRITICAL for next agent: the confirmed mode controls the command for the entire batch.
export async function executeDelete(
	paths: string[],
	options?: { forceDelete?: boolean; jobId?: string }
): Promise<DeleteResult> {
	assertWorkAllowed();
	const jobId = options?.jobId ?? crypto.randomUUID();
	const command = options?.forceDelete ? 'delete_permanent' : 'delete_to_trash';
	return invokeOp<DeleteResult>(command, { paths, jobId }, {
		opName: 'fs.deleteBatch', panel: 'GLOBAL'
	}).promise;
}

export async function cancelDelete(jobId: string): Promise<void> {
	await invoke('cancel_file_operation', { opId: jobId });
}
