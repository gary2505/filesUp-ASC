//! Bounded, namespace-aware semantic import of ODT `content.xml`.

use std::collections::{BTreeMap, BTreeSet};

use casual_doc_model::IdGenerator;
use casual_doc_model::v1::FieldUpdateState;
use casual_doc_model::v1::LineRule;
use casual_doc_model::v1::{
    AbstractNumbering, AbstractNumberingId, Alignment, BlockNode, Bookmark, BookmarkEnd,
    BookmarkId, BookmarkStart, BorderEdge, Break, BreakKind, CellMargins, CellVerticalAlignment,
    Color, Comment, CommentId, CommentReference, Definitions, Document, DocumentDefaults, Drawing,
    Extent, ExternalTarget, Field, FieldKind, FontName, FontRef, GridColumn, HeightRule, Hyperlink,
    HyperlinkTarget, Indentation, InlineNode, InternalTarget, LevelJustification, LevelSuffix,
    MAX_DESCR_BYTES, MAX_EMU, MAX_TABLE_DEPTH, MediaId, MediaReference, Note, NoteId, NoteKind,
    NoteReference, NumberFormat, NumberingInstance, NumberingInstanceId, NumberingLevel,
    NumberingOverride, NumberingRef, Paragraph, ParagraphProperties, RgbColor, RowHeight, Run,
    RunProperties, Shading, Spacing, Tab, Table, TableBorders, TableCell, TableCellProperties,
    TableProperties, TableRow, TableRowProperties, TableWidth, VerticalAlignment, VerticalMerge,
    WidthType,
};
use casual_doc_model::v1::{
    AnchorHorizontal, AnchorVertical, AnchoredDrawing, DrawingAnchor, HorizontalAlign,
    HorizontalAnchor, HorizontalPosition, VerticalAlign, VerticalAnchor, VerticalPosition,
    WrapDistances, WrapMode,
};
use casual_doc_model::v1::{
    BlockSdt, FormCheckBox, FormDropDown, FormFieldData, FormFieldKind, FormTextInput, Revision,
    RevisionKind, SdtControlKind, SdtProperties, TextBox,
};
use casual_doc_model::v1::{
    DashStyle, Fill, GradientKind, GradientStop, GroupChild, GroupPicture, GroupShape,
    GroupTransform, MAX_GROUP_DEPTH, PointEmu, Rgba, ShapeGeometry, ShapeStroke,
    WordprocessingGroup,
};
use casual_doc_model::v1::{Style as ModelStyle, StyleId, StyleKind};
use casual_doc_package::CancellationToken;
use quick_xml::NsReader;
use quick_xml::events::{BytesRef, BytesStart, Event};
use quick_xml::name::{Namespace, ResolveResult};

#[path = "enhanced-path.rs"]
mod enhanced_path;
#[path = "gradient-fill.rs"]
mod gradient_fill;
#[path = "affine-raster.rs"]
mod affine_raster;
#[path = "picture-geometry.rs"]
mod picture_geometry;
#[path = "font_names.rs"]
mod font_names;
#[path = "loext-theme.rs"]
mod loext_theme;
#[path = "layout-properties.rs"]
pub(crate) mod layout_properties;

use crate::section_timeline::{SectionEvent, SectionEventKind};
use crate::{OdfError, OdfVersion};

const OFFICE_NS: &[u8] = b"urn:oasis:names:tc:opendocument:xmlns:office:1.0";
const TEXT_NS: &[u8] = b"urn:oasis:names:tc:opendocument:xmlns:text:1.0";
const SCRIPT_NS: &[u8] = b"urn:oasis:names:tc:opendocument:xmlns:script:1.0";
const XLINK_NS: &[u8] = b"http://www.w3.org/1999/xlink";
const STYLE_NS: &[u8] = b"urn:oasis:names:tc:opendocument:xmlns:style:1.0";
const FO_NS: &[u8] = b"urn:oasis:names:tc:opendocument:xmlns:xsl-fo-compatible:1.0";
const TABLE_NS: &[u8] = b"urn:oasis:names:tc:opendocument:xmlns:table:1.0";
const DRAW_NS: &[u8] = b"urn:oasis:names:tc:opendocument:xmlns:drawing:1.0";
const SVG_NS: &[u8] = b"urn:oasis:names:tc:opendocument:xmlns:svg-compatible:1.0";
const FORM_NS: &[u8] = b"urn:oasis:names:tc:opendocument:xmlns:form:1.0";
const DC_NS: &[u8] = b"http://purl.org/dc/elements/1.1/";
const MAX_NAMESPACE_DECLARATIONS_PER_ELEMENT: usize = 4_096;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum NamespaceKind {
    Office,
    Text,
    Script,
    Xlink,
    Style,
    Fo,
    Table,
    Draw,
    Svg,
    Dc,
    Form,
    Foreign,
}

#[derive(Clone, Debug, Eq, PartialEq)]
struct ResolvedName {
    namespace: NamespaceKind,
    local: Vec<u8>,
}

/// How a source construct was represented in the normalized model.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub enum ModelOutcome {
    /// The source construct was fully represented.
    Mapped,
    /// Some, but not all, source semantics were represented.
    Degraded,
    /// The source construct was not represented.
    Omitted,
}

/// What happened to source detail not represented by the model.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub enum RetentionOutcome {
    /// Unconsumed source detail was retained in validated sidecar state.
    Preserved,
    /// The semantic-only content entry point did not retain source detail.
    NotRetained,
    /// Source detail was refused by security or host policy.
    Blocked,
    /// Source detail was invalid or over limit.
    Rejected,
    /// The construct had no unconsumed remainder.
    NotApplicable,
}

/// One aggregated, deterministic ODT compatibility finding.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CompatibilityEntry {
    /// Stable feature identifier using canonical namespace labels.
    pub feature: String,
    /// Saturating occurrence count.
    pub occurrences: u32,
    /// Semantic mapping result.
    pub model_outcome: ModelOutcome,
    /// Preservation result for unconsumed source detail.
    pub retention_outcome: RetentionOutcome,
}

/// Deterministically ordered compatibility findings.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct CompatibilityReport {
    /// Findings sorted by feature and outcome.
    pub entries: Vec<CompatibilityEntry>,
}

/// Successful atomic ODT semantic import.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct OdtImport {
    /// OpenOffice editing-session IDs keyed by source style and revision kind.
    /// These are provenance, not tracked insertions or deletions.
    pub revision_ids: BTreeMap<(String, String, String), u32>,
    /// Writer's language-dependent defaults, retained even when hyphenation is off.
    pub hyphenation_options: BTreeMap<(String, String), String>,
    /// Validated normalized schema-v1 document.
    pub document: Document,
    /// Explicit findings for deferred or unrepresented source constructs.
    pub report: CompatibilityReport,
    /// Body-level section-configuration changes observed during the content
    /// pass (`text:section` column layouts and master-page transitions), at
    /// body block indices; the package pass folds them into section
    /// boundaries. Empty for header/footer region flows.
    pub section_events: Vec<crate::section_timeline::SectionEvent>,
}

/// Resource limits for ODT semantic content import.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct OdfImportLimits {
    /// Maximum expanded `content.xml` bytes.
    pub max_content_bytes: usize,
    /// Maximum expanded optional `styles.xml` bytes.
    pub max_styles_bytes: usize,
    /// Maximum XML element nesting depth.
    pub max_xml_depth: usize,
    /// Maximum XML elements.
    pub max_xml_elements: usize,
    /// Maximum XML attributes.
    pub max_xml_attributes: usize,
    /// Maximum aggregate raw attribute-value bytes.
    pub max_xml_attribute_bytes: usize,
    /// Maximum bytes in one XML qualified name.
    pub max_xml_name_bytes: usize,
    /// Maximum normalized paragraphs.
    pub max_paragraphs: usize,
    /// Maximum normalized inline nodes.
    pub max_inline_nodes: usize,
    /// Maximum source list elements.
    pub max_lists: usize,
    /// Maximum nested source list depth.
    pub max_list_depth: usize,
    /// Maximum normalized tables, including nested tables.
    pub max_tables: usize,
    /// Maximum expanded table rows across all tables.
    pub max_table_rows: usize,
    /// Maximum expanded table cells, including covered cells.
    pub max_table_cells: usize,
    /// Maximum nested table depth.
    pub max_table_depth: usize,
    /// Maximum footnote and endnote definitions.
    pub max_notes: usize,
    /// Maximum aggregate normalized text bytes.
    pub max_text_bytes: usize,
    /// Maximum spaces emitted by one `text:s` element.
    pub max_space_repeat: usize,
    /// Maximum distinct source-feature buckets before folding into one overflow entry.
    pub max_report_features: usize,
    /// Maximum retained source parts for edit-tolerant preservation.
    pub max_retained_parts: usize,
    /// Maximum bytes of any single retained source part.
    pub max_retained_part_bytes: usize,
    /// Maximum aggregate bytes across all retained source parts.
    pub max_retained_total_bytes: usize,
}

impl OdfImportLimits {
    /// Compiled maximum expanded `content.xml` bytes.
    pub const HARD_MAX_CONTENT_BYTES: usize = 512 * 1024 * 1024;
    /// Compiled maximum expanded `styles.xml` bytes.
    pub const HARD_MAX_STYLES_BYTES: usize = 512 * 1024 * 1024;
    /// Compiled maximum XML nesting depth.
    pub const HARD_MAX_XML_DEPTH: usize = 256;
    /// Compiled maximum XML element count.
    pub const HARD_MAX_XML_ELEMENTS: usize = 8_000_000;
    /// Compiled maximum XML attribute count.
    pub const HARD_MAX_XML_ATTRIBUTES: usize = 24_000_000;
    /// Compiled maximum aggregate raw attribute-value bytes.
    pub const HARD_MAX_XML_ATTRIBUTE_BYTES: usize = 512 * 1024 * 1024;
    /// Compiled maximum XML qualified-name bytes.
    pub const HARD_MAX_XML_NAME_BYTES: usize = 4_096;
    /// Compiled maximum paragraph count.
    pub const HARD_MAX_PARAGRAPHS: usize = 2_000_000;
    /// Compiled maximum inline-node count.
    pub const HARD_MAX_INLINE_NODES: usize = 16_000_000;
    /// Compiled maximum source list count.
    pub const HARD_MAX_LISTS: usize = 2_000_000;
    /// Compiled maximum nested source list depth.
    pub const HARD_MAX_LIST_DEPTH: usize = 256;
    /// Compiled maximum table count.
    pub const HARD_MAX_TABLES: usize = 1_000_000;
    /// Compiled maximum expanded table-row count.
    pub const HARD_MAX_TABLE_ROWS: usize = 2_000_000;
    /// Compiled maximum expanded table-cell count.
    pub const HARD_MAX_TABLE_CELLS: usize = 16_000_000;
    /// Compiled maximum nested table depth, aligned with the normalized model.
    pub const HARD_MAX_TABLE_DEPTH: usize = MAX_TABLE_DEPTH as usize;
    /// Compiled maximum footnote and endnote count.
    pub const HARD_MAX_NOTES: usize = 2_000_000;
    /// Compiled maximum aggregate normalized text bytes.
    pub const HARD_MAX_TEXT_BYTES: usize = 512 * 1024 * 1024;
    /// Compiled maximum one-element space expansion.
    pub const HARD_MAX_SPACE_REPEAT: usize = 1_000_000;
    /// Compiled maximum distinct source-feature buckets before overflow folding.
    pub const HARD_MAX_REPORT_FEATURES: usize = 16_384;
    /// Compiled maximum retained source parts.
    pub const HARD_MAX_RETAINED_PARTS: usize = 65_536;
    /// Compiled maximum bytes of any single retained source part.
    pub const HARD_MAX_RETAINED_PART_BYTES: usize = 512 * 1024 * 1024;
    /// Compiled maximum aggregate retained source bytes.
    pub const HARD_MAX_RETAINED_TOTAL_BYTES: usize = 1024 * 1024 * 1024;

    fn validate(self) -> Result<(), OdfError> {
        for (limit, value, hard_ceiling) in [
            (
                "odf_content_bytes",
                self.max_content_bytes,
                Self::HARD_MAX_CONTENT_BYTES,
            ),
            (
                "odf_styles_bytes",
                self.max_styles_bytes,
                Self::HARD_MAX_STYLES_BYTES,
            ),
            (
                "odf_content_xml_depth",
                self.max_xml_depth,
                Self::HARD_MAX_XML_DEPTH,
            ),
            (
                "odf_content_xml_elements",
                self.max_xml_elements,
                Self::HARD_MAX_XML_ELEMENTS,
            ),
            (
                "odf_content_xml_attributes",
                self.max_xml_attributes,
                Self::HARD_MAX_XML_ATTRIBUTES,
            ),
            (
                "odf_content_xml_attribute_bytes",
                self.max_xml_attribute_bytes,
                Self::HARD_MAX_XML_ATTRIBUTE_BYTES,
            ),
            (
                "odf_content_xml_name_bytes",
                self.max_xml_name_bytes,
                Self::HARD_MAX_XML_NAME_BYTES,
            ),
            (
                "odf_content_paragraphs",
                self.max_paragraphs,
                Self::HARD_MAX_PARAGRAPHS,
            ),
            (
                "odf_content_inline_nodes",
                self.max_inline_nodes,
                Self::HARD_MAX_INLINE_NODES,
            ),
            ("odf_content_lists", self.max_lists, Self::HARD_MAX_LISTS),
            (
                "odf_content_list_depth",
                self.max_list_depth,
                Self::HARD_MAX_LIST_DEPTH,
            ),
            ("odf_content_tables", self.max_tables, Self::HARD_MAX_TABLES),
            (
                "odf_content_table_rows",
                self.max_table_rows,
                Self::HARD_MAX_TABLE_ROWS,
            ),
            (
                "odf_content_table_cells",
                self.max_table_cells,
                Self::HARD_MAX_TABLE_CELLS,
            ),
            (
                "odf_content_table_depth",
                self.max_table_depth,
                Self::HARD_MAX_TABLE_DEPTH,
            ),
            ("odf_content_notes", self.max_notes, Self::HARD_MAX_NOTES),
            (
                "odf_content_text_bytes",
                self.max_text_bytes,
                Self::HARD_MAX_TEXT_BYTES,
            ),
            (
                "odf_content_space_repeat",
                self.max_space_repeat,
                Self::HARD_MAX_SPACE_REPEAT,
            ),
            (
                "odf_content_report_features",
                self.max_report_features,
                Self::HARD_MAX_REPORT_FEATURES,
            ),
            (
                "odf_retained_parts",
                self.max_retained_parts,
                Self::HARD_MAX_RETAINED_PARTS,
            ),
            (
                "odf_retained_part_bytes",
                self.max_retained_part_bytes,
                Self::HARD_MAX_RETAINED_PART_BYTES,
            ),
            (
                "odf_retained_total_bytes",
                self.max_retained_total_bytes,
                Self::HARD_MAX_RETAINED_TOTAL_BYTES,
            ),
        ] {
            if value > hard_ceiling {
                return Err(OdfError::InvalidLimitConfiguration {
                    limit,
                    value,
                    hard_ceiling,
                });
            }
        }
        Ok(())
    }
}

impl Default for OdfImportLimits {
    fn default() -> Self {
        Self {
            max_content_bytes: 128 * 1024 * 1024,
            max_styles_bytes: 64 * 1024 * 1024,
            max_xml_depth: 96,
            max_xml_elements: 1_000_000,
            max_xml_attributes: 3_000_000,
            max_xml_attribute_bytes: 128 * 1024 * 1024,
            max_xml_name_bytes: 1_024,
            max_paragraphs: 250_000,
            max_inline_nodes: 2_000_000,
            max_lists: 250_000,
            max_list_depth: 64,
            max_tables: 100_000,
            max_table_rows: 1_000_000,
            max_table_cells: 4_000_000,
            max_table_depth: 16,
            max_notes: 250_000,
            max_text_bytes: 128 * 1024 * 1024,
            max_space_repeat: 65_536,
            max_report_features: 4_096,
            max_retained_parts: 4_096,
            max_retained_part_bytes: 64 * 1024 * 1024,
            max_retained_total_bytes: 256 * 1024 * 1024,
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
enum InlineDraft {
    Text {
        text: String,
        properties: Box<RunProperties>,
        /// The name of the referenced named character style, if the run is inside
        /// a `text:span` whose style is a named (common) text style. Resolved to a
        /// `StyleId` (and a `Style` definition) at build time.
        style_ref: Option<String>,
    },
    Tab,
    LineBreak,
    /// A leading `fo:break-before="column"` materialized as an explicit column
    /// break (the model's run-scoped equivalent of ODF's paragraph-scoped one).
    ColumnBreak,
    Hyperlink {
        target: HyperlinkTarget,
        inlines: Vec<InlineDraft>,
    },
    BookmarkStart(usize),
    BookmarkEnd(usize),
    NoteReference {
        index: usize,
        kind: NoteKind,
    },
    Drawing(usize),
    /// A floating (anchored) embedded image; the index resolves in the
    /// `anchored_drawings` vec (a separate media entry, like `Drawing`).
    AnchoredDrawing(usize),
    /// A floating (anchored) standalone shape; the index resolves in the `shapes`
    /// vec. Modeled as a single-child `WordprocessingGroup` (no media).
    Shape(usize),
    /// A floating (anchored) multi-child shape group; the index resolves in the
    /// `groups` vec. Modeled as a multi-child `WordprocessingGroup`.
    Group(usize),
    /// A typed field (e.g. page number); its cached display content is dropped.
    Field(FieldKind),
    /// A comment anchor (`office:annotation`); the index selects the captured
    /// [`CommentDraft`]. The paired `office:annotation-end` range is not modeled
    /// (the comment collapses to a point at the anchor).
    CommentReference(usize),
    /// An inline `draw:text-box`; carries the flattened body text and the box
    /// extent (built into a single-paragraph `TextBox`, no definition/id
    /// dependency).
    TextBox {
        appearance: Box<BoxAppearance>,
        body: String,
        extent: Option<(i64, i64)>,
    },
    /// A `draw:control` resolving to a form control; carries the control directly
    /// (built into the matching form field).
    FormField(FormControlDraft),
    /// A tracked-change (revision) range wrapping the enclosed inline drafts,
    /// captured by splicing the paragraph inlines between `text:change-start` and
    /// `text:change-end`. Insertions only in this slice.
    Revision {
        kind: RevisionKind,
        author: Option<String>,
        date: Option<String>,
        revision_id: Option<String>,
        inlines: Vec<InlineDraft>,
    },
}

/// A captured form control (from `office:forms`), keyed by its `form:id`.
#[derive(Clone, Debug, Eq, PartialEq)]
struct FormControlDraft {
    name: Option<String>,
    kind: FormControlKind,
}

/// In-progress `form:listbox` capture (its `form:option` entries accumulate until
/// the matching `End`).
#[derive(Clone, Debug)]
struct OpenListbox {
    id: String,
    name: Option<String>,
    depth: usize,
    entries: Vec<String>,
}

/// The modeled form-control kinds.
#[derive(Clone, Debug, Eq, PartialEq)]
enum FormControlKind {
    /// `form:text` → a FORMTEXT text-input field.
    Text,
    /// `form:checkbox` → a FORMCHECKBOX field with the current checked state.
    CheckBox { checked: Option<bool> },
    /// `form:listbox` → a FORMDROPDOWN field with its `form:option` entry labels.
    DropDown { entries: Vec<String> },
}

/// Metadata for one `text:changed-region`, captured from the leading
/// `text:tracked-changes` block and keyed by the region's `text:id`.
#[derive(Clone, Debug, Eq, PartialEq)]
struct RevisionMeta {
    kind: RevisionKind,
    author: Option<String>,
    date: Option<String>,
    /// For a `text:deletion`, its deleted content flattened to plain text (the
    /// body markers only carry a point, so the content lives here). `None` for an
    /// insertion or an empty deletion.
    deleted: Option<String>,
}

/// In-progress `text:change-start`..`text:change-end` insertion range on the
/// current paragraph. `start_index` is the paragraph inline count at the open, so
/// the range's inlines can be spliced out at the close.
#[derive(Clone, Debug, Eq, PartialEq)]
struct OpenRevision {
    change_id: String,
    meta: RevisionMeta,
    start_index: usize,
}

#[derive(Clone, Debug, Eq, PartialEq)]
struct LinkDraft {
    depth: usize,
    target: Option<HyperlinkTarget>,
    inlines: Vec<InlineDraft>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
struct BookmarkDraft {
    name: String,
    paired: bool,
}

/// A bounded embedded-image `draw:frame` reference (no bytes; the packaged part
/// is referenced, not decoded).
#[derive(Clone, Debug, Eq, PartialEq)]
struct DrawingDraft {
    crop: Option<casual_doc_model::v1::CropRect>,
    horizontal_margins: [i32; 2],
    opacity: Option<u32>,
    flip_h: bool,
    flip_v: bool,
    border: Option<(RgbColor, i64)>,
    /// Safe internal package part name (the `draw:image/@xlink:href`).
    part_name: String,
    /// Content type inferred from the part-name extension.
    media_type: String,
    /// Natural width/height in EMU, when both `svg:width` and `svg:height` parse.
    width_emu: Option<i64>,
    height_emu: Option<i64>,
    /// `svg:title`/`svg:desc` alt text, if present.
    descr: Option<String>,
}

/// A bounded floating (anchored) embedded-image `draw:frame`: an image placed at
/// an absolute position rather than in the inline flow. This first increment maps
/// the common page-/paragraph-anchored offset-positioned frame; the anchor's wrap
/// defaults to `Square` (the ODF default) and text-exclusion distances, alignment
/// positioning, and the picture transforms are deferred with a finding.
#[derive(Clone, Debug, Eq, PartialEq)]
struct AnchoredDrawingDraft {
    /// Original package relationship, even when the render resource is derived.
    source_href: String,
    rotation: Option<i32>,
    crop: Option<casual_doc_model::v1::CropRect>,
    opacity: Option<u32>,
    /// Safe internal package part name (the `draw:image/@xlink:href`).
    part_name: String,
    /// Content type inferred from the part-name extension.
    media_type: String,
    /// Rendered size in EMU (mandatory on an anchor; a frame missing either
    /// dimension is not anchored).
    width_emu: i64,
    height_emu: i64,
    /// `svg:desc`/`svg:title` alt text, if present.
    descr: Option<String>,
    /// The reference edges the offsets measure from, derived from
    /// `text:anchor-type` (page → page/page, paragraph → column/paragraph).
    horizontal_rel: HorizontalAnchor,
    vertical_rel: VerticalAnchor,
    /// Absolute offsets (`svg:x`/`svg:y`) in EMU; used when the corresponding
    /// alignment below is `None` (offset positioning). Non-negative.
    horizontal_offset_emu: i64,
    vertical_offset_emu: i64,
    /// Alignment positioning from `style:horizontal-pos`/`style:vertical-pos`
    /// (`left`/`center`/`right`/…). When `Some`, the axis is aligned and the offset
    /// above is ignored; when `None`, the axis uses the offset.
    horizontal_align: Option<HorizontalAlign>,
    vertical_align: Option<VerticalAlign>,
    /// `draw:z-index` stacking order, if present.
    relative_height: Option<u32>,
    /// Text wrap (`style:wrap` + `style:run-through`) resolved from the frame's
    /// graphic style; `Square` (the ODF default) when there is none.
    wrap: WrapMode,
    behind_doc: bool,
    wrap_side: Option<casual_doc_model::v1::WrapSide>,
    allow_overlap: bool,
    /// `fo:margin-*` text-exclusion distances in EMU (0 when absent).
    wrap_top_emu: i64,
    wrap_bottom_emu: i64,
    wrap_start_emu: i64,
    wrap_end_emu: i64,
    /// Picture flip from `draw:mirror` on the frame's graphic style (mirror across
    /// the vertical / horizontal axis). `false` when absent or a deferred variant.
    flip_h: bool,
    flip_v: bool,
    /// Picture border from `fo:border` on the frame's graphic style: a solid
    /// outline (RGB color + width in EMU). `None` when absent or unrepresentable.
    border: Option<(RgbColor, i64)>,
}

/// A bounded floating (anchored) standalone shape (`draw:rect` this increment): a
/// preset rectangle with a solid fill and/or outline, positioned like an anchored
/// frame and modeled as a single-child `WordprocessingGroup`. Text bodies, groups,
/// other geometries, gradients, dashes, arrowheads, rotation, and flips are deferred.
#[derive(Clone, Debug, Eq, PartialEq)]
struct ShapeDraft {
    radial_center: Option<([u32; 2], OdfGradientKind, i32)>,
    transform: Option<String>,
    shadow: Option<casual_doc_model::v1::ShapeShadow>,
    /// The preset geometry, from the ODF element name (`draw:rect` → Rectangle,
    /// `draw:ellipse` → Ellipse, `draw:line` → Line).
    geometry: ShapeGeometry,
    horizontal_rel: HorizontalAnchor,
    vertical_rel: VerticalAnchor,
    horizontal_offset_emu: i64,
    vertical_offset_emu: i64,
    relative_height: Option<u32>,
    width_emu: i64,
    height_emu: i64,
    wrap: WrapMode,
    behind_doc: bool,
    wrap_side: Option<casual_doc_model::v1::WrapSide>,
    allow_overlap: bool,
    /// The resolved shape fill (`None` = no fill; always `None` for a line): a solid
    /// color or a two-stop gradient.
    fill: Option<Fill>,
    /// Outline color + width in EMU + optional dash preset (`None` = no outline).
    stroke: Option<ResolvedStroke>,
    /// Shape mirroring — for a `draw:line`, the two flips encode which diagonal of
    /// the bounding box the endpoints span (`flip_h` = `x1 > x2`, `flip_v` = `y1 > y2`).
    flip_h: bool,
    flip_v: bool,
}

/// One leaf shape child of a `draw:g` group, captured with its ABSOLUTE position in
/// the group's anchor frame (the bbox reduction to a group-relative offset happens at
/// build time). Mirrors `ShapeDraft` minus the anchor/wrap (which live on the group).
#[derive(Clone, Debug, Eq, PartialEq)]
struct GroupShapeDraft {
    path: Option<casual_doc_model::v1::CustomGeometry>,
    shadow: Option<casual_doc_model::v1::ShapeShadow>,
    geometry: ShapeGeometry,
    abs_x_emu: i64,
    abs_y_emu: i64,
    width_emu: i64,
    height_emu: i64,
    fill: Option<Fill>,
    stroke: Option<ResolvedStroke>,
    flip_h: bool,
    flip_v: bool,
}

/// One embedded-picture child of a `draw:g` group (a `draw:frame > draw:image`),
/// captured with its ABSOLUTE `svg:x/y/width/height` (the bbox reduction to a
/// group-relative offset happens at build time, exactly like a shape child). The
/// safe package part name + inferred media type are threaded to a per-child
/// `MediaReference` at build time (mirroring the inline-image path).
#[derive(Clone, Debug, Eq, PartialEq)]
struct GroupPictureDraft {
    opacity: Option<u32>,
    flip_h: bool,
    flip_v: bool,
    border: Option<(RgbColor, i64)>,
    abs_x_emu: i64,
    abs_y_emu: i64,
    width_emu: i64,
    height_emu: i64,
    /// Safe internal package part name (the `draw:image/@xlink:href`).
    part_name: String,
    /// Content type inferred from the part-name extension.
    media_type: String,
    /// `svg:title`/`svg:desc` alt text, if present.
    descr: Option<String>,
}

/// One child of a `draw:g`: a leaf box/line shape, an embedded picture, or a
/// NESTED `draw:g` (itself an ordered list of children). In ODF every descendant of
/// a `draw:g` carries ABSOLUTE coordinates — a nested group establishes no new
/// coordinate frame — so a nested-group draft holds only its (absolute-coord)
/// children; its bounding box and the identity transform that positions it within
/// its parent are derived at build time. Child order is the intra-group paint/z order.
#[derive(Clone, Debug, Eq, PartialEq)]
enum GroupChildDraft {
    Shape(GroupShapeDraft),
    Picture(GroupPictureDraft),
    Group(Vec<GroupChildDraft>),
}

/// A flat `draw:g` group: its floating anchor plus its ordered shape children (the
/// child order is the intra-group paint/z order and is preserved verbatim).
#[derive(Clone, Debug, Eq, PartialEq)]
struct GroupDraft {
    horizontal_rel: HorizontalAnchor,
    vertical_rel: VerticalAnchor,
    relative_height: Option<u32>,
    wrap: WrapMode,
    behind_doc: bool,
    wrap_side: Option<casual_doc_model::v1::WrapSide>,
    allow_overlap: bool,
    children: Vec<GroupChildDraft>,
}

/// A `draw:frame`'s modeled content: an inline embedded image, an inline text
/// box, or a floating (anchored) embedded image. A frame with none (or an
/// unsafe/linked image) yields `None`.
#[derive(Clone, Debug, Eq, PartialEq)]
enum FrameContent {
    Image(DrawingDraft),
    TextBox(TextBoxDraft),
    AnchoredImage(AnchoredDrawingDraft),
}

/// A bounded inline `draw:text-box` capture: its body flattened to plain text (a
/// single paragraph), mirroring the comment/TOC body capture, plus the frame's
/// natural size. Fill, border, and floating anchor are dropped for this slice.
#[derive(Clone, Debug, Eq, PartialEq)]
struct TextBoxDraft {
    appearance: Box<BoxAppearance>,
    body: String,
    /// `svg:width`/`svg:height` in EMU (the box extent), when both parse.
    width_emu: Option<i64>,
    height_emu: Option<i64>,
}

/// A bounded `office:annotation` capture: the comment metadata plus its body as
/// flattened plain text (a single paragraph). The `office:annotation-end` range
/// is dropped, so the comment is anchored as a point at the annotation position.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
struct CommentDraft {
    /// `dc:creator` text, bounded to the model's 255-byte author domain.
    author: Option<String>,
    /// `dc:date` text, bounded to the model's 64-byte date domain.
    date: Option<String>,
    /// The body paragraphs flattened to plain text (bounded); empty when the
    /// annotation carried no body text.
    body: String,
}

/// Upper bound on captured comment-body text (bytes). Mirrors the descr cap so a
/// hostile annotation cannot grow the model unboundedly; excess is dropped.
const MAX_COMMENT_BODY_BYTES: usize = MAX_DESCR_BYTES;

#[derive(Clone, Debug, Eq, PartialEq)]
struct ParagraphDraft {
    depth: usize,
    outline_level: Option<u8>,
    alignment: Option<Alignment>,
    paragraph_properties: ParagraphProperties,
    numbering: Option<ListParagraphDraft>,
    inlines: Vec<InlineDraft>,
    /// When set, the next text push starts a NEW run instead of merging into the
    /// last one. Set at `text:change-start` so inserted text does not merge into
    /// the preceding (unchanged) run, which would defeat the revision splice.
    merge_barrier: bool,
    /// The active named character-style reference (the innermost open named
    /// `text:span`'s style name); attached to text pushed while it is set.
    style_ref: Option<String>,
    /// The paragraph's own named paragraph-style reference (`text:style-name`
    /// resolving to a common `style:family="paragraph"` style). When set, the
    /// style's resolved properties live on the referenced `Style` definition
    /// rather than being flattened onto `paragraph_properties`/`alignment`.
    paragraph_style_ref: Option<String>,
    /// The resolved `style:master-page-name` of the paragraph's style chain (the
    /// page layout in force at this paragraph). Body-level only: a switch from
    /// the previous paragraph's master page starts a new section/page.
    master_page: Option<String>,
    /// The style chain resolved `fo:break-before="column"`: the paragraph opens
    /// in the next column of the enclosing multi-column section.
    page_break_after: bool,
    column_break_before: bool,
}

#[derive(Clone, Debug, Eq, PartialEq)]
enum BlockDraft {
    Paragraph(usize),
    Table(TableDraft),
    /// A `text:table-of-content` captured as a block content control; `blocks`
    /// are the flattened `text:index-body` entries (spliced from the body draft
    /// list at the TOC's close), `name` is the clamped `text:name`.
    Toc(TocDraft),
}

/// A captured `text:table-of-content`. Its level templates and recipe are
/// dropped; only the generated `text:index-body` blocks and the name survive.
#[derive(Clone, Debug, Eq, PartialEq)]
struct TocDraft {
    name: Option<String>,
    blocks: Vec<BlockDraft>,
}

/// In-progress `text:table-of-content` state on the main loop. `start_index`
/// records the body draft length at the open so the index-body blocks can be
/// spliced out at the matching `End`.
#[derive(Clone, Debug, Eq, PartialEq)]
struct OpenToc {
    depth: usize,
    name: Option<String>,
    start_index: usize,
}

/// The outermost open `text:section` on the main loop; nested sections are
/// not tracked (the model's sections are strictly sequential).
#[derive(Clone, Debug, Eq, PartialEq)]
struct OpenSection {
    depth: usize,
}

#[derive(Clone, Debug, Eq, PartialEq)]
struct TableDraft {
    name: Option<String>,
    columns: usize,
    /// Declared-column widths in twips; may be shorter than `columns`.
    column_widths: Vec<Option<i32>>,
    alignment: Option<Alignment>,
    indent_twips: Option<i32>,
    width: Option<TableWidth>,
    rows: Vec<TableRowDraft>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
struct TableRowDraft {
    header: bool,
    height: RowHeight,
    slots: Vec<TableSlotDraft>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
// The `Cell` payload is larger than `Covered`, but these drafts are short-lived
// per-row scratch, not a bulk-stored structure, so boxing would only add
// indirection.
#[allow(clippy::large_enum_variant)]
enum TableSlotDraft {
    Cell(TableCellDraft),
    Covered(Option<String>),
}

#[derive(Clone, Debug, Eq, PartialEq)]
struct TableCellDraft {
    style_name: Option<String>,
    column_span: u32,
    row_span: u32,
    shading_fill: Option<RgbColor>,
    vertical_alignment: Option<CellVerticalAlignment>,
    borders: TableBorders,
    margins: CellMargins,
    blocks: Vec<BlockDraft>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
struct NoteDraft {
    kind: NoteKind,
    blocks: Vec<BlockDraft>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
struct SuspendedInlineContext {
    paragraph: ParagraphDraft,
    active_link: Option<LinkDraft>,
    active_run_properties: RunProperties,
    open_spans: Vec<OpenSpan>,
    open_lists: Vec<OpenList>,
    open_list_items: Vec<OpenListItem>,
    open_bookmarks: BTreeMap<String, usize>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
struct OpenNote {
    depth: usize,
    body_depth: Option<usize>,
    body_seen: bool,
    citation_depth: Option<usize>,
    citation_has_text: bool,
    kind: NoteKind,
    blocks: Vec<BlockDraft>,
    table_stack_len: usize,
    outer: SuspendedInlineContext,
}

#[derive(Clone, Debug, Eq, PartialEq)]
struct OpenTable {
    depth: usize,
    name: Option<String>,
    columns: usize,
    alignment: Option<Alignment>,
    indent_twips: Option<i32>,
    width: Option<TableWidth>,
    /// Per-declared-column width in twips (from each `table:table-column`'s style,
    /// `number-columns-repeated` expanded). Shorter than `columns` when rows imply
    /// extra columns; those trailing columns have no width.
    column_widths: Vec<Option<i32>>,
    rows: Vec<TableRowDraft>,
    row_container_depth: Option<usize>,
    row_container_header: bool,
    current_row: Option<OpenTableRow>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
struct OpenTableRow {
    depth: usize,
    repeat: usize,
    header: bool,
    height: RowHeight,
    slots: Vec<TableSlotDraft>,
    current_cell: Option<OpenTableCell>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
struct OpenTableCell {
    depth: usize,
    repeat: usize,
    style_name: Option<String>,
    column_span: u32,
    row_span: u32,
    shading_fill: Option<RgbColor>,
    vertical_alignment: Option<CellVerticalAlignment>,
    borders: TableBorders,
    margins: CellMargins,
    blocks: Vec<BlockDraft>,
}

type TableCoordinate = (usize, usize);
type TableOwners = BTreeMap<TableCoordinate, TableCoordinate>;

#[derive(Clone, Debug, Eq, PartialEq)]
struct ListParagraphDraft {
    sync_label: Option<String>,
    instance: usize,
    level: u8,
    style_name: Option<String>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
struct OpenList {
    depth: usize,
    instance: usize,
    level: u8,
    style_name: Option<String>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
struct OpenListItem {
    depth: usize,
    first_paragraph: bool,
}

impl ParagraphDraft {
    fn push_text(&mut self, value: &str, properties: &RunProperties) {
        if value.is_empty() {
            return;
        }
        let style_ref = self.style_ref.clone();
        if self.merge_barrier {
            self.merge_barrier = false;
            self.inlines.push(InlineDraft::Text {
                text: value.to_owned(),
                properties: Box::new(properties.clone()),
                style_ref,
            });
            return;
        }
        push_text_draft(&mut self.inlines, value, properties, style_ref.as_deref());
    }
}

fn push_text_draft(
    inlines: &mut Vec<InlineDraft>,
    value: &str,
    properties: &RunProperties,
    style_ref: Option<&str>,
) {
    if value.is_empty() {
        return;
    }
    if let Some(InlineDraft::Text {
        text: previous,
        properties: previous_properties,
        style_ref: previous_ref,
    }) = inlines.last_mut()
        && previous_properties.as_ref() == properties
        && previous_ref.as_deref() == style_ref
    {
        previous.push_str(value);
    } else {
        inlines.push(InlineDraft::Text {
            text: value.to_owned(),
            properties: Box::new(properties.clone()),
            style_ref: style_ref.map(str::to_owned),
        });
    }
}

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
enum StyleFamily {
    Paragraph,
    Text,
    TableColumn,
    TableCell,
    TableRow,
    Table,
    Graphic,
    Section,
    DrawingPage,
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
struct OdfStyle {
    theme_color: Option<casual_doc_model::v1::ThemeColorRef>,
    effects: GraphicEffects,
    default_tab_stop: Option<i32>,
    auto_hyphenation: Option<bool>,
    consecutive_hyphen_limit: Option<i32>,
    hyphenation_zone: Option<i32>,
    no_cap_hyphenation: Option<bool>,
    display_name: Option<String>,
    list_style: Option<String>,
    linked_style: Option<String>,
    next_style: Option<String>,
    explicit_tabs: bool,
    horizontal_ltr: Option<bool>,
    physical_alignment: bool,
    family: Option<StyleFamily>,
    parent: Option<String>,
    /// True when this style came from the common `office:styles` (a named style a
    /// user can apply), as opposed to a producer-generated `office:automatic-style`.
    /// A referenced named text style is preserved as a `Style` identity rather than
    /// flattened into direct run properties.
    named: bool,
    /// The name under which this style is registered (its `style:name`), so a
    /// referenced named style can be re-emitted by name.
    style_name: Option<String>,
    alignment: Option<Alignment>,
    run_properties: RunProperties,
    /// A style:font-name alias resolved through font-face-decls before inheritance.
    font_hints: [font_names::Hints; 3],
    font_face_name: Option<String>,
    complex_face: Option<String>,
    asian_face: Option<String>,
    /// The supported paragraph-formatting subset (indent, spacing, keeps, break);
    /// `alignment` above stays separate for the existing cascade.
    paragraph_properties: ParagraphProperties,
    /// `style:master-page-name` for a `paragraph` style: switching to a different
    /// master page at a paragraph starts a new page under that page layout. ODF
    /// resolves it through the style chain, so it cascades like the flags below.
    master_page_name: Option<String>,
    /// `fo:break-before="column"` for a `paragraph` style: the paragraph starts
    /// in the next column of the enclosing multi-column section. Tri-state so an
    /// explicit `auto`/`none` cancels an inherited column break.
    page_break_after: Option<bool>,
    column_break_before: Option<bool>,
    /// `style:column-width` for a `table-column` style, in twips.
    column_width_twips: Option<i32>,
    /// `fo:background-color` (cell shading fill) for a `table-cell` style.
    cell_shading_fill: Option<RgbColor>,
    /// `style:vertical-align` for a `table-cell` style.
    cell_vertical_alignment: Option<CellVerticalAlignment>,
    /// `fo:border[-edge]` edges for a `table-cell` style.
    cell_borders: TableBorders,
    /// `fo:padding[-edge]` cell content margins for a `table-cell` style, twips.
    cell_margins: CellMargins,
    /// `style:row-height`/`style:min-row-height` for a `table-row` style.
    row_height: RowHeight,
    explicit_row_height: bool,
    /// `table:align` for a `table` style.
    table_alignment: Option<Alignment>,
    table_indent_twips: Option<i32>,
    /// `style:width`/`style:rel-width` for a `table` style.
    table_width: Option<TableWidth>,
    /// `style:wrap` for a `graphic` style (a floating frame's text wrap).
    graphic_wrap: Option<String>,
    /// `style:run-through` for a `graphic` style (the float's z-band).
    graphic_run_through: Option<String>,
    /// `fo:margin-*` text-exclusion distances for a `graphic` style, in EMU.
    graphic_margin_top: Option<i64>,
    graphic_margin_bottom: Option<i64>,
    graphic_margin_left: Option<i64>,
    graphic_margin_right: Option<i64>,
    /// `draw:fill` for a shape's `graphic` style (`solid`/`none`/…).
    graphic_fill: Option<String>,
    /// `draw:fill-color` (a solid shape fill), resolved to RGB.
    graphic_fill_color: Option<RgbColor>,
    /// `draw:fill-gradient-name` (a gradient shape fill), the referenced
    /// `<draw:gradient>` definition name, resolved against the gradient catalog.
    graphic_fill_gradient_name: Option<String>,
    /// `draw:stroke` for a shape outline (`solid`/`none`/…).
    graphic_stroke: Option<String>,
    /// `svg:stroke-color` (the outline color), resolved to RGB.
    graphic_stroke_color: Option<RgbColor>,
    /// `svg:stroke-width` (the outline width) in EMU.
    graphic_stroke_width: Option<i64>,
    /// `draw:stroke-dash` (a dashed outline's named `<draw:stroke-dash>` definition),
    /// resolved against the dash catalog only when `draw:stroke="dash"`.
    graphic_stroke_dash_name: Option<String>,
    /// `style:horizontal-pos`/`style:vertical-pos` for a floating frame's anchor
    /// (`left`/`center`/`right`/`from-left`/`top`/`middle`/`bottom`/`from-top`/…),
    /// retained verbatim; an alignment keyword selects alignment positioning.
    graphic_anchor: Option<String>,
    graphic_x: Option<i64>,
    graphic_y: Option<i64>,
    graphic_horizontal_pos: Option<String>,
    graphic_vertical_pos: Option<String>,
    /// `style:horizontal-rel`/`style:vertical-rel` for a floating frame's anchor
    /// (`page`/`page-content`/`paragraph`/`char`/…), retained verbatim. When present
    /// they pin the model's per-axis reference precisely; when absent the reference
    /// falls back to the `text:anchor-type` derivation.
    graphic_horizontal_rel: Option<String>,
    graphic_vertical_rel: Option<String>,
    /// `draw:mirror` for a floating image's graphic style: the picture flip
    /// (`horizontal`/`vertical`/`horizontal vertical`). Retained verbatim; only the
    /// plain axis tokens map to the model's flip pair, the page-parity variants
    /// (`horizontal-on-even`/`-odd`) degrade with a finding.
    graphic_clip: Option<[i64; 4]>,
    graphic_mirror: Option<String>,
    /// `fo:border` for a floating image's graphic style, parsed to a solid outline
    /// (RGB color + width in EMU). Only a solid, colored border round-trips; a
    /// non-solid or color-less border degrades to none with a finding.
    graphic_border: Option<(RgbColor, i64)>,
    explicit_graphic_border: bool,
}

#[derive(Clone, Debug, Eq, PartialEq)]
struct OpenStyle {
    in_paragraph_properties: bool,
    in_tab_stops: bool,
    depth: usize,
    name: String,
    style: OdfStyle,
    /// A `style:default-style` (family-wide default) rather than a named style.
    is_default: bool,
}

#[derive(Clone, Debug, Eq, PartialEq)]
struct OdfListLevel {
    sync: bool,
    faces: [Option<String>; 3],
    label_style: Option<String>,
    run: Option<RunProperties>,
    paragraph: Option<ParagraphProperties>,
    suffix: LevelSuffix,
    level: u8,
    num_fmt: NumberFormat,
    lvl_text: String,
    start: u16,
}

#[derive(Clone, Debug, Eq, PartialEq)]
struct OpenListStyle {
    outline: bool,
    current_level: Option<u8>,
    in_properties: bool,
    depth: usize,
    name: String,
    levels: BTreeMap<u8, OdfListLevel>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
struct OpenSpan {
    depth: usize,
    previous_properties: RunProperties,
    previous_style_ref: Option<String>,
}

#[derive(Debug)]
struct Reporter {
    revision_ids: BTreeMap<(String, String, String), u32>,
    hyphenation_options: BTreeMap<(String, String), String>,
    counts: BTreeMap<(String, ModelOutcome, RetentionOutcome), u32>,
    overflow: u32,
    max_features: usize,
}

impl Reporter {
    fn new(max_features: usize) -> Self {
        Self {
            revision_ids: BTreeMap::new(),
            hyphenation_options: BTreeMap::new(),
            counts: BTreeMap::new(),
            overflow: 0,
            max_features,
        }
    }

    fn report(&mut self, feature: String, outcome: ModelOutcome) {
        self.report_with_retention(feature, outcome, RetentionOutcome::NotRetained);
    }

    fn report_with_retention(
        &mut self,
        feature: String,
        outcome: ModelOutcome,
        retention: RetentionOutcome,
    ) {
        let key = (feature, outcome, retention);
        if let Some(count) = self.counts.get_mut(&key) {
            *count = count.saturating_add(1);
        } else if self.counts.len() < self.max_features {
            self.counts.insert(key, 1);
        } else {
            self.overflow = self.overflow.saturating_add(1);
        }
    }

    fn finish(self) -> CompatibilityReport {
        let mut entries = self
            .counts
            .into_iter()
            .map(
                |((feature, model_outcome, retention_outcome), occurrences)| CompatibilityEntry {
                    feature,
                    occurrences,
                    model_outcome,
                    retention_outcome,
                },
            )
            .collect::<Vec<_>>();
        if self.overflow != 0 {
            entries.push(CompatibilityEntry {
                feature: "odf.report.overflow".to_owned(),
                occurrences: self.overflow,
                model_outcome: ModelOutcome::Omitted,
                retention_outcome: RetentionOutcome::NotRetained,
            });
        }
        entries.sort_by(|left, right| {
            left.feature
                .cmp(&right.feature)
                .then_with(|| left.model_outcome.cmp(&right.model_outcome))
                .then_with(|| left.retention_outcome.cmp(&right.retention_outcome))
        });
        CompatibilityReport { entries }
    }
}

type AutomaticStyles = BTreeMap<(StyleFamily, String), OdfStyle>;
type ListStyles = BTreeMap<String, BTreeMap<u8, OdfListLevel>>;
/// Family-wide `style:default-style` properties keyed by family.
type DefaultStyles = BTreeMap<StyleFamily, OdfStyle>;
/// Named `<draw:gradient>` definitions (`draw:name` → geometry), collected from
/// both `office:styles` (styles.xml) and `office:automatic-styles` (content.xml).
type Gradients = BTreeMap<String, OdfGradient>;

#[derive(Clone, Debug, Eq, PartialEq)]
struct OdfGradient {
    center: [u32; 2],
    intensity: [u32; 2],
    kind: OdfGradientKind,
    start_color: RgbColor,
    end_color: RgbColor,
    angle: i32,
    border: u32,
    stops: Vec<(i32, RgbColor)>,
    invalid_stops: bool,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum OdfGradientKind {
    Linear,
    Axial,
    Radial,
    Ellipsoid,
    Rectangular,
    Square,
}

/// Named `<draw:stroke-dash>` definitions (`draw:name` → geometry), collected from
/// both `office:styles` (styles.xml) and `office:automatic-styles` (content.xml).
type DashDefs = BTreeMap<String, OdfDashDef>;

/// A parsed `<draw:stroke-dash>` definition: the dots/gaps geometry a graphic style's
/// `draw:stroke="dash"` references. Recognized back to a model [`DashStyle`] preset at
/// resolution (exact match against the canonical table, else a coarse heuristic).
/// Lengths are EMU; an absent `draw:dots2`/length defaults to 0.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
struct OdfDashDef {
    /// `draw:style`: `true` → `"round"` (dots), `false` → `"rect"`/other (dashes).
    round: bool,
    dots1: u32,
    dots1_len_emu: i64,
    dots2: u32,
    dots2_len_emu: i64,
    distance_emu: i64,
}

/// The canonical `<draw:stroke-dash>` geometry synthesized for a model [`DashStyle`],
/// shared by export (forward synthesis) and import (reverse recognition) so the
/// model→def→re-import→model closure holds by construction. Lengths are EMU, chosen
/// as exact multiples of 36 (= 0.0001cm) so `emu_to_cm`→`parse_emu` round-trips
/// losslessly and the reverse match is exact.
pub(crate) struct DashCanonical {
    /// `draw:style`: `true` → `"round"` (a dot pattern), `false` → `"rect"` (dashes).
    pub round: bool,
    pub dots1: u32,
    pub dots1_len_emu: i64,
    pub dots2: u32,
    pub dots2_len_emu: i64,
    pub distance_emu: i64,
}

// Canonical dash lengths/gaps (EMU, all multiples of 36 for lossless cm round-trip).
const DASH_DOT_LEN: i64 = 36_000; // 0.1cm — a short dot
const DASH_MID_LEN: i64 = 144_000; // 0.4cm — a dash
const DASH_LONG_LEN: i64 = 288_000; // 0.8cm — a long dash
const DASH_GAP: i64 = 108_000; // 0.3cm — the standard gap
const DASH_SYS_GAP: i64 = 72_000; // 0.2cm — the tighter "system" gap

/// Maps a model [`DashStyle`] preset to its canonical `<draw:stroke-dash>` geometry,
/// or `None` for `Solid` (a solid stroke carries no dash definition). Every non-solid
/// preset yields a DISTINCT geometry tuple, so [`dash_style_from_def`] recovers the
/// exact preset on re-import. The "system" variants reuse the same dot/dash lengths as
/// their non-system twins but a tighter distance, keeping each tuple unique.
pub(crate) fn dash_canonical(style: DashStyle) -> Option<DashCanonical> {
    let make = |round, dots1, dots1_len_emu, dots2, dots2_len_emu, distance_emu| {
        Some(DashCanonical {
            round,
            dots1,
            dots1_len_emu,
            dots2,
            dots2_len_emu,
            distance_emu,
        })
    };
    match style {
        DashStyle::Solid => None,
        DashStyle::Dot => make(true, 1, DASH_DOT_LEN, 0, 0, DASH_GAP),
        DashStyle::Dash => make(false, 1, DASH_MID_LEN, 0, 0, DASH_GAP),
        DashStyle::LargeDash => make(false, 1, DASH_LONG_LEN, 0, 0, DASH_GAP),
        DashStyle::DashDot => make(false, 1, DASH_MID_LEN, 1, DASH_DOT_LEN, DASH_GAP),
        DashStyle::LargeDashDot => make(false, 1, DASH_LONG_LEN, 1, DASH_DOT_LEN, DASH_GAP),
        DashStyle::LargeDashDotDot => make(false, 1, DASH_LONG_LEN, 2, DASH_DOT_LEN, DASH_GAP),
        DashStyle::SystemDash => make(false, 1, DASH_MID_LEN, 0, 0, DASH_SYS_GAP),
        DashStyle::SystemDot => make(true, 1, DASH_DOT_LEN, 0, 0, DASH_SYS_GAP),
        DashStyle::SystemDashDot => make(false, 1, DASH_MID_LEN, 1, DASH_DOT_LEN, DASH_SYS_GAP),
        DashStyle::SystemDashDotDot => make(false, 1, DASH_MID_LEN, 2, DASH_DOT_LEN, DASH_SYS_GAP),
    }
}

/// Every non-solid model [`DashStyle`], for the exact-match reverse recognition below.
const NON_SOLID_DASH_STYLES: [DashStyle; 10] = [
    DashStyle::Dot,
    DashStyle::Dash,
    DashStyle::LargeDash,
    DashStyle::DashDot,
    DashStyle::LargeDashDot,
    DashStyle::LargeDashDotDot,
    DashStyle::SystemDash,
    DashStyle::SystemDot,
    DashStyle::SystemDashDot,
    DashStyle::SystemDashDotDot,
];

/// Recognizes a parsed `<draw:stroke-dash>` back to a model [`DashStyle`]. An EXACT
/// match against a preset's canonical geometry wins (guaranteeing the
/// model→def→re-import→model closure); otherwise a coarse heuristic classifies a
/// foreign producer's dash: a two-part pattern (`dots2 > 0`) → `DashDot`, a short
/// single dot → `Dot`, anything longer → `Dash`. The heuristic is best-effort (a first
/// import), never relied on for the closure.
fn dash_style_from_def(def: &OdfDashDef) -> DashStyle {
    for style in NON_SOLID_DASH_STYLES {
        let matches = dash_canonical(style).is_some_and(|canonical| {
            canonical.round == def.round
                && canonical.dots1 == def.dots1
                && canonical.dots1_len_emu == def.dots1_len_emu
                && canonical.dots2 == def.dots2
                && canonical.dots2_len_emu == def.dots2_len_emu
                && canonical.distance_emu == def.distance_emu
        });
        if matches {
            return style;
        }
    }
    if def.dots2 > 0 {
        DashStyle::DashDot
    } else if def.dots1_len_emu <= DASH_DOT_LEN {
        DashStyle::Dot
    } else {
        DashStyle::Dash
    }
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
struct StyleCatalog {
    palette: Option<casual_doc_model::v1::ColorScheme>,
    notes: NoteSettings,
    fonts: BTreeMap<String, casual_doc_model::v1::FontDescriptor>,
    automatic: AutomaticStyles,
    lists: ListStyles,
    defaults: DefaultStyles,
    gradients: Gradients,
    dashes: DashDefs,
}

#[allow(clippy::too_many_arguments)]
fn parse_style_catalog(
    content: &[u8],
    styles_part: Option<&[u8]>,
    expected_version: OdfVersion,
    limits: OdfImportLimits,
    cancellation: &CancellationToken,
    reporter: &mut Reporter,
) -> Result<StyleCatalog, OdfError> {
    let mut catalog = if let Some(styles_part) = styles_part {
        parse_style_document(
            styles_part,
            b"document-styles",
            true,
            expected_version,
            limits,
            cancellation,
            reporter,
        )?
    } else {
        StyleCatalog::default()
    };
    let mut content_styles = parse_style_document(
        content,
        b"document-content",
        false,
        expected_version,
        limits,
        cancellation,
        reporter,
    )?;
    // XML parts can bind the same face alias to different families.
    // Resolve each catalog in its own scope before inheriting across parts.
    font_names::resolve(&mut catalog, &mut content_styles, content, styles_part)?;
    for (key, style) in content_styles.automatic {
        if catalog.automatic.insert(key, style).is_some() {
            reporter.report("odf.style.shadowed".to_owned(), ModelOutcome::Degraded);
        }
    }
    for (name, list_style) in content_styles.lists {
        if catalog.lists.insert(name, list_style).is_some() {
            reporter.report("odf.list-style.shadowed".to_owned(), ModelOutcome::Degraded);
        }
    }
    for (name, gradient) in content_styles.gradients {
        if catalog.gradients.insert(name, gradient).is_some() {
            reporter.report(
                "odf.draw.gradient-shadowed".to_owned(),
                ModelOutcome::Degraded,
            );
        }
    }
    for (name, dash) in content_styles.dashes {
        if catalog.dashes.insert(name, dash).is_some() {
            reporter.report(
                "odf.draw.stroke-dash-shadowed".to_owned(),
                ModelOutcome::Degraded,
            );
        }
    }
    // `style:default-style` only appears in the common `office:styles`, i.e. the
    // styles.xml part, so the styles-part parse is the sole source; merge
    // defensively in case a content default ever appears.
    for (family, default) in content_styles.defaults {
        catalog.defaults.entry(family).or_insert(default);
    }
    for style in catalog.automatic.values_mut().chain(catalog.defaults.values_mut()) {
        if let Some(slot) = style.theme_color.take() {
            if catalog.palette.is_some() {
                style.run_properties.color = Some(Color::Theme(casual_doc_model::v1::ThemeColor {
                    slot, theme_tint: None, theme_shade: None,
                }));
            } else {
                reporter.report("odf.theme.missing-palette".into(), ModelOutcome::Degraded);
            }
        }
    }
    if let Some(default) = catalog.defaults.get_mut(&StyleFamily::Paragraph) {
        resolve_physical_alignment(default, reporter);
        for style in catalog.automatic.values_mut() {
            if style.family == Some(StyleFamily::Paragraph) && style.parent.is_none() {
                style.horizontal_ltr = style.horizontal_ltr.or(default.horizontal_ltr);
            }
        }
    }
    catalog.automatic = resolve_style_inheritance(&catalog.automatic, limits, reporter)?;
    font_names::apply_hints(&mut catalog, reporter);
    Ok(catalog)
}

#[allow(clippy::too_many_arguments)]
fn parse_style_document(
    bytes: &[u8],
    expected_root: &[u8],
    include_common_styles: bool,
    expected_version: OdfVersion,
    limits: OdfImportLimits,
    cancellation: &CancellationToken,
    reporter: &mut Reporter,
) -> Result<StyleCatalog, OdfError> {
    let mut reader = NsReader::from_reader(bytes);
    reader
        .resolver_mut()
        .set_max_declarations_per_element(MAX_NAMESPACE_DECLARATIONS_PER_ELEMENT);
    let mut buffer = Vec::new();
    let mut depth = 0_usize;
    let mut elements = 0_usize;
    let mut attributes = 0_usize;
    let mut attribute_bytes = 0_usize;
    let mut style_container_depth = None;
    let mut automatic_seen = false;
    let mut common_seen = false;
    let mut root_seen = false;
    let mut root_closed = false;
    let mut open_style: Option<OpenStyle> = None;
    let mut open_list_style: Option<OpenListStyle> = None;
    let mut styles = AutomaticStyles::new();
    let mut list_styles = ListStyles::new();
    let mut defaults = DefaultStyles::new();
    let mut note_settings = NoteSettings::default();
    let mut palette = loext_theme::Palette::default();
    let mut gradients = Gradients::new();
    let mut active_gradient = None;
    let mut dashes = DashDefs::new();
    let mut common_container = false;
    let mut page_layout = false;
    let mut page_properties = false;

    loop {
        check_cancelled(cancellation)?;
        let event = reader
            .read_event_into(&mut buffer)
            .map_err(|_| OdfError::MalformedContent)?;
        match event {
            Event::Eof => break,
            Event::DocType(_) => return Err(OdfError::MalformedContent),
            Event::Start(element) => {
                depth = depth.checked_add(1).ok_or(OdfError::MalformedContent)?;
                enforce("odf_content_xml_depth", depth, limits.max_xml_depth)?;
                elements = checked_increment(elements)?;
                enforce(
                    "odf_content_xml_elements",
                    elements,
                    limits.max_xml_elements,
                )?;
                validate_name(&element, limits)?;
                let name = resolved_name(&reader, &element);
                if depth == 3 {
                    page_layout = name.namespace == NamespaceKind::Style
                        && matches!(name.local.as_slice(), b"page-layout" | b"default-page-layout");
                } else if depth == 4 {
                    page_properties = page_layout && is_name(&name, NamespaceKind::Style, b"page-layout-properties");
                }
                if is_active(&name) {
                    // Style catalog is a count-only pass: report the active
                    // content and let it fall through to be counted, never
                    // modeled. (The body pass drops the subtree wholesale.)
                    reporter.report(ACTIVE_CONTENT_FINDING.to_owned(), ModelOutcome::Degraded);
                }
                if depth == 1 {
                    if root_seen
                        || root_closed
                        || !is_name(&name, NamespaceKind::Office, expected_root)
                    {
                        return Err(OdfError::MalformedContent);
                    }
                    root_seen = true;
                    if read_version(
                        &reader,
                        &element,
                        &mut attributes,
                        &mut attribute_bytes,
                        limits,
                        reporter,
                    )? != expected_version
                    {
                        return Err(OdfError::ManifestMismatch);
                    }
                } else if depth == 2 && is_name(&name, NamespaceKind::Office, b"automatic-styles") {
                    if automatic_seen {
                        return Err(OdfError::MalformedContent);
                    }
                    automatic_seen = true;
                    style_container_depth = Some(depth);
                    common_container = false;
                    count_attributes_only(&element, &mut attributes, &mut attribute_bytes, limits)?;
                } else if depth == 2
                    && include_common_styles
                    && is_name(&name, NamespaceKind::Office, b"styles")
                {
                    if common_seen {
                        return Err(OdfError::MalformedContent);
                    }
                    common_seen = true;
                    style_container_depth = Some(depth);
                    common_container = true;
                    count_attributes_only(&element, &mut attributes, &mut attribute_bytes, limits)?;
                } else if style_container_depth.is_some() {
                    process_style_element(
                        &reader,
                        &element,
                        &name,
                        depth,
                        limits,
                        &mut attributes,
                        &mut attribute_bytes,
                        &mut open_style,
                        &mut styles,
                        &mut defaults,
                        &mut open_list_style,
                        &mut list_styles,
                        &mut gradients,
                        &mut active_gradient,
                        &mut dashes,
                        &mut note_settings,
                        &mut palette,
                        page_properties,
                        common_container,
                        false,
                        reporter,
                    )?;
                } else {
                    count_attributes_only(&element, &mut attributes, &mut attribute_bytes, limits)?;
                }
            }
            Event::Empty(element) => {
                elements = checked_increment(elements)?;
                enforce(
                    "odf_content_xml_elements",
                    elements,
                    limits.max_xml_elements,
                )?;
                validate_name(&element, limits)?;
                let name = resolved_name(&reader, &element);
                if is_active(&name) && !is_name(&name, NamespaceKind::Office, b"scripts") {
                    reporter.report(ACTIVE_CONTENT_FINDING.to_owned(), ModelOutcome::Degraded);
                }
                let event_depth = depth.checked_add(1).ok_or(OdfError::MalformedContent)?;
                if event_depth == 1 {
                    return Err(OdfError::MalformedContent);
                } else if event_depth == 2
                    && is_name(&name, NamespaceKind::Office, b"automatic-styles")
                {
                    if automatic_seen {
                        return Err(OdfError::MalformedContent);
                    }
                    automatic_seen = true;
                    count_attributes_only(&element, &mut attributes, &mut attribute_bytes, limits)?;
                } else if event_depth == 2
                    && include_common_styles
                    && is_name(&name, NamespaceKind::Office, b"styles")
                {
                    if common_seen {
                        return Err(OdfError::MalformedContent);
                    }
                    common_seen = true;
                    count_attributes_only(&element, &mut attributes, &mut attribute_bytes, limits)?;
                } else if style_container_depth.is_some() {
                    process_style_element(
                        &reader,
                        &element,
                        &name,
                        event_depth,
                        limits,
                        &mut attributes,
                        &mut attribute_bytes,
                        &mut open_style,
                        &mut styles,
                        &mut defaults,
                        &mut open_list_style,
                        &mut list_styles,
                        &mut gradients,
                        &mut active_gradient,
                        &mut dashes,
                        &mut note_settings,
                        &mut palette,
                        page_properties,
                        common_container,
                        true,
                        reporter,
                    )?;
                } else {
                    count_attributes_only(&element, &mut attributes, &mut attribute_bytes, limits)?;
                }
            }
            Event::End(element) => {
                if depth == 4 { palette.colors = false; }
                if depth == 3 { palette.active = false; }
                if let Some(list) = open_list_style.as_mut() {
                    if depth == list.depth + 1 {
                        list.current_level = None;
                    } else if depth == list.depth + 2 {
                        list.in_properties = false;
                    }
                }
                if let Some(style) = open_style.as_mut() {
                    if depth == style.depth + 2 {
                        style.in_tab_stops = false;
                    } else if depth == style.depth + 1 {
                        style.in_paragraph_properties = false;
                    }
                }
                if open_style
                    .as_ref()
                    .is_some_and(|style: &OpenStyle| style.depth == depth)
                {
                    finish_style(&mut open_style, &mut styles, &mut defaults, reporter)?;
                }
                if open_list_style
                    .as_ref()
                    .is_some_and(|style: &OpenListStyle| style.depth == depth)
                {
                    finish_list_style(&mut open_list_style, &mut list_styles)?;
                }
                if style_container_depth == Some(depth) {
                    style_container_depth = None;
                    common_container = false;
                }
                if depth == 1 {
                    if element.local_name().as_ref() != expected_root {
                        return Err(OdfError::MalformedContent);
                    }
                    root_closed = true;
                }
                depth = depth.checked_sub(1).ok_or(OdfError::MalformedContent)?;
            }
            Event::Text(text) if style_container_depth.is_some() => {
                let decoded = text.decode().map_err(|_| OdfError::MalformedContent)?;
                let value = quick_xml::escape::unescape(&decoded)
                    .map_err(|_| OdfError::MalformedContent)?;
                if !value.trim().is_empty() {
                    return Err(OdfError::MalformedContent);
                }
            }
            Event::CData(text) => {
                let non_whitespace = !text
                    .decode()
                    .map_err(|_| OdfError::MalformedContent)?
                    .trim()
                    .is_empty();
                if style_container_depth.is_some() && non_whitespace {
                    return Err(OdfError::MalformedContent);
                }
            }
            _ => {}
        }
        buffer.clear();
    }
    if !root_seen
        || !root_closed
        || depth != 0
        || style_container_depth.is_some()
        || open_style.is_some()
        || open_list_style.is_some()
    {
        return Err(OdfError::MalformedContent);
    }
    Ok(StyleCatalog {
        palette: palette.finish(reporter),
        notes: note_settings,
        fonts: BTreeMap::new(),
        automatic: styles,
        lists: list_styles,
        defaults,
        gradients,
        dashes,
    })
}

// Resolve after inheritance so a child can use the parent's writing mode.
// Physical alignment cannot be represented in the logical model for RTL or
// vertical text. Keep those cases visible in the compatibility report.
fn resolve_physical_alignment(style: &mut OdfStyle, reporter: &mut Reporter) {
    if style.physical_alignment && style.horizontal_ltr == Some(false) {
        style.alignment = None;
        style.physical_alignment = false;
        reporter.report("odf.attribute.fo.text-align".to_owned(), ModelOutcome::Degraded);
    }
}

fn resolve_style_inheritance(
    raw: &AutomaticStyles,
    limits: OdfImportLimits,
    reporter: &mut Reporter,
) -> Result<AutomaticStyles, OdfError> {
    let mut resolved = AutomaticStyles::new();
    let mut visiting = BTreeSet::new();
    for key in raw.keys() {
        resolve_style(key, raw, &mut resolved, &mut visiting, 0, limits, reporter)?;
    }
    Ok(resolved)
}

#[allow(clippy::too_many_arguments)]
fn resolve_style(
    key: &(StyleFamily, String),
    raw: &AutomaticStyles,
    resolved: &mut AutomaticStyles,
    visiting: &mut BTreeSet<(StyleFamily, String)>,
    depth: usize,
    limits: OdfImportLimits,
    reporter: &mut Reporter,
) -> Result<OdfStyle, OdfError> {
    if let Some(style) = resolved.get(key) {
        return Ok(style.clone());
    }
    enforce("odf_style_inheritance_depth", depth, limits.max_xml_depth)?;
    let mut style = raw.get(key).cloned().ok_or(OdfError::MalformedContent)?;
    if !visiting.insert(key.clone()) {
        reporter.report(
            "odf.style.inheritance-cycle".to_owned(),
            ModelOutcome::Degraded,
        );
        style.parent = None;
        return Ok(style);
    }
    if let Some(parent_name) = style.parent.clone() {
        let parent_key = (key.0, parent_name);
        if raw.contains_key(&parent_key) {
            let mut inherited = resolve_style(
                &parent_key,
                raw,
                resolved,
                visiting,
                depth + 1,
                limits,
                reporter,
            )?;
            inherited.horizontal_ltr = style.horizontal_ltr.or(inherited.horizontal_ltr);
            if style.alignment.is_some() {
                inherited.physical_alignment = style.physical_alignment;
                inherited.alignment = style.alignment;
            }
            if style.explicit_tabs {
                inherited.explicit_tabs = true;
                inherited.paragraph_properties.tabs.clone_from(&style.paragraph_properties.tabs);
            }
            inherited.font_hints.clone_from(&style.font_hints);
            merge_run_properties(&mut inherited.run_properties, &style.run_properties);
            merge_paragraph_properties(
                &mut inherited.paragraph_properties,
                &style.paragraph_properties,
            );
            // Table-family direct-formatting fields also cascade child-over-parent
            // (a child's set value wins), so an inheriting table-column/cell/row
            // style keeps its own property instead of silently losing it.
            if style.table_indent_twips.is_some() {
                inherited.table_indent_twips = style.table_indent_twips;
            }
            if style.column_width_twips.is_some() {
                inherited.column_width_twips = style.column_width_twips;
            }
            // The paragraph-level section controls cascade child-over-parent too:
            // a child keeps its own master page / column break, and otherwise
            // inherits the parent's (ODF resolves both through the chain).
            if style.master_page_name.is_some() {
                inherited.master_page_name = style.master_page_name.clone();
            }
            if style.page_break_after.is_some() {
                inherited.page_break_after = style.page_break_after;
            }
            if style.column_break_before.is_some() {
                inherited.column_break_before = style.column_break_before;
            }
            if style.cell_shading_fill.is_some() {
                inherited.cell_shading_fill = style.cell_shading_fill;
            }
            if style.cell_vertical_alignment.is_some() {
                inherited.cell_vertical_alignment = style.cell_vertical_alignment;
            }
            if style.cell_borders != TableBorders::default() {
                inherited.cell_borders = style.cell_borders.clone();
            }
            // Cascade each padding edge independently so a child's one-sided
            // `fo:padding-left` does not drop a parent's other edges.
            if style.cell_margins.top_twips.is_some() {
                inherited.cell_margins.top_twips = style.cell_margins.top_twips;
            }
            if style.cell_margins.start_twips.is_some() {
                inherited.cell_margins.start_twips = style.cell_margins.start_twips;
            }
            if style.cell_margins.bottom_twips.is_some() {
                inherited.cell_margins.bottom_twips = style.cell_margins.bottom_twips;
            }
            if style.cell_margins.end_twips.is_some() {
                inherited.cell_margins.end_twips = style.cell_margins.end_twips;
            }
            if style.explicit_row_height {
                inherited.row_height = style.row_height;
            }
            // Graphic-family fields cascade child-over-parent the same way, so an
            // inheriting graphic style (e.g. a `fr1` with `parent-style-name`) keeps
            // its own wrap/run-through/margins instead of the parent's.
            if style.graphic_wrap.is_some() {
                inherited.graphic_wrap = style.graphic_wrap.clone();
            }
            if style.graphic_run_through.is_some() {
                inherited.graphic_run_through = style.graphic_run_through.clone();
            }
            if style.graphic_margin_top.is_some() {
                inherited.graphic_margin_top = style.graphic_margin_top;
            }
            if style.graphic_margin_bottom.is_some() {
                inherited.graphic_margin_bottom = style.graphic_margin_bottom;
            }
            if style.graphic_margin_left.is_some() {
                inherited.graphic_margin_left = style.graphic_margin_left;
            }
            if style.explicit_graphic_border {
                inherited.graphic_border = style.graphic_border;
                inherited.explicit_graphic_border = true;
            }
            inherited.effects.overlay(&style.effects);
            inherited.graphic_clip = style.graphic_clip.or(inherited.graphic_clip);
            if style.graphic_mirror.is_some() {
                inherited.graphic_mirror.clone_from(&style.graphic_mirror);
            }
            if style.graphic_margin_right.is_some() {
                inherited.graphic_margin_right = style.graphic_margin_right;
            }
            if style.graphic_fill.is_some() {
                inherited.graphic_fill = style.graphic_fill.clone();
            }
            if style.graphic_fill_color.is_some() {
                inherited.graphic_fill_color = style.graphic_fill_color;
            }
            if style.graphic_fill_gradient_name.is_some() {
                inherited.graphic_fill_gradient_name = style.graphic_fill_gradient_name.clone();
            }
            if style.graphic_stroke.is_some() {
                inherited.graphic_stroke = style.graphic_stroke.clone();
            }
            if style.graphic_stroke_dash_name.is_some() {
                inherited.graphic_stroke_dash_name = style.graphic_stroke_dash_name.clone();
            }
            if style.graphic_stroke_color.is_some() {
                inherited.graphic_stroke_color = style.graphic_stroke_color;
            }
            if style.graphic_stroke_width.is_some() {
                inherited.graphic_stroke_width = style.graphic_stroke_width;
            }
            if style.graphic_anchor.is_some() { inherited.graphic_anchor.clone_from(&style.graphic_anchor); }
            inherited.graphic_x = style.graphic_x.or(inherited.graphic_x);
            inherited.graphic_y = style.graphic_y.or(inherited.graphic_y);
            if style.graphic_horizontal_pos.is_some() {
                inherited.graphic_horizontal_pos = style.graphic_horizontal_pos.clone();
            }
            if style.graphic_vertical_pos.is_some() {
                inherited.graphic_vertical_pos = style.graphic_vertical_pos.clone();
            }
            if style.graphic_horizontal_rel.is_some() {
                inherited.graphic_horizontal_rel = style.graphic_horizontal_rel.clone();
            }
            if style.graphic_vertical_rel.is_some() {
                inherited.graphic_vertical_rel = style.graphic_vertical_rel.clone();
            }
            inherited.family = style.family;
            // The identity (named marker + own name) is the child's, never the
            // parent's, so it survives the flatten.
            inherited.named = style.named;
            inherited.display_name = style.display_name.clone();
            if style.list_style.is_some() { inherited.list_style.clone_from(&style.list_style); }
            inherited.linked_style = style.linked_style.clone();
            inherited.next_style = style.next_style.clone();
            inherited.style_name = style.style_name.clone();
            inherited.parent = None;
            style = inherited;
        } else {
            reporter.report(
                "odf.style.unresolved-parent".to_owned(),
                ModelOutcome::Degraded,
            );
            style.parent = None;
        }
    }
    resolve_physical_alignment(&mut style, reporter);
    visiting.remove(key);
    resolved.insert(key.clone(), style.clone());
    Ok(style)
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
struct NoteSettings {
    footnotes: casual_doc_model::v1::NoteProperties,
    endnotes: casual_doc_model::v1::NoteProperties,
}

impl NoteSettings {
    fn read(
        &mut self,
        reader: &NsReader<&[u8]>,
        element: &BytesStart<'_>,
        reporter: &mut Reporter,
    ) -> Result<(), OdfError> {
        use casual_doc_model::v1::{NoteNumberRestart, NotePosition, NoteProperties};
        let mut props = NoteProperties::default();
        let mut class = None;
        for attr in element.attributes() {
            let attr = attr.map_err(|_| OdfError::MalformedContent)?;
            if is_namespace_declaration(&attr) { continue; }
            let (ns, local) = reader.resolver().resolve_attribute(attr.key);
            let value = decode_attribute(&attr)?;
            let mapped = match (namespace_kind(&ns), local.as_ref()) {
                (NamespaceKind::Text, b"note-class") => {
                    class = Some(value);
                    true
                }
                (NamespaceKind::Text, b"start-value") => {
                    // The ODF counter stores the offset before the first note.
                    props.number_start = value.parse::<i32>().ok()
                        .filter(|v| (0..32767).contains(v)).map(|v| v + 1);
                    props.number_start.is_some()
                }
                (NamespaceKind::Text, b"start-numbering-at") => {
                    props.number_restart = match value.as_str() {
                        "document" => Some(NoteNumberRestart::Continuous),
                        "page" => Some(NoteNumberRestart::EachPage),
                        _ => None,
                    };
                    props.number_restart.is_some()
                }
                (NamespaceKind::Text, b"footnotes-position") => {
                    props.position = match value.as_str() {
                        "page" => Some(NotePosition::PageBottom),
                        "document" => Some(NotePosition::DocumentEnd),
                        _ => None,
                    };
                    props.position.is_some()
                }
                (NamespaceKind::Style, b"num-format") => {
                    props.number_format = odf_number_format(&value);
                    props.number_format.is_some()
                }
                _ => false,
            };
            if !mapped {
                reporter.report(attribute_feature(reader, &attr), ModelOutcome::Degraded);
            }
        }
        match class.as_deref() {
            Some("footnote") => self.footnotes = props,
            Some("endnote") => self.endnotes = props,
            _ => reporter.report("odf.element.text.notes-configuration".into(), ModelOutcome::Degraded),
        }
        Ok(())
    }
}

fn odf_number_format(value: &str) -> Option<NumberFormat> {
    match value {
        "" => Some(NumberFormat::None),
        "01" => Some(NumberFormat::DecimalZero),
        "1" => Some(NumberFormat::Decimal),
        "a" => Some(NumberFormat::LowerLetter),
        "A" => Some(NumberFormat::UpperLetter),
        "i" => Some(NumberFormat::LowerRoman),
        "I" => Some(NumberFormat::UpperRoman),
        _ => None,
    }
}

#[allow(clippy::too_many_arguments)]
fn process_style_element(
    reader: &NsReader<&[u8]>,
    element: &BytesStart<'_>,
    name: &ResolvedName,
    depth: usize,
    limits: OdfImportLimits,
    attributes: &mut usize,
    attribute_bytes: &mut usize,
    open_style: &mut Option<OpenStyle>,
    styles: &mut AutomaticStyles,
    defaults: &mut DefaultStyles,
    open_list_style: &mut Option<OpenListStyle>,
    list_styles: &mut ListStyles,
    gradients: &mut Gradients,
    active_gradient: &mut Option<String>,
    dashes: &mut DashDefs,
    note_settings: &mut NoteSettings,
    palette: &mut loext_theme::Palette,
    page_properties: bool,
    common_container: bool,
    empty: bool,
    reporter: &mut Reporter,
) -> Result<(), OdfError> {
    let (namespace, _) = reader.resolver().resolve_element(element.name());
    if depth <= 3 { *active_gradient = None; }
    if depth == 4 && name.local == b"gradient-stop" && loext_theme::matches_ns(&namespace)
        && let Some(gradient) = active_gradient.as_ref().and_then(|key| gradients.get_mut(key))
    {
        count_attributes_only(element, attributes, attribute_bytes, limits)?;
        return gradient_fill::read_stop(reader, element, gradient, reporter);
    }
    let family = open_style.as_ref().and_then(|style| style.style.family);
    let section = family == Some(StyleFamily::Section);
    let layout = match (name.namespace, name.local.as_slice()) {
        (NamespaceKind::Style, b"section-properties" | b"column") => section,
        (NamespaceKind::Style, b"column-sep") => section || (page_properties && depth == 6),
        (NamespaceKind::Style, b"columns") => section || (page_properties && depth == 5),
        (NamespaceKind::Style, b"drawing-page-properties") => family == Some(StyleFamily::DrawingPage),
        (NamespaceKind::Style, b"page-layout" | b"default-page-layout") => depth == 3,
        (NamespaceKind::Style, b"page-layout-properties") => depth == 4 && open_style.is_none(),
        (NamespaceKind::Style, b"header-style" | b"footer-style") => depth == 4 && open_style.is_none(),
        (NamespaceKind::Style, b"header-footer-properties") => depth == 5 && open_style.is_none(),
        (NamespaceKind::Style, b"background-image") => empty && family == Some(StyleFamily::TableCell),
        (NamespaceKind::Text, b"linenumbering-configuration") => common_container && depth == 3,
        _ => false,
    };
    if layout && layout_properties::delegated(reader, element, &name.local, section, reporter)? {
        count_attributes_only(element, attributes, attribute_bytes, limits)?;
        return Ok(());
    }
    if loext_theme::matches_ns(&namespace) {
        if empty && name.local == b"graphic-properties"
            && let Some(style) = open_style.as_mut().filter(|s| depth == s.depth + 1 && family == Some(StyleFamily::Paragraph))
        {
            count_attributes_only(element, attributes, attribute_bytes, limits)?;
            loext_theme::paragraph_fill(reader, element, &mut style.style.paragraph_properties.shading, reporter)?;
            return Ok(());
        }
        if common_container && matches!(name.local.as_slice(), b"theme" | b"theme-colors" | b"color")
            && palette.read(reader, element, depth, &name.local)?
        {
            count_attributes_only(element, attributes, attribute_bytes, limits)?;
            return Ok(());
        }
        if empty && name.local == b"char-complex-color"
            && let Some(style) = open_style.as_mut().filter(|s| depth == s.depth + 2)
            && let Some(slot) = loext_theme::reference(reader, element)?
        {
            count_attributes_only(element, attributes, attribute_bytes, limits)?;
            style.style.theme_color = Some(slot);
            return Ok(());
        }
    }
    if depth == 3 && common_container && is_name(name, NamespaceKind::Text, b"notes-configuration") {
        count_attributes_only(element, attributes, attribute_bytes, limits)?;
        note_settings.read(reader, element, reporter)?;
    } else if depth == 3 && is_name(name, NamespaceKind::Draw, b"stroke-dash") {
        // A named `<draw:stroke-dash>` outline definition, a direct child of the style
        // container. Like `<draw:gradient>` it carries no subtree, so both the
        // self-closing and (spec-invalid) open forms are read here.
        read_draw_stroke_dash(
            reader,
            element,
            limits,
            attributes,
            attribute_bytes,
            dashes,
            reporter,
        )?;
    } else if depth == 3 && is_name(name, NamespaceKind::Draw, b"gradient") {
        read_draw_gradient(
            reader,
            element,
            limits,
            attributes,
            attribute_bytes,
            gradients,
            active_gradient,
            reporter,
        )?;
    } else if depth == 3 && is_name(name, NamespaceKind::Style, b"style") {
        if open_style.is_some() || open_list_style.is_some() {
            return Err(OdfError::MalformedContent);
        }
        *open_style = Some(read_style_header(
            reader,
            element,
            depth,
            common_container,
            limits,
            attributes,
            attribute_bytes,
            reporter,
        )?);
        if empty {
            finish_style(open_style, styles, defaults, reporter)?;
        }
    } else if depth == 3 && is_name(name, NamespaceKind::Style, b"default-style") {
        // ODF only allows default-style inside the common `office:styles`;
        // reject (report, do not capture) an invalid automatic-styles placement.
        if !common_container {
            count_and_report_attributes(
                reader,
                element,
                attributes,
                attribute_bytes,
                limits,
                reporter,
            )?;
            reporter.report(
                "odf.style.default-style.placement".to_owned(),
                ModelOutcome::Degraded,
            );
            return Ok(());
        }
        if open_style.is_some() || open_list_style.is_some() {
            return Err(OdfError::MalformedContent);
        }
        *open_style = Some(read_default_style_header(
            reader,
            element,
            depth,
            limits,
            attributes,
            attribute_bytes,
            reporter,
        )?);
        if empty {
            finish_style(open_style, styles, defaults, reporter)?;
        }
    } else if depth == 3 && (is_name(name, NamespaceKind::Text, b"list-style")
        || is_name(name, NamespaceKind::Text, b"outline-style")) {
        if open_style.is_some() || open_list_style.is_some() {
            return Err(OdfError::MalformedContent);
        }
        *open_list_style = Some(read_list_style_header(
            name.local == b"outline-style",
            reader,
            element,
            depth,
            limits,
            attributes,
            attribute_bytes,
            reporter,
        )?);
        if empty {
            finish_list_style(open_list_style, list_styles)?;
        }
    } else if let Some(list_style) = open_list_style {
        if depth == list_style.depth + 1
            && (is_name(name, NamespaceKind::Text, b"list-level-style-bullet")
                || is_name(name, NamespaceKind::Text, b"list-level-style-number")
                || (list_style.outline && is_name(name, NamespaceKind::Text, b"outline-level-style")))
        {
            let level = read_list_level(
                reader,
                element,
                name,
                limits,
                attributes,
                attribute_bytes,
                reporter,
            )?;
            if list_style.outline && (level.num_fmt != NumberFormat::None || !level.lvl_text.is_empty()) {
                reporter.report("odf.text.outline-numbering".into(), ModelOutcome::Degraded);
            }
            list_style.current_level = (!empty).then_some(level.level);
            if list_style.levels.insert(level.level, level).is_some() {
                return Err(OdfError::MalformedContent);
            }
        } else if list_style.current_level.is_some() && depth == list_style.depth + 2
            && is_name(name, NamespaceKind::Style, b"text-properties")
        {
            let level = list_style.current_level.and_then(|id| list_style.levels.get_mut(&id))
                .ok_or(OdfError::MalformedContent)?;
            let mut marker = OpenStyle {
                depth, name: String::new(), is_default: false,
                in_paragraph_properties: false, in_tab_stops: false,
                style: OdfStyle { family: Some(StyleFamily::Text), ..OdfStyle::default() },
            };
            read_text_style_properties(reader, element, limits, attributes, attribute_bytes, &mut marker, reporter)?;
            level.faces = [marker.style.font_face_name, marker.style.complex_face, marker.style.asian_face];
            level.run = Some(marker.style.run_properties);
        } else if list_style.current_level.is_some() && depth == list_style.depth + 2
            && is_name(name, NamespaceKind::Style, b"list-level-properties")
        {
            list_style.in_properties = !empty;
            for attribute in element.attributes() {
                let attribute = attribute.map_err(|_| OdfError::MalformedContent)?;
                count_attribute(&attribute, attributes, attribute_bytes, limits)?;
                let (namespace, local) = reader.resolver().resolve_attribute(attribute.key);
                if namespace_kind(&namespace) == NamespaceKind::Text
                    && local.as_ref() == b"list-level-position-and-space-mode"
                    && decode_attribute(&attribute)? == "label-alignment"
                {
                    continue;
                }
                if !is_namespace_declaration(&attribute) {
                    reporter.report(attribute_feature(reader, &attribute), ModelOutcome::Degraded);
                }
            }
        } else if list_style.in_properties && depth == list_style.depth + 3
            && is_name(name, NamespaceKind::Style, b"list-level-label-alignment")
        {
            let level = list_style.current_level.and_then(|id| list_style.levels.get_mut(&id))
                .ok_or(OdfError::MalformedContent)?;
            count_attributes_only(element, attributes, attribute_bytes, limits)?;
            read_list_alignment(reader, element, level, reporter)?;
        } else {
            count_and_report_attributes(
                reader,
                element,
                attributes,
                attribute_bytes,
                limits,
                reporter,
            )?;
            reporter.report(feature("element", name), ModelOutcome::Degraded);
        }
    } else if let Some(style) = open_style {
        if style.in_paragraph_properties && depth == style.depth + 2
            && is_name(name, NamespaceKind::Style, b"tab-stops")
        {
            count_and_report_attributes(reader, element, attributes, attribute_bytes, limits, reporter)?;
            style.in_tab_stops = !empty;
            style.style.explicit_tabs = true;
            style.style.paragraph_properties.tabs.clear();
            return Ok(());
        }
        if style.in_tab_stops && depth == style.depth + 3
            && is_name(name, NamespaceKind::Style, b"tab-stop")
        {
            count_attributes_only(element, attributes, attribute_bytes, limits)?;
            if let Some(stop) = read_tab_stop(reader, element, reporter)? {
                style.style.paragraph_properties.tabs.push(stop);
            } else {
                reporter.report(feature("element", name), ModelOutcome::Degraded);
            }
            return Ok(());
        }
        if depth != style.depth + 1 {
            // A grandchild of the style element — e.g. a
            // drop-cap/background-image inside style:paragraph-properties. These
            // are not in the modeled subset; report and skip rather than fail.
            count_and_report_attributes(
                reader,
                element,
                attributes,
                attribute_bytes,
                limits,
                reporter,
            )?;
            reporter.report(feature("element", name), ModelOutcome::Degraded);
            return Ok(());
        }
        if is_name(name, NamespaceKind::Style, b"text-properties") {
            read_text_style_properties(
                reader,
                element,
                limits,
                attributes,
                attribute_bytes,
                style,
                reporter,
            )?;
        } else if is_name(name, NamespaceKind::Style, b"paragraph-properties") {
            style.in_paragraph_properties = !empty && style.style.family == Some(StyleFamily::Paragraph);
            read_paragraph_style_properties(
                reader,
                element,
                limits,
                attributes,
                attribute_bytes,
                style,
                reporter,
            )?;
        } else if is_name(name, NamespaceKind::Style, b"table-column-properties") {
            read_table_column_style_properties(
                reader,
                element,
                limits,
                attributes,
                attribute_bytes,
                style,
                reporter,
            )?;
        } else if is_name(name, NamespaceKind::Style, b"table-cell-properties") {
            read_table_cell_style_properties(
                reader,
                element,
                limits,
                attributes,
                attribute_bytes,
                style,
                reporter,
            )?;
        } else if is_name(name, NamespaceKind::Style, b"table-row-properties") {
            read_table_row_style_properties(
                reader,
                element,
                limits,
                attributes,
                attribute_bytes,
                style,
                reporter,
            )?;
        } else if is_name(name, NamespaceKind::Style, b"table-properties") {
            read_table_style_properties(
                reader,
                element,
                limits,
                attributes,
                attribute_bytes,
                style,
                reporter,
            )?;
        } else if is_name(name, NamespaceKind::Style, b"graphic-properties") {
            read_graphic_style_properties(
                reader,
                element,
                limits,
                attributes,
                attribute_bytes,
                style,
                reporter,
            )?;
        } else {
            count_and_report_attributes(
                reader,
                element,
                attributes,
                attribute_bytes,
                limits,
                reporter,
            )?;
            reporter.report(feature("element", name), ModelOutcome::Degraded);
        }
    } else {
        count_and_report_attributes(
            reader,
            element,
            attributes,
            attribute_bytes,
            limits,
            reporter,
        )?;
        reporter.report(feature("element", name), ModelOutcome::Degraded);
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn read_list_style_header(
    outline: bool,
    reader: &NsReader<&[u8]>,
    element: &BytesStart<'_>,
    depth: usize,
    limits: OdfImportLimits,
    attributes: &mut usize,
    attribute_bytes: &mut usize,
    reporter: &mut Reporter,
) -> Result<OpenListStyle, OdfError> {
    let mut style_name = None;
    for attribute in element.attributes() {
        let attribute = attribute.map_err(|_| OdfError::MalformedContent)?;
        count_attribute(&attribute, attributes, attribute_bytes, limits)?;
        let (namespace, local) = reader.resolver().resolve_attribute(attribute.key);
        if namespace_kind(&namespace) == NamespaceKind::Style && local.as_ref() == b"name" {
            if style_name.is_some() {
                return Err(OdfError::MalformedContent);
            }
            style_name = Some(decode_attribute(&attribute)?);
        } else if namespace_kind(&namespace) == NamespaceKind::Style && local.as_ref() == b"display-name" {
            // The list catalog is keyed by style:name. A display alias is UI metadata.
            let alias = decode_attribute(&attribute)?;
            if alias.trim().is_empty() || alias.len() > 255 {
                reporter.report(attribute_feature(reader, &attribute), ModelOutcome::Degraded);
            }
        } else if !is_namespace_declaration(&attribute) {
            reporter.report(
                attribute_feature(reader, &attribute),
                ModelOutcome::Degraded,
            );
        }
    }
    let name = if outline {
        // Outline definitions have a separate namespace and may be anonymous.
        style_name.unwrap_or_default()
    } else {
        style_name.ok_or(OdfError::MalformedContent)?
    };
    if !outline && name.is_empty() {
        return Err(OdfError::MalformedContent);
    }
    Ok(OpenListStyle {
        outline,
        current_level: None,
        in_properties: false,
        depth,
        name,
        levels: BTreeMap::new(),
    })
}

#[allow(clippy::too_many_arguments)]
fn read_list_level(
    reader: &NsReader<&[u8]>,
    element: &BytesStart<'_>,
    element_name: &ResolvedName,
    limits: OdfImportLimits,
    attributes: &mut usize,
    attribute_bytes: &mut usize,
    reporter: &mut Reporter,
) -> Result<OdfListLevel, OdfError> {
    let bullet = element_name.local == b"list-level-style-bullet";
    let mut source_level = None;
    let mut label_style = None;
    let mut bullet_char = None;
    let mut sync = false;
    let mut num_format = None;
    let mut prefix = String::new();
    let mut suffix = String::new();
    let mut list_format = None;
    let mut start = 1_u16;
    for attribute in element.attributes() {
        let attribute = attribute.map_err(|_| OdfError::MalformedContent)?;
        count_attribute(&attribute, attributes, attribute_bytes, limits)?;
        let (namespace, local) = reader.resolver().resolve_attribute(attribute.key);
        if loext_theme::matches_ns(&namespace) && local.as_ref() == b"num-list-format" {
            list_format = Some(decode_attribute(&attribute)?);
            continue;
        }
        let namespace = namespace_kind(&namespace);
        match (namespace, local.as_ref()) {
            (NamespaceKind::Text, b"level") => {
                if source_level.is_some() {
                    return Err(OdfError::MalformedContent);
                }
                source_level = Some(
                    decode_attribute(&attribute)?
                        .parse::<u16>()
                        .map_err(|_| OdfError::MalformedContent)?,
                );
            }
            (NamespaceKind::Text, b"style-name") => label_style = Some(decode_attribute(&attribute)?),
            (NamespaceKind::Text, b"bullet-char") if bullet => {
                bullet_char = Some(decode_attribute(&attribute)?);
            }
            (NamespaceKind::Style, b"num-letter-sync") if !bullet => match decode_attribute(&attribute)?.as_str() {
                "true" | "1" => sync = true,
                "false" | "0" => {},
                _ => reporter.report(attribute_feature(reader, &attribute), ModelOutcome::Degraded),
            },
            (NamespaceKind::Style, b"num-format") if !bullet => {
                num_format = Some(decode_attribute(&attribute)?);
            }
            (NamespaceKind::Style, b"num-prefix") if !bullet => {
                prefix = decode_attribute(&attribute)?;
            }
            (NamespaceKind::Style, b"num-suffix") if !bullet => {
                suffix = decode_attribute(&attribute)?;
            }
            (NamespaceKind::Text, b"start-value") if !bullet => {
                let value = decode_attribute(&attribute)?;
                start = value
                    .parse::<u16>()
                    .map_err(|_| OdfError::MalformedContent)?
                    .min(32_767);
            }
            _ if !is_namespace_declaration(&attribute) => reporter.report(
                attribute_feature(reader, &attribute),
                ModelOutcome::Degraded,
            ),
            _ => {}
        }
    }
    let source_level = source_level.ok_or(OdfError::MalformedContent)?;
    if source_level == 0 || source_level > u16::from(u8::MAX) + 1 {
        return Err(OdfError::MalformedContent);
    }
    let level = u8::try_from(source_level - 1).map_err(|_| OdfError::MalformedContent)?;
    // LibreOffice encloses each one-based level in percent signs.
    let template = list_format.and_then(|raw| {
        let mut result = String::new();
        let mut parts = raw.split('%');
        result.push_str(parts.next()?);
        while let Some(number) = parts.next() {
            let Some((index, literal)) = number.parse::<u16>().ok()
                .filter(|n| (1..=source_level).contains(n)).zip(parts.next()) else {
                reporter.report("odf.attribute.loext.num-list-format".into(), ModelOutcome::Degraded);
                return None;
            };
            result.push_str(&format!("%{index}{literal}"));
        }
        if bullet && result != format!("%{source_level}") {
            reporter.report("odf.attribute.loext.num-list-format".into(), ModelOutcome::Degraded);
        }
        Some(result)
    });
    let (num_fmt, lvl_text) = if bullet {
        let glyph = bullet_char.ok_or(OdfError::MalformedContent)?;
        if glyph.is_empty() && template.as_deref() == Some(&format!("%{source_level}")) {
            (NumberFormat::None, String::new())
        } else if glyph.is_empty() || glyph.len() > 255 {
            return Err(OdfError::MalformedContent);
        } else {
            (NumberFormat::Bullet, glyph)
        }
    } else {
        let format = odf_number_format(num_format.as_deref().unwrap_or("1")).unwrap_or_else(|| {
            reporter.report("odf.list-style.number-format".to_owned(), ModelOutcome::Degraded);
            NumberFormat::Decimal
        });
        let template = if format == NumberFormat::None {
            format!("{prefix}{suffix}")
        } else if let Some(explicit) = template {
            explicit
        } else {
            format!("{prefix}%{}{suffix}", u16::from(level) + 1)
        };
        if template.len() > 255 {
            return Err(OdfError::MalformedContent);
        }
        (format, template)
    };
    Ok(OdfListLevel {
        sync,
        faces: Default::default(),
        label_style,
        run: None,
        paragraph: None,
        suffix: LevelSuffix::Tab,
        level,
        num_fmt,
        lvl_text,
        start,
    })
}

fn read_list_alignment(
    reader: &NsReader<&[u8]>,
    element: &BytesStart<'_>,
    level: &mut OdfListLevel,
    reporter: &mut Reporter,
) -> Result<(), OdfError> {
    use casual_doc_model::v1::{TabAlignment, TabStop};
    let paragraph = level.paragraph.get_or_insert_with(Default::default);
    for attr in element.attributes() {
        let attr = attr.map_err(|_| OdfError::MalformedContent)?;
        if is_namespace_declaration(&attr) { continue; }
        let (ns, local) = reader.resolver().resolve_attribute(attr.key);
        let value = decode_attribute(&attr)?;
        let mapped = match (namespace_kind(&ns), local.as_ref()) {
            (NamespaceKind::Text, b"label-followed-by") => {
                match value.as_str() {
                    "listtab" => level.suffix = LevelSuffix::Tab,
                    "space" => level.suffix = LevelSuffix::Space,
                    "nothing" => level.suffix = LevelSuffix::Nothing,
                    _ => {
                        reporter.report(attribute_feature(reader, &attr), ModelOutcome::Degraded);
                    }
                }
                true
            }
            (NamespaceKind::Text, b"list-tab-stop-position") => {
                if let Some(position_twips) = parse_length_to_twips(&value).filter(|v| (0..=31680).contains(v)) {
                    paragraph.tabs.push(TabStop { position_twips, alignment: TabAlignment::Start, leader: None });
                    true
                } else { false }
            }
            (NamespaceKind::Fo, b"margin-left") => set_indent_field(paragraph, |i| &mut i.start_twips, &value),
            (NamespaceKind::Fo, b"margin-right") => set_indent_field(paragraph, |i| &mut i.end_twips, &value),
            (NamespaceKind::Fo, b"text-indent") => {
                if let Some(twips) = parse_length_to_twips(&value) {
                    let indent = paragraph.indentation.get_or_insert_with(Default::default);
                    if twips < 0 { indent.hanging_twips = Some(-twips); }
                    else { indent.first_line_twips = Some(twips); }
                    true
                } else { false }
            }
            _ => false,
        };
        if !mapped {
            reporter.report(attribute_feature(reader, &attr), ModelOutcome::Degraded);
        }
    }
    Ok(())
}

fn finish_list_style(
    open_list_style: &mut Option<OpenListStyle>,
    list_styles: &mut ListStyles,
) -> Result<(), OdfError> {
    let style = open_list_style.take().ok_or(OdfError::MalformedContent)?;
    // Unnumbered headings already carry text:outline-level on the paragraph.
    if style.outline { return Ok(()); }
    if list_styles.insert(style.name, style.levels).is_some() {
        return Err(OdfError::MalformedContent);
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn read_style_header(
    reader: &NsReader<&[u8]>,
    element: &BytesStart<'_>,
    depth: usize,
    common_container: bool,
    limits: OdfImportLimits,
    attributes: &mut usize,
    attribute_bytes: &mut usize,
    reporter: &mut Reporter,
) -> Result<OpenStyle, OdfError> {
    let mut name = None;
    let mut family = None;
    let mut family_seen = false;
    let mut parent = None;
    let mut master_page_name = None;
    let mut display_name = None;
    let mut list_style = None;
    let mut linked_style = None;
    let mut next_style = None;
    for attribute in element.attributes() {
        let attribute = attribute.map_err(|_| OdfError::MalformedContent)?;
        count_attribute(&attribute, attributes, attribute_bytes, limits)?;
        let (namespace, local) = reader.resolver().resolve_attribute(attribute.key);
        if namespace_kind(&namespace) == NamespaceKind::Style && local.as_ref() == b"name" {
            if name.is_some() {
                return Err(OdfError::MalformedContent);
            }
            name = Some(decode_attribute(&attribute)?);
        } else if common_container && namespace_kind(&namespace) == NamespaceKind::Style
            && local.as_ref() == b"class"
            && matches!(decode_attribute(&attribute)?.as_str(), "text" | "chapter" | "list" | "index" | "extra" | "html")
        {
            // Writer's Styles sidebar category has no effect on formatting.
        } else if namespace_kind(&namespace) == NamespaceKind::Style && local.as_ref() == b"list-style-name" {
            list_style = Some(decode_attribute(&attribute)?);
        } else if common_container && loext_theme::matches_ns(&namespace) && local.as_ref() == b"linked-style-name" {
            linked_style = Some(decode_attribute(&attribute)?);
        } else if namespace_kind(&namespace) == NamespaceKind::Style
            && common_container && matches!(local.as_ref(), b"display-name" | b"next-style-name")
        {
            let value = decode_attribute(&attribute)?;
            if value.is_empty() || value.len() > 255 {
                reporter.report(attribute_feature(reader, &attribute), ModelOutcome::Degraded);
            } else if local.as_ref() == b"display-name" {
                display_name = Some(value);
            } else {
                next_style = Some(value);
            }
        } else if namespace_kind(&namespace) == NamespaceKind::Style
            && local.as_ref() == b"master-page-name"
        {
            if master_page_name.is_some() {
                return Err(OdfError::MalformedContent);
            }
            let value = decode_attribute(&attribute)?;
            if !value.is_empty() && value.len() <= 255 {
                master_page_name = Some(value);
            }
        } else if namespace_kind(&namespace) == NamespaceKind::Style && local.as_ref() == b"family"
        {
            if family_seen {
                return Err(OdfError::MalformedContent);
            }
            family_seen = true;
            family = match decode_attribute(&attribute)?.as_str() {
                "paragraph" => Some(StyleFamily::Paragraph),
                "text" => Some(StyleFamily::Text),
                "table-column" => Some(StyleFamily::TableColumn),
                "table-cell" => Some(StyleFamily::TableCell),
                "table-row" => Some(StyleFamily::TableRow),
                "table" => Some(StyleFamily::Table),
                "graphic" => Some(StyleFamily::Graphic),
                "section" => Some(StyleFamily::Section),
                "drawing-page" => Some(StyleFamily::DrawingPage),
                _ => {
                    reporter.report(
                        "odf.style.unsupported-family".to_owned(),
                        ModelOutcome::Omitted,
                    );
                    None
                }
            };
        } else if namespace_kind(&namespace) == NamespaceKind::Style
            && local.as_ref() == b"parent-style-name"
        {
            if parent.is_some() {
                return Err(OdfError::MalformedContent);
            }
            parent = Some(decode_attribute(&attribute)?);
        } else if !is_namespace_declaration(&attribute) {
            reporter.report(
                attribute_feature(reader, &attribute),
                ModelOutcome::Degraded,
            );
        }
    }
    let name = name.ok_or(OdfError::MalformedContent)?;
    if name.is_empty() {
        return Err(OdfError::MalformedContent);
    }
    if !family_seen {
        return Err(OdfError::MalformedContent);
    }
    Ok(OpenStyle {
        in_paragraph_properties: false,
        in_tab_stops: false,
        depth,
        name: name.clone(),
        style: OdfStyle {
            family,
            parent,
            named: common_container,
            display_name,
            list_style,
            linked_style,
            next_style,
            style_name: Some(name),
            master_page_name,
            ..OdfStyle::default()
        },
        is_default: false,
    })
}

/// Reads a `style:default-style` header (family only, no name). Unlike a named
/// style, an unsupported or missing family degrades to `None` and the whole
/// default is later ignored rather than failing the import.
fn read_default_style_header(
    reader: &NsReader<&[u8]>,
    element: &BytesStart<'_>,
    depth: usize,
    limits: OdfImportLimits,
    attributes: &mut usize,
    attribute_bytes: &mut usize,
    reporter: &mut Reporter,
) -> Result<OpenStyle, OdfError> {
    let mut family = None;
    let mut family_seen = false;
    for attribute in element.attributes() {
        let attribute = attribute.map_err(|_| OdfError::MalformedContent)?;
        count_attribute(&attribute, attributes, attribute_bytes, limits)?;
        let (namespace, local) = reader.resolver().resolve_attribute(attribute.key);
        if namespace_kind(&namespace) == NamespaceKind::Style && local.as_ref() == b"family" {
            if family_seen {
                return Err(OdfError::MalformedContent);
            }
            family_seen = true;
            family = match decode_attribute(&attribute)?.as_str() {
                "paragraph" => Some(StyleFamily::Paragraph),
                "text" => Some(StyleFamily::Text),
                "table-column" => Some(StyleFamily::TableColumn),
                "table-cell" => Some(StyleFamily::TableCell),
                "table-row" => Some(StyleFamily::TableRow),
                "table" => Some(StyleFamily::Table),
                "graphic" => Some(StyleFamily::Graphic),
                _ => None,
            };
        } else if !is_namespace_declaration(&attribute) {
            reporter.report(
                attribute_feature(reader, &attribute),
                ModelOutcome::Degraded,
            );
        }
    }
    Ok(OpenStyle {
        in_paragraph_properties: false,
        in_tab_stops: false,
        depth,
        name: String::new(),
        style: OdfStyle {
            family,
            parent: None,
            ..OdfStyle::default()
        },
        is_default: true,
    })
}

fn finish_style(
    open_style: &mut Option<OpenStyle>,
    styles: &mut AutomaticStyles,
    defaults: &mut DefaultStyles,
    reporter: &mut Reporter,
) -> Result<(), OdfError> {
    let style = open_style.take().ok_or(OdfError::MalformedContent)?;
    let Some(family) = style.style.family else {
        return Ok(());
    };
    if style.is_default {
        // One default per family; keep the first and report a conflicting
        // duplicate rather than dropping it silently.
        if let std::collections::btree_map::Entry::Vacant(entry) = defaults.entry(family) {
            entry.insert(style.style);
        } else {
            reporter.report(
                "odf.style.default-style.shadowed".to_owned(),
                ModelOutcome::Degraded,
            );
        }
        return Ok(());
    }
    if styles.insert((family, style.name), style.style).is_some() {
        return Err(OdfError::MalformedContent);
    }
    Ok(())
}

#[derive(Default)]
struct LocaleParts {
    language: Option<String>,
    country: Option<String>,
}

impl LocaleParts {
    fn set_language(&mut self, value: &str) -> bool {
        if !(2..=3).contains(&value.len()) || !value.bytes().all(|b| b.is_ascii_alphabetic()) {
            return false;
        }
        self.language = Some(value.to_ascii_lowercase());
        true
    }

    fn set_country(&mut self, value: &str) -> bool {
        if value.len() != 2 || !value.bytes().all(|b| b.is_ascii_alphabetic()) {
            return false;
        }
        self.country = Some(value.to_ascii_uppercase());
        true
    }
}

#[allow(clippy::too_many_arguments)]
fn default_hyphenation(style: &mut OpenStyle, ns: &ResolveResult<'_>, key: &[u8], value: &str,
    reporter: &mut Reporter) -> bool {
    let extension = loext_theme::matches_ns(ns);
    let standard = namespace_kind(ns) == NamespaceKind::Fo;
    if !extension && !standard { return false; }
    if !style.is_default { return false; }
    match key {
        b"hyphenation-no-caps" if extension => {
            style.style.no_cap_hyphenation = parse_toggle(value, "true", "false");
            style.style.no_cap_hyphenation.is_some()
        }
        b"hyphenation-zone" if extension => {
            style.style.hyphenation_zone = match value.trim() {
                "no-limit" => Some(0),
                length => parse_length_to_twips(length).filter(|v| (0..=31_680).contains(v)),
            };
            style.style.hyphenation_zone.is_some()
        }
        _ => {
            let valid = match key {
                b"hyphenation-remain-char-count" | b"hyphenation-push-char-count" if standard =>
                    value.parse::<u8>().is_ok(),
                b"hyphenation-compound-remain-char-count" | b"hyphenation-compound-push-char-count"
                | b"hyphenation-word-char-count" if extension => value.parse::<u8>().is_ok(),
                b"hyphenation-no-last-word" | b"hyphenation-keep-line" if extension =>
                    matches!(value, "true" | "false"),
                b"hyphenation-keep-type" if extension =>
                    matches!(value, "auto" | "column" | "page" | "spread"),
                _ => false,
            };
            if valid {
                let family = match style.style.family {
                    Some(StyleFamily::Paragraph) => "paragraph",
                    Some(StyleFamily::Text) => "text",
                    _ => return false,
                };
                reporter.hyphenation_options.insert((family.into(), String::from_utf8_lossy(key).into_owned()), value.into());
            }
            valid
        }
    }
}

fn read_text_style_properties(
    reader: &NsReader<&[u8]>,
    element: &BytesStart<'_>,
    limits: OdfImportLimits,
    attributes: &mut usize,
    attribute_bytes: &mut usize,
    style: &mut OpenStyle,
    reporter: &mut Reporter,
) -> Result<(), OdfError> {
    // A paragraph-family default-style carries the document's default run
    // formatting (ODF 1.2 16.4), so defaults capture text-properties regardless
    // of family; only a named non-text style rejects them.
    if !matches!(style.style.family, Some(StyleFamily::Text | StyleFamily::Paragraph)) && !style.is_default {
        count_and_report_attributes(
            reader,
            element,
            attributes,
            attribute_bytes,
            limits,
            reporter,
        )?;
        reporter.report(
            "odf.style.text-properties.family".to_owned(),
            ModelOutcome::Degraded,
        );
        return Ok(());
    }
    let mut asian = RunProperties::default();
    let mut window_color = false;
    let mut locales = [LocaleParts::default(), LocaleParts::default(), LocaleParts::default()];
    for attribute in element.attributes() {
        let attribute = attribute.map_err(|_| OdfError::MalformedContent)?;
        count_attribute(&attribute, attributes, attribute_bytes, limits)?;
        let value = decode_attribute(&attribute)?;
        let (namespace, local) = reader.resolver().resolve_attribute(attribute.key);
        if default_hyphenation(style, &namespace, local.as_ref(), &value, reporter) {
            continue;
        }
        let run = &mut style.style.run_properties;
        let mapped = match (namespace_kind(&namespace), local.as_ref()) {
            (NamespaceKind::Fo, b"letter-spacing") => {
                let spacing = match value.trim() {
                    "normal" => Some(0),
                    v => parse_length_to_twips(v).filter(|v| (-31_680..=31_680).contains(v)),
                };
                if let Some(spacing) = spacing {
                    run.character_spacing_twips = Some(spacing);
                }
                spacing.is_some()
            }
            (NamespaceKind::Fo, b"background-color") => background(&value, &mut run.shading),
            (NamespaceKind::Foreign, b"rsid" | b"paragraph-rsid")
                if matches!(&namespace, ResolveResult::Bound(uri) if uri.as_ref() == b"http://openoffice.org/2009/office")
                    && value.len() == 8 && value.bytes().all(|c| c.is_ascii_hexdigit()) => {
                let family = if style.style.family == Some(StyleFamily::Paragraph) { "paragraph" } else { "text" };
                let id = u32::from_str_radix(&value, 16).map_err(|_| OdfError::MalformedContent)?;
                reporter.revision_ids.insert((family.into(), style.name.clone(),
                    String::from_utf8_lossy(local.as_ref()).into_owned()), id);
                true
            }
            (NamespaceKind::Style, b"use-window-font-color") if matches!(value.as_str(), "true" | "false") => {
                window_color = value == "true";
                true
            }
            (NamespaceKind::Foreign, b"opacity") if loext_theme::matches_ns(&namespace) => {
                match parse_opacity(&value) {
                    Some(alpha @ (0 | 100_000)) => {
                        run.no_text_fill = Some(alpha == 0);
                        true
                    }
                    _ => false,
                }
            }
            (NamespaceKind::Foreign, b"font-optical-sizing") if loext_theme::matches_ns(&namespace)
                && matches!(value.as_str(), "none" | "auto") => true,
            (NamespaceKind::Fo, b"hyphenate") if style.is_default => {
                style.style.auto_hyphenation = parse_toggle(&value, "true", "false");
                style.style.auto_hyphenation.is_some()
            }
            (NamespaceKind::Fo, b"language") => locales[0].set_language(&value),
            (NamespaceKind::Fo, b"country") => locales[0].set_country(&value),
            (NamespaceKind::Style, b"language-asian") => locales[1].set_language(&value),
            (NamespaceKind::Style, b"country-asian") => locales[1].set_country(&value),
            (NamespaceKind::Style, b"language-complex") => locales[2].set_language(&value),
            (NamespaceKind::Style, b"country-complex") => locales[2].set_country(&value),
            (NamespaceKind::Style, b"font-name-complex" | b"font-name-asian")
                if !value.is_empty() && value.len() <= 255 => {
                if local.as_ref() == b"font-name-complex" {
                    style.style.complex_face = Some(value.clone());
                } else {
                    style.style.asian_face = Some(value.clone());
                }
                true
            }
            (NamespaceKind::Style, b"font-family-complex" | b"font-family-asian") => {
                let family = font_names::first_family(&value).map(|name| FontRef::Named(FontName { name }));
                let target = if local.as_ref() == b"font-family-complex" {
                    &mut run.font_ref_cs
                } else {
                    &mut run.font_ref_east_asia
                };
                *target = family;
                target.is_some()
            }
            (NamespaceKind::Style, b"font-size-asian") => {
                asian.size_half_points = parse_half_points(&value);
                asian.size_half_points.is_some()
            }
            (NamespaceKind::Style, b"font-weight-asian") => {
                asian.bold = parse_toggle(&value, "bold", "normal");
                asian.bold.is_some()
            }
            (NamespaceKind::Style, b"font-style-asian") => {
                asian.italic = parse_toggle(&value, "italic", "normal");
                asian.italic.is_some()
            }
            (NamespaceKind::Style, b"font-style-name") if value == "Regular" => true,
            (NamespaceKind::Style, b"letter-kerning") => {
                // The shaper enables kerning at or above this size. Zero means always.
                run.kerning_half_points = parse_toggle(&value, "true", "false")
                    .map(|enabled| if enabled { 0 } else { 65_534 });
                run.kerning_half_points.is_some()
            }
            (NamespaceKind::Style, b"font-size-complex") => {
                run.size_complex_half_points = parse_half_points(&value);
                run.size_complex_half_points.is_some()
            }
            (NamespaceKind::Style, b"font-style-complex") => {
                run.italic_complex = parse_toggle(&value, "italic", "normal");
                run.italic_complex.is_some()
            }
            (NamespaceKind::Style, b"font-weight-complex") => {
                run.bold_complex = parse_toggle(&value, "bold", "normal");
                run.bold_complex.is_some()
            }
            (NamespaceKind::Style, b"text-scale") => {
                run.character_scale_percent = value.strip_suffix('%')
                    .and_then(|v| v.parse().ok()).filter(|v| (1..=600).contains(v));
                run.character_scale_percent.is_some()
            }
            (NamespaceKind::Style, b"text-underline-color") if value == "font-color" => true,
            (NamespaceKind::Style, b"text-underline-color") => {
                run.underline_color = parse_rgb_color(&value);
                run.underline_color.is_some()
            }
            (NamespaceKind::Style, b"text-underline-width") if value == "auto" => true,
            (NamespaceKind::Fo, b"font-weight") => {
                style.style.run_properties.bold = match value.trim() {
                    "400" => Some(false),
                    "700" => Some(true),
                    _ => parse_toggle(&value, "bold", "normal"),
                };
                style.style.run_properties.bold.is_some()
            }
            (NamespaceKind::Fo, b"font-style") => {
                style.style.run_properties.italic = parse_toggle(&value, "italic", "normal");
                style.style.run_properties.italic.is_some()
            }
            (NamespaceKind::Style, b"text-underline-style") => {
                style.style.run_properties.underline = parse_toggle(&value, "solid", "none");
                style.style.run_properties.underline.is_some()
            }
            (NamespaceKind::Style, b"text-line-through-type") if value == "none" => {
                style.style.run_properties.strike = Some(false);
                true
            }
            (NamespaceKind::Style, b"text-line-through-style") => {
                style.style.run_properties.strike = parse_toggle(&value, "solid", "none");
                style.style.run_properties.strike.is_some()
            }
            (NamespaceKind::Fo, b"color") => {
                style.style.run_properties.color = parse_rgb_color(&value).map(Color::Rgb);
                style.style.run_properties.color.is_some()
            }
            (NamespaceKind::Fo, b"font-size") => {
                style.style.run_properties.size_half_points = parse_half_points(&value);
                style.style.run_properties.size_half_points.is_some()
            }
            (NamespaceKind::Style, key) if font_names::hint(&mut style.style.font_hints, key, &value) => true,
            (NamespaceKind::Style, b"font-name") => {
                if value.is_empty() || value.len() > 255 { false } else {
                    style.style.font_face_name = Some(value.clone());
                    true
                }
            }
            (NamespaceKind::Fo, b"font-family") => {
                // Do NOT trim: a family name is free text the writer emits
                // verbatim, so trimming here would break the round-trip fixed
                // point for a padded name. Bound length only (matches FontName).
                if value.is_empty() || value.len() > 255 {
                    false
                } else {
                    style.style.run_properties.font_ref = Some(FontRef::Named(FontName {
                        name: if value.contains(['\'', '"', ',']) { font_names::first_family(&value).unwrap_or_else(|| value.clone()) } else { value.clone() },
                    }));
                    true
                }
            }
            (NamespaceKind::Style, b"text-position") => match parse_text_position(&value) {
                Some(alignment) => {
                    style.style.run_properties.vertical_alignment = Some(alignment);
                    true
                }
                None => false,
            },
            // Keyword-valued; tolerate insignificant surrounding whitespace a
            // producer may add (parity with parse_text_position).
            (NamespaceKind::Fo, b"text-transform") => match value.trim() {
                "uppercase" => {
                    style.style.run_properties.all_caps = Some(true);
                    true
                }
                "none" => {
                    style.style.run_properties.all_caps = Some(false);
                    true
                }
                _ => false,
            },
            (NamespaceKind::Fo, b"font-variant") => match value.trim() {
                "small-caps" => {
                    style.style.run_properties.small_caps = Some(true);
                    true
                }
                "normal" => {
                    style.style.run_properties.small_caps = Some(false);
                    true
                }
                _ => false,
            },
            _ => false,
        };
        if !mapped && !is_namespace_declaration(&attribute) {
            reporter.report(
                attribute_feature(reader, &attribute),
                ModelOutcome::Degraded,
            );
        }
    }
    for (index, locale) in locales.into_iter().enumerate() {
        if let Some(language) = locale.language {
            let tag = match locale.country {
                Some(country) => format!("{language}-{country}"),
                None => language,
            };
            let target = style.style.run_properties.language.get_or_insert_with(Default::default);
            match index {
                0 => target.value = Some(tag),
                1 => target.east_asia = Some(tag),
                _ => target.bidi = Some(tag),
            }
        } else if locale.country.is_some() {
            reporter.report(["odf.attribute.fo.country", "odf.attribute.style.country-asian",
                "odf.attribute.style.country-complex"][index].to_owned(), ModelOutcome::Degraded);
        }
    }
    // The model shares size and emphasis between Latin and East Asian scripts.
    // Compare after reading both attributes, independent of XML ordering.
    let western = &style.style.run_properties;
    for (key, differs) in [
        ("font-size-asian", asian.size_half_points.is_some() && asian.size_half_points != western.size_half_points),
        ("font-style-asian", asian.italic.is_some() && asian.italic != western.italic),
        ("font-weight-asian", asian.bold.is_some() && asian.bold != western.bold),
    ] {
        if differs { reporter.report(format!("odf.attribute.style.{key}"), ModelOutcome::Degraded); }
    }
    if window_color {
        // Automatic foreground takes precedence over the fallback color's opacity.
        style.style.run_properties.color = Some(Color::Auto);
        style.style.run_properties.no_text_fill = Some(false);
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn read_tab_stop(
    reader: &NsReader<&[u8]>,
    element: &BytesStart<'_>,
    reporter: &mut Reporter,
) -> Result<Option<casual_doc_model::v1::TabStop>, OdfError> {
    use casual_doc_model::v1::{TabAlignment, TabLeader, TabStop};
    let mut position = None;
    let mut alignment = TabAlignment::Start;
    let mut leader = None;
    let mut supported = true;
    for attribute in element.attributes() {
        let attribute = attribute.map_err(|_| OdfError::MalformedContent)?;
        if is_namespace_declaration(&attribute) {
            continue;
        }
        let (namespace, local) = reader.resolver().resolve_attribute(attribute.key);
        let value = decode_attribute(&attribute)?;
        match (namespace_kind(&namespace), local.as_ref(), value.trim()) {
            (NamespaceKind::Style, b"position", length) => {
                position = parse_length_to_twips(length).filter(|p| (0..=31680).contains(p));
                if position.is_some() { continue; }
            }
            (NamespaceKind::Style, b"type", "left") => continue,
            (NamespaceKind::Style, b"type", "center") => {
                alignment = TabAlignment::Center;
                continue;
            }
            (NamespaceKind::Style, b"type", "right") => {
                alignment = TabAlignment::End;
                continue;
            }
            (NamespaceKind::Style, b"type", _) => supported = false,
            (NamespaceKind::Style, b"leader-style", "none") => continue,
            (NamespaceKind::Style, b"leader-style", "dotted") => {
                leader = Some(TabLeader::Dot);
                continue;
            }
            _ => {}
        }
        reporter.report(attribute_feature(reader, &attribute), ModelOutcome::Degraded);
    }
    Ok(position.filter(|_| supported).map(|position_twips| TabStop {
        position_twips, alignment, leader,
    }))
}

fn read_paragraph_style_properties(
    reader: &NsReader<&[u8]>,
    element: &BytesStart<'_>,
    limits: OdfImportLimits,
    attributes: &mut usize,
    attribute_bytes: &mut usize,
    style: &mut OpenStyle,
    reporter: &mut Reporter,
) -> Result<(), OdfError> {
    if style.style.family != Some(StyleFamily::Paragraph) {
        count_and_report_attributes(
            reader,
            element,
            attributes,
            attribute_bytes,
            limits,
            reporter,
        )?;
        reporter.report(
            "odf.style.paragraph-properties.family".to_owned(),
            ModelOutcome::Degraded,
        );
        return Ok(());
    }
    // Resolve shorthand first, then side overrides regardless of XML order.
    let mut borders: [Option<BorderEdge>; 5] = Default::default();
    let mut padding = [None; 5];
    let composer_off = element.attributes().flatten().any(|a| {
        let (ns, name) = reader.resolver().resolve_attribute(a.key);
        loext_theme::matches_ns(&ns) && name.as_ref() == b"paragraph-composer"
            && decode_attribute(&a).ok().as_deref() == Some("false")
    });
    let mut widows = None;
    let mut orphans = None;
    for attribute in element.attributes() {
        let attribute = attribute.map_err(|_| OdfError::MalformedContent)?;
        count_attribute(&attribute, attributes, attribute_bytes, limits)?;
        let value = decode_attribute(&attribute)?;
        let (namespace, local) = reader.resolver().resolve_attribute(attribute.key);
        if default_hyphenation(style, &namespace, local.as_ref(), &value, reporter) {
            continue;
        }
        if namespace_kind(&namespace) == NamespaceKind::Fo {
            let key = local.as_ref();
            let border = key.starts_with(b"border");
            if let Some(suffix) = key.strip_prefix(b"border").or_else(|| key.strip_prefix(b"padding"))
                && let Some(i) = [b"".as_slice(), b"-top", b"-left", b"-bottom", b"-right"]
                    .iter().position(|name| *name == suffix)
            {
                if border {
                    if let Some(edge) = parse_fo_border(&value)
                        && matches!(edge.style.as_str(), "solid" | "none" | "dotted" | "dashed" | "double")
                    {
                        borders[i] = Some(edge);
                        continue;
                    }
                } else if let Some(twips) = parse_cell_padding(&value) {
                    padding[i] = Some(twips);
                    if twips % 20 == 0 && twips <= 620 { continue; }
                }
            }
        }
        let paragraph = &mut style.style.paragraph_properties;
        let mapped = match (namespace_kind(&namespace), local.as_ref()) {
            (NamespaceKind::Fo, b"background-color") => background(&value, &mut paragraph.shading),
            // Writer persists the inactive composer's limits on ordinary paragraphs.
            (NamespaceKind::Foreign, b"word-spacing-minimum" | b"word-spacing-maximum")
                if composer_off && loext_theme::matches_ns(&namespace) => {
                matches!((local.as_ref(), value.as_str()), (b"word-spacing-minimum", "75%") | (b"word-spacing-maximum", "133%"))
            }
            (NamespaceKind::Foreign, b"paragraph-composer") if loext_theme::matches_ns(&namespace)
                && value == "false" => true,
            (NamespaceKind::Foreign, b"tab-stop-distance") if loext_theme::matches_ns(&namespace)
                && parse_length_to_twips(&value) == Some(0) => true,
            (NamespaceKind::Fo, b"widows" | b"orphans") => {
                let target = if local.as_ref() == b"widows" { &mut widows } else { &mut orphans };
                *target = Some(value.clone());
                true
            }
            (NamespaceKind::Fo, b"hyphenation-ladder-count") if style.is_default => {
                style.style.consecutive_hyphen_limit = match value.trim() {
                    "no-limit" => Some(0),
                    n => n.parse::<i32>().ok().filter(|v| (1..=32767).contains(v)),
                };
                style.style.consecutive_hyphen_limit.is_some()
            }
            (NamespaceKind::Style, b"auto-text-indent") if value == "false" => true,
            (NamespaceKind::Style, b"justify-single-word") if value == "false" => true,
            (NamespaceKind::Style, b"tab-stop-distance") if style.is_default => {
                style.style.default_tab_stop = parse_length_to_twips(&value)
                    .filter(|value| (1..=31_680).contains(value));
                style.style.default_tab_stop.is_some()
            }
            (NamespaceKind::Style, b"contextual-spacing") => {
                paragraph.contextual_spacing = parse_toggle(&value, "true", "false");
                paragraph.contextual_spacing.is_some()
            }
            (NamespaceKind::Text, b"number-lines") => {
                paragraph.suppress_line_numbers = parse_toggle(&value, "false", "true");
                paragraph.suppress_line_numbers.is_some()
            }
            (NamespaceKind::Style, b"writing-mode") if value != "page" => {
                style.style.horizontal_ltr = match value.trim() {
                    "lr-tb" | "lr" => Some(true),
                    "rl-tb" | "rl" => Some(false),
                    _ => None,
                };
                paragraph.bidi = style.style.horizontal_ltr.map(|ltr| !ltr);
                paragraph.bidi.is_some()
            }
            (NamespaceKind::Style, b"text-autospace") if matches!(value.as_str(), "ideograph-alpha" | "none") => {
                paragraph.auto_space_de = Some(value == "ideograph-alpha");
                true
            }
            (NamespaceKind::Style, b"punctuation-wrap") => {
                paragraph.overflow_punct = parse_toggle(&value, "hanging", "simple");
                paragraph.overflow_punct.is_some()
            }
            (NamespaceKind::Style, b"line-break") => {
                paragraph.kinsoku = parse_toggle(&value, "strict", "normal");
                paragraph.kinsoku.is_some()
            }
            (NamespaceKind::Style, b"page-number") if value == "auto" => true,
            (NamespaceKind::Style, b"writing-mode") if value == "page" => true,
            (NamespaceKind::Style, b"font-independent-line-spacing") if value == "false" => true,
            (NamespaceKind::Text, b"line-number") if value == "0" => true,
            (NamespaceKind::Fo, b"hyphenation-keep") if value == "auto" => true,
            (NamespaceKind::Fo, b"text-align") => {
                style.style.physical_alignment = matches!(value.as_str(), "left" | "right");
                style.style.alignment = match value.as_str() {
                    "left" => Some(Alignment::Start),
                    "right" => Some(Alignment::End),
                    "start" => Some(Alignment::Start),
                    "end" => Some(Alignment::End),
                    "center" => Some(Alignment::Center),
                    "justify" => Some(Alignment::Justify),
                    _ => None,
                };
                style.style.alignment.is_some()
            }
            (NamespaceKind::Fo, b"margin-left") => {
                set_indent_field(paragraph, |indent| &mut indent.start_twips, &value)
            }
            (NamespaceKind::Fo, b"margin-right") => {
                set_indent_field(paragraph, |indent| &mut indent.end_twips, &value)
            }
            (NamespaceKind::Fo, b"text-indent") => match parse_length_to_twips(&value) {
                Some(twips) => {
                    let indent = paragraph.indentation.get_or_insert_with(Default::default);
                    if twips < 0 {
                        indent.hanging_twips = Some(-twips);
                    } else {
                        indent.first_line_twips = Some(twips);
                    }
                    true
                }
                None => false,
            },
            (NamespaceKind::Fo, b"margin-top") => {
                set_spacing_field(paragraph, |spacing| &mut spacing.before_twips, &value)
            }
            (NamespaceKind::Fo, b"margin-bottom") => {
                set_spacing_field(paragraph, |spacing| &mut spacing.after_twips, &value)
            }
            (NamespaceKind::Fo, b"line-height") => match value.strip_suffix('%') {
                Some(percent) => match percent.trim().parse::<u16>() {
                    Ok(percent) => {
                        paragraph
                            .spacing
                            .get_or_insert_with(Default::default)
                            .line_percent = Some(percent);
                        true
                    }
                    Err(_) => false,
                },
                None => match parse_length_to_twips(&value) {
                    Some(twips) if (1..=31_680).contains(&twips) => {
                        let spacing = paragraph.spacing.get_or_insert_with(Default::default);
                        spacing.line_rule = Some(LineRule::Exact);
                        spacing.line_twips = Some(twips);
                        spacing.line_percent = None;
                        true
                    }
                    _ => false,
                },
            },
            (NamespaceKind::Style, b"line-height-at-least") => match parse_length_to_twips(&value) {
                Some(twips) if (1..=31_680).contains(&twips) => {
                    let spacing = paragraph.spacing.get_or_insert_with(Default::default);
                    spacing.line_rule = Some(LineRule::AtLeast);
                    spacing.line_twips = Some(twips);
                    spacing.line_percent = None;
                    true
                }
                Some(0) => true,
                _ => false,
            },
            // Tri-state. ODF's explicit off (`auto` for keep-with-next and
            // keep-together, `auto`/`none` for break-before) is a CANCELLATION of
            // the parent style's value, not silence — the same distinction
            // `w:val="0"` makes in OOXML. It used to map only `always`/`page`,
            // so an explicit `auto` both lost its meaning and was reported as an
            // unmapped attribute, which is an over-report of a value we now
            // carry.
            (NamespaceKind::Fo, b"keep-with-next") => {
                paragraph.keep_next = keep_flag(&value, "always");
                paragraph.keep_next.is_some()
            }
            (NamespaceKind::Fo, b"keep-together") => {
                paragraph.keep_lines = keep_flag(&value, "always");
                paragraph.keep_lines.is_some()
            }
            (NamespaceKind::Fo, b"break-after") => {
                style.style.page_break_after = keep_flag(&value, "page");
                style.style.page_break_after.is_some()
            }
            (NamespaceKind::Fo, b"break-before") => {
                if value.trim() == "column" {
                    // A column break is paragraph-scoped in ODF but run-scoped in
                    // the model, so it is carried on the style and materialized as
                    // a leading inline break when the paragraph is built.
                    style.style.column_break_before = Some(true);
                    true
                } else {
                    let flag = keep_flag(&value, "page");
                    if flag == Some(false) {
                        // An explicit `auto`/`none` also cancels an inherited
                        // column break, mirroring the page flag's tri-state.
                        style.style.column_break_before = Some(false);
                    }
                    paragraph.page_break_before = flag;
                    paragraph.page_break_before.is_some()
                        || style.style.column_break_before.is_some()
                }
            }
            _ => false,
        };
        if !mapped && !is_namespace_declaration(&attribute) {
            reporter.report(
                attribute_feature(reader, &attribute),
                ModelOutcome::Degraded,
            );
        }
    }
    for i in 1..=4 {
        let space = padding[i].or(padding[0]);
        let Some(mut edge) = borders[i].as_ref().or(borders[0].as_ref()).cloned() else {
            if space.is_some_and(|n| n > 0) {
                reporter.report("odf.attribute.fo.padding".into(), ModelOutcome::Degraded);
            }
            continue;
        };
        edge.space_points = space.map(|n| ((n + 10) / 20).min(31) as u32);
        let target = &mut style.style.paragraph_properties.borders;
        match i {
            1 => target.top = Some(edge),
            2 => target.start = Some(edge),
            3 => target.bottom = Some(edge),
            _ => target.end = Some(edge),
        }
    }
    match (widows.as_deref(), orphans.as_deref()) {
        (Some("2"), Some("2")) => style.style.paragraph_properties.widow_control = Some(true),
        (Some("0"), Some("0")) | (Some("1"), Some("1")) => {
            style.style.paragraph_properties.widow_control = Some(false);
        }
        _ => {
            if widows.is_some() {
                reporter.report("odf.attribute.fo.widows".into(), ModelOutcome::Degraded);
            }
            if orphans.is_some() {
                reporter.report("odf.attribute.fo.orphans".into(), ModelOutcome::Degraded);
            }
        }
    }
    Ok(())
}

/// Reads a `style:table-properties` element, capturing `table:align` and the
/// table width (`style:width` absolute, `style:rel-width` relative). Borders,
/// shading, margins, and other table properties are reported and dropped.
fn read_table_style_properties(
    reader: &NsReader<&[u8]>,
    element: &BytesStart<'_>,
    limits: OdfImportLimits,
    attributes: &mut usize,
    attribute_bytes: &mut usize,
    style: &mut OpenStyle,
    reporter: &mut Reporter,
) -> Result<(), OdfError> {
    if style.style.family != Some(StyleFamily::Table) {
        count_and_report_attributes(
            reader,
            element,
            attributes,
            attribute_bytes,
            limits,
            reporter,
        )?;
        reporter.report(
            "odf.style.table-properties.family".to_owned(),
            ModelOutcome::Degraded,
        );
        return Ok(());
    }
    for attribute in element.attributes() {
        let attribute = attribute.map_err(|_| OdfError::MalformedContent)?;
        count_attribute(&attribute, attributes, attribute_bytes, limits)?;
        let value = decode_attribute(&attribute)?;
        let (namespace, local) = reader.resolver().resolve_attribute(attribute.key);
        let mapped = match (namespace_kind(&namespace), local.as_ref()) {
            (NamespaceKind::Fo, b"margin-left") => {
                style.style.table_indent_twips = parse_length_to_twips(&value);
                style.style.table_indent_twips.is_some()
            }
            (NamespaceKind::Fo, b"margin-top" | b"margin-bottom") => parse_length_to_twips(&value) == Some(0),
            (NamespaceKind::Style, b"writing-mode") => value == "page" || value == "lr-tb",
            (NamespaceKind::Table, b"border-model") if value == "collapsing" => true,
            (NamespaceKind::Table, b"align") => match value.trim() {
                "left" | "start" => {
                    style.style.table_alignment = Some(Alignment::Start);
                    true
                }
                "center" => {
                    style.style.table_alignment = Some(Alignment::Center);
                    true
                }
                "right" | "end" => {
                    style.style.table_alignment = Some(Alignment::End);
                    true
                }
                // `margins` has no model carrier (the model forbids Justify on a
                // table, so mapping it there would fail validation and abort the
                // whole import). Report and drop it instead.
                _ => false,
            },
            (NamespaceKind::Style, b"width") => match parse_length_to_twips(&value) {
                // Only one width survives in the model; a second (e.g. rel-width
                // already set) is reported rather than silently overwriting.
                Some(twips)
                    if (0..=31_680).contains(&twips) && style.style.table_width.is_none() =>
                {
                    style.style.table_width = Some(TableWidth {
                        value: twips,
                        width_type: WidthType::Dxa,
                    });
                    true
                }
                _ => false,
            },
            (NamespaceKind::Style, b"rel-width") => match value.trim().strip_suffix('%') {
                // ODF percent; the model stores fiftieths of a percent (Pct).
                Some(percent) => match percent.trim().parse::<i32>() {
                    Ok(percent)
                        if (0..=100).contains(&percent) && style.style.table_width.is_none() =>
                    {
                        style.style.table_width = Some(TableWidth {
                            value: percent * 50,
                            width_type: WidthType::Pct,
                        });
                        true
                    }
                    _ => false,
                },
                None => false,
            },
            _ => false,
        };
        if !mapped && !is_namespace_declaration(&attribute) {
            reporter.report(
                attribute_feature(reader, &attribute),
                ModelOutcome::Degraded,
            );
        }
    }
    Ok(())
}

/// Reads a `style:table-row-properties` element, capturing `style:row-height`
/// (exact) or `style:min-row-height` (at-least) into the style. Other row
/// properties (keep-together, background) are reported and dropped.
fn read_table_row_style_properties(
    reader: &NsReader<&[u8]>,
    element: &BytesStart<'_>,
    limits: OdfImportLimits,
    attributes: &mut usize,
    attribute_bytes: &mut usize,
    style: &mut OpenStyle,
    reporter: &mut Reporter,
) -> Result<(), OdfError> {
    if style.style.family != Some(StyleFamily::TableRow) {
        count_and_report_attributes(
            reader,
            element,
            attributes,
            attribute_bytes,
            limits,
            reporter,
        )?;
        reporter.report(
            "odf.style.table-row-properties.family".to_owned(),
            ModelOutcome::Degraded,
        );
        return Ok(());
    }
    // Writer may emit a cached row-height alongside an automatic minimum.
    // Resolve the three attributes as a set, independent of XML order.
    let (mut exact, mut minimum, mut optimal) = (None, None, None);
    for attribute in element.attributes() {
        let attribute = attribute.map_err(|_| OdfError::MalformedContent)?;
        count_attribute(&attribute, attributes, attribute_bytes, limits)?;
        let value = decode_attribute(&attribute)?;
        let (namespace, local) = reader.resolver().resolve_attribute(attribute.key);
        let mapped = match (namespace_kind(&namespace), local.as_ref()) {
            (NamespaceKind::Fo, b"keep-together") if value == "auto" => true,
            (NamespaceKind::Style, b"use-optimal-row-height") => {
                optimal = match value.trim() {
                    "true" | "1" => Some(true),
                    "false" | "0" => Some(false),
                    _ => None,
                };
                optimal.is_some()
            }
            (NamespaceKind::Style, key @ (b"row-height" | b"min-row-height")) => {
                let slot = if key == b"row-height" { &mut exact } else { &mut minimum };
                *slot = parse_length_to_twips(&value).filter(|n| (0..=31_680).contains(n));
                slot.is_some()
            }
            _ => false,
        };
        if !mapped && !is_namespace_declaration(&attribute) {
            reporter.report(
                attribute_feature(reader, &attribute),
                ModelOutcome::Degraded,
            );
        }
    }
    if exact.is_some() || minimum.is_some() || optimal == Some(true) {
        let fixed = exact.is_some() && optimal != Some(true);
        let value = if fixed { exact } else { minimum };
        style.style.row_height = RowHeight {
            value_twips: value.map(|v| v as u32),
            rule: value.map(|_| if fixed { HeightRule::Exact } else { HeightRule::AtLeast }),
        };
        style.style.explicit_row_height = true;
    }
    Ok(())
}

/// Reads a `style:table-cell-properties` element, capturing `fo:background-color`
/// (shading fill), `style:vertical-align`, `fo:border[-edge]`, and
/// `fo:padding[-edge]` (content margins). Wrap and other cell properties are
/// reported and dropped.
fn read_table_cell_style_properties(
    reader: &NsReader<&[u8]>,
    element: &BytesStart<'_>,
    limits: OdfImportLimits,
    attributes: &mut usize,
    attribute_bytes: &mut usize,
    style: &mut OpenStyle,
    reporter: &mut Reporter,
) -> Result<(), OdfError> {
    if style.style.family != Some(StyleFamily::TableCell) {
        count_and_report_attributes(
            reader,
            element,
            attributes,
            attribute_bytes,
            limits,
            reporter,
        )?;
        reporter.report(
            "odf.style.table-cell-properties.family".to_owned(),
            ModelOutcome::Degraded,
        );
        return Ok(());
    }
    for attribute in element.attributes() {
        let attribute = attribute.map_err(|_| OdfError::MalformedContent)?;
        count_attribute(&attribute, attributes, attribute_bytes, limits)?;
        let value = decode_attribute(&attribute)?;
        let (namespace, local) = reader.resolver().resolve_attribute(attribute.key);
        let mapped = match (namespace_kind(&namespace), local.as_ref()) {
            (NamespaceKind::Fo, b"background-color") => {
                // `transparent` is the ODF default (no fill): a recognized no-op,
                // not a degradation. Only an RGB value maps to a fill.
                if value.trim().eq_ignore_ascii_case("transparent") {
                    true
                } else {
                    match parse_rgb_color(&value) {
                        Some(color) => {
                            style.style.cell_shading_fill = Some(color);
                            true
                        }
                        None => false,
                    }
                }
            }
            (NamespaceKind::Style, b"vertical-align") => match value.trim() {
                "top" => {
                    style.style.cell_vertical_alignment = Some(CellVerticalAlignment::Top);
                    true
                }
                "middle" => {
                    style.style.cell_vertical_alignment = Some(CellVerticalAlignment::Center);
                    true
                }
                "bottom" => {
                    style.style.cell_vertical_alignment = Some(CellVerticalAlignment::Bottom);
                    true
                }
                // `automatic` is the default (no explicit alignment): a
                // recognized no-op rather than a degradation.
                "automatic" => true,
                _ => false,
            },
            (NamespaceKind::Fo, b"border") => match parse_fo_border(&value) {
                Some(edge) => {
                    let borders = &mut style.style.cell_borders;
                    borders.top = Some(edge.clone());
                    borders.start = Some(edge.clone());
                    borders.bottom = Some(edge.clone());
                    borders.end = Some(edge);
                    true
                }
                None => false,
            },
            (NamespaceKind::Fo, b"border-top") => set_cell_border(style, |b| &mut b.top, &value),
            (NamespaceKind::Fo, b"border-bottom") => {
                set_cell_border(style, |b| &mut b.bottom, &value)
            }
            (NamespaceKind::Fo, b"border-left") => set_cell_border(style, |b| &mut b.start, &value),
            (NamespaceKind::Fo, b"border-right") => set_cell_border(style, |b| &mut b.end, &value),
            (NamespaceKind::Fo, b"padding") => match parse_cell_padding(&value) {
                Some(twips) => {
                    let margins = &mut style.style.cell_margins;
                    margins.top_twips = Some(twips);
                    margins.start_twips = Some(twips);
                    margins.bottom_twips = Some(twips);
                    margins.end_twips = Some(twips);
                    true
                }
                None => false,
            },
            (NamespaceKind::Fo, b"padding-top") => {
                set_cell_padding(style, |m| &mut m.top_twips, &value)
            }
            (NamespaceKind::Fo, b"padding-bottom") => {
                set_cell_padding(style, |m| &mut m.bottom_twips, &value)
            }
            (NamespaceKind::Fo, b"padding-left") => {
                set_cell_padding(style, |m| &mut m.start_twips, &value)
            }
            (NamespaceKind::Fo, b"padding-right") => {
                set_cell_padding(style, |m| &mut m.end_twips, &value)
            }
            _ => false,
        };
        if !mapped && !is_namespace_declaration(&attribute) {
            reporter.report(
                attribute_feature(reader, &attribute),
                ModelOutcome::Degraded,
            );
        }
    }
    Ok(())
}

/// Reads the supported `<style:graphic-properties>` subset for a floating frame's
/// graphic style: `style:wrap` + `style:run-through` (the text wrap and z-band) and
/// the `fo:margin-*` text-exclusion distances. Positioning (`style:*-pos`/`-rel`) and
/// the contour are deferred to a later increment and reported. Distances that fail
/// to parse (negative/out-of-range) are dropped, never reaching validation.
/// Read the standard endpoints before collecting optional Writer stops.
fn read_draw_gradient(
    reader: &NsReader<&[u8]>,
    element: &BytesStart<'_>,
    limits: OdfImportLimits,
    attributes: &mut usize,
    attribute_bytes: &mut usize,
    gradients: &mut Gradients,
    active_gradient: &mut Option<String>,
    reporter: &mut Reporter,
) -> Result<(), OdfError> {
    let mut name: Option<String> = None;
    let mut style_kind: Option<OdfGradientKind> = None;
    let mut start_color: Option<RgbColor> = None;
    let mut end_color: Option<RgbColor> = None;
    let (mut angle, mut border) = (0,0);
    let mut intensity = [100000;2];
    let mut center = [0;2];
    for attribute in element.attributes() {
        let attribute = attribute.map_err(|_| OdfError::MalformedContent)?;
        count_attribute(&attribute, attributes, attribute_bytes, limits)?;
        let value = decode_attribute(&attribute)?;
        let (namespace, local) = reader.resolver().resolve_attribute(attribute.key);
        if namespace_kind(&namespace) != NamespaceKind::Draw {
            continue;
        }
        match local.as_ref() {
            b"name" => name = Some(value.trim().to_owned()),
            b"style" => {
                style_kind = Some(match value.trim() {
                    "linear" => OdfGradientKind::Linear,
                    "axial" => OdfGradientKind::Axial,
                    "radial" => OdfGradientKind::Radial,
                    "ellipsoid" | "rectangular" | "square" => {
                        reporter.report("odf.draw.gradient-style".into(), ModelOutcome::Degraded);
                        match value.trim() {
                            "ellipsoid" => OdfGradientKind::Ellipsoid,
                            "square" => OdfGradientKind::Square,
                            _ => OdfGradientKind::Rectangular,
                        }
                    }
                    _ => {
                        reporter
                            .report("odf.draw.gradient-style".to_owned(), ModelOutcome::Degraded);
                        OdfGradientKind::Radial
                    }
                });
            }
            b"start-color" => start_color = parse_rgb_color(value.trim()),
            b"end-color" => end_color = parse_rgb_color(value.trim()),
            b"angle" => match gradient_fill::angle(&value) {
                Some(v) => angle = v,
                None => reporter.report("odf.draw.gradient-angle".into(), ModelOutcome::Degraded),
            },
            b"start-intensity" | b"end-intensity" => match parse_opacity(&value) {
                Some(v) => intensity[usize::from(local.as_ref()==b"end-intensity")] = v,
                None => reporter.report("odf.draw.gradient-intensity".into(), ModelOutcome::Degraded),
            },
            b"border" if value.trim()=="0" => {}
            b"border" => match parse_opacity(&value) {
                Some(v) if v<100000 => border = v,
                _ => reporter.report("odf.draw.gradient-border".into(), ModelOutcome::Degraded),
            },
            b"cx" | b"cy" => match parse_opacity(&value) {
                Some(v) => center[usize::from(local.as_ref() == b"cy")] = v,
                None => reporter.report(attribute_feature(reader, &attribute), ModelOutcome::Degraded),
            },
            _ => reporter.report(attribute_feature(reader,&attribute),ModelOutcome::Degraded),
        }
    }
    let (Some(name), Some(start_color), Some(end_color)) = (name, start_color, end_color) else {
        reporter.report(
            "odf.draw.gradient-incomplete".to_owned(),
            ModelOutcome::Degraded,
        );
        return Ok(());
    };
    let kind = style_kind.unwrap_or(OdfGradientKind::Linear);
    if kind == OdfGradientKind::Radial && center != [50000,50000] {
        reporter.report("odf.draw.gradient-center".into(),ModelOutcome::Degraded);
    }
    *active_gradient = Some(name.clone());
    let gradient = OdfGradient {
        kind, angle, border, center,
        intensity,
        start_color: gradient_fill::scaled(start_color,intensity[0]),
        end_color: gradient_fill::scaled(end_color,intensity[1]),
        stops: Vec::new(), invalid_stops: false,
    };
    if gradients.insert(name, gradient).is_some() {
        reporter.report(
            "odf.draw.gradient-shadowed".to_owned(),
            ModelOutcome::Degraded,
        );
    }
    Ok(())
}

/// Parses one `<draw:stroke-dash>` definition (`draw:name`, `draw:style`,
/// `draw:dots1`/`-length`, `draw:dots2`/`-length`, `draw:distance`) into the dash
/// catalog. A missing `draw:style` defaults to `rect` (dashes); an absent dots count
/// or length defaults to 0; a non-parsing length is treated as absent. A definition
/// missing a name is reported and dropped (a referencing shape then keeps a solid
/// outline). The geometry is mapped to a model [`DashStyle`] preset at resolution.
fn read_draw_stroke_dash(
    reader: &NsReader<&[u8]>,
    element: &BytesStart<'_>,
    limits: OdfImportLimits,
    attributes: &mut usize,
    attribute_bytes: &mut usize,
    dashes: &mut DashDefs,
    reporter: &mut Reporter,
) -> Result<(), OdfError> {
    let mut name: Option<String> = None;
    let mut round = false;
    let mut dots1 = 0_u32;
    let mut dots1_len_emu = 0_i64;
    let mut dots2 = 0_u32;
    let mut dots2_len_emu = 0_i64;
    let mut distance_emu = 0_i64;
    for attribute in element.attributes() {
        let attribute = attribute.map_err(|_| OdfError::MalformedContent)?;
        count_attribute(&attribute, attributes, attribute_bytes, limits)?;
        let value = decode_attribute(&attribute)?;
        let (namespace, local) = reader.resolver().resolve_attribute(attribute.key);
        if namespace_kind(&namespace) != NamespaceKind::Draw {
            continue;
        }
        match local.as_ref() {
            b"name" => name = Some(value.trim().to_owned()),
            b"style" => round = value.trim() == "round",
            b"dots1" => dots1 = value.trim().parse::<u32>().unwrap_or(0),
            b"dots1-length" => dots1_len_emu = parse_emu(&value).unwrap_or(0),
            b"dots2" => dots2 = value.trim().parse::<u32>().unwrap_or(0),
            b"dots2-length" => dots2_len_emu = parse_emu(&value).unwrap_or(0),
            b"distance" => distance_emu = parse_emu(&value).unwrap_or(0),
            _ => {}
        }
    }
    let Some(name) = name else {
        reporter.report(
            "odf.draw.stroke-dash-incomplete".to_owned(),
            ModelOutcome::Degraded,
        );
        return Ok(());
    };
    let dash = OdfDashDef {
        round,
        dots1,
        dots1_len_emu,
        // A pattern with a zero dots2 count has no second part, so normalize its
        // length away (a stray length never leaks into the reverse match).
        dots2,
        dots2_len_emu: if dots2 == 0 { 0 } else { dots2_len_emu },
        distance_emu,
    };
    if dashes.insert(name, dash).is_some() {
        reporter.report(
            "odf.draw.stroke-dash-shadowed".to_owned(),
            ModelOutcome::Degraded,
        );
    }
    Ok(())
}

fn read_graphic_style_properties(
    reader: &NsReader<&[u8]>,
    element: &BytesStart<'_>,
    limits: OdfImportLimits,
    attributes: &mut usize,
    attribute_bytes: &mut usize,
    style: &mut OpenStyle,
    reporter: &mut Reporter,
) -> Result<(), OdfError> {
    if style.style.family != Some(StyleFamily::Graphic) {
        count_and_report_attributes(
            reader,
            element,
            attributes,
            attribute_bytes,
            limits,
            reporter,
        )?;
        reporter.report(
            "odf.style.graphic-properties.family".to_owned(),
            ModelOutcome::Degraded,
        );
        return Ok(());
    }
    // Fill parameters can precede draw:fill on the same element.
    let mut no_fill = false;
    let mut run_through = false;
    for attr in element.attributes() {
        let attr = attr.map_err(|_| OdfError::MalformedContent)?;
        let (ns, key) = reader.resolver().resolve_attribute(attr.key);
        if namespace_kind(&ns) == NamespaceKind::Draw && key.as_ref() == b"fill" {
            no_fill = decode_attribute(&attr)? == "none";
        } else if namespace_kind(&ns) == NamespaceKind::Style && key.as_ref() == b"wrap" {
            run_through = decode_attribute(&attr)? == "run-through";
        }
    }
    for attribute in element.attributes() {
        let attribute = attribute.map_err(|_| OdfError::MalformedContent)?;
        count_attribute(&attribute, attributes, attribute_bytes, limits)?;
        let value = decode_attribute(&attribute)?;
        let (namespace, local) = reader.resolver().resolve_attribute(attribute.key);
        let mapped = match (namespace_kind(&namespace), local.as_ref()) {
            (NamespaceKind::Draw, b"fill-hatch-name" | b"fill-image-name" | b"secondary-fill-color" | b"gradient-step-count"
                | b"fill-hatch-solid" | b"fill-image-width" | b"fill-image-height"
                | b"fill-image-ref-point" | b"fill-image-ref-point-x"
                | b"fill-image-ref-point-y" | b"tile-repeat-offset") if no_fill => true,
            (NamespaceKind::Style, b"repeat") if no_fill => true,
            (NamespaceKind::Foreign, b"decorative" | b"fill-use-slide-background")
                if loext_theme::matches_ns(&namespace) && value == "false" => true,
            (NamespaceKind::Foreign, b"shadow-blur") if loext_theme::matches_ns(&namespace) => {
                style.style.effects.shadow_blur = parse_emu(&value).filter(|v| (0..=MAX_EMU).contains(v));
                style.style.effects.shadow_blur.is_some()
            }
            (NamespaceKind::Style, b"wrap-contour" | b"flow-with-text") if value == "false" => true,
            (NamespaceKind::Style, b"writing-mode") if value == "lr-tb" => true,
            (NamespaceKind::Style, b"number-wrapped-paragraphs") if value == "no-limit" => true,
            (NamespaceKind::Draw, b"wrap-influence-on-position") if value == "once-concurrent"
                && run_through => true,
            (NamespaceKind::Fo, b"background-color") if value == "transparent" && no_fill => true,
            (NamespaceKind::Svg, b"stroke-linecap") if value == "butt" => true,
            (NamespaceKind::Fo, b"wrap-option") if value == "wrap" => true,
            (NamespaceKind::Fo, side @ (b"padding" | b"padding-left" | b"padding-top" | b"padding-right" | b"padding-bottom")) => {
                let length = parse_emu(&value).and_then(|n| i32::try_from(n).ok());
                let padding = &mut style.style.effects.padding;
                match side {
                    b"padding-left" => padding[0] = length,
                    b"padding-top" => padding[1] = length,
                    b"padding-right" => padding[2] = length,
                    b"padding-bottom" => padding[3] = length,
                    _ => {
                        for side in padding {
                            *side = side.or(length);
                        }
                    }
                }
                length.is_some()
            }
            (NamespaceKind::Draw, b"auto-grow-height") => {
                style.style.effects.grow_height = parse_toggle(&value, "true", "false");
                style.style.effects.grow_height.is_some()
            }
            (NamespaceKind::Draw, b"stroke-linejoin") if matches!(value.as_str(), "round" | "miter") => {
                style.style.effects.round_join = Some(value == "round");
                true
            }
            (NamespaceKind::Draw, b"textarea-horizontal-align") => {
                style.style.effects.text_alignment = match value.trim() {
                    "left" => Some(Alignment::Start),
                    "center" => Some(Alignment::Center),
                    "right" => Some(Alignment::End),
                    "justify" => Some(Alignment::Justify),
                    _ => None,
                };
                style.style.effects.text_alignment.is_some()
            }
            (NamespaceKind::Draw, b"textarea-vertical-align") => {
                use casual_doc_model::v1::TextBoxVerticalAnchor;
                style.style.effects.vertical_anchor = match value.trim() {
                    "top" => Some(TextBoxVerticalAnchor::Top),
                    "middle" => Some(TextBoxVerticalAnchor::Center),
                    "bottom" => Some(TextBoxVerticalAnchor::Bottom),
                    _ => None,
                };
                style.style.effects.vertical_anchor.is_some()
            }
            // Explicit identity filters require no pixel transformation.
            (NamespaceKind::Draw, b"red" | b"green" | b"blue" | b"contrast" | b"luminance")
                if value.trim() == "0%" => true,
            (NamespaceKind::Draw, b"gamma") if value.trim() == "100%" => true,
            (NamespaceKind::Draw, b"color-mode") if value.trim() == "standard" => true,
            (NamespaceKind::Draw, b"color-inversion") if value.trim() == "false" => true,
            (NamespaceKind::Draw, b"image-opacity") => {
                style.style.effects.image_opacity = parse_opacity(&value);
                style.style.effects.image_opacity.is_some()
            }
            (NamespaceKind::Draw, b"opacity") => {
                style.style.effects.fill_opacity = parse_opacity(&value);
                style.style.effects.fill_opacity.is_some()
            }
            (NamespaceKind::Draw, b"shadow") => {
                style.style.effects.shadow_visible = parse_toggle(&value, "visible", "hidden");
                style.style.effects.shadow_visible.is_some()
            }
            (NamespaceKind::Draw, b"shadow-color") => {
                style.style.effects.shadow_color = parse_rgb_color(&value);
                style.style.effects.shadow_color.is_some()
            }
            (NamespaceKind::Draw, b"shadow-opacity") => {
                style.style.effects.shadow_opacity = parse_opacity(&value);
                style.style.effects.shadow_opacity.is_some()
            }
            (NamespaceKind::Draw, b"shadow-offset-x" | b"shadow-offset-y") => {
                let offset = parse_offset_emu(&value);
                if local.as_ref() == b"shadow-offset-x" {
                    style.style.effects.shadow_x = offset;
                } else {
                    style.style.effects.shadow_y = offset;
                }
                offset.is_some()
            }
            (NamespaceKind::Foreign, b"allow-overlap")
                if matches!(&namespace, ResolveResult::Bound(uri)
                    if uri.as_ref() == b"urn:org:documentfoundation:names:experimental:office:xmlns:loext:1.0") => {
                style.style.effects.overlap = parse_toggle(&value, "true", "false");
                style.style.effects.overlap.is_some()
            }
            (NamespaceKind::Style, b"wrap") => {
                style.style.graphic_wrap = Some(value.trim().to_owned());
                true
            }
            (NamespaceKind::Style, b"run-through") => {
                style.style.graphic_run_through = Some(value.trim().to_owned());
                true
            }
            (
                NamespaceKind::Fo,
                name @ (b"margin-top" | b"margin-bottom" | b"margin-left" | b"margin-right"),
            ) => {
                // `parse_emu` rejects a negative/out-of-range distance; report the
                // drop rather than losing it silently (symmetric with the anchor
                // offset clamp), then default it to 0 at build time.
                let parsed = parse_emu(&value);
                if parsed.is_none() {
                    reporter.report(
                        "odf.style.graphic-margin-dropped".to_owned(),
                        ModelOutcome::Degraded,
                    );
                }
                match name {
                    b"margin-top" => style.style.graphic_margin_top = parsed,
                    b"margin-bottom" => style.style.graphic_margin_bottom = parsed,
                    b"margin-left" => style.style.graphic_margin_left = parsed,
                    _ => style.style.graphic_margin_right = parsed,
                }
                true
            }
            (NamespaceKind::Draw, b"fill") => {
                style.style.graphic_fill = Some(value.trim().to_owned());
                true
            }
            (NamespaceKind::Draw, b"fill-color") => {
                style.style.graphic_fill_color = parse_rgb_color(&value);
                style.style.graphic_fill_color.is_some()
            }
            (NamespaceKind::Draw, b"fill-gradient-name") => {
                style.style.graphic_fill_gradient_name = Some(value.trim().to_owned());
                true
            }
            (NamespaceKind::Draw, b"stroke") => {
                style.style.graphic_stroke = Some(value.trim().to_owned());
                true
            }
            (NamespaceKind::Draw, b"stroke-dash") => {
                style.style.graphic_stroke_dash_name = Some(value.trim().to_owned());
                true
            }
            (NamespaceKind::Svg, b"stroke-opacity") => {
                style.style.effects.stroke_opacity = parse_opacity(&value);
                style.style.effects.stroke_opacity.is_some()
            }
            (NamespaceKind::Svg, b"stroke-color") => {
                style.style.graphic_stroke_color = parse_rgb_color(&value);
                style.style.graphic_stroke_color.is_some()
            }
            (NamespaceKind::Svg, b"stroke-width") => {
                style.style.graphic_stroke_width = parse_emu(&value);
                style.style.graphic_stroke_width.is_some()
            }
            (NamespaceKind::Text, b"anchor-type") if value == "as-char" || floating_anchor_rels(&value).is_some() => {
                style.style.graphic_anchor = Some(value.clone());
                true
            }
            (NamespaceKind::Svg, b"x" | b"y") => {
                let target = if local.as_ref() == b"x" { &mut style.style.graphic_x } else { &mut style.style.graphic_y };
                *target = parse_offset_emu(&value);
                target.is_some()
            }
            (NamespaceKind::Style, b"horizontal-pos") => {
                style.style.graphic_horizontal_pos = Some(value.trim().to_owned());
                true
            }
            (NamespaceKind::Style, b"vertical-pos") => {
                style.style.graphic_vertical_pos = Some(value.trim().to_owned());
                true
            }
            (NamespaceKind::Style, b"horizontal-rel") => {
                style.style.graphic_horizontal_rel = Some(value.trim().to_owned());
                true
            }
            (NamespaceKind::Style, b"vertical-rel") => {
                style.style.graphic_vertical_rel = Some(value.trim().to_owned());
                true
            }
            (NamespaceKind::Draw | NamespaceKind::Style, b"mirror") => {
                style.style.graphic_mirror = Some(value.trim().to_owned());
                true
            }
            (NamespaceKind::Fo, b"clip") => {
                style.style.graphic_clip = picture_geometry::insets(&value);
                if style.style.graphic_clip.is_none() {
                    reporter.report("odf.style.graphic-clip-deferred".into(), ModelOutcome::Degraded);
                }
                true
            }
            (NamespaceKind::Fo, b"border") => {
                let trimmed = value.trim();
                style.style.explicit_graphic_border = true;
                // `none`/empty is a genuine no-border (nothing lost). A solid,
                // colored border maps to the model's stroke; any other form
                // (double/dashed/color-less) degrades to no border with a finding.
                if !(trimmed.is_empty() || trimmed == "none") {
                    match parse_graphic_border(trimmed) {
                        Some(border) => style.style.graphic_border = Some(border),
                        None => reporter.report(
                            "odf.style.graphic-border-dropped".to_owned(),
                            ModelOutcome::Degraded,
                        ),
                    }
                }
                true
            }
            _ => false,
        };
        if !mapped && !is_namespace_declaration(&attribute) {
            reporter.report(
                attribute_feature(reader, &attribute),
                ModelOutcome::Degraded,
            );
        }
    }
    Ok(())
}

/// Sets one edge of a table-cell style's borders from an `fo:border-*` value.
fn set_cell_border(
    style: &mut OpenStyle,
    edge: impl FnOnce(&mut TableBorders) -> &mut Option<BorderEdge>,
    value: &str,
) -> bool {
    match parse_fo_border(value) {
        Some(border) => {
            *edge(&mut style.style.cell_borders) = Some(border);
            true
        }
        None => false,
    }
}

/// Parses an `fo:padding[-edge]` length to twips within the model's cell-margin
/// domain (`0..=31_680`). Returns `None` (reported, dropped) for an unparseable
/// or out-of-domain value, so it never reaches validation and aborts the import.
fn parse_cell_padding(value: &str) -> Option<i32> {
    let twips = parse_length_to_twips(value)?;
    (0..=31_680).contains(&twips).then_some(twips)
}

/// Sets one edge of a table-cell style's content margins from an `fo:padding-*`
/// value.
fn set_cell_padding(
    style: &mut OpenStyle,
    edge: impl FnOnce(&mut CellMargins) -> &mut Option<i32>,
    value: &str,
) -> bool {
    match parse_cell_padding(value) {
        Some(twips) => {
            *edge(&mut style.style.cell_margins) = Some(twips);
            true
        }
        None => false,
    }
}

/// Parses an ODF `fo:border` compound value (`<width> <style> <color>`, any
/// subset, order-tolerant) into a `BorderEdge`. The style token is required and
/// stored verbatim; the width is bounded to the model's eighth-point domain and
/// the colour must be explicit sRGB. Returns `None` (reported) when no style
/// token is present or a token is out of domain.
fn parse_fo_border(value: &str) -> Option<BorderEdge> {
    let mut width = None;
    let mut color = None;
    let mut style = None;
    for token in value.split_whitespace() {
        if token.starts_with('#') {
            // A `#`-prefixed token must be a valid sRGB colour; a malformed one
            // (3-hex, non-hex) invalidates the border rather than being misread
            // as a style token.
            let rgb = parse_rgb_color(token)?;
            if color.is_some() {
                return None;
            }
            color = Some(rgb);
        } else if token.ends_with("pt") || absolute_points(token).is_some()
        {
            if width.is_some() {
                return None;
            }
            width = Some(parse_border_width_eighths(token)?);
        } else if matches!(token, "thin" | "medium" | "thick") {
            // The XSL-FO keyword widths; map to fixed eighth-points so the border
            // survives (re-exported as an explicit length, a stable fixed point).
            if width.is_some() {
                return None;
            }
            width = Some(match token {
                "thin" => 4,
                "medium" => 8,
                _ => 12,
            });
        } else {
            if style.is_some() {
                return None;
            }
            if token.is_empty() || token.len() > 32 {
                return None;
            }
            style = Some(token.to_owned());
        }
    }
    Some(BorderEdge {
        style: style?,
        size_eighth_points: width,
        color,
        space_points: None,
        theme_color: None,
    })
}

/// Parses an `fo:border` shorthand for a floating image into a solid outline
/// (RGB color + width in EMU). Only a `solid`, colored border is modeled; a
/// non-solid style keyword, a missing/duplicate token, or a missing color yields
/// `None` so the caller degrades the border to none with a finding. A missing
/// width defaults to 0 (a hairline). The EMU width round-trips through the
/// canonical `cm` form the exporter emits (a fixed point).
fn parse_graphic_border(value: &str) -> Option<(RgbColor, i64)> {
    let mut width: Option<i64> = None;
    let mut color: Option<RgbColor> = None;
    let mut solid = false;
    let mut had_style = false;
    for token in value.split_whitespace() {
        if token.starts_with('#') {
            if color.is_some() {
                return None;
            }
            color = Some(parse_rgb_color(token)?);
        } else if token.ends_with("cm")
            || token.ends_with("mm")
            || token.ends_with("in")
            || token.ends_with("pt")
            || token.ends_with("pc")
        {
            if width.is_some() {
                return None;
            }
            width = Some(parse_emu(token)?);
        } else {
            // A style keyword (`solid`/`dashed`/`double`/…). Only `solid` maps.
            if had_style {
                return None;
            }
            had_style = true;
            solid = token == "solid";
        }
    }
    if !solid {
        return None;
    }
    Some((color?, width.unwrap_or(0)))
}

/// Parses a border width length into eighth-points (`w:sz`, 1 eighth-pt =
/// 0.125pt), bounded to the model domain `0..=1024`. `pt` is exact; `cm`/`mm`/`in`
/// are rounded.
fn absolute_points(value: &str) -> Option<(&str, f64)> {
    [("cm", 72. / 2.54), ("mm", 72. / 25.4), ("in", 72.), ("pc", 12.)]
        .into_iter()
        .find_map(|(unit, scale)| value.strip_suffix(unit).map(|n| (n.trim(), scale)))
}

fn parse_border_width_eighths(token: &str) -> Option<u32> {
    let eighths = if let Some(pt) = token.strip_suffix("pt") {
        // 1 eighth-pt = 0.125pt, so eighths = round(thousandths-of-a-pt / 125).
        // Rounding (rather than requiring an exact 1/8-pt multiple) keeps an
        // off-grid width like 0.2pt instead of dropping the whole border, and is
        // exact for the boundary values the writer emits. Matches the cm/mm/in
        // path, which also rounds.
        let thousandths = parse_decimal_thousandths(pt.trim())?;
        u32::try_from(thousandths.checked_mul(8)?.checked_add(500)? / 1000).ok()?
    } else {
        let (number, pt_per_unit) = absolute_points(token)?;
        let pt: f64 = number.trim().parse().ok()?;
        let eighths = (pt * pt_per_unit * 8.0).round();
        if !eighths.is_finite() || eighths < 0.0 || eighths > f64::from(u32::MAX) {
            return None;
        }
        eighths as u32
    };
    (eighths <= 1024).then_some(eighths)
}

/// Parses a non-negative decimal into thousandths (integer arithmetic, at most
/// three fractional digits). Requires at least one digit.
fn parse_decimal_thousandths(value: &str) -> Option<i64> {
    let (whole, frac) = value.split_once('.').unwrap_or((value, ""));
    if whole.is_empty() && frac.is_empty() {
        return None;
    }
    if frac.len() > 3
        || !frac.bytes().all(|byte| byte.is_ascii_digit())
        || !whole.bytes().all(|byte| byte.is_ascii_digit())
    {
        return None;
    }
    let whole: i64 = if whole.is_empty() {
        0
    } else {
        whole.parse().ok()?
    };
    let thousandths: i64 = format!("{frac:0<3}").parse().ok()?;
    whole.checked_mul(1000)?.checked_add(thousandths)
}

/// Reads a `style:table-column-properties` element, capturing `style:column-width`
/// into the style. Other column properties (rel-width, break, optimal) are
/// reported and dropped.
fn read_table_column_style_properties(
    reader: &NsReader<&[u8]>,
    element: &BytesStart<'_>,
    limits: OdfImportLimits,
    attributes: &mut usize,
    attribute_bytes: &mut usize,
    style: &mut OpenStyle,
    reporter: &mut Reporter,
) -> Result<(), OdfError> {
    if style.style.family != Some(StyleFamily::TableColumn) {
        count_and_report_attributes(
            reader,
            element,
            attributes,
            attribute_bytes,
            limits,
            reporter,
        )?;
        reporter.report(
            "odf.style.table-column-properties.family".to_owned(),
            ModelOutcome::Degraded,
        );
        return Ok(());
    }
    for attribute in element.attributes() {
        let attribute = attribute.map_err(|_| OdfError::MalformedContent)?;
        count_attribute(&attribute, attributes, attribute_bytes, limits)?;
        let value = decode_attribute(&attribute)?;
        let (namespace, local) = reader.resolver().resolve_attribute(attribute.key);
        let mapped = if namespace_kind(&namespace) == NamespaceKind::Style
            && local.as_ref() == b"column-width"
        {
            // Bound to the model's GridColumn domain: an out-of-range width would
            // otherwise fail whole-document validation. Drop it with a finding
            // instead of aborting an otherwise-valid table.
            match parse_length_to_twips(&value) {
                Some(twips) if (0..=MAX_COLUMN_WIDTH_TWIPS).contains(&twips) => {
                    style.style.column_width_twips = Some(twips);
                    true
                }
                _ => false,
            }
        } else {
            false
        };
        if !mapped && !is_namespace_declaration(&attribute) {
            reporter.report(
                attribute_feature(reader, &attribute),
                ModelOutcome::Degraded,
            );
        }
    }
    Ok(())
}

/// Sets an `Indentation` twips field from a length string, allocating the
/// `Indentation` on first use. Returns whether the length parsed.
fn set_indent_field(
    paragraph: &mut ParagraphProperties,
    field: impl FnOnce(&mut Indentation) -> &mut Option<i32>,
    value: &str,
) -> bool {
    match parse_length_to_twips(value) {
        Some(twips) => {
            *field(paragraph.indentation.get_or_insert_with(Default::default)) = Some(twips);
            true
        }
        None => false,
    }
}

/// Sets a `Spacing` twips field from a length string, allocating the `Spacing`
/// on first use. Returns whether the length parsed.
fn set_spacing_field(
    paragraph: &mut ParagraphProperties,
    field: impl FnOnce(&mut Spacing) -> &mut Option<i32>,
    value: &str,
) -> bool {
    match parse_length_to_twips(value) {
        Some(twips) => {
            *field(paragraph.spacing.get_or_insert_with(Default::default)) = Some(twips);
            true
        }
        None => false,
    }
}

/// Parses an ODF length into twips (1/1440 in). `pt` is exactly reversible with
/// the writer's `twips_to_pt`; `cm`/`mm`/`in` are accepted (rounded) for real
/// producer input. Any other unit or a malformed value returns `None`.
fn parse_length_to_twips(value: &str) -> Option<i32> {
    let value = value.trim();
    if let Some(pt) = value.strip_suffix("pt") {
        return parse_pt_to_twips(pt.trim());
    }
    let (number, twips_per_unit) = if let Some(cm) = value.strip_suffix("cm") {
        (cm, 1440.0 / 2.54)
    } else if let Some(mm) = value.strip_suffix("mm") {
        (mm, 1440.0 / 25.4)
    } else if let Some(inch) = value.strip_suffix("in") {
        (inch, 1440.0)
    } else {
        return None;
    };
    let parsed: f64 = number.trim().parse().ok()?;
    let twips = (parsed * twips_per_unit).round();
    if twips.is_finite() && twips.abs() < f64::from(i32::MAX) {
        Some(twips as i32)
    } else {
        None
    }
}

/// Exactly parses a decimal `pt` value into twips (1 twip = 0.05pt). Integer
/// arithmetic avoids float error, and a value not on a twip boundary (finer than
/// 0.05pt) returns `None`.
fn parse_pt_to_twips(number: &str) -> Option<i32> {
    let (negative, number) = match number.strip_prefix('-') {
        Some(rest) => (true, rest),
        None => (false, number),
    };
    let (whole, frac) = number.split_once('.').unwrap_or((number, ""));
    // Require at least one digit so "pt", ".pt", "-pt" are rejected (reported),
    // not silently accepted as a zero length.
    if whole.is_empty() && frac.is_empty() {
        return None;
    }
    if frac.len() > 2 || !frac.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    let whole: i64 = if whole.is_empty() {
        0
    } else if whole.bytes().all(|byte| byte.is_ascii_digit()) {
        whole.parse().ok()?
    } else {
        return None;
    };
    let hundredths: i64 = format!("{frac:0<2}").parse().ok()?;
    let total_hundredths = whole.checked_mul(100)?.checked_add(hundredths)?;
    if total_hundredths % 5 != 0 {
        return None;
    }
    let twips = total_hundredths / 5;
    let twips = i32::try_from(if negative { -twips } else { twips }).ok()?;
    // Exclude i32::MIN: a hanging indent negates the value (`-twips`), which would
    // overflow for MIN. The cm/mm/in path already excludes this magnitude.
    (twips != i32::MIN).then_some(twips)
}

fn parse_toggle(value: &str, enabled: &str, disabled: &str) -> Option<bool> {
    match value {
        value if value == enabled => Some(true),
        value if value == disabled => Some(false),
        _ => None,
    }
}

/// Maps an ODF `style:text-position` value to a vertical alignment. Accepts the
/// `super`/`sub` keywords the writer emits and the `<percent> [<percent>]` form
/// real producers use (positive rise → superscript, negative → subscript, `0%`
/// baseline → none). The optional second (size) token is not modeled.
fn parse_text_position(value: &str) -> Option<VerticalAlignment> {
    let first = value.split_whitespace().next()?;
    if first == "super" {
        return Some(VerticalAlignment::Superscript);
    }
    if first == "sub" {
        return Some(VerticalAlignment::Subscript);
    }
    let percent: i32 = first.strip_suffix('%')?.parse().ok()?;
    if percent > 0 {
        Some(VerticalAlignment::Superscript)
    } else if percent < 0 {
        Some(VerticalAlignment::Subscript)
    } else {
        None
    }
}

fn background(value: &str, shading: &mut Shading) -> bool {
    let fill = parse_rgb_color(value);
    let fill_none = value.trim() == "transparent";
    if fill.is_none() && !fill_none { return false; }
    *shading = Shading { fill, fill_none, ..Default::default() };
    true
}

fn parse_rgb_color(value: &str) -> Option<RgbColor> {
    let value = value.strip_prefix('#')?;
    if value.len() != 6 || !value.is_ascii() {
        return None;
    }
    Some(RgbColor {
        r: u8::from_str_radix(&value[0..2], 16).ok()?,
        g: u8::from_str_radix(&value[2..4], 16).ok()?,
        b: u8::from_str_radix(&value[4..6], 16).ok()?,
    })
}

#[test]
fn absolute_font_and_border_units() {
    assert_eq!(parse_half_points("1pc"), Some(24));
    assert_eq!(parse_half_points("0.125in"), Some(18));
    assert_eq!(parse_half_points("10.25pt"), None);
    assert_eq!(parse_fo_border("0.125pc solid #123456"), parse_fo_border("1.5pt solid #123456"));
}

fn parse_half_points(value: &str) -> Option<u32> {
    // Only accept exact half-points. Keep the unsupported-value finding otherwise.
    if !value.ends_with("pt") {
        let (number, points) = absolute_points(value)?;
        let size = number.parse::<f64>().ok()? * points * 2.;
        return ((1.0..=65534.).contains(&size) && (size-size.round()).abs()<1e-9)
            .then(|| size.round() as u32);
    }
    let value = value.strip_suffix("pt")?;
    let (whole, fraction) = value.split_once('.').unwrap_or((value, ""));
    let whole = whole.parse::<u32>().ok()?;
    let scale = 10_u32.checked_pow(u32::try_from(fraction.len()).ok()?)?;
    let fraction = if fraction.is_empty() {
        0
    } else {
        fraction.parse::<u32>().ok()?
    };
    let doubled_fraction = fraction.checked_mul(2)?;
    if doubled_fraction % scale != 0 {
        return None;
    }
    let result = whole
        .checked_mul(2)?
        .checked_add(doubled_fraction / scale)?;
    (1..=65_534).contains(&result).then_some(result)
}

/// Imports standalone ODT `content.xml` bytes under explicit bounds.
pub fn import_content_xml(
    bytes: &[u8],
    expected_version: OdfVersion,
    limits: OdfImportLimits,
) -> Result<OdtImport, OdfError> {
    import_content_xml_with_cancellation(
        bytes,
        expected_version,
        limits,
        &CancellationToken::default(),
    )
}

/// Imports standalone ODT `content.xml` while honoring cooperative cancellation.
pub fn import_content_xml_with_cancellation(
    bytes: &[u8],
    expected_version: OdfVersion,
    limits: OdfImportLimits,
    cancellation: &CancellationToken,
) -> Result<OdtImport, OdfError> {
    import_content_xml_with_styles_and_cancellation(
        bytes,
        None,
        expected_version,
        limits,
        cancellation,
    )
}

pub(crate) fn import_content_xml_with_styles_and_cancellation(
    bytes: &[u8],
    styles_bytes: Option<&[u8]>,
    expected_version: OdfVersion,
    limits: OdfImportLimits,
    cancellation: &CancellationToken,
) -> Result<OdtImport, OdfError> {
    import_text_flow(
        bytes,
        styles_bytes,
        expected_version,
        limits,
        cancellation,
        None,
        None,
    )
}

/// Imports a header or footer region through the BODY's pipeline (`docs/109`
/// HF-210): `bytes` is a synthetic `content.xml` whose `office:text` holds the
/// region's own children, and `styles_bytes` is the package's `styles.xml`, so
/// the region's automatic and named styles resolve exactly as the body's do.
/// Paragraph and run formatting, tables, pictures, hyperlinks, fields and
/// bookmarks all arrive as they would in the body — one pipeline for every
/// block container, not a reduced one for page regions.
///
/// `salt` names the region. It is folded into the id namespace, so two regions
/// with identical content (a default and an even header both reading "Draft")
/// still mint distinct node ids, and none collide with the body's.
pub(crate) fn import_region_flow(
    package: &mut crate::OdtPackage<'_>,
    bytes: &[u8],
    styles_bytes: &[u8],
    expected_version: OdfVersion,
    limits: OdfImportLimits,
    cancellation: &CancellationToken,
    salt: &[u8],
) -> Result<OdtImport, OdfError> {
    import_text_flow(
        bytes,
        Some(styles_bytes),
        expected_version,
        limits,
        cancellation,
        Some(salt),
        Some(package),
    )
}

/// The one text-flow importer behind the body and the page regions.
pub(crate) fn import_text_flow(
    bytes: &[u8],
    styles_bytes: Option<&[u8]>,
    expected_version: OdfVersion,
    limits: OdfImportLimits,
    cancellation: &CancellationToken,
    salt: Option<&[u8]>,
    mut package: Option<&mut crate::OdtPackage<'_>>,
) -> Result<OdtImport, OdfError> {
    limits.validate()?;
    enforce("odf_content_bytes", bytes.len(), limits.max_content_bytes)?;
    if let Some(styles_bytes) = styles_bytes {
        enforce(
            "odf_styles_bytes",
            styles_bytes.len(),
            limits.max_styles_bytes,
        )?;
    }
    check_cancelled(cancellation)?;

    let mut reporter = Reporter::new(limits.max_report_features);
    let style_catalog = parse_style_catalog(
        bytes,
        styles_bytes,
        expected_version,
        limits,
        cancellation,
        &mut reporter,
    )?;
    // The named draw definitions a shape's fill/stroke may reference, bundled once for
    // the shape builders below (`style_catalog` is immutable from here on).
    let draw_defs = DrawDefs {
        gradients: &style_catalog.gradients,
        dashes: &style_catalog.dashes,
    };

    let mut reader = NsReader::from_reader(bytes);
    reader
        .resolver_mut()
        .set_max_declarations_per_element(MAX_NAMESPACE_DECLARATIONS_PER_ELEMENT);
    let mut buffer = Vec::new();
    let mut depth = 0_usize;
    let mut elements = 0_usize;
    let mut attributes = 0_usize;
    let mut attribute_bytes = 0_usize;
    let mut text_bytes = 0_usize;
    let mut inline_nodes = 0_usize;
    let mut root_seen = false;
    let mut root_closed = false;
    let mut body_seen = false;
    let mut body_depth = None;
    let mut text_body_depth = None;
    let mut automatic_styles_depth = None;
    let mut leaf_depth = None;
    let mut body_kind_seen = false;
    let mut current = None;
    let mut active_link = None;
    let mut paragraphs = Vec::new();
    let mut blocks = Vec::new();
    let mut open_tables = Vec::new();
    let mut bookmarks = Vec::new();
    let mut open_bookmarks = BTreeMap::new();
    let mut active_run_properties = RunProperties::default();
    let mut open_spans = Vec::new();
    let mut open_lists = Vec::new();
    let mut open_list_items = Vec::new();
    let mut list_count = 0_usize;
    let mut list_instances = BTreeMap::new();
    let mut list_overrides: BTreeMap<(usize, u8), u16> = BTreeMap::new();
    let mut sizes = picture_geometry::Sizes::default();
    let mut drawings: Vec<DrawingDraft> = Vec::new();
    let mut anchored_drawings: Vec<AnchoredDrawingDraft> = Vec::new();
    let mut shapes: Vec<ShapeDraft> = Vec::new();
    let mut groups: Vec<GroupDraft> = Vec::new();
    let mut comments: Vec<CommentDraft> = Vec::new();
    let mut table_count = 0_usize;
    let mut table_row_count = 0_usize;
    let mut table_cell_count = 0_usize;
    let mut notes = Vec::new();
    let mut note_source_ids = BTreeSet::new();
    let mut open_note = None;
    let mut open_toc: Option<OpenToc> = None;
    let mut revision_meta: BTreeMap<String, RevisionMeta> = BTreeMap::new();
    let mut open_revision: Option<OpenRevision> = None;
    let mut form_controls: BTreeMap<String, FormControlDraft> = BTreeMap::new();
    // The outermost open `text:section` (nested ones are not tracked) and the
    // body-level section timeline it feeds, plus the master page currently in
    // force for master-page transition detection.
    let mut open_sections: Vec<OpenSection> = Vec::new();
    let mut section_events: Vec<SectionEvent> = Vec::new();
    let mut current_master: Option<String> = None;

    loop {
        check_cancelled(cancellation)?;
        let event = reader
            .read_event_into(&mut buffer)
            .map_err(|_| OdfError::MalformedContent)?;
        match event {
            Event::Eof => break,
            Event::DocType(_) => return Err(OdfError::MalformedContent),
            Event::Start(element) => {
                if leaf_depth.is_some() {
                    return Err(OdfError::MalformedContent);
                }
                depth = depth.checked_add(1).ok_or(OdfError::MalformedContent)?;
                enforce("odf_content_xml_depth", depth, limits.max_xml_depth)?;
                elements = checked_increment(elements)?;
                enforce(
                    "odf_content_xml_elements",
                    elements,
                    limits.max_xml_elements,
                )?;
                validate_name(&element, limits)?;
                let name = resolved_name(&reader, &element);
                if is_active(&name) {
                    // Drop the active-content subtree with a security finding
                    // rather than aborting an otherwise-valid document; it is
                    // never modeled or re-emitted. skip_active_subtree consumes
                    // the matching `End`, so undo the `Start` depth increment.
                    reporter.report(ACTIVE_CONTENT_FINDING.to_owned(), ModelOutcome::Degraded);
                    count_attributes_only(&element, &mut attributes, &mut attribute_bytes, limits)?;
                    skip_active_subtree(
                        &mut reader,
                        limits,
                        depth,
                        &mut elements,
                        &mut attributes,
                        &mut attribute_bytes,
                        cancellation,
                    )?;
                    depth = depth.checked_sub(1).ok_or(OdfError::MalformedContent)?;
                    buffer.clear();
                    continue;
                }
                if !root_seen {
                    if depth != 1 || !is_name(&name, NamespaceKind::Office, b"document-content") {
                        return Err(OdfError::MalformedContent);
                    }
                    root_seen = true;
                    let version = read_version(
                        &reader,
                        &element,
                        &mut attributes,
                        &mut attribute_bytes,
                        limits,
                        &mut reporter,
                    )?;
                    if version != expected_version {
                        return Err(OdfError::ManifestMismatch);
                    }
                } else if depth == 2 && is_name(&name, NamespaceKind::Office, b"automatic-styles") {
                    automatic_styles_depth = Some(depth);
                    count_attributes_only(&element, &mut attributes, &mut attribute_bytes, limits)?;
                } else if automatic_styles_depth.is_some() {
                    count_attributes_only(&element, &mut attributes, &mut attribute_bytes, limits)?;
                } else {
                    if root_closed {
                        return Err(OdfError::MalformedContent);
                    }
                    if text_body_depth.is_some()
                        && current.is_some()
                        && is_name(&name, NamespaceKind::Text, b"note")
                    {
                        start_note(
                            &reader,
                            &element,
                            depth,
                            limits,
                            &mut attributes,
                            &mut attribute_bytes,
                            &mut current,
                            &mut active_link,
                            &mut active_run_properties,
                            &mut open_spans,
                            &mut open_lists,
                            &mut open_list_items,
                            &mut open_bookmarks,
                            &open_tables,
                            &notes,
                            &mut note_source_ids,
                            &mut open_note,
                            &mut reporter,
                        )?;
                    } else if open_note
                        .as_ref()
                        .is_some_and(|note: &OpenNote| note.body_depth.is_none())
                    {
                        if !process_note_container_start(
                            &reader,
                            &element,
                            &name,
                            depth,
                            limits,
                            &mut attributes,
                            &mut attribute_bytes,
                            &mut open_note,
                            false,
                            &mut reporter,
                        )? {
                            return Err(OdfError::MalformedContent);
                        }
                    } else if text_body_depth.is_some()
                        && current.is_none()
                        && is_name(&name, NamespaceKind::Text, b"list")
                    {
                        start_list(
                            &reader,
                            &element,
                            depth,
                            limits,
                            &mut attributes,
                            &mut attribute_bytes,
                            &mut open_lists,
                            &open_list_items,
                            &mut list_count,
                            &mut list_instances,
                            &style_catalog.lists,
                            &mut reporter,
                        )?;
                    } else if text_body_depth.is_some()
                        && current.is_none()
                        && is_name(&name, NamespaceKind::Text, b"list-item")
                    {
                        start_list_item(
                            &reader,
                            &element,
                            depth,
                            limits,
                            &mut attributes,
                            &mut attribute_bytes,
                            &open_lists,
                            &mut open_list_items,
                            &mut list_overrides,
                            &mut reporter,
                        )?;
                    } else if text_body_depth.is_some()
                        && current.is_none()
                        && open_tables.is_empty()
                        && open_note.is_none()
                        && open_toc.is_none()
                        && open_sections.is_empty()
                        && is_name(&name, NamespaceKind::Text, b"section")
                    {
                        // A top-level `text:section` opens a mid-flow column
                        // layout (the body keeps flowing; the model expresses it
                        // as a continuous section boundary). Only the outermost
                        // section is tracked — nested ones cannot nest in the
                        // model and stay reported as degraded elements.
                        let style_name = start_text_section(
                            &reader,
                            &element,
                            limits,
                            &mut attributes,
                            &mut attribute_bytes,
                            &mut reporter,
                        )?;
                        // An unnamed section resolves to no column style, which
                        // folds away as a single-column no-op downstream.
                        section_events.push(SectionEvent {
                            kind: SectionEventKind::SectionStart(style_name.unwrap_or_default()),
                            index: blocks.len(),
                        });
                        open_sections.push(OpenSection { depth });
                    } else if text_body_depth.is_some()
                        && current.is_none()
                        && name.namespace == NamespaceKind::Table
                    {
                        process_table_start(
                            &reader,
                            &element,
                            &name,
                            depth,
                            limits,
                            &mut attributes,
                            &mut attribute_bytes,
                            &mut open_tables,
                            &mut table_count,
                            &mut leaf_depth,
                            &style_catalog.automatic,
                            &mut reporter,
                        )?;
                    } else if text_body_depth.is_some()
                        && current.is_some()
                        && is_name(&name, NamespaceKind::Draw, b"g")
                    {
                        // Sub-parse a multi-child shape group off the main loop;
                        // parse_draw_group consumes the matching `End`, so undo this
                        // `Start`'s depth increment below.
                        if let Some(group) = parse_draw_group(
                            &mut reader,
                            &element,
                            depth,
                            limits,
                            &mut elements,
                            &mut attributes,
                            &mut attribute_bytes,
                            &mut text_bytes,
                            &style_catalog.automatic,
                            draw_defs,
                            cancellation,
                            &mut reporter,
                        )? {
                            let index = groups.len();
                            groups.push(group);
                            inline_nodes = checked_increment(inline_nodes)?;
                            enforce(
                                "odf_content_inline_nodes",
                                inline_nodes,
                                limits.max_inline_nodes,
                            )?;
                            push_inline_draft(
                                current.as_mut().ok_or(OdfError::MalformedContent)?,
                                &mut active_link,
                                InlineDraft::Group(index),
                            );
                        }
                        depth = depth.checked_sub(1).ok_or(OdfError::MalformedContent)?;
                    } else if text_body_depth.is_some()
                        && current.is_some()
                        && is_name(&name, NamespaceKind::Draw, b"frame")
                    {
                        // Sub-parse the frame subtree off the main state machine.
                        // parse_draw_frame consumes the matching `End`, so the
                        // depth increment made for this `Start` is undone below.
                        if let Some(content) = parse_draw_frame(
                            package.as_deref_mut(), &mut sizes,
                            &mut reader,
                            &element,
                            depth,
                            limits,
                            &mut elements,
                            &mut attributes,
                            &mut attribute_bytes,
                            &mut text_bytes,
                            &style_catalog.automatic,
                            cancellation,
                            &mut reporter,
                        )? {
                            let draft = match content {
                                FrameContent::Image(image) => {
                                    let index = drawings.len();
                                    drawings.push(image);
                                    InlineDraft::Drawing(index)
                                }
                                FrameContent::TextBox(text_box) => {
                                    let extent = match (text_box.width_emu, text_box.height_emu) {
                                        (Some(width), Some(height)) => Some((width, height)),
                                        _ => None,
                                    };
                                    InlineDraft::TextBox {
                                        appearance: text_box.appearance,
                                        body: text_box.body,
                                        extent,
                                    }
                                }
                                FrameContent::AnchoredImage(anchored) => {
                                    let index = anchored_drawings.len();
                                    anchored_drawings.push(anchored);
                                    InlineDraft::AnchoredDrawing(index)
                                }
                            };
                            inline_nodes = checked_increment(inline_nodes)?;
                            enforce(
                                "odf_content_inline_nodes",
                                inline_nodes,
                                limits.max_inline_nodes,
                            )?;
                            push_inline_draft(
                                current.as_mut().ok_or(OdfError::MalformedContent)?,
                                &mut active_link,
                                draft,
                            );
                        }
                        depth = depth.checked_sub(1).ok_or(OdfError::MalformedContent)?;
                    } else if let Some(geometry) = text_body_depth
                        .is_some()
                        .then(|| {
                            current
                                .is_some()
                                .then(|| draw_shape_geometry(&name))
                                .flatten()
                        })
                        .flatten()
                    {
                        // Sub-parse an open standalone box shape off the main loop;
                        // parse_draw_shape consumes the matching `End`, so undo this
                        // `Start`'s depth increment below.
                        if let Some(shape) = parse_draw_shape(
                            &mut reader,
                            &element,
                            geometry,
                            depth,
                            limits,
                            &mut elements,
                            &mut attributes,
                            &mut attribute_bytes,
                            &style_catalog.automatic,
                            draw_defs,
                            cancellation,
                            &mut reporter,
                        )? {
                            let node = gradient_fill::place(shape, &mut shapes, &mut anchored_drawings,
                            package.as_deref_mut(), limits, &mut reporter);
                            inline_nodes = checked_increment(inline_nodes)?;
                            enforce(
                                "odf_content_inline_nodes",
                                inline_nodes,
                                limits.max_inline_nodes,
                            )?;
                            push_inline_draft(
                                current.as_mut().ok_or(OdfError::MalformedContent)?,
                                &mut active_link,
                                node,
                            );
                        }
                        depth = depth.checked_sub(1).ok_or(OdfError::MalformedContent)?;
                    } else if text_body_depth.is_some()
                        && current.is_some()
                        && is_name(&name, NamespaceKind::Draw, b"line")
                    {
                        // Sub-parse an open standalone line off the main loop;
                        // parse_draw_line consumes the matching `End`, so undo this
                        // `Start`'s depth increment below.
                        if let Some(shape) = parse_draw_line(
                            &mut reader,
                            &element,
                            depth,
                            limits,
                            &mut elements,
                            &mut attributes,
                            &mut attribute_bytes,
                            &style_catalog.automatic,
                            draw_defs,
                            cancellation,
                            &mut reporter,
                        )? {
                            let node = gradient_fill::place(shape, &mut shapes, &mut anchored_drawings,
                            package.as_deref_mut(), limits, &mut reporter);
                            inline_nodes = checked_increment(inline_nodes)?;
                            enforce(
                                "odf_content_inline_nodes",
                                inline_nodes,
                                limits.max_inline_nodes,
                            )?;
                            push_inline_draft(
                                current.as_mut().ok_or(OdfError::MalformedContent)?,
                                &mut active_link,
                                node,
                            );
                        }
                        depth = depth.checked_sub(1).ok_or(OdfError::MalformedContent)?;
                    } else if text_body_depth.is_some()
                        && current.is_some()
                        && is_name(&name, NamespaceKind::Office, b"annotation")
                    {
                        // Sub-parse the annotation subtree off the main state
                        // machine into a comment anchor. parse_annotation consumes
                        // the matching `End`, so undo this `Start`'s depth increment
                        // below. A `CommentReference` is a leaf inline (the model
                        // permits it inside a hyperlink wrapper, unlike a field), so
                        // this branch does not gate on `active_link`.
                        let draft = parse_annotation(
                            &mut reader,
                            &element,
                            depth,
                            limits,
                            &mut elements,
                            &mut attributes,
                            &mut attribute_bytes,
                            &mut text_bytes,
                            cancellation,
                            &mut reporter,
                        )?;
                        let index = comments.len();
                        comments.push(draft);
                        inline_nodes = checked_increment(inline_nodes)?;
                        enforce(
                            "odf_content_inline_nodes",
                            inline_nodes,
                            limits.max_inline_nodes,
                        )?;
                        push_inline_draft(
                            current.as_mut().ok_or(OdfError::MalformedContent)?,
                            &mut active_link,
                            InlineDraft::CommentReference(index),
                        );
                        depth = depth.checked_sub(1).ok_or(OdfError::MalformedContent)?;
                    } else if text_body_depth.is_some()
                        && current.is_some()
                        && active_link.is_none()
                        && is_field_name(&name)
                    {
                        // A field element (with cached display content): model the
                        // typed field and drop its computed cache. A field inside a
                        // hyperlink is not modeled (the model forbids a field nested
                        // in an inline wrapper), so those fall through to the
                        // degrade path below. skip_active_subtree consumes the
                        // matching `End`, so undo the `Start` depth increment below.
                        count_attributes_only(
                            &element,
                            &mut attributes,
                            &mut attribute_bytes,
                            limits,
                        )?;
                        if let Some(kind) = read_field_kind(&reader, &element, &name)? {
                            inline_nodes = checked_increment(inline_nodes)?;
                            enforce(
                                "odf_content_inline_nodes",
                                inline_nodes,
                                limits.max_inline_nodes,
                            )?;
                            push_inline_draft(
                                current.as_mut().ok_or(OdfError::MalformedContent)?,
                                &mut active_link,
                                InlineDraft::Field(kind),
                            );
                        } else {
                            reporter.report(feature("element", &name), ModelOutcome::Degraded);
                        }
                        skip_active_subtree(
                            &mut reader,
                            limits,
                            depth,
                            &mut elements,
                            &mut attributes,
                            &mut attribute_bytes,
                            cancellation,
                        )?;
                        depth = depth.checked_sub(1).ok_or(OdfError::MalformedContent)?;
                    } else if text_body_depth.is_some()
                        && current.is_none()
                        && open_tables.is_empty()
                        && open_note.is_none()
                        && open_toc.is_none()
                        && is_name(&name, NamespaceKind::Text, b"tracked-changes")
                    {
                        // The leading revision registry: pre-parse its
                        // changed-region metadata (keyed by id) off the main loop.
                        // The body's `text:change-start`/`-end` markers resolve
                        // against this map. Consumes the matching `End`.
                        revision_meta = parse_tracked_changes(
                            &mut reader,
                            &element,
                            depth,
                            limits,
                            &mut elements,
                            &mut attributes,
                            &mut attribute_bytes,
                            &mut text_bytes,
                            cancellation,
                            &mut reporter,
                        )?;
                        depth = depth.checked_sub(1).ok_or(OdfError::MalformedContent)?;
                    } else if text_body_depth.is_some()
                        && current.is_none()
                        && open_tables.is_empty()
                        && open_note.is_none()
                        && open_toc.is_none()
                        && is_name(&name, NamespaceKind::Office, b"forms")
                    {
                        // The form-control registry: pre-parse it into a map keyed
                        // by form:id; body draw:control elements resolve against it.
                        // Consumes the matching `End`.
                        form_controls = parse_forms(
                            &mut reader,
                            &element,
                            depth,
                            limits,
                            &mut elements,
                            &mut attributes,
                            &mut attribute_bytes,
                            cancellation,
                            &mut reporter,
                        )?;
                        depth = depth.checked_sub(1).ok_or(OdfError::MalformedContent)?;
                    } else if text_body_depth.is_some()
                        && current.is_none()
                        && open_tables.is_empty()
                        && open_note.is_none()
                        && open_toc.is_none()
                        && is_name(&name, NamespaceKind::Text, b"table-of-content")
                    {
                        // Open a block-level table-of-content. Its `text:index-body`
                        // paragraphs/tables parse normally into `blocks`; at the
                        // matching `End` those are spliced out (from `start_index`)
                        // into a `TocDraft`. Restricted to body level so the splice
                        // target is always the body draft list.
                        let toc_name = read_toc_name(
                            &reader,
                            &element,
                            &mut attributes,
                            &mut attribute_bytes,
                            limits,
                            &mut reporter,
                        )?;
                        open_toc = Some(OpenToc {
                            depth,
                            name: toc_name,
                            start_index: blocks.len(),
                        });
                    } else if open_toc.is_some()
                        && is_name(&name, NamespaceKind::Text, b"table-of-content-source")
                    {
                        // The level templates / recipe are not modeled: drop the
                        // whole subtree so its template text cannot leak into the
                        // captured entries.
                        reporter.report("odf.toc.source".to_owned(), ModelOutcome::Degraded);
                        count_attributes_only(
                            &element,
                            &mut attributes,
                            &mut attribute_bytes,
                            limits,
                        )?;
                        skip_active_subtree(
                            &mut reader,
                            limits,
                            depth,
                            &mut elements,
                            &mut attributes,
                            &mut attribute_bytes,
                            cancellation,
                        )?;
                        depth = depth.checked_sub(1).ok_or(OdfError::MalformedContent)?;
                    } else if open_toc.is_some()
                        && is_name(&name, NamespaceKind::Text, b"index-body")
                    {
                        // Transparent wrapper: its paragraph/table children parse
                        // into `blocks` and are captured at the TOC's close.
                        count_attributes_only(
                            &element,
                            &mut attributes,
                            &mut attribute_bytes,
                            limits,
                        )?;
                    } else {
                        process_start(
                            &reader,
                            &element,
                            &name,
                            depth,
                            limits,
                            &mut attributes,
                            &mut attribute_bytes,
                            &mut body_seen,
                            &mut body_depth,
                            &mut text_body_depth,
                            &mut leaf_depth,
                            &mut body_kind_seen,
                            &mut current,
                            &mut active_link,
                            &mut bookmarks,
                            &mut open_bookmarks,
                            &mut inline_nodes,
                            &mut text_bytes,
                            &style_catalog.automatic,
                            &open_lists,
                            &mut open_list_items,
                            &mut active_run_properties,
                            &mut open_spans,
                            &mut reporter,
                        )?;
                    }
                }
            }
            Event::Empty(element) => {
                elements = checked_increment(elements)?;
                enforce(
                    "odf_content_xml_elements",
                    elements,
                    limits.max_xml_elements,
                )?;
                validate_name(&element, limits)?;
                if !root_seen || root_closed {
                    return Err(OdfError::MalformedContent);
                }
                let name = resolved_name(&reader, &element);
                if is_active(&name) {
                    // An empty scripts container has no executable children.
                    // Empty event listeners still carry behavior in attributes.
                    if !is_name(&name, NamespaceKind::Office, b"scripts") {
                        reporter.report(ACTIVE_CONTENT_FINDING.to_owned(), ModelOutcome::Degraded);
                    }
                    count_attributes_only(&element, &mut attributes, &mut attribute_bytes, limits)?;
                    buffer.clear();
                    continue;
                }
                if (depth + 1 == 2 && is_name(&name, NamespaceKind::Office, b"automatic-styles"))
                    || automatic_styles_depth.is_some()
                {
                    count_attributes_only(&element, &mut attributes, &mut attribute_bytes, limits)?;
                } else if text_body_depth.is_some()
                    && current.is_some()
                    && active_link.is_none()
                    && is_field_name(&name)
                {
                    // A self-closing field element (e.g. `<text:page-number/>` or
                    // `<text:bookmark-ref .../>`, which is exactly what this writer
                    // emits). A field inside a hyperlink is not modeled and falls
                    // through to the degrade path (the model forbids a field nested
                    // in an inline wrapper).
                    count_attributes_only(&element, &mut attributes, &mut attribute_bytes, limits)?;
                    if let Some(kind) = read_field_kind(&reader, &element, &name)? {
                        inline_nodes = checked_increment(inline_nodes)?;
                        enforce(
                            "odf_content_inline_nodes",
                            inline_nodes,
                            limits.max_inline_nodes,
                        )?;
                        push_inline_draft(
                            current.as_mut().ok_or(OdfError::MalformedContent)?,
                            &mut active_link,
                            InlineDraft::Field(kind),
                        );
                    } else {
                        reporter.report(feature("element", &name), ModelOutcome::Degraded);
                    }
                } else if let Some(geometry) = text_body_depth
                    .is_some()
                    .then(|| {
                        current
                            .is_some()
                            .then(|| draw_shape_geometry(&name))
                            .flatten()
                    })
                    .flatten()
                {
                    // A self-closing `draw:rect`/`draw:ellipse` standalone shape (the
                    // common form, and exactly what this writer emits). No subtree.
                    if let Some(shape) = build_shape_draft(
                        &reader,
                        &element,
                        geometry,
                        limits,
                        &mut attributes,
                        &mut attribute_bytes,
                        &style_catalog.automatic,
                        draw_defs,
                        &mut reporter,
                    )? {
                        let node = gradient_fill::place(shape, &mut shapes, &mut anchored_drawings,
                            package.as_deref_mut(), limits, &mut reporter);
                        inline_nodes = checked_increment(inline_nodes)?;
                        enforce(
                            "odf_content_inline_nodes",
                            inline_nodes,
                            limits.max_inline_nodes,
                        )?;
                        push_inline_draft(
                            current.as_mut().ok_or(OdfError::MalformedContent)?,
                            &mut active_link,
                            node,
                        );
                    }
                } else if text_body_depth.is_some()
                    && current.is_some()
                    && is_name(&name, NamespaceKind::Draw, b"line")
                {
                    // A self-closing `draw:line` standalone shape (the common form and
                    // exactly what this writer emits). Endpoint-positioned, no subtree.
                    if let Some(shape) = build_line_draft(
                        &reader,
                        &element,
                        limits,
                        &mut attributes,
                        &mut attribute_bytes,
                        &style_catalog.automatic,
                        draw_defs,
                        &mut reporter,
                    )? {
                        let node = gradient_fill::place(shape, &mut shapes, &mut anchored_drawings,
                            package.as_deref_mut(), limits, &mut reporter);
                        inline_nodes = checked_increment(inline_nodes)?;
                        enforce(
                            "odf_content_inline_nodes",
                            inline_nodes,
                            limits.max_inline_nodes,
                        )?;
                        push_inline_draft(
                            current.as_mut().ok_or(OdfError::MalformedContent)?,
                            &mut active_link,
                            node,
                        );
                    }
                } else if text_body_depth.is_some()
                    && current.is_some()
                    && is_name(&name, NamespaceKind::Text, b"change-start")
                {
                    // Open an insertion range: record the paragraph inline count so
                    // the range can be spliced at `change-end`. Only a resolved
                    // insertion at paragraph top level (no open link/revision) is
                    // modeled; anything else degrades to unwrapped content.
                    let change_id = read_change_id(
                        &reader,
                        &element,
                        &mut attributes,
                        &mut attribute_bytes,
                        limits,
                    )?;
                    let meta = change_id
                        .as_ref()
                        .and_then(|id| revision_meta.get(id))
                        .filter(|meta| meta.kind == RevisionKind::Insertion)
                        .cloned();
                    if let (Some(change_id), Some(meta)) = (change_id, meta)
                        && active_link.is_none()
                        && open_revision.is_none()
                    {
                        let paragraph = current.as_mut().ok_or(OdfError::MalformedContent)?;
                        // Prevent the first inserted text from merging into the
                        // preceding run, so the range has its own inline(s) to
                        // splice at change-end.
                        paragraph.merge_barrier = true;
                        open_revision = Some(OpenRevision {
                            change_id,
                            meta,
                            start_index: paragraph.inlines.len(),
                        });
                    } else {
                        reporter.report(
                            "odf.tracked-change.unsupported".to_owned(),
                            ModelOutcome::Degraded,
                        );
                    }
                } else if text_body_depth.is_some()
                    && current.is_some()
                    && is_name(&name, NamespaceKind::Text, b"change-end")
                {
                    let change_id = read_change_id(
                        &reader,
                        &element,
                        &mut attributes,
                        &mut attribute_bytes,
                        limits,
                    )?;
                    let matches = open_revision
                        .as_ref()
                        .is_some_and(|open| change_id.as_deref() == Some(open.change_id.as_str()));
                    if matches && active_link.is_none() {
                        let open = open_revision.take().ok_or(OdfError::MalformedContent)?;
                        let paragraph = current.as_mut().ok_or(OdfError::MalformedContent)?;
                        // `start_index <= len` always holds (inlines only grow while
                        // the range is open), but guard rather than risk a panic.
                        let captured = if open.start_index <= paragraph.inlines.len() {
                            paragraph.inlines.split_off(open.start_index)
                        } else {
                            Vec::new()
                        };
                        if captured.is_empty() {
                            // The model rejects an empty revision; an insertion of
                            // nothing is dropped rather than aborting the import.
                            reporter.report(
                                "odf.tracked-change.empty".to_owned(),
                                ModelOutcome::Omitted,
                            );
                        } else {
                            inline_nodes = checked_increment(inline_nodes)?;
                            enforce(
                                "odf_content_inline_nodes",
                                inline_nodes,
                                limits.max_inline_nodes,
                            )?;
                            let revision_id =
                                Some(open.change_id).filter(|id| id.len() <= 64 && !id.is_empty());
                            paragraph.inlines.push(InlineDraft::Revision {
                                kind: open.meta.kind,
                                author: open.meta.author,
                                date: open.meta.date,
                                revision_id,
                                inlines: captured,
                            });
                        }
                    } else {
                        reporter.report(
                            "odf.tracked-change.unmatched".to_owned(),
                            ModelOutcome::Degraded,
                        );
                    }
                } else if text_body_depth.is_some()
                    && current.is_some()
                    && is_name(&name, NamespaceKind::Text, b"change")
                {
                    // A point deletion marker: emit a deletion Revision carrying the
                    // deleted content captured from the changed-region. Only a
                    // resolved deletion with content, at paragraph top level (no open
                    // link), is modeled; anything else degrades.
                    let change_id = read_change_id(
                        &reader,
                        &element,
                        &mut attributes,
                        &mut attribute_bytes,
                        limits,
                    )?;
                    let meta = change_id
                        .as_ref()
                        .and_then(|id| revision_meta.get(id))
                        .filter(|meta| meta.kind == RevisionKind::Deletion)
                        .cloned();
                    if let (Some(change_id), Some(meta)) = (change_id, meta)
                        && let Some(deleted) = meta.deleted
                        && active_link.is_none()
                    {
                        inline_nodes = checked_increment(inline_nodes)?;
                        enforce(
                            "odf_content_inline_nodes",
                            inline_nodes,
                            limits.max_inline_nodes,
                        )?;
                        let revision_id =
                            Some(change_id).filter(|id| id.len() <= 64 && !id.is_empty());
                        current
                            .as_mut()
                            .ok_or(OdfError::MalformedContent)?
                            .inlines
                            .push(InlineDraft::Revision {
                                kind: RevisionKind::Deletion,
                                author: meta.author,
                                date: meta.date,
                                revision_id,
                                inlines: vec![InlineDraft::Text {
                                    text: deleted,
                                    properties: Box::new(RunProperties::default()),
                                    style_ref: None,
                                }],
                            });
                    } else {
                        reporter.report(
                            "odf.tracked-change.deletion".to_owned(),
                            ModelOutcome::Degraded,
                        );
                    }
                } else if text_body_depth.is_some()
                    && current.is_some()
                    && is_name(&name, NamespaceKind::Draw, b"control")
                {
                    // A form-control anchor: resolve its draw:control id against the
                    // form registry and model a FORMTEXT field. A form field is not
                    // allowed inside an inline wrapper (like a field), so a control
                    // inside a hyperlink degrades.
                    let control_id = read_draw_control_id(
                        &reader,
                        &element,
                        &mut attributes,
                        &mut attribute_bytes,
                        limits,
                    )?;
                    let control = control_id
                        .as_ref()
                        .and_then(|id| form_controls.get(id).cloned());
                    if let Some(control) = control
                        && active_link.is_none()
                    {
                        inline_nodes = checked_increment(inline_nodes)?;
                        enforce(
                            "odf_content_inline_nodes",
                            inline_nodes,
                            limits.max_inline_nodes,
                        )?;
                        push_inline_draft(
                            current.as_mut().ok_or(OdfError::MalformedContent)?,
                            &mut active_link,
                            InlineDraft::FormField(control),
                        );
                    } else {
                        reporter.report(
                            "odf.form.control-unresolved".to_owned(),
                            ModelOutcome::Degraded,
                        );
                    }
                } else if text_body_depth.is_some()
                    && current.is_some()
                    && is_name(&name, NamespaceKind::Text, b"note")
                {
                    return Err(OdfError::MalformedContent);
                } else if open_note
                    .as_ref()
                    .is_some_and(|note: &OpenNote| note.body_depth.is_none())
                {
                    if !process_note_container_start(
                        &reader,
                        &element,
                        &name,
                        depth + 1,
                        limits,
                        &mut attributes,
                        &mut attribute_bytes,
                        &mut open_note,
                        true,
                        &mut reporter,
                    )? {
                        return Err(OdfError::MalformedContent);
                    }
                } else if text_body_depth.is_some()
                    && current.is_none()
                    && name.namespace == NamespaceKind::Table
                {
                    process_table_empty(
                        &reader,
                        &element,
                        &name,
                        depth + 1,
                        limits,
                        &mut attributes,
                        &mut attribute_bytes,
                        &mut open_tables,
                        &mut table_row_count,
                        &mut table_cell_count,
                        &style_catalog.automatic,
                        &mut reporter,
                    )?;
                } else {
                    process_empty(
                        &reader,
                        &element,
                        &name,
                        depth + 1,
                        limits,
                        &mut attributes,
                        &mut attribute_bytes,
                        &mut body_seen,
                        body_depth,
                        text_body_depth,
                        &mut body_kind_seen,
                        &mut current,
                        &mut active_link,
                        &mut bookmarks,
                        &mut open_bookmarks,
                        &mut paragraphs,
                        &mut blocks,
                        &mut open_tables,
                        &mut open_note,
                        &mut inline_nodes,
                        &mut text_bytes,
                        &style_catalog.automatic,
                        &open_lists,
                        &mut open_list_items,
                        &mut active_run_properties,
                        &mut open_spans,
                        &open_sections,
                        open_toc.as_ref(),
                        salt.is_none(),
                        &mut current_master,
                        &mut section_events,
                        &mut reporter,
                    )?;
                }
            }
            Event::End(element) => {
                if leaf_depth == Some(depth) {
                    leaf_depth = None;
                }
                if active_link
                    .as_ref()
                    .is_some_and(|link: &LinkDraft| link.depth == depth)
                {
                    finish_link(&mut current, &mut active_link, &mut reporter)?;
                }
                if open_spans
                    .last()
                    .is_some_and(|span: &OpenSpan| span.depth == depth)
                {
                    let span = open_spans.pop().ok_or(OdfError::MalformedContent)?;
                    active_run_properties = span.previous_properties;
                    if let Some(paragraph) = current.as_mut() {
                        paragraph.style_ref = span.previous_style_ref;
                    }
                }
                if current
                    .as_ref()
                    .is_some_and(|paragraph: &ParagraphDraft| paragraph.depth == depth)
                {
                    // A `change-start` with no matching `change-end` in the same
                    // paragraph is a block-spanning insertion, which the inline
                    // `Revision` cannot represent: drop the range (content stays
                    // unwrapped) with a finding instead of splicing across a
                    // paragraph boundary.
                    if open_revision.take().is_some() {
                        reporter.report(
                            "odf.tracked-change.block-spanning".to_owned(),
                            ModelOutcome::Degraded,
                        );
                    }
                    let mut paragraph = current.take().ok_or(OdfError::MalformedContent)?;
                    record_section_context(
                        &mut paragraph,
                        &blocks,
                        &open_tables,
                        &open_note,
                        open_toc.as_ref(),
                        salt.is_none(),
                        &mut current_master,
                        &mut section_events,
                        &mut inline_nodes,
                        limits,
                    )?;
                    push_paragraph_block(
                        &mut paragraphs,
                        &mut blocks,
                        &mut open_tables,
                        &mut open_note,
                        paragraph,
                        limits,
                    )?;
                    active_run_properties = RunProperties::default();
                }
                if open_sections
                    .last()
                    .is_some_and(|section| section.depth == depth)
                {
                    open_sections.pop();
                    section_events.push(SectionEvent {
                        kind: SectionEventKind::SectionEnd,
                        index: blocks.len(),
                    });
                }
                if open_list_items
                    .last()
                    .is_some_and(|item: &OpenListItem| item.depth == depth)
                {
                    open_list_items.pop();
                }
                if open_lists
                    .last()
                    .is_some_and(|list: &OpenList| list.depth == depth)
                {
                    open_lists.pop();
                }
                if open_tables.last().is_some_and(|table| {
                    table
                        .current_row
                        .as_ref()
                        .and_then(|row| row.current_cell.as_ref())
                        .is_some_and(|cell| cell.depth == depth)
                }) {
                    finish_table_cell(&mut open_tables, limits)?;
                }
                if open_tables.last().is_some_and(|table| {
                    table
                        .current_row
                        .as_ref()
                        .is_some_and(|row| row.depth == depth)
                }) {
                    finish_table_row(
                        &mut open_tables,
                        limits,
                        &mut table_row_count,
                        &mut table_cell_count,
                    )?;
                }
                if open_tables
                    .last()
                    .is_some_and(|table| table.row_container_depth == Some(depth))
                {
                    let table = open_tables.last_mut().ok_or(OdfError::MalformedContent)?;
                    table.row_container_depth = None;
                    table.row_container_header = false;
                }
                if open_tables.last().is_some_and(|table| table.depth == depth) {
                    finish_table(&mut open_tables, &mut blocks, &mut open_note, &mut reporter)?;
                }
                if open_note
                    .as_ref()
                    .is_some_and(|note: &OpenNote| note.citation_depth == Some(depth))
                {
                    open_note
                        .as_mut()
                        .ok_or(OdfError::MalformedContent)?
                        .citation_depth = None;
                }
                if open_note
                    .as_ref()
                    .is_some_and(|note: &OpenNote| note.body_depth == Some(depth))
                {
                    open_note
                        .as_mut()
                        .ok_or(OdfError::MalformedContent)?
                        .body_depth = None;
                }
                if open_note
                    .as_ref()
                    .is_some_and(|note: &OpenNote| note.depth == depth)
                {
                    finish_note(
                        limits,
                        &mut current,
                        &mut active_link,
                        &mut active_run_properties,
                        &mut open_spans,
                        &mut open_lists,
                        &mut open_list_items,
                        &mut open_bookmarks,
                        &open_tables,
                        &mut inline_nodes,
                        &mut notes,
                        &mut open_note,
                        &mut reporter,
                    )?;
                }
                if open_toc
                    .as_ref()
                    .is_some_and(|toc: &OpenToc| toc.depth == depth)
                {
                    // Close the TOC: splice the index-body blocks accumulated since
                    // the open out of the body list into a `TocDraft`. A TOC with no
                    // captured entries would build an empty `BlockSdt` (which the
                    // model rejects), so it is dropped with a finding.
                    let toc = open_toc.take().ok_or(OdfError::MalformedContent)?;
                    let captured = blocks.split_off(toc.start_index);
                    if captured.is_empty() {
                        reporter.report("odf.toc.empty".to_owned(), ModelOutcome::Omitted);
                    } else {
                        blocks.push(BlockDraft::Toc(TocDraft {
                            name: toc.name,
                            blocks: captured,
                        }));
                    }
                }
                if automatic_styles_depth == Some(depth) {
                    automatic_styles_depth = None;
                }
                if text_body_depth == Some(depth) {
                    text_body_depth = None;
                }
                if body_depth == Some(depth) {
                    body_depth = None;
                }
                if depth == 1 {
                    if element.local_name().as_ref() != b"document-content" {
                        return Err(OdfError::MalformedContent);
                    }
                    root_closed = true;
                }
                depth = depth.checked_sub(1).ok_or(OdfError::MalformedContent)?;
            }
            Event::Text(text) => {
                if leaf_depth.is_some() {
                    return Err(OdfError::MalformedContent);
                }
                let decoded = text.decode().map_err(|_| OdfError::MalformedContent)?;
                let value = quick_xml::escape::unescape(&decoded)
                    .map_err(|_| OdfError::MalformedContent)?;
                if let Some(note) = &mut open_note
                    && note.citation_depth.is_some()
                {
                    note.citation_has_text |= !value.is_empty();
                } else if open_note
                    .as_ref()
                    .is_some_and(|note: &OpenNote| note.body_depth.is_none())
                {
                    if !value.trim().is_empty() {
                        return Err(OdfError::MalformedContent);
                    }
                } else if let Some(paragraph) = &mut current {
                    append_text(
                        paragraph,
                        &mut active_link,
                        &value,
                        &active_run_properties,
                        &mut text_bytes,
                        limits,
                    )?;
                } else if !value.trim().is_empty() {
                    // Character data outside any modeled paragraph (e.g. a
                    // table-of-content index-template title) belongs to an
                    // unmodeled container; drop it with a finding rather than
                    // failing an otherwise-valid document.
                    reporter.report(
                        "odf.text.outside-paragraph".to_owned(),
                        ModelOutcome::Degraded,
                    );
                }
            }
            Event::CData(text) => {
                if leaf_depth.is_some() {
                    return Err(OdfError::MalformedContent);
                }
                let value = text.decode().map_err(|_| OdfError::MalformedContent)?;
                if let Some(note) = &mut open_note
                    && note.citation_depth.is_some()
                {
                    note.citation_has_text |= !value.is_empty();
                } else if open_note
                    .as_ref()
                    .is_some_and(|note: &OpenNote| note.body_depth.is_none())
                {
                    if !value.trim().is_empty() {
                        return Err(OdfError::MalformedContent);
                    }
                } else if let Some(paragraph) = &mut current {
                    append_text(
                        paragraph,
                        &mut active_link,
                        &value,
                        &active_run_properties,
                        &mut text_bytes,
                        limits,
                    )?;
                } else if !value.trim().is_empty() {
                    reporter.report(
                        "odf.text.outside-paragraph".to_owned(),
                        ModelOutcome::Degraded,
                    );
                }
            }
            Event::GeneralRef(reference) => {
                if leaf_depth.is_some() {
                    return Err(OdfError::MalformedContent);
                }
                let value = decode_reference(&reference)?;
                if let Some(note) = &mut open_note
                    && note.citation_depth.is_some()
                {
                    note.citation_has_text |= !value.is_empty();
                } else if open_note
                    .as_ref()
                    .is_some_and(|note: &OpenNote| note.body_depth.is_none())
                {
                    if !value.trim().is_empty() {
                        return Err(OdfError::MalformedContent);
                    }
                } else if let Some(paragraph) = &mut current {
                    append_text(
                        paragraph,
                        &mut active_link,
                        &value,
                        &active_run_properties,
                        &mut text_bytes,
                        limits,
                    )?;
                } else if !value.trim().is_empty() {
                    // An entity reference resolving to character data outside any
                    // modeled paragraph: drop it with a finding, mirroring the
                    // Text/CData handling, rather than failing a valid document.
                    reporter.report(
                        "odf.text.outside-paragraph".to_owned(),
                        ModelOutcome::Degraded,
                    );
                }
            }
            _ => {}
        }
        buffer.clear();
    }

    if !root_seen
        || !root_closed
        || depth != 0
        || body_depth.is_some()
        || text_body_depth.is_some()
        || automatic_styles_depth.is_some()
        || leaf_depth.is_some()
        || current.is_some()
        || active_link.is_some()
        || !open_spans.is_empty()
        || !open_lists.is_empty()
        || !open_list_items.is_empty()
        || !open_tables.is_empty()
        || open_note.is_some()
        || open_toc.is_some()
    {
        return Err(OdfError::MalformedContent);
    }
    if !body_kind_seen {
        return Err(OdfError::UnsupportedDocumentKind);
    }
    if blocks.is_empty() {
        push_paragraph_block(
            &mut paragraphs,
            &mut blocks,
            &mut open_tables,
            &mut open_note,
            ParagraphDraft {
                depth: 0,
                outline_level: None,
                alignment: None,
                paragraph_properties: ParagraphProperties::default(),
                numbering: None,
                inlines: Vec::new(),
                merge_barrier: false,
                style_ref: None,
                paragraph_style_ref: None,
                master_page: None,
                page_break_after: false,
                column_break_before: false,
            },
            limits,
        )?;
    }
    for index in open_bookmarks.into_values() {
        if let Some(bookmark) = bookmarks.get_mut(index) {
            bookmark.paired = false;
        }
        reporter.report(
            "odf.element.text.bookmark-start".to_owned(),
            ModelOutcome::Omitted,
        );
    }
    for paragraph in &mut paragraphs {
        normalize_inline_drafts(&mut paragraph.inlines, &bookmarks, &mut reporter);
    }
    sync_letters::apply(&mut paragraphs, &style_catalog.lists, &list_overrides, &mut reporter);
    enforce_expanded_block_limits(&blocks, &notes, &paragraphs, limits)?;
    let mut document = build_document(
        expected_version,
        &paragraphs,
        &blocks,
        &notes,
        &bookmarks,
        &style_catalog.lists,
        &list_overrides,
        &drawings,
        &anchored_drawings,
        &shapes,
        &groups,
        &comments,
        &style_catalog.automatic,
        &style_catalog.defaults,
        salt,
        &mut reporter,
    )?;
    let definitions = document.definitions_mut();
    definitions.color_scheme = style_catalog.palette;
    definitions.font_table = style_catalog.fonts.into_values().collect();
    definitions.settings.footnote_props = style_catalog.notes.footnotes;
    definitions.settings.endnote_props = style_catalog.notes.endnotes;
    Ok(OdtImport {
        document,
        revision_ids: std::mem::take(&mut reporter.revision_ids),
        hyphenation_options: std::mem::take(&mut reporter.hyphenation_options),
        report: reporter.finish(),
        section_events,
    })
}

#[allow(clippy::too_many_arguments)]
fn start_list(
    reader: &NsReader<&[u8]>,
    element: &BytesStart<'_>,
    depth: usize,
    limits: OdfImportLimits,
    attributes: &mut usize,
    attribute_bytes: &mut usize,
    open_lists: &mut Vec<OpenList>,
    open_list_items: &[OpenListItem],
    list_count: &mut usize,
    list_instances: &mut BTreeMap<String, usize>,
    list_styles: &ListStyles,
    reporter: &mut Reporter,
) -> Result<(), OdfError> {
    if let Some(parent) = open_lists.last()
        && open_list_items
            .last()
            .is_none_or(|item| item.depth != parent.depth + 1 || depth != item.depth + 1)
    {
        return Err(OdfError::MalformedContent);
    }
    *list_count = checked_increment(*list_count)?;
    enforce("odf_content_lists", *list_count, limits.max_lists)?;
    let list_depth = open_lists
        .len()
        .checked_add(1)
        .ok_or(OdfError::MalformedContent)?;
    enforce("odf_content_list_depth", list_depth, limits.max_list_depth)?;
    let mut resume = false;
    let mut explicit_style = None;
    for attribute in element.attributes() {
        let attribute = attribute.map_err(|_| OdfError::MalformedContent)?;
        count_attribute(&attribute, attributes, attribute_bytes, limits)?;
        let (namespace, local) = reader.resolver().resolve_attribute(attribute.key);
        if namespace_kind(&namespace) == NamespaceKind::Text && local.as_ref() == b"style-name" {
            if explicit_style.is_some() {
                return Err(OdfError::MalformedContent);
            }
            explicit_style = Some(decode_attribute(&attribute)?);
        } else if namespace_kind(&namespace) == NamespaceKind::Text
            && local.as_ref() == b"continue-numbering"
        {
            match decode_attribute(&attribute)?.as_str() {
                "true" | "1" => resume = true,
                "false" | "0" => {}
                _ => reporter.report(attribute_feature(reader, &attribute), ModelOutcome::Degraded),
            }
        } else if namespace_kind(&namespace) == NamespaceKind::Text
            && local.as_ref() == b"continue-list"
        {
            reporter.report("odf.list.continuation".to_owned(), ModelOutcome::Degraded);
        } else if !is_namespace_declaration(&attribute) {
            reporter.report(
                attribute_feature(reader, &attribute),
                ModelOutcome::Degraded,
            );
        }
    }
    let inherited_style = open_lists.last().and_then(|list| list.style_name.clone());
    let style_name = explicit_style.or(inherited_style);
    match style_name.as_deref() {
        Some(name) if list_styles.contains_key(name) => {}
        Some(_) => reporter.report(
            "odf.list-style.unresolved".to_owned(),
            ModelOutcome::Degraded,
        ),
        None => {} // A paragraph style may provide the list name.
    }
    let (instance, level) = if let Some(parent) = open_lists.first() {
        let level = u8::try_from(open_lists.len()).map_err(|_| OdfError::MalformedContent)?;
        (parent.instance, level)
    } else {
        // ODF continues the preceding top-level list with this style. Keep
        // the same numbering instance across intervening prose and tables.
        let previous = style_name.as_ref().and_then(|key| list_instances.get(key)).copied();
        if resume && previous.is_none() {
            reporter.report("odf.list.continuation".into(), ModelOutcome::Degraded);
        }
        let instance = if resume { previous.unwrap_or(*list_count) } else { *list_count };
        if let Some(key) = &style_name { list_instances.insert(key.clone(), instance); }
        (instance, 0)
    };
    open_lists.push(OpenList {
        depth,
        instance,
        level,
        style_name,
    });
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn start_list_item(
    reader: &NsReader<&[u8]>,
    element: &BytesStart<'_>,
    depth: usize,
    limits: OdfImportLimits,
    attributes: &mut usize,
    attribute_bytes: &mut usize,
    open_lists: &[OpenList],
    open_list_items: &mut Vec<OpenListItem>,
    list_overrides: &mut BTreeMap<(usize, u8), u16>,
    reporter: &mut Reporter,
) -> Result<(), OdfError> {
    let Some(list) = open_lists.last() else {
        return Err(OdfError::MalformedContent);
    };
    if depth != list.depth + 1 {
        return Err(OdfError::MalformedContent);
    }
    for attribute in element.attributes() {
        let attribute = attribute.map_err(|_| OdfError::MalformedContent)?;
        count_attribute(&attribute, attributes, attribute_bytes, limits)?;
        let (namespace, local) = reader.resolver().resolve_attribute(attribute.key);
        if namespace_kind(&namespace) == NamespaceKind::Text && local.as_ref() == b"start-value" {
            // A start-value restarts this level's counter. The model represents
            // it as a per-instance level-start override; the first item to carry
            // it establishes the instance start. A later, conflicting restart
            // cannot be represented, so it is reported instead. An out-of-range,
            // non-positive, or malformed value degrades that item rather than
            // failing the whole import; in-domain values are clamped like the
            // list-style path.
            match decode_attribute(&attribute)?
                .parse::<u16>()
                .ok()
                .filter(|value| *value >= 1)
            {
                Some(value) => {
                    let value = value.min(32_767);
                    match list_overrides.entry((list.instance, list.level)) {
                        std::collections::btree_map::Entry::Vacant(entry) => {
                            entry.insert(value);
                        }
                        std::collections::btree_map::Entry::Occupied(entry) => {
                            if *entry.get() != value {
                                reporter.report(
                                    "odf.list.item-override".to_owned(),
                                    ModelOutcome::Degraded,
                                );
                            }
                        }
                    }
                }
                None => {
                    reporter.report("odf.list.item-override".to_owned(), ModelOutcome::Degraded);
                }
            }
        } else if namespace_kind(&namespace) == NamespaceKind::Text
            && local.as_ref() == b"style-override"
        {
            reporter.report("odf.list.item-override".to_owned(), ModelOutcome::Degraded);
        } else if !is_namespace_declaration(&attribute) {
            reporter.report(
                attribute_feature(reader, &attribute),
                ModelOutcome::Degraded,
            );
        }
    }
    open_list_items.push(OpenListItem {
        depth,
        first_paragraph: true,
    });
    Ok(())
}

#[path = "sync-letters.rs"]
mod sync_letters;

fn list_numbering(
    paragraph_depth: usize,
    open_lists: &[OpenList],
    open_list_items: &mut [OpenListItem],
) -> Result<Option<ListParagraphDraft>, OdfError> {
    let Some(list) = open_lists.last() else {
        return Ok(None);
    };
    let item = open_list_items
        .last_mut()
        .ok_or(OdfError::MalformedContent)?;
    if item.depth != list.depth + 1 || paragraph_depth != item.depth + 1 {
        return Err(OdfError::MalformedContent);
    }
    if !item.first_paragraph {
        return Ok(None);
    }
    item.first_paragraph = false;
    Ok(Some(ListParagraphDraft {
        sync_label: None,
        instance: list.instance,
        level: list.level,
        style_name: list.style_name.clone(),
    }))
}

/// Sub-parses a `draw:frame`'s subtree from the live reader, extracting a bounded
/// embedded-image reference. The frame's `Start` has already been read by the
/// caller; this consumes its children and matching `End`, so the caller must undo
/// the depth increment it made for the frame. Returns `None` (with a finding)
/// when the frame carries no safe embedded image.
/// Maps an ODF `text:anchor-type` to the model's per-axis reference edges for the
/// floating anchor types this increment supports. `as-char` (inline) and the
/// deferred `char`/`frame` types return `None`. ODF's single anchor-type value is
/// split into the horizontal and vertical references OOXML models separately.
fn floating_anchor_rels(anchor_type: &str) -> Option<(HorizontalAnchor, VerticalAnchor)> {
    match anchor_type {
        "page" => Some((HorizontalAnchor::Page, VerticalAnchor::Page)),
        "paragraph" => Some((HorizontalAnchor::Column, VerticalAnchor::Paragraph)),
        "char" => Some((HorizontalAnchor::Character, VerticalAnchor::Line)),
        _ => None,
    }
}

/// Maps a graphic style's `style:horizontal-pos` to an alignment, or `None` for
/// offset positioning (`from-left`/absent). `from-inside`/`from-outside` have no
/// pure-alignment form and degrade to offset with a finding.
fn resolve_horizontal_align(style: &OdfStyle, reporter: &mut Reporter) -> Option<HorizontalAlign> {
    match style.graphic_horizontal_pos.as_deref() {
        None | Some("from-left") => None,
        Some("left") => Some(HorizontalAlign::Left),
        Some("center") => Some(HorizontalAlign::Center),
        Some("right") => Some(HorizontalAlign::Right),
        Some("inside") => Some(HorizontalAlign::Inside),
        Some("outside") => Some(HorizontalAlign::Outside),
        Some(_) => {
            reporter.report(
                "odf.style.graphic-horizontal-pos".to_owned(),
                ModelOutcome::Degraded,
            );
            None
        }
    }
}

/// Resolves a floating frame's horizontal reference from the graphic style's
/// `style:horizontal-rel`, falling back to the `text:anchor-type`-derived
/// `fallback` when the attribute is absent. An unknown value is reported and
/// also falls back, so the reference is always representable.
fn resolve_horizontal_rel(
    style: &OdfStyle,
    fallback: HorizontalAnchor,
    reporter: &mut Reporter,
) -> HorizontalAnchor {
    match style.graphic_horizontal_rel.as_deref() {
        None => fallback,
        Some("page") => HorizontalAnchor::Page,
        Some("page-content") | Some("paragraph-content") => HorizontalAnchor::Margin,
        Some("page-start-margin") | Some("paragraph-start-margin") => HorizontalAnchor::LeftMargin,
        Some("page-end-margin") | Some("paragraph-end-margin") => HorizontalAnchor::RightMargin,
        Some("paragraph") => HorizontalAnchor::Column,
        Some("char") => HorizontalAnchor::Character,
        Some(_) => {
            reporter.report(
                "odf.style.graphic-horizontal-rel".to_owned(),
                ModelOutcome::Degraded,
            );
            fallback
        }
    }
}

/// Maps a graphic style's `style:vertical-pos` to an alignment, or `None` for offset
/// positioning (`from-top`/absent). `below` has no alignment form and degrades to
/// offset with a finding.
fn resolve_vertical_align(style: &OdfStyle, reporter: &mut Reporter) -> Option<VerticalAlign> {
    match style.graphic_vertical_pos.as_deref() {
        None | Some("from-top") => None,
        Some("top") => Some(VerticalAlign::Top),
        Some("middle") => Some(VerticalAlign::Center),
        Some("bottom") => Some(VerticalAlign::Bottom),
        Some(_) => {
            reporter.report(
                "odf.style.graphic-vertical-pos".to_owned(),
                ModelOutcome::Degraded,
            );
            None
        }
    }
}

/// Resolves a floating frame's vertical reference from the graphic style's
/// `style:vertical-rel`, falling back to the `text:anchor-type`-derived `fallback`
/// when absent. An unknown value is reported and also falls back.
fn resolve_vertical_rel(
    style: &OdfStyle,
    fallback: VerticalAnchor,
    reporter: &mut Reporter,
) -> VerticalAnchor {
    match style.graphic_vertical_rel.as_deref() {
        None => fallback,
        Some("page") => VerticalAnchor::Page,
        Some("page-content") => VerticalAnchor::Margin,
        Some("paragraph") | Some("paragraph-content") | Some("text") => VerticalAnchor::Paragraph,
        Some("line") | Some("baseline") | Some("char") => VerticalAnchor::Line,
        Some(_) => {
            reporter.report(
                "odf.style.graphic-vertical-rel".to_owned(),
                ModelOutcome::Degraded,
            );
            fallback
        }
    }
}

/// Maps a graphic style's `style:wrap` (+ `style:run-through`) to the model wrap and
/// z-band, text-flow side and overlap policy.
fn resolve_graphic_wrap(style: &OdfStyle, reporter: &mut Reporter) -> (WrapMode, bool, Option<casual_doc_model::v1::WrapSide>, bool) {
    use casual_doc_model::v1::WrapSide;
    let side = match style.graphic_wrap.as_deref() {
        Some("left") => Some(WrapSide::Left),
        Some("right") => Some(WrapSide::Right),
        Some("biggest" | "dynamic") => Some(WrapSide::Largest),
        _ => None,
    };
    let (wrap, behind) = graphic_wrap_mode(style, reporter);
    (wrap, behind, side, style.effects.overlap.unwrap_or(true))
}

fn graphic_wrap_mode(style: &OdfStyle, reporter: &mut Reporter) -> (WrapMode, bool) {
    match style.graphic_wrap.as_deref() {
        None | Some("parallel") => (WrapMode::Square, false),
        Some("none") => (WrapMode::TopAndBottom, false),
        Some("run-through") => (
            WrapMode::None,
            style.graphic_run_through.as_deref() == Some("background"),
        ),
        Some("left" | "right" | "dynamic" | "biggest") => (WrapMode::Square, false),
        Some(_) => {
            reporter.report("odf.style.graphic-wrap".to_owned(), ModelOutcome::Degraded);
            (WrapMode::Square, false)
        }
    }
}

/// Maps a `draw:` element name to the preset geometry this increment models as a
/// standalone shape (`draw:rect`/`draw:ellipse`), or `None` for any other element.
fn draw_shape_geometry(name: &ResolvedName) -> Option<ShapeGeometry> {
    if name.namespace != NamespaceKind::Draw {
        return None;
    }
    match name.local.as_slice() {
        b"rect" => Some(ShapeGeometry::Rectangle),
        b"ellipse" => Some(ShapeGeometry::Ellipse),
        _ => None,
    }
}

/// Borrowed named draw definitions threaded to the shape builders: gradient fills and
/// dash stroke patterns resolved from the style catalog. Bundled so a single reference
/// carries every catalog a shape's fill/stroke may reference (rather than one function
/// parameter per catalog).
#[derive(Clone, Copy)]
struct DrawDefs<'a> {
    gradients: &'a Gradients,
    dashes: &'a DashDefs,
}

/// A resolved shape outline: color + width, plus an optional recognized dash preset.
/// The intermediate between a graphic style and the model [`ShapeStroke`] (arrowhead
/// decorations are not resolved this increment).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
struct ResolvedStroke {
    opacity: Option<u32>,
    color: RgbColor,
    width_emu: i64,
    dash: Option<DashStyle>,
}

/// Resolves a shape graphic style's fill to a model [`Fill`]. `draw:fill="solid"`
/// with a color maps to `Fill::Solid`; `draw:fill="gradient"` with a
/// `draw:fill-gradient-name` resolving against the gradient catalog maps to
/// `Fill::Gradient` (two endpoint stops); `none`/absent is no fill. A solid fill
/// without a color, a gradient with a missing/unresolvable name, or any other fill
/// kind (bitmap, hatch) degrades to no fill with a finding.
fn resolve_shape_fill(
    style: &OdfStyle,
    geometry: &ShapeGeometry,
    defs: DrawDefs<'_>,
    reporter: &mut Reporter,
) -> Option<Fill> {
    // Single segments and ellipses have no corners to join.
    if matches!(geometry, ShapeGeometry::Rectangle) && style.effects.round_join == Some(true)
        && matches!(style.graphic_stroke.as_deref(), Some("solid" | "dash")) {
        reporter.report("odf.attribute.draw.stroke-linejoin".into(), ModelOutcome::Degraded);
    }
    match style.graphic_fill.as_deref() {
        Some("solid") => {
            let Some(color) = style.graphic_fill_color else {
                reporter.report("odf.draw.shape-fill".to_owned(), ModelOutcome::Degraded);
                return None;
            };
            Some(Fill::Solid(with_opacity(color, style.effects.fill_opacity)))
        }
        Some("gradient") => {
            let gradient = style
                .graphic_fill_gradient_name
                .as_deref()
                .and_then(|name| defs.gradients.get(name));
            let Some(gradient) = gradient else {
                reporter.report("odf.draw.shape-fill".to_owned(), ModelOutcome::Degraded);
                return None;
            };
            Some(gradient_fill::fill(gradient, style.effects.fill_opacity, reporter))
        }
        None | Some("none") => None,
        Some(_) => {
            reporter.report("odf.draw.shape-fill".to_owned(), ModelOutcome::Degraded);
            None
        }
    }
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
struct GraphicEffects {
    image_opacity: Option<u32>,
    fill_opacity: Option<u32>,
    stroke_opacity: Option<u32>,
    overlap: Option<bool>,
    padding: [Option<i32>; 4],
    text_alignment: Option<Alignment>,
    round_join: Option<bool>,
    grow_height: Option<bool>,
    vertical_anchor: Option<casual_doc_model::v1::TextBoxVerticalAnchor>,
    shadow_visible: Option<bool>,
    shadow_color: Option<RgbColor>,
    shadow_opacity: Option<u32>,
    shadow_x: Option<i64>,
    shadow_y: Option<i64>,
    shadow_blur: Option<i64>,
}

impl GraphicEffects {
    fn overlay(&mut self, child: &Self) {
        self.image_opacity = child.image_opacity.or(self.image_opacity);
        self.fill_opacity = child.fill_opacity.or(self.fill_opacity);
        self.stroke_opacity = child.stroke_opacity.or(self.stroke_opacity);
        self.overlap = child.overlap.or(self.overlap);
        for (side, authored) in self.padding.iter_mut().zip(child.padding) {
            *side = authored.or(*side);
        }
        self.text_alignment = child.text_alignment.or(self.text_alignment);
        self.round_join = child.round_join.or(self.round_join);
        self.grow_height = child.grow_height.or(self.grow_height);
        self.vertical_anchor = child.vertical_anchor.or(self.vertical_anchor);
        self.shadow_visible = child.shadow_visible.or(self.shadow_visible);
        self.shadow_color = child.shadow_color.or(self.shadow_color);
        self.shadow_opacity = child.shadow_opacity.or(self.shadow_opacity);
        self.shadow_x = child.shadow_x.or(self.shadow_x);
        self.shadow_y = child.shadow_y.or(self.shadow_y);
        self.shadow_blur = child.shadow_blur.or(self.shadow_blur);
    }

    fn shadow(&self) -> Option<casual_doc_model::v1::ShapeShadow> {
        if self.shadow_visible != Some(true) {
            return None;
        }
        let x = self.shadow_x.unwrap_or(0) as f64;
        let y = self.shadow_y.unwrap_or(0) as f64;
        let direction = (y.atan2(x).to_degrees() * 60_000.0).round() as i32;
        let mut color = Rgba { r: 0, g: 0, b: 0, a: 255 };
        if let Some(rgb) = self.shadow_color {
            color = rgb_to_rgba(rgb);
        }
        color.a = opacity_byte(self.shadow_opacity);
        Some(casual_doc_model::v1::ShapeShadow {
            color,
            blur_rad_emu: self.shadow_blur.unwrap_or(0),
            dist_emu: (x.hypot(y).round() as i64).min(MAX_EMU),
            dir: direction.rem_euclid(360 * 60_000),
            alignment: None,
            rot_with_shape: None,
            sx: None, sy: None, kx: None, ky: None,
        })
    }
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
struct BoxAppearance {
    alignment: Option<Alignment>,
    properties: casual_doc_model::v1::TextBoxBodyProperties,
    shadow: Option<casual_doc_model::v1::ShapeShadow>,
    fill: Option<Fill>,
    border: Option<(RgbColor, i64)>,
}

impl BoxAppearance {
    fn from_style(style: &OdfStyle) -> Self {
        let effects = &style.effects;
        let mut properties = casual_doc_model::v1::TextBoxBodyProperties::default();
        let insets = &mut properties.insets;
        insets.left_emu = effects.padding[0].unwrap_or(insets.left_emu);
        insets.top_emu = effects.padding[1].unwrap_or(insets.top_emu);
        insets.right_emu = effects.padding[2].unwrap_or(insets.right_emu);
        insets.bottom_emu = effects.padding[3].unwrap_or(insets.bottom_emu);
        properties.vertical_anchor = effects.vertical_anchor.unwrap_or_default();
        if effects.grow_height == Some(true) {
            properties.auto_fit = casual_doc_model::v1::TextBoxAutoFit::Shape;
        }
        let fill = match (style.graphic_fill.as_deref(), style.graphic_fill_color) {
            (Some("solid"), Some(color)) => Some(Fill::Solid(with_opacity(color, effects.fill_opacity))),
            _ => None,
        };
        Self { alignment: effects.text_alignment, properties, fill, border: style.graphic_border, shadow: effects.shadow() }
    }
}

fn parse_opacity(value: &str) -> Option<u32> {
    let percent = value.trim().strip_suffix('%')?.parse::<f64>().ok()?;
    (0.0..=100.0).contains(&percent).then(|| (percent * 1000.0).round() as u32)
}

fn opacity_byte(opacity: Option<u32>) -> u8 {
    ((opacity.unwrap_or(100_000) * 255 + 50_000) / 100_000) as u8
}

fn with_opacity(color: RgbColor, opacity: Option<u32>) -> Rgba {
    Rgba { a: opacity_byte(opacity), ..rgb_to_rgba(color) }
}

fn picture_border((color, width_emu): (RgbColor, i64)) -> ShapeStroke {
    ShapeStroke { color: rgb_to_rgba(color), width_emu, dash: None, head_end: None, tail_end: None }
}

const fn rgb_to_rgba(color: RgbColor) -> Rgba {
    Rgba {
        r: color.r,
        g: color.g,
        b: color.b,
        a: 255,
    }
}

/// Resolves a shape graphic style's outline (color + EMU width, plus a recognized dash
/// preset). `draw:stroke="solid"` is a plain outline; `draw:stroke="dash"` additionally
/// resolves `draw:stroke-dash` against the dash catalog and recognizes its geometry as a
/// model [`DashStyle`]. `none`/absent is no outline; a non-solid/non-dash or color-less
/// outline degrades to none with a finding. A `dash` outline whose named definition is
/// missing keeps its color/width and reports the dropped pattern (a solid outline).
fn resolve_shape_stroke(
    style: &OdfStyle,
    defs: DrawDefs<'_>,
    reporter: &mut Reporter,
) -> Option<ResolvedStroke> {
    let dashed = match style.graphic_stroke.as_deref() {
        Some("solid") => false,
        Some("dash") => true,
        None | Some("none") => return None,
        Some(_) => {
            reporter.report("odf.draw.shape-stroke".to_owned(), ModelOutcome::Degraded);
            return None;
        }
    };
    let Some(color) = style.graphic_stroke_color else {
        reporter.report("odf.draw.shape-stroke".to_owned(), ModelOutcome::Degraded);
        return None;
    };
    let dash = if dashed {
        match style
            .graphic_stroke_dash_name
            .as_deref()
            .and_then(|name| defs.dashes.get(name))
        {
            Some(def) => Some(dash_style_from_def(def)),
            None => {
                // A dashed outline whose `<draw:stroke-dash>` is missing/unresolvable:
                // keep the color/width as a solid outline, report the dropped pattern.
                reporter.report(
                    "odf.draw.stroke-dash-unresolved".to_owned(),
                    ModelOutcome::Degraded,
                );
                None
            }
        }
    } else {
        None
    };
    Some(ResolvedStroke {
        opacity: style.effects.stroke_opacity,
        color,
        width_emu: style.graphic_stroke_width.unwrap_or(0),
        dash,
    })
}

/// Resolves a floating image's `draw:mirror` into the model's flip pair
/// (`horizontal` → across the vertical axis, `vertical` → across the horizontal).
/// The plain axis tokens round-trip; a page-parity variant (`horizontal-on-even`/
/// `-odd`) or any unrecognized token has no model form, so the whole mirror
/// degrades to no flip with a finding rather than silently re-emitting a partial
/// value.
fn resolve_graphic_mirror(style: &OdfStyle, reporter: &mut Reporter) -> (bool, bool) {
    let Some(value) = style.graphic_mirror.as_deref() else {
        return (false, false);
    };
    if value == "none" { return (false, false); }
    let mut flip_h = false;
    let mut flip_v = false;
    let mut clean = true;
    for token in value.split_whitespace() {
        match token {
            "horizontal" => flip_h = true,
            "vertical" => flip_v = true,
            _ => clean = false,
        }
    }
    if !clean {
        reporter.report(
            "odf.style.graphic-mirror-deferred".to_owned(),
            ModelOutcome::Degraded,
        );
        return (false, false);
    }
    (flip_h, flip_v)
}

/// Builds a `ShapeDraft` from a `draw:rect`'s attributes alone (no reader
/// consumption), shared by the self-closing (`Event::Empty`) and open
/// (`Event::Start`) forms. Returns `None` (reported) for a non-floating anchor or a
/// missing extent — the shape is then skipped, not modeled.
#[allow(clippy::too_many_arguments)]
fn build_shape_draft(
    reader: &NsReader<&[u8]>,
    shape: &BytesStart<'_>,
    geometry: ShapeGeometry,
    limits: OdfImportLimits,
    attributes: &mut usize,
    attribute_bytes: &mut usize,
    automatic_styles: &AutomaticStyles,
    defs: DrawDefs<'_>,
    reporter: &mut Reporter,
) -> Result<Option<ShapeDraft>, OdfError> {
    let mut width_emu = None;
    let mut height_emu = None;
    let mut anchor_type: Option<String> = None;
    let mut x_emu: Option<i64> = None;
    let mut y_emu: Option<i64> = None;
    let mut offset_clamped = false;
    let mut z_index: Option<u32> = None;
    let mut style_name: Option<String> = None;
    let mut transform = None;
    for attribute in shape.attributes() {
        let attribute = attribute.map_err(|_| OdfError::MalformedContent)?;
        count_attribute(&attribute, attributes, attribute_bytes, limits)?;
        let (namespace, local) = reader.resolver().resolve_attribute(attribute.key);
        match namespace_kind(&namespace) {
            NamespaceKind::Svg => match local.as_ref() {
                b"width" => width_emu = parse_emu(&decode_attribute(&attribute)?),
                b"height" => height_emu = parse_emu(&decode_attribute(&attribute)?),
                b"x" => {
                    x_emu = parse_offset_emu(&decode_attribute(&attribute)?);
                    offset_clamped |= x_emu.is_none();
                }
                b"y" => {
                    y_emu = parse_offset_emu(&decode_attribute(&attribute)?);
                    offset_clamped |= y_emu.is_none();
                }
                _ => {}
            },
            NamespaceKind::Text if local.as_ref() == b"anchor-type" => {
                anchor_type = Some(decode_attribute(&attribute)?);
            }
            NamespaceKind::Draw => match local.as_ref() {
                b"transform" => transform = Some(decode_attribute(&attribute)?),
                b"z-index" => {
                    z_index = decode_attribute(&attribute)?
                        .parse::<i64>()
                        .ok()
                        .map(|value| value.clamp(0, i64::from(u32::MAX)) as u32);
                }
                b"style-name" => style_name = Some(decode_attribute(&attribute)?),
                _ => {}
            },
            _ => {}
        }
    }
    let Some((horizontal_rel, vertical_rel)) =
        anchor_type.as_deref().and_then(floating_anchor_rels)
    else {
        // A non-floating (as-char) or deferred (char/frame) anchor, or none: the
        // group-of-one model needs a floating anchor, so the shape is skipped.
        reporter.report("odf.draw.shape-anchor".to_owned(), ModelOutcome::Degraded);
        return Ok(None);
    };
    let (Some(width_emu), Some(height_emu)) = (width_emu, height_emu) else {
        reporter.report(
            "odf.draw.shape-extent-missing".to_owned(),
            ModelOutcome::Degraded,
        );
        return Ok(None);
    };
    if offset_clamped {
        reporter.report(
            "odf.draw.anchor-offset-clamped".to_owned(),
            ModelOutcome::Degraded,
        );
    }
    let style = style_name
        .as_deref()
        .and_then(|name| automatic_styles.get(&(StyleFamily::Graphic, name.to_owned())));
    let (wrap, behind_doc, wrap_side, allow_overlap) = style
        .map(|style| resolve_graphic_wrap(style, reporter))
        .unwrap_or((WrapMode::Square, false, None, true));
    let fill = style.and_then(|style| resolve_shape_fill(style, &geometry, defs, reporter));
    let stroke = style.and_then(|style| resolve_shape_stroke(style, defs, reporter));
    Ok(Some(ShapeDraft {
        radial_center: style.and_then(|s| s.graphic_fill_gradient_name.as_ref()).and_then(|name| defs.gradients.get(name))
            .filter(|g| !matches!(g.kind, OdfGradientKind::Linear | OdfGradientKind::Axial)
                && (g.kind != OdfGradientKind::Radial || g.center != [50000, 50000] || transform.is_some()))
            .map(|g| (g.center, g.kind, g.angle)),
        transform,
        shadow: style.and_then(|s| s.effects.shadow()),
        geometry,
        horizontal_rel,
        vertical_rel,
        horizontal_offset_emu: x_emu.unwrap_or(0),
        vertical_offset_emu: y_emu.unwrap_or(0),
        relative_height: z_index,
        width_emu,
        height_emu,
        wrap,
        behind_doc,
        wrap_side,
        allow_overlap,
        fill,
        stroke,
        flip_h: false,
        flip_v: false,
    }))
}

/// Builds a `ShapeDraft` from a `draw:line`'s attributes. A line is positioned by
/// its two endpoints (`svg:x1`/`y1`/`x2`/`y2`), which map to the group's bounding
/// box (offset = min, extent = |delta|) plus a flip pair encoding which diagonal
/// the endpoints span. A line has an outline but no fill. Returns `None` (reported)
/// for a non-floating anchor or an endpoint that does not parse (negative/out of
/// range — signed offsets are a later increment).
#[allow(clippy::too_many_arguments)]
fn build_line_draft(
    reader: &NsReader<&[u8]>,
    line: &BytesStart<'_>,
    limits: OdfImportLimits,
    attributes: &mut usize,
    attribute_bytes: &mut usize,
    automatic_styles: &AutomaticStyles,
    defs: DrawDefs<'_>,
    reporter: &mut Reporter,
) -> Result<Option<ShapeDraft>, OdfError> {
    let mut x1 = None;
    let mut y1 = None;
    let mut x2 = None;
    let mut y2 = None;
    let mut anchor_type: Option<String> = None;
    let mut z_index: Option<u32> = None;
    let mut style_name: Option<String> = None;
    for attribute in line.attributes() {
        let attribute = attribute.map_err(|_| OdfError::MalformedContent)?;
        count_attribute(&attribute, attributes, attribute_bytes, limits)?;
        let (namespace, local) = reader.resolver().resolve_attribute(attribute.key);
        match namespace_kind(&namespace) {
            NamespaceKind::Svg => match local.as_ref() {
                b"x1" => x1 = parse_offset_emu(&decode_attribute(&attribute)?),
                b"y1" => y1 = parse_offset_emu(&decode_attribute(&attribute)?),
                b"x2" => x2 = parse_offset_emu(&decode_attribute(&attribute)?),
                b"y2" => y2 = parse_offset_emu(&decode_attribute(&attribute)?),
                _ => {}
            },
            NamespaceKind::Text if local.as_ref() == b"anchor-type" => {
                anchor_type = Some(decode_attribute(&attribute)?);
            }
            NamespaceKind::Draw => match local.as_ref() {
                b"z-index" => {
                    z_index = decode_attribute(&attribute)?
                        .parse::<i64>()
                        .ok()
                        .map(|value| value.clamp(0, i64::from(u32::MAX)) as u32);
                }
                b"style-name" => style_name = Some(decode_attribute(&attribute)?),
                _ => {}
            },
            _ => {}
        }
    }
    let Some((horizontal_rel, vertical_rel)) =
        anchor_type.as_deref().and_then(floating_anchor_rels)
    else {
        reporter.report("odf.draw.shape-anchor".to_owned(), ModelOutcome::Degraded);
        return Ok(None);
    };
    let (Some(x1), Some(y1), Some(x2), Some(y2)) = (x1, y1, x2, y2) else {
        reporter.report(
            "odf.draw.line-endpoint-missing".to_owned(),
            ModelOutcome::Degraded,
        );
        return Ok(None);
    };
    let offset_x = x1.min(x2);
    let offset_y = y1.min(y2);
    let width_emu = (x2 - x1).abs();
    let height_emu = (y2 - y1).abs();
    if width_emu > MAX_EMU || height_emu > MAX_EMU {
        reporter.report("odf.draw.line-extent-out-of-range".into(), ModelOutcome::Degraded);
        return Ok(None);
    }
    let style = style_name
        .as_deref()
        .and_then(|name| automatic_styles.get(&(StyleFamily::Graphic, name.to_owned())));
    let (wrap, behind_doc, wrap_side, allow_overlap) = style
        .map(|style| resolve_graphic_wrap(style, reporter))
        .unwrap_or((WrapMode::Square, false, None, true));
    let stroke = style.and_then(|style| resolve_shape_stroke(style, defs, reporter));
    Ok(Some(ShapeDraft {
        radial_center: None,
        transform: None,
        shadow: style.and_then(|s| s.effects.shadow()),
        geometry: ShapeGeometry::Line,
        horizontal_rel: style.map_or(horizontal_rel, |s| resolve_horizontal_rel(s, horizontal_rel, reporter)),
        vertical_rel: style.map_or(vertical_rel, |s| resolve_vertical_rel(s, vertical_rel, reporter)),
        horizontal_offset_emu: offset_x,
        vertical_offset_emu: offset_y,
        relative_height: z_index,
        width_emu,
        height_emu,
        wrap,
        behind_doc,
        wrap_side,
        allow_overlap,
        fill: None,
        stroke,
        flip_h: x1 > x2,
        flip_v: y1 > y2,
    }))
}

/// Consumes an open shape element's subtree (a `draw:rect`/`draw:ellipse`/`draw:line`
/// that was NOT self-closing), dropping any child — a text body or decoration is not
/// modeled this increment, reported as `odf.draw.shape-body`. The caller undoes the
/// `Start`'s depth increment; this consumes the matching `End`.
#[allow(clippy::too_many_arguments)]
fn consume_shape_subtree(
    mut custom: Option<&mut Option<casual_doc_model::v1::CustomGeometry>>,
    reader: &mut NsReader<&[u8]>,
    shape_depth: usize,
    limits: OdfImportLimits,
    elements: &mut usize,
    attributes: &mut usize,
    attribute_bytes: &mut usize,
    cancellation: &CancellationToken,
    reporter: &mut Reporter,
) -> Result<(), OdfError> {
    let mut sub_depth = 0_usize;
    let mut buffer = Vec::new();
    let mut body_dropped = false;
    loop {
        check_cancelled(cancellation)?;
        let event = reader
            .read_event_into(&mut buffer)
            .map_err(|_| OdfError::MalformedContent)?;
        match event {
            Event::Eof | Event::DocType(_) => return Err(OdfError::MalformedContent),
            Event::Start(element) => {
                sub_depth = sub_depth.checked_add(1).ok_or(OdfError::MalformedContent)?;
                enforce(
                    "odf_content_xml_depth",
                    shape_depth
                        .checked_add(sub_depth)
                        .ok_or(OdfError::MalformedContent)?,
                    limits.max_xml_depth,
                )?;
                *elements = checked_increment(*elements)?;
                enforce(
                    "odf_content_xml_elements",
                    *elements,
                    limits.max_xml_elements,
                )?;
                validate_name(&element, limits)?;
                let name = resolved_name(reader, &element);
                count_attributes_only(&element, attributes, attribute_bytes, limits)?;
                if is_active(&name) {
                    reporter.report(ACTIVE_CONTENT_FINDING.to_owned(), ModelOutcome::Degraded);
                    skip_active_subtree(
                        reader,
                        limits,
                        shape_depth
                            .checked_add(sub_depth)
                            .ok_or(OdfError::MalformedContent)?,
                        elements,
                        attributes,
                        attribute_bytes,
                        cancellation,
                    )?;
                    sub_depth = sub_depth.checked_sub(1).ok_or(OdfError::MalformedContent)?;
                } else {
                    body_dropped = true;
                }
            }
            Event::Empty(element) => {
                *elements = checked_increment(*elements)?;
                enforce(
                    "odf_content_xml_elements",
                    *elements,
                    limits.max_xml_elements,
                )?;
                validate_name(&element, limits)?;
                count_attributes_only(&element, attributes, attribute_bytes, limits)?;
                // LibreOffice emits an empty paragraph on connectors with no caption.
                let placeholder = sub_depth == 0 && element.attributes().next().is_none()
                    && is_name(&resolved_name(reader, &element), NamespaceKind::Text, b"p");
                if sub_depth == 0 && is_name(&resolved_name(reader, &element), NamespaceKind::Draw, b"enhanced-geometry")
                    && let Some(slot) = custom.take()
                {
                    *slot = enhanced_path::read(reader, &element);
                    body_dropped |= slot.is_none();
                } else {
                    body_dropped |= !placeholder;
                }
            }
            Event::End(_) => {
                if sub_depth == 0 {
                    break;
                }
                sub_depth = sub_depth.checked_sub(1).ok_or(OdfError::MalformedContent)?;
            }
            Event::Text(text) => {
                if text
                    .into_inner()
                    .iter()
                    .any(|byte| !byte.is_ascii_whitespace())
                {
                    body_dropped = true;
                }
            }
            _ => {}
        }
        buffer.clear();
    }
    if body_dropped {
        reporter.report("odf.draw.shape-body".to_owned(), ModelOutcome::Degraded);
    }
    Ok(())
}

/// Sub-parses an open (non-self-closing) box shape (`draw:rect`/`draw:ellipse`):
/// reads the shape's attributes, then consumes its subtree.
#[allow(clippy::too_many_arguments)]
fn parse_draw_shape(
    reader: &mut NsReader<&[u8]>,
    shape: &BytesStart<'_>,
    geometry: ShapeGeometry,
    shape_depth: usize,
    limits: OdfImportLimits,
    elements: &mut usize,
    attributes: &mut usize,
    attribute_bytes: &mut usize,
    automatic_styles: &AutomaticStyles,
    defs: DrawDefs<'_>,
    cancellation: &CancellationToken,
    reporter: &mut Reporter,
) -> Result<Option<ShapeDraft>, OdfError> {
    let draft = build_shape_draft(
        reader,
        shape,
        geometry,
        limits,
        attributes,
        attribute_bytes,
        automatic_styles,
        defs,
        reporter,
    )?;
    consume_shape_subtree(
        None,
        reader,
        shape_depth,
        limits,
        elements,
        attributes,
        attribute_bytes,
        cancellation,
        reporter,
    )?;
    Ok(draft)
}

/// Sub-parses an open (non-self-closing) `draw:line`: reads the line's endpoints,
/// then consumes its subtree.
#[allow(clippy::too_many_arguments)]
fn parse_draw_line(
    reader: &mut NsReader<&[u8]>,
    line: &BytesStart<'_>,
    line_depth: usize,
    limits: OdfImportLimits,
    elements: &mut usize,
    attributes: &mut usize,
    attribute_bytes: &mut usize,
    automatic_styles: &AutomaticStyles,
    defs: DrawDefs<'_>,
    cancellation: &CancellationToken,
    reporter: &mut Reporter,
) -> Result<Option<ShapeDraft>, OdfError> {
    let draft = build_line_draft(
        reader,
        line,
        limits,
        attributes,
        attribute_bytes,
        automatic_styles,
        defs,
        reporter,
    )?;
    consume_shape_subtree(
        None,
        reader,
        line_depth,
        limits,
        elements,
        attributes,
        attribute_bytes,
        cancellation,
        reporter,
    )?;
    Ok(draft)
}

/// Reads a box-geometry (`draw:rect`/`draw:ellipse`) child of a `draw:g`, keeping
/// its ABSOLUTE `svg:x/y/width/height`. Returns `None` (reported) for a missing
/// extent or a negative/out-of-range coordinate (the unsigned codec cannot model it).
#[allow(clippy::too_many_arguments)]
fn read_group_box_child(
    reader: &NsReader<&[u8]>,
    element: &BytesStart<'_>,
    geometry: ShapeGeometry,
    limits: OdfImportLimits,
    attributes: &mut usize,
    attribute_bytes: &mut usize,
    automatic_styles: &AutomaticStyles,
    defs: DrawDefs<'_>,
    reporter: &mut Reporter,
) -> Result<Option<GroupChildDraft>, OdfError> {
    let mut x = None;
    let mut y = None;
    let mut width = None;
    let mut height = None;
    let mut style_name: Option<String> = None;
    for attribute in element.attributes() {
        let attribute = attribute.map_err(|_| OdfError::MalformedContent)?;
        count_attribute(&attribute, attributes, attribute_bytes, limits)?;
        let (namespace, local) = reader.resolver().resolve_attribute(attribute.key);
        match namespace_kind(&namespace) {
            NamespaceKind::Svg => match local.as_ref() {
                b"x" => x = parse_emu(&decode_attribute(&attribute)?),
                b"y" => y = parse_emu(&decode_attribute(&attribute)?),
                b"width" => width = parse_emu(&decode_attribute(&attribute)?),
                b"height" => height = parse_emu(&decode_attribute(&attribute)?),
                _ => {}
            },
            NamespaceKind::Draw if local.as_ref() == b"style-name" => {
                style_name = Some(decode_attribute(&attribute)?);
            }
            _ => {}
        }
    }
    let (Some(x), Some(y), Some(width), Some(height)) = (x, y, width, height) else {
        reporter.report(
            "odf.draw.group-child-coord".to_owned(),
            ModelOutcome::Degraded,
        );
        return Ok(None);
    };
    let style = style_name
        .as_deref()
        .and_then(|name| automatic_styles.get(&(StyleFamily::Graphic, name.to_owned())));
    let fill = style.and_then(|style| resolve_shape_fill(style, &geometry, defs, reporter));
    let stroke = style.and_then(|style| resolve_shape_stroke(style, defs, reporter));
    Ok(Some(GroupChildDraft::Shape(GroupShapeDraft {
        path: None,
        shadow: style.and_then(|s| s.effects.shadow()),
        geometry,
        abs_x_emu: x,
        abs_y_emu: y,
        width_emu: width,
        height_emu: height,
        fill,
        stroke,
        flip_h: false,
        flip_v: false,
    })))
}

/// Reads a `draw:line` child of a `draw:g`, mapping its endpoints to the ABSOLUTE
/// bounding box + flip pair (`flip_h` = `x1 > x2`, `flip_v` = `y1 > y2`). Returns
/// `None` (reported) for a missing or non-parsing endpoint.
#[allow(clippy::too_many_arguments)]
fn read_group_line_child(
    reader: &NsReader<&[u8]>,
    element: &BytesStart<'_>,
    limits: OdfImportLimits,
    attributes: &mut usize,
    attribute_bytes: &mut usize,
    automatic_styles: &AutomaticStyles,
    defs: DrawDefs<'_>,
    reporter: &mut Reporter,
) -> Result<Option<GroupChildDraft>, OdfError> {
    let mut x1 = None;
    let mut y1 = None;
    let mut x2 = None;
    let mut y2 = None;
    let mut style_name: Option<String> = None;
    for attribute in element.attributes() {
        let attribute = attribute.map_err(|_| OdfError::MalformedContent)?;
        count_attribute(&attribute, attributes, attribute_bytes, limits)?;
        let (namespace, local) = reader.resolver().resolve_attribute(attribute.key);
        match namespace_kind(&namespace) {
            NamespaceKind::Svg => match local.as_ref() {
                b"x1" => x1 = parse_emu(&decode_attribute(&attribute)?),
                b"y1" => y1 = parse_emu(&decode_attribute(&attribute)?),
                b"x2" => x2 = parse_emu(&decode_attribute(&attribute)?),
                b"y2" => y2 = parse_emu(&decode_attribute(&attribute)?),
                _ => {}
            },
            NamespaceKind::Draw if local.as_ref() == b"style-name" => {
                style_name = Some(decode_attribute(&attribute)?);
            }
            _ => {}
        }
    }
    let (Some(x1), Some(y1), Some(x2), Some(y2)) = (x1, y1, x2, y2) else {
        reporter.report(
            "odf.draw.group-child-coord".to_owned(),
            ModelOutcome::Degraded,
        );
        return Ok(None);
    };
    let style = style_name
        .as_deref()
        .and_then(|name| automatic_styles.get(&(StyleFamily::Graphic, name.to_owned())));
    let stroke = style.and_then(|style| resolve_shape_stroke(style, defs, reporter));
    Ok(Some(GroupChildDraft::Shape(GroupShapeDraft {
        path: None,
        shadow: style.and_then(|s| s.effects.shadow()),
        geometry: ShapeGeometry::Line,
        abs_x_emu: x1.min(x2),
        abs_y_emu: y1.min(y2),
        width_emu: (x2 - x1).abs(),
        height_emu: (y2 - y1).abs(),
        fill: None,
        stroke,
        flip_h: x1 > x2,
        flip_v: y1 > y2,
    })))
}

/// Sub-parses a `draw:g` group's subtree off the main loop, capturing its floating
/// anchor and its ordered box/line shape children. The frame `Start` was already
/// read; this consumes the matching `End`. Returns `None` (reported) for a
/// non-floating anchor or a group with no supported shape children. Nested groups
/// and non-shape children are dropped with a finding this increment.
#[allow(clippy::too_many_arguments)]
fn parse_draw_group(
    reader: &mut NsReader<&[u8]>,
    group: &BytesStart<'_>,
    group_depth: usize,
    limits: OdfImportLimits,
    elements: &mut usize,
    attributes: &mut usize,
    attribute_bytes: &mut usize,
    text_bytes: &mut usize,
    automatic_styles: &AutomaticStyles,
    defs: DrawDefs<'_>,
    cancellation: &CancellationToken,
    reporter: &mut Reporter,
) -> Result<Option<GroupDraft>, OdfError> {
    let mut anchor_type: Option<String> = None;
    let mut z_index: Option<u32> = None;
    let mut style_name: Option<String> = None;
    for attribute in group.attributes() {
        let attribute = attribute.map_err(|_| OdfError::MalformedContent)?;
        count_attribute(&attribute, attributes, attribute_bytes, limits)?;
        let (namespace, local) = reader.resolver().resolve_attribute(attribute.key);
        match namespace_kind(&namespace) {
            NamespaceKind::Text if local.as_ref() == b"anchor-type" => {
                anchor_type = Some(decode_attribute(&attribute)?);
            }
            NamespaceKind::Draw => match local.as_ref() {
                b"z-index" => {
                    z_index = decode_attribute(&attribute)?
                        .parse::<i64>()
                        .ok()
                        .map(|value| value.clamp(0, i64::from(u32::MAX)) as u32);
                }
                b"style-name" => style_name = Some(decode_attribute(&attribute)?),
                b"transform" => {
                    // ODF applications ignore a transform on `draw:g` (it is baked
                    // into each child), so there is nothing to honor; report it.
                    reporter.report(
                        "odf.draw.group-transform".to_owned(),
                        ModelOutcome::Degraded,
                    );
                }
                _ => {}
            },
            _ => {}
        }
    }
    let (wrap, behind_doc, wrap_side, allow_overlap) = style_name
        .as_deref()
        .and_then(|name| automatic_styles.get(&(StyleFamily::Graphic, name.to_owned())))
        .map(|style| resolve_graphic_wrap(style, reporter))
        .unwrap_or((WrapMode::Square, false, None, true));

    let children = parse_group_children(
        reader,
        group_depth,
        0,
        limits,
        elements,
        attributes,
        attribute_bytes,
        text_bytes,
        automatic_styles,
        defs,
        cancellation,
        reporter,
    )?;
    if children.is_empty() {
        reporter.report("odf.draw.group-empty".to_owned(), ModelOutcome::Degraded);
        return Ok(None);
    }
    // Each descendant coordinate is individually within `MAX_EMU`, but the union
    // bounding box (max edge − min corner) over ALL descendants (nested groups
    // included) can exceed it. A group whose bbox is out of the model's extent domain
    // must be dropped HERE with a finding — building it would fail `Document::validate`
    // and abort the whole import (losing unrelated content), unlike every other group
    // degrade which drops only the group.
    let Some((min_x, min_y, max_x, max_y)) = group_children_bbox(&children) else {
        // Unreachable: `children` is non-empty and every leaf contributes a box.
        reporter.report("odf.draw.group-empty".to_owned(), ModelOutcome::Degraded);
        return Ok(None);
    };
    if max_x - min_x > MAX_EMU || max_y - min_y > MAX_EMU {
        reporter.report(
            "odf.draw.group-oversized".to_owned(),
            ModelOutcome::Degraded,
        );
        return Ok(None);
    }
    let Some((horizontal_rel, vertical_rel)) =
        anchor_type.as_deref().and_then(floating_anchor_rels)
    else {
        reporter.report("odf.draw.group-anchor".to_owned(), ModelOutcome::Degraded);
        return Ok(None);
    };
    Ok(Some(GroupDraft {
        horizontal_rel,
        vertical_rel,
        relative_height: z_index,
        wrap,
        behind_doc,
        wrap_side,
        allow_overlap,
        children,
    }))
}

/// Parses the ORDERED children of a `draw:g` (the opening `Start`/attributes were
/// already read by the caller) up to — and consuming — its matching `End`, returning
/// the box/line shapes and nested groups in document (paint/z) order. Shared by the
/// top-level [`parse_draw_group`] and its own nested-group recursion.
///
/// Every descendant of a `draw:g` carries ABSOLUTE coordinates (ODF establishes no
/// nested coordinate frame), so a nested `draw:g` recurses into this same function and
/// its children keep their absolute positions — the bbox reduction to per-level
/// offsets happens at build time. `nesting_depth` is the model group depth of the
/// group whose children are being parsed (0 for the top-level group); a nested group
/// one level deeper than [`MAX_GROUP_DEPTH`] allows is reported (`odf.draw.group-depth`)
/// and skipped rather than built (which would fail `Document::validate`). Recursion is
/// thus bounded by `MAX_GROUP_DEPTH`, and the XML-depth limit is enforced per event.
#[allow(clippy::too_many_arguments)]
fn parse_group_children(
    reader: &mut NsReader<&[u8]>,
    group_depth: usize,
    nesting_depth: u32,
    limits: OdfImportLimits,
    elements: &mut usize,
    attributes: &mut usize,
    attribute_bytes: &mut usize,
    text_bytes: &mut usize,
    automatic_styles: &AutomaticStyles,
    defs: DrawDefs<'_>,
    cancellation: &CancellationToken,
    reporter: &mut Reporter,
) -> Result<Vec<GroupChildDraft>, OdfError> {
    let child_depth = group_depth
        .checked_add(1)
        .ok_or(OdfError::MalformedContent)?;
    let mut children: Vec<GroupChildDraft> = Vec::new();
    let mut buffer = Vec::new();
    loop {
        check_cancelled(cancellation)?;
        let event = reader
            .read_event_into(&mut buffer)
            .map_err(|_| OdfError::MalformedContent)?;
        // Only direct children of this `draw:g` are handled here; a shape child's own
        // subtree (rare — a title/desc) is consumed by `consume_shape_subtree` for the
        // `Start` form, and a nested `draw:g`'s subtree is consumed by the recursive
        // call (or `consume_shape_subtree` when over the depth budget), so the loop
        // always sees this group's own closing `End` at the top level.
        let (element, is_start) = match event {
            Event::Eof | Event::DocType(_) => return Err(OdfError::MalformedContent),
            Event::Start(element) => (element, true),
            Event::Empty(element) => (element, false),
            Event::End(_) => break,
            _ => {
                buffer.clear();
                continue;
            }
        };
        *elements = checked_increment(*elements)?;
        enforce(
            "odf_content_xml_elements",
            *elements,
            limits.max_xml_elements,
        )?;
        enforce("odf_content_xml_depth", child_depth, limits.max_xml_depth)?;
        validate_name(&element, limits)?;
        let name = resolved_name(reader, &element);
        if is_active(&name) {
            reporter.report(ACTIVE_CONTENT_FINDING.to_owned(), ModelOutcome::Degraded);
            count_attributes_only(&element, attributes, attribute_bytes, limits)?;
            if is_start {
                skip_active_subtree(
                    reader,
                    limits,
                    child_depth,
                    elements,
                    attributes,
                    attribute_bytes,
                    cancellation,
                )?;
            }
            buffer.clear();
            continue;
        }
        if is_start && is_name(&name, NamespaceKind::Draw, b"custom-shape") {
            let draft = read_group_box_child(reader, &element, ShapeGeometry::Other, limits,
                attributes, attribute_bytes, automatic_styles, defs, reporter)?;
            let mut path = None;
            consume_shape_subtree(Some(&mut path), reader, child_depth, limits, elements,
                attributes, attribute_bytes, cancellation, reporter)?;
            if let (Some(GroupChildDraft::Shape(mut shape)), Some(geometry)) = (draft, path) {
                shape.path = Some(geometry);
                children.push(GroupChildDraft::Shape(shape));
            } else {
                reporter.report("odf.draw.group-content".into(), ModelOutcome::Degraded);
            }
            buffer.clear();
            continue;
        }
        let child = if let Some(geometry) = draw_shape_geometry(&name) {
            read_group_box_child(
                reader,
                &element,
                geometry,
                limits,
                attributes,
                attribute_bytes,
                automatic_styles,
                defs,
                reporter,
            )?
        } else if is_name(&name, NamespaceKind::Draw, b"line") {
            read_group_line_child(
                reader,
                &element,
                limits,
                attributes,
                attribute_bytes,
                automatic_styles,
                defs,
                reporter,
            )?
        } else if is_name(&name, NamespaceKind::Draw, b"g") {
            // A NESTED group. Count its own attributes (a transform on a `draw:g` is
            // ignored by ODF — it is baked into the descendants' absolute coords — so
            // report it exactly like the top-level group does, then recurse).
            for attribute in element.attributes() {
                let attribute = attribute.map_err(|_| OdfError::MalformedContent)?;
                count_attribute(&attribute, attributes, attribute_bytes, limits)?;
                let (namespace, local) = reader.resolver().resolve_attribute(attribute.key);
                if namespace_kind(&namespace) == NamespaceKind::Draw
                    && local.as_ref() == b"transform"
                {
                    reporter.report(
                        "odf.draw.group-transform".to_owned(),
                        ModelOutcome::Degraded,
                    );
                }
            }
            // A nested group would sit at model depth `nesting_depth + 1`; refuse it
            // once that would exceed `MAX_GROUP_DEPTH` (equivalently `nesting_depth >=
            // MAX_GROUP_DEPTH`), which also bounds this function's recursion.
            if nesting_depth >= MAX_GROUP_DEPTH {
                // One level past what the model permits: report and skip the subtree
                // rather than build a group `Document::validate` would reject.
                reporter.report("odf.draw.group-depth".to_owned(), ModelOutcome::Degraded);
                if is_start {
                    consume_shape_subtree(
                        None,
                        reader,
                        child_depth,
                        limits,
                        elements,
                        attributes,
                        attribute_bytes,
                        cancellation,
                        reporter,
                    )?;
                }
                buffer.clear();
                continue;
            }
            if is_start {
                let nested = parse_group_children(
                    reader,
                    child_depth,
                    nesting_depth + 1,
                    limits,
                    elements,
                    attributes,
                    attribute_bytes,
                    text_bytes,
                    automatic_styles,
                    defs,
                    cancellation,
                    reporter,
                )?;
                if nested.is_empty() {
                    reporter.report("odf.draw.group-empty".to_owned(), ModelOutcome::Degraded);
                } else {
                    children.push(GroupChildDraft::Group(nested));
                }
            } else {
                // A self-closing `<draw:g/>`: an empty nested group, nothing to build.
                reporter.report("odf.draw.group-empty".to_owned(), ModelOutcome::Degraded);
            }
            buffer.clear();
            continue;
        } else if is_name(&name, NamespaceKind::Draw, b"frame") {
            // An embedded-picture child (`draw:frame > draw:image`). The frame carries
            // ABSOLUTE `svg:x/y/width/height` (like a shape child); its image href is
            // validated + typed by `parse_draw_frame` (the same security path as the
            // inline image, so an unsafe/linked href is never adopted). A frame that is
            // a text box, has no safe image, or lacks a modelable position is dropped
            // with the `group-content` finding — the group keeps its other children.
            let (mut fx, mut fy, mut fw, mut fh) = (None, None, None, None);
            for attribute in element.attributes() {
                let attribute = attribute.map_err(|_| OdfError::MalformedContent)?;
                // Do NOT count here: `parse_draw_frame` (Start) or the
                // `count_attributes_only` below (Empty) charges the frame's attributes
                // exactly once.
                let (namespace, local) = reader.resolver().resolve_attribute(attribute.key);
                if namespace_kind(&namespace) == NamespaceKind::Svg {
                    match local.as_ref() {
                        b"x" => fx = parse_emu(&decode_attribute(&attribute)?),
                        b"y" => fy = parse_emu(&decode_attribute(&attribute)?),
                        b"width" => fw = parse_emu(&decode_attribute(&attribute)?),
                        b"height" => fh = parse_emu(&decode_attribute(&attribute)?),
                        _ => {}
                    }
                }
            }
            let image = if is_start {
                // Reuse the inline-frame sub-parser wholesale (href validation, media
                // typing, alt-text capture, active-content stripping); it consumes the
                // frame's subtree AND its matching `End`.
                match parse_draw_frame(
                    None, &mut picture_geometry::Sizes::default(),
                    reader,
                    &element,
                    child_depth,
                    limits,
                    elements,
                    attributes,
                    attribute_bytes,
                    text_bytes,
                    automatic_styles,
                    cancellation,
                    reporter,
                )? {
                    Some(FrameContent::Image(image)) => {
                        Some((image.part_name, image.media_type, image.descr, image.opacity, image.flip_h, image.flip_v, image.border))
                    }
                    Some(FrameContent::AnchoredImage(anchored)) => {
                        if anchored.rotation.is_some() { reporter.report("odf.draw.group-transform".into(), ModelOutcome::Degraded); }
                        Some((anchored.part_name, anchored.media_type, anchored.descr, anchored.opacity, anchored.flip_h, anchored.flip_v, anchored.border))
                    }
                    // A text box or an image-less/unsafe frame: no picture to model.
                    Some(FrameContent::TextBox(_)) | None => None,
                }
            } else {
                // A self-closing `<draw:frame/>`: no image child at all.
                count_attributes_only(&element, attributes, attribute_bytes, limits)?;
                None
            };
            match image {
                Some((part_name, media_type, descr, opacity, flip_h, flip_v, border)) => {
                    if let (Some(x), Some(y), Some(width), Some(height)) = (fx, fy, fw, fh) {
                        children.push(GroupChildDraft::Picture(GroupPictureDraft {
                            opacity, flip_h, flip_v, border,
                            abs_x_emu: x,
                            abs_y_emu: y,
                            width_emu: width,
                            height_emu: height,
                            part_name,
                            media_type,
                            descr,
                        }));
                    } else {
                        // A safe image but a missing/out-of-range position: the unsigned
                        // offset codec cannot model it, so drop it like a shape child.
                        reporter.report(
                            "odf.draw.group-child-coord".to_owned(),
                            ModelOutcome::Degraded,
                        );
                    }
                }
                None => {
                    reporter.report("odf.draw.group-content".to_owned(), ModelOutcome::Degraded);
                }
            }
            buffer.clear();
            continue;
        } else {
            // A text-box/control or any other element: count its attributes and skip;
            // unsupported children are deferred with a finding this increment.
            count_attributes_only(&element, attributes, attribute_bytes, limits)?;
            reporter.report("odf.draw.group-content".to_owned(), ModelOutcome::Degraded);
            None
        };
        if let Some(child) = child {
            children.push(child);
        }
        // Consume a `Start`-form leaf child's subtree so the loop resumes at the
        // group's next child (or its own `End`).
        if is_start {
            consume_shape_subtree(
                None,
                reader,
                child_depth,
                limits,
                elements,
                attributes,
                attribute_bytes,
                cancellation,
                reporter,
            )?;
        }
        buffer.clear();
    }
    Ok(children)
}

/// The union bounding box `(min_x, min_y, max_x, max_y)` in ABSOLUTE coordinates over
/// every LEAF shape reachable from `children` (recursing through nested groups).
/// `None` only when there is no leaf (an all-empty tree), which the caller treats as
/// an empty group. Each leaf coordinate is bounded by `parse_emu` to `0..=MAX_EMU`, so
/// the sums here cannot overflow `i64`.
fn group_children_bbox(children: &[GroupChildDraft]) -> Option<(i64, i64, i64, i64)> {
    let mut bounds: Option<(i64, i64, i64, i64)> = None;
    for child in children {
        let (min_x, min_y, max_x, max_y) = match child {
            GroupChildDraft::Shape(shape) => (
                shape.abs_x_emu,
                shape.abs_y_emu,
                shape.abs_x_emu + shape.width_emu,
                shape.abs_y_emu + shape.height_emu,
            ),
            GroupChildDraft::Picture(picture) => (
                picture.abs_x_emu,
                picture.abs_y_emu,
                picture.abs_x_emu + picture.width_emu,
                picture.abs_y_emu + picture.height_emu,
            ),
            GroupChildDraft::Group(nested) => group_children_bbox(nested)?,
        };
        bounds = Some(match bounds {
            None => (min_x, min_y, max_x, max_y),
            Some((bx0, by0, bx1, by1)) => (
                bx0.min(min_x),
                by0.min(min_y),
                bx1.max(max_x),
                by1.max(max_y),
            ),
        });
    }
    bounds
}

#[allow(clippy::too_many_arguments)]
fn parse_draw_frame(
    mut package: Option<&mut crate::OdtPackage<'_>>,
    sizes: &mut picture_geometry::Sizes,
    reader: &mut NsReader<&[u8]>,
    frame: &BytesStart<'_>,
    frame_depth: usize,
    limits: OdfImportLimits,
    elements: &mut usize,
    attributes: &mut usize,
    attribute_bytes: &mut usize,
    text_bytes: &mut usize,
    automatic_styles: &AutomaticStyles,
    cancellation: &CancellationToken,
    reporter: &mut Reporter,
) -> Result<Option<FrameContent>, OdfError> {
    let mut width_emu = None;
    let mut height_emu = None;
    let mut anchor_type: Option<String> = None;
    let mut x_emu: Option<i64> = None;
    let mut y_emu: Option<i64> = None;
    // A present `svg:x`/`svg:y` that fails to parse or exceeds the offset limit stays
    // `None`; the offset then defaults to 0 and the drop is reported per-axis at the
    // anchored-image construction (only for an axis actually using the offset).
    let mut z_index: Option<u32> = None;
    let mut graphic_style_name: Option<String> = None;
    let mut transform = None;
    for attribute in frame.attributes() {
        let attribute = attribute.map_err(|_| OdfError::MalformedContent)?;
        count_attribute(&attribute, attributes, attribute_bytes, limits)?;
        let (namespace, local) = reader.resolver().resolve_attribute(attribute.key);
        match namespace_kind(&namespace) {
            NamespaceKind::Svg => match local.as_ref() {
                b"width" => width_emu = parse_emu(&decode_attribute(&attribute)?),
                b"height" => height_emu = parse_emu(&decode_attribute(&attribute)?),
                b"x" => x_emu = parse_offset_emu(&decode_attribute(&attribute)?),
                b"y" => y_emu = parse_offset_emu(&decode_attribute(&attribute)?),
                _ => {}
            },
            NamespaceKind::Text if local.as_ref() == b"anchor-type" => {
                anchor_type = Some(decode_attribute(&attribute)?);
            }
            NamespaceKind::Draw => match local.as_ref() {
                b"z-index" => {
                    z_index = decode_attribute(&attribute)?
                        .parse::<i64>()
                        .ok()
                        .map(|value| value.clamp(0, i64::from(u32::MAX)) as u32);
                }
                b"style-name" => graphic_style_name = Some(decode_attribute(&attribute)?),
                b"transform" => transform = Some(decode_attribute(&attribute)?),
                b"name" => {}
                _ => reporter.report(attribute_feature(reader, &attribute), ModelOutcome::Degraded),
            },
            NamespaceKind::Foreign if !is_namespace_declaration(&attribute) => {
                reporter.report(attribute_feature(reader, &attribute), ModelOutcome::Degraded);
            }
            _ => {}
        }
    }

    let mut href: Option<String> = None;
    let mut descr: Option<String> = None;
    let mut capture_depth: Option<usize> = None;
    let mut descr_text = String::new();
    let mut reported_unsupported = false;
    // A `draw:text-box` child (mutually exclusive with an image in practice; an
    // image, if also present, wins). `text_box` holds the flattened body; a `None`
    // means no text box was seen. `box_depth` is the box element's sub-depth so we
    // know when text events belong to its body.
    let mut text_box: Option<String> = None;
    let mut box_depth: Option<usize> = None;
    let mut box_dropped = false;
    let mut sub_depth = 0_usize;
    let mut buffer = Vec::new();

    loop {
        check_cancelled(cancellation)?;
        let event = reader
            .read_event_into(&mut buffer)
            .map_err(|_| OdfError::MalformedContent)?;
        match event {
            Event::Eof => return Err(OdfError::MalformedContent),
            Event::DocType(_) => return Err(OdfError::MalformedContent),
            Event::Start(element) => {
                sub_depth = sub_depth.checked_add(1).ok_or(OdfError::MalformedContent)?;
                enforce(
                    "odf_content_xml_depth",
                    frame_depth
                        .checked_add(sub_depth)
                        .ok_or(OdfError::MalformedContent)?,
                    limits.max_xml_depth,
                )?;
                *elements = checked_increment(*elements)?;
                enforce(
                    "odf_content_xml_elements",
                    *elements,
                    limits.max_xml_elements,
                )?;
                validate_name(&element, limits)?;
                let name = resolved_name(reader, &element);
                if is_active(&name) {
                    // Drop the active-content subtree wholesale, exactly like the
                    // body pass. Merely counting and continuing would let the
                    // loop keep walking into the subtree, so a macro source under
                    // a nested svg:title/desc would be captured into `descr`, or a
                    // draw:image nested in active content would be adopted as the
                    // frame's image, and either would be re-emitted on export.
                    reporter.report(ACTIVE_CONTENT_FINDING.to_owned(), ModelOutcome::Degraded);
                    count_attributes_only(&element, attributes, attribute_bytes, limits)?;
                    skip_active_subtree(
                        reader,
                        limits,
                        frame_depth
                            .checked_add(sub_depth)
                            .ok_or(OdfError::MalformedContent)?,
                        elements,
                        attributes,
                        attribute_bytes,
                        cancellation,
                    )?;
                    sub_depth = sub_depth.checked_sub(1).ok_or(OdfError::MalformedContent)?;
                    buffer.clear();
                    continue;
                } else if is_name(&name, NamespaceKind::Draw, b"image")
                    && box_depth.is_none_or(|depth| sub_depth <= depth)
                {
                    // A frame-level image (NOT one nested inside a text box's body,
                    // which must be treated as box content — flattened away — so a
                    // Start-form nested image cannot hijack the frame into an image
                    // and discard the box, unlike the Empty form).
                    if href.is_none() {
                        href = read_href(reader, &element, attributes, attribute_bytes, limits)?;
                    } else {
                        count_attributes_only(&element, attributes, attribute_bytes, limits)?;
                    }
                } else if is_name(&name, NamespaceKind::Draw, b"text-box") && text_box.is_none() {
                    // Start capturing an inline text box's body (flattened plain
                    // text). Its own attributes carry no modeled semantics here.
                    count_attributes_only(&element, attributes, attribute_bytes, limits)?;
                    text_box = Some(String::new());
                    box_depth = Some(sub_depth);
                } else if box_depth.is_some_and(|depth| sub_depth > depth)
                    && name.namespace == NamespaceKind::Text
                    && matches!(name.local.as_slice(), b"p" | b"h")
                {
                    // A body paragraph inside the box: separate flattened
                    // paragraphs with a line break (which re-exports as
                    // text:line-break and re-imports to the same character).
                    count_attributes_only(&element, attributes, attribute_bytes, limits)?;
                    if let Some(body) = &mut text_box
                        && !body.is_empty()
                        && push_bounded_text(body, "\n", MAX_COMMENT_BODY_BYTES)
                    {
                        box_dropped = true;
                    }
                } else if capture_depth.is_none() && is_svg_title_or_desc(&name) {
                    count_attributes_only(&element, attributes, attribute_bytes, limits)?;
                    capture_depth = Some(sub_depth);
                } else {
                    count_attributes_only(&element, attributes, attribute_bytes, limits)?;
                    if !reported_unsupported {
                        reported_unsupported = true;
                        reporter
                            .report("odf.draw.frame-content".to_owned(), ModelOutcome::Degraded);
                    }
                }
            }
            Event::Empty(element) => {
                *elements = checked_increment(*elements)?;
                enforce(
                    "odf_content_xml_elements",
                    *elements,
                    limits.max_xml_elements,
                )?;
                validate_name(&element, limits)?;
                let name = resolved_name(reader, &element);
                if is_active(&name) {
                    reporter.report(ACTIVE_CONTENT_FINDING.to_owned(), ModelOutcome::Degraded);
                }
                if let Some(body) = text_box
                    .as_mut()
                    .filter(|_| box_depth.is_some_and(|depth| sub_depth > depth))
                {
                    // Whitespace elements inside the text-box body decode back to
                    // their characters (the exporter emits text:s/tab/line-break),
                    // else spaces would vanish on re-import.
                    if is_name(&name, NamespaceKind::Text, b"s") {
                        let mut count = 1_usize;
                        for attribute in element.attributes() {
                            let attribute = attribute.map_err(|_| OdfError::MalformedContent)?;
                            count_attribute(&attribute, attributes, attribute_bytes, limits)?;
                            let (namespace, local) =
                                reader.resolver().resolve_attribute(attribute.key);
                            if namespace_kind(&namespace) == NamespaceKind::Text
                                && local.as_ref() == b"c"
                            {
                                count = decode_attribute(&attribute)?
                                    .parse()
                                    .map_err(|_| OdfError::MalformedContent)?;
                                if count == 0 {
                                    return Err(OdfError::MalformedContent);
                                }
                            }
                        }
                        enforce("odf_content_space_repeat", count, limits.max_space_repeat)?;
                        if push_bounded_text(body, &" ".repeat(count), MAX_COMMENT_BODY_BYTES) {
                            box_dropped = true;
                        }
                    } else if is_name(&name, NamespaceKind::Text, b"tab")
                        || is_name(&name, NamespaceKind::Text, b"line-break")
                    {
                        count_attributes_only(&element, attributes, attribute_bytes, limits)?;
                        let whitespace = if name.local.as_slice() == b"tab" {
                            "\t"
                        } else {
                            "\n"
                        };
                        if push_bounded_text(body, whitespace, MAX_COMMENT_BODY_BYTES) {
                            box_dropped = true;
                        }
                    } else {
                        count_attributes_only(&element, attributes, attribute_bytes, limits)?;
                    }
                } else if is_name(&name, NamespaceKind::Draw, b"image") && href.is_none() {
                    href = read_href(reader, &element, attributes, attribute_bytes, limits)?;
                } else {
                    count_attributes_only(&element, attributes, attribute_bytes, limits)?;
                }
            }
            Event::End(_) => {
                if sub_depth == 0 {
                    break;
                }
                if capture_depth == Some(sub_depth) {
                    capture_depth = None;
                    let trimmed = descr_text.trim();
                    if descr.is_none() && !trimmed.is_empty() {
                        descr = Some(trimmed.to_owned());
                    }
                    descr_text.clear();
                }
                if box_depth == Some(sub_depth) {
                    // Exited the text-box; stop capturing (its body stays in
                    // `text_box`). A later stray element is not part of the box.
                    box_depth = None;
                }
                sub_depth -= 1;
            }
            Event::Text(text) if capture_depth.is_some() => {
                let decoded = text.decode().map_err(|_| OdfError::MalformedContent)?;
                let value = quick_xml::escape::unescape(&decoded)
                    .map_err(|_| OdfError::MalformedContent)?;
                *text_bytes = text_bytes
                    .checked_add(value.len())
                    .ok_or(OdfError::MalformedContent)?;
                enforce("odf_content_text_bytes", *text_bytes, limits.max_text_bytes)?;
                if descr_text.len().saturating_add(value.len()) <= MAX_DESCR_BYTES {
                    descr_text.push_str(&value);
                }
            }
            Event::Text(text) if box_depth.is_some_and(|depth| sub_depth > depth) => {
                let decoded = text.decode().map_err(|_| OdfError::MalformedContent)?;
                let value = quick_xml::escape::unescape(&decoded)
                    .map_err(|_| OdfError::MalformedContent)?;
                *text_bytes = text_bytes
                    .checked_add(value.len())
                    .ok_or(OdfError::MalformedContent)?;
                enforce("odf_content_text_bytes", *text_bytes, limits.max_text_bytes)?;
                if let Some(body) = &mut text_box
                    && push_bounded_text(body, &value, MAX_COMMENT_BODY_BYTES)
                {
                    box_dropped = true;
                }
            }
            // A `<![CDATA[…]]>` block inside the box body (verbatim text).
            Event::CData(text) if box_depth.is_some_and(|depth| sub_depth > depth) => {
                let value = text.decode().map_err(|_| OdfError::MalformedContent)?;
                *text_bytes = text_bytes
                    .checked_add(value.len())
                    .ok_or(OdfError::MalformedContent)?;
                enforce("odf_content_text_bytes", *text_bytes, limits.max_text_bytes)?;
                if let Some(body) = &mut text_box
                    && push_bounded_text(body, &value, MAX_COMMENT_BODY_BYTES)
                {
                    box_dropped = true;
                }
            }
            // An entity reference (`&amp;`, `&#38;`, …) inside the box body;
            // quick-xml surfaces these separately from `Text`, so without this arm
            // every escaped `&`/`<`/`>` in a text box would silently vanish.
            Event::GeneralRef(reference) if box_depth.is_some_and(|depth| sub_depth > depth) => {
                let value = decode_reference(&reference)?;
                *text_bytes = text_bytes
                    .checked_add(value.len())
                    .ok_or(OdfError::MalformedContent)?;
                enforce("odf_content_text_bytes", *text_bytes, limits.max_text_bytes)?;
                if let Some(body) = &mut text_box
                    && push_bounded_text(body, &value, MAX_COMMENT_BODY_BYTES)
                {
                    box_dropped = true;
                }
            }
            _ => {}
        }
        buffer.clear();
    }

    let mut skew = None;
    if let Some(style) = graphic_style_name.as_ref().and_then(|name| automatic_styles.get(&(StyleFamily::Graphic, name.clone()))) {
        anchor_type = anchor_type.or_else(|| style.graphic_anchor.clone());
        if anchor_type.as_deref() != Some("as-char") && transform.is_none() {
            x_emu = x_emu.or(style.graphic_x);
            y_emu = y_emu.or(style.graphic_y);
        }
    }
    let mut rotation = None;
    if let Some(value) = transform {
        let style = graphic_style_name.as_ref().and_then(|name| automatic_styles.get(&(StyleFamily::Graphic, name.clone())));
        if let (Some(w), Some(h)) = (width_emu, height_emu)
            && let Some(map) = affine_raster::Map::new(&value, w, h)
            && href.is_some()
            && anchor_type.as_deref().and_then(floating_anchor_rels).is_some()
            && x_emu.is_none() && y_emu.is_none()
            && style.is_none_or(|s| matches!(s.graphic_horizontal_pos.as_deref(), None | Some("from-left"))
                && matches!(s.graphic_vertical_pos.as_deref(), None | Some("from-top")))
        {
            if let Some((x,y,angle))=map.rigid(w,h) {
                x_emu = Some(x);
                y_emu = Some(y);
                rotation = angle;
            } else { skew=Some(map); }
        } else {
            reporter.report("odf.draw.frame-transform-deferred".into(), ModelOutcome::Degraded);
        }
    }
    if let Some(mut href) = href {
        // An image wins when a frame carries both (rare/malformed); the text box,
        // if any, is dropped with the frame-content finding already reported.
        if !is_safe_media_href(&href) {
            reporter.report_with_retention(
                "odf.draw.linked-image".to_owned(),
                ModelOutcome::Omitted,
                RetentionOutcome::Blocked,
            );
            return Ok(None);
        }
        let descr = descr.filter(|value| !value.is_empty() && value.len() <= MAX_DESCR_BYTES);
        let graphic = graphic_style_name.as_deref().and_then(|name| {
            automatic_styles.get(&(StyleFamily::Graphic, name.to_owned()))
        });
        if graphic_style_name.is_some() && graphic.is_none() {
            reporter.report("odf.style.unresolved".into(), ModelOutcome::Degraded);
        }
        let mut crop = sizes.crop(package.as_deref_mut(), &href, graphic.and_then(|s| s.graphic_clip),
            limits, cancellation, reporter)?;
        let opacity = graphic.and_then(|style| style.effects.image_opacity).filter(|v| *v < 100_000);
        let (flip_h, flip_v) = graphic.map(|style| resolve_graphic_mirror(style, reporter))
            .unwrap_or((false, false));
        let border = graphic.and_then(|style| style.graphic_border);
        let source_href = href.clone();
        if let Some(map) = skew {
            let path = crate::package::normalized_part_path(&href);
            if !flip_h && !flip_v && border.is_none()
                && let Some(pkg) = package
                && pkg.entries().iter().any(|e| e.part_name == path && e.expanded_bytes <= limits.max_retained_part_bytes.min(16*1024*1024) as u64)
                && let bytes = pkg.read_part_with_cancellation(&path, cancellation)?
                && let Some(name) = pkg.raster_part(limits, || map.picture(&bytes,crop.as_ref()))
            {
                href=name;
                crop=None;
                x_emu=Some(map.x);
                y_emu=Some(map.y);
                width_emu=Some(map.width);
                height_emu=Some(map.height);
                reporter.report("odf.draw.transform-rasterized".into(),ModelOutcome::Degraded);
            } else {
                reporter.report("odf.draw.frame-transform-deferred".into(),ModelOutcome::Degraded);
            }
        }
        // A floating anchor routes to an `AnchoredImage` when the anchor type is one
        // this increment maps (page/paragraph) and the extent is known; otherwise the
        // image stays inline and the dropped anchor is reported.
        if let Some(anchor) = anchor_type.as_deref() {
            if let Some((horizontal_rel, vertical_rel)) = floating_anchor_rels(anchor) {
                // Resolve the frame's graphic style for the wrap + exclusion
                // distances (positioning stays offset-only this increment). Absent
                // or unresolvable → the ODF-default Square wrap with no distances.

                // The style's `style:horizontal-rel`/`style:vertical-rel` pin the
                // per-axis reference precisely when present; absent, the axis keeps
                // the `text:anchor-type`-derived reference above.
                let horizontal_rel = graphic
                    .map(|style| resolve_horizontal_rel(style, horizontal_rel, reporter))
                    .unwrap_or(horizontal_rel);
                let vertical_rel = graphic
                    .map(|style| resolve_vertical_rel(style, vertical_rel, reporter))
                    .unwrap_or(vertical_rel);
                let (wrap, behind_doc, wrap_side, allow_overlap) = graphic
                    .map(|style| resolve_graphic_wrap(style, reporter))
                    .unwrap_or((WrapMode::Square, false, None, true));
                let distances = graphic
                    .map(|style| {
                        (
                            style.graphic_margin_top.unwrap_or(0),
                            style.graphic_margin_bottom.unwrap_or(0),
                            style.graphic_margin_left.unwrap_or(0),
                            style.graphic_margin_right.unwrap_or(0),
                        )
                    })
                    .unwrap_or((0, 0, 0, 0));
                // Alignment positioning from the graphic style's `style:horizontal-pos`
                // / `style:vertical-pos`; an alignment keyword selects Align (the
                // per-axis offset is then ignored), else the axis stays offset-based.
                let horizontal_align =
                    graphic.and_then(|style| resolve_horizontal_align(style, reporter));
                let vertical_align =
                    graphic.and_then(|style| resolve_vertical_align(style, reporter));
                // Picture transforms carried on the graphic style: the flip pair
                // (`draw:mirror`) and a solid border (`fo:border`).

                if let (Some(width_emu), Some(height_emu)) = (width_emu, height_emu) {
                    // Report a clamped offset only for an axis that is actually using
                    // the offset (an aligned axis legitimately ignores its `svg:x`/`y`,
                    // so a bad value there is not a loss).
                    let x_clamped = horizontal_align.is_none() && x_emu.is_none();
                    let y_clamped = vertical_align.is_none() && y_emu.is_none();
                    if x_clamped || y_clamped {
                        reporter.report(
                            "odf.draw.anchor-offset-clamped".to_owned(),
                            ModelOutcome::Degraded,
                        );
                    }
                    return Ok(Some(FrameContent::AnchoredImage(AnchoredDrawingDraft {
                        source_href,
                        crop, rotation,
                        opacity,
                        media_type: media_type_from_href(&href),
                        part_name: href,
                        width_emu,
                        height_emu,
                        descr,
                        horizontal_rel,
                        vertical_rel,
                        horizontal_offset_emu: x_emu.unwrap_or(0),
                        vertical_offset_emu: y_emu.unwrap_or(0),
                        horizontal_align,
                        vertical_align,
                        relative_height: z_index,
                        wrap,
                        behind_doc,
                        wrap_side,
                        allow_overlap,
                        wrap_top_emu: distances.0,
                        wrap_bottom_emu: distances.1,
                        wrap_start_emu: distances.2,
                        wrap_end_emu: distances.3,
                        flip_h,
                        flip_v,
                        border,
                    })));
                }
                // An anchor with no extent cannot be modeled (extent is mandatory);
                // fall through to the inline image so the picture is not lost.
                reporter.report(
                    "odf.draw.anchor-extent-missing".to_owned(),
                    ModelOutcome::Degraded,
                );
            } else if anchor != "as-char" {
                // A floating anchor type this increment does not map (char/frame):
                // keep the image inline and report the dropped anchor.
                reporter.report(
                    "odf.draw.anchor-type-deferred".to_owned(),
                    ModelOutcome::Degraded,
                );
            }
        }
        return Ok(Some(FrameContent::Image(DrawingDraft {
            crop,
            horizontal_margins: graphic.map(|s| [s.graphic_margin_left, s.graphic_margin_right]
                .map(|m| ((m.unwrap_or_default() + 317) / 635) as i32)).unwrap_or_default(),
            opacity, flip_h, flip_v, border,
            media_type: media_type_from_href(&href),
            part_name: href,
            width_emu,
            height_emu,
            descr,
        })));
    }
    if let Some(body) = text_box {
        if box_dropped {
            reporter.report(
                "odf.draw.text-box-truncated".to_owned(),
                ModelOutcome::Degraded,
            );
        }
        let appearance = graphic_style_name.as_ref()
            .and_then(|name| automatic_styles.get(&(StyleFamily::Graphic, name.clone())))
            .map(BoxAppearance::from_style).unwrap_or_default();
        return Ok(Some(FrameContent::TextBox(TextBoxDraft {
            appearance: Box::new(appearance),
            body,
            width_emu,
            height_emu,
        })));
    }
    reporter.report("odf.draw.image-missing".to_owned(), ModelOutcome::Omitted);
    Ok(None)
}

/// Which annotation child's text the sub-parser is currently accumulating.
#[derive(Clone, Copy, Eq, PartialEq)]
enum CommentCapture {
    Author,
    Date,
    Body,
}

/// Appends only well-formed XML text characters of `value` to `buffer`, stopping
/// at `cap` bytes. Returns whether any character was dropped (invalid or over
/// cap) so the caller can report a degrade.
fn push_bounded_text(buffer: &mut String, value: &str, cap: usize) -> bool {
    let mut dropped = false;
    for ch in value.chars() {
        if !is_xml_text_char(ch) {
            dropped = true;
            continue;
        }
        if buffer
            .len()
            .checked_add(ch.len_utf8())
            .is_none_or(|len| len > cap)
        {
            dropped = true;
            break;
        }
        buffer.push(ch);
    }
    dropped
}

/// Routes one captured text value into the annotation buffer selected by
/// `kind`, charging it against the text-byte limit and bounding it to the
/// buffer's model domain. Returns whether any character was dropped.
#[allow(clippy::too_many_arguments)]
fn append_captured_text(
    kind: CommentCapture,
    value: &str,
    author: &mut String,
    date: &mut String,
    body: &mut String,
    body_cap: usize,
    text_bytes: &mut usize,
    limits: OdfImportLimits,
) -> Result<bool, OdfError> {
    *text_bytes = text_bytes
        .checked_add(value.len())
        .ok_or(OdfError::MalformedContent)?;
    enforce("odf_content_text_bytes", *text_bytes, limits.max_text_bytes)?;
    Ok(match kind {
        CommentCapture::Author => push_bounded_text(author, value, 255),
        CommentCapture::Date => push_bounded_text(date, value, 64),
        CommentCapture::Body => push_bounded_text(body, value, body_cap),
    })
}

/// Sub-parses an `office:annotation` subtree off the main state machine,
/// capturing the comment author (`dc:creator`), date (`dc:date`), and body
/// (`text:p`/`text:h` text, flattened to a single plain-text paragraph). Active
/// content is dropped wholesale. The matching `End` is consumed, so the caller
/// undoes its `Start` depth increment. The `office:annotation-end` range marker
/// is handled separately (dropped), so the comment anchors as a point.
#[allow(clippy::too_many_arguments)]
fn parse_annotation(
    reader: &mut NsReader<&[u8]>,
    annotation: &BytesStart<'_>,
    annotation_depth: usize,
    limits: OdfImportLimits,
    elements: &mut usize,
    attributes: &mut usize,
    attribute_bytes: &mut usize,
    text_bytes: &mut usize,
    cancellation: &CancellationToken,
    reporter: &mut Reporter,
) -> Result<CommentDraft, OdfError> {
    // The annotation's own attributes (`office:name`, an inline `xmlns:dc`) carry
    // no modeled semantics (the range is dropped), but they are charged against
    // the attribute limits like any other element's.
    count_attributes_only(annotation, attributes, attribute_bytes, limits)?;
    let mut author = String::new();
    let mut date = String::new();
    let mut body = String::new();
    let mut capture: Option<CommentCapture> = None;
    let mut capture_depth: Option<usize> = None;
    let mut reported_body_drop = false;
    let mut reported_unsupported = false;
    let mut sub_depth = 0_usize;
    let mut buffer = Vec::new();

    loop {
        check_cancelled(cancellation)?;
        let event = reader
            .read_event_into(&mut buffer)
            .map_err(|_| OdfError::MalformedContent)?;
        match event {
            Event::Eof => return Err(OdfError::MalformedContent),
            Event::DocType(_) => return Err(OdfError::MalformedContent),
            Event::Start(element) => {
                sub_depth = sub_depth.checked_add(1).ok_or(OdfError::MalformedContent)?;
                enforce(
                    "odf_content_xml_depth",
                    annotation_depth
                        .checked_add(sub_depth)
                        .ok_or(OdfError::MalformedContent)?,
                    limits.max_xml_depth,
                )?;
                *elements = checked_increment(*elements)?;
                enforce(
                    "odf_content_xml_elements",
                    *elements,
                    limits.max_xml_elements,
                )?;
                validate_name(&element, limits)?;
                let name = resolved_name(reader, &element);
                count_attributes_only(&element, attributes, attribute_bytes, limits)?;
                if is_active(&name) {
                    // Drop macros / event listeners in the comment body wholesale,
                    // exactly like the body pass, so no active content is captured
                    // into the comment text or re-emitted on export.
                    reporter.report(ACTIVE_CONTENT_FINDING.to_owned(), ModelOutcome::Degraded);
                    skip_active_subtree(
                        reader,
                        limits,
                        annotation_depth
                            .checked_add(sub_depth)
                            .ok_or(OdfError::MalformedContent)?,
                        elements,
                        attributes,
                        attribute_bytes,
                        cancellation,
                    )?;
                    sub_depth = sub_depth.checked_sub(1).ok_or(OdfError::MalformedContent)?;
                    buffer.clear();
                    continue;
                }
                if capture.is_none() {
                    if is_name(&name, NamespaceKind::Dc, b"creator") {
                        capture = Some(CommentCapture::Author);
                        capture_depth = Some(sub_depth);
                    } else if is_name(&name, NamespaceKind::Dc, b"date") {
                        capture = Some(CommentCapture::Date);
                        capture_depth = Some(sub_depth);
                    } else if name.namespace == NamespaceKind::Text
                        && matches!(name.local.as_slice(), b"p" | b"h")
                    {
                        // Separate flattened body paragraphs with a single space so
                        // multi-paragraph comments do not run together.
                        if !body.is_empty()
                            && !push_bounded_text(&mut body, " ", MAX_COMMENT_BODY_BYTES)
                        {
                            reported_body_drop = true;
                        }
                        capture = Some(CommentCapture::Body);
                        capture_depth = Some(sub_depth);
                    } else if !reported_unsupported {
                        // e.g. meta:date-string, an unknown wrapper: its text is not
                        // captured, but note the dropped detail once.
                        reported_unsupported = true;
                        reporter.report(
                            "odf.annotation.unsupported-content".to_owned(),
                            ModelOutcome::Degraded,
                        );
                    }
                }
            }
            Event::Empty(element) => {
                *elements = checked_increment(*elements)?;
                enforce(
                    "odf_content_xml_elements",
                    *elements,
                    limits.max_xml_elements,
                )?;
                validate_name(&element, limits)?;
                let name = resolved_name(reader, &element);
                if is_active(&name) {
                    reporter.report(ACTIVE_CONTENT_FINDING.to_owned(), ModelOutcome::Degraded);
                }
                // Inside a body paragraph, decode the same whitespace elements the
                // exporter emits (`text:s`/`text:tab`/`text:line-break`) back into
                // the flattened body text, or the round-trip would silently drop
                // every space/tab/break on re-import.
                if capture == Some(CommentCapture::Body)
                    && is_name(&name, NamespaceKind::Text, b"s")
                {
                    let mut count = 1_usize;
                    for attribute in element.attributes() {
                        let attribute = attribute.map_err(|_| OdfError::MalformedContent)?;
                        count_attribute(&attribute, attributes, attribute_bytes, limits)?;
                        let (namespace, local) = reader.resolver().resolve_attribute(attribute.key);
                        if namespace_kind(&namespace) == NamespaceKind::Text
                            && local.as_ref() == b"c"
                        {
                            count = decode_attribute(&attribute)?
                                .parse()
                                .map_err(|_| OdfError::MalformedContent)?;
                            if count == 0 {
                                return Err(OdfError::MalformedContent);
                            }
                        }
                    }
                    enforce("odf_content_space_repeat", count, limits.max_space_repeat)?;
                    if push_bounded_text(&mut body, &" ".repeat(count), MAX_COMMENT_BODY_BYTES) {
                        reported_body_drop = true;
                    }
                } else if capture == Some(CommentCapture::Body)
                    && (is_name(&name, NamespaceKind::Text, b"tab")
                        || is_name(&name, NamespaceKind::Text, b"line-break"))
                {
                    count_attributes_only(&element, attributes, attribute_bytes, limits)?;
                    let whitespace = if name.local.as_slice() == b"tab" {
                        "\t"
                    } else {
                        "\n"
                    };
                    if push_bounded_text(&mut body, whitespace, MAX_COMMENT_BODY_BYTES) {
                        reported_body_drop = true;
                    }
                } else {
                    count_attributes_only(&element, attributes, attribute_bytes, limits)?;
                }
            }
            Event::End(_) => {
                if sub_depth == 0 {
                    break;
                }
                if capture_depth == Some(sub_depth) {
                    capture = None;
                    capture_depth = None;
                }
                sub_depth -= 1;
            }
            Event::Text(text) => {
                let Some(kind) = capture else {
                    buffer.clear();
                    continue;
                };
                let decoded = text.decode().map_err(|_| OdfError::MalformedContent)?;
                let value = quick_xml::escape::unescape(&decoded)
                    .map_err(|_| OdfError::MalformedContent)?;
                let dropped = append_captured_text(
                    kind,
                    &value,
                    &mut author,
                    &mut date,
                    &mut body,
                    MAX_COMMENT_BODY_BYTES,
                    text_bytes,
                    limits,
                )?;
                if dropped && matches!(kind, CommentCapture::Body) {
                    reported_body_drop = true;
                }
            }
            // A `<![CDATA[…]]>` block inside a captured child (verbatim text).
            Event::CData(text) => {
                let Some(kind) = capture else {
                    buffer.clear();
                    continue;
                };
                let value = text.decode().map_err(|_| OdfError::MalformedContent)?;
                let dropped = append_captured_text(
                    kind,
                    &value,
                    &mut author,
                    &mut date,
                    &mut body,
                    MAX_COMMENT_BODY_BYTES,
                    text_bytes,
                    limits,
                )?;
                if dropped && matches!(kind, CommentCapture::Body) {
                    reported_body_drop = true;
                }
            }
            // An entity reference (`&amp;`, `&#38;`, …); quick-xml surfaces these
            // separately from `Text`, so without this arm every escaped `&`/`<`/`>`
            // in a comment author/date/body would silently vanish on import.
            Event::GeneralRef(reference) => {
                let Some(kind) = capture else {
                    buffer.clear();
                    continue;
                };
                let value = decode_reference(&reference)?;
                let dropped = append_captured_text(
                    kind,
                    &value,
                    &mut author,
                    &mut date,
                    &mut body,
                    MAX_COMMENT_BODY_BYTES,
                    text_bytes,
                    limits,
                )?;
                if dropped && matches!(kind, CommentCapture::Body) {
                    reported_body_drop = true;
                }
            }
            _ => {}
        }
        buffer.clear();
    }

    if reported_body_drop {
        reporter.report(
            "odf.annotation.body-truncated".to_owned(),
            ModelOutcome::Degraded,
        );
    }
    // The author/date must be non-empty to be modeled (an empty `dc:creator` is
    // no author). Bounds were enforced during capture, so this only filters the
    // empty case.
    Ok(CommentDraft {
        author: (!author.is_empty()).then_some(author),
        date: (!date.is_empty()).then_some(date),
        body,
    })
}

/// Sub-parses a leading `text:tracked-changes` block off the main state machine,
/// returning a map from each `text:changed-region`'s `text:id` to its revision
/// metadata (kind + author/date from `office:change-info`). Deleted content
/// inside a `text:deletion` region is walked (for limits) but not captured. The
/// matching `End` is consumed, so the caller undoes its `Start` depth increment.
#[allow(clippy::too_many_arguments)]
fn parse_tracked_changes(
    reader: &mut NsReader<&[u8]>,
    element: &BytesStart<'_>,
    base_depth: usize,
    limits: OdfImportLimits,
    elements: &mut usize,
    attributes: &mut usize,
    attribute_bytes: &mut usize,
    text_bytes: &mut usize,
    cancellation: &CancellationToken,
    reporter: &mut Reporter,
) -> Result<BTreeMap<String, RevisionMeta>, OdfError> {
    count_attributes_only(element, attributes, attribute_bytes, limits)?;
    let mut regions: BTreeMap<String, RevisionMeta> = BTreeMap::new();
    let mut current_id: Option<String> = None;
    let mut current_kind: Option<RevisionKind> = None;
    let mut author = String::new();
    let mut date = String::new();
    let mut deleted = String::new();
    let mut region_depth: Option<usize> = None;
    let mut capture: Option<CommentCapture> = None;
    let mut capture_depth: Option<usize> = None;
    let mut sub_depth = 0_usize;
    let mut buffer = Vec::new();

    loop {
        check_cancelled(cancellation)?;
        let event = reader
            .read_event_into(&mut buffer)
            .map_err(|_| OdfError::MalformedContent)?;
        match event {
            Event::Eof => return Err(OdfError::MalformedContent),
            Event::DocType(_) => return Err(OdfError::MalformedContent),
            Event::Start(element) => {
                sub_depth = sub_depth.checked_add(1).ok_or(OdfError::MalformedContent)?;
                enforce(
                    "odf_content_xml_depth",
                    base_depth
                        .checked_add(sub_depth)
                        .ok_or(OdfError::MalformedContent)?,
                    limits.max_xml_depth,
                )?;
                *elements = checked_increment(*elements)?;
                enforce(
                    "odf_content_xml_elements",
                    *elements,
                    limits.max_xml_elements,
                )?;
                validate_name(&element, limits)?;
                let name = resolved_name(reader, &element);
                if is_active(&name) {
                    reporter.report(ACTIVE_CONTENT_FINDING.to_owned(), ModelOutcome::Degraded);
                    count_attributes_only(&element, attributes, attribute_bytes, limits)?;
                    skip_active_subtree(
                        reader,
                        limits,
                        base_depth
                            .checked_add(sub_depth)
                            .ok_or(OdfError::MalformedContent)?,
                        elements,
                        attributes,
                        attribute_bytes,
                        cancellation,
                    )?;
                    sub_depth = sub_depth.checked_sub(1).ok_or(OdfError::MalformedContent)?;
                    buffer.clear();
                    continue;
                }
                if region_depth.is_none() && is_name(&name, NamespaceKind::Text, b"changed-region")
                {
                    region_depth = Some(sub_depth);
                    current_id = read_changed_region_id(
                        reader,
                        &element,
                        attributes,
                        attribute_bytes,
                        limits,
                    )?;
                    current_kind = None;
                    author.clear();
                    date.clear();
                    deleted.clear();
                } else if region_depth.is_some() && capture.is_none() {
                    count_attributes_only(&element, attributes, attribute_bytes, limits)?;
                    if is_name(&name, NamespaceKind::Text, b"insertion") {
                        current_kind = Some(RevisionKind::Insertion);
                    } else if is_name(&name, NamespaceKind::Text, b"deletion") {
                        current_kind = Some(RevisionKind::Deletion);
                    } else if is_name(&name, NamespaceKind::Dc, b"creator") {
                        capture = Some(CommentCapture::Author);
                        capture_depth = Some(sub_depth);
                    } else if is_name(&name, NamespaceKind::Dc, b"date") {
                        capture = Some(CommentCapture::Date);
                        capture_depth = Some(sub_depth);
                    } else if current_kind == Some(RevisionKind::Deletion)
                        && name.namespace == NamespaceKind::Text
                        && matches!(name.local.as_slice(), b"p" | b"h")
                    {
                        // A deleted body paragraph (sibling of office:change-info):
                        // capture its text, separating flattened paragraphs with a
                        // line break (re-exported as text:line-break).
                        if !deleted.is_empty() {
                            push_bounded_text(&mut deleted, "\n", limits.max_text_bytes);
                        }
                        capture = Some(CommentCapture::Body);
                        capture_depth = Some(sub_depth);
                    }
                } else {
                    count_attributes_only(&element, attributes, attribute_bytes, limits)?;
                }
            }
            Event::Empty(element) => {
                *elements = checked_increment(*elements)?;
                enforce(
                    "odf_content_xml_elements",
                    *elements,
                    limits.max_xml_elements,
                )?;
                validate_name(&element, limits)?;
                let name = resolved_name(reader, &element);
                if is_active(&name) {
                    reporter.report(ACTIVE_CONTENT_FINDING.to_owned(), ModelOutcome::Degraded);
                }
                // Decode whitespace elements inside a captured deleted paragraph
                // (the exporter emits text:s/tab/line-break), else spaces vanish.
                if capture == Some(CommentCapture::Body) {
                    if is_name(&name, NamespaceKind::Text, b"s") {
                        let mut count = 1_usize;
                        for attribute in element.attributes() {
                            let attribute = attribute.map_err(|_| OdfError::MalformedContent)?;
                            count_attribute(&attribute, attributes, attribute_bytes, limits)?;
                            let (namespace, local) =
                                reader.resolver().resolve_attribute(attribute.key);
                            if namespace_kind(&namespace) == NamespaceKind::Text
                                && local.as_ref() == b"c"
                            {
                                count = decode_attribute(&attribute)?
                                    .parse()
                                    .map_err(|_| OdfError::MalformedContent)?;
                                if count == 0 {
                                    return Err(OdfError::MalformedContent);
                                }
                            }
                        }
                        enforce("odf_content_space_repeat", count, limits.max_space_repeat)?;
                        push_bounded_text(&mut deleted, &" ".repeat(count), limits.max_text_bytes);
                    } else if is_name(&name, NamespaceKind::Text, b"tab")
                        || is_name(&name, NamespaceKind::Text, b"line-break")
                    {
                        count_attributes_only(&element, attributes, attribute_bytes, limits)?;
                        let whitespace = if name.local.as_slice() == b"tab" {
                            "\t"
                        } else {
                            "\n"
                        };
                        push_bounded_text(&mut deleted, whitespace, limits.max_text_bytes);
                    } else {
                        count_attributes_only(&element, attributes, attribute_bytes, limits)?;
                    }
                } else {
                    count_attributes_only(&element, attributes, attribute_bytes, limits)?;
                }
            }
            Event::End(_) => {
                if sub_depth == 0 {
                    break;
                }
                if capture_depth == Some(sub_depth) {
                    capture = None;
                    capture_depth = None;
                }
                if region_depth == Some(sub_depth) {
                    if let (Some(id), Some(kind)) = (current_id.take(), current_kind.take()) {
                        regions.insert(
                            id,
                            RevisionMeta {
                                kind,
                                author: (!author.is_empty()).then(|| author.clone()),
                                date: (!date.is_empty()).then(|| date.clone()),
                                deleted: (!deleted.is_empty()).then(|| deleted.clone()),
                            },
                        );
                    }
                    region_depth = None;
                }
                sub_depth -= 1;
            }
            Event::Text(text) => {
                let Some(kind) = capture else {
                    buffer.clear();
                    continue;
                };
                let decoded = text.decode().map_err(|_| OdfError::MalformedContent)?;
                let value = quick_xml::escape::unescape(&decoded)
                    .map_err(|_| OdfError::MalformedContent)?;
                append_captured_text(
                    kind,
                    &value,
                    &mut author,
                    &mut date,
                    &mut deleted,
                    limits.max_text_bytes,
                    text_bytes,
                    limits,
                )?;
            }
            // Entity / CDATA inside a captured deleted paragraph.
            Event::GeneralRef(reference) if capture == Some(CommentCapture::Body) => {
                let value = decode_reference(&reference)?;
                append_captured_text(
                    CommentCapture::Body,
                    &value,
                    &mut author,
                    &mut date,
                    &mut deleted,
                    limits.max_text_bytes,
                    text_bytes,
                    limits,
                )?;
            }
            Event::CData(text) if capture == Some(CommentCapture::Body) => {
                let value = text.decode().map_err(|_| OdfError::MalformedContent)?;
                append_captured_text(
                    CommentCapture::Body,
                    &value,
                    &mut author,
                    &mut date,
                    &mut deleted,
                    limits.max_text_bytes,
                    text_bytes,
                    limits,
                )?;
            }
            _ => {}
        }
        buffer.clear();
    }
    Ok(regions)
}

/// The correlation-key length ceiling for a `text:changed-region` id / a marker
/// `text:change-id`. Kept well above any real id (LibreOffice writes `ct1`, …)
/// as a DoS guard; the value copied into the model `revision_id` is separately
/// clamped to 64 bytes. Correlation uses the full (unclamped-to-64) id so a
/// long-but-matching pair still pairs up.
const MAX_CHANGE_ID_BYTES: usize = 4096;

/// Reads a `text:changed-region`'s `text:id` (its correlation key). Returns
/// `None` when absent, empty, or beyond the DoS ceiling.
fn read_changed_region_id(
    reader: &NsReader<&[u8]>,
    element: &BytesStart<'_>,
    attributes: &mut usize,
    attribute_bytes: &mut usize,
    limits: OdfImportLimits,
) -> Result<Option<String>, OdfError> {
    let mut id = None;
    for attribute in element.attributes() {
        let attribute = attribute.map_err(|_| OdfError::MalformedContent)?;
        count_attribute(&attribute, attributes, attribute_bytes, limits)?;
        let (namespace, local) = reader.resolver().resolve_attribute(attribute.key);
        if namespace_kind(&namespace) == NamespaceKind::Text && local.as_ref() == b"id" {
            id = Some(decode_attribute(&attribute)?);
        }
    }
    Ok(id.filter(|id| !id.is_empty() && id.len() <= MAX_CHANGE_ID_BYTES))
}

/// Reads a change marker's `text:change-id` (the correlation key into the
/// `text:changed-region` map). All the marker's attributes are counted.
fn read_change_id(
    reader: &NsReader<&[u8]>,
    element: &BytesStart<'_>,
    attributes: &mut usize,
    attribute_bytes: &mut usize,
    limits: OdfImportLimits,
) -> Result<Option<String>, OdfError> {
    let mut id = None;
    for attribute in element.attributes() {
        let attribute = attribute.map_err(|_| OdfError::MalformedContent)?;
        count_attribute(&attribute, attributes, attribute_bytes, limits)?;
        let (namespace, local) = reader.resolver().resolve_attribute(attribute.key);
        if namespace_kind(&namespace) == NamespaceKind::Text && local.as_ref() == b"change-id" {
            id = Some(decode_attribute(&attribute)?);
        }
    }
    Ok(id.filter(|id| !id.is_empty() && id.len() <= MAX_CHANGE_ID_BYTES))
}

/// Reads a `draw:control`'s `draw:control` attribute (the referenced `form:id`).
fn read_draw_control_id(
    reader: &NsReader<&[u8]>,
    element: &BytesStart<'_>,
    attributes: &mut usize,
    attribute_bytes: &mut usize,
    limits: OdfImportLimits,
) -> Result<Option<String>, OdfError> {
    let mut id = None;
    for attribute in element.attributes() {
        let attribute = attribute.map_err(|_| OdfError::MalformedContent)?;
        count_attribute(&attribute, attributes, attribute_bytes, limits)?;
        let (namespace, local) = reader.resolver().resolve_attribute(attribute.key);
        if namespace_kind(&namespace) == NamespaceKind::Draw && local.as_ref() == b"control" {
            id = Some(decode_attribute(&attribute)?);
        }
    }
    Ok(id.filter(|id| !id.is_empty() && id.len() <= MAX_CHANGE_ID_BYTES))
}

/// Sub-parses an `office:forms` block off the main state machine, returning a map
/// from each control's `form:id` to its captured metadata. `form:text` and
/// `form:checkbox` are modeled; other control kinds are ignored. The matching
/// `End` is consumed, so the caller undoes its `Start` depth increment.
#[allow(clippy::too_many_arguments)]
fn parse_forms(
    reader: &mut NsReader<&[u8]>,
    element: &BytesStart<'_>,
    base_depth: usize,
    limits: OdfImportLimits,
    elements: &mut usize,
    attributes: &mut usize,
    attribute_bytes: &mut usize,
    cancellation: &CancellationToken,
    reporter: &mut Reporter,
) -> Result<BTreeMap<String, FormControlDraft>, OdfError> {
    count_attributes_only(element, attributes, attribute_bytes, limits)?;
    let mut controls: BTreeMap<String, FormControlDraft> = BTreeMap::new();
    let mut open_listbox: Option<OpenListbox> = None;
    let mut sub_depth = 0_usize;
    let mut buffer = Vec::new();

    loop {
        check_cancelled(cancellation)?;
        let event = reader
            .read_event_into(&mut buffer)
            .map_err(|_| OdfError::MalformedContent)?;
        // A control may be a Start (with children) or Empty element; capture from
        // both, then drop any subtree of a Start control.
        let (element, is_start) = match &event {
            Event::Eof | Event::DocType(_) => return Err(OdfError::MalformedContent),
            Event::Start(element) => (Some(element), true),
            Event::Empty(element) => (Some(element), false),
            Event::End(_) => {
                if sub_depth == 0 {
                    break;
                }
                if open_listbox
                    .as_ref()
                    .is_some_and(|lb| lb.depth == sub_depth)
                {
                    let lb = open_listbox.take().ok_or(OdfError::MalformedContent)?;
                    controls.entry(lb.id).or_insert(FormControlDraft {
                        name: lb.name,
                        kind: FormControlKind::DropDown {
                            entries: lb.entries,
                        },
                    });
                }
                sub_depth -= 1;
                buffer.clear();
                continue;
            }
            _ => {
                buffer.clear();
                continue;
            }
        };
        let Some(element) = element else {
            buffer.clear();
            continue;
        };
        if is_start {
            sub_depth = sub_depth.checked_add(1).ok_or(OdfError::MalformedContent)?;
            enforce(
                "odf_content_xml_depth",
                base_depth
                    .checked_add(sub_depth)
                    .ok_or(OdfError::MalformedContent)?,
                limits.max_xml_depth,
            )?;
        }
        *elements = checked_increment(*elements)?;
        enforce(
            "odf_content_xml_elements",
            *elements,
            limits.max_xml_elements,
        )?;
        validate_name(element, limits)?;
        let name = resolved_name(reader, element);
        if is_active(&name) {
            reporter.report(ACTIVE_CONTENT_FINDING.to_owned(), ModelOutcome::Degraded);
            count_attributes_only(element, attributes, attribute_bytes, limits)?;
            if is_start {
                skip_active_subtree(
                    reader,
                    limits,
                    base_depth
                        .checked_add(sub_depth)
                        .ok_or(OdfError::MalformedContent)?,
                    elements,
                    attributes,
                    attribute_bytes,
                    cancellation,
                )?;
                sub_depth = sub_depth.checked_sub(1).ok_or(OdfError::MalformedContent)?;
            }
            buffer.clear();
            continue;
        }
        // Inside an open listbox: collect its form:option entry labels.
        if let Some(listbox) = &mut open_listbox {
            if is_name(&name, NamespaceKind::Form, b"option") {
                if let Some(label) =
                    read_form_option_label(reader, element, attributes, attribute_bytes, limits)?
                    && listbox.entries.len() < 512
                {
                    listbox.entries.push(label);
                }
            } else {
                count_attributes_only(element, attributes, attribute_bytes, limits)?;
            }
            buffer.clear();
            continue;
        }
        if is_name(&name, NamespaceKind::Form, b"listbox")
            || is_name(&name, NamespaceKind::Form, b"combobox")
        {
            if let Some((id, form_name)) =
                read_form_id_name(reader, element, attributes, attribute_bytes, limits)?
            {
                if is_start {
                    // Entries accumulate until the matching End.
                    open_listbox = Some(OpenListbox {
                        id,
                        name: form_name,
                        depth: sub_depth,
                        entries: Vec::new(),
                    });
                } else {
                    // A self-closing (entry-less) listbox finalizes immediately.
                    controls.entry(id).or_insert(FormControlDraft {
                        name: form_name,
                        kind: FormControlKind::DropDown {
                            entries: Vec::new(),
                        },
                    });
                }
            }
            buffer.clear();
            continue;
        }
        let control_kind = if is_name(&name, NamespaceKind::Form, b"text") {
            Some(FormControlKind::Text)
        } else if is_name(&name, NamespaceKind::Form, b"checkbox") {
            Some(FormControlKind::CheckBox { checked: None })
        } else {
            None
        };
        if let Some(kind) = control_kind {
            if let Some((id, control)) =
                read_form_control(reader, element, kind, attributes, attribute_bytes, limits)?
            {
                controls.entry(id).or_insert(control);
            }
        } else {
            count_attributes_only(element, attributes, attribute_bytes, limits)?;
            if name.namespace == NamespaceKind::Form
                && !is_name(&name, NamespaceKind::Form, b"form")
            {
                reporter.report(
                    "odf.form.unsupported-control".to_owned(),
                    ModelOutcome::Degraded,
                );
            }
        }
        buffer.clear();
    }
    Ok(controls)
}

/// Reads a form control's `form:id` (correlation key, bounded), `form:name`, and
/// (for a checkbox) its `form:current-state`. Returns `None` when the id is
/// absent/empty/over-long.
fn read_form_control(
    reader: &NsReader<&[u8]>,
    element: &BytesStart<'_>,
    kind: FormControlKind,
    attributes: &mut usize,
    attribute_bytes: &mut usize,
    limits: OdfImportLimits,
) -> Result<Option<(String, FormControlDraft)>, OdfError> {
    let mut id = None;
    let mut name = None;
    let mut checked = None;
    for attribute in element.attributes() {
        let attribute = attribute.map_err(|_| OdfError::MalformedContent)?;
        count_attribute(&attribute, attributes, attribute_bytes, limits)?;
        let (namespace, local) = reader.resolver().resolve_attribute(attribute.key);
        if namespace_kind(&namespace) == NamespaceKind::Form {
            match local.as_ref() {
                b"id" => id = Some(decode_attribute(&attribute)?),
                b"name" => name = Some(decode_attribute(&attribute)?),
                b"current-state" => {
                    checked = match decode_attribute(&attribute)?.trim() {
                        "checked" => Some(true),
                        "unchecked" => Some(false),
                        _ => None,
                    }
                }
                _ => {}
            }
        }
    }
    let id = id.filter(|id| !id.is_empty() && id.len() <= MAX_CHANGE_ID_BYTES);
    // The name is bounded to the model's form-string domain; over-long -> dropped.
    let name = name.filter(|name| name.len() <= 255 && name.chars().all(is_xml_text_char));
    let kind = match kind {
        FormControlKind::CheckBox { .. } => FormControlKind::CheckBox { checked },
        other => other,
    };
    Ok(id.map(|id| (id, FormControlDraft { name, kind })))
}

/// Reads a control's `form:id` (bounded) and `form:name` (bounded), for a
/// container control (listbox) whose kind is determined separately.
fn read_form_id_name(
    reader: &NsReader<&[u8]>,
    element: &BytesStart<'_>,
    attributes: &mut usize,
    attribute_bytes: &mut usize,
    limits: OdfImportLimits,
) -> Result<Option<(String, Option<String>)>, OdfError> {
    let mut id = None;
    let mut name = None;
    for attribute in element.attributes() {
        let attribute = attribute.map_err(|_| OdfError::MalformedContent)?;
        count_attribute(&attribute, attributes, attribute_bytes, limits)?;
        let (namespace, local) = reader.resolver().resolve_attribute(attribute.key);
        if namespace_kind(&namespace) == NamespaceKind::Form {
            match local.as_ref() {
                b"id" => id = Some(decode_attribute(&attribute)?),
                b"name" => name = Some(decode_attribute(&attribute)?),
                _ => {}
            }
        }
    }
    let id = id.filter(|id| !id.is_empty() && id.len() <= MAX_CHANGE_ID_BYTES);
    let name = name.filter(|name| name.len() <= 255 && name.chars().all(is_xml_text_char));
    Ok(id.map(|id| (id, name)))
}

/// Reads a `form:option`'s `form:label` (the entry text), bounded to the model's
/// form-string domain. Returns `None` when absent or out of domain.
fn read_form_option_label(
    reader: &NsReader<&[u8]>,
    element: &BytesStart<'_>,
    attributes: &mut usize,
    attribute_bytes: &mut usize,
    limits: OdfImportLimits,
) -> Result<Option<String>, OdfError> {
    let mut label = None;
    for attribute in element.attributes() {
        let attribute = attribute.map_err(|_| OdfError::MalformedContent)?;
        count_attribute(&attribute, attributes, attribute_bytes, limits)?;
        let (namespace, local) = reader.resolver().resolve_attribute(attribute.key);
        if namespace_kind(&namespace) == NamespaceKind::Form && local.as_ref() == b"label" {
            label = Some(decode_attribute(&attribute)?);
        }
    }
    Ok(label.filter(|label| label.len() <= 255 && label.chars().all(is_xml_text_char)))
}

fn read_href(
    reader: &NsReader<&[u8]>,
    element: &BytesStart<'_>,
    attributes: &mut usize,
    attribute_bytes: &mut usize,
    limits: OdfImportLimits,
) -> Result<Option<String>, OdfError> {
    let mut href = None;
    for attribute in element.attributes() {
        let attribute = attribute.map_err(|_| OdfError::MalformedContent)?;
        count_attribute(&attribute, attributes, attribute_bytes, limits)?;
        let (namespace, local) = reader.resolver().resolve_attribute(attribute.key);
        if namespace_kind(&namespace) == NamespaceKind::Xlink && local.as_ref() == b"href" {
            href = Some(decode_attribute(&attribute)?);
        }
    }
    Ok(href)
}

fn is_svg_title_or_desc(name: &ResolvedName) -> bool {
    name.namespace == NamespaceKind::Svg && matches!(name.local.as_slice(), b"title" | b"desc")
}

/// Whether an `xlink:href` is a safe internal package image part: a relative
/// ZIP path with no URI scheme, drive letter, absolute/UNC prefix, backslash,
/// parent-directory traversal, in-document fragment, or control character. Any
/// `:` is rejected, which blocks every scheme (`http:`, `file:`, `data:`,
/// `javascript:`) and Windows drive letters at once — legitimate ODF part names
/// (e.g. `Pictures/foo.png`) never contain one.
fn is_safe_media_href(href: &str) -> bool {
    // 255 bytes is the model's relationship_id ceiling (part_name allows more);
    // both derive from the href, so bound to the tighter one and degrade an
    // over-long href rather than aborting the whole import on validation.
    !href.is_empty()
        && href.len() <= 255
        && !href.contains(':')
        && !href.contains('\\')
        && !href.starts_with('/')
        && !href.starts_with('#')
        && href != ".."
        && !href.starts_with("../")
        && !href.contains("/../")
        && !href.ends_with("/..")
        && !href.chars().any(|character| character.is_control())
}

/// Infers the media (content) type from a package part-name extension.
fn media_type_from_href(href: &str) -> String {
    let extension = href
        .rsplit('.')
        .next()
        .filter(|extension| !extension.contains('/'))
        .unwrap_or("")
        .to_ascii_lowercase();
    match extension.as_str() {
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "bmp" => "image/bmp",
        "tif" | "tiff" => "image/tiff",
        "svg" => "image/svg+xml",
        "webp" => "image/webp",
        _ => "application/octet-stream",
    }
    .to_owned()
}

/// Parses an ODF physical length (`svg:width`/`svg:height`) into EMU within the
/// model domain, returning `None` for unsupported units or out-of-range values.
fn frame_translation(value: &str) -> Option<(i64, i64)> {
    let args = value.trim().strip_prefix("translate")?.trim().strip_prefix('(')?.strip_suffix(')')?;
    let parse = |v: &str| if v == "0" { Some(0) } else { parse_offset_emu(v) };
    if let Some((x, y)) = args.split_once(',') {
        return Some((parse(x.trim())?, parse(y.trim())?));
    }
    let mut args = args.split_whitespace();
    let x = parse(args.next()?)?;
    let y = parse(args.next().unwrap_or("0"))?;
    args.next().is_none().then_some((x, y))
}

fn parse_offset_emu(value: &str) -> Option<i64> {
    match value.trim().strip_prefix('-') {
        Some(length) => parse_emu(length).map(|n| -n),
        None => parse_emu(value),
    }
}

fn parse_emu(value: &str) -> Option<i64> {
    let value = value.trim();
    let split = value
        .find(|character: char| character.is_ascii_alphabetic())
        .unwrap_or(value.len());
    let (number, unit) = value.split_at(split);
    let number = number.trim().parse::<f64>().ok()?;
    if !number.is_finite() || number < 0.0 {
        return None;
    }
    let emu = match unit.trim() {
        "cm" => number * 360_000.0,
        "mm" => number * 36_000.0,
        "in" => number * 914_400.0,
        "pt" => number * 12_700.0,
        "pc" => number * 152_400.0,
        _ => return None,
    };
    if !(0.0..=(MAX_EMU as f64)).contains(&emu) {
        return None;
    }
    Some(emu.round() as i64)
}

const MAX_TABLE_COLUMNS: usize = 16_384;

/// The model's `GridColumn::width_twips` domain upper bound (twips); an imported
/// width beyond this is dropped with a finding rather than failing validation.
const MAX_COLUMN_WIDTH_TWIPS: i32 = 31_680;

#[allow(clippy::too_many_arguments)]
fn process_table_start(
    reader: &NsReader<&[u8]>,
    element: &BytesStart<'_>,
    name: &ResolvedName,
    depth: usize,
    limits: OdfImportLimits,
    attributes: &mut usize,
    attribute_bytes: &mut usize,
    open_tables: &mut Vec<OpenTable>,
    table_count: &mut usize,
    leaf_depth: &mut Option<usize>,
    automatic_styles: &AutomaticStyles,
    reporter: &mut Reporter,
) -> Result<(), OdfError> {
    match name.local.as_slice() {
        b"table" => start_table(
            reader,
            element,
            depth,
            limits,
            attributes,
            attribute_bytes,
            open_tables,
            table_count,
            automatic_styles,
            reporter,
        ),
        b"table-header-rows" | b"table-rows" => start_table_row_container(
            reader,
            element,
            name.local.as_slice() == b"table-header-rows",
            depth,
            limits,
            attributes,
            attribute_bytes,
            open_tables,
            reporter,
        ),
        b"table-column" => {
            add_table_columns(
                reader,
                element,
                depth,
                limits,
                attributes,
                attribute_bytes,
                open_tables,
                automatic_styles,
                reporter,
            )?;
            *leaf_depth = Some(depth);
            Ok(())
        }
        b"table-row" => start_table_row(
            reader,
            element,
            depth,
            limits,
            attributes,
            attribute_bytes,
            open_tables,
            automatic_styles,
            reporter,
        ),
        b"table-cell" => start_table_cell(
            reader,
            element,
            depth,
            limits,
            attributes,
            attribute_bytes,
            open_tables,
            automatic_styles,
            reporter,
        ),
        b"covered-table-cell" => {
            add_covered_table_cells(
                reader,
                element,
                depth,
                limits,
                attributes,
                attribute_bytes,
                open_tables,
                reporter,
            )?;
            *leaf_depth = Some(depth);
            Ok(())
        }
        _ => Err(OdfError::MalformedContent),
    }
}

#[allow(clippy::too_many_arguments)]
fn process_table_empty(
    reader: &NsReader<&[u8]>,
    element: &BytesStart<'_>,
    name: &ResolvedName,
    depth: usize,
    limits: OdfImportLimits,
    attributes: &mut usize,
    attribute_bytes: &mut usize,
    open_tables: &mut [OpenTable],
    table_row_count: &mut usize,
    table_cell_count: &mut usize,
    automatic_styles: &AutomaticStyles,
    reporter: &mut Reporter,
) -> Result<(), OdfError> {
    match name.local.as_slice() {
        b"table-column" => add_table_columns(
            reader,
            element,
            depth,
            limits,
            attributes,
            attribute_bytes,
            open_tables,
            automatic_styles,
            reporter,
        ),
        b"covered-table-cell" => add_covered_table_cells(
            reader,
            element,
            depth,
            limits,
            attributes,
            attribute_bytes,
            open_tables,
            reporter,
        ),
        b"table-cell" => {
            start_table_cell(
                reader,
                element,
                depth,
                limits,
                attributes,
                attribute_bytes,
                open_tables,
                automatic_styles,
                reporter,
            )?;
            finish_table_cell(open_tables, limits)
        }
        b"table-header-rows" | b"table-rows" => {
            start_table_row_container(
                reader,
                element,
                name.local.as_slice() == b"table-header-rows",
                depth,
                limits,
                attributes,
                attribute_bytes,
                open_tables,
                reporter,
            )?;
            let table = open_tables.last_mut().ok_or(OdfError::MalformedContent)?;
            table.row_container_depth = None;
            table.row_container_header = false;
            Ok(())
        }
        b"table-row" => {
            start_table_row(
                reader,
                element,
                depth,
                limits,
                attributes,
                attribute_bytes,
                open_tables,
                automatic_styles,
                reporter,
            )?;
            finish_table_row(open_tables, limits, table_row_count, table_cell_count)
        }
        // Empty tables cannot satisfy the normalized model's non-empty invariant.
        b"table" => Err(OdfError::MalformedContent),
        _ => Err(OdfError::MalformedContent),
    }
}

#[allow(clippy::too_many_arguments)]
fn start_table(
    reader: &NsReader<&[u8]>,
    element: &BytesStart<'_>,
    depth: usize,
    limits: OdfImportLimits,
    attributes: &mut usize,
    attribute_bytes: &mut usize,
    open_tables: &mut Vec<OpenTable>,
    table_count: &mut usize,
    automatic_styles: &AutomaticStyles,
    reporter: &mut Reporter,
) -> Result<(), OdfError> {
    if let Some(parent) = open_tables.last()
        && parent
            .current_row
            .as_ref()
            .and_then(|row| row.current_cell.as_ref())
            .is_none()
    {
        return Err(OdfError::MalformedContent);
    }
    *table_count = checked_increment(*table_count)?;
    enforce("odf_content_tables", *table_count, limits.max_tables)?;
    let nesting = open_tables
        .len()
        .checked_add(1)
        .ok_or(OdfError::MalformedContent)?;
    enforce("odf_content_table_depth", nesting, limits.max_table_depth)?;
    // Count/report every attribute, resolving table:style-name to the table
    // style's alignment/width rather than reporting it.
    let mut name = None;
    let mut indent_twips = None;
    let mut alignment = None;
    let mut width = None;
    for attribute in element.attributes() {
        let attribute = attribute.map_err(|_| OdfError::MalformedContent)?;
        count_attribute(&attribute, attributes, attribute_bytes, limits)?;
        let (namespace, local) = reader.resolver().resolve_attribute(attribute.key);
        if namespace_kind(&namespace) == NamespaceKind::Table && local.as_ref() == b"style-name" {
            let style_name = decode_attribute(&attribute)?;
            match automatic_styles.get(&(StyleFamily::Table, style_name)) {
                Some(style) => {
                    alignment = style.table_alignment;
                    indent_twips = style.table_indent_twips;
                    width = style.table_width;
                }
                None => {
                    reporter.report("odf.style.unresolved".to_owned(), ModelOutcome::Degraded);
                }
            }
        } else if namespace_kind(&namespace) == NamespaceKind::Table && local.as_ref() == b"name" {
            let value = decode_attribute(&attribute)?;
            if !value.trim().is_empty() && value.len() <= 255 {
                name = Some(value);
            } else {
                reporter.report(attribute_feature(reader, &attribute), ModelOutcome::Degraded);
            }
        } else if !is_namespace_declaration(&attribute) {
            reporter.report(
                attribute_feature(reader, &attribute),
                ModelOutcome::Degraded,
            );
        }
    }
    open_tables.push(OpenTable {
        depth,
        name,
        columns: 0,
        alignment,
        indent_twips,
        width,
        column_widths: Vec::new(),
        rows: Vec::new(),
        row_container_depth: None,
        row_container_header: false,
        current_row: None,
    });
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn start_table_row_container(
    reader: &NsReader<&[u8]>,
    element: &BytesStart<'_>,
    header: bool,
    depth: usize,
    limits: OdfImportLimits,
    attributes: &mut usize,
    attribute_bytes: &mut usize,
    open_tables: &mut [OpenTable],
    reporter: &mut Reporter,
) -> Result<(), OdfError> {
    let table = open_tables.last_mut().ok_or(OdfError::MalformedContent)?;
    if table.current_row.is_some()
        || table.row_container_depth.is_some()
        || depth != table.depth + 1
    {
        return Err(OdfError::MalformedContent);
    }
    count_and_report_attributes(
        reader,
        element,
        attributes,
        attribute_bytes,
        limits,
        reporter,
    )?;
    table.row_container_depth = Some(depth);
    table.row_container_header = header;
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn add_table_columns(
    reader: &NsReader<&[u8]>,
    element: &BytesStart<'_>,
    depth: usize,
    limits: OdfImportLimits,
    attributes: &mut usize,
    attribute_bytes: &mut usize,
    open_tables: &mut [OpenTable],
    automatic_styles: &AutomaticStyles,
    reporter: &mut Reporter,
) -> Result<(), OdfError> {
    let table = open_tables.last_mut().ok_or(OdfError::MalformedContent)?;
    if table.current_row.is_some()
        || table.row_container_depth.is_some()
        || depth != table.depth + 1
    {
        return Err(OdfError::MalformedContent);
    }
    let repeat = read_table_repeat(
        reader,
        element,
        b"number-columns-repeated",
        &[b"style-name"],
        limits,
        attributes,
        attribute_bytes,
        reporter,
    )?;
    // Resolve this column group's style to a width (if any). `read_table_repeat`
    // already counted (and recognized without reporting) the style-name attribute,
    // so this pass only reads its value — it must not count it again.
    let mut width = None;
    for attribute in element.attributes() {
        let attribute = attribute.map_err(|_| OdfError::MalformedContent)?;
        let (namespace, local) = reader.resolver().resolve_attribute(attribute.key);
        if namespace_kind(&namespace) == NamespaceKind::Table && local.as_ref() == b"style-name" {
            let style_name = decode_attribute(&attribute)?;
            match automatic_styles.get(&(StyleFamily::TableColumn, style_name)) {
                Some(style) => width = style.column_width_twips,
                None => {
                    reporter.report("odf.style.unresolved".to_owned(), ModelOutcome::Degraded);
                }
            }
        }
    }
    let observed = table
        .columns
        .checked_add(repeat)
        .ok_or(OdfError::MalformedContent)?;
    enforce("odf_content_table_columns", observed, MAX_TABLE_COLUMNS)?;
    table.columns = observed;
    table
        .column_widths
        .extend(std::iter::repeat_n(width, repeat));
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn start_table_row(
    reader: &NsReader<&[u8]>,
    element: &BytesStart<'_>,
    depth: usize,
    limits: OdfImportLimits,
    attributes: &mut usize,
    attribute_bytes: &mut usize,
    open_tables: &mut [OpenTable],
    automatic_styles: &AutomaticStyles,
    reporter: &mut Reporter,
) -> Result<(), OdfError> {
    let table = open_tables.last_mut().ok_or(OdfError::MalformedContent)?;
    let expected_depth = table.row_container_depth.unwrap_or(table.depth) + 1;
    if table.current_row.is_some() || depth != expected_depth {
        return Err(OdfError::MalformedContent);
    }
    let repeat = read_table_repeat(
        reader,
        element,
        b"number-rows-repeated",
        &[b"style-name"],
        limits,
        attributes,
        attribute_bytes,
        reporter,
    )?;
    // Resolve the row style's height (style-name already counted, not reported,
    // by read_table_repeat).
    let mut height = RowHeight::default();
    for attribute in element.attributes() {
        let attribute = attribute.map_err(|_| OdfError::MalformedContent)?;
        let (namespace, local) = reader.resolver().resolve_attribute(attribute.key);
        if namespace_kind(&namespace) == NamespaceKind::Table && local.as_ref() == b"style-name" {
            let style_name = decode_attribute(&attribute)?;
            match automatic_styles.get(&(StyleFamily::TableRow, style_name)) {
                Some(style) => height = style.row_height,
                None => {
                    reporter.report("odf.style.unresolved".to_owned(), ModelOutcome::Degraded);
                }
            }
        }
    }
    table.current_row = Some(OpenTableRow {
        depth,
        repeat,
        header: table.row_container_header,
        height,
        slots: Vec::new(),
        current_cell: None,
    });
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn start_table_cell(
    reader: &NsReader<&[u8]>,
    element: &BytesStart<'_>,
    depth: usize,
    limits: OdfImportLimits,
    attributes: &mut usize,
    attribute_bytes: &mut usize,
    open_tables: &mut [OpenTable],
    automatic_styles: &AutomaticStyles,
    reporter: &mut Reporter,
) -> Result<(), OdfError> {
    let row = open_tables
        .last_mut()
        .and_then(|table| table.current_row.as_mut())
        .ok_or(OdfError::MalformedContent)?;
    if row.current_cell.is_some() || depth != row.depth + 1 {
        return Err(OdfError::MalformedContent);
    }
    let mut repeat = None;
    let mut cell_style = None;
    let mut column_span = None;
    let mut row_span = None;
    let mut shading_fill = None;
    let mut vertical_alignment = None;
    let mut borders = TableBorders::default();
    let mut margins = CellMargins::default();
    for attribute in element.attributes() {
        let attribute = attribute.map_err(|_| OdfError::MalformedContent)?;
        count_attribute(&attribute, attributes, attribute_bytes, limits)?;
        let (namespace, local) = reader.resolver().resolve_attribute(attribute.key);
        if namespace_kind(&namespace) == NamespaceKind::Office && local.as_ref() == b"value-type"
            && decode_attribute(&attribute)? == "string" {
            // String cells derive their value from the paragraphs imported below.
            continue;
        }
        if namespace_kind(&namespace) == NamespaceKind::Table {
            if local.as_ref() == b"style-name" {
                let style_name = decode_attribute(&attribute)?;
                cell_style = Some(style_name.clone());
                match automatic_styles.get(&(StyleFamily::TableCell, style_name)) {
                    Some(style) => {
                        shading_fill = style.cell_shading_fill;
                        vertical_alignment = style.cell_vertical_alignment;
                        borders = style.cell_borders.clone();
                        margins = style.cell_margins;
                    }
                    None => {
                        reporter.report("odf.style.unresolved".to_owned(), ModelOutcome::Degraded);
                    }
                }
                continue;
            }
            let target = match local.as_ref() {
                b"number-columns-repeated" => &mut repeat,
                b"number-columns-spanned" => &mut column_span,
                b"number-rows-spanned" => &mut row_span,
                _ => {
                    reporter.report(
                        attribute_feature(reader, &attribute),
                        ModelOutcome::Degraded,
                    );
                    continue;
                }
            };
            if target.is_some() {
                return Err(OdfError::MalformedContent);
            }
            *target = Some(parse_positive_usize(&decode_attribute(&attribute)?)?);
        } else if !is_namespace_declaration(&attribute) {
            reporter.report(
                attribute_feature(reader, &attribute),
                ModelOutcome::Degraded,
            );
        }
    }
    let repeat = repeat.unwrap_or(1);
    let column_span = column_span.unwrap_or(1);
    let row_span = row_span.unwrap_or(1);
    enforce("odf_content_table_columns", column_span, MAX_TABLE_COLUMNS)?;
    let column_span = u32::try_from(column_span).map_err(|_| OdfError::MalformedContent)?;
    let row_span = u32::try_from(row_span).map_err(|_| OdfError::MalformedContent)?;
    row.current_cell = Some(OpenTableCell {
        depth,
        repeat,
        style_name: cell_style,
        column_span,
        row_span,
        shading_fill,
        vertical_alignment,
        borders,
        margins,
        blocks: Vec::new(),
    });
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn add_covered_table_cells(
    reader: &NsReader<&[u8]>,
    element: &BytesStart<'_>,
    depth: usize,
    limits: OdfImportLimits,
    attributes: &mut usize,
    attribute_bytes: &mut usize,
    open_tables: &mut [OpenTable],
    reporter: &mut Reporter,
) -> Result<(), OdfError> {
    let row = open_tables
        .last_mut()
        .and_then(|table| table.current_row.as_mut())
        .ok_or(OdfError::MalformedContent)?;
    if row.current_cell.is_some() || depth != row.depth + 1 {
        return Err(OdfError::MalformedContent);
    }
    let repeat = read_table_repeat(
        reader,
        element,
        b"number-columns-repeated",
        &[b"style-name"],
        limits,
        attributes,
        attribute_bytes,
        reporter,
    )?;
    let mut style = None;
    for attr in element.attributes().flatten() {
        let (ns, local) = reader.resolver().resolve_attribute(attr.key);
        if namespace_kind(&ns) == NamespaceKind::Table && local.as_ref() == b"style-name" {
            let name = decode_attribute(&attr)?;
            if name.len() > 255 || name.is_empty() {
                reporter.report(attribute_feature(reader, &attr), ModelOutcome::Degraded);
            } else {
                style = Some(name);
            }
        }
    }
    let observed = row
        .slots
        .len()
        .checked_add(repeat)
        .ok_or(OdfError::MalformedContent)?;
    enforce("odf_content_table_columns", observed, MAX_TABLE_COLUMNS)?;
    enforce("odf_content_table_cells", observed, limits.max_table_cells)?;
    row.slots
        .extend(std::iter::repeat_n(TableSlotDraft::Covered(style), repeat));
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn read_table_repeat(
    reader: &NsReader<&[u8]>,
    element: &BytesStart<'_>,
    expected_local: &[u8],
    recognized: &[&[u8]],
    limits: OdfImportLimits,
    attributes: &mut usize,
    attribute_bytes: &mut usize,
    reporter: &mut Reporter,
) -> Result<usize, OdfError> {
    let mut repeat = None;
    for attribute in element.attributes() {
        let attribute = attribute.map_err(|_| OdfError::MalformedContent)?;
        count_attribute(&attribute, attributes, attribute_bytes, limits)?;
        let (namespace, local) = reader.resolver().resolve_attribute(attribute.key);
        if namespace_kind(&namespace) == NamespaceKind::Table && local.as_ref() == expected_local {
            if repeat.is_some() {
                return Err(OdfError::MalformedContent);
            }
            repeat = Some(parse_positive_usize(&decode_attribute(&attribute)?)?);
        } else if namespace_kind(&namespace) == NamespaceKind::Table
            && recognized.contains(&local.as_ref())
        {
            // Counted here (once) but consumed and reported by the caller.
        } else if !is_namespace_declaration(&attribute) {
            reporter.report(
                attribute_feature(reader, &attribute),
                ModelOutcome::Degraded,
            );
        }
    }
    Ok(repeat.unwrap_or(1))
}

fn parse_positive_usize(raw: &str) -> Result<usize, OdfError> {
    let value = raw
        .parse::<usize>()
        .map_err(|_| OdfError::MalformedContent)?;
    if value == 0 {
        return Err(OdfError::MalformedContent);
    }
    Ok(value)
}

fn finish_table_cell(
    open_tables: &mut [OpenTable],
    limits: OdfImportLimits,
) -> Result<(), OdfError> {
    let row = open_tables
        .last_mut()
        .and_then(|table| table.current_row.as_mut())
        .ok_or(OdfError::MalformedContent)?;
    let cell = row.current_cell.take().ok_or(OdfError::MalformedContent)?;
    let observed = row
        .slots
        .len()
        .checked_add(cell.repeat)
        .ok_or(OdfError::MalformedContent)?;
    enforce("odf_content_table_columns", observed, MAX_TABLE_COLUMNS)?;
    enforce("odf_content_table_cells", observed, limits.max_table_cells)?;
    let draft = TableCellDraft {
        style_name: cell.style_name,
        column_span: cell.column_span,
        row_span: cell.row_span,
        shading_fill: cell.shading_fill,
        vertical_alignment: cell.vertical_alignment,
        borders: cell.borders,
        margins: cell.margins,
        blocks: cell.blocks,
    };
    row.slots.extend(std::iter::repeat_n(
        TableSlotDraft::Cell(draft),
        cell.repeat,
    ));
    Ok(())
}

fn finish_table_row(
    open_tables: &mut [OpenTable],
    limits: OdfImportLimits,
    table_row_count: &mut usize,
    table_cell_count: &mut usize,
) -> Result<(), OdfError> {
    let table = open_tables.last_mut().ok_or(OdfError::MalformedContent)?;
    let row = table.current_row.take().ok_or(OdfError::MalformedContent)?;
    if row.current_cell.is_some() || row.slots.is_empty() {
        return Err(OdfError::MalformedContent);
    }
    let rows_observed = table_row_count
        .checked_add(row.repeat)
        .ok_or(OdfError::MalformedContent)?;
    enforce(
        "odf_content_table_rows",
        rows_observed,
        limits.max_table_rows,
    )?;
    let added_cells = row
        .slots
        .len()
        .checked_mul(row.repeat)
        .ok_or(OdfError::MalformedContent)?;
    let cells_observed = table_cell_count
        .checked_add(added_cells)
        .ok_or(OdfError::MalformedContent)?;
    enforce(
        "odf_content_table_cells",
        cells_observed,
        limits.max_table_cells,
    )?;
    *table_row_count = rows_observed;
    *table_cell_count = cells_observed;
    let draft = TableRowDraft {
        header: row.header,
        height: row.height,
        slots: row.slots,
    };
    table.rows.extend(std::iter::repeat_n(draft, row.repeat));
    Ok(())
}

fn finish_table(
    open_tables: &mut Vec<OpenTable>,
    blocks: &mut Vec<BlockDraft>,
    open_note: &mut Option<OpenNote>,
    reporter: &mut Reporter,
) -> Result<(), OdfError> {
    let table = open_tables.pop().ok_or(OdfError::MalformedContent)?;
    if table.current_row.is_some() || table.row_container_depth.is_some() || table.rows.is_empty() {
        return Err(OdfError::MalformedContent);
    }
    let columns = table
        .rows
        .iter()
        .map(|row| row.slots.len())
        .max()
        .unwrap_or(0)
        .max(table.columns);
    enforce("odf_content_table_columns", columns, MAX_TABLE_COLUMNS)?;
    let draft = TableDraft {
        columns,
        name: table.name,
        column_widths: table.column_widths,
        alignment: table.alignment,
        indent_twips: table.indent_twips,
        width: table.width,
        rows: table.rows,
    };
    validate_table_topology(&draft, reporter)?;
    push_block_draft(blocks, open_tables, open_note, BlockDraft::Table(draft))
}

fn validate_table_topology(table: &TableDraft, reporter: &mut Reporter) -> Result<(), OdfError> {
    let mut occupied = BTreeMap::<(usize, usize), (usize, usize)>::new();
    for (row_index, row) in table.rows.iter().enumerate() {
        for (column_index, slot) in row.slots.iter().enumerate() {
            let TableSlotDraft::Cell(cell) = slot else {
                continue;
            };
            if occupied.contains_key(&(row_index, column_index)) {
                return Err(OdfError::MalformedContent);
            }
            let row_end = row_index
                .checked_add(cell.row_span as usize)
                .ok_or(OdfError::MalformedContent)?;
            let column_end = column_index
                .checked_add(cell.column_span as usize)
                .ok_or(OdfError::MalformedContent)?;
            if row_end > table.rows.len() || column_end > table.columns {
                return Err(OdfError::MalformedContent);
            }
            for covered_row in row_index..row_end {
                let target_row = table
                    .rows
                    .get(covered_row)
                    .ok_or(OdfError::MalformedContent)?;
                if column_end > target_row.slots.len() {
                    return Err(OdfError::MalformedContent);
                }
                for covered_column in column_index..column_end {
                    let coordinate = (covered_row, covered_column);
                    if occupied
                        .insert(coordinate, (row_index, column_index))
                        .is_some()
                    {
                        return Err(OdfError::MalformedContent);
                    }
                    if let Some(TableSlotDraft::Covered(Some(name))) = target_row.slots.get(covered_column)
                        && cell.style_name.as_ref() != Some(name)
                    {
                        reporter.report("odf.attribute.table.style-name".into(), ModelOutcome::Degraded);
                    }
                    if coordinate != (row_index, column_index)
                        && !matches!(
                            target_row.slots.get(covered_column),
                            Some(TableSlotDraft::Covered(_))
                        )
                    {
                        return Err(OdfError::MalformedContent);
                    }
                }
            }
        }
    }
    for (row_index, row) in table.rows.iter().enumerate() {
        for (column_index, slot) in row.slots.iter().enumerate() {
            if matches!(slot, TableSlotDraft::Covered(_))
                && !occupied.contains_key(&(row_index, column_index))
            {
                return Err(OdfError::MalformedContent);
            }
        }
    }
    Ok(())
}

fn push_block_draft(
    blocks: &mut Vec<BlockDraft>,
    open_tables: &mut [OpenTable],
    open_note: &mut Option<OpenNote>,
    block: BlockDraft,
) -> Result<(), OdfError> {
    if open_note
        .as_ref()
        .is_some_and(|note| open_tables.len() <= note.table_stack_len)
    {
        open_note
            .as_mut()
            .ok_or(OdfError::MalformedContent)?
            .blocks
            .push(block);
    } else if let Some(table) = open_tables.last_mut() {
        let cell = table
            .current_row
            .as_mut()
            .and_then(|row| row.current_cell.as_mut())
            .ok_or(OdfError::MalformedContent)?;
        cell.blocks.push(block);
    } else {
        blocks.push(block);
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn start_note(
    reader: &NsReader<&[u8]>,
    element: &BytesStart<'_>,
    depth: usize,
    limits: OdfImportLimits,
    attributes: &mut usize,
    attribute_bytes: &mut usize,
    current: &mut Option<ParagraphDraft>,
    active_link: &mut Option<LinkDraft>,
    active_run_properties: &mut RunProperties,
    open_spans: &mut Vec<OpenSpan>,
    open_lists: &mut Vec<OpenList>,
    open_list_items: &mut Vec<OpenListItem>,
    open_bookmarks: &mut BTreeMap<String, usize>,
    open_tables: &[OpenTable],
    notes: &[NoteDraft],
    note_source_ids: &mut BTreeSet<String>,
    open_note: &mut Option<OpenNote>,
    reporter: &mut Reporter,
) -> Result<(), OdfError> {
    if open_note.is_some() {
        return Err(OdfError::MalformedContent);
    }
    enforce(
        "odf_content_notes",
        notes
            .len()
            .checked_add(1)
            .ok_or(OdfError::MalformedContent)?,
        limits.max_notes,
    )?;
    let mut source_id = None;
    let mut kind = None;
    for attribute in element.attributes() {
        let attribute = attribute.map_err(|_| OdfError::MalformedContent)?;
        count_attribute(&attribute, attributes, attribute_bytes, limits)?;
        let (namespace, local) = reader.resolver().resolve_attribute(attribute.key);
        if namespace_kind(&namespace) == NamespaceKind::Text && local.as_ref() == b"id" {
            if source_id.is_some() {
                return Err(OdfError::MalformedContent);
            }
            source_id = Some(decode_attribute(&attribute)?);
        } else if namespace_kind(&namespace) == NamespaceKind::Text
            && local.as_ref() == b"note-class"
        {
            if kind.is_some() {
                return Err(OdfError::MalformedContent);
            }
            kind = Some(match decode_attribute(&attribute)?.as_str() {
                "footnote" => NoteKind::Footnote,
                "endnote" => NoteKind::Endnote,
                _ => return Err(OdfError::MalformedContent),
            });
        } else if !is_namespace_declaration(&attribute) {
            reporter.report(
                attribute_feature(reader, &attribute),
                ModelOutcome::Degraded,
            );
        }
    }
    let source_id = source_id.ok_or(OdfError::MalformedContent)?;
    if source_id.is_empty() || source_id.len() > 255 || !note_source_ids.insert(source_id.clone()) {
        return Err(OdfError::MalformedContent);
    }
    let outer = SuspendedInlineContext {
        paragraph: current.take().ok_or(OdfError::MalformedContent)?,
        active_link: active_link.take(),
        active_run_properties: std::mem::take(active_run_properties),
        open_spans: std::mem::take(open_spans),
        open_lists: std::mem::take(open_lists),
        open_list_items: std::mem::take(open_list_items),
        open_bookmarks: std::mem::take(open_bookmarks),
    };
    *open_note = Some(OpenNote {
        depth,
        body_depth: None,
        body_seen: false,
        citation_depth: None,
        citation_has_text: false,
        kind: kind.ok_or(OdfError::MalformedContent)?,
        blocks: Vec::new(),
        table_stack_len: open_tables.len(),
        outer,
    });
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn process_note_container_start(
    reader: &NsReader<&[u8]>,
    element: &BytesStart<'_>,
    name: &ResolvedName,
    depth: usize,
    limits: OdfImportLimits,
    attributes: &mut usize,
    attribute_bytes: &mut usize,
    open_note: &mut Option<OpenNote>,
    empty: bool,
    reporter: &mut Reporter,
) -> Result<bool, OdfError> {
    let note = open_note.as_mut().ok_or(OdfError::MalformedContent)?;
    if depth != note.depth + 1 {
        return Ok(false);
    }
    if is_name(name, NamespaceKind::Text, b"note-citation") {
        if note.citation_depth.is_some() || note.body_seen {
            return Err(OdfError::MalformedContent);
        }
        count_and_report_attributes(
            reader,
            element,
            attributes,
            attribute_bytes,
            limits,
            reporter,
        )?;
        if !empty {
            note.citation_depth = Some(depth);
        }
        return Ok(true);
    }
    if is_name(name, NamespaceKind::Text, b"note-body") {
        if note.body_seen || note.citation_depth.is_some() {
            return Err(OdfError::MalformedContent);
        }
        count_and_report_attributes(
            reader,
            element,
            attributes,
            attribute_bytes,
            limits,
            reporter,
        )?;
        note.body_seen = true;
        if !empty {
            note.body_depth = Some(depth);
        }
        return Ok(true);
    }
    Err(OdfError::MalformedContent)
}

#[allow(clippy::too_many_arguments)]
fn finish_note(
    limits: OdfImportLimits,
    current: &mut Option<ParagraphDraft>,
    active_link: &mut Option<LinkDraft>,
    active_run_properties: &mut RunProperties,
    open_spans: &mut Vec<OpenSpan>,
    open_lists: &mut Vec<OpenList>,
    open_list_items: &mut Vec<OpenListItem>,
    open_bookmarks: &mut BTreeMap<String, usize>,
    open_tables: &[OpenTable],
    inline_nodes: &mut usize,
    notes: &mut Vec<NoteDraft>,
    open_note: &mut Option<OpenNote>,
    reporter: &mut Reporter,
) -> Result<(), OdfError> {
    let note = open_note.take().ok_or(OdfError::MalformedContent)?;
    if !note.body_seen
        || note.body_depth.is_some()
        || note.citation_depth.is_some()
        || current.is_some()
        || active_link.is_some()
        || !open_spans.is_empty()
        || !open_lists.is_empty()
        || !open_list_items.is_empty()
        || !open_bookmarks.is_empty()
        || open_tables.len() != note.table_stack_len
    {
        return Err(OdfError::MalformedContent);
    }
    if note.citation_has_text {
        reporter.report(
            "odf.element.text.note-citation".to_owned(),
            ModelOutcome::Degraded,
        );
    }
    let index = notes.len();
    let kind = note.kind;
    notes.push(NoteDraft {
        kind,
        blocks: note.blocks,
    });
    *current = Some(note.outer.paragraph);
    *active_link = note.outer.active_link;
    *active_run_properties = note.outer.active_run_properties;
    *open_spans = note.outer.open_spans;
    *open_lists = note.outer.open_lists;
    *open_list_items = note.outer.open_list_items;
    *open_bookmarks = note.outer.open_bookmarks;
    *inline_nodes = checked_increment(*inline_nodes)?;
    enforce(
        "odf_content_inline_nodes",
        *inline_nodes,
        limits.max_inline_nodes,
    )?;
    push_inline_draft(
        current.as_mut().ok_or(OdfError::MalformedContent)?,
        active_link,
        InlineDraft::NoteReference { index, kind },
    );
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn process_start(
    reader: &NsReader<&[u8]>,
    element: &BytesStart<'_>,
    name: &ResolvedName,
    depth: usize,
    limits: OdfImportLimits,
    attributes: &mut usize,
    attribute_bytes: &mut usize,
    body_seen: &mut bool,
    body_depth: &mut Option<usize>,
    text_body_depth: &mut Option<usize>,
    leaf_depth: &mut Option<usize>,
    body_kind_seen: &mut bool,
    current: &mut Option<ParagraphDraft>,
    active_link: &mut Option<LinkDraft>,
    bookmarks: &mut Vec<BookmarkDraft>,
    open_bookmarks: &mut BTreeMap<String, usize>,
    inline_nodes: &mut usize,
    text_bytes: &mut usize,
    automatic_styles: &AutomaticStyles,
    open_lists: &[OpenList],
    open_list_items: &mut [OpenListItem],
    active_run_properties: &mut RunProperties,
    open_spans: &mut Vec<OpenSpan>,
    reporter: &mut Reporter,
) -> Result<(), OdfError> {
    if depth == 2 && is_name(name, NamespaceKind::Office, b"font-face-decls") {
        count_and_report_attributes(reader, element, attributes, attribute_bytes, limits, reporter)?;
    } else if depth == 3 && body_depth.is_none() && is_name(name, NamespaceKind::Style, b"font-face") {
        read_face_attributes(reader, element, attributes, attribute_bytes, limits, reporter)?;
    } else if is_name(name, NamespaceKind::Office, b"body") {
        if *body_seen || body_depth.is_some() || depth != 2 {
            return Err(OdfError::MalformedContent);
        }
        *body_seen = true;
        *body_depth = Some(depth);
        count_and_report_attributes(
            reader,
            element,
            attributes,
            attribute_bytes,
            limits,
            reporter,
        )?;
    } else if body_depth.is_some() && depth == body_depth.unwrap_or(0) + 1 {
        if is_name(name, NamespaceKind::Office, b"text") {
            if *body_kind_seen {
                return Err(OdfError::MalformedContent);
            }
            *body_kind_seen = true;
            *text_body_depth = Some(depth);
            count_and_report_attributes(
                reader,
                element,
                attributes,
                attribute_bytes,
                limits,
                reporter,
            )?;
        } else if is_office_body_kind(name) {
            return Err(OdfError::UnsupportedDocumentKind);
        } else {
            return Err(OdfError::MalformedContent);
        }
    } else if text_body_depth.is_some() && is_name(name, NamespaceKind::Text, b"p") {
        let numbering = list_numbering(depth, open_lists, open_list_items)?;
        start_paragraph(
            reader,
            element,
            depth,
            false,
            limits,
            attributes,
            attribute_bytes,
            current,
            automatic_styles,
            active_run_properties,
            numbering,
            reporter,
        )?;
    } else if text_body_depth.is_some() && is_name(name, NamespaceKind::Text, b"h") {
        let numbering = list_numbering(depth, open_lists, open_list_items)?;
        start_paragraph(
            reader,
            element,
            depth,
            true,
            limits,
            attributes,
            attribute_bytes,
            current,
            automatic_styles,
            active_run_properties,
            numbering,
            reporter,
        )?;
    } else if current.is_some() {
        let is_leaf = is_name(name, NamespaceKind::Text, b"s")
            || is_name(name, NamespaceKind::Text, b"tab")
            || is_name(name, NamespaceKind::Text, b"line-break")
            || is_bookmark_element(name);
        process_inline(
            reader,
            element,
            name,
            limits,
            attributes,
            attribute_bytes,
            current,
            active_link,
            bookmarks,
            open_bookmarks,
            depth,
            inline_nodes,
            text_bytes,
            automatic_styles,
            active_run_properties,
            open_spans,
            reporter,
        )?;
        if is_leaf {
            *leaf_depth = Some(depth);
        }
    } else {
        count_and_report_attributes(
            reader,
            element,
            attributes,
            attribute_bytes,
            limits,
            reporter,
        )?;
        if text_body_depth.is_some() {
            reporter.report(feature("element", name), ModelOutcome::Degraded);
        } else if depth == 2 {
            reporter.report(feature("element", name), ModelOutcome::Omitted);
        }
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn process_empty(
    reader: &NsReader<&[u8]>,
    element: &BytesStart<'_>,
    name: &ResolvedName,
    depth: usize,
    limits: OdfImportLimits,
    attributes: &mut usize,
    attribute_bytes: &mut usize,
    body_seen: &mut bool,
    body_depth: Option<usize>,
    text_body_depth: Option<usize>,
    body_kind_seen: &mut bool,
    current: &mut Option<ParagraphDraft>,
    active_link: &mut Option<LinkDraft>,
    bookmarks: &mut Vec<BookmarkDraft>,
    open_bookmarks: &mut BTreeMap<String, usize>,
    paragraphs: &mut Vec<ParagraphDraft>,
    blocks: &mut Vec<BlockDraft>,
    open_tables: &mut [OpenTable],
    open_note: &mut Option<OpenNote>,
    inline_nodes: &mut usize,
    text_bytes: &mut usize,
    automatic_styles: &AutomaticStyles,
    open_lists: &[OpenList],
    open_list_items: &mut [OpenListItem],
    active_run_properties: &mut RunProperties,
    open_spans: &mut Vec<OpenSpan>,
    open_sections: &[OpenSection],
    open_toc: Option<&OpenToc>,
    body_flow: bool,
    current_master: &mut Option<String>,
    section_events: &mut Vec<SectionEvent>,
    reporter: &mut Reporter,
) -> Result<(), OdfError> {
    if depth == 3 && body_depth.is_none() && is_name(name, NamespaceKind::Style, b"font-face") {
        return read_face_attributes(reader, element, attributes, attribute_bytes, limits, reporter);
    }
    if is_name(name, NamespaceKind::Office, b"body") && depth == 2 {
        if *body_seen {
            return Err(OdfError::MalformedContent);
        }
        *body_seen = true;
        count_and_report_attributes(
            reader,
            element,
            attributes,
            attribute_bytes,
            limits,
            reporter,
        )?;
    } else if is_name(name, NamespaceKind::Office, b"text") && body_depth == Some(2) && depth == 3 {
        if *body_kind_seen {
            return Err(OdfError::MalformedContent);
        }
        *body_kind_seen = true;
        count_and_report_attributes(
            reader,
            element,
            attributes,
            attribute_bytes,
            limits,
            reporter,
        )?;
    } else if text_body_depth.is_some()
        && (is_name(name, NamespaceKind::Text, b"p") || is_name(name, NamespaceKind::Text, b"h"))
    {
        let numbering = list_numbering(depth, open_lists, open_list_items)?;
        start_paragraph(
            reader,
            element,
            depth,
            is_name(name, NamespaceKind::Text, b"h"),
            limits,
            attributes,
            attribute_bytes,
            current,
            automatic_styles,
            active_run_properties,
            numbering,
            reporter,
        )?;
        let mut paragraph = current.take().ok_or(OdfError::MalformedContent)?;
        record_section_context(
            &mut paragraph,
            blocks,
            open_tables,
            open_note,
            open_toc,
            body_flow,
            current_master,
            section_events,
            inline_nodes,
            limits,
        )?;
        push_paragraph_block(paragraphs, blocks, open_tables, open_note, paragraph, limits)?;
    } else if text_body_depth.is_some()
        && open_tables.is_empty()
        && open_note.is_none()
        && open_toc.is_none()
        && open_sections.is_empty()
        && is_name(name, NamespaceKind::Text, b"section")
    {
        // A self-closing section holds no blocks; nothing to record.
        count_and_report_attributes(
            reader,
            element,
            attributes,
            attribute_bytes,
            limits,
            reporter,
        )?;
    } else if is_name(name, NamespaceKind::Text, b"soft-page-break")
        && open_tables.is_empty()
        && open_note.is_none()
        && let Some(paragraph) = current.as_mut()
        && paragraph.inlines.is_empty()
    {
        paragraph.paragraph_properties.page_break_before = Some(true);
    } else if current.is_some() {
        process_inline(
            reader,
            element,
            name,
            limits,
            attributes,
            attribute_bytes,
            current,
            active_link,
            bookmarks,
            open_bookmarks,
            depth,
            inline_nodes,
            text_bytes,
            automatic_styles,
            active_run_properties,
            open_spans,
            reporter,
        )?;
        if is_name(name, NamespaceKind::Text, b"a") {
            finish_link(current, active_link, reporter)?;
        } else if is_name(name, NamespaceKind::Text, b"span") {
            let span = open_spans.pop().ok_or(OdfError::MalformedContent)?;
            if span.depth != depth {
                return Err(OdfError::MalformedContent);
            }
            *active_run_properties = span.previous_properties;
            if let Some(paragraph) = current.as_mut() {
                paragraph.style_ref = span.previous_style_ref;
            }
        }
    } else {
        count_and_report_attributes(
            reader,
            element,
            attributes,
            attribute_bytes,
            limits,
            reporter,
        )?;
        if text_body_depth.is_some() {
            reporter.report(feature("element", name), ModelOutcome::Degraded);
        }
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn start_paragraph(
    reader: &NsReader<&[u8]>,
    element: &BytesStart<'_>,
    depth: usize,
    heading: bool,
    limits: OdfImportLimits,
    attributes: &mut usize,
    attribute_bytes: &mut usize,
    current: &mut Option<ParagraphDraft>,
    automatic_styles: &AutomaticStyles,
    active_run_properties: &mut RunProperties,
    numbering: Option<ListParagraphDraft>,
    reporter: &mut Reporter,
) -> Result<(), OdfError> {
    if current.is_some() {
        return Err(OdfError::MalformedContent);
    }
    let mut outline_level = None;
    let mut alignment = None;
    let mut paragraph_properties = ParagraphProperties::default();
    let mut paragraph_style_ref = None;
    let mut master_page = None;
    let mut page_break_after = false;
    let mut numbering = numbering;
    let mut marker = None;
    let mut column_break_before = false;
    *active_run_properties = RunProperties::default();
    for attribute in element.attributes() {
        let attribute = attribute.map_err(|_| OdfError::MalformedContent)?;
        count_attribute(&attribute, attributes, attribute_bytes, limits)?;
        let (namespace, local) = reader.resolver().resolve_attribute(attribute.key);
        if loext_theme::matches_ns(&namespace) && local.as_ref() == b"marker-style-name" {
            marker = Some(decode_attribute(&attribute)?);
            continue;
        }
        if heading
            && namespace_kind(&namespace) == NamespaceKind::Text
            && local.as_ref() == b"outline-level"
        {
            let raw = decode_attribute(&attribute)?;
            let parsed = raw.parse::<u16>().map_err(|_| OdfError::MalformedContent)?;
            if parsed == 0 {
                return Err(OdfError::MalformedContent);
            }
            outline_level = Some(
                u8::try_from(parsed.saturating_sub(1).min(9))
                    .map_err(|_| OdfError::MalformedContent)?,
            );
            if parsed > 10 {
                reporter.report(
                    "odf.attribute.text.outline-level".to_owned(),
                    ModelOutcome::Degraded,
                );
            }
        } else if namespace_kind(&namespace) == NamespaceKind::Text
            && local.as_ref() == b"style-name"
        {
            let style_name = decode_attribute(&attribute)?;
            if let Some(style) = automatic_styles.get(&(StyleFamily::Paragraph, style_name.clone()))
            {
                if let Some(number) = &mut numbering {
                    if number.style_name.is_none() {
                        number.style_name = style.list_style.clone().filter(|name| !name.is_empty());
                    }
                }
                if style.named {
                    // A named paragraph style is preserved as a referenced `Style`
                    // identity; its resolved properties live on that definition, so
                    // they are not flattened onto the paragraph here.
                    paragraph_style_ref = Some(style_name);
                } else {
                    alignment = style.alignment;
                    paragraph_properties = style.paragraph_properties.clone();
                }
                // Section-level style facts ride along for both named and
                // automatic styles: they shape pagination, not the paragraph's
                // own formatting.
                master_page = style.master_page_name.clone();
                page_break_after = style.page_break_after == Some(true);
                column_break_before = style.column_break_before == Some(true);
                *active_run_properties = style.run_properties.clone();
                if style.run_properties != RunProperties::default() {
                    paragraph_properties.mark_run = Some(Box::new(style.run_properties.clone()));
                }
            } else {
                reporter.report("odf.style.unresolved".to_owned(), ModelOutcome::Degraded);
            }
        } else if !is_namespace_declaration(&attribute) {
            reporter.report(
                attribute_feature(reader, &attribute),
                ModelOutcome::Degraded,
            );
        }
    }
    if let Some(name) = marker {
        if let Some(style) = automatic_styles.get(&(StyleFamily::Text, name)) {
            let mut mark = active_run_properties.clone();
            merge_run_properties(&mut mark, &style.run_properties);
            paragraph_properties.mark_run = Some(Box::new(mark));
        } else {
            reporter.report("odf.attribute.loext.marker-style-name".into(), ModelOutcome::Degraded);
        }
    }
    if heading && outline_level.is_none() {
        return Err(OdfError::MalformedContent);
    }
    *current = Some(ParagraphDraft {
        depth,
        outline_level,
        alignment,
        paragraph_properties,
        numbering,
        inlines: Vec::new(),
        merge_barrier: false,
        style_ref: None,
        paragraph_style_ref,
        master_page,
        page_break_after,
        column_break_before,
    });
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn process_inline(
    reader: &NsReader<&[u8]>,
    element: &BytesStart<'_>,
    name: &ResolvedName,
    limits: OdfImportLimits,
    attributes: &mut usize,
    attribute_bytes: &mut usize,
    current: &mut Option<ParagraphDraft>,
    active_link: &mut Option<LinkDraft>,
    bookmarks: &mut Vec<BookmarkDraft>,
    open_bookmarks: &mut BTreeMap<String, usize>,
    depth: usize,
    inline_nodes: &mut usize,
    text_bytes: &mut usize,
    automatic_styles: &AutomaticStyles,
    active_run_properties: &mut RunProperties,
    open_spans: &mut Vec<OpenSpan>,
    reporter: &mut Reporter,
) -> Result<(), OdfError> {
    if is_name(name, NamespaceKind::Text, b"s") {
        let mut count = 1_usize;
        for attribute in element.attributes() {
            let attribute = attribute.map_err(|_| OdfError::MalformedContent)?;
            count_attribute(&attribute, attributes, attribute_bytes, limits)?;
            let (namespace, local) = reader.resolver().resolve_attribute(attribute.key);
            if namespace_kind(&namespace) == NamespaceKind::Text && local.as_ref() == b"c" {
                count = decode_attribute(&attribute)?
                    .parse()
                    .map_err(|_| OdfError::MalformedContent)?;
                if count == 0 {
                    return Err(OdfError::MalformedContent);
                }
            } else if !is_namespace_declaration(&attribute) {
                reporter.report(
                    attribute_feature(reader, &attribute),
                    ModelOutcome::Degraded,
                );
            }
        }
        enforce("odf_content_space_repeat", count, limits.max_space_repeat)?;
        let spaces = " ".repeat(count);
        append_text(
            current.as_mut().ok_or(OdfError::MalformedContent)?,
            active_link,
            &spaces,
            active_run_properties,
            text_bytes,
            limits,
        )?;
    } else if is_name(name, NamespaceKind::Text, b"tab")
        || is_name(name, NamespaceKind::Text, b"line-break")
    {
        count_and_report_attributes(
            reader,
            element,
            attributes,
            attribute_bytes,
            limits,
            reporter,
        )?;
        *inline_nodes = checked_increment(*inline_nodes)?;
        enforce(
            "odf_content_inline_nodes",
            *inline_nodes,
            limits.max_inline_nodes,
        )?;
        push_inline_draft(
            current.as_mut().ok_or(OdfError::MalformedContent)?,
            active_link,
            if is_name(name, NamespaceKind::Text, b"tab") {
                InlineDraft::Tab
            } else {
                InlineDraft::LineBreak
            },
        );
    } else if is_name(name, NamespaceKind::Text, b"a") {
        if active_link.is_some() {
            return Err(OdfError::MalformedContent);
        }
        *active_link = Some(LinkDraft {
            depth,
            target: read_link_target(
                reader,
                element,
                attributes,
                attribute_bytes,
                limits,
                reporter,
            )?,
            inlines: Vec::new(),
        });
    } else if is_bookmark_element(name) {
        let name_value = read_bookmark_name(
            reader,
            element,
            attributes,
            attribute_bytes,
            limits,
            reporter,
        )?;
        process_bookmark(
            name,
            name_value,
            current.as_mut().ok_or(OdfError::MalformedContent)?,
            active_link,
            bookmarks,
            open_bookmarks,
            reporter,
        )?;
    } else if is_name(name, NamespaceKind::Text, b"span") {
        let (properties, named_ref) = read_span_properties(
            reader,
            element,
            attributes,
            attribute_bytes,
            limits,
            automatic_styles,
            reporter,
        )?;
        let previous_properties = active_run_properties.clone();
        merge_run_properties(active_run_properties, &properties);
        // A span references a single style: a named one sets the active style ref
        // (its runs carry no flattened props), an automatic one clears it (its
        // props flatten into `active_run_properties`).
        let paragraph = current.as_mut().ok_or(OdfError::MalformedContent)?;
        let previous_style_ref = paragraph.style_ref.take();
        paragraph.style_ref = named_ref;
        open_spans.push(OpenSpan {
            depth,
            previous_properties,
            previous_style_ref,
        });
    } else {
        count_and_report_attributes(
            reader,
            element,
            attributes,
            attribute_bytes,
            limits,
            reporter,
        )?;
        reporter.report(feature("element", name), ModelOutcome::Degraded);
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn read_span_properties(
    reader: &NsReader<&[u8]>,
    element: &BytesStart<'_>,
    attributes: &mut usize,
    attribute_bytes: &mut usize,
    limits: OdfImportLimits,
    automatic_styles: &AutomaticStyles,
    reporter: &mut Reporter,
) -> Result<(RunProperties, Option<String>), OdfError> {
    let mut properties = RunProperties::default();
    let mut style_name = None;
    for attribute in element.attributes() {
        let attribute = attribute.map_err(|_| OdfError::MalformedContent)?;
        count_attribute(&attribute, attributes, attribute_bytes, limits)?;
        let (namespace, local) = reader.resolver().resolve_attribute(attribute.key);
        if namespace_kind(&namespace) == NamespaceKind::Text && local.as_ref() == b"style-name" {
            if style_name.is_some() {
                return Err(OdfError::MalformedContent);
            }
            style_name = Some(decode_attribute(&attribute)?);
        } else if !is_namespace_declaration(&attribute) {
            reporter.report(
                attribute_feature(reader, &attribute),
                ModelOutcome::Degraded,
            );
        }
    }
    let mut named_ref = None;
    if let Some(style_name) = style_name {
        if let Some(style) = automatic_styles.get(&(StyleFamily::Text, style_name.clone())) {
            if style.named {
                // Preserve a named text style as a `Style` identity: reference it
                // by name instead of flattening its run properties into the run.
                named_ref = Some(style_name);
            } else {
                properties = style.run_properties.clone();
            }
        } else {
            reporter.report("odf.style.unresolved".to_owned(), ModelOutcome::Degraded);
        }
    }
    Ok((properties, named_ref))
}

fn merge_run_properties(target: &mut RunProperties, overlay: &RunProperties) {
    if overlay.shading != Shading::default() { target.shading = overlay.shading.clone(); }
    target.character_spacing_twips = overlay.character_spacing_twips.or(target.character_spacing_twips);
    target.kerning_half_points = overlay.kerning_half_points.or(target.kerning_half_points);
    target.no_text_fill = overlay.no_text_fill.or(target.no_text_fill);
    target.bold_complex = overlay.bold_complex.or(target.bold_complex);
    target.italic_complex = overlay.italic_complex.or(target.italic_complex);
    target.size_complex_half_points = overlay.size_complex_half_points.or(target.size_complex_half_points);
    target.character_scale_percent = overlay.character_scale_percent.or(target.character_scale_percent);
    if overlay.font_ref_cs.is_some() {
        target.font_ref_cs.clone_from(&overlay.font_ref_cs);
    }
    if overlay.font_ref_east_asia.is_some() {
        target.font_ref_east_asia.clone_from(&overlay.font_ref_east_asia);
    }
    if let Some(lang) = &overlay.language {
        let merged = target.language.get_or_insert_with(Default::default);
        if lang.value.is_some() { merged.value.clone_from(&lang.value); }
        if lang.east_asia.is_some() { merged.east_asia.clone_from(&lang.east_asia); }
        if lang.bidi.is_some() { merged.bidi.clone_from(&lang.bidi); }
    }
    if overlay.bold.is_some() {
        target.bold = overlay.bold;
    }
    if overlay.italic.is_some() {
        target.italic = overlay.italic;
    }
    if overlay.underline.is_some() {
        target.underline = overlay.underline;
    }
    if overlay.underline_color.is_some() { target.underline_color = overlay.underline_color; }
    if overlay.strike.is_some() {
        target.strike = overlay.strike;
    }
    if overlay.color.is_some() {
        target.color = overlay.color;
    }
    if overlay.size_half_points.is_some() {
        target.size_half_points = overlay.size_half_points;
    }
    if overlay.font_ref.is_some() {
        target.font_ref = overlay.font_ref.clone();
    }
    if overlay.vertical_alignment.is_some() {
        target.vertical_alignment = overlay.vertical_alignment;
    }
    if overlay.all_caps.is_some() {
        target.all_caps = overlay.all_caps;
    }
    if overlay.small_caps.is_some() {
        target.small_caps = overlay.small_caps;
    }
}

/// Layers the supported paragraph-formatting subset of `overlay` (a child style)
/// over `target` (its resolved parent). Each ODF `fo:` attribute cascades
/// independently, so indent/spacing sub-fields are merged one at a time — a child
/// setting only `fo:margin-left` must not erase the parent's `fo:margin-right`.
fn merge_paragraph_properties(target: &mut ParagraphProperties, overlay: &ParagraphProperties) {
    if !overlay.borders.is_empty() {
        let dest = &mut *target.borders;
        for (slot, edge) in [(&mut dest.top, &overlay.borders.top), (&mut dest.start, &overlay.borders.start),
            (&mut dest.bottom, &overlay.borders.bottom), (&mut dest.end, &overlay.borders.end)] {
            if edge.is_some() { slot.clone_from(edge); }
        }
    }
    if overlay.shading != Shading::default() { target.shading = overlay.shading.clone(); }
    target.bidi = overlay.bidi.or(target.bidi);
    target.kinsoku = overlay.kinsoku.or(target.kinsoku);
    target.overflow_punct = overlay.overflow_punct.or(target.overflow_punct);
    target.auto_space_de = overlay.auto_space_de.or(target.auto_space_de);
    target.contextual_spacing = overlay.contextual_spacing.or(target.contextual_spacing);
    target.widow_control = overlay.widow_control.or(target.widow_control);
    target.suppress_line_numbers = overlay.suppress_line_numbers.or(target.suppress_line_numbers);
    if let Some(overlay_indent) = &overlay.indentation {
        let indent = target.indentation.get_or_insert_with(Default::default);
        if overlay_indent.start_twips.is_some() {
            indent.start_twips = overlay_indent.start_twips;
        }
        if overlay_indent.end_twips.is_some() {
            indent.end_twips = overlay_indent.end_twips;
        }
        // first-line and hanging both come from the single `fo:text-indent`
        // attribute, so a child specifying it replaces both.
        if overlay_indent.first_line_twips.is_some() || overlay_indent.hanging_twips.is_some() {
            indent.first_line_twips = overlay_indent.first_line_twips;
            indent.hanging_twips = overlay_indent.hanging_twips;
        }
    }
    if let Some(overlay_spacing) = &overlay.spacing {
        let spacing = target.spacing.get_or_insert_with(Default::default);
        if overlay_spacing.before_twips.is_some() {
            spacing.before_twips = overlay_spacing.before_twips;
        }
        if overlay_spacing.after_twips.is_some() {
            spacing.after_twips = overlay_spacing.after_twips;
        }
        if overlay_spacing.line_percent.is_some() {
            spacing.line_percent = overlay_spacing.line_percent;
            spacing.line_rule = None;
            spacing.line_twips = None;
        } else if overlay_spacing.line_rule.is_some() {
            spacing.line_rule = overlay_spacing.line_rule;
            spacing.line_twips = overlay_spacing.line_twips;
            spacing.line_percent = None;
        }
    }
    // The keep/break flags are tri-state, so a child style that says `auto`
    // now CLEARS the inherited flag instead of failing to add one. They used to
    // be plain booleans that could only ever be OR-ed on.
    if overlay.keep_next.is_some() {
        target.keep_next = overlay.keep_next;
    }
    if overlay.keep_lines.is_some() {
        target.keep_lines = overlay.keep_lines;
    }
    if overlay.page_break_before.is_some() {
        target.page_break_before = overlay.page_break_before;
    }
}

/// Maps one ODF keep/break attribute value to the model's tri-state.
///
/// `on` is the token that means the flag is set (`always`, or `page` for
/// `fo:break-before`); `auto` and `none` are ODF's explicit OFF and map to
/// `Some(false)` so they can cancel an inherited value; anything else is
/// unrecognised and maps to `None`, leaving the caller to report it.
fn keep_flag(value: &str, on: &str) -> Option<bool> {
    match value.trim() {
        token if token == on => Some(true),
        "auto" | "none" => Some(false),
        _ => None,
    }
}

fn append_text(
    paragraph: &mut ParagraphDraft,
    active_link: &mut Option<LinkDraft>,
    value: &str,
    properties: &RunProperties,
    text_bytes: &mut usize,
    limits: OdfImportLimits,
) -> Result<(), OdfError> {
    *text_bytes = text_bytes
        .checked_add(value.len())
        .ok_or(OdfError::LimitExceeded {
            limit: "odf_content_text_bytes",
            observed: usize::MAX,
            allowed: limits.max_text_bytes,
        })?;
    enforce("odf_content_text_bytes", *text_bytes, limits.max_text_bytes)?;
    if let Some(link) = active_link {
        // Named character-style references on link-internal runs are not modeled
        // in this slice (a link wraps leaf inlines); its runs carry no style ref.
        push_text_draft(&mut link.inlines, value, properties, None);
    } else {
        paragraph.push_text(value, properties);
    }
    Ok(())
}

fn push_inline_draft(
    paragraph: &mut ParagraphDraft,
    active_link: &mut Option<LinkDraft>,
    inline: InlineDraft,
) {
    if let Some(link) = active_link {
        link.inlines.push(inline);
    } else {
        paragraph.inlines.push(inline);
    }
}

fn finish_link(
    current: &mut Option<ParagraphDraft>,
    active_link: &mut Option<LinkDraft>,
    reporter: &mut Reporter,
) -> Result<(), OdfError> {
    let link = active_link.take().ok_or(OdfError::MalformedContent)?;
    let paragraph = current.as_mut().ok_or(OdfError::MalformedContent)?;
    if let Some(target) = link.target
        && !link.inlines.is_empty()
    {
        paragraph.inlines.push(InlineDraft::Hyperlink {
            target,
            inlines: link.inlines,
        });
    } else {
        if link.inlines.is_empty() {
            reporter.report("odf.element.text.a".to_owned(), ModelOutcome::Omitted);
        }
        for inline in link.inlines {
            match inline {
                InlineDraft::Text {
                    text, properties, ..
                } => {
                    paragraph.push_text(&text, properties.as_ref());
                }
                inline => paragraph.inlines.push(inline),
            }
        }
    }
    Ok(())
}

fn read_link_target(
    reader: &NsReader<&[u8]>,
    element: &BytesStart<'_>,
    attributes: &mut usize,
    attribute_bytes: &mut usize,
    limits: OdfImportLimits,
    reporter: &mut Reporter,
) -> Result<Option<HyperlinkTarget>, OdfError> {
    let mut href = None;
    for attribute in element.attributes() {
        let attribute = attribute.map_err(|_| OdfError::MalformedContent)?;
        count_attribute(&attribute, attributes, attribute_bytes, limits)?;
        let (namespace, local) = reader.resolver().resolve_attribute(attribute.key);
        if namespace_kind(&namespace) == NamespaceKind::Xlink && local.as_ref() == b"href" {
            if href.is_some() {
                return Err(OdfError::MalformedContent);
            }
            href = Some(decode_attribute(&attribute)?);
        } else if namespace_kind(&namespace) == NamespaceKind::Xlink
            && local.as_ref() == b"type"
            && decode_attribute(&attribute)? == "simple"
        {
            // The model's hyperlink target already implies the simple-link type.
        } else if !is_namespace_declaration(&attribute) {
            reporter.report(
                attribute_feature(reader, &attribute),
                ModelOutcome::Degraded,
            );
        }
    }
    let Some(href) = href else {
        reporter.report("odf.element.text.a".to_owned(), ModelOutcome::Degraded);
        return Ok(None);
    };
    let blocked_scheme = has_blocked_link_scheme(&href);
    let target = if let Some(anchor) = href.strip_prefix('#') {
        if anchor.is_empty() || anchor.len() > 255 {
            None
        } else {
            Some(HyperlinkTarget::Internal(InternalTarget {
                anchor: anchor.to_owned(),
            }))
        }
    } else if href.is_empty() || href.len() > 2_048 || blocked_scheme {
        if blocked_scheme {
            reporter.report_with_retention(
                "odf.hyperlink.blocked-scheme".to_owned(),
                ModelOutcome::Degraded,
                RetentionOutcome::Blocked,
            );
        }
        None
    } else {
        Some(HyperlinkTarget::External(ExternalTarget {
            url: href,
            anchor: None,
        }))
    };
    if target.is_none() {
        reporter.report("odf.element.text.a".to_owned(), ModelOutcome::Degraded);
    }
    Ok(target)
}

/// Whether `href` carries a scheme outside the safe allowlist. Shared by the
/// importer (blocks unsafe schemes from becoming model links) and the exporter
/// (must not re-emit an unsafe scheme the importer would refuse), so the two
/// sides share one allowlist. A schemeless href (relative, or a `#anchor`
/// fragment) is never blocked.
pub(crate) fn has_blocked_link_scheme(href: &str) -> bool {
    let Some((scheme, _)) = href.split_once(':') else {
        return false;
    };
    !matches!(
        scheme.to_ascii_lowercase().as_str(),
        "http" | "https" | "mailto"
    )
}

/// Reads and clamps a `text:table-of-content` `text:name` to the model's SDT
/// `tag` domain (non-empty, `<= 255` bytes, well-formed XML text). Returns `None`
/// (the name is simply not carried) when absent or out of domain — never an
/// error, so a TOC still round-trips without a usable name.
fn read_toc_name(
    reader: &NsReader<&[u8]>,
    element: &BytesStart<'_>,
    attributes: &mut usize,
    attribute_bytes: &mut usize,
    limits: OdfImportLimits,
    reporter: &mut Reporter,
) -> Result<Option<String>, OdfError> {
    let mut name = None;
    for attribute in element.attributes() {
        let attribute = attribute.map_err(|_| OdfError::MalformedContent)?;
        count_attribute(&attribute, attributes, attribute_bytes, limits)?;
        let (namespace, local) = reader.resolver().resolve_attribute(attribute.key);
        if namespace_kind(&namespace) == NamespaceKind::Text && local.as_ref() == b"name" {
            name = Some(decode_attribute(&attribute)?);
        } else if !is_namespace_declaration(&attribute) {
            reporter.report(
                attribute_feature(reader, &attribute),
                ModelOutcome::Degraded,
            );
        }
    }
    Ok(name
        .filter(|name| !name.is_empty() && name.len() <= 255 && name.chars().all(is_xml_text_char)))
}

fn is_bookmark_element(name: &ResolvedName) -> bool {
    name.namespace == NamespaceKind::Text
        && matches!(
            name.local.as_slice(),
            b"bookmark" | b"bookmark-start" | b"bookmark-end"
        )
}

fn read_bookmark_name(
    reader: &NsReader<&[u8]>,
    element: &BytesStart<'_>,
    attributes: &mut usize,
    attribute_bytes: &mut usize,
    limits: OdfImportLimits,
    reporter: &mut Reporter,
) -> Result<Option<String>, OdfError> {
    let mut name = None;
    for attribute in element.attributes() {
        let attribute = attribute.map_err(|_| OdfError::MalformedContent)?;
        count_attribute(&attribute, attributes, attribute_bytes, limits)?;
        let (namespace, local) = reader.resolver().resolve_attribute(attribute.key);
        if namespace_kind(&namespace) == NamespaceKind::Text && local.as_ref() == b"name" {
            if name.is_some() {
                return Err(OdfError::MalformedContent);
            }
            name = Some(decode_attribute(&attribute)?);
        } else if !is_namespace_declaration(&attribute) {
            reporter.report(
                attribute_feature(reader, &attribute),
                ModelOutcome::Degraded,
            );
        }
    }
    if name
        .as_ref()
        .is_none_or(|name| name.is_empty() || name.len() > 255)
    {
        reporter.report("odf.attribute.text.name".to_owned(), ModelOutcome::Omitted);
        Ok(None)
    } else {
        Ok(name)
    }
}

fn process_bookmark(
    element_name: &ResolvedName,
    name: Option<String>,
    paragraph: &mut ParagraphDraft,
    active_link: &mut Option<LinkDraft>,
    bookmarks: &mut Vec<BookmarkDraft>,
    open_bookmarks: &mut BTreeMap<String, usize>,
    reporter: &mut Reporter,
) -> Result<(), OdfError> {
    let Some(name) = name else {
        return Ok(());
    };
    if element_name.local == b"bookmark" {
        let index = bookmarks.len();
        bookmarks.push(BookmarkDraft { name, paired: true });
        push_inline_draft(paragraph, active_link, InlineDraft::BookmarkStart(index));
        push_inline_draft(paragraph, active_link, InlineDraft::BookmarkEnd(index));
    } else if element_name.local == b"bookmark-start" {
        if open_bookmarks.contains_key(&name) {
            return Err(OdfError::MalformedContent);
        }
        let index = bookmarks.len();
        bookmarks.push(BookmarkDraft {
            name: name.clone(),
            paired: false,
        });
        open_bookmarks.insert(name, index);
        push_inline_draft(paragraph, active_link, InlineDraft::BookmarkStart(index));
    } else {
        let Some(index) = open_bookmarks.remove(&name) else {
            reporter.report(
                "odf.element.text.bookmark-end".to_owned(),
                ModelOutcome::Omitted,
            );
            return Ok(());
        };
        bookmarks[index].paired = true;
        push_inline_draft(paragraph, active_link, InlineDraft::BookmarkEnd(index));
    }
    Ok(())
}

fn count_inline_drafts(inlines: &[InlineDraft], mut total: usize) -> Result<usize, OdfError> {
    for inline in inlines {
        total = total.checked_add(1).ok_or(OdfError::LimitExceeded {
            limit: "odf_content_inline_nodes",
            observed: usize::MAX,
            allowed: usize::MAX,
        })?;
        if let InlineDraft::Hyperlink { inlines, .. } = inline {
            total = count_inline_drafts(inlines, total)?;
        }
    }
    Ok(total)
}

#[derive(Default)]
struct ExpandedBlockCounts {
    paragraphs: usize,
    inline_nodes: usize,
    text_bytes: usize,
    tables: usize,
    table_rows: usize,
    table_cells: usize,
}

fn enforce_expanded_block_limits(
    blocks: &[BlockDraft],
    notes: &[NoteDraft],
    paragraphs: &[ParagraphDraft],
    limits: OdfImportLimits,
) -> Result<(), OdfError> {
    let mut counts = ExpandedBlockCounts::default();
    count_expanded_blocks(blocks, paragraphs, limits, &mut counts)?;
    enforce("odf_content_notes", notes.len(), limits.max_notes)?;
    for note in notes {
        count_expanded_blocks(&note.blocks, paragraphs, limits, &mut counts)?;
    }
    Ok(())
}

fn count_expanded_blocks(
    blocks: &[BlockDraft],
    paragraphs: &[ParagraphDraft],
    limits: OdfImportLimits,
    counts: &mut ExpandedBlockCounts,
) -> Result<(), OdfError> {
    for block in blocks {
        match block {
            BlockDraft::Paragraph(index) => {
                let paragraph = paragraphs.get(*index).ok_or(OdfError::InvalidModel)?;
                count_expanded_paragraph(paragraph, limits, counts)?;
            }
            BlockDraft::Table(table) => {
                counts.tables = checked_increment(counts.tables)?;
                enforce("odf_content_tables", counts.tables, limits.max_tables)?;
                let owners = table_owners(table)?;
                for (row_index, row) in table.rows.iter().enumerate() {
                    counts.table_rows = checked_increment(counts.table_rows)?;
                    enforce(
                        "odf_content_table_rows",
                        counts.table_rows,
                        limits.max_table_rows,
                    )?;
                    for (column_index, slot) in row.slots.iter().enumerate() {
                        counts.table_cells = checked_increment(counts.table_cells)?;
                        enforce(
                            "odf_content_table_cells",
                            counts.table_cells,
                            limits.max_table_cells,
                        )?;
                        match slot {
                            TableSlotDraft::Cell(cell) => {
                                if cell.blocks.is_empty() {
                                    count_empty_paragraph(limits, counts)?;
                                } else {
                                    count_expanded_blocks(
                                        &cell.blocks,
                                        paragraphs,
                                        limits,
                                        counts,
                                    )?;
                                }
                            }
                            TableSlotDraft::Covered(_) => {
                                let (anchor_row, anchor_column) = owners
                                    .get(&(row_index, column_index))
                                    .copied()
                                    .ok_or(OdfError::InvalidModel)?;
                                if row_index > anchor_row && column_index == anchor_column {
                                    count_empty_paragraph(limits, counts)?;
                                }
                            }
                        }
                    }
                }
            }
            BlockDraft::Toc(toc) => {
                count_expanded_blocks(&toc.blocks, paragraphs, limits, counts)?;
            }
        }
    }
    Ok(())
}

fn count_expanded_paragraph(
    paragraph: &ParagraphDraft,
    limits: OdfImportLimits,
    counts: &mut ExpandedBlockCounts,
) -> Result<(), OdfError> {
    count_empty_paragraph(limits, counts)?;
    counts.inline_nodes = count_inline_drafts(&paragraph.inlines, counts.inline_nodes)?;
    enforce(
        "odf_content_inline_nodes",
        counts.inline_nodes,
        limits.max_inline_nodes,
    )?;
    let added_text = inline_draft_text_bytes(&paragraph.inlines)?;
    counts.text_bytes = counts
        .text_bytes
        .checked_add(added_text)
        .ok_or(OdfError::MalformedContent)?;
    enforce(
        "odf_content_text_bytes",
        counts.text_bytes,
        limits.max_text_bytes,
    )
}

fn count_empty_paragraph(
    limits: OdfImportLimits,
    counts: &mut ExpandedBlockCounts,
) -> Result<(), OdfError> {
    counts.paragraphs = checked_increment(counts.paragraphs)?;
    enforce(
        "odf_content_paragraphs",
        counts.paragraphs,
        limits.max_paragraphs,
    )
}

fn inline_draft_text_bytes(inlines: &[InlineDraft]) -> Result<usize, OdfError> {
    let mut total = 0_usize;
    for inline in inlines {
        match inline {
            InlineDraft::Text { text, .. } | InlineDraft::TextBox { body: text, .. } => {
                total = total
                    .checked_add(text.len())
                    .ok_or(OdfError::MalformedContent)?;
            }
            InlineDraft::Hyperlink { inlines, .. } | InlineDraft::Revision { inlines, .. } => {
                total = total
                    .checked_add(inline_draft_text_bytes(inlines)?)
                    .ok_or(OdfError::MalformedContent)?;
            }
            InlineDraft::Tab
            | InlineDraft::LineBreak
            | InlineDraft::ColumnBreak
            | InlineDraft::BookmarkStart(_)
            | InlineDraft::BookmarkEnd(_)
            | InlineDraft::NoteReference { .. }
            | InlineDraft::Drawing(_)
            | InlineDraft::AnchoredDrawing(_)
            | InlineDraft::Shape(_)
            | InlineDraft::Group(_)
            | InlineDraft::Field(_)
            | InlineDraft::CommentReference(_)
            | InlineDraft::FormField(_) => {}
        }
    }
    Ok(total)
}

fn normalize_inline_drafts(
    inlines: &mut Vec<InlineDraft>,
    bookmarks: &[BookmarkDraft],
    reporter: &mut Reporter,
) {
    let mut normalized = Vec::with_capacity(inlines.len());
    for mut inline in std::mem::take(inlines) {
        if let InlineDraft::Hyperlink {
            inlines: children, ..
        } = &mut inline
        {
            normalize_inline_drafts(children, bookmarks, reporter);
            if children.is_empty() {
                reporter.report("odf.element.text.a".to_owned(), ModelOutcome::Omitted);
                continue;
            }
        }
        // A revision wraps captured inlines; normalize them first (dropping e.g. an
        // unpaired bookmark). If nothing survives, drop the whole revision — the
        // model rejects an empty revision, so leaving it would abort the entire
        // import at validation rather than degrading gracefully.
        if let InlineDraft::Revision {
            inlines: children, ..
        } = &mut inline
        {
            normalize_inline_drafts(children, bookmarks, reporter);
            if children.is_empty() {
                reporter.report("odf.tracked-change.empty".to_owned(), ModelOutcome::Omitted);
                continue;
            }
        }
        if let InlineDraft::BookmarkStart(index) | InlineDraft::BookmarkEnd(index) = &inline
            && !bookmarks
                .get(*index)
                .is_some_and(|bookmark| bookmark.paired)
        {
            continue;
        }
        if let InlineDraft::Text {
            text,
            properties,
            style_ref,
        } = inline
        {
            push_text_draft(
                &mut normalized,
                &text,
                properties.as_ref(),
                style_ref.as_deref(),
            );
        } else {
            normalized.push(inline);
        }
    }
    *inlines = normalized;
}

fn push_paragraph(
    paragraphs: &mut Vec<ParagraphDraft>,
    paragraph: ParagraphDraft,
    limits: OdfImportLimits,
) -> Result<(), OdfError> {
    let observed = paragraphs
        .len()
        .checked_add(1)
        .ok_or(OdfError::LimitExceeded {
            limit: "odf_content_paragraphs",
            observed: usize::MAX,
            allowed: limits.max_paragraphs,
        })?;
    enforce("odf_content_paragraphs", observed, limits.max_paragraphs)?;
    paragraphs.push(paragraph);
    Ok(())
}

fn push_paragraph_block(
    paragraphs: &mut Vec<ParagraphDraft>,
    blocks: &mut Vec<BlockDraft>,
    open_tables: &mut [OpenTable],
    open_note: &mut Option<OpenNote>,
    paragraph: ParagraphDraft,
    limits: OdfImportLimits,
) -> Result<(), OdfError> {
    let index = paragraphs.len();
    let mut paragraph = paragraph;
    // Carry an ODF break-after to the next paragraph in the same body flow.
    if open_tables.is_empty()
        && open_note.is_none()
        && let Some(BlockDraft::Paragraph(previous)) = blocks.last()
        && paragraphs[*previous].page_break_after
    {
        paragraph.paragraph_properties.page_break_before = Some(true);
    }
    push_paragraph(paragraphs, paragraph, limits)?;
    push_block_draft(blocks, open_tables, open_note, BlockDraft::Paragraph(index))
}

/// Reads a top-level `text:section` open, returning its `text:style-name`.
#[allow(clippy::too_many_arguments)]
fn start_text_section(
    reader: &NsReader<&[u8]>,
    element: &BytesStart<'_>,
    limits: OdfImportLimits,
    attributes: &mut usize,
    attribute_bytes: &mut usize,
    reporter: &mut Reporter,
) -> Result<Option<String>, OdfError> {
    let mut style_name = None;
    for attribute in element.attributes() {
        let attribute = attribute.map_err(|_| OdfError::MalformedContent)?;
        count_attribute(&attribute, attributes, attribute_bytes, limits)?;
        let (namespace, local) = reader.resolver().resolve_attribute(attribute.key);
        if namespace_kind(&namespace) == NamespaceKind::Text && local.as_ref() == b"style-name" {
            if style_name.is_some() {
                return Err(OdfError::MalformedContent);
            }
            let value = decode_attribute(&attribute)?;
            if !value.is_empty() && value.len() <= 255 {
                style_name = Some(value);
            }
        } else if namespace_kind(&namespace) == NamespaceKind::Text && local.as_ref() == b"name"
            && !decode_attribute(&attribute)?.is_empty() {
            // A section's display name is distinct from its layout style.
        } else if !is_namespace_declaration(&attribute) {
            reporter.report(attribute_feature(reader, &attribute), ModelOutcome::Degraded);
        }
    }
    Ok(style_name)
}

/// Records a pushed top-level paragraph's section context: a master-page
/// switch opens a new-page section run at the paragraph's block index, and a
/// `fo:break-before="column"` style materializes as a leading column-break
/// inline (the model's run-scoped equivalent). Page regions pass
/// `body_flow = false` and keep both effects body-only.
fn record_section_context(
    paragraph: &mut ParagraphDraft,
    blocks: &[BlockDraft],
    open_tables: &[OpenTable],
    open_note: &Option<OpenNote>,
    open_toc: Option<&OpenToc>,
    body_flow: bool,
    current_master: &mut Option<String>,
    section_events: &mut Vec<SectionEvent>,
    inline_nodes: &mut usize,
    limits: OdfImportLimits,
) -> Result<(), OdfError> {
    if !open_tables.is_empty() || open_note.is_some() || open_toc.is_some() {
        return Ok(());
    }
    if let Some(master) = &paragraph.master_page
        && current_master.as_deref() != Some(master.as_str())
    {
        section_events.push(SectionEvent {
            kind: SectionEventKind::MasterPage(master.clone()),
            index: blocks.len(),
        });
        *current_master = Some(master.clone());
    }
    if body_flow && paragraph.column_break_before && paragraph.paragraph_properties.page_break_before != Some(true) {
        paragraph.inlines.insert(0, InlineDraft::ColumnBreak);
        *inline_nodes = checked_increment(*inline_nodes)?;
        enforce(
            "odf_content_inline_nodes",
            *inline_nodes,
            limits.max_inline_nodes,
        )?;
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)]
/// Collects the distinct named character-style references used by `Text` drafts,
/// recursing into inline wrappers (hyperlink/revision) that carry runs.
fn collect_style_refs(inlines: &[InlineDraft], out: &mut BTreeSet<String>) {
    for inline in inlines {
        match inline {
            InlineDraft::Text {
                style_ref: Some(name),
                ..
            } => {
                out.insert(name.clone());
            }
            InlineDraft::Hyperlink { inlines, .. } | InlineDraft::Revision { inlines, .. } => {
                collect_style_refs(inlines, out);
            }
            _ => {}
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn build_document(
    version: OdfVersion,
    paragraphs: &[ParagraphDraft],
    blocks: &[BlockDraft],
    notes: &[NoteDraft],
    bookmarks: &[BookmarkDraft],
    list_styles: &ListStyles,
    list_overrides: &BTreeMap<(usize, u8), u16>,
    drawings: &[DrawingDraft],
    anchored_drawings: &[AnchoredDrawingDraft],
    shapes: &[ShapeDraft],
    groups: &[GroupDraft],
    comments: &[CommentDraft],
    styles: &AutomaticStyles,
    defaults: &DefaultStyles,
    salt: Option<&[u8]>,
    reporter: &mut Reporter,
) -> Result<Document, OdfError> {
    let mut namespace = 0xcbf2_9ce4_8422_2325_u64;
    hash_bytes(&mut namespace, version.as_str().as_bytes());
    // A page region's own namespace (`import_region_flow`); the body passes none,
    // so its ids are byte-for-byte what they were before regions shared this.
    if let Some(salt) = salt {
        hash_bytes(&mut namespace, b"region");
        hash_bytes(&mut namespace, salt);
    }
    for paragraph in paragraphs {
        hash_bytes(&mut namespace, b"p");
        hash_bytes(
            &mut namespace,
            &[paragraph.outline_level.unwrap_or(u8::MAX)],
        );
        if let Some(numbering) = &paragraph.numbering {
            hash_bytes(&mut namespace, b"list");
            hash_bytes(&mut namespace, &numbering.instance.to_le_bytes());
            hash_bytes(&mut namespace, &[numbering.level]);
            if let Some(style_name) = &numbering.style_name {
                hash_bytes(&mut namespace, style_name.as_bytes());
            }
        }
        hash_bytes(
            &mut namespace,
            &[match paragraph.alignment {
                None => u8::MAX,
                Some(Alignment::Start) => 0,
                Some(Alignment::End) => 1,
                Some(Alignment::Center) => 2,
                Some(Alignment::Justify) => 3,
            }],
        );
        for inline in &paragraph.inlines {
            hash_inline_draft(&mut namespace, inline, bookmarks);
        }
    }
    hash_block_drafts(&mut namespace, blocks);
    for note in notes {
        hash_bytes(&mut namespace, b"note");
        hash_bytes(
            &mut namespace,
            match note.kind {
                NoteKind::Footnote => b"footnote".as_slice(),
                NoteKind::Endnote => b"endnote".as_slice(),
            },
        );
        hash_block_drafts(&mut namespace, &note.blocks);
    }
    for comment in comments {
        hash_bytes(&mut namespace, b"comment");
        if let Some(author) = &comment.author {
            hash_bytes(&mut namespace, author.as_bytes());
        }
        if let Some(date) = &comment.date {
            hash_bytes(&mut namespace, date.as_bytes());
        }
        hash_bytes(&mut namespace, comment.body.as_bytes());
    }
    if namespace == 0 {
        namespace = 1;
    }
    let mut ids = IdGenerator::new(namespace);
    let document_id = ids.next_id().map_err(|_| OdfError::InvalidModel)?;
    let mut definitions = Definitions::default();
    let mut list_levels = BTreeMap::<usize, BTreeMap<u8, OdfListLevel>>::new();
    for paragraph in paragraphs {
        let Some(numbering) = &paragraph.numbering else {
            continue;
        };
        let mut resolved = numbering
            .style_name
            .as_ref()
            .and_then(|name| list_styles.get(name))
            .and_then(|levels| levels.get(&numbering.level))
            .cloned()
            .unwrap_or_else(|| {
                let feature = match numbering.style_name.as_ref() {
                    None => "odf.list-style.defaulted",
                    Some(name) if list_styles.contains_key(name) => "odf.list-style.missing-level",
                    Some(_) => "odf.list-style.unresolved",
                };
                reporter.report(feature.into(), ModelOutcome::Degraded);
                OdfListLevel {
                    sync: false,
                    faces: Default::default(),
                    label_style: None,
                    run: None,
                    paragraph: None,
                    suffix: LevelSuffix::Tab,
                    level: numbering.level,
                    num_fmt: NumberFormat::Bullet,
                    lvl_text: "\u{2022}".to_owned(),
                    start: 1,
                }
            });
        if let Some(marker) = &numbering.sync_label {
            resolved.lvl_text.clone_from(marker);
            resolved.num_fmt = NumberFormat::None;
        }
        if let Some(label) = resolved.label_style.take() {
            if let Some(style) = styles.get(&(StyleFamily::Text, label)) {
                let mut run = style.run_properties.clone();
                if let Some(direct) = &resolved.run { merge_run_properties(&mut run, direct); }
                resolved.run = Some(run);
            } else {
                reporter.report("odf.list.label-style".into(), ModelOutcome::Degraded);
            }
        }
        if let Some(previous) = list_levels
            .entry(numbering.instance)
            .or_default()
            .insert(numbering.level, resolved.clone())
            && previous != resolved
        {
            reporter.report(
                "odf.list-style.level-conflict".to_owned(),
                ModelOutcome::Degraded,
            );
        }
    }
    let mut numbering_ids = BTreeMap::new();
    for (instance, levels) in list_levels {
        let abstract_id =
            AbstractNumberingId::new(ids.next_id().map_err(|_| OdfError::InvalidModel)?);
        let instance_id =
            NumberingInstanceId::new(ids.next_id().map_err(|_| OdfError::InvalidModel)?);
        // Per-item start-value restarts map to per-instance level-start overrides,
        // emitted in ascending level order for determinism. A bullet level cannot
        // carry a start-value in the writer, so such an override is dropped with a
        // report rather than silently folded away.
        let mut overrides: Vec<NumberingOverride> = Vec::new();
        for (level, resolved) in &levels {
            let Some(start) = list_overrides.get(&(instance, *level)) else {
                continue;
            };
            if resolved.num_fmt == NumberFormat::Bullet {
                reporter.report("odf.list.item-override".to_owned(), ModelOutcome::Degraded);
                continue;
            }
            overrides.push(NumberingOverride {
                level: *level,
                start: Some(*start),
                definition: None,
            });
        }
        definitions.abstract_numbering.insert(
            abstract_id,
            AbstractNumbering {
                levels: levels
                    .into_values()
                    .map(|level| NumberingLevel {
                        level: level.level,
                        start: level.start,
                        num_fmt: Some(level.num_fmt),
                        lvl_text: Some(level.lvl_text),
                        lvl_jc: Some(LevelJustification::Start),
                        suff: Some(level.suffix),
                        is_lgl: false,
                        paragraph_properties: level.paragraph,
                        run_properties: level.run,
                        style_ref: None,
                        pstyle: None,
                        lvl_restart: None,
                        template_code: None,
                        tentative: false,
                        picture_bullet: None,
                    })
                    .collect(),
                multi_level_type: None,
                num_style_link: None,
                style_link: None,
            },
        );
        definitions.numbering.insert(
            instance_id,
            NumberingInstance {
                abstract_ref: abstract_id,
                overrides,
            },
        );
        numbering_ids.insert(instance, instance_id);
    }
    let mut bookmark_ids = Vec::with_capacity(bookmarks.len());
    for bookmark in bookmarks {
        if bookmark.paired {
            let id = BookmarkId::new(ids.next_id().map_err(|_| OdfError::InvalidModel)?);
            definitions.bookmarks.insert(
                id,
                Bookmark {
                    name: bookmark.name.clone(),
                },
            );
            bookmark_ids.push(Some(id));
        } else {
            bookmark_ids.push(None);
        }
    }
    let mut note_ids = Vec::with_capacity(notes.len());
    for _ in notes {
        note_ids.push(NoteId::new(
            ids.next_id().map_err(|_| OdfError::InvalidModel)?,
        ));
    }
    // One media reference per drawing occurrence; the packaged part is referenced
    // (not embedded), so no image bytes enter the model.
    let mut media_ids = Vec::with_capacity(drawings.len());
    for drawing in drawings {
        let media_id = MediaId::new(ids.next_id().map_err(|_| OdfError::InvalidModel)?);
        definitions.media.insert(
            media_id,
            MediaReference {
                relationship_id: drawing.part_name.clone(),
                media_type: drawing.media_type.clone(),
                part_name: drawing.part_name.clone(),
            },
        );
        media_ids.push(media_id);
    }
    // One media reference per anchored drawing, mirroring the inline path (the part
    // is referenced, not embedded); a parallel id vec resolves the build arm.
    let mut anchored_media_ids = Vec::with_capacity(anchored_drawings.len());
    for drawing in anchored_drawings {
        let media_id = MediaId::new(ids.next_id().map_err(|_| OdfError::InvalidModel)?);
        definitions.media.insert(
            media_id,
            MediaReference {
                relationship_id: drawing.source_href.clone(),
                media_type: drawing.media_type.clone(),
                part_name: drawing.part_name.clone(),
            },
        );
        anchored_media_ids.push(media_id);
    }
    // One media reference per embedded-picture child of a group (recursing into
    // nested groups), minted in the SAME document-order traversal that
    // `build_group_children` consumes them, so each `GroupChild::Picture` resolves to
    // its own part. The reference is inserted into `definitions.media`, so the
    // retained-parts repackaging (which iterates `definitions().media`) covers a
    // group picture exactly like an inline/anchored drawing.
    let mut group_media_ids: Vec<Vec<MediaId>> = Vec::with_capacity(groups.len());
    for group in groups {
        let mut per_group = Vec::new();
        collect_group_picture_media(&group.children, &mut definitions, &mut ids, &mut per_group)?;
        group_media_ids.push(per_group);
    }
    // One comment definition per annotation. The body is a single flattened
    // plain-text paragraph (empty body -> no blocks); the paired range is not
    // modeled, so each anchor is a point `CommentReference`.
    let mut comment_ids = Vec::with_capacity(comments.len());
    for comment in comments {
        let comment_id = CommentId::new(ids.next_id().map_err(|_| OdfError::InvalidModel)?);
        let blocks = if comment.body.is_empty() {
            Vec::new()
        } else {
            let paragraph_id = ids.next_id().map_err(|_| OdfError::InvalidModel)?;
            let run_id = ids.next_id().map_err(|_| OdfError::InvalidModel)?;
            vec![BlockNode::Paragraph(Paragraph {
                id: paragraph_id,
                properties: ParagraphProperties::default().into(),
                inlines: vec![InlineNode::Run(Run {
                    id: run_id,
                    properties: RunProperties::default().into(),
                    text: comment.body.clone(),
                })],
            })]
        };
        definitions.comments.insert(
            comment_id,
            Comment {
                blocks,
                author: comment.author.clone(),
                date: comment.date.clone(),
                ..Comment::default()
            },
        );
        comment_ids.push(comment_id);
    }
    // Character-style identities: for each referenced named text style, mint a
    // `StyleId` and a Character `Style` definition, so a run references it by id
    // instead of carrying the style's flattened properties.
    let mut referenced_styles = BTreeSet::new();
    for paragraph in paragraphs {
        collect_style_refs(&paragraph.inlines, &mut referenced_styles);
    }
    // Paragraph-style identities: mirror the character path for each referenced
    // named paragraph style. Kept in a separate name→id map from the character
    // styles because ODF allows a paragraph and a text style to share a name.
    let mut referenced_paragraph_styles = BTreeSet::new();
    for paragraph in paragraphs {
        if let Some(name) = &paragraph.paragraph_style_ref {
            referenced_paragraph_styles.insert(name.clone());
        }
    }
    // Preserve linked pairs even when only one side occurs in the body.
    for ((family, name), style) in styles {
        if !style.named { continue; }
        // Keep the common style catalog once, including unused definitions
        // available for later edits. Region imports only need reachable styles.
        if salt.is_none() {
            match family {
                StyleFamily::Paragraph => { referenced_paragraph_styles.insert(name.clone()); }
                StyleFamily::Text => { referenced_styles.insert(name.clone()); }
                _ => {}
            }
        }
        let Some(target) = &style.linked_style else { continue; };
        let (paragraph, character) = match family {
            StyleFamily::Text => (target, name),
            StyleFamily::Paragraph => (name, target),
            _ => continue,
        };
        if styles.get(&(StyleFamily::Paragraph, paragraph.clone())).is_some_and(|s| s.named)
            && styles.get(&(StyleFamily::Text, character.clone())).is_some_and(|s| s.named) {
            referenced_paragraph_styles.insert(paragraph.clone());
            referenced_styles.insert(character.clone());
        } else {
            reporter.report("odf.attribute.loext.linked-style-name".into(), ModelOutcome::Degraded);
        }
    }
    // Include styles reached only by pressing Enter after a named paragraph.
    // Allocate their identities first so self-references and cycles resolve.
    let mut paragraph_style_ids = BTreeMap::new();
    while let Some(name) = referenced_paragraph_styles.pop_first() {
        let Some(style) = styles.get(&(StyleFamily::Paragraph, name.clone())).filter(|s| s.named) else {
            reporter.report("odf.attribute.style.next-style-name".into(), ModelOutcome::Degraded);
            continue;
        };
        let id = StyleId::new(ids.next_id().map_err(|_| OdfError::InvalidModel)?);
        paragraph_style_ids.insert(name, id);
        if let Some(next) = &style.next_style {
            if !paragraph_style_ids.contains_key(next) {
                referenced_paragraph_styles.insert(next.clone());
            }
        }
    }
    let mut style_ids: BTreeMap<String, StyleId> = BTreeMap::new();
    for name in &referenced_styles {
        let Some(style) = styles.get(&(StyleFamily::Text, name.clone())).filter(|s| s.named) else {
            continue;
        };
        let style_id = StyleId::new(ids.next_id().map_err(|_| OdfError::InvalidModel)?);
        definitions.styles.insert(
            style_id,
            ModelStyle {
                kind: StyleKind::Character,
                is_default: false,
                name: Some(style.display_name.clone().unwrap_or_else(|| name.clone())),
                aliases: style.display_name.as_ref().map(|_| name.clone()),
                based_on: None,
                next: None,
                link: style.linked_style.as_ref().and_then(|target| paragraph_style_ids.get(target).copied()),
                hidden: false,
                ui_priority: None,
                semi_hidden: false,
                unhide_when_used: false,
                q_format: false,
                locked: false,
                paragraph: None,
                run: Some(style.run_properties.clone()),
                table: None,
                table_row: None,
                table_cell: None,
                conditional: Vec::new(),
                custom_style: false,
            },
        );
        style_ids.insert(name.clone(), style_id);
    }
    for (name, &style_id) in &paragraph_style_ids {
        let style = &styles[&(StyleFamily::Paragraph, name.clone())];
        let paragraph_props = ParagraphProperties {
            alignment: style.alignment,
            ..style.paragraph_properties.clone()
        };
        definitions.styles.insert(
            style_id,
            ModelStyle {
                kind: StyleKind::Paragraph,
                is_default: false,
                name: Some(style.display_name.clone().unwrap_or_else(|| name.clone())),
                aliases: style.display_name.as_ref().map(|_| name.clone()),
                based_on: None,
                next: style.next_style.as_ref().and_then(|next| paragraph_style_ids.get(next).copied()),
                link: style.linked_style.as_ref().and_then(|target| style_ids.get(target).copied()),
                hidden: false,
                ui_priority: None,
                semi_hidden: false,
                unhide_when_used: false,
                q_format: false,
                locked: false,
                paragraph: Some(paragraph_props),
                run: (style.run_properties != RunProperties::default()).then(|| style.run_properties.clone()),
                table: None,
                table_row: None,
                table_cell: None,
                conditional: Vec::new(),
                custom_style: false,
            },
        );

    }
    for (index, note) in notes.iter().enumerate() {
        let blocks = build_blocks(
            &note.blocks,
            paragraphs,
            &mut ids,
            &bookmark_ids,
            &numbering_ids,
            &note_ids,
            &comment_ids,
            &style_ids,
            &paragraph_style_ids,
            &media_ids,
            drawings,
            &anchored_media_ids,
            anchored_drawings,
            shapes,
            groups,
            &group_media_ids,
        )?;
        match note.kind {
            NoteKind::Footnote => {
                definitions
                    .footnotes
                    .insert(note_ids[index], Note { blocks });
            }
            NoteKind::Endnote => {
                definitions
                    .endnotes
                    .insert(note_ids[index], Note { blocks });
            }
        }
    }
    let body = build_blocks(
        blocks,
        paragraphs,
        &mut ids,
        &bookmark_ids,
        &numbering_ids,
        &note_ids,
        &comment_ids,
        &style_ids,
        &paragraph_style_ids,
        &media_ids,
        drawings,
        &anchored_media_ids,
        anchored_drawings,
        shapes,
        groups,
        &group_media_ids,
    )?;
    if let Some(default) = defaults.get(&StyleFamily::Paragraph) {
        definitions.settings.default_tab_stop = default.default_tab_stop;
        definitions.settings.consecutive_hyphen_limit = default.consecutive_hyphen_limit;
        definitions.settings.hyphenation_zone = default.hyphenation_zone;
        definitions.settings.do_not_hyphenate_caps = default.no_cap_hyphenation.unwrap_or(false);
    }
    definitions.settings.auto_hyphenation = defaults.get(&StyleFamily::Text)
        .and_then(|style| style.auto_hyphenation)
        .or_else(|| defaults.get(&StyleFamily::Paragraph).and_then(|style| style.auto_hyphenation))
        .unwrap_or(false);
    if definitions.settings.auto_hyphenation {
        for (_, option) in reporter.hyphenation_options.keys().cloned().collect::<Vec<_>>() {
            reporter.report(format!("odf.hyphenation.{option}"), ModelOutcome::Degraded);
        }
    }
    definitions.document_defaults = build_document_defaults(defaults);
    Document::new(document_id, body, definitions).map_err(|_| OdfError::InvalidModel)
}

/// Converts bounded `style:default-style` properties into the model's
/// document-wide cascade base. Returns `None` when no supported default property
/// is present so an empty defaults bag is never attached.
fn build_document_defaults(defaults: &DefaultStyles) -> Option<DocumentDefaults> {
    let paragraph_default = defaults.get(&StyleFamily::Paragraph);
    let text_default = defaults.get(&StyleFamily::Text);
    let paragraph = paragraph_default
        .map(|style| ParagraphProperties {
            alignment: style.alignment,
            ..style.paragraph_properties.clone()
        })
        .filter(|properties| *properties != ParagraphProperties::default());
    // Default run formatting can come from the paragraph default's text
    // properties (the common producer layout) and/or a text default; the text
    // default takes precedence where both set a field.
    let mut run = RunProperties::default();
    if let Some(style) = paragraph_default {
        merge_run_properties(&mut run, &style.run_properties);
    }
    if let Some(style) = text_default {
        merge_run_properties(&mut run, &style.run_properties);
    }
    let run = Some(run).filter(|properties| *properties != RunProperties::default());
    if paragraph.is_none() && run.is_none() {
        return None;
    }
    Some(DocumentDefaults { paragraph, run })
}

fn hash_block_drafts(hash: &mut u64, blocks: &[BlockDraft]) {
    for block in blocks {
        match block {
            BlockDraft::Paragraph(index) => {
                hash_bytes(hash, b"block-paragraph");
                hash_bytes(hash, &index.to_le_bytes());
            }
            BlockDraft::Table(table) => {
                hash_bytes(hash, b"block-table");
                hash_bytes(hash, &table.columns.to_le_bytes());
                for row in &table.rows {
                    hash_bytes(hash, b"row");
                    hash_bytes(hash, &[u8::from(row.header)]);
                    for slot in &row.slots {
                        match slot {
                            TableSlotDraft::Covered(_) => hash_bytes(hash, b"covered"),
                            TableSlotDraft::Cell(cell) => {
                                hash_bytes(hash, b"cell");
                                hash_bytes(hash, &cell.column_span.to_le_bytes());
                                hash_bytes(hash, &cell.row_span.to_le_bytes());
                                hash_block_drafts(hash, &cell.blocks);
                            }
                        }
                    }
                }
            }
            BlockDraft::Toc(toc) => {
                hash_bytes(hash, b"block-toc");
                if let Some(name) = &toc.name {
                    hash_bytes(hash, name.as_bytes());
                }
                hash_block_drafts(hash, &toc.blocks);
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn build_blocks(
    drafts: &[BlockDraft],
    paragraphs: &[ParagraphDraft],
    ids: &mut IdGenerator,
    bookmark_ids: &[Option<BookmarkId>],
    numbering_ids: &BTreeMap<usize, NumberingInstanceId>,
    note_ids: &[NoteId],
    comment_ids: &[CommentId],
    style_ids: &BTreeMap<String, StyleId>,
    paragraph_style_ids: &BTreeMap<String, StyleId>,
    media_ids: &[MediaId],
    drawings: &[DrawingDraft],
    anchored_media_ids: &[MediaId],
    anchored_drawings: &[AnchoredDrawingDraft],
    shapes: &[ShapeDraft],
    groups: &[GroupDraft],
    group_media_ids: &[Vec<MediaId>],
) -> Result<Vec<BlockNode>, OdfError> {
    let mut blocks = Vec::with_capacity(drafts.len());
    for draft in drafts {
        blocks.push(match draft {
            BlockDraft::Paragraph(index) => BlockNode::Paragraph(build_paragraph(
                paragraphs.get(*index).ok_or(OdfError::InvalidModel)?,
                ids,
                bookmark_ids,
                numbering_ids,
                note_ids,
                comment_ids,
                style_ids,
                paragraph_style_ids,
                media_ids,
                drawings,
                anchored_media_ids,
                anchored_drawings,
                shapes,
                groups,
                group_media_ids,
            )?),
            BlockDraft::Table(table) => BlockNode::Table(Box::new(build_table(
                table,
                paragraphs,
                ids,
                bookmark_ids,
                numbering_ids,
                note_ids,
                comment_ids,
                style_ids,
                paragraph_style_ids,
                media_ids,
                drawings,
                anchored_media_ids,
                anchored_drawings,
                shapes,
                groups,
                group_media_ids,
            )?)),
            BlockDraft::Toc(toc) => {
                let id = ids.next_id().map_err(|_| OdfError::InvalidModel)?;
                let inner = build_blocks(
                    &toc.blocks,
                    paragraphs,
                    ids,
                    bookmark_ids,
                    numbering_ids,
                    note_ids,
                    comment_ids,
                    style_ids,
                    paragraph_style_ids,
                    media_ids,
                    drawings,
                    anchored_media_ids,
                    anchored_drawings,
                    shapes,
                    groups,
                    group_media_ids,
                )?;
                // A TOC with no captured entries is dropped at import (the model
                // rejects an empty content control), so `inner` is non-empty here.
                BlockNode::Sdt(Box::new(BlockSdt {
                    id,
                    properties: SdtProperties {
                        control_kind: Some(SdtControlKind::BuildingBlockGallery),
                        gallery: Some("Table of Contents".to_owned()),
                        category: Some("General".to_owned()),
                        tag: toc.name.clone(),
                        ..SdtProperties::default()
                    },
                    blocks: inner,
                }))
            }
        });
    }
    Ok(blocks)
}

#[allow(clippy::too_many_arguments)]
fn build_paragraph(
    draft: &ParagraphDraft,
    ids: &mut IdGenerator,
    bookmark_ids: &[Option<BookmarkId>],
    numbering_ids: &BTreeMap<usize, NumberingInstanceId>,
    note_ids: &[NoteId],
    comment_ids: &[CommentId],
    style_ids: &BTreeMap<String, StyleId>,
    paragraph_style_ids: &BTreeMap<String, StyleId>,
    media_ids: &[MediaId],
    drawings: &[DrawingDraft],
    anchored_media_ids: &[MediaId],
    anchored_drawings: &[AnchoredDrawingDraft],
    shapes: &[ShapeDraft],
    groups: &[GroupDraft],
    group_media_ids: &[Vec<MediaId>],
) -> Result<Paragraph, OdfError> {
    let id = ids.next_id().map_err(|_| OdfError::InvalidModel)?;
    let mut properties = ParagraphProperties {
        outline_level: draft.outline_level,
        alignment: draft.alignment,
        numbering: draft.numbering.as_ref().map(|numbering| NumberingRef {
            instance: numbering_ids[&numbering.instance],
            level: numbering.level,
        }),
        // A named paragraph style is referenced by id; its resolved properties
        // live on the `Style` definition, not flattened here.
        style_ref: draft
            .paragraph_style_ref
            .as_ref()
            .and_then(|name| paragraph_style_ids.get(name).copied()),
        // Carry the supported paragraph-formatting subset resolved from the
        // paragraph's (automatic) style; the fields above are set explicitly on top.
        ..draft.paragraph_properties.clone()
    };
    // Only a standalone image can use paragraph insets without shifting adjacent text.
    if let [InlineDraft::Drawing(index)] = draft.inlines.as_slice()
        && let Some(image) = drawings.get(*index)
        && image.horizontal_margins != [0, 0]
    {
        // The trailing exclusion zone may extend past the line. Reserving
        // both edges makes a wide image wrap onto a second, empty line.
        let indent = properties.indentation.get_or_insert_with(Default::default);
        let [left, right] = image.horizontal_margins;
        let (slot, margin) = match properties.alignment {
            Some(Alignment::End) => (&mut indent.end_twips, right),
            Some(Alignment::Center) if right > left => (&mut indent.end_twips, right - left),
            Some(Alignment::Center) => (&mut indent.start_twips, left - right),
            _ => (&mut indent.start_twips, left),
        };
        if margin > 0 {
            *slot = Some(slot.unwrap_or_default().saturating_add(margin).min(31_680));
        }
    }
    Ok(Paragraph {
        id,
        properties: properties.into(),
        inlines: build_inlines(
            &draft.inlines,
            ids,
            bookmark_ids,
            note_ids,
            comment_ids,
            style_ids,
            media_ids,
            drawings,
            anchored_media_ids,
            anchored_drawings,
            shapes,
            groups,
            group_media_ids,
        )?,
    })
}

fn build_empty_paragraph(ids: &mut IdGenerator) -> Result<BlockNode, OdfError> {
    Ok(BlockNode::Paragraph(Paragraph {
        id: ids.next_id().map_err(|_| OdfError::InvalidModel)?,
        properties: ParagraphProperties::default().into(),
        inlines: Vec::new(),
    }))
}

#[allow(clippy::too_many_arguments)]
fn build_table(
    draft: &TableDraft,
    paragraphs: &[ParagraphDraft],
    ids: &mut IdGenerator,
    bookmark_ids: &[Option<BookmarkId>],
    numbering_ids: &BTreeMap<usize, NumberingInstanceId>,
    note_ids: &[NoteId],
    comment_ids: &[CommentId],
    style_ids: &BTreeMap<String, StyleId>,
    paragraph_style_ids: &BTreeMap<String, StyleId>,
    media_ids: &[MediaId],
    drawings: &[DrawingDraft],
    anchored_media_ids: &[MediaId],
    anchored_drawings: &[AnchoredDrawingDraft],
    shapes: &[ShapeDraft],
    groups: &[GroupDraft],
    group_media_ids: &[Vec<MediaId>],
) -> Result<Table, OdfError> {
    let owners = table_owners(draft)?;
    let id = ids.next_id().map_err(|_| OdfError::InvalidModel)?;
    let mut rows = Vec::with_capacity(draft.rows.len());
    for (row_index, row) in draft.rows.iter().enumerate() {
        let row_id = ids.next_id().map_err(|_| OdfError::InvalidModel)?;
        let mut cells = Vec::new();
        for (column_index, slot) in row.slots.iter().enumerate() {
            match slot {
                TableSlotDraft::Cell(cell) => {
                    let mut blocks = build_blocks(
                        &cell.blocks,
                        paragraphs,
                        ids,
                        bookmark_ids,
                        numbering_ids,
                        note_ids,
                        comment_ids,
                        style_ids,
                        paragraph_style_ids,
                        media_ids,
                        drawings,
                        anchored_media_ids,
                        anchored_drawings,
                        shapes,
                        groups,
                        group_media_ids,
                    )?;
                    if blocks.is_empty() {
                        blocks.push(build_empty_paragraph(ids)?);
                    }
                    cells.push(TableCell {
                        id: ids.next_id().map_err(|_| OdfError::InvalidModel)?,
                        properties: TableCellProperties {
                            grid_span: (cell.column_span > 1).then_some(cell.column_span),
                            vertical_merge: (cell.row_span > 1).then_some(VerticalMerge::Restart),
                            shading: Shading {
                                fill: cell.shading_fill,
                                ..Shading::default()
                            },
                            vertical_alignment: cell.vertical_alignment,
                            borders: cell.borders.clone(),
                            margins: cell.margins,
                            ..TableCellProperties::default()
                        },
                        blocks,
                    });
                }
                TableSlotDraft::Covered(_) => {
                    let (anchor_row, anchor_column) = owners
                        .get(&(row_index, column_index))
                        .copied()
                        .ok_or(OdfError::InvalidModel)?;
                    if row_index > anchor_row && column_index == anchor_column {
                        let anchor = match draft.rows[anchor_row].slots.get(anchor_column) {
                            Some(TableSlotDraft::Cell(cell)) => cell,
                            _ => return Err(OdfError::InvalidModel),
                        };
                        cells.push(TableCell {
                            id: ids.next_id().map_err(|_| OdfError::InvalidModel)?,
                            properties: TableCellProperties {
                                grid_span: (anchor.column_span > 1).then_some(anchor.column_span),
                                vertical_merge: Some(VerticalMerge::Continue),
                                ..TableCellProperties::default()
                            },
                            blocks: vec![build_empty_paragraph(ids)?],
                        });
                    }
                }
            }
        }
        if cells.is_empty() {
            return Err(OdfError::InvalidModel);
        }
        rows.push(TableRow {
            id: row_id,
            properties: TableRowProperties {
                header: row.header,
                height: row.height,
                ..TableRowProperties::default()
            },
            cells,
        });
    }
    Ok(Table {
        id,
        grid: (0..draft.columns)
            .map(|index| GridColumn {
                width_twips: draft.column_widths.get(index).copied().flatten(),
            })
            .collect(),
        grid_change: None,
        properties: TableProperties {
            caption: draft.name.clone(),
            alignment: draft.alignment,
            indent_twips: draft.indent_twips,
            width: draft.width,
            ..TableProperties::default()
        },
        rows,
    })
}

fn table_owners(table: &TableDraft) -> Result<TableOwners, OdfError> {
    let mut owners = BTreeMap::new();
    for (row_index, row) in table.rows.iter().enumerate() {
        for (column_index, slot) in row.slots.iter().enumerate() {
            let TableSlotDraft::Cell(cell) = slot else {
                continue;
            };
            let row_end = row_index
                .checked_add(cell.row_span as usize)
                .ok_or(OdfError::InvalidModel)?;
            let column_end = column_index
                .checked_add(cell.column_span as usize)
                .ok_or(OdfError::InvalidModel)?;
            for covered_row in row_index..row_end {
                for covered_column in column_index..column_end {
                    owners.insert((covered_row, covered_column), (row_index, column_index));
                }
            }
        }
    }
    Ok(owners)
}

fn hash_inline_draft(hash: &mut u64, inline: &InlineDraft, bookmarks: &[BookmarkDraft]) {
    match inline {
        InlineDraft::Text {
            text,
            properties,
            style_ref,
        } => {
            hash_bytes(hash, b"t");
            hash_bytes(hash, text.as_bytes());
            hash_run_properties(hash, properties.as_ref());
            if let Some(style_ref) = style_ref {
                hash_bytes(hash, style_ref.as_bytes());
            }
        }
        InlineDraft::Tab => hash_bytes(hash, b"tab"),
        InlineDraft::LineBreak => hash_bytes(hash, b"br"),
        InlineDraft::ColumnBreak => hash_bytes(hash, b"brc"),
        InlineDraft::Hyperlink { target, inlines } => {
            hash_bytes(hash, b"link");
            match target {
                HyperlinkTarget::External(target) => {
                    hash_bytes(hash, b"external");
                    hash_bytes(hash, target.url.as_bytes());
                }
                HyperlinkTarget::Internal(target) => {
                    hash_bytes(hash, b"internal");
                    hash_bytes(hash, target.anchor.as_bytes());
                }
            }
            for inline in inlines {
                hash_inline_draft(hash, inline, bookmarks);
            }
        }
        InlineDraft::BookmarkStart(index) | InlineDraft::BookmarkEnd(index) => {
            if bookmarks
                .get(*index)
                .is_some_and(|bookmark| bookmark.paired)
            {
                hash_bytes(
                    hash,
                    if matches!(inline, InlineDraft::BookmarkStart(_)) {
                        b"bookmark-start".as_slice()
                    } else {
                        b"bookmark-end".as_slice()
                    },
                );
                hash_bytes(hash, bookmarks[*index].name.as_bytes());
            }
        }
        InlineDraft::NoteReference { index, kind } => {
            hash_bytes(hash, b"note-reference");
            hash_bytes(hash, &index.to_le_bytes());
            hash_bytes(
                hash,
                match kind {
                    NoteKind::Footnote => b"footnote".as_slice(),
                    NoteKind::Endnote => b"endnote".as_slice(),
                },
            );
        }
        InlineDraft::Drawing(index) => {
            hash_bytes(hash, b"drawing");
            hash_bytes(hash, &index.to_le_bytes());
        }
        InlineDraft::AnchoredDrawing(index) => {
            hash_bytes(hash, b"anchored-drawing");
            hash_bytes(hash, &index.to_le_bytes());
        }
        InlineDraft::Shape(index) => {
            hash_bytes(hash, b"shape");
            hash_bytes(hash, &index.to_le_bytes());
        }
        InlineDraft::Group(index) => {
            hash_bytes(hash, b"group");
            hash_bytes(hash, &index.to_le_bytes());
        }
        InlineDraft::Field(kind) => {
            hash_bytes(hash, b"field");
            hash_bytes(hash, field_instruction(kind).as_bytes());
        }
        InlineDraft::CommentReference(index) => {
            hash_bytes(hash, b"comment-reference");
            hash_bytes(hash, &index.to_le_bytes());
        }
        InlineDraft::TextBox { body, extent, .. } => {
            hash_bytes(hash, b"text-box");
            hash_bytes(hash, body.as_bytes());
            if let Some((width, height)) = extent {
                hash_bytes(hash, &width.to_le_bytes());
                hash_bytes(hash, &height.to_le_bytes());
            }
        }
        InlineDraft::FormField(control) => {
            hash_bytes(hash, b"form-field");
            if let Some(name) = &control.name {
                hash_bytes(hash, name.as_bytes());
            }
            match &control.kind {
                FormControlKind::Text => hash_bytes(hash, b"text"),
                FormControlKind::CheckBox { checked } => {
                    hash_bytes(hash, b"checkbox");
                    hash_bytes(hash, &[u8::from(checked.unwrap_or(false))]);
                }
                FormControlKind::DropDown { entries } => {
                    hash_bytes(hash, b"dropdown");
                    for entry in entries {
                        hash_bytes(hash, entry.as_bytes());
                    }
                }
            }
        }
        InlineDraft::Revision {
            kind,
            author,
            date,
            revision_id,
            inlines,
        } => {
            hash_bytes(hash, b"revision");
            hash_bytes(
                hash,
                match kind {
                    RevisionKind::Insertion => b"ins".as_slice(),
                    RevisionKind::Deletion => b"del".as_slice(),
                    RevisionKind::MoveFrom => b"mvf".as_slice(),
                    RevisionKind::MoveTo => b"mvt".as_slice(),
                },
            );
            for value in [author, date, revision_id].into_iter().flatten() {
                hash_bytes(hash, value.as_bytes());
            }
            for inline in inlines {
                hash_inline_draft(hash, inline, bookmarks);
            }
        }
    }
}

fn hash_run_properties(hash: &mut u64, properties: &RunProperties) {
    for value in [
        properties.bold,
        properties.italic,
        properties.underline,
        properties.strike,
    ] {
        hash_bytes(
            hash,
            &[match value {
                None => u8::MAX,
                Some(false) => 0,
                Some(true) => 1,
            }],
        );
    }
    match properties.color {
        Some(Color::Rgb(color)) => hash_bytes(hash, &[color.r, color.g, color.b]),
        _ => hash_bytes(hash, b"no-rgb"),
    }
    hash_bytes(
        hash,
        &properties
            .size_half_points
            .unwrap_or(u32::MAX)
            .to_le_bytes(),
    );
}

/// Mints one [`MediaReference`] per embedded-picture child of `drafts` (recursing
/// into nested groups in document order), inserting each into `definitions.media`
/// and appending its [`MediaId`] to `out`. The traversal order matches
/// [`build_group_children`]'s picture consumption exactly (pre-order, children in
/// document order, a nested group's pictures before its later siblings), so the
/// `out` slice aligns positionally with that build's cursor.
fn collect_group_picture_media(
    drafts: &[GroupChildDraft],
    definitions: &mut Definitions,
    ids: &mut IdGenerator,
    out: &mut Vec<MediaId>,
) -> Result<(), OdfError> {
    for child in drafts {
        match child {
            GroupChildDraft::Picture(picture) => {
                let media_id = MediaId::new(ids.next_id().map_err(|_| OdfError::InvalidModel)?);
                definitions.media.insert(
                    media_id,
                    MediaReference {
                        relationship_id: picture.part_name.clone(),
                        media_type: picture.media_type.clone(),
                        part_name: picture.part_name.clone(),
                    },
                );
                out.push(media_id);
            }
            GroupChildDraft::Group(nested) => {
                collect_group_picture_media(nested, definitions, ids, out)?;
            }
            GroupChildDraft::Shape(_) => {}
        }
    }
    Ok(())
}

/// Builds the model [`GroupChild`]s for one group level from its (absolute-coord)
/// drafts, expressing each in the coordinate space whose origin is `(base_x, base_y)`
/// — the min corner of the ENCLOSING group's bounding box. A leaf shape becomes a
/// [`GroupChild::Shape`] at `abs - base`; a picture becomes a [`GroupChild::Picture`]
/// at `abs - base`, sized by its own extent, resolving its media from `media` in
/// document order via `media_cursor`. A nested group becomes a
/// [`GroupChild::Group`] with `anchor: None`, positioned by an identity transform:
/// `offset = nmin - base`, `extent = child_extent = nmin..nmax`, `child_offset = 0`;
/// its own children recurse with `base = nmin`, so a descendant's exported absolute
/// coordinate telescopes back to `base + (nmin - base) + (abs - nmin) = abs`. Ids are
/// allocated in document order (parent before its children), matching the flat path's
/// per-shape allocation so a flat group's model is unchanged. `media` is the group's
/// pre-minted picture ids (see [`collect_group_picture_media`]); `media_cursor` is the
/// running index into it, shared across the nested recursion so pictures resolve in
/// the same traversal order they were minted.
fn build_group_children(
    drafts: &[GroupChildDraft],
    base_x: i64,
    base_y: i64,
    ids: &mut IdGenerator,
    media: &[MediaId],
    media_cursor: &mut usize,
) -> Result<Vec<GroupChild>, OdfError> {
    let mut children = Vec::with_capacity(drafts.len());
    for child in drafts {
        match child {
            GroupChildDraft::Shape(shape) => {
                let child_id = ids.next_id().map_err(|_| OdfError::InvalidModel)?;
                children.push(GroupChild::Shape(GroupShape {
                    // ODF links a frame with `draw:a`, not `a:hlinkClick`;
                    // that is a separate row.
                    hyperlink: None,
                    id: child_id,
                    offset: PointEmu {
                        x_emu: shape.abs_x_emu - base_x,
                        y_emu: shape.abs_y_emu - base_y,
                    },
                    extent: Extent {
                        width_emu: shape.width_emu,
                        height_emu: shape.height_emu,
                    },
                    geometry: shape.geometry,
                    preset: None,
                    adjustments: Vec::new(),
                    path: shape.path.clone(),
                    fill: shape.fill.clone(),
                    stroke: shape.stroke.map(|stroke| ShapeStroke {
                        color: with_opacity(stroke.color, stroke.opacity),
                        width_emu: stroke.width_emu,
                        dash: stroke.dash,
                        // Arrowhead decorations are not resolved from ODF this
                        // increment (no round-tripping preset-marker form).
                        head_end: None,
                        tail_end: None,
                    }),
                    flip_h: shape.flip_h,
                    flip_v: shape.flip_v,
                    rotation: None,
                    shadow: shape.shadow,
                }));
            }
            GroupChildDraft::Picture(picture) => {
                let child_id = ids.next_id().map_err(|_| OdfError::InvalidModel)?;
                // Resolve this picture's pre-minted media id (document-order cursor).
                let media_id = *media.get(*media_cursor).ok_or(OdfError::InvalidModel)?;
                *media_cursor += 1;
                children.push(GroupChild::Picture(GroupPicture {
                    // ODF links a frame with `draw:a`, not `a:hlinkClick`;
                    // that is a separate row.
                    hyperlink: None,
                    opacity: picture.opacity,
                    id: child_id,
                    media: media_id,
                    offset: PointEmu {
                        x_emu: picture.abs_x_emu - base_x,
                        y_emu: picture.abs_y_emu - base_y,
                    },
                    extent: Extent {
                        width_emu: picture.width_emu,
                        height_emu: picture.height_emu,
                    },
                    descr: picture.descr.clone(),
                    crop: None,
                    border: picture.border.map(picture_border),
                    flip_h: picture.flip_h,
                    flip_v: picture.flip_v,
                    rotation: None,
                }));
            }
            GroupChildDraft::Group(nested) => {
                // The nested group's own box = the union of ITS descendants (absolute).
                let (nmin_x, nmin_y, nmax_x, nmax_y) =
                    group_children_bbox(nested).ok_or(OdfError::InvalidModel)?;
                let nested_extent = Extent {
                    width_emu: nmax_x - nmin_x,
                    height_emu: nmax_y - nmin_y,
                };
                let group_id = ids.next_id().map_err(|_| OdfError::InvalidModel)?;
                let nested_children =
                    build_group_children(nested, nmin_x, nmin_y, ids, media, media_cursor)?;
                children.push(GroupChild::Group(Box::new(WordprocessingGroup {
                    hyperlink: None,
                    id: group_id,
                    anchor: None,
                    relative_height: None,
                    extent: nested_extent,
                    transform: GroupTransform {
                        offset: PointEmu {
                            x_emu: nmin_x - base_x,
                            y_emu: nmin_y - base_y,
                        },
                        extent: nested_extent,
                        child_offset: PointEmu { x_emu: 0, y_emu: 0 },
                        child_extent: nested_extent,
                        flip_h: false,
                        flip_v: false,
                        rotation: None,
                    },
                    children: nested_children,
                })));
            }
        }
    }
    Ok(children)
}

#[allow(clippy::too_many_arguments)]
fn build_inlines(
    drafts: &[InlineDraft],
    ids: &mut IdGenerator,
    bookmark_ids: &[Option<BookmarkId>],
    note_ids: &[NoteId],
    comment_ids: &[CommentId],
    style_ids: &BTreeMap<String, StyleId>,
    media_ids: &[MediaId],
    drawings: &[DrawingDraft],
    anchored_media_ids: &[MediaId],
    anchored_drawings: &[AnchoredDrawingDraft],
    shapes: &[ShapeDraft],
    groups: &[GroupDraft],
    group_media_ids: &[Vec<MediaId>],
) -> Result<Vec<InlineNode>, OdfError> {
    let mut inlines = Vec::with_capacity(drafts.len());
    for draft in drafts {
        let bookmark = match draft {
            InlineDraft::BookmarkStart(index) | InlineDraft::BookmarkEnd(index) => {
                bookmark_ids.get(*index).copied().flatten()
            }
            _ => None,
        };
        if matches!(
            draft,
            InlineDraft::BookmarkStart(_) | InlineDraft::BookmarkEnd(_)
        ) && bookmark.is_none()
        {
            continue;
        }
        let id = ids.next_id().map_err(|_| OdfError::InvalidModel)?;
        inlines.push(match draft {
            InlineDraft::Text {
                text,
                properties,
                style_ref,
            } => {
                let mut properties = properties.as_ref().clone();
                if let Some(name) = style_ref {
                    properties.style_ref = style_ids.get(name).copied();
                }
                InlineNode::Run(Run {
                    id,
                    properties: properties.into(),
                    text: text.clone(),
                })
            }
            InlineDraft::Tab => InlineNode::Tab(Tab { id }),
            InlineDraft::LineBreak => InlineNode::Break(Break {
                id,
                kind: BreakKind::Line,
            }),
            InlineDraft::ColumnBreak => InlineNode::Break(Break {
                id,
                kind: BreakKind::Column,
            }),
            InlineDraft::Hyperlink {
                target,
                inlines: children,
            } => InlineNode::Hyperlink(Box::new(Hyperlink {
                id,
                target: target.clone(),
                tooltip: None,
                inlines: build_inlines(
                    children,
                    ids,
                    bookmark_ids,
                    note_ids,
                    comment_ids,
                    style_ids,
                    media_ids,
                    drawings,
                    anchored_media_ids,
                    anchored_drawings,
                    shapes,
                    groups,
                    group_media_ids,
                )?,
                history: false,
            })),
            InlineDraft::BookmarkStart(_) => InlineNode::BookmarkStart(BookmarkStart {
                id,
                bookmark: bookmark.ok_or(OdfError::InvalidModel)?,
            }),
            InlineDraft::BookmarkEnd(_) => InlineNode::BookmarkEnd(BookmarkEnd {
                id,
                bookmark: bookmark.ok_or(OdfError::InvalidModel)?,
            }),
            InlineDraft::NoteReference { index, kind } => {
                InlineNode::NoteReference(NoteReference {
                    id,
                    kind: *kind,
                    note: *note_ids.get(*index).ok_or(OdfError::InvalidModel)?,
                })
            }
            InlineDraft::Drawing(index) => {
                let media = *media_ids.get(*index).ok_or(OdfError::InvalidModel)?;
                let draft = drawings.get(*index).ok_or(OdfError::InvalidModel)?;
                let extent = match (draft.width_emu, draft.height_emu) {
                    (Some(width_emu), Some(height_emu)) => Some(Extent {
                        width_emu,
                        height_emu,
                    }),
                    _ => None,
                };
                InlineNode::Drawing(Box::new(Drawing {
                    // ODF links a frame with `draw:a`; see above.
                    hyperlink: None,
                    opacity: draft.opacity,
                    id,
                    media,
                    extent,
                    descr: draft.descr.clone(),
                    crop: draft.crop,
                    border: draft.border.map(picture_border),
                    flip_h: draft.flip_h,
                    flip_v: draft.flip_v,
                    rotation: None,
                }))
            }
            InlineDraft::AnchoredDrawing(index) => {
                let media = *anchored_media_ids
                    .get(*index)
                    .ok_or(OdfError::InvalidModel)?;
                let draft = anchored_drawings
                    .get(*index)
                    .ok_or(OdfError::InvalidModel)?;
                InlineNode::AnchoredDrawing(Box::new(AnchoredDrawing {
                    // ODF links a frame with `draw:a`; see above.
                    hyperlink: None,
                    opacity: draft.opacity,
                    id,
                    media,
                    extent: Extent {
                        width_emu: draft.width_emu,
                        height_emu: draft.height_emu,
                    },
                    // Offset or alignment positioning (from the graphic style) plus
                    // wrap + exclusion distances; the contour and the picture
                    // transforms are deferred (defaults).
                    anchor: DrawingAnchor {
                        horizontal: AnchorHorizontal {
                            relative_from: draft.horizontal_rel,
                            position: match draft.horizontal_align {
                                Some(align) => HorizontalPosition::Align(align),
                                None => HorizontalPosition::Offset(draft.horizontal_offset_emu),
                            },
                        },
                        vertical: AnchorVertical {
                            relative_from: draft.vertical_rel,
                            position: match draft.vertical_align {
                                Some(align) => VerticalPosition::Align(align),
                                None => VerticalPosition::Offset(draft.vertical_offset_emu),
                            },
                        },
                        wrap: draft.wrap,
                        wrap_text: draft.wrap_side,
                        wrap_distances: WrapDistances {
                            top_emu: draft.wrap_top_emu,
                            bottom_emu: draft.wrap_bottom_emu,
                            start_emu: draft.wrap_start_emu,
                            end_emu: draft.wrap_end_emu,
                        },
                        wrap_polygon: None,
                        behind_doc: draft.behind_doc,
                        allow_overlap: draft.allow_overlap,
                    },
                    descr: draft.descr.clone(),
                    relative_height: draft.relative_height,
                    crop: draft.crop,
                    border: draft.border.map(picture_border),
                    flip_h: draft.flip_h,
                    flip_v: draft.flip_v,
                    rotation: draft.rotation,
                }))
            }
            InlineDraft::Shape(index) => {
                let draft = shapes.get(*index).ok_or(OdfError::InvalidModel)?;
                let extent = Extent {
                    width_emu: draft.width_emu,
                    height_emu: draft.height_emu,
                };
                // A standalone anchored shape is modeled as a single-child group
                // (mirroring the DOCX group-of-one), the shape filling the group box
                // at origin. `id` is the group's; the shape gets its own id.
                let shape_id = ids.next_id().map_err(|_| OdfError::InvalidModel)?;
                InlineNode::Group(Box::new(WordprocessingGroup {
                    hyperlink: None,
                    id,
                    anchor: Some(DrawingAnchor {
                        horizontal: AnchorHorizontal {
                            relative_from: draft.horizontal_rel,
                            position: HorizontalPosition::Offset(draft.horizontal_offset_emu),
                        },
                        vertical: AnchorVertical {
                            relative_from: draft.vertical_rel,
                            position: VerticalPosition::Offset(draft.vertical_offset_emu),
                        },
                        wrap: draft.wrap,
                        wrap_text: draft.wrap_side,
                        wrap_distances: WrapDistances::default(),
                        wrap_polygon: None,
                        behind_doc: draft.behind_doc,
                        allow_overlap: draft.allow_overlap,
                    }),
                    relative_height: draft.relative_height,
                    extent,
                    transform: GroupTransform {
                        offset: PointEmu { x_emu: 0, y_emu: 0 },
                        extent,
                        child_offset: PointEmu { x_emu: 0, y_emu: 0 },
                        child_extent: extent,
                        flip_h: false,
                        flip_v: false,
                        rotation: None,
                    },
                    children: vec![GroupChild::Shape(GroupShape {
                        // ODF links a frame with `draw:a`; see above.
                        hyperlink: None,
                        id: shape_id,
                        offset: PointEmu { x_emu: 0, y_emu: 0 },
                        extent,
                        geometry: draft.geometry,
                        preset: None,
                        adjustments: Vec::new(),
                        path: None,
                        fill: draft.fill.clone(),
                        stroke: draft.stroke.map(|stroke| ShapeStroke {
                            color: with_opacity(stroke.color, stroke.opacity),
                            width_emu: stroke.width_emu,
                            dash: stroke.dash,
                            // Arrowhead decorations are not resolved from ODF this
                            // increment (no round-tripping preset-marker form).
                            head_end: None,
                            tail_end: None,
                        }),
                        flip_h: draft.flip_h,
                        flip_v: draft.flip_v,
                        rotation: None,
                        shadow: draft.shadow,
                    })],
                }))
            }
            InlineDraft::Group(index) => {
                let draft = groups.get(*index).ok_or(OdfError::InvalidModel)?;
                // Descendants carry absolute positions; reduce to the union bbox over
                // ALL descendants (nested groups included) so the top-level anchor sits
                // at the min corner and every child at a group-relative offset. The
                // identity outer transform reproduces the exact absolute positions on
                // export; each nested group is positioned by its own transform.
                let (min_x, min_y, max_x, max_y) =
                    group_children_bbox(&draft.children).ok_or(OdfError::InvalidModel)?;
                let extent = Extent {
                    width_emu: max_x - min_x,
                    height_emu: max_y - min_y,
                };
                // The group's pre-minted picture media ids, consumed in document order
                // by `build_group_children` (see `collect_group_picture_media`).
                let picture_media = group_media_ids.get(*index).ok_or(OdfError::InvalidModel)?;
                let mut media_cursor = 0_usize;
                let children = build_group_children(
                    &draft.children,
                    min_x,
                    min_y,
                    ids,
                    picture_media,
                    &mut media_cursor,
                )?;
                InlineNode::Group(Box::new(WordprocessingGroup {
                    hyperlink: None,
                    id,
                    anchor: Some(DrawingAnchor {
                        horizontal: AnchorHorizontal {
                            relative_from: draft.horizontal_rel,
                            position: HorizontalPosition::Offset(min_x),
                        },
                        vertical: AnchorVertical {
                            relative_from: draft.vertical_rel,
                            position: VerticalPosition::Offset(min_y),
                        },
                        wrap: draft.wrap,
                        wrap_text: draft.wrap_side,
                        wrap_distances: WrapDistances::default(),
                        wrap_polygon: None,
                        behind_doc: draft.behind_doc,
                        allow_overlap: draft.allow_overlap,
                    }),
                    relative_height: draft.relative_height,
                    extent,
                    transform: GroupTransform {
                        offset: PointEmu { x_emu: 0, y_emu: 0 },
                        extent,
                        child_offset: PointEmu { x_emu: 0, y_emu: 0 },
                        child_extent: extent,
                        flip_h: false,
                        flip_v: false,
                        rotation: None,
                    },
                    children,
                }))
            }
            // ODF has no counterpart to `w:fldLock` / `w:dirty`, so an
            // imported ODF field is neither locked nor dirty.
            InlineDraft::Field(kind) => InlineNode::Field(Box::new(Field {
                id,
                instruction: field_instruction(kind),
                kind: kind.clone(),
                inlines: Vec::new(),
                form: None,
                update: FieldUpdateState::default(),
            })),
            InlineDraft::CommentReference(index) => {
                InlineNode::CommentReference(CommentReference {
                    id,
                    comment: *comment_ids.get(*index).ok_or(OdfError::InvalidModel)?,
                })
            }
            InlineDraft::TextBox { body, extent, appearance } => {
                // A single flattened paragraph; an empty body still needs a
                // non-empty blocks vec (the model rejects an empty text box).
                let paragraph_id = ids.next_id().map_err(|_| OdfError::InvalidModel)?;
                let inlines = if body.is_empty() {
                    Vec::new()
                } else {
                    let run_id = ids.next_id().map_err(|_| OdfError::InvalidModel)?;
                    vec![InlineNode::Run(Run {
                        id: run_id,
                        properties: RunProperties::default().into(),
                        text: body.clone(),
                    })]
                };
                InlineNode::TextBox(Box::new(TextBox {
                    hyperlink: None,
                    id,
                    anchor: None,
                    relative_height: None,
                    extent: extent.map(|(width_emu, height_emu)| Extent {
                        width_emu,
                        height_emu,
                    }),
                    fill: appearance.fill.clone(),
                    border: appearance.border.map(picture_border),
                    body_properties: appearance.properties.clone(),
                    blocks: vec![BlockNode::Paragraph(Paragraph {
                        id: paragraph_id,
                        properties: ParagraphProperties {
                            alignment: appearance.alignment,
                            ..ParagraphProperties::default()
                        }.into(),
                        inlines,
                    })],
                    shadow: appearance.shadow,
                }))
            }
            InlineDraft::FormField(control) => {
                let (instruction, kind) = match &control.kind {
                    FormControlKind::Text => (
                        "FORMTEXT",
                        FormFieldKind::TextInput(FormTextInput::default()),
                    ),
                    FormControlKind::CheckBox { checked } => (
                        "FORMCHECKBOX",
                        FormFieldKind::CheckBox(FormCheckBox {
                            size: None,
                            default: None,
                            checked: *checked,
                        }),
                    ),
                    FormControlKind::DropDown { entries } => (
                        "FORMDROPDOWN",
                        FormFieldKind::DropDown(FormDropDown {
                            result: None,
                            entries: entries.clone(),
                        }),
                    ),
                };
                InlineNode::Field(Box::new(Field {
                    id,
                    instruction: instruction.to_owned(),
                    kind: FieldKind::Other {
                        keyword: instruction.to_owned(),
                    },
                    inlines: Vec::new(),
                    update: FieldUpdateState::default(),
                    form: Some(FormFieldData {
                        name: control.name.clone(),
                        enabled: None,
                        calc_on_exit: None,
                        help_text: None,
                        status_text: None,
                        entry_macro: None,
                        exit_macro: None,
                        kind,
                    }),
                }))
            }
            InlineDraft::Revision {
                kind,
                author,
                date,
                revision_id,
                inlines: children,
            } => InlineNode::Revision(Box::new(Revision {
                id,
                kind: *kind,
                author: author.clone(),
                date: date.clone(),
                revision_id: revision_id.clone(),
                editor_group: None,
                inlines: build_inlines(
                    children,
                    ids,
                    bookmark_ids,
                    note_ids,
                    comment_ids,
                    style_ids,
                    media_ids,
                    drawings,
                    anchored_media_ids,
                    anchored_drawings,
                    shapes,
                    groups,
                    group_media_ids,
                )?,
            })),
        });
    }
    Ok(inlines)
}

/// The synthesized DOCX-style instruction for a modeled field kind (the model
/// requires a non-empty, authoritative instruction; ODF fields are element-based
/// so we mint a canonical one per kind).
pub(crate) fn field_instruction(kind: &FieldKind) -> String {
    match kind {
        FieldKind::Page => "PAGE".to_owned(),
        FieldKind::NumPages => "NUMPAGES".to_owned(),
        FieldKind::Date { .. } => "DATE".to_owned(),
        FieldKind::Time { .. } => "TIME".to_owned(),
        FieldKind::Ref { bookmark } => format!("REF {bookmark}"),
        FieldKind::PageRef { bookmark } => format!("PAGEREF {bookmark}"),
        FieldKind::Seq { name } => format!("SEQ {name}"),
        _ => "FIELD".to_owned(),
    }
}

fn hash_bytes(hash: &mut u64, bytes: &[u8]) {
    for byte in bytes {
        *hash ^= u64::from(*byte);
        *hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    *hash ^= 0xff;
    *hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
}

fn read_version(
    reader: &NsReader<&[u8]>,
    element: &BytesStart<'_>,
    attributes: &mut usize,
    attribute_bytes: &mut usize,
    limits: OdfImportLimits,
    reporter: &mut Reporter,
) -> Result<OdfVersion, OdfError> {
    let mut version = None;
    for attribute in element.attributes() {
        let attribute = attribute.map_err(|_| OdfError::MalformedContent)?;
        count_attribute(&attribute, attributes, attribute_bytes, limits)?;
        let (namespace, local) = reader.resolver().resolve_attribute(attribute.key);
        if namespace_kind(&namespace) == NamespaceKind::Office && local.as_ref() == b"version" {
            version = Some(decode_attribute(&attribute)?);
        } else if !is_namespace_declaration(&attribute) {
            reporter.report(
                attribute_feature(reader, &attribute),
                ModelOutcome::Degraded,
            );
        }
    }
    OdfVersion::parse(version.as_deref().ok_or(OdfError::UnsupportedVersion)?)
}

fn read_face_attributes(
    reader: &NsReader<&[u8]>,
    element: &BytesStart<'_>,
    attributes: &mut usize,
    attribute_bytes: &mut usize,
    limits: OdfImportLimits,
    reporter: &mut Reporter,
) -> Result<(), OdfError> {
    for attr in element.attributes() {
        let attr = attr.map_err(|_| OdfError::MalformedContent)?;
        count_attribute(&attr, attributes, attribute_bytes, limits)?;
        if is_namespace_declaration(&attr) { continue; }
        let (namespace, local) = reader.resolver().resolve_attribute(attr.key);
        let value = decode_attribute(&attr)?;
        let supported = match (namespace_kind(&namespace), local.as_ref()) {
            (NamespaceKind::Style, b"name") => !value.is_empty(),
            (NamespaceKind::Svg, b"font-family") => font_names::first_family(&value).is_some(),
            (NamespaceKind::Style, b"font-family-generic") => font_names::family_kind(&value).is_some(),
            (NamespaceKind::Style, b"font-pitch") => font_names::font_pitch(&value).is_some(),
            _ => false,
        };
        if !supported {
            reporter.report(attribute_feature(reader, &attr), ModelOutcome::Degraded);
        }
    }
    Ok(())
}

fn count_and_report_attributes(
    reader: &NsReader<&[u8]>,
    element: &BytesStart<'_>,
    attributes: &mut usize,
    attribute_bytes: &mut usize,
    limits: OdfImportLimits,
    reporter: &mut Reporter,
) -> Result<(), OdfError> {
    for attribute in element.attributes() {
        let attribute = attribute.map_err(|_| OdfError::MalformedContent)?;
        count_attribute(&attribute, attributes, attribute_bytes, limits)?;
        if is_namespace_declaration(&attribute) {
            continue;
        }
        reporter.report(
            attribute_feature(reader, &attribute),
            ModelOutcome::Degraded,
        );
    }
    Ok(())
}

fn count_attributes_only(
    element: &BytesStart<'_>,
    attributes: &mut usize,
    attribute_bytes: &mut usize,
    limits: OdfImportLimits,
) -> Result<(), OdfError> {
    for attribute in element.attributes() {
        let attribute = attribute.map_err(|_| OdfError::MalformedContent)?;
        count_attribute(&attribute, attributes, attribute_bytes, limits)?;
    }
    Ok(())
}

fn count_attribute(
    attribute: &quick_xml::events::attributes::Attribute<'_>,
    attributes: &mut usize,
    attribute_bytes: &mut usize,
    limits: OdfImportLimits,
) -> Result<(), OdfError> {
    enforce(
        "odf_content_xml_name_bytes",
        attribute.key.as_ref().len(),
        limits.max_xml_name_bytes,
    )?;
    *attributes = checked_increment(*attributes)?;
    enforce(
        "odf_content_xml_attributes",
        *attributes,
        limits.max_xml_attributes,
    )?;
    *attribute_bytes =
        attribute_bytes
            .checked_add(attribute.value.len())
            .ok_or(OdfError::LimitExceeded {
                limit: "odf_content_xml_attribute_bytes",
                observed: usize::MAX,
                allowed: limits.max_xml_attribute_bytes,
            })?;
    enforce(
        "odf_content_xml_attribute_bytes",
        *attribute_bytes,
        limits.max_xml_attribute_bytes,
    )
}

fn validate_name(element: &BytesStart<'_>, limits: OdfImportLimits) -> Result<(), OdfError> {
    enforce(
        "odf_content_xml_name_bytes",
        element.name().as_ref().len(),
        limits.max_xml_name_bytes,
    )
}

fn checked_increment(value: usize) -> Result<usize, OdfError> {
    value.checked_add(1).ok_or(OdfError::MalformedContent)
}

fn enforce(limit: &'static str, observed: usize, allowed: usize) -> Result<(), OdfError> {
    if observed > allowed {
        Err(OdfError::LimitExceeded {
            limit,
            observed,
            allowed,
        })
    } else {
        Ok(())
    }
}

fn check_cancelled(cancellation: &CancellationToken) -> Result<(), OdfError> {
    if cancellation.is_cancelled() {
        Err(OdfError::Cancelled)
    } else {
        Ok(())
    }
}

pub(super) fn decode_attribute(
    attribute: &quick_xml::events::attributes::Attribute<'_>,
) -> Result<String, OdfError> {
    let raw =
        core::str::from_utf8(attribute.value.as_ref()).map_err(|_| OdfError::MalformedContent)?;
    quick_xml::escape::unescape(raw)
        .map(|value| value.into_owned())
        .map_err(|_| OdfError::MalformedContent)
}

/// An entity or character reference (`&amp;`, `&#x41;`) as the text it stands
/// for. Shared with `master_page.rs`, whose page regions need the same answer.
pub(crate) fn decode_reference(reference: &BytesRef<'_>) -> Result<String, OdfError> {
    let name = reference.decode().map_err(|_| OdfError::MalformedContent)?;
    let encoded = format!("&{name};");
    quick_xml::escape::unescape(&encoded)
        .map(|value| value.into_owned())
        .map_err(|_| OdfError::MalformedContent)
}

fn resolved_name(reader: &NsReader<&[u8]>, element: &BytesStart<'_>) -> ResolvedName {
    let (namespace, local) = reader.resolver().resolve_element(element.name());
    ResolvedName {
        namespace: namespace_kind(&namespace),
        local: local.as_ref().to_vec(),
    }
}

fn is_name(name: &ResolvedName, namespace: NamespaceKind, local: &[u8]) -> bool {
    name.namespace == namespace && name.local == local
}

fn namespace_kind(namespace: &ResolveResult<'_>) -> NamespaceKind {
    match namespace {
        ResolveResult::Bound(Namespace(value)) if *value == OFFICE_NS => NamespaceKind::Office,
        ResolveResult::Bound(Namespace(value)) if *value == TEXT_NS => NamespaceKind::Text,
        ResolveResult::Bound(Namespace(value)) if *value == SCRIPT_NS => NamespaceKind::Script,
        ResolveResult::Bound(Namespace(value)) if *value == XLINK_NS => NamespaceKind::Xlink,
        ResolveResult::Bound(Namespace(value)) if *value == STYLE_NS => NamespaceKind::Style,
        ResolveResult::Bound(Namespace(value)) if *value == FO_NS => NamespaceKind::Fo,
        ResolveResult::Bound(Namespace(value)) if *value == TABLE_NS => NamespaceKind::Table,
        ResolveResult::Bound(Namespace(value)) if *value == DRAW_NS => NamespaceKind::Draw,
        ResolveResult::Bound(Namespace(value)) if *value == SVG_NS => NamespaceKind::Svg,
        ResolveResult::Bound(Namespace(value)) if *value == DC_NS => NamespaceKind::Dc,
        ResolveResult::Bound(Namespace(value)) if *value == FORM_NS => NamespaceKind::Form,
        _ => NamespaceKind::Foreign,
    }
}

fn is_office_body_kind(name: &ResolvedName) -> bool {
    name.namespace == NamespaceKind::Office
        && matches!(
            name.local.as_slice(),
            b"spreadsheet" | b"presentation" | b"drawing" | b"chart" | b"database"
        )
}

fn is_active(name: &ResolvedName) -> bool {
    (name.namespace == NamespaceKind::Office && name.local == b"scripts")
        || (name.namespace == NamespaceKind::Script && name.local == b"event-listener")
}

/// The stable finding reported when active content (macros, event listeners) is
/// dropped rather than modeled or preserved.
const ACTIVE_CONTENT_FINDING: &str = "odf.security.active-content-dropped";

/// The typed field kind for an attribute-free ODF inline field element, or
/// `None` if the element is not one of those.
fn field_kind_for(name: &ResolvedName) -> Option<FieldKind> {
    if name.namespace != NamespaceKind::Text {
        return None;
    }
    match name.local.as_slice() {
        b"page-number" => Some(FieldKind::Page),
        b"page-count" => Some(FieldKind::NumPages),
        // The ODF number/data style and cached value are not modeled; the typed
        // kind (with no DOCX format picture) round-trips.
        b"date" => Some(FieldKind::Date { format: None }),
        b"time" => Some(FieldKind::Time { format: None }),
        _ => None,
    }
}

/// Whether an element name is a supported inline field (attribute-free kinds plus
/// `text:bookmark-ref`, whose kind depends on its attributes).
fn is_field_name(name: &ResolvedName) -> bool {
    field_kind_for(name).is_some()
        || (name.namespace == NamespaceKind::Text
            && matches!(name.local.as_slice(), b"bookmark-ref" | b"sequence"))
}

/// Resolves the field kind for a field element, reading attributes where the kind
/// depends on them (`text:bookmark-ref` → Ref/PageRef by `text:ref-name` and
/// `text:reference-format`). Returns `None` for a malformed field (e.g. a
/// bookmark-ref with no/over-long ref-name) so the caller can drop it.
fn read_field_kind(
    reader: &NsReader<&[u8]>,
    element: &BytesStart<'_>,
    name: &ResolvedName,
) -> Result<Option<FieldKind>, OdfError> {
    if let Some(kind) = field_kind_for(name) {
        return Ok(Some(kind));
    }
    if name.namespace != NamespaceKind::Text {
        return Ok(None);
    }
    // text:sequence -> Seq { name = text:name }.
    if name.local.as_slice() == b"sequence" {
        let mut seq_name = None;
        for attribute in element.attributes() {
            let attribute = attribute.map_err(|_| OdfError::MalformedContent)?;
            let (namespace, local) = reader.resolver().resolve_attribute(attribute.key);
            if namespace_kind(&namespace) == NamespaceKind::Text && local.as_ref() == b"name" {
                seq_name = Some(decode_attribute(&attribute)?);
            }
        }
        return Ok(match seq_name {
            Some(name)
                if !name.is_empty() && name.len() <= 255 && name.chars().all(is_xml_text_char) =>
            {
                Some(FieldKind::Seq { name })
            }
            _ => None,
        });
    }
    if name.local.as_slice() != b"bookmark-ref" {
        return Ok(None);
    }
    let mut ref_name = None;
    let mut page = false;
    for attribute in element.attributes() {
        let attribute = attribute.map_err(|_| OdfError::MalformedContent)?;
        let (namespace, local) = reader.resolver().resolve_attribute(attribute.key);
        if namespace_kind(&namespace) == NamespaceKind::Text {
            match local.as_ref() {
                b"ref-name" => ref_name = Some(decode_attribute(&attribute)?),
                b"reference-format" => page = decode_attribute(&attribute)? == "page",
                _ => {}
            }
        }
    }
    match ref_name {
        // Reject an empty, over-long, or non-serializable target here so the field
        // drops with a finding rather than disappearing at export time.
        Some(bookmark)
            if !bookmark.is_empty()
                && bookmark.len() <= 255
                && bookmark.chars().all(is_xml_text_char) =>
        {
            Ok(Some(if page {
                FieldKind::PageRef { bookmark }
            } else {
                FieldKind::Ref { bookmark }
            }))
        }
        _ => Ok(None),
    }
}

/// Whether a character is a legal XML 1.0 `Char` (so it can be serialized into an
/// attribute value). Mirrors the writer's `is_xml_character`.
fn is_xml_text_char(character: char) -> bool {
    matches!(
        character as u32,
        0x09 | 0x0a | 0x0d | 0x20..=0xd7ff | 0xe000..=0xfffd | 0x10000..=0x10ffff
    )
}

/// Consume the remaining subtree of an active-content element (e.g.
/// `office:scripts` or a `script:event-listener`) that was just opened by the
/// caller, up to and including its matching `End`. The content is dropped
/// wholesale: it is never modeled and never re-emitted by a semantic export, so
/// no macro or event-handler code survives the round trip. This is strictly
/// safer than the alternative of rejecting the whole document, and it lets
/// documents from real producers (which routinely emit an empty
/// `office:scripts`) import. The caller has already incremented its own depth
/// for the opening `Start` (to `base_depth`) and is responsible for counting the
/// opening element's own attributes; since this consumes the matching `End`, the
/// caller must undo that increment afterwards. Skipped descendants are still
/// charged against the element, attribute, and *absolute* depth limits
/// (`base_depth + sub_depth`), so dropped active content costs the same as
/// modeled content of equal size and cannot nest deeper than the modeled limit.
fn skip_active_subtree(
    reader: &mut NsReader<&[u8]>,
    limits: OdfImportLimits,
    base_depth: usize,
    elements: &mut usize,
    attributes: &mut usize,
    attribute_bytes: &mut usize,
    cancellation: &CancellationToken,
) -> Result<(), OdfError> {
    let mut buffer = Vec::new();
    let mut sub_depth: usize = 0;
    loop {
        check_cancelled(cancellation)?;
        let event = reader
            .read_event_into(&mut buffer)
            .map_err(|_| OdfError::MalformedContent)?;
        match event {
            Event::Eof | Event::DocType(_) => return Err(OdfError::MalformedContent),
            Event::Start(element) => {
                *elements = checked_increment(*elements)?;
                enforce(
                    "odf_content_xml_elements",
                    *elements,
                    limits.max_xml_elements,
                )?;
                validate_name(&element, limits)?;
                count_attributes_only(&element, attributes, attribute_bytes, limits)?;
                sub_depth = sub_depth.checked_add(1).ok_or(OdfError::MalformedContent)?;
                enforce(
                    "odf_content_xml_depth",
                    base_depth
                        .checked_add(sub_depth)
                        .ok_or(OdfError::MalformedContent)?,
                    limits.max_xml_depth,
                )?;
            }
            Event::Empty(element) => {
                *elements = checked_increment(*elements)?;
                enforce(
                    "odf_content_xml_elements",
                    *elements,
                    limits.max_xml_elements,
                )?;
                validate_name(&element, limits)?;
                count_attributes_only(&element, attributes, attribute_bytes, limits)?;
            }
            Event::End(_) => {
                if sub_depth == 0 {
                    break;
                }
                sub_depth -= 1;
            }
            _ => {}
        }
        buffer.clear();
    }
    Ok(())
}

const fn namespace_label(namespace: NamespaceKind) -> &'static str {
    match namespace {
        NamespaceKind::Office => "office",
        NamespaceKind::Text => "text",
        NamespaceKind::Script => "script",
        NamespaceKind::Xlink => "xlink",
        NamespaceKind::Style => "style",
        NamespaceKind::Fo => "fo",
        NamespaceKind::Table => "table",
        NamespaceKind::Draw => "draw",
        NamespaceKind::Svg => "svg",
        NamespaceKind::Dc => "dc",
        NamespaceKind::Form => "form",
        NamespaceKind::Foreign => "foreign",
    }
}

fn feature(kind: &str, name: &ResolvedName) -> String {
    format!(
        "odf.{kind}.{}.{}",
        namespace_label(name.namespace),
        String::from_utf8_lossy(&name.local)
    )
}

fn attribute_feature(
    reader: &NsReader<&[u8]>,
    attribute: &quick_xml::events::attributes::Attribute<'_>,
) -> String {
    let (namespace, local) = reader.resolver().resolve_attribute(attribute.key);
    feature(
        "attribute",
        &ResolvedName {
            namespace: namespace_kind(&namespace),
            local: local.as_ref().to_vec(),
        },
    )
}

fn is_namespace_declaration(attribute: &quick_xml::events::attributes::Attribute<'_>) -> bool {
    let key = attribute.key.as_ref();
    key == b"xmlns" || key.starts_with(b"xmlns:")
}
