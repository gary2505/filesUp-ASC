// src/lib/global-search-v1/search-filters.ts
// Filter state + presets for the Global Search popup's Include / Exclude rows.
//
// The rows' input text IS the glob list (sel.manualInclude / sel.manualExclude), so the
// UI and the wire filter can never disagree.
//
// Glob semantics live on the Rust side (commands/search.rs): globs match the entry
// name AND the root-relative slash path, case-insensitively; exclude always wins.

import type { SearchFilters } from './types';

export interface FilterCategory {
	id: string;
	/** i18n key under gs.filter.* */
	labelKey: string;
	/** Globs this preset writes into its row's input. */
	globs: string[];
	/** Exclusion-probe flag this preset is shown for (Select exclusions): the preset is
	 *  hidden while the probe says the search folder holds no such target. null/absent
	 *  = always offered (also while the probe has not answered yet). */
	probeKey?: ExclusionProbeFlag;
}

/** One flag of the Rust exclusion probe (commands/search.rs search_exclusion_probe):
 *  does the search folder actually hold a target the preset could exclude? */
export type ExclusionProbeFlag =
	| 'dotFolders'
	| 'dotFiles'
	| 'logFiles'
	| 'zipFiles'
	| 'dependencies'
	| 'buildOutput'
	| 'testFiles'
	| 'documents'
	| 'images'
	| 'videos';

/** The probe's answer, camelCase straight from Rust. null flags (frontend holds
 *  `null` instead) mean "not probed yet" — every preset shows. */
export type ExclusionProbeView = Record<ExclusionProbeFlag, boolean>;

/** File-type presets of the Include / Exclude rows (the rows' leading file icon). Picking one
 * writes its globs into that row's input. Documents = the office formats the app edits
 * itself; Images / Videos are the common media extensions. */
export const TYPE_PRESETS: FilterCategory[] = [
	{ id: 'documents', labelKey: 'gs.filter.documents', globs: ['*.doc', '*.docx', '*.odt'], probeKey: 'documents' },
	{
		id: 'images',
		labelKey: 'gs.filter.images',
		globs: ['*.png', '*.jpg', '*.jpeg', '*.gif', '*.bmp', '*.webp', '*.svg', '*.ico', '*.tiff'],
		probeKey: 'images'
	},
	{
		id: 'videos',
		labelKey: 'gs.filter.videos',
		globs: ['*.mp4', '*.mkv', '*.avi', '*.mov', '*.wmv', '*.webm', '*.flv'],
		probeKey: 'videos'
	}
];

/** A titled group of presets in the Exclude row's dropdown (Add exclusions). */
export interface PresetGroup {
	/** i18n key of the small caption above the group's presets; null = no caption. */
	labelKey: string | null;
	presets: FilterCategory[];
}

/** The Exclude row's preset groups (Add exclusions): the same dropdown lists them under
 *  Name patterns / Development folders / File types. Picking one adds its globs to the
 *  Exclude input (Files to exclude), from where they can be removed again.
 *  Scope lives in the pattern itself — the backend (commands/search.rs) reads it:
 *  - a trailing slash makes a DIRECTORY pattern: `node_modules/`, `target/`, `dist/`,
 *    `build/` prune exactly that folder name (`distribution` stays searchable) and
 *    `.*` with a trailing slash prunes every dot folder (`.git`, a folder literally
 *    named `.svg`).
 *  - a pattern with glob metachars (`*`, `?`, `[`) is a FILE pattern, so `*.log`,
 *    `*.zip` and the Images globs never catch a folder.
 *  Exclusions from here apply whether or not Use ignore files is on (they are plain
 *  exclude globs, not ignore rules). */
export const EXCLUSION_PRESET_GROUPS: PresetGroup[] = [
	{
		labelKey: 'gs.filter.group.namePatterns',
		presets: [
			{ id: 'ex-dot-folders', labelKey: 'gs.filter.dotFolders', globs: ['.*/'], probeKey: 'dotFolders' },
			{ id: 'ex-dot-files', labelKey: 'gs.filter.dotFiles', globs: ['.*'], probeKey: 'dotFiles' },
			{ id: 'ex-log-files', labelKey: 'gs.filter.logFiles', globs: ['*.log'], probeKey: 'logFiles' },
			{ id: 'ex-zip-archives', labelKey: 'gs.filter.zipArchives', globs: ['*.zip'], probeKey: 'zipFiles' },
			// The folder's own test files (*.test.* / *.spec.* / *_test.go): offered only
			// while the probe found some, so a folder without tests never shows the row.
			{ id: 'ex-test-files', labelKey: 'gs.filter.testFiles', globs: ['*.test.*', '*.spec.*'], probeKey: 'testFiles' }
		]
	},
	{
		labelKey: 'gs.filter.group.devFolders',
		presets: [
			{ id: 'ex-dependencies', labelKey: 'gs.filter.dependencies', globs: ['node_modules/'], probeKey: 'dependencies' },
			{ id: 'ex-build-output', labelKey: 'gs.filter.buildOutput', globs: ['target/', 'dist/', 'build/'], probeKey: 'buildOutput' }
		]
	},
	// Same definitions on the Include and Exclude rows, so both agree.
	{ labelKey: 'gs.filter.group.fileTypes', presets: TYPE_PRESETS }
];

/** Split a manual pattern input ("*.doc, *.pdf node_modules") into clean globs. */
export function parseManualGlobs(input: string): string[] {
	return input
		.split(/[\s,;]+/)
		.map((s) => s.trim())
		.filter(Boolean);
}

/** The Exclude dropdown's comment toggles (below the glob groups): they skip Text-search
 *  matches INSIDE the construct — the detection is Rust-side (commands/search.rs
 *  CommentSkip), so unlike the glob presets they never touch the Exclude input text.
 *  The snippet shows the construct the way the glob rows show their patterns. */
export interface CommentPreset {
	id: string;
	/** i18n key under gs.filter.comment.* */
	labelKey: string;
	/** The construct, shown grey after the label. */
	snippet: string;
	/** The FilterSelection flag the checkbox toggles. */
	flag: 'skipHtmlComments' | 'skipLineComments' | 'skipBlockComments';
}

export const COMMENT_PRESETS: CommentPreset[] = [
	{ id: 'cmt-html', labelKey: 'gs.filter.comment.html', snippet: '<!-- … -->', flag: 'skipHtmlComments' },
	{ id: 'cmt-line', labelKey: 'gs.filter.comment.line', snippet: '// …', flag: 'skipLineComments' },
	{ id: 'cmt-block', labelKey: 'gs.filter.comment.block', snippet: '/* … */', flag: 'skipBlockComments' }
];

export interface FilterSelection {
  /** The Include row's globs (its input text, kept verbatim). */
  manualInclude: string[];
  /** The Exclude row's globs (its input text, kept verbatim). */
  manualExclude: string[];
  /** Recently-modified filter: files written within the last N hours; null = off. */
  modifiedWithinHours: number | null;
  /** Maximum file size in MB the Text search reads; null = the size toggle is off. */
  maxFileSizeMb: number | null;
  /** Honor the root's `.search-ignore` / `.ignore` rules. */
  useIgnoreFiles: boolean;
  /** Search inside the subfolders of the search root too. */
  subfolders: boolean;
  /** Skip folders with the OS hidden attribute (the Exclude row's Hidden folders
   *  toggle). Hidden FILES are governed by the wire's `includeHidden` flag instead. */
  skipHiddenFolders: boolean;
  /** Text search only: skip matches inside `<!-- … -->` regions (the Exclude dropdown's
   *  Comments toggles; Rust-side detection). */
  skipHtmlComments: boolean;
  /** Text search only: skip matches on lines that start with `//`. */
  skipLineComments: boolean;
  /** Text search only: skip matches inside C-style block comments (opening slash-star
   *  through its closing star-slash) across lines. */
  skipBlockComments: boolean;
}

/** Default selection: ignore rules on; the recently-modified filter starts off; the
 *  maximum-file-size toggle starts on at 1 MB (the Text search's old hard cap). The
 *  Exclude input starts with the two dot globs (dot-named files, dot-named folders),
 *  so hidden/dot entries stay out of a fresh search until the user clears the text. */
export function defaultFilterSelection(): FilterSelection {
  return {
    manualInclude: [],
    manualExclude: ['.*', '.*/'],
    modifiedWithinHours: null,
    // The maximum-file-size toggle starts on at 1 MB (the Text search's old hard cap).
    maxFileSizeMb: DEFAULT_SIZE_MB,
    useIgnoreFiles: true,
    subfolders: true,
    // The Exclude row's Hidden folders toggle starts on (OS-hidden folders are skipped).
    skipHiddenFolders: true,
    // The Exclude dropdown's Comments toggles start off (matches inside comments count).
    skipHtmlComments: false,
    skipLineComments: false,
    skipBlockComments: false
  };
}

/** Range menu of the recently-modified filter, in hours (7/30/365 days = 168/720/8760). */
export const RECENT_PRESETS: readonly number[] = [1, 3, 6, 24, 168, 720, 8760];
/** Range selected before the user picks one (the toggle starts off with it). */
export const DEFAULT_RECENT_HOURS = 24;

/** Custom range input → hours. Any number above zero, decimals included (0.5 = 30
 *  minutes); `,` or `.` as the decimal mark. null = not a usable number. */
export function parseRecentHours(text: string): number | null {
  const hours = Number(text.trim().replace(',', '.'));
  if (!Number.isFinite(hours) || hours <= 0) return null;
  return Math.round(hours * 10000) / 10000;
}

/** Size menu of the maximum-file-size filter, in MB. */
export const SIZE_PRESETS: readonly number[] = [0.1, 1, 10, 50, 100];
/** Size the toggle starts on with (the Text search's old hard cap). */
export const DEFAULT_SIZE_MB = 1;

/** The Search limit dropdown's values, in matches — the same two Rust accepts (the
 *  per-mode defaults live in services/search.service.ts: 1,000 names / 2,000 text). */
export const SEARCH_LIMITS: readonly number[] = [1000, 2000];

/** Custom size input → MB. Any number above zero, decimals included (0.1 = 100 KB);
 *  `,` or `.` as the decimal mark. null = not a usable number. */
export function parseSizeMb(text: string): number | null {
  const mb = Number(text.trim().replace(',', '.'));
  if (!Number.isFinite(mb) || mb <= 0) return null;
  return Math.round(mb * 100) / 100;
}

/** The rows' globs → the wire filter object for Rust. Both traversal flags are
 *  permissive: dot-named entries are kept out by the Exclude input's dot globs (the
 *  user can see and clear them), and OS-hidden FILES are searched like any other file
 *  (OS-hidden FOLDERS stay behind the separate `skipHiddenFolders` toggle). */
export function buildSearchFilters(sel: FilterSelection): SearchFilters {
  return {
    includeGlobs: sel.manualInclude,
    excludeGlobs: sel.manualExclude,
    includeHidden: true,
    includeDotFolders: true,
    modifiedWithinHours: sel.modifiedWithinHours,
    maxFileSizeMb: sel.maxFileSizeMb,
    useIgnoreFiles: sel.useIgnoreFiles,
    includeSubfolders: sel.subfolders,
    // The Exclude row's Hidden folders toggle (folder-specific OS-hidden rule; hidden
    // files keep following includeHidden above). System folders always skip, by full
    // path — the row's System folders icon is on and locked whenever they apply.
    skipHiddenFolders: sel.skipHiddenFolders,
    skipSystemFolders: true,
    // The Exclude dropdown's Comments toggles (Text search only; no-ops for the
    // name-based searches).
    skipHtmlComments: sel.skipHtmlComments,
    skipLineComments: sel.skipLineComments,
    skipBlockComments: sel.skipBlockComments
  };
}
