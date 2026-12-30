//! Bounded import of the first ODT page-layout geometry into schema-v1.

use crate::content::layout_properties::token;
use casual_doc_model::v1::{PageMargins, PageOrientation, PageSize, TextDirection};
use quick_xml::events::Event;
use quick_xml::{NsReader, events::BytesStart};

#[path = "page_selection.rs"]
mod page_selection;

/// The geometry found in one `style:page-layout-properties` element.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct PageLayoutGeometry {
    pub size: PageSize,
    pub margins: PageMargins,
    pub orientation: Option<PageOrientation>,
    pub columns: u16,
    pub column_gap_twips: Option<i32>,
    pub column_separator: Option<bool>,
    pub text_direction: Option<TextDirection>,
}

pub(crate) fn parse_page_layout(bytes: &[u8]) -> (Option<PageLayoutGeometry>, bool) {
    let defaults =
        page_selection::default_layout(bytes).and_then(|layout| parse_page_geometry(layout, None));
    let selected = page_selection::master_layout(bytes, None).and_then(|(_, layout)| layout);
    let layout = page_selection::layout_element(bytes, b"page-layout", selected.as_deref());
    let unresolved = selected.is_some() && layout.is_none();
    let geometry = layout
        .and_then(|layout| parse_page_geometry(layout, defaults))
        .or(defaults)
        .or_else(|| parse_page_geometry(NsReader::from_reader(bytes), None));
    (geometry, unresolved)
}

pub(crate) fn initial_master(bytes: &[u8]) -> Option<String> {
    page_selection::master_layout(bytes, None).map(|(name, _)| name)
}

pub(crate) fn master_geometry(bytes: &[u8], name: &str) -> Option<PageLayoutGeometry> {
    let (_, layout) = page_selection::master_layout(bytes, Some(name))?;
    let layout = page_selection::layout_element(bytes, b"page-layout", Some(layout.as_deref()?))?;
    let defaults =
        page_selection::default_layout(bytes).and_then(|layout| parse_page_geometry(layout, None));
    parse_page_geometry(layout, defaults)
}

// Keep the document reader positioned inside the selected layout. A detached
// XML slice would lose namespace bindings declared on its ancestors.
fn parse_page_geometry(
    mut reader: NsReader<&[u8]>,
    base: Option<PageLayoutGeometry>,
) -> Option<PageLayoutGeometry> {
    let mut result = None;
    let mut depth = 0usize;
    let mut in_columns = false;
    let mut band = None;
    loop {
        let event = reader.read_event().ok()?;
        let start = matches!(&event, Event::Start(_));
        match event {
            Event::Start(node) | Event::Empty(node) => {
                let named = |key: &[u8]| page_selection::named(&reader, &node, key);
                if depth == 0 && named(b"page-layout-properties") {
                    result = read_page_properties(&reader, &node, base);
                } else if depth == 0 && (named(b"header-style") || named(b"footer-style")) {
                    band = start.then(|| named(b"header-style"));
                } else if let Some(geometry) = result.as_mut() {
                    if depth == 1
                        && named(b"header-footer-properties")
                        && let Some(header) = band
                    {
                        for attr in node.attributes().flatten() {
                            let value = crate::content::decode_attribute(&attr).ok()?;
                            if token(&reader, attr.key, &value) != Some(b"min-height".as_slice()) {
                                continue;
                            }
                            let size = parse_twips(&value)?;
                            // ODF measures the outer margin to the running band;
                            // the model measures to the body and stores the band offset separately.
                            let m = &mut geometry.margins;
                            let (body, edge) = if header {
                                (&mut m.top_twips, &mut m.header_twips)
                            } else {
                                (&mut m.bottom_twips, &mut m.footer_twips)
                            };
                            *body = *edge.get_or_insert(*body) + size;
                        }
                    } else if depth == 1 && band.is_none() && named(b"columns") {
                        in_columns = start;
                        for attr in node.attributes().flatten() {
                            let value = crate::content::decode_attribute(&attr).ok()?;
                            match token(&reader, attr.key, &value).unwrap_or_default() {
                                b"column-count" => {
                                    if let Ok(n @ 1..=64) = value.parse::<u16>() {
                                        geometry.columns = n;
                                    }
                                }
                                b"column-gap" => {
                                    if let Some(gap) = parse_twips(&value) {
                                        geometry.column_gap_twips = Some(gap);
                                    }
                                }
                                _ => {}
                            }
                        }
                    } else if depth == 2 && in_columns && named(b"column-sep") {
                        geometry.column_separator =
                            Some(crate::content::layout_properties::separator(&reader, &node));
                    }
                }
                if start {
                    depth += 1;
                }
            }
            Event::End(_) => {
                if depth == 0 {
                    break;
                }
                depth -= 1;
                if depth == 1 {
                    in_columns = false;
                }
                if depth == 0 {
                    band = None;
                }
            }
            Event::Eof => break,
            _ => {}
        }
    }
    result
}

fn read_page_properties(
    reader: &NsReader<&[u8]>,
    start: &BytesStart<'_>,
    base: Option<PageLayoutGeometry>,
) -> Option<PageLayoutGeometry> {
    let mut width = None;
    let mut height = None;
    let mut margins = [None; 4];
    let mut all_margins = None;
    let mut gutter = base.and_then(|g| g.margins.gutter_twips);
    let mut orientation = base.and_then(|g| g.orientation);
    let mut columns = base.map_or(1, |g| g.columns);
    let mut column_gap_twips = base.and_then(|g| g.column_gap_twips);
    let mut column_separator = base.and_then(|g| g.column_separator);
    let mut text_direction = base.and_then(|g| g.text_direction);
    for attr in start.attributes().flatten() {
        let value = crate::content::decode_attribute(&attr).ok()?;
        match token(reader, attr.key, &value).unwrap_or_default() {
            b"page-width" => width = parse_twips(&value),
            b"page-height" => height = parse_twips(&value),
            b"margin" => all_margins = parse_twips(&value),
            b"margin-gutter" => gutter = parse_twips(&value).filter(|v| *v <= 31_680),
            b"margin-top" => margins[0] = parse_twips(&value),
            b"margin-bottom" => margins[1] = parse_twips(&value),
            b"margin-left" => margins[2] = parse_twips(&value),
            b"margin-right" => margins[3] = parse_twips(&value),
            b"print-orientation" => {
                orientation = match value.as_str() {
                    "landscape" => Some(PageOrientation::Landscape),
                    "portrait" => Some(PageOrientation::Portrait),
                    _ => None,
                }
            }
            b"column-count" => {
                columns = value
                    .parse()
                    .ok()
                    .filter(|value: &u16| *value > 0)
                    .unwrap_or(1)
            }
            b"column-gap" => column_gap_twips = parse_twips(&value),
            b"column-sep" => column_separator = Some(value == "true" || value == "1"),
            b"writing-mode" => {
                text_direction = match value.as_str() {
                    "lr-tb" => Some(TextDirection::LrTb),
                    "tb-rl" => Some(TextDirection::TbRl),
                    "bt-lr" => Some(TextDirection::BtLr),
                    _ => None,
                }
            }
            _ => {}
        }
    }
    for side in &mut margins {
        *side = side.or(all_margins);
    }
    Some(PageLayoutGeometry {
        size: PageSize {
            width_twips: width.unwrap_or_else(|| base.map_or(12_240, |g| g.size.width_twips)),
            height_twips: height.unwrap_or_else(|| base.map_or(15_840, |g| g.size.height_twips)),
        },
        margins: PageMargins {
            top_twips: margins[0].unwrap_or_else(|| base.map_or(1_440, |g| g.margins.top_twips)),
            bottom_twips: margins[1]
                .unwrap_or_else(|| base.map_or(1_440, |g| g.margins.bottom_twips)),
            start_twips: margins[2]
                .unwrap_or_else(|| base.map_or(1_440, |g| g.margins.start_twips)),
            end_twips: margins[3].unwrap_or_else(|| base.map_or(1_440, |g| g.margins.end_twips)),
            header_twips: None,
            footer_twips: None,
            gutter_twips: gutter,
        },
        orientation,
        columns,
        column_gap_twips,
        column_separator,
        text_direction,
    })
}

/// Shared page and section length conversion for nonnegative ODF dimensions.
pub(crate) fn parse_twips(value: &str) -> Option<i32> {
    let value = value.trim();
    let split = value
        .find(|character: char| character.is_ascii_alphabetic())
        .unwrap_or(value.len());
    let (number, unit) = value.split_at(split);
    let number = number.parse::<f64>().ok()?;
    let twips = match unit {
        "cm" => number * 1440.0 / 2.54,
        "mm" => number * 1440.0 / 25.4,
        "in" => number * 1440.0,
        "pt" => number * 20.0,
        _ => return None,
    };
    if !(0.0..=2_000_000.0).contains(&twips) {
        return None;
    }
    Some(twips.round() as i32)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_page_geometry_and_units() {
        let xml = br#"<style:page-layout-properties xmlns:style="urn:oasis:names:tc:opendocument:xmlns:style:1.0" xmlns:fo="urn:oasis:names:tc:opendocument:xmlns:xsl-fo-compatible:1.0" fo:page-width="21cm" fo:page-height="29.7cm" fo:margin-top="2cm" fo:margin-bottom="2cm" fo:margin-left="1.5cm" fo:margin-right="1.5cm" style:print-orientation="portrait"/>"#;
        let geometry = parse_page_layout(xml).0.unwrap();
        assert_eq!(geometry.size.width_twips, 11_906);
        assert_eq!(geometry.margins.top_twips, 1_134);
        assert_eq!(geometry.orientation, Some(PageOrientation::Portrait));
    }
}
