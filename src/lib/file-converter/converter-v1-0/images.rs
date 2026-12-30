use super::{check_canceled, normalized_extension, Output, Settings};
use anyhow::{bail, Context, Result};
use image::codecs::jpeg::{JpegEncoder, PixelDensity};
use image::{DynamicImage, ImageDecoder, ImageFormat, ImageReader, Limits, Rgb, RgbImage};
use printpdf::{PdfDocument, PdfSaveOptions};
use std::io::{BufRead, Cursor, Seek};
use std::path::{Path, PathBuf};

use crate::cancel::OpHandle;
use crate::commands::pdf::add_rgb_image_page;

pub(super) fn convert(
    paths: &[PathBuf],
    stem: &str,
    settings: &Settings,
    output: &mut Output,
    handle: &OpHandle,
) -> Result<()> {
    if settings.target != "pdf" {
        return output.stage(stem, &encode(load(&paths[0])?, settings, None)?);
    }
    let mut document = PdfDocument::new(stem);
    let mut pages = Vec::with_capacity(paths.len());
    let mut pixels = 0;
    for path in paths {
        check_canceled(handle)?;
        let image = load(path)?;
        pixels += u64::from(image.width()) * u64::from(image.height());
        if pixels > 90_000_000 {
            bail!("The PDF would contain over 90 megapixels. Convert fewer or smaller images at once.");
        }
        pages.push(add_rgb_image_page(
            &mut document,
            flatten(image, settings.background),
            96.0,
        ));
    }
    check_canceled(handle)?;
    document.with_pages(pages);
    let name = if paths.len() > 1 {
        format!("{stem}_combined")
    } else {
        stem.into()
    };
    output.stage(
        &name,
        &document.save(&PdfSaveOptions::default(), &mut Vec::new()),
    )
}

pub(super) fn load(path: &Path) -> Result<DynamicImage> {
    let reader = ImageReader::open(path)?.with_guessed_format()?;
    let format = ImageFormat::from_extension(normalized_extension(path));
    if reader.format() != format || format.is_none() {
        bail!("The filename extension does not match the image data");
    }
    decode(reader).with_context(|| format!("Cannot read {}", path.display()))
}

fn decode(mut reader: ImageReader<impl BufRead + Seek>) -> Result<DynamicImage> {
    let mut limits = Limits::default();
    limits.max_image_width = Some(32_768);
    limits.max_image_height = Some(32_768);
    limits.max_alloc = Some(384 * 1024 * 1024);
    reader.limits(limits.clone());
    let mut decoder = reader.into_decoder()?;
    limits.reserve(decoder.total_bytes())?;
    decoder.set_limits(limits)?;
    let orientation = decoder.orientation()?;
    let mut image = DynamicImage::from_decoder(decoder)?;
    image.apply_orientation(orientation);
    Ok(image)
}

pub(super) fn encode_pdf_page(png: Vec<u8>, settings: &Settings) -> Result<Vec<u8>> {
    if settings.target == "png" {
        return crate::commands::resize::png_with_dpi(&png, u32::from(settings.pdf_dpi))
            .context("Cannot record DPI in the rendered PNG");
    }
    let image = decode(ImageReader::with_format(Cursor::new(png), ImageFormat::Png))
        .context("Cannot read the rendered PDF page")?;
    encode(image, settings, Some(settings.pdf_dpi))
}

pub(super) fn decode_rendered_png(png_base64: &str, max_bytes: usize) -> Result<Vec<u8>> {
    use base64::Engine as _;

    if png_base64.len() > max_bytes {
        bail!("The rendered PDF page is too large. Lower the DPI for image exports.");
    }
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(png_base64)
        .context("Cannot decode the rendered PDF page")?;
    if !bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        bail!("The rendered PDF page must be a PNG");
    }
    Ok(bytes)
}

fn encode(mut image: DynamicImage, settings: &Settings, dpi: Option<u16>) -> Result<Vec<u8>> {
    let mut output = Cursor::new(Vec::new());
    match settings.target.as_str() {
        "jpg" => {
            let image = flatten(image, settings.background);
            let mut encoder = JpegEncoder::new_with_quality(&mut output, settings.quality);
            if let Some(dpi) = dpi {
                encoder.set_pixel_density(PixelDensity::dpi(dpi));
            }
            encoder.encode_image(&image)?;
        }
        target => {
            if target == "ico" {
                if image.width() > 256 || image.height() > 256 {
                    image = image.thumbnail(256, 256);
                }
                image = DynamicImage::ImageRgba8(image.into_rgba8());
            } else if matches!(target, "webp" | "bmp")
                || target == "png"
                    && matches!(
                        image,
                        DynamicImage::ImageRgb32F(_) | DynamicImage::ImageRgba32F(_)
                    )
            {
                image = DynamicImage::ImageRgba8(image.into_rgba8());
            }
            let format = ImageFormat::from_extension(target).context("Unsupported image output")?;
            image.write_to(&mut output, format)?;
        }
    }
    Ok(output.into_inner())
}

fn flatten(image: DynamicImage, background: [u8; 3]) -> RgbImage {
    if !image.color().has_alpha() {
        return image.into_rgb8();
    }
    let image = image.into_rgba8();
    RgbImage::from_fn(image.width(), image.height(), |x, y| {
        let pixel = image.get_pixel(x, y);
        let opacity = u16::from(pixel[3]);
        Rgb(std::array::from_fn(|channel| {
            ((u16::from(pixel[channel]) * opacity
                + u16::from(background[channel]) * (255 - opacity)
                + 127)
                / 255) as u8
        }))
    })
}
