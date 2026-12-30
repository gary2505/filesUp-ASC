use super::{ListStyles, ModelOutcome, NumberFormat, ParagraphDraft, Reporter};
use std::collections::BTreeMap;

// Synchronized alphabetic numbering continues Z, AA, BB, ... rather than AA, AB.
fn letters(value: usize, base: u8) -> Option<String> {
    let index = value.checked_sub(1)?;
    let count = index / 26 + 1;
    (count <= 255).then(|| {
        char::from(base + (index % 26) as u8)
            .to_string()
            .repeat(count)
    })
}

pub(super) fn apply(
    paragraphs: &mut [ParagraphDraft],
    styles: &ListStyles,
    overrides: &BTreeMap<(usize, u8), u16>,
    reporter: &mut Reporter,
) {
    if !styles.values().flat_map(|s| s.values()).any(|l| l.sync) {
        return;
    }
    let mut next = paragraphs
        .iter()
        .filter_map(|p| p.numbering.as_ref().map(|n| n.instance))
        .max()
        .unwrap_or_default();
    let mut counters = BTreeMap::<usize, BTreeMap<u8, usize>>::new();
    for n in paragraphs.iter_mut().filter_map(|p| p.numbering.as_mut()) {
        let levels = counters.entry(n.instance).or_default();
        levels.retain(|&depth, _| depth <= n.level);
        let Some(level) = n
            .style_name
            .as_ref()
            .and_then(|s| styles.get(s))
            .and_then(|s| s.get(&n.level))
        else {
            continue;
        };
        if !level.sync {
            continue;
        }
        let base = match level.num_fmt {
            NumberFormat::UpperLetter => b'A',
            NumberFormat::LowerLetter => b'a',
            _ => continue,
        };
        let counter = levels.entry(n.level).or_insert_with(|| {
            usize::from(
                *overrides
                    .get(&(n.instance, n.level))
                    .unwrap_or(&level.start),
            )
        });
        let value = *counter;
        *counter += 1;
        if value <= 26 {
            continue;
        }
        let token = format!("%{}", u16::from(n.level) + 1);
        if let Some(label) = letters(value, base)
            .filter(|_| level.lvl_text.matches('%').count() == 1 && level.lvl_text.contains(&token))
            .map(|s| level.lvl_text.replace(&token, &s))
            .filter(|s| s.len() <= 255)
        {
            next += 1;
            n.instance = next;
            n.sync_label = Some(label);
        } else {
            reporter.report(
                "odf.attribute.style.num-letter-sync".into(),
                ModelOutcome::Degraded,
            );
        }
    }
}

#[test]
fn synchronized_letters_repeat_the_same_character() {
    assert_eq!(letters(35, b'A').as_deref(), Some("II"));
    assert_eq!(letters(61, b'a').as_deref(), Some("iii"));
    assert_eq!(letters(6631, b'A'), None);
}
