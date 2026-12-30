import { describe, expect, it } from 'vitest';
import { readFileSync, writeFileSync } from 'node:fs';
import { createReporter, type CrashReport } from '../core';
const fixtureFile = new URL('./fixtures/native-contract.json', import.meta.url);
const pending = {
	label: 'pending',
	settingsLoaded: false,
	telemetryEnabled: false,
	crashReportLevel: 'crashOnly',
	policy: 1
};
const crash = {
	label: 'crash',
	settingsLoaded: true,
	telemetryEnabled: true,
	crashReportLevel: 'crashOnly',
	policy: 5
};
const cases = [
	pending,
	{
		label: 'off',
		settingsLoaded: true,
		telemetryEnabled: false,
		crashReportLevel: 'off',
		policy: 0
	},
	{
		label: 'minimal',
		settingsLoaded: true,
		telemetryEnabled: false,
		crashReportLevel: 'full',
		policy: 3
	},
	crash,
	{
		label: 'performance',
		settingsLoaded: true,
		telemetryEnabled: true,
		crashReportLevel: 'crashPerf',
		policy: 6
	},
	{
		label: 'full',
		settingsLoaded: true,
		telemetryEnabled: true,
		crashReportLevel: 'full',
		policy: 7
	}
];

const devTail = {
	lines: ['144|P2T|READDIR_START|D:\\|count=11 total=11', '148090|P2T|TRFR|D:\\|TMPD full-refresh'],
	truncated: true
};

const failure = {
	name: 'TypeError',
	code: 'E_TEST',
	message: 'Cannot read properties of undefined (reading items)',
	stack: 'at loadChildren (http://localhost:1420/src/app.ts:118:42)\nat onClick (C:\\example\\app.ts:57:9)'
};

function makeReporter(withDevTail = false) {
	return createReporter({
		sessionId: 'contract-session',
		buildId: 'contract-build',
		id: () => 'contract-report',
		clock: () => 123,
		providers: {
			logs: () => [
				{ level: 'error', scope: 'test', message: 'private', details: { code: 'E_TEST' } }
			],
			telemetry: () => [
				{ type: 'perf.render', data: { durationMs: 10 } },
				{ type: 'op.completed', data: { kind: 'copy' } }
			],
			operations: () => [
				{ opId: 'test-op', kind: 'copy', phase: 'running', path: 'C:\\private', files: 2 }
			],
			...(withDevTail ? { devTail: () => devTail } : {})
		}
	});
}

function fixtures() {
	const snapshots = cases.map((settings) => {
		const reporter = makeReporter();
		reporter.setPolicy(settings);
		let snapshot = reporter.capture(failure, { fatal: true });
		if (settings.label === 'full')
			snapshot = reporter.reviewNative(snapshot, {
				interruptedSession: true,
				truncated: false,
				content: '{"category":"panic","elapsedMs":12}\n'
			});
		snapshot = reporter.reviewComment(
			snapshot,
			'password=secret C:\\private https://private.invalid'
		);
		return {
			label: settings.label,
			policy: settings.policy,
			accepted: settings.policy !== 0,
			json: snapshot.json
		};
	});
	const reporter = makeReporter(true);
	reporter.setPolicy(pending);
	const pendingTail = reporter.capture(failure, { fatal: true });
	reporter.setPolicy(crash);
	const crashTail = reporter.capture(failure, { fatal: true });
	const reject = (label: string, policy: number, base: CrashReport, patch: Partial<CrashReport>) => ({
		label,
		policy,
		accepted: false,
		json: JSON.stringify({ ...base, ...patch })
	});
	return [
		...snapshots,
		{ label: 'dev-tail-crash-only', policy: pending.policy, accepted: true, json: pendingTail.json },
		{ label: 'dev-tail-cause-text', policy: crash.policy, accepted: true, json: crashTail.json },
		reject('dev-tail-oversize', crash.policy, crashTail.report, {
			devTail: { lines: Array.from({ length: 101 }, (_, i) => String(i)), truncated: false }
		}),
		reject('first-cause-message-without-telemetry', pending.policy, pendingTail.report, {
			firstCause: { category: 'fatal', message: failure.message }
		}),
		reject('first-cause-stack-needs-redaction', crash.policy, crashTail.report, {
			firstCause: { category: 'fatal', stack: failure.stack }
		})
	];
}
describe('TypeScript to native storage contract', () => {
	it('keeps the native validation fixture synchronized with actual frozen core snapshots', () => {
		const actual = fixtures();
		if (process.env.UPDATE_NATIVE_FIXTURES === '1')
			writeFileSync(fixtureFile, JSON.stringify(actual, null, 2) + '\n');
		expect(JSON.parse(readFileSync(fixtureFile, 'utf8'))).toEqual(actual);
	});
});
