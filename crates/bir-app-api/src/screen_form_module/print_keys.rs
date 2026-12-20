//! Which editor field each printed box shows (the form guide's map).
//!
//! Most printed boxes carry their field's own key. The others print a
//! print-only `derived:` key (an address split over two lines, a TIN's
//! digits in a later page's header, an amount's whole-peso comb, a date's
//! MM, DD and YYYY parts) or a later page's copy of a header field (1602Q's
//! page 2 name, `txtPage2Agent`). `forms/print-key-sources.json` names,
//! for each form, the field such a box shows; the built schema carries it
//! as `print_keys`, and the page resolves a printed box through it.
//!
//! The file is written by the ignored test `write_print_key_sources`,
//! which reads it off the forms themselves on every committed sample
//! draft: a box whose value is one shown field's value (or a piece of it),
//! and a box that changes with a field when that field alone is changed.
//! `print_key_sources_cover_every_printed_box` keeps it in step with the
//! sheets and the schema.
//!
//! `forms/print-key-joins.json` adds the boxes that evidence cannot reach
//! (period fields, gated or catalog boxes, boxes filled from other parts),
//! each joined by its form's own print writer, and wins over the sources.
//! A join is one editor key, a list of keys (the first takes a click on
//! the box, every one lights it), or `{k, when}` entries that hold only
//! while another box has the given value (1600WP's fixed ATC rows).
//!
//! `forms/print-box-notes.json` gives every printed box no editor field shows (the exceptions and `no_field`) the
//! one-line note its guide box shows on hover, from the official program's own evidence; the schema carries it as
//! `print_notes`.

use std::sync::OnceLock;

use serde_json::{Map, Value};

/// `forms/print-key-sources.json`: form code -> printed key -> editor key.
pub(super) fn sources() -> &'static Value {
    static SOURCES: OnceLock<Value> = OnceLock::new();
    SOURCES.get_or_init(|| {
        serde_json::from_str(include_str!("../../../../forms/print-key-sources.json"))
            .expect("forms/print-key-sources.json is a JSON object")
    })
}

/// `forms/print-key-joins.json`: `forms` (code -> families of `why` and `keys`) and `no_field`.
pub(super) fn joins() -> &'static Value {
    static JOINS: OnceLock<Value> = OnceLock::new();
    JOINS.get_or_init(|| {
        serde_json::from_str(include_str!("../../../../forms/print-key-joins.json"))
            .expect("forms/print-key-joins.json is a JSON object")
    })
}

/// A form's joined printed keys: printed key -> join (a key, a list, or `{k, when}` entries).
pub(super) fn joined(code: &str) -> Map<String, Value> {
    joins()["forms"][code]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|family| family["keys"].as_object())
        .flat_map(|keys| keys.iter().map(|(key, join)| (key.clone(), join.clone())))
        .collect()
}

/// A form's printed key -> editor field map: the generated sources, then the joins over them.
pub(super) fn print_keys(code: &str) -> Map<String, Value> {
    let mut map = sources()[code].as_object().cloned().unwrap_or_default();
    map.extend(joined(code));
    map
}

/// `forms/print-box-notes.json`: `forms` (code -> families of `note`, `evidence` and `keys`).
pub(super) fn notes() -> &'static Value {
    static NOTES: OnceLock<Value> = OnceLock::new();
    NOTES.get_or_init(|| {
        serde_json::from_str(include_str!("../../../../forms/print-box-notes.json"))
            .expect("forms/print-box-notes.json is a JSON object")
    })
}

/// A form's printed key -> note: what hovering a printed box no editor field shows says instead of leading to a field.
pub(super) fn print_notes(code: &str) -> Map<String, Value> {
    notes()["forms"][code]
        .as_array()
        .into_iter()
        .flatten()
        .flat_map(|family| {
            let note = family["note"].clone();
            family["keys"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
                .map(move |key| (key.to_string(), note.clone()))
        })
        .collect()
}

/// Gives a built form its `print_keys` and `print_notes` (each left out when its file names none).
pub(super) fn attach(form: &mut Value) {
    let Some(code) = form["c"].as_str().map(super::normalize_code) else {
        return;
    };
    let map = print_keys(&code);
    if !map.is_empty() {
        form["print_keys"] = Value::Object(map);
    }
    let notes = print_notes(&code);
    if !notes.is_empty() {
        form["print_notes"] = Value::Object(notes);
    }
}
