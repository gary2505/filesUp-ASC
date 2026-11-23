//! Resolve ODF font-face aliases before the existing style inheritance pass.
use super::{FontName, FontRef, NamespaceKind, OdfError, StyleCatalog, is_name, resolved_name};
use quick_xml::{NsReader, events::Event};
use std::collections::BTreeMap;

pub(super) fn resolve(
    catalog: &mut StyleCatalog,
    content: &[u8],
    styles: Option<&[u8]>,
) -> Result<(), OdfError> {
    // Both parts have already passed the bounded style-document parser.
    let mut faces = BTreeMap::new();
    for bytes in styles.into_iter().chain(std::iter::once(content)) {
        let mut reader = NsReader::from_reader(bytes);
        loop {
            match reader.read_event().map_err(|_| OdfError::MalformedContent)? {
                Event::Eof => break,
                Event::Start(node) | Event::Empty(node)
                    if is_name(&resolved_name(&reader, &node), NamespaceKind::Style, b"font-face") => {
                    let mut name = None;
                    let mut family = None;
                    for attr in node.attributes() {
                        let attr = attr.map_err(|_| OdfError::MalformedContent)?;
                        let (namespace, local) = reader.resolver().resolve_attribute(attr.key);
                        let value = super::decode_attribute(&attr)?;
                        match (super::namespace_kind(&namespace), local.as_ref()) {
                            (NamespaceKind::Style, b"name") => name = Some(value),
                            (NamespaceKind::Svg, b"font-family") => family = first_family(&value),
                            _ => {},
                        }
                    }
                    if let (Some(name), Some(family)) = (name, family) {
                        faces.insert(name, family);
                    }
                }
                _ => {},
            }
        }
    }
    for style in catalog.automatic.values_mut().chain(catalog.defaults.values_mut()) {
        if style.run_properties.font_ref.is_none()
            && let Some(alias) = &style.font_face_name {
            style.run_properties.font_ref = Some(FontRef::Named(FontName {
                name: faces.get(alias).unwrap_or(alias).clone(),
            }));
        }
    }
    Ok(())
}

fn first_family(value: &str) -> Option<String> {
    let value = value.trim();
    let family = if let Some(quote @ ('\'' | '"')) = value.chars().next() {
        value.get(1..)?.split(quote).next()?
    } else {
        value.split(',').next()?.trim()
    };
    (!family.is_empty() && family.len() <= 255).then(|| family.to_string())
}
