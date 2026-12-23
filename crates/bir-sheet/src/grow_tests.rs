#![cfg(test)]
//! Added rows print inside their own table on the form's pages, never on an
//! additional sheet: every added row once, in order, in its table's columns;
//! a page the rows push onto carries the source page's header as "Page N-A".

use std::collections::{BTreeMap, BTreeSet};

use serde_json::Value;

use crate::added_rows::{AddedRows, added_rows_on_sheet};
use crate::continuation::{POPUP_SCHEDULES, PopupScheduleDef, discover_schedules};
use crate::grow::AddedKey;
use crate::model::{FilledSheet, FlowStripKind, RuleData, SheetData};

/// How a value prints: as written, or as its digits (an amount, a date, a
/// TIN), which its cells may group, punctuate or split.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Kind {
    Text,
    Digits,
}

/// One value of an added row, where the closing test looks for it.
#[derive(Debug)]
pub(crate) struct AddedValue {
    schedule: String,
    /// The key the value is written under.
    key: String,
    kind: Kind,
    /// The added row's place among its schedule's added rows.
    row: usize,
    column: usize,
    value: String,
    /// The `(x, w)` of every printed cell of the value's column, where the
    /// table's columns are known.
    column_cells: Vec<(f64, f64)>,
    /// The anchor row's value in the same column, where the fields fill it.
    anchor_value: Option<String>,
}

/// A column's kind: an amount or a date prints as its digits, any other
/// value as written.
fn kind_of(heading: &str, is_amount: bool) -> Kind {
    let heading = heading.to_ascii_lowercase();
    if is_amount || heading.contains("date") || heading.contains("month") {
        Kind::Digits
    } else {
        Kind::Text
    }
}

/// A date unique to its schedule, row and column: "MM/DD/YYYY", or
/// "MM/YYYY" for a month.
fn date_value(schedule: usize, row: usize, column: usize, month_only: bool) -> String {
    let k = row * 5 + column;
    let (month, day, year) = (k / 28 % 12 + 1, k % 28 + 1, 2026 - schedule);
    if month_only {
        format!("{:02}/{year}", k % 12 + 1)
    } else {
        format!("{month:02}/{day:02}/{year}")
    }
}

/// A text unique to its schedule, row and column, as long in a row past the
/// hundredth as in the others.
fn text_value(prefix: &str, schedule: usize, row: usize, column: usize) -> String {
    if row < 100 {
        format!("{prefix}{schedule}R{row:02}C{column}")
    } else {
        format!("{prefix}{schedule}{row}C{column}")
    }
}

/// The print key of every keyed cell of a sheet, by cell id.
fn cell_keys(data: &SheetData) -> BTreeMap<String, String> {
    let cells = &data.writer_cells;
    let mut keys = BTreeMap::new();
    for join in &cells.joins {
        for id in &join.html_ids {
            keys.insert(id.clone(), join.writer_key.clone());
        }
    }
    for join in &cells.money_joins {
        for money in &join.cells {
            keys.insert(money.peso_html_id.clone(), join.writer_key.clone());
        }
    }
    for page in data.papers.iter().flat_map(|paper| &paper.pages) {
        for cell in &page.cells {
            if !cell.writer_key.is_empty() {
                keys.insert(cell.id.clone(), cell.writer_key.clone());
            }
        }
    }
    keys
}

/// The `(x, w)` of every cell printing one of `printed`.
fn cells_of(
    data: &SheetData,
    keys: &BTreeMap<String, String>,
    printed: &BTreeSet<String>,
) -> Vec<(f64, f64)> {
    data.papers
        .iter()
        .flat_map(|paper| &paper.pages)
        .flat_map(|page| &page.cells)
        .filter(|cell| keys.get(&cell.id).is_some_and(|key| printed.contains(key)))
        .map(|cell| (cell.x, cell.w))
        .collect()
}

/// A registry schedule's mapped added rows, if its table is mapped.
fn mapped(slug: &str, definition: &PopupScheduleDef) -> Option<&'static AddedRows> {
    added_rows_on_sheet(slug).find(|rows| rows.heading == definition.heading)
}

/// The fields of a return with `extra` rows past every repeatable schedule's
/// printed rows, and the added rows' text values. Registry schedules whose
/// table is not mapped yet are named in `waiting`.
pub(crate) fn added_fields(
    data: &SheetData,
    extra: usize,
    waiting: &mut BTreeSet<String>,
) -> (BTreeMap<String, String>, Vec<AddedValue>) {
    let slug = data.slug.as_str();
    let keys = cell_keys(data);
    let parsed: Value = serde_json::to_value(&data.writer_cells).unwrap();
    let popups: Vec<&PopupScheduleDef> = POPUP_SCHEDULES
        .iter()
        .filter(|definition| definition.slug == slug)
        .collect();
    let mut fields = BTreeMap::new();
    let mut added = Vec::new();
    let captioned: BTreeSet<String> = crate::grow::captioned_tables(data)
        .into_iter()
        .map(|table| table.heading)
        .collect();
    for (index, spec) in discover_schedules(&parsed).iter().enumerate() {
        // The registry's and the mapped tables follow below.
        if !captioned.contains(&spec.heading) {
            continue;
        }
        let first = spec.columns.iter().map(|c| c.start_idx).min().unwrap_or(1);
        let last = spec.columns.iter().map(|c| c.end_idx).max().unwrap_or(1);
        for raw in first..=last + extra {
            let row = if first == 0 { raw + 1 } else { raw };
            for (column_index, column) in spec.columns.iter().enumerate() {
                if raw <= last && (raw < column.start_idx || raw > column.end_idx) {
                    continue;
                }
                let heading = column.heading.to_ascii_lowercase();
                let value = if column.stem == crate::continuation::SPLIT_RATE_STEM {
                    format!("{}.5", 70 + row)
                } else if column.is_amount {
                    format!("{}.00", 10_000 + index * 1000 + row * 17 + column_index)
                } else if heading.contains("month/s") || heading.contains("mm/yyyy") {
                    date_value(index, row, column_index, true)
                } else if heading.contains("date") || heading.contains("month") {
                    date_value(index, row, column_index, false)
                } else {
                    text_value("S", index, row, column_index)
                };
                let key = format!("{}{raw}", column.stem);
                fields.insert(key.clone(), value.clone());
                if raw <= last {
                    continue;
                }
                if column.stem == crate::continuation::SPLIT_RATE_STEM {
                    // The print map splits the rate over its two cells.
                    for (part, digits) in
                        [("whole", (70 + row).to_string()), ("tenths", "5".into())]
                    {
                        let anchor = format!("derived:rate{last}_{part}");
                        let key = format!("derived:rate{raw}_{part}");
                        fields.insert(key.clone(), digits.clone());
                        added.push(AddedValue {
                            schedule: spec.heading.clone(),
                            key,
                            kind: Kind::Digits,
                            row: raw - last,
                            column: 100 + column_index * 2 + usize::from(part == "tenths"),
                            value: digits,
                            column_cells: cells_of(data, &keys, &BTreeSet::from([anchor])),
                            anchor_value: None,
                        });
                    }
                } else {
                    let printed = (column.start_idx..=column.end_idx)
                        .map(|idx| format!("{}{idx}", column.stem))
                        .collect();
                    added.push(AddedValue {
                        schedule: spec.heading.clone(),
                        key,
                        kind: kind_of(&column.heading, column.is_amount),
                        row: raw - last,
                        column: column_index,
                        value,
                        column_cells: cells_of(data, &keys, &printed),
                        anchor_value: fields
                            .get(&format!("{}{}", column.stem, column.end_idx))
                            .cloned(),
                    });
                }
            }
        }
    }
    let printed = crate::grow::printed_keys(data);
    for (index, definition) in popups.iter().enumerate() {
        // A popup table's rows from 1 (one that starts with the anchor's
        // own row prints that row under the anchor as well, once a second
        // one is added); a table the form grows itself, past its last row.
        let mapped = mapped(slug, definition);
        let on_form = crate::grow::last_printed_row(definition, &printed);
        // A table the form grows itself has its last printed row filled
        // too, the anchor its added rows' values are excused by.
        let (first, rows_filled) = match (mapped, on_form) {
            (Some(rows), _) => (1, if rows.seeded { extra + 1 } else { extra }),
            (None, Some(last)) => (last, extra + 1),
            (None, None) => {
                waiting.insert(format!("{slug} {}", definition.heading));
                continue;
            }
        };
        for n in first..first + rows_filled {
            for (column_index, column) in definition.columns.iter().enumerate() {
                let heading = column.heading.to_ascii_lowercase();
                let value = if column.is_amount {
                    format!("{}.00", 50_000 + index * 1000 + n * 19 + column_index)
                } else if heading.contains("month/s") || heading.contains("mm/yyyy") {
                    date_value(index + 10, n, column_index, true)
                } else if heading.contains("date") || heading.contains("month") {
                    date_value(index + 10, n, column_index, false)
                } else {
                    text_value("P", index, n, column_index)
                };
                let key = column.key_template.replace("{n}", &n.to_string());
                // A column two parts of one table share (2200-P's tax code)
                // is the first part's.
                if mapped.is_none() && fields.contains_key(&key) {
                    continue;
                }
                fields.insert(key.clone(), value.clone());
                let anchor_value = match (mapped, on_form) {
                    (None, Some(last)) if n == last => continue,
                    (None, Some(last)) => fields
                        .get(&crate::added_rows::added_key(column.key_template, last))
                        .cloned(),
                    _ => None,
                };
                // The anchor cell the column prints in, when the print keys
                // it as the screen does.
                let anchor = match (mapped, on_form) {
                    (Some(rows), _) => rows
                        .print_cells
                        .iter()
                        .find(|(_, template)| *template == column.key_template)
                        .map(|(anchor, _)| anchor.to_string()),
                    (None, Some(last)) => {
                        Some(crate::added_rows::added_key(column.key_template, last))
                            .filter(|anchor| printed.contains(anchor))
                    }
                    (None, None) => None,
                };
                if let Some(anchor) = anchor {
                    added.push(AddedValue {
                        schedule: definition.heading.to_string(),
                        key,
                        kind: kind_of(column.heading, column.is_amount),
                        row: n,
                        column: column_index,
                        value,
                        column_cells: cells_of(data, &keys, &BTreeSet::from([anchor])),
                        anchor_value,
                    });
                }
            }
            // Print-only keys (1700's TIN and amounts from the print map),
            // each a number of its own.
            let print_cells = mapped.map_or(&[][..], |rows| rows.print_cells);
            for (k, (anchor, template)) in print_cells.iter().enumerate() {
                let key = crate::added_rows::added_key(template, n);
                if fields.contains_key(&key) {
                    continue;
                }
                let value = if template.contains("tin") {
                    format!("12345{:04}{:05}", n, k)
                } else {
                    format!("{}", 70_000 + index * 1000 + n * 23 + k)
                };
                fields.insert(key.clone(), value.clone());
                if template.starts_with("derived:") {
                    added.push(AddedValue {
                        schedule: definition.heading.to_string(),
                        key,
                        kind: Kind::Digits,
                        row: n,
                        column: definition.columns.len() + k,
                        value,
                        column_cells: cells_of(data, &keys, &BTreeSet::from([anchor.to_string()])),
                        anchor_value: None,
                    });
                }
            }
        }
    }
    // The cells no caption or registry entry names: every other keyed cell of
    // an anchor row, and the tables the form numbers as its items.
    for (table, (heading, first, rows, columns)) in
        unnamed_columns(data, extra).into_iter().enumerate()
    {
        for (column, (anchor, key)) in columns.iter().enumerate() {
            for n in first..first + rows {
                let key = key.key(n);
                if fields.contains_key(&key) {
                    continue;
                }
                let value = unnamed_value(&key, table, n, column);
                fields.insert(key.clone(), value.clone());
                added.push(AddedValue {
                    schedule: heading.clone(),
                    key,
                    kind: Kind::Digits,
                    row: n,
                    column: 200 + column,
                    value,
                    column_cells: cells_of(data, &keys, &BTreeSet::from([anchor.clone()])),
                    anchor_value: None,
                });
            }
        }
    }
    (fields, added)
}

type UnnamedColumns = Vec<(String, usize, usize, Vec<(String, AddedKey)>)>;

/// Each growing table's columns that neither a caption nor the registry
/// names: its heading, its first added row, how many it adds, and each
/// anchor cell with its added rows' keys.
fn unnamed_columns(data: &SheetData, extra: usize) -> UnnamedColumns {
    let slug = data.slug.as_str();
    let captioned = crate::grow::captioned_tables(data)
        .into_iter()
        .map(|table| (table.heading, 1, extra, table.columns));
    let items = crate::grow::ITEM_TABLES
        .iter()
        .filter(|table| table.slug == slug)
        .map(|table| (table.heading.to_string(), 1, extra, table.columns()));
    let popups = added_rows_on_sheet(slug)
        .filter(|rows| {
            !POPUP_SCHEDULES
                .iter()
                .any(|entry| entry.slug == slug && entry.heading == rows.heading)
        })
        .map(|rows| {
            let columns = rows
                .print_cells
                .iter()
                .map(|(anchor, template)| (anchor.to_string(), AddedKey::new(*template, 0)))
                .collect();
            (
                rows.heading.to_string(),
                1,
                extra + usize::from(rows.seeded),
                columns,
            )
        });
    captioned.chain(items).chain(popups).collect()
}

/// A value of the kind an added row's key holds, short enough for its cell.
fn unnamed_value(key: &str, table: usize, n: usize, column: usize) -> String {
    let name = key.to_ascii_lowercase();
    if name.ends_with("_whole") {
        (10 + n % 80).to_string()
    } else if name.ends_with("_tenths") {
        (n % 10).to_string()
    } else if name.contains("rate") {
        format!("{}.5", 1 + n % 9)
    } else if name.contains("period") {
        format!("01/{:02}/26-03/{:02}/26", n % 28 + 1, n % 28 + 1)
    } else if name.contains("date") {
        date_value(table, n, column, false)
    } else if name.contains("seq") || name.contains("atc") {
        n.to_string()
    } else {
        format!("{}.00", 10_000 + table * 1000 + n * 13 + column)
    }
}

/// Whether `cell` prints `value`, on one line or on several.
fn prints(cell: &crate::model::FilledCell, value: &str) -> bool {
    let whole = |text: &str| text.replace(char::is_whitespace, "");
    let value = whole(value);
    let joined: String = cell.runs.iter().map(|run| whole(&run.text.text)).collect();
    joined == value || cell.runs.iter().any(|run| whole(&run.text.text) == value)
}

/// Where each page cell run prints `value`: (paper, page, y).
fn places(filled: &FilledSheet, value: &str) -> Vec<(usize, usize, f64, f64, f64)> {
    let mut found = Vec::new();
    for (paper_index, paper) in filled.papers.iter().enumerate() {
        for (page_index, page) in paper.pages.iter().enumerate() {
            for cell in &page.cells {
                if prints(cell, value) {
                    found.push((
                        paper_index,
                        page_index,
                        cell.cell.y,
                        cell.cell.x,
                        cell.cell.w,
                    ));
                }
            }
        }
    }
    found
}

fn digits(text: &str) -> String {
    text.chars().filter(char::is_ascii_digit).collect()
}

/// The cell ids of the grown sheet that print each key, in join order.
fn key_cells(grown: &SheetData) -> BTreeMap<String, Vec<String>> {
    let joins = &grown.writer_cells;
    let mut cells: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut add =
        |key: &str, ids: Vec<String>| cells.entry(key.to_owned()).or_default().extend(ids);
    for join in &joins.joins {
        add(&join.writer_key, join.html_ids.clone());
    }
    for join in &joins.peso_joins {
        add(&join.writer_key, join.html_ids.clone());
    }
    for join in &joins.xbox_joins {
        add(&join.writer_key, join.html_ids.clone());
    }
    for join in &joins.money_joins {
        for money in &join.cells {
            let mut ids = vec![money.peso_html_id.clone()];
            ids.extend(money.cent_html_id.clone());
            ids.extend(money.decimal_html_id.clone());
            add(&join.writer_key, ids);
        }
    }
    for join in &joins.date_joins {
        let mut ids = vec![join.mm_html_id.clone()];
        ids.extend(join.dd_html_id.clone());
        ids.push(join.yyyy_html_id.clone());
        add(&join.writer_key, ids);
    }
    for join in &joins.derived_joins {
        add(&join.writer_key, vec![join.html_id.clone()]);
    }
    for page in grown.papers.iter().flat_map(|paper| &paper.pages) {
        for cell in &page.cells {
            if !cell.writer_key.is_empty() {
                add(&cell.writer_key, vec![cell.id.clone()]);
            }
        }
    }
    cells
}

/// Where a value written as digits prints: the place of the first of its
/// own cells, all on one page, which together print its digits (an amount
/// may leave its cents out).
fn digit_place(
    filled: &FilledSheet,
    ids: &[String],
    value: &str,
) -> Result<(usize, usize, f64, f64, f64), String> {
    let mut found = Vec::new();
    let mut printed = String::new();
    for id in ids {
        for (paper_index, paper) in filled.papers.iter().enumerate() {
            for (page_index, page) in paper.pages.iter().enumerate() {
                for cell in page.cells.iter().filter(|cell| &cell.cell.id == id) {
                    if found.iter().any(
                        |(_, _, _, _, _, seen): &(usize, usize, f64, f64, f64, String)| seen == id,
                    ) {
                        continue;
                    }
                    printed.extend(cell.runs.iter().map(|run| run.text.text.as_str()));
                    found.push((
                        paper_index,
                        page_index,
                        cell.cell.y,
                        cell.cell.x,
                        cell.cell.w,
                        id.clone(),
                    ));
                }
            }
        }
    }
    let Some(&(paper, page, y, x, w, _)) = found.first() else {
        return Err("prints in no cell of its own on the pages".to_owned());
    };
    if found
        .iter()
        .any(|place| (place.0, place.1) != (paper, page))
    {
        return Err("prints across pages".to_owned());
    }
    let whole = value.split('.').next().unwrap_or(value);
    let shown = digits(&printed);
    if shown == digits(value) || shown == digits(whole) {
        Ok((paper, page, y, x, w))
    } else {
        Err(format!("prints {printed:?}"))
    }
}

pub(crate) fn overflow_page_label(text: &str) -> bool {
    text.match_indices("Page ").any(|(at, _)| {
        let rest = &text[at + "Page ".len()..];
        let digits = rest.bytes().take_while(u8::is_ascii_digit).count();
        let letters = rest[digits..].strip_prefix('-').map_or(0, |tail| {
            tail.bytes().take_while(u8::is_ascii_uppercase).count()
        });
        digits > 0 && letters > 0
    })
}

fn grow_failures(
    data: &SheetData,
    extra: usize,
    waiting: &mut BTreeSet<String>,
) -> (usize, Vec<String>) {
    let slug = data.slug.as_str();
    let (fields, added) = added_fields(data, extra, waiting);
    if added.is_empty() {
        return (0, Vec::new());
    }
    let mut failures = Vec::new();
    let filled = match crate::fill_sheet(data, &fields) {
        Ok(filled) => filled,
        Err(error) => {
            return (
                added.len(),
                vec![format!(
                    "{slug} +{extra}: fill error: {}",
                    match &error {
                        crate::SheetDataError::Validation(text) =>
                            text.chars().take(600).collect::<String>(),
                        other => format!("{other:?}"),
                    }
                )],
            );
        }
    };
    // A value too long for its cell is listed among the shortened entries,
    // as the anchor row's value there is.
    let listed = |value: &str| {
        filled
            .papers
            .iter()
            .flat_map(|paper| &paper.strips)
            .filter(|strip| strip.kind != FlowStripKind::Band)
            .any(|strip| strip.cells.iter().any(|cell| prints(cell, value)))
    };
    for paper in &filled.papers {
        for strip in &paper.strips {
            let on_strip = added
                .iter()
                .filter(|value| {
                    value
                        .anchor_value
                        .as_deref()
                        .is_none_or(|anchor| !listed(anchor))
                })
                .filter(|value| value.kind == Kind::Text)
                .filter(|value| strip.cells.iter().any(|cell| prints(cell, &value.value)));
            let count = on_strip.count();
            if strip.kind == FlowStripKind::Band || count > 0 {
                failures.push(format!(
                    "{slug} +{extra}: an additional sheet ({:?} {}) holds {count} added value(s)",
                    strip.kind, strip.id
                ));
            }
        }
    }
    let grown =
        crate::grow::grow_sheet(data, &fields).map_or_else(|| data.clone(), |grown| grown.data);
    failures.extend(
        anchor_row_gaps(data, &grown)
            .into_iter()
            .chain(cut_failures(data, &grown))
            .map(|gap| format!("{slug} +{extra}: {gap}")),
    );
    let cells_by_key = key_cells(&grown);
    let mut last: BTreeMap<(String, usize), (usize, usize, f64)> = BTreeMap::new();
    for value in &added {
        let place = match value.kind {
            Kind::Text => match places(&filled, &value.value)[..] {
                [place] => Ok(place),
                ref found => Err(format!("prints {} time(s) on the pages", found.len())),
            },
            Kind::Digits => digit_place(
                &filled,
                cells_by_key.get(&value.key).map_or(&[][..], Vec::as_slice),
                &value.value,
            ),
        };
        let (paper, page, y, x, w) = match place {
            Ok(place) => place,
            Err(why) => {
                failures.push(format!(
                    "{slug} +{extra}: {} row {} column {} ({} = {}) {why}",
                    value.schedule, value.row, value.column, value.key, value.value
                ));
                continue;
            }
        };
        let key = (value.schedule.clone(), value.column);
        if let Some(before) = last.get(&key)
            && (paper, page, y) <= *before
        {
            failures.push(format!(
                "{slug} +{extra}: {} row {} ({}) prints above the row before it",
                value.schedule, value.row, value.value
            ));
        }
        last.insert(key, (paper, page, y));
        if !value.column_cells.is_empty()
            && !value
                .column_cells
                .iter()
                .any(|(cx, cw)| (cx - x).abs() < 0.5 && (cw - w).abs() < 0.5)
        {
            failures.push(format!(
                "{slug} +{extra}: {} row {} ({}) prints outside its column",
                value.schedule, value.row, value.value
            ));
        }
    }
    for (paper_index, paper) in filled.papers.iter().enumerate() {
        let printed = data
            .papers
            .get(paper_index)
            .map_or(0, |paper| paper.pages.len());
        for (page_index, page) in paper.pages.iter().enumerate().skip(printed) {
            if !page
                .captions
                .iter()
                .any(|caption| overflow_page_label(&caption.text))
            {
                failures.push(format!(
                    "{slug} +{extra}: added page {} of paper {paper_index} has no \"Page N-A\" label",
                    page_index + 1
                ));
            }
            if page.rules.iter().any(crate::grow::is_barcode) {
                failures.push(format!(
                    "{slug} +{extra}: added page {} of paper {paper_index} prints a barcode",
                    page_index + 1
                ));
            }
        }
    }
    let (_, lifts) =
        crate::ops::row_line_clearance_tests::lifts(&format!("{slug} +{extra}"), &filled);
    failures.extend(lifts);
    failures.extend(guide_failures(
        slug,
        extra,
        &filled,
        &added_keys(&fields, &added),
    ));
    (added.len(), failures)
}

/// A copied cell's source, slice and added row (`{id}+{slice}-{n}`); none for
/// a cell of the form's own and for a total line's (row 0).
fn copied_from(id: &str) -> Option<(&str, &str, usize)> {
    let (source, copy) = id.rsplit_once('+')?;
    let (slice, n) = copy.split_once('-')?;
    let n = n.parse().ok().filter(|n| *n > 0)?;
    Some((source, slice, n))
}

/// The number of a table's row: `4`, `4.1`, `42.12`, `i.2`.
fn is_row_number(text: &str) -> bool {
    let text = text.trim();
    let (head, tail) = text.split_once('.').unwrap_or((text, "0"));
    let short = |part: &str| (1..=3).contains(&part.len());
    short(head)
        && short(tail)
        && tail.bytes().all(|byte| byte.is_ascii_digit())
        && (head.bytes().all(|byte| byte.is_ascii_digit()) || head == "i")
}

/// Every added row's number that runs into a value of its row, or past the
/// cell it stands in.
fn numbers_on_values(grown: &SheetData) -> Vec<String> {
    let mut faults = Vec::new();
    for page in grown.papers.iter().flat_map(|paper| &paper.pages) {
        for text in &page.captions {
            if copied_from(&text.id).is_none() || !is_row_number(&text.text) {
                continue;
            }
            let left = text.x + text.transform[4];
            let right = left
                + crate::continuation::arimo_width_pt_weight(&text.text, text.size, text.weight)
                    * text.transform[0];
            let middle =
                text.y * text.transform[3] + text.transform[5] + text.line_height.max(text.h) / 2.0;
            for cell in &page.cells {
                if middle < cell.y || middle > cell.y + cell.h || cell.x + cell.w <= left {
                    continue;
                }
                let value = if cell.comb_slots.is_empty() {
                    cell.inputs
                        .iter()
                        .filter(|input| input.style.align == crate::TextAlign::Left)
                        .map(|input| cell.x + input.inset[3])
                        .reduce(f64::min)
                } else {
                    Some(cell.x)
                };
                if value.is_some_and(|value| value < right - 0.05) {
                    faults.push(format!(
                        "number {:?} runs {:.1} pt into the value of {}",
                        text.text,
                        right - value.unwrap_or(right),
                        cell.id
                    ));
                }
            }
        }
    }
    faults
}

/// Every cell of a table's anchor row that prints a value has a copy in each
/// added row, which prints a value of that row's own. No column is excused.
/// Nor is the row's number: an added row has one of its own.
fn anchor_row_gaps(data: &SheetData, grown: &SheetData) -> Vec<String> {
    let mut gaps = numbers_on_values(grown);
    let own = every_cell_key(data);
    let captions: BTreeMap<&str, &str> = grown
        .papers
        .iter()
        .flat_map(|paper| &paper.pages)
        .flat_map(|page| &page.captions)
        .map(|text| (text.id.as_str(), text.text.trim()))
        .collect();
    let keys = every_cell_key(grown);
    let homes = home_pages(data);
    // Each slice's rows: what each added row copies. Slices are numbered
    // page by page.
    let mut slices: BTreeMap<(usize, String), BTreeMap<usize, BTreeMap<String, String>>> =
        BTreeMap::new();
    for page in grown.papers.iter().flat_map(|paper| &paper.pages) {
        for id in page.cells.iter().flat_map(own_ids) {
            if let Some((source, slice, n)) = copied_from(id) {
                slices
                    .entry((homes[source], slice.to_string()))
                    .or_default()
                    .entry(n)
                    .or_default()
                    .insert(source.to_string(), id.to_string());
            }
        }
    }
    for ((_, slice), rows) in &slices {
        let sources: BTreeSet<&String> = rows.values().flat_map(BTreeMap::keys).collect();
        // The anchor row as the form prints it: every cell in the band of
        // those the added rows copy.
        let mut anchors: BTreeMap<&str, &str> = BTreeMap::new();
        let mut numbers: BTreeSet<(&str, &str)> = BTreeSet::new();
        for page in data.papers.iter().flat_map(|paper| &paper.pages) {
            let copied: Vec<_> = page
                .cells
                .iter()
                .filter(|cell| sources.contains(&cell.id))
                .collect();
            for cell in &page.cells {
                let middle = cell.y + cell.h / 2.0;
                if copied
                    .iter()
                    .any(|row| middle > row.y && middle < row.y + row.h)
                {
                    anchors
                        .extend(own_ids(cell).filter_map(|id| Some((id, own.get(id)?.as_str()))));
                }
            }
            numbers.extend(
                page.captions
                    .iter()
                    .filter(|text| is_row_number(&text.text))
                    .filter(|text| {
                        let middle = text.y * text.transform[3]
                            + text.transform[5]
                            + text.line_height.max(text.h) / 2.0;
                        copied
                            .iter()
                            .any(|row| middle > row.y && middle < row.y + row.h)
                    })
                    .map(|text| (text.id.as_str(), text.text.trim())),
            );
        }
        if anchors.is_empty() {
            gaps.push(format!("slice {slice} copies a row that prints no value"));
        }
        // One key over several cells of a row (a comb, a split amount) is
        // one value; over two rows it is a value printed twice.
        let mut seen: BTreeMap<&str, usize> = BTreeMap::new();
        // The number each row prints, by the caption it copies.
        let mut counted: BTreeSet<(&str, &str)> = BTreeSet::new();
        for (n, copies) in rows {
            for (id, number) in &numbers {
                match captions.get(format!("{id}+{slice}-{n}").as_str()) {
                    None => gaps.push(format!("added row {n} has no number under {number} ({id})")),
                    Some(own) => {
                        if (own == number && *n == 1) || !counted.insert((id, own)) {
                            gaps.push(format!("added row {n} is numbered {own} again ({id})"));
                        }
                    }
                }
            }
            for (id, anchor) in &anchors {
                match copies.get(*id).and_then(|copy| keys.get(copy)) {
                    None => gaps.push(format!("added row {n} leaves {anchor} ({id}) blank")),
                    Some(key) if key == anchor => {
                        gaps.push(format!("added row {n} repeats the anchor row's {anchor}"));
                    }
                    Some(key) => {
                        if seen.insert(key, *n).is_some_and(|row| row != *n) {
                            gaps.push(format!("{key} is in two added rows"));
                        }
                    }
                }
            }
        }
    }
    gaps
}

/// A cell's id and those of its tick boxes.
fn own_ids(cell: &crate::model::CellData) -> impl Iterator<Item = &str> {
    std::iter::once(cell.id.as_str()).chain(cell.inputs.iter().map(|input| input.id.as_str()))
}

/// The form page each cell stands on, counted through its papers.
fn home_pages(data: &SheetData) -> BTreeMap<&str, usize> {
    data.papers
        .iter()
        .flat_map(|paper| &paper.pages)
        .enumerate()
        .flat_map(|(index, page)| {
            page.cells
                .iter()
                .flat_map(own_ids)
                .map(move |id| (id, index))
        })
        .collect()
}

/// The print key of every keyed cell, whatever joins it: its text, an
/// amount's pesos and centavos, a date's parts, a tick box.
pub(crate) fn every_cell_key(data: &SheetData) -> BTreeMap<String, String> {
    let mut keys: BTreeMap<String, String> = key_cells(data)
        .into_iter()
        .flat_map(|(key, ids)| ids.into_iter().map(move |id| (id, key.clone())))
        .collect();
    keys.extend(cell_keys(data));
    keys
}

/// How far the line closing a cut table runs under the page's last row.
const CLOSING_LINE: f64 = 2.0;

/// Whether `page` is a lettered page whose first row of values is a total.
pub(crate) fn starts_with_a_total(page: &crate::model::FormPageData) -> bool {
    let first = page
        .cells
        .iter()
        .filter(|cell| crate::grow::takes_values(cell) && !cell.id.contains('@'))
        .map(|cell| cell.y)
        .fold(f64::INFINITY, f64::min);
    // A whole part that begins with a total ("14 Total Tax Due") is no such row.
    let opens_a_part = page.captions.iter().any(|text| {
        !text.id.contains('@')
            && crate::grow::section_start(&text.text)
            && crate::grow::text_extent(text).0 < first
    });
    !opens_a_part
        && page.cells.iter().any(|cell| cell.id.contains('@'))
        && labelled_total(page, first)
}

/// Whether the row of values that starts at `y` is labelled "Total ...", read
/// here by itself, not with the rule's own check.
fn labelled_total(page: &crate::model::FormPageData, y: f64) -> bool {
    let foot = page
        .cells
        .iter()
        .filter(|cell| crate::grow::takes_values(cell) && (cell.y - y).abs() < 1.0)
        .map(|cell| cell.y + cell.h)
        .fold(f64::INFINITY, f64::min);
    page.captions.iter().any(|text| {
        let (y0, y1) = crate::grow::text_extent(text);
        let label = text.text.trim_start_matches(|c: char| !c.is_alphabetic());
        !text.id.contains('@')
            && label.to_ascii_lowercase().starts_with("total")
            && (y..foot).contains(&f64::midpoint(y0, y1))
    })
}

/// The cells of `data` that print an entry of the filer: a box the form's own
/// definition does not work out, or a box that prints such a box's value.
pub(crate) fn entry_cells(data: &SheetData) -> BTreeSet<String> {
    use bir_core::forms::agent::AgentFormKind;
    let code = data.slug.rsplit_once('-').map_or("", |(code, _)| code);
    let kind = AgentFormKind::from_code(code)
        .or_else(|| AgentFormKind::from_code(code.strip_suffix("-dst")?))
        .unwrap_or_else(|| panic!("no form for {}", data.slug));
    let sources: Value =
        serde_json::from_str(include_str!("../../../forms/print-key-sources.json")).unwrap();
    let joins: Value =
        serde_json::from_str(include_str!("../../../forms/print-key-joins.json")).unwrap();
    let mut shows = sources[kind.form_code()]
        .as_object()
        .cloned()
        .unwrap_or_default();
    for family in joins["forms"][kind.form_code()]
        .as_array()
        .into_iter()
        .flatten()
    {
        shows.extend(family["keys"].as_object().cloned().unwrap_or_default());
    }
    let entered = |key: &str| {
        kind.definition()
            .box_def(key)
            .is_some_and(|entry| !entry.computed && entry.required != "computed")
    };
    let shown = |value: &Value| {
        let parts = value.as_array().cloned().unwrap_or(vec![value.clone()]);
        parts
            .iter()
            .filter_map(|part| part.as_str().or_else(|| part["k"].as_str()))
            .any(entered)
    };
    every_cell_key(data)
        .into_iter()
        .filter(|(_, key)| entered(key) || shows.get(key).is_some_and(shown))
        .map(|(id, _)| id)
        .collect()
}

/// The rule's list of what a form works out is the forms' own definitions'.
#[test]
fn the_worked_out_boxes_are_the_forms_own() {
    let mut own: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for slug in crate::embedded_slugs() {
        let data = crate::embedded_sheet(slug).expect("embedded sheet");
        let entries = entry_cells(&data);
        let keys = every_cell_key(&data);
        let entered: BTreeSet<&String> = entries.iter().map(|id| &keys[id]).collect();
        let rest = keys.values().filter(|key| !entered.contains(key)).cloned();
        own.insert(slug.to_owned(), rest.collect());
    }
    let listed: BTreeMap<String, BTreeSet<String>> =
        serde_json::from_str(include_str!("worked_out.json")).unwrap();
    assert!(
        listed == own,
        "worked_out.json is to hold:\n{}",
        serde_json::to_string_pretty(&own).unwrap()
    );
}

/// The cells of a filled form that show an entry of the filer: a value but
/// zero in one of `entries` or in an added row, or a text carried on.
fn shown_entries(filled: &FilledSheet, entries: &BTreeSet<String>) -> BTreeSet<String> {
    let pages = filled.papers.iter().flat_map(|paper| &paper.pages);
    pages
        .flat_map(|page| &page.cells)
        .filter(|cell| {
            let id = &cell.cell.id;
            let own = id.split(['+', '~']).next().unwrap_or(id);
            let printed = cell.runs.iter().map(|run| run.text.text.as_str());
            let said = printed
                .collect::<String>()
                .contains(|c: char| c.is_alphabetic() || ('1'..='9').contains(&c));
            said && !id.contains('@') && (id.contains(['+', '~']) || entries.contains(own))
        })
        .map(|cell| cell.cell.id.clone())
        .collect()
}

/// The lettered pages of a filled form that show none of the filer's entries,
/// `shown`, and on which no whole part of the form starts, by the values they
/// do print.
fn pages_not_needed(filled: &FilledSheet, shown: &BTreeSet<String>) -> Vec<String> {
    let mut empty = Vec::new();
    for page in filled.papers.iter().flat_map(|paper| &paper.pages) {
        if !page.cells.iter().any(|cell| cell.cell.id.contains('@')) {
            continue;
        }
        let printed: Vec<(&str, String)> = page
            .cells
            .iter()
            .filter(|cell| !cell.cell.id.contains('@'))
            .map(|cell| {
                let text = cell.runs.iter().map(|run| run.text.text.as_str());
                (cell.cell.id.as_str(), text.collect::<String>())
            })
            .filter(|(_, text)| !text.trim().is_empty())
            .collect();
        let entry = printed.iter().any(|(id, _)| shown.contains(*id));
        let part = page
            .captions
            .iter()
            .any(|text| !text.id.contains('@') && crate::grow::section_start(&text.text));
        if !entry && !part {
            empty.push(format!("{printed:?}"));
        }
    }
    empty
}

/// One form filled so that it may grow.
pub(crate) struct Case {
    pub(crate) name: String,
    pub(crate) fields: BTreeMap<String, String>,
}

/// The first sample of a form with 1, 2, 6 and 40 added rows, each with one
/// word, with a code and with a long text in every text box of a row, and
/// with a text of three lengths in the narrowest text box of each page.
fn cases_of(data: &SheetData, sample: &BTreeMap<String, String>) -> Vec<Case> {
    let slug = &data.slug;
    let mut cases = Vec::new();
    for extra in [1, 2, 6, 40] {
        let (rows, _) = added_fields(data, extra, &mut BTreeSet::new());
        if rows.is_empty() {
            break;
        }
        // The rows' texts are the made-up ones ("S0R04C2").
        let made_up = |value: &str| {
            let mut letters = value.chars();
            letters.next().is_some_and(|c| c.is_ascii_uppercase())
                && letters.next().is_some_and(|c| c.is_ascii_digit())
                && value.contains('C')
        };
        for (kind, letters) in [("one-word", Some(0)), ("coded", None), ("long", Some(90))] {
            let mut fields = sample.clone();
            for (at, (key, value)) in rows.iter().enumerate() {
                let value = match letters {
                    Some(0) if made_up(value) => "FUEL".to_owned(),
                    Some(letters) if made_up(value) => {
                        crate::long_text_tests::long_text(at % 1000, letters)
                    }
                    _ => value.clone(),
                };
                fields.insert(key.clone(), value);
            }
            let name = format!("{slug} with {extra} {kind} rows");
            cases.push(Case { name, fields });
        }
    }
    // The narrowest text box of each page, unless every box is asked for.
    let text_fields = &crate::long_text_tests::text_fields()[slug];
    let every_box = std::env::var_os("EVERY_TEXT_BOX").is_some();
    let mut done = BTreeSet::new();
    for (key, id) in crate::long_text_tests::narrow_boxes(data, text_fields) {
        if !done.insert(id.split('c').next()) && !every_box {
            continue;
        }
        for letters in [60, 300, 1200] {
            let mut fields = sample.clone();
            let text = crate::long_text_tests::long_text(1, letters);
            fields.insert(key.clone(), text);
            let name = format!("{slug} {key} of {letters} letters");
            cases.push(Case { name, fields });
        }
    }
    cases
}

/// What `check` finds in the [`cases_of`] every form, a few forms at a time.
pub(crate) fn over_every_case<T: Send>(
    check: impl Fn(&SheetData, &Case) -> Vec<T> + Sync,
) -> Vec<T> {
    let mut forms: BTreeMap<&str, BTreeMap<String, String>> = BTreeMap::new();
    for sample in bir_sheet_test_fixtures::print_map_samples() {
        forms.entry(sample.slug).or_insert(sample.fields);
    }
    assert_eq!(forms.len(), 44);
    let forms: Vec<_> = forms.into_iter().collect();
    let next = std::sync::atomic::AtomicUsize::new(0);
    let work = || {
        let mut found = Vec::new();
        while let Some((slug, sample)) =
            forms.get(next.fetch_add(1, std::sync::atomic::Ordering::Relaxed))
        {
            let data = crate::embedded_sheet(slug).expect("embedded sheet");
            for case in cases_of(&data, sample) {
                found.extend(check(&data, &case));
            }
        }
        found
    };
    std::thread::scope(|scope| {
        let runs: Vec<_> = (0..3).map(|_| scope.spawn(work)).collect();
        runs.into_iter()
            .flat_map(|run| run.join().unwrap())
            .collect()
    })
}

/// The column headings a lettered page repeats with no row of values under them
/// before the next section starts, by their last line.
fn headings_without_a_row(page: &crate::model::FormPageData) -> Option<String> {
    let heading = page
        .captions
        .iter()
        .filter(|text| text.id.ends_with("-heading") && !text.text.trim().is_empty())
        .max_by(|a, b| extent_of(a).1.total_cmp(&extent_of(b).1))?;
    let foot = extent_of(heading).1;
    let section = page
        .captions
        .iter()
        .filter(|text| !text.id.contains('@') && crate::grow::section_start(&text.text))
        .map(|text| extent_of(text).0)
        .fold(f64::INFINITY, f64::min);
    let row = page.cells.iter().any(|cell| {
        !cell.id.contains('@')
            && crate::grow::takes_values(cell)
            && cell.y > foot - 3.0
            && cell.y < section
    });
    (!row).then(|| {
        format!(
            "{:?} at {foot:.1}, the next section at {section:.1}",
            heading.text
        )
    })
}

/// The heavy lines across a page that leave an open or an uneven corner with
/// the frame's side that goes down from them: the line ends a hair past the
/// side, or short of its outer edge where the side starts under the line's
/// top. Where a side comes down to the line at that end as well, the line
/// parts two frames that stand on each other and the corner is closed, however
/// the line ends (2200-M draws its lines from inner edge to inner edge, and
/// 1604-C's own frames lie 0.4 pt apart from side to side).
pub(crate) fn corners_not_flush(page: &crate::model::FormPageData) -> Vec<String> {
    let lines = dark_lines(&page.rules);
    let heavy = |weight: f64| (0.9..=2.0).contains(&weight);
    let mut faults = Vec::new();
    for (x0, y0, w0, h0) in &lines {
        if *w0 < page.width * 0.8 || !heavy(*h0) {
            continue;
        }
        let from_above = |end: f64| {
            lines.iter().any(|(x, y, w, h)| {
                heavy(*w)
                    && *h >= 10.0
                    && *y < y0 - 5.0
                    && y + h > y0 - 0.1
                    && (x - 0.1..=x + w + 0.1).contains(&end)
            })
        };
        for (x, y, w, h) in &lines {
            if !heavy(*w) || *h < 10.0 || (y - y0).abs() > h0 + 0.5 {
                continue;
            }
            for (end, side, past) in [(*x0, *x, x - x0), (x0 + w0, x + w, (x0 + w0) - (x + w))] {
                let open = -past > 0.1 && (-past > w + 0.1 || *y > y0 + 0.1);
                if past.abs() < 1.5 && (past > 0.1 || open) && !from_above(end) {
                    faults.push(format!(
                        "the line at {y0:.2} ends at {end:.2}, its side at {side:.2} from {y:.2} on"
                    ));
                }
            }
        }
    }
    faults
}

/// 2550-Q's Schedule 1 with 1 to 40 added rows, whose note under the total
/// ("* D for Domestic Purchase") reaches the end of a page before, with and
/// after the last row: where the note goes over to a lettered page, the last
/// row and the total go with it.
#[test]
fn a_note_under_a_table_stays_with_its_last_row() {
    let slug = "2550q-2024";
    let data = crate::embedded_sheet(slug).expect("embedded sheet");
    let sample = bir_sheet_test_fixtures::print_map_samples()
        .into_iter()
        .find(|sample| sample.slug == slug)
        .expect("a sample");
    let mut with_the_note = 0;
    for extra in 1..=40 {
        let (rows, _) = added_fields(&data, extra, &mut BTreeSet::new());
        let mut fields = sample.fields.clone();
        fields.extend(rows);
        let Some(grown) = crate::grow::grow_sheet(&data, &fields) else {
            continue;
        };
        for page in grown.data.papers.iter().flat_map(|paper| &paper.pages) {
            assert_eq!(headings_without_a_row(page), None, "{extra} added rows");
            let repeats = page
                .captions
                .iter()
                .any(|text| text.id.ends_with("-heading") && text.text.starts_with("Schedule 1 "));
            let note = page
                .captions
                .iter()
                .any(|text| text.text.trim() == "for Domestic Purchase;");
            with_the_note += usize::from(repeats && note);
        }
    }
    assert!(with_the_note > 10, "{with_the_note} pages end Schedule 1");
}

/// The pages of every form with added rows, few and many, of short and of long
/// texts, and with a long text in its boxes: each made page holds a row the
/// filer filled or a whole part of the form, never only what the form works
/// out, whatever that is called; a heading it repeats has a row under it; the
/// lines across it end flush with its frame; and the page before keeps every
/// block that fits.
#[test]
fn every_page_made_by_growing_is_needed() {
    let pages = std::sync::atomic::AtomicUsize::new(0);
    let mut faults = over_every_case(|data, case| {
        let mut faults = Vec::new();
        let filled = crate::fill_sheet(data, &case.fields).expect("a filled sheet");
        let entries = entry_cells(data);
        let shown = shown_entries(&filled, &entries);
        for page in pages_not_needed(&filled, &shown) {
            faults.push(format!("{}: a page holds only {page}", case.name));
        }
        let Some(grown) = crate::grow::grow_sheet(data, &case.fields) else {
            return faults;
        };
        each_lettered_page(data, &grown.data, |limit, before, page, start| {
            pages.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            if let Some(heading) = headings_without_a_row(page) {
                faults.push(format!("{}: no row under {heading}", case.name));
            }
            for corner in corners_not_flush(page) {
                faults.push(format!("{}: {corner}", case.name));
            }
            let block = block_that_fitted(limit, before, page, start, (&entries, &shown));
            if let Some((free, tall)) = block {
                faults.push(format!(
                    "{}: {free:.1} free, the first moved block is {tall:.1} tall",
                    case.name
                ));
            }
        });
        faults
    });
    faults.sort();
    let pages = pages.into_inner();
    eprintln!("{pages} lettered pages");
    assert!(pages > 500, "only {pages} lettered pages");
    assert!(faults.is_empty(), "{}", faults.join("\n"));
}

/// Where a page is cut between two added rows: no row is parted, nothing
/// runs under the page's end, and the page keeps every row that fits.
fn cut_failures(data: &SheetData, grown: &SheetData) -> Vec<String> {
    let mut failures = Vec::new();
    let homes = home_pages(data);
    let limit = crate::grow::fill_limit(data);
    for (paper_index, paper) in grown.papers.iter().enumerate() {
        let mut row_pages: BTreeMap<(usize, &str, usize), BTreeSet<usize>> = BTreeMap::new();
        for (index, page) in paper.pages.iter().enumerate() {
            for cell in &page.cells {
                if let Some((source, slice, n)) = copied_from(&cell.id) {
                    row_pages
                        .entry((homes[source], slice, n))
                        .or_default()
                        .insert(index);
                }
            }
            // A lettered page never starts with only the total of the rows
            // on the page before it.
            if starts_with_a_total(page) {
                failures.push(format!(
                    "paper {paper_index} page {} starts with a total",
                    index + 1
                ));
            }
            let bottom = bottom_of(page);
            let grew = page.cells.iter().any(|cell| cell.id.contains('+'));
            // The line closing the table at a cut stands under its last row.
            if grew && bottom > limit + CLOSING_LINE {
                failures.push(format!(
                    "paper {paper_index} page {} runs to {bottom:.1}, past {limit:.1}",
                    index + 1
                ));
            }
        }
        for ((home, slice, n), pages) in &row_pages {
            if pages.len() > 1 {
                failures.push(format!(
                    "added row {n} of slice {slice} is on {} pages",
                    pages.len()
                ));
            }
            // The row that opens a page would not have fitted on the one
            // before, where the row above it is.
            let (Some(&page), Some(above)) =
                (pages.first(), row_pages.get(&(*home, *slice, n - 1)))
            else {
                continue;
            };
            if above.contains(&page) || !above.contains(&(page.wrapping_sub(1))) {
                continue;
            }
            let height = paper.pages[page]
                .cells
                .iter()
                .filter(|cell| {
                    copied_from(&cell.id).is_some_and(|(source, s, row)| {
                        homes[source] == *home && s == *slice && row == *n
                    })
                })
                .map(|cell| cell.h)
                .fold(0.0, f64::max);
            // The table's last row goes over with the total under it, which
            // never opens a page alone.
            let last = !row_pages.contains_key(&(*home, *slice, n + 1));
            let foot = paper.pages[page]
                .cells
                .iter()
                .filter(|cell| {
                    copied_from(&cell.id).is_some_and(|(source, s, row)| {
                        homes[source] == *home && s == *slice && row == *n
                    })
                })
                .map(|cell| cell.y + cell.h)
                .fold(0.0, f64::max);
            if last && labelled_total(&paper.pages[page], foot) {
                continue;
            }
            let free = limit - bottom_of(&paper.pages[page - 1]);
            if free > height + 1.0 {
                failures.push(format!(
                    "paper {paper_index} page {page} keeps {free:.1} free, added row {n} of slice {slice} is {height:.1} tall"
                ));
            }
        }
    }
    failures
}

/// The keys of the added rows the fields fill.
fn added_keys(fields: &BTreeMap<String, String>, added: &[AddedValue]) -> BTreeSet<String> {
    let values: BTreeSet<&str> = added.iter().map(|value| value.value.as_str()).collect();
    fields
        .iter()
        .filter(|(_, value)| values.contains(value.as_str()))
        .map(|(key, _)| key.clone())
        .collect()
}

/// The form guide on a grown sheet: on every page no two boxes the preview
/// hovers for different keys overlap, and each added row's box sits in one
/// place, on one page and in one row.
fn guide_failures(
    slug: &str,
    extra: usize,
    filled: &FilledSheet,
    added_keys: &BTreeSet<String>,
) -> Vec<String> {
    let mut failures = Vec::new();
    let mut places: BTreeMap<&str, BTreeSet<(usize, usize)>> = BTreeMap::new();
    for (paper_index, paper) in filled.papers.iter().enumerate() {
        for (page_index, page) in paper.pages.iter().enumerate() {
            let hovered: Vec<_> = page
                .cells
                .iter()
                .map(|cell| &cell.cell)
                .filter(|cell| cell.fillable() && !cell.writer_key.is_empty())
                .collect();
            for (index, a) in hovered.iter().enumerate() {
                if added_keys.contains(&a.writer_key) {
                    places
                        .entry(a.writer_key.as_str())
                        .or_default()
                        .insert((paper_index, page_index));
                }
                let (ha, a_box) = (a.hit_box(), a);
                for b in &hovered[index + 1..] {
                    if a_box.writer_key == b.writer_key {
                        continue;
                    }
                    let hb = b.hit_box();
                    let w = (ha.x + ha.w).min(hb.x + hb.w) - ha.x.max(hb.x);
                    let h = (ha.y + ha.h).min(hb.y + hb.h) - ha.y.max(hb.y);
                    if w > 1.0 && h > 1.0 {
                        failures.push(format!(
                            "{slug} +{extra}: guide boxes of {} and {} overlap on paper {paper_index} page {}",
                            a.writer_key,
                            b.writer_key,
                            page_index + 1
                        ));
                    }
                }
            }
        }
    }
    for key in added_keys {
        match places.get(key.as_str()) {
            Some(pages) if pages.len() == 1 => {}
            Some(pages) => failures.push(format!(
                "{slug} +{extra}: the guide box of {key} is on {} pages",
                pages.len()
            )),
            // A key the sheet prints through a print-only key (1700's TIN)
            // has no box of its own.
            None => {}
        }
    }
    failures
}

/// The most rows the app adds to a form's table, where that is over forty.
fn most_added(slug: &str) -> Option<usize> {
    match slug {
        "2000-dst-2018" | "2000-ot-2018" => Some(50),
        "1700-2018" | "1702ex-2018" | "2552-2018" => Some(100),
        _ if slug.starts_with("2200m") || slug.starts_with("2200p") => Some(200),
        _ => None,
    }
}

#[test]
fn every_added_row_prints_inside_its_table() {
    let mut failures = Vec::new();
    let mut waiting = BTreeSet::new();
    let mut checked = 0usize;
    let mut sheets = BTreeSet::new();
    for slug in crate::embedded_slugs() {
        let data = crate::embedded_sheet(slug).expect("embedded sheet");
        let (fields, _) = added_fields(&data, 1, &mut BTreeSet::new());
        if crate::grow::grow_sheet(&data, &fields).is_some() {
            eprintln!("{slug} grows");
        }
        for extra in [1, 3, 10, 15, 27, 40].into_iter().chain(most_added(slug)) {
            let (values, found) = grow_failures(&data, extra, &mut waiting);
            if values > 0 {
                sheets.insert(slug);
            }
            checked += values;
            failures.extend(found);
        }
    }
    eprintln!(
        "added rows: {checked} values on {} sheets; tables waiting for their map: {}",
        sheets.len(),
        waiting.iter().cloned().collect::<Vec<_>>().join(", ")
    );
    assert!(checked > 0, "no added rows were exercised");
    assert!(waiting.is_empty(), "tables that do not grow: {waiting:?}");
    assert!(
        failures.is_empty(),
        "added rows outside their table ({} total):\n  - {}",
        failures.len(),
        failures.join("\n  - ")
    );
}

/// A "(specify)" field that added rows push onto a lettered page grows
/// there: 2000-OT's Schedule 2 Others, pushed onto Page 2-A by
/// Schedule 1.A's rows, prints its long text whole on that page.
#[test]
fn a_specify_field_pushed_onto_a_lettered_page_prints_its_long_text_there() {
    let data = crate::embedded_sheet("2000-ot-2018").expect("embedded sheet");
    let (mut fields, _) = added_fields(&data, 40, &mut BTreeSet::new());
    let key = "frm2000OT:Sched2:txtOthers";
    let words: Vec<String> = (1..=24).map(|n| format!("WORD{n:02}")).collect();
    fields.insert(key.to_owned(), words.join(" "));
    let filled = crate::fill_sheet(&data, &fields).expect("fill");
    let mut on_pages = String::new();
    let mut field_pages = BTreeSet::new();
    for (paper_index, paper) in filled.papers.iter().enumerate() {
        for (page_index, page) in paper.pages.iter().enumerate() {
            for cell in &page.cells {
                if cell.cell.writer_key == key {
                    field_pages.insert((paper_index, page_index));
                }
                for run in &cell.runs {
                    on_pages.push_str(&run.text.text);
                    on_pages.push(' ');
                }
            }
            for caption in &page.captions {
                on_pages.push_str(&caption.text);
                on_pages.push(' ');
            }
        }
    }
    let printed = data.papers[1].pages.len();
    assert!(
        !field_pages.is_empty()
            && field_pages
                .iter()
                .all(|&(paper, page)| paper == 1 && page >= printed),
        "the Others field prints on {field_pages:?}, not on a lettered page"
    );
    let missing: Vec<&String> = words
        .iter()
        .filter(|word| !on_pages.contains(word.as_str()))
        .collect();
    assert!(missing.is_empty(), "words left off the pages: {missing:?}");
    let on_strips = filled
        .papers
        .iter()
        .flat_map(|paper| &paper.strips)
        .any(|strip| {
            strip
                .cells
                .iter()
                .flat_map(|cell| &cell.runs)
                .any(|run| run.text.text.contains("WORD"))
        });
    assert!(
        !on_strips,
        "the Others text is continued on an additional sheet"
    );
}

/// A popup holding only the anchor's own row adds nothing: the anchor
/// prints that row.
#[test]
fn a_popup_with_only_the_anchors_row_grows_nothing() {
    for rows in crate::added_rows::ADDED_ROWS
        .iter()
        .filter(|rows| rows.seeded)
    {
        let data = crate::embedded_sheet(rows.slug).expect("embedded sheet");
        let fields: BTreeMap<String, String> = rows
            .print_cells
            .iter()
            .map(|(_, template)| (crate::added_rows::added_key(template, 1), "7".to_owned()))
            .collect();
        assert!(
            crate::grow::grow_sheet(&data, &fields).is_none(),
            "{} {} grows with one popup row",
            rows.slug,
            rows.heading
        );
    }
}

/// 1601-EQ's Part II totals its added rows on a line of their own under
/// item 18, "Other Selected ATC", and numbers them on from the form's six
/// rows: 7 and 8, then item 19.
#[test]
fn added_atc_rows_print_under_their_total_line() {
    let data = crate::embedded_sheet("1601eq-2019").expect("embedded sheet");
    let mut fields = BTreeMap::new();
    for (n, atc, base, rate, withheld) in [
        (6, "WI160", "12,345.68", "2", "246.91"),
        (7, "WC010", "88,888.88", "10", "8,888.89"),
        (8, "WC160", "75,432.10", "2", "1,508.64"),
    ] {
        fields.insert(format!("frm1601EQ:txtAtcCd{n}"), atc.to_owned());
        fields.insert(format!("frm1601EQ:txtTaxBase{n}"), base.to_owned());
        fields.insert(format!("frm1601EQ:txtTaxRate{n}"), rate.to_owned());
        fields.insert(
            format!("frm1601EQ:txtTaxbeWithHeld{n}"),
            withheld.to_owned(),
        );
    }
    let filled = crate::fill_sheet(&data, &fields).expect("fill");
    let page = &filled.papers[0].pages[0];
    let caption_y = |text: &str| {
        page.captions
            .iter()
            .filter(|caption| caption.text.trim() == text)
            .map(|caption| caption.transform[3] * caption.y + caption.transform[5])
            .collect::<Vec<_>>()
    };
    let [label] = caption_y("Other Selected ATC")[..] else {
        panic!(
            "one Other Selected ATC line: {:?}",
            caption_y("Other Selected ATC")
        );
    };
    assert_eq!(
        caption_y("(sum of rows 7 and 8 below, which are part of this line)").len(),
        1
    );
    let [eighteen] = caption_y("18")[..] else {
        panic!("item 18 once");
    };
    // Part I has its own items 7 and 8: the rows are those under item 18.
    let under = |text: &str| -> Vec<f64> {
        caption_y(text)
            .into_iter()
            .filter(|y| *y > eighteen)
            .collect()
    };
    let ([seven], [eight], [nineteen]) = (&under("7")[..], &under("8")[..], &under("19")[..])
    else {
        panic!("rows 7 and 8 and item 19 once each under item 18");
    };
    assert!(
        eighteen < label && label < *seven && seven < eight && eight < nineteen,
        "18 at {eighteen}, the line at {label}, 7 at {seven}, 8 at {eight}, 19 at {nineteen}"
    );
    let total: String = page
        .cells
        .iter()
        .filter(|cell| cell.cell.writer_key.starts_with("grow:subtotal:"))
        .flat_map(|cell| &cell.runs)
        .flat_map(|run| run.text.text.chars())
        .filter(char::is_ascii_digit)
        .collect();
    assert_eq!(total, "1039753", "the line's total");
}

#[test]
fn overflow_pages_are_lettered_after_their_source_page() {
    assert!(overflow_page_label("Page 2-A"));
    assert!(overflow_page_label("Page 12-C"));
    assert!(!overflow_page_label("Page 2"));
    assert!(!overflow_page_label("Add'l Sheet"));
    assert!(overflow_page_label("BIR Form 2550M (ENCS)   Page 2-A"));
}

/// The labels asked for before printing are those the filled form prints: on
/// every sample, and on all sheets with no, a few and many rows added.
#[test]
fn the_page_labels_asked_for_are_those_the_filled_form_prints() {
    let mut cases: Vec<(String, &str, BTreeMap<String, String>)> =
        bir_sheet_test_fixtures::print_map_samples()
            .into_iter()
            .map(|sample| (sample.sample.clone(), sample.slug, sample.fields))
            .collect();
    for slug in crate::embedded_slugs() {
        let sheet = crate::embedded_sheet(slug).expect("sheet");
        for extra in [0, 1, 10, 40] {
            let (fields, _) = added_fields(&sheet, extra, &mut BTreeSet::new());
            cases.push((format!("{slug} +{extra}"), slug, fields));
        }
    }
    let (mut lettered, mut none) = (BTreeSet::new(), 0usize);
    for (name, slug, fields) in &cases {
        let sheet = crate::embedded_sheet(slug).expect("sheet");
        let filled = crate::fill_sheet(&sheet, fields).expect("fill");
        // The whole label, wherever in its caption it stands; a page names
        // itself once.
        let printed: Vec<String> = filled
            .papers
            .iter()
            .flat_map(|paper| &paper.pages)
            .filter_map(|page| {
                page.captions
                    .iter()
                    .find(|caption| overflow_page_label(&caption.text))
                    .map(|caption| {
                        let words: Vec<&str> = caption.text.split_whitespace().collect();
                        let number = words
                            .iter()
                            .position(|word| *word == "Page")
                            .and_then(|at| words.get(at + 1))
                            .expect("a page number");
                        format!("Page {number}")
                    })
            })
            .collect();
        let asked = crate::overflow_page_labels(slug, fields).expect("labels");
        assert_eq!(asked, printed, "{name}");
        // Each is named after the form's own page it carries on.
        let mut own = 0;
        for page in filled.papers.iter().flat_map(|paper| &paper.pages) {
            let label = page
                .captions
                .iter()
                .find(|caption| overflow_page_label(&caption.text));
            match label {
                None => own += 1,
                Some(label) => assert!(
                    label.text.contains(&format!("Page {own}-")),
                    "{name}: {:?} after page {own}",
                    label.text
                ),
            }
        }
        if asked.is_empty() {
            none += 1;
        } else {
            lettered.insert(*slug);
        }
    }
    assert!(lettered.len() > 20, "lettered pages on {lettered:?}");
    assert!(none > 44, "{none} forms keep to their own pages");
}

/// The app asks for the page labels after every edit of a return: the answer
/// fills no sheet, whether the return keeps to its own pages or not, and one
/// whose texts all fit one line puts no value in its box for it. Printing
/// fills the sheet once, however many rows and pages it adds.
#[test]
fn asking_for_the_page_labels_fills_no_sheet() {
    let sheets_filled = || crate::fill::SHEETS_FILLED.with(std::cell::Cell::get);
    let passes = || crate::fill::PASSES.with(std::cell::Cell::get);
    let mut forms = BTreeSet::new();
    let (mut at_once, mut lettered) = (BTreeSet::new(), 0);
    for sample in bir_sheet_test_fixtures::print_map_samples() {
        let before = (sheets_filled(), passes());
        let labels = crate::overflow_page_labels(sample.slug, &sample.fields).expect("labels");
        assert_eq!(sheets_filled(), before.0, "{}", sample.sample);
        if passes() == before.1 {
            at_once.insert(sample.sample.clone());
        }
        lettered += usize::from(!labels.is_empty());
        let sheet = crate::embedded_sheet(sample.slug).expect("sheet");
        crate::fill_sheet(&sheet, &sample.fields).expect("fill");
        assert_eq!(sheets_filled(), before.0 + 1, "{}", sample.sample);
        forms.insert(sample.slug);
    }
    assert_eq!(forms.len(), crate::embedded_slugs().len());
    assert!(lettered > 10, "{lettered} samples");
    assert!(
        at_once.len() > 200,
        "{} samples: {at_once:?}",
        at_once.len()
    );
}

/// Gives every box the lettered pages of a grown sheet repeat a value.
fn fill_header(sheet: &SheetData, fields: &mut BTreeMap<String, String>) {
    let Some(grown) = crate::grow::grow_sheet(sheet, fields) else {
        return;
    };
    let cells = || {
        grown
            .data
            .papers
            .iter()
            .flat_map(|paper| &paper.pages)
            .flat_map(|page| &page.cells)
    };
    let repeated: BTreeSet<&str> = cells()
        .filter_map(|cell| Some(cell.id.split_once('@')?.0))
        .collect();
    let holds = |ids: &[String]| ids.iter().any(|id| repeated.contains(id.as_str()));
    let writer = &sheet.writer_cells;
    let mut values: Vec<(&str, &str)> = Vec::new();
    values.extend(
        writer
            .date_joins
            .iter()
            .filter(|join| repeated.contains(join.mm_html_id.as_str()))
            .map(|join| (join.writer_key.as_str(), "06/15/2025")),
    );
    values.extend(
        writer
            .joins
            .iter()
            .filter(|join| holds(&join.html_ids))
            .map(|join| (join.writer_key.as_str(), "123456789")),
    );
    let checks = crate::fill::x_mark_boxes(sheet);
    for cell in cells().filter(|cell| repeated.contains(cell.id.as_str())) {
        let value = if checks.contains(cell.id.as_str()) {
            "X"
        } else if cell.w < 20.0 {
            "1"
        } else {
            "123"
        };
        values.extend(cell.inputs.iter().map(|input| (input.name.as_str(), value)));
    }
    for (key, value) in values {
        fields
            .entry(key.to_string())
            .or_insert_with(|| value.to_string());
    }
}

/// The cells of a sheet a value prints in.
fn value_cells(sheet: &SheetData) -> BTreeSet<&str> {
    let writer = &sheet.writer_cells;
    let joined = writer
        .joins
        .iter()
        .map(|join| &join.html_ids)
        .chain(writer.xbox_joins.iter().map(|join| &join.html_ids))
        .flatten()
        .chain(writer.date_joins.iter().map(|join| &join.mm_html_id))
        .chain(writer.derived_joins.iter().map(|join| &join.html_id))
        .map(String::as_str);
    let own = sheet
        .papers
        .iter()
        .flat_map(|paper| &paper.pages)
        .flat_map(|page| &page.cells)
        .filter(|cell| !cell.inputs.is_empty())
        .map(|cell| cell.id.as_str());
    joined.chain(own).collect()
}

/// A lettered page's header prints what its source page's prints, in every
/// box; a long name as much of it as one line holds.
#[test]
fn a_lettered_page_repeats_every_header_value() {
    let mut faults = Vec::new();
    let mut repeated = 0usize;
    let (mut lettered, mut repeating) = (BTreeSet::new(), BTreeSet::new());
    let mut cases: Vec<(String, &'static str, BTreeMap<String, String>)> =
        bir_sheet_test_fixtures::print_map_samples()
            .into_iter()
            .map(|sample| (sample.sample.clone(), sample.slug, sample.fields))
            .collect();
    for slug in crate::embedded_slugs() {
        let sheet = crate::embedded_sheet(slug).expect("sheet");
        let (mut fields, _) = added_fields(&sheet, 40, &mut BTreeSet::new());
        fill_header(&sheet, &mut fields);
        cases.push((format!("{slug} +40"), slug, fields));
    }
    for (name, slug, fields) in &cases {
        let sheet = crate::embedded_sheet(slug).expect("sheet");
        let filled = crate::fill_sheet(&sheet, fields).expect("fill");
        let pages: Vec<_> = filled
            .papers
            .iter()
            .flat_map(|paper| &paper.pages)
            .collect();
        let text = |cell: &crate::model::FilledCell| -> String {
            cell.runs.iter().map(|run| run.text.text.as_str()).collect()
        };
        let printed: BTreeMap<&str, String> = pages
            .iter()
            .flat_map(|page| &page.cells)
            .map(|cell| (cell.cell.id.as_str(), text(cell)))
            .collect();
        let takes_value = value_cells(&sheet);
        for (id, copy) in &printed {
            let Some((source, _)) = id.split_once('@') else {
                continue;
            };
            // A header of captions alone (2550M's and 2552's page 2) repeats
            // no value.
            if takes_value.contains(source) {
                lettered.insert(*slug);
            }
            if !copy.is_empty() {
                repeated += 1;
                repeating.insert(*slug);
            }
            // A name too long for the header's box ends in "...".
            let own = printed.get(source).map(|own| own.replace('\n', " "));
            let shortened = copy.strip_suffix("...").is_some_and(|start| {
                start.len() >= 10 && own.as_ref().is_some_and(|own| own.starts_with(start))
            });
            if own.as_ref() != Some(copy) && !shortened {
                faults.push(format!(
                    "{name}: {source} prints {:?}, {id} {copy:?}",
                    printed.get(source)
                ));
            }
        }
    }
    eprintln!(
        "{repeated} header values repeated on {} forms",
        repeating.len()
    );
    assert_eq!(
        repeating, lettered,
        "a form's repeated header boxes stay blank"
    );
    assert!(
        faults.is_empty(),
        "{} faults:\n{}",
        faults.len(),
        faults.join("\n")
    );
}

/// The text of every printed cell `ids` names, in page order.
fn printed_text(filled: &FilledSheet, ids: &[String]) -> String {
    filled
        .papers
        .iter()
        .flat_map(|paper| &paper.pages)
        .flat_map(|page| &page.cells)
        .filter(|cell| ids.contains(&cell.cell.id))
        .flat_map(|cell| cell.runs.iter().map(|run| run.text.text.as_str()))
        .collect()
}

/// An added row prints a value as its table's anchor row prints the same
/// value over it, in every column of every table that grows: the same text,
/// on the same side of its box, starting or ending at the same place and in
/// the same size. Whole pesos, an amount that keeps its centavos, a count and
/// words.
#[test]
fn an_added_rows_amount_prints_as_its_tables_own_rows_print_the_same_amount() {
    let (mut checked, mut sheets, mut failures) = (0usize, BTreeSet::new(), Vec::new());
    for slug in crate::embedded_slugs() {
        let sheet = crate::embedded_sheet(slug).expect("sheet");
        let (rows, _) = added_fields(&sheet, 2, &mut BTreeSet::new());
        let Some(grown) = crate::grow::grow_sheet(&sheet, &rows) else {
            continue;
        };
        let (own, copied) = (every_cell_key(&sheet), every_cell_key(&grown.data));
        let dates: BTreeSet<&str> = sheet
            .writer_cells
            .date_joins
            .iter()
            .map(|join| join.writer_key.as_str())
            .collect();
        // Each anchor cell with its copies: (anchor id, its key, copy id, its key).
        let pairs: Vec<(&str, &str, &str, &str)> = copied
            .iter()
            .filter_map(|(id, key)| {
                let (source, ..) = copied_from(id)?;
                Some((source, own.get(source)?.as_str(), id.as_str(), key.as_str()))
            })
            .filter(|(_, anchor, ..)| !dates.contains(anchor))
            .collect();
        // What each cell prints and where, by cell id: its text and, for each
        // run, its side, the edge it stands on and its size, in 0.1 pt.
        type Shown = (String, Vec<(String, i64, i64)>);
        let shown = |fields: &BTreeMap<String, String>| -> BTreeMap<String, Shown> {
            crate::fill_sheet(&sheet, fields)
                .unwrap_or_else(|error| panic!("{slug}: {error:?}"))
                .papers
                .iter()
                .flat_map(|paper| &paper.pages)
                .flat_map(|page| &page.cells)
                .map(|cell| {
                    let runs = cell.runs.iter().map(|run| run.text.text.as_str());
                    let places = cell.runs.iter().map(|run| {
                        let text = &run.text;
                        let edge = match text.align {
                            crate::TextAlign::Right => text.x + text.w,
                            crate::TextAlign::Left => text.x,
                            _ => text.x + text.w / 2.0,
                        };
                        let tenths = |value: f64| (value * 10.0).round() as i64;
                        (
                            format!("{:?}", text.align),
                            tenths(edge + text.transform[4]),
                            tenths(text.size),
                        )
                    });
                    (cell.cell.id.clone(), (runs.collect(), places.collect()))
                })
                .collect()
        };
        for raw in ["     500", "2005.20", "1,000.00", "1000", "SAMPLE"] {
            let mut fields = rows.clone();
            for (_, anchor, _, key) in &pairs {
                fields.insert(anchor.to_string(), raw.to_string());
                fields.insert(key.to_string(), raw.to_string());
            }
            let cells = shown(&fields);
            for (source, _, copy, key) in &pairs {
                let (wanted, shown) = (cells.get(*source), cells.get(*copy));
                checked += 1;
                sheets.insert(slug);
                // 1702-MX's Schedule 6 prints the row's number in the box of its
                // description, which starts after the added row's longer one.
                let after_number = slug == "1702mx-2018c"
                    && key.ends_with("Col1")
                    && wanted.map(|(text, _)| text) == shown.map(|(text, _)| text);
                if wanted != shown && !after_number {
                    failures.push(format!(
                        "{slug}: {raw:?} in {key} prints {shown:?}, its table's row {wanted:?}"
                    ));
                }
            }
        }
    }
    assert!(
        checked > 1000,
        "only {checked} values on {} sheets",
        sheets.len()
    );
    assert!(
        failures.is_empty(),
        "{} added values print another way:\n  {}",
        failures.len(),
        failures.join("\n  ")
    );
}

/// The mark in a check box, or the letter in a box for one, stands in an
/// added row where it stands in the table's own row, however long the added
/// row's number is.
#[test]
fn an_added_rows_mark_stands_where_its_tables_own_row_has_it() {
    let (mut places, mut failures) = (BTreeSet::new(), Vec::new());
    for slug in crate::embedded_slugs() {
        let sheet = crate::embedded_sheet(slug).expect("sheet");
        for rows in [2, 12] {
            let (mut fields, _) = added_fields(&sheet, rows, &mut BTreeSet::new());
            let Some(grown) = crate::grow::grow_sheet(&sheet, &fields) else {
                continue;
            };
            for join in &grown.data.writer_cells.xbox_joins {
                fields.insert(join.writer_key.clone(), "true".to_owned());
            }
            for join in &grown.data.writer_cells.derived_joins {
                if let crate::derived::DerivedJoinOp::Tick { source } = &join.op {
                    fields.insert(source.clone(), "true".to_owned());
                }
            }
            let one_letter: BTreeSet<&str> = grown
                .data
                .papers
                .iter()
                .flat_map(|paper| paper.pages.iter().flat_map(|page| &page.cells))
                .filter(|cell| cell.inputs.iter().any(|input| input.max_length == Some(1)))
                .map(|cell| cell.id.as_str())
                .collect();
            for (id, key) in every_cell_key(&grown.data) {
                if one_letter.contains(id.as_str()) {
                    fields.insert(key, "X".to_owned());
                }
            }
            let filled = crate::fill_sheet(&sheet, &fields)
                .unwrap_or_else(|error| panic!("{slug}: {error:?}"));
            // The letters of each such cell: which, how far from the cell's
            // left and top edges, and their size, in 0.01 pt.
            let hundredths = |value: f64| (value * 100.0).round() as i64;
            let shown: BTreeMap<&str, BTreeSet<(&str, i64, i64, i64)>> = filled
                .papers
                .iter()
                .flat_map(|paper| paper.pages.iter().flat_map(|page| &page.cells))
                .filter(|cell| one_letter.contains(cell.cell.id.as_str()))
                .map(|cell| {
                    let letters = cell.runs.iter().filter(|run| !run.text.text.is_empty());
                    let letters = letters.map(|run| {
                        let text = &run.text;
                        (
                            text.text.as_str(),
                            hundredths(text.x + text.w / 2.0 + text.transform[4] - cell.cell.x),
                            hundredths(text.anchor_y + text.transform[5] - cell.cell.y),
                            hundredths(text.size),
                        )
                    });
                    (cell.cell.id.as_str(), letters.collect())
                })
                .collect();
            for (copy, letters) in &shown {
                let Some((source, ..)) = copied_from(copy) else {
                    continue;
                };
                let own = shown.get(source);
                // A box that no value of the return prints in.
                if letters.is_empty() && own.is_some_and(BTreeSet::is_empty) {
                    continue;
                }
                if own != Some(letters) {
                    failures.push(format!(
                        "{slug}, {rows} rows: {copy} prints {letters:?}, its table's row {own:?}"
                    ));
                }
                places.insert((slug, source.to_owned()));
            }
        }
    }
    assert!(
        failures.is_empty(),
        "{} marks of added rows stand in another place:\n  {}",
        failures.len(),
        failures.join("\n  ")
    );
    let place = |slug, cell: &str| (slug, cell.to_owned());
    assert_eq!(
        places,
        BTreeSet::from([
            place("1601-fq-2020", "p1c127"),
            place("1700-2018", "p2c87"),
            place("2200p-2020", "p2c390"),
        ]),
        "the marks compared"
    );
}

#[test]
fn an_added_rows_number_fits_its_column_at_one_size_per_table() {
    let mut checked = BTreeSet::new();
    let mut wide = Vec::new();
    // Each table's numbers (their ids up to the row): size and condensing.
    let mut faces: BTreeMap<String, BTreeSet<(i64, i64)>> = BTreeMap::new();
    for sample in bir_sheet_test_fixtures::print_map_samples() {
        let sheet = crate::embedded_sheet(sample.slug).expect("sheet");
        let Some(grown) = crate::grow::grow_sheet(&sheet, &sample.fields) else {
            continue;
        };
        for page in grown.data.papers.iter().flat_map(|paper| &paper.pages) {
            for text in page.captions.iter().filter(|text| {
                text.id.contains('+')
                    && text.text.contains('.')
                    && text
                        .text
                        .chars()
                        .all(|ch| ch.is_ascii_digit() || ch == '.' || ch.is_ascii_lowercase())
            }) {
                let [a, .., e, _] = text.transform;
                let left = text.x + text.pivot[0] * (1.0 - a) + e;
                let right = left
                    + crate::continuation::arimo_width_pt_weight(
                        &text.text,
                        text.size,
                        text.weight,
                    ) * a;
                let middle = text.transform[3] * (text.y + text.h.max(text.line_height) / 2.0)
                    + text.transform[5];
                let next = page
                    .cells
                    .iter()
                    .filter(|cell| {
                        cell.x > left + 1.0 && cell.y <= middle && cell.y + cell.h >= middle
                    })
                    .map(|cell| cell.x)
                    .chain(page.rules.iter().filter_map(|rule| {
                        // A box or line drawn beside the number bounds it too.
                        let RuleData::Rect(rect) = rule else {
                            return None;
                        };
                        let y0 = rect.matrix[3] * rect.y + rect.matrix[5];
                        let y1 = y0 + rect.matrix[3] * rect.h;
                        let x = rect.matrix[0] * rect.x + rect.matrix[4];
                        (crate::grow::is_dark(&rect.fill)
                            && rect.matrix[0] * rect.w <= 2.0
                            && x > left + 1.0
                            && y0 < middle
                            && y1 > middle)
                            .then_some(x)
                    }))
                    .fold(f64::INFINITY, f64::min);
                checked.insert(format!("{} {}", sample.sample, text.text));
                let table = text
                    .id
                    .rsplit_once('-')
                    .map_or(&*text.id, |(table, _)| table);
                faces
                    .entry(format!("{} {table}", sample.sample))
                    .or_default()
                    .insert((
                        (text.size * 1000.0).round() as i64,
                        (text.transform[0] * 1000.0).round() as i64,
                    ));
                if right > next - 0.5 {
                    wide.push(format!(
                        "{} {:?}: ends at {right:.1}, the next cell starts at {next:.1}",
                        sample.sample, text.text
                    ));
                }
            }
        }
    }
    assert!(
        checked.contains("1701A-122025-joint-many 42.12"),
        "the samples number an added row 42.12"
    );
    assert!(
        wide.is_empty(),
        "numbers wider than their column:\n{}",
        wide.join("\n")
    );
    let mixed: Vec<_> = faces.iter().filter(|(_, faces)| faces.len() > 1).collect();
    assert!(
        mixed.is_empty(),
        "tables numbering at more than one size: {mixed:?}"
    );
}

#[test]
fn an_added_row_counts_on_from_the_ordinal_its_tables_last_row_prints() {
    let mut checked = BTreeSet::new();
    let mut wrong = Vec::new();
    for sample in bir_sheet_test_fixtures::print_map_samples() {
        let sheet = crate::embedded_sheet(sample.slug).expect("sheet");
        let Some(grown) = crate::grow::grow_sheet(&sheet, &sample.fields) else {
            continue;
        };
        let ordinal = |text: &str| -> Option<usize> {
            let digits = text.trim().strip_suffix('.').unwrap_or(text.trim());
            (digits.len() <= 2 && digits.bytes().all(|byte| byte.is_ascii_digit()))
                .then(|| digits.parse().ok())
                .flatten()
        };
        let captions: Vec<_> = grown
            .data
            .papers
            .iter()
            .flat_map(|paper| &paper.pages)
            .flat_map(|page| &page.captions)
            .collect();
        // Each copied ordinal's prints, by the caption it copies and its row.
        let mut tables: BTreeMap<&str, BTreeMap<usize, usize>> = BTreeMap::new();
        for text in &captions {
            let Some((own, added)) = text.id.split_once('+') else {
                continue;
            };
            let Some(printed) = ordinal(&text.text) else {
                continue;
            };
            let row: usize = added
                .rsplit_once('-')
                .and_then(|(_, row)| row.split('@').next()?.parse().ok())
                .expect("an added row's id ends in its row");
            tables.entry(own).or_default().insert(row, printed);
        }
        for (own, rows) in tables {
            let anchor = captions
                .iter()
                .find(|text| text.id == own)
                .and_then(|text| ordinal(&text.text));
            let Some((_, &first)) = rows.iter().next() else {
                continue;
            };
            checked.insert(sample.sample.to_string());
            let counting = rows
                .iter()
                .all(|(&row, &printed)| printed + 1 == first + row);
            if !counting || anchor == Some(first) {
                wrong.push(format!(
                    "{} {own}: {rows:?} after {anchor:?}",
                    sample.sample
                ));
            }
        }
    }
    assert!(
        checked.contains("2200M-03132025"),
        "the 2200-M sample adds rows under an Other Metallic Minerals row 2: {checked:?}"
    );
    assert!(
        wrong.is_empty(),
        "added rows not counting on:\n{}",
        wrong.join("\n")
    );
}

/// 1702-MX Schedule 6: every amount column of an added row (4.1, 4.2, ...)
/// has a cell, and each amount prints exactly once.
#[test]
fn every_1702mx_schedule_6_amount_prints_once() {
    let sheet = crate::embedded_sheet("1702mx-2018c").expect("sheet");
    let mut fields = BTreeMap::new();
    fields.insert(
        "frm1702MX:txtPg3Sc6I4description".to_string(),
        "OTHERS".to_string(),
    );
    let mut amounts = Vec::new();
    for (index, letter) in ["A", "B", "C", "D"].iter().enumerate() {
        let value = format!("{}", 9_100_000 + index);
        fields.insert(format!("frm1702MX:txtPg3Sc6I4C{letter}"), value.clone());
        amounts.push(value);
    }
    for n in 1..=3 {
        fields.insert(
            format!("frm1702MX:txtPg6Sc6_{n}Col1"),
            format!("ADDED INCOME {n}"),
        );
        fields.insert(format!("frm1702MX:txtPg6Sc6_{n}Col2"), format!("RR {n}"));
        for column in 3..=6 {
            let value = format!("{}", 9_200_000 + n * 10 + column);
            fields.insert(format!("frm1702MX:txtPg6Sc6_{n}Col{column}"), value.clone());
            amounts.push(value);
        }
    }
    let filled = crate::fill_sheet(&sheet, &fields).expect("fill");
    let printed: Vec<String> = filled
        .papers
        .iter()
        .flat_map(|paper| &paper.pages)
        .flat_map(|page| &page.cells)
        .map(|cell| {
            digits(
                &cell
                    .runs
                    .iter()
                    .map(|run| run.text.text.as_str())
                    .collect::<String>(),
            )
        })
        .collect();
    let wrong: Vec<String> = amounts
        .iter()
        .filter_map(|amount| {
            let times = printed.iter().filter(|text| *text == amount).count();
            (times != 1).then(|| format!("{amount} prints {times} times"))
        })
        .collect();
    assert_eq!(amounts.len(), 16);
    assert!(
        wrong.is_empty(),
        "Schedule 6 amounts:\n{}",
        wrong.join("\n")
    );
}

fn extent_of(text: &crate::model::TextData) -> (f64, f64) {
    let top = text.transform[3] * text.y + text.transform[5];
    (
        top,
        top + text.line_height.max(text.h) * text.transform[3].abs(),
    )
}

fn bottom_of(page: &crate::model::FormPageData) -> f64 {
    crate::grow::content_bottom(page)
}

/// Lists the first seven items of the 1800's Schedules A and B once more
/// after them, so both hold more items than their ten printed rows.
fn donor_rows_twice(fields: &mut BTreeMap<String, String>) {
    let again: Vec<(String, String)> = fields
        .iter()
        .filter(|(key, _)| key.starts_with("frm1800v2018:sched"))
        .filter_map(|(key, value)| {
            let stem = key.trim_end_matches(|c: char| c.is_ascii_digit());
            let row: usize = key[stem.len()..].parse().ok()?;
            let total = stem.ends_with("txtTotalPayment");
            (row < 7 && !total).then(|| (format!("{stem}{}", row + 7), value.clone()))
        })
        .collect();
    fields.extend(again);
}

/// The samples that grow, two of them with rows enough for a lettered page of
/// their own: (sample, sheet, values, grown sheet).
fn samples_that_grow()
-> impl Iterator<Item = (String, SheetData, BTreeMap<String, String>, SheetData)> {
    let samples = bir_sheet_test_fixtures::print_map_samples().into_iter();
    samples.filter_map(|mut sample| {
        if sample.sample == "1800-03112025" {
            donor_rows_twice(&mut sample.fields);
        }
        let sheet = crate::embedded_sheet(sample.slug).expect("sheet");
        if ["2200M-03132025", "1701A-122025-joint-many"].contains(&sample.sample.as_str()) {
            let (added, _) = added_fields(&sheet, 30, &mut BTreeSet::new());
            for (key, value) in added {
                sample.fields.entry(key).or_insert(value);
            }
        }
        let grown = crate::grow::grow_sheet(&sheet, &sample.fields)?.data;
        Some((sample.sample, sheet, sample.fields, grown))
    })
}

/// Each lettered page with what moved onto it: (sample, page before it,
/// the lettered page, the top of the moved rows).
fn lettered_pages(
    mut each: impl FnMut(&str, f64, &crate::model::FormPageData, &crate::model::FormPageData, f64),
) {
    for (sample, sheet, _, grown) in samples_that_grow() {
        each_lettered_page(&sheet, &grown, |limit, before, page, (start, _)| {
            each(&sample, limit, before, page, start);
        });
    }
}

/// Each lettered page of `grown`, as [`lettered_pages`] gives them.
fn each_lettered_page(
    sheet: &SheetData,
    grown: &SheetData,
    mut each: impl FnMut(f64, &crate::model::FormPageData, &crate::model::FormPageData, (f64, bool)),
) {
    let limit = crate::grow::fill_limit(sheet);
    {
        for paper in &grown.papers {
            for (index, page) in paper.pages.iter().enumerate().skip(1) {
                if !page
                    .captions
                    .iter()
                    .any(|text| overflow_page_label(&text.text))
                {
                    continue;
                }
                let start = page
                    .captions
                    .iter()
                    .filter(|text| !text.id.contains('@'))
                    .map(|text| extent_of(text).0)
                    .chain(
                        page.cells
                            .iter()
                            .filter(|cell| !cell.id.contains('@'))
                            .map(|cell| cell.y),
                    )
                    .fold(f64::INFINITY, f64::min);
                if start.is_finite() {
                    let goes_on = paper.pages.get(index + 1).is_some_and(|next| {
                        let mut texts = next.captions.iter();
                        texts.any(|text| overflow_page_label(&text.text))
                    });
                    each(limit, &paper.pages[index - 1], page, (start, goes_on));
                }
            }
        }
    }
}

/// How much is free on `before` and how tall the first block of `page` is,
/// where that block would have fitted there: the section a cut at a section
/// start moves, else the first row with the boxes and labels that reach under
/// it and the rows under it that hold none of `entries`, such as its total, or
/// that none of the entries `shown` follow. `goes_on` says that another
/// lettered page follows.
fn block_that_fitted(
    limit: f64,
    before: &crate::model::FormPageData,
    page: &crate::model::FormPageData,
    (start, goes_on): (f64, bool),
    (entries, shown): (&BTreeSet<String>, &BTreeSet<String>),
) -> Option<(f64, f64)> {
    let sections = || {
        page.captions
            .iter()
            .filter(|text| !text.id.contains('@') && crate::grow::section_start(&text.text))
            .map(|text| extent_of(text).0)
    };
    let opens_section = sections().any(|top| (top - start).abs() < 6.0);
    let rows = || page.cells.iter().filter(|cell| !cell.id.contains('@'));
    // Rows of labels alone stay with the first row of fields.
    let first_field = rows()
        .filter(|cell| cell.field_kind.is_some() || cell.id.contains('~'))
        .min_by(|a, b| a.y.total_cmp(&b.y))?;
    // The last lines of a text go over with the blank rows under it.
    if first_field.id.contains('~') {
        return None;
    }
    let first_field = first_field.y;
    let parted = |y: f64| {
        rows().any(|cell| cell.y < y - 0.3 && cell.y + cell.h > y + 0.3)
            || page.captions.iter().any(|text| {
                let (top, bottom) = crate::grow::ink_extent(text);
                top < y - 0.3 && bottom > y + 0.3
            })
    };
    // Labels between the last value over `y` and `y` belong to what follows.
    let labels_over = |y: f64| {
        let values = rows().filter(|cell| crate::grow::takes_values(cell));
        let last = values
            .map(|cell| cell.y + cell.h)
            .filter(|foot| *foot <= y + 0.5)
            .fold(0.0, f64::max);
        page.captions.iter().any(|text| {
            let (top, bottom) = extent_of(text);
            !text.text.trim().is_empty() && top >= last - 0.5 && bottom <= y + 0.5
        })
    };
    let entry = |y: f64| {
        rows().any(|cell| {
            let own = cell.id.split(['+', '~']).next().unwrap_or(&cell.id);
            (cell.y - y).abs() < 1.0 && entries.contains(own)
        }) && rows().any(|cell| cell.y > y - 1.0 && shown.contains(&cell.id))
    };
    let next = rows()
        .map(|cell| cell.y)
        .filter(|y| !opens_section && entry(*y) && !labels_over(*y))
        .chain(sections())
        .filter(|y| *y > first_field + 3.0 && *y > start + 3.0 && !parted(*y))
        .fold(f64::INFINITY, f64::min);
    // What goes on over the next page has no end here.
    if next.is_infinite() && (goes_on || bottom_of(page) > limit - 4.0) {
        return None;
    }
    let next = next.min(bottom_of(page));
    let free = limit - bottom_of(before);
    (free > next - start + 0.5).then_some((free, next - start))
}

/// A page keeps what fits: the space left under what it keeps is less than
/// the first block that moved onto its lettered page.
#[test]
fn a_page_keeps_every_block_that_fits_before_its_lettered_page() {
    let (mut checked, mut loose) = (BTreeSet::new(), Vec::new());
    for (sample, sheet, fields, grown) in samples_that_grow() {
        let entries = entry_cells(&sheet);
        let filled = crate::fill_sheet(&sheet, &fields).expect("a filled sheet");
        let shown = shown_entries(&filled, &entries);
        each_lettered_page(&sheet, &grown, |limit, before, page, (start, _)| {
            checked.insert(sample.clone());
            let start = (start, false);
            let block = block_that_fitted(limit, before, page, start, (&entries, &shown));
            if let Some((free, tall)) = block {
                loose.push(format!(
                    "{sample}: {free:.1} free on the page before, the first moved block is {tall:.1} tall"
                ));
            }
        });
    }
    assert!(
        checked.contains("1701A-122025-joint-many"),
        "the 1701-A sample has a lettered page: {checked:?}"
    );
    assert!(
        loose.is_empty(),
        "blocks moved that fit:\n{}",
        loose.join("\n")
    );
}

/// A lettered page that carries on a table's columns shows the text that
/// labels those columns above the moved rows.
#[test]
fn a_lettered_page_shows_the_column_heading_of_the_table_it_continues() {
    let mut checked = BTreeSet::new();
    let mut missing = Vec::new();
    lettered_pages(|sample, _, before, page, start| {
        if page.captions.iter().any(|text| {
            !text.id.contains('@')
                && (extent_of(text).0 - start).abs() < 3.0
                && crate::grow::part_start(&text.text)
        }) {
            return;
        }
        let mut columns: Vec<(f64, f64)> = page
            .cells
            .iter()
            .filter(|cell| {
                !cell.id.contains('@')
                    && cell.field_kind.is_some()
                    && cell.y < start + 60.0
                    && cell.w > 20.0
                    && cell.w < page.width * 0.4
            })
            .map(|cell| (cell.x, cell.x + cell.w))
            .collect();
        columns.sort_by(|a, b| a.0.total_cmp(&b.0));
        columns.dedup_by(|a, b| (a.0 - b.0).abs() < 1.0);
        if columns.is_empty() {
            return;
        }
        let kept = before
            .cells
            .iter()
            .map(|cell| cell.y + cell.h)
            .fold(0.0, f64::max);
        let part = before
            .captions
            .iter()
            .filter(|text| crate::grow::part_start(&text.text))
            .map(|text| extent_of(text).0)
            .filter(|y| *y < kept)
            .fold(f64::NEG_INFINITY, f64::max);
        let mut rows: BTreeMap<i64, (BTreeSet<usize>, Vec<&str>)> = BTreeMap::new();
        for text in &before.captions {
            let (y0, y1) = extent_of(text);
            let middle = crate::grow::caption_middle(text);
            let y = f64::midpoint(y0, y1);
            let in_row = before
                .cells
                .iter()
                .any(|cell| cell.field_kind.is_some() && cell.y < y && cell.y + cell.h > y);
            let Some(column) = columns
                .iter()
                .position(|(x0, x1)| middle > *x0 && middle < *x1)
            else {
                continue;
            };
            if y0 >= part - 0.5 && y1 <= kept && !in_row && !text.text.trim().is_empty() {
                let row = rows.entry((y0 * 2.0).round() as i64).or_default();
                row.0.insert(column);
                row.1.push(text.text.trim());
            }
        }
        let Some((_, labels)) = rows
            .into_values()
            .rev()
            .find(|(labelled, _)| labelled.len() >= columns.len().min(2))
        else {
            return;
        };
        checked.insert(sample.to_string());
        for label in labels {
            let shown = page
                .captions
                .iter()
                .any(|text| text.text.trim() == label && extent_of(text).0 < start);
            if !shown {
                missing.push(format!("{sample}: {label:?}"));
            }
        }
    });
    assert!(
        checked.contains("1701A-122025-joint-many"),
        "the 1701-A sample's Page 2-A carries on Part IV's columns: {checked:?}"
    );
    assert!(
        missing.is_empty(),
        "column headings missing:\n{}",
        missing.join("\n")
    );
}

/// The lines between a table's added rows are the lines between its own rows:
/// a heavier closing line stands under the last added row only.
#[test]
fn added_rows_are_parted_by_the_tables_own_row_lines() {
    let mut heavy = Vec::new();
    for (name, number, least) in [
        ("1707A-12312023", "4.", 20),
        ("1700-2025-others", "4.", 4),
        ("2200M-03132025", "", 6),
    ] {
        let sample = bir_sheet_test_fixtures::print_map_samples()
            .into_iter()
            .find(|sample| sample.sample == name)
            .expect("a sample with added rows");
        let sheet = crate::embedded_sheet(sample.slug).expect("sheet");
        let grown = crate::grow::grow_sheet(&sheet, &sample.fields).expect("added rows");
        let mut parted = 0;
        for page in grown.data.papers.iter().flat_map(|paper| &paper.pages) {
            let numbers = page.captions.iter().filter(|text| {
                let digits = text.text.trim().strip_prefix(number).unwrap_or("-");
                text.id.contains('+')
                    && !digits.is_empty()
                    && digits.bytes().all(|byte| byte.is_ascii_digit())
            });
            for text in numbers {
                let y = extent_of(text).0;
                // The line above an added row: the nearest one over its number.
                let above = page
                    .rules
                    .iter()
                    .filter_map(|rule| match rule {
                        RuleData::Rect(rect)
                            if crate::grow::is_dark(&rect.fill)
                                && rect.h <= 2.0
                                && rect.w > page.width / 2.0 =>
                        {
                            let y0 = rect.matrix[3] * rect.y + rect.matrix[5];
                            (y0 < y && y0 > y - 25.0).then_some((y0, rect.matrix[3] * rect.h))
                        }
                        _ => None,
                    })
                    .max_by(|a, b| a.0.total_cmp(&b.0));
                // The first row of a lettered page stands under a heading.
                let first = page.captions.iter().any(|other| {
                    let end = extent_of(other).1;
                    other.id.ends_with("-heading") && end < y && y - end < 12.0
                });
                if let Some((_, weight)) = above
                    && !first
                {
                    parted += 1;
                    if weight > 0.6 {
                        heavy.push(format!("{name} {} {:?}: {weight:.2}", text.id, text.text));
                    }
                }
            }
        }
        assert!(parted >= least, "{name}: rows with a line above: {parted}");
    }
    assert!(
        heavy.is_empty(),
        "heavy lines between rows:\n{}",
        heavy.join("\n")
    );
}

/// The weight of the heaviest line across at `y` over `x`; none where no line
/// runs there.
fn line_weight(page: &crate::model::FormPageData, x: f64, y: f64) -> Option<f64> {
    page.rules
        .iter()
        .filter_map(|rule| {
            let RuleData::Rect(rect) = rule else {
                return None;
            };
            let [a, _, _, d, e, f] = rect.matrix;
            let (x0, y0, h) = (a * rect.x + e, d * rect.y + f, d * rect.h);
            (crate::grow::is_dark(&rect.fill)
                && h <= 2.5
                && a * rect.w >= 40.0
                && x0 <= x
                && x0 + a * rect.w >= x
                && (y0 + h / 2.0 - y).abs() <= 1.3)
                .then_some(h)
        })
        .reduce(f64::max)
}

/// Every sheet with a table that grows, each table by three rows: the form as
/// printed and as grown.
fn every_grown_sheet() -> Vec<(&'static str, SheetData, SheetData)> {
    crate::embedded_slugs()
        .into_iter()
        .filter_map(|slug| {
            let data = crate::embedded_sheet(slug).expect("embedded sheet");
            let (fields, _) = added_fields(&data, 3, &mut BTreeSet::new());
            let grown = crate::grow::grow_sheet(&data, &fields)?.data;
            Some((slug, data, grown))
        })
        .collect()
}

/// In every table that grows, the lines between the added rows, and the one
/// under the row they follow, are as heavy as the line between the table's own
/// rows; the last added row closes the table as its own last row
/// does.
#[test]
fn every_tables_added_rows_are_parted_by_its_own_row_line() {
    let mut faults = Vec::new();
    let (mut tables, mut lines) = (BTreeSet::new(), 0);
    let sheets = every_grown_sheet();
    for (slug, data, grown) in &sheets {
        let homes: BTreeMap<&str, (&crate::model::FormPageData, &crate::model::CellData)> = data
            .papers
            .iter()
            .flat_map(|paper| &paper.pages)
            .flat_map(|page| {
                page.cells
                    .iter()
                    .map(move |cell| (cell.id.as_str(), (page, cell)))
            })
            .collect();
        for page in grown.papers.iter().flat_map(|paper| &paper.pages) {
            for cell in &page.cells {
                let Some((source, slice, n)) = copied_from(&cell.id) else {
                    continue;
                };
                let (home, own) = homes[source];
                let x = own.x + own.w / 2.0;
                let (Some(over), Some(under)) = (
                    line_weight(home, x, own.y),
                    line_weight(home, x, own.y + own.h),
                ) else {
                    continue;
                };
                let last = !page
                    .cells
                    .iter()
                    .any(|other| other.id == format!("{source}+{slice}-{}", n + 1));
                // The last row on a cut page closes the page's frame.
                if last && !page.cells.iter().any(|other| other.y > cell.y + 1.0) {
                    continue;
                }
                let allowed = if last {
                    over.max(under)
                } else {
                    over.min(under)
                };
                tables.insert(format!("{slug} {slice}"));
                lines += 1;
                match line_weight(page, x, cell.y + cell.h) {
                    Some(weight)
                        if weight >= over.min(under) - 0.2
                            && (weight <= allowed + 0.2 || (last && n < 3)) => {}
                    weight => faults.push(format!(
                        "{slug} {}: under added row {n} {weight:?}, between its own rows {allowed:.2}",
                        cell.id
                    )),
                }
                // The row the added rows follow.
                if n == 1
                    && let Some(anchor) = page.cells.iter().find(|other| other.id == source)
                    && let Some(weight) = line_weight(page, x, anchor.y + anchor.h)
                    && (weight - over.min(under)).abs() > 0.2
                {
                    faults.push(format!(
                        "{slug} {source}: under the row added to {weight:.2}, between its own rows {:.2}",
                        over.min(under)
                    ));
                }
            }
        }
    }
    eprintln!(
        "{lines} lines in {} tables on {} forms",
        tables.len(),
        sheets.len()
    );
    eprintln!(
        "{:?}",
        sheets.iter().map(|(slug, ..)| *slug).collect::<Vec<_>>()
    );
    assert!(
        faults.is_empty(),
        "{} lines out of keeping with their table:\n{}",
        faults.len(),
        faults.join("\n")
    );
}

/// The keyed cell standing right over `cell`, in its column.
fn cell_above<'a>(
    cells: impl Iterator<Item = &'a crate::model::CellData>,
    cell: &crate::model::CellData,
    keyed: impl Fn(&str) -> bool,
) -> Option<&'a crate::model::CellData> {
    let middle = cell.x + cell.w / 2.0;
    cells
        .filter(|other| other.x <= middle && other.x + other.w >= middle)
        .filter(|other| other.y + other.h <= cell.y + 1.0 && keyed(&other.id))
        .max_by(|a, b| (a.y + a.h).total_cmp(&(b.y + b.h)))
}

/// Every total on a page that rows are carried on to is the one filed for its
/// own table: each total of a form is given an amount no other has, and
/// prints it under the last row of the table it closes. No total prints a
/// second time on an additional sheet.
#[test]
fn a_total_carried_on_to_another_page_is_its_own_tables() {
    let (mut faults, mut carried, mut sheets) = (Vec::new(), 0, BTreeSet::new());
    for slug in crate::embedded_slugs() {
        let data = crate::embedded_sheet(slug).expect("embedded sheet");
        let own = every_cell_key(&data);
        for extra in [3, 10, 40] {
            let (mut fields, _) = added_fields(&data, extra, &mut BTreeSet::new());
            if crate::grow::grow_sheet(&data, &fields).is_none() {
                continue;
            }
            let names: BTreeSet<&String> = own
                .values()
                .filter(|key| key.to_ascii_lowercase().contains("tot"))
                .filter(|key| !fields.contains_key(*key))
                .collect();
            let totals: BTreeMap<String, String> = names
                .into_iter()
                .enumerate()
                .map(|(at, key)| (key.clone(), (571_003 + at * 1_009).to_string()))
                .collect();
            for (key, whole) in &totals {
                let (thousands, rest) = whole.split_at(whole.len() - 3);
                fields.insert(key.clone(), format!("{thousands},{rest}.00"));
            }
            let filled = crate::fill_sheet(&data, &fields).expect("fill");
            for page in filled.papers.iter().flat_map(|paper| &paper.pages) {
                let lettered = page
                    .captions
                    .iter()
                    .any(|text| overflow_page_label(&text.text));
                if !lettered {
                    continue;
                }
                let mut shown: BTreeMap<&str, String> = BTreeMap::new();
                for cell in &page.cells {
                    let Some(key) = own
                        .get(&cell.cell.id)
                        .filter(|key| totals.contains_key(*key))
                    else {
                        continue;
                    };
                    let text: String = cell.runs.iter().map(|run| run.text.text.as_str()).collect();
                    shown.entry(key).or_default().push_str(&digits(&text));
                    // It stands under the row it stood under, or a copy of it.
                    let home = data
                        .papers
                        .iter()
                        .flat_map(|paper| &paper.pages)
                        .find(|page| page.cells.iter().any(|other| other.id == cell.cell.id))
                        .expect("the total's own page");
                    let first = home
                        .cells
                        .iter()
                        .find(|other| other.id == cell.cell.id)
                        .expect("the total's cell");
                    let keyed = |id: &str| own.contains_key(id.split('+').next().unwrap_or(id));
                    let over = cell_above(home.cells.iter(), first, keyed);
                    let now =
                        cell_above(page.cells.iter().map(|cell| &cell.cell), &cell.cell, keyed);
                    if let (Some(over), Some(now)) = (over, now)
                        && !now.id.contains('@')
                        && now.id.split('+').next() != Some(over.id.as_str())
                    {
                        faults.push(format!(
                            "{slug} +{extra}: {key} stands under {}, on the form under {}",
                            now.id, over.id
                        ));
                    }
                }
                for (key, text) in shown {
                    carried += 1;
                    sheets.insert(slug);
                    if !text.starts_with(&totals[key]) {
                        faults.push(format!(
                            "{slug} +{extra}: {key} prints {text:?}, filed {}",
                            totals[key]
                        ));
                    }
                }
            }
            let strips = filled.papers.iter().flat_map(|paper| &paper.strips);
            for run in strips
                .flat_map(|strip| &strip.cells)
                .flat_map(|cell| &cell.runs)
            {
                let text = digits(&run.text.text);
                if let Some((key, _)) = totals.iter().find(|(_, whole)| text.starts_with(*whole)) {
                    faults.push(format!(
                        "{slug} +{extra}: {key} prints on a sheet of its own"
                    ));
                }
            }
        }
    }
    eprintln!(
        "{carried} totals carried on, on {} forms: {sheets:?}",
        sheets.len()
    );
    assert!(carried > 50, "only {carried} totals were carried on");
    assert!(
        faults.is_empty(),
        "{} totals out of place:\n{}",
        faults.len(),
        faults.join("\n")
    );
}

/// What an additional sheet calls a value of an added row names that row: the
/// anchor row's label, counted on by as many rows as it stands under it.
#[test]
fn an_added_rows_label_counts_on_from_its_anchors() {
    let row_of = |label: &str| -> Option<(usize, usize)> {
        let at = label.find(" row ")? + 5;
        let digits = label[at..].bytes().take_while(u8::is_ascii_digit).count();
        // A dotted number (4.1) is the row's own.
        let dotted = label[at + digits..].starts_with('.');
        (!dotted).then(|| Some((at, label[at..at + digits].parse().ok()?)))?
    };
    let (mut faults, mut checked) = (Vec::new(), 0);
    for (slug, data, grown) in every_grown_sheet() {
        let own: BTreeMap<&str, &str> = data
            .writer_cells
            .joins
            .iter()
            .flat_map(|join| join.html_ids.iter().zip(std::iter::repeat(&join.printed)))
            .filter_map(|(id, printed)| Some((id.as_str(), printed.as_deref()?)))
            .collect();
        for join in &grown.writer_cells.joins {
            let Some((source, _, n)) = join.html_ids.first().and_then(|id| copied_from(id)) else {
                continue;
            };
            let (Some(anchor), Some(label)) = (own.get(source), join.printed.as_deref()) else {
                continue;
            };
            let (Some((_, from)), Some((_, to))) = (row_of(anchor), row_of(label)) else {
                continue;
            };
            checked += 1;
            if to != from + n {
                faults.push(format!("{slug}: added row {n} of {anchor:?} is {label:?}"));
            }
        }
    }
    eprintln!("{checked} labels of added rows");
    assert!(checked > 100, "only {checked} labels of added rows");
    assert!(faults.is_empty(), "labels:\n{}", faults.join("\n"));
}

/// Every page of every form, blank, filled as its samples are and with added
/// rows, lettered pages included, carries more than its header.
#[test]
fn no_page_holds_only_its_header() {
    let (mut faults, mut pages) = (Vec::new(), 0);
    let mut check = |name: &str, sheet: &SheetData| {
        let count = sheet.papers.len();
        for (index, paper) in sheet.papers.iter().enumerate() {
            if !paper.label.ends_with(&format!(" of {count}")) && paper.label.contains(" of ") {
                faults.push(format!("{name}: {:?} of {count} papers", paper.label));
            }
            for page in &paper.pages {
                pages += 1;
                if crate::page_shape::holds_only_its_header(page) {
                    faults.push(format!("{name}: paper {} holds only a header", index + 1));
                }
            }
        }
    };
    for slug in crate::embedded_slugs() {
        check(slug, &crate::embedded_sheet(slug).expect("embedded sheet"));
    }
    for (slug, _, grown) in every_grown_sheet() {
        check(&format!("{slug} with added rows"), &grown);
    }
    for sample in bir_sheet_test_fixtures::print_map_samples() {
        let sheet = crate::embedded_sheet(sample.slug).expect("embedded sheet");
        if let Some(grown) = crate::grow::grow_sheet(&sheet, &sample.fields) {
            check(&sample.sample, &grown.data);
        }
    }
    eprintln!("{pages} pages");
    assert!(faults.is_empty(), "{}", faults.join("\n"));
}

/// What a lettered page repeats of the page it follows: the form's title with
/// the period row of page 1 or the TIN and name row of the others, and the
/// heading of the table it carries on. Neither holds an item of the form, the
/// header no part or schedule title.
#[test]
fn a_lettered_page_repeats_only_the_header_and_its_tables_heading() {
    let (mut faults, mut pages) = (Vec::new(), 0);
    let mut numbered = BTreeSet::new();
    let mut check = |name: &str, sheet: &SheetData| {
        for page in sheet.papers.iter().flat_map(|paper| &paper.pages) {
            // The header's copies end in the page's own mark, a heading's go
            // on after it.
            let mark = |id: &str| id.rsplit_once('@').map(|(_, mark)| mark.to_owned());
            let header = |id: &str| mark(id).is_some_and(|m| m.bytes().all(|b| b.is_ascii_digit()));
            let texts: Vec<_> = page.captions.iter().filter(|t| header(&t.id)).collect();
            if texts.is_empty() {
                continue;
            }
            pages += 1;
            let first = texts.iter().all(|text| text.id.starts_with("p1t"));
            for text in &texts {
                if crate::grow::section_start(&text.text) {
                    faults.push(format!("{name}: the header holds {:?}", text.text));
                }
            }
            let boxes: Vec<_> = page
                .cells
                .iter()
                .filter(|cell| cell.fillable() && header(&cell.id))
                .collect();
            let top = boxes
                .iter()
                .map(|cell| cell.y)
                .fold(f64::INFINITY, f64::min);
            for cell in &boxes {
                if !first && (cell.y - top).abs() > 1.0 {
                    faults.push(format!("{name}: {} is under the header's row", cell.id));
                }
            }
            // A page number of the page's own stands clear of the lines.
            for label in page
                .captions
                .iter()
                .filter(|text| text.id.ends_with("-page"))
            {
                let (y0, y1) = crate::grow::ink_extent(label);
                // A row too low for the number at its size has it in its middle.
                let clear = crate::grow::LABEL_TIGHT_PT - 0.05;
                let near = page.rules.iter().any(|rule| {
                    let (top, bottom) = crate::grow::rule_extent(rule);
                    crate::grow::is_across(rule, page.width)
                        && top < y1 + clear
                        && bottom > y0 - clear
                });
                if near {
                    faults.push(format!("{name}: {:?} stands against a line", label.text));
                }
                let mut others = page.captions.iter().filter(|text| text.id != label.id);
                if let Some(other) = others.find(|text| crate::grow::texts_meet(label, text)) {
                    faults.push(format!(
                        "{name}: {:?} stands on {:?}",
                        label.text, other.text
                    ));
                }
                numbered.insert(name.split(' ').next().unwrap_or_default().to_owned());
            }
            // An item's number stands at the left of its row, before its name.
            let left = page.cells.iter().map(|c| c.x).fold(f64::INFINITY, f64::min);
            let numbers = page.captions.iter().filter(|text| {
                let own = mark(&text.id);
                let repeated = own.as_deref().is_some_and(|mark| {
                    mark.ends_with("-heading")
                        || mark.ends_with("-columns") && !name.contains("long text")
                        || !first && header(&text.id)
                });
                let word = text.text.split_whitespace().next().unwrap_or_default();
                let digits = word.trim_end_matches(|c: char| c.is_ascii_uppercase());
                repeated
                    && text.x + text.transform[4] < left + 20.0
                    && (1..=3).contains(&digits.len())
                    && digits.bytes().all(|b| b.is_ascii_digit())
            });
            for text in numbers {
                faults.push(format!("{name}: {} repeats item {:?}", text.id, text.text));
            }
        }
    };
    // Every table alone, then all together: each length cuts the page in
    // another place.
    for slug in crate::embedded_slugs() {
        let data = crate::embedded_sheet(slug).expect("embedded sheet");
        for rows in [1, 2, 3, 5, 8, 12] {
            let (fields, added) = added_fields(&data, rows, &mut BTreeSet::new());
            let tables: BTreeSet<&str> =
                added.iter().map(|value| value.schedule.as_str()).collect();
            for table in tables {
                let alone: BTreeMap<String, String> = added
                    .iter()
                    .filter(|value| value.schedule == table)
                    .filter_map(|value| Some((value.key.clone(), fields.get(&value.key)?.clone())))
                    .collect();
                if let Some(grown) = crate::grow::grow_sheet(&data, &alone) {
                    check(&format!("{slug} with {rows} rows in {table}"), &grown.data);
                }
            }
            if let Some(grown) = crate::grow::grow_sheet(&data, &fields) {
                check(
                    &format!("{slug} with {rows} rows in every table"),
                    &grown.data,
                );
            }
        }
    }
    // A text of more than a page in the narrowest text box of each page.
    let text_fields = crate::long_text_tests::text_fields();
    let value = crate::long_text_tests::long_text(1, 3000);
    let mut parted = BTreeSet::new();
    for slug in crate::embedded_slugs() {
        let data = crate::embedded_sheet(slug).expect("embedded sheet");
        let mut done = BTreeSet::new();
        for (key, id) in crate::long_text_tests::narrow_boxes(&data, &text_fields[slug]) {
            let page = id.split('c').next().unwrap_or_default();
            if !done.insert(page) {
                continue;
            }
            let fields = BTreeMap::from([(key.clone(), value.clone())]);
            if let Some(grown) = crate::grow::grow_sheet(&data, &fields) {
                if !grown.page_labels.is_empty() {
                    parted.insert(format!("{slug} {page}"));
                }
                check(&format!("{slug} with a long text in {key}"), &grown.data);
            }
        }
    }
    eprintln!("long texts carried on from {} pages", parted.len());
    for page in ["1701-2018 p3", "1701-2018 p4"] {
        assert!(parted.contains(page), "no text of {page} goes on");
    }
    eprintln!("{pages} lettered pages, with a page number of their own on {numbered:?}");
    assert!(!numbered.is_empty(), "no page number was read");
    assert!(pages > 60, "only {pages} lettered pages");
    assert!(faults.is_empty(), "{}", faults.join("\n"));
}

/// Every frame of every form closes with a line as thick as its sides, on the
/// form's own pages and on the ones its added rows are carried on to.
#[test]
fn every_frame_closes_as_thick_as_its_sides() {
    let mut faults = Vec::new();
    let mut check = |name: &str, sheet: &SheetData| {
        for (index, page) in sheet.papers.iter().flat_map(|p| &p.pages).enumerate() {
            for frame in crate::page_shape::thin_closings(&page.rules) {
                faults.push(format!("{name} page {}: {frame}", index + 1));
            }
        }
    };
    for slug in crate::embedded_slugs() {
        check(slug, &crate::embedded_sheet(slug).expect("embedded sheet"));
    }
    for (slug, _, grown) in every_grown_sheet() {
        check(&format!("{slug} with added rows"), &grown);
    }
    assert!(faults.is_empty(), "{}", faults.join("\n"));
}

/// A section ends on one line, as thick as its frame's sides from one side to
/// the other, and the sides end with it.
#[test]
fn a_section_ends_on_one_line_as_thick_as_its_sides() {
    // The form, its page and the top of the line.
    const SECTION_LINES: [(&str, usize, f64); 1] = [
        // The Tax Agent row, the last one of Part II.
        ("0619f-2018", 1, 604.9),
    ];
    let is = |value: f64, expected: f64| (value - expected).abs() < 0.01;
    for (slug, page, top) in SECTION_LINES {
        let name = format!("{slug} page {page} at {top}");
        let sheet = crate::embedded_sheet(slug).expect("embedded sheet");
        let mut pages = sheet.papers.iter().flat_map(|paper| &paper.pages);
        let lines = dark_lines(&pages.nth(page - 1).expect("the page").rules);
        let mut sides = lines.clone();
        sides.retain(|(_, y, w, h)| (1.0..3.0).contains(w) && *y < top && y + h > top);
        sides.sort_by(|a, b| a.0.total_cmp(&b.0));
        let [left, right] = sides[..] else {
            panic!("{name}: the frame's sides are {sides:?}");
        };
        let weight = left.2;
        for (_, y, w, h) in [left, right] {
            assert!(
                is(w, weight) && is(y + h, top + weight),
                "{name}: {sides:?}"
            );
        }
        let mut line = lines.clone();
        line.retain(|(_, y, w, h)| is(*y, top) && *w > 10.0 && *h < 3.0);
        line.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut reach = left.0;
        for (x, _, w, h) in &line {
            assert!(is(*h, weight) && *x < reach + 0.01, "{name}: {line:?}");
            reach = reach.max(x + w);
        }
        assert!(is(reach, right.0 + right.2), "{name}: {line:?}");
    }
}

/// A line across a page has one thickness from end to end, on every page of
/// every form. Three lines of 1701MS hold the frame of a total on a part of
/// their length.
#[test]
fn no_line_across_a_page_is_thick_on_a_part_of_its_length() {
    const TOTALS: [&str; 3] = [
        "1701ms-2024 page 1 at 606.0",
        "1701ms-2024 page 1 at 620.5",
        "1701ms-2024 page 1 at 636.4",
    ];
    let (mut uneven, mut across) = (Vec::new(), 0);
    for slug in crate::embedded_slugs() {
        let sheet = crate::embedded_sheet(slug).expect("embedded sheet");
        for (index, page) in sheet.papers.iter().flat_map(|p| &p.pages).enumerate() {
            let mut lines = dark_lines(&page.rules);
            lines.retain(|(_, _, w, h)| *w > 8.0 && *h < 2.6);
            lines.sort_by(|a, b| a.1.total_cmp(&b.1));
            for line in lines.chunk_by(|a, b| b.1 - a.1 < 0.1) {
                let from = line.iter().map(|piece| piece.0).fold(f64::MAX, f64::min);
                let to = line
                    .iter()
                    .map(|piece| piece.0 + piece.2)
                    .fold(0.0, f64::max);
                if to - from < page.width * 0.6 {
                    continue;
                }
                across += 1;
                let thick: Vec<_> = line.iter().filter(|piece| piece.3 >= 1.0).collect();
                let bare = line.iter().filter(|piece| piece.3 < 0.8).any(|thin| {
                    !thick.iter().any(|over| {
                        over.0 < thin.0 + 0.6 && over.0 + over.2 > thin.0 + thin.2 - 0.6
                    })
                });
                if !thick.is_empty() && bare {
                    uneven.push(format!("{slug} page {} at {:.1}", index + 1, line[0].1));
                }
            }
        }
    }
    eprintln!("{across} lines across a page");
    assert!(across > 4000, "only {across} lines across a page");
    assert_eq!(uneven, TOTALS);
}

/// The black lines of a page: left, top, width and height.
fn dark_lines(rules: &[RuleData]) -> Vec<(f64, f64, f64, f64)> {
    rules
        .iter()
        .filter_map(|rule| match rule {
            RuleData::Rect(rect) if crate::grow::is_dark(&rect.fill) => {
                let (x0, x1) = crate::grow::rect_across(rect);
                let (y0, y1) = crate::grow::rule_extent(rule);
                Some((x0, y0, x1 - x0, y1 - y0))
            }
            _ => None,
        })
        .collect()
}

/// The lowest end of a page's upright lines.
fn page_foot(rules: &[RuleData]) -> f64 {
    dark_lines(rules)
        .iter()
        .filter(|(_, _, w, h)| *w <= 2.0 && *h > 10.0)
        .map(|(_, y, _, h)| y + h)
        .fold(0.0, f64::max)
}

/// The sides of a frame that end at the foot of a page on no visible line as
/// heavy as they are.
pub(crate) fn open_sides(rules: &[RuleData]) -> Vec<String> {
    let lines = dark_lines(rules);
    let foot = page_foot(rules);
    // Whether a shade prints over the line there.
    let covered = |x: f64, y: f64| {
        let last = |dark: bool| {
            rules.iter().rposition(|rule| match rule {
                RuleData::Rect(rect) if crate::grow::is_dark(&rect.fill) == dark => {
                    let (x0, x1) = crate::grow::rect_across(rect);
                    let (y0, y1) = crate::grow::rule_extent(rule);
                    x0 <= x && x1 >= x && y0 <= y && y1 >= y
                }
                _ => false,
            })
        };
        last(false) > last(true)
    };
    lines
        .iter()
        .filter(|(_, y, w, h)| *w >= 0.9 && *w <= 2.0 && *h > 10.0 && y + h > foot - 2.0)
        .filter(|(x, y, w, h)| {
            !lines.iter().any(|(x0, y0, w0, h0)| {
                *w0 > 200.0
                    && *h0 <= 2.0
                    && *h0 >= w - 0.01
                    && !covered(x0 + w0 / 2.0, y0 + h0 / 2.0)
                    && *x0 <= x + w + 0.05
                    && x0 + w0 >= x - 0.05
                    && *y0 <= y + h + 0.5
                    && y0 + h0 >= y + h - 0.5
            })
        })
        .map(|(x, y, _, h)| format!("side x {x:.2} open at y {:.2}", y + h))
        .collect()
}

/// The lines of a page, not across it, that lie along one that is, by their
/// two ends (in tenths of a point).
pub(crate) fn lines_along_page_lines(rules: &[RuleData], width: f64) -> BTreeSet<(i64, i64)> {
    let lines = dark_lines(rules);
    let across = |line: &(f64, f64, f64, f64)| line.2 >= width / 2.0 && line.3 <= 2.5;
    lines
        .iter()
        .filter(|line| !across(line) && line.2 > 20.0 && line.3 <= 2.5)
        .filter(|(x, y, w, h)| {
            lines.iter().filter(|line| across(line)).any(|page_line| {
                let (x0, y0, w0, h0) = page_line;
                y - 0.3 < y0 + h0 && y + h + 0.3 > *y0 && *x < x0 + w0 && x + w > *x0
            })
        })
        .map(|(x, _, w, _)| ((x * 10.0).round() as i64, ((x + w) * 10.0).round() as i64))
        .collect()
}

/// The page a lettered page follows ends as the form's own pages do: its
/// frame's sides meet a line as heavy as they are, and no heading stands at
/// its foot without the rows it heads.
#[test]
fn a_page_before_its_lettered_page_closes_its_frame_under_its_last_row() {
    let mut checked = BTreeSet::new();
    let mut faults = Vec::new();
    lettered_pages(|sample, _, before, page, start| {
        checked.insert(sample.to_string());
        let foot = page_foot(&before.rules);
        faults.extend(
            open_sides(&before.rules)
                .into_iter()
                .map(|side| format!("{sample}: {side}")),
        );
        let last_field = before
            .cells
            .iter()
            .filter(|cell| crate::grow::takes_values(cell))
            .map(|cell| cell.y + cell.h)
            .fold(0.0, f64::max);
        let opens_section = page.captions.iter().any(|text| {
            !text.id.contains('@')
                && (extent_of(text).0 - start).abs() < 3.0
                && crate::grow::section_start(&text.text)
        });
        for text in &before.captions {
            let (y0, y1) = extent_of(text);
            // The page's notes stand under its last line.
            if y0 >= last_field - 0.5
                && y1 <= foot + 0.5
                && !text.text.trim().is_empty()
                && (!opens_section || crate::grow::section_start(&text.text))
            {
                faults.push(format!("{sample}: {:?} without its rows", text.text));
            }
        }
    });
    assert!(checked.len() >= 14, "samples checked: {checked:?}");
    assert!(faults.is_empty(), "page feet:\n{}", faults.join("\n"));
}

/// 1800 prints ten rows in Schedule A and in both parts of Schedule B: items
/// 6 to 10 print in them, and only an eleventh adds a row.
#[test]
fn donor_items_fill_the_ten_printed_rows_before_a_row_is_added() {
    let sheet = crate::embedded_sheet("1800-2018").expect("sheet");
    let columns = [
        ("schedA:txtParticulars", false),
        ("schedA:txtFairMarketValue", true),
        ("schedB1:txtOCT", false),
        ("schedB1:txtTaxDecNo", false),
        ("schedB1:txtLocation", false),
        ("schedB1:txtLotImprovement", false),
        ("schedB1:txtClassification", false),
        ("schedB2:txtArea", false),
        ("schedB2:txtFTD", true),
        ("schedB2:txtFMVperTDperBIRZonalValue", true),
        ("schedB2:txtFairMarketValue", true),
    ];
    let items = |count: usize| -> BTreeMap<String, String> {
        (0..count)
            .flat_map(|row| {
                columns
                    .iter()
                    .enumerate()
                    .map(move |(column, (stem, amount))| {
                        let value = if *amount {
                            format!("{}.00", 100 + row * 20 + column)
                        } else {
                            format!("R{row}C{column}")
                        };
                        (format!("frm1800v2018:{stem}{row}"), value)
                    })
            })
            .collect()
    };
    assert!(
        crate::grow::grow_sheet(&sheet, &items(10)).is_none(),
        "ten items add no row"
    );
    let filled = crate::fill_sheet(&sheet, &items(10)).expect("fill");
    assert_eq!(filled.papers.len(), sheet.papers.len());
    // A cell keyed both itself and by its join counts once.
    let own_cells = |data: &SheetData| -> BTreeMap<String, Vec<String>> {
        key_cells(data)
            .into_iter()
            .map(|(key, ids)| {
                let ids: BTreeSet<String> = ids.into_iter().collect();
                (key, ids.into_iter().collect())
            })
            .collect()
    };
    let printed = own_cells(&sheet);
    for (key, value) in items(10) {
        let ids = &printed[&key];
        assert_eq!(ids.len(), 1, "{key} prints once");
        assert_eq!(
            printed_text(&filled, ids).replace(',', ""),
            value,
            "{key} in {ids:?}"
        );
    }
    // The rows of a column stand under each other, one row apart.
    let place: BTreeMap<&str, (f64, f64)> = sheet
        .papers
        .iter()
        .flat_map(|paper| &paper.pages)
        .flat_map(|page| &page.cells)
        .map(|cell| (cell.id.as_str(), (cell.x, cell.y)))
        .collect();
    for (stem, _) in columns {
        let rows: Vec<(f64, f64)> = (0..10)
            .map(|row| place[printed[&format!("frm1800v2018:{stem}{row}")][0].as_str()])
            .collect();
        for pair in rows.windows(2) {
            let ((x0, y0), (x1, y1)) = (pair[0], pair[1]);
            assert!(
                (x0 - x1).abs() < 0.1 && y1 - y0 > 5.0 && y1 - y0 < 15.0,
                "{stem}: {rows:?}"
            );
        }
    }

    let grown = crate::grow::grow_sheet(&sheet, &items(11)).expect("an eleventh item adds a row");
    let cells = own_cells(&grown.data);
    for (stem, _) in columns {
        let added = &cells[&format!("frm1800v2018:{stem}10")];
        assert!(
            added.len() == 1 && added[0].contains('+'),
            "{stem}10 prints in an added row: {added:?}"
        );
        assert!(!cells.contains_key(&format!("frm1800v2018:{stem}11")));
    }
}

/// A table's last keyed row is the last one the form prints, so an added row
/// never stands under rows left blank. The form named here prints rows its
/// official page has no field for and no way to add.
#[test]
fn no_table_that_grows_leaves_a_printed_row_blank_under_its_last() {
    let mut blank = BTreeSet::new();
    let mut tables = 0;
    for slug in bir_sheet_test_fixtures::print_map_samples()
        .iter()
        .map(|sample| sample.slug)
        .collect::<BTreeSet<_>>()
    {
        let data = crate::embedded_sheet(slug).expect("sheet");
        let keys = cell_keys(&data);
        let printed = key_cells(&data);
        let parsed: Value = serde_json::to_value(&data.writer_cells).unwrap();
        for spec in discover_schedules(&parsed) {
            tables += 1;
            for column in &spec.columns {
                let last = format!("{}{}", column.stem, column.end_idx);
                let ids: BTreeSet<&String> = printed.get(&last).into_iter().flatten().collect();
                for page in data.papers.iter().flat_map(|paper| &paper.pages) {
                    for cell in page.cells.iter().filter(|cell| ids.contains(&cell.id)) {
                        let under = page.cells.iter().any(|other| {
                            other.fillable()
                                && !keys.contains_key(&other.id)
                                && (other.x - cell.x).abs() < 1.0
                                && (other.w - cell.w).abs() < 1.0
                                && (other.y - cell.y - cell.h).abs() < 2.0
                        });
                        if under {
                            blank.insert(slug);
                        }
                    }
                }
            }
        }
    }
    assert!(tables >= 40, "tables checked: {tables}");
    assert_eq!(
        blank,
        BTreeSet::from(["1602q-2019"]),
        "forms with a printed row no item fills"
    );
}

/// Added rows a cut takes off the label cell merged over their group show
/// its label again, beside the first row of the lettered page.
#[test]
fn rows_carried_on_show_the_label_of_their_group() {
    let mut labelled = BTreeMap::new();
    let mut faults = Vec::new();
    lettered_pages(|sample, _, _, page, start| {
        for text in page
            .captions
            .iter()
            .filter(|text| text.id.ends_with("-label"))
        {
            labelled.insert(sample.to_string(), text.text.trim().to_string());
            let (y0, y1) = extent_of(text);
            let row = page
                .cells
                .iter()
                .filter(|cell| cell.id.contains('+') && (cell.y - start).abs() < 1.0)
                .map(|cell| (cell.x, cell.y + cell.h))
                .reduce(|a, b| (a.0.min(b.0), a.1.max(b.1)));
            let beside = row.is_some_and(|(x, bottom)| {
                y0 >= start && y1 <= bottom && crate::grow::caption_middle(text) < x
            });
            if !beside {
                faults.push(format!(
                    "{sample}: {:?} at {y0:.2}, rows from {start:.2}",
                    text.text
                ));
            }
            let over = page.captions.iter().any(|other| {
                let (top, bottom) = extent_of(other);
                other.id != text.id
                    && top < y1 - 0.5
                    && bottom > y0 + 0.5
                    && (crate::grow::caption_middle(other) - crate::grow::caption_middle(text))
                        .abs()
                        < 20.0
            });
            if over {
                faults.push(format!("{sample}: {:?} over another caption", text.text));
            }
        }
    });
    assert_eq!(
        labelled,
        BTreeMap::from([("2200M-03132025".to_string(), "XM060".to_string())]),
        "samples whose rows carry a group's label on"
    );
    assert!(faults.is_empty(), "labels:\n{}", faults.join("\n"));
}

/// The lines between added rows are as thick as the form draws them: no row's
/// ground covers the line over it.
#[test]
fn an_added_row_keeps_the_line_over_it_whole() {
    use crate::long_text_tests::covered_lines;
    let (mut faults, mut pages) = (Vec::new(), 0);
    for slug in crate::embedded_slugs() {
        let data = crate::embedded_sheet(slug).expect("embedded sheet");
        let own = data.papers.iter().flat_map(|paper| &paper.pages);
        let known: BTreeSet<String> = own.flat_map(covered_lines).collect();
        for extra in [1, 3, 14] {
            let (fields, _) = added_fields(&data, extra, &mut BTreeSet::new());
            let Some(grown) = crate::grow::grow_sheet(&data, &fields) else {
                continue;
            };
            for page in grown.data.papers.iter().flat_map(|paper| &paper.pages) {
                pages += 1;
                for line in covered_lines(page).difference(&known) {
                    faults.push(format!("{slug} {extra}: the line {line} is covered"));
                }
            }
        }
    }
    assert!(pages > 150, "{pages} pages");
    assert!(faults.is_empty(), "{}", faults.join("\n"));
}
