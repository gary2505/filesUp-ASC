use super::{check_canceled, documents, images, with_operation, Addons, Engines};
use anyhow::{bail, Result};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

#[derive(Clone, Deserialize)]
pub(super) struct WindowsOcr {
    pub(super) stamp: String,
    pub(super) pages: BTreeMap<u32, String>,
}

#[derive(Serialize)]
pub(crate) struct OcrPlan {
    pub(super) stamp: String,
    pub(super) pages: Vec<u32>,
}

#[tauri::command]
pub(crate) async fn converter_ocr_plan(
    path: PathBuf,
    pages: String,
    op_id: String,
) -> Result<OcrPlan, String> {
    with_operation(op_id, move |handle| plan_pdf_ocr(&path, &pages, handle)).await
}

pub(super) fn plan_pdf_ocr(
    path: &Path,
    selection: &str,
    handle: &crate::cancel::OpHandle,
) -> Result<OcrPlan> {
    if !cfg!(windows) {
        bail!("PDF.js OCR rendering is available on Windows");
    }
    check_canceled(handle)?;
    let stamp = documents::pdf_stamp(path)?;
    let (pdf, selected) = documents::pdf_pages(path, selection)?;
    let mut pages = Vec::new();
    for page in selected {
        check_canceled(handle)?;
        if documents::extract_page_text(&pdf, page).trim().is_empty() {
            pages.push(page);
        }
    }
    documents::check_pdf_stamp(path, &stamp)?;
    Ok(OcrPlan { stamp, pages })
}

#[tauri::command]
pub(crate) async fn converter_ocr_page(
    png_base64: String,
    addons: Addons,
    op_id: String,
) -> Result<String, String> {
    with_operation(op_id, move |handle| {
        recognize_page(&png_base64, &addons, handle)
    })
    .await
}

pub(super) fn recognize_page(
    png_base64: &str,
    addons: &Addons,
    handle: &crate::cancel::OpHandle,
) -> Result<String> {
    if !cfg!(windows) {
        bail!("PDF.js OCR rendering is available on Windows");
    }
    check_canceled(handle)?;
    let bytes = images::decode_rendered_png(png_base64, 40 * 1024 * 1024)?;
    let directory = tempfile::tempdir()?;
    let page = directory.path().join("page.png");
    std::fs::write(&page, bytes)?;
    Engines::discover()
        .enabled(addons)
        .ocr(&page, directory.path(), handle)
}
