use super::*;
use image::{Rgba, RgbaImage};

#[path = "addon-tests.rs"]
mod addons;

fn convert(paths: Vec<PathBuf>, target: &str, combine: bool, pages: &str) -> Result<Vec<PathBuf>> {
    convert_with(paths, target, combine, pages, |_| {})
}

fn convert_with(
    paths: Vec<PathBuf>,
    target: &str,
    combine: bool,
    pages: &str,
    configure: impl FnOnce(&mut Job),
) -> Result<Vec<PathBuf>> {
    let mut job = conversion_job(paths, target, combine, pages);
    configure(&mut job);
    with_operation(|handle| run(job, None, handle))
}

fn conversion_job(paths: Vec<PathBuf>, target: &str, combine: bool, pages: &str) -> Job {
    Job {
        paths,
        settings: Settings {
            target: target.into(),
            output_folder: None,
            quality: 90,
            pdf_dpi: default_pdf_dpi(),
            background: [255, 255, 255],
            pages: pages.into(),
            ocr: false,
        },
        combine,
        addons: Addons::default(),
        windows_ocr: None,
    }
}

#[cfg(windows)]
#[test]
fn windows_exports_the_requested_pdf_page_range_as_png_and_jpg() {
    use std::cell::RefCell;
    use std::io::Cursor;

    let directory = tempfile::tempdir().unwrap();
    let source = directory.path().join("Pages.pdf");
    write_pdf(
        &source,
        &["First page", "Second page", "Third page", "Fourth page"],
    );
    let colors = [[255, 0, 0], [0, 0, 255]];
    for format in ["png", "jpg"] {
        let cap = Engines::discover().capabilities(&Addons::default());
        assert!(cap.targets["pdf"].contains(&format));
        let requested = RefCell::new(Vec::new());
        let render = |page: u32| -> Result<Vec<u8>> {
            requested.borrow_mut().push(page);
            let color = image::Rgb(colors[(page - 2) as usize]);
            let bitmap = image::RgbImage::from_pixel(16, 16, color);
            let mut png = Cursor::new(Vec::new());
            bitmap.write_to(&mut png, image::ImageFormat::Png)?;
            Ok(png.into_inner())
        };
        let job = conversion_job(vec![source.clone()], format, false, "2-3");
        let paths = with_operation(|handle| run(job, Some(&render), handle)).unwrap();
        assert_eq!(requested.into_inner(), [2, 3]);
        for (index, (path, expected)) in paths.into_iter().zip(colors).enumerate() {
            assert_eq!(
                path.file_name().unwrap(),
                format!("Pages-page-{}.{format}", index + 2).as_str()
            );
            let pixel = image::open(path).unwrap().into_rgb8().get_pixel(0, 0).0;
            assert!(pixel
                .into_iter()
                .zip(expected)
                .all(|(a, b)| a.abs_diff(b) <= 3));
        }
        assert!(!directory
            .path()
            .join(format!("Pages-page-1.{format}"))
            .exists());
        assert!(!directory
            .path()
            .join(format!("Pages-page-4.{format}"))
            .exists());
    }
}

fn with_operation<T>(operation: impl FnOnce(&OpHandle) -> T) -> T {
    let id = uuid::Uuid::new_v4().to_string();
    let handle = register_op(&id);
    let result = operation(&handle);
    cleanup_op(&id);
    result
}

#[test]
fn image_quick_conversion_keeps_originals_and_existing_results() {
    let directory = tempfile::tempdir().unwrap();
    let input = directory.path().join("logo.png");
    RgbaImage::from_pixel(8, 8, Rgba([255, 0, 0, 0]))
        .save(&input)
        .unwrap();
    let original = fs::read(&input).unwrap();
    let existing = input.with_extension("jpg");
    fs::write(&existing, b"existing result").unwrap();

    let outputs = convert(vec![input.clone()], "jpg", false, "").unwrap();
    assert_eq!(outputs, [directory.path().join("logo_converted.jpg")]);
    assert_eq!(fs::read(&input).unwrap(), original);
    assert_eq!(fs::read(existing).unwrap(), b"existing result");
    let converted = image::open(&outputs[0]).unwrap().into_rgb8();
    assert_eq!(converted.get_pixel(0, 0).0, [255, 255, 255]);
    for format in ["bmp", "webp", "ico", "tiff"] {
        let outputs = convert(vec![input.clone()], format, false, "").unwrap();
        let image = image::open(&outputs[0]).unwrap();
        assert_eq!((image.width(), image.height()), (8, 8));
    }
}

#[test]
fn combined_images_make_an_ordered_pdf() {
    let directory = tempfile::tempdir().unwrap();
    let first = directory.path().join("first.png");
    let second = directory.path().join("second.png");
    RgbaImage::new(8, 8).save(&first).unwrap();
    RgbaImage::new(16, 8).save(&second).unwrap();
    let outputs = convert(vec![first, second], "pdf", true, "").unwrap();
    assert_eq!(outputs[0].file_name().unwrap(), "first_combined.pdf");
    assert_eq!(
        lopdf::Document::load(&outputs[0])
            .unwrap()
            .get_pages()
            .len(),
        2
    );
}

#[test]
fn converted_documents_can_be_opened_with_the_office_engine() {
    let directory = tempfile::tempdir().unwrap();
    let input = directory.path().join("words.txt");
    fs::write(&input, "FilesUp <&>\nSeparate paragraph").unwrap();
    for format in ["docx", "odt"] {
        let outputs = convert(vec![input.clone()], format, false, "").unwrap();
        let session = filesup_office::OfficeEngine::default()
            .open_path(&outputs[0])
            .unwrap();
        let text = session.read_blocks(0, 10).unwrap();
        assert_eq!(text[0].text, "FilesUp <&>");
        assert_eq!(text[1].text, "Separate paragraph");
    }
}

#[test]
fn page_selection_validates_bounds_and_removes_duplicates() {
    assert_eq!(documents::page_selection("3, 1-3", 4).unwrap(), [1, 2, 3]);
    assert!(documents::page_selection("2-1", 4).is_err());
    assert!(documents::page_selection("5", 4).is_err());
}

#[test]
fn pdf_render_size_rejects_large_pages_at_600_dpi() {
    use lopdf::dictionary;

    let mut pdf = lopdf::Document::new();
    for (width, height, fits) in [(240, 180, true), (1800, 1200, false), (2100, 180, false)] {
        let page = pdf.add_object(dictionary! {
            "MediaBox" => vec![0.into(), 0.into(), width.into(), height.into()],
        });
        assert_eq!(
            documents::check_pdf_render_size(&pdf, page, 600).is_ok(),
            fits
        );
        assert!(documents::check_pdf_render_size(&pdf, page, 144).is_ok());
    }
}

#[test]
fn pdf_to_docx_uses_only_the_requested_pages() {
    let directory = tempfile::tempdir().unwrap();
    let source = directory.path().join("pages.pdf");
    write_pdf(&source, &["First page", "Second page"]);
    let outputs = convert(vec![source], "docx", false, "2").unwrap();
    let session = filesup_office::OfficeEngine::default()
        .open_path(&outputs[0])
        .unwrap();
    let text = session.read_blocks(0, 10).unwrap();
    assert_eq!(text[0].text, "Second page");
}

fn write_pdf(source: &Path, page_text: &[&str]) {
    use printpdf::{
        BuiltinFont, Mm, Op, PdfDocument, PdfPage, PdfSaveOptions, Point, Pt, TextItem,
    };

    let mut document = PdfDocument::new("Pages");
    document.with_pages(
        page_text
            .iter()
            .map(|&text| {
                PdfPage::new(
                    Mm(210.0),
                    Mm(297.0),
                    vec![
                        Op::StartTextSection,
                        Op::SetTextCursor {
                            pos: Point::new(Mm(25.0), Mm(255.0)),
                        },
                        Op::SetFontSizeBuiltinFont {
                            size: Pt(24.0),
                            font: BuiltinFont::Helvetica,
                        },
                        Op::WriteTextBuiltinFont {
                            items: vec![TextItem::Text(text.into())],
                            font: BuiltinFont::Helvetica,
                        },
                        Op::EndTextSection,
                    ],
                )
            })
            .collect(),
    );
    fs::write(
        source,
        document.save(&PdfSaveOptions::default(), &mut Vec::new()),
    )
    .unwrap();
}
