import { resolvePolicy, type DiagnosticSettings } from './policy';
import { sanitizeEvidence, utf8Bytes, type JsonValue } from './serialization';

/** Redaction occurs before retention; disabling diagnostics synchronously purges the buffer. */
export class DiagnosticBuffer {
	private entries: JsonValue[] = [];
	private bytes = 0;
	private policy = resolvePolicy();
	private readonly maxEntries: number;
	private readonly maxBytes: number;
	constructor(
		private readonly kind: 'logs' | 'telemetry',
		maxEntries = 200,
		maxBytes = 48 * 1024
	) {
		this.maxEntries = Number.isFinite(maxEntries)
			? Math.max(1, Math.min(500, Math.floor(maxEntries)))
			: 200;
		this.maxBytes = Number.isFinite(maxBytes)
			? Math.max(256, Math.min(128 * 1024, Math.floor(maxBytes)))
			: 48 * 1024;
	}
	setPolicy(settings: Partial<DiagnosticSettings>): void {
		this.policy = resolvePolicy(settings);
		// Purge on every policy transition, including full -> performance-only.
		this.clear();
	}
	push(value: unknown): boolean {
		if (!this.policy.allowDiagnostics || (this.kind === 'telemetry' && !this.policy.allowTelemetry))
			return false;
		const safe = sanitizeEvidence(value, {
			maxBytes: Math.min(this.maxBytes, 8192),
			maxEntries: 20,
			maxNodes: 100
		});
		if (this.kind === 'telemetry' && this.policy.performanceOnly) {
			const type = safe && typeof safe === 'object' && !Array.isArray(safe) ? safe.type : null;
			if (typeof type !== 'string' || !/^(?:perf[.:]|performance[.:])/.test(type)) return false;
		}
		const bytes = utf8Bytes(JSON.stringify(safe));
		if (bytes > this.maxBytes) return false;
		this.entries.push(safe);
		this.bytes += bytes;
		while (this.entries.length > this.maxEntries || this.bytes > this.maxBytes) {
			this.bytes -= utf8Bytes(JSON.stringify(this.entries.shift()));
		}
		return true;
	}
	snapshot(): JsonValue[] {
		return JSON.parse(JSON.stringify(this.entries)) as JsonValue[];
	}
	clear(): void {
		this.entries = [];
		this.bytes = 0;
	}
}
