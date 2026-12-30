// src/lib/global-search-v1/smart-refresh.ts
// Smart filter refresh: the result of the last disk search stays in memory as the BASE.
// A pure filter change re-shapes that base on the client instead of walking the disk
// again — but only when the change can be evaluated from the result rows themselves:
// - a filter ADDED after the base run narrows the kept result (no Rust walk);
// - removing such an added filter shows the kept base result again;
// - removing or changing a filter the base run itself used → the base does not hold
//   what that filter hid: the Tauri search runs again.
// Globs, Subfolders-off and (where the rows carry mtime) the recently-modified range
// narrow client-side. Ignore rules, hidden folders, the Comments toggles and the Text
// branch's size cap shape the WALK itself — changing them always re-runs.

import type { FilterSelection } from './search-filters';
import { basenameOf, relOf } from './path-utils';
import type { NameEntry, StatEntry, TextMatchView } from './types';

/** What the base run searched: the branch flags at run time (quickRow only in Quick mode). */
export interface BaseBranches {
	text: boolean;
	names: boolean;
	quickRow: 'recent' | 'largest' | null;
}

/** The filter selection a completed run used, kept with its results as the smart base. */
export interface FilterBase {
	sel: FilterSelection;
	branches: BaseBranches;
}

/** What a filter-only change does to the kept base result. */
export type FilterRefreshPlan =
	| { kind: 'rerun' }
	| { kind: 'none' }
	| {
			kind: 'client';
			/** Whitelist globs to enforce (offered only when the base ran with an empty Include row). */
			include: string[];
			/** Exclude globs the base did not have yet. */
			excludeAdded: string[];
			/** Subfolders turned off after the base run: only the root's own entries stay. */
			subfoldersOff: boolean;
			/** Recently-modified range (hours) added after the base run. */
			recentHours: number | null;
	  };

export function planFilterRefresh(
	base: FilterBase | null,
	cur: FilterSelection,
	branches: BaseBranches
): FilterRefreshPlan {
	if (!base) return { kind: 'rerun' };
	const b = base.sel;
	const plan: Extract<FilterRefreshPlan, { kind: 'client' }> = {
		kind: 'client',
		include: [],
		excludeAdded: [],
		subfoldersOff: false,
		recentHours: null
	};
	// Include row = whitelist: empty→set narrows; anything else widens or reshapes what
	// the base was allowed to find, so only a fresh walk can answer it.
	if (!sameGlobs(b.manualInclude, cur.manualInclude)) {
		if (b.manualInclude.length === 0 && cur.manualInclude.length > 0) plan.include = cur.manualInclude;
		else return { kind: 'rerun' };
	}
	// Exclude row = blocklist: a strict superset narrows; removing or reshaping re-runs.
	if (!sameGlobs(b.manualExclude, cur.manualExclude)) {
		if (isGlobSuperset(cur.manualExclude, b.manualExclude)) {
			const baseGlobs = new Set(b.manualExclude);
			plan.excludeAdded = cur.manualExclude.filter((g) => !baseGlobs.has(g));
		} else return { kind: 'rerun' };
	}
	// Subfolders: on→off narrows to the root's own entries; off→on re-runs.
	if (b.subfolders !== cur.subfolders) {
		if (b.subfolders && !cur.subfolders) plan.subfoldersOff = true;
		else return { kind: 'rerun' };
	}
	// Recently modified: null→value narrows only where the rows carry mtime (name
	// entries / the Recent row). The text walk applies the range while READING (matches
	// carry no time) and the Largest row ignores it — neither can narrow.
	if (b.modifiedWithinHours !== cur.modifiedWithinHours) {
		if (b.modifiedWithinHours !== null || cur.modifiedWithinHours === null) return { kind: 'rerun' };
		if (branches.text) return { kind: 'rerun' };
		if (branches.quickRow === 'largest') return { kind: 'none' };
		plan.recentHours = cur.modifiedWithinHours;
	}
	// Size cap: only the text walk reads by size (its matches carry none); name and
	// quick results are size-agnostic, so there is nothing to narrow there.
	if (b.maxFileSizeMb !== cur.maxFileSizeMb) {
		if (b.maxFileSizeMb !== null || cur.maxFileSizeMb === null) return { kind: 'rerun' };
		if (branches.text) return { kind: 'rerun' };
	}
	if (b.useIgnoreFiles !== cur.useIgnoreFiles) return { kind: 'rerun' };
	if (b.skipHiddenFolders !== cur.skipHiddenFolders) return { kind: 'rerun' };
	// Comments toggles shape the text scan only: no-ops for the name / quick walks.
	if (
		branches.text &&
		(b.skipHtmlComments !== cur.skipHtmlComments ||
			b.skipLineComments !== cur.skipLineComments ||
			b.skipBlockComments !== cur.skipBlockComments)
	)
		return { kind: 'rerun' };

	if (plan.include.length === 0 && plan.excludeAdded.length === 0 && !plan.subfoldersOff && plan.recentHours === null)
		return { kind: 'none' };
	return plan;
}

function sameGlobs(a: string[], b: string[]): boolean {
	return a.length === b.length && isGlobSuperset(a, b);
}

function isGlobSuperset(superSet: string[], subSet: string[]): boolean {
	const pool = new Set(superSet);
	return subSet.every((g) => pool.has(g));
}

// ---- client-side narrowing ------------------------------------------------

/** globset parity subset (commands/search.rs build_set): case-insensitive FULL match;
 *  `*` and `?` cross `/` (globset's default literal_separator = false); `[…]` classes
 *  pass through; everything else is literal. */
function globRegExp(glob: string): RegExp | null {
	let re = '';
	for (let i = 0; i < glob.length; i++) {
		const c = glob[i];
		if (c === '*') {
			while (glob[i + 1] === '*') i++;
			re += '.*';
		} else if (c === '?') {
			re += '.';
		} else if (c === '[') {
			const close = glob.indexOf(']', i + 1);
			if (close === -1) {
				re += '\\[';
				continue;
			}
			let body = glob.slice(i + 1, close);
			if (body.startsWith('!')) body = `^${body.slice(1)}`;
			re += `[${body}]`;
			i = close;
		} else {
			re += c.replace(/[.*+?^${}()|[\]\\]/g, '\\$&');
		}
	}
	try {
		return new RegExp(`^(?:${re})$`, 'i');
	} catch {
		return null;
	}
}

/** One scope of the exclude globs, matched like Rust's GlobSet. */
class GlobMatcher {
	private regs: (RegExp | null)[];
	constructor(globs: string[]) {
		this.regs = globs.map(globRegExp);
	}
	match(text: string): boolean {
		return this.regs.some((r) => r !== null && r.test(text));
	}
}

/** The three Rust exclude scopes (build_exclude_sets): 'a' = every entry (plain
 *  literal), 'f' = files only (glob metachar), 'd' = directories only (trailing `/`). */
function excludeScope(glob: string): 'a' | 'f' | 'd' {
	if (glob.endsWith('/')) return 'd';
	if (/[*?[]/.test(glob)) return 'f';
	return 'a';
}

export interface ResultLists {
	nameEntries: NameEntry[];
	textMatches: TextMatchView[];
	statEntries: StatEntry[];
}

/** Applies the plan's added filters to the kept base result. Pure: returns new lists
 *  and never touches the inputs (the base arrays stay intact for the next plan). */
export function narrowResults(
	lists: ResultLists,
	root: string,
	plan: Extract<FilterRefreshPlan, { kind: 'client' }>
): ResultLists {
	const exclude = plan.excludeAdded;
	const all = new GlobMatcher(exclude.filter((g) => excludeScope(g) === 'a'));
	const files = new GlobMatcher(exclude.filter((g) => excludeScope(g) === 'f'));
	const dirs = new GlobMatcher(exclude.filter((g) => excludeScope(g) === 'd').map((g) => g.replace(/\/+$/, '')));
	const include = new GlobMatcher(plan.include);
	/** Rust's dir_allowed: a pruned directory reports nothing beneath it either. */
	const dirPruned = (name: string, rel: string): boolean => all.match(name) || dirs.match(name) || dirs.match(rel);
	const excluded = (name: string, rel: string, isDir: boolean): boolean => {
		const kind = isDir ? dirs : files;
		if (all.match(name) || all.match(rel) || kind.match(name) || kind.match(rel)) return true;
		// Ancestors: any pruned directory above the entry hides it too.
		const segs = rel.split('/');
		for (let i = 0; i < segs.length - 1; i++) {
			if (dirPruned(segs[i], segs.slice(0, i + 1).join('/'))) return true;
		}
		return false;
	};
	const included = (name: string, rel: string): boolean =>
		plan.include.length === 0 || include.match(name) || include.match(rel);
	const cutoff = plan.recentHours === null ? null : Date.now() - plan.recentHours * 3_600_000;
	/** Rust's modified_recently: files only; a time that cannot be read is never recent. */
	const recentEnough = (mtime: number | null): boolean =>
		cutoff === null || (mtime !== null && mtime >= cutoff);

	const nameEntries = lists.nameEntries.filter((e) => {
		const rel = relOf(e.path, root);
		if (plan.subfoldersOff && rel.includes('/')) return false;
		if (excluded(e.name, rel, e.kind === 'folder')) return false;
		if (!included(e.name, rel)) return false;
		if (e.kind === 'file' && !recentEnough(e.mtime)) return false;
		return true;
	});
	const textMatches = lists.textMatches.filter((m) => {
		const rel = relOf(m.path, root);
		if (plan.subfoldersOff && rel.includes('/')) return false;
		if (excluded(basenameOf(m.path), rel, false)) return false;
		return included(basenameOf(m.path), rel);
	});
	const statEntries = lists.statEntries.filter((e) => {
		const rel = relOf(e.path, root);
		if (plan.subfoldersOff && rel.includes('/')) return false;
		if (excluded(e.name, rel, false)) return false;
		if (!included(e.name, rel)) return false;
		return recentEnough(e.mtime);
	});
	return { nameEntries, textMatches, statEntries };
}
