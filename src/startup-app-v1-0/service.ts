import { invokeOp } from '$lib/tauri/invoke-op';
import type { HistoryItem, Snapshot, Update } from './model';
import { listStartupApps, setStartupAppEnabled } from '$lib/features/sidepanel/p0-bridge';

function call<T>(command: string, operation: string, args?: Record<string, unknown>) {
	return invokeOp<T>(command, args, { opName: operation, panel: 'GLOBAL' }).promise;
}

export const startup = {
	list: listStartupApps,
	readImpact: () =>
		invokeOp<Snapshot>('startup_read_impact', undefined, {
			opName: 'startup.impact',
			panel: 'GLOBAL',
			timeoutMs: 180000
		}).promise,
	setEnabled: setStartupAppEnabled,
	add: (path: string, name: string) =>
		call<Update>('startup_add', 'startup.change', { path, name }),
	history: () => call<HistoryItem[]>('startup_history', 'startup.history'),
	reveal: (path: string) => call<void>('reveal_in_folder', 'startup.file', { path })
};

export { getSystemAppIcon as appIcon } from '$lib/features/sidepanel/p0-bridge';
