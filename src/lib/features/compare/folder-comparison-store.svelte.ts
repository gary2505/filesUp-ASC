import { tabs } from '$lib/features/tabs/active-tab-store';
import { pickFolder } from '$lib/tauri/file-picker';
import { CompareModeCtrl } from './compare-mode-controller.svelte';
import { createCompareStore } from './compare-store.svelte';

class FolderComparison {
	tabId = $state<string | null>(null);
	left = $state<string | null>(null);
	right = $state<string | null>(null);
	picking = $state(false);
	readonly comparison = createCompareStore();
	readonly rows = new CompareModeCtrl(this.comparison);
	#workspaceId = 0;

	open(left: string | null, right: string | null, tabId: string) {
		this.close();
		this.tabId = tabId;
		this.left = left;
		this.right = right;
		this.scan();
	}

	close() {
		this.#workspaceId += 1;
		this.tabId = null;
		this.left = null;
		this.right = null;
		this.picking = false;
		this.comparison.reset();
		this.rows.resetCompareExpanded();
	}

	async pick(side: 'left' | 'right') {
		if (this.picking) return;
		const workspaceId = this.#workspaceId;
		this.picking = true;
		const path = await pickFolder(this[side === 'left' ? 'right' : 'left']).catch(() => null);
		if (workspaceId !== this.#workspaceId) return;
		this.picking = false;
		if (!path) return;
		this[side] = path;
		this.scan();
	}

	scan() {
		const { left, right } = this;
		if (!left || !right) return;
		void this.comparison.start({
			mode: 'two-way',
			leftPath: left,
			rightPath: right,
			options: { ...this.comparison.options }
		}).catch(() => {});
	}
}

export const folderComparison = new FolderComparison();

tabs.subscribe((list) => {
	const tabId = folderComparison.tabId;
	if (tabId && !list.some((tab) => tab.id === tabId && tab.visible)) folderComparison.close();
});
