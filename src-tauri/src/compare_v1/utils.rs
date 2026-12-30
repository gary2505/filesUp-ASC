// filepath: src-tauri/src/compare_v1/utils.rs
//! PURPOSE: File loading helpers for the file compare engine: decode, split into lines, line keys.
//! CRITICAL: A file that cannot be loaded completely is reported (`DiffError`), never
//! compared as if a part of it were the whole.

use std::fs;
use std::time::UNIX_EPOCH;

use super::types::{DiffError, DiffOptions, Whitespace};

/// Line cap per file.
pub const MAX_LINES: usize = 100_000;
/// Lines longer than this get whole-line highlighting instead of a word diff.
pub const MAX_INLINE_LINE_CHARS: usize = 2_000;
/// First bytes scanned for a NUL byte (binary detection).
const BINARY_SNIFF: usize = 8 * 1024;

/// Decode UTF-8 or BOM-marked UTF-16, retaining the BOM in the encoding metadata.
pub fn decode(bytes: &[u8], side: &str) -> Result<(String, &'static str), DiffError> {
    if bytes.starts_with(&[0xFF, 0xFE]) {
        return decode_utf16(&bytes[2..], true)
            .map(|text| (text, "utf-16le"))
            .ok_or_else(|| DiffError::new("unsupported_encoding", side, "invalid UTF-16"));
    }
    if bytes.starts_with(&[0xFE, 0xFF]) {
        return decode_utf16(&bytes[2..], false)
            .map(|text| (text, "utf-16be"))
            .ok_or_else(|| DiffError::new("unsupported_encoding", side, "invalid UTF-16"));
    }
    if bytes[..bytes.len().min(BINARY_SNIFF)].contains(&0) {
        return Err(DiffError::new("binary", side, "NUL byte in the first 8 KB"));
    }
    let (bytes, encoding) = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF])
        .map_or((bytes, "utf-8"), |bytes| (bytes, "utf-8-bom"));
    match String::from_utf8(bytes.to_vec()) {
        Ok(text) => Ok((text, encoding)),
        Err(_) => Err(DiffError::new(
            "unsupported_encoding",
            side,
            "not UTF-8 and no UTF-16 byte-order mark",
        )),
    }
}

fn decode_utf16(bytes: &[u8], little_endian: bool) -> Option<String> {
    if bytes.len() % 2 != 0 {
        return None;
    }
    let units: Vec<u16> = bytes
        .chunks_exact(2)
        .map(|pair| {
            if little_endian {
                u16::from_le_bytes([pair[0], pair[1]])
            } else {
                u16::from_be_bytes([pair[0], pair[1]])
            }
        })
        .collect();
    String::from_utf16(&units).ok()
}

/// Lines of `text`, split on `\n` only: a `\r` stays at the end of its line. A text
/// ending in `\n` has no extra empty last line; an empty text is one empty line.
/// The UI splits the same way (`splitLines` in src/lib/compare-v1/utils.ts).
pub fn split_lines(text: &str) -> Vec<&str> {
    let mut lines: Vec<&str> = text.split('\n').collect();
    if text.ends_with('\n') {
        lines.pop();
    }
    lines
}

/// The line without the line ending's CR.
pub fn strip_eol(line: &str) -> &str {
    line.strip_suffix('\r').unwrap_or(line)
}

/// The text a line is compared as. Only the comparison sees it; the file is shown as it is.
pub fn line_key(line: &str, opts: &DiffOptions) -> String {
    let line = if opts.ignore_line_endings { strip_eol(line) } else { line };
    let key = match opts.ignore_whitespace {
        Whitespace::None => line.to_owned(),
        Whitespace::Trim => line.trim().to_owned(),
        Whitespace::All => line.chars().filter(|c| !c.is_whitespace()).collect(),
    };
    if opts.ignore_case { key.to_lowercase() } else { key }
}

/// The line ending the text uses: "\r\n" when any line ends with a CR, else "\n".
pub fn line_ending(lines: &[&str]) -> &'static str {
    if lines.iter().any(|line| line.ends_with('\r')) {
        "\r\n"
    } else {
        "\n"
    }
}

/// mtime and size of a file, for noticing that it changed on disk since it was read.
pub fn file_stamp(path: &str) -> Option<String> {
    Some(metadata_stamp(&fs::metadata(path).ok()?))
}

pub fn metadata_stamp(meta: &fs::Metadata) -> String {
    let modified = meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    format!("{modified}:{}", meta.len())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn split_lines_matches_the_ui_rule() {
        assert_eq!(split_lines(""), vec![""]);
        assert_eq!(split_lines("\n"), vec![""]);
        assert_eq!(split_lines("a\n"), vec!["a"]);
        assert_eq!(split_lines("a\n\nb"), vec!["a", "", "b"]);
        assert_eq!(split_lines("a\r\nb\r\n"), vec!["a\r", "b\r"]);
    }

    #[test]
    fn decodes_utf8_utf16_and_reports_the_rest() {
        assert_eq!(decode("héllo".as_bytes(), "left").unwrap(), ("héllo".to_string(), "utf-8"));

        let utf16le: Vec<u8> = "héllo\n".encode_utf16().flat_map(u16::to_le_bytes).collect();
        let mut bytes = vec![0xFF, 0xFE];
        bytes.extend(utf16le);
        assert_eq!(decode(&bytes, "left").unwrap().0, "héllo\n");

        let utf16be: Vec<u8> = "ab".encode_utf16().flat_map(u16::to_be_bytes).collect();
        let mut bytes = vec![0xFE, 0xFF];
        bytes.extend(utf16be);
        assert_eq!(decode(&bytes, "right").unwrap().1, "utf-16be");

        assert_eq!(decode(&[0x61, 0x00, 0x62], "left").unwrap_err().code, "binary");
        assert_eq!(decode(&[0xFF, 0xFE, 0x00], "left").unwrap_err().code, "unsupported_encoding");
        assert_eq!(decode(&[0x46, 0xFC, 0x72], "left").unwrap_err().code, "unsupported_encoding");
    }

    #[test]
    fn line_key_applies_each_filter() {
        let exact = DiffOptions {
            ignore_line_endings: false,
            ..DiffOptions::default()
        };
        assert_eq!(line_key("a\r", &exact), "a\r");
        assert_eq!(line_key("a\r", &DiffOptions::default()), "a");

        let trim = DiffOptions {
            ignore_whitespace: Whitespace::Trim,
            ..DiffOptions::default()
        };
        assert_eq!(line_key("  a b \t", &trim), "a b");

        let all = DiffOptions {
            ignore_whitespace: Whitespace::All,
            ..DiffOptions::default()
        };
        assert_eq!(line_key(" a  b ", &all), "ab");

        let case = DiffOptions {
            ignore_case: true,
            ..DiffOptions::default()
        };
        assert_eq!(line_key("Ab Ä", &case), "ab ä");
    }

    #[test]
    fn line_ending_follows_the_cr() {
        assert_eq!(line_ending(&["a\r", "b\r"]), "\r\n");
        assert_eq!(line_ending(&["a", "b"]), "\n");
        assert_eq!(line_ending(&[""]), "\n");
    }
}
