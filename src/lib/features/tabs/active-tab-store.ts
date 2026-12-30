import { writable } from 'svelte/store';

export interface Tab {
	id: string;
	title: string;
	prefix?: string;
	layoutType: string;
	visible?: boolean;
}

// Export stores that can be used by other components
export const tabs = writable<Tab[]>([]);
export const activeTabId = writable<string>('');

// Export a derived store for the current active tab
import { derived } from 'svelte/store';
export const activeTab = derived([tabs, activeTabId], ([$tabs, $activeTabId]) =>
	$tabs.find((tab) => tab.id === $activeTabId)
);
