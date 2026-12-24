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
//! The files name the boxes of the rows the paper prints. A row the filer adds prints under them, and the schema leads
//! its boxes to their fields by [`ADDED_ROWS`].
//!
//! `forms/print-box-notes.json` gives every printed box no editor field shows (the exceptions and `no_field`) the
//! one-line note its guide box shows on hover, from the official program's own evidence; the schema carries it as
//! `print_notes`.

use std::collections::BTreeSet;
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

/// The boxes of a table's added rows that print through keys of their own:
/// `(form, the row's field, the keys of its boxes)`, `{n}` the row, `{n+1}`
/// the row counted from 1 where the field counts from 0. The guide leads each
/// such box to its field, and `tests/added_rows_on_paper.rs` finds the
/// field's filed value in them.
pub(super) const ADDED_ROWS: &[(&str, &str, &[&str])] = &[
    (
        "1600PT",
        "frm1600PT:txtPg1P2TaxRate{n}",
        &["derived:rate{n}"],
    ),
    (
        "1600VT",
        "frm1600VT:txtPg1P2TaxRate{n}",
        &["derived:rate{n}"],
    ),
    (
        "1600WP",
        "frm1600WP:dtSched:txtTin{n}",
        &["frm1600WP:dtSched:txtTin{n}", "derived:sched_seq{n}"],
    ),
    (
        "1601FQ",
        "frm1601FQ:txtTaxRate{n}",
        &["derived:rate{n}_whole", "derived:rate{n}_tenths"],
    ),
    (
        "1700",
        "frm1700:txtPg2I4_{n}PartVIEmployerTIN1",
        &["derived:employer4_{n}_tin"],
    ),
    (
        "1700",
        "frm1700:txtPg2I4_{n}PartVIEmployerTIN2",
        &["derived:employer4_{n}_tin"],
    ),
    (
        "1700",
        "frm1700:txtPg2I4_{n}PartVIEmployerTIN3",
        &["derived:employer4_{n}_tin"],
    ),
    (
        "1700",
        "frm1700:txtPg2I4_{n}PartVIEmployerBranchCode",
        &["derived:employer4_{n}_tin"],
    ),
    (
        "1700",
        "frm1700:txtPg2ISched1c_4_{n}REG",
        &["derived:amount_sched1_4_{n}c"],
    ),
    (
        "1700",
        "frm1700:txtPg2ISched1d_4_{n}CIFR",
        &["derived:amount_sched1_4_{n}d"],
    ),
    (
        "1700",
        "frm1700:txtPg2ISched1e_4_{n}TW",
        &["derived:amount_sched1_4_{n}e"],
    ),
    (
        "1701A",
        "frm1701A:txtmodalPartIVA_{n}C2",
        &["derived:amount:txtmodalPartIVA_{n}C2"],
    ),
    (
        "1701A",
        "frm1701A:txtmodalPartIVA_{n}C3",
        &["derived:amount:txtmodalPartIVA_{n}C3"],
    ),
    (
        "1701A",
        "frm1701A:txtmodalPartIVB_{n}C2",
        &["derived:amount:txtmodalPartIVB_{n}C2"],
    ),
    (
        "1701A",
        "frm1701A:txtmodalPartIVB_{n}C3",
        &["derived:amount:txtmodalPartIVB_{n}C3"],
    ),
    (
        "1702EX",
        "frm1702EX:txtPg3Pt6S1I17_{n}Col2",
        &["derived:amount:txtPg3Pt6S1I17_{n}Col2"],
    ),
    (
        "1702EX",
        "frm1702EX:txtPg3Pt6S2I4_{n}Col3",
        &["derived:amount:txtPg3Pt6S2I4_{n}Col3"],
    ),
    (
        "1702EX",
        "frm1702EX:txtPg3Pt6S3I3_{n}Col2",
        &["derived:amount:txtPg3Pt6S3I3_{n}Col2"],
    ),
    (
        "1702EX",
        "frm1702EX:txtPg3Pt6S3I6_{n}Col2",
        &["derived:amount:txtPg3Pt6S3I6_{n}Col2"],
    ),
    (
        "1702EX",
        "frm1702EX:txtPg3Pt6S3I8_{n}Col2",
        &["derived:amount:txtPg3Pt6S3I8_{n}Col2"],
    ),
    // Column D is worked out from the row's own columns.
    (
        "1702MX",
        "frm1702MX:txtPg6Sc6_{n}Col5",
        &["frm1702MX:txtPg6Sc6_{n}Col5", "frm1702MX:txtPg6Sc6_{n}Col6"],
    ),
    // Row 5 shows its popup's subtotal; `{n}` is the schedule.
    (
        "2552",
        "Pg2Pt5Sch{n}SubTotal",
        &["frm2552:txtPg2Pt5Sch{n}TaxDue5"],
    ),
    (
        "2550M",
        "frm2550m:txtAtcCde{n}",
        &["frm2550m:txtAtcCde{n}", "derived:sched1_industry{n}"],
    ),
    ("2550Q", "txtDateCovered3{n}", &["derived:sched3_period{n}"]),
    (
        "2550Q",
        "txtDateCovered3To{n}",
        &["derived:sched3_period{n}"],
    ),
    ("2550Q", "txtDate4{n}", &["derived:sched4_period{n}"]),
    ("2550Q", "txtDate4To{n}", &["derived:sched4_period{n}"]),
    (
        "2550Q",
        "frm2550qv2024:totalTaxPayableNo19Description{n}",
        &["derived:item19_{n+1}_description"],
    ),
    (
        "2550Q",
        "frm2550qv2024:totalTaxPayableNo19Amount{n}",
        &["derived:item19_{n+1}_amount"],
    ),
    (
        "2550Q",
        "frm2550qv2024:totalTaxPayableNo42Description{n}",
        &["derived:item42_{n+1}_description"],
    ),
    (
        "2550Q",
        "frm2550qv2024:totalTaxPayableNo42Amount{n}",
        &["derived:item42_{n+1}_amount"],
    ),
    (
        "2550Q",
        "frm2550qv2024:totalTaxPayableNo47Description{n}",
        &["derived:item47_{n+1}_description"],
    ),
    (
        "2550Q",
        "frm2550qv2024:totalTaxPayableNo47Amount{n}",
        &[
            "derived:item47_{n+1}_amount",
            "derived:item47_{n+1}_input_tax",
        ],
    ),
    (
        "2550Q",
        "frm2550qv2024:totalTaxPayableNo56Description{n}",
        &["derived:item56_{n+1}_description"],
    ),
    (
        "2550Q",
        "frm2550qv2024:totalTaxPayableNo56Amount{n}",
        &["derived:item56_{n+1}_amount"],
    ),
];

/// The amount of the line that totals a table's added rows under its last
/// printed one ("Other Selected ATC"): `(form, its key)`. No field of the
/// page holds it.
const ADDED_ROWS_TOTALS: [(&str, &str); 4] = [
    ("1600PT", "grow:subtotal:1600-pt-2018:Part II"),
    ("1600VT", "grow:subtotal:1600-vt-2018:Part II"),
    ("1601EQ", "grow:subtotal:1601eq-2019:Part II"),
    ("1601FQ", "grow:subtotal:1601-fq-2020:Part II"),
];

/// What the guide says at it.
const ADDED_ROWS_TOTAL_NOTE: &str = "The sum of the rows you added, printed below this line.";

/// The key an [`ADDED_ROWS`] template has in row `row`.
pub(super) fn key_in(template: &str, row: usize) -> String {
    template
        .replace("{n+1}", &(row + 1).to_string())
        .replace("{n}", &row.to_string())
}

/// `template`'s row in `key`, if the key is one of its rows'.
pub(super) fn row_in(template: &str, key: &str) -> Option<usize> {
    let (before, after) = template.split_once("{n}")?;
    let middle = key.strip_prefix(before)?.strip_suffix(after)?;
    (!middle.is_empty() && middle.bytes().all(|byte| byte.is_ascii_digit()))
        .then(|| middle.parse().ok())
        .flatten()
}

/// The boxes of [`ADDED_ROWS`] in every row the page's tables hold: printed key -> editor key.
fn added_rows(form: &Value, code: &str) -> Vec<(String, Value)> {
    let items = form["parts"]
        .as_array()
        .into_iter()
        .flatten()
        .flat_map(|part| part["items"].as_array().into_iter().flatten());
    let fields: BTreeSet<&str> = items
        .flat_map(|item| item["keys"].as_array().into_iter().flatten())
        .flat_map(|row| row.as_array().into_iter().flatten())
        .filter_map(Value::as_str)
        .collect();
    let mut found = Vec::new();
    for key in fields.iter().copied() {
        for (_, field, boxes) in ADDED_ROWS.iter().filter(|(form, ..)| *form == code) {
            if let Some(row) = row_in(field, key) {
                let printed = boxes.iter().map(|template| key_in(template, row));
                let print_only = printed.filter(|key| !fields.contains(key.as_str()));
                found.extend(print_only.map(|printed| (printed, Value::from(key))));
            }
        }
    }
    found
}

/// Gives a built form its `print_keys` and `print_notes` (each left out when its file names none).
pub(super) fn attach(form: &mut Value) {
    let Some(code) = form["c"].as_str().map(super::normalize_code) else {
        return;
    };
    let mut map = print_keys(&code);
    for (printed, field) in added_rows(form, &code) {
        map.entry(printed).or_insert(field);
    }
    if !map.is_empty() {
        form["print_keys"] = Value::Object(map);
    }
    let mut notes = print_notes(&code);
    for (_, total) in ADDED_ROWS_TOTALS.iter().filter(|(form, _)| *form == code) {
        notes.insert(total.to_string(), ADDED_ROWS_TOTAL_NOTE.into());
    }
    if !notes.is_empty() {
        form["print_notes"] = Value::Object(notes);
    }
}
