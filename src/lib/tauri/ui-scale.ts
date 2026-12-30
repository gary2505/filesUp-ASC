import { listen } from '@tauri-apps/api/event';
import { invokeOp } from '$lib/tauri/invoke-op';

export type ScaleSnapshot = { percent: number; revision: number };
export type ScaleShortcut = 'in' | 'out' | 'reset';
export type ScaleRequest = { action: ScaleShortcut } | { action: 'set'; percent: number };

export function readUiScale(): Promise<ScaleSnapshot> {
	return invokeOp<ScaleSnapshot>('ui_scale_get', {}, { opName: 'uiScale.read', panel: 'GLOBAL' })
		.promise;
}

export function writeUiScale(request: ScaleRequest): Promise<ScaleSnapshot> {
	return invokeOp<ScaleSnapshot>(
		'ui_scale_change',
		{ request },
		{ opName: 'uiScale.change', panel: 'GLOBAL' }
	).promise;
}

export function listenUiScale(onChange: (snapshot: ScaleSnapshot) => void) {
	return listen<ScaleSnapshot>('filesup:ui-scale', ({ payload }) => onChange(payload));
}
