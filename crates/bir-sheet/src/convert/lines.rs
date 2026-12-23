//! Lines whose place in a frozen page is not the one BIR's own page shows.
//!
//! BIR's files draw some lines twice, before and after a white field; the
//! frozen page keeps the first, which lies under the field. Each of them was
//! measured on BIR's page. The other lines under white fields are blank there
//! too and stay where they are.

use crate::model::{RectRule, RuleData, identity_matrix};

/// Two lengths of the committed sheets are one within this.
const SAME: f64 = 0.005;

/// Lines BIR's file draws again after the white field over them: the form, the
/// page and, for each, its left edge and top in the frozen page and its top on
/// BIR's page.
const DRAWN_AGAIN: &[(&str, usize, &[(f64, f64, f64)])] = &[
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

/// Puts the lines of `slug`'s page `page` (counted from 1) where BIR's page
/// shows them.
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
            let after = rules
                .iter()
                .rposition(|rule| is_field_over(rule, &line))
                .map_or(index, |field| (field + 1).max(index));
            let foot = line.y + line.h;
            line.y = *shown_top;
            line.h = hundredths(foot - line.y);
            rules.insert(after, RuleData::Rect(line));
        }
    }
}

fn hundredths(value: f64) -> f64 {
    (value * 100.0).round() / 100.0
}

/// The black line whose left edge and top are these.
fn line_at(rules: &[RuleData], left: f64, top: f64) -> Option<usize> {
    rules.iter().position(|rule| {
        matches!(rule, RuleData::Rect(line)
            if line.fill == "#000000"
                && line.w.min(line.h) < 1.0
                && (line.x - left).abs() < SAME
                && (line.y - top).abs() < SAME)
    })
}

/// Whether `rule` is a white field that lies over part of `line`.
fn is_field_over(rule: &RuleData, line: &RectRule) -> bool {
    matches!(rule, RuleData::Rect(field)
        if field.fill == "#ffffff"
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
}
