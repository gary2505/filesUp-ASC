use super::{
    check_canceled, engines::Engines, images, normalized_extension, pdf_render::PdfPageRenderer,
    windows_ocr::WindowsOcr, Output, Settings, MAX_PDF_DPI, MIN_PDF_DPI,
};
use anyhow::{anyhow, bail, Context, Result};
use filesup_office::{
    OfficeEngine, OfficeFormat, OfficeSession, SaveAuthorization, SavePolicy, SaveRequest,
};
use std::collections::BTreeSet;
use std::fmt::Write as _;
use std::io::{Cursor, Read, Write};
use std::path::Path;
use zip::write::FileOptions;

use crate::cancel::OpHandle;

pub(super) fn convert_document(
    source: &Path,
    settings: &Settings,
    engines: &Engines,
    handle: &OpHandle,
) -> Result<Vec<u8>> {
    let extension = normalized_extension(source);
    let target = settings.target.as_str();
    if matches!(extension.as_str(), "ods" | "xlsx") || target == "pdf" {
        return engines.office(source, target, handle);
    }
    if extension == "txt" {
        let mut text = String::new();
        const MAX_TEXT_BYTES: u64 = 16 * 1024 * 1024;
        std::fs::File::open(source)?
            .take(MAX_TEXT_BYTES + 1)
            .read_to_string(&mut text)
            .context("Cannot read source as UTF-8 text")?;
        if text.len() as u64 > MAX_TEXT_BYTES {
            bail!("Text sources must be 16 MiB or smaller");
        }
        return write_text(text.trim_start_matches('\u{feff}'), target);
    }
    let office = OfficeEngine::default().open_path(source)?;
    if matches!(target, "docx" | "odt") {
        return export_office(&office, target);
    }
    let mut text = String::new();
    for offset in (0..office.info().paragraph_count).step_by(200) {
        check_canceled(handle)?;
        for paragraph in office.read_blocks(offset, 200)? {
            writeln!(text, "{}", paragraph.text)?;
        }
    }
    write_text(&text, target)
}

pub(super) fn convert_pdf(
    source: &Path,
    stem: &str,
    settings: &Settings,
    engines: &Engines,
    windows_ocr: Option<&WindowsOcr>,
    render_page: Option<PdfPageRenderer<'_>>,
    output: &mut Output,
    handle: &OpHandle,
) -> Result<()> {
    let (pdf, pages) = pdf_pages(source, &settings.pages)?;
    if !matches!(settings.target.as_str(), "png" | "jpg") {
        let bytes = pdf_document(source, &pdf, pages, settings, engines, windows_ocr, handle)?;
        return output.stage(stem, &bytes);
    }
    let dpi = settings.pdf_dpi;
    if !(MIN_PDF_DPI..=MAX_PDF_DPI).contains(&dpi) {
        bail!("PDF image DPI must be between {MIN_PDF_DPI} and {MAX_PDF_DPI}");
    }
    let poppler_pages = (!cfg!(windows)).then(|| pdf.get_pages());
    let temp = (!cfg!(windows)).then(tempfile::tempdir).transpose()?;
    for page in pages {
        check_canceled(handle)?;
        let png = if cfg!(windows) {
            let render = render_page
                .ok_or_else(|| anyhow!("Start PDF image export from File Converter"))?;
            render(page)?
        } else {
            let page_id = poppler_pages
                .as_ref()
                .and_then(|ids| ids.get(&page))
                .context("PDF page not found")?;
            check_pdf_render_size(&pdf, *page_id, dpi)?;
            let image = engines.raster(
                source,
                page,
                temp.as_ref().unwrap().path(),
                Some(dpi),
                handle,
            )?;
            std::fs::read(image)?
        };
        let bytes = images::encode_pdf_page(png, settings)?;
        output.stage(&format!("{stem}-page-{page}"), &bytes)?;
    }
    Ok(())
}

pub(super) fn pdf_document(
    source: &Path,
    pdf: &lopdf::Document,
    pages: Vec<u32>,
    settings: &Settings,
    engines: &Engines,
    windows_ocr: Option<&WindowsOcr>,
    handle: &OpHandle,
) -> Result<Vec<u8>> {
    let temp = (settings.ocr && !cfg!(windows)).then(tempfile::tempdir).transpose()?;
    let mut text = String::new();
    for page in pages {
        check_canceled(handle)?;
        let extracted = extract_page_text(pdf, page);
        let extracted = if extracted.trim().is_empty() && settings.ocr {
            if cfg!(windows) {
                windows_ocr
                    .and_then(|ocr| ocr.pages.get(&page))
                    .ok_or_else(|| {
                        anyhow!("OCR result missing for PDF page {page}. Retry the conversion.")
                    })?
                    .clone()
            } else {
                let directory = temp.as_ref().unwrap().path();
                let image = engines.raster(source, page, directory, None, handle)?;
                engines.ocr(&image, directory, handle)?
            }
        } else {
            extracted
        };
        writeln!(text, "{}", extracted.trim_end())?;
        if text.len() > 16 * 1024 * 1024 {
            bail!("Select a smaller PDF page range");
        }
    }
    if text.trim().is_empty() {
        if settings.ocr {
            bail!("OCR found no readable text on the selected pages");
        }
        if cfg!(windows) {
            bail!("No text was extracted. Select Windows OCR for scanned PDFs.");
        }
        bail!("No text was extracted. Enable Poppler and Tesseract and try OCR for a scanned PDF.");
    }
    write_text(&text, &settings.target)
}

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct PdfRenderBox {
    width: f64,
    height: f64,
    user_unit: f64,
}

pub(super) fn pdf_render_box(
    pdf: &lopdf::Document,
    page_id: lopdf::ObjectId,
) -> Result<PdfRenderBox> {
    let [left, bottom, right, top] =
        crate::commands::pdf::resolve_page_box_for_object(pdf, page_id)
            .map_err(anyhow::Error::msg)?;
    let user_unit = pdf
        .get_dictionary(page_id)
        .ok()
        .and_then(|dict| dict.get(b"UserUnit").ok())
        .and_then(|value| value.as_float().ok())
        .unwrap_or(1.0)
        .max(1.0);
    let bounds = PdfRenderBox {
        width: f64::from(right - left).abs(),
        height: f64::from(top - bottom).abs(),
        user_unit: f64::from(user_unit),
    };
    if !bounds.width.is_finite() || !bounds.height.is_finite()
        || bounds.width <= 0.0 || bounds.height <= 0.0 {
        bail!("Invalid PDF page layout");
    }
    Ok(bounds)
}

pub(super) fn check_pdf_render_size(
    pdf: &lopdf::Document,
    page_id: lopdf::ObjectId,
    dpi: u16,
) -> Result<()> {
    let bounds = pdf_render_box(pdf, page_id)?;
    let scale = f64::from(dpi) * bounds.user_unit / 72.0;
    let width = (bounds.width * scale).ceil();
    let height = (bounds.height * scale).ceil();
    if !width.is_finite()
        || !height.is_finite()
        || width.max(height) > 16_384.0
        || width * height > 40_000_000.0
    {
        bail!("The PDF page is too large at this DPI. Choose a lower DPI.");
    }
    Ok(())
}

pub(super) fn pdf_pages(source: &Path, selection: &str) -> Result<(lopdf::Document, Vec<u32>)> {
    let pdf = lopdf::Document::load(source).context("Cannot read PDF")?;
    if pdf.is_encrypted() {
        bail!("Unlock the PDF before converting it");
    }
    let pages = page_selection(selection, pdf.get_pages().len() as u32)?;
    Ok((pdf, pages))
}

pub(super) fn pdf_stamp(path: &Path) -> Result<String> {
    path.to_str()
        .and_then(crate::compare_v1::utils::file_stamp)
        .ok_or_else(|| anyhow!("Cannot read PDF file information"))
}

pub(super) fn check_pdf_stamp(path: &Path, stamp: &str) -> Result<()> {
    if pdf_stamp(path)? != stamp {
        bail!("The PDF changed during conversion. Retry the conversion.");
    }
    Ok(())
}

pub(super) fn extract_page_text(pdf: &lopdf::Document, page: u32) -> String {
    pdf.extract_text(&[page]).unwrap_or_default()
}

pub(super) fn page_selection(spec: &str, count: u32) -> Result<Vec<u32>> {
    if count == 0 {
        bail!("The PDF has no pages");
    }
    if spec.trim().is_empty() {
        return Ok((1..=count).collect());
    }
    let mut pages = BTreeSet::new();
    for part in spec.split(',') {
        let (first, last) = part.split_once('-').unwrap_or((part, part));
        let parse = |page: &str| {
            page.trim()
                .parse::<u32>()
                .ok()
                .filter(|page| (1..=count).contains(page))
                .ok_or_else(|| anyhow!("Enter page numbers between 1 and {count}"))
        };
        let (first, last) = (parse(first)?, parse(last)?);
        if first > last {
            bail!("Page ranges must start with the lower page number");
        }
        pages.extend(first..=last);
    }
    Ok(pages.into_iter().collect())
}

pub(super) fn export_office(office: &OfficeSession, target: &str) -> Result<Vec<u8>> {
    let request = SaveRequest {
        expected_revision: office.info().revision,
        format: if target == "docx" {
            OfficeFormat::Docx
        } else {
            OfficeFormat::Odt
        },
        policy: SavePolicy::Semantic,
        destination: None,
    };
    let assessed = office.assess_save(&request)?;
    let authorization = SaveAuthorization {
        assessment_id: assessed.assessment_id,
        accept_known_losses: true,
    };
    Ok(office.save_bytes(&request, Some(&authorization))?.bytes)
}

pub(crate) fn write_text(text: &str, target: &str) -> Result<Vec<u8>> {
    match target {
        "txt" => Ok(text.as_bytes().to_vec()),
        "html" => {
            let mut html = String::from("<!doctype html><html lang=\"en\"><meta charset=\"utf-8\"><title>Converted document</title><pre style=\"white-space:pre-wrap\">\n");
            escape_text(&mut html, text, false);
            html.push_str("</pre></html>");
            Ok(html.into_bytes())
        }
        "docx" | "odt" => {
            let format = if target == "odt" { OfficeFormat::Odt } else { OfficeFormat::Docx };
            let odt = text_odt(text, format)?;
            if target == "odt" {
                return Ok(odt);
            }
            let office = OfficeEngine::default().open(odt, "converted.odt")?;
            export_office(&office, target)
        }
        _ => bail!("Unsupported text output"),
    }
}

fn escape_text(output: &mut String, text: &str, odt: bool) {
    for c in text.chars() {
        match c {
            '&' => output.push_str("&amp;"),
            '<' => output.push_str("&lt;"),
            '>' => output.push_str("&gt;"),
            ' ' if odt => output.push_str("<text:s/>"),
            '\t' if odt => output.push_str("<text:tab/>"),
            '\t' | '\n' | '\r' => output.push(c),
            c if c >= '\u{20}' && c != '\u{fffe}' && c != '\u{ffff}' => output.push(c),
            _ => {}
        }
    }
}

fn text_odt(text: &str, format: OfficeFormat) -> Result<Vec<u8>> {
    const MIME: &str = "application/vnd.oasis.opendocument.text";
    let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
    zip.start_file(
        "mimetype",
        FileOptions::default().compression_method(zip::CompressionMethod::Stored),
    )?;
    zip.write_all(MIME.as_bytes())?;
    zip.start_file("content.xml", FileOptions::default())?;
    zip.write_all(br#"<office:document-content office:version="1.2" xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0" xmlns:style="urn:oasis:names:tc:opendocument:xmlns:style:1.0" xmlns:fo="urn:oasis:names:tc:opendocument:xmlns:xsl-fo-compatible:1.0">"#)?;
    let (families, size, weight) = filesup_office::default_font(format);
    let mut family = String::new();
    escape_text(&mut family, &families[0], false);
    let family = family.replace('"', "&quot;");
    write!(zip, r#"<office:automatic-styles><style:style style:name="Body" style:family="paragraph"><style:text-properties fo:font-family="{family}" fo:font-size="{size}pt" fo:font-weight="{weight}"/></style:style></office:automatic-styles><office:body><office:text>"#)?;
    let mut paragraph = String::new();
    for line in text.split('\n') {
        paragraph.clear();
        paragraph.push_str(r#"<text:p text:style-name="Body">"#);
        escape_text(
            &mut paragraph,
            line.strip_suffix('\r').unwrap_or(line),
            true,
        );
        paragraph.push_str("</text:p>");
        zip.write_all(paragraph.as_bytes())?;
    }
    zip.write_all(b"</office:text></office:body></office:document-content>")?;
    zip.start_file("META-INF/manifest.xml", FileOptions::default())?;
    write!(
        zip,
        r#"<manifest:manifest manifest:version="1.2" xmlns:manifest="urn:oasis:names:tc:opendocument:xmlns:manifest:1.0"><manifest:file-entry manifest:full-path="/" manifest:media-type="{MIME}"/><manifest:file-entry manifest:full-path="content.xml" manifest:media-type="text/xml"/></manifest:manifest>"#
    )?;
    Ok(zip.finish()?.into_inner())
}
