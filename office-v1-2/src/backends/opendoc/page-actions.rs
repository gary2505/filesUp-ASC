use super::{OpenDocBackend, document_view};
use crate::*;
use casual_doc_edit::{Mint, Operation, Pos, Range};
use casual_doc_model::v1::{BlockNode, node_plain_text};
use std::collections::{BTreeMap, BTreeSet};

pub(super) type Boundary = (usize, usize);
pub(super) type Span = (Boundary, Boundary);

pub(super) struct PagePlan {
    pub operations: Vec<Operation>,
    pub text: String,
}

fn invalid() -> OfficeError {
    OfficeError::new(
        ErrorCode::InvalidCommand,
        "Cannot safely isolate the requested ODT pages",
    )
}

impl OpenDocBackend {
    // 🔍 SEARCH: Map the original pagination once. Never paginate between deletions.
    pub(super) fn page_spans(&mut self, pages: &[usize]) -> OfficeResult<Vec<Span>> {
        if self.format != OfficeFormat::Odt || pages.is_empty() {
            return Err(invalid());
        }
        self.ensure_layout()?;
        let layout = &self.viewer.as_ref().unwrap().layout.pages;
        if pages.len() > layout.len() || pages.iter().any(|&i| i >= layout.len()) {
            return Err(invalid());
        }
        let selected: BTreeSet<_> = pages.iter().copied().collect();
        if selected.len() != pages.len() {
            return Err(invalid());
        }
        let body = self.artifact.document.body();
        let mut nodes = BTreeMap::new();
        for (i, block) in body.iter().enumerate() {
            match block {
                BlockNode::Paragraph(p) => {
                    nodes.insert(p.id, i);
                }
                BlockNode::Table(t) => {
                    nodes.insert(t.id, i);
                }
                _ => {}
            }
        }
        let boundary = |i: usize| -> OfficeResult<(usize, usize)> {
            if i == 0 {
                return Ok((0, 0));
            }
            if i == layout.len() {
                return Ok((body.len(), 0));
            }
            // Page.start is a pagination key with offset zero, even mid-paragraph.
            let fragment = &layout[i].placed.first().ok_or_else(invalid)?.fragment;
            let pos = layout[i].start;
            let continuing = layout[i - 1]
                .placed
                .last()
                .is_some_and(|f| f.fragment.node_id() == pos.node);
            let block = *nodes.get(&pos.node).ok_or_else(invalid)?;
            let offset = if continuing {
                let casual_doc_layout::block::BlockFragment::Paragraph { lines, .. } = fragment
                else {
                    return Err(invalid());
                };
                let start = lines.lines.first().ok_or_else(invalid)?.range.start;
                if start.node != pos.node || start.offset == 0 {
                    return Err(invalid());
                }
                start.offset as usize
            } else {
                0
            };
            if offset != 0 {
                let BlockNode::Paragraph(p) = &body[block] else {
                    return Err(invalid());
                };
                if !node_plain_text(&p.inlines).is_char_boundary(offset) {
                    return Err(invalid());
                }
            }
            Ok((block, offset))
        };
        let mut spans = Vec::new();
        for i in 0..layout.len() {
            if !selected.contains(&i) || (i > 0 && selected.contains(&(i - 1))) {
                continue;
            }
            let mut j = i + 1;
            while selected.contains(&j) {
                j += 1;
            }
            let start = boundary(i)?;
            let end = boundary(j)?;
            if start >= end || spans.last().is_some_and(|&(_, prev)| prev >= start) {
                return Err(invalid());
            }
            spans.push((start, end));
        }
        Ok(spans)
    }

    pub(super) fn page_plan(&mut self, pages: &[usize]) -> OfficeResult<PagePlan> {
        let spans = self.page_spans(pages)?;
        let body = self.artifact.document.body();
        let texts: Vec<String> = body
            .iter()
            .map(|block| {
                document_view::body_entries(std::slice::from_ref(block))
                    .into_iter()
                    .map(|(p, _)| node_plain_text(&p.inlines))
                    .collect::<Vec<_>>()
                    .join("\n")
            })
            .collect();
        let mut operations = Vec::new();
        let mut parts = Vec::new();
        let keep = if pages.len() == self.viewer.as_ref().unwrap().layout.pages.len() {
            Some(
                body.iter()
                    .position(|b| matches!(b, BlockNode::Paragraph(_)))
                    .ok_or_else(invalid)?,
            )
        } else {
            None
        };
        for ((first, from), (last, to)) in spans {
            for i in first..last + usize::from(to > 0) {
                let a = if i == first { from } else { 0 };
                let b = if i == last { to } else { texts[i].len() };
                parts.push(texts[i].get(a..b).ok_or_else(invalid)?.to_string());
                if a == 0 && i < last && Some(i) != keep {
                    if let Some(Operation::DeleteBlocks { index, count, .. }) =
                        operations.last_mut()
                    {
                        if *index + *count == i as u32 {
                            *count += 1;
                            continue;
                        }
                    }
                    operations.push(Operation::DeleteBlocks {
                        container: None,
                        index: i as u32,
                        count: 1,
                    });
                } else if a < b {
                    let BlockNode::Paragraph(p) = &body[i] else {
                        return Err(invalid());
                    };
                    operations.push(Operation::DeleteText {
                        range: Range {
                            start: Pos::new(p.id, a as u32),
                            end: Pos::new(p.id, b as u32),
                        },
                    });
                }
            }
        }
        if operations.is_empty() {
            return Err(invalid());
        }
        // Work backwards so all block indices and UTF-8 offsets stay valid.
        operations.reverse();
        Ok(PagePlan {
            operations,
            text: parts.join("\n"),
        })
    }

    pub(super) fn split_odt(&mut self, page: usize) -> OfficeResult<[Vec<u8>; 2]> {
        self.ensure_layout()?;
        let count = self.viewer.as_ref().unwrap().layout.pages.len();
        if page == 0 || page >= count {
            return Err(invalid());
        }
        let mut part = |remove: std::ops::Range<usize>| -> OfficeResult<Vec<u8>> {
            let plan = self.page_plan(&remove.collect::<Vec<_>>())?;
            let mut doc = self.artifact.document.clone();
            let mut ids = self.allocator.clone();
            for op in plan.operations {
                let mint = Mint::reserve(&mut ids, 1).ok_or_else(invalid)?;
                casual_doc_edit::apply(&mut doc, mint, &op).map_err(|_| invalid())?;
            }
            Ok(self
                .semantic_export(&doc, OfficeFormat::Odt, Vec::new())?
                .bytes)
        };
        Ok([part(page..count)?, part(0..page)?])
    }
}
