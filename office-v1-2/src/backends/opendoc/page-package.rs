use super::{
    BackendChange, OpenDocBackend, load_document,
    page_actions::{Boundary, Span},
    source_package::{SourcePackage, parse_xml},
};
use crate::*;
use casual_doc_model::v1::BlockNode;
use roxmltree::Node;
use std::collections::VecDeque;

const OFFICE: &str = "urn:oasis:names:tc:opendocument:xmlns:office:1.0";
const TEXT: &str = "urn:oasis:names:tc:opendocument:xmlns:text:1.0";
const TABLE: &str = "urn:oasis:names:tc:opendocument:xmlns:table:1.0";
const STYLE: &str = "urn:oasis:names:tc:opendocument:xmlns:style:1.0";
const FO: &str = "urn:oasis:names:tc:opendocument:xmlns:xsl-fo-compatible:1.0";

fn unsafe_range() -> OfficeError {
    OfficeError::new(
        ErrorCode::PreservationRisk,
        "Cannot map this page boundary to the original ODT safely",
    )
}

#[derive(Default)]
pub(super) struct PageState {
    pub undo: VecDeque<Box<OpenDocBackend>>,
    pub redo: Vec<Box<OpenDocBackend>>,
    clipboard: Option<Clipboard>,
}

struct Clipboard {
    fragments: Vec<String>,
    cut: Vec<Span>,
}

impl PageState {
    pub fn after_edit(&mut self, command: &EditCommand) {
        if !matches!(command, EditCommand::Undo | EditCommand::Redo) {
            self.redo.clear();
        }
        if self.clipboard.as_ref().is_some_and(|c| !c.cut.is_empty()) {
            self.clipboard = None;
        }
    }
}

// The XML cursor carries the wrappers required to split a list, span or hyperlink
// at a renderer boundary without flattening the rich text on either side.
#[derive(Default)]
struct Cursor {
    at: usize,
    open: String,
    close: String,
}

struct Body<'a> {
    xml: &'a str,
    root: Node<'a, 'a>,
    blocks: Vec<Node<'a, 'a>>,
}

impl<'a> Body<'a> {
    fn new(doc: &'a roxmltree::Document<'a>, model: &[BlockNode]) -> OfficeResult<Self> {
        let root = doc
            .descendants()
            .find(|n| n.has_tag_name((OFFICE, "text")))
            .ok_or_else(unsafe_range)?;
        let blocks: Vec<_> = root
            .descendants()
            .filter(|n| {
                (n.has_tag_name((TEXT, "p"))
                    || n.has_tag_name((TEXT, "h"))
                    || n.has_tag_name((TABLE, "table")))
                    && n.ancestors().skip(1).take_while(|p| *p != root).all(|p| {
                        p.tag_name().namespace() == Some(TEXT)
                            && matches!(
                                p.tag_name().name(),
                                "list" | "list-item" | "list-header" | "section"
                            )
                    })
            })
            .collect();
        if blocks.len() != model.len()
            || blocks
                .iter()
                .zip(model)
                .any(|(n, b)| n.has_tag_name((TABLE, "table")) != matches!(b, BlockNode::Table(_)))
        {
            return Err(unsafe_range());
        }
        Ok(Self {
            xml: doc.input_text(),
            root,
            blocks,
        })
    }

    fn cursor(&self, (index, offset): Boundary) -> OfficeResult<Cursor> {
        if index == self.blocks.len() && offset == 0 {
            let end = self
                .blocks
                .last()
                .ok_or_else(unsafe_range)?
                .ancestors()
                .take_while(|p| *p != self.root)
                .last()
                .ok_or_else(unsafe_range)?;
            return Ok(Cursor {
                at: end.range().end,
                ..Default::default()
            });
        }
        let block = *self.blocks.get(index).ok_or_else(unsafe_range)?;
        let (mut node, mut at) = (block, block.range().start);
        if offset > 0 {
            let mut remaining = offset;
            for child in block.descendants().skip(1) {
                if child.has_tag_name((TEXT, "span")) || child.has_tag_name((TEXT, "a")) {
                    continue;
                }
                let len = if child.is_text() {
                    child.text().unwrap_or_default().len()
                } else if child.has_tag_name((TEXT, "s")) {
                    child
                        .attribute((TEXT, "c"))
                        .unwrap_or("1")
                        .parse()
                        .map_err(|_| unsafe_range())?
                } else if child.has_tag_name((TEXT, "tab"))
                    || child.has_tag_name((TEXT, "line-break"))
                {
                    1
                } else {
                    return Err(unsafe_range());
                };
                if remaining > len {
                    remaining -= len;
                    continue;
                }
                node = child;
                at = if remaining == len {
                    child.range().end
                } else {
                    if !child.is_text() {
                        return Err(unsafe_range());
                    }
                    let raw = &self.xml[child.range()];
                    let mut consumed = 0;
                    let mut bytes = 0;
                    while consumed < remaining {
                        let rest = &raw[bytes..];
                        let n = if rest.starts_with('&') {
                            rest.find(';').ok_or_else(unsafe_range)? + 1
                        } else {
                            rest.chars().next().ok_or_else(unsafe_range)?.len_utf8()
                        };
                        consumed += quick_xml::escape::unescape(&rest[..n])
                            .map_err(|_| unsafe_range())?
                            .len();
                        bytes += n;
                    }
                    if consumed != remaining {
                        return Err(unsafe_range());
                    }
                    child.range().start + bytes
                };
                break;
            }
            if node == block {
                return Err(unsafe_range());
            }
        }
        while let Some(parent) = node.parent().filter(|p| *p != self.root) {
            if at == node.range().start
                && parent.first_element_child() == Some(node)
                && parent
                    .children()
                    .take_while(|c| *c != node)
                    .all(|n| n.is_text() && n.text().unwrap_or("").trim().is_empty())
            {
                node = parent;
                at = parent.range().start;
            } else {
                break;
            }
        }
        let mut cursor = Cursor {
            at,
            ..Default::default()
        };
        for p in node.ancestors().skip(1).take_while(|p| *p != self.root) {
            let first = p.first_child().ok_or_else(unsafe_range)?;
            let last = p.last_child().ok_or_else(unsafe_range)?;
            cursor
                .open
                .insert_str(0, &self.xml[p.range().start..first.range().start]);
            cursor
                .close
                .push_str(&self.xml[last.range().end..p.range().end]);
        }
        Ok(cursor)
    }

    fn fragment(&self, (a, b): Span) -> OfficeResult<String> {
        let start = self.cursor(a)?;
        let end = self.cursor(b)?;
        let raw = self.xml.get(start.at..end.at).ok_or_else(unsafe_range)?;
        Ok(format!("{}{}{}", start.open, raw, end.close))
    }

    fn rewrite(
        &self,
        remove: &[Span],
        paste: Option<(Boundary, &Clipboard)>,
    ) -> OfficeResult<String> {
        let mut patches = Vec::new();
        // Adjacent cuts and the insertion are one splice. This also covers
        // moving disjoint pages to either side of the only remaining page.
        let mut left = paste.map(|(t, _)| t);
        let mut right = left;
        for &(start, end) in remove {
            if left == Some(end) {
                left = Some(start);
                continue;
            }
            if right == Some(start) {
                right = Some(end);
                continue;
            }
            let a = self.cursor(start)?;
            let b = self.cursor(end)?;
            let replacement =
                if start.0 == 0 && end.0 == self.blocks.len() && start.1 == 0 && paste.is_none() {
                    format!(r#"<text:p xmlns:text="{TEXT}"/>"#)
                } else if start.0 == end.0 && a.open == b.open {
                    String::new()
                } else {
                    a.close + &b.open
                };
            patches.push((a.at, b.at, replacement));
        }
        let mut breaks = Vec::new();
        let mut copied = None;
        if let Some((target, clip)) = paste {
            if remove.iter().any(|&(a, b)| a < target && target < b) {
                return Err(unsafe_range());
            }
            let start = left.ok_or_else(unsafe_range)?;
            let end = right.ok_or_else(unsafe_range)?;
            let point = self.cursor(start)?;
            let following = self.cursor(end)?;
            let mut added = point.close;
            for fragment in &clip.fragments {
                if start != (0, 0) || !added.is_empty() {
                    breaks.push(added.len());
                }
                added.push_str(fragment);
            }
            if end.0 < self.blocks.len() {
                breaks.push(added.len());
            }
            let content_end = added.len();
            added.push_str(&following.open);
            let shift = patches
                .iter()
                .filter(|(_, end, _)| *end <= point.at)
                .map(|(a, b, s)| (*b - *a) as isize - s.len() as isize)
                .sum::<isize>();
            for pos in &mut breaks {
                *pos += point
                    .at
                    .checked_add_signed(-shift)
                    .ok_or_else(unsafe_range)?;
            }
            if clip.cut.is_empty() {
                copied = Some(point.at..point.at + content_end);
            }
            patches.push((point.at, following.at, added));
        }
        let mut xml = self.xml.to_owned();
        patches.sort_by_key(|p| std::cmp::Reverse(p.0));
        for (a, b, value) in patches {
            xml.replace_range(a..b, &value);
        }
        if breaks.is_empty() {
            return Ok(xml);
        }
        add_breaks(&xml, &breaks, copied)
    }
}

// Keep each inserted page separate even when the last source page is short.
fn add_breaks(
    xml: &str,
    offsets: &[usize],
    copied: Option<std::ops::Range<usize>>,
) -> OfficeResult<String> {
    let doc = roxmltree::Document::parse(xml).map_err(|_| unsafe_range())?;
    let mut styles = String::new();
    let mut patches = Vec::new();
    // Copied objects share package resources, but their names must be distinct.
    if let Some(range) = copied {
        const DRAW: &str = "urn:oasis:names:tc:opendocument:xmlns:drawing:1.0";
        let mut names = std::collections::BTreeSet::new();
        for attr in doc
            .descendants()
            .flat_map(|node| node.attributes())
            .filter(|a| a.name() == "name" && matches!(a.namespace(), Some(DRAW | TABLE)))
        {
            names.insert(attr.value().to_owned());
        }
        for node in doc
            .descendants()
            .filter(|n| range.contains(&n.range().start))
        {
            for attr in node
                .attributes()
                .filter(|a| a.name() == "name" && matches!(a.namespace(), Some(DRAW | TABLE)))
            {
                let mut number = 2;
                let name = loop {
                    let name = format!("{}_{}", attr.value(), number);
                    if names.insert(name.clone()) {
                        break name;
                    }
                    number += 1;
                };
                patches.push((
                    attr.range_value(),
                    quick_xml::escape::escape(&name).into_owned(),
                ));
            }
        }
    }
    let mut serial = 0;
    let mut nodes = doc.descendants().filter(|n| {
        n.has_tag_name((TEXT, "p"))
            || n.has_tag_name((TEXT, "h"))
            || n.has_tag_name((TABLE, "table"))
    });
    for &offset in offsets {
        let node = nodes
            .find(|n| n.range().start >= offset)
            .ok_or_else(unsafe_range)?;
        let table = node.has_tag_name((TABLE, "table"));
        let family = if table { "table" } else { "paragraph" };
        let ns = if table { TABLE } else { TEXT };
        let attr = node.attribute_node((ns, "style-name"));
        if attr.is_some_and(|a| {
            doc.descendants().any(|s| {
                s.has_tag_name((STYLE, "style"))
                    && s.attribute((STYLE, "name")) == Some(a.value())
                    && s.children()
                        .any(|p| p.attribute((FO, "break-before")) == Some("page"))
            })
        }) {
            continue;
        }
        let name = loop {
            serial += 1;
            let candidate = format!("FilesUPPageBreak{serial}");
            if !xml.contains(&candidate) {
                break candidate;
            }
        };
        let parent = if let Some(attr) = attr {
            patches.push((attr.range_value(), name.clone()));
            format!(
                r#" style:parent-style-name="{}""#,
                quick_xml::escape::escape(attr.value())
            )
        } else {
            let start = node.range().start;
            let at = start
                + xml[start..]
                    .find([' ', '\n', '\t', '\r', '/', '>'])
                    .ok_or_else(unsafe_range)?;
            patches.push((
                at..at,
                format!(r#" xmlns:fup="{ns}" fup:style-name="{name}""#),
            ));
            String::new()
        };
        styles.push_str(&format!(r#"<style:style xmlns:style="{STYLE}" xmlns:fo="{FO}" style:name="{name}" style:family="{family}"{parent}><style:{family}-properties fo:break-before="page"/></style:style>"#));
    }
    if !styles.is_empty() {
        if let Some(auto) = doc
            .descendants()
            .find(|n| n.has_tag_name((OFFICE, "automatic-styles")))
        {
            let start = auto.range().start;
            let raw = &xml[auto.range()];
            if raw.ends_with("/>") {
                let tag = raw[1..]
                    .split([' ', '\n', '\t', '\r', '/', '>'])
                    .next()
                    .ok_or_else(unsafe_range)?;
                patches.push((
                    auto.range().end - 2..auto.range().end,
                    format!(">{styles}</{tag}>"),
                ));
            } else {
                let at = start + raw.rfind("</").ok_or_else(unsafe_range)?;
                patches.push((at..at, styles));
            }
        } else {
            let at = doc
                .descendants()
                .find(|n| n.has_tag_name((OFFICE, "body")))
                .ok_or_else(unsafe_range)?
                .range()
                .start;
            patches.push((at..at,format!(r#"<office:automatic-styles xmlns:office="{OFFICE}">{styles}</office:automatic-styles>"#)));
        }
    }
    let mut result = xml.to_owned();
    patches.sort_by_key(|(r, _)| std::cmp::Reverse(r.start));
    for (range, value) in patches {
        result.replace_range(range, &value);
    }
    Ok(result)
}

impl OpenDocBackend {
    fn page_source(&self) -> OfficeResult<SourcePackage> {
        let bytes = self
            .export_document(OfficeFormat::Odt, SavePolicy::PreserveWhenSafe)?
            .bytes;
        SourcePackage::open(&bytes, &self.options)
    }

    pub(super) fn copy_pages(&mut self, pages: &[usize], cut: bool) -> OfficeResult<()> {
        let spans = self.page_spans(pages)?;
        let source = self.page_source()?;
        let doc = parse_xml(&source.parts[&source.main_part], &self.options)?;
        let body = Body::new(&doc, self.artifact.document.body())?;
        let fragments = spans
            .iter()
            .map(|&s| body.fragment(s))
            .collect::<OfficeResult<_>>()?;
        self.pages_state.clipboard = Some(Clipboard {
            fragments,
            cut: if cut { spans } else { Vec::new() },
        });
        Ok(())
    }

    pub(super) fn page_command(
        &mut self,
        cmd: &EditCommand,
    ) -> Option<OfficeResult<BackendChange>> {
        match cmd {
            EditCommand::DeletePages { pages } => Some(self.change_pages(pages, None)),
            EditCommand::PastePages { page, after } => {
                Some(self.change_pages(&[], Some((*page, *after))))
            }
            EditCommand::Undo if self.history.undo_target().is_none() => {
                let prev = self.pages_state.undo.pop_back()?;
                Some(Ok(self.swap_pages(*prev, true)))
            }
            EditCommand::Redo if self.history.redo_target().is_none() => {
                let next = self.pages_state.redo.pop()?;
                Some(Ok(self.swap_pages(*next, false)))
            }
            _ => None,
        }
    }

    fn change_pages(
        &mut self,
        pages: &[usize],
        paste: Option<(usize, bool)>,
    ) -> OfficeResult<BackendChange> {
        let target = if let Some((index, after)) = paste {
            let (start, end) = self.page_spans(&[index])?[0];
            if self
                .pages_state
                .clipboard
                .as_ref()
                .is_some_and(|clip| clip.cut.iter().any(|&(a, b)| a <= start && end <= b))
            {
                return Err(unsafe_range());
            }
            Some(if after { end } else { start })
        } else {
            None
        };
        let remove = if target.is_some() {
            self.pages_state
                .clipboard
                .as_ref()
                .ok_or_else(unsafe_range)?
                .cut
                .clone()
        } else {
            self.page_spans(pages)?
        };
        let source = self.page_source()?;
        let doc = parse_xml(&source.parts[&source.main_part], &self.options)?;
        let body = Body::new(&doc, self.artifact.document.body())?;
        let xml = body.rewrite(&remove, target.zip(self.pages_state.clipboard.as_ref()))?;
        let bytes = source.replace_main(xml.as_bytes())?;
        if bytes.len() > self.options.max_input_bytes {
            return Err(OfficeError::limit("Page edit exceeds package limit"));
        }
        let mut next = load_document(&bytes, "pages.odt", &self.options)?;
        next.ensure_layout()?;
        self.pages_state.redo.clear();
        self.pages_state.clipboard = self
            .pages_state
            .clipboard
            .take()
            .filter(|c| c.cut.is_empty());
        Ok(self.swap_pages(next, false))
    }

    fn swap_pages(&mut self, mut next: OpenDocBackend, undo: bool) -> BackendChange {
        let mut state = std::mem::take(&mut self.pages_state);
        if undo {
            state.clipboard = None;
        }
        self.viewer = None;
        if let Some(viewer) = &mut next.viewer {
            viewer.changed_pages.extend(0..viewer.layout.pages.len());
        }
        let old = Box::new(std::mem::replace(self, next));
        if undo {
            state.redo.push(old);
        } else {
            state.undo.push_back(old);
            let mut remaining = 64usize * 1024 * 1024;
            let keep = state
                .undo
                .iter()
                .rev()
                .take(self.options.max_history_groups)
                .take_while(|item| {
                    let size = item
                        .source
                        .as_ref()
                        .map_or(0, |s| s.parts.values().map(Vec::len).sum());
                    if size > remaining {
                        return false;
                    }
                    remaining -= size;
                    true
                })
                .count()
                .max(1);
            state.undo.drain(..state.undo.len().saturating_sub(keep));
        }
        self.pages_state = state;
        BackendChange {
            changed_nodes: self
                .body_entries()
                .iter()
                .map(|(p, _)| self.public_id(p.id))
                .collect(),
            selection: None,
        }
    }
}
