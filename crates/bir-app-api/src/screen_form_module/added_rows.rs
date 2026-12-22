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
//! row) shows that row with its values as soon as the printed table is
//! full, so its Add row opens the row after it. The upload writes the
//! continuation rows only once there are more rows than the printed table
//! holds; until then the printed row's boxes are what the mirror shows.

use std::collections::{BTreeMap, BTreeSet};

use bir_core::forms::agent::{self, AgentFormKind};
use serde_json::{Map, Value, json};

use super::{schema_entry, values_json};

/// The printed rows of each schedule a continuation table goes on from.
const PRINTED_ROWS: usize = 4;

/// 1700 Schedule 1's row boxes (`{n}` the row: 4, or 4_k in the "(add
/// more...)" table).
const FORM_1700_BOXES: [&str; 11] = [
    "rdoPg2I{n}PartVIEmployeeT",
    "rdoPg2I{n}PartVIEmployeeS",
    "txtPg2I{n}PartVIEmployerName1",
    "txtPg2I{n}PartVIEmployerName2",
    "txtPg2I{n}PartVIEmployerTIN1",
    "txtPg2I{n}PartVIEmployerTIN2",
    "txtPg2I{n}PartVIEmployerTIN3",
    "txtPg2I{n}PartVIEmployerBranchCode",
    "txtPg2ISched1c_{n}REG",
    "txtPg2ISched1d_{n}CIFR",
    "txtPg2ISched1e_{n}TW",
];

/// 1707A's Schedule 1 and 2 row boxes (`{n}` is `I4` printed, `_k` in the
/// continuation table).
const FORM_1707A_GAINS: [&str; 6] = [
    "txtS1C1DateOfTransaction{n}",
    "txtS1C2NameOfCorporateStock{n}",
    "txtS1C3SellingPrice{n}",
    "txtS1C4Cost{n}",
    "txtS1C5CapitalGains{n}",
    "txtS1C6TaxPaid{n}",
];
const FORM_1707A_LOSSES: [&str; 5] = [
    "txtS2C1DateOfTransaction{n}",
    "txtS2C2NameOfCorporateStock{n}",
    "txtS2C3SellingPrice{n}",
    "txtS2C4Cost{n}",
    "txtS2C5CapitalLoss{n}",
];

/// 1707's Schedule 2 and 3 printed row 4 boxes, each with the box of the
/// continuation table's row 1 that shows the same.
const FORM_1707_SHARES: [(&str, &str); 4] = [
    ("txtPg2P4Sch2NameOfCorpStock4", "txtPg2Pt4S2_1Col1"),
    ("txtPg2P4Sch2NoOfShares4", "txtPg2Pt4S2_1Col2"),
    ("txtPg2P4Sch2StockCertNo4", "txtPg2Pt4S2_1Col3"),
    ("txtPg2P4Sch2TaxBaseSellPrice4", "txtPg2Pt4S2_1Col4"),
];
const FORM_1707_EXPENSES: [(&str, &str); 2] = [
    ("txtPg2P4Sch3Particulars4", "txtPg2Pt4S3_1Col1"),
    ("txtPg2P4Sch3Amount4", "txtPg2Pt4S3_1Col2"),
];

/// A printed schedule's last row and the continuation table's first row,
/// which hold the same draft row (`rows` its array).
struct Mirror {
    rows: &'static str,
    /// Whether the page locks the printed row: the filer writes rows 4 on in
    /// the continuation table, so the printed row only ever shows them.
    printed_locked: bool,
    /// Each printed box with its continuation box.
    boxes: Vec<(String, String)>,
}

fn mirror_pairs(kind: AgentFormKind) -> Vec<Mirror> {
    let templated =
        |prefix: &str, fields: &[&str], printed: &str, more: &str| -> Vec<(String, String)> {
            fields
                .iter()
                .map(|field| {
                    (
                        format!("{prefix}{}", field.replace("{n}", printed)),
                        format!("{prefix}{}", field.replace("{n}", more)),
                    )
                })
                .collect()
        };
    let listed = |prefix: &str, pairs: &[(&str, &str)]| -> Vec<(String, String)> {
        pairs
            .iter()
            .map(|(printed, more)| (format!("{prefix}{printed}"), format!("{prefix}{more}")))
            .collect()
    };
    match kind.form_code() {
        "1700" => vec![Mirror {
            rows: "employers",
            printed_locked: false,
            boxes: templated("frm1700:", &FORM_1700_BOXES, "4", "4_1"),
        }],
        "1707" => vec![
            Mirror {
                rows: "shares",
                printed_locked: false,
                boxes: listed("frm1707:", &FORM_1707_SHARES),
            },
            Mirror {
                rows: "expenses",
                printed_locked: false,
                boxes: listed("frm1707:", &FORM_1707_EXPENSES),
            },
        ],
        "1707A" => vec![
            Mirror {
                rows: "gains",
                printed_locked: true,
                boxes: templated("frm1707Av2021:", &FORM_1707A_GAINS, "I4", "_1"),
            },
            Mirror {
                rows: "losses",
                printed_locked: true,
                boxes: templated("frm1707Av2021:", &FORM_1707A_LOSSES, "I4", "_1"),
            },
        ],
        _ => Vec::new(),
    }
}

fn rows_in(draft: &Value, field: &str) -> usize {
    draft
        .get(field)
        .and_then(Value::as_array)
        .map_or(0, Vec::len)
}

/// The screen's values with the continuation table's first row showing the
/// printed last row, while the printed table is exactly full.
pub(super) fn values(kind: AgentFormKind, draft: &Value, map: &mut BTreeMap<String, String>) {
    for mirror in mirror_pairs(kind) {
        if rows_in(draft, mirror.rows) != PRINTED_ROWS {
            continue;
        }
        for (printed, more) in mirror.boxes {
            if let Some(shown) = map.get(&printed).cloned() {
                map.insert(more, shown);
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
    for mirror in mirror_pairs(kind) {
        let rows = rows_in(draft, mirror.rows);
        for (printed, more) in mirror.boxes {
            if mirror.printed_locked || rows > PRINTED_ROWS {
                filled.insert(printed);
            } else if rows == PRINTED_ROWS {
                filled.insert(more);
            }
        }
    }
    filled
}

/// The reason a refused write shows on each of its boxes.
pub(super) const REFUSAL: &str = "This row was not saved: writing it would have changed another \
     row of the table. Close the row and open it again from its table.";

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
    /// same rows.
    fn shape(&self) -> Vec<(&str, &str)> {
        self.columns
            .iter()
            .filter(|c| c.kind != "hidden")
            .map(|c| (c.label.as_str(), c.kind.as_str()))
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
/// never stands in for one that went.
pub(super) fn moved(kind: AgentFormKind, before: &Value, after: &Value) -> BTreeSet<String> {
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
    held.into_iter()
        .filter(|(row, rows)| kept.get(row).copied().unwrap_or_default() >= rows.len())
        .flat_map(|(_, rows)| rows.into_iter().flatten().cloned())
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

/// An item's printed line that takes added rows and then reads them: a
/// description and amounts the filer can type while it has none.
struct PrintedLine {
    form: &'static str,
    item: &'static str,
    /// The draft array of its added rows.
    rows: &'static str,
    /// How many added rows it takes for the line to read them.
    reads_from: usize,
    description: &'static str,
    amounts: &'static [&'static str],
}

const PRINTED_LINES: [PrintedLine; 6] = [
    PrintedLine {
        form: "1701A",
        item: "42",
        rows: "other_income_more",
        reads_from: 2,
        description: "/other_income_42_description",
        amounts: &[
            "/taxpayer/other_income_42",
            "/spouse_column/other_income_42",
        ],
    },
    PrintedLine {
        form: "1701A",
        item: "51",
        rows: "eight_other_income_more",
        reads_from: 2,
        description: "/eight_other_income_51_description",
        amounts: &[
            "/taxpayer/eight_other_income_51",
            "/spouse_column/eight_other_income_51",
        ],
    },
    PrintedLine {
        form: "2550Q",
        item: "19",
        rows: "item_19_additional_rows",
        reads_from: 1,
        description: "/part_ii/item_19_description",
        amounts: &["/part_ii/item_19_other_credit_or_payment"],
    },
    PrintedLine {
        form: "2550Q",
        item: "42",
        rows: "item_42_additional_rows",
        reads_from: 1,
        description: "/part_iv/item_42_description",
        amounts: &["/part_iv/item_42b_other_input_tax"],
    },
    PrintedLine {
        form: "2550Q",
        item: "47",
        rows: "item_47_additional_rows",
        reads_from: 1,
        description: "/part_iv/item_47_description",
        amounts: &["/part_iv/item_47a_other_purchases"],
    },
    PrintedLine {
        form: "2550Q",
        item: "56",
        rows: "item_56_additional_rows",
        reads_from: 1,
        description: "/part_iv/item_56_description",
        amounts: &["/part_iv/item_56b_other_deduction"],
    },
];

impl PrintedLine {
    /// Whether the line holds something typed on `before` that it no longer
    /// reads on `after`, because its added rows fill it now.
    fn gave_way(&self, before: &Value, after: &Value) -> bool {
        let words = |draft: &Value| {
            let typed = draft.pointer(self.description).and_then(Value::as_str);
            typed.unwrap_or_default().trim().to_string()
        };
        let amount = |draft: &Value, at: &str| {
            let typed = draft.pointer(at).and_then(Value::as_f64);
            typed.unwrap_or_default()
        };
        rows_in(before, self.rows) < self.reads_from
            && rows_in(after, self.rows) >= self.reads_from
            && ((!words(before).is_empty() && words(before) != words(after))
                || self
                    .amounts
                    .iter()
                    .any(|at| amount(before, at) != 0.0 && amount(before, at) != amount(after, at)))
    }
}

/// What the page asks before an added row takes the place of what the filer
/// typed on the item's printed line; `None` when nothing typed goes.
pub(super) fn removes(kind: AgentFormKind, before: &Value, after: &Value) -> Option<Value> {
    let items: Vec<&str> = PRINTED_LINES
        .iter()
        .filter(|line| line.form == kind.form_code() && line.gave_way(before, after))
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
