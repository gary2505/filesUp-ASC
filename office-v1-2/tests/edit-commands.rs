#![cfg(feature = "opendoc-backend")]
#[path = "support/fixture-builder.rs"]
mod fixtures;
use filesup_office::*;

fn apply(session: &mut OfficeSession, command: EditCommand, id: &str) -> EditResult {
    session
        .apply(EditRequest {
            expected_revision: session.info().revision,
            operation_id: id.into(),
            command,
        })
        .unwrap()
}

#[test]
fn splitting_reports_new_node_identity_and_merge_undo_keeps_it_stable() {
    let mut session = OfficeEngine::default()
        .open(fixtures::docx(false), "commands.docx")
        .unwrap();
    let first = session.read_blocks(0, 1).unwrap()[0].id.clone();
    let result = apply(
        &mut session,
        EditCommand::SplitParagraph {
            at: Position {
                paragraph: first.clone(),
                utf8_offset: 5,
            },
        },
        "split",
    );
    let split = session.read_blocks(0, 3).unwrap();
    let new_node = split[1].id.clone();
    assert!(
        result.changed_nodes.contains(&new_node),
        "new paragraphs must be included in the IPC delta"
    );
    apply(
        &mut session,
        EditCommand::MergeParagraphs {
            first,
            second: new_node.clone(),
        },
        "merge",
    );
    assert_eq!(session.info().paragraph_count, 2);
    apply(&mut session, EditCommand::Undo, "undo-merge");
    assert_eq!(session.read_blocks(0, 3).unwrap()[1].id, new_node);
}

#[test]
fn formatting_can_be_undone_and_unsafe_source_regeneration_is_refused() {
    let mut session = OfficeEngine::default()
        .open(fixtures::docx(false), "format.docx")
        .unwrap();
    let first = session.read_blocks(0, 1).unwrap().remove(0);
    apply(
        &mut session,
        EditCommand::SetInlineFormat {
            range: TextRange {
                start: Position {
                    paragraph: first.id.clone(),
                    utf8_offset: 0,
                },
                end: Position {
                    paragraph: first.id.clone(),
                    utf8_offset: 5,
                },
            },
            format: InlineFormat {
                bold: Some(true),
                italic: None,
            },
        },
        "format",
    );
    assert_eq!(
        session.read_blocks(0, 1).unwrap()[0].runs[0].format.bold,
        Some(true)
    );
    let request = SaveRequest {
        expected_revision: session.info().revision,
        format: OfficeFormat::Docx,
        policy: SavePolicy::PreserveWhenSafe,
        destination: None,
    };
    let error = session.save_bytes(&request, None).unwrap_err();
    assert_eq!(error.code, ErrorCode::PreservationRisk);
    assert!(error.assessment.is_some());
    apply(&mut session, EditCommand::Undo, "undo-format");
    assert_eq!(session.read_blocks(0, 1).unwrap()[0].runs, first.runs);
}

#[test]
fn opaque_unknown_xml_in_the_edited_paragraph_is_preserved() {
    let source = fixtures::docx(true);
    let mut session = OfficeEngine::default()
        .open(source.clone(), "unknown.docx")
        .unwrap();
    let second = session.read_blocks(1, 1).unwrap().remove(0);
    apply(
        &mut session,
        EditCommand::InsertText {
            at: Position {
                paragraph: second.id,
                utf8_offset: 0,
            },
            text: "Changed ".into(),
        },
        "unknown-target",
    );
    let request = SaveRequest {
        expected_revision: session.info().revision,
        format: OfficeFormat::Docx,
        policy: SavePolicy::PreserveWhenSafe,
        destination: None,
    };
    let output = session.save_bytes(&request, None).unwrap();
    assert_eq!(
        String::from_utf8(fixtures::part(&output.bytes, "word/document.xml")).unwrap(),
        String::from_utf8(fixtures::part(&source, "word/document.xml"))
            .unwrap()
            .replace(">Keep me<", ">Changed Keep me<")
    );
}
