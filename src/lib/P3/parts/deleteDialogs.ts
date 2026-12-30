import { uiMessage } from '$lib/features/languages/i18n';
/**
 * deleteDialogs.ts
 *
 * Special delete dialogs (e.g., "too large for trash" warning)
 *
 * Note: Standard delete confirmations now use ToastDeleteConfirm.svelte
 */

import { showMessageToast } from '$lib/features/toast/toast-center-store';
import { llog } from '$lib/system/logging/llog';
import type { DeleteSizeInfo } from './folderSizeEstimator';
import { formatBytes } from '$lib/folderTree/properties/folder-scan-service';

export interface TooLargeDialogItemInfo {
	itemCount: number;
	firstName: string | null; // First file or folder name
	isFolder: boolean; // True if first item is a folder
}

/**
 * Show warning dialog when file is too large for trash
 * Returns true if user confirms permanent deletion
 */
export async function showTooLargeForTrashDialog(
	sizeInfo: DeleteSizeInfo,
	itemInfo?: TooLargeDialogItemInfo
): Promise<boolean> {
	return new Promise((resolve) => {
		const sizeStr = formatBytes(sizeInfo.sizeBytes);
		const quotaStr = formatBytes(sizeInfo.quotaBytes);
		const drive = sizeInfo.drivePath || 'this drive';

		// Build dynamic item description
		let itemDescription: string;
		if (itemInfo && itemInfo.itemCount === 1 && itemInfo.firstName) {
			// Single item: '"FolderName" (3.5 GB)'
			itemDescription = `"${itemInfo.firstName}" (${sizeStr})`;
		} else if (itemInfo && itemInfo.itemCount > 1) {
			// Multiple items: 'These items (3.7 GB)'
			itemDescription = `These items (${sizeStr})`;
		} else {
			// Fallback
			itemDescription = `This item (${sizeStr})`;
		}

		const toastId = showMessageToast({
			message: uiMessage("ui.copy.too_large_for_recycle_bin" /* ⚠️ Too large for Recycle Bin */, "⚠️ Too large for Recycle Bin"),
			details: uiMessage("ui.copy.exceeds_the_recycle_bin_limit_on_it_must_be_deleted" /* {value1} exceeds the Recycle Bin limit on {value2} ({value3}). It must be deleted permanently and cannot be restored. To move it to the Recycle Bin, empty the Recycle Bin and try again. */, "{value1} exceeds the Recycle Bin limit on {value2} ({value3}).\nIt must be deleted permanently and cannot be restored.\nTo move it to the Recycle Bin, empty the Recycle Bin and try again.", { value1: (itemDescription), value2: (drive), value3: (quotaStr) }),
			actions: [
				{
					label: uiMessage("common.cancel" /* Cancel */, "Cancel"),
					intent: 'neutral',
					onClick: () => {					
						resolve(false);
					}
				},
				{
					label: uiMessage("ui.foldertree.delete_permanently" /* Delete Permanently */, "Delete Permanently"),
					intent: 'danger',
					onClick: () => {					
						resolve(true);
					}
				}
			],
			timeoutMs: 0,
			dismissible: true, // Allow X button to close
			onDismiss: () => {
				// console.log('[DeleteDialogs] ✕ User dismissed too-large-for-trash dialog');
				resolve(false);
			}
		});
	});
}
