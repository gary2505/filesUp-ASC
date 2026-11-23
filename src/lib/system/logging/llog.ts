/**
====================================================================
FILE: src/lib/system/logging/llog.ts
LINES: 25
USED BY: operationLock.ts, deleteWorkflow.ts, folderTreePanelClipboard.ts
PURPOSE: Frontend bridge to Rust debug bundle (llog.md)
TRIGGER: Called from UI code to log events for AI agent debugging
EVENT FLOW: UI → //llog() → invoke('log_frontend_event') → Rust → llog.md
FUNCTIONS: llog
CRITICAL:
- Async but fire-and-forget (don't await in hot paths)
- Silently fails if Tauri not available
====================================================================
*/

import { invoke } from '@tauri-apps/api/core';

/**
 * In-memory mirror of the llog dev channel so crash reports can embed the
 * crash-adjacent tail without any IPC (recovery must survive a dead backend).
 * Same format as llog.md: <ms>|<component>|<event>|<context>|<note>
 */
const RING_MAX_LINES = 100;
const RING_MAX_BYTES = 24 * 1024;
const ringStart = Date.now();
let ring: string[] = [];
let ringTruncated = false;
let ringBytes = 0;

function ringPush(line: string): void {
	ring.push(line);
	ringBytes += line.length;
	while (ring.length > RING_MAX_LINES || ringBytes > RING_MAX_BYTES) {
		if (ring.length === 0) break;
		const dropped = ring.shift();
		ringBytes -= dropped ? dropped.length : 0;
		ringTruncated = true;
	}
}

/** Snapshot of the dev-channel tail for crash reports (devTail provider). */
export function getDevTail(): { lines: string[]; truncated: boolean } {
	return { lines: [...ring], truncated: ringTruncated };
}

/**
 * Log frontend event to llog.md for AI agent debugging
 * Format: <ms>|<component>|<event>|<context>|<note>
 */
export function llog(
	component: string,
	event: string,
	context: string = '',
	note: string = ''
): void {
	// 🔍 SEARCH: "frontend llog bridge"
	// CRITICAL for next agent:
	// 1) fire-and-forget only — never await from UI click/render paths
	// 2) swallow failures so browser-only/unit-test environments do not break
	// 3) Rust command signature is log_frontend_event(component, event, context, note)
	if (typeof window === 'undefined') return;
	ringPush(`${Date.now() - ringStart}|${component}|${event}|${context}|${note}`.replaceAll('\n', ' '));
	void invoke('log_frontend_event', { component, event, context, note }).catch(() => {});
}

/** Truncate llog.md — call at the start of a new debug session (e.g. new PDF load). */
export function clearLlog(): void {
	ring = [];
	ringBytes = 0;
	ringTruncated = false;
	if (typeof window === 'undefined') return;
	void invoke('clear_debug_log').catch(() => {});
}
