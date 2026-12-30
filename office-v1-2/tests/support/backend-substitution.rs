use crate::backend_port::{BackendChange, BackendExport, DocumentBackend};
use crate::*;

struct ReferenceBackend {
    text: String,
    undo: Vec<String>,
    redo: Vec<String>,
}
impl DocumentBackend for ReferenceBackend {
    fn format(&self) -> OfficeFormat {
        OfficeFormat::Docx
    }
    fn paragraphs(&self) -> Vec<ParagraphView> {
        vec![ParagraphView {
            id: NodeId("paragraph-1".into()),
            text: self.text.clone(),
            runs: vec![],
            style_id: None,
            can_preserve_text_edit: true,
        }]
    }
    fn findings(&self) -> Vec<Finding> {
        vec![]
    }
    fn capabilities(&self) -> Capabilities {
        Capabilities {
            edit_text: true,
            preserving_save: true,
            ..Default::default()
        }
    }
    fn history(&self) -> (bool, bool) {
        (!self.undo.is_empty(), !self.redo.is_empty())
    }
    fn apply(
        &mut self,
        command: &EditCommand,
        selection: Option<&Selection>,
    ) -> OfficeResult<BackendChange> {
        match command {
            EditCommand::InsertText { at, text } => {
                if at.paragraph.0 != "paragraph-1"
                    || !self.text.is_char_boundary(at.utf8_offset as usize)
                {
                    return Err(OfficeError::new(
                        ErrorCode::InvalidPosition,
                        "Invalid test position",
                    ));
                }
                self.undo.push(self.text.clone());
                self.redo.clear();
                self.text.insert_str(at.utf8_offset as usize, text);
            }
            EditCommand::Undo => {
                let previous = self
                    .undo
                    .pop()
                    .ok_or_else(|| OfficeError::new(ErrorCode::NoHistory, "Nothing to undo"))?;
                self.redo.push(std::mem::replace(&mut self.text, previous));
            }
            EditCommand::Redo => {
                let previous = self
                    .redo
                    .pop()
                    .ok_or_else(|| OfficeError::new(ErrorCode::NoHistory, "Nothing to redo"))?;
                self.undo.push(std::mem::replace(&mut self.text, previous));
            }
            _ => {
                return Err(OfficeError::new(
                    ErrorCode::InvalidCommand,
                    "Unsupported by the reference test subset",
                ));
            }
        }
        Ok(BackendChange {
            changed_nodes: vec![NodeId("paragraph-1".into())],
            selection: selection.cloned(),
        })
    }
    fn export(&self, format: OfficeFormat, _: SavePolicy) -> OfficeResult<BackendExport> {
        if format != OfficeFormat::Docx {
            return Err(OfficeError::new(
                ErrorCode::UnsupportedFormat,
                "Test backend supports one format",
            ));
        }
        Ok(BackendExport {
            bytes: self.text.as_bytes().to_vec(),
            findings: vec![],
            current_findings: None,
        })
    }
}

/// The same consumer script runs unchanged with a genuinely different test representation.
fn contract_suite(mut session: OfficeSession) {
    let initial = session.read_blocks(0, 1).unwrap().remove(0);
    assert_eq!(initial.text, "Hello café 👩‍💻");
    let request = EditRequest {
        expected_revision: Revision(0),
        operation_id: "same-consumer".into(),
        command: EditCommand::InsertText {
            at: Position {
                paragraph: initial.id.clone(),
                utf8_offset: initial.text.len() as u32,
            },
            text: "!".into(),
        },
    };
    let receipt = session.apply(request.clone()).unwrap();
    assert_eq!(session.apply(request).unwrap(), receipt);
    assert_eq!(session.info().revision, Revision(1));
    assert_eq!(session.read_blocks(0, 1).unwrap()[0].text, "Hello café 👩‍💻!");
    assert_eq!(
        session
            .apply(EditRequest {
                expected_revision: Revision(0),
                operation_id: "stale".into(),
                command: EditCommand::Undo
            })
            .unwrap_err()
            .code,
        ErrorCode::StaleRevision
    );
    session
        .apply(EditRequest {
            expected_revision: Revision(1),
            operation_id: "undo".into(),
            command: EditCommand::Undo,
        })
        .unwrap();
    assert_eq!(session.read_blocks(0, 1).unwrap()[0].text, initial.text);
    session
        .apply(EditRequest {
            expected_revision: Revision(2),
            operation_id: "redo".into(),
            command: EditCommand::Redo,
        })
        .unwrap();
    assert!(session.read_blocks(0, 1).unwrap()[0].text.ends_with('!'));
    let invalid = session.apply(EditRequest {
        expected_revision: Revision(3),
        operation_id: "bad-unicode".into(),
        command: EditCommand::InsertText {
            at: Position {
                paragraph: initial.id,
                utf8_offset: 10,
            },
            text: "x".into(),
        },
    });
    assert_eq!(invalid.unwrap_err().code, ErrorCode::InvalidPosition);
    assert_eq!(session.info().revision, Revision(3));
    let request = SaveRequest {
        expected_revision: Revision(3),
        format: OfficeFormat::Docx,
        policy: SavePolicy::PreserveWhenSafe,
        destination: None,
    };
    assert!(session.assess_save(&request).unwrap().can_save);
    assert!(!session.save_bytes(&request, None).unwrap().bytes.is_empty());
    assert!(!session.info().exact_source_eligible);
}

#[test]
fn owned_api_runs_without_opendoc_using_an_independent_test_backend() {
    let backend = ReferenceBackend {
        text: "Hello café 👩‍💻".into(),
        undo: vec![],
        redo: vec![],
    };
    contract_suite(OfficeSession::new(
        Box::new(backend),
        vec![],
        EngineOptions::default(),
    ));
}

#[cfg(feature = "opendoc-backend")]
#[path = "fixture-builder.rs"]
mod fixtures;

#[test]
#[cfg(feature = "opendoc-backend")]
fn identical_owned_consumer_runs_with_opendoc_v1() {
    contract_suite(
        OfficeEngine::default()
            .open(fixtures::docx(false), "contract.docx")
            .unwrap(),
    );
}
