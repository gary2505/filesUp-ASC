import {
	listBrowserProfiles, listStartupApps, loadQuickScanHistory, saveQuickScanHistory, scanCleanupEstimate,
	scanDuplicateSummary, scanInstalledAppSummary, scanSystemDiskCapacity
} from '$lib/features/sidepanel/p0-bridge';
import { formatBytes } from '$lib/shared/format';
import type { DuplicateProgress } from './duplicate-model';
import { cleanupEstimate, type CleanupEstimate, type QuickScanArea, type QuickScanResult } from './quick-scan-model';
import { systemTools, type SystemToolId } from './tool-catalog';

type CheckResult = QuickScanArea & { cleanup?: CleanupEstimate };

export async function runQuickScan(
	signal: AbortSignal,
	onArea: (tool: SystemToolId, area: QuickScanArea, estimate?: CleanupEstimate) => void,
	onDuplicates: (progress: DuplicateProgress) => void
): Promise<QuickScanResult> {
	const checks: Record<SystemToolId, () => Promise<CheckResult>> = {
		'free-up-disk': async () => {
			const cleanup = cleanupEstimate(await scanCleanupEstimate(signal));
			return { status: 'checked', label: { key: 'system.size_to_clean' /* {size} to clean */, values: { size: formatBytes(cleanup.totalBytes) } }, cleanup };
		},
		'disk-analyzer': async () => {
			const disk = await scanSystemDiskCapacity(signal);
			if (!disk.total_bytes) return { status: 'unavailable', label: { key: 'system.disk_capacity_unavailable' /* Windows did not report the disk capacity. */ } };
			const used = disk.total_bytes - Math.min(disk.total_bytes, disk.free_bytes);
			return {
				status: 'checked',
				label: { key: 'system.percent_used' /* {value1}% used */, values: { value1: Math.round(used / disk.total_bytes * 100) } },
				details: [{ key: 'system.disk_capacity' /* {drive} · {used} of {total} */, values: { drive: disk.mount_point, used: formatBytes(used), total: formatBytes(disk.total_bytes) } }]
			};
		},
		'browser-privacy': async () => {
			const browsers = await listBrowserProfiles(signal);
			const profiles = browsers.reduce((sum, browser) => sum + browser.profiles.length, 0);
			return {
				status: 'checked',
				label: { key: 'system.browser_count' /* {count, plural, one {# browser} other {# browsers}} */, values: { count: browsers.length } },
				details: [{ key: 'system.profile_count' /* {count, plural, one {# profile} other {# profiles}} */, values: { count: profiles } }]
			};
		},
		'startup-apps': async () => {
			const startup = await listStartupApps(signal);
			const enabled = startup.entries.filter((entry) => entry.enabled === true).length;
			return {
				status: 'checked',
				label: { key: 'system.startup_app_count' /* {count, plural, one {# startup app} other {# startup apps}} */, values: { count: startup.entries.length } },
				details: [{ key: 'system.enabled_count' /* {count, number} enabled */, values: { count: enabled } }, ...startup.warnings]
			};
		},
		'installed-apps': async () => {
			const apps = await scanInstalledAppSummary(signal);
			const installed = { key: 'system.app_count' /* {count, plural, one {# app} other {# apps}} */, values: { count: apps.count } };
			return {
				status: 'checked',
				label: apps.updates === null ? installed : { key: 'system.update_count' /* {count, plural, one {# update} other {# updates}} */, values: { count: apps.updates } },
				details: [apps.updates === null ? { key: 'system.update_check_unavailable' /* Update check unavailable */ }
					: { key: 'system.apps_found' /* {count, plural, one {# app found} other {# apps found}} */, values: { count: apps.count } }, ...apps.warnings]
			};
		},
		'duplicate-files': async () => {
			const matches = await scanDuplicateSummary(signal, onDuplicates);
			return {
				status: 'checked',
				label: { key: 'system.duplicate_group_count' /* {count, plural, one {# duplicate group} other {# duplicate groups}} */, values: { count: matches.groups } },
				details: [{ key: 'system.files_found_entries_skipped' /* Files found and entries skipped */, values: { count: matches.files, skipped: matches.skipped } }]
			};
		}
	};
	let cleanup: CleanupEstimate | null = null;
	const entries = await Promise.all(systemTools.map(async ({ id }) => {
		let area: QuickScanArea;
		let estimate: CleanupEstimate | undefined;
		try {
			const { cleanup: measured, ...checked } = await checks[id]();
			if (measured) cleanup = estimate = measured;
			area = checked;
		} catch (reason) {
			const detail = reason instanceof Error ? reason.message : typeof reason === 'string' ? reason : undefined;
			area = {
				status: 'unavailable',
				label: { key: 'system.check_unavailable' /* Check unavailable */ },
				details: detail ? [detail] : undefined
			};
		}
		if (!signal.aborted) onArea(id, area, estimate);
		return [id, area] as const;
	}));
	signal.throwIfAborted();
	const areas = Object.fromEntries(entries) as QuickScanResult['areas'];
	return { at: Date.now(), areas, cleanup, checked: entries.filter(([, area]) => area.status === 'checked').length };
}

let historyWrite = Promise.resolve();

async function readHistory() {
	const history = await loadQuickScanHistory();
	if (!Array.isArray(history)) return [];
	return history.filter((entry) => entry && Number.isFinite(new Date(entry.at).getTime())
		&& Number.isInteger(entry.checked) && entry.checked >= 0 && entry.checked <= systemTools.length
		&& (entry.cleanupBytes === null || (Number.isFinite(entry.cleanupBytes) && entry.cleanupBytes >= 0)));
}

export async function getQuickScanHistory() {
	await historyWrite;
	return readHistory();
}

export function recordQuickScan(result: QuickScanResult): Promise<void> {
	const write = historyWrite.then(async () => {
		const previous = await readHistory();
		const entry = { at: result.at, checked: result.checked, cleanupBytes: result.cleanup?.totalBytes ?? null };
		await saveQuickScanHistory([entry, ...previous].slice(0, 20));
	});
	historyWrite = write.catch(() => {});
	return write;
}
