use crate::*;

pub(crate) struct BackendChange {
    pub changed_nodes: Vec<NodeId>,
    pub selection: Option<Selection>,
}
pub(crate) struct BackendExport {
    pub bytes: Vec<u8>,
    pub findings: Vec<Finding>,
    pub current_findings: Option<Vec<Finding>>,
}

/// This deliberately small private port contains only FilesUP-owned contracts.
pub(crate) trait DocumentBackend: Send {
    fn format(&self) -> OfficeFormat;
    fn paragraphs(&self) -> Vec<ParagraphView>;
    fn paragraph_count(&self) -> usize { self.paragraphs().len() }
    fn paragraph_window(&self, offset: usize, limit: usize) -> Vec<ParagraphView> {
        self.paragraphs().into_iter().skip(offset).take(limit).collect()
    }
    fn paragraph_nodes(&self, ids: &[NodeId]) -> Vec<ParagraphView> {
        self.paragraphs().into_iter().filter(|paragraph| ids.contains(&paragraph.id)).collect()
    }
    fn findings(&self) -> Vec<Finding>;
    fn capabilities(&self) -> Capabilities;
    fn history(&self) -> (bool, bool);
    fn selection_changed(&mut self, _previous: Option<&Selection>, _next: Option<&Selection>) {}
    fn apply(
        &mut self,
        command: &EditCommand,
        selection: Option<&Selection>,
    ) -> OfficeResult<BackendChange>;
    fn export(&self, format: OfficeFormat, policy: SavePolicy) -> OfficeResult<BackendExport>;
    fn surface(&mut self, _request: &SurfaceRequest, _selection: Option<&Selection>) -> OfficeResult<SurfaceState> {
        Err(OfficeError::new(ErrorCode::BackendUnavailable, "Direct page editing is not enabled"))
    }
    fn split_pages(&mut self, _page: usize) -> OfficeResult<[Vec<u8>; 2]> {
        Err(OfficeError::new(ErrorCode::BackendUnavailable, "Page rendering is not enabled"))
    }
    fn pages(&mut self) -> OfficeResult<Vec<PageInfo>> {
        Err(OfficeError::new(
            ErrorCode::BackendUnavailable,
            "Page rendering is not enabled",
        ))
    }
    fn render_page(&mut self, _page: usize, _dpi: f32) -> OfficeResult<Vec<u8>> {
        Err(OfficeError::new(
            ErrorCode::BackendUnavailable,
            "Page rendering is not enabled",
        ))
    }
    fn prepare_page(&mut self, page: usize, dpi: f32) -> OfficeResult<Box<dyn FnOnce() -> OfficeResult<Vec<u8>> + Send>> {
        let bytes = self.render_page(page, dpi)?;
        Ok(Box::new(move || Ok(bytes)))
    }
}
