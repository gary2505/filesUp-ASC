// src/lib/global-search-v1/seed-path.ts
// Default "Search folder" for the Global Search popup (fix #1): the ACTIVE panel's
// current path — P1 → its current tree path, P2 → its current path, P3 → its folder
// path falling back to P2. Never a hardcoded drive root; an empty result means the
// caller should auto-open the folder picker.

import { get } from 'svelte/store';
import { activeTabId } from '$lib/features/tabs/active-tab-store';
import { tabPathsActions } from '$lib/features/tabs/tab-paths.store';
import { currentPanelFocus } from '$lib/features/tabs/active-panel-store';

export function seedFromActivePanel(): string {
	const tabId = get(activeTabId);
	const paths = tabPathsActions.getPaths(tabId);
	if (!paths) return '';
	const focus = get(currentPanelFocus);
	const p2 = paths.p2Path || '';
	if (focus === 'P1') return paths.p1Path || p2;
	if (focus === 'P3') return paths.p3Path || p2;
	return p2;
}
