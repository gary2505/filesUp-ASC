use super::source_package::{SourcePackage, invalid, parse_xml};
use crate::*;
use casual_doc_io::{CompatibilityEntry, FeatureLocation, ModelOutcome, RetentionOutcome};
use quick_xml::{Reader, Writer, events::Event};
use std::collections::BTreeMap;

#[path = "odt-inactive.rs"]
mod inactive;

#[cfg(feature = "page-rendering")]
#[path = "odt-animated-gif.rs"]
mod animated_gif;

const OFFICE: &str = "urn:oasis:names:tc:opendocument:xmlns:office:1.0";
const NUMBER: &str = "urn:oasis:names:tc:opendocument:xmlns:datastyle:1.0";
const TEXT: &str = "urn:oasis:names:tc:opendocument:xmlns:text:1.0";
const STYLE: &str = "urn:oasis:names:tc:opendocument:xmlns:style:1.0";

pub(super) struct ImportProjection {
    pub snapshots: std::collections::BTreeSet<String>,
    pub bytes: Vec<u8>,
    pub findings: Vec<CompatibilityEntry>,
}

/// The pinned importer rejects character data in number/date styles even though
/// ODF permits literal separators, embedded text and currency symbols there.
/// These styles are already unmodeled (and reported) upstream. Hide only their
/// literal text in the semantic input; SourcePackage remains the original source
/// for exact copies, text mappings and preserving saves.
/// Word-derived ODTs also carry empty bullet placeholders for unused list levels.
/// Drop only levels deeper than any use of that style; used empty levels still
/// fail admission, so real list markers are never guessed or discarded.
pub(super) fn projection(
    source: &SourcePackage,
    options: &EngineOptions,
) -> OfficeResult<Option<ImportProjection>> {
    if source.parts.get("mimetype").map(Vec::as_slice)
        != Some(b"application/vnd.oasis.opendocument.text".as_slice())
    {
        return Ok(None);
    }
    let documents = ["content.xml", "styles.xml"]
        .into_iter()
        .filter_map(|name| source.parts.get(name).map(|bytes| (name, bytes)))
        .map(|(name, bytes)| parse_xml(bytes, options).map(|xml| (name, xml)))
        .collect::<OfficeResult<Vec<_>>>()?;
    let mut used_levels = BTreeMap::<String, usize>::new();
    for (_, xml) in &documents {
        for list in xml.descendants().filter(|n| n.has_tag_name((TEXT, "list"))) {
            let ancestors: Vec<_> = list
                .ancestors()
                .filter(|n| n.has_tag_name((TEXT, "list")))
                .collect();
            // Include every enclosing explicit style, conservatively retaining
            // levels when nested lists switch styles or cross a note boundary.
            for name in ancestors
                .iter()
                .filter_map(|n| n.attribute((TEXT, "style-name")))
            {
                let depth = used_levels.entry(name.to_string()).or_default();
                *depth = (*depth).max(ancestors.len());
            }
        }
    }
    let usage = inactive::Usage::scan(&documents);
    let mut changed = Vec::new();
    let mut findings = Vec::new();
    for (name, xml) in &documents {
        let bytes = &source.parts[*name];
        let mut patches = usage.patches(xml);
        let mut unused_bullets = 0;
        for node in xml.descendants().filter(|n| {
            n.has_tag_name((TEXT, "list-level-style-bullet"))
                && n.attribute((TEXT, "bullet-char")) == Some("")
        }) {
            let Some(style) = node.parent_element().filter(|n| {
                n.has_tag_name((TEXT, "list-style")) && catalog_child(*n, xml.root_element())
            }) else {
                continue;
            };
            let Some(style_name) = style.attribute((STYLE, "name")).filter(|n| !n.is_empty())
            else {
                continue;
            };
            let Some(level) = node
                .attribute((TEXT, "level"))
                .and_then(|n| n.parse::<u16>().ok())
                .filter(|n| (1..=256).contains(n))
            else {
                continue;
            };
            if usize::from(level) <= used_levels.get(style_name).copied().unwrap_or_default()
                || node.descendants().any(|child| {
                    (child.is_text() && !child.text().unwrap_or_default().trim().is_empty())
                        || (child.is_element()
                            && child != node
                            && !(child.tag_name().namespace() == Some(STYLE)
                                && [
                                    "list-level-properties",
                                    "list-level-label-alignment",
                                    "text-properties",
                                ]
                                .contains(&child.tag_name().name())))
                })
                || style
                    .children()
                    .filter(|n| {
                        n.attribute((TEXT, "level"))
                            .and_then(|n| n.parse::<u16>().ok())
                            == Some(level)
                    })
                    .count()
                    != 1
            {
                continue;
            }
            // Explicit marker-free levels are representable by the native list model.
            let loext = "urn:org:documentfoundation:names:experimental:office:xmlns:loext:1.0";
            if node.attribute((loext, "num-list-format")) == Some(&format!("%{level}%")) {
                continue;
            }
            patches.push((node.range(), Vec::new()));
            unused_bullets += 1;
        }
        if unused_bullets > 0 {
            findings.push(CompatibilityEntry {
                feature: "odf.list-style.unused-empty-bullet".into(),
                occurrences: unused_bullets,
                location: FeatureLocation {
                    part_name: Some((*name).into()),
                    namespace: Some(TEXT.into()),
                    local_name: Some("list-level-style-bullet".into()),
                    ..Default::default()
                },
                model_outcome: ModelOutcome::Omitted,
                retention_outcome: RetentionOutcome::Preserved,
            });
        }
        for node in xml.descendants().filter(|node| {
            node.tag_name().namespace() == Some(NUMBER)
                && ["text", "currency-symbol", "embedded-text"].contains(&node.tag_name().name())
        }) {
            // Restrict the workaround to literal leaves in a data-style directly
            // inside a style catalog, never body text or arbitrary extension XML.
            let in_data_style = node.ancestors().skip(1).any(|parent| {
                parent.tag_name().namespace() == Some(NUMBER)
                    && [
                        "number-style",
                        "currency-style",
                        "percentage-style",
                        "date-style",
                        "time-style",
                        "boolean-style",
                        "text-style",
                    ]
                    .contains(&parent.tag_name().name())
                    && catalog_child(parent, xml.root_element())
            });
            if !in_data_style
                || node.children().any(|child| child.is_element())
                || !node.children().any(|child| {
                    child.is_text() && !child.text().unwrap_or_default().trim().is_empty()
                })
            {
                continue;
            }
            let range = node.range();
            let mut reader = Reader::from_reader(&bytes[range.clone()]);
            let mut writer = Writer::new(Vec::new());
            loop {
                match reader.read_event().map_err(invalid)? {
                    Event::Eof => break,
                    Event::Text(_) | Event::CData(_) | Event::GeneralRef(_) => {}
                    event => writer.write_event(event).map_err(invalid)?,
                }
            }
            patches.push((range, writer.into_inner()));
        }
        if !patches.is_empty() {
            patches.sort_by_key(|(range, _)| range.start);
            let mut projected = Vec::with_capacity(bytes.len());
            let mut cursor = 0;
            for (range, replacement) in patches {
                if range.start < cursor {
                    return Err(invalid("Overlapping ODT import edits"));
                }
                projected.extend_from_slice(&bytes[cursor..range.start]);
                projected.extend(replacement);
                cursor = range.end;
            }
            projected.extend_from_slice(&bytes[cursor..]);
            changed.push((*name, projected));
        }
    }
    #[allow(unused_mut)]
    let mut snapshots = std::collections::BTreeSet::new();
    #[cfg(feature = "page-rendering")]
    if options.odt_writer_pdf_preview || options.odt_writer_png_preview {
        let mut remaining = options.max_expanded_bytes;
        for (name, bytes) in &source.parts {
            if let Some(still) = animated_gif::writer_snapshot(bytes, &mut remaining) {
                snapshots.insert(name.clone());
                changed.push((name.as_str(), still));
            }
        }
    }
    if changed.is_empty() {
        return Ok(None);
    }
    source
        .replace_parts(
            &changed
                .iter()
                .map(|(name, bytes)| (*name, bytes.as_slice()))
                .collect::<Vec<_>>(),
        )
        .map(|bytes| Some(ImportProjection { bytes, findings, snapshots }))
}

fn catalog_child(node: roxmltree::Node<'_, '_>, root: roxmltree::Node<'_, '_>) -> bool {
    node.parent_element().is_some_and(|container| {
        container.parent_element() == Some(root)
            && (container.has_tag_name((OFFICE, "styles"))
                || container.has_tag_name((OFFICE, "automatic-styles")))
    })
}
