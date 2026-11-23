export type CrashReportLevel = 'off' | 'crashOnly' | 'crashPerf' | 'full';

export interface DiagnosticSettings {
	settingsLoaded: boolean;
	telemetryEnabled: boolean;
	crashReportLevel: string;
}

export interface DiagnosticPolicy {
	allowReport: boolean;
	allowDiagnostics: boolean;
	allowTelemetry: boolean;
	allowNative: boolean;
	performanceOnly: boolean;
	level: CrashReportLevel;
	settingsLoaded: boolean;
}

/** Pending settings permit category-only local recovery evidence. Off permits no report. */
export function resolvePolicy(settings?: Partial<DiagnosticSettings>): DiagnosticPolicy {
	const loaded = settings?.settingsLoaded === true;
	const configured = settings?.crashReportLevel;
	const level: CrashReportLevel = !loaded
		? 'crashOnly'
		: configured === 'off' ||
			  configured === 'crashOnly' ||
			  configured === 'crashPerf' ||
			  configured === 'full'
			? configured
			: 'off';
	const allowReport = level !== 'off';
	const allowDiagnostics = loaded && settings?.telemetryEnabled === true && allowReport;
	return Object.freeze({
		level,
		settingsLoaded: loaded,
		allowReport,
		allowDiagnostics,
		allowTelemetry: allowDiagnostics && (level === 'crashPerf' || level === 'full'),
		allowNative: allowDiagnostics && level === 'full',
		performanceOnly: level === 'crashPerf'
	});
}
