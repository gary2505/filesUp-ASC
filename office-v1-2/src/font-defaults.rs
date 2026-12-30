use crate::OfficeFormat;
use serde::Deserialize;
use std::sync::LazyLock;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Defaults {
    size_pt: u32,
    weight: u16,
    word: Vec<String>,
    odt: Vec<String>,
    pdf: Vec<String>,
}

static DEFAULTS: LazyLock<Defaults> = LazyLock::new(|| {
    serde_json::from_str(include_str!("../../src/lib/office-v1-2/font-defaults.json"))
        .expect("bundled font defaults")
});

pub fn default_font(format: OfficeFormat) -> (&'static [String], u32, u16) {
    let families = match format {
        OfficeFormat::Odt => &DEFAULTS.odt,
        OfficeFormat::Doc | OfficeFormat::Docx => &DEFAULTS.word,
    };
    (families, DEFAULTS.size_pt, DEFAULTS.weight)
}

pub fn pdf_font_families() -> &'static [String] {
    &DEFAULTS.pdf
}
