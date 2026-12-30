//! Picture geometry is resolved from the admitted package only, never a linked URL.
use super::{
    CancellationToken, ModelOutcome, OdfError, OdfImportLimits, Reporter, parse_offset_emu,
};
use crate::OdtPackage;
use casual_doc_model::v1::CropRect;
use std::collections::BTreeMap;

#[cfg(test)]
pub(super) fn transform(value: &str, w: i64, h: i64) -> Option<(i64, i64, Option<i32>)> {
    super::affine_raster::Map::new(value, w, h)?.rigid(w, h)
}

pub(super) fn insets(value: &str) -> Option<[i64; 4]> {
    if value.trim() == "auto" {
        return Some([0; 4]);
    }
    let args = value.trim().strip_prefix("rect(")?.strip_suffix(')')?;
    let mut edges = args
        .split(|c: char| c == ',' || c.is_whitespace())
        .filter(|v| !v.is_empty());
    let mut result = [0; 4];
    for edge in &mut result {
        *edge = match edges.next()? {
            "0" | "auto" => 0,
            v => parse_offset_emu(v)?,
        };
    }
    edges.next().is_none().then_some(result)
}

#[derive(Clone, Copy)]
struct Size {
    w: f64,
    h: f64,
    assumed: bool,
}

fn word(b: &[u8]) -> Option<u16> {
    Some(u16::from_be_bytes(b.get(..2)?.try_into().ok()?))
}
fn dword(b: &[u8]) -> Option<u32> {
    Some(u32::from_be_bytes(b.get(..4)?.try_into().ok()?))
}

// Read only IFD0 resolution tags. Do not follow linked IFDs or thumbnails.
fn exif_density(data: &[u8]) -> Option<(f64, f64)> {
    let le = match data.get(..4)? {
        b"II*\0" => true,
        b"MM\0*" => false,
        _ => return None,
    };
    let short = |b: &[u8]| -> Option<u16> {
        let a = b.get(..2)?.try_into().ok()?;
        Some(if le {
            u16::from_le_bytes(a)
        } else {
            u16::from_be_bytes(a)
        })
    };
    let long = |b: &[u8]| -> Option<u32> {
        let a = b.get(..4)?.try_into().ok()?;
        Some(if le {
            u32::from_le_bytes(a)
        } else {
            u32::from_be_bytes(a)
        })
    };
    let dir = data.get(long(data.get(4..)?)? as usize..)?;
    let mut xy = [0.; 2];
    let mut unit = 2;
    for entry in dir
        .get(2..)?
        .chunks_exact(12)
        .take(usize::from(short(dir)?).min(512))
    {
        if long(&entry[4..])? != 1 {
            continue;
        }
        match (short(entry)?, short(&entry[2..])?) {
            (tag @ (282 | 283), 5) => {
                let r = data.get(long(&entry[8..])? as usize..)?;
                let n = long(r)?;
                let den = long(&r[4..])?;
                if den == 0 || n == 0 {
                    return None;
                }
                xy[(tag - 282) as usize] = f64::from(n) / f64::from(den);
            }
            (296, 3) => unit = short(&entry[8..])?,
            _ => {}
        }
    }
    let factor = match unit {
        2 => 1.,
        3 => 2.54,
        _ => return None,
    };
    (xy[0] > 0. && xy[1] > 0.).then_some((xy[0] * factor, xy[1] * factor))
}

// Writer uses device resolution when an image has no physical size.
// On Windows a custom desktop scale overrides the usual 96 logical DPI.
fn fallback_dpi() -> f64 {
    #[cfg(windows)]
    {
        static DPI: std::sync::OnceLock<f64> = std::sync::OnceLock::new();
        *DPI.get_or_init(|| {
            let dpi = winreg::RegKey::predef(winreg::enums::HKEY_CURRENT_USER)
                .open_subkey(r"Control Panel\Desktop")
                .ok()
                .filter(|key| key.get_value::<u32, _>("Win8DpiScaling").ok() == Some(1))
                .and_then(|key| key.get_value::<u32, _>("LogPixels").ok())
                .filter(|dpi| (48..=768).contains(dpi));
            f64::from(dpi.unwrap_or(96))
        })
    }
    #[cfg(not(windows))]
    {
        96.
    }
}

fn natural_size(bytes: &[u8]) -> Option<Size> {
    // Metadata only. Never allocate a pixel buffer or trust a declared chunk size.
    let mut density = None;
    let mut exif = None;
    let (w, h) = if bytes.starts_with(b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR") {
        let w = dword(bytes.get(16..)?)?;
        let h = dword(bytes.get(20..)?)?;
        let mut chunks = bytes.get(33..)?;
        loop {
            let n = dword(chunks)? as usize;
            match chunks.get(4..8)? {
                b"IDAT" => break,
                b"eXIf" => exif = exif_density(chunks.get(8..8usize.checked_add(n)?)?),
                b"pHYs" if n == 9 && chunks.get(16) == Some(&1) => {
                    density = Some((
                        dword(&chunks[8..])? as f64 * 0.0254,
                        dword(&chunks[12..])? as f64 * 0.0254,
                    ));
                }
                _ => {}
            }
            chunks = chunks.get(n.checked_add(12)?..)?;
        }
        (w, h)
    } else {
        let mut chunks = bytes.strip_prefix(&[0xff, 0xd8])?;
        loop {
            let marker = chunks.strip_prefix(&[0xff])?;
            let tag = *marker.first()?;
            let n = word(&marker[1..])? as usize;
            let segment = marker.get(3..n + 1)?;
            match tag {
                0xe0 if segment.starts_with(b"JFIF\0") => {
                    let unit = match segment.get(7)? {
                        1 => 1.,
                        2 => 2.54,
                        _ => 0.,
                    };
                    if unit > 0. {
                        density = Some((
                            word(segment.get(8..)?)? as f64 * unit,
                            word(segment.get(10..)?)? as f64 * unit,
                        ));
                    }
                }
                0xe1 if segment.starts_with(b"Exif\0\0") => exif = exif_density(&segment[6..]),
                0xc0..=0xc3 => {
                    break (
                        word(segment.get(3..)?)? as u32,
                        word(segment.get(1..)?)? as u32,
                    );
                }
                0xda | 0xd9 => return None,
                _ => {}
            }
            chunks = marker.get(n + 1..)?;
        }
    };
    let density = density.filter(|(x, y)| *x > 0. && *y > 0.).or(exif);
    let (dx, dy) = density.unwrap_or_else(|| {
        let dpi = fallback_dpi();
        (dpi, dpi)
    });
    if w == 0 || h == 0 || dx <= 0. || dy <= 0. {
        return None;
    }
    Some(Size {
        w: w as f64 * 914400. / dx,
        h: h as f64 * 914400. / dy,
        assumed: density.is_none(),
    })
}

#[derive(Default)]
pub(super) struct Sizes(BTreeMap<String, Option<Size>>);

impl Sizes {
    pub(super) fn crop(
        &mut self,
        package: Option<&mut OdtPackage<'_>>,
        path: &str,
        edges: Option<[i64; 4]>,
        limits: OdfImportLimits,
        cancellation: &CancellationToken,
        reporter: &mut Reporter,
    ) -> Result<Option<CropRect>, OdfError> {
        let Some([top, right, bottom, left]) = edges.filter(|v| *v != [0; 4]) else {
            return Ok(None);
        };
        let path = crate::package::normalized_part_path(path);
        if !self.0.contains_key(&path) {
            let size = if let Some(pkg) = package
                && pkg.entries().iter().any(|e| {
                    e.part_name == path && e.expanded_bytes <= limits.max_retained_part_bytes as u64
                }) {
                natural_size(&pkg.read_part_with_cancellation(&path, cancellation)?)
            } else {
                None
            };
            self.0.insert(path.clone(), size);
        }
        if let Some(size) = self.0[&path] {
            let units = |n: i64, span: f64| (n as f64 * 100000. / span).round() as i32;
            let crop = CropRect {
                left: units(left, size.w),
                right: units(right, size.w),
                top: units(top, size.h),
                bottom: units(bottom, size.h),
            };
            if [crop.left, crop.right, crop.top, crop.bottom]
                .iter()
                .all(|n| (0..100000).contains(n))
                && crop.left + crop.right < 100000
                && crop.top + crop.bottom < 100000
            {
                if size.assumed {
                    reporter.report("odf.draw.crop-assumed-dpi".into(), ModelOutcome::Degraded);
                }
                return Ok(Some(crop));
            }
        }
        reporter.report(
            "odf.style.graphic-clip-deferred".into(),
            ModelOutcome::Degraded,
        );
        Ok(None)
    }
}

#[test]
fn rotation_changes_origin_and_clip_preserves_edge_order() {
    assert_eq!(
        transform("rotate(90deg) translate(1in 1in)", 400, 200),
        Some((914300, 914100, Some(16200000)))
    );
    assert_eq!(
        transform("translate(1in 0) rotate(90deg) translate(0 1in)", 400, 200),
        Some((-100, -300, Some(16200000)))
    );
    assert!(transform("rotate(1) skewX(1)", 400, 200).is_none());
    assert_eq!(
        insets("rect(0, 1pt, auto, 2pt)"),
        Some([0, 12700, 0, 25400])
    );
}

#[test]
fn exif_resolution_is_bounded_and_unit_aware() {
    let mut data = b"II*\0\x08\0\0\0\x03\0".to_vec();
    for (tag, kind, value) in [(282u16, 5u16, 50u32), (283, 5, 58), (296, 3, 3)] {
        data.extend(tag.to_le_bytes());
        data.extend(kind.to_le_bytes());
        data.extend(1u32.to_le_bytes());
        data.extend(value.to_le_bytes());
    }
    for n in [0u32, 100, 1, 200, 1] {
        data.extend(n.to_le_bytes());
    }
    assert_eq!(exif_density(&data), Some((254., 508.)));
    for end in 0..data.len() {
        assert_eq!(exif_density(&data[..end]), None);
    }
}
