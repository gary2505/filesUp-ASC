//! Downsample dense bitmap drawings before compositing. Filtering the entire
//! page also blurs text and vector rules that already fit the output grid.
#[path = "odt-luminance.rs"]
mod luminance;
use casual_doc_layout::display::{DisplayList, PaintItem};
use image::{ImageFormat, ImageReader, RgbaImage};
use std::{collections::BTreeMap, io::Cursor};

const EMU_PER_TWIP: i64 = 635;
type Resources = BTreeMap<String, Vec<u8>>;

pub(super) fn group_extent(emu: i64) -> i64 {
    if emu < EMU_PER_TWIP {
        return emu;
    }
    emu - emu % EMU_PER_TWIP
}

// Writer maps enhanced paths onto an inclusive twip rectangle. Rebuilding
// the two halves about the integer centre moves an odd span back one twip.
fn path_axis(offset: i64, extent: i64) -> Option<(i64, i64)> {
    if extent <= 0 {
        return None;
    }
    let span = extent / EMU_PER_TWIP;
    let origin = offset.checked_sub((span % 2) * EMU_PER_TWIP)?;
    Some((origin, (span + 1).checked_mul(EMU_PER_TWIP)?))
}

fn path_coordinate(value: i64, view: i64, size: i64) -> i64 {
    // Writer builds a single floating-point view-box scale before mapping
    // the vertices. Preserve that order when truncating to device twips.
    let scale = (size / EMU_PER_TWIP) as f64 / view as f64;
    ((value as f64 * scale) as i64).saturating_mul(EMU_PER_TWIP)
}

#[test]
fn path_vertices_truncate_after_scaling_to_whole_twips() {
    let width = 11 * EMU_PER_TWIP;
    assert_eq!(path_coordinate(0, 100, width), 0);
    assert_eq!(path_coordinate(50, 100, width), 5 * EMU_PER_TWIP);
    assert_eq!(path_coordinate(100, 100, width), width);
}

pub(super) fn group_path(shape: &mut casual_doc_model::v1::GroupShape) {
    use casual_doc_model::v1::{GeometryPoint, ShapePathCommand::*};
    if shape.flip_h || shape.flip_v || shape.rotation.is_some() {
        return;
    }
    let Some(geometry) = &mut shape.path else {
        return;
    };
    let [path] = geometry.paths.as_mut_slice() else {
        return;
    };
    let (w, h) = (path.width_emu, path.height_emu);
    if w <= 0 || h <= 0 || !geometry.guides.is_empty() {
        return;
    }
    // Leave curves, formulas and points outside the view box to the
    // shared geometry resolver. Validate the entire path before changing it.
    if !path.commands.iter().all(|cmd| match cmd {
        MoveTo { point } | LineTo { point } => {
            point.x.literal().is_some_and(|x| (0..=w).contains(&x))
                && point.y.literal().is_some_and(|y| (0..=h).contains(&y))
        }
        Close => true,
        _ => false,
    }) {
        return;
    }
    let Some((x, width)) = path_axis(shape.offset.x_emu, shape.extent.width_emu) else {
        return;
    };
    let Some((y, height)) = path_axis(shape.offset.y_emu, shape.extent.height_emu) else {
        return;
    };

    for cmd in &mut path.commands {
        if let MoveTo { point } | LineTo { point } = cmd {
            *point = GeometryPoint::literal(
                path_coordinate(point.x.literal().unwrap(), w, width),
                path_coordinate(point.y.literal().unwrap(), h, height),
            );
        }
    }
    shape.offset.x_emu = x;
    shape.offset.y_emu = y;
    shape.extent.width_emu = width;
    shape.extent.height_emu = height;
    path.width_emu = width;
    path.height_emu = height;
}

#[test]
fn inclusive_path_bounds_preserve_the_integer_centre() {
    for span in [10, 11] {
        let unit = EMU_PER_TWIP;
        let (left, width) = path_axis(20 * unit, span * unit + 1).unwrap();
        assert_eq!(width, (span + 1) * unit);
        assert_eq!(left / unit + width / unit / 2, 20 + span / 2);
    }
}

// Individually spaced letters at the page edge share their leading inset.
// A shaped word already includes its internal advances. Carrying its inset
// into the following word would shift the rest of the line.
pub(super) fn align_ink(scene: &mut DisplayList, dpi: f32) {
    let mut tracked_end = None;
    for item in &mut scene.items {
        let previous = tracked_end.take();
        if let PaintItem::Glyphs { run } = item
            && run.size.to_device_px(dpi) <= 12.0
            && run.bidi_level == 0
        {
            let x = run.origin.x.0;
            let continuation =
                previous.is_some_and(|(y, end)| run.origin.y == y && x.abs_diff(end) <= 1);
            if continuation || (x == 0 && run.glyphs.len() == 1) {
                let end = run
                    .glyphs
                    .iter()
                    .fold(x, |p, g| p.saturating_add(g.advance.0));
                tracked_end = Some((run.origin.y, end));
            }
            let inset = if x == 0 || continuation { 2 } else { 1 };
            run.origin.x.0 = x.saturating_add(inset);
        }
    }
}

pub(super) fn small_text_only(items: &[PaintItem], dpi: f32) -> bool {
    let mut has_text = false;
    for item in items {
        match item {
            PaintItem::Glyphs { run } if run.size.to_device_px(dpi) <= 12.0 => {
                has_text |= !run.glyphs.is_empty();
            }
            PaintItem::PushClip(_) | PaintItem::PopClip => {}
            _ => return false,
        }
    }
    has_text
}

// Only separate a foreground text layer when no clipping context or
// interleaved drawing would cross the split.
pub(super) fn take_text_layer(scene: &mut DisplayList, dpi: f32) -> Option<DisplayList> {
    let split = scene.items.iter().position(|item| {
        matches!(
            item,
            PaintItem::Glyphs { .. } | PaintItem::PushClip(_) | PaintItem::PopClip
        )
    })?;
    if !small_text_only(&scene.items[split..], dpi) {
        return None;
    }
    Some(DisplayList {
        items: scene.items.split_off(split),
    })
}

// Both surfaces use premultiplied channels. The page below is opaque.
pub(super) fn composite(text: &mut RgbaImage, page: &[u8]) {
    for (pixel, base) in text.pixels_mut().zip(page.chunks_exact(4)) {
        over(pixel, base);
    }
}
pub(super) fn over(pixel: &mut image::Rgba<u8>, base: &[u8]) {
    let remaining = 255 - u16::from(pixel[3]);
    for (channel, &under) in pixel.0[..3].iter_mut().zip(base) {
        *channel = channel.saturating_add(((u16::from(under) * remaining + 127) / 255) as u8);
    }
    pixel[3] = 255;
}

#[test]
fn text_coverage_preserves_the_underlying_drawing() {
    let mut layer = RgbaImage::from_raw(2, 1, vec![0, 0, 0, 0, 128, 0, 0, 128]).unwrap();
    composite(&mut layer, &[33, 55, 77, 255, 0, 0, 255, 255]);
    assert_eq!(layer.as_raw(), &[33, 55, 77, 255, 128, 0, 127, 255]);
}

#[test]
fn grouped_bitmap_extents_truncate_without_erasing_sub_twip_images() {
    assert_eq!(group_extent(634), 634);
    assert_eq!(group_extent(635), 635);
    assert_eq!(group_extent(1269), 635);
    assert_eq!(group_extent(1270), 1270);
}

pub(super) struct Fragment {
    pixels: RgbaImage,
    width: u32,
    height: u32,
}
type Fragments = BTreeMap<String, Fragment>;

pub(super) fn decode(scene: &DisplayList, media: &Resources, dpi: f32) -> Option<Fragments> {
    // Use the largest placement of each resource. Mixed, cropped or rotated
    // drawings keep the normal supersampled renderer.
    let mut sizes = BTreeMap::new();
    for item in &scene.items {
        if let PaintItem::Image {
            media,
            rect,
            crop,
            transform,
            ..
        } = item
        {
            if crop.is_some() || transform.is_some() {
                return None;
            }
            let w = rect.size.width.to_device_px(dpi).round() as u32;
            let h = rect.size.height.to_device_px(dpi).round() as u32;
            if w == 0 || h == 0 {
                return None;
            }
            let size = sizes.entry(media).or_insert((0, 0));
            size.0 = w.max(size.0);
            size.1 = h.max(size.1);
        }
    }
    let mut result = Fragments::new();
    let mut budget = 8_000_000u64;
    for (key, (w, h)) in sizes {
        let bytes = media.get(key)?;
        if image::guess_format(bytes).ok()? != ImageFormat::Png
            || super::animation::candidate(bytes)
        {
            return None;
        }
        let mut limits = image::Limits::default();
        limits.max_image_width = Some(8192);
        limits.max_image_height = Some(8192);
        limits.max_alloc = Some(32 * 1024 * 1024);
        let reader = || ImageReader::with_format(Cursor::new(bytes), ImageFormat::Png);
        let (sw, sh) = reader().into_dimensions().ok()?;
        if sw <= w.saturating_mul(2) || sh <= h.saturating_mul(2) {
            return None;
        }
        budget = budget.checked_sub(u64::from(sw) * u64::from(sh))?;
        let mut input = reader();
        input.limits(limits);
        result.insert(
            key.clone(),
            Fragment {
                pixels: input.decode().ok()?.into_rgba8(),
                width: w,
                height: h,
            },
        );
    }
    Some(result)
}

pub(super) fn downsample(fragments: Fragments) -> Option<Resources> {
    let mut result = Resources::new();
    for (key, fragment) in fragments {
        let pixels = reduce(fragment.pixels, fragment.width, fragment.height)?;
        let mut png = Cursor::new(Vec::new());
        pixels.write_to(&mut png, ImageFormat::Png).ok()?;
        result.insert(key, png.into_inner());
    }
    Some(result)
}

fn reduce(mut source: RgbaImage, w: u32, h: u32) -> Option<RgbaImage> {
    // Interpolate premultiplied channels to avoid halos around cut-out glyphs.
    premultiply(&mut source);
    // Keep associated alpha through the final device-sized sample. Letting
    // the renderer do that step rounds the composited color instead of
    // independently rounding coverage and ink.
    if w == 0 || h == 0 || w > source.width() || h > source.height() {
        return None;
    }
    while source.dimensions() != (w, h) {
        let next = |s: u32, d: u32| if s > 2 * d { s.div_ceil(2) } else { d };
        let (nw, nh) = (next(source.width(), w), next(source.height(), h));
        source = sample(&source, nw, nh);
    }
    for p in source.pixels_mut() {
        let a = u16::from(p[3]);
        if a > 0 {
            for c in &mut p.0[..3] {
                // The renderer truncates when premultiplying the decoded PNG.
                // Round up here to recover the sampled channel exactly.
                *c = (u16::from(*c) * 255).div_ceil(a).min(255) as u8;
            }
        }
    }
    Some(source)
}

// Input dimensions are bounded at 8192. Use rational pixel centers so
// exact half-way samples do not drift as the column index increases.
fn sample(source: &RgbaImage, w: u32, h: u32) -> RgbaImage {
    let axis = |i: u32, s: u32, d: u32| {
        let n = (2 * i + 1) * s - d;
        let a = n / (2 * d);
        (a, (a + 1).min(s - 1), u64::from(n % (2 * d)))
    };
    let (dx, dy) = (u64::from(2 * w), u64::from(2 * h));
    let area = dx * dy;
    RgbaImage::from_fn(w, h, |x, y| {
        let (l, r, fx) = axis(x, source.width(), w);
        let (t, b, fy) = axis(y, source.height(), h);
        let row = |j, k: usize| {
            u64::from(source[(l, j)][k]) * (dx - fx) + u64::from(source[(r, j)][k]) * fx
        };
        image::Rgba(std::array::from_fn(|k| {
            ((row(t, k) * (dy - fy) + row(b, k) * fy + area / 2) / area) as u8
        }))
    })
}

#[test]
fn odd_fragment_sizes_preserve_symmetry_through_final_sampling() {
    let src = RgbaImage::from_fn(7, 1, |x, _| {
        image::Rgba([26, 26, 26, if x == 3 { 255 } else { 0 }])
    });
    let out = reduce(src, 3, 1).unwrap();
    assert_eq!(out.dimensions(), (3, 1));
    assert_eq!(out[(0, 0)], out[(2, 0)]);
    assert_eq!(out[(1, 0)][3], 32);
}

#[test]
fn renderer_truncation_retains_premultiplied_ink_at_every_opacity() {
    let src = RgbaImage::from_fn(512, 1, |x, _| image::Rgba([26, 127, 225, (x / 2) as u8]));
    let out = reduce(src, 256, 1).unwrap();
    for (x, _, pixel) in out.enumerate_pixels() {
        assert_eq!(u32::from(pixel[3]), x);
        for (k, channel) in [26, 127, 225].into_iter().enumerate() {
            assert_eq!(u32::from(pixel[k]) * x / 255, (channel * x + 127) / 255);
        }
    }
}

#[test]
fn transparent_colors_do_not_bleed_into_glyph_edges() {
    let src = RgbaImage::from_raw(2, 1, vec![255, 0, 0, 0, 0, 0, 255, 255]).unwrap();
    let px = reduce(src, 1, 1).unwrap()[(0, 0)];
    assert_eq!(&px.0[..3], &[0, 0, 255]);
    assert!(matches!(px[3], 127 | 128));
}

use skia_safe::{AlphaType, ColorType, ImageInfo, Paint, surfaces};

// Keep the device transform and coverage rules identical for lettering
// stored as polygons and lettering stored as text. Fall back as a unit if
// the drawing uses any unsupported operation.
pub(super) fn paint(
    scene: &DisplayList,
    fragments: &Fragments,
    grid: super::PageGrid,
    background: [u8; 3],
) -> Option<RgbaImage> {
    let super::PageGrid { width, height, dpi, .. } = grid;
    use casual_doc_layout::display::{Fill, PathCommand, ShapeGeometry};
    use casual_doc_model::v1::{DashStyle, FillRule};
    let [r, g, b] = background;
    let mut out = RgbaImage::from_pixel(width, height, image::Rgba([r, g, b, 255]));
    let info = ImageInfo::new(
        (width as i32, height as i32),
        ColorType::RGBA8888,
        AlphaType::Premul,
        None,
    );

    let mut budget = 8_000_000usize;
    let mut images = BTreeMap::new();
    let mut brush = Paint::default();
    brush.set_anti_alias(true);
    for item in &scene.items {
        match item {
            PaintItem::Image {
                media,
                rect,
                opacity: None,
                crop: None,
                transform: None,
            } => {
                let fragment = fragments.get(media)?;
                let w = rect.size.width.to_device_px(dpi).round();
                let h = rect.size.height.to_device_px(dpi).round();
                if (w as u32, h as u32) != (fragment.width, fragment.height) {
                    return None;
                }
                budget = budget.checked_sub((w * h) as usize)?;
                let img = match images.entry(media) {
                    std::collections::btree_map::Entry::Vacant(e) => e.insert(fragment.bitmap()),
                    std::collections::btree_map::Entry::Occupied(e) => e.into_mut(),
                };
                let x = rect.origin.x.to_device_px(dpi).round() as i32;
                let y = rect.origin.y.to_device_px(dpi).round() as i32;
                let mut image = tile(img, fragment.width, fragment.height, x, y);
                for (row, src) in image.rows_mut().enumerate() {
                    let dy = y.saturating_add(row as i32) as u32;
                    if dy >= height {
                        continue;
                    }
                    for (col, p) in src.enumerate() {
                        let dx = x.saturating_add(col as i32) as u32;
                        if dx >= width {
                            continue;
                        }
                        let dst = out.get_pixel_mut(dx, dy);
                        over(p, &dst.0);
                        *dst = *p;
                    }
                }
            }
            PaintItem::Shape {
                geometry:
                    ShapeGeometry::Path {
                        commands,
                        closed,
                        fill_rule,
                    },
                fill,
                stroke,
                head_end: None,
                tail_end: None,
                transform: None,
            } => {
                budget = budget.checked_sub(commands.len())?;
                let mut path = skia_safe::Path::new();
                let at = |p: casual_doc_layout::units::Point| {
                    (
                        p.x.to_device_px(dpi),
                        grid.from_top(p.y.0),
                    )
                };
                for command in commands {
                    match *command {
                        PathCommand::MoveTo { point } => path.move_to(at(point)),
                        PathCommand::LineTo { point } => path.line_to(at(point)),
                        PathCommand::Close => path.close(),
                        _ => return None,
                    };
                }
                if *closed {
                    path.close();
                }
                // Writer paints simple drawing polygons with even-odd coverage.
                // Respect the source rule on compound paths with holes.
                if matches!(fill_rule, FillRule::EvenOdd)
                    || commands
                        .iter()
                        .filter(|c| matches!(c, PathCommand::MoveTo { .. }))
                        .count()
                        == 1
                {
                    path.set_fill_type(skia_safe::PathFillType::EvenOdd);
                }
                let color = match (fill, stroke) {
                    (Some(Fill::Solid(color)), None) => {
                        brush.set_style(skia_safe::PaintStyle::Fill);
                        *color
                    }
                    (None, Some(line)) if line.dash == DashStyle::Solid && commands.len() == 2 => {
                        brush
                            .set_style(skia_safe::PaintStyle::Stroke)
                            .set_stroke_width((line.width * dpi / 96.).max(1.));
                        line.color
                    }
                    _ => return None,
                };
                brush.set_argb(color.a, color.r, color.g, color.b);
                let mut surface = surfaces::wrap_pixels(&info, &mut out, None, None)?;
                surface.canvas().draw_path(&path, &brush);
            }
            _ => return None,
        }
    }

    Some(out)
}

impl Fragment {
    fn bitmap(&self) -> RgbaImage {
        let (mut w, mut h) = self.pixels.dimensions();
        let mut rgba = self.pixels.clone();
        luminance::preview(&mut rgba, w as usize, h as usize);
        premultiply(&mut rgba);
        while w > 2 * self.width || h > 2 * self.height {
            if w > 2 * self.width {
                w = w.div_ceil(2);
            }
            if h > 2 * self.height {
                h = h.div_ceil(2);
            }
            rgba = tile(&rgba, w, h, 0, 0);
        }
        rgba
    }
}

// Use the full device-space sample center. A separate multiply and
// addition loses coverage at half-way samples far from the page origin.
fn tile(src: &RgbaImage, w: u32, h: u32, x: i32, y: i32) -> RgbaImage {
    let axis = |s: u32, d: u32, origin: i32| {
        let scale = (d as f32 / s as f32).recip();
        let shift = -(origin as f32) * scale;
        (0..d)
            .map(|i| {
                let center = (origin.saturating_add(i as i32) as f32 + 0.5).mul_add(scale, shift);
                let fixed = ((center * 65536.).round() as i64 - 32768).max(0);
                let a = ((fixed >> 16) as u32).min(s - 1);
                (a, (a + 1).min(s - 1), fixed & 65535)
            })
            .collect::<Vec<_>>()
    };
    let xs = axis(src.width(), w, x);
    let ys = axis(src.height(), h, y);
    // Horizontal interpolation keeps seven guard bits for the vertical pass.
    RgbaImage::from_fn(w, h, |i, j| {
        let (l, r, u) = xs[i as usize];
        let (t, b, v) = ys[j as usize];
        let row = |y, k: usize| {
            let a = i64::from(src[(l, y)][k]);
            let b = i64::from(src[(r, y)][k]);
            (a * (65536 - u) + b * u + 384) >> 9
        };
        image::Rgba(std::array::from_fn(|k| {
            ((row(t, k) * (65536 - v) + row(b, k) * v + (257 << 14)) >> 23) as u8
        }))
    })
}

fn premultiply(source: &mut RgbaImage) {
    for p in source.pixels_mut() {
        let a = u16::from(p[3]);
        for c in &mut p.0[..3] {
            *c = ((u16::from(*c) * a + 127) / 255) as u8;
        }
    }
}

#[test]
fn fixed_sampling_keeps_half_coverage_across_the_page() {
    let src = RgbaImage::from_fn(4, 4, |_, y| {
        image::Rgba([0, 0, 0, if y < 2 { 0 } else { 255 }])
    });
    let expected = tile(&src, 3, 3, 0, 0);
    assert_eq!(expected[(1, 1)][3], 128);
    assert_eq!(tile(&src, 3, 3, 240, 180), expected);
}
