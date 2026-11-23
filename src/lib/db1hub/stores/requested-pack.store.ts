// 🔍 SEARCH: db1hub requested pack store - cross-component pack switch (e.g. top bar "Ask AI" opens AI panel)
import { writable } from 'svelte/store';
import type { PackId } from '../types/db1hub.types';

// Set by the app shell (tab bar), consumed by DbHubShell — works both before first
// mount (pending value applied on subscribe) and while the shell is already live.
export const requestedPack = writable<PackId | null>(null);

export function requestPack(pack: PackId) {
	requestedPack.set(pack);
}
