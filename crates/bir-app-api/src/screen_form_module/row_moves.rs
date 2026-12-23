//! Where the row a fill wrote stands once the return has sorted its rows.
//!
//! Some returns keep their rows in a code's order: 1601EQ's ATCs in popup
//! order (`getATCCode`), likewise 1600PT, 1600VT, 1600WP, 1601FQ and 2550M.
//! Writing a row's code sorts the rows, while the page's boxes are numbered
//! (`txtTaxBase7` is the seventh row). A row drawer that writes its ATC and
//! then its tax base as two fills would put the tax base on whichever row
//! took the number. The official page instead rebuilds every row from its
//! code (`showPartIIATC` carries each row's tax base by ATC). So a fill
//! answers, for the row it wrote, the boxes that row shows in now
//! (`moved_rows`, box to box), and the drawer follows its row.
//!
//! The row is found by elimination: every other row is the same before and
//! after the fill, so each is matched to an equal row, and the one row left
//! over is the row the fill wrote. When that is not certain (several rows
//! changed, or one row matches nothing) and the rows changed order, the fill
//! answers `rows_resorted` instead: the drawer closes, and the filer opens the
//! row again by its code. A row whose code is taken away is matched the same
//! way: where it keeps another value its drawer follows it to where the
//! return sorts it; where it goes blank like the rows after it, no row is
//! certainly its own and the drawer closes.

use bir_core::forms::agent::AgentFormDef;
use serde_json::{Map, Value};

/// True for a form whose rows stay where they were typed: 2000, whose boxes
/// count their rows from 0.
pub(super) fn rows_stay(form_code: &str) -> bool {
    form_code == "2000"
}

/// A box key split at its row number: `frm1601EQ:txtTaxBase7` is
/// (`frm1601EQ:txtTaxBase`, 7).
fn numbered(key: &str) -> Option<(&str, usize)> {
    let stem = key.trim_end_matches(|ch: char| ch.is_ascii_digit());
    let number = key[stem.len()..].parse().ok()?;
    (!stem.is_empty()).then_some((stem, number))
}

/// One field as compared: blanks, nulls and zero amounts are the same, an
/// amount is compared to the cent, text trimmed.
fn same_value(value: Option<&Value>) -> String {
    match value {
        None | Some(Value::Null) | Some(Value::Bool(false)) => String::new(),
        Some(Value::Number(number)) => {
            let amount = number.as_f64().unwrap_or(0.0);
            if amount.abs() < 0.005 {
                String::new()
            } else {
                format!("{amount:.2}")
            }
        }
        Some(Value::String(text)) => text.trim().to_string(),
        Some(other) => other.to_string(),
    }
}

fn same_row(a: &Value, b: &Value) -> bool {
    match (a.as_object(), b.as_object()) {
        (Some(a_fields), Some(b_fields)) => a_fields
            .keys()
            .chain(b_fields.keys())
            .all(|field| same_value(a_fields.get(field)) == same_value(b_fields.get(field))),
        _ => a == b,
    }
}

/// A list of rows whose rows differ before and after: (rows before, rows after).
type Changed<'a> = (&'a [Value], &'a [Value]);

/// Every list of rows (an array of objects) whose rows differ between
/// `before` and `after`.
fn changed_lists<'a>(before: &'a Value, after: &'a Value, out: &mut Vec<Changed<'a>>) {
    match (before, after) {
        (Value::Object(old_fields), Value::Object(new_fields)) => {
            for (field, value) in new_fields {
                match old_fields.get(field) {
                    Some(old) => changed_lists(old, value, out),
                    None => {
                        if let Value::Array(rows) = value
                            && rows.iter().any(Value::is_object)
                        {
                            out.push((&[], rows));
                        }
                    }
                }
            }
        }
        (Value::Array(old_rows), Value::Array(new_rows))
            if old_rows.iter().chain(new_rows).any(Value::is_object)
                && (old_rows.len() != new_rows.len()
                    || old_rows
                        .iter()
                        .zip(new_rows)
                        .any(|(old, new)| !same_row(old, new))) =>
        {
            out.push((old_rows, new_rows));
        }
        _ => {}
    }
}

/// Where row `row` of `before` stands in `after`, when every other row of
/// `before` is matched to an equal row of `after` and exactly one row of
/// `after` is left.
fn new_place(before: &[Value], after: &[Value], row: usize) -> Option<usize> {
    let mut claimed = vec![false; after.len()];
    for (index, old) in before.iter().enumerate() {
        if index == row {
            continue;
        }
        // A row that kept its number first, then the first equal row.
        let kept = after
            .get(index)
            .is_some_and(|new| !claimed[index] && same_row(old, new));
        let found = if kept {
            index
        } else {
            (0..after.len()).find(|&at| !claimed[at] && same_row(old, &after[at]))?
        };
        claimed[found] = true;
    }
    let mut left = (0..after.len()).filter(|&at| !claimed[at]);
    let place = left.next()?;
    left.next().is_none().then_some(place)
}

/// A row with nothing in it.
fn blank(row: &Value) -> bool {
    row.as_object().is_some_and(|fields| {
        fields
            .values()
            .all(|value| same_value(Some(value)).is_empty())
    })
}

/// Whether a row that is the same before and after the fill stands at
/// another number now: the rows changed order.
fn reordered(before: &[Value], after: &[Value]) -> bool {
    before.iter().enumerate().any(|(index, old)| {
        !blank(old)
            && !after.get(index).is_some_and(|new| same_row(old, new))
            && after
                .iter()
                .enumerate()
                .any(|(at, new)| at != index && same_row(old, new))
    })
}

/// What a fill answers about its rows' order.
#[derive(Debug, Default, PartialEq)]
pub(super) struct RowMoves {
    /// For the one row `edits` wrote, numbered by its boxes (`txtAtcCd7` is
    /// the seventh row), when the fill moved it: every box `edits` wrote, to
    /// the box with the same stem at the row's new number.
    pub moved: Map<String, Value>,
    /// The rows changed order and no row is certain to be the one written.
    pub resorted: bool,
}

pub(super) fn row_moves(
    def: &AgentFormDef,
    edits: &Map<String, Value>,
    before: &Value,
    after: &Value,
) -> RowMoves {
    let mut answer = RowMoves::default();
    if rows_stay(&def.form_code) {
        return answer;
    }
    let mut lists = Vec::new();
    changed_lists(before, after, &mut lists);
    let [(rows_before, rows_after)] = lists.as_slice() else {
        return answer;
    };
    let numbered_keys: Vec<(&str, &str, usize)> = edits
        .keys()
        .filter(|key| def.box_def(key).is_some())
        .filter_map(|key| numbered(key).map(|(stem, number)| (key.as_str(), stem, number)))
        .collect();
    // One row: every numbered box of the fill names the same row.
    let row = numbered_keys
        .first()
        .map(|&(_, _, number)| number)
        .filter(|&number| number > 0 && numbered_keys.iter().all(|(_, _, other)| *other == number))
        .map(|number| number - 1);
    let place = row.and_then(|row| new_place(rows_before, rows_after, row));
    match (row, place) {
        (Some(row), Some(place)) => {
            if place != row {
                for (key, stem, _) in numbered_keys {
                    let to = format!("{stem}{}", place + 1);
                    if def.box_def(&to).is_some() {
                        answer.moved.insert(key.to_string(), Value::String(to));
                    }
                }
            }
        }
        _ => answer.resorted = reordered(rows_before, rows_after),
    }
    answer
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_box_key_splits_at_its_row_number() {
        assert_eq!(
            numbered("frm1601EQ:txtTaxBase7"),
            Some(("frm1601EQ:txtTaxBase", 7))
        );
        assert_eq!(numbered("frm1601EQ:optWithheld:Y"), None);
        assert_eq!(numbered("12"), None);
    }

    #[test]
    fn the_row_left_over_once_every_other_row_is_matched_is_the_written_row() {
        let before = [
            json!({"atc_code": "WI050", "tax_base": 50000.0, "tax_withheld": 2500.0}),
            json!({"atc_code": "WI060", "tax_base": 60000.0, "tax_withheld": 3000.0}),
            json!({"atc_code": "", "tax_base": 0.0, "tax_withheld": 0.0}),
        ];
        let after = [
            json!({"atc_code": "WI040", "tax_base": 0.0, "tax_withheld": 0.0}),
            json!({"atc_code": "WI050", "tax_base": 50000.0, "tax_withheld": 2500.0}),
            json!({"atc_code": "WI060", "tax_base": 60000.0, "tax_withheld": 3000.0}),
        ];
        assert_eq!(new_place(&before, &after, 2), Some(0));
        // A row appended past the end.
        assert_eq!(new_place(&before[..2], &after, 2), Some(0));
        // Another row changed too: not certain, nothing answered.
        let mut other = after.clone();
        other[1]["tax_base"] = json!(1.0);
        assert_eq!(new_place(&before, &other, 2), None);
        // ...and the rows changed order: the fill says so.
        assert!(reordered(&before, &other));
        // A row changed where it stands: no order changed.
        let mut in_place = before.clone();
        in_place[1]["tax_base"] = json!(1.0);
        assert!(!reordered(&before, &in_place));
    }
}
