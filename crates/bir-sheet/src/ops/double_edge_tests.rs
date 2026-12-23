//! Every page of the 44 blank forms and of the print samples, as `layout`
//! hands it to the painters (form pages, continuation pages and the strips
//! laid over pages): every edge is drawn once and every box is closed. No two parallel ink lines less than a point apart run side by side
//! over two points or more with no line between them; the designed double
//! rules of the 2200 forms, more than a point apart, stay two lines; a box
//! edge beside a lighter line sits on that line, which stays straight; and no
//! ink line stops a hair short of the line across it.

use super::double_edges::{APART, Kind, side_by_side};
use super::line_presence_tests::form_pages;
use super::line_weight_tests::documents;
use super::{LINE_MAX_PT, Op, PageOps, is_ink, paints};
use crate::model::FilledPage;

/// Ends nearer than this are one end (a hundredth of a point and less is
/// the rounding of the stored numbers).
const ROUNDING: f64 = 0.02;
/// Half a printer pixel at 600 dpi, in points.
const HALF_PIXEL: f64 = 72.0 / 600.0 / 2.0;

type Area = [f64; 4];

/// The ink rectangles `layout` draws in a page's own frame, before the
/// first caption (the lines; the repeats after the values' backings are the
/// same lines again).
fn drawn(page: &FilledPage, ops: &PageOps) -> Vec<Area> {
    ops.ops
        .iter()
        .take_while(|op| !matches!(op, Op::Text(_)))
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

/// The ink rectangles of every page `layout` hands out (form pages,
/// continuation pages and the strips laid over pages), by the frame they
/// are drawn in.
fn drawn_by_frame(pages: &[PageOps]) -> Vec<(usize, Vec<Area>)> {
    let mut groups: Vec<(usize, [f64; 6], Vec<Area>)> = Vec::new();
    for (number, page) in pages.iter().enumerate() {
        for op in &page.ops {
            let Op::Rect(rect) = op else {
                continue;
            };
            if !is_ink(&rect.fill) || paints(&rect.stroke) {
                continue;
            }
            let area = [rect.x, rect.y, rect.x + rect.w, rect.y + rect.h];
            match groups
                .iter_mut()
                .find(|(at, matrix, _)| *at == number + 1 && *matrix == rect.matrix)
            {
                Some((_, _, areas)) => {
                    if !areas.contains(&area) {
                        areas.push(area);
                    }
                }
                None => groups.push((number + 1, rect.matrix, vec![area])),
            }
        }
    }
    groups
        .into_iter()
        .map(|(number, _, areas)| (number, areas))
        .collect()
}

fn is_line(area: &Area) -> Option<bool> {
    let (w, h) = (area[2] - area[0], area[3] - area[1]);
    let (thin, long) = (w.min(h), w.max(h));
    (thin > 0.0 && thin <= LINE_MAX_PT && long >= 2.0 * thin).then_some(w < h)
}

/// The designed double rules: two lines 1.44 heavy across the page, their
/// tops this far down (form, page, first, second).
const DESIGNED_DOUBLE_RULES: &[(&str, usize, f64, f64)] = &[
    ("2200a-2020", 1, 121.1, 123.74),
    ("2200a-2020", 1, 355.61, 358.25),
    ("2200a-2020", 1, 402.05, 404.69),
    ("2200a-2020", 1, 752.74, 755.38),
    ("2200a-2020", 2, 125.42, 128.06),
    ("2200a-2020", 3, 117.38, 120.02),
    ("2200an-2018", 2, 132.62, 135.26),
    ("2200an-2018", 2, 734.02, 736.66),
    ("2200c-2018", 1, 132.14, 134.78),
    ("2200c-2018", 1, 330.29, 332.93),
    ("2200c-2018", 1, 377.21, 379.85),
    ("2200c-2018", 1, 745.18, 747.82),
    ("2200c-2018", 2, 115.1, 117.74),
    ("2200m-2018", 2, 133.22, 135.74),
    ("2200m-2018", 2, 443.69, 446.33),
    ("2200m-2018", 2, 754.18, 756.7),
    ("2200p-2020", 1, 119.54, 122.18),
    ("2200p-2020", 1, 354.05, 356.69),
    ("2200p-2020", 1, 400.49, 403.13),
    ("2200p-2020", 1, 752.86, 755.5),
    ("2200p-2020", 2, 99.74, 102.38),
    ("2200t-2020", 1, 121.1, 123.74),
    ("2200t-2020", 1, 355.61, 358.25),
    ("2200t-2020", 1, 402.05, 404.69),
    ("2200t-2020", 1, 754.42, 757.06),
    ("2200t-2020", 2, 115.1, 117.74),
    ("2200t-2020", 3, 121.94, 124.58),
];

/// A box edge on a lighter line: form, page, the edge's extent along the
/// line, the line's middle, the line's weight, the box edge's weight,
/// whether it has sides, whether the line is upright, and how far the box
/// edge's middle may lie from the line's middle.
type OnLighterLine = (
    &'static str,
    usize,
    (f64, f64),
    f64,
    f64,
    f64,
    bool,
    bool,
    f64,
);

/// The box edges that lie beside a lighter line running past them, on the
/// blank forms: (form, page, the edge's extent along the line, the line's
/// middle, the line's weight, the box edge's weight, whether it has sides).
/// The two of 1702MX's second page are short heavier underlines in a grey
/// row, with no sides: one line, of the heavier weight where they lie.
const BOX_ON_A_LIGHTER_LINE: &[OnLighterLine] = &[
    (
        "1701ms-2024",
        1,
        (269.34, 280.50),
        108.150,
        0.50,
        1.00,
        true,
        false,
        ROUNDING,
    ),
    (
        "1701ms-2024",
        1,
        (328.02, 339.62),
        108.150,
        0.50,
        1.00,
        true,
        false,
        ROUNDING,
    ),
    (
        "1702mx-2018c",
        2,
        (32.76, 61.20),
        561.670,
        0.48,
        0.60,
        false,
        false,
        ROUNDING,
    ),
    (
        "1702mx-2018c",
        2,
        (121.94, 140.42),
        561.670,
        0.48,
        0.60,
        false,
        false,
        ROUNDING,
    ),
    (
        "2200a-2020",
        1,
        (41.28, 55.32),
        386.210,
        0.48,
        0.72,
        true,
        false,
        ROUNDING,
    ),
    (
        "2200a-2020",
        1,
        (288.96, 303.12),
        386.210,
        0.48,
        0.72,
        true,
        false,
        ROUNDING,
    ),
    (
        "2200an-2018",
        1,
        (36.60, 50.76),
        370.490,
        0.48,
        0.72,
        true,
        false,
        ROUNDING,
    ),
    (
        "2200m-2018",
        1,
        (36.00, 50.16),
        364.970,
        0.48,
        0.72,
        true,
        false,
        ROUNDING,
    ),
    (
        "2200t-2020",
        1,
        (40.92, 54.96),
        386.210,
        0.48,
        0.72,
        true,
        false,
        ROUNDING,
    ),
    (
        "2200t-2020",
        1,
        (289.80, 303.96),
        386.210,
        0.48,
        0.72,
        true,
        false,
        ROUNDING,
    ),
    (
        "2551q-2018",
        1,
        (84.72, 98.88),
        111.740,
        0.48,
        0.72,
        true,
        false,
        ROUNDING,
    ),
    (
        "2551q-2018",
        1,
        (157.08, 171.12),
        111.740,
        0.48,
        0.72,
        true,
        false,
        ROUNDING,
    ),
    (
        "2551q-2018",
        1,
        (157.08, 171.12),
        126.500,
        0.48,
        0.72,
        true,
        false,
        ROUNDING,
    ),
    (
        "2551q-2018",
        1,
        (197.64, 211.68),
        585.910,
        0.48,
        0.72,
        true,
        false,
        ROUNDING,
    ),
    (
        "2551q-2018",
        1,
        (296.04, 310.20),
        585.910,
        0.48,
        0.72,
        true,
        false,
        ROUNDING,
    ),
    // The sides of 1701MS's total box, below a lighter upright (the box
    // covers under half of the line), 0.05 off its middle: within half a
    // 600 dpi pixel.
    (
        "1701ms-2024",
        1,
        (605.95, 622.05),
        326.450,
        1.00,
        1.50,
        false,
        true,
        HALF_PIXEL,
    ),
    (
        "1701ms-2024",
        1,
        (605.95, 622.05),
        461.480,
        1.00,
        1.50,
        false,
        true,
        HALF_PIXEL,
    ),
];

/// The lines to write on that stand under a point over the line of their row,
/// as on BIR's own pages: the form and the line's ends. Each of the three rows
/// "Others (specify)" has one after its "XA" and "XT".
const WRITING_LINES: &[(&str, (f64, f64))] = &[
    ("2200a-2020", (39.42, 57.57)),
    ("2200t-2020", (38.94, 57.09)),
];

#[test]
fn no_two_ink_lines_under_a_point_apart_run_side_by_side_on_any_form_or_sample() {
    let (mut pages, mut faults) = (0usize, Vec::new());
    let mut writing_lines = std::collections::BTreeMap::new();
    let documents = documents();
    for (name, filled) in &documents {
        let laid = crate::layout(filled).expect("layout");
        for (number, areas) in drawn_by_frame(&laid) {
            pages += 1;
            for pair in side_by_side(&areas) {
                let (a, b) = (areas[pair.first], areas[pair.second]);
                let same = |x: f64, y: f64| (x - y).abs() <= ROUNDING;
                let written_on = WRITING_LINES.iter().find(|(form, (from, to))| {
                    pair.kind == Kind::WritingLine
                        && filled.slug == *form
                        && same(a[0], *from)
                        && same(a[2], *to)
                });
                if let Some((form, _)) = written_on {
                    *writing_lines.entry((name, *form, number)).or_insert(0) += 1;
                    continue;
                }
                faults.push(format!(
                    "{name} p{number}: {} lines {a:.2?} and {b:.2?}, {:.2} apart ({:?})",
                    if pair.upright { "upright" } else { "level" },
                    pair.gap,
                    pair.kind
                ));
            }
        }
    }
    assert!(pages > 300, "pages read: {pages}");
    assert!(
        faults.is_empty(),
        "{} pairs of lines under {APART} pt apart: {:#?}",
        faults.len(),
        &faults[..faults.len().min(16)]
    );
    let forms: std::collections::BTreeSet<&str> =
        writing_lines.keys().map(|(_, form, _)| *form).collect();
    assert_eq!(forms.len(), WRITING_LINES.len(), "{writing_lines:?}");
    assert!(
        writing_lines.values().all(|lines| lines % 3 == 0),
        "each row has its line: {writing_lines:?}"
    );
}

#[test]
fn the_designed_double_rules_stay_two_lines_of_one_weight() {
    let documents = documents();
    let mut faults = Vec::new();
    for &(slug, number, first, second) in DESIGNED_DOUBLE_RULES {
        let (_, filled) = documents
            .iter()
            .find(|(name, _)| *name == format!("{slug} blank"))
            .expect("the form");
        let laid = crate::layout(filled).expect("layout");
        let (page, ops) = form_pages(filled, &laid)[number - 1];
        let areas = drawn(page, ops);
        for top in [first, second] {
            let found = areas.iter().any(|area| {
                (area[1] - top).abs() < ROUNDING
                    && (area[3] - area[1] - 1.44).abs() < ROUNDING
                    && area[2] - area[0] > 500.0
            });
            if !found {
                faults.push(format!("{slug} p{number}: no rule 1.44 heavy from {top}"));
            }
        }
    }
    assert!(faults.is_empty(), "{faults:#?}");
}

#[test]
fn a_box_edge_beside_a_lighter_line_sits_on_it_and_the_line_stays_straight() {
    let documents = documents();
    let mut faults = Vec::new();
    for &(slug, number, (from, to), middle, line_weight, edge_weight, sides, upright, off) in
        BOX_ON_A_LIGHTER_LINE
    {
        let (_, filled) = documents
            .iter()
            .find(|(name, _)| *name == format!("{slug} blank"))
            .expect("the form");
        let laid = crate::layout(filled).expect("layout");
        let (page, ops) = form_pages(filled, &laid)[number - 1];
        let areas = drawn(page, ops);
        let place = format!("{slug} p{number} {from:.2}..{to:.2} on {middle:.2}");
        // Along and across the line's way.
        let way = move |area: &Area| {
            if upright {
                [area[1], area[0], area[3], area[2]]
            } else {
                *area
            }
        };
        let areas: Vec<Area> = areas.iter().map(way).collect();
        let level_at = |weight: f64, off: f64| {
            areas.iter().copied().filter(move |area| {
                is_line(area) == Some(false)
                    && ((area[1] + area[3]) / 2.0 - middle).abs() < off
                    && (area[3] - area[1] - weight).abs() < ROUNDING
            })
        };
        // The box edge: on the line's middle (within the entry's allowance),
        // at the box's weight (an underline with no sides: the whole line at
        // its weight).
        if !level_at(edge_weight, off).any(|area| {
            if sides {
                (area[0] - from).abs() < ROUNDING && (area[2] - to).abs() < ROUNDING
            } else {
                area[0] <= from + ROUNDING && area[2] >= to - ROUNDING
            }
        }) {
            faults.push(format!(
                "{place}: no box edge {edge_weight} heavy on the line"
            ));
        }
        // The line: straight up to the box and on from it, never along it.
        let line: Vec<Area> = level_at(line_weight, ROUNDING).collect();
        if line
            .iter()
            .any(|area| area[0] < to - ROUNDING && area[2] > from + ROUNDING)
        {
            faults.push(format!("{place}: the line is drawn along the box edge"));
        }
        // The box closed: its sides reach the line's middle at both ends.
        for end in [from, to].into_iter().filter(|_| sides) {
            let side = areas.iter().any(|area| {
                is_line(area) == Some(true)
                    && area[0] <= end + 0.8
                    && area[2] >= end - 0.8
                    && area[1] <= middle + ROUNDING
                    && area[3] >= middle - ROUNDING
            });
            if !side {
                faults.push(format!("{place}: no side reaches the line at {end:.2}"));
            }
        }
    }
    assert!(faults.is_empty(), "{faults:#?}");
}

#[test]
fn every_box_is_closed_no_ink_line_stops_a_hair_short_of_the_line_across_it() {
    let (mut ends, mut faults) = (0usize, Vec::new());
    for (name, filled) in &documents() {
        let laid = crate::layout(filled).expect("layout");
        for (number, areas) in drawn_by_frame(&laid) {
            let lines: Vec<(bool, Area)> = areas
                .iter()
                .filter_map(|area| is_line(area).map(|upright| (upright, *area)))
                .collect();
            for (upright, line) in &lines {
                // Along and across its way.
                let span = |area: &Area, upright: bool| {
                    if upright {
                        ((area[1], area[3]), (area[0], area[2]))
                    } else {
                        ((area[0], area[2]), (area[1], area[3]))
                    }
                };
                let ((from, to), (near, far)) = span(line, *upright);
                for (end, ahead) in [(from, false), (to, true)] {
                    ends += 1;
                    let touches = areas.iter().any(|other| {
                        let ((o_from, o_to), (o_near, o_far)) = span(other, *upright);
                        other != line
                            && o_near < far - 1e-6
                            && o_far > near + 1e-6
                            && o_from <= end + 1e-6
                            && o_to >= end - 1e-6
                    });
                    if touches {
                        continue;
                    }
                    let short =
                        lines
                            .iter()
                            .filter(|(way, _)| way != upright)
                            .find_map(|(_, across)| {
                                let ((a_from, a_to), (a_near, a_far)) = span(across, !*upright);
                                let gap = if ahead { a_near - end } else { end - a_far };
                                (a_from <= near + 1e-6
                                    && a_to >= far - 1e-6
                                    && gap > ROUNDING
                                    && gap < APART)
                                    .then_some(gap)
                            });
                    if let Some(gap) = short {
                        faults.push(format!(
                            "{name} p{number}: the {} line {line:.2?} stops {gap:.2} short of the line across it",
                            if *upright { "upright" } else { "level" }
                        ));
                    }
                }
            }
        }
    }
    assert!(ends > 100_000, "line ends read: {ends}");
    assert!(
        faults.is_empty(),
        "{} line ends stop short: {:#?}",
        faults.len(),
        &faults[..faults.len().min(16)]
    );
}

/// Along and across extents of a line running `upright`.
fn along_across(area: &Area, upright: bool) -> (f64, f64, f64, f64) {
    if upright {
        (area[1], area[3], area[0], area[2])
    } else {
        (area[0], area[2], area[1], area[3])
    }
}

#[test]
fn a_line_is_one_weight_where_most_of_it_is_heavy() {
    // Pieces shorter than this (a comb's mark) are not pieces of a line, and
    // lines no heavier than this are at one weight along their length.
    const PIECE: f64 = 6.0;
    const HEAVY: f64 = 0.8;
    let (mut lines, mut faults) = (0usize, Vec::new());
    for (name, filled) in &documents() {
        let laid = crate::layout(filled).expect("layout");
        for (number, areas) in drawn_by_frame(&laid) {
            for upright in [false, true] {
                let pieces: Vec<(f64, f64, f64, f64)> = areas
                    .iter()
                    .filter(|area| is_line(area) == Some(upright))
                    .map(|area| along_across(area, upright))
                    .filter(|piece| piece.1 - piece.0 >= PIECE)
                    .collect();
                let joined = |a: &(f64, f64, f64, f64), b: &(f64, f64, f64, f64)| {
                    let overlap = a.3.min(b.3) - a.2.max(b.2);
                    overlap >= (a.3 - a.2).min(b.3 - b.2) / 2.0
                        && ((a.1 - b.0).abs() <= 0.05 || (b.1 - a.0).abs() <= 0.05)
                };
                // Each line: its pieces end to end.
                let mut seen = vec![false; pieces.len()];
                for start in 0..pieces.len() {
                    if seen[start] {
                        continue;
                    }
                    seen[start] = true;
                    let (mut todo, mut chain) = (vec![start], Vec::new());
                    while let Some(at) = todo.pop() {
                        chain.push(pieces[at]);
                        for next in 0..pieces.len() {
                            if !seen[next] && joined(&pieces[at], &pieces[next]) {
                                seen[next] = true;
                                todo.push(next);
                            }
                        }
                    }
                    let weight = |p: &(f64, f64, f64, f64)| p.3 - p.2;
                    let heavy = chain.iter().map(weight).fold(0.0, f64::max);
                    let light = chain.iter().map(weight).fold(f64::MAX, f64::min);
                    if chain.len() < 2 || heavy - light <= 0.05 || heavy <= HEAVY {
                        continue;
                    }
                    lines += 1;
                    let length: f64 = chain.iter().map(|p| p.1 - p.0).sum();
                    let heavy_length: f64 = chain
                        .iter()
                        .filter(|p| heavy - weight(p) <= 0.05)
                        .map(|p| p.1 - p.0)
                        .sum();
                    let (from, to) = chain
                        .iter()
                        .fold((f64::MAX, f64::MIN), |(f, t), p| (f.min(p.0), t.max(p.1)));
                    let way = if upright { "upright" } else { "level" };
                    if heavy_length > length / 2.0 {
                        faults.push(format!(
                            "{name} p{number}: the {way} line {from:.2}..{to:.2} is {heavy:.2} heavy over {heavy_length:.2} of {length:.2} and lighter elsewhere"
                        ));
                    }
                }
            }
        }
    }
    assert!(lines > 0, "no line of two weights read");
    assert!(
        faults.is_empty(),
        "{} of {lines}: {faults:#?}",
        faults.len()
    );
}

#[test]
fn no_heavy_line_has_a_gap_that_a_line_across_does_not_fill_across_its_whole_width() {
    let (mut gaps, mut faults) = (0usize, Vec::new());
    for (name, filled) in &documents() {
        let laid = crate::layout(filled).expect("layout");
        for (number, areas) in drawn_by_frame(&laid) {
            for upright in [false, true] {
                let heavy: Vec<(f64, f64, f64, f64)> = areas
                    .iter()
                    .filter(|area| is_line(area) == Some(upright))
                    .map(|area| along_across(area, upright))
                    .filter(|piece| piece.3 - piece.2 > 0.8)
                    .collect();
                let across: Vec<(f64, f64, f64, f64)> = areas
                    .iter()
                    .filter(|area| is_line(area) == Some(!upright))
                    .map(|area| along_across(area, !upright))
                    .collect();
                for a in &heavy {
                    for b in &heavy {
                        let gap = b.0 - a.1;
                        let overlap = a.3.min(b.3) - a.2.max(b.2);
                        if gap <= 1e-6 || gap >= 1.0 || overlap < (a.3 - a.2).min(b.3 - b.2) / 2.0 {
                            continue;
                        }
                        let (near, far) = (a.2.min(b.2), a.3.max(b.3));
                        // What the lines across cover of the gap's width.
                        let over: Vec<&(f64, f64, f64, f64)> = across
                            .iter()
                            .filter(|c| {
                                c.2 <= a.1 + 1e-6 && c.3 >= b.0 - 1e-6 && c.0 < far && c.1 > near
                            })
                            .collect();
                        if over.is_empty() {
                            continue;
                        }
                        gaps += 1;
                        if !over.iter().any(|c| c.0 <= near + 1e-6 && c.1 >= far - 1e-6) {
                            faults.push(format!(
                                "{name} p{number}: the heavy {} line at {near:.2}..{far:.2} has a gap {:.2}..{:.2} the line across fills only in part",
                                if upright { "upright" } else { "level" },
                                a.1, b.0
                            ));
                        }
                    }
                }
            }
        }
    }
    assert!(
        faults.is_empty(),
        "{} of {gaps} gaps: {faults:#?}",
        faults.len()
    );
}

/// A painted rectangle (left, top, right, bottom) in the page's own frame,
/// with whether it is ink and whether it is white (a box's own interior).
fn painted(rule: &crate::model::RuleData) -> Option<(Area, bool, bool)> {
    match rule {
        crate::model::RuleData::Rect(rect)
            if paints(&rect.fill) && rect.matrix == crate::model::identity_matrix() =>
        {
            Some((
                [rect.x, rect.y, rect.x + rect.w, rect.y + rect.h],
                is_ink(&rect.fill),
                rect.fill.eq_ignore_ascii_case("#ffffff"),
            ))
        }
        _ => None,
    }
}

#[test]
fn no_unpainted_strip_opens_between_a_fill_and_a_line_it_touched_as_stored() {
    // Just outside a fill's edge: half a printer pixel at 600 dpi.
    const OUT: f64 = HALF_PIXEL;
    let inside =
        |area: &Area, x: f64, y: f64| x >= area[0] && x <= area[2] && y >= area[1] && y <= area[3];
    let (mut touched, mut faults) = (0usize, Vec::new());
    for (name, filled) in &documents() {
        let before = super::stored_pieces(filled);
        let after = super::lines_after_edges(filled);
        for (number, (lines_before, (lines_after, areas_after))) in
            before.iter().zip(&after).enumerate()
        {
            let ink_before: Vec<Area> = lines_before
                .iter()
                .filter_map(painted)
                .filter(|(_, ink, _)| *ink)
                .map(|(area, ..)| area)
                .collect();
            // Any paint covers paper, a box's white interior included.
            let cover_after: Vec<Area> = lines_after
                .iter()
                .chain(areas_after)
                .filter_map(painted)
                .map(|(area, ..)| area)
                .collect();
            // Fills, and grey pieces thin enough to be line pieces.
            for fill in areas_after
                .iter()
                .chain(lines_after)
                .filter_map(painted)
                .filter(|(_, ink, white)| !*ink && !*white)
                .map(|(area, ..)| area)
            {
                let (mx, my) = ((fill[0] + fill[2]) / 2.0, (fill[1] + fill[3]) / 2.0);
                for (x, y) in [
                    (fill[0] - OUT, my),
                    (fill[2] + OUT, my),
                    (mx, fill[1] - OUT),
                    (mx, fill[3] + OUT),
                ] {
                    if !ink_before.iter().any(|line| inside(line, x, y)) {
                        continue;
                    }
                    touched += 1;
                    if !cover_after.iter().any(|area| inside(area, x, y)) {
                        faults.push(format!(
                            "{name} p{}: unpainted paper at {x:.2},{y:.2} beside the fill {:.2},{:.2}..{:.2},{:.2}, where a stored line was",
                            number + 1,
                            fill[0],
                            fill[1],
                            fill[2],
                            fill[3]
                        ));
                    }
                }
            }
        }
    }
    assert!(touched > 0, "no fill beside a line read");
    assert!(
        faults.is_empty(),
        "{} of {touched}: {faults:#?}",
        faults.len()
    );
}
