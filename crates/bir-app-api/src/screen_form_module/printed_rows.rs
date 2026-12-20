//! Rows a return does not hold print nothing.
//!
//! A schedule the filer grows row by row ("Add row") prints only the rows
//! the return holds. The print map comes from the form's official field
//! map, which writes every fixed row of the official layout (an empty row
//! as empty codes and `0.00` amounts, as the official program files it),
//! and the print's zero defaults (`apply_print_zero_defaults`) then give
//! each empty amount box its official zero. Both stay in the filed XML;
//! the printed sheet leaves the boxes of a row not added blank.
//!
//! A row is held when one of its shown boxes holds something, the page's
//! own rule (`session.ts` `emptyCell`): a code or a name, a picked choice,
//! or an amount other than zero. Tables whose rows the sheet preprints
//! (`row_labels`: a row per printed caption) always print every row.

use std::collections::BTreeMap;

use serde_json::Value;

/// Whether a printed value in a column of type `kind` holds nothing, as the
/// page reads its box: empty or `false` anywhere; an amount column's zero
/// (`0`, `0.00`, `0%`, `₱0.00`); an unticked choice; a list still on its
/// `0` placeholder; and the print's own zero defaults (`0`, `0.00`), which
/// land in some text columns too (2550Q's receipt numbers). A text
/// column's `-` is something written.
fn holds_nothing(value: &str, kind: &str) -> bool {
    let value = value.trim();
    if matches!(value, "" | "false" | "0" | "0.00") {
        return true;
    }
    match kind {
        "money" | "num" | "pct" | "int" => value
            .chars()
            .all(|c| matches!(c, '0' | '.' | ',' | '-' | '+' | '%' | '₱') || c.is_whitespace()),
        "chk" | "radio" => !matches!(value, "true" | "1" | "Y"),
        "sel" => value == "0" || value.starts_with("catalog:"),
        _ => false,
    }
}

/// The keys of every row of a growing schedule table on `form` that the
/// print map shows as not held, table by table in schema order.
pub(super) fn rows_not_held(form: &Value, fields: &BTreeMap<String, String>) -> Vec<Vec<String>> {
    let mut rows = Vec::new();
    for item in form["parts"]
        .as_array()
        .into_iter()
        .flatten()
        .flat_map(|part| part["items"].as_array().into_iter().flatten())
    {
        let Some(keys) = item["keys"].as_array() else {
            continue;
        };
        if item.get("row_labels").is_some() {
            continue;
        }
        let cols = item["cols"].as_array().cloned().unwrap_or_default();
        let shown = |c: usize| cols.get(c).is_some_and(|col| col["t"] != "hidden");
        let input = |c: usize| {
            shown(c)
                && cols
                    .get(c)
                    .is_some_and(|col| col["c"].as_u64() != Some(1) && col["c"] != true)
        };
        // A table whose every shown column is computed decides on those.
        let any_input = (0..cols.len()).any(input);
        for row in keys {
            let row: Vec<String> = row
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|k| k.as_str().map(str::to_string))
                .collect();
            let held = row.iter().enumerate().any(|(c, key)| {
                (if any_input { input(c) } else { shown(c) })
                    && fields.get(key).is_some_and(|v| {
                        !holds_nothing(
                            v,
                            cols.get(c)
                                .and_then(|col| col["t"].as_str())
                                .unwrap_or("text"),
                        )
                    })
            });
            if !held {
                rows.push(row);
            }
        }
    }
    rows
}

/// Blanks every box of a growing schedule row the return does not hold,
/// on the print map only.
pub(crate) fn blank_rows_not_held(form_code: &str, fields: &mut BTreeMap<String, String>) {
    let Some(form) = super::schema_entry(form_code) else {
        return;
    };
    for row in rows_not_held(form, fields) {
        for key in row {
            if let Some(value) = fields.get_mut(&key) {
                value.clear();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn map(pairs: &[(&str, &str)]) -> BTreeMap<String, String> {
        pairs
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect()
    }

    #[test]
    fn a_zero_amount_a_placeholder_and_false_hold_nothing() {
        for v in [
            "", " ", "0", "0.00", "0%", "₱0.00", "0.0", "-0.00", "false", "0,000.00",
        ] {
            assert!(holds_nothing(v, "money"), "{v:?}");
        }
        for v in ["10.00", "1", "0.01", "-5.00"] {
            assert!(!holds_nothing(v, "money"), "{v:?}");
        }
        for (v, kind) in [
            ("", "text"),
            ("false", "text"),
            ("0.00", "text"),
            ("0", "text"),
            ("false", "chk"),
            ("0", "sel"),
            ("catalog:atc", "sel"),
        ] {
            assert!(holds_nothing(v, kind), "{v:?} in {kind}");
        }
        for (v, kind) in [
            ("US", "text"),
            ("-", "text"),
            ("00123", "text"),
            ("true", "chk"),
            ("PEZA", "sel"),
            ("2", "sel"),
        ] {
            assert!(!holds_nothing(v, kind), "{v:?} in {kind}");
        }
    }

    #[test]
    fn a_row_is_held_by_a_shown_input_box_and_preprinted_rows_always_print() {
        let form = json!({"parts": [{"items": [
            {"keys": [["a1", "b1", "t1"], ["a2", "b2", "t2"]],
             "cols": [{"t": "text"}, {"t": "money"}, {"t": "money", "c": 1}]},
            {"keys": [["p1"], ["p2"]], "cols": [{"t": "money"}], "row_labels": {"caption": "", "rows": []}},
            {"keys": [["h1", "v1"]], "cols": [{"t": "hidden"}, {"t": "money"}]}
        ]}]});
        let fields = map(&[
            ("a1", "US"),
            ("b1", "30,000.00"),
            ("t1", "3,000.00"),
            ("a2", ""),
            ("b2", "0.00"),
            ("t2", "5.00"),
            ("p1", "0.00"),
            ("p2", "0.00"),
            ("h1", "X"),
            ("v1", "0.00"),
        ]);
        // Row 2's computed column alone holds a value: the row is not held. The hidden column does not hold row h1.
        assert_eq!(
            rows_not_held(&form, &fields),
            vec![vec!["a2", "b2", "t2"], vec!["h1", "v1"]]
        );
    }
}
