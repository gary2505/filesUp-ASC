#![cfg(feature = "opendoc-backend")]
#[path = "support/fixture-builder.rs"]
mod fixtures;
use filesup_office::*;

fn edit(session: &mut OfficeSession, suffix: &str) {
    let p = session.read_blocks(0, 1).unwrap().remove(0);
    session
        .apply(EditRequest {
            expected_revision: session.info().revision,
            operation_id: format!("edit-{}", session.info().revision.0),
            command: EditCommand::InsertText {
                at: Position {
                    paragraph: p.id,
                    utf8_offset: p.text.len() as u32,
                },
                text: suffix.into(),
            },
        })
        .unwrap();
}
fn request(session: &OfficeSession, format: OfficeFormat, policy: SavePolicy) -> SaveRequest {
    SaveRequest {
        expected_revision: session.info().revision,
        format,
        policy,
        destination: None,
    }
}


fn replace_odt_word(session: &mut OfficeSession, word: &str, replacement: &str) {
    let p = session.read_blocks(0, 1).unwrap().remove(0);
    let offset = p.text.find(word).unwrap();
    session.apply(EditRequest {
        expected_revision: session.info().revision,
        operation_id: "replace-word".into(),
        command: EditCommand::EditSelection {
            selection: Selection {
                anchor: Position { paragraph: p.id.clone(), utf8_offset: offset as u32 },
                focus: Position { paragraph: p.id, utf8_offset: (offset + word.len()) as u32 },
            },
            text: replacement.into(),
            kind: EditKind::Typing,
        },
    }).unwrap();
}

#[test]
fn odt_overwrite_preserves_opaque_markup_and_whitespace() {
    let source = fixtures::odt(false);
    let xml = String::from_utf8(fixtures::part(&source, "content.xml")).unwrap()
        .replace("Hello café 👩‍💻", r#"Lease<text:tab/><text:span text:style-name="T1">old</text:span><text:s text:c="2"/>term<text:line-break/>End<x:opaque x:flag="1"/>"#);
    let bytes = fixtures::with_part(&source, "content.xml", xml.as_bytes());
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("lease.odt");
    std::fs::write(&path, &bytes).unwrap();
    let mut session = OfficeEngine::default().open_path(&path).unwrap();
    replace_odt_word(&mut session, "old", "new");
    let mut save = request(&session, OfficeFormat::Odt, SavePolicy::PreserveWhenSafe);
    save.destination = Some(path.to_string_lossy().into_owned());
    session.save(&save, None).unwrap();
    let saved = std::fs::read(path).unwrap();
    assert_eq!(fixtures::part(&saved, "content.xml"), xml.replace("old", "new").as_bytes());
    assert_eq!(fixtures::part(&saved, "custom/opaque.bin"), fixtures::part(&bytes, "custom/opaque.bin"));
}

#[test]
fn odt_refusal_identifies_paragraph_and_protected_boundary() {
    let source = fixtures::odt(false);
    let xml = String::from_utf8(fixtures::part(&source, "content.xml")).unwrap()
        .replace("Hello café 👩‍💻", r#"old<x:opaque/>word"#);
    let bytes = fixtures::with_part(&source, "content.xml", xml.as_bytes());
    let mut session = OfficeEngine::default().open(bytes, "odt").unwrap();
    replace_odt_word(&mut session, "oldword", "new");
    let assessment = session.assess_save(&request(&session, OfficeFormat::Odt, SavePolicy::PreserveWhenSafe)).unwrap();
    assert!(!assessment.can_save);
    let message = &assessment.findings[0].message;
    assert!(message.contains("Paragraph 1:") && message.contains("mapping") && message.ends_with("new"), "{message}");
}

#[test]
fn odt_section_preserves_styled_paragraph_replacement() {
    let source = fixtures::odt(false);
    let xml = String::from_utf8(fixtures::part(&source, "content.xml")).unwrap()
        .replace("<office:body>", r#"<office:automatic-styles xmlns:style="urn:oasis:names:tc:opendocument:xmlns:style:1.0" xmlns:fo="urn:oasis:names:tc:opendocument:xmlns:xsl-fo-compatible:1.0"><style:style style:name="T1" style:family="text"><style:text-properties fo:font-size="18pt" fo:font-family="Arial" fo:font-weight="bold"/></style:style></office:automatic-styles><office:body>"#)
        .replace("<text:p>Hello café 👩‍💻</text:p>", r#"<text:section text:name="Intro"><text:p><text:span text:style-name="T1">Hello</text:span></text:p></text:section>"#);
    let bytes = fixtures::with_part(&source, "content.xml", xml.as_bytes());
    let mut session = OfficeEngine::default().open(bytes, "odt").unwrap();
    let p = session.read_blocks(0, 1).unwrap().remove(0);
    session.apply(EditRequest {
        expected_revision: session.info().revision,
        operation_id: "replace".into(),
        command: EditCommand::EditSelection {
            selection: Selection {
                anchor: Position { paragraph: p.id.clone(), utf8_offset: 0 },
                focus: Position { paragraph: p.id, utf8_offset: p.text.len() as u32 },
            },
            text: "Updated".into(),
            kind: EditKind::Typing,
        },
    }).unwrap();
    let saved = session.save_bytes(&request(&session, OfficeFormat::Odt, SavePolicy::PreserveWhenSafe), None).unwrap();
    let actual = String::from_utf8(fixtures::part(&saved.bytes, "content.xml")).unwrap();
    assert_eq!(actual, xml.replace("Hello", "Updated"));
}

#[test]
fn no_edit_is_byte_exact_for_both_formats() {
    for (format, source) in [
        (OfficeFormat::Docx, fixtures::docx(false)),
        (OfficeFormat::Odt, fixtures::odt(false)),
    ] {
        let session = OfficeEngine::default()
            .open(source.clone(), format.extension())
            .unwrap();
        assert_eq!(
            session
                .save_bytes(
                    &request(&session, format, SavePolicy::ExactIfUnchanged),
                    None
                )
                .unwrap()
                .bytes,
            source
        );
    }
}

#[test]
fn simple_edit_save_reopen_keeps_supported_text_and_unknown_xml() {
    for (format, part, source) in [
        (
            OfficeFormat::Docx,
            "word/document.xml",
            fixtures::docx(true),
        ),
        (OfficeFormat::Odt, "content.xml", fixtures::odt(true)),
    ] {
        let mut session = OfficeEngine::default()
            .open(source, format.extension())
            .unwrap();
        edit(&mut session, " edited");
        let output = session
            .save_bytes(
                &request(&session, format, SavePolicy::PreserveWhenSafe),
                None,
            )
            .unwrap();
        let xml = String::from_utf8(fixtures::part(&output.bytes, part)).unwrap();
        assert!(xml.contains("<x:keep x:value=\"untouched\">opaque</x:keep>"));
        let reopened = OfficeEngine::default()
            .open(output.bytes, format.extension())
            .unwrap();
        let paragraphs = reopened.read_blocks(0, 20).unwrap();
        assert!(paragraphs[0].text.ends_with(" edited"));
        assert!(paragraphs[1].text.contains("Keep me"));
    }
}

#[test]
fn semantic_copy_assessment_lists_unsupported_docx_content() {
    let mut session = OfficeEngine::default()
        .open(fixtures::docx(true), "docx")
        .unwrap();
    edit(&mut session, " edited");
    let copy = request(&session, OfficeFormat::Docx, SavePolicy::Semantic);
    let assessment = session.assess_save(&copy).unwrap();
    assert!(assessment.can_save);
    assert!(
        assessment.findings.iter().any(|finding| {
            finding.kind == FindingKind::KnownLoss
                && finding.part.as_deref() == Some("word/document.xml")
                && finding.message.contains("keep")
        }),
        "{:?}",
        assessment.findings
    );
    let output = session
        .save_bytes(
            &copy,
            Some(&SaveAuthorization {
                assessment_id: assessment.assessment_id,
                accept_known_losses: true,
            }),
        )
        .unwrap();
    let xml = String::from_utf8(fixtures::part(&output.bytes, "word/document.xml")).unwrap();
    assert!(!xml.contains("untouched"));
}

#[test]
fn complex_packages_preserve_every_unrelated_part_byte_for_byte() {
    for (format, main) in [
        (OfficeFormat::Docx, "word/document.xml"),
        (OfficeFormat::Odt, "content.xml"),
    ] {
        let source = fixtures::complex(format.extension());
        let mut session = OfficeEngine::default()
            .open(source.clone(), format.extension())
            .unwrap();
        edit(&mut session, " edited");
        let output = session
            .save_bytes(
                &request(&session, format, SavePolicy::PreserveWhenSafe),
                None,
            )
            .unwrap();
        let mut original_zip = zip::ZipArchive::new(std::io::Cursor::new(&source)).unwrap();
        let saved_zip = zip::ZipArchive::new(std::io::Cursor::new(&output.bytes)).unwrap();
        assert_eq!(original_zip.len(), saved_zip.len());
        for i in 0..original_zip.len() {
            let name = original_zip
                .by_index(i)
                .unwrap()
                .name()
                .unwrap()
                .into_owned();
            if name != main {
                assert_eq!(
                    fixtures::part(&source, &name),
                    fixtures::part(&output.bytes, &name),
                    "{name}"
                );
            }
        }
        let original_xml = fixtures::part(&source, main);
        let changed_xml = fixtures::part(&output.bytes, main);
        assert_eq!(
            String::from_utf8(changed_xml)
                .unwrap()
                .replace(" edited", ""),
            String::from_utf8(original_xml).unwrap()
        );
        let reopened = OfficeEngine::default()
            .open(output.bytes, format.extension())
            .unwrap();
        assert!(
            reopened.read_blocks(0, 1).unwrap()[0]
                .text
                .ends_with(" edited")
        );
    }
}

#[test]
fn undo_restores_semantics_but_never_reenables_exact_eligibility() {
    let mut session = OfficeEngine::default()
        .open(fixtures::docx(false), "test.docx")
        .unwrap();
    let before = session.read_blocks(0, 1).unwrap()[0].text.clone();
    edit(&mut session, " edited");
    session
        .apply(EditRequest {
            expected_revision: session.info().revision,
            operation_id: "undo".into(),
            command: EditCommand::Undo,
        })
        .unwrap();
    assert_eq!(session.read_blocks(0, 1).unwrap()[0].text, before);
    assert!(!session.info().exact_source_eligible);
    assert!(
        !session
            .assess_save(&request(
                &session,
                OfficeFormat::Docx,
                SavePolicy::ExactIfUnchanged
            ))
            .unwrap()
            .can_save
    );
    assert!(
        session
            .save_bytes(
                &request(&session, OfficeFormat::Docx, SavePolicy::PreserveWhenSafe),
                None
            )
            .is_ok()
    );
    session
        .apply(EditRequest {
            expected_revision: session.info().revision,
            operation_id: "redo".into(),
            command: EditCommand::Redo,
        })
        .unwrap();
    assert!(
        session.read_blocks(0, 1).unwrap()[0]
            .text
            .ends_with(" edited")
    );
}

#[test]
fn rapid_unicode_editing_history_and_reopen_preserve_the_exact_sequence() {
    use unicode_segmentation::UnicodeSegmentation;
    let mut session = OfficeEngine::default().open(fixtures::docx(false), "rapid.docx").unwrap();
    let original = session.read_blocks(0, 1).unwrap().remove(0);
    let suffix: String = (0..150).map(|index| ["a", "é", "👩‍💻", "中"][index % 4]).collect();
    let mut caret = Position { paragraph: original.id.clone(), utf8_offset: original.text.len() as u32 };
    for (index, symbol) in suffix.graphemes(true).enumerate() {
        let result = session.apply(EditRequest {
            expected_revision: session.info().revision, operation_id: format!("rapid-{index}"),
            command: EditCommand::EditSelection {
                selection: Selection { anchor: caret.clone(), focus: caret },
                text: symbol.to_string(), kind: EditKind::Typing,
            },
        }).unwrap();
        caret = result.selection.unwrap().focus;
    }
    let expected = format!("{}{}", original.text, suffix);
    assert_eq!(session.read_blocks(0, 1).unwrap()[0].text, expected);
    for (operation, text) in [(EditCommand::Undo, original.text.as_str()), (EditCommand::Redo, expected.as_str())] {
        session.apply(EditRequest { expected_revision: session.info().revision, operation_id: format!("history-{}", session.info().revision.0), command: operation }).unwrap();
        assert_eq!(session.read_blocks(0, 1).unwrap()[0].text, text);
    }
    let output = session.save_bytes(&request(&session, OfficeFormat::Docx, SavePolicy::PreserveWhenSafe), None).unwrap();
    let reopened = OfficeEngine::default().open(output.bytes, "reopened.docx").unwrap();
    assert_eq!(reopened.read_blocks(0, 1).unwrap()[0].text, expected);
}
