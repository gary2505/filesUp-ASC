import type { CleanupCategory, CleanupRow } from './cleanup-model';
import type { SystemToolId } from './tool-catalog';

const cleanupCategories = [
	{ id: 'temporary', labelKey: 'system.temporary_files' /* Temporary files */, color: '#0787f9' },
	{ id: 'chrome-cache', labelKey: 'system.browser_cache' /* Browser cache */, color: '#00bfa8' },
	{ id: 'app-cache', labelKey: 'system.app_cache' /* App cache */, color: '#944cf5' }
] as const satisfies readonly { id: CleanupCategory; labelKey: string; color: string }[];

export interface CleanupEstimate {
	totalBytes: number;
	skipped: number;
	gradient: string;
	rows: { id: CleanupCategory; labelKey: string; color: string; bytes: number | null }[];
}

export interface QuickScanArea {
	status: 'checked' | 'unavailable';
	label: QuickScanMessage;
	details?: (QuickScanMessage | string)[];
}

interface QuickScanMessage {
	key: string;
	values?: Record<string, string | number>;
}

export interface QuickScanResult {
	at: number;
	areas: Record<SystemToolId, QuickScanArea>;
	cleanup: CleanupEstimate | null;
	checked: number;
}

export interface QuickScanHistoryEntry {
	at: number;
	checked: number;
	cleanupBytes: number | null;
}

export interface QuickDiskCapacity {
	free_bytes: number;
	total_bytes: number;
	mount_point: string;
}

export interface QuickAppsSummary {
	count: number;
	updates: number | null;
	warnings: string[];
}

export interface QuickDuplicateSummary {
	groups: number;
	files: number;
	skipped: number;
}

export function cleanupEstimate(categories: CleanupRow[]): CleanupEstimate {
	const rows = cleanupCategories.map((category) => {
		const row = categories.find(({ id }) => id === category.id);
		return { ...category, bytes: row?.available && row.canClean ? row.bytes : null };
	});
	const totalBytes = rows.reduce((sum, { bytes }) => sum + (bytes ?? 0), 0);
	const skipped = categories.reduce((sum, row) => sum + row.skipped, 0);
	let position = 0;
	const stops = rows.flatMap(({ color, bytes }) => {
		if (!bytes) return [];
		const start = position;
		position += bytes / totalBytes * 100;
		return [`${color} ${start}% ${position}%`];
	});
	return {
		totalBytes, skipped, rows,
		gradient: stops.length ? `conic-gradient(${stops.join(', ')})` : 'oklch(var(--b3))'
	};
}
