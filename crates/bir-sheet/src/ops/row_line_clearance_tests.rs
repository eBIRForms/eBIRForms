//! Every page and continuation strip of the print samples, placed as
//! `layout` hands them to the painters: the ink of a one-line value keeps
//! clear of the lines drawn over and under its box.

use std::collections::BTreeMap;

use super::{
    PX_PER_PT, VALUE_INK_CLEAR_PT, ink_over_baseline, ink_under_baseline, line_over,
    line_under_box, placed_values, row_lines, value_baseline, value_baseline_before_rounding,
};
use crate::model::{FilledCell, FilledSheet, FlowPlacement, RuleData, TextData};

/// One form page or flow strip: its name, cells, rules, transform and top in
/// the printed document.
pub(super) type Frame<'a> = (String, &'a [FilledCell], &'a [RuleData], [f64; 6], f64);

pub(super) fn frames(filled: &FilledSheet) -> Vec<Frame<'_>> {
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
/// along the foot of a box included, or ink on the line over it. A value over
/// a writing line inside its box is another kind and is not counted.
#[test]
fn no_one_line_value_comes_nearer_than_the_floor_to_the_line_under_its_box() {
    let mut values_checked = 0_usize;
    let mut least_over = (f64::INFINITY, String::new());
    let mut near = Vec::new();
    for sample in bir_sheet_test_fixtures::print_map_samples() {
        let sheet = crate::embedded_sheet(sample.slug).expect("embedded sheet");
        let filled = crate::fill_sheet(&sheet, &sample.fields).expect("sample fill");
        for (frame, cells, rules, matrix, top) in frames(&filled) {
            let lines = row_lines(rules);
            let values = placed_values(cells, rules, matrix, top);
            for (cell, runs) in cells.iter().zip(&values) {
                if let Some(line) = line_over(&lines, &cell.cell) {
                    for text in runs.iter().filter(|text| one_line(text)) {
                        let top = value_baseline(text) - ink_over_baseline(text, &text.text);
                        if top - line < least_over.0 {
                            let at = format!("{} {frame} {}", sample.sample, cell.cell.id);
                            least_over = (top - line, at);
                        }
                    }
                }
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
    assert!(
        near.is_empty(),
        "{} of {values_checked} values nearer than {VALUE_INK_CLEAR_PT} pt to the line under their box:\n{}",
        near.len(),
        near.join("\n")
    );
    let (over, at) = least_over;
    eprintln!("the nearest to the line over its box: {over:.2} pt, {at}");
    assert!(
        over > 0.0,
        "ink {over:.2} pt from the line over its box: {at}"
    );
}

/// One value a fill moves clear of the lines of its row: its frame (page or
/// strip), how far up in hundredths of a point (less than nothing: down), and
/// its cell.
pub(crate) type Lift = (String, i64, String);

/// The values of `filled` moved clear of the lines over and under them, and
/// every move out of bounds, named after `label`. A moved value stands less
/// than one pixel from its exact place (the grid puts it up to a pixel under
/// it), and its ink stays in its box and the floor from both lines.
pub(crate) fn lifts(label: &str, filled: &FilledSheet) -> (Vec<Lift>, Vec<String>) {
    let (mut lifted, mut out_of_bounds) = (Vec::new(), Vec::new());
    for (frame, cells, rules, matrix, top) in frames(filled) {
        let lines = row_lines(rules);
        let values = placed_values(cells, rules, matrix, top);
        let unmoved = placed_values(cells, &[], matrix, top);
        for ((cell, runs), before) in cells.iter().zip(&values).zip(&unmoved) {
            for ((text, before), own) in runs.iter().zip(before).zip(&cell.runs) {
                let own = &own.text;
                let raise = before.anchor_y - text.anchor_y;
                if raise == 0.0 {
                    continue;
                }
                let top_ink = value_baseline(text) - ink_over_baseline(text, &text.text);
                let low_ink = value_baseline(text) + ink_under_baseline(text, &text.text);
                let (head, foot) = (cell.cell.y, cell.cell.y + cell.cell.h);
                let ceiling = line_over(&lines, &cell.cell)
                    .map_or(head, |line| (line + VALUE_INK_CLEAR_PT).max(head));
                let floor = line_under_box(&lines, &cell.cell)
                    .map_or(foot, |line| (line - VALUE_INK_CLEAR_PT).min(foot));
                let exact = value_baseline_before_rounding(
                    &own.face,
                    own.size,
                    own.line_height,
                    own.y,
                    own.h,
                );
                let over_exact = exact - value_baseline(text);
                if over_exact.abs() >= 1.0 / PX_PER_PT
                    || top_ink < ceiling - 1e-6
                    || low_ink > floor + 1e-6
                {
                    out_of_bounds.push(format!(
                        "{label} {frame} {}: raised {raise:.2} pt, {over_exact:.2} pt over its exact place, ink {top_ink:.2} to {low_ink:.2}, room {ceiling:.2} to {floor:.2}",
                        cell.cell.id
                    ));
                }
                lifted.push((
                    frame.clone(),
                    (raise * 100.0).round() as i64,
                    cell.cell.id.clone(),
                ));
            }
        }
    }
    (lifted, out_of_bounds)
}

/// The rows moved clear of the lines over and under them, by name: sample,
/// page or strip, and how far up (or down: "-") in hundredths of a point with
/// the cells it moves, every move within the bounds of [lifts].
#[test]
fn the_rows_moved_clear_of_their_lines_are_these() {
    // (sample, frame, raise) -> cells
    let mut raised: BTreeMap<(String, String, i64), Vec<String>> = BTreeMap::new();
    let mut out_of_bounds = Vec::new();
    for sample in bir_sheet_test_fixtures::print_map_samples() {
        let sheet = crate::embedded_sheet(sample.slug).expect("embedded sheet");
        let filled = crate::fill_sheet(&sheet, &sample.fields).expect("sample fill");
        let (lifted, faults) = lifts(&sample.sample, &filled);
        out_of_bounds.extend(faults);
        for (frame, raise, cell) in lifted {
            let cells = raised
                .entry((sample.sample.clone(), frame, raise))
                .or_default();
            if !cells.contains(&cell) {
                cells.push(cell);
            }
        }
    }
    assert!(out_of_bounds.is_empty(), "{}", out_of_bounds.join("\n"));
    let found: Vec<String> = raised
        .iter()
        .map(|((sample, frame, raise), cells)| {
            format!("{sample} {frame} {raise:+}: {}", cells.join(" "))
        })
        .collect();
    let expected: Vec<&str> = MOVED_ROWS.lines().map(str::trim).collect();
    assert!(found == expected, "the moved rows:\n{}", found.join("\n"));
}

const MOVED_ROWS: &str = "1801-06052025 p2 +9: p2c182 p2c183
    1801-06052025 p2 +10: p2c189 p2c190 p2c191
    1801-06052025 p2 +16: p2c124 p2c125
    1801-06052025 p2 +17: p2c245 p2c246
    1801-06052025 p2 +35: p2c230 p2c231 p2c236 p2c237
    1801-06052025 p2 +56: p2c97 p2c98 p2c99 p2c100 p2c101 p2c102
    1801-09152025 p2 +3: p2c224 p2c225 p2c226 p2c227 p2c228
    1801-09152025 p2 +4: p2c230 p2c231
    1801-09152025 p2 +5: p2c182 p2c183
    1801-09152025 p2 +6: p2c189 p2c190 p2c191
    1801-09152025 p2 +9: p2c119+1-1 p2c120+1-1 p2c121+1-1 p2c122+1-1
    1801-09152025 p2 +12: p2c124 p2c125
    1801-09152025 p2 +21: p2c203 p2c204 p2c205
    1801-09152025 p2 +27: p2c192+0-1 p2c193+0-1 p2c194+0-1
    1801-09152025 p2 +30: p2c219 p2c220 p2c221 p2c222 p2c223
    1801-09152025 p2 +36: p2c119 p2c120 p2c121 p2c122
    1801-09152025 p2 +42: p2c196 p2c197
    1801-09152025 p2 +54: p2c192 p2c193 p2c194
    1801-09152025 p2 +56: p2c97 p2c98 p2c99 p2c100 p2c101 p2c102
    1801-09152025 p3 +22: p2c245 p2c246
    1801-09152025 p3 +40: p2c236 p2c237
    1801-09162025 p2 +0: p2c119 p2c120 p2c121 p2c122
    1801-09162025 p2 +3: p2c119+5-11 p2c120+5-11 p2c121+5-11 p2c122+5-11
    1801-09162025 p2 +9: p2c119+5-8 p2c120+5-8 p2c121+5-8 p2c122+5-8
    1801-09162025 p2 +12: p2c119+5-19 p2c120+5-19 p2c121+5-19 p2c122+5-19
    1801-09162025 p2 +15: p2c124 p2c125 p2c119+5-5 p2c120+5-5 p2c121+5-5 p2c122+5-5
    1801-09162025 p2 +18: p2c119+5-16 p2c120+5-16 p2c121+5-16 p2c122+5-16
    1801-09162025 p2 +21: p2c119+5-2 p2c120+5-2 p2c121+5-2 p2c122+5-2
    1801-09162025 p2 +24: p2c119+5-13 p2c120+5-13 p2c121+5-13 p2c122+5-13
    1801-09162025 p2 +30: p2c119+5-10 p2c120+5-10 p2c121+5-10 p2c122+5-10
    1801-09162025 p2 +36: p2c119+5-7 p2c120+5-7 p2c121+5-7 p2c122+5-7
    1801-09162025 p2 +39: p2c119+5-18 p2c120+5-18 p2c121+5-18 p2c122+5-18
    1801-09162025 p2 +42: p2c119+5-4 p2c120+5-4 p2c121+5-4 p2c122+5-4
    1801-09162025 p2 +45: p2c119+5-15 p2c120+5-15 p2c121+5-15 p2c122+5-15
    1801-09162025 p2 +48: p2c119+5-1 p2c120+5-1 p2c121+5-1 p2c122+5-1
    1801-09162025 p2 +50: p2c103+6-19 p2c104+6-19 p2c105+6-19 p2c106+6-19 p2c107+6-19 p2c108+6-19
    1801-09162025 p2 +51: p2c119+5-12 p2c120+5-12 p2c121+5-12 p2c122+5-12
    1801-09162025 p2 +56: p2c97 p2c98 p2c99 p2c100 p2c101 p2c102
    1801-09162025 p3 +10: p2c230 p2c231 p2c236 p2c237
    1801-09162025 p3 +14: p2c182 p2c183
    1801-09162025 p3 +15: p2c189 p2c190 p2c191
    1801-09162025 p3 +18: p2c196 p2c197
    1801-09162025 p3 +21: p2c219 p2c220 p2c221 p2c222 p2c223
    1801-09162025 p3 +23: p2c146+4-5 p2c147+4-5 p2c148+4-5 p2c149+4-5 p2c150+4-5 p2c151+4-5 p2c152+4-5 p2c153+4-5 p2c154+4-5
    1801-09162025 p3 +26: p2c156 p2c157 p2c146+4-3 p2c147+4-3 p2c148+4-3 p2c149+4-3 p2c150+4-3 p2c151+4-3 p2c152+4-3 p2c153+4-3 p2c154+4-3
    1801-09162025 p3 +29: p2c146+4-1 p2c147+4-1 p2c148+4-1 p2c149+4-1 p2c150+4-1 p2c151+4-1 p2c152+4-1 p2c153+4-1 p2c154+4-1
    1801-09162025 p3 +32: p2c137 p2c138 p2c139 p2c140 p2c141 p2c142 p2c143 p2c144 p2c145
    1801-09162025 p3 +36: p2c167 p2c168 p2c169 p2c170 p2c171 p2c172 p2c173 p2c224+0-4 p2c225+0-4 p2c226+0-4 p2c227+0-4 p2c228+0-4
    1801-09162025 p3 +39: p2c206+1-3 p2c207+1-3 p2c208+1-3
    1801-09162025 p3 +41: p2c261
    1801-09162025 p3 +42: p2c224+0-1 p2c225+0-1 p2c226+0-1 p2c227+0-1 p2c228+0-1
    1801-09162025 p3 +60: p2c206+1-5 p2c207+1-5 p2c208+1-5
    1801-09162025 p3 +62: p2c146+4-4 p2c147+4-4 p2c148+4-4 p2c149+4-4 p2c150+4-4 p2c151+4-4 p2c152+4-4 p2c153+4-4 p2c154+4-4
    1801-09162025 p3 +63: p2c192 p2c193 p2c194 p2c224+0-3 p2c225+0-3 p2c226+0-3 p2c227+0-3 p2c228+0-3
    1801-09162025 p3 +65: p2c146+4-2 p2c147+4-2 p2c148+4-2 p2c149+4-2 p2c150+4-2 p2c151+4-2 p2c152+4-2 p2c153+4-2 p2c154+4-2
    1801-09162025 p3 +66: p2c206+1-2 p2c207+1-2 p2c208+1-2
    1801-09162025 p3 +67: p2c245 p2c246
    1801-09162025 p3 +68: p2c146 p2c147 p2c148 p2c149 p2c150 p2c151 p2c152 p2c153 p2c154
    1801-09162025 p3 +69: p2c224 p2c225 p2c226 p2c227 p2c228
    1801-09162025 p3 +84: p2c224+0-5 p2c225+0-5 p2c226+0-5 p2c227+0-5 p2c228+0-5
    1801-09162025 p3 +87: p2c206+1-4 p2c207+1-4 p2c208+1-4
    1801-09162025 p3 +90: p2c224+0-2 p2c225+0-2 p2c226+0-2 p2c227+0-2 p2c228+0-2
    2307-column-derived:payee_signature_line p1 +15: p1c193
    2307-column-derived:payor_signature_line p1 +18: p1c127
    2550M-062022 p1 +11: p1c77
    2550M-062022 p2 -46: p2c158 p2c159
    2550M-062022 p2 -43: p2c170 p2c171
    2550M-062022 p2 -31: p2c255 p2c256
    2550M-062022 p2 +27: p2c219
    2550M-072022 p1 +11: p1c77
    2550M-072022 p2 -46: p2c158 p2c159
    2550M-072022 p2 -43: p2c170 p2c171
    2550M-072022 p2 -31: p2c255 p2c256
    2550M-082022 p1 +11: p1c77
    2550M-082022 p2 -46: p2c158 p2c159
    2550M-082022 p2 -43: p2c170 p2c171
    2550M-082022 p2 -31: p2c255 p2c256
    2550M-082022 p2 +11: p2c215
    2550M-092022 p1 +8: p1c66
    2550M-092022 p1 +11: p1c77
    2550M-092022 p2 -46: p2c158 p2c159
    2550M-092022 p2 -43: p2c170 p2c171
    2550M-092022 p2 -31: p2c255 p2c256
    2550M-092022 p2 +2: p2c263 p2c264 p2c265 p2c266 p2c267
    2550M-092022 p2 +11: p2c233 p2c234 p2c235 p2c236 p2c237
    2550M-092022 p2 +32: p2c269 p2c270
    2550Q-122025Q1 p2 +9: p2c254b
    2550Q-122025Q1-schedules p2 +14: p2c239 p2c240 p2c241 p2c242 p2c243
    2550Q-122025Q1-schedules p2 +23: p2c193 p2c194 p2c195 p2c196 p2c197 p2c198 p2c199 p2c200 p2c201
    2550Q-122025Q1-schedules p2 +48: p2c234 p2c235 p2c236 p2c237 p2c238
    2550Q-122025Q1-specify p2 +19: p2c254b";
