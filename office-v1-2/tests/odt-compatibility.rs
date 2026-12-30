#![cfg(feature = "opendoc-backend")]
#[path = "support/fixture-builder.rs"]
mod fixtures;
use filesup_office::*;

// Alternate prefixes, Unicode, entity references and CDATA are all legal in
// data-style literals; none of them should be confused with malformed XML.
const DATA_STYLES: &str = r#"<n:date-style xmlns:n="urn:oasis:names:tc:opendocument:xmlns:datastyle:1.0" xmlns:style="urn:oasis:names:tc:opendocument:xmlns:style:1.0" style:name="Date"><n:day/><n:text>/</n:text><n:month/><n:text><![CDATA[/年 & ]]></n:text><n:year/></n:date-style><n:currency-style xmlns:n="urn:oasis:names:tc:opendocument:xmlns:datastyle:1.0" xmlns:style="urn:oasis:names:tc:opendocument:xmlns:style:1.0" style:name="Currency"><n:currency-symbol>€</n:currency-symbol><n:number><n:embedded-text n:position="1">A&amp;B</n:embedded-text></n:number></n:currency-style>"#;

fn with_styles(part: &str, data_styles: &str) -> Vec<u8> {
    let base = fixtures::odt(false);
    if part == "content.xml" {
        let content = String::from_utf8(fixtures::part(&base, part))
            .unwrap()
            .replace(
                "<office:body>",
                &format!(
                    "<office:automatic-styles>{data_styles}</office:automatic-styles><office:body>"
                ),
            );
        return fixtures::with_part(&base, part, content.as_bytes());
    }
    let styles = format!(
        r#"<office:document-styles xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" office:version="1.3"><office:styles>{data_styles}</office:styles></office:document-styles>"#
    );
    let manifest = String::from_utf8(fixtures::part(&base, "META-INF/manifest.xml")).unwrap()
        .replace("</manifest:manifest>", r#"<manifest:file-entry manifest:full-path="styles.xml" manifest:media-type="text/xml"/></manifest:manifest>"#);
    fixtures::package(&[
        ("mimetype", b"application/vnd.oasis.opendocument.text"),
        ("META-INF/manifest.xml", manifest.as_bytes()),
        ("content.xml", &fixtures::part(&base, "content.xml")),
        ("styles.xml", styles.as_bytes()),
        ("custom/opaque.bin", b"filesup-preservation-sentinel"),
    ])
}

fn assert_preserving_edit(source: Vec<u8>, part: &str, finding: &str) {
    let mut session = OfficeEngine::default()
        .open(source.clone(), "date-styles.odt")
        .unwrap();
    assert_eq!(session.info().format, OfficeFormat::Odt);
    assert_eq!(session.read_blocks(0, 1).unwrap()[0].text, "Hello café 👩‍💻");
    assert!(
        session
            .info()
            .findings
            .iter()
            .any(|entry| entry.code.ends_with(finding)),
        "Unmodeled style details must still be reported"
    );
    let mut request = SaveRequest {
        expected_revision: session.info().revision,
        format: OfficeFormat::Odt,
        policy: SavePolicy::ExactIfUnchanged,
        destination: None,
    };
    assert_eq!(session.save_bytes(&request, None).unwrap().bytes, source);
    let paragraph = session.read_blocks(0, 1).unwrap().remove(0);
    session
        .apply(EditRequest {
            expected_revision: session.info().revision,
            operation_id: "edit-odt".into(),
            command: EditCommand::InsertText {
                at: Position {
                    paragraph: paragraph.id,
                    utf8_offset: paragraph.text.len() as u32,
                },
                text: " edited".into(),
            },
        })
        .unwrap();
    request.expected_revision = session.info().revision;
    request.policy = SavePolicy::PreserveWhenSafe;
    let saved = session.save_bytes(&request, None).unwrap();
    for untouched in ["META-INF/manifest.xml", "custom/opaque.bin", "styles.xml"] {
        if part != "styles.xml" && untouched == "styles.xml" {
            continue;
        }
        assert_eq!(
            fixtures::part(&saved.bytes, untouched),
            fixtures::part(&source, untouched)
        );
    }
    assert_eq!(
        String::from_utf8(fixtures::part(&saved.bytes, "content.xml"))
            .unwrap()
            .replace(" edited", ""),
        String::from_utf8(fixtures::part(&source, "content.xml")).unwrap(),
    );
    let reopened = OfficeEngine::default()
        .open(saved.bytes, "date-styles.odt")
        .unwrap();
    let current = saved.assessment.current_findings.as_ref().unwrap();
    assert_eq!(current.len(), reopened.info().findings.len());
    assert!(current.iter().any(|entry| entry.code.ends_with(finding)));
    assert_eq!(
        reopened.read_blocks(0, 1).unwrap()[0].text,
        format!("{} edited", paragraph.text)
    );
}

#[test]
fn number_style_literal_text_imports_and_survives_a_preserving_edit() {
    for part in ["styles.xml", "content.xml"] {
        assert_preserving_edit(with_styles(part, DATA_STYLES), part, ".date-style");
    }
}

#[test]
fn malformed_xml_and_text_outside_data_style_literals_still_fail() {
    for styles in [
        DATA_STYLES.replace("</n:text>", "</n:wrong>"),
        format!("unexpected text{DATA_STYLES}"),
        DATA_STYLES.replace(
            "urn:oasis:names:tc:opendocument:xmlns:datastyle:1.0",
            "urn:filesup:regression",
        ),
        LIST_STYLES.replace(
            "t:bullet-char=\"\"/>",
            "t:bullet-char=\"\">unexpected text</t:list-level-style-bullet>",
        ),
    ] {
        assert_eq!(
            OfficeEngine::default()
                .open(with_styles("styles.xml", &styles), "invalid.odt")
                .err()
                .unwrap()
                .code,
            ErrorCode::InvalidDocument
        );
    }
}

#[cfg(feature = "page-rendering")]
#[test]
fn number_styles_do_not_block_the_native_odt_preview() {
    let mut session = OfficeEngine::default()
        .open(with_styles("styles.xml", DATA_STYLES), "preview.odt")
        .unwrap();
    let page = session.render_page(Revision(0), 0, 96.0).unwrap();
    assert!(page.png.starts_with(b"\x89PNG\r\n\x1a\n"));
}

const LIST_STYLES: &str = r#"<t:list-style xmlns:t="urn:oasis:names:tc:opendocument:xmlns:text:1.0" xmlns:s="urn:oasis:names:tc:opendocument:xmlns:style:1.0" s:name="List"><t:list-level-style-number t:level="1" s:num-format="A" t:start-value="35"/><t:list-level-style-bullet t:level="2" t:bullet-char="•"/><t:list-level-style-bullet t:level="3" t:bullet-char=""/></t:list-style>"#;

fn with_nested_list(source: &[u8], third_level: bool) -> Vec<u8> {
    let nested = if third_level {
        "<text:list><text:list-item><text:p>Third item</text:p></text:list-item></text:list>"
    } else {
        ""
    };
    let content = String::from_utf8(fixtures::part(source, "content.xml")).unwrap().replace(
        "</office:text>",
        &format!("<text:list text:style-name=\"List\"><text:list-item><text:p>First item</text:p><text:list><text:list-item><text:p>Nested item</text:p>{nested}</text:list-item></text:list></text:list-item></text:list></office:text>"),
    );
    fixtures::with_part(source, "content.xml", content.as_bytes())
}

#[test]
fn unused_empty_bullet_placeholders_do_not_block_nested_lists() {
    for part in ["styles.xml", "content.xml"] {
        let source = with_nested_list(&with_styles(part, LIST_STYLES), false);
        let session = OfficeEngine::default()
            .open(source.clone(), "lists.odt")
            .unwrap();
        let paragraphs = session.read_blocks(0, 20).unwrap();
        assert!(paragraphs.iter().any(|p| p.text == "First item"));
        assert!(paragraphs.iter().any(|p| p.text == "Nested item"));
        assert!(session.info().findings.iter().any(|finding| finding.code
            == "odf.list-style.unused-empty-bullet"
            && finding.part.as_deref() == Some(part)));
        assert_eq!(
            session
                .save_bytes(
                    &SaveRequest {
                        expected_revision: Revision(0),
                        format: OfficeFormat::Odt,
                        policy: SavePolicy::ExactIfUnchanged,
                        destination: None,
                    },
                    None
                )
                .unwrap()
                .bytes,
            source
        );
    }
}

#[test]
fn unused_empty_bullet_definitions_survive_a_preserving_edit() {
    for part in ["styles.xml", "content.xml"] {
        assert_preserving_edit(with_styles(part, LIST_STYLES), part, "unused-empty-bullet");
    }
}

#[test]
fn referenced_empty_bullet_levels_still_fail_instead_of_losing_list_markers() {
    let source = with_nested_list(&with_styles("styles.xml", LIST_STYLES), true);
    assert_eq!(
        OfficeEngine::default()
            .open(source, "referenced.odt")
            .err()
            .unwrap()
            .code,
        ErrorCode::InvalidDocument
    );
}

#[cfg(feature = "page-rendering")]
#[test]
fn odt_page_boundary_before_deposit_table() {
    let style = r#"<style:style xmlns:style="urn:oasis:names:tc:opendocument:xmlns:style:1.0" xmlns:fo="urn:oasis:names:tc:opendocument:xmlns:xsl-fo-compatible:1.0" style:name="End" style:family="paragraph"><style:paragraph-properties fo:break-after="page"/></style:style>"#;
    let base = with_styles("content.xml", style);
    for (attribute, marker) in [
        (r#" text:style-name="End""#, ""),
        ("", "<text:soft-page-break/>"),
    ] {
        let content = String::from_utf8(fixtures::part(&base, "content.xml"))
            .unwrap()
            .replace("<text:p>Hello", &format!("<text:p{attribute}>Hello"))
            .replace("Keep me", &format!("{marker}Deposits"))
            .replace("</office:text>", r#"<table:table xmlns:table="urn:oasis:names:tc:opendocument:xmlns:table:1.0" table:name="Deposits"><table:table-column/><table:table-row><table:table-cell><text:p>Security deposit</text:p></table:table-cell></table:table-row></table:table></office:text>"#);
        let source = fixtures::with_part(&base, "content.xml", content.as_bytes());
        let mut session = OfficeEngine::default().open(source, "lease.odt").unwrap();
        assert_eq!(session.layout(Revision(0)).unwrap().len(), 2);
        session.render_page(Revision(0), 1, 96.0).unwrap();
    }
}

#[test]
fn odt_physical_alignment_and_numeric_font_weights() {
    let source = fixtures::odt(false);
    let xml = String::from_utf8(fixtures::part(&source, "content.xml")).unwrap()
        .replace("<office:body>", r#"<office:automatic-styles xmlns:style="urn:oasis:names:tc:opendocument:xmlns:style:1.0" xmlns:fo="urn:oasis:names:tc:opendocument:xmlns:xsl-fo-compatible:1.0">
        <style:style style:name="R" style:family="paragraph" style:parent-style-name="L"><style:paragraph-properties fo:text-align="right"/></style:style>
        <style:style style:name="L" style:family="paragraph"><style:paragraph-properties style:writing-mode="lr-tb" fo:text-align="left"/></style:style>
        <style:style style:name="Bold" style:family="text"><style:text-properties fo:font-weight="700"/></style:style>
        <style:style style:name="Normal" style:family="text"><style:text-properties fo:font-weight="400"/></style:style>
        </office:automatic-styles><office:body>"#)
        .replace("<text:p>Hello café 👩‍💻</text:p>", r#"<text:p text:style-name="R"><text:span text:style-name="Bold">Hello</text:span><text:span text:style-name="Normal"> world</text:span></text:p>"#)
        .replace("<text:p>Keep me", r#"<text:p text:style-name="L">Keep me"#);
    let bytes = fixtures::with_part(&source, "content.xml", xml.as_bytes());
    let session = OfficeEngine::default().open(bytes, "alignment.odt").unwrap();
    let blocks = session.read_blocks(0, 2).unwrap();
    assert_eq!(blocks[0].runs[0].format.bold, Some(true));
    assert_eq!(blocks[0].runs[1].format.bold, Some(false));
    assert!(!session.info().findings.iter().any(|f| matches!(f.code.as_str(),
        "odf.attribute.fo.text-align" | "odf.attribute.fo.font-weight")));
    let rtl = xml.replace("lr-tb", "rl-tb");
    let bytes = fixtures::with_part(&source, "content.xml", rtl.as_bytes());
    let session = OfficeEngine::default().open(bytes, "rtl.odt").unwrap();
    assert!(session.info().findings.iter().any(|f| f.code == "odf.attribute.fo.text-align"));
}

#[test]
fn odt_custom_tabs_inherit_positions_alignment_and_leaders() {
    use casual_doc_model::v1::{BlockNode, TabAlignment, TabLeader};
    let source = fixtures::odt(false);
    let xml = String::from_utf8(fixtures::part(&source, "content.xml")).unwrap()
        .replace("<office:body>", r#"<office:automatic-styles xmlns:style="urn:oasis:names:tc:opendocument:xmlns:style:1.0">
        <style:style style:name="Parent" style:family="paragraph">
          <style:paragraph-properties><style:tab-stops>
            <style:tab-stop style:position="0.5in"/>
            <style:tab-stop style:position="3.25in" style:type="center"/>
            <style:tab-stop style:position="6.5in" style:type="right" style:leader-style="dotted"/>
          </style:tab-stops></style:paragraph-properties>
        </style:style>
        <style:style style:name="Child" style:family="paragraph" style:parent-style-name="Parent"/>
        <style:style style:name="Clear" style:family="paragraph" style:parent-style-name="Parent"><style:paragraph-properties><style:tab-stops/></style:paragraph-properties></style:style>
        </office:automatic-styles><office:body>"#)
        .replace("<text:p>Keep me", r#"<text:p text:style-name="Clear">Keep me"#)
        .replace("<text:p>Hello", r#"<text:p text:style-name="Child">A<text:tab/>Hello"#);
    let bytes = fixtures::with_part(&source, "content.xml", xml.as_bytes());
    let artifact = casual_doc_io::builtin_registry().import(casual_doc_io::DetectionRequest {
        bytes: &bytes, selection: casual_doc_io::FormatSelection::Auto,
        file_name_hint: Some("tabs.odt"), mime_hint: None,
    }, true).unwrap();
    let BlockNode::Paragraph(p) = &artifact.document.body()[0] else { panic!("paragraph") };
    let BlockNode::Paragraph(second) = &artifact.document.body()[1] else { panic!("paragraph") };
    assert!(second.properties.tabs.is_empty());
    let tabs = &p.properties.tabs;
    assert_eq!(tabs.len(), 3);
    assert_eq!((tabs[0].position_twips, tabs[0].alignment), (720, TabAlignment::Start));
    assert_eq!((tabs[1].position_twips, tabs[1].alignment), (4680, TabAlignment::Center));
    assert_eq!((tabs[2].position_twips, tabs[2].alignment), (9360, TabAlignment::End));
    assert_eq!(tabs[2].leader, Some(TabLeader::Dot));
}

#[test]
fn odt_imports_script_properties_and_paragraph_controls() {
    use casual_doc_model::v1::{BlockNode, InlineNode};
    let source = fixtures::odt(false);
    let xml = String::from_utf8(fixtures::part(&source, "content.xml")).unwrap()
        .replace("<office:body>", r#"<office:automatic-styles xmlns:style="urn:oasis:names:tc:opendocument:xmlns:style:1.0" xmlns:fo="urn:oasis:names:tc:opendocument:xmlns:xsl-fo-compatible:1.0">
        <style:style style:name="P" style:family="paragraph">
          <style:paragraph-properties fo:widows="2" fo:orphans="2" style:contextual-spacing="false"/>
        </style:style>
        <style:style style:name="T" style:family="text">
          <style:text-properties fo:country="US" fo:language="en" style:language-asian="ja" style:country-asian="JP"
            style:language-complex="ar" style:country-complex="SA" style:font-weight-complex="bold"
            style:font-size-complex="11pt" style:font-style-complex="italic" style:text-scale="74%"
            style:font-family-complex="'Lucida Sans'" style:font-name-asian="MS Gothic"/>
        </style:style>
        </office:automatic-styles><office:body>"#)
        .replace("<text:p>Hello", r#"<text:p text:style-name="P"><text:span text:style-name="T">Hello</text:span>"#);
    let bytes = fixtures::with_part(&source, "content.xml", xml.as_bytes());
    let artifact = casual_doc_io::builtin_registry().import(casual_doc_io::DetectionRequest {
        bytes: &bytes, selection: casual_doc_io::FormatSelection::Auto,
        file_name_hint: Some("script.odt"), mime_hint: None,
    }, true).unwrap();
    let BlockNode::Paragraph(p) = &artifact.document.body()[0] else { panic!("paragraph") };
    assert_eq!(p.properties.widow_control, Some(true));
    assert_eq!(p.properties.contextual_spacing, Some(false));
    let InlineNode::Run(run) = &p.inlines[0] else { panic!("text") };
    let props = &run.properties;
    let language = props.language.as_ref().unwrap();
    assert_eq!(language.value.as_deref(), Some("en-US"));
    assert_eq!(language.east_asia.as_deref(), Some("ja-JP"));
    assert_eq!(language.bidi.as_deref(), Some("ar-SA"));
    assert_eq!(props.character_scale_percent, Some(74));
    assert_eq!(props.size_complex_half_points, Some(22));
    assert_eq!(props.bold_complex, Some(true));
    assert_eq!(props.italic_complex, Some(true));
    assert!(props.font_ref_cs.is_some() && props.font_ref_east_asia.is_some());
    let unsupported = xml.replace("widows=\"2\"", "widows=\"4\"").replace("74%", "invalid");
    let bytes = fixtures::with_part(&source, "content.xml", unsupported.as_bytes());
    let session = OfficeEngine::default().open(bytes, "unsupported.odt").unwrap();
    for code in ["odf.attribute.fo.widows", "odf.attribute.style.text-scale"] {
        assert!(session.info().findings.iter().any(|f| f.code == code));
    }
}

const NOTES: &[u8] = include_bytes!("support/field-notes.odt");

fn notes_model(bytes: &[u8]) -> casual_doc_model::v1::Document {
    casual_doc_io::builtin_registry().import(casual_doc_io::DetectionRequest {
        bytes, selection: casual_doc_io::FormatSelection::Auto,
        file_name_hint: None, mime_hint: None,
    }, true).unwrap().document
}

#[test]
fn mixed_odt_resolves_marker_fonts_spacing_and_geometry() {
    use casual_doc_model::v1::{BlockNode, FontRef, PageOrientation};
    let doc = notes_model(NOTES);
    let defs = doc.definitions();
    let page = &defs.sections[0];
    assert_eq!(page.page_size.width_twips, 15840);
    assert_eq!(page.page_size.height_twips, 12240);
    assert_eq!(page.orientation, Some(PageOrientation::Landscape));
    assert_eq!(page.page_margins.start_twips, 720);
    assert_eq!((page.columns.count, page.columns.space_twips), (2, Some(240)));
    let BlockNode::Paragraph(title) = &doc.body()[0] else { panic!("title") };
    let spacing = title.properties.spacing.as_ref().unwrap();
    assert_eq!((spacing.before_twips, spacing.after_twips), (Some(60), Some(120)));
    assert!(doc.body().iter().any(|b| matches!(b, BlockNode::Table(_))));
    assert_eq!(defs.media.len(), 1);
    assert!(defs.abstract_numbering.iter().flat_map(|(_, n)| &n.levels).any(|l|
        matches!(l.run_properties.as_ref().and_then(|p| p.font_ref.as_ref()), Some(FontRef::Named(font)) if font.name == "Segoe UI Symbol")));
    let mut session = OfficeEngine::default().open(NOTES.to_vec(), "mixed.odt").unwrap();
    for f in &session.info().findings {
        assert!(!matches!(f.code.as_str(), "odf.attribute.office.value-type" | "odf.attribute.fo.margin" |
            "odf.attribute.fo.column-count" | "odf.attribute.fo.column-gap" | "odf.element.style.columns" | "odf.style.unresolved-parent"), "{}", f.code);
    }
    #[cfg(feature = "page-rendering")]
    assert!(session.render_page(Revision(0), 0, 96.0).unwrap().png.starts_with(b"\x89PNG"));
}

#[test]
fn foreign_geometry_cannot_override_odf_and_is_reported_once() {
    let xml = String::from_utf8(fixtures::part(NOTES, "styles.xml")).unwrap()
        .replace("<office:document-styles ", r#"<office:document-styles xmlns:x="urn:extension" "#)
        .replace("f:margin=", r#"x:page-width="1in" x:extra="1" f:margin="#)
        .replace("<s:columns ", r#"<s:columns x:extra="2" x:column-count="9" "#);
    let bytes = fixtures::with_part(NOTES, "styles.xml", xml.as_bytes());
    let doc = notes_model(&bytes);
    let page = &doc.definitions().sections[0];
    assert_eq!((page.page_size.width_twips, page.columns.count), (15840, 2));
    let info = OfficeEngine::default().open(bytes, "extensions.odt").unwrap().info();
    assert_eq!(info.findings.iter().filter(|f| f.code == "odf.attribute.foreign.extra").count(), 1);
    assert!(!info.findings.iter().any(|f| f.code.starts_with("odf.attribute.fo.")));
}

#[test]
fn invalid_references_and_graphic_extensions_remain_visible() {
    let xml = String::from_utf8(fixtures::part(NOTES, "content.xml")).unwrap()
        .replace(r#"s:parent-style-name="Base""#, r#"s:parent-style-name="Missing""#)
        .replace("<office:automatic-styles>", r#"<office:automatic-styles>
            <s:style s:name="Graphic" s:family="graphic"><s:graphic-properties xmlns:x="urn:extension" x:effect="glow"/></s:style>"#)
        .replace("<d:frame ", r#"<d:frame d:style-name="Graphic" "#);
    let bytes = fixtures::with_part(NOTES, "content.xml", xml.as_bytes());
    let styles = String::from_utf8(fixtures::part(&bytes, "styles.xml")).unwrap()
        .replace(r#"s:page-layout-name="Wide""#, r#"s:page-layout-name="Missing""#)
        .replace("</office:styles>", r#"<s:default-page-layout><s:page-layout-properties f:page-width="7in" f:page-height="10in"/></s:default-page-layout></office:styles>"#);
    let bytes = fixtures::with_part(&bytes, "styles.xml", styles.as_bytes());
    let doc = notes_model(&bytes);
    assert_eq!(doc.definitions().sections[0].page_size.width_twips, 10080);
    assert_eq!(doc.definitions().media.len(), 1);
    let info = OfficeEngine::default().open(bytes, "fallback.odt").unwrap().info();
    for code in ["odf.style.unresolved-parent", "odf.master-page.unresolved-layout", "odf.attribute.foreign.effect"] {
        assert_eq!(info.findings.iter().filter(|f| f.code == code).count(), 1, "{code}");
    }
}

#[test]
fn font_aliases_are_local_to_the_declaring_part() {
    use casual_doc_model::v1::FontRef;
    let styles = String::from_utf8(fixtures::part(NOTES, "styles.xml")).unwrap()
        .replace("<office:styles>", r#"<office:font-face-decls><s:font-face s:name="Marks" svg:font-family="Cambria"/></office:font-face-decls><office:styles>"#)
        .replace("</s:style>", r#"<s:text-properties s:font-name="Marks"/></s:style>"#);
    let bytes = fixtures::with_part(NOTES, "styles.xml", styles.as_bytes());
    let doc = notes_model(&bytes);
    let defs = doc.definitions();
    let (_, base) = defs.styles.iter().find(|(_, s)| s.name.as_deref() == Some("Base")).unwrap();
    assert!(matches!(&base.run.as_ref().unwrap().font_ref, Some(FontRef::Named(font)) if font.name == "Cambria"));
    assert!(defs.abstract_numbering.iter().flat_map(|(_, n)| &n.levels).any(|l|
        matches!(l.run_properties.as_ref().and_then(|p| p.font_ref.as_ref()), Some(FontRef::Named(font)) if font.name == "Segoe UI Symbol")));
}

#[cfg(feature = "page-rendering")]
#[test]
fn animated_odt_page_keeps_frame_delays_and_composited_colors() {
    use image::{AnimationDecoder, Delay, Frame, Rgba, RgbaImage};
    let mut gif = Vec::new();
    let mut encoder = image::codecs::gif::GifEncoder::new(&mut gif);
    for (color, delay) in [([255, 0, 0, 255], 120), ([0, 0, 255, 255], 240)] {
        let pixels = RgbaImage::from_pixel(16, 16, Rgba(color));
        encoder.encode_frame(Frame::from_parts(pixels, 0, 0, Delay::from_numer_denom_ms(delay, 1))).unwrap();
    }
    drop(encoder);
    let bytes = gif_document(&gif);
    let mut session = OfficeEngine::default().open(bytes, "animated.odt").unwrap();
    let page = session.render_page(Revision(0), 0, 72.).unwrap();
    assert_eq!(&page.png[37..41], b"acTL");
    let frames = image::codecs::png::PngDecoder::new(std::io::Cursor::new(page.png)).unwrap()
        .apng().unwrap().into_frames().collect_frames().unwrap();
    assert_eq!(frames.len(), 2);
    for (frame, color, ms) in [(&frames[0], [255,0,0,255], 120), (&frames[1], [0,0,255,255], 240)] {
        assert_eq!(frame.delay(), Delay::from_numer_denom_ms(ms, 1));
        assert!(frame.buffer().pixels().any(|pixel| pixel.0 == color));
    }
}

#[cfg(feature = "page-rendering")]
fn gif_document(gif: &[u8]) -> Vec<u8> {
    let base = fixtures::odt(false);
    let manifest = String::from_utf8(fixtures::part(&base, "META-INF/manifest.xml")).unwrap()
        .replace("custom/opaque.bin", "Pictures/test.gif").replace("application/octet-stream", "image/gif");
    let content = String::from_utf8(fixtures::part(&base, "content.xml")).unwrap().replace("Keep me",
        r#"<draw:frame xmlns:draw="urn:oasis:names:tc:opendocument:xmlns:drawing:1.0" xmlns:svg="urn:oasis:names:tc:opendocument:xmlns:svg-compatible:1.0" xmlns:xlink="http://www.w3.org/1999/xlink" text:anchor-type="as-char" svg:width="1in" svg:height="1in"><draw:image xlink:href="Pictures/test.gif" xlink:type="simple"/></draw:frame>"#);
    fixtures::package(&[
        ("mimetype", b"application/vnd.oasis.opendocument.text"),
        ("META-INF/manifest.xml", manifest.as_bytes()),
        ("content.xml", content.as_bytes()),
        ("Pictures/test.gif", gif),
    ])
}

#[cfg(feature = "page-rendering")]
#[test]
fn writer_snapshot_preserves_original_and_uses_first_mask_only() {
    let engine = OfficeEngine::new(EngineOptions {
        odt_writer_pdf_preview: true,
        ..Default::default()
    }).unwrap();
    for (count, transparent, visible) in [(1, None, true), (2, None, false), (2, Some(1), true)] {
        let mut data = Vec::new();
        {
            let mut encoder = gif::Encoder::new(&mut data, 4, 4, &[255,0,0,0,0,255]).unwrap();
            for index in 0..count {
                encoder.write_frame(&gif::Frame {
                    width: 4, height: 4,
                    transparent: if index == 0 { transparent } else { Some(0) },
                    buffer: vec![index; 16].into(),
                    ..Default::default()
                }).unwrap();
            }
        }
        let source = gif_document(&data);
        let mut doc = engine.open(source.clone(), "picture.odt").unwrap();
        let page = doc.render_page(Revision(0), 0, 72.).unwrap();
        let pixels = image::load_from_memory(&page.png).unwrap().into_rgba8();
        assert_eq!(pixels.pixels().any(|p| p.0 == [255,0,0,255]), visible);
        assert!(!pixels.pixels().any(|p| p.0 == [0,0,255,255]));
        assert_eq!(doc.render_page(Revision(0), 0, 72.).unwrap().png, page.png);
        let request = SaveRequest {
            expected_revision: Revision(0), format: OfficeFormat::Odt,
            policy: SavePolicy::ExactIfUnchanged, destination: None,
        };
        assert_eq!(doc.save_bytes(&request, None).unwrap().bytes, source);
    }
}

#[cfg(feature = "page-rendering")]
#[test]
fn writer_long_table_repeats_the_shaded_heading_on_the_continuation_page() {
    let source = include_bytes!("../fixtures/corpus/libreoffice-sample.odt");
    let mut session = OfficeEngine::default().open(source.to_vec(), "sample.odt").unwrap();
    assert_eq!(session.layout(Revision(0)).unwrap().len(), 14);
    let page = session.render_page(Revision(0), 12, 72.).unwrap();
    let pixels = image::load_from_memory(&page.png).unwrap().into_rgb8();
    // Writer's header band starts at the 54pt top margin and spans the table.
    let shaded = |y| (72..540).filter(|x| pixels.get_pixel(*x, y).0 == [232, 238, 245]).count();
    assert!(shaded(57) > 400);
    assert!(shaded(80) < 20, "the first data row must not repeat the header");
}

#[test]
fn writer_sequence_defaults_require_no_use_and_known_attributes() {
    for (extra, field, expected) in [
        ("", "", false),
        (r#" x:unknown="1""#, "", true),
        ("", r#"<text:sequence-ref text:ref-name="Fig1">1</text:sequence-ref>"#, true),
    ] {
        let base = fixtures::odt(false);
        let xml = String::from_utf8(fixtures::part(&base, "content.xml")).unwrap()
            .replace("<office:text>", &format!(r#"<office:text text:use-soft-page-breaks="true"><text:sequence-decls><text:sequence-decl text:name="Figure" text:display-outline-level="0"{extra}/></text:sequence-decls><text:p>{field}</text:p>"#));
        let source = fixtures::with_part(&base, "content.xml", xml.as_bytes());
        let session = OfficeEngine::default().open(source, "fields.odt").unwrap();
        assert_eq!(session.info().findings.iter().any(|f| f.code.ends_with("text.sequence-decls")), expected);
    }
}
