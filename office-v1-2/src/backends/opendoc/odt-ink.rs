//! Rasterize small Writer text at fractional device coordinates.
//! Only the transient paint list changes. Keep original glyph advances,
//! clipping, text selection and font resolution in the shared layout.
#[path = "odt-grayscale.rs"]
pub(super) mod grayscale;
#[path = "word-ink.rs"]
mod word_ink;
use casual_doc_layout::{
    display::{Color, DisplayList, Fill, PaintItem, PathCommand, ShapeGeometry},
    text::GlyphRun,
    units::{Point, Twip},
};
use casual_doc_model::v1::FillRule;
use casual_doc_render::GlyphSource;
use skrifa::{
    FontRef, GlyphId, MetadataProvider,
    instance::{LocationRef, Size},
    outline::{DrawSettings, OutlinePen},
};

// One temporary coordinate unit is 1/256 of a final device pixel. Pass
// the matching DPI to the normal path painter, including for clip boxes.
pub(super) const GRID: f32 = 256.0;
pub(super) const ROWS: f32 = 4.0;
const MAX_COMMANDS: usize = 100_000;

pub(super) fn outlines(
    scene: &DisplayList,
    dpi: f32,
    fonts: &dyn GlyphSource,
) -> Option<(DisplayList, f32)> {
    let mut list = DisplayList::new();
    let mut budget = MAX_COMMANDS;
    let mut items = scene.items.iter().peekable();
    while let Some(item) = items.next() {
        // Empty clips can have sentinel bounds outside the subpixel grid.
        if matches!(item, PaintItem::PushClip(_))
            && matches!(items.peek(), Some(PaintItem::PopClip))
        {
            items.next();
            continue;
        }
        match item {
            PaintItem::PushClip(rect) => {
                let mut rect = *rect;
                for value in [
                    &mut rect.origin.x,
                    &mut rect.origin.y,
                    &mut rect.size.width,
                    &mut rect.size.height,
                ] {
                    let scaled = value.to_device_px(dpi) * GRID;
                    if scaled.abs() >= i32::MAX as f32 / 2.0 {
                        return None;
                    }
                    *value = Twip(scaled.round() as i32);
                }
                list.items.push(PaintItem::PushClip(rect));
            }
            PaintItem::PopClip => list.items.push(PaintItem::PopClip),
            PaintItem::Glyphs { run } => {
                let commands = glyph_path(run, dpi, fonts, budget)?;
                budget -= commands.len();
                if commands.is_empty() {
                    continue;
                }
                let [r, g, b, a] = run.color;
                list.items.push(PaintItem::Shape {
                    geometry: ShapeGeometry::Path {
                        commands,
                        closed: false,
                        fill_rule: FillRule::NonZero,
                    },
                    fill: Some(Fill::Solid(Color { r, g, b, a })),
                    stroke: None,
                    head_end: None,
                    tail_end: None,
                    transform: None,
                });
            }
            _ => return None,
        }
    }
    Some((list, 1440.0 / GRID))
}

fn glyph_path(
    run: &GlyphRun,
    dpi: f32,
    fonts: &dyn GlyphSource,
    limit: usize,
) -> Option<Vec<PathCommand>> {
    let (font, scale, _) = outline_font(run, dpi, fonts)?;
    let outlines = font.outline_glyphs();
    let colors = font.color_glyphs();
    let mut pen = InkPen {
        scale,
        x: run.origin.x.to_device_px(dpi),
        y: run.origin.y.to_device_px(dpi),
        commands: Vec::new(),
        limit,
    };
    for glyph in &run.glyphs {
        let id = GlyphId::new(glyph.id);
        if colors.get(id).is_some() {
            return None;
        }
        outlines
            .get(id)?
            .draw(
                DrawSettings::unhinted(Size::unscaled(), LocationRef::default()),
                &mut pen,
            )
            .ok()?;
        if pen.commands.len() > limit {
            return None;
        }
        pen.x += glyph.advance.to_device_px(dpi);
    }
    Some(pen.commands)
}

// Preserve curve controls and snap only the contour endpoints.
fn grid_point(x: f32, y: f32, endpoint: bool) -> Point {
    let vertical = if endpoint { ROWS } else { GRID };
    Point::new(
        Twip((x * GRID).floor() as i32),
        Twip(((y * vertical).round() * (GRID / vertical)) as i32),
    )
}

struct InkPen {
    scale: f32,
    x: f32,
    y: f32,
    commands: Vec<PathCommand>,
    limit: usize,
}
impl InkPen {
    fn point(&self, x: f32, y: f32, endpoint: bool) -> Point {
        grid_point(self.x + x * self.scale, self.y - y * self.scale, endpoint)
    }
    fn emit(&mut self, command: PathCommand) {
        if self.commands.len() <= self.limit {
            self.commands.push(command)
        }
    }
}
impl OutlinePen for InkPen {
    fn move_to(&mut self, x: f32, y: f32) {
        self.emit(PathCommand::MoveTo {
            point: self.point(x, y, true),
        })
    }
    fn line_to(&mut self, x: f32, y: f32) {
        self.emit(PathCommand::LineTo {
            point: self.point(x, y, true),
        })
    }
    fn quad_to(&mut self, a: f32, b: f32, x: f32, y: f32) {
        self.emit(PathCommand::QuadTo {
            control: self.point(a, b, false),
            point: self.point(x, y, true),
        })
    }
    fn curve_to(&mut self, a: f32, b: f32, c: f32, d: f32, x: f32, y: f32) {
        self.emit(PathCommand::CubicTo {
            control1: self.point(a, b, false),
            control2: self.point(c, d, false),
            point: self.point(x, y, true),
        })
    }
    fn close(&mut self) {
        self.emit(PathCommand::Close)
    }
}

#[test]
fn only_endpoints_use_quarter_pixel_rows() {
    let pen = InkPen {
        scale: 1.0,
        x: 0.125,
        y: 10.0,
        commands: Vec::new(),
        limit: 10,
    };
    assert_eq!(pen.point(0., 0.2, true), Point::new(Twip(32), Twip(2496)));
    assert_eq!(pen.point(0., 0.2, false), Point::new(Twip(32), Twip(2509)));
}

// Writer also stores lettering as polygon outlines in grouped drawings.
// Snap these in place so overlapping pictures retain their paint order.
// Leave rectangles, strokes, transformed objects and mixed curves alone.
pub(super) fn align_polygons(scene: &mut DisplayList, dpi: f32) {
    for item in &mut scene.items {
        let PaintItem::Shape {
            geometry: ShapeGeometry::Path { commands, .. },
            fill: Some(Fill::Solid(_)),
            stroke: None,
            transform: None,
            ..
        } = item
        else {
            continue;
        };
        let mut previous = None;
        let mut diagonal = false;
        let polygon = commands.iter().all(|cmd| {
            match *cmd {
                PathCommand::MoveTo { point } => previous = Some(point),
                PathCommand::LineTo { point } => {
                    diagonal |= previous.is_some_and(|p| p.x != point.x && p.y != point.y);
                    previous = Some(point);
                }
                PathCommand::Close => previous = None,
                _ => return false,
            }
            true
        });
        if polygon && diagonal {
            for cmd in commands {
                *cmd = cmd.map(|mut p| {
                    let row = (p.y.to_device_px(dpi) * ROWS).round();
                    p.y = Twip((row * 1440.0 / (dpi * ROWS)).round() as i32);
                    p
                });
            }
        }
    }
}

#[test]
fn polygon_rows_preserve_paint_order_and_rectangles() {
    let point = |x, y| Point::new(Twip(x), Twip(y));
    let shape = |x| PaintItem::Shape {
        geometry: ShapeGeometry::Path {
            commands: vec![
                PathCommand::MoveTo { point: point(0, 3) },
                PathCommand::LineTo {
                    point: point(x, 33),
                },
                PathCommand::LineTo {
                    point: point(30, 33),
                },
                PathCommand::LineTo {
                    point: point(30, 3),
                },
                PathCommand::Close,
            ],
            closed: true,
            fill_rule: FillRule::NonZero,
        },
        fill: Some(Fill::Solid(Color::BLACK)),
        stroke: None,
        transform: None,
        head_end: None,
        tail_end: None,
    };
    let mut list = DisplayList {
        items: vec![shape(10), shape(0)],
    };
    align_polygons(&mut list, 72.);
    let start = |i: usize| {
        let PaintItem::Shape {
            geometry: ShapeGeometry::Path { commands, .. },
            ..
        } = &list.items[i]
        else {
            panic!()
        };
        commands[0].endpoint().unwrap()
    };
    assert_eq!(start(0), point(0, 5));
    assert_eq!(start(1), point(0, 3));
}

// Writer's direct raster path places these faces on the containing pixel row.
// Resolve the actual face once per page. Leave fractional coverage, layout,
// caret positions and the supersampled paint path alone.
pub(super) fn align_baselines(
    scene: &mut DisplayList,
    dpi: f32,
    fonts: &dyn GlyphSource,
    exact_lines: &std::collections::BTreeSet<casual_doc_model::NodeId>,
) {
    use skrifa::string::StringId;
    let mut faces = std::collections::BTreeMap::new();
    let scale = f64::from(dpi) / 1440.;
    for item in &mut scene.items {
        let PaintItem::Glyphs { run } = item else { continue };
        // Exact line heights already fix the baseline relative to the paragraph.
        if run.node.is_some_and(|id| exact_lines.contains(&id)) { continue; }
        let align = faces.entry(run.font.0).or_insert_with(|| {
            let Some(data) = fonts.font_data(run.font) else { return false };
            let Ok(font) = FontRef::from_index(data, fonts.face_index(run.font)) else { return false };
            font.localized_strings(StringId::FAMILY_NAME).any(|name| {
                matches!(name.to_string().as_str(), "Liberation Serif" | "Arial Black" | "Yu Gothic" | "DejaVu Sans")
            })
        });
        if *align {
            if plain_run(run) && run.size.to_device_px(dpi) > 12. {
                align_display_advances(run, fonts);
            }
            let y = f64::from(run.origin.y.0) * scale;
            run.origin.y.0 = (y.floor() / scale).round() as i32;
        }
    }
}

// The mixed-page painter accepts whole twips. Accumulate fractional font
// widths before rounding each origin, just as the small-text painter does.
// Preserve explicit tracking, kerning and justification from the shaper.
fn align_display_advances(run: &mut GlyphRun, fonts: &dyn GlyphSource) -> Option<()> {
    let data = fonts.font_data(run.font)?;
    let font = FontRef::from_index(data, fonts.face_index(run.font)).ok()?;
    let units = font.metrics(Size::unscaled(), LocationRef::default()).units_per_em;
    if units == 0 { return None; }
    let metrics = font.glyph_metrics(Size::unscaled(), LocationRef::default());
    let mut pen = InkLine::default().start(run.origin, run.size);
    let mut positions = Vec::with_capacity(run.glyphs.len());
    for glyph in &run.glyphs {
        let width = metrics.advance_width(GlyphId::new(glyph.id))?;
        let natural = width * run.size.0 as f32 / f32::from(units);
        if glyph.advance.0.abs_diff(natural.round() as i32) > 1 {
            return None;
        }
        positions.push(pen.next(glyph.advance, natural).round() as i32);
    }
    positions.push(run.origin.x.0.saturating_add(pen.shaped));
    for (glyph, pair) in run.glyphs.iter_mut().zip(positions.windows(2)) {
        glyph.advance = Twip(pair[1].saturating_sub(pair[0]));
    }
    Some(())
}

pub(super) fn plain_run(run: &GlyphRun) -> bool {
    run.bidi_level == 0 && !run.decoration.underline && simple_glyphs(run)
}

fn simple_glyphs(run: &GlyphRun) -> bool {
    let d = &run.decoration;
    !(run.character_scale_percent != 100
        || d.strikethrough
        || d.double_strike
        || d.emphasis.is_some()
        || d.border.is_some()
        || !d.effects.is_empty()
        || run.highlight.is_some()
        || run.shading.is_some())
}

fn outline_font<'a>(
    run: &GlyphRun,
    dpi: f32,
    fonts: &'a dyn GlyphSource,
) -> Option<(FontRef<'a>, f32, u16)> {
    let size = run.size.to_device_px(dpi);
    if !(6.0..=12.0).contains(&size) || !plain_run(run) {
        return None;
    }
    let font = FontRef::from_index(fonts.font_data(run.font)?, fonts.face_index(run.font)).ok()?;
    if !font.bitmap_strikes().is_empty() {
        return None;
    }
    let units = font
        .metrics(Size::unscaled(), LocationRef::default())
        .units_per_em;
    if units == 0 {
        return None;
    }
    Some((font, size / f32::from(units), units))
}

// Paint each glyph separately at its original fractional position. Combining
// contours across glyphs changes edge coverage and can cancel overlapping ink.
#[derive(Default)]
struct Outline<const WORD: bool>(skia_safe::Path);
impl<const WORD: bool> Outline<WORD> {
    fn point(x: f32, y: f32) -> (f32, f32) {
        if WORD {
            (word_ink::design_coord(x), word_ink::design_coord(y))
        } else {
            (x, y)
        }
    }
}

impl<const WORD: bool> OutlinePen for Outline<WORD> {
    fn move_to(&mut self, x: f32, y: f32) {
        self.0.move_to(Self::point(x, y));
    }
    fn line_to(&mut self, x: f32, y: f32) {
        self.0.line_to(Self::point(x, y));
    }
    fn quad_to(&mut self, a: f32, b: f32, x: f32, y: f32) {
        if WORD {
            self.0.quad_to(Self::point(a, b), Self::point(x, y));
            return;
        }
        // Half-precision outline coordinates have ten fraction bits.
        // Above 2^10, implied half-unit points round to even integers.
        let grid = |v: f32| {
            if v.abs() >= 1024. {
                v.round_ties_even()
            } else {
                v
            }
        };
        self.0.quad_to((a, b), (grid(x), grid(y)));
    }
    fn curve_to(&mut self, a: f32, b: f32, c: f32, d: f32, x: f32, y: f32) {
        self.0.cubic_to(Self::point(a, b), Self::point(c, d), Self::point(x, y));
    }
    fn close(&mut self) {
        self.0.close();
    }
}
pub(super) fn raster(
    scene: &DisplayList,
    fonts: &dyn GlyphSource,
    grid: super::PageGrid,
    background: [u8; 3],
    underlay: Option<&[u8]>,
    columns: &[Column],
) -> Option<image::RgbaImage> {
    let super::PageGrid { width, height, dpi, .. } = grid;
    use skia_safe::{AlphaType, ColorType, ImageInfo, Paint, surfaces};
    let [r, g, b] = background;
    let mut result = image::RgbaImage::from_pixel(width, height, image::Rgba([r, g, b, 255]));
    if let Some(data) = underlay {
        result.copy_from_slice(data);
    }
    let info = ImageInfo::new(
        (width as i32, height as i32),
        ColorType::RGBA8888,
        AlphaType::Premul,
        None,
    );
    let mut surface = surfaces::wrap_pixels(&info, &mut result, None, None)?;
    let canvas = surface.canvas();
    let mut paint = Paint::default();
    paint.set_anti_alias(true);
    let mut budget = MAX_COMMANDS;
    let mut line = InkLine::default();
    let mut typefaces = std::collections::BTreeMap::new();
    let baselines = (grid.format == super::OfficeFormat::Docx)
        .then(|| word_ink::Baselines::from_scene(scene));
    let mut clipped = None;
    let mut items = scene.items.iter().peekable();
    while let Some(item) = items.next() {
        if matches!(item, PaintItem::PushClip(_))
            && matches!(items.peek(), Some(PaintItem::PopClip))
        {
            items.next();
            continue;
        }
        let PaintItem::Glyphs { run } = item else {
            return None;
        };
        if let Some(baselines) = &baselines {
            if !plain_run(run) { return None; }
            canvas.save();
            let painted = word_ink::draw(canvas, run, grid, fonts, &mut budget, &mut line, baselines);
            canvas.restore();
            if painted? {
                continue;
            }
            line.end = None;
            // Let Skia transform COLR layers in font units before scaling to
            // device pixels. Preserve Parley's advances and fallback faces.
            let face = typefaces.entry(run.font.0).or_insert_with(|| {
                skia_safe::FontMgr::new().new_from_data(
                    fonts.font_data(run.font)?, fonts.face_index(run.font) as usize,
                )
            }).as_ref()?;
            let mut font = skia_safe::Font::new(face.clone(), run.size.to_device_px(dpi));
            font.set_subpixel(true).set_hinting(skia_safe::FontHinting::None);
            let mut ids = Vec::with_capacity(run.glyphs.len());
            let mut points = Vec::with_capacity(run.glyphs.len());
            let mut pen = Twip::ZERO;
            for glyph in &run.glyphs {
                ids.push(u16::try_from(glyph.id).ok()?);
                points.push(skia_safe::Point::new(pen.to_device_px(dpi), 0.));
                pen = pen + glyph.advance;
            }
            let [r, g, b, a] = run.color;
            paint.set_argb(a, r, g, b);
            canvas.draw_glyphs_at(&ids, points.as_slice(),
                (run.origin.x.to_device_px(dpi), run.origin.y.to_device_px(dpi)), &font, &paint);
            continue;
        }
        let (font, scale, units) = outline_font(run, dpi, fonts)?;
        let outlines = font.outline_glyphs();
        let colors = font.color_glyphs();
        let [r, g, b, a] = run.color;
        paint.set_argb(a, r, g, b);
        let metrics = font.glyph_metrics(Size::unscaled(), LocationRef::default());

        let column = columns
            .iter()
            .find(|c| run.origin.x.0 >= c.left && run.origin.x.0 < c.right);
        if clipped.is_some() && clipped != column {
            canvas.restore();
            clipped = None;
        }
        if let Some(c) = column
            && clipped.is_none()
        {
            let end = run
                .glyphs
                .iter()
                .fold(run.origin.x.0, |x, g| x.saturating_add(g.advance.0));
            if end.saturating_add(run.size.0) >= c.end {
                canvas.save();
                clipped = column;
            }
        }
        let mut positions = line.start(run.origin, run.size);
        let y = grid.from_top(run.origin.y.0);
        for glyph in &run.glyphs {
            let id = GlyphId::new(glyph.id);
            if colors.get(id).is_some() {
                return None;
            }
            let mut path = Outline::<false>::default();
            outlines
                .get(id)?
                .draw(
                    DrawSettings::unhinted(Size::unscaled(), LocationRef::default()),
                    &mut path,
                )
                .ok()?;
            budget = budget.checked_sub(path.0.count_verbs() + 1)?;

            let natural = metrics.advance_width(id)? * run.size.0 as f32 / f32::from(units);
            let x = positions.next(glyph.advance, natural) * dpi / 1440.;
            // Canvas restores the active column clip after painting each
            // outline. Fractional edges accumulate coverage on reapplication.
            if let Some(c) = clipped
                && !path.0.is_empty()
            {
                canvas.clip_rect(
                    skia_safe::Rect::new(
                        Twip(c.left).to_device_px(dpi),
                        0.,
                        Twip(c.right.saturating_sub(1)).to_device_px(dpi),
                        height as f32,
                    ),
                    None,
                    true,
                );
            }
            if clipped.is_none()
                && let Some((rect, _, _)) = path.0.is_rect()
                && rect.width() > rect.height()
            {
                // Rectangles bypass the path scan converter. Match its row
                // grid for horizontal bars without erasing hairlines.
                let (top, bottom) = bar_rows(y - rect.bottom * scale, y - rect.top * scale);
                canvas.draw_rect(
                    skia_safe::Rect::new(
                        x + rect.left * scale,
                        top,
                        x + rect.right * scale,
                        bottom,
                    ),
                    &paint,
                );
            } else {
                canvas.save();
                canvas.translate((x, y)).scale((scale, -scale));
                canvas.draw_path(&path.0, &paint);
                canvas.restore();
            }
        }
        line.finish(positions);
    }
    if clipped.is_some() {
        canvas.restore();
    }
    drop(surface);
    Some(result)
}

fn bar_rows(top: f32, bottom: f32) -> (f32, f32) {
    let snap = |v: f32| (v * ROWS).round() / ROWS;
    let (a, b) = (snap(top), snap(bottom));
    if b > a { (a, b) } else { (top, bottom) }
}

// Keep the original text layout for editing and hit testing. Adjacent
// Writer runs can differ by a twip at a boundary because their advances
// and origins were rounded separately.
#[derive(Default)]
struct InkLine {
    end: Option<(i32, i32, f32)>,
}
impl InkLine {
    fn start(&self, origin: Point, size: Twip) -> InkPositions {
        let x = origin.x.0;
        let start = self
            .end
            // A long run can accumulate more than two twips of error in
            // individually rounded advances. Its natural end still abuts
            // the next run even when the integer sum no longer does.
            .filter(|(y, end, pen)| *y == origin.y.0 &&
                (end.abs_diff(x) <= 2 || (*pen - x as f32).abs() <= 1.))
            .map_or(x as f32, |(_, _, pen)| {
                pen.clamp(x as f32 - 1., x as f32 + 1.)
            });
        InkPositions {
            origin,
            start,
            em: size.0 as f32,
            shaped: 0,
            advance: 0.,
            offset: 0.,
            count: 0,
            tracking: 0.,
        }
    }
    fn finish(&mut self, p: InkPositions) {
        let mut width = p.advance.floor();
        // A single negatively tracked glyph has no internal gap.
        if p.count == 1 && p.tracking < 0. {
            width = p.advance.ceil();
        }
        self.end = Some((
            p.origin.y.0,
            p.origin.x.0.saturating_add(p.shaped),
            p.start + width,
        ));
    }
}

struct InkPositions {
    origin: Point,
    start: f32,
    em: f32,
    shaped: i32,
    advance: f32,
    offset: f32,
    count: usize,
    tracking: f32,
}
impl InkPositions {
    fn next(&mut self, shaped: Twip, natural: f32) -> f32 {
        let nominal = self.origin.x.0 as f32 + self.shaped as f32;
        let x = (self.start + self.offset * self.em / 1000.).clamp(nominal - 2., nominal + 2.);
        // Quantize width and spacing separately on the outline path.
        let step = self.advance_twips(shaped, natural, false);
        self.offset +=
            (natural * 1000. / self.em).floor() + ((step - natural) * 1000. / self.em).trunc();
        x
    }

    fn advance_twips(&mut self, shaped: Twip, natural: f32, rtl: bool) -> f32 {
        self.shaped = self.shaped.saturating_add(shaped.0);
        self.tracking = shaped.0 as f32 - natural.round();
        self.count += 1;
        let next = self.advance + natural + self.tracking;
        let step = if rtl {
            next.round() - self.advance.round()
        } else {
            next.floor() - self.advance.floor()
        };
        self.advance = next;
        step
    }
}

#[test]
fn fractional_ink_positions_keep_adjusted_spacing() {
    let mut line = InkLine::default();
    let start = |x, y| Point::new(Twip(x), Twip(y));
    let mut p = line.start(start(12, 30), Twip(200));
    assert_eq!(p.next(Twip(76), 75.75), 12.);
    assert_eq!(p.next(Twip(73), 75.75), 87.);
    line.finish(p);
    assert_eq!(line.start(start(161, 30), Twip(200)).start, 160.);
    assert_eq!(line.start(start(161, 40), Twip(200)).start, 161.);
    assert_eq!(line.start(start(180, 30), Twip(200)).start, 180.);
}

#[test]
fn horizontal_ink_retains_hairlines() {
    assert_eq!(bar_rows(1.01, 1.08), (1.01, 1.08));
    assert_eq!(bar_rows(1.24, 1.94), (1.25, 2.));
}

#[derive(PartialEq)]
pub(super) struct Column {
    pub left: i32,
    pub end: i32,
    pub right: i32,
}
