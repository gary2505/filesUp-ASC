//! Maps ODF's mid-flow section constructs onto the model's section-boundary
//! timeline: top-level `text:section` column layouts become continuous section
//! boundaries with (possibly unequal) columns, and a paragraph whose style
//! chain switches `style:master-page-name` starts a new-page boundary under
//! that master page's geometry.
//!
//! The content pass records [`SectionEvent`]s at body-block indices (ground
//! truth, no second guessing of the block sequence); this module then folds
//! them into ordered [`SectionBoundary`] entries, stamps the ending
//! paragraph of each section run (`ParagraphProperties::section_break`), and
//! appends the boundaries so the trailing (body-level) section is last — the
//! convention the layout engine's section partitioner expects.

use std::collections::BTreeMap;

use casual_doc_model::IdGenerator;
use casual_doc_model::v1::{
    BlockNode, ColumnDef, DocGrid, Document, LineNumbering, NoteProperties, PageBorders,
    PageNumbering, PaperSource, SectionBoundary, SectionColumns, SectionId, SectionType,
};
use quick_xml::NsReader;
use quick_xml::events::{BytesStart, Event};

use crate::page_style::PageLayoutGeometry;
use crate::{OdfError, OdfImportLimits};

const STYLE: &[u8] = b"urn:oasis:names:tc:opendocument:xmlns:style:1.0";
const FO: &[u8] = b"urn:oasis:names:tc:opendocument:xmlns:xsl-fo-compatible:1.0";

/// One section-configuration change observed while parsing the body.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) enum SectionEventKind {
    /// An outermost `text:section` opened with the named section style; its
    /// column declaration applies from the next body block on.
    SectionStart(String),
    /// The outermost `text:section` closed; the layout returns to the current
    /// master page's default (single-column) flow.
    SectionEnd,
    /// A paragraph resolved a different `style:master-page-name` than the one
    /// in force; a new page begins under that master page's layout.
    MasterPage(String),
}

/// A [`SectionEventKind`] anchored at the body block index the new
/// configuration starts at.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct SectionEvent {
    /// What changed.
    pub kind: SectionEventKind,
    /// The body block index the new configuration starts at.
    pub index: usize,
}

/// One `style:column` declaration of a section's `style:columns`.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
struct RawColumn {
    /// `style:rel-width` (`"9678*"` → 9678); relative widths include the
    /// column's own indents (ODF 1.2 §20.357).
    rel_width: Option<u64>,
    /// `fo:start-indent` in twips.
    start_indent: Option<i32>,
    /// `fo:end-indent` in twips.
    end_indent: Option<i32>,
    /// `style:column-width` in twips, when the column is absolutely sized.
    width_twips: Option<i32>,
}

/// The raw `style:section-properties/style:columns` declaration of one
/// `style:family="section"` style.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
struct RawSectionColumns {
    /// `fo:column-count`.
    count: u16,
    /// `fo:column-gap` in twips.
    gap_twips: Option<i32>,
    /// `style:column-sep`.
    separator: Option<bool>,
    /// Per-column declarations in order; empty when only `fo:column-count`
    /// is given (equal columns).
    columns: Vec<RawColumn>,
}

/// The resolved column layout of one planned boundary.
#[derive(Clone, Debug, Eq, PartialEq)]
enum ColumnPlan {
    /// Equal or unspecified columns (`count`).
    Even(u16),
    /// Explicit per-column geometries (unequal widths and/or indents).
    Explicit(Vec<ColumnDef>),
}

/// The configuration in force for one section run.
#[derive(Clone, Debug, Eq, PartialEq)]
struct ConfigPlan {
    geometry: PageLayoutGeometry,
    columns: ColumnPlan,
    separator: Option<bool>,
    gap_twips: Option<i32>,
    continuous: bool,
}

impl ConfigPlan {
    /// Whether two configurations lay content out identically. A `continuous`
    /// flag only matters when something visible (columns beyond one, or the
    /// geometry) changes with it, so two single-column runs over the same
    /// geometry are equivalent either way.
    fn equivalent(&self, other: &Self) -> bool {
        self.geometry == other.geometry
            && self.columns == other.columns
            && self.separator == other.separator
            && self.gap_twips == other.gap_twips
            && (self.continuous == other.continuous || (self.single() && other.single()))
    }

    fn single(&self) -> bool {
        matches!(self.columns, ColumnPlan::Even(1))
    }
}

/// Collects the `style:family="section"` styles of the given parts (content
/// and styles xml), keyed by style name. Bounded by the same limits as the
/// rest of the import.
pub(crate) fn section_styles(
    parts: &[&[u8]],
    limits: OdfImportLimits,
) -> Result<BTreeMap<String, RawSectionColumns>, OdfError> {
    let mut styles = BTreeMap::new();
    for bytes in parts {
        read_section_styles(bytes, limits, &mut styles)?;
    }
    Ok(styles)
}

fn read_section_styles(
    bytes: &[u8],
    limits: OdfImportLimits,
    styles: &mut BTreeMap<String, RawSectionColumns>,
) -> Result<(), OdfError> {
    let mut reader = NsReader::from_reader(bytes);
    let mut buffer = Vec::new();
    let mut depth = 0_usize;
    let mut elements = 0_usize;
    // The tracked `style:style` (family "section") and whether its
    // `style:columns` is open, by the depth their `Start` fired at. The
    // intermediate `style:section-properties` is transparent.
    let mut style_depth: Option<usize> = None;
    let mut columns_depth: Option<usize> = None;
    let mut name: Option<String> = None;
    let mut raw = RawSectionColumns::default();
    loop {
        let event = reader
            .read_event_into(&mut buffer)
            .map_err(|_| OdfError::MalformedContent)?;
        match event {
            Event::Start(element) => {
                depth = depth.checked_add(1).ok_or(OdfError::MalformedContent)?;
                elements = elements
                    .checked_add(1)
                    .ok_or(OdfError::MalformedContent)?;
                enforce("odf_content_xml_elements", elements, limits.max_xml_elements)?;
                if style_depth.is_none() && is_style_element(&reader, &element, b"style") {
                    if attribute_equals(&reader, &element, STYLE, b"family", b"section") {
                        name = read_attribute(&reader, &element, STYLE, b"name")?;
                        raw = RawSectionColumns::default();
                        style_depth = Some(depth);
                    }
                } else if style_depth.is_some()
                    && columns_depth.is_none()
                    && is_style_element(&reader, &element, b"columns")
                {
                    read_columns(&reader, &element, &mut raw)?;
                    columns_depth = Some(depth);
                } else if columns_depth.is_some() && is_style_element(&reader, &element, b"column")
                {
                    read_column(&reader, &element, &mut raw)?;
                }
                buffer.clear();
            }
            Event::Empty(element) => {
                elements = elements
                    .checked_add(1)
                    .ok_or(OdfError::MalformedContent)?;
                enforce("odf_content_xml_elements", elements, limits.max_xml_elements)?;
                if style_depth.is_some()
                    && columns_depth.is_none()
                    && is_style_element(&reader, &element, b"columns")
                {
                    read_columns(&reader, &element, &mut raw)?;
                } else if columns_depth.is_some()
                    && is_style_element(&reader, &element, b"column")
                {
                    read_column(&reader, &element, &mut raw)?;
                }
                buffer.clear();
            }
            Event::End(_) => {
                if columns_depth == Some(depth) {
                    columns_depth = None;
                } else if style_depth == Some(depth) {
                    if let Some(style_name) = name.take() {
                        styles.insert(style_name, std::mem::take(&mut raw));
                    }
                    style_depth = None;
                }
                depth = depth.saturating_sub(1);
                buffer.clear();
            }
            Event::Eof => break,
            _ => {}
        }
    }
    Ok(())
}

/// Reads one `style:columns` element's attributes.
fn read_columns(
    reader: &NsReader<&[u8]>,
    element: &BytesStart<'_>,
    raw: &mut RawSectionColumns,
) -> Result<(), OdfError> {
    for attribute in element.attributes() {
        let attribute = attribute.map_err(|_| OdfError::MalformedContent)?;
        let value = crate::content::decode_attribute(&attribute)?;
        let (namespace, local) = reader.resolver().resolve_attribute(attribute.key);
        if bound(&namespace, FO) && local.as_ref() == b"column-count" {
            raw.count = value
                .parse::<u16>()
                .ok()
                .filter(|count| *count > 0)
                .unwrap_or(1)
                .min(64);
        } else if bound(&namespace, FO) && local.as_ref() == b"column-gap" {
            raw.gap_twips = parse_length(&value);
        } else if (bound(&namespace, STYLE) || bound(&namespace, FO))
            && local.as_ref() == b"column-sep"
        {
            raw.separator = Some(value == "true" || value == "1");
        }
    }
    Ok(())
}

/// Reads one `style:column` child of `style:columns`.
fn read_column(
    reader: &NsReader<&[u8]>,
    element: &BytesStart<'_>,
    raw: &mut RawSectionColumns,
) -> Result<(), OdfError> {
    let mut column = RawColumn::default();
    for attribute in element.attributes() {
        let attribute = attribute.map_err(|_| OdfError::MalformedContent)?;
        let value = crate::content::decode_attribute(&attribute)?;
        let (namespace, local) = reader.resolver().resolve_attribute(attribute.key);
        if bound(&namespace, STYLE) && local.as_ref() == b"rel-width" {
            column.rel_width = value
                .trim_end_matches('*')
                .parse::<u64>()
                .ok()
                .filter(|width| *width > 0);
        } else if bound(&namespace, STYLE) && local.as_ref() == b"column-width" {
            column.width_twips = parse_length(&value);
        } else if bound(&namespace, FO) && local.as_ref() == b"start-indent" {
            column.start_indent = parse_length(&value);
        } else if bound(&namespace, FO) && local.as_ref() == b"end-indent" {
            column.end_indent = parse_length(&value);
        }
    }
    enforce(
        "odf_section_columns",
        raw.columns
            .len()
            .checked_add(1)
            .ok_or(OdfError::MalformedContent)?,
        64,
    )?;
    raw.columns.push(column);
    Ok(())
}

fn is_style_element(
    reader: &NsReader<&[u8]>,
    element: &BytesStart<'_>,
    local: &[u8],
) -> bool {
    let (namespace, name) = reader.resolver().resolve_element(element.name());
    bound(&namespace, STYLE) && name.as_ref() == local
}

fn bound(namespace: &quick_xml::name::ResolveResult<'_>, uri: &[u8]) -> bool {
    matches!(namespace, quick_xml::name::ResolveResult::Bound(value) if value.as_ref() == uri)
}

fn attribute_equals(
    reader: &NsReader<&[u8]>,
    element: &BytesStart<'_>,
    namespace: &[u8],
    local: &[u8],
    value: &[u8],
) -> bool {
    for attribute in element.attributes().flatten() {
        let (resolved, name) = reader.resolver().resolve_attribute(attribute.key);
        if bound(&resolved, namespace)
            && name.as_ref() == local
            && attribute.value.as_ref() == value
        {
            return true;
        }
    }
    false
}

fn read_attribute(
    reader: &NsReader<&[u8]>,
    element: &BytesStart<'_>,
    namespace: &[u8],
    local: &[u8],
) -> Result<Option<String>, OdfError> {
    for attribute in element.attributes() {
        let attribute = attribute.map_err(|_| OdfError::MalformedContent)?;
        let (resolved, name) = reader.resolver().resolve_attribute(attribute.key);
        if bound(&resolved, namespace) && name.as_ref() == local {
            let value = crate::content::decode_attribute(&attribute)?;
            if value.is_empty() || value.len() > 255 {
                return Ok(None);
            }
            return Ok(Some(value));
        }
    }
    Ok(None)
}

/// An ODF length (`"0.0693in"`, `"1cm"`, `"12pt"`) to twips, or `None`.
fn parse_length(value: &str) -> Option<i32> {
    let value = value.trim();
    let split = value
        .find(|character: char| character.is_ascii_alphabetic())
        .unwrap_or(value.len());
    let (number, unit) = value.split_at(split);
    let number = number.parse::<f64>().ok()?;
    let twips = match unit {
        "cm" => number * 1440.0 / 2.54,
        "mm" => number * 1440.0 / 25.4,
        "in" => number * 1440.0,
        "pt" => number * 20.0,
        _ => return None,
    };
    if !(0.0..=2_000_000.0).contains(&twips) {
        return None;
    }
    Some(twips.round() as i32)
}

fn enforce(limit: &'static str, observed: usize, allowed: usize) -> Result<(), OdfError> {
    if observed > allowed {
        return Err(OdfError::LimitExceeded {
            limit,
            observed,
            allowed,
        });
    }
    Ok(())
}

/// Folds the recorded events into ordered boundaries after the initial one.
/// `master_geometry` resolves a master-page name to its page layout;
/// `fallback` is the (already clamped) geometry of the first master page.
/// Returns `(start index, boundary)` pairs; the caller keeps the initial
/// boundary at index 0 and stamps the runs.
pub(crate) fn plan(
    events: &[SectionEvent],
    styles: &BTreeMap<String, RawSectionColumns>,
    master_geometry: &dyn Fn(&str) -> Option<PageLayoutGeometry>,
    fallback: PageLayoutGeometry,
    initial_master: Option<&str>,
    ids: &mut IdGenerator,
) -> Result<Vec<(usize, SectionBoundary)>, OdfError> {
    let mut current = ConfigPlan {
        geometry: fallback,
        columns: ColumnPlan::Even(1),
        separator: None,
        gap_twips: None,
        continuous: false,
    };
    let mut current_master = initial_master.map(str::to_owned);
    let mut planned: Vec<(usize, ConfigPlan)> = Vec::new();
    for event in events {
        let next = match &event.kind {
            SectionEventKind::MasterPage(master) => {
                if current_master.as_deref() == Some(master.as_str()) {
                    continue;
                }
                current_master = Some(master.clone());
                let geometry = master_geometry(master).unwrap_or(current.geometry);
                ConfigPlan {
                    geometry,
                    columns: ColumnPlan::Even(1),
                    separator: None,
                    gap_twips: None,
                    continuous: false,
                }
            }
            SectionEventKind::SectionStart(style) => {
                let spec = styles.get(style);
                ConfigPlan {
                    geometry: current.geometry,
                    columns: column_plan(spec, &current.geometry),
                    separator: spec.and_then(|spec| spec.separator),
                    gap_twips: spec.and_then(|spec| spec.gap_twips),
                    continuous: true,
                }
            }
            SectionEventKind::SectionEnd => ConfigPlan {
                geometry: current.geometry,
                columns: ColumnPlan::Even(1),
                separator: None,
                gap_twips: None,
                continuous: true,
            },
        };
        if next.equivalent(&current) {
            // A no-op change (an unmatched section style, or a section end
            // that returns to the layout already in force).
            current = next;
            continue;
        }
        match planned.last_mut() {
            Some((index, config)) if *index == event.index => {
                // Two changes at one index: the earlier one covers no block.
                *config = next.clone();
            }
            Some((index, _)) if *index > event.index => {}
            _ => planned.push((event.index, next.clone())),
        }
        current = next;
    }
    let mut boundaries = Vec::with_capacity(planned.len());
    for (index, config) in planned {
        let id = SectionId::new(ids.next_id().map_err(|_| OdfError::InvalidModel)?);
        boundaries.push((index, boundary(id, &config)));
    }
    Ok(boundaries)
}

/// Resolves a section style's raw column declaration against the geometry in
/// force, applying ODF's relative-width arithmetic: relative widths include
/// the column indents, and the indents are carved out of the content width
/// before the shares are distributed (ODF 1.2 §20.357).
fn column_plan(spec: Option<&RawSectionColumns>, geometry: &PageLayoutGeometry) -> ColumnPlan {
    let Some(spec) = spec else {
        return ColumnPlan::Even(1);
    };
    let declared = if spec.columns.is_empty() {
        spec.count
    } else {
        spec.columns.len() as u16
    };
    if declared <= 1 {
        return ColumnPlan::Even(1);
    }
    let content = (geometry.size.width_twips
        - geometry.margins.start_twips
        - geometry.margins.end_twips)
        .max(0) as u128;
    let indents: Vec<(u32, u32)> = spec
        .columns
        .iter()
        .map(|column| {
            (
                column.start_indent.unwrap_or(0).clamp(0, 31_680) as u32,
                column.end_indent.unwrap_or(0).clamp(0, 31_680) as u32,
            )
        })
        .collect();
    let sum_indents: u32 = indents.iter().map(|(start, end)| start + end).sum();
    let all_absolute =
        !spec.columns.is_empty() && spec.columns.iter().all(|column| column.width_twips.is_some());
    let boxes: Vec<u128> = if all_absolute {
        spec.columns
            .iter()
            .map(|column| column.width_twips.unwrap_or(0).clamp(0, 31_680) as u128)
            .collect()
    } else {
        let rels: Vec<u128> = if spec.columns.iter().any(|column| column.rel_width.is_some()) {
            spec.columns
                .iter()
                .map(|column| u128::from(column.rel_width.unwrap_or(1).max(1)))
                .collect()
        } else {
            vec![1; spec.columns.len()]
        };
        let total: u128 = rels.iter().sum();
        if total == 0 {
            return ColumnPlan::Even(declared);
        }
        let available = content.saturating_sub(u128::from(sum_indents));
        rels.iter()
            .map(|rel| (available * rel * 2 + total) / (total * 2))
            .collect()
    };
    let mut defs = Vec::with_capacity(spec.columns.len());
    for (index, column_box) in boxes.iter().enumerate() {
        let (start, end) = indents[index];
        let width = i32::try_from(column_box.saturating_sub(u128::from(start + end)))
            .unwrap_or(0)
            .clamp(1, 31_680);
        let mut def = ColumnDef {
            width_twips: width,
            space_twips: None,
        };
        if index + 1 < boxes.len() {
            let gap = i32::try_from(end + indents[index + 1].0)
                .unwrap_or(0)
                .clamp(0, 31_680);
            if gap > 0 {
                def.space_twips = Some(gap);
            }
        }
        defs.push(def);
    }
    ColumnPlan::Explicit(defs)
}

fn boundary(id: SectionId, config: &ConfigPlan) -> SectionBoundary {
    let columns = match &config.columns {
        ColumnPlan::Even(count) => SectionColumns {
            count: (*count).clamp(1, 64),
            space_twips: config.gap_twips.map(|gap| gap.clamp(0, 31_680)),
            separator: config.separator,
            equal_width: None,
            columns: Vec::new(),
        },
        ColumnPlan::Explicit(defs) => SectionColumns {
            count: (defs.len() as u16).clamp(1, 64),
            space_twips: config.gap_twips.map(|gap| gap.clamp(0, 31_680)),
            separator: config.separator,
            equal_width: Some(false),
            columns: defs.clone(),
        },
    };
    let mut geometry = config.geometry;
    geometry.size.width_twips = geometry.size.width_twips.clamp(1, 31_680);
    geometry.size.height_twips = geometry.size.height_twips.clamp(1, 31_680);
    geometry.margins.top_twips = geometry.margins.top_twips.clamp(0, 31_680);
    geometry.margins.bottom_twips = geometry.margins.bottom_twips.clamp(0, 31_680);
    geometry.margins.start_twips = geometry.margins.start_twips.clamp(0, 31_680);
    geometry.margins.end_twips = geometry.margins.end_twips.clamp(0, 31_680);
    SectionBoundary {
        id,
        page_size: geometry.size,
        page_margins: geometry.margins,
        columns,
        headers: Vec::new(),
        footers: Vec::new(),
        section_type: Some(if config.continuous {
            SectionType::Continuous
        } else {
            SectionType::NextPage
        }),
        title_page: None,
        vertical_alignment: None,
        page_numbering: PageNumbering::default(),
        doc_grid: DocGrid::default(),
        orientation: geometry.orientation,
        paper_source: PaperSource::default(),
        page_borders: PageBorders::default(),
        line_numbering: LineNumbering::default(),
        watermark: None,
        footnote_props: NoteProperties::default(),
        endnote_props: NoteProperties::default(),
        text_direction: geometry.text_direction,
        bidi: false,
        section_change: None,
    }
}

/// Stamps the section runs onto the document: pushes the initial boundary
/// plus the planned ones and marks each run's ending paragraph with the
/// boundary that covers it. Returns the feature names of the degradations
/// applied (a transition that cannot stamp merges into the previous run).
pub(crate) fn apply(
    document: &mut Document,
    first: SectionBoundary,
    planned: Vec<(usize, SectionBoundary)>,
) -> Vec<&'static str> {
    let mut findings = Vec::new();
    let body_len = document.body().len();
    let mut runs: Vec<(usize, SectionBoundary)> = vec![(0, first)];
    for (index, boundary) in planned {
        if index >= body_len {
            // The configuration change trails every block; nothing is laid
            // out under it.
            continue;
        }
        if index == 0 {
            // The first block already opens under the new configuration; the
            // initial boundary (which carries the running content) absorbs
            // it.
            findings.push("odf.section.leading");
            continue;
        }
        if !matches!(document.body().get(index - 1), Some(BlockNode::Paragraph(_))) {
            // Only a paragraph can carry the model's section break; a run
            // ending at a table (or another block) merges into the previous.
            findings.push("odf.section.block-boundary");
            continue;
        }
        runs.push((index, boundary));
    }
    for window in 0..runs.len().saturating_sub(1) {
        let end = runs[window + 1].0;
        let id = runs[window].1.id;
        if let Some(BlockNode::Paragraph(paragraph)) = document.body_mut().get_mut(end - 1) {
            paragraph.properties.section_break = Some(id);
        }
    }
    document
        .definitions_mut()
        .sections
        .extend(runs.into_iter().map(|(_, boundary)| boundary));
    findings
}
