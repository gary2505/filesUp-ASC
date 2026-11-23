import { resolvePolicy, type DiagnosticSettings } from '../../core';

export type NativeInvoke = <T>(command: string, args?: Record<string, unknown>) => Promise<T>;
export interface BundleWriteResult {
	ok: boolean;
	path: string | null;
	bytes: number;
	error: string | null;
	reportId: string | null;
}
export interface NativeDiagnosticTail {
	interruptedSession: boolean;
	content: string;
	truncated: boolean;
}
const failed = (error: string): BundleWriteResult => ({
	ok: false,
	path: null,
	bytes: 0,
	error,
	reportId: null
});

/** Inject invoke so the portable package has no Tauri or application dependency. */
export function createTauriDiagnostics(invoke: NativeInvoke) {
	return {
		async identity(): Promise<string | null> {
			try {
				const id = await invoke<unknown>('create_debug_report_id');
				return typeof id === 'string' && /^[a-zA-Z0-9-]{1,100}$/.test(id) ? id : null;
			} catch {
				return null;
			}
		},
		async setPolicy(settings: DiagnosticSettings): Promise<boolean> {
			try {
				const policy = resolvePolicy(settings);
				await invoke('set_diagnostic_policy', {
					telemetryEnabled: policy.allowDiagnostics,
					crashReportLevel: policy.level
				});
				return true;
			} catch {
				return false;
			}
		},
		async save(json: string): Promise<BundleWriteResult> {
			if (json.length > 256 * 1024) return failed('report-byte-limit');
			if (new TextEncoder().encode(json).byteLength > 256 * 1024)
				return failed('report-byte-limit');
			let reportId: string;
			try {
				const report = JSON.parse(json);
				if (report?.schemaVersion !== 1 || typeof report.reportId !== 'string')
					return failed('invalid-report-schema');
				reportId = report.reportId;
			} catch {
				return failed('report-must-be-bounded-json');
			}
			try {
				const result = await invoke<BundleWriteResult>('write_debug_bundle', { md: json });
				if (
					result?.ok === true &&
					typeof result.path === 'string' &&
					result.reportId === reportId &&
					result.bytes === new TextEncoder().encode(json).byteLength
				)
					return result;
				if (
					result?.ok === false &&
					typeof result.error === 'string' &&
					/^[a-z0-9-]{1,80}$/.test(result.error)
				)
					return failed(result.error);
				return failed('invalid-storage-response');
			} catch {
				return failed('report-storage-unavailable');
			}
		},
		async nativeTail(consent: boolean): Promise<NativeDiagnosticTail | null> {
			if (!consent) return null;
			try {
				const tail = await invoke<NativeDiagnosticTail>('get_native_diagnostic_tail', {
					consent: true
				});
				if (
					typeof tail?.content !== 'string' ||
					typeof tail.interruptedSession !== 'boolean' ||
					typeof tail.truncated !== 'boolean' ||
					new TextEncoder().encode(tail.content).byteLength > 32 * 1024
				)
					return null;
				return tail;
			} catch {
				return null;
			}
		}
	};
}
