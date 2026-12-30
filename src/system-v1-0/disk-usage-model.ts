export type SystemToolView = 'free-up-disk' | 'disk-analyzer' | 'browser-privacy' | 'startup-apps' | 'installed-apps' | 'duplicate-files' | 'quick-scan' | 'recent-changes' | null;

const bucketStyle = {
	apps: { labelKey: 'system.apps' /* Apps */, color: '#0785ee' },
	videos: { labelKey: 'system.videos' /* Videos */, color: '#9455ed' },
	system: { labelKey: 'system.system' /* System */, color: '#02b699' },
	photos: { labelKey: 'system.photos' /* Photos */, color: '#f4ad00' },
	other: { labelKey: 'system.other' /* Other */, color: '#ec4e9e' },
	unattributed: { labelKey: 'system.unattributed' /* Unattributed */, color: '#687995' },
	free: { labelKey: 'system.free' /* Free */, color: '#ccd6e8' }
};

export interface DiskScanProgress {
	files: number;
	skippedFolders: number;
}

export interface RankedDiskItem {
	name: string;
	path: string;
	bytes: number;
	partial: boolean;
}

export interface FolderUsageChange {
	name: string;
	path: string;
	delta: number;
}

export interface DiskUsage {
	drive: string;
	totalBytes: number;
	freeBytes: number;
	progress: DiskScanProgress;
	categories: Array<{ id: Exclude<keyof typeof bucketStyle, 'unattributed' | 'free'>; bytes: number }>;
	folders: RankedDiskItem[];
	files: RankedDiskItem[];
	changes: { since: number; usedDelta: number; folders: FolderUsageChange[] } | null;
	historySaved: boolean;
}

export function usageBreakdown(scan: DiskUsage) {
	const used = scan.totalBytes - scan.freeBytes;
	const measured = scan.categories.reduce((sum, bucket) => sum + bucket.bytes, 0);
	const rows = [
		...scan.categories.map(({ id, bytes }) => ({ ...bucketStyle[id], bytes })),
		{ ...bucketStyle.unattributed, bytes: Math.max(0, used - measured) },
		{ ...bucketStyle.free, bytes: scan.freeBytes }
	].filter((row) => row.bytes > 0);
	// A live volume can change during enumeration. Keep the diagram faithful to
	// Windows' used/free totals when allocations cannot partition those totals.
	const inconsistent = measured > used;
	const slices = inconsistent
		? [{ color: bucketStyle.apps.color, bytes: used }, { color: bucketStyle.free.color, bytes: scan.freeBytes }]
		: rows;
	let accumulated = 0;
	const stops = slices.filter((slice) => slice.bytes > 0).map((slice) => {
		const start = accumulated / scan.totalBytes * 100;
		accumulated += slice.bytes;
		return `${slice.color} ${start}% ${accumulated / scan.totalBytes * 100}%`;
	});
	return {
		used, rows, inconsistent,
		percent: scan.totalBytes ? Math.round(used / scan.totalBytes * 100) : 0,
		gradient: stops.length ? `conic-gradient(${stops.join(', ')})` : bucketStyle.free.color
	};
}
