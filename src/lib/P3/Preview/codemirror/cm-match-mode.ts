// 🔍 SEARCH: "match mode" | "starts with" | "ends with" - Contains / Starts with / Ends
// with, shared by the P3 find widget (cm-find-widget.svelte) and the Global Search Find
// bar (global-search-v1/find-bar.svelte). Pure helper: no editor or file-system access.
// Starts/Ends wrap the escaped term with word boundaries + a wildcard side (\w*); the
// regex toggle only applies in Contains mode (combining both would be ambiguous).

export type MatchMode = 'contains' | 'starts' | 'ends';

/** Glyph of each mode, shown on the Match mode control and its menu rows. */
export const MATCH_MODE_ICON: Record<MatchMode, string> = {
	contains: '*a*',
	starts: 'a*',
	ends: '*a'
};

export function escapeRegExp(text: string): string {
	return text.replace(/[.*+?^${}()|[\]\\]/g, '\\$&');
}

export function modePattern(term: string, mode: MatchMode): string {
	const esc = escapeRegExp(term);
	return mode === 'starts' ? `\\b${esc}\\w*` : `\\w*${esc}\\b`;
}
