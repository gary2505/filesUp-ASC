//! Bounded inverse mapping for transforms the native model cannot express.
#[path = "animated-preview.rs"]
mod animation;
use super::{MAX_EMU, frame_translation};
use casual_doc_model::v1::CropRect;

pub(super) struct Map {
    pub x: i64,
    pub y: i64,
    pub width: i64,
    pub height: i64,
    origin: [f64; 2],
    u: [f64; 2],
    v: [f64; 2],
    det: f64,
    angle: f64,
    skew: bool,
}
impl Map {
    pub fn new(value: &str, w: i64, h: i64) -> Option<Self> {
        Self::padded(value, w, h, 0)
    }
    pub fn padded(value: &str, w: i64, h: i64, pad: i64) -> Option<Self> {
        if w <= 0 || h <= 0 || !(0..=MAX_EMU).contains(&pad) {
            return None;
        }
        let mut rest = value.trim();
        let p = pad as f64;
        let mut points = [[-p, -p], [w as f64 + p, -p], [-p, h as f64 + p]];
        let mut angle = 0.;
        let mut skew = false;
        for _ in 0..32 {
            let (op, tail) = rest.split_once('(')?;
            let (args, next) = tail.split_once(')')?;
            let op = op.trim();
            if op == "translate" {
                let (dx, dy) = frame_translation(&rest[..rest.len() - next.len()])?;
                for [x, y] in &mut points {
                    *x += dx as f64;
                    *y += dy as f64;
                }
            } else {
                let a = args.trim();
                let r = if let Some(d) = a.strip_suffix("deg") {
                    d.trim().parse::<f64>().ok()?.to_radians()
                } else {
                    a.strip_suffix("rad")
                        .unwrap_or(a)
                        .trim()
                        .parse::<f64>()
                        .ok()?
                };
                if !r.is_finite() {
                    return None;
                }
                let (sin, cos) = (-r).sin_cos();
                if op == "rotate" {
                    angle -= r.rem_euclid(std::f64::consts::TAU);
                } else if matches!(op, "skewX" | "skewY") && cos.abs() > 1e-6 {
                    skew = true;
                } else {
                    return None;
                }
                for [x, y] in &mut points {
                    match op {
                        "rotate" => (*x, *y) = (*x * cos - *y * sin, *x * sin + *y * cos),
                        "skewX" => *x += *y * sin / cos,
                        _ => *y += *x * sin / cos,
                    }
                }
            }
            if points.iter().flatten().any(|v| v.abs() > MAX_EMU as f64) {
                return None;
            }
            rest = next.trim_start();
            if rest.is_empty() {
                break;
            }
        }
        if !rest.is_empty() {
            return None;
        }
        let [origin, a, b] = points;
        let u = [a[0] - origin[0], a[1] - origin[1]];
        let v = [b[0] - origin[0], b[1] - origin[1]];
        let det = u[0] * v[1] - u[1] * v[0];
        let bounds = |i: usize| {
            let start = origin[i] + u[i].min(0.) + v[i].min(0.);
            let span = u[i].abs() + v[i].abs();
            (start.round() as i64, span.round() as i64)
        };
        let (x, width) = bounds(0);
        let (y, height) = bounds(1);
        if x.abs() > MAX_EMU
            || y.abs() > MAX_EMU
            || !(1..=MAX_EMU).contains(&width)
            || !(1..=MAX_EMU).contains(&height)
            || det <= 0.
        {
            return None;
        }
        Some(Self {
            x,
            y,
            width,
            height,
            origin,
            u,
            v,
            det,
            angle,
            skew,
        })
    }
    pub fn rigid(&self, w: i64, h: i64) -> Option<(i64, i64, Option<i32>)> {
        if self.skew {
            return None;
        }
        let offset = |i: usize, n: i64| {
            (self.origin[i] + (self.u[i] + self.v[i] - n as f64) / 2.).round() as i64
        };
        let angle = ((self.angle.rem_euclid(std::f64::consts::TAU).to_degrees() * 60000.).round()
            as i32)
            % 21600000;
        let (x, y) = (offset(0, w), offset(1, h));
        (x.abs() <= MAX_EMU && y.abs() <= MAX_EMU).then_some((x, y, (angle != 0).then_some(angle)))
    }
    // Local object coordinates to the padded drawing viewport, in EMU.
    pub fn gradient_matrix(&self, size: [f64; 2], pad: f64) -> [f64; 6] {
        let [a,b] = self.u.map(|n| n / (size[0]+2.*pad));
        let [c,d] = self.v.map(|n| n / (size[1]+2.*pad));
        [a,b,c,d,self.origin[0]-self.x as f64+(a+c)*pad,
                 self.origin[1]-self.y as f64+(b+d)*pad]
    }

    // Project the unpadded path into page space. The outline does not
    // contribute to the gradient bounds, even when the path is sheared.
    pub fn radial_distance(
        &self,
        size: [f64; 2],
        pad: f64,
        center: [f64; 2],
    ) -> impl Fn(f64, f64) -> f64 {
        let axis = |i: usize| {
            let u = self.u[i] * size[0] / (size[0] + 2. * pad);
            let v = self.v[i] * size[1] / (size[1] + 2. * pad);
            let span = u.abs() + v.abs();
            (u, v, u.min(0.) + v.min(0.) + center[i] * span, span)
        };
        let (ux, vx, x, w) = axis(0);
        let (uy, vy, y, h) = axis(1);
        let radius = w.max(h) / 2.;
        move |s, t| (ux * s + vx * t - x).hypot(uy * s + vy * t - y) / radius
    }
    fn dimensions(&self) -> (u32, u32) {
        let scale = (1024. / self.width.max(self.height) as f64).min(1. / 4762.5);
        let width = (self.width as f64 * scale).round().max(1.) as u32;
        let height = (self.height as f64 * scale).round().max(1.) as u32;
        (width, height)
    }
    fn pixels(&self, sample: impl Fn(f64, f64) -> [u8; 4]) -> Vec<u8> {
        let (width, height) = self.dimensions();
        let mut pixels = Vec::with_capacity((width * height * 4) as usize);
        for row in 0..height {
            for col in 0..width {
                // Average coverage in premultiplied alpha so transparent edges stay clean.
                let mut rgb = [0u32; 3];
                let mut alpha = 0u32;
                for (dx, dy) in [(0.25, 0.25), (0.75, 0.25), (0.25, 0.75), (0.75, 0.75)] {
                    let x = self.x as f64 + (col as f64 + dx) * self.width as f64 / width as f64
                        - self.origin[0];
                    let y = self.y as f64 + (row as f64 + dy) * self.height as f64 / height as f64
                        - self.origin[1];
                    let s = (x * self.v[1] - y * self.v[0]) / self.det;
                    let t = (y * self.u[0] - x * self.u[1]) / self.det;
                    if (0.0..1.).contains(&s) && (0.0..1.).contains(&t) {
                        let p = sample(s, t);
                        let a = u32::from(p[3]);
                        alpha += a;
                        for i in 0..3 {
                            rgb[i] += u32::from(p[i]) * a;
                        }
                    }
                }
                pixels.extend(rgb.map(|v| ((v + alpha / 2) / alpha.max(1)) as u8));
                pixels.push(((alpha + 2) / 4) as u8);
            }
        }
        pixels
    }
    pub fn encode(&self, sample: impl Fn(f64, f64) -> [u8; 4]) -> Option<Vec<u8>> {
        self.png(&self.pixels(sample))
    }
    fn png(&self, pixels: &[u8]) -> Option<Vec<u8>> {
        let (width, height) = self.dimensions();
        let mut bytes = Vec::new();
        {
            let mut encoder = png::Encoder::new(&mut bytes, width, height);
            encoder.set_color(png::ColorType::Rgba);
            encoder.set_depth(png::BitDepth::Eight);
            encoder.write_header().ok()?.write_image_data(pixels).ok()?;
        }
        Some(bytes)
    }
    pub fn picture(&self, bytes: &[u8], crop: Option<&CropRect>) -> Option<Vec<u8>> {
        use image::{AnimationDecoder, ImageDecoder, ImageFormat, ImageReader, Limits};
        let (width, height) = self.dimensions();
        if let Some(animation) = animation::decode(bytes, u64::from(width) * u64::from(height))
            && let Some(png) = animation::encode(&[animation], width, height, |images| {
                let frame = images[0];
                self.sample_pixels(frame, frame.width(), frame.height(), 4, crop)
            })
        {
            return Some(png);
        }
        let format = image::guess_format(bytes).ok()?;
        let mut limits = Limits::default();
        limits.max_image_width = Some(8192);
        limits.max_image_height = Some(8192);
        limits.max_alloc = Some(32 * 1024 * 1024);
        let input = std::io::Cursor::new(bytes);
        // Static previews use the first composited frame, including offsets.
        if format != ImageFormat::Png {
            if !matches!(
                format,
                ImageFormat::Jpeg | ImageFormat::Bmp | ImageFormat::WebP | ImageFormat::Gif
            ) {
                return None;
            }
            let mut reader = ImageReader::with_format(input, format);
            reader.limits(limits);
            let decoded = reader.decode().ok()?;
            if u64::from(decoded.width()) * u64::from(decoded.height()) > 4 * 1024 * 1024 {
                return None;
            }
            let rgba = decoded.into_rgba8();
            return self.png(&self.sample_pixels(&rgba, rgba.width(), rgba.height(), 4, crop)?);
        }
        let mut decoder = png::Decoder::new(std::io::Cursor::new(bytes));
        decoder.set_limits(png::Limits {
            bytes: 16 * 1024 * 1024,
        });
        decoder.set_transformations(png::Transformations::normalize_to_color8());
        let mut reader = decoder.read_info().ok()?;
        let n = reader.output_buffer_size()?;
        if reader.info().animation_control.is_some() {
            drop(reader);
            let decoder = image::codecs::png::PngDecoder::with_limits(input, limits).ok()?;
            let (w, h) = decoder.dimensions();
            if u64::from(w) * u64::from(h) > 4 * 1024 * 1024 {
                return None;
            }
            let frame = decoder.apng().ok()?.into_frames().next()?.ok()?;
            return self.png(&self.sample_pixels(frame.buffer(), w, h, 4, crop)?);
        }
        if n > 16 * 1024 * 1024 {
            return None;
        }
        let mut pixels = vec![0; n];
        let info = reader.next_frame(&mut pixels).ok()?;
        self.png(&self.sample_pixels(
            &pixels,
            info.width,
            info.height,
            info.color_type.samples(),
            crop,
        )?)
    }
    fn sample_pixels(
        &self,
        pixels: &[u8],
        width: u32,
        height: u32,
        channels: usize,
        crop: Option<&CropRect>,
    ) -> Option<Vec<u8>> {
        if width == 0 || height == 0 {
            return None;
        }
        let [l, r, t, b] = crop
            .map(|c| [c.left, c.right, c.top, c.bottom])
            .unwrap_or_default()
            .map(|n| n as f64 / 100000.);
        Some(self.pixels(|s, v| {
            let x = (((l + s * (1. - l - r)) * width as f64) as u32).min(width - 1);
            let y = (((t + v * (1. - t - b)) * height as f64) as u32).min(height - 1);
            let i = (y as usize * width as usize + x as usize) * channels;
            match &pixels[i..i + channels] {
                &[g] => [g, g, g, 255],
                &[g, a] => [g, g, g, a],
                &[r, g, b] => [r, g, b, 255],
                &[r, g, b, a] => [r, g, b, a],
                _ => [0; 4],
            }
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn radial_fill_stays_circular_in_page_space() {
        // x = 2s - t, y = t. A quarter-width center in the projected
        // bounds [-1, 2] lies at x = -0.25, independent of stroke padding.
        for pad in [0, 15000] {
            let map = Map::padded("skewX(45deg)", 200000, 100000, pad).unwrap();
            let distance = map.radial_distance([200000., 100000.], pad as f64, [0.25, 0.75]);
            assert!(distance(0.25, 0.75) < 1e-9);
            assert!((distance(0.375, 0.75) - distance(0.125, 0.5)).abs() < 1e-9);
            assert!((distance(1., 0.75) - 1.).abs() < 1e-9);
        }
    }
    #[test]
    fn skew_decodes_static_rasters_and_rejects_oversized_inputs() {
        use image::{ImageFormat, RgbImage};
        let map = Map::new("skewY(15deg)", 914400, 457200).unwrap();
        for format in [ImageFormat::Jpeg, ImageFormat::WebP, ImageFormat::Bmp] {
            let mut bytes = std::io::Cursor::new(Vec::new());
            RgbImage::from_pixel(12, 6, image::Rgb([40, 80, 120]))
                .write_to(&mut bytes, format)
                .unwrap();
            let encoded = map.picture(bytes.get_ref(), None).unwrap();
            assert!(encoded.starts_with(b"\x89PNG"));
            assert!(map.picture(&bytes.get_ref()[..8], None).is_none());
        }
        let mut large = std::io::Cursor::new(Vec::new());
        RgbImage::new(8193, 1)
            .write_to(&mut large, ImageFormat::Bmp)
            .unwrap();
        assert!(map.picture(large.get_ref(), None).is_none());
    }

    #[test]
    fn animated_preview_preserves_frames_and_fractional_edge_coverage() {
        let mut bytes = Vec::new();
        let mut encoder = image::codecs::gif::GifEncoder::new(&mut bytes);
        for color in [[255, 0, 0, 255], [0, 0, 255, 255]] {
            encoder
                .encode_frame(image::Frame::new(image::RgbaImage::from_pixel(
                    4,
                    4,
                    image::Rgba(color),
                )))
                .unwrap();
        }
        drop(encoder);
        let map = Map::new("skewY(15deg)", 914400, 457200).unwrap();
        let png = map.picture(&bytes, None).unwrap();
        assert!(animation::decode(&png, 1).is_some());
        let result = image::load_from_memory(&png).unwrap().into_rgba8();
        assert!(
            result
                .pixels()
                .any(|p| p[0] == 255 && (1..255).contains(&p[3]))
        );
        assert!(result.pixels().all(|p| p[2] == 0));
    }

    #[test]
    fn stroke_expands_bounds_before_skew() {
        let m = Map::padded("skewX(45deg) translate(1in 1in)", 400, 200, 10).unwrap();
        assert_eq!((m.x, m.y, m.width, m.height), (914180, 914390, 640, 220));
    }

    #[test]
    fn writer_skews_move_the_far_edges_toward_the_origin() {
        let x = Map::new("skewX(45deg) translate(1in 1in)", 400, 200).unwrap();
        assert_eq!((x.x, x.y, x.width, x.height), (914200, 914400, 600, 200));
        let y = Map::new("skewY(0.7853981633974483)", 400, 200).unwrap();
        assert_eq!((y.x, y.y, y.width, y.height), (0, -400, 400, 600));
        assert!(Map::new("skewX(90deg)", 400, 200).is_none());
        assert!(Map::new("skewY(NaN)", 400, 200).is_none());
        assert!(Map::new("matrix(1 0 0 1 0 0)", 400, 200).is_none());
        assert!(Map::new(&"rotate(0)".repeat(33), 400, 200).is_none());
    }

    #[test]
    fn skew_preserves_transparency_and_respects_crop() {
        let source = Map::new("translate(0)", 914400, 914400).unwrap();
        let png = source
            .encode(|x, _| {
                if x < 0.5 {
                    [255, 0, 0, 255]
                } else {
                    [0, 0, 255, 255]
                }
            })
            .unwrap();
        let map = Map::new("skewX(45deg) rotate(0)", 914400, 914400).unwrap();
        let crop = CropRect {
            left: 50000,
            right: 0,
            top: 0,
            bottom: 0,
        };
        let output = map.picture(&png, Some(&crop)).unwrap();
        let mut reader = png::Decoder::new(std::io::Cursor::new(output))
            .read_info()
            .unwrap();
        let mut decoded = vec![0; reader.output_buffer_size().unwrap()];
        reader.next_frame(&mut decoded).unwrap();
        assert_eq!(&decoded[..4], &[0; 4]);
        assert!(decoded.chunks_exact(4).any(|p| p == [0, 0, 255, 255]));
        assert!(decoded.chunks_exact(4).all(|p| p[0] == 0));
        assert!(map.picture(b"invalid", None).is_none());
    }
}
