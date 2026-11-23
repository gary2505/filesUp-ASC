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

#[test]
fn compare_native_fonts() {
    let bytes = std::fs::read(std::env::var("FILESUP_ODT_PROBE").unwrap()).unwrap();
    let source = source_package::SourcePackage::open(&bytes, &EngineOptions::default()).unwrap();
    let projected = odt_import::projection(&source, &EngineOptions::default()).unwrap();
    let artifact = casual_doc_io::builtin_registry().import(casual_doc_io::DetectionRequest {
        bytes: projected.as_ref().map(|p| p.bytes.as_slice()).unwrap_or(&bytes),
        selection: casual_doc_io::FormatSelection::Auto, file_name_hint: Some("probe.odt"), mime_hint: None,
    }, true).unwrap();
    let bundled = casual_doc_layout::shape::ParleyShaper::without_system_fonts();
    let system = casual_doc_layout::shape::ParleyShaper::new();
    for (label, shaper) in [("bundled", &bundled), ("system", &system)] {
        let layout = casual_doc_layout::document_layout::paginate_document(&artifact.document, shaper);
        println!("{label}: {} pages", layout.pages.len());
        if label == "bundled" {
            let directory = std::path::Path::new("../tmp/pdfs/odt-layout-reference");
            std::fs::create_dir_all(directory).unwrap();
            serde_json::to_writer(std::fs::File::create(directory.join("native-model.json")).unwrap(), &artifact.document).unwrap();
            serde_json::to_writer(std::fs::File::create(directory.join("native-layout.json")).unwrap(), &layout).unwrap();
            let mut session = OfficeEngine::default().open(bytes.clone(), "preview.odt").unwrap();
            for page in 0..layout.pages.len() {
                std::fs::write(directory.join(format!("native-{}.png", page + 1)), session.render_page(Revision(0), page, 72.0).unwrap().png).unwrap();
            }
        }
    }
}

#[test]
fn compare_layout_inputs() {
    let original = std::fs::read(std::env::var("FILESUP_ODT_PROBE").unwrap()).unwrap();
    let styles = fixtures::part(&original, "styles.xml");
    let text = std::str::from_utf8(&styles).unwrap();
    let xml = roxmltree::Document::parse(text).unwrap();
    let default_layout = xml.descendants().find(|n| n.has_tag_name(("urn:oasis:names:tc:opendocument:xmlns:style:1.0", "default-page-layout"))).unwrap();
    let mut corrected_styles = styles.clone();
    corrected_styles.drain(default_layout.range());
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
        for node in xml.descendants().filter(|n| n.has_tag_name(("urn:oasis:names:tc:opendocument:xmlns:style:1.0", "text-properties"))) {
            let Some(font) = node.attribute(("urn:oasis:names:tc:opendocument:xmlns:style:1.0", "font-name")) else {continue};
            if node.attribute(("urn:oasis:names:tc:opendocument:xmlns:xsl-fo-compatible:1.0", "font-family")).is_some() {continue}
            let family = match font { "Arial1" => "Arial", "Calibri1" | "Calibri2" => "Calibri", other => other };
            let slice = &raw[node.range()];
            let mut reader = quick_xml::Reader::from_reader(slice);
            let mut writer = quick_xml::Writer::new(Vec::new());
            let event = reader.read_event().unwrap();
            let event = match event {
                quick_xml::events::Event::Start(mut e) => {e.push_attribute(("fo:font-family", family)); quick_xml::events::Event::Start(e)},
                quick_xml::events::Event::Empty(mut e) => {e.push_attribute(("fo:font-family", family)); quick_xml::events::Event::Empty(e)},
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
