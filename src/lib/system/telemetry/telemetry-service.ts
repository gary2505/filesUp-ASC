// src/lib/core/telemetry/telemetryService.ts
import { DiagnosticBuffer } from '../../../../crash-reporting/core/index';
import { onDiagnosticPolicyChange } from '$lib/system/bug/diagnostic-policy';

const buffer = new DiagnosticBuffer('telemetry', 500, 48 * 1024);
onDiagnosticPolicyChange((policy) =>
	buffer.setPolicy({
		settingsLoaded: policy.settingsLoaded,
		telemetryEnabled: policy.allowDiagnostics,
		crashReportLevel: policy.level
	})
);

export interface TelemetryEvent {
	type: string;
	ts: number;
	data?: Record<string, unknown>;
}

class TelemetryService {
	/** Snapshot only: report creation never consumes telemetry. */
	flush(): TelemetryEvent[] {
		return buffer.snapshot() as unknown as TelemetryEvent[];
	}
	clear(): void {
		buffer.clear();
	}

	track(type: string, data?: Record<string, unknown>) {
		const evt: TelemetryEvent = { type, ts: Date.now(), data };
		buffer.push(evt);
	}

	trackOpCompleted(kind: string, ts: number) {
		this.track('op.completed', { kind, ts });
	}

	trackOpFailed(kind: string, error: string) {
		this.track('op.failed', { kind, error });
	}

	trackOpCancelled(opId: string, reason: string) {
		this.track('op.cancelled', { opId, reason });
	}
}

export const telemetry = new TelemetryService();
