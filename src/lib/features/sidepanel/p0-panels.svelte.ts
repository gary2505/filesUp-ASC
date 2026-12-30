import { safeLocalStorageGet, safeLocalStorageSet } from '$lib/shared/safe-storage';

export type HomeDocument = 'documents' | 'pdf' | 'docx' | 'image' | 'compress' | 'merge' | 'split';
export type HomeView = 'home' | HomeDocument;
export type DropWorkspace = 'documents' | 'image';

type RailPreferences = { showText: boolean; position: 'left' | 'right' };
const storageKey = 'filesup-p0-rail';
const saved = typeof window === 'undefined' ? null : safeLocalStorageGet<RailPreferences | null>(storageKey, null);

export const p0Rail = $state<RailPreferences>({
	showText: saved?.showText !== false,
	position: saved?.position === 'right' ? 'right' : 'left'
});

export function updateP0Rail(preferences: Partial<RailPreferences>): void {
	Object.assign(p0Rail, preferences);
	safeLocalStorageSet(storageKey, { ...p0Rail });
}

export const p0Panels = $state({
	agent: false,
	terminal: false,
	home: null as HomeView | null
});
