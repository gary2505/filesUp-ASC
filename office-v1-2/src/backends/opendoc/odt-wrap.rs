//! Emergency breaks for long Writer tokens. Keep the original glyph clusters
//! and node IDs so selection, editing and export use the same byte offsets.
use casual_doc_layout::{model::ModelRange, shape::ParleyShaper, text::*, units::Twip};

use std::borrow::Cow;

// Flow has already split the requested East Asian and complex-script slots.
// Keep its clusters, byte offsets and explicit installed faces intact.
fn print_fallback(text: &str) -> Option<&'static str> {
    let mut letters = text.chars().filter(|ch| ch.is_alphabetic());
    let script = |ch| match ch {
        '\u{3400}'..='\u{4dbf}' | '\u{4e00}'..='\u{9fff}' => Some("Yu Gothic"),
        '\u{0600}'..='\u{06ff}' | '\u{0750}'..='\u{077f}' | '\u{08a0}'..='\u{08ff}' => {
            Some("DejaVu Sans")
        }
        _ => None,
    };
    let face = script(letters.next()?)?;
    letters.all(|ch| script(ch) == Some(face)).then_some(face)
}

fn writer_runs<'a, 'b>(
    shaper: &ParleyShaper,
    runs: &'a [StyledRun<'b>],
) -> Cow<'a, [StyledRun<'b>]> {
    let mut adjusted = Cow::Borrowed(runs);
    for (i, run) in runs.iter().enumerate() {
        if !run.text.is_ascii()
            && let Some(name) = run.requested_family.as_deref()
            && let Some(family) = print_fallback(&run.text)
            && !shaper.has_family(name)
            && shaper.has_family(family)
        {
            adjusted.to_mut()[i].requested_family = Some(family.into());
        }
    }
    adjusted
}

// A screen face can have no external leading while the print face in
// the same collection has a substantial line gap. Keep the hhea line box
// and reserve the Windows descent below the shared baseline.
fn fallback_leading(shaper: &ParleyShaper, layout: &mut LineLayout) {
    use skrifa::{FontRef, raw::TableProvider};
    let registry = shaper.registry();
    let mut offset = Twip::ZERO;
    for line in &mut layout.lines {
        let old_height = line.height;
        let old_ascent = line.ascent;
        if !line.clip {
            for run in &line.runs {
                let Some(face) = registry.face(run.font) else {
                    continue;
                };
                let Ok(font) = FontRef::from_index(face.bytes.as_slice(), face.index) else {
                    continue;
                };
                let (Ok(head), Ok(hhea), Ok(os)) = (font.head(), font.hhea(), font.os2()) else {
                    continue;
                };
                let em = i64::from(head.units_per_em());
                let gap = i64::from(hhea.line_gap().to_i16());
                if em == 0 || gap <= 0 {
                    continue;
                }
                let metric = |units: i64| {
                    Twip(
                        ((units * i64::from(run.size.0) + em / 2) / em)
                            .clamp(0, i64::from(i32::MAX)) as i32,
                    )
                };
                let height = metric(
                    i64::from(hhea.ascender().to_i16()) - i64::from(hhea.descender().to_i16())
                        + gap,
                );
                if height <= old_height {
                    continue;
                }
                let descent = metric(i64::from(os.us_win_descent()));
                line.ascent = line.ascent.max(height - descent);
                line.descent = line.descent.max(descent);
                line.height = line.height.max(line.ascent + line.descent);
            }
        }
        let shift = offset + (line.ascent - old_ascent);
        for run in &mut line.runs {
            run.origin.y = run.origin.y + shift;
        }
        offset = offset + (line.height - old_height);
    }
}

// A missing regional serif family should retain its Chinese glyph forms.
// Keep the existing print line box and substitute ink only when shaping
// preserves every cluster and advance, including punctuation.
fn simplified_serif(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    let words = || lower.split(|c: char| !c.is_ascii_alphanumeric());
    words().any(|word| matches!(word, "sc" | "hans" | "gb" | "cn"))
        && words().any(|word| matches!(word, "serif" | "song" | "sung"))
}

fn regional_glyphs(
    shaper: &ParleyShaper,
    original: &[StyledRun<'_>],
    adjusted: &[StyledRun<'_>],
    constraints: LineConstraints,
    range: ModelRange,
    layout: &mut LineLayout,
) {
    let mut regional = Cow::Borrowed(adjusted);
    for (i, (source, run)) in original.iter().zip(adjusted).enumerate() {
        if source.requested_family != run.requested_family
            && run.requested_family.as_deref() == Some("Yu Gothic")
            && source
                .requested_family
                .as_deref()
                .is_some_and(simplified_serif)
            && shaper.has_family("SimSun")
        {
            regional.to_mut()[i].requested_family = Some("SimSun".into());
        }
    }
    let Cow::Owned(spans) = regional else { return };
    let alternative = shaper.shape_paragraph(&spans, constraints, range);
    for (line, other) in layout.lines.iter_mut().zip(alternative.lines) {
        if line.range != other.range || line.runs.len() != other.runs.len() {
            continue;
        }
        for (run, substitute) in line.runs.iter_mut().zip(other.runs) {
            if run.font != substitute.font
                && run.origin.x == substitute.origin.x
                && run.glyphs.len() == substitute.glyphs.len()
                && run
                    .glyphs
                    .iter()
                    .zip(&substitute.glyphs)
                    .all(|(a, b)| a.cluster == b.cluster && a.advance == b.advance && b.id != 0)
            {
                run.font = substitute.font;
                run.glyphs = substitute.glyphs;
            }
        }
    }
}

#[test]
fn serif_fallback_respects_region_and_style() {
    assert!(simplified_serif("Noto Serif CJK SC"));
    assert!(simplified_serif("Source Han Serif CN"));
    assert!(!simplified_serif("Noto Sans CJK SC"));
    assert!(!simplified_serif("Noto Serif CJK JP"));
    assert!(!simplified_serif("Noto Serif CJK TC"));
}

#[test]
fn print_fallback_requires_one_script() {
    assert_eq!(print_fallback("文字。"), Some("Yu Gothic"));
    assert_eq!(print_fallback("عَرَبِي"), Some("DejaVu Sans"));
    assert_eq!(print_fallback("Text文字"), None);
    assert_eq!(print_fallback("…"), None);
}

pub(super) struct ParagraphShaper<'a> {
    pub inner: &'a ParleyShaper,
    pub word_defaults: bool,
}

impl LineShaper for ParagraphShaper<'_> {
    fn shape_paragraph(
        &self,
        runs: &[StyledRun<'_>],
        c: LineConstraints,
        range: ModelRange,
    ) -> LineLayout {
        if self.word_defaults {
            let mut layout = self.inner.shape_paragraph(runs, c, range);
            super::word_layout::align(self.inner, &c, &mut layout);
            return layout;
        }
        let adjusted = writer_runs(self.inner, runs);
        let mut layout = self.inner.shape_paragraph(&adjusted, c, range);
        if matches!(adjusted, Cow::Owned(_))
            && c.line_exact.is_none()
            && c.line_at_least.is_none()
            && c.line_height_percent.unwrap_or(100) == 100
            && c.line_grid_pitch.is_none()
        {
            fallback_leading(self.inner, &mut layout);
        }
        if matches!(adjusted, Cow::Owned(_)) {
            regional_glyphs(self.inner, runs, &adjusted, c, range, &mut layout);
        }
        // Writer reserves a square em for a ballot box. A symbol fallback
        // can return a narrower advance, shifting every following word.
        if !c.rtl
            && c.alignment == TextAlignment::Start
            && runs
                .iter()
                .find(|r| !r.text.is_empty())
                .is_some_and(|r| r.text.starts_with(['☐', '☑', '☒']))
            && let [line] = layout.lines.as_mut_slice()
            && let Some(i) = line.runs.iter().position(|r| !r.is_marker)
            && i + 1 < line.runs.len()
            && let [glyph] = line.runs[i].glyphs.as_slice()
            && glyph.advance < line.runs[i].size
        {
            let size = line.runs[i].size;
            let extra = size - glyph.advance;
            line.runs[i].glyphs[0].advance = size;
            for run in &mut line.runs[i + 1..] {
                run.origin.x = run.origin.x + extra;
            }
        }
        // Writer puts external leading for these faces above the baseline. Keep the
        // line advance unchanged so natural spacing and pagination agree.
        if c.line_exact.is_none()
            && c.line_at_least.is_none()
            && c.line_height_percent.unwrap_or(100) >= 100
            && c.line_grid_pitch.is_none()
            && runs.iter().all(|r| {
                r.requested_family.as_deref().is_some_and(|name| {
                    name.eq_ignore_ascii_case("Arial")
                        || name.eq_ignore_ascii_case("Liberation Serif")
                })
            })
        {
            for line in &mut layout.lines {
                let leading = natural_leading(
                    line.height,
                    line.ascent + line.descent,
                    i64::from(c.line_height_percent.unwrap_or(100)),
                );
                if leading > Twip::ZERO && leading.raw() <= line.height.raw() / 10 {
                    line.ascent = line.ascent + leading;
                    for run in &mut line.runs {
                        run.origin.y = run.origin.y + leading;
                    }
                }
            }
        }
        if c.max_width.raw() > 0
            && !c.rtl
            && c.alignment == TextAlignment::Start
            && c.first_line_indent == Twip::ZERO
            && runs
                .iter()
                .all(|r| r.text.bytes().all(|b| b.is_ascii_graphic()))
        {
            wrap(&mut layout, c.max_width);
        } else if !c.rtl
            && c.alignment == TextAlignment::Justify
            && c.max_width > Twip::ZERO
            && runs
                .iter()
                .all(|r| r.text.chars().all(|ch| ch == ' ' || !ch.is_whitespace()))
        {
            fit_final_word(&mut layout, c.max_width);
        }
        layout
    }
    fn shape_paragraph_with_inline_images(
        &self,
        r: &[StyledRun<'_>],
        i: &[InlineImageSpec],
        c: LineConstraints,
        m: ModelRange,
    ) -> LineLayout {
        if i.is_empty() {
            self.shape_paragraph(r, c, m)
        } else {
            self.inner.shape_paragraph_with_inline_images(r, i, c, m)
        }
    }
    fn shape_paragraph_with_inline_objects(
        &self,
        r: &[StyledRun<'_>],
        i: &[InlineImageSpec],
        f: &[InlineFloatSpec],
        c: LineConstraints,
        m: ModelRange,
    ) -> LineLayout {
        if f.is_empty() {
            self.shape_paragraph_with_inline_images(r, i, c, m)
        } else {
            self.inner
                .shape_paragraph_with_inline_objects(r, i, f, c, m)
        }
    }
    fn shape_paragraph_with_rich_inline_objects(
        &self,
        r: &[StyledRun<'_>],
        i: &[InlineImageSpec],
        math: &[InlineMathSpec],
        f: &[InlineFloatSpec],
        c: LineConstraints,
        m: ModelRange,
    ) -> LineLayout {
        if math.is_empty() {
            self.shape_paragraph_with_inline_objects(r, i, f, c, m)
        } else {
            self.inner
                .shape_paragraph_with_rich_inline_objects(r, i, math, f, c, m)
        }
    }
}

fn wrap(layout: &mut LineLayout, width: Twip) {
    if layout.lines.iter().any(|l| {
        l.runs.iter().any(|r| r.is_marker || r.bidi_level != 0)
            || !l.images.is_empty()
            || !l.fields.is_empty()
            || !l.notes.is_empty()
            || !l.text_boxes.is_empty()
            || !l.charts.is_empty()
            || !l.rules.is_empty()
            || !l.tab_extents.is_empty()
            || !l.bars.is_empty()
    }) {
        return;
    }
    if !layout.lines.iter().any(|line| {
        line.runs
            .last()
            .is_some_and(|run| run.glyphs.iter().fold(run.origin.x, |x, g| x + g.advance) > width)
    }) {
        return;
    }
    let mut shift = Twip::ZERO;
    let mut output = Vec::new();
    for mut line in std::mem::take(&mut layout.lines) {
        let mut left = Twip::ZERO;
        let mut previous = None;
        for mut run in std::mem::take(&mut line.runs) {
            let mut pen = run.origin.x;
            let base = run.origin.y;
            let mut part = None;
            for glyph in std::mem::take(&mut run.glyphs) {
                if pen - left + glyph.advance > width
                    && previous.is_some_and(|last| last < glyph.cluster)
                    && glyph.cluster > line.range.start.offset
                    && glyph.cluster < line.range.end.offset
                {
                    let finished = std::mem::take(&mut line.runs);
                    let mut first = line.clone();
                    first.runs = finished;
                    first.range.end.offset = glyph.cluster;
                    first.line_break = LineBreak::Wrap;
                    first.page_break_after = false;
                    output.push(first);
                    line.range.start.offset = glyph.cluster;
                    shift = shift + line.height;
                    left = pen;
                    part = None;
                }
                let idx = *part.get_or_insert_with(|| {
                    run.origin.x = pen - left;
                    run.origin.y = base + shift;
                    line.runs.push(run.clone());
                    line.runs.len() - 1
                });
                pen = pen + glyph.advance;
                previous = Some(glyph.cluster);
                line.runs[idx].glyphs.push(glyph);
            }
        }
        output.push(line);
    }
    layout.lines = output;
}

// Writer puts only the font gap above the baseline. Undo proportional
// paragraph spacing before measuring it, leaving the line advance intact.
fn natural_leading(height: Twip, body: Twip, percent: i64) -> Twip {
    let natural = (i64::from(height.raw()) * 100 + percent / 2) / percent;
    Twip(natural as i32) - body
}

#[test]
fn proportional_leading_keeps_extra_spacing_below_the_line() {
    for (advance, percent) in [(250, 100), (300, 120), (375, 150)] {
        assert_eq!(natural_leading(Twip(advance), Twip(240), percent), Twip(10));
    }
}

// Justifying each line independently can strand the final word when
// rounding advances to twips slightly exceeds the available measure.
// The trailing blank on a wrapped line retains its unexpanded advance.
// Use that width for ordinary spaces and distribute the shortfall evenly.
fn fit_final_word(layout: &mut LineLayout, width: Twip) {
    let [.., line, tail] = layout.lines.as_mut_slice() else {
        return;
    };
    if line.line_break != LineBreak::Wrap
        || tail.line_break != LineBreak::ParagraphEnd
        || line.range.end != tail.range.start
        || line.height != tail.height
    {
        return;
    }
    let ([run], [word]) = (line.runs.as_mut_slice(), tail.runs.as_mut_slice()) else {
        return;
    };
    let Some(blank) = run.glyphs.last() else {
        return;
    };
    if !blank.is_whitespace
        || blank.advance <= Twip::ZERO
        || run.bidi_level != 0
        || word.bidi_level != 0
        || run.is_marker
        || word.is_marker
        || run.font != word.font
        || run.size != word.size
        || word.glyphs.is_empty()
        || word.glyphs.iter().any(|g| g.is_whitespace)
        || run
            .glyphs
            .iter()
            .any(|g| g.is_whitespace && g.id != blank.id)
    {
        return;
    }
    let space = i64::from(blank.advance.raw());
    let mut available = i64::from(width.raw()) - i64::from(run.origin.x.raw());
    let mut count = 0i64;
    for glyph in run.glyphs.iter().chain(&word.glyphs) {
        if glyph.is_whitespace {
            count += 1;
        } else {
            available -= i64::from(glyph.advance.raw());
        }
    }
    // Limit word-space compression to one eighth of the natural blank.
    // Leave letter advances and the original glyph clusters intact.
    if available >= count * space || available * 8 < count * space * 7 {
        return;
    }
    let mut index = 0;
    for glyph in run.glyphs.iter_mut().filter(|g| g.is_whitespace) {
        let next = index + 1;
        glyph.advance = Twip(((available * next / count) - (available * index / count)) as i32);
        index = next;
    }
    word.origin.x = run.glyphs.iter().fold(run.origin.x, |x, g| x + g.advance);
    word.origin.y = run.origin.y;
    line.runs.append(&mut tail.runs);
    line.range.end = tail.range.end;
    line.line_break = tail.line_break;
    line.page_break_after = tail.page_break_after;
    layout.lines.pop();
}

pub(super) fn restore_blank_lines(
    doc: &casual_doc_model::v1::Document,
    shaper: &ParleyShaper,
    block: &mut casual_doc_model::v1::BlockNode,
    width: i32,
) {
    // A blank paragraph mark may have no glyph to supply its height.
    // Measure it on a layout copy and reserve only collapsed lines.
    // After a column break, the trailing fragment belongs to the new column.
    use casual_doc_layout::{
        block::BlockFragment, flow::build_galley_for_blocks, text::LineBreak, units::Twip,
    };
    use casual_doc_model::v1::{BlockNode, BreakKind, InlineNode};
    let BlockNode::Paragraph(p) = &*block else {
        return;
    };
    let hard_break =
        |i: &InlineNode| matches!(i, InlineNode::Break(b) if b.kind == BreakKind::Line);
    let leading = p.inlines.first().is_some_and(hard_break);
    let trailing = p.inlines.iter().rev().take_while(|i| hard_break(i)).count();
    let tabs_only =
        !p.inlines.is_empty() && p.inlines.iter().all(|i| matches!(i, InlineNode::Tab(_)));
    let column_only =
        matches!(p.inlines.as_slice(), [InlineNode::Break(b)] if b.kind == BreakKind::Column);
    let marks = trailing.max(usize::from(tabs_only || column_only));
    if leading || marks > 0 {
        let width = Twip(width);
        let measure = |blocks: &[BlockNode]| build_galley_for_blocks(doc, shaper, blocks, width);
        let measured = measure(std::slice::from_ref(block));
        if let [
            BlockFragment::Paragraph {
                lines, box_metrics, ..
            },
        ] = measured.as_slice()
        {
            let count = lines
                .lines
                .iter()
                .take_while(|l| {
                    l.line_break == LineBreak::Hard && l.height == Twip::ZERO && l.runs.is_empty()
                })
                .count();
            let missing = lines
                .lines
                .iter()
                .rev()
                .take(marks)
                .take_while(|l| l.height == Twip::ZERO && l.runs.is_empty())
                .count();
            let mut after = 0;
            if missing > 0 {
                let mut mark = p.clone();
                mark.inlines.clear();
                let empty = measure(&[BlockNode::Paragraph(mark)]);
                if let [BlockFragment::Paragraph { lines, .. }] = empty.as_slice() {
                    after = lines.height().raw().saturating_mul(missing as i32);
                }
            }
            if let BlockNode::Paragraph(copy) = block {
                if leading
                    && count > 0
                    && let Some(next) = lines.lines.get(count)
                    && !next.runs.is_empty()
                    && next.height > Twip::ZERO
                {
                    let extra = next.height.raw().saturating_mul(count as i32);
                    copy.properties.spacing.get_or_insert_default().before_twips =
                        Some(box_metrics.space_before.raw().saturating_add(extra));
                }
                if after > 0 {
                    copy.properties.spacing.get_or_insert_default().after_twips =
                        Some(box_metrics.space_after.raw().saturating_add(after));
                }
            }
        }
    }
}
