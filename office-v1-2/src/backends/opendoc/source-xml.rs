use super::source_package::{SourcePackage, parse_xml};
use crate::*;
use std::ops::Range;

const TEXT: &str = "urn:oasis:names:tc:opendocument:xmlns:text:1.0";
const OFFICE: &str = "urn:oasis:names:tc:opendocument:xmlns:office:1.0";
const XML: &str = "http://www.w3.org/XML/1998/namespace";

pub(super) struct SourceParagraph {
    pub text: String,
    pub patch: Option<Range<usize>>,
    pub preserves_spaces: bool,
    pub docx: Option<super::docx_text::TextMapping>,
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
        .children()
        .filter(|n| n.has_tag_name((TEXT, "p")) || n.has_tag_name((TEXT, "h")))
        .map(|paragraph| {
            let candidates: Vec<_> = paragraph
                .descendants()
                .filter(roxmltree::Node::is_text)
                .collect();
            let simple = paragraph
                .descendants()
                .filter(roxmltree::Node::is_element)
                .all(|n| {
                    let known = n.tag_name().namespace() == Some(TEXT)
                        && ["p", "h", "span"].contains(&n.tag_name().name());
                    known
                        && n.attributes().all(|a| {
                            a.namespace().is_none()
                                || a.namespace() == Some(XML)
                                || a.namespace() == Some(TEXT)
                        })
                });
            let text = candidates
                .iter()
                .filter_map(|n| n.text())
                .collect::<String>();
            let patch = if simple && candidates.len() == 1 && !source.signed {
                let range = candidates[0].range();
                bytes
                    .get(range.clone())
                    .filter(|raw| !raw.contains(&b'<'))
                    .map(|_| range)
            } else {
                None
            };
            SourceParagraph {
                text,
                patch,
                preserves_spaces: true,
                docx: None,
            }
        })
        .collect())
}

/// Preserve source structure; this only replaces a proven single text span.
pub(super) fn replace(
    source: &SourcePackage,
    replacements: &[(Range<usize>, String)],
) -> OfficeResult<Vec<u8>> {
    let mut xml = source.parts[&source.main_part].clone();
    let mut ordered: Vec<_> = replacements.iter().collect();
    ordered.sort_by_key(|(range, _)| std::cmp::Reverse(range.start));
    for (range, text) in ordered {
        let encoded = quick_xml::escape::escape(text).into_owned();
        xml.splice(range.clone(), encoded.bytes());
    }
    source.replace_main(&xml)
}
