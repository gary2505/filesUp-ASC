// Grayscale text on mixed Writer pages. Keep display order across decorations,
// images and cell rules. Unsupported scenes return to the normal painter.
use super::{InkLine, simple_glyphs};
use casual_doc_layout::display::{DisplayList, PaintItem};
use casual_doc_render::{GlyphSource, MediaSource, Surface, render};
use freetype::{Library, Matrix, Vector, face::LoadFlag};
use image::{Rgba, RgbaImage};
use skrifa::{
    FontRef, GlyphId, MetadataProvider,
    instance::{LocationRef, Size},
};
use std::collections::BTreeMap;

pub(in super::super) fn paint(
    scene: &DisplayList,
    fonts: &dyn GlyphSource,
    media: &dyn MediaSource,
    grid: super::super::PageGrid,
    background: [u8; 3],
    mut rotations: super::super::transformed_image::Frames<'_>,
    masks: &super::super::static_image::Masks,
    gradients: &super::super::gradient::Fills,
    mut raster: Option<super::super::text_rasterization::WriterPng>,
) -> Option<RgbaImage> {
    let super::super::PageGrid {
        width, height, dpi, ..
    } = grid;
    let supported = |item: &PaintItem| {
        let PaintItem::Glyphs { run } = item else {
            return false;
        };
        let size = run.size.to_device_px(dpi);
        let decoration = &run.decoration;
        let hairline = decoration.underline_style == casual_doc_model::v1::UnderlineStyle::Single
            && size <= 12.;
        simple_glyphs(run) && (6.0..=96.).contains(&size) && (!decoration.underline || hairline)
    };
    if (!scene.items.iter().any(supported) && rotations.is_empty() && gradients.is_empty())
        || !scene.items.iter().enumerate().all(|(index, item)| {
            gradients.has(index) ||
            matches!(
                item,
                PaintItem::Glyphs { .. }
                    | PaintItem::Rect { .. }
                    | PaintItem::Image { .. }
                    | PaintItem::Line { .. }
            )
        })
    {
        return None;
    }
    // Limit total temporary surface work, including interleaved graphics.
    let mut layers = 0;
    let mut regular = false;
    for item in &scene.items {
        if matches!(item, PaintItem::Image { .. }) {
            regular = false;
            layers += 1;
            continue;
        }
        let next = !supported(item);
        if next && !regular {
            layers += 1;
        }
        regular = next;
    }
    if u64::from(width) * u64::from(height) * layers > 8_000_000 {
        return None;
    }
    let lib = Library::init().ok()?;
    let mut faces = BTreeMap::new();
    let [r, g, b] = background;
    let mut out = RgbaImage::from_pixel(width, height, Rgba([r, g, b, 255]));
    let mut items = scene.items.as_slice();
    let mut line = InkLine::default();
    let mut budget = super::MAX_COMMANDS;
    while let Some(item) = items.first() {
        let index = scene.items.len() - items.len();
        let gradient = gradients.paint(index, grid, &mut out);
        if matches!(gradient, Some(None)) || masks.paint(index, &mut out) || rotations.paint(index, media, &mut out) {
            items = &items[1..];
            line = InkLine::default();
            continue;
        }
        if !supported(item) {
            let outline = gradient.flatten();
            let media = outline.as_ref().map_or(media, |v| v as &dyn MediaSource);
            let n = items
                .iter()
                .enumerate()
                .position(|(offset, item)| gradients.has(index + offset) || supported(item) || matches!(item, PaintItem::Image { .. }))
                .unwrap_or(items.len())
                .max(1);
            let mut layer = Surface::transparent(width, height).ok()?;
            let mut batch = DisplayList {
                items: items[..n].to_vec(),
            };
            let bounds = enlarged_bounds(&mut batch.items[0], media, dpi, &line);
            render(&batch, &mut layer, dpi, fonts, media);
            for (index, (dst, src)) in out
                .pixels_mut()
                .zip(layer.data().chunks_exact(4))
                .enumerate()
            {
                if src[3] == 0 {
                    continue;
                }
                let mut pixel = Rgba([src[0], src[1], src[2], src[3]]);
                if let Some(bounds) = bounds {
                    let cover = edge_coverage(index as u32 % width, bounds);
                    if cover < 256 {
                        for v in &mut pixel.0 {
                            *v = ((u16::from(*v) * cover + 127) / 255) as u8;
                        }
                    }
                }
                super::super::fragments::over(&mut pixel, &dst.0);
                *dst = pixel;
            }
            items = &items[n..];
            line = InkLine::default();
            continue;
        }
        let PaintItem::Glyphs { run } = item else {
            return None;
        };
        items = &items[1..];
        budget = budget.checked_sub(run.glyphs.len())?;
        if let Some(renderer) = raster.as_mut().filter(|_| !run.decoration.underline) {
            renderer.draw(run, fonts, &mut out)?;
            continue;
        }
        let index = fonts.face_index(run.font);
        let data = fonts.font_data(run.font)?;
        let font = FontRef::from_index(data, index).ok()?;
        let units = font
            .metrics(Size::unscaled(), LocationRef::default())
            .units_per_em;
        let metrics = font.glyph_metrics(Size::unscaled(), LocationRef::default());
        if units == 0 || faces.len() > 64 {
            return None;
        }
        let face = faces
            .entry(run.font.0)
            .or_insert_with(|| lib.new_memory_face2(data, index as isize).ok())
            .as_ref()?;
        if face.has_color() || !face.is_scalable() {
            return None;
        }
        face.set_char_size(
            0,
            (run.size.to_device_px(dpi) * 64.).round() as isize,
            72,
            72,
        )
        .ok()?;
        let mut positions = line.start(run.origin, run.size);
        let baseline = run.origin.y.to_device_px(dpi).floor() as i32;
        // Start at Writer's leading inset, shared by letters on the same line.
        // RTL shaping supplies visual order. Its first glyph is positioned
        // from the run box, while the following LTR span continues the pen.
        let rtl = run.bidi_level % 2 != 0;
        let start = if rtl {
            f64::from(run.origin.x.0)
        } else {
            f64::from(positions.start)
        } + 2.;
        let mut offset = 0i64;
        for glyph in &run.glyphs {
            let natural = metrics.advance_width(GlyphId::new(glyph.id))? * run.size.0 as f32
                / f32::from(units);
            // Accumulate print advances in thousandths of an em. Round the
            // glyph origin down to the horizontal quarter-pixel grid only once.
            let twips = start + offset as f64 * f64::from(run.size.0) / 1000.;
            let step = positions.advance_twips(glyph.advance, natural, rtl);
            offset += print_advance(natural, step, run.size.0);
            let (x, phase) = glyph_origin(twips, dpi);
            face.set_transform(
                &mut Matrix {
                    xx: 65536,
                    xy: 0,
                    yx: 0,
                    yy: 65536,
                },
                &mut Vector {
                    x: phase.into(),
                    y: 0,
                },
            );
            face.load_glyph(
                glyph.id,
                LoadFlag::NO_HINTING | LoadFlag::NO_BITMAP | LoadFlag::RENDER,
            )
            .ok()?;
            let slot = face.glyph();
            let bitmap = slot.bitmap();
            let left = x + slot.bitmap_left();
            let top = baseline.saturating_sub(slot.bitmap_top());
            if bitmap.width() == 0 || bitmap.rows() == 0 {
                continue;
            }
            if bitmap.pixel_mode().ok()? != freetype::bitmap::PixelMode::Gray
                || bitmap.pitch() < bitmap.width()
            {
                return None;
            }

            for (row, scan) in bitmap
                .buffer()
                .chunks_exact(bitmap.pitch() as usize)
                .enumerate()
            {
                for (col, &coverage) in scan[..bitmap.width() as usize].iter().enumerate() {
                    if coverage == 0 {
                        continue;
                    }
                    let Some(pixel) = out.get_pixel_mut_checked(
                        (left + col as i32) as u32,
                        top.saturating_add(row as i32) as u32,
                    ) else {
                        continue;
                    };
                    blend(pixel, run.color, coverage);
                }
            }
        }
        if run.decoration.underline {
            // A single hairline is centred in the descent, independent of
            // the snapped glyph tops. Snap its two ends independently.
            let px = |x: f64| {
                (x * f64::from(dpi) / 1440.)
                    .round()
                    .clamp(0., f64::from(width)) as u32
            };
            let y = (run.origin.y.to_device_px(dpi) + run.descent.to_device_px(dpi) / 2.).round()
                as i32;
            if (0..height as i32).contains(&y) {
                let color = run.decoration.underline_color.unwrap_or(run.color);
                let left = px(start);
                let right = px(start + f64::from(positions.advance.floor()));
                if left > 0 && left < right {
                    let coverage = leading_coverage(start * f64::from(dpi) / 1440.);
                    blend(out.get_pixel_mut(left - 1, y as u32), color, coverage);
                }
                for x in left..right {
                    blend(out.get_pixel_mut(x, y as u32), color, 255);
                }
            }
        }
        line.finish(positions);
    }
    Some(out)
}

// Approximate the faint fringe before a snapped hairline with a cubic
// falloff. Only the fraction lost when snapping inward contributes.
// The trailing edge remains exclusive, as for the solid span.
fn leading_coverage(x: f64) -> u8 {
    let fringe = (x.round() - x).max(0.);
    (fringe.powi(3) * 255.).round() as u8
}

#[test]
fn hairline_fringe_only_covers_inward_rounding() {
    assert_eq!(leading_coverage(3.), 0);
    assert_eq!(leading_coverage(3.25), 0);
    assert!(leading_coverage(3.5) > leading_coverage(3.75));
    assert_eq!(leading_coverage(3.75), leading_coverage(12.75));
}

// Widths are stored in whole thousandths of an em. Measure the signed
// spacing adjustment from the midpoint of the truncated width interval.
// Truncating the absolute step instead biases compressed pairs to the left.
fn print_advance(natural: f32, step: f32, em: i32) -> i64 {
    let units = |twips: f32| f64::from(twips) * 1000. / f64::from(em);
    let width = units(natural).floor();
    width as i64 + (units(step) - (width + 0.5)).trunc() as i64
}

#[test]
fn spacing_adjustments_truncate_toward_the_width_interval() {
    let em = 200;
    let natural = 100.05;
    assert_eq!(print_advance(natural, 100., em), 500);
    assert_eq!(print_advance(natural, 99., em), 495);
    assert_eq!(print_advance(natural, 101., em), 504);
}

// FreeType uses 26.6 pixel coordinates. Euclidean division also keeps
// the phase positive for glyphs partially beyond the left page edge.
fn glyph_origin(twips: f64, dpi: f32) -> (i32, i32) {
    let quarter = (twips * f64::from(dpi) * 4. / 1440.).floor() as i32;
    (quarter.div_euclid(4), quarter.rem_euclid(4) * 16)
}

#[test]
fn quarter_pixel_positions_preserve_fractional_origins() {
    assert_eq!(glyph_origin(24.9, 72.), (1, 0));
    assert_eq!(glyph_origin(25., 72.), (1, 16));
    assert_eq!(glyph_origin(12.5, 144.), (1, 16));
    assert_eq!(glyph_origin(-1., 72.), (-1, 48));
}

fn blend(pixel: &mut Rgba<u8>, [r, g, b, a]: [u8; 4], coverage: u8) {
    let alpha = u16::from(coverage) * u16::from(a) / 255;
    for (dst, src) in pixel.0.iter_mut().zip([r, g, b]) {
        *dst = ((u16::from(*dst) * (255 - alpha) + u16::from(src) * alpha + 127) / 255) as u8;
    }
}

#[test]
fn coverage_preserves_background_and_text_color() {
    let mut pixel = Rgba([255, 255, 255, 255]);
    blend(&mut pixel, [0, 0, 0, 255], 1);
    assert_eq!(pixel, Rgba([254, 254, 254, 255]));
    blend(&mut pixel, [0, 0, 0, 0], 255);
    assert_eq!(pixel, Rgba([254, 254, 254, 255]));
    blend(&mut pixel, [30, 90, 160, 255], 255);
    assert_eq!(pixel, Rgba([30, 90, 160, 255]));
}
// Enlarged inline bitmaps cover complete scanlines, with fractional
// horizontal coverage at the two ends. Leave cropped or transformed
// pictures on the compositor's regular sampling path.
fn enlarged_bounds(
    item: &mut PaintItem,
    media: &dyn MediaSource,
    dpi: f32,
    line: &InkLine,
) -> Option<(f64, f64)> {
    use casual_doc_layout::units::Twip;
    let PaintItem::Image {
        media: key,
        rect,
        crop: None,
        transform: None,
        ..
    } = item
    else {
        return None;
    };
    let bytes = media.media_bytes(key)?;
    if image::guess_format(bytes).ok()? != image::ImageFormat::Png {
        return None;
    }
    let (w, h) =
        image::ImageReader::with_format(std::io::Cursor::new(bytes), image::ImageFormat::Png)
            .into_dimensions()
            .ok()?;
    let scale = f64::from(dpi) / 1440.;
    let left = f64::from(rect.origin.x.0) * scale;
    let mut top = f64::from(rect.origin.y.0) * scale;
    let width = f64::from(rect.size.width.0) * scale;
    let height = f64::from(rect.size.height.0) * scale;
    if width <= f64::from(w) || height <= f64::from(h) {
        return None;
    }
    // Parley can place the bottom of an inline bitmap just above the
    // adjoining baseline. Resolve that subpixel gap before scan conversion.
    if let Some((y, _, pen)) = line.end
        && (f64::from(pen) * scale - left).abs() < 0.5
    {
        let gap = f64::from(y) * scale - (top + height);
        if (0.0..0.5).contains(&gap) {
            top += gap;
        }
    }
    let right = left + width;
    let twips = |v: f64| Twip((v / scale).round() as i32);
    rect.origin.x = twips(left.floor());
    rect.origin.y = twips(top.floor());
    rect.size.width = twips(right.ceil() - left.floor());
    rect.size.height = twips((top + height).ceil() - top.floor());
    Some((left, right))
}

fn edge_coverage(x: u32, (left, right): (f64, f64)) -> u16 {
    let x = f64::from(x);
    let span = (x + 1.).min(right) - x.max(left);
    (span.clamp(0., 1.) * 256.).round() as u16
}

#[test]
fn edge_coverage_conserves_fractional_width() {
    for bounds in [(1.25, 4.25), (0.1, 3.1), (0., 3.)] {
        assert_eq!(
            (0..6).map(|x| edge_coverage(x, bounds)).sum::<u16>(),
            3 * 256
        );
    }
}
