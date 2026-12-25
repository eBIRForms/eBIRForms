//! What the official page does with what a filer types in each bound number
//! box (`forms/official-entry-kinds.json`).
//!
//! The official 7.9.6 page filters each box's keys: `wholenumber` (and
//! `wholenumberNeg`, `negativeNumbers`) take digits only, so a filer
//! cannot type a decimal point there; `numbersonly`, `number` and
//! `numbersWithNegative` let one through, and some boxes have no filter. Of
//! the boxes that let a point in, some make whole pesos of the amount when
//! they are left, and the rest keep the centavos. The page draws the same
//! kinds: a whole box shows no centavos (`w`), and `e` says how it takes a
//! point ([`OfficialEntry::flag`]). A value saved with centavos still loads and
//! shows as it is: the binding, not the box, decides what the draft holds.
//!
//! The same filters decide a minus: `wholenumber` and `numbersonly` never let
//! one in, and `setToZeroIfEmpty` and `checkNumValue` put 0 for it when the
//! box is left. Those boxes are drawn with `n`: a minus is not typed there
//! ([`takes_minus`]). A negative saved in one still loads and shows.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::OnceLock;

use serde::Deserialize;
use serde_json::Value;

/// What an official box does with a decimal point.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum OfficialEntry {
    /// Its key filter takes digits only.
    Digits,
    /// It takes a point and rounds to whole pesos, half up, when left.
    Rounds,
    /// It takes a point and drops the centavos when left.
    Cuts,
    /// It takes a point and keeps the centavos.
    Centavos,
}

impl OfficialEntry {
    /// The screen schema's `e` for a whole box; `None` for one with centavos.
    pub(super) fn flag(self) -> Option<&'static str> {
        match self {
            Self::Digits => Some("digits"),
            Self::Rounds => Some("round"),
            Self::Cuts => Some("cut"),
            Self::Centavos => None,
        }
    }
}

/// One form's boxes by what the official page does with a decimal point.
#[derive(Deserialize)]
struct EntryKinds {
    digits: BTreeSet<String>,
    rounds: BTreeSet<String>,
    cuts: BTreeSet<String>,
    centavos: BTreeSet<String>,
    /// The boxes of any kind above that let a minus stay.
    minus: BTreeSet<String>,
}

#[derive(Deserialize)]
struct EntryKindsFile {
    forms: BTreeMap<String, EntryKinds>,
}

/// Every form's entry kinds, by form code.
fn entry_kinds() -> &'static BTreeMap<String, EntryKinds> {
    static KINDS: OnceLock<BTreeMap<String, EntryKinds>> = OnceLock::new();
    KINDS.get_or_init(|| {
        serde_json::from_str::<EntryKindsFile>(include_str!(
            "../../../../forms/official-entry-kinds.json"
        ))
        .expect("forms/official-entry-kinds.json is the forms' entry kinds")
        .forms
    })
}

/// What the official page does with a point typed in `key` of form `code`;
/// `None` for a box it does not type (a select, a form with no page).
pub(super) fn official_entry(code: &str, key: &str) -> Option<OfficialEntry> {
    let kinds = entry_kinds().get(code)?;
    [
        (&kinds.digits, OfficialEntry::Digits),
        (&kinds.rounds, OfficialEntry::Rounds),
        (&kinds.cuts, OfficialEntry::Cuts),
        (&kinds.centavos, OfficialEntry::Centavos),
    ]
    .into_iter()
    .find_map(|(keys, entry)| keys.contains(key).then_some(entry))
}

/// Whether the official page lets a minus typed in `key` of form `code` stay;
/// `None` as in [`official_entry`].
pub(super) fn takes_minus(code: &str, key: &str) -> Option<bool> {
    official_entry(code, key)?;
    Some(entry_kinds().get(code)?.minus.contains(key))
}

/// Whether `key` of form `code` holds whole numbers once the official page is
/// done with it; `None` as in [`official_entry`].
#[cfg(test)]
pub(super) fn official_whole(code: &str, key: &str) -> Option<bool> {
    official_entry(code, key).map(|entry| entry != OfficialEntry::Centavos)
}

/// The number kinds a whole box can be: pesos, a count, a rate.
fn number_kind(t: &Value) -> bool {
    matches!(t.as_str(), Some("money" | "num" | "pct"))
}

/// Draw a field or a column as the whole box of `entry`.
fn mark(drawn: &mut Value, entry: OfficialEntry) {
    if let Some(flag) = entry.flag() {
        drawn["w"] = Value::Bool(true);
        drawn["e"] = Value::from(flag);
    }
}

/// Draw an amount (a field or a column) as a box that takes no minus. A count
/// and a rate never take one.
fn mark_no_minus(drawn: &mut Value) {
    if matches!(drawn["t"].as_str(), Some("money" | "num")) {
        drawn["n"] = Value::Bool(true);
    }
}

/// Mark `w` and `e` on every number box, field or schedule column, the official
/// page makes whole numbers of, and `n` on every amount it takes no minus in. A
/// column has one kind when every row key the official page types in it has that
/// kind.
pub(super) fn mark_official_entries(form: &mut Value, code: &str) {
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
            let entry = field["k"]
                .as_str()
                .and_then(|key| official_entry(code, key));
            if let Some(entry) = entry
                && number_kind(&field["t"])
            {
                mark(field, entry);
            }
            if field["k"].as_str().and_then(|key| takes_minus(code, key)) == Some(false) {
                mark_no_minus(field);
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
            let mut typed = keys
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|row| row.get(c)?.as_str())
                .filter_map(|key| official_entry(code, key));
            if let Some(entry) = typed.next()
                && typed.all(|other| other == entry)
            {
                mark(col, entry);
            }
            let mut minus = keys
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|row| row.get(c)?.as_str())
                .filter_map(|key| takes_minus(code, key))
                .peekable();
            if minus.peek().is_some() && minus.all(|takes| !takes) {
                mark_no_minus(col);
            }
        }
    }
}
