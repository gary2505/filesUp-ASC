use crate::backend_port::DocumentBackend;
use crate::*;
use std::collections::VecDeque;
use std::path::{Path, PathBuf};
#[cfg(any(feature = "opendoc-backend", test))]
use std::sync::atomic::{AtomicU64, Ordering};

#[cfg(any(feature = "opendoc-backend", test))]
static NEXT_SESSION: AtomicU64 = AtomicU64::new(1);

/// Owns an editable native document. Drop/close releases its complete session.
pub struct OfficeSession {
    backend: Box<dyn DocumentBackend>,
    original: Vec<u8>,
    options: EngineOptions,
    revision: Revision,
    saved_revision: Revision,
    exact_eligible: bool,
    selection: Option<Selection>,
    receipts: VecDeque<(String, String, EditResult)>,
    nonce: u64,
    pub(crate) source_path: Option<PathBuf>,
    source_digest: blake3::Hash,
}

impl OfficeSession {
    #[cfg(any(feature = "opendoc-backend", test))]
    pub(crate) fn new(
        backend: Box<dyn DocumentBackend>,
        original: Vec<u8>,
        options: EngineOptions,
    ) -> Self {
        let source_digest = blake3::hash(&original);
        Self {
            backend,
            original,
            options,
            revision: Revision(0),
            saved_revision: Revision(0),
            exact_eligible: true,
            selection: None,
            receipts: VecDeque::new(),
            nonce: NEXT_SESSION.fetch_add(1, Ordering::Relaxed),
            source_path: None,
            source_digest,
        }
    }

    pub fn info(&self) -> SessionInfo {
        let (can_undo, can_redo) = self.backend.history();
        SessionInfo {
            api_version: API_VERSION,
            format: self.backend.format(),
            revision: self.revision,
            modified: self.revision != self.saved_revision,
            exact_source_eligible: self.exact_eligible,
            can_undo,
            can_redo,
            paragraph_count: self.backend.paragraph_count(),
            capabilities: self.backend.capabilities(),
            findings: self.backend.findings(),
        }
    }

    pub fn read_blocks(&self, offset: usize, limit: usize) -> OfficeResult<Vec<ParagraphView>> {
        if limit > 200 {
            return Err(OfficeError::limit(
                "Read at most 200 paragraphs per request",
            ));
        }
        Ok(self.backend.paragraph_window(offset, limit))
    }

    pub fn read_nodes(&self, ids: &[NodeId]) -> OfficeResult<Vec<ParagraphView>> {
        if ids.len() > 200 {
            return Err(OfficeError::limit("Read at most 200 nodes per request"));
        }
        Ok(self.backend.paragraph_nodes(ids))
    }

    pub fn apply(&mut self, request: EditRequest) -> OfficeResult<EditResult> {
        if request.operation_id.is_empty() || request.operation_id.len() > 128 {
            return Err(OfficeError::new(
                ErrorCode::InvalidCommand,
                "An operation ID of 1–128 bytes is required",
            ));
        }
        let encoded =
            serde_json::to_vec(&request).map_err(|e| OfficeError::invalid(e.to_string()))?;
        let digest = blake3::hash(&encoded).to_hex().to_string();
        if let Some((_, previous, result)) = self
            .receipts
            .iter()
            .find(|(id, _, _)| id == &request.operation_id)
        {
            return if previous == &digest {
                Ok(result.clone())
            } else {
                Err(OfficeError::new(
                    ErrorCode::DuplicateOperation,
                    "Operation ID was reused for another request",
                ))
            };
        }
        self.check_revision(request.expected_revision)?;
        let next = self
            .revision
            .0
            .checked_add(1)
            .ok_or_else(|| OfficeError::limit("Revision counter exhausted"))?;
        self.validate_command(&request.command)?;
        let change = self
            .backend
            .apply(&request.command, self.selection.as_ref())?;
        self.revision = Revision(next);
        self.exact_eligible = false;
        self.selection = change.selection;
        let (can_undo, can_redo) = self.backend.history();
        let result = EditResult {
            revision: self.revision,
            changed_nodes: change.changed_nodes,
            selection: self.selection.clone(),
            can_undo,
            can_redo,
        };
        self.receipts
            .push_back((request.operation_id, digest, result.clone()));
        if self.receipts.len() > 128 {
            self.receipts.pop_front();
        }
        Ok(result)
    }

    fn validate_command(&self, command: &EditCommand) -> OfficeResult<()> {
        let text = match command {
            EditCommand::InsertText { text, .. } | EditCommand::ReplaceRange { text, .. }
            | EditCommand::EditSelection { text, .. } => {
                Some(text)
            }
            _ => None,
        };
        if let Some(text) = text {
            if text.len() > self.options.max_text_bytes
                || text.chars().any(|c| {
                    (c < '\u{20}' && c != '\t' && c != '\n' && c != '\r')
                        || c == '\u{fffe}'
                        || c == '\u{ffff}'
                })
            {
                return Err(OfficeError::new(
                    ErrorCode::InvalidCommand,
                    "Text contains invalid XML characters or exceeds the limit",
                ));
            }
            let total: usize = self.backend.paragraphs().iter().map(|p| p.text.len()).sum();
            if total.saturating_add(text.len()) > self.options.max_text_bytes {
                return Err(OfficeError::limit("Document text budget exceeded"));
            }
        }
        if matches!(command, EditCommand::SplitParagraph { .. })
            && self.backend.paragraphs().len() >= self.options.max_paragraphs
        {
            return Err(OfficeError::limit("Paragraph budget exceeded"));
        }
        if let EditCommand::EditSelection { text, kind, .. } = command {
            let added = if *kind == EditKind::LineBreak { 0 } else { text.replace("\r\n", "\n").replace('\r', "\n").matches('\n').count() };
            if self.backend.paragraphs().len().saturating_add(added) > self.options.max_paragraphs {
                return Err(OfficeError::limit("Paragraph budget exceeded"));
            }
        }
        Ok(())
    }

    pub fn set_selection(&mut self, expected: Revision, selection: Selection) -> OfficeResult<()> {
        self.check_revision(expected)?;
        for position in [&selection.anchor, &selection.focus] {
            let blocks = self.backend.paragraphs();
            let paragraph = blocks
                .iter()
                .find(|p| p.id == position.paragraph)
                .ok_or_else(|| OfficeError::new(ErrorCode::InvalidPosition, "Unknown paragraph"))?;
            if !paragraph
                .text
                .is_char_boundary(position.utf8_offset as usize)
            {
                return Err(OfficeError::new(
                    ErrorCode::InvalidPosition,
                    "Position is not a UTF-8 boundary",
                ));
            }
        }
        self.selection = Some(selection);
        Ok(())
    }

    pub fn assess_save(&self, request: &SaveRequest) -> OfficeResult<SaveAssessment> {
        Ok(self.prepare(request)?.1)
    }

    pub fn save_bytes(
        &self,
        request: &SaveRequest,
        authorization: Option<&SaveAuthorization>,
    ) -> OfficeResult<SaveOutput> {
        let (bytes, assessment) = self.prepare(request)?;
        if !assessment.can_save {
            let mut error = OfficeError::new(
                if request.policy == SavePolicy::ExactIfUnchanged {
                    ErrorCode::ExactSaveUnavailable
                } else {
                    ErrorCode::PreservationRisk
                },
                assessment
                    .findings
                    .iter()
                    .map(|f| f.message.as_str())
                    .collect::<Vec<_>>()
                    .join("; "),
            );
            error.assessment = Some(Box::new(assessment));
            return Err(error);
        }
        let lossy = assessment
            .findings
            .iter()
            .any(|f| f.kind == FindingKind::KnownLoss);
        if let Some(auth) = authorization {
            if auth.assessment_id != assessment.assessment_id {
                return Err(OfficeError::new(
                    ErrorCode::StaleRevision,
                    "Save authorization no longer matches this assessment",
                ));
            }
        }
        if lossy && !authorization.is_some_and(|a| a.accept_known_losses) {
            let mut error = OfficeError::new(
                ErrorCode::AuthorizationRequired,
                "Review and authorize the compatibility losses before export",
            );
            error.assessment = Some(Box::new(assessment));
            return Err(error);
        }
        Ok(SaveOutput {
            bytes: bytes.unwrap_or_default(),
            assessment,
        })
    }

    fn prepare(&self, request: &SaveRequest) -> OfficeResult<(Option<Vec<u8>>, SaveAssessment)> {
        self.check_revision(request.expected_revision)?;
        let (bytes, findings, can_save) = if request.policy == SavePolicy::ExactIfUnchanged {
            if self.exact_eligible && request.format == self.backend.format() {
                (
                    Some(self.original.clone()),
                    vec![Finding::new(
                        "original-bytes",
                        FindingKind::Preserved,
                        "Original package bytes returned unchanged",
                    )],
                    true,
                )
            } else {
                (
                    None,
                    vec![Finding::new(
                        "exact-ineligible",
                        FindingKind::Risk,
                        "Exact export requires matching retained source and no accepted content edit",
                    )],
                    false,
                )
            }
        } else {
            match self.backend.export(request.format, request.policy) {
                Ok(export) => {
                    let safe = !export.findings.iter().any(|f| f.kind == FindingKind::Risk);
                    (Some(export.bytes), export.findings, safe)
                }
                Err(error)
                    if matches!(
                        error.code,
                        ErrorCode::PreservationRisk | ErrorCode::UnsupportedFormat
                    ) =>
                {
                    (
                        None,
                        vec![Finding::new(
                            "save-refused",
                            FindingKind::Risk,
                            error.message,
                        )],
                        false,
                    )
                }
                Err(error) => return Err(error),
            }
        };
        let mut digest = blake3::Hasher::new();
        digest.update(&self.nonce.to_le_bytes());
        digest
            .update(&serde_json::to_vec(request).map_err(|e| OfficeError::invalid(e.to_string()))?);
        digest.update(
            &serde_json::to_vec(&findings).map_err(|e| OfficeError::invalid(e.to_string()))?,
        );
        if let Some(bytes) = &bytes {
            digest.update(bytes);
        }
        Ok((
            bytes,
            SaveAssessment {
                revision: self.revision,
                format: request.format,
                policy: request.policy,
                can_save,
                findings,
                assessment_id: digest.finalize().to_hex().to_string(),
                destination: request.destination.clone(),
            },
        ))
    }

    pub fn save(
        &mut self,
        request: &SaveRequest,
        authorization: Option<&SaveAuthorization>,
    ) -> OfficeResult<SaveResult> {
        let destination = request.destination.as_deref().ok_or_else(|| {
            OfficeError::new(ErrorCode::InvalidCommand, "A save destination is required")
        })?;
        let output = self.save_bytes(request, authorization)?;
        let path = Path::new(destination);
        if !path.extension().is_some_and(|extension| {
            extension
                .to_string_lossy()
                .eq_ignore_ascii_case(request.format.extension())
        }) {
            return Err(OfficeError::new(
                ErrorCode::InvalidCommand,
                "Destination extension must match the selected format",
            ));
        }
        let resolved = path.canonicalize().ok().or_else(|| {
            path.parent()?
                .canonicalize()
                .ok()
                .map(|parent| parent.join(path.file_name().unwrap_or_default()))
        });
        let same_source = self
            .source_path
            .as_ref()
            .is_some_and(|p| Some(p) == resolved.as_ref());
        if same_source && request.policy == SavePolicy::Semantic {
            return Err(OfficeError::new(
                ErrorCode::PreservationRisk,
                "Semantic export requires a separate destination",
            ));
        }
        crate::atomic_save::commit(
            path,
            &output.bytes,
            if same_source {
                Some(self.source_digest)
            } else {
                None
            },
        )
        .map_err(|mut error| {
            error.assessment = Some(Box::new(output.assessment.clone()));
            error
        })?;
        if (same_source || self.source_path.is_none())
            && request.format == self.backend.format()
            && request.policy != SavePolicy::Semantic
        {
            self.source_path = Some(path.canonicalize()?);
            self.source_digest = blake3::hash(&output.bytes);
            self.saved_revision = self.revision;
        }
        Ok(SaveResult {
            path: destination.into(),
            revision: self.revision,
            assessment: output.assessment,
        })
    }

    pub fn layout(&mut self, expected: Revision) -> OfficeResult<Vec<PageInfo>> {
        self.check_revision(expected)?;
        self.backend.pages()
    }
    pub fn surface(&mut self, expected: Revision, request: SurfaceRequest) -> OfficeResult<SurfaceState> {
        self.check_revision(expected)?;
        let mut result = self.backend.surface(&request, self.selection.as_ref())?;
        if let Some(preview) = &mut result.preview { preview.revision = self.revision; }
        if let Some(damage) = &mut result.damage { damage.revision = self.revision; }
        self.selection = result.selection.clone();
        Ok(result)
    }
    pub fn render_page(
        &mut self,
        expected: Revision,
        page: usize,
        dpi: f32,
    ) -> OfficeResult<RenderedPage> {
        self.prepare_render_page(expected, page, dpi)?.render()
    }
    pub fn prepare_render_page(
        &mut self,
        expected: Revision,
        page: usize,
        dpi: f32,
    ) -> OfficeResult<PageRenderJob> {
        self.check_revision(expected)?;
        if !dpi.is_finite() || !(48.0..=144.0).contains(&dpi) {
            return Err(OfficeError::limit("Page DPI must be between 48 and 144"));
        }
        Ok(PageRenderJob {
            render: self.backend.prepare_page(page, dpi)?,
            revision: self.revision,
            page,
        })
    }
    fn check_revision(&self, expected: Revision) -> OfficeResult<()> {
        if expected != self.revision {
            return Err(OfficeError::new(
                ErrorCode::StaleRevision,
                format!(
                    "Expected revision {}, current revision {}",
                    expected.0, self.revision.0
                ),
            ));
        }
        Ok(())
    }
    pub fn close(self) {}
}
