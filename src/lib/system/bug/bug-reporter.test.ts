import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { get } from 'svelte/store';
vi.mock('$lib/system/logging/logger-tauri', () => ({ logEx: vi.fn() }));
vi.mock('$lib/system/GPS', () => ({
	gps: {
		startProcess: vi.fn(),
		onCancel: vi.fn(() => () => {}),
		finishProcess: vi.fn(),
		updateActivity: vi.fn()
	}
}));
import { bugReporter } from './bug-reporter';
import { configureDiagnosticPolicy } from './diagnostic-policy';
import { log, logStore } from '$lib/system/logging/log-srvice';
import { telemetry } from '$lib/system/telemetry/telemetry-service';
import { operationsStore } from '$lib/system/operations/operation-manager';
const full = { settingsLoaded: true, telemetryEnabled: true, crashReportLevel: 'full' };
const seed = (phase: 'running' | 'completed', id: string) =>
	operationsStore.upsert({
		opId: id,
		kind: 'copy',
		panel: 'P2',
		phase,
		createdAt: 1,
		updatedAt: 2,
		progress: 25,
		folders: 0,
		files: 1,
		sizeBytes: 128
	});
beforeEach(() => {
	configureDiagnosticPolicy(full);
	log.configure({ level: 'error', telemetryEnabled: false });
});
afterEach(() => {
	operationsStore.clear();
	log.clear();
	telemetry.clear();
	configureDiagnosticPolicy({ ...full, telemetryEnabled: false });
});
describe('FilesUP diagnostic providers', () => {
	it('aggregates allowed evidence and separates active from recently completed work', () => {
		log.error('test.bug', 'secret raw text', { code: 'E_TEST' });
		telemetry.track('test.event', { flag: true });
		seed('running', 'active');
		seed('completed', 'finished');
		const before = telemetry.flush();
		const payload = bugReporter.buildPayload('Crash summary', 'password=private');
		expect(payload.schemaVersion).toBe(1);
		expect(payload.reportId).toBeTruthy();
		expect(payload.logs).toHaveLength(1);
		expect(payload.telemetry).toHaveLength(1);
		expect(payload.activeOps).toHaveLength(1);
		expect(payload.recentCompletedOps).toHaveLength(1);
		expect(payload.devTail).toEqual({ lines: [], truncated: false });
		expect(payload.captureStatus.devTail).toBe('captured');
		expect(telemetry.flush()).toEqual(before);
		expect(JSON.stringify(payload)).not.toContain('secret raw text');
		expect(JSON.stringify(payload)).not.toContain('private');
	});
	it('does not buffer diagnostics before settings or with telemetry off', () => {
		configureDiagnosticPolicy({
			settingsLoaded: false,
			telemetryEnabled: true,
			crashReportLevel: 'full'
		});
		log.error('test', 'private');
		telemetry.track('test', { flag: true });
		expect(get(logStore)).toEqual([]);
		expect(telemetry.flush()).toEqual([]);
		const report = bugReporter.capture(new Error('private')).report;
		expect(report.firstCause).toEqual({ category: 'runtime' });
		expect(report.logs).toEqual([]);
	});
	it('purges buffers and invalidates a reviewed report synchronously on a privacy downgrade', () => {
		telemetry.track('test.event');
		log.error('test', 'private');
		const snapshot = bugReporter.review(bugReporter.capture(null));
		configureDiagnosticPolicy({ ...full, telemetryEnabled: false });
		expect(telemetry.flush()).toEqual([]);
		expect(get(logStore)).toEqual([]);
		expect(bugReporter.isCurrent(snapshot)).toBe(false);
		expect(() => bugReporter.review(snapshot, 'private')).toThrow();
	});
	it('does not discard evidence or invalidate review when settings policy is unchanged', () => {
		telemetry.track('test.event');
		const snapshot = bugReporter.review(bugReporter.capture(null));
		configureDiagnosticPolicy({ ...full });
		expect(telemetry.flush()).toHaveLength(1);
		expect(bugReporter.isCurrent(snapshot)).toBe(true);
	});
	it('enforces each report level without leaking paths, URLs, secrets or free diagnostic text', () => {
		for (const level of ['off', 'crashOnly', 'crashPerf', 'full']) {
			configureDiagnosticPolicy({ ...full, crashReportLevel: level });
			telemetry.track('perf.render', { durationMs: 10 });
			telemetry.track('op.failed', { error: 'private' });
			log.error('test', 'C:\\Users\\private https://secret.invalid token=secret', {
				code: 'E_TEST',
				path: '/private',
				token: 'abc'
			});
			const snapshot = bugReporter.capture(null);
			expect(snapshot.report.telemetry.length).toBe(
				level === 'full' ? 2 : level === 'crashPerf' ? 1 : 0
			);
			expect(snapshot.json).not.toMatch(/private|secret.invalid|token=secret|"token"/);
			if (level === 'off') expect(snapshot.report.category).toBe('disabled');
		}
	});
});
