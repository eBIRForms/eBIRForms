//! Every page of the 44 blank forms and of the print samples, as `layout`
//! hands it to the painters: each part of a form's comb boxes is drawn at
//! one weight, the marks of one comb have one top and one bottom, no line
//! changes weight along its length, and no mark has moved sideways.
//!
//! The parts are read here from the drawing operations alone, on paper,
//! by the slot boundaries of the comb cells.

use std::collections::BTreeMap;
use std::sync::OnceLock;

use super::line_weight_tests::documents;
use super::{Op, PageOps, backings_of, is_ink, paints, rings_as_lines, rule_paint_order};
use crate::model::{FilledPage, FilledSheet, RuleData};

/// How far from a slot boundary the middle of its upright lies, in points
/// on paper (as every length here).
const BESIDE: f64 = 0.9;
/// How much of an upright lies in a comb's row for it to belong to the comb.
const IN_ROW: f64 = 1.0;
/// An upright running further than this past the row is a longer line.
const PAST_ROW: f64 = 2.0;
/// The share of the row's height an end stands over.
const FULL_HEIGHT: f64 = 0.85;
/// Line weights come in steps of this.
const WEIGHT_STEP: f64 = 0.105;
/// The weight class of the heavier mark at every third slot, and up: a line
/// this heavy is a section line, and is no comb's mark.
const THIRD_SLOT: i64 = 8;
/// Tops (or bottoms) of one comb's marks differ by less than this.
const SAME_EXTENT: f64 = 0.15;
/// The share of a form's stored mark length its light mark weight holds.
const LIGHT_SHARE: f64 = 0.1;
/// A mark's middle is where it was to this.
const SAME_PLACE: f64 = 0.02;
/// Two stretches no further apart than this are stretches of one line.
const NICK: f64 = 0.5;

/// An ink line piece on paper: its middle across its way, its weight, and
/// its extent along its way.
#[derive(Clone, Copy, Debug)]
struct Piece {
    middle: f64,
    weight: f64,
    from: f64,
    to: f64,
}

fn class(weight: f64) -> i64 {
    (weight / WEIGHT_STEP).round() as i64
}

fn points(class: i64) -> String {
    format!("{:.2} pt", class as f64 * WEIGHT_STEP)
}

/// An ink rectangle as a line piece on paper (level ones first, then
/// upright ones), if it is one.
fn piece(x: (f64, f64), y: (f64, f64)) -> Option<(bool, Piece)> {
    let (w, h) = (x.1 - x.0, y.1 - y.0);
    let upright = w < h;
    let ((from, to), (near, far)) = if upright { (y, x) } else { (x, y) };
    let (thin, long) = (far - near, to - from);
    (thin > 0.0 && thin <= 2.5 && long >= 2.0 * thin).then_some((
        upright,
        Piece {
            middle: (near + far) / 2.0,
            weight: thin,
            from,
            to,
        },
    ))
}

/// The ink line pieces a page's rules paint, level and upright, each by
/// where it lies across its way.
fn ink_lines(page: &PageOps) -> [Vec<Piece>; 2] {
    let mut lines = [Vec::new(), Vec::new()];
    for op in &page.ops {
        let rect = match op {
            Op::Rect(rect) => rect,
            // The rules come first; what paints after the first caption or
            // value repeats stretches of them beside a value's backing.
            Op::Text(_) => break,
            _ => continue,
        };
        let m = rect.matrix;
        if !is_ink(&rect.fill) || paints(&rect.stroke) || m[1] != 0.0 || m[2] != 0.0 {
            continue;
        }
        let x = (m[0] * rect.x + m[4], m[0] * (rect.x + rect.w) + m[4]);
        let y = (m[3] * rect.y + m[5], m[3] * (rect.y + rect.h) + m[5]);
        if let Some((upright, piece)) = piece(x, y) {
            lines[usize::from(upright)].push(piece);
        }
    }
    for way in &mut lines {
        way.sort_by(|a, b| a.middle.total_cmp(&b.middle));
    }
    lines
}

/// The upright ink line pieces of a page as its rules are ordered before
/// the comb boxes are brought to one weight, on paper.
fn uprights_before(page: &FilledPage) -> Vec<Piece> {
    let t = page.transform;
    let (ordered, _) = rule_paint_order(&rings_as_lines(&page.rules), &backings_of(&page.cells));
    let mut before: Vec<Piece> = ordered
        .iter()
        .filter_map(|rule| match rule {
            RuleData::Rect(rect) if is_ink(&rect.fill) && !paints(&rect.stroke) => piece(
                (t[0] * rect.x + t[4], t[0] * (rect.x + rect.w) + t[4]),
                (t[3] * rect.y + t[5], t[3] * (rect.y + rect.h) + t[5]),
            ),
            _ => None,
        })
        .filter_map(|(upright, piece)| upright.then_some(piece))
        .collect();
    before.sort_by(|a, b| a.middle.total_cmp(&b.middle));
    before
}

/// Each form page of a filled sheet with the page `layout` made of it.
fn form_pages<'a>(
    filled: &'a FilledSheet,
    pages: &'a [PageOps],
) -> Vec<(&'a FilledPage, &'a PageOps)> {
    let mut out = Vec::new();
    let mut next = 0;
    for paper in &filled.papers {
        for (index, page) in paper.pages.iter().enumerate() {
            out.push((page, &pages[next + index]));
        }
        next += paper.pages.len()
            + paper
                .strips
                .iter()
                .filter(|strip| matches!(strip.placement, crate::FlowPlacement::Page))
                .count();
    }
    out
}

/// The pieces whose middle lies within `reach` of `at`.
fn near(pieces: &[Piece], at: f64, reach: f64) -> &[Piece] {
    let first = pieces.partition_point(|piece| piece.middle < at - reach);
    let count = pieces[first..].partition_point(|piece| piece.middle <= at + reach);
    &pieces[first..first + count]
}

/// Whether a line of the other way lies over the place where two stretches
/// meet.
fn crossed(crossing: &[Piece], from: f64, to: f64, at: f64) -> bool {
    crossing.iter().any(|line| {
        line.middle - line.weight / 2.0 - 0.12 <= from
            && to <= line.middle + line.weight / 2.0 + 0.12
            && line.from - 0.3 <= at
            && at <= line.to + 0.3
    })
}

/// The places of 1801's first page where a later white fill once covered
/// half a line's width over part of its height: the left end of item 3, the
/// TIN boxes of item 11, the left ends of the amounts of rows 16 to 22 and
/// of 23A to 23D, and the left end of their centavo boxes. Each is one
/// upright of one weight over its row.
const ONCE_HALF_COVERED: &[(f64, &[(f64, f64)])] = &[
    (420.92, &[(103.61, 118.04)]),
    (148.49, &[(238.48, 253.68)]),
    (198.12, &[(238.48, 253.68)]),
    (247.78, &[(238.48, 253.68)]),
    (297.41, &[(238.48, 253.68)]),
    (
        368.55,
        &[
            (334.40, 349.05),
            (366.96, 381.92),
            (392.35, 407.33),
            (408.18, 423.14),
            (423.98, 438.95),
            (439.79, 454.75),
            (455.59, 470.56),
            (471.40, 486.26),
        ],
    ),
    (
        218.59,
        &[
            (496.69, 511.55),
            (512.39, 527.25),
            (528.09, 542.95),
            (543.79, 558.65),
        ],
    ),
    (
        343.47,
        &[
            (496.69, 511.55),
            (512.39, 527.25),
            (528.09, 542.95),
            (543.79, 558.65),
        ],
    ),
];

#[derive(Default)]
struct Found {
    documents: usize,
    combs: usize,
    marks: usize,
    ends: usize,
    lines: usize,
    named: usize,
    /// Per document, the weights its marks and its ends are drawn in.
    weights: Vec<String>,
    mark_weights: Vec<String>,
    mark_extents: Vec<String>,
    end_weights: Vec<String>,
    two_weights: Vec<String>,
    weight_changes: Vec<String>,
    moved: Vec<String>,
    half_covered: Vec<String>,
}

fn find() -> Found {
    let mut found = Found::default();
    for (name, filled) in &documents() {
        found.documents += 1;
        let pages = crate::layout(filled).expect("layout");
        // Mark and end length by weight class, over the whole form.
        let mut marks: BTreeMap<i64, (usize, f64)> = BTreeMap::new();
        let mut ends: Vec<(i64, f64)> = Vec::new();
        // The length of the stored lines under the marks, by weight class.
        let mut stored_marks: BTreeMap<i64, f64> = BTreeMap::new();
        for (number, (page, ops)) in form_pages(filled, &pages).into_iter().enumerate() {
            let number = number + 1;
            let t = page.transform;
            let [level, upright] = ink_lines(ops);
            found.lines += level.len() + upright.len();
            let before = uprights_before(page);
            for cell in &page.cells {
                let mut slots: Vec<_> = cell.cell.comb_slots.iter().collect();
                slots.sort_by(|a, b| a.x.total_cmp(&b.x));
                let Some(last) = slots.last() else {
                    continue;
                };
                found.combs += 1;
                let mut bounds: Vec<f64> = slots.iter().map(|slot| t[0] * slot.x + t[4]).collect();
                bounds.push(t[0] * (last.x + last.w) + t[4]);
                let top = slots
                    .iter()
                    .map(|slot| t[3] * slot.y + t[5])
                    .fold(f64::INFINITY, f64::min);
                let bottom = slots
                    .iter()
                    .map(|slot| t[3] * (slot.y + slot.h) + t[5])
                    .fold(f64::NEG_INFINITY, f64::max);
                let mut comb_marks: Vec<Piece> = Vec::new();
                for (at, bound) in bounds.iter().enumerate() {
                    let here: Vec<Piece> = near(&upright, *bound, BESIDE)
                        .iter()
                        .copied()
                        .filter(|piece| piece.to.min(bottom) - piece.from.max(top) > IN_ROW)
                        .collect();
                    if here.is_empty()
                        || here.iter().any(|piece| {
                            piece.from < top - PAST_ROW || piece.to > bottom + PAST_ROW
                        })
                    {
                        continue;
                    }
                    let place = format!("{name} p{number} x {bound:.1} y {top:.1}..{bottom:.1}");
                    for piece in &here {
                        let stood = near(&before, piece.middle, SAME_PLACE)
                            .iter()
                            .any(|was| was.from < piece.to + NICK && was.to > piece.from - NICK);
                        if !stood {
                            found.moved.push(format!("{place}: {piece:?}"));
                        }
                    }
                    let mut classes: Vec<i64> =
                        here.iter().map(|piece| class(piece.weight)).collect();
                    classes.sort_unstable();
                    classes.dedup();
                    let cover: f64 = here
                        .iter()
                        .map(|piece| piece.to.min(bottom + IN_ROW) - piece.from.max(top - IN_ROW))
                        .sum();
                    let full = cover >= FULL_HEIGHT * (bottom - top);
                    let end = at == 0 || at + 1 == bounds.len();
                    match (end, classes.as_slice(), full) {
                        (true, [one], true) => {
                            found.ends += 1;
                            ends.push((*one, cover));
                        }
                        (_, [.., heaviest], _) if classes.len() > 1 && (full || !end) => {
                            if *heaviest < THIRD_SLOT {
                                found.two_weights.push(format!("{place}: {here:?}"));
                            }
                        }
                        (false, [one], false) if *one < THIRD_SLOT => {
                            found.marks += 1;
                            let entry = marks.entry(*one).or_default();
                            entry.0 += 1;
                            entry.1 += cover;
                            for piece in &here {
                                for was in near(&before, piece.middle, SAME_PLACE) {
                                    if was.from < piece.to && was.to > piece.from {
                                        *stored_marks.entry(class(was.weight)).or_default() +=
                                            was.to - was.from;
                                    }
                                }
                            }
                            comb_marks.extend(here);
                        }
                        _ => {}
                    }
                }
                // What shows of each mark: an end that reaches into a level line
                // stops at that line's edge (inside the ink no length shows).
                let shown: Vec<Piece> = comb_marks
                    .iter()
                    .map(|mark| {
                        let mut seen = *mark;
                        for line in near(&level, mark.to, 2.5)
                            .iter()
                            .chain(near(&level, mark.from, 2.5))
                        {
                            if line.from > mark.middle || mark.middle > line.to {
                                continue;
                            }
                            let (edge_top, edge_bottom) = (
                                line.middle - line.weight / 2.0,
                                line.middle + line.weight / 2.0,
                            );
                            if seen.to > edge_top && seen.to <= edge_bottom + 0.01 {
                                seen.to = edge_top;
                            }
                            if seen.from < edge_bottom && seen.from >= edge_top - 0.01 {
                                seen.from = edge_bottom;
                            }
                        }
                        seen
                    })
                    .collect();
                let extent = |of: fn(&Piece) -> f64| {
                    let all = shown.iter().map(of);
                    all.clone().fold(f64::NEG_INFINITY, f64::max)
                        - all.fold(f64::INFINITY, f64::min)
                };
                if !comb_marks.is_empty()
                    && (extent(|piece| piece.from) > SAME_EXTENT
                        || extent(|piece| piece.to) > SAME_EXTENT)
                {
                    found.mark_extents.push(format!(
                        "{name} p{number} comb {}: tops differ by {:.2}, bottoms by {:.2}",
                        cell.cell.id,
                        extent(|piece| piece.from),
                        extent(|piece| piece.to)
                    ));
                }
            }
            // Stretches that meet end to end on one line, with no line
            // crossing where they meet, in two weights.
            for (along, crossing, way) in
                [(&level, &upright, "level"), (&upright, &level, "upright")]
            {
                for (at, p) in along.iter().enumerate() {
                    for q in along[at + 1..]
                        .iter()
                        .take_while(|q| q.middle - p.middle <= 2.5)
                    {
                        let gap = p.from.max(q.from) - p.to.min(q.to);
                        let (meet_from, meet_to) = (
                            p.to.min(q.to).min(p.from.max(q.from)),
                            p.to.min(q.to).max(p.from.max(q.from)),
                        );
                        if (p.middle - q.middle).abs() <= p.weight.max(q.weight) / 2.0 + 0.02
                            && (-0.05..=NICK).contains(&gap)
                            && class(p.weight) != class(q.weight)
                            && class(p.weight).max(class(q.weight)) < THIRD_SLOT
                            && !crossed(crossing, meet_from, meet_to, p.middle)
                        {
                            found.weight_changes.push(format!(
                                "{name} p{number} {way} line at {:.2}: {:.2}..{:.2} is {:.2} pt, {:.2}..{:.2} is {:.2} pt",
                                p.middle, p.from, p.to, p.weight, q.from, q.to, q.weight
                            ));
                        }
                    }
                }
            }
            if name == "1801-2018 blank" && number == 1 {
                for (x, rows) in ONCE_HALF_COVERED {
                    for (top, bottom) in *rows {
                        found.named += 1;
                        let here: Vec<&Piece> = near(&upright, *x, 0.3)
                            .iter()
                            .filter(|piece| piece.to.min(*bottom) - piece.from.max(*top) > IN_ROW)
                            .collect();
                        let whole = matches!(here.as_slice(), [one]
                            if one.to.min(*bottom) - one.from.max(*top) >= FULL_HEIGHT * (bottom - top));
                        if !whole {
                            found
                                .half_covered
                                .push(format!("x {x} y {top}..{bottom}: {here:?}"));
                        }
                    }
                }
            }
        }
        // The ends that are a comb's own: no heavier than twice the lightest
        // weight a tenth of the form's marks were stored in.
        let stored: f64 = stored_marks.values().sum();
        let light = stored_marks
            .iter()
            .find(|(_, length)| **length >= LIGHT_SHARE * stored)
            .map(|(class, _)| *class);
        let mut end_classes: BTreeMap<i64, (usize, f64)> = BTreeMap::new();
        for (class, length) in ends {
            if light.is_some_and(|light| class <= 2 * light) {
                let entry = end_classes.entry(class).or_default();
                entry.0 += 1;
                entry.1 += length;
            }
        }
        let table = |classes: &BTreeMap<i64, (usize, f64)>| {
            classes
                .iter()
                .map(|(class, (count, length))| {
                    format!("{}: {count} over {length:.0} pt", points(*class))
                })
                .collect::<Vec<_>>()
                .join(", ")
        };
        let weights = format!(
            "{name}: marks {{{}}}, ends {{{}}}",
            table(&marks),
            table(&end_classes)
        );
        if marks.len() > 1 {
            found.mark_weights.push(weights.clone());
        }
        if end_classes.len() > 1 {
            found.end_weights.push(weights.clone());
        }
        found.weights.push(weights);
    }
    found
}

fn found() -> &'static Found {
    static FOUND: OnceLock<Found> = OnceLock::new();
    let found = FOUND.get_or_init(find);
    assert!(
        found.documents >= 124,
        "documents read: {}",
        found.documents
    );
    assert!(found.combs > 4_000, "combs read: {}", found.combs);
    assert!(found.marks > 30_000, "marks read: {}", found.marks);
    assert!(found.ends > 2_000, "comb ends read: {}", found.ends);
    assert!(
        found.lines > 100_000,
        "ink line pieces read: {}",
        found.lines
    );
    found
}

fn first(faults: &[String]) -> &[String] {
    &faults[..faults.len().min(12)]
}

#[test]
fn the_ordinary_marks_of_every_comb_of_a_form_have_one_weight() {
    let found = found();
    assert!(
        found.mark_weights.is_empty(),
        "{} of {} documents draw comb marks in more than one weight: {:#?}\nthe weights of every document: {:#?}",
        found.mark_weights.len(),
        found.documents,
        first(&found.mark_weights),
        found.weights
    );
}

#[test]
fn the_marks_of_one_comb_have_one_top_and_one_bottom() {
    let found = found();
    assert!(
        found.mark_extents.is_empty(),
        "{} of {} combs have marks of unequal height: {:#?}",
        found.mark_extents.len(),
        found.combs,
        first(&found.mark_extents)
    );
}

#[test]
fn the_own_ends_of_every_comb_of_a_form_have_one_weight() {
    let found = found();
    assert!(
        found.end_weights.is_empty(),
        "{} of {} documents draw the ends of their combs in more than one weight: {:#?}\nthe weights of every document: {:#?}",
        found.end_weights.len(),
        found.documents,
        first(&found.end_weights),
        found.weights
    );
}

#[test]
fn no_end_or_division_of_a_comb_is_drawn_in_two_weights_along_its_height() {
    let found = found();
    assert!(
        found.two_weights.is_empty(),
        "{} uprights of two weights at comb boundaries: {:#?}",
        found.two_weights.len(),
        first(&found.two_weights)
    );
}

#[test]
fn no_line_changes_weight_along_its_length() {
    let found = found();
    assert!(
        found.weight_changes.is_empty(),
        "{} lines drawn in stretches of unequal weight, of {} line pieces: {:#?}",
        found.weight_changes.len(),
        found.lines,
        first(&found.weight_changes)
    );
}

#[test]
fn no_mark_or_end_of_a_comb_has_moved_sideways() {
    let found = found();
    assert!(
        found.moved.is_empty(),
        "{} uprights at comb boundaries stand where no line piece stood: {:#?}",
        found.moved.len(),
        first(&found.moved)
    );
}

#[test]
fn the_box_ends_of_1801_once_covered_over_half_their_width_are_whole_lines() {
    let found = found();
    assert_eq!(found.named, 21, "named places read");
    assert!(
        found.half_covered.is_empty(),
        "not one upright over the row: {:#?}",
        found.half_covered
    );
}
