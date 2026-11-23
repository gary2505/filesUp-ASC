use super::OpenDocBackend;
use crate::*;
use casual_doc_layout::{
    compose::compose_page,
    document_layout::paginate_document_view_after_edit,
    flow::ReviewView,
    incremental::{DirtySet, GalleyCache},
    page::PaginatedLayout,
    shape::ParleyShaper,
};
use casual_doc_render::{GlyphSource, MediaSource, RegistryFontSource, Surface, render};

fn supports_vector_preview(scene: &casual_doc_layout::display::DisplayList, fonts: &RegistryFontSource) -> bool {
    use casual_doc_layout::display::PaintItem;
    let mut checked = std::collections::BTreeSet::new();
    scene.items.iter().all(|item| match item {
        PaintItem::Glyphs { run } => {
            if !run.decoration.effects.is_empty() { return false; }
            if !checked.insert(run.font.0) { return true; }
            let Some(bytes) = fonts.font_data(run.font) else { return false; };
            // SVG currently omits color glyphs and glyph ink effects. Preserve
            // those pages on the full-fidelity renderer instead of flashing tofu.
            if bytes.starts_with(b"ttcf") { return false; }
            let Some(count) = bytes.get(4..6) else { return false; };
            (0..u16::from_be_bytes([count[0], count[1]]) as usize).all(|index| {
                let tag = bytes.get(12 + index * 16..16 + index * 16);
                !matches!(tag, Some(b"COLR" | b"CBDT" | b"sbix" | b"EBDT"))
            })
        }
        PaintItem::Shape { head_end, tail_end, .. } => head_end.is_none() && tail_end.is_none(),
        _ => true,
    })
}

// Rendering, hit-testing and navigation share this OpenDoc layout cache.
// ImportArtifact remains the only owner of the document model.
pub(super) struct NativePageLayout {
    pub layout: PaginatedLayout,
    shaper: ParleyShaper,
    cache: GalleyCache,
    pub dirty: DirtySet,
    pub changed_pages: std::collections::BTreeSet<usize>,
}

struct Media<'a>(&'a std::collections::BTreeMap<String, Vec<u8>>);
impl MediaSource for Media<'_> {
    fn media_bytes(&self, media: &str) -> Option<&[u8]> {
        self.0.get(media).map(Vec::as_slice)
    }
}

impl OpenDocBackend {
    pub(super) fn ensure_layout(&mut self) -> OfficeResult<()> {
        if self.viewer.is_none() {
            let current_text = self.views().iter().map(|p| p.text.len()).sum::<usize>();
            let original_text = self.originals.iter().map(|p| p.text.len()).sum::<usize>();
            let source_text = self.source.as_ref().map(|s| s.xml_text_bytes).unwrap_or(original_text);
            if source_text.saturating_sub(original_text).saturating_add(current_text) > 512 * 1024
                || self.artifact.document.node_ids().len() > 50_000 {
                return Err(OfficeError::limit("Document exceeds the native page layout budget; Source mode remains available"));
            }
            let shaper = ParleyShaper::without_system_fonts();
            drop(casual_doc_layout::font_registry::register_embedded_fonts(
                &shaper, &self.artifact.document,
                |part| self.artifact.resources.as_map().get(part).map(Vec::as_slice),
            ));
            self.viewer = Some(NativePageLayout {
                layout: PaginatedLayout { pages: Vec::new() },
                shaper,
                cache: GalleyCache::default(),
                dirty: DirtySet::everything(),
                changed_pages: std::collections::BTreeSet::new(),
            });
        }
        let viewer = self.viewer.as_mut().unwrap();
        if !viewer.dirty.is_empty() {
            let previous_count = viewer.layout.pages.len();
            let previous = std::mem::replace(&mut viewer.layout, PaginatedLayout { pages: Vec::new() });
            let update = paginate_document_view_after_edit(
                &self.artifact.document, &viewer.shaper, &mut viewer.cache,
                &viewer.dirty, ReviewView::default(), Some(previous),
            );
            // CRITICAL for future agents: keep the paginator's damage range.
            // A document revision does not invalidate every rendered page.
            // When pagination cannot resume, compare its returned old layout.
            if previous_count > 0 {
                if let Some(changed) = update.changed_pages {
                    viewer.changed_pages.extend(changed);
                } else if let Some(previous) = &update.previous {
                    viewer.changed_pages.extend((0..previous.pages.len().max(update.layout.pages.len()))
                        .filter(|index| previous.pages.get(*index) != update.layout.pages.get(*index)));
                } else {
                    viewer.changed_pages.extend(0..previous_count.max(update.layout.pages.len()));
                }
            }
            viewer.layout = update.layout;
            viewer.dirty = DirtySet::complete([]);
        }
        Ok(())
    }

    pub(super) fn layout_pages(&mut self) -> OfficeResult<Vec<PageInfo>> {
        self.ensure_layout()?;
        Ok(self.viewer.as_ref().unwrap().layout.pages.iter().enumerate().map(|(index, page)| PageInfo {
            index,
            width_points: f64::from(page.page_size.width.0) / 20.0,
            height_points: f64::from(page.page_size.height.0) / 20.0,
        }).collect())
    }

    pub(super) fn page_preview(&mut self, page: usize) -> OfficeResult<Option<PagePreview>> {
        self.ensure_layout()?;
        let viewer = self.viewer.as_ref().unwrap();
        let native = viewer.layout.pages.get(page)
            .ok_or_else(|| OfficeError::new(ErrorCode::InvalidPosition, "No such page"))?;
        let registry = viewer.shaper.registry();
        let fonts = RegistryFontSource::new(&registry);
        let scene = compose_page(native);
        if !supports_vector_preview(&scene, &fonts) { return Ok(None); }
        let background = self.artifact.document.background().map(|c| [c.r, c.g, c.b]).unwrap_or([255; 3]);
        let svg = casual_doc_render::svg::render_svg(
            &scene, native.page_size.width, native.page_size.height, background,
            &fonts, &Media(self.artifact.resources.as_map()),
            &casual_doc_render::svg::NoSvgText,
        );
        Ok(Some(PagePreview { revision: Revision(0), page, svg, pages: self.layout_pages()? }))
    }

    pub(super) fn prepare_page_render(&mut self, page: usize, dpi: f32) -> OfficeResult<Box<dyn FnOnce() -> OfficeResult<Vec<u8>> + Send>> {
        self.ensure_layout()?;
        let viewer = self.viewer.as_ref().unwrap();
        let page = viewer.layout.pages.get(page)
            .ok_or_else(|| OfficeError::new(ErrorCode::InvalidPosition, "No such page"))?;
        let width = page.page_size.width.to_device_px(dpi).ceil().max(1.0) as u32;
        let height = page.page_size.height.to_device_px(dpi).ceil().max(1.0) as u32;
        if u64::from(width) * u64::from(height) > 8_000_000 {
            return Err(OfficeError::limit("Page exceeds the raster pixel budget"));
        }
        let background = self.artifact.document.background().map(|c| [c.r, c.g, c.b]).unwrap_or([255; 3]);
        let registry = viewer.shaper.registry();
        let fonts = RegistryFontSource::new(&registry);
        let scene = compose_page(page);
        let mut media = std::collections::BTreeMap::new();
        for item in &scene.items {
            if let casual_doc_layout::display::PaintItem::Image { media: key, .. } = item {
                if !media.contains_key(key) {
                    if let Some(bytes) = self.artifact.resources.as_map().get(key) { media.insert(key.clone(), bytes.clone()); }
                }
            }
        }
        // CRITICAL for future agents: the snapshot owns only this page's resources.
        // Rasterization and PNG encoding must run AFTER the session lock is released.
        Ok(Box::new(move || {
            let mut surface = Surface::with_background(width, height, background)
                .map_err(|e| super::source_package::invalid(format!("{e:?}")))?;
            render(&scene, &mut surface, dpi, &fonts, &Media(&media));
            surface.encode_png().map_err(|e| super::source_package::invalid(format!("{e:?}")))
        }))
    }
}
