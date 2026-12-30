//! Static Writer PDF source selection, before crop, affine mapping or playback.
//! The owning package keeps the original animation for saving and live previews.
use std::borrow::Cow;

#[derive(Debug, PartialEq)]
struct Animation {
    frames: usize,
    transparent: Option<u8>,
}

fn byte(input: &mut &[u8]) -> Option<u8> {
    input.split_off_first().copied()
}

fn table(input: &mut &[u8], flags: u8) -> Option<()> {
    if flags & 128 != 0 {
        input.split_off(..(6usize << (flags & 7)))?;
    }
    Some(())
}

fn blocks(input: &mut &[u8]) -> Option<()> {
    loop {
        let size = usize::from(byte(input)?);
        if size == 0 {
            return Some(());
        }
        input.split_off(..size)?;
    }
}

// Count descriptors without allocating or decompressing later images. A comma
// inside a palette, extension or LZW sub-block is never an image separator.
fn classify(mut input: &[u8]) -> Option<Animation> {
    if !matches!(input.split_off(..6)?, b"GIF87a" | b"GIF89a") {
        return None;
    }
    let screen = input.split_off(..7)?;
    table(&mut input, screen[4])?;
    let mut pending = None;
    let mut animation = Animation {
        frames: 0,
        transparent: None,
    };
    loop {
        match byte(&mut input)? {
            0x3b => return (animation.frames > 1).then_some(animation),
            0x21 => match byte(&mut input)? {
                0xf9 => {
                    let control = input.split_off(..6)?;
                    if control[0] != 4 || control[5] != 0 {
                        return None;
                    }
                    pending = (control[1] & 1 != 0).then_some(control[4]);
                }
                label => {
                    if label == 1 {
                        pending = None;
                    } // Plain text consumes the GCE.
                    blocks(&mut input)?;
                }
            },
            0x2c => {
                let descriptor = input.split_off(..9)?;
                table(&mut input, descriptor[8])?;
                byte(&mut input)?;
                blocks(&mut input)?;
                if animation.frames == 0 {
                    animation.transparent = pending;
                }
                pending = None;
                animation.frames += 1;
            }
            _ => return None,
        }
    }
}

// 🔍 SEARCH: Writer PDF animated GIF soft mask
// Paired Writer exports (same palette, GCE flag off/on) show a fully
// transparent soft mask when frame zero lacks a transparency plane. Keep
// logical dimensions and descriptor offsets, including for partial images.
// Use a single indexed raster as the existing importer's media boundary.
pub(super) fn writer_snapshot(input: &[u8], remaining: &mut u64) -> Option<Vec<u8>> {
    let animation = classify(input)?;
    let mut decoder = gif::DecodeOptions::new().read_info(input).ok()?;
    let (w, h) = (decoder.width(), decoder.height());
    let first = decoder.next_frame_info().ok()??;
    let pixels = u64::from(first.width) * u64::from(first.height);
    if w == 0 || h == 0 || w > 8192 || h > 8192 || pixels == 0 || pixels > 4 * 1024 * 1024 {
        return None;
    }
    *remaining = remaining.checked_sub(pixels * 4)?;
    let mut frame = gif::Frame {
        width: first.width,
        height: first.height,
        left: first.left,
        top: first.top,
        transparent: Some(animation.transparent.unwrap_or(0)),
        ..Default::default()
    };
    let mut indices = vec![0; pixels as usize];
    let palette = if animation.transparent.is_some() {
        // Indexed decoding handles local palettes, interlace and LZW without
        // compositing the logical background or processing disposal.
        decoder.read_into_buffer(&mut indices).ok()?;
        decoder.palette().ok()?
    } else {
        &[0u8; 6]
    };
    frame.buffer = Cow::Owned(indices);
    let mut out = Vec::new();
    {
        let mut encoder = gif::Encoder::new(&mut out, w, h, palette).ok()?;
        encoder.write_frame(&frame).ok()?;
        encoder.into_inner().ok()?;
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    // Two pixels on a four-pixel screen. Local red/green overrides global
    // black/white. LZW codes clear, 0, 1, end, packed least significant first.
    fn fixture(control: &[u8], count: usize) -> Vec<u8> {
        let mut data = b"GIF89a\x04\0\x01\0\x80\0\0\0\0\0\xff\xff\xff".to_vec();
        data.extend_from_slice(control);
        for _ in 0..count {
            data.extend_from_slice(
                b",\x01\0\0\0\x02\0\x01\0\x80\xff\0\0\0\xff\0\x02\x02\x44\x0a\0",
            );
        }
        data.push(0x3b);
        data
    }
    const GCE: &[u8] = b"!\xf9\x04\x01\0\0\x01\0";

    #[test]
    fn writer_mask_and_descriptor_position() {
        for (control, visible) in [
            (GCE, true),
            (&[][..], false),
            (&b"!\xf9\x04\0\0\0\x01\0"[..], false),
        ] {
            let data = fixture(control, 2);
            let still = writer_snapshot(&data, &mut 100).unwrap();
            assert!(classify(&still).is_none());
            let image = image::load_from_memory(&still).unwrap().into_rgba8();
            assert_eq!(image.dimensions(), (4, 1));
            for (x, _, p) in image.enumerate_pixels() {
                if x == 1 && visible {
                    assert_eq!(p.0, [255, 0, 0, 255]);
                } else {
                    assert_eq!(p[3], 0);
                }
            }
        }
    }

    #[test]
    fn structural_dispatch_and_bounds() {
        let mut single = fixture(b"!\xfe\x03,,,\0", 1);
        single[..6].copy_from_slice(b"GIF87a");
        assert!(classify(&single).is_none());
        let many = fixture(&[], 121);
        assert_eq!(classify(&many).unwrap().frames, 121);
        assert!(writer_snapshot(&many, &mut 1).is_none());
        let pair = fixture(GCE, 2);
        for end in 0..pair.len() {
            assert!(classify(&pair[..end]).is_none());
        }
        let mut control = GCE.to_vec();
        control.extend_from_slice(b"!\xfe\x01,\0");
        assert_eq!(
            classify(&fixture(&control, 2)).unwrap().transparent,
            Some(1)
        );
        control.extend_from_slice(b"!\x01\x0c\0\0\0\0\0\0\0\0\0\0\0\0\0");
        assert_eq!(classify(&fixture(&control, 2)).unwrap().transparent, None);
    }
}
