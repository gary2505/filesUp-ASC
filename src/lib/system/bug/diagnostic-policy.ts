import { resolvePolicy, type DiagnosticPolicy } from '../../../../crash-reporting/core/index';

type PolicyInput = NonNullable<Parameters<typeof resolvePolicy>[0]>;
let policy = resolvePolicy({
	settingsLoaded: false,
	telemetryEnabled: false,
	crashReportLevel: 'crashOnly'
});
const listeners = new Set<(policy: DiagnosticPolicy) => void>();
let nativeUpdate: Promise<unknown> = Promise.resolve();

export function getDiagnosticPolicy(): DiagnosticPolicy {
	return policy;
}

export function onDiagnosticPolicyChange(listener: (policy: DiagnosticPolicy) => void): () => void {
	listeners.add(listener);
	listener(policy);
	return () => {
		listeners.delete(listener);
	};
}

export function configureDiagnosticPolicy(input: PolicyInput): void {
	const nextPolicy = resolvePolicy(input);
	if (
		Object.keys(nextPolicy).every(
			(key) => nextPolicy[key as keyof DiagnosticPolicy] === policy[key as keyof DiagnosticPolicy]
		)
	)
		return;
	policy = nextPolicy;
	for (const listener of listeners) {
		try {
			listener(policy);
		} catch {
			/* One host consumer must not prevent privacy purges elsewhere. */
		}
	}
	if (typeof window !== 'undefined') {
		window.dispatchEvent(new CustomEvent('filesup:diagnostic-policy'));
		if ('__TAURI_INTERNALS__' in window) {
			const next = { telemetryEnabled: policy.allowDiagnostics, crashReportLevel: policy.level };
			nativeUpdate = nativeUpdate
				.catch(() => {})
				.then(async () => {
					const { invoke } = await import('@tauri-apps/api/core');
					await invoke('set_diagnostic_policy', next);
				})
				.catch(() => {
					/* Recovery works even if native diagnostics are unavailable. */
				});
		}
	}
}
