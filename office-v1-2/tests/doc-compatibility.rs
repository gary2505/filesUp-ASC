#![cfg(feature = "legacy-doc")]
use filesup_office::*;

#[test]
fn edited_doc_saves_to_disk_and_reopens_after_close() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("original.doc");
    let output = dir.path().join("edited.doc");
    std::fs::write(
        &input,
        craft_doc_binary::write(&craft_wordmodel::Document::from_text("Original")).unwrap(),
    )
    .unwrap();
    let engine = OfficeEngine::default();
    let mut session = engine.open_path(&input).unwrap();
    let p = session.read_blocks(0, 1).unwrap().remove(0);
    let at = |utf8_offset| Position {
        paragraph: p.id.clone(),
        utf8_offset,
    };
    session
        .apply(EditRequest {
            expected_revision: Revision(0),
            operation_id: "replace".into(),
            command: EditCommand::ReplaceRange {
                range: TextRange {
                    start: at(0),
                    end: at(p.text.len() as u32),
                },
                text: "Café Привет".into(),
            },
        })
        .unwrap();
    let request = SaveRequest {
        expected_revision: session.info().revision,
        format: OfficeFormat::Doc,
        policy: SavePolicy::Semantic,
        destination: Some(output.to_string_lossy().into_owned()),
    };
    let assessment = session.assess_save(&request).unwrap();
    assert!(assessment
        .findings
        .iter()
        .any(|f| f.kind == FindingKind::KnownLoss));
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
    let reopened = engine.open_path(&output).unwrap();
    assert_eq!(reopened.info().format, OfficeFormat::Doc);
    assert_eq!(reopened.read_blocks(0, 1).unwrap()[0].text, "Café Привет");
    assert_eq!(
        engine.open_path(&input).unwrap().read_blocks(0, 1).unwrap()[0].text,
        "Original"
    );
}

#[test]
fn binary_doc_opens_edits_and_exports_only_with_explicit_loss_authorization() {
    let source =
        craft_doc_binary::write(&craft_wordmodel::Document::from_text("FilesUP DOC")).unwrap();
    let mut session = OfficeEngine::default()
        .open(source.clone(), "native.doc")
        .unwrap();
    assert_eq!(session.info().format, OfficeFormat::Doc);
    let request = SaveRequest {
        expected_revision: Revision(0),
        format: OfficeFormat::Doc,
        policy: SavePolicy::ExactIfUnchanged,
        destination: None,
    };
    assert_eq!(session.save_bytes(&request, None).unwrap().bytes, source);
    let paragraph = session.read_blocks(0, 1).unwrap().remove(0);
    session
        .apply(EditRequest {
            expected_revision: Revision(0),
            operation_id: "doc-edit".into(),
            command: EditCommand::InsertText {
                at: Position {
                    paragraph: paragraph.id,
                    utf8_offset: 0,
                },
                text: "Edited ".into(),
            },
        })
        .unwrap();
    let mut request = SaveRequest {
        expected_revision: Revision(1),
        format: OfficeFormat::Doc,
        policy: SavePolicy::PreserveWhenSafe,
        destination: None,
    };
    assert!(!session.assess_save(&request).unwrap().can_save);
    request.policy = SavePolicy::Semantic;
    let assessment = session.assess_save(&request).unwrap();
    assert!(assessment
        .findings
        .iter()
        .any(|f| f.kind == FindingKind::KnownLoss));
    assert_eq!(
        session.save_bytes(&request, None).unwrap_err().code,
        ErrorCode::AuthorizationRequired
    );
    let auth = SaveAuthorization {
        assessment_id: assessment.assessment_id,
        accept_known_losses: true,
    };
    let output = session.save_bytes(&request, Some(&auth)).unwrap();
    let reopened = craft_doc_binary::read(&output.bytes).unwrap();
    assert!(reopened
        .plain_text(craft_wordmodel::StoryRef::Body)
        .contains("Edited FilesUP DOC"));
    request.format = OfficeFormat::Docx;
    assert_eq!(
        session.save_bytes(&request, Some(&auth)).unwrap_err().code,
        ErrorCode::StaleRevision
    );
}
