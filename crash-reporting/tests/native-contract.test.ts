import { describe, expect, it } from 'vitest';
import { readFileSync, writeFileSync } from 'node:fs';
import { createReporter } from '../core';
const fixtureFile = new URL('./fixtures/native-contract.json', import.meta.url);
const cases = [
	{
		label: 'pending',
		settingsLoaded: false,
		telemetryEnabled: false,
		crashReportLevel: 'crashOnly',
		policy: 1
	},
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
	{
		label: 'crash',
		settingsLoaded: true,
		telemetryEnabled: true,
		crashReportLevel: 'crashOnly',
		policy: 5
	},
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
function fixtures() {
	return cases.map((settings) => {
		const reporter = createReporter({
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
				]
			}
		});
		reporter.setPolicy(settings);
		let snapshot = reporter.capture(Object.assign(new Error('private'), { code: 'E_TEST' }), {
			fatal: true
		});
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
}
describe('TypeScript to native storage contract', () => {
	it('keeps the native validation fixture synchronized with actual frozen core snapshots', () => {
		const actual = fixtures();
		if (process.env.UPDATE_NATIVE_FIXTURES === '1')
			writeFileSync(fixtureFile, JSON.stringify(actual, null, 2) + '\n');
		expect(JSON.parse(readFileSync(fixtureFile, 'utf8'))).toEqual(actual);
	});
});
