//! Source-node mappings, never an alternative authoritative document model.
use super::{
    encode,
    source_package::{SourcePackage, parse_xml},
    source_xml::SourceParagraph,
};
use crate::*;
use casual_doc_model::v1::{BlockNode, InlineNode, SharedRunProperties};
use std::ops::Range;

const WORD: &str = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";
const XML: &str = "http://www.w3.org/XML/1998/namespace";

struct TextNode {
    range: Range<usize>,
    opening_end: usize,
    closing_start: usize,
    space: Option<Range<usize>>,
    empty: bool,
    qname: String,
    text: String,
}

pub(super) struct TextMapping {
    nodes: Vec<TextNode>,
    // Boundaries refer to gaps between source nodes, so they survive text edits.
    boundaries: Vec<usize>,
    texts: Option<Vec<String>>,
    reason: Option<String>,
    styles: Vec<SharedRunProperties>,
    odt_protected: Option<Vec<usize>>,
}

impl TextMapping {
    pub fn odt(nodes: Vec<(Range<usize>, String)>, protected: Vec<usize>, boundaries: Vec<usize>) -> Self {
        let nodes: Vec<_> = nodes.into_iter().map(|(range, text)| TextNode {
            opening_end: range.start,
            closing_start: range.end,
            range,
            space: None,
            empty: false,
            qname: String::new(),
            text,
        }).collect();
        Self {
            texts: Some(nodes.iter().map(|node| node.text.clone()).collect()),
            nodes, boundaries, reason: None, styles: Vec::new(), odt_protected: Some(protected),
        }
    }

    pub fn available(&self) -> bool {
        self.reason.is_none() && self.texts.is_some()
    }

    // A native run can cover more than one XML node. Only bind nodes that
    // fall entirely within a run, and leave protected boundaries untouched.
    pub fn bind_styles(&mut self, inlines: &[InlineNode]) {
        if !self.boundaries.is_empty() || self.nodes.len() < 2
            || self.odt_protected.as_ref().is_some_and(|indices| !indices.is_empty())
        {
            return;
        }
        let mut nodes = self.nodes.iter().peekable();
        let mut styles = Vec::new();
        for inline in inlines {
            let InlineNode::Run(run) = inline else { return };
            let mut rest = run.text.as_str();
            while !rest.is_empty() {
                let Some(node) = nodes.next() else { return };
                let Some(suffix) = rest.strip_prefix(&node.text) else { return };
                rest = suffix;
                styles.push(run.properties.clone());
            }
        }
        if nodes.next().is_none() {
            self.styles = styles;
        }
    }

    // The native affinity can select the right XML node at a shared offset.
    // Preserve the original node split unless its style disagrees with the
    // edited run. Never move text across a protected source boundary.
    pub fn align_styles(&mut self, inlines: &[InlineNode]) {
        if self.styles.is_empty() { return; }
        let Some(texts) = self.texts.as_mut() else { return };
        let mut first = 0;
        for inline in inlines {
            let InlineNode::Run(run) = inline else { return };
            let Some(relative) = self.styles[first..].iter().position(|s| s == &run.properties) else { return };
            let index = first + relative;
            let mut last = index + 1;
            while last < self.styles.len() && self.styles[last] == run.properties {
                last += 1;
            }
            for text in &mut texts[first..index] { text.clear(); }
            if texts[index..last].concat() != run.text {
                let mut rest = run.text.as_str();
                for text in &mut texts[index..last - 1] {
                    let prefix = rest.strip_prefix(text.as_str());
                    if let Some(suffix) = prefix {
                        rest = suffix;
                    } else {
                        text.clear();
                    }
                }
                texts[last - 1] = rest.into();
            }
            first = last;
        }
        for text in &mut texts[first..] { text.clear(); }
    }

    pub fn odt_patches(&self, expected: &str) -> OfficeResult<Vec<(Range<usize>, String)>> {
        let texts = self.texts.as_ref().filter(|texts| texts.concat() == expected)
            .ok_or_else(|| risk("ODT source text mapping differs from the edited paragraph"))?;
        if self.odt_protected.as_ref().is_some_and(|indices| indices.iter().any(|&i| self.nodes[i].text != texts[i])) {
            return Err(risk("The edit would change a protected ODT space, tab or line break"));
        }
        Ok(self.nodes.iter().zip(texts)
            .filter(|(node, text)| node.text != **text)
            .map(|(node, text)| (node.range.clone(), text.clone()))
            .collect())
    }

    pub fn update(&mut self, before: &str, after: &str, edits: &[(Range<usize>, String)]) {
        if edits.is_empty() {
            if self
                .nodes
                .iter()
                .map(|n| n.text.as_str())
                .collect::<String>()
                == after
            {
                self.texts = Some(self.nodes.iter().map(|n| n.text.clone()).collect());
                return;
            }
            self.update_text(before, after, None);
            return;
        }
        let mut current = before.to_string();
        for (range, text) in edits {
            if range.start > range.end
                || !current.is_char_boundary(range.start)
                || !current.is_char_boundary(range.end)
            {
                self.texts = None;
                return;
            }
            let mut next = current.clone();
            next.replace_range(range.clone(), text);
            self.update_text(&current, &next, Some((range.clone(), text)));
            current = next;
        }
        if current != after {
            self.texts = None;
        }
    }

    fn update_text(&mut self, before: &str, after: &str, requested: Option<(Range<usize>, &str)>) {
        if before == after && requested.is_none() {
            return;
        }
        if self.reason.is_some() {
            return;
        }
        if self.texts.is_none()
            && self
                .nodes
                .iter()
                .map(|n| n.text.as_str())
                .collect::<String>()
                == before
        {
            self.texts = Some(self.nodes.iter().map(|n| n.text.clone()).collect());
        }
        let Some(texts) = self.texts.as_mut() else {
            return;
        };
        // CRITICAL for future agents: native text/revision is authoritative. A stale
        // mapping is invalidated, never guessed or sent to the semantic exporter.
        if texts.concat() != before || self.odt_protected.is_none() && after.contains(['\n', '\r', '\t']) {
            self.texts = None;
            return;
        }
        let (prefix, end, inserted) = if let Some((range, text)) = requested {
            (range.start, range.end, text)
        } else {
            // History can restore whole native inline lists. The fallback is checked
            // against reopened formatting; ambiguous history is refused safely.
            let prefix = before
                .chars()
                .zip(after.chars())
                .take_while(|(a, b)| a == b)
                .map(|(c, _)| c.len_utf8())
                .sum::<usize>();
            let suffix = before[prefix..]
                .chars()
                .rev()
                .zip(after[prefix..].chars().rev())
                .take_while(|(a, b)| a == b)
                .map(|(c, _)| c.len_utf8())
                .sum::<usize>();
            (
                prefix,
                before.len() - suffix,
                &after[prefix..after.len() - suffix],
            )
        };
        if self.boundaries.iter().any(|gap| {
            let offset: usize = texts[..*gap].iter().map(String::len).sum();
            (prefix < offset && offset < end) || (!inserted.is_empty() && prefix == offset)
        }) {
            self.texts = None;
            return;
        }
        let mut offset = 0;
        let mut target = None;
        for (i, text) in texts.iter_mut().enumerate() {
            let next = offset + text.len();
            if target.is_none() && prefix >= offset && prefix <= next
                && !self.odt_protected.as_ref().is_some_and(|indices| indices.contains(&i))
            {
                target = Some(i);
            }
            let from = prefix.saturating_sub(offset).min(text.len());
            let to = end.saturating_sub(offset).min(text.len());
            if from < to {
                text.replace_range(from..to, "");
            }
            offset = next;
        }
        let Some(target) = target else {
            self.texts = None;
            return;
        };
        let local = prefix - texts[..target].iter().map(String::len).sum::<usize>();
        texts[target].insert_str(local, inserted);
        if texts.concat() != after {
            self.texts = None;
        }
    }

    pub fn patches(
        &self,
        source: &[u8],
        expected: &str,
    ) -> OfficeResult<Vec<(Range<usize>, Vec<u8>)>> {
        if let Some(reason) = &self.reason {
            return Err(risk(reason));
        }
        let texts = self.texts.as_ref().ok_or_else(|| {
            risk("The edit crosses an unsupported source boundary or invalidated its text mapping")
        })?;
        if texts.concat() != expected {
            return Err(risk(
                "Source text mapping does not match the current native paragraph",
            ));
        }
        self.nodes
            .iter()
            .zip(texts)
            .filter(|(n, text)| n.text != **text)
            .map(|(node, text)| {
                let raw = &source[node.range.clone()];
                let mut opening = source[node.range.start..node.opening_end].to_vec();
                let spaces = text.starts_with(' ') || text.ends_with(' ') || text.contains("  ");
                if spaces {
                    if let Some(range) = &node.space {
                        opening.splice(
                            range.start - node.range.start..range.end - node.range.start,
                            b"preserve".iter().copied(),
                        );
                    } else {
                        let at = opening.len() - if node.empty { 2 } else { 1 };
                        opening.splice(at..at, b" xml:space=\"preserve\"".iter().copied());
                    }
                }
                if node.empty {
                    let slash = opening.len() - 2;
                    opening.remove(slash);
                }
                let mut replacement = opening;
                replacement.extend_from_slice(quick_xml::escape::escape(text).as_bytes());
                if node.empty {
                    replacement.extend_from_slice(format!("</{}>", node.qname).as_bytes());
                } else {
                    replacement.extend_from_slice(&source[node.closing_start..node.range.end]);
                }
                if raw.is_empty() {
                    return Err(risk("Missing verified source text node"));
                }
                Ok((node.range.clone(), replacement))
            })
            .collect()
    }
}

pub(super) fn inspect(
    source: &SourcePackage,
    options: &EngineOptions,
) -> OfficeResult<Vec<SourceParagraph>> {
    let bytes = &source.parts[&source.main_part];
    let xml = parse_xml(bytes, options)?;
    let body = xml
        .descendants()
        .find(|n| n.has_tag_name((WORD, "body")))
        .ok_or_else(|| OfficeError::invalid("Missing Word body"))?;
    let paragraphs = body.descendants().filter(|n| {
        n.has_tag_name((WORD, "p"))
            && n.ancestors().skip(1).take_while(|a| *a != body).all(|a| {
                a.tag_name().namespace() == Some(WORD)
                    && ["tbl", "tr", "tc", "sdt", "sdtContent"].contains(&a.tag_name().name())
            })
    });
    paragraphs
        .map(|paragraph| {
            let mut mapping = TextMapping { nodes: Vec::new(), boundaries: Vec::new(), texts: None, reason: None, styles: Vec::new(), odt_protected: None };
            if source.signed || source.protected || source.tracking || paragraph.ancestors().any(|n| n.has_tag_name((WORD, "sdt"))) {
                mapping.reason = Some("Signed/protected packages, active change tracking and content-control text are not admitted for source-preserving edits".into());
            }
            if paragraph.descendants().any(|n| n.tag_name().namespace() == Some(WORD)
                && ["pPrChange", "rPrChange", "sectPrChange"].contains(&n.tag_name().name())) {
                mapping.reason = Some("Tracked formatting revisions require a separately verified preservation extension".into());
            }
            inspect_children(paragraph, bytes, &mut mapping)?;
            if mapping.nodes.is_empty() { mapping.reason.get_or_insert("The paragraph has no verified w:t source node".into()); }
            let texts: Vec<_> = mapping.nodes.iter().map(|n| n.text.clone()).collect();
            let text = texts.concat();
            mapping.texts = Some(texts);
            Ok(SourceParagraph { text, mapping: Some(mapping) })
        }).collect()
}

fn inspect_children(
    parent: roxmltree::Node<'_, '_>,
    bytes: &[u8],
    mapping: &mut TextMapping,
) -> OfficeResult<()> {
    for child in parent.children().filter(roxmltree::Node::is_element) {
        let name = child.tag_name().name();
        if child.tag_name().namespace() == Some(WORD) {
            match name {
                "pPr" | "rPr" => continue, // Properties are opaque, including unknown extensions.
                "r" => {
                    inspect_children(child, bytes, mapping)?;
                    continue;
                }
                "hyperlink" => {
                    mapping.boundaries.push(mapping.nodes.len());
                    inspect_children(child, bytes, mapping)?;
                    mapping.boundaries.push(mapping.nodes.len());
                    continue;
                }
                "t" if parent.has_tag_name((WORD, "r"))
                    && child.children().all(|n| n.is_text()) =>
                {
                    let range = child.range();
                    let mut reader = quick_xml::Reader::from_reader(&bytes[range.clone()]);
                    let event = reader
                        .read_event()
                        .map_err(super::source_package::invalid)?;
                    let (empty, qname) = match event {
                        quick_xml::events::Event::Start(ref e) => (
                            false,
                            String::from_utf8_lossy(e.name().as_ref()).into_owned(),
                        ),
                        quick_xml::events::Event::Empty(ref e) => (
                            true,
                            String::from_utf8_lossy(e.name().as_ref()).into_owned(),
                        ),
                        _ => return Err(OfficeError::invalid("Unverified source text element")),
                    };
                    let opening_end = range.start + reader.buffer_position() as usize;
                    let closing_start = if empty {
                        range.end
                    } else {
                        range.start
                            + bytes[range.clone()]
                                .iter()
                                .rposition(|b| *b == b'<')
                                .ok_or_else(|| OfficeError::invalid("Missing text closing tag"))?
                    };
                    mapping.nodes.push(TextNode {
                        range,
                        opening_end,
                        closing_start,
                        empty,
                        qname,
                        space: child
                            .attribute_node((XML, "space"))
                            .map(|a| a.range_value()),
                        text: child.children().filter_map(|n| n.text()).collect(),
                    });
                    continue;
                }
                "ins" | "del" | "moveFrom" | "moveTo" | "sdt" | "fldSimple" | "fldChar"
                | "instrText" | "delText" => {
                    mapping.reason = Some(format!(
                        "Text involving w:{name} requires a separately verified preservation extension"
                    ));
                }
                _ => {}
            }
        }
        // Unknown mixed content/markers/resources remain byte-identical. Crossing
        // their position is refused; their descendants never become text targets.
        mapping.boundaries.push(mapping.nodes.len());
        if child.descendants().any(|n| n.has_tag_name((WORD, "t")))
            || name == "oMath"
            || name == "oMathPara"
        {
            mapping.reason = Some(format!(
                "Unfamiliar text-bearing content ({name}) cannot be safely patched"
            ));
        }
    }
    Ok(())
}

pub(super) fn structure(blocks: &[BlockNode]) -> OfficeResult<Vec<u8>> {
    let mut value = serde_json::to_value(blocks).map_err(super::source_package::invalid)?;
    fn clear(value: &mut serde_json::Value) {
        match value {
            serde_json::Value::Object(object) => {
                if object.get("type").and_then(|v| v.as_str()) == Some("paragraph") {
                    object.remove("inlines");
                }
                for value in object.values_mut() {
                    clear(value);
                }
            }
            serde_json::Value::Array(values) => {
                for value in values {
                    clear(value);
                }
            }
            _ => {}
        }
    }
    clear(&mut value);
    encode(&value)
}

pub(super) fn semantic(value: &impl serde::Serialize) -> OfficeResult<serde_json::Value> {
    fn normalize(value: &mut serde_json::Value) {
        match value {
            serde_json::Value::Object(object) => {
                object.remove("id");
                for value in object.values_mut() {
                    normalize(value);
                }
            }
            serde_json::Value::Array(values) => {
                let mut merged: Vec<serde_json::Value> = Vec::new();
                for mut value in std::mem::take(values) {
                    normalize(&mut value);
                    if value.get("type").and_then(|v| v.as_str()) == Some("run") {
                        if value.get("text").and_then(|s| s.as_str()) == Some("") {
                            continue;
                        }
                        if let Some(previous) = merged.last_mut() {
                            if previous.get("type") == value.get("type")
                                && previous.get("properties") == value.get("properties")
                            {
                                let text = format!(
                                    "{}{}",
                                    previous["text"].as_str().unwrap_or_default(),
                                    value["text"].as_str().unwrap_or_default()
                                );
                                previous["text"] = text.into();
                                continue;
                            }
                        }
                    }
                    merged.push(value);
                }
                *values = merged;
            }
            _ => {}
        }
    }
    let mut value = serde_json::to_value(value).map_err(super::source_package::invalid)?;
    normalize(&mut value);
    Ok(value)
}

fn risk(message: &str) -> OfficeError {
    OfficeError::new(ErrorCode::PreservationRisk, message)
}
