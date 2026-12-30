use crate::{InlineFormat, NodeId, Position, Revision, Selection};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct TextRange {
    pub start: Position,
    pub end: Position,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PasteFormat {
    pub start: usize,
    pub end: usize,
    pub bold: bool,
    pub size_half_points: Option<u32>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(
    tag = "type",
    rename_all = "kebab-case",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
pub enum EditCommand {
    EditSelection {
        selection: Selection,
        text: String,
        kind: EditKind,
    },
    PasteFormatted {
        selection: Selection,
        text: String,
        formats: Vec<PasteFormat>,
    },
    InsertText {
        at: Position,
        text: String,
    },
    PastePages { page: usize, after: bool },
    DeletePages { pages: Vec<usize> },
    DeleteRange {
        range: TextRange,
    },
    ReplaceRange {
        range: TextRange,
        text: String,
    },
    SplitParagraph {
        at: Position,
    },
    MergeParagraphs {
        first: NodeId,
        second: NodeId,
    },
    SetInlineFormat {
        range: TextRange,
        format: InlineFormat,
    },
    Undo,
    Redo,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum EditKind {
    Typing,
    Paste,
    Delete,
    Paragraph,
    LineBreak,
    Composition,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct EditRequest {
    pub expected_revision: Revision,
    pub operation_id: String,
    pub command: EditCommand,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EditResult {
    pub revision: Revision,
    pub changed_nodes: Vec<NodeId>,
    pub selection: Option<Selection>,
    pub can_undo: bool,
    pub can_redo: bool,
}
