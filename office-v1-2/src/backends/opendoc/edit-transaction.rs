use super::OpenDocBackend;
use crate::backend_port::BackendChange;
use crate::*;
use casual_doc_edit::{FormatDelta, Operation, Pos, Range};
use casual_doc_model::{NodeId as NativeId, v1::node_plain_text};
use casual_doc_transaction::{
    Affinity, Coalesce, Origin, Position as NativePosition, Transaction, TransactionId,
};

impl OpenDocBackend {
    pub(super) fn native_id(&self, id: &NodeId) -> OfficeResult<NativeId> {
        let native = self
            .ids
            .get(id)
            .copied()
            .ok_or_else(|| invalid("Unknown FilesUP node ID"))?;
        if casual_doc_edit::find_paragraph(self.artifact.document.body(), native).is_none() {
            return Err(invalid("The paragraph no longer exists"));
        }
        Ok(native)
    }
    pub(super) fn position(&self, position: &Position) -> OfficeResult<Pos> {
        let node = self.native_id(&position.paragraph)?;
        let paragraph = casual_doc_edit::find_paragraph(self.artifact.document.body(), node)
            .ok_or_else(|| invalid("Unknown paragraph"))?;
        if !node_plain_text(&paragraph.inlines).is_char_boundary(position.utf8_offset as usize) {
            return Err(invalid("Text position is not a UTF-8 boundary"));
        }
        Ok(Pos::new(node, position.utf8_offset))
    }
    fn range(&self, range: &TextRange) -> OfficeResult<Range> {
        let start = self.position(&range.start)?;
        let end = self.position(&range.end)?;
        if start.node != end.node || start.offset > end.offset {
            return Err(invalid("Expected an ordered same-paragraph range"));
        }
        Ok(Range { start, end })
    }

    pub(super) fn public_position(&self, pos: Pos) -> Position {
        Position {
            paragraph: self.public_id(pos.node),
            utf8_offset: pos.offset,
        }
    }

    pub(super) fn ordered_selection(&self, selection: &Selection) -> OfficeResult<(Pos, Pos)> {
        let anchor = self.position(&selection.anchor)?;
        let focus = self.position(&selection.focus)?;
        let entries = self.body_entries();
        let ai = entries
            .iter()
            .position(|(p, _)| p.id == anchor.node)
            .ok_or_else(|| invalid("Unknown selection anchor"))?;
        let fi = entries
            .iter()
            .position(|(p, _)| p.id == focus.node)
            .ok_or_else(|| invalid("Unknown selection focus"))?;
        Ok(if (ai, anchor.offset) <= (fi, focus.offset) {
            (anchor, focus)
        } else {
            (focus, anchor)
        })
    }

    // OpenDoc's selection-delete + insertPlainText lowering, adapted to the
    // FilesUP IDs. Every operation is committed as one native transaction.
    fn selection_operations(
        &mut self,
        selection: &Selection,
        text: &str,
    ) -> OfficeResult<(Vec<Operation>, Pos)> {
        let (start, end) = self.ordered_selection(selection)?;
        let paragraphs: Vec<_> = self
            .body_entries()
            .iter()
            .map(|(p, container)| (p.id, node_plain_text(&p.inlines).len() as u32, *container))
            .collect();
        let si = paragraphs
            .iter()
            .position(|(id, _, _)| *id == start.node)
            .ok_or_else(|| invalid("Unknown selection"))?;
        let ei = paragraphs
            .iter()
            .position(|(id, _, _)| *id == end.node)
            .ok_or_else(|| invalid("Unknown selection"))?;
        let mut operations = Vec::new();
        if start.node == end.node {
            if start.offset < end.offset {
                operations.push(Operation::DeleteText {
                    range: Range { start, end },
                });
            }
        } else {
            for (index, (id, len, _)) in paragraphs.iter().enumerate().take(ei + 1).skip(si) {
                let from = if index == si { start.offset } else { 0 };
                let to = if index == ei { end.offset } else { *len };
                if from < to {
                    operations.push(Operation::DeleteText {
                        range: Range {
                            start: Pos::new(*id, from),
                            end: Pos::new(*id, to),
                        },
                    });
                }
            }
            // Separate cells/controls retain their structure. Adjacent ordinary
            // paragraphs in the same container are joined, as in OpenDoc.
            let mut anchor = start.node;
            let mut container = paragraphs[si].2;
            for (id, _, next_container) in paragraphs.iter().take(ei + 1).skip(si + 1) {
                if *next_container == container {
                    operations.push(Operation::JoinParagraphs {
                        first: anchor,
                        second: *id,
                        properties: None,
                    });
                } else {
                    anchor = *id;
                    container = *next_container;
                }
            }
        }
        let normalized = text.replace("\r\n", "\n").replace('\r', "\n");
        let mut caret = start;
        for (index, piece) in normalized.split('\n').enumerate() {
            if index > 0 {
                if self.ids.len().saturating_add(index)
                    >= self.options.max_paragraphs.saturating_mul(2)
                {
                    return Err(OfficeError::limit(
                        "Session identity budget exceeded; save and reopen the document",
                    ));
                }
                let new_id = self
                    .allocator
                    .next_id()
                    .map_err(|e| OfficeError::limit(e.to_string()))?;
                operations.push(Operation::SplitParagraph {
                    at: caret,
                    new_id,
                    properties: None,
                });
                caret = Pos::new(new_id, 0);
            }
            if !piece.is_empty() {
                operations.push(Operation::InsertText {
                    at: caret,
                    text: piece.to_owned(),
                });
                caret.offset += piece.len() as u32;
            }
        }
        Ok((operations, caret))
    }

    pub(super) fn apply_command(
        &mut self,
        command: &EditCommand,
        selection: Option<&Selection>,
    ) -> OfficeResult<BackendChange> {
        if self.format == OfficeFormat::Docx && self.source.as_ref().is_some_and(|s| s.protected) {
            return Err(OfficeError::new(
                ErrorCode::PreservationRisk,
                "security_blocked: enforced Word document/write protection forbids modification",
            ));
        }
        let mut origin = Origin::Edit;
        let mut landing = None;
        let mut coalesce = Coalesce::New;
        let typing = match command {
            EditCommand::EditSelection {
                selection,
                text,
                kind,
            } => {
                if *kind == EditKind::Typing
                    && selection.anchor == selection.focus
                    && !text.contains(['\n', '\r', '\t', ' '])
                {
                    if self
                        .last_edit
                        .as_ref()
                        .is_some_and(|(time, position, previous_kind)| {
                            time.elapsed() < std::time::Duration::from_millis(750)
                                && position == &selection.focus
                                && previous_kind == kind
                        })
                    {
                        coalesce = Coalesce::Continue;
                    }
                    Some(*kind)
                } else {
                    None
                }
            }
            _ => None,
        };
        let operations = match command {
            EditCommand::EditSelection {
                selection,
                text,
                kind,
            } => {
                let (mut operations, mut caret) = self.selection_operations(
                    selection,
                    if *kind == EditKind::LineBreak {
                        ""
                    } else {
                        text
                    },
                )?;
                if *kind == EditKind::LineBreak {
                    let id = self
                        .allocator
                        .next_id()
                        .map_err(|e| OfficeError::limit(e.to_string()))?;
                    operations.push(Operation::InsertInlineObject {
                        at: caret,
                        node: Box::new(casual_doc_model::v1::InlineNode::Break(
                            casual_doc_model::v1::Break {
                                id,
                                kind: casual_doc_model::v1::BreakKind::Line,
                            },
                        )),
                    });
                    caret.offset += 1;
                }
                landing = Some(caret);
                operations
            }
            EditCommand::InsertText { at, text } => {
                if text.is_empty() {
                    return Err(invalid("Insert text cannot be empty"));
                }
                vec![Operation::InsertText {
                    at: self.position(at)?,
                    text: text.clone(),
                }]
            }
            EditCommand::DeleteRange { range } => {
                let (operations, caret) = self.selection_operations(
                    &Selection {
                        anchor: range.start.clone(),
                        focus: range.end.clone(),
                    },
                    "",
                )?;
                landing = Some(caret);
                operations
            }
            EditCommand::ReplaceRange { range, text } => {
                let (operations, caret) = self.selection_operations(
                    &Selection {
                        anchor: range.start.clone(),
                        focus: range.end.clone(),
                    },
                    text,
                )?;
                landing = Some(caret);
                operations
            }
            EditCommand::SplitParagraph { at } => {
                if self.ids.len() >= self.options.max_paragraphs.saturating_mul(2) {
                    return Err(OfficeError::limit(
                        "Session identity budget exceeded; save and reopen the document",
                    ));
                }
                let at = self.position(at)?;
                let new_id = self
                    .allocator
                    .next_id()
                    .map_err(|e| OfficeError::limit(e.to_string()))?;
                vec![Operation::SplitParagraph {
                    at,
                    new_id,
                    properties: None,
                }]
            }
            EditCommand::MergeParagraphs { first, second } => vec![Operation::JoinParagraphs {
                first: self.native_id(first)?,
                second: self.native_id(second)?,
                properties: None,
            }],
            EditCommand::SetInlineFormat { range, format } => vec![Operation::FormatText {
                range: self.range(range)?,
                delta: FormatDelta {
                    bold: format.bold,
                    italic: format.italic,
                    ..Default::default()
                },
            }],
            EditCommand::Undo => {
                let group = self
                    .history
                    .undo_target()
                    .ok_or_else(|| OfficeError::new(ErrorCode::NoHistory, "Nothing to undo"))?;
                origin = Origin::Undo { group };
                self.history.inverse_of(group)
            }
            EditCommand::Redo => {
                let group = self
                    .history
                    .redo_target()
                    .ok_or_else(|| OfficeError::new(ErrorCode::NoHistory, "Nothing to redo"))?;
                origin = Origin::Redo { group };
                self.history.inverse_of(group)
            }
        };
        let selection = selection
            .map(|s| Ok::<_, OfficeError>((self.position(&s.anchor)?, self.position(&s.focus)?)))
            .transpose()?;
        casual_doc_edit::protection::refuse_if_protected(
            &self.artifact.document,
            &operations,
            casual_doc_edit::access::Capabilities::local(),
        )
        .map_err(|refusal| OfficeError::new(ErrorCode::InvalidCommand, refusal.reason()))?;
        let mut changed = Vec::new();
        for operation in &operations {
            match operation {
                Operation::InsertText { at, .. } | Operation::InsertInlineObject { at, .. } => {
                    changed.push(at.node)
                }
                Operation::SplitParagraph { at, new_id, .. } => {
                    changed.push(at.node);
                    changed.push(*new_id);
                }
                Operation::DeleteText { range } | Operation::FormatText { range, .. } => {
                    changed.push(range.start.node)
                }
                Operation::JoinParagraphs { first, second, .. } => {
                    changed.push(*first);
                    changed.push(*second);
                }
                Operation::SetInlines { node, .. }
                | Operation::SetParagraphProperties { node, .. } => changed.push(*node),
                _ => {}
            }
        }
        self.transaction_id = self
            .transaction_id
            .checked_add(1)
            .ok_or_else(|| OfficeError::limit("Transaction ID exhausted"))?;
        // Preserve actual native offsets. A before/after diff can put repeated
        // letters on the wrong side of a bookmark, hyperlink or unknown child.
        let source_edits: Vec<_> = operations
            .iter()
            .filter_map(|operation| match operation {
                Operation::InsertText { at, text } => Some((
                    at.node,
                    at.offset as usize..at.offset as usize,
                    text.clone(),
                )),
                Operation::DeleteText { range } => Some((
                    range.start.node,
                    range.start.offset as usize..range.end.offset as usize,
                    String::new(),
                )),
                _ => None,
            })
            .collect();
        let transaction = Transaction::reserve(
            TransactionId::new(self.transaction_id),
            self.history.head(),
            "FilesUP edit",
            &mut self.allocator,
            operations,
        )
        .ok_or_else(|| OfficeError::limit("Node identity space exhausted"))?
        .with_origin(origin)
        .coalescing(coalesce);
        changed.sort();
        changed.dedup();
        let source_before: Vec<_> = if self.format == OfficeFormat::Docx {
            changed
                .iter()
                .filter_map(|id| {
                    let index = *self.original_indices.get(id)?;
                    let paragraph =
                        casual_doc_edit::find_paragraph(self.artifact.document.body(), *id)?;
                    Some((index, *id, node_plain_text(&paragraph.inlines)))
                })
                .collect()
        } else {
            Vec::new()
        };
        let mapping = self
            .history
            .apply(&mut self.artifact.document, transaction)
            .map_err(|e| invalid(e.to_string()))?
            .position_map()
            .clone();
        for (index, id, before) in source_before {
            if let Some(paragraph) =
                casual_doc_edit::find_paragraph(self.artifact.document.body(), id)
            {
                if let Some(source) = self
                    .source_paragraphs
                    .get_mut(index)
                    .and_then(|s| s.docx.as_mut())
                {
                    let edits: Vec<_> = source_edits
                        .iter()
                        .filter(|(node, _, _)| *node == id)
                        .map(|(_, range, text)| (range.clone(), text.clone()))
                        .collect();
                    source.update(&before, &node_plain_text(&paragraph.inlines), &edits);
                }
            }
        }
        self.sync_ids();
        #[cfg(feature = "page-rendering")]
        {
            if let Some(viewer) = &mut self.viewer {
                for node in &changed {
                    viewer.dirty.mark(*node);
                }
                if viewer.dirty.is_empty() {
                    viewer.dirty = casual_doc_layout::incremental::DirtySet::everything();
                }
            }
        }
        let to_public = |position: Pos| {
            let mapped = mapping.map(NativePosition::new(
                position.node,
                position.offset,
                Affinity::After,
            ));
            Position {
                paragraph: self.public_id(mapped.node),
                utf8_offset: mapped.offset,
            }
        };
        let selection = landing
            .map(|pos| {
                let focus = self.public_position(pos);
                Selection {
                    anchor: focus.clone(),
                    focus,
                }
            })
            .or_else(|| {
                selection.map(|(anchor, focus)| Selection {
                    anchor: to_public(anchor),
                    focus: to_public(focus),
                })
            });
        self.last_edit = typing.and_then(|kind| {
            selection
                .as_ref()
                .map(|s| (std::time::Instant::now(), s.focus.clone(), kind))
        });
        changed.sort();
        changed.dedup();
        Ok(BackendChange {
            changed_nodes: changed.into_iter().map(|id| self.public_id(id)).collect(),
            selection,
        })
    }
}

fn invalid(message: impl Into<String>) -> OfficeError {
    OfficeError::new(ErrorCode::InvalidPosition, message)
}
