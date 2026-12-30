mod documents;
pub(crate) use documents::write_text as encode_text_document;
mod engines;
mod images;
mod media;
#[path = "pdf-render.rs"]
pub(super) mod pdf_render;
#[path = "windows-ocr.rs"]
pub(super) mod windows_ocr;

use anyhow::{anyhow, bail, Context, Result};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet};
use std::ffi::OsStr;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use tauri::Window;
use tempfile::NamedTempFile;

use crate::cancel::{cleanup_op, is_canceled, register_op, OpHandle};
use engines::Engines;

const IMAGES: &[&str] = &["jpg", "png", "webp", "bmp", "ico", "tiff"];
const AUDIO: &[&str] = &["mp3", "wav", "flac", "aac"];
const VIDEO: &[&str] = &["mp4", "webm", "mkv"];
const MIN_PDF_DPI: u16 = 36;
const MAX_PDF_DPI: u16 = 600;

fn default_pdf_dpi() -> u16 {
    144
}

#[derive(Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Addons {
    libre_office: bool,
    poppler: bool,
    tesseract: bool,
    ffmpeg: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Capabilities {
    targets: BTreeMap<&'static str, Vec<&'static str>>,
    installed: BTreeMap<&'static str, bool>,
    ocr: bool,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Settings {
    target: String,
    quality: u8,
    #[serde(default = "default_pdf_dpi")]
    pdf_dpi: u16,
    background: [u8; 3],
    output_folder: Option<PathBuf>,
    pages: String,
    ocr: bool,
}

#[derive(Deserialize)]
pub(super) struct Job {
    paths: Vec<PathBuf>,
    settings: Settings,
    combine: bool,
    addons: Addons,
    #[serde(rename = "windowsOcr")]
    windows_ocr: Option<windows_ocr::WindowsOcr>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct InputFile {
    path: PathBuf,
    size: u64,
}

#[tauri::command]
pub(super) async fn converter_capabilities(addons: Addons) -> Result<Capabilities, String> {
    blocking(move || Ok(Engines::discover().capabilities(&addons))).await
}

#[tauri::command]
pub(super) async fn converter_pick_files(window: Window) -> Result<Vec<PathBuf>, String> {
    blocking(move || {
        Ok(rfd::FileDialog::new()
            .set_parent(&window)
            .pick_files()
            .unwrap_or_default())
    })
    .await
}

#[tauri::command]
pub(super) async fn converter_inputs(paths: Vec<PathBuf>) -> Result<Vec<InputFile>, String> {
    blocking(move || {
        Ok(paths
            .into_iter()
            .filter_map(|path| {
                let metadata = fs::metadata(&path).ok()?;
                metadata.is_file().then_some(InputFile {
                    path,
                    size: metadata.len(),
                })
            })
            .collect())
    })
    .await
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct PdfPagePlan {
    page: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    native_render_box: Option<documents::PdfRenderBox>,
}

#[tauri::command]
pub(super) async fn converter_pdf_page_selection(
    path: PathBuf,
    pages: String,
    op_id: String,
) -> Result<Vec<PdfPagePlan>, String> {
    with_operation(op_id, move |handle| {
        check_canceled(handle)?;
        if !path.is_absolute() || !path.is_file() || normalized_extension(&path) != "pdf" {
            bail!("Choose a PDF file");
        }
        let (pdf, selected) = documents::pdf_pages(&path, &pages)?;
        let page_ids = (!cfg!(windows)).then(|| pdf.get_pages());
        selected
            .into_iter()
            .map(|page| {
                check_canceled(handle)?;
                let native_render_box = page_ids
                    .as_ref()
                    .map(|ids| {
                        let id = ids.get(&page).context("PDF page not found")?;
                        documents::pdf_render_box(&pdf, *id)
                    })
                    .transpose()?;
                Ok(PdfPagePlan {
                    page,
                    native_render_box,
                })
            })
            .collect()
    })
    .await
}

#[tauri::command]
pub(super) async fn converter_run(job: Job, op_id: String) -> Result<Vec<PathBuf>, String> {
    with_operation(op_id, |handle| run(job, None, handle)).await
}

pub(crate) async fn with_operation<T: Send + 'static>(
    op_id: String,
    operation: impl FnOnce(&OpHandle) -> Result<T> + Send + 'static,
) -> Result<T, String> {
    let handle = register_op(&op_id);
    let result = blocking(move || operation(&handle)).await;
    cleanup_op(&op_id);
    result
}

async fn blocking<T: Send + 'static>(
    task: impl FnOnce() -> Result<T> + Send + 'static,
) -> Result<T, String> {
    tauri::async_runtime::spawn_blocking(task)
        .await
        .map_err(|err| err.to_string())?
        .map_err(|err| format!("{err:#}"))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct PdfImport {
    addons: Addons,
    ocr: bool,
    windows_ocr: Option<windows_ocr::WindowsOcr>,
}

pub(crate) fn import_pdf_for_compare(
    source: &Path,
    import: PdfImport,
    handle: &OpHandle,
) -> Result<(Vec<u8>, String)> {
    check_canceled(handle)?;
    if !source.is_absolute() || !source.is_file() || normalized_extension(source) != "pdf" {
        bail!("Expected a PDF file");
    }
    let stamp = documents::pdf_stamp(source)?;
    if fs::metadata(source)?.len() > crate::compare_v1::commands::MAX_DOCUMENT_FILE_BYTES {
        bail!("PDF exceeds the document comparison size limit");
    }
    if let Some(ocr) = &import.windows_ocr {
        documents::check_pdf_stamp(source, &ocr.stamp)?;
    }
    let engines = Engines::discover().enabled(&import.addons);
    let settings = Settings {
        target: "odt".into(),
        quality: 90,
        pdf_dpi: default_pdf_dpi(),
        background: [255; 3],
        output_folder: None,
        pages: String::new(),
        ocr: import.ocr,
    };
    let (pdf, pages) = documents::pdf_pages(source, &settings.pages)?;
    let bytes = documents::pdf_document(
        source, &pdf, pages, &settings, &engines, import.windows_ocr.as_ref(), handle,
    )?;
    check_canceled(handle)?;
    documents::check_pdf_stamp(source, &stamp)?;
    Ok((bytes, stamp))
}

pub(crate) fn import_docx_for_compare(
    source: &Path,
    engine: &filesup_office::OfficeEngine,
) -> Result<(Vec<u8>, bool)> {
    if normalized_extension(source) != "docx" {
        bail!("Expected a DOCX file");
    }
    let document = engine.open_path(source)?;
    let protected = !document.info().capabilities.edit_text;
    Ok((documents::export_office(&document, "odt")?, protected))
}

pub(crate) fn export_compare_docx(odt: Vec<u8>, handle: &OpHandle) -> Result<Vec<u8>> {
    check_canceled(handle)?;
    let document = filesup_office::OfficeEngine::default().open(odt, "comparison.odt")?;
    let docx = documents::export_office(&document, "docx")?;
    check_canceled(handle)?;
    Ok(docx)
}

pub(crate) fn export_compare_pdf(odt: &[u8], addons: &Addons, handle: &OpHandle) -> Result<Vec<u8>> {
    check_canceled(handle)?;
    let directory = tempfile::tempdir()?;
    let source = directory.path().join("comparison.odt");
    fs::write(&source, odt)?;
    let bytes = Engines::discover().enabled(addons).office(&source, "pdf", handle)?;
    check_canceled(handle)?;
    if !bytes.starts_with(b"%PDF-") {
        bail!("LibreOffice did not produce a PDF");
    }
    validate_comparison_pdf(&bytes, handle)?;
    Ok(bytes)
}

// Inspect the actual exported pages before publishing a comparison copy. A
// family name alone cannot establish glyph coverage for a subset font.
fn validate_comparison_pdf(bytes: &[u8], handle: &OpHandle) -> Result<()> {
    let pdf = lopdf::Document::load_mem(bytes)?;
    let pages = pdf.get_pages();
    if pages.is_empty() {
        bail!("PDF export contains no pages");
    }
    for (number, id) in pages {
        check_canceled(handle)?;
        documents::pdf_render_box(&pdf, id)?;
        let fonts = pdf.get_page_fonts(id)?;
        let content = pdf.get_and_decode_page_content(id)?;
        for op in content.operations.iter().filter(|op| op.operator == "Tf") {
            let name = op.operands.first().context("Missing PDF font")?.as_name()?;
            let size = op.operands.get(1).context("Missing PDF font size")?.as_float()?;
            if !fonts.contains_key(name) || !size.is_finite() || size <= 0.0 {
                bail!("PDF font unavailable on page {number}");
            }
        }
        if pdf.extract_text(&[number]).is_ok_and(|text| text.contains('\u{fffd}')) {
            bail!("Possible PDF font substitution or missing glyph on page {number}");
        }
    }
    Ok(())
}

fn check_canceled(handle: &OpHandle) -> Result<()> {
    if is_canceled(handle) {
        bail!("Conversion canceled");
    }
    Ok(())
}

fn source_format(path: &Path) -> &str {
    path.extension().and_then(OsStr::to_str).unwrap_or("")
}

fn normalized_extension(path: &Path) -> String {
    match source_format(path).to_ascii_lowercase().as_str() {
        "jpeg" => "jpg".into(),
        "tif" => "tiff".into(),
        ext => ext.into(),
    }
}

fn run(
    job: Job,
    render_page: Option<pdf_render::PdfPageRenderer<'_>>,
    handle: &OpHandle,
) -> Result<Vec<PathBuf>> {
    let Job {
        paths,
        settings,
        combine,
        addons,
        windows_ocr,
    } = job;
    check_canceled(handle)?;
    if paths.is_empty() || (combine && paths.len() < 2) || (!combine && paths.len() != 1) {
        bail!("Invalid number of input files");
    }
    let engines = Engines::discover().enabled(&addons);
    let caps = engines.capabilities(&addons);
    let mut sources = HashSet::new();
    for path in &paths {
        if !path.is_absolute() || !path.is_file() {
            bail!("Input is not a file: {}", path.display());
        }
        if !sources.insert(path.canonicalize()?) {
            bail!("The same file was added twice");
        }
        let source = normalized_extension(path);
        if !caps
            .targets
            .get(source.as_str())
            .is_some_and(|targets| targets.contains(&settings.target.as_str()))
        {
            bail!(
                "{} to {} is unavailable",
                source.to_uppercase(),
                settings.target.to_uppercase()
            );
        }
        if combine && (!IMAGES.contains(&source.as_str()) || settings.target != "pdf") {
            bail!("Only images can be combined into a PDF");
        }
    }
    if !(1..=100).contains(&settings.quality) {
        bail!("Quality must be between 1 and 100");
    }
    let source = &paths[0];
    let stamp = match &windows_ocr {
        Some(ocr) => Some(ocr.stamp.clone()),
        None if render_page.is_some() => Some(documents::pdf_stamp(source)?),
        None => None,
    };
    if let Some(stamp) = &stamp {
        documents::check_pdf_stamp(source, stamp)?;
    }
    let directory = settings
        .output_folder
        .as_deref()
        .or_else(|| source.parent())
        .ok_or_else(|| anyhow!("Choose an output folder"))?;
    if !directory.is_absolute() || !directory.is_dir() {
        bail!("Output folder does not exist: {}", directory.display());
    }
    let stem = source
        .file_stem()
        .and_then(OsStr::to_str)
        .ok_or_else(|| anyhow!("Invalid filename"))?;
    let mut output = Output::new(directory, &settings.target);
    let source_format = normalized_extension(source);
    match source_format.as_str() {
        ext if IMAGES.contains(&ext) => {
            images::convert(&paths, stem, &settings, &mut output, handle)?
        }
        "pdf" => documents::convert_pdf(
            source,
            stem,
            &settings,
            &engines,
            windows_ocr.as_ref(),
            render_page,
            &mut output,
            handle,
        )?,
        ext if AUDIO.contains(&ext) || VIDEO.contains(&ext) => {
            return media::publish(source, stem, &settings, &engines, directory, handle);
        }
        _ => {
            let bytes = documents::convert_document(source, &settings, &engines, handle)?;
            output.stage(stem, &bytes)?;
        }
    }
    check_canceled(handle)?;
    if let Some(stamp) = &stamp {
        documents::check_pdf_stamp(source, stamp)?;
    }
    output.publish()
}

struct Output<'a> {
    directory: &'a Path,
    extension: &'a str,
    staged: Vec<(String, NamedTempFile)>,
}

impl<'a> Output<'a> {
    fn new(directory: &'a Path, extension: &'a str) -> Self {
        Self {
            directory,
            extension,
            staged: Vec::new(),
        }
    }

    fn stage(&mut self, stem: &str, bytes: &[u8]) -> Result<()> {
        if bytes.is_empty() {
            bail!("The conversion produced an empty file");
        }
        let mut file =
            NamedTempFile::new_in(self.directory).context("Cannot create output file")?;
        file.write_all(bytes)?;
        file.as_file().sync_all()?;
        self.staged.push((stem.into(), file));
        Ok(())
    }

    fn publish(self) -> Result<Vec<PathBuf>> {
        let mut paths = Vec::new();
        for (stem, file) in self.staged {
            let result = publish_copy(self.directory, &stem, self.extension, file);
            match result {
                Ok(path) => paths.push(path),
                Err(error) => {
                    for path in paths {
                        let _ = fs::remove_file(path);
                    }
                    return Err(error);
                }
            }
        }
        Ok(paths)
    }
}

/// Output naming shared by in-memory staging and media renames: never overwrite, add a suffix.
pub(super) fn output_name(stem: &str, extension: &str, index: usize) -> String {
    match index {
        0 => format!("{stem}.{extension}"),
        1 => format!("{stem}_converted.{extension}"),
        _ => format!("{stem}_converted-{index}.{extension}"),
    }
}

fn publish_copy(
    directory: &Path,
    stem: &str,
    extension: &str,
    mut file: NamedTempFile,
) -> Result<PathBuf> {
    for index in 0..10_000 {
        let path = directory.join(output_name(stem, extension, index));
        match file.persist_noclobber(&path) {
            Ok(_) => return Ok(path),
            Err(error) if error.error.kind() == std::io::ErrorKind::AlreadyExists => {
                file = error.file
            }
            Err(error) => {
                return Err(error.error).with_context(|| format!("Cannot save {}", path.display()))
            }
        }
    }
    bail!("Unable to find an unused output filename")
}

#[cfg(test)]
mod tests;
