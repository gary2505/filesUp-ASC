#[path = "odt-gradient.rs"]
pub(super) mod gradient;
#[path = "word-layout.rs"]
mod word_layout;
#[path = "odt-fragments.rs"]
mod fragments;
#[path = "odt-transformed-image.rs"]
mod transformed_image;
#[path = "odt-image.rs"]
mod static_image;
#[path = "odt-text-rasterization.rs"]
mod text_rasterization;
#[path = "odt-ink.rs"]
mod ink;
#[path = "odt-coverage.rs"]
mod coverage;
#[path = "odt-png.rs"]
mod odt_png;
#[path = "odt-rules.rs"]
mod odt_rules;
#[path = "odt-wrap.rs"]
mod odt_wrap;
#[path = "../../../vendor/casual-doc-odf/src/animated-preview.rs"]
mod animation;
use super::OpenDocBackend;
use crate::*;
use casual_doc_layout::{
    compose::compose_page,
    document_layout::paginate_document_view_after_edit,
    flow::ReviewView,
    incremental::{DirtySet, GalleyCache},
    page::PaginatedLayout,
    shape::ParleyShaper,
};
use casual_doc_render::{GlyphSource, MediaSource, RegistryFontSource, Surface, render};

// Keep the physical page separate from its enclosing pixel buffer. A partial
// last row is padding and must never move text or vector coordinates.
#[derive(Clone, Copy)]
struct PageGrid {
    format: OfficeFormat,
    width: u32,
    height: u32,
    page_width: f64,
    page_height: f64,
    dpi: f32,
}

impl PageGrid {
    fn new(format: OfficeFormat, width: i32, height: i32, dpi: f32) -> Self {
        // Word print PDF page boxes follow a 600 dpi grid (see word-page-boxes.json).
        // Keep the original twips for pagination, selection and editing.
        let pixels = |twips: i32| match format {
            OfficeFormat::Docx => {
                let units = (i64::from(twips) * 5 + 6) / 12;
                units as f64 * f64::from(dpi) / 600.
            }
            OfficeFormat::Odt | OfficeFormat::Doc => f64::from(twips) * f64::from(dpi) / 1440.,
        };
        let extent = |twips| pixels(twips).ceil().max(1.) as u32;
        Self {
            format, width: extent(width), height: extent(height),
            page_width: pixels(width), page_height: pixels(height), dpi,
        }
    }

    fn from_top(self, y: i32) -> f32 {
        let bottom = self.page_height - f64::from(y) * f64::from(self.dpi) / 1440.;
        self.page_height as f32 - bottom as f32
    }
}

#[test]
fn fractional_page_grid() {
    let grid = PageGrid::new(OfficeFormat::Odt, 11906, 16838, 72.);
    assert_eq!((grid.width, grid.height), (596, 842));
    assert_eq!(grid.from_top(0), 0.);
    assert_eq!(grid.from_top(16838), 841.9);
    assert_eq!(PageGrid::new(OfficeFormat::Odt, 16741, 14400, 126.1).width, 1467);
}

// Quantize both boundaries independently on the final pixel grid. Adjacent
// fragments must share an edge, even when the intermediate surface is larger.
fn pixel_edges(start: i32, extent: i32, dpi: f32, samples: u32, page_height: Option<i32>) -> (i32, i32) {
    let pixels = f64::from(dpi) / 1440.0;
    if !pixels.is_finite() || pixels <= 0.0 || f64::from(extent) * pixels < 1.0 {
        return (start, extent);
    }
    let mut first = f64::from(start) * pixels;
    let mut last = (f64::from(start) + f64::from(extent)) * pixels;
    // The PDF canvas applies a single-precision image matrix, starting at
    // the bottom left. At exact half pixels, scaling one source pixel before
    // multiplying by the sample count can change which device edge wins.
    if samples > 0 {
        let scale = dpi / 72.;
        let step = (extent as f32 / 20. * scale) * (samples as f32).recip();
        let span = f64::from(step) * f64::from(samples);
        if let Some(height) = page_height {
            if first.fract().abs() == 0.5 {
                let bottom = (i64::from(height) - i64::from(start) - i64::from(extent)) as f32;
                first = f64::from(height as f32 / 20. * scale - bottom / 20. * scale) - span;
            }
        } else if last.fract().abs() == 0.5 {
            last = f64::from(start as f32 / 20. * scale) + span;
        }
    }
    let snap = |v: f64| (v.round() / pixels).round() as i32;
    let left = snap(first);
    let right = snap(last);
    (left, right.saturating_sub(left))
}

#[test]
fn image_fragments_share_device_edges() {
    for dpi in [72., 96., 144.] {
        let (left, width) = pixel_edges(11, 51, dpi, 0, None);
        assert_eq!(left + width, pixel_edges(62, 67, dpi, 0, None).0);
    }
    assert_eq!(pixel_edges(5790, 168, 72., 23, Some(15840)), (5780, 180));
    assert_eq!(pixel_edges(7818, 672, 72., 93, None), (7820, 660));
    assert_eq!(pixel_edges(11, 5, 72., 0, None), (11, 5));
}

fn supports_vector_preview(scene: &casual_doc_layout::display::DisplayList, fonts: &RegistryFontSource) -> bool {
    use casual_doc_layout::display::PaintItem;
    let mut checked = std::collections::BTreeSet::new();
    scene.items.iter().all(|item| match item {
        PaintItem::Glyphs { run } => {
            if !run.decoration.effects.is_empty() { return false; }
            if !checked.insert(run.font.0) { return true; }
            let Some(bytes) = fonts.font_data(run.font) else { return false; };
            // SVG currently omits color glyphs and glyph ink effects. Preserve
            // those pages on the full-fidelity renderer instead of flashing tofu.
            if bytes.starts_with(b"ttcf") { return false; }
            let Some(count) = bytes.get(4..6) else { return false; };
            // EBDT may be a monochrome strike supplementing scalable
            // outlines (for example Calibri). Only bitmap-only faces need
            // the raster fallback when there are no color layers.
            let mut bitmap = false;
            let mut outlines = false;
            for index in 0..u16::from_be_bytes([count[0], count[1]]) as usize {
                let tag = bytes.get(12 + index * 16..16 + index * 16);
                match tag {
                    Some(b"COLR" | b"CBDT" | b"sbix") | None => return false,
                    Some(b"EBDT") => bitmap = true,
                    Some(b"glyf" | b"CFF " | b"CFF2") => outlines = true,
                    _ => {}
                }
            }
            !bitmap || outlines
        }
        PaintItem::Shape { head_end, tail_end, .. } => head_end.is_none() && tail_end.is_none(),
        _ => true,
    })
}

// Rendering, hit-testing and navigation share this OpenDoc layout cache.
// ImportArtifact remains the only owner of the document model.
pub(super) struct NativePageLayout {
    pub layout: PaginatedLayout,
    shaper: ParleyShaper,
    cache: GalleyCache,
    exact_lines: std::sync::Arc<std::collections::BTreeSet<casual_doc_model::NodeId>>,
    pub dirty: DirtySet,
    pub changed_pages: std::collections::BTreeSet<usize>,
}

struct Media<'a>(&'a std::collections::BTreeMap<String, Vec<u8>>);
impl MediaSource for Media<'_> {
    fn media_bytes(&self, media: &str) -> Option<&[u8]> {
        self.0.get(media).map(Vec::as_slice)
    }
}

fn normalize_odt_cells(t: &mut casual_doc_model::v1::Table, doc: &casual_doc_model::v1::Document, shaper: &ParleyShaper, width: i32) {
    // ODF gives the whole double border. OpenDoc sizes each of the
    // two strokes and the gap from a single band width.
    let cells = t.rows.iter_mut().flat_map(|row| &mut row.cells);
    for b in std::iter::once(&mut t.properties.borders)
        .chain(cells.map(|cell| &mut cell.properties.borders))
    {
        for edge in [&mut b.top, &mut b.bottom, &mut b.start, &mut b.end,
            &mut b.inside_h, &mut b.inside_v].into_iter().flatten()
        {
            if edge.style == "double" && let Some(size) = &mut edge.size_eighth_points {
                *size = ((*size + 1) / 3).max(1);
            }
        }
    }
    for cell in t.rows.iter_mut().flat_map(|row| &mut row.cells) {
        // Writer uses a trailing empty paragraph as a cell end mark
        // after a nested table. It contributes neither a line nor a gap.
        // Remove only from the transient layout copy.
        use casual_doc_model::v1::BlockNode;
        if let [.., BlockNode::Table(_), BlockNode::Paragraph(end)] = cell.blocks.as_slice()
            && end.inlines.is_empty()
            && end.properties.section_break.is_none()
        {
            cell.blocks.pop();
        }
        for block in &mut cell.blocks {
            if let BlockNode::Table(child) = block {
                normalize_odt_cells(child, doc, shaper, width);
            } else {
                odt_wrap::restore_blank_lines(doc, shaper, block, width);
            }
        }
    }
}

#[test]
fn nested_odt_cell_geometry_is_layout_only() {
    use casual_doc_model::v1::BlockNode;
    let backend = super::load_document(
        include_bytes!("../../../fixtures/corpus/real-producer-rich.odt"),
        "rich.odt",
        &EngineOptions::default(),
    ).unwrap();
    let original = &backend.artifact.document;
    let projected = odt_table_layout(original, &ParleyShaper::without_system_fonts());
    for (doc, count, band) in [(original, 3, 6), (&projected, 2, 2)] {
        let BlockNode::Table(table) = &doc.body()[2] else { panic!("missing outer table") };
        let blocks = &table.rows[0].cells[0].blocks;
        assert_eq!(blocks.len(), count);
        let BlockNode::Table(nested) = &blocks[1] else { panic!("missing inner table") };
        for t in [table, nested] {
            let border = t.rows[0].cells[0].properties.borders.top.as_ref().unwrap();
            assert_eq!(border.size_eighth_points, Some(band));
        }
    }
}


// The paginator only consumes absolute widths. Resolve Writer's automatic
// and percentage widths on a layout copy, leaving the editable model intact.
fn odt_table_layout(doc: &casual_doc_model::v1::Document, shaper: &ParleyShaper) -> casual_doc_model::v1::Document {
    use casual_doc_model::v1::{BlockNode, TableLayout, TableWidth, WidthType};
    let sections = &doc.definitions().sections;
    let column_width = |section: &casual_doc_model::v1::SectionBoundary| {
        if section.columns.equal_width == Some(false) { return None; }
        let margins = &section.page_margins;
        let count = i64::from(section.columns.count.max(1));
        let usable = i64::from(section.page_size.width_twips)
            - i64::from(margins.start_twips) - i64::from(margins.end_twips)
            - i64::from(margins.gutter_twips.unwrap_or(0))
            - (count - 1) * i64::from(section.columns.space_twips.unwrap_or(720));
        (usable >= count).then_some(usable / count)
    };
    // A section break belongs to the run it ends, including its last paragraph.
    let mut runs = sections.iter();
    let mut section = runs.next();
    // ODT may omit page styles. The paginator supplies its own page box;
    // paragraph marks still need metrics even with no explicit section.
    let mut available = section.and_then(column_width);
    // Writer defaults differ from Word's 11pt sans and 108-twip cell inset.
    let mut projected = doc.clone();
    let defaults = projected.definitions_mut().document_defaults.get_or_insert_default();
    let run = defaults.run.get_or_insert_default();
    use casual_doc_model::v1::{FontRef, FontName};
    run.font_ref.get_or_insert_with(|| FontRef::Named(FontName { name: "Liberation Serif".into() }));
    run.size_half_points.get_or_insert(24);
    // Missing Swiss faces use Writer's sans fallback when available. Do this
    // after registering embedded faces, and only on the layout copy.
    use casual_doc_model::v1::{FontFamilyKind, FontPitch, InlineNode};
    let mono = ["Liberation Mono", "Courier New", "DejaVu Sans Mono"].into_iter()
        .find(|family| shaper.has_family(family));
    if mono.is_some() || shaper.has_family("DejaVu Sans") || shaper.has_family("Arial Black") {
        let missing: std::collections::BTreeMap<_, _> = doc.definitions().font_table.iter()
            .filter(|f| (f.family == Some(FontFamilyKind::Swiss) || f.pitch == Some(FontPitch::Fixed))
                && !shaper.has_family(&f.name))
            .map(|f| (f.name.as_str(), f.pitch == Some(FontPitch::Fixed))).collect();
        // Windows can index Arial Black as a weight of Arial. Register the
        // installed face under its own family before choosing a substitute.
        #[cfg(windows)]
        if missing.values().any(|fixed| !fixed) && !shaper.has_family("Arial Black")
            && let Some(root) = std::env::var_os("SystemRoot")
            && let Ok(bytes) = std::fs::read(std::path::PathBuf::from(root).join("Fonts/ariblk.ttf"))
        {
            let _ = shaper.register_embedded_face(bytes, "Arial Black", true, false);
        }
        for block in projected.body_mut() {
            if let BlockNode::Paragraph(p) = block {
                let mut min_height = 0;
                for inline in &mut p.inlines {
                    if let InlineNode::Run(r) = inline
                        && let Some(FontRef::Named(face)) = &r.properties.font_ref
                        && let Some(&fixed) = missing.get(face.name.as_str())
                    {
                        if fixed {
                            if let Some(name) = mono {
                                r.properties.font_ref = Some(FontRef::Named(FontName { name: name.into() }));
                            }
                            continue;
                        }
                        let name = if r.properties.bold == Some(true) && shaper.has_family("Arial Black") {
                            "Arial Black"
                        } else if shaper.has_family("DejaVu Sans") {
                            "DejaVu Sans"
                        } else { continue };
                        if r.properties.bold == Some(true) && let Some(size) = r.properties.size_half_points {
                            // Writer's bold Swiss substitute (Arial Black) has a 1.100 em
                            // ascent and 0.309 em descent. Preserve its line box even
                            // when the system only exposes a lighter substitute.
                            min_height = min_height.max((size as i32 * 1409 + 50) / 100);
                        }
                        r.properties.font_ref = Some(FontRef::Named(FontName { name: name.into() }));
                    }
                }
                if min_height > 0 {
                    let spacing = p.properties.spacing.get_or_insert_default();
                    if spacing.line_percent.is_none() && spacing.line_rule.is_none() && spacing.line_twips.is_none() {
                        spacing.line_rule = Some(casual_doc_model::v1::LineRule::AtLeast);
                        spacing.line_twips = Some(min_height);
                    }
                }
            }
        }
    }
    // Writer overlaps adjacent paragraph margins. Resolve inherited spacing
    // first and leave contextual same-style suppression to the paginator.
    let cascade = casual_doc_layout::cascade::StyleCascade::new(doc.definitions());
    let mut previous: Option<(_, bool, i32)> = None;
    for block in projected.body_mut() {
        let BlockNode::Paragraph(p) = block else {
            previous = None;
            continue;
        };
        // Writer truncates grouped bitmap extents to whole twips. Keep
        // fractional offsets and the original EMUs in the editable model.
        for inline in &mut p.inlines {
            if let InlineNode::Group(group) = inline
                && group.transform.extent == group.transform.child_extent
            {
                for child in &mut group.children {
                    if let casual_doc_model::v1::GroupChild::Shape(shape) = child {
                        fragments::group_path(shape);
                    } else if let casual_doc_model::v1::GroupChild::Picture(pic) = child {
                        for span in [&mut pic.extent.width_emu, &mut pic.extent.height_emu] {
                            *span = fragments::group_extent(*span);
                        }
                    }
                }
            }
        }
        let resolved = cascade.resolve_paragraph(&p.properties);
        let style = cascade.paragraph_style(&p.properties);
        let contextual = resolved.contextual_spacing == Some(true);
        let spacing = resolved.spacing.unwrap_or_default();
        if let Some((prior_style, prior_contextual, after)) = previous
            && !(prior_style == style && (contextual || prior_contextual))
            && resolved.page_break_before != Some(true)
            && let Some(before) = spacing.before_twips
            && before > 0 && after > 0
        {
            p.properties.spacing.get_or_insert_default().before_twips = Some((before - after).max(0));
        }
        previous = resolved.section_break.is_none().then_some((style, contextual, spacing.after_twips.unwrap_or(0)));
    }
    // Measure the supplied blocks against the same projected font and
    // paragraph defaults the paginator will use, including empty marks.
    let mut body = std::mem::take(projected.body_mut());
    let layout = &projected;
    for (index, block) in doc.body().iter().enumerate() {
        if let BlockNode::Paragraph(p) = block {
            odt_wrap::restore_blank_lines(layout, shaper, &mut body[index], available.unwrap_or(9360) as i32);
            // A fallback symbol face can be much taller than the surrounding
            // text. Measure the text alone without changing its visible glyphs.
            if p.properties.numbering.is_some()
                && let [InlineNode::Run(run)] = p.inlines.as_slice()
                && run.text.starts_with(['☐', '☑', '☒'])
                && run.text.chars().count() > 1
                && p.properties.spacing.as_ref().is_some_and(|s| s.line_rule.is_none() && s.line_twips.is_none())
            {
                use casual_doc_layout::{block::BlockFragment, flow::build_galley_for_blocks, units::Twip};
                let mut sample = p.clone();
                if let InlineNode::Run(r) = &mut sample.inlines[0] { r.text.remove(0); }
                let fragments = build_galley_for_blocks(layout, shaper, &[BlockNode::Paragraph(sample)],
                    Twip(available.unwrap_or(9360) as i32));
                if let [BlockFragment::Paragraph { lines, .. }] = fragments.as_slice()
                    && let [line] = lines.lines.as_slice()
                    && let BlockNode::Paragraph(target) = &mut body[index]
                {
                    let spacing = target.properties.spacing.get_or_insert_default();
                    spacing.line_rule = Some(casual_doc_model::v1::LineRule::Exact);
                    spacing.line_twips = Some(line.height.raw());
                    spacing.line_percent = None;
                }
            }
            if section.is_some_and(|s| p.properties.section_break == Some(s.id)) {
                let Some(next) = runs.next() else { break };
                section = Some(next);
                available = column_width(next);
            }
            continue;
        }
        let BlockNode::Table(table) = block else { continue };
        let no_column_widths = table.grid.iter().all(|col| col.width_twips.is_none());
        let automatic = no_column_widths && table.properties.width.is_none()
            && table.properties.alignment.is_none() && table.properties.indent_twips.is_none();
        let merged_grid = !table.grid.is_empty()
            && table.grid.iter().all(|col| col.width_twips.is_some())
            && table.rows.iter().flat_map(|row| &row.cells).any(|cell|
                cell.properties.grid_span.unwrap_or(1)>1 || cell.properties.vertical_merge.is_some());
        let pct = table.properties.width.filter(|w| w.width_type == WidthType::Pct);
        let full_column = no_column_widths && pct.is_some_and(|w| w.value == 5000);
        if let BlockNode::Table(t) = &mut body[index] {
            normalize_odt_cells(t, layout, shaper, available.unwrap_or(9360) as i32);
            // Writer stores the merged perimeter on the origin cell. The
            // paginator resolves the bottom against the last continuation.
            use casual_doc_model::v1::VerticalMerge;
            let mut spans = std::collections::BTreeMap::new();
            for row in t.rows.iter_mut().rev() {
                let mut col = 0u64;
                for cell in &mut row.cells {
                    let props = &mut cell.properties;
                    let width = u64::from(props.grid_span.unwrap_or(1));
                    match props.vertical_merge {
                        Some(VerticalMerge::Continue) => {
                            spans.entry((col, width)).or_insert(&mut props.borders.bottom);
                        }
                        Some(VerticalMerge::Restart) => {
                            if let Some(bottom) = spans.remove(&(col, width)) && bottom.is_none() {
                                *bottom = props.borders.bottom.clone();
                            }
                        }
                        None => { spans.remove(&(col, width)); }
                    }
                    col += width;
                }
            }
            t.properties.cell_margins.start_twips.get_or_insert(0);
            t.properties.cell_margins.end_twips.get_or_insert(0);
            // A fixed grid without declared widths uses the current column's
            // available measure, including when rows flow to a wider column.
            if automatic || full_column || merged_grid {
                t.properties.layout = Some(TableLayout::Fixed);
            }
            if full_column {
                t.properties.width = None;
            } else if let (Some(width),Some(usable)) = (pct,available) {
                let twips = (usable * i64::from(width.value) / 5000).clamp(1,31680);
                t.properties.width = Some(TableWidth::dxa(twips as i32));
            }
        }
        // Splitting a row carries line breaks from the previous column. Move
        // rows that fit intact so the paginator reshapes them at the new width.
        if (automatic || full_column) && let Some(section) = section && section.columns.equal_width == Some(false)
            && let Some(narrow) = section.columns.columns.iter().map(|c| c.width_twips).min()
        {
            use casual_doc_layout::{block::BlockFragment, flow::build_galley_for_blocks, units::Twip};
            let margins = &section.page_margins;
            let capacity = section.page_size.height_twips
                .saturating_sub(margins.top_twips).saturating_sub(margins.bottom_twips);
            let measured = build_galley_for_blocks(layout, shaper, &body[index..=index], Twip(narrow));
            if let BlockNode::Table(t) = &mut body[index] {
                for (row, fragment) in t.rows.iter_mut().zip(measured) {
                    if let BlockFragment::TableRow {id, height, ..} = fragment
                        && row.id == id && height.raw() <= capacity {
                        row.properties.cant_split = true;
                    }
                }
            }
        }
    }
    *projected.body_mut() = body;
    projected
}

// Some section pagination paths lose the table-header context across a
// page break. Reuse the placed rows only when no reflow is necessary.
fn repeat_odt_headers(layout: &mut PaginatedLayout) {
    use casual_doc_layout::block::BlockFragment::TableRow;
    for i in 1..layout.pages.len() {
        let (before, rest) = layout.pages.split_at_mut(i);
        let prior = &before[i - 1];
        let page = &mut rest[0];
        let Some(first) = page.placed.first() else { continue };
        let TableRow { table, header: false, .. } = &first.fragment else { continue };
        if prior.section != page.section || prior.content_area.size.width != page.content_area.size.width
            || !page.footnotes.is_empty() || !page.anchored.is_empty() || !page.line_numbers.is_empty()
            || !page.separators.is_empty() || first.rect.origin != page.content_area.origin
            || !matches!(prior.placed.last().map(|r| &r.fragment), Some(TableRow { table: t, .. }) if t == table)
        { continue; }
        let headers: Vec<_> = prior.placed.iter().filter(|row|
            matches!(&row.fragment, TableRow { table: t, header: true, .. } if t == table)
        ).collect();
        if headers.is_empty() || headers.iter().any(|row| row.rect.size.width != first.rect.size.width) { continue; }
        let height = headers.iter().map(|r| i64::from(r.rect.size.height.raw())).sum::<i64>();
        if height <= 0 || page.placed.iter().any(|r| i64::from(r.rect.bottom().raw()) + height
            > i64::from(page.content_area.bottom().raw())) { continue; }
        let mut origin = first.rect.origin;
        for row in &mut page.placed { row.rect.origin.y.0 += height as i32; }
        page.placed.splice(0..0, headers.into_iter().map(|row| {
            let mut copy = row.clone();
            copy.rect.origin = origin;
            origin.y.0 += copy.rect.size.height.raw();
            copy
        }));
    }
}

impl OpenDocBackend {
    pub(super) fn ensure_layout(&mut self) -> OfficeResult<()> {
        let word_defaults = self.format == OfficeFormat::Docx && word_layout::needs_defaults(self);
        if self.viewer.is_none() {
            let current_text = self.views().iter().map(|p| p.text.len()).sum::<usize>();
            let original_text = self.originals.iter().map(|p| p.text.len()).sum::<usize>();
            let source_text = self.source.as_ref().map(|s| s.xml_text_bytes).unwrap_or(original_text);
            if source_text.saturating_sub(original_text).saturating_add(current_text) > 512 * 1024
                || self.artifact.document.node_ids().len() > 50_000 {
                return Err(OfficeError::limit("Document exceeds the native page layout budget; Source mode remains available"));
            }
            let mut shaper = ParleyShaper::without_system_fonts();
            if word_defaults || self.format == OfficeFormat::Odt && self.artifact.document.definitions().font_table.iter()
                .any(|f| (f.family == Some(casual_doc_model::v1::FontFamilyKind::Swiss)
                    || f.pitch == Some(casual_doc_model::v1::FontPitch::Fixed)
                    || f.name.eq_ignore_ascii_case("Arial"))
                    && !shaper.has_family(&f.name)) {
                shaper = ParleyShaper::new();
            }
            drop(casual_doc_layout::font_registry::register_embedded_fonts(
                &shaper, &self.artifact.document,
                |part| self.artifact.resources.as_map().get(part).map(Vec::as_slice),
            ));
            self.viewer = Some(NativePageLayout {
                layout: PaginatedLayout { pages: Vec::new() },
                shaper,
                cache: GalleyCache::default(),
                exact_lines: Default::default(),
                dirty: DirtySet::everything(),
                changed_pages: std::collections::BTreeSet::new(),
            });
        }
        let word_copy = (word_defaults && !self.viewer.as_ref().unwrap().dirty.is_empty())
            .then(|| word_layout::layout(self));
        let viewer = self.viewer.as_mut().unwrap();
        if !viewer.dirty.is_empty() {
            let previous_count = viewer.layout.pages.len();
            let previous = std::mem::replace(&mut viewer.layout, PaginatedLayout { pages: Vec::new() });
            let layout_copy = (self.format == OfficeFormat::Odt)
                .then(|| odt_table_layout(&self.artifact.document, &viewer.shaper));
            if let Some(doc) = &layout_copy {
                use casual_doc_model::v1::{LineRule, visit_paragraphs};
                let cascade = casual_doc_layout::cascade::StyleCascade::new(doc.definitions());
                let mut exact = std::collections::BTreeSet::new();
                visit_paragraphs(doc.body(), &mut |p| {
                    if cascade.resolve_paragraph(&p.properties).spacing
                        .is_some_and(|s| s.line_rule == Some(LineRule::Exact))
                    {
                        exact.insert(p.id);
                    }
                });
                viewer.exact_lines = exact.into();
            }
            let paragraph_shaper = odt_wrap::ParagraphShaper { inner: &viewer.shaper, word_defaults };
            let shaper: &dyn casual_doc_layout::text::LineShaper =
                if self.format == OfficeFormat::Odt || word_defaults { &paragraph_shaper } else { &viewer.shaper };
            let mut update = paginate_document_view_after_edit(
                layout_copy.as_ref().or(word_copy.as_ref()).unwrap_or(&self.artifact.document), shaper, &mut viewer.cache,
                &viewer.dirty, ReviewView::default(), Some(previous),
            );
            if layout_copy.is_some() { repeat_odt_headers(&mut update.layout); }
            // CRITICAL for future agents: keep the paginator's damage range.
            // A document revision does not invalidate every rendered page.
            // When pagination cannot resume, compare its returned old layout.
            if previous_count > 0 {
                if let Some(changed) = update.changed_pages {
                    viewer.changed_pages.extend(changed);
                } else if let Some(previous) = &update.previous {
                    viewer.changed_pages.extend((0..previous.pages.len().max(update.layout.pages.len()))
                        .filter(|index| previous.pages.get(*index) != update.layout.pages.get(*index)));
                } else {
                    viewer.changed_pages.extend(0..previous_count.max(update.layout.pages.len()));
                }
            }
            viewer.layout = update.layout;
            viewer.dirty = DirtySet::complete([]);
        }
        Ok(())
    }

    pub(super) fn layout_pages(&mut self) -> OfficeResult<Vec<PageInfo>> {
        self.ensure_layout()?;
        Ok(self.viewer.as_ref().unwrap().layout.pages.iter().enumerate().map(|(index, page)| PageInfo {
            index,
            width_points: f64::from(page.page_size.width.0) / 20.0,
            height_points: f64::from(page.page_size.height.0) / 20.0,
        }).collect())
    }

    pub(super) fn page_preview(&mut self, page: usize) -> OfficeResult<Option<PagePreview>> {
        self.ensure_layout()?;
        let viewer = self.viewer.as_ref().unwrap();
        let native = viewer.layout.pages.get(page)
            .ok_or_else(|| OfficeError::new(ErrorCode::InvalidPosition, "No such page"))?;
        let registry = viewer.shaper.registry();
        let fonts = RegistryFontSource::new(&registry);
        let mut scene = compose_page(native);
        // SVG canvas snapshots cannot advance animated images.
        if self.format == OfficeFormat::Odt && scene.items.iter().any(|item| {
            matches!(item, casual_doc_layout::display::PaintItem::Image { media, .. }
                if self.artifact.resources.as_map().get(media).is_some_and(|b| animation::candidate(b)))
        }) { return Ok(None); }
        let mut color_text = String::new();
        if !supports_vector_preview(&scene, &fonts) {
            if self.format != OfficeFormat::Docx || !word_layout::needs_defaults(self) {
                return Ok(None);
            }
            let Some(text) = word_layout::color_preview(self, &mut scene, &fonts) else {
                return Ok(None);
            };
            if !supports_vector_preview(&scene, &fonts) { return Ok(None); }
            color_text = text;
        }
        let background = self.artifact.document.background().map(|c| [c.r, c.g, c.b]).unwrap_or([255; 3]);
        let mut svg = casual_doc_render::svg::render_svg(
            &scene, native.page_size.width, native.page_size.height, background,
            &fonts, &Media(self.artifact.resources.as_map()),
            &casual_doc_render::svg::NoSvgText,
        );
        if !color_text.is_empty() {
            let Some(end) = svg.rfind("</svg>") else { return Ok(None) };
            svg.insert_str(end, &color_text);
        }
        Ok(Some(PagePreview { revision: Revision(0), page, svg, pages: self.layout_pages()? }))
    }

    pub(super) fn prepare_page_render(&mut self, page: usize, dpi: f32) -> OfficeResult<Box<dyn FnOnce() -> OfficeResult<Vec<u8>> + Send>> {
        self.ensure_layout()?;
        let viewer = self.viewer.as_ref().unwrap();
        let page = viewer.layout.pages.get(page)
            .ok_or_else(|| OfficeError::new(ErrorCode::InvalidPosition, "No such page"))?;
        let word_defaults = self.format == OfficeFormat::Docx && word_layout::needs_defaults(self);
        let exact_lines = viewer.exact_lines.clone();
        let grid = PageGrid::new(self.format, page.page_size.width.raw(), page.page_size.height.raw(), dpi);
        let PageGrid { width, height, .. } = grid;
        let page_twips = page.page_size.height.raw();
        let mut columns = Vec::new();
        if self.format == OfficeFormat::Odt
            && let Some(section) = self.artifact.document.definitions().sections.iter().find(|s| s.id == page.section)
            && section.columns.equal_width == Some(false)
        {
            let mut x = page.content_area.origin.x.0;
            let mut left = x;
            for col in &section.columns.columns {
                let end = x.saturating_add(col.width_twips as i32);
                let gap = col.space_twips.unwrap_or(0) as i32;
                let right = end.saturating_add(gap / 2);
                columns.push(ink::Column { left, end, right });
                left = right;
                x = end.saturating_add(gap);
            }
        }
        if u64::from(width) * u64::from(height) > 8_000_000 {
            return Err(OfficeError::limit("Page exceeds the raster pixel budget"));
        }
        let background = self.artifact.document.background().map(|c| [c.r, c.g, c.b]).unwrap_or([255; 3]);
        let registry = viewer.shaper.registry();
        let fonts = RegistryFontSource::new(&registry);
        let mut scene = compose_page(page);
        if self.format == OfficeFormat::Odt { odt_rules::align(page, &mut scene, dpi); }
        let mut media = std::collections::BTreeMap::new();
        for item in &scene.items {
            if let casual_doc_layout::display::PaintItem::Image { media: key, .. } = item {
                if !media.contains_key(key) {
                    if let Some(bytes) = self.artifact.resources.as_map().get(key) { media.insert(key.clone(), bytes.clone()); }
                }
            }
        }
        let odt = self.format == OfficeFormat::Odt;
        // Still and live frames use the same scene compositor. Switching to
        // fragment reconstruction changes unrelated glyph and vector pixels.
        let prepared_stills: std::collections::BTreeSet<_> = media.keys()
            .filter(|key| self.snapshot_media.contains(*key)).cloned().collect();
        let snapshot_page = !prepared_stills.is_empty();
        let writer_png = cfg!(windows) && odt && self.options.odt_writer_png_preview;
        // Keep document-supplied fonts on the existing Rust outline path.
        let grayscale_text = odt && exact_lines.is_empty()
            && columns.is_empty() && !self.artifact.document.definitions().font_table.iter()
                .any(|font| font.embedded.faces().into_iter().next().is_some());
        // Writer exports anchored bitmap tops one twip above their layout position.
        // Apply that offset before pixel rounding, leaving inline pictures alone.
        let anchored_images: std::collections::BTreeSet<_> = page.anchored.iter()
            .filter_map(|anchor| match &anchor.content {
                casual_doc_layout::page::AnchorContent::Image { media, .. } if odt =>
                    Some((media.clone(), anchor.rect.origin.x.0, anchor.rect.origin.y.0)),
                _ => None,
            }).collect();
        // CRITICAL for future agents: the snapshot owns only this page's resources.
        // Rasterization and PNG encoding must run AFTER the session lock is released.
        Ok(Box::new(move || {
            let native_surface = |scene: &_, resources: &_, masks: &static_image::Masks| {
                let mut surface = Surface::with_background(width, height, background)
                    .map_err(|e| super::source_package::invalid(format!("{e:?}")))?;
                masks.render(scene, &mut surface, |batch, target| {
                    render(batch, target, dpi, &fonts, &Media(resources));
                }).map_err(|e| super::source_package::invalid(format!("{e:?}")))?;
                Ok::<_, OfficeError>(surface)
            };
            if odt {
                let mut recovery_budget = 32 * 1024 * 1024;
                for bytes in media.values_mut() {
                    if let Some(decoded) = odt_png::recover(bytes, &mut recovery_budget) {
                        *bytes = decoded;
                    }
                }
                let mut keys = Vec::new();
                let mut tracks = Vec::new();
                let mut budget = 32 * 1024 * 1024usize;
                for (key, bytes) in &media {
                    if prepared_stills.contains(key) { continue; }
                    if let Some(track) = animation::decode(bytes, u64::from(width) * u64::from(height)) {
                        let cost = track.frames.iter().map(|f| f.buffer().len()).sum::<usize>();
                        if cost > budget || tracks.len() == 8 { break; }
                        budget -= cost;
                        keys.push(key.clone());
                        tracks.push(track);
                    }
                }
                while !tracks.is_empty() {
                    let originals: Vec<_> = keys.iter().map(|key| media.remove(key).unwrap()).collect();
                    let result = animation::encode(&tracks, width, height, |images| {
                        for (key, frame) in keys.iter().zip(images) {
                            let mut png = Vec::new();
                            frame.write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png).ok()?;
                            media.insert(key.clone(), png);
                        }
                        let surface = native_surface(&scene, &media, &static_image::Masks::default()).ok()?;
                        Some(surface.data().to_vec())
                    });
                    if let Some(png) = result { return Ok(png); }
                    media.extend(keys.iter().cloned().zip(originals));
                    // Incompatible loop counts cannot share one APNG timeline.
                    if tracks.len() == 1 { break; }
                    tracks.truncate(1);
                    keys.truncate(1);
                }
            }
            // A downscaled drawing can contain many adjacent bitmap fragments.
            // Render them on the same subpixel grid before filtering the page.
            let area = u64::from(width) * u64::from(height);
            let fragments_page = odt && media.len() > 2 && area <= 2_000_000;
            let masks = if snapshot_page || (grayscale_text && !fragments_page) {
                static_image::Masks::classify(&scene, &Media(&media), grid)
            } else { static_image::Masks::default() };
            let native_png = |scene: &_| native_surface(scene, &media, &masks)?.encode_png()
                .map_err(|e| super::source_package::invalid(format!("{e:?}")));
            if snapshot_page && !writer_png { return native_png(&scene); }
            // At low resolution, integrate small text over a 3x3 grid.
            // Never blur bitmap fragments or thin vector rules this way.
            let text_budget = area <= 8_000_000 / 9;
            let small_text = odt && !writer_png && media.is_empty() && text_budget
                && fragments::small_text_only(&scene.items, dpi);
            let mut underlay = None;
            let mut scene = scene;
            if small_text || fragments_page {
                fragments::align_ink(&mut scene, dpi);
            }
            if fragments_page {
                for item in &mut scene.items {
                    if let casual_doc_layout::display::PaintItem::Image {
                        rect, media: key, transform: None, crop: None, ..
                    } = item {
                        let anchored = anchored_images.contains(&(key.clone(), rect.origin.x.0, rect.origin.y.0));
                        let (sw, sh) = media.get(key).filter(|_| anchored)
                            .and_then(|bytes| image::ImageReader::with_format(
                                std::io::Cursor::new(bytes), image::ImageFormat::Png,
                            ).into_dimensions().ok()).unwrap_or_default();
                        (rect.origin.x.0, rect.size.width.0) =
                            pixel_edges(rect.origin.x.0, rect.size.width.0, dpi, sw, None);
                        (rect.origin.y.0, rect.size.height.0) =
                            pixel_edges(rect.origin.y.0.saturating_sub(i32::from(anchored)), rect.size.height.0, dpi, sh, Some(page_twips));
                    }
                }
                if let Some(decoded) = fragments::decode(&scene, &media, dpi) {
                    let text = if text_budget { fragments::take_text_layer(&mut scene, dpi) } else { None };
                    if let Some(base) = text.as_ref().and_then(|_| fragments::paint(&scene, &decoded, grid, background)) {
                        underlay = Some(base.into_raw());
                    } else {
                        let reduced = fragments::downsample(decoded)
                            .ok_or_else(|| super::source_package::invalid("Invalid page fragments"))?;
                        let mut surface = Surface::with_background(width, height, background)
                            .map_err(|e| super::source_package::invalid(format!("{e:?}")))?;
                        ink::align_polygons(&mut scene, dpi);
                        render(&scene, &mut surface, dpi, &fonts, &Media(&reduced));
                        if text.is_none() {
                            return surface.encode_png().map_err(|e| super::source_package::invalid(format!("{e:?}")));
                        };
                        underlay = Some(surface.data().to_vec());
                    }
                    if let Some(text) = text { scene = text; }
                }
            }
            let word_text = word_defaults && media.is_empty()
                && scene.items.iter().any(|item| matches!(item, casual_doc_layout::display::PaintItem::Glyphs { .. }));
            let mut pixels = if word_text || small_text || underlay.is_some() {
                ink::raster(&scene, &fonts, grid, background, underlay.as_deref(), &columns)
            } else if (grayscale_text || writer_png) && !fragments_page {
                let rotations = transformed_image::Frames::classify(&scene, &Media(&media), grid);
                let gradients = if odt {
                    gradient::Fills::classify(&scene, &self.gradients, grid, self.options.odt_writer_pdf_preview)
                } else { Default::default() };
                let raster = writer_png.then(|| text_rasterization::WriterPng::new(dpi));
                ink::grayscale::paint(&scene, &fonts, &Media(&media), grid, background, rotations, &masks, &gradients, raster)
            } else { None };
            if fragments_page || small_text || pixels.is_some() {
                let text_only = small_text || underlay.is_some();
                let scale = if text_only { 3 } else { 2 };
                let base = underlay.as_deref();

                let mut paint_dpi = dpi;
                if pixels.is_none() && text_only && let Some((paths, grid_dpi)) = ink::outlines(&scene, dpi, &fonts) {
                    pixels = coverage::render(&paths, width, height, background, base);
                    scene = paths;
                    paint_dpi = grid_dpi;
                }
                let filtered = if let Some(pixels) = pixels { pixels } else {
                    let mut high = if underlay.is_some() {
                        Surface::transparent(width * scale, height * scale)
                    } else {
                        Surface::with_background(width * scale, height * scale, background)
                    }
                        .map_err(|e| super::source_package::invalid(format!("{e:?}")))?;
                    render(&scene, &mut high, paint_dpi * scale as f32, &fonts, &Media(&media));
                    let source = image::ImageBuffer::<image::Rgba<u8>, _>::from_raw(width * scale, height * scale, high.data())
                        .ok_or_else(|| super::source_package::invalid("Invalid page buffer"))?;
                    let mut filtered = if text_only {
                        image::imageops::thumbnail(&source, width, height)
                    } else {
                        image::imageops::resize(&source, width, height, image::imageops::FilterType::CatmullRom)
                    };
                    if let Some(page) = underlay {
                        fragments::composite(&mut filtered, &page);
                    }
                    filtered
                };
                let mut png = std::io::Cursor::new(Vec::new());
                filtered.write_to(&mut png, image::ImageFormat::Png).map_err(super::source_package::invalid)?;
                return Ok(png.into_inner());
            }
            if odt { ink::align_baselines(&mut scene, dpi, &fonts, &exact_lines); }
            native_png(&scene)
        }))
    }
}
