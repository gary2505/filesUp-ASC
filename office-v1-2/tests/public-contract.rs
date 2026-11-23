use filesup_office::*;

#[test]
fn contract_serializes_without_backend_specific_names_or_numeric_revisions() {
    let request = EditRequest {
        expected_revision: Revision(u64::MAX),
        operation_id: "own-api".into(),
        command: EditCommand::InsertText {
            at: Position {
                paragraph: NodeId("node-1".into()),
                utf8_offset: 4,
            },
            text: "Hi".into(),
        },
    };
    let json = serde_json::to_string(&request).unwrap();
    assert!(json.contains("\"expectedRevision\":\"18446744073709551615\""));
    assert!(json.contains("\"type\":\"insert-text\""));
    assert!(!json.contains("casual") && !json.contains("opendoc"));
    let decoded: EditRequest = serde_json::from_str(&json).unwrap();
    assert_eq!(decoded.expected_revision, request.expected_revision);
    assert!(
        serde_json::from_str::<EditRequest>(&json.replace("\"utf8Offset\"", "\"upstreamOffset\""))
            .is_err()
    );
}

#[test]
fn public_types_do_not_require_backend_features() {
    let _: fn(EngineOptions) -> OfficeResult<OfficeEngine> = OfficeEngine::new;
    let _: fn(&OfficeSession) -> SessionInfo = OfficeSession::info;
    assert_eq!(API_VERSION, 2);
}
