import { uiMessage } from '$lib/features/languages/i18n';
/**
 * Used by: FolderTreePanel.svelte
 * Purpose: Provides error handling and validation utilities for new folder/file creation operations
 * Trigger: User creates new folder or file via context menu or keyboard shortcut
 * Event Flow: Creation attempt → handleCreationResult validates response → alertMissingSelection if no target folder → window.alert on errors → return result or null
 * Functions: alertMissingSelection() - alerts when no folder selected, handleCreationResult(result, context) - validates and handles creation responses
 */

import type { NewItemCreateResult } from '$lib/services/NewItemService';
export function alertMissingSelection(): void {
	window.alert(uiMessage("ui.copy.select_a_folder_before_creating_new_items" /* Select a folder before creating new items. */, "Select a folder before creating new items."));
}

export function handleCreationResult(
	result: NewItemCreateResult | null | undefined,
	context: 'folder' | 'file'
): NewItemCreateResult | null {
	if (!result) {
		window.alert(uiMessage("ui.copy.could_not_create" /* Could not create {value1}. */, "Could not create {value1}.", { value1: (context === 'folder' ? 'folder' : 'file') }));
		return null;
	}

	if (!result.success) {
		const message = result.errorMessage?.trim();
		if (message) {
			window.alert(message);
		} else {
			window.alert(uiMessage("ui.copy.could_not_create" /* Could not create {value1}. */, "Could not create {value1}.", { value1: (context === 'folder' ? 'folder' : 'file') }));
		}
		return null;
	}

	if (!result.path) {
		window.alert(uiMessage("ui.copy.creation_succeeded_but_returned_no_path" /* Creation succeeded but returned no path. */, "Creation succeeded but returned no path."));
		return null;
	}

	return result;
}
