use casual_doc_layout::{
    display::{DisplayList, PaintItem},
    units::{Rect, Twip},
};

use casual_doc_layout::{
    block::{BlockFragment, BorderPattern},
    page::Page,
};
use std::collections::BTreeSet;

type Rules = BTreeSet<(bool, i32, [u8; 4])>;

fn collect(block: &BlockFragment, rules: &mut Rules) {
    let BlockFragment::TableRow { cells, .. } = block else {
        return;
    };
    for cell in cells {
        let b = &cell.borders;
        for (vertical, sides) in [(true, [b.start, b.end]), (false, [b.top, b.bottom])] {
            for side in sides.into_iter().flatten() {
                if side.pattern == BorderPattern::Double {
                    rules.insert((vertical, side.width.raw(), side.color));
                }
            }
        }
        for child in &cell.blocks {
            collect(child, rules);
        }
    }
}

// The cell composer emits two thin fills per side. The layout already
// reserved three bands, but paint_border divides a single band again.
// Recover the full rule width and snap hairlines by their centre.
pub(super) fn align(page: &Page, scene: &mut DisplayList, dpi: f32) {
    let mut rules = Rules::new();
    for placed in &page.placed {
        collect(&placed.fragment, &mut rules);
    }
    if rules.is_empty() {
        return;
    }
    // Distinguish interior dividers from the perimeter before snapping:
    // adjacent cells paint the same vertical side from opposite directions.
    let mut starts = BTreeSet::new();
    let mut ends = BTreeSet::new();
    for group in scene.items.windows(4) {
        if let Some((true, start, end, band)) = opposite_edges(group, &rules)
            && let PaintItem::Rect { rect, .. } = &group[0]
        {
            starts.insert((start, rect.origin.y.0, rect.size.height.0, band));
            ends.insert((end, rect.origin.y.0, rect.size.height.0, band));
        }
    }
    let mut items = scene.items.as_mut_slice();
    while items.len() >= 4 {
        if let Some((vertical, start, end, band)) = opposite_edges(&items[..4], &rules) {
            let scale = f64::from(dpi) / 1440.;
            for (i, item) in items[..4].iter_mut().enumerate() {
                let PaintItem::Rect { rect, .. } = item else {
                    unreachable!()
                };
                let (origin, extent) = if vertical {
                    (&mut rect.origin.x, &mut rect.size.width)
                } else {
                    (&mut rect.origin.y, &mut rect.size.height)
                };
                let width = f64::from(band);
                let inset = if vertical { 0. } else { 1.5 * width };
                let axis = if i < 2 {
                    f64::from(start) + inset
                } else {
                    f64::from(end) - inset
                };
                let center = axis + if i % 2 == 0 { -width } else { width };
                let edge = if width * scale < 1. {
                    (center * scale).round_ties_even() / scale
                } else {
                    center - width / 2.
                };
                *origin = Twip(edge.round() as i32);
                *extent = Twip(band);
                if width * scale < 1. {
                    if vertical {
                        let key = (
                            if i < 2 { start } else { end },
                            rect.origin.y.0,
                            rect.size.height.0,
                            band,
                        );
                        let shared = starts.contains(&key) && ends.contains(&key);
                        // Dividers terminate inside the horizontal rules.
                        // Perimeter strokes extend to the outside corners.
                        let top = f64::from(rect.origin.y.0);
                        let bottom = top + f64::from(rect.size.height.0);
                        let (a, b) = if shared {
                            (
                                ((top + 3. * width) * scale).ceil(),
                                ((bottom - 3. * width) * scale).floor(),
                            )
                        } else {
                            (
                                ((top + 1.5 * width) * scale).floor(),
                                ((bottom - 1.5 * width) * scale).ceil(),
                            )
                        };
                        snap_span(&mut rect.origin.y, &mut rect.size.height, a, b, scale);
                    } else {
                        let left = f64::from(rect.origin.x.0) * scale;
                        let right = left + f64::from(rect.size.width.0) * scale;
                        snap_span(
                            &mut rect.origin.x,
                            &mut rect.size.width,
                            left.floor(),
                            right.ceil(),
                            scale,
                        );
                    }
                }
            }
            items = &mut items[4..];
        } else {
            items = &mut items[1..];
        }
    }
}

fn snap_span(start: &mut Twip, length: &mut Twip, first: f64, last: f64, scale: f64) {
    if last > first {
        *start = Twip((first / scale).round() as i32);
        *length = Twip(((last - first) / scale).round() as i32);
    }
}

fn opposite_edges(items: &[PaintItem], rules: &Rules) -> Option<(bool, i32, i32, i32)> {
    fn rule(item: &PaintItem) -> Option<Rect> {
        match item {
            PaintItem::Rect {
                rect,
                fill: Some(_),
                stroke: None,
            } => Some(*rect),
            _ => None,
        }
    }
    let a = rule(&items[0])?;
    let vertical = a.size.width < a.size.height;
    let axes = |r: Rect| {
        if vertical {
            (r.origin.x.0, r.origin.y.0, r.size.width.0, r.size.height.0)
        } else {
            (r.origin.y.0, r.origin.x.0, r.size.height.0, r.size.width.0)
        }
    };
    let (start, offset, thin, length) = axes(a);
    let position = |item| {
        let (x, y, w, h) = axes(rule(item)?);
        (y == offset && w == thin && h == length).then_some(x)
    };
    let step = position(&items[1])?.checked_sub(start)?;
    let band = step.checked_add(thin)?;
    let last = position(&items[2])?;
    let end = last.checked_add(band)?;
    for pair in items.chunks_exact(2) {
        let color = |item: &PaintItem| match item {
            PaintItem::Rect { fill: Some(c), .. } => Some([c.r, c.g, c.b, c.a]),
            _ => None,
        };
        let first = color(&pair[0])?;
        if color(&pair[1])? != first || !rules.contains(&(vertical, band, first)) {
            return None;
        }
    }
    (thin > 0
        && step > thin
        && (band / 3).max(1) == thin
        && length > band
        && last > start.checked_add(band)?
        && position(&items[3])? == last.checked_add(step)?)
    .then_some((vertical, start, end, band))
}

#[test]
fn rules_require_matching_double_border_metadata() {
    use casual_doc_layout::{
        display::Color,
        units::{Point, Size},
    };
    let items = [0, 4, 95, 99].map(|y| PaintItem::Rect {
        rect: Rect::new(Point::new(Twip(0), Twip(y)), Size::new(Twip(300), Twip(1))),
        fill: Some(Color {
            r: 12,
            g: 34,
            b: 56,
            a: 255,
        }),
        stroke: None,
    });
    let color = [12, 34, 56, 255];
    let mut rules = Rules::from([(true, 5, color), (false, 6, color)]);
    assert_eq!(opposite_edges(&items, &rules), None);
    rules.insert((false, 5, color));
    assert_eq!(opposite_edges(&items, &rules), Some((false, 0, 100, 5)));
}
