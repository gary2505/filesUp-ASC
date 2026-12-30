//! Area coverage for small single-color text. Edges add signed areas to
//! rows, so holes subtract from their enclosing contours. Unsupported
//! paint or excessive work falls back to the normal supersampled paths.
use super::ink::{GRID, ROWS};
use casual_doc_layout::{
    display::{Color, DisplayList, Fill, PaintItem, PathCommand, ShapeGeometry},
    units::Point,
};
use image::{Rgba, RgbaImage};

#[derive(Clone, Copy)]
struct Vertex(f64, f64);

impl From<Point> for Vertex {
    fn from(p: Point) -> Self {
        Self(p.x.0 as f64 / GRID as f64, p.y.0 as f64 / GRID as f64)
    }
}

struct Coverage {
    width: usize,
    height: usize,
    delta: Vec<f64>,
    budget: usize,
}

fn midpoint(a: Vertex, b: Vertex, c: Vertex) -> Vertex {
    // A shallow arc spans at most one endpoint row. Use half-rows
    // for its two segments so they share the endpoint sampling grid.
    let rows = f64::from(ROWS);
    let y = (a.1 + 2. * b.1 + c.1) * 0.25;
    let y = if (c.1 - a.1).abs() * rows <= 1. {
        (y * (2. * rows)).round() / (2. * rows)
    } else {
        y
    };
    Vertex((a.0 + 2. * b.0 + c.0) * 0.25, y)
}

impl Coverage {
    fn new(width: u32, height: u32) -> Self {
        Self {
            width: width as usize,
            height: height as usize,
            delta: vec![0.; (width as usize + 1) * height as usize],
            budget: 4_000_000,
        }
    }

    fn edge(&mut self, a: Vertex, b: Vertex) -> Option<()> {
        if a.1 == b.1 {
            return Some(());
        }
        let (top, bottom, sign) = if a.1 < b.1 { (a, b, 1.) } else { (b, a, -1.) };
        let slope = (bottom.0 - top.0) / (bottom.1 - top.1);
        let at = |y| top.0 + (y - top.1) * slope;
        for y in top.1.floor() as usize..(bottom.1.ceil() as usize).min(self.height) {
            let lo = top.1.max(y as f64);
            let hi = bottom.1.min(y as f64 + 1.);
            let (x1, x2) = (at(lo), at(hi));
            let (l, r) = (x1.min(x2), x1.max(x2));
            let weight = sign * (hi - lo);
            let start = (l.floor() as usize).min(self.width);
            let end = (r.ceil() as usize).min(self.width);
            self.budget = self.budget.checked_sub(end - start + 1)?;
            let row = y * (self.width + 1);
            let mut prev = 0.;
            for x in start..end {
                // Integral of the fraction to the right of a linear edge.
                let dist = x as f64 + 1.;
                let u = (dist - l).clamp(0., 1.);
                let v = (dist - r).clamp(0., 1.);
                let area = if l == r {
                    u
                } else {
                    (0.5 * (u * u - v * v) + (x as f64 - l).max(0.) - (x as f64 - r).max(0.))
                        / (r - l)
                };
                self.delta[row + x] += (area - prev) * weight;
                prev = area;
            }
            self.delta[row + end] += (1. - prev) * weight;
        }
        Some(())
    }

    fn contour(&mut self, commands: &[PathCommand]) -> Option<()> {
        let mut current = None;
        let mut start = None;
        for command in commands {
            match *command {
                PathCommand::MoveTo { point } => {
                    if current.is_some() {
                        return None;
                    }
                    current = Some(Vertex::from(point));
                    start = current;
                }
                PathCommand::LineTo { point } => {
                    self.edge(current?, point.into())?;
                    current = Some(point.into());
                }
                PathCommand::QuadTo { control, point } => {
                    let (a, b, c) = (current?, Vertex::from(control), Vertex::from(point));
                    // Tiny quadratic segments need only one midpoint. Let
                    // the general painter handle larger curvature.
                    let bend = (a.0 - 2. * b.0 + c.0)
                        .abs()
                        .max((a.1 - 2. * b.1 + c.1).abs());
                    if bend > 4. {
                        return None;
                    }
                    let m = midpoint(a, b, c);
                    self.edge(a, m)?;
                    self.edge(m, c)?;
                    current = Some(c);
                }
                PathCommand::Close => {
                    self.edge(current.take()?, start.take()?)?;
                }
                _ => return None,
            }
        }
        current.is_none().then_some(())
    }
}

pub(super) fn render(
    paths: &DisplayList,
    width: u32,
    height: u32,
    background: [u8; 3],
    underlay: Option<&[u8]>,
) -> Option<RgbaImage> {
    let mut mask = Coverage::new(width, height);
    let mut depth = 0usize;
    let mut ink = None;
    for item in &paths.items {
        match item {
            PaintItem::PushClip(_) => depth += 1,
            PaintItem::PopClip => depth = depth.checked_sub(1)?,
            PaintItem::Shape {
                geometry: ShapeGeometry::Path { commands, .. },
                fill: Some(Fill::Solid(Color { r, g, b, a: 255 })),
                stroke: None,
                transform: None,
                ..
            } if depth == 0 => {
                let rgb = [*r, *g, *b];
                if ink.replace(rgb).is_some_and(|prev| prev != rgb) {
                    return None;
                }
                mask.contour(commands)?;
            }
            _ => return None,
        }
    }
    let ink = ink?;
    let mut result = RgbaImage::new(width, height);
    for (y, row) in result.rows_mut().enumerate() {
        let mut area = 0.;
        for (x, pixel) in row.enumerate() {
            area += mask.delta[y * (mask.width + 1) + x];
            let alpha = ((area.abs() * 256. + 1e-7) as u32).min(255);
            let i = 4 * (y * mask.width + x);
            let base = underlay.map_or(&background[..], |data| &data[i..i + 3]);
            let mut rgba = [255; 4];
            for k in 0..3 {
                rgba[k] = ((u32::from(ink[k]) * alpha + u32::from(base[k]) * (255 - alpha) + 127)
                    / 255) as u8;
            }
            *pixel = Rgba(rgba);
        }
    }
    Some(result)
}

#[test]
fn fractional_coverage_respects_holes_and_negative_origins() {
    let mut m = Coverage::new(4, 1);
    for (x, dy) in [(-0.5, 1.), (1.25, -1.), (2., 1.), (3.5, -1.)] {
        m.edge(Vertex(x, 0.5 - dy / 2.), Vertex(x, 0.5 + dy / 2.))
            .unwrap();
    }
    let mut sum = 0.;
    let row: Vec<_> = m.delta[..4]
        .iter()
        .map(|d| {
            sum += d;
            sum
        })
        .collect();
    assert_eq!(row, [1., 0.25, 1., 0.5]);
}

#[test]
fn shallow_arcs_share_half_rows_in_both_directions() {
    let a = Vertex(0., 0.);
    let b = Vertex(0.5, 0.1875);
    let c = Vertex(1., 0.25);
    assert_eq!(midpoint(a, b, c).1, 0.125);
    assert_eq!(midpoint(c, b, a).1, 0.125);
    assert_eq!(midpoint(a, b, Vertex(1., 0.5)).1, 0.21875);
}
