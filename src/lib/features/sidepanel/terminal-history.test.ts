// @vitest-environment jsdom
import { beforeEach, expect, it, vi } from 'vitest';

vi.mock('./p0-bridge', () => ({
	runTerminalCommand: vi.fn(() => ({
		promise: Promise.resolve('exit status: 0'),
		stop: vi.fn()
	}))
}));
vi.mock('$lib/global-search-v1/seed-path', () => ({ seedFromActivePanel: () => '' }));

const key = 'filesup:terminal-history';
const commands = Array.from({ length: 20 }, (_, index) => `echo ${index}`);

beforeEach(() => {
	vi.resetModules();
	localStorage.clear();
});

it('keeps history unique and most recent first, with favorites surviving eviction and reload', async () => {
	localStorage.setItem(key, JSON.stringify(commands.map((command) => ({ command, favorite: false }))));
	const { executeTerminalCommand, terminalHistory } = await import('./terminal.store.svelte');
	terminalHistory.toggleFavorite(commands[19]);
	await executeTerminalCommand(` ${commands[10]} `);
	await executeTerminalCommand('echo new');

	expect(terminalHistory.entries).toHaveLength(20);
	expect(terminalHistory.entries.slice(0, 2).map((entry) => entry.command)).toEqual(['echo new', commands[10]]);
	expect(terminalHistory.entries.filter((entry) => entry.command === commands[10])).toHaveLength(1);
	expect(terminalHistory.entries.some((entry) => entry.command === commands[18])).toBe(false);

	vi.resetModules();
	const reloaded = (await import('./terminal.store.svelte')).terminalHistory;
	expect(reloaded.entries.at(-1)).toEqual({ command: commands[19], favorite: true });
	reloaded.remove(commands[19]);
	expect(reloaded.entries).toHaveLength(19);
	reloaded.clear();
	expect(JSON.parse(localStorage.getItem(key)!)).toEqual([]);
});

it('runs a new command when all 20 entries are favorites and retains the saved favorites', async () => {
	const saved = commands.map((command) => ({ command, favorite: true }));
	localStorage.setItem(key, JSON.stringify(saved));
	const { executeTerminalCommand, terminalHistory } = await import('./terminal.store.svelte');
	const { runTerminalCommand } = await import('./p0-bridge');

	await executeTerminalCommand('echo new');

	expect(runTerminalCommand).toHaveBeenCalledWith('echo new', '', expect.any(Function));
	expect(terminalHistory.entries).toEqual(saved);
});
