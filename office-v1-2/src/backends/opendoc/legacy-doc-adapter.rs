//! Binary DOC is a format adapter, never a second editable document/session.
use crate::*;
use casual_doc_io::{DetectionRequest, FormatSelection, ImportArtifact, builtin_registry};
use casual_doc_model::v1::{BlockNode, Document, node_plain_text};

pub(super) fn import(bytes: &[u8], options: &EngineOptions) -> OfficeResult<ImportArtifact> {
    let parsed = craft_doc_binary::read(bytes).map_err(super::source_package::invalid)?;
    let text = parsed.plain_text(craft_wordmodel::StoryRef::Body);
    drop(parsed); // Format input projection is not retained as an editable model.
    if text.len() > options.max_text_bytes {
        return Err(OfficeError::limit("DOC text budget exceeded"));
    }
    builtin_registry()
        .import(
            DetectionRequest {
                bytes: text.as_bytes(),
                selection: FormatSelection::Auto,
                file_name_hint: Some("doc-projection.txt"),
                mime_hint: Some("text/plain"),
            },
            false,
        )
        .map_err(super::source_package::invalid)
}

pub(super) fn export(document: &Document) -> OfficeResult<Vec<u8>> {
    let text = document
        .body()
        .iter()
        .filter_map(|b| {
            if let BlockNode::Paragraph(p) = b {
                Some(node_plain_text(&p.inlines))
            } else {
                None
            }
        })
        .collect::<Vec<_>>()
        .join("\n");
    let temporary = craft_wordmodel::Document::from_text(&text);
    craft_doc_binary::write(&temporary).map_err(super::source_package::invalid)
}
