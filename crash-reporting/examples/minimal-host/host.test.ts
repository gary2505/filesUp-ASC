import { expect, it } from 'vitest';
import { createMinimalHost } from './host';

it('runs the portable report workflow in a second fully injected host', async () => {
	const host = createMinimalHost();
	host.logs.push({
		level: 'error',
		code: 'E_EXAMPLE',
		message: 'private host text',
		path: 'C:\\private'
	});
	const snapshot = host.capture();
	expect(snapshot.report.buildId).toBe('minimal-host-1');
	expect(snapshot.json).not.toContain('private');
	expect((await host.actions.copy(snapshot)).ok).toBe(true);
	expect((await host.actions.download(snapshot)).ok).toBe(true);
	expect((await host.actions.openDraft(snapshot, 'bugs@example.com')).ok).toBe(true);
	expect(host.readClipboard()).toBe(snapshot.json);
	expect(host.saved.get(`${snapshot.reportId}.json`)).toBe(snapshot.json);
	expect(host.readDraft()).toContain('mailto:');
});
