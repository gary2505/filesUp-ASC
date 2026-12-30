#![cfg(feature = "page-rendering")]
#[path = "support/fixture-builder.rs"]
mod fixtures;
use filesup_office::*;

#[test]
fn odt_thumbnail_actions() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("pages.odt");
    let base = fixtures::odt(false);
    let xml = String::from_utf8(fixtures::part(&base, "content.xml")).unwrap();
    let lines = (0..180)
        .map(|i| format!("<text:p>line{i} café</text:p>"))
        .collect::<String>();
    let xml = xml.replace(
        "<text:p>Hello café 👩‍💻</text:p><text:p>Keep me</text:p>",
        &lines,
    );
    std::fs::write(
        &path,
        fixtures::with_part(&base, "content.xml", xml.as_bytes()),
    )
    .unwrap();
    let engine = OfficeEngine::default();
    let mut doc = engine.open_path(&path).unwrap();
    let rev = doc.info().revision;
    let count = doc.layout(rev).unwrap().len();
    assert!(count >= 3);
    let read = |s: &OfficeSession| {
        s.read_blocks(0, 200)
            .unwrap()
            .into_iter()
            .map(|p| p.text)
            .collect::<Vec<_>>()
    };
    let original = read(&doc);
    assert_eq!(original.len(), 180);
    assert!(doc.split_odt(rev, 0).is_err());
    let paths = doc.split_odt(rev, 1).unwrap();
    let left = read(&engine.open_path(&paths[0]).unwrap());
    let right = read(&engine.open_path(&paths[1]).unwrap());
    assert!(!left.is_empty() && !right.is_empty());
    assert_eq!([left.clone(), right].concat(), original);
    assert!(doc.split_odt(rev, 1).is_err());
    assert_eq!(read(&doc), original);
    let pages = vec![count - 1, 0];
    let cut = doc
        .surface(
            rev,
            SurfaceRequest::PageText {
                pages: pages.clone(),
            },
        )
        .unwrap()
        .selected_text;
    assert!(cut.starts_with(&left.join("\n")) && cut.ends_with("line179 café"));
    let edit = |s: &mut OfficeSession, command, id: &str| {
        s.apply(EditRequest {
            expected_revision: s.info().revision,
            command,
            operation_id: id.into(),
        })
        .unwrap()
    };
    edit(&mut doc, EditCommand::DeletePages { pages }, "delete");
    assert_eq!(doc.layout(doc.info().revision).unwrap().len(), count - 2);
    assert_eq!(read(&doc)[0], original[left.len()]);
    edit(&mut doc, EditCommand::Undo, "undo");
    assert_eq!(read(&doc), original);
    assert_eq!(doc.layout(doc.info().revision).unwrap().len(), count);
    edit(
        &mut doc,
        EditCommand::DeletePages {
            pages: (0..count).collect(),
        },
        "all",
    );
    assert_eq!(read(&doc), vec![""]);
}

#[test]
fn split_and_delete_inside_unicode_paragraph() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("wrapped.odt");
    let base = fixtures::odt(false);
    let xml = String::from_utf8(fixtures::part(&base, "content.xml")).unwrap();
    let text = (0..2000)
        .map(|i| format!("café{i}"))
        .collect::<Vec<_>>()
        .join(" ");
    let xml = xml.replace("Hello café 👩‍💻</text:p><text:p>Keep me", &text);
    std::fs::write(
        &path,
        fixtures::with_part(&base, "content.xml", xml.as_bytes()),
    )
    .unwrap();
    let engine = OfficeEngine::default();
    let mut doc = engine.open_path(&path).unwrap();
    let rev = doc.info().revision;
    assert!(doc.layout(rev).unwrap().len() > 2);
    let [a, b] = doc.split_odt(rev, 1).unwrap().map(|p| {
        engine.open_path(p).unwrap().read_blocks(0, 1).unwrap()[0]
            .text
            .clone()
    });
    assert_eq!(format!("{a}{b}"), text);
    let selected = doc
        .surface(rev, SurfaceRequest::PageText { pages: vec![1] })
        .unwrap()
        .selected_text;
    assert!(b.starts_with(&selected) && !selected.is_empty());
    doc.apply(EditRequest {
        expected_revision: rev,
        operation_id: "delete".into(),
        command: EditCommand::DeletePages { pages: vec![1] },
    })
    .unwrap();
    assert_eq!(
        doc.read_blocks(0, 1).unwrap()[0].text,
        format!("{a}{}", &b[selected.len()..])
    );
}

#[test]
fn rich_page_clipboard_and_original_save() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("rich.odt");
    let base = fixtures::complex("odt");
    let xml = String::from_utf8(fixtures::part(&base,"content.xml")).unwrap()
        .replace("<office:body>",r#"<office:automatic-styles xmlns:style="urn:oasis:names:tc:opendocument:xmlns:style:1.0" xmlns:fo="urn:oasis:names:tc:opendocument:xmlns:xsl-fo-compatible:1.0"><style:style style:name="Heading" style:family="paragraph"><style:paragraph-properties fo:break-before="page"/><style:text-properties fo:font-weight="bold"/></style:style></office:automatic-styles><office:body>"#)
        .replace("<office:text>",r#"<office:text><text:p>First</text:p><text:p text:style-name="Heading">Second</text:p>"#)
        .replace("</office:text>",r#"<text:p text:style-name="Heading">Third</text:p></office:text>"#);
    std::fs::write(
        &path,
        fixtures::with_part(&base, "content.xml", xml.as_bytes()),
    )
    .unwrap();
    let engine = OfficeEngine::default();
    let mut doc = engine.open_path(&path).unwrap();
    let count = |s: &mut OfficeSession| s.layout(s.info().revision).unwrap().len();
    let save = |s: &mut OfficeSession| {
        s.save(
            &SaveRequest {
                expected_revision: s.info().revision,
                format: OfficeFormat::Odt,
                policy: SavePolicy::PreserveWhenSafe,
                destination: Some(path.to_string_lossy().into_owned()),
            },
            None,
        )
        .unwrap()
    };
    let edit = |s: &mut OfficeSession, command| {
        s.apply(EditRequest {
            expected_revision: s.info().revision,
            command,
            operation_id: format!("{:?}", s.info().revision),
        })
        .unwrap()
    };
    let copy = |s: &mut OfficeSession, cut| {
        s.surface(
            s.info().revision,
            SurfaceRequest::CopyPages {
                pages: vec![1],
                cut,
            },
        )
        .unwrap()
    };
    assert_eq!(count(&mut doc), 3);
    copy(&mut doc, false);
    edit(
        &mut doc,
        EditCommand::PastePages {
            page: 2,
            after: true,
        },
    );
    assert_eq!(count(&mut doc), 4);
    edit(
        &mut doc,
        EditCommand::PastePages {
            page: 1,
            after: false,
        },
    );
    assert_eq!(count(&mut doc), 5);
    save(&mut doc);
    let bytes = std::fs::read(&path).unwrap();
    let xml = String::from_utf8(fixtures::part(&bytes, "content.xml")).unwrap();
    assert_eq!(xml.matches("table:name=\"Regression\"").count(), 1);
    assert_eq!(xml.matches("draw:name=\"Preserved image\"").count(), 1);
    let second = engine
        .open_path(&path)
        .unwrap()
        .read_blocks(0, 100)
        .unwrap()
        .into_iter()
        .filter(|p| p.text == "Second")
        .collect::<Vec<_>>();
    assert_eq!(second.len(), 3);
    assert!(
        second
            .iter()
            .all(|p| p.runs.iter().any(|r| r.effective_bold))
    );
    for marker in ["Table sentinel", "Pictures/test.png", "Second", "opaque"] {
        assert_eq!(xml.matches(marker).count(), 3, "{marker}");
    }
    assert_eq!(
        fixtures::part(&bytes, "Pictures/test.png"),
        fixtures::part(&base, "Pictures/test.png")
    );
    assert_eq!(count(&mut engine.open_path(&path).unwrap()), 5);
    edit(&mut doc, EditCommand::Undo);
    edit(&mut doc, EditCommand::Undo);
    assert_eq!(count(&mut doc), 3);
    copy(&mut doc, true);
    assert_eq!(count(&mut doc), 3);
    edit(
        &mut doc,
        EditCommand::PastePages {
            page: 2,
            after: true,
        },
    );
    assert_eq!(count(&mut doc), 3);
    assert_eq!(doc.read_blocks(0, 100).unwrap()[1].text, "Third");
    edit(&mut doc, EditCommand::Undo);
    doc.surface(
        doc.info().revision,
        SurfaceRequest::CopyPages {
            pages: vec![2, 0],
            cut: true,
        },
    )
    .unwrap();
    edit(
        &mut doc,
        EditCommand::PastePages {
            page: 1,
            after: true,
        },
    );
    assert_eq!(count(&mut doc), 3);
    let moved = doc.read_blocks(0, 100).unwrap();
    assert_eq!(moved[0].text, "Second");
    assert_eq!(moved[moved.len() - 2].text, "First");
    assert_eq!(moved.last().unwrap().text, "Third");
    edit(&mut doc, EditCommand::Undo);
    edit(&mut doc, EditCommand::DeletePages { pages: vec![1] });
    assert_eq!(count(&mut doc), 2);
    save(&mut doc);
    let mut reopened = engine.open_path(&path).unwrap();
    assert_eq!(count(&mut reopened), 2);
    let text: Vec<_> = reopened
        .read_blocks(0, 100)
        .unwrap()
        .into_iter()
        .map(|p| p.text)
        .collect();
    assert_eq!(text, ["First", "Third"]);
}
