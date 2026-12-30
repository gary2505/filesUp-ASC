#![cfg(feature = "opendoc-backend")]
#[path = "support/fixture-builder.rs"]
mod fixtures;
use filesup_office::*;

#[test]
#[cfg(feature = "page-rendering")]
fn typing_onto_a_new_page_survives_close_and_reopen() {
    for format in [OfficeFormat::Docx, OfficeFormat::Odt] {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(format!("pages.{}", format.extension()));
        let engine = OfficeEngine::default();
        let mut session = mixed(format);
        let text = format!("{}Last page", "Paragraph\n".repeat(90));
        replace(&mut session, 8, 8, &format!("\n{text}"));
        let revision = session.info().revision;
        let pages = session.layout(revision).unwrap().len();
        assert!(pages > 1);
        let before = session.read_blocks(0, 100).unwrap();
        let request = SaveRequest {
            expected_revision: revision,
            format,
            policy: SavePolicy::Semantic,
            destination: Some(path.to_string_lossy().into_owned()),
        };
        let assessment = session.assess_save(&request).unwrap();
        session
            .save(
                &request,
                Some(&SaveAuthorization {
                    assessment_id: assessment.assessment_id,
                    accept_known_losses: true,
                }),
            )
            .unwrap();
        drop(session);
        let mut reopened = engine.open_path(&path).unwrap();
        assert_eq!(reopened.layout(Revision(0)).unwrap().len(), pages);
        let after = reopened.read_blocks(0, 100).unwrap();
        assert_eq!(before.len(), after.len());
        for (a, b) in before.iter().zip(after) {
            assert_eq!(a.text, b.text);
            assert_eq!(
                a.runs.iter().map(|r| r.effective_bold).collect::<Vec<_>>(),
                b.runs.iter().map(|r| r.effective_bold).collect::<Vec<_>>()
            );
        }
    }
}

fn mixed(format: OfficeFormat) -> OfficeSession {
    let (source, part, body) = match format {
        OfficeFormat::Docx => (
            fixtures::docx(false),
            "word/document.xml",
            r#"<w:r><w:rPr><w:rFonts w:ascii="Arial"/><w:sz w:val="24"/></w:rPr><w:t>Left</w:t></w:r><w:r><w:rPr><w:b/><w:i/><w:color w:val="336699"/><w:sz w:val="32"/><w:rFonts w:ascii="Times New Roman"/><w:u w:val="single"/><w:strike/></w:rPr><w:t>Bold</w:t></w:r><w:r><w:t>____</w:t></w:r><w:r><w:t>Right</w:t></w:r>"#,
        ),
        OfficeFormat::Odt => (
            fixtures::odt(false),
            "content.xml",
            r#"<text:span text:style-name="A">Left</text:span><text:span text:style-name="B">Bold</text:span>____Right"#,
        ),
        _ => unreachable!(),
    };
    let mut xml = String::from_utf8(fixtures::part(&source, part)).unwrap();
    if format == OfficeFormat::Odt {
        xml = xml.replace("<office:body>", r##"<office:automatic-styles xmlns:style="urn:oasis:names:tc:opendocument:xmlns:style:1.0" xmlns:fo="urn:oasis:names:tc:opendocument:xmlns:xsl-fo-compatible:1.0">
        <style:style style:name="A" style:family="text"><style:text-properties fo:font-family="Arial" fo:font-size="12pt"/></style:style>
        <style:style style:name="B" style:family="text"><style:text-properties fo:font-family="Times New Roman" fo:font-size="16pt" fo:font-weight="bold" fo:font-style="italic" fo:color="#336699"/></style:style>
        </office:automatic-styles><office:body>"##);
    }
    let original = if format == OfficeFormat::Docx {
        r#"<w:r><w:t xml:space="preserve">Hello café 👩‍💻</w:t></w:r>"#
    } else {
        "Hello café 👩‍💻"
    };
    let bytes = fixtures::with_part(&source, part, xml.replace(original, body).as_bytes());
    OfficeEngine::default()
        .open(bytes, format.extension())
        .unwrap()
}

fn apply(session: &mut OfficeSession, command: EditCommand) {
    let revision = session.info().revision;
    session
        .apply(EditRequest {
            expected_revision: revision,
            operation_id: revision.0.to_string(),
            command,
        })
        .unwrap();
}

fn replace(session: &mut OfficeSession, start: u32, end: u32, text: &str) {
    let id = session.read_blocks(0, 1).unwrap()[0].id.clone();
    let position = |utf8_offset| Position {
        paragraph: id.clone(),
        utf8_offset,
    };
    apply(
        session,
        EditCommand::EditSelection {
            selection: Selection {
                anchor: position(start),
                focus: position(end),
            },
            text: text.into(),
            kind: if text.is_empty() {
                EditKind::Delete
            } else {
                EditKind::Typing
            },
        },
    );
}

fn reopen(session: &OfficeSession) -> ParagraphView {
    let format = session.info().format;
    let saved = session
        .save_bytes(
            &SaveRequest {
                format,
                expected_revision: session.info().revision,
                policy: SavePolicy::PreserveWhenSafe,
                destination: None,
            },
            None,
        )
        .unwrap();
    let reopened = OfficeEngine::default()
        .open(saved.bytes, format.extension())
        .unwrap();
    reopened.read_blocks(0, 1).unwrap().remove(0)
}

#[test]
fn mixed_runs_keep_the_first_replaced_style_and_neighbor_fonts() {
    for format in [OfficeFormat::Docx, OfficeFormat::Odt] {
        let mut session = mixed(format);
        replace(&mut session, 4, 5, "Ж");
        let p = reopen(&session);
        assert_eq!(p.text, "LeftЖold____Right");
        assert_eq!(p.runs[0].size_half_points, Some(24));
        assert_eq!(p.runs[1].size_half_points, Some(32));
        assert!(p.runs[1].effective_bold);
        assert_eq!(p.runs[1].text, "Жold");
        assert!(!p.runs.last().unwrap().effective_bold);
    }
}

#[test]
fn delete_then_type_recovers_the_removed_word_after_undo_redo() {
    for format in [OfficeFormat::Docx, OfficeFormat::Odt] {
        let mut session = mixed(format);
        replace(&mut session, 4, 8, "");
        apply(&mut session, EditCommand::Undo);
        apply(&mut session, EditCommand::Redo);
        replace(&mut session, 4, 4, "é👩‍💻");
        let p = reopen(&session);
        assert_eq!(p.runs[1].text, "é👩‍💻");
        assert!(p.runs[1].effective_bold);
    }
}

#[test]
fn placeholders_and_edges_use_meaningful_text() {
    let mut session = mixed(OfficeFormat::Docx);
    replace(&mut session, 8, 12, "Name");
    assert_eq!(reopen(&session).runs[1].text, "BoldName");
    replace(&mut session, 0, 0, "A");
    replace(&mut session, 18, 18, "Z");
    let p = reopen(&session);
    assert_eq!(p.runs[0].text, "ALeft");
    assert_eq!(p.runs.last().unwrap().text, "RightZ");
}

#[test]
fn clear_paragraph_then_type_keeps_the_original_run() {
    let mut session = mixed(OfficeFormat::Docx);
    replace(&mut session, 0, 17, "");
    replace(&mut session, 0, 0, "New");
    assert_eq!(reopen(&session).runs[0].size_half_points, Some(24));
}

#[test]
fn moving_away_and_back_discards_the_deleted_font() {
    let mut session = mixed(OfficeFormat::Docx);
    replace(&mut session, 4, 8, "");
    let id = session.read_blocks(0, 1).unwrap()[0].id.clone();
    for utf8_offset in [0, 4] {
        let caret = Position {
            paragraph: id.clone(),
            utf8_offset,
        };
        session
            .set_selection(
                session.info().revision,
                Selection {
                    anchor: caret.clone(),
                    focus: caret,
                },
            )
            .unwrap();
    }
    replace(&mut session, 4, 4, "new");
    assert_eq!(reopen(&session).runs[0].text, "Leftnew");
}

#[test]
fn explicit_caret_format_overrides_the_surrounding_text() {
    let mut session = mixed(OfficeFormat::Docx);
    let caret = Position {
        paragraph: session.read_blocks(0, 1).unwrap()[0].id.clone(),
        utf8_offset: 1,
    };
    apply(
        &mut session,
        EditCommand::SetInlineFormat {
            range: TextRange {
                start: caret.clone(),
                end: caret,
            },
            format: InlineFormat {
                bold: Some(true),
                italic: Some(true),
            },
        },
    );
    replace(&mut session, 1, 1, "X");
    let p = session.read_blocks(0, 1).unwrap().remove(0);
    assert_eq!(p.runs[1].text, "X");
    assert!(p.runs[1].effective_bold);
    assert_eq!(p.runs[1].format.italic, Some(true));
}

#[test]
fn converted_odt_spaces_and_empty_paragraphs_round_trip() {
    let source = fixtures::odt(false);
    let xml = String::from_utf8(fixtures::part(&source, "content.xml")).unwrap()
        .replace("<office:body>", r#"<office:automatic-styles xmlns:style="urn:oasis:names:tc:opendocument:xmlns:style:1.0" xmlns:fo="urn:oasis:names:tc:opendocument:xmlns:xsl-fo-compatible:1.0"><style:style style:name="Body" style:family="paragraph"><style:text-properties fo:font-family="Liberation Serif" fo:font-size="12pt"/></style:style></office:automatic-styles><office:body>"#);
    for (original, text) in [("", "First"), ("Hello<text:s/>world", "Hello world")] {
        let xml = xml.replace(
            "<text:p>Hello café 👩‍💻</text:p>",
            &format!(r#"<text:p text:style-name="Body">{original}</text:p>"#),
        );
        let bytes = fixtures::with_part(&source, "content.xml", xml.as_bytes());
        let mut session = OfficeEngine::default().open(bytes, "odt").unwrap();
        let length = session.read_blocks(0, 1).unwrap()[0].text.len() as u32;
        replace(&mut session, length, length, "!");
        if original.is_empty() {
            replace(&mut session, 0, 0, text);
        }
        let p = reopen(&session);
        assert_eq!(p.text, format!("{text}!"));
        assert_eq!(p.runs[0].size_half_points, Some(24));
    }
}

#[test]
fn new_paragraph_continues_the_previous_font() {
    let mut session = mixed(OfficeFormat::Docx);
    replace(&mut session, 8, 8, "\n");
    let next = session.read_blocks(1, 1).unwrap().remove(0);
    apply(
        &mut session,
        EditCommand::InsertText {
            at: Position {
                paragraph: next.id,
                utf8_offset: 0,
            },
            text: "Ж".into(),
        },
    );
    let p = session.read_blocks(1, 1).unwrap().remove(0);
    assert!(p.runs[0].effective_bold);
    assert_eq!(p.runs[0].size_half_points, Some(32));
}

#[test]
fn ime_and_paste_respect_the_deleted_style_and_explicit_overrides() {
    let mut session = mixed(OfficeFormat::Docx);
    replace(&mut session, 4, 8, "");
    let caret = Position {
        paragraph: session.read_blocks(0, 1).unwrap()[0].id.clone(),
        utf8_offset: 4,
    };
    let selection = Selection {
        anchor: caret.clone(),
        focus: caret,
    };
    apply(
        &mut session,
        EditCommand::EditSelection {
            selection: selection.clone(),
            text: "日本".into(),
            kind: EditKind::Composition,
        },
    );
    assert_eq!(reopen(&session).runs[1].text, "日本");
    apply(&mut session, EditCommand::Undo);
    apply(
        &mut session,
        EditCommand::PasteFormatted {
            selection,
            text: "Pasted".into(),
            formats: vec![PasteFormat {
                start: 0,
                end: 6,
                bold: false,
                size_half_points: Some(28),
            }],
        },
    );
    let p = session.read_blocks(0, 1).unwrap().remove(0);
    assert_eq!(p.runs[1].text, "Pasted");
    assert!(!p.runs[1].effective_bold);
    assert_eq!(p.runs[1].size_half_points, Some(28));
}

#[test]
fn mixed_replacement_uses_first_meaningful_run() {
    for format in [OfficeFormat::Odt, OfficeFormat::Docx] {
        let mut session = mixed(format);
        replace(&mut session, 6, 13, "abc");
        let p = reopen(&session);
        assert_eq!(p.text, "LeftBoabcight");
        assert_eq!(p.runs[1].text, "Boabc");
        assert!(p.runs[1].effective_bold);
        assert_eq!(p.runs.last().unwrap().text, "ight");
    }
}
