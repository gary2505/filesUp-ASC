import { describe, expect, it, vi } from 'vitest';
import {
	boundedSerialize,
	buildMailDraft,
	classifyError,
	createReportActions,
	createReporter,
	DiagnosticBuffer,
	redactText,
	resolvePolicy,
	sanitizeEvidence,
	utf8Bytes
} from '../core';

const full = { settingsLoaded: true, telemetryEnabled: true, crashReportLevel: 'full' };
const make = (providers = {}) =>
	createReporter({
		sessionId: 'session-test',
		buildId: 'test-1',
		id: () => 'report-test',
		clock: () => 123,
		providers
	});

describe('diagnostic privacy policy', () => {
	it('defaults to category-only evidence and invokes no providers before settings', () => {
		const logs = vi.fn(() => [{ message: 'private' }]);
		const reporter = make({ logs });
		const snapshot = reporter.capture(
			new Error('password=secret C:\\Users\\private\\secret.txt https://private.invalid')
		);
		expect(snapshot.report.firstCause).toEqual({ category: 'runtime' });
		expect(snapshot.json).not.toContain('private');
		expect(logs).not.toHaveBeenCalled();
	});
	it.each(['off', 'crashOnly', 'crashPerf', 'full'])(
		'gates %s with telemetry disabled',
		(level) => {
			const provider = vi.fn(() => ['secret']);
			const reporter = make({
				logs: provider,
				telemetry: provider,
				operations: provider,
				native: provider
			});
			reporter.setPolicy({
				settingsLoaded: true,
				telemetryEnabled: false,
				crashReportLevel: level
			});
			expect(reporter.getPolicy().allowReport).toBe(level !== 'off');
			expect(reporter.capture(new Error('private')).report.logs).toEqual([]);
			expect(provider).not.toHaveBeenCalled();
		}
	);
	it.each([
		['off', false, false, false],
		['crashOnly', true, false, false],
		['crashPerf', true, true, false],
		['full', true, true, true]
	])('enforces collection levels: %s', (level, diagnostics, telemetry, native) => {
		expect(resolvePolicy({ ...full, crashReportLevel: String(level) })).toMatchObject({
			allowDiagnostics: diagnostics,
			allowTelemetry: telemetry,
			allowNative: native
		});
	});
	it('redacts before buffering and purges on policy changes', () => {
		const buffer = new DiagnosticBuffer('logs');
		expect(buffer.push({ level: 'error' })).toBe(false);
		buffer.setPolicy(full);
		buffer.push({
			level: 'error',
			message: 'private text',
			path: 'C:\\private',
			data: { code: 'E_FAIL', url: 'https://private.invalid', token: 'secret' }
		});
		const text = JSON.stringify(buffer.snapshot());
		expect(text).toContain('E_FAIL');
		expect(text).not.toMatch(/private|secret|https/);
		buffer.setPolicy({ ...full, telemetryEnabled: false });
		expect(buffer.snapshot()).toEqual([]);
	});
	it('allows only performance telemetry at crashPerf', () => {
		const buffer = new DiagnosticBuffer('telemetry');
		buffer.setPolicy({ ...full, crashReportLevel: 'crashPerf' });
		expect(buffer.push({ type: 'op.failed' })).toBe(false);
		expect(buffer.push({ type: 'perf.boot', data: { durationMs: 20 } })).toBe(true);
		expect(buffer.snapshot()).toHaveLength(1);
	});
});

describe('bounded evidence serialization', () => {
	it('handles cycles, BigInt, Error, throwing accessors and toJSON without running them', () => {
		const getter = vi.fn(() => {
			throw new Error('getter secret');
		});
		const payload: Record<string, unknown> = {
			integer: 12n,
			error: new Error('password=secret'),
			deep: {},
			toJSON: getter
		};
		payload.self = payload;
		Object.defineProperty(payload, 'getter', { enumerable: true, get: getter });
		const json = boundedSerialize(payload);
		expect(() => JSON.parse(json)).not.toThrow();
		expect(json).toContain('BigInt');
		expect(json).toContain('cycle');
		expect(json).toContain('accessor');
		expect(json).not.toContain('password=secret');
		expect(getter).not.toHaveBeenCalled();
	});
	it('bounds Unicode bytes, nesting, strings and broad objects before stringification', () => {
		const payload: Record<string, unknown> = {
			emoji: '🦄'.repeat(100_000),
			nested: { nested: { nested: 'end' } }
		};
		for (let index = 0; index < 1000; index++) payload[`item-${index}`] = 'x'.repeat(1000);
		const json = boundedSerialize(payload, {
			maxBytes: 512,
			maxDepth: 2,
			maxNodes: 12,
			maxStringLength: 64
		});
		expect(utf8Bytes(json)).toBeLessThanOrEqual(512);
		expect(() => JSON.parse(json)).not.toThrow();
	});
	it('omits free text and unknown fields while scrubbing known string fields', () => {
		const result = sanitizeEvidence({
			message: 'my unknown private text',
			path: 'C:\\private',
			data: { scope: 'https://internal.invalid/a', code: 'password=secret' }
		});
		const json = JSON.stringify(result);
		expect(json).not.toMatch(/unknown private|C:|internal|password=secret/);
		expect(json).toContain('free text');
	});
	it('scrubs paths, secrets, URLs and emails from explicitly reviewed comments', () => {
		const text = redactText(
			'copy C:\\Users\\Alice\\secret.txt /home/alice/private https://host/a?q=secret token=private alice@example.com Bearer supersecret'
		);
		expect(text).not.toMatch(/Alice|alice|https|supersecret|token=private/);
	});
});

describe('crash cause and dev tail evidence', () => {
	const crash = () => {
		const error = Object.assign(
			new Error('Cannot read props of D:\\private\\x (reading items)'),
			{ name: 'TypeError' }
		);
		error.stack =
			'Error: line\n    at loadChildren (http://localhost:1420/src/lib/x.ts:118:42)\n    at handler (D:\\app\\b.js:1:2)';
		return error;
	};
	it('captures the crash message and sanitized stack under diagnostics', () => {
		const reporter = make();
		reporter.setPolicy(full);
		const { firstCause } = reporter.capture(crash()).report;
		expect(firstCause).toMatchObject({ category: 'runtime', name: 'TypeError' });
		expect(String(firstCause.message)).toContain('Cannot read props of [PATH]');
		expect(String(firstCause.stack)).toContain('loadChildren ([URL]) 118:42');
		expect(String(firstCause.stack)).not.toMatch(/localhost|@|:\\|:\/|\bD:/);
	});
	it('keeps firstCause category-only without diagnostics', () => {
		const reporter = make();
		reporter.setPolicy({ settingsLoaded: true, telemetryEnabled: false, crashReportLevel: 'full' });
		expect(reporter.capture(crash()).report.firstCause).toEqual({ category: 'runtime' });
	});
	it('embeds the raw bounded dev tail whenever reports are allowed', () => {
		const devTail = () => ({
			lines: ['144|P2T|READDIR_START|D:\\|count=11 total=11', '148090|P2T|TRFR|D:\\|TMPD full-refresh'],
			truncated: true
		});
		const reporter = make({ devTail });
		reporter.setPolicy({
			settingsLoaded: true,
			telemetryEnabled: true,
			crashReportLevel: 'crashOnly'
		});
		const snapshot = reporter.capture(new Error('x'));
		expect(snapshot.report.devTail).toEqual(devTail());
		expect(snapshot.report.captureStatus.devTail).toBe('captured');
		reporter.setPolicy({ settingsLoaded: true, telemetryEnabled: true, crashReportLevel: 'off' });
		expect(reporter.capture(new Error('x')).report.devTail).toBeNull();
	});
	it('retains the crash-adjacent log tail instead of the head', () => {
		const logs = () =>
			Array.from({ length: 80 }, (_, index) => ({ id: index, level: 'info', scope: `s${index}` }));
		const reporter = make({ logs });
		reporter.setPolicy(full);
		const { report } = reporter.capture(new Error('x'));
		expect(report.logs).toHaveLength(60);
		expect(report.logs[0]).toEqual({ omitted: '20 older entries dropped' });
		expect(report.logs[59]).toMatchObject({ id: 79 });
	});
	it('drops the dev tail only after all other evidence on overflow', () => {
		const devTail = () => ({
			lines: Array.from({ length: 100 }, () => 'x'.repeat(200)),
			truncated: false
		});
		const reporter = createReporter({
			sessionId: 'session-test',
			buildId: 'test-1',
			id: () => 'report-test',
			providers: { devTail },
			limits: { maxBytes: 8192 }
		});
		reporter.setPolicy(full);
		const { report } = reporter.capture(new Error('x'));
		expect(report.truncated).toBe(true);
		expect(report.devTail).toBeNull();
		expect(report.captureStatus.devTail).toBe('truncated');
	});
});

describe('capture isolation and reviewed actions', () => {
	it('preserves first category when one provider fails; partitions actual phases', () => {
		const reporter = make({
			logs: () => {
				throw new Error('private');
			},
			telemetry: () => [{ type: 'perf.boot' }],
			operations: () => [
				{ opId: 'a', phase: 'running' },
				{ opId: 'b', phase: 'completed' },
				{ opId: 'c', phase: 'failed' }
			]
		});
		reporter.setPolicy(full);
		const snapshot = reporter.capture(new Error('failed'), { startup: true });
		expect(snapshot.report.category).toBe('startup');
		expect(snapshot.report.captureStatus).toMatchObject({
			logs: 'failed',
			telemetry: 'captured',
			operations: 'captured',
			native: 'unavailable'
		});
		expect(snapshot.report.activeOps).toHaveLength(1);
		expect(snapshot.report.recentCompletedOps).toHaveLength(2);
		expect(Object.isFrozen(snapshot.report.activeOps)).toBe(true);
	});
	it('freezes evidence and reviews comment separately without recollection', () => {
		const logs = vi.fn(() => [{ level: 'error', code: 'E_FAIL' }]);
		const reporter = make({ logs });
		reporter.setPolicy(full);
		const captured = reporter.capture(new Error('failed'));
		const reviewed = reporter.reviewComment(captured, 'token=secret C:\\private\\file');
		expect(captured.reviewed).toBe(false);
		expect(reviewed.reviewed).toBe(true);
		expect(reviewed.reportId).toBe(captured.reportId);
		expect(reviewed.report.logs).toEqual(captured.report.logs);
		expect(reviewed.report.comment).not.toMatch(/secret|private/);
		expect(logs).toHaveBeenCalledTimes(1);
		reporter.setPolicy({ ...full, telemetryEnabled: false });
		expect(reporter.isCurrent(reviewed)).toBe(false);
		expect(() => reporter.reviewComment(captured, '')).toThrow(/settings changed/);
	});
	it('does not make generic timeout errors fatal and recognizes typed cancellation', () => {
		expect(classifyError(new Error('network timeout'))).toMatchObject({
			fatal: false,
			category: 'runtime'
		});
		expect(
			classifyError(Object.assign(new Error('cancelled'), { name: 'AbortError' }))
		).toMatchObject({ expected: true, category: 'cancelled' });
		expect(classifyError(new Error('boot failed'), { startup: true }).fatal).toBe(true);
	});
	it('preserves unique UUID identifiers and reviews categorical native tails without recollection', () => {
		const id = 'e7d0e7e6-5f8a-4d0e-9f18-49b87748a94b';
		const logs = vi.fn(() => []);
		const reporter = createReporter({
			sessionId: id,
			buildId: 'test-1',
			id: () => id,
			providers: { logs }
		});
		reporter.setPolicy(full);
		const captured = reporter.capture(new Error('x'));
		expect(captured.reportId).toBe(id);
		expect(captured.report.sessionId).toBe(id);
		const native = reporter.reviewNative(captured, {
			interruptedSession: true,
			truncated: false,
			content:
				'{"category":"panic","elapsedMs":5,"secret":"private"}\n{"category":"private","elapsedMs":8}\nC:\\private'
		});
		expect(native.reviewed).toBe(false);
		expect(native.reportId).toBe(captured.reportId);
		expect(native.report.native).toEqual({
			interruptedSession: true,
			truncated: true,
			data: [{ category: 'panic', elapsedMs: 5 }]
		});
		expect(native.json).not.toContain('private');
		expect(logs).toHaveBeenCalledTimes(1);
		reporter.setPolicy({ ...full, crashReportLevel: 'crashOnly' });
		expect(() => reporter.reviewNative(native, {})).toThrow(/disabled/);
	});
	it('bounds encoded draft URL and reports clipboard/mail failure without claiming delivery', async () => {
		const reporter = make();
		reporter.setPolicy(full);
		const reviewed = reporter.reviewComment(reporter.capture(new Error('x')), '🦄'.repeat(4000));
		const url = buildMailDraft(reviewed, 'bugs@example.com');
		expect(url.length).toBeLessThanOrEqual(1800);
		expect(url).not.toContain('%F0%9F');
		expect(() => buildMailDraft(reviewed, `${'a'.repeat(140)}@example.com`, 256)).toThrow(/size/);
		const actions = createReportActions(
			{
				copy: async () => {
					throw new Error('denied');
				},
				download: () => {},
				openDraft: () => {}
			},
			(snapshot) => reporter.isCurrent(snapshot)
		);
		expect((await actions.copy(reviewed)).ok).toBe(false);
		expect((await actions.openDraft(reviewed, 'bugs@example.com')).message).toMatch(
			/cannot be confirmed/
		);
		expect((await actions.download(reviewed)).ok).toBe(true);
	});
});
