//! Literal ODF enhanced paths, including outlines from PDF-to-ODT conversion.
use super::{BytesStart, NamespaceKind, NsReader, decode_attribute, namespace_kind};
use casual_doc_model::v1::{CustomGeometry, GeometryPoint, ShapePath, ShapePathCommand as Cmd};

pub(super) fn read(reader: &NsReader<&[u8]>, element: &BytesStart<'_>) -> Option<CustomGeometry> {
    let mut view = None;
    let mut data = None;
    let mut sub_view = None;
    for attr in element.attributes() {
        let attr = attr.ok()?;
        let (ns, key) = reader.resolver().resolve_attribute(attr.key);
        let value = decode_attribute(&attr).ok()?;
        match (namespace_kind(&ns), key.as_ref()) {
            (NamespaceKind::Svg, b"viewBox") => view = Some(value),
            (NamespaceKind::Draw, b"enhanced-path") => data = Some(value),
            (NamespaceKind::Draw, b"mirror-horizontal" | b"mirror-vertical")
                if value == "false" => {}
            (NamespaceKind::Draw, b"type") => {}
            (NamespaceKind::Foreign, b"sub-view-size") if matches!(ns, quick_xml::name::ResolveResult::Bound(uri) if uri.as_ref() == b"http://openoffice.org/2010/draw") => {
                sub_view = Some(value)
            }
            _ => return None,
        }
    }
    let view = view?;
    if let Some(size) = sub_view
        && !view
            .split_ascii_whitespace()
            .skip(2)
            .eq(size.split_ascii_whitespace())
    {
        return None;
    }
    parse(&view, &data?)
}

fn parse(view: &str, data: &str) -> Option<CustomGeometry> {
    let mut dims = view.split_ascii_whitespace();
    let mut number = || dims.next()?.parse::<i64>().ok();
    let (x, y, w, h) = (number()?, number()?, number()?, number()?);
    if dims.next().is_some() || x != 0 || y != 0 || w < 0 || h < 0 || w.max(h) == 0 {
        return None;
    }
    let mut commands = Vec::new();
    let mut tokens = data.split_ascii_whitespace().peekable();
    while let Some(op) = tokens.next() {
        if commands.len() >= 4096 {
            return None;
        }
        match op {
            "M" | "L" => {
                let mut start = op == "M";
                loop {
                    let x = tokens.next()?.parse::<i64>().ok()?;
                    let y = tokens.next()?.parse::<i64>().ok()?;
                    if commands.len() >= 4096 || (w == 0 && x != 0) || (h == 0 && y != 0) {
                        return None;
                    }
                    let point = GeometryPoint::literal(x, y);
                    commands.push(if start {
                        Cmd::MoveTo { point }
                    } else {
                        Cmd::LineTo { point }
                    });
                    start = false;
                    if !tokens.peek().is_some_and(|t| t.parse::<i64>().is_ok()) {
                        break;
                    }
                }
            }
            "Z" => commands.push(Cmd::Close),
            "N" if tokens.peek().is_none() => break,
            _ => return None,
        }
    }
    let mut path = ShapePath::new(commands);
    path.width_emu = w.max(1);
    path.height_emu = h.max(1);
    let geometry = CustomGeometry::single_path(path);
    geometry.check(&[]).ok()?;
    Some(geometry)
}

#[test]
fn literal_outlines_and_rules_are_bounded() {
    assert!(parse("0 0 100 100", "M 0 0 L 100 0 100 100 Z N").is_some());
    assert!(parse("0 0 100 0", "M 0 0 L 100 0 N").is_some());
    assert!(parse("0 0 100 100", "M 0 0 L ?f1 100 Z N").is_none());
    assert!(parse("0 0 100 100", "M 0 0 L 100 100 N M 0 0").is_none());
}
