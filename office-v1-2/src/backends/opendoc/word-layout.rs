//! Layout-only defaults for DOCX packages that omit the style sheet.
//! The metric Word profile is a fallback, never a replacement for explicit XML.
use super::OpenDocBackend;
use casual_doc_layout::{
    shape::ParleyShaper,
    text::{LineConstraints, LineLayout},
    units::Twip,
};
use casual_doc_model::v1::{Document, FontName, FontRef};
use skrifa::{FontRef as Face, raw::TableProvider};

pub(super) fn needs_defaults(backend: &OpenDocBackend) -> bool {
    let defs = backend.artifact.document.definitions();
    defs.document_defaults.is_none()
        && defs.styles.is_empty()
        && backend
            .source
            .as_ref()
            .is_some_and(|s| !s.parts.contains_key("word/styles.xml"))
}

pub(super) fn layout(backend: &OpenDocBackend) -> Document {
    let mut copy = backend.artifact.document.clone();
    let defs = copy.definitions_mut();
    let defaults = defs.document_defaults.get_or_insert_default();
    let run = defaults.run.get_or_insert_default();
    run.font_ref = Some(FontRef::Named(FontName {
        name: "Calibri".into(),
    }));
    run.size_half_points = Some(24);
    let spacing = defaults
        .paragraph
        .get_or_insert_default()
        .spacing
        .get_or_insert_default();
    // Word reports 13.9 points on the 12-point multiple-spacing scale.
    spacing.line_percent = Some(116);
    spacing.after_twips = Some(8 * 20);

    // The importer fills missing margins with one inch. Check the original
    // section before touching them: an explicit one-inch margin is intentional.
    if let Some(source) = &backend.source
        && let Some(bytes) = source.parts.get(&source.main_part)
        && let Ok(xml) = super::super::source_package::parse_xml(bytes, &backend.options)
    {
        let sections: Vec<_> = xml
            .descendants()
            .filter(|n| n.tag_name().name() == "sectPr")
            .collect();
        if sections.len() == defs.sections.len() {
            for (section, node) in defs.sections.iter_mut().zip(sections) {
                if node.children().any(|n| n.tag_name().name() == "pgMar") {
                    continue;
                }
                let mm = |value: i32| (value * 14400 + 127) / 254;
                let m = &mut section.page_margins;
                m.start_twips = mm(30);
                m.end_twips = mm(15);
                m.top_twips = mm(20);
                m.bottom_twips = mm(20);
            }
        }
    }
    copy
}

// Automatic Word spacing uses the tallest ascent and descent on the line.
// A fallback font can raise the baseline even for a single grapheme.
pub(super) fn align(shaper: &ParleyShaper, c: &LineConstraints, layout: &mut LineLayout) {
    if c.line_at_least.is_some()
        || c.line_exact.is_some()
        || c.line_grid_pitch.is_some()
        || c.line_height_percent != Some(116)
    {
        return;
    }
    let registry = shaper.registry();
    let mut offset = Twip::ZERO;
    for line in &mut layout.lines {
        let bounds =
            line.runs
                .iter()
                .filter(|r| !r.is_marker)
                .try_fold((0, 0), |(top, bottom), run| {
                    let face = registry.face(run.font)?;
                    let font = Face::from_index(face.bytes.as_slice(), face.index).ok()?;
                    let em = i64::from(font.head().ok()?.units_per_em());
                    let os = font.os2().ok()?;
                    if em == 0 || os.us_win_ascent() == 0 {
                        return None;
                    }
                    let metric = |v: u16| (i64::from(run.size.raw()) * i64::from(v) + em / 2) / em;
                    Some((
                        top.max(metric(os.us_win_ascent())),
                        bottom.max(metric(os.us_win_descent())),
                    ))
                });
        let mut shift = offset;
        if let Some((top, bottom)) =
            bounds.filter(|&(a, b)| a > 0 && a + b <= i64::from(line.height.raw()))
        {
            // Word's multiple line spacing is in 240ths of a line. Retain
            // the fractional multiple lost in the shaper's percent field.
            let height = Twip(((top + bottom) * 278 + 120).div_euclid(240) as i32).max(line.height);
            shift = shift + (Twip(top as i32) - line.ascent);
            offset = offset + (height - line.height);
            line.height = height;
            line.ascent = Twip(top as i32);
            line.descent = height - line.ascent;
        }
        for run in &mut line.runs {
            run.origin.y = run.origin.y + shift;
        }
    }
}

// SVG outlines omit COLR layers. For plain editable text, keep a color
// grapheme as a single SVG text element, using the original byte cluster.
// Never rasterize a full page while the edit session is locked.
pub(super) fn color_preview(
    backend: &OpenDocBackend,
    scene: &mut casual_doc_layout::display::DisplayList,
    fonts: &dyn casual_doc_render::GlyphSource,
) -> Option<String> {
    use casual_doc_layout::display::PaintItem;
    use casual_doc_model::v1::node_plain_text;
    use skrifa::{GlyphId, MetadataProvider};
    use std::{collections::BTreeMap, fmt::Write};
    use unicode_segmentation::UnicodeSegmentation;

    let paragraphs: BTreeMap<_, _> = backend
        .body_entries()
        .into_iter()
        .map(|(p, _)| (p.id, p))
        .collect();
    let mut texts = BTreeMap::new();
    let mut svg = String::new();
    for item in &mut scene.items {
        let PaintItem::Glyphs { run } = item else {
            return None;
        };
        let font = Face::from_index(fonts.font_data(run.font)?, fonts.face_index(run.font)).ok()?;
        let colors = font.color_glyphs();
        if !run
            .glyphs
            .iter()
            .any(|g| colors.get(GlyphId::new(g.id)).is_some())
        {
            continue;
        }
        if !super::ink::plain_run(run) {
            return None;
        }
        let id = run.node?;
        let paragraph = paragraphs.get(&id)?;
        let text = texts
            .entry(id)
            .or_insert_with(|| node_plain_text(&paragraph.inlines));
        let mut x = run.origin.x;
        let mut last = None;
        for glyph in &run.glyphs {
            colors.get(GlyphId::new(glyph.id))?;
            if last != Some(glyph.cluster) {
                let grapheme = text.get(glyph.cluster as usize..)?.graphemes(true).next()?;
                write!(
                    svg,
                    r#"<text x="{}" y="{}" font-size="{}" font-family="emoji">"#,
                    x.raw(),
                    run.origin.y.raw(),
                    run.size.raw()
                )
                .ok()?;
                for ch in grapheme.chars() {
                    write!(svg, "&#{};", ch as u32).ok()?;
                }
                svg.push_str("</text>");
                last = Some(glyph.cluster);
            }
            x = x + glyph.advance;
        }
        run.glyphs.clear();
    }
    scene
        .items
        .retain(|item| !matches!(item, PaintItem::Glyphs {run} if run.glyphs.is_empty()));
    Some(svg)
}
