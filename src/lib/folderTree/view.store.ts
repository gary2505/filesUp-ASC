import { derived, get } from 'svelte/store';
import type { IconSize, ViewMode } from '$lib/folderViews/view.types';
import { createTabPreferenceStore } from './tab-preferences.store';

type ViewState = { mode: ViewMode; size: IconSize };

const DEFAULTS: ViewState = { mode: 'list', size: 'medium' };
const MODES: ViewMode[] = ['grid', 'gallery', 'list', 'details'];
const SIZES: IconSize[] = ['xlarge', 'large', 'medium', 'small'];

function validateViewState(raw: unknown): ViewState {
	if (!raw || typeof raw !== 'object') return DEFAULTS;
	const { mode, size } = raw as ViewState;
	return {
		mode: MODES.includes(mode) ? mode : DEFAULTS.mode,
		size: SIZES.includes(size) ? size : DEFAULTS.size
	};
}

export function createViewStore(key: 'p2ViewState' | 'p3ViewState') {
	const viewState = createTabPreferenceStore(key, DEFAULTS, validateViewState);
	const viewMode = derived(viewState, (state) => state.mode);
	const iconSize = derived(viewState, (state) => state.size);

	function setViewMode(mode: ViewMode) {
		if (!MODES.includes(mode)) return;
		viewState.update((state) => state.mode === mode ? state : { ...state, mode });
	}

	function setIconSize(size: IconSize) {
		if (!SIZES.includes(size)) return;
		viewState.update((state) => state.size === size ? state : { ...state, size });
	}

	return {
		viewState, viewMode, iconSize, setViewMode, setIconSize,
		cycleViewMode(direction: 1 | -1 = 1) {
			const index = MODES.indexOf(get(viewMode));
			setViewMode(MODES[(index + direction + MODES.length) % MODES.length]);
		},
		cycleIconSize(direction: 1 | -1 = 1) {
			const index = SIZES.indexOf(get(iconSize));
			setIconSize(SIZES[(index + direction + SIZES.length) % SIZES.length]);
		}
	};
}
