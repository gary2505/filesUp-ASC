use super::docx_text::TextMapping;
use super::source_package::{SourcePackage, parse_xml};
use crate::*;

const TEXT: &str = "urn:oasis:names:tc:opendocument:xmlns:text:1.0";
const OFFICE: &str = "urn:oasis:names:tc:opendocument:xmlns:office:1.0";

pub(super) struct SourceParagraph {
    pub text: String,
    pub mapping: Option<TextMapping>,
}

pub(super) fn inspect(
    source: &SourcePackage,
    format: OfficeFormat,
    options: &EngineOptions,
) -> OfficeResult<Vec<SourceParagraph>> {
    if format == OfficeFormat::Docx {
        return super::docx_text::inspect(source, options);
    }
    let bytes = &source.parts[&source.main_part];
    let xml = parse_xml(bytes, options)?;
    let body = xml
        .descendants()
        .find(|n| n.has_tag_name((OFFICE, "text")))
        .ok_or_else(|| OfficeError::invalid("Unsupported document body"))?;
    Ok(body
        .descendants()
        .filter(|n| n.has_tag_name((TEXT, "p")) || n.has_tag_name((TEXT, "h")))
        .filter(|n| {
            // Lists and sections flatten into body paragraphs. Tables, notes and
            // frames own their own content and must not shift body indices.
            n.ancestors()
                .skip(1)
                .take_while(|parent| *parent != body)
                .all(|parent| {
                    parent.tag_name().namespace() == Some(TEXT)
                        && matches!(
                            parent.tag_name().name(),
                            "section" | "list" | "list-item" | "list-header"
                        )
                })
        })
        .map(|paragraph| {
            let mut nodes = Vec::new();
            let mut protected = Vec::new();
            let mut boundaries = Vec::new();
            let mut safe = !source.signed;
            let mut text = String::new();
            for node in paragraph.descendants().skip(1) {
                // Opaque subtrees stay byte-for-byte intact. Only map direct text
                // in the paragraph, spans and links, never field or note contents.
                if node.ancestors().skip(1).take_while(|n| *n != paragraph).any(|n| {
                    n.tag_name().namespace() != Some(TEXT)
                        || !matches!(n.tag_name().name(), "span" | "a")
                }) {
                    continue;
                }
                let value = if node.is_text() {
                    safe &= bytes.get(node.range()).is_some_and(|raw| !raw.contains(&b'<'));
                    node.text().unwrap_or_default().to_owned()
                } else if node.has_tag_name((TEXT, "s")) {
                    let count = node.attribute((TEXT, "c")).unwrap_or("1")
                        .parse::<usize>().unwrap_or(0);
                    if count == 0 || count > options.max_text_bytes.saturating_sub(text.len()) {
                        safe = false;
                        continue;
                    }
                    protected.push(nodes.len());
                    " ".repeat(count)
                } else if node.has_tag_name((TEXT, "tab")) || node.has_tag_name((TEXT, "line-break")) {
                    protected.push(nodes.len());
                    if node.has_tag_name((TEXT, "tab")) { "\t" } else { "\n" }.to_owned()
                } else {
                    if !node.has_tag_name((TEXT, "span")) {
                        boundaries.push(nodes.len());
                    }
                    continue;
                };
                text.push_str(&value);
                nodes.push((node.range(), value));
            }
            if nodes.is_empty() && !paragraph.has_children() {
                let range = paragraph.range();
                if let Some(index) = bytes[range.clone()]
                    .windows(2)
                    .position(|pair| pair == b"</")
                {
                    let at = range.start + index;
                    nodes.push((at..at, String::new()));
                }
            }
            let mapping = (safe && !nodes.is_empty())
                .then(|| TextMapping::odt(nodes, protected, boundaries));
            SourceParagraph { text, mapping }
        })
        .collect())
}

/// Preserve source structure; this only replaces proven text spans.
pub(super) fn replace(
    source: &SourcePackage,
    replacements: &[(std::ops::Range<usize>, String)],
) -> OfficeResult<Vec<u8>> {
    let mut xml = source.parts[&source.main_part].clone();
    let mut ordered: Vec<_> = replacements.iter().collect();
    ordered.sort_by_key(|(range, _)| std::cmp::Reverse(range.start));
    for (range, text) in ordered {
        let encoded = quick_xml::escape::escape(text);
        let encoded = if text.starts_with(' ') || text.ends_with(' ') || text.contains("  ") {
            encoded.replace(' ', "<text:s/>")
        } else {
            encoded.into_owned()
        };
        xml.splice(range.clone(), encoded.bytes());
    }
    source.replace_main(&xml)
}
