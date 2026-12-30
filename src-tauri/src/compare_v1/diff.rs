// filepath: src-tauri/src/compare_v1/diff.rs
//! PURPOSE: Line and word diff of two texts for the file compare engine.
//! CRITICAL:
//! 1) Line numbers are 0-based and half-open and count lines exactly as `split_lines` does.
//! 2) Filters apply to the comparison only (`line_key`); positions always point into the
//!    original text.
//! 3) Cancellation is checked between operations; one word diff is bounded by a timeout.

use std::time::Duration;

use similar::{Algorithm, ChangeTag, DiffTag, TextDiff};

use super::types::{ColRange, DiffError, DiffOptions, DiffStats, Hunk, InlineChange, Whitespace};
use super::utils::{line_key, split_lines, strip_eol, MAX_INLINE_LINE_CHARS};
use crate::cancel::{is_canceled, OpHandle};

/// Wall-clock budget for the line diff; past it `similar` returns a cruder alignment.
const LINE_BUDGET: Duration = Duration::from_secs(5);
/// Budget for the word diff of one pair of changed lines.
const INLINE_BUDGET: Duration = Duration::from_millis(20);

pub struct Outcome {
    pub hunks: Vec<Hunk>,
    pub stats: DiffStats,
    pub identical: bool,
    pub equal: bool,
}

pub fn diff_texts(
    left: &str,
    right: &str,
    opts: &DiffOptions,
    handle: &OpHandle,
) -> Result<Outcome, DiffError> {
    let l_lines = split_lines(left);
    let r_lines = split_lines(right);

    let (l_keys, l_idx) = sequence(&l_lines, opts);
    let (r_keys, r_idx) = sequence(&r_lines, opts);
    let l_refs: Vec<&str> = l_keys.iter().map(String::as_str).collect();
    let r_refs: Vec<&str> = r_keys.iter().map(String::as_str).collect();

    // Index in the compared sequence → real line number. Ignored empty lines take no
    // part: a difference starts at its first compared line and ends after its last one.
    // An empty `idx` means every line was compared, so the index already is the line number.
    let start_at = |idx: &[usize], i: usize| {
        idx.get(i)
            .copied()
            .unwrap_or_else(|| idx.last().map_or(i, |last| last + 1))
    };
    let end_at = |idx: &[usize], i: usize| {
        if i == 0 || idx.is_empty() {
            i
        } else {
            idx[i.min(idx.len()) - 1] + 1
        }
    };
    let to_l = |i: usize| start_at(&l_idx, i);
    let to_r = |i: usize| start_at(&r_idx, i);
    let end_l = |i: usize| end_at(&l_idx, i);
    let end_r = |i: usize| end_at(&r_idx, i);

    let ops = TextDiff::configure()
        .algorithm(Algorithm::Myers)
        .timeout(LINE_BUDGET)
        .diff_slices(&l_refs, &r_refs);

    let mut hunks: Vec<Hunk> = Vec::new();
    let mut open: Option<Open> = None;

    for op in ops.ops() {
        if is_canceled(handle) {
            return Err(DiffError::canceled());
        }
        match op.tag() {
            DiffTag::Equal => {
                if let Some(h) = open.take() {
                    hunks.push(finish(h, &l_lines, &r_lines));
                }
            }
            DiffTag::Delete | DiffTag::Insert | DiffTag::Replace => {
                let old = op.old_range();
                let new = op.new_range();
                let h = open.get_or_insert_with(|| Open {
                    ls: to_l(old.start),
                    le: to_l(old.start),
                    rs: to_r(new.start),
                    re: to_r(new.start),
                    ..Open::default()
                });
                if op.tag() != DiffTag::Insert {
                    h.ls = h.ls.min(to_l(old.start));
                    h.le = end_l(old.end);
                    h.has_left = true;
                }
                if op.tag() != DiffTag::Delete {
                    h.rs = h.rs.min(to_r(new.start));
                    h.re = end_r(new.end);
                    h.has_right = true;
                }
            }
        }
    }
    if let Some(h) = open {
        hunks.push(finish(h, &l_lines, &r_lines));
    }

    let mut stats = DiffStats {
        hunks: hunks.len(),
        ..DiffStats::default()
    };
    for h in &hunks {
        let left_len = h.left_end - h.left_start;
        let right_len = h.right_end - h.right_start;
        let paired = left_len.min(right_len);
        stats.modified += paired;
        stats.removed += left_len - paired;
        stats.added += right_len - paired;
    }

    let equal = hunks.is_empty();
    Ok(Outcome {
        hunks,
        stats,
        identical: left == right,
        equal,
    })
}

/// True when a difference can exist that the options tell the comparison to ignore.
pub fn filters_active(opts: &DiffOptions) -> bool {
    opts.ignore_line_endings
        || opts.ignore_case
        || opts.ignore_empty_lines
        || opts.ignore_whitespace != Whitespace::None
}

/// The lines that take part in the comparison, and for each one its real line number.
fn sequence(lines: &[&str], opts: &DiffOptions) -> (Vec<String>, Vec<usize>) {
    if !opts.ignore_empty_lines {
        return (lines.iter().map(|line| line_key(line, opts)).collect(), Vec::new());
    }
    let mut keys = Vec::new();
    let mut idx = Vec::new();
    for (i, line) in lines.iter().enumerate() {
        let key = line_key(line, opts);
        if key.trim().is_empty() {
            continue;
        }
        keys.push(key);
        idx.push(i);
    }
    (keys, idx)
}

#[derive(Default)]
struct Open {
    ls: usize,
    le: usize,
    rs: usize,
    re: usize,
    has_left: bool,
    has_right: bool,
}

fn finish(h: Open, l_lines: &[&str], r_lines: &[&str]) -> Hunk {
    let kind = if !h.has_left {
        "insert"
    } else if !h.has_right {
        "delete"
    } else {
        "change"
    };

    let mut changes = Vec::new();
    if kind == "change" {
        let paired = (h.le - h.ls).min(h.re - h.rs);
        for k in 0..paired {
            let a = strip_eol(l_lines[h.ls + k]);
            let b = strip_eol(r_lines[h.rs + k]);
            if a == b {
                continue;
            }
            if a.chars().count() > MAX_INLINE_LINE_CHARS || b.chars().count() > MAX_INLINE_LINE_CHARS {
                changes.push(InlineChange {
                    row: k,
                    left: Some(whole(a)),
                    right: Some(whole(b)),
                });
            } else {
                for (left, right) in inline(a, b) {
                    changes.push(InlineChange {
                        row: k,
                        left: Some(left),
                        right: Some(right),
                    });
                }
            }
        }
    }

    Hunk {
        left_start: h.ls,
        left_end: h.le,
        right_start: h.rs,
        right_end: h.re,
        kind: kind.to_string(),
        changes,
    }
}

fn whole(line: &str) -> ColRange {
    ColRange {
        start: 0,
        end: utf16_len(line),
    }
}

/// Word-level differences of two changed lines, as byte ranges converted to UTF-16 columns.
fn inline(a: &str, b: &str) -> Vec<(ColRange, ColRange)> {
    let diff = TextDiff::configure().timeout(INLINE_BUDGET).diff_words(a, b);
    let mut ranges: Vec<(usize, usize, usize, usize)> = Vec::new();
    let mut old_pos = 0;
    let mut new_pos = 0;
    for change in diff.iter_all_changes() {
        let value = change.value();
        match change.tag() {
            ChangeTag::Equal => {
                old_pos += value.len();
                new_pos += value.len();
            }
            ChangeTag::Delete | ChangeTag::Insert => {
                // A change that does not touch the previous range starts a new one.
                let joins = matches!(ranges.last(), Some(r) if r.1 == old_pos && r.3 == new_pos);
                if !joins {
                    ranges.push((old_pos, old_pos, new_pos, new_pos));
                }
                let range = ranges.last_mut().expect("a range was just pushed");
                if change.tag() == ChangeTag::Delete {
                    old_pos += value.len();
                } else {
                    new_pos += value.len();
                }
                range.1 = old_pos;
                range.3 = new_pos;
            }
        }
    }
    ranges
        .into_iter()
        .filter(|(old_start, old_end, new_start, new_end)| old_start < old_end || new_start < new_end)
        .map(|range| trim_common(a, b, range))
        .map(|(old_start, old_end, new_start, new_end)| {
            (cols(a, old_start, old_end), cols(b, new_start, new_end))
        })
        .collect()
}

/// Drops what is equal at both ends of a changed range. The word diff splits at
/// whitespace only, so "2;" against "😀;" is to highlight "2" and "😀", not the ";".
fn trim_common(
    a: &str,
    b: &str,
    (mut old_start, mut old_end, mut new_start, mut new_end): (usize, usize, usize, usize),
) -> (usize, usize, usize, usize) {
    let (old, new) = (&a[old_start..old_end], &b[new_start..new_end]);
    let prefix: usize = old
        .chars()
        .zip(new.chars())
        .take_while(|(x, y)| x == y)
        .map(|(x, _)| x.len_utf8())
        .sum();
    let suffix: usize = old[prefix..]
        .chars()
        .rev()
        .zip(new[prefix..].chars().rev())
        .take_while(|(x, y)| x == y)
        .map(|(x, _)| x.len_utf8())
        .sum();
    old_start += prefix;
    new_start += prefix;
    old_end -= suffix;
    new_end -= suffix;
    (old_start, old_end, new_start, new_end)
}

fn cols(line: &str, start: usize, end: usize) -> ColRange {
    ColRange {
        start: utf16_len(&line[..start]),
        end: utf16_len(&line[..end]),
    }
}

fn utf16_len(text: &str) -> usize {
    text.chars().map(char::len_utf16).sum()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(left: &str, right: &str) -> Outcome {
        let handle = crate::cancel::register_op("test-diff");
        let out = diff_texts(left, right, &DiffOptions::default(), &handle);
        crate::cancel::cleanup_op("test-diff");
        out.expect("diff should not fail")
    }

    fn with(left: &str, right: &str, opts: DiffOptions) -> Outcome {
        let handle = crate::cancel::register_op("test-diff-opts");
        let out = diff_texts(left, right, &opts, &handle);
        crate::cancel::cleanup_op("test-diff-opts");
        out.expect("diff should not fail")
    }

    #[test]
    fn identical_texts_have_no_hunk() {
        let out = run("a\nb\n", "a\nb\n");
        assert!(out.identical);
        assert!(out.equal);
        assert!(out.hunks.is_empty());
        assert_eq!(out.stats.hunks, 0);
    }

    #[test]
    fn empty_texts_compare_equal() {
        let out = run("", "");
        assert!(out.identical);
        assert!(out.hunks.is_empty());
    }

    #[test]
    fn insert_is_reported_on_the_right_only() {
        let out = run("a\nc\n", "a\nb\nc\n");
        assert!(!out.equal);
        assert_eq!(out.hunks.len(), 1);
        assert_eq!(out.hunks[0].kind, "insert");
        assert_eq!((out.hunks[0].left_start, out.hunks[0].left_end), (1, 1));
        assert_eq!((out.hunks[0].right_start, out.hunks[0].right_end), (1, 2));
        assert_eq!(out.stats.added, 1);
    }

    #[test]
    fn delete_is_reported_on_the_left_only() {
        let out = run("a\nb\nc\n", "a\nc\n");
        let h = &out.hunks[0];
        assert_eq!(h.kind, "delete");
        assert_eq!((h.left_start, h.left_end), (1, 2));
        assert_eq!((h.right_start, h.right_end), (1, 1));
        assert_eq!(out.stats.removed, 1);
    }

    #[test]
    fn change_carries_word_ranges_in_utf16_units() {
        // "😀" is one char and two UTF-16 units.
        let out = run("x = 1;\ny = 2;\n", "x = 1;\ny = 😀;\n");
        let h = &out.hunks[0];
        assert_eq!(h.kind, "change");
        assert_eq!((h.left_start, h.left_end), (1, 2));
        assert_eq!(h.changes.len(), 1);
        let change = &h.changes[0];
        assert_eq!(change.row, 0);
        // "y = " is 4 UTF-16 units on both lines.
        assert_eq!(change.left, Some(ColRange { start: 4, end: 5 }));
        assert_eq!(change.right, Some(ColRange { start: 4, end: 6 }));
        assert_eq!(out.stats.modified, 1);
    }

    #[test]
    fn word_diff_shares_what_is_equal_at_both_ends_of_a_word() {
        // "12;" against "134;": only "2" and "34" are highlighted.
        let out = run("sum = 12;\n", "sum = 134;\n");
        let change = &out.hunks[0].changes[0];
        assert_eq!(change.left, Some(ColRange { start: 7, end: 8 }));
        assert_eq!(change.right, Some(ColRange { start: 7, end: 9 }));
    }

    #[test]
    fn a_long_line_gets_whole_line_highlighting() {
        let long = "a".repeat(MAX_INLINE_LINE_CHARS + 1);
        let out = run(&format!("{long}\n"), &format!("{long}b\n"));
        let change = &out.hunks[0].changes[0];
        assert_eq!(change.left, Some(ColRange { start: 0, end: MAX_INLINE_LINE_CHARS + 1 }));
        assert_eq!(change.right, Some(ColRange { start: 0, end: MAX_INLINE_LINE_CHARS + 2 }));
    }

    #[test]
    fn filters_find_differences_the_exact_comparison_misses() {
        let case = DiffOptions {
            ignore_case: true,
            ..DiffOptions::default()
        };
        let out = with("Abc\n", "abc\n", case);
        assert!(!out.identical);
        assert!(out.equal);

        let trim = DiffOptions {
            ignore_whitespace: Whitespace::Trim,
            ..DiffOptions::default()
        };
        assert!(with("a  \n", "a\n", trim).equal);

        let exact = DiffOptions::default();
        assert!(!with("a  \n", "a\n", exact).equal);
    }

    #[test]
    fn line_endings_follow_the_option() {
        let ignoring = with("a\r\nb\r\n", "a\nb\n", DiffOptions::default());
        assert!(ignoring.equal);
        assert!(!ignoring.identical);

        let strict = DiffOptions {
            ignore_line_endings: false,
            ..DiffOptions::default()
        };
        assert_eq!(with("a\r\n", "a\n", strict).hunks.len(), 1);
    }

    #[test]
    fn ignored_empty_lines_keep_real_line_numbers() {
        let opts = DiffOptions {
            ignore_empty_lines: true,
            ..DiffOptions::default()
        };
        // Left line 1 is empty and takes no part: "a" pairs with "a", "b" with "b".
        let out = with("a\n\nb\n", "a\nb\n", opts.clone());
        assert!(out.equal);

        // The changed line is line 2 on the left and line 1 on the right.
        let out = with("a\n\nB\n", "a\nb\n", opts);
        assert_eq!(out.hunks.len(), 1);
        assert_eq!((out.hunks[0].left_start, out.hunks[0].left_end), (2, 3));
        assert_eq!((out.hunks[0].right_start, out.hunks[0].right_end), (1, 2));
    }

    #[test]
    fn ignored_empty_lines_at_the_end_keep_insert_and_delete_in_place() {
        let opts = DiffOptions {
            ignore_empty_lines: true,
            ..DiffOptions::default()
        };
        // The empty line 1 is not compared: "b" comes after it, never before.
        let out = with("a\n\n", "a\n\nb\n", opts.clone());
        assert_eq!(out.hunks[0].kind, "insert");
        assert_eq!((out.hunks[0].left_start, out.hunks[0].left_end), (1, 1));
        assert_eq!((out.hunks[0].right_start, out.hunks[0].right_end), (2, 3));
        let out = with("a\n\nb\n", "a\n\n", opts);
        assert_eq!(out.hunks[0].kind, "delete");
        assert_eq!((out.hunks[0].left_start, out.hunks[0].left_end), (2, 3));
        assert_eq!((out.hunks[0].right_start, out.hunks[0].right_end), (1, 1));
    }

    #[test]
    fn cancel_stops_the_diff() {
        let handle = crate::cancel::register_op("test-diff-cancel");
        crate::cancel::cancel_op("test-diff-cancel");
        let text: String = (0..2000).map(|i| format!("line {i}\n")).collect();
        let out = diff_texts(&text, &format!("{text}x\n"), &DiffOptions::default(), &handle);
        crate::cancel::cleanup_op("test-diff-cancel");
        let err = out.err().expect("a canceled diff is an error");
        assert_eq!(err.code, crate::cancel::E_CANCELED);
    }
}
