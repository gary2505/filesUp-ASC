import { uiMessage } from '$lib/features/languages/i18n';
// 🔍 SEARCH: "command palette store" | "db1hub commands" | "CommandItem"
// CRITICAL for next agent: commands are built dynamically at open time from live stores

import { writable, get } from 'svelte/store';
import type { PackId } from '../types/db1hub.types';
import { connections, activeConnection } from './connection.store';
import { queryHistory } from './query-lab.store';

export interface CommandItem {
	id: string;
	label: string;
	description?: string;
	category: 'Pack' | 'Connection' | 'Query' | 'Action';
	icon?: string;
	action: () => void;
}

export const cmdOpen    = writable(false);
export const cmdQuery   = writable('');
export const cmdItems   = writable<CommandItem[]>([]);
export const cmdCursor  = writable(0);

// 🔍 SEARCH: command palette build commands from live store data
export function openCommandPalette(
	onPackChange: (p: PackId) => void,
	onClose: () => void
): void {
	const allConnections = get(connections);
	const history        = get(queryHistory).slice(0, 8);

	const packEntries: { id: PackId; label: string; icon: string }[] = [
		{ id: 'dashboard',    label: uiMessage("ui.copy.dashboard" /* Dashboard */, "Dashboard"),         icon: '⊞' },
		{ id: 'query-lab',    label: uiMessage("ui.copy.query_lab" /* Query Lab */, "Query Lab"),         icon: '▶' },
		{ id: 'schema',       label: uiMessage("ui.copy.schema_inspector" /* Schema Inspector */, "Schema Inspector"),  icon: '⬡' },
		{ id: 'infra-monitor',label: uiMessage("ui.db1hub.infra_monitor" /* Infra Monitor */, "Infra Monitor"),     icon: '◈' },
		{ id: 'migration',    label: uiMessage("ui.db1hub.migration_studio" /* Migration Studio */, "Migration Studio"),  icon: '⇌' },
		{ id: 'cluster',      label: uiMessage("ui.db1hub.cluster_manager" /* Cluster Manager */, "Cluster Manager"),   icon: '✦' },
		{ id: 'ai-panel',     label: uiMessage("ui.db1hub.ai_agent" /* AI Agent */, "AI Agent"),          icon: '✧' },
		{ id: 'settings',     label: uiMessage("ui.copy.settings" /* Settings */, "Settings"),          icon: '⚙' },
	];

	const items: CommandItem[] = [
		// Packs
		...packEntries.map((p) => ({
			id:          `pack:${p.id}`,
			label:       p.label,
			description: uiMessage("ui.copy.open_ctrl" /* Open {value1} (Ctrl+{value2}) */, "Open {value1} (Ctrl+{value2})", { value1: (p.label), value2: (packEntries.indexOf(p) + 1) }),
			category:    'Pack' as const,
			icon:        p.icon,
			action: () => { onPackChange(p.id); onClose(); },
		})),

		// Connections
		...allConnections.map((c) => ({
			id:          `conn:${c.id}`,
			label:       c.label,
			description: `${c.driver} · ${c.host}:${c.port} / ${c.database}`,
			category:    'Connection' as const,
			icon:        c.status === 'connected' ? '🟢' : '⚫',
			action: () => {
				import('../connection-hub/connection-hub.service').then(({ setActiveConnection }) => {
					setActiveConnection(c.id);
				});
				onClose();
			},
		})),

		// Recent queries
		...history.map((h) => ({
			id:          `query:${h.id}`,
			label:       h.sql.slice(0, 60).replace(/\s+/g, ' ').trim() + (h.sql.length > 60 ? '…' : ''),
			description: uiMessage("ui.copy.rows_ms" /* {value1} rows · {value2}ms */, "{value1} rows · {value2}ms", { value1: (h.rowCount), value2: (h.durationMs) }),
			category:    'Query' as const,
			icon:        '⏱',
			action: () => {
				window.dispatchEvent(new CustomEvent('db1hub:load-query', { detail: h.sql }));
				onPackChange('query-lab');
				onClose();
			},
		})),

		// Actions
		{
			id:          'action:clear-history',
			label:       uiMessage("ui.copy.clear_query_history" /* Clear Query History */, "Clear Query History"),
			description: uiMessage("ui.copy.remove_all_saved_query_history" /* Remove all saved query history */, "Remove all saved query history"),
			category:    'Action',
			icon:        '✕',
			action: () => {
				import('./query-lab.store').then(({ clearHistory }) => clearHistory());
				onClose();
			},
		},
		{
			id:          'action:focus-mode',
			label:       uiMessage("ui.copy.toggle_focus_mode" /* Toggle Focus Mode */, "Toggle Focus Mode"),
			description: uiMessage("ui.copy.hide_all_chrome_just_the_workspace_ctrl_shift_f" /* Hide all chrome, just the workspace (Ctrl+Shift+F) */, "Hide all chrome, just the workspace (Ctrl+Shift+F)"),
			category:    'Action',
			icon:        '⊡',
			action: () => {
				import('./panel-layout.store').then(({ toggleFocusMode }) => toggleFocusMode());
				onClose();
			},
		},
		{
			id:          'action:toggle-p3',
			label:       uiMessage("ui.copy.toggle_preview_panel" /* Toggle Preview Panel */, "Toggle Preview Panel"),
			description: uiMessage("ui.copy.show_hide_p3_context_panel" /* Show/hide P3 context panel */, "Show/hide P3 context panel"),
			category:    'Action',
			icon:        '◫',
			action: () => {
				import('./panel-layout.store').then(({ toggleP3 }) => toggleP3());
				onClose();
			},
		},
		{
			id:          'action:shortcut-help',
			label:       uiMessage("ui.db1hub.keyboard_shortcuts" /* Keyboard Shortcuts */, "Keyboard Shortcuts"),
			description: uiMessage("ui.copy.show_all_keyboard_shortcuts_ctrl" /* Show all keyboard shortcuts (Ctrl+/) */, "Show all keyboard shortcuts (Ctrl+/)"),
			category:    'Action',
			icon:        '?',
			action: () => {
				window.dispatchEvent(new CustomEvent('db1hub:show-shortcuts'));
				onClose();
			},
		},
	];

	cmdItems.set(items);
	cmdQuery.set('');
	cmdCursor.set(0);
	cmdOpen.set(true);
}

export function closeCommandPalette(): void {
	cmdOpen.set(false);
	cmdQuery.set('');
}

export function getFiltered(items: CommandItem[], query: string): CommandItem[] {
	if (!query.trim()) return items;
	const q = query.toLowerCase();
	return items.filter(
		(i) => i.label.toLowerCase().includes(q) || i.description?.toLowerCase().includes(q) || i.category.toLowerCase().includes(q)
	);
}
