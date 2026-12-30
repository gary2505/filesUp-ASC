import { Channel } from '@tauri-apps/api/core';
import { invokeOp } from '$lib/tauri/invoke-op';
import type { CleanupCategory, CleanupReport, CleanupRow, CleanupScan } from '../../../system-v1-0/cleanup-model';
import type { DiskScanProgress, DiskUsage } from '../../../system-v1-0/disk-usage-model';
import type { BrowserPrivacyScan, BrowserProfiles, CleanupBrowser } from '../../../system-v1-0/browser-privacy-model';
import type { InstalledAppChange, InstalledAppsScan, InstalledAppUpdate } from '../../../system-v1-0/installed-apps-model';
import type { DuplicateProgress, DuplicateScan, RecycleResult, RecycleSelection } from '../../../system-v1-0/duplicate-model';
import type { ThumbnailResultWire } from '$lib/folderTree/thumbnail/thumbnail.types';
import type {
	QuickAppsSummary, QuickDiskCapacity, QuickDuplicateSummary, QuickScanHistoryEntry
} from '../../../system-v1-0/quick-scan-model';
import type { Entry as StartupEntry, Snapshot as StartupSnapshot, Update as StartupUpdate } from '../../../startup-app-v1-0/model';
import type { RecentChangesReport } from '../../../system-v1-0/recent-changes-model';

export { pickFolder as pickDuplicateScanFolder } from '$lib/tauri/file-picker';

export type { CleanupBrowser } from '../../../system-v1-0/browser-privacy-model';

export function openGitHub(): Promise<void> {
	return invokeOp<void>(
		'open_url',
		{ url: 'https://github.com/' },
		{ opName: 'p0.openGitHub', panel: 'GLOBAL' }
	).promise;
}

export type SystemTool = 'storage' | 'temporary-files' | 'startup-apps';

export function openSystemTool(tool: SystemTool): Promise<void> {
	return invokeOp<void>(
		'open_system_tool', { tool }, { opName: 'p0.openSystemTool', panel: 'GLOBAL' }
	).promise;
}

export function listCleanupBrowsers(): Promise<CleanupBrowser[]> {
	return invokeOp<CleanupBrowser[]>(
		'list_cleanup_browsers', undefined, { opName: 'p0.listCleanupBrowsers', panel: 'GLOBAL' }
	).promise;
}

export function openCleanupBrowser(browser: CleanupBrowser): Promise<void> {
	return invokeOp<void>(
		'open_cleanup_browser', { browser }, { opName: 'p0.openSystemTool', panel: 'GLOBAL' }
	).promise;
}

export function listBrowserProfiles(signal: AbortSignal): Promise<BrowserProfiles[]> {
	return invokeOp<BrowserProfiles[]>(
		'list_browser_profiles', undefined, { opName: 'p0.listBrowserProfiles', panel: 'GLOBAL', signal }
	).promise;
}

export function listStartupApps(signal?: AbortSignal): Promise<StartupSnapshot> {
	return invokeOp<StartupSnapshot>('startup_list', undefined, {
		opName: 'startup.list', panel: 'GLOBAL', signal
	}).promise;
}

export function setStartupAppEnabled(entry: StartupEntry, enabled: boolean): Promise<StartupUpdate> {
	const { key, path, command } = entry;
	const machine = key.source === 'machine-run' || key.source === 'machine-run32' || key.source === 'machine-folder';
	return invokeOp<StartupUpdate>('startup_set_enabled', { key, enabled, expectedTarget: { path, command } }, {
		opName: machine ? 'startup.machineChange' : 'startup.change', panel: 'GLOBAL',
		timeoutMs: machine ? 210000 : undefined
	}).promise;
}

export function scanBrowserPrivacy(browser: CleanupBrowser, profileId: string, signal: AbortSignal): Promise<BrowserPrivacyScan> {
	return invokeOp<BrowserPrivacyScan>(
		'scan_browser_privacy', { browser, profileId }, { opName: 'p0.scanBrowserPrivacy', panel: 'GLOBAL', signal, timeoutMs: 120000 }
	).promise;
}

export function clearBrowserCache(scanId: string): Promise<CleanupReport> {
	return invokeOp<CleanupReport>(
		'clear_browser_cache', { scanId }, { opName: 'p0.clearBrowserCache', panel: 'GLOBAL', timeoutMs: 120000 }
	).promise;
}

export function openBrowserPrivacySettings(browser: CleanupBrowser, profileId: string | null): Promise<void> {
	return invokeOp<void>(
		'open_browser_privacy_settings', { browser, profileId }, { opName: 'p0.openSystemTool', panel: 'GLOBAL' }
	).promise;
}

export function scanInstalledApps(signal: AbortSignal): Promise<InstalledAppsScan> {
	return invokeOp<InstalledAppsScan>(
		'scan_installed_apps', undefined, { opName: 'p0.scanInstalledApps', panel: 'GLOBAL', signal, timeoutMs: 60000 }
	).promise;
}

export function checkInstalledAppUpdates(scanId: string, signal: AbortSignal): Promise<InstalledAppUpdate[]> {
	return invokeOp<InstalledAppUpdate[]>(
		'check_installed_app_updates', { scanId }, { opName: 'p0.checkInstalledAppUpdates', panel: 'GLOBAL', signal, timeoutMs: 120000 }
	).promise;
}

export function changeInstalledApp(scanId: string, appId: string, action: InstalledAppChange): Promise<{ historySaved: boolean }> {
	return invokeOp<{ historySaved: boolean }>(
		'change_installed_app', { scanId, appId, action }, { opName: 'p0.changeInstalledApp', panel: 'GLOBAL', timeoutMs: 900000 }
	).promise;
}

export function openInstalledAppDetails(scanId: string, appId: string, details: 'website' | 'windows-settings'): Promise<void> {
	return invokeOp<void>(
		'open_installed_app_details', { scanId, appId, details }, { opName: 'p0.openSystemTool', panel: 'GLOBAL' }
	).promise;
}

const appIcons = new Map<string, Promise<string>>();

export function getSystemAppIcon(path: string): Promise<string> {
	const cached = appIcons.get(path);
	if (cached) return cached;
	const icon = invokeOp<string>(
		'get_os_icon', { pathOrExt: path, size: 48 }, { opName: 'p0.systemAppIcon', panel: 'GLOBAL' }
	).promise.catch(() => {
		appIcons.delete(path);
		return '';
	});
	if (appIcons.size >= 128) {
		const oldest = appIcons.keys().next().value;
		if (oldest) appIcons.delete(oldest);
	}
	appIcons.set(path, icon);
	return icon;
}

export function scanDiskCleanup(signal: AbortSignal): Promise<CleanupScan> {
	return invokeOp<CleanupScan>(
		'scan_disk_cleanup', undefined, { opName: 'p0.scanDiskCleanup', panel: 'GLOBAL', signal, timeoutMs: 180000 }
	).promise;
}

export function scanDiskUsage(signal: AbortSignal, onProgress: (progress: DiskScanProgress) => void): Promise<DiskUsage> {
	const channel = new Channel<DiskScanProgress>();
	channel.onmessage = onProgress;
	return invokeOp<DiskUsage>(
		'scan_disk_usage', { onProgress: channel }, { opName: 'p0.scanDiskUsage', panel: 'GLOBAL', signal, timeoutMs: 600000 }
	).promise;
}

export function getDuplicateScanFolders(signal: AbortSignal): Promise<string[]> {
	return invokeOp<string[]>('duplicate_scan_folders', undefined, {
		opName: 'p0.duplicateScanFolders', panel: 'GLOBAL', signal
	}).promise;
}

export function scanDuplicateFiles(
	folders: string[], signal: AbortSignal, onProgress: (progress: DuplicateProgress) => void
): Promise<DuplicateScan> {
	const channel = new Channel<DuplicateProgress>();
	channel.onmessage = onProgress;
	return invokeOp<DuplicateScan>('scan_duplicate_files', { folders, onProgress: channel }, {
		opName: 'p0.scanDuplicateFiles', panel: 'GLOBAL', signal
	}).promise.finally(() => { channel.onmessage = () => {}; });
}

export function recycleDuplicateCopies(scanId: string, selections: RecycleSelection[]): Promise<RecycleResult> {
	return invokeOp<RecycleResult>('recycle_duplicate_copies', { scanId, selections }, {
		opName: 'p0.recycleDuplicateCopies', panel: 'GLOBAL'
	}).promise;
}

export function getDuplicatePreview(path: string, signal: AbortSignal): Promise<ThumbnailResultWire> {
	return invokeOp<ThumbnailResultWire>('fs_get_thumbnail', { path, maxSide: 560 }, {
		opName: 'thumb.single', panel: 'GLOBAL', signal
	}).promise;
}

export function scanCleanupEstimate(signal: AbortSignal): Promise<CleanupRow[]> {
	return invokeOp<CleanupRow[]>('scan_cleanup_estimate', undefined, {
		opName: 'p0.scanDiskCleanup', panel: 'GLOBAL', signal
	}).promise;
}

export function scanSystemDiskCapacity(signal: AbortSignal): Promise<QuickDiskCapacity> {
	return invokeOp<QuickDiskCapacity>('scan_system_disk_capacity', undefined, {
		opName: 'p0.systemDiskCapacity', panel: 'GLOBAL', signal
	}).promise;
}

export function scanInstalledAppSummary(signal: AbortSignal): Promise<QuickAppsSummary> {
	return invokeOp<QuickAppsSummary>('scan_installed_app_summary', undefined, {
		opName: 'p0.scanInstalledAppSummary', panel: 'GLOBAL', signal
	}).promise;
}

export function scanDuplicateSummary(
	signal: AbortSignal, onProgress: (progress: DuplicateProgress) => void
): Promise<QuickDuplicateSummary> {
	const channel = new Channel<DuplicateProgress>(onProgress);
	return invokeOp<QuickDuplicateSummary>('scan_duplicate_summary', { onProgress: channel }, {
		opName: 'p0.scanDuplicateFiles', panel: 'GLOBAL', signal
	}).promise.finally(() => { channel.onmessage = () => {}; });
}

const quickScanModule = 'quick-scan';

export function readRecentChanges(signal: AbortSignal): Promise<RecentChangesReport> {
	return invokeOp<RecentChangesReport>('read_recent_changes', undefined, {
		opName: 'p0.readRecentChanges', panel: 'GLOBAL', signal
	}).promise;
}

export function refreshRecentChanges(signal: AbortSignal): Promise<RecentChangesReport> {
	return invokeOp<RecentChangesReport>('refresh_recent_changes', undefined, {
		opName: 'p0.refreshRecentChanges', panel: 'GLOBAL', signal
	}).promise;
}

export function loadQuickScanHistory(): Promise<QuickScanHistoryEntry[] | null> {
	return invokeOp<QuickScanHistoryEntry[] | null>('load_module_session', { module: quickScanModule }, {
		opName: 'p0.quickScanHistory', panel: 'GLOBAL'
	}).promise;
}

export function saveQuickScanHistory(data: QuickScanHistoryEntry[]): Promise<void> {
	return invokeOp<void>('save_module_session', { module: quickScanModule, data }, {
		opName: 'p0.quickScanHistory', panel: 'GLOBAL'
	}).promise;
}

export function cleanDiskCategories(scanId: string, categories: CleanupCategory[]): Promise<CleanupReport> {
	return invokeOp<CleanupReport>(
		'clean_disk_categories', { scanId, categories }, { opName: 'p0.cleanDiskCategories', panel: 'GLOBAL', timeoutMs: 180000 }
	).promise;
}

export function openCleanupLocation(path: string): Promise<void> {
	return invokeOp<void>(
		'open_with_default_app', { path }, { opName: 'p0.openSystemTool', panel: 'GLOBAL' }
	).promise;
}

type TerminalStatus = { Ok: string } | { Err: string };
type TerminalEvent =
	| { kind: 'output'; stderr: boolean; bytes: number[] }
	| { kind: 'finished'; status: TerminalStatus };

export function runTerminalCommand(command: string, cwd: string, onOutput: (text: string) => void) {
	const stdout = new TextDecoder();
	const stderr = new TextDecoder();
	let finish: (status: TerminalStatus) => void;
	const finished = new Promise<TerminalStatus>((resolve) => {
		finish = resolve;
	});
	const onOutputChunk = new Channel<TerminalEvent>((event) => {
		if (event.kind === 'finished') {
			finish(event.status);
		} else {
			const decoder = event.stderr ? stderr : stdout;
			onOutput(decoder.decode(Uint8Array.from(event.bytes), { stream: true }));
		}
	});
	const { opId, promise } = invokeOp<void>(
		'run_terminal_command',
		{ command, cwd: cwd || null, onOutput: onOutputChunk },
		{ opName: 'terminal.run', panel: 'GLOBAL' }
	);

	return {
		promise: Promise.all([promise, finished])
			.then(([, status]) => {
				if ('Err' in status) throw status.Err;
				return status.Ok;
			})
			.finally(() => {
				onOutputChunk.onmessage = () => {};
				onOutput(stdout.decode());
				onOutput(stderr.decode());
			}),
		stop: () => invokeOp<void>(
			'cancel_operation',
			{ requestId: opId },
			{ opName: 'terminal.stop', panel: 'GLOBAL' }
		).promise
	};
}
