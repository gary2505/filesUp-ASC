#![cfg(feature = "opendoc-backend")]
#[path = "support/fixture-builder.rs"]
mod fixtures;
use filesup_office::*;
use std::{
    collections::BTreeMap,
    io::{Cursor, Read},
};

fn inventory(bytes: &[u8]) -> BTreeMap<String, Vec<u8>> {
    let mut zip = zip::ZipArchive::new(Cursor::new(bytes)).unwrap();
    (0..zip.len())
        .map(|i| {
            let mut entry = zip.by_index(i).unwrap();
            let name = entry.name().unwrap().into_owned();
            let mut data = Vec::new();
            entry.read_to_end(&mut data).unwrap();
            (name, data)
        })
        .collect()
}

fn document(body: &str) -> Vec<u8> {
    let xml = format!(
        r#"<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" xmlns:x="urn:filesup:opaque" xmlns:mc="http://schemas.openxmlformats.org/markup-compatibility/2006" mc:Ignorable="x"><w:body>{body}<w:sectPr/></w:body></w:document>"#
    );
    fixtures::with_part(&fixtures::docx(false), "word/document.xml", xml.as_bytes())
}

fn rich_document(body: &str) -> Vec<u8> {
    let mut parts = inventory(&document(body));
    for (name, xml) in [
        (
            "word/theme/theme1.xml",
            r#"<a:theme xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" name="Retained theme"><a:themeElements><a:fontScheme name="Retained fonts"/></a:themeElements></a:theme>"#,
        ),
        (
            "word/webSettings.xml",
            r#"<w:webSettings xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:allowPNG/></w:webSettings>"#,
        ),
        (
            "word/settings.xml",
            r#"<w:settings xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:rsids w:rsidRoot="12345678"/></w:settings>"#,
        ),
        (
            "word/charts/chart1.xml",
            r#"<c:chartSpace xmlns:c="http://schemas.openxmlformats.org/drawingml/2006/chart"><c:extLst><c:ext uri="chart-tracking"><tracking xmlns="urn:opaque"/></c:ext></c:extLst></c:chartSpace>"#,
        ),
        (
            "customXml/item1.xml",
            r#"<b:Sources xmlns:b="http://schemas.openxmlformats.org/officeDocument/2006/bibliography"><b:Source><b:Tag>Keep</b:Tag></b:Source></b:Sources>"#,
        ),
        (
            "customXml/itemProps1.xml",
            r#"<ds:datastoreItem xmlns:ds="http://schemas.openxmlformats.org/officeDocument/2006/customXml" ds:itemID="{12345678-1234-1234-1234-123456789ABC}"/>"#,
        ),
        (
            "customXml/_rels/item1.xml.rels",
            r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rIdData" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/customXmlProps" Target="itemProps1.xml"/></Relationships>"#,
        ),
        (
            "word/_rels/document.xml.rels",
            r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rIdLink" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/hyperlink" Target="https://example.invalid/never-load" TargetMode="External"/></Relationships>"#,
        ),
        (
            "docProps/custom.xml",
            r#"<Properties xmlns="http://schemas.openxmlformats.org/officeDocument/2006/custom-properties"/>"#,
        ),
    ] {
        parts.insert(name.into(), xml.as_bytes().to_vec());
    }
    fixtures::package(
        &parts
            .iter()
            .map(|(n, b)| (n.as_str(), b.as_slice()))
            .collect::<Vec<_>>(),
    )
}

fn edit(session: &mut OfficeSession, paragraph: usize, start: usize, end: usize, text: &str) {
    let id = session.read_blocks(paragraph, 1).unwrap()[0].id.clone();
    session
        .apply(EditRequest {
            expected_revision: session.info().revision,
            operation_id: format!("edit-{}", session.info().revision.0),
            command: EditCommand::ReplaceRange {
                range: TextRange {
                    start: Position {
                        paragraph: id.clone(),
                        utf8_offset: start as u32,
                    },
                    end: Position {
                        paragraph: id,
                        utf8_offset: end as u32,
                    },
                },
                text: text.into(),
            },
        })
        .unwrap();
}

fn request(session: &OfficeSession) -> SaveRequest {
    SaveRequest {
        expected_revision: session.info().revision,
        format: OfficeFormat::Docx,
        policy: SavePolicy::PreserveWhenSafe,
        destination: None,
    }
}

fn saved(session: &OfficeSession, baseline: &[u8]) -> Vec<u8> {
    let output = session.save_bytes(&request(session), None).unwrap();
    assert!(
        output
            .assessment
            .findings
            .iter()
            .all(|f| !matches!(f.kind, FindingKind::KnownLoss | FindingKind::Risk))
    );
    let before = inventory(baseline);
    let after = inventory(&output.bytes);
    assert_eq!(
        before.keys().collect::<Vec<_>>(),
        after.keys().collect::<Vec<_>>()
    );
    for (name, bytes) in &before {
        if name != "word/document.xml" {
            assert_eq!(after[name], *bytes, "unrelated part: {name}");
        }
    }
    let reopened = OfficeEngine::default()
        .open(output.bytes.clone(), "reopened.docx")
        .unwrap();
    for offset in (0..session.info().paragraph_count).step_by(200) {
        let expected = session.read_blocks(offset, 200).unwrap();
        let actual = reopened.read_blocks(offset, 200).unwrap();
        assert_eq!(
            expected.iter().map(|p| &p.text).collect::<Vec<_>>(),
            actual.iter().map(|p| &p.text).collect::<Vec<_>>()
        );
    }
    output.bytes
}

#[test]
fn text_in_formatted_runs_preserves_all_opaque_markup_and_parts() {
    let body = r#"<w:p w:rsidR="12345678"><w:pPr><w:keepNext/><x:extLst x:name="keep"/></w:pPr><w:r><w:rPr><w:b/><x:hiddenFill/><x:round/></w:rPr><w:t>Hel</w:t></w:r><w:r><w:rPr><w:i/></w:rPr><w:t>lo world</w:t></w:r><x:ext><x:cxnSpLocks/><x:effectExtent/></x:ext><mc:AlternateContent><mc:Choice Requires="x"><x:opaque/></mc:Choice><mc:Fallback/></mc:AlternateContent></w:p>"#;
    let source = rich_document(body);
    let mut session = OfficeEngine::default()
        .open(source.clone(), "rich.docx")
        .unwrap();
    edit(&mut session, 0, 1, 4, "ey");
    let bytes = saved(&session, &source);
    let original = String::from_utf8(fixtures::part(&source, "word/document.xml")).unwrap();
    let expected = original
        .replace(">Hel<", ">Hey<")
        .replace(">lo world<", ">o world<");
    assert_eq!(
        fixtures::part(&bytes, "word/document.xml"),
        expected.as_bytes()
    );
}

#[test]
fn table_text_edits_leave_table_properties_and_other_cells_unchanged() {
    let source = document(
        r#"<w:p><w:r><w:t>Outside</w:t></w:r></w:p><w:tbl><w:tblPr><w:tblW w:w="4000" w:type="dxa"/></w:tblPr><w:tblGrid><w:gridCol w:w="4000"/></w:tblGrid><w:tr><w:tc><w:tcPr/><w:p><w:r><w:t>Cell text</w:t></w:r></w:p></w:tc></w:tr></w:tbl>"#,
    );
    let mut session = OfficeEngine::default()
        .open(source.clone(), "table.docx")
        .unwrap();
    edit(&mut session, 1, 0, 4, "New");
    let bytes = saved(&session, &source);
    assert_eq!(
        String::from_utf8(fixtures::part(&bytes, "word/document.xml")).unwrap(),
        String::from_utf8(fixtures::part(&source, "word/document.xml"))
            .unwrap()
            .replace("Cell text", "New text")
    );
}

#[test]
fn drawing_resources_and_opaque_office_parts_stay_byte_identical() {
    let mut parts = inventory(&fixtures::complex("docx"));
    for (name, bytes) in inventory(&rich_document("")) {
        parts.entry(name).or_insert(bytes);
    }
    let original_xml = String::from_utf8(parts["word/document.xml"].clone()).unwrap();
    let xml = original_xml.replace("<pic:cNvPicPr/>", r#"<pic:cNvPicPr><a:picLocks noChangeAspect="1"/><a:extLst><a:ext uri="urn:regression"><x:keep xmlns:x="urn:opaque"><a:cxnSpLocks noMove="1"/><a:hiddenFill/><a:round/><wp:effectExtent l="1" t="2" r="3" b="4"/></x:keep></a:ext></a:extLst></pic:cNvPicPr>"#);
    parts.insert("word/document.xml".into(), xml.as_bytes().to_vec());
    let source = fixtures::package(
        &parts
            .iter()
            .map(|(n, b)| (n.as_str(), b.as_slice()))
            .collect::<Vec<_>>(),
    );
    let mut session = OfficeEngine::default()
        .open(source.clone(), "drawings.docx")
        .unwrap();
    edit(&mut session, 0, 0, 1, "J");
    let output = saved(&session, &source);
    assert_eq!(
        String::from_utf8(fixtures::part(&output, "word/document.xml")).unwrap(),
        xml.replacen("Hello", "Jello", 1)
    );
}

#[test]
fn validation_refuses_unrepresentable_formatting_without_committing_output() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("original.docx");
    let source = document("<w:p><w:r><w:rPr><w:b/></w:rPr><w:t>Hello</w:t></w:r></w:p>");
    std::fs::write(&path, &source).unwrap();
    let mut session = OfficeEngine::default().open_path(&path).unwrap();
    // Replacements inherit the selected run. Explicitly change the format
    // to exercise a change that a text-only patch cannot represent.
    edit(&mut session, 0, 0, 5, "New");
    let paragraph = session.read_blocks(0, 1).unwrap()[0].id.clone();
    session.apply(EditRequest {
        expected_revision: session.info().revision,
        operation_id: "remove-bold".into(),
        command: EditCommand::SetInlineFormat {
            range: TextRange {
                start: Position { paragraph: paragraph.clone(), utf8_offset: 0 },
                end: Position { paragraph, utf8_offset: 3 },
            },
            format: InlineFormat { bold: Some(false), italic: None },
        },
    }).unwrap();
    let mut req = request(&session);
    req.destination = Some(path.to_string_lossy().into());
    let assessment = session.assess_save(&req).unwrap();
    assert!(!assessment.can_save);
    assert!(
        assessment
            .findings
            .iter()
            .any(|f| f.message.contains("validation failed"))
    );
    assert!(session.save(&req, None).is_err());
    assert_eq!(std::fs::read(&path).unwrap(), source);
    assert!(session.info().modified);
}

#[test]
fn unicode_escaping_and_meaningful_spaces_are_preserved() {
    for text in ["  中 & < > 👩‍💻  ", "עברית café", "a  b", "", "🙂"] {
        let source = document("<w:p><w:r><w:t>Original</w:t></w:r></w:p>");
        let mut session = OfficeEngine::default()
            .open(source.clone(), "unicode.docx")
            .unwrap();
        edit(&mut session, 0, 0, 8, text);
        let bytes = saved(&session, &source);
        if text.starts_with(' ') || text.ends_with(' ') || text.contains("  ") {
            assert!(
                String::from_utf8(fixtures::part(&bytes, "word/document.xml"))
                    .unwrap()
                    .contains("xml:space=\"preserve\"")
            );
        }
    }
}

#[test]
fn empty_text_nodes_accept_insertion() {
    for node in ["<w:t/>", "<w:t></w:t>", "<w:t xml:space='default'/>"] {
        let source = document(&format!("<w:p><w:r>{node}</w:r></w:p>"));
        let mut session = OfficeEngine::default()
            .open(source.clone(), "empty.docx")
            .unwrap();
        edit(&mut session, 0, 0, 0, " new ");
        saved(&session, &source);
    }
}

#[test]
fn multiple_edits_and_history_keep_source_mappings_current() {
    let source = document(
        "<w:p><w:r><w:rPr><w:b/></w:rPr><w:t>Hello</w:t></w:r><w:r><w:rPr><w:i/></w:rPr><w:t> world</w:t></w:r></w:p>",
    );
    let mut session = OfficeEngine::default()
        .open(source.clone(), "sequential.docx")
        .unwrap();
    edit(&mut session, 0, 1, 2, "a");
    saved(&session, &source);
    edit(&mut session, 0, 8, 10, "XX");
    saved(&session, &source);
    for command in [EditCommand::Undo, EditCommand::Redo] {
        session
            .apply(EditRequest {
                expected_revision: session.info().revision,
                operation_id: format!("history-{}", session.info().revision.0),
                command,
            })
            .unwrap();
        saved(&session, &source);
    }
}

#[test]
fn preserving_no_op_returns_the_original_zip() {
    let source = rich_document("<w:p><w:r><w:t>Unchanged</w:t></w:r></w:p>");
    let session = OfficeEngine::default()
        .open(source.clone(), "noop.docx")
        .unwrap();
    assert_eq!(
        session.save_bytes(&request(&session), None).unwrap().bytes,
        source
    );
}

#[test]
fn unsupported_boundaries_never_regenerate_or_overwrite_the_original() {
    for body in [
        r#"<w:p><w:ins w:id="1" w:author="Test"><w:r><w:t>Hello</w:t></w:r></w:ins></w:p>"#,
        r#"<w:p><w:r><w:fldChar w:fldCharType="begin"/></w:r><w:r><w:instrText>DATE</w:instrText></w:r><w:r><w:fldChar w:fldCharType="separate"/><w:t>Hello</w:t></w:r><w:r><w:fldChar w:fldCharType="end"/></w:r></w:p>"#,
        r#"<w:p><w:sdt><w:sdtPr/><w:sdtContent><w:r><w:t>Hello</w:t></w:r></w:sdtContent></w:sdt></w:p>"#,
    ] {
        let source = document(body);
        let mut session = OfficeEngine::default()
            .open(source.clone(), "unsupported.docx")
            .unwrap();
        edit(&mut session, 0, 1, 2, "a");
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("untouched.docx");
        std::fs::write(&path, &source).unwrap();
        let mut req = request(&session);
        req.destination = Some(path.to_string_lossy().into());
        assert!(!session.assess_save(&req).unwrap().can_save);
        assert_eq!(
            session.save(&req, None).unwrap_err().code,
            ErrorCode::PreservationRisk
        );
        assert_eq!(std::fs::read(&path).unwrap(), source);
        assert!(session.info().modified);
    }
}

#[test]
fn bookmarks_and_comments_remain_opaque_and_crossing_their_boundaries_is_refused() {
    let source = document(
        r#"<w:p><w:r><w:t>Before</w:t></w:r><w:bookmarkStart w:id="7" w:name="keep"/><w:commentRangeStart w:id="8"/><w:r><w:t>Inside</w:t></w:r><w:bookmarkEnd w:id="7"/><w:commentRangeEnd w:id="8"/></w:p>"#,
    );
    let mut session = OfficeEngine::default()
        .open(source.clone(), "markers.docx")
        .unwrap();
    edit(&mut session, 0, 1, 2, "a");
    saved(&session, &source);
    edit(&mut session, 0, 4, 8, "X");
    assert!(!session.assess_save(&request(&session)).unwrap().can_save);
}

#[test]
fn repeated_text_uses_the_requested_offsets_instead_of_a_guessed_diff() {
    let source = document(
        r#"<w:p><w:r><w:t>aa</w:t></w:r><w:bookmarkStart w:id="7" w:name="keep"/><w:r><w:t>aa</w:t></w:r><w:bookmarkEnd w:id="7"/></w:p>"#,
    );
    let mut session = OfficeEngine::default()
        .open(source.clone(), "repeated.docx")
        .unwrap();
    edit(&mut session, 0, 0, 0, "a");
    let bytes = saved(&session, &source);
    assert_eq!(
        String::from_utf8(fixtures::part(&bytes, "word/document.xml")).unwrap(),
        String::from_utf8(fixtures::part(&source, "word/document.xml"))
            .unwrap()
            .replacen(">aa<", ">aaa<", 1)
    );
    for command in [EditCommand::Undo, EditCommand::Redo] {
        session
            .apply(EditRequest {
                expected_revision: session.info().revision,
                operation_id: format!("history-{}", session.info().revision.0),
                command,
            })
            .unwrap();
        saved(&session, &source);
    }
    let mut session = OfficeEngine::default()
        .open(source, "crossing.docx")
        .unwrap();
    edit(&mut session, 0, 1, 3, "a");
    assert!(!session.assess_save(&request(&session)).unwrap().can_save);
}

#[test]
fn signed_packages_allow_exact_copies_but_refuse_edited_preserving_saves() {
    let mut parts = inventory(&document("<w:p><w:r><w:t>Hello</w:t></w:r></w:p>"));
    parts.insert(
        "_xmlsignatures/sig1.xml".into(),
        br#"<Signature xmlns="http://www.w3.org/2000/09/xmldsig#"/>"#.to_vec(),
    );
    let source = fixtures::package(
        &parts
            .iter()
            .map(|(n, b)| (n.as_str(), b.as_slice()))
            .collect::<Vec<_>>(),
    );
    let mut session = OfficeEngine::default()
        .open(source.clone(), "signed.docx")
        .unwrap();
    let mut req = request(&session);
    req.policy = SavePolicy::ExactIfUnchanged;
    assert_eq!(session.save_bytes(&req, None).unwrap().bytes, source);
    edit(&mut session, 0, 1, 2, "a");
    assert!(!session.assess_save(&request(&session)).unwrap().can_save);
}

#[test]
fn active_change_tracking_requires_a_verified_revision_writer() {
    let mut parts = inventory(&document("<w:p><w:r><w:t>Hello</w:t></w:r></w:p>"));
    parts.insert("word/settings.xml".into(), br#"<w:settings xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:trackRevisions/></w:settings>"#.to_vec());
    let source = fixtures::package(
        &parts
            .iter()
            .map(|(n, b)| (n.as_str(), b.as_slice()))
            .collect::<Vec<_>>(),
    );
    let mut session = OfficeEngine::default()
        .open(source.clone(), "tracking.docx")
        .unwrap();
    edit(&mut session, 0, 1, 2, "a");
    assert!(!session.assess_save(&request(&session)).unwrap().can_save);
}

#[test]
fn enforced_word_protection_is_detected_before_accepting_an_edit() {
    let mut parts = inventory(&document("<w:p><w:r><w:t>Hello</w:t></w:r></w:p>"));
    parts.insert("word/settings.xml".into(), br#"<w:settings xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:documentProtection w:edit="readOnly" w:enforcement="1"/></w:settings>"#.to_vec());
    let source = fixtures::package(
        &parts
            .iter()
            .map(|(n, b)| (n.as_str(), b.as_slice()))
            .collect::<Vec<_>>(),
    );
    let mut session = OfficeEngine::default()
        .open(source.clone(), "protected.docx")
        .unwrap();
    assert!(!session.info().capabilities.edit_text);
    assert!(!session.read_blocks(0, 1).unwrap()[0].can_preserve_text_edit);
    let id = session.read_blocks(0, 1).unwrap()[0].id.clone();
    assert!(
        session
            .apply(EditRequest {
                expected_revision: Revision(0),
                operation_id: "protected".into(),
                command: EditCommand::InsertText {
                    at: Position {
                        paragraph: id,
                        utf8_offset: 1
                    },
                    text: "x".into()
                }
            })
            .is_err()
    );
    assert_eq!(session.info().revision, Revision(0));
    let mut req = request(&session);
    req.policy = SavePolicy::ExactIfUnchanged;
    assert_eq!(session.save_bytes(&req, None).unwrap().bytes, source);
}

#[test]
fn xml_entities_cdata_and_alternative_namespace_prefixes_are_handled_at_verified_nodes() {
    let source = document(
        r#"<w:p><w:r><w:t><![CDATA[Hé & <there>]]></w:t></w:r><z:r xmlns:z="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><z:t> tail</z:t></z:r></w:p>"#,
    );
    let mut session = OfficeEngine::default()
        .open(source.clone(), "cdata.docx")
        .unwrap();
    edit(&mut session, 0, 0, 1, "&");
    saved(&session, &source);
    let text = session.read_blocks(0, 1).unwrap()[0].text.clone();
    edit(&mut session, 0, text.len(), text.len(), "é");
    saved(&session, &source);
}

#[test]
fn repeated_atomic_saves_and_copy_preserve_the_same_package() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("original.docx");
    let source = rich_document("<w:p><w:r><w:t>Hello world</w:t></w:r></w:p>");
    std::fs::write(&path, &source).unwrap();
    let mut session = OfficeEngine::default().open_path(&path).unwrap();
    for (start, end, text) in [(1, 2, "a"), (8, 10, "XX")] {
        edit(&mut session, 0, start, end, text);
        let mut req = request(&session);
        req.destination = Some(path.to_string_lossy().into());
        session.save(&req, None).unwrap();
        assert!(!session.info().modified);
        assert_eq!(std::fs::read(&path).unwrap(), saved(&session, &source));
    }
    let copy = dir.path().join("copy.docx");
    let mut req = request(&session);
    req.destination = Some(copy.to_string_lossy().into());
    session.save(&req, None).unwrap();
    assert_eq!(std::fs::read(&copy).unwrap(), std::fs::read(&path).unwrap());
    std::fs::write(&path, b"external change").unwrap();
    req.destination = Some(path.to_string_lossy().into());
    assert_eq!(
        session.save(&req, None).unwrap_err().code,
        ErrorCode::SourceChanged
    );
    assert_eq!(std::fs::read(&path).unwrap(), b"external change");
}

#[test]
fn duplicate_zip_entries_are_rejected() {
    let mut parts = inventory(&fixtures::docx(false));
    parts.insert("duplicate/aaaa.bin".into(), b"one".to_vec());
    parts.insert("duplicate/bbbb.bin".into(), b"two".to_vec());
    let mut source = fixtures::package(
        &parts
            .iter()
            .map(|(n, b)| (n.as_str(), b.as_slice()))
            .collect::<Vec<_>>(),
    );
    let from = b"duplicate/bbbb.bin";
    for i in 0..source.len().saturating_sub(from.len()) {
        if source[i..].starts_with(from) {
            source[i..i + from.len()].copy_from_slice(b"duplicate/aaaa.bin");
        }
    }
    assert!(
        OfficeEngine::default()
            .open(source, "duplicate.docx")
            .is_err()
    );
}

#[test]
fn hyperlinks_can_be_edited_inside_but_never_absorb_surrounding_text() {
    let source = rich_document(
        r#"<w:p><w:r><w:t>Before</w:t></w:r><w:hyperlink xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" r:id="rIdLink"><w:r><w:t>Inside</w:t></w:r></w:hyperlink><w:r><w:t>After</w:t></w:r></w:p>"#,
    );
    let mut session = OfficeEngine::default()
        .open(source.clone(), "hyperlink.docx")
        .unwrap();
    edit(&mut session, 0, 8, 9, "X");
    saved(&session, &source);
    edit(&mut session, 0, 4, 9, "X");
    assert!(!session.assess_save(&request(&session)).unwrap().can_save);
}

#[test]
#[ignore = "manual performance measurement; no timing assertion"]
fn benchmark_large_package_save() {
    let body: String = (0..2000)
        .map(|i| {
            format!("<w:p><w:r><w:t>Paragraph {i:04} with ordinary text café 中</w:t></w:r></w:p>")
        })
        .collect();
    let source = rich_document(&body);
    let mut session = OfficeEngine::default()
        .open(source.clone(), "large.docx")
        .unwrap();
    edit(&mut session, 1000, 10, 10, "changed ");
    for policy in [SavePolicy::PreserveWhenSafe, SavePolicy::Semantic] {
        let mut req = request(&session);
        req.policy = policy;
        let started = std::time::Instant::now();
        let assessment = session.assess_save(&req).unwrap();
        let output = session
            .save_bytes(
                &req,
                Some(&SaveAuthorization {
                    assessment_id: assessment.assessment_id,
                    accept_known_losses: policy == SavePolicy::Semantic,
                }),
            )
            .unwrap();
        let elapsed = started.elapsed();
        let before = inventory(&source);
        let after = inventory(&output.bytes);
        let changed = before
            .keys()
            .chain(after.keys())
            .collect::<std::collections::BTreeSet<_>>()
            .into_iter()
            .filter(|name| before.get(*name) != after.get(*name))
            .count();
        eprintln!(
            "{policy:?}: assess+save={}ms input={}B output={}B changed-parts={changed}",
            elapsed.as_millis(),
            source.len(),
            output.bytes.len()
        );
    }
}

#[test]
#[ignore = "manual Word compatibility artifacts; optional external corpus path"]
fn create_word_compatibility_artifacts() {
    let source = std::env::var_os("FILESUP_OFFICE_COMPAT_INPUT")
        .map(|p| std::fs::read(p).unwrap())
        .unwrap_or_else(|| fixtures::complex("docx"));
    let dir = std::env::var_os("FILESUP_OFFICE_COMPAT_DIR")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| {
            std::env::temp_dir().join(format!("filesup-docx-compat-{}", std::process::id()))
        });
    std::fs::create_dir_all(&dir).unwrap();
    let baseline = dir.join("baseline.docx");
    let edited = dir.join("edited.docx");
    for path in [&baseline, &edited] {
        use std::io::Write;
        std::fs::OpenOptions::new()
            .create_new(true)
            .write(true)
            .open(path)
            .unwrap()
            .write_all(&source)
            .unwrap();
    }
    let mut session = OfficeEngine::default().open_path(&edited).unwrap();
    let p = session
        .read_blocks(0, 200)
        .unwrap()
        .into_iter()
        .enumerate()
        .find(|(_, p)| p.can_preserve_text_edit && !p.text.is_empty())
        .unwrap();
    // Replace an interior letter so markers at paragraph ends stay untouched.
    let length = p.1.text.chars().next().unwrap().len_utf8();
    edit(&mut session, p.0, 0, length, "Edited ");
    let mut req = request(&session);
    req.destination = Some(edited.to_string_lossy().into());
    session.save(&req, None).unwrap();
    assert_eq!(std::fs::read(&edited).unwrap(), saved(&session, &source));
    req.destination = Some(dir.join("copy.docx").to_string_lossy().into());
    session.save(&req, None).unwrap();
    assert_eq!(
        std::fs::read(dir.join("copy.docx")).unwrap(),
        std::fs::read(&edited).unwrap()
    );
    eprintln!("Word compatibility artifacts: {}", dir.display());
}
