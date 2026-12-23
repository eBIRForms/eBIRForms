//! Rows as tall as their longest text needs.
//!
//! A text that does not fit its box prints whole in it, at the normal size,
//! on as many lines as it takes: its row grows with all its cells, and what
//! is under the row moves down. The fill says how much taller each box has to
//! be ([`crate::fill::fill_pages`]); the rows are stretched before the page is
//! cut into the pages it prints on ([`crate::grow`]).

use std::collections::{BTreeMap, BTreeSet};

use crate::grow::{
    LINE_MAX, is_dark, rect_across, rule_extent, shift_cell, shift_rule, shift_text, text_extent,
};
use crate::metrics::{TextMeasure, is_breakable_whitespace, trim_wrap_end, trim_wrap_start};
use crate::model::{CellData, FormPageData, RectRule, RuleData, TextData};

/// One CSS pixel: a row grows by whole ones, so every value under it keeps
/// its place on the pixel grid.
const PIXEL: f64 = 0.75;

/// How far over a row's bottom the line closing it starts, at most.
const CLOSING_REACH: f64 = 1.6;

/// How far over the foot of its row a shade in pieces may end.
const SHADE_REACH: f64 = 4.0;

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

/// How far outside a box its own edges are drawn, at most.
const EDGE_REACH: f64 = 1.6;

/// A box as its edges run: left, top, right and bottom.
type Frame = (f64, f64, f64, f64);

/// The frames of `cells`: boxes standing side by side share one.
fn frames_of(cells: &[&CellData]) -> Vec<Frame> {
    let mut frames: Vec<Frame> = cells
        .iter()
        .map(|cell| (cell.x, cell.y, cell.x + cell.w, cell.y + cell.h))
        .collect();
    frames.sort_by(|a, b| a.1.total_cmp(&b.1).then(a.0.total_cmp(&b.0)));
    frames.dedup_by(|next, frame| {
        let joined = (next.0 - frame.2).abs() < 1.0
            && (next.1 - frame.1).abs() < 0.05
            && (next.3 - frame.3).abs() < 0.05;
        if joined {
            frame.2 = next.2;
        }
        joined
    });
    frames
}

/// Whether the ink from (`x0`, `y0`) to (`x1`, `y1`) is one of the edges or
/// the shade of `frame`, not a longer line it stands on.
fn frames(frame: &Frame, (x0, x1): (f64, f64), (y0, y1): (f64, f64)) -> bool {
    x0 >= frame.0 - EDGE_REACH
        && x1 <= frame.2 + EDGE_REACH
        && y0 >= frame.1 - EDGE_REACH
        && y1 <= frame.3 + EDGE_REACH
}

/// The shade around a box to check that moves down by `offset` in a row
/// growing by `by`: over and under it, as the row's shade runs beside it.
fn shade_around(rules: &[RuleData], cell: &CellData, offset: f64, by: f64) -> Vec<RuleData> {
    let shade = rules.iter().find_map(|rule| {
        let RuleData::Rect(rect) = rule else {
            return None;
        };
        let (y0, y1) = rule_extent(rule);
        let (x0, x1) = rect_across(rect);
        let over = x0 <= cell.x + 0.5
            && x1 >= cell.x + cell.w - 0.5
            && (y1 - cell.y).abs() <= EDGE_REACH
            && y1 - y0 > 0.6
            && !is_dark(&rect.fill);
        over.then_some(rect)
    });
    let Some(shade) = shade else {
        return Vec::new();
    };
    let bottom = cell.y + cell.h;
    [(cell.y, cell.y + offset), (bottom + offset, bottom + by)]
        .into_iter()
        .filter(|(from, to)| to > from)
        .map(|(from, to)| {
            let mut piece = shade.clone();
            piece.x = cell.x - 0.24;
            piece.w = cell.w + 0.48;
            piece.y = from - 0.24;
            piece.h = to - from + 0.72;
            piece.matrix = crate::model::IDENTITY_MATRIX;
            RuleData::Rect(piece)
        })
        .collect()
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

    let shades: Vec<RuleData> = checked
        .iter()
        .flat_map(|cell| shade_around(&page.rules, cell, offset, by))
        .collect();
    let (kept_frames, checked_frames) = (frames_of(&kept), frames_of(&checked));
    let first_edge = page.rules.iter().position(|rule| {
        let RuleData::Rect(rect) = rule else {
            return false;
        };
        checked_frames
            .iter()
            .any(|frame| frames(frame, rect_across(rect), rule_extent(rule)))
    });
    // A shade drawn in pieces, one under the other: the piece at the top of
    // the row keeps its place and reaches down to the next.
    let pieces: Vec<(f64, f64, f64, f64, String)> = page
        .rules
        .iter()
        .filter_map(|rule| match rule {
            RuleData::Rect(rect) if !is_dark(&rect.fill) => {
                let ((x0, x1), (y0, y1)) = (rect_across(rect), rule_extent(rule));
                Some((x0, x1, y0, y1, rect.fill.clone()))
            }
            _ => None,
        })
        .collect();
    let goes_on = |rect: &RectRule, (x0, x1): (f64, f64), end: f64| {
        pieces.iter().any(|piece| {
            piece.4 == rect.fill
                && (piece.0 - x0).abs() < 0.6
                && (piece.1 - x1).abs() < 0.6
                && (piece.2 - end).abs() < 0.6
                && piece.3 > end + 0.05
        })
    };
    let carries_on = |rect: &RectRule, (x0, x1): (f64, f64), start: f64| {
        pieces.iter().any(|piece| {
            piece.4 == rect.fill
                && (piece.0 - x0).abs() < 0.6
                && (piece.1 - x1).abs() < 0.6
                && (piece.3 - start).abs() < 0.6
                && piece.2 < start - 0.05
        })
    };
    for rule in &mut page.rules {
        let (y0, y1) = rule_extent(rule);
        if let RuleData::Rect(rect) = rule
            && y1 - y0 > LINE_MAX
            && (y0 - top).abs() < 1.0
            && y1 < bottom - CLOSING_REACH
            && rect.matrix[3] > 0.0
            && goes_on(rect, rect_across(rect), y1)
        {
            rect.h += offset / rect.matrix[3];
            continue;
        }
        // The last piece of such a shade, ending a little over the row's foot,
        // reaches as far down as before.
        if let RuleData::Rect(rect) = rule
            && !is_dark(&rect.fill)
            && !matches!(rect.fill.to_ascii_lowercase().as_str(), "#ffffff" | "#fff")
            && y1 - y0 > LINE_MAX
            && y0 > top + 1.0
            && y1 < bottom - CLOSING_REACH
            && y1 >= bottom - SHADE_REACH
            && rect.matrix[3] > 0.0
            && carries_on(rect, rect_across(rect), y0)
        {
            rect.h += (by - offset) / rect.matrix[3];
            shift_rule(rule, offset);
            continue;
        }
        let across = match rule {
            RuleData::Rect(rect) => Some(rect_across(rect)),
            _ => None,
        };
        let width = across.map_or(f64::INFINITY, |(x0, x1)| x1 - x0);
        // A picture of a caption in a box stays with its box too.
        let reach = match rule {
            RuleData::Image(image) => {
                let (a, b) = (
                    image.matrix[0] * image.x + image.matrix[4],
                    image.matrix[0] * (image.x + image.w) + image.matrix[4],
                );
                Some((a.min(b), a.max(b)))
            }
            _ => across,
        };
        let frame_of = |boxes: &[Frame]| {
            reach.is_some_and(|across| boxes.iter().any(|frame| frames(frame, across, (y0, y1))))
        };
        if frame_of(&kept_frames) {
            continue;
        }
        if frame_of(&checked_frames) {
            shift_rule(rule, offset);
            continue;
        }
        let line = y1 - y0 <= LINE_MAX && width > y1 - y0;
        let closing = line && y1 >= bottom - CLOSING_REACH && y0 > top + 0.5 * height;
        if y0 >= bottom - 0.5 || closing {
            shift_rule(rule, by);
        } else if y1 <= top + 1.0 {
        } else if y1 >= bottom - CLOSING_REACH || y1 - y0 > 0.6 * height {
            let mark =
                width <= LINE_MAX && y0 > top + 0.35 * height && y1 <= bottom + CLOSING_REACH;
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
    if let Some(at) = first_edge {
        page.rules.splice(at..at, shades);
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
