//! Lines whose place in a frozen page is not the one BIR's own page shows.
//!
//! BIR's files draw some lines twice, before and after a white field; the
//! frozen page keeps the first, which lies under the field. Each of them was
//! measured on BIR's page. The other lines under white fields are blank there
//! too and stay where they are.

use crate::model::{RectRule, RuleData, identity_matrix};

/// Two lengths of the committed sheets are one within this.
const SAME: f64 = 0.005;
/// No line of a page is as heavy as this.
const HEAVIEST: f64 = 2.0;

/// A form, one of its pages (counted from 1) and what is known of its lines.
type OnPage<Line> = (&'static str, usize, &'static [Line]);

/// Lines BIR's file draws again after the white field over them: for each, its
/// left edge and top in the frozen page and its top on BIR's page.
const DRAWN_AGAIN: &[OnPage<(f64, f64, f64)>] = &[
    (
        "0605-1999",
        1,
        // Items 24C and 26C: the mark between the two digits of the day.
        &[(310.18, 741.84, 743.28), (310.18, 792.60, 794.04)],
    ),
    (
        "2550m-2007",
        1,
        &[
            // Item 1: the mark between the two digits of the month.
            (197.16, 99.24, 99.24),
            // The line between Items 20F and 21.
            (452.64, 538.20, 538.20),
            // Items 30C, 31B and 32C: the sides between month, day and year,
            // and the marks of the year.
            (273.48, 828.96, 828.96),
            (301.80, 828.96, 828.96),
            (312.84, 838.68, 838.68),
            (323.88, 838.68, 838.68),
            (334.92, 838.68, 838.68),
            (273.48, 843.36, 843.36),
            (301.80, 843.36, 843.36),
            (312.84, 853.56, 853.56),
            (323.88, 853.56, 853.56),
            (334.92, 853.56, 853.56),
            (273.48, 858.24, 858.24),
            (301.80, 858.24, 858.24),
            (312.84, 867.96, 867.96),
            (323.88, 867.96, 867.96),
            (334.92, 867.96, 867.96),
        ],
    ),
];

/// Lines to write on that BIR types as underscores, over the line of their
/// row: for each, its left edge and top in the frozen page. Their foot on BIR's
/// page is their top in the frozen one.
const WRITING_LINES: &[OnPage<(f64, f64)>] = &[
    // Items 30 and 31.
    ("1702mx-2018c", 2, &[(30.77, 846.11), (30.65, 857.39)]),
    // "Others (specify)", after "XA".
    (
        "2200a-2020",
        3,
        &[(39.42, 327.94), (39.42, 337.66), (39.42, 347.26)],
    ),
    // "Others (specify)", after "XT".
    (
        "2200t-2020",
        3,
        &[(38.94, 398.86), (38.94, 408.58), (38.94, 418.18)],
    ),
];

/// The way a line goes on from one of its ends.
enum Onward {
    Up,
    Right,
    Down,
}

/// Lines that stop short of the line they close a box or the page's frame
/// with, on BIR's page too: for each, its left edge and top in the frozen
/// page, which way it goes on, and up to where.
const STOPS_SHORT: &[OnPage<(f64, f64, Onward, f64)>] = &[
    // Item 5 (1702-Q: Item 4), the two boxes of the tax codes: the lower right
    // corner of one and the upper right corner of the other.
    (
        "1702ex-2018",
        1,
        &[
            (354.67, 150.62, Onward::Right, 391.15),
            (390.67, 154.22, Onward::Up, 153.74),
        ],
    ),
    (
        "1702mx-2018c",
        1,
        &[
            (354.67, 152.90, Onward::Right, 391.15),
            (390.67, 156.50, Onward::Up, 156.02),
        ],
    ),
    (
        "1702q-2018",
        1,
        &[
            (354.67, 142.58, Onward::Right, 391.15),
            (390.67, 146.18, Onward::Up, 145.70),
        ],
    ),
    (
        "1702rt-2018c",
        1,
        &[
            (354.67, 147.14, Onward::Right, 391.15),
            (390.67, 150.74, Onward::Up, 150.26),
        ],
    ),
    // The frame beside the first line of the last column's heading, in both
    // tables of Schedule 3.
    (
        "2550m-2007",
        2,
        &[
            (590.04, 78.96, Onward::Down, 279.60),
            (590.04, 279.60, Onward::Down, 390.48),
        ],
    ),
];

/// Puts the lines of `slug`'s page `page` (counted from 1) where BIR's page
/// shows them, and closes the boxes and the frame it leaves open.
pub(super) fn as_bir_shows_them(slug: &str, page: usize, rules: &mut Vec<RuleData>) {
    for (_, _, lines) in DRAWN_AGAIN
        .iter()
        .filter(|(form, on, _)| *form == slug && *on == page)
    {
        for (left, top, shown_top) in *lines {
            let Some(index) = line_at(rules, *left, *top) else {
                continue;
            };
            let RuleData::Rect(mut line) = rules.remove(index) else {
                continue;
            };
            let after = after_the_fields(rules, &line, index);
            let foot = line.y + line.h;
            line.y = *shown_top;
            line.h = hundredths(foot - line.y);
            rules.insert(after, RuleData::Rect(line));
        }
    }
    for (_, _, lines) in WRITING_LINES
        .iter()
        .filter(|(form, on, _)| *form == slug && *on == page)
    {
        for (left, top) in *lines {
            if let Some(index) = line_at(rules, *left, *top)
                && let RuleData::Rect(line) = &mut rules[index]
            {
                line.y = hundredths(line.y - line.h);
            }
        }
    }
    for (_, _, lines) in STOPS_SHORT
        .iter()
        .filter(|(form, on, _)| *form == slug && *on == page)
    {
        for (left, top, onward, end) in *lines {
            let Some(index) = line_at(rules, *left, *top) else {
                continue;
            };
            let RuleData::Rect(mut line) = rules.remove(index) else {
                continue;
            };
            match onward {
                Onward::Up => {
                    line.h = hundredths(line.y + line.h - end);
                    line.y = *end;
                }
                Onward::Right => line.w = hundredths(end - line.x),
                Onward::Down => line.h = hundredths(end - line.y),
            }
            let after = after_the_fields(rules, &line, index);
            rules.insert(after, RuleData::Rect(line));
        }
    }
}

/// The place in the page's order behind every field that lies over `line`, and
/// not before `index`, where it was.
fn after_the_fields(rules: &[RuleData], line: &RectRule, index: usize) -> usize {
    rules
        .iter()
        .rposition(|rule| is_field_over(rule, line))
        .map_or(index, |field| (field + 1).max(index))
}

fn hundredths(value: f64) -> f64 {
    (value * 100.0).round() / 100.0
}

/// The black line whose left edge and top are these.
fn line_at(rules: &[RuleData], left: f64, top: f64) -> Option<usize> {
    rules.iter().position(|rule| {
        matches!(rule, RuleData::Rect(line)
            if line.fill == "#000000"
                && line.w.min(line.h) < HEAVIEST
                && (line.x - left).abs() < SAME
                && (line.y - top).abs() < SAME)
    })
}

/// Whether `rule` is a field, white or grey, that lies over part of `line`.
fn is_field_over(rule: &RuleData, line: &RectRule) -> bool {
    matches!(rule, RuleData::Rect(field)
        if field.fill != "#000000"
            && field.matrix == identity_matrix()
            && field.x < line.x + line.w - SAME
            && field.x + field.w > line.x + SAME
            && field.y < line.y + line.h - SAME
            && field.y + field.h > line.y + SAME)
}

#[cfg(test)]
mod tests {
    use super::*;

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

    #[test]
    fn a_line_drawn_again_stands_after_the_field_over_it() {
        let mark = rect(310.18, 741.84, 0.75, 4.44, "#000000");
        let blank = rect(313.30, 742.56, 0.75, 3.0, "#000000");
        let field = rect(296.40, 727.32, 27.6, 18.96, "#ffffff");
        let side = rect(296.02, 726.95, 0.75, 19.71, "#000000");
        let stored = vec![mark, blank.clone(), field.clone(), side.clone()];
        let mut rules = stored.clone();
        as_bir_shows_them("0605-1999", 1, &mut rules);
        let shown = rect(310.18, 743.28, 0.75, 3.0, "#000000");
        assert_eq!(rules, vec![blank, field, shown, side]);
        for (slug, page) in [("0605-1999", 2), ("2550m-2007", 1)] {
            let mut other = stored.clone();
            as_bir_shows_them(slug, page, &mut other);
            assert_eq!(other, stored, "{slug} page {page} keeps its lines");
        }
    }

    #[test]
    fn a_line_that_stops_short_reaches_the_line_it_meets() {
        // The lower right corner of a box: its foot, its side, and the grey
        // beside it, which lies over the corner.
        let foot = rect(354.67, 150.62, 36.0, 0.48, "#000000");
        let side = rect(390.67, 140.9, 0.48, 9.72, "#000000");
        let grey = rect(390.67, 150.62, 13.44, 0.48, "#d9d9d9");
        let mut rules = vec![side.clone(), foot, grey.clone()];
        as_bir_shows_them("1702ex-2018", 1, &mut rules);
        let whole = rect(354.67, 150.62, 36.48, 0.48, "#000000");
        assert_eq!(rules, vec![side, grey, whole]);

        // The upper right corner: the side goes on over the top line's end.
        let top = rect(354.67, 153.74, 36.0, 0.48, "#000000");
        let side = rect(390.67, 154.22, 0.48, 9.72, "#000000");
        let mut rules = vec![top.clone(), side];
        as_bir_shows_them("1702ex-2018", 1, &mut rules);
        let whole = rect(390.67, 153.74, 0.48, 10.2, "#000000");
        assert_eq!(rules, vec![top, whole]);

        // The frame, in three pieces: no gap is left between them.
        let piece = |top: f64, foot: f64| rect(590.04, top, 1.92, foot - top, "#000000");
        let mut rules = vec![
            piece(78.96, 270.48),
            piece(279.6, 381.36),
            piece(390.48, 918.0),
        ];
        as_bir_shows_them("2550m-2007", 2, &mut rules);
        let edges: Vec<(f64, f64)> = rules
            .iter()
            .map(|rule| match rule {
                RuleData::Rect(piece) => (piece.y, hundredths(piece.y + piece.h)),
                _ => unreachable!("only lines are given"),
            })
            .collect();
        assert_eq!(edges, [(78.96, 279.6), (279.6, 390.48), (390.48, 918.0)]);
    }

    #[test]
    fn a_line_to_write_on_stands_where_its_underscore_does() {
        let mut rules = vec![
            rect(15.6, 328.73, 580.44, 0.48, "#000000"),
            rect(39.42, 327.94, 18.15, 0.41, "#000000"),
        ];
        let row_line = rules[0].clone();
        as_bir_shows_them("2200a-2020", 3, &mut rules);
        let raised = rect(39.42, 327.53, 18.15, 0.41, "#000000");
        assert_eq!(rules, vec![row_line, raised]);
    }
}
