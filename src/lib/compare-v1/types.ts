// src/lib/compare-v1/types.ts
// Types of the file comparison (compare-v1): the Rust engine's wire types and the UI types
// built on them. The wire types mirror src-tauri/src/compare_v1/types.rs — the camelCase
// names must stay identical on both sides of the Tauri boundary.

export type Side = 'left' | 'right';

/** Zero-based file lines in the displayed version. An empty span marks a deletion position. */
export interface CopiedLines {
	from: number;
	to: number;
	removedAfter?: boolean;
}

export interface CopyFeedback {
	target: Side;
	kind: 'lines' | 'removed' | 'all' | 'undo';
	count: number;
	ranges: Record<Side, CopiedLines[]>;
}

/** How whitespace counts when two lines are compared. */
export type Whitespace = 'none' | 'trim' | 'all';

export interface DiffOptions {
	ignoreWhitespace: Whitespace;
	/** A line's trailing CR is dropped before comparing, so CRLF and LF files match. */
	ignoreLineEndings: boolean;
	ignoreCase: boolean;
	/** Empty lines take no part in the comparison. */
	ignoreEmptyLines: boolean;
	/** Cap per file in bytes; a larger file is reported, never compared in part. */
	maxFileBytes: number;
}

/** One side of a request: read `path` from disk, or compare `text` as it is in memory. */
export interface SideInput {
	path: string;
	text?: string | null;
}

export interface DiffRequest {
	left: SideInput;
	right: SideInput;
	options: DiffOptions;
}

/** A text as the comparison saw it. */
export interface SideText {
	path: string;
	text: string;
	lineCount: number;
	/** "utf-8" | "utf-8-bom" | "utf-16le" | "utf-16be" */
	encoding: string;
	/** "\n" or "\r\n" */
	lineEnding: string;
	finalNewline: boolean;
	size: number;
	/** mtime + size of the file when it was read. */
	stamp: string;
}

/** Half-open range of UTF-16 columns inside one line. */
export interface ColRange {
	start: number;
	end: number;
}

/** Word-level detail of one changed hunk; `row` counts from the hunk's first line. */
export interface InlineChange {
	row: number;
	left: ColRange | null;
	right: ColRange | null;
}

export type HunkKind = 'insert' | 'delete' | 'change';

/** A block of changed lines: 0-based, half-open. An empty range marks where the other
 *  side's lines are missing. */
export interface DiffHunk {
	leftStart: number;
	leftEnd: number;
	rightStart: number;
	rightEnd: number;
	kind: HunkKind;
	changes: InlineChange[];
}

export interface DiffStats {
	hunks: number;
	added: number;
	removed: number;
	modified: number;
}

export interface DiffResult {
	left: SideText;
	right: SideText;
	hunks: DiffHunk[];
	stats: DiffStats;
	/** The two texts are exactly the same. */
	identical: boolean;
	/** No hunk is left. With a filter on this can hold for texts that are not identical. */
	equal: boolean;
	filtersActive: boolean;
}

/** Codes Rust reports (`DiffError.code`) and the two the bridge adds: `timeout`, `aborted`. */
export type DiffErrorCode =
	| 'too_large'
	| 'document_too_large'
	| 'no_text'
	| 'binary'
	| 'unsupported_encoding'
	| 'missing'
	| 'unreadable'
	| 'same_file'
	| 'E_CANCELED'
	| 'internal'
	| 'timeout';

export interface DiffError {
	code: DiffErrorCode | string;
	side: Side | null;
	message: string;
}

/** State of one comparison run. */
export type DiffStatus = 'idle' | 'loading' | 'comparing' | 'ready' | 'cancelled' | 'error';

export interface ComparePosition {
	top: number;
	left: number;
	anchor?: number;
	head?: number;
	editing?: boolean;
}

/** One file as the comparison shows it. */
export interface SideState {
	path: string;
	/** Current editor text with LF line endings. Empty until loaded. */
	content: string;
	/** Text as it was read from disk, line endings as in the file. */
	original: string;
	encoding: string;
	/** "\n" or "\r\n": what the file uses. */
	lineEnding: string;
	finalNewline: boolean;
	/** mtime + size when the file was read; compared again before a save. */
	stamp: string;
	/** False until the text was loaded; a reload sets it back so the file is read again. */
	loaded: boolean;
	position?: ComparePosition;
}
