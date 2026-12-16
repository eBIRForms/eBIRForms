//! Every committed form paints its lines (borders, rules, comb ticks and
//! dividers) after the fills around them, so no later fill can wipe part of a
//! line at any output resolution.

use std::collections::BTreeMap;

use bir_sheet::{Op, RectOp};

const LINE_MAX_PT: f64 = 2.0;
const TOUCH_PT: f64 = 0.02;
const ALONG_MIN_PT: f64 = 1.0;

fn paints(colour: &str) -> bool {
    !colour.is_empty() && colour != "none"
}

fn is_line(op: &RectOp) -> bool {
    let thin = op.w.min(op.h);
    paints(&op.fill) && thin > 0.0 && thin <= LINE_MAX_PT && op.w.max(op.h) >= 2.0 * thin
}

/// Lines a later fill touches, half-covers or fully covers across their width
/// over more than a point of their length.
fn overpainted(ops: &[Op]) -> [Vec<String>; 3] {
    let rects: Vec<&RectOp> = ops
        .iter()
        .filter_map(|op| match op {
            Op::Rect(rect) => Some(rect),
            _ => None,
        })
        .collect();
    let mut found: [Vec<String>; 3] = Default::default();
    for (index, line) in rects.iter().enumerate() {
        if !is_line(line) {
            continue;
        }
        let vertical = line.h > line.w;
        let later = rects[index + 1..].iter().enumerate().filter(|(_, area)| {
            area.w.min(area.h) > LINE_MAX_PT && paints(&area.fill) && area.matrix == line.matrix
        });
        for (offset, area) in later {
            let repainted = rects[index + 1 + offset + 1..]
                .iter()
                .any(|copy| copy == line);
            if repainted {
                continue;
            }
            let (across, along, width) = if vertical {
                (
                    (line.x + line.w).min(area.x + area.w) - line.x.max(area.x),
                    (line.y + line.h).min(area.y + area.h) - line.y.max(area.y),
                    line.w,
                )
            } else {
                (
                    (line.y + line.h).min(area.y + area.h) - line.y.max(area.y),
                    (line.x + line.w).min(area.x + area.w) - line.x.max(area.x),
                    line.h,
                )
            };
            if along <= ALONG_MIN_PT || across < -TOUCH_PT {
                continue;
            }
            let kind = if across <= TOUCH_PT {
                0
            } else if across < width - TOUCH_PT {
                1
            } else {
                2
            };
            found[kind].push(format!(
                "line {:.2},{:.2} {:.2}x{:.2} under {} {:.2},{:.2} {:.2}x{:.2}",
                line.x, line.y, line.w, line.h, area.fill, area.x, area.y, area.w, area.h
            ));
            break;
        }
    }
    found
}

fn check(
    label: &str,
    filled: &bir_sheet::FilledSheet,
    failures: &mut Vec<String>,
    totals: &mut [usize; 3],
) {
    let pages = bir_sheet::layout(filled).expect("layout");
    for (page_index, page) in pages.iter().enumerate() {
        let found = overpainted(&page.ops);
        for (kind, hits) in found.iter().enumerate() {
            totals[kind] += hits.len();
            for hit in hits.iter().take(2) {
                failures.push(format!("{label} page {}: {hit}", page_index + 1));
            }
        }
    }
}

#[test]
fn no_line_on_any_form_is_painted_over_by_a_later_fill() {
    let slugs = bir_sheet::embedded_slugs();
    assert_eq!(slugs.len(), 44, "{slugs:?}");
    let mut failures = Vec::new();
    let mut totals = [0usize; 3];
    for slug in &slugs {
        let sheet = bir_sheet::embedded_sheet(slug).expect("embedded sheet");
        let filled = bir_sheet::fill_sheet(&sheet, &BTreeMap::new()).expect("blank fill");
        check(
            &format!("{slug} blank"),
            &filled,
            &mut failures,
            &mut totals,
        );
    }
    for sample in bir_sheet_test_fixtures::print_map_samples() {
        let sheet = bir_sheet::embedded_sheet(sample.slug).expect("embedded sheet");
        let filled = bir_sheet::fill_sheet(&sheet, &sample.fields).expect("sample fill");
        check(&sample.sample, &filled, &mut failures, &mut totals);
    }
    assert_eq!(
        totals,
        [0, 0, 0],
        "lines painted over by a later fill (touched / half covered / fully covered):\n{}",
        failures.join("\n")
    );
}

fn rect(x: f64, y: f64, w: f64, h: f64, fill: &str) -> RectOp {
    serde_json::from_value(serde_json::json!({
        "x": x, "y": y, "w": w, "h": h, "fill": fill, "stroke": "", "stroke_width": 0.0,
        "matrix": [1.0, 0.0, 0.0, 1.0, 0.0, 0.0]
    }))
    .expect("rect op")
}

#[test]
fn the_check_sees_a_background_painted_over_its_border() {
    let line = rect(10.0, 0.0, 0.5, 20.0, "#000000");
    let background = rect(10.0, 0.0, 30.0, 20.0, "#ffffff");
    let found = overpainted(&[Op::Rect(line), Op::Rect(background)]);
    assert_eq!([found[0].len(), found[1].len(), found[2].len()], [0, 0, 1]);
}
