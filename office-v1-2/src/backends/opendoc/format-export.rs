use super::{OpenDocBackend, document_view, docx_text, encode, source_xml};
use crate::backend_port::BackendExport;
use crate::*;
use casual_doc_io::{
    CompatibilityEntry, ExportMode, ExportRequest, FormatId, ModelOutcome, builtin_registry,
};
use casual_doc_model::v1::{BlockNode, node_plain_text};

impl OpenDocBackend {
    pub(super) fn export_document(
        &self,
        format: OfficeFormat,
        policy: SavePolicy,
    ) -> OfficeResult<BackendExport> {
        if policy == SavePolicy::PreserveWhenSafe {
            if format != self.format {
                return Err(risk(
                    "Cross-format conversion requires explicit Semantic export",
                ));
            }
            return self.preserving_export();
        }
        let mut findings = vec![Finding::new(
            "semantic-regeneration",
            FindingKind::KnownLoss,
            "Regenerating this copy rebuilds the document. Unsupported content or formatting may change or be left out.",
        )];
        findings.extend(
            self.artifact
                .report
                .entries
                .iter()
                .filter_map(compatibility_loss),
        );
        if self.source.as_ref().is_some_and(|source| source.signed) {
            findings.push(Finding::new(
                "signed-package",
                FindingKind::KnownLoss,
                "The original document’s digital signatures will not carry over to the copy.",
            ));
        }
        if self.format == OfficeFormat::Doc {
            findings.push(Finding::new("doc-formatting-omitted", FindingKind::KnownLoss,
                "The current DOC adapter maps text only; original formatting, objects and advanced structures are omitted"));
        }
        if format == OfficeFormat::Doc {
            findings.push(Finding::new("doc-writer-text-only", FindingKind::KnownLoss,
                "DOC export currently writes text only; formatting, tables, images, comments and other structures are omitted"));
            #[cfg(feature = "legacy-doc")]
            {
                return Ok(BackendExport {
                    current_findings: None,
                    bytes: super::legacy_doc_adapter::export(&self.artifact.document)?,
                    findings,
                });
            }
            #[cfg(not(feature = "legacy-doc"))]
            {
                return Err(OfficeError::new(
                    ErrorCode::UnsupportedFormat,
                    "DOC writer feature is not enabled",
                ));
            }
        }
        self.semantic_export(&self.artifact.document, format, findings)
    }

    pub(super) fn semantic_export(&self, document: &casual_doc_model::v1::Document, format: OfficeFormat, mut findings: Vec<Finding>) -> OfficeResult<BackendExport> {
        let format_id = FormatId::new(match format {
            OfficeFormat::Docx => casual_doc_io::formats::DOCX,
            OfficeFormat::Odt => casual_doc_io::formats::ODT,
            OfficeFormat::Doc => unreachable!(),
        })
        .map_err(super::source_package::invalid)?;
        let output = builtin_registry()
            .export(
                &format_id,
                ExportRequest {
                    document,
                    resources: &self.artifact.resources,
                    source: None,
                    source_unchanged: false,
                    mode: ExportMode::Semantic,
                },
            )
            .map_err(super::source_package::invalid)?;
        findings.extend(output.report.entries.iter().filter_map(compatibility_loss));
        Ok(BackendExport {
            current_findings: None,
            bytes: output.bytes,
            findings,
        })
    }

    fn preserving_export(&self) -> OfficeResult<BackendExport> {
        let source = self.source.as_ref().ok_or_else(|| risk("Edited binary DOC preserving save is not verified; use authorized Semantic Save As"))?;
        if source.signed {
            return Err(risk("Cannot preserve signatures after editing"));
        }
        if self.format == OfficeFormat::Docx {
            return self.preserving_docx_export(source);
        }
        let other_blocks = self
            .artifact
            .document
            .body()
            .iter()
            .filter(|block| !matches!(block, BlockNode::Paragraph(_)))
            .map(|block| encode(block).map(|bytes| blake3::hash(&bytes)))
            .collect::<OfficeResult<Vec<_>>>()?;
        if other_blocks != self.original_other_blocks {
            return Err(risk(
                "Edited table or content-control text requires a reviewed Save As; source-preserving save cannot cover these changes",
            ));
        }
        let current: Vec<_> = self
            .artifact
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
            .collect();
        if current.len() != self.originals.len()
            || self.source_paragraphs.len() != self.originals.len()
        {
            return Err(risk(
                "Source mappings do not cover the changed paragraph structure",
            ));
        }
        let mut replacements = Vec::new();
        for (index, ((paragraph, original), span)) in current
            .iter()
            .zip(&self.originals)
            .zip(&self.source_paragraphs)
            .enumerate()
        {
            if paragraph.id != original.id {
                return Err(risk(
                    "Paragraph order/identity changed; source-preserving structural save is not verified",
                ));
            }
            if encode(*paragraph)? == original.fingerprint {
                continue;
            }
            let text = node_plain_text(&paragraph.inlines);
            let refusal = |reason: &str| paragraph_risk(index, &text, reason);
            if original.text != span.text {
                return Err(refusal("The original XML text differs from the imported paragraph"));
            }
            if encode(&paragraph.properties)? != original.properties {
                return Err(refusal("Paragraph formatting changed"));
            }
            let mapping = span.mapping.as_ref()
                .ok_or_else(|| refusal("No editable XML text range was found"))?;
            replacements.extend(mapping.odt_patches(&text)
                .map_err(|error| refusal(&error.message))?);
        }
        let bytes = source_xml::replace(source, &replacements)?;
        if bytes.len() > self.options.max_input_bytes {
            return Err(OfficeError::limit("Saved package exceeds the input budget"));
        }
        // Re-admit output before returning it; unknown XML is never sent through an exporter.
        let checked = super::source_package::SourcePackage::open(&bytes, &self.options)?;
        super::source_package::parse_xml(&checked.parts[&checked.main_part], &self.options)?;
        let projection = super::odt_import::projection(&checked, &self.options)?;
        let mut reopened = builtin_registry()
            .import(
                casual_doc_io::DetectionRequest {
                    bytes: projection.as_ref().map_or(bytes.as_slice(), |p| p.bytes.as_slice()),
                    selection: casual_doc_io::FormatSelection::Auto,
                    file_name_hint: Some("validated.odt"),
                    mime_hint: None,
                },
                true,
            )
            .map_err(super::source_package::invalid)?;
        let actual = document_view::body_entries(reopened.document.body());
        let expected = self.body_entries();
        if !reopened.recovery.is_empty() || actual.len() != expected.len() {
            return Err(risk("ODT output could not be reopened with the original structure"));
        }
        for (index, ((expected, _), (actual, _))) in expected.iter().zip(actual).enumerate() {
            if node_plain_text(&expected.inlines) != node_plain_text(&actual.inlines)
                || (expected.inlines.iter().all(|n| matches!(n, casual_doc_model::v1::InlineNode::Run(_)))
                    && docx_text::semantic(&expected.inlines)? != docx_text::semantic(&actual.inlines)?)
            {
                return Err(paragraph_risk(index, &node_plain_text(&expected.inlines),
                    "Reopening the saved XML changed the paragraph text or formatting"));
            }
        }
        let findings = vec![
            Finding::new(
                "source-package-preserved",
                FindingKind::Preserved,
                "All unrelated package parts and XML bytes are retained; only verified plain text spans change",
            ),
            Finding::new(
                "text-spans-updated",
                FindingKind::Regenerated,
                format!("{} source text spans updated", replacements.len()),
            ),
        ];
        if let Some(projected) = projection {
            reopened.report.entries.extend(projected.findings);
        }
        Ok(BackendExport {
            bytes,
            findings,
            current_findings: Some(super::compatibility_findings(&reopened)),
        })
    }

    fn preserving_docx_export(
        &self,
        source: &super::source_package::SourcePackage,
    ) -> OfficeResult<BackendExport> {
        if docx_text::structure(self.artifact.document.body())? != self.original_structure {
            return Err(risk(
                "Paragraph/table structure, paragraph properties or section boundaries changed; no verified source-preserving structural transformation is available",
            ));
        }
        let current = self.body_entries();
        if current.len() != self.originals.len() || current.len() != self.source_paragraphs.len() {
            return Err(risk(
                "Source mappings do not cover the current document structure",
            ));
        }
        let original_xml = &source.parts[&source.main_part];
        let mut patches = Vec::new();
        for (((paragraph, _), original), span) in current
            .iter()
            .zip(&self.originals)
            .zip(&self.source_paragraphs)
        {
            if paragraph.id != original.id {
                return Err(risk("Source paragraph identity/order changed"));
            }
            if encode(*paragraph)? == original.fingerprint {
                continue;
            }
            if span.text != original.text {
                return Err(risk(
                    "Native text does not match the verified source paragraph",
                ));
            }
            let mapping = span
                .mapping
                .as_ref()
                .ok_or_else(|| risk("Missing DOCX source-node mapping"))?;
            patches.extend(mapping.patches(original_xml, &node_plain_text(&paragraph.inlines))?);
        }
        patches.sort_by_key(|(range, _)| range.start);
        if patches.windows(2).any(|p| p[0].0.end > p[1].0.start)
            || patches
                .iter()
                .any(|(r, _)| r.start > r.end || r.end > original_xml.len())
        {
            return Err(risk("Overlapping or invalid source-node patch boundaries"));
        }
        let changed = patches.len();
        let mut xml = original_xml.clone();
        for (range, bytes) in patches.into_iter().rev() {
            xml.splice(range, bytes);
        }
        let bytes = source.replace_main(&xml)?;
        if bytes.len() > self.options.max_input_bytes {
            return Err(OfficeError::limit("Saved package exceeds the input budget"));
        }
        source.validate_replacement(&bytes, &xml, &self.options)?;
        // CRITICAL for future agents: parseability alone does not verify a text
        // edit. Reimport and compare native text/formatting before atomic commit.
        let reopened = builtin_registry()
            .import(
                casual_doc_io::DetectionRequest {
                    bytes: &bytes,
                    selection: casual_doc_io::FormatSelection::Auto,
                    file_name_hint: Some("validated.docx"),
                    mime_hint: None,
                },
                true,
            )
            .map_err(super::source_package::invalid)?;
        let actual = document_view::body_entries(reopened.document.body());
        if !reopened.recovery.is_empty() || actual.len() != current.len() {
            return Err(OfficeError::invalid(
                "Preservation validation failed: output cannot be reopened without recovery",
            ));
        }
        for ((expected, _), (actual, _)) in current.iter().zip(actual) {
            if docx_text::semantic(*expected)? != docx_text::semantic(actual)? {
                return Err(risk(
                    "Preservation validation failed: saved text/formatting differs from the native edit; the original is unchanged",
                ));
            }
        }
        Ok(BackendExport {
            current_findings: None,
            bytes,
            findings: vec![
                Finding::new(
                    "source-package-preserved",
                    FindingKind::Preserved,
                    "Verified package inventory, unrelated part bytes and reopened text/formatting; unrelated XML markup is retained",
                ),
                Finding::new(
                    "text-spans-updated",
                    FindingKind::Regenerated,
                    format!("{changed} source text nodes updated"),
                ),
            ],
        })
    }
}

fn compatibility_loss(entry: &CompatibilityEntry) -> Option<Finding> {
    let impact = match entry.model_outcome {
        ModelOutcome::Mapped => return None,
        ModelOutcome::Degraded => "Some details may change in the copy.",
        ModelOutcome::Omitted => "This feature is left out of the copy.",
    };
    let name = match entry.feature.as_str() {
        "docx.rsid" => "Word editing session IDs",
        "docx.watermark" => "Watermark",
        "docx.font.embedded.unreadable-part" => "Embedded font",
        "docx.media.unreadable-part" => "Embedded image or media",
        "docx.export.stale.thumbnail" => "Saved document thumbnail",
        "docx.export.stale.styles_with_effects" => "Word styling effects",
        "docx.export.header.unreferenced_dropped" => "Unused page header",
        "docx.export.footer.unreferenced_dropped" => "Unused page footer",
        code if code.starts_with("docx.export.font_program.") => "Embedded font",
        code if code.starts_with("docx.export.media.") => "Embedded image or media",
        code if code.starts_with("docx.export.watermark.") => "Watermark",
        _ => match entry.location.local_name.as_deref() {
            Some("ins" | "del" | "moveFrom" | "moveTo") => "Tracked changes",
            Some("sdt") => "Content control (a form field or reusable section)",
            Some("oMath" | "oMathPara") => "Equation",
            Some("sectPr") => "Section layout",
            Some("pPr") => "Paragraph formatting",
            Some("rPr") => "Text formatting",
            Some("tblPr") => "Table formatting",
            Some(name) => name,
            None => &entry.feature,
        },
    };
    let name = name.replace(['.', '_', '-'], " ");
    let attribute = entry
        .location
        .attribute_name
        .as_ref()
        .map(|attribute| format!(" ({attribute})"))
        .unwrap_or_default();
    Some(Finding {
        code: entry.feature.clone(),
        kind: FindingKind::KnownLoss,
        part: entry.location.part_name.clone(),
        message: format!("{name}{attribute} — {} found. {impact}", entry.occurrences),
    })
}

fn paragraph_risk(index: usize, text: &str, reason: &str) -> OfficeError {
    risk(&format!("Paragraph {}: {}\n{}", index + 1, reason, text))
}

fn risk(message: &str) -> OfficeError {
    OfficeError::new(ErrorCode::PreservationRisk, message)
}
