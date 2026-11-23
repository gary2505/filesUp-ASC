#![cfg(feature = "page-rendering")]
#[path = "support/fixture-builder.rs"]
mod fixtures;
use filesup_office::*;

#[test]
fn native_layout_renders_png_and_invalidates_after_edit() {
    let mut session = OfficeEngine::default()
        .open(fixtures::docx(false), "layout.docx")
        .unwrap();
    let pages = session.layout(Revision(0)).unwrap();
    assert!(!pages.is_empty() && pages[0].width_points > 0.0 && pages[0].height_points > 0.0);
    let before = session.render_page(Revision(0), 0, 96.0).unwrap();
    assert!(before.png.starts_with(b"\x89PNG\r\n\x1a\n"));
    assert_eq!(
        before.png,
        session.render_page(Revision(0), 0, 96.0).unwrap().png
    );
    let p = session.read_blocks(0, 1).unwrap().remove(0);
    session
        .apply(EditRequest {
            expected_revision: Revision(0),
            operation_id: "render-edit".into(),
            command: EditCommand::InsertText {
                at: Position {
                    paragraph: p.id,
                    utf8_offset: p.text.len() as u32,
                },
                text: " edited".into(),
            },
        })
        .unwrap();
    assert_eq!(
        session.render_page(Revision(0), 0, 96.0).unwrap_err().code,
        ErrorCode::StaleRevision
    );
    assert_ne!(
        before.png,
        session.render_page(Revision(1), 0, 96.0).unwrap().png
    );
    assert_eq!(
        session
            .render_page(Revision(1), 0, 1000.0)
            .unwrap_err()
            .code,
        ErrorCode::ResourceLimit
    );
}

#[test]
fn a_render_snapshot_does_not_borrow_or_block_the_edited_session() {
    let mut session = OfficeEngine::default().open(fixtures::docx(false), "snapshot.docx").unwrap();
    let before = session.render_page(Revision(0), 0, 96.0).unwrap();
    let snapshot = session.prepare_render_page(Revision(0), 0, 96.0).unwrap();
    let paragraph = session.read_blocks(0, 1).unwrap().remove(0);
    let position = Position { paragraph: paragraph.id, utf8_offset: 0 };
    session.apply(EditRequest {
        expected_revision: Revision(0), operation_id: "snapshot-edit".into(),
        command: EditCommand::EditSelection {
            selection: Selection { anchor: position.clone(), focus: position },
            text: "New ".into(), kind: EditKind::Typing,
        },
    }).unwrap();
    let current = session.surface(Revision(1), SurfaceRequest::Selection { selection: None }).unwrap();
    let preview = current.preview.unwrap();
    assert_eq!(preview.revision, Revision(1));
    assert!(preview.svg.contains("<svg"));
    assert_eq!(snapshot.render().unwrap().png, before.png);
    assert_ne!(session.render_page(Revision(1), 0, 96.0).unwrap().png, before.png);
    for direction in [NavigationDirection::Up, NavigationDirection::Down, NavigationDirection::PageUp,
        NavigationDirection::PageDown, NavigationDirection::LineStart, NavigationDirection::LineEnd] {
        let navigation = session.surface(Revision(1), SurfaceRequest::Move { direction, extend: false, goal_x: None }).unwrap();
        assert!(navigation.preview.is_none(), "Navigation must reuse layout");
        assert_eq!(session.info().revision, Revision(1));
    }
}
