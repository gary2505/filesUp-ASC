//! Writer preview for rotated bitmaps. Keep the entire source through
//! rotation and filtering. The visible frame is a separate page-space clip.
use super::PageGrid;
use casual_doc_layout::display::{DisplayList, PaintItem};
use casual_doc_render::MediaSource;
use image::{ImageFormat, ImageReader, RgbaImage};
use std::{collections::BTreeMap, io::Cursor};

pub(super) struct Frames<'a>(BTreeMap<usize, (&'a str, Frame)>);

impl<'a> Frames<'a> {
    pub(super) fn classify(
        scene: &'a DisplayList,
        media: &dyn MediaSource,
        grid: PageGrid,
    ) -> Self {
        let mut frames = BTreeMap::new();

        for (index, item) in scene.items.iter().enumerate() {
            let PaintItem::Image {
                media: key,
                rect,
                crop,
                transform: Some(t),
                opacity: None,
            } = item
            else {
                continue;
            };
            if t.flip_h || t.flip_v || t.rotation % 5_400_000 == 0 {
                continue;
            }
            let edges = crop
                .as_ref()
                .map(|c| [c.left, c.top, c.right, c.bottom])
                .unwrap_or_default();
            let center = [t.center.x.0, t.center.y.0];
            let size = [rect.size.width.0, rect.size.height.0];
            if let Some(bytes) = media.media_bytes(key)
                && let Some(frame) = Frame::new(center, size, edges, t.rotation, grid.dpi, bytes)
            {
                frames.insert(index, (key.as_str(), frame));
            }
        }
        Self(frames)
    }

    pub(super) fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub(super) fn paint(
        &mut self,
        index: usize,
        media: &dyn MediaSource,
        out: &mut RgbaImage,
    ) -> bool {
        let Some((key, frame)) = self.0.remove(&index) else {
            return false;
        };
        media
            .media_bytes(key)
            .and_then(|bytes| frame.draw(bytes, out))
            .is_some()
    }
}

type Point = [i64; 2];
struct Frame {
    clip: Option<[Point; 4]>,
    origin: Point,
    span: [f64; 2],
    inverse: [[f64; 3]; 2],
}

// ODF stores physical margins. Writer truncates the PNG natural size to
// hundredths of a millimetre before applying those margins.
fn source_geometry(bytes: &[u8], edges: [i32; 4]) -> Option<([f64; 4], [u32; 2])> {
    let mut decoder = png::Decoder::new(Cursor::new(bytes));
    decoder.set_limits(png::Limits {
        bytes: 32 * 1024 * 1024,
    });
    decoder.set_ignore_text_chunk(true);
    decoder.set_ignore_iccp_chunk(true);
    let reader = decoder.read_info().ok()?;
    let info = reader.info();
    if info.animation_control.is_some()
        || u64::from(info.width) * u64::from(info.height) > 4_000_000
    {
        return None;
    }
    let mut result = edges.map(|n| f64::from(n) / 100000.);
    if let Some(density) = info.pixel_dims.filter(|p| p.unit == png::Unit::Meter) {
        for (axis, (length, ppm)) in [(info.width, density.xppu), (info.height, density.yppu)]
            .into_iter()
            .enumerate()
        {
            if ppm == 0 {
                continue;
            }
            let natural = f64::from(length) * 100000. / f64::from(ppm);
            if natural >= 1. {
                for i in [axis, axis + 2] {
                    result[i] = (result[i] * natural).round() / natural.floor();
                }
            }
        }
    }
    Some((result, [info.width, info.height]))
}

impl Frame {
    fn new(
        center: [i32; 2],
        size: [i32; 2],
        edges: [i32; 4],
        angle: i32,
        dpi: f32,
        bytes: &[u8],
    ) -> Option<Self> {
        if size.iter().any(|&n| n < 2) || edges.iter().any(|&n| !(0..100000).contains(&n)) {
            return None;
        }
        let ([l, t, r, b], pixels) = source_geometry(bytes, edges)?;
        if l + r >= 1. || t + b >= 1. {
            return None;
        }
        let (sin, cos) = (f64::from(angle) / 60000.).to_radians().sin_cos();
        // Writer uses integer device DPI and inclusive twip endpoints.
        let px = f64::from(dpi.round()) / 1440.;
        let [cx, cy] = center.map(|v| f64::from(v) * px);
        let [w, h] = size.map(|n| f64::from(n - 1) * px);
        let point = |x: f64, y: f64| [cx + x * cos - y * sin, cy + x * sin + y * cos];
        let clip = (edges != [0; 4]).then(|| {
            [(-1., -1.), (1., -1.), (1., 1.), (-1., 1.)]
                .map(|(x, y)| point(x * w / 2., y * h / 2.).map(|v| v.round() as i64))
        });
        let twips = 1440. / f64::from(dpi.round());
        let logical = [
            f64::from(size[0] - 1) / (1. - l - r),
            f64::from(size[1] - 1) / (1. - t - b),
        ];
        let full = logical.map(|n| n / twips);
        // A two-tap filter would skip entire source rows or columns at
        // stronger reductions. Keep those pictures on the native path.
        if (0..2).any(|i| f64::from(pixels[i]) > 2. * full[i]) {
            return None;
        }
        let mid = point((r - l) * full[0] / 2., (b - t) * full[1] / 2.);
        // Rotate the full source in its local coordinate system. Keep the
        // page translation out of the inverse to preserve subpixel precision.
        let [u, v] = [logical[0] * cos / twips, logical[0] * sin / twips];
        let [p, q] = [-logical[1] * sin / twips, logical[1] * cos / twips];
        let span = [u.abs() + p.abs(), v.abs() + q.abs()];
        if span.iter().any(|&n| !(1.0..=8192.).contains(&n)) || span[0] * span[1] > 4_000_000. {
            return None;
        }
        let origin = [0, 1].map(|i| (mid[i] - span[i] / 2.).round() as i64);
        let corner = |x: f64, y: f64| {
            [
                (full[0] + y * p) * 0.5 + x * u * 0.5,
                (full[1] + y * q) * 0.5 + x * v * 0.5,
            ]
        };
        let inverse = inverse_map(
            [
                corner(-1., -1.),
                corner(1., -1.),
                corner(1., 1.),
                corner(-1., 1.),
            ],
            pixels,
        )?;
        Some(Self {
            clip,
            origin,
            span,
            inverse,
        })
    }

    fn source(&self, x: f64, y: f64) -> [f64; 2] {
        self.inverse.map(|[a, b, c]| a * x + b * y + c)
    }

    fn draw(&self, bytes: &[u8], out: &mut RgbaImage) -> Option<()> {
        let [x, y] = self.origin;
        let right = (x + self.span[0].round() as i64).min(i64::from(out.width()));
        let bottom = (y + self.span[1].round() as i64).min(i64::from(out.height()));
        if x.max(0) >= right || y.max(0) >= bottom {
            return Some(());
        }
        let mut reader = ImageReader::with_format(Cursor::new(bytes), ImageFormat::Png);
        let mut limits = image::Limits::default();
        limits.max_alloc = Some(32 * 1024 * 1024);
        reader.limits(limits);
        let src = reader.decode().ok()?.into_rgba8();
        if src.pixels().any(|p| p[3] != 255) {
            return None;
        }
        for j in y.max(0)..bottom {
            let (left, end) = match self.clip {
                Some(corners) => scanline(corners, j).unwrap_or((0, 0)),
                None => (x, right),
            };
            for i in left.max(x).max(0)..end.min(right) {
                let uv = self.source((i - x) as f64, (j - y) as f64);
                if let Some((rgb, fade)) = sample(&src, uv) {
                    let dst = &mut out[(i as u32, j as u32)];
                    for k in 0..3 {
                        // A corner touches two outside samples. Round the horizontal
                        // blend before applying vertical coverage.
                        dst[k] = mix(mix(rgb[k], dst[k], fade[0]), dst[k], fade[1]);
                    }
                }
            }
        }
        Some(())
    }
}

// Average opposite edges, then invert the pixel-to-device affine transform
// once. Evaluating in source pixels avoids a second rounding at texel ties.
fn inverse_map([tl, tr, br, bl]: [[f64; 2]; 4], pixels: [u32; 2]) -> Option<[[f64; 3]; 2]> {
    let [sx, sy] = pixels.map(|n| f64::from(n).recip());
    let [a, c] = [0, 1].map(|i| (tr[i] - tl[i] + br[i] - bl[i]) * 0.5 * sx);
    let [b, d] = [0, 1].map(|i| (bl[i] - tl[i] + br[i] - tr[i]) * 0.5 * sy);
    let [x, y] = [0, 1].map(|i| tl[i] - tl[i].min(tr[i]).min(br[i]).min(bl[i]));
    let inv = (a * d - b * c).recip();
    inv.is_finite().then_some([
        [d * inv, -b * inv, (b * y - x * d) * inv],
        [-c * inv, a * inv, (x * c - a * y) * inv],
    ])
}

// Walk the directed integer edges in frame order. A shallow edge can visit
// several pixels on a row. Use its first pixel, retaining both end vertices.
fn scanline(corners: [Point; 4], row: i64) -> Option<(i64, i64)> {
    let mut left = i64::MAX;
    let mut right = i64::MIN;
    for i in 0..4 {
        let [x, y] = corners[i];
        let [u, v] = corners[(i + 1) % 4];
        if !(y.min(v)..=y.max(v)).contains(&row) {
            continue;
        }
        let a = (u - x).abs();
        let b = (v - y).abs();
        let j = (row - y).abs();
        let hit = if row == y {
            x
        } else if row == v {
            u
        } else {
            let offset = if a > b {
                ((2 * j - 1) * a + 2 * b - 1) / (2 * b)
            } else {
                (2 * j * a + b) / (2 * b)
            };
            x + (u - x).signum() * offset
        };
        left = left.min(hit);
        right = right.max(hit);
    }
    (left <= right).then(|| (left, right + 1))
}

// Writer interpolates from the containing pixel toward its nearest neighbours.
// Quantize each axis separately, including the low byte of the base color.
fn mix(a: u8, b: u8, d: u8) -> u8 {
    let d = u32::from(d);
    ((u32::from(a) * (256 - d) + u32::from(b) * (d + 1)) >> 8) as u8
}

fn axis(p: f64, n: u32) -> Option<(u32, u32, u8, u8)> {
    if !(0.0..f64::from(n)).contains(&p) {
        return None;
    }
    let base = p as u32;
    let delta = p - f64::from(base) - 0.5;
    let weight = (delta.abs() * 255.) as u8;
    let next = if delta < 0. {
        base.wrapping_sub(1)
    } else {
        base + 1
    };
    if next >= n {
        Some((base, base, 0, weight))
    } else {
        Some((base, next, weight, 0))
    }
}

fn sample(src: &RgbaImage, [u, v]: [f64; 2]) -> Option<([u8; 3], [u8; 2])> {
    let (x, x1, dx, fx) = axis(u, src.width())?;
    let (y, y1, dy, fy) = axis(v, src.height())?;
    let rgb = std::array::from_fn(|k| {
        let row = |j| mix(src[(x, j)][k], src[(x1, j)][k], dx);
        mix(row(y), row(y1), dy)
    });
    Some((rgb, [fx, fy]))
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::Rgba;

    fn rgb_png(w: u32, h: u32, ppm: u32, rgb: &[u8]) -> Vec<u8> {
        let mut bytes = Vec::new();
        let mut encoder = png::Encoder::new(&mut bytes, w, h);
        encoder.set_color(png::ColorType::Rgb);
        encoder.set_pixel_dims(Some(png::PixelDimensions {
            xppu: ppm,
            yppu: ppm,
            unit: png::Unit::Meter,
        }));
        let mut writer = encoder.write_header().unwrap();
        writer.write_image_data(rgb).unwrap();
        writer.finish().unwrap();
        bytes
    }

    fn stripes() -> Vec<u8> {
        let rgb: Vec<_> = (0..48)
            .flat_map(|i| [20 * (i % 12), 70 * (i / 12), 11])
            .collect();
        rgb_png(12, 4, 7000, &rgb)
    }

    #[test]
    fn diagonal_source_boundary_and_corner_coverage_match_writer() {
        // Two solid bands expose which side of the source boundary wins
        // when the transformed diagonal runs through integer sample points.
        let rgb: Vec<_> = (0..432 * 64)
            .flat_map(|i| [if i % 432 < 216 { 222 } else { 31 }, 238, 209])
            .collect();
        let bytes = rgb_png(432, 64, 7087, &rgb);
        for (margin, offset) in [(0, 193), (16405, 206)] {
            let frame = Frame::new(
                [7673, 5669],
                [2835; 2],
                [margin, 0, margin, 0],
                315 * 60000,
                115.,
                &bytes,
            )
            .unwrap();
            let mut out = RgbaImage::from_pixel(820, 640, Rgba([255; 4]));
            frame.draw(&bytes, &mut out).unwrap();
            let [x, y] = frame.origin.map(|n| n as u32 + offset);
            assert_eq!(out[(x - 1, y - 1)][0], 126);
            assert_eq!(out[(x, y)][0], 127);
        }
        let frame = Frame::new([7090, 6516], [2835; 2], [0; 4], 340 * 60000, 115., &bytes).unwrap();
        let mut out = RgbaImage::from_pixel(820, 640, Rgba([255; 4]));
        frame.draw(&bytes, &mut out).unwrap();
        let [x, y] = frame.origin.map(|n| n as u32);
        assert_eq!(out[(x + 213, y + 1)][2], 235);
    }

    #[test]
    fn physical_crop_uses_integer_hundredths_before_rotation() {
        let bytes = stripes();
        let (edges, size) = source_geometry(&bytes, [25000, 0, 0, 0]).unwrap();
        assert_eq!(size, [12, 4]);
        assert_eq!(edges, [43. / 171., 0., 0., 0.]);
        let frame = Frame::new(
            [400, 400],
            [401, 201],
            [25000, 0, 0, 0],
            -1800000,
            72.,
            &bytes,
        )
        .unwrap();
        assert_eq!(frame.clip, Some([[9, 21], [26, 11], [31, 19], [14, 29]]));
        let [u, v] = frame.source(frame.span[0] / 2., frame.span[1] / 2.);
        assert!((u - 6.).abs() < 1e-12 && (v - 2.).abs() < 1e-12);
        assert!(
            Frame::new(
                [400, 400],
                [401, 201],
                [60000, 0, 50000, 0],
                1800000,
                72.,
                &bytes
            )
            .is_none()
        );
        assert!(Frame::new([0, 0], [61, 201], [0; 4], 1800000, 72., &bytes).is_none());
    }

    #[test]
    fn directed_edges_include_vertices_and_first_shallow_pixel() {
        let corners = [[1, 1], [9, 4], [6, 12], [-2, 9]];
        assert_eq!(scanline(corners, 0), None);
        assert_eq!(scanline(corners, 1), Some((1, 2)));
        assert_eq!(scanline(corners, 2), Some((1, 4)));
        assert_eq!(scanline(corners, 12), Some((6, 7)));
    }

    #[test]
    fn two_axis_sampling_keeps_edge_coverage_separate() {
        let img = RgbaImage::from_fn(2, 2, |x, y| {
            Rgba([(x * 200) as u8, (y * 120) as u8, 44, 255])
        });
        assert_eq!(sample(&img, [0.5, 1.5]), Some(([0, 120, 44], [0, 0])));
        assert_eq!(sample(&img, [1., 1.]), Some(([100, 60, 44], [0, 0])));
        assert_eq!(sample(&img, [0.5, 0.]), Some(([0, 0, 44], [0, 127])));
        assert_eq!(sample(&img, [-0.001, 0.5]), None);
        assert_eq!(sample(&img, [2., 0.5]), None);
    }

    #[test]
    fn clipped_rotation_preserves_background_and_repeats_exactly() {
        let bytes = stripes();
        let frame = Frame::new(
            [400, 400],
            [401, 201],
            [25000, 0, 0, 0],
            -1800000,
            72.,
            &bytes,
        )
        .unwrap();
        let render = || {
            let mut out = RgbaImage::from_pixel(32, 32, Rgba([255; 4]));
            frame.draw(&bytes, &mut out).unwrap();
            out
        };
        let out = render();
        assert_eq!(out, render());
        assert_eq!(out[(6, 24)], Rgba([255; 4]));
        assert_eq!(out[(20, 20)][2], 11);
        assert!(out[(20, 20)][0] > 110);
    }
}
