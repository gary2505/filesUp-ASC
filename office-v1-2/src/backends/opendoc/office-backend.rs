use crate::backend_port::{BackendChange, BackendExport, DocumentBackend};
use crate::*;
use casual_doc_io::{DetectionRequest, FormatSelection, ImportArtifact, builtin_registry};
use casual_doc_model::{
    IdGenerator, NodeId as NativeId,
    v1::{BlockNode, node_plain_text},
};
use casual_doc_transaction::RevisionLog;
use std::collections::BTreeMap;

#[path = "document-view.rs"]
mod document_view;
#[path = "docx-text.rs"]
mod docx_text;
#[path = "edit-transaction.rs"]
mod edit_transaction;
#[path = "format-export.rs"]
mod format_export;
#[cfg(feature = "legacy-doc")]
#[path = "legacy-doc-adapter.rs"]
mod legacy_doc_adapter;
#[path = "odt-import.rs"]
mod odt_import;
#[cfg(feature = "page-rendering")]
#[path = "page-interaction.rs"]
mod page_interaction;
#[cfg(feature = "page-rendering")]
#[path = "page-actions.rs"]
mod page_actions;
#[cfg(feature = "page-rendering")]
#[path = "page-package.rs"]
mod page_package;
#[cfg(feature = "page-rendering")]
#[path = "page-render.rs"]
mod page_render;
#[path = "source-package.rs"]
mod source_package;
#[path = "source-xml.rs"]
mod source_xml;
#[path = "smart-font.rs"]
mod smart_font;

pub(super) struct OriginalParagraph {
    id: NativeId,
    text: String,
    fingerprint: Vec<u8>,
    properties: Vec<u8>,
}

pub(crate) struct OpenDocBackend {
    #[cfg(feature = "page-rendering")]
    gradients: page_render::gradient::Catalog,
    #[cfg(feature = "page-rendering")]
    snapshot_media: std::collections::BTreeSet<String>,
    artifact: ImportArtifact,
    format: OfficeFormat,
    source: Option<source_package::SourcePackage>,
    source_paragraphs: Vec<source_xml::SourceParagraph>,
    originals: Vec<OriginalParagraph>,
    original_indices: BTreeMap<NativeId, usize>,
    original_other_blocks: Vec<blake3::Hash>,
    original_structure: Vec<u8>,
    ids: BTreeMap<NodeId, NativeId>,
    public_ids: BTreeMap<NativeId, NodeId>,
    next_id: u64,
    allocator: IdGenerator,
    history: RevisionLog,
    transaction_id: u128,
    options: EngineOptions,
    last_edit: Option<(std::time::Instant, Position, EditKind)>,
    smart_font: smart_font::SmartFont,
    #[cfg(feature = "page-rendering")]
    viewer: Option<page_render::NativePageLayout>,
    #[cfg(feature = "page-rendering")]
    pages_state: page_package::PageState,
}

pub(crate) fn open(
    bytes: &[u8],
    name: &str,
    options: &EngineOptions,
) -> OfficeResult<Box<dyn DocumentBackend>> {
    Ok(Box::new(load_document(bytes, name, options)?))
}

fn load_document(bytes: &[u8], name: &str, options: &EngineOptions) -> OfficeResult<OpenDocBackend> {
    #[cfg(feature = "page-rendering")]
    let mut snapshot_media = std::collections::BTreeSet::new();
    let legacy = bytes.starts_with(&[0xd0, 0xcf, 0x11, 0xe0, 0xa1, 0xb1, 0x1a, 0xe1]);
    let (artifact, source, format) = if legacy {
        #[cfg(feature = "legacy-doc")]
        {
            (
                legacy_doc_adapter::import(bytes, options)?,
                None,
                OfficeFormat::Doc,
            )
        }
        #[cfg(not(feature = "legacy-doc"))]
        {
            return Err(OfficeError::new(
                ErrorCode::UnsupportedFormat,
                "Binary DOC support is not enabled",
            ));
        }
    } else {
        if !bytes.starts_with(b"PK") {
            return Err(OfficeError::new(
                ErrorCode::UnsupportedFormat,
                "Expected a DOCX/ODT ZIP package or a Word 97–2003 DOC compound file",
            ));
        }
        let source = source_package::SourcePackage::open(bytes, options)?;
        let projected = odt_import::projection(&source, options)?;
        let mut artifact = builtin_registry()
            .import(
                DetectionRequest {
                    bytes: projected
                        .as_ref()
                        .map(|p| p.bytes.as_slice())
                        .unwrap_or(bytes),
                    selection: FormatSelection::Auto,
                    file_name_hint: Some(name),
                    mime_hint: None,
                },
                true,
            )
            .map_err(source_package::invalid)?;
        if let Some(projected) = projected {
            #[cfg(feature = "page-rendering")]
            for (_, media) in artifact.document.definitions().media.iter() {
                let source = media.relationship_id.strip_prefix("./").unwrap_or(&media.relationship_id);
                if projected.snapshots.contains(source) {
                    snapshot_media.insert(media.part_name.clone());
                }
            }
            artifact.report.entries.extend(projected.findings);
            artifact.report.entries.sort_by(|left, right| {
                left.feature
                    .cmp(&right.feature)
                    .then_with(|| left.location.part_name.cmp(&right.location.part_name))
            });
        }
        if !artifact.recovery.is_empty() {
            return Err(OfficeError::invalid(
                "Repaired source is not admitted for editing",
            ));
        }
        let format = if artifact.format.format.as_str() == casual_doc_io::formats::DOCX {
            OfficeFormat::Docx
        } else if artifact.format.format.as_str() == casual_doc_io::formats::ODT {
            OfficeFormat::Odt
        } else {
            return Err(OfficeError::new(
                ErrorCode::UnsupportedFormat,
                "Only DOCX, ODT and binary DOC are supported",
            ));
        };
        (artifact, Some(source), format)
    };
    let paragraphs: Vec<_> = if format == OfficeFormat::Docx {
        document_view::body_entries(artifact.document.body())
            .into_iter()
            .map(|(p, _)| p)
            .collect()
    } else {
        artifact
            .document
            .body()
            .iter()
            .filter_map(|b| {
                if let BlockNode::Paragraph(p) = b {
                    Some(p)
                } else {
                    None
                }
            })
            .collect()
    };
    let originals = paragraphs
        .iter()
        .map(|p| {
            Ok(OriginalParagraph {
                id: p.id,
                text: node_plain_text(&p.inlines),
                fingerprint: encode(p)?,
                properties: encode(&p.properties)?,
            })
        })
        .collect::<OfficeResult<Vec<_>>>()?;
    if originals.len() > options.max_paragraphs
        || originals.iter().map(|p| p.text.len()).sum::<usize>() > options.max_text_bytes
    {
        return Err(OfficeError::limit(
            "Imported document exceeds paragraph/text budget",
        ));
    }
    let mut source_paragraphs = source
        .as_ref()
        .map(|s| source_xml::inspect(s, format, options))
        .transpose()?
        .unwrap_or_default();
    for (paragraph, source) in paragraphs.iter().zip(&mut source_paragraphs) {
        if let Some(mapping) = &mut source.mapping {
            mapping.bind_styles(&paragraph.inlines);
        }
    }
    let mut allocator = IdGenerator::new(0xf115_0ff1_ce02);
    allocator.reserve_through(
        artifact
            .document
            .highest_counter_in(casual_doc_model::IdSpace::new(allocator.namespace())),
    );
    let original_indices = originals
        .iter()
        .enumerate()
        .map(|(index, paragraph)| (paragraph.id, index))
        .collect();
    let mut backend = OpenDocBackend {
        #[cfg(feature = "page-rendering")]
        gradients: {
            let mut paints = page_render::gradient::Catalog::default();
            if format == OfficeFormat::Odt && let Some(package) = source.as_ref() {
                for (key, bytes) in artifact.resources.as_map() {
                    if key.ends_with(".svg") && !package.parts.contains_key(key) {
                        paints.insert(key, bytes);
                    }
                }
            }
            paints
        },
        #[cfg(feature = "page-rendering")]
        snapshot_media,
        original_structure: docx_text::structure(artifact.document.body())?,
        original_other_blocks: artifact
            .document
            .body()
            .iter()
            .filter(|block| !matches!(block, BlockNode::Paragraph(_)))
            .map(|block| encode(block).map(|bytes| blake3::hash(&bytes)))
            .collect::<OfficeResult<Vec<_>>>()?,
        artifact,
        source,
        format,
        originals,
        original_indices,
        source_paragraphs,
        ids: BTreeMap::new(),
        public_ids: BTreeMap::new(),
        next_id: 0,
        allocator,
        history: RevisionLog::new(options.max_history_groups),
        transaction_id: 0,
        options: options.clone(),
        last_edit: None,
        smart_font: Default::default(),
        #[cfg(feature = "page-rendering")]
        viewer: None,
        #[cfg(feature = "page-rendering")]
        pages_state: Default::default(),
    };
    backend.sync_ids();
    Ok(backend)
}

pub(super) fn encode(value: &impl serde::Serialize) -> OfficeResult<Vec<u8>> {
    serde_json::to_vec(value).map_err(source_package::invalid)
}

fn compatibility_findings(artifact: &ImportArtifact) -> Vec<Finding> {
    artifact.report.entries.iter()
        .filter(|entry| !matches!(entry.model_outcome, casual_doc_io::ModelOutcome::Mapped))
        .map(|entry| Finding {
            code: entry.feature.clone(),
            kind: FindingKind::Unsupported,
            part: entry.location.part_name.clone(),
            message: "Feature is retained in source where possible; native editing/preview may be partial".into(),
        })
        .collect()
}

impl DocumentBackend for OpenDocBackend {
    fn selection_changed(&mut self, previous: Option<&Selection>, next: Option<&Selection>) {
        self.smart_font.selection_changed(previous, next);
    }
    fn format(&self) -> OfficeFormat {
        self.format
    }
    fn paragraphs(&self) -> Vec<ParagraphView> {
        self.views()
    }
    fn paragraph_count(&self) -> usize {
        self.body_entries().len()
    }
    fn paragraph_window(&self, offset: usize, limit: usize) -> Vec<ParagraphView> {
        self.body_entries()
            .into_iter()
            .skip(offset)
            .take(limit)
            .map(|(paragraph, _)| self.paragraph_view(paragraph))
            .collect()
    }
    fn paragraph_nodes(&self, ids: &[NodeId]) -> Vec<ParagraphView> {
        let selected: std::collections::BTreeSet<_> = ids
            .iter()
            .filter_map(|id| self.ids.get(id).copied())
            .collect();
        self.body_entries()
            .into_iter()
            .filter(|(paragraph, _)| selected.contains(&paragraph.id))
            .map(|(paragraph, _)| self.paragraph_view(paragraph))
            .collect()
    }
    fn findings(&self) -> Vec<Finding> {
        let mut findings: Vec<_> = compatibility_findings(&self.artifact);
        if self.format == OfficeFormat::Doc {
            findings.push(Finding::new("doc-text-projection", FindingKind::Unsupported,
            "DOC preview/editing currently projects text only; original-format edited save requires semantic Save As with loss authorization"));
        }
        if self.source.as_ref().is_some_and(|s| s.signed) {
            findings.push(Finding::new(
                "signed-package",
                FindingKind::Risk,
                "Editing a signed package invalidates signatures; preserving save is disabled",
            ));
        }
        if self.format == OfficeFormat::Docx && self.source.as_ref().is_some_and(|s| s.protected) {
            findings.push(Finding::new("security-blocked", FindingKind::Risk, "Enforced Word document/write protection: editing is disabled; exact copies retain the original package"));
        }
        findings
    }
    fn capabilities(&self) -> Capabilities {
        let editable =
            self.format != OfficeFormat::Docx || !self.source.as_ref().is_some_and(|s| s.protected);
        Capabilities {
            edit_text: editable,
            edit_structure: editable,
            inline_format: editable,
            preserving_save: self.source.as_ref().is_some_and(|s| !s.signed),
            semantic_export: true,
            render_pages: cfg!(feature = "page-rendering"),
        }
    }
    fn history(&self) -> (bool, bool) {
        let native = (self.history.undo_target().is_some(), self.history.redo_target().is_some());
        #[cfg(feature = "page-rendering")]
        return (native.0 || !self.pages_state.undo.is_empty(), native.1 || !self.pages_state.redo.is_empty());
        #[cfg(not(feature = "page-rendering"))]
        native
    }
    fn apply(
        &mut self,
        command: &EditCommand,
        selection: Option<&Selection>,
    ) -> OfficeResult<BackendChange> {
        #[cfg(feature = "page-rendering")]
        if let Some(result) = self.page_command(command) { return result; }
        let change = self.apply_command(command, selection)?;
        #[cfg(feature = "page-rendering")]
        self.pages_state.after_edit(command);
        Ok(change)
    }
    fn export(&self, format: OfficeFormat, policy: SavePolicy) -> OfficeResult<BackendExport> {
        self.export_document(format, policy)
    }
    #[cfg(feature = "page-rendering")]
    fn surface(
        &mut self,
        request: &SurfaceRequest,
        selection: Option<&Selection>,
    ) -> OfficeResult<SurfaceState> {
        self.interact(request, selection)
    }
    #[cfg(feature = "page-rendering")]
    fn split_pages(&mut self, page: usize) -> OfficeResult<[Vec<u8>; 2]> {
        self.split_odt(page)
    }
    #[cfg(feature = "page-rendering")]
    fn pages(&mut self) -> OfficeResult<Vec<PageInfo>> {
        self.layout_pages()
    }
    #[cfg(feature = "page-rendering")]
    fn render_page(&mut self, page: usize, dpi: f32) -> OfficeResult<Vec<u8>> {
        self.prepare_page_render(page, dpi)?()
    }
    #[cfg(feature = "page-rendering")]
    fn prepare_page(
        &mut self,
        page: usize,
        dpi: f32,
    ) -> OfficeResult<Box<dyn FnOnce() -> OfficeResult<Vec<u8>> + Send>> {
        self.prepare_page_render(page, dpi)
    }
}
