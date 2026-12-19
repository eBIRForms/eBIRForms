//! Every page and continuation strip of the 44 blank forms and of the print
//! samples, with its rules ordered as `layout` hands them to the painters:
//! every drawn ink line piece is made of whole stored lines, at their stored
//! weight along every stretch, beside a box fill as much as on open paper.

use std::collections::BTreeMap;

use super::line_joins::SAME_EDGE_PT;
use super::{
    backings_of, is_ink, is_line, lines_after_backing, rings_as_lines, rule_paint_order,
    same_colour,
};
use crate::model::{FilledCell, FilledSheet, RectRule, RuleData};

const FIT_PT: f64 = 1e-3;
/// How far from a piece the ink it is part of is looked for, across the line.
const REACH_PT: f64 = 4.0;

/// One form page or flow strip: its name, rules and cells.
pub(super) type Frame<'a> = (String, &'a [RuleData], &'a [FilledCell]);

pub(super) fn frames(filled: &FilledSheet) -> Vec<Frame<'_>> {
    let mut frames = Vec::new();
    for paper in &filled.papers {
        for page in &paper.pages {
            frames.push((
                format!("p{}", frames.len() + 1),
                page.rules.as_slice(),
                page.cells.as_slice(),
            ));
        }
        for strip in &paper.strips {
            frames.push((
                strip.id.clone(),
                strip.rules.as_slice(),
                strip.cells.as_slice(),
            ));
        }
    }
    frames
}

pub(super) fn ink_rect(rule: &RuleData) -> Option<&RectRule> {
    match rule {
        RuleData::Rect(rect) if is_ink(&rect.fill) => Some(rect),
        _ => None,
    }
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

/// The stretches of the drawn `piece`, read as a line running `upright` or
/// across, whose thickness is not made of whole stored lines: the stored
/// lines that run there and lie within the ink around the piece (the piece
/// itself and the ink that touches it) do not fill its thickness.
fn thin_stretches(
    piece: &RectRule,
    upright: bool,
    stored: &[&RectRule],
    ink: &[&RectRule],
) -> Vec<(f64, f64)> {
    let (from, to) = along(piece, upright);
    let (near, far) = across(piece, upright);
    let beside = |rect: &&&RectRule| {
        let (rect_from, rect_to) = along(rect, upright);
        let (rect_near, rect_far) = across(rect, upright);
        rect.matrix == piece.matrix
            && same_colour(&rect.fill, &piece.fill)
            && rect_from < to - FIT_PT
            && rect_to > from + FIT_PT
            && rect_near <= far + REACH_PT
            && rect_far >= near - REACH_PT
    };
    let around: Vec<&RectRule> = ink.iter().filter(beside).copied().collect();
    let lines: Vec<&RectRule> = stored
        .iter()
        .filter(|line| (line.w < line.h) == upright)
        .filter(beside)
        .copied()
        .collect();
    let mut cuts: Vec<f64> = around
        .iter()
        .chain(&lines)
        .flat_map(|rect| {
            let (rect_from, rect_to) = along(rect, upright);
            [rect_from.max(from), rect_to.min(to)]
        })
        .chain([from, to])
        .collect();
    cuts.sort_by(f64::total_cmp);
    let whole = |cut: &[f64]| {
        if cut[1] - cut[0] <= SAME_EDGE_PT + FIT_PT {
            return true;
        }
        let middle = (cut[0] + cut[1]) / 2.0;
        let here = |rect: &&&RectRule| {
            let (rect_from, rect_to) = along(rect, upright);
            rect_from < middle && middle < rect_to
        };
        // The ink the piece is part of, across the line.
        let (mut ink_near, mut ink_far) = (near, far);
        let mut bands: Vec<(f64, f64)> = around
            .iter()
            .filter(here)
            .map(|rect| across(rect, upright))
            .collect();
        bands.sort_by(|a, b| a.0.total_cmp(&b.0));
        for _ in 0..4 {
            for (band_near, band_far) in &bands {
                if *band_near <= ink_far + FIT_PT && *band_far >= ink_near - FIT_PT {
                    ink_near = ink_near.min(*band_near);
                    ink_far = ink_far.max(*band_far);
                }
            }
        }
        // The stored lines within that ink, across the piece's thickness.
        let mut within: Vec<(f64, f64)> = lines
            .iter()
            .filter(here)
            .map(|line| across(line, upright))
            .filter(|(line_near, line_far)| {
                *line_near >= ink_near - SAME_EDGE_PT && *line_far <= ink_far + SAME_EDGE_PT
            })
            .collect();
        within.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut reach = near;
        for (line_near, line_far) in within {
            if line_near > reach + SAME_EDGE_PT {
                break;
            }
            reach = reach.max(line_far);
        }
        reach >= far - SAME_EDGE_PT
    };
    cuts.windows(2)
        .filter(|cut| !whole(cut))
        .map(|cut| (cut[0], cut[1]))
        .collect()
}

/// The drawn ink line pieces of one frame, and those with a stretch that is
/// not made of whole stored lines.
fn thinned(rules: &[RuleData], cells: &[FilledCell]) -> (usize, Vec<String>) {
    let frame_rules = rings_as_lines(rules);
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
        .filter_map(|piece| {
            let upright = piece.w < piece.h;
            let (from, to) = thin_stretches(piece, upright, &stored, &ink)
                .into_iter()
                .find(|&(from, to)| {
                    // A corner or a stub is a stretch of the line that runs
                    // the other way.
                    let stretch = if upright {
                        RectRule {
                            y: from,
                            h: to - from,
                            ..piece.clone()
                        }
                    } else {
                        RectRule {
                            x: from,
                            w: to - from,
                            ..piece.clone()
                        }
                    };
                    !thin_stretches(&stretch, !upright, &stored, &ink).is_empty()
                })?;
            Some(format!(
                "{:.2},{:.2} {:.2}x{:.2} along {from:.2}..{to:.2}",
                piece.x, piece.y, piece.w, piece.h
            ))
        })
        .collect();
    (drawn.len(), thin)
}

/// The 44 blank forms and every print-map sample, filled.
pub(super) fn documents() -> Vec<(String, FilledSheet)> {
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
    documents
}

#[test]
fn every_ink_line_is_drawn_at_its_stored_weight_on_every_form_and_sample() {
    let mut pieces = 0usize;
    let mut faults = Vec::new();
    for (name, filled) in &documents() {
        for (frame, rules, cells) in frames(filled) {
            let (drawn, thin) = thinned(rules, cells);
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
        "{} line pieces thinner than their stored lines, of {pieces}; first: {:#?}",
        faults.len(),
        &faults[..faults.len().min(12)]
    );
}
