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
