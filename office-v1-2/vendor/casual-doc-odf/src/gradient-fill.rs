//! ODF sweeps start downwards, with positive rotation towards the right.
//! The model starts at the positive x axis and turns clockwise.
use super::*;
#[path = "gradient-vector.rs"]
mod vector;

pub(super) fn angle(value: &str) -> Option<i32> {
    let s = value.trim();
    let degrees = if let Some(v) = s.strip_suffix("deg") {
        v.parse::<f64>().ok()?
    } else if let Some(v) = s.strip_suffix("grad") {
        v.parse::<f64>().ok()? * 0.9
    } else if let Some(v) = s.strip_suffix("rad") {
        v.parse::<f64>().ok()?.to_degrees()
    } else {
        s.parse::<i32>().ok()? as f64 / 10.
    };
    degrees
        .is_finite()
        .then(|| (degrees.rem_euclid(360.) * 60000.).round() as i32)
}

pub(super) fn scaled(rgb: RgbColor, amount: u32) -> RgbColor {
    let scale = |v: u8| ((u32::from(v) * amount + 50000) / 100000) as u8;
    RgbColor {
        r: scale(rgb.r),
        g: scale(rgb.g),
        b: scale(rgb.b),
    }
}

pub(super) fn read_stop(
    reader: &NsReader<&[u8]>,
    element: &BytesStart<'_>,
    gradient: &mut OdfGradient,
    reporter: &mut Reporter,
) -> Result<(), OdfError> {
    let (mut at, mut rgb, mut color) = (None, false, None);
    for attr in element.attributes() {
        let attr = attr.map_err(|_| OdfError::MalformedContent)?;
        if is_namespace_declaration(&attr) {
            continue;
        }
        let (ns, local) = reader.resolver().resolve_attribute(attr.key);
        let value = decode_attribute(&attr)?;
        match (namespace_kind(&ns), local.as_ref()) {
            (NamespaceKind::Svg, b"offset") => {
                at = parse_opacity(&value).or_else(|| {
                    value
                        .parse::<f64>()
                        .ok()
                        .filter(|n| (0.0..=1.0).contains(n))
                        .map(|n| (n * 100000.).round() as u32)
                });
            }
            (_, b"color-type") if loext_theme::matches_ns(&ns) => rgb = value == "rgb",
            (_, b"color-value") if loext_theme::matches_ns(&ns) => color = parse_rgb_color(&value),
            _ => reporter.report(attribute_feature(reader, &attr), ModelOutcome::Degraded),
        }
    }
    if let (Some(at), true, Some(color)) = (at, rgb, color)
        && gradient.stops.len() < 64
        && gradient.stops.last().is_none_or(|(p, _)| *p <= at as i32)
    {
        let [start, end] = gradient.intensity.map(u64::from);
        let amount = (start * u64::from(100000 - at) + end * u64::from(at)) / 100000;
        gradient
            .stops
            .push((at as i32, scaled(color, amount as u32)));
    } else {
        gradient.invalid_stops = true;
        reporter.report("odf.draw.gradient-stop".into(), ModelOutcome::Degraded);
    }
    Ok(())
}

pub(super) fn fill(g: &OdfGradient, opacity: Option<u32>, reporter: &mut Reporter) -> Fill {
    let fallback = [(0, g.start_color), (100000, g.end_color)];
    let source = if g.stops.len() >= 2 && !g.invalid_stops {
        g.stops.as_slice()
    } else {
        if g.stops.len() == 1 && !g.invalid_stops {
            reporter.report("odf.draw.gradient-stop".into(), ModelOutcome::Degraded);
        }
        &fallback
    };
    let border = g.border as i32;
    let mut stops = Vec::new();
    let mut push = |position, color| {
        stops.push(GradientStop {
            position,
            color: with_opacity(color, opacity),
        })
    };
    let pos =
        |n: i32| border + ((i64::from(n) * i64::from(100000 - border) + 50000) / 100000) as i32;
    match g.kind {
        OdfGradientKind::Linear => {
            for &(p, c) in source {
                push(pos(p), c);
            }
        }
        OdfGradientKind::Axial => {
            // ODF's start color is at the center and its end color at both edges.
            for &(p, c) in source.iter().rev() {
                push(pos(100000 - p) / 2, c);
            }
            for &(p, c) in source {
                let x = 100000 - pos(100000 - p) / 2;
                if x > 50000 {
                    push(x, c);
                }
            }
        }
        OdfGradientKind::Radial
        | OdfGradientKind::Ellipsoid
        | OdfGradientKind::Rectangular
        | OdfGradientKind::Square => {
            for &(p, c) in source.iter().rev() {
                // Radial gradients start at the perimeter. Apply the border
                // to the center color after reversing the stop order.
                push(
                    if g.kind == OdfGradientKind::Radial {
                        pos(100000 - p)
                    } else {
                        100000 - pos(p)
                    },
                    c,
                );
            }
        }
    }
    if let Some(first) = stops.first().cloned().filter(|s| s.position > 0) {
        stops.insert(
            0,
            GradientStop {
                position: 0,
                ..first
            },
        );
    }
    if let Some(last) = stops.last().cloned().filter(|s| s.position < 100000) {
        stops.push(GradientStop {
            position: 100000,
            ..last
        });
    }
    Fill::Gradient {
        stops,
        kind: match g.kind {
            OdfGradientKind::Linear | OdfGradientKind::Axial => GradientKind::Linear {
                angle: (5400000 - g.angle).rem_euclid(21600000),
            },
            OdfGradientKind::Radial
            | OdfGradientKind::Ellipsoid
            | OdfGradientKind::Rectangular
            | OdfGradientKind::Square => GradientKind::Radial,
        },
    }
}

// Preserve offset radial paints as vector resources. Other unsupported geometry keeps its reported fallback.
pub(super) fn place(
    shape: ShapeDraft,
    shapes: &mut Vec<ShapeDraft>,
    pictures: &mut Vec<AnchoredDrawingDraft>,
    package: Option<&mut crate::OdtPackage<'_>>,
    limits: OdfImportLimits,
    reporter: &mut Reporter,
) -> InlineDraft {
    let shape = vector::normalize_scale(shape);
    let native = vector::supported(&shape);
    let transformed = shape.transform.is_some();
    let pad = shape.stroke.map_or(0, |stroke| (stroke.width_emu + 1) / 2);
    let map = affine_raster::Map::padded(
        shape.transform.as_deref().unwrap_or("translate(0)"),
        shape.width_emu,
        shape.height_emu,
        pad,
    );
    if (shape.radial_center.is_some() || transformed)
        && matches!(
            shape.geometry,
            ShapeGeometry::Rectangle | ShapeGeometry::Ellipse
        )
        && shape.shadow.is_none()
        && let Some(map) = map
        && let Some(pkg) = package
        && let Some(part_name) =
            pkg.drawing_part(limits, if native { "svg" } else { "png" }, || {
                if native {
                    vector::encode(&shape, &map, pad as f64)
                } else {
                    raster(&shape, &map, pad as f64)
                }
            })
    {
        if !native && matches!(shape.fill, Some(Fill::Gradient { .. })) {
            reporter.report(
                "odf.draw.gradient-rasterized".into(),
                ModelOutcome::Degraded,
            );
        }
        if transformed && !native {
            reporter.report(
                "odf.draw.transform-rasterized".into(),
                ModelOutcome::Degraded,
            );
        }
        let index = pictures.len();
        pictures.push(AnchoredDrawingDraft {
            source_href: part_name.clone(),
            media_type: media_type_from_href(&part_name),
            part_name,
            rotation: None,
            crop: None,
            opacity: None,
            width_emu: map.width,
            height_emu: map.height,
            descr: None,
            horizontal_rel: shape.horizontal_rel,
            vertical_rel: shape.vertical_rel,
            horizontal_offset_emu: if transformed {
                map.x
            } else {
                shape
                    .horizontal_offset_emu
                    .saturating_sub(pad)
                    .max(-MAX_EMU)
            },
            vertical_offset_emu: if transformed {
                map.y
            } else {
                shape.vertical_offset_emu.saturating_sub(pad).max(-MAX_EMU)
            },
            horizontal_align: None,
            vertical_align: None,
            relative_height: shape.relative_height,
            wrap: shape.wrap,
            behind_doc: shape.behind_doc,
            wrap_side: shape.wrap_side,
            allow_overlap: shape.allow_overlap,
            wrap_top_emu: 0,
            wrap_bottom_emu: 0,
            wrap_start_emu: 0,
            wrap_end_emu: 0,
            flip_h: false,
            flip_v: false,
            border: None,
        });
        return InlineDraft::AnchoredDrawing(index);
    }
    if transformed {
        reporter.report(
            "odf.draw.shape-transform-deferred".into(),
            ModelOutcome::Degraded,
        );
    }
    let index = shapes.len();
    shapes.push(shape);
    InlineDraft::Shape(index)
}

fn raster(shape: &ShapeDraft, map: &affine_raster::Map, pad: f64) -> Option<Vec<u8>> {
    let (w, h) = (shape.width_emu as f64, shape.height_emu as f64);
    let fill = shape.fill.as_ref();
    let dash = shape.stroke.and_then(|s| s.dash).and_then(dash_canonical);
    let ellipse = shape.geometry == ShapeGeometry::Ellipse;
    // Integrate arc length once per ellipse. Equal angles are unequal distances.
    let mut arc = [0.; 257];
    if ellipse && dash.is_some() {
        for i in 1..arc.len() {
            let step = std::f64::consts::TAU / 256.;
            let (s, c) = ((i as f64 - 0.5) * step).sin_cos();
            arc[i] = arc[i - 1] + (w * s).hypot(h * c) * step / 2.;
        }
    }
    let painted = |x: f64, y: f64| {
        let Some(d) = &dash else { return true };
        let length = if ellipse {
            let a = (y / h).atan2(x / w).rem_euclid(std::f64::consts::TAU) * 256.
                / std::f64::consts::TAU;
            let i = (a as usize).min(255);
            arc[i] + (arc[i + 1] - arc[i]) * (a - i as f64)
        } else {
            let u = (x + w / 2.).clamp(0., w);
            let v = (y + h / 2.).clamp(0., h);
            if w / 2. - x.abs() < h / 2. - y.abs() {
                if x > 0. { w + v } else { 2. * (w + h) - v }
            } else if y > 0. {
                2. * w + h - u
            } else {
                u
            }
        };
        let gap = d.distance_emu as f64;
        let first = d.dots1_len_emu as f64 + gap;
        let second = d.dots2_len_emu as f64 + gap;
        let split = first * d.dots1 as f64;
        let pos = length % (split + second * d.dots2 as f64);
        if pos < split {
            pos % first < first - gap
        } else {
            (pos - split) % second < second - gap
        }
    };
    let (center, kind, angle) =
        shape
            .radial_center
            .unwrap_or(([50000; 2], OdfGradientKind::Radial, 0));
    let [cx, cy] = center.map(|n| n as f64 / 100000.);
    let (sin, cos) = (angle as f64 / 60000.).to_radians().sin_cos();
    let (mut rx, mut ry) = (
        (w * cos.abs() + h * sin.abs()) / 2.,
        (h * cos.abs() + w * sin.abs()) / 2.,
    );
    if kind == OdfGradientKind::Square {
        rx = rx.max(ry);
        ry = rx;
    }
    let linear = if let Some(Fill::Gradient {
        kind: GradientKind::Linear { angle },
        ..
    }) = fill
    {
        let (s, c) = (*angle as f64 / 60000.).to_radians().sin_cos();
        Some((c, s, w * c.abs() + h * s.abs()))
    } else {
        None
    };
    let radial_distance = map.radial_distance([w, h], pad, [cx, cy]);
    map.encode(|s, t| {
        // Writer centers the outline on the original path. Expand the
        // bitmap before transforming it, keeping fill coordinates unchanged.
        let (x, y) = ((s - 0.5) * (w + 2. * pad), (t - 0.5) * (h + 2. * pad));
        let inside = |offset: f64| {
            let (rx, ry) = (w / 2. + offset, h / 2. + offset);
            rx > 0.
                && ry > 0.
                && if shape.geometry == ShapeGeometry::Ellipse {
                    (x / rx).hypot(y / ry) <= 1.
                } else {
                    x.abs() <= rx && y.abs() <= ry
                }
        };
        if !inside(pad) {
            return [0; 4];
        }
        if !inside(-pad)
            && painted(x, y)
            && let Some(stroke) = shape.stroke
        {
            let c = with_opacity(stroke.color, stroke.opacity);
            return [c.r, c.g, c.b, c.a];
        }
        if !inside(0.) {
            return [0; 4];
        }
        let Some(fill) = fill else { return [0; 4] };
        let (s, t) = (x / w + 0.5, y / h + 0.5);
        let Fill::Gradient { stops, .. } = fill else {
            let c = fill.flat_color();
            return [c.r, c.g, c.b, c.a];
        };
        let (x, y) = ((s - cx) * w, (t - cy) * h);
        let (u, v) = ((x * cos - y * sin).abs(), (x * sin + y * cos).abs());
        let distance = if let Some((c, s, len)) = linear {
            0.5 + (x * c + y * s) / len
        } else {
            match kind {
                OdfGradientKind::Rectangular | OdfGradientKind::Square => {
                    ((u - (rx - ry).max(0.)).max(v - (ry - rx).max(0.))) / rx.min(ry)
                }
                OdfGradientKind::Ellipsoid => (u / rx).hypot(v / ry) / std::f64::consts::SQRT_2,
                _ => radial_distance(s, t),
            }
        };
        let p = (distance.clamp(0., 1.) * 100000.) as i32;
        let i = stops
            .partition_point(|s| s.position <= p)
            .clamp(1, stops.len() - 1);
        let (a, b) = (&stops[i - 1], &stops[i]);
        let t = if b.position == a.position {
            1.
        } else {
            f64::from(p - a.position) / f64::from(b.position - a.position)
        };
        let mix = |l: u8, r: u8| (f64::from(l) * (1. - t) + f64::from(r) * t).round() as u8;
        let (a, b) = (a.color, b.color);
        [mix(a.r, b.r), mix(a.g, b.g), mix(a.b, b.b), mix(a.a, b.a)]
    })
}
