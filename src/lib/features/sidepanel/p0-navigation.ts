import { get } from 'svelte/store';
import { activeTab, tabs } from '$lib/features/tabs/active-tab-store';
import { updateActiveTab } from '$lib/features/settings/settings-store';
import { panelVisibilityActions, p1Visible } from '$lib/stores/panelVisibility.store';
import { p2ModeActions } from '$lib/stores/p2Mode.store';

export function findTopTab(layoutType: string) {
	const current = get(activeTab);
	if (current?.layoutType === layoutType) return current;
	const matches = get(tabs).filter((tab) => tab.layoutType === layoutType);
	return matches.find((tab) => tab.visible) ?? matches[0];
}

export async function toggleExplorer(): Promise<void> {
	const layout = get(activeTab)?.layoutType;
	if (layout === 'transfer' || layout === 'fileDiff' || layout === 'dbhub' || layout === 'services' || layout === 'clear') {
		const explorer = findTopTab('explorer');
		if (!explorer) return;
		await updateActiveTab(explorer.id);
		p2ModeActions.setFilesMode();
		if (!get(p1Visible)) panelVisibilityActions.toggleP1();
		return;
	}

	p2ModeActions.setFilesMode();
	panelVisibilityActions.toggleP1();
}
