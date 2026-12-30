// src/lib/global-search-v1/match-kind.ts
// Text-match classifier for the Fleft results: every Text-mode hit gets a HitKind
// (ui-string / string / code / comment / test) from cheap line-level heuristics, so
// the kind chips can rank "UI strings" (locale-file values) first and collapse the
// comment/test noise rows. Pure functions — no Rust protocol change.

import { extOf } from '$lib/P3/Preview/filetypes';
import { basenameOf, dirOf } from './path-utils';
import type { HitKind, TextMatchView } from './types';

/** Chip / ranking order: locale values first, then literals, code, collapsed noise. */
export const HIT_KIND_ORDER: HitKind[] = ['ui-string', 'string', 'code', 'comment', 'test'];

/** gs.kind.* label key per kind (the chips + the collapsed rows). */
const KIND_LABEL_KEYS: Record<HitKind, string> = {
	'ui-string': 'gs.kind.uiString',
	string: 'gs.kind.string',
	code: 'gs.kind.code',
	comment: 'gs.kind.comment',
	test: 'gs.kind.test'
};

export function kindLabelKey(kind: HitKind): string {
	return KIND_LABEL_KEYS[kind];
}

/** Visibility rule shared by the results list and the root's ↑↓ navList: a chip filter
 *  shows only that kind; "All" hides the collapsed comment/test noise kinds. */
export function kindVisible(kind: HitKind | undefined, filter: HitKind | null): boolean {
	const k = kind ?? 'code';
	if (filter) return k === filter;
	return k !== 'comment' && k !== 'test';
}

// ---- locale-file detection ----------------------------------------------------

/** en.json / en-US.json / zh-Hant.json / *.arb / *.po / *.ftl / *.strings … */
const LOCALE_BASENAME = /^[a-z]{2,3}(-[A-Za-z0-9]{2,8}){0,2}\.(json|arb|po|pot|ftl|strings)$/i;
const LOCALE_DIRS = new Set(['locales', 'locale', 'languages', 'i18n', 'translations', 'lang']);

function isLocaleFile(path: string): boolean {
	const base = basenameOf(path);
	if (LOCALE_BASENAME.test(base)) return true;
	return LOCALE_DIRS.has(basenameOf(dirOf(path)).toLowerCase()) && /\.json$/i.test(base);
}

/** `"key":` at the line start (JSON/ARB entry); the match must sit after the colon
 *  to count as the VALUE side — key matches stay plain code. */
const JSON_KEY_LINE = /^\s*"((?:[^"\\]|\\.)*)"\s*:/;

// ---- comment / test detection -------------------------------------------------

/** `#` is a comment only in languages where it cannot be a selector/ID. */
const HASH_COMMENT_EXTS = new Set([
	'py', 'rb', 'sh', 'bash', 'zsh', 'yml', 'yaml', 'toml', 'ini', 'conf',
	'gitignore', 'dockerfile', 'r', 'pl', 'makefile', 'properties', 'gradle'
]);
const DASH_COMMENT_EXTS = new Set(['sql', 'lua', 'hs']);

function isCommentLine(lineText: string, path: string): boolean {
	const t = lineText.trimStart();
	if (!t) return false;
	if (t.startsWith('//') || t.startsWith('/*') || t.startsWith('*') || t.startsWith('<!--')) return true;
	const ext = extOf(path).toLowerCase();
	if (HASH_COMMENT_EXTS.has(ext) && t.startsWith('#')) return true;
	if (DASH_COMMENT_EXTS.has(ext) && t.startsWith('--')) return true;
	return false;
}

/** Test files (the same `*.test.*` / `*.spec.*` shapes the Rust exclusion presets use)
 *  and the describe/it/test call lines themselves. */
const TEST_FILE = /(^|[/\\])(__tests__|__specs__)([/\\]|$)|\.(test|spec)\.[^./\\]+$/i;
const TEST_CALL = /^\s*(describe|it|test|bench)(\.(each|skip|only|todo|failing))?\s*[<(]/;

// ---- string-literal detection --------------------------------------------------

/** A quote char opened an odd number of times before the match → inside a literal.
 *  Rough on escapes, fine for ranking; comment lines never reach here. */
function inQuoted(lineText: string, col: number): boolean {
	let dq = 0;
	let sq = 0;
	let bt = 0;
	const end = Math.min(col, lineText.length);
	for (let i = 0; i < end; i++) {
		const ch = lineText[i];
		if (ch === '"') dq++;
		else if (ch === "'") sq++;
		else if (ch === '`') bt++;
	}
	return dq % 2 === 1 || sq % 2 === 1 || bt % 2 === 1;
}

const MARKUP_EXTS = new Set(['svelte', 'html', 'htm', 'vue', 'xml', 'svg', 'hbs', 'astro']);

/** Match sits between a `>` and the next `<` → markup text node (UI copy). */
function inMarkupText(lineText: string, col: number): boolean {
	const before = lineText.slice(0, col);
	return before.lastIndexOf('>') > before.lastIndexOf('<');
}

// ---- classifier ----------------------------------------------------------------

export function classifyHit(path: string, lineText: string, col: number): HitKind {
	const ext = extOf(path).toLowerCase();
	// Locale values rank first: JSON/ARB hits must be on the value side of the key;
	// the other locale formats are values by construction.
	if (isLocaleFile(path)) {
		if (ext === 'json' || ext === 'arb') {
			const m = JSON_KEY_LINE.exec(lineText);
			if (m && col > m.index + m[0].length) return 'ui-string';
		} else {
			return 'ui-string';
		}
	}
	if (isCommentLine(lineText, path)) return 'comment';
	if (TEST_FILE.test(path) || TEST_CALL.test(lineText)) return 'test';
	if (inQuoted(lineText, col) || (MARKUP_EXTS.has(ext) && inMarkupText(lineText, col))) return 'string';
	return 'code';
}

/** Stable-sorted by kind (rank #1): file groups inherit the order of their first hit,
 *  so locale-value files lead the list. Returns copies — safe to assign to state. */
export function classifyAll(matches: TextMatchView[]): TextMatchView[] {
	const withKind = matches.map((m) => ({ ...m, kind: classifyHit(m.path, m.lineText, m.col) }));
	return withKind.sort(
		(a, b) => HIT_KIND_ORDER.indexOf(a.kind ?? 'code') - HIT_KIND_ORDER.indexOf(b.kind ?? 'code')
	);
}
