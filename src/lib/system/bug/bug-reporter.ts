// src/lib/core/bug/bugReporter.ts
import { get } from 'svelte/store';
import { getEntries } from '$lib/system/logging/log-srvice';
import { getDevTail } from '$lib/system/logging/llog';
import { operationsStore } from '$lib/system/operations/operation-manager';
import { telemetry } from '$lib/system/telemetry/telemetry-service';
import {
	createReporter,
	type ReportSnapshot,
	type ErrorContext
} from '../../../../crash-reporting/core/index';
import { onDiagnosticPolicyChange } from './diagnostic-policy';
import { recoveryShell } from './recovery-state';

let backendReportId: string | undefined;
const newId = () => globalThis.crypto?.randomUUID?.() ?? `report-${Date.now().toString(36)}`;
function operationEvidence() {
	const entries = [];
	for (const operation of get(operationsStore).values()) {
		entries.push(operation);
		if (entries.length >= 100) break;
	}
	return entries;
}
const reporter = createReporter({
	sessionId: recoveryShell()?.getSessionId() ?? newId(),
	buildId: recoveryShell()?.getBuildId() ?? 'filesup-development',
	id: () => {
		const id = backendReportId ?? newId();
		backendReportId = undefined;
		return id;
	},
	providers: {
		logs: () => getEntries(),
		telemetry: () => telemetry.flush(),
		operations: operationEvidence,
		devTail: () => getDevTail()
	}
});
onDiagnosticPolicyChange((policy) =>
	reporter.setPolicy({
		settingsLoaded: policy.settingsLoaded,
		telemetryEnabled: policy.allowDiagnostics,
		crashReportLevel: policy.level
	})
);

/** Prefetch while healthy; recovery itself never depends on IPC. */
export async function prepareReportIdentity(): Promise<void> {
	if (typeof window === 'undefined' || !('__TAURI_INTERNALS__' in window)) return;
	try {
		const { invoke } = await import('@tauri-apps/api/core');
		backendReportId = await invoke<string>('create_debug_report_id');
	} catch {
		/* Portable identity remains available. */
	}
}

export const bugReporter = {
	capture: (cause: unknown, context?: ErrorContext) => reporter.capture(cause, context),
	review: (snapshot: ReportSnapshot, comment = '') => reporter.reviewComment(snapshot, comment),
	reviewNative: (snapshot: ReportSnapshot, tail: unknown) => reporter.reviewNative(snapshot, tail),
	isCurrent: (snapshot: ReportSnapshot) => reporter.isCurrent(snapshot),
	buildPayload(summary: string, description: string) {
		return reporter.capture(new Error(description || summary)).report;
	},
	toJson(summary: string, description: string): string {
		return reporter.capture(new Error(description || summary)).json;
	}
};
export type { ReportSnapshot };
