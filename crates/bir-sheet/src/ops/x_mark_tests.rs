//! The X of every checked box of the print-map samples, placed as `layout`
//! hands it to the painters: the outline of the X stands in the middle of the
//! box the form draws for it and keeps a gap from the lines of that box.
use std::collections::BTreeSet;

use super::*;
use crate::fill::{X_MARK_GAP_PT, drawn_box, x_mark_boxes};
use crate::model::{FilledPage, FlowPlacement};

/// The most the middle of an X may stand from the middle of its box, in
/// points on paper.
const OFF_CENTRE_PT: f64 = 0.1;
/// Type sizes are whole hundredths of a point.
const SIZE_STEP_PT: f64 = 0.01;

/// Every form page of a filled sheet with its top in the printed document.
fn pages(filled: &FilledSheet) -> Vec<(&FilledPage, f64)> {
    let mut pages = Vec::new();
    let mut next_top = 0.0;
    for paper in &filled.papers {
        for page in &paper.pages {
            pages.push((page, next_top));
            next_top += paper.height;
        }
        for strip in &paper.strips {
            if !matches!(strip.placement, FlowPlacement::Overlay { .. }) {
                next_top += paper.height;
            }
        }
    }
    pages
}

#[test]
fn every_x_mark_stands_in_the_middle_of_its_drawn_box() {
    let mut marks = 0_usize;
    let mut forms: BTreeSet<&str> = BTreeSet::new();
    let mut failures = Vec::new();
    let mut undrawn = Vec::new();
    for sample in bir_sheet_test_fixtures::print_map_samples() {
        let sheet = crate::embedded_sheet(sample.slug).expect("embedded sheet");
        let boxes = x_mark_boxes(&sheet);
        let filled = crate::fill_sheet(&sheet, &sample.fields).expect("sample fill");
        for (page, top) in pages(&filled) {
            let scale = page.transform[0];
            let values = placed_values(&page.cells, &page.rules, page.transform, top);
            for (cell, values) in page.cells.iter().zip(&values) {
                assert_eq!(cell.runs.len(), values.len(), "{}", cell.cell.id);
                for (run, text) in cell.runs.iter().zip(values) {
                    let input = run.input_id.as_deref().unwrap_or_default();
                    if text.text != "X"
                        || !(boxes.contains(cell.cell.id.as_str()) || boxes.contains(input))
                    {
                        continue;
                    }
                    marks += 1;
                    forms.insert(sample.slug);
                    let label = format!("{} {}", sample.sample, cell.cell.id);
                    // The box the fill gave the run, before the mark was centred,
                    // is its input's; the page draws its box around that.
                    let own = (run.text.x, run.text.y, run.text.w, run.text.h);
                    let Some((bx, by, bw, bh)) = drawn_box(&page.rules, own) else {
                        undrawn.push(label);
                        continue;
                    };
                    // The outline of the X as the painters set it.
                    let font = caption_font(&text.face, text.weight, text.italic);
                    let measures = font.measures(text.size);
                    let glyph = measures.charmap.map('X').expect("Arimo has an X");
                    let bounds = measures.glyphs.bounds(glyph).expect("the outline of X");
                    let advance = f64::from(measures.glyphs.advance_width(glyph).expect("advance"))
                        * measures.unit;
                    let width = advance + text.letter_spacing;
                    let start = match text.align {
                        TextAlign::Center => text.x + (text.w - width) / 2.0,
                        TextAlign::Right => text.x + text.w - width,
                        TextAlign::Left | TextAlign::Justify => text.x,
                    };
                    let baseline = match text.anchor {
                        TextAnchor::Baseline => text.anchor_y,
                        TextAnchor::Middle => text.anchor_y + middle_anchor_drop(text),
                    };
                    let x0 = start + f64::from(bounds.x_min) * measures.unit;
                    let x1 = start + f64::from(bounds.x_max) * measures.unit;
                    let y0 = baseline - f64::from(bounds.y_max) * measures.unit;
                    let y1 = baseline - f64::from(bounds.y_min) * measures.unit;
                    let off_x = (f64::midpoint(x0, x1) - (bx + bw / 2.0)) * scale;
                    let off_y = (f64::midpoint(y0, y1) - (by + bh / 2.0)) * scale;
                    let clear = (x0 - bx).min(bx + bw - x1).min(y0 - by).min(by + bh - y1) * scale;
                    if off_x.abs() > OFF_CENTRE_PT
                        || off_y.abs() > OFF_CENTRE_PT
                        || clear < X_MARK_GAP_PT - SIZE_STEP_PT
                    {
                        failures.push(format!(
                            "{label}: {off_x:+.2} pt right, {off_y:+.2} pt down of the middle of \
                             its {:.2} x {:.2} pt box, {clear:.2} pt clear at {:.2} pt",
                            bw * scale,
                            bh * scale,
                            text.size * scale
                        ));
                    }
                }
            }
        }
    }
    assert!(
        failures.is_empty(),
        "{} of {marks} X marks:\n{}",
        failures.len(),
        failures.join("\n")
    );
    // BIR's page shows the box of the itemized deduction as a picture, which
    // form_1702mx_ticks_the_method_of_deduction measures.
    assert_eq!(
        undrawn,
        ["1702MX-1225 p1c162b", "1702MX-1225-sched6 p1c162b"],
        "X marks the page draws no box for"
    );
    assert_eq!(
        forms.len(),
        43,
        "forms whose samples check a box: {forms:?}"
    );
    assert_eq!(marks, 503, "X marks measured");
}
