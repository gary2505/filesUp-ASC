// src/lib/global-search-v1/services/search.service.ts
// CoreBridge layer for the Global Search popup (global-search-v1).
// UI → CoreBridge (this file, invokeOp) → Policy Engine (policies.ts) → Rust
// (src-tauri/src/commands/search.rs). Never invoke the Rust commands directly
// from components.
//
// CRITICAL (fix #8): every search gets its own opId via invokeOp; the shared
// `fu://ops/progress` listener only forwards events whose opId is registered as
// active, and callers cancel the previous op before starting a new one.

import { invokeOp } from '$lib/tauri/invoke-op';
import { InflightGate } from '$lib/system/async/inflight-gate';
import { listen, type UnlistenFn } from '@tauri-apps/api/event';
import type { FileItem } from '$lib/shared/core-types';
import { byteLenToUtf16, byteOffsetToUtf16Col } from '../text-offsets';
import type { ExclusionProbeView } from '../search-filters';
import type {
  IgnoreExplain,
  IgnoreFileName,
  IgnoreItem,
  IgnoreRuleTexts,
  IgnoreStoreView,
  IgnoreWriteOutcome,
  MatchKind,
  NameSearchResult,
  SearchFilters,
  SearchProgress,
  StatSearchResult,
  TextSearchResult,
  TextSearchResultWire
} from '../types';

const SEARCH_TIMEOUT_MS = 60000;
/** Result caps sent to Rust; the "Search stopped after finding N matches" notice names them. */
export const NAMES_LIMIT = 1000;
export const TEXT_LIMIT = 2000;

const gates = {
	names: new InflightGate(),
	text: new InflightGate(),
	largest: new InflightGate(),
	recent: new InflightGate()
};

// ------------------------------------------------------------------
// Progress fan-out: one shared listener, callbacks keyed by opId.
// ------------------------------------------------------------------

const OPS_EVENT = 'fu://ops/progress';
const progressCallbacks = new Map<string, (p: SearchProgress) => void>();
let unlisten: UnlistenFn | null = null;

async function ensureProgressListener(): Promise<void> {
	if (unlisten) return;
	unlisten = await listen<SearchProgress>(OPS_EVENT, (event) => {
		const payload = event.payload;
		if (payload?.kind !== 'global-search') return;
		// Stale-op guard: only the active opId receives events (fix #8).
		progressCallbacks.get(payload.opId)?.(payload);
	});
}

export function onSearchProgress(opId: string, cb: (p: SearchProgress) => void): () => void {
	void ensureProgressListener();
	progressCallbacks.set(opId, cb);
	return () => {
		if (progressCallbacks.get(opId) === cb) progressCallbacks.delete(opId);
	};
}

// ------------------------------------------------------------------
// Search calls. Each returns { promise, opId, cancel } from invokeOp;
// cancel() reaches the Rust cooperative-cancel registry by opId.
// ------------------------------------------------------------------

export interface SearchCall<T> {
	promise: Promise<T>;
	opId: string;
	cancel: () => void;
}

export function searchNames(args: {
	root: string;
	pattern: string;
	matchKind?: MatchKind;
	caseSensitive?: boolean;
	filters?: Partial<SearchFilters>;
	limit?: number;
	signal?: AbortSignal;
}): SearchCall<NameSearchResult> {
	const { promise, opId, cancel } = invokeOp<NameSearchResult>(
		'search_names',
		{
			root: args.root,
			pattern: args.pattern,
			// CRITICAL for next agent: Tauri matches argument keys by the camelCase name of the
			// Rust parameter (match_kind → matchKind); a snake_case key is silently dropped and
			// the Option falls back to None.
			matchKind: args.matchKind ?? 'both',
			caseSensitive: args.caseSensitive ?? false,
			filters: args.filters ?? {},
			limit: args.limit ?? NAMES_LIMIT
		},
		{ opName: 'search.names', panel: 'GLOBAL', signal: args.signal,
			latestGate: args.signal ? undefined : gates.names, timeoutMs: SEARCH_TIMEOUT_MS }
	);
	return { promise, opId, cancel };
}

export function searchText(args: ({ root: string; filePaths?: never } | { root?: never; filePaths: string[] }) & {
	pattern: string;
	caseSensitive?: boolean;
	wholeWord?: boolean;
	useRegex?: boolean;
	filters?: Partial<SearchFilters>;
	maxFileBytes?: number;
	limit?: number;
	signal?: AbortSignal;
}): SearchCall<TextSearchResult> {
	const { promise, opId, cancel } = invokeOp<TextSearchResultWire>(
		'search_text',
		{
			root: args.root ?? '',
			pattern: args.pattern,
			// Same Tauri key rule as searchNames: snake_case keys never reach the Rust command.
			caseSensitive: args.caseSensitive ?? false,
			wholeWord: args.wholeWord ?? false,
			useRegex: args.useRegex ?? false,
			filters: { ...args.filters, filePaths: args.filePaths },
			// The user's cap rides in `filters.maxFileSizeMb`; the param stays a fallback
			// for direct callers (Rust defaults to no cap when both are absent).
			maxFileBytes: args.maxFileBytes,
			limit: args.limit ?? TEXT_LIMIT
		},
		{ opName: 'search.text', panel: 'GLOBAL', signal: args.signal,
			latestGate: args.signal ? undefined : gates.text, timeoutMs: SEARCH_TIMEOUT_MS }
	);
	return { promise: promise.then(convertTextOffsets), opId, cancel };
}

export function searchLargest(args: {
	root: string;
	filters?: Partial<SearchFilters>;
	minBytes?: number;
	topN?: number;
}): SearchCall<StatSearchResult> {
	const { promise, opId, cancel } = invokeOp<StatSearchResult>(
		'search_largest',
		{
			root: args.root,
			filters: args.filters ?? {},
			minBytes: args.minBytes ?? 0,
			topN: args.topN ?? 50
		},
		{ opName: 'search.largest', panel: 'GLOBAL', latestGate: gates.largest, timeoutMs: SEARCH_TIMEOUT_MS }
	);
	return { promise, opId, cancel };
}

export function searchRecent(args: {
	root: string;
	filters?: Partial<SearchFilters>;
	topN?: number;
}): SearchCall<StatSearchResult> {
	const { promise, opId, cancel } = invokeOp<StatSearchResult>(
		'search_recent',
		{ root: args.root, filters: args.filters ?? {}, topN: args.topN ?? 50 },
		{ opName: 'search.recent', panel: 'GLOBAL', latestGate: gates.recent, timeoutMs: SEARCH_TIMEOUT_MS }
	);
	return { promise, opId, cancel };
}

/** True when the search root holds at least one subfolder — Rust stops at the first one.
 *  A path that is no folder answers false, never an error: the path arrives character by
 *  character while it is typed. No gate: the caller keeps the latest answer itself. */
export function rootHasSubfolders(root: string): Promise<boolean> {
	const { promise } = invokeOp<boolean>(
		'search_has_subfolders',
		{ root },
		{ opName: 'search.hasSubfolders', panel: 'GLOBAL' }
	);
	return promise;
}

/** Which "Select exclusions" presets have targets under the root (Rust bounded walk,
 *  early exit once every flag is set). `subfolders` mirrors the header toggle: off = the
 *  root's own entries only. Never an error for an unloadable path — all flags false. */
export function probeExclusions(root: string, subfolders: boolean): Promise<ExclusionProbeView> {
	const { promise } = invokeOp<ExclusionProbeView>(
		'search_exclusion_probe',
		{ root, subfolders },
		{ opName: 'search.probeExclusions', panel: 'GLOBAL' }
	);
	return promise;
}

// ------------------------------------------------------------------
// Search ignore rules: the app store (`%APPDATA%\FilesUp\.search-ignore.json`,
// global + per-folder rules), the search folder's `.ignore` (a separate source,
// edited only on request) and the shared matcher the search walks with.
// ------------------------------------------------------------------

/** The rules store as it is on disk. A missing store is a normal result, not an error. */
export function readIgnoreStore(root: string): Promise<IgnoreStoreView> {
  const { promise } = invokeOp<IgnoreStoreView>(
    'search_ignore_read',
    { root },
    { opName: 'search.ignoreRead', panel: 'GLOBAL' }
  );
  return promise;
}

/** Replace (or create) the store: the global rules and the search folder's own rules,
 *  one pattern per line. `expectedStamp` is the stamp the read returned: a store that
 *  changed on disk since is reported as `conflict` and left untouched. */
export function writeIgnoreStore(
  root: string,
  global: string,
  folder: string,
  expectedStamp: string
): Promise<IgnoreWriteOutcome> {
  const { promise } = invokeOp<IgnoreWriteOutcome>(
    'search_ignore_write',
    { root, global, folder, expectedStamp },
    { opName: 'search.ignoreWrite', panel: 'GLOBAL' }
  );
  return promise;
}

/** Replace (or create) the search folder's `.ignore`. Same stamp guard as the store. */
export function writeIgnoreFile(
  root: string,
  file: IgnoreFileName,
  contents: string,
  expectedStamp: string
): Promise<IgnoreWriteOutcome> {
  const { promise } = invokeOp<IgnoreWriteOutcome>(
    'search_ignore_file_write',
    { root, file, contents, expectedStamp },
    { opName: 'search.ignoreFileWrite', panel: 'GLOBAL' }
  );
  return promise;
}

/** How rule texts (an unsaved draft is fine) treat items — the walker's own matcher. */
export function explainIgnore(rules: IgnoreRuleTexts, items: IgnoreItem[]): Promise<IgnoreExplain[]> {
  const { promise } = invokeOp<IgnoreExplain[]>(
    'search_ignore_explain',
    { rules, items },
    { opName: 'search.ignoreExplain', panel: 'GLOBAL' }
  );
  return promise;
}

/** Children of one folder for the picker tree. Every entry is listed — hidden, system
 *  and already ignored ones — so ignored items can be managed. Cancel it when the tree
 *  goes away; no latest-result gate: folders expanded in quick succession all resolve. */
export function listIgnoreFolder(path: string): SearchCall<FileItem[]> {
  const { promise, opId, cancel } = invokeOp<FileItem[]>(
    'list_dir',
    {
      path,
      showHiddenFiles: true,
      showHiddenFolders: true,
      showSystemFiles: true,
      showProtectedSystemFolders: true,
      showDotFolders: true
    },
    { opName: 'fs.listDir', panel: 'GLOBAL' }
  );
  return { promise, opId, cancel };
}

// ------------------------------------------------------------------
// Byte → UTF-16 conversion (fix #9): Rust reports UTF-8 byte offsets inside
// the line; CodeMirror positions are UTF-16 code units. Convert before any
// editor use so non-ASCII lines keep columns correct (helpers in text-offsets.ts).
// ------------------------------------------------------------------

function convertTextOffsets(result: TextSearchResultWire): TextSearchResult {
	const { matches, ...rest } = result;
	return {
		...rest,
		matches: matches.map((m) => ({
			path: m.path,
			line: m.lineNumber,
			col: byteOffsetToUtf16Col(m.lineText, m.byteOffset),
			length: byteLenToUtf16(m.lineText, m.byteOffset, m.byteLen),
			lineText: m.lineText
		}))
	};
}
