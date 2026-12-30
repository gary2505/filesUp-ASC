// filepath: src-tauri/src/compare_v1/types.rs
//! PURPOSE: Wire types for the file compare engine (compare_v1).
//! CRITICAL: Frontend mirrors these in src/lib/compare-v1/types.ts — keep the camelCase
//! names identical on both sides of the Tauri boundary.

use serde::{Deserialize, Serialize};

/// How whitespace counts when two lines are compared.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Whitespace {
    None,
    Trim,
    All,
}

impl Default for Whitespace {
    fn default() -> Self {
        Whitespace::None
    }
}

/// Cap per file in bytes. 2 MB: the same full-load limit the text preview uses.
pub const DEFAULT_MAX_FILE_BYTES: u64 = 2 * 1024 * 1024;

#[derive(Debug, Clone, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct DiffOptions {
    pub ignore_whitespace: Whitespace,
    /// A line's trailing CR is dropped before comparing, so CRLF and LF files match.
    pub ignore_line_endings: bool,
    pub ignore_case: bool,
    /// Empty lines take no part in the comparison.
    pub ignore_empty_lines: bool,
    pub max_file_bytes: u64,
}

impl Default for DiffOptions {
    fn default() -> Self {
        Self {
            ignore_whitespace: Whitespace::None,
            ignore_line_endings: true,
            ignore_case: false,
            ignore_empty_lines: false,
            max_file_bytes: DEFAULT_MAX_FILE_BYTES,
        }
    }
}

/// One side of a comparison: read `path` from disk, or use `text` as it already is in
/// memory (an unsaved draft that must not be re-read from disk).
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SideInput {
    pub path: String,
    pub text: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DiffRequest {
    pub left: SideInput,
    pub right: SideInput,
    pub options: DiffOptions,
}

/// A text as the comparison saw it.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SideText {
    pub path: String,
    pub text: String,
    pub line_count: usize,
    /// "utf-8" | "utf-16le" | "utf-16be"
    pub encoding: String,
    /// The line ending the text uses: "\n" or "\r\n"
    pub line_ending: String,
    pub final_newline: bool,
    pub size: u64,
    /// mtime + size of the file when it was read; "" when the text came from memory.
    pub stamp: String,
}

/// Half-open range of UTF-16 columns inside one line.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct ColRange {
    pub start: usize,
    pub end: usize,
}

/// Word-level detail of one changed hunk: `row` counts from the hunk's first line.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InlineChange {
    pub row: usize,
    pub left: Option<ColRange>,
    pub right: Option<ColRange>,
}

/// A block of changed lines. Line numbers are 0-based and half-open; an empty range
/// marks the position where the other side's lines are missing.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Hunk {
    pub left_start: usize,
    pub left_end: usize,
    pub right_start: usize,
    pub right_end: usize,
    /// "insert" | "delete" | "change"
    pub kind: String,
    pub changes: Vec<InlineChange>,
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DiffStats {
    pub hunks: usize,
    pub added: usize,
    pub removed: usize,
    pub modified: usize,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DiffResult {
    pub left: SideText,
    pub right: SideText,
    pub hunks: Vec<Hunk>,
    pub stats: DiffStats,
    /// The two texts are exactly the same.
    pub identical: bool,
    /// No hunk is left. With a filter on, this can hold for texts that are not identical.
    pub equal: bool,
    pub filters_active: bool,
}

/// Error carried to the UI. `code` is stable and gets its message from i18n:
/// too_large | binary | unsupported_encoding | missing | unreadable | same_file | E_CANCELED | internal
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DiffError {
    pub code: String,
    pub side: Option<String>,
    pub message: String,
}

impl DiffError {
    pub fn new(code: &str, side: &str, message: impl Into<String>) -> Self {
        Self {
            code: code.to_string(),
            side: Some(side.to_string()),
            message: message.into(),
        }
    }

    pub fn canceled() -> Self {
        Self {
            code: crate::cancel::E_CANCELED.to_string(),
            side: None,
            message: "comparison cancelled".to_string(),
        }
    }
}
