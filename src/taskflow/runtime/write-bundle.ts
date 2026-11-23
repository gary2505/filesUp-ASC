import { createReporter } from '../../../crash-reporting/core';
import {
	createTauriDiagnostics,
	type BundleWriteResult
} from '../../../crash-reporting/adapters/tauri';

/** Persist one frozen core JSON report. Legacy taskflow text is minimized before native IPC. */
export async function writeBundle(md: string): Promise<BundleWriteResult> {
	if (md.length > 256 * 1024) {
		return { ok: false, path: null, bytes: 0, error: 'report-byte-limit', reportId: null };
	}
	try {
		const { invoke } = await import('@tauri-apps/api/core');
		const storage = createTauriDiagnostics(invoke);
		let json = md;
		let isSnapshot = false;
		try {
			const value = JSON.parse(md);
			isSnapshot = value?.schemaVersion === 1 && typeof value.reportId === 'string';
		} catch {
			/* Legacy markdown is never persisted as raw diagnostic text. */
		}
		if (!isSnapshot) {
			const id = await storage.identity();
			const reporter = createReporter({
				sessionId: 'taskflow',
				buildId: 'filesup',
				...(id ? { id: () => id } : {})
			});
			json = reporter.capture(null, { fatal: true }).json;
		}
		return await storage.save(json);
	} catch {
		return { ok: false, path: null, bytes: 0, error: 'report-storage-unavailable', reportId: null };
	}
}
