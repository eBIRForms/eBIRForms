//! One weight for each part of a form's comb boxes, and one weight along a
//! line.
//!
//! A comb box is drawn from uprights at its slot boundaries: a full-height
//! line at each end, a short mark between two slots, a heavier mark at every
//! third slot of an amount. The sheets store these in two weights with no
//! plan: a box whose marks are heavier than those of the boxes beside it, an
//! end that is light above a mark and heavy along it, a mark shorter than its
//! neighbours. Before the line pieces of a form's pages paint:
//!
//! - the ordinary marks of every comb box of the form take one weight, the
//!   one most of the form's mark length is drawn in (the heavier on a tie),
//!   and the marks of one comb have one top and one bottom;
//! - a comb's own full-height ends take the weight most of the form's own
//!   ends are drawn in, and an end or division drawn in two weights along its
//!   height is one line of that weight, with no gap where the two met;
//! - any other light line drawn in stretches of unequal weight, end to end
//!   with no line crossing where they meet, takes the weight and the place of
//!   its heaviest stretch along its whole length;
//! - a light ink line stored in stretches with lighter lines lying over the
//!   whole gap between them (a white rule across grey cells) is one line
//!   through it: a lighter line crossing an ink line never cuts it.
//!
//! The marks at every third slot, a full-height division inside a comb, and
//! an upright at a comb's end heavier than twice the form's light marks (a
//! table's divider, the box round a total) are the form's own design and
//! stay. A piece keeps its middle: no mark moves sideways.

use std::collections::BTreeMap;

use super::line_joins::SAME_EDGE_PT;
use super::{LINE_MAX_PT, is_ink, is_line, same_colour};
use crate::model::{FilledCell, RectRule, RuleData, identity_matrix};

/// How far from a slot boundary the middle of an upright drawn for it lies,
/// in points on paper (as every `_PT` length below).
const BESIDE_PT: f64 = 0.9;
/// How much of an upright lies inside a comb's row for it to belong to it.
const IN_ROW_PT: f64 = 1.0;
/// An upright that runs further than this past the row is a longer line.
const PAST_ROW_PT: f64 = 2.0;
/// The share of the row's height an end or a division stands over.
const FULL_HEIGHT: f64 = 0.85;
/// The lightest mark that is the heavier mark at every third slot.
const THIRD_SLOT_MARK_PT: f64 = 0.8;
/// The sheets hold line weights in steps of this; weights nearer than half
/// a step are one weight.
const WEIGHT_STEP_PT: f64 = 0.105;
/// Tops (or bottoms) nearer than this are one top.
const SAME_EXTENT_PT: f64 = 0.15;
/// The share of a form's mark length a weight holds to be one of the form's
/// mark weights.
const LIGHT_SHARE: f64 = 0.1;
/// The widest gap between two stretches of one line.
const NICK_PT: f64 = 0.6;
/// The widest gap between two stretches of an ink line that lighter lines
/// lying over the whole gap make one line.
const BRIDGE_PT: f64 = 2.0;
/// How far past a crossing line's thickness two stretches still meet on it.
const ON_CROSSING_PT: f64 = 0.12;
/// How far past a crossing line's end a line still crosses it.
const CROSSING_REACH_PT: f64 = 0.3;
/// How far two stretches of one line may lie over each other at their ends.
const END_OVERLAP_PT: f64 = 0.05;

/// One form page: its line pieces as they paint, its cells, and how many
/// points on paper one unit of its frame is.
pub(super) struct Page<'a> {
    pub lines: &'a mut Vec<RuleData>,
    pub cells: &'a [FilledCell],
    pub scale: f64,
}

/// An ink line piece by its length (`from`..`to`) and its thickness
/// (`near`..`far`), whichever way it runs, with its place among the page's
/// line pieces.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Stroke {
    line: usize,
    from: f64,
    to: f64,
    near: f64,
    far: f64,
}

impl Stroke {
    fn of(line: usize, rect: &RectRule, upright: bool) -> Self {
        let (x, y) = ((rect.x, rect.x + rect.w), (rect.y, rect.y + rect.h));
        let ((from, to), (near, far)) = if upright { (y, x) } else { (x, y) };
        Self {
            line,
            from,
            to,
            near,
            far,
        }
    }

    fn weight(&self) -> f64 {
        self.far - self.near
    }

    fn length(&self) -> f64 {
        self.to - self.from
    }

    fn middle(&self) -> f64 {
        (self.near + self.far) / 2.0
    }

    /// The same stretch at `weight`, about its middle.
    fn at_weight(self, weight: f64) -> Self {
        let middle = self.middle();
        Self {
            near: middle - weight / 2.0,
            far: middle + weight / 2.0,
            ..self
        }
    }
}

fn ink_line(rule: &RuleData) -> Option<&RectRule> {
    match rule {
        RuleData::Rect(rect)
            if is_ink(&rect.fill) && is_line(rect) && rect.matrix == identity_matrix() =>
        {
            Some(rect)
        }
        _ => None,
    }
}

/// The ink line pieces that run one way, by where they lie across it.
fn strokes(lines: &[RuleData], upright: bool) -> Vec<Stroke> {
    let mut strokes: Vec<Stroke> = lines
        .iter()
        .enumerate()
        .filter_map(|(line, rule)| {
            let rect = ink_line(rule)?;
            ((rect.w < rect.h) == upright).then(|| Stroke::of(line, rect, upright))
        })
        .collect();
    strokes.sort_by(|a, b| a.middle().total_cmp(&b.middle()));
    strokes
}

fn put(lines: &mut [RuleData], stroke: &Stroke, upright: bool) {
    if let Some(RuleData::Rect(rect)) = lines.get_mut(stroke.line) {
        let (along, across) = (
            (stroke.from, stroke.to - stroke.from),
            (stroke.near, stroke.far - stroke.near),
        );
        ((rect.x, rect.w), (rect.y, rect.h)) = if upright {
            (across, along)
        } else {
            (along, across)
        };
    }
}

fn remove(lines: &mut Vec<RuleData>, mut gone: Vec<usize>) {
    gone.sort_unstable();
    gone.dedup();
    let mut index = 0;
    lines.retain(|_| {
        let keep = gone.binary_search(&index).is_err();
        index += 1;
        keep
    });
}

/// The weight class of a line `weight_pt` heavy.
fn weight_class(weight_pt: f64) -> i64 {
    (weight_pt / WEIGHT_STEP_PT).round() as i64
}

/// A comb by its slot boundaries, left to right, and its row.
struct Comb {
    bounds: Vec<f64>,
    row: (f64, f64),
}

fn combs(cells: &[FilledCell]) -> Vec<Comb> {
    cells
        .iter()
        .filter_map(|cell| {
            let mut slots: Vec<_> = cell.cell.comb_slots.iter().collect();
            slots.sort_by(|a, b| a.x.total_cmp(&b.x));
            let last = slots.last()?;
            let mut bounds: Vec<f64> = slots.iter().map(|slot| slot.x).collect();
            bounds.push(last.x + last.w);
            let top = slots
                .iter()
                .map(|slot| slot.y)
                .fold(f64::INFINITY, f64::min);
            let bottom = slots
                .iter()
                .map(|slot| slot.y + slot.h)
                .fold(f64::NEG_INFINITY, f64::max);
            Some(Comb {
                bounds,
                row: (top, bottom),
            })
        })
        .collect()
}

/// What a comb draws at one of its slot boundaries.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Part {
    /// A short mark between two slots.
    Mark,
    /// A full-height line of one weight at the comb's end.
    End,
    /// A full-height upright of two weights along its height.
    TwoWeights,
}

/// The uprights at one slot boundary (places among the page's upright
/// strokes), as the part of the comb they draw.
struct Boundary {
    part: Part,
    comb: usize,
    strokes: Vec<usize>,
}

/// The parts of every comb that are the comb's own: every upright belongs
/// to one boundary, and a boundary whose upright runs on past the row is a
/// longer line, not a part of the comb.
fn boundaries(strokes: &[Stroke], combs: &[Comb], scale: f64) -> Vec<Boundary> {
    let pt = |points: f64| points / scale;
    let third_slot = weight_class(THIRD_SLOT_MARK_PT);
    let mut taken = vec![false; strokes.len()];
    let mut found = Vec::new();
    for (comb, Comb { bounds, row }) in combs.iter().enumerate() {
        let (top, bottom) = *row;
        for (at, bound) in bounds.iter().enumerate() {
            let first = strokes.partition_point(|stroke| stroke.middle() < bound - pt(BESIDE_PT));
            let here: Vec<usize> = (first..strokes.len())
                .take_while(|&i| strokes[i].middle() <= bound + pt(BESIDE_PT))
                .filter(|&i| strokes[i].to.min(bottom) - strokes[i].from.max(top) > pt(IN_ROW_PT))
                .collect();
            if here.is_empty() || here.iter().any(|&i| taken[i]) {
                continue;
            }
            for &i in &here {
                taken[i] = true;
            }
            let runs_on = here.iter().any(|&i| {
                strokes[i].from < top - pt(PAST_ROW_PT) || strokes[i].to > bottom + pt(PAST_ROW_PT)
            });
            if runs_on {
                continue;
            }
            let mut classes: Vec<i64> = here
                .iter()
                .map(|&i| weight_class(strokes[i].weight() * scale))
                .collect();
            classes.sort_unstable();
            classes.dedup();
            let Some(&heaviest) = classes.last() else {
                continue;
            };
            let cover: f64 = here
                .iter()
                .map(|&i| {
                    strokes[i].to.min(bottom + pt(IN_ROW_PT))
                        - strokes[i].from.max(top - pt(IN_ROW_PT))
                })
                .sum();
            let full = cover >= FULL_HEIGHT * (bottom - top);
            let end = at == 0 || at + 1 == bounds.len();
            let part = match (end, classes.len() == 1, full) {
                (true, true, true) => Part::End,
                (_, false, true) => Part::TwoWeights,
                (false, _, false) if heaviest < third_slot => Part::Mark,
                _ => continue,
            };
            found.push(Boundary {
                part,
                comb,
                strokes: here,
            });
        }
    }
    found
}

/// Line length by weight.
#[derive(Default)]
struct Lengths {
    by_class: BTreeMap<i64, f64>,
    by_weight: BTreeMap<(i64, u64), f64>,
}

impl Lengths {
    fn add(&mut self, weight_pt: f64, length_pt: f64) {
        let class = weight_class(weight_pt);
        *self.by_class.entry(class).or_default() += length_pt;
        *self
            .by_weight
            .entry((class, weight_pt.to_bits()))
            .or_default() += length_pt;
    }

    /// The weight class most of the length is drawn in (to a tenth of a
    /// point): the heavier on a tie.
    fn most(&self) -> Option<i64> {
        let tenths = |length: &f64| (length * 10.0).round();
        self.by_class
            .iter()
            .max_by(|a, b| tenths(a.1).total_cmp(&tenths(b.1)).then(a.0.cmp(b.0)))
            .map(|(class, _)| *class)
    }

    /// The lightest class that holds `share` of the length.
    fn lightest_with(&self, share: f64) -> Option<i64> {
        let all: f64 = self.by_class.values().sum();
        self.by_class
            .iter()
            .find(|(_, length)| **length >= share * all)
            .map(|(class, _)| *class)
    }

    /// The weight most of a class's length is drawn at.
    fn weight_of(&self, class: i64) -> Option<f64> {
        self.by_weight
            .iter()
            .filter(|((of, _), _)| *of == class)
            .max_by(|a, b| a.1.total_cmp(b.1).then(a.0.1.cmp(&b.0.1)))
            .map(|((_, bits), _)| f64::from_bits(*bits))
    }
}

/// The weights a form's comb boxes take, as class and points on paper, and
/// the heaviest class that is still a comb's own end.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct FormWeights {
    pub mark: Option<(i64, f64)>,
    pub end: Option<(i64, f64)>,
    pub heaviest_end: Option<i64>,
}

/// The strokes `of` one upright as one piece: the place and weight of its
/// longest stroke, from the first one's start to the last one's end. `None`
/// where they are not one line: apart sideways, or further apart along it
/// than a nick.
fn as_one(strokes: &[Stroke], of: &[usize], scale: f64) -> Option<Stroke> {
    let mut parts: Vec<Stroke> = of.iter().map(|&i| strokes[i]).collect();
    parts.sort_by(|a, b| a.from.total_cmp(&b.from));
    let longest = *parts
        .iter()
        .max_by(|a, b| a.length().total_cmp(&b.length()))?;
    let reach = parts.iter().map(Stroke::weight).fold(0.0, f64::max) / 2.0 + SAME_EDGE_PT;
    let mut to = parts.first()?.to;
    for part in &parts {
        if (part.middle() - longest.middle()).abs() > reach || part.from - to > NICK_PT / scale {
            return None;
        }
        to = to.max(part.to);
    }
    Some(Stroke {
        from: parts.first()?.from,
        to,
        ..longest
    })
}

/// The value most of `values` have, to a tenth of a point: on a tie the
/// largest when `larger`, else the smallest; of the values that round to it,
/// the outermost one that way.
fn most_common(values: &[f64], scale: f64, larger: bool) -> Option<f64> {
    let key = |value: f64| (value * scale * 10.0).round() as i64;
    let mut counts: BTreeMap<i64, usize> = BTreeMap::new();
    for value in values {
        *counts.entry(key(*value)).or_default() += 1;
    }
    let (most, _) = counts.iter().max_by(|a, b| {
        a.1.cmp(b.1)
            .then(if larger { a.0.cmp(b.0) } else { b.0.cmp(a.0) })
    })?;
    let same = values.iter().copied().filter(|value| key(*value) == *most);
    if larger {
        same.max_by(f64::total_cmp)
    } else {
        same.min_by(f64::total_cmp)
    }
}

/// The parts of the page's combs at the form's weights.
fn combs_at_form_weights(
    page: &mut Page<'_>,
    strokes: &[Stroke],
    found: &[Boundary],
    weights: FormWeights,
) {
    let scale = page.scale;
    let class = |stroke: &Stroke| weight_class(stroke.weight() * scale);
    let mut drawn: Vec<Stroke> = Vec::new();
    let mut gone: Vec<usize> = Vec::new();
    let one_piece = |boundary: &Boundary, gone: &mut Vec<usize>| {
        let one = as_one(strokes, &boundary.strokes, scale)?;
        gone.extend(
            boundary
                .strokes
                .iter()
                .map(|&i| strokes[i].line)
                .filter(|line| *line != one.line),
        );
        Some(one)
    };
    if let Some((mark_class, mark)) = weights.mark {
        let mut by_comb: BTreeMap<usize, Vec<Stroke>> = BTreeMap::new();
        for boundary in found.iter().filter(|b| b.part == Part::Mark) {
            if let Some(one) = one_piece(boundary, &mut gone) {
                by_comb.entry(boundary.comb).or_default().push(one);
            }
        }
        for marks in by_comb.into_values() {
            let tops: Vec<f64> = marks.iter().map(|mark| mark.from).collect();
            let bottoms: Vec<f64> = marks.iter().map(|mark| mark.to).collect();
            let top = most_common(&tops, scale, false);
            let bottom = most_common(&bottoms, scale, true);
            for mut one in marks {
                if let Some(top) = top.filter(|top| (one.from - top).abs() > SAME_EXTENT_PT / scale)
                {
                    one.from = top;
                }
                if let Some(bottom) =
                    bottom.filter(|bottom| (one.to - bottom).abs() > SAME_EXTENT_PT / scale)
                {
                    one.to = bottom;
                }
                if class(&one) != mark_class {
                    one = one.at_weight(mark / scale);
                }
                drawn.push(one);
            }
        }
    }
    if let Some(heaviest_end) = weights.heaviest_end {
        for boundary in found {
            let own = boundary
                .strokes
                .iter()
                .all(|&i| class(&strokes[i]) <= heaviest_end);
            match boundary.part {
                Part::End if own => {
                    if let Some((end_class, end)) = weights.end {
                        drawn.extend(
                            boundary
                                .strokes
                                .iter()
                                .map(|&i| strokes[i])
                                .filter(|stroke| class(stroke) != end_class)
                                .map(|stroke| stroke.at_weight(end / scale)),
                        );
                    }
                }
                Part::TwoWeights if own => {
                    if let Some(one) = one_piece(boundary, &mut gone) {
                        let weight = weights.end.map_or(one.weight(), |(_, end)| end / scale);
                        drawn.push(one.at_weight(weight));
                    }
                }
                _ => {}
            }
        }
    }
    for stroke in &drawn {
        put(page.lines, stroke, true);
    }
    remove(page.lines, gone);
}

/// Whether a line of the other way lies over the place where two stretches
/// meet (`from`..`to` along them, `at` across them): then they are two lines
/// that end on a third.
fn crossed(crossing: &[Stroke], from: f64, to: f64, at: f64, scale: f64) -> bool {
    let (on, reach) = (ON_CROSSING_PT / scale, CROSSING_REACH_PT / scale);
    crossing.iter().any(|line| {
        line.near - on <= from
            && to <= line.far + on
            && line.from - reach <= at
            && at <= line.to + reach
    })
}

/// Every light line of the page at one weight along its length: stretches
/// that lie end to end on one line, with no line crossing where they meet,
/// are one piece at the weight and the place of the heaviest of them. So are
/// the stretches of a light ink line with lighter lines lying over the whole
/// of a gap between them.
fn one_weight_along(lines: &mut Vec<RuleData>, scale: f64) {
    let heavy = weight_class(THIRD_SLOT_MARK_PT);
    let ways = [strokes(lines, false), strokes(lines, true)];
    let fill = |stroke: &Stroke| match lines.get(stroke.line) {
        Some(RuleData::Rect(rect)) => rect.fill.as_str(),
        _ => "",
    };
    // The lighter line pieces: one lying over the gap between two stretches
    // of an ink line crosses it, and the stretches are one line.
    let light: Vec<&RectRule> = lines
        .iter()
        .filter_map(|rule| match rule {
            RuleData::Rect(rect) if !is_ink(&rect.fill) && is_line(rect) => Some(rect),
            _ => None,
        })
        .collect();
    let edge = SAME_EDGE_PT / scale;
    // Whether lighter line pieces lie over the whole of a gap along a line,
    // across its whole thickness, one after another.
    let under_light = |upright: bool, gap: (f64, f64), across: (f64, f64)| {
        let mut over: Vec<(f64, f64)> = light
            .iter()
            .filter_map(|rect| {
                let ((from, to), (near, far)) = if upright {
                    ((rect.y, rect.y + rect.h), (rect.x, rect.x + rect.w))
                } else {
                    ((rect.x, rect.x + rect.w), (rect.y, rect.y + rect.h))
                };
                (near <= across.0 + edge && far >= across.1 - edge && to > gap.0 && from < gap.1)
                    .then_some((from, to))
            })
            .collect();
        over.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut at = gap.0 + edge;
        for (from, to) in over {
            if from > at {
                break;
            }
            at = at.max(to);
        }
        at >= gap.1 - edge
    };
    let mut drawn: Vec<(bool, Stroke)> = Vec::new();
    let mut gone: Vec<usize> = Vec::new();
    for upright in [false, true] {
        let along = &ways[usize::from(upright)];
        let crossing = &ways[usize::from(!upright)];
        // The stretches that meet end to end, as groups, and the groups
        // whose stretches a lighter line lies between.
        let mut group: Vec<usize> = (0..along.len()).collect();
        let mut bridged: Vec<bool> = vec![false; along.len()];
        for b in 0..along.len() {
            for a in (0..b).rev() {
                let (p, q) = (&along[a], &along[b]);
                if q.middle() - p.middle() > LINE_MAX_PT {
                    break;
                }
                let sideways = (p.middle() - q.middle()).abs();
                let gap = p.from.max(q.from) - p.to.min(q.to);
                if sideways > p.weight().max(q.weight()) / 2.0 + SAME_EDGE_PT
                    || gap < -END_OVERLAP_PT / scale
                    || gap > BRIDGE_PT / scale
                    || !same_colour(fill(p), fill(q))
                {
                    continue;
                }
                let (meet_from, meet_to) = (
                    p.to.min(q.to).min(p.from.max(q.from)),
                    p.to.min(q.to).max(p.from.max(q.from)),
                );
                if crossed(crossing, meet_from, meet_to, p.middle(), scale) {
                    continue;
                }
                let across = (p.near.min(q.near), p.far.max(q.far));
                let bridge = gap > END_OVERLAP_PT / scale
                    && under_light(upright, (meet_from, meet_to), across);
                if gap > NICK_PT / scale && !bridge {
                    continue;
                }
                let (from, to) = (group[a], group[b]);
                let bridge = bridge || bridged[from] || bridged[to];
                for (member, joined) in group.iter_mut().zip(&mut bridged) {
                    if *member == from || *member == to {
                        *member = to;
                        *joined = bridge;
                    }
                }
            }
        }
        let mut members: BTreeMap<usize, (bool, Vec<Stroke>)> = BTreeMap::new();
        for ((stroke, of), joined) in along.iter().zip(&group).zip(&bridged) {
            let entry = members.entry(*of).or_default();
            entry.0 |= *joined;
            entry.1.push(*stroke);
        }
        for (bridged, mut line) in members.into_values() {
            line.sort_by(|a, b| a.from.total_cmp(&b.from));
            let side_by_side = line
                .windows(2)
                .any(|pair| pair[1].from < pair[0].to - END_OVERLAP_PT / scale);
            let class = |stroke: &Stroke| weight_class(stroke.weight() * scale);
            let one_weight = line.iter().all(|stroke| class(stroke) == class(&line[0]));
            let Some(heaviest) = line.iter().copied().max_by(|a, b| {
                a.weight()
                    .total_cmp(&b.weight())
                    .then(a.length().total_cmp(&b.length()))
            }) else {
                continue;
            };
            if line.len() < 2
                || side_by_side
                || (one_weight && !bridged)
                || class(&heaviest) >= heavy
            {
                continue;
            }
            gone.extend(
                line.iter()
                    .map(|stroke| stroke.line)
                    .filter(|other| *other != heaviest.line),
            );
            drawn.push((
                upright,
                Stroke {
                    from: line[0].from,
                    to: line
                        .iter()
                        .map(|stroke| stroke.to)
                        .fold(heaviest.to, f64::max),
                    ..heaviest
                },
            ));
        }
    }
    for (upright, stroke) in &drawn {
        put(lines, stroke, *upright);
    }
    remove(lines, gone);
}

/// The line pieces of a form's pages with each part of its comb boxes at one
/// weight, and every light line at one weight along its length. Returns the
/// weights the form's combs took.
pub(super) fn one_weight(pages: &mut [Page<'_>]) -> FormWeights {
    let known = |page: &Page<'_>| page.scale.is_finite() && page.scale > 0.0;
    let found: Vec<(Vec<Stroke>, Vec<Boundary>)> = pages
        .iter()
        .map(|page| {
            if !known(page) {
                return (Vec::new(), Vec::new());
            }
            let strokes = strokes(&page.lines[..], true);
            let found = boundaries(&strokes, &combs(page.cells), page.scale);
            (strokes, found)
        })
        .collect();
    let lengths_of = |part: Part, heaviest: Option<i64>| {
        let mut lengths = Lengths::default();
        for (page, (strokes, found)) in pages.iter().zip(&found) {
            let weight = |i: &usize| strokes[*i].weight() * page.scale;
            for boundary in found.iter().filter(|boundary| boundary.part == part) {
                if heaviest.is_some_and(|heaviest| {
                    boundary
                        .strokes
                        .iter()
                        .any(|i| weight_class(weight(i)) > heaviest)
                }) {
                    continue;
                }
                for i in &boundary.strokes {
                    lengths.add(weight(i), strokes[*i].length() * page.scale);
                }
            }
        }
        lengths
    };
    let marks = lengths_of(Part::Mark, None);
    let heaviest_end = marks.lightest_with(LIGHT_SHARE).map(|class| 2 * class);
    let ends = lengths_of(Part::End, heaviest_end);
    let weight = |lengths: &Lengths| {
        let class = lengths.most()?;
        Some((class, lengths.weight_of(class)?))
    };
    let weights = FormWeights {
        mark: weight(&marks),
        end: heaviest_end.and_then(|_| weight(&ends)),
        heaviest_end,
    };
    for (page, (strokes, found)) in pages.iter_mut().zip(&found) {
        if known(page) {
            combs_at_form_weights(page, strokes, found, weights);
            one_weight_along(page.lines, page.scale);
        }
    }
    weights
}

#[cfg(test)]
mod tests {
    use super::*;

    const INK: &str = "#000000";

    fn line(x: f64, y: f64, w: f64, h: f64) -> RuleData {
        RuleData::Rect(RectRule {
            x,
            y,
            w,
            h,
            fill: INK.to_owned(),
            stroke: String::new(),
            stroke_width: 0.0,
            matrix: identity_matrix(),
        })
    }

    /// An upright `weight` heavy whose middle is at `x`.
    fn upright(x: f64, weight: f64, top: f64, bottom: f64) -> RuleData {
        line(x - weight / 2.0, top, weight, bottom - top)
    }

    /// A comb of `slots` slots 10 wide from `x`, in the row 100..116.
    fn comb(x: f64, slots: usize) -> FilledCell {
        let slots: Vec<serde_json::Value> = (0..slots)
            .map(|index| {
                serde_json::json!({
                    "index": index, "x": x + 10.0 * index as f64, "y": 100.0, "w": 10.0, "h": 16.0,
                })
            })
            .collect();
        serde_json::from_value(serde_json::json!({
            "cell": {"id": format!("c{x}"), "x": x, "y": 100.0, "w": 10.0 * slots.len() as f64, "h": 16.0, "comb_slots": slots},
        }))
        .expect("a comb cell")
    }

    /// Middle, weight, top and bottom of every ink upright, in hundredths,
    /// sorted.
    fn uprights(lines: &[RuleData]) -> Vec<[i64; 4]> {
        let mut found: Vec<[i64; 4]> = lines
            .iter()
            .filter_map(|rule| match rule {
                RuleData::Rect(r) if r.w < r.h && is_ink(&r.fill) => {
                    Some([r.x + r.w / 2.0, r.w, r.y, r.y + r.h].map(|v| (v * 100.0).round() as i64))
                }
                _ => None,
            })
            .collect();
        found.sort_unstable();
        found
    }

    fn drawn(mut lines: Vec<RuleData>, cells: &[FilledCell]) -> (Vec<RuleData>, FormWeights) {
        let weights = one_weight(&mut [Page {
            lines: &mut lines,
            cells,
            scale: 1.0,
        }]);
        (lines, weights)
    }

    /// The row line under the combs of these tests, and a comb of four
    /// slots from 0 with light ends and marks.
    fn light_comb() -> Vec<RuleData> {
        vec![
            line(-20.0, 116.0, 300.0, 0.42),
            upright(0.0, 0.42, 100.0, 116.0),
            upright(10.0, 0.21, 110.0, 116.0),
            upright(20.0, 0.21, 110.0, 116.0),
            upright(30.0, 0.21, 110.0, 116.0),
            upright(40.0, 0.42, 100.0, 116.0),
        ]
    }

    #[test]
    fn the_marks_of_every_comb_take_the_weight_most_of_the_form_s_marks_have() {
        let mut lines = light_comb();
        // A second comb whose marks are heavy, with a heavier mark at its
        // third slot and a full-height division after its fourth.
        lines.extend([
            upright(100.0, 0.42, 100.0, 116.0),
            upright(110.0, 0.42, 110.0, 116.0),
            upright(120.0, 0.42, 110.0, 116.0),
            upright(130.0, 1.26, 110.0, 116.0),
            upright(140.0, 0.63, 100.0, 116.0),
            upright(150.0, 0.42, 100.0, 116.0),
        ]);
        let (out, weights) = drawn(lines, &[comb(0.0, 4), comb(100.0, 5)]);
        assert_eq!(weights.mark.map(|(class, _)| class), Some(2));
        assert_eq!(
            uprights(&out),
            vec![
                [0, 42, 10000, 11600],
                [1000, 21, 11000, 11600],
                [2000, 21, 11000, 11600],
                [3000, 21, 11000, 11600],
                [4000, 42, 10000, 11600],
                [10000, 42, 10000, 11600],
                [11000, 21, 11000, 11600],
                [12000, 21, 11000, 11600],
                [13000, 126, 11000, 11600],
                [14000, 63, 10000, 11600],
                [15000, 42, 10000, 11600],
            ],
            "the two heavy marks are light, each about its own middle; the mark at the third slot, the division and the ends stay"
        );
    }

    #[test]
    fn the_marks_of_one_comb_have_one_top_and_one_bottom() {
        let mut lines = light_comb();
        lines[2] = upright(10.0, 0.21, 111.0, 115.6);
        let (out, _) = drawn(lines, &[comb(0.0, 4)]);
        assert_eq!(
            uprights(&out)[1..4],
            [
                [1000, 21, 11000, 11600],
                [2000, 21, 11000, 11600],
                [3000, 21, 11000, 11600]
            ]
        );
    }

    #[test]
    fn an_end_drawn_in_two_weights_is_one_line_of_the_form_s_end_weight() {
        let mut lines = light_comb();
        // A second comb: its left end is light for its upper part and heavy
        // along the mark's height, a gap between the two; its right end is light.
        lines.extend([
            upright(100.0, 0.21, 100.0, 109.5),
            upright(100.0, 0.42, 110.0, 116.0),
            upright(110.0, 0.21, 110.0, 116.0),
            upright(120.0, 0.21, 100.0, 116.0),
        ]);
        let (out, weights) = drawn(lines, &[comb(0.0, 4), comb(100.0, 2)]);
        assert_eq!(weights.end.map(|(class, _)| class), Some(4));
        assert_eq!(
            uprights(&out)[5..],
            [
                [10000, 42, 10000, 11600],
                [11000, 21, 11000, 11600],
                [12000, 42, 10000, 11600]
            ],
            "both ends at the weight most ends have, the left one in one piece"
        );
    }

    #[test]
    fn an_upright_heavier_than_twice_the_light_marks_is_not_a_comb_s_end() {
        let mut lines = light_comb();
        lines[5] = upright(40.0, 0.84, 100.0, 116.0);
        let before = uprights(&lines);
        let (out, weights) = drawn(lines, &[comb(0.0, 4)]);
        assert_eq!(weights.heaviest_end, Some(4));
        assert_eq!(uprights(&out), before);
    }

    #[test]
    fn an_upright_that_runs_on_past_the_row_is_not_the_comb_s() {
        let mut lines = light_comb();
        // A column line through the row at the comb's second mark, heavier
        // than the marks: it is neither a mark nor an end.
        lines[3] = upright(20.0, 0.42, 60.0, 116.0);
        let before = uprights(&lines);
        let (out, _) = drawn(lines, &[comb(0.0, 4)]);
        assert_eq!(uprights(&out), before);
    }

    #[test]
    fn a_line_drawn_in_stretches_of_unequal_weight_takes_its_heaviest_stretch_s() {
        let (out, _) = drawn(
            vec![
                // Light for its first stretch, then heavy, a gap between them.
                line(10.0, 50.0, 12.0, 0.21),
                line(22.3, 49.9, 100.0, 0.42),
                // Two lines that end on a third from both sides stay.
                line(10.0, 70.0, 30.0, 0.21),
                line(40.0, 69.9, 30.0, 0.42),
                upright(40.0, 0.42, 60.0, 80.0),
                // Dashes of one weight stay.
                line(10.0, 90.0, 5.0, 0.21),
                line(15.5, 90.0, 5.0, 0.21),
            ],
            &[],
        );
        let mut level: Vec<[i64; 4]> = out
            .iter()
            .filter_map(|rule| match rule {
                RuleData::Rect(r) if r.w > r.h => {
                    Some([r.x, r.y, r.x + r.w, r.y + r.h].map(|v| (v * 100.0).round() as i64))
                }
                _ => None,
            })
            .collect();
        level.sort_unstable();
        assert_eq!(
            level,
            vec![
                [1000, 4990, 12230, 5032],
                [1000, 7000, 4000, 7021],
                [1000, 9000, 1500, 9021],
                [1550, 9000, 2050, 9021],
                [4000, 6990, 7000, 7032],
            ]
        );
    }

    #[test]
    fn an_ink_line_stored_in_two_stretches_with_a_white_rule_between_them_is_one_line() {
        let white = |x: f64, y: f64, w: f64, h: f64| match line(x, y, w, h) {
            RuleData::Rect(mut rect) => {
                rect.fill = "#ffffff".to_owned();
                RuleData::Rect(rect)
            }
            other => other,
        };
        let (out, _) = drawn(
            vec![
                white(0.0, 9.8, 30.0, 0.48),
                upright(10.0, 0.48, 0.0, 9.8),
                upright(10.0, 0.48, 10.28, 20.0),
                // The same gap with nothing in it stays.
                upright(20.0, 0.48, 30.0, 39.8),
                upright(20.0, 0.48, 40.28, 50.0),
                // A wider gap under a white rule across and a white piece
                // on the line below it.
                white(25.0, 69.8, 20.0, 0.48),
                white(29.76, 70.28, 0.48, 1.08),
                upright(30.0, 0.48, 60.0, 69.8),
                upright(30.0, 0.48, 71.36, 80.0),
            ],
            &[],
        );
        assert_eq!(
            uprights(&out),
            vec![
                [1000, 48, 0, 2000],
                [2000, 48, 3000, 3980],
                [2000, 48, 4028, 5000],
                [3000, 48, 6000, 8000]
            ]
        );
    }

    #[test]
    fn a_heavy_line_does_not_take_in_the_light_line_that_runs_on_from_it() {
        let lines = vec![line(10.0, 50.0, 40.0, 0.21), line(50.0, 49.5, 100.0, 1.26)];
        let (out, _) = drawn(lines.clone(), &[]);
        assert_eq!(out, lines);
    }
}
