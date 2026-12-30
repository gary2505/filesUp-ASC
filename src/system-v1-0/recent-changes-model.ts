import { formatBytes } from '$lib/shared/format';
import { nativeSystemMessage } from './native-messages';

const categories = {
	disk: 'storage',
	folder: 'storage',
	'startup-added': 'startup',
	'startup-removed': 'startup',
	'startup-enabled': 'startup',
	'startup-disabled': 'startup',
	'app-installed': 'apps',
	'app-updated': 'apps',
	'app-removed': 'apps',
	cleanup: 'cleanup',
	'browser-cleanup': 'cleanup',
	recycled: 'cleanup'
} as const;

export type ChangeKind = keyof typeof categories;

export interface ChangeEvent {
	kind: ChangeKind;
	at: number;
	since: number | null;
	subject: string;
	detail: string | null;
	bytes: number;
	items: number | null;
}

export interface RecentChangesReport {
	events: ChangeEvent[];
	checkedAt: number | null;
	warnings: string[];
}

export type DatePreset = 'today' | 'week' | 'month' | 'custom';

export const datePresets = [
	{ id: 'today', labelKey: 'system.today' /* Today */ },
	{ id: 'week', labelKey: 'system.last_7_days' /* Last 7 days */ },
	{ id: 'month', labelKey: 'system.last_30_days' /* Last 30 days */ }
] as const;

export const changeFilters = [
	{ value: 'all', labelKey: 'system.all_changes' /* All changes */ },
	{ value: 'storage', labelKey: 'system.disk_and_folders' /* Disk and folders */ },
	{ value: 'startup', labelKey: 'startup_apps' /* Startup apps */ },
	{ value: 'apps', labelKey: 'installed_apps' /* Installed apps */ },
	{ value: 'cleanup', labelKey: 'system.cleanup_and_recycling' /* Cleanup and recycling */ }
] as const;

export const dayFormat = { month: 'short', day: 'numeric' } as const;
export const dateFormat = { ...dayFormat, year: 'numeric' } as const;

const titles: Record<ChangeKind, string> = {
	disk: 'system.change_disk_usage' /* {subject} disk usage increased or decreased */,
	folder: 'system.change_folder_size' /* {subject} grew or shrank */,
	'startup-added': 'system.change_startup_added' /* {subject} added to startup */,
	'startup-removed': 'system.change_startup_removed' /* {subject} removed from startup */,
	'startup-enabled': 'system.change_startup_enabled' /* {subject} enabled at startup */,
	'startup-disabled': 'system.change_startup_disabled' /* {subject} disabled at startup */,
	'app-installed': 'system.change_app_installed' /* {subject} installed */,
	'app-updated': 'system.change_app_updated' /* {subject} updated or version changed */,
	'app-removed': 'system.change_app_removed' /* {subject} removed */,
	cleanup: 'system.disk_cleanup_removed_files' /* Disk cleanup removed files */,
	'browser-cleanup': 'system.change_browser_cleanup' /* Browser cache cleared */,
	recycled: 'system.change_recycled' /* Duplicate copies moved to Recycle Bin */
};

const cleanupTitles: Record<string, string> = {
	'Temporary files cleared': 'system.temporary_files_cleared' /* Temporary files cleared */,
	'Chrome cache cleared': 'system.chrome_cache_cleared' /* Chrome cache cleared */,
	'App cache cleared': 'system.app_cache_cleared' /* App cache cleared */,
	'Recycle Bin emptied': 'system.recycle_bin_emptied' /* Recycle Bin emptied */,
	'Disk cleanup removed files': 'system.disk_cleanup_removed_files' /* Disk cleanup removed files */
};

type Translate = (key: string, options: { values: Record<string, string> }) => string;

export function changeTitle(event: ChangeEvent, translate: Translate): string {
	const { kind, subject, bytes, since } = event;
	const title = kind === 'cleanup' && Object.hasOwn(cleanupTitles, subject) ? cleanupTitles[subject] : titles[kind];
	return translate(title, { values: { subject, direction: bytes > 0 ? 'up' : 'down', source: since === null ? 'action' : 'snapshot' } });
}
export const changeCategory = (event: ChangeEvent) => categories[event.kind];
export const signedBytes = (bytes: number) => `${bytes > 0 ? '+' : bytes < 0 ? '−' : ''}${formatBytes(Math.abs(bytes))}`;

export function changeValue(event: ChangeEvent, translate: Translate): string {
	if (changeCategory(event) === 'storage') return signedBytes(event.bytes);
	if (event.kind === 'recycled') return translate('system.size_moved' /* {size} moved */, { values: { size: formatBytes(event.bytes) } });
	if (changeCategory(event) === 'cleanup') return translate('system.size_freed' /* {size} freed */, { values: { size: formatBytes(event.bytes) } });
	if (event.kind === 'app-installed' && event.bytes > 0) return formatBytes(event.bytes);
	return changeDetail(event, translate);
}

export function changeDetail(event: ChangeEvent, translate: Translate): string {
	const details = event.detail ?? '';
	return changeCategory(event) === 'storage' ? details : nativeSystemMessage(translate, details);
}

export function summarizeChanges(events: ChangeEvent[]) {
	let diskDelta: number | null = null;
	let startupAdded = 0;
	let freed = 0;
	for (const event of events) {
		if (event.kind === 'disk') diskDelta = (diskDelta ?? 0) + event.bytes;
		if (event.kind === 'startup-added') startupAdded += 1;
		if (event.kind === 'cleanup' || event.kind === 'browser-cleanup') freed += event.bytes;
	}
	return { diskDelta, startupAdded, freed };
}

export function offsetDay(date: Date, offset = 0): Date {
	return new Date(date.getFullYear(), date.getMonth(), date.getDate() + offset);
}

export function dateInputValue(date: Date): string {
	const month = String(date.getMonth() + 1).padStart(2, '0');
	const day = String(date.getDate()).padStart(2, '0');
	return `${date.getFullYear()}-${month}-${day}`;
}

export function changeDateRange(preset: DatePreset, now: Date, from: string, to: string) {
	const start = preset === 'custom' ? new Date(`${from}T00:00:00`) : offsetDay(now, preset === 'week' ? -6 : preset === 'month' ? -29 : 0);
	const end = preset === 'custom' ? new Date(`${to}T00:00:00`) : offsetDay(now);
	return { start, end, valid: start.getTime() <= end.getTime(), until: offsetDay(end, 1) };
}
