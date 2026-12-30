use filesup_office::*;
#[path = "../src/office-error.rs"]
mod diagnostic_errors;
pub use diagnostic_errors::{ErrorCode, OfficeError, OfficeResult};
#[path = "../src/backends/opendoc/source-package.rs"]
mod source_package;
#[path = "../src/backends/opendoc/odt-import.rs"]
mod odt_import;
#[path = "support/fixture-builder.rs"]
mod fixtures;
#[path = "support/render-domains.rs"]
mod domains;

fn probe() -> Vec<u8> {
    std::env::var_os("FILESUP_ODT_PROBE").map_or_else(
        || include_bytes!("support/field-notes.odt").to_vec(),
        |path| std::fs::read(path).unwrap(),
    )
}

#[test]
fn compare_native_fonts() {
    let bytes = probe();
    #[derive(serde::Deserialize)]
    struct CachedPage {
        points: [f64; 2],
        reference: (u32, u32),
        native: (u32, u32),
        producer: Option<String>,
    }
    let cache = std::env::var("FILESUP_ODT_CACHE_ID").ok().map(|id| {
        let mut records: std::collections::BTreeMap<String, Vec<CachedPage>> =
            serde_json::from_str(include_str!("support/odt-page-cache.json")).unwrap();
        records.remove(&id).expect("unknown ODT cache ID")
    });
    let direct = cache.as_ref().map_or_else(
        || std::env::var("FILESUP_ODT_REFERENCE_FORMAT").as_deref() == Ok("writer_png_Export"),
        |pages| pages.iter().all(|p| p.producer.as_deref() == Some("writer_png_Export")),
    );
    let options = EngineOptions {
        odt_writer_pdf_preview: !direct, odt_writer_png_preview: direct, ..Default::default()
    };
    let source = source_package::SourcePackage::open(&bytes, &options).unwrap();
    let projected = odt_import::projection(&source, &options).unwrap();
    let artifact = casual_doc_io::builtin_registry().import(casual_doc_io::DetectionRequest {
        bytes: projected.as_ref().map(|p| p.bytes.as_slice()).unwrap_or(&bytes),
        selection: casual_doc_io::FormatSelection::Auto, file_name_hint: Some("probe.odt"), mime_hint: None,
    }, true).unwrap();
    let bundled = casual_doc_layout::shape::ParleyShaper::without_system_fonts();
    let system = casual_doc_layout::shape::ParleyShaper::new();
    for (label, shaper) in [("bundled", &bundled), ("system", &system)] {
        let layout = casual_doc_layout::document_layout::paginate_document(&artifact.document, shaper);
        println!("{label}: {} pages", layout.pages.len());
        assert!(!layout.pages.is_empty());
        if label == "bundled" && std::env::var_os("FILESUP_ODT_PROBE").is_some() {
            let directory = std::path::Path::new("../tmp/pdfs/odt-layout-reference");
            std::fs::create_dir_all(directory).unwrap();
            serde_json::to_writer(std::fs::File::create(directory.join("native-model.json")).unwrap(), &artifact.document).unwrap();
            serde_json::to_writer(std::fs::File::create(directory.join("native-layout.json")).unwrap(), &layout).unwrap();
            let mut session = OfficeEngine::new(options.clone()).unwrap().open(bytes.clone(), "preview.odt").unwrap();
            let pages = session.layout(Revision(0)).unwrap();
            println!("Office preview: {} pages", pages.len());
            for f in session.info().findings {
                println!("finding {}", f.code);
            }
            // Explicit reference IDs keep unrelated files with the same name independent.
            if let Some(expected) = &cache {
                assert_eq!(pages.len(), expected.len(), "cached pagination");
                assert!(std::env::var_os("FILESUP_ODT_REFERENCE").is_some());
            }
            for (page, info) in pages.iter().enumerate() {
                let png = session.render_page(Revision(0), page, 72.0).unwrap().png;
                std::fs::write(directory.join(format!("native-{}.png", page + 1)), &png).unwrap();
                if let Some(root) = std::env::var_os("FILESUP_ODT_REFERENCE") {
                    let path = std::path::Path::new(&root).join(format!("lo-{}.png", page + 1));
                    let reference = image::open(&path).unwrap().to_rgba8();
                    let native = image::load_from_memory(&png).unwrap().to_rgba8();
                    if let Some(records) = &cache {
                        let expected = &records[page];
                        assert_eq!([info.width_points, info.height_points], expected.points, "page box");
                        assert_eq!(reference.dimensions(), expected.reference, "cached raster");
                        assert_eq!(native.dimensions(), expected.native, "native raster at 72 dpi");
                    }
                    // Compare like-sized exports without resampling either image.
                    // Preserve the 72 dpi render for geometry checks and raw counts.
                    // A single extra boundary pixel is rounding, not a scale change.
                    let at_72 = content_difference(&reference, &native);
                    let mut dpi = 72.;
                    let mut native = native;
                    if at_72.is_none() && let Some(scale) = reference_dpi(
                        [info.width_points, info.height_points], reference.dimensions(),
                    ) {
                        dpi = scale;
                        let bytes = session.render_page(Revision(0), page, scale).unwrap().png;
                        native = image::load_from_memory(&bytes).unwrap().to_rgba8();
                        assert_eq!(native.dimensions(), reference.dimensions());
                        std::fs::write(directory.join(format!("native-72-{}.png", page + 1)), &png).unwrap();
                        std::fs::write(directory.join(format!("native-{}.png", page + 1)), bytes).unwrap();
                    }
                    let comparison = at_72.or_else(|| content_difference(&reference, &native));
                    let counts = domains::compare(&reference, &native, directory, page + 1);
                    println!("Page {} domain differences {counts}", page + 1);
                    let facts = serde_json::json!({
                        "domains": counts,
                        "page": page + 1, "native_dpi": dpi,
                        "points": [info.width_points, info.height_points],
                        "reference_px": reference.dimensions(), "native_px": native.dimensions(),
                        "overlap_difference": comparison.map(|(count, _)| count),
                    });
                    std::fs::write(directory.join(format!("geometry-{}.json", page + 1)),
                        facts.to_string()).unwrap();
                    match comparison.filter(|_| reference.dimensions() == native.dimensions()) {
                        Some((count, peak)) => println!(
                            "Page {}: {count} of {} pixels differ, peak channel error {peak}",
                            page + 1, native.pixels().len()
                        ),
                        None => println!("Page {}: size mismatch {:?} vs {:?}",
                            page + 1, reference.dimensions(), native.dimensions()),
                    }
                }
            }
        }
    }
}

#[test]
fn compare_layout_inputs() {
    let original = probe();
    let styles = fixtures::part(&original, "styles.xml");
    let text = std::str::from_utf8(&styles).unwrap();
    let xml = roxmltree::Document::parse(text).unwrap();
    let default_layout = xml.descendants().find(|n| n.has_tag_name(("urn:oasis:names:tc:opendocument:xmlns:style:1.0", "default-page-layout")));
    let mut corrected_styles = styles.clone();
    if let Some(layout) = default_layout { corrected_styles.drain(layout.range()); }
    let geometry = fixtures::with_part(&original, "styles.xml", &corrected_styles);
    for (label, bytes) in [("original", original.clone()), ("active-geometry", geometry.clone())] {
        let mut session = OfficeEngine::default().open(bytes, "probe.odt").unwrap();
        let pages = session.layout(Revision(0)).unwrap();
        println!("{label}: {} pages; first page {} x {} points", pages.len(), pages[0].width_points, pages[0].height_points);
    }
    let mut fonts = geometry;
    for name in ["styles.xml", "content.xml"] {
        let raw = fixtures::part(&fonts, name);
        let text = std::str::from_utf8(&raw).unwrap();
        let xml = roxmltree::Document::parse(text).unwrap();
        let mut patches = Vec::new();
        let prefix = xml.root_element().lookup_prefix("urn:oasis:names:tc:opendocument:xmlns:xsl-fo-compatible:1.0").unwrap_or("fo");
        let key = format!("{prefix}:font-family");
        for node in xml.descendants().filter(|n| n.has_tag_name(("urn:oasis:names:tc:opendocument:xmlns:style:1.0", "text-properties"))) {
            let Some(font) = node.attribute(("urn:oasis:names:tc:opendocument:xmlns:style:1.0", "font-name")) else {continue};
            if node.attribute(("urn:oasis:names:tc:opendocument:xmlns:xsl-fo-compatible:1.0", "font-family")).is_some() {continue}
            let family = match font { "Arial1" => "Arial", "Calibri1" | "Calibri2" => "Calibri", other => other };
            let slice = &raw[node.range()];
            let mut reader = quick_xml::Reader::from_reader(slice);
            let mut writer = quick_xml::Writer::new(Vec::new());
            let event = reader.read_event().unwrap();
            let event = match event {
                quick_xml::events::Event::Start(mut e) => {e.push_attribute((key.as_str(), family)); quick_xml::events::Event::Start(e)},
                quick_xml::events::Event::Empty(mut e) => {e.push_attribute((key.as_str(), family)); quick_xml::events::Event::Empty(e)},
                _ => unreachable!(),
            };
            writer.write_event(event).unwrap();
            let mut replacement = writer.into_inner();
            replacement.extend_from_slice(&slice[reader.buffer_position() as usize..]);
            patches.push((node.range(), replacement));
        }
        let mut bytes = raw.clone();
        for (range, replacement) in patches.into_iter().rev() { bytes.splice(range, replacement); }
        fonts = fixtures::with_part(&fonts, name, &bytes);
    }
    let mut session = OfficeEngine::default().open(fonts, "fonts.odt").unwrap();
    let pages = session.layout(Revision(0)).unwrap();
    println!("active-geometry-and-fonts: {} pages", pages.len());
}

// A single partial edge can be compared without moving the content.
// Larger mismatches need a separate, explicitly scaled comparison.
fn content_difference(a: &image::RgbaImage, b: &image::RgbaImage) -> Option<(usize, u8)> {
    if a.dimensions() == b.dimensions() {
        return pixel_difference(a, b);
    }
    if a.width().abs_diff(b.width()) > 1 || a.height().abs_diff(b.height()) > 1 {
        return None;
    }
    let crop = |img: &image::RgbaImage| image::imageops::crop_imm(
        img, 0, 0, a.width().min(b.width()), a.height().min(b.height()),
    ).to_image();
    pixel_difference(&crop(a), &crop(b))
}

#[test]
fn partial_edges_do_not_move_content() {
    let a = image::RgbaImage::new(3, 4);
    let mut b = image::RgbaImage::new(3, 5);
    b[(2, 4)][0] = 255;
    assert_eq!(content_difference(&a, &b), Some((0, 0)));
    b[(1, 3)][0] = 42;
    assert_eq!(content_difference(&a, &b), Some((1, 42)));
    assert_eq!(content_difference(&a, &image::RgbaImage::new(3, 6)), None);
}

// Compare decoded pages at their original resolution, counting each
// changed pixel once even when several channels differ.
fn pixel_difference(a: &image::RgbaImage, b: &image::RgbaImage) -> Option<(usize, u8)> {
    if a.dimensions() != b.dimensions() {
        return None;
    }
    let mut count = 0;
    let mut peak = 0;
    for (left, right) in a.pixels().zip(b.pixels()) {
        if left != right {
            count += 1;
            for (x, y) in left.0.into_iter().zip(right.0) {
                peak = peak.max(x.abs_diff(y));
            }
        }
    }
    Some((count, peak))
}

#[test]
fn exact_comparison_detects_single_channel_and_size_changes() {
    let a = image::RgbaImage::new(2, 1);
    let mut b = a.clone();
    assert_eq!(pixel_difference(&a, &b), Some((0, 0)));
    b[(0, 0)][3] = 1;
    assert_eq!(pixel_difference(&a, &b), Some((1, 1)));
    b[(1, 0)] = image::Rgba([3, 4, 5, 6]);
    assert_eq!(pixel_difference(&a, &b), Some((2, 6)));
    assert_eq!(pixel_difference(&a, &image::RgbaImage::new(1, 2)), None);
}

// Invert ceil(points * dpi / 72) on both axes. Only accept a common
// interval, so a different paper size or aspect ratio stays visible.
fn reference_dpi([width, height]: [f64; 2], (w, h): (u32, u32)) -> Option<f32> {
    if ![width, height].iter().all(|v| v.is_finite() && *v > 0.) {
        return None;
    }
    let (x, y) = (72. / width, 72. / height);
    let (w, h) = (f64::from(w), f64::from(h));
    let low = ((w - 1.) * x).max((h - 1.) * y);
    let high = (w * x).min(h * y);
    let dpi = ((low + high) * 0.5) as f32;
    (low >= 36. && high <= 144. && low < f64::from(dpi) && f64::from(dpi) <= high)
        .then_some(dpi)
}

#[test]
fn reference_scale_requires_both_axes_to_agree() {
    let page = [600., 800.];
    let dpi = reference_dpi(page, (900, 1200)).unwrap();
    assert_eq!(page.map(|pt| (pt * f64::from(dpi) / 72.).ceil() as u32), [900, 1200]);
    assert_eq!(reference_dpi(page, (900, 1210)), None);
    assert_eq!(reference_dpi(page, (1200, 900)), None);
    assert_eq!(reference_dpi(page, (3000, 4000)), None);
}

#[test]
fn tab_only_paragraph_preserves_the_blank_line() {
    let bytes = fixtures::odt(false);
    let content = String::from_utf8(fixtures::part(&bytes, "content.xml")).unwrap();
    let first_ink = |mark: &str| {
        let start = content.find("<text:p>").unwrap() + "<text:p>".len();
        let end = content.find("</text:p>").unwrap();
        let mut xml = content.clone();
        xml.replace_range(start..end, mark);
        let file = fixtures::with_part(&bytes, "content.xml", xml.as_bytes());
        let mut session = OfficeEngine::default().open(file, "blank.odt").unwrap();
        session.layout(Revision(0)).unwrap();
        let page = session.render_page(Revision(0), 0, 72.).unwrap();
        let image = image::load_from_memory(&page.png).unwrap().to_luma8();
        image.rows().position(|mut row| row.any(|p| p[0] < 128)).unwrap()
    };
    assert_eq!(first_ink("<text:tab/>"), first_ink(""));
}
