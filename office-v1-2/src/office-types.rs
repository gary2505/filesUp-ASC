use serde::{Deserialize, Serialize};

/// An opaque FilesUP identity, unrelated to a backend's node representation.
#[derive(Clone, Debug, Eq, PartialEq, Hash, Ord, PartialOrd, Serialize, Deserialize)]
#[serde(transparent)]
pub struct NodeId(pub String);

/// Revisions cross IPC as decimal strings, never imprecise JavaScript numbers.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct Revision(pub u64);
impl TryFrom<String> for Revision {
    type Error = std::num::ParseIntError;
    fn try_from(value: String) -> Result<Self, Self::Error> {
        value.parse().map(Self)
    }
}
impl From<Revision> for String {
    fn from(value: Revision) -> Self {
        value.0.to_string()
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum OfficeFormat {
    Docx,
    Odt,
    Doc,
}
impl OfficeFormat {
    pub fn extension(self) -> &'static str {
        match self {
            Self::Docx => "docx",
            Self::Odt => "odt",
            Self::Doc => "doc",
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Position {
    pub paragraph: NodeId,
    pub utf8_offset: u32,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Selection {
    pub anchor: Position,
    pub focus: Position,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct InlineFormat {
    pub bold: Option<bool>,
    pub italic: Option<bool>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TextRun {
    pub text: String,
    pub format: InlineFormat,
    pub size_half_points: Option<u32>,
    pub effective_bold: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ParagraphView {
    pub id: NodeId,
    pub text: String,
    pub runs: Vec<TextRun>,
    pub style_id: Option<String>,
    pub can_preserve_text_edit: bool,
}

#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Capabilities {
    pub edit_text: bool,
    pub edit_structure: bool,
    pub inline_format: bool,
    pub preserving_save: bool,
    pub semantic_export: bool,
    pub render_pages: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionInfo {
    pub api_version: u16,
    pub format: OfficeFormat,
    pub revision: Revision,
    pub modified: bool,
    pub exact_source_eligible: bool,
    pub can_undo: bool,
    pub can_redo: bool,
    pub paragraph_count: usize,
    pub capabilities: Capabilities,
    pub findings: Vec<crate::Finding>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EngineOptions {
    /// Static Writer PDF appearance. Interactive sessions retain animation.
    #[serde(default)]
    pub odt_writer_pdf_preview: bool,
    /// Direct Writer PNG export on a Windows RGB raster target.
    #[serde(default)]
    pub odt_writer_png_preview: bool,
    pub max_input_bytes: usize,
    pub max_expanded_bytes: u64,
    pub max_part_bytes: u64,
    pub max_entries: usize,
    pub max_xml_nodes: u32,
    pub max_paragraphs: usize,
    pub max_text_bytes: usize,
    pub max_history_groups: usize,
}
impl Default for EngineOptions {
    fn default() -> Self {
        Self {
            max_input_bytes: 32 * 1024 * 1024,
            odt_writer_pdf_preview: false,
            odt_writer_png_preview: false,
            max_expanded_bytes: 128 * 1024 * 1024,
            max_part_bytes: 16 * 1024 * 1024,
            max_entries: 4096,
            max_xml_nodes: 500_000,
            max_paragraphs: 20_000,
            max_text_bytes: 8 * 1024 * 1024,
            max_history_groups: 64,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PageInfo {
    pub index: usize,
    pub width_points: f64,
    pub height_points: f64,
}

#[derive(Clone, Debug)]
pub struct RenderedPage {
    pub png: Vec<u8>,
    pub revision: Revision,
    pub page: usize,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PageRect {
    pub page: usize,
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum NavigationDirection {
    Left, Right, Up, Down, WordLeft, WordRight, LineStart, LineEnd,
    ParagraphUp, ParagraphDown, DocStart, DocEnd, PageUp, PageDown,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "kebab-case", rename_all_fields = "camelCase", deny_unknown_fields)]
pub enum SurfaceRequest {
    CopyPages { pages: Vec<usize>, cut: bool },
    PageText { pages: Vec<usize> },
    RangeRects { ranges: Vec<crate::TextRange> },
    Selection { selection: Option<Selection> },
    HitTest { page: usize, x: f64, y: f64, extend: bool, clicks: u8 },
    Move { direction: NavigationDirection, extend: bool, goal_x: Option<f64> },
    SelectAll,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SurfaceState {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub range_rects: Vec<Vec<PageRect>>,
    pub selection: Option<Selection>,
    pub caret: Option<PageRect>,
    pub highlights: Vec<PageRect>,
    pub selected_text: String,
    pub goal_x: Option<f64>,
    /// Present only when an edit rebuilt layout, never for ordinary navigation.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub preview: Option<PagePreview>,
    /// Page content invalidated since the last surface response; omitted on navigation.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub damage: Option<PageDamage>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PageDamage {
    pub revision: Revision,
    pub changed_pages: Vec<usize>,
    pub pages: Vec<PageInfo>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PagePreview {
    pub revision: Revision,
    pub page: usize,
    pub svg: String,
    pub pages: Vec<PageInfo>,
}

/// An immutable page snapshot. Rendering it cannot hold or mutate a session.
pub struct PageRenderJob {
    pub(crate) render: Box<dyn FnOnce() -> crate::OfficeResult<Vec<u8>> + Send>,
    pub(crate) revision: Revision,
    pub(crate) page: usize,
}

impl PageRenderJob {
    pub fn render(self) -> crate::OfficeResult<RenderedPage> {
        Ok(RenderedPage { png: (self.render)()?, revision: self.revision, page: self.page })
    }
}
