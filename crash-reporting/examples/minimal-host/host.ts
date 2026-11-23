import {
	createReporter,
	createReportActions,
	DiagnosticBuffer,
	type ReportSnapshot
} from '../../core';

/** Second host: no Svelte, FilesUP stores, Tauri APIs or browser globals. */
export function createMinimalHost() {
	const policy = { settingsLoaded: true, telemetryEnabled: true, crashReportLevel: 'full' };
	const logs = new DiagnosticBuffer('logs');
	logs.setPolicy(policy);
	const saved = new Map<string, string>();
	let copied = '';
	let draft = '';
	const reporter = createReporter({
		sessionId: 'minimal-session',
		buildId: 'minimal-host-1',
		providers: { logs: () => logs.snapshot(), operations: () => [] }
	});
	reporter.setPolicy(policy);
	const actions = createReportActions(
		{
			copy: async (text) => {
				copied = text;
			},
			download: (filename, text) => {
				saved.set(filename, text);
			},
			openDraft: (url) => {
				draft = url;
			}
		},
		(snapshot) => reporter.isCurrent(snapshot)
	);
	return {
		logs,
		reporter,
		actions,
		saved,
		readClipboard: () => copied,
		readDraft: () => draft,
		capture: (): ReportSnapshot =>
			reporter.reviewComment(reporter.capture(new Error('synthetic example'), { fatal: true }), '')
	};
}
