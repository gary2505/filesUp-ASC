use super::*;

fn convert_addon(
    source: &Path,
    target: &str,
    pages: &str,
    configure: impl FnOnce(&mut Job),
) -> PathBuf {
    let outputs = convert_with(vec![source.to_owned()], target, false, pages, configure)
        .unwrap_or_else(|error| panic!("{} to {target}: {error:#}", source.display()));
    assert_eq!(outputs.len(), 1);
    outputs.into_iter().next().unwrap()
}

fn verify_pdf(path: &Path, expected: &str) {
    let pdf = lopdf::Document::load(path).unwrap();
    assert_eq!(pdf.get_pages().len(), 1);
    let text = pdf.extract_text(&[1]).unwrap();
    assert!(text.contains(expected), "Unexpected PDF text: {text:?}");
}

#[test]
#[ignore = "requires LibreOffice"]
fn libreoffice_spreadsheets_and_office_to_pdf() {
    let directory = tempfile::tempdir().unwrap();
    let seed = directory.path().join("Workbook seed.csv");
    fs::write(&seed, "\u{feff}Item,Units\nCafé,17\nPaper,23\n").unwrap();
    let workbook = directory.path().join("Inventory 東京.xlsx");
    let data = with_operation(|handle| Engines::discover().office(&seed, "xlsx", handle))
        .expect("LibreOffice must be installed to make a real XLSX fixture");
    fs::write(&workbook, data).unwrap();
    let enable = |job: &mut Job| job.addons.libre_office = true;

    let ods = convert_addon(&workbook, "ods", "", enable);
    let roundtrip = convert_addon(&ods, "xlsx", "", enable);
    assert_ne!(roundtrip, workbook);
    let csv = convert_addon(&roundtrip, "csv", "", enable);
    let csv = fs::read_to_string(csv).unwrap().replace("\r\n", "\n");
    let rows: Vec<_> = csv
        .lines()
        .map(|row| {
            row.split(',')
                .map(|field| field.trim_matches('"'))
                .collect::<Vec<_>>()
        })
        .collect();
    assert_eq!(rows, [["Item", "Units"], ["Café", "17"], ["Paper", "23"]]);
    for input in [&workbook, &ods] {
        let pdf = convert_addon(input, "pdf", "", enable);
        verify_pdf(&pdf, "Café");
    }

    let text = directory.path().join("Document seed.txt");
    fs::write(&text, "FilesUp document export\n").unwrap();
    for format in ["docx", "odt"] {
        let source = convert_addon(&text, format, "", |_| {});
        let pdf = convert_addon(&source, "pdf", "", enable);
        verify_pdf(&pdf, "FilesUp document export");
    }
}

#[test]
#[ignore = "requires Poppler"]
fn poppler_exports_selected_pdf_pages_at_two_dpi_values() {
    let directory = tempfile::tempdir().unwrap();
    let source = directory.path().join("Four pages 東京.pdf");
    write_pdf(
        &source,
        &["Page one", "Page two", "Page three", "Page four"],
    );
    let mut fixture = lopdf::Document::load(&source).unwrap();
    for (page, id) in fixture.get_pages() {
        let width = if page == 2 { 480 } else { 500 };
        let page = fixture.get_object_mut(id).unwrap().as_dict_mut().unwrap();
        for name in ["MediaBox", "CropBox"] {
            page.set(name, vec![0.into(), 0.into(), width.into(), 800.into()]);
        }
    }
    fixture.save(&source).unwrap();
    let (pdf, pages) = documents::pdf_pages(&source, "2-3").unwrap();
    assert_eq!(pages, [2, 3]);
    let page_ids = pdf.get_pages();
    let engines = Engines::discover().enabled(&Addons {
        poppler: true,
        ..Addons::default()
    });
    for (dpi, scale) in [(72, 1), (144, 2)] {
        for (&page, width) in pages.iter().zip([480, 500]) {
            let dimensions = (width * scale, 800 * scale);
            documents::check_pdf_render_size(&pdf, page_ids[&page], dpi).unwrap();
            let raster = with_operation(|handle| {
                engines.raster(&source, page, directory.path(), Some(dpi), handle)
            })
            .unwrap();
            let rendered = fs::read(raster).unwrap();
            for target in ["png", "jpg"] {
                let mut job = conversion_job(vec![source.clone()], target, false, "2-3");
                job.settings.pdf_dpi = dpi;
                let bytes = images::encode_pdf_page(rendered.clone(), &job.settings).unwrap();
                let image = image::load_from_memory(&bytes).unwrap().into_luma8();
                assert_eq!(
                    image.dimensions(),
                    dimensions,
                    "{target}, page {page}, {dpi} DPI"
                );
                assert!(
                    image.pixels().any(|pixel| pixel[0] < 20),
                    "The page must contain rendered text"
                );
            }
        }
    }
}

#[test]
#[cfg_attr(windows, ignore = "requires Poppler and a Windows OCR language")]
#[cfg_attr(
    not(windows),
    ignore = "requires Poppler, Tesseract, and English OCR data"
)]
fn converter_recovers_text_from_an_image_only_pdf() {
    let directory = tempfile::tempdir().unwrap();
    let phrase = "FilesUp scanned document test";
    let page = render_text_fixture(directory.path(), phrase);
    #[cfg(windows)]
    {
        use base64::Engine as _;
        let encoded = base64::engine::general_purpose::STANDARD.encode(fs::read(&page).unwrap());
        let preview_result = crate::commands::basic::ocr_image_base64_detailed(encoded).unwrap();
        assert!(preview_result
            .text
            .to_ascii_lowercase()
            .contains(&phrase.to_ascii_lowercase()));
    }
    let scan = convert(vec![page.clone()], "pdf", false, "")
        .unwrap()
        .remove(0);
    let pdf = lopdf::Document::load(&scan).unwrap();
    assert!(pdf.extract_text(&[1]).unwrap_or_default().trim().is_empty());

    let addons = Addons {
        poppler: cfg!(not(windows)),
        tesseract: cfg!(not(windows)),
        ..Addons::default()
    };
    assert!(Engines::discover().capabilities(&addons).ocr);
    let scanned_ocr = cfg!(windows).then(|| recognize_fixture(&scan, &page, &addons));
    let enable_ocr = |job: &mut Job| {
        job.addons = addons.clone();
        job.settings.ocr = true;
        job.windows_ocr = scanned_ocr.clone();
    };
    let output = convert_addon(&scan, "txt", "", enable_ocr);
    let recovered = fs::read_to_string(output).unwrap();
    assert!(
        recovered
            .to_ascii_lowercase()
            .contains(&phrase.to_ascii_lowercase()),
        "Unexpected OCR text: {recovered:?}"
    );
    let word = convert_addon(&scan, "docx", "", enable_ocr);
    let office = filesup_office::OfficeEngine::default()
        .open_path(word)
        .unwrap();
    assert!(office.read_blocks(0, 10).unwrap().iter().any(|block| block
        .text
        .to_ascii_lowercase()
        .contains("scanned document test")));

    let blank_image = directory.path().join("Blank scan.png");
    image::GrayImage::from_pixel(640, 320, image::Luma([255]))
        .save(&blank_image)
        .unwrap();
    let blank_pdf = convert(vec![blank_image.clone()], "pdf", false, "")
        .unwrap()
        .remove(0);
    let error = convert_with(vec![blank_pdf.clone()], "txt", false, "", |job| {
        enable_ocr(job);
        job.windows_ocr =
            cfg!(windows).then(|| recognize_fixture(&blank_pdf, &blank_image, &addons));
    })
    .unwrap_err();
    assert_eq!(
        error.to_string(),
        "OCR found no readable text on the selected pages"
    );
    assert!(!blank_pdf.with_extension("txt").exists());
}

fn recognize_fixture(pdf: &Path, image: &Path, addons: &Addons) -> windows_ocr::WindowsOcr {
    use base64::Engine as _;

    with_operation(|handle| {
        let plan = windows_ocr::plan_pdf_ocr(pdf, "", handle).unwrap();
        assert_eq!(plan.pages, [1]);
        let encoded = base64::engine::general_purpose::STANDARD.encode(fs::read(image).unwrap());
        let text = windows_ocr::recognize_page(&encoded, addons, handle).unwrap();
        windows_ocr::WindowsOcr {
            stamp: plan.stamp,
            pages: [(1, text)].into(),
        }
    })
}

#[test]
#[ignore = "requires FFmpeg"]
fn ffmpeg_converts_audio_video_and_gif() {
    use std::process::Command;

    let directory = tempfile::tempdir().unwrap();
    let tone = directory.path().join("Tone.wav");
    write_wav(&tone);
    let enable = |job: &mut Job| job.addons.ffmpeg = true;

    let mp3 = convert_addon(&tone, "mp3", "", enable);
    let flac = convert_addon(&tone, "flac", "", enable);
    let aac = convert_addon(&tone, "aac", "", enable);
    let roundtrip = convert_addon(&mp3, "wav", "", enable);
    for path in [&mp3, &flac, &aac, &roundtrip] {
        assert!(fs::metadata(path).unwrap().len() > 0, "{}", path.display());
    }
    assert_eq!(roundtrip.extension().unwrap(), "wav");

    // FFmpeg itself generates the video fixture through the lavfi test source.
    let clip = directory.path().join("Clip.mp4");
    let engines = Engines::discover().enabled(&Addons {
        ffmpeg: true,
        ..Addons::default()
    });
    let mut fixture = Command::new(engines.ffmpeg().unwrap());
    fixture
        .args([
            "-hide_banner",
            "-y",
            "-f",
            "lavfi",
            "-i",
            "testsrc=duration=0.3:size=160x120:rate=10",
            "-c:v",
            "libx264",
            "-pix_fmt",
            "yuv420p",
        ])
        .arg(&clip);
    with_operation(|handle| engines::run_command(fixture, "FFmpeg", handle)).unwrap();
    for format in ["webm", "mkv", "gif"] {
        let output = convert_addon(&clip, format, "", enable);
        assert!(fs::metadata(&output).unwrap().len() > 0);
    }
}

fn write_wav(path: &Path) {
    // A 0.1-second mono 440 Hz tone as a minimal 16-bit PCM WAV.
    let sample_rate: u32 = 8000;
    let samples: Vec<i16> = (0..800)
        .map(|n| {
            (f64::sin(2.0 * std::f64::consts::PI * 440.0 * f64::from(n) / f64::from(sample_rate))
                * 8000.0) as i16
        })
        .collect();
    let data: Vec<u8> = samples
        .iter()
        .flat_map(|sample| sample.to_le_bytes())
        .collect();
    let mut wav = Vec::new();
    wav.extend(b"RIFF");
    wav.extend((36 + data.len() as u32).to_le_bytes());
    wav.extend(b"WAVE");
    wav.extend(b"fmt ");
    wav.extend(16u32.to_le_bytes());
    wav.extend(1u16.to_le_bytes()); // PCM
    wav.extend(1u16.to_le_bytes()); // mono
    wav.extend(sample_rate.to_le_bytes());
    wav.extend((sample_rate * 2).to_le_bytes()); // byte rate
    wav.extend(2u16.to_le_bytes()); // block align
    wav.extend(16u16.to_le_bytes()); // bits per sample
    wav.extend(b"data");
    wav.extend((data.len() as u32).to_le_bytes());
    wav.extend(data);
    fs::write(path, wav).unwrap();
}

fn render_text_fixture(directory: &Path, phrase: &str) -> PathBuf {
    let original = directory.join("Text original.pdf");
    write_pdf(&original, &[phrase]);
    let engines = Engines::discover().enabled(&Addons {
        poppler: true,
        ..Addons::default()
    });
    with_operation(|handle| engines.raster(&original, 1, directory, None, handle)).unwrap()
}

#[cfg(windows)]
#[test]
#[ignore = "requires Poppler, a Windows OCR language, and Tesseract English data"]
fn windows_uses_tesseract_when_windows_ocr_rejects_an_image() {
    let directory = tempfile::tempdir().unwrap();
    let phrase = "FilesUp scanned document test";
    let page = render_text_fixture(directory.path(), phrase);
    let image = image::open(page).unwrap().into_luma8();
    // Leptonica reads PGM files, while the Windows bitmap decoder rejects this fixture.
    let raster = directory.path().join("Grayscale scan.pgm");
    let mut pgm = format!("P5\n{} {}\n255\n", image.width(), image.height()).into_bytes();
    pgm.extend_from_slice(image.as_raw());
    fs::write(&raster, pgm).unwrap();

    let addons = Addons {
        tesseract: false,
        ..Addons::default()
    };
    let engines = Engines::discover().enabled(&addons);
    let error =
        with_operation(|handle| engines.ocr(&raster, directory.path(), handle)).unwrap_err();
    assert_eq!(error.to_string(), "Windows OCR failed");

    let engines = Engines::discover().enabled(&Addons {
        tesseract: true,
        ..addons
    });
    let text = with_operation(|handle| engines.ocr(&raster, directory.path(), handle)).unwrap();
    assert!(
        text.to_ascii_lowercase()
            .contains(&phrase.to_ascii_lowercase()),
        "Unexpected fallback text: {text:?}"
    );
}
