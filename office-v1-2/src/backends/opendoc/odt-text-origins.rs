//! Resolve device origins from the immutable visual glyph sequence. Parley
//! owns shaping, bidi order, line breaking, caret positions and advances.
use casual_doc_layout::text::GlyphRun;
use skia_safe::Point;
use skrifa::{
    FontRef, GlyphId, MetadataProvider,
    instance::{LocationRef, Size},
};

pub(super) struct Positioned {
    pub ids: Vec<u16>,
    pub origins: Vec<Point>,
}

pub(super) fn position(run: &GlyphRun, face: FontRef<'_>, dpi: f32) -> Option<Positioned> {
    let units = face
        .metrics(Size::unscaled(), LocationRef::default())
        .units_per_em;
    if units == 0 || run.size.0 <= 0 {
        return None;
    }
    let metrics = face.glyph_metrics(Size::unscaled(), LocationRef::default());
    let scale = f64::from(dpi) / 1440.;
    let em = f64::from(run.size.0);
    let mut samples = Vec::with_capacity(run.glyphs.len());
    for g in &run.glyphs {
        let width = f64::from(metrics.advance_width(GlyphId::new(g.id))?) * em / f64::from(units);
        samples.push((width, f64::from(g.advance.0) - width.round()));
    }
    // Explicit tracking applies between glyphs. Recover its common value
    // independently of pair kerning. Never rewrite a shaped advance.
    let tracking = samples.last().map(|s| s.1).filter(|&spacing| {
        spacing != 0.
            && samples.len() > 1
            && samples.iter().filter(|s| s.1 == spacing).count() > samples.len() / 2
    });
    let baseline = (f64::from(run.origin.y.0) * scale).round() as f32;
    let mut pen = (f64::from(run.origin.x.0) * scale * 4.).round() / 4. + 1.;
    let mut ids = Vec::with_capacity(samples.len());
    let mut origins = Vec::with_capacity(samples.len());
    for (glyph, (width, adjustment)) in run.glyphs.iter().zip(samples) {
        ids.push(u16::try_from(glyph.id).ok()?);
        origins.push(Point::new((pen * 4.).round() as f32 / 4., baseline));
        let step = if run.bidi_level % 2 != 0 || glyph.advance.0 == 0 {
            f64::from(glyph.advance.0)
        } else {
            // Writer's print metrics use hundredths of a point (five per twip).
            (width * 5.).floor() / 5. + tracking.unwrap_or(adjustment)
        };
        pen += step * scale;
    }
    Some(Positioned { ids, origins })
}
