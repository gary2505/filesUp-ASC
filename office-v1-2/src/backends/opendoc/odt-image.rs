//! Device-space expansion of magnified, binary-masked Writer bitmaps.
//! Source selection, transforms and page composition belong to their callers.
use super::PageGrid;
use casual_doc_layout::display::{DisplayList, PaintItem};
use casual_doc_render::{MediaSource, Surface};
use image::{DynamicImage, ImageDecoder, ImageReader, RgbaImage};
use std::{collections::BTreeMap, io::Cursor};

struct Span {
    x: u32,
    y: u32,
    width: u32,
    height: u32,
    rgb: [u8; 3],
}

#[derive(Default)]
pub(super) struct Masks(BTreeMap<usize, Vec<Span>>);

// PDF image bounds cover the outer device pixels. Distribute the remainder
// cumulatively, so adjacent source samples always share one integer edge.
fn edges(origin: i32, extent: i32, dpi: f32, count: u32, limit: u32) -> Option<Vec<u32>> {
    let scale = f64::from(dpi) / 1440.;
    let start = (f64::from(origin) * scale).floor() as i64;
    let end = ((f64::from(origin) + f64::from(extent)) * scale).ceil() as i64;
    let size = end.checked_sub(start)?;
    if count == 0 || size <= i64::from(count) || end <= 0 || start >= i64::from(limit) {
        return None;
    }
    Some(
        (0..=count)
            .map(|i| {
                let offset = i64::from(i) * size / i64::from(count);
                (start + offset).clamp(0, i64::from(limit)) as u32
            })
            .collect(),
    )
}

fn spans(bitmap: &RgbaImage, xs: &[u32], ys: &[u32], budget: usize) -> Option<Vec<Span>> {
    let mut runs = Vec::new();
    let mut transparent = false;
    for (row, y) in ys.windows(2).enumerate() {
        let mut begin = 0;
        let pixel = |x: usize| bitmap[(x as u32, row as u32)];
        while begin < bitmap.width() as usize {
            let color = pixel(begin);
            let mut end = begin + 1;
            while end < bitmap.width() as usize && pixel(end) == color {
                end += 1;
            }
            match color[3] {
                0 => transparent = true,
                255 => {
                    if xs[end] > xs[begin] && y[1] > y[0] {
                        if runs.len() == budget {
                            return None;
                        }
                        runs.push(Span {
                            x: xs[begin],
                            y: y[0],
                            width: xs[end] - xs[begin],
                            height: y[1] - y[0],
                            rgb: [color[0], color[1], color[2]],
                        });
                    }
                }
                _ => return None,
            }
            begin = end;
        }
    }
    (transparent && !runs.is_empty()).then_some(runs)
}

impl Masks {
    pub(super) fn classify(scene: &DisplayList, media: &dyn MediaSource, grid: PageGrid) -> Self {
        let mut result = Self::default();
        let mut clips = 0usize;
        let mut budget = 8192;
        let mut work = 8_000_000u64;
        let mut sources = BTreeMap::new();
        for (index, item) in scene.items.iter().enumerate() {
            let (key, rect) = match item {
                PaintItem::PushClip(_) => {
                    clips += 1;
                    continue;
                }
                PaintItem::PopClip => {
                    clips = clips.saturating_sub(1);
                    continue;
                }
                PaintItem::Image {
                    media,
                    rect,
                    transform: None,
                    crop: None,
                    opacity: None,
                } if clips == 0 => (media, rect),
                _ => continue,
            };
            let Some(bitmap) = sources.entry(key).or_insert_with(|| {
                let bytes = media.media_bytes(key)?;
                let mut reader = ImageReader::new(Cursor::new(bytes))
                    .with_guessed_format()
                    .ok()?;
                let mut limits = image::Limits::default();
                limits.max_image_width = Some(8192);
                limits.max_image_height = Some(8192);
                limits.max_alloc = Some(32 * 1024 * 1024);
                reader.limits(limits);
                let decoder = reader.into_decoder().ok()?;
                if !decoder.color_type().has_alpha() {
                    return None;
                }
                let (width, height) = decoder.dimensions();
                let pixels = u64::from(width) * u64::from(height);
                work = work.checked_sub(pixels)?;
                Some(DynamicImage::from_decoder(decoder).ok()?.into_rgba8())
            }) else {
                continue;
            };
            let Some(xs) = edges(
                rect.origin.x.0,
                rect.size.width.0,
                grid.dpi,
                bitmap.width(),
                grid.width,
            ) else {
                continue;
            };
            let Some(ys) = edges(
                rect.origin.y.0,
                rect.size.height.0,
                grid.dpi,
                bitmap.height(),
                grid.height,
            ) else {
                continue;
            };
            let Some(left) =
                work.checked_sub(u64::from(bitmap.width()) * u64::from(bitmap.height()))
            else {
                continue;
            };
            work = left;
            if let Some(runs) = spans(bitmap, &xs, &ys, budget) {
                budget -= runs.len();
                result.0.insert(index, runs);
            }
        }
        result
    }

    pub(super) fn paint(&self, index: usize, out: &mut RgbaImage) -> bool {
        let Some(runs) = self.0.get(&index) else {
            return false;
        };
        for run in runs {
            let [r, g, b] = run.rgb;
            for y in run.y..run.y + run.height {
                for x in run.x..run.x + run.width {
                    out[(x, y)] = image::Rgba([r, g, b, 255]);
                }
            }
        }
        true
    }

    pub(super) fn render(
        &self,
        scene: &DisplayList,
        surface: &mut Surface,
        mut batch: impl FnMut(&DisplayList, &mut Surface),
    ) -> Result<(), casual_doc_render::RenderError> {
        if self.0.is_empty() {
            batch(scene, surface);
            return Ok(());
        }
        let mut start = 0;
        for (&index, runs) in &self.0 {
            if index > start {
                batch(
                    &DisplayList {
                        items: scene.items[start..index].to_vec(),
                    },
                    surface,
                );
            }
            for run in runs {
                let tile = Surface::with_background(run.width, run.height, run.rgb)?;
                surface.draw_surface(&tile, run.x as i32, run.y as i32);
            }
            start = index + 1;
        }
        if start < scene.items.len() {
            batch(
                &DisplayList {
                    items: scene.items[start..].to_vec(),
                },
                surface,
            );
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::Rgba;

    #[test]
    fn magnified_mask_shares_edges_and_keeps_the_backdrop() {
        let mut bitmap = RgbaImage::new(4, 2);
        let red = Rgba([245, 25, 15, 255]);
        let background = Rgba([11, 55, 99, 255]);
        bitmap[(0, 0)] = red;
        bitmap[(2, 1)] = red;
        bitmap[(3, 1)] = red;
        let xs = edges(0, 220, 72., 4, 11).unwrap();
        let ys = edges(0, 100, 72., 2, 5).unwrap();
        assert_eq!(xs, [0, 2, 5, 8, 11]);
        let runs = spans(&bitmap, &xs, &ys, 2).unwrap();
        assert_eq!(runs.len(), 2);
        let masks = Masks(BTreeMap::from([(0, runs)]));
        let mut out = RgbaImage::from_pixel(11, 5, background);
        assert!(masks.paint(0, &mut out));
        for (x, y, p) in out.enumerate_pixels() {
            let expected = if (x < 2 && y < 2) || (x >= 5 && y >= 2) {
                red
            } else {
                background
            };
            assert_eq!(*p, expected);
        }
        bitmap[(0, 0)][3] = 128;
        assert!(spans(&bitmap, &xs, &ys, 8).is_none());
    }

    #[test]
    fn page_clipping_does_not_rescale_the_visible_portion() {
        assert_eq!(edges(-60, 220, 72., 4, 6).unwrap(), [0, 0, 2, 5, 6]);
        assert!(edges(0, 60, 72., 4, 6).is_none());
    }
}
