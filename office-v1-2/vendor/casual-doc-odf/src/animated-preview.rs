//! Shared bounded frame compositor for transformed ODF pictures and page previews.
use image::{AnimationDecoder, ImageDecoder, ImageFormat, RgbaImage, metadata::LoopCount};
use std::io::Cursor;

pub(crate) fn candidate(bytes: &[u8]) -> bool {
    match image::guess_format(bytes) {
        Ok(ImageFormat::Gif) => true,
        Ok(ImageFormat::WebP) => {
            bytes.get(12..16) == Some(b"VP8X") && bytes.get(20).is_some_and(|flags| flags & 2 != 0)
        }
        Ok(ImageFormat::Png) => {
            let mut rest = &bytes[8..];
            while let Some(header) = rest.get(..8) {
                match &header[4..] {
                    b"acTL" => return true,
                    b"IDAT" | b"IEND" => break,
                    _ => {}
                }
                let n = u32::from_be_bytes(header[..4].try_into().unwrap()) as usize;
                let Some(next) = rest.get(n.saturating_add(12)..) else {
                    break;
                };
                rest = next;
            }
            false
        }
        _ => false,
    }
}

pub(crate) struct Animation {
    pub(crate) frames: Vec<image::Frame>,
    plays: u32,
}

pub(crate) fn decode(bytes: &[u8], output_pixels: u64) -> Option<Animation> {
    if !candidate(bytes) {
        return None;
    }
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(8192);
    limits.max_image_height = Some(8192);
    limits.max_alloc = Some(32 * 1024 * 1024);
    let input = Cursor::new(bytes);
    match image::guess_format(bytes).ok()? {
        ImageFormat::Gif => {
            let mut gif = image::codecs::gif::GifDecoder::new(input).ok()?;
            gif.set_limits(limits).ok()?;
            collect(gif, output_pixels)
        }
        ImageFormat::WebP => {
            let mut webp = image::codecs::webp::WebPDecoder::new(input).ok()?;
            webp.set_limits(limits).ok()?;
            collect(webp, output_pixels)
        }
        ImageFormat::Png => collect(
            image::codecs::png::PngDecoder::with_limits(input, limits)
                .ok()?
                .apng()
                .ok()?,
            output_pixels,
        ),
        _ => return None,
    }
}
fn collect<'a>(decoder: impl AnimationDecoder<'a>, output_pixels: u64) -> Option<Animation> {
    let plays = match decoder.loop_count() {
        LoopCount::Infinite => 0,
        LoopCount::Finite(n) => n.get(),
    };
    let mut frames = Vec::new();
    let mut total = 0;
    for result in decoder.into_frames() {
        let frame = result.ok()?;
        total += frame.buffer().len();
        if total > 32 * 1024 * 1024
            || frames.len() >= 120
            || output_pixels * (frames.len() as u64 + 1) > 64_000_000
        {
            return None;
        }
        frames.push(frame);
    }
    (frames.len() > 1).then_some(Animation { frames, plays })
}

fn delay(frame: &image::Frame) -> u16 {
    let (n, d) = frame.delay().numer_denom_ms();
    (f64::from(n) / f64::from(d)).round().clamp(1., 65535.) as u16
}

// Merge frame boundaries without rounding all animations to a common frame rate.
// An APNG has a single loop counter. Incompatible loops keep a static poster.
fn timeline(tracks: &[Animation], pixels: u64) -> Option<Vec<(Vec<usize>, u16)>> {
    let first = tracks.first()?;
    if tracks.iter().any(|t| t.plays != first.plays) {
        return None;
    }
    let mut positions = vec![0; tracks.len()];
    let mut left: Vec<_> = tracks.iter().map(|track| delay(&track.frames[0])).collect();
    let mut events = Vec::new();
    loop {
        if events.len() >= 120 || (events.len() as u64 + 1) * pixels > 64_000_000 {
            return None;
        }
        let step = *left.iter().min()?;
        events.push((positions.clone(), step));
        let mut restarted = 0;
        for (i, track) in tracks.iter().enumerate() {
            left[i] -= step;
            if left[i] == 0 {
                positions[i] = (positions[i] + 1) % track.frames.len();
                if positions[i] == 0 {
                    restarted += 1;
                }
                left[i] = delay(&track.frames[positions[i]]);
            }
        }
        if restarted == tracks.len() {
            return Some(events);
        }
        if restarted > 0 && first.plays != 0 {
            return None;
        }
    }
}

pub(crate) fn encode(
    tracks: &[Animation],
    width: u32,
    height: u32,
    mut paint: impl FnMut(&[&RgbaImage]) -> Option<Vec<u8>>,
) -> Option<Vec<u8>> {
    let events = timeline(tracks, u64::from(width) * u64::from(height))?;
    let mut out = Vec::new();
    let mut encoder = png::Encoder::new(&mut out, width, height);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    encoder
        .set_animated(events.len() as u32, tracks[0].plays)
        .ok()?;
    let mut writer = encoder.write_header().ok()?;
    let mut previous = Vec::new();
    for (positions, ms) in events {
        writer.set_frame_delay(ms, 1000).ok()?;
        let images: Vec<_> = tracks
            .iter()
            .zip(positions)
            .map(|(t, p)| t.frames[p].buffer())
            .collect();
        let pixels = paint(&images)?;
        if pixels.len() != width as usize * height as usize * 4 {
            return None;
        }
        // APNG source blending replaces changed scanlines, including transparent pixels.
        let stride = width as usize * 4;
        let (top, bottom) = if previous.is_empty() {
            (0, height as usize)
        } else {
            let mut rows = pixels
                .chunks_exact(stride)
                .zip(previous.chunks_exact(stride));
            let first = rows.position(|(a, b)| a != b).unwrap_or(0);
            let end = rows
                .rposition(|(a, b)| a != b)
                .map_or(first + 1, |i| first + 2 + i);
            (first, end)
        };
        writer.set_frame_position(0, 0).ok()?;
        writer
            .set_frame_dimension(width, (bottom - top) as u32)
            .ok()?;
        writer.set_frame_position(0, top as u32).ok()?;
        writer
            .write_image_data(&pixels[top * stride..bottom * stride])
            .ok()?;
        previous = pixels;
    }
    writer.finish().ok()?;
    (out.len() <= 16 * 1024 * 1024).then_some(out)
}
