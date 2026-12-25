//! Every page of all 44 forms, blank and with each print sample, as `layout`
//! hands it to the painters: no edge and no hairline shows inside an area of
//! one fill, in the drawing operations and in the raster painter's pixels at
//! screen sizes, and but for those places the same paint is on top at every
//! point of the page as with every stored rectangle drawn on its own.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use super::{
    Bounds, HAIR, NEAR_COLOUR, RIM, WHITE, WIDEST_RULE, ink, join_fill_areas, page_bounds,
    path_bounds, scale,
};
use crate::model::FilledSheet;
use crate::ops::line_presence_tests::form_pages;
use crate::ops::{Op, PageOps, double_edges, layout, layout_pieces, paints, rgb};

/// Each form blank, then each print sample: the form, the sample's name and
/// the filled sheet.
fn for_each_document(mut check: impl FnMut(&str, &str, &FilledSheet)) {
    for slug in crate::embedded_slugs() {
        let sheet = crate::embedded_sheet(slug).expect("embedded sheet");
        let filled = crate::fill_sheet(&sheet, &BTreeMap::new()).expect("blank fill");
        check(slug, "blank", &filled);
    }
    for sample in bir_sheet_test_fixtures::print_map_samples() {
        let sheet = crate::embedded_sheet(sample.slug).expect("embedded sheet");
        let filled = crate::fill_sheet(&sheet, &sample.fields).expect("sample fill");
        check(sample.slug, &sample.sample.to_string(), &filled);
    }
}

/// What an operation paints, as these checks see it.
enum Shape {
    /// An opaque, unstroked, upright rectangle: its colour, its page bounds
    /// and the length of one of its own units on the page.
    Fill([u8; 3], Bounds, f64),
    /// Anything else of known page bounds, with its colour when it paints
    /// one opaque colour.
    Other(Bounds, Option<[u8; 3]>),
    /// A rectangle whose fill is not known to be opaque.
    NotOpaque(Bounds),
    Text,
    Clip(Bounds),
    PopClip,
}

fn shape(op: &Op) -> Shape {
    match op {
        Op::Rect(rect) => {
            let stroked = paints(&rect.stroke) && rect.stroke_width > 0.0;
            let m = &rect.matrix;
            let grow = if stroked { rect.stroke_width } else { 0.0 };
            let bounds =
                page_bounds(rect.x, rect.y, rect.w, rect.h, m, grow).expect("a finite rectangle");
            match rgb(&rect.fill) {
                Some(colour) if !stroked && m[1] == 0.0 && m[2] == 0.0 => {
                    Shape::Fill(colour, bounds, scale(m))
                }
                None if paints(&rect.fill) => Shape::NotOpaque(bounds),
                _ => Shape::Other(bounds, None),
            }
        }
        Op::Image(image) => Shape::Other(
            page_bounds(image.x, image.y, image.w, image.h, &image.matrix, 0.0)
                .expect("a finite image"),
            None,
        ),
        Op::Path(path) => Shape::Other(
            path_bounds(path).expect("a path of absolute moves, lines, curves and closes"),
            match (paints(&path.fill), paints(&path.stroke)) {
                (true, false) => rgb(&path.fill),
                (false, true) => rgb(&path.stroke),
                _ => None,
            },
        ),
        Op::Text(_) => Shape::Text,
        Op::Clip(clip) => Shape::Clip(
            page_bounds(clip.x, clip.y, clip.w, clip.h, &clip.matrix, 0.0).expect("a finite clip"),
        ),
        Op::PopClip => Shape::PopClip,
    }
}

#[derive(Clone, Copy)]
struct Fill {
    index: usize,
    colour: [u8; 3],
    b: Bounds,
    scale: f64,
}

impl Fill {
    fn holds(&self, x: f64, y: f64) -> bool {
        self.b[0] <= x && x <= self.b[2] && self.b[1] <= y && y <= self.b[3]
    }
}

fn fills(ops: &[Op]) -> Vec<Fill> {
    ops.iter()
        .enumerate()
        .filter_map(|(index, op)| match shape(op) {
            Shape::Fill(colour, b, scale) => Some(Fill {
                index,
                colour,
                b,
                scale,
            }),
            _ => None,
        })
        .collect()
}

fn light(colour: [u8; 3]) -> u32 {
    colour.iter().map(|value| u32::from(*value)).sum()
}

fn place(b: &Bounds) -> String {
    format!("{:.2} {:.2} {:.2} {:.2}", b[0], b[1], b[2], b[3])
}

/// The fills of a page by the 24 pt cell they lie in.
struct ByPlace<'a> {
    fills: &'a [Fill],
    cells: HashMap<(i64, i64), Vec<usize>>,
}

fn cell(at: f64) -> i64 {
    (at / 24.0).floor() as i64
}

impl<'a> ByPlace<'a> {
    fn new(fills: &'a [Fill]) -> Self {
        let mut cells: HashMap<(i64, i64), Vec<usize>> = HashMap::new();
        for (at, fill) in fills.iter().enumerate() {
            for across in cell(fill.b[0])..=cell(fill.b[2]) {
                for down in cell(fill.b[1])..=cell(fill.b[3]) {
                    cells.entry((across, down)).or_default().push(at);
                }
            }
        }
        Self { fills, cells }
    }

    fn near(&self, x: f64, y: f64) -> impl Iterator<Item = &'a Fill> + '_ {
        self.cells
            .get(&(cell(x), cell(y)))
            .into_iter()
            .flatten()
            .map(|at| &self.fills[*at])
    }

    /// The fill on top at a point.
    fn top(&self, x: f64, y: f64) -> Option<&'a Fill> {
        self.near(x, y)
            .filter(|fill| fill.holds(x, y))
            .max_by_key(|fill| fill.index)
    }
}

/// The places where an edge shows inside an area of one fill: two rectangles
/// of one colour that meet along an edge, overlap by a hair or stand a hair
/// apart, with nothing of their colour and nothing drawn after them over the
/// place, and another colour under it. Rectangles of ink (black, and the dark
/// grey of tick boxes) are lines and their pieces and are not looked at. A
/// fill not known to be opaque is listed too.
fn edges_inside_areas(ops: &[Op]) -> Vec<String> {
    const SAME: f64 = 0.011;
    const SHORTEST: f64 = 0.05;
    const MARGIN: f64 = 0.02;
    let all = fills(ops);
    let placed = ByPlace::new(&all);
    let mut found = Vec::new();
    for op in ops {
        if let Shape::NotOpaque(b) = shape(op) {
            found.push(format!("fill not known to be opaque at {}", place(&b)));
        }
    }
    let mut by_colour: BTreeMap<[u8; 3], Vec<&Fill>> = BTreeMap::new();
    for fill in all.iter().filter(|fill| !ink(fill.colour)) {
        by_colour.entry(fill.colour).or_default().push(fill);
    }
    for (colour, mut list) in by_colour {
        list.sort_by(|a, b| a.b[0].total_cmp(&b.b[0]));
        for (at, first) in list.iter().enumerate() {
            let hair = HAIR * first.scale;
            for second in &list[at + 1..] {
                let (a, b) = (&first.b, &second.b);
                if b[0] > a[2] + hair {
                    break;
                }
                let across = a[2].min(b[2]) - a[0].max(b[0]);
                let down = a[3].min(b[3]) - a[1].max(b[1]);
                let spans = |outer: &Bounds, inner: &Bounds, lo: usize| {
                    outer[lo] <= inner[lo] + 1e-9 && outer[lo + 2] >= inner[lo + 2] - 1e-9
                };
                if spans(a, b, 0) && spans(a, b, 1) || spans(b, a, 0) && spans(b, a, 1) {
                    continue;
                }
                let a_hair = |lap: f64| lap >= -hair && lap < hair;
                // Two fills that overlap as deep as the overlap is long meet in
                // a corner: every square inside the two lies inside one.
                let (runs_down, lap, edge, from, to) = if down >= SHORTEST
                    && down > across + 1e-6
                    && a_hair(across)
                    && !spans(a, b, 0)
                    && !spans(b, a, 0)
                {
                    (
                        true,
                        across,
                        (a[2].min(b[2]) + a[0].max(b[0])) / 2.0,
                        a[1].max(b[1]),
                        a[3].min(b[3]),
                    )
                } else if across >= SHORTEST
                    && across > down + 1e-6
                    && a_hair(down)
                    && !spans(a, b, 1)
                    && !spans(b, a, 1)
                {
                    (
                        false,
                        down,
                        (a[3].min(b[3]) + a[1].max(b[1])) / 2.0,
                        a[0].max(b[0]),
                        a[2].min(b[2]),
                    )
                } else {
                    continue;
                };
                let last = first.index.max(second.index);
                let shows = [0.2, 0.5, 0.8].iter().any(|part| {
                    let along = from + (to - from) * part;
                    let (x, y) = if runs_down {
                        (edge, along)
                    } else {
                        (along, edge)
                    };
                    if lap < -1e-6 {
                        // A hair apart: something lighter, or the page, shows
                        // in it where the fill is on top on both sides.
                        let off = lap.abs() / 2.0 + 0.05;
                        let sides = if runs_down {
                            [(x - off, y), (x + off, y)]
                        } else {
                            [(x, y - off), (x, y + off)]
                        };
                        let shown = placed
                            .top(x, y)
                            .map_or(light(WHITE), |top| light(top.colour));
                        shown > light(colour)
                            && sides.iter().all(|(x, y)| {
                                placed.top(*x, *y).is_some_and(|side| side.colour == colour)
                            })
                    } else {
                        let half = lap.max(0.0) / 2.0 + MARGIN;
                        let over_it = |other: &Fill| {
                            let b = &other.b;
                            if runs_down {
                                b[0] <= x - half && b[2] >= x + half && b[1] <= y && b[3] >= y
                            } else {
                                b[1] <= y - half && b[3] >= y + half && b[0] <= x && b[2] >= x
                            }
                        };
                        let others: Vec<&Fill> = placed
                            .near(x, y)
                            .filter(|other| {
                                other.index != first.index && other.index != second.index
                            })
                            .collect();
                        let covered = others.iter().any(|other| {
                            over_it(other) && (other.colour == colour || other.index > last)
                        });
                        // A white edge on the bare page shows nothing.
                        let on_bare_page =
                            colour == WHITE && !others.iter().any(|other| other.holds(x, y));
                        !covered && !on_bare_page
                    }
                });
                if shows {
                    let cause = if lap.abs() < SAME {
                        "edge shared by"
                    } else if lap > 0.0 {
                        "hair overlap of"
                    } else {
                        "hair between"
                    };
                    found.push(format!(
                        "{cause} two #{:02x}{:02x}{:02x} fills, running {} at {edge:.2} from {from:.2} to {to:.2}",
                        colour[0],
                        colour[1],
                        colour[2],
                        if runs_down { "down" } else { "across" },
                    ));
                }
            }
        }
    }
    found
}

/// The fills no wider than an ordinary ruled line that show on a darker fill
/// wider or higher than they are: their page bounds.
fn thin_rules_on_darker_fills(ops: &[Op]) -> Vec<Bounds> {
    let all = fills(ops);
    let placed = ByPlace::new(&all);
    all.iter()
        .filter(|fill| !ink(fill.colour))
        .filter(|fill| {
            let b = &fill.b;
            let (across, down) = (b[2] - b[0], b[3] - b[1]);
            if across.min(down) > (WIDEST_RULE + 1e-6) * fill.scale || across.max(down) < 0.05 {
                return false;
            }
            let (x, y) = ((b[0] + b[2]) / 2.0, (b[1] + b[3]) / 2.0);
            let at_centre = || {
                placed
                    .near(x, y)
                    .filter(|other| other.index != fill.index && other.holds(x, y))
            };
            if at_centre().any(|other| other.index > fill.index) {
                return false;
            }
            at_centre()
                .max_by_key(|other| other.index)
                .is_some_and(|under| {
                    under.colour != fill.colour
                        && !ink(under.colour)
                        && light(fill.colour) > light(under.colour)
                        && (across < under.b[2] - under.b[0] || down < under.b[3] - under.b[1])
                })
        })
        .map(|fill| fill.b)
        .collect()
}

/// The places where the bare page shows in a strip no wider than `RIM`
/// between a fill (not white) and a line of ink drawn after it along its
/// edge.
fn bare_rims(ops: &[Op]) -> Vec<String> {
    let all = fills(ops);
    let placed = ByPlace::new(&all);
    let mut found = Vec::new();
    for fill in all
        .iter()
        .filter(|fill| !ink(fill.colour) && fill.colour != WHITE)
    {
        let (b, rim) = (&fill.b, RIM * fill.scale);
        for line in all
            .iter()
            .filter(|line| line.index > fill.index && ink(line.colour))
        {
            let l = &line.b;
            let level = l[2] - l[0] > l[3] - l[1];
            let half = (l[2] - l[0]).min(l[3] - l[1]) / 2.0;
            if 2.0 * half > 2.0 * fill.scale {
                continue;
            }
            let (from, to) = if level {
                (b[0].max(l[0]), b[2].min(l[2]))
            } else {
                (b[1].max(l[1]), b[3].min(l[3]))
            };
            if to - from <= 2.0 * half {
                continue;
            }
            let (lo, hi) = if level { (1, 3) } else { (0, 2) };
            let gap = if l[lo] - b[hi] > 1e-6 && l[lo] - b[hi] <= rim {
                (b[hi] + l[lo]) / 2.0
            } else if b[lo] - l[hi] > 1e-6 && b[lo] - l[hi] <= rim {
                (l[hi] + b[lo]) / 2.0
            } else {
                continue;
            };
            // Just inside the fill's edge, at the same place along it.
            let inner = if gap > b[hi] - 1e-6 {
                b[hi] - 0.05
            } else {
                b[lo] + 0.05
            };
            let bare = [0.2, 0.5, 0.8].iter().any(|part| {
                let along = from + (to - from) * part;
                let at = |across: f64| {
                    if level {
                        (along, across)
                    } else {
                        (across, along)
                    }
                };
                let ((x, y), (ix, iy)) = (at(gap), at(inner));
                placed.top(x, y).is_none()
                    && placed
                        .top(ix, iy)
                        .is_some_and(|top| top.colour == fill.colour)
            });
            if bare {
                found.push(format!(
                    "bare page between a #{:02x}{:02x}{:02x} fill at {} and the line at {}",
                    fill.colour[0],
                    fill.colour[1],
                    fill.colour[2],
                    place(b),
                    place(l)
                ));
            }
        }
    }
    found
}

/// Two colours that differ by less than `NEAR_COLOUR` in every channel.
fn near(a: [u8; 3], b: [u8; 3]) -> bool {
    a != b && a.iter().zip(&b).all(|(a, b)| a.abs_diff(*b) < NEAR_COLOUR)
}

/// The fills (not ink) of nearly one colour that touch: their colours and
/// the place where they meet.
fn near_colours_touching(ops: &[Op]) -> Vec<String> {
    let all: Vec<Fill> = fills(ops)
        .into_iter()
        .filter(|fill| !ink(fill.colour))
        .collect();
    let mut found = Vec::new();
    for (at, a) in all.iter().enumerate() {
        for b in &all[at + 1..] {
            let across = a.b[2].min(b.b[2]) - a.b[0].max(b.b[0]);
            let down = a.b[3].min(b.b[3]) - a.b[1].max(b.b[1]);
            if near(a.colour, b.colour) && across >= -0.011 && down >= -0.011 {
                found.push(format!(
                    "#{:02x}{:02x}{:02x} at {} touches #{:02x}{:02x}{:02x} at {}",
                    a.colour[0],
                    a.colour[1],
                    a.colour[2],
                    place(&a.b),
                    b.colour[0],
                    b.colour[1],
                    b.colour[2],
                    place(&b.b)
                ));
            }
        }
    }
    found
}

#[test]
fn no_edge_and_no_hairline_shows_inside_an_area_of_one_fill_on_any_page() {
    let mut forms = BTreeSet::new();
    let (mut documents, mut pages) = (0_usize, 0_usize);
    let mut found = Vec::new();
    let mut thin: BTreeSet<(String, usize, String)> = BTreeSet::new();
    for_each_document(|slug, sample, filled| {
        forms.insert(slug.to_owned());
        documents += 1;
        for (index, page) in layout(filled).expect("layout").iter().enumerate() {
            pages += 1;
            for edge in edges_inside_areas(&page.ops)
                .into_iter()
                .chain(bare_rims(&page.ops))
                .chain(near_colours_touching(&page.ops))
            {
                found.push(format!("{slug} {sample} p{}: {edge}", index + 1));
            }
            for rule in thin_rules_on_darker_fills(&page.ops) {
                thin.insert((slug.to_owned(), index + 1, place(&rule)));
            }
        }
    });
    assert_eq!(forms.len(), 44);
    assert!(
        documents > 360 && pages > 580,
        "{documents} documents, {pages} pages"
    );
    assert!(
        found.is_empty(),
        "{} places on {pages} pages:\n{}",
        found.len(),
        found
            .iter()
            .take(80)
            .cloned()
            .collect::<Vec<_>>()
            .join("\n")
    );
    assert!(
        thin.is_empty(),
        "thin rules on darker fills:\n{}",
        thin.iter()
            .map(|(slug, page, at)| format!("    (\"{slug}\", {page}, \"{at}\"),"))
            .collect::<Vec<_>>()
            .join("\n")
    );
}

/// The check sees the stored pieces: with every stored rectangle drawn on
/// its own, the decimal cells of 1602Q page 1 are full of shared edges.
#[test]
fn the_check_finds_the_edges_between_stored_rectangles_drawn_on_their_own() {
    let sheet = crate::embedded_sheet("1602q-2019").expect("embedded sheet");
    let filled = crate::fill_sheet(&sheet, &BTreeMap::new()).expect("blank fill");
    let pieces = layout_pieces(&filled).expect("layout");
    let edges = edges_inside_areas(&pieces[0].ops);
    assert!(edges.len() > 200, "{} edges", edges.len());
}

const GRID_PT: f64 = 0.5;

fn clipped(b: Bounds, clips: &[Bounds]) -> Bounds {
    match clips.last() {
        Some(clip) => [
            b[0].max(clip[0]),
            b[1].max(clip[1]),
            b[2].min(clip[2]),
            b[3].min(clip[3]),
        ],
        None => b,
    }
}

/// What is on top at each point of a grid over the page: the colour of the
/// top fill, how many captions and values were drawn before it, and which
/// other operations were drawn over it since (one that paints the fill's own
/// colour changes nothing). Returns the points across and the points.
fn on_top(page: &PageOps) -> (usize, Vec<u64>) {
    const SINCE: u64 = 0xF_FFFF;
    let cols = (page.size_pt[0] / GRID_PT).ceil() as usize;
    let rows = (page.size_pt[1] / GRID_PT).ceil() as usize;
    let pack = |colour: [u8; 3], texts: u64| {
        (u64::from(colour[0]) << 56)
            | (u64::from(colour[1]) << 48)
            | (u64::from(colour[2]) << 40)
            | ((texts & SINCE) << 20)
    };
    let mut cells = vec![pack(WHITE, 0); cols * rows];
    let points = |from: f64, to: f64, count: usize| {
        let first = ((from / GRID_PT - 0.5).ceil().max(0.0) as usize).min(count);
        let end = ((to / GRID_PT - 0.5).ceil().max(0.0) as usize).min(count);
        first..end.max(first)
    };
    let (mut texts, mut others) = (0_u64, 0_u64);
    let mut clips: Vec<Bounds> = Vec::new();
    for op in &page.ops {
        let (b, colour) = match shape(op) {
            Shape::Fill(colour, b, _) => {
                let b = clipped(b, &clips);
                let across = points(b[0], b[2], cols);
                for row in points(b[1], b[3], rows) {
                    cells[row * cols + across.start..row * cols + across.end]
                        .fill(pack(colour, texts));
                }
                continue;
            }
            Shape::Text => {
                texts += 1;
                continue;
            }
            Shape::Clip(b) => {
                clips.push(clipped(b, &clips));
                continue;
            }
            Shape::PopClip => {
                clips.pop();
                continue;
            }
            Shape::Other(b, colour) => (b, colour),
            Shape::NotOpaque(b) => (b, None),
        };
        others += 1;
        let b = clipped(b, &clips);
        let across = points(b[0], b[2], cols);
        for row in points(b[1], b[3], rows) {
            for cell in &mut cells[row * cols + across.start..row * cols + across.end] {
                if colour.is_some_and(|colour| *cell >> 40 == pack(colour, 0) >> 40) {
                    continue;
                }
                *cell = (*cell & !SINCE) | (((*cell & SINCE) * 33 + others) & SINCE);
            }
        }
    }
    (cols, cells)
}

/// The point lies in a hair between two fills of the colour, or where two
/// such hairs meet.
fn in_a_hair(placed: &ByPlace<'_>, colour: [u8; 3], x: f64, y: f64) -> bool {
    // Left, right, over, under.
    let mut sides = [false; 4];
    for (dx, dy) in [(-0.5, -0.5), (0.5, -0.5), (-0.5, 0.5), (0.5, 0.5)] {
        for fill in placed
            .near(x + dx, y + dy)
            .filter(|fill| fill.colour == colour)
        {
            let (b, hair) = (&fill.b, HAIR * fill.scale + 1e-6);
            let beside = b[1] - hair <= y && y <= b[3] + hair;
            let in_line = b[0] - hair <= x && x <= b[2] + hair;
            sides[0] |= beside && b[2] <= x + 1e-9 && b[2] >= x - hair;
            sides[1] |= beside && b[0] >= x - 1e-9 && b[0] <= x + hair;
            sides[2] |= in_line && b[3] <= y + 1e-9 && b[3] >= y - hair;
            sides[3] |= in_line && b[1] >= y - 1e-9 && b[1] <= y + hair;
        }
    }
    sides[0] && sides[1] || sides[2] && sides[3]
}

/// The point lies in a strip no wider than `RIM` between a fill of the
/// colour and a line of ink.
fn in_a_rim(placed: &ByPlace<'_>, colour: [u8; 3], x: f64, y: f64) -> bool {
    // Left, right, over, under: a fill of the colour, a line of ink.
    let mut sides = [[false; 2]; 4];
    for (dx, dy) in [(-0.5, -0.5), (0.5, -0.5), (-0.5, 0.5), (0.5, 0.5)] {
        for fill in placed.near(x + dx, y + dy) {
            let is = if fill.colour == colour {
                0
            } else if ink(fill.colour) {
                1
            } else {
                continue;
            };
            let (b, rim) = (&fill.b, RIM * fill.scale + 1e-6);
            let beside = b[1] <= y && y <= b[3];
            let in_line = b[0] <= x && x <= b[2];
            sides[0][is] |= beside && b[2] <= x + 1e-9 && b[2] >= x - rim;
            sides[1][is] |= beside && b[0] >= x - 1e-9 && b[0] <= x + rim;
            sides[2][is] |= in_line && b[3] <= y + 1e-9 && b[3] >= y - rim;
            sides[3][is] |= in_line && b[1] >= y - 1e-9 && b[1] <= y + rim;
        }
    }
    sides[0][0] && sides[1][1]
        || sides[1][0] && sides[0][1]
        || sides[2][0] && sides[3][1]
        || sides[3][0] && sides[2][1]
}

/// The lighter rules that are not drawn: each place (form, page, page
/// bounds) over the blank form and its samples. A place matches when its
/// bounds print the same to the hundredth of a point (a tolerance of half a
/// hundredth), as `place` prints them.
const RULES_NOT_DRAWN: &[(&str, usize, Bounds)] = &[
    // Between the item number and its caption, items 14 to 24.
    ("1600-pt-2018", 1, [66.81, 387.40, 67.02, 400.78]),
    ("1600-pt-2018", 1, [66.81, 401.20, 67.02, 414.60]),
    ("1600-pt-2018", 1, [66.81, 415.03, 67.02, 428.41]),
    ("1600-pt-2018", 1, [66.81, 428.83, 67.02, 442.21]),
    ("1600-pt-2018", 1, [66.81, 442.63, 67.02, 456.02]),
    ("1600-pt-2018", 1, [66.81, 456.44, 67.02, 469.71]),
    ("1600-pt-2018", 1, [66.81, 470.14, 67.02, 483.52]),
    ("1600-pt-2018", 1, [66.81, 483.94, 67.02, 497.32]),
    ("1600-pt-2018", 1, [66.81, 497.74, 67.02, 511.12]),
    ("1600-pt-2018", 1, [66.81, 511.55, 67.02, 524.93]),
    ("1600-pt-2018", 1, [66.81, 525.35, 67.02, 533.46]),
    // The same, moved down by two added ATC rows and their total.
    ("1600-pt-2018", 1, [66.81, 433.45, 67.02, 446.83]),
    ("1600-pt-2018", 1, [66.81, 447.25, 67.02, 460.65]),
    ("1600-pt-2018", 1, [66.81, 461.07, 67.02, 474.46]),
    ("1600-pt-2018", 1, [66.81, 474.88, 67.02, 488.26]),
    ("1600-pt-2018", 1, [66.81, 488.68, 67.02, 502.06]),
    ("1600-pt-2018", 1, [66.81, 502.48, 67.02, 515.76]),
    ("1600-pt-2018", 1, [66.81, 516.18, 67.02, 529.57]),
    ("1600-pt-2018", 1, [66.81, 529.99, 67.02, 543.37]),
    ("1600-pt-2018", 1, [66.81, 543.79, 67.02, 557.17]),
    ("1600-pt-2018", 1, [66.81, 557.59, 67.02, 570.98]),
    ("1600-pt-2018", 1, [66.81, 571.40, 67.02, 579.51]),
    ("1702ex-2018", 1, [45.31, 319.54, 190.95, 319.96]),
    ("1702ex-2018", 1, [537.28, 353.58, 550.04, 354.00]),
    ("1702ex-2018", 1, [537.28, 617.16, 550.04, 617.58]),
    ("1702ex-2018", 1, [537.49, 181.27, 550.04, 181.69]),
    ("1702ex-2018", 1, [537.49, 603.14, 550.04, 603.56]),
    ("1702ex-2018", 2, [45.31, 620.95, 58.06, 621.37]),
    ("1702ex-2018", 2, [45.31, 639.07, 58.06, 639.49]),
    ("1702mx-2018c", 1, [45.31, 321.54, 190.95, 321.96]),
    ("1702mx-2018c", 1, [45.31, 328.79, 190.95, 329.21]),
    ("1702mx-2018c", 1, [537.28, 628.32, 550.04, 628.75]),
    ("1702mx-2018c", 1, [537.28, 635.57, 550.04, 635.99]),
    ("1702mx-2018c", 1, [537.49, 182.22, 550.04, 182.64]),
    ("1702mx-2018c", 1, [537.49, 189.46, 550.04, 189.88]),
    ("1702mx-2018c", 1, [537.49, 613.26, 550.04, 613.68]),
    ("1702mx-2018c", 1, [537.49, 620.50, 550.04, 620.92]),
    ("1702mx-2018c", 2, [45.31, 290.25, 230.81, 290.67]),
    ("1702mx-2018c", 2, [45.31, 306.26, 230.81, 306.69]),
    ("1702mx-2018c", 2, [45.31, 335.35, 230.81, 335.77]),
    ("1702mx-2018c", 2, [45.31, 364.32, 230.81, 364.75]),
    ("1702mx-2018c", 2, [45.31, 403.96, 230.81, 404.38]),
    ("1702mx-2018c", 2, [45.31, 419.98, 230.81, 420.40]),
    ("1702mx-2018c", 2, [45.31, 527.67, 230.81, 528.09]),
    ("1702mx-2018c", 2, [45.31, 535.15, 230.81, 535.57]),
    ("1702mx-2018c", 2, [45.31, 551.69, 230.81, 552.11]),
    ("1702mx-2018c", 2, [45.31, 568.79, 230.81, 569.21]),
    ("1702mx-2018c", 2, [45.31, 596.29, 230.81, 596.71]),
    ("1702mx-2018c", 2, [45.31, 603.77, 230.81, 604.19]),
    ("1702mx-2018c", 2, [537.28, 225.10, 550.04, 225.52]),
    ("1702mx-2018c", 2, [537.28, 512.71, 550.04, 513.13]),
    ("1702mx-2018c", 3, [45.31, 161.46, 230.92, 161.88]),
    ("1702mx-2018c", 3, [45.31, 179.05, 230.92, 179.48]),
    ("1702mx-2018c", 3, [45.31, 225.42, 230.92, 225.84]),
    ("1702q-2018", 1, [537.28, 627.06, 550.04, 627.48]),
    ("1702q-2018", 1, [537.49, 174.21, 550.04, 174.63]),
    ("1702q-2018", 1, [537.49, 612.10, 550.04, 612.52]),
    // The same three under a tax code description on two lines.
    ("1702q-2018", 1, [537.28, 634.30, 550.04, 634.73]),
    ("1702q-2018", 1, [537.49, 181.45, 550.04, 181.87]),
    ("1702q-2018", 1, [537.49, 619.34, 550.04, 619.76]),
    ("1702rt-2018c", 1, [45.31, 316.49, 190.95, 316.91]),
    ("1702rt-2018c", 1, [537.28, 622.11, 550.04, 622.53]),
    ("1702rt-2018c", 1, [537.49, 177.16, 550.04, 177.58]),
    ("1702rt-2018c", 1, [537.49, 607.15, 550.04, 607.57]),
    ("1702rt-2018c", 2, [45.31, 664.57, 58.06, 664.99]),
    ("1702rt-2018c", 2, [45.31, 681.54, 58.06, 681.96]),
    // The same, under the rows added to item 54.
    ("1702rt-2018c", 2, [45.31, 698.61, 58.06, 699.03]),
    ("1702rt-2018c", 2, [45.31, 715.68, 58.06, 716.10]),
    ("1702rt-2018c", 2, [45.31, 732.75, 58.06, 733.17]),
    ("1702rt-2018c", 2, [45.31, 749.82, 58.06, 750.24]),
    ("2000-dst-2018", 1, [333.36, 120.55, 333.78, 123.42]),
    ("2000-dst-2018", 1, [344.25, 116.04, 345.68, 116.46]),
    ("2000-dst-2018", 1, [345.68, 116.46, 346.11, 123.42]),
    ("2000-dst-2018", 1, [370.76, 351.78, 542.65, 352.21]),
    ("2000-dst-2018", 1, [370.76, 367.80, 542.65, 368.22]),
    ("2000-dst-2018", 1, [370.76, 383.82, 542.65, 384.24]),
    ("2000-dst-2018", 1, [370.76, 399.83, 542.65, 400.26]),
    ("2000-dst-2018", 1, [370.76, 415.87, 542.65, 416.29]),
    ("2000-dst-2018", 1, [370.76, 431.89, 542.65, 432.31]),
    ("2000-dst-2018", 1, [370.76, 447.90, 542.65, 448.32]),
    ("2000-dst-2018", 1, [370.76, 463.92, 542.65, 464.34]),
    ("2000-dst-2018", 1, [370.76, 479.93, 542.65, 480.36]),
    ("2000-dst-2018", 1, [370.76, 496.06, 542.65, 496.48]),
    ("2000-dst-2018", 1, [370.76, 512.07, 542.65, 512.49]),
    ("2000-dst-2018", 1, [370.76, 541.16, 542.65, 541.58]),
    ("2000-dst-2018", 1, [494.07, 145.55, 542.65, 145.97]),
    ("2000-dst-2018", 1, [50.48, 625.59, 160.61, 626.01]),
    ("2200a-2020", 1, [144.70, 726.65, 145.12, 731.40]),
    ("2200a-2020", 1, [157.45, 316.91, 157.74, 319.81]),
    ("2200a-2020", 1, [157.45, 319.81, 157.87, 322.39]),
    ("2200a-2020", 1, [157.45, 726.65, 157.87, 731.40]),
    ("2200a-2020", 1, [170.09, 316.91, 170.51, 322.39]),
    ("2200a-2020", 1, [170.09, 726.65, 170.51, 731.40]),
    ("2200a-2020", 1, [182.84, 726.65, 183.26, 731.40]),
    ("2200a-2020", 1, [208.26, 316.91, 208.43, 320.02]),
    ("2200a-2020", 1, [208.26, 320.02, 208.68, 322.39]),
    ("2200a-2020", 1, [221.01, 316.91, 221.43, 322.39]),
    ("2200a-2020", 1, [272.22, 663.52, 335.36, 663.94]),
    ("2200a-2020", 1, [348.00, 115.18, 348.42, 116.46]),
    ("2200a-2020", 1, [348.36, 111.30, 348.42, 115.18]),
    ("2200a-2020", 1, [373.50, 110.88, 373.65, 111.30]),
    ("2200a-2020", 1, [373.50, 110.88, 373.65, 115.29]),
    ("2200a-2020", 1, [373.50, 115.29, 373.92, 116.46]),
    ("2200a-2020", 1, [386.25, 111.30, 386.67, 116.46]),
    ("2200a-2020", 1, [412.07, 663.52, 475.20, 663.94]),
    ("2200a-2020", 1, [43.84, 663.52, 131.95, 663.94]),
    ("2200a-2020", 1, [68.39, 361.75, 68.81, 363.17]),
    ("2200a-2020", 1, [77.35, 357.58, 81.14, 358.00]),
    ("2200a-2020", 1, [81.14, 358.00, 81.56, 363.17]),
    ("2200c-2018", 1, [106.55, 294.57, 106.97, 300.15]),
    ("2200c-2018", 1, [119.30, 294.57, 119.72, 300.15]),
    ("2200c-2018", 1, [131.95, 294.57, 132.37, 300.15]),
    ("2200c-2018", 1, [144.70, 294.57, 145.12, 300.15]),
    ("2200c-2018", 1, [144.70, 725.81, 145.12, 731.61]),
    ("2200c-2018", 1, [157.45, 294.57, 157.87, 300.15]),
    ("2200c-2018", 1, [157.45, 725.81, 157.87, 731.61]),
    ("2200c-2018", 1, [170.09, 296.42, 170.51, 300.15]),
    ("2200c-2018", 1, [170.09, 725.81, 170.51, 731.61]),
    ("2200c-2018", 1, [182.84, 725.81, 183.26, 731.61]),
    ("2200c-2018", 1, [183.26, 119.83, 195.49, 120.26]),
    ("2200c-2018", 1, [195.91, 119.83, 221.50, 120.26]),
    ("2200c-2018", 1, [208.26, 119.83, 208.68, 126.16]),
    ("2200c-2018", 1, [208.26, 296.95, 208.68, 300.15]),
    ("2200c-2018", 1, [218.65, 294.57, 221.01, 294.99]),
    ("2200c-2018", 1, [221.01, 119.83, 221.43, 126.16]),
    ("2200c-2018", 1, [221.01, 294.99, 221.43, 300.15]),
    ("2200c-2018", 1, [233.93, 120.26, 234.08, 124.14]),
    ("2200c-2018", 1, [259.05, 119.83, 259.47, 126.16]),
    ("2200c-2018", 1, [259.05, 119.83, 271.23, 120.26]),
    ("2200c-2018", 1, [272.22, 656.88, 335.36, 657.30]),
    ("2200c-2018", 1, [283.66, 119.83, 284.55, 120.26]),
    ("2200c-2018", 1, [284.55, 120.26, 284.97, 126.16]),
    ("2200c-2018", 1, [309.95, 119.83, 310.37, 126.16]),
    ("2200c-2018", 1, [309.95, 119.83, 322.61, 120.26]),
    ("2200c-2018", 1, [323.03, 119.83, 335.57, 120.26]),
    ("2200c-2018", 1, [412.07, 119.83, 424.29, 120.26]),
    ("2200c-2018", 1, [412.07, 656.88, 475.20, 657.30]),
    ("2200c-2018", 1, [424.71, 119.83, 475.21, 120.26]),
    ("2200c-2018", 1, [43.84, 119.83, 55.74, 120.26]),
    ("2200c-2018", 1, [43.84, 294.57, 159.33, 294.99]),
    ("2200c-2018", 1, [43.84, 656.88, 131.95, 657.30]),
    ("2200c-2018", 1, [437.07, 119.83, 437.49, 126.16]),
    ("2200c-2018", 1, [449.71, 119.83, 450.13, 126.16]),
    ("2200c-2018", 1, [462.46, 119.83, 462.88, 126.16]),
    ("2200c-2018", 1, [501.03, 119.83, 550.99, 120.26]),
    ("2200c-2018", 1, [513.25, 119.83, 513.67, 126.16]),
    ("2200c-2018", 1, [526.00, 119.83, 526.42, 126.16]),
    ("2200c-2018", 1, [538.75, 119.83, 539.17, 126.16]),
    ("2200c-2018", 1, [55.74, 294.57, 56.17, 300.15]),
    ("2200c-2018", 1, [68.39, 294.57, 68.81, 300.15]),
    ("2200c-2018", 1, [68.39, 340.04, 68.81, 341.35]),
    ("2200c-2018", 1, [77.35, 335.87, 81.14, 336.30]),
    ("2200c-2018", 1, [81.14, 294.57, 81.56, 300.15]),
    ("2200c-2018", 1, [81.14, 336.30, 81.56, 341.35]),
    ("2200c-2018", 1, [93.80, 294.57, 94.22, 300.15]),
    ("2200p-2020", 1, [144.70, 726.87, 145.12, 731.61]),
    ("2200p-2020", 1, [157.45, 315.54, 157.74, 318.55]),
    ("2200p-2020", 1, [157.45, 318.55, 157.87, 321.02]),
    ("2200p-2020", 1, [157.45, 726.87, 157.87, 731.61]),
    ("2200p-2020", 1, [170.09, 315.54, 170.51, 321.02]),
    ("2200p-2020", 1, [170.09, 726.87, 170.51, 731.61]),
    ("2200p-2020", 1, [182.84, 726.87, 183.26, 731.61]),
    ("2200p-2020", 1, [208.26, 315.54, 208.43, 318.65]),
    ("2200p-2020", 1, [208.26, 318.65, 208.68, 321.02]),
    ("2200p-2020", 1, [221.01, 315.54, 221.43, 321.02]),
    ("2200p-2020", 1, [272.22, 663.62, 335.36, 664.05]),
    ("2200p-2020", 1, [348.00, 113.81, 348.42, 115.09]),
    ("2200p-2020", 1, [348.36, 109.93, 348.42, 113.81]),
    ("2200p-2020", 1, [373.50, 109.51, 373.65, 109.93]),
    ("2200p-2020", 1, [373.50, 109.51, 373.65, 113.92]),
    ("2200p-2020", 1, [373.50, 113.92, 373.92, 115.09]),
    ("2200p-2020", 1, [386.25, 109.93, 386.67, 115.09]),
    ("2200p-2020", 1, [412.07, 663.62, 475.20, 664.05]),
    ("2200p-2020", 1, [43.84, 663.62, 131.95, 664.05]),
    ("2200p-2020", 1, [68.39, 360.38, 68.81, 361.80]),
    ("2200p-2020", 1, [77.35, 356.21, 81.14, 356.63]),
    ("2200p-2020", 1, [81.14, 356.63, 81.56, 361.80]),
    ("2200t-2020", 1, [144.70, 728.24, 145.12, 732.98]),
    ("2200t-2020", 1, [157.45, 316.91, 157.74, 319.81]),
    ("2200t-2020", 1, [157.45, 319.81, 157.87, 322.39]),
    ("2200t-2020", 1, [157.45, 728.24, 157.87, 732.98]),
    ("2200t-2020", 1, [170.09, 316.91, 170.51, 322.39]),
    ("2200t-2020", 1, [170.09, 728.24, 170.51, 732.98]),
    ("2200t-2020", 1, [182.84, 728.24, 183.26, 732.98]),
    ("2200t-2020", 1, [208.26, 316.91, 208.43, 320.02]),
    ("2200t-2020", 1, [208.26, 320.02, 208.68, 322.39]),
    ("2200t-2020", 1, [221.01, 316.91, 221.43, 322.39]),
    ("2200t-2020", 1, [272.22, 664.99, 335.36, 665.42]),
    ("2200t-2020", 1, [348.00, 115.18, 348.42, 116.46]),
    ("2200t-2020", 1, [348.36, 111.30, 348.42, 115.18]),
    ("2200t-2020", 1, [373.50, 110.88, 373.65, 111.30]),
    ("2200t-2020", 1, [373.50, 110.88, 373.65, 115.29]),
    ("2200t-2020", 1, [373.50, 115.29, 373.92, 116.46]),
    ("2200t-2020", 1, [386.25, 111.30, 386.67, 116.46]),
    ("2200t-2020", 1, [412.07, 664.99, 475.20, 665.42]),
    ("2200t-2020", 1, [43.84, 664.99, 131.95, 665.42]),
    ("2200t-2020", 1, [68.39, 361.75, 68.81, 363.17]),
    ("2200t-2020", 1, [77.35, 357.58, 81.14, 358.00]),
    ("2200t-2020", 1, [81.14, 358.00, 81.56, 363.17]),
];

/// White rules that a line drawn after them covers at their middle, with
/// every stored rectangle drawn on its own and with the fills joined alike,
/// so they are neither drawn nor left out. Page 1 of 2200A, 2200P and 2200T:
/// the upright at 297.20..297.62 runs whole through the rule across the page
/// at y 648. Page 1 of 2200C: the same upright through the rule at y 641.39,
/// and the uprights at 195.49, 322.61 and 424.29 through the short rules at
/// y 119.83..121.20; the right side of Item 2's "Yes" box, which reaches the
/// line under the row, through the rule at x 233.66.
const RULES_COVERED: &[(&str, usize, Bounds)] = &[
    ("2200a-2020", 1, [43.84, 648.03, 550.99, 648.45]),
    ("2200c-2018", 1, [43.84, 641.39, 550.99, 641.81]),
    ("2200c-2018", 1, [195.49, 119.83, 195.91, 121.20]),
    ("2200c-2018", 1, [233.66, 124.14, 234.08, 126.16]),
    ("2200c-2018", 1, [322.61, 119.83, 323.03, 121.20]),
    ("2200c-2018", 1, [424.29, 119.83, 424.71, 121.20]),
    ("2200p-2020", 1, [43.84, 648.13, 550.99, 648.56]),
    ("2200t-2020", 1, [43.84, 649.50, 550.99, 649.93]),
];

/// With every stored rectangle drawn on its own (`layout_pieces`) and with
/// the fills joined (`layout`), the same paint is on top at every point of
/// a half-point grid over every page, but in the hairs that now belong to an
/// area (where bare or white paper showed), in the strips where a fill now
/// reaches a line, where a fill of nearly one colour took the colour of the
/// fill it touches, and on the lighter rules that are not drawn. Nothing but
/// fills differs between the two, and no fill wider than an ordinary ruled
/// line goes.
#[test]
fn the_same_paint_is_on_top_everywhere_but_in_the_former_hairs_and_on_the_rules_not_drawn() {
    let mut not_drawn: BTreeSet<(String, usize, String)> = BTreeSet::new();
    let mut changed = Vec::new();
    let (mut points, mut in_hairs, mut on_rules) = (0_usize, 0_usize, 0_usize);
    let (mut in_rims, mut near_colours) = (0_usize, 0_usize);
    let mut next_white_width = f64::INFINITY;
    let mut covered_rules: BTreeSet<(String, usize, String)> = BTreeSet::new();
    for_each_document(|slug, sample, filled| {
        let pieces = layout_pieces(filled).expect("layout");
        // As `layout` joins them.
        let mut joined = pieces.clone();
        for page in &mut joined {
            join_fill_areas(&mut page.ops);
        }
        for (index, (before, after)) in pieces.iter().zip(&joined).enumerate() {
            let name = format!("{slug} {sample} p{}", index + 1);
            let rest = |page: &'_ PageOps| -> Vec<Op> {
                page.ops
                    .iter()
                    .filter(|op| !matches!(shape(op), Shape::Fill(colour, ..) if !ink(colour)))
                    .cloned()
                    .collect()
            };
            assert!(
                rest(before) == rest(after),
                "{name}: more than fills differ"
            );
            let (old, new) = (fills(&before.ops), fills(&after.ops));
            let (old_placed, new_placed) = (ByPlace::new(&old), ByPlace::new(&new));
            for (form, page, b) in RULES_COVERED
                .iter()
                .filter(|(form, page, _)| *form == slug && *page == index + 1)
            {
                let (x, y) = ((b[0] + b[2]) / 2.0, (b[1] + b[3]) / 2.0);
                assert!(
                    old.iter()
                        .any(|fill| !ink(fill.colour) && place(&fill.b) == place(b)),
                    "{name}: no rule at {}",
                    place(b)
                );
                let covered =
                    |placed: &ByPlace<'_>| placed.top(x, y).is_some_and(|top| ink(top.colour));
                assert!(
                    covered(&old_placed) && covered(&new_placed),
                    "{name}: no line is on top at the middle of the rule at {}",
                    place(b)
                );
                covered_rules.insert(((*form).to_owned(), *page, place(b)));
            }
            let mut rules: Vec<Bounds> = Vec::new();
            for fill in old.iter().filter(|fill| !ink(fill.colour)) {
                let b = &fill.b;
                let width = (b[2] - b[0]).min(b[3] - b[1]) / fill.scale;
                let (x, y) = ((b[0] + b[2]) / 2.0, (b[1] + b[3]) / 2.0);
                let shows = |placed: &ByPlace<'_>| {
                    placed.top(x, y).is_some_and(|top| {
                        top.colour == fill.colour || near(top.colour, fill.colour)
                    })
                };
                if fill.colour == WHITE && width > WIDEST_RULE + 1e-6 {
                    next_white_width = next_white_width.min(width);
                }
                if shows(&old_placed) && !shows(&new_placed) {
                    assert!(
                        width <= WIDEST_RULE + 1e-6,
                        "{name}: a fill {width:.2} wide at {} is not drawn",
                        place(b)
                    );
                    rules.push(*b);
                    not_drawn.insert((slug.to_owned(), index + 1, place(b)));
                }
            }
            let (cols, was) = on_top(before);
            let (_, is) = on_top(after);
            for (at, (old_cell, new_cell)) in was.iter().zip(&is).enumerate() {
                points += 1;
                if old_cell == new_cell {
                    continue;
                }
                let x = ((at % cols) as f64 + 0.5) * GRID_PT;
                let y = ((at / cols) as f64 + 0.5) * GRID_PT;
                let colour = [
                    (new_cell >> 56) as u8,
                    (new_cell >> 48) as u8,
                    (new_cell >> 40) as u8,
                ];
                if rules
                    .iter()
                    .any(|b| b[0] <= x && x <= b[2] && b[1] <= y && y <= b[3])
                {
                    on_rules += 1;
                } else if old_cell >> 40 == 0xFF_FFFF && in_a_hair(&old_placed, colour, x, y) {
                    // What showed in the hair was bare or white paper.
                    in_hairs += 1;
                } else if old_cell >> 40 == 0xFF_FFFF && in_a_rim(&old_placed, colour, x, y) {
                    in_rims += 1;
                } else if near(
                    [
                        (old_cell >> 56) as u8,
                        (old_cell >> 48) as u8,
                        (old_cell >> 40) as u8,
                    ],
                    colour,
                ) {
                    near_colours += 1;
                } else {
                    changed.push(format!(
                        "{name} at {x:.2} {y:.2}: {old_cell:016x} -> {new_cell:016x}"
                    ));
                }
            }
        }
    });
    assert!(points > 1_000_000_000, "{points} points");
    assert!(
        changed.is_empty(),
        "{} of {points} points changed ({in_hairs} in hairs, {in_rims} in rims, {near_colours} of near colours, {on_rules} on rules):\n{}",
        changed.len(),
        changed
            .iter()
            .take(60)
            .cloned()
            .collect::<Vec<_>>()
            .join("\n")
    );
    let named: BTreeSet<(String, usize, String)> = RULES_NOT_DRAWN
        .iter()
        .map(|(slug, page, b)| ((*slug).to_owned(), *page, place(b)))
        .collect();
    let entry = |(slug, page, at): &(String, usize, String)| {
        format!("    (\"{slug}\", {page}, [{}]),", at.replace(' ', ", "))
    };
    let unnamed: Vec<String> = not_drawn.difference(&named).map(entry).collect();
    let drawn: Vec<String> = named.difference(&not_drawn).map(entry).collect();
    assert!(
        unnamed.is_empty() && drawn.is_empty(),
        "rules not drawn ({in_hairs} points in hairs, {on_rules} on rules)\nnot named:\n{}\nnamed but drawn:\n{}",
        unnamed.join("\n"),
        drawn.join("\n")
    );
    assert_eq!(
        covered_rules.len(),
        RULES_COVERED.len(),
        "covered rules found: {covered_rules:?}"
    );
    // The nearest white fill above the limit: the white between the two
    // strokes of a double line, 0.76 on the additional sheets of 1800 and
    // 1801. Every white box and backing is wider still.
    assert!(next_white_width >= 0.76 - 1e-6, "{next_white_width}");
}

/// Where the edge of a box prints as a line a little way off, the box has its
/// own colour up to that line on every side: no strip of the ground lies
/// between the two, whatever is painted after the box.
#[test]
fn a_box_has_its_own_colour_up_to_the_line_its_edge_prints_as() {
    let near = |a: [u8; 3], b: [u8; 3]| a.iter().zip(&b).all(|(a, b)| a.abs_diff(*b) < NEAR_COLOUR);
    let (mut looked_at, mut faults) = (0_usize, BTreeSet::new());
    for_each_document(|slug, sample, filled| {
        let laid = layout(filled).expect("layout");
        let lines = crate::ops::lines_after_edges(filled);
        let stored = crate::ops::stored_pieces(filled);
        let mut moves = crate::ops::edge_moves(filled);
        for ((moves, stored), (lines, _)) in moves.iter_mut().zip(&stored).zip(&lines) {
            moves.extend(double_edges::left_out(stored, lines));
        }
        let pages = form_pages(filled, &laid);
        for (number, ((page, ops), moves)) in pages.iter().zip(&moves).enumerate() {
            let fills = fills(&ops.ops);
            let placed = ByPlace::new(&fills);
            let [right, _, _, down, x, y] = page.transform;
            for moved in moves {
                let ([x0, y0, x1, y1], into) = (moved.from, moved.into);
                let upright = x1 - x0 < y1 - y0;
                let (length, edge, line) = if upright {
                    ((y0, y1), (x0, x1), (into[0], into[2]))
                } else {
                    ((x0, x1), (y0, y1), (into[1], into[3]))
                };
                // The box lies on the side of its edge away from the line.
                let (start, inside) = if line.0 + line.1 < edge.0 + edge.1 {
                    (line.1, edge.1 + 0.3)
                } else {
                    (line.0, edge.0 - 0.3)
                };
                if (start - inside).abs() < 0.35 {
                    continue;
                }
                for part in [0.12, 0.37, 0.63, 0.88] {
                    let along = length.0 + (length.1 - length.0) * part;
                    let on_top = |across: f64| {
                        let (at_x, at_y) = if upright {
                            (across, along)
                        } else {
                            (along, across)
                        };
                        let top = placed.top(at_x * right + x, at_y * down + y);
                        top.map_or(WHITE, |fill| fill.colour)
                    };
                    let own = on_top(inside);
                    if ink(own) {
                        continue;
                    }
                    looked_at += 1;
                    let strip = (1..10)
                        .map(|step| start + (inside - start) * f64::from(step) / 10.0)
                        .find(|across| {
                            let colour = on_top(*across);
                            !ink(colour) && !near(colour, own)
                        });
                    if let Some(across) = strip {
                        faults.insert(format!(
                            "{slug} {sample} p{}: {:?} at {across:.2} between the line {into:.2?} and the box from {:.2?}, which is {own:?} ",
                            number + 1,
                            on_top(across),
                            moved.from,
                        ));
                    }
                }
            }
        }
    });
    assert!(looked_at > 10_000, "only {looked_at} places looked at");
    assert!(
        faults.is_empty(),
        "{} of {looked_at} places:\n{}",
        faults.len(),
        faults
            .iter()
            .take(60)
            .cloned()
            .collect::<Vec<_>>()
            .join("\n")
    );
}

/// Each operation that paints, as it lies on the page inside its clips: its
/// place in the order, its page bounds and whether it paints ink.
struct Laid {
    index: usize,
    b: Bounds,
    ink: bool,
}

/// The operations of a page that paint, by the 24 pt cell they lie in.
struct LaidOut {
    laid: Vec<Laid>,
    cells: HashMap<(i64, i64), Vec<usize>>,
}

impl LaidOut {
    fn of(page: &PageOps) -> Self {
        let mut laid = Vec::new();
        let mut clips: Vec<Bounds> = Vec::new();
        for (index, op) in page.ops.iter().enumerate() {
            let (b, paints_ink) = match shape(op) {
                Shape::Fill(colour, b, _) => (b, ink(colour)),
                Shape::Other(b, colour) => (b, colour.is_some_and(ink)),
                Shape::NotOpaque(b) => (b, false),
                Shape::Text => continue,
                Shape::Clip(b) => {
                    clips.push(clipped(b, &clips));
                    continue;
                }
                Shape::PopClip => {
                    clips.pop();
                    continue;
                }
            };
            let b = clipped(b, &clips);
            if b[0] <= b[2] && b[1] <= b[3] {
                laid.push(Laid {
                    index,
                    b,
                    ink: paints_ink,
                });
            }
        }
        let mut cells: HashMap<(i64, i64), Vec<usize>> = HashMap::new();
        for (at, piece) in laid.iter().enumerate() {
            for across in cell(piece.b[0])..=cell(piece.b[2]) {
                for down in cell(piece.b[1])..=cell(piece.b[3]) {
                    cells.entry((across, down)).or_default().push(at);
                }
            }
        }
        Self { laid, cells }
    }

    /// The operation drawn last over the point paints ink.
    fn ink_on_top(&self, x: f64, y: f64) -> bool {
        self.cells
            .get(&(cell(x), cell(y)))
            .into_iter()
            .flatten()
            .map(|at| &self.laid[*at])
            .filter(|piece| {
                piece.b[0] <= x && x <= piece.b[2] && piece.b[1] <= y && y <= piece.b[3]
            })
            .max_by_key(|piece| piece.index)
            .is_some_and(|piece| piece.ink)
    }
}

/// At the middle of every ink rectangle of every page, ink is on top with the
/// fills joined wherever it is on top with every stored rectangle drawn on
/// its own: no fill is drawn over a line, however thin, in the drawing
/// operations themselves (the paint check reads a half-point grid).
#[test]
fn ink_stays_on_top_at_the_middle_of_every_ink_rectangle_on_every_page() {
    let mut lines = 0_usize;
    let mut found = Vec::new();
    for_each_document(|slug, sample, filled| {
        let pieces = layout_pieces(filled).expect("layout");
        let mut joined = pieces.clone();
        for page in &mut joined {
            join_fill_areas(&mut page.ops);
        }
        for (index, (before, after)) in pieces.iter().zip(&joined).enumerate() {
            let (was, is) = (LaidOut::of(before), LaidOut::of(after));
            for op in &after.ops {
                let Shape::Fill(colour, b, _) = shape(op) else {
                    continue;
                };
                if !ink(colour) {
                    continue;
                }
                lines += 1;
                let (x, y) = ((b[0] + b[2]) / 2.0, (b[1] + b[3]) / 2.0);
                if was.ink_on_top(x, y) && !is.ink_on_top(x, y) {
                    found.push(format!(
                        "{slug} {sample} p{}: a fill covers the middle of the ink at {}",
                        index + 1,
                        place(&b)
                    ));
                }
            }
        }
    });
    assert!(lines > 100_000, "{lines} ink rectangles");
    assert!(
        found.is_empty(),
        "{} of {lines}:\n{}",
        found.len(),
        found
            .iter()
            .take(40)
            .cloned()
            .collect::<Vec<_>>()
            .join("\n")
    );
}

/// Screen sizes: 110, 144 and 220 dpi, and a zoom between them.
const SCREEN_DPI: [f64; 4] = [110.0, 144.0, 157.3, 220.0];

const NO_COLOUR: u64 = u64::MAX;
const EVERY_POINT: u64 = (1 << 25) - 1;

/// Per pixel of a raster at `dpi`, the colour it must have by the operations
/// alone, or `NO_COLOUR`: each of 25 points spread over the pixel, its
/// corners and edges included, lies in fills of one colour drawn after
/// everything else that touches the pixel. Text is not looked at.
fn pixels_of_one_colour(page: &PageOps, width: usize, height: usize, dpi: f64) -> Vec<u64> {
    let px = 72.0 / dpi;
    let key = |colour: [u8; 3]| {
        (u64::from(colour[0]) << 16) | (u64::from(colour[1]) << 8) | u64::from(colour[2])
    };
    let mut pixels = vec![(key(WHITE) << 32) | EVERY_POINT; width * height];
    // Which of the five points across a pixel lie within from..=to.
    let bits = |pixel: usize, from: f64, to: f64| -> u64 {
        (0..5_u32)
            .filter(|point| {
                let at = (pixel as f64 + f64::from(*point) / 4.0) * px;
                at >= from - 1e-6 && at <= to + 1e-6
            })
            .fold(0, |bits, point| bits | (1 << point))
    };
    let touched = |from: f64, to: f64, count: usize, margin: f64| {
        let first = (((from - margin) / px).floor().max(0.0) as usize).min(count);
        let end = (((to + margin) / px).ceil().max(0.0) as usize).min(count);
        first..end.max(first)
    };
    let mut clips: Vec<Bounds> = Vec::new();
    for op in &page.ops {
        match shape(op) {
            Shape::Fill(colour, b, _) => {
                let b = clipped(b, &clips);
                if b[2] - b[0] <= 1e-6 || b[3] - b[1] <= 1e-6 {
                    continue;
                }
                let colour = key(colour);
                let whole = (colour << 32) | EVERY_POINT;
                let across: Vec<(usize, u64)> = touched(b[0], b[2], width, -1e-6)
                    .map(|pixel| (pixel, bits(pixel, b[0], b[2]) * 0x10_8421))
                    .collect();
                let inner = across.iter().position(|(_, bits)| *bits == EVERY_POINT);
                let inner_end = across.iter().rposition(|(_, bits)| *bits == EVERY_POINT);
                for row in touched(b[1], b[3], height, -1e-6) {
                    let down = (0..5_u32)
                        .filter(|point| (bits(row, b[1], b[3]) >> point) & 1 == 1)
                        .fold(0_u64, |mask, point| mask | (0x1F << (5 * point)));
                    let all_down = down == EVERY_POINT;
                    for (at, (pixel, bits)) in across.iter().enumerate() {
                        if all_down
                            && inner.is_some_and(|inner| at >= inner)
                            && inner_end.is_some_and(|end| at <= end)
                        {
                            continue;
                        }
                        let cell = &mut pixels[row * width + pixel];
                        let mask = down & bits;
                        *cell = if *cell != NO_COLOUR && *cell >> 32 == colour {
                            *cell | mask
                        } else {
                            (colour << 32) | mask
                        };
                    }
                    if let (true, Some(inner), Some(end)) = (all_down, inner, inner_end) {
                        pixels[row * width + across[inner].0..=row * width + across[end].0]
                            .fill(whole);
                    }
                }
            }
            Shape::Other(b, _) | Shape::NotOpaque(b) => {
                let b = clipped(b, &clips);
                if b[2] < b[0] || b[3] < b[1] {
                    continue;
                }
                let across = touched(b[0], b[2], width, 0.05);
                for row in touched(b[1], b[3], height, 0.05) {
                    pixels[row * width + across.start..row * width + across.end].fill(NO_COLOUR);
                }
            }
            Shape::Text => {}
            Shape::Clip(b) => clips.push(clipped(b, &clips)),
            Shape::PopClip => {
                clips.pop();
            }
        }
    }
    pixels
}

/// The pixels the raster painter gives another colour than the one the
/// operations give them (`pixels_of_one_colour`): how many pixels have one
/// colour by the operations, where the painter differs, and how many pixels of
/// ink differ (lines and their pieces, counted apart).
fn off_colour_pixels(page: &PageOps, dpi: f64) -> (usize, Vec<String>, usize) {
    let page = PageOps {
        size_pt: page.size_pt,
        ops: page
            .ops
            .iter()
            .filter(|op| !matches!(op, Op::Text(_)))
            .cloned()
            .collect(),
    };
    let raster = crate::raster::rasterize_page(&page, dpi).expect("raster");
    let (width, height) = (raster.width_px as usize, raster.height_px as usize);
    let expected = pixels_of_one_colour(&page, width, height, dpi);
    let (mut of_one_colour, mut off, mut off_ink) = (0, Vec::new(), 0);
    for (at, (cell, got)) in expected
        .iter()
        .zip(raster.rgba.as_chunks::<4>().0)
        .enumerate()
    {
        if *cell == NO_COLOUR || cell & EVERY_POINT != EVERY_POINT {
            continue;
        }
        of_one_colour += 1;
        let want = [(cell >> 48) as u8, (cell >> 40) as u8, (cell >> 32) as u8];
        if want
            .iter()
            .zip(got)
            .all(|(want, got)| want.abs_diff(*got) <= 1)
        {
            continue;
        }
        if ink(want) {
            off_ink += 1;
        } else {
            off.push(format!(
                "pixel {} {} (at {:.1} {:.1} pt): #{:02x}{:02x}{:02x} by the operations, #{:02x}{:02x}{:02x} painted",
                at % width,
                at / width,
                (at % width) as f64 * 72.0 / dpi,
                (at / width) as f64 * 72.0 / dpi,
                want[0],
                want[1],
                want[2],
                got[0],
                got[1],
                got[2],
            ));
        }
    }
    (of_one_colour, off, off_ink)
}

/// The raster painter smooths edges as a screen does. At screen sizes, on
/// every page of every form, blank and with each print sample, each pixel
/// that lies wholly in fills of one colour has exactly that colour: no
/// lighter line crosses an area. A page whose operations but for its text
/// are those of a page already looked at is not painted again.
#[test]
fn at_screen_sizes_every_pixel_inside_fills_of_one_colour_has_that_colour() {
    use std::hash::{Hash, Hasher};

    let mut found = Vec::new();
    let mut seen = BTreeSet::new();
    let (mut pages, mut pixels, mut ink_pixels) = (0_usize, 0_usize, 0_usize);
    for_each_document(|slug, sample, filled| {
        for (index, page) in layout(filled).expect("layout").iter().enumerate() {
            let drawn: Vec<&Op> = page
                .ops
                .iter()
                .filter(|op| !matches!(op, Op::Text(_)))
                .collect();
            let mut hasher = std::collections::hash_map::DefaultHasher::new();
            serde_json::to_vec(&(page.size_pt, drawn))
                .expect("operations as JSON")
                .hash(&mut hasher);
            if !seen.insert(hasher.finish()) {
                continue;
            }
            pages += 1;
            for dpi in SCREEN_DPI {
                let (of_one_colour, off, off_ink) = off_colour_pixels(page, dpi);
                pixels += of_one_colour;
                ink_pixels += off_ink;
                if let Some(first) = off.first() {
                    found.push(format!(
                        "{slug} {sample} p{} at {dpi} dpi: {} pixels, the first {first}",
                        index + 1,
                        off.len()
                    ));
                }
            }
        }
    });
    assert!(
        pages > 90 && pixels > 800_000_000,
        "{pages} pages, {pixels} pixels"
    );
    assert!(
        found.is_empty(),
        "{pages} pages, {pixels} pixels of one colour ({ink_pixels} of ink are left to the lines):\n{}",
        found.join("\n")
    );
}

/// The check sees the stored pieces: with every stored rectangle drawn on
/// its own, the raster painter draws lighter lines through the grey areas of
/// 1602Q page 1 at every screen size.
#[test]
fn the_raster_check_finds_the_lines_between_stored_rectangles_drawn_on_their_own() {
    let sheet = crate::embedded_sheet("1602q-2019").expect("embedded sheet");
    let filled = crate::fill_sheet(&sheet, &BTreeMap::new()).expect("blank fill");
    let pieces = layout_pieces(&filled).expect("layout");
    for dpi in SCREEN_DPI {
        let (_, off, _) = off_colour_pixels(&pieces[0], dpi);
        assert!(off.len() > 1_000, "{} pixels at {dpi} dpi", off.len());
    }
}
