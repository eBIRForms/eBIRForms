//! A value written on a field's own line (a rule drawn inside the cell,
//! clear of its edges) stands over that line, with its last line where it takes more.

use bir_sheet::{RuleData, embedded_sheet, fill_sheet};

fn dark(paint: &str) -> bool {
    paint.strip_prefix('#').is_some_and(|hex| {
        let full: String = if hex.len() == 3 {
            hex.chars().flat_map(|c| [c, c]).collect()
        } else {
            hex.to_string()
        };
        full.len() == 6
            && (0..3)
                .filter_map(|i| u32::from_str_radix(&full[2 * i..2 * i + 2], 16).ok())
                .sum::<u32>()
                < 3 * 128
    })
}

#[test]
fn a_value_on_a_writing_line_stands_over_it() {
    let mut on_lines = 0usize;
    let mut wrapped = Vec::new();
    for sample in bir_sheet_test_fixtures::print_map_samples() {
        let sheet = embedded_sheet(sample.slug).expect("embedded sheet");
        let filled = fill_sheet(&sheet, &sample.fields).expect("filled sheet");
        for page in filled.papers.iter().flat_map(|paper| &paper.pages) {
            for cell in page.cells.iter().filter(|cell| !cell.runs.is_empty()) {
                let c = &cell.cell;
                let line = page.rules.iter().find_map(|rule| match rule {
                    RuleData::Rect(r) => (r.h > 0.0
                        && r.h <= 1.0
                        && dark(&r.fill)
                        && r.y > c.y + 2.0
                        && r.y + r.h < c.y + c.h - 1.5
                        && (r.x + r.w).min(c.x + c.w) - r.x.max(c.x) >= 0.5 * c.w)
                        .then_some(r.y),
                    _ => None,
                });
                let Some(line) = line else {
                    continue;
                };
                on_lines += 1;
                // A text of more lines stands over the line with its last one.
                if cell.runs.iter().any(|run| {
                    let text = &run.text;
                    let lines = text.text.split('\n').count() as f64;
                    let foot = text.y + (text.h + lines * text.line_height) / 2.0;
                    lines > 1.0 && foot > line + 1.0
                }) {
                    wrapped.push(format!("{} {}", sample.sample, c.id));
                }
            }
        }
    }
    assert!(
        on_lines > 0,
        "the samples fill some fields that sit on a writing line"
    );
    assert!(
        wrapped.is_empty(),
        "texts that run over their writing line: {wrapped:?}"
    );
}
