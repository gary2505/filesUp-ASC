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

#[test]
fn odt_overlong_url_wraps_without_changing_selection_offsets() {
    let base = fixtures::odt(false);
    let url = format!("https://example.org/{}", "W".repeat(180));
    let xml = String::from_utf8(fixtures::part(&base, "content.xml"))
        .unwrap()
        .replace("Hello café 👩‍💻", &url);
    let bytes = fixtures::with_part(&base, "content.xml", xml.as_bytes());
    let mut session = OfficeEngine::default().open(bytes, "url.odt").unwrap();
    let page = session.layout(Revision(0)).unwrap().remove(0);
    let block = session.read_blocks(0, 1).unwrap().remove(0);
    assert_eq!(block.text, url);
    let selection = Selection {
        anchor: Position { paragraph: block.id.clone(), utf8_offset: 0 },
        focus: Position { paragraph: block.id, utf8_offset: url.len() as u32 },
    };
    let state = session.surface(Revision(0), SurfaceRequest::Selection {
        selection: Some(selection),
    }).unwrap();
    assert_eq!(state.selected_text, url);
    assert!(state.highlights.len() >= 4);
    assert!(state.highlights.iter().all(|r| r.x + r.width <= page.width_points));
}

#[test]
fn fractional_page_boxes_and_raster_edges_are_independent() {
    #[derive(serde::Deserialize)]
    struct Paper {
        twips: [i32; 2],
        points: [f64; 2],
    }
    #[derive(serde::Deserialize)]
    struct Reference {
        pages: Vec<Paper>,
    }
    let reference: Reference =
        serde_json::from_str(include_str!("support/word-page-boxes.json")).unwrap();
    // Optional subset for targeted comparisons. Normal test runs cover every size.
    let cases = match std::env::var("FILESUP_PAPER_CASES") {
        Ok(ids) => ids.split(',').map(|id| {
            reference.pages.get(id.parse::<usize>().expect("paper index"))
                .expect("unknown paper index")
        }).collect::<Vec<_>>(),
        Err(_) => reference.pages.iter().collect(),
    };
    for &Paper { twips: [width, height], points } in cases {
        let docx = fixtures::docx(false);
        let body = String::from_utf8(fixtures::part(&docx, "word/document.xml")).unwrap()
            .replace("11906", &width.to_string())
            .replace("16838", &height.to_string());
        let word = fixtures::package(&[
            ("[Content_Types].xml", &fixtures::part(&docx, "[Content_Types].xml")),
            ("_rels/.rels", &fixtures::part(&docx, "_rels/.rels")),
            ("word/document.xml", body.as_bytes()),
        ]);
        let odt = fixtures::complex("odt");
        let styles = String::from_utf8(fixtures::part(&odt, "styles.xml")).unwrap()
            .replace("<office:master-styles>", &format!(
                r#"<office:automatic-styles><style:page-layout style:name="Paper"><style:page-layout-properties xmlns:fo="urn:oasis:names:tc:opendocument:xmlns:xsl-fo-compatible:1.0" fo:page-width="{}pt" fo:page-height="{}pt"/></style:page-layout></office:automatic-styles><office:master-styles>"#,
                f64::from(width) / 20., f64::from(height) / 20.
            ))
            .replace("<style:master-page ", r#"<style:master-page style:page-layout-name="Paper" "#);
        for (name, bytes) in [
            ("paper.odt", fixtures::with_part(&odt, "styles.xml", styles.as_bytes())),
            ("paper.docx", word),
        ] {
            let mut session = OfficeEngine::default().open(bytes, name).unwrap();
            let pages = session.layout(Revision(0)).unwrap();
            assert_eq!(pages.len(), 1, "{name}");
            assert_eq!(pages[0].width_points, f64::from(width) / 20., "{name}");
            assert_eq!(pages[0].height_points, f64::from(height) / 20., "{name}");
            let page = session.render_page(Revision(0), 0, 72.).unwrap();
            let [w, h] = if name == "paper.docx" {
                points
            } else {
                [pages[0].width_points, pages[0].height_points]
            };
            let pixels = (w.ceil() as u32, h.ceil() as u32);
            let raster = image::load_from_memory(&page.png).unwrap();
            assert_eq!((raster.width(), raster.height()), pixels, "{name}");
        }
    }
}

#[test]
fn word_fallback_respects_explicit_margins_and_spacing() {
    let base = fixtures::docx(false);
    let xml = String::from_utf8(fixtures::part(&base, "word/document.xml")).unwrap()
        .replace("Hello café 👩‍💻", "Text")
        .replace("<w:sectPr>", r#"<w:sectPr><w:pgMar w:left="1440" w:right="1440" w:top="1440" w:bottom="1440"/>"#)
        .replace("<w:p>", r#"<w:p><w:pPr><w:spacing w:after="0" w:line="400" w:lineRule="exact"/></w:pPr>"#);
    let bytes = fixtures::with_part(&base, "word/document.xml", xml.as_bytes());
    let mut session = OfficeEngine::default().open(bytes, "explicit.docx").unwrap();
    let blocks = session.read_blocks(0, 2).unwrap();
    let mut tops = Vec::new();
    for block in blocks {
        let selection = Selection {
            anchor: Position { paragraph: block.id.clone(), utf8_offset: 0 },
            focus: Position { paragraph: block.id, utf8_offset: block.text.len() as u32 },
        };
        let state = session.surface(Revision(0), SurfaceRequest::Selection {
            selection: Some(selection),
        }).unwrap();
        assert_eq!(state.selected_text, block.text);
        assert_eq!(state.highlights[0].x, 72.);
        tops.push(state.highlights[0].y);
    }
    assert_eq!(tops[1] - tops[0], 20.);
}
