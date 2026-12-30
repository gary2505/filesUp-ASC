import { expect, it, vi } from 'vitest';
import { isDocumentArtifact, watchDocumentLock } from './document-lock';

it('retries until the document is ready and stops when the preview closes', async () => {
	vi.useFakeTimers();
	try {
		const recheck = vi.fn().mockRejectedValueOnce(new Error()).mockResolvedValueOnce(false).mockResolvedValue(true);
		watchDocumentLock(recheck);
		await vi.advanceTimersByTimeAsync(9000);
		expect(recheck).toHaveBeenCalledTimes(3);
		const stop = watchDocumentLock(recheck);
		stop();
		await vi.advanceTimersByTimeAsync(3000);
		expect(recheck).toHaveBeenCalledTimes(3);
	} finally {
		vi.useRealTimers();
	}
});

it('filters lock and temporary names without interpreting unrelated sidecars', () => {
	for (const path of ['E:/TMP/.~lock.script.py#', '~$report.docx', '.filesup-office-a.recovery', 'code.rs~', 'data.TMP', 'file.temp', 'report.lock', 'file.LCK']) {
		expect(isDocumentArtifact(path)).toBe(true);
	}
	for (const name of ['script.py', 'drawing.dwg', 'lock.json', 'file.tmp.txt']) {
		expect(isDocumentArtifact(name)).toBe(false);
	}

});
