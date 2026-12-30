// 🔍 SEARCH: "find history" | "recent searches" - recent-search history shared by the two
// find inputs: the P3 find widget (cm-find-widget.svelte) and the Global Search Find bar
// (global-search-v1/find-bar.svelte). Each feature persists its own list in localStorage
// under its own storage key. Pure helpers: no editor or file-system access.
// Items keep a favorite flag; favorites survive the 20-item recency trim.

export type FindHistoryItem = { term: string; fav: boolean };

/** Newest non-favorites kept; favorites are not counted. */
export const MAX_FIND_HISTORY = 20;

// Avoid persisting obvious secrets/credentials/tokens in browser storage.
const SENSITIVE_TERM_RE =
	/(-----BEGIN [A-Z ]*KEY-----|eyJ[A-Za-z0-9_-]{8,}\.eyJ[A-Za-z0-9_-]{8,}\.[A-Za-z0-9_-]{8,}|\b(?:sk-[A-Za-z0-9]{16,}|sk_(?:live|test)_[A-Za-z0-9]{12,}|gh[po]_[A-Za-z0-9]{20,}|github_pat_[A-Za-z0-9_]{20,}|AIza[0-9A-Za-z_-]{20,}|AKIA[0-9A-Z]{16}|xox[baprs]-[0-9A-Za-z-]{10,}|Bearer\s+[A-Za-z0-9._-]{16,})\b|(?:password|passwd|secret|api[_-]?key|access[_-]?token|auth[_-]?token|private[_-]?key)\s*[:=]\s*\S+|\b\d{3}-\d{2}-\d{4}\b|\b(?:\d[ -]*?){13,19}\b)/i;

function isSensitiveTerm(term: string): boolean {
	if (term.length > 200) return true;
	return SENSITIVE_TERM_RE.test(term);
}

/** Identity of a history term: trimmed + case-folded, so "Preview", " preview " and
 *  "PREVIEW" are one entry — the list must never show the same search twice. */
function termKey(term: string): string {
	return term.trim().toLowerCase();
}

/** Favorites always survive; non-favorites are trimmed to the newest MAX_FIND_HISTORY items.
 *  The list stays UNIQUE: the first (newest) spelling of a term wins, its older case /
 *  space variants are dropped. */
export function trimFindHistory(items: FindHistoryItem[]): FindHistoryItem[] {
	const seen = new Set<string>();
	const out: FindHistoryItem[] = [];
	let nonFav = 0;
	for (const it of items) {
		const key = termKey(it.term);
		if (!key || seen.has(key) || isSensitiveTerm(it.term)) continue;
		seen.add(key);
		if (!it.fav && nonFav >= MAX_FIND_HISTORY) continue;
		if (!it.fav) nonFav++;
		out.push(it);
	}
	return out;
}

export function loadFindHistory(storageKey: string): FindHistoryItem[] {
	try {
		if (typeof localStorage === 'undefined') return [];
		const raw = localStorage.getItem(storageKey);
		if (!raw) return [];
		const parsed = JSON.parse(raw);
		if (!Array.isArray(parsed)) return [];
		// Accept legacy plain-string entries ({term, fav:false}) and {term, fav} objects.
		const items: FindHistoryItem[] = [];
		for (const entry of parsed) {
			if (typeof entry === 'string') items.push({ term: entry, fav: false });
			else if (entry && typeof entry.term === 'string') items.push({ term: entry.term, fav: !!entry.fav });
		}
		return trimFindHistory(items);
	} catch {
		return [];
	}
}

export function saveFindHistory(storageKey: string, items: FindHistoryItem[]): void {
	try {
		if (typeof localStorage === 'undefined') return;
		const kept = trimFindHistory(items);
		if (!kept.length) localStorage.removeItem(storageKey);
		else localStorage.setItem(storageKey, JSON.stringify(kept));
	} catch {
		// Ignore storage quota / private mode errors.
	}
}

/** `term` moves to the front (newest) and keeps its favorite status; any older case /
 *  space variant of the same term is replaced, so the list never shows it twice. An
 *  empty or sensitive term is never stored: `items` then comes back unchanged. */
export function recordFindTerm(items: FindHistoryItem[], term: string): FindHistoryItem[] {
	const key = termKey(term);
	if (!key || isSensitiveTerm(term)) return items;
	const fav = items.find((h) => termKey(h.term) === key)?.fav ?? false;
	return trimFindHistory([{ term, fav }, ...items.filter((h) => termKey(h.term) !== key)]);
}
