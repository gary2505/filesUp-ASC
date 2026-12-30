/**
====================================================================
FILE: src/lib/features/tabs/tab-paths-sync.ts
PURPOSE: Keeps the ACTIVE explorer tab's path registry entry continuously
in sync with the live panels: panelStates (P1/P2 currentFolder) and p3State
(currentPath/panelMode/previewPath) → tabPathsActions.updateActive().
CRITICAL:
- Started once from Tab1Layout (idempotent). This is why duplicate and
  session save never need a snapshot-on-switch — the active tab's entry is
  always current.
- Skips while isRestoringSession (startup seed owns the registry then).
- Mirrors are NOT reset on tab switch: the apply effect drives the panels
  to the incoming tab's own values, so the next emissions re-mirror those
  values into the new active tab's entry (no-op if already equal).
====================================================================
*/
import { get } from 'svelte/store';
import { panelStates } from '$lib/features/sidepanel/side-panel-store';
import { p3State } from '$lib/P3/Preview/stores/p3.store';
import { isRestoringSession } from '$lib/system/operations/restoration-context';
import { tabPathsActions, type TabPaths } from './tab-paths.store';

let started = false;
let lastP1: string | null = null;
let lastP2: string | null = null;
let lastP3Path: string | null = null;
let lastP3Mode: string | null = null;
let lastP3Preview: string | null = null;

export function startTabPathsSync(): void {
	if (started) return;
	started = true;

	panelStates.subscribe((ps) => {
		if (get(isRestoringSession)) return;
		const p1 = ps?.P1?.currentFolder ?? '';
		const p2 = ps?.P2?.currentFolder ?? '';
		const patch: Partial<TabPaths> = {};
		if (p1 !== lastP1) {
			patch.p1Path = p1;
			lastP1 = p1;
		}
		if (p2 !== lastP2) {
			patch.p2Path = p2;
			lastP2 = p2;
		}
		if (patch.p1Path !== undefined || patch.p2Path !== undefined) {
			tabPathsActions.updateActive(patch);
		}
	});

	p3State.subscribe((s) => {
		if (get(isRestoringSession)) return;
		const patch: Partial<TabPaths> = {};
		if (s.currentPath !== lastP3Path) {
			patch.p3Path = s.currentPath;
			lastP3Path = s.currentPath;
		}
		if (s.panelMode !== lastP3Mode) {
			patch.p3Mode = s.panelMode;
			lastP3Mode = s.panelMode;
		}
		if (s.previewPath !== lastP3Preview) {
			patch.p3PreviewPath = s.previewPath;
			lastP3Preview = s.previewPath;
		}
		if (patch.p3Path !== undefined || patch.p3Mode !== undefined || patch.p3PreviewPath !== undefined) {
			tabPathsActions.updateActive(patch);
		}
	});
}
