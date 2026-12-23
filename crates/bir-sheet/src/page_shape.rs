//! What every page of a sheet holds to: it carries more than its header, and
//! each of its frames closes with a line as thick as its sides.

use crate::model::{FormPageData, RectRule, RuleData};
use crate::ops::rgb;

/// The thickness of a frame's side: thicker than a line between cells.
const SIDE: std::ops::RangeInclusive<f64> = 1.0..=3.0;

/// The least height of a frame's side: a comb's thick mark is shorter.
const SIDE_HEIGHT: f64 = 12.0;

/// How far past a frame's sides its closing line may start or end.
const LINE_END: f64 = 3.0;

/// The least distance between a frame's two sides.
const FRAME_WIDTH: f64 = 250.0;

/// How far from the end of a frame's sides its closing line may lie.
const NEAR: f64 = 2.2;

/// How far the pieces of one line may lie apart, or two sides end unevenly.
const PIECES: f64 = 0.6;

/// The least gap a closing line leaves to the next frame's line.
#[cfg(feature = "convert")]
const FRAME_GAP: f64 = 1.0;

/// How much thinner than its sides a closing line may be.
const SAME_WEIGHT: f64 = 0.35;

/// The lines of a header's own frame reach this far under its last row.
const HEADER_LINES: f64 = 3.0;

/// A dark rectangle's edges on its page.
#[derive(Clone, Copy, Debug)]
struct Bar {
    left: f64,
    top: f64,
    right: f64,
    bottom: f64,
}

impl Bar {
    fn of(rule: &RuleData) -> Option<Self> {
        let RuleData::Rect(RectRule {
            x,
            y,
            w,
            h,
            fill,
            matrix: m,
            ..
        }) = rule
        else {
            return None;
        };
        let dark = rgb(fill).is_some_and(|channels| channels.iter().all(|c| *c < 128));
        (dark && m[1] == 0.0 && m[2] == 0.0 && m[0] > 0.0 && m[3] > 0.0).then(|| Self {
            left: m[0] * x + m[4],
            top: m[3] * y + m[5],
            right: m[0] * (x + w) + m[4],
            bottom: m[3] * (y + h) + m[5],
        })
    }

    fn width(self) -> f64 {
        self.right - self.left
    }

    fn height(self) -> f64 {
        self.bottom - self.top
    }

    fn is_side(self) -> bool {
        SIDE.contains(&self.width()) && self.height() > SIDE.end() + 1.0
    }
}

/// The upright thick lines of a page, each joined from its pieces.
fn sides(rules: &[RuleData]) -> Vec<Bar> {
    let mut pieces: Vec<Bar> = rules
        .iter()
        .filter_map(Bar::of)
        .filter(|bar| bar.is_side())
        .collect();
    pieces.sort_by(|a, b| a.top.total_cmp(&b.top));
    let mut joined: Vec<Bar> = Vec::new();
    for piece in pieces {
        let goes_on = joined.iter_mut().find(|side| {
            (side.left - piece.left).abs() < PIECES
                && (side.right - piece.right).abs() < PIECES
                && piece.top <= side.bottom + PIECES
        });
        match goes_on {
            Some(side) => side.bottom = side.bottom.max(piece.bottom),
            None => joined.push(piece),
        }
    }
    joined.retain(|side| side.height() > SIDE_HEIGHT);
    joined
}

/// Whether `lines`, sorted by their left edges, reach from one side of a frame
/// to the other without a gap.
fn reach_across(left: Bar, right: Bar, lines: impl Iterator<Item = Bar>) -> bool {
    let reach = lines.fold(left.right, |reach, bar| {
        if bar.left <= reach + PIECES {
            reach.max(bar.right)
        } else {
            reach
        }
    });
    reach + PIECES >= right.left
}

/// A frame whose closing line is thinner than its sides, on its whole length
/// or on a part of it.
pub(crate) struct ThinClosing {
    left: Bar,
    right: Bar,
    /// The places of the closing line's thinner pieces in the page's rules.
    line: Vec<usize>,
}

#[cfg(test)]
impl std::fmt::Display for ThinClosing {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "the frame from {:.1} to {:.1} ends at {:.1} on {} thinner line(s)",
            self.left.left,
            self.right.right,
            self.left.bottom,
            self.line.len()
        )
    }
}

/// The frames of a page whose sides end together on a line across them that
/// is thinner than they are, or thinner on a part of its length.
pub(crate) fn thin_closings(rules: &[RuleData]) -> Vec<ThinClosing> {
    let sides = sides(rules);
    let mut found = Vec::new();
    for left in &sides {
        for right in &sides {
            if right.left - left.left < FRAME_WIDTH
                || (right.bottom - left.bottom).abs() >= NEAR
                || (right.width() - left.width()).abs() >= SAME_WEIGHT
            {
                continue;
            }
            let end = left.bottom.max(right.bottom);
            let mut line: Vec<(usize, Bar)> = rules
                .iter()
                .enumerate()
                .filter_map(|(index, rule)| Some((index, Bar::of(rule)?)))
                .filter(|(_, bar)| {
                    bar.height() <= *SIDE.end()
                        && bar.width() > *SIDE.end()
                        && (bar.bottom - end).abs().min((bar.top - end).abs()) < NEAR
                        && bar.left > left.left - LINE_END
                        && bar.right < right.right + LINE_END
                })
                .collect();
            // The next frame's own top line may lie as near: the closing line
            // is the nearest to the sides' end.
            let away = |bar: &Bar| (bar.bottom - end).abs().min((bar.top - end).abs());
            let Some(top) = line
                .iter()
                .min_by(|a, b| away(&a.1).total_cmp(&away(&b.1)))
                .map(|(_, bar)| bar.top)
            else {
                continue;
            };
            line.retain(|(_, bar)| (bar.top - top).abs() < PIECES);
            line.sort_by(|a, b| a.1.left.total_cmp(&b.1.left));
            // The pieces close the frame, and those as thick as its sides
            // alone do not.
            let weight = left.width().min(right.width());
            let thin = |bar: &Bar| bar.height() < weight - SAME_WEIGHT;
            let pieces = || line.iter().map(|(_, bar)| *bar);
            if reach_across(*left, *right, pieces())
                && !reach_across(*left, *right, pieces().filter(|bar| !thin(bar)))
            {
                let thinner = line.iter().filter(|(_, bar)| thin(bar));
                found.push(ThinClosing {
                    left: *left,
                    right: *right,
                    line: thinner.map(|(index, _)| *index).collect(),
                });
            }
        }
    }
    found
}

/// Closes every frame of a page with a line as thick as its sides. A thinner
/// closing line grows away from the frame's cells, and the sides with it, as
/// far as the next frame's line leaves room; the rest it takes inside.
#[cfg(feature = "convert")]
pub(crate) fn close_frames(rules: &mut [RuleData]) {
    for frame in thin_closings(rules) {
        let weight = frame.left.width().min(frame.right.width());
        let mut end = frame.left.bottom.max(frame.right.bottom);
        let bars: Vec<Bar> = rules.iter().filter_map(Bar::of).collect();
        for index in &frame.line {
            let Some(bar) = Bar::of(&rules[*index]) else {
                continue;
            };
            let next = bars
                .iter()
                .filter(|other| {
                    other.top >= bar.bottom && other.left < bar.right && other.right > bar.left
                })
                .map(|other| other.top)
                .fold(f64::INFINITY, f64::min);
            let room = (next - FRAME_GAP - bar.bottom).max(0.0);
            let bottom = bar.bottom + (weight - bar.height()).min(room);
            end = end.max(bottom);
            set_edges(&mut rules[*index], bottom - weight, bottom);
        }
        for side in [frame.left, frame.right] {
            for rule in rules.iter_mut() {
                let ends_here = Bar::of(rule).is_some_and(|bar| {
                    bar.is_side()
                        && (bar.left - side.left).abs() < PIECES
                        && (bar.right - side.right).abs() < PIECES
                        && (bar.bottom - side.bottom).abs() < PIECES
                });
                if ends_here && let Some(bar) = Bar::of(rule) {
                    set_edges(rule, bar.top, end);
                }
            }
        }
    }
}

/// Moves a rectangle's top and bottom edges to `top` and `bottom` on its page.
#[cfg(feature = "convert")]
fn set_edges(rule: &mut RuleData, top: f64, bottom: f64) {
    let thousandths = |value: f64| (value * 1000.0).round() / 1000.0;
    if let RuleData::Rect(rect) = rule {
        rect.y = thousandths((top - rect.matrix[5]) / rect.matrix[3]);
        rect.h = thousandths((bottom - rect.matrix[5]) / rect.matrix[3] - rect.y);
    }
}

/// Whether a page carries nothing under its header: no box, line or text
/// under the row its TIN and name print in, the first row it is filled in.
pub(crate) fn holds_only_its_header(page: &FormPageData) -> bool {
    let Some(first) = page
        .cells
        .iter()
        .filter(|cell| cell.fillable())
        .min_by(|a, b| a.y.total_cmp(&b.y))
    else {
        return false;
    };
    let row_end = page
        .cells
        .iter()
        .filter(|cell| cell.fillable() && cell.y < first.y + first.h)
        .map(|cell| cell.y + cell.h)
        .fold(first.y + first.h, f64::max);
    let under = |y: f64| y > row_end + HEADER_LINES;
    let ends = |rule: &RuleData| match rule {
        RuleData::Rect(rect) => rect.matrix[3] * (rect.y + rect.h) + rect.matrix[5],
        _ => 0.0,
    };
    !page
        .cells
        .iter()
        .any(|cell| under(cell.y + cell.h) || cell.fillable() && cell.y >= row_end)
        && !page.captions.iter().any(|text| under(text.anchor_y))
        && !page.rules.iter().any(|rule| under(ends(rule)))
}
