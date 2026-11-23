use crate::*;
use std::collections::{BTreeMap, BTreeSet};
use std::io::{Cursor, Read, Write};

pub(super) struct SourcePackage {
    bytes: Vec<u8>,
    pub parts: BTreeMap<String, Vec<u8>>,
    pub main_part: String,
    pub signed: bool,
    pub protected: bool,
    pub tracking: bool,
    pub xml_text_bytes: usize,
}

impl SourcePackage {
    pub fn validate_replacement(
        &self,
        bytes: &[u8],
        xml: &[u8],
        options: &EngineOptions,
    ) -> OfficeResult<()> {
        let checked = Self::open(bytes, options)?;
        if checked.main_part != self.main_part
            || checked.parts.len() != self.parts.len()
            || self.parts.iter().any(|(name, original)| {
                checked.parts.get(name).map(Vec::as_slice)
                    != Some(if name == &self.main_part {
                        xml
                    } else {
                        original.as_slice()
                    })
            })
        {
            return Err(OfficeError::invalid(
                "Preservation validation failed: package inventory or unrelated part bytes changed",
            ));
        }
        Ok(())
    }

    pub fn open(bytes: &[u8], options: &EngineOptions) -> OfficeResult<Self> {
        let mut archive = zip::ZipArchive::new(Cursor::new(bytes)).map_err(invalid)?;
        if archive.len() > options.max_entries {
            return Err(OfficeError::limit("Too many ZIP entries"));
        }
        let mut parts = BTreeMap::new();
        let mut names = BTreeSet::new();
        let mut total = 0u64;
        let mut xml_text_bytes = 0usize;
        let mut protected = false;
        let mut tracking = false;
        let mut signature_reference = false;
        #[cfg(feature = "page-rendering")]
        let mut image_pixels = 0u64;
        for index in 0..archive.len() {
            let mut file = archive.by_index(index).map_err(invalid)?;
            let name = file.name().map_err(invalid)?.into_owned();
            if name.is_empty()
                || name.len() > 1024
                || name.starts_with('/')
                || name.contains(['\\', ':', '\0'])
                || name.split('/').any(|p| p == ".." || p == ".")
                || !names.insert(name.clone())
            {
                return Err(OfficeError::invalid("Unsafe or duplicate ZIP part name"));
            }
            let lower = name.to_ascii_lowercase();
            if file.encrypted()
                || lower.contains("vbaproject")
                || lower.starts_with("basic/")
                || lower.starts_with("scripts/")
            {
                return Err(OfficeError::invalid(
                    "Encrypted documents and macro packages are not supported",
                ));
            }
            if file.size() > options.max_part_bytes
                || file.size() > file.compressed_size().max(1).saturating_mul(500)
            {
                return Err(OfficeError::limit(
                    "ZIP part exceeds the size/expansion limit",
                ));
            }
            let mut part = Vec::new();
            (&mut file)
                .take(options.max_part_bytes + 1)
                .read_to_end(&mut part)
                .map_err(invalid)?;
            total = total
                .checked_add(part.len() as u64)
                .ok_or_else(|| OfficeError::limit("ZIP size overflow"))?;
            if part.len() as u64 > options.max_part_bytes || total > options.max_expanded_bytes {
                return Err(OfficeError::limit(
                    "ZIP expansion exceeds the configured budget",
                ));
            }
            #[cfg(feature = "page-rendering")]
            if image::guess_format(&part).is_ok() {
                let (width, height) = image::ImageReader::new(Cursor::new(&part))
                    .with_guessed_format()
                    .map_err(invalid)?
                    .into_dimensions()
                    .map_err(invalid)?;
                let pixels = u64::from(width).saturating_mul(u64::from(height));
                image_pixels = image_pixels.saturating_add(pixels);
                if pixels > 8_000_000 || image_pixels > 32_000_000 {
                    return Err(OfficeError::limit(
                        "Embedded images exceed the decoded pixel budget",
                    ));
                }
            }
            #[cfg(feature = "page-rendering")]
            if part.starts_with(&[0x1f, 0x8b]) {
                return Err(OfficeError::invalid(
                    "Nested gzip/SVGZ resources are not supported",
                ));
            }
            let xml_content = looks_like_svg(&part);
            if lower.ends_with(".xml")
                || lower.ends_with(".rels")
                || lower.ends_with(".svg")
                || xml_content
            {
                let xml = parse_xml(&part, options)?;
                const WORD: &str = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";
                protected |= xml.root_element().has_tag_name((WORD, "settings"))
                    && xml.descendants().any(|n| {
                        n.has_tag_name((WORD, "writeProtection"))
                            || (n.has_tag_name((WORD, "documentProtection"))
                                && n.attribute((WORD, "enforcement"))
                                    .is_some_and(|v| ["true", "1", "on"].contains(&v)))
                    });
                tracking |= xml.root_element().has_tag_name((WORD, "settings"))
                    && xml.descendants().any(|n| {
                        n.has_tag_name((WORD, "trackRevisions"))
                            && !n
                                .attribute((WORD, "val"))
                                .is_some_and(|v| ["false", "0", "off"].contains(&v))
                    });
                signature_reference |= xml.descendants().any(|n| {
                    n.attributes().any(|a| {
                        ["Type", "ContentType"].contains(&a.name())
                            && a.value().contains("digital-signature")
                    })
                });
                xml_text_bytes = xml_text_bytes.saturating_add(
                    xml.descendants()
                        .filter_map(|n| {
                            if n.is_text() {
                                n.text().map(str::len)
                            } else {
                                None
                            }
                        })
                        .sum::<usize>(),
                );
                if xml.root_element().tag_name().name() == "svg" {
                    if xml.descendants().any(|n| {
                        n.attributes().any(|attribute| {
                            (attribute.name() == "href"
                                && (!attribute.value().starts_with('#')
                                    || ["image", "feImage"].contains(&n.tag_name().name())))
                                || unsafe_css_url(attribute.value())
                        }) || (n.has_tag_name(("http://www.w3.org/2000/svg", "style"))
                            && unsafe_css_url(n.text().unwrap_or_default()))
                    }) {
                        return Err(OfficeError::invalid(
                            "SVG external/embedded resource loading is disabled",
                        ));
                    }
                    #[cfg(feature = "page-rendering")]
                    {
                        let mut svg_options = usvg::Options::default();
                        svg_options.image_href_resolver = usvg::ImageHrefResolver {
                            resolve_data: Box::new(|_, _, _| None),
                            resolve_string: Box::new(|_, _| None),
                        };
                        let tree = usvg::Tree::from_data(&part, &svg_options).map_err(invalid)?;
                        let pixels =
                            f64::from(tree.size().width()) * f64::from(tree.size().height());
                        if !pixels.is_finite() || pixels > 8_000_000.0 {
                            return Err(OfficeError::limit("SVG pixel budget exceeded"));
                        }
                        image_pixels = image_pixels.saturating_add(pixels.ceil() as u64);
                        if image_pixels > 32_000_000 {
                            return Err(OfficeError::limit("Total image pixel budget exceeded"));
                        }
                    }
                }
                if xml.descendants().any(|n| {
                    n.is_element()
                        && (n.tag_name().name() == "encryption-data"
                            || n.attributes().any(|a| a.value().contains("macroEnabled")))
                }) {
                    return Err(OfficeError::invalid(
                        "Encrypted or macro-enabled Office package",
                    ));
                }
            }
            parts.insert(name, part);
        }
        let main_part = if parts.contains_key("mimetype") {
            let first = archive.by_index(0).map_err(invalid)?;
            if first.name().map_err(invalid)?.as_ref() != "mimetype"
                || first.compression() != zip::CompressionMethod::Stored
                || parts["mimetype"] != b"application/vnd.oasis.opendocument.text"
            {
                return Err(OfficeError::invalid(
                    "ODT requires its stored mimetype as the first ZIP part",
                ));
            }
            "content.xml".to_string()
        } else {
            let rels = parts
                .get("_rels/.rels")
                .ok_or_else(|| OfficeError::invalid("Missing Office root relationships"))?;
            let rels = parse_xml(rels, options)?;
            rels.descendants()
                .find(|n| {
                    n.attribute("Type")
                        .is_some_and(|v| v.ends_with("/officeDocument"))
                })
                .and_then(|n| n.attribute("Target"))
                .map(|s| s.trim_start_matches('/').to_string())
                .ok_or_else(|| OfficeError::invalid("Missing Office document relationship"))?
        };
        if !parts.contains_key(&main_part) {
            return Err(OfficeError::invalid("Main document part is missing"));
        }
        parse_xml(&parts[&main_part], options)?;
        let signed = signature_reference
            || parts.keys().any(|name| {
                name.starts_with("_xmlsignatures/") || name.contains("documentsignatures")
            });
        Ok(Self {
            bytes: bytes.to_vec(),
            parts,
            main_part,
            signed,
            protected,
            tracking,
            xml_text_bytes,
        })
    }

    /// Raw-copy every unrelated compressed entry, changing only the admitted XML.
    pub fn replace_main(&self, xml: &[u8]) -> OfficeResult<Vec<u8>> {
        if xml == self.parts[&self.main_part] {
            return Ok(self.bytes.clone());
        }
        self.replace_parts(&[(&self.main_part, xml)])
    }

    pub(super) fn replace_parts(&self, replacements: &[(&str, &[u8])]) -> OfficeResult<Vec<u8>> {
        let mut source = zip::ZipArchive::new(Cursor::new(&self.bytes)).map_err(invalid)?;
        let mut output = zip::ZipWriter::new(Cursor::new(Vec::new()));
        for i in 0..source.len() {
            let file = source.by_index(i).map_err(invalid)?;
            let name = file.name().map_err(invalid)?.into_owned();
            if let Some((_, bytes)) = replacements.iter().find(|(part, _)| *part == name) {
                let mut options =
                    zip::write::SimpleFileOptions::default().compression_method(file.compression());
                if let Some(time) = file.last_modified() {
                    options = options.last_modified_time(time);
                }
                output.start_file(&name, options).map_err(invalid)?;
                output.write_all(bytes)?;
            } else {
                output.raw_copy_file(file).map_err(invalid)?;
            }
        }
        Ok(output.finish().map_err(invalid)?.into_inner())
    }
}

pub(super) fn parse_xml<'a>(
    bytes: &'a [u8],
    options: &EngineOptions,
) -> OfficeResult<roxmltree::Document<'a>> {
    let text = std::str::from_utf8(bytes).map_err(invalid)?;
    roxmltree::Document::parse_with_options(
        text,
        roxmltree::ParsingOptions {
            allow_dtd: false,
            nodes_limit: options.max_xml_nodes,
            ..Default::default()
        },
    )
    .map_err(invalid)
}

pub(super) fn invalid(error: impl std::fmt::Display) -> OfficeError {
    OfficeError::invalid(error.to_string())
}

fn unsafe_css_url(value: &str) -> bool {
    let lower = value.to_ascii_lowercase();
    lower.contains("@import")
        || lower
            .split("url(")
            .skip(1)
            .any(|tail| !tail.trim_start().starts_with('#'))
}

fn looks_like_svg(bytes: &[u8]) -> bool {
    let mut reader = quick_xml::Reader::from_reader(bytes);
    loop {
        match reader.read_event() {
            Ok(quick_xml::events::Event::Start(node) | quick_xml::events::Event::Empty(node)) => {
                return node.local_name().as_ref() == b"svg";
            }
            Ok(quick_xml::events::Event::Eof) | Err(_) => return false,
            _ => {}
        }
    }
}
