// Preview-only recovery for static PNG streams missing their trailer.
// Decode complete rows with the normal PNG filters and checks. Never
// synthesize pixels, modify the package or suppress import findings.
use std::io::Cursor;

pub(super) fn recover(bytes: &[u8], budget: &mut usize) -> Option<Vec<u8>> {
    if !bytes.starts_with(b"\x89PNG\r\n\x1a\n")
        || bytes.ends_with(b"\0\0\0\0IEND\xaeB\x60\x82")
        || *budget == 0
    {
        return None;
    }
    let mut decoder = png::Decoder::new(Cursor::new(bytes));
    decoder.set_limits(png::Limits { bytes: *budget });
    decoder.set_ignore_text_chunk(true);
    decoder.set_ignore_iccp_chunk(true);
    decoder.set_transformations(png::Transformations::normalize_to_color8());
    let mut reader = decoder.read_info().ok()?;
    let info = reader.info();
    let (width, height) = (info.width, info.height);
    if info.interlaced || info.animation_control.is_some() || width > 8192 || height > 8192 {
        return None;
    }
    let size = reader.output_buffer_size()?;
    *budget = budget.checked_sub(size)?;
    let mut pixels = Vec::with_capacity(size);
    for _ in 0..height {
        pixels.extend_from_slice(reader.next_row().ok()??.data());
    }
    if pixels.len() != size {
        return None;
    }
    let (color, depth) = reader.output_color_type();
    let mut output = Vec::new();
    let mut encoder = png::Encoder::new(&mut output, width, height);
    encoder.set_color(color);
    encoder.set_depth(depth);
    let mut writer = encoder.write_header().ok()?;
    writer.write_image_data(&pixels).ok()?;
    writer.finish().ok()?;
    Some(output)
}

#[test]
fn recovery_requires_every_row_and_leaves_complete_images_alone() {
    let src = image::RgbaImage::from_fn(8, 5, |x, y| image::Rgba([x as u8, y as u8, 123, 129]));
    let mut encoded = Cursor::new(Vec::new());
    src.write_to(&mut encoded, image::ImageFormat::Png).unwrap();
    let data = encoded.into_inner();
    let mut budget = 1024 * 1024;
    assert!(recover(&data, &mut budget).is_none());
    let partial = &data[..data.len() - 12];
    assert!(recover(&partial[..40], &mut budget).is_none());
    assert!(recover(partial, &mut 1).is_none());
    let restored = recover(partial, &mut budget).unwrap();
    assert_eq!(image::load_from_memory(&restored).unwrap().to_rgba8(), src);
}
