//! Every page and continuation strip of the 44 blank forms and of the print
//! samples, with its rules ordered as `layout` hands them to the painters:
//! each ink line is drawn at its one stored weight along every stretch of it
//! that shows, beside a box fill as much as on open paper.

use std::collections::BTreeMap;

use super::{
    backings_of, is_ink, is_line, lines_after_backing, rule_paint_order, same_colour,
    split_shadow_rings,
};
use crate::model::{FilledCell, FilledSheet, RectRule, RuleData};

const FIT_PT: f64 = 1e-3;

/// One form page or flow strip: its name, rules, cells and transform.
type Frame<'a> = (String, &'a [RuleData], &'a [FilledCell], [f64; 6]);

fn frames(filled: &FilledSheet) -> Vec<Frame<'_>> {
    let mut frames = Vec::new();
    for paper in &filled.papers {
        for page in &paper.pages {
            frames.push((
                format!("p{}", frames.len() + 1),
                page.rules.as_slice(),
                page.cells.as_slice(),
                page.transform,
            ));
        }
        for strip in &paper.strips {
            frames.push((
                strip.id.clone(),
                strip.rules.as_slice(),
                strip.cells.as_slice(),
                strip.transform,
            ));
        }
    }
    frames
}

fn ink_rect(rule: &RuleData) -> Option<&RectRule> {
    match rule {
        RuleData::Rect(rect) if is_ink(&rect.fill) => Some(rect),
        _ => None,
    }
}

fn lies_in(piece: &RectRule, line: &RectRule) -> bool {
    piece.matrix == line.matrix
        && same_colour(&piece.fill, &line.fill)
        && piece.x >= line.x - FIT_PT
        && piece.y >= line.y - FIT_PT
        && piece.x + piece.w <= line.x + line.w + FIT_PT
        && piece.y + piece.h <= line.y + line.h + FIT_PT
}

/// The extent of `rect` along a line and across it.
fn along(rect: &RectRule, upright: bool) -> (f64, f64) {
    if upright {
        (rect.y, rect.y + rect.h)
    } else {
        (rect.x, rect.x + rect.w)
    }
}

fn across(rect: &RectRule, upright: bool) -> (f64, f64) {
    along(rect, !upright)
}

/// Whether the ink drawn over `line` along the stretch `span` (its own
/// pieces and those of any other line of its colour lying on it) fills the
/// line's whole thickness wherever any of it shows.
fn whole_over(line: &RectRule, span: (f64, f64), ink: &[&RectRule]) -> bool {
    let upright = line.w < line.h;
    let (top, bottom) = across(line, upright);
    let inside: Vec<&RectRule> = ink
        .iter()
        .copied()
        .filter(|rect| {
            let (from, to) = along(rect, upright);
            let (near, far) = across(rect, upright);
            rect.matrix == line.matrix
                && same_colour(&rect.fill, &line.fill)
                && from < span.1 - FIT_PT
                && to > span.0 + FIT_PT
                && near < bottom - FIT_PT
                && far > top + FIT_PT
        })
        .collect();
    let mut cuts: Vec<f64> = inside
        .iter()
        .flat_map(|rect| {
            let (from, to) = along(rect, upright);
            [from.max(span.0), to.min(span.1)]
        })
        .collect();
    cuts.sort_by(f64::total_cmp);
    cuts.windows(2).all(|cut| {
        if cut[1] - cut[0] <= FIT_PT {
            return true;
        }
        let middle = (cut[0] + cut[1]) / 2.0;
        let mut bands: Vec<(f64, f64)> = inside
            .iter()
            .filter(|rect| {
                let (from, to) = along(rect, upright);
                from < middle && middle < to
            })
            .map(|rect| across(rect, upright))
            .collect();
        bands.sort_by(|a, b| a.0.total_cmp(&b.0));
        if bands.is_empty() {
            return true;
        }
        let mut reach = top;
        for (from, to) in bands {
            if from > reach + FIT_PT {
                return false;
            }
            reach = reach.max(to);
        }
        reach >= bottom - FIT_PT
    })
}

/// The drawn line pieces of one frame, and those that leave a stretch of a
/// stored ink line thinner than the line.
fn thinned(rules: &[RuleData], cells: &[FilledCell], matrix: [f64; 6]) -> (usize, Vec<String>) {
    let (frame_rules, _) = split_shadow_rings(rules, matrix);
    let backings = backings_of(cells);
    let (ordered, first_line) = rule_paint_order(&frame_rules, &backings);
    let stored: Vec<&RectRule> = frame_rules
        .iter()
        .filter_map(ink_rect)
        .filter(|line| is_line(line))
        .collect();
    let mut drawn: Vec<RectRule> = ordered[first_line..]
        .iter()
        .filter_map(ink_rect)
        .cloned()
        .collect();
    for backing in &backings {
        if let RuleData::Rect(backing) = backing {
            drawn.extend(
                lines_after_backing(backing, &ordered[first_line..])
                    .filter_map(|rule| ink_rect(&rule).cloned()),
            );
        }
    }
    // All ink rectangles of the frame: the moved pieces, and the ink that
    // keeps its place in sheet order beside a path or a picture.
    let ink: Vec<&RectRule> = ordered[..first_line]
        .iter()
        .filter_map(ink_rect)
        .chain(&drawn)
        .collect();
    let thin = drawn
        .iter()
        .filter(|piece| {
            let homes: Vec<&&RectRule> =
                stored.iter().filter(|line| lies_in(piece, line)).collect();
            !homes.is_empty()
                && !homes.iter().any(|line| {
                    let upright = line.w < line.h;
                    whole_over(line, along(piece, upright), &ink)
                })
        })
        .map(|piece| {
            format!(
                "{:.2},{:.2} {:.2}x{:.2}",
                piece.x, piece.y, piece.w, piece.h
            )
        })
        .collect();
    (drawn.len(), thin)
}

#[test]
fn every_ink_line_is_drawn_at_its_stored_weight_on_every_form_and_sample() {
    let mut documents: Vec<(String, FilledSheet)> = Vec::new();
    for slug in crate::embedded_slugs() {
        let sheet = crate::embedded_sheet(slug).expect("embedded sheet");
        let blank = crate::fill_sheet(&sheet, &BTreeMap::new()).expect("blank sheet");
        documents.push((format!("{slug} blank"), blank));
    }
    assert_eq!(documents.len(), 44, "every form is checked blank");
    for sample in bir_sheet_test_fixtures::print_map_samples() {
        let sheet = crate::embedded_sheet(sample.slug).expect("embedded sheet");
        let filled = crate::fill_sheet(&sheet, &sample.fields).expect("filled sheet");
        documents.push((format!("{} {}", sample.slug, sample.sample), filled));
    }
    let mut pieces = 0usize;
    let mut faults = Vec::new();
    for (name, filled) in &documents {
        for (frame, rules, cells, matrix) in frames(filled) {
            let (drawn, thin) = thinned(rules, cells, matrix);
            pieces += drawn;
            faults.extend(
                thin.into_iter()
                    .map(|piece| format!("{name} {frame}: {piece}")),
            );
        }
    }
    assert!(pieces > 100_000, "line pieces checked: {pieces}");
    assert!(
        faults.is_empty(),
        "{} line pieces thinner than their stored line, of {pieces}; first: {:#?}",
        faults.len(),
        &faults[..faults.len().min(12)]
    );
}
