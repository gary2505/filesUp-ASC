//! Select the first master page's named layout before reading page geometry.
use quick_xml::{NsReader, events::{BytesStart, Event}, name::ResolveResult};

const STYLE: &[u8] = b"urn:oasis:names:tc:opendocument:xmlns:style:1.0";

pub(super) fn active_layout(bytes: &[u8]) -> Option<&[u8]> {
    let selected = first_master_layout(bytes);
    layout_element(bytes, b"page-layout", selected.as_deref())
}

pub(super) fn default_layout(bytes: &[u8]) -> Option<&[u8]> {
    layout_element(bytes, b"default-page-layout", None)
}

fn layout_element<'a>(bytes: &'a [u8], kind: &[u8], selected: Option<&str>) -> Option<&'a [u8]> {
    let mut reader = NsReader::from_reader(bytes);
    let mut depth = 0usize;
    let mut selected_start = None;
    loop {
        let offset = reader.buffer_position() as usize;
        match reader.read_event().ok()? {
            Event::Start(node) => {
                depth = depth.checked_add(1)?;
                if named(&reader, &node, kind)
                    && selected.is_none_or(|name| style_attribute(&reader, &node, b"name").as_deref() == Some(name)) {
                    selected_start = Some((offset, depth));
                }
            }
            Event::End(_) => {
                if let Some((start, selected_depth)) = selected_start
                    && depth == selected_depth {
                    return bytes.get(start..reader.buffer_position() as usize);
                }
                depth = depth.checked_sub(1)?;
            }
            Event::Eof => return None,
            _ => {},
        }
    }
}

fn first_master_layout(bytes: &[u8]) -> Option<String> {
    let mut reader = NsReader::from_reader(bytes);
    loop {
        match reader.read_event().ok()? {
            Event::Start(node) | Event::Empty(node) if named(&reader, &node, b"master-page") => {
                return style_attribute(&reader, &node, b"page-layout-name");
            }
            Event::Eof => return None,
            _ => {},
        }
    }
}

fn named(reader: &NsReader<&[u8]>, node: &BytesStart<'_>, local: &[u8]) -> bool {
    let (namespace, name) = reader.resolver().resolve_element(node.name());
    bound(&namespace) && name.as_ref() == local
}

fn style_attribute(reader: &NsReader<&[u8]>, node: &BytesStart<'_>, local: &[u8]) -> Option<String> {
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
