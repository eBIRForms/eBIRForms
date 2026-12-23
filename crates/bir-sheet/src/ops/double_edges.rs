//! Every edge is drawn once. Two parallel ink lines less than a point apart
//! (edge to edge, in the form's own points), side by side over at least two
//! points with no ink line between them, print as one line:
//!
//! - two box edges of one length side by side (stacked or neighbouring
//!   boxes) are one shared edge at the middle of the gap, at the heavier
//!   weight;
//! - a box edge beside a line that runs its whole length and is at least as
//!   heavy (a section rule, a row line, a frame) is not drawn: that line is
//!   its edge;
//! - the boxes of one row are alike: where the edge of one is drawn into the
//!   line beside it, so is that of each other box of the row, though its edge
//!   lies a little ([`ROW`]) further from the line;
//! - a box edge beside such a line that is lighter moves onto the line,
//!   centred on it, at the box's weight, and the line is not drawn along it,
//!   so the line stays straight and reads heavier only where the box sits;
//! - a line to write on or an underline, short and with no sides, over a row
//!   line that runs on past both its ends stays: both are drawn.
//!
//! The lines that end on a moved or dropped edge from the box's side (its
//! sides, the marks of a comb) reach the edge as it is drawn, so every box
//! stays closed and filled to its edges (a fill that ends at a moved edge,
//! within its length, follows it), and a line that ends less than a point short of a line
//! across it, touching nothing, reaches that line (a comb's marks reach the
//! box line they rise from). Lines crossing both are left as they are, and
//! so is every caption and value.

use super::{is_ink, is_line};
use crate::model::{RectRule, RuleData, identity_matrix};

/// Two lines nearer than this, edge to edge, print as one.
pub(super) const APART: f64 = 1.0;
/// How far apart the edges of the boxes of one row lie at most, across them.
pub(super) const ROW: f64 = 1.5;
/// The shortest stretch two lines must run side by side.
pub(super) const BESIDE: f64 = 2.0;
/// Ends of two lines no further apart than this are one end.
const SAME_END: f64 = 0.5;
/// Weights within this are one weight.
const SAME_WEIGHT: f64 = 0.05;
/// How far past an edge's thickness a line may end and still end on it.
const ENDS_ON: f64 = 0.15;
/// How long a stretch of a line between two others must be to part them.
const BETWEEN: f64 = 0.5;
const FIT: f64 = 1e-6;

/// An ink line the step merged, dropped or moved, by its area before
/// (`from`) and the line it now prints as (`into`), in the page's own frame.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Moved {
    pub(super) from: [f64; 4],
    pub(super) into: [f64; 4],
}

/// Records `from` printing as `into`; what printed as `from` before now
/// prints as `into` too.
fn record(moves: &mut Vec<Moved>, from: [f64; 4], into: [f64; 4]) {
    for moved in moves.iter_mut() {
        if moved.into == from {
            moved.into = into;
        }
    }
    moves.push(Moved { from, into });
}

/// What two lines side by side print as.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Kind {
    /// Two box edges of one length: one edge at the middle.
    Shared,
    /// A box edge beside a line at least as heavy: the line.
    IntoLine,
    /// A box edge beside a lighter line: the box edge on the line.
    OnLighterLine,
    /// A line to write on or an underline over a row line: both.
    WritingLine,
    /// Side by side over part of their lengths only: left as they are.
    Partial,
}

/// A line by its extent along its way and across it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Line {
    pub(super) from: f64,
    pub(super) to: f64,
    pub(super) near: f64,
    pub(super) far: f64,
}

impl Line {
    fn of(area: [f64; 4], upright: bool) -> Self {
        let [x0, y0, x1, y1] = area;
        let ((from, to), (near, far)) = if upright {
            ((y0, y1), (x0, x1))
        } else {
            ((x0, x1), (y0, y1))
        };
        Self {
            from,
            to,
            near,
            far,
        }
    }

    fn weight(&self) -> f64 {
        self.far - self.near
    }

    fn middle(&self) -> f64 {
        (self.near + self.far) / 2.0
    }

    fn area(&self, upright: bool) -> [f64; 4] {
        if upright {
            [self.near, self.from, self.far, self.to]
        } else {
            [self.from, self.near, self.to, self.far]
        }
    }

    /// Whether this line runs along the whole of `other`.
    fn runs_along(&self, other: &Line) -> bool {
        self.from <= other.from + SAME_END && self.to >= other.to - SAME_END
    }
}

/// Two parallel lines side by side: `first` lies before `second` across their way.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Beside {
    pub(super) upright: bool,
    pub(super) kind: Kind,
    pub(super) gap: f64,
    /// Indices into the areas the pair was found in.
    pub(super) first: usize,
    pub(super) second: usize,
}

/// Whether an area (left, top, right, bottom) is a line, and which way.
fn way(area: &[f64; 4]) -> Option<bool> {
    let (w, h) = (area[2] - area[0], area[3] - area[1]);
    let (thin, long) = (w.min(h), w.max(h));
    (thin > 0.0 && thin <= super::LINE_MAX_PT && long >= 2.0 * thin).then_some(w < h)
}

/// Whether `line` stands over `row_line` as a line to write on or under a
/// word: with no line across that touches it, and with `row_line` running on
/// past both its ends.
fn is_writing_line(line: &Line, row_line: &Line, areas: &[[f64; 4]]) -> bool {
    let inside = row_line.from < line.from - SAME_END && row_line.to > line.to + SAME_END;
    inside
        && line.far < row_line.near
        && !areas.iter().any(|area| {
            let [left, top, right, foot] = *area;
            way(area) == Some(true)
                && right > line.from - ENDS_ON
                && left < line.to + ENDS_ON
                && foot > line.near - ENDS_ON
                && top < line.far + ENDS_ON
        })
}

/// Every pair of parallel ink lines among `areas` less than [`APART`] apart,
/// side by side over [`BESIDE`] or more, with no line of their way between
/// them; before them, the box edges further from their line than that whose
/// row has a box among those pairs.
pub(super) fn side_by_side(areas: &[[f64; 4]]) -> Vec<Beside> {
    let mut found = Vec::new();
    for upright in [false, true] {
        let mut further = Vec::new();
        let mut lines: Vec<(usize, Line)> = areas
            .iter()
            .enumerate()
            .filter(|(_, area)| way(area) == Some(upright))
            .map(|(index, area)| (index, Line::of(*area, upright)))
            .collect();
        lines.sort_by(|a, b| a.1.near.total_cmp(&b.1.near));
        for (at, (i, a)) in lines.iter().enumerate() {
            for (j, b) in &lines[at + 1..] {
                if b.near > a.far + APART + ROW {
                    break;
                }
                let gap = b.near - a.far;
                let (from, to) = (a.from.max(b.from), a.to.min(b.to));
                if gap <= FIT || gap >= APART + ROW || to - from < BESIDE {
                    continue;
                }
                let parted = lines.iter().any(|(k, line)| {
                    k != i
                        && k != j
                        && line.near >= a.far - FIT
                        && line.far <= b.near + FIT
                        && line.to.min(to) - line.from.max(from) > BETWEEN
                });
                if parted {
                    continue;
                }
                let kind = match (a.runs_along(b), b.runs_along(a)) {
                    (true, true) => Kind::Shared,
                    (true, false) | (false, true) => {
                        let (line, edge) = if a.runs_along(b) { (a, b) } else { (b, a) };
                        if !upright && is_writing_line(edge, line, areas) {
                            Kind::WritingLine
                        } else if line.weight() >= edge.weight() - SAME_WEIGHT {
                            Kind::IntoLine
                        } else {
                            Kind::OnLighterLine
                        }
                    }
                    (false, false) => Kind::Partial,
                };
                let pair = Beside {
                    upright,
                    kind,
                    gap,
                    first: *i,
                    second: *j,
                };
                if gap < APART {
                    found.push(pair);
                } else if matches!(kind, Kind::IntoLine | Kind::OnLighterLine) {
                    further.push(pair);
                }
            }
        }
        let mut of_one_row: Vec<Beside> = Vec::new();
        while let Some(at) = further.iter().position(|pair| {
            let mut row = found.iter().chain(&of_one_row);
            row.any(|other| in_one_row(pair, other, areas))
        }) {
            of_one_row.push(further.remove(at));
        }
        // The last one first: it may be of the row only by way of the others.
        of_one_row.reverse();
        found.splice(0..0, of_one_row);
    }
    found
}

/// Whether two box edges beside the same line are edges of boxes of one row:
/// on the same side of it, of one weight and at nearly one height.
fn in_one_row(a: &Beside, b: &Beside, areas: &[[f64; 4]]) -> bool {
    // The line runs along the edge; the pair names the nearer one first.
    let parts = |pair: &Beside| {
        let first = Line::of(areas[pair.first], pair.upright);
        let second = Line::of(areas[pair.second], pair.upright);
        if first.runs_along(&second) {
            (pair.first, false, second)
        } else {
            (pair.second, true, first)
        }
    };
    let ((line_a, before_a, edge_a), (line_b, before_b, edge_b)) = (parts(a), parts(b));
    a.upright == b.upright
        && a.kind == b.kind
        && line_a == line_b
        && before_a == before_b
        && (edge_a.weight() - edge_b.weight()).abs() <= SAME_WEIGHT
        && (edge_a.near - edge_b.near).abs() <= ROW
}

fn ink_area(rule: &RuleData) -> Option<[f64; 4]> {
    match rule {
        RuleData::Rect(rect)
            if is_ink(&rect.fill) && is_line(rect) && rect.matrix == identity_matrix() =>
        {
            Some([rect.x, rect.y, rect.x + rect.w, rect.y + rect.h])
        }
        _ => None,
    }
}

fn set(rect: &mut RectRule, area: [f64; 4]) {
    (rect.x, rect.y, rect.w, rect.h) = (area[0], area[1], area[2] - area[0], area[3] - area[1]);
}

/// Brings the ends of the lines across `edge` that end on it from the side
/// away from its neighbour (`before`: the side with the smaller numbers) to
/// `at`, across `edge`'s way.
fn ends_to(lines: &mut [RuleData], edge: &Line, upright: bool, before: bool, at: f64) {
    for rule in lines.iter_mut() {
        let Some(area) = ink_area(rule) else {
            continue;
        };
        if way(&area) != Some(!upright) {
            continue;
        }
        let mut side = Line::of(area, !upright);
        // The side's way is across the edge: its extent along runs across
        // the edge, and its thickness lies along the edge.
        if side.far < edge.from - ENDS_ON || side.near > edge.to + ENDS_ON {
            continue;
        }
        let on = |end: f64| end >= edge.near - ENDS_ON && end <= edge.far + ENDS_ON;
        if before && on(side.to) && side.from < edge.near - ENDS_ON && at > side.to {
            side.to = at;
        } else if !before && on(side.from) && side.to > edge.far + ENDS_ON && at < side.from {
            side.from = at;
        } else {
            continue;
        }
        if let RuleData::Rect(rect) = rule {
            set(rect, side.area(!upright));
        }
    }
}

/// Brings the fills of the box on `edge`'s away side (`before`: the side
/// with the smaller numbers) that end at it to `at`, so a box whose edge
/// moved or was dropped stays filled to its edge as drawn. Only a fill that
/// lies within the edge's length follows: a fill wider than the box (a
/// section's grey) stays.
fn fills_to(areas: &mut [RuleData], edge: &Line, upright: bool, before: bool, at: f64) {
    for rule in areas.iter_mut() {
        let RuleData::Rect(rect) = rule else {
            continue;
        };
        if is_ink(&rect.fill) || rect.matrix != identity_matrix() {
            continue;
        }
        let mut fill = Line::of([rect.x, rect.y, rect.x + rect.w, rect.y + rect.h], upright);
        if fill.from < edge.from - ENDS_ON || fill.to > edge.to + ENDS_ON {
            continue;
        }
        let at_edge = |end: f64| end >= edge.near - ENDS_ON && end <= edge.far + ENDS_ON;
        if before && at_edge(fill.far) && fill.near < edge.near && at > fill.far {
            fill.far = at;
        } else if !before && at_edge(fill.near) && fill.far > edge.far && at < fill.near {
            fill.near = at;
        } else {
            continue;
        }
        set(rect, fill.area(upright));
    }
}

/// Brings every ink line end that touches nothing and stops less than
/// [`APART`] short of an ink line across it onto that line's middle: a comb's
/// marks reach the box line they rise from, a side reaches the edge it meets.
fn close_joints(lines: &mut [RuleData]) {
    let areas: Vec<Option<[f64; 4]>> = lines.iter().map(ink_area).collect();
    let mut moves: Vec<(usize, bool, f64)> = Vec::new();
    for (index, area) in areas.iter().enumerate() {
        let Some(area) = area else {
            continue;
        };
        let Some(upright) = way(area) else {
            continue;
        };
        let line = Line::of(*area, upright);
        for (end, ahead) in [(line.from, false), (line.to, true)] {
            let touches = areas.iter().enumerate().any(|(other, other_area)| {
                let Some(other_area) = other_area else {
                    return false;
                };
                let o = Line::of(*other_area, upright);
                other != index
                    && o.near < line.far - FIT
                    && o.far > line.near + FIT
                    && o.from <= end + FIT
                    && o.to >= end - FIT
            });
            if touches {
                continue;
            }
            let reach = areas
                .iter()
                .flatten()
                .filter(|other| way(other) == Some(!upright))
                .filter_map(|other| {
                    let across = Line::of(*other, !upright);
                    let covers = across.from <= line.near + FIT && across.to >= line.far - FIT;
                    let short = if ahead {
                        across.near - end
                    } else {
                        end - across.far
                    };
                    (covers && short > FIT && short < APART).then_some((short, across.middle()))
                })
                .min_by(|a, b| a.0.total_cmp(&b.0));
            if let Some((_, middle)) = reach {
                moves.push((index, ahead, middle));
            }
        }
    }
    for (index, ahead, middle) in moves {
        let Some(area) = lines.get(index).and_then(ink_area) else {
            continue;
        };
        let upright = way(&area) == Some(true);
        let mut line = Line::of(area, upright);
        if ahead {
            line.to = line.to.max(middle);
        } else {
            line.from = line.from.min(middle);
        }
        if let RuleData::Rect(rect) = &mut lines[index] {
            set(rect, line.area(upright));
        }
    }
}

/// Where a box's fill reaches further in `fills` than in `before`, up to the
/// line its edge prints as, nothing of the ground stays over it: the darker
/// strips thin enough to be line pieces, which paint after the fills, end at
/// the box.
pub(super) fn ground_ends_at_boxes(
    lines: &mut Vec<RuleData>,
    before: &[RuleData],
    fills: &[RuleData],
) {
    let light = |fill: &str| {
        let channels = super::rgb(fill).into_iter().flatten();
        channels.map(u32::from).sum::<u32>()
    };
    for (was, fill) in before.iter().zip(fills) {
        let (RuleData::Rect(was), RuleData::Rect(fill)) = (was, fill) else {
            continue;
        };
        for reach in super::subtract(fill, was) {
            let outside = |rule: RuleData| match rule {
                RuleData::Rect(strip)
                    if !is_ink(&strip.fill)
                        && light(&strip.fill) < light(&reach.fill)
                        && strip.matrix == reach.matrix =>
                {
                    let kept = super::subtract(&strip, &reach);
                    kept.into_iter().map(RuleData::Rect).collect()
                }
                rule => vec![rule],
            };
            *lines = lines.drain(..).flat_map(outside).collect();
        }
    }
}

/// The ink line pieces of a page with every edge drawn once and every joint
/// closed; `areas`, the page's fills, follow the box edges that move. Returns
/// each line merged, dropped or moved and the line it prints as.
pub(super) fn edges_once(lines: &mut Vec<RuleData>, areas: &mut [RuleData]) -> Vec<Moved> {
    let mut moves = pairs_once(lines, areas);
    even_lines(lines, &mut moves);
    bridge_heavy_gaps(lines, &mut moves);
    close_joints(lines);
    fills_follow(areas, &moves);
    fills_follow(lines, &moves);
    moves
}

/// Each ink line piece of `stored`, recorded as printing as the line of
/// `drawn` of the same way that overlaps it most across its thickness and
/// runs its whole length: itself, the line it joined, or the line it was left
/// out for, thinned to or moved onto.
pub(super) fn left_out(stored: &[RuleData], drawn: &[RuleData]) -> Vec<Moved> {
    let drawn: Vec<[f64; 4]> = drawn.iter().filter_map(ink_area).collect();
    let mut moves = Vec::new();
    for piece in stored.iter().filter_map(ink_area) {
        let Some(upright) = way(&piece) else {
            continue;
        };
        let line = Line::of(piece, upright);
        let mut best: Option<(f64, Line)> = None;
        for kept in drawn
            .iter()
            .filter(|area| way(area) == Some(upright))
            .map(|area| Line::of(*area, upright))
            .filter(|kept| kept.from <= line.from + SAME_END && kept.to >= line.to - SAME_END)
        {
            let overlap = kept.far.min(line.far) - kept.near.max(line.near);
            if overlap > FIT && best.is_none_or(|(most, _)| overlap > most) {
                best = Some((overlap, kept));
            }
        }
        if let Some((_, kept)) = best {
            moves.push(Moved {
                from: piece,
                into: kept.area(upright),
            });
        }
    }
    moves
}

/// A fill that ended on or inside an edge the step dropped or merged into a
/// heavier line reaches that line's middle: no bare paper opens between a
/// fill and the line its edge now prints as. Only a fill within the edge's
/// length (with the stored pieces joined to it) follows, and only toward the
/// line.
pub(super) fn fills_follow(areas: &mut [RuleData], moves: &[Moved]) {
    for moved in moves {
        let Some(upright) = way(&moved.from) else {
            continue;
        };
        if way(&moved.into) != Some(upright) {
            continue;
        }
        let (edge, line) = (Line::of(moved.from, upright), Line::of(moved.into, upright));
        // An edge still drawn across its whole thickness leaves no paper bare.
        if line.near <= edge.near + FIT && line.far >= edge.far - FIT {
            continue;
        }
        let at = line.middle();
        // The stretch of the line the stored pieces printing as it covered
        // end to end, this edge among them.
        let (from, to) = joined_span(moves, moved, upright);
        for rule in areas.iter_mut() {
            let RuleData::Rect(rect) = rule else {
                continue;
            };
            if is_ink(&rect.fill) || rect.matrix != identity_matrix() {
                continue;
            }
            let mut fill = Line::of([rect.x, rect.y, rect.x + rect.w, rect.y + rect.h], upright);
            if fill.from < from - ENDS_ON || fill.to > to + ENDS_ON {
                continue;
            }
            let on_edge = |end: f64| end >= edge.near - ENDS_ON && end <= edge.far + ENDS_ON;
            if on_edge(fill.near) && fill.far > edge.far && at < fill.near {
                fill.near = at;
            } else if on_edge(fill.far) && fill.near < edge.near && at > fill.far {
                fill.far = at;
            } else {
                continue;
            }
            set(rect, fill.area(upright));
        }
    }
}

/// The stretch along `moved`'s line that the stored pieces printing as the
/// same line cover end to end (gaps under [`SAME_END`]), `moved`'s own piece
/// among them.
fn joined_span(moves: &[Moved], moved: &Moved, upright: bool) -> (f64, f64) {
    let mut spans: Vec<(f64, f64)> = moves
        .iter()
        .filter(|other| other.into == moved.into && way(&other.from) == Some(upright))
        .map(|other| {
            let piece = Line::of(other.from, upright);
            (piece.from, piece.to)
        })
        .collect();
    spans.sort_by(|a, b| a.0.total_cmp(&b.0));
    let own = Line::of(moved.from, upright);
    let (mut from, mut to) = (own.from, own.to);
    // Grow the piece's own stretch through the pieces that meet it.
    loop {
        let before = (from, to);
        for &(a, b) in &spans {
            if a <= to + SAME_END && b >= from - SAME_END {
                (from, to) = (from.min(a), to.max(b));
            }
        }
        if (from, to) == before {
            return (from, to);
        }
    }
}

/// The shortest piece of a line that takes part in its weight along its
/// length: a comb's mark touching a column's end is not a piece of it.
const PIECE: f64 = 6.0;
/// Lines heavier than this are a form's heavy lines (frames, section rules).
const HEAVY: f64 = 0.8;

/// Ink line pieces of one line end to end (collinear, touching, their
/// thicknesses overlapping), as chains of indices into `lines`.
fn chains(lines: &[RuleData], upright: bool) -> Vec<Vec<usize>> {
    let pieces: Vec<(usize, Line)> = lines
        .iter()
        .enumerate()
        .filter_map(|(index, rule)| {
            let area = ink_area(rule)?;
            (way(&area) == Some(upright)).then(|| (index, Line::of(area, upright)))
        })
        .filter(|(_, line)| line.to - line.from >= PIECE)
        .collect();
    let joined = |a: &Line, b: &Line| {
        let overlap = a.far.min(b.far) - a.near.max(b.near);
        overlap >= a.weight().min(b.weight()) / 2.0
            && ((a.to - b.from).abs() <= SAME_WEIGHT || (b.to - a.from).abs() <= SAME_WEIGHT)
    };
    let mut chain_of: Vec<Option<usize>> = vec![None; pieces.len()];
    let mut out: Vec<Vec<usize>> = Vec::new();
    for start in 0..pieces.len() {
        if chain_of[start].is_some() {
            continue;
        }
        let id = out.len();
        let mut todo = vec![start];
        chain_of[start] = Some(id);
        let mut members = Vec::new();
        while let Some(at) = todo.pop() {
            members.push(at);
            for next in 0..pieces.len() {
                if chain_of[next].is_none() && joined(&pieces[at].1, &pieces[next].1) {
                    chain_of[next] = Some(id);
                    todo.push(next);
                }
            }
        }
        out.push(members.into_iter().map(|at| pieces[at].0).collect());
    }
    out.retain(|chain| chain.len() > 1);
    out
}

/// One line, one weight, where most of it is heavy: a line with a heavy
/// stretch (heavier than [`HEAVY`]) whose heavier stretches (a box's edge
/// on it) cover more than half its length is drawn at the heavier weight
/// along its whole length, an even line. Where they cover less, the line is
/// left as it is: a box on a lighter line.
fn even_lines(lines: &mut [RuleData], moves: &mut Vec<Moved>) {
    for upright in [false, true] {
        for chain in chains(lines, upright) {
            let parts: Vec<(usize, Line)> = chain
                .iter()
                .filter_map(|&index| Some((index, Line::of(ink_area(&lines[index])?, upright))))
                .collect();
            let (Some(heaviest), Some(lightest)) = (
                parts.iter().max_by(|a, b| {
                    a.1.weight()
                        .total_cmp(&b.1.weight())
                        .then((a.1.to - a.1.from).total_cmp(&(b.1.to - b.1.from)))
                }),
                parts.iter().min_by(|a, b| {
                    a.1.weight()
                        .total_cmp(&b.1.weight())
                        .then((b.1.to - b.1.from).total_cmp(&(a.1.to - a.1.from)))
                }),
            ) else {
                continue;
            };
            let (heavy, light) = (heaviest.1, lightest.1);
            // Light lines are at one weight along their length already (a
            // comb's marks and ends among them).
            if heavy.weight() - light.weight() <= SAME_WEIGHT || heavy.weight() <= HEAVY {
                continue;
            }
            let length: f64 = parts.iter().map(|(_, line)| line.to - line.from).sum();
            let heavy_length: f64 = parts
                .iter()
                .filter(|(_, line)| heavy.weight() - line.weight() <= SAME_WEIGHT)
                .map(|(_, line)| line.to - line.from)
                .sum();
            for (index, line) in &parts {
                // Mostly a box's edge: the lighter stretches take its weight.
                // Otherwise the line stays as it is (a box on a lighter line).
                if heavy_length <= length / 2.0 || heavy.weight() - line.weight() <= SAME_WEIGHT {
                    continue;
                }
                let next = Line {
                    near: heavy.near,
                    far: heavy.far,
                    ..*line
                };
                if (next.near - line.near).abs() <= FIT && (next.far - line.far).abs() <= FIT {
                    continue;
                }
                if let RuleData::Rect(rect) = &mut lines[*index] {
                    set(rect, next.area(upright));
                }
                record(moves, line.area(upright), next.area(upright));
            }
        }
    }
}

/// A heavy line is not cut where a line crossing it does not cover its
/// whole width: two pieces of a heavy line with a gap under a point between
/// them, filled by a crossing line, each reach through the gap.
fn bridge_heavy_gaps(lines: &mut [RuleData], moves: &mut Vec<Moved>) {
    let areas: Vec<Option<[f64; 4]>> = lines.iter().map(ink_area).collect();
    let mut reach: Vec<(usize, Line, Line)> = Vec::new();
    for upright in [false, true] {
        let heavy: Vec<(usize, Line)> = areas
            .iter()
            .enumerate()
            .filter_map(|(index, area)| {
                let area = (*area)?;
                (way(&area) == Some(upright)).then(|| (index, Line::of(area, upright)))
            })
            .filter(|(_, line)| line.weight() > HEAVY)
            .collect();
        for (a_index, a) in &heavy {
            for (b_index, b) in &heavy {
                let gap = b.from - a.to;
                let overlap = a.far.min(b.far) - a.near.max(b.near);
                if a_index == b_index
                    || gap <= FIT
                    || gap >= APART
                    || overlap < a.weight().min(b.weight()) / 2.0
                {
                    continue;
                }
                let (near, far) = (a.near.min(b.near), a.far.max(b.far));
                // Crossing lines over the gap, and whether one covers the
                // heavy line's whole width.
                let crossing: Vec<Line> = areas
                    .iter()
                    .flatten()
                    .filter(|area| way(area) == Some(!upright))
                    .map(|area| Line::of(*area, !upright))
                    .filter(|across| across.near <= a.to + FIT && across.far >= b.from - FIT)
                    .filter(|across| across.from < far && across.to > near)
                    .collect();
                if crossing.is_empty()
                    || crossing
                        .iter()
                        .any(|across| across.from <= near + FIT && across.to >= far - FIT)
                {
                    continue;
                }
                reach.push((*a_index, *a, Line { to: b.from, ..*a }));
                reach.push((*b_index, *b, Line { from: a.to, ..*b }));
            }
        }
        for (index, before, after) in reach.drain(..) {
            let Some(area) = lines.get(index).and_then(ink_area) else {
                continue;
            };
            let mut now = Line::of(area, upright);
            now.from = now.from.min(after.from);
            now.to = now.to.max(after.to);
            if let RuleData::Rect(rect) = &mut lines[index] {
                set(rect, now.area(upright));
            }
            record(moves, before.area(upright), now.area(upright));
        }
    }
}

/// The ink line pieces of a page with every pair of lines side by side
/// drawn as one.
fn pairs_once(lines: &mut Vec<RuleData>, fills: &mut [RuleData]) -> Vec<Moved> {
    let mut moves = Vec::new();
    // Each round settles one pair; a pair settled leaves no pair behind it,
    // so the rounds end with the pairs.
    for _ in 0..lines.len() {
        let areas: Vec<[f64; 4]> = lines
            .iter()
            .map(|rule| ink_area(rule).unwrap_or([0.0; 4]))
            .collect();
        let Some(pair) = side_by_side(&areas)
            .into_iter()
            .find(|pair| !matches!(pair.kind, Kind::Partial | Kind::WritingLine))
        else {
            return moves;
        };
        let upright = pair.upright;
        let (a, b) = (
            Line::of(areas[pair.first], upright),
            Line::of(areas[pair.second], upright),
        );
        let mut gone = None;
        match pair.kind {
            Kind::Shared => {
                let weight = a.weight().max(b.weight());
                let middle = (a.far + b.near) / 2.0;
                let one = Line {
                    from: a.from.min(b.from),
                    to: a.to.max(b.to),
                    near: middle - weight / 2.0,
                    far: middle + weight / 2.0,
                };
                ends_to(lines, &a, upright, true, middle);
                ends_to(lines, &b, upright, false, middle);
                fills_to(fills, &a, upright, true, middle);
                fills_to(fills, &b, upright, false, middle);
                if let RuleData::Rect(rect) = &mut lines[pair.first] {
                    set(rect, one.area(upright));
                }
                record(&mut moves, a.area(upright), one.area(upright));
                record(&mut moves, b.area(upright), one.area(upright));
                gone = Some(pair.second);
            }
            Kind::IntoLine => {
                let (line, edge, edge_index, before) = if a.runs_along(&b) {
                    (a, b, pair.second, false)
                } else {
                    (b, a, pair.first, true)
                };
                ends_to(lines, &edge, upright, before, line.middle());
                fills_to(fills, &edge, upright, before, line.middle());
                record(&mut moves, edge.area(upright), line.area(upright));
                gone = Some(edge_index);
            }
            Kind::OnLighterLine => {
                let (line, line_index, edge, edge_index, before) = if a.runs_along(&b) {
                    (a, pair.first, b, pair.second, false)
                } else {
                    (b, pair.second, a, pair.first, true)
                };
                let middle = line.middle();
                ends_to(lines, &edge, upright, before, middle);
                fills_to(fills, &edge, upright, before, middle);
                let on = Line {
                    near: middle - edge.weight() / 2.0,
                    far: middle + edge.weight() / 2.0,
                    ..edge
                };
                if let RuleData::Rect(rect) = &mut lines[edge_index] {
                    set(rect, on.area(upright));
                }
                record(&mut moves, edge.area(upright), on.area(upright));
                // The stretch of the line the box sits on.
                let under = Line {
                    from: edge.from.max(line.from),
                    to: edge.to.min(line.to),
                    ..line
                };
                record(&mut moves, under.area(upright), on.area(upright));
                // The line before and after the box.
                let (head, tail) = (
                    Line {
                        to: edge.from,
                        ..line
                    },
                    Line {
                        from: edge.to,
                        ..line
                    },
                );
                let RuleData::Rect(rect) = &lines[line_index] else {
                    return moves;
                };
                let mut tail_rule = rect.clone();
                let keep_head = head.to - head.from > FIT;
                let keep_tail = tail.to - tail.from > FIT;
                if keep_tail {
                    set(&mut tail_rule, tail.area(upright));
                }
                if keep_head {
                    if let RuleData::Rect(rect) = &mut lines[line_index] {
                        set(rect, head.area(upright));
                    }
                } else {
                    gone = Some(line_index);
                }
                if keep_tail {
                    lines.push(RuleData::Rect(tail_rule));
                }
            }
            Kind::Partial | Kind::WritingLine => return moves,
        }
        if let Some(index) = gone {
            lines.remove(index);
        }
    }
    moves
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(x: f64, y: f64, w: f64, h: f64) -> RuleData {
        RuleData::Rect(RectRule {
            x,
            y,
            w,
            h,
            fill: "#000000".to_owned(),
            stroke: String::new(),
            stroke_width: 0.0,
            matrix: identity_matrix(),
        })
    }

    /// Left, top, right and bottom of every ink line, in hundredths, sorted.
    fn drawn(mut lines: Vec<RuleData>) -> Vec<[i64; 4]> {
        edges_once(&mut lines, &mut []);
        let mut found: Vec<[i64; 4]> = lines
            .iter()
            .filter_map(ink_area)
            .map(|area| area.map(|v| (v * 100.0).round() as i64))
            .collect();
        found.sort_unstable();
        found
    }

    /// A box from (x, y), w wide and h high, its four sides `t` heavy.
    fn boxed(x: f64, y: f64, w: f64, h: f64, t: f64) -> Vec<RuleData> {
        vec![
            line(x, y, w, t),
            line(x, y + h - t, w, t),
            line(x, y, t, h),
            line(x + w - t, y, t, h),
        ]
    }

    #[test]
    fn two_stacked_boxes_a_hair_apart_share_one_edge_at_the_middle_of_the_gap() {
        // Boxes 0..10 and 10.5..20.5 high, 0.5 weight: edges 9.5..10 and
        // 10.5..11, 0.5 apart.
        let mut lines = boxed(0.0, 0.0, 20.0, 10.0, 0.5);
        lines.extend(boxed(0.0, 10.5, 20.0, 10.0, 0.5));
        assert_eq!(
            drawn(lines),
            vec![
                [0, 0, 50, 1025],
                [0, 0, 2000, 50],
                [0, 1000, 2000, 1050],
                [0, 1025, 50, 2050],
                [0, 2000, 2000, 2050],
                [1950, 0, 2000, 1025],
                [1950, 1025, 2000, 2050],
            ],
            "one edge 10..10.5, both boxes' sides reach its middle"
        );
    }

    #[test]
    fn a_box_edge_beside_a_heavier_rule_is_that_rule_and_the_box_stays_closed() {
        // A rule 2 heavy at 0..2 over a page, a box below it whose top edge
        // (0.5 heavy) lies 0.4 under the rule, a mark rising from its bottom.
        let mut lines = vec![line(-50.0, 0.0, 200.0, 2.0)];
        lines.extend(boxed(10.0, 2.4, 20.0, 10.0, 0.5));
        lines.push(line(19.9, 9.0, 0.2, 2.9));
        assert_eq!(
            drawn(lines),
            vec![
                [-5000, 0, 15000, 200],
                [1000, 100, 1050, 1240],
                [1000, 1190, 3000, 1240],
                [1990, 900, 2010, 1190],
                [2950, 100, 3000, 1240],
            ],
            "the box top is the rule; its sides reach the rule's middle; the mark is untouched"
        );
    }

    #[test]
    fn a_box_edge_beside_an_equal_row_line_is_that_line() {
        let mut lines = vec![line(-50.0, 20.0, 200.0, 0.5)];
        lines.extend(boxed(10.0, 10.0, 20.0, 9.8, 0.5));
        let out = drawn(lines);
        assert!(
            !out.contains(&[1000, 1930, 3000, 1980]),
            "the box bottom is not drawn: {out:?}"
        );
        assert!(out.contains(&[-5000, 2000, 15000, 2050]), "{out:?}");
        assert!(
            out.contains(&[1000, 1000, 1050, 2025]),
            "the left side reaches the line: {out:?}"
        );
    }

    #[test]
    fn a_line_to_write_on_over_a_row_line_stays() {
        // 2200-A page 3: the line after "XA", 0.8 over the line of its row.
        let row_line = line(15.6, 328.73, 580.44, 0.48);
        let writing_line = line(39.42, 327.53, 18.15, 0.41);
        assert_eq!(
            drawn(vec![row_line.clone(), writing_line.clone()]),
            vec![[1560, 32873, 59604, 32921], [3942, 32753, 5757, 32794]],
            "both are drawn"
        );
        // With a side on it, it is the foot of a box.
        let side = line(39.42, 320.0, 0.41, 7.94);
        let boxed = drawn(vec![row_line.clone(), writing_line, side]);
        assert_eq!(boxed.len(), 2, "{boxed:?}");
        // Under a line, it is the top of what lies under it.
        let under = drawn(vec![row_line, line(39.42, 329.6, 18.15, 0.41)]);
        assert_eq!(under.len(), 1, "{under:?}");
    }

    #[test]
    fn two_underlines_over_a_lighter_row_line_both_stay() {
        // 1702-MX page 2, Item 13: "If Itemized" and "If OSD".
        let mut lines = vec![
            line(17.28, 561.43, 577.68, 0.48),
            line(32.76, 560.59, 28.44, 0.6),
            line(121.94, 560.59, 18.48, 0.6),
        ];
        for _ in 0..lines.len() {
            lines.rotate_left(1);
            assert_eq!(
                drawn(lines.clone()),
                vec![
                    [1728, 56143, 59496, 56191],
                    [3276, 56059, 6120, 56119],
                    [12194, 56059, 14042, 56119]
                ]
            );
        }
    }

    #[test]
    fn the_boxes_of_one_row_are_alike() {
        // 1701-MS Item 18: the taxpayer's box 0.95 under the row line, the
        // spouse's 1.05.
        let row_line = || line(14.1, 387.75, 583.8, 0.5);
        let mut lines = vec![row_line()];
        lines.extend(boxed(214.4, 389.2, 41.55, 13.0, 0.5));
        lines.extend(boxed(408.85, 389.3, 41.55, 13.0, 0.5));
        let out = drawn(lines);
        for (left, foot) in [(21440, 40220), (40885, 40230)] {
            assert!(
                out.contains(&[left, 38800, left + 50, foot]),
                "a side reaches the row line: {out:?}"
            );
        }
        assert_eq!(out.len(), 7, "no box has a top of its own: {out:?}");
        // Alone in its row, the box a little further off keeps its top.
        let mut lines = vec![row_line()];
        lines.extend(boxed(408.85, 389.3, 41.55, 13.0, 0.5));
        assert_eq!(drawn(lines).len(), 5);
    }

    #[test]
    fn a_row_of_boxes_is_decided_as_one_in_any_order() {
        // 1701-MS Item 5: the heavier tops 0.92, 1.17 and 1.82 under the line
        // of the row; and three boxes, the third in reach of the second only.
        for tops in [[109.32, 109.57, 110.22], [108.9, 110.1, 110.8]] {
            for order in [
                [0, 1, 2],
                [0, 2, 1],
                [1, 0, 2],
                [1, 2, 0],
                [2, 0, 1],
                [2, 1, 0],
            ] {
                let mut lines = vec![line(14.1, 107.9, 583.8, 0.5)];
                for index in order {
                    let left = 269.0 + 60.0 * index as f64;
                    lines.extend(boxed(left, tops[index], 11.4, 10.5, 1.0));
                }
                let out = drawn(lines);
                for left in [26900, 32900, 38900] {
                    assert!(
                        out.contains(&[left, 10765, left + 1140, 10865]),
                        "{order:?}: a top on the row line: {out:?}"
                    );
                }
                assert_eq!(out.len(), 4 + 3 * 4, "{order:?}: {out:?}");
            }
        }
    }

    #[test]
    fn the_ground_ends_at_a_box_whose_white_reaches_its_line() {
        // 1701 Item 17: a strip of the ground 1.08 high, thin enough to be a
        // line piece, between the row line and the box.
        let fill = |x: f64, y: f64, w: f64, h: f64, colour: &str| {
            let mut rule = line(x, y, w, h);
            if let RuleData::Rect(rect) = &mut rule {
                rect.fill = colour.to_owned();
            }
            rule
        };
        let mut lines = vec![
            fill(15.6, 351.89, 345.19, 1.08, "#d9d9d9"),
            line(14.16, 351.41, 585.6, 0.48),
        ];
        let before = vec![fill(195.12, 353.04, 12.72, 11.28, "#ffffff")];
        let after = vec![fill(195.12, 351.65, 12.72, 12.67, "#ffffff")];
        ground_ends_at_boxes(&mut lines, &before, &after);
        let strips: Vec<[i64; 4]> = lines
            .iter()
            .filter_map(|rule| match rule {
                RuleData::Rect(rect) if !is_ink(&rect.fill) => {
                    let area = [rect.x, rect.y, rect.x + rect.w, rect.y + rect.h];
                    Some(area.map(|v| (v * 100.0).round() as i64))
                }
                _ => None,
            })
            .collect();
        assert_eq!(
            strips,
            [[1560, 35189, 19512, 35297], [20784, 35189, 36079, 35297]]
        );
        assert_eq!(lines.len(), 3, "the row line stays whole");
    }

    #[test]
    fn a_box_beside_a_lighter_line_sits_on_it_and_the_line_stays_straight() {
        // A row line 0.48 heavy at 20..20.48; a box above it whose bottom
        // edge (0.72 heavy) lies 0.6 above the line.
        let mut lines = vec![line(-50.0, 20.0, 200.0, 0.48)];
        lines.extend(boxed(10.0, 10.0, 20.0, 9.4, 0.72));
        assert_eq!(
            drawn(lines),
            vec![
                [-5000, 2000, 1000, 2048],
                [1000, 1000, 1072, 2024],
                [1000, 1000, 3000, 1072],
                [1000, 1988, 3000, 2060],
                [2928, 1000, 3000, 2024],
                [3000, 2000, 15000, 2048],
            ],
            "the box bottom is on the line's middle at the box's weight; the line is drawn before and after it"
        );
    }

    #[test]
    fn a_mark_that_stops_a_hair_short_of_its_box_line_reaches_it() {
        let lines = vec![line(0.0, 10.0, 50.0, 0.75), line(10.0, 4.0, 0.72, 5.62)];
        assert_eq!(
            drawn(lines),
            vec![[0, 1000, 5000, 1075], [1000, 400, 1072, 1038]],
            "the mark reaches the middle of the box line; its top stays"
        );
    }

    #[test]
    fn a_designed_double_rule_more_than_a_point_apart_stays_two_lines() {
        let lines = vec![line(0.0, 0.0, 500.0, 1.44), line(0.0, 2.64, 500.0, 1.44)];
        assert_eq!(drawn(lines), vec![[0, 0, 50000, 144], [0, 264, 50000, 408]]);
    }

    #[test]
    fn lines_with_a_line_between_them_or_side_by_side_over_part_only_stay() {
        let between = vec![
            line(0.0, 0.0, 50.0, 0.5),
            line(20.0, 0.7, 1.5, 0.2),
            line(0.0, 1.1, 50.0, 0.5),
        ];
        assert_eq!(drawn(between).len(), 3, "a short line between parts them");
        let offset = vec![line(0.0, 0.0, 50.0, 0.5), line(30.0, 0.9, 50.0, 0.5)];
        assert_eq!(
            drawn(offset),
            vec![[0, 0, 5000, 50], [3000, 90, 8000, 140]],
            "lines side by side over part of their lengths stay"
        );
    }

    #[test]
    fn a_box_fill_reaches_its_edge_where_the_edge_moved_and_a_section_fill_stays() {
        // A rule 2 heavy at 0..2, a box below it 0.4 under the rule, its white
        // fill from its top edge's far side, and a grey section fill wider
        // than the box from the same height.
        let fill = |x: f64, y: f64, w: f64, h: f64, colour: &str| {
            RuleData::Rect(RectRule {
                fill: colour.to_owned(),
                ..match line(x, y, w, h) {
                    RuleData::Rect(rect) => rect,
                    _ => unreachable!(),
                }
            })
        };
        let mut lines = vec![line(-50.0, 0.0, 200.0, 2.0)];
        lines.extend(boxed(10.0, 2.4, 20.0, 10.0, 0.5));
        let mut areas = vec![
            fill(-50.0, 2.4, 200.0, 20.0, "#d9d9d9"),
            fill(10.0, 2.4, 20.0, 10.0, "#ffffff"),
        ];
        edges_once(&mut lines, &mut areas);
        let tops: Vec<i64> = areas
            .iter()
            .map(|rule| match rule {
                RuleData::Rect(rect) => (rect.y * 100.0).round() as i64,
                _ => unreachable!(),
            })
            .collect();
        assert_eq!(
            tops,
            vec![240, 100],
            "the box's fill reaches the rule's middle; the section's stays"
        );
    }

    #[test]
    fn a_line_mostly_a_box_edge_is_one_heavy_line_and_a_line_mostly_light_keeps_its_weight() {
        // 1800 page 2: a 0.96 line over a 12.6 cell, then a 1.44 box top over
        // 365.7, both from the top edge 431.09.
        assert_eq!(
            drawn(vec![
                line(22.32, 431.09, 12.6, 0.96),
                line(34.92, 431.09, 365.71, 1.44),
            ]),
            vec![[2232, 43109, 3492, 43253], [3492, 43109, 40063, 43253]],
            "the whole line at 1.44"
        );
        // 1701MS page 1: an upright 1.0 over 177, then a box's side 1.5 over
        // 16.1: under half the line.
        assert_eq!(
            drawn(vec![
                line(325.95, 428.95, 1.0, 177.0),
                line(325.65, 605.95, 1.5, 16.1),
            ]),
            vec![[32565, 60595, 32715, 62205], [32595, 42895, 32695, 60595]],
            "the line keeps 1.0 and the box's side 1.5 stays where it is"
        );
    }

    #[test]
    fn a_heavy_line_is_not_cut_where_a_crossing_line_misses_part_of_its_width() {
        // 0619E page 1: the frame 1.44 above ends at 118.82, the frame below
        // (0.12 further in) starts at 119.78, and the 0.96 rule across starts
        // at 16.92, inside the frame above.
        let found = drawn(vec![
            line(16.8, 56.4, 1.44, 62.42),
            line(16.92, 119.78, 1.44, 31.08),
            line(16.92, 118.82, 577.44, 0.96),
        ]);
        assert!(
            found.contains(&[1680, 5640, 1824, 11978]),
            "the frame above reaches through the gap: {found:?}"
        );
        assert!(
            found.contains(&[1692, 11882, 1836, 15086]),
            "the frame below reaches through the gap: {found:?}"
        );
        // A crossing line over the whole width: the frame stays as stored.
        let whole = drawn(vec![
            line(16.8, 56.4, 1.44, 62.42),
            line(16.8, 119.78, 1.44, 31.08),
            line(16.8, 118.82, 577.44, 0.96),
        ]);
        assert!(whole.contains(&[1680, 5640, 1824, 11882]), "{whole:?}");
    }

    #[test]
    fn a_fill_that_ended_inside_a_dropped_edge_reaches_the_line_it_was_dropped_into() {
        // 1701MS page 1: a 0.5 side 280.30..280.80 dropped into the 1.0 side
        // 279.50..280.50; the grey to its right starts at 280.80.
        let moves = [Moved {
            from: [280.3, 109.54, 280.8, 120.09],
            into: [279.5, 109.32, 280.5, 120.36],
        }];
        let mut fills = vec![
            RuleData::Rect(RectRule {
                x: 280.8,
                y: 116.4,
                w: 2.55,
                h: 1.5,
                fill: "#d9d9d9".into(),
                stroke: String::new(),
                stroke_width: 0.0,
                matrix: identity_matrix(),
            }),
            // Inside the box: ends short of the line's middle already past it.
            RuleData::Rect(RectRule {
                x: 269.75,
                y: 110.0,
                w: 10.8,
                h: 9.0,
                fill: "#ffffff".into(),
                stroke: String::new(),
                stroke_width: 0.0,
                matrix: identity_matrix(),
            }),
        ];
        fills_follow(&mut fills, &moves);
        let RuleData::Rect(grey) = &fills[0] else {
            unreachable!()
        };
        assert_eq!(
            (grey.x, grey.x + grey.w),
            (280.0, 283.35),
            "the grey reaches the line's middle"
        );
        let RuleData::Rect(white) = &fills[1] else {
            unreachable!()
        };
        assert_eq!(
            (white.x, white.x + white.w),
            (269.75, 280.55),
            "a fill already past the middle stays"
        );
    }
}
