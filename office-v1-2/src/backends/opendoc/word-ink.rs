//! Word print-grid positioning for simple DOCX glyph runs.
use super::{GlyphRun, GlyphSource, Outline};
use skia_safe::{Canvas, Paint};
use skrifa::{
    FontRef, GlyphId, MetadataProvider,
    instance::{LocationRef, Size},
    outline::DrawSettings,
    raw::TableProvider,
};

// Ten fractional bits in the significand: beyond 2048 font units even
// integer control points can fall between representable coordinates.
pub(super) fn design_coord(v: f32) -> f32 {
    if v.abs() < 1024. {
        return v;
    }
    let step = 2_f32.powi(v.abs().log2().floor() as i32 - 10);
    (v / step).round_ties_even() * step
}

// One printer unit is 12/5 twips. Do not feed rounded ink sizes back into layout.
fn printer_units(twips: f64) -> f64 {
    (twips * 5. / 12.).round()
}

// Keep a subpixel remainder at the beginning of a text object. Approximate
// the PDF origin in thousandths of an inch, in printer units. Only the ink
// receives this adjustment; shaping and hit testing retain their twips.
fn origin_remainder(printer_x: f64) -> f64 {
    matrix_points(mil_grid(printer_x) * 72. / 600.) * 600. / 72. - printer_x
}

// Approximate the five significant digits of the exported text matrix.
// Limit the precision loss on large sheets to a hundredth of a point.
// Apply only to text origins, never to individual glyph advances.
fn matrix_points(points: f64) -> f64 {
    let places = (4. - points.abs().log10().floor()).clamp(2., 6.) as i32;
    let scale = 10_f64.powi(places);
    (points * scale).round() / scale
}

fn mil_grid(printer: f64) -> f64 {
    (printer * 1000. / 600.).round() * 600. / 1000.
}

// Only recover sub-twip ascender precision when a line has one set
// of font metrics. Fallback faces must share the composed baseline.
#[derive(Default)]
pub(super) struct Baselines(std::collections::BTreeMap<i32, Option<(u32, i32)>>);

impl Baselines {
    fn record(&mut self, run: &GlyphRun) {
        let face = Some((run.font.0, run.size.raw()));
        let entry = self.0.entry(run.origin.y.raw()).or_insert(face);
        if *entry != face {
            *entry = None;
        }
    }

    pub(super) fn from_scene(scene: &super::DisplayList) -> Self {
        let mut lines = Self::default();
        for item in &scene.items {
            if let super::PaintItem::Glyphs { run } = item {
                lines.record(run);
            }
        }
        lines
    }

    fn position(&self, run: &GlyphRun, font: &FontRef<'_>, units: f64) -> f64 {
        let y = f64::from(run.origin.y.raw());
        if self.0.get(&run.origin.y.raw()).is_some_and(Option::is_some)
            && let Ok(os) = font.os2()
            && os.us_win_ascent() > 0
        {
            let ascent = f64::from(os.us_win_ascent()) * f64::from(run.size.raw()) / units;
            return mil_grid((y - ascent.round() + ascent) / 2.4);
        }
        printer_units(y)
    }
}

// PDF glyph widths use thousandths of the drawn em. When an unadjusted
// width brings the next origin closer to its grid line, let it absorb the
// remainder. Never accumulate extra drift across a word boundary.
fn next_remainder(remainder: f64, width: f64, grid_step: f64, space: bool) -> f64 {
    if space {
        return 0.;
    }
    let candidate = remainder + width - grid_step;
    if candidate.abs() < remainder.abs() {
        candidate
    } else {
        remainder
    }
}

// Return false before painting when the run requires Skia's native bitmap
// or COLRv1 support. A failed outline aborts the whole scratch surface.
pub(super) fn draw(
    canvas: &Canvas,
    run: &GlyphRun,
    grid: super::super::PageGrid,
    fonts: &dyn GlyphSource,
    budget: &mut usize,
    line: &mut super::InkLine,
    baselines: &Baselines,
) -> Option<bool> {
    let font = FontRef::from_index(fonts.font_data(run.font)?, fonts.face_index(run.font)).ok()?;
    let outlines = font.outline_glyphs();
    let colors = font.color_glyphs();
    let colr = font.colr().ok();
    let cpal = font.cpal().ok();
    let bases = colr
        .as_ref()
        .and_then(|c| c.base_glyph_records()?.ok())
        .unwrap_or_default();
    let layers = colr
        .as_ref()
        .and_then(|c| c.layer_records()?.ok())
        .unwrap_or_default();
    let palette = cpal.as_ref().and_then(|c| {
        let offset = usize::from(c.color_record_indices().first()?.get());
        c.color_records_array()?
            .ok()?
            .get(offset..offset + usize::from(c.num_palette_entries()))
    });
    let records = |id: u32| {
        let i = bases
            .binary_search_by_key(&id, |b| u32::from(b.glyph_id().to_u16()))
            .ok()?;
        let start = usize::from(bases[i].first_layer_index());
        layers
            .get(start..start + usize::from(bases[i].num_layers()))
            .filter(|r| !r.is_empty())
    };
    for glyph in &run.glyphs {
        let id = GlyphId::new(glyph.id);
        if colors.get(id).is_some() {
            if palette.is_none() || records(glyph.id).is_none() {
                return Some(false);
            }
        } else if outlines.get(id).is_none() {
            return Some(false);
        }
    }
    let units = f64::from(font.head().ok()?.units_per_em());
    if units == 0. {
        return None;
    }
    let px = f64::from(grid.dpi) / 600.;
    let size = f64::from(run.size.raw());
    let drawn = printer_units(size);
    let scale = (drawn * px / units) as f32;
    // Text matrix Y is measured from the physical bottom of the page.
    let device_scale = f64::from(grid.dpi) / 72.;
    let top = baselines.position(run, &font, units) * 72. / 600.;
    let bottom = matrix_points(grid.page_height / device_scale - top);
    let y = grid.page_height as f32 - (bottom * device_scale) as f32;
    let metrics = font.glyph_metrics(Size::unscaled(), LocationRef::default());
    let mut nominal = f64::from(run.origin.x.raw());
    // A font fallback can split a word without starting a new line.
    let mut pen = f64::from(line.start(run.origin, run.size).start);
    let mut remainder = origin_remainder(printer_units(pen));
    let space = font.charmap().map(' ');
    let page = skia_safe::Rect::new(0., 0., grid.page_width as f32, grid.page_height as f32);
    let mut paint = Paint::default();
    paint.set_anti_alias(true);
    for glyph in &run.glyphs {
        let id = GlyphId::new(glyph.id);
        let grid_x = printer_units(pen);
        let x = ((grid_x + remainder) * px) as f32;
        let mut draw_layer = |id, [r, g, b, a]: [u8; 4]| {
            let mut path = Outline::<true>::default();
            outlines
                .get(id)?
                .draw(
                    DrawSettings::unhinted(Size::unscaled(), LocationRef::default()),
                    &mut path,
                )
                .ok()?;
            *budget = budget.checked_sub(path.0.count_verbs() + 1)?;
            if path.0.is_empty() {
                return Some(());
            }
            // Reapply the physical page clip between painted glyphs. The
            // antialiased intersection participates in Skia's coverage.
            canvas.clip_rect(page, None, true);
            paint.set_argb(a, r, g, b);
            canvas.save();
            canvas.translate((x, y)).scale((scale, -scale));
            canvas.draw_path(&path.0, &paint);
            canvas.restore();
            Some(())
        };
        if let Some(stack) = records(glyph.id) {
            // Word exports the flat COLR layer list in palette order even
            // when a newer gradient representation is also present.
            for layer in stack {
                let color = match layer.palette_index() {
                    0xffff => run.color,
                    index => {
                        let c = palette?.get(usize::from(index))?;
                        let alpha = (u16::from(c.alpha()) * u16::from(run.color[3]) + 127) / 255;
                        [c.red(), c.green(), c.blue(), alpha as u8]
                    }
                };
                // Each color layer is a separate paint operation; never
                // compound its clip with the next palette layer.
                canvas.save();
                let result = draw_layer(GlyphId::new(u32::from(layer.glyph_id().to_u16())), color);
                canvas.restore();
                result?;
            }
        } else {
            draw_layer(id, run.color)?;
        }
        // Preserve the shaper's kerning and tracking. Limit accumulated
        // advance rounding to one printer unit on long lines.
        let em_width = f64::from(metrics.advance_width(id)?) / units;
        let natural = em_width * size;
        let advance = f64::from(glyph.advance.raw());
        nominal += advance;
        pen = (pen + printer_units(natural) * 2.4 + advance - natural.round())
            .clamp(nominal - 2.4, nominal + 2.4);
        remainder = next_remainder(
            remainder,
            (em_width * 1000.).round() * drawn / 1000.,
            printer_units(pen) - grid_x,
            space == Some(id),
        );
    }
    line.end = Some((run.origin.y.raw(), nominal as i32, pen as f32));
    Some(true)
}

#[test]
fn word_print_size_rounds_only_the_ink() {
    assert_eq!(printer_units(220.), 92.);
    assert_eq!(printer_units(240.), 100.);
    assert_eq!(printer_units(250.), 104.);
}

#[test]
fn fractional_origin_does_not_drift_across_a_word() {
    let phase = origin_remainder(19.);
    assert!((phase - 0.2).abs() < 1e-12);
    assert_eq!(next_remainder(phase, 51., 50., false), phase);
    assert!(next_remainder(phase, 49.8, 50., false).abs() < 1e-12);
    assert_eq!(next_remainder(phase, 25., 25., true), 0.);
    assert!(origin_remainder(30.).abs() < 1e-12);
}

#[test]
fn text_matrix_precision_preserves_small_origins() {
    assert_eq!(matrix_points(0.), 0.);
    assert_eq!(matrix_points(37.416), 37.416);
    assert_eq!(matrix_points(-327.416), -327.42);
    assert_eq!(matrix_points(1370.416), 1370.42);
}

#[test]
fn large_design_coordinates_use_even_ties() {
    assert_eq!(design_coord(701.5), 701.5);
    assert_eq!(design_coord(1024.5), 1024.);
    assert_eq!(design_coord(2049.), 2048.);
    assert_eq!(design_coord(-2051.), -2052.);
    assert_eq!(design_coord(4099.), 4100.);
}
