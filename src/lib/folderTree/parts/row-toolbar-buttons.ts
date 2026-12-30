import type { InlineToolbarAction } from '$lib/stores/inlineToolbar.store';

export interface RowToolbarButton<Action extends InlineToolbarAction | 'hide' = InlineToolbarAction | 'hide'> {
	action: Action;
	icon: string;
	labelKey: string;
	label: string;
}

export const rowToolbarButtons: RowToolbarButton<InlineToolbarAction>[] = [
	{ action: 'copy', icon: '📋', labelKey: 'gs.menu.copy' /* Copy */, label: 'Copy' },
	{ action: 'cut', icon: '✂️', labelKey: 'gs.menu.cut' /* Cut */, label: 'Cut' },
	{ action: 'rename', icon: '✏️', labelKey: 'ui.common.rename' /* Rename */, label: 'Rename' },
	{ action: 'delete', icon: '🗑️', labelKey: 'common.delete' /* Delete */, label: 'Delete' },
	{ action: 'bookmark', icon: '⭐', labelKey: 'ui.foldertree.add_to_bookmarks' /* Add to Bookmarks */, label: 'Add to Bookmarks' }
];

export const hideRowToolbarButton: RowToolbarButton<'hide'> = {
	action: 'hide',
	icon: 'x',
	labelKey: 'ui.foldertree.hide_primary_icon' /* Hide primary icon */,
	label: 'Hide primary icon'
};
