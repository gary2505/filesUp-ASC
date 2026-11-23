#[test]
fn public_contract_modules_have_no_upstream_type_imports() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    for name in [
        "office-types.rs",
        "office-error.rs",
        "edit-command.rs",
        "save-types.rs",
        "backend-port.rs",
    ] {
        let source = std::fs::read_to_string(root.join(name)).unwrap();
        for forbidden in ["casual_doc_", "craft_wordmodel", "opendoc_viewer"] {
            assert!(
                !source.contains(forbidden),
                "Public/private port boundary leaked {forbidden} in {name}"
            );
        }
    }
}
