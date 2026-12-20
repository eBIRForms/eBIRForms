//! Areas of one fill.
//!
//! A committed sheet stores an area of one colour as the rectangles its table
//! cells were made of. Rectangles of one opaque fill that touch are painted
//! as the largest rectangles that fit inside their joined area (but for one
//! no wider than a line that adds nothing to the others). Those overlap one
//! another, so every edge two stored rectangles share lies inside a painted
//! rectangle, and a painter that smooths edges shows one even area.
//! A hair between two such rectangles belongs to the area wherever nothing
//! drawn before it would be covered. The outer edges keep the stored numbers,
//! and nothing drawn between the stored rectangles changes place with a fill
//! it overlaps. A fill no wider than a line stays after every area of another
//! colour it meets, as the paint order of rules puts it, so no area is drawn
//! over a line's edge.
//!
//! A lighter rule no wider than an ordinary ruled line, lying alone on one
//! darker fill (and, if white, on the bare page), is no line of the form: it
//! is not drawn, and the area under it shows whole. A fill that stops a hair
//! short of a line drawn after it along its edge reaches the line, so no bare
//! page shows between them. Touching fills of nearly one colour print in one.

use super::{LINE_MAX_PT, Op, PathOp, RectOp, paints, rgb};

/// Stored numbers carry two decimals: edges nearer than this are one edge.
const SAME_EDGE: f64 = 1e-6;
/// The widest gap between two rectangles of one fill that belongs to their
/// area, in the fills' own units: an ordinary ruled line. A channel the form
/// means between two areas is wider.
const HAIR: f64 = 0.72;
/// The widest bare strip between a fill and a line drawn after it along its
/// edge that the fill reaches over to the line, in the fills' own units.
/// Measured from every fill (not white) to every later line along its edge,
/// on every page of all forms: most strips are 0.12 (23,094), 0.01 (4,356),
/// 0.10 (900) and 0.24 (419) wide. 0.3 takes these in, with the 253 strips
/// between 0.25 and 0.30, and leaves the next rows, 0.31 (183) and 0.36
/// (689, half an ordinary ruled line), as the form draws them.
const RIM: f64 = 0.3;
/// Two colours that differ by less than this in every channel are one
/// colour where their fills touch. Measured over every pair of touching
/// fills of two colours (not white, not ink) on every page of all forms: the
/// largest channel difference is 1 (24 pairs, `#bfbfbf` and `#c0c0c0`), then
/// 26 (84 pairs, `#bfbfbf` and `#d9d9d9`), 51 and 63. 8 joins the first and
/// keeps the shades the form sets apart.
const NEAR_COLOUR: u8 = 8;
/// A rectangle whose red, green and blue add up to less than this is ink: a
/// line or a piece of one. Lines keep their own order and are not joined
/// here. Measured over the colours of every rectangle on every page of all
/// forms: the lines are `#000000` (sum 0, 214,543 rectangles) and `#404040`
/// (192, 278); the darkest fill is `#808080` (384, 6,010), then `#a6a6a6`
/// (498).
const INK_BELOW: u32 = 384;
/// A hair no wider than the rounding of stored numbers is an edge the two
/// rectangles share.
const ROUNDING: f64 = 0.011;
/// How far past the edge two fills of different groups share one group
/// paints, in the fills' own units: more than a device pixel on a screen.
const EDGE_AGAIN: f64 = 1.5;
/// The least overlap, in page points, that puts one operation over another.
const OVER: f64 = 1e-9;
/// An area this near a line, in the fills' own units, can wipe the line's
/// edge in a painter that rounds fills outwards. Measured from every fill
/// (not white) to every later line along its edge, on every page of all
/// forms: 4,356 edges lie 0.01 from the line, the rounding of the stored
/// numbers, 36 lie 0.02 and the next 0.04 (6). 0.02 takes in the rounding
/// and stays below the next gap.
const MEETS: f64 = 0.02;
/// The widest lighter rule lying alone on one darker fill that is no line of
/// the form, in the sheet's own units: an ordinary ruled line. The narrowest
/// white box of any form is a third wider.
const WIDEST_RULE: f64 = 0.72;
/// The page under everything.
const WHITE: [u8; 3] = [255, 255, 255];

/// `[x0, y0, x1, y1]`.
type Bounds = [f64; 4];

#[derive(Clone, Copy, PartialEq)]
struct FillKey {
    colour: [u8; 3],
    matrix: [u64; 6],
}

enum Painted {
    /// An opaque, unstroked, upright rectangle that is not ink: its bounds
    /// in its own frame and on the page.
    Fill {
        key: FillKey,
        local: Bounds,
        page: Bounds,
    },
    /// Anything else whose page bounds are known, with its colour when it is
    /// one opaque fill.
    Other {
        page: Bounds,
        colour: Option<[u8; 3]>,
    },
    /// An operation of unknown extent: no fill is joined across it.
    Everywhere,
}

fn page_bounds(x: f64, y: f64, w: f64, h: f64, m: &[f64; 6], grow: f64) -> Option<Bounds> {
    let corners = [(x, y), (x + w, y), (x, y + h), (x + w, y + h)]
        .map(|(x, y)| (m[0] * x + m[2] * y + m[4], m[1] * x + m[3] * y + m[5]));
    let mut bounds = [
        f64::INFINITY,
        f64::INFINITY,
        f64::NEG_INFINITY,
        f64::NEG_INFINITY,
    ];
    for (x, y) in corners {
        if !x.is_finite() || !y.is_finite() {
            return None;
        }
        bounds = [
            bounds[0].min(x),
            bounds[1].min(y),
            bounds[2].max(x),
            bounds[3].max(y),
        ];
    }
    let grow = grow * scale(m);
    Some([
        bounds[0] - grow,
        bounds[1] - grow,
        bounds[2] + grow,
        bounds[3] + grow,
    ])
}

/// The most a matrix stretches a length.
fn scale(m: &[f64; 6]) -> f64 {
    m[0].hypot(m[1]).max(m[2].hypot(m[3]))
}

/// Page bounds in the frame of the upright matrix `m`.
fn stored_bounds(page: &Bounds, m: &[f64; 6]) -> Bounds {
    let (x0, x1) = ((page[0] - m[4]) / m[0], (page[2] - m[4]) / m[0]);
    let (y0, y1) = ((page[1] - m[5]) / m[3], (page[3] - m[5]) / m[3]);
    [x0.min(x1), y0.min(y1), x0.max(x1), y0.max(y1)]
}

/// The parts of `part` outside `cut`.
fn without(part: &Bounds, cut: &Bounds) -> Vec<Bounds> {
    let lapped = [
        part[0].max(cut[0]),
        part[1].max(cut[1]),
        part[2].min(cut[2]),
        part[3].min(cut[3]),
    ];
    if lapped[2] - lapped[0] <= SAME_EDGE || lapped[3] - lapped[1] <= SAME_EDGE {
        return vec![*part];
    }
    [
        [part[0], part[1], lapped[0], part[3]],
        [lapped[2], part[1], part[2], part[3]],
        [lapped[0], part[1], lapped[2], lapped[1]],
        [lapped[0], lapped[3], lapped[2], part[3]],
    ]
    .into_iter()
    .filter(|rest| rest[2] - rest[0] > SAME_EDGE && rest[3] - rest[1] > SAME_EDGE)
    .collect()
}

fn ink(colour: [u8; 3]) -> bool {
    colour.iter().map(|value| u32::from(*value)).sum::<u32>() < INK_BELOW
}

fn painted(op: &Op) -> Painted {
    match op {
        Op::Rect(rect) => {
            let stroked = paints(&rect.stroke) && rect.stroke_width > 0.0;
            let grow = if stroked { rect.stroke_width } else { 0.0 };
            let Some(page) = page_bounds(rect.x, rect.y, rect.w, rect.h, &rect.matrix, grow) else {
                return Painted::Everywhere;
            };
            let colour = rgb(&rect.fill);
            let m = &rect.matrix;
            let upright = m[1] == 0.0 && m[2] == 0.0 && m[0] != 0.0 && m[3] != 0.0;
            match colour {
                Some(colour)
                    if !ink(colour) && !stroked && upright && rect.w > 0.0 && rect.h > 0.0 =>
                {
                    Painted::Fill {
                        key: FillKey {
                            colour,
                            matrix: m.map(f64::to_bits),
                        },
                        local: [rect.x, rect.y, rect.x + rect.w, rect.y + rect.h],
                        page,
                    }
                }
                // A fill in any other notation is not known to be opaque, and
                // a stroked rectangle paints two colours.
                _ if paints(&rect.fill) && colour.is_none() || stroked => {
                    Painted::Other { page, colour: None }
                }
                _ => Painted::Other { page, colour },
            }
        }
        Op::Image(image) => {
            match page_bounds(image.x, image.y, image.w, image.h, &image.matrix, 0.0) {
                Some(page) => Painted::Other { page, colour: None },
                None => Painted::Everywhere,
            }
        }
        Op::Path(path) => match path_bounds(path) {
            // A path that paints one opaque colour, as a fill or as a stroke.
            Some(page) => Painted::Other {
                page,
                colour: match (paints(&path.fill), paints(&path.stroke)) {
                    (true, false) => rgb(&path.fill),
                    (false, true) => rgb(&path.stroke),
                    _ => None,
                },
            },
            None => Painted::Everywhere,
        },
        _ => Painted::Everywhere,
    }
}

/// The page bounds of a path of absolute moves, lines, curves and closes (a
/// curve lies within its control points). `None` for any other path.
fn path_bounds(path: &PathOp) -> Option<Bounds> {
    let mut numbers: Vec<f64> = Vec::new();
    let mut number = String::new();
    for ch in path.d.chars().chain([' ']) {
        let continues = match ch {
            '0'..='9' | '.' | 'e' | 'E' => true,
            '-' | '+' => number.is_empty() || number.ends_with(['e', 'E']),
            'M' | 'L' | 'C' | 'Z' | ' ' | ',' | '\n' | '\t' => false,
            _ => return None,
        };
        if !continues && !number.is_empty() {
            numbers.push(number.parse().ok()?);
            number.clear();
        }
        if continues || ch == '-' || ch == '+' {
            number.push(ch);
        }
    }
    if numbers.is_empty() || !numbers.len().is_multiple_of(2) {
        return None;
    }
    let m = &path.matrix;
    let mut bounds = [
        f64::INFINITY,
        f64::INFINITY,
        f64::NEG_INFINITY,
        f64::NEG_INFINITY,
    ];
    for point in numbers.as_chunks::<2>().0 {
        let (x, y) = (
            m[0] * point[0] + m[2] * point[1] + m[4],
            m[1] * point[0] + m[3] * point[1] + m[5],
        );
        if !x.is_finite() || !y.is_finite() {
            return None;
        }
        bounds = [
            bounds[0].min(x),
            bounds[1].min(y),
            bounds[2].max(x),
            bounds[3].max(y),
        ];
    }
    // One stroked line reaches half its width past its ends; a corner of a
    // longer outline can reach further.
    let grow = if !(paints(&path.stroke) && path.stroke_width > 0.0) {
        0.0
    } else if numbers.len() == 4 {
        path.stroke_width * scale(m) / 2.0
    } else {
        path.stroke_width * scale(m) * 2.0
    };
    Some([
        bounds[0] - grow,
        bounds[1] - grow,
        bounds[2] + grow,
        bounds[3] + grow,
    ])
}

fn over(a: &Bounds, b: &Bounds) -> bool {
    a[2].min(b[2]) - a[0].max(b[0]) > OVER && a[3].min(b[3]) - a[1].max(b[1]) > OVER
}

/// Two page bounds that overlap, or whose edges run within `reach` of each
/// other (a corner alone meets nothing).
fn meet(a: &Bounds, b: &Bounds, reach: f64) -> bool {
    let across = a[2].min(b[2]) - a[0].max(b[0]);
    let down = a[3].min(b[3]) - a[1].max(b[1]);
    across >= -reach && down >= -reach && (across > OVER || down > OVER)
}

/// Page bounds no wider than a line, `unit` being a sheet unit on the page.
fn slim(page: &Bounds, unit: f64) -> bool {
    (page[2] - page[0]).min(page[3] - page[1]) <= LINE_MAX_PT * unit
}

/// Two rectangles of one frame that share part of an edge or overlap (a
/// shared corner alone joins nothing).
fn touch(a: &Bounds, b: &Bounds) -> bool {
    let across = a[2].min(b[2]) - a[0].max(b[0]);
    let down = a[3].min(b[3]) - a[1].max(b[1]);
    across >= -SAME_EDGE && down >= -SAME_EDGE && (across > SAME_EDGE || down > SAME_EDGE)
}

/// Two rectangles of one frame whose facing edges stand a hair apart.
fn hair_apart(a: &Bounds, b: &Bounds) -> bool {
    let across = a[2].min(b[2]) - a[0].max(b[0]);
    let down = a[3].min(b[3]) - a[1].max(b[1]);
    let hair = |gap: f64| (-HAIR - SAME_EDGE..-SAME_EDGE).contains(&gap);
    hair(across) && down > SAME_EDGE || hair(down) && across > SAME_EDGE
}

fn root(parents: &mut [usize], mut node: usize) -> usize {
    while parents[node] != node {
        parents[node] = parents[parents[node]];
        node = parents[node];
    }
    node
}

/// The sorted edges of `values`, those nearer than `SAME_EDGE` as one (the
/// least of them, a stored number).
fn edges(mut values: Vec<f64>) -> Vec<f64> {
    values.sort_by(f64::total_cmp);
    let mut edges: Vec<f64> = Vec::new();
    for value in values {
        if edges.last().is_none_or(|edge| value - edge > SAME_EDGE) {
            edges.push(value);
        }
    }
    edges
}

fn edge_index(edges: &[f64], value: f64) -> usize {
    edges
        .partition_point(|edge| *edge <= value)
        .saturating_sub(1)
}

/// The largest rectangles inside the area of `pieces`: every rectangle that
/// lies in the area and cannot grow on any side. The area is the union of the
/// pieces and of every hair between them: a gap no wider than `HAIR` with
/// the area on both sides of it, wherever it lies over none of `covered`
/// (what was drawn before, in another colour), and in any case where it is
/// no wider than the rounding of stored numbers. Each rectangle comes with a
/// piece that has its very left and right edges and one that has its very
/// top and bottom edges, where there is one. `None` when a piece is thinner
/// than an edge.
fn largest_rectangles(
    pieces: &[Bounds],
    covered: &[Bounds],
) -> Option<Vec<(Bounds, [Option<usize>; 2])>> {
    let mut reach = [
        f64::INFINITY,
        f64::INFINITY,
        f64::NEG_INFINITY,
        f64::NEG_INFINITY,
    ];
    for piece in pieces {
        reach = [
            reach[0].min(piece[0]),
            reach[1].min(piece[1]),
            reach[2].max(piece[2]),
            reach[3].max(piece[3]),
        ];
    }
    let within = |value: f64, lo: f64, hi: f64| value > lo && value < hi;
    let xs = edges(
        pieces
            .iter()
            .flat_map(|p| [p[0], p[2]])
            .chain(
                covered
                    .iter()
                    .flat_map(|c| [c[0], c[2]])
                    .filter(|x| within(*x, reach[0], reach[2])),
            )
            .collect(),
    );
    let ys = edges(
        pieces
            .iter()
            .flat_map(|p| [p[1], p[3]])
            .chain(
                covered
                    .iter()
                    .flat_map(|c| [c[1], c[3]])
                    .filter(|y| within(*y, reach[1], reach[3])),
            )
            .collect(),
    );
    let (cols, rows) = (xs.len() - 1, ys.len() - 1);
    let mut filled = vec![false; cols * rows];
    let mut spans = Vec::with_capacity(pieces.len());
    for piece in pieces {
        let span = [
            edge_index(&xs, piece[0]),
            edge_index(&ys, piece[1]),
            edge_index(&xs, piece[2]),
            edge_index(&ys, piece[3]),
        ];
        if span[0] >= span[2] || span[1] >= span[3] {
            return None;
        }
        for row in span[1]..span[3] {
            filled[row * cols + span[0]..row * cols + span[2]].fill(true);
        }
        spans.push(span);
    }
    // The hairs: runs of empty cells between two filled ones, across or down.
    let free = |col: usize, row: usize| {
        let cell = [xs[col], ys[row], xs[col + 1], ys[row + 1]];
        !covered.iter().any(|other| {
            cell[2].min(other[2]) - cell[0].max(other[0]) > SAME_EDGE
                && cell[3].min(other[3]) - cell[1].max(other[1]) > SAME_EDGE
        })
    };
    loop {
        let mut grew = false;
        for row in 0..rows {
            let mut col = 0;
            while col < cols {
                if filled[row * cols + col] {
                    col += 1;
                    continue;
                }
                let start = col;
                while col < cols && !filled[row * cols + col] {
                    col += 1;
                }
                let hair = xs[col] - xs[start];
                if start > 0 && col < cols && hair <= HAIR + SAME_EDGE {
                    for cell in start..col {
                        if hair <= ROUNDING || free(cell, row) {
                            filled[row * cols + cell] = true;
                            grew = true;
                        }
                    }
                }
            }
        }
        for col in 0..cols {
            let mut row = 0;
            while row < rows {
                if filled[row * cols + col] {
                    row += 1;
                    continue;
                }
                let start = row;
                while row < rows && !filled[row * cols + col] {
                    row += 1;
                }
                let hair = ys[row] - ys[start];
                if start > 0 && row < rows && hair <= HAIR + SAME_EDGE {
                    for cell in start..row {
                        if hair <= ROUNDING || free(col, cell) {
                            filled[cell * cols + col] = true;
                            grew = true;
                        }
                    }
                }
            }
        }
        if !grew {
            break;
        }
    }
    let mut out = Vec::new();
    let mut heights = vec![0usize; cols];
    let mut found: Vec<[usize; 3]> = Vec::new();
    for row in 0..rows {
        for col in 0..cols {
            heights[col] = if filled[row * cols + col] {
                heights[col] + 1
            } else {
                0
            };
        }
        // Per column: the widest run of columns at least as high, with that height.
        found.clear();
        for col in 0..cols {
            let height = heights[col];
            if height == 0 {
                continue;
            }
            let mut left = col;
            while left > 0 && heights[left - 1] >= height {
                left -= 1;
            }
            let mut right = col;
            while right + 1 < cols && heights[right + 1] >= height {
                right += 1;
            }
            found.push([left, right, height]);
        }
        found.sort_unstable();
        found.dedup();
        for &[left, right, height] in &found {
            let grows_down = row + 1 < rows
                && filled[(row + 1) * cols + left..=(row + 1) * cols + right]
                    .iter()
                    .all(|cell| *cell);
            if grows_down {
                continue;
            }
            let span = [left, row + 1 - height, right + 1, row + 1];
            let same = [
                spans
                    .iter()
                    .position(|piece| piece[0] == span[0] && piece[2] == span[2]),
                spans
                    .iter()
                    .position(|piece| piece[1] == span[1] && piece[3] == span[3]),
            ];
            out.push(([xs[span[0]], ys[span[1]], xs[span[2]], ys[span[3]]], same));
        }
    }
    out.sort_by(|(a, _), (b, _)| {
        a[1].total_cmp(&b[1])
            .then(a[0].total_cmp(&b[0]))
            .then(a[3].total_cmp(&b[3]))
            .then(a[2].total_cmp(&b[2]))
    });
    Some(out)
}

/// Whether a thin rectangle adds nothing to `others`: every square that fits
/// inside it lies inside one of them, so no pixel of any size is inside the
/// thin rectangle alone.
fn adds_nothing(thin: &Bounds, others: &[Bounds]) -> bool {
    let upright = thin[2] - thin[0] < thin[3] - thin[1];
    // Across the thin rectangle, then along it.
    let axes = |bounds: &Bounds| {
        if upright {
            [bounds[0], bounds[2], bounds[1], bounds[3]]
        } else {
            [bounds[1], bounds[3], bounds[0], bounds[2]]
        }
    };
    let [near, far, from, to] = axes(thin);
    let width = far - near;
    // The stretches along it that one other rectangle covers across its
    // whole width.
    let spans: Vec<(f64, f64)> = others
        .iter()
        .map(axes)
        .filter(|other| other[0] <= near + SAME_EDGE && other[1] >= far - SAME_EDGE)
        .map(|other| (other[2], other[3]))
        .collect();
    // Every square of its width, from one end to the other, lies in one
    // stretch.
    let mut at = from;
    loop {
        let reach = spans
            .iter()
            .filter(|(start, _)| *start <= at + SAME_EDGE)
            .map(|(_, end)| *end)
            .fold(f64::NEG_INFINITY, f64::max);
        if reach >= to - SAME_EDGE {
            return true;
        }
        if reach < at + width - SAME_EDGE || reach - width <= at + SAME_EDGE {
            return false;
        }
        at = reach - width;
    }
}

/// Two bounds that overlap by more than an edge.
fn laps(a: &Bounds, b: &Bounds) -> bool {
    a[2].min(b[2]) - a[0].max(b[0]) > SAME_EDGE && a[3].min(b[3]) - a[1].max(b[1]) > SAME_EDGE
}

/// The one darker fill a piece lies on: under the whole of the piece there is
/// that fill and nothing else, but for the piece's own colour (where it shows
/// nothing) and, under a white piece, the bare page. `None` when anything
/// else lies under it: a line, an image, a path, a second colour, or an
/// operation of unknown extent.
fn darker_fill_under(
    painted: &[Painted],
    index: usize,
    key: &FillKey,
    page: &Bounds,
) -> Option<[u8; 3]> {
    let light = |colour: [u8; 3]| colour.iter().map(|value| u32::from(*value)).sum::<u32>();
    let mut rest = vec![*page];
    let mut dark = None;
    for under in painted[..index].iter().rev() {
        match under {
            Painted::Fill {
                key: other,
                page: bounds,
                ..
            } => {
                if !rest.iter().any(|part| laps(part, bounds)) {
                    continue;
                }
                if other.colour != key.colour {
                    if light(other.colour) >= light(key.colour)
                        || dark.is_some_and(|dark| dark != other.colour)
                    {
                        return None;
                    }
                    dark = Some(other.colour);
                }
                rest = rest.iter().flat_map(|part| without(part, bounds)).collect();
            }
            Painted::Other { page: bounds, .. } => {
                if rest.iter().any(|part| laps(part, bounds)) {
                    return None;
                }
            }
            Painted::Everywhere => return None,
        }
        if rest.is_empty() {
            return dark;
        }
    }
    if key.colour == WHITE { dark } else { None }
}

/// The rules that are no lines of the form: a fill no wider than an ordinary
/// ruled line that lies alone on one darker fill (`darker_fill_under`). It
/// stays where it is a piece of something drawn: where a fill of its own
/// colour overlaps it or runs along it, or where it runs inside a line
/// (another colour runs along both of its long sides, longer than twice its
/// width: a line that only crosses it does not).
fn hairlines(painted: &[Painted]) -> Vec<bool> {
    // The rules alone on one darker fill and in no line, and the strips along
    // their long sides.
    let mut alone: Vec<Option<[Bounds; 2]>> = vec![None; painted.len()];
    for (index, piece) in painted.iter().enumerate() {
        let Painted::Fill { key, local, page } = piece else {
            continue;
        };
        let (across, down) = (local[2] - local[0], local[3] - local[1]);
        if across.min(down) > WIDEST_RULE + SAME_EDGE {
            continue;
        }
        let level = page[2] - page[0] >= page[3] - page[1];
        let width = (page[2] - page[0]).min(page[3] - page[1]);
        let runs_along = |bounds: &Bounds, side: &Bounds| {
            let along = if level {
                bounds[2].min(side[2]) - bounds[0].max(side[0])
            } else {
                bounds[3].min(side[3]) - bounds[1].max(side[1])
            };
            laps(bounds, side) && along > 2.0 * width
        };
        let Some(dark) = darker_fill_under(painted, index, key, page) else {
            continue;
        };
        let near = ROUNDING * scale(&key.matrix.map(f64::from_bits));
        let around = [
            page[0] - near,
            page[1] - near,
            page[2] + near,
            page[3] + near,
        ];
        let sides = if !level {
            [
                [around[0], page[1], page[0], page[3]],
                [page[2], page[1], around[2], page[3]],
            ]
        } else {
            [
                [page[0], around[1], page[2], page[1]],
                [page[0], page[3], page[2], around[3]],
            ]
        };
        let in_a_line = sides.iter().all(|side| {
            painted
                .iter()
                .enumerate()
                .filter(|(other, _)| *other != index)
                .any(|(_, other)| match other {
                    Painted::Fill {
                        key: other,
                        page: bounds,
                        ..
                    } => {
                        other.colour != key.colour
                            && other.colour != dark
                            && runs_along(bounds, side)
                    }
                    Painted::Other { page: bounds, .. } => runs_along(bounds, side),
                    Painted::Everywhere => false,
                })
        });
        if !in_a_line {
            alone[index] = Some(sides);
        }
    }
    // Of those, the ones that are no piece of something else of their colour.
    let mut hairline = vec![false; painted.len()];
    for (index, piece) in painted.iter().enumerate() {
        let (Painted::Fill { key, page, .. }, Some(sides)) = (piece, alone[index]) else {
            continue;
        };
        let of_its_colour = painted.iter().enumerate().any(|(other, piece)| {
            other != index
                && alone[other].is_none()
                && matches!(piece, Painted::Fill { key: other, page: bounds, .. }
                    if other.colour == key.colour
                        && (laps(bounds, page) || sides.iter().any(|side| laps(bounds, side))))
        });
        hairline[index] = !of_its_colour;
    }
    hairline
}

/// Joins the touching fills of one page's operations in place: fills of
/// nearly one colour that touch first take one colour (`near_colours_as_one`),
/// the rules that are no lines of the form are left out (`hairlines`), the
/// parts of the other lighter rules that lie in the gaps of an area are left
/// out (`cut_rules_in_gaps`), and every fill reaches a line drawn after it a
/// hair away (`reach_lines`).
pub(super) fn join_fill_areas(ops: &mut Vec<Op>) {
    near_colours_as_one(ops);
    leave_out_hairlines(ops);
    cut_rules_in_gaps(ops);
    reach_lines(ops);
    join_touching_fills(ops);
    // On the joined areas: a rule between two cells of one area lies on it.
    leave_out_hairlines(ops);
}

/// A gap no wider than `HAIR` between two pieces of one fill.
struct Gap {
    colour: [u8; 3],
    /// The axis across the gap: 0 for x, 1 for y.
    across: usize,
    /// The gap, where the two pieces face each other.
    place: Bounds,
    /// The two pieces and the gap, across it.
    band: (f64, f64),
}

/// The parts of the lighter rules that run along a gap no wider than `HAIR`
/// between two pieces of one fill, across the whole width of the rule, where
/// the rule lies within the two pieces and the gap: those parts are not
/// drawn, and the join fills the gap. The rest of each rule stays as stored,
/// but an end left no longer than the rule is wide.
fn cut_rules_in_gaps(ops: &mut Vec<Op>) {
    let painted: Vec<Painted> = ops.iter().map(painted).collect();
    let fills: Vec<(&FillKey, Bounds)> = painted
        .iter()
        .filter_map(|piece| match piece {
            Painted::Fill { key, page, .. } => Some((key, *page)),
            _ => None,
        })
        .collect();
    let light = |colour: [u8; 3]| colour.iter().map(|value| u32::from(*value)).sum::<u32>();
    let mut gaps: Vec<Gap> = Vec::new();
    for (at, (key, a)) in fills.iter().enumerate() {
        let widest = HAIR * scale(&key.matrix.map(f64::from_bits)) + SAME_EDGE;
        for (other, b) in &fills[at + 1..] {
            if other != key {
                continue;
            }
            for across in [0, 1] {
                let along = 1 - across;
                let (from, to) = (a[along].max(b[along]), a[along + 2].min(b[along + 2]));
                if to - from <= SAME_EDGE {
                    continue;
                }
                let (near, far) = if a[across] < b[across] {
                    (a, b)
                } else {
                    (b, a)
                };
                let gap = far[across] - near[across + 2];
                if gap <= SAME_EDGE || gap > widest {
                    continue;
                }
                let mut place = [0.0; 4];
                place[across] = near[across + 2];
                place[across + 2] = far[across];
                place[along] = from;
                place[along + 2] = to;
                gaps.push(Gap {
                    colour: key.colour,
                    across,
                    place,
                    band: (near[across], far[across + 2]),
                });
            }
        }
    }
    if gaps.is_empty() {
        return;
    }
    let mut out: Vec<Op> = Vec::with_capacity(ops.len());
    for (op, piece) in std::mem::take(ops).into_iter().zip(&painted) {
        let Painted::Fill { key, local, page } = piece else {
            out.push(op);
            continue;
        };
        let thin = (local[2] - local[0]).min(local[3] - local[1]);
        if ink(key.colour) || thin > WIDEST_RULE + SAME_EDGE {
            out.push(op);
            continue;
        }
        // Across the rule: the axis of its width.
        let across = if page[2] - page[0] < page[3] - page[1] {
            0
        } else {
            1
        };
        let along = 1 - across;
        let cuts: Vec<Bounds> = gaps
            .iter()
            .filter(|gap| {
                gap.across == across
                    && light(gap.colour) < light(key.colour)
                    && laps(&gap.place, page)
                    && page[across] >= gap.band.0 - SAME_EDGE
                    && page[across + 2] <= gap.band.1 + SAME_EDGE
            })
            .map(|gap| {
                let mut cut = *page;
                cut[along] = gap.place[along].max(page[along]);
                cut[along + 2] = gap.place[along + 2].min(page[along + 2]);
                cut
            })
            .collect();
        if cuts.is_empty() {
            out.push(op);
            continue;
        }
        let Op::Rect(rule) = op else {
            unreachable!("a fill is a rectangle");
        };
        let m = key.matrix.map(f64::from_bits);
        let mut rest = vec![*page];
        for cut in &cuts {
            rest = rest.iter().flat_map(|part| without(part, cut)).collect();
        }
        // An end no longer than the rule is wide is a dot, not a line.
        let width = page[across + 2] - page[across];
        rest.retain(|part| part[along + 2] - part[along] > width + SAME_EDGE);
        for part in rest {
            let [x0, y0, x1, y1] = stored_bounds(&part, &m);
            out.push(Op::Rect(RectOp {
                x: x0,
                y: y0,
                w: x1 - x0,
                h: y1 - y0,
                ..rule.clone()
            }));
        }
    }
    *ops = out;
}

fn leave_out_hairlines(ops: &mut Vec<Op>) {
    let painted: Vec<Painted> = ops.iter().map(painted).collect();
    let hairline = hairlines(&painted);
    if hairline.contains(&true) {
        let mut at = 0;
        ops.retain(|_| {
            at += 1;
            !hairline[at - 1]
        });
    }
}

/// Fills that touch, of one colour or of colours that differ by less than
/// `NEAR_COLOUR` in every channel, are one group. Where a group holds near
/// colours, each of its fills takes the colour that covers most of the
/// group: no edge of two nearly equal greys can show. A fill elsewhere on
/// the page keeps its colour, and white, the page's own colour, never
/// changes.
fn near_colours_as_one(ops: &mut [Op]) {
    let painted: Vec<Painted> = ops.iter().map(painted).collect();
    // The fills that may change colour: white, the page's own colour, never
    // does.
    let fills: Vec<(usize, [u8; 3], Bounds)> = painted
        .iter()
        .enumerate()
        .filter_map(|(at, piece)| match piece {
            Painted::Fill { key, page, .. } if key.colour != WHITE => Some((at, key.colour, *page)),
            _ => None,
        })
        .collect();
    let near = |a: [u8; 3], b: [u8; 3]| {
        a != b && a.iter().zip(&b).all(|(a, b)| a.abs_diff(*b) < NEAR_COLOUR)
    };
    // Fills that touch, of one colour or of near colours, are one group.
    let mut group: Vec<usize> = (0..fills.len()).collect();
    let root = |group: &mut Vec<usize>, mut at: usize| {
        while group[at] != at {
            group[at] = group[group[at]];
            at = group[at];
        }
        at
    };
    let mut any_near = false;
    for (at, (_, a, first)) in fills.iter().enumerate() {
        for (other, (_, b, second)) in fills.iter().enumerate().skip(at + 1) {
            let is_near = near(*a, *b);
            if (a != b && !is_near) || !meet(first, second, SAME_EDGE) {
                continue;
            }
            any_near |= is_near;
            let (from, into) = (root(&mut group, at), root(&mut group, other));
            if from != into {
                group[from] = into;
            }
        }
    }
    if !any_near {
        return;
    }
    // Each group's colours and the area each covers in it.
    let mut areas: Vec<(usize, [u8; 3], f64)> = Vec::new();
    for (at, (_, colour, b)) in fills.iter().enumerate() {
        let of = root(&mut group, at);
        let area = (b[2] - b[0]) * (b[3] - b[1]);
        match areas.iter_mut().find(|(g, c, _)| *g == of && c == colour) {
            Some((_, _, sum)) => *sum += area,
            None => areas.push((of, *colour, area)),
        }
    }
    for (at, (index, colour, _)) in fills.iter().enumerate() {
        let of = root(&mut group, at);
        // The colour that covers most of the group (the lighter on a tie).
        let into = areas
            .iter()
            .filter(|(g, ..)| *g == of)
            .max_by(|a, b| a.2.total_cmp(&b.2).then(a.1.cmp(&b.1)))
            .map(|(_, c, _)| *c)
            .unwrap_or(*colour);
        if into != *colour
            && let Op::Rect(rect) = &mut ops[*index]
        {
            rect.fill = format!("#{:02x}{:02x}{:02x}", into[0], into[1], into[2]);
        }
    }
}

/// Where a fill (not white) stops short of a line of ink drawn after it that
/// runs along one of its edges, with no more than `RIM` of bare page between
/// them, the fill also paints that strip and the near half of the line,
/// along the stretch where the two run side by side: the line is drawn over
/// it, and no bare page shows between them. Nothing drawn before the fill
/// lies in the strip.
fn reach_lines(ops: &mut Vec<Op>) {
    let painted: Vec<Painted> = ops.iter().map(painted).collect();
    let mut strips: Vec<(usize, RectOp)> = Vec::new();
    for (index, piece) in painted.iter().enumerate() {
        let Painted::Fill { key, page, .. } = piece else {
            continue;
        };
        if key.colour == WHITE {
            continue;
        }
        let m = key.matrix.map(f64::from_bits);
        let (unit, rim) = (scale(&m), RIM * scale(&m));
        for (later, other) in painted.iter().enumerate().skip(index + 1) {
            let Painted::Other {
                page: line,
                colour: Some(colour),
            } = other
            else {
                continue;
            };
            if !ink(*colour) || !matches!(ops[later], Op::Rect(_)) || !slim(line, unit) {
                continue;
            }
            let level = line[2] - line[0] > line[3] - line[1];
            let half = (line[2] - line[0]).min(line[3] - line[1]) / 2.0;
            // Along the line and across it: [from, to] and the fill's and the
            // line's facing edges.
            let (from, to) = if level {
                (page[0].max(line[0]), page[2].min(line[2]))
            } else {
                (page[1].max(line[1]), page[3].min(line[3]))
            };
            if to - from <= 2.0 * half {
                continue;
            }
            let (lo, hi) = if level { (1, 3) } else { (0, 2) };
            let (bare, strip) = if line[lo] - page[hi] > SAME_EDGE && line[lo] - page[hi] <= rim {
                ((page[hi], line[lo]), (page[hi], line[lo] + half))
            } else if page[lo] - line[hi] > SAME_EDGE && page[lo] - line[hi] <= rim {
                ((line[hi], page[lo]), (line[hi] - half, page[lo]))
            } else {
                continue;
            };
            let place = |across: (f64, f64)| {
                if level {
                    [from, across.0, to, across.1]
                } else {
                    [across.0, from, across.1, to]
                }
            };
            let (bare, strip) = (place(bare), place(strip));
            let hidden = painted[..later].iter().enumerate().any(|(at, other)| {
                at != index
                    && match other {
                        Painted::Fill {
                            key: other,
                            page: bounds,
                            ..
                        } => at < index && other.colour != key.colour && laps(bounds, &bare),
                        Painted::Other { page: bounds, .. } => at < index && laps(bounds, &bare),
                        Painted::Everywhere => {
                            at < index && !matches!(ops[at], Op::Clip(_) | Op::PopClip)
                        }
                    }
            });
            if hidden {
                continue;
            }
            let Op::Rect(fill) = &ops[index] else {
                unreachable!("a fill is a rectangle");
            };
            let [x0, y0, x1, y1] = stored_bounds(&strip, &m);
            strips.push((
                index,
                RectOp {
                    x: x0,
                    y: y0,
                    w: x1 - x0,
                    h: y1 - y0,
                    ..fill.clone()
                },
            ));
        }
    }
    if strips.is_empty() {
        return;
    }
    let mut out = Vec::with_capacity(ops.len() + strips.len());
    let mut next = strips.into_iter().peekable();
    for (index, op) in std::mem::take(ops).into_iter().enumerate() {
        out.push(op);
        while let Some((_, strip)) = next.next_if(|(at, _)| *at == index) {
            out.push(Op::Rect(strip));
        }
    }
    *ops = out;
}

fn join_touching_fills(ops: &mut Vec<Op>) {
    let painted: Vec<Painted> = ops.iter().map(painted).collect();
    let mut joined_at: Vec<Option<Vec<RectOp>>> = vec![None; ops.len()];
    let mut dropped = vec![false; ops.len()];
    let mut any = false;
    let mut start = 0;
    while start < ops.len() {
        let end = (start..ops.len())
            .find(|&index| matches!(painted[index], Painted::Everywhere))
            .unwrap_or(ops.len());
        any |= join_run(ops, &painted, start..end, &mut joined_at, &mut dropped);
        start = end + 1;
    }
    if !any {
        return;
    }
    let mut joined = Vec::with_capacity(ops.len());
    for (index, op) in std::mem::take(ops).into_iter().enumerate() {
        if let Some(rects) = joined_at[index].take() {
            joined.extend(rects.into_iter().map(Op::Rect));
        } else if !dropped[index] {
            joined.push(op);
        }
    }
    *ops = joined;
}

fn join_run(
    ops: &[Op],
    painted: &[Painted],
    run: std::ops::Range<usize>,
    joined_at: &mut [Option<Vec<RectOp>>],
    dropped: &mut [bool],
) -> bool {
    let mut by_key: Vec<(FillKey, Vec<usize>)> = Vec::new();
    for index in run {
        if let Painted::Fill { key, .. } = &painted[index] {
            match by_key.iter_mut().find(|(other, _)| other == key) {
                Some((_, members)) => members.push(index),
                None => by_key.push((*key, vec![index])),
            }
        }
    }
    let local = |index: usize| match &painted[index] {
        Painted::Fill { local, .. } => *local,
        _ => unreachable!("a fill"),
    };
    let page = |index: usize| match &painted[index] {
        Painted::Fill { page, .. } => *page,
        _ => unreachable!("a fill"),
    };
    let mut any = false;
    let mut member = vec![false; ops.len()];
    // Per operation: the group its fill is drawn with.
    let mut group_of = vec![usize::MAX; ops.len()];
    for (key, fills) in &by_key {
        if fills.len() < 2 {
            continue;
        }
        let m = key.matrix.map(f64::from_bits);
        let unit = scale(&m);
        // The fills that touch or stand a hair apart, directly or through
        // others; each such pair with the hair between them, if any.
        let mut order: Vec<usize> = (0..fills.len()).collect();
        order.sort_by(|a, b| local(fills[*a])[0].total_cmp(&local(fills[*b])[0]));
        let mut parents: Vec<usize> = (0..fills.len()).collect();
        let mut pairs: Vec<(usize, usize)> = Vec::new();
        for (at, &a) in order.iter().enumerate() {
            let bounds = local(fills[a]);
            for &b in &order[at + 1..] {
                let other = local(fills[b]);
                if other[0] > bounds[2] + HAIR {
                    break;
                }
                if touch(&bounds, &other) || hair_apart(&bounds, &other) {
                    pairs.push((fills[a], fills[b]));
                    let (a, b) = (root(&mut parents, a), root(&mut parents, b));
                    parents[a.max(b)] = a.min(b);
                }
            }
        }
        let mut areas: Vec<Vec<usize>> = vec![Vec::new(); fills.len()];
        for (at, &fill) in fills.iter().enumerate() {
            let area = root(&mut parents, at);
            areas[area].push(fill);
        }
        // The groups of fills drawn together, each at the place of one of
        // its fills.
        let mut groups: Vec<(usize, Vec<usize>)> = Vec::new();
        for area in areas.iter().filter(|area| area.len() > 1) {
            for &index in area {
                member[index] = true;
            }
            // Something of another colour drawn between `from` and `to` that
            // keeps the fill `of` from being drawn `earlier` (at `from`) or
            // later (at `to`): it lies over or under the fill, or the two
            // are a line and the rectangle of an area that meet, and the
            // line would come to be drawn before the area.
            let between = |from: usize, to: usize, of: usize, earlier: bool| {
                let bounds = page(of);
                let line = slim(&bounds, unit);
                let meets = |other: &Bounds| {
                    meet(other, &bounds, MEETS * unit)
                        && if earlier {
                            line && !slim(other, unit)
                        } else {
                            !line && slim(other, unit)
                        }
                };
                (from + 1..to).any(|index| {
                    !member[index]
                        && match &painted[index] {
                            Painted::Fill {
                                key: other, page, ..
                            } => other.colour != key.colour && (over(page, &bounds) || meets(page)),
                            Painted::Other { page, colour } => {
                                *colour != Some(key.colour)
                                    && (over(page, &bounds)
                                        || colour.is_some()
                                            && matches!(ops[index], Op::Rect(_))
                                            && meets(page))
                            }
                            Painted::Everywhere => true,
                        }
                })
            };
            // Drawn with the first of them: each fill joins the group before
            // it unless something drawn since that group began lies over or
            // under it. Drawn with the last of them: the same from the end.
            // The order that keeps more fills together is taken.
            let mut early: Vec<(usize, Vec<usize>)> = Vec::new();
            for &fill in area {
                match early.last_mut() {
                    Some((first, fills)) if !between(*first, fill, fill, true) => {
                        fills.push(fill);
                    }
                    _ => early.push((fill, vec![fill])),
                }
            }
            let mut late: Vec<(usize, Vec<usize>)> = Vec::new();
            for &fill in area.iter().rev() {
                match late.last_mut() {
                    Some((last, fills)) if !between(fill, *last, fill, false) => {
                        fills.push(fill);
                    }
                    _ => late.push((fill, vec![fill])),
                }
            }
            for (_, fills) in &mut late {
                fills.reverse();
            }
            for &index in area {
                member[index] = false;
            }
            for group in if early.len() <= late.len() {
                early
            } else {
                late
            } {
                for &fill in &group.1 {
                    group_of[fill] = groups.len();
                }
                groups.push(group);
            }
        }
        // What each group paints besides its fills, so that the edge two
        // fills of different groups share lies inside one rectangle. Where
        // the two meet along more than a line's width, the earlier group
        // also paints under the edge of the later fill, which is drawn over
        // that in its own place. Where they meet along less (a line that
        // ends at an area), the later group paints the edge of the earlier
        // fill again.
        let mut more: Vec<Vec<Bounds>> = vec![Vec::new(); groups.len()];
        // In the fills' frame: what another colour paints, by place.
        let others: Vec<(usize, Bounds)> = painted
            .iter()
            .enumerate()
            .filter_map(|(index, other)| match other {
                Painted::Fill {
                    key: other, page, ..
                } if other.colour != key.colour => Some((index, stored_bounds(page, &m))),
                Painted::Other { page, colour } if *colour != Some(key.colour) => {
                    Some((index, stored_bounds(page, &m)))
                }
                _ => None,
            })
            .collect();
        for &(a, b) in &pairs {
            let (first, second) = (group_of[a], group_of[b]);
            if first == second {
                continue;
            }
            let (early, late) = if groups[first].0 <= groups[second].0 {
                (a, b)
            } else {
                (b, a)
            };
            let (from, place) = (groups[group_of[early]].0, groups[group_of[late]].0);
            let (edge, by) = (local(early), local(late));
            let across = edge[2].min(by[2]) - edge[0].max(by[0]);
            let down = edge[3].min(by[3]) - edge[1].max(by[1]);
            if across.max(down) > LINE_MAX_PT {
                let under = if across >= down {
                    [
                        edge[0].max(by[0]),
                        by[1].max(edge[1] - EDGE_AGAIN),
                        edge[2].min(by[2]),
                        by[3].min(edge[3] + EDGE_AGAIN),
                    ]
                } else {
                    [
                        by[0].max(edge[0] - EDGE_AGAIN),
                        edge[1].max(by[1]),
                        by[2].min(edge[2] + EDGE_AGAIN),
                        edge[3].min(by[3]),
                    ]
                };
                if under[2] - under[0] > SAME_EDGE && under[3] - under[1] > SAME_EDGE {
                    more[group_of[early]].push(under);
                }
                continue;
            }
            let again = [
                edge[0].max(by[0] - EDGE_AGAIN),
                edge[1].max(by[1] - EDGE_AGAIN),
                edge[2].min(by[2] + EDGE_AGAIN),
                edge[3].min(by[3] + EDGE_AGAIN),
            ];
            if again[2] - again[0] <= SAME_EDGE || again[3] - again[1] <= SAME_EDGE {
                continue;
            }
            // Never over anything of another colour drawn since the earlier fill.
            let mut parts = vec![again];
            for (_, cut) in others
                .iter()
                .filter(|(index, _)| *index > from && *index < place)
            {
                parts = parts.iter().flat_map(|part| without(part, cut)).collect();
            }
            more[group_of[late]].extend(parts);
        }
        for ((place, fills), more) in groups.iter().zip(more) {
            if fills.len() + more.len() < 2 {
                continue;
            }
            let mut pieces: Vec<Bounds> = fills.iter().map(|&fill| local(fill)).collect();
            pieces.extend(more);
            // A hair of the area lies over nothing of another colour drawn
            // before the group's place.
            let covered: Vec<Bounds> = others
                .iter()
                .filter(|(index, _)| index < place)
                .map(|(_, bounds)| *bounds)
                .collect();
            let Some(mut rectangles) = largest_rectangles(&pieces, &covered) else {
                continue;
            };
            // A rectangle no wider than a line that adds nothing to the
            // others is left out, the thinnest first.
            let width = |bounds: &Bounds| (bounds[2] - bounds[0]).min(bounds[3] - bounds[1]);
            let mut thin: Vec<usize> = (0..rectangles.len())
                .filter(|&at| width(&rectangles[at].0) <= LINE_MAX_PT)
                .collect();
            thin.sort_by(|a, b| width(&rectangles[*a].0).total_cmp(&width(&rectangles[*b].0)));
            let mut kept = vec![true; rectangles.len()];
            for at in thin {
                let others: Vec<Bounds> = (0..rectangles.len())
                    .filter(|&other| other != at && kept[other])
                    .map(|other| rectangles[other].0)
                    .collect();
                kept[at] = !adds_nothing(&rectangles[at].0, &others);
            }
            let mut at = 0;
            rectangles.retain(|_| {
                at += 1;
                kept[at - 1]
            });
            let Op::Rect(first) = &ops[fills[0]] else {
                unreachable!("a fill is a rectangle");
            };
            // The stored numbers of a fill with the same two edges, so a
            // width or height is never a difference of rounded sums.
            let stored = |same: Option<usize>| {
                same.filter(|piece| *piece < fills.len())
                    .map(|piece| match &ops[fills[piece]] {
                        Op::Rect(stored) => stored,
                        _ => unreachable!("a fill is a rectangle"),
                    })
            };
            let rects = rectangles
                .into_iter()
                .map(|(bounds, [across, down])| {
                    let (x, w) = stored(across)
                        .map_or((bounds[0], bounds[2] - bounds[0]), |piece| {
                            (piece.x, piece.w)
                        });
                    let (y, h) = stored(down).map_or((bounds[1], bounds[3] - bounds[1]), |piece| {
                        (piece.y, piece.h)
                    });
                    RectOp {
                        x,
                        y,
                        w,
                        h,
                        ..first.clone()
                    }
                })
                .collect();
            for &fill in fills {
                dropped[fill] = true;
            }
            joined_at[*place] = Some(rects);
            any = true;
        }
        for (_, fills) in &groups {
            for &fill in fills {
                group_of[fill] = usize::MAX;
            }
        }
    }
    any
}

#[cfg(test)]
mod form_tests;

#[cfg(test)]
mod tests {
    use super::*;

    const UPRIGHT: [f64; 6] = [0.5, 0.0, 0.0, 0.5, 10.0, 20.0];

    fn fill(colour: &str, x: f64, y: f64, w: f64, h: f64) -> Op {
        Op::Rect(RectOp {
            x,
            y,
            w,
            h,
            fill: colour.to_owned(),
            stroke: String::new(),
            stroke_width: 0.0,
            matrix: UPRIGHT,
        })
    }

    /// The fill on top at a point, by the rectangles alone.
    fn on_top(ops: &[Op], x: f64, y: f64) -> Option<&str> {
        ops.iter().rev().find_map(|op| match op {
            Op::Rect(r) if x > r.x && x < r.x + r.w && y > r.y && y < r.y + r.h => {
                Some(r.fill.as_str())
            }
            _ => None,
        })
    }

    /// The same fill is on top before and after, at every point of a grid
    /// that lies on no edge.
    fn assert_same_on_top(before: &[Op], after: &[Op]) {
        for xi in -4..200 {
            for yi in -4..140 {
                let (x, y) = (f64::from(xi) * 0.25 + 0.137, f64::from(yi) * 0.25 + 0.119);
                assert_eq!(on_top(before, x, y), on_top(after, x, y), "({x}, {y})");
            }
        }
    }

    /// The point lies inside one rectangle of the fill, not on an edge.
    fn inside_one(ops: &[Op], colour: &str, x: f64, y: f64) -> bool {
        ops.iter().any(|op| match op {
            Op::Rect(r) => {
                r.fill == colour
                    && x > r.x + 0.01
                    && x < r.x + r.w - 0.01
                    && y > r.y + 0.01
                    && y < r.y + r.h - 0.01
            }
            _ => false,
        })
    }

    fn rects(ops: &[Op]) -> Vec<(&str, [f64; 4])> {
        ops.iter()
            .map(|op| match op {
                Op::Rect(rect) => (rect.fill.as_str(), [rect.x, rect.y, rect.w, rect.h]),
                _ => panic!("a rectangle"),
            })
            .collect()
    }

    #[test]
    fn stacked_pieces_of_one_fill_paint_as_one_rectangle_with_the_stored_outer_edges() {
        // 1602Q item 14, the decimal cell: four stacked pieces and the two
        // narrower ones inside them.
        let mut ops = vec![
            fill("#a6a6a6", 549.34, 334.85, 14.52, 0.12),
            fill("#a6a6a6", 549.34, 334.97, 14.52, 10.32),
            fill("#a6a6a6", 554.50, 334.97, 4.20, 10.32),
            fill("#a6a6a6", 549.34, 345.29, 14.52, 0.48),
            fill("#a6a6a6", 549.34, 345.77, 14.52, 7.32),
            fill("#a6a6a6", 554.50, 345.77, 4.20, 7.32),
        ];
        join_fill_areas(&mut ops);
        let joined = rects(&ops);
        assert_eq!(joined.len(), 1, "{joined:?}");
        let (colour, [x, y, w, h]) = joined[0];
        assert_eq!(colour, "#a6a6a6");
        assert_eq!((x, y), (549.34, 334.85));
        assert!(
            (x + w - 563.86).abs() < 1e-9 && (y + h - 353.09).abs() < 1e-9,
            "{joined:?}"
        );
    }

    #[test]
    fn an_area_that_is_no_rectangle_paints_as_overlapping_rectangles_that_cover_every_shared_edge()
    {
        // An L: a tall piece with a wide piece at its foot.
        let mut ops = vec![
            fill("#d9d9d9", 0.0, 0.0, 10.0, 30.0),
            fill("#d9d9d9", 10.0, 20.0, 30.0, 10.0),
        ];
        join_fill_areas(&mut ops);
        assert_eq!(
            rects(&ops),
            vec![
                ("#d9d9d9", [0.0, 0.0, 10.0, 30.0]),
                ("#d9d9d9", [0.0, 20.0, 40.0, 10.0]),
            ]
        );
    }

    #[test]
    fn pieces_that_meet_at_a_corner_only_or_do_not_meet_stay_as_stored() {
        let stored = vec![
            fill("#d9d9d9", 0.0, 0.0, 10.0, 10.0),
            fill("#d9d9d9", 10.0, 10.0, 10.0, 10.0),
            fill("#d9d9d9", 40.0, 0.0, 10.0, 10.0),
        ];
        let mut ops = stored.clone();
        join_fill_areas(&mut ops);
        assert!(ops == stored);
    }

    #[test]
    fn fills_of_different_colours_and_pieces_of_ink_stay_as_stored() {
        // Black line pieces end to end, and the dark grey of a tick box.
        let stored = vec![
            fill("#d9d9d9", 0.0, 0.0, 10.0, 10.0),
            fill("#a6a6a6", 10.0, 0.0, 10.0, 10.0),
            fill("#000000", 0.0, 10.0, 10.0, 0.5),
            fill("#000000", 10.0, 10.0, 10.0, 0.5),
            fill("#404040", 0.0, 12.0, 10.0, 0.36),
            fill("#404040", 10.0, 12.0, 10.0, 0.36),
            fill("#404040", 10.0, 12.0, 0.36, 8.0),
        ];
        let mut ops = stored.clone();
        join_fill_areas(&mut ops);
        assert!(ops == stored);
    }

    #[test]
    fn a_fill_not_known_to_be_opaque_or_with_a_stroke_stays_as_stored() {
        let mut stroked = fill("#d9d9d9", 10.0, 0.0, 10.0, 10.0);
        if let Op::Rect(rect) = &mut stroked {
            rect.stroke = "#000000".to_owned();
            rect.stroke_width = 0.5;
        }
        let stored = vec![
            fill("rgba(0,0,0,0.5)", 0.0, 0.0, 10.0, 10.0),
            fill("rgba(0,0,0,0.5)", 10.0, 0.0, 10.0, 10.0),
            fill("#d9d9d9", 0.0, 20.0, 10.0, 10.0),
            stroked,
        ];
        let mut ops = stored.clone();
        join_fill_areas(&mut ops);
        assert!(ops == stored);
    }

    #[test]
    fn a_box_drawn_between_two_pieces_stays_over_the_first_and_under_the_second() {
        // Grey, a white box over part of it, then a grey piece over part of
        // the white box: neither grey can be drawn with the other, so the
        // first one also paints under the edge of the later one, which
        // stays as stored in its own place.
        let stored = vec![
            fill("#d9d9d9", 0.0, 0.0, 10.0, 10.0),
            fill("#ffffff", 5.0, 2.0, 10.0, 6.0),
            fill("#d9d9d9", 10.0, 0.0, 10.0, 10.0),
        ];
        let mut ops = stored.clone();
        join_fill_areas(&mut ops);
        assert_same_on_top(&stored, &ops);
        assert_eq!(
            rects(&ops),
            vec![
                ("#d9d9d9", [0.0, 0.0, 10.0 + EDGE_AGAIN, 10.0]),
                ("#ffffff", [5.0, 2.0, 10.0, 6.0]),
                ("#d9d9d9", [10.0, 0.0, 10.0, 10.0]),
            ]
        );
        assert!(inside_one(&ops, "#d9d9d9", 10.0, 1.0) && inside_one(&ops, "#d9d9d9", 10.0, 9.0));

        // The white box lies over the first piece only: the second piece is
        // drawn with the first.
        let stored = vec![
            fill("#d9d9d9", 0.0, 0.0, 10.0, 10.0),
            fill("#ffffff", 2.0, 2.0, 6.0, 6.0),
            fill("#d9d9d9", 10.0, 0.0, 10.0, 10.0),
        ];
        let mut ops = stored.clone();
        join_fill_areas(&mut ops);
        assert_eq!(
            rects(&ops),
            vec![
                ("#d9d9d9", [0.0, 0.0, 20.0, 10.0]),
                ("#ffffff", [2.0, 2.0, 6.0, 6.0]),
            ]
        );

        // The white box lies under the second piece only: the first piece
        // is drawn with the second.
        let stored = vec![
            fill("#d9d9d9", 0.0, 0.0, 10.0, 10.0),
            fill("#ffffff", 12.0, 2.0, 20.0, 6.0),
            fill("#d9d9d9", 10.0, 0.0, 10.0, 10.0),
        ];
        let mut ops = stored.clone();
        join_fill_areas(&mut ops);
        assert_eq!(
            rects(&ops),
            vec![
                ("#ffffff", [12.0, 2.0, 20.0, 6.0]),
                ("#d9d9d9", [0.0, 0.0, 20.0, 10.0]),
            ]
        );
    }

    #[test]
    fn a_hair_between_two_pieces_with_nothing_drawn_in_it_belongs_to_their_area() {
        // 0619E, a decimal cell: the lower piece begins 0.12 under the piece
        // above it.
        let mut ops = vec![
            fill("#a6a6a6", 550.78, 387.05, 13.92, 10.32),
            fill("#a6a6a6", 550.78, 397.37, 13.92, 0.48),
            fill("#a6a6a6", 550.78, 397.97, 13.92, 6.84),
        ];
        join_fill_areas(&mut ops);
        let joined = rects(&ops);
        assert_eq!(joined.len(), 1, "{joined:?}");
        let (_, [x, y, w, h]) = joined[0];
        assert_eq!((x, y, w), (550.78, 387.05, 13.92));
        assert!((y + h - 404.81).abs() < 1e-9, "{joined:?}");
    }

    #[test]
    fn a_gap_as_wide_as_an_ordinary_ruled_line_belongs_to_the_area() {
        let mut ops = vec![
            fill("#d9d9d9", 0.0, 0.0, 20.0, 10.0),
            fill("#d9d9d9", 0.0, 10.72, 20.0, 10.0),
        ];
        join_fill_areas(&mut ops);
        let joined = rects(&ops);
        assert_eq!(joined.len(), 1, "{joined:?}");
        let (_, [x, y, w, h]) = joined[0];
        assert_eq!((x, y, w), (0.0, 0.0, 20.0));
        assert!((h - 20.72).abs() < 1e-9, "{joined:?}");
    }

    #[test]
    fn a_channel_wider_than_an_ordinary_ruled_line_stays_as_stored() {
        let stored = vec![
            fill("#d9d9d9", 0.0, 0.0, 20.0, 10.0),
            fill("#d9d9d9", 0.0, 10.96, 20.0, 10.0),
        ];
        let mut ops = stored.clone();
        join_fill_areas(&mut ops);
        assert!(ops == stored, "{:?}", rects(&ops));
    }

    #[test]
    fn a_white_rule_in_the_gap_between_two_pieces_of_one_grey_is_not_drawn() {
        // 2000-DST, item 5: a white rule 0.48 wide lies in the gap between the
        // two grey pieces of the cell, and runs on over a white box and across
        // the line drawn after it.
        let mut ops = vec![
            fill("#d9d9d9", 572.0, 145.24, 13.08, 9.24),
            fill("#d9d9d9", 572.0, 154.96, 13.08, 5.76),
            fill("#ffffff", 520.0, 145.24, 51.52, 15.72),
            fill("#ffffff", 516.0, 154.48, 69.08, 0.48),
            fill("#000000", 571.52, 145.24, 0.48, 15.72),
        ];
        join_fill_areas(&mut ops);
        // The rule stays where it lies on the white box and the line.
        let joined = rects(&ops);
        assert_eq!(joined.len(), 4, "{joined:?}");
        let (colour, [x, y, w, h]) = joined[0];
        assert_eq!((colour, x, y, w), ("#d9d9d9", 572.0, 145.24, 13.08));
        assert!((y + h - 160.72).abs() < 1e-9, "{joined:?}");
        assert_eq!(joined[1], ("#ffffff", [520.0, 145.24, 51.52, 15.72]));
        let (colour, [x, y, w, h]) = joined[2];
        assert_eq!((colour, x, y), ("#ffffff", 516.0, 154.48));
        assert!(
            (h - 0.48).abs() < 1e-9 && (x + w - 572.0).abs() < 1e-9,
            "{joined:?}"
        );
        assert_eq!(joined[3], ("#000000", [571.52, 145.24, 0.48, 15.72]));
    }

    #[test]
    fn a_fill_reaches_a_line_drawn_after_it_over_a_bare_strip_no_wider_than_a_rim() {
        // The grey stops 0.12 short of the frame line drawn after it.
        let mut ops = vec![
            fill("#d9d9d9", 10.12, 0.0, 40.0, 20.0),
            fill("#000000", 9.52, 0.0, 0.48, 20.0),
        ];
        join_fill_areas(&mut ops);
        let joined = rects(&ops);
        assert_eq!(joined.len(), 2, "{joined:?}");
        let (colour, [x, y, w, h]) = joined[0];
        assert_eq!((colour, y, h), ("#d9d9d9", 0.0, 20.0));
        assert!(
            (x - 9.76).abs() < 1e-9 && (x + w - 50.12).abs() < 1e-9,
            "{joined:?}"
        );
        assert_eq!(joined[1], ("#000000", [9.52, 0.0, 0.48, 20.0]));
        // A wider strip, a line drawn before the fill, and a white fill stay.
        for stored in [
            vec![
                fill("#d9d9d9", 10.4, 0.0, 40.0, 20.0),
                fill("#000000", 9.52, 0.0, 0.48, 20.0),
            ],
            vec![
                fill("#000000", 9.52, 0.0, 0.48, 20.0),
                fill("#d9d9d9", 10.12, 0.0, 40.0, 20.0),
            ],
            vec![
                fill("#ffffff", 10.12, 0.0, 40.0, 20.0),
                fill("#000000", 9.52, 0.0, 0.48, 20.0),
            ],
        ] {
            let mut ops = stored.clone();
            join_fill_areas(&mut ops);
            assert!(ops == stored, "{:?}", rects(&ops));
        }
    }

    #[test]
    fn touching_fills_of_nearly_one_colour_print_in_the_colour_of_the_larger() {
        // 1600WP: a #c0c0c0 cell beside the #bfbfbf panel.
        let mut ops = vec![
            fill("#bfbfbf", 0.0, 0.0, 40.0, 20.0),
            fill("#c0c0c0", 40.0, 0.0, 8.0, 20.0),
            fill("#c8c8c8", 100.0, 0.0, 8.0, 20.0),
        ];
        join_fill_areas(&mut ops);
        assert_eq!(
            rects(&ops),
            vec![
                ("#bfbfbf", [0.0, 0.0, 48.0, 20.0]),
                ("#c8c8c8", [100.0, 0.0, 8.0, 20.0]),
            ]
        );
    }

    #[test]
    fn a_line_drawn_after_the_fills_stays_over_the_hair_it_lies_in() {
        let mut ops = vec![
            fill("#d9d9d9", 0.0, 0.0, 20.0, 10.0),
            fill("#d9d9d9", 0.0, 10.24, 20.0, 10.0),
            fill("#000000", 0.0, 10.0, 20.0, 0.24),
        ];
        join_fill_areas(&mut ops);
        let joined = rects(&ops);
        assert_eq!(joined.len(), 2, "{joined:?}");
        let (colour, [x, y, w, h]) = joined[0];
        assert_eq!((colour, x, y, w), ("#d9d9d9", 0.0, 0.0, 20.0));
        assert!((h - 20.24).abs() < 1e-9, "{joined:?}");
        assert_eq!(joined[1], ("#000000", [0.0, 10.0, 20.0, 0.24]));
    }

    #[test]
    fn a_hair_covers_nothing_that_was_drawn_before_it() {
        // A white box drawn first shows through the hair between two pieces:
        // the hair is filled on both sides of the box and not over it.
        let mut ops = vec![
            fill("#ffffff", 8.0, 9.0, 4.0, 2.0),
            fill("#d9d9d9", 0.0, 0.0, 20.0, 10.0),
            fill("#d9d9d9", 0.0, 10.1, 20.0, 10.0),
        ];
        join_fill_areas(&mut ops);
        let grey: Vec<[f64; 4]> = rects(&ops)
            .into_iter()
            .filter(|(colour, _)| *colour == "#d9d9d9")
            .map(|(_, rect)| rect)
            .collect();
        let covers = |x: f64, y: f64| {
            grey.iter()
                .any(|[rx, ry, w, h]| x > *rx && x < rx + w && y > *ry && y < ry + h)
        };
        assert!(covers(4.0, 10.05) && covers(15.0, 10.05), "{grey:?}");
        assert!(!covers(10.0, 10.05), "{grey:?}");
        assert!(covers(4.0, 5.0) && covers(15.0, 15.0), "{grey:?}");
    }

    #[test]
    fn fills_are_joined_past_a_path_or_an_image_that_lies_elsewhere() {
        let path = Op::Path(PathOp {
            d: "M100 100L120 110C121 111 122 112 123 113Z".to_owned(),
            fill: "none".to_owned(),
            stroke: "#d9d9d9".to_owned(),
            stroke_width: 0.48,
            fill_rule: String::new(),
            matrix: UPRIGHT,
        });
        let mut ops = vec![
            fill("#d9d9d9", 0.0, 0.0, 10.0, 10.0),
            path.clone(),
            fill("#d9d9d9", 10.0, 0.0, 10.0, 10.0),
        ];
        join_fill_areas(&mut ops);
        assert_eq!(ops.len(), 2);
        assert!(ops[1] == path);

        // A path over the second piece and a box on the first: the path
        // stays between them, and the first piece reaches under the second.
        let across = Op::Path(PathOp {
            d: "M12 2L18 8".to_owned(),
            fill: "none".to_owned(),
            stroke: "#000000".to_owned(),
            stroke_width: 0.48,
            fill_rule: String::new(),
            matrix: UPRIGHT,
        });
        let stored = vec![
            fill("#d9d9d9", 0.0, 0.0, 10.0, 10.0),
            fill("#ffffff", 2.0, 2.0, 6.0, 6.0),
            across.clone(),
            fill("#d9d9d9", 10.0, 0.0, 10.0, 10.0),
            fill("#ffffff", 12.0, 2.0, 6.0, 6.0),
        ];
        let mut ops = stored.clone();
        join_fill_areas(&mut ops);
        assert!(ops[0] == fill("#d9d9d9", 0.0, 0.0, 10.0 + EDGE_AGAIN, 10.0));
        assert!(ops[1..] == stored[1..]);
        let rectangles: Vec<Op> = ops
            .iter()
            .filter(|op| matches!(op, Op::Rect(_)))
            .cloned()
            .collect();
        let before: Vec<Op> = stored
            .iter()
            .filter(|op| matches!(op, Op::Rect(_)))
            .cloned()
            .collect();
        assert_same_on_top(&before, &rectangles);
        assert!(inside_one(&ops, "#d9d9d9", 10.0, 5.0));
    }

    #[test]
    fn a_piece_that_cannot_change_place_has_the_edge_it_shares_painted_under_it() {
        // Grey with a white box on it, a black line along its foot, then a
        // grey piece over that line: the first cannot be drawn after the
        // box, the last cannot be drawn before the line. The first one also
        // paints under the last, so nothing shows between them; the box,
        // the line and the last piece stay as stored.
        let stored = vec![
            fill("#d9d9d9", 0.0, 0.0, 40.0, 10.0),
            fill("#ffffff", 12.0, 4.0, 4.0, 5.5),
            fill("#000000", 0.0, 10.0, 40.0, 0.48),
            fill("#d9d9d9", 10.0, 10.0, 12.0, 0.48),
        ];
        let mut ops = stored.clone();
        join_fill_areas(&mut ops);
        assert_same_on_top(&stored, &ops);
        assert_eq!(
            rects(&ops),
            vec![
                ("#d9d9d9", [0.0, 0.0, 40.0, 10.0]),
                ("#d9d9d9", [10.0, 0.0, 12.0, 10.48]),
                ("#ffffff", [12.0, 4.0, 4.0, 5.5]),
                ("#000000", [0.0, 10.0, 40.0, 0.48]),
                ("#d9d9d9", [10.0, 10.0, 12.0, 0.48]),
            ]
        );
    }

    #[test]
    fn a_line_that_ends_at_an_area_drawn_before_it_paints_the_edge_of_that_area_again() {
        // A grey cell under a black line, a white cell beside it, and under
        // the white cell a grey rule that ends at the grey cell. The grey
        // cell stays before the line along it and the rule stays after the
        // white cell along it: the rule reaches into the grey cell.
        let stored = vec![
            fill("#d9d9d9", 0.0, 1.0, 20.0, 10.0),
            fill("#ffffff", 20.0, 1.0, 60.0, 9.52),
            fill("#000000", 0.0, 0.52, 80.0, 0.48),
            fill("#d9d9d9", 20.0, 10.52, 60.0, 0.48),
        ];
        let mut ops = stored.clone();
        join_fill_areas(&mut ops);
        assert_same_on_top(&stored, &ops);
        assert!(ops[..3] == stored[..3], "{:?}", rects(&ops));
        assert!(inside_one(&ops[3..], "#d9d9d9", 20.0, 10.76));
        for op in &ops[3..] {
            let Op::Rect(rect) = op else {
                panic!("a rectangle")
            };
            assert!(rect.w.min(rect.h) <= LINE_MAX_PT, "{:?}", rects(&ops));
        }
    }

    #[test]
    fn a_line_stays_after_the_area_of_another_colour_it_runs_along() {
        // A grey cell under a black line, a white cell under the grey one,
        // and a grey rule along the foot of the grey cell that the white
        // cell meets. The grey cell stays before the line along it; the
        // rule is drawn after the white cell, as stored, and the grey cell
        // reaches under it.
        let stored = vec![
            fill("#d9d9d9", 0.0, 1.0, 60.0, 10.0),
            fill("#ffffff", 0.0, 11.48, 60.0, 9.0),
            fill("#000000", 0.0, 0.52, 60.0, 0.48),
            fill("#d9d9d9", 0.0, 11.0, 60.0, 0.48),
        ];
        let mut ops = stored.clone();
        join_fill_areas(&mut ops);
        assert_same_on_top(&stored, &ops);
        assert_eq!(
            rects(&ops),
            vec![
                ("#d9d9d9", [0.0, 1.0, 60.0, 10.48]),
                ("#ffffff", [0.0, 11.48, 60.0, 9.0]),
                ("#000000", [0.0, 0.52, 60.0, 0.48]),
                ("#d9d9d9", [0.0, 11.0, 60.0, 0.48]),
            ]
        );

        // With no line along the grey cell, the cell is drawn with the
        // rule, after the white cell.
        let stored = vec![
            fill("#d9d9d9", 0.0, 1.0, 60.0, 10.0),
            fill("#ffffff", 0.0, 11.48, 60.0, 9.0),
            fill("#d9d9d9", 0.0, 11.0, 60.0, 0.48),
        ];
        let mut ops = stored.clone();
        join_fill_areas(&mut ops);
        assert_eq!(
            rects(&ops),
            vec![
                ("#ffffff", [0.0, 11.48, 60.0, 9.0]),
                ("#d9d9d9", [0.0, 1.0, 60.0, 10.48]),
            ]
        );
    }

    #[test]
    fn a_thin_rectangle_that_adds_nothing_to_the_others_is_not_drawn() {
        assert!(adds_nothing(
            &[10.0, 0.0, 10.24, 30.0],
            &[[0.0, 0.0, 10.24, 12.0], [10.0, 11.76, 40.0, 30.0]]
        ));
        // Two rectangles that only share an edge inside it: a square across
        // that edge lies in the thin rectangle alone.
        assert!(!adds_nothing(
            &[10.0, 0.0, 10.24, 30.0],
            &[[0.0, 0.0, 10.24, 12.0], [10.0, 12.0, 40.0, 30.0]]
        ));
        assert!(!adds_nothing(
            &[10.0, 0.0, 10.24, 30.0],
            &[[0.0, 0.0, 10.24, 12.0], [10.1, 11.0, 40.0, 30.0]]
        ));
        assert!(!adds_nothing(
            &[10.0, 0.0, 10.24, 30.0],
            &[[0.0, 0.0, 10.24, 12.0]]
        ));

        // 2550Q, the grey beside items 2 and 3: an area and the pieces of a
        // rule under it that overlap it by a hundredth.
        let stored = vec![
            fill("#d9d9d9", 318.95, 136.83, 128.03, 10.40),
            fill("#d9d9d9", 318.85, 147.22, 27.85, 0.50),
            fill("#d9d9d9", 361.00, 147.22, 28.00, 0.50),
        ];
        let mut ops = stored.clone();
        join_fill_areas(&mut ops);
        assert_same_on_top(&stored, &ops);
        for op in &ops {
            let Op::Rect(rect) = op else {
                panic!("a rectangle")
            };
            assert!(rect.w.min(rect.h) > ROUNDING, "{:?}", rects(&ops));
        }
        assert!(inside_one(&ops, "#d9d9d9", 330.0, 147.225));
    }

    #[test]
    fn where_two_hairs_meet_the_corner_between_them_belongs_to_the_area() {
        // 1701MS: a piece to the left, a sliver a hair to its right, a piece
        // under both a rounding below the sliver.
        let mut ops = vec![
            fill("#d9d9d9", 155.63, 108.41, 113.33, 14.12),
            fill("#d9d9d9", 269.05, 116.40, 0.29, 1.50),
            fill("#d9d9d9", 268.95, 117.91, 14.40, 4.62),
        ];
        join_fill_areas(&mut ops);
        for (x, y) in [
            (269.0, 117.0),
            (269.0, 117.905),
            (269.2, 117.905),
            (268.96, 117.905),
        ] {
            assert!(
                inside_one(&ops, "#d9d9d9", x, y),
                "({x}, {y}) {:?}",
                rects(&ops)
            );
        }
    }

    #[test]
    fn a_white_rule_as_thin_as_the_thinnest_line_alone_on_one_grey_area_is_not_drawn() {
        // 1600-PT, items 14 to 24: the grey cell of the item number and the
        // grey cell of its caption stand 0.24 apart, with a white rule 0.24
        // wide between them. Its top end stands 0.12 over the bare page.
        let mut ops = vec![
            fill("#d9d9d9", 29.52, 429.77, 13.68, 15.12),
            fill("#d9d9d9", 43.44, 429.77, 337.99, 15.12),
            fill("#ffffff", 43.20, 429.65, 0.24, 15.24),
            fill("#000000", 29.52, 444.89, 351.91, 0.48),
        ];
        join_fill_areas(&mut ops);
        let joined = rects(&ops);
        assert_eq!(joined.len(), 2, "{joined:?}");
        assert_eq!(joined[0].0, "#d9d9d9");
        let [x, y, w, h] = joined[0].1;
        assert_eq!((x, y, h), (29.52, 429.77, 15.12));
        assert!((x + w - 381.43).abs() < 1e-9, "{joined:?}");
        assert_eq!(joined[1], ("#000000", [29.52, 444.89, 351.91, 0.48]));

        // The same rule on one stored grey.
        let mut ops = vec![
            fill("#d9d9d9", 29.52, 429.77, 351.91, 15.12),
            fill("#ffffff", 43.20, 429.65, 0.24, 15.24),
        ];
        join_fill_areas(&mut ops);
        assert_eq!(
            rects(&ops),
            vec![("#d9d9d9", [29.52, 429.77, 351.91, 15.12])]
        );

        // A grey piece on a lighter fill, and a white rule on the bare page,
        // are no such rules.
        let stored = vec![
            fill("#d9d9d9", 0.0, 0.0, 40.0, 10.0),
            fill("#a6a6a6", 20.0, 0.0, 0.24, 10.0),
            fill("#ffffff", 60.0, 0.0, 0.24, 10.0),
        ];
        let mut ops = stored.clone();
        join_fill_areas(&mut ops);
        assert!(ops == stored);
    }

    #[test]
    fn a_thin_white_rule_with_anything_else_under_it_stays() {
        let grey = fill("#d9d9d9", 0.0, 0.0, 40.0, 10.0);
        let rule = fill("#ffffff", 20.0, 0.0, 0.24, 10.0);
        let line = Op::Path(PathOp {
            d: "M10 5L30 5".to_owned(),
            fill: "none".to_owned(),
            stroke: "#000000".to_owned(),
            stroke_width: 0.48,
            fill_rule: String::new(),
            matrix: UPRIGHT,
        });
        for under in [
            // A black line, a path, a second grey, an operation of unknown extent.
            fill("#000000", 0.0, 5.0, 40.0, 0.48),
            line,
            fill("#bfbfbf", 0.0, 6.0, 40.0, 4.0),
            Op::PopClip,
        ] {
            let stored = vec![grey.clone(), under, rule.clone()];
            let mut ops = stored.clone();
            join_fill_areas(&mut ops);
            assert!(ops == stored, "{} operations", ops.len());
        }
    }

    #[test]
    fn a_thin_white_piece_of_something_drawn_stays() {
        // 2553: a white piece 0.24 high inside the line under a heading; the
        // line's black pieces run along both of its long sides.
        let stored = vec![
            fill("#c0c0c0", 20.64, 131.76, 570.96, 520.80),
            fill("#ffffff", 235.92, 185.76, 40.08, 0.24),
            fill("#000000", 235.56, 185.40, 93.60, 0.36),
            fill("#000000", 235.56, 186.00, 93.60, 0.36),
        ];
        let mut ops = stored.clone();
        join_fill_areas(&mut ops);
        assert!(ops == stored, "{:?}", rects(&ops));
    }

    #[test]
    fn a_white_line_on_grey_and_its_piece_beside_a_box_edge_are_not_drawn() {
        // 2200A: a white line of ordinary weight on the grey, and the part of
        // it that shows beside the edge of a box drawn after it.
        let mut ops = vec![
            fill("#bfbfbf", 146.0, 340.0, 230.69, 26.88),
            fill("#ffffff", 204.29, 349.37, 0.19, 6.24),
            fill("#ffffff", 204.29, 352.92, 0.48, 2.69),
            fill("#000000", 204.48, 340.0, 0.48, 12.92),
        ];
        join_fill_areas(&mut ops);
        assert_eq!(
            rects(&ops),
            vec![
                ("#bfbfbf", [146.0, 340.0, 230.69, 26.88]),
                ("#000000", [204.48, 340.0, 0.48, 12.92]),
            ]
        );
    }

    #[test]
    fn a_white_rule_of_ordinary_weight_on_grey_goes_and_the_narrowest_white_box_stays() {
        // 0.72 by 13.92: an ordinary ruled line. 0.96 by 10.32: the narrowest
        // white box of any form.
        let mut ops = vec![
            fill("#d9d9d9", 0.0, 0.0, 40.0, 20.0),
            fill("#ffffff", 10.0, 3.0, 0.72, 13.92),
            fill("#ffffff", 20.0, 3.0, 0.96, 10.32),
        ];
        join_fill_areas(&mut ops);
        assert_eq!(
            rects(&ops),
            vec![
                ("#d9d9d9", [0.0, 0.0, 40.0, 20.0]),
                ("#ffffff", [20.0, 3.0, 0.96, 10.32]),
            ]
        );
    }

    #[test]
    fn no_fill_is_joined_across_an_operation_of_unknown_extent() {
        let stored = vec![
            fill("#d9d9d9", 0.0, 0.0, 10.0, 10.0),
            Op::PopClip,
            fill("#d9d9d9", 10.0, 0.0, 10.0, 10.0),
        ];
        let mut ops = stored.clone();
        join_fill_areas(&mut ops);
        assert!(ops == stored);
    }

    #[test]
    fn every_point_inside_a_joined_area_lies_inside_one_of_its_rectangles() {
        // A cross of five squares with a sixth making a step.
        let pieces: Vec<Bounds> = vec![
            [10.0, 0.0, 20.0, 10.0],
            [0.0, 10.0, 10.0, 20.0],
            [10.0, 10.0, 20.0, 20.0],
            [20.0, 10.0, 30.0, 20.0],
            [10.0, 20.0, 20.0, 30.0],
            [20.0, 20.0, 30.0, 30.0],
        ];
        let rectangles = largest_rectangles(&pieces, &[]).expect("rectangles");
        let inside = |x: f64, y: f64, bounds: &Bounds, margin: f64| {
            x > bounds[0] + margin
                && x < bounds[2] - margin
                && y > bounds[1] + margin
                && y < bounds[3] - margin
        };
        for xi in 0..=60 {
            for yi in 0..=60 {
                let (x, y) = (f64::from(xi) * 0.5, f64::from(yi) * 0.5);
                let in_area = pieces.iter().any(|piece| inside(x, y, piece, 0.0))
                    || [(0.1, 0.1), (-0.1, 0.1), (0.1, -0.1), (-0.1, -0.1)]
                        .iter()
                        .all(|(dx, dy)| {
                            pieces
                                .iter()
                                .any(|piece| inside(x + dx, y + dy, piece, 0.0))
                        });
                let covered = rectangles
                    .iter()
                    .any(|(bounds, _)| inside(x, y, bounds, 0.0));
                assert_eq!(in_area, covered, "({x}, {y})");
            }
        }
        // No rectangle reaches outside the area.
        for (bounds, _) in &rectangles {
            let (x, y) = ((bounds[0] + bounds[2]) / 2.0, (bounds[1] + bounds[3]) / 2.0);
            assert!(pieces.iter().any(|piece| inside(x, y, piece, -1e-9)));
        }
    }
}
