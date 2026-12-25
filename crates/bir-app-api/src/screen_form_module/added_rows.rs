//! A table's "Add row" opens the first row the screen shows blank, and the
//! filer types a new row there. A write into that row may only add it: when
//! it changed any other row the filer can write (the blank row was really a
//! row the draft holds, shown empty), every edited box of that row is
//! refused together and the draft keeps every row as it was. Rows that
//! re-sort (1601EQ's ATCs) or move to another table of the same columns
//! (1700's Item 4 to row 4_1) still count as kept: a kept row is one whose
//! boxes still read the same in a table with the same columns (an amount by
//! its value, text whatever its case: the upload writes some rows in
//! capitals), as many times as before.
//!
//! The screen's own reading decides what is blank and what a row holds, as
//! the table draws it (`emptyCell` and the row summary in the page's
//! `rows.tsx`): drawn columns only, a zero amount and an unticked box are
//! empty. Computed columns are left out of what a row holds, and so are rows
//! the filer cannot write: locked ones and rows the form fills itself (a
//! folded Item 4 reading OTHERS with a subtotal, a mirror row below).
//!
//! Mirrors: a continuation table whose first row is the printed table's
//! last row (1700's row 4_1 is employer 4; the continuation row 1 of 1707's
//! Schedules 2 and 3 and 1707A's Schedules 1 and 2 is the schedule's fourth
//! row; the added rows' row 1 of 2552's three schedules is its fifth) shows
//! that row with its values as soon as the printed table is
//! full, so its Add row opens the row after it. The upload writes the
//! continuation rows only once there are more rows than the printed table
//! holds; until then the printed row's boxes are what the mirror shows.
//! An item that takes added rows ([`PrintedLine`]) is the same with one
//! printed line: row 1 shows the line until a second row joins it.

use std::collections::{BTreeMap, BTreeSet};

use bir_core::forms::agent::{self, AgentFormKind, Binding};
use serde_json::{Map, Value, json};

use super::{schema_entry, values_json};

/// The page's own first box of a table that prints from `derived:` keys
/// (2550Q's "Others (Specify)" popups), by the number its rows print under.
const DERIVED_TABLES: [(&str, &str, &str); 4] = [
    (
        "2550Q",
        "19",
        "frm2550qv2024:totalTaxPayableNo19Description0",
    ),
    (
        "2550Q",
        "42",
        "frm2550qv2024:totalTaxPayableNo42Description0",
    ),
    (
        "2550Q",
        "47",
        "frm2550qv2024:totalTaxPayableNo47Description0",
    ),
    (
        "2550Q",
        "56",
        "frm2550qv2024:totalTaxPayableNo56Description0",
    ),
];

/// Whether the table's first row is added row 1 of `rows`.
fn is_table_of(rows: &bir_sheet::added_rows::AddedRows, first_row: &[Value]) -> bool {
    let holds = |key: &str| first_row.iter().any(|cell| cell == key);
    rows.boxes
        .iter()
        .chain(rows.print_cells)
        .any(|(_, added)| holds(&bir_sheet::added_rows::added_key(added, 1)))
        || DERIVED_TABLES.iter().any(|(code, number, key)| {
            *code == rows.form_code && *number == rows.number && holds(key)
        })
}

/// The added rows' tables name their rows as the paper prints them
/// (`row_numbers`: 4.1, 4.2, …; D.1; 17.1), from the table the print reads.
pub(super) fn number_rows(form: &mut Value, code: &str) {
    let items = form["parts"]
        .as_array_mut()
        .into_iter()
        .flatten()
        .flat_map(|part| part["items"].as_array_mut().into_iter().flatten());
    for item in items {
        let Some(keys) = item["keys"].as_array() else {
            continue;
        };
        let Some(first_row) = keys.first().and_then(Value::as_array) else {
            continue;
        };
        let Some(rows) =
            bir_sheet::added_rows::added_rows(code).find(|rows| is_table_of(rows, first_row))
        else {
            continue;
        };
        let numbers: Vec<String> = (1..=keys.len()).map(|n| rows.number(n)).collect();
        item["row_numbers"] = json!(numbers);
    }
}

/// A printed schedule's last row and the continuation table's first row,
/// which hold the same draft row (`rows` its array), from the table the
/// print reads too (`bir_sheet::added_rows`).
struct Mirror {
    rows: &'static str,
    /// The rows the form prints, the last of them mirrored.
    printed_rows: usize,
    /// Whether the page locks the printed row: the filer writes rows 4 on in
    /// the continuation table, so the printed row only ever shows them.
    printed_locked: bool,
    /// Each printed box with its continuation box.
    boxes: Vec<(String, String)>,
}

/// 2552's three schedules share one draft array: the kind of transaction says
/// which of them it is, so the table names it for the print only.
const FORM_2552_ROWS: &str = "schedule";

fn mirror_pairs(kind: AgentFormKind, draft: &Value) -> Vec<Mirror> {
    let of_2552 = kind.form_code() == "2552";
    // 2552 works out a row's tax, and Schedule 1's rate: no part of an entry.
    let entered = |printed: &str| {
        let entry = kind.definition().box_def(printed);
        !of_2552
            || !super::catalogs::inactive_schedule(kind, printed, draft)
                && entry.is_none_or(|entry| !entry.computed)
    };
    bir_sheet::added_rows::added_rows(kind.form_code())
        .map(|rows| Mirror {
            rows: if of_2552 { FORM_2552_ROWS } else { rows.rows },
            printed_rows: rows.printed_rows,
            printed_locked: rows.anchor_locked,
            boxes: if of_2552 {
                rows.print_cells
            } else {
                rows.boxes
            }
            .iter()
            .filter(|(printed, _)| entered(printed))
            .map(|(printed, added)| {
                (
                    (*printed).to_string(),
                    bir_sheet::added_rows::added_key(added, 1),
                )
            })
            .collect(),
        })
        .collect()
}

fn rows_in(draft: &Value, field: &str) -> usize {
    draft
        .get(field)
        .and_then(Value::as_array)
        .map_or(0, Vec::len)
}

/// The screen's values with the continuation table's first row showing the
/// printed last row, while the printed table is exactly full.
pub(crate) fn values(kind: AgentFormKind, draft: &Value, map: &mut BTreeMap<String, String>) {
    for mirror in mirror_pairs(kind, draft) {
        if rows_in(draft, mirror.rows) != mirror.printed_rows {
            continue;
        }
        for (printed, more) in mirror.boxes {
            if let Some(shown) = map.get(&printed).cloned() {
                map.insert(more, shown);
            }
        }
    }
    for line in lines(kind).filter(|line| line.is_row_1(draft)) {
        for (cell, printed) in line.printed_boxes(kind) {
            // Words as typed, as every row shows them; the line's own box
            // shows them in the upload's capitals.
            let (at, _, template) = line.cells[cell];
            let shown = match draft.pointer(at) {
                Some(Value::String(typed)) => Some(typed.clone()),
                _ => map.get(&printed).cloned(),
            };
            if let Some(shown) = shown {
                map.insert(line.row_box(template, 0), shown);
            }
        }
    }
}

/// The boxes the form fills itself on this draft, so a write never changes
/// them: a printed row the page locks (1707A's row 4: the fourth row, or
/// OTHERS with the continuation totals); else the continuation's first row
/// while it mirrors the printed row, and the printed row once the schedule
/// folds (OTHERS with the continuation's subtotal).
fn form_filled(kind: AgentFormKind, draft: &Value) -> BTreeSet<String> {
    let mut filled = BTreeSet::new();
    for mirror in mirror_pairs(kind, draft) {
        let rows = rows_in(draft, mirror.rows);
        for (printed, more) in mirror.boxes {
            if mirror.printed_locked || rows > mirror.printed_rows {
                filled.insert(printed);
            } else if rows == mirror.printed_rows {
                filled.insert(more);
            }
        }
    }
    for line in lines(kind).filter(|line| line.is_row_1(draft)) {
        filled.extend(line.cells.iter().map(|(_, _, key)| line.row_box(key, 0)));
    }
    filled
}

/// The reason a refused write shows on each of its boxes.
pub(super) const REFUSAL: &str = "This row was not saved: writing it would have changed another \
     row of the table. Close the row and open it again from its table.";

/// A column's label without the date format after it.
pub(super) fn column_name(label: &str) -> &str {
    label.strip_suffix(" (MM/DD/YYYY)").unwrap_or(label)
}

struct Column {
    label: String,
    kind: String,
    computed: bool,
}

struct Table {
    columns: Vec<Column>,
    rows: Vec<Vec<String>>,
}

impl Table {
    /// The drawn columns' labels and types: tables that share them hold the
    /// same rows. 2552's added rows head their date column with its format.
    fn shape(&self) -> Vec<(&str, &str)> {
        self.columns
            .iter()
            .filter(|c| c.kind != "hidden")
            .map(|c| (column_name(&c.label), c.kind.as_str()))
            .collect()
    }

    /// Whether row `r` draws nothing on `shown`.
    fn blank(&self, r: usize, shown: &Value) -> bool {
        self.columns
            .iter()
            .zip(&self.rows[r])
            .filter(|(c, _)| c.kind != "hidden")
            .all(|(c, key)| empty_cell(text(shown, key), &c.kind))
    }

    /// What row `r` holds on `shown`: its drawn, typed boxes, an empty box
    /// as "". `None` when it holds nothing there.
    fn holds(&self, r: usize, shown: &Value) -> Option<Vec<String>> {
        let cells: Vec<String> = self
            .columns
            .iter()
            .zip(&self.rows[r])
            .filter(|(c, _)| c.kind != "hidden" && !c.computed)
            .map(|(c, key)| {
                let value = text(shown, key);
                if empty_cell(value, &c.kind) {
                    String::new()
                } else {
                    same_reading(value, &c.kind)
                }
            })
            .collect();
        cells.iter().any(|cell| !cell.is_empty()).then_some(cells)
    }
}

/// A box's value as two readings of one entry compare: an amount by its
/// value (`100` and `100.00`), text whatever its case and spacing (a row
/// the upload writes is in capitals, the draft keeps what was typed).
pub(super) fn same_reading(value: &str, kind: &str) -> String {
    if matches!(kind, "money" | "num" | "pct" | "int")
        && let Some(amount) = amount_of(value)
    {
        return format!("{amount:.2}");
    }
    value
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_uppercase()
}

/// An amount as the page writes one: digits with thousands commas, a peso
/// sign or percent, a minus sign or parentheses for a negative.
fn amount_of(value: &str) -> Option<f64> {
    let bare: String = value
        .chars()
        .filter(|ch| !matches!(ch, ',' | '₱' | '%') && !ch.is_whitespace())
        .collect();
    let (negative, digits) = match bare.strip_prefix('(').and_then(|b| b.strip_suffix(')')) {
        Some(inner) => (true, inner),
        None => (false, bare.as_str()),
    };
    let amount: f64 = digits.parse().ok()?;
    Some(if negative { -amount } else { amount })
}

fn text<'a>(shown: &'a Value, key: &str) -> &'a str {
    shown.get(key).and_then(Value::as_str).unwrap_or_default()
}

/// The page's `emptyCell`: blank, a zero amount, an unticked box, or a
/// list's position still on the wire (`catalog:2`).
pub(super) fn empty_cell(value: &str, kind: &str) -> bool {
    let value = value.trim();
    if value.is_empty() {
        return true;
    }
    match kind {
        "money" | "num" | "pct" | "int" => {
            let digits: String = value
                .chars()
                .filter(|ch| !matches!(ch, ',' | '₱' | '%') && !ch.is_whitespace())
                .collect();
            let digits = digits.trim_start_matches(['-', '+']);
            digits.chars().all(|ch| ch == '0' || ch == '.')
                && digits.chars().filter(|ch| *ch == '.').count() <= 1
        }
        "chk" | "radio" => !matches!(value, "true" | "1" | "Y"),
        "sel" => value.starts_with("catalog:"),
        _ => false,
    }
}

fn flag(value: &Value) -> bool {
    value.as_bool() == Some(true) || value.as_u64() == Some(1)
}

fn collect<'a>(value: &'a Value, out: &mut Vec<&'a Value>) {
    match value {
        Value::Object(fields) => {
            if fields.get("keys").is_some_and(Value::is_array)
                && fields.get("cols").is_some_and(Value::is_array)
            {
                out.push(value);
            }
            fields.values().for_each(|field| collect(field, out));
        }
        Value::Array(items) => items.iter().for_each(|item| collect(item, out)),
        _ => {}
    }
}

/// Every table of the form's screen.
fn tables(kind: AgentFormKind) -> Vec<Table> {
    let Some(form) = schema_entry(kind.form_code()) else {
        return Vec::new();
    };
    let mut items = Vec::new();
    collect(form, &mut items);
    items
        .into_iter()
        .map(|item| Table {
            columns: item["cols"]
                .as_array()
                .into_iter()
                .flatten()
                .map(|col| Column {
                    label: col["l"].as_str().unwrap_or_default().to_string(),
                    kind: col["t"].as_str().unwrap_or_default().to_string(),
                    computed: flag(&col["c"]),
                })
                .collect(),
            rows: item["keys"]
                .as_array()
                .into_iter()
                .flatten()
                .map(|row| {
                    row.as_array()
                        .into_iter()
                        .flatten()
                        .map(|key| key.as_str().unwrap_or_default().to_string())
                        .collect()
                })
                .collect(),
        })
        .collect()
}

/// Whether `edits` write any box of a table.
pub(super) fn in_a_table(kind: AgentFormKind, edits: &Map<String, Value>) -> bool {
    tables(kind)
        .iter()
        .flat_map(|table| &table.rows)
        .flatten()
        .any(|key| edits.contains_key(key))
}

/// A row as it reads: its table's columns and its boxes.
type Reading<'a> = (Vec<(&'a str, &'a str)>, Vec<String>);

/// The screen's values and the draft they were read from.
pub(super) struct Shown<'a> {
    pub values: &'a Value,
    pub draft: &'a Value,
}

/// The boxes of `edits` to refuse: those written into a table row that
/// `before` showed blank, when the write left a row the filer can write on
/// `before` no longer reading the same, as many times, in `after`.
pub(super) fn refused(
    kind: AgentFormKind,
    before: &Shown,
    after: &Shown,
    edits: &Map<String, Value>,
) -> BTreeSet<String> {
    let tables = tables(kind);
    let touched = |table: &Table, r: usize| table.rows[r].iter().any(|k| edits.contains_key(k));
    let mut added = BTreeSet::new();
    for table in &tables {
        for r in 0..table.rows.len() {
            if touched(table, r) && table.blank(r, before.values) {
                added.extend(
                    table.rows[r]
                        .iter()
                        .filter(|key| edits.contains_key(*key))
                        .cloned(),
                );
            }
        }
    }
    if added.is_empty() {
        return added;
    }
    // Rows the filer cannot write on `before`: every typed box locked, or
    // filled by the form.
    let mut shut = Map::new();
    agent::draft_locks(kind, before.draft, &mut shut);
    let filled = form_filled(kind, before.draft);
    let writable = |table: &Table, r: usize| {
        table
            .columns
            .iter()
            .zip(&table.rows[r])
            .filter(|(c, _)| c.kind != "hidden" && !c.computed)
            .any(|(_, key)| !shut.contains_key(key) && !filled.contains(key))
    };
    let mut held: BTreeMap<Reading, usize> = BTreeMap::new();
    let mut kept: BTreeMap<Reading, usize> = BTreeMap::new();
    for table in &tables {
        for r in 0..table.rows.len() {
            if !touched(table, r)
                && writable(table, r)
                && let Some(cells) = table.holds(r, before.values)
            {
                *held.entry((table.shape(), cells)).or_default() += 1;
            }
            if let Some(cells) = table.holds(r, after.values) {
                *kept.entry((table.shape(), cells)).or_default() += 1;
            }
        }
    }
    if held
        .iter()
        .all(|(row, count)| kept.get(row).copied().unwrap_or_default() >= *count)
    {
        BTreeSet::new()
    } else {
        added
    }
}

/// The table boxes of `before` whose row is still in `after`, in whichever
/// row it reads there now: every typed box of the row reads the same, and as
/// many rows read so as did before. A row the form fills itself (a mirror, a
/// printed row reading OTHERS) counts on neither side, so a row shown twice
/// never stands in for one that went; nor does a row `edits` typed. An item's
/// printed line that is its row 1 now is there too.
pub(super) fn moved(
    kind: AgentFormKind,
    before: &Value,
    after: &Value,
    edits: &Map<String, Value>,
) -> BTreeSet<String> {
    let (Ok(was), Ok(now)) = (values_json(kind, before), values_json(kind, after)) else {
        return BTreeSet::new();
    };
    let tables = tables(kind);
    let filled = (form_filled(kind, before), form_filled(kind, after));
    let mut held: BTreeMap<Reading, Vec<&Vec<String>>> = BTreeMap::new();
    let mut kept: BTreeMap<Reading, usize> = BTreeMap::new();
    for table in &tables {
        for (r, keys) in table.rows.iter().enumerate() {
            if !keys.iter().any(|key| filled.0.contains(key))
                && let Some(cells) = table.holds(r, &was)
            {
                held.entry((table.shape(), cells)).or_default().push(keys);
            }
            if !keys.iter().any(|key| filled.1.contains(key))
                && let Some(cells) = table.holds(r, &now)
            {
                *kept.entry((table.shape(), cells)).or_default() += 1;
            }
        }
    }
    // What the fill typed is new, wherever its table sorts it.
    let mut typed = was.clone();
    if let Some(boxes) = typed.as_object_mut() {
        boxes.extend(edits.clone());
    }
    for table in &tables {
        for (r, keys) in table.rows.iter().enumerate() {
            if keys.iter().any(|key| edits.contains_key(key))
                && let Some(cells) = table.holds(r, &typed)
                && table.holds(r, &was).as_ref() != Some(&cells)
                && let Some(count) = kept.get_mut(&(table.shape(), cells))
            {
                *count = count.saturating_sub(1);
            }
        }
    }
    held.into_iter()
        .filter(|(row, rows)| kept.get(row).copied().unwrap_or_default() >= rows.len())
        .flat_map(|(_, rows)| rows.into_iter().flatten().cloned())
        .chain(lines_kept(kind, before, after, edits))
        .collect()
}

/// The boxes the page keeps shut on both drafts that still hold something
/// on `after`: the form fills them (an item reading OTHERS with the total of
/// its added rows), so a new amount there replaces nothing the filer typed.
pub(super) fn refilled(kind: AgentFormKind, before: &Value, after: &Value) -> BTreeSet<String> {
    let Ok(now) = values_json(kind, after) else {
        return BTreeSet::new();
    };
    let (mut was_shut, mut now_shut) = (Map::new(), Map::new());
    agent::draft_locks(kind, before, &mut was_shut);
    agent::draft_locks(kind, after, &mut now_shut);
    was_shut
        .into_iter()
        .map(|(key, _)| key)
        .filter(|key| now_shut.contains_key(key) && !empty_cell(text(&now, key), "money"))
        .collect()
}

/// An item's printed line and its added rows, which are one list on the
/// official page: "(Add more...)" opens with the line as row 1, two or more
/// rows make the line read them (OTHERS or VARIOUS with their total), and a
/// single row left is the line again.
struct PrintedLine {
    form: &'static str,
    item: &'static str,
    /// The draft array of its added rows.
    rows: &'static str,
    /// Each draft field of the line, with the row's field and box (`{n}` the
    /// row's number) that hold the same.
    cells: &'static [(&'static str, &'static str, &'static str)],
    /// The number the first row's boxes carry.
    first: usize,
    /// Whether one row is stored as the line. 2550Q keeps it as a row too:
    /// its upload writes the pop-up's boxes from one row on.
    one_is_the_line: bool,
}

const fn rt_line(
    item: &'static str,
    rows: &'static str,
    cells: &'static [(&'static str, &'static str, &'static str)],
) -> PrintedLine {
    PrintedLine {
        form: "1702RT",
        item,
        rows,
        cells,
        first: 1,
        one_is_the_line: true,
    }
}

const fn q_line(
    item: &'static str,
    rows: &'static str,
    cells: &'static [(&'static str, &'static str, &'static str)],
) -> PrintedLine {
    PrintedLine {
        form: "2550Q",
        item,
        rows,
        cells,
        first: 0,
        one_is_the_line: false,
    }
}

const PRINTED_LINES: [PrintedLine; 13] = [
    PrintedLine {
        form: "1701A",
        item: "42",
        rows: "/other_income_more",
        cells: &[
            (
                "/other_income_42_description",
                "/description",
                "frm1701A:txtmodalPartIVADesc_{n}C1",
            ),
            (
                "/taxpayer/other_income_42",
                "/taxpayer",
                "frm1701A:txtmodalPartIVA_{n}C2",
            ),
            (
                "/spouse_column/other_income_42",
                "/spouse",
                "frm1701A:txtmodalPartIVA_{n}C3",
            ),
        ],
        first: 1,
        one_is_the_line: true,
    },
    PrintedLine {
        form: "1701A",
        item: "51",
        rows: "/eight_other_income_more",
        cells: &[
            (
                "/eight_other_income_51_description",
                "/description",
                "frm1701A:txtmodalPartIVBDesc_{n}C1",
            ),
            (
                "/taxpayer/eight_other_income_51",
                "/taxpayer",
                "frm1701A:txtmodalPartIVB_{n}C2",
            ),
            (
                "/spouse_column/eight_other_income_51",
                "/spouse",
                "frm1701A:txtmodalPartIVB_{n}C3",
            ),
        ],
        first: 1,
        one_is_the_line: true,
    },
    PrintedLine {
        form: "1702MX",
        item: "4",
        rows: "/schedule_6/more_rows",
        cells: &[
            (
                "/schedule_6/rows/3/description",
                "/description",
                "frm1702MX:txtPg6Sc6_{n}Col1",
            ),
            (
                "/schedule_6/rows/3/legal_basis",
                "/legal_basis",
                "frm1702MX:txtPg6Sc6_{n}Col2",
            ),
            (
                "/schedule_6/rows/3/amounts/exempt",
                "/amounts/exempt",
                "frm1702MX:txtPg6Sc6_{n}Col3",
            ),
            (
                "/schedule_6/rows/3/amounts/special",
                "/amounts/special",
                "frm1702MX:txtPg6Sc6_{n}Col4",
            ),
            (
                "/schedule_6/rows/3/amounts/regular",
                "/amounts/regular",
                "frm1702MX:txtPg6Sc6_{n}Col5",
            ),
            (
                "/schedule_6/rows/3/amounts/total",
                "/amounts/total",
                "frm1702MX:txtPg6Sc6_{n}Col6",
            ),
        ],
        first: 1,
        one_is_the_line: true,
    },
    rt_line(
        "54",
        "/more_rows/item_54",
        &[
            (
                "/part_iv/tax_credits/item_54_other/description",
                "/description",
                "frm1702RT:txtPg2Pt4I54.{n}C1",
            ),
            (
                "/part_iv/tax_credits/item_54_other/amount",
                "/amount",
                "frm1702RT:txtPg2Pt4I54.{n}C2",
            ),
        ],
    ),
    rt_line(
        "17i",
        "/more_rows/schedule_1_item_17i",
        &[
            (
                "/schedule_1/other/5/description",
                "/description",
                "frm1702RT:txtPg3Sc1I17i.{n}C1",
            ),
            (
                "/schedule_1/other/5/amount",
                "/amount",
                "frm1702RT:txtPg3Sc1I17i.{n}C2",
            ),
        ],
    ),
    rt_line(
        "4",
        "/more_rows/schedule_2_item_4",
        &[
            (
                "/schedule_2/rows/3/description",
                "/description",
                "frm1702RT:txtPg3Sc2I4.{n}C1",
            ),
            (
                "/schedule_2/rows/3/legal_basis",
                "/legal_basis",
                "frm1702RT:txtPg3Sc2I4.{n}C2",
            ),
            (
                "/schedule_2/rows/3/amount",
                "/amount",
                "frm1702RT:txtPg3Sc2I4.{n}C3",
            ),
        ],
    ),
    rt_line(
        "3",
        "/more_rows/schedule_5_item_3",
        &[
            (
                "/schedule_5/additions/1/description",
                "/description",
                "frm1702RT:txtPg4Sc5I3.{n}C1",
            ),
            (
                "/schedule_5/additions/1/amount",
                "/amount",
                "frm1702RT:txtPg4Sc5I3.{n}C2",
            ),
        ],
    ),
    rt_line(
        "6",
        "/more_rows/schedule_5_item_6",
        &[
            (
                "/schedule_5/non_taxable_income/1/description",
                "/description",
                "frm1702RT:txtPg4Sc5I6.{n}C1",
            ),
            (
                "/schedule_5/non_taxable_income/1/amount",
                "/amount",
                "frm1702RT:txtPg4Sc5I6.{n}C2",
            ),
        ],
    ),
    rt_line(
        "8",
        "/more_rows/schedule_5_item_8",
        &[
            (
                "/schedule_5/special_deductions/1/description",
                "/description",
                "frm1702RT:txtPg4Sc5I8.{n}C1",
            ),
            (
                "/schedule_5/special_deductions/1/amount",
                "/amount",
                "frm1702RT:txtPg4Sc5I8.{n}C2",
            ),
        ],
    ),
    q_line(
        "19",
        "/item_19_additional_rows",
        &[
            (
                "/part_ii/item_19_description",
                "/description",
                "frm2550qv2024:totalTaxPayableNo19Description{n}",
            ),
            (
                "/part_ii/item_19_other_credit_or_payment",
                "/amount",
                "frm2550qv2024:totalTaxPayableNo19Amount{n}",
            ),
        ],
    ),
    q_line(
        "42",
        "/item_42_additional_rows",
        &[
            (
                "/part_iv/item_42_description",
                "/description",
                "frm2550qv2024:totalTaxPayableNo42Description{n}",
            ),
            (
                "/part_iv/item_42b_other_input_tax",
                "/amount",
                "frm2550qv2024:totalTaxPayableNo42Amount{n}",
            ),
        ],
    ),
    q_line(
        "47",
        "/item_47_additional_rows",
        &[
            (
                "/part_iv/item_47_description",
                "/description",
                "frm2550qv2024:totalTaxPayableNo47Description{n}",
            ),
            (
                "/part_iv/item_47a_other_purchases",
                "/amount",
                "frm2550qv2024:totalTaxPayableNo47Amount{n}",
            ),
        ],
    ),
    q_line(
        "56",
        "/item_56_additional_rows",
        &[
            (
                "/part_iv/item_56_description",
                "/description",
                "frm2550qv2024:totalTaxPayableNo56Description{n}",
            ),
            (
                "/part_iv/item_56b_other_deduction",
                "/amount",
                "frm2550qv2024:totalTaxPayableNo56Amount{n}",
            ),
        ],
    ),
];

/// Each item of `kind` that takes added rows: its number, the boxes of its
/// line with those of row `n` that hold the same, and whether one row is the
/// line.
#[cfg(test)]
pub(super) fn printed_lines(
    kind: AgentFormKind,
    n: usize,
) -> Vec<(&'static str, Vec<(String, String)>, bool)> {
    lines(kind)
        .map(|line| {
            let boxes = line
                .printed_boxes(kind)
                .into_iter()
                .map(|(cell, key)| (key, line.row_box(line.cells[cell].2, n)))
                .collect();
            (line.item, boxes, line.one_is_the_line)
        })
        .collect()
}

/// A draft field that holds nothing: absent, blank or zero, whatever it is
/// stored as.
fn nothing(value: Option<&Value>) -> bool {
    match value {
        None | Some(Value::Null) => true,
        Some(Value::String(text)) => empty_cell(text, "money"),
        Some(Value::Number(number)) => number.as_f64() == Some(0.0),
        Some(Value::Bool(flag)) => !flag,
        Some(Value::Array(items)) => items.iter().all(|item| nothing(Some(item))),
        Some(Value::Object(fields)) => fields.values().all(|field| nothing(Some(field))),
    }
}

/// A row that holds no entry (its stable ID aside).
fn entry_free(row: &Value) -> bool {
    row.as_object().is_none_or(|fields| {
        fields
            .iter()
            .filter(|(name, _)| name.as_str() != "instance_id")
            .all(|(_, field)| nothing(Some(field)))
    })
}

fn lines(kind: AgentFormKind) -> impl Iterator<Item = &'static PrintedLine> {
    PRINTED_LINES
        .iter()
        .filter(move |line| line.form == kind.form_code())
}

impl PrintedLine {
    fn rows<'a>(&self, draft: &'a Value) -> &'a [Value] {
        draft
            .pointer(self.rows)
            .and_then(Value::as_array)
            .map_or(&[], Vec::as_slice)
    }

    /// Whether the added rows fill the line, as the form's own recompute
    /// counts them: from two rows on (one on 2550Q), a blank one of 1702RT's
    /// left out. What the line reads never decides it: a filer may type
    /// OTHERS or VARIOUS too.
    fn folded(&self, draft: &Value) -> bool {
        let rows = self.rows(draft);
        let count = if self.form == "1702RT" {
            rows.iter().filter(|row| !entry_free(row)).count()
        } else {
            rows.len()
        };
        count >= if self.one_is_the_line { 2 } else { 1 }
    }

    /// Whether the line reads anything.
    fn reads(&self, draft: &Value) -> bool {
        !self.cells.iter().all(|(at, ..)| nothing(draft.pointer(at)))
    }

    /// Whether the line holds an entry of its own, not its rows' total.
    fn typed(&self, draft: &Value) -> bool {
        !self.folded(draft) && self.reads(draft)
    }

    /// The line's entry as the row it makes.
    fn as_row(&self, draft: &Value) -> Value {
        let mut row = match self.form {
            "1702RT" => json!({"description": "", "legal_basis": "", "amount": 0}),
            "1702MX" => json!({"description": "", "legal_basis": "", "amounts": {}}),
            _ => json!({}),
        };
        for (at, field, _) in self.cells {
            let value = draft.pointer(at).cloned().unwrap_or_default();
            super::set_draft_path(&mut row, field, value);
        }
        row
    }

    /// Puts `row` on the line; an empty line where there is none.
    fn write(&self, draft: &mut Value, row: Option<&Value>) {
        for (at, field, _) in self.cells {
            let value = match row {
                Some(row) => row.pointer(field).cloned().unwrap_or_default(),
                None => match draft.pointer(at) {
                    Some(Value::String(_)) => json!(""),
                    Some(Value::Number(_)) => json!(0),
                    Some(Value::Object(_)) => blank_whole_peso(),
                    _ => Value::Null,
                },
            };
            super::set_draft_path(draft, at, value);
        }
    }

    /// The box of row `n` (0 the first) for one cell.
    fn row_box(&self, template: &str, n: usize) -> String {
        template.replace("{n}", &(n + self.first).to_string())
    }

    fn has_box(&self, key: &str) -> bool {
        self.row_of(key).is_some()
    }

    /// The added row `key` is a box of, the first being 0.
    fn row_of(&self, key: &str) -> Option<usize> {
        self.cells.iter().find_map(|(_, _, template)| {
            let (head, tail) = template.split_once("{n}").unwrap_or((template, ""));
            let n = key.strip_prefix(head)?.strip_suffix(tail)?;
            if n.is_empty() || !n.bytes().all(|b| b.is_ascii_digit()) {
                return None;
            }
            n.parse::<usize>().ok()?.checked_sub(self.first)
        })
    }

    /// The printed boxes of the line, each with its cell's place.
    fn printed_boxes(&self, kind: AgentFormKind) -> Vec<(usize, String)> {
        let bindings = &kind.definition().bindings;
        self.cells
            .iter()
            .enumerate()
            .filter_map(|(cell, (at, ..))| {
                bindings.iter().find_map(|(key, bound)| {
                    let path = match &bound.binding {
                        Binding::Text { path, .. }
                        | Binding::Amount { path, .. }
                        | Binding::Whole { path, .. } => path,
                        Binding::Choice { .. } => return None,
                    };
                    (path == at).then(|| (cell, key.clone()))
                })
            })
            .collect()
    }

    /// A single row stored on its own is the line, where the line is empty;
    /// rows that hold nothing go.
    fn settle(&self, draft: &mut Value) {
        if !self.one_is_the_line || self.rows(draft).is_empty() {
            return;
        }
        let mut held = self.rows(draft).iter().filter(|row| !entry_free(row));
        let first = held.next().cloned();
        if held.next().is_some() || first.is_some() && self.reads(draft) {
            return;
        }
        if first.is_some() {
            self.write(draft, first.as_ref());
        }
        super::set_draft_path(draft, self.rows, json!([]));
    }

    /// Whether row 1 shows the line: it holds an entry and has no row yet.
    fn is_row_1(&self, draft: &Value) -> bool {
        self.rows(draft).is_empty() && self.typed(draft)
    }

    /// The item's entries in order: the line's own, which is row 1 while
    /// there is no other, then its rows. Its rows' total is no entry.
    fn entries(&self, kind: AgentFormKind, draft: &Value) -> Vec<Entry> {
        let mut entries = Vec::new();
        if self.typed(draft) {
            let row_1 = self.rows(draft).is_empty();
            let printed = self.printed_boxes(kind);
            entries.push(Entry {
                cells: self
                    .cells
                    .iter()
                    .map(|(at, ..)| draft.pointer(at).cloned().unwrap_or_default())
                    .collect(),
                boxes: self
                    .cells
                    .iter()
                    .enumerate()
                    .map(|(cell, (_, _, template))| {
                        printed
                            .iter()
                            .filter(|(at, _)| *at == cell)
                            .map(|(_, key)| key.clone())
                            .chain(row_1.then(|| self.row_box(template, 0)))
                            .collect()
                    })
                    .collect(),
            });
        }
        for (n, row) in self.rows(draft).iter().enumerate() {
            if entry_free(row) {
                continue;
            }
            entries.push(Entry {
                cells: self
                    .cells
                    .iter()
                    .map(|(_, field, _)| row.pointer(field).cloned().unwrap_or_default())
                    .collect(),
                boxes: self
                    .cells
                    .iter()
                    .map(|(_, _, template)| vec![self.row_box(template, n)])
                    .collect(),
            });
        }
        entries
    }

    /// Whether the two entries read the same, but in the cells of `was` that
    /// `edits` wrote. A total the form adds up is no part of an entry.
    fn same_entry(&self, was: &Entry, now: &Entry, edits: &Map<String, Value>) -> bool {
        self.cells.iter().enumerate().all(|(cell, (_, field, _))| {
            *field == "/amounts/total"
                || was.wrote(cell, edits)
                || same_cell(&was.cells[cell], &now.cells[cell])
        })
    }

    /// The entries of `before`, each with the one `after` still holds it as, on
    /// the line or in any row: as often as before, so one of two that read
    /// the same never stands in for the other. One `edits` wrote in is held
    /// with its new values.
    fn held(
        &self,
        kind: AgentFormKind,
        before: &Value,
        after: &Value,
        edits: &Map<String, Value>,
    ) -> Vec<(Entry, Option<Entry>)> {
        let mut now = self.entries(kind, after);
        let mut was: Vec<(Entry, Option<Entry>)> = self
            .entries(kind, before)
            .into_iter()
            .map(|entry| (entry, None))
            .collect();
        // Those left alone first: an edited one would match them too.
        for edited in [false, true] {
            for (entry, held) in &mut was {
                if (0..self.cells.len()).any(|cell| entry.wrote(cell, edits)) != edited {
                    continue;
                }
                if let Some(at) = now
                    .iter()
                    .position(|now| self.same_entry(entry, now, edits))
                {
                    *held = Some(now.remove(at));
                }
            }
        }
        was
    }
}

/// One entry of an item, on its line or in a row: what each cell holds, and
/// the boxes that show it.
struct Entry {
    cells: Vec<Value>,
    boxes: Vec<Vec<String>>,
}

impl Entry {
    /// Whether `edits` wrote the cell, in any box that shows it.
    fn wrote(&self, cell: usize, edits: &Map<String, Value>) -> bool {
        self.boxes[cell].iter().any(|key| edits.contains_key(key))
    }
}

/// Whether two cells hold the same entry.
fn same_cell(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Number(a), Value::Number(b)) => a.as_f64() == b.as_f64(),
        (Value::String(a), Value::String(b)) => a.trim() == b.trim(),
        (a, b) => a == b || nothing(Some(a)) && nothing(Some(b)),
    }
}

fn blank_whole_peso() -> Value {
    serde_json::to_value(bir_core::forms::form_1702mx::WholePesoInput::default())
        .unwrap_or_default()
}

/// Before a write to the boxes `keys`: a single row a return stored on its
/// own is the item's line, and a line whose added rows the write reaches is
/// row 1, as "(Add more...)" opens. A write to the line itself leaves a
/// stored row where it is.
pub(crate) fn before_writes<'a>(
    kind: AgentFormKind,
    draft: &mut Value,
    keys: impl Iterator<Item = &'a String> + Clone,
) {
    for line in lines(kind) {
        let printed = line.printed_boxes(kind);
        let on_the_line = keys
            .clone()
            .any(|key| printed.iter().any(|(_, box_key)| box_key == key));
        if !on_the_line {
            line.settle(draft);
        }
        if keys.clone().any(|key| line.has_box(key)) && line.is_row_1(draft) {
            let row = line.as_row(draft);
            line.write(draft, None);
            super::set_draft_path(draft, line.rows, json!([row]));
        }
    }
}

/// After a write or Delete row on `before`: a single row left is the item's
/// line again, and a line that read rows which are gone is empty. A line that
/// holds an entry of its own is never written over: beside one row it stays,
/// and once a second row joins it is a row of its own.
pub(crate) fn after_writes(kind: AgentFormKind, before: &Value, draft: &mut Value) {
    for line in lines(kind) {
        let held: Vec<Value> = line
            .rows(draft)
            .iter()
            .filter(|row| !entry_free(row))
            .cloned()
            .collect();
        if line.folded(before) {
            // The line reads its rows: with too few left, it is stale.
            if !line.folded(draft) || line.one_is_the_line && held.len() < 2 {
                line.write(draft, held.first());
                super::set_draft_path(draft, line.rows, json!([]));
            }
            continue;
        }
        if !line.one_is_the_line {
            continue;
        }
        let own = line.typed(before).then(|| line.as_row(before));
        if let Some(own) = own
            && line.rows(before).len() == 1
            && held.len() >= 2
        {
            let rows = std::iter::once(own).chain(held).collect();
            super::set_draft_path(draft, line.rows, Value::Array(rows));
            continue;
        }
        line.settle(draft);
    }
}

/// The boxes one call writes, each entry of an item named once.
pub(crate) struct Joined {
    pub fields: Map<String, Value>,
    /// The boxes left out because the same call wrote their entry elsewhere,
    /// each with the box that has it.
    named_by: Vec<(String, String)>,
    /// The boxes that take no value from this call, each with the reason.
    pub refused: Map<String, Value>,
}

impl Joined {
    /// `keys` as the call named them: a box another stands for is told of
    /// when that one is.
    pub(crate) fn named(&self, asked: &Map<String, Value>, keys: &[String]) -> Vec<String> {
        let mut named = Vec::new();
        for key in keys {
            let stands_for = self.named_by.iter().filter(|(_, by)| by == key);
            named.extend(stands_for.map(|(left_out, _)| left_out.clone()));
            if asked.contains_key(key) || !self.named_by.iter().any(|(_, by)| by == key) {
                named.push(key.clone());
            }
        }
        named
    }

    /// [`Self::named`] for the boxes the call wrote, with those it left blank
    /// in a row that is not there: they are as asked already.
    #[cfg(feature = "agent")]
    pub(crate) fn applied(&self, asked: &Map<String, Value>, written: &[String]) -> Vec<String> {
        let mut applied = self.named(asked, written);
        applied.extend(
            asked
                .keys()
                .filter(|key| {
                    !self.fields.contains_key(*key)
                        && !self.refused.contains_key(*key)
                        && !self.named_by.iter().any(|(left_out, _)| left_out == *key)
                })
                .cloned(),
        );
        applied
    }

    /// [`Self::named`] for reasons by box.
    pub(crate) fn named_reasons(
        &self,
        asked: &Map<String, Value>,
        reasons: Map<String, Value>,
    ) -> Map<String, Value> {
        reasons
            .into_iter()
            .flat_map(|(key, why)| {
                self.named(asked, std::slice::from_ref(&key))
                    .into_iter()
                    .map(move |key| (key, why.clone()))
            })
            .collect()
    }
}

/// Why a line's box is left out beside a different entry for its row 1.
const TWO_ENTRIES: &str =
    "this box and row 1 of its added rows are one entry, and the same call fills row 1 differently";

/// A call can write an item's line and its added rows together. The line and
/// row 1 are one entry, so it is written once: as row 1 when a further row
/// joins it, on the line otherwise. The same entry in both, in whatever
/// capitals or with a cell left blank in one, is that entry; row 1 as typed
/// stands. Two different ones keep row 1 and refuse every box of the line,
/// so no cell of one joins the other.
pub(crate) fn joined(kind: AgentFormKind, draft: &Value, fields: &Map<String, Value>) -> Joined {
    let mut joined = Joined {
        fields: fields.clone(),
        named_by: Vec::new(),
        refused: Map::new(),
    };
    for line in lines(kind) {
        let stored = line.rows(draft).len();
        // A row nothing is written in is no row, and never splits the line.
        let written: BTreeSet<usize> = fields
            .iter()
            .filter(|(_, value)| !holds_nothing(value))
            .filter_map(|(key, _)| line.row_of(key))
            .collect();
        let absent = |key: &String| {
            line.row_of(key)
                .is_some_and(|n| n >= stored.max(1) && !written.contains(&n))
        };
        for key in fields.keys().filter(|key| absent(key)) {
            joined.fields.remove(key);
        }
        if line.folded(draft) {
            continue;
        }
        let on_line: Vec<(String, String)> = line
            .printed_boxes(kind)
            .into_iter()
            .filter(|(cell, _)| line.cells[*cell].1 != "/amounts/total")
            .map(|(cell, key)| (key, line.row_box(line.cells[cell].2, 0)))
            .collect();
        if !on_line.iter().any(|(key, _)| fields.contains_key(key)) {
            continue;
        }
        let new_row = written.iter().rev().find(|n| **n >= stored.max(1)).copied();
        let held = |key: &String| fields.get(key).filter(|value| !blank_value(value));
        // An older return's row beside the line is an entry of its own. It
        // is the line's only when the line is empty and the call says so.
        let apart = stored > 0
            && (line.reads(draft) || !on_line.iter().any(|(_, row_1)| held(row_1).is_some()));
        if apart {
            let Some(new_row) = new_row else {
                continue;
            };
            for (key, row_1) in on_line {
                if joined.fields.remove(&key).is_none() {
                    continue;
                }
                let why = if line.reads(draft) {
                    format!(
                        "this item's line and its added row are two entries: fill the line in a call of its own before adding a row; once a row is added, the line's entry is row 1 ({row_1})"
                    )
                } else {
                    let cell = line
                        .cells
                        .iter()
                        .find(|(.., row)| line.row_box(row, 0) == row_1);
                    let next =
                        cell.map_or(row_1.clone(), |(.., row)| line.row_box(row, new_row + 1));
                    format!(
                        "this item's line reads the total of its added rows; fill {next} instead"
                    )
                };
                joined.refused.insert(key, json!(why));
            }
            continue;
        }
        let differs = on_line.iter().any(|(key, row_1)| {
            held(key)
                .zip(held(row_1))
                .is_some_and(|(line, row)| !reads_the_same(line, row))
        });
        for (key, row_1) in on_line {
            if differs {
                let same = held(&key)
                    .zip(held(&row_1))
                    .is_some_and(|(line, row)| reads_the_same(line, row));
                if joined.fields.remove(&key).is_none() {
                    continue;
                }
                if same {
                    joined.named_by.push((key, row_1));
                } else {
                    joined.refused.insert(key, json!(TWO_ENTRIES));
                }
                continue;
            }
            let value = held(&row_1)
                .or(fields.get(&key))
                .or(fields.get(&row_1))
                .cloned();
            let Some(value) = value else {
                continue;
            };
            let (stays, goes) = if new_row.is_some() || stored > 0 {
                (row_1, key)
            } else {
                (key, row_1)
            };
            joined.fields.insert(stays.clone(), value);
            if joined.fields.remove(&goes).is_some() {
                joined.named_by.push((goes, stays));
            }
        }
    }
    joined
}

/// Whether a value a call writes is no entry: blank, or an amount of zero.
fn holds_nothing(value: &Value) -> bool {
    let text = match value {
        Value::String(text) => text.trim().to_string(),
        other => other.to_string(),
    };
    blank_value(value) || agent::parse_amount(&text) == Some(0.0)
}

fn blank_value(value: &Value) -> bool {
    match value {
        Value::Null => true,
        Value::String(text) => text.trim().is_empty(),
        _ => false,
    }
}

/// Whether two values a call writes are the same entry: words without regard
/// to capitals, amounts by what they come to.
fn reads_the_same(a: &Value, b: &Value) -> bool {
    let text = |value: &Value| match value {
        Value::String(text) => text.trim().to_lowercase(),
        other => other.to_string(),
    };
    let (a, b) = (text(a), text(b));
    a == b
        || matches!(
            (agent::parse_amount(&a), agent::parse_amount(&b)),
            (Some(a), Some(b)) if a == b
        )
}

/// Moves who filled each entry (`sources`, by box) with the entry: from an
/// item's line to row 1 as a second row joins, and back with the last one.
/// A line that reads its rows was filled by nobody.
#[cfg(feature = "agent")]
pub(crate) fn carry_sources(
    kind: AgentFormKind,
    before: &Value,
    after: &Value,
    edits: &Map<String, Value>,
    sources: &mut BTreeMap<String, String>,
) {
    for line in lines(kind) {
        let mut carried = Vec::new();
        let mut gone: Vec<String> = line
            .printed_boxes(kind)
            .into_iter()
            .map(|(_, key)| key)
            .collect();
        for (was, now) in line.held(kind, before, after, edits) {
            for (cell, boxes) in was.boxes.iter().enumerate() {
                let by = || boxes.iter().filter_map(|key| sources.get(key));
                let source = by().find(|by| *by == "user").or_else(|| by().next());
                if let (Some(now), Some(source)) = (&now, source) {
                    let shown = now.boxes[cell].iter();
                    carried.extend(shown.map(|key| (key.clone(), source.clone())));
                }
                gone.extend(boxes.iter().cloned());
            }
        }
        sources.retain(|key, _| !gone.contains(key));
        sources.extend(carried);
    }
}

/// The other boxes that show the entry of `key` on this draft: the line's
/// for a box of row 1, and row 1's for one of the line, while they are one.
#[cfg(feature = "agent")]
pub(crate) fn same_entry_boxes(kind: AgentFormKind, draft: &Value, key: &str) -> Vec<String> {
    lines(kind)
        .filter(|line| line.is_row_1(draft))
        .flat_map(|line| line.entries(kind, draft))
        .flat_map(|entry| entry.boxes)
        .find(|boxes| boxes.iter().any(|shown| shown == key))
        .into_iter()
        .flatten()
        .filter(|shown| shown != key)
        .collect()
}

/// Every entry in the added rows of an item that takes them, by its box: an
/// amount by its value, so a row reads the same however many there are.
pub(super) fn row_entries(kind: AgentFormKind, draft: &Value) -> BTreeMap<String, String> {
    let mut entries = BTreeMap::new();
    for line in lines(kind) {
        for (n, row) in line.rows(draft).iter().enumerate() {
            for (_, field, template) in line.cells {
                let shown = match row.pointer(field) {
                    value if nothing(value) => continue,
                    Some(Value::String(text)) => text.trim().to_string(),
                    Some(Value::Number(amount)) => {
                        format!("{:.2}", amount.as_f64().unwrap_or_default())
                    }
                    _ => continue,
                };
                entries.insert(line.row_box(template, n), shown);
            }
        }
    }
    entries
}

/// The boxes of `before`, on the items' lines and in their rows, of which
/// nothing left the return: an entry is kept while the line or a row still
/// holds it, a write to row 1 is a write to the line it shows, and a line
/// that read its rows held no entry of the filer's.
fn lines_kept(
    kind: AgentFormKind,
    before: &Value,
    after: &Value,
    edits: &Map<String, Value>,
) -> BTreeSet<String> {
    let mut kept = BTreeSet::new();
    for line in lines(kind) {
        if line.folded(before) {
            // The line's boxes, and the pop-up's own (`{n}` left out), hold
            // the rows' total.
            kept.extend(line.printed_boxes(kind).into_iter().map(|(_, key)| key));
            kept.extend(line.cells.iter().map(|(_, _, key)| key.replace("{n}", "")));
        }
        for (entry, held) in line.held(kind, before, after, edits) {
            for cell in 0..line.cells.len() {
                if held.is_some() || entry.wrote(cell, edits) {
                    kept.extend(entry.boxes[cell].iter().cloned());
                }
            }
        }
    }
    kept
}

/// What the page asks before an added row takes the place of what the filer
/// typed on the item's printed line; `None` when nothing typed goes.
pub(super) fn removes(
    kind: AgentFormKind,
    before: &Value,
    after: &Value,
    edits: &Map<String, Value>,
) -> Option<Value> {
    let items: Vec<&str> = lines(kind)
        .filter(|line| {
            line.typed(before)
                && line.folded(after)
                && line
                    .held(kind, before, after, edits)
                    .first()
                    .is_some_and(|(_, held)| held.is_none())
        })
        .map(|line| line.item)
        .collect();
    if items.is_empty() {
        return None;
    }
    let named = format!(
        "item{} {}",
        if items.len() == 1 { "" } else { "s" },
        items.join(" and ")
    );
    Some(json!({
        "message": format!("The added rows replace what you typed on {named}. Continue?"),
        "done": format!("Replaced {named}"),
        "rows": 0,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use bir_core::forms::queueable::QueueableKind;

    const KIND: AgentFormKind = AgentFormKind::Queueable(QueueableKind::Form1700);

    fn name(row: &str) -> String {
        format!("frm1700:txtPg2I{row}PartVIEmployerName1")
    }

    fn regular(row: &str) -> String {
        format!("frm1700:txtPg2ISched1c_{row}REG")
    }

    fn edit(row: &str) -> Map<String, Value> {
        [(name(row), json!("E"))].into_iter().collect()
    }

    /// A draft with `n` employers (only their count is read here).
    fn employers(n: usize) -> Value {
        json!({"employers": vec![json!({}); n]})
    }

    fn judge(
        before: (&Value, &Value),
        after: (&Value, &Value),
        edits: &Map<String, Value>,
    ) -> BTreeSet<String> {
        refused(
            KIND,
            &Shown {
                values: before.0,
                draft: before.1,
            },
            &Shown {
                values: after.0,
                draft: after.1,
            },
            edits,
        )
    }

    #[test]
    fn a_write_into_a_row_shown_blank_that_rewrote_another_row_is_refused() {
        let before = json!({name("1"): "A", name("2"): "B", name("3"): "C", name("4"): "D"});
        let rewrote = json!({name("1"): "A", name("2"): "B", name("3"): "C", name("4"): "E"});
        let draft = json!({});
        assert_eq!(
            judge((&before, &draft), (&rewrote, &draft), &edit("4_1")),
            BTreeSet::from([name("4_1")])
        );
    }

    #[test]
    fn every_edited_box_of_the_row_is_refused_together() {
        let before = json!({name("1"): "A", name("2"): "B", name("3"): "C", name("4"): "D"});
        let rewrote = json!({name("1"): "A", name("2"): "B", name("3"): "C", name("4"): "E", regular("4"): "5"});
        let draft = json!({});
        let mut edits = edit("4_1");
        edits.insert(regular("4_1"), json!("5"));
        edits.insert(name("2"), json!("B"));
        assert_eq!(
            judge((&before, &draft), (&rewrote, &draft), &edits),
            BTreeSet::from([name("4_1"), regular("4_1")])
        );
    }

    #[test]
    fn a_row_that_moves_to_the_other_table_is_kept() {
        let before = json!({name("1"): "A", name("2"): "B", name("3"): "C", name("4"): "D"});
        let folded = json!({
            name("1"): "A", name("2"): "B", name("3"): "C", name("4"): "OTHERS",
            name("4_1"): "D", name("4_2"): "E",
        });
        let (four, five) = (employers(4), employers(5));
        assert!(judge((&before, &four), (&folded, &five), &edit("4_2")).is_empty());
    }

    #[test]
    fn a_row_kept_in_capitals_with_its_amount_written_out_is_kept() {
        let before = json!({
            name("1"): "a", name("2"): "b", name("3"): "c", name("4"): "Delta  Corp",
            regular("4"): "100",
        });
        let after = json!({
            name("1"): "A", name("2"): "B", name("3"): "C", name("4"): "OTHERS",
            name("4_1"): "DELTA CORP", regular("4_1"): "100.00", name("4_2"): "E",
        });
        let (four, five) = (employers(4), employers(5));
        assert!(judge((&before, &four), (&after, &five), &edit("4_2")).is_empty());
    }

    #[test]
    fn two_rows_that_read_the_same_are_both_kept() {
        let before = json!({name("1"): "A", name("2"): "A", name("3"): "C"});
        let one_left = json!({name("1"): "A", name("2"): "E", name("3"): "C"});
        let draft = json!({});
        assert_eq!(
            judge((&before, &draft), (&one_left, &draft), &edit("4")),
            BTreeSet::from([name("4")])
        );
    }

    #[test]
    fn a_folded_row_the_form_fills_may_change() {
        let before = json!({
            name("1"): "A", name("2"): "B", name("3"): "C",
            name("4"): "OTHERS", regular("4"): "300",
            name("4_1"): "D", regular("4_1"): "200", name("4_2"): "E", regular("4_2"): "100",
        });
        let after = json!({
            name("1"): "A", name("2"): "B", name("3"): "C",
            name("4"): "OTHERS", regular("4"): "400",
            name("4_1"): "D", regular("4_1"): "200", name("4_2"): "E", regular("4_2"): "100",
            name("4_3"): "F", regular("4_3"): "100",
        });
        let mut edits = edit("4_3");
        edits.insert(regular("4_3"), json!("100"));
        let (five, six) = (employers(5), employers(6));
        assert!(judge((&before, &five), (&after, &six), &edits).is_empty());
    }

    #[test]
    fn a_write_into_a_row_that_holds_something_is_not_judged() {
        let before = json!({name("1"): "A", name("2"): "B", name("3"): "C", name("4"): "D"});
        let renamed = json!({name("1"): "A", name("2"): "B", name("3"): "C", name("4"): "E"});
        let draft = json!({});
        assert!(judge((&before, &draft), (&renamed, &draft), &edit("4")).is_empty());
    }

    #[test]
    fn a_full_printed_table_shows_its_last_row_in_the_continuation() {
        let mut shown = BTreeMap::from([(name("4"), "DELTA".to_string())]);
        values(KIND, &employers(4), &mut shown);
        assert_eq!(shown.get(&name("4_1")).map(String::as_str), Some("DELTA"));
        let mut folded = BTreeMap::from([(name("4"), "OTHERS".to_string())]);
        values(KIND, &employers(5), &mut folded);
        assert_eq!(folded.get(&name("4_1")), None);

        let gains = AgentFormKind::Queueable(QueueableKind::Form1707A);
        let corp = |n: &str| format!("frm1707Av2021:txtS1C2NameOfCorporateStock{n}");
        let loss = |n: &str| format!("frm1707Av2021:txtS2C2NameOfCorporateStock{n}");
        let mut shown =
            BTreeMap::from([(corp("I4"), "D".to_string()), (loss("I4"), "L".to_string())]);
        values(
            gains,
            &json!({"gains": vec![json!({}); 4], "losses": vec![json!({}); 3]}),
            &mut shown,
        );
        assert_eq!(shown.get(&corp("_1")).map(String::as_str), Some("D"));
        assert_eq!(shown.get(&loss("_1")), None);
    }

    #[test]
    fn an_amount_in_parentheses_is_negative() {
        assert_eq!(amount_of("(100.00)"), Some(-100.0));
        assert_eq!(amount_of("₱ 1,000"), Some(1000.0));
        assert_ne!(same_reading("(100)", "money"), same_reading("100", "money"));
        assert_eq!(
            same_reading("100", "money"),
            same_reading("100.00", "money")
        );
    }

    #[test]
    fn a_box_is_empty_as_the_page_reads_it() {
        assert!(empty_cell("", "text"));
        assert!(empty_cell("0.00", "money"));
        assert!(empty_cell("₱ 0", "money"));
        assert!(!empty_cell("1,000.00", "money"));
        assert!(empty_cell("false", "radio"));
        assert!(!empty_cell("true", "radio"));
        assert!(empty_cell("catalog:2", "sel"));
        assert!(!empty_cell("WC010", "sel"));
        assert!(!empty_cell("0", "text"));
    }
}
