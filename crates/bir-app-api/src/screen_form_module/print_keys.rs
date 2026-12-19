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

use std::sync::OnceLock;

use serde_json::Value;

/// `forms/print-key-sources.json`: form code -> printed key -> editor key.
pub(super) fn sources() -> &'static Value {
    static SOURCES: OnceLock<Value> = OnceLock::new();
    SOURCES.get_or_init(|| {
        serde_json::from_str(include_str!("../../../../forms/print-key-sources.json"))
            .expect("forms/print-key-sources.json is a JSON object")
    })
}

/// Gives a built form its `print_keys` (none when the file names none).
pub(super) fn attach(form: &mut Value) {
    let Some(code) = form["c"].as_str().map(super::normalize_code) else {
        return;
    };
    if let Some(map) = sources().get(&code).filter(|map| map.as_object().is_some_and(|m| !m.is_empty())) {
        form["print_keys"] = map.clone();
    }
}
