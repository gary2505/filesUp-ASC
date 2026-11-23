//! Generate project-owned synthetic DOCX/ODT/DOC fixtures and a native PNG preview.
#[path = "../tests/support/fixture-builder.rs"]
mod fixtures;
use filesup_office::*;
use std::io::Write;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let directory = std::env::args()
        .nth(1)
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| std::env::temp_dir().join("filesup-office-v1-2-demo"));
    std::fs::create_dir_all(&directory)?;
    for format in [OfficeFormat::Docx, OfficeFormat::Odt] {
        let path = directory.join(format!("complex-preservation.{}", format.extension()));
        std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(path)?
            .write_all(&fixtures::complex(format.extension()))?;
    }
    #[cfg(feature = "legacy-doc")]
    std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(directory.join("simple-text.doc"))?
        .write_all(&craft_doc_binary::write(
            &craft_wordmodel::Document::from_text("FilesUP native DOC preview"),
        )?)?;
    #[cfg(feature = "page-rendering")]
    {
        let mut document = OfficeEngine::default().open(fixtures::docx(false), "preview.docx")?;
        let page = document.render_page(Revision(0), 0, 96.0)?;
        std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(directory.join("native-preview.png"))?
            .write_all(&page.png)?;
    }
    println!("Demo fixtures: {}", directory.display());
    Ok(())
}
