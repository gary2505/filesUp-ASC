//! Measure the native edit-to-page path without writing the source document.
#[path = "../tests/support/fixture-builder.rs"]
mod fixtures;
use filesup_office::*;
use std::time::Instant;
use unicode_segmentation::UnicodeSegmentation;

fn summary(name: &str, values: &mut [f64]) {
    values.sort_by(f64::total_cmp);
    println!(
        "summary,{name},p50={:.2},p95={:.2},max={:.2}",
        values[values.len() / 2],
        values[(values.len() * 95).div_ceil(100).saturating_sub(1)],
        values[values.len() - 1]
    );
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let path = std::env::args().nth(1);
    let samples = std::env::args()
        .nth(2)
        .and_then(|value| value.parse::<usize>().ok())
        .unwrap_or(40)
        .clamp(2, 200)
        / 2
        * 2;
    let cold = Instant::now();
    let mut session = match path {
        Some(path) if path == "--large" => {
            let paragraphs = "<w:p><w:r><w:t>Large document testing paragraph with repeated words to wrap across lines and pages.</w:t></w:r></w:p>".repeat(800);
            let xml = format!(
                r#"<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:body>{paragraphs}<w:sectPr><w:pgSz w:w="11906" w:h="16838"/></w:sectPr></w:body></w:document>"#
            );
            OfficeEngine::default().open(
                fixtures::with_part(&fixtures::docx(false), "word/document.xml", xml.as_bytes()),
                "large.docx",
            )?
        }
        Some(path) => OfficeEngine::default().open_path(path)?,
        None => OfficeEngine::default().open(fixtures::docx(false), "typing.docx")?,
    };
    println!("cold,open_ms={:.2}", cold.elapsed().as_secs_f64() * 1000.0);
    let paragraph = session
        .read_blocks(0, 200)?
        .into_iter()
        .find(|paragraph| !paragraph.text.is_empty())
        .ok_or("No text to edit")?;
    let symbol = paragraph.text.chars().next().unwrap().to_string();
    let start = Position {
        paragraph: paragraph.id.clone(),
        utf8_offset: 0,
    };
    let mut revision = Revision(0);
    let initial = Selection {
        anchor: start.clone(),
        focus: start.clone(),
    };
    let cold = Instant::now();
    session.surface(
        revision,
        SurfaceRequest::Selection {
            selection: Some(initial),
        },
    )?;
    println!(
        "cold,layout_ms={:.2},pages={}",
        cold.elapsed().as_secs_f64() * 1000.0,
        session.layout(revision)?.len()
    );
    let cold = Instant::now();
    let original_page = session.render_page(revision, 0, 96.0)?;
    println!(
        "cold,render_ms={:.2}",
        cold.elapsed().as_secs_f64() * 1000.0
    );
    let mut metrics: [Vec<f64>; 4] = std::array::from_fn(|_| Vec::new());
    println!("edit,apply_ms,info_ms,read_ms,surface_ms,layout_ms,render_ms,total_ms,png_bytes");
    for index in 0..samples {
        let deleting = index % 2 == 0;
        let selection = Selection {
            anchor: start.clone(),
            focus: Position {
                paragraph: paragraph.id.clone(),
                utf8_offset: if deleting { symbol.len() as u32 } else { 0 },
            },
        };
        let started = Instant::now();
        let result = session.apply(EditRequest {
            expected_revision: revision,
            operation_id: format!("typing-bench-{index}"),
            command: EditCommand::EditSelection {
                selection,
                text: if deleting {
                    String::new()
                } else {
                    symbol.clone()
                },
                kind: if deleting {
                    EditKind::Delete
                } else {
                    EditKind::Typing
                },
            },
        })?;
        revision = result.revision;
        let applied = started.elapsed().as_secs_f64() * 1000.0;
        let stage = Instant::now();
        session.info();
        let info = stage.elapsed().as_secs_f64() * 1000.0;
        let stage = Instant::now();
        session.read_nodes(&result.changed_nodes)?;
        let read = stage.elapsed().as_secs_f64() * 1000.0;
        let stage = Instant::now();
        session.surface(
            revision,
            SurfaceRequest::Selection {
                selection: result.selection,
            },
        )?;
        let surface = stage.elapsed().as_secs_f64() * 1000.0;
        let preview_ready = started.elapsed().as_secs_f64() * 1000.0;
        let stage = Instant::now();
        session.layout(revision)?;
        let layout = stage.elapsed().as_secs_f64() * 1000.0;
        let stage = Instant::now();
        let page = session.render_page(revision, 0, 96.0)?;
        let render = stage.elapsed().as_secs_f64() * 1000.0;
        for (metric, value) in metrics
            .iter_mut()
            .zip([applied, surface, render, preview_ready])
        {
            metric.push(value);
        }
        println!(
            "{},{applied:.2},{info:.2},{read:.2},{surface:.2},{layout:.2},{render:.2},{:.2},{}",
            if deleting { "delete" } else { "insert" },
            started.elapsed().as_secs_f64() * 1000.0,
            page.png.len()
        );
        if !deleting {
            assert_eq!(
                page.png, original_page.png,
                "Restoring the symbol must restore the rendered page"
            );
        }
    }
    for (name, metric) in [
        "native_apply_ms",
        "layout_caret_svg_ms",
        "raster_png_ms",
        "native_preview_ready_ms",
    ]
    .into_iter()
    .zip(&mut metrics)
    {
        summary(name, metric);
    }
    let mut navigation = Vec::new();
    for index in 0..100 {
        let began = Instant::now();
        let surface = session.surface(
            revision,
            SurfaceRequest::Move {
                direction: if index % 2 == 0 {
                    NavigationDirection::Down
                } else {
                    NavigationDirection::Up
                },
                extend: false,
                goal_x: None,
            },
        )?;
        assert!(surface.preview.is_none());
        navigation.push(began.elapsed().as_secs_f64() * 1000.0);
    }
    summary("cached_navigation_ms", &mut navigation);
    assert_eq!(
        session.read_nodes(&[paragraph.id.clone()])?[0].text,
        paragraph.text
    );
    let mut caret = Position {
        paragraph: paragraph.id.clone(),
        utf8_offset: paragraph.text.len() as u32,
    };
    let sequence: String = (0..150)
        .map(|index| ["a", "é", "👩‍💻", "中"][index % 4])
        .collect();
    let rapid = Instant::now();
    for (index, symbol) in sequence.graphemes(true).enumerate() {
        let result = session.apply(EditRequest {
            expected_revision: revision,
            operation_id: format!("rapid-{index}"),
            command: EditCommand::EditSelection {
                selection: Selection {
                    anchor: caret.clone(),
                    focus: caret,
                },
                text: symbol.to_string(),
                kind: EditKind::Typing,
            },
        })?;
        revision = result.revision;
        caret = result.selection.unwrap().focus;
    }
    assert_eq!(
        session.read_nodes(&[paragraph.id])?[0].text,
        format!("{}{}", paragraph.text, sequence)
    );
    println!(
        "correctness,rapid_unicode=PASS,elapsed_ms={:.2}",
        rapid.elapsed().as_secs_f64() * 1000.0
    );
    Ok(())
}
