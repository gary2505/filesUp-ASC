//! Global Search commands (global-search-v1)
//!
//! Cross-folder search for the Global Search popup:
//! - `search_names`   — substring match on file/folder names (File/Folder modes);
//!   a pattern with glob metachars (`*`, `?`, `[`) switches the name match to a
//!   glob, so `*.ico` finds `icon.ico`
//! - `search_text`    — plain-text content search inside files (Text mode)
//! - `search_largest` — top-N largest files (Quick mode)
//! - `search_recent`  — top-N most recently modified files (Quick mode, "what changed")
//! - `search_has_subfolders` — does the search root hold a subfolder (the first one ends the check)
//!
//! Shared filter contract (see `SearchFilters`):
//! - Globs match BOTH the entry name and the root-relative slash path; case-insensitive.
//! - Exclude wins: one exclude match skips the entry even when an include matches.
//! - Exclude globs carry a scope so file types and folders exclude by ENTRY TYPE:
//!   a trailing slash (`dist/`, `node_modules/`, `.*/`) matches DIRECTORIES only —
//!   the exact folder name, so `dist/` leaves `distribution` searchable; a pattern
//!   with glob metachars (`*.log`, `*.zip`, `.*`) matches FILES only, so `*.svg`
//!   never excludes a folder that happens to be named `.svg`; a plain literal name
//!   (`Windows`, `node_modules`) matches both, as every glob did before.
//! - Empty include set = everything allowed (minus excludes).
//! - OS-hidden detection (Windows hidden attribute) is separate from the `.` dot-folder
//!   rule; nothing is hard-skipped, so an explicit include of `.git` keeps it searchable.
//! - The Hidden folders toggle (`skip_hidden_folders`) skips OS-hidden DIRECTORIES; the
//!   walk reports that it met one through the progress heartbeat (`sawHidden`), so the
//!   Exclude row's icon can show. Hidden FILES keep following `include_hidden`.
//! - Folder junctions are skipped entirely, so the search stays within the selected
//!   folder (a junction can point anywhere — even another drive).
//! - Folders Windows refuses to list are counted (`denied`) and the walk continues;
//!   the popup shows one summary ("Skipped N folders…"). A root that itself denies
//!   access fails as `E_ACCESS_DENIED` before the walk starts.
//! - The System folders rule (`skip_system_folders`) prunes the known system folders by
//!   FULL path (directly under a drive root: `C:\Windows`, `Program Files`, …), so a
//!   project folder named Windows is untouched. When the root itself is one or lives in
//!   one, the rule stands down and the readable parts are searched instead; entries that
//!   cannot be read are skipped and the walk continues. Both rules run whether or not
//!   the ignore toggles are on.
//! - Root ignore rules: the app store (`%APPDATA%\filesUP\.search-ignore.json`, global +
//!   per-folder, `commands::search_ignore`) and a root `.ignore` directly in the search
//!   root (gitignore-style). They apply unless the toggle turns them off; an ignored
//!   folder is skipped whole, before any content is read.
//! - The recently-modified filter keeps only files written within the last N hours.
//! - `include_subfolders` off limits every search to the root's own entries (depth 1).

use globset::{GlobBuilder, GlobSet, GlobSetBuilder};
use regex::RegexBuilder;
use serde::{Deserialize, Serialize};
use std::cmp::Reverse;
use std::collections::BinaryHeap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{Duration, Instant, SystemTime};
use tauri::{AppHandle, Emitter};
use walkdir::WalkDir;

use super::search_ignore::{load_root_rules, IgnoreRules};

// ====================================================================
// Shared filter contract
// ====================================================================

/// Filters shared by every search command. Serialized camelCase from TS.
#[derive(Debug, Clone, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct SearchFilters {
    /// Documents workspace: extract document text and keep one match per file.
    pub document_contents: bool,
    /// Text search over explicit absolute files, such as the Recent document list.
    pub file_paths: Option<Vec<PathBuf>>,
    /// Include globs; empty = allow all. Matched against name and relative path.
    pub include_globs: Vec<String>,
    /// Exclude globs; a match ALWAYS skips the entry (exclude wins). Scoped by entry
    /// type: trailing `/` = directories only, glob metachars (`*?[`) = files only,
    /// a plain literal = both (module header for the full contract).
    pub exclude_globs: Vec<String>,
    /// Keep entries with the OS hidden attribute (Windows). Independent of dot folders.
    pub include_hidden: bool,
    /// Keep dot folders/files (`.`-prefixed names). Independent of the OS hidden flag.
    pub include_dot_folders: bool,
    /// Keep only files written within the last N hours (any number > 0; 0.5 = 30
    /// minutes). None = no recently-modified filter.
    pub modified_within_hours: Option<f64>,
    /// Maximum file size in MB the Text search reads (any number > 0; 0.1 = 100 KB).
    /// None = no size cap (the Include row's size toggle is off).
    pub max_file_size_mb: Option<f64>,
    /// Honor the ignore rules (the app store + a root `.ignore`). None = on.
    pub use_ignore_files: Option<bool>,
    /// Search the subfolders of the root too. None / true = the walk goes as deep as before;
    /// false = only the root's own entries (Subfolders unchecked).
    pub include_subfolders: Option<bool>,
    /// Skip DIRECTORIES with the OS hidden attribute (the Exclude row's Hidden folders
    /// toggle). None = on. Independent of `include_hidden`, which governs hidden files.
    pub skip_hidden_folders: Option<bool>,
    /// Prune the known system folders by full path (module header). None = on.
    /// Independent of the ignore toggles.
    pub skip_system_folders: Option<bool>,
    /// Text search only: skip matches inside `<!-- … -->` regions (the Exclude
    /// dropdown's Comments toggles). None = off.
    pub skip_html_comments: Option<bool>,
    /// Text search only: skip matches on lines that START with `//`. None = off.
    pub skip_line_comments: Option<bool>,
    /// Text search only: skip matches inside `/* … */` regions across lines. None = off.
    pub skip_block_comments: Option<bool>,
}

/// Upper bound of the recently-modified window: 100 years keep the time subtraction in range.
const MAX_RECENT_HOURS: f64 = 24.0 * 366.0 * 100.0;

/// The Search limit dropdown's two values and each mode's default when a caller sends
/// none (as every caller before the dropdown did): 1,000 for the file/folder name
/// search, 2,000 for the text search.
const NAMES_DEFAULT_LIMIT: u32 = 1000;
const TEXT_DEFAULT_LIMIT: u32 = 2000;

/// The popup's Search limit: only 1,000 and 2,000 are accepted; any other value — or
/// none — falls back to the mode's own default. The name search counts every matched
/// file/folder once; the text search counts every match, including several on one line.
/// Filters and ignore rules are applied before anything counts toward the limit.
fn popup_limit(limit: Option<u32>, default: u32) -> usize {
    match limit {
        Some(n @ (1000 | 2000)) => n as usize,
        _ => default as usize,
    }
}

struct EntryFilter {
    include: GlobSet,
    /// Unscoped exclude globs (plain literals): match files AND folders.
    exclude: GlobSet,
    /// File-scoped exclude globs (`*.log`, `.*`): never match a folder.
    exclude_files: GlobSet,
    /// Directory-scoped exclude globs (`dist/`, `node_modules/`, `.*/`): prune the
    /// folder and everything inside it.
    exclude_dirs: GlobSet,
    include_hidden: bool,
    include_dot_folders: bool,
    has_includes: bool,
    /// Files must be written at or after this instant (the recently-modified filter).
    modified_after: Option<SystemTime>,
    /// Honor the ignore rules: the app store and the root's `.ignore`.
    use_ignore_files: bool,
    /// Search inside subfolders; false = the root's own entries only.
    subfolders: bool,
    /// Skip OS-hidden directories (the Hidden folders toggle; hidden files: include_hidden).
    skip_hidden_folders: bool,
    /// Prune the known system folders by full path (module header).
    skip_system_folders: bool,
}

impl EntryFilter {
    fn new(f: &SearchFilters) -> Result<Self, String> {
        let (exclude, exclude_files, exclude_dirs) = build_exclude_sets(&f.exclude_globs)?;
        Ok(Self {
            include: build_set(&f.include_globs)?,
            exclude,
            exclude_files,
            exclude_dirs,
            include_hidden: f.include_hidden,
            include_dot_folders: f.include_dot_folders,
            has_includes: !f.include_globs.is_empty(),
            // Fixed when the search starts, so the window does not slide while it runs.
            // `Duration::from_secs_f64` panics on a negative, non-finite or huge value:
            // the hours are checked and capped first, and the subtraction is checked.
            modified_after: f
                .modified_within_hours
                .filter(|hours| hours.is_finite() && *hours > 0.0)
                .and_then(|hours| SystemTime::now().checked_sub(Duration::from_secs_f64(hours.min(MAX_RECENT_HOURS) * 3600.0))),
            use_ignore_files: f.use_ignore_files.unwrap_or(true),
            subfolders: f.include_subfolders.unwrap_or(true),
            skip_hidden_folders: f.skip_hidden_folders.unwrap_or(true),
            skip_system_folders: f.skip_system_folders.unwrap_or(true),
        })
    }

    /// True when a DIRECTORY may be traversed into. The root itself is never pruned.
    fn dir_allowed(&self, name: &str, rel_slash: &str, os_hidden: bool) -> bool {
        if !self.visibility_allowed(name, os_hidden, true) {
            return false;
        }
        if self.exclude.is_match(name)
            || self.exclude_dirs.is_match(name)
            || self.exclude_dirs.is_match(rel_slash)
        {
            return false;
        }
        // Include globs must not prune traversal: a file can be included even when
        // its parent folder is not itself an include match.
        true
    }

    /// True when a FILE or FOLDER entry is a candidate. The exclude globs of the
    /// entry's own kind apply on top of the unscoped ones.
    fn entry_allowed(&self, name: &str, rel_slash: &str, os_hidden: bool, is_dir: bool) -> bool {
        if !self.visibility_allowed(name, os_hidden, is_dir) {
            return false;
        }
        // Exclude wins over include; matched against name AND relative path.
        let kind = if is_dir { &self.exclude_dirs } else { &self.exclude_files };
        if self.exclude.is_match(name)
            || self.exclude.is_match(rel_slash)
            || kind.is_match(name)
            || kind.is_match(rel_slash)
        {
            return false;
        }
        if self.has_includes && !self.include.is_match(name) && !self.include.is_match(rel_slash) {
            return false;
        }
        true
    }

    /// The OS-hidden rule is split by kind: the Hidden folders toggle owns OS-hidden
    /// DIRECTORIES (their traversal and their reporting alike), hidden FILES stay with
    /// the include_hidden flag (the Advanced Hidden folders category).
    fn visibility_allowed(&self, name: &str, os_hidden: bool, is_dir: bool) -> bool {
        let hidden_skipped = if is_dir { self.skip_hidden_folders } else { !self.include_hidden };
        if os_hidden && hidden_skipped {
            return false;
        }
        if name.starts_with('.') && !self.include_dot_folders {
            return false;
        }
        true
    }

    /// The recently-modified filter: files only, by their last-write time. A file whose
    /// time cannot be read is not reported as recent.
    fn modified_recently(&self, md: &std::fs::Metadata) -> bool {
        match self.modified_after {
            None => true,
            Some(cutoff) => md.modified().map(|written| written >= cutoff).unwrap_or(false),
        }
    }
}

/// Root ignore rules of one search (the app store + `.ignore`), only while the toggle
/// is on. The two files are read once per search: when it starts, and so again whenever
/// the root changes.
fn root_ignores(root: &Path, filter: &EntryFilter) -> Option<IgnoreRules> {
    filter.use_ignore_files.then(|| load_root_rules(root))
}

fn build_set(globs: &[String]) -> Result<GlobSet, String> {
    let mut b = GlobSetBuilder::new();
    for g in globs {
        let glob = GlobBuilder::new(g)
            .case_insensitive(true)
            .build()
            .map_err(|e| format!("Invalid glob '{g}': {e}"))?;
        b.add(glob);
    }
    b.build().map_err(|e| format!("Failed to build globset: {e}"))
}

/// The three exclude sets of one search, split by the scope each glob carries
/// (module header): trailing `/` = directories only (`dist/` prunes the folder
/// `dist`, leaves `distribution`; `.*/` prunes every dot folder), a glob metachar
/// (`*`, `?`, `[`) = files only (`*.log`, `.*` — a folder named `.svg` belongs to
/// the Dot folders rule, not to the Images globs), a plain literal (`Windows`) =
/// both, as every exclude glob behaved before the scopes existed.
fn build_exclude_sets(globs: &[String]) -> Result<(GlobSet, GlobSet, GlobSet), String> {
    // 'a' = all entries (plain literal), 'f' = files only (glob metachar),
    // 'd' = directories only (trailing slash).
    let scope = |g: &str| {
        if g.ends_with('/') {
            'd'
        } else if g.contains(['*', '?', '[']) {
            'f'
        } else {
            'a'
        }
    };
    let build = |kind: char| -> Result<GlobSet, String> {
        let mut b = GlobSetBuilder::new();
        for g in globs {
            if scope(g) != kind {
                continue;
            }
            let pattern = g.trim_end_matches('/');
            let glob = GlobBuilder::new(pattern)
                .case_insensitive(true)
                .build()
                .map_err(|e| format!("Invalid glob '{g}': {e}"))?;
            b.add(glob);
        }
        b.build().map_err(|e| format!("Failed to build globset: {e}"))
    };
    Ok((build('a')?, build('f')?, build('d')?))
}

fn rel_to_slash(path: &Path) -> String {
    path.components()
        .map(|c| c.as_os_str().to_string_lossy())
        .collect::<Vec<_>>()
        .join("/")
}

// ====================================================================
// Progress payload (fu://ops/progress)
// ====================================================================

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchProgress {
    pub op_id: String,
    pub kind: &'static str, // "global-search"
    pub phase: &'static str,
    pub scanned: u64,
    /// The walk met a folder with the OS hidden attribute (the Exclude row's icon).
    pub saw_hidden: bool,
    /// Folders Windows refused to list so far (one summary, the walk carries on).
    pub denied: u64,
    pub path: String,
}

fn emit_progress(app: &AppHandle, op_id: &str, phase: &'static str, scanned: u64, saw_hidden: bool, denied: u64) {
    if let Err(err) = app.emit(
        "fu://ops/progress",
        &SearchProgress {
            op_id: op_id.to_string(),
            kind: "global-search",
            phase,
            scanned,
            saw_hidden,
            denied,
            path: String::new(),
        },
    ) {
        log::warn!("search: failed to emit progress: {}", err);
    }
}

/// The walk's own facts, reported with the result: it met an OS-hidden folder (the
/// Exclude row's icon), and how many folders Windows refused to list (the one
/// access-restrictions summary).
#[derive(Default)]
struct WalkStats {
    saw_hidden: AtomicBool,
    denied: AtomicU64,
}

/// The selected root itself denies access: a distinct error so the popup can show
/// "Can't search this folder. Access denied." instead of a raw failure.
fn check_root_readable(root: &Path) -> Result<(), String> {
    match std::fs::read_dir(root) {
        Err(e) if e.kind() == std::io::ErrorKind::PermissionDenied => Err("E_ACCESS_DENIED".into()),
        _ => Ok(()),
    }
}

// ====================================================================
// Windows attribute helpers (same conventions as commands/fs.rs)
// ====================================================================

#[cfg(windows)]
fn get_entry_attrs(md: &std::fs::Metadata, _name: &str) -> (bool, bool) {
    use std::os::windows::fs::MetadataExt;
    const FILE_ATTRIBUTE_HIDDEN: u32 = 0x2;
    const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x400;
    let fa = md.file_attributes();
    (
        fa & FILE_ATTRIBUTE_HIDDEN != 0,
        fa & FILE_ATTRIBUTE_REPARSE_POINT != 0 || md.file_type().is_symlink(),
    )
}

#[cfg(not(windows))]
fn get_entry_attrs(md: &std::fs::Metadata, name: &str) -> (bool, bool) {
    let hidden = name.starts_with('.') && name != "." && name != "..";
    (hidden, md.file_type().is_symlink())
}

fn to_millis(t: std::time::SystemTime) -> Option<i64> {
    t.duration_since(std::time::UNIX_EPOCH).ok().map(|d| d.as_millis() as i64)
}

// ====================================================================
// Known system folders (the System folders rule, full-path anchored)
// ====================================================================

/// Known Windows system folders, honored only DIRECTLY under a drive root — the
/// full-path anchor. `C:\Windows` matches; `C:\projects\Windows` is a project folder
/// and never does. Mirrored by the frontend in `global-search-v1/system-folders.ts`.
const SYSTEM_FOLDER_NAMES: [&str; 6] = [
    "Windows",
    "Program Files",
    "Program Files (x86)",
    "ProgramData",
    "$Recycle.Bin",
    "System Volume Information",
];

/// True when `path` is a known system folder or lives inside one: its first folder
/// component (right after the drive root) is one of the known names. A drive root
/// itself is NOT inside one — it contains them, so the pruning stays active for a
/// whole-drive search.
fn inside_system_folder(path: &Path) -> bool {
    use std::path::Component;
    let mut comps = path.components();
    // A drive prefix or a root separator must come first; a bare relative name is
    // never a system-folder path.
    if !matches!(comps.next(), Some(Component::Prefix(_)) | Some(Component::RootDir)) {
        return false;
    }
    for c in comps {
        if let Component::Normal(name) = c {
            let name = name.to_string_lossy();
            return SYSTEM_FOLDER_NAMES.iter().any(|s| s.eq_ignore_ascii_case(&name));
        }
    }
    false
}

// ====================================================================
// Walk driver
// ====================================================================

/// Shared walk loop under `root`. `on_entry` receives allowed entries and returns
/// true to STOP the walk (limit reached, or a cancel the callback observed itself);
/// cancellation is checked before EVERY entry — a name search stops within one entry
/// and a text search never opens a file after its cancel — and a progress heartbeat
/// is emitted roughly every 200ms.
/// `ignores` (the ignore rules of the store and the root's `.ignore`) apply before an entry
/// reaches `on_entry`: an ignored folder is skipped whole.
async fn walk_entries(
    root: &Path,
    filter: &EntryFilter,
    ignores: Option<&IgnoreRules>,
    handle: &crate::cancel::OpHandle,
    app: Option<&AppHandle>,
    op_id: &str,
    stats: &WalkStats,
    mut on_entry: impl FnMut(&walkdir::DirEntry, &str, bool) -> bool,
) -> Result<u64, String> {
    let mut scanned: u64 = 0;
    let mut last_emit = Instant::now();
    let mut since_yield: usize = 0;
    // The System folders rule stands down when the root itself is a known system
    // folder or lives inside one: an explicitly selected `C:\Windows` is searched for
    // its readable parts (entries that cannot be read are skipped and the walk
    // continues — the loop below already carries unreadable entries past).
    let root_in_system = filter.skip_system_folders && inside_system_folder(root);

    let mut walk = WalkDir::new(root)
        .follow_links(false)
        // Depth 1 = the root's own entries: with the subfolders off nothing below them is reached.
        .max_depth(if filter.subfolders { 100 } else { 1 })
        .into_iter()
        .filter_entry(|e| {
            // CRITICAL: never prune the walk root itself — a dot-prefixed root
            // folder (`.zcode`) must stay searchable.
            if e.path() == root || !e.file_type().is_dir() {
                return true;
            }
            let name = e.file_name().to_string_lossy();
            if let Ok(md) = e.metadata() {
                let (hidden, _symlink) = get_entry_attrs(&md, &name);
                // The Hidden folders icon's fact, observed before any rule skips the folder.
                if hidden {
                    stats.saw_hidden.store(true, Ordering::Relaxed);
                }
                // System folders prune by full path — unless the root itself is one
                // (or inside one), whose readable parts are being searched.
                if filter.skip_system_folders && !root_in_system && inside_system_folder(e.path()) {
                    return false;
                }
                let rel = rel_to_slash(e.path().strip_prefix(root).unwrap_or(e.path()));
                return filter.dir_allowed(&name, &rel, hidden);
            }
            true
        });

    while let Some(entry_result) = walk.next() {
        if crate::cancel::is_canceled(handle) {
            return Err(crate::cancel::E_CANCELED.to_string());
        }
        scanned += 1;
        since_yield += 1;

        // Hand the runtime thread back now and then: the walk does blocking I/O inside
        // an async task, so without this the `cancel_operation` command itself could
        // never run once every worker thread is inside a walk.
        if since_yield >= 500 {
            since_yield = 0;
            tokio::task::yield_now().await;
        }

        // Progress heartbeat roughly every 200ms.
        if let Some(app) = app {
            if last_emit.elapsed().as_millis() >= 200 {
                last_emit = Instant::now();
                emit_progress(
                    app,
                    op_id,
                    "scanning",
                    scanned,
                    stats.saw_hidden.load(Ordering::Relaxed),
                    stats.denied.load(Ordering::Relaxed),
                );
            }
        }

        let entry = match entry_result {
            Ok(e) => e,
            // Windows refused to list this folder: count it (one summary) and carry on.
            Err(e) => {
                if e.io_error().is_some_and(|io| io.kind() == std::io::ErrorKind::PermissionDenied) {
                    stats.denied.fetch_add(1, Ordering::Relaxed);
                }
                continue;
            }
        };
        if entry.path() == root {
            continue;
        }
        let name = entry.file_name().to_string_lossy().to_string();
        let md = match entry.metadata() {
            Ok(m) => m,
            Err(_) => continue,
        };
        let (hidden, symlink) = get_entry_attrs(&md, &name);
        // Skip junctions/reparse points entirely.
        if symlink {
            continue;
        }
        let rel = rel_to_slash(entry.path().strip_prefix(root).unwrap_or(entry.path()));
        // Root ignore rules apply before anything is reported or read. An ignored
        // folder is skipped whole: the walk never enters it, so nothing inside can be
        // re-included (the same rule git uses).
        if let Some(rules) = ignores {
            let is_dir = entry.file_type().is_dir();
            if rules.is_ignored(&rel, &name, is_dir) {
                if is_dir {
                    walk.skip_current_dir();
                }
                continue;
            }
        }
        if on_entry(&entry, &rel, hidden) {
            // The callback stops the walk at its limit; a cancel it observed on the
            // way must surface as E_CANCELED, not as a finished search.
            return if crate::cancel::is_canceled(handle) {
                Err(crate::cancel::E_CANCELED.to_string())
            } else {
                Ok(scanned)
            };
        }
    }

    Ok(scanned)
}

// ====================================================================
// search_names
// ====================================================================

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NameEntry {
    pub path: String,
    pub name: String,
    pub kind: &'static str, // "file" | "folder"
    pub size: Option<u64>,
    pub mtime: Option<i64>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NameSearchResult {
    pub entries: Vec<NameEntry>,
    pub truncated: bool,
    pub scanned: u64,
}

/// Substring search over file/folder names under `root`.
#[tauri::command]
pub async fn search_names(
    app: AppHandle,
    root: String,
    pattern: String,
    match_kind: Option<String>, // "file" | "folder" | "both" (default "both")
    case_sensitive: Option<bool>,
    filters: Option<SearchFilters>,
    limit: Option<u32>,
    op_id: Option<String>,
) -> Result<NameSearchResult, String> {
    let request_id = op_id.unwrap_or_else(|| uuid::Uuid::new_v4().to_string());
    let handle = crate::cancel::register_op(&request_id);
    let result = search_names_impl(
        Some(&app), &root, &pattern, match_kind.as_deref(), case_sensitive, filters, limit, &request_id, &handle,
    )
    .await;
    crate::cancel::cleanup_op(&request_id);
    result
}

async fn search_names_impl(
    app: Option<&AppHandle>,
    root: &str,
    pattern: &str,
    match_kind: Option<&str>,
    case_sensitive: Option<bool>,
    filters: Option<SearchFilters>,
    limit: Option<u32>,
    request_id: &str,
    handle: &crate::cancel::OpHandle,
) -> Result<NameSearchResult, String> {
    let root_path = PathBuf::from(root);
    if !root_path.is_dir() {
        return Err("Path is not a directory".into());
    }
    check_root_readable(&root_path)?;
    let filter = EntryFilter::new(&filters.unwrap_or_default())?;
    let ignores = root_ignores(&root_path, &filter);
    let match_kind = match_kind.unwrap_or("both");
    let want_files = matches!(match_kind, "file" | "both");
    let want_folders = matches!(match_kind, "folder" | "both");
    let case_sensitive = case_sensitive.unwrap_or(false);
    let limit = popup_limit(limit, NAMES_DEFAULT_LIMIT);
    let needle = if case_sensitive { pattern.to_string() } else { pattern.to_lowercase() };
    // `*`, `?` or `[` in the pattern switch the name match from substring to glob
    // (`*.ico` finds `icon.ico`); a plain pattern stays substring, exactly as before.
    // Matched against the entry NAME only — the substring contract, extended.
    let name_glob = if pattern.contains(['*', '?', '[']) {
        Some(
            GlobBuilder::new(pattern)
                .case_insensitive(!case_sensitive)
                .build()
                .map_err(|e| format!("Invalid glob '{pattern}': {e}"))?
                .compile_matcher(),
        )
    } else {
        None
    };

    let mut entries: Vec<NameEntry> = Vec::new();
    let mut truncated = false;
    let stats = WalkStats::default();

    let scanned = walk_entries(
        &root_path,
        &filter,
        ignores.as_ref(),
        handle,
        app,
        request_id,
        &stats,
        |entry, rel, hidden| {
            let is_dir = entry.file_type().is_dir();
            if if is_dir { !want_folders } else { !want_files } {
                return false;
            }
            let name = entry.file_name().to_string_lossy();
            let matched = match &name_glob {
                Some(glob) => glob.is_match(&*name),
                None => {
                    let hay = if case_sensitive { name.to_string() } else { name.to_lowercase() };
                    hay.contains(&needle)
                }
            };
            if !matched {
                return false;
            }
            if !filter.entry_allowed(&name, rel, hidden, is_dir) {
                return false;
            }
            let md = entry.metadata().ok();
            // Recently modified: files only (a folder's time is not its content's).
            if let Some(md) = &md {
                if !is_dir && !filter.modified_recently(md) {
                    return false;
                }
            }
            let size = if is_dir { None } else { Some(md.as_ref().map(|m| m.len()).unwrap_or(0)) };
            let mtime = md.as_ref().and_then(|m| m.modified().ok()).and_then(to_millis);
            entries.push(NameEntry {
                path: entry.path().to_string_lossy().to_string(),
                name: name.to_string(),
                kind: if is_dir { "folder" } else { "file" },
                size,
                mtime,
            });
            if entries.len() >= limit {
                truncated = true;
                return true; // stop the walk
            }
            false
        },
    )
    .await?;

    if let Some(app) = app {
        emit_progress(
            app,
            request_id,
            "done",
            scanned,
            stats.saw_hidden.load(Ordering::Relaxed),
            stats.denied.load(Ordering::Relaxed),
        );
    }

    Ok(NameSearchResult { entries, truncated, scanned })
}

// ====================================================================
// search_text
// ====================================================================

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TextMatch {
    /// Absolute file path.
    pub path: String,
    /// 1-based line number.
    pub line_number: u64,
    /// Byte offset of the match INSIDE the line (TS converts to UTF-16 for CodeMirror).
    pub byte_offset: u64,
    /// Byte length of the match.
    pub byte_len: u64,
    /// Full line text (trailing CR stripped).
    pub line_text: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TextSearchResult {
    pub matches: Vec<TextMatch>,
    pub truncated: bool,
    pub files_read: u64,
    pub files_with_matches: u64,
    pub files_skipped_size: u64,
    pub files_skipped_binary: u64,
    pub scanned: u64,
}

const BINARY_SNIFF_BYTES: usize = 8192;

/// Content search under `root` or over an explicit file list. Supported document
/// containers are parsed when `document_contents` is enabled.
#[tauri::command]
pub async fn search_text(
    app: AppHandle,
    root: String,
    pattern: String,
    case_sensitive: Option<bool>,
    whole_word: Option<bool>,
    use_regex: Option<bool>,
    filters: Option<SearchFilters>,
    max_file_bytes: Option<u64>,
    limit: Option<u32>,
    op_id: Option<String>,
) -> Result<TextSearchResult, String> {
    let request_id = op_id.unwrap_or_else(|| uuid::Uuid::new_v4().to_string());
    let handle = crate::cancel::register_op(&request_id);
    let result = search_text_impl(
        Some(&app), &root, &pattern, case_sensitive, whole_word, use_regex, filters, max_file_bytes, limit, &request_id, &handle,
    )
    .await;
    crate::cancel::cleanup_op(&request_id);
    result
}

/// Build the matcher for one search session. Plain patterns are escaped; `(?i)`
/// handles case-insensitivity so byte offsets always refer to the original text.
fn build_matcher(pattern: &str, case_sensitive: bool, whole_word: bool, use_regex: bool) -> Result<regex::Regex, String> {
    if pattern.is_empty() {
        return Err("Empty search pattern".into());
    }
    let mut source = if use_regex { pattern.to_string() } else { regex::escape(pattern) };
    if whole_word {
        source = format!(r"\b(?:{source})\b");
    }
    if !case_sensitive {
        source = format!(r"(?i){source}");
    }
    RegexBuilder::new(&source)
        .size_limit(10 * (1 << 20))
        .build()
        .map_err(|e| format!("Invalid search pattern: {e}"))
}

/// All matches of `re` in one line as (byte_offset, byte_len) pairs.
fn find_matches_in_line<'a>(re: &'a regex::Regex, line: &'a str) -> impl Iterator<Item = (usize, usize)> + 'a {
    re.find_iter(line).map(|m| (m.start(), m.end() - m.start()))
}

fn document_excerpt(line: &str, off: usize, len: usize) -> (&str, usize, usize) {
    let mut start = off.saturating_sub(48);
    let mut end = (off + len.min(160) + 48).min(line.len());
    while !line.is_char_boundary(start) { start += 1; }
    while !line.is_char_boundary(end) { end -= 1; }
    (&line[start..end], off - start, len.min(end - off))
}

/// The Text search's comment skip (the Exclude dropdown's Comments toggles): matches
/// inside the enabled constructs are never recorded.
#[derive(Debug, Clone, Copy, Default)]
struct CommentSkip {
    /// `<!-- … -->` regions, across lines.
    html: bool,
    /// A line whose first non-blank text starts with `//`.
    line: bool,
    /// `/* … */` regions, across lines.
    block: bool,
}

/// Block-comment state carried across the lines of one file.
#[derive(Debug, Clone, Copy, Default)]
struct CommentState {
    in_html: bool,
    in_block: bool,
}

impl CommentSkip {
    /// Commented byte ranges of one line; `state` carries block/html membership to the
    /// next line. The line-comment rule is deliberately conservative — only a line
    /// STARTING with `//` counts, so a `//` inside code (a URL's `https://`, a
    /// trailing remark) never costs a match to a heuristic.
    fn ranges(&self, line: &str, state: &mut CommentState) -> Vec<(usize, usize)> {
        if self.line && line.trim_start().starts_with("//") {
            return vec![(0, line.len())];
        }
        let b = line.as_bytes();
        let mut out: Vec<(usize, usize)> = Vec::new();
        let mut i = 0usize;
        // Start of the current commented run: the line may open inside one.
        let mut run: Option<usize> = if state.in_html || state.in_block { Some(0) } else { None };
        while i < b.len() {
            if state.in_html {
                if b[i..].starts_with(b"-->") {
                    if let Some(s) = run.take() {
                        out.push((s, i));
                    }
                    state.in_html = false;
                    i += 3;
                } else {
                    i += 1;
                }
            } else if state.in_block {
                if b[i..].starts_with(b"*/") {
                    if let Some(s) = run.take() {
                        out.push((s, i));
                    }
                    state.in_block = false;
                    i += 2;
                } else {
                    i += 1;
                }
            } else {
                if self.html && b[i..].starts_with(b"<!--") {
                    // Code before the opener is not comment.
                    if let Some(s) = run.take() {
                        out.push((s, i));
                    }
                    state.in_html = true;
                    i += 4;
                    run = Some(i);
                    continue;
                }
                if self.block && b[i..].starts_with(b"/*") {
                    if let Some(s) = run.take() {
                        out.push((s, i));
                    }
                    state.in_block = true;
                    i += 2;
                    run = Some(i);
                    continue;
                }
                i += 1;
            }
        }
        // A run still open at the end of the line continues on the next one.
        if let Some(s) = run {
            if s < b.len() {
                out.push((s, b.len()));
            }
        }
        out
    }

    /// True when a match (a byte range inside the line) touches a commented range.
    fn hits(&self, ranges: &[(usize, usize)], off: usize, len: usize) -> bool {
        ranges.iter().any(|&(s, e)| off < e && s < off + len)
    }
}

fn is_probably_binary(bytes: &[u8]) -> bool {
    let sniff = &bytes[..bytes.len().min(BINARY_SNIFF_BYTES)];
    sniff.contains(&0u8)
}

/// Bounded content read for the text search: at most `max_bytes + 1` bytes ever leave
/// the disk, so the cap holds for what is ACTUALLY read even when a file grows after
/// its size check. `Ok(None)` = larger than the cap.
fn read_capped(path: &Path, max_bytes: u64, size_hint: u64) -> std::io::Result<Option<Vec<u8>>> {
    use std::io::Read;
    let file = std::fs::File::open(path)?;
    let mut bytes = Vec::with_capacity(size_hint.min(max_bytes) as usize);
    // One byte past the cap tells "exactly at the cap" apart from "grew beyond it".
    file.take(max_bytes.saturating_add(1)).read_to_end(&mut bytes)?;
    Ok(if bytes.len() as u64 <= max_bytes {
        Some(bytes)
    } else {
        None
    })
}

/// Running state of one text search: the matcher, its limits and the result counters.
struct TextScan<'a> {
    re: regex::Regex,
    max_file_bytes: u64,
    limit: usize,
    handle: &'a crate::cancel::OpHandle,
    /// The Exclude dropdown's Comments toggles: matches inside the enabled constructs
    /// are skipped.
    comments: CommentSkip,
    document_contents: bool,
    matches: Vec<TextMatch>,
    files_read: u64,
    files_with_matches: u64,
    files_skipped_size: u64,
    files_skipped_binary: u64,
    truncated: bool,
}

impl<'a> TextScan<'a> {
    fn new(re: regex::Regex, max_file_bytes: u64, limit: usize, handle: &'a crate::cancel::OpHandle, comments: CommentSkip) -> Self {
        Self {
            re,
            max_file_bytes,
            limit,
            handle,
            comments,
            document_contents: false,
            matches: Vec::new(),
            files_read: 0,
            files_with_matches: 0,
            files_skipped_size: 0,
            files_skipped_binary: 0,
            truncated: false,
        }
    }

    /// Scans one candidate file. Returns true to stop the walk: the match cap is hit,
    /// or the operation was cancelled.
    ///
    /// Cancellation is checked before the content read and again before the matching,
    /// so a read that was in flight when the cancel landed never runs the regex.
    /// `after_read` runs between those two points (tests cancel there).
    fn scan_file(&mut self, path: &Path, md: &std::fs::Metadata, mut after_read: impl FnMut()) -> bool {
        if self.document_contents && filesup_office::document_lock::artifact(path) {
            return false;
        }
        let size = md.len();
        if size > self.max_file_bytes {
            self.files_skipped_size += 1;
            return false;
        }
        if crate::cancel::is_canceled(self.handle) {
            return true;
        }
        let bytes = match read_capped(path, self.max_file_bytes, size) {
            Ok(Some(bytes)) => bytes,
            // Larger than the cap by the time it was read: it grew after the size check.
            Ok(None) => {
                self.files_skipped_size += 1;
                return false;
            }
            Err(_) => return false,
        };
        self.files_read += 1;
        after_read();
        if crate::cancel::is_canceled(self.handle) {
            return true;
        }
        let text = if self.document_contents && super::document_text::extracts_text(path) {
            use super::document_text::{extract_text, ExtractionError, ExtractionMode};
            match extract_text(path, bytes, self.handle, ExtractionMode::Search) {
                Ok(text) => std::borrow::Cow::Owned(text),
                Err(ExtractionError::Canceled) => return true,
                Err(_) => {
                    self.files_skipped_binary += 1;
                    return false;
                }
            }
        } else if is_probably_binary(&bytes) {
            self.files_skipped_binary += 1;
            return false;
        } else {
            String::from_utf8_lossy(&bytes)
        };
        let path_text = path.to_string_lossy().to_string();
        let mut file_has_match = false;
        let mut line_number: u64 = 0;
        let mut cstate = CommentState::default();
        'lines: for raw_line in text.split('\n') {
            if crate::cancel::is_canceled(self.handle) { return true; }
            line_number += 1;
            let line = raw_line.strip_suffix('\r').unwrap_or(raw_line);
            let commented = self.comments.ranges(line, &mut cstate);
            for (off, len) in find_matches_in_line(&self.re, line) {
                // Comment skip (the Exclude dropdown's Comments toggles): the match
                // touches a commented range, so it is neither recorded nor counted.
                if self.comments.hits(&commented, off, len) {
                    continue;
                }
                // Match offsets are byte offsets INSIDE the line (UTF-8);
                // the TS layer converts them to UTF-16 for CodeMirror.
                file_has_match = true;
                let (line, off, len) = if self.document_contents {
                    document_excerpt(line, off, len)
                } else {
                    (line, off, len)
                };
                self.matches.push(TextMatch {
                    path: path_text.clone(),
                    line_number,
                    byte_offset: off as u64,
                    byte_len: len as u64,
                    line_text: line.to_string(),
                });
                if self.matches.len() >= self.limit {
                    self.truncated = true;
                    break;
                }
                if self.document_contents { break 'lines; }
            }
            if self.truncated {
                break;
            }
        }
        if file_has_match {
            self.files_with_matches += 1;
        }
        self.truncated // stop the walk when the cap is hit
    }
}

#[allow(clippy::too_many_arguments)]
async fn search_text_impl(
    app: Option<&AppHandle>,
    root: &str,
    pattern: &str,
    case_sensitive: Option<bool>,
    whole_word: Option<bool>,
    use_regex: Option<bool>,
    filters: Option<SearchFilters>,
    max_file_bytes: Option<u64>,
    limit: Option<u32>,
    request_id: &str,
    handle: &crate::cancel::OpHandle,
) -> Result<TextSearchResult, String> {
    let filters = filters.unwrap_or_default();
    let root_path = Path::new(root);
    if filters.file_paths.is_none() {
        if !root_path.is_dir() {
            return Err("Path is not a directory".into());
        }
        check_root_readable(root_path)?;
    }
    let filter = EntryFilter::new(&filters)?;
    let re = build_matcher(
        pattern,
        case_sensitive.unwrap_or(false),
        whole_word.unwrap_or(false),
        use_regex.unwrap_or(false),
    )?;
    // The user's maximum file size (the Include row's size toggle) replaces the old
    // 1 MB hard cap; the toggle off (None) lifts the cap entirely. The request param
    // stays a fallback for direct callers.
    let max_file_bytes = max_file_bytes
        .or_else(|| filters.max_file_size_mb.map(|mb| ((mb * 1024.0 * 1024.0) as u64).max(256)))
        .unwrap_or(u64::MAX);
    let limit = popup_limit(limit, TEXT_DEFAULT_LIMIT);

    // The Exclude dropdown's Comments toggles (Text search only).
    let comments = CommentSkip {
        html: filters.skip_html_comments.unwrap_or(false),
        line: filters.skip_line_comments.unwrap_or(false),
        block: filters.skip_block_comments.unwrap_or(false),
    };
    let mut scan = TextScan::new(re, max_file_bytes, limit, handle, comments);
    scan.document_contents = filters.document_contents;
    let stats = WalkStats::default();

    let scanned = if let Some(paths) = filters.file_paths {
        let mut scanned = 0;
        for path in paths {
            tokio::task::yield_now().await;
            if crate::cancel::is_canceled(handle) {
                return Err(crate::cancel::E_CANCELED.to_string());
            }
            scanned += 1;
            if !path.is_absolute() {
                continue;
            }
            let Some(name) = path.file_name() else { continue };
            let Ok(md) = std::fs::metadata(&path) else { continue };
            let name = name.to_string_lossy();
            let (hidden, _) = get_entry_attrs(&md, &name);
            if md.is_file() && filter.entry_allowed(&name, &name, hidden, false)
                && filter.modified_recently(&md) && scan.scan_file(&path, &md, || {})
            {
                break;
            }
        }
        if crate::cancel::is_canceled(handle) {
            return Err(crate::cancel::E_CANCELED.to_string());
        }
        scanned
    } else {
        let ignores = root_ignores(root_path, &filter);
        walk_entries(
            root_path,
            &filter,
            ignores.as_ref(),
            handle,
            app,
            request_id,
            &stats,
            |entry, rel, hidden| {
                if !entry.file_type().is_file() {
                    return false;
                }
                let name = entry.file_name().to_string_lossy();
                if !filter.entry_allowed(&name, rel, hidden, false) {
                    return false;
                }
                let md = match entry.metadata() {
                    Ok(m) => m,
                    Err(_) => return false,
                };
                // Recently modified: checked before the file is read.
                if !filter.modified_recently(&md) {
                    return false;
                }
                scan.scan_file(entry.path(), &md, || {})
            },
        )
        .await?
    };

    if let Some(app) = app {
        emit_progress(
            app,
            request_id,
            "done",
            scanned,
            stats.saw_hidden.load(Ordering::Relaxed),
            stats.denied.load(Ordering::Relaxed),
        );
    }

    Ok(TextSearchResult {
        matches: scan.matches,
        truncated: scan.truncated,
        files_read: scan.files_read,
        files_with_matches: scan.files_with_matches,
        files_skipped_size: scan.files_skipped_size,
        files_skipped_binary: scan.files_skipped_binary,
        scanned,
    })
}

// ====================================================================
// search_largest / search_recent (bounded top-N heaps)
// ====================================================================

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StatEntry {
    pub path: String,
    pub name: String,
    pub size: u64,
    pub mtime: Option<i64>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StatSearchResult {
    pub entries: Vec<StatEntry>,
    pub truncated: bool,
    pub scanned: u64,
}

/// Top-N largest files under `root` (size >= min_bytes).
#[tauri::command]
pub async fn search_largest(
    app: AppHandle,
    root: String,
    filters: Option<SearchFilters>,
    min_bytes: Option<u64>,
    top_n: Option<u32>,
    op_id: Option<String>,
) -> Result<StatSearchResult, String> {
    let request_id = op_id.unwrap_or_else(|| uuid::Uuid::new_v4().to_string());
    let handle = crate::cancel::register_op(&request_id);
    let result = search_stat_impl(&app, &root, filters, min_bytes, top_n, false, &request_id, &handle).await;
    crate::cancel::cleanup_op(&request_id);
    result
}

/// Top-N most recently modified files under `root` ("what changed").
#[tauri::command]
pub async fn search_recent(
    app: AppHandle,
    root: String,
    filters: Option<SearchFilters>,
    top_n: Option<u32>,
    op_id: Option<String>,
) -> Result<StatSearchResult, String> {
    let request_id = op_id.unwrap_or_else(|| uuid::Uuid::new_v4().to_string());
    let handle = crate::cancel::register_op(&request_id);
    let result = search_stat_impl(&app, &root, filters, None, top_n, true, &request_id, &handle).await;
    crate::cancel::cleanup_op(&request_id);
    result
}

async fn search_stat_impl(
    app: &AppHandle,
    root: &str,
    filters: Option<SearchFilters>,
    min_bytes: Option<u64>,
    top_n: Option<u32>,
    by_mtime: bool,
    request_id: &str,
    handle: &crate::cancel::OpHandle,
) -> Result<StatSearchResult, String> {
    let root_path = PathBuf::from(root);
    if !root_path.is_dir() {
        return Err("Path is not a directory".into());
    }
    check_root_readable(&root_path)?;
    let filter = EntryFilter::new(&filters.unwrap_or_default())?;
    let ignores = root_ignores(&root_path, &filter);
    let top_n = top_n.unwrap_or(50).max(1) as usize;
    let min_bytes = min_bytes.unwrap_or(0);
    // Min-heap of Reverse((key, index)) keeps the N largest keys.
    let mut heap: BinaryHeap<Reverse<(u64, usize)>> = BinaryHeap::new();
    let mut kept: Vec<StatEntry> = Vec::new();
    let stats = WalkStats::default();

    let scanned = walk_entries(
        &root_path,
        &filter,
        ignores.as_ref(),
        handle,
        Some(app),
        request_id,
        &stats,
        |entry, rel, hidden| {
            if !entry.file_type().is_file() {
                return false;
            }
            let name = entry.file_name().to_string_lossy().to_string();
            if !filter.entry_allowed(&name, rel, hidden, false) {
                return false;
            }
            let md = match entry.metadata() {
                Ok(m) => m,
                Err(_) => return false,
            };
            // Recently modified: applies to the Largest and the Recent list alike.
            if !filter.modified_recently(&md) {
                return false;
            }
            let size = md.len();
            if size < min_bytes {
                return false;
            }
            let mtime = md.modified().ok().and_then(to_millis);
            let key = if by_mtime { mtime.unwrap_or(0) as u64 } else { size };
            if heap.len() < top_n {
                kept.push(StatEntry {
                    path: entry.path().to_string_lossy().to_string(),
                    name: name.to_string(),
                    size,
                    mtime,
                });
                let idx = kept.len() - 1;
                heap.push(Reverse((key, idx)));
                return false;
            }
            if let Some(Reverse((smallest, _))) = heap.peek() {
                if key > *smallest {
                    if let Some(Reverse((_, idx))) = heap.pop() {
                        kept[idx] = StatEntry {
                            path: entry.path().to_string_lossy().to_string(),
                            name: name.to_string(),
                            size,
                            mtime,
                        };
                        heap.push(Reverse((key, idx)));
                    }
                }
            }
            false
        },
    )
    .await?;

    // Descending by key (size or mtime).
    let mut order: Vec<(u64, usize)> = heap.into_iter().map(|Reverse(v)| v).collect();
    order.sort_by(|a, b| b.0.cmp(&a.0));
    let entries: Vec<StatEntry> = order.into_iter().map(|(_, idx)| kept.swap_remove(idx)).collect();

    // The walk finished; a filled heap that never saw a larger key still means
    // the list is the true top-N, so only report truncated when the walk was cut.
    let truncated = false;

    emit_progress(
        app,
        request_id,
        "done",
        scanned,
        stats.saw_hidden.load(Ordering::Relaxed),
        stats.denied.load(Ordering::Relaxed),
    );

    Ok(StatSearchResult { entries, truncated, scanned })
}

// ====================================================================
// search_has_subfolders (does the root own a subfolder?)
// ====================================================================

/// True when the search root holds at least one subfolder. Only the FIRST one is looked
/// for: the listing stops as soon as a folder shows up, so a root with thousands of files
/// costs one short read. A path that is no folder or cannot be listed is "no subfolders",
/// not an error — the folder path arrives character by character while it is typed.
#[tauri::command]
pub async fn search_has_subfolders(root: String) -> Result<bool, String> {
    Ok(has_subfolders(Path::new(&root)))
}

fn has_subfolders(root: &Path) -> bool {
    // Junctions and symlinks are no subfolders to this search: the walk never enters them.
    std::fs::read_dir(root)
        .map(|entries| entries.flatten().any(|entry| entry.file_type().map(|t| t.is_dir()).unwrap_or(false)))
        .unwrap_or(false)
}

// ====================================================================
// search_exclusion_probe (which Select-exclusions presets have targets here?)
// ====================================================================

/// Bounded entry budget of the exclusion probe: it stops early once every flag is
/// set, and a tree that hides some flag forever cannot spin the scan for free.
const PROBE_SCAN_CAP: usize = 30_000;

/// Which of the "Select exclusions" presets actually have something to match in the
/// search root (its subtree while Subfolders is on, its own entries otherwise). The
/// dropdown hides a preset whose flag is false, so the menu only offers exclusions
/// this folder can use.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExclusionProbe {
    pub dot_folders: bool,
    pub dot_files: bool,
    pub log_files: bool,
    pub zip_files: bool,
    pub dependencies: bool,
    pub build_output: bool,
    pub test_files: bool,
    pub documents: bool,
    pub images: bool,
    pub videos: bool,
}

impl ExclusionProbe {
    fn all_found(&self) -> bool {
        self.dot_folders
            && self.dot_files
            && self.log_files
            && self.zip_files
            && self.dependencies
            && self.build_output
            && self.test_files
            && self.documents
            && self.images
            && self.videos
    }
}

/// The probe's file-extension lists — the same extensions the presets' globs match
/// (search-filters.ts), lowercase without the dot.
const PROBE_DOCUMENT_EXTS: [&str; 3] = ["doc", "docx", "odt"];
const PROBE_IMAGE_EXTS: [&str; 9] = ["png", "jpg", "jpeg", "gif", "bmp", "webp", "svg", "ico", "tiff"];
const PROBE_VIDEO_EXTS: [&str; 7] = ["mp4", "mkv", "avi", "mov", "wmv", "webm", "flv"];

/// One entry's facts → flags. "Test files" = `*.test.*` / `*.spec.*` / `*_test.go` —
/// the common per-language test-name shapes (drawing-controller.test.ts …).
fn probe_entry(probe: &mut ExclusionProbe, name_lower: &str, ext: Option<&str>, is_dir: bool) {
    if is_dir {
        if name_lower.starts_with('.') {
            probe.dot_folders = true;
        }
        match name_lower {
            "node_modules" => probe.dependencies = true,
            "target" | "dist" | "build" => probe.build_output = true,
            _ => {}
        }
        return;
    }
    if name_lower.starts_with('.') {
        probe.dot_files = true;
    }
    match ext {
        Some("log") => probe.log_files = true,
        Some("zip") => probe.zip_files = true,
        Some(e) if PROBE_DOCUMENT_EXTS.contains(&e) => probe.documents = true,
        Some(e) if PROBE_IMAGE_EXTS.contains(&e) => probe.images = true,
        Some(e) if PROBE_VIDEO_EXTS.contains(&e) => probe.videos = true,
        _ => {}
    }
    if name_lower.contains(".test.") || name_lower.contains(".spec.") || name_lower.ends_with("_test.go") {
        probe.test_files = true;
    }
}

/// Which exclusion presets have targets under `root`. Bounded: early exit once every
/// flag is set, capped entries, and the known system folders are never entered (the
/// same full-path rule the walk prunes by). A path that is no folder or cannot be
/// listed is "nothing to exclude", not an error.
#[tauri::command]
pub async fn search_exclusion_probe(root: String, subfolders: bool) -> Result<ExclusionProbe, String> {
    let mut probe = ExclusionProbe {
        dot_folders: false,
        dot_files: false,
        log_files: false,
        zip_files: false,
        dependencies: false,
        build_output: false,
        test_files: false,
        documents: false,
        images: false,
        videos: false,
    };
    let root_path = Path::new(&root);
    let mut scanned = 0usize;
    for entry in WalkDir::new(root_path)
        .follow_links(false)
        // Subfolders off = the root's own entries only, exactly the walk's reach.
        .max_depth(if subfolders { 100 } else { 1 })
        .into_iter()
        .filter_entry(|e| {
            // CRITICAL: never prune the walk root itself.
            if e.path() == root_path || !e.file_type().is_dir() {
                return true;
            }
            !inside_system_folder(e.path())
        })
        .filter_map(|e| e.ok())
    {
        let is_dir = entry.file_type().is_dir();
        let name_lower = entry.file_name().to_string_lossy().to_lowercase();
        let ext = entry
            .path()
            .extension()
            .map(|e| e.to_string_lossy().to_lowercase());
        probe_entry(&mut probe, &name_lower, ext.as_deref(), is_dir);
        scanned += 1;
        if probe.all_found() || scanned >= PROBE_SCAN_CAP {
            break;
        }
    }
    Ok(probe)
}

// ====================================================================
// Tests
// ====================================================================

#[cfg(test)]
mod tests {
    use super::*;

    fn filters(include: &[&str], exclude: &[&str], hidden: bool, dots: bool) -> SearchFilters {
        SearchFilters {
            document_contents: false,
            file_paths: None,
            include_globs: include.iter().map(|s| s.to_string()).collect(),
            exclude_globs: exclude.iter().map(|s| s.to_string()).collect(),
            include_hidden: hidden,
            include_dot_folders: dots,
            modified_within_hours: None,
            max_file_size_mb: None,
            use_ignore_files: None,
            include_subfolders: None,
            skip_hidden_folders: None,
            skip_system_folders: None,
            skip_html_comments: None,
            skip_line_comments: None,
            skip_block_comments: None,
        }
    }

    #[test]
    fn exclude_wins_over_include() {
        let f = EntryFilter::new(&filters(&["**/.git/**", "*.rs"], &["**/.git/**"], true, true)).unwrap();
        assert!(!f.entry_allowed("config.rs", ".git/config.rs", false, false));
        assert!(f.entry_allowed("main.rs", "src/main.rs", false, false));
    }

    #[test]
    fn include_matches_name_or_relative_path() {
        let f = EntryFilter::new(&filters(&["*.ts"], &[], false, false)).unwrap();
        assert!(f.entry_allowed("a.ts", "deep/nested/a.ts", false, false));
        assert!(!f.entry_allowed("a.js", "deep/a.js", false, false));
    }

    #[test]
    fn empty_include_allows_all_minus_excludes() {
        let f = EntryFilter::new(&filters(&[], &["*.tmp"], false, false)).unwrap();
        assert!(f.entry_allowed("anything.bin", "x/anything.bin", false, false));
        assert!(!f.entry_allowed("keep.tmp", "keep.tmp", false, false));
    }

    // ---- exclude globs are scoped by entry type (module header) ----

    #[test]
    fn file_scoped_excludes_never_match_a_folder() {
        // `*.svg` (Images) excludes the file logo.svg but not a folder named `.svg`;
        // the folder belongs to the Dot folders rule (`.*/`).
        let f = EntryFilter::new(&filters(&[], &["*.svg"], true, true)).unwrap();
        assert!(!f.entry_allowed("logo.svg", "assets/logo.svg", false, false));
        assert!(f.entry_allowed(".svg", ".svg", false, true));
        assert!(f.dir_allowed(".svg", ".svg", false));
        let dots = EntryFilter::new(&filters(&[], &[".*/"], true, true)).unwrap();
        assert!(!dots.dir_allowed(".svg", ".svg", false));
        assert!(!dots.entry_allowed(".svg", ".svg", false, true));
        // …and a dot-named FILE is left to the Dot files rule (`.*`), not `.*/`.
        assert!(dots.entry_allowed(".env", ".env", false, false));
    }

    #[test]
    fn dir_scoped_excludes_prune_the_exact_folder_name() {
        let f = EntryFilter::new(&filters(&[], &["dist/", "node_modules/"], true, true)).unwrap();
        assert!(!f.dir_allowed("dist", "dist", false));
        assert!(!f.entry_allowed("dist", "dist", false, true));
        assert!(!f.entry_allowed("dep.txt", "node_modules/dep.txt", false, false));
        // Same-prefix names stay searchable.
        assert!(f.dir_allowed("distribution", "distribution", false));
        assert!(f.entry_allowed("dist.txt", "dist.txt", false, false));
    }

    #[test]
    fn plain_excludes_still_match_files_and_folders() {
        let f = EntryFilter::new(&filters(&[], &["Windows"], true, true)).unwrap();
        assert!(!f.dir_allowed("Windows", "Windows", false));
        assert!(!f.entry_allowed("Windows", "Windows", false, true));
    }

    #[test]
    fn dot_folders_separate_from_os_hidden() {
        // Dot rule off, OS hidden on: ".git" still blocked by the dot rule.
        let f = EntryFilter::new(&filters(&[], &[], true, false)).unwrap();
        assert!(!f.dir_allowed(".git", ".git", false));
        // OS hidden off, dots on: hidden-attribute folder blocked, dot folder kept.
        let f2 = EntryFilter::new(&filters(&[], &[], false, true)).unwrap();
        assert!(!f2.dir_allowed("AppData", "AppData", true));
        assert!(f2.dir_allowed(".git", ".git", false));
    }

    #[test]
    fn case_insensitive_glob_matching() {
        let f = EntryFilter::new(&filters(&["*.TS"], &[], false, false)).unwrap();
        assert!(f.entry_allowed("video.ts", "video.ts", false, false));
        assert!(f.entry_allowed("VIDEO.ts", "VIDEO.ts", false, false));
    }

    #[test]
    fn plain_matcher_offsets_multibyte() {
        // Non-ASCII (2-byte chars) before the match must not shift byte offsets.
        let re = build_matcher("héllo", false, false, false).unwrap();
        let line = "héllo wörld — héllo again";
        let hits: Vec<_> = find_matches_in_line(&re, line).collect();
        assert_eq!(hits.len(), 2);
        let (off, len) = hits[0];
        assert_eq!(&line[off..off + len], "héllo");
        let (off2, _) = hits[1];
        assert!(off2 > off);
    }

    #[test]
    fn whole_word_and_case_flags() {
        let cs = build_matcher("Main", true, false, false).unwrap();
        assert_eq!(find_matches_in_line(&cs, "Maintain Main").count(), 2);
        let ww = build_matcher("Main", false, true, false).unwrap();
        assert_eq!(find_matches_in_line(&ww, "Maintain Main").count(), 1);
        assert!(find_matches_in_line(&ww, "Maintain").next().is_none());
    }

    #[test]
    fn binary_sniff_detects_nul() {
        assert!(is_probably_binary(&[b'a', 0, b'b']));
        assert!(!is_probably_binary(b"plain text file"));
    }

    #[test]
    fn rel_to_slash_normalizes_separators() {
        let p = PathBuf::from("a").join("b").join("c.txt");
        assert_eq!(rel_to_slash(&p), "a/b/c.txt");
    }

    // ---- cancellation stops the disk work (registry itself: cancel.rs tests) ----

    fn temp_tree(files: usize) -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        for i in 0..files {
            std::fs::write(dir.path().join(format!("f{i}.txt")), "needle here").unwrap();
        }
        dir
    }

    #[tokio::test]
    async fn walk_stops_before_the_next_entry_after_a_cancel() {
        let dir = temp_tree(200);
        let id = "search-test-walk";
        let handle = crate::cancel::register_op(id);
        let filter = EntryFilter::new(&SearchFilters::default()).unwrap();
        let mut visited = 0usize;
        let result = walk_entries(dir.path(), &filter, None, &handle, None, id, &WalkStats::default(), |_, _, _| {
            visited += 1;
            // The cancel lands while the first entry is being processed.
            crate::cancel::cancel_op(id);
            false
        })
        .await;
        crate::cancel::cleanup_op(id);
        // One entry, not the next 499: the walk used to look at the cancel every 500.
        assert_eq!(visited, 1);
        assert_eq!(result.unwrap_err(), crate::cancel::E_CANCELED);
    }

    #[tokio::test]
    async fn walk_reports_a_cancel_seen_by_the_callback_as_canceled() {
        // A callback that stops because it saw the cancel must end the walk with
        // E_CANCELED; the same `true` otherwise means "limit reached, finished".
        let dir = temp_tree(5);
        let id = "search-test-walk-stop";
        let handle = crate::cancel::register_op(id);
        let filter = EntryFilter::new(&SearchFilters::default()).unwrap();
        let result = walk_entries(dir.path(), &filter, None, &handle, None, id, &WalkStats::default(), |_, _, _| {
            crate::cancel::cancel_op(id);
            true
        })
        .await;
        crate::cancel::cleanup_op(id);
        assert_eq!(result.unwrap_err(), crate::cancel::E_CANCELED);
    }

    #[tokio::test]
    async fn text_search_cancelled_before_it_starts_opens_nothing() {
        let dir = temp_tree(3);
        let id = "search-test-early";
        // The frontend gave up before this request registered: it must be born cancelled.
        crate::cancel::cancel_op(id);
        let handle = crate::cancel::register_op(id);
        let result = search_text_impl(
            None,
            dir.path().to_str().unwrap(),
            "needle",
            None,
            None,
            None,
            None,
            None,
            None,
            id,
            &handle,
        )
        .await;
        crate::cancel::cleanup_op(id);
        assert_eq!(result.unwrap_err(), crate::cancel::E_CANCELED);
    }

    #[tokio::test]
    async fn text_scan_cancelled_during_a_read_skips_matching_then_opens_nothing() {
        let dir = temp_tree(2);
        let a = dir.path().join("f0.txt");
        let b = dir.path().join("f1.txt");
        let md_a = std::fs::metadata(&a).unwrap();
        let md_b = std::fs::metadata(&b).unwrap();
        let re = || build_matcher("needle", false, false, false).unwrap();

        // Born cancelled (the cancel came before the registration): no file is opened.
        let early = "search-test-scan-early";
        crate::cancel::cancel_op(early);
        let early_handle = crate::cancel::register_op(early);
        let mut scan = TextScan::new(re(), 1024, 100, &early_handle, CommentSkip::default());
        assert!(scan.scan_file(&a, &md_a, || {}));
        assert_eq!(scan.files_read, 0);
        assert!(scan.matches.is_empty());
        crate::cancel::cleanup_op(early);

        // Cancelled while a.txt is being read: the read finishes, its content is never
        // matched…
        let id = "search-test-scan";
        let handle = crate::cancel::register_op(id);
        let mut scan = TextScan::new(re(), 1024, 100, &handle, CommentSkip::default());
        assert!(scan.scan_file(&a, &md_a, || crate::cancel::cancel_op(id)));
        assert_eq!(scan.files_read, 1);
        assert!(scan.matches.is_empty());
        // …and no further file is opened.
        assert!(scan.scan_file(&b, &md_b, || {}));
        assert_eq!(scan.files_read, 1);
        crate::cancel::cleanup_op(id);
    }

    #[tokio::test]
    async fn text_search_still_finds_matches_and_counts_reads() {
        let dir = temp_tree(3);
        let id = "search-test-happy";
        let handle = crate::cancel::register_op(id);
        let result = search_text_impl(
            None,
            dir.path().to_str().unwrap(),
            "needle",
            None,
            None,
            None,
            None,
            None,
            None,
            id,
            &handle,
        )
        .await;
        crate::cancel::cleanup_op(id);
        let result = result.unwrap();
        assert_eq!(result.files_read, 3);
        assert_eq!(result.matches.len(), 3);
        // The walk counts the root itself: the 3 files plus one.
        assert_eq!(result.scanned, 4);
    }

    #[test]
    fn read_capped_holds_when_a_file_grew_after_its_size_check() {
        let dir = temp_tree(1);
        let path = dir.path().join("f0.txt");
        let real = std::fs::metadata(&path).unwrap().len();
        let cap = real - 1;
        // The size check saw no more than `cap` bytes; by the read the file is larger.
        assert_eq!(read_capped(&path, cap, cap).unwrap(), None);
        // Exactly at the cap is read whole.
        assert_eq!(read_capped(&path, real, cap).unwrap().map(|b| b.len()), Some(real as usize));
    }

    // ---- root ignore rules and the recently-modified filter ----

    /// One ignored folder, one ignored file and one kept file — all holding the needle —
    /// plus a root `.ignore` with `rules`.
    fn ignore_tree(rules: &str) -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        for rel in ["keep.txt", "node_modules/dep.txt", "logs/debug.log"] {
            let path = dir.path().join(rel);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, "needle here").unwrap();
        }
        std::fs::write(dir.path().join(".ignore"), rules).unwrap();
        dir
    }

    async fn files_read(dir: &tempfile::TempDir, filters: SearchFilters) -> usize {
        let id = "search-test-ignore";
        let handle = crate::cancel::register_op(id);
        let result = search_text_impl(
            None,
            dir.path().to_str().unwrap(),
            "needle",
            None,
            None,
            None,
            Some(filters),
            None,
            None,
            id,
            &handle,
        )
        .await;
        crate::cancel::cleanup_op(id);
        result.unwrap().files_read as usize
    }

    #[tokio::test]
    async fn root_ignore_rules_skip_a_folder_whole_unless_toggled_off() {
        // `.ignore` excludes the folder, and the file inside the other one.
        let dir = ignore_tree("node_modules/\n*.log\n");
        assert_eq!(files_read(&dir, SearchFilters::default()).await, 1);
        let off = SearchFilters { use_ignore_files: Some(false), ..SearchFilters::default() };
        assert_eq!(files_read(&dir, off).await, 3);
    }

    #[tokio::test]
    async fn search_ignore_rules_take_precedence_over_ignore() {
        // No `.search-ignore` per root anymore: with only `.ignore` the walk skips the
        // folder and the log files, whatever the (absent) store says.
        let dir = ignore_tree("node_modules/\n*.log\n");
        assert_eq!(files_read(&dir, SearchFilters::default()).await, 1);
    }

    #[tokio::test]
    async fn recently_modified_filter_keeps_only_files_written_in_the_window() {
        let dir = temp_tree(3);
        // f0.txt was written two hours ago.
        let past = SystemTime::now() - Duration::from_secs(2 * 3600);
        std::fs::OpenOptions::new()
            .write(true)
            .open(dir.path().join("f0.txt"))
            .unwrap()
            .set_modified(past)
            .unwrap();

        let last_hour = SearchFilters { modified_within_hours: Some(1.0), ..SearchFilters::default() };
        assert_eq!(files_read(&dir, last_hour).await, 2);
        let last_three_hours = SearchFilters { modified_within_hours: Some(3.0), ..SearchFilters::default() };
        assert_eq!(files_read(&dir, last_three_hours).await, 3);
        // An impossible value is ignored: never a panic, never an empty result.
        let broken = SearchFilters { modified_within_hours: Some(f64::NAN), ..SearchFilters::default() };
        assert_eq!(files_read(&dir, broken).await, 3);
    }

    #[tokio::test]
    async fn subfolders_off_searches_the_root_entries_only() {
        // keep.txt, node_modules/dep.txt and logs/debug.log all hold the needle.
        let dir = ignore_tree("");
        let root_only = SearchFilters { include_subfolders: Some(false), ..SearchFilters::default() };
        assert_eq!(files_read(&dir, root_only).await, 1);
        // On, and omitted as every caller sent it before: the whole tree, as before.
        let on = SearchFilters { include_subfolders: Some(true), ..SearchFilters::default() };
        assert_eq!(files_read(&dir, on).await, 3);
    }

    #[test]
    fn first_subfolder_ends_the_check() {
        assert!(has_subfolders(ignore_tree("").path()));
        // Files only, a file and a missing path: no subfolders, and no error.
        assert!(!has_subfolders(temp_tree(3).path()));
        let dir = temp_tree(1);
        assert!(!has_subfolders(&dir.path().join("f0.txt")));
        assert!(!has_subfolders(&dir.path().join("missing")));
    }

    // ---- the Search limit dropdown: 1,000 / 2,000 only, per-mode defaults ----

    #[test]
    fn popup_limit_accepts_only_1000_and_2000() {
        // Name search: no limit sent (the pre-dropdown callers) = the 1,000 default.
        assert_eq!(popup_limit(None, NAMES_DEFAULT_LIMIT), 1000);
        assert_eq!(popup_limit(Some(4), NAMES_DEFAULT_LIMIT), 1000);
        assert_eq!(popup_limit(Some(1000), NAMES_DEFAULT_LIMIT), 1000);
        assert_eq!(popup_limit(Some(2000), NAMES_DEFAULT_LIMIT), 2000);
        // Text search: same two values, its own 2,000 default.
        assert_eq!(popup_limit(None, TEXT_DEFAULT_LIMIT), 2000);
        assert_eq!(popup_limit(Some(5000), TEXT_DEFAULT_LIMIT), 2000);
        assert_eq!(popup_limit(Some(1000), TEXT_DEFAULT_LIMIT), 1000);
        assert_eq!(popup_limit(Some(2000), TEXT_DEFAULT_LIMIT), 2000);
    }

    /// `files` entries whose names all match the needle.
    fn big_name_tree(files: usize) -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        for i in 0..files {
            std::fs::write(dir.path().join(format!("needle{i}.txt")), "").unwrap();
        }
        dir
    }

    async fn name_search(dir: &tempfile::TempDir, limit: Option<u32>) -> NameSearchResult {
        let id = "search-test-name-limit";
        let handle = crate::cancel::register_op(id);
        let result =
            search_names_impl(None, dir.path().to_str().unwrap(), "needle", None, None, None, limit, id, &handle).await;
        crate::cancel::cleanup_op(id);
        result.unwrap()
    }

    #[tokio::test]
    async fn name_search_counts_each_match_once_and_stops_at_the_limit() {
        let dir = big_name_tree(1001);
        // No limit sent: the name search's own 1,000 — the walk stops there, truncated.
        let r = name_search(&dir, None).await;
        assert_eq!(r.entries.len(), 1000);
        assert!(r.truncated);
        // The dropdown's other value lifts the cap past the tree: everything, not truncated.
        let r = name_search(&dir, Some(2000)).await;
        assert_eq!(r.entries.len(), 1001);
        assert!(!r.truncated);
        // Anything else falls back to the default — never a caller-controlled value.
        let r = name_search(&dir, Some(3)).await;
        assert_eq!(r.entries.len(), 1000);
        assert!(r.truncated);
    }

    #[tokio::test]
    async fn name_search_below_the_limit_is_not_truncated() {
        let r = name_search(&big_name_tree(3), Some(1000)).await;
        assert_eq!(r.entries.len(), 3);
        assert!(!r.truncated);
    }

    async fn text_search(dir: &tempfile::TempDir, limit: Option<u32>) -> TextSearchResult {
        let id = "search-test-text-limit";
        let handle = crate::cancel::register_op(id);
        let result = search_text_impl(
            None,
            dir.path().to_str().unwrap(),
            "aa",
            None,
            None,
            None,
            None,
            None,
            limit,
            id,
            &handle,
        )
        .await;
        crate::cancel::cleanup_op(id);
        result.unwrap()
    }

    #[tokio::test]
    async fn text_search_counts_every_match_on_a_line_and_stops_at_the_limit() {
        let dir = tempfile::tempdir().unwrap();
        // 1,001 matches on ONE line: every one of them counts toward the limit.
        std::fs::write(dir.path().join("multi.txt"), "aa ".repeat(1001)).unwrap();
        // No limit sent: the text search's own 2,000 — all of the file's matches come back.
        let r = text_search(&dir, None).await;
        assert_eq!(r.matches.len(), 1001);
        assert!(!r.truncated);
        // Stopped at the dropdown's smaller value, mid-line: 1,000 of the 1,001.
        let r = text_search(&dir, Some(1000)).await;
        assert_eq!(r.matches.len(), 1000);
        assert!(r.truncated);
        assert!(r.matches.iter().all(|m| m.line_number == 1));
        assert_eq!(r.files_with_matches, 1);
        // Anything else falls back to the text default, never the sent value.
        let r = text_search(&dir, Some(4)).await;
        assert_eq!(r.matches.len(), 1001);
    }

    #[tokio::test]
    async fn text_search_below_the_limit_reports_no_truncation() {
        // "aa aa aa aa aa" (5 matches on one line) plus one match in each of two files.
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("multi.txt"), "aa aa aa aa aa\n").unwrap();
        std::fs::write(dir.path().join("one.txt"), "aa here\n").unwrap();
        std::fs::write(dir.path().join("two.txt"), "also aa\n").unwrap();
        let r = text_search(&dir, Some(1000)).await;
        assert_eq!(r.matches.len(), 7);
        // Every file's match sits on its line 1; multi.txt's single line holds 5 of them.
        assert_eq!(r.matches.iter().filter(|m| m.line_number == 1).count(), 7);
        assert_eq!(r.matches.iter().filter(|m| m.path.ends_with("multi.txt")).count(), 5);
        assert_eq!(r.files_with_matches, 3);
        assert!(!r.truncated);
    }
}
