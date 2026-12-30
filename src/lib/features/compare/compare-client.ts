/**
 * FILE: src/lib/features/compare/compare-client.ts
 * USED BY: compare-start-flow.ts, compare-store.ts
 * PURPOSE: Tauri boundary wrapper for starting/canceling compares and receiving streaming events.
 * TRIGGER: Called by flows from UI actions.
 * EVENT FLOW: UI → Flow → invoke(compare_start) → Rust emits → listen(fileUp://compare) → store updates
 * FUNCTIONS: compareStart, compareCancel, subscribeCompareEvents
 * CRITICAL:
 * - Must ignore stale events (sessionId mismatch).
 * - Batch updates only; never per-node re-render loops.
 * ====================================================================
 */

import { listen } from '@tauri-apps/api/event';
import { invokeOp } from '$lib/tauri/invoke-op';
import type { CompareRequest } from './compare-types';

export type CompareEvent =
	| { type: 'SessionStarted'; data: { sessionId: string } }
	| { type: 'Progress'; data: any }
	| { type: 'NodeBatchUpsert'; data: any }
	| { type: 'Completed'; data: any }
	| { type: 'Cancelled'; data: { sessionId: string } }
	| { type: 'Error'; data: { sessionId: string; message: string } };

export async function compareStart(req: CompareRequest): Promise<{ sessionId: string }> {
	const id = await invokeOp<string>(
		'compare_start', { request: req }, { opName: 'compare.start', panel: 'GLOBAL' }
	).promise;
	return { sessionId: id };
}

export async function compareCancel(sessionId: string): Promise<void> {
	await invokeOp<void>(
		'compare_cancel', { sessionId }, { opName: 'compare.cancel', panel: 'GLOBAL' }
	).promise;
}

export function subscribeCompareEvents(handler: (ev: CompareEvent) => void) {
	let disposed = false;

	// 🔍 SEARCH: "compare event subscription" - single channel for all compare events
	const unlistenP = listen<CompareEvent>('fileUp://compare', (event) => {
		if (!disposed) handler(event.payload);
	});

	return {
		ready: unlistenP,
		dispose() {
			disposed = true;
			void unlistenP.then((unlisten) => unlisten()).catch(() => {});
		}
	};
}
