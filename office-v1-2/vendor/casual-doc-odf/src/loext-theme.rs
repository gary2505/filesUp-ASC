//! LibreOffice palette and unmodified theme color references.
use super::{OdfError, decode_attribute, is_namespace_declaration, parse_rgb_color};
use casual_doc_model::v1::{ColorScheme, SchemeColor, ThemeColorRef};
use quick_xml::{NsReader, events::BytesStart, name::ResolveResult};

const LOEXT: &[u8] = b"urn:org:documentfoundation:names:experimental:office:xmlns:loext:1.0";

pub(super) fn matches_ns(namespace: &ResolveResult<'_>) -> bool {
    matches!(namespace, ResolveResult::Bound(uri) if uri.as_ref() == LOEXT)
}

#[derive(Default)]
pub(super) struct Palette {
    scheme: ColorScheme,
    mask: u16,
    pub(super) active: bool,
    pub(super) colors: bool,
}

impl Palette {
    pub(super) fn read(
        &mut self,
        reader: &NsReader<&[u8]>,
        node: &BytesStart<'_>,
        depth: usize,
        local: &[u8],
    ) -> Result<bool, OdfError> {
        let mut name = None;
        let mut color = None;
        for attr in node.attributes() {
            let attr = attr.map_err(|_| OdfError::MalformedContent)?;
            if is_namespace_declaration(&attr) {
                continue;
            }
            let (ns, key) = reader.resolver().resolve_attribute(attr.key);
            if !matches_ns(&ns) {
                return Ok(false);
            }
            let value = decode_attribute(&attr)?;
            if value.len() > 255 {
                return Ok(false);
            }
            match key.as_ref() {
                b"name" => name = Some(value),
                b"color" => color = parse_rgb_color(&value),
                _ => return Ok(false),
            }
        }
        match (depth, local) {
            (3, b"theme") if self.mask == 0 => {
                self.active = true;
                self.scheme.name = name.unwrap_or_default();
            }
            (4, b"theme-colors") if self.active => {
                self.colors = true;
                if let Some(name) = name {
                    self.scheme.name = name;
                }
            }
            (5, b"color") if self.colors => {
                let Some(rgb) = color else { return Ok(false) };
                let (bit, target) = match name.as_deref() {
                    Some("dark1") => (0, &mut self.scheme.dark1),
                    Some("light1") => (1, &mut self.scheme.light1),
                    Some("dark2") => (2, &mut self.scheme.dark2),
                    Some("light2") => (3, &mut self.scheme.light2),
                    Some("accent1") => (4, &mut self.scheme.accent1),
                    Some("accent2") => (5, &mut self.scheme.accent2),
                    Some("accent3") => (6, &mut self.scheme.accent3),
                    Some("accent4") => (7, &mut self.scheme.accent4),
                    Some("accent5") => (8, &mut self.scheme.accent5),
                    Some("accent6") => (9, &mut self.scheme.accent6),
                    Some("hyperlink") => (10, &mut self.scheme.hyperlink),
                    Some("followed-hyperlink") => (11, &mut self.scheme.followed_hyperlink),
                    _ => return Ok(false),
                };
                if self.mask & (1 << bit) != 0 {
                    return Ok(false);
                }
                *target = SchemeColor::Srgb(rgb);
                self.mask |= 1 << bit;
            }
            _ => return Ok(false),
        }
        Ok(true)
    }

    pub(super) fn finish(self, reporter: &mut super::Reporter) -> Option<ColorScheme> {
        if self.mask == 0xfff {
            return Some(self.scheme);
        }
        if self.mask != 0 {
            reporter.report("odf.theme.incomplete".into(), super::ModelOutcome::Degraded);
        }
        None
    }
}

pub(super) fn reference(
    reader: &NsReader<&[u8]>,
    node: &BytesStart<'_>,
) -> Result<Option<ThemeColorRef>, OdfError> {
    let mut theme = false;
    let mut slot = None;
    for attr in node.attributes() {
        let attr = attr.map_err(|_| OdfError::MalformedContent)?;
        if is_namespace_declaration(&attr) {
            continue;
        }
        let (ns, key) = reader.resolver().resolve_attribute(attr.key);
        if !matches_ns(&ns) {
            return Ok(None);
        }
        let value = decode_attribute(&attr)?;
        match key.as_ref() {
            b"color-type" => theme = value == "theme",
            b"theme-type" => {
                slot = match value.as_str() {
                    "dark1" => Some(ThemeColorRef::Dark1),
                    "light1" => Some(ThemeColorRef::Light1),
                    "dark2" => Some(ThemeColorRef::Dark2),
                    "light2" => Some(ThemeColorRef::Light2),
                    "accent1" => Some(ThemeColorRef::Accent1),
                    "accent2" => Some(ThemeColorRef::Accent2),
                    "accent3" => Some(ThemeColorRef::Accent3),
                    "accent4" => Some(ThemeColorRef::Accent4),
                    "accent5" => Some(ThemeColorRef::Accent5),
                    "accent6" => Some(ThemeColorRef::Accent6),
                    "hyperlink" => Some(ThemeColorRef::Hyperlink),
                    "followed-hyperlink" => Some(ThemeColorRef::FollowedHyperlink),
                    _ => None,
                }
            }
            _ => return Ok(None),
        }
    }
    Ok(if theme { slot } else { None })
}

/// Writer stores solid paragraph backgrounds both as fo:background-color
/// and as extended drawing properties. Only the latter can request a pattern.
pub(super) fn paragraph_fill(
    reader: &NsReader<&[u8]>,
    node: &BytesStart<'_>,
    shading: &mut super::Shading,
    reporter: &mut super::Reporter,
) -> Result<(), OdfError> {
    let mut fill = None;
    let mut color = None;
    for attr in node.attributes() {
        let attr = attr.map_err(|_| OdfError::MalformedContent)?;
        if is_namespace_declaration(&attr) {
            continue;
        }
        let (ns, key) = reader.resolver().resolve_attribute(attr.key);
        match (super::namespace_kind(&ns), key.as_ref()) {
            (super::NamespaceKind::Draw, b"fill") => fill = Some(decode_attribute(&attr)?),
            (super::NamespaceKind::Draw, b"fill-color") => color = Some(decode_attribute(&attr)?),
            _ => reporter.report(
                super::attribute_feature(reader, &attr),
                super::ModelOutcome::Degraded,
            ),
        }
    }
    match (fill.as_deref(), color.as_deref()) {
        (Some("none"), _) => {
            super::background("transparent", shading);
        }
        (Some("solid"), Some(value)) if parse_rgb_color(value).is_some() => {
            super::background(value, shading);
        }
        _ => reporter.report(
            "odf.loext.paragraph-fill".into(),
            super::ModelOutcome::Degraded,
        ),
    }
    Ok(())
}
