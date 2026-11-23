#![cfg(feature = "legacy-doc")]
use filesup_office::*;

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
    assert!(
        assessment
            .findings
            .iter()
            .any(|f| f.kind == FindingKind::KnownLoss)
    );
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
    assert!(
        reopened
            .plain_text(craft_wordmodel::StoryRef::Body)
            .contains("Edited FilesUP DOC")
    );
    request.format = OfficeFormat::Docx;
    assert_eq!(
        session.save_bytes(&request, Some(&auth)).unwrap_err().code,
        ErrorCode::StaleRevision
    );
}
