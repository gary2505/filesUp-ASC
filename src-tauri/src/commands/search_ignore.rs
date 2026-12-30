//! Search ignore rules (global-search-v1).
//!
//! One app-managed JSON store holds every rule FilesUp's Global Search applies, next to
//! the settings (`%APPDATA%\filesUP\.search-ignore.json` — Windows treats the folder
//! name case-insensitively, so `%APPDATA%\FilesUp` is the same place). The UI edits one
//! pattern per line and writes the JSON; `.gitignore`-style patterns mean the same as
//! ever. Rules are global (every search) or per folder (that folder and all its
//! descendants — anchored at the folder, so `/dist/` excludes `dist` right inside it):
//!
//! ```json
//! {
//!   "global": [".git/", "node_modules/"],
//!   "folders": {
//!     "D:/Projects/FilesUp": ["/dist/", "*.log"],
//!     "D:/Projects/FilesUp/src-tauri": ["/target/"]
//!   }
//! }
//! ```
//!
//! A root `.ignore` file is still respected as a separate, read-mostly source: shown by
//! its rules and edited only on an explicit request, never copied or migrated. On a
//! conflict the store rules decide, then `.ignore` (see the file order in `IgnoreRules`).
//!
//! One matcher serves the walker (`commands::search::walk_entries`), the editor
//! (`search_ignore_explain`) and file loading: comments, globs, folder rules (trailing
//! `/`), negations (`!`) and escapes resolve the same way everywhere. It is built on
//! globset (already a dependency of the search); the `ignore` crate is not in the tree.

use globset::{GlobBuilder, GlobSet, GlobSetBuilder};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

/// The app-managed rules store: global and per-folder rules, written by the editor.
pub const STORE_FILE: &str = ".search-ignore.json";
/// The store lives next to settings.json (`dirs::config_dir()`).
const STORE_DIR: &str = "filesUP";
/// A rules file the folder may already have. Respected as-is, edited only on request.
pub const IGNORE_FILE: &str = ".ignore";
/// Rule source reported by the matcher: the folder rules of the store.
const ORIGIN_FOLDER: &str = "folder";
/// Rule source: the store's global rules.
const ORIGIN_GLOBAL: &str = "global";

/// Stamp of a file that does not exist (Save then creates it).
const STAMP_MISSING: &str = "missing";
/// Upper bound of lines compiled from one rule list: a huge list must not stall every search.
const MAX_RULES_PER_FILE: usize = 5000;

// ====================================================================
// Matcher
// ====================================================================

/// One compiled line of a rule list.
#[derive(Debug, Clone, PartialEq, Eq)]
struct RuleLine {
    /// Position in the list: the LAST matching line decides.
    order: usize,
    negated: bool,
    /// Written with a trailing `/`: only matches folders.
    dir_only: bool,
    /// The line as written (the editor shows it).
    original: String,
}

/// The lines of ONE rule list, split by what they are matched against.
#[derive(Debug)]
struct RuleSet {
    /// Lines with a separator inside, matched against the path relative to the rules'
    /// anchor folder. `None` when the list has no such line.
    path: Option<(GlobSet, Vec<RuleLine>)>,
    /// Separator-free lines, matched against the entry name at any depth.
    name: Option<(GlobSet, Vec<RuleLine>)>,
    /// Lines the glob compiler rejected. They stay in the store and never match.
    invalid: Vec<String>,
}

impl RuleSet {
    /// The line that decides an entry, if any: the LAST matching line wins, and a
    /// folder-only line never decides a file.
    fn last_match<'a>(&'a self, rel_path: &str, name: &str, is_dir: bool) -> Option<&'a RuleLine> {
        let mut best: Option<&'a RuleLine> = None;
        let mut consider = |line: &'a RuleLine| {
            if line.dir_only && !is_dir {
                return;
            }
            if best.map_or(true, |current| line.order > current.order) {
                best = Some(line);
            }
        };
        if let Some((globs, lines)) = &self.path {
            for idx in globs.matches(rel_path) {
                if let Some(line) = lines.get(idx) {
                    consider(line);
                }
            }
        }
        if let Some((globs, lines)) = &self.name {
            for idx in globs.matches(name) {
                if let Some(line) = lines.get(idx) {
                    consider(line);
                }
            }
        }
        best
    }
}

// ====================================================================
// Rule application
// ====================================================================

/// One rule list with its anchor: where its folder sits relative to the search root.
/// Anchored (separator-carrying) patterns are matched against the entry path relative
/// to the ANCHOR folder, so a key's `/dist/` means the `dist` inside that key's folder
/// no matter where the search root is.
#[derive(Debug)]
struct ScopedRules {
    /// Path of the search root relative to the key, `/`-separated, when the key sits
    /// ABOVE the root (its rules govern the whole search): prepended to every entry
    /// path. Empty otherwise.
    head: String,
    /// Path of the key relative to the search root with a trailing `/`, when the key
    /// lies INSIDE the root: only entries under the key are governed. Empty when the
    /// key IS the root or sits above it.
    tail: String,
    /// `Err` when the list could not be compiled at all: it then decides nothing.
    rules: Result<RuleSet, String>,
    /// Where the deciding line came from: "folder" | "global" | ".ignore".
    origin: &'static str,
}

impl ScopedRules {
    /// The entry path relative to the anchor: `None` when this list does not govern the
    /// entry (the entry is not under the key).
    fn rel_to_key<'a>(&'a self, rel: &'a str) -> Option<&'a str> {
        if self.tail.is_empty() {
            return Some(rel);
        }
        rel.starts_with(&self.tail).then(|| &rel[self.tail.len()..])
    }

    /// The deciding line of an entry within this list and its origin.
    fn decide(&self, rel: &str, name: &str, is_dir: bool) -> Option<(&RuleLine, &'static str)> {
        let stripped = self.rel_to_key(rel)?;
        let owned;
        let rel_key = if self.head.is_empty() {
            stripped
        } else {
            owned = format!("{}/{}", self.head, stripped);
            owned.as_str()
        };
        self.rules.as_ref().ok()?.last_match(rel_key, name, is_dir).map(|line| (line, self.origin))
    }
}

/// Every rule list that applies to one search, HIGHEST precedence first: the first list
/// with a matching line decides, and within a list the last matching line does. Folder
/// keys deeper down come first (most specific), then keys above the root, closest to it
/// first, then the global rules, then `.ignore`.
#[derive(Debug, Default)]
pub struct IgnoreRules {
    files: Vec<ScopedRules>,
}

impl IgnoreRules {
    /// The draft lists of the editor, all anchored at the search folder: the folder's
    /// own rules first, then the global ones, then `.ignore`. A missing list is `None`.
    pub fn from_texts(global: Option<&str>, folder: Option<&str>, ignore: Option<&str>) -> IgnoreRules {
        let mut files = Vec::new();
        for (origin, text) in [(ORIGIN_FOLDER, folder), (ORIGIN_GLOBAL, global), (IGNORE_FILE, ignore)] {
            if let Some(text) = text {
                files.push(ScopedRules { head: String::new(), tail: String::new(), rules: compile_rules(text), origin });
            }
        }
        IgnoreRules { files }
    }

    /// The lists one search walks with: the store's global rules, the rules of every
    /// folder key that touches `root` (the root itself, keys inside it, keys above it —
    /// those govern the whole search), and the root's `.ignore`. Keys unrelated to the
    /// root are skipped. A list that cannot be compiled decides nothing.
    pub fn for_search(root: &Path, store: &StoreDocument, ignore_text: Option<&str>) -> IgnoreRules {
        let Some(root_key) = normalize_root(&root.to_string_lossy()) else {
            return IgnoreRules::from_texts(None, None, ignore_text);
        };
        let root_lc = root_key.to_lowercase();
        let mut inside: Vec<(String, Result<RuleSet, String>)> = Vec::new();
        let mut above: Vec<(String, Result<RuleSet, String>)> = Vec::new();
        for (key, patterns) in &store.folders {
            if patterns.is_empty() {
                continue;
            }
            let compiled = compile_rules(&patterns.join("\n"));
            let key_lc = key.to_lowercase();
            if key_lc == root_lc {
                // The root itself: the whole search, nothing stripped or prepended.
                inside.push((String::new(), compiled));
            } else if root_key.len() > key.len() && root_lc.starts_with(&format!("{key_lc}/")) {
                // A key inside the root: governs its own subtree.
                inside.push((format!("{}/", &root_key[key.len() + 1..]), compiled));
            } else if key.len() > root_key.len() && key_lc.starts_with(&format!("{root_lc}/")) {
                // A key above the root: the whole search, seen from the key.
                above.push((key[root_key.len() + 1..].to_string(), compiled));
            }
        }
        // Most specific first; within the ancestors, the one closest to the root.
        inside.sort_by(|a, b| b.0.matches('/').count().cmp(&a.0.matches('/').count()));
        above.sort_by(|a, b| a.0.matches('/').count().cmp(&b.0.matches('/').count()));
        let mut files: Vec<ScopedRules> = inside
            .into_iter()
            .map(|(tail, rules)| ScopedRules { head: String::new(), tail, rules, origin: ORIGIN_FOLDER })
            .collect();
        files.extend(above.into_iter().map(|(head, rules)| ScopedRules { head, tail: String::new(), rules, origin: ORIGIN_FOLDER }));
        for (origin, list) in [
            (ORIGIN_GLOBAL, store.global.join("\n")),
            (IGNORE_FILE, ignore_text.unwrap_or_default().to_string()),
        ] {
            if !list.is_empty() {
                files.push(ScopedRules { head: String::new(), tail: String::new(), rules: compile_rules(&list), origin });
            }
        }
        IgnoreRules { files }
    }

    /// True when `rel_path` (relative to the search root, `/`-separated; `name` is its
    /// last component) is excluded.
    pub fn is_ignored(&self, rel_path: &str, name: &str, is_dir: bool) -> bool {
        self.decide(rel_path, name, is_dir).map_or(false, |(line, _)| !line.negated)
    }

    /// How the rules treat `rel_path`. A folder above the item that is already excluded
    /// decides first: the walk never enters it, so nothing inside can be re-included.
    pub fn explain(&self, rel_path: &str, is_dir: bool) -> IgnoreExplain {
        if let Some((via, line, origin)) = self.excluded_ancestor(rel_path) {
            return IgnoreExplain { ignored: true, rule: Some(line.original.clone()), source: Some(origin), via: Some(via) };
        }
        match self.decide(rel_path, name_of(rel_path), is_dir) {
            Some((line, origin)) => IgnoreExplain {
                ignored: !line.negated,
                rule: Some(line.original.clone()),
                source: Some(origin),
                via: None,
            },
            None => IgnoreExplain { ignored: false, rule: None, source: None, via: None },
        }
    }

    /// The deciding line of an entry and its list: the first list (highest precedence)
    /// with a matching line.
    fn decide(&self, rel_path: &str, name: &str, is_dir: bool) -> Option<(&RuleLine, &'static str)> {
        self.files.iter().find_map(|file| file.decide(rel_path, name, is_dir))
    }

    /// The highest folder above `rel_path` that the rules exclude, as `(path, line,
    /// origin)`. Ancestors are walked per list, in that list's own coordinates; the
    /// reported path stays in the search root's.
    fn excluded_ancestor(&self, rel_path: &str) -> Option<(String, &RuleLine, &'static str)> {
        for file in &self.files {
            let Some(stripped) = file.rel_to_key(rel_path) else { continue };
            let Ok(rules) = file.rules.as_ref() else { continue };
            let owned_key;
            let rel_key = if file.head.is_empty() {
                stripped
            } else {
                owned_key = format!("{}/{}", file.head, stripped);
                owned_key.as_str()
            };
            // `rel_key` = the head segments + the part of rel_path after the tail: the
            // head segments are the search root seen from the key, not ancestors of the
            // item, so they are skipped both in the walk and in the reported path.
            let head_count = if file.head.is_empty() { 0 } else { file.head.split('/').count() };
            let tail_segments = if file.tail.is_empty() { 0 } else { file.tail.trim_end_matches('/').split('/').count() };
            let key_segments: Vec<&str> = rel_key.split('/').collect();
            let rel_segments: Vec<&str> = rel_path.split('/').collect();
            let mut key_prefix = String::new();
            for i in head_count..key_segments.len().saturating_sub(1) {
                if !key_prefix.is_empty() {
                    key_prefix.push('/');
                }
                key_prefix.push_str(key_segments[i]);
                if let Some(line) = rules.last_match(&key_prefix, key_segments[i], true) {
                    if !line.negated {
                        let via = rel_segments[..tail_segments + i - head_count + 1].join("/");
                        return Some((via, line, file.origin));
                    }
                }
            }
        }
        None
    }
}

fn name_of(rel_path: &str) -> &str {
    rel_path.rsplit('/').next().unwrap_or(rel_path)
}

/// A parsed rules line, ready to compile.
struct ParsedLine {
    /// Glob source: a bare name, or a `/` path relative to the rules' anchor folder.
    glob: String,
    negated: bool,
    dir_only: bool,
    /// Has a separator inside: matched against the relative path, not only the name.
    anchored: bool,
}

/// Parse one gitignore-style line. `None` for blank lines and comments.
fn parse_line(raw: &str) -> Option<ParsedLine> {
    let mut body = raw.trim_end_matches('\r');
    // A leading `!` negates. `\!` and `\#` stay literal (`to_glob` resolves the escape).
    let negated = body.starts_with('!');
    if negated {
        body = &body[1..];
    }
    if body.is_empty() || body.starts_with('#') {
        return None;
    }

    // Trailing spaces are not part of the pattern unless a backslash escapes them.
    let bytes = body.as_bytes();
    let mut end = bytes.len();
    while end > 0 && bytes[end - 1] == b' ' {
        let mut backslashes = 0;
        while backslashes < end - 1 && bytes[end - 2 - backslashes] == b'\\' {
            backslashes += 1;
        }
        if backslashes % 2 == 1 {
            break;
        }
        end -= 1;
    }
    body = &body[..end];

    // A trailing separator marks a folder rule; any other separator anchors the line to
    // the rules' anchor folder (a leading `/` only anchors).
    let dir_only = body.ends_with('/');
    if dir_only {
        body = &body[..body.len() - 1];
    }
    let anchored = body.contains('/');
    let body = body.strip_prefix('/').unwrap_or(body);
    if body.is_empty() {
        return None;
    }
    // `folder/**` covers what is INSIDE the folder, never the folder itself; the trailing
    // `/*` keeps the glob from matching the folder with an empty remainder.
    let glob = to_glob(body);
    let glob = if glob.ends_with("/**") { format!("{glob}/*") } else { glob };
    Some(ParsedLine { glob, negated, dir_only, anchored })
}

/// Rewrite a pattern as a globset glob.
///
/// globset reads `\` as a path separator on Windows, so a backslash-quoted character
/// becomes a one-character class instead (`\*` → `[*]`). The braces a rules list reads
/// literally are quoted the same way: globset would take them for alternates.
fn to_glob(body: &str) -> String {
    let mut glob = String::with_capacity(body.len());
    let mut chars = body.chars();
    while let Some(c) = chars.next() {
        match c {
            '\\' => match chars.next() {
                Some('/') => glob.push('/'),
                Some(quoted @ ('*' | '?' | '[' | ']' | '{' | '}' | '!' | '#' | ' ' | '\\')) => {
                    glob.push('[');
                    glob.push(quoted);
                    glob.push(']');
                }
                // Anything else is a plain character, with or without the backslash.
                Some(plain) => glob.push(plain),
                None => {}
            },
            '{' => glob.push_str("[{]"),
            '}' => glob.push_str("[}]"),
            // A class runs to its closing bracket; an unclosed `[` is a literal.
            '[' => {
                let mut class = String::from("[");
                let mut closed = false;
                for next in chars.by_ref() {
                    class.push(next);
                    if next == ']' {
                        closed = true;
                        break;
                    }
                }
                glob.push_str(if closed { class.as_str() } else { "[[]" });
            }
            other => glob.push(other),
        }
    }
    glob
}

/// Compile the lines of one rule list. A line the glob compiler rejects is reported in
/// `invalid` and skipped; only a list whose whole set cannot be built is an `Err`.
fn compile_rules(text: &str) -> Result<RuleSet, String> {
    let mut path = GlobSetBuilder::new();
    let mut name = GlobSetBuilder::new();
    let mut path_lines: Vec<RuleLine> = Vec::new();
    let mut name_lines: Vec<RuleLine> = Vec::new();
    let mut invalid = Vec::new();

    for (order, raw) in text.lines().enumerate() {
        if order >= MAX_RULES_PER_FILE {
            break;
        }
        let Some(parsed) = parse_line(raw) else { continue };
        let rule = RuleLine {
            order,
            negated: parsed.negated,
            dir_only: parsed.dir_only,
            original: raw.trim_end_matches('\r').to_string(),
        };
        let (builder, lines) = if parsed.anchored { (&mut path, &mut path_lines) } else { (&mut name, &mut name_lines) };
        // Case-insensitive like the rest of the search filters (Windows names); `*` and
        // `?` never cross a separator, as in a rules file.
        let glob = GlobBuilder::new(&parsed.glob)
            .case_insensitive(true)
            .literal_separator(true)
            .build();
        match glob {
            Ok(glob) => {
                builder.add(glob);
                lines.push(rule);
            }
            Err(_) => invalid.push(rule.original),
        }
    }

    let build = |builder: GlobSetBuilder, lines: Vec<RuleLine>| -> Result<Option<(GlobSet, Vec<RuleLine>)>, String> {
        if lines.is_empty() {
            return Ok(None);
        }
        Ok(Some((builder.build().map_err(|e| format!("Rules cannot be compiled: {e}"))?, lines)))
    };
    Ok(RuleSet { path: build(path, path_lines)?, name: build(name, name_lines)?, invalid })
}

// ====================================================================
// Loading (walker)
// ====================================================================

/// Read one file of `folder`. `Ok(None)` = the file does not exist (normal).
/// `InvalidData` = something other than a regular UTF-8 text file sits under that name.
fn read_named_file(folder: &Path, name: &str) -> io::Result<Option<String>> {
    read_text_file(&folder.join(name))
}

pub(super) const GITIGNORE_FILE: &str = ".gitignore";

/// A native .gitignore list, anchored at the folder that contains it.
pub(super) struct Gitignore {
    folder: PathBuf,
    rules: RuleSet,
}

impl Gitignore {
    pub(super) fn load(folder: &Path) -> Option<Self> {
        let text = read_named_file(folder, GITIGNORE_FILE).ok()??;
        Some(Self { folder: folder.to_path_buf(), rules: compile_rules(&text).ok()? })
    }

    pub(super) fn decision(&self, path: &Path, is_dir: bool) -> Option<bool> {
        let relative = path.strip_prefix(&self.folder).ok()?.to_string_lossy();
        #[cfg(windows)]
        let relative = relative.replace('\\', "/");
        self.rules.last_match(&relative, name_of(&relative), is_dir).map(|line| !line.negated)
    }
}

/// The text of the file at `path`, when it is there. `Ok(None)` = it does not exist
/// (normal). `InvalidData` = something other than a regular UTF-8 text file sits there.
fn read_text_file(path: &Path) -> io::Result<Option<String>> {
    let md = match fs::symlink_metadata(path) {
        Ok(md) => md,
        // Not there is the normal case, not an error.
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e),
    };
    // The link itself: a link or a folder in place of the file is not a rules file.
    if !md.file_type().is_file() {
        return Err(io::Error::new(io::ErrorKind::InvalidData, format!("{} is not a regular file", path.display())));
    }
    let bytes = fs::read(path)?;
    // UTF-8 with an optional byte-order mark; any other encoding is reported, not guessed.
    let bytes = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF][..]).unwrap_or(&bytes);
    String::from_utf8(bytes.to_vec())
        .map(Some)
        .map_err(|_| io::Error::new(io::ErrorKind::InvalidData, "not a UTF-8 text file"))
}

/// The rules one search walks with: the app store (global + folder keys around the
/// root) plus the root's `.ignore`. A missing or broken store never fails the search —
/// it decides nothing and is logged.
pub fn load_root_rules(root: &Path) -> IgnoreRules {
    let ignore_text = match read_named_file(root, IGNORE_FILE) {
        Ok(None) => None,
        Ok(Some(text)) => Some(text),
        Err(e) => {
            log::warn!("search: rules file {IGNORE_FILE} in {}: {e}", root.display());
            None
        }
    };
    let mut store = StoreDocument::default();
    match store_path() {
        Ok(path) => match load_store_at(&path) {
            Ok(Some(doc)) => store = doc,
            Ok(None) => {}
            Err(e) => log::warn!("search: store {}: {e}", path.display()),
        },
        Err(e) => log::warn!("search: ignore store not found: {e}"),
    }
    IgnoreRules::for_search(root, &store, ignore_text.as_deref())
}

// ====================================================================
// Store
// ====================================================================

/// The app-managed rules store (Rust side of the editor's JSON).
#[derive(Debug, Default, Serialize, Deserialize)]
pub struct StoreDocument {
    /// Patterns applied to every search.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub global: Vec<String>,
    /// Absolute folder path (`/`-separated) → patterns for that folder's whole subtree.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub folders: BTreeMap<String, Vec<String>>,
}

/// `%APPDATA%\filesUP\.search-ignore.json` — the same folder as settings.json. A
/// missing directory is created only when the store is written.
fn store_path() -> io::Result<PathBuf> {
    let mut dir =
        dirs::config_dir().ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "Cannot resolve the config dir"))?;
    dir.push(STORE_DIR);
    dir.push(STORE_FILE);
    Ok(dir)
}

/// An absolute folder path as a store key: `/`-separated, without a trailing slash.
fn normalize_root(raw: &str) -> Option<String> {
    let mut key = raw.trim().replace('\\', "/");
    while key.len() > 1 && key.ends_with('/') {
        key.pop();
    }
    (!key.is_empty()).then_some(key)
}

/// Every line of a draft that is a pattern: blanks and `#` comments cannot live in the
/// JSON store, everything else is kept as written (invalid globs included — the
/// editor reports them and the matcher never applies them).
fn parse_rule_lines(text: &str) -> Vec<String> {
    text.lines()
        .map(|line| line.trim_end_matches('\r').trim_end().to_string())
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        .collect()
}

/// One list per line — the editor's textarea form of a store list.
fn lines_of(list: &[String]) -> String {
    list.join("\n")
}

/// Merge one folder's draft into the store: an empty list removes the key, otherwise it
/// replaces the key's patterns. A key already present under another spelling (Windows
/// paths are case-insensitive) keeps its stored spelling.
fn apply_folder(doc: &mut StoreDocument, root_key: &str, patterns: Vec<String>) {
    let key_lc = root_key.to_lowercase();
    let existing = doc.folders.keys().find(|k| k.to_lowercase() == key_lc).cloned();
    match existing {
        Some(key) => {
            if patterns.is_empty() {
                doc.folders.remove(&key);
            } else {
                doc.folders.insert(key, patterns);
            }
        }
        None => {
            if !patterns.is_empty() {
                doc.folders.insert(root_key.to_string(), patterns);
            }
        }
    }
}

/// The rules of one folder key, as the editor shows them (`""` when the key is absent).
fn folder_lines(doc: &StoreDocument, root_key: &str) -> String {
    let key_lc = root_key.to_lowercase();
    doc.folders.iter().find(|(k, _)| k.to_lowercase() == key_lc).map(|(_, v)| lines_of(v)).unwrap_or_default()
}

/// Read the store at `path`. `Ok(None)` = the file does not exist yet (normal). A file
/// that cannot be parsed is an `InvalidData` error the editor reports as `invalid`.
fn load_store_at(path: &Path) -> io::Result<Option<StoreDocument>> {
    let Some(text) = read_text_file(path)? else {
        return Ok(None);
    };
    serde_json::from_str(&text)
        .map(Some)
        .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, format!("not a valid rules store: {e}")))
}

/// Write the store through the app's safe-write flow (same as the settings): a sibling
/// temp file is written and flushed to disk, then renamed over the target.
fn write_store_at(path: &Path, doc: &StoreDocument) -> io::Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let mut contents =
        serde_json::to_string_pretty(doc).map_err(|e| io::Error::new(io::ErrorKind::Other, e))?;
    contents.push('\n');
    write_rules_file(path, &contents)
}

/// Change stamp of a file: `missing`, or its last-write time and size.
fn stamp_of(path: &Path) -> io::Result<String> {
    let md = match fs::symlink_metadata(path) {
        Ok(md) => md,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(STAMP_MISSING.to_string()),
        Err(e) => return Err(e),
    };
    let modified = md
        .modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    Ok(format!("{modified}:{}", md.len()))
}

/// Write a file through the app's safe-write flow.
fn write_rules_file(path: &Path, contents: &str) -> io::Result<()> {
    let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("rules");
    let temp = path.with_file_name(format!("{name}.filesup-tmp"));
    let written = (|| -> io::Result<()> {
        let mut file = fs::File::create(&temp)?;
        file.write_all(contents.as_bytes())?;
        file.sync_all()?;
        drop(file);
        fs::rename(&temp, path)
    })();
    if written.is_err() {
        let _ = fs::remove_file(&temp);
    }
    written
}

// ====================================================================
// Commands (CoreBridge: services/search.service.ts)
// ====================================================================

/// One rules file as it is on disk — here only `.ignore` (the store is `IgnoreStoreView`).
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct IgnoreFileView {
    /// "missing" (normal: Save creates it) | "ok" | "unreadable" | "invalid".
    pub status: &'static str,
    /// The file text when `ok`; empty otherwise.
    pub content: String,
    /// Stamp Save must hand back (external-edit guard): "missing" or "<write time>:<size>".
    pub stamp: String,
    /// Lines the matcher cannot compile. They stay in the file and never match.
    pub invalid_patterns: Vec<String>,
    /// Why the file is `unreadable` or `invalid`.
    pub error: Option<String>,
}

/// The store as the editor loads it, plus the root's `.ignore`.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct IgnoreStoreView {
    /// The store file: "missing" (normal: Save creates it) | "ok" | "unreadable" | "invalid".
    pub status: &'static str,
    /// Stamp Save must hand back (external-edit guard): "missing" or "<write time>:<size>".
    pub stamp: String,
    /// Where the store lives on disk (shown by the editor).
    pub store_path: String,
    /// The global rules, one pattern per line.
    pub global: String,
    /// The rules of `root` itself, one pattern per line (empty when none).
    pub folder: String,
    /// Store lines the matcher cannot compile. They stay in the store and never match.
    pub invalid_patterns: Vec<String>,
    /// Why the store is `unreadable` or `invalid`.
    pub error: Option<String>,
    /// The root's `.ignore` as a separate source.
    pub ignore: IgnoreFileView,
}

/// One item the editor asks about: a path relative to the search folder, `/`-separated.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IgnoreItem {
    pub path: String,
    pub is_dir: bool,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct IgnoreExplain {
    /// The item, or a folder above it, is excluded.
    pub ignored: bool,
    /// Deciding line as written, when a rule matches.
    pub rule: Option<String>,
    /// List the deciding line comes from: "folder" | "global" | ".ignore".
    pub source: Option<&'static str>,
    /// Folder above the item whose exclusion covers it, when that is what excludes it.
    pub via: Option<String>,
}

/// Rule texts to match against (an unsaved draft is fine).
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IgnoreRuleTexts {
    pub global: Option<String>,
    pub folder: Option<String>,
    pub ignore: Option<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct IgnoreWriteOutcome {
    /// "saved", or "conflict" when the file changed on disk since it was loaded.
    pub status: &'static str,
    /// Stamp of the file after the write.
    pub stamp: String,
    pub message: Option<String>,
}

/// Read the store (plus the root's `.ignore`) for the editor. A missing store is
/// reported as such, not as an error.
#[tauri::command]
pub async fn search_ignore_read(root: String, op_id: Option<String>) -> Result<IgnoreStoreView, String> {
    let request_id = op_id.unwrap_or_else(|| uuid::Uuid::new_v4().to_string());
    let handle = crate::cancel::register_op(&request_id);
    let result = if crate::cancel::is_canceled(&handle) {
        Err(crate::cancel::E_CANCELED.to_string())
    } else {
        store_view(Path::new(&root))
    };
    crate::cancel::cleanup_op(&request_id);
    result
}

fn store_view(root: &Path) -> Result<IgnoreStoreView, String> {
    if !root.is_dir() {
        return Err(format!("Search folder is not a folder: {}", root.display()));
    }
    let ignore = read_ignore_file(root);
    let (status, stamp, global, folder, invalid_patterns, error, shown_path) = match store_path() {
        Err(e) => ("unreadable", String::new(), String::new(), String::new(), Vec::new(), Some(e.to_string()), String::new()),
        Ok(path) => {
            let shown = path.to_string_lossy().into_owned();
            let stamp = stamp_of(&path).map_err(|e| format!("{STORE_FILE}: cannot check the file on disk: {e}"))?;
            match load_store_at(&path) {
                Ok(Some(doc)) => {
                    let folder = normalize_root(&root.to_string_lossy()).map(|k| folder_lines(&doc, &k)).unwrap_or_default();
                    let mut invalid = Vec::new();
                    for list in [&doc.global.join("\n"), &folder] {
                        if let Ok(rules) = compile_rules(list) {
                            invalid.extend(rules.invalid);
                        }
                    }
                    ("ok", stamp, lines_of(&doc.global), folder, invalid, None, shown)
                }
                Ok(None) => ("missing", stamp, String::new(), String::new(), Vec::new(), None, shown),
                Err(e) if e.kind() == io::ErrorKind::InvalidData => {
                    ("invalid", stamp, String::new(), String::new(), Vec::new(), Some(e.to_string()), shown)
                }
                Err(e) => ("unreadable", stamp, String::new(), String::new(), Vec::new(), Some(e.to_string()), shown),
            }
        }
    };
    Ok(IgnoreStoreView {
        status,
        stamp,
        store_path: shown_path,
        global,
        folder,
        invalid_patterns,
        error,
        ignore,
    })
}

/// The root's `.ignore` for the editor. A missing file is reported as such, not as an error.
fn read_ignore_file(root: &Path) -> IgnoreFileView {
    let path = root.join(IGNORE_FILE);
    let text = match read_text_file(&path) {
        Ok(None) => {
            return IgnoreFileView {
                status: "missing",
                content: String::new(),
                stamp: STAMP_MISSING.to_string(),
                invalid_patterns: Vec::new(),
                error: None,
            }
        }
        Ok(Some(text)) => text,
        Err(e) => {
            let (status, why) = if e.kind() == io::ErrorKind::InvalidData {
                ("invalid", "Not a rules file")
            } else {
                ("unreadable", "Cannot be read")
            };
            return IgnoreFileView {
                status,
                content: String::new(),
                stamp: stamp_of(&path).unwrap_or_default(),
                invalid_patterns: Vec::new(),
                error: Some(format!("{why}: {e}")),
            };
        }
    };
    let (status, invalid_patterns, error) = match compile_rules(&text) {
        Ok(rules) => ("ok", rules.invalid, None),
        Err(e) => ("invalid", Vec::new(), Some(e)),
    };
    let stamp = stamp_of(&path)
        .map_err(|e| format!("{IGNORE_FILE}: cannot check the file on disk: {e}"))
        .unwrap_or_default();
    IgnoreFileView { status, content: text, stamp, invalid_patterns, error }
}

/// Save the store: the editor's global rules and the search folder's own rules. The
/// draft only replaces what the editor loaded: `expected_stamp` is the stamp the read
/// returned, so an external edit is a conflict and leaves the store untouched.
#[tauri::command]
pub async fn search_ignore_write(
    root: String,
    global: String,
    folder: String,
    expected_stamp: String,
    op_id: Option<String>,
) -> Result<IgnoreWriteOutcome, String> {
    let request_id = op_id.unwrap_or_else(|| uuid::Uuid::new_v4().to_string());
    let handle = crate::cancel::register_op(&request_id);
    let result = if crate::cancel::is_canceled(&handle) {
        Err(crate::cancel::E_CANCELED.to_string())
    } else {
        write_store(&root, &global, &folder, &expected_stamp)
    };
    crate::cancel::cleanup_op(&request_id);
    result
}

fn write_store(root: &str, global: &str, folder: &str, expected_stamp: &str) -> Result<IgnoreWriteOutcome, String> {
    let path = store_path().map_err(|e| format!("{STORE_FILE}: {e}"))?;
    write_store_at_path(&path, root, global, folder, expected_stamp)
}

/// The store write against an explicit path (the command resolves the real one; tests
/// hand a tempdir's). A store that cannot be parsed starts over: its rules were never
/// applied anyway.
fn write_store_at_path(
    path: &Path,
    root: &str,
    global: &str,
    folder: &str,
    expected_stamp: &str,
) -> Result<IgnoreWriteOutcome, String> {
    // External-edit guard: replace only what the editor loaded.
    let current = stamp_of(path).map_err(|e| format!("{STORE_FILE}: cannot check the file on disk: {e}"))?;
    if current != expected_stamp {
        let message = if expected_stamp == STAMP_MISSING {
            format!("{STORE_FILE} was created by another program since it was opened.")
        } else if current == STAMP_MISSING {
            format!("{STORE_FILE} was deleted by another program since it was loaded.")
        } else {
            format!("{STORE_FILE} was changed by another program since it was loaded.")
        };
        return Ok(IgnoreWriteOutcome { status: "conflict", stamp: current, message: Some(message) });
    }
    let root_key = normalize_root(root).ok_or_else(|| "Search folder is empty".to_string())?;
    let mut doc = load_store_at(path).ok().flatten().unwrap_or_default();
    doc.global = parse_rule_lines(global);
    apply_folder(&mut doc, &root_key, parse_rule_lines(folder));
    write_store_at(path, &doc).map_err(|e| format!("{STORE_FILE} could not be saved: {e}"))?;
    let stamp = stamp_of(path).map_err(|e| format!("{STORE_FILE}: cannot check the saved file: {e}"))?;
    Ok(IgnoreWriteOutcome { status: "saved", stamp, message: None })
}

/// Save the root's `.ignore` — the only rules file the editor may write besides the
/// store. Same stamp guard as the store.
#[tauri::command]
pub async fn search_ignore_file_write(
    root: String,
    file: String,
    contents: String,
    expected_stamp: String,
    op_id: Option<String>,
) -> Result<IgnoreWriteOutcome, String> {
    let request_id = op_id.unwrap_or_else(|| uuid::Uuid::new_v4().to_string());
    let handle = crate::cancel::register_op(&request_id);
    let result = if crate::cancel::is_canceled(&handle) {
        Err(crate::cancel::E_CANCELED.to_string())
    } else {
        write_ignore_file(Path::new(&root), &file, &contents, &expected_stamp)
    };
    crate::cancel::cleanup_op(&request_id);
    result
}

fn write_ignore_file(root: &Path, file: &str, contents: &str, expected_stamp: &str) -> Result<IgnoreWriteOutcome, String> {
    if file != IGNORE_FILE {
        return Err(format!("Unsupported rules file: {file}"));
    }
    if !root.is_dir() {
        return Err(format!("Search folder is not a folder: {}", root.display()));
    }
    let path = root.join(file);
    // External-edit guard: replace only what the editor loaded.
    let current = stamp_of(&path).map_err(|e| format!("{file}: cannot check the file on disk: {e}"))?;
    if current != expected_stamp {
        let message = if expected_stamp == STAMP_MISSING {
            format!("{file} was created by another program since it was opened.")
        } else if current == STAMP_MISSING {
            format!("{file} was deleted by another program since it was loaded.")
        } else {
            format!("{file} was changed by another program since it was loaded.")
        };
        return Ok(IgnoreWriteOutcome { status: "conflict", stamp: current, message: Some(message) });
    }
    // Keep the line breaks the file already uses; a new file is written with LF.
    let contents = match fs::read_to_string(&path) {
        Ok(existing) if existing.contains("\r\n") => contents.replace("\r\n", "\n").replace('\n', "\r\n"),
        _ => contents.replace("\r\n", "\n"),
    };
    write_rules_file(&path, &contents).map_err(|e| format!("{file} could not be saved: {e}"))?;
    let stamp = stamp_of(&path).map_err(|e| format!("{file}: cannot check the saved file: {e}"))?;
    Ok(IgnoreWriteOutcome { status: "saved", stamp, message: None })
}

/// How rule texts (an unsaved draft is fine) treat items: the same matcher and the same
/// folder-traversal rule the walker applies.
#[tauri::command]
pub async fn search_ignore_explain(rules: IgnoreRuleTexts, items: Vec<IgnoreItem>) -> Vec<IgnoreExplain> {
    let compiled = IgnoreRules::from_texts(rules.global.as_deref(), rules.folder.as_deref(), rules.ignore.as_deref());
    items.iter().map(|item| compiled.explain(&item.path, item.is_dir)).collect()
}

// ====================================================================
// Tests
// ====================================================================

#[cfg(test)]
mod tests {
    use super::*;

    fn rules(global: &str, ignore: &str) -> IgnoreRules {
        IgnoreRules::from_texts(Some(global), None, Some(ignore))
    }

    #[test]
    fn comments_blank_lines_and_case() {
        let r = rules("# comment\n\n   \n*.LOG\n", "");
        // Case-insensitive, like the other search filters.
        assert!(r.is_ignored("debug.log", "debug.log", false));
        assert!(r.is_ignored("DEBUG.LOG", "DEBUG.LOG", false));
        assert!(!r.is_ignored("a.txt", "a.txt", false));
    }

    #[test]
    fn name_rules_match_at_any_depth() {
        let r = rules("node_modules\n", "");
        assert!(r.is_ignored("node_modules", "node_modules", true));
        assert!(r.is_ignored("packages/app/node_modules", "node_modules", true));
        assert!(!r.is_ignored("node_modules_backup", "node_modules_backup", true));
    }

    #[test]
    fn path_rules_are_anchored_to_the_rules_anchor() {
        let r = rules("/dist/\n/logs/debug.log\n", "");
        assert!(r.is_ignored("dist", "dist", true));
        // A folder rule never decides a file, and the root dist only.
        assert!(!r.is_ignored("src/dist", "dist", true));
        assert!(!r.is_ignored("distribution", "distribution", true));
        assert!(r.is_ignored("logs/debug.log", "debug.log", false));
        assert!(!r.is_ignored("debug.log", "debug.log", false));
    }

    #[test]
    fn negations_and_the_folder_they_cannot_reach() {
        let r = rules("*.log\n!debug.log\n", "");
        assert!(r.is_ignored("trace.log", "trace.log", false));
        assert!(!r.is_ignored("debug.log", "debug.log", false));

        // `build` excludes the FOLDER, so the walk never reaches build/keep.txt.
        let r = rules("build\n!build/keep.txt\n", "");
        assert!(!r.is_ignored("build/keep.txt", "keep.txt", false));
        let explained = r.explain("build/keep.txt", false);
        assert!(explained.ignored);
        assert_eq!(explained.via.as_deref(), Some("build"));
        assert_eq!(explained.rule.as_deref(), Some("build"));
    }

    #[test]
    fn a_folder_contents_rule_leaves_the_folder_itself() {
        let r = rules("/build/**\n", "");
        assert!(!r.is_ignored("build", "build", true));
        assert!(r.is_ignored("build/out.txt", "out.txt", false));
        assert_eq!(r.explain("build/out.txt", false).rule.as_deref(), Some("/build/**"));
    }

    #[test]
    fn store_rules_win_over_ignore() {
        // A matching store line decides, even when .ignore says the opposite.
        let r = rules("!keep.log\n", "*.log\n");
        assert!(!r.is_ignored("keep.log", "keep.log", false));
        assert!(r.is_ignored("other.log", "other.log", false));
        let r = rules("*.log\n", "!debug.log\n");
        assert!(r.is_ignored("debug.log", "debug.log", false));
    }

    #[test]
    fn escaped_and_literal_characters() {
        let r = rules("\\*.txt\na?b\n\\#notes\na{b}\n", "");
        assert!(r.is_ignored("*.txt", "*.txt", false));
        assert!(!r.is_ignored("ab.txt", "ab.txt", false));
        assert!(r.is_ignored("axb", "axb", false));
        assert!(r.is_ignored("#notes", "#notes", false));
        assert!(r.is_ignored("a{b}", "a{b}", false));
        assert!(!r.is_ignored("ab", "ab", false));
    }

    #[test]
    fn invalid_lines_are_reported_not_fatal() {
        let compiled = compile_rules("***\n*.log\n").unwrap();
        assert_eq!(compiled.invalid, vec!["***".to_string()]);
        assert!(IgnoreRules::from_texts(Some("***\n*.log\n"), None, None).is_ignored("a.log", "a.log", false));
    }

    #[test]
    fn picker_rules_cover_a_whole_folder_or_one_exact_file() {
        let r = rules("/dist/\n/logs/debug.log\n", "");
        assert!(r.explain("dist/a/b.txt", false).ignored);
        assert!(!r.explain("logs/other.log", false).ignored);
        assert_eq!(r.explain("logs/debug.log", false).source, Some(ORIGIN_GLOBAL));
    }

    #[test]
    fn folder_rules_apply_to_their_own_subtree_only() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("proj");
        fs::create_dir_all(root.join("src")).unwrap();
        let mut doc = StoreDocument::default();
        apply_folder(&mut doc, &normalize_root(&root.to_string_lossy()).unwrap(), vec!["/dist/".into(), "*.log".into()]);
        let r = IgnoreRules::for_search(&root, &doc, None);
        // `/dist/` anchors at proj, not at proj/src.
        assert!(r.is_ignored("dist", "dist", true));
        assert!(!r.is_ignored("src/dist", "dist", true));
        // The name rule applies everywhere in the search.
        assert!(r.is_ignored("src/a.log", "a.log", false));
        // The key folder itself is outside its own rules' reach.
        assert!(!r.is_ignored("src", "src", true));
        let explained = r.explain("src/a.log", false);
        assert_eq!(explained.source, Some(ORIGIN_FOLDER));
    }

    #[test]
    fn rules_of_a_folder_above_the_root_govern_the_whole_search() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("proj").join("sub");
        fs::create_dir_all(&root).unwrap();
        let mut doc = StoreDocument::default();
        apply_folder(&mut doc, &normalize_root(&dir.path().to_string_lossy()).unwrap(), vec!["node_modules/".into(), "/dist/".into()]);
        let r = IgnoreRules::for_search(&root, &doc, None);
        // The name rule of the key above governs the whole search…
        assert!(r.is_ignored("node_modules", "node_modules", true));
        // …while `/dist/` anchors at the temp dir itself: sub/dist is NOT it.
        assert!(!r.is_ignored("dist", "dist", true));
        let explained = r.explain("dep/node_modules/x.txt", false);
        assert!(explained.ignored);
        assert_eq!(explained.source, Some(ORIGIN_FOLDER));
    }

    #[test]
    fn folder_rules_win_over_global_rules() {
        let dir = tempfile::tempdir().unwrap();
        let mut doc = StoreDocument::default();
        doc.global = vec!["*.log".into()];
        apply_folder(&mut doc, &normalize_root(&dir.path().to_string_lossy()).unwrap(), vec!["!debug.log".into()]);
        let r = IgnoreRules::for_search(dir.path(), &doc, None);
        assert!(!r.is_ignored("debug.log", "debug.log", false));
        assert!(r.is_ignored("other.log", "other.log", false));
        // The store still wins when .ignore agrees with the negation: folder rules first.
        let r = IgnoreRules::for_search(dir.path(), &doc, Some("!debug.log\n"));
        assert!(!r.is_ignored("debug.log", "debug.log", false));
    }

    #[test]
    fn keys_unrelated_to_the_root_are_skipped() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("proj");
        fs::create_dir_all(&root).unwrap();
        let mut doc = StoreDocument::default();
        apply_folder(&mut doc, "C:/somewhere/else", vec!["*.log".into()]);
        let r = IgnoreRules::for_search(&root, &doc, None);
        assert!(!r.is_ignored("a.log", "a.log", false));
    }

    #[test]
    fn parse_rule_lines_drops_blanks_and_comments_keeps_the_rest() {
        assert_eq!(
            parse_rule_lines("# note\n\n/dist/\r\n  \n*.log  \n"),
            vec!["/dist/".to_string(), "*.log".to_string()]
        );
    }

    #[test]
    fn apply_folder_replaces_removes_and_keeps_the_stored_spelling() {
        let mut doc = StoreDocument::default();
        apply_folder(&mut doc, "D:/Projects", vec!["/dist/".into()]);
        apply_folder(&mut doc, "d:/projects", vec!["*.tmp".into()]);
        assert_eq!(doc.folders.get("D:/Projects").map(|v| v.as_slice()), Some(&["*.tmp".to_string()][..]));
        apply_folder(&mut doc, "D:/PROJECTS/", vec![]);
        assert!(doc.folders.is_empty());
        // An empty list never creates a key.
        apply_folder(&mut doc, "D:/Other", vec![]);
        assert!(doc.folders.is_empty());
    }

    #[test]
    fn store_round_trip_reports_missing_ok_and_invalid_distinctly() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(STORE_FILE);

        assert!(matches!(load_store_at(&path), Ok(None)));

        let mut want = StoreDocument::default();
        want.global = vec!["node_modules/".into(), ".git/".into()];
        apply_folder(&mut want, "D:/Projects/FilesUp", vec!["/dist/".into(), "*.log".into()]);
        write_store_at(&path, &want).unwrap();
        let doc = load_store_at(&path).ok().flatten().unwrap();
        assert_eq!(doc.global, want.global);
        assert_eq!(
            doc.folders.get("D:/Projects/FilesUp").map(|v| v.as_slice()),
            Some(&["/dist/".to_string(), "*.log".to_string()][..])
        );

        fs::write(&path, "{ not json").unwrap();
        assert_eq!(load_store_at(&path).unwrap_err().kind(), io::ErrorKind::InvalidData);

        // A folder in place of the store is not a rules store.
        let as_dir = dir.path().join("as-dir.json");
        fs::create_dir(&as_dir).unwrap();
        assert_eq!(load_store_at(&as_dir).unwrap_err().kind(), io::ErrorKind::InvalidData);
    }

    #[test]
    fn ignore_file_reports_missing_ok_and_invalid_distinctly() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let view = read_ignore_file(root);
        assert_eq!(view.status, "missing");
        assert_eq!(view.stamp, "missing");

        fs::write(root.join(IGNORE_FILE), "*.log\n***\n").unwrap();
        let view = read_ignore_file(root);
        assert_eq!(view.status, "ok");
        assert_eq!(view.content, "*.log\n***\n");
        assert_eq!(view.invalid_patterns, vec!["***".to_string()]);

        // A folder in place of the file is not a rules file.
        fs::create_dir(root.join(IGNORE_FILE)).unwrap();
        let view = read_ignore_file(root);
        assert_eq!(view.status, "invalid");
        assert!(view.error.is_some());
    }

    #[test]
    fn store_write_creates_then_refuses_a_stale_replace() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(STORE_FILE);
        let root = "D:/Search/Here";

        // Missing is normal, and Save creates the store.
        let saved = write_store_at_path(&path, root, "/dist/\n", "*.log\n", "missing").unwrap();
        assert_eq!(saved.status, "saved");
        let doc = load_store_at(&path).ok().flatten().unwrap();
        assert_eq!(doc.global, vec!["/dist/".to_string()]);
        assert_eq!(doc.folders.get(root).map(|v| v.as_slice()), Some(&["*.log".to_string()][..]));

        // An external edit in the meantime: the stale draft is refused, the store untouched.
        let mut external = StoreDocument::default();
        external.global = vec!["/other/".into()];
        write_store_at(&path, &external).unwrap();
        let outcome = write_store_at_path(&path, root, "/logs/\n", "", &saved.stamp).unwrap();
        assert_eq!(outcome.status, "conflict");
        let doc = load_store_at(&path).ok().flatten().unwrap();
        assert_eq!(doc.global, vec!["/other/".to_string()]);

        // With the stamp as it is now the replace goes through; an empty folder list
        // removes the key, and a corrupt store is started over.
        let stamp = stamp_of(&path).unwrap();
        let saved = write_store_at_path(&path, root, "/logs/\n", "", &stamp).unwrap();
        assert_eq!(saved.status, "saved");
        let doc = load_store_at(&path).ok().flatten().unwrap();
        assert!(doc.folders.is_empty());

        fs::write(&path, "garbage").unwrap();
        let stamp = stamp_of(&path).unwrap();
        write_store_at_path(&path, root, "", "/a/\n", &stamp).unwrap();
        let doc = load_store_at(&path).ok().flatten().unwrap();
        assert!(doc.global.is_empty());
        assert_eq!(doc.folders.get(root).map(|v| v.as_slice()), Some(&["/a/".to_string()][..]));
    }

    #[test]
    fn ignore_write_creates_then_refuses_a_stale_replace() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();

        // Missing is normal, and Save creates the file.
        let saved = write_ignore_file(root, IGNORE_FILE, "/dist/\n", "missing").unwrap();
        assert_eq!(saved.status, "saved");
        assert_eq!(fs::read_to_string(root.join(IGNORE_FILE)).unwrap(), "/dist/\n");

        // An external edit in the meantime: the stale draft is refused, the file untouched.
        fs::write(root.join(IGNORE_FILE), "/other/\n").unwrap();
        let outcome = write_ignore_file(root, IGNORE_FILE, "/logs/\n", &saved.stamp).unwrap();
        assert_eq!(outcome.status, "conflict");
        assert_eq!(fs::read_to_string(root.join(IGNORE_FILE)).unwrap(), "/other/\n");

        // With the stamp as it is now the replace goes through and keeps the file's CRLF.
        let stamp = stamp_of(&root.join(IGNORE_FILE)).unwrap();
        let saved = write_ignore_file(root, IGNORE_FILE, "/dist/\n/logs/\n", &stamp).unwrap();
        assert_eq!(saved.status, "saved");
        assert_eq!(fs::read_to_string(root.join(IGNORE_FILE)).unwrap(), "/dist/\n/logs/\n");

        let crlf = root.join(IGNORE_FILE);
        fs::write(&crlf, "/a/\r\n/b/\r\n").unwrap();
        let stamp = stamp_of(&crlf).unwrap();
        write_ignore_file(root, IGNORE_FILE, "/a/\r\n/b/\n/c/\n", &stamp).unwrap();
        assert_eq!(fs::read_to_string(&crlf).unwrap(), "/a/\r\n/b/\r\n/c/\r\n");
    }

    #[test]
    fn only_the_supported_targets_are_reachable() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        fs::write(root.join("notes.txt"), "keep\n").unwrap();
        assert!(write_ignore_file(root, ".search-ignore", "/a/\n", "missing").is_err());
        assert!(write_ignore_file(root, ".gitignore", "/a/\n", "missing").is_err());
        // A missing search folder is refused, never created.
        assert!(write_ignore_file(&root.join("nope"), IGNORE_FILE, "/a/\n", "missing").is_err());
        assert!(store_view(&root.join("nope")).is_err());
        assert!(!root.join("nope").exists());
        assert_eq!(fs::read_to_string(root.join("notes.txt")).unwrap(), "keep\n");
    }
}
