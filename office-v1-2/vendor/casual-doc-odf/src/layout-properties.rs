//! Attribute ownership shared with page_style and section_timeline.
use super::{
    BytesStart, NamespaceKind as Ns, NsReader, OdfError, decode_attribute,
    is_namespace_declaration, loext_theme, namespace_kind, parse_length_to_twips,
};

// 🔍 SEARCH: ODF layout dispatch. The style audit and geometry readers
// use the same namespace and value checks. Unknown attributes remain findings.
pub(crate) fn token<'a>(
    reader: &NsReader<&[u8]>,
    key: quick_xml::name::QName<'a>,
    value: &str,
) -> Option<&'a [u8]> {
    let (ns, local) = reader.resolver().resolve_attribute(key);
    let key = local.into_inner();
    let valid = match (namespace_kind(&ns), key) {
        (Ns::Fo | Ns::Style, b"column-count") => matches!(value.parse::<u16>(), Ok(1..=64)),
        (
            Ns::Fo,
            b"min-height" | b"column-gap" | b"page-width" | b"page-height" | b"margin"
            | b"margin-left" | b"margin-right" | b"margin-top" | b"margin-bottom" | b"start-indent"
            | b"end-indent",
        )
        | (Ns::Style, b"column-width") => crate::page_style::parse_twips(value).is_some(),
        (Ns::Style, b"rel-width") => value
            .strip_suffix('*')
            .and_then(|n| n.parse::<u64>().ok())
            .is_some_and(|n| n > 0),
        (Ns::Style, b"print-orientation") => matches!(value, "portrait" | "landscape"),
        (Ns::Style, b"writing-mode") => matches!(value, "lr-tb" | "tb-rl" | "bt-lr"),
        (Ns::Style, b"style") => true,
        (Ns::Style | Ns::Fo, b"column-sep") => matches!(value, "true" | "false" | "1" | "0"),
        (Ns::Foreign, b"margin-gutter") => {
            loext_theme::matches_ns(&ns)
                && matches!(crate::page_style::parse_twips(value), Some(0..=31_680))
        }
        _ => false,
    };
    valid.then_some(key)
}

pub(crate) fn separator(reader: &NsReader<&[u8]>, node: &BytesStart<'_>) -> bool {
    !node.attributes().flatten().any(|a| {
        token(reader, a.key, "").is_some_and(|key| key == b"style")
            && decode_attribute(&a).as_deref().ok() == Some("none")
    })
}

pub(super) fn delegated(
    reader: &NsReader<&[u8]>,
    element: &BytesStart<'_>,
    key: &[u8],
    section: bool,
    reporter: &mut super::Reporter,
) -> Result<bool, OdfError> {
    let mut grid_off = false;
    let mut grid_detail = false;
    let mut disabled = false;
    for attr in element.attributes() {
        let attr = attr.map_err(|_| OdfError::MalformedContent)?;
        if is_namespace_declaration(&attr) {
            continue;
        }
        let (ns, local) = reader.resolver().resolve_attribute(attr.key);
        let kind = namespace_kind(&ns);
        let value = decode_attribute(&attr)?;
        let v = value.as_str();
        let known = match (key, kind, local.as_ref()) {
            (b"column-sep", Ns::Style, b"style") => matches!(v, "none" | "solid"),
            (b"column-sep", Ns::Style, b"height") => v == "100%",
            (b"header-footer-properties", Ns::Fo, b"min-height") => {
                token(reader, attr.key, v).is_some()
            }
            (b"header-footer-properties", Ns::Fo, b"margin-left" | b"margin-right") => {
                crate::page_style::parse_twips(v) == Some(0)
            }
            // Explicit column runs already flow sequentially to the next break.
            (b"section-properties", Ns::Text, b"dont-balance-text-columns") if section => v == "true",
            (b"section-properties", Ns::Style, b"editable") if section => v == "false",
            (b"section-properties", Ns::Style, b"writing-mode") => v == "lr-tb",
            (b"page-layout", Ns::Style, b"name") => !v.is_empty(),
            (b"columns", Ns::Fo, b"column-count" | b"column-gap")
            | (b"column", _, b"rel-width" | b"column-width" | b"start-indent" | b"end-indent")
            | (
                b"page-layout-properties",
                _,
                b"page-width" | b"page-height" | b"margin" | b"margin-left" | b"margin-right"
                | b"margin-top" | b"margin-bottom" | b"print-orientation" | b"writing-mode"
                | b"margin-gutter",
            ) => token(reader, attr.key, v).is_some(),
            (b"page-layout-properties", Ns::Style, b"num-format") => v == "1",
            (b"page-layout-properties", Ns::Style, b"footnote-max-height") => {
                parse_length_to_twips(v) == Some(0)
            }
            (b"page-layout-properties", Ns::Style, b"layout-grid-mode") => {
                grid_off = v == "none";
                grid_off
            }
            (b"page-layout-properties", Ns::Style, b"layout-grid-standard-mode") => v == "true",
            (
                b"page-layout-properties",
                Ns::Style,
                b"layout-grid-color"
                | b"layout-grid-lines"
                | b"layout-grid-base-height"
                | b"layout-grid-ruby-height"
                | b"layout-grid-ruby-below"
                | b"layout-grid-print"
                | b"layout-grid-display"
                | b"layout-grid-base-width"
                | b"layout-grid-snap-to",
            ) => {
                grid_detail = true;
                true
            }
            (b"drawing-page-properties", Ns::Draw, b"background-size") => v == "full",
            (b"linenumbering-configuration", Ns::Text, b"number-lines") => {
                disabled = v == "false";
                disabled
            }
            (
                b"linenumbering-configuration",
                Ns::Text,
                b"offset" | b"number-position" | b"increment",
            )
            | (b"linenumbering-configuration", Ns::Style, b"num-format") => true,
            _ => false,
        };
        if !known {
            if matches!(
                key,
                b"column-sep"
                    | b"header-footer-properties"
                    | b"column"
                    | b"columns"
                    | b"page-layout-properties"
            ) {
                reporter.report(
                    super::attribute_feature(reader, &attr),
                    super::ModelOutcome::Degraded,
                );
            } else {
                return Ok(false);
            }
        }
    }
    if grid_detail && !grid_off {
        reporter.report("odf.page.layout-grid".into(), super::ModelOutcome::Degraded);
    }
    Ok(key != b"linenumbering-configuration" || disabled)
}
