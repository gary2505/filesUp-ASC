//! Carry a legacy radial paint through the model's existing vector-media
//! interface. The SVG is also a portable fallback for generic consumers.
//! Only the independent outline uses the existing bitmap stroke painter.
use super::*;
use base64::{Engine, engine::general_purpose::STANDARD};
use std::fmt::Write;

pub(super) fn supported(shape: &ShapeDraft) -> bool {
    matches!(shape.radial_center, Some((_, OdfGradientKind::Radial, _)))
        && matches!(&shape.fill,Some(Fill::Gradient{stops,..}) if stops.len()>=2)
}

// Fold a leading positive scale into the object before the remaining
// transforms. Do not modify shared picture transforms or stroke widths.
pub(super) fn normalize_scale(mut shape: ShapeDraft) -> ShapeDraft {
    if !supported(&shape) || shape.stroke.is_some() {
        return shape;
    }
    let Some((args, tail)) = shape
        .transform
        .as_deref()
        .and_then(|s| s.trim().strip_prefix("scale("))
        .and_then(|s| s.split_once(')'))
    else {
        return shape;
    };
    let mut parts = args
        .split(|c: char| c.is_whitespace() || c == ',')
        .filter(|s| !s.is_empty());
    let Some(x) = parts.next().and_then(|v| v.parse::<f64>().ok()) else {
        return shape;
    };
    let Ok(y) = parts.next().map(str::parse::<f64>).transpose() else {
        return shape;
    };
    let w = shape.width_emu as f64 * x;
    let h = shape.height_emu as f64 * y.unwrap_or(x);
    if parts.next().is_some()
        || ![w, h]
            .into_iter()
            .all(|n| (1.0..=MAX_EMU as f64).contains(&n))
    {
        return shape;
    }
    shape.width_emu = w.round() as i64;
    shape.height_emu = h.round() as i64;
    shape.transform = (!tail.trim().is_empty()).then(|| tail.trim().to_owned());
    shape
}

pub(super) fn encode(shape: &ShapeDraft, map: &affine_raster::Map, pad: f64) -> Option<Vec<u8>> {
    let (center, _, _) = shape.radial_center?;
    let Fill::Gradient { stops, .. } = shape.fill.as_ref()? else {
        return None;
    };
    let [w, h] = [shape.width_emu, shape.height_emu].map(|n| n as f64);
    let [a, b, c, d, x, y] = map.gradient_matrix([w, h], pad);
    let [cx, cy] = center.map(|n| n as f64 / 100000.);
    let (ww, hh) = (map.width, map.height);
    let mut svg = format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink" viewBox="0 0 {ww} {hh}" data-odf-paint="radial" data-bounds="{w} {h}" data-center="{cx} {cy}" data-matrix="{a} {b} {c} {d} {x} {y}"><defs><clipPath id="outline">"#
    );
    let matrix = format!("matrix({a} {b} {c} {d} {x} {y})");
    if shape.geometry == ShapeGeometry::Ellipse {
        write!(
            svg,
            r#"<ellipse transform="{matrix}" cx="{}" cy="{}" rx="{}" ry="{}"/>"#,
            w / 2.,
            h / 2.,
            w / 2.,
            h / 2.
        )
        .ok()?;
    } else {
        write!(
            svg,
            r#"<rect transform="{matrix}" width="{w}" height="{h}"/>"#
        )
        .ok()?;
    }
    let dx = a.abs() * w + c.abs() * h;
    let dy = b.abs() * w + d.abs() * h;
    let gx = x + (a * w).min(0.) + (c * h).min(0.) + cx * dx;
    let gy = y + (b * w).min(0.) + (d * h).min(0.) + cy * dy;
    let r = dx.hypot(dy) / 2.;
    write!(svg,r#"</clipPath><radialGradient id="paint" gradientUnits="userSpaceOnUse" color-interpolation="sRGB" spreadMethod="pad" cx="{gx}" cy="{gy}" r="{r}">"#).ok()?;
    for stop in stops {
        let p = stop.position as f64 / 100000.;
        let c = stop.color;
        write!(
            svg,
            r##"<stop offset="{p}" stop-color="#{:02x}{:02x}{:02x}" stop-opacity="{}"/>"##,
            c.r,
            c.g,
            c.b,
            c.a as f64 / 255.
        )
        .ok()?;
    }
    write!(svg,r#"</radialGradient></defs><rect width="{ww}" height="{hh}" clip-path="url(#outline)" fill="url(#paint)"/>"#).ok()?;
    if shape.stroke.is_some() {
        let mut outline = shape.clone();
        outline.fill = None;
        let bytes = super::raster(&outline, map, pad)?;
        write!(svg,r#"<image width="{ww}" height="{hh}" preserveAspectRatio="none" xlink:href="data:image/png;base64,{}"/>"#,STANDARD.encode(bytes)).ok()?;
    }
    svg.push_str("</svg>");
    Some(svg.into_bytes())
}
