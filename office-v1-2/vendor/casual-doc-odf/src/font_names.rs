//! Resolve ODF font-face aliases before the existing style inheritance pass.
use super::{FontName, FontRef, NamespaceKind, OdfError, StyleCatalog, is_name, resolved_name};
use casual_doc_model::v1::{FontDescriptor, FontFamilyKind, FontPitch};
use quick_xml::{NsReader, events::Event};
use std::collections::BTreeMap;

pub(super) fn resolve(
    catalog: &mut StyleCatalog,
    body: &mut StyleCatalog,
    content: &[u8],
    styles: Option<&[u8]>,
) -> Result<(), OdfError> {
    // Both parts have already passed the bounded style-document parser.
    let mut faces = BTreeMap::new();
    let mut common = BTreeMap::new();
    for (bytes, aliases) in styles
        .map(|s| (s, &mut common))
        .into_iter()
        .chain(std::iter::once((content, &mut faces)))
    {
        let mut reader = NsReader::from_reader(bytes);
        loop {
            match reader
                .read_event()
                .map_err(|_| OdfError::MalformedContent)?
            {
                Event::Eof => break,
                Event::Start(node) | Event::Empty(node)
                    if is_name(
                        &resolved_name(&reader, &node),
                        NamespaceKind::Style,
                        b"font-face",
                    ) =>
                {
                    let mut name = None;
                    let mut family = None;
                    let mut kind = None;
                    let mut pitch = None;
                    for attr in node.attributes() {
                        let attr = attr.map_err(|_| OdfError::MalformedContent)?;
                        let (namespace, local) = reader.resolver().resolve_attribute(attr.key);
                        let value = super::decode_attribute(&attr)?;
                        match (super::namespace_kind(&namespace), local.as_ref()) {
                            (NamespaceKind::Style, b"name") => name = Some(value),
                            (NamespaceKind::Svg, b"font-family") => family = first_family(&value),
                            (NamespaceKind::Style, b"font-family-generic") => {
                                kind = family_kind(&value)
                            }
                            (NamespaceKind::Style, b"font-pitch") => pitch = font_pitch(&value),
                            _ => {}
                        }
                    }
                    if let (Some(name), Some(family)) = (name, family) {
                        let descriptor = descriptor(&mut catalog.fonts, &family);
                        descriptor.family = kind.or(descriptor.family);
                        descriptor.pitch = pitch.or(descriptor.pitch);
                        aliases.insert(name, family);
                    }
                }
                _ => {}
            }
        }
    }
    resolve_catalog(catalog, &common, &faces);
    resolve_catalog(body, &faces, &common);
    Ok(())
}

fn resolve_catalog(
    catalog: &mut StyleCatalog,
    local: &BTreeMap<String, String>,
    fallback: &BTreeMap<String, String>,
) {
    let resolve_run = |run: &mut super::RunProperties, aliases: [&Option<String>; 3]| {
        for (target, alias) in [
            &mut run.font_ref,
            &mut run.font_ref_cs,
            &mut run.font_ref_east_asia,
        ]
        .into_iter()
        .zip(aliases)
        {
            if target.is_none()
                && let Some(alias) = alias
            {
                *target = Some(FontRef::Named(FontName {
                    name: local
                        .get(alias)
                        .or_else(|| fallback.get(alias))
                        .unwrap_or(alias)
                        .clone(),
                }));
            }
        }
    };
    for style in catalog
        .automatic
        .values_mut()
        .chain(catalog.defaults.values_mut())
    {
        resolve_run(
            &mut style.run_properties,
            [
                &style.font_face_name,
                &style.complex_face,
                &style.asian_face,
            ],
        );
    }
    for level in catalog
        .lists
        .values_mut()
        .flat_map(|levels| levels.values_mut())
    {
        if let Some(run) = &mut level.run {
            resolve_run(run, level.faces.each_ref());
        }
    }
}

pub(super) fn family_kind(value: &str) -> Option<FontFamilyKind> {
    match value {
        "roman" => Some(FontFamilyKind::Roman),
        "swiss" => Some(FontFamilyKind::Swiss),
        "modern" => Some(FontFamilyKind::Modern),
        "script" => Some(FontFamilyKind::Script),
        "decorative" => Some(FontFamilyKind::Decorative),
        "system" => Some(FontFamilyKind::Auto),
        _ => None,
    }
}

pub(super) fn font_pitch(value: &str) -> Option<FontPitch> {
    match value {
        "fixed" => Some(FontPitch::Fixed),
        "variable" => Some(FontPitch::Variable),
        _ => None,
    }
}

pub(super) fn first_family(value: &str) -> Option<String> {
    let value = value.trim();
    let family = if let Some(quote @ ('\'' | '"')) = value.chars().next() {
        value.get(1..)?.split(quote).next()?
    } else {
        value.split(',').next()?.trim()
    };
    (!family.is_empty() && family.len() <= 255).then(|| family.to_string())
}
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub(super) struct Hints {
    kind: Option<FontFamilyKind>,
    pitch: Option<FontPitch>,
}

pub(super) fn hint(hints: &mut [Hints; 3], key: &[u8], value: &str) -> bool {
    let (key, slot) = if let Some(k) = key.strip_suffix(b"-asian") {
        (k, 2)
    } else if let Some(k) = key.strip_suffix(b"-complex") {
        (k, 1)
    } else {
        (key, 0)
    };
    match key {
        b"font-family-generic" => family_kind(value)
            .map(|v| hints[slot].kind = Some(v))
            .is_some(),
        b"font-pitch" => font_pitch(value)
            .map(|v| hints[slot].pitch = Some(v))
            .is_some(),
        _ => false,
    }
}

pub(super) fn apply_hints(catalog: &mut StyleCatalog, reporter: &mut super::Reporter) {
    // A face has one descriptor across scripts. Resolve conflicting script hints
    // to automatic fallback, independent of the order styles were encountered.
    let mut inferred = BTreeMap::<&str, Hints>::new();
    for style in catalog.automatic.values().chain(catalog.defaults.values()) {
        let run = &style.run_properties;
        for ((hint, face), suffix) in style
            .font_hints
            .iter()
            .zip([&run.font_ref, &run.font_ref_cs, &run.font_ref_east_asia])
            .zip(["", "-complex", "-asian"])
        {
            if *hint == Hints::default() {
                continue;
            }
            if let Some(FontRef::Named(name)) = face {
                let d = inferred.entry(&name.name).or_default();
                if let Some(kind) = hint.kind {
                    d.kind = Some(if d.kind.is_some_and(|current| current != kind) {
                        FontFamilyKind::Auto
                    } else {
                        kind
                    });
                }
                d.pitch = d.pitch.or(hint.pitch);
            } else {
                for (key, present) in [
                    ("font-family-generic", hint.kind.is_some()),
                    ("font-pitch", hint.pitch.is_some()),
                ] {
                    if present {
                        reporter.report(
                            format!("odf.attribute.style.{key}{suffix}"),
                            super::ModelOutcome::Degraded,
                        );
                    }
                }
            }
        }
    }
    for (name, hint) in inferred {
        let d = descriptor(&mut catalog.fonts, name);
        d.family = d.family.or(hint.kind);
        d.pitch = d.pitch.or(hint.pitch);
    }
}

fn descriptor<'a>(
    fonts: &'a mut BTreeMap<String, FontDescriptor>,
    family: &str,
) -> &'a mut FontDescriptor {
    fonts
        .entry(family.to_owned())
        .or_insert_with(|| FontDescriptor {
            name: family.to_owned(),
            alt_name: None,
            panose1: None,
            charset: None,
            family: None,
            pitch: None,
            sig: Default::default(),
            not_true_type: false,
            embedded: Default::default(),
        })
}
