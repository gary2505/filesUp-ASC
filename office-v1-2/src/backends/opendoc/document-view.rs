use super::OpenDocBackend;
use crate::*;
use casual_doc_model::{
    NodeId as NativeId,
    v1::{BlockNode, InlineNode, Paragraph, node_plain_text},
};

impl OpenDocBackend {
    pub(super) fn public_id(&self, id: NativeId) -> NodeId {
        self.public_ids
            .get(&id)
            .cloned()
            .unwrap_or_else(|| NodeId(format!("unmapped-{id}")))
    }
    pub(super) fn sync_ids(&mut self) {
        // CRITICAL for future agents: retain deleted IDs for undo/redo. Both
        // indexes grow together under the existing session identity budget.
        let nodes: Vec<_> = self.body_entries().iter().map(|(p, _)| p.id).collect();
        for node in nodes {
            if !self.public_ids.contains_key(&node) {
                self.next_id += 1;
                let id = NodeId(format!("paragraph-{}", self.next_id));
                self.ids.insert(id.clone(), node);
                self.public_ids.insert(node, id);
            }
        }
    }
    pub(super) fn body_entries(&self) -> Vec<(&Paragraph, usize)> {
        body_entries(self.artifact.document.body())
    }
    pub(super) fn views(&self) -> Vec<ParagraphView> {
        self.body_entries()
            .into_iter()
            .map(|(p, _)| self.paragraph_view(p))
            .collect()
    }
    pub(super) fn paragraph_view(&self, p: &Paragraph) -> ParagraphView {
        #[cfg(feature = "page-rendering")]
        let cascade = casual_doc_layout::cascade::StyleCascade::new(self.artifact.document.definitions());
        let runs = p
            .inlines
            .iter()
            .filter_map(|inline| {
                let InlineNode::Run(run) = inline else {
                    return None;
                };
                #[cfg(feature = "page-rendering")]
                let properties = cascade.resolve_run(cascade.paragraph_style(&p.properties), &run.properties);
                #[cfg(not(feature = "page-rendering"))]
                let properties = &run.properties;
                Some(TextRun {
                    effective_bold: properties.bold.unwrap_or(false),
                    // Match the layout engine’s 11 pt default when no size is specified.
                    size_half_points: Some(properties.size_half_points.unwrap_or(22)),
                    text: run.text.clone(),
                    format: InlineFormat {
                        bold: run.properties.bold,
                        italic: run.properties.italic,
                    },
                })
            })
            .collect();
        let id = self.public_id(p.id);
        let can_preserve_text_edit = self
            .original_indices
            .get(&p.id)
            .and_then(|index| {
                self.source_paragraphs
                    .get(*index)
                    .map(|s| (s, &self.originals[*index]))
            })
            .is_some_and(|(s, original)| {
                s.text == original.text && s.mapping.as_ref().is_some_and(|m| m.available())
            });
        ParagraphView {
            id,
            text: node_plain_text(&p.inlines),
            runs,
            style_id: p
                .properties
                .style_ref
                .and_then(|id| self.artifact.document.definitions().styles.get(&id))
                .and_then(|style| style.name.clone()),
            can_preserve_text_edit,
        }
    }
}

pub(super) fn body_entries(blocks: &[BlockNode]) -> Vec<(&Paragraph, usize)> {
    fn walk<'a>(
        blocks: &'a [BlockNode],
        container: usize,
        next: &mut usize,
        out: &mut Vec<(&'a Paragraph, usize)>,
    ) {
        for block in blocks {
            match block {
                BlockNode::Paragraph(p) => out.push((p, container)),
                BlockNode::Table(table) => {
                    for row in &table.rows {
                        for cell in &row.cells {
                            *next += 1;
                            walk(&cell.blocks, *next, next, out);
                        }
                    }
                }
                BlockNode::Sdt(sdt) => {
                    *next += 1;
                    walk(&sdt.blocks, *next, next, out);
                }
                BlockNode::AltChunk(_) => {}
            }
        }
    }
    let mut out = Vec::new();
    walk(blocks, 0, &mut 0, &mut out);
    out
}
