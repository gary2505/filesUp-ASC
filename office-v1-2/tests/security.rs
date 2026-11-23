#![cfg(feature = "opendoc-backend")]
#[path = "support/fixture-builder.rs"]
mod fixtures;
use filesup_office::*;

#[test]
fn svg_external_resources_are_blocked_even_under_a_png_part_name() {
    let source = fixtures::with_part(&fixtures::complex("docx"), "word/media/test.png",
        br#"<svg xmlns="http://www.w3.org/2000/svg" width="1" height="1"><image href="file:///private.png"/></svg>"#);
    assert!(OfficeEngine::default().open(source, "unsafe.docx").is_err());
}

#[test]
fn malformed_and_traversal_packages_are_rejected_without_panics() {
    for bytes in [
        b"not an office file".to_vec(),
        fixtures::package(&[("../escape.xml", b"bad")]),
        fixtures::package(&[("/absolute.xml", b"bad")]),
        fixtures::package(&[("word\\document.xml", b"bad")]),
    ] {
        assert!(OfficeEngine::default().open(bytes, "bad.docx").is_err());
    }
}

#[test]
fn dtd_entity_input_and_macros_are_rejected() {
    for parts in [
        vec![(
            "content.xml",
            br#"<!DOCTYPE x [<!ENTITY ex SYSTEM "file:///secret">]><x>&ex;</x>"#.as_slice(),
        )],
        vec![("word/vbaProject.bin", b"macro".as_slice())],
    ] {
        assert!(
            OfficeEngine::default()
                .open(fixtures::package(&parts), "bad.docx")
                .is_err()
        );
    }
}

#[test]
fn input_and_expansion_budgets_are_enforced() {
    let options = EngineOptions {
        max_input_bytes: 10,
        ..Default::default()
    };
    assert_eq!(
        OfficeEngine::new(options)
            .unwrap()
            .open(vec![0; 11], "x.docx")
            .err()
            .unwrap()
            .code,
        ErrorCode::ResourceLimit
    );
    let options = EngineOptions {
        max_part_bytes: 100,
        ..Default::default()
    };
    let result = OfficeEngine::new(options)
        .unwrap()
        .open(fixtures::docx(false), "x.docx");
    assert_eq!(result.err().unwrap().code, ErrorCode::ResourceLimit);
}
