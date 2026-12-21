//! Every page and continuation strip of the print samples, placed as
//! `layout` hands them to the painters: the ink of a one-line value keeps
//! clear of the line drawn under its box.

use std::collections::BTreeMap;

use super::{
    PX_PER_PT, VALUE_INK_CLEAR_PT, ink_over_baseline, ink_under_baseline, line_over,
    line_under_box, placed_values, row_lines, value_baseline,
};
use crate::model::{FilledCell, FilledSheet, FlowPlacement, RuleData, TextData};

/// One form page or flow strip: its name, cells, rules, transform and top in
/// the printed document.
type Frame<'a> = (String, &'a [FilledCell], &'a [RuleData], [f64; 6], f64);

fn frames(filled: &FilledSheet) -> Vec<Frame<'_>> {
    let mut frames = Vec::new();
    let mut tops: Vec<f64> = Vec::new();
    let mut next_top = 0.0;
    for paper in &filled.papers {
        let paper_base = tops.len();
        for page in &paper.pages {
            frames.push((
                format!("p{}", tops.len() + 1),
                page.cells.as_slice(),
                page.rules.as_slice(),
                page.transform,
                next_top,
            ));
            tops.push(next_top);
            next_top += paper.height;
        }
        for strip in &paper.strips {
            let top = match strip.placement {
                FlowPlacement::Overlay { page_index } => tops[paper_base + page_index],
                _ => {
                    tops.push(next_top);
                    next_top += paper.height;
                    tops[tops.len() - 1]
                }
            };
            frames.push((
                strip.id.clone(),
                strip.cells.as_slice(),
                strip.rules.as_slice(),
                strip.transform,
                top,
            ));
        }
    }
    frames
}

fn one_line(text: &TextData) -> bool {
    !text.text.trim().is_empty() && !text.text.contains('\n')
}

/// No one-line value of any page or continuation strip of any sample has ink
/// nearer than the floor to the line drawn under its box, the heavy rule
/// along the foot of a box included. A value over a writing line inside its
/// box is another kind and is not counted. The rows too low for their type
/// (the top ink of the row already stands the floor under the line over it)
/// rise as far as that allows; they are named here with the white they keep.
#[test]
fn no_one_line_value_comes_nearer_than_the_floor_to_the_line_under_its_box() {
    let mut values_checked = 0_usize;
    let mut near = Vec::new();
    for sample in bir_sheet_test_fixtures::print_map_samples() {
        let sheet = crate::embedded_sheet(sample.slug).expect("embedded sheet");
        let filled = crate::fill_sheet(&sheet, &sample.fields).expect("sample fill");
        for (frame, cells, rules, matrix, top) in frames(&filled) {
            let lines = row_lines(rules);
            let values = placed_values(cells, rules, matrix, top);
            for (cell, runs) in cells.iter().zip(&values) {
                let Some(line) = line_under_box(&lines, &cell.cell) else {
                    continue;
                };
                for text in runs.iter().filter(|text| one_line(text)) {
                    values_checked += 1;
                    let gap = line - value_baseline(text) - ink_under_baseline(text, &text.text);
                    if gap < VALUE_INK_CLEAR_PT - 1e-6 {
                        near.push(format!(
                            "{} {frame} {}: {gap:.2} pt",
                            sample.sample, cell.cell.id
                        ));
                    }
                }
            }
        }
    }
    assert!(values_checked > 30_000, "{values_checked} values checked");
    let expected: Vec<&str> = VALUES_IN_ROWS_TOO_LOW.lines().map(str::trim).collect();
    assert!(
        near == expected,
        "{} of {values_checked} values nearer than {VALUE_INK_CLEAR_PT} pt to the line under their box:\n{}",
        near.len(),
        near.join("\n")
    );
}

/// 2550Q page 2, three rows of 9.2 pt type in boxes 8.5 and 8.61 pt high:
/// a date's slash stands the floor under the line over the row.
const VALUES_IN_ROWS_TOO_LOW: &str = "2550Q-122025Q1-schedules p2 p2c187: 0.24 pt
    2550Q-122025Q1-schedules p2 p2c188: 0.24 pt
    2550Q-122025Q1-schedules p2 p2c191: 0.24 pt
    2550Q-122025Q1-schedules p2 p2c192: 0.24 pt
    2550Q-122025Q1-schedules p2 p2c196: 0.02 pt
    2550Q-122025Q1-schedules p2 p2c197: 0.02 pt
    2550Q-122025Q1-schedules p2 p2c200: 0.02 pt
    2550Q-122025Q1-schedules p2 p2c201: 0.02 pt
    2550Q-122025Q1-schedules p2 p2c238: -0.09 pt
    2550Q-122025Q1-schedules p2 p2c243: 0.24 pt";

/// The rows raised clear of the line under them, by name: sample, page or
/// strip, and the raise in hundredths of a point with the cells it moves. A
/// raise is less than one pixel, and the top ink of a raised value stays in
/// its box and the floor under the line over it.
#[test]
fn the_rows_raised_clear_of_their_lines_are_these() {
    // (sample, frame, raise) -> cells
    let mut raised: BTreeMap<(String, String, i64), Vec<String>> = BTreeMap::new();
    let mut out_of_bounds = Vec::new();
    for sample in bir_sheet_test_fixtures::print_map_samples() {
        let sheet = crate::embedded_sheet(sample.slug).expect("embedded sheet");
        let filled = crate::fill_sheet(&sheet, &sample.fields).expect("sample fill");
        for (frame, cells, rules, matrix, top) in frames(&filled) {
            let lines = row_lines(rules);
            let values = placed_values(cells, rules, matrix, top);
            let unraised = placed_values(cells, &[], matrix, top);
            for ((cell, runs), before) in cells.iter().zip(&values).zip(&unraised) {
                for (text, before) in runs.iter().zip(before) {
                    let raise = before.anchor_y - text.anchor_y;
                    if raise == 0.0 {
                        continue;
                    }
                    let label = format!("{} {frame} {}", sample.sample, cell.cell.id);
                    let top_ink = value_baseline(text) - ink_over_baseline(text);
                    let ceiling = line_over(&lines, &cell.cell).map_or(cell.cell.y, |line| {
                        (line + VALUE_INK_CLEAR_PT).max(cell.cell.y)
                    });
                    if raise < 0.0 || raise >= 1.0 / PX_PER_PT || top_ink < ceiling - 1e-6 {
                        out_of_bounds.push(format!(
                            "{label}: raised {raise:.2} pt, top ink {top_ink:.2}, ceiling {ceiling:.2}"
                        ));
                    }
                    let cells = raised
                        .entry((
                            sample.sample.clone(),
                            frame.clone(),
                            (raise * 100.0).round() as i64,
                        ))
                        .or_default();
                    if !cells.contains(&cell.cell.id) {
                        cells.push(cell.cell.id.clone());
                    }
                }
            }
        }
    }
    assert!(out_of_bounds.is_empty(), "{}", out_of_bounds.join("\n"));
    let found: Vec<String> = raised
        .iter()
        .map(|((sample, frame, raise), cells)| {
            format!("{sample} {frame} +{raise}: {}", cells.join(" "))
        })
        .collect();
    let expected: Vec<&str> = RAISED_ROWS.lines().map(str::trim).collect();
    assert!(found == expected, "the raised rows:\n{}", found.join("\n"));
}

const RAISED_ROWS: &str =
    "1800-03112025 page-continuation-s0-p0 +14: page-continuation-s0-p0-total-p2c105
    1801-06052025 p2 +4: p2c137 p2c138 p2c139 p2c140 p2c141 p2c142 p2c143 p2c144 p2c145
    1801-06052025 p2 +9: p2c182 p2c183
    1801-06052025 p2 +10: p2c189 p2c190 p2c191
    1801-06052025 p2 +16: p2c124 p2c125
    1801-06052025 p2 +17: p2c245 p2c246
    1801-06052025 p2 +35: p2c230 p2c231 p2c236 p2c237
    1801-06052025 p2 +56: p2c97 p2c98 p2c99 p2c100 p2c101 p2c102
    1801-09152025 p2 +4: p2c137 p2c138 p2c139 p2c140 p2c141 p2c142 p2c143 p2c144 p2c145
    1801-09152025 p2 +9: p2c182 p2c183
    1801-09152025 p2 +10: p2c189 p2c190 p2c191
    1801-09152025 p2 +13: p2c119 p2c120 p2c121 p2c122
    1801-09152025 p2 +16: p2c124 p2c125
    1801-09152025 p2 +17: p2c245 p2c246
    1801-09152025 p2 +34: p2c224 p2c225 p2c226 p2c227 p2c228
    1801-09152025 p2 +35: p2c230 p2c231 p2c236 p2c237
    1801-09152025 p2 +56: p2c97 p2c98 p2c99 p2c100 p2c101 p2c102
    1801-09152025 page-continuation-s0-p0 +12: page-continuation-s0-p0-total-p2c124 page-continuation-s0-p0-total-p2c125
    1801-09162025 p2 +4: p2c137 p2c138 p2c139 p2c140 p2c141 p2c142 p2c143 p2c144 p2c145
    1801-09162025 p2 +9: p2c182 p2c183
    1801-09162025 p2 +10: p2c189 p2c190 p2c191
    1801-09162025 p2 +13: p2c119 p2c120 p2c121 p2c122
    1801-09162025 p2 +16: p2c124 p2c125
    1801-09162025 p2 +17: p2c245 p2c246
    1801-09162025 p2 +34: p2c224 p2c225 p2c226 p2c227 p2c228
    1801-09162025 p2 +35: p2c230 p2c231 p2c236 p2c237
    1801-09162025 p2 +40: p2c146 p2c147 p2c148 p2c149 p2c150 p2c151 p2c152 p2c153 p2c154
    1801-09162025 p2 +56: p2c97 p2c98 p2c99 p2c100 p2c101 p2c102
    1801-09162025 p2 +63: p2c103 p2c104 p2c105 p2c106 p2c107 p2c108
    1801-09162025 page-continuation-s0-p0 +33: page-continuation-s0-p0-total-p2c124 page-continuation-s0-p0-total-p2c125
    1801-09162025 page-continuation-s1-p0 +34: page-continuation-s1-p0-total-p2c124 page-continuation-s1-p0-total-p2c125
    1801-09162025 page-continuation-s2-p0 +61: page-continuation-s2-p0-total-p2c196 page-continuation-s2-p0-total-p2c197
    1801-09162025 page-continuation-s4-p0 +19: page-continuation-s4-p0-total-p2c124 page-continuation-s4-p0-total-p2c125
    1801-09162025 page-continuation-s5-p0 +13: page-continuation-s5-p0-total-p2c124 page-continuation-s5-p0-total-p2c125
    2307-column-derived:payee_signature_line p1 +15: p1c193
    2307-column-derived:payor_signature_line p1 +18: p1c127
    2550M-062022 p1 +11: p1c77
    2550M-062022 p2 +41: p2c219
    2550M-072022 p1 +11: p1c77
    2550M-082022 p1 +11: p1c77
    2550M-082022 p2 +8: p2c26 p2c27 p2c28 p2c29 p2c30 p2c31 p2c32 p2c33
    2550M-092022 p1 +8: p1c66
    2550M-092022 p1 +11: p1c77
    2550M-092022 p2 +5: p2c263 p2c264 p2c265 p2c266 p2c267
    2550M-092022 p2 +14: p2c233 p2c234 p2c235 p2c236 p2c237
    2550M-092022 p2 +17: p2c248 p2c249 p2c250 p2c251 p2c252 p2c253
    2550Q-122025Q1-schedules p2 +0: p2c234 p2c235 p2c236 p2c237 p2c238
    2550Q-122025Q1-schedules p2 +16: p2c193 p2c194 p2c195 p2c196 p2c197 p2c198 p2c199 p2c200 p2c201
    2550Q-122025Q1-schedules p2 +26: p2c221 p2c222 p2c223 p2c224
    2550Q-122025Q1-schedules p2 +31: p2c203 p2c205";
