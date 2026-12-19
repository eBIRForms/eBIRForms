//! Every page of the 44 blank forms and of the print samples, as `layout`
//! hands it to the painters (form pages, continuation pages and the strips
//! laid over pages): every edge is drawn once and every box is closed. No two parallel ink lines less than a point apart run side by side
//! over two points or more with no line between them; the designed double
//! rules of the 2200 forms, more than a point apart, stay two lines; a box
//! edge beside a lighter line sits on that line, which stays straight; and no
//! ink line stops a hair short of the line across it.

use super::double_edges::{APART, side_by_side};
use super::line_presence_tests::form_pages;
use super::line_weight_tests::documents;
use super::{LINE_MAX_PT, Op, PageOps, is_ink, paints};
use crate::model::FilledPage;

/// Ends nearer than this are one end (a hundredth of a point and less is
/// the rounding of the stored numbers).
const ROUNDING: f64 = 0.02;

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
/// line, the line's middle, the line's weight, the box edge's weight, and
/// whether it has sides.
type OnLighterLine = (&'static str, usize, (f64, f64), f64, f64, f64, bool);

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
    ),
    (
        "1702mx-2018c",
        2,
        (32.76, 61.20),
        561.670,
        0.48,
        0.60,
        false,
    ),
    (
        "1702mx-2018c",
        2,
        (121.94, 140.42),
        561.670,
        0.48,
        0.60,
        false,
    ),
    ("2200a-2020", 1, (41.28, 55.32), 386.210, 0.48, 0.72, true),
    ("2200a-2020", 1, (288.96, 303.12), 386.210, 0.48, 0.72, true),
    ("2200an-2018", 1, (36.60, 50.76), 370.490, 0.48, 0.72, true),
    ("2200m-2018", 1, (36.00, 50.16), 364.970, 0.48, 0.72, true),
    ("2200t-2020", 1, (40.92, 54.96), 386.210, 0.48, 0.72, true),
    ("2200t-2020", 1, (289.80, 303.96), 386.210, 0.48, 0.72, true),
    ("2551q-2018", 1, (84.72, 98.88), 111.740, 0.48, 0.72, true),
    ("2551q-2018", 1, (157.08, 171.12), 111.740, 0.48, 0.72, true),
    ("2551q-2018", 1, (157.08, 171.12), 126.500, 0.48, 0.72, true),
    ("2551q-2018", 1, (197.64, 211.68), 585.910, 0.48, 0.72, true),
    ("2551q-2018", 1, (296.04, 310.20), 585.910, 0.48, 0.72, true),
];

#[test]
fn no_two_ink_lines_under_a_point_apart_run_side_by_side_on_any_form_or_sample() {
    let (mut pages, mut faults) = (0usize, Vec::new());
    for (name, filled) in &documents() {
        let laid = crate::layout(filled).expect("layout");
        for (number, areas) in drawn_by_frame(&laid) {
            pages += 1;
            for pair in side_by_side(&areas) {
                let (a, b) = (areas[pair.first], areas[pair.second]);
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
    for &(slug, number, (from, to), middle, line_weight, edge_weight, sides) in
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
        let level_at = |weight: f64| {
            areas.iter().copied().filter(move |area| {
                is_line(area) == Some(false)
                    && ((area[1] + area[3]) / 2.0 - middle).abs() < ROUNDING
                    && (area[3] - area[1] - weight).abs() < ROUNDING
            })
        };
        // The box edge: on the line's middle, at the box's weight (an
        // underline with no sides: the whole line at its weight).
        if !level_at(edge_weight).any(|area| {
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
        let line: Vec<Area> = level_at(line_weight).collect();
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
