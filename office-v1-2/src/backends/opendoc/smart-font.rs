use super::OpenDocBackend;
use crate::{OfficeFormat, OfficeResult, Selection};
use casual_doc_edit::{Operation, Pos};
use casual_doc_model::v1::{
    FontName, FontRef, InlineNode, Paragraph, Run, RunProperties, SharedRunProperties,
};
use casual_doc_transaction::{GroupId, Origin};
use std::collections::VecDeque;
use unicode_segmentation::UnicodeSegmentation;

#[derive(Clone)]
pub(super) struct Pending {
    pub caret: Pos,
    pub style: SharedRunProperties,
}

// Keep only the caret and shared properties. Native history owns the document.
#[derive(Default)]
pub(super) struct SmartFont {
    pub pending: Option<Pending>,
    history: VecDeque<(GroupId, Option<Pending>)>,
}

impl SmartFont {
    pub fn selection_changed(&mut self, previous: Option<&Selection>, next: Option<&Selection>) {
        if previous != next {
            self.pending = None;
        }
    }

    pub fn commit(&mut self, origin: Origin, group: GroupId, next: Option<Pending>, limit: usize) {
        let restored = match origin {
            Origin::Undo { group: target } | Origin::Redo { group: target } => self
                .history
                .iter()
                .rev()
                .find(|entry| entry.0 == target)
                .and_then(|entry| entry.1.clone()),
            _ => next,
        };
        if self.history.back().is_none_or(|entry| entry.0 != group) {
            self.history.push_back((group, self.pending.take()));
        }
        self.pending = restored;
        if self.history.len() > limit {
            self.history.pop_front();
        }
    }
}

fn meaningful(grapheme: &str) -> bool {
    grapheme.chars().any(|c| {
        c.is_alphanumeric()
            || (!c.is_ascii()
                && !c.is_whitespace()
                && !matches!(c, '…' | '—' | '–' | '·' | '•' | '。' | '、' |
            '，' | '：' | '；' | '！' | '？' | '«' | '»' | '“' | '”' | '‘' | '’' |
            '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2500}'..='\u{259f}'))
    })
}

// Scan in logical order. Distance counts graphemes, never UTF-8 bytes or
// visual columns. Keeping the first equal-distance candidate favors the left.
fn nearby(paragraph: &Paragraph, start: usize, end: usize) -> Option<SharedRunProperties> {
    let mut offset = 0;
    let mut left = None;
    let mut distance = 0;
    for inline in &paragraph.inlines {
        let InlineNode::Run(run) = inline else {
            offset += casual_doc_model::v1::node_plain_text(std::slice::from_ref(inline)).len();
            continue;
        };
        for grapheme in run.text.graphemes(true) {
            let at = offset;
            offset += grapheme.len();
            let useful = meaningful(grapheme);
            if offset <= start {
                if useful {
                    left = Some(run.properties.clone());
                    distance = 0;
                } else {
                    distance += 1;
                }
            } else if at < end {
                if useful {
                    return Some(run.properties.clone());
                }
            } else if useful {
                return if left.is_some() && distance == 0 {
                    left
                } else {
                    Some(run.properties.clone())
                };
            } else if left.is_some() {
                if distance == 0 {
                    return left;
                }
                distance -= 1;
            }
        }
    }
    left
}

fn defaults(format: OfficeFormat) -> SharedRunProperties {
    let (families, size, weight) = crate::default_font(format);
    RunProperties {
        font_ref: Some(FontRef::Named(FontName {
            name: families[0].clone(),
        })),
        size_half_points: Some(size * 2),
        bold: Some(weight >= 700),
        ..Default::default()
    }
    .into()
}

impl OpenDocBackend {
    pub(super) fn smart_style(&self, start: Pos, end: Pos) -> SharedRunProperties {
        if start == end
            && let Some(pending) = &self.smart_font.pending
            && pending.caret == start
        {
            return pending.style.clone();
        }
        let paragraph = casual_doc_edit::find_paragraph(self.artifact.document.body(), start.node)
            .expect("validated position");
        let stop = if start.node == end.node {
            end.offset as usize
        } else {
            usize::MAX
        };
        if let Some(style) = nearby(paragraph, start.offset as usize, stop) {
            return style;
        }
        if let Some(mark) = &paragraph.properties.mark_run {
            return (**mark).clone().into();
        }
        let definitions = self.artifact.document.definitions();
        if paragraph
            .properties
            .style_ref
            .is_some_and(|id| definitions.styles.get(&id).is_some_and(|s| s.run.is_some()))
        {
            return SharedRunProperties::default();
        }
        let entries = self.body_entries();
        let index = entries
            .iter()
            .position(|(p, _)| p.id == start.node)
            .expect("validated position");
        let container = entries[index].1;
        for distance in 1..entries.len() {
            for i in [index.checked_sub(distance), index.checked_add(distance)]
                .into_iter()
                .flatten()
            {
                let Some((other, owner)) = entries.get(i) else {
                    continue;
                };
                if *owner != container
                    || other.properties.outline_level.is_some()
                    || other.properties.style_ref != paragraph.properties.style_ref
                {
                    continue;
                }
                let at = if i < index { usize::MAX } else { 0 };
                if let Some(style) = nearby(other, at, at) {
                    return style;
                }
            }
        }
        // An existing empty DOCX text node inherits the document formatting.
        // Adding explicit fallback font properties would require a markup edit.
        if self.format == OfficeFormat::Docx
            && self.source_paragraphs.get(index).is_some_and(|p| p.text.is_empty()
                && p.mapping.as_ref().is_some_and(|mapping| mapping.available()))
        {
            return SharedRunProperties::default();
        }
        if definitions
            .document_defaults
            .as_ref()
            .is_some_and(|d| d.run.is_some())
        {
            SharedRunProperties::default()
        } else {
            defaults(self.format)
        }
    }

    pub(super) fn continuation(&self, at: Pos, style: SharedRunProperties) -> SharedRunProperties {
        let paragraph = casual_doc_edit::find_paragraph(self.artifact.document.body(), at.node)
            .expect("validated position");
        let definitions = self.artifact.document.definitions();
        let current = paragraph.properties.style_ref;
        let next = current
            .and_then(|id| definitions.styles.get(&id))
            .and_then(|s| s.next);
        if at.offset as usize == casual_doc_model::v1::node_plain_text(&paragraph.inlines).len()
            && next.is_some()
            && next != current
        {
            return SharedRunProperties::default();
        }
        style
    }

    // Use the native fast path when its boundary affinity selects the right run.
    // A different donor needs a single reversible inline splice. Restrict that
    // operation to plain runs so fields, links and object anchors stay intact.
    pub(super) fn smart_splice(
        &mut self,
        start: Pos,
        end: Pos,
        text: &str,
        style: &SharedRunProperties,
    ) -> OfficeResult<Option<Operation>> {
        if start.node != end.node || text.is_empty() || text.contains(['\r', '\n', '\t']) {
            return Ok(None);
        }
        let paragraph = casual_doc_edit::find_paragraph(self.artifact.document.body(), start.node)
            .expect("validated position");
        if !paragraph
            .inlines
            .iter()
            .all(|inline| matches!(inline, InlineNode::Run(_)))
        {
            return Ok(None);
        }
        let from = start.offset as usize;
        let to = end.offset as usize;
        let mut offset = 0;
        let mut left = None;
        let mut right = None;
        for inline in &paragraph.inlines {
            let InlineNode::Run(run) = inline else {
                unreachable!()
            };
            let next = offset + run.text.len();
            if offset < from && from <= next {
                left = Some(&run.properties);
            }
            if offset <= to && to < next {
                right = Some(&run.properties);
            }
            offset = next;
        }
        if left.or(right) == Some(style) {
            return Ok(None);
        }
        let mut inlines = Vec::new();
        let mut offset = 0;
        let mut inserted = false;
        for inline in &paragraph.inlines {
            let InlineNode::Run(run) = inline else {
                unreachable!()
            };
            let next = offset + run.text.len();
            if offset < from {
                let mut prefix = run.clone();
                prefix.text.truncate(from.saturating_sub(offset));
                append(&mut inlines, prefix);
            }
            if !inserted && next >= from {
                append(
                    &mut inlines,
                    Run {
                        id: self
                            .allocator
                            .next_id()
                            .map_err(|e| crate::OfficeError::limit(e.to_string()))?,
                        properties: style.clone(),
                        text: text.into(),
                    },
                );
                inserted = true;
            }
            if next > to {
                let mut suffix = run.clone();
                suffix.text = run.text[to.saturating_sub(offset)..].into();
                if offset < from {
                    suffix.id = self
                        .allocator
                        .next_id()
                        .map_err(|e| crate::OfficeError::limit(e.to_string()))?;
                }
                append(&mut inlines, suffix);
            }
            offset = next;
        }
        if !inserted {
            inlines.push(InlineNode::Run(Run {
                id: self
                    .allocator
                    .next_id()
                    .map_err(|e| crate::OfficeError::limit(e.to_string()))?,
                properties: style.clone(),
                text: text.into(),
            }));
        }
        Ok(Some(Operation::SetInlines {
            node: start.node,
            inlines,
        }))
    }
}

fn append(inlines: &mut Vec<InlineNode>, run: Run) {
    if let Some(InlineNode::Run(previous)) = inlines.last_mut()
        && previous.properties == run.properties
    {
        previous.text.push_str(&run.text);
    } else {
        inlines.push(InlineNode::Run(run));
    }
}
