//! Every page and continuation strip of the 44 blank forms and of the print
//! samples, with its rules ordered as `layout` hands them to the painters:
//! each ink line is drawn once. No two ink line pieces of one colour lie
//! over each other, side by side, or end to end on one line.

use std::collections::BTreeMap;

use super::line_joins::SAME_EDGE_PT;
use super::line_weight_tests::{documents, frames, ink_rect};
use super::{LINE_MAX_PT, backings_of, rings_as_lines, rule_paint_order, same_colour};
use crate::model::RectRule;

/// The extent of `rect` along a line that runs up the page or across it,
/// and across that line.
fn spans(rect: &RectRule, upright: bool) -> ((f64, f64), (f64, f64)) {
    let (x, y) = ((rect.x, rect.x + rect.w), (rect.y, rect.y + rect.h));
    if upright { (y, x) } else { (x, y) }
}

/// How two line pieces that run the same way are one line drawn in two
/// pieces, if they are: stretches of one line end to end, or two stretches
/// (each at least twice as long as both are thick together) that lie side by
/// side or over each other.
fn drawn_in_two(a: &RectRule, b: &RectRule, upright: bool) -> Option<&'static str> {
    let ((a_from, a_to), (a_near, a_far)) = spans(a, upright);
    let ((b_from, b_to), (b_near, b_far)) = spans(b, upright);
    let shared = a_to.min(b_to) - a_from.max(b_from);
    let across = a_far.min(b_far) - a_near.max(b_near);
    let one_band = (a_near - b_near).abs() <= SAME_EDGE_PT && (a_far - b_far).abs() <= SAME_EDGE_PT;
    let together = a_far.max(b_far) - a_near.min(b_near);
    let both_run = (a_to - a_from).min(b_to - b_from) >= 2.0 * together;
    if one_band && shared >= -SAME_EDGE_PT {
        Some(if shared > SAME_EDGE_PT {
            "over each other"
        } else {
            "end to end"
        })
    } else if both_run && shared > SAME_EDGE_PT && across > SAME_EDGE_PT {
        Some("over each other")
    } else if both_run && shared > SAME_EDGE_PT && across >= -SAME_EDGE_PT {
        Some("side by side")
    } else {
        None
    }
}

#[test]
fn every_ink_line_is_drawn_once_on_every_form_and_sample() {
    let mut pieces = 0usize;
    let mut counts: BTreeMap<&'static str, usize> = BTreeMap::new();
    let mut first = Vec::new();
    for (name, filled) in &documents() {
        for (frame, rules, cells) in frames(filled) {
            let frame_rules = rings_as_lines(rules);
            // Every ink rectangle of the frame: the line pieces painted after
            // the fills, and the ink that keeps its place among them.
            let (ordered, _) = rule_paint_order(&frame_rules, &backings_of(cells));
            let ink: Vec<&RectRule> = ordered.iter().filter_map(ink_rect).collect();
            pieces += ink.len();
            for upright in [false, true] {
                // The pieces that run this way, by where they lie across it.
                let mut lines: Vec<&RectRule> = ink
                    .iter()
                    .copied()
                    .filter(|rect| {
                        (rect.w < rect.h) == upright
                            && rect.w.min(rect.h) <= LINE_MAX_PT + SAME_EDGE_PT
                    })
                    .collect();
                lines.sort_by(|a, b| spans(a, upright).1.0.total_cmp(&spans(b, upright).1.0));
                for (at, a) in lines.iter().enumerate() {
                    let reach = spans(a, upright).1.1 + SAME_EDGE_PT;
                    for b in lines[at + 1..]
                        .iter()
                        .take_while(|b| spans(b, upright).1.0 <= reach)
                    {
                        if a.matrix != b.matrix || !same_colour(&a.fill, &b.fill) {
                            continue;
                        }
                        if let Some(how) = drawn_in_two(a, b, upright) {
                            *counts.entry(how).or_default() += 1;
                            if first.len() < 16 {
                                first.push(format!(
                                    "{name} {frame}: {how}: {:.2},{:.2} {:.2}x{:.2} and {:.2},{:.2} {:.2}x{:.2}",
                                    a.x, a.y, a.w, a.h, b.x, b.y, b.w, b.h
                                ));
                            }
                        }
                    }
                }
            }
        }
    }
    assert!(pieces > 100_000, "ink line pieces checked: {pieces}");
    assert!(
        counts.is_empty(),
        "ink lines drawn in more than one piece, of {pieces} pieces: {counts:?}; first: {first:#?}"
    );
}
