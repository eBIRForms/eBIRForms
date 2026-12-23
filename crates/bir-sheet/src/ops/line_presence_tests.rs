//! Every page of the 44 blank forms and of the print samples: no line is
//! lost and none is gained. Every stretch of a stored ink line that shows in
//! sheet order (the page's rules, then the backings of its values) has ink
//! along it in the operations `layout` hands to the painters (itself, the
//! line at least as heavy it is drawn into a hair beside it, or, for a line
//! the edge step recorded as merged, dropped or moved, the line it now prints
//! as), and no ink line is drawn along a stretch where sheet order shows none
//! (the line the edge step drew for recorded lines shows where they did).
//!
//! Sheet order is read here from the rules alone: a line shows where no
//! later rectangle of another colour lies over it, a lighter line crossing it
//! apart (a white rule across grey cells never cuts the dark lines between
//! them). Where a later path or
//! picture lies, what shows is not known from the rules, and nothing is asked.

use super::double_edges::Moved;
use super::line_weight_tests::documents;
use super::{
    Bounds, Cover, LINE_MAX_PT, Op, PageOps, backings_of, cover_of, is_ink, is_line, leaves_whole,
    paints, rings_as_lines, rule_paint_order, subtract,
};
use crate::model::{FilledPage, FilledSheet, RectRule, RuleData, identity_matrix};

/// A shown stretch shorter than this is a remnant between two fills, not a
/// stretch of a line (lengths are in the page's own frame).
const STRETCH: f64 = 1.0;
/// A shown piece thinner than this is the rounding of two edges.
const THIN: f64 = 0.05;
/// The longest stretch along a line that may change beside ink that shows: a
/// gap closed between two stretches of one line, a line's edge painted again
/// beside a value's backing, a comb mark brought to the height of its comb
/// (across the 1.56 pt band some sheets leave white between a box's caption
/// row and its slots).
const BESIDE_SHOWN: f64 = 2.0;
/// How far beside a stored line the line at least as heavy it is drawn into
/// may lie, edge to edge: a hairline drawn against a box's edge prints as
/// that edge.
const INTO_HEAVIER: f64 = 0.48;
/// How far beside a line the edge step recorded may lie from it: the line it
/// was merged, dropped or moved into is at most a point away, a hair more in a
/// row of boxes, and a hairline drawn into such a line before lies up to a
/// thin line's width further.
const RECORDED: f64 = super::double_edges::APART + super::double_edges::ROW + 0.48;
/// How far across a line its ink may lie from where the stored line showed:
/// a line brought to another weight keeps its middle.
const ACROSS: f64 = 0.12;
const FIT: f64 = 1e-6;

type Area = [f64; 4];

fn area(rect: &RectRule) -> Area {
    [rect.x, rect.y, rect.x + rect.w, rect.y + rect.h]
}

/// Along and across extents of an area read as a line running `upright`.
fn spans(area: &Area, upright: bool) -> ((f64, f64), (f64, f64)) {
    let (x, y) = ((area[0], area[2]), (area[1], area[3]));
    if upright { (y, x) } else { (x, y) }
}

/// The ink lines of a page as they show in sheet order, and the bounds of
/// the paths and pictures under which what shows is not known.
fn shown(page: &FilledPage) -> (Vec<Area>, Vec<Bounds>) {
    let mut rules = rings_as_lines(&page.rules);
    rules.extend(backings_of(&page.cells));
    let covers: Vec<Cover<'_>> = rules.iter().map(cover_of).collect();
    let unknown: Vec<Bounds> = covers
        .iter()
        .filter_map(|cover| match cover {
            Cover::OneColour(_, bounds) | Cover::Other(bounds) => Some(*bounds),
            _ => None,
        })
        .collect();
    let mut parts = Vec::new();
    for (index, rule) in rules.iter().enumerate() {
        let RuleData::Rect(line) = rule else {
            continue;
        };
        if !(is_ink(&line.fill) && is_line(line) && line.matrix == identity_matrix()) {
            continue;
        }
        let whole = area(line);
        let mut left = vec![line.clone()];
        for cover in &covers[index + 1..] {
            let Cover::Rect(over, _) = cover else {
                continue;
            };
            let lies_over = over.x < whole[2]
                && over.x + over.w > whole[0]
                && over.y < whole[3]
                && over.y + over.h > whole[1];
            if lies_over && !leaves_whole(over, line) && over.matrix == identity_matrix() {
                left = left.iter().flat_map(|part| subtract(part, over)).collect();
            }
        }
        parts.extend(left.iter().map(area));
    }
    (parts, unknown)
}

/// The ink rectangles `layout` draws in a page's own frame.
fn drawn(page: &FilledPage, ops: &PageOps) -> Vec<Area> {
    ops.ops
        .iter()
        .filter_map(|op| match op {
            Op::Rect(rect)
                if is_ink(&rect.fill) && !paints(&rect.stroke) && rect.matrix == page.transform =>
            {
                Some([rect.x, rect.y, rect.x + rect.w, rect.y + rect.h])
            }
            _ => None,
        })
        .collect()
}

/// The stretches of `from..to` longer than `over` that none of `covered`
/// takes in.
fn open(from: f64, to: f64, mut covered: Vec<(f64, f64)>, over: f64) -> Vec<(f64, f64)> {
    covered.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut gaps = Vec::new();
    let mut at = from;
    for (start, end) in covered {
        if at >= to {
            break;
        }
        if start > at + FIT {
            gaps.push((at, start.min(to)));
        }
        at = at.max(end);
    }
    if at < to - FIT {
        gaps.push((at, to));
    }
    gaps.retain(|(start, end)| end - start > over);
    gaps
}

/// The extents along `line` (running `upright`) of the `others` that lie
/// within `reach` of it across.
fn along(line: &Area, upright: bool, others: &[Area], reach: f64) -> Vec<(f64, f64)> {
    let ((from, to), (near, far)) = spans(line, upright);
    others
        .iter()
        .filter_map(|other| {
            let ((other_from, other_to), (other_near, other_far)) = spans(other, upright);
            (other_near < far + reach
                && other_far > near - reach
                && other_from < to
                && other_to > from)
                .then_some((other_from, other_to))
        })
        .collect()
}

/// Whether `line` (running `upright`) is the recorded line `from`: it runs
/// along it and its middle lies within it (a line brought to another weight
/// keeps its middle), or it is a lighter line drawn into it a hair beside
/// it. A line merely near a recorded line is not that line.
fn is_recorded(line: &Area, upright: bool, from: &Area) -> bool {
    let ((line_from, line_to), (near, far)) = spans(line, upright);
    let ((from_from, from_to), (from_near, from_far)) = spans(from, upright);
    if line_to <= from_from || line_from >= from_to {
        return false;
    }
    let middle = (near + far) / 2.0;
    let within = middle >= from_near - ACROSS && middle <= from_far + ACROSS;
    let gap = (from_near - far).max(near - from_far);
    let drawn_into = far - near <= from_far - from_near + FIT && gap <= INTO_HEAVIER;
    within || drawn_into
}

/// The along-extents of `line` (running `upright`) that the edge step
/// moved: where `line` is itself a recorded line, the stretch the line it
/// now prints as runs along.
fn moved_along(line: &Area, upright: bool, moves: &[Moved]) -> Vec<(f64, f64)> {
    moves
        .iter()
        .filter(|moved| is_recorded(line, upright, &moved.from))
        .flat_map(|moved| along(line, upright, &[moved.into], RECORDED))
        .collect()
}

/// The along-extents of a drawn `piece` that a recorded line printing as it
/// stands for: the stored lines that are each such recorded line.
fn drawn_for_moved(
    piece: &Area,
    upright: bool,
    moves: &[Moved],
    shown: &[Area],
) -> Vec<(f64, f64)> {
    let ((from, to), _) = spans(piece, upright);
    moves
        .iter()
        .filter(|moved| !along(piece, upright, &[moved.into], ACROSS).is_empty())
        .flat_map(|moved| {
            shown
                .iter()
                .filter(|part| is_recorded(part, upright, &moved.from))
                .map(|part| spans(part, upright).0)
                .collect::<Vec<_>>()
        })
        .map(|(start, end)| (start.max(from), end.min(to)))
        .filter(|(start, end)| end > start)
        .collect()
}

/// Each form page of a filled sheet with the page `layout` made of it.
pub(super) fn form_pages<'a>(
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

#[test]
fn no_line_is_lost_and_none_is_gained_on_any_form_or_sample() {
    let (mut stretches, mut pieces) = (0usize, 0usize);
    let mut lost = Vec::new();
    let mut gained = Vec::new();
    for (name, filled) in &documents() {
        let pages = crate::layout(filled).expect("layout");
        let moves = super::edge_moves(filled);
        for (number, ((page, ops), moves)) in form_pages(filled, &pages)
            .into_iter()
            .zip(&moves)
            .enumerate()
        {
            let number = number + 1;
            let (shown, unknown) = shown(page);
            let drawn = drawn(page, ops);
            // Every stretch that shows has ink along it.
            for part in &shown {
                let upright = part[3] - part[1] > part[2] - part[0];
                let ((from, to), (near, far)) = spans(part, upright);
                if far - near < THIN || to - from < STRETCH {
                    continue;
                }
                stretches += 1;
                let heavier: Vec<Area> = drawn
                    .iter()
                    .filter(|ink| {
                        let (_, (ink_near, ink_far)) = spans(ink, upright);
                        ink_far - ink_near >= far - near - FIT
                    })
                    .copied()
                    .collect();
                let mut covered = along(part, upright, &drawn, -FIT);
                covered.extend(along(part, upright, &heavier, INTO_HEAVIER));
                covered.extend(moved_along(part, upright, moves));
                covered.extend(along(part, upright, &unknown, 0.0));
                for (start, end) in open(from, to, covered, BESIDE_SHOWN) {
                    lost.push(format!(
                        "{name} p{number}: no ink along {start:.2}..{end:.2} of the {} line at {near:.2}..{far:.2}",
                        if upright { "upright" } else { "level" }
                    ));
                }
            }
            // Every line drawn runs where a stored line shows.
            for piece in &drawn {
                let upright = piece[3] - piece[1] > piece[2] - piece[0];
                let ((from, to), (near, far)) = spans(piece, upright);
                if far - near > LINE_MAX_PT || to - from < 2.0 * (far - near) {
                    continue;
                }
                pieces += 1;
                let mut covered = along(piece, upright, &shown, ACROSS);
                covered.extend(drawn_for_moved(piece, upright, moves, &shown));
                covered.extend(along(piece, upright, &unknown, 0.0));
                for (start, end) in open(from, to, covered, BESIDE_SHOWN) {
                    gained.push(format!(
                        "{name} p{number}: ink along {start:.2}..{end:.2} of the {} line at {near:.2}..{far:.2}, where no stored line shows",
                        if upright { "upright" } else { "level" }
                    ));
                }
            }
        }
    }
    assert!(stretches > 100_000, "shown stretches read: {stretches}");
    assert!(pieces > 100_000, "drawn line pieces read: {pieces}");
    assert!(
        lost.is_empty() && gained.is_empty(),
        "{} stretches of {stretches} lost: {:#?}\n{} of {pieces} drawn line pieces gained: {:#?}",
        lost.len(),
        &lost[..lost.len().min(12)],
        gained.len(),
        &gained[..gained.len().min(12)]
    );
}

fn rect(x: f64, y: f64, w: f64, h: f64, fill: &str) -> RuleData {
    RuleData::Rect(RectRule {
        x,
        y,
        w,
        h,
        fill: fill.to_owned(),
        stroke: String::new(),
        stroke_width: 0.0,
        matrix: identity_matrix(),
    })
}

/// The ink rectangles of `rules` as left, top, right and bottom in
/// hundredths, sorted.
fn ink(rules: &[RuleData]) -> Vec<[i64; 4]> {
    let mut found: Vec<[i64; 4]> = rules
        .iter()
        .filter_map(|rule| match rule {
            RuleData::Rect(r) if is_ink(&r.fill) => {
                Some([r.x, r.y, r.x + r.w, r.y + r.h].map(|v| (v * 100.0).round() as i64))
            }
            _ => None,
        })
        .collect();
    found.sort_unstable();
    found
}

#[test]
fn a_lighter_rule_crossing_an_ink_line_does_not_cut_it() {
    // Grey cells either side of a black upright, a white rule across all.
    let rules = vec![
        rect(0.0, 0.0, 10.0, 20.0, "#d9d9d9"),
        rect(10.42, 0.0, 10.0, 20.0, "#d9d9d9"),
        rect(10.0, 0.0, 0.42, 20.0, "#000000"),
        rect(0.0, 9.79, 20.42, 0.42, "#ffffff"),
    ];
    let (ordered, _) = rule_paint_order(&rules, &[]);
    assert_eq!(
        ink(&ordered),
        vec![[1000, 0, 1042, 2000]],
        "one upright, uncut"
    );
}

#[test]
fn the_white_of_a_double_line_that_runs_along_the_ink_stays() {
    // Two black uprights with a white rule along them, between them and
    // over half of each: the black keeps its whole width, the white between
    // stays white.
    let rules = vec![
        rect(10.0, 0.0, 0.42, 20.0, "#000000"),
        rect(11.26, 0.0, 0.42, 20.0, "#000000"),
        rect(10.21, 0.0, 1.26, 20.0, "#ffffff"),
    ];
    let (ordered, _) = rule_paint_order(&rules, &[]);
    assert_eq!(
        ink(&ordered),
        vec![[1000, 0, 1042, 2000], [1126, 0, 1168, 2000]],
        "two lines"
    );
    let white_between = ordered.iter().any(|rule| {
        matches!(rule, RuleData::Rect(r) if !is_ink(&r.fill) && r.x <= 10.42 && r.x + r.w >= 11.26)
    });
    assert!(white_between, "the white between them: {ordered:#?}");
}

#[test]
fn no_ink_line_of_any_form_or_sample_is_cut_where_a_lighter_line_crosses_it() {
    // How far from the light line the ink on either side of it reaches.
    const REACH: f64 = 0.6;
    let (mut crossings, mut cut) = (0usize, std::collections::BTreeSet::new());
    for (name, filled) in &documents() {
        let pages = crate::layout(filled).expect("layout");
        for (number, (page, ops)) in form_pages(filled, &pages).into_iter().enumerate() {
            let number = number + 1;
            // The lines as they paint before the first caption, in the page's
            // own frame.
            let lines: Vec<(bool, Area)> = ops
                .ops
                .iter()
                .take_while(|op| !matches!(op, Op::Text(_)))
                .filter_map(|op| match op {
                    Op::Rect(rect)
                        if !paints(&rect.stroke)
                            && rect.matrix == page.transform
                            && rect.w.min(rect.h) <= LINE_MAX_PT
                            && rect.w.max(rect.h) >= 2.0 * rect.w.min(rect.h) =>
                    {
                        Some((
                            is_ink(&rect.fill),
                            [rect.x, rect.y, rect.x + rect.w, rect.y + rect.h],
                        ))
                    }
                    _ => None,
                })
                .collect();
            let dark: Vec<&Area> = lines
                .iter()
                .filter(|(ink, _)| *ink)
                .map(|(_, a)| a)
                .collect();
            let dark_areas: Vec<Area> = dark.iter().map(|area| **area).collect();
            for (_, light) in lines.iter().filter(|(ink, _)| !*ink) {
                let light_upright = light[3] - light[1] > light[2] - light[0];
                for line in &dark {
                    let upright = line[3] - line[1] > line[2] - line[0];
                    // A dark line with ink on both sides of the light line, on
                    // the same line, is a line the light one crosses.
                    let ((from, to), (near, far)) = spans(line, upright);
                    let ((light_from, light_to), (light_near, light_far)) =
                        spans(light, light_upright);
                    if upright == light_upright
                        || light_from > near
                        || light_to < far
                        || from > light_near - REACH
                        || to < light_near - REACH
                    {
                        continue;
                    }
                    let same_line = along(line, upright, &dark_areas, -FIT);
                    let runs_on = same_line.iter().any(|(start, end)| {
                        *start <= light_far + REACH && *end > light_far + REACH
                    });
                    if !runs_on {
                        continue;
                    }
                    crossings += 1;
                    let whole = same_line
                        .iter()
                        .any(|(start, end)| *start <= light_near && *end >= light_far);
                    if !whole {
                        cut.insert(format!(
                            "{name} p{number}: the ink line at {near:.2}..{far:.2} has no ink at {light_near:.2}..{light_far:.2} where a lighter line crosses it"
                        ));
                    }
                }
            }
        }
    }
    assert!(crossings > 0, "crossings read: {crossings}");
    assert!(
        cut.is_empty(),
        "{} of {crossings} crossings cut: {:#?}",
        cut.len(),
        cut.iter().take(12).collect::<Vec<_>>()
    );
}

#[test]
fn only_the_recorded_line_itself_may_be_covered_by_where_it_moved() {
    // A box edge 0.5 heavy at 10..10.5, recorded; a line of its own 0.8 pt
    // away; the edge brought to 0.6 about its middle; a hairline drawn into
    // the edge 0.3 beside it.
    let from = [0.0, 10.0, 20.0, 10.5];
    assert!(is_recorded(&[0.0, 10.0, 20.0, 10.5], false, &from));
    assert!(is_recorded(&[0.0, 9.95, 20.0, 10.55], false, &from));
    assert!(is_recorded(&[2.0, 10.8, 18.0, 10.9], false, &from));
    assert!(!is_recorded(&[0.0, 11.3, 20.0, 11.8], false, &from));
    assert!(!is_recorded(&[0.0, 8.7, 20.0, 9.2], false, &from));
    assert!(!is_recorded(&[30.0, 10.0, 40.0, 10.5], false, &from));
}

#[test]
fn a_line_beside_a_recorded_edge_is_not_covered_by_where_that_edge_went() {
    // A box edge at 10..10.5 moved up onto 9.5..10; a line of its own 0.8
    // below the edge's old place, 1.3 below where it went.
    let moves = [Moved {
        from: [0.0, 10.0, 20.0, 10.5],
        into: [0.0, 9.5, 20.0, 10.0],
    }];
    assert!(
        moved_along(&[0.0, 11.3, 20.0, 11.8], false, &moves).is_empty(),
        "the neighbour needs ink of its own"
    );
    assert_eq!(
        moved_along(&[0.0, 10.0, 20.0, 10.5], false, &moves),
        vec![(0.0, 20.0)],
        "the recorded edge is covered where it went"
    );
}

/// The lines of BIR's files that lie under a white field and show nowhere,
/// where BIR's own page is blank as well: the form, the page, how many lines,
/// and the area that holds them, each with its whole length.
const BLANK_ON_BIRS_PAGE: &[(&str, usize, usize, Area)] = &[
    ("0605-1999", 1, 2, [313.30, 742.56, 314.05, 796.32]),
    ("1601c-2018", 1, 1, [461.14, 118.82, 461.38, 127.22]),
    ("1604c-2018", 1, 2, [189.98, 126.26, 572.38, 135.86]),
    ("1604e-2018", 1, 2, [189.98, 132.26, 572.38, 141.98]),
    ("1707a-2021", 2, 24, [45.96, 195.98, 103.58, 525.55]),
    ("2200s-2018", 1, 6, [132.14, 114.38, 572.02, 121.58]),
    ("2550m-2007", 1, 17, [256.20, 295.32, 575.28, 871.56]),
    ("2553-1999", 1, 11, [246.60, 798.12, 314.04, 826.92]),
];
/// The white of the boxes drawn anew for the TIN with its branch code of five
/// digits: they take the place of the boxes under them.
const DRAWN_ANEW: &str = "#fff";
/// How far beside a hidden line another line that shows stands for it.
const STANDS_FOR: f64 = 1.2;

/// The ink lines of `rules` that later fields hide, in whole or for more than
/// a mark's length, and along which no other line shows.
fn hidden_under_fields(rules: &[RuleData]) -> Vec<Area> {
    let mut shown = Vec::new();
    let mut covered = Vec::new();
    for (index, rule) in rules.iter().enumerate() {
        let RuleData::Rect(line) = rule else {
            continue;
        };
        if !(is_ink(&line.fill) && is_line(line) && line.matrix == identity_matrix()) {
            continue;
        }
        let mut left = vec![line.clone()];
        let mut anew = false;
        for later in &rules[index + 1..] {
            let RuleData::Rect(field) = later else {
                continue;
            };
            if is_ink(&field.fill) || !paints(&field.fill) || leaves_whole(field, line) {
                continue;
            }
            let after: Vec<RectRule> = left.iter().flat_map(|part| subtract(part, field)).collect();
            anew |= after != left && field.fill == DRAWN_ANEW;
            left = after;
        }
        if left != [line.clone()] && !anew {
            covered.push(area(line));
        }
        shown.extend(
            left.iter()
                .map(area)
                .filter(|part| (part[2] - part[0]).min(part[3] - part[1]) > THIN),
        );
    }
    covered.retain(|line| {
        let upright = line[3] - line[1] > line[2] - line[0];
        let ((from, to), _) = spans(line, upright);
        let hidden: f64 = open(from, to, along(line, upright, &shown, STANDS_FOR), 0.6)
            .iter()
            .map(|(start, end)| end - start)
            .sum();
        hidden > 1.5
    });
    covered
}

#[test]
fn no_white_field_hides_a_line_that_shows_on_birs_page() {
    let mut faults = Vec::new();
    let mut reviewed = 0;
    for slug in crate::embedded_slugs() {
        let sheet = crate::embedded_sheet(slug).expect("embedded sheet");
        let pages = sheet.papers.iter().flat_map(|paper| &paper.pages);
        for (number, page) in pages.enumerate() {
            let number = number + 1;
            let hidden = hidden_under_fields(&page.rules);
            let (count, within) = BLANK_ON_BIRS_PAGE
                .iter()
                .find(|(form, on, ..)| *form == slug && *on == number)
                .map_or((0, [0.0; 4]), |(_, _, count, within)| (*count, *within));
            reviewed += count;
            let outside = hidden.iter().any(|line| {
                line[0] < within[0] - 0.01
                    || line[1] < within[1] - 0.01
                    || line[2] > within[2] + 0.01
                    || line[3] > within[3] + 0.01
            });
            if hidden.len() != count || outside {
                faults.push(format!(
                    "{slug} p{number}: {} lines under white fields, {count} of them blank on BIR's page: {hidden:.2?}",
                    hidden.len()
                ));
            }
        }
    }
    assert_eq!(reviewed, 65, "every reviewed page is read");
    assert!(faults.is_empty(), "{faults:#?}");
}
