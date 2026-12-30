#![cfg(feature = "opendoc-backend")]
#[path = "support/fixture-builder.rs"]
mod fixtures;
use filesup_office::*;

#[test]
fn locked_preview_recovers_and_reloads_external_changes() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("source.odt");
    let lock = document_lock::libre_path(&path);
    let engine = OfficeEngine::default();
    std::fs::write(&path, fixtures::odt(false)).unwrap();
    std::fs::write(&lock, "unknown").unwrap();
    let mut preview = engine.open_path(&path).unwrap();
    assert_eq!(preview.recheck(&engine).unwrap(), None);
    std::fs::remove_file(&lock).unwrap();
    assert_eq!(preview.recheck(&engine).unwrap(), Some(false));
    assert!(preview.info().capabilities.edit_text);

    std::fs::write(&lock, "unknown").unwrap();
    let mut preview = engine.open_path(&path).unwrap();
    std::fs::write(&path, b"incomplete").unwrap();
    std::fs::remove_file(&lock).unwrap();
    assert!(preview.recheck(&engine).is_err());
    assert!(!preview.info().capabilities.edit_text);
    std::fs::write(&path, fixtures::odt(true)).unwrap();
    assert_eq!(preview.recheck(&engine).unwrap(), Some(true));
    assert!(preview.info().capabilities.edit_text);
}

#[test]
fn only_old_inactive_locks_qualify_for_review() {
    let day = std::time::Duration::from_secs(86400);
    assert!(document_lock::may_be_stale(day, false));
    assert!(!document_lock::may_be_stale(day, true));
    assert!(!document_lock::may_be_stale(day / 2, false));
}

#[test]
fn owner_files_block_edits_but_allow_preview() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("source.odt");
    let original = fixtures::odt(false);
    std::fs::write(&path, &original).unwrap();
    let engine = OfficeEngine::default();
    let mut session = engine.open_path(&path).unwrap();
    assert!(session.read_only_reason().is_none());
    let lock = document_lock::libre_path(&path);
    std::fs::write(&lock, ",PC/user,PC,26.12.2026 19:02,file:///profile;").unwrap();
    let preview = engine.open_path(&path).unwrap();
    assert!(!preview.info().capabilities.edit_text);
    let notice = preview.read_only_reason().unwrap();
    assert!(notice.contains("LibreOffice"));
    assert!(!notice.contains("PC/user"));
    assert!(!notice.contains(" on PC"));
    assert!(!preview.read_blocks(0, 1).unwrap().is_empty());
    assert!(engine.open_path(&lock).is_err());
    let request = SaveRequest {
        expected_revision: Revision(0),
        format: OfficeFormat::Odt,
        policy: SavePolicy::ExactIfUnchanged,
        destination: Some(path.to_string_lossy().into()),
    };
    assert!(session.save(&request, None).is_err());
    assert_eq!(std::fs::read(&path).unwrap(), original);
    assert!(lock.exists());
    std::fs::write(&lock, "unrecognized").unwrap();
    assert!(document_lock::check(&path).unwrap_err().contains("unknown"));
    std::fs::remove_file(lock).unwrap();
    std::fs::write(directory.path().join("~$source.odt"), b"").unwrap();
    assert!(document_lock::check(&path).is_err());
}

#[test]
fn inaccessible_source_is_read_only() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("source.odt");
    std::fs::write(&path, fixtures::odt(false)).unwrap();
    let handle = std::fs::File::open(&path).unwrap();
    handle.lock_shared().unwrap();
    let preview = OfficeEngine::default().open_path(&path).unwrap();
    assert!(!preview.info().capabilities.edit_text);
}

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

#[test]
fn shared_writer_refuses_late_locks_and_new_destination_collisions() {
    use std::io::Write;
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("script.py");
    std::fs::write(&path, b"original").unwrap();
    let write = |file: &mut std::fs::File| Ok(file.write_all(b"edited")?);
    let result = filesup_office::save_document_safely(&path, write, || {
        std::fs::write(dir.path().join("script.py.lock"), b"owner")?;
        Ok(())
    }, false);
    assert!(result.is_err());
    assert_eq!(std::fs::read(&path).unwrap(), b"original");
    std::fs::remove_file(dir.path().join("script.py.lock")).unwrap();
    assert!(filesup_office::save_document_safely(&path, write, || Ok(()), true).is_err());
    assert_eq!(std::fs::read(&path).unwrap(), b"original");
    filesup_office::save_document_safely(&path, write, || Ok(()), false).unwrap();
    assert_eq!(std::fs::read(&path).unwrap(), b"edited");
}

#[test]
fn artifact_fixtures() {
    for name in [".~lock.script.py#", "~$report.docx", ".filesup-office-a.recovery",
        "code.rs~", "data.TMP", "file.temp", "report.lock", "file.LCK"] {
        assert!(filesup_office::document_lock::artifact(std::path::Path::new(name)));
    }
    for name in ["script.py", "drawing.dwg", "lock.json", "file.tmp.txt"] {
        assert!(!filesup_office::document_lock::artifact(std::path::Path::new(name)));
    }
}