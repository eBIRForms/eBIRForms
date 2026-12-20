//! One line drawn once. The ink line pieces of a page or strip, as
//! `rule_paint_order` leaves them clear of the fills, are joined before they
//! paint: pieces of one colour that lie end to end or side by side become one
//! piece, and where two lines lie along each other, overlapping across their
//! thickness, the heavier one stands for both. No painter meets two edges
//! where the form has one line, and no line prints heavier over the stretch
//! where a second one was stored on it. A box the sheet draws as an
//! inset-shadow ring prints as plain lines by the same rule ([ring_lines]).

use super::{LINE_MAX_PT, is_ink, is_line, same_colour};
use crate::model::{RectRule, RuleData};

/// Edges nearer than this are one edge: below any printed or displayed
/// pixel, above the rounding of the stored sheets (which hold one line twice
/// up to 0.01 apart).
pub(super) const SAME_EDGE_PT: f64 = 0.02;

/// A line piece by its length (`from`..`to`) and its thickness
/// (`near`..`far`), whichever way the line runs.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Piece {
    from: f64,
    to: f64,
    near: f64,
    far: f64,
}

impl Piece {
    fn of(rect: &RectRule, upright: bool) -> Self {
        let (x, y) = ((rect.x, rect.x + rect.w), (rect.y, rect.y + rect.h));
        let ((from, to), (near, far)) = if upright { (y, x) } else { (x, y) };
        Self {
            from,
            to,
            near,
            far,
        }
    }

    fn rect(self, like: &RectRule, upright: bool) -> RectRule {
        let mut rect = like.clone();
        let (along, across) = (
            (self.from, self.to - self.from),
            (self.near, self.far - self.near),
        );
        ((rect.x, rect.w), (rect.y, rect.h)) = if upright {
            (across, along)
        } else {
            (along, across)
        };
        rect
    }

    fn weight(self) -> f64 {
        self.far - self.near
    }

    fn length(self) -> f64 {
        self.to - self.from
    }
}

/// Whether pieces as short as `length` are stretches of one line as thick
/// as `thickness`: at least twice as long as that. A shorter piece is a
/// stub (a corner, a remnant between two fills) and stays as it is.
fn runs(length: f64, thickness: f64) -> bool {
    length >= 2.0 * thickness
}

/// The ink across one stretch of a line, from the pieces that cover the
/// stretch: a piece inside a line is that line's ink; where two lines
/// overlap across their thickness the same line is stored again, and the
/// heavier one stands (what lies inside the lighter one goes with it); lines
/// whose bands touch are one band.
fn bands_drawn_once(mut active: Vec<Piece>) -> Vec<(f64, f64)> {
    active.sort_by(|a, b| {
        b.weight()
            .total_cmp(&a.weight())
            .then(a.near.total_cmp(&b.near))
    });
    // Each band with the length of its shortest piece: the bands that stand,
    // and the lines left out.
    let mut kept: Vec<(f64, f64, f64)> = Vec::with_capacity(active.len());
    let mut left_out: Vec<(f64, f64, f64)> = Vec::new();
    for piece in active {
        let length = piece.length();
        let inside = |&(near, far, other): &(f64, f64, f64)| {
            near <= piece.near + SAME_EDGE_PT
                && far >= piece.far - SAME_EDGE_PT
                && runs(other, far - near)
        };
        let along = |&(near, far, other): &(f64, f64, f64)| {
            far.min(piece.far) - near.max(piece.near) > SAME_EDGE_PT
                && runs(length.min(other), far.max(piece.far) - near.min(piece.near))
        };
        let band = (piece.near, piece.far, length);
        if kept.iter().any(|line| inside(line) || along(line)) || left_out.iter().any(inside) {
            left_out.push(band);
        } else {
            kept.push(band);
        }
    }
    kept.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut bands: Vec<(f64, f64, f64)> = Vec::with_capacity(kept.len());
    for band in kept {
        match bands.last_mut() {
            Some(last)
                if band.0 <= last.1 + SAME_EDGE_PT
                    && runs(last.2.min(band.2), last.1.max(band.1) - last.0) =>
            {
                last.1 = last.1.max(band.1);
                last.2 = last.2.min(band.2);
            }
            _ => bands.push(band),
        }
    }
    bands
        .into_iter()
        .map(|(near, far, _)| (near, far))
        .collect()
}

/// Pieces whose thicknesses meet (a chain of bands that touch or overlap),
/// each line among them drawn once along its length.
fn once_in_cluster(cluster: &[Piece]) -> Vec<Piece> {
    if let [only] = cluster {
        return vec![*only];
    }
    let mut cuts: Vec<f64> = cluster
        .iter()
        .flat_map(|piece| [piece.from, piece.to])
        .collect();
    cuts.sort_by(f64::total_cmp);
    cuts.dedup_by(|later, kept| *later - *kept <= SAME_EDGE_PT);
    let mut done = Vec::new();
    let mut open: Vec<Piece> = Vec::new();
    for stretch in cuts.windows(2) {
        let (from, to) = (stretch[0], stretch[1]);
        let active = cluster
            .iter()
            .filter(|piece| piece.from <= from + SAME_EDGE_PT && piece.to >= to - SAME_EDGE_PT)
            .copied()
            .collect();
        let mut next = Vec::new();
        for (near, far) in bands_drawn_once(active) {
            let going = open.iter().position(|piece| {
                (piece.near - near).abs() <= SAME_EDGE_PT && (piece.far - far).abs() <= SAME_EDGE_PT
            });
            let piece = match going {
                Some(at) => Piece {
                    to,
                    ..open.swap_remove(at)
                },
                None => Piece {
                    from,
                    to,
                    near,
                    far,
                },
            };
            next.push(piece);
        }
        done.append(&mut open);
        open = next;
    }
    done.append(&mut open);
    // What is left of a line where the rest of it joined another line or was
    // left out for one, too short to be a stretch of a line: it would stick
    // out past the line that stands, so it goes with the rest.
    done.retain(|piece| {
        runs(piece.length(), piece.weight())
            || !cluster.iter().any(|line| {
                (line.near - piece.near).abs() <= SAME_EDGE_PT
                    && (line.far - piece.far).abs() <= SAME_EDGE_PT
                    && line.from <= piece.from + SAME_EDGE_PT
                    && line.to >= piece.to - SAME_EDGE_PT
                    && line.length() > piece.length() + SAME_EDGE_PT
                    && runs(line.length(), line.weight())
            })
    });
    done
}

/// Line pieces that run one way, each line among them drawn once.
fn once(mut pieces: Vec<Piece>) -> Vec<Piece> {
    pieces.sort_by(|a, b| a.near.total_cmp(&b.near).then(a.from.total_cmp(&b.from)));
    let mut out = Vec::with_capacity(pieces.len());
    let mut start = 0;
    while start < pieces.len() {
        let mut far = pieces[start].far;
        let mut end = start + 1;
        while end < pieces.len() && pieces[end].near <= far + SAME_EDGE_PT {
            far = far.max(pieces[end].far);
            end += 1;
        }
        out.extend(once_in_cluster(&pieces[start..end]));
        start = end;
    }
    out
}

/// The pieces that run one way (`upright` or across), each line drawn once;
/// the other pieces, and every piece that is a whole line by itself, as they
/// came.
fn once_one_way(rects: Vec<RectRule>, upright: bool) -> Vec<RectRule> {
    let Some(like) = rects.first().cloned() else {
        return rects;
    };
    let key = |piece: &Piece| [piece.from, piece.to, piece.near, piece.far].map(f64::to_bits);
    let mut out = Vec::with_capacity(rects.len());
    let mut pieces = Vec::with_capacity(rects.len());
    let mut stored = std::collections::HashMap::with_capacity(rects.len());
    for rect in rects {
        let piece = Piece::of(&rect, upright);
        let this_way = (rect.w < rect.h) == upright && piece.weight() <= LINE_MAX_PT + SAME_EDGE_PT;
        if this_way {
            pieces.push(piece);
            stored.insert(key(&piece), rect);
        } else {
            out.push(rect);
        }
    }
    out.extend(once(pieces).into_iter().map(|piece| {
        stored
            .remove(&key(&piece))
            .unwrap_or_else(|| piece.rect(&like, upright))
    }));
    out
}

/// A box the sheet draws as an inset-shadow ring: its area and the ring's
/// width.
pub(super) type Ring = (RectRule, f64);

/// How heavy a form line is, as a share of a ring's width, to stand for the
/// ring's edge beside it.
const STANDS_FOR_RING: f64 = 0.75;

/// The rings that touch one another (the boxes of one comb), as groups of
/// indices.
fn ring_groups(rings: &[Ring]) -> Vec<Vec<usize>> {
    let touch = |a: &RectRule, b: &RectRule| {
        same_colour(&a.fill, &b.fill)
            && a.x <= b.x + b.w + SAME_EDGE_PT
            && b.x <= a.x + a.w + SAME_EDGE_PT
            && a.y <= b.y + b.h + SAME_EDGE_PT
            && b.y <= a.y + a.h + SAME_EDGE_PT
    };
    let mut group_of: Vec<usize> = (0..rings.len()).collect();
    for a in 0..rings.len() {
        for b in 0..a {
            let (from, to) = (group_of[a], group_of[b]);
            if from != to && touch(&rings[a].0, &rings[b].0) {
                for group in &mut group_of {
                    if *group == from {
                        *group = to;
                    }
                }
            }
        }
    }
    let mut groups: Vec<Vec<usize>> = Vec::new();
    for (ring, group) in group_of.iter().enumerate() {
        if *group == ring {
            groups.push(
                (0..rings.len())
                    .filter(|other| group_of[*other] == ring)
                    .collect(),
            );
        }
    }
    groups
}

/// The rings of a page or strip as plain lines, given the form's own rules
/// that show (`rules`, in the rings' frame).
///
/// Every edge is drawn once: the edges of neighbouring rings that lie side by
/// side are one line on their shared boundary; an edge that a form line of
/// about its weight or heavier overlaps, or lies nearer than the ring's width
/// to, is not drawn, the form line is that edge; what is left prints as a line
/// of the box's weight (that of the lightest form line that stands for one of
/// the ring's edges, or else the ring's own width). Where no line lies on such a
/// line's end and one stands just past it (the ring's corner was between
/// them), the line reaches that one.
pub(super) fn ring_lines(rings: &[Ring], rules: &[RuleData]) -> Vec<RectRule> {
    let Some((like, _)) = rings.first() else {
        return Vec::new();
    };
    let form: [Vec<Piece>; 2] = [false, true].map(|upright| {
        rules
            .iter()
            .filter_map(|rule| match rule {
                RuleData::Rect(line)
                    if line.matrix == like.matrix
                        && is_ink(&line.fill)
                        && is_line(line)
                        && (line.w < line.h) == upright =>
                {
                    Some(Piece::of(line, upright))
                }
                _ => None,
            })
            .collect()
    });
    let mut lines = Vec::new();
    for group in ring_groups(rings) {
        let width = group.iter().map(|ring| rings[*ring].1).fold(0.0, f64::max);
        let near = width;
        // The form lines heavy enough to be a box's edge.
        let edge_lines = |upright: bool| {
            form[usize::from(upright)]
                .iter()
                .filter(move |line| line.weight() >= STANDS_FOR_RING * width)
        };
        let mut stands: Option<f64> = None;
        let mut left: Vec<(bool, Piece)> = Vec::new();
        for upright in [false, true] {
            let edges = group
                .iter()
                .flat_map(|ring| {
                    let (cell, width) = &rings[*ring];
                    let whole = Piece::of(cell, upright);
                    [
                        Piece {
                            far: whole.near + width,
                            ..whole
                        },
                        Piece {
                            near: whole.far - width,
                            ..whole
                        },
                    ]
                })
                .collect();
            for unit in once(edges) {
                let mut spans = vec![(unit.from, unit.to)];
                for line in edge_lines(upright) {
                    let gap = (line.near - unit.far).max(unit.near - line.far);
                    if gap >= near || line.to <= unit.from || line.from >= unit.to {
                        continue;
                    }
                    stands = Some(stands.map_or(line.weight(), |w| w.min(line.weight())));
                    spans = spans
                        .into_iter()
                        .flat_map(|(from, to)| {
                            [
                                (from, to.min(line.from - near)),
                                (from.max(line.to + near), to),
                            ]
                        })
                        .filter(|(from, to)| to - from > SAME_EDGE_PT)
                        .collect();
                }
                left.extend(
                    spans
                        .into_iter()
                        .map(|(from, to)| (upright, Piece { from, to, ..unit })),
                );
            }
        }
        let weight = stands.unwrap_or(width);
        let drawn: Vec<(bool, Piece)> = left
            .into_iter()
            .map(|(upright, unit)| {
                let middle = (unit.near + unit.far) / 2.0;
                let piece = Piece {
                    near: middle - weight / 2.0,
                    far: middle + weight / 2.0,
                    ..unit
                };
                (upright, piece)
            })
            .collect();
        for (upright, piece) in &drawn {
            // The lines that cross this one's ends.
            let crossing: Vec<&Piece> = edge_lines(!upright)
                .chain(
                    drawn
                        .iter()
                        .filter(|(way, _)| way != upright)
                        .map(|(_, other)| other),
                )
                .filter(|other| other.from <= piece.far && other.to >= piece.near)
                .collect();
            let on = |end: f64| {
                crossing.iter().any(|other| {
                    other.near <= end + SAME_EDGE_PT && other.far >= end - SAME_EDGE_PT
                })
            };
            let mut reach = *piece;
            if !on(piece.from) {
                let before = crossing
                    .iter()
                    .filter(|other| other.far < piece.from && piece.from - other.far < near)
                    .max_by(|a, b| a.far.total_cmp(&b.far));
                if let Some(other) = before {
                    reach.from = other.near;
                }
            }
            if !on(piece.to) {
                let after = crossing
                    .iter()
                    .filter(|other| other.near > piece.to && other.near - piece.to < near)
                    .min_by(|a, b| a.near.total_cmp(&b.near));
                if let Some(other) = after {
                    reach.to = other.far;
                }
            }
            let mut line = reach.rect(like, *upright);
            line.fill.clone_from(&rings[group[0]].0.fill);
            lines.push(line);
        }
    }
    lines
}

/// The line pieces of a page or strip with every ink line drawn once: ink
/// rectangles are joined within their colour and frame; every other rule is
/// returned as it came, before them.
pub(super) fn drawn_once(lines: Vec<RuleData>) -> Vec<RuleData> {
    let mut rest = Vec::with_capacity(lines.len());
    let mut groups: Vec<Vec<RectRule>> = Vec::new();
    for rule in lines {
        match rule {
            RuleData::Rect(rect) if is_ink(&rect.fill) => {
                let group = groups.iter_mut().find(|group| {
                    group[0].matrix == rect.matrix && same_colour(&group[0].fill, &rect.fill)
                });
                match group {
                    Some(group) => group.push(rect),
                    None => groups.push(vec![rect]),
                }
            }
            other => rest.push(other),
        }
    }
    for group in groups {
        let across = once_one_way(group, false);
        rest.extend(once_one_way(across, true).into_iter().map(RuleData::Rect));
    }
    rest
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::identity_matrix;

    fn line(x: f64, y: f64, w: f64, h: f64, fill: &str) -> RuleData {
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

    fn ink(x: f64, y: f64, w: f64, h: f64) -> RuleData {
        line(x, y, w, h, "#000000")
    }

    /// Left, top, right and bottom of every rectangle, in hundredths, sorted.
    fn boxes(rules: &[RuleData]) -> Vec<[i64; 4]> {
        let mut boxes: Vec<_> = rules
            .iter()
            .map(|rule| match rule {
                RuleData::Rect(r) => {
                    [r.x, r.y, r.x + r.w, r.y + r.h].map(|v| (v * 100.0).round() as i64)
                }
                _ => panic!("only rectangles here"),
            })
            .collect();
        boxes.sort_unstable();
        boxes
    }

    #[test]
    fn pieces_of_one_line_end_to_end_are_one_piece() {
        let out = drawn_once(vec![
            ink(10.0, 5.0, 20.0, 0.5),
            ink(30.0, 5.0, 15.0, 0.5),
            ink(45.0, 5.0, 5.0, 0.5),
            ink(60.0, 5.0, 5.0, 0.5),
            ink(7.0, 20.0, 0.5, 10.0),
            ink(7.0, 30.0, 0.5, 10.0),
        ]);
        assert_eq!(
            boxes(&out),
            vec![
                [700, 2000, 750, 4000],
                [1000, 500, 5000, 550],
                [6000, 500, 6500, 550]
            ]
        );
    }

    #[test]
    fn lines_side_by_side_are_one_line_as_heavy_as_both() {
        let out = drawn_once(vec![
            ink(0.0, 10.0, 100.0, 0.1),
            ink(0.0, 10.1, 40.0, 0.6),
            ink(0.0, 10.7, 100.0, 0.9),
        ]);
        assert_eq!(
            boxes(&out),
            vec![
                [0, 1000, 4000, 1160],
                [4000, 1000, 10000, 1010],
                [4000, 1070, 10000, 1160]
            ],
            "one band where the three touch; past the middle one, the two that are left"
        );
    }

    #[test]
    fn a_line_stored_twice_or_inside_a_heavier_line_is_drawn_once() {
        let out = drawn_once(vec![
            ink(81.47, 0.0, 0.75, 20.0),
            ink(81.48, 0.0, 0.75, 20.0),
            ink(0.0, 40.0, 100.0, 0.96),
            ink(-5.0, 40.4, 120.0, 0.14),
        ]);
        assert_eq!(
            boxes(&out),
            vec![
                [-500, 4040, 0, 4054],
                [0, 4000, 10000, 4096],
                [8147, 0, 8222, 2000],
                [10000, 4040, 11500, 4054],
            ]
        );
    }

    #[test]
    fn where_a_lighter_line_lies_along_a_heavier_one_the_heavier_stands() {
        // A box edge stored half over the row line it sits on.
        let out = drawn_once(vec![
            ink(0.0, 10.3, 200.0, 0.8),
            ink(50.0, 10.0, 30.0, 0.6),
            ink(50.0, 10.2, 30.0, 0.6),
        ]);
        assert_eq!(boxes(&out), vec![[0, 1030, 20000, 1110]]);
    }

    #[test]
    fn two_lines_of_one_weight_stored_a_hair_apart_are_one_of_that_weight() {
        let out = drawn_once(vec![
            ink(10.0, 5.0, 30.0, 0.63),
            ink(10.0, 5.11, 30.0, 0.63),
        ]);
        assert_eq!(boxes(&out), vec![[1000, 500, 4000, 563]]);
    }

    #[test]
    fn a_stub_on_a_line_does_not_cut_the_line_in_pieces() {
        let line = ink(0.0, 10.0, 50.0, 0.75);
        // A remnant inside the line, one that juts out of it, one that lies
        // against it: the line stays one piece, the remnant inside it is its ink.
        let juts = ink(30.0, 9.8, 0.8, 0.6);
        let against = ink(40.0, 9.88, 0.25, 0.12);
        let out = drawn_once(vec![
            line.clone(),
            ink(20.0, 10.0, 0.5, 0.4),
            juts.clone(),
            against.clone(),
        ]);
        assert_eq!(boxes(&out), boxes(&[line, juts, against]));
    }

    #[test]
    fn what_lies_inside_a_line_left_out_goes_with_it() {
        // A hairline stored a hair above a heavier line, half over it, and the
        // stub of a crossing hairline that ends inside it.
        let heavy = ink(10.0, 10.12, 100.0, 0.72);
        let out = drawn_once(vec![
            ink(10.0, 10.0, 100.0, 0.25),
            ink(40.0, 10.0, 0.25, 0.12),
            heavy.clone(),
        ]);
        assert_eq!(boxes(&out), boxes(&[heavy]));
    }

    #[test]
    fn the_end_of_a_line_left_out_does_not_stick_out_past_the_line_that_stands() {
        // The hairline starts 0.12 before the heavier line it lies along.
        let heavy = ink(10.12, 10.12, 100.0, 0.72);
        let out = drawn_once(vec![ink(10.0, 10.0, 100.12, 0.25), heavy.clone()]);
        assert_eq!(boxes(&out), boxes(std::slice::from_ref(&heavy)));
        // A longer end is the lighter line going on.
        let out = drawn_once(vec![ink(5.0, 10.0, 105.12, 0.25), heavy.clone()]);
        assert_eq!(boxes(&out), boxes(&[ink(5.0, 10.0, 5.12, 0.25), heavy]));
    }

    #[test]
    fn lines_that_cross_and_lines_apart_stay_as_they_are() {
        let rules = vec![
            ink(0.0, 10.0, 50.0, 0.75),
            ink(20.0, 0.0, 0.5, 30.0),
            ink(0.0, 11.7, 50.0, 0.75),
            ink(60.0, 10.0, 20.0, 0.75),
        ];
        assert_eq!(boxes(&drawn_once(rules.clone())), boxes(&rules));
    }

    #[test]
    fn light_lines_and_lines_of_another_ink_are_not_joined() {
        let rules = vec![
            line(0.0, 0.0, 10.0, 0.5, "#ffffff"),
            line(10.0, 0.0, 10.0, 0.5, "#ffffff"),
            ink(20.0, 0.0, 10.0, 0.5),
            line(30.0, 0.0, 10.0, 0.5, "#404040"),
        ];
        assert_eq!(drawn_once(rules.clone()), rules);
    }
}
