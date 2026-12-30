import { safeLocalStorageGet, safeLocalStorageSet } from '$lib/shared/safe-storage';
import { seedFromActivePanel } from '$lib/global-search-v1/seed-path';
import { runTerminalCommand } from './p0-bridge';
import { p0Panels } from './p0-panels.svelte';

interface HistoryEntry {
	command: string;
	favorite: boolean;
}

const HISTORY_KEY = 'filesup:terminal-history';
const HISTORY_LIMIT = 20;
const OUTPUT_LIMIT = 200_000;

function loadHistory(): HistoryEntry[] {
	if (typeof window === 'undefined') return [];
	const value = safeLocalStorageGet<unknown>(HISTORY_KEY, []);
	if (!Array.isArray(value)) return [];

	const history = new Map<string, HistoryEntry>();
	for (const entry of value) {
		if (typeof entry?.command !== 'string') continue;
		const command = entry.command.trim();
		if (!command || history.has(command)) continue;
		history.set(command, { command, favorite: entry.favorite === true });
		if (history.size === HISTORY_LIMIT) break;
	}
	return [...history.values()];
}

let entries = $state<HistoryEntry[]>(loadHistory());
let activeRun: ReturnType<typeof runTerminalCommand> | undefined;

export const terminal = $state({ output: '', running: false, stopping: false });

function saveHistory(history: HistoryEntry[]) {
	entries = history;
	safeLocalStorageSet(HISTORY_KEY, history);
}

export const terminalHistory = {
	get entries() { return entries; },
	toggleFavorite(command: string) {
		saveHistory(entries.map((entry) =>
			entry.command === command ? { ...entry, favorite: !entry.favorite } : entry
		));
	},
	remove(command: string) {
		saveHistory(entries.filter((entry) => entry.command !== command));
	},
	clear() {
		saveHistory([]);
	}
};

function rememberCommand(command: string) {
	const existing = entries.find((entry) => entry.command === command);
	const history = [
		existing ?? { command, favorite: false },
		...entries.filter((entry) => entry.command !== command)
	];
	if (history.length > HISTORY_LIMIT) {
		// When every existing row is a favorite, only the new command can be evicted.
		let oldest = history.length - 1;
		while (history[oldest].favorite) oldest--;
		history.splice(oldest, 1);
	}
	saveHistory(history);
}

function appendOutput(text: string) {
	if (text) terminal.output = (terminal.output + text).slice(-OUTPUT_LIMIT);
}

export async function executeTerminalCommand(input: string): Promise<void> {
	const command = input.trim();
	if (!command || terminal.running) return;
	p0Panels.terminal = true;
	terminal.running = true;

	const cwd = seedFromActivePanel();
	appendOutput(`${terminal.output ? '\n' : ''}${cwd}> ${command}\n`);
	try {
		rememberCommand(command);
		activeRun = runTerminalCommand(command, cwd, appendOutput);
		const status = await activeRun.promise;
		appendOutput(`\n${status}\n`);
	} catch (error) {
		appendOutput(error === 'E_CANCELED' ? '\nStopped\n' : `\n${String(error)}\n`);
	} finally {
		activeRun = undefined;
		terminal.running = false;
		terminal.stopping = false;
	}
}

export async function stopTerminalCommand(): Promise<void> {
	const run = activeRun;
	if (!run || terminal.stopping) return;
	terminal.stopping = true;
	try {
		await run.stop();
	} catch (error) {
		if (activeRun !== run) return;
		appendOutput(`\n${String(error)}\n`);
		terminal.stopping = false;
	}
}
