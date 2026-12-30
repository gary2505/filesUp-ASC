//! PDF FreeText annotations retain Unicode Contents and a self-contained
//! vector appearance. Readers can display the same glyphs without local fonts.
use super::{clone_page_annots, parse_annotation_color, resolve_page_box_for_object};
use fontdb::{Database, Family, Query, Style, Weight};
use lopdf::{dictionary, Document, Object, ObjectId, Stream, StringFormat};
use rustybuzz::ttf_parser::{GlyphId, OutlineBuilder};
use rustybuzz::{Face, UnicodeBuffer};
use serde::Deserialize;
use std::collections::BTreeSet;
use std::fmt::Write;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PdfTextInput {
    id: String,
    page_number: u32,
    x: f32,
    y: f32,
    width: f32,
    height: f32,
    text: String,
    font_family: String,
    font_size: f32,
    font_weight: u16,
    font_style: String,
    color: String,
    fill_color: Option<String>,
    opacity: f32,
    underline: bool,
    strikethrough: bool,
    text_align: String,
    line_height: f32,
    letter_spacing: f32,
    rotation: f32,
    text_stroke_color: Option<String>,
    text_stroke_width: f32,
}

impl PdfTextInput {
    fn validate(&self) -> Result<(), String> {
        if self.text.trim().is_empty()
            || self.text.len() > 65_536
            || self.id.len() > 256
            || self.font_family.len() > 256
            || !(4.0..=1024.0).contains(&self.font_size)
            || !(0.5..=8.0).contains(&self.line_height)
            || !(0.0..=1.0).contains(&self.opacity)
            || !(-100.0..=100.0).contains(&self.letter_spacing)
            || !(0.0..=100.0).contains(&self.text_stroke_width)
            || !self.rotation.is_finite()
            || self.width <= 0.0
            || self.height <= 0.0
            || ![self.x, self.y, self.width, self.height]
                .iter()
                .all(|v| (0.0..=1.0).contains(v))
        {
            return Err("pdf_text_invalid".into());
        }
        Ok(())
    }
}

struct Path<'a> {
    stream: &'a mut String,
    x: f32,
    y: f32,
    scale: f32,
    last: (f32, f32),
}

impl Path<'_> {
    fn point(&self, x: f32, y: f32) -> (f32, f32) {
        (self.x + x * self.scale, self.y + y * self.scale)
    }
}

impl OutlineBuilder for Path<'_> {
    fn move_to(&mut self, x: f32, y: f32) {
        self.last = (x, y);
        let (x, y) = self.point(x, y);
        writeln!(self.stream, "{x:.3} {y:.3} m").unwrap();
    }
    fn line_to(&mut self, x: f32, y: f32) {
        self.last = (x, y);
        let (x, y) = self.point(x, y);
        writeln!(self.stream, "{x:.3} {y:.3} l").unwrap();
    }
    fn quad_to(&mut self, cx: f32, cy: f32, x: f32, y: f32) {
        let (a, b) = self.last;
        self.curve_to(
            (a + 2.0 * cx) / 3.0,
            (b + 2.0 * cy) / 3.0,
            (x + 2.0 * cx) / 3.0,
            (y + 2.0 * cy) / 3.0,
            x,
            y,
        );
    }
    fn curve_to(&mut self, ax: f32, ay: f32, bx: f32, by: f32, x: f32, y: f32) {
        self.last = (x, y);
        let (ax, ay) = self.point(ax, ay);
        let (bx, by) = self.point(bx, by);
        let (x, y) = self.point(x, y);
        writeln!(
            self.stream,
            "{ax:.3} {ay:.3} {bx:.3} {by:.3} {x:.3} {y:.3} c"
        )
        .unwrap();
    }
    fn close(&mut self) {
        self.stream.push_str("h\n");
    }
}

fn color(value: &str) -> String {
    let [r, g, b] = parse_annotation_color(value.get(..7).unwrap_or(value));
    format!("{r:.4} {g:.4} {b:.4}")
}

fn appearance(
    face: &Face<'_>,
    input: &PdfTextInput,
    width: f32,
    height: f32,
) -> Result<String, String> {
    let size = input.font_size * 0.75;
    let scale = size / face.units_per_em() as f32;
    let spacing = input.letter_spacing * 0.75;
    let step = size * input.line_height;
    let mut stream = String::from("q /Opacity gs\n");
    if let Some(fill) = &input.fill_color {
        writeln!(stream, "{} rg 0 0 {width:.3} {height:.3} re f", color(fill)).unwrap();
    }
    writeln!(stream, "{} rg", color(&input.color)).unwrap();
    let stroke = input
        .text_stroke_color
        .as_ref()
        .filter(|_| input.text_stroke_width > 0.0);
    if let Some(stroke) = stroke {
        writeln!(
            stream,
            "{} RG {:.3} w",
            color(stroke),
            input.text_stroke_width * 0.75
        )
        .unwrap();
    }
    let mut baseline = height - 3.0 - face.ascender() as f32 * scale;
    for line in input.text.lines() {
        let mut buffer = UnicodeBuffer::new();
        buffer.push_str(line);
        buffer.guess_segment_properties();
        let glyphs = rustybuzz::shape(face, &[], buffer);
        if glyphs.glyph_infos().iter().any(|g| g.glyph_id == 0) {
            return Err("pdf_text_missing_glyph".into());
        }
        let advance = glyphs
            .glyph_positions()
            .iter()
            .map(|p| p.x_advance as f32 * scale + spacing)
            .sum::<f32>();
        let length = (advance - spacing).max(0.0);
        let mut x = match input.text_align.as_str() {
            "center" => (width - length) / 2.0,
            "right" => width - length - 4.5,
            _ => 4.5,
        };
        let start = x;
        if x < 0.0 || x + length > width || baseline + face.descender() as f32 * scale < 0.0 {
            return Err("pdf_text_overflow".into());
        }
        for (glyph, pos) in glyphs.glyph_infos().iter().zip(glyphs.glyph_positions()) {
            let mut path = Path {
                stream: &mut stream,
                x: x + pos.x_offset as f32 * scale,
                y: baseline + pos.y_offset as f32 * scale,
                scale,
                last: (0.0, 0.0),
            };
            let bounds = face.outline_glyph(GlyphId(glyph.glyph_id as u16), &mut path);
            if bounds.is_none() && !line[glyph.cluster as usize..].starts_with(char::is_whitespace)
            {
                return Err("pdf_text_missing_glyph".into());
            }
            if bounds.is_some() {
                stream.push_str(if stroke.is_some() { "B\n" } else { "f\n" });
            }
            x += pos.x_advance as f32 * scale + spacing;
        }
        for (enabled, y) in [
            (input.underline, baseline - size * 0.1),
            (input.strikethrough, baseline + size * 0.3),
        ] {
            if enabled {
                writeln!(
                    stream,
                    "{start:.3} {y:.3} {length:.3} {:.3} re f",
                    size * 0.06
                )
                .unwrap();
            }
        }
        baseline -= step;
    }
    stream.push_str("Q\n");
    Ok(stream)
}

fn render(
    db: &Database,
    input: &PdfTextInput,
    width: f32,
    height: f32,
) -> Result<(String, String), String> {
    let requested = input.font_family.trim_matches([' ', '\'', '"']);
    let defaults = filesup_office::pdf_font_families();
    let families = std::iter::once(requested)
        .chain(defaults.iter().map(String::as_str))
        .chain(["Segoe UI", "DejaVu Sans"]);
    let mut tried = BTreeSet::new();
    let style = if input.font_style == "italic" {
        Style::Italic
    } else {
        Style::Normal
    };
    let weight = Weight(input.font_weight);
    for family in families {
        let Some(id) = db.query(&Query {
            families: &[Family::Name(family)],
            weight,
            style,
            ..Default::default()
        }) else {
            continue;
        };
        if !tried.insert(id) {
            continue;
        }
        let Some(info) = db.face(id) else { continue };
        let Some(result) = db
            .with_face_data(id, |bytes, index| {
                let face = Face::from_slice(bytes, index)?;
                if !face.is_outline_embedding_allowed()
                    || input
                        .text
                        .chars()
                        .any(|ch| !ch.is_control() && face.glyph_index(ch).is_none())
                {
                    return None;
                }
                Some(appearance(&face, input, width, height))
            })
            .flatten()
        else {
            continue;
        };
        if matches!(&result, Err(error) if error == "pdf_text_missing_glyph") {
            continue;
        }
        let actual = &info.families[0].0;
        let warning = if actual.eq_ignore_ascii_case(requested)
            && info.style == style
            && info.weight == weight
        {
            String::new()
        } else {
            format!(
                "{requested} → {actual} ({}, {:?})",
                info.weight.0, info.style
            )
        };
        return Ok((result?, warning));
    }
    Err("pdf_text_missing_glyph".into())
}

fn page_rotation(doc: &Document, mut id: ObjectId) -> i32 {
    for _ in 0..32 {
        let Ok(dict) = doc.get_dictionary(id) else {
            break;
        };
        if let Ok(value) = dict.get(b"Rotate").and_then(Object::as_i64) {
            return (value as i32).rem_euclid(360);
        }
        let Ok(parent) = dict.get(b"Parent").and_then(Object::as_reference) else {
            break;
        };
        id = parent;
    }
    0
}

fn add_text(
    doc: &mut Document,
    page: ObjectId,
    input: &PdfTextInput,
    db: &Database,
) -> Result<String, String> {
    input.validate()?;
    let [left, bottom, right, top] = resolve_page_box_for_object(doc, page)?;
    let rotation = page_rotation(doc, page);
    let (pw, ph) = if rotation % 180 == 0 {
        (right - left, top - bottom)
    } else {
        (top - bottom, right - left)
    };
    let width = pw * input.width;
    let height = ph * input.height;
    let (x, y) = (input.x * pw, input.y * ph);
    let (tx, ty) = match rotation {
        90 => (left + y, bottom + x),
        180 => (right - x, bottom + y),
        270 => (right - y, top - x),
        _ => (left + x, top - y),
    };
    let (sin, cos) = (rotation as f32 - input.rotation).to_radians().sin_cos();
    let transform = |u: f32, v: f32| (tx + u * cos + v * sin, ty + u * sin - v * cos);
    let points = [
        transform(0.0, 0.0),
        transform(width, 0.0),
        transform(0.0, height),
        transform(width, height),
    ];
    let (mut x0, mut y0, mut x1, mut y1) = (tx, ty, tx, ty);
    for (x, y) in points {
        x0 = x0.min(x);
        y0 = y0.min(y);
        x1 = x1.max(x);
        y1 = y1.max(y);
    }
    if !width.is_finite()
        || !height.is_finite()
        || width <= 0.0
        || height <= 0.0
        || x0 < left - 0.01
        || y0 < bottom - 0.01
        || x1 > right + 0.01
        || y1 > top + 0.01
    {
        return Err("pdf_text_overflow".into());
    }
    let (content, warning) = render(db, input, width, height)?;
    let (origin_x, origin_y) = transform(0.0, height);
    let resources = dictionary! {
        "ExtGState" => dictionary! { "Opacity" => dictionary! { "ca" => input.opacity, "CA" => input.opacity } }
    };
    let appearance = doc.add_object(Stream::new(dictionary! {
        "Type" => "XObject", "Subtype" => "Form", "FormType" => 1,
        "BBox" => vec![0.into(), 0.into(), width.into(), height.into()],
        "Matrix" => vec![cos.into(), sin.into(), (-sin).into(), cos.into(), (origin_x - x0).into(), (origin_y - y0).into()],
        "Resources" => resources
    }, content.into_bytes()));
    let mut contents = vec![0xfe, 0xff];
    contents.extend(input.text.encode_utf16().flat_map(u16::to_be_bytes));
    let annot = doc.add_object(dictionary! {
        "Type" => "Annot", "Subtype" => "FreeText", "F" => 4,
        "NM" => Object::string_literal(input.id.clone()),
        "Rect" => vec![x0.into(), y0.into(), x1.into(), y1.into()],
        "Contents" => Object::String(contents, StringFormat::Hexadecimal),
        "DA" => Object::string_literal(format!("/Helv {:.3} Tf {} rg", input.font_size * 0.75, color(&input.color))),
        "AP" => dictionary! { "N" => appearance },
        "Border" => vec![0.into(), 0.into(), 0.into()]
    });
    let mut annots = clone_page_annots(doc, doc.get_dictionary(page).map_err(|e| e.to_string())?);
    annots.push(annot.into());
    doc.get_object_mut(page)
        .and_then(Object::as_dict_mut)
        .map_err(|e| e.to_string())?
        .set("Annots", annots);
    Ok(warning)
}

pub(super) fn export(doc: &mut Document, items: &[PdfTextInput]) -> Result<Vec<String>, String> {
    if items.is_empty() {
        return Ok(Vec::new());
    }
    let pages = doc.get_pages();
    let mut db = Database::new();
    db.load_system_fonts();
    let mut warnings = BTreeSet::new();
    for item in items {
        let page = pages
            .get(&item.page_number)
            .ok_or("pdf_page_out_of_range")?;
        let warning = add_text(doc, *page, item, &db)?;
        if !warning.is_empty() {
            warnings.insert(warning);
        }
    }
    Ok(warnings.into_iter().collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::commands::pdf::{blank_pdf, pdf_export_highlights, pdf_revision};

    fn input(text: &str) -> PdfTextInput {
        PdfTextInput {
            id: "text-1".into(),
            page_number: 1,
            x: 0.2,
            y: 0.1,
            width: 0.5,
            height: 0.2,
            text: text.into(),
            font_family: "Arial".into(),
            font_size: 16.0,
            font_weight: 700,
            font_style: "italic".into(),
            color: "#336699".into(),
            fill_color: None,
            opacity: 1.0,
            underline: true,
            strikethrough: true,
            text_align: "left".into(),
            line_height: 1.25,
            letter_spacing: 0.0,
            rotation: 0.0,
            text_stroke_color: None,
            text_stroke_width: 0.0,
        }
    }

    fn source(dir: &std::path::Path) -> String {
        let path = dir.join("source.pdf");
        blank_pdf(vec![0.into(), 0.into(), 612.into(), 792.into()])
            .save(&path)
            .unwrap();
        path.to_string_lossy().into_owned()
    }

    #[test]
    fn save_copy_and_reopen_unicode_text_and_appearance() {
        let dir = tempfile::tempdir().unwrap();
        let path = source(dir.path());
        let original = std::fs::read(&path).unwrap();
        let copy = dir.path().join("copy.pdf");
        let text = "Café Привет";
        let mut annotation = input(text);
        annotation.font_family = "Missing test face".into();
        let result = pdf_export_highlights(
            path.clone(),
            vec![],
            Some(copy.to_string_lossy().into_owned()),
            None,
            Some(vec![annotation]),
            None,
        )
        .unwrap();
        assert!(result.substitutions[0].starts_with("Missing test face →"));
        assert_eq!(original, std::fs::read(&path).unwrap());
        let reopened = Document::load(&copy).unwrap();
        let page = reopened.get_dictionary(reopened.get_pages()[&1]).unwrap();
        let annotation = reopened
            .get_dictionary(
                page.get(b"Annots").unwrap().as_array().unwrap()[0]
                    .as_reference()
                    .unwrap(),
            )
            .unwrap();
        assert_eq!(
            annotation.get(b"Subtype").unwrap().as_name().unwrap(),
            b"FreeText"
        );
        let contents = annotation.get(b"Contents").unwrap().as_str().unwrap();
        assert_eq!(&contents[..2], &[0xfe, 0xff]);
        let decoded = contents[2..]
            .chunks_exact(2)
            .map(|b| u16::from_be_bytes([b[0], b[1]]))
            .collect::<Vec<_>>();
        assert_eq!(String::from_utf16(&decoded).unwrap(), text);
        let ap = annotation
            .get(b"AP")
            .unwrap()
            .as_dict()
            .unwrap()
            .get(b"N")
            .unwrap()
            .as_reference()
            .unwrap();
        let stream = reopened.get_object(ap).unwrap().as_stream().unwrap();
        let appearance =
            lopdf::content::Content::decode(&stream.get_plain_content().unwrap()).unwrap();
        assert!(appearance.operations.iter().any(|op| op.operator == "c"));
        assert!(
            appearance
                .operations
                .iter()
                .filter(|op| op.operator == "re")
                .count()
                >= 2
        );
    }

    #[test]
    fn invalid_glyph_overflow_and_stale_revision_leave_the_file_intact() {
        let dir = tempfile::tempdir().unwrap();
        let path = source(dir.path());
        let original = std::fs::read(&path).unwrap();
        let mut overflow = input("Long word");
        overflow.width = 0.01;
        for (item, error) in [
            (input("a\u{10ffff}"), "pdf_text_missing_glyph"),
            (overflow, "pdf_text_overflow"),
        ] {
            let result = pdf_export_highlights(
                path.clone(),
                vec![],
                Some(path.clone()),
                None,
                Some(vec![item]),
                Some(vec![1, 1]),
            );
            assert_eq!(result.err().unwrap(), error);
            assert_eq!(original, std::fs::read(&path).unwrap());
        }
        let result = pdf_export_highlights(
            path.clone(),
            vec![],
            Some(path.clone()),
            Some("stale".into()),
            Some(vec![input("Hello")]),
            None,
        );
        assert!(result.is_err());
        assert_eq!(original, std::fs::read(&path).unwrap());
        let revision = pdf_revision(std::path::Path::new(&path)).unwrap();
        pdf_export_highlights(
            path.clone(),
            vec![],
            Some(path.clone()),
            Some(revision),
            Some(vec![input("Hello")]),
            Some(vec![1, 1]),
        )
        .unwrap();
        let doc = Document::load(path).unwrap();
        assert_eq!(doc.get_pages().len(), 2);
        assert!(doc
            .get_dictionary(doc.get_pages()[&1])
            .unwrap()
            .has(b"Annots"));
    }
}
