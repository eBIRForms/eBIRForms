//! Rows as tall as their longest text needs.
//!
//! A text that does not fit its box prints whole in it, at the normal size,
//! on as many lines as it takes: its row grows with all its cells, and what
//! is under the row moves down. The fill says how much taller each box has to
//! be ([`crate::fill::fill_pages`]); the rows are stretched before the page is
//! cut into the pages it prints on ([`crate::grow`]).

use std::collections::{BTreeMap, BTreeSet};

use crate::grow::{
    LINE_MAX, rect_across, rule_extent, shift_cell, shift_rule, shift_text, text_extent,
};
use crate::metrics::{TextMeasure, is_breakable_whitespace, trim_wrap_end, trim_wrap_start};
use crate::model::{CellData, FormPageData, RuleData, TextData};

/// One CSS pixel: a row grows by whole ones, so every value under it keeps
/// its place on the pixel grid.
const PIXEL: f64 = 0.75;

/// How far over a row's bottom the line closing it starts, at most.
const CLOSING_REACH: f64 = 1.6;

/// What a text needs of its box beyond the height it has.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Taller {
    pub(crate) by: f64,
    /// From the text's first baseline to its last.
    pub(crate) block: f64,
}

/// The boxes that have to be taller, by cell id.
pub(crate) type TallerCells = BTreeMap<String, Taller>;

/// `text` on lines no wider than `room` at `size`, parted between words. A
/// word longer than a line is parted after a hyphen or a slash, or else where
/// the line is full.
pub(crate) fn wrap_lines(measure: &TextMeasure, room: f64, text: &str, size: f64) -> Vec<String> {
    let fits = |part: &str| measure.width(trim_wrap_end(part), size) <= room;
    let mut lines = Vec::new();
    let mut rest = trim_wrap_start(trim_wrap_end(text));
    while !rest.is_empty() {
        if fits(rest) {
            lines.push(rest.to_owned());
            break;
        }
        let mut full = 0;
        let mut word = None;
        let mut joint = None;
        for (at, ch) in rest.char_indices() {
            if is_breakable_whitespace(ch) {
                if at > 0 {
                    word = Some(at);
                }
                continue;
            }
            let end = at + ch.len_utf8();
            if !fits(&rest[..end]) {
                break;
            }
            full = end;
            if matches!(ch, '-' | '/') {
                joint = Some(end);
            }
        }
        // A line holds one character at least, however narrow its box.
        let one = rest.chars().next().map_or(rest.len(), char::len_utf8);
        let cut = word.or(joint).unwrap_or(full.max(one));
        lines.push(trim_wrap_end(&rest[..cut]).to_owned());
        rest = trim_wrap_start(&rest[cut..]);
    }
    lines
}

/// The parts of `text` a line can end after: its words, and what a hyphen or
/// a slash parts in them.
pub(crate) fn words(text: &str) -> impl Iterator<Item = &str> {
    text.split(is_breakable_whitespace)
        .flat_map(|word| word.split_inclusive(['-', '/']))
        .filter(|word| !word.is_empty())
}

fn whole_pixels(length: f64) -> f64 {
    (length / PIXEL).round() * PIXEL
}

/// A row to stretch: its top and bottom, by how much, and the texts that ask
/// for it, each with its block's height.
type TallRow = (f64, f64, f64, Vec<(String, f64)>);

/// Stretches the rows of `page` whose boxes `taller` names, the lowest first,
/// and returns each as the bottom it had and how far it grew.
/// A row that gets taller than `room` goes on over more pages: its captions
/// and other values stand on its first line. `checks` are the boxes to check.
pub(crate) fn stretch_rows(
    page: &mut FormPageData,
    taller: &TallerCells,
    checks: &BTreeSet<&str>,
    room: f64,
) -> Vec<(f64, f64)> {
    let mut rows: Vec<TallRow> = Vec::new();
    for cell in &page.cells {
        let Some(need) = taller.get(&cell.id) else {
            continue;
        };
        let bottom = cell.y + cell.h;
        match rows.iter_mut().find(|row| (row.1 - bottom).abs() < 1.0) {
            Some(row) => {
                row.0 = row.0.max(cell.y);
                row.2 = row.2.max(need.by);
                row.3.push((cell.id.clone(), need.block));
            }
            None => rows.push((cell.y, bottom, need.by, vec![(cell.id.clone(), need.block)])),
        }
    }
    rows.sort_by(|a, b| b.1.total_cmp(&a.1));
    rows.into_iter()
        .map(|(top, bottom, by, texts)| {
            let by = ((by / PIXEL) - 0.01).ceil() * PIXEL;
            let parted = bottom - top + by > room;
            stretch_row(page, (top, bottom), by, parted, &texts, checks);
            (bottom, by)
        })
        .collect()
}

fn holds(cell: &CellData, text: &TextData) -> bool {
    let (y0, y1) = text_extent(text);
    let middle = f64::midpoint(y0, y1);
    let left = text.x + text.transform[4];
    left >= cell.x - 0.5 && left < cell.x + cell.w && middle >= cell.y && middle <= cell.y + cell.h
}

/// Whether `text` stands over the value of `cell`, as a label printed at the
/// top of the box it names.
fn over_value(cell: &CellData, text: &TextData) -> bool {
    cell.inputs.first().is_some_and(|input| {
        input.inset[0] > 4.0 && text_extent(text).1 <= cell.y + input.inset[0] + 1.5
    })
}

/// Whether the ink from (`x0`, `y0`) to (`x1`, `y1`) is one of the edges or
/// the shade of `cell`, not a longer line it stands on.
fn frames(cell: &CellData, (x0, x1): (f64, f64), (y0, y1): (f64, f64)) -> bool {
    const REACH: f64 = 1.6;
    x0 >= cell.x - REACH
        && x1 <= cell.x + cell.w + REACH
        && y0 >= cell.y - REACH
        && y1 <= cell.y + cell.h + REACH
}

/// Makes the row from `top` to `bottom` taller by `by`: its boxes, sides and
/// fills reach further down and everything under it moves. Its captions and
/// one-line values stay on one baseline, in the middle of the row, or on its
/// bottom line where the row has letter boxes, whose marks stand on that line.
/// A box to check keeps its size, and so does a box of another item beside the
/// row that only reaches into it.
fn stretch_row(
    page: &mut FormPageData,
    (top, bottom): (f64, f64),
    by: f64,
    parted: bool,
    texts: &[(String, f64)],
    checks: &BTreeSet<&str>,
) {
    let height = bottom - top;
    let is_check_box = |cell: &CellData| {
        checks.contains(cell.id.as_str())
            || cell
                .inputs
                .iter()
                .any(|input| checks.contains(input.id.as_str()))
    };
    let block = |cell: &CellData| {
        texts
            .iter()
            .find(|(id, _)| *id == cell.id)
            .map(|(_, block)| *block)
    };
    let in_row = |cell: &CellData| cell.y >= top - 1.0 && (cell.y + cell.h - bottom).abs() < 1.0;
    let lettered = page
        .cells
        .iter()
        .any(|cell| in_row(cell) && !cell.comb_slots.is_empty() && block(cell).is_none());
    let down = if parted { 0.0 } else { by };
    let offset = if lettered {
        down
    } else {
        whole_pixels(down / 2.0)
    };
    let boxes = page.cells.clone();
    // The boxes of other items that reach into the row stay as they are, with
    // what their own row prints.
    let kept: Vec<&CellData> = boxes
        .iter()
        .filter(|cell| {
            cell.fillable()
                && !in_row(cell)
                && cell.y < bottom - 1.0
                && cell.y + cell.h > top + 1.0
                && !(cell.y < top - 1.0 && (cell.y + cell.h - bottom).abs() < 1.0)
        })
        .collect();
    let beside_kept = |cell: &CellData| {
        kept.iter()
            .any(|box_| (box_.y - cell.y).abs() < 1.0 && (box_.h - cell.h).abs() < 1.0)
    };
    let checked: Vec<&CellData> = boxes
        .iter()
        .filter(|cell| in_row(cell) && is_check_box(cell))
        .collect();
    let text_box = |x: f64, y: f64| {
        boxes.iter().find(|cell| {
            block(cell).is_some()
                && x >= cell.x - 0.5
                && x <= cell.x + cell.w + 0.5
                && y >= cell.y
                && y <= cell.y + cell.h
        })
    };

    for rule in &mut page.rules {
        let (y0, y1) = rule_extent(rule);
        let across = match rule {
            RuleData::Rect(rect) => Some(rect_across(rect)),
            _ => None,
        };
        let width = across.map_or(f64::INFINITY, |(x0, x1)| x1 - x0);
        let frame_of = |cells: &[&CellData]| {
            across.is_some_and(|across| cells.iter().any(|cell| frames(cell, across, (y0, y1))))
        };
        if frame_of(&kept) {
            continue;
        }
        if frame_of(&checked) {
            shift_rule(rule, offset);
            continue;
        }
        let line = y1 - y0 <= LINE_MAX && width > y1 - y0;
        let closing = line && y1 >= bottom - CLOSING_REACH && y0 > top + 0.5 * height;
        if y0 >= bottom - 0.5 || closing {
            shift_rule(rule, by);
        } else if y1 <= top + 1.0 {
        } else if y1 >= bottom - CLOSING_REACH || y1 - y0 > 0.6 * height {
            let mark = width <= LINE_MAX && y0 > top + 0.35 * height && y1 <= bottom + 1.0;
            match rule {
                _ if mark => shift_rule(rule, down),
                RuleData::Rect(rect) if rect.matrix[3] > 0.0 => rect.h += by / rect.matrix[3],
                _ if y0 >= top - 0.5 => shift_rule(rule, offset),
                _ => {}
            }
        } else if y0 >= top - 0.5 {
            // The line a text is written on stays under its last line.
            let under = across.filter(|_| line).and_then(|(x0, x1)| {
                let cell = text_box(f64::midpoint(x0, x1), f64::midpoint(y0, y1))?;
                (x1 - x0 >= 0.5 * cell.w).then(|| block(cell)).flatten()
            });
            shift_rule(
                rule,
                under.map_or(
                    offset,
                    |block| if parted { by } else { offset + block / 2.0 },
                ),
            );
        }
    }
    for text in &mut page.captions {
        let (y0, y1) = text_extent(text);
        let middle = f64::midpoint(y0, y1);
        // The smallest box holding the caption is the one it belongs to.
        let own = boxes
            .iter()
            .filter(|cell| holds(cell, text))
            .min_by(|a, b| (a.w * a.h).total_cmp(&(b.w * b.h)));
        let merged = own.is_some_and(|cell| {
            !cell.fillable() && cell.y < bottom - 1.0 && cell.y + cell.h > bottom + 1.0
                || !cell.fillable() && cell.y < top - 1.0 && (cell.y + cell.h - bottom).abs() < 1.0
        });
        if own.is_some_and(beside_kept) {
        } else if merged {
            // A label in the middle of the rows it covers stays there.
            shift_text(text, whole_pixels(down / 2.0));
        } else if y0 >= bottom - 0.5 {
            shift_text(text, by);
        } else if middle > top && middle < bottom {
            match own {
                Some(cell) if over_value(cell, text) => {}
                // A row's number in the box of its text stands on the first line.
                Some(cell) => {
                    let first =
                        block(cell).map_or(0.0, |block| if parted { 0.0 } else { block / 2.0 });
                    shift_text(text, offset - first);
                }
                None => shift_text(text, offset),
            }
        }
    }
    let still: Vec<bool> = page
        .cells
        .iter()
        .map(|cell| kept.iter().any(|other| other.id == cell.id))
        .collect();
    for (cell, still) in page.cells.iter_mut().zip(still) {
        if still {
        } else if in_row(cell) && is_check_box(cell) {
            shift_cell(cell, offset);
        } else if cell.y >= bottom - 0.5 {
            shift_cell(cell, by);
        } else if cell.y + cell.h >= bottom - 1.0 {
            let long = block(cell).is_some();
            if in_row(cell) && lettered && !long {
                for input in &mut cell.inputs {
                    input.inset[0] += down;
                }
            }
            cell.h += by;
            if let Some(hit) = &mut cell.hit_box {
                hit.h += by;
            }
            for slot in &mut cell.comb_slots {
                slot.y += down;
            }
        }
    }
}
