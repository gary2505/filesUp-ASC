import {
	classifyError,
	ownData,
	stackText,
	type ErrorCategory,
	type ErrorContext
} from './classifier';
import { resolvePolicy, type DiagnosticPolicy, type DiagnosticSettings } from './policy';
import {
	redactStackFrames,
	redactText,
	sanitizeEvidence,
	serializationLimits,
	utf8Bytes,
	type JsonValue,
	type SerializationLimits
} from './serialization';

export type ProviderName = 'logs' | 'telemetry' | 'operations' | 'native' | 'devTail';
export type CaptureStatus = 'captured' | 'unavailable' | 'disabled' | 'failed' | 'truncated';
/** Raw dev-channel mirror limits; the recovery shell snapshot cap is 64 KiB total. */
const DEV_TAIL_MAX_LINES = 100;
const DEV_TAIL_MAX_LINE_CHARS = 300;
const DEV_TAIL_MAX_BYTES = 24 * 1024;
export interface CrashReport {
	schemaVersion: 1;
	reportId: string;
	sessionId: string;
	buildId: string;
	capturedAt: number;
	category: ErrorCategory | 'disabled';
	firstCause: JsonValue;
	logs: JsonValue[];
	telemetry: JsonValue[];
	activeOps: JsonValue[];
	recentCompletedOps: JsonValue[];
	native: JsonValue;
	devTail: JsonValue;
	captureStatus: Record<ProviderName, CaptureStatus>;
	comment: string;
	truncated: boolean;
}
export interface ReportSnapshot {
	readonly report: Readonly<CrashReport>;
	readonly json: string;
	readonly reportId: string;
	readonly reviewed: boolean;
}
export interface ReporterOptions {
	sessionId: string;
	buildId: string;
	providers?: Partial<Record<ProviderName, () => unknown>>;
	clock?: () => number;
	id?: () => string;
	limits?: Partial<SerializationLimits>;
}

function freeze<T>(value: T): T {
	if (value && typeof value === 'object' && !Object.isFrozen(value)) {
		for (const child of Object.values(value)) freeze(child);
		Object.freeze(value);
	}
	return value;
}
function list(value: JsonValue): JsonValue[] {
	return Array.isArray(value) ? value : [value];
}
// Host identity values are configuration, never runtime free text. Preserve UUID uniqueness.
function safeId(value: string): string {
	return /^[A-Za-z0-9][A-Za-z0-9.\-]{0,95}$/.test(value) ? value : 'redacted';
}
let nextId = 0;
function generatedId(): string {
	try {
		if (globalThis.crypto?.randomUUID) return globalThis.crypto.randomUUID();
	} catch {
		/* deterministic fallback below */
	}
	return `report-${Date.now().toString(36)}-${(++nextId).toString(36)}`;
}

export class Reporter {
	private policy = resolvePolicy();
	private readonly options: ReporterOptions;
	private readonly limits: SerializationLimits;
	private readonly owned = new WeakSet<object>();
	private policyRevision = 0;
	private readonly revisions = new WeakMap<object, number>();

	constructor(options: ReporterOptions) {
		this.options = options;
		this.limits = serializationLimits(options.limits);
	}
	setPolicy(settings: Partial<DiagnosticSettings>): DiagnosticPolicy {
		this.policy = resolvePolicy(settings);
		this.policyRevision++;
		return this.policy;
	}
	getPolicy(): DiagnosticPolicy {
		return this.policy;
	}
	/** A policy change invalidates previously reviewed evidence for all actions. */
	isCurrent(snapshot: ReportSnapshot): boolean {
		return this.owned.has(snapshot) && this.revisions.get(snapshot) === this.policyRevision;
	}
	private snapshot(report: CrashReport, reviewed: boolean): ReportSnapshot {
		let json = JSON.stringify(report);
		if (utf8Bytes(json) > this.limits.maxBytes) {
			report.logs = [];
			report.telemetry = [];
			report.activeOps = [];
			report.recentCompletedOps = [];
			report.native = null;
			report.comment = '';
			report.truncated = true;
			for (const name of Object.keys(report.captureStatus) as ProviderName[]) {
				if (report.captureStatus[name] === 'captured') report.captureStatus[name] = 'truncated';
			}
			json = JSON.stringify(report);
		}
		// The dev tail is the most valuable evidence; drop it only after everything else.
		if (utf8Bytes(json) > this.limits.maxBytes) {
			report.devTail = null;
			if (report.captureStatus.devTail === 'captured') report.captureStatus.devTail = 'truncated';
			json = JSON.stringify(report);
		}
		// Very small custom budgets still retain a valid envelope and first category.
		if (utf8Bytes(json) > this.limits.maxBytes) {
			report.sessionId = '';
			report.buildId = '';
			report.firstCause = { category: report.category };
			json = JSON.stringify(report);
		}
		if (utf8Bytes(json) > this.limits.maxBytes)
			throw new RangeError('Report byte limit cannot hold the minimal schema');
		const snapshot: ReportSnapshot = Object.freeze({
			report: freeze(report),
			json,
			reportId: report.reportId,
			reviewed
		});
		this.owned.add(snapshot);
		this.revisions.set(snapshot, this.policyRevision);
		return snapshot;
	}
	capture(cause: unknown, context: ErrorContext = {}): ReportSnapshot {
		const classified = classifyError(cause, context);
		const policy = this.policy;
		const firstCause: { [key: string]: JsonValue } = {
			category: policy.allowReport ? classified.category : 'disabled'
		};
		if (policy.allowDiagnostics) {
			const code = ownData(cause, 'code');
			if (typeof code === 'string') firstCause.code = redactText(code, 64);
			// Identifier-like names convey type information without exposing host text.
			const name = ownData(cause, 'name');
			if (typeof name === 'string' && /^[A-Za-z][A-Za-z0-9_$.]{0,60}$/.test(name))
				firstCause.name = name;
			// The crash message and a bounded sanitized stack are the core diagnosis.
			const message = ownData(cause, 'message');
			if (typeof message === 'string' && message.trim()) firstCause.message = redactText(message, 256);
			const stack = redactStackFrames(stackText(cause));
			if (stack) firstCause.stack = stack;
		}
		let reportId = generatedId();
		let capturedAt = Date.now();
		try {
			reportId = safeId(this.options.id?.() ?? reportId) || reportId;
		} catch {
			/* retain generated ID */
		}
		try {
			const time = this.options.clock?.();
			if (typeof time === 'number' && Number.isFinite(time)) capturedAt = time;
		} catch {
			/* retain local clock */
		}
		const report: CrashReport = {
			schemaVersion: 1,
			reportId,
			sessionId: safeId(this.options.sessionId),
			buildId: safeId(this.options.buildId),
			capturedAt,
			category: policy.allowReport ? classified.category : 'disabled',
			firstCause,
			logs: [],
			telemetry: [],
			activeOps: [],
			recentCompletedOps: [],
			native: null,
			devTail: null,
			captureStatus: {
				logs: 'disabled',
				telemetry: 'disabled',
				operations: 'disabled',
				native: 'disabled',
				devTail: 'disabled'
			},
			comment: '',
			truncated: false
		};
		const capture = (name: ProviderName, enabled: boolean): JsonValue | null => {
			if (!enabled) return null;
			const provider = this.options.providers?.[name];
			if (!provider) {
				report.captureStatus[name] = 'unavailable';
				return null;
			}
			try {
				const safe = sanitizeEvidence(provider(), this.limits);
				report.captureStatus[name] = 'captured';
				return safe;
			} catch {
				report.captureStatus[name] = 'failed';
				return null;
			}
		};
		/** Raw dev-channel mirror: real text by design, bounded here instead of redacted. */
		const captureDevTail = (): void => {
			if (!policy.allowReport) return;
			const provider = this.options.providers?.devTail;
			if (!provider) {
				report.captureStatus.devTail = 'unavailable';
				return;
			}
			try {
				const raw = provider();
				const source: string[] | undefined = Array.isArray(raw)
					? (raw as unknown[]).filter((line): line is string => typeof line === 'string')
					: Array.isArray((raw as { lines?: unknown })?.lines)
						? ((raw as { lines: unknown[] }).lines.filter(
								(line): line is string => typeof line === 'string'
							) as string[])
						: undefined;
				if (!source) throw new TypeError('invalid dev tail');
				const providerTruncated =
					!Array.isArray(raw) && (raw as { truncated?: unknown }).truncated === true;
				const lines = source
					.slice(-DEV_TAIL_MAX_LINES)
					.map((line) => line.slice(0, DEV_TAIL_MAX_LINE_CHARS));
				let dropped = source.length - lines.length;
				let bytes = lines.reduce((total, line) => total + utf8Bytes(line), 0);
				while (lines.length > 0 && bytes > DEV_TAIL_MAX_BYTES) {
					bytes -= utf8Bytes(lines.shift() as string);
					dropped++;
				}
				report.devTail = { lines, truncated: dropped > 0 || providerTruncated };
				report.captureStatus.devTail = 'captured';
			} catch {
				report.captureStatus.devTail = 'failed';
			}
		};
		if (policy.allowDiagnostics) {
			const provider = this.options.providers?.logs;
			if (!provider) {
				report.captureStatus.logs = 'unavailable';
			} else {
				try {
					const entries = list(provider() as JsonValue);
					// Retention keeps the crash-adjacent tail; older entries collapse into one marker.
					const limit = this.limits.maxEntries;
					let tail = entries.slice(-limit);
					if (tail.length < entries.length)
						tail = [
							{ omitted: `${entries.length - tail.length} older entries dropped` },
							...tail.slice(-(limit - 1))
						];
					report.logs = list(sanitizeEvidence(tail, this.limits));
					report.captureStatus.logs = 'captured';
				} catch {
					report.captureStatus.logs = 'failed';
				}
			}
		}
		const events = capture('telemetry', policy.allowTelemetry);
		if (events !== null)
			report.telemetry = list(events).filter((event) => {
				if (!policy.performanceOnly) return true;
				const type = ownData(event, 'type');
				return typeof type === 'string' && /^(?:perf[.:]|performance[.:])/.test(type);
			});
		const operations = capture('operations', policy.allowDiagnostics);
		if (operations !== null) {
			const entries = list(operations);
			report.activeOps = entries.filter((entry) => {
				const phase = ownData(entry, 'phase');
				return typeof phase === 'string' && ['queued', 'running', 'paused'].includes(phase);
			});
			report.recentCompletedOps = entries
				.filter((entry) => {
					const phase = ownData(entry, 'phase');
					return (
						typeof phase === 'string' &&
						['completed', 'failed', 'cancelled', 'timed-out'].includes(phase)
					);
				})
				.slice(-20);
		}
		report.native = capture('native', policy.allowNative);
		captureDevTail();
		return this.snapshot(report, false);
	}
	/** Review changes only sensitive user text. It never invokes an evidence provider again. */
	reviewComment(snapshot: ReportSnapshot, comment: string): ReportSnapshot {
		if (!this.isCurrent(snapshot))
			throw new Error('Privacy settings changed; capture and review a new report');
		const report = JSON.parse(snapshot.json) as CrashReport;
		report.comment = this.policy.allowDiagnostics ? redactText(comment, 1024) : '';
		return this.snapshot(report, true);
	}
	/** Explicit native-tail consent enriches this evidence; it requires another visible review. */
	reviewNative(snapshot: ReportSnapshot, tail: unknown): ReportSnapshot {
		if (!this.isCurrent(snapshot) || !this.policy.allowNative)
			throw new Error('Native diagnostic review is disabled by current privacy settings');
		const report = JSON.parse(snapshot.json) as CrashReport;
		const raw = ownData(tail, 'content');
		const content = typeof raw === 'string' ? raw.slice(0, 16 * 1024) : '';
		const data: JsonValue[] = [];
		let omitted = typeof raw === 'string' && raw.length > content.length;
		for (const line of content.split('\n').slice(0, 61)) {
			if (!line.trim()) continue;
			if (data.length >= 60) {
				omitted = true;
				break;
			}
			try {
				const event: unknown = JSON.parse(line);
				const category = ownData(event, 'category');
				const elapsedMs = ownData(event, 'elapsedMs');
				if (
					typeof category !== 'string' ||
					!['panic', 'error', 'startup', 'event'].includes(category) ||
					typeof elapsedMs !== 'number' ||
					!Number.isFinite(elapsedMs) ||
					elapsedMs < 0
				) {
					omitted = true;
					continue;
				}
				data.push({ category, elapsedMs });
			} catch {
				omitted = true;
			}
		}
		report.native = {
			interruptedSession: ownData(tail, 'interruptedSession') === true,
			truncated: omitted || ownData(tail, 'truncated') === true,
			data
		};
		report.captureStatus.native = 'captured';
		return this.snapshot(report, false);
	}
}

export function createReporter(options: ReporterOptions): Reporter {
	return new Reporter(options);
}
