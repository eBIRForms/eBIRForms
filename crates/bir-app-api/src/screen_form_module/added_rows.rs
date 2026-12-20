//! A table's "Add row" opens the first row the screen shows blank, and the
//! filer types a new row there. A write into that row may only add it: when
//! it changed any other row the screen showed (the blank row was really a
//! row the draft holds, shown empty), the write is refused whole and the
//! draft keeps every row as it was. Rows that re-sort (1601EQ's ATCs) or
//! move to another table of the same columns (1700's Item 4 to row 4_1)
//! still count as kept: a kept row is one whose boxes still read the same
//! somewhere in a table with the same columns (an amount by its value,
//! text whatever its case: the upload writes some rows in capitals).
//!
//! The screen's own reading decides what is blank and what a row holds, as
//! the table draws it (`emptyCell` and the row summary in the page's
//! `rows.tsx`): drawn columns only, a zero amount and an unticked box are
//! empty. Computed columns are left out of what a row holds: another row's
//! total may follow the new row.

use std::collections::BTreeSet;

use bir_core::forms::agent::AgentFormKind;
use serde_json::{Map, Value};

use super::schema_entry;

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
fn same_reading(value: &str, kind: &str) -> String {
    if matches!(kind, "money" | "num" | "pct" | "int") {
        let digits: String = value
            .chars()
            .filter(|ch| ch.is_ascii_digit() || matches!(ch, '.' | '-'))
            .collect();
        if let Ok(amount) = digits.parse::<f64>() {
            return format!("{amount:.2}");
        }
    }
    value
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_uppercase()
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

/// The boxes of `edits` to refuse: those written into a table row that
/// `before` showed blank, when the write left a row `before` showed no
/// longer read the same anywhere in `after`.
pub(super) fn refused(
    kind: AgentFormKind,
    before: &Value,
    after: &Value,
    edits: &Map<String, Value>,
) -> BTreeSet<String> {
    let tables = tables(kind);
    let touched = |table: &Table, r: usize| table.rows[r].iter().any(|k| edits.contains_key(k));
    let mut added = BTreeSet::new();
    for table in &tables {
        for r in 0..table.rows.len() {
            if touched(table, r) && table.blank(r, before) {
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
    let kept_everywhere = tables.iter().all(|table| {
        (0..table.rows.len())
            .filter(|&r| !touched(table, r))
            .filter_map(|r| table.holds(r, before))
            .all(|held| {
                tables
                    .iter()
                    .filter(|other| other.shape() == table.shape())
                    .any(|other| {
                        (0..other.rows.len()).any(|r| other.holds(r, after).as_ref() == Some(&held))
                    })
            })
    });
    if kept_everywhere {
        BTreeSet::new()
    } else {
        added
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bir_core::forms::queueable::QueueableKind;
    use serde_json::json;

    const KIND: AgentFormKind = AgentFormKind::Queueable(QueueableKind::Form1700);

    fn name(row: &str) -> String {
        format!("frm1700:txtPg2I{row}PartVIEmployerName1")
    }

    fn edit(row: &str) -> Map<String, Value> {
        [(name(row), json!("E"))].into_iter().collect()
    }

    #[test]
    fn a_write_into_a_row_shown_blank_that_rewrote_another_row_is_refused() {
        let before = json!({name("1"): "A", name("2"): "B", name("3"): "C", name("4"): "D"});
        let rewrote = json!({name("1"): "A", name("2"): "B", name("3"): "C", name("4"): "E"});
        assert_eq!(
            refused(KIND, &before, &rewrote, &edit("4_1")),
            BTreeSet::from([name("4_1")])
        );
    }

    #[test]
    fn a_row_that_moves_to_the_other_table_is_kept() {
        let before = json!({name("1"): "A", name("2"): "B", name("3"): "C", name("4"): "D"});
        let folded = json!({
            name("1"): "A", name("2"): "B", name("3"): "C", name("4"): "OTHERS",
            name("4_1"): "D", name("4_2"): "E",
        });
        assert!(refused(KIND, &before, &folded, &edit("4_2")).is_empty());
    }

    #[test]
    fn a_row_kept_in_capitals_with_its_amount_written_out_is_kept() {
        let regular = |row: &str| format!("frm1700:txtPg2ISched1c_{row}REG");
        let before = json!({
            name("1"): "a", name("2"): "b", name("3"): "c", name("4"): "Delta  Corp",
            regular("4"): "100",
        });
        let after = json!({
            name("1"): "A", name("2"): "B", name("3"): "C", name("4"): "OTHERS",
            name("4_1"): "DELTA CORP", regular("4_1"): "100.00", name("4_2"): "E",
        });
        assert!(refused(KIND, &before, &after, &edit("4_2")).is_empty());
    }

    #[test]
    fn a_write_into_a_row_that_holds_something_is_not_judged() {
        let before = json!({name("1"): "A", name("2"): "B", name("3"): "C", name("4"): "D"});
        let renamed = json!({name("1"): "A", name("2"): "B", name("3"): "C", name("4"): "E"});
        assert!(refused(KIND, &before, &renamed, &edit("4")).is_empty());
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
