// src/lib/global-search-v1/types.ts
// Types for the Global Search popup (global-search-v1).
// Mirrors src-tauri/src/commands/search.rs payloads (serde camelCase).

import type { MatchMode } from '$lib/P3/Preview/codemirror/cm-match-mode';

export type SearchMode = 'text' | 'file' | 'folder' | 'quick';

export type MatchKind = 'file' | 'folder' | 'both';

/** Mirrors Rust `SearchFilters` (serde camelCase, all-optional on the wire). */
export interface SearchFilters {
	/** Documents workspace: extract supported document text and return one hit per file. */
	documentContents?: boolean;
	includeGlobs: string[];
	excludeGlobs: string[];
	/** OS hidden attribute (Windows) — independent of the dot-folder rule. */
	includeHidden: boolean;
  /** `.`-prefixed names — independent of the OS hidden flag. */
  includeDotFolders: boolean;
  /** Keep only files written within the last N hours (any number > 0; 0.5 = 30 minutes).
   *  Omitted / null = no recently-modified filter. */
  modifiedWithinHours?: number | null;
  /** Maximum file size in MB the Text search reads (any number > 0; 0.1 = 100 KB).
   *  Omitted / null = no size cap (the Include row's size toggle is off). */
  maxFileSizeMb?: number | null;
  /** Honor `.search-ignore` / `.ignore` directly in the search root. Omitted = on. */
  useIgnoreFiles?: boolean;
  /** Search the subfolders of the root too. Omitted = on; false = only the root's own entries. */
  includeSubfolders?: boolean;
  /** Skip DIRECTORIES with the OS hidden attribute (the Exclude row's Hidden folders
   *  toggle). Omitted = on. Independent of includeHidden, which governs hidden files. */
  skipHiddenFolders?: boolean;
  /** Skip the known system folders by full path (C:\Windows, Program Files, …).
   *  Omitted = on. Independent of the ignore toggles. */
  skipSystemFolders?: boolean;
  /** Text search only: skip matches inside `<!-- … -->` regions (the Exclude dropdown's
   *  Comments toggles). Omitted = off. */
  skipHtmlComments?: boolean;
  /** Text search only: skip matches on lines that start with `//`. Omitted = off. */
  skipLineComments?: boolean;
  /** Text search only: skip matches inside C-style block comments (an opening slash-star
   *  through its closing star-slash) across lines. Omitted = off. */
  skipBlockComments?: boolean;
}

// ---- Search ignore rules (root `.search-ignore` / `.ignore`; commands/search_ignore.rs) ----

/** The one rules file the search honors directly in the search folder. */
export type IgnoreFileName = '.ignore';

/** What the editor writes: the app store, or the search folder's `.ignore`. */
export type IgnoreTarget = 'store' | IgnoreFileName;

/** `missing` is normal (Save creates it). `invalid` = not a regular text file / store. */
export type IgnoreFileStatus = 'missing' | 'ok' | 'unreadable' | 'invalid';

/** One rules file as the editor loads it (Rust `IgnoreFileView`). */
export interface IgnoreFileView {
  status: IgnoreFileStatus;
  /** The text when `ok`; empty otherwise. */
  content: string;
  /** Stamp Save hands back: the backend refuses to replace a file that changed since. */
  stamp: string;
  /** Lines the matcher cannot compile. They stay in the file and never match. */
  invalidPatterns: string[];
  /** Why the file is `unreadable` or `invalid`; null otherwise. */
  error: string | null;
}

/** The rules store (Rust `IgnoreStoreView`): `%APPDATA%\FilesUp\.search-ignore.json`. */
export interface IgnoreStoreView {
  status: IgnoreFileStatus;
  /** Stamp Save hands back: the backend refuses to replace a store that changed since. */
  stamp: string;
  /** Where the store lives on disk (shown by the editor). */
  storePath: string;
  /** The global rules, one pattern per line. */
  global: string;
  /** The search folder's own rules, one pattern per line (empty when none). */
  folder: string;
  /** Store lines the matcher cannot compile. They stay in the store and never match. */
  invalidPatterns: string[];
  /** Why the store is `unreadable` or `invalid`; null otherwise. */
  error: string | null;
  /** The search folder's `.ignore` as a separate source. */
  ignore: IgnoreFileView;
}

/** One item the matcher is asked about: relative to the search folder, `/`-separated. */
export interface IgnoreItem {
  path: string;
  isDir: boolean;
}

/** How rule texts treat an item (Rust `IgnoreExplain`) — the walker's own matcher. */
export interface IgnoreExplain {
  ignored: boolean;
  /** Deciding line as written, when a rule matches. */
  rule: string | null;
  /** List the deciding line comes from: "folder" | "global" | ".ignore". */
  source: 'folder' | 'global' | '.ignore' | null;
  /** Folder above the item whose exclusion covers it, when that is what excludes it. */
  via: string | null;
}

/** Rule texts to match against; an unsaved draft is fine. */
export interface IgnoreRuleTexts {
  global: string | null;
  folder: string | null;
  ignore: string | null;
}

/** Result of a save (Rust `IgnoreWriteOutcome`). `conflict` leaves the file untouched. */
export interface IgnoreWriteOutcome {
  status: 'saved' | 'conflict';
  /** Stamp of the file after the write, or its current stamp after a conflict. */
  stamp: string;
  message: string | null;
}

export interface NameEntry {
	path: string;
	name: string;
	kind: 'file' | 'folder';
	size: number | null;
	mtime: number | null;
}

export interface NameSearchResult {
	entries: NameEntry[];
	truncated: boolean;
	scanned: number;
}

/** Wire format of one in-file hit (mirrors Rust `TextMatch`, serde camelCase). */
export interface TextMatchWire {
	path: string;
	/** 1-based line number. */
	lineNumber: number;
	/** UTF-8 byte offset of the match INSIDE the line. */
	byteOffset: number;
	/** UTF-8 byte length of the match. */
	byteLen: number;
	/** Full line text (trailing CR stripped). */
	lineText: string;
}

/** UI format after byte → UTF-16 conversion (fix #9); CodeMirror-ready. */
export interface TextMatchView {
	path: string;
	/** 1-based line number. */
	line: number;
	/** UTF-16 column of the match inside the line. */
	col: number;
	/** UTF-16 length of the match. */
	length: number;
	/** Full line text. */
	lineText: string;
	/** Classifier tag (match-kind.ts heuristics) for the kind chips + ranking. Absent
	 *  on the Rust wire and in old session snapshots; treated as 'code' until set. */
	kind?: HitKind;
}

/** What one text match is (match-kind.ts): locale-file values rank first as
 *  "UI strings"; comments/tests collapse. Not the name-search MatchKind above. */
export type HitKind = 'ui-string' | 'string' | 'code' | 'comment' | 'test';

/** Wire result (Rust `TextSearchResult`). */
export interface TextSearchResultWire {
	matches: TextMatchWire[];
	truncated: boolean;
	filesRead: number;
	filesWithMatches: number;
	filesSkippedSize: number;
	filesSkippedBinary: number;
	scanned: number;
}

export interface TextSearchResult extends Omit<TextSearchResultWire, 'matches'> {
	matches: TextMatchView[];
}

export interface StatEntry {
	path: string;
	name: string;
	size: number;
	mtime: number | null;
}

export interface StatSearchResult {
	entries: StatEntry[];
	truncated: boolean;
	scanned: number;
}

/** Payload of `fu://ops/progress` for kind === 'global-search'. */
export interface SearchProgress {
	opId: string;
	kind: string;
	phase: 'scanning' | 'done';
	scanned: number;
	/** The walk met a folder with the OS hidden attribute (the Hidden folders icon). */
	sawHidden?: boolean;
	/** Folders Windows refused to list so far (the one access-restrictions summary). */
	denied?: number;
}

export interface SearchStatus {
	kind: 'idle' | 'searching' | 'done' | 'error' | 'cancelled';
	/** Keep UI messages translatable when the language changes. Backend errors are plain text. */
	message?: string | { key: string; values?: Record<string, string | number> };
	scanned?: number;
	truncated?: boolean;
	skippedSize?: number;
	skippedBinary?: number;
	/** Folders Windows refused to list (the "Skipped N folders…" summary). */
	skippedDenied?: number;
	/** Windows denied the SELECTED search folder itself: the popup says so under the
	 *  Search row ("Can't search this folder. Access denied."). */
	accessDenied?: boolean;
}

/** In-file position to reveal (select + scroll) once the preview editor is ready. */
export interface PreviewReveal {
	line: number;
	col: number;
	length: number;
}

/**
 * One typed replace request (advice #6): the Find query + options as shown in the
 * Find bar, applied across the ENTIRE selected file. `preserveCase` keeps the match's
 * casing pattern (widget-side behavior when case-insensitive).
 */
export interface ReplaceRequest {
	search: string;
	replace: string;
	caseSensitive: boolean;
	wholeWord: boolean;
	regexp: boolean;
  preserveCase?: boolean;
  /** Contains / Starts with / Ends with — the Find bar's match mode, applied to the same request. */
  matchMode?: MatchMode;
}

export interface PreviewState {
	/** 'office' = Word/LibreOffice document (docx/docm/doc/odt) rendered by the office-v1-2 surface. */
	status: 'none' | 'loading' | 'ready' | 'office' | 'unsupported' | 'error';
	path: string | null;
	content: string | null;
	/** Match to reveal after load (line jump), or null for plain selection. */
	reveal: PreviewReveal | null;
	message?: string;
}
