import { createViewStore } from '$lib/folderTree/view.store';

export type { ViewMode, IconSize } from '$lib/folderViews/view.types';

export const {
	viewState, viewMode, iconSize, setViewMode, setIconSize, cycleViewMode, cycleIconSize
} = createViewStore('p3ViewState');
