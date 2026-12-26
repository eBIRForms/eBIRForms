//! SheetData -> FilledSheet print fill, ported from the frozen-HTML oracle.
//!
//! The fill consumes only committed sheet data and the writer map. Overflow
//! continuation and band rows are generated through the flow-strip seam;
//! official page overflow rectangles and wrapped/truncated text are part of
//! this fill.

use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fmt;

use crate::SheetDataError;
use crate::derived::{DerivedJoinOp, PRINTED_RATES, WriterRewrite};
use crate::metrics::{
    Face, TextMeasure, floor_size, is_breakable_whitespace, trim_wrap_end, trim_wrap_start,
};
use crate::model::{
    CellData, CombSlotData, FilledSheet, FilledTextRun, InputData, NegativeStyle, RectRule,
    RuleData, SheetData, TextAlign, TextAnchor, TextData,
};

const PLAIN_MAX_PT: f64 = 9.0;
const PLAIN_TEXT_MIN_PT: f64 = 7.5;
const PLAIN_TWO_LINE_HEIGHT_FACTOR: f64 = 2.08;
pub(crate) const FIT_EPSILON_PT: f64 = 0.02;
/// The gap an amount in a plain box keeps from each side of it.
const AMOUNT_GAP_PT: f64 = 1.5;
/// The smallest an amount prints on the paper to keep that gap.
const AMOUNT_MIN_PT: f64 = 6.0;

/// The narrowest the digits of an amount get before it prints under
/// [`AMOUNT_MIN_PT`]: BIR sets its own long captions as narrow.
const AMOUNT_WIDTH_MIN: f64 = 0.8;
/// The rounds in which rows and columns settle on their sizes.
const SIZE_ROUNDS_MAX: usize = 4;
const XBOX_CHECKED_GLYPH: &str = "X";
/// The height of the X of a checked box, in ems: Arimo's capital height.
const X_MARK_HEIGHT_EMS: f64 = 1409.0 / 2048.0;
/// The width of that X, in ems.
const X_MARK_WIDTH_EMS: f64 = 1366.0 / 2048.0;
/// The least room between the X of a checked box and the lines of the box
/// the form draws for it, in points on paper.
pub(crate) const X_MARK_GAP_PT: f64 = 0.75;
/// The widest a line of a drawn box is, in sheet units.
const BOX_LINE_MAX: f64 = 1.5;
/// The shortest a line of a drawn box is.
const BOX_LINE_MIN: f64 = 2.0;
/// How far a face of a drawn box may stand from the same edge of the value's
/// own box.
const BOX_REACH: f64 = 3.0;

const PRINT_FONT_FLOOR_SLUGS: [&str; 8] = [
    "1601c-2018",
    "1602q-2019",
    "1603q-2018",
    "1604f-2018",
    "1801-2018",
    "2200a-2020",
    "2550m-2007",
    "2550q-2024",
];

/// Fill one committed sheet with print writer values, including continuation
/// flow pages for schedule rows that do not fit on the official sheets.
///
/// `fields` is exactly the print writer map produced by
/// `QueueableForm::to_print_field_map`. Never pass the upload map
/// (`to_bir_field_map`): print-only casing, punctuation, row state and
/// zero/blank decisions differ from the upload serialization.
fn joined_writer_keys(data: &SheetData) -> BTreeSet<&str> {
    data.writer_cells
        .joins
        .iter()
        .map(|join| join.writer_key.as_str())
        .chain(
            data.writer_cells
                .money_joins
                .iter()
                .map(|join| join.writer_key.as_str()),
        )
        .chain(
            data.writer_cells
                .peso_joins
                .iter()
                .map(|join| join.writer_key.as_str()),
        )
        .chain(
            data.writer_cells
                .date_joins
                .iter()
                .map(|join| join.writer_key.as_str()),
        )
        .chain(
            data.writer_cells
                .xbox_joins
                .iter()
                .map(|join| join.writer_key.as_str()),
        )
        .chain(
            data.writer_cells
                .derived_joins
                .iter()
                .map(|join| join.writer_key.as_str()),
        )
        .collect()
}

fn date_join_would_print(
    data: &SheetData,
    join: &crate::model::DateJoin,
    value: &str,
) -> Result<bool, SheetDataError> {
    let Some((month, day, year)) = split_writer_date(value) else {
        return Ok(false);
    };
    let day_cells = match (&join.dd_html_id, day) {
        (Some(html_id), Some(day)) => Some((html_id.as_str(), day)),
        (None, None) => None,
        _ => return Ok(false),
    };
    for (html_id, mut digits) in std::iter::once((join.mm_html_id.as_str(), month))
        .chain(day_cells)
        .chain(std::iter::once((join.yyyy_html_id.as_str(), year)))
    {
        let Some(cell) = data
            .papers
            .iter()
            .flat_map(|paper| paper.pages.iter())
            .flat_map(|page| page.cells.iter())
            .find(|cell| cell.id == html_id)
        else {
            return Err(SheetDataError::Validation(format!(
                "date join {} target {html_id} is missing",
                join.writer_key
            )));
        };
        let slots = cell
            .comb_slots
            .iter()
            .filter(|slot| slot.input.is_some())
            .count();
        if slots == 2 && digits.len() == 4 {
            digits = digits[2..].to_string();
        }
        if slots != digits.len() {
            return Err(SheetDataError::Validation(format!(
                "date join {} target {html_id} has {slots} usable comb slots for {} date digits",
                join.writer_key,
                digits.len()
            )));
        }
    }
    Ok(true)
}

fn validate_joined_values_reached(
    data: &SheetData,
    original_fields: &BTreeMap<String, String>,
    filled: &FilledSheet,
) -> Result<(), SheetDataError> {
    let fields = rewritten_fields(data, original_fields);
    let targets = writer_keys_by_target(data);
    let xbox_keys: BTreeSet<&str> = data
        .writer_cells
        .xbox_joins
        .iter()
        .map(|join| join.writer_key.as_str())
        .chain(data.writer_cells.derived_joins.iter().filter_map(|join| {
            matches!(join.op, DerivedJoinOp::Tick { .. }).then_some(join.writer_key.as_str())
        }))
        .collect();
    let mut missing = Vec::new();
    for key in joined_writer_keys(data) {
        let Some(value) = fields.get(key) else {
            continue;
        };
        if value.is_empty() || (xbox_keys.contains(key) && !writer_is_checked(value)) {
            continue;
        }
        // The writer drops an unprintable date without failing the sheet: the
        // raw value only rides the MM input's warning metadata in HTML. The
        // native sheet has no such hidden run, but the key has been handled.
        let mut value_shape_failure = false;
        for join in data
            .writer_cells
            .date_joins
            .iter()
            .filter(|join| join.writer_key == key)
        {
            if !date_join_would_print(data, join, value)? {
                value_shape_failure = true;
            }
        }
        if value_shape_failure {
            continue;
        }
        let reached = targets.iter().any(|(target, keys)| {
            keys.iter().any(|target_key| target_key == key)
                && filled
                    .papers
                    .iter()
                    .flat_map(|paper| paper.pages.iter())
                    .flat_map(|page| page.cells.iter())
                    .any(|cell| {
                        let target_matches = cell.cell.id == *target
                            || cell
                                .cell
                                .inputs
                                .iter()
                                .any(|input| input.id == *target || input.name == *target)
                            || cell.cell.comb_slots.iter().any(|slot| {
                                slot.input.as_ref().is_some_and(|input| {
                                    input.id == *target || input.name == *target
                                })
                            });
                        target_matches && cell.runs.iter().any(|run| !run.text.text.is_empty())
                    })
        });
        if !reached {
            missing.push(key.to_string());
        }
    }
    if missing.is_empty() {
        return Ok(());
    }
    let shown = missing
        .iter()
        .take(5)
        .map(String::as_str)
        .collect::<Vec<_>>()
        .join(", ");
    Err(SheetDataError::Validation(format!(
        "{} joined print value(s) reached no box of the sheet: {shown}",
        missing.len()
    )))
}

pub fn fill(
    data: &SheetData,
    fields: &BTreeMap<String, String>,
) -> Result<FilledSheet, SheetDataError> {
    let fields = &*crate::printable::printable_fields(fields);
    // Added rows print inside their own table and a long text in its own box:
    // the sheet grows by them before it is filled.
    let (grown, output) = lay_out(data, fields)?;
    let sheet = grown.as_ref().map_or(data, |grown| &grown.data);
    // The grown sheet's own values (each "Other Selected ATC" total) print
    // with the return's.
    let printed = printed_fields(grown.as_ref(), fields);
    let mut filled = output.sheet;
    centre_x_marks(sheet, &mut filled);
    filled.validate()?;
    validate_joined_values_reached(sheet, &printed, &filled)?;
    Ok(filled)
}

/// The return's values with those the grown sheet adds.
fn printed_fields<'a>(
    grown: Option<&crate::grow::GrownSheet>,
    fields: &'a BTreeMap<String, String>,
) -> Cow<'a, BTreeMap<String, String>> {
    match grown {
        Some(grown) if !grown.fields.is_empty() => {
            let mut all = fields.clone();
            all.extend(grown.fields.clone());
            Cow::Owned(all)
        }
        _ => Cow::Borrowed(fields),
    }
}

/// The smallest a typed text prints: 7 pt on the paper.
pub(crate) fn text_floor(data: &SheetData) -> f64 {
    const TEXT_MIN_PT: f64 = 7.0;
    a4_min_text_pt_for_sheet(data) * TEXT_MIN_PT / PLAIN_TEXT_MIN_PT
}

/// The smallest a text prints whose longest word would not fit its box else:
/// 6 pt on the paper.
pub(crate) fn word_floor(data: &SheetData) -> f64 {
    const WORD_MIN_PT: f64 = 6.0;
    a4_min_text_pt_for_sheet(data) * WORD_MIN_PT / PLAIN_TEXT_MIN_PT
}

/// The boxes in a later page's header that print what no box of page 1 does,
/// by form and key: page 1 of 1707 names the seller and the buyer, and page 2
/// the filer. A long name there prints whole, on as many lines as it takes.
const NAMED_IN_HEADER: [(&str, &str); 1] = [("1707-2021", "frm1707:txtPg2RegisteredName")];

/// The boxes in the headers of the form's pages after the first: the TIN and
/// name there repeat page 1's, which has them whole. A long name takes one
/// line there, cut short under 7 pt. [`NAMED_IN_HEADER`] is not one of them.
pub(crate) fn later_header_cells(data: &SheetData) -> BTreeSet<&str> {
    let repeats = |cell: &&CellData| {
        let named = |(slug, key): &(&str, &str)| data.slug == *slug && cell.writer_key == *key;
        !NAMED_IN_HEADER.iter().any(named)
    };
    data.papers
        .iter()
        .flat_map(|paper| &paper.pages)
        .skip(1)
        .flat_map(|page| {
            let content = crate::grow::content_bottom(page);
            let bottom = crate::grow::page_header_bottom(page, content);
            page.cells.iter().filter(move |cell| cell.y < bottom)
        })
        .filter(repeats)
        .map(|cell| cell.id.as_str())
        .collect()
}

/// A line of a text: its cell, its key and the letters it has boxes for.
#[cfg(test)]
pub(crate) type TextLine = (String, String, usize);

/// The lines of each text that goes over several, and whether they are typed
/// one by one.
#[cfg(test)]
pub(crate) fn line_groups_of(data: &SheetData) -> Vec<(Vec<TextLine>, bool)> {
    let fields = BTreeMap::new();
    let groups = FillPass::new(data, &fields).line_groups();
    groups
        .into_iter()
        .map(|group| {
            let typed = typed_line_by_line(&group);
            let lines = group.into_iter();
            let lines = lines.map(|line| (line.cell, line.key, line.slots));
            (lines.collect(), typed)
        })
        .collect()
}

/// The cells of each text that goes over several lines, with their keys.
#[cfg(test)]
pub(crate) fn line_group_cells(data: &SheetData) -> Vec<Vec<(String, String)>> {
    let cells = |lines: Vec<TextLine>| {
        let lines = lines.into_iter();
        lines.map(|(cell, key, _)| (cell, key)).collect()
    };
    let groups = line_groups_of(data).into_iter();
    groups.map(|(lines, _)| cells(lines)).collect()
}

/// How often a sheet grows again for texts that still do not fit: a row takes
/// its height in the first, one more settles a box that covers two of them,
/// and two more a text parted over several pages.
const LAYOUTS_MAX: usize = 6;

/// The sheet with its added rows, each row as tall as its texts need, and its
/// pages filled.
pub(crate) fn lay_out(
    data: &SheetData,
    fields: &BTreeMap<String, String>,
) -> Result<(Option<crate::grow::GrownSheet>, FilledPages), SheetDataError> {
    let own = OwnPages::of(data);
    let grown = grown_to_fit(data, fields, &own);
    let sheet = grown.as_ref().map_or(data, |grown| &grown.data);
    let output = fill_pages(sheet, &printed_fields(grown.as_ref(), fields), &own)?;
    Ok((grown, output))
}

/// The sheet with its added rows, each row as tall as its texts need; `None`
/// when it prints as it is. No sheet is filled for it: a return that adds no
/// row and has no text over its box costs one look at its values.
pub(crate) fn grown_to_fit(
    data: &SheetData,
    fields: &BTreeMap<String, String>,
    own: &OwnPages<'_>,
) -> Option<crate::grow::GrownSheet> {
    let mut taller = crate::tall_rows::TallerCells::new();
    for _ in 1..LAYOUTS_MAX {
        let grown = crate::grow::grow_rows(data, fields, &taller);
        let sheet = grown.as_ref().map_or(data, |grown| &grown.data);
        let more = too_low(sheet, &printed_fields(grown.as_ref(), fields), own);
        if more.is_empty() {
            return grown;
        }
        for (cell, need) in more {
            taller
                .entry(cell)
                .and_modify(|known| {
                    known.by += need.by;
                    known.block = need.block;
                })
                .or_insert(need);
        }
    }
    crate::grow::grow_rows(data, fields, &taller)
}

/// The ids of the cells and inputs a sheet prints an X in when checked.
pub(crate) fn x_mark_boxes(data: &SheetData) -> BTreeSet<&str> {
    let joined = data
        .writer_cells
        .xbox_joins
        .iter()
        .flat_map(|join| join.html_ids.iter().map(String::as_str));
    let ticked = data
        .writer_cells
        .derived_joins
        .iter()
        .filter(|join| matches!(join.op, DerivedJoinOp::Tick { .. }))
        .map(|join| join.html_id.as_str());
    joined.chain(ticked).collect()
}

/// The inside of the box a page draws around a value's own box: between the
/// nearest dark lines to the left and right of its middle and above and below
/// it, each no further than `BOX_REACH` from the same edge of the value's
/// box. `None` where the page draws no such box.
pub(crate) fn drawn_box(
    rules: &[RuleData],
    own: (f64, f64, f64, f64),
) -> Option<(f64, f64, f64, f64)> {
    let (x, y, w, h) = own;
    let (cx, cy) = (x + w / 2.0, y + h / 2.0);
    let (mut left, mut right) = (f64::NEG_INFINITY, f64::INFINITY);
    let (mut top, mut bottom) = (f64::NEG_INFINITY, f64::INFINITY);
    for rule in rules {
        let RuleData::Rect(rect) = rule else {
            continue;
        };
        let m = rect.matrix;
        let dark =
            crate::ops::rgb(&rect.fill).is_some_and(|[r, g, b]| r < 128 && g < 128 && b < 128);
        if !dark || m[1] != 0.0 || m[2] != 0.0 {
            continue;
        }
        let (xa, xb) = (m[0] * rect.x + m[4], m[0] * (rect.x + rect.w) + m[4]);
        let (ya, yb) = (m[3] * rect.y + m[5], m[3] * (rect.y + rect.h) + m[5]);
        let (x0, x1, y0, y1) = (xa.min(xb), xa.max(xb), ya.min(yb), ya.max(yb));
        if x1 - x0 <= BOX_LINE_MAX && y1 - y0 > BOX_LINE_MIN && y0 <= cy && cy <= y1 {
            if x1 <= cx {
                left = left.max(x1);
            } else if x0 >= cx {
                right = right.min(x0);
            }
        }
        if y1 - y0 <= BOX_LINE_MAX && x1 - x0 > BOX_LINE_MIN && x0 <= cx && cx <= x1 {
            if y1 <= cy {
                top = top.max(y1);
            } else if y0 >= cy {
                bottom = bottom.min(y0);
            }
        }
    }
    let near = |face: f64, edge: f64| (face - edge).abs() <= BOX_REACH;
    (near(left, x) && near(right, x + w) && near(top, y) && near(bottom, y + h)).then_some((
        left,
        top,
        right - left,
        bottom - top,
    ))
}

/// Puts the X of every checked box of the form's pages in the middle of the
/// box the page draws for it, no larger than leaves `X_MARK_GAP_PT` on paper
/// between the X and the lines of that box. An X the page draws no box for
/// stays where its input put it.
fn centre_x_marks(data: &SheetData, filled: &mut FilledSheet) {
    let boxes = x_mark_boxes(data);
    if boxes.is_empty() {
        return;
    }
    for page in filled.papers.iter_mut().flat_map(|paper| &mut paper.pages) {
        let gap = X_MARK_GAP_PT / page.transform[0];
        let rules = &page.rules;
        for cell in &mut page.cells {
            let id = cell.cell.id.as_str();
            for run in &mut cell.runs {
                let checked = boxes.contains(id)
                    || run
                        .input_id
                        .as_deref()
                        .is_some_and(|input| boxes.contains(input));
                let text = &mut run.text;
                if !checked || text.text != XBOX_CHECKED_GLYPH {
                    continue;
                }
                let Some((x, y, w, h)) = drawn_box(rules, (text.x, text.y, text.w, text.h)) else {
                    continue;
                };
                let room =
                    ((h - 2.0 * gap) / X_MARK_HEIGHT_EMS).min((w - 2.0 * gap) / X_MARK_WIDTH_EMS);
                if room <= 0.0 {
                    continue;
                }
                if room < text.size {
                    text.size = floor_size(room);
                }
                (text.x, text.y, text.w, text.h) = (x, y, w, h);
                text.pivot = [w / 2.0, h / 2.0];
                text.align = TextAlign::Center;
                text.letter_spacing = 0.0;
                // The X stands on its own baseline: half its height below the
                // middle of the box.
                text.anchor = TextAnchor::Baseline;
                text.anchor_y = y + h / 2.0 + X_MARK_HEIGHT_EMS * text.size / 2.0;
            }
        }
    }
}

pub(crate) struct FilledPages {
    sheet: FilledSheet,
    /// The boxes whose text needs more height than they have.
    #[cfg(test)]
    pub(crate) taller: crate::tall_rows::TallerCells,
    /// The boxes whose text prints a little smaller to stay on one line.
    #[cfg(test)]
    pub(crate) smaller: BTreeSet<String>,
}

/// The side of every schedule column on the form's own filled pages, for an
/// extra sheet that is built apart from a fill.
pub(crate) fn page_column_sides(
    data: &SheetData,
    fields: &BTreeMap<String, String>,
) -> crate::continuation::PageColumnSides {
    fill_pages(data, fields, &OwnPages::of(data))
        .map(|pages| crate::continuation::PageColumnSides::read(data, &pages.sheet))
        .unwrap_or_default()
}

/// What the form's own pages say of their boxes, for the pages they grow to.
pub(crate) struct OwnPages<'a> {
    data: &'a SheetData,
    /// See [`later_header_cells`].
    headers: BTreeSet<&'a str>,
}

impl<'a> OwnPages<'a> {
    pub(crate) fn of(data: &'a SheetData) -> Self {
        Self {
            data,
            headers: later_header_cells(data),
        }
    }
}

/// The amount columns of `data`, which `form` grew to or is: its groups,
/// those with boxes of one of the form's own columns taken together, so that a
/// column a page cut parts stays one.
fn amount_columns(form: &SheetData, data: &SheetData) -> Vec<Vec<String>> {
    let mut groups = amount_column_groups(data);
    for own in amount_column_groups(form) {
        let own: BTreeSet<&String> = own.iter().collect();
        let (parts, mut others): (Vec<_>, Vec<_>) = groups
            .into_iter()
            .partition(|group| group.iter().any(|id| own.contains(id)));
        if !parts.is_empty() {
            others.push(parts.concat());
        }
        groups = others;
    }
    groups
}

pub(crate) fn fill_pages(
    data: &SheetData,
    fields: &BTreeMap<String, String>,
    own: &OwnPages<'_>,
) -> Result<FilledPages, SheetDataError> {
    data.validate()?;
    #[cfg(test)]
    SHEETS_FILLED.with(|filled| filled.set(filled.get() + 1));
    let first = FillPass::over(data, fields, own).run(&BTreeSet::new());
    let converted = first
        .cells
        .values()
        .filter(|cell| cell.converted_amount && conversion_money_amount(&cell.rect_value))
        .filter(|cell| {
            let digits: String = cell
                .rect_value
                .chars()
                .filter(|ch| ch.is_ascii_digit())
                .collect();
            digits.is_empty() || !digits.bytes().all(|b| b == b'0')
        })
        .map(|cell| cell.cell.id.clone())
        .collect::<BTreeSet<_>>();
    if converted.is_empty() {
        return first.into_pages();
    }
    let mut forced = BTreeSet::new();
    for table in amount_tables(data, amount_columns(own.data, data)) {
        if table.iter().any(|id| converted.contains(id)) {
            forced.extend(table.into_iter().filter(|id| !converted.contains(id)));
        }
    }
    if forced.is_empty() {
        return first.into_pages();
    }
    FillPass::over(data, fields, own).run(&forced).into_pages()
}

#[cfg(test)]
thread_local! {
    /// How many sheets this thread filled.
    pub(crate) static SHEETS_FILLED: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    /// How often this thread put the values of a return in their boxes.
    pub(crate) static PASSES: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// The boxes of `data` whose text needs more height than they have, as
/// [`fill_pages`] finds them: known once every value is in its box, before
/// the values of a row and of a column take their sizes. An amount never needs
/// more height, however its table prints its amounts; and where every text
/// fits one line, no value is put in its box.
pub(crate) fn too_low(
    data: &SheetData,
    fields: &BTreeMap<String, String>,
    own: &OwnPages<'_>,
) -> crate::tall_rows::TallerCells {
    let printed = rewritten_fields(data, fields);
    if texts_in_boxes(data, &printed)
        .iter()
        .all(|text| text.fits_one_line(data))
    {
        return crate::tall_rows::TallerCells::new();
    }
    FillPass::over(data, fields, own)
        .fill_values(&BTreeSet::new())
        .taller
}

/// The coverage gate: non-empty writer values that reach neither a stamped
/// input nor a join, and have no reviewed not_joined reason. A table's added
/// rows reach the cells they grow.
pub fn unprinted_keys(
    data: &SheetData,
    fields: &BTreeMap<String, String>,
) -> Result<Vec<String>, SheetDataError> {
    data.validate()?;
    let grown = crate::grow::grow_sheet(data, fields);
    let data = grown.as_ref().map_or(data, |grown| &grown.data);
    let stamped: BTreeSet<&str> = data
        .papers
        .iter()
        .flat_map(|paper| paper.pages.iter())
        .flat_map(|page| page.cells.iter())
        .flat_map(|cell| {
            cell.inputs.iter().chain(
                cell.comb_slots
                    .iter()
                    .filter_map(|slot| slot.input.as_ref()),
            )
        })
        .map(|input| input.name.as_str())
        .collect();
    let joined: BTreeSet<&str> = data
        .writer_cells
        .joins
        .iter()
        .map(|join| join.writer_key.as_str())
        .chain(
            data.writer_cells
                .money_joins
                .iter()
                .map(|join| join.writer_key.as_str()),
        )
        .chain(
            data.writer_cells
                .peso_joins
                .iter()
                .map(|join| join.writer_key.as_str()),
        )
        .chain(
            data.writer_cells
                .date_joins
                .iter()
                .map(|join| join.writer_key.as_str()),
        )
        .chain(
            data.writer_cells
                .xbox_joins
                .iter()
                .map(|join| join.writer_key.as_str()),
        )
        .chain(
            data.writer_cells
                .derived_joins
                .iter()
                .map(|join| join.writer_key.as_str()),
        )
        .collect();
    let derived_sources: BTreeSet<&str> = data
        .writer_cells
        .derived_joins
        .iter()
        .flat_map(|join| join.op.sources())
        .collect();
    let not_joined: BTreeSet<&str> = data
        .writer_cells
        .not_joined
        .iter()
        .flat_map(|row| row.writer_keys.iter().map(String::as_str))
        .collect();
    let short_date_sources: BTreeSet<&str> = data
        .writer_cells
        .derived_joins
        .iter()
        .filter_map(|join| match &join.op {
            DerivedJoinOp::ShortDate { month, day, year } => {
                Some([month.as_str(), day.as_str(), year.as_str()])
            }
            _ => None,
        })
        .flatten()
        .collect();
    // An item longer than its own boxes of a comb prints with the comb.
    let parts: BTreeSet<&String> = joined
        .iter()
        .flat_map(|key| parts_of(fields, key))
        .map(|(part, ..)| part)
        .collect();
    Ok(fields
        .iter()
        .filter(|(_, value)| !value.trim().is_empty())
        .filter(|(key, _)| !parts.contains(key))
        .filter(|(key, value)| {
            !(short_date_sources.contains(key.as_str())
                && !value.trim().is_empty()
                && value.trim().chars().all(|ch| ch == '0'))
        })
        .filter(|(key, _)| {
            !stamped.contains(key.as_str())
                && !joined.contains(key.as_str())
                && !derived_sources.contains(key.as_str())
                && !not_joined.contains(key.as_str())
        })
        .map(|(key, _)| key.clone())
        .collect())
}

fn add_target_key(map: &mut BTreeMap<String, Vec<String>>, target: &str, writer_key: &str) {
    let keys = map.entry(target.to_string()).or_default();
    if !keys.iter().any(|key| key == writer_key) {
        keys.push(writer_key.to_string());
    }
}

fn writer_keys_by_target(data: &SheetData) -> BTreeMap<String, Vec<String>> {
    let mut map = BTreeMap::new();
    for join in &data.writer_cells.joins {
        for id in &join.html_ids {
            add_target_key(&mut map, id, &join.writer_key);
        }
    }
    for join in &data.writer_cells.peso_joins {
        for id in &join.html_ids {
            add_target_key(&mut map, id, &join.writer_key);
        }
    }
    for join in &data.writer_cells.xbox_joins {
        for id in &join.html_ids {
            add_target_key(&mut map, id, &join.writer_key);
        }
    }
    for join in &data.writer_cells.money_joins {
        for cells in &join.cells {
            add_target_key(&mut map, &cells.peso_html_id, &join.writer_key);
            if let Some(id) = &cells.cent_html_id {
                add_target_key(&mut map, id, &join.writer_key);
            }
            if let Some(id) = &cells.decimal_html_id {
                add_target_key(&mut map, id, &join.writer_key);
            }
        }
    }
    for join in &data.writer_cells.date_joins {
        add_target_key(&mut map, &join.mm_html_id, &join.writer_key);
        if let Some(id) = &join.dd_html_id {
            add_target_key(&mut map, id, &join.writer_key);
        }
        add_target_key(&mut map, &join.yyyy_html_id, &join.writer_key);
    }
    for join in &data.writer_cells.derived_joins {
        add_target_key(&mut map, &join.html_id, &join.writer_key);
    }
    map
}

/// Structured join targets whose specialized fill owns the visible value.
/// Writer-key metadata on these targets is routing information only: stamping
/// the whole writer value first would print `true` beside the checkbox X or a
/// whole date/amount beside its split comb digits.
fn structured_writer_keys_by_target(data: &SheetData) -> BTreeMap<String, Vec<String>> {
    let mut map = BTreeMap::new();
    for join in &data.writer_cells.peso_joins {
        for id in &join.html_ids {
            add_target_key(&mut map, id, &join.writer_key);
        }
    }
    for join in &data.writer_cells.xbox_joins {
        for id in &join.html_ids {
            add_target_key(&mut map, id, &join.writer_key);
        }
    }
    for join in &data.writer_cells.money_joins {
        for cells in &join.cells {
            add_target_key(&mut map, &cells.peso_html_id, &join.writer_key);
            if let Some(id) = &cells.cent_html_id {
                add_target_key(&mut map, id, &join.writer_key);
            }
            if let Some(id) = &cells.decimal_html_id {
                add_target_key(&mut map, id, &join.writer_key);
            }
        }
    }
    for join in &data.writer_cells.date_joins {
        add_target_key(&mut map, &join.mm_html_id, &join.writer_key);
        if let Some(id) = &join.dd_html_id {
            add_target_key(&mut map, id, &join.writer_key);
        }
        add_target_key(&mut map, &join.yyyy_html_id, &join.writer_key);
    }
    for join in &data.writer_cells.derived_joins {
        if matches!(
            join.op,
            DerivedJoinOp::Tick { .. } | DerivedJoinOp::ShortDate { .. }
        ) {
            add_target_key(&mut map, &join.html_id, &join.writer_key);
        }
    }
    map
}

fn cell_has_target(cell: &CellData, target: &str) -> bool {
    cell.id == target || inputs_of(cell).any(|input| input.id == target || input.name == target)
}

/// The inputs of a box, those of its letter boxes with them.
fn inputs_of(cell: &CellData) -> impl Iterator<Item = &InputData> {
    let slots = cell.comb_slots.iter();
    cell.inputs
        .iter()
        .chain(slots.filter_map(|slot| slot.input.as_ref()))
}

/// A text of the return and a box it goes in.
struct BoxText<'a> {
    key: &'a str,
    /// The key that says what the text is: in an added row that of the box it
    /// copies, whatever its own is named.
    column_key: &'a str,
    value: &'a str,
    cell: &'a CellData,
    /// What the form prints beside the first box of a join.
    caption: Option<&'a str>,
    /// Whether a join puts it there, in the place of what the box held.
    joined: bool,
    /// The boxes of the cell's comb it runs over, beside what the comb holds.
    part: Option<(u32, u32)>,
}

/// The texts of `fields` that print over some boxes of the comb of `key`:
/// `{key}@{first box}-{last box}`, for an item of several that share the comb
/// and that is longer than its own boxes.
fn parts_of<'a>(
    fields: &'a BTreeMap<String, String>,
    key: &str,
) -> impl Iterator<Item = (&'a String, &'a String, (u32, u32))> {
    let of_key = format!("{key}@");
    fields
        .range(of_key.clone()..)
        .take_while(move |(part, _)| part.starts_with(&of_key))
        .filter_map(|(part, text)| {
            let (first, last) = part.rsplit_once('@')?.1.split_once('-')?;
            Some((part, text, (first.parse().ok()?, last.parse().ok()?)))
        })
}

/// The texts of `fields` with their boxes, in the order they are filled.
/// Oracle order fills stamped/raw targets first and then lets the writer
/// joins overwrite overlapping inputs. A key named in both places still fills
/// both (for example a repeated page-header name). Structured comb and
/// checkbox targets may carry writer-key metadata, but their visible value is
/// the specialized join's split or X; the whole writer value is not also
/// stamped.
fn texts_in_boxes<'a>(
    data: &'a SheetData,
    fields: &'a BTreeMap<String, String>,
) -> Vec<BoxText<'a>> {
    let structured_targets = structured_writer_keys_by_target(data);
    let mut structured: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    for (target, keys) in &structured_targets {
        for key in keys {
            structured.entry(key).or_default().push(target);
        }
    }
    let pages = data.papers.iter().flat_map(|paper| &paper.pages);
    let cells: HashMap<&str, &CellData> = pages
        .flat_map(|page| &page.cells)
        .map(|cell| (cell.id.as_str(), cell))
        .collect();
    let column_key = |cell: &'a CellData| {
        let (copied, _) = cell.id.rsplit_once('+')?;
        let key = cells.get(copied)?.writer_key.as_str();
        (!key.is_empty()).then_some(key)
    };
    let mut texts = Vec::new();
    for &cell in cells.values() {
        let names: BTreeSet<&str> = inputs_of(cell)
            .map(|input| input.name.as_str())
            .chain([cell.writer_key.as_str()])
            .chain(raw_cell_id_key(&cell.id).then_some(cell.id.as_str()))
            .collect();
        for name in names {
            let Some((key, value)) = fields.get_key_value(name) else {
                continue;
            };
            let filled_by_its_parts = structured
                .get(name)
                .is_some_and(|targets| targets.iter().any(|target| cell_has_target(cell, target)));
            if !filled_by_its_parts {
                texts.push(BoxText {
                    key,
                    column_key: column_key(cell).unwrap_or(key),
                    value,
                    cell,
                    caption: None,
                    joined: false,
                    part: None,
                });
            }
        }
    }
    texts.sort_by(|a, b| (a.key, &a.cell.id).cmp(&(b.key, &b.cell.id)));
    let joins = data.writer_cells.joins.iter().flat_map(|join| {
        join.html_ids.iter().enumerate().map(move |(index, id)| {
            let caption = (index == 0).then_some(join.printed.as_deref()).flatten();
            (&join.writer_key, id, caption)
        })
    });
    let derived = data
        .writer_cells
        .derived_joins
        .iter()
        .filter(|join| {
            !matches!(
                join.op,
                DerivedJoinOp::ShortDate { .. } | DerivedJoinOp::Tick { .. }
            )
        })
        .map(|join| (&join.writer_key, &join.html_id, join.printed.as_deref()));
    for (key, id, caption) in joins.chain(derived) {
        let Some(&cell) = cells.get(id.as_str()) else {
            continue;
        };
        if let Some((key, value)) = fields.get_key_value(key) {
            texts.push(BoxText {
                key,
                column_key: column_key(cell).unwrap_or(key),
                value,
                cell,
                caption,
                joined: true,
                part: None,
            });
        }
        texts.extend(parts_of(fields, key).map(|(key, value, part)| BoxText {
            key,
            column_key: key,
            value,
            cell,
            caption: None,
            joined: true,
            part: Some(part),
        }));
    }
    texts
}

/// How a text is measured that prints in the type of `input`.
fn text_measure(data: &SheetData, input: Option<&InputData>) -> TextMeasure {
    TextMeasure {
        face: Face::Arimo,
        word_spacing_pt: word_spacing_for_slug(&data.slug),
        letter_spacing_pt: input.map_or(0.0, |input| input.style.letter_spacing),
    }
}

/// The room for a line of a text over the boxes of a comb.
fn long_text_room(cell: &CellData) -> f64 {
    (cell.w - 4.0).max(4.0)
}

/// The boxes `first` to `last` of a comb as a cell of their own, with the
/// input whose type a text over them takes.
fn boxes_of(cell: &CellData, (first, last): (u32, u32)) -> Option<(CellData, Option<&InputData>)> {
    let own = |slot: &&CombSlotData| (first..=last).contains(&slot.index);
    let slots = || cell.comb_slots.iter().filter(own);
    let left = slots().map(|slot| slot.x).fold(f64::INFINITY, f64::min);
    let right = slots().map(|slot| slot.x + slot.w).fold(0.0, f64::max);
    (left < right).then(|| {
        let mut over = cell.clone();
        (over.x, over.w) = (left, right - left);
        (over, slots().find_map(|slot| slot.input.as_ref()))
    })
}

impl BoxText<'_> {
    /// Whether the text needs no more than one line of its box, for sure: a
    /// short look before [`FillPass`], which measures to the letter what the
    /// box leaves the text.
    fn fits_one_line(&self, data: &SheetData) -> bool {
        /// The most the pass keeps free in a box beyond the space at its two
        /// sides: a word space after a row number, or 2 pt beside a figure.
        const SPARE_PT: f64 = 4.0;
        let cell = self.cell;
        if let Some(part) = self.part {
            let Some((over, input)) = boxes_of(cell, part) else {
                return true;
            };
            return text_measure(data, input).width(self.value, PLAIN_MAX_PT)
                <= long_text_room(&over);
        }
        let letters = self.value.chars().count();
        // An amount prints smaller, but never on more lines.
        let amount = is_amount_text(self.value);
        if letters <= 1 || !cell.comb_slots.is_empty() {
            let boxes = inputs_of(cell).count() - cell.inputs.len();
            return letters <= boxes.max(1) || amount || is_identifier_cell(self.key, self.caption);
        }
        if cell.inputs.len() > 1 && cell.inputs.iter().all(|one| one.max_length == Some(1)) {
            return amount
                || fits_one_per_box(self.value, cell.inputs.len())
                || is_identifier_cell(self.key, self.caption);
        }
        let Some(input) = cell.inputs.first() else {
            return true;
        };
        let rate = is_rate_cell(self.column_key, self.caption);
        if amount && !rate && !is_identifier_cell(self.column_key, self.caption) {
            return true;
        }
        let measure = text_measure(data, Some(input));
        // As it may print: in capitals, and a rate with its percent sign.
        let print = crate::printable::capitals(self.value) + if rate { " %" } else { "" };
        let side = |at: usize| input.inset[at].max(side_space(cell.w));
        measure.width(&print, default_input_size(data, input))
            <= cell.w - side(1) - side(3) - SPARE_PT
    }
}

fn remember_printed_label(map: &mut BTreeMap<String, String>, id: &str, printed: Option<&String>) {
    if let Some(printed) = printed.filter(|printed| !printed.trim().is_empty()) {
        map.entry(id.to_string())
            .or_insert_with(|| printed.trim().to_string());
    }
}

pub(crate) fn printed_label_map(data: &SheetData) -> BTreeMap<String, String> {
    let mut map = BTreeMap::new();
    for join in &data.writer_cells.joins {
        for id in &join.html_ids {
            remember_printed_label(&mut map, id, join.printed.as_ref());
        }
    }
    for join in &data.writer_cells.peso_joins {
        for id in &join.html_ids {
            remember_printed_label(&mut map, id, join.printed.as_ref());
        }
    }
    for join in &data.writer_cells.xbox_joins {
        for id in &join.html_ids {
            remember_printed_label(&mut map, id, join.printed.as_ref());
        }
    }
    for join in &data.writer_cells.money_joins {
        for cells in &join.cells {
            remember_printed_label(&mut map, &cells.peso_html_id, join.printed.as_ref());
            if let Some(id) = &cells.cent_html_id {
                remember_printed_label(&mut map, id, join.printed.as_ref());
            }
            if let Some(id) = &cells.decimal_html_id {
                remember_printed_label(&mut map, id, join.printed.as_ref());
            }
        }
    }
    for join in &data.writer_cells.date_joins {
        remember_printed_label(&mut map, &join.mm_html_id, join.printed.as_ref());
        if let Some(id) = &join.dd_html_id {
            remember_printed_label(&mut map, id, join.printed.as_ref());
        }
        remember_printed_label(&mut map, &join.yyyy_html_id, join.printed.as_ref());
    }
    for join in &data.writer_cells.derived_joins {
        remember_printed_label(&mut map, &join.html_id, join.printed.as_ref());
    }
    map
}

pub(crate) fn format_printed_label(raw: &str) -> String {
    let text = raw.trim();
    if let Some(stripped) = text.strip_suffix(')')
        && let Some(open) = stripped.rfind(" (")
    {
        let col = stripped[..open].trim();
        let context = stripped[open + 2..].trim();
        if let Some(row_pos) = context.find(" row ") {
            let schedule = context[..row_pos].trim();
            let row_part = context[row_pos + 1..].trim();
            if !schedule.is_empty() && !col.is_empty() {
                return format!("{schedule}, {row_part}, {col}");
            }
        }
    }
    if text.starts_with("Schedule ")
        && let Some(row_pos) = text.find(" row ")
    {
        let schedule = text[..row_pos].trim();
        let after_row = &text[row_pos + 5..];
        let digits = after_row
            .bytes()
            .take_while(|byte| byte.is_ascii_digit())
            .count();
        if digits > 0 {
            let row = &after_row[..digits];
            let column = after_row[digits..].trim();
            if !column.is_empty() {
                return format!("{schedule}, row {row}, {column}");
            }
        }
    }
    if let Some(after_part) = text.strip_prefix("Part ") {
        let mut tokens = after_part.splitn(3, ' ');
        if let (Some(roman), Some(item), Some(rest)) = (tokens.next(), tokens.next(), tokens.next())
            && item
                .bytes()
                .next()
                .is_some_and(|byte| byte.is_ascii_digit())
        {
            return format!("Part {roman}, Item {item} — {}", rest.trim());
        }
    }
    if let Some((first, rest)) = text.split_once(' ')
        && first
            .bytes()
            .next()
            .is_some_and(|byte| byte.is_ascii_digit())
        && first.len() <= 4
        && !rest.trim().is_empty()
    {
        return format!("Item {first} — {}", rest.trim());
    }
    text.to_string()
}

pub(crate) fn nearest_printed_caption(captions: &[TextData], cell: &CellData) -> Option<String> {
    let mut best: Option<(f64, &str)> = None;
    let mut fallback: Option<(f64, &str)> = None;
    for caption in captions {
        let text = caption.text.trim();
        if text.len() < 2 || !text.chars().any(|ch| ch.is_ascii_alphabetic()) {
            continue;
        }
        let dx = cell.x - caption.x;
        let dy = cell.y - caption.y;
        let distance = dx.abs() * 0.5 + dy.abs();
        if fallback
            .as_ref()
            .is_none_or(|(best_distance, _)| distance < *best_distance)
        {
            fallback = Some((distance, text));
        }
        if dy >= -4.0
            && dx >= -12.0
            && best
                .as_ref()
                .is_none_or(|(best_distance, _)| distance < *best_distance)
        {
            best = Some((distance, text));
        }
    }
    best.or(fallback).map(|(_, text)| text.to_string())
}

fn rewritten_fields(
    data: &SheetData,
    fields: &BTreeMap<String, String>,
) -> BTreeMap<String, String> {
    let mut out = fields.clone();
    for rewrite in &data.writer_cells.rewrites {
        let Some(value) = out.get_mut(&rewrite.writer_key) else {
            continue;
        };
        *value = match &rewrite.rewrite {
            WriterRewrite::ZeroBlank => two_slots(value, false).unwrap_or_default(),
            WriterRewrite::TwoDigitYear => two_slots(value, true).unwrap_or_default(),
            WriterRewrite::Trim => value.trim().to_string(),
            WriterRewrite::ZeroPad { width } => {
                let text = value.trim();
                if !text.is_empty()
                    && text.len() < *width as usize
                    && text.chars().all(|ch| ch.is_ascii_digit())
                {
                    format!("{text:0>width$}", width = *width as usize)
                } else {
                    text.to_string()
                }
            }
            WriterRewrite::WithoutPrefix { prefix } => {
                let text = value.trim();
                match text.get(..prefix.len()) {
                    Some(head) if head.eq_ignore_ascii_case(prefix) => {
                        text[prefix.len()..].trim_start().to_string()
                    }
                    _ => text.to_string(),
                }
            }
        };
    }
    let get = |key: &str| fields.get(key).map(|v| v.trim()).unwrap_or("");
    for join in &data.writer_cells.derived_joins {
        let printed = match &join.op {
            // The copy a lettered page's header repeats has a key of its own.
            DerivedJoinOp::Key { source } if *source != join.writer_key => {
                out.get(source).cloned().unwrap_or_default()
            }
            DerivedJoinOp::Key { .. }
            | DerivedJoinOp::Tick { .. }
            | DerivedJoinOp::ShortDate { .. } => {
                continue;
            }
            DerivedJoinOp::Line { source } => get(source).to_string(),
            // The leading space right-aligns a one-digit whole part in its
            // 2-slot comb, as for any padded amount.
            DerivedJoinOp::Whole { source } => crate::derived::rate_parts(get(source))
                .map(|(whole, _)| format!(" {whole}"))
                .unwrap_or_default(),
            DerivedJoinOp::Tenths { source } => crate::derived::rate_parts(get(source))
                .map(|(_, tenths)| tenths)
                .unwrap_or_default(),
            // The writer concatenates these parts byte-for-byte with an empty
            // separator (the executor TIN parts must not gain spaces). Values
            // needing separation, such as fixed-width address/ZIP derivations,
            // are composed upstream in the print map.
            DerivedJoinOp::Concat { sources } => {
                sources.iter().map(|key| get(key)).collect::<String>()
            }
        };
        if !printed.is_empty() {
            out.insert(join.writer_key.clone(), printed);
        }
    }
    out
}

fn date_part(text: &str) -> Option<&str> {
    let text = text.trim();
    (!text.is_empty() && text.chars().all(|c| c.is_ascii_digit()) && text.chars().any(|c| c != '0'))
        .then_some(text)
}

fn two_slots(text: &str, year: bool) -> Option<String> {
    let digits = date_part(text)?;
    match (year, digits.len()) {
        (true, n) if n >= 2 => Some(digits[n - 2..].to_string()),
        (false, 1 | 2) => Some(format!("{digits:0>2}")),
        _ => None,
    }
}

type Rect = (f64, f64, f64, f64);
type CellInputGeometry = (Rect, Option<InputData>);
type AmountColumn<'a> = ((usize, usize), Option<f64>, Vec<&'a CombGeom>);

#[derive(Clone)]
struct CellWork {
    cell: CellData,
    paper: usize,
    page: usize,
    runs: Vec<FilledTextRun>,
    converted_amount: bool,
    rect_value: String,
    /// The cell (or peso/cent union) box when its value prints as one plain
    /// rectangle: the comb's interior separators leave the page there.
    rect_box: Option<(f64, f64, f64, f64)>,
    /// The boxes of a comb that a text of their own runs over, whose
    /// separators leave the page as well.
    part_boxes: Vec<Rect>,
    /// The cell prints one plain peso amount (not an identifier or a rate).
    plain_amount: bool,
}

/// A peso amount with centavos as `fill_plain_cell` printed it: what it
/// needs to print the amount again on the right of its box.
struct RowAmount {
    key: String,
    print: String,
    caption: Option<String>,
    right: bool,
    /// A number typed without separators: it follows the amounts of its
    /// column, and those of its row only where it is a quantity.
    column_only: bool,
    /// A typed number that counts or measures (units, months), by the name
    /// of its field: it stands on the side of the amounts of its row.
    quantity: bool,
}

impl fmt::Debug for CellWork {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("CellWork")
            .field("cell_id", &self.cell.id)
            .field("paper", &self.paper)
            .field("page", &self.page)
            .field("runs", &self.runs)
            .field("converted_amount", &self.converted_amount)
            .field("rect_value", &crate::model::RedactedText(&self.rect_value))
            .field("rect_box", &self.rect_box)
            .field("part_boxes", &self.part_boxes)
            .finish()
    }
}

struct FillPass<'a> {
    data: &'a SheetData,
    /// Those of every page, by paper and page.
    marks: Vec<Vec<PageMarks>>,
    fields: BTreeMap<String, String>,
    cells: BTreeMap<String, CellWork>,
    input_cells: BTreeMap<String, String>,
    /// Peso amounts in plain cells, by cell, as last printed.
    row_amounts: BTreeMap<String, RowAmount>,
    /// Cells whose amount prints on the right because its row's amounts do.
    right_cells: BTreeSet<String>,
    /// Typed numbers that follow a column of amounts with centavos.
    centavo_cells: BTreeSet<String>,
    /// The boxes whose text needs more height than they have.
    taller: crate::tall_rows::TallerCells,
    /// The boxes of tables whose text prints a little smaller to stay on one
    /// line.
    smaller: BTreeSet<String>,
    /// See [`later_header_cells`].
    headers: BTreeSet<&'a str>,
    /// The form before it grew: a column is judged on its own page, wherever
    /// its rows print.
    own: &'a SheetData,
}

impl fmt::Debug for FillPass<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("FillPass")
            .field("fields_len", &self.fields.len())
            .field("cells_len", &self.cells.len())
            .field("input_cells_len", &self.input_cells.len())
            .finish()
    }
}

/// Whether lane-A conversion statically reserved the writer's right value
/// padding for this key/cell. The runtime value branch is dynamic; this only
/// says whether the committed inset contains padding that must be removed for
/// a value taking the writer's ordinary left-aligned branch.
pub(crate) fn writer_statically_right_aligned(key: &str, caption: Option<&str>) -> bool {
    !is_rate_cell(key, caption)
        && !is_non_numeric_writer_key(key)
        && (is_amount_typed_cell(key, caption) || is_quantity_typed_key(key))
}

fn key_tokens(key: &str) -> Vec<String> {
    let mut tokens = Vec::new();
    let mut current = String::new();
    let mut previous = None::<char>;
    for ch in key.chars() {
        if !ch.is_ascii_alphanumeric() {
            if !current.is_empty() {
                tokens.push(current.to_ascii_lowercase());
                current.clear();
            }
            previous = None;
            continue;
        }
        let boundary = previous.is_some_and(|prev| {
            ((prev.is_ascii_lowercase() || prev.is_ascii_digit()) && ch.is_ascii_uppercase())
                || (prev.is_ascii_alphabetic() && ch.is_ascii_digit())
                || (prev.is_ascii_digit() && ch.is_ascii_alphabetic())
        });
        if boundary && !current.is_empty() {
            tokens.push(current.to_ascii_lowercase());
            current.clear();
        }
        current.push(ch);
        previous = Some(ch);
    }
    if !current.is_empty() {
        tokens.push(current.to_ascii_lowercase());
    }
    tokens
}

fn is_non_numeric_writer_key(key: &str) -> bool {
    let tokens = key_tokens(key);
    let lower = key.to_ascii_lowercase();
    if lower
        .rsplit(':')
        .next()
        .unwrap_or(&lower)
        .starts_with("txtreceipt")
    {
        return true;
    }
    if lower.contains("officialreceiptnumber") {
        return false;
    }
    let quantity = tokens.iter().any(|token| {
        matches!(
            token.as_str(),
            "area"
                | "share"
                | "shares"
                | "qty"
                | "quantity"
                | "volume"
                | "metric"
                | "liter"
                | "gram"
                | "kilo"
                | "weight"
                | "installment"
                | "installments"
        )
    });
    tokens.iter().any(|token| {
        matches!(
            token.as_str(),
            "desc"
                | "description"
                | "nat"
                | "nature"
                | "name"
                | "addr"
                | "address"
                | "email"
                | "phone"
                | "title"
                | "taxpayer"
                | "tin"
                | "atc"
                | "code"
                | "zip"
                | "rdo"
                | "date"
                | "status"
                | "remarks"
                | "class"
                | "classification"
                | "location"
                | "particular"
                | "particulars"
                | "oct"
                | "tct"
                | "cct"
                | "bank"
                | "check"
                | "ror"
                | "drawee"
                | "kind"
                | "type"
                | "cert"
        ) || (!quantity && matches!(token.as_str(), "no" | "number"))
    })
}

/// Whether this committed sheet comes from the lane-A conversion that folds
/// the HTML writer's right value padding into input insets. That conversion is
/// atomic for a sheet. The pre-padding frozen corpus never positions an
/// ordinary input's right edge on the converted grid values this scans for;
/// this compatibility test keeps pre-padding sheets measurable until the
/// schema carries the padding as an explicit field.
/// The preprinted decimal-point position for a committed cell, when the
/// official sheet carries that dot. This is the runtime-data counterpart of
/// the converter's scan and decides whether writer value padding is 1 pt.
pub(crate) fn preprinted_decimal_mark_in_sheet(
    data: &SheetData,
    cell: &CellData,
) -> Option<(f64, f64)> {
    let page = data
        .papers
        .iter()
        .flat_map(|paper| &paper.pages)
        .find(|page| page.cells.iter().any(|candidate| candidate.id == cell.id))?;
    decimal_mark(&decimal_points(page), cell)
}

/// The centres of the decimal points `page` prints. A mark that moved with its
/// row counts where it prints.
fn decimal_points(page: &crate::model::FormPageData) -> Vec<(f64, f64)> {
    let mut points = Vec::new();
    for rule in &page.rules {
        let RuleData::Path(path) = rule else {
            continue;
        };
        for subpath in path.d.split('M').filter(|part| !part.is_empty()) {
            let Some((x0, x1, y0, y1)) = parse_svg_path_bbox(subpath) else {
                continue;
            };
            let m = path.matrix;
            let (x0, x1) = (m[0] * x0 + m[4], m[0] * x1 + m[4]);
            let (y0, y1) = (m[3] * y0 + m[5], m[3] * y1 + m[5]);
            if (0.4..=4.0).contains(&(x1 - x0)) && (0.4..=4.0).contains(&(y1 - y0)) {
                points.push(((x0 + x1) * 0.5, (y0 + y1) * 0.5));
            }
        }
    }
    let captions = page.captions.iter();
    points.extend(
        captions
            .filter(|caption| caption.text.trim() == ".")
            .map(|caption| (caption.x + 1.0, caption.y + 3.0)),
    );
    points
}

/// The one of `points` in the box of `cell`, from the box's left edge, and the
/// box's width.
fn decimal_mark(points: &[(f64, f64)], cell: &CellData) -> Option<(f64, f64)> {
    if cell.w < 30.0 {
        return None;
    }
    points
        .iter()
        .find(|(cx, cy)| {
            let right_gap = (cell.x + cell.w) - cx;
            *cx >= cell.x + cell.w * 0.5
                && *cx <= cell.x + cell.w - 8.0
                && (8.0..=38.0).contains(&right_gap)
                && *cy >= cell.y + cell.h * 0.35
                && *cy <= cell.y + cell.h + 1.0
        })
        .map(|(cx, _)| (cx - cell.x, cell.w))
}

/// `input` with lane-A's statically encoded writer value padding removed.
/// Returns `None` when this sheet/key pair has no such encoded padding.
/// A table row of amounts: one page, one row top and height (to 0.5 pt).
type AmountRow = (usize, usize, i64, i64);

/// The box of the form that a box of a grown page is, or was copied from.
fn own_id(id: &str) -> &str {
    id.split(['+', '~', '@']).next().unwrap_or(id)
}

/// The table column of a cell: one page of the form, one left edge and width
/// (to 0.5 pt). Rows that go on on a lettered page stay in it: a box keeps the
/// name its own page gives it (`p2c17`).
fn amount_column(work: &CellWork) -> AmountRow {
    let own_page = work.cell.id.strip_prefix('p').and_then(|id| {
        let digits = id.split(|ch: char| !ch.is_ascii_digit()).next()?;
        digits.parse::<usize>().ok()
    });
    (
        work.paper,
        own_page.map_or(work.page, |page| page.saturating_sub(1)),
        (work.cell.x * 2.0).round() as i64,
        (work.cell.w * 2.0).round() as i64,
    )
}

/// The row and size of a cell printed as one single-line peso amount.
fn amount_row(work: &CellWork) -> Option<(AmountRow, f64)> {
    let [run] = work.runs.as_slice() else {
        return None;
    };
    let text = &run.text;
    (work.plain_amount && run.slot_index.is_none() && !text.text.contains('\n')).then(|| {
        let row = (
            work.paper,
            work.page,
            (work.cell.y * 2.0).round() as i64,
            (work.cell.h * 2.0).round() as i64,
        );
        (row, text.size)
    })
}

/// The row and size of a cell printed as one single-line value in a plain
/// box.
fn row_value(work: &CellWork) -> Option<(AmountRow, f64)> {
    row_text(work).filter(|_| !work.runs[0].text.text.contains('\n'))
}

/// A text of any number of lines, with the row it stands in and its size.
fn row_text(work: &CellWork) -> Option<(AmountRow, f64)> {
    let [run] = work.runs.as_slice() else {
        return None;
    };
    let text = &run.text;
    let plain = run.slot_index.is_none()
        && work.cell.comb.is_none()
        && work.cell.comb_slots.is_empty()
        && text.transform == crate::model::IDENTITY_MATRIX
        && !text.text.trim().is_empty();
    plain.then(|| {
        let row = (
            work.paper,
            work.page,
            (work.cell.y * 2.0).round() as i64,
            (work.cell.h * 2.0).round() as i64,
        );
        (row, text.size)
    })
}

/// The right edge of an amount in `cell`, clear of the side of the cell.
fn amount_right(cell: &CellData, text: &TextData) -> f64 {
    (text.x + text.w).min(cell.x + cell.w - AMOUNT_GAP_PT)
}

/// What `cell` leaves an amount with its gap on both sides, its right edge
/// where it is.
fn amount_room(cell: &CellData, text: &TextData) -> f64 {
    match text.align {
        TextAlign::Right => amount_right(cell, text) - cell.x - AMOUNT_GAP_PT,
        _ => cell.w - 2.0 * AMOUNT_GAP_PT,
    }
}

/// The measure of an amount as it is drawn.
fn amount_measure(text: &TextData) -> TextMeasure {
    TextMeasure {
        face: Face::Arimo,
        word_spacing_pt: text.word_spacing,
        letter_spacing_pt: text.letter_spacing,
    }
}

/// The clear space a text keeps from the lines on both sides of its box, pt.
pub(crate) const TEXT_SIDE_PT: f64 = 2.0;

/// The space at the sides of a box `width` wide: a box of a few letters has
/// no room for all of it.
pub(crate) fn side_space(width: f64) -> f64 {
    TEXT_SIDE_PT.min(width * 0.08)
}

/// `input` with the clear space of a text on both sides.
fn with_side_space(mut input: InputData, width: f64) -> InputData {
    for side in [1, 3] {
        input.inset[side] = input.inset[side].max(side_space(width));
    }
    input
}

pub(crate) fn input_without_encoded_writer_value_padding(
    data: &SheetData,
    key: &str,
    caption: Option<&str>,
    input: &InputData,
    cell: &CellData,
) -> Option<InputData> {
    writer_statically_right_aligned(key, caption).then(|| {
        without_value_padding(
            input,
            preprinted_decimal_mark_in_sheet(data, cell).is_some(),
        )
    })
}

/// The input of a right-aligned value without the padding the conversion
/// encoded in it: 1 pt beside a decimal point the box prints, else 2 pt.
fn without_value_padding(input: &InputData, printed_point: bool) -> InputData {
    let value_padding = if printed_point { 1.0 } else { 2.0 };
    let mut unpadded = input.clone();
    // Conversion-encoded padding is recoverable when it is present: it is
    // exactly the writer's 1/2 pt increment over the input's own content
    // inset. A smaller inset is therefore an older/unencoded input and must
    // be measured as it is, never clamped to zero.
    if unpadded.inset[1] + 1e-6 >= value_padding {
        unpadded.inset[1] -= value_padding;
    }
    unpadded
}

/// The drawing input after the writer's dynamic right-align branch adds its
/// value padding. Applying it to the unpadded geometry keeps this correct for
/// both sheet data with conversion-encoded padding and older/unencoded data.
pub(crate) fn input_with_writer_value_padding(
    data: &SheetData,
    key: &str,
    caption: Option<&str>,
    input: &InputData,
    cell: &CellData,
) -> InputData {
    input_without_encoded_writer_value_padding(data, key, caption, input, cell)
        .map_or_else(|| input.clone(), with_value_padding)
}

/// `unpadded` with the padding the writer gives a right-aligned value: its
/// 1 pt exists only on the generated peso/cents pair of a preprinted-decimal
/// money split, every other one gets 2 pt.
fn with_value_padding(mut unpadded: InputData) -> InputData {
    unpadded.inset[1] += 2.0;
    unpadded
}

/// The drawing input of an amount that follows its table to the right: 2 pt
/// from the box edge, like the amounts it follows, where that costs the
/// amount no size; in a box too narrow for that, the input as it is.
pub(crate) fn input_following_to_right(
    data: &SheetData,
    cell: &CellData,
    input: InputData,
    text: &str,
) -> InputData {
    let size = |input: &InputData| {
        fit_plain_text_for_input(data, cell.w, cell.h, input, text, false, true)
            .map(|fit| fit.font_size_pt)
    };
    let mut spaced = input.clone();
    spaced.inset[1] += 2.0;
    match (size(&spaced), size(&input)) {
        (None, _) => spaced,
        (Some(with), Some(without)) if with + FIT_EPSILON_PT >= without => spaced,
        _ => input,
    }
}

/// The most a row number may run past the start of the value typed after it
/// and still count as ending where the value starts.
const ROW_NUMBER_OVERLAP_PT: f64 = 0.8;

/// The cell with its typed value clear of a row number the form prints in the
/// same box: where the number ends at the value's start (less than half a word
/// space before it), the value starts one word space after the number.
fn cell_clear_of_row_number(captions: &[TextData], cell: &CellData) -> CellData {
    let mut cleared = cell.clone();
    let [input] = cleared.inputs.as_mut_slice() else {
        return cleared;
    };
    if input.style.align != TextAlign::Left || !cell.comb_slots.is_empty() {
        return cleared;
    }
    let start = cell.x + input.inset[3];
    let word_space = Face::of_name(&input.style.face).char_ems(' ') * input.style.size;
    let number_end = captions
        .iter()
        .filter(|caption| {
            let number = caption.text.trim();
            let baseline = caption.anchor_y + caption.transform[5];
            !number.is_empty()
                && number.bytes().all(|byte| byte.is_ascii_digit())
                && caption.anchor == TextAnchor::Baseline
                && caption.transform[..4] == [1.0, 0.0, 0.0, 1.0]
                && caption.x + caption.transform[4] >= cell.x - 0.5
                && (cell.y..=cell.y + cell.h).contains(&baseline)
        })
        .map(|caption| {
            let measure = TextMeasure {
                face: Face::of_name(&caption.face),
                word_spacing_pt: caption.word_spacing,
                letter_spacing_pt: caption.letter_spacing,
            };
            caption.x + caption.transform[4] + measure.width(caption.text.trim_end(), caption.size)
        })
        .filter(|end| (-ROW_NUMBER_OVERLAP_PT..word_space / 2.0).contains(&(start - end)))
        .fold(f64::NEG_INFINITY, f64::max);
    if number_end.is_finite() {
        input.inset[3] += number_end + word_space - start;
    }
    cleared
}

/// What a page prints that its values stand by, looked up once for all of its
/// boxes.
struct PageMarks {
    /// The dark lines at most 1 pt thick, as left, right, top and bottom, from
    /// the top of the page down.
    thin_lines: Vec<[f64; 4]>,
    /// See [`decimal_points`].
    points: Vec<(f64, f64)>,
}

impl PageMarks {
    fn of(page: &crate::model::FormPageData) -> Self {
        let mut thin_lines: Vec<[f64; 4]> = page
            .rules
            .iter()
            .filter_map(|rule| match rule {
                RuleData::Rect(rect)
                    if rect.h > 0.0 && rect.h <= 1.0 && is_dark_paint(&rect.fill) =>
                {
                    Some([rect.x, rect.x + rect.w, rect.y, rect.y + rect.h])
                }
                _ => None,
            })
            .collect();
        thin_lines.sort_by(|a, b| a[2].total_cmp(&b[2]));
        Self {
            thin_lines,
            points: decimal_points(page),
        }
    }

    /// The top of the writing line the page draws inside the cell: a dark rule
    /// at most 1 pt thick, clear of the cell's top and bottom edges, under at
    /// least half the cell's width.
    fn writing_line(&self, cell: &CellData) -> Option<f64> {
        let first = self
            .thin_lines
            .partition_point(|line| line[2] <= cell.y + 2.0);
        self.thin_lines[first..]
            .iter()
            .take_while(|line| line[2] < cell.y + cell.h)
            .find(|[left, right, _, bottom]| {
                let under = right.min(cell.x + cell.w) - left.max(cell.x);
                *bottom < cell.y + cell.h - 1.5 && under >= 0.5 * cell.w
            })
            .map(|line| line[2])
    }
}

/// The most the type sizes of the boxes of one table row differ and still
/// count as one size.
const ROW_TYPE_SIZE_REACH_PT: f64 = 0.05;

/// The least a value typed on a writing line stays above that line when it
/// takes the place of its row's values: one CSS pixel, the farthest the pixel
/// grid moves a baseline.
const WRITING_LINE_CLEAR_PT: f64 = 0.75;

/// The input of a cell that holds one value on one line in a plain box.
fn one_line_input(cell: &CellData) -> Option<&InputData> {
    match cell.inputs.as_slice() {
        [input] if !input.style.wrap && cell.comb.is_none() && cell.comb_slots.is_empty() => {
            Some(input)
        }
        _ => None,
    }
}

/// The cell with the value typed on its writing line standing where the other
/// values of its table row stand. The boxes of the row (one top and one
/// height, to half a point) that hold one value on one line in the cell's face
/// and size, where they all agree, give the cell their top and bottom insets
/// and their line height: a name typed after the row number prints on the
/// baseline of the figures beside it. Where that baseline would not stay
/// clear above the writing line, the cell stays as the form has it.
fn cell_on_row_baseline(
    page: &crate::model::FormPageData,
    marks: &PageMarks,
    mut cell: CellData,
) -> CellData {
    let Some(line_top) = marks.writing_line(&cell) else {
        return cell;
    };
    let Some(own) = one_line_input(&cell) else {
        return cell;
    };
    let half_points = |value: f64| (value * 2.0).round() as i64;
    let mut places = page
        .cells
        .iter()
        .filter(|peer| {
            peer.id != cell.id
                && half_points(peer.y) == half_points(cell.y)
                && half_points(peer.h) == half_points(cell.h)
                && marks.writing_line(peer).is_none()
        })
        .filter_map(one_line_input)
        .filter(|peer| {
            peer.style.face == own.style.face
                && (peer.style.size - own.style.size).abs() <= ROW_TYPE_SIZE_REACH_PT
        })
        .map(|peer| (peer.inset[0], peer.inset[2], peer.style.line_height));
    let Some((top, bottom, line_height)) = places.next() else {
        return cell;
    };
    let same = |a: f64, b: f64| (a - b).abs() < 0.005;
    if !places.all(|(t, b, l)| same(t, top) && same(b, bottom) && same(l, line_height)) {
        return cell;
    }
    let baseline = crate::ops::value_baseline_before_rounding(
        &own.style.face,
        own.style.size,
        line_height,
        cell.y + top,
        cell.h - top - bottom,
    );
    if line_top - baseline < WRITING_LINE_CLEAR_PT {
        return cell;
    }
    let input = &mut cell.inputs[0];
    input.inset[0] = top;
    input.inset[2] = bottom;
    input.style.line_height = line_height;
    cell
}

impl<'a> FillPass<'a> {
    fn new(data: &'a SheetData, original_fields: &BTreeMap<String, String>) -> Self {
        let fields = rewritten_fields(data, original_fields);
        let mut cells = BTreeMap::new();
        let mut input_cells = BTreeMap::new();
        let marks: Vec<Vec<PageMarks>> = data
            .papers
            .iter()
            .map(|paper| paper.pages.iter().map(PageMarks::of).collect())
            .collect();
        for (paper_index, paper) in data.papers.iter().enumerate() {
            for (page_index, page) in paper.pages.iter().enumerate() {
                let marks = &marks[paper_index][page_index];
                for cell in &page.cells {
                    cells.insert(
                        cell.id.clone(),
                        CellWork {
                            cell: cell_on_row_baseline(
                                page,
                                marks,
                                cell_clear_of_row_number(&page.captions, cell),
                            ),
                            paper: paper_index,
                            page: page_index,
                            runs: Vec::new(),
                            converted_amount: false,
                            rect_value: String::new(),
                            rect_box: None,
                            part_boxes: Vec::new(),
                            plain_amount: false,
                        },
                    );
                    for input in cell.inputs.iter().chain(
                        cell.comb_slots
                            .iter()
                            .filter_map(|slot| slot.input.as_ref()),
                    ) {
                        if !input.id.is_empty() {
                            input_cells.insert(input.id.clone(), cell.id.clone());
                        }
                    }
                }
            }
        }
        Self {
            data,
            marks,
            fields,
            cells,
            input_cells,
            row_amounts: BTreeMap::new(),
            right_cells: BTreeSet::new(),
            centavo_cells: BTreeSet::new(),
            taller: crate::tall_rows::TallerCells::new(),
            smaller: BTreeSet::new(),
            headers: BTreeSet::new(),
            own: data,
        }
    }

    /// The pass over `data`, which the form of `own` grew to or is.
    fn over(data: &'a SheetData, fields: &BTreeMap<String, String>, own: &OwnPages<'a>) -> Self {
        #[cfg(test)]
        PASSES.with(|passes| passes.set(passes.get() + 1));
        Self {
            headers: own.headers.clone(),
            own: own.data,
            ..Self::new(data, fields)
        }
    }

    /// Puts every value in its box; what the boxes need beyond their height
    /// is known then.
    fn fill_values(mut self, forced: &BTreeSet<String>) -> Self {
        self.fill_derived_short_dates();
        let plan = self.line_group_plan();
        self.fill_direct_and_text_joins(&plan, forced);
        self.fill_money_joins(forced);
        self.fill_peso_joins(forced);
        self.fill_date_joins();
        self.fill_xbox_joins();
        self.split_single_character_cells();
        self.fill_preprinted_branch_combs();
        self.blank_empty_forced_cells(forced);
        self.align_row_amounts();
        self
    }

    fn run(self, forced: &BTreeSet<String>) -> Self {
        let mut pass = self.fill_values(forced);
        pass.settle_sizes();
        pass
    }

    /// Brings the values of a row and of a column to one size, and parts the
    /// texts that go on over more pages.
    fn settle_sizes(&mut self) {
        self.keep_converted_text_off_ink();
        self.unify_group_font_sizes();
        self.fit_low_rows();
        // The texts of a row take its size too, and may lower its amounts.
        self.unify_amount_sizes();
        for _ in 0..SIZE_ROUNDS_MAX {
            self.unify_row_value_sizes();
            let columns = self.unify_smaller_columns();
            if !self.unify_amount_sizes() && !columns {
                break;
            }
        }
        self.narrow_small_amounts();
        self.continue_printed_prefixes();
        self.continue_long_texts();
    }

    /// A value on one line in a row too low for its type prints smaller, so
    /// that its ink keeps clear of the lines over and under the row; no text
    /// under 7 pt on the paper for it and no amount under 6 pt.
    fn fit_low_rows(&mut self) {
        let text_floor = self.one_line_floor();
        let amount_floor = a4_min_text_pt_for_sheet(self.data) * AMOUNT_MIN_PT / PLAIN_TEXT_MIN_PT;
        let data = self.data;
        let lines_of = |paper: &'a crate::model::SheetPaperData| -> Vec<Vec<&'a RectRule>> {
            let pages = paper.pages.iter();
            pages
                .map(|page| crate::ops::row_lines(&page.rules))
                .collect()
        };
        let lines: Vec<_> = data.papers.iter().map(lines_of).collect();
        for work in self.cells.values_mut() {
            let lines = &lines[work.paper][work.page];
            let amount = amount_row(work).is_some();
            if !amount && row_value(work).is_none() {
                continue;
            }
            let (Some(over), Some(under)) = (
                crate::ops::line_over(lines, &work.cell),
                crate::ops::line_under_box(lines, &work.cell),
            ) else {
                continue;
            };
            let text = &mut work.runs[0].text;
            let largest = crate::ops::largest_type_between_lines(text, under - over);
            let floor = if amount { amount_floor } else { text_floor };
            if largest < text.size {
                text.size = floor_size(largest).max(floor).min(text.size);
            }
        }
    }

    /// The typed values of one table row print at one size: the smallest
    /// that a text or an amount of the row needs, texts never under 7 pt on
    /// the paper. A value too small to read, a text on several lines and a
    /// TIN or code squeezed into a narrow box do not set the size of their
    /// row.
    fn unify_row_value_sizes(&mut self) {
        let prefixed = self.printed_code_prefixes();
        let text_size = self.one_line_floor();
        let mut rows: BTreeMap<AmountRow, Vec<(String, f64, bool)>> = BTreeMap::new();
        for (cell_id, work) in &self.cells {
            if prefixed.contains_key(cell_id) {
                continue;
            }
            let Some((row, size)) = row_text(work) else {
                continue;
            };
            // A text on several lines follows its row.
            let sets_size = row_value(work).is_some()
                && size >= crate::continuation::LEGIBLE_MIN_PT
                && !is_identifier_cell(&work.cell.writer_key, None);
            rows.entry(row)
                .or_default()
                .push((cell_id.clone(), size, sets_size));
        }
        for values in rows.into_values() {
            let row_size = values
                .iter()
                .filter(|(_, _, sets_size)| *sets_size)
                .map(|(_, size, _)| *size)
                .min_by(f64::total_cmp);
            let Some(row_size) = row_size else {
                continue;
            };
            for (cell_id, size, _) in values {
                // A text keeps a readable size beside a smaller amount.
                let amount = self
                    .cells
                    .get(&cell_id)
                    .is_some_and(|work| amount_row(work).is_some());
                let row_size = if amount {
                    row_size
                } else {
                    row_size.max(text_size)
                };
                if size > row_size + FIT_EPSILON_PT
                    && let Some(run) = self.work(&cell_id).and_then(|work| work.runs.first_mut())
                {
                    run.text.size = row_size;
                }
            }
        }
    }

    /// Where a text of a table prints a little smaller to stay on one line,
    /// its whole column prints at that size, the texts of its row with it,
    /// and their columns in turn. The amounts keep their own rule. Whether
    /// any text changed its size.
    fn unify_smaller_columns(&mut self) -> bool {
        struct Text {
            cell: String,
            row: AmountRow,
            column: Option<usize>,
            sets_row: bool,
            size: f64,
            smaller: bool,
        }
        if self.smaller.is_empty() {
            return false;
        }
        let columns = plain_value_columns(self.own);
        let prefixed = self.printed_code_prefixes();
        let mut texts: Vec<Text> = self
            .cells
            .iter()
            .filter(|(cell_id, work)| {
                !prefixed.contains_key(*cell_id) && amount_row(work).is_none()
            })
            .filter_map(|(cell_id, work)| {
                let (row, size) = row_text(work)?;
                let source = own_id(cell_id);
                Some(Text {
                    cell: cell_id.clone(),
                    row,
                    column: columns.get(source).copied(),
                    sets_row: row_value(work).is_some()
                        && !is_identifier_cell(&work.cell.writer_key, None),
                    size,
                    smaller: self.smaller.contains(cell_id),
                })
            })
            .collect();
        let mut changed = false;
        loop {
            let mut rows: BTreeMap<AmountRow, f64> = BTreeMap::new();
            let mut of_columns: BTreeMap<usize, f64> = BTreeMap::new();
            for text in texts.iter().filter(|text| text.smaller) {
                if let Some(column) = text.column {
                    let column = of_columns.entry(column).or_insert(text.size);
                    *column = column.min(text.size);
                }
                if text.sets_row {
                    let row = rows.entry(text.row).or_insert(text.size);
                    *row = row.min(text.size);
                }
            }
            let mut settled = true;
            for text in &mut texts {
                let row = rows.get(&text.row).copied().unwrap_or(f64::INFINITY);
                let column = text
                    .column
                    .and_then(|column| of_columns.get(&column).copied())
                    .unwrap_or(f64::INFINITY);
                let size = row.min(column);
                if text.size > size + FIT_EPSILON_PT {
                    text.size = size;
                    text.smaller = true;
                    settled = false;
                } else if !text.smaller && (text.size - size).abs() <= FIT_EPSILON_PT {
                    text.smaller = true;
                    settled = false;
                }
            }
            if settled {
                break;
            }
        }
        for text in texts.into_iter().filter(|text| text.smaller) {
            if let Some(run) = self.work(&text.cell).and_then(|work| work.runs.first_mut())
                && run.text.size > text.size + FIT_EPSILON_PT
            {
                run.text.size = text.size;
                changed = true;
            }
        }
        changed
    }

    /// The amounts of a table that would print under 6 pt on the paper get
    /// narrower digits first, down to 80% of their width: the whole table
    /// takes one size and one width.
    fn narrow_small_amounts(&mut self) {
        struct Amount {
            cell: String,
            row: AmountRow,
            column: Option<usize>,
            table: usize,
            /// The part of its width that keeps the gap on both sides at 6 pt.
            width: f64,
            size: f64,
        }
        let columns = plain_value_columns(self.own);
        let floor = a4_min_text_pt_for_sheet(self.data) * AMOUNT_MIN_PT / PLAIN_TEXT_MIN_PT;
        let mut amounts: Vec<Amount> = Vec::new();
        for (cell_id, work) in &self.cells {
            let Some((row, size)) = amount_row(work) else {
                continue;
            };
            let source = own_id(cell_id);
            let text = &work.runs[0].text;
            let width = amount_measure(text).width(&text.text, floor);
            amounts.push(Amount {
                cell: cell_id.clone(),
                row,
                column: columns.get(source).copied(),
                table: amounts.len(),
                width: (amount_room(&work.cell, text) / width).min(1.0),
                size,
            });
        }
        // The rows and columns amounts share make one table of them.
        loop {
            let mut rows: BTreeMap<AmountRow, usize> = BTreeMap::new();
            let mut of_columns: BTreeMap<usize, usize> = BTreeMap::new();
            for amount in &amounts {
                let row = rows.entry(amount.row).or_insert(amount.table);
                *row = (*row).min(amount.table);
                if let Some(column) = amount.column {
                    let column = of_columns.entry(column).or_insert(amount.table);
                    *column = (*column).min(amount.table);
                }
            }
            let mut settled = true;
            for amount in &mut amounts {
                let column = amount
                    .column
                    .map_or(usize::MAX, |column| of_columns[&column]);
                let table = rows[&amount.row].min(column);
                settled &= table == amount.table;
                amount.table = table;
            }
            if settled {
                break;
            }
        }
        let mut tables: BTreeMap<usize, (f64, f64)> = BTreeMap::new();
        for amount in &amounts {
            let table = tables
                .entry(amount.table)
                .or_insert((amount.width, amount.size));
            *table = (table.0.min(amount.width), table.1.min(amount.size));
        }
        for amount in amounts {
            let (width, size) = tables[&amount.table];
            if size >= floor - FIT_EPSILON_PT {
                continue;
            }
            let (size, width) = if width >= AMOUNT_WIDTH_MIN {
                (floor, width)
            } else {
                ((size / AMOUNT_WIDTH_MIN).min(floor), AMOUNT_WIDTH_MIN)
            };
            let Some(run) = self
                .work(&amount.cell)
                .and_then(|work| work.runs.first_mut())
            else {
                continue;
            };
            // The text's own box is as much wider, about the same middle.
            let text = &mut run.text;
            let wide = text.w / width;
            text.x -= (wide - text.w) / 2.0;
            text.w = wide;
            text.pivot[0] = wide / 2.0;
            text.transform[0] = width;
            text.size = size;
        }
    }

    /// The amounts of one table row and of one table column, those of the
    /// column's added rows with them, print at one size: the largest at which
    /// each keeps a small gap from both sides of its box, and not under 6 pt
    /// on the paper for the gap's sake. Whether any amount changed its size.
    fn unify_amount_sizes(&mut self) -> bool {
        struct Amount {
            cell: String,
            row: AmountRow,
            column: Option<usize>,
            right: f64,
            size: f64,
        }
        let columns = plain_value_columns(self.own);
        let floor = a4_min_text_pt_for_sheet(self.data) * AMOUNT_MIN_PT / PLAIN_TEXT_MIN_PT;
        let mut amounts: Vec<Amount> = Vec::new();
        for (cell_id, work) in &self.cells {
            let Some((row, _)) = amount_row(work) else {
                continue;
            };
            let source = own_id(cell_id);
            let text = &work.runs[0].text;
            let room = amount_room(&work.cell, text);
            let clear = amount_measure(text).fit(room, &text.text, text.size);
            amounts.push(Amount {
                cell: cell_id.clone(),
                row,
                column: columns.get(source).copied(),
                right: amount_right(&work.cell, text),
                size: clear.max(floor.min(text.size)),
            });
        }
        // A row's size lowers its columns, and theirs their other rows.
        loop {
            let mut rows: BTreeMap<AmountRow, f64> = BTreeMap::new();
            let mut of_columns: BTreeMap<usize, f64> = BTreeMap::new();
            for amount in &amounts {
                let row = rows.entry(amount.row).or_insert(amount.size);
                *row = row.min(amount.size);
                if let Some(column) = amount.column {
                    let column = of_columns.entry(column).or_insert(amount.size);
                    *column = column.min(amount.size);
                }
            }
            let mut settled = true;
            for amount in &mut amounts {
                let column = amount
                    .column
                    .map_or(f64::INFINITY, |column| of_columns[&column]);
                let size = rows[&amount.row].min(column);
                settled &= size >= amount.size;
                amount.size = size;
            }
            if settled {
                break;
            }
        }
        let mut changed = false;
        for amount in amounts {
            let Some(run) = self
                .work(&amount.cell)
                .and_then(|work| work.runs.first_mut())
            else {
                continue;
            };
            let text = &mut run.text;
            if text.size > amount.size + FIT_EPSILON_PT {
                text.size = amount.size;
                changed = true;
            }
            if text.align == TextAlign::Right && text.x + text.w > amount.right {
                text.w = amount.right - text.x;
            }
        }
        changed
    }

    /// The cells whose code the form starts itself: a caption of two or
    /// three capital letters ("XP", "XA") printed in the cell, left of the
    /// box the rest of the code is typed in. Each with that caption's type
    /// size and baseline.
    fn printed_code_prefixes(&self) -> BTreeMap<String, (f64, f64)> {
        let mut prefixes = BTreeMap::new();
        for (cell_id, work) in &self.cells {
            let cell = &work.cell;
            let [input] = cell.inputs.as_slice() else {
                continue;
            };
            let Some(page) = self
                .data
                .papers
                .get(work.paper)
                .and_then(|paper| paper.pages.get(work.page))
            else {
                continue;
            };
            let prefix = page.captions.iter().find(|caption| {
                let text = caption.text.trim();
                caption.anchor == TextAnchor::Baseline
                    && caption.transform[..4] == [1.0, 0.0, 0.0, 1.0]
                    && (2..=3).contains(&text.len())
                    && text.bytes().all(|byte| byte.is_ascii_uppercase())
                    && (cell.x..cell.x + input.inset[3]).contains(&caption.x)
                    && (cell.y..=cell.y + cell.h).contains(&caption.y)
            });
            if let Some(prefix) = prefix {
                prefixes.insert(
                    cell_id.clone(),
                    (prefix.size, prefix.anchor_y + prefix.transform[5]),
                );
            }
        }
        prefixes
    }

    /// A code whose prefix the form prints in its cell reads as one code
    /// with that prefix: it sits on the printed prefix's baseline, at the
    /// prefix's size where its box has the room.
    fn continue_printed_prefixes(&mut self) {
        for (cell_id, (size, baseline)) in self.printed_code_prefixes() {
            let Some(work) = self.cell(&cell_id) else {
                continue;
            };
            let [input] = work.cell.inputs.as_slice() else {
                continue;
            };
            let [run] = work.runs.as_slice() else {
                continue;
            };
            if run.slot_index.is_some() || run.text.text.contains('\n') {
                continue;
            }
            let room = work.cell.w - input.inset[1] - input.inset[3];
            let fits = self.measure(input).width(&run.text.text, size) <= room + FIT_EPSILON_PT;
            let size = if fits { size } else { run.text.size.min(size) };
            // The run's box clips it: where the prefix's baseline lies
            // outside that box, the box grows to the cell's height.
            let (top, height) = (work.cell.y, work.cell.h);
            if !(top..=top + height).contains(&baseline) {
                continue;
            }
            if let Some(run) = self.work(&cell_id).and_then(|work| work.runs.first_mut()) {
                let text = &mut run.text;
                if !(text.y..=text.y + text.h).contains(&baseline) {
                    text.y = top;
                    text.h = height;
                    text.pivot[1] = height / 2.0;
                }
                text.anchor = TextAnchor::Baseline;
                text.anchor_y = baseline;
                text.size = size;
            }
        }
    }

    /// In one table every peso amount sits on the same side of its box: where
    /// a figure of its row or of its column prints on the right, the amount
    /// follows, and the amounts of its own row and column follow it in turn.
    fn align_row_amounts(&mut self) {
        let amounts = std::mem::take(&mut self.row_amounts);
        let mut on_left: Vec<&String> = amounts
            .iter()
            .filter(|(_, amount)| !amount.right)
            .map(|(cell_id, _)| cell_id)
            .collect();
        loop {
            let mut right_rows = BTreeSet::new();
            let mut right_columns = BTreeSet::new();
            let mut centavo_columns = BTreeSet::new();
            // Columns where a peso amount prints on the right: one with
            // centavos, or any figure of a whole-peso form.
            let mut amount_columns = BTreeSet::new();
            for work in self.cells.values() {
                if let [run] = work.runs.as_slice()
                    && run.text.align == TextAlign::Right
                    && let Some((row, _)) = amount_row(work)
                {
                    right_rows.insert(row);
                    if is_formatted_money_amount(&run.text.text)
                        || is_whole_peso_writer_key(&work.cell.writer_key)
                    {
                        amount_columns.insert(amount_column(work));
                    }
                    right_columns.insert(amount_column(work));
                    if is_formatted_money_amount(&run.text.text) {
                        centavo_columns.insert(amount_column(work));
                    }
                }
            }
            // Columns where a typed quantity prints on the right.
            let quantity_columns: BTreeSet<AmountRow> = amounts
                .iter()
                .filter(|(cell_id, amount)| {
                    amount.quantity && (amount.right || self.right_cells.contains(*cell_id))
                })
                .filter_map(|(cell_id, _)| self.cell(cell_id).map(amount_column))
                .collect();
            let follows = |pass: &Self, cell_id: &str| {
                // A typed number follows a column of peso amounts. One that
                // counts or measures also follows the amounts of its row and
                // the quantities of its column; a year or a sequence number
                // stays where it is.
                pass.cell(cell_id).is_some_and(|work| {
                    let amount = &amounts[cell_id];
                    let columns = if amount.column_only {
                        &amount_columns
                    } else {
                        &right_columns
                    };
                    let in_row = !amount.column_only || amount.quantity;
                    (in_row && amount_row(work).is_some_and(|(row, _)| right_rows.contains(&row)))
                        || (work.plain_amount && columns.contains(&amount_column(work)))
                        || (amount.quantity && quantity_columns.contains(&amount_column(work)))
                })
            };
            let (moving, staying): (Vec<&String>, Vec<&String>) = on_left
                .into_iter()
                .partition(|cell_id| follows(self, cell_id));
            on_left = staying;
            if moving.is_empty() {
                break;
            }
            for cell_id in moving {
                let amount = &amounts[cell_id];
                if amount.column_only
                    && self
                        .cell(cell_id)
                        .is_some_and(|work| centavo_columns.contains(&amount_column(work)))
                {
                    self.centavo_cells.insert(cell_id.clone());
                }
                self.clear_cell_runs(cell_id);
                self.right_cells.insert(cell_id.clone());
                self.fill_plain_cell(
                    &amount.key,
                    cell_id,
                    &amount.print,
                    true,
                    amount.caption.as_deref(),
                );
            }
        }
    }

    fn into_pages(self) -> Result<FilledPages, SheetDataError> {
        #[cfg(test)]
        let (taller, smaller) = (self.taller.clone(), self.smaller.clone());
        Ok(FilledPages {
            sheet: self.finish()?,
            #[cfg(test)]
            taller,
            #[cfg(test)]
            smaller,
        })
    }

    /// The rates of [`PRINTED_RATES`] as the return files them.
    fn print_filed_rates(&self, filled: &mut FilledSheet) {
        for (slug, id, key) in PRINTED_RATES {
            let rate = self.fields.get(*key).map_or("", |rate| rate.trim());
            if *slug != self.data.slug || rate.is_empty() {
                continue;
            }
            let pages = filled.papers.iter_mut().flat_map(|paper| &mut paper.pages);
            for caption in pages.flat_map(|page| &mut page.captions) {
                if own_id(&caption.id) == *id {
                    caption.text = rate.to_owned();
                }
            }
        }
    }

    fn finish(self) -> Result<FilledSheet, SheetDataError> {
        let mut filled = FilledSheet::empty(self.data);
        self.print_filed_rates(&mut filled);
        for (paper_index, paper) in filled.papers.iter_mut().enumerate() {
            for (page_index, page) in paper.pages.iter_mut().enumerate() {
                for cell in &mut page.cells {
                    if let Some(work) = self.cells.get(&cell.cell.id) {
                        cell.runs = work.runs.clone();
                    }
                }
                let boxes: Vec<_> = self
                    .cells
                    .values()
                    .filter(|work| work.paper == paper_index && work.page == page_index)
                    .flat_map(|work| work.rect_box.iter().chain(&work.part_boxes).copied())
                    .collect();
                strip_rect_separators(&mut page.rules, &mut page.captions, &boxes);
                let taken = self.closing_boxes_taken(paper_index, page_index);
                page.captions
                    .retain(|caption| !printed_digits_in(caption, &taken));
            }
        }
        filled.validate()?;
        Ok(filled)
    }

    fn work(&mut self, id: &str) -> Option<&mut CellWork> {
        self.cells.get_mut(id)
    }

    fn clear_cell_runs(&mut self, id: &str) {
        if let Some(work) = self.work(id) {
            work.runs.clear();
            work.converted_amount = false;
            work.rect_value.clear();
            work.rect_box = None;
            work.part_boxes.clear();
            work.plain_amount = false;
        }
        self.taller.remove(id);
        self.smaller.remove(id);
    }

    fn cell(&self, id: &str) -> Option<&CellWork> {
        self.cells.get(id)
    }

    fn word_spacing(&self) -> f64 {
        word_spacing_for_slug(&self.data.slug)
    }
    fn measure(&self, input: &InputData) -> TextMeasure {
        text_measure(self.data, Some(input))
    }

    fn plain_measure(&self, input: Option<&InputData>) -> TextMeasure {
        text_measure(self.data, input)
    }

    fn default_size(&self, input: &InputData) -> f64 {
        default_input_size(self.data, input)
    }

    #[allow(clippy::too_many_arguments)]
    fn add_box_run(
        &mut self,
        cell_id: &str,
        input_id: Option<String>,
        slot_index: Option<u32>,
        text: &str,
        x: f64,
        y: f64,
        w: f64,
        h: f64,
        input: &InputData,
        size: f64,
        align: TextAlign,
        line_height: f64,
        clip: bool,
    ) {
        let word_spacing = self.word_spacing();
        let Some(work) = self.work(cell_id) else {
            return;
        };
        work.runs.push(FilledTextRun {
            backing: None,
            input_id,
            slot_index,
            text: TextData {
                source_index: input.source_index,
                id: String::new(),
                text: text.to_string(),
                x,
                y,
                w,
                h,
                face: "Arimo".to_string(),
                size,
                weight: input.style.weight,
                italic: input.style.italic,
                colour: input.style.colour.clone(),
                align,
                anchor: TextAnchor::Middle,
                anchor_y: y + h / 2.0,
                pivot: [w / 2.0, h / 2.0],
                transform: crate::model::IDENTITY_MATRIX,
                letter_spacing: input.style.letter_spacing,
                word_spacing,
                line_height,
                wrap: input.style.wrap,
                clip,
                font_fallback: false,
            },
        });
    }

    #[allow(clippy::too_many_arguments)]
    fn add_generated_run(
        &mut self,
        cell_id: &str,
        input_id: Option<String>,
        slot_index: Option<u32>,
        text: &str,
        rect: (f64, f64, f64, f64),
        style_from: Option<&InputData>,
        size: f64,
        align: TextAlign,
        line_height: f64,
    ) {
        let fallback;
        let input = match style_from {
            Some(input) => input,
            None => {
                fallback = InputData {
                    source_index: None,
                    id: String::new(),
                    name: String::new(),
                    max_length: None,
                    inset: [0.0; 4],
                    style: crate::model::InputStyle {
                        face: "Arimo".to_string(),
                        size,
                        line_height,
                        letter_spacing: 0.0,
                        weight: 400,
                        italic: false,
                        colour: "#000000".to_string(),
                        align,
                        wrap: false,
                    },
                };
                &fallback
            }
        };
        self.add_box_run(
            cell_id,
            input_id,
            slot_index,
            text,
            rect.0,
            rect.1,
            rect.2,
            rect.3,
            input,
            size,
            align,
            line_height,
            true,
        );
    }

    fn fill_direct_and_text_joins(
        &mut self,
        plan: &BTreeMap<String, CellFill>,
        forced: &BTreeSet<String>,
    ) {
        let fields = self.fields.clone();
        for text in texts_in_boxes(self.data, &fields) {
            let cell_id = &text.cell.id;
            if let Some(part) = text.part {
                self.fill_part_of_comb(cell_id, part, text.value);
                continue;
            }
            if text.joined {
                if plan.contains_key(cell_id) {
                    continue;
                }
                self.clear_cell_runs(cell_id);
            }
            self.fill_text_cell(
                text.key,
                cell_id,
                text.value,
                text.joined,
                text.caption,
                forced,
                None,
            );
        }
        for (cell_id, fill) in plan.clone() {
            self.clear_cell_runs(&cell_id);
            match fill {
                CellFill::Boxes(key, line) => {
                    self.fill_text_cell(&key, &cell_id, &line, true, None, forced, None);
                }
                CellFill::Plain(text, size) => {
                    if let Some((rect, input)) = self.cell_input_geometry(&cell_id) {
                        self.amountless_text_rect(&cell_id, &text, size, rect, input.as_ref());
                    }
                }
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn fill_text_cell(
        &mut self,
        key: &str,
        cell_id: &str,
        value: &str,
        via_cell: bool,
        caption: Option<&str>,
        forced: &BTreeSet<String>,
        override_fill: Option<&CellFill>,
    ) {
        if let Some(CellFill::Plain(text, size)) = override_fill {
            let (text, size) = (text.clone(), *size);
            let Some((rect, input)) = self.cell_input_geometry(cell_id) else {
                return;
            };
            self.amountless_text_rect(cell_id, &text, size, rect, input.as_ref());
            return;
        }
        let (key_owned, value_owned);
        let (key, value) = if let Some(CellFill::Boxes(k, line)) = override_fill {
            key_owned = k.clone();
            value_owned = line.clone();
            (key_owned.as_str(), value_owned.as_str())
        } else {
            (key, value)
        };
        let print_owned =
            (via_cell && !is_email_key(key)).then(|| crate::printable::capitals(value));
        let print = print_owned.as_deref().unwrap_or(value);
        let Some(work) = self.cell(cell_id) else {
            return;
        };
        if !work.cell.comb_slots.is_empty() {
            self.fill_comb_cell(key, cell_id, print, via_cell, caption, forced);
        } else if work.cell.inputs.len() > 1
            && work
                .cell
                .inputs
                .iter()
                .all(|input| input.max_length == Some(1))
        {
            self.fill_split_cell(key, cell_id, print, via_cell, caption);
        } else {
            self.fill_plain_cell(key, cell_id, print, via_cell, caption);
        }
    }

    fn cell_input_geometry(&self, cell_id: &str) -> Option<CellInputGeometry> {
        let work = self.cell(cell_id)?;
        let input = work
            .cell
            .inputs
            .first()
            .or_else(|| {
                work.cell
                    .comb_slots
                    .iter()
                    .find_map(|slot| slot.input.as_ref())
            })
            .cloned();
        Some(((work.cell.x, work.cell.y, work.cell.w, work.cell.h), input))
    }

    /// The HTML writer's generated overflow input is always plain `.fi`: it
    /// does not inherit the `.fh*` size class's letter-spacing. The base
    /// class's size/face still come from the slot input this rectangle replaces.
    fn generated_plain_input(input: Option<&InputData>) -> Option<InputData> {
        input.map(|input| {
            let mut input = input.clone();
            input.style.letter_spacing = 0.0;
            input
        })
    }

    fn amountless_text_rect(
        &mut self,
        cell_id: &str,
        text: &str,
        size: f64,
        rect: (f64, f64, f64, f64),
        input: Option<&InputData>,
    ) {
        let (x, y, w, h) = rect;
        if let Some(work) = self.work(cell_id) {
            work.rect_box = Some(rect);
        }
        let input = Self::generated_plain_input(input);
        self.add_generated_run(
            cell_id,
            None,
            None,
            text,
            (x + 2.0, y + 0.75, (w - 3.0).max(1.0), (h - 1.5).max(1.0)),
            input.as_ref(),
            html_font_size(size),
            TextAlign::Left,
            if text.contains('\n') {
                multiline_input_pitch(size)
            } else {
                0.0
            },
        );
    }

    fn fill_comb_cell(
        &mut self,
        key: &str,
        cell_id: &str,
        print: &str,
        _via_cell: bool,
        caption: Option<&str>,
        forced: &BTreeSet<String>,
    ) {
        let Some(work) = self.cell(cell_id) else {
            return;
        };
        let cell = work.cell.clone();
        let (paper, page) = (work.paper, work.page);
        let mut ordered: Vec<CombSlotData> = cell
            .comb_slots
            .iter()
            .filter(|slot| slot.input.is_some())
            .cloned()
            .collect();
        if ordered.is_empty() {
            return;
        }
        // A number takes the closing boxes too where BIR prints digits in
        // them (1702-Q's rates). A TIN's hold its branch, printed below.
        if !is_identifier_cell(key, caption) {
            let closing = closing_boxes(&cell);
            if self.printed_digits_in_any(paper, page, closing) {
                ordered.extend_from_slice(closing);
            }
        }
        let print_repadded;
        let print = {
            let trimmed = print.trim();
            let amount_like = !trimmed.is_empty()
                && trimmed.chars().any(|ch| ch.is_ascii_digit())
                && trimmed
                    .chars()
                    .all(|ch| ch.is_ascii_digit() || matches!(ch, ',' | '.' | '-' | '(' | ')'));
            // A text with a letter or a blank for every box stands as it is: a
            // payment row's date keeps its boxes where the others are empty.
            if amount_like
                && print.starts_with(' ')
                && trimmed.len() != print.len()
                && print.chars().count() != ordered.len()
                && trimmed.chars().count() <= ordered.len()
            {
                print_repadded = format!("{trimmed:>width$}", width = ordered.len());
                print_repadded.as_str()
            } else {
                print
            }
        };
        if forced.contains(cell_id)
            && !is_identifier_cell(key, caption)
            && (print.is_empty() || is_amount_comb_value(print))
        {
            let formatted = format_comb_amount_for_rect(print, self.data.negative_style);
            self.amount_rect(cell_id, &formatted, ordered.first());
            return;
        }
        if is_attachment_count_key(key)
            && !print.is_empty()
            && print.bytes().all(|b| b.is_ascii_digit())
            && print.len() < ordered.len()
        {
            let padded = format!("{print:0>width$}", width = ordered.len());
            for (slot, ch) in ordered.iter().zip(padded.chars()) {
                self.add_slot_char(cell_id, slot, &ch.to_string());
            }
            return;
        }
        if !key.starts_with("derived:") {
            match self.money_comb_values(&ordered, print) {
                MoneyComb::Boxes(writes) => {
                    for (slot, ch) in writes {
                        self.add_slot_char(cell_id, &slot, &ch);
                    }
                    return;
                }
                MoneyComb::Rect(text) => {
                    self.amount_rect(cell_id, &text, ordered.first());
                    return;
                }
                MoneyComb::NotMoney => {}
            }
        }
        let chars: Vec<char> = print.chars().collect();
        if ordered.len() == 9
            && chars.len() > 9
            && chars.len() <= 14
            && chars.iter().all(char::is_ascii_digit)
            && cell.comb.as_ref().is_some_and(|comb| comb.slots == 14)
        {
            for (offset, slot) in ordered.iter().enumerate() {
                let ch = chars
                    .get(offset)
                    .copied()
                    .map(|c| c.to_string())
                    .unwrap_or_default();
                self.add_slot_char(cell_id, slot, &ch);
            }
            let branch = branch_five(&print[9..]);
            for (slot, ch) in cell
                .comb_slots
                .iter()
                .filter(|slot| (9..14).contains(&slot.index))
                .zip(branch.iter().flat_map(|branch| branch.chars()))
            {
                self.add_slot_char_even_without_input(cell_id, slot, &ch.to_string(), None);
            }
            return;
        }
        let amount_comb = is_amount_comb_value(print)
            && (is_amount_comb_key(key) || is_formatted_money_amount(print));
        let centavos_in_peso_comb = is_amount_comb_key(key) && print.contains('.');
        if amount_comb && (chars.len() > ordered.len() || centavos_in_peso_comb) {
            let formatted = format_comb_amount_for_rect(print, self.data.negative_style);
            self.amount_rect(cell_id, &formatted, ordered.first());
            return;
        }
        if chars.len() > ordered.len() {
            let identifier = is_identifier_cell(key, caption);
            if !identifier && is_rate_with_decimals(print) {
                self.rate_over_boxes(cell_id, &cell, &ordered, print);
                return;
            }
            let generated_input = Self::generated_plain_input(ordered[0].input.as_ref());
            let measure = self.plain_measure(generated_input.as_ref());
            let fitted = if identifier || is_amount_comb_value(print) {
                let size = measure.fit(plain_room(cell.w), print, PLAIN_MAX_PT);
                (print.to_string(), size, false)
            } else {
                self.fit_long_box_text(cell_id, &cell, print, generated_input.as_ref())
            };
            let rect = (cell.x, cell.y, cell.w, cell.h);
            self.amountless_text_rect(cell_id, &fitted.0, fitted.1, rect, generated_input.as_ref());
            if amount_comb && let Some(work) = self.work(cell_id) {
                work.converted_amount = true;
                work.rect_value = print.to_string();
            }
            return;
        }
        let money_join = is_amount_comb_value(print)
            && (key.starts_with("derived:amount_")
                || key.starts_with("derived:tp_p")
                || key.starts_with("derived:sp_p")
                || key.starts_with("derived:p2_")
                || key.starts_with("derived:p3_")
                || key.starts_with("derived:Sched")
                || key.starts_with("derived:amount:")
                || key.starts_with("derived:refund_amount")
                || key.rsplit(':').next().is_some_and(|tail| {
                    tail.to_ascii_lowercase().starts_with("txttax") && is_amount_typed_key(key)
                })
                || is_formatted_money_amount(print));
        let lead = if amount_comb && money_join {
            ordered.len().saturating_sub(chars.len())
        } else {
            0
        };
        for (offset, slot) in ordered.iter().enumerate() {
            let ch = offset
                .checked_sub(lead)
                .and_then(|at| chars.get(at))
                .copied()
                .map(|c| c.to_string())
                .unwrap_or_default();
            self.add_slot_char_even_without_input(cell_id, slot, &ch, None);
        }
    }

    /// A text of its own over the boxes `part` of a comb, beside what the
    /// others hold: as a text longer than a comb over all of it.
    fn fill_part_of_comb(&mut self, cell_id: &str, part: (u32, u32), text: &str) {
        let Some((over, input)) = self
            .cell(cell_id)
            .and_then(|work| boxes_of(&work.cell, part))
            .map(|(over, input)| (over, Self::generated_plain_input(input)))
        else {
            return;
        };
        let others = self.taller.get(cell_id).copied();
        let (text, size, _) = self.fit_long_box_text(cell_id, &over, text, input.as_ref());
        // The row grows as far as the item that needs most.
        if let Some(others) = others {
            let need = self.taller.entry(cell_id.to_string()).or_insert(others);
            need.by = need.by.max(others.by);
            need.block = need.block.max(others.block);
        }
        let rect = (over.x, over.y, over.w, over.h);
        let whole = self.cell(cell_id).and_then(|work| work.rect_box);
        self.amountless_text_rect(cell_id, &text, size, rect, input.as_ref());
        if let Some(work) = self.work(cell_id) {
            work.rect_box = whole;
            work.part_boxes.push(rect);
        }
    }

    /// A rate with decimals over the `boxes` of its whole digits, as those
    /// stand: in their size if they hold it so, the last one in the middle of
    /// the last box.
    fn rate_over_boxes(
        &mut self,
        cell_id: &str,
        cell: &CellData,
        boxes: &[CombSlotData],
        rate: &str,
    ) {
        let (Some(first), Some(last)) = (boxes.first(), boxes.last()) else {
            return;
        };
        let Some(input) = Self::generated_plain_input(first.input.as_ref()) else {
            return;
        };
        let measure = self.measure(&input);
        let size = self.default_size(&input);
        let left = cell.x + TEXT_OFF_INK_PT;
        let right = last.x + f64::midpoint(last.w, measure.width("0", size));
        let size = measure.fit(right - left, rate, size);
        if let Some(work) = self.work(cell_id) {
            work.rect_box = Some((cell.x, cell.y, cell.w, cell.h));
        }
        let height = last.h - input.inset[0] - input.inset[2];
        self.add_generated_run(
            cell_id,
            None,
            None,
            rate,
            (left, last.y + input.inset[0], right - left, height.max(0.1)),
            Some(&input),
            size,
            TextAlign::Right,
            input.style.line_height,
        );
    }

    /// Whether BIR prints digits of its own in one of `boxes`.
    fn printed_digits_in_any(&self, paper: usize, page: usize, boxes: &[CombSlotData]) -> bool {
        let boxes: Vec<_> = boxes.iter().map(box_of).collect();
        !boxes.is_empty()
            && self.data.papers[paper].pages[page]
                .captions
                .iter()
                .any(|caption| printed_digits_in(caption, &boxes))
    }

    fn add_slot_char(&mut self, cell_id: &str, slot: &CombSlotData, text: &str) {
        let Some(input) = slot.input.clone() else {
            return;
        };
        let size = self.default_size(&input);
        self.add_input_run(
            cell_id,
            &input,
            (slot.x, slot.y, slot.w, slot.h),
            text,
            size,
            Some(slot.index),
        );
    }

    fn add_slot_char_even_without_input(
        &mut self,
        cell_id: &str,
        slot: &CombSlotData,
        text: &str,
        fallback_input: Option<&InputData>,
    ) {
        let input = slot.input.clone().or_else(|| {
            self.cell(cell_id).and_then(|work| {
                work.cell
                    .comb_slots
                    .iter()
                    .find_map(|other| other.input.clone())
            })
        });
        let Some(mut input) = input.or_else(|| fallback_input.cloned()) else {
            return;
        };
        if slot.input.is_none() {
            // The writer injects one input carrying only the donor input's
            // class; the donor's inline inset is not copied.
            input.id = format!("{cell_id}-s{}", slot.index);
            input.name = cell_id.to_string();
            input.max_length = Some(1);
            input.inset = [0.0; 4];
        }
        let size = self.default_size(&input);
        self.add_input_run(
            cell_id,
            &input,
            (slot.x, slot.y, slot.w, slot.h),
            text,
            size,
            Some(slot.index),
        );
    }

    fn amount_rect(&mut self, cell_id: &str, text: &str, first_slot: Option<&CombSlotData>) {
        let Some(work) = self.cell(cell_id) else {
            return;
        };
        let cell = work.cell.clone();
        if let Some(work) = self.work(cell_id) {
            work.rect_box = Some((cell.x, cell.y, cell.w, cell.h));
        }
        let input =
            Self::generated_plain_input(first_slot.and_then(|slot| slot.input.clone()).as_ref());
        let measure = self.plain_measure(input.as_ref());
        let size = measure.fit((cell.w - 4.0).max(1.0), text, PLAIN_MAX_PT);
        self.add_generated_run(
            cell_id,
            None,
            None,
            text,
            (
                cell.x + 1.0,
                cell.y + 0.75,
                (cell.w - 3.0).max(1.0),
                (cell.h - 1.5).max(1.0),
            ),
            input.as_ref(),
            html_font_size(size),
            TextAlign::Right,
            0.0,
        );
        if let Some(work) = self.work(cell_id) {
            work.converted_amount = true;
            work.rect_value = text.to_string();
        }
    }

    fn money_comb_values(&self, ordered: &[CombSlotData], value: &str) -> MoneyComb {
        let slots: Vec<u32> = ordered.iter().map(|slot| slot.index).collect();
        let gaps: Vec<usize> = (1..slots.len())
            .filter(|&k| slots[k] != slots[k - 1] + 1)
            .collect();
        let [gap] = gaps.as_slice() else {
            return MoneyComb::NotMoney;
        };
        if slots.len() - gap != 2 || *gap < 1 {
            return MoneyComb::NotMoney;
        }
        let trimmed = value.trim();
        if trimmed.is_empty()
            || !trimmed
                .chars()
                .all(|c| c.is_ascii_digit() || matches!(c, ',' | '.' | '-' | '(' | ')' | ' '))
            || !trimmed.chars().any(|c| c.is_ascii_digit())
        {
            return MoneyComb::NotMoney;
        }
        let Some((negative, peso, cents)) = split_writer_money(trimmed) else {
            return if is_amount_comb_value(trimmed) {
                MoneyComb::Rect(format_comb_amount_for_rect(
                    trimmed,
                    self.data.negative_style,
                ))
            } else {
                MoneyComb::NotMoney
            };
        };
        let zero = peso.chars().chain(cents.chars()).all(|c| c == '0');
        if negative && !zero && self.data.negative_style == NegativeStyle::Parentheses {
            return MoneyComb::Rect(format_rect_amount(
                negative,
                &peso,
                Some(&cents),
                self.data.negative_style,
            ));
        }
        let signed = signed_digits(negative, &peso, &cents, self.data.negative_style);
        let Some(peso_values) = right_aligned_slot_values(*gap, &signed) else {
            return MoneyComb::Rect(format_rect_amount(
                negative,
                &peso,
                Some(&cents),
                self.data.negative_style,
            ));
        };
        let mut out: Vec<(CombSlotData, String)> =
            ordered[..*gap].iter().cloned().zip(peso_values).collect();
        out.extend(
            ordered[*gap..]
                .iter()
                .cloned()
                .zip(cents.chars().map(|c| c.to_string())),
        );
        MoneyComb::Boxes(out)
    }

    fn fill_split_cell(
        &mut self,
        key: &str,
        cell_id: &str,
        print: &str,
        _via_cell: bool,
        caption: Option<&str>,
    ) {
        let Some(work) = self.cell(cell_id) else {
            return;
        };
        let cell = work.cell.clone();
        let boxes = cell.inputs.len();
        if !fits_one_per_box(print, boxes) {
            let identifier = is_identifier_cell(key, caption);
            let input = Self::generated_plain_input(cell.inputs.first());
            let measure = self.plain_measure(input.as_ref());
            let fitted = if identifier || is_amount_comb_value(print) {
                let size = measure.fit(plain_room(cell.w), print, PLAIN_MAX_PT);
                (print.to_string(), size, false)
            } else {
                self.fit_long_box_text(cell_id, &cell, print, input.as_ref())
            };
            self.amountless_text_rect(
                cell_id,
                &fitted.0,
                fitted.1,
                (cell.x, cell.y, cell.w, cell.h),
                input.as_ref(),
            );
            return;
        }
        // The initial whole-value write is re-split by split_single_character_cells,
        // exactly as the HTML fill's second pass does.
        for input in &cell.inputs {
            let size = self.default_size(input);
            self.add_input_run(
                cell_id,
                input,
                (cell.x, cell.y, cell.w, cell.h),
                print,
                size,
                None,
            );
        }
    }

    /// The key of the printed cell that an added row's cell copies.
    fn copied_cell_key(&self, cell_id: &str) -> Option<String> {
        let (source, _) = cell_id.rsplit_once('+')?;
        let key = &self.cell(source)?.cell.writer_key;
        (!key.is_empty()).then(|| key.clone())
    }

    fn fill_plain_cell(
        &mut self,
        key: &str,
        cell_id: &str,
        print: &str,
        via_cell: bool,
        caption: Option<&str>,
    ) {
        let Some(work) = self.cell(cell_id) else {
            return;
        };
        let cell = work.cell.clone();
        let Some(input) = cell.inputs.first().cloned() else {
            return;
        };
        // What the value is (an amount, a count, a rate) follows its column:
        // an added row's is that of the row it was added under, whatever its
        // own key is named.
        let own_key = key;
        let column_key = self.copied_cell_key(cell_id);
        let key = column_key.as_deref().unwrap_or(key);
        let is_rate = via_cell && is_rate_cell(key, caption);
        let identifier = is_identifier_cell(key, caption);
        let amount_key = is_amount_typed_cell(key, caption);
        let quantity_key = is_quantity_typed_key(key);
        let padded_by_writer = writer_statically_right_aligned(key, caption);
        let is_pct_rate = is_rate && is_percentage_rate_cell(key, caption);
        // A market value typed without separators prints like the amounts
        // beside it. So does any such number in a column of amounts (see
        // `align_row_amounts`): with centavos where the column's amounts
        // carry them, in grouped whole pesos on a whole-peso form.
        let typed = print;
        // A typed number stands as the figures the form itself prints in the
        // other boxes of its column stand, before any rule of its row.
        let column_side = (via_cell && !identifier && is_formatted_numeric_quantity(typed))
            .then(|| self.column_figure_side(&cell))
            .flatten();
        if column_side == Some(TextAlign::Right) {
            self.right_cells.insert(cell_id.to_string());
        }
        let stands_with_column = matches!(column_side, Some(TextAlign::Center | TextAlign::Left));
        let typed_figure =
            via_cell && !is_rate && !identifier && !quantity_key && bare_number(typed).is_some();
        let style = self.data.negative_style;
        let typed_amount = if !typed_figure {
            None
        } else if is_typed_market_value_key(key) {
            typed_amount_print(key, typed, style)
        } else if self.centavo_cells.contains(cell_id) {
            typed_centavo_print(typed, style)
        } else if self.right_cells.contains(cell_id) && is_whole_peso_writer_key(key) {
            format_plain_whole_peso_with_commas(typed, style)
        } else {
            None
        };
        let print = typed_amount.as_deref().unwrap_or(typed);
        if !is_rate
            && via_cell
            && is_formatted_money_amount(print)
            && let Some((dot_rel_x, cell_width)) = self.preprinted_decimal_mark(&cell)
        {
            let (negative, raw_peso, raw_cents) = {
                let s = print.trim();
                let (negative, body) = match s.strip_prefix('-') {
                    Some(rest) => (true, rest),
                    None => (false, s),
                };
                let (peso, cents) = body.split_once('.').unwrap_or((body, "00"));
                (negative, peso, cents)
            };
            let (peso_text, cents_text) = if negative {
                match self.data.negative_style {
                    NegativeStyle::Parentheses => (format!("({raw_peso}"), format!("{raw_cents})")),
                    NegativeStyle::Minus => (format!("-{raw_peso}"), raw_cents.to_string()),
                }
            } else {
                (raw_peso.to_string(), raw_cents.to_string())
            };
            let peso_right = (cell_width - dot_rel_x + 1.8).max(10.0);
            let peso_width = (dot_rel_x - 3.0).max(10.0);
            let cents_left = (dot_rel_x + 1.8).min(cell_width - 8.0);
            // From a point after the mark to the side of the box.
            let cents_width = (cell_width - cents_left - 1.0).max(1.0);
            // The box prints its own point.
            let fitting_input = if padded_by_writer {
                without_value_padding(&input, true)
            } else {
                input.clone()
            };
            let peso_fit =
                self.fit_plain_text(peso_width, 12.0, &fitting_input, &peso_text, false, true);
            let size = peso_fit
                .as_ref()
                .map(|fit| fit.font_size_pt)
                .unwrap_or_else(|| self.default_size(&input));
            let size = size.min(
                self.measure(&input)
                    .fit(cents_width, &cents_text, size + 0.01),
            );
            let input_id = input.id.clone();
            self.add_generated_run(
                cell_id,
                Some(format!("{input_id}-peso")),
                Some(0),
                &peso_text,
                (
                    cell.x + 1.0,
                    cell.y + 0.75,
                    (cell_width - peso_right - 2.0).max(1.0),
                    (cell.h - 1.5).max(1.0),
                ),
                Some(&input),
                size,
                TextAlign::Right,
                input.style.line_height,
            );
            self.add_generated_run(
                cell_id,
                Some(format!("{input_id}-cents")),
                Some(1),
                &cents_text,
                (
                    cell.x + cents_left + 1.0,
                    cell.y + 0.75,
                    cents_width,
                    (cell.h - 1.5).max(1.0),
                ),
                Some(&input),
                size,
                TextAlign::Left,
                input.style.line_height,
            );
            return;
        }
        let formatted_rate = is_pct_rate
            .then(|| format_percentage_rate(print, self.has_preprinted_percent_beside(&cell)))
            .flatten();
        let center_short_code = !is_rate
            && via_cell
            && is_short_code_cell(key, caption, formatted_rate.as_deref().unwrap_or(print));
        let formatted_plain_whole_peso = (!is_rate
            && !center_short_code
            && via_cell
            && is_whole_peso_writer_key(key)
            && amount_key
            && (is_formatted_whole_peso_amount(print) || is_formatted_money_amount(print)))
        .then(|| format_plain_whole_peso_with_commas(print, self.data.negative_style))
        .flatten();
        let display = formatted_rate
            .as_deref()
            .or(formatted_plain_whole_peso.as_deref())
            .unwrap_or(print);
        let right_align_numeric = !is_rate
            && !center_short_code
            && !stands_with_column
            && via_cell
            && ((amount_key
                && (is_formatted_money_amount(print) || is_formatted_whole_peso_amount(print)))
                || (quantity_key && is_formatted_numeric_quantity(print)));
        // A peso amount with centavos in a plain cell takes the side of the
        // other amounts in its table row (see `align_row_amounts`).
        let centavo_amount = is_formatted_money_amount(print);
        let row_amount = !is_rate
            && !center_short_code
            && !stands_with_column
            && via_cell
            && (centavo_amount || typed_figure)
            && !identifier;
        let right_align_numeric =
            right_align_numeric || (row_amount && self.right_cells.contains(cell_id));
        if row_amount {
            self.row_amounts.insert(
                cell_id.to_string(),
                RowAmount {
                    key: own_key.to_string(),
                    print: typed.to_string(),
                    caption: caption.map(str::to_string),
                    right: right_align_numeric,
                    column_only: !centavo_amount,
                    quantity: typed_figure && !names_no_quantity(key),
                },
            );
        }
        let figure = right_align_numeric
            || (!is_rate
                && via_cell
                && (is_formatted_money_amount(print) || is_formatted_whole_peso_amount(print)))
            || identifier;
        // The HTML writer measures a right-aligned figure in the input's own
        // box first, then adds its 1/2 pt right value padding to the generated
        // style. Lane-A sheet data encodes that padding in the input inset for
        // drawing; fitting must remove it again or every borderline amount is
        // smaller than the oracle.
        let own_input = if padded_by_writer {
            without_value_padding(&input, self.preprinted_decimal_mark(&cell).is_some())
        } else {
            input.clone()
        };
        let unpadded_input = with_side_space(own_input.clone(), cell.w);
        // An amount fits the box it is drawn in (with its right value padding),
        // so it never runs past its cell's left edge.
        let drawn_amount_input = right_align_numeric.then(|| {
            if padded_by_writer {
                with_value_padding(own_input)
            } else {
                input_following_to_right(self.data, &cell, own_input, display)
            }
        });
        let fit_input = drawn_amount_input.as_ref().unwrap_or(&unpadded_input);
        // A value written on the field's own line stays on that line: two
        // lines would run over the line and out of the cell.
        let allow_wrap = !right_align_numeric && !self.writes_on_a_line(&cell);
        // A TIN that its box cannot hold on one line at a readable size prints
        // on more lines, each ending after a hyphen; one filed without hyphens
        // ends its first line before the branch.
        let bare_tin = identifier
            && (12..=14).contains(&display.len())
            && display.bytes().all(|byte| byte.is_ascii_digit());
        let parted = (bare_tin || identifier && display.contains('-')) && {
            let room = shrunk_room(cell.w - fit_input.inset[1] - fit_input.inset[3]);
            let size = self.default_size(fit_input);
            self.measure(fit_input).fit(room, display, size) < self.one_line_floor()
        };
        let before_branch =
            (bare_tin && parted).then(|| format!("{} {}", &display[..9], &display[9..]));
        let display = before_branch.as_deref().unwrap_or(display);
        let fit = if figure && !parted {
            self.fit_plain_text(cell.w, cell.h, fit_input, display, allow_wrap, true)
        } else {
            let measure = self.measure(fit_input);
            let room = cell.w - fit_input.inset[1] - fit_input.inset[3];
            let size = self.default_size(fit_input);
            (measure.width(display, size) > room + FIT_EPSILON_PT).then(|| {
                // Over a writing line, down to the line itself.
                let height = self
                    .writing_line_of(&cell)
                    .map_or(cell.h - fit_input.inset[0] - fit_input.inset[2], |line| {
                        line - cell.y
                    });
                self.fit_long_text(cell_id, &measure, shrunk_room(room), height, display, size)
            })
        };
        let (text, raw_size, line_height) = match &fit {
            Some(fit) => (
                fit.text.as_str(),
                fit.font_size_pt,
                if fit.two_lines {
                    multiline_input_pitch(fit.font_size_pt)
                } else {
                    input.style.line_height
                },
            ),
            None => (display, self.default_size(&input), input.style.line_height),
        };
        let size = if fit.is_some() {
            html_font_size(raw_size)
        } else {
            raw_size
        };
        // A box that takes one character (the tenths digit after a rate's
        // printed point, a digit of an attachment count) holds it in its
        // middle, as a comb slot does.
        let one_character_box = cell.comb_slots.is_empty()
            && cell.inputs.len() == 1
            && (input.max_length == Some(1) || is_attachment_digit_key(key));
        let align = if ((is_rate || center_short_code || one_character_box) && !display.is_empty())
            || column_side == Some(TextAlign::Center)
        {
            TextAlign::Center
        } else if right_align_numeric {
            TextAlign::Right
        } else if column_side == Some(TextAlign::Left) {
            TextAlign::Left
        } else {
            input.style.align
        };
        let plain_amount = !is_rate
            && !identifier
            && (is_formatted_money_amount(print) || is_formatted_whole_peso_amount(print));
        if let Some(work) = self.work(cell_id) {
            work.plain_amount = plain_amount;
        }
        let padded_draw_input = drawn_amount_input;
        let draw_input = if right_align_numeric {
            padded_draw_input
                .as_ref()
                .expect("right-aligned draw input")
        } else {
            &unpadded_input
        };
        // A one-character box centres its character on the box itself, not
        // on a text area inset unevenly from its sides; a writing line set
        // well inside the box keeps its own text area.
        const ONE_CHARACTER_INSET_PT: f64 = 3.0;
        let even_input;
        let draw_input = if one_character_box
            && draw_input.inset[1] < ONE_CHARACTER_INSET_PT
            && draw_input.inset[3] < ONE_CHARACTER_INSET_PT
        {
            let mut even = draw_input.clone();
            even.inset[1] = 0.0;
            even.inset[3] = 0.0;
            even_input = even;
            &even_input
        } else {
            draw_input
        };
        self.add_input_run_aligned(
            cell_id,
            draw_input,
            (cell.x, cell.y, cell.w, cell.h),
            text,
            size,
            align,
            line_height,
            None,
        );
    }

    #[allow(clippy::too_many_arguments)]
    fn add_input_run_aligned(
        &mut self,
        cell_id: &str,
        input: &InputData,
        rect: (f64, f64, f64, f64),
        text: &str,
        size: f64,
        align: TextAlign,
        line_height: f64,
        slot_index: Option<u32>,
    ) {
        let (x, y, w, h) = rect;
        let ix = x + input.inset[3];
        let iy = y + input.inset[0];
        let iw = (w - input.inset[1] - input.inset[3]).max(0.1);
        let ih = (h - input.inset[0] - input.inset[2]).max(0.1);
        self.add_box_run(
            cell_id,
            Some(input.id.clone()),
            slot_index,
            text,
            ix,
            iy,
            iw,
            ih,
            input,
            size,
            align,
            line_height,
            true,
        );
    }

    fn add_input_run(
        &mut self,
        cell_id: &str,
        input: &InputData,
        rect: (f64, f64, f64, f64),
        text: &str,
        size: f64,
        slot_index: Option<u32>,
    ) {
        self.add_input_run_aligned(
            cell_id,
            input,
            rect,
            text,
            size,
            input.style.align,
            input.style.line_height,
            slot_index,
        );
    }

    fn fit_plain_text(
        &self,
        width: f64,
        height: f64,
        input: &InputData,
        text: &str,
        allow_wrap: bool,
        amount: bool,
    ) -> Option<PlainTextFit> {
        fit_plain_text_for_input(self.data, width, height, input, text, allow_wrap, amount)
    }

    /// The smallest a text prints on one line to keep its row's height: 7 pt
    /// on the paper.
    fn one_line_floor(&self) -> f64 {
        text_floor(self.data)
    }

    /// The heights of the boxes `cell_id` goes on in on the next pages.
    fn continued_heights(&self, cell_id: &str) -> Vec<f64> {
        (1..)
            .map_while(|part| self.cell(&crate::grow::continued_box(cell_id, part)))
            .map(|work| work.cell.h)
            .collect()
    }

    /// Parts each text whose box goes on on the next pages over its boxes,
    /// each filled with the lines it holds.
    fn continue_long_texts(&mut self) {
        let parted: Vec<String> = self
            .cells
            .keys()
            .filter_map(|id| id.strip_suffix("~1").map(str::to_owned))
            .collect();
        for cell_id in parted {
            let Some(run) = self
                .cell(&cell_id)
                .and_then(|work| work.runs.iter().find(|run| run.text.text.contains('\n')))
                .cloned()
            else {
                continue;
            };
            let pitch = run.text.line_height;
            let lines: Vec<&str> = run.text.text.split('\n').collect();
            let mut rest = lines.as_slice();
            for part in 0.. {
                let id = if part == 0 {
                    cell_id.clone()
                } else {
                    crate::grow::continued_box(&cell_id, part)
                };
                let last = part > 0
                    && !self
                        .cells
                        .contains_key(&crate::grow::continued_box(&cell_id, part + 1));
                let Some(work) = self.work(&id) else {
                    break;
                };
                let count = if last {
                    rest.len()
                } else {
                    lines_held(work.cell.h, pitch).min(rest.len())
                };
                let (own, after) = rest.split_at(count);
                rest = after;
                work.runs.retain(|other| other.text.text != run.text.text);
                if own.is_empty() {
                    continue;
                }
                let mut run = run.clone();
                run.text.text = own.join("\n");
                run.text.y = work.cell.y + LINES_CLEAR_PT / 2.0;
                run.text.h = pitch * own.len() as f64;
                run.text.anchor_y = run.text.y + run.text.h / 2.0;
                run.text.pivot[1] = run.text.h / 2.0;
                work.runs.push(run);
            }
        }
    }

    /// A text that does not fit its box at `size` on one line, whole. Outside
    /// a table it stays on one line down to 7 pt; in a table a text a little
    /// too wide does, and one of a single word. A number is never parted: it
    /// takes the size that holds it on one line. Else the text prints at
    /// `size` on the lines it takes, and its box grows by what they need
    /// beyond `height`.
    fn fit_long_text(
        &mut self,
        cell_id: &str,
        measure: &TextMeasure,
        room: f64,
        height: f64,
        text: &str,
        size: f64,
    ) -> PlainTextFit {
        let in_header = self.headers.contains(cell_id) || cell_id.contains('@');
        if in_header {
            self.taller.remove(cell_id);
            let one_line = measure.fit(room, text, size).max(self.one_line_floor());
            let print = if measure.width(text, one_line) <= room + FIT_EPSILON_PT {
                None
            } else {
                truncate_with_ellipsis_mode(measure, room, text, one_line, true)
            };
            return PlainTextFit {
                text: print.unwrap_or_else(|| text.to_string()),
                font_size_pt: one_line,
                two_lines: false,
                truncated: false,
            };
        }
        // A text a little wider than its box, or of one word such as a title
        // number, prints smaller on one line before it is parted.
        const LITTLE_SMALLER: f64 = 0.88;
        let one_line = measure.fit(room, text, size);
        let one_word = !text
            .trim()
            .contains(crate::metrics::is_breakable_whitespace);
        self.smaller.remove(cell_id);
        let readable = one_line >= self.one_line_floor();
        if is_amount_text(text) || readable && (one_word || one_line >= size * LITTLE_SMALLER) {
            self.taller.remove(cell_id);
            if readable && self.stands_in_table(cell_id) {
                self.smaller.insert(cell_id.to_string());
            }
            return PlainTextFit {
                text: text.to_string(),
                font_size_pt: one_line,
                two_lines: false,
                truncated: false,
            };
        }
        // A word wider than the box prints whole where 6 pt or more holds it.
        let normal = size;
        let size = crate::tall_rows::words(text)
            .map(|word| measure.fit(room, word, normal))
            .filter(|size| *size >= word_floor(self.data))
            .fold(normal, f64::min);
        let lines = crate::tall_rows::wrap_lines(measure, room, text, size);
        let pitch = multiline_input_pitch(size);
        let block = pitch * lines.len().saturating_sub(1) as f64;
        let parts = self.continued_heights(cell_id);
        let by = if parts.is_empty() {
            block + LINES_CLEAR_PT - (height - pitch).max(0.0)
        } else {
            let held: usize = parts
                .into_iter()
                .chain([height])
                .map(|height| lines_held(height, pitch))
                .sum();
            pitch * lines.len().saturating_sub(held) as f64
        };
        let grows = lines.len() > 1 && by > FIT_EPSILON_PT;
        if lines.len() == 1 || (grows && !self.stands_in_table(cell_id)) {
            let one_line = measure.fit(room, text, normal);
            if one_line >= self.one_line_floor() {
                self.taller.remove(cell_id);
                return PlainTextFit {
                    text: text.to_string(),
                    font_size_pt: one_line,
                    two_lines: false,
                    truncated: false,
                };
            }
        }
        if grows {
            let need = crate::tall_rows::Taller { by, block };
            self.taller.insert(cell_id.to_string(), need);
        } else {
            self.taller.remove(cell_id);
        }
        PlainTextFit {
            two_lines: lines.len() > 1,
            text: lines.join("\n"),
            font_size_pt: size,
            truncated: false,
        }
    }

    /// A text with more letters than its box has places, as plain text over
    /// the whole box.
    fn fit_long_box_text(
        &mut self,
        cell_id: &str,
        cell: &CellData,
        text: &str,
        input: Option<&InputData>,
    ) -> (String, f64, bool) {
        let measure = self.plain_measure(input);
        let room = long_text_room(cell);
        let height = cell.h - 1.5 - self.closing_line_in(cell);
        let fit = self.fit_long_text(cell_id, &measure, room, height, text, PLAIN_MAX_PT);
        (fit.text, fit.font_size_pt, false)
    }

    /// How much of the box's foot a heavy line takes that closes its row
    /// inside it; nothing for a line on its edge.
    fn closing_line_in(&self, cell: &CellData) -> f64 {
        const ON_THE_EDGE: f64 = 1.0;
        let Some((paper, page)) = self.location(&cell.id) else {
            return 0.0;
        };
        let lines = crate::ops::row_lines(&self.data.papers[paper].pages[page].rules);
        crate::ops::line_under_box(&lines, cell)
            .map(|line| cell.y + cell.h - line)
            .filter(|taken| *taken > ON_THE_EDGE)
            .unwrap_or(0.0)
    }

    /// Whether the cell is one of a table's: a box like it stands right over
    /// or under it, and each of the two has another box beside it.
    fn stands_in_table(&self, cell_id: &str) -> bool {
        let Some((paper, page)) = self.location(cell_id) else {
            return false;
        };
        let page = &self.data.papers[paper].pages[page];
        let Some(cell) = page.cells.iter().find(|cell| cell.id == cell_id) else {
            return false;
        };
        let takes_value = |cell: &CellData| !cell.inputs.is_empty() || !cell.comb_slots.is_empty();
        let beside = |own: &CellData| {
            page.cells.iter().any(|peer| {
                peer.id != own.id
                    && takes_value(peer)
                    && (peer.y - own.y).abs() < 2.0
                    && (peer.y + peer.h - own.y - own.h).abs() < 2.0
            })
        };
        beside(cell)
            && page.cells.iter().any(|peer| {
                peer.id != cell.id
                    && takes_value(peer)
                    && (peer.x - cell.x).abs() < 1.0
                    && (peer.w - cell.w).abs() < 1.0
                    && ((peer.y + peer.h - cell.y).abs() < 4.0
                        || (cell.y + cell.h - peer.y).abs() < 4.0)
                    && beside(peer)
            })
    }

    fn writes_on_a_line(&self, cell: &CellData) -> bool {
        self.writing_line_of(cell).is_some()
    }

    fn writing_line_of(&self, cell: &CellData) -> Option<f64> {
        let (paper, page) = self.location(&cell.id)?;
        self.marks[paper][page].writing_line(cell)
    }

    fn preprinted_decimal_mark(&self, cell: &CellData) -> Option<(f64, f64)> {
        let (paper, page) = self.location(&cell.id)?;
        decimal_mark(&self.marks[paper][page].points, cell)
    }

    fn has_preprinted_percent_beside(&self, cell: &CellData) -> bool {
        let Some((paper, page)) = self.location(&cell.id) else {
            return false;
        };
        self.data.papers[paper].pages[page]
            .captions
            .iter()
            .any(|caption| {
                caption.text.trim() == "%"
                    && (caption.y - cell.y).abs() <= cell.h.max(14.0)
                    && caption.x >= cell.x
                    && caption.x <= cell.x + cell.w + 22.0
            })
    }

    /// The side on which the form itself prints its figures in the column of
    /// `cell`: what it prints (as "4%", "26.43" or "P 6.00") in the boxes of
    /// that column that take no entry. `None` where it prints none there, or
    /// prints them on more than one side.
    fn column_figure_side(&self, cell: &CellData) -> Option<TextAlign> {
        let mut pages = self.own.papers.iter().flat_map(|paper| &paper.pages);
        let (page, cell) = pages.find_map(|page| {
            let own = page.cells.iter().find(|own| own.id == own_id(&cell.id))?;
            Some((page, own))
        })?;
        let boxes: Vec<&CellData> = page
            .cells
            .iter()
            .filter(|peer| peer.writer_key.is_empty() && in_one_column(peer, cell))
            .collect();
        figure_side(&boxes, &page.captions)
    }

    fn location(&self, cell_id: &str) -> Option<(usize, usize)> {
        self.cell(cell_id).map(|work| (work.paper, work.page))
    }

    fn fill_money_joins(&mut self, forced: &BTreeSet<String>) {
        for join in &self.data.writer_cells.money_joins {
            let Some(value) = self.fields.get(&join.writer_key).cloned() else {
                continue;
            };
            if value.trim().is_empty() {
                continue;
            }
            let parsed = split_writer_money(&value);
            let rect_text = match &parsed {
                Some((negative, raw_peso, cents)) => {
                    format_rect_amount(*negative, raw_peso, Some(cents), self.data.negative_style)
                }
                None => format_comb_amount_for_rect(&value, self.data.negative_style),
            };
            let boxes = parsed.as_ref().and_then(|(negative, raw_peso, cents)| {
                let zero = raw_peso.chars().chain(cents.chars()).all(|ch| ch == '0');
                let parenthesized =
                    *negative && !zero && self.data.negative_style == NegativeStyle::Parentheses;
                (!parenthesized).then(|| {
                    (
                        signed_digits(*negative, raw_peso, cents, self.data.negative_style),
                        cents.clone(),
                    )
                })
            });
            for cells in &join.cells {
                let decimal_id = cells
                    .decimal_html_id
                    .as_deref()
                    .unwrap_or(&cells.peso_html_id);
                let Some(peso_work) = self.cell(decimal_id).cloned() else {
                    continue;
                };
                let mut peso_ordered: Vec<CombSlotData> = peso_work
                    .cell
                    .comb_slots
                    .iter()
                    .filter(|slot| slot.input.is_some())
                    .cloned()
                    .collect();
                let mut cent_cell_id = cells.cent_html_id.clone();
                let mut cent_ordered = cent_cell_id.as_deref().and_then(|id| {
                    self.cell(id).map(|work| {
                        work.cell
                            .comb_slots
                            .iter()
                            .filter(|slot| slot.input.is_some())
                            .cloned()
                            .collect::<Vec<_>>()
                    })
                });
                if cent_ordered.is_none() && peso_ordered.len() >= 5 {
                    let cents = peso_ordered.split_off(peso_ordered.len() - 2);
                    let point_is_gap = match (peso_ordered.last(), cents.first()) {
                        (Some(last), Some(first)) => first.index > last.index + 1,
                        _ => false,
                    };
                    if cells.point_slot && !point_is_gap {
                        peso_ordered.pop();
                    }
                    cent_ordered = Some(cents);
                    cent_cell_id = None;
                }
                if let (Some((peso, cents)), Some(cent_ordered)) = (&boxes, &cent_ordered) {
                    let fit = (cent_ordered.len() == 2)
                        .then(|| right_aligned_slot_values(peso_ordered.len(), peso))
                        .flatten()
                        .filter(|_| !forced.contains(decimal_id));
                    if let Some(peso_values) = fit {
                        for (slot, text) in peso_ordered.iter().zip(peso_values) {
                            self.add_slot_char(decimal_id, slot, &text);
                        }
                        let cent_target = cent_cell_id.as_deref().unwrap_or(decimal_id);
                        for (offset, slot) in cent_ordered.iter().enumerate() {
                            let ch = cents
                                .chars()
                                .nth(offset)
                                .map(|ch| ch.to_string())
                                .unwrap_or_default();
                            self.add_slot_char(cent_target, slot, &ch);
                        }
                        continue;
                    }
                }
                // A rectangle spanning separate peso/cent cells is attached to
                // the peso cell; its geometry is the union.
                let union = if let Some(cent_id) = cells.cent_html_id.as_deref() {
                    self.union_cells(decimal_id, cent_id)
                } else {
                    self.cell(decimal_id)
                        .map(|work| (work.cell.x, work.cell.y, work.cell.w, work.cell.h))
                };
                let Some(rect) = union else {
                    continue;
                };
                let input = Self::generated_plain_input(
                    peso_ordered
                        .first()
                        .and_then(|slot| slot.input.clone())
                        .as_ref(),
                );
                let measure = self.plain_measure(input.as_ref());
                let size = measure.fit((rect.2 - 4.0).max(1.0), &rect_text, PLAIN_MAX_PT);
                self.add_generated_run(
                    decimal_id,
                    None,
                    None,
                    &rect_text,
                    (
                        rect.0 + 1.0,
                        rect.1 + 0.75,
                        (rect.2 - 3.0).max(1.0),
                        (rect.3 - 1.5).max(1.0),
                    ),
                    input.as_ref(),
                    size,
                    TextAlign::Right,
                    0.0,
                );
                if let Some(work) = self.work(decimal_id) {
                    work.converted_amount = true;
                    work.rect_value = rect_text.clone();
                    work.rect_box = Some(rect);
                }
            }
        }
    }

    fn union_cells(&self, first: &str, second: &str) -> Option<(f64, f64, f64, f64)> {
        let a = self.cell(first)?.cell.clone();
        let b = self.cell(second)?.cell.clone();
        let x = a.x.min(b.x);
        let y = a.y.min(b.y);
        let r = (a.x + a.w).max(b.x + b.w);
        let bot = (a.y + a.h).max(b.y + b.h);
        Some((x, y, r - x, bot - y))
    }

    fn fill_peso_joins(&mut self, forced: &BTreeSet<String>) {
        for join in &self.data.writer_cells.peso_joins {
            let Some(value) = self.fields.get(&join.writer_key).cloned() else {
                continue;
            };
            if value.trim().is_empty() {
                continue;
            }
            let print = peso_print(&value, self.data.negative_style);
            for html_id in &join.html_ids {
                let Some(work) = self.cell(html_id).cloned() else {
                    continue;
                };
                let ordered: Vec<CombSlotData> = work
                    .cell
                    .comb_slots
                    .iter()
                    .filter(|slot| slot.input.is_some())
                    .cloned()
                    .collect();
                let text = match &print {
                    PesoPrint::Boxes(pesos) => {
                        let fit = right_aligned_slot_values(ordered.len(), pesos)
                            .filter(|_| !forced.contains(html_id));
                        if let Some(values) = fit {
                            for (slot, text) in ordered.iter().zip(values) {
                                self.add_slot_char(html_id, slot, &text);
                            }
                            continue;
                        }
                        format_comb_amount_for_rect(pesos, self.data.negative_style)
                    }
                    PesoPrint::Rect(text) => text.clone(),
                };
                self.amount_rect(html_id, &text, ordered.first());
            }
        }
    }

    fn fill_date_joins(&mut self) {
        for join in &self.data.writer_cells.date_joins {
            let Some(value) = self.fields.get(&join.writer_key).cloned() else {
                continue;
            };
            let Some((month, day, year)) = split_writer_date(&value) else {
                continue;
            };
            let day_cells = match (&join.dd_html_id, day) {
                (Some(html_id), Some(day)) => Some((html_id.as_str(), day)),
                (None, None) => None,
                _ => continue,
            };
            let combs = std::iter::once((join.mm_html_id.as_str(), month))
                .chain(day_cells)
                .chain(std::iter::once((join.yyyy_html_id.as_str(), year)));
            let mut pending = Vec::new();
            let mut fits = true;
            for (at, (html_id, mut digits)) in combs.enumerate() {
                let Some(work) = self.cell(html_id).cloned() else {
                    fits = false;
                    break;
                };
                let ordered: Vec<CombSlotData> = work
                    .cell
                    .comb_slots
                    .iter()
                    .filter(|slot| slot.input.is_some())
                    .cloned()
                    .collect();
                if ordered.len() == 2 && digits.len() == 4 {
                    digits = digits[2..].to_string();
                }
                if ordered.len() != digits.len() {
                    fits = false;
                    break;
                }
                for (offset, (slot, ch)) in ordered.into_iter().zip(digits.chars()).enumerate() {
                    pending.push((
                        html_id.to_string(),
                        slot,
                        ch.to_string(),
                        at == 0 && offset == 0,
                    ));
                }
            }
            if fits {
                for (cell_id, slot, ch, _) in pending {
                    self.add_slot_char(&cell_id, &slot, &ch);
                }
            }
        }
    }

    fn fill_xbox_joins(&mut self) {
        for join in self.data.writer_cells.xbox_joins.clone() {
            let Some(value) = self.fields.get(&join.writer_key) else {
                continue;
            };
            if !writer_is_checked(value) {
                continue;
            }
            for html_id in &join.html_ids {
                let cell_id = if self.cells.contains_key(html_id) {
                    html_id.clone()
                } else if let Some(cell) = self.input_cells.get(html_id) {
                    cell.clone()
                } else {
                    continue;
                };
                let Some(work) = self.cell(&cell_id).cloned() else {
                    continue;
                };
                let input = if self.cells.contains_key(html_id) {
                    if work.cell.inputs.len() == 1 {
                        work.cell.inputs.first()
                    } else {
                        None
                    }
                } else {
                    work.cell.inputs.iter().find(|input| input.id == *html_id)
                };
                let Some(input) = input.cloned() else {
                    continue;
                };
                for (index, sibling) in work.cell.inputs.iter().enumerate() {
                    let sibling = sibling.clone();
                    let text = if sibling.id == input.id {
                        XBOX_CHECKED_GLYPH
                    } else {
                        ""
                    };
                    let size = self.default_size(&sibling);
                    self.add_input_run_aligned(
                        &cell_id,
                        &sibling,
                        (work.cell.x, work.cell.y, work.cell.w, work.cell.h),
                        text,
                        size,
                        TextAlign::Center,
                        sibling.style.line_height,
                        (work.cell.inputs.len() > 1).then_some(index as u32),
                    );
                }
            }
        }
    }

    fn fill_xbox_target(&mut self, html_id: &str) {
        let cell_id = if self.cells.contains_key(html_id) {
            html_id.to_string()
        } else if let Some(cell) = self.input_cells.get(html_id) {
            cell.clone()
        } else {
            return;
        };
        let Some(work) = self.cell(&cell_id).cloned() else {
            return;
        };
        let input = if self.cells.contains_key(html_id) {
            if work.cell.inputs.len() == 1 {
                work.cell.inputs.first()
            } else {
                None
            }
        } else {
            work.cell.inputs.iter().find(|input| input.id == html_id)
        };
        let Some(input) = input.cloned() else {
            return;
        };
        for (index, sibling) in work.cell.inputs.iter().enumerate() {
            let sibling = sibling.clone();
            let text = if sibling.id == input.id {
                XBOX_CHECKED_GLYPH
            } else {
                ""
            };
            let size = self.default_size(&sibling);
            self.add_input_run_aligned(
                &cell_id,
                &sibling,
                (work.cell.x, work.cell.y, work.cell.w, work.cell.h),
                text,
                size,
                TextAlign::Center,
                sibling.style.line_height,
                (work.cell.inputs.len() > 1).then_some(index as u32),
            );
        }
    }

    fn fill_derived_short_dates(&mut self) {
        for join in self.data.writer_cells.derived_joins.clone() {
            if let DerivedJoinOp::Tick { source } = &join.op {
                let checked = self
                    .fields
                    .get(source)
                    .is_some_and(|value| writer_is_checked(value));
                if checked {
                    self.fill_xbox_target(&join.html_id);
                }
                continue;
            }
            let DerivedJoinOp::ShortDate { month, day, year } = &join.op else {
                continue;
            };
            let Some(work) = self.cell(&join.html_id).cloned() else {
                continue;
            };
            let ordered: Vec<CombSlotData> = work
                .cell
                .comb_slots
                .iter()
                .filter(|slot| slot.input.is_some())
                .cloned()
                .collect();
            if ordered.len() != 6 {
                continue;
            }
            for (at, (key, is_year)) in [(month, false), (day, false), (year, true)]
                .into_iter()
                .enumerate()
            {
                let get = self.fields.get(key).map(String::as_str).unwrap_or("");
                let Some(digits) = two_slots(get, is_year) else {
                    continue;
                };
                for (offset, ch) in digits.chars().enumerate() {
                    if let Some(slot) = ordered.get(at * 2 + offset) {
                        self.add_slot_char(&join.html_id, slot, &ch.to_string());
                    }
                }
            }
        }
    }

    fn split_single_character_cells(&mut self) {
        let cells: &[(&str, bool)] = match self.data.slug.as_str() {
            "1600wp-2010" => &[
                ("p1c62", false),
                ("p1c63", false),
                ("p1c64", false),
                ("p1c65", false),
                ("p1c66", false),
                ("p1c67", false),
            ],
            "2550m-2007" => &[("p1c3", true), ("p1c130", false), ("p1c21", false)],
            _ => &[],
        };
        // The copies in the headers of lettered pages print as their box does.
        let own_and_copies: Vec<(String, bool)> = self
            .cells
            .keys()
            .filter_map(|id| {
                let own = id.split('@').next();
                let (_, right) = cells.iter().find(|(cell, _)| own == Some(*cell))?;
                Some((id.clone(), *right))
            })
            .collect();
        for (cell_id, right) in &own_and_copies {
            let Some(work) = self.cell(cell_id).cloned() else {
                continue;
            };
            if work.cell.inputs.len() < 2
                || !work
                    .cell
                    .inputs
                    .iter()
                    .all(|input| input.max_length == Some(1))
            {
                continue;
            }
            let written = work
                .runs
                .first()
                .map(|run| run.text.text.clone())
                .unwrap_or_default();
            if written.is_empty() && self.data.slug != "2550m-2007" {
                continue;
            }
            if !fits_one_per_box(&written, work.cell.inputs.len()) {
                continue;
            }
            let chars: Vec<char> = written.chars().collect();
            let boxes = work.cell.inputs.len();
            let pad = if *right {
                boxes.saturating_sub(chars.len())
            } else {
                0
            };
            if let Some(work) = self.work(cell_id) {
                work.runs.clear();
            }
            for (offset, input) in work.cell.inputs.iter().enumerate() {
                let shown = offset
                    .checked_sub(pad)
                    .and_then(|at| chars.get(at))
                    .map(char::to_string)
                    .unwrap_or_default();
                let input = input.clone();
                let size = self.default_size(&input);
                // Each input is one division of the box, between two of the
                // marks the form draws: its character stands in the middle.
                self.add_input_run_aligned(
                    cell_id,
                    &input,
                    (work.cell.x, work.cell.y, work.cell.w, work.cell.h),
                    &shown,
                    size,
                    TextAlign::Center,
                    input.style.line_height,
                    Some(offset as u32),
                );
            }
        }
    }

    /// Prints the branch in the five boxes beside a TIN whose sheet has only
    /// BIR's printed zeros there: the filed branch, in the type of the TIN's
    /// digits. A TIN box left blank keeps BIR's zeros.
    fn fill_preprinted_branch_combs(&mut self) {
        let mut writes = Vec::new();
        for tin3 in self.cells.values() {
            let Some(branch) = BRANCH_KEYS
                .iter()
                .find(|(tin3_key, _)| *tin3_key == tin3.cell.writer_key)
                .and_then(|(_, key)| branch_five(self.fields.get(*key)?))
                .filter(|_| tin3.runs.iter().any(|run| !run.text.text.trim().is_empty()))
            else {
                continue;
            };
            let boxes = self
                .cells
                .values()
                .filter(|work| {
                    (work.paper, work.page) == (tin3.paper, tin3.page)
                        && (work.cell.y - tin3.cell.y).abs() <= 3.0
                        && work.cell.x > tin3.cell.x
                        && work.cell.comb.as_ref().is_some_and(|comb| comb.slots == 5)
                        && work.cell.comb_slots.iter().all(|slot| slot.input.is_none())
                })
                .min_by(|a, b| a.cell.x.total_cmp(&b.cell.x));
            if let Some(boxes) = boxes {
                writes.push((boxes.cell.clone(), branch, tin3.cell.clone()));
            }
        }
        for (boxes, branch, tin3) in writes {
            let style = tin3
                .comb_slots
                .iter()
                .find_map(|slot| slot.input.as_ref())
                .or(tin3.inputs.first());
            for (slot, ch) in boxes.comb_slots.iter().zip(branch.chars()) {
                self.add_slot_char_even_without_input(&boxes.id, slot, &ch.to_string(), style);
            }
        }
    }

    /// The closing boxes a value prints in, one of them or the whole cell, so
    /// that the digits BIR prints there give way to it: a branch, a rate.
    fn closing_boxes_taken(&self, paper: usize, page: usize) -> Vec<(f64, f64, f64, f64)> {
        self.cells
            .values()
            .filter(|work| (work.paper, work.page) == (paper, page))
            .map(|work| (work, closing_boxes(&work.cell)))
            .filter(|(work, closing)| {
                work.runs.iter().any(|run| {
                    !run.text.text.trim().is_empty()
                        && run
                            .slot_index
                            .is_none_or(|index| closing.iter().any(|slot| slot.index == index))
                })
            })
            .flat_map(|(_, closing)| closing.iter().map(box_of))
            .collect()
    }

    fn blank_empty_forced_cells(&mut self, forced: &BTreeSet<String>) {
        let cent_pairs: BTreeMap<String, String> = self
            .data
            .writer_cells
            .money_joins
            .iter()
            .flat_map(|join| &join.cells)
            .filter_map(|cells| {
                cells
                    .cent_html_id
                    .as_ref()
                    .map(|cent| (cells.peso_html_id.clone(), cent.clone()))
            })
            .collect();
        for cell_id in forced {
            let Some(work) = self.cell(cell_id).cloned() else {
                continue;
            };
            if work
                .runs
                .iter()
                .any(|run| run.input_id.is_none() && run.slot_index.is_none())
            {
                continue;
            }
            let cent_id = cent_pairs.get(cell_id).cloned();
            let written = work.runs.iter().any(|run| !run.text.text.is_empty())
                || cent_id
                    .as_deref()
                    .and_then(|id| self.cell(id))
                    .is_some_and(|work| work.runs.iter().any(|run| !run.text.text.is_empty()));
            if written {
                continue;
            }
            let rect = if let Some(cent_id) = cent_id.as_deref() {
                self.union_cells(cell_id, cent_id)
            } else {
                Some((work.cell.x, work.cell.y, work.cell.w, work.cell.h))
            };
            let Some(rect) = rect else {
                continue;
            };
            let input = Self::generated_plain_input(
                work.cell
                    .comb_slots
                    .iter()
                    .find_map(|slot| slot.input.clone())
                    .as_ref(),
            );
            self.add_generated_run(
                cell_id,
                None,
                None,
                "",
                (
                    rect.0 + 1.0,
                    rect.1 + 0.75,
                    (rect.2 - 3.0).max(1.0),
                    (rect.3 - 1.5).max(1.0),
                ),
                input.as_ref(),
                input
                    .as_ref()
                    .map(|input| self.default_size(input))
                    .unwrap_or(9.0),
                TextAlign::Right,
                0.0,
            );
            if let Some(work) = self.work(cell_id) {
                work.converted_amount = true;
                work.rect_box = Some(rect);
            }
        }
    }

    /// `keep_text_off_ink` for every converted cell of the form's pages,
    /// before a column and a row of amounts share one size.
    fn keep_converted_text_off_ink(&mut self) {
        let uprights: Vec<Vec<Vec<&RectRule>>> = self
            .data
            .papers
            .iter()
            .map(|paper| {
                paper
                    .pages
                    .iter()
                    .map(|page| ink_uprights(&page.rules))
                    .collect()
            })
            .collect();
        let slug = self.data.slug.as_str();
        for work in self.cells.values_mut() {
            if work.cell.comb_slots.is_empty() {
                continue;
            }
            let Some(lines) = uprights
                .get(work.paper)
                .and_then(|pages| pages.get(work.page))
            else {
                continue;
            };
            let bounds =
                work.rect_box
                    .unwrap_or((work.cell.x, work.cell.y, work.cell.w, work.cell.h));
            keep_text_off_ink(lines, bounds, &mut work.runs, slug);
        }
    }

    fn unify_group_font_sizes(&mut self) {
        if !self.cells.values().any(|work| work.converted_amount) {
            return;
        }
        for group in amount_columns(self.own, self.data) {
            let mut minimum: Option<f64> = None;
            for cell_id in &group {
                let Some(work) = self.cell(cell_id) else {
                    continue;
                };
                if !work.converted_amount {
                    continue;
                }
                for run in &work.runs {
                    if run.input_id.is_none() && run.slot_index.is_none() {
                        minimum = Some(minimum.map_or(run.text.size, |min| min.min(run.text.size)));
                    }
                }
            }
            let Some(minimum) = minimum else {
                continue;
            };
            for cell_id in &group {
                if let Some(work) = self.work(cell_id)
                    && work.converted_amount
                {
                    for run in &mut work.runs {
                        if run.input_id.is_none() && run.slot_index.is_none() {
                            run.text.size = minimum;
                        }
                    }
                }
            }
        }
    }
}

#[derive(Clone)]
pub(crate) enum CellFill {
    Boxes(String, String),
    Plain(String, f64),
}

impl fmt::Debug for CellFill {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Boxes(_, line) => f
                .debug_tuple("Boxes")
                .field(&"<writer-key>")
                .field(&crate::model::RedactedText(line))
                .finish(),
            Self::Plain(text, size) => f
                .debug_tuple("Plain")
                .field(&crate::model::RedactedText(text))
                .field(size)
                .finish(),
        }
    }
}

pub(crate) enum MoneyComb {
    Boxes(Vec<(CombSlotData, String)>),
    Rect(String),
    NotMoney,
}

pub(crate) enum PesoPrint {
    Boxes(String),
    Rect(String),
}

#[derive(Clone)]
pub(crate) struct PlainTextFit {
    pub(crate) text: String,
    pub(crate) font_size_pt: f64,
    pub(crate) two_lines: bool,
    pub(crate) truncated: bool,
}

impl fmt::Debug for PlainTextFit {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("PlainTextFit")
            .field("text", &crate::model::RedactedText(&self.text))
            .field("font_size_pt", &self.font_size_pt)
            .field("two_lines", &self.two_lines)
            .field("truncated", &self.truncated)
            .finish()
    }
}

pub(crate) fn word_spacing_for_slug(slug: &str) -> f64 {
    match slug {
        "0605-1999" => -0.1071,
        "0619f-2018" => -0.0351,
        "1600-pt-2018" => 0.2778,
        "1600wp-2010" => 0.0546,
        "1604c-2018" => -0.1757,
        "1604e-2018" => 0.1518,
        "1604f-2018" => 0.3238,
        "1700-2018" => -0.0217,
        "1701-2018" => 0.0066,
        "1701a-2018" => -0.0217,
        "1701q-2018" => -0.0287,
        "1702ex-2018" | "1702rt-2018c" => -0.0544,
        "1702mx-2018c" => -0.0095,
        "1702q-2018" => 0.0051,
        "1707-2018" | "1707a-2021" => -0.0259,
        "1800-2018" => 0.0094,
        "2200p-2020" => 0.0235,
        "2307-2018" => 0.0507,
        "2550m-2007" => -0.0025,
        "2550q-2024" => 0.0094,
        "2552-2018" => -0.0257,
        _ => 0.0,
    }
}

pub(crate) fn print_floor_for_sheet(data: &SheetData) -> f64 {
    if !PRINT_FONT_FLOOR_SLUGS.contains(&data.slug.as_str()) {
        return PLAIN_TEXT_MIN_PT;
    }
    const A4_W: f64 = 595.28;
    const A4_H: f64 = 841.89;
    const SAFETY: f64 = 10.0;
    let Some(page) = data.papers.first().and_then(|paper| paper.pages.first()) else {
        return PLAIN_TEXT_MIN_PT;
    };
    let scale = ((A4_W - 2.0 * SAFETY) / page.width)
        .min((A4_H - 2.0 * SAFETY) / page.height)
        .min(1.0);
    if scale >= 1.0 || scale <= 0.0 {
        PLAIN_TEXT_MIN_PT
    } else {
        (((PLAIN_TEXT_MIN_PT / scale) + 0.000001) * 20.0).ceil() / 20.0
    }
}

/// 2550-Q page 2 rules the rows of Schedules 1 and 4 8.00 to 8.11 pt apart:
/// how low the line of such a row is, and the largest type whose brackets and
/// commas keep clear of the lines over and under it.
const LOW_ROW_LINE_PT: f64 = 7.7;
const LOW_ROW_TYPE_PT: f64 = 7.9;

pub(crate) fn default_input_size(data: &SheetData, input: &InputData) -> f64 {
    if data.slug == "2550q-2024" && input.style.line_height < LOW_ROW_LINE_PT {
        input.style.size.max(LOW_ROW_TYPE_PT)
    } else if PRINT_FONT_FLOOR_SLUGS.contains(&data.slug.as_str()) {
        input.style.size.max(print_floor_for_sheet(data))
    } else {
        input.style.size
    }
}

pub(crate) fn fit_plain_text_for_input(
    data: &SheetData,
    width: f64,
    height: f64,
    input: &InputData,
    text: &str,
    allow_wrap: bool,
    amount: bool,
) -> Option<PlainTextFit> {
    let measure = TextMeasure {
        face: Face::Arimo,
        word_spacing_pt: word_spacing_for_slug(&data.slug),
        letter_spacing_pt: input.style.letter_spacing,
    };
    let default_size = default_input_size(data, input);
    let room = width - input.inset[1] - input.inset[3];
    if measure.width(text, default_size) <= room + FIT_EPSILON_PT {
        return None;
    }
    let shrunk = shrunk_room(room);
    if amount {
        return Some(PlainTextFit {
            text: text.to_string(),
            font_size_pt: measure.fit(shrunk, text, default_size),
            two_lines: false,
            truncated: false,
        });
    }
    let min_pt = a4_min_text_pt_for_sheet(data).min(default_size.max(PLAIN_TEXT_MIN_PT));
    let start_size = default_size.max(min_pt);
    let default_inner_height = (height - input.inset[0] - input.inset[2]).max(0.0);
    let needed_two_line = min_pt * PLAIN_TWO_LINE_HEIGHT_FACTOR;
    let inner_height = if default_inner_height >= needed_two_line {
        default_inner_height
    } else if height - 0.80 >= needed_two_line {
        height - 0.80
    } else if height - 0.20 >= needed_two_line {
        height - 0.20
    } else {
        default_inner_height
    };
    if allow_wrap && inner_height >= needed_two_line {
        let top_two_line =
            floor_size((inner_height / PLAIN_TWO_LINE_HEIGHT_FACTOR).min(start_size)).max(min_pt);
        if let Some((l1, l2, sz)) = fit_two_lines(&measure, shrunk, text, top_two_line, min_pt) {
            return Some(PlainTextFit {
                text: format!("{l1}\n{l2}"),
                font_size_pt: sz,
                two_lines: true,
                truncated: false,
            });
        }
        if let Some((l1, l2)) =
            wrap_and_truncate_two_lines_mode(&measure, shrunk, text, min_pt, true)
        {
            return Some(PlainTextFit {
                text: format!("{l1}\n{l2}"),
                font_size_pt: min_pt,
                two_lines: true,
                truncated: true,
            });
        }
    }
    let single_size = measure.fit(shrunk, text, start_size);
    if single_size >= min_pt {
        return Some(PlainTextFit {
            text: text.to_string(),
            font_size_pt: single_size,
            two_lines: false,
            truncated: false,
        });
    }
    if let Some(truncated) = truncate_with_ellipsis_mode(&measure, shrunk, text, min_pt, true) {
        return Some(PlainTextFit {
            text: truncated,
            font_size_pt: min_pt,
            two_lines: false,
            truncated: true,
        });
    }
    Some(PlainTextFit {
        text: "...".to_string(),
        font_size_pt: min_pt,
        two_lines: false,
        truncated: true,
    })
}

fn a4_min_text_pt_for_sheet(data: &SheetData) -> f64 {
    const A4_W: f64 = 595.28;
    const A4_H: f64 = 841.89;
    const SAFETY: f64 = 10.0;
    let Some(page) = data.papers.first().and_then(|paper| paper.pages.first()) else {
        return PLAIN_TEXT_MIN_PT;
    };
    let scale = ((A4_W - 2.0 * SAFETY) / page.width)
        .min((A4_H - 2.0 * SAFETY) / page.height)
        .min(1.0);
    if scale >= 1.0 || scale <= 0.0 {
        PLAIN_TEXT_MIN_PT
    } else {
        (((PLAIN_TEXT_MIN_PT / scale) + 0.000001) * 20.0).ceil() / 20.0
    }
}

fn raw_cell_id_key(key: &str) -> bool {
    key.as_bytes().first() == Some(&b'p') && key[1..].contains('c')
}

// Helpers mechanically ported from the frozen-HTML oracle.

fn group_thousands(digits: &str) -> String {
    let trimmed = digits.trim_start_matches('0');
    let d = if trimmed.is_empty() { "0" } else { trimmed };
    let mut out = String::with_capacity(d.len() + d.len() / 3);
    for (i, ch) in d.chars().enumerate() {
        let rem = d.len() - i;
        if i > 0 && rem.is_multiple_of(3) {
            out.push(',');
        }
        out.push(ch);
    }
    out
}

/// A market value the taxpayer types as plain text beside computed amounts
/// (1606, 1706, 1800, 1801: fair market value per tax declaration, zonal
/// value, value per share).
pub(crate) fn is_typed_market_value_key(key: &str) -> bool {
    let key = key.split("__cont_").next().unwrap_or(key);
    let name = key.rsplit(':').next().unwrap_or(key).to_ascii_lowercase();
    let name = name.trim_end_matches(|c: char| c.is_ascii_digit() || c == '_');
    name.contains("fmv") || name.contains("zonal") || name == "txtftd"
}

/// A number typed without separators: an optional minus, whole digits with
/// no leading zero, and at most two decimals. Returns its sign, whole digits
/// and decimals.
pub(crate) fn bare_number(text: &str) -> Option<(bool, &str, &str)> {
    let text = text.trim();
    let (negative, body) = match text.strip_prefix('-') {
        Some(rest) => (true, rest),
        None => (false, text),
    };
    let (whole, cents) = body.split_once('.').unwrap_or((body, ""));
    let digits = |part: &str| part.bytes().all(|b| b.is_ascii_digit());
    (!whole.is_empty()
        && digits(whole)
        && (whole == "0" || !whole.starts_with('0'))
        && cents.len() <= 2
        && digits(cents)
        && body.contains('.') != cents.is_empty())
    .then_some((negative, whole, cents))
}

/// How a number typed without separators prints as a peso amount of its
/// form: grouped in thousands, in whole pesos on a whole-peso form and with
/// two decimals on every other. `None` leaves the text as typed.
pub(crate) fn typed_amount_print(key: &str, text: &str, style: NegativeStyle) -> Option<String> {
    bare_number(text)?;
    if is_whole_peso_writer_key(key) {
        format_plain_whole_peso_with_commas(text, style)
    } else {
        typed_centavo_print(text, style)
    }
}

/// A number typed without separators as a peso amount with centavos:
/// grouped in thousands, with two decimals.
pub(crate) fn typed_centavo_print(text: &str, style: NegativeStyle) -> Option<String> {
    let (negative, whole, cents) = bare_number(text)?;
    let zero = whole == "0" && cents.bytes().all(|b| b == b'0');
    let (prefix, suffix) = match (negative && !zero, style) {
        (false, _) => ("", ""),
        (true, NegativeStyle::Minus) => ("-", ""),
        (true, NegativeStyle::Parentheses) => ("(", ")"),
    };
    Some(format!(
        "{prefix}{}.{cents:0<2}{suffix}",
        group_thousands(whole)
    ))
}

pub(crate) fn is_formatted_money_amount(value: &str) -> bool {
    let s = value.trim();
    let s = s.strip_prefix('-').unwrap_or(s);
    let Some((whole, cents)) = s.split_once('.') else {
        return false;
    };
    if cents.len() != 2 || !cents.bytes().all(|b| b.is_ascii_digit()) {
        return false;
    }
    !whole.is_empty()
        && whole.bytes().any(|b| b.is_ascii_digit())
        && whole.bytes().all(|b| b.is_ascii_digit() || b == b',')
}

/// Whether `text` is a number as an amount or a quantity is written: digits
/// with commas and a point, after a minus or in brackets. A longer row of
/// digits is a reference.
fn is_amount_text(text: &str) -> bool {
    const DIGITS_MAX: usize = 18;
    let text = text.trim();
    let body = text
        .strip_prefix('(')
        .and_then(|rest| rest.strip_suffix(')'))
        .unwrap_or(text)
        .trim();
    let body = body.strip_prefix('-').unwrap_or(body).trim_start();
    let digits = body.bytes().filter(u8::is_ascii_digit).count();
    (1..=DIGITS_MAX).contains(&digits)
        && body
            .bytes()
            .all(|byte| byte.is_ascii_digit() || matches!(byte, b',' | b'.'))
}

fn conversion_money_amount(value: &str) -> bool {
    let s = value.trim();
    // Bracketed negatives are money too: `(1,234.00)` and `(500)`.
    let s = if let Some(inner) = s.strip_prefix('(').and_then(|v| v.strip_suffix(')')) {
        inner.trim()
    } else {
        s.strip_prefix('-').unwrap_or(s)
    };
    if s.is_empty() || !s.bytes().any(|b| b.is_ascii_digit()) {
        return false;
    }
    if !s
        .bytes()
        .all(|b| b.is_ascii_digit() || matches!(b, b',' | b'.'))
    {
        return false;
    }
    // The centavos are the money signal: exactly two digits after a point
    // is never a reference, whether or not the pesos carry commas. A bare
    // whole-peso string instead prints comma-grouped through
    // `official_amount()`, so past three places without a comma it is a
    // reference or an identifier, never money.
    let digits_or_commas =
        |whole: &str| !whole.is_empty() && whole.bytes().all(|b| b.is_ascii_digit() || b == b',');
    match s.split_once('.') {
        Some((whole, cents)) => {
            digits_or_commas(whole) && cents.len() == 2 && cents.bytes().all(|b| b.is_ascii_digit())
        }
        // Whole-peso sheets (1701, 1701Q, 1702…) print no point at all.
        None => digits_or_commas(s) && (s.len() <= 3 || s.contains(',')),
    }
}

pub(crate) fn is_formatted_whole_peso_amount(value: &str) -> bool {
    let s = value.trim();
    let s = if let Some(inner) = s.strip_prefix('(').and_then(|v| v.strip_suffix(')')) {
        inner.trim()
    } else {
        s.strip_prefix('-').unwrap_or(s)
    };
    !s.is_empty()
        && !s.contains('.')
        && s.bytes().any(|b| b.is_ascii_digit())
        && s.bytes().all(|b| b.is_ascii_digit() || b == b',')
}

pub(crate) fn is_whole_peso_writer_key(key: &str) -> bool {
    let lower = key.to_ascii_lowercase();
    [
        "frm1700:",
        "frm1701:",
        "frm1701a:",
        "frm1701ms:",
        "frm1701q:",
        "frm1702ex:",
        "frm1702mx:",
        "frm1702q:",
        "frm1702rt:",
    ]
    .iter()
    .any(|prefix| lower.starts_with(prefix))
}

pub(crate) fn format_plain_whole_peso_with_commas(
    text: &str,
    style: NegativeStyle,
) -> Option<String> {
    let trimmed = text.trim();
    let (negative, inner) =
        if let Some(inner) = trimmed.strip_prefix('(').and_then(|s| s.strip_suffix(')')) {
            (true, inner.trim())
        } else if let Some(rest) = trimmed.strip_prefix('-') {
            (true, rest.trim())
        } else {
            (false, trimmed)
        };
    let (prefix, suffix) = match (negative, style) {
        (false, _) => ("", ""),
        (true, NegativeStyle::Minus) => ("-", ""),
        (true, NegativeStyle::Parentheses) => ("(", ")"),
    };
    if let Some((whole_part, cents_part)) = inner.split_once('.') {
        if cents_part.len() != 2 || !cents_part.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        let clean_whole: String = whole_part
            .bytes()
            .filter(|b| *b != b',')
            .map(char::from)
            .collect();
        if clean_whole.is_empty() || !clean_whole.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        let grouped = group_thousands(&clean_whole);
        let zero = clean_whole
            .bytes()
            .chain(cents_part.bytes())
            .all(|b| b == b'0');
        let (prefix, suffix) = if zero { ("", "") } else { (prefix, suffix) };
        if cents_part == "00" {
            return Some(format!("{prefix}{grouped}{suffix}"));
        }
        return Some(format!("{prefix}{grouped}.{cents_part}{suffix}"));
    }
    if trimmed.contains(',') {
        return None;
    }
    if inner.len() <= 3 || !inner.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    Some(format!("{prefix}{}{suffix}", group_thousands(inner)))
}

pub(crate) fn is_amount_typed_cell(key: &str, caption: Option<&str>) -> bool {
    if let Some(caption) = caption {
        let pl = caption.to_ascii_lowercase();
        let words: Vec<&str> = pl
            .split(|c: char| !c.is_ascii_alphanumeric())
            .filter(|w| !w.is_empty())
            .collect();
        for excluded_phrase in [
            "%",
            "percent",
            "taxable year",
            "calendar year",
            "fiscal year",
            "year ended",
            "year incurred",
            "year of",
            "description",
            "classification",
            "remarks",
            "taxpayer identification",
            "address",
            "email",
            "phone",
            "contact number",
            "title",
            "quantity",
            "volume",
        ] {
            if pl.contains(excluded_phrase) {
                return false;
            }
        }
        for excluded_word in [
            "rate", "rates", "date", "dates", "tin", "zip", "rdo", "atc", "code", "codes", "seq",
            "sheet", "sheets", "page", "pages", "name", "names", "tel", "area", "share", "shares",
            "qty", "unit", "units", "count", "stock", "stocks",
        ] {
            if words.contains(&excluded_word) {
                return false;
            }
        }
        if pl.ends_with(" year") {
            return false;
        }
        if is_amount_typed_key(key) {
            return true;
        }
        return [
            "sales",
            "receipt",
            "revenue",
            "fees",
            "returns",
            "cost",
            "gross",
            "income",
            "deduct",
            "nolco",
            "credit",
            "payment",
            "tax",
            "mcit",
            "amount",
            "total",
            "balance",
            "payable",
            "overpay",
            "excess",
            "loss",
            "allowance",
            "exemption",
            "dividend",
            "royalt",
            "compensation",
            "expense",
            "asset",
            "liabilit",
            "equity",
            "capital",
            "profit",
            "fmv",
            "zonal",
            "value",
            "surcharge",
            "interest",
            "compromise",
            "penalt",
            "withheld",
            "withholding",
            "remit",
            "refund",
        ]
        .iter()
        .any(|tok| pl.contains(tok));
    }
    is_amount_typed_key(key)
}

fn is_amount_typed_key(key: &str) -> bool {
    let lower = key.to_ascii_lowercase();
    let tail = lower.rsplit(':').next().unwrap_or(&lower);
    // Exclude non-money numeric/code/text keys even if they contain substrings
    // like "tax" (TaxRate, TaxDec, Taxpayer, TaxAgent) or "value".
    // L2: an Official Receipt number (txtReceipt*) and the count of
    // installments (txtTotalN) are identifiers, never money, however numeric
    // the value — but a gross-receipts amount keeps its money typing.
    if tail.starts_with("txtreceipt") || tail.starts_with("txttotaln") {
        return false;
    }
    for excluded in [
        "rate",
        "percent",
        "pct",
        "area",
        "share",
        "qty",
        "quantity",
        "volume",
        "metric",
        "liter",
        "gram",
        "kilo",
        "weight",
        "ratio",
        "unit",
        "count",
        "taxdec",
        "taxdebit",
        "taxpayer",
        "taxagent",
        "taxableyear",
        "txttin",
        "_tin",
        "tin_",
        "tin1",
        "tin2",
        "tin3",
        "tin4",
        "zip",
        "rdo",
        "date",
        "month",
        "year",
        "day",
        "name",
        "title",
        "addr",
        "email",
        "phone",
        "tel",
        "atc",
        "desc",
        "particular",
        "location",
        "class",
        "oct",
        "tct",
        "cct",
        "sheet",
        "page",
        "seq",
        "memo",
        "bank",
        "check",
        "ror",
        "drawee",
        "num",
        "no_",
        "code",
        "kind",
        "type",
        "status",
        "remarks",
    ] {
        if tail.contains(excluded) {
            return false;
        }
    }
    for money_token in [
        "_base",
        "_withheld",
        "amount",
        "amt",
        "fairmarketvalue",
        "fmv",
        "zonal",
        "ftd",
        "total",
        "tax",
        "income",
        "payment",
        "payable",
        "value",
        "gross",
        "net",
        "deduct",
        "credit",
        "surcharge",
        "interest",
        "compromise",
        "penalt",
        "remit",
        "price",
        "cost",
        "sales",
        "receipt",
        "purchase",
        "loss",
        "claim",
        "estate",
        "realprop",
        "fam_",
        "personalprop",
        "business_",
        "transfer",
        "gift",
        "asset",
        "liab",
        "equity",
        "capital",
        "profit",
        "expense",
        "revenue",
        "allowance",
        "exemption",
        "withholding",
        "withheld",
        "base",
        "shed7_",
        "shed8_",
        "due",
        "paid",
        "overpay",
        "refund",
        "balance",
        "dividend",
        "royalt",
        "compensation",
        "benefit",
        "gain",
        "proceed",
        "consideration",
    ] {
        if tail.contains(money_token) {
            return true;
        }
    }
    false
}

pub(crate) fn is_formatted_numeric_quantity(value: &str) -> bool {
    let s = value.trim();
    let s = s.strip_prefix('-').unwrap_or(s);
    if s.is_empty() {
        return false;
    }
    let (whole, frac) = match s.split_once('.') {
        Some((w, f)) => (w, Some(f)),
        None => (s, None),
    };
    if whole.is_empty()
        || !whole.bytes().any(|b| b.is_ascii_digit())
        || !whole.bytes().all(|b| b.is_ascii_digit() || b == b',')
    {
        return false;
    }
    if let Some(f) = frac
        && (f.is_empty() || !f.bytes().all(|b| b.is_ascii_digit()))
    {
        return false;
    }
    true
}

/// A field whose name says its number is no quantity: a rate, an identifier,
/// a date, a sequence or reference number, or text.
pub(crate) fn names_no_quantity(key: &str) -> bool {
    let lower = key.to_ascii_lowercase();
    let tail = lower.rsplit(':').next().unwrap_or(&lower);
    [
        "rate",
        "percent",
        "pct",
        "taxdec",
        "taxpayer",
        "taxagent",
        "taxableyear",
        "txttin",
        "_tin",
        "tin_",
        "tin1",
        "tin2",
        "tin3",
        "tin4",
        "zip",
        "rdo",
        "date",
        "month",
        "year",
        "day",
        "name",
        "title",
        "addr",
        "email",
        "phone",
        "tel",
        "atc",
        "desc",
        "particular",
        "location",
        "class",
        "oct",
        "tct",
        "cct",
        "sheet",
        "page",
        "seq",
        "memo",
        "bank",
        "check",
        "ror",
        "drawee",
        "code",
        "kind",
        "type",
        "status",
        "remarks",
        "cert",
    ]
    .iter()
    .any(|excluded| tail.contains(excluded))
}

pub(crate) fn is_quantity_typed_key(key: &str) -> bool {
    if names_no_quantity(key) {
        return false;
    }
    let lower = key.to_ascii_lowercase();
    let tail = lower.rsplit(':').next().unwrap_or(&lower);
    for qty_token in [
        "area",
        "share",
        "qty",
        "quantity",
        "volume",
        "metric",
        "liter",
        "gram",
        "kilo",
        "weight",
        "installment",
        "txttotaln",
    ] {
        if tail.contains(qty_token) {
            return true;
        }
    }
    false
}

/// How far the middle of a figure the form prints may stand from the middle
/// of its box and still be centred there, in sheet units.
const COLUMN_FIGURE_CENTRE_PT: f64 = 2.5;

/// Two boxes of one table column: one left edge and width (to 0.5 pt).
fn in_one_column(first: &CellData, second: &CellData) -> bool {
    let half_points = |value: f64| (value * 2.0).round() as i64;
    first.id != second.id
        && half_points(first.x) == half_points(second.x)
        && half_points(first.w) == half_points(second.w)
}

/// Where a figure the form prints stands on its sheet: its left edge, its
/// width and its baseline. A figure is a rate or an amount: a number with a
/// peso sign before it, a percent sign after it or decimals ("4%", "26.43",
/// "P 6.00"), printed upright. A bare whole number in a box is an item
/// number or a year, not a figure.
fn printed_figure_extent(caption: &TextData) -> Option<(f64, f64, f64)> {
    let text = caption.text.trim();
    let number = text.strip_prefix('P').map_or(text, str::trim_start);
    let number = number.strip_suffix('%').unwrap_or(number);
    let marked = number.len() != text.len() || number.contains('.');
    let [scale_x, shear_y, shear_x, scale_y, move_x, move_y] = caption.transform;
    if !marked || !is_formatted_numeric_quantity(number) || shear_y != 0.0 || shear_x != 0.0 {
        return None;
    }
    let measure = TextMeasure {
        face: Face::of_name(&caption.face),
        word_spacing_pt: caption.word_spacing,
        letter_spacing_pt: caption.letter_spacing,
    };
    let width = measure.width(text, caption.size);
    let left = match caption.align {
        TextAlign::Left | TextAlign::Justify => caption.x,
        TextAlign::Center => caption.x + (caption.w - width) / 2.0,
        TextAlign::Right => caption.x + caption.w - width,
    };
    let (pivot_x, pivot_y) = (caption.x + caption.pivot[0], caption.y + caption.pivot[1]);
    Some((
        pivot_x + scale_x * (left - pivot_x) + move_x,
        scale_x * width,
        pivot_y + scale_y * (caption.anchor_y - pivot_y) + move_y,
    ))
}

/// The one side on which the figures among `captions` stand in `boxes`, the
/// boxes of one table column: `None` where none stands in them, or they
/// stand on more than one side.
fn figure_side(boxes: &[&CellData], captions: &[TextData]) -> Option<TextAlign> {
    if boxes.is_empty() {
        return None;
    }
    let mut side = None;
    for caption in captions {
        let Some((left, width, baseline)) = printed_figure_extent(caption) else {
            continue;
        };
        let middle = left + width / 2.0;
        let Some(holder) = boxes.iter().find(|holder| {
            (holder.x..=holder.x + holder.w).contains(&middle)
                && (holder.y..=holder.y + holder.h).contains(&baseline)
        }) else {
            continue;
        };
        let offset = middle - (holder.x + holder.w / 2.0);
        let stands = if offset.abs() <= COLUMN_FIGURE_CENTRE_PT {
            TextAlign::Center
        } else if offset < 0.0 {
            TextAlign::Left
        } else {
            TextAlign::Right
        };
        if side.is_some_and(|found| found != stands) {
            return None;
        }
        side = Some(stands);
    }
    side
}

pub(crate) fn is_rate_cell(writer_key: &str, caption: Option<&str>) -> bool {
    if writer_key.starts_with("derived:") {
        return false;
    }
    let Some(caption) = caption else {
        return false;
    };
    let kl = writer_key.to_ascii_lowercase();
    let pl = caption.to_ascii_lowercase();
    if [
        "export", "taxable", "due", "stock", "payment", "excise", "vat", "amount", "income",
    ]
    .iter()
    .any(|bad| kl.contains(bad))
    {
        return false;
    }
    if [
        "amount",
        "income",
        "tax due",
        "payment",
        "export",
        "taxable",
        "stock",
        "(whole)",
        "(tenths)",
        "(decimals)",
    ]
    .iter()
    .any(|bad| pl.contains(bad))
    {
        return false;
    }
    pl.contains("tax rate")
        || pl.contains("schedule 2 rate")
        || pl.contains("schedule 3 rate")
        || pl.ends_with(" rate")
}

pub(crate) fn is_percentage_rate_cell(writer_key: &str, caption: Option<&str>) -> bool {
    if writer_key.starts_with("frm2200") || writer_key.starts_with("frm2000") {
        return false;
    }
    is_rate_cell(writer_key, caption)
}

pub(crate) fn is_identifier_cell(writer_key: &str, caption: Option<&str>) -> bool {
    let key = writer_key.split("__cont_").next().unwrap_or(writer_key);
    let last = key.rsplit(':').next().unwrap_or(key);
    let lower = last.to_ascii_lowercase();
    // A description (`txtATCDesc`, `tp_atc_description`), a TIN-and-name
    // header, or a check box or radio button (`chkTIN`, `rdoPg1I5Atc`,
    // `optATC_1`, `rbATC_1`), which holds a tick, not an identifier.
    let control = ["chk", "rdo", "opt", "rb"].iter().any(|prefix| {
        last.strip_prefix(prefix)
            .and_then(|rest| rest.bytes().next())
            .is_some_and(|b| b.is_ascii_uppercase() || b.is_ascii_digit() || b == b'_')
    });
    if lower.contains("desc") || lower.contains("page_header") || control {
        return false;
    }
    if lower.contains("branch") {
        return true;
    }
    let bytes = last.as_bytes();
    // `TIN` or `ATC` in capitals as a word of its own: after the start, a
    // non-capital, or a one-letter capital prefix (`I18STIN1`, the
    // spouse's TIN), never inside a longer capital run (`ACCOUNTING`); and
    // before the end, a digit, `_`, `of` (`TINofSignatory`), `Code`/`Cd`
    // (`drpATCCode1`, `txtAtcCd1`), or one capital letter that starts no
    // word (`txtTINE1`, `txtTINC1`, `drpPg1I5ATCR1`), never a word of its
    // own (`TINStatus`).
    let capitals = |needle: &str| {
        last.match_indices(needle).any(|(at, _)| {
            let upper = |i: usize| bytes.get(i).is_some_and(u8::is_ascii_uppercase);
            let before = at == 0 || !upper(at - 1) || at == 1 || !upper(at - 2);
            let rest = &last[at + needle.len()..];
            let r = rest.as_bytes();
            let after = rest.is_empty()
                || r[0].is_ascii_digit()
                || r[0] == b'_'
                || (rest.starts_with("of")
                    && r.get(2)
                        .is_none_or(|b| b.is_ascii_uppercase() || b.is_ascii_digit()))
                || rest.starts_with("Code")
                || rest.starts_with("Cd")
                || (r[0].is_ascii_uppercase() && r.get(1).is_none_or(|b| !b.is_ascii_lowercase()));
            before && after
        })
    };
    if capitals("TIN") || capitals("ATC") {
        return true;
    }
    let word_at = |at: usize, len: usize, lowercase: bool| {
        let before_ok = !lowercase || at == 0 || bytes[at - 1] == b'_';
        let after = bytes.get(at + len).copied();
        let after_ok = match after {
            None => true,
            Some(b) if lowercase => b == b'_' || b.is_ascii_uppercase() || b.is_ascii_digit(),
            Some(b) => !b.is_ascii_lowercase(),
        };
        before_ok && after_ok
    };
    for (needle, lowercase) in [("Tin", false), ("Atc", false), ("tin", true), ("atc", true)] {
        let mut from = 0;
        while let Some(rel) = last[from..].find(needle) {
            let at = from + rel;
            if word_at(at, needle.len(), lowercase) {
                return true;
            }
            from = at + 1;
        }
    }
    let Some(caption) = caption else {
        return false;
    };
    let caption = match caption
        .trim()
        .strip_suffix(')')
        .and_then(|c| c.rfind('(').map(|at| &c[..at]))
    {
        Some(head) => head.trim(),
        None => caption.trim(),
    };
    !caption.to_ascii_lowercase().contains("desc")
        && caption
            .rsplit(|c: char| !c.is_ascii_alphanumeric())
            .find(|word| !word.is_empty())
            .is_some_and(|word| word == "TIN" || word == "ATC")
}

pub(crate) fn is_short_code_cell(writer_key: &str, caption: Option<&str>, value: &str) -> bool {
    let trimmed = value.trim();
    if trimmed.is_empty() || trimmed.chars().count() > 12 {
        return false;
    }
    let kl = writer_key.to_ascii_lowercase();
    let tail = kl.rsplit(':').next().unwrap_or(&kl);
    let pl = caption.unwrap_or("").to_ascii_lowercase();
    if tail.contains("desc")
        || tail.contains("name")
        || tail.contains("nature")
        || tail.contains("addr")
        || pl.contains("description")
        || pl.contains("nature")
        || pl.contains("name")
    {
        return false;
    }
    tail.contains("atc")
        || tail.contains("treaty")
        || tail.contains("taxtype")
        || tail.contains("taxcode")
        || pl.ends_with(" atc")
        || pl == "atc"
        || pl.contains("tax type code")
        || pl.contains("treaty code")
}

pub(crate) fn format_percentage_rate(raw: &str, preprinted_percent: bool) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty()
        || !trimmed.chars().all(|c| c.is_ascii_digit() || c == '.')
        || !trimmed.chars().any(|c| c.is_ascii_digit())
        || trimmed.matches('.').count() > 1
    {
        return None;
    }
    let normalized = if let Some((whole, frac)) = trimmed.split_once('.') {
        let frac = frac.trim_end_matches('0');
        let whole = if whole.is_empty() { "0" } else { whole };
        if frac.is_empty() {
            whole.to_string()
        } else {
            format!("{whole}.{frac}")
        }
    } else {
        trimmed.to_string()
    };
    if preprinted_percent {
        Some(normalized)
    } else {
        Some(format!("{normalized} %"))
    }
}

pub(crate) fn is_amount_comb_key(key: &str) -> bool {
    is_amount_typed_key(key)
        || key.starts_with("derived:amount_")
        || key.starts_with("derived:tp_p")
        || key.starts_with("derived:sp_p")
        || key.starts_with("derived:p2_")
        || key.starts_with("derived:p3_")
        || key.starts_with("derived:Sched")
}

/// Whether `text` is a percentage with decimals: `1.5`, `27.5`.
fn is_rate_with_decimals(text: &str) -> bool {
    let text = text.trim();
    text.contains('.')
        && text.chars().all(|c| c.is_ascii_digit() || c == '.')
        && text.parse::<f64>().is_ok_and(|rate| rate <= 100.0)
}

pub(crate) fn is_amount_comb_value(text: &str) -> bool {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return false;
    }
    let body = trimmed
        .strip_prefix('(')
        .and_then(|s| s.strip_suffix(')'))
        .or_else(|| trimmed.strip_prefix('-'))
        .unwrap_or(trimmed);
    let mut digits = 0usize;
    let mut dots = 0usize;
    for ch in body.chars() {
        match ch {
            '0'..='9' => digits += 1,
            ',' => {}
            '.' => dots += 1,
            _ => return false,
        }
    }
    digits > 0 && dots <= 1
}

pub(crate) fn split_writer_money(value: &str) -> Option<(bool, String, String)> {
    let cleaned: String = value
        .chars()
        .filter(|ch| *ch != ',' && !ch.is_whitespace())
        .collect();
    let (negative, cleaned) = if let Some(rest) = cleaned.strip_prefix('-') {
        (true, rest)
    } else if let Some(inner) = cleaned.strip_prefix('(').and_then(|s| s.strip_suffix(')')) {
        (true, inner)
    } else {
        (false, cleaned.as_str())
    };
    if cleaned.is_empty() {
        return None;
    }
    let (peso, cents) = match cleaned.split_once('.') {
        Some((peso, cents)) => (peso, cents),
        None => (cleaned, "00"),
    };
    if peso.chars().any(|ch| !ch.is_ascii_digit()) {
        return None;
    }
    if cents.is_empty() || cents.len() > 2 || cents.chars().any(|ch| !ch.is_ascii_digit()) {
        return None;
    }
    Some((negative, peso.to_string(), format!("{cents:0<2}")))
}

pub(crate) fn format_rect_amount(
    negative: bool,
    peso_digits: &str,
    cents: Option<&str>,
    style: NegativeStyle,
) -> String {
    let grouped = group_thousands(peso_digits);
    let body = match cents {
        Some(c) => format!("{grouped}.{c}"),
        None => grouped,
    };
    if !negative || (peso_digits.chars().all(|c| c == '0') && cents.unwrap_or("00") == "00") {
        return body;
    }
    negative_sign(style, &body)
}

pub(crate) fn format_comb_amount_for_rect(raw: &str, style: NegativeStyle) -> String {
    let trimmed = raw.trim();
    let (negative, inner) =
        if let Some(s) = trimmed.strip_prefix('(').and_then(|s| s.strip_suffix(')')) {
            (true, s.trim())
        } else if let Some(s) = trimmed.strip_prefix('-') {
            (true, s.trim())
        } else {
            (false, trimmed)
        };
    let clean: String = inner.chars().filter(|&c| c != ',').collect();
    if let Some((p, c)) = clean.split_once('.') {
        if !p.is_empty()
            && p.bytes().all(|b| b.is_ascii_digit())
            && c.bytes().all(|b| b.is_ascii_digit())
        {
            return format_rect_amount(negative, p, Some(c), style);
        }
    } else if !clean.is_empty() && clean.bytes().all(|b| b.is_ascii_digit()) {
        return format_rect_amount(negative, &clean, None, style);
    }
    trimmed.to_string()
}

fn right_aligned_slot_values(slots: usize, digits: &str) -> Option<Vec<String>> {
    if digits.len() > slots {
        return None;
    }
    let pad = slots - digits.len();
    let mut values = vec![String::new(); slots];
    for (offset, ch) in digits.chars().enumerate() {
        values[pad + offset] = ch.to_string();
    }
    Some(values)
}

pub(crate) fn signed_digits(
    negative: bool,
    digits: &str,
    cents: &str,
    style: NegativeStyle,
) -> String {
    let zero = digits.chars().chain(cents.chars()).all(|ch| ch == '0');
    if !negative || zero {
        return digits.to_string();
    }
    negative_sign(style, digits)
}

fn split_writer_date(value: &str) -> Option<(String, Option<String>, String)> {
    let value = value.trim();
    let parts: Vec<&str> = if value.contains('-') {
        let iso: Vec<&str> = value.split('-').collect();
        match iso.as_slice() {
            [year, month, day] if year.len() == 4 => vec![month, day, year],
            _ => return None,
        }
    } else {
        value.split('/').collect()
    };
    if parts
        .iter()
        .any(|part| part.is_empty() || !part.chars().all(|ch| ch.is_ascii_digit()))
    {
        return None;
    }
    let two = |part: &str| (part.len() <= 2).then(|| format!("{part:0>2}"));
    match parts.as_slice() {
        [month, day, year] if year.len() == 4 => {
            Some((two(month)?, Some(two(day)?), year.to_string()))
        }
        [month, year] if year.len() == 4 => Some((two(month)?, None, year.to_string())),
        _ => None,
    }
}

fn writer_is_checked(value: &str) -> bool {
    matches!(value.trim(), "true" | "TRUE" | "1" | "Y" | "y" | "X" | "x")
}

fn fits_one_per_box(value: &str, boxes: usize) -> bool {
    value.chars().count() <= boxes && value.chars().all(|c| c.is_ascii_alphanumeric())
}

/// Each TIN whose branch boxes have no input in the sheet: the key of its
/// last three digits and the key of the branch the return files with it.
pub(crate) const BRANCH_KEYS: [(&str, &str); 14] = [
    ("frm1700:txtPg1I4TIN3", "frm1700:txtPg1I4BranchCode"),
    ("frm1700:txtPg1I18STIN3", "frm1700:txtPg1I18SBranchCode"),
    ("frm1701:txtPg1I4TIN3", "frm1701:txtPg1I4BranchCode"),
    ("frm1701:txtPg2I1TIN3", "frm1701:txtPg2I1BranchCode"),
    ("frm1701A:txtTIN3", "frm1701A:txtBranchCode"),
    ("frm1701A:txtSpouseTIN3", "frm1701A:txtSpouseBranchCode"),
    ("frm1701q:txtTIN3", "frm1701q:txtBranchCode"),
    ("frm1701q:txtSpouseTIN3", "frm1701q:txtSpouseBranchCode"),
    ("frm1702EX:txtPg1Pt1I6TINC3", "frm1702EX:txtPg1Pt1I6TINC4"),
    ("frm1702MX:txtPg1Pt1I6TINC3", "frm1702MX:txtPg1Pt1I6TINC4"),
    ("frm1702q:txtTIN3", "frm1702q:txtBranchCode"),
    ("frm1702RT:txtPg1Pt1I6TIN3", "frm1702RT:txtPg1Pt1I6TIN4"),
    ("frm1707Av2021:txtI5TIN3", "frm1707Av2021:hdnI5TIN4"),
    ("frm2550qv2024:txtTIN3", "frm2550qv2024:branchCode"),
];

/// A branch as its five boxes hold it, zeros in front; `None` without one.
fn branch_five(raw: &str) -> Option<String> {
    let digits: String = raw.chars().filter(char::is_ascii_digit).collect();
    let last = digits.len().saturating_sub(5);
    (!digits.is_empty()).then(|| format!("{:0>5}", &digits[last..]))
}

/// The boxes of a comb after the last one the sheet opens for a value: BIR
/// prints digits of its own in some of them (a TIN's branch, 1702-Q's rates).
fn closing_boxes(cell: &CellData) -> &[CombSlotData] {
    let open = cell
        .comb_slots
        .iter()
        .rposition(|slot| slot.input.is_some());
    &cell.comb_slots[open.map_or(0, |last| last + 1)..]
}

fn box_of(slot: &CombSlotData) -> (f64, f64, f64, f64) {
    (slot.x, slot.y, slot.w, slot.h)
}

/// Whether `caption` is a digit, or a row of them, that starts in `boxes`.
fn printed_digits_in(caption: &TextData, boxes: &[(f64, f64, f64, f64)]) -> bool {
    let text = caption.text.trim();
    let (left, baseline) = (
        caption.x + caption.transform[4],
        caption.anchor_y + caption.transform[5],
    );
    !text.is_empty()
        && text.chars().all(|c| c.is_ascii_digit() || c == ' ')
        && boxes.iter().any(|(x, y, w, h)| {
            (x - 1.0..x + w).contains(&left) && (*y..=y + h).contains(&baseline)
        })
}

pub(crate) fn peso_print(value: &str, style: NegativeStyle) -> PesoPrint {
    match split_writer_money(value) {
        Some((negative, peso, cents)) if cents == "00" => {
            let peso = peso.trim_start_matches('0');
            let digits = if peso.is_empty() { "0" } else { peso };
            PesoPrint::Boxes(signed_digits(negative, digits, "", style))
        }
        Some((negative, peso, cents)) => {
            PesoPrint::Rect(format_rect_amount(negative, &peso, Some(&cents), style))
        }
        None => PesoPrint::Rect(format_comb_amount_for_rect(value, style)),
    }
}

pub(crate) fn is_email_key(name: &str) -> bool {
    name.to_ascii_lowercase().contains("email")
}

pub(crate) fn is_attachment_count_key(key: &str) -> bool {
    let key = key.to_ascii_lowercase();
    matches!(
        key.rsplit(':').next().unwrap_or(&key),
        "txtsheets"
            | "txtnosheets"
            | "txtnoofsheets"
            | "txtpg1i3nosheets"
            | "txtpg1i3noofsheets"
            | "txtpg1i4nosheets"
            | "txtpg1i4noofsheets"
            | "txti3sheets"
            | "txtpg1p2i23numofattachments"
            | "txtpg1pt2pagesfilled"
            | "attachments"
            | "attachments_tens"
            | "attachments_units"
    )
}

/// The box of one digit of an attachment count printed over two boxes.
fn is_attachment_digit_key(key: &str) -> bool {
    matches!(
        key,
        "derived:attachments_tens" | "derived:attachments_units"
    )
}

pub(crate) fn shrunk_room(room: f64) -> f64 {
    (room - 1.0).max(room.min(1.0))
}

/// The size at which `text` stands on one line in a box `width` wide, as far
/// from both its sides as every other text set over letter boxes.
fn fit_line(measure: &TextMeasure, width: f64, text: &str, min_pt: f64) -> f64 {
    measure.fit(plain_room(width), text, PLAIN_MAX_PT.max(min_pt))
}

/// What a box `width` wide leaves a text set over its letter boxes, clear of
/// both its sides (`amountless_text_rect` draws it there).
fn plain_room(width: f64) -> f64 {
    (width - 2.0 * TEXT_OFF_INK_PT).max(1.0)
}

fn fit_two_lines(
    measure: &TextMeasure,
    room: f64,
    text: &str,
    max_size: f64,
    min_size: f64,
) -> Option<(String, String, f64)> {
    // Floor the minimum on the same 0.01 pt grid as fit() so the comparison is like for like for every caller.
    let min_size = floor_size(min_size);
    let mut best: Option<(String, String, f64, usize)> = None;
    let mut consider = |l1: &str, l2: &str| {
        if l1.is_empty() || l2.is_empty() {
            return;
        }
        let s1 = measure.fit(room, l1, max_size);
        let s2 = measure.fit(room, l2, max_size);
        let sz = s1.min(s2);
        if sz < min_size {
            return;
        }
        let l1_chars = l1.chars().count();
        let better = match &best {
            None => true,
            Some((_, _, best_sz, best_l1)) => {
                sz > *best_sz + 1e-6 || ((sz - *best_sz).abs() <= 1e-6 && l1_chars > *best_l1)
            }
        };
        if better {
            best = Some((l1.to_string(), l2.to_string(), sz, l1_chars));
        }
    };

    let mut had_space = false;
    for (idx, ch) in text.char_indices() {
        if is_breakable_whitespace(ch) {
            had_space = true;
            let l1 = trim_wrap_end(&text[..idx]);
            let l2 = trim_wrap_start(&text[idx + ch.len_utf8()..]);
            consider(l1, l2);
        }
    }
    if !had_space {
        for (idx, _) in text.char_indices().skip(1) {
            if text[..idx].ends_with('\u{a0}') || text[idx..].starts_with('\u{a0}') {
                continue;
            }
            consider(&text[..idx], &text[idx..]);
        }
    }
    best.map(|(l1, l2, sz, _)| (l1, l2, sz))
}

fn wrap_and_truncate_two_lines_mode(
    measure: &TextMeasure,
    room: f64,
    text: &str,
    size: f64,
    whole_words: bool,
) -> Option<(String, String)> {
    let mut last_fit_char = 0;
    let mut last_fit_space = None;
    for (idx, ch) in text.char_indices() {
        let end = idx + ch.len_utf8();
        let slice = trim_wrap_end(&text[..end]);
        if !slice.is_empty() && measure.width(slice, size) <= room {
            last_fit_char = end;
            if is_breakable_whitespace(ch) {
                last_fit_space = Some(idx);
            }
        } else if !ch.is_whitespace() {
            break;
        }
    }
    let split_at = match last_fit_space.filter(|&pos| !trim_wrap_end(&text[..pos]).is_empty()) {
        Some(pos) => pos,
        None if whole_words => return None,
        None => last_fit_char,
    };
    if split_at == 0 || split_at >= text.len() {
        return None;
    }
    let l1 = trim_wrap_end(&text[..split_at]).to_string();
    let rest = trim_wrap_start(&text[split_at..]);
    if l1.is_empty() || rest.is_empty() {
        return None;
    }
    let l2 = truncate_with_ellipsis_mode(measure, room, rest, size, whole_words)?;
    Some((l1, l2))
}

pub(crate) fn truncate_with_ellipsis_mode(
    measure: &TextMeasure,
    room: f64,
    text: &str,
    size: f64,
    whole_words: bool,
) -> Option<String> {
    if measure.width("...", size) > room {
        return None;
    }
    let mut best_end = 0;
    for (idx, ch) in text.char_indices() {
        let end = idx + ch.len_utf8();
        let candidate = format!("{}...", trim_wrap_end(&text[..end]));
        if measure.width(&candidate, size) <= room {
            best_end = end;
        } else {
            break;
        }
    }
    let prefix = trim_wrap_end(&text[..best_end]);
    // A Rule 6 band ends on a whole word: a fragment cut mid-word prints as
    // if it were a word of its own. Back off to the last word boundary the
    // fit reached. A single word longer than the room still cuts at the
    // character: there is no whole word to keep.
    if whole_words && best_end < text.len() {
        let at_word_end = text[best_end..].starts_with(is_breakable_whitespace)
            || text[..best_end].ends_with(is_breakable_whitespace);
        if !at_word_end && let Some(space) = prefix.rfind(is_breakable_whitespace) {
            let word_end = trim_wrap_end(&prefix[..space]);
            if !word_end.is_empty() {
                return Some(format!("{word_end}..."));
            }
        }
    }
    Some(format!("{prefix}..."))
}

fn plain_line_size_rank(size: f64) -> i64 {
    // Exactly the writer's hundredth-point rank, including the IEEE-754 edge
    // where some exact hundredths multiply to just below their integer.
    (size * 100.0).floor() as i64
}

#[allow(clippy::needless_range_loop, clippy::too_many_arguments)]
fn plain_lines(
    text: &str,
    widths: &[f64],
    measure: &TextMeasure,
    min_pt: f64,
) -> (Vec<String>, f64) {
    let words: Vec<&str> = text.split_whitespace().collect();
    let word_count = words.len();
    let line_count = widths.len();
    if line_count == 0 {
        return (Vec::new(), PLAIN_MAX_PT);
    }

    // Segment fits are the only expensive input to the search. Computing them
    // once turns the old enumeration of every nondecreasing cut vector into
    // polynomial dynamic programming; a long wrapped value cannot hang fill.
    let segments: Vec<Vec<Vec<String>>> = (0..line_count)
        .map(|_| {
            (0..=word_count)
                .map(|start| {
                    (0..=word_count)
                        .map(|end| {
                            if end < start {
                                String::new()
                            } else {
                                words[start..end].join(" ")
                            }
                        })
                        .collect::<Vec<_>>()
                })
                .collect::<Vec<_>>()
        })
        .collect();
    let fits: Vec<Vec<Vec<f64>>> = (0..line_count)
        .map(|line| {
            (0..=word_count)
                .map(|start| {
                    (0..=word_count)
                        .map(|end| {
                            if end < start {
                                0.0
                            } else {
                                fit_line(measure, widths[line], &segments[line][start][end], min_pt)
                            }
                        })
                        .collect::<Vec<_>>()
                })
                .collect::<Vec<_>>()
        })
        .collect();

    // Maximize the writer's bottleneck rank first, not the exact floating-point
    // size: the oracle ties sizes whose hundredth-point ranks are equal before
    // comparing line-share deviation. Empty lines are legal, as in the oracle,
    // so each line may consume zero or more words.
    let mut bottleneck = vec![None::<i64>; word_count + 1];
    bottleneck[0] = Some(plain_line_size_rank(PLAIN_MAX_PT));
    for line in 0..line_count {
        let mut next = vec![None::<i64>; word_count + 1];
        for start in 0..=word_count {
            let Some(before) = bottleneck[start] else {
                continue;
            };
            for end in start..=word_count {
                let candidate = before.min(plain_line_size_rank(fits[line][start][end]));
                if next[end].is_none_or(|best| candidate > best) {
                    next[end] = Some(candidate);
                }
            }
        }
        bottleneck = next;
    }
    let best_rank = bottleneck[word_count].unwrap_or(0);

    // The tie-break objective is additive. Its cumulative character count is
    // fully determined by the number of words consumed and the number of
    // non-empty lines so far (one separating space exists inside each
    // non-empty line, never between lines), so the DP state stays tiny.
    let total: f64 = widths.iter().sum();
    let length =
        words.iter().map(|w| w.chars().count()).sum::<usize>() + words.len().saturating_sub(1);
    let mut cumulative_shares = Vec::with_capacity(line_count);
    let mut share = 0.0;
    for width in widths {
        share += width / total;
        cumulative_shares.push(share);
    }
    let mut prefix_word_chars = vec![0usize; word_count + 1];
    for (index, word) in words.iter().enumerate() {
        prefix_word_chars[index + 1] = prefix_word_chars[index] + word.chars().count();
    }
    let cumulative_chars = |end: usize, nonempty_lines: usize| {
        prefix_word_chars[end] + end.saturating_sub(nonempty_lines)
    };
    let mut memo: HashMap<(usize, usize, usize), Option<f64>> = HashMap::new();

    fn deviation_cost(
        line: usize,
        start: usize,
        nonempty_lines: usize,
        line_count: usize,
        word_count: usize,
        fits: &[Vec<Vec<f64>>],
        best_rank: i64,
        cumulative_shares: &[f64],
        length: usize,
        cumulative_chars: &dyn Fn(usize, usize) -> usize,
        memo: &mut HashMap<(usize, usize, usize), Option<f64>>,
    ) -> Option<f64> {
        if line == line_count {
            return (start == word_count).then_some(0.0);
        }
        let state = (line, start, nonempty_lines);
        if let Some(cost) = memo.get(&state) {
            return *cost;
        }
        let mut best = None::<f64>;
        for end in start..=word_count {
            if plain_line_size_rank(fits[line][start][end]) < best_rank {
                continue;
            }
            let next_nonempty = nonempty_lines + usize::from(end > start);
            let so_far = cumulative_chars(end, next_nonempty);
            let step = (so_far as f64 - cumulative_shares[line] * length as f64).abs();
            let Some(rest) = deviation_cost(
                line + 1,
                end,
                next_nonempty,
                line_count,
                word_count,
                fits,
                best_rank,
                cumulative_shares,
                length,
                cumulative_chars,
                memo,
            ) else {
                continue;
            };
            let total = step + rest;
            if best.is_none_or(|cost| total < cost) {
                best = Some(total);
            }
        }
        memo.insert(state, best);
        best
    }

    let best_deviation = deviation_cost(
        0,
        0,
        0,
        line_count,
        word_count,
        &fits,
        best_rank,
        &cumulative_shares,
        length,
        &cumulative_chars,
        &mut memo,
    );

    let mut cuts = vec![0usize; line_count + 1];
    cuts[line_count] = word_count;
    if let Some(mut remaining) = best_deviation {
        let mut start = 0usize;
        let mut nonempty_lines = 0usize;
        for line in 0..line_count {
            let mut chosen = None;
            for end in start..=word_count {
                if plain_line_size_rank(fits[line][start][end]) < best_rank {
                    continue;
                }
                let next_nonempty = nonempty_lines + usize::from(end > start);
                let so_far = cumulative_chars(end, next_nonempty);
                let step = (so_far as f64 - cumulative_shares[line] * length as f64).abs();
                let rest = if line + 1 == line_count {
                    (end == word_count).then_some(0.0)
                } else {
                    memo.get(&(line + 1, end, next_nonempty)).copied().flatten()
                };
                let Some(rest) = rest else {
                    continue;
                };
                if (step + rest - remaining).abs() <= 1e-7 {
                    chosen = Some((end, next_nonempty, step));
                    break;
                }
            }
            let Some((end, next_nonempty, step)) = chosen else {
                break;
            };
            cuts[line + 1] = end;
            start = end;
            nonempty_lines = next_nonempty;
            remaining -= step;
        }
    }

    let lines: Vec<String> = (0..line_count)
        .map(|line| words[cuts[line]..cuts[line + 1]].join(" "))
        .collect();
    let size = lines
        .iter()
        .zip(widths)
        .map(|(line, width)| fit_line(measure, *width, line, min_pt))
        .fold(PLAIN_MAX_PT, f64::min);
    (lines, size)
}

/// How far above or below a cell a rule may stand and still be one of its
/// separators: the hairline between two rows.
const SEPARATOR_REACH: f64 = 0.5;

/// How far a converted text keeps from the inner edge of the ink drawn round
/// its box, on either side: the inset every converted amount is fitted with
/// (the room is the cell less 4 pt, the text ends 2 pt inside the cell).
const TEXT_OFF_INK_PT: f64 = 2.0;
/// An ink line counts as drawn round a box when it lies this near the box's
/// side (a heavy frame is drawn centred on the cell edge, 0.72 pt each way).
const FRAME_REACH_PT: f64 = 1.5;

fn is_ink_colour(colour: &str) -> bool {
    let hex = colour.trim_start_matches('#');
    hex.len() == 6
        && u32::from_str_radix(hex, 16)
            .is_ok_and(|rgb| (rgb >> 16) + ((rgb >> 8) & 0xff) + (rgb & 0xff) < 384)
}

fn ink_uprights(rules: &[RuleData]) -> Vec<&RectRule> {
    rules
        .iter()
        .filter_map(|rule| match rule {
            RuleData::Rect(rect) if rect.h > rect.w && is_ink_colour(&rect.fill) => Some(rect),
            _ => None,
        })
        .collect()
}

/// A comb cell printed as one right-aligned line (a converted amount) keeps its text `TEXT_OFF_INK_PT`
/// from the inner edge of the upright ink lines drawn round its box (`bounds`:
/// x, y, w, h), whatever their weight, not from the box edge; a text that no
/// longer fits shrinks to the room left.
fn keep_text_off_ink(
    uprights: &[&RectRule],
    bounds: (f64, f64, f64, f64),
    runs: &mut [FilledTextRun],
    slug: &str,
) {
    let (left, right) = (bounds.0, bounds.0 + bounds.2);
    let middle = (left + right) / 2.0;
    for run in runs.iter_mut().filter(|run| {
        run.input_id.is_none() && run.slot_index.is_none() && run.text.align == TextAlign::Right
    }) {
        let text = &mut run.text;
        let (top, bottom) = (text.y, text.y + text.h);
        let mut inner_left = left;
        let mut inner_right = right;
        for line in uprights {
            if line.y >= bottom || line.y + line.h <= top {
                continue;
            }
            if line.x + line.w > middle
                && line.x < right + FRAME_REACH_PT
                && line.x + line.w > right - FRAME_REACH_PT
            {
                inner_right = inner_right.min(line.x);
            } else if line.x < middle
                && line.x < left + FRAME_REACH_PT
                && line.x + line.w > left - FRAME_REACH_PT
            {
                inner_left = inner_left.max(line.x + line.w);
            }
        }
        let x0 = text.x.max(inner_left + TEXT_OFF_INK_PT);
        let x1 = (text.x + text.w).min(inner_right - TEXT_OFF_INK_PT);
        if x1 <= x0 || (x0 == text.x && x1 == text.x + text.w) {
            continue;
        }
        text.x = x0;
        text.w = x1 - x0;
        let measure = TextMeasure {
            face: Face::Arimo,
            word_spacing_pt: word_spacing_for_slug(slug),
            letter_spacing_pt: text.letter_spacing,
        };
        if measure.width(&text.text, text.size) > text.w + FIT_EPSILON_PT {
            text.size = html_font_size(measure.fit(text.w, &text.text, text.size));
        }
    }
}

/// Interior separators of every cell whose value prints as one plain
/// rectangle (`boxes`: x, y, w, h) leave the page: comb ticks, group marks,
/// grey decimal blocks, preprinted dots and centavo dividers. Outer borders and
/// the lines of neighbouring rows stay; a vertical line that runs on into the
/// next row keeps the part outside the cell. A rule that stands clear of the
/// cell, further above or below it than `SEPARATOR_REACH`, belongs to another
/// row and stays whole.
fn strip_rect_separators(
    rules: &mut Vec<RuleData>,
    captions: &mut Vec<crate::model::TextData>,
    boxes: &[(f64, f64, f64, f64)],
) {
    if boxes.is_empty() {
        return;
    }
    let edges = |&(x, y, w, h): &(f64, f64, f64, f64)| (x, y, x + w, y + h, w);
    let mut kept = Vec::with_capacity(rules.len());
    for rule in rules.drain(..) {
        match rule {
            RuleData::Rect(rect) => {
                let mut segments = vec![(rect.y, rect.y + rect.h)];
                let mut modified = false;
                for (l, t, r, b, w) in boxes.iter().map(edges) {
                    if !(rect.x > l + 1.2 && rect.x + rect.w < r - 1.2 && rect.w < w * 0.5) {
                        continue;
                    }
                    let mut next = Vec::new();
                    for (y0, y1) in segments {
                        if y1 <= t - SEPARATOR_REACH || y0 >= b + SEPARATOR_REACH {
                            next.push((y0, y1));
                            continue;
                        }
                        modified = true;
                        if y0 >= t - 1.5 && y1 <= b + 2.5 {
                            continue;
                        }
                        if y0 < t {
                            next.push((y0, t));
                        }
                        if y1 > b {
                            next.push((b, y1));
                        }
                    }
                    segments = next;
                }
                if !modified {
                    kept.push(RuleData::Rect(rect));
                    continue;
                }
                let hundredths = |v: f64| (v * 100.0).round() / 100.0;
                for (y0, y1) in segments {
                    if y1 - y0 < 0.2 {
                        continue;
                    }
                    let mut piece = rect.clone();
                    piece.y = hundredths(y0);
                    piece.h = hundredths(y1 - y0);
                    kept.push(RuleData::Rect(piece));
                }
            }
            RuleData::Path(path) => {
                let dot_inside = parse_svg_path_bbox(&path.d).is_some_and(|(x0, x1, y0, y1)| {
                    let (cx, cy) = ((x0 + x1) * 0.5, (y0 + y1) * 0.5);
                    x1 - x0 <= 5.0
                        && y1 - y0 <= 5.0
                        && boxes.iter().map(edges).any(|(l, t, r, b, _)| {
                            cx > l + 1.2 && cx < r - 1.2 && cy >= t - 1.0 && cy <= b + 2.0
                        })
                });
                if !dot_inside {
                    kept.push(RuleData::Path(path));
                }
            }
            other => kept.push(other),
        }
    }
    *rules = kept;
    captions.retain(|caption| {
        !(matches!(
            caption.text.trim(),
            "." | "\u{25cf}" | "\u{2022}" | "\u{00b7}"
        ) && boxes.iter().map(edges).any(|(l, t, r, b, _)| {
            caption.x > l + 1.0
                && caption.x < r - 1.0
                && caption.y >= t - 2.0
                && caption.y < b - 1.5
        }))
    });
}

fn parse_svg_path_bbox(d: &str) -> Option<(f64, f64, f64, f64)> {
    let mut nums = Vec::new();
    let mut cur = String::new();
    for ch in d.chars() {
        if ch.is_ascii_digit() || ch == '.' || (ch == '-' && cur.is_empty()) {
            cur.push(ch);
        } else {
            if !cur.is_empty() {
                if let Ok(v) = cur.parse::<f64>() {
                    nums.push(v);
                }
                cur.clear();
            }
            if ch == '-' {
                cur.push(ch);
            }
        }
    }
    if !cur.is_empty()
        && let Ok(v) = cur.parse::<f64>()
    {
        nums.push(v);
    }
    if nums.len() < 4 {
        return None;
    }
    let mut min_x = f64::INFINITY;
    let mut max_x = f64::NEG_INFINITY;
    let mut min_y = f64::INFINITY;
    let mut max_y = f64::NEG_INFINITY;
    for pair in nums.as_chunks::<2>().0 {
        min_x = min_x.min(pair[0]);
        max_x = max_x.max(pair[0]);
        min_y = min_y.min(pair[1]);
        max_y = max_y.max(pair[1]);
    }
    Some((min_x, max_x, min_y, max_y))
}

pub(crate) fn html_font_size(size: f64) -> f64 {
    (size * 100.0).round() / 100.0
}

/// What stays free over and under a text of more than one line.
const LINES_CLEAR_PT: f64 = 1.5;

/// How many lines `pitch` apart a box `height` tall holds.
fn lines_held(height: f64, pitch: f64) -> usize {
    ((height - LINES_CLEAR_PT) / pitch + 1e-6).floor().max(0.0) as usize
}

/// The effective pitch of a browser-rendered multiline form-control value.
/// Print HTML writes `line-height: 1.04`. WebKit's painted pitch matches the
/// resulting fractional CSS-pixel line box floored to a whole CSS pixel: at
/// the oracle sizes this is 12 px for 8.73 pt and 8.67 pt type, but 11 px for
/// 8.55 pt.
/// The fitting budget stays conservative; painting uses the effective pitch.
pub(crate) fn multiline_input_pitch(size: f64) -> f64 {
    const CSS_PX_PT: f64 = 0.75;
    let css_px = (size * 1.04 / CSS_PX_PT + 1e-9).floor();
    css_px.max(1.0) * CSS_PX_PT
}

fn negative_sign(style: NegativeStyle, body: &str) -> String {
    match style {
        NegativeStyle::Minus => format!("-{body}"),
        NegativeStyle::Parentheses => format!("({body})"),
    }
}

impl<'a> FillPass<'a> {
    /// Split repeated multi-cell joins into their lines, as the HTML fill does.
    /// A group is the joined cells of one writer key sharing width and total
    /// comb capacity; single-line joins and single-cell groups are untouched.
    fn line_group_plan(&self) -> BTreeMap<String, CellFill> {
        let mut plan = BTreeMap::new();
        for group in self.line_groups() {
            let values: Vec<String> = group
                .iter()
                .map(|line| {
                    let value = self.fields.get(&line.key).map(String::as_str).unwrap_or("");
                    if is_email_key(&line.key) {
                        value.to_string()
                    } else {
                        crate::printable::capitals(value)
                    }
                })
                .collect();
            let slots: Vec<usize> = group.iter().map(|line| line.slots).collect();
            if values
                .iter()
                .zip(&slots)
                .all(|(value, n)| value.chars().count() <= *n)
            {
                continue;
            }
            let typed = typed_line_by_line(&group);
            let text = join_lines(&values, &slots, typed).trim().to_string();
            // Where a line's own text would stand in another line and leave it
            // empty, each line prints its own text.
            let robbed = |parts: &[String]| {
                let mut parts = parts.iter().zip(&values);
                parts.any(|(part, value)| part.trim().is_empty() && !value.trim().is_empty())
            };
            let boxed = split_lines(&text, &slots);
            let fits = boxed
                .iter()
                .zip(&slots)
                .all(|(line, n)| line.trim_end().chars().count() <= *n);
            if fits {
                if robbed(&boxed) {
                    continue;
                }
                for (line, part) in group.iter().zip(boxed) {
                    plan.insert(
                        line.cell.clone(),
                        CellFill::Boxes(line.key.clone(), part.trim_end().to_string()),
                    );
                }
                continue;
            }
            let widths: Vec<f64> = group.iter().map(|line| line.width).collect();
            let measure = group
                .first()
                .map(|line| line.measure)
                .unwrap_or(TextMeasure {
                    face: Face::Arimo,
                    word_spacing_pt: self.word_spacing(),
                    letter_spacing_pt: 0.0,
                });
            let floor = self.one_line_floor();
            let (parts, size) = plain_lines(&text, &widths, &measure, floor);
            let whole = size + FIT_EPSILON_PT >= floor
                && parts
                    .iter()
                    .zip(&widths)
                    .all(|(part, width)| fit_line(&measure, *width, part, 0.0) >= floor);
            if !whole {
                // The lines fill at the normal size, and the last one grows
                // to hold the rest.
                let mut rest = text;
                let last = group.len() - 1;
                for (index, (line, width)) in group.iter().zip(&widths).enumerate() {
                    if index == last {
                        let fill = CellFill::Boxes(line.key.clone(), std::mem::take(&mut rest));
                        plan.insert(line.cell.clone(), fill);
                        break;
                    }
                    let room = (width - 4.0).max(4.0);
                    let lines = crate::tall_rows::wrap_lines(&measure, room, &rest, PLAIN_MAX_PT);
                    let first = lines.into_iter().next().unwrap_or_default();
                    rest = rest[first.len()..].trim_start().to_string();
                    plan.insert(line.cell.clone(), CellFill::Plain(first, PLAIN_MAX_PT));
                }
                continue;
            }
            if robbed(&parts) {
                continue;
            }
            for (line, part) in group.iter().zip(parts) {
                plan.insert(line.cell.clone(), CellFill::Plain(part, size));
            }
        }
        plan
    }

    fn line_groups(&self) -> Vec<Vec<LineCell>> {
        let mut items: BTreeMap<String, BTreeMap<usize, LineCell>> = BTreeMap::new();
        for join in &self.data.writer_cells.joins {
            let Some(first) = join.html_ids.first() else {
                continue;
            };
            let Some(caption) = join.printed.as_deref() else {
                continue;
            };
            let Some(work) = self.cell(first) else {
                continue;
            };
            let Some(comb) = work.cell.comb.as_ref() else {
                continue;
            };
            let Some(input) = work
                .cell
                .comb_slots
                .iter()
                .find_map(|slot| slot.input.as_ref())
                .or_else(|| work.cell.inputs.first())
            else {
                continue;
            };
            let (stem, line) = caption_line(caption);
            let generated_input = Self::generated_plain_input(Some(input));
            items.entry(stem).or_default().insert(
                line,
                LineCell {
                    cell: first.clone(),
                    key: join.writer_key.clone(),
                    slots: comb.slots as usize,
                    width: work.cell.w,
                    measure: generated_input
                        .as_ref()
                        .map(|input| self.measure(input))
                        .unwrap_or_else(|| self.measure(input)),
                },
            );
        }
        items
            .into_values()
            .filter(|lines| lines.len() >= 2 && lines.keys().copied().eq(0..lines.len()))
            .map(|lines| lines.into_values().collect())
            .collect()
    }
}

#[derive(Clone)]
struct CombGeom {
    id: String,
    paper: usize,
    page: usize,
    x: f64,
    y: f64,
    width: f64,
}

fn section_headings(data: &SheetData) -> Vec<(usize, usize, f64)> {
    let mut out = Vec::new();
    let mut fragments = Vec::new();
    for (paper_index, paper) in data.papers.iter().enumerate() {
        for (page_index, page) in paper.pages.iter().enumerate() {
            for caption in &page.captions {
                let text = caption.text.trim();
                if text.is_empty() {
                    continue;
                }
                if is_section_band_heading(text) {
                    out.push((paper_index, page_index, caption.y));
                }
                fragments.push((
                    paper_index,
                    page_index,
                    caption.y,
                    caption.x,
                    text.to_string(),
                ));
            }
        }
    }
    for (paper, page, y, x, text) in &fragments {
        let lower = text.to_ascii_lowercase();
        let partial = !lower.is_empty()
            && ("part".starts_with(lower.as_str()) || "schedule".starts_with(lower.as_str()))
            && lower.len() < 8;
        if !partial || is_section_band_heading(text) {
            continue;
        }
        let mut best: Option<(&String, f64)> = None;
        for (paper2, page2, y2, x2, text2) in &fragments {
            if (paper2, page2) == (paper, page)
                && (y2 - y).abs() <= 2.0
                && *x2 > *x
                && best.is_none_or(|(_, bx)| *x2 < bx)
            {
                best = Some((text2, *x2));
            }
        }
        if let Some((tail, _)) = best {
            let joined = format!("{text}{tail}");
            if is_section_band_heading(&joined) {
                out.push((*paper, *page, *y));
            }
        }
    }
    out.sort_by(|a, b| a.2.partial_cmp(&b.2).unwrap_or(std::cmp::Ordering::Equal));
    out.dedup();
    out
}

fn is_section_band_heading(text: &str) -> bool {
    let lower = text.trim().to_ascii_lowercase();
    let after = lower
        .strip_prefix("part")
        .or_else(|| lower.strip_prefix("schedule"));
    let Some(after) = after else {
        return false;
    };
    if after
        .chars()
        .next()
        .is_some_and(|c| c.is_ascii_alphabetic())
    {
        return false;
    }
    let rest = after.trim_start_matches(|c: char| c.is_whitespace() || c == '-' || c == '\u{2013}');
    let mut chars = rest.chars().peekable();
    let numeral = match chars.peek() {
        Some(c) if c.is_ascii_digit() => true,
        Some('i' | 'v' | 'x' | 'l' | 'c' | 'd' | 'm') => {
            while matches!(chars.peek(), Some(c) if matches!(c, 'i' | 'v' | 'x' | 'l' | 'c' | 'd' | 'm'))
            {
                chars.next();
            }
            !chars.peek().is_some_and(|c| c.is_ascii_alphabetic())
        }
        _ => false,
    };
    if !numeral {
        return false;
    }
    let tail = &lower[lower.len() - rest.len()..];
    !["item", "part", "schedule"].iter().any(|word| {
        tail.match_indices(word).any(|(at, _)| {
            let before_ok = tail[..at]
                .chars()
                .last()
                .is_none_or(|c| !c.is_ascii_alphabetic());
            let after = &tail[at + word.len()..];
            let after_boundary = after
                .chars()
                .next()
                .is_none_or(|c| !c.is_ascii_alphabetic());
            let trimmed = after.trim_start_matches(|c: char| {
                c.is_whitespace() || matches!(c, '-' | '\u{2013}' | '(' | ')')
            });
            let carries_numeral = trimmed.chars().next().is_some_and(|c| c.is_ascii_digit()) || {
                let run = trimmed.len()
                    - trimmed
                        .trim_start_matches(['i', 'v', 'x', 'l', 'c', 'd', 'm'])
                        .len();
                run > 0
                    && !trimmed[run..]
                        .chars()
                        .next()
                        .is_some_and(|c| c.is_ascii_alphabetic())
            };
            before_ok && after_boundary && carries_numeral
        })
    })
}

fn section_of(headings: &[(usize, usize, f64)], paper: usize, page: usize, y: f64) -> Option<f64> {
    headings
        .iter()
        .filter(|(hp, pp, hy)| *hp == paper && *pp == page && *hy <= y + 1.0)
        .map(|(_, _, hy)| *hy)
        .reduce(f64::max)
}

fn text_lines(data: &SheetData) -> Vec<(usize, usize, f64, f64, bool)> {
    let mut out = Vec::new();
    for (paper_index, paper) in data.papers.iter().enumerate() {
        for (page_index, page) in paper.pages.iter().enumerate() {
            for caption in &page.captions {
                let stripped = caption.text.trim();
                if stripped.is_empty() || !stripped.bytes().any(|b| b.is_ascii_alphabetic()) {
                    continue;
                }
                let bytes = stripped.as_bytes();
                let digits = bytes.iter().take_while(|b| b.is_ascii_digit()).count();
                let sub = digits > 0
                    && bytes.len() > digits + 1
                    && bytes[digits] == b'.'
                    && bytes[digits + 1].is_ascii_uppercase()
                    && (stripped.contains("Taxpayer")
                        || stripped.contains("Spouse")
                        || stripped.contains("Filer"));
                out.push((paper_index, page_index, caption.y, caption.x, sub));
            }
        }
    }
    out
}

fn comb_geometries(data: &SheetData) -> Vec<CombGeom> {
    let mut out = Vec::new();
    for (paper_index, paper) in data.papers.iter().enumerate() {
        for (page_index, page) in paper.pages.iter().enumerate() {
            for cell in &page.cells {
                let Some(comb) = &cell.comb else {
                    continue;
                };
                if comb.capacity < 5 {
                    continue;
                }
                out.push(CombGeom {
                    id: cell.id.clone(),
                    paper: paper_index,
                    page: page_index,
                    x: cell.x,
                    y: cell.y,
                    width: cell.w,
                });
            }
        }
    }
    out
}

/// The table column each plain box of the form's own rows belongs to, by a
/// number: boxes of one place and width across, one under the other, with at
/// most a label row between two of them.
pub(crate) fn plain_value_columns(data: &SheetData) -> BTreeMap<&str, usize> {
    const LABEL_ROW_PT: f64 = 40.0;
    const SAME_COLUMN_PT: f64 = 1.0;
    let mut columns = BTreeMap::new();
    let mut last = 0;
    for page in data.papers.iter().flat_map(|paper| &paper.pages) {
        let mut open: Vec<(&CellData, usize)> = Vec::new();
        let mut cells: Vec<&CellData> = page
            .cells
            .iter()
            .filter(|cell| !cell.inputs.is_empty() && cell.comb_slots.is_empty())
            .filter(|cell| !cell.id.contains(['+', '@']))
            .collect();
        cells.sort_by(|a, b| a.y.total_cmp(&b.y));
        for cell in cells {
            let over = open.iter_mut().find(|(over, _)| {
                (over.x - cell.x).abs() <= SAME_COLUMN_PT
                    && (over.w - cell.w).abs() <= SAME_COLUMN_PT
                    && cell.y - over.y - over.h <= LABEL_ROW_PT
            });
            let column = if let Some((over, column)) = over {
                *over = cell;
                *column
            } else {
                last += 1;
                open.push((cell, last));
                last
            };
            columns.insert(cell.id.as_str(), column);
        }
    }
    columns
}

fn amount_column_groups(data: &SheetData) -> Vec<Vec<String>> {
    let geoms = comb_geometries(data);
    let headings = section_headings(data);
    let lines = text_lines(data);
    let mut columns: Vec<AmountColumn<'_>> = Vec::new();
    'cells: for geom in &geoms {
        let section = section_of(&headings, geom.paper, geom.page, geom.y);
        for ((cpaper, cpage), csection, column) in &mut columns {
            if (*cpaper, *cpage) == (geom.paper, geom.page) && *csection == section {
                let first = column[0];
                if (first.x - geom.x).abs() <= 2.0 {
                    column.push(geom);
                    continue 'cells;
                }
            }
        }
        columns.push(((geom.paper, geom.page), section, vec![geom]));
    }
    let mut groups = Vec::new();
    for ((paper, page), _, mut column) in columns {
        column.sort_by(|a, b| a.y.partial_cmp(&b.y).unwrap_or(std::cmp::Ordering::Equal));
        let col_x = column[0].x;
        let mut current: Vec<String> = Vec::new();
        let mut prev_y: Option<f64> = None;
        for geom in column {
            if let Some(py) = prev_y {
                let comb_right = col_x + geom.width;
                let crossed = lines.iter().any(|(lp, pp, ly, lx0, sub)| {
                    (*lp, *pp) == (paper, page)
                        && *ly > py + 1.0
                        && *ly < geom.y - 1.0
                        && (*sub || (*lx0 >= col_x - 2.0 && *lx0 <= comb_right))
                });
                if crossed && !current.is_empty() {
                    groups.push(std::mem::take(&mut current));
                }
            }
            if !current.contains(&geom.id) {
                current.push(geom.id.clone());
            }
            prev_y = Some(geom.y);
        }
        if !current.is_empty() {
            groups.push(current);
        }
    }
    groups
}

/// Two comb cells whose tops lie this close stand in one row (the committed
/// rows differ by at most a rule's width between their cells).
const SAME_ROW_PT: f64 = 1.0;

/// The cells that print a peso amount: money and peso joins, and the joins
/// whose writer key holds an amount.
fn amount_cell_ids(data: &SheetData) -> BTreeSet<&str> {
    let cells = &data.writer_cells;
    cells
        .money_joins
        .iter()
        .flat_map(|join| &join.cells)
        .flat_map(|cells| {
            std::iter::once(cells.peso_html_id.as_str()).chain(cells.decimal_html_id.as_deref())
        })
        .chain(
            cells
                .peso_joins
                .iter()
                .flat_map(|join| join.html_ids.iter().map(String::as_str)),
        )
        .chain(
            cells
                .joins
                .iter()
                .filter(|join| is_amount_comb_key(&join.writer_key))
                .flat_map(|join| join.html_ids.iter().map(String::as_str)),
        )
        .collect()
}

/// The amount columns of one table print alike across a row as well as down a
/// column: a column group of amounts joins every other one that has a cell in
/// one of its rows. Groups that print no amount stay as they are.
fn amount_tables(data: &SheetData, groups: Vec<Vec<String>>) -> Vec<Vec<String>> {
    let amounts = amount_cell_ids(data);
    let geoms: BTreeMap<String, CombGeom> = comb_geometries(data)
        .into_iter()
        .map(|geom| (geom.id.clone(), geom))
        .collect();
    let rows: Vec<Vec<(usize, usize, f64)>> = groups
        .iter()
        .map(|group| {
            if !group.iter().any(|id| amounts.contains(id.as_str())) {
                return Vec::new();
            }
            group
                .iter()
                .filter_map(|id| geoms.get(id))
                .map(|geom| (geom.paper, geom.page, geom.y))
                .collect()
        })
        .collect();
    let share_a_row = |a: usize, b: usize| {
        rows[a].iter().any(|(paper, page, y)| {
            rows[b]
                .iter()
                .any(|(p, q, z)| (paper, page) == (p, q) && (y - z).abs() <= SAME_ROW_PT)
        })
    };
    let mut table_of: Vec<usize> = (0..groups.len()).collect();
    for a in 0..groups.len() {
        for b in (a + 1)..groups.len() {
            if share_a_row(a, b) {
                let (from, to) = (table_of[b], table_of[a]);
                for table in &mut table_of {
                    if *table == from {
                        *table = to;
                    }
                }
            }
        }
    }
    let mut tables: BTreeMap<usize, Vec<String>> = BTreeMap::new();
    for (group, table) in groups.into_iter().zip(table_of) {
        tables.entry(table).or_default().extend(group);
    }
    tables.into_values().collect()
}

#[derive(Clone)]
struct LineCell {
    cell: String,
    key: String,
    slots: usize,
    width: f64,
    measure: TextMeasure,
}

fn caption_line(caption: &str) -> (String, usize) {
    let lower = caption.trim().to_ascii_lowercase();
    const MARKERS: [(&str, usize); 12] = [
        (" (first line)", 0),
        (" (second line)", 1),
        (" (third line)", 2),
        (", first line", 0),
        (", second line", 1),
        (", third line", 2),
        (" (line 1)", 0),
        (" (line 2)", 1),
        (" (line 3)", 2),
        (", line 1", 0),
        (", line 2", 1),
        (", line 3", 2),
    ];
    for (marker, line) in MARKERS {
        if let Some(stem) = lower.strip_suffix(marker) {
            return (stem.trim().to_string(), line);
        }
    }
    (lower, 0)
}

fn split_lines(text: &str, slots: &[usize]) -> Vec<String> {
    let mut lines = Vec::new();
    let mut rest: Vec<char> = text.trim().chars().collect();
    for (i, &n) in slots.iter().enumerate() {
        if i + 1 == slots.len() || rest.len() <= n {
            lines.push(rest.drain(..).collect());
            continue;
        }
        let space = (1..=n)
            .rev()
            .find(|&p| p < rest.len() && rest[p].is_whitespace() && !rest[p - 1].is_whitespace());
        let cut = match space {
            Some(p) => {
                let mut end = p;
                while end < rest.len() && rest[end].is_whitespace() {
                    end += 1;
                }
                end
            }
            None => n,
        };
        lines.push(rest.drain(..cut).collect());
    }
    lines
}

/// Boxes of one item, a line each, that the filer types one by one, by a part
/// of their keys: 1700's employers.
const TYPED_LINE_BY_LINE: &[&str] = &["PartVIEmployerName"];

/// Whether each line of a group is a text of its own. The lines of every other
/// group are one text, a name or an address, which BIR's page or the app cuts.
fn typed_line_by_line(group: &[LineCell]) -> bool {
    let typed = |line: &LineCell| {
        let mut names = TYPED_LINE_BY_LINE.iter();
        names.any(|name| line.key.contains(name))
    };
    group.iter().all(typed)
}

/// The text of a group's lines. Lines `typed` one by one have a space between
/// them. So have the lines of one text, but for a line over its boxes: the text
/// was cut there at a number of letters, and the next line goes on in the word.
fn join_lines(lines: &[String], slots: &[usize], typed: bool) -> String {
    let mut text = String::new();
    let mut previous: Option<usize> = None;
    for (i, line) in lines.iter().enumerate() {
        if line.is_empty() {
            continue;
        }
        let glued = previous.is_none_or(|j| {
            text.ends_with(char::is_whitespace)
                || line.starts_with(char::is_whitespace)
                || (!typed && lines[j].chars().count() > slots[j])
        });
        if !glued {
            text.push(' ');
        }
        text.push_str(line);
        previous = Some(i);
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn writer_value_padding_follows_the_input_class() {
        let input_in_cell = |data: &SheetData, cell_id: &str| {
            data.papers
                .iter()
                .flat_map(|paper| &paper.pages)
                .flat_map(|page| &page.cells)
                .find(|cell| cell.id == cell_id)
                .and_then(|cell| {
                    cell.inputs
                        .first()
                        .map(|input| (cell.clone(), input.clone()))
                })
                .expect(cell_id)
        };

        let data = crate::embedded_sheet("2200p-2020").expect("2200P sheet");
        let (cell, input) = input_in_cell(&data, "p2c108");
        let key = "frm2200P:txtSched1BasicExciseTaxDue6";
        let caption = Some("Schedule 1 XP010 row, Basic Excise Tax Due column");
        let unpadded =
            input_without_encoded_writer_value_padding(&data, key, caption, &input, &cell)
                .expect("ordinary amount padding");
        assert!((unpadded.inset[1] - 1.44).abs() < 0.001);
        let padded = input_with_writer_value_padding(&data, key, caption, &input, &cell);
        assert!((padded.inset[1] - input.inset[1]).abs() < 0.001);

        let data = crate::embedded_sheet("0605-1999").expect("0605 sheet");
        let (cell, input) = input_in_cell(&data, "p1c56");
        let key = "frm0605:txtTax19";
        let caption = Some("19 Basic Tax / Deposit / Advance Payment");
        let unpadded =
            input_without_encoded_writer_value_padding(&data, key, caption, &input, &cell)
                .expect("preprinted decimal padding");
        assert!((unpadded.inset[1] - 0.75).abs() < 0.001);
        let padded = input_with_writer_value_padding(&data, key, caption, &input, &cell);
        assert!(
            (padded.inset[1] - (input.inset[1] + 1.0)).abs() < 0.001,
            "a dotted amount cell's generic right-aligned value takes the writer's 2 pt padding, not the decimal-split pair's 1 pt"
        );

        let data = crate::embedded_sheet("1801-2018").expect("1801 sheet");
        let (cell, input) = input_in_cell(&data, "p2c140");
        let key = "frm1801v2018:sched1AArea_1";
        let unpadded = input_without_encoded_writer_value_padding(&data, key, None, &input, &cell)
            .expect("quantity padding");
        assert!((unpadded.inset[1] - 0.96).abs() < 0.001);

        let data = crate::embedded_sheet("2200p-2020").expect("2200P sheet");
        let (cell, input) = input_in_cell(&data, "p2c29");
        let key = "frm2200P:txtSched1PlaceOfRemoval1";
        let caption = Some("Schedule 1 XP010 row, Place of Removal column");
        assert!(
            input_without_encoded_writer_value_padding(&data, key, caption, &input, &cell)
                .is_none(),
            "description-class inputs do not carry writer value padding"
        );
    }

    fn plain_lines_exhaustive_reference(
        text: &str,
        widths: &[f64],
        measure: &TextMeasure,
        min_pt: f64,
    ) -> (Vec<String>, f64) {
        fn walk(
            level: usize,
            words: usize,
            cuts: &mut Vec<usize>,
            visit: &mut dyn FnMut(&[usize]),
        ) {
            if level == cuts.len() - 1 {
                visit(cuts);
                return;
            }
            for cut in cuts[level - 1]..=words {
                cuts[level] = cut;
                walk(level + 1, words, cuts, visit);
            }
        }
        let words: Vec<&str> = text.split_whitespace().collect();
        let total: f64 = widths.iter().sum();
        let length =
            words.iter().map(|w| w.chars().count()).sum::<usize>() + words.len().saturating_sub(1);
        let line_text = |cuts: &[usize], k: usize| words[cuts[k]..cuts[k + 1]].join(" ");
        let mut cuts = vec![0usize; widths.len() + 1];
        cuts[widths.len()] = words.len();
        let mut best: Option<(i64, f64, Vec<usize>)> = None;
        let mut visit = |cuts: &[usize]| {
            let (mut size, mut deviation, mut so_far, mut share) = (PLAIN_MAX_PT, 0.0, 0usize, 0.0);
            for (k, width) in widths.iter().enumerate() {
                let line = line_text(cuts, k);
                let chars = line.chars().count();
                size = size.min(fit_line(measure, *width, &line, min_pt));
                so_far += chars;
                share += width / total;
                deviation += (so_far as f64 - share * length as f64).abs();
            }
            let rank = (size * 100.0).floor() as i64;
            if best
                .as_ref()
                .is_none_or(|(r, d, _)| rank > *r || (rank == *r && deviation < *d))
            {
                best = Some((rank, deviation, cuts.to_vec()));
            }
        };
        walk(1, words.len(), &mut cuts, &mut visit);
        let cuts = best.map(|(_, _, cuts)| cuts).unwrap_or(cuts);
        let lines: Vec<String> = (0..widths.len()).map(|k| line_text(&cuts, k)).collect();
        let size = lines
            .iter()
            .zip(widths)
            .map(|(line, width)| fit_line(measure, *width, line, min_pt))
            .fold(PLAIN_MAX_PT, f64::min);
        (lines, size)
    }

    #[test]
    fn plain_lines_dynamic_programming_matches_the_exhaustive_search() {
        let measure = TextMeasure {
            face: Face::Arimo,
            word_spacing_pt: 0.0,
            letter_spacing_pt: 0.0,
        };
        for (text, widths) in [
            ("one two three four five six", vec![35.0, 42.0, 38.0]),
            ("alpha bb gamma delta epsilon zzz", vec![50.0, 28.0, 45.0]),
            ("a b c d e f g h", vec![18.0, 22.0, 20.0, 24.0]),
        ] {
            let expected = plain_lines_exhaustive_reference(text, &widths, &measure, 4.5);
            let actual = plain_lines(text, &widths, &measure, 4.5);
            assert_eq!(actual, expected, "{text}");
        }
    }

    #[test]
    fn plain_lines_tie_the_writers_hundredth_rank_before_deviation() {
        let measure = TextMeasure {
            face: Face::Arimo,
            word_spacing_pt: 0.0,
            letter_spacing_pt: 0.0,
        };
        let text = "aa aaaaaaaaa aaaaaaaaaa";
        let widths = vec![57.51, 94.84];
        let expected = plain_lines_exhaustive_reference(text, &widths, &measure, 4.5);
        let actual = plain_lines(text, &widths, &measure, 4.5);
        assert_eq!(actual, expected);
        // The first cut reaches 8.37 pt and the second 8.36 pt, but the
        // writer's `floor(size * 100)` rank ties them at 836 because 8.37's
        // binary value multiplies to 836.999.... The lower-deviation second
        // cut therefore wins even though its exact size is lower.
        assert_eq!(actual.0, vec!["aa aaaaaaaaa", "aaaaaaaaaa"]);
        assert_eq!(actual.1, 8.36);
    }

    #[test]
    fn plain_lines_long_values_are_dynamic_programmed() {
        let text = (1..=60)
            .map(|index| format!("word{index}"))
            .collect::<Vec<_>>()
            .join(" ");
        let widths = [72.0; 8];
        let measure = TextMeasure {
            face: Face::Arimo,
            word_spacing_pt: 0.0,
            letter_spacing_pt: 0.0,
        };
        let started = std::time::Instant::now();
        let (lines, size) = plain_lines(&text, &widths, &measure, 4.5);
        assert!(
            started.elapsed() < std::time::Duration::from_secs(1),
            "60 words in an 8-line group took {:?}",
            started.elapsed()
        );
        assert_eq!(lines.len(), 8);
        assert_eq!(
            lines
                .iter()
                .flat_map(|line| line.split_whitespace())
                .count(),
            60
        );
        assert!(size > 0.0);
    }

    #[test]
    fn fill_pass_debug_masks_planted_writer_values() {
        const PLANTED: &str = "planted-taxpayer-value-123-456-789";
        let sheet = crate::embedded_sheet("1700-2018").expect("embedded sheet");
        let mut fields = BTreeMap::new();
        fields.insert("frm1700:txtPg1I10Email".to_string(), PLANTED.to_string());
        let mut pass = FillPass::new(&sheet, &fields);
        if let Some(work) = pass.cells.values_mut().next() {
            work.rect_value = PLANTED.to_string();
        }
        let debug = format!("{pass:?}");
        assert!(
            !debug.contains(PLANTED),
            "FillPass exposes a value: {debug}"
        );
        let cell_debug = format!("{:?}", pass.cells.values().next().expect("cell"));
        assert!(
            !cell_debug.contains(PLANTED),
            "CellWork exposes a value: {cell_debug}"
        );

        let fill_debug = format!(
            "{:?} {:?} {:?}",
            CellFill::Boxes("writer-key".to_string(), PLANTED.to_string()),
            CellFill::Plain(PLANTED.to_string(), 8.0),
            PlainTextFit {
                text: PLANTED.to_string(),
                font_size_pt: 8.0,
                two_lines: false,
                truncated: false,
            }
        );
        assert!(
            !fill_debug.contains(PLANTED),
            "fill plan output exposes a value: {fill_debug}"
        );
    }
}

#[cfg(test)]
mod rect_separator_tests {
    use super::strip_rect_separators;
    use crate::model::{RectRule, RuleData, TextData};

    fn rect(x: f64, y: f64, w: f64, h: f64) -> RuleData {
        RuleData::Rect(RectRule {
            x,
            y,
            w,
            h,
            fill: "#000000".into(),
            stroke: String::new(),
            stroke_width: 0.0,
            matrix: [1.0, 0.0, 0.0, 1.0, 0.0, 0.0],
        })
    }

    fn dot(cx: f64, cy: f64) -> RuleData {
        serde_json::from_value(serde_json::json!({
            "type": "path",
            "d": format!("M{} {}L{} {}L{} {}Z", cx - 0.6, cy - 0.6, cx + 0.6, cy - 0.6, cx, cy + 0.6),
            "fill": "#000000",
        }))
        .expect("path rule")
    }

    fn caption(text: &str, x: f64, y: f64) -> TextData {
        serde_json::from_value(serde_json::json!({
            "text": text, "x": x, "y": y, "face": "Arimo", "size": 8.0,
            "anchor": "baseline", "anchor_y": y + 7.0, "pivot": [x, y], "clip": false,
        }))
        .expect("caption")
    }

    fn spans(rules: &[RuleData]) -> Vec<(f64, f64, f64, f64)> {
        rules
            .iter()
            .filter_map(|rule| match rule {
                RuleData::Rect(r) => Some((r.x, r.y, r.w, r.h)),
                _ => None,
            })
            .collect()
    }

    const BOX: (f64, f64, f64, f64) = (100.0, 200.0, 120.0, 17.0);

    #[test]
    fn a_plain_rectangle_drops_its_comb_ticks_and_keeps_its_borders() {
        let mut rules = vec![
            rect(14.0, 200.0, 585.0, 0.48),
            rect(100.0, 200.0, 0.48, 17.0),
            rect(150.0, 207.0, 0.5, 10.0),
            rect(170.0, 205.0, 1.5, 12.0),
            rect(150.0, 240.0, 0.5, 10.0),
        ];
        let mut captions = Vec::new();
        strip_rect_separators(&mut rules, &mut captions, &[BOX]);
        assert_eq!(
            spans(&rules),
            vec![
                (14.0, 200.0, 585.0, 0.48),
                (100.0, 200.0, 0.48, 17.0),
                (150.0, 240.0, 0.5, 10.0),
            ]
        );
    }

    #[test]
    fn a_line_running_on_into_the_next_rows_keeps_the_part_outside_the_cell() {
        let mut rules = vec![rect(180.0, 190.0, 0.5, 40.0)];
        strip_rect_separators(&mut rules, &mut Vec::new(), &[BOX]);
        assert_eq!(
            spans(&rules),
            vec![(180.0, 190.0, 0.5, 10.0), (180.0, 217.0, 0.5, 13.0)]
        );
    }

    #[test]
    fn a_box_drawn_in_the_row_below_keeps_its_four_edges_and_its_fill() {
        let mut boxed = vec![
            rect(150.3, 218.8, 13.4, 12.4),
            rect(150.0, 218.5, 14.0, 0.72),
            rect(150.0, 218.5, 0.72, 13.0),
            rect(163.28, 218.5, 0.72, 13.0),
            rect(150.0, 230.78, 14.0, 0.72),
        ];
        let drawn = spans(&boxed);
        strip_rect_separators(&mut boxed, &mut Vec::new(), &[BOX]);
        assert_eq!(spans(&boxed), drawn);
    }

    #[test]
    fn a_rule_a_hairline_under_the_cell_still_meets_it() {
        let mut rules = vec![rect(150.0, 217.24, 0.24, 10.0)];
        strip_rect_separators(&mut rules, &mut Vec::new(), &[BOX]);
        assert_eq!(spans(&rules), vec![(150.0, 217.0, 0.24, 10.24)]);
    }

    #[test]
    fn preprinted_decimal_dots_inside_leave_and_those_outside_stay() {
        let mut rules = vec![dot(190.0, 214.0), dot(190.0, 260.0)];
        let mut captions = vec![
            caption(".", 195.0, 205.0),
            caption("A", 195.0, 205.0),
            caption(".", 195.0, 250.0),
        ];
        strip_rect_separators(&mut rules, &mut captions, &[BOX]);
        assert_eq!(rules.len(), 1);
        assert!(matches!(&rules[0], RuleData::Path(path) if path.d.contains("260.6")));
        let left: Vec<_> = captions.iter().map(|c| (c.text.as_str(), c.y)).collect();
        assert_eq!(left, vec![("A", 205.0), (".", 250.0)]);
    }

    #[test]
    fn with_no_plain_rectangle_the_page_is_unchanged() {
        let mut rules = vec![rect(150.0, 207.0, 0.5, 10.0), dot(190.0, 214.0)];
        let before = rules.clone();
        let mut captions = vec![caption(".", 195.0, 205.0)];
        strip_rect_separators(&mut rules, &mut captions, &[]);
        assert_eq!(rules, before);
        assert_eq!(captions.len(), 1);
    }
}

/// A paint colour as dark as a printed line: `#rgb` or `#rrggbb` whose
/// channels average below half.
fn is_dark_paint(paint: &str) -> bool {
    let Some(hex) = paint.strip_prefix('#') else {
        return false;
    };
    let channels: Vec<u32> = match hex.len() {
        3 => hex
            .chars()
            .filter_map(|c| c.to_digit(16).map(|d| d * 17))
            .collect(),
        6 => (0..3)
            .filter_map(|i| u32::from_str_radix(&hex[2 * i..2 * i + 2], 16).ok())
            .collect(),
        _ => return false,
    };
    channels.len() == 3 && channels.iter().sum::<u32>() < 3 * 128
}

#[cfg(test)]
mod check_box_tests {
    //! On every print-map sample of every form, the box a sheet draws for a
    //! check mark prints as the sheet draws it: its four lines and its fill,
    //! each once, where the sheet has them, lower only by what its row moved.
    use std::collections::BTreeSet;

    use super::x_mark_boxes;
    use crate::model::{CellData, InputData, RuleData};

    /// How far around a check mark's own box the lines of its drawn box stand.
    const BOX_REACH: f64 = 3.0;
    /// The thickest line of a drawn box.
    const BOX_LINE_MAX: f64 = 1.5;

    /// A rectangle of a page in hundredths (x, y, w, h) with its fill.
    type Drawn = (i64, i64, i64, i64, String);

    fn hundredths(value: f64) -> i64 {
        (value * 100.0).round() as i64
    }

    /// The box a check mark has on its sheet: its input's, or its cell's.
    fn own_box(cell: &CellData, id: &str) -> Option<(f64, f64, f64, f64)> {
        let inside = |input: &InputData| {
            let [top, right, bottom, left] = input.inset;
            (
                cell.x + left,
                cell.y + top,
                cell.w - left - right,
                cell.h - top - bottom,
            )
        };
        if let Some(input) = cell.inputs.iter().find(|input| input.id == id) {
            return Some(inside(input));
        }
        (cell.id == id).then(|| match cell.inputs.as_slice() {
            [input] => inside(input),
            _ => (cell.x, cell.y, cell.w, cell.h),
        })
    }

    /// The rectangles that lie wholly within `BOX_REACH` of a box that stands
    /// `dy` lower than on its sheet, as the sheet has them.
    fn around(rules: &[RuleData], own: (f64, f64, f64, f64), dy: f64) -> Vec<Drawn> {
        let (x, y, w, h) = own;
        let mut found: Vec<Drawn> = rules
            .iter()
            .filter_map(|rule| match rule {
                RuleData::Rect(r)
                    if r.x >= x - BOX_REACH
                        && r.x + r.w <= x + w + BOX_REACH
                        && r.y - dy >= y - BOX_REACH
                        && r.y - dy + r.h <= y + h + BOX_REACH =>
                {
                    Some((
                        hundredths(r.x),
                        hundredths(r.y - dy),
                        hundredths(r.w),
                        hundredths(r.h),
                        r.fill.to_lowercase(),
                    ))
                }
                _ => None,
            })
            .collect();
        found.sort();
        found
    }

    /// Whether a rectangle is a dark line no thicker than `BOX_LINE_MAX`.
    fn is_line(drawn: &Drawn) -> bool {
        let (_, _, w, h, fill) = drawn;
        let channel = |at: usize| u8::from_str_radix(fill.get(at..at + 2)?, 16).ok();
        fill.len() == 7
            && [1, 3, 5]
                .into_iter()
                .all(|at| channel(at).is_some_and(|value| value < 128))
            && *w.min(h) <= hundredths(BOX_LINE_MAX)
    }

    /// The outer edges of the box drawn around a check mark, where the
    /// rectangles around it are one drawn box: one line above its middle, one
    /// below, one to its left and one to its right.
    fn outer_edges(drawn: &[Drawn], own: (f64, f64, f64, f64)) -> Option<[i64; 4]> {
        let (cx, cy) = (
            hundredths(own.0 + own.2 / 2.0),
            hundredths(own.1 + own.3 / 2.0),
        );
        let lines: Vec<&Drawn> = drawn.iter().filter(|drawn| is_line(drawn)).collect();
        let flat = |line: &&&Drawn| line.2 > line.3 && line.0 <= cx && cx <= line.0 + line.2;
        let upright = |line: &&&Drawn| line.3 > line.2 && line.1 <= cy && cy <= line.1 + line.3;
        let one = |found: Vec<&&Drawn>| match found.as_slice() {
            [line] => Some((line.0, line.1, line.2, line.3)),
            _ => None,
        };
        let top = one(lines
            .iter()
            .filter(flat)
            .filter(|l| l.1 + l.3 <= cy)
            .collect())?;
        let bottom = one(lines.iter().filter(flat).filter(|l| l.1 >= cy).collect())?;
        let left = one(lines
            .iter()
            .filter(upright)
            .filter(|l| l.0 + l.2 <= cx)
            .collect())?;
        let right = one(lines.iter().filter(upright).filter(|l| l.0 >= cx).collect())?;
        Some([left.0, top.1, right.0 + right.2, bottom.1 + bottom.3])
    }

    /// The parts of a drawn box among the rectangles around it: every line,
    /// and whatever lies within its outer edges.
    fn parts(drawn: &[Drawn], [x0, y0, x1, y1]: [i64; 4]) -> Vec<Drawn> {
        drawn
            .iter()
            .filter(|drawn| {
                let (x, y, w, h, _) = drawn;
                is_line(drawn) || (*x >= x0 && *y >= y0 && x + w <= x1 && y + h <= y1)
            })
            .cloned()
            .collect()
    }

    #[test]
    fn every_check_box_prints_the_four_edges_its_sheet_draws_once_each() {
        let mut boxes = 0_usize;
        let mut forms: BTreeSet<&str> = BTreeSet::new();
        let mut failures = Vec::new();
        for sample in bir_sheet_test_fixtures::print_map_samples() {
            let sheet = crate::embedded_sheet(sample.slug).expect("embedded sheet");
            let marks = x_mark_boxes(&sheet);
            let filled = crate::fill_sheet(&sheet, &sample.fields).expect("sample fill");
            for (paper, filled_paper) in sheet.papers.iter().zip(&filled.papers) {
                for page in &paper.pages {
                    for cell in &page.cells {
                        let ids = std::iter::once(cell.id.as_str())
                            .chain(cell.inputs.iter().map(|input| input.id.as_str()))
                            .filter(|id| marks.contains(id));
                        for id in ids {
                            let Some(own) = own_box(cell, id) else {
                                continue;
                            };
                            let around_it = around(&page.rules, own, 0.0);
                            let Some(edges) = outer_edges(&around_it, own) else {
                                continue;
                            };
                            let drawn = parts(&around_it, edges);
                            // The page that prints the cell: its own, or the
                            // lettered page added rows moved it onto.
                            let Some((filled_page, printed)) =
                                filled_paper.pages.iter().find_map(|filled_page| {
                                    filled_page
                                        .cells
                                        .iter()
                                        .find(|c| c.cell.id == cell.id)
                                        .map(|printed| (filled_page, printed))
                                })
                            else {
                                continue;
                            };
                            boxes += 1;
                            forms.insert(sample.slug);
                            let moved = printed.cell.y - cell.y;
                            let prints = parts(&around(&filled_page.rules, own, moved), edges);
                            if prints != drawn {
                                failures.push(format!(
                                    "{} {id}: the sheet draws {drawn:?}, the page prints {prints:?}",
                                    sample.sample
                                ));
                            }
                        }
                    }
                }
            }
        }
        assert!(
            failures.is_empty(),
            "{} check boxes do not print as their sheet draws them:\n{}",
            failures.len(),
            failures.join("\n")
        );
        assert_eq!(
            (forms.len(), boxes),
            (43, 1417),
            "forms and check boxes seen"
        );
    }
}

#[cfg(test)]
mod amount_row_tests {
    use std::collections::BTreeMap;

    use crate::metrics::{Face, TextMeasure};

    #[test]
    fn amounts_fit_their_drawn_box_and_share_one_size_per_row() {
        let mut amounts = 0usize;
        let mut problems = Vec::new();
        for sample in bir_sheet_test_fixtures::print_map_samples() {
            let sheet = crate::embedded_sheet(sample.slug).expect("embedded sheet");
            let filled = crate::fill_sheet(&sheet, &sample.fields).expect("filled sheet");
            for (page_index, page) in filled
                .papers
                .iter()
                .flat_map(|paper| &paper.pages)
                .enumerate()
            {
                let mut rows: BTreeMap<(i64, i64), Vec<(&str, f64)>> = BTreeMap::new();
                for cell in &page.cells {
                    let [run] = cell.runs.as_slice() else {
                        continue;
                    };
                    let text = &run.text;
                    let amount = text.text.trim();
                    if run.slot_index.is_some()
                        || text.text.contains('\n')
                        || super::is_identifier_cell(&cell.cell.writer_key, None)
                        || !(super::is_formatted_money_amount(amount)
                            || super::is_formatted_whole_peso_amount(amount))
                    {
                        continue;
                    }
                    amounts += 1;
                    let measure = TextMeasure {
                        face: Face::of_name(&text.face),
                        word_spacing_pt: text.word_spacing,
                        letter_spacing_pt: text.letter_spacing,
                    };
                    let width = measure.width(&text.text, text.size);
                    if width > text.w + 0.05 {
                        problems.push(format!(
                            "{} p{} {}: {:?} is {width:.2} pt in a {:.2} pt box",
                            sample.sample,
                            page_index + 1,
                            cell.cell.id,
                            text.text,
                            text.w
                        ));
                    }
                    rows.entry((
                        (cell.cell.y * 2.0).round() as i64,
                        (cell.cell.h * 2.0).round() as i64,
                    ))
                    .or_default()
                    .push((cell.cell.id.as_str(), text.size));
                }
                for cells in rows.values().filter(|cells| cells.len() > 1) {
                    let (min, max) = cells
                        .iter()
                        .fold((f64::MAX, f64::MIN), |(lo, hi), (_, size)| {
                            (lo.min(*size), hi.max(*size))
                        });
                    if max - min > 1e-9 {
                        problems.push(format!(
                            "{} p{}: one row at {min:.2}-{max:.2} pt: {cells:?}",
                            sample.sample,
                            page_index + 1
                        ));
                    }
                }
            }
        }
        assert!(amounts > 0, "the samples print amounts");
        assert!(
            problems.is_empty(),
            "{} amount problems:\n{}",
            problems.len(),
            problems.join("\n")
        );
    }

    /// Every column of amounts in a plain box, on every form, with one long
    /// amount among short ones: all of them print at one size and stand
    /// clear of both sides of their box, or at 6 pt where the box is too
    /// narrow for that.
    /// 2200-P's three narrow volume columns hold any volume whole on one
    /// line: digits down to 80% of their width come before type under 6 pt, and the
    /// whole table prints alike.
    #[test]
    fn long_volumes_narrow_their_digits_before_they_print_under_six_points() {
        let sheet = crate::embedded_sheet("2200p-2020").expect("embedded sheet");
        let floor = super::a4_min_text_pt_for_sheet(&sheet) * super::AMOUNT_MIN_PT
            / super::PLAIN_TEXT_MIN_PT;
        for (value, at_floor, full_width) in [
            ("999.99", true, true),
            ("10,000.00", true, false),
            ("25,000,000.00", false, false),
        ] {
            let mut fields = BTreeMap::new();
            for (number, column) in ["Imported", "UnderBond", "Exports"].iter().enumerate() {
                fields.insert(
                    format!("frm2200P:txtSched1{column}{}", number + 1),
                    value.to_string(),
                );
                fields.insert(
                    format!("frm2200P:txtSched1TotTaxPaid{}", number + 1),
                    "12.50".to_string(),
                );
            }
            let filled = crate::fill_sheet(&sheet, &fields).expect("filled sheet");
            let mut printed = Vec::new();
            for (key, value) in &fields {
                let cell = filled
                    .papers
                    .iter()
                    .flat_map(|paper| &paper.pages)
                    .flat_map(|page| &page.cells)
                    .find(|cell| cell.cell.writer_key == *key)
                    .expect("the volume's box");
                let [run] = cell.runs.as_slice() else {
                    panic!("{key} prints {} texts", cell.runs.len());
                };
                let text = &run.text;
                assert_eq!(text.text, *value, "{key}");
                let measure = TextMeasure {
                    face: Face::of_name(&text.face),
                    word_spacing_pt: text.word_spacing,
                    letter_spacing_pt: text.letter_spacing,
                };
                let width = measure.width(&text.text, text.size) * text.transform[0];
                let right = text.x + text.w * f64::midpoint(1.0, text.transform[0]);
                assert!(
                    right - width >= cell.cell.x && right <= cell.cell.x + cell.cell.w,
                    "{key} {value}: {:.2} to {right:.2} in {:?}",
                    right - width,
                    (cell.cell.x, cell.cell.w)
                );
                printed.push((text.size, text.transform[0]));
            }
            let (size, width) = printed[0];
            assert!(
                printed.iter().all(|other| *other == printed[0]),
                "one size and one width: {printed:?}"
            );
            assert_eq!(size >= floor - 0.01, at_floor, "{value} at {size:.2} pt");
            assert_eq!(
                width == 1.0,
                full_width,
                "{value} at {width:.2} of its width"
            );
            assert!(width >= super::AMOUNT_WIDTH_MIN, "{value} at {width:.2}");
        }
    }

    #[test]
    fn amounts_of_one_column_share_one_size_and_keep_a_gap() {
        let (mut faults, mut columns_read, mut lowered) = (Vec::new(), 0, 0);
        for slug in crate::embedded_slugs() {
            let sheet = crate::embedded_sheet(slug).expect("embedded sheet");
            let columns = super::plain_value_columns(&sheet);
            let mut seen = std::collections::BTreeSet::new();
            let mut fields = BTreeMap::new();
            for cell in sheet
                .papers
                .iter()
                .flat_map(|paper| &paper.pages)
                .flat_map(|page| &page.cells)
                .filter(|cell| !cell.writer_key.is_empty())
            {
                if let Some(column) = columns.get(cell.id.as_str())
                    && super::is_amount_typed_cell(&cell.writer_key, None)
                {
                    let first = seen.insert(*column);
                    let value = if first { "9,999,999.99" } else { "10.00" };
                    fields
                        .entry(cell.writer_key.clone())
                        .or_insert(value.to_string());
                }
            }
            let floor = super::a4_min_text_pt_for_sheet(&sheet) * super::AMOUNT_MIN_PT
                / super::PLAIN_TEXT_MIN_PT;
            let filled = crate::fill_sheet(&sheet, &fields).expect("filled sheet");
            let mut sizes: BTreeMap<usize, Vec<(&str, f64)>> = BTreeMap::new();
            for cell in filled
                .papers
                .iter()
                .flat_map(|paper| &paper.pages)
                .flat_map(|page| &page.cells)
            {
                let (Some(column), [run]) =
                    (columns.get(cell.cell.id.as_str()), cell.runs.as_slice())
                else {
                    continue;
                };
                let text = &run.text;
                // An amount stands on the right of its box; the same figures
                // typed in a box of words do not.
                if !super::is_formatted_money_amount(text.text.trim())
                    || text.align != crate::TextAlign::Right
                    || super::is_identifier_cell(&cell.cell.writer_key, None)
                {
                    continue;
                }
                sizes
                    .entry(*column)
                    .or_default()
                    .push((&cell.cell.id, text.size));
                let measure = TextMeasure {
                    face: Face::of_name(&text.face),
                    word_spacing_pt: text.word_spacing,
                    letter_spacing_pt: text.letter_spacing,
                };
                let narrow = text.transform[0];
                let width = measure.width(&text.text, text.size) * narrow;
                let left = text.x + text.w * f64::midpoint(1.0, narrow) - width;
                let gap = (left - cell.cell.x).min(cell.cell.x + cell.cell.w - left - width);
                if gap < super::AMOUNT_GAP_PT - 0.1 && text.size > floor + 0.05 {
                    faults.push(format!(
                        "{slug} {}: {:?} at {:.2} pt keeps {gap:.2} pt",
                        cell.cell.id, text.text, text.size
                    ));
                }
            }
            for cells in sizes.values().filter(|cells| cells.len() > 1) {
                columns_read += 1;
                let (min, max) = cells.iter().fold((f64::MAX, f64::MIN), |(lo, hi), cell| {
                    (lo.min(cell.1), hi.max(cell.1))
                });
                lowered += usize::from(min < 8.0);
                if max - min > 0.05 {
                    faults.push(format!(
                        "{slug}: one column at {min:.2}-{max:.2} pt: {cells:?}"
                    ));
                }
            }
        }
        eprintln!("{columns_read} columns of amounts, {lowered} under 8 pt");
        assert!(columns_read > 100, "only {columns_read} columns read");
        assert!(faults.is_empty(), "{}", faults.join("\n"));
    }
}

#[cfg(test)]
mod row_amount_side_tests {
    use std::collections::BTreeMap;

    use crate::{FilledCell, TextAlign};

    /// One row's amounts: cell id, printed text and side.
    type RowAmounts<'a> = Vec<(&'a str, &'a str, TextAlign)>;

    /// The rows (one top and one height) and columns (one left edge and one
    /// width) of peso amounts in `cells` that print some amounts on the right
    /// of their boxes and others not.
    fn rows_on_both_sides<'a>(
        cells: impl Iterator<Item = &'a FilledCell>,
        rows_checked: &mut usize,
    ) -> Vec<String> {
        let mut rows: BTreeMap<(bool, i64, i64), RowAmounts<'_>> = BTreeMap::new();
        for cell in cells {
            let [run] = cell.runs.as_slice() else {
                continue;
            };
            let text = &run.text;
            if run.slot_index.is_some()
                || text.align == TextAlign::Center
                || !super::is_formatted_money_amount(&text.text)
                || super::is_identifier_cell(&cell.cell.writer_key, None)
            {
                continue;
            }
            for line in [
                (
                    true,
                    (cell.cell.y * 2.0).round() as i64,
                    (cell.cell.h * 2.0).round() as i64,
                ),
                (
                    false,
                    (cell.cell.x * 2.0).round() as i64,
                    (cell.cell.w * 2.0).round() as i64,
                ),
            ] {
                rows.entry(line).or_default().push((
                    cell.cell.id.as_str(),
                    text.text.as_str(),
                    text.align,
                ));
            }
        }
        let mut problems = Vec::new();
        for cells in rows.values().filter(|cells| cells.len() > 1) {
            *rows_checked += 1;
            let right = cells
                .iter()
                .filter(|(_, _, align)| *align == TextAlign::Right)
                .count();
            if right != 0 && right != cells.len() {
                problems.push(format!(
                    "{right} of {} amounts on the right: {cells:?}",
                    cells.len()
                ));
            }
        }
        problems
    }

    /// Every sample page: the peso amounts of one table row sit on one side
    /// of their boxes.
    #[test]
    fn amounts_in_one_table_row_sit_on_one_side_of_their_boxes() {
        let mut rows_checked = 0usize;
        let mut problems = Vec::new();
        for sample in bir_sheet_test_fixtures::print_map_samples() {
            let sheet = crate::embedded_sheet(sample.slug).expect("embedded sheet");
            let filled = crate::fill_sheet(&sheet, &sample.fields).expect("filled sheet");
            for (page_index, page) in filled
                .papers
                .iter()
                .flat_map(|paper| &paper.pages)
                .enumerate()
            {
                for problem in rows_on_both_sides(page.cells.iter(), &mut rows_checked) {
                    problems.push(format!("{} p{}: {problem}", sample.sample, page_index + 1));
                }
            }
        }
        assert!(rows_checked > 0, "the samples print rows of amounts");
        assert!(
            problems.is_empty(),
            "{} rows with amounts on both sides:\n{}",
            problems.len(),
            problems.join("\n")
        );
    }

    /// Every sample's continuation sheets: the peso amounts of one row sit on
    /// one side of their boxes.
    #[test]
    fn amounts_in_one_continuation_row_sit_on_one_side_of_their_boxes() {
        let mut rows_checked = 0usize;
        let mut problems = Vec::new();
        for sample in bir_sheet_test_fixtures::print_map_samples() {
            let sheet = crate::embedded_sheet(sample.slug).expect("embedded sheet");
            let strips = crate::band_continuation::continuation_flow_strips(
                &sheet,
                &sample.fields,
                &[],
                612.0,
                936.0,
            )
            .expect("continuation strips");
            for strip in &strips {
                for problem in rows_on_both_sides(strip.cells.iter(), &mut rows_checked) {
                    problems.push(format!("{} strip {}: {problem}", sample.sample, strip.id));
                }
            }
        }
        assert!(
            rows_checked > 0,
            "the samples print continuation rows of amounts"
        );
        assert!(
            problems.is_empty(),
            "{} continuation rows with amounts on both sides:\n{}",
            problems.len(),
            problems.join("\n")
        );
    }
}

#[cfg(test)]
mod sibling_column_tests {
    use std::collections::{BTreeMap, BTreeSet};

    use crate::TextAlign;

    /// The item a label names and the letter of its column: "10 Contact
    /// Number A. Taxpayer/Filer" is the item "10 Contact Number" in column A.
    fn item_and_column(label: &str) -> Option<(&str, char)> {
        let bytes = label.as_bytes();
        (1..bytes.len().saturating_sub(2)).rev().find_map(|at| {
            (bytes[at - 1] == b' '
                && bytes[at].is_ascii_uppercase()
                && matches!(bytes[at + 1], b'.' | b')')
                && bytes[at + 2] == b' ')
                .then(|| (label[..at].trim(), char::from(bytes[at])))
        })
    }

    /// One item of one row: column letter, cell id, printed text and side.
    type ItemValues<'a> = Vec<(char, &'a str, &'a str, TextAlign)>;

    /// Every sample page: where the form asks one item in several lettered
    /// columns of one row (A. Taxpayer/Filer, B. Spouse), its values print
    /// on one side of their boxes.
    #[test]
    fn one_item_prints_on_one_side_in_every_column_of_its_row() {
        let mut items_checked = 0usize;
        let mut problems = Vec::new();
        for sample in bir_sheet_test_fixtures::print_map_samples() {
            let sheet = crate::embedded_sheet(sample.slug).expect("embedded sheet");
            let labels: BTreeMap<&str, &str> = sheet
                .writer_cells
                .joins
                .iter()
                .filter_map(|join| Some((join, join.printed.as_deref()?)))
                .flat_map(|(join, label)| join.html_ids.iter().map(move |id| (id.as_str(), label)))
                .collect();
            let mut columns_of: BTreeMap<&str, BTreeSet<char>> = BTreeMap::new();
            for (item, column) in labels.values().filter_map(|label| item_and_column(label)) {
                columns_of.entry(item).or_default().insert(column);
            }
            if columns_of.values().all(|columns| columns.len() < 2) {
                continue;
            }
            let filled = crate::fill_sheet(&sheet, &sample.fields).expect("filled sheet");
            for (page_index, page) in filled
                .papers
                .iter()
                .flat_map(|paper| &paper.pages)
                .enumerate()
            {
                let mut rows: BTreeMap<(i64, i64, &str), ItemValues<'_>> = BTreeMap::new();
                for cell in &page.cells {
                    let [run] = cell.runs.as_slice() else {
                        continue;
                    };
                    if run.slot_index.is_some() || run.text.text.trim().is_empty() {
                        continue;
                    }
                    let Some((item, column)) = labels
                        .get(cell.cell.id.as_str())
                        .and_then(|label| item_and_column(label))
                    else {
                        continue;
                    };
                    let row = (
                        (cell.cell.y * 2.0).round() as i64,
                        (cell.cell.h * 2.0).round() as i64,
                        item,
                    );
                    rows.entry(row).or_default().push((
                        column,
                        cell.cell.id.as_str(),
                        run.text.text.as_str(),
                        run.text.align,
                    ));
                }
                for ((_, _, item), values) in rows {
                    let columns: BTreeSet<char> = values.iter().map(|value| value.0).collect();
                    if columns.len() < 2 {
                        continue;
                    }
                    items_checked += 1;
                    if values.iter().any(|value| value.3 != values[0].3) {
                        problems.push(format!(
                            "{} p{} \"{item}\": {values:?}",
                            sample.sample,
                            page_index + 1
                        ));
                    }
                }
            }
        }
        assert!(
            items_checked > 0,
            "the samples print items in lettered columns"
        );
        assert!(
            problems.is_empty(),
            "{} items printed on both sides:\n{}",
            problems.len(),
            problems.join("\n")
        );
    }
}

#[cfg(test)]
mod row_size_tests {
    use std::collections::BTreeMap;

    use crate::{FilledCell, FilledSheet, TextAnchor};

    fn filled(sample_name: &str) -> FilledSheet {
        let sample = bir_sheet_test_fixtures::print_map_samples()
            .into_iter()
            .find(|sample| sample.sample == sample_name)
            .unwrap_or_else(|| panic!("sample {sample_name}"));
        let sheet = crate::embedded_sheet(sample.slug).expect("embedded sheet");
        crate::fill_sheet(&sheet, &sample.fields).expect("filled sheet")
    }

    /// The one run `id` prints: its text and type size.
    fn printed(filled: &FilledSheet, id: &str) -> (String, f64) {
        let cell = filled
            .papers
            .iter()
            .flat_map(|paper| &paper.pages)
            .flat_map(|page| &page.cells)
            .find(|cell| cell.cell.id == id)
            .unwrap_or_else(|| panic!("no cell {id}"));
        let [run] = cell.runs.as_slice() else {
            panic!("{id} prints {} runs", cell.runs.len());
        };
        (run.text.text.clone(), run.text.size)
    }

    /// One row's values: cell id, printed text, type size, and whether the
    /// value takes part in setting the row's size.
    type RowValues<'a> = Vec<(&'a str, &'a str, f64, bool)>;

    /// The rows (one top and one height) of `cells` in which a one-line
    /// value prints larger than the row's size: the smallest size of a text
    /// or an amount of the row that is still legible, for a text not under
    /// `text_floor`. A code that continues
    /// the form's printed prefix sits on that prefix's baseline and is no
    /// part of the row's size.
    fn rows_at_several_sizes<'a>(
        cells: impl Iterator<Item = &'a FilledCell>,
        text_floor: f64,
        rows_checked: &mut usize,
    ) -> Vec<String> {
        let mut rows: BTreeMap<(i64, i64), RowValues<'_>> = BTreeMap::new();
        for cell in cells {
            let [run] = cell.runs.as_slice() else {
                continue;
            };
            let text = &run.text;
            if run.slot_index.is_some()
                || cell.cell.comb.is_some()
                || !cell.cell.comb_slots.is_empty()
                || text.anchor != TextAnchor::Middle
                || text.transform != crate::model::IDENTITY_MATRIX
                || text.text.trim().is_empty()
                || text.text.contains('\n')
            {
                continue;
            }
            let sets_size = text.size >= crate::continuation::LEGIBLE_MIN_PT
                && !super::is_identifier_cell(&cell.cell.writer_key, None);
            let row = (
                (cell.cell.y * 2.0).round() as i64,
                (cell.cell.h * 2.0).round() as i64,
            );
            rows.entry(row).or_default().push((
                cell.cell.id.as_str(),
                text.text.as_str(),
                text.size,
                sets_size,
            ));
        }
        let mut problems = Vec::new();
        for values in rows.values().filter(|values| values.len() > 1) {
            let row_size = values
                .iter()
                .filter(|(_, _, _, sets_size)| *sets_size)
                .map(|(_, _, size, _)| *size)
                .min_by(f64::total_cmp);
            let Some(row_size) = row_size else {
                continue;
            };
            *rows_checked += 1;
            if values.iter().any(|(_, text, size, _)| {
                let amount = super::is_formatted_money_amount(text.trim());
                let most = if amount {
                    row_size
                } else {
                    row_size.max(text_floor)
                };
                *size > most + super::FIT_EPSILON_PT
            }) {
                problems.push(format!("row size {row_size}: {values:?}"));
            }
        }
        problems
    }

    /// Every sample page: the one-line values of one table row print at one
    /// size.
    #[test]
    fn values_in_one_table_row_print_at_one_size() {
        let mut rows_checked = 0usize;
        let mut problems = Vec::new();
        for sample in bir_sheet_test_fixtures::print_map_samples() {
            let sheet = crate::embedded_sheet(sample.slug).expect("embedded sheet");
            let filled = crate::fill_sheet(&sheet, &sample.fields).expect("filled sheet");
            let floor = super::text_floor(&sheet);
            for (page_index, page) in filled
                .papers
                .iter()
                .flat_map(|paper| &paper.pages)
                .enumerate()
            {
                for problem in rows_at_several_sizes(page.cells.iter(), floor, &mut rows_checked) {
                    problems.push(format!("{} p{}: {problem}", sample.sample, page_index + 1));
                }
            }
        }
        assert!(rows_checked > 0, "the samples print rows of values");
        assert!(
            problems.is_empty(),
            "{} rows with values at several sizes:\n{}",
            problems.len(),
            problems.join("\n")
        );
    }

    /// The amounts of a row that shrank to fit share one size, and the
    /// texts beside them, on one line or several, keep a readable one.
    #[test]
    fn texts_beside_small_amounts_keep_a_readable_size() {
        let sheet = crate::embedded_sheet("2200p-2020").expect("embedded sheet");
        let floor = super::text_floor(&sheet);
        let form = filled("2200P-03132025");
        let (amount, size) = printed(&form, "p2c100");
        assert_eq!(amount, "10,000.00");
        assert_eq!(printed(&form, "p2c101"), ("2,500.00".into(), size));
        assert!(size < floor, "{size}");
        // One word a little too wide for the column goes under 7 pt.
        let (place, size) = printed(&form, "p2c99");
        assert_eq!(place, "BATANGAS\nDEPOT");
        assert!(size >= super::word_floor(&sheet), "{size}");
        for (id, text) in [("p2c377", "OTHER FUEL"), ("p2c378", "PER\nLITER")] {
            assert_eq!(printed(&form, id), (text.into(), floor), "{id}");
        }
    }

    /// A TIN too long for its narrow column prints on two lines, its branch
    /// on the second, and leaves the other values of its row at their size.
    #[test]
    fn a_squeezed_tin_does_not_set_the_size_of_its_row() {
        let form = filled("1600PT-062025");
        let (tin, tin_size) = printed(&form, "p2c16");
        assert_eq!(tin, "987654321\n000");
        assert!(tin_size > 6.8, "{tin_size}");
        for (id, text) in [("p2c17", "SAMPLE SUPPLIER INC"), ("p2c19", "100,000.00")] {
            let (printed_text, size) = printed(&form, id);
            assert_eq!(printed_text, text);
            assert_eq!(size, 8.04, "{id}");
            assert!(tin_size < size, "{tin_size} < {size}");
        }
    }

    /// 2200P "Others": the form prints "XP" and the taxpayer types the rest
    /// of the code. The typed part prints at the size of "XP", on its
    /// baseline.
    #[test]
    fn a_code_typed_after_its_printed_prefix_prints_like_the_prefix() {
        let form = filled("2200P-03132025");
        for id in ["p2c376", "p2c390"] {
            let cell = form
                .papers
                .iter()
                .flat_map(|paper| &paper.pages)
                .flat_map(|page| page.cells.iter().map(move |cell| (page, &cell.cell)))
                .find(|(_, cell)| cell.id == id)
                .map(|(page, cell)| {
                    let prefix = page
                        .captions
                        .iter()
                        .find(|caption| {
                            caption.text == "XP"
                                && (cell.x..=cell.x + cell.w).contains(&caption.x)
                                && (cell.y..=cell.y + cell.h).contains(&caption.y)
                        })
                        .expect("the printed XP");
                    (prefix.size, prefix.anchor_y + prefix.transform[5])
                })
                .expect("the code cell");
            let run = form
                .papers
                .iter()
                .flat_map(|paper| &paper.pages)
                .flat_map(|page| &page.cells)
                .find(|filled_cell| filled_cell.cell.id == id)
                .and_then(|filled_cell| filled_cell.runs.first())
                .expect("the typed code");
            assert_eq!(run.text.text.len(), 3, "{id}: {}", run.text.text);
            assert_eq!(run.text.anchor, TextAnchor::Baseline, "{id}");
            assert_eq!((run.text.size, run.text.anchor_y), cell, "{id}");
        }
    }
}

#[cfg(test)]
mod typed_amount_tests {
    use std::collections::{BTreeMap, BTreeSet};

    use super::{NegativeStyle, bare_number, typed_amount_print, typed_centavo_print};
    use crate::{FilledCell, FilledSheet, TextAlign};

    #[test]
    fn a_typed_number_prints_as_a_peso_amount_of_its_form() {
        let minus = NegativeStyle::Minus;
        for (typed, printed) in [
            ("1500000", "1,500,000.00"),
            ("1750000.50", "1,750,000.50"),
            ("1234.5", "1,234.50"),
            ("300.00", "300.00"),
            ("0", "0.00"),
            (" 900000 ", "900,000.00"),
            ("-2500", "-2,500.00"),
        ] {
            assert_eq!(
                typed_centavo_print(typed, minus).as_deref(),
                Some(printed),
                "{typed:?}"
            );
        }
        assert_eq!(
            typed_centavo_print("-2500", NegativeStyle::Parentheses).as_deref(),
            Some("(2,500.00)")
        );
        // What is not a number typed without separators prints as typed.
        for typed in [
            "",
            "1,500,000.00",
            "0123456",
            "12.345",
            "5.",
            ".5",
            "1e6",
            "T-12345",
            "N/A",
        ] {
            assert_eq!(bare_number(typed), None, "{typed:?}");
            assert_eq!(typed_centavo_print(typed, minus), None, "{typed:?}");
        }
        // A whole-peso form groups the pesos and adds no centavos.
        assert_eq!(
            typed_amount_print("frm1702MX:txtPg3Sc5Itm1B", "900000", minus).as_deref(),
            Some("900,000")
        );
        assert_eq!(
            typed_amount_print("frm1801v2018:sched1Fmv_3", "1500000", minus).as_deref(),
            Some("1,500,000.00")
        );
    }

    fn filled(sample_name: &str) -> (FilledSheet, Vec<crate::FlowStrip>) {
        let sample = bir_sheet_test_fixtures::print_map_samples()
            .into_iter()
            .find(|sample| sample.sample == sample_name)
            .unwrap_or_else(|| panic!("sample {sample_name}"));
        let sheet = crate::embedded_sheet(sample.slug).expect("embedded sheet");
        let filled = crate::fill_sheet(&sheet, &sample.fields).expect("filled sheet");
        let strips = crate::band_continuation::continuation_flow_strips(
            &sheet,
            &sample.fields,
            &[],
            612.0,
            936.0,
        )
        .expect("continuation strips");
        (filled, strips)
    }

    fn printed<'a>(cells: impl Iterator<Item = &'a FilledCell>, id: &str) -> (String, TextAlign) {
        let cell = cells
            .filter(|cell| cell.cell.id == id || cell.cell.id.ends_with(&format!("_{id}")))
            .find(|cell| !cell.runs.is_empty())
            .unwrap_or_else(|| panic!("no printed cell {id}"));
        let [run] = cell.runs.as_slice() else {
            panic!("{id} prints {} runs", cell.runs.len());
        };
        (run.text.text.clone(), run.text.align)
    }

    fn page_cells(filled: &FilledSheet) -> impl Iterator<Item = &FilledCell> {
        filled
            .papers
            .iter()
            .flat_map(|paper| &paper.pages)
            .flat_map(|page| &page.cells)
    }

    #[test]
    fn typed_market_values_print_like_the_amounts_beside_them() {
        let right = TextAlign::Right;
        // 1801 Schedule 1: fair market value per TD and zonal value, on the
        // form's page and on its continuation sheet.
        let (form, strips) = filled("1801-09152025");
        assert_eq!(
            printed(page_cells(&form), "p2c115"),
            ("1,000,000.00".into(), right)
        );
        assert_eq!(
            printed(page_cells(&form), "p2c116"),
            ("1,200,000.00".into(), right)
        );
        let continued = || strips.iter().flat_map(|strip| &strip.cells);
        assert_eq!(
            printed(continued(), "p2c115"),
            ("1,500,000.00".into(), right)
        );
        assert_eq!(
            printed(continued(), "p2c116"),
            ("1,750,000.50".into(), right)
        );
        // 1800 Schedule B: the same two columns.
        let (form, _) = filled("1800-03102025");
        assert_eq!(
            printed(page_cells(&form), "p2c179"),
            ("900,000.00".into(), right)
        );
        assert_eq!(
            printed(page_cells(&form), "p2c180"),
            ("1,200,000.00".into(), right)
        );
    }

    #[test]
    fn a_typed_number_in_a_column_of_amounts_prints_like_them() {
        let right = TextAlign::Right;
        // 1702MX, a whole-peso form: Schedule 5 and Schedule 2 item 16.
        let (form, _) = filled("1702MX-0625-fiscal");
        assert_eq!(
            printed(page_cells(&form), "p3c51"),
            ("900,000".into(), right)
        );
        let (form, _) = filled("1702MX-1225-sched6");
        assert_eq!(
            printed(page_cells(&form), "p2c163"),
            ("1,000".into(), right)
        );
        // 2200AN: a count of units is no peso amount. It prints as typed,
        // on the side of the amounts of its row, in the fixed rows as in the
        // "Others (specify)" row.
        let (form, _) = filled("2200AN-06302025");
        for (cell, units) in [
            ("p2c24", "2"),
            ("p2c72", "1"),
            ("p2c73", "3"),
            ("p2c226", "10"),
            ("p2c249", "1"),
        ] {
            assert_eq!(
                printed(page_cells(&form), cell),
                (units.into(), right),
                "{cell}"
            );
        }
        // 1702MX: a year beside whole-peso amounts stays a year.
        let (form, _) = filled("1702MX-0625-fiscal");
        assert_eq!(
            printed(page_cells(&form), "p4c84"),
            ("2025".into(), TextAlign::Left)
        );
    }

    /// Every sample page: in a column where a peso amount prints on the right
    /// (one with centavos, or any figure of a whole-peso form), no typed
    /// number stays on the left, and beside grouped amounts none prints four
    /// or more digits without separators.
    #[test]
    fn no_typed_number_stands_apart_in_a_column_of_amounts() {
        let mut problems = Vec::new();
        for sample in bir_sheet_test_fixtures::print_map_samples() {
            let sheet = crate::embedded_sheet(sample.slug).expect("embedded sheet");
            let filled = crate::fill_sheet(&sheet, &sample.fields).expect("filled sheet");
            for (page_index, page) in filled
                .papers
                .iter()
                .flat_map(|paper| &paper.pages)
                .enumerate()
            {
                let column = |cell: &FilledCell| {
                    (
                        (cell.cell.x * 2.0).round() as i64,
                        (cell.cell.w * 2.0).round() as i64,
                    )
                };
                let single = |cell: &'_ FilledCell| match cell.runs.as_slice() {
                    [run] if run.slot_index.is_none() => {
                        Some((run.text.text.clone(), run.text.align))
                    }
                    _ => None,
                };
                let mut right_columns = BTreeSet::new();
                let mut grouped_columns = BTreeSet::new();
                for cell in &page.cells {
                    let Some((text, align)) = single(cell) else {
                        continue;
                    };
                    let amount = super::is_formatted_money_amount(&text)
                        || (super::is_formatted_whole_peso_amount(&text)
                            && super::is_whole_peso_writer_key(&cell.cell.writer_key));
                    if align == TextAlign::Right && amount {
                        right_columns.insert(column(cell));
                        if text.contains(',') {
                            grouped_columns.insert(column(cell));
                        }
                    }
                }
                let mut by_column: BTreeMap<(i64, i64), Vec<String>> = BTreeMap::new();
                for cell in &page.cells {
                    let Some((text, align)) = single(cell) else {
                        continue;
                    };
                    let key = cell.cell.writer_key.as_str();
                    let Some((_, whole, _)) = bare_number(&text) else {
                        continue;
                    };
                    if align == TextAlign::Center
                        || super::is_identifier_cell(key, None)
                        || super::is_quantity_typed_key(key)
                    {
                        continue;
                    }
                    let on_left =
                        align != TextAlign::Right && right_columns.contains(&column(cell));
                    let ungrouped = whole.len() > 3 && grouped_columns.contains(&column(cell));
                    if on_left || ungrouped {
                        by_column
                            .entry(column(cell))
                            .or_default()
                            .push(format!("{} {text:?} {align:?}", cell.cell.id));
                    }
                }
                for cells in by_column.values() {
                    problems.push(format!(
                        "{} p{}: {}",
                        sample.sample,
                        page_index + 1,
                        cells.join(", ")
                    ));
                }
            }
        }
        assert!(
            problems.is_empty(),
            "{} columns with a typed number standing apart:\n{}",
            problems.len(),
            problems.join("\n")
        );
    }

    /// A count as printed: its cell, its text and its side.
    type Count<'a> = (&'a str, &'a str, TextAlign);

    /// Every sample page: the counts typed in one table column (whole numbers
    /// without sign, separators or decimals) print on one side.
    #[test]
    fn the_counts_of_one_column_print_on_one_side() {
        let mut problems = Vec::new();
        for sample in bir_sheet_test_fixtures::print_map_samples() {
            let sheet = crate::embedded_sheet(sample.slug).expect("embedded sheet");
            let filled = crate::fill_sheet(&sheet, &sample.fields).expect("filled sheet");
            for (page_index, page) in filled
                .papers
                .iter()
                .flat_map(|paper| &paper.pages)
                .enumerate()
            {
                let mut by_column: BTreeMap<(i64, i64), Vec<Count<'_>>> = BTreeMap::new();
                for cell in &page.cells {
                    let [run] = cell.runs.as_slice() else {
                        continue;
                    };
                    let count = bare_number(&run.text.text)
                        .is_some_and(|(negative, _, cents)| !negative && cents.is_empty());
                    if !count
                        || run.slot_index.is_some()
                        || !cell.cell.comb_slots.is_empty()
                        || run.text.align == TextAlign::Center
                        || super::is_identifier_cell(&cell.cell.writer_key, None)
                    {
                        continue;
                    }
                    by_column
                        .entry((
                            (cell.cell.x * 2.0).round() as i64,
                            (cell.cell.w * 2.0).round() as i64,
                        ))
                        .or_default()
                        .push((&cell.cell.id, &run.text.text, run.text.align));
                }
                for counts in by_column.values() {
                    if counts.iter().any(|count| count.2 != counts[0].2) {
                        problems.push(format!("{} p{}: {counts:?}", sample.sample, page_index + 1));
                    }
                }
            }
        }
        assert!(
            problems.is_empty(),
            "{} columns with counts on both sides:\n{}",
            problems.len(),
            problems.join("\n")
        );
    }
}

#[cfg(test)]
mod writing_line_row_tests {
    //! A value typed on a writing line after a row number prints on the
    //! baseline of the other values of its table row.
    use std::collections::BTreeMap;

    use super::{PageMarks, cell_on_row_baseline, one_line_input};
    use crate::model::{CellData, FilledSheet, FormPageData, RuleData, baseline_y_for_middle};
    use crate::{Op, TextAnchor, TextOp, embedded_sheet, embedded_slugs, fill_sheet, layout};

    /// The 2200M "Others (specify)" names of Schedule 1, both tables.
    const NAMES_2200M: [&str; 4] = ["p2c100", "p2c108", "p2c197", "p2c204"];

    /// The printed baseline and type size of every cell that prints one run.
    fn baselines(filled: &FilledSheet) -> BTreeMap<String, (f64, f64)> {
        let pages = layout(filled).expect("layout");
        let texts: Vec<&TextOp> = pages
            .iter()
            .flat_map(|page| &page.ops)
            .filter_map(|op| match op {
                Op::Text(text) => Some(text),
                _ => None,
            })
            .collect();
        let mut found = BTreeMap::new();
        let cells = filled
            .papers
            .iter()
            .flat_map(|paper| &paper.pages)
            .flat_map(|page| &page.cells);
        for cell in cells {
            let [run] = cell.runs.as_slice() else {
                continue;
            };
            let value = &run.text;
            let mut printed = texts.iter().filter(|op| {
                op.text == value.text
                    && op.box_x == value.x
                    && op.box_y == value.y
                    && op.w == value.w
                    && op.h == value.h
            });
            let (Some(op), None) = (printed.next(), printed.next()) else {
                continue;
            };
            let baseline = match op.anchor {
                TextAnchor::Middle => baseline_y_for_middle(&op.face, op.size, op.anchor_y),
                _ => op.anchor_y,
            };
            found.insert(cell.cell.id.clone(), (baseline, op.size));
        }
        found
    }

    fn writing_line(page: &FormPageData, cell: &CellData) -> Option<f64> {
        PageMarks::of(page).writing_line(cell)
    }

    fn on_row_baseline(page: &FormPageData, cell: &CellData) -> CellData {
        cell_on_row_baseline(page, &PageMarks::of(page), cell.clone())
    }

    /// The other one-line boxes of the cell's table row.
    fn beside<'a>(
        page: &'a FormPageData,
        cell: &'a CellData,
    ) -> impl Iterator<Item = &'a CellData> {
        let half_points = |value: f64| (value * 2.0).round() as i64;
        page.cells.iter().filter(move |peer| {
            peer.id != cell.id
                && half_points(peer.y) == half_points(cell.y)
                && half_points(peer.h) == half_points(cell.h)
                && writing_line(page, peer).is_none()
                && one_line_input(peer).is_some()
        })
    }

    #[test]
    fn a_value_on_a_writing_line_prints_on_the_baseline_of_its_row() {
        let mut compared = 0_usize;
        let mut failures = Vec::new();
        for sample in bir_sheet_test_fixtures::print_map_samples() {
            let sheet = embedded_sheet(sample.slug).expect("embedded sheet");
            let pages = || sheet.papers.iter().flat_map(|paper| &paper.pages);
            let on_a_line = |page: &FormPageData, cell: &CellData| {
                writing_line(page, cell).is_some() && beside(page, cell).next().is_some()
            };
            if !pages().any(|page| page.cells.iter().any(|cell| on_a_line(page, cell))) {
                continue;
            }
            let filled = fill_sheet(&sheet, &sample.fields).expect("sample fill");
            let printed = baselines(&filled);
            // A text on several lines stands around its row's baseline.
            let several: std::collections::BTreeSet<&str> = filled
                .papers
                .iter()
                .flat_map(|paper| &paper.pages)
                .flat_map(|page| &page.cells)
                .filter(|cell| cell.runs.iter().any(|run| run.text.text.contains('\n')))
                .map(|cell| cell.cell.id.as_str())
                .collect();
            for page in pages() {
                for cell in &page.cells {
                    if !on_a_line(page, cell) || several.contains(cell.id.as_str()) {
                        continue;
                    }
                    let Some(&(baseline, size)) = printed.get(&cell.id) else {
                        continue;
                    };
                    for peer in beside(page, cell) {
                        let Some(&(row_baseline, row_size)) = printed.get(&peer.id) else {
                            continue;
                        };
                        if (row_size - size).abs() > 0.05 {
                            continue;
                        }
                        compared += 1;
                        if (row_baseline - baseline).abs() > 0.01 {
                            failures.push(format!(
                                "{} {}: baseline {baseline:.2}, {} beside it {row_baseline:.2}",
                                sample.sample, cell.id, peer.id
                            ));
                        }
                    }
                }
            }
        }
        assert!(
            failures.is_empty(),
            "{} values on a writing line stand off their row's baseline:\n{}",
            failures.len(),
            failures.join("\n")
        );
        assert_eq!(compared, 14, "values compared with one beside them");
    }

    #[test]
    fn the_2200m_names_print_on_their_rows_baseline_above_their_writing_lines() {
        let sheet = embedded_sheet("2200m-2018").expect("embedded sheet");
        let sample = bir_sheet_test_fixtures::print_map_samples()
            .into_iter()
            .find(|sample| sample.slug == "2200m-2018")
            .expect("a 2200M sample");
        let mut fields = sample.fields.clone();
        let pages = || sheet.papers.iter().flat_map(|paper| &paper.pages);
        for page in pages() {
            for cell in page
                .cells
                .iter()
                .filter(|cell| NAMES_2200M.contains(&cell.id.as_str()))
            {
                fields.insert(cell.writer_key.clone(), "MARL".to_string());
                for peer in beside(page, cell).filter(|peer| !peer.writer_key.is_empty()) {
                    fields.insert(peer.writer_key.clone(), "1.00".to_string());
                }
            }
        }
        let printed = baselines(&fill_sheet(&sheet, &fields).expect("fill"));
        // The rows the sample adds to a table move the rows below them.
        let grown =
            crate::grow::grow_sheet(&sheet, &fields).map_or(sheet.clone(), |grown| grown.data);
        let pages = || grown.papers.iter().flat_map(|paper| &paper.pages);
        let mut rows = 0_usize;
        for page in pages() {
            for cell in page
                .cells
                .iter()
                .filter(|cell| NAMES_2200M.contains(&cell.id.as_str()))
            {
                let (baseline, size) = printed[&cell.id];
                let line_top = writing_line(page, cell).expect("a writing line");
                assert!(baseline < line_top, "{}: {baseline} on {line_top}", cell.id);
                let row: Vec<f64> = beside(page, cell)
                    .filter_map(|peer| printed.get(&peer.id))
                    .filter(|(_, row_size)| (row_size - size).abs() <= 0.05)
                    .map(|(row_baseline, _)| *row_baseline)
                    .collect();
                assert!(
                    row.len() >= 2,
                    "{}: {} values beside it",
                    cell.id,
                    row.len()
                );
                for row_baseline in row {
                    assert!(
                        (row_baseline - baseline).abs() <= 0.01,
                        "{}: baseline {baseline}, its row {row_baseline}",
                        cell.id
                    );
                }
                rows += 1;
            }
        }
        assert_eq!(rows, NAMES_2200M.len());
    }

    #[test]
    fn the_cells_that_take_their_rows_place_are_the_2200m_names() {
        let mut moved = Vec::new();
        for slug in embedded_slugs() {
            let sheet = embedded_sheet(slug).expect("embedded sheet");
            for page in sheet.papers.iter().flat_map(|paper| &paper.pages) {
                for cell in &page.cells {
                    if on_row_baseline(page, cell) != *cell {
                        moved.push(format!("{slug} {}", cell.id));
                    }
                }
            }
        }
        let names: Vec<String> = NAMES_2200M
            .iter()
            .map(|id| format!("2200m-2018 {id}"))
            .collect();
        assert_eq!(moved, names);
    }

    #[test]
    fn a_value_whose_rows_baseline_would_reach_its_writing_line_stays() {
        let sheet = embedded_sheet("2200m-2018").expect("embedded sheet");
        let (page, cell) = sheet
            .papers
            .iter()
            .flat_map(|paper| &paper.pages)
            .find_map(|page| {
                let cell = page.cells.iter().find(|cell| cell.id == "p2c108")?;
                Some((page, cell))
            })
            .expect("2200M p2c108");
        let line_top = writing_line(page, cell).expect("a writing line");
        let mut raised = page.clone();
        for rule in &mut raised.rules {
            if let RuleData::Rect(rect) = rule
                && rect.y == line_top
            {
                rect.y -= 1.0;
            }
        }
        assert!(on_row_baseline(page, cell) != *cell);
        assert!(on_row_baseline(&raised, cell) == *cell);
    }
}

#[cfg(test)]
mod row_number_tests {
    //! A value typed after a row number the form prints in the same box
    //! starts one word space after the number.
    use std::collections::BTreeMap;

    use super::*;

    /// Where the digits-only captions on `cell`'s row inside `cell` end.
    fn row_number_ends(captions: &[TextData], cell: &CellData) -> Vec<f64> {
        captions
            .iter()
            .filter(|caption| {
                let baseline = caption.anchor_y + caption.transform[5];
                let number = caption.text.trim();
                !number.is_empty()
                    && number.bytes().all(|byte| byte.is_ascii_digit())
                    && (cell.x - 0.5..cell.x + cell.w).contains(&(caption.x + caption.transform[4]))
                    && (cell.y..=cell.y + cell.h).contains(&baseline)
            })
            .map(|caption| {
                let measure = TextMeasure {
                    face: Face::of_name(&caption.face),
                    word_spacing_pt: caption.word_spacing,
                    letter_spacing_pt: caption.letter_spacing,
                };
                caption.x
                    + caption.transform[4]
                    + measure.width(caption.text.trim_end(), caption.size)
            })
            .collect()
    }

    #[test]
    fn a_typed_description_starts_a_word_space_after_its_row_number() {
        const ROWS: [(&str, &str); 4] = [
            ("frm1702MX:txtPg6Sc6I1description", "p3c187"),
            ("frm1702MX:txtPg6Sc6I2description", "p3c193"),
            ("frm1702MX:txtPg6Sc6I3description", "p3c199"),
            ("frm1702MX:txtPg3Sc6I4description", "p3c205"),
        ];
        let sheet = crate::embedded_sheet("1702mx-2018c").expect("embedded sheet");
        let fields: BTreeMap<String, String> = ROWS
            .iter()
            .map(|(key, _)| (key.to_string(), "FRINGE BENEFITS".to_string()))
            .collect();
        let filled = crate::fill_sheet(&sheet, &fields).expect("filled sheet");
        for (_, cell_id) in ROWS {
            let (page, cell) = filled
                .papers
                .iter()
                .flat_map(|paper| &paper.pages)
                .find_map(|page| {
                    let cell = page.cells.iter().find(|cell| cell.cell.id == cell_id)?;
                    Some((page, cell))
                })
                .expect("the cell's page");
            let [run] = cell.runs.as_slice() else {
                panic!("{cell_id} prints one run, not {}", cell.runs.len());
            };
            assert_eq!(run.text.text, "FRINGE BENEFITS");
            assert_eq!(run.text.align, TextAlign::Left);
            let ends = row_number_ends(&page.captions, &cell.cell);
            let [number_end] = ends.as_slice() else {
                panic!("{cell_id} holds one row number, not {}", ends.len());
            };
            let word_space = Face::Arimo.char_ems(' ') * run.text.size;
            let gap = run.text.x - number_end;
            assert!(
                (gap - word_space).abs() < 0.01,
                "{cell_id}: the description starts {gap:.2} pt after its row number, a word space is {word_space:.2} pt"
            );
        }
    }

    #[test]
    fn every_value_box_that_starts_at_a_row_number_stands_clear_of_it() {
        let mut cleared: BTreeMap<&str, usize> = BTreeMap::new();
        for slug in crate::embedded_slugs() {
            let sheet = crate::embedded_sheet(slug).expect("embedded sheet");
            for page in sheet.papers.iter().flat_map(|paper| &paper.pages) {
                for cell in &page.cells {
                    let clear = cell_clear_of_row_number(&page.captions, cell);
                    let ([before], [after]) = (cell.inputs.as_slice(), clear.inputs.as_slice())
                    else {
                        assert_eq!(&clear, cell, "{slug} {}", cell.id);
                        continue;
                    };
                    if before == after {
                        continue;
                    }
                    *cleared.entry(slug).or_default() += 1;
                    assert_eq!(before.inset[..3], after.inset[..3], "{slug} {}", cell.id);
                    let word_space =
                        Face::of_name(&after.style.face).char_ems(' ') * after.style.size;
                    let start = cell.x + after.inset[3];
                    let nearest = row_number_ends(&page.captions, cell)
                        .into_iter()
                        .filter(|end| *end <= start)
                        .fold(f64::NEG_INFINITY, f64::max);
                    assert!(
                        (start - nearest - word_space).abs() < 0.01,
                        "{slug} {}: the value starts {:.2} pt after its row number",
                        cell.id,
                        start - nearest
                    );
                    assert!(
                        after.inset[3] - before.inset[3] <= word_space + ROW_NUMBER_OVERLAP_PT,
                        "{slug} {}: the value moved {:.2} pt",
                        cell.id,
                        after.inset[3] - before.inset[3]
                    );
                }
            }
        }
        assert_eq!(
            cleared,
            BTreeMap::from([
                ("1600-pt-2018", 5),
                ("1600-vt-2018", 5),
                ("1702mx-2018c", 4)
            ]),
            "the boxes that start where a row number ends"
        );
    }
}

#[cfg(test)]
mod divided_box_tests {
    //! A plain box the form divides with tick marks holds one character in
    //! each division: through the print-map samples each character prints in
    //! the middle of its division.
    use std::collections::BTreeSet;

    use crate::comb_marks::{character_middle, vertical_marks};

    /// The divided boxes of the committed forms.
    const BOXES: [(&str, &[&str]); 2] = [
        (
            "1600wp-2010",
            &["p1c62", "p1c63", "p1c64", "p1c65", "p1c66", "p1c67"],
        ),
        ("2550m-2007", &["p1c3", "p1c130", "p1c21"]),
    ];
    /// The most the middle of a character may stand from the middle of its
    /// division, in points on paper.
    const OFF_DIVISION_PT: f64 = 0.3;

    #[test]
    fn each_character_of_a_divided_box_prints_in_the_middle_of_its_division() {
        let mut seen: BTreeSet<(&str, &str)> = BTreeSet::new();
        let mut failures = Vec::new();
        for sample in bir_sheet_test_fixtures::print_map_samples() {
            let Some((slug, boxes)) = BOXES.iter().find(|(slug, _)| *slug == sample.slug) else {
                continue;
            };
            let sheet = crate::embedded_sheet(sample.slug).expect("embedded sheet");
            let filled = crate::fill_sheet(&sheet, &sample.fields).expect("sample fill");
            for page in filled.papers.iter().flat_map(|paper| &paper.pages) {
                let marks = vertical_marks(&page.rules);
                for cell in &page.cells {
                    let Some(id) = boxes.iter().find(|id| **id == cell.cell.id) else {
                        continue;
                    };
                    let (top, bottom) = (cell.cell.y, cell.cell.y + cell.cell.h);
                    let beside: Vec<_> = marks
                        .iter()
                        .filter(|mark| mark[3].min(bottom) - mark[2].max(top) > 1.0)
                        .collect();
                    for run in &cell.runs {
                        if run.text.text.trim().is_empty() || run.text.text.chars().count() != 1 {
                            continue;
                        }
                        // The division: between the marks on either side of
                        // the middle of the character's box.
                        let middle = run.text.x + run.text.w / 2.0;
                        let left = beside
                            .iter()
                            .filter(|mark| f64::midpoint(mark[0], mark[1]) <= middle)
                            .map(|mark| mark[1])
                            .fold(f64::NEG_INFINITY, f64::max);
                        let right = beside
                            .iter()
                            .filter(|mark| f64::midpoint(mark[0], mark[1]) >= middle)
                            .map(|mark| mark[0])
                            .fold(f64::INFINITY, f64::min);
                        assert!(
                            left.is_finite() && right.is_finite(),
                            "{} {id}: the form draws a mark on either side of {:?}",
                            sample.sample,
                            run.text.text
                        );
                        seen.insert((*slug, *id));
                        let off = (character_middle(&run.text) - f64::midpoint(left, right))
                            * page.transform[0];
                        if off.abs() > OFF_DIVISION_PT {
                            failures.push(format!(
                                "{} {id} {:?}: {off:+.2} pt",
                                sample.sample, run.text.text
                            ));
                        }
                    }
                }
            }
        }
        assert!(
            failures.is_empty(),
            "{} characters print off the middle of their division:\n{}",
            failures.len(),
            failures.join("\n")
        );
        let boxes: BTreeSet<(&str, &str)> = BOXES
            .iter()
            .flat_map(|(slug, ids)| ids.iter().map(move |id| (*slug, *id)))
            .collect();
        assert_eq!(seen, boxes, "the divided boxes a sample fills");
    }
}

#[cfg(test)]
mod typed_number_side_tests {
    //! A typed plain number stands where the numbers around it stand: as the
    //! figures the form itself prints in its column, or else on the side of
    //! the amounts of its table row.
    use std::collections::BTreeSet;

    use super::{
        bare_number, figure_side, in_one_column, is_formatted_money_amount,
        is_formatted_numeric_quantity, is_formatted_whole_peso_amount, is_identifier_cell,
        is_quantity_typed_key, is_whole_peso_writer_key, names_no_quantity,
    };
    use crate::model::CellData;
    use crate::{FilledCell, TextAlign};

    /// A typed number as printed: its sample, cell, text and side.
    type Printed = (String, String, String, String);

    /// A typed number off the right: its cell, text, side and field name.
    type Apart = (String, String, String, String);

    /// The typed numbers that stay on the left beside the amounts of their
    /// row, because the name of their field says they are no quantity:
    /// sequence numbers and the years of a schedule.
    const IDENTIFIERS: &[(&str, &str, &str)] = &[
        ("1600WP-06152025", "p1c94", "1"),
        ("1600WP-06152025", "p1c102", "2"),
        ("1701-122025-joint", "p4c17", "2023"),
        ("1702MX-0625-fiscal", "p4c84", "2025"),
        ("1702MX-1225", "p4c16", "2022"),
        ("1702MX-1225-sched6", "p4c16", "2022"),
    ];

    /// Every typed number that stands in a column where the form prints its
    /// own figures off the right: the typed rates of the excise forms, all
    /// centred under the form's centred rates.
    const RATES: &[(&str, &str, &str, &str)] = &[
        ("2200A-03142025", "p3c99", "5.5", "Center"),
        ("2200M-03132025", "p2c106", "4.00", "Center"),
        ("2200M-03132025", "p2c114+1-3", "4.00", "Center"),
        ("2200M-03132025", "p2c114+1-4", "4.00", "Center"),
        ("2200M-03132025", "p2c114+1-5", "4.00", "Center"),
        ("2200M-03132025", "p2c114+1-6", "4.00", "Center"),
        ("2200M-03132025", "p2c200", "2.50", "Center"),
        ("2200M-03142025", "p2c106", "4.00", "Center"),
        ("2200M-03142025", "p2c200", "2.50", "Center"),
        ("2200P-03132025", "p2c379", "2.50", "Center"),
        ("2200P-03132025", "p2c393", "3.00", "Center"),
        ("2200P-03132025", "p2c393+0-1", "2.80", "Center"),
        ("2200P-03132025", "p2c393+0-2", "2.90", "Center"),
        ("2200P-03132025", "p2c393+0-3", "3.00", "Center"),
        ("2200P-03132025", "p2c393+0-4", "3.10", "Center"),
        ("2200P-03142025", "p2c379", "2.50", "Center"),
        ("2200S-06292025", "p2c103", "3.50", "Center"),
        ("2200S-06292025", "p2c110", "1.25", "Center"),
        ("2200S-06292025", "p2c110+0-1", "2.25", "Center"),
        ("2200S-06292025", "p2c110+0-2", "3.25", "Center"),
        ("2200S-06292025", "p2c110+0-3", "4.25", "Center"),
        ("2200S-06302025", "p2c103", "3.50", "Center"),
        ("2200T-03142025", "p3c135", "5.00", "Center"),
    ];

    /// The one plain value a cell prints: its text and side.
    fn plain(cell: &FilledCell) -> Option<(&str, TextAlign)> {
        let [run] = cell.runs.as_slice() else {
            return None;
        };
        let text = run.text.text.trim();
        (run.slot_index.is_none()
            && cell.cell.comb.is_none()
            && cell.cell.comb_slots.is_empty()
            && !text.is_empty())
        .then_some((text, run.text.align))
    }

    fn one_row(first: &CellData, second: &CellData) -> bool {
        let half_points = |value: f64| (value * 2.0).round() as i64;
        first.id != second.id
            && half_points(first.y) == half_points(second.y)
            && half_points(first.h) == half_points(second.h)
    }

    /// The typed numbers of `cells` (one page, or one continuation sheet)
    /// that stand beside a peso amount on the right of their table row:
    /// how many there are, those on another side as (cell, text, side, key),
    /// split in those a name keeps there and the others.
    ///
    /// `named_only`: on an extra sheet a column stands as one, by its
    /// heading and its field, so only a field that names a quantity counts
    /// there (a certificate number stays where the form's page writes it).
    fn beside_amounts(cells: &[FilledCell], named_only: bool) -> (usize, Vec<Apart>, Vec<Apart>) {
        let (mut count, mut kept, mut apart) = (0, Vec::new(), Vec::new());
        for cell in cells {
            let Some((text, side)) = plain(cell) else {
                continue;
            };
            let key = cell.cell.writer_key.as_str();
            if bare_number(text).is_none()
                || is_identifier_cell(key, None)
                || side == TextAlign::Center
                || (named_only && !is_quantity_typed_key(key))
            {
                continue;
            }
            // A peso amount on the right: with centavos, or in whole pesos on
            // a whole-peso form.
            let beside_an_amount = cells.iter().any(|peer| {
                let peer_key = peer.cell.writer_key.as_str();
                one_row(&peer.cell, &cell.cell)
                    && !is_identifier_cell(peer_key, None)
                    && plain(peer).is_some_and(|(amount, side)| {
                        side == TextAlign::Right
                            && (is_formatted_money_amount(amount)
                                || (is_formatted_whole_peso_amount(amount)
                                    && is_whole_peso_writer_key(peer_key)))
                    })
            });
            if !beside_an_amount {
                continue;
            }
            count += 1;
            if side != TextAlign::Right {
                let found = (
                    cell.cell.id.clone(),
                    text.to_string(),
                    format!("{side:?}"),
                    key.to_string(),
                );
                if names_no_quantity(key) {
                    kept.push(found);
                } else {
                    apart.push(found);
                }
            }
        }
        (count, kept, apart)
    }

    #[test]
    fn a_typed_quantity_stands_on_the_side_of_the_amounts_of_its_row() {
        let mut problems = Vec::new();
        let mut kept: BTreeSet<(String, String, String)> = BTreeSet::new();
        let mut beside = 0_usize;
        for sample in bir_sheet_test_fixtures::print_map_samples() {
            let sheet = crate::embedded_sheet(sample.slug).expect("embedded sheet");
            let filled = crate::fill_sheet(&sheet, &sample.fields).expect("filled sheet");
            let strips = crate::band_continuation::continuation_flow_strips(
                &sheet,
                &sample.fields,
                &[],
                612.0,
                936.0,
            )
            .expect("continuation strips");
            let pages = filled
                .papers
                .iter()
                .flat_map(|paper| &paper.pages)
                .map(|page| ("", false, page.cells.as_slice()));
            let sheets = strips
                .iter()
                .map(|strip| (" (extra sheet)", true, strip.cells.as_slice()));
            for (place, named_only, cells) in pages.chain(sheets) {
                let (count, named, apart) = beside_amounts(cells, named_only);
                beside += count;
                for (cell, text, _, _) in named {
                    kept.insert((format!("{}{place}", sample.sample), cell, text));
                }
                for (cell, text, side, key) in apart {
                    problems.push(format!(
                        "{}{place} {cell} {text:?} {side} ({key})",
                        sample.sample
                    ));
                }
            }
        }
        assert!(
            problems.is_empty(),
            "{} typed quantities stand apart from the amounts of their row:\n{}",
            problems.len(),
            problems.join("\n")
        );
        assert!(beside > 1000, "{beside} typed numbers beside amounts");
        let named: BTreeSet<(String, String, String)> = IDENTIFIERS
            .iter()
            .map(|(sample, cell, text)| ((*sample).into(), (*cell).into(), (*text).into()))
            .collect();
        assert_eq!(
            kept, named,
            "the identifiers that stay on the left beside amounts"
        );
    }

    #[test]
    fn a_typed_number_stands_as_the_figures_the_form_prints_in_its_column() {
        let mut problems = Vec::new();
        let mut off_the_right: BTreeSet<Printed> = BTreeSet::new();
        let mut on_the_right = 0_usize;
        for sample in bir_sheet_test_fixtures::print_map_samples() {
            let sheet = crate::embedded_sheet(sample.slug).expect("embedded sheet");
            let filled = crate::fill_sheet(&sheet, &sample.fields).expect("filled sheet");
            for page in filled.papers.iter().flat_map(|paper| &paper.pages) {
                for cell in &page.cells {
                    let Some((text, side)) = plain(cell) else {
                        continue;
                    };
                    let key = cell.cell.writer_key.as_str();
                    if !is_formatted_numeric_quantity(text) || is_identifier_cell(key, None) {
                        continue;
                    }
                    let boxes: Vec<&CellData> = page
                        .cells
                        .iter()
                        .map(|peer| &peer.cell)
                        .filter(|peer| {
                            peer.writer_key.is_empty() && in_one_column(peer, &cell.cell)
                        })
                        .collect();
                    let Some(stands) = figure_side(&boxes, &page.captions) else {
                        continue;
                    };
                    if side != stands {
                        problems.push(format!(
                            "{} {} {text:?} {side:?}, the form's figures {stands:?} ({key})",
                            sample.sample, cell.cell.id
                        ));
                    }
                    if stands == TextAlign::Right {
                        on_the_right += 1;
                    } else {
                        off_the_right.insert((
                            sample.sample.to_string(),
                            cell.cell.id.clone(),
                            text.into(),
                            format!("{stands:?}"),
                        ));
                    }
                }
            }
        }
        assert!(
            problems.is_empty(),
            "{} typed numbers stand apart from the figures the form prints in their column:\n{}",
            problems.len(),
            problems.join("\n")
        );
        assert!(on_the_right > 0, "typed amounts under figures on the right");
        let named: BTreeSet<Printed> = RATES
            .iter()
            .map(|(sample, cell, text, side)| {
                (
                    (*sample).into(),
                    (*cell).into(),
                    (*text).into(),
                    (*side).into(),
                )
            })
            .collect();
        assert_eq!(off_the_right, named, "the typed rates and their sides");
    }
}

#[cfg(test)]
mod one_line_tests {
    //! What the short look before a pass says of a text holds in the pass.
    use super::*;

    /// A text of `letters`: one wide word, words, a number, a number with
    /// hyphens, and one with a mark no amount has.
    const KINDS: [fn(usize) -> String; 5] = [
        |letters| "W".repeat(letters),
        |letters| "WAY ".chars().cycle().take(letters).collect(),
        |letters| "8".repeat(letters),
        |letters| "88-".chars().cycle().take(letters).collect(),
        |letters| "8/".chars().cycle().take(letters).collect(),
    ];
    const LETTERS_MAX: usize = 255;

    /// Every key that puts a text in a box of `sheet`, with the longest text
    /// of a kind that passes the look in all of its boxes.
    fn longest_passed(sheet: &SheetData, kind: fn(usize) -> String) -> BTreeMap<String, String> {
        let pages = sheet.papers.iter().flat_map(|paper| &paper.pages);
        let mut fields: BTreeMap<String, String> = pages
            .flat_map(|page| &page.cells)
            .flat_map(|cell| {
                inputs_of(cell)
                    .map(|input| input.name.clone())
                    .chain([cell.writer_key.clone()])
            })
            .chain(sheet.writer_cells.joins.iter().flat_map(|join| {
                // The whole comb, and an item over its first boxes.
                let key = &join.writer_key;
                [key.clone(), format!("{key}@0-4")]
            }))
            .filter(|key| !key.is_empty())
            .map(|key| (key, "8".to_string()))
            .collect();
        let every = fields.clone();
        let mut boxes: BTreeMap<&str, Vec<BoxText>> = BTreeMap::new();
        for text in texts_in_boxes(sheet, &every) {
            boxes.entry(text.key).or_default().push(text);
        }
        for (key, texts) in boxes {
            let passes = |letters: usize| {
                let value = kind(letters);
                texts.iter().all(|text| {
                    let text = BoxText {
                        value: &value,
                        key: text.key,
                        column_key: text.column_key,
                        cell: text.cell,
                        caption: text.caption,
                        joined: text.joined,
                        part: text.part,
                    };
                    text.fits_one_line(sheet)
                })
            };
            // The first length that does not pass.
            let (mut low, mut high) = (1, LETTERS_MAX + 1);
            while low < high {
                let middle = (low + high) / 2;
                if passes(middle) {
                    low = middle + 1;
                } else {
                    high = middle;
                }
            }
            fields.insert(key.to_string(), kind(low - 1));
        }
        fields
    }

    /// The longest texts the look lets pass need no taller box: on the pages
    /// of every form, and in the rows added to every table that grows.
    #[test]
    fn a_text_that_passes_the_look_before_a_pass_needs_no_taller_box() {
        let (mut texts_seen, mut faults) = (0, Vec::new());
        for slug in crate::embedded_slugs() {
            let form = crate::embedded_sheet(slug).expect("sheet");
            let own = OwnPages::of(&form);
            let (rows, _) = crate::grow_tests::added_fields(&form, 3, &mut BTreeSet::new());
            let grown = crate::grow::grow_rows(&form, &rows, &crate::tall_rows::TallerCells::new());
            for sheet in [Some(&form), grown.as_ref().map(|grown| &grown.data)]
                .into_iter()
                .flatten()
            {
                for (number, kind) in KINDS.into_iter().enumerate() {
                    let fields = longest_passed(sheet, kind);
                    let taller = FillPass::over(sheet, &fields, &own)
                        .fill_values(&BTreeSet::new())
                        .taller;
                    let printed = rewritten_fields(sheet, &fields);
                    let texts = texts_in_boxes(sheet, &printed);
                    texts_seen += texts.len();
                    for cell in taller.keys() {
                        let mut in_it = texts.iter().filter(|text| text.cell.id == *cell);
                        if in_it.all(|text| text.fits_one_line(sheet)) {
                            faults.push(format!("{slug} {cell}, kind {number}"));
                        }
                    }
                }
            }
        }
        assert!(faults.is_empty(), "{}: {faults:#?}", faults.len());
        assert!(texts_seen > 100_000, "{texts_seen} texts");
    }
}
