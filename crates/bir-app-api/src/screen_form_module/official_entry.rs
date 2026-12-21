//! What the official page lets a filer type in each bound number box:
//! whole numbers only, or centavos too (`forms/official-entry-kinds.json`).
//!
//! The official 7.9.6 page filters each box's keys: `wholenumber` (and
//! `wholenumberNeg`, `negativeNumbers`) take digits only, so a filer
//! cannot type a decimal point there; `numbersonly`, `number` and
//! `numbersWithNegative` let one through. A few boxes have no filter and
//! round to whole pesos when left. The page draws the same kinds: a whole box
//! takes digits only and shows no centavos (`w`), whatever its binding keeps.
//! A value saved with centavos still loads and shows as it is: the binding,
//! not the box, decides what the draft holds.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::OnceLock;

use serde::Deserialize;
use serde_json::Value;

/// One form's boxes by what the official page lets a filer type.
#[derive(Deserialize)]
pub(super) struct EntryKinds {
    pub(super) whole: BTreeSet<String>,
    pub(super) centavos: BTreeSet<String>,
}

#[derive(Deserialize)]
struct EntryKindsFile {
    forms: BTreeMap<String, EntryKinds>,
}

/// Every form's entry kinds, by form code.
pub(super) fn entry_kinds() -> &'static BTreeMap<String, EntryKinds> {
    static KINDS: OnceLock<BTreeMap<String, EntryKinds>> = OnceLock::new();
    KINDS.get_or_init(|| {
        serde_json::from_str::<EntryKindsFile>(include_str!(
            "../../../../forms/official-entry-kinds.json"
        ))
        .expect("forms/official-entry-kinds.json is the forms' entry kinds")
        .forms
    })
}

/// Whether the official page takes whole numbers only in `key` of form
/// `code`; `None` for a box it does not type (a select, a form with no page).
pub(super) fn official_whole(code: &str, key: &str) -> Option<bool> {
    let kinds = entry_kinds().get(code)?;
    if kinds.whole.contains(key) {
        Some(true)
    } else if kinds.centavos.contains(key) {
        Some(false)
    } else {
        None
    }
}

/// The number kinds a whole box can be: pesos, a count, a rate.
fn number_kind(t: &Value) -> bool {
    matches!(t.as_str(), Some("money" | "num" | "pct"))
}

/// Mark `w` on every number box, field or schedule column, the official page
/// takes whole numbers in. A column is whole when every row key the official
/// page types in it is.
pub(super) fn mark_whole_entries(form: &mut Value, code: &str) {
    if !entry_kinds().contains_key(code) {
        return;
    }
    let items = form["parts"]
        .as_array_mut()
        .into_iter()
        .flatten()
        .flat_map(|part| part["items"].as_array_mut().into_iter().flatten());
    for item in items {
        for field in item["f"].as_array_mut().into_iter().flatten() {
            let whole = field["k"]
                .as_str()
                .is_some_and(|key| official_whole(code, key) == Some(true));
            if whole && number_kind(&field["t"]) {
                field["w"] = Value::Bool(true);
            }
        }
        let keys = item["keys"].clone();
        for (c, col) in item["cols"]
            .as_array_mut()
            .into_iter()
            .flatten()
            .enumerate()
        {
            if !number_kind(&col["t"]) {
                continue;
            }
            let typed: Vec<bool> = keys
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|row| row.get(c)?.as_str())
                .filter_map(|key| official_whole(code, key))
                .collect();
            if !typed.is_empty() && typed.iter().all(|whole| *whole) {
                col["w"] = Value::Bool(true);
            }
        }
    }
}
