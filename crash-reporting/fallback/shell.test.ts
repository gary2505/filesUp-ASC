import { afterEach, describe, expect, it, vi } from 'vitest';
import { JSDOM, VirtualConsole } from 'jsdom';
import { readFileSync } from 'node:fs';
import { Script } from 'node:vm';
import { fileURLToPath } from 'node:url';
import { createRecoveryTemplate, getRecoveryCspHashes } from './template.mjs';

const shellSource = readFileSync(new URL('./shell.js', import.meta.url), 'utf8');
const appTemplate = readFileSync(new URL('../../src/app.template.html', import.meta.url), 'utf8')
	.replace(
		'<!-- filesup:recovery-style -->',
		'<style>' + readFileSync(new URL('./styles.css', import.meta.url), 'utf8') + '</style>'
	)
	.replace(
		'<!-- filesup:recovery-view -->',
		readFileSync(new URL('./view.html', import.meta.url), 'utf8')
	);
const instances: JSDOM[] = [];
const storageKey = 'filesup.recovery.boots.v1';

type Shell = {
	fatal(cause: unknown): boolean;
	successfulBoot(): boolean;
	isFatal(): boolean;
	minimalMode: boolean;
	getCause(): { category: string; message: string };
	getReportId(): string;
	getSecondaryCount(): number;
	setSnapshot(json: string, options?: unknown): boolean;
	setPolicy(policy: unknown): void;
	setSaveHandler(handler: unknown): void;
	review(): string | null;
	getReviewedSnapshot(): string | null;
	copy(): Promise<boolean>;
	download(): boolean;
	save(): Promise<boolean>;
	email(): boolean;
};

function host(
	options: {
		config?: Record<string, unknown>;
		storage?: Record<string, string>;
		session?: Record<string, string>;
		blockedStorage?: boolean;
		deferReady?: boolean;
		html?: string;
	} = {}
) {
	const dom = new JSDOM(options.html || appTemplate, {
		url: 'https://host.invalid/private?token=must-not-leak',
		runScripts: 'outside-only',
		pretendToBeVisual: true,
		virtualConsole: new VirtualConsole()
	});
	instances.push(dom);
	const win = dom.window;
	let now = 1700000000000;
	let nextId = 1;
	const timers = new Map<number, { callback: () => void; at: number }>();
	win.Date.now = () => now;
	win.setTimeout = ((callback: () => void, delay = 0) => {
		const id = nextId++;
		timers.set(id, { callback, at: now + Number(delay) });
		return id;
	}) as typeof win.setTimeout;
	win.clearTimeout = (id: number) => {
		timers.delete(id);
	};
	if (options.blockedStorage) {
		['localStorage', 'sessionStorage'].forEach((name) =>
			Object.defineProperty(win, name, {
				get() {
					throw new Error('blocked');
				}
			})
		);
	} else {
		Object.entries(options.storage || {}).forEach(([key, value]) =>
			win.localStorage.setItem(key, value)
		);
		Object.entries(options.session || {}).forEach(([key, value]) =>
			win.sessionStorage.setItem(key, value)
		);
	}
	const source = shellSource.replace(
		'/* FILESUP_RECOVERY_CONFIG */ {}',
		JSON.stringify({
			appId: 'filesup',
			buildId: 'test-build',
			watchdogMs: 30000,
			healthyMs: 1000,
			...options.config
		})
	);
	new Script(source).runInContext(dom.getInternalVMContext());
	if (!options.deferReady) win.document.dispatchEvent(new win.Event('DOMContentLoaded'));
	const recovery = (win as unknown as { __filesupRecovery: Shell }).__filesupRecovery;
	function advance(ms: number) {
		const end = now + ms;
		for (;;) {
			const next = [...timers.entries()]
				.filter(([, timer]) => timer.at <= end)
				.sort((a, b) => a[1].at - b[1].at)[0];
			if (!next) break;
			timers.delete(next[0]);
			now = next[1].at;
			next[1].callback();
		}
		now = end;
	}
	function errorOn(tag: string, optional = false) {
		const target = win.document.createElement(tag);
		if (optional) target.setAttribute('data-recovery-optional', 'true');
		win.document.body.append(target);
		target.dispatchEvent(new win.Event('error'));
	}
	function reject(reason: unknown) {
		const event = new win.Event('unhandledrejection', { cancelable: true });
		Object.defineProperty(event, 'reason', { value: reason });
		win.dispatchEvent(event);
	}
	return {
		dom,
		win,
		recovery,
		source,
		advance,
		errorOn,
		reject,
		status: () => win.document.getElementById('recovery-status')?.textContent || ''
	};
}

afterEach(() => {
	instances.splice(0).forEach((dom) => dom.window.close());
});

describe('independent early recovery shell', () => {
	it('injects the same source before generated imports and works in a second minimal host', () => {
		const path = createRecoveryTemplate(
			fileURLToPath(new URL('../../', import.meta.url)),
			{},
			fileURLToPath(new URL('../../.svelte-kit/recovery-shell-test.html', import.meta.url))
		);
		const generated = readFileSync(path, 'utf8');
		expect(generated.indexOf('function installRecovery')).toBeLessThan(
			generated.indexOf('%sveltekit.head%')
		);
		expect(generated).not.toContain('%sveltekit.nonce%');
		const hashes = getRecoveryCspHashes(path);
		expect(hashes.script).toMatch(/^sha256-[A-Za-z0-9+/]+=*$/);
		expect(hashes.style).toMatch(/^sha256-[A-Za-z0-9+/]+=*$/);
		expect(shellSource).not.toMatch(/\bimport\s|\$lib|sveltekit/);
		const { recovery } = host({
			html: '<main id="error-fallback" hidden><h1 id="recovery-title" tabindex="-1">Recovery</h1><p id="recovery-status"></p><pre id="error-details"></pre></main><div class="app-body">Other host</div>'
		});
		expect(recovery.fatal({ category: 'startup' })).toBe(true);
		expect(JSON.parse(recovery.review()!).firstCause).toEqual({ category: 'startup' });
	});

	it('captures critical SCRIPT resource errors before DOM readiness and ignores optional assets', () => {
		const { win, recovery, errorOn } = host({ deferReady: true });
		errorOn('img');
		errorOn('link');
		errorOn('script', true);
		expect(recovery.isFatal()).toBe(false);
		errorOn('script');
		expect(recovery.getCause().category).toBe('resource');
		win.document.dispatchEvent(new win.Event('DOMContentLoaded'));
		expect(win.document.getElementById('error-fallback')?.hidden).toBe(false);
		expect(win.document.querySelector<HTMLElement>('.app-body')?.hidden).toBe(true);
	});

	it('keeps the first immutable safe cause, installs once and rate-limits secondary failures', () => {
		const { win, dom, source, recovery, advance } = host();
		const events = vi.fn();
		win.addEventListener('filesup:fatal', events);
		recovery.fatal({
			category: 'startup',
			message: 'secret C:\\Users\\private https://private/?token=x'
		});
		new Script(source).runInContext(dom.getInternalVMContext());
		for (let i = 0; i < 1000; i++) recovery.fatal({ category: 'module' });
		expect(recovery.getCause().category).toBe('startup');
		expect(Object.isFrozen(recovery.getCause())).toBe(true);
		expect(recovery.getSecondaryCount()).toBe(1);
		expect(events).toHaveBeenCalledTimes(1);
		advance(5000);
		recovery.fatal({ category: 'module' });
		expect(recovery.getSecondaryCount()).toBe(2);
		expect(recovery.review()).not.toMatch(/private|token=|C:\\|host.invalid/);
	});

	it('routes early startup rejection and module imports to fatal, while ignoring cancellation', () => {
		const first = host();
		first.reject({ name: 'AbortError' });
		expect(first.recovery.isFatal()).toBe(false);
		first.reject(new Error('startup problem'));
		expect(first.recovery.getCause().category).toBe('startup');
		const second = host();
		second.recovery.successfulBoot();
		second.reject(new Error('ordinary runtime failure'));
		expect(second.recovery.isFatal()).toBe(false);
		second.reject(new Error('Failed to fetch dynamically imported module: private URL'));
		expect(second.recovery.getCause().category).toBe('module');
	});

	it('keeps bounded boot-error text in the minimal report and strips it when detail is disallowed', () => {
		const { recovery } = host();
		const failure = new Error(
			'Failed to fetch dynamically imported module: http://host.invalid/app.js'
		);
		failure.stack = 'Error: boot\n    at http://host.invalid/app.js:1:2';
		expect(recovery.fatal({ category: 'startup', error: failure })).toBe(true);
		const firstCause = JSON.parse(recovery.review()!).firstCause;
		expect(firstCause.category).toBe('startup');
		expect(firstCause.message).toBe(
			'Failed to fetch dynamically imported module: http://host.invalid/app.js'
		);
		expect(firstCause.stack).toBe('Error: boot\n    at http://host.invalid/app.js:1:2');
		recovery.setPolicy({ allowExport: true, allowPersist: true, allowDetail: false });
		expect(JSON.parse(recovery.review()!).firstCause).toEqual({ category: 'startup' });
	});

	it('keeps the watchdog until an explicit successful boot, including when app DOM exists', () => {
		const stalled = host();
		stalled.advance(29999);
		expect(stalled.recovery.isFatal()).toBe(false);
		stalled.advance(1);
		expect(stalled.recovery.getCause().category).toBe('watchdog');
		const slow = host();
		slow.advance(29000);
		slow.recovery.successfulBoot();
		slow.advance(100000);
		expect(slow.recovery.isFatal()).toBe(false);
		const background = host();
		Object.defineProperty(background.win.document, 'visibilityState', {
			configurable: true,
			value: 'hidden'
		});
		background.advance(30000);
		expect(background.recovery.isFatal()).toBe(false);
		Object.defineProperty(background.win.document, 'visibilityState', { value: 'visible' });
		background.advance(30000);
		expect(background.recovery.isFatal()).toBe(true);
	});

	it('counts unfinished boots per build, resets only after health and handles storage denial', () => {
		const seed = JSON.stringify({
			appId: 'filesup',
			buildId: 'test-build',
			count: 2,
			attemptId: 'old',
			updatedAt: 1700000000000
		});
		const { win, recovery, advance } = host({ storage: { [storageKey]: seed } });
		expect(win.document.getElementById('boot-recovery-options')?.hidden).toBe(false);
		recovery.successfulBoot();
		advance(999);
		expect(JSON.parse(win.localStorage.getItem(storageKey)!).count).toBe(3);
		advance(1);
		expect(JSON.parse(win.localStorage.getItem(storageKey)!).count).toBe(0);
		const newBuild = host({ storage: { [storageKey]: seed }, config: { buildId: 'new-build' } });
		expect(JSON.parse(newBuild.win.localStorage.getItem(storageKey)!).count).toBe(1);
		const denied = host({ blockedStorage: true });
		denied.recovery.fatal({ category: 'startup' });
		expect(JSON.parse(denied.recovery.review()!).logs).toEqual([]);
		denied.win.document.getElementById('recovery-minimal')?.click();
		expect(denied.status()).toContain('storage is unavailable');
	});

	it('does not reset failed boot evidence when a fatal error follows successful boot too soon', () => {
		const { win, recovery, advance } = host();
		recovery.successfulBoot();
		advance(999);
		recovery.fatal({ category: 'runtime' });
		advance(1);
		expect(JSON.parse(win.localStorage.getItem(storageKey)!).count).toBe(1);
	});

	it('selects minimal mode explicitly for one launch without erasing unrelated user state', () => {
		const first = host({ storage: { 'filesup.settings': 'preserved' } });
		expect(first.recovery.minimalMode).toBe(false);
		first.recovery.fatal({ category: 'startup' });
		first.win.document.getElementById('recovery-minimal')?.click();
		expect(first.win.sessionStorage.getItem('filesup.recovery.minimal.once')).toBe('test-build');
		expect(first.win.localStorage.getItem('filesup.settings')).toBe('preserved');
		const next = host({ session: { 'filesup.recovery.minimal.once': 'test-build' } });
		expect(next.recovery.minimalMode).toBe(true);
		expect(next.win.sessionStorage.getItem('filesup.recovery.minimal.once')).toBeNull();
	});
});

describe('reviewed fallback report actions', () => {
	it('freezes preview/copy/download/save evidence and invalidates comment or evidence changes', async () => {
		const { win, recovery } = host();
		recovery.fatal({ category: 'startup' });
		const safe = JSON.stringify({
			schemaVersion: 1,
			reportId: 'test-report',
			summary: 'Safe summary',
			evidence: [1, 2]
		});
		recovery.setPolicy({ allowComments: true });
		expect(recovery.setSnapshot(safe, { redactComment: () => '[redacted]' })).toBe(true);
		const comment = win.document.getElementById('crash-user-comment') as HTMLTextAreaElement;
		comment.value = 'token=secret';
		comment.dispatchEvent(new win.Event('input'));
		expect(recovery.getReviewedSnapshot()).toBeNull();
		const snapshot = recovery.review()!;
		const clipboard = vi.fn().mockResolvedValue(undefined);
		Object.defineProperty(win.navigator, 'clipboard', { value: { writeText: clipboard } });
		const saved = vi
			.fn()
			.mockResolvedValue({ ok: true, path: 'C:\\private\\bundle.json', bytes: 42 });
		recovery.setSaveHandler(saved);
		const blob = vi.fn().mockReturnValue('blob:test');
		win.URL.createObjectURL = blob;
		win.URL.revokeObjectURL = vi.fn();
		expect(await recovery.copy()).toBe(true);
		expect(recovery.download()).toBe(true);
		expect(await recovery.save()).toBe(true);
		expect(clipboard).toHaveBeenCalledWith(snapshot);
		expect(saved).toHaveBeenCalledWith(snapshot);
		expect(win.document.getElementById('error-details')?.textContent).toBe(snapshot);
		expect(snapshot).toContain('[redacted]');
		expect(snapshot).not.toContain('secret');
		const downloaded = await new Promise<string>((resolve) => {
			const reader = new win.FileReader();
			reader.onload = () => resolve(String(reader.result));
			reader.readAsText(blob.mock.calls[0][0]);
		});
		expect(downloaded).toBe(snapshot);
		comment.value = 'changed';
		comment.dispatchEvent(new win.Event('input'));
		expect(recovery.getReviewedSnapshot()).toBeNull();
		expect(await recovery.copy()).toBe(false);
		recovery.review();
		recovery.setSnapshot(safe);
		expect(recovery.getReviewedSnapshot()).toBeNull();
	});

	it('omits sensitive comments before policy load and disables off-policy exports and saves', async () => {
		const { win, recovery } = host();
		recovery.fatal({ category: 'startup' });
		(win.document.getElementById('crash-user-comment') as HTMLTextAreaElement).value =
			'private token';
		recovery.setSnapshot(JSON.stringify({ reportId: 'minimal', comment: '' }), {
			redactComment: () => 'private token'
		});
		expect(recovery.review()).not.toContain('private token');
		recovery.setPolicy({ allowExport: false, allowPersist: false });
		recovery.review();
		expect(await recovery.copy()).toBe(false);
		expect(recovery.download()).toBe(false);
		expect(await recovery.save()).toBe(false);
		expect(recovery.email()).toBe(false);
		expect(recovery.setSnapshot('{"reportId":"blocked"}')).toBe(false);
	});

	it('keeps recovery usable after clipboard denial, download failure and save failure', async () => {
		const { win, recovery, status } = host();
		recovery.fatal({ category: 'startup' });
		const snapshot = recovery.review();
		Object.defineProperty(win.navigator, 'clipboard', {
			value: { writeText: vi.fn().mockRejectedValue(new Error('denied')) }
		});
		expect(await recovery.copy()).toBe(false);
		expect(status()).toContain('Copy failed');
		expect(recovery.download()).toBe(false);
		expect(status()).toContain('Download failed');
		recovery.setSaveHandler(async () => ({ ok: false, error: 'private failure' }));
		expect(await recovery.save()).toBe(false);
		expect(status()).toContain('Local save failed');
		expect(recovery.getReviewedSnapshot()).toBe(snapshot);
		expect(win.document.getElementById('error-fallback')?.hidden).toBe(false);
	});

	it('bounds the entire encoded mail URL and acknowledges blocked/missing handlers honestly', () => {
		const { win, recovery, status } = host();
		recovery.fatal({ category: 'runtime' });
		recovery.setSnapshot(JSON.stringify({ reportId: 'report-id', summary: '😀'.repeat(15000) }));
		recovery.review();
		const open = vi.fn().mockReturnValue(null);
		win.open = open;
		expect(recovery.email()).toBe(true);
		const url = open.mock.calls[0][0];
		expect(url.length).toBeLessThanOrEqual(1800);
		expect(url).toContain('mailto:');
		expect(url).toContain('report-id');
		expect(url).not.toMatch(/token|private|%F0%9F/);
		expect(status()).toContain('delivery is not confirmed');
		open.mockImplementation(() => {
			throw new Error('blocked');
		});
		expect(recovery.email()).toBe(false);
		expect(status()).toContain('Could not open');
	});

	it('purges a prior detailed preview on policy changes and preserves bounded compact evidence', () => {
		const { win, recovery } = host();
		recovery.fatal({ category: 'startup' });
		const evidence = Array.from({ length: 1500 }, () => ({ code: 'E', flag: true }));
		expect(recovery.setSnapshot(JSON.stringify({ reportId: 'bounded', evidence }))).toBe(true);
		const reviewed = recovery.review()!;
		expect(JSON.parse(reviewed).evidence).toHaveLength(1500);
		expect(Buffer.byteLength(reviewed)).toBeLessThanOrEqual(70000);
		recovery.setPolicy({ allowExport: true, allowPersist: true, allowComments: false });
		expect(recovery.getReviewedSnapshot()).toBeNull();
		expect(win.document.getElementById('error-details')?.textContent).not.toContain('flag');
		expect(JSON.parse(recovery.review()!).evidence).toBeUndefined();
	});
	it('rejects malformed or oversized host reports and survives a throwing cause getter', () => {
		const { recovery } = host();
		expect(
			recovery.fatal({
				get category() {
					throw new Error('private');
				}
			})
		).toBe(true);
		expect(recovery.setSnapshot('not json')).toBe(false);
		expect(recovery.setSnapshot(JSON.stringify({ huge: '😀'.repeat(17000) }))).toBe(false);
		expect(JSON.parse(recovery.review()!).logs).toEqual([]);
	});

	it('provides page semantics, focus, labels and blocks hidden app keyboard actions', () => {
		const { win, recovery } = host();
		const app = win.document.querySelector('.app-body')!;
		const action = win.document.createElement('button');
		app.append(action);
		const callback = vi.fn();
		action.addEventListener('keydown', callback);
		recovery.fatal({ category: 'runtime' });
		expect(win.document.activeElement?.id).toBe('recovery-title');
		expect(win.document.getElementById('error-fallback')?.tagName).toBe('MAIN');
		expect(win.document.querySelector('label[for="crash-user-comment"]')).not.toBeNull();
		action.dispatchEvent(
			new win.KeyboardEvent('keydown', { key: 'Enter', bubbles: true, cancelable: true })
		);
		expect(callback).not.toHaveBeenCalled();
		const buttons = [...win.document.querySelectorAll<HTMLButtonElement>('#error-fallback button')];
		expect(
			buttons.every((button) => button.type === 'button' && !!button.textContent?.trim())
		).toBe(true);
		expect(appTemplate).toContain('overflow-y: auto');
		expect(appTemplate).toContain('aria-live="polite"');
	});
});
