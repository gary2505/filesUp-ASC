//! Select the first master page's named layout before reading page geometry.
use quick_xml::{
    NsReader,
    events::{BytesStart, Event},
    name::ResolveResult,
};

const STYLE: &[u8] = b"urn:oasis:names:tc:opendocument:xmlns:style:1.0";

pub(super) fn default_layout(bytes: &[u8]) -> Option<NsReader<&[u8]>> {
    layout_element(bytes, b"default-page-layout", None)
}

pub(super) fn layout_element<'a>(
    bytes: &'a [u8],
    kind: &[u8],
    selected: Option<&str>,
) -> Option<NsReader<&'a [u8]>> {
    let mut reader = NsReader::from_reader(bytes);
    loop {
        match reader.read_event().ok()? {
            Event::Start(node) => {
                if named(&reader, &node, kind)
                    && selected.is_none_or(|name| {
                        style_attribute(&reader, &node, b"name").as_deref() == Some(name)
                    })
                {
                    return Some(reader);
                }
            }
            Event::Eof => return None,
            _ => {}
        }
    }
}

pub(super) fn master_layout(
    bytes: &[u8],
    target: Option<&str>,
) -> Option<(String, Option<String>)> {
    let mut reader = NsReader::from_reader(bytes);
    loop {
        match reader.read_event().ok()? {
            Event::Start(node) | Event::Empty(node) if named(&reader, &node, b"master-page") => {
                let name = style_attribute(&reader, &node, b"name").unwrap_or_default();
                if target.is_none_or(|target| target == name) {
                    return Some((name, style_attribute(&reader, &node, b"page-layout-name")));
                }
            }
            Event::Eof => return None,
            _ => {}
        }
    }
}

pub(super) fn named(reader: &NsReader<&[u8]>, node: &BytesStart<'_>, local: &[u8]) -> bool {
    let (namespace, name) = reader.resolver().resolve_element(node.name());
    bound(&namespace) && name.as_ref() == local
}

fn style_attribute(
    reader: &NsReader<&[u8]>,
    node: &BytesStart<'_>,
    local: &[u8],
) -> Option<String> {
    for attr in node.attributes() {
        let attr = attr.ok()?;
        let (namespace, name) = reader.resolver().resolve_attribute(attr.key);
        if bound(&namespace) && name.as_ref() == local {
            return crate::content::decode_attribute(&attr).ok();
        }
    }
    None
}

fn bound(namespace: &ResolveResult<'_>) -> bool {
    matches!(namespace, ResolveResult::Bound(value) if value.as_ref() == STYLE)
}
