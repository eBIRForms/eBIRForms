//! Every blank a sheet draws has a box with a print key, or a name in [`NAMED`].
//!
//! A value for a blank without a box prints nowhere, and the form guide has
//! nothing to press there. The search sees three kinds of blanks:
//!
//! - a box to write in that has no print key;
//! - a white area closed in by grey or lines, with no words and no box on it;
//! - a line to write on, with free paper and no box over it.
//!
//! It skips a box the page data itself gives a reason for, in
//! `not_joined_cells`. It does not see a blank that shares one white area with
//! words: there `every_drawn_official_field_prints_or_has_a_reason` in
//! bir-app-api starts from the fields of BIR's program instead.

mod support;

use std::collections::BTreeSet;

use bir_sheet::{FormPageData, RuleData, SheetData, arimo_width_pt};
use support::sheet_data;

/// A place on a page: form, page, its left and top edge, its width and height,
/// and how many blanks it holds.
type Place = (&'static str, usize, [f64; 4], usize);

/// The blanks no field of the form fills in: what they are, and where.
const NAMED: &[(&str, &[Place])] = &[
    (
        "a line to sign on, the signer's name, title or TIN",
        &[
            ("0605-1999", 1, [30.0, 634.0, 479.0, 14.0], 3),
            ("0619e-2018", 1, [18.0, 533.0, 575.0, 12.0], 2),
            ("0619f-2018", 1, [18.0, 547.0, 575.0, 12.0], 2),
            ("1600-pt-2018", 1, [29.0, 666.0, 567.0, 11.0], 2),
            ("1600-vt-2018", 1, [29.0, 675.0, 566.0, 12.0], 2),
            ("1600wp-2010", 1, [53.0, 673.0, 510.0, 41.0], 6),
            ("1601-fq-2020", 1, [18.0, 708.0, 576.0, 12.0], 2),
            ("1601c-2018", 1, [18.0, 712.0, 576.0, 10.0], 2),
            ("1601eq-2019", 1, [18.0, 695.0, 576.0, 12.0], 2),
            ("1603q-2018", 1, [18.0, 637.0, 576.0, 8.0], 2),
            ("1604c-2018", 1, [23.0, 842.0, 569.0, 10.0], 2),
            ("1604e-2018", 1, [23.0, 796.0, 569.0, 10.0], 2),
            ("1604f-2018", 1, [15.0, 847.0, 576.0, 10.0], 2),
            ("1606-2018", 1, [28.0, 648.0, 566.0, 12.0], 2),
            ("1700-2018", 1, [13.0, 703.0, 469.0, 30.0], 1),
            ("1701a-2018", 1, [14.0, 685.0, 451.0, 39.0], 1),
            ("1702ex-2018", 1, [17.0, 630.0, 502.0, 70.0], 6),
            ("1702q-2018", 1, [17.0, 641.0, 502.0, 72.0], 6),
            ("1706-2018", 1, [22.0, 673.0, 566.0, 12.0], 2),
            ("1707-2021", 1, [18.0, 687.0, 576.0, 12.0], 2),
            ("1707a-2021", 1, [18.0, 670.0, 576.0, 12.0], 2),
            ("1800-2018", 1, [18.0, 692.0, 566.0, 12.0], 2),
            ("2000-dst-2018", 1, [24.0, 658.0, 561.0, 12.0], 2),
            ("2000-ot-2018", 1, [24.0, 686.0, 561.0, 12.0], 2),
            ("2200a-2020", 1, [17.0, 707.0, 578.0, 11.0], 2),
            ("2200an-2018", 1, [19.0, 689.0, 575.0, 11.0], 2),
            ("2200c-2018", 1, [17.0, 700.0, 578.0, 10.0], 2),
            ("2200m-2018", 1, [18.0, 686.0, 576.0, 12.0], 2),
            ("2200p-2020", 1, [17.0, 705.0, 578.0, 13.0], 2),
            ("2200t-2020", 1, [17.0, 710.0, 578.0, 10.0], 2),
            ("2550m-2007", 1, [42.0, 706.0, 510.0, 75.0], 9),
            ("2550q-2024", 1, [23.0, 653.0, 569.0, 11.0], 2),
            ("2551q-2018", 1, [24.0, 662.0, 566.0, 11.0], 2),
            ("2552-2018", 1, [23.0, 695.0, 571.0, 12.0], 2),
            ("2553-1999", 1, [76.0, 690.0, 475.0, 14.0], 2),
        ],
    ),
    (
        "the tax agent's accreditation, which the official program does not take",
        &[
            ("1600-pt-2018", 1, [128.0, 692.0, 469.0, 20.0], 3),
            ("1600-vt-2018", 1, [128.0, 701.0, 469.0, 21.0], 3),
            ("1604c-2018", 1, [137.0, 870.0, 456.0, 23.0], 3),
            ("1604e-2018", 1, [137.0, 824.0, 457.0, 24.0], 3),
            ("1604f-2018", 1, [129.0, 875.0, 463.0, 22.0], 3),
            ("1606-2018", 1, [140.0, 677.0, 455.0, 21.0], 3),
            ("2200m-2018", 1, [131.0, 716.0, 464.0, 21.0], 3),
            ("2200t-2020", 1, [117.0, 737.0, 479.0, 20.0], 3),
            ("2552-2018", 1, [136.0, 721.0, 459.0, 22.0], 3),
        ],
    ),
    (
        "Details of Payment, filled in where the tax is paid",
        &[
            ("1600-pt-2018", 1, [28.0, 742.0, 569.0, 88.0], 28),
            ("1600-vt-2018", 1, [28.0, 749.0, 569.0, 88.0], 28),
            ("1600wp-2010", 1, [87.0, 757.0, 389.0, 56.0], 18),
            ("1601-fq-2020", 1, [275.0, 783.0, 117.0, 86.0], 12),
            ("1601eq-2019", 1, [118.0, 772.0, 477.0, 83.0], 16),
            ("1603q-2018", 1, [275.0, 716.0, 117.0, 91.0], 12),
            ("1606-2018", 1, [26.0, 732.0, 569.0, 84.0], 28),
            ("1700-2018", 1, [13.0, 766.0, 585.0, 85.0], 24),
            ("1701a-2018", 1, [14.0, 759.0, 585.0, 85.0], 24),
            ("1701ms-2024", 1, [14.0, 783.0, 583.0, 63.0], 24),
            ("1702ex-2018", 1, [17.0, 723.0, 578.0, 90.0], 24),
            ("1702q-2018", 1, [17.0, 738.0, 578.0, 91.0], 24),
            ("2000-dst-2018", 1, [388.0, 738.0, 199.0, 86.0], 4),
            ("2200m-2018", 1, [17.0, 760.0, 578.0, 74.0], 29),
            ("2550m-2007", 1, [91.0, 811.0, 394.0, 61.0], 23),
            ("2551q-2018", 1, [23.0, 750.0, 568.0, 87.0], 28),
            ("2552-2018", 1, [22.0, 769.0, 573.0, 86.0], 29),
            ("2553-1999", 1, [83.0, 759.0, 433.0, 77.0], 18),
        ],
    ),
    (
        "an item the official program has no field for",
        &[
            ("1600wp-2010", 1, [208.0, 433.0, 17.0, 11.0], 1),
            ("1600wp-2010", 1, [307.0, 433.0, 17.0, 11.0], 1),
            ("1600wp-2010", 1, [336.0, 223.0, 253.0, 19.0], 1),
            ("1601eq-2019", 1, [390.0, 487.0, 205.0, 19.0], 2),
            ("1706-2018", 2, [308.0, 536.0, 272.0, 28.0], 4),
        ],
    ),
    (
        "an alphalist, sent as a file",
        &[
            ("1604e-2018", 2, [22.0, 219.0, 570.0, 58.0], 23),
            ("1604e-2018", 2, [22.0, 340.0, 570.0, 56.0], 24),
            ("1604f-2018", 2, [21.0, 188.0, 578.0, 47.0], 32),
            ("1604f-2018", 2, [21.0, 289.0, 578.0, 47.0], 27),
            ("1604f-2018", 2, [21.0, 391.0, 578.0, 46.0], 25),
        ],
    ),
    (
        "part of an attachment that is a format only",
        &[
            ("1600-pt-2018", 2, [50.0, 193.0, 20.0, 77.0], 5),
            ("1600-vt-2018", 2, [52.0, 185.0, 20.0, 77.0], 5),
            ("1600wp-2010", 1, [536.0, 445.0, 15.0, 11.0], 1),
        ],
    ),
    (
        "BCS No./Item No., filled in by the BIR",
        &[("0605-1999", 1, [321.0, 186.0, 255.0, 19.0], 1)],
    ),
    (
        "the white strip between two frames",
        &[("1604f-2018", 1, [200.0, 124.0, 217.0, 8.0], 1)],
    ),
    (
        "a further buyer, seller or property: the official program takes one",
        &[
            ("1606-2018", 1, [40.0, 202.0, 555.0, 28.0], 6),
            ("1606-2018", 1, [40.0, 268.0, 555.0, 28.0], 6),
            ("1606-2018", 2, [40.0, 156.0, 555.0, 61.0], 12),
            ("1606-2018", 2, [40.0, 261.0, 555.0, 59.0], 19),
        ],
    ),
    (
        "a tax due printed as 0",
        &[
            ("1702ex-2018", 1, [411.0, 476.0, 184.0, 22.0], 1),
            ("1702ex-2018", 2, [411.0, 508.0, 184.0, 23.0], 1),
        ],
    ),
    (
        "the ATC of a Total row",
        &[("2307-2018", 1, [177.0, 502.0, 43.0, 183.0], 2)],
    ),
];

/// Dots a point is painted with.
const DOTS: f64 = 2.0;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Dot {
    Paper,
    Ink,
    Tint,
    Boxed,
}

#[derive(Clone, Copy, Debug)]
struct Area {
    left: f64,
    top: f64,
    right: f64,
    foot: f64,
}

impl Area {
    fn new([x, y, w, h]: [f64; 4]) -> Self {
        Self {
            left: x,
            top: y,
            right: x + w,
            foot: y + h,
        }
    }

    /// The same area behind a rule's matrix. The sheets only move and scale.
    fn moved(self, [a, _, _, d, e, f]: [f64; 6]) -> Self {
        let (x, other_x) = (a * self.left + e, a * self.right + e);
        let (y, other_y) = (d * self.top + f, d * self.foot + f);
        Self {
            left: x.min(other_x),
            top: y.min(other_y),
            right: x.max(other_x),
            foot: y.max(other_y),
        }
    }

    fn width(self) -> f64 {
        self.right - self.left
    }

    fn height(self) -> f64 {
        self.foot - self.top
    }

    /// The width and height two areas share, zero where they are apart.
    fn shared(self, other: Self) -> (f64, f64) {
        let width = self.right.min(other.right) - self.left.max(other.left);
        let height = self.foot.min(other.foot) - self.top.max(other.top);
        (width.max(0.0), height.max(0.0))
    }

    fn holds_middle_of(self, other: Self) -> bool {
        let x = (other.left + other.right) / 2.0;
        let y = (other.top + other.foot) / 2.0;
        (self.left..=self.right).contains(&x) && (self.top..=self.foot).contains(&y)
    }

    /// Its columns and rows of dots. Ink takes every dot it touches, so the
    /// thinnest line closes an area.
    fn dots(self, ink: bool) -> (std::ops::Range<usize>, std::ops::Range<usize>) {
        let (from, to): (fn(f64) -> f64, fn(f64) -> f64) = if ink {
            (|at| (at + 0.02).floor(), |at| (at - 0.02).ceil())
        } else {
            (|at| (at + 0.5).floor(), |at| (at + 0.5).floor())
        };
        let span = |start: f64, end: f64| {
            let start = from(start * DOTS).max(0.0) as usize;
            let end = to(end * DOTS).max(0.0) as usize;
            start..end.max(start + usize::from(ink))
        };
        (span(self.left, self.right), span(self.top, self.foot))
    }
}

/// What a page draws and prints, seen as dots.
struct Drawn {
    columns: usize,
    rows: usize,
    dots: Vec<Dot>,
    /// Its thin black lines across.
    lines: Vec<Area>,
    words: Vec<Area>,
}

impl Drawn {
    fn new(page: &FormPageData) -> Self {
        let columns = (page.width * DOTS).ceil() as usize;
        let rows = (page.height * DOTS).ceil() as usize;
        let mut drawn = Self {
            columns,
            rows,
            dots: vec![Dot::Paper; columns * rows],
            lines: Vec::new(),
            words: words(page),
        };
        for rule in &page.rules {
            let (area, dot) = match rule {
                RuleData::Rect(rect) => {
                    let Some(dot) = tone(&rect.fill) else {
                        continue;
                    };
                    let area = Area::new([rect.x, rect.y, rect.w, rect.h]).moved(rect.matrix);
                    if dot == Dot::Ink && area.height() <= 1.6 && area.width() >= 4.0 {
                        drawn.lines.push(area);
                    }
                    (area, dot)
                }
                RuleData::Image(image) => {
                    let area = Area::new([image.x, image.y, image.w, image.h]);
                    (area.moved(image.matrix), Dot::Ink)
                }
                _ => continue,
            };
            drawn.paint(area, dot, |_| true);
        }
        drawn.join_lines();
        drawn
    }

    fn paint(&mut self, area: Area, dot: Dot, over: impl Fn(Dot) -> bool) {
        let (across, down) = area.dots(dot == Dot::Ink);
        for row in down.start..down.end.min(self.rows) {
            for column in across.start..across.end.min(self.columns) {
                let at = &mut self.dots[row * self.columns + column];
                if over(*at) {
                    *at = dot;
                }
            }
        }
    }

    /// A line may be drawn in pieces: the ones that go on are one line.
    fn join_lines(&mut self) {
        let row = |line: &Area| (line.top * 10.0).round();
        self.lines.sort_by(|a, b| {
            let by_row = row(a).total_cmp(&row(b));
            by_row.then(a.left.total_cmp(&b.left))
        });
        let mut joined: Vec<Area> = Vec::new();
        for line in &self.lines {
            match joined.last_mut() {
                Some(last)
                    if (last.top - line.top).abs() < 0.3
                        && (last.left..last.right + 1.0).contains(&line.left) =>
                {
                    last.right = last.right.max(line.right);
                    last.foot = last.foot.max(line.foot);
                }
                _ => joined.push(*line),
            }
        }
        self.lines = joined;
    }

    fn has_words(&self, area: Area) -> bool {
        self.words.iter().any(|words| {
            let (width, height) = words.shared(area);
            width > 0.5 && height > 0.8
        })
    }

    fn has_ink(&self, across: std::ops::Range<usize>, down: std::ops::Range<usize>) -> bool {
        let columns = across.start..across.end.min(self.columns);
        (down.start..down.end.min(self.rows)).any(|row| {
            columns
                .clone()
                .any(|column| self.dots[row * self.columns + column] == Dot::Ink)
        })
    }

    /// The white areas that grey, ink or a box closes in, the paper around the
    /// form left out. Letter boxes and frames that are not one rectangle are
    /// no blank.
    fn closed_areas(&self) -> Vec<Area> {
        let mut seen = vec![false; self.dots.len()];
        let mut areas = Vec::new();
        for start in 0..self.dots.len() {
            if seen[start] || self.dots[start] != Dot::Paper {
                continue;
            }
            seen[start] = true;
            let mut next = vec![start];
            let mut count = 0usize;
            let (mut left, mut right) = (self.columns, 0);
            let (mut top, mut foot) = (self.rows, 0);
            while let Some(at) = next.pop() {
                let (row, column) = (at / self.columns, at % self.columns);
                count += 1;
                (left, right) = (left.min(column), right.max(column + 1));
                (top, foot) = (top.min(row), foot.max(row + 1));
                let beside = [
                    (column > 0).then(|| at - 1),
                    (column + 1 < self.columns).then_some(at + 1),
                    (row > 0).then(|| at - self.columns),
                    (row + 1 < self.rows).then_some(at + self.columns),
                ];
                for at in beside.into_iter().flatten() {
                    if !seen[at] && self.dots[at] == Dot::Paper {
                        seen[at] = true;
                        next.push(at);
                    }
                }
            }
            let around = start == 0;
            let whole = count as f64 >= 0.9 * ((right - left) * (foot - top)) as f64;
            if !around && whole {
                areas.push(Area {
                    left: left as f64 / DOTS,
                    top: top as f64 / DOTS,
                    right: right as f64 / DOTS,
                    foot: foot as f64 / DOTS,
                });
            }
        }
        areas
    }

    /// Whether a line stands free: no line, box or word touches its ends, and
    /// the paper over it is empty. The edges of boxes and frames do not.
    fn stands_free(&self, line: Area) -> bool {
        let (across, down) = line.dots(true);
        let beside = across.start.saturating_sub(3)..across.start;
        if self.has_ink(beside, down.clone())
            || self.has_ink(across.end..across.end + 3, down.clone())
        {
            return false;
        }
        let over = down.start.saturating_sub(4)..down.start.saturating_sub(1);
        let under = down.end + 1..down.end + 4;
        let closed = [across.start, across.end].into_iter().any(|end| {
            let near = end.saturating_sub(3)..end + 3;
            self.has_ink(near.clone(), over.clone()) || self.has_ink(near, under.clone())
        });
        let paper = down.start.saturating_sub(12)..down.start.saturating_sub(1);
        !closed && !self.has_ink(across.start + 2..across.end.saturating_sub(2), paper)
    }
}

fn tone(fill: &str) -> Option<Dot> {
    let digits = fill.strip_prefix('#')?;
    let red = match digits.len() {
        3 => u8::from_str_radix(&digits[..1].repeat(2), 16),
        _ => u8::from_str_radix(&digits[..2], 16),
    };
    Some(match red.expect("a colour in hex") {
        250.. => Dot::Paper,
        ..0x60 => Dot::Ink,
        _ => Dot::Tint,
    })
}

/// Where a page prints its words, as high as a capital letter.
fn words(page: &FormPageData) -> Vec<Area> {
    let printed = |text: &&bir_sheet::TextData| !text.text.trim().is_empty();
    page.captions
        .iter()
        .filter(printed)
        .map(|text| {
            let width = |part: &str| {
                arimo_width_pt(part, text.size)
                    + text.letter_spacing * part.chars().count() as f64
                    + text.word_spacing * part.matches(' ').count() as f64
            };
            let start = text.text.len() - text.text.trim_start().len();
            let left = text.x + width(&text.text[..start]);
            let [scale, _, _, _, right_by, down_by] = text.transform;
            let pivot = text.x + text.pivot[0];
            let at = |x: f64| pivot + scale * (x - pivot) + right_by;
            let foot = text.anchor_y + down_by;
            Area {
                left: at(left),
                top: foot - 0.7 * text.size,
                right: at(left + width(text.text.trim())),
                foot,
            }
        })
        .collect()
}

#[derive(Debug)]
struct Blank {
    page: usize,
    what: &'static str,
    area: Area,
}

/// The blanks of a form that no box with a print key covers and the page data
/// gives no reason for.
fn blanks(data: &SheetData) -> Vec<Blank> {
    let with_reason: BTreeSet<&str> = data
        .writer_cells
        .not_joined_cells
        .iter()
        .map(|row| row.html_id.as_str())
        .collect();
    let mut blanks = Vec::new();
    let pages = data.papers.iter().flat_map(|paper| &paper.pages);
    for (number, page) in (1..).zip(pages) {
        let mut drawn = Drawn::new(page);
        let mut push = |what, area| {
            blanks.push(Blank {
                page: number,
                what,
                area,
            });
        };
        let mut boxes = Vec::new();
        for cell in &page.cells {
            let slots = &cell.comb_slots;
            let input = !cell.inputs.is_empty() || slots.iter().any(|slot| slot.input.is_some());
            if input || cell.fillable() {
                let hit = cell.hit_box();
                let area = Area::new([hit.x, hit.y, hit.w, hit.h]);
                let keyed = cell.fillable() && !cell.writer_key.is_empty();
                boxes.push((cell.id.as_str(), area, keyed, input));
            }
        }
        for &(id, area, keyed, input) in &boxes {
            let small = area.width() < 4.0 || area.height() < 4.0;
            // BIR's own zeros and codes stand in letter boxes without an input.
            let printed = !input && drawn.has_words(area);
            if keyed || small || printed || with_reason.contains(id) {
                continue;
            }
            let under_others: f64 = boxes
                .iter()
                .filter(|(_, _, keyed, _)| *keyed)
                .map(|(_, other, ..)| {
                    let (width, height) = area.shared(*other);
                    width * height
                })
                .sum();
            if under_others < 0.5 * area.width() * area.height() {
                push("a box without a key", area);
            }
        }
        for line in &drawn.lines {
            let over = Area {
                top: line.top - 7.0,
                foot: line.top - 0.5,
                ..*line
            };
            let boxed: f64 = boxes
                .iter()
                .map(|(_, area, ..)| over.shared(*area))
                .filter(|(_, height)| *height > 3.0)
                .map(|(width, _)| width)
                .sum();
            if line.width() >= 14.0
                && line.top >= 12.0
                && boxed < 0.5 * line.width()
                && !drawn.has_words(over)
                && drawn.stands_free(*line)
            {
                push("a line to write on", *line);
            }
        }
        for (_, area, ..) in &boxes {
            drawn.paint(*area, Dot::Boxed, |dot| dot == Dot::Paper);
        }
        for area in drawn.closed_areas() {
            if area.width() >= 6.0 && area.height() >= 5.0 && !drawn.has_words(area) {
                push("a white area", area);
            }
        }
    }
    blanks
}

#[test]
fn every_drawn_blank_has_a_box_or_a_name() {
    let places: Vec<&Place> = NAMED.iter().flat_map(|(_, places)| *places).collect();
    let mut found = vec![0; places.len()];
    let mut unnamed = Vec::new();
    let slugs = bir_sheet::embedded_slugs();
    assert_eq!(slugs.len(), 44, "{slugs:?}");
    for slug in &slugs {
        for blank in blanks(&sheet_data(slug)) {
            let named = places.iter().position(|(form, page, at, _)| {
                form == slug && *page == blank.page && Area::new(*at).holds_middle_of(blank.area)
            });
            if let Some(place) = named {
                found[place] += 1;
                continue;
            }
            let Area { left, top, .. } = blank.area;
            let (width, height) = (blank.area.width(), blank.area.height());
            unnamed.push(format!(
                "{slug} page {}: {} at [{left:.1}, {top:.1}, {width:.1}, {height:.1}]",
                blank.page, blank.what
            ));
        }
    }
    let changed: Vec<String> = places
        .iter()
        .zip(&found)
        .filter(|((.., held), found)| held != *found)
        .map(|((form, page, at, held), found)| {
            format!("{form} page {page}, {at:?}: {found} blanks, {held} named")
        })
        .collect();
    assert!(
        unnamed.is_empty(),
        "{} blanks with neither a box nor a name:\n{}",
        unnamed.len(),
        unnamed.join("\n")
    );
    assert!(
        changed.is_empty(),
        "places that hold other blanks than NAMED says:\n{}",
        changed.join("\n")
    );
}

/// The search finds a blank of each kind as soon as its box is gone.
#[test]
fn a_blank_that_loses_its_box_is_found() {
    for (slug, what, taken) in [
        (
            "2550q-2024",
            "a white area",
            &["p2c254b", "p2c254c", "p2c256b"][..],
        ),
        (
            "2550m-2007",
            "a line to write on",
            &["p2c217b", "p2c223b"][..],
        ),
        ("1700-2018", "a white area", &["p1c13b", "p2c87b"][..]),
    ] {
        let mut data = sheet_data(slug);
        let named = blanks(&data).len();
        let mut areas = Vec::new();
        for page in data.papers.iter_mut().flat_map(|paper| &mut paper.pages) {
            page.cells.retain(|cell| {
                let gone = taken.contains(&cell.id.as_str());
                if gone {
                    let hit = cell.hit_box();
                    areas.push(Area::new([hit.x, hit.y - 1.0, hit.w, hit.h + 2.0]));
                }
                !gone
            });
        }
        assert_eq!(areas.len(), taken.len(), "{slug}");
        let found = blanks(&data);
        for area in areas {
            let seen = |blank: &Blank| blank.what == what && area.holds_middle_of(blank.area);
            assert!(found.iter().any(seen), "{slug}: {area:?} in {found:?}");
        }
        assert!(found.len() >= named + taken.len(), "{slug}");
    }

    let mut data = sheet_data("1701ms-2024");
    let named = blanks(&data).len();
    let mut cells = data.papers.iter_mut().flat_map(|paper| {
        let pages = paper.pages.iter_mut();
        pages.flat_map(|page| &mut page.cells)
    });
    let name = cells.find(|cell| cell.id == "p1c286").expect("Item 33");
    name.writer_key.clear();
    assert_eq!(blanks(&data).len(), named + 1, "a box that lost its key");
}
