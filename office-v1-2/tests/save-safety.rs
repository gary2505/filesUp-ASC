#![cfg(feature = "opendoc-backend")]
#[path = "support/fixture-builder.rs"]
mod fixtures;
use filesup_office::*;

#[test]
fn structural_edits_are_refused_by_preserving_save_without_touching_original() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("source.docx");
    let source = fixtures::docx(false);
    std::fs::write(&path, &source).unwrap();
    let mut session = OfficeEngine::default().open_path(&path).unwrap();
    let node = session.read_blocks(0, 1).unwrap()[0].id.clone();
    session
        .apply(EditRequest {
            expected_revision: Revision(0),
            operation_id: "split".into(),
            command: EditCommand::SplitParagraph {
                at: Position {
                    paragraph: node,
                    utf8_offset: 5,
                },
            },
        })
        .unwrap();
    let request = SaveRequest {
        expected_revision: session.info().revision,
        format: OfficeFormat::Docx,
        policy: SavePolicy::PreserveWhenSafe,
        destination: Some(path.to_string_lossy().into()),
    };
    assert!(!session.assess_save(&request).unwrap().can_save);
    assert_eq!(
        session.save(&request, None).unwrap_err().code,
        ErrorCode::PreservationRisk
    );
    assert_eq!(std::fs::read(path).unwrap(), source);
}

#[test]
fn external_change_is_detected_before_atomic_replacement() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("source.odt");
    std::fs::write(&path, fixtures::odt(false)).unwrap();
    let mut session = OfficeEngine::default().open_path(&path).unwrap();
    std::fs::write(&path, b"external change").unwrap();
    let request = SaveRequest {
        expected_revision: Revision(0),
        format: OfficeFormat::Odt,
        policy: SavePolicy::ExactIfUnchanged,
        destination: Some(path.to_string_lossy().into()),
    };
    assert_eq!(
        session.save(&request, None).unwrap_err().code,
        ErrorCode::SourceChanged
    );
    assert_eq!(std::fs::read(path).unwrap(), b"external change");
}

#[test]
fn existing_save_as_destination_is_not_overwritten() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("existing.docx");
    std::fs::write(&path, b"keep existing").unwrap();
    let mut session = OfficeEngine::default()
        .open(fixtures::docx(false), "source.docx")
        .unwrap();
    let request = SaveRequest {
        expected_revision: Revision(0),
        format: OfficeFormat::Docx,
        policy: SavePolicy::ExactIfUnchanged,
        destination: Some(path.to_string_lossy().into()),
    };
    assert_eq!(
        session.save(&request, None).unwrap_err().code,
        ErrorCode::DestinationExists
    );
    assert_eq!(std::fs::read(path).unwrap(), b"keep existing");
}
