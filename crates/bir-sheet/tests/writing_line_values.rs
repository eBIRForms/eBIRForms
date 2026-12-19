//! A value written on a field's own line (a rule drawn inside the cell,
//! clear of its edges) prints on one line, never as two lines over the rule.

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
fn a_value_on_a_writing_line_prints_on_one_line() {
    let mut on_lines = 0usize;
    let mut wrapped = Vec::new();
    let mut verified_2200m_continuation = false;
    for sample in bir_sheet_test_fixtures::print_map_samples() {
        let sheet = embedded_sheet(sample.slug).expect("embedded sheet");
        let filled = fill_sheet(&sheet, &sample.fields).expect("filled sheet");
        for page in filled.papers.iter().flat_map(|paper| &paper.pages) {
            for cell in page.cells.iter().filter(|cell| !cell.runs.is_empty()) {
                let c = &cell.cell;
                let on_line = page.rules.iter().any(|rule| match rule {
                    RuleData::Rect(r) => {
                        r.h > 0.0
                            && r.h <= 1.0
                            && dark(&r.fill)
                            && r.y > c.y + 2.0
                            && r.y + r.h < c.y + c.h - 1.5
                            && (r.x + r.w).min(c.x + c.w) - r.x.max(c.x) >= 0.5 * c.w
                    }
                    _ => false,
                });
                if !on_line {
                    continue;
                }
                on_lines += 1;
                if cell.runs.iter().any(|run| run.text.text.contains('\n')) {
                    wrapped.push(format!("{} {}", sample.sample, c.id));
                }
                if sample.slug == "2200m-2018"
                    && c.id == "p2c197"
                    && cell.runs.iter().any(|run| run.text.text.ends_with("..."))
                {
                    let in_continuation = filled
                        .papers
                        .iter()
                        .flat_map(|paper| &paper.strips)
                        .filter(|strip| {
                            strip.captions.iter().any(|caption| {
                                caption.text.starts_with("Entries continued from the form")
                            })
                        })
                        .any(|strip| {
                            strip.cells.iter().any(|entry| {
                                entry
                                    .runs
                                    .iter()
                                    .any(|run| run.text.text.contains("SAND AND GRAVEL"))
                            })
                        });
                    assert!(
                        in_continuation,
                        "{} p2c197 full text 'SAND AND GRAVEL' must appear in 'Entries continued from the form'",
                        sample.sample
                    );
                    verified_2200m_continuation = true;
                }
            }
        }
    }
    assert!(
        on_lines > 0,
        "the samples fill some fields that sit on a writing line"
    );
    assert!(
        verified_2200m_continuation,
        "expected a 2200M sample with truncated p2c197 carrying 'SAND AND GRAVEL' in the continuation list"
    );
    assert!(
        wrapped.is_empty(),
        "values printed as two lines over their writing line: {wrapped:?}"
    );
}
