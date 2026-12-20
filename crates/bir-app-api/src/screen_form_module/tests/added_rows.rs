//! A table's Add row only ever adds a row.
//!
//! A schedule the page draws as a table and an "(add more...)" table after
//! it (1700's Items 1-4 and rows 4_1, 4_2, …) hold one list of rows. This
//! sweep finds every such pair on every form by its columns (two tables of
//! the same columns, one after the other), fills the first table one row at
//! a time through its Add row (the first row it shows blank), then adds one
//! more row through the second table's Add row, the way the page does. Every
//! row typed before must still read the same in one of the two tables, and
//! the added row must be listed in the second.

use super::row_moves::{OPENS_ROWS, open_any};
use super::*;
use crate::screen_form_module::added_rows::empty_cell;

/// The pairs the sweep drives, as "<form> <first table's first box> ->
/// <second table's first box>". A pair found that is not listed fails the
/// sweep, so a new one is looked at; a listed one no longer driven fails too.
const DRIVEN: &[&str] = &[
    "1604E frm1604e:txtSched1RemDate1 -> frm1604e:txtSched2RemDate1",
    "1604F frm1604f:txtSched1Date1 -> frm1604f:txtSched2Date1",
    "1604F frm1604f:txtSched2Date1 -> frm1604f:txtSched3Date1",
    "1700 frm1700:rdoPg2I1PartVIEmployeeT -> frm1700:rdoPg2I4_1PartVIEmployeeT",
    "1702EX frm1702EX:txtPg3Pt6S3I3_1Col1 -> frm1702EX:txtPg3Pt6S3I6_1Col1",
    "1702EX frm1702EX:txtPg3Pt6S3I6_1Col1 -> frm1702EX:txtPg3Pt6S3I8_1Col1",
    "1702RT frm1702RT:txtPg2Pt4I54.1C1 -> frm1702RT:txtPg3Sc1I17i.1C1",
    "1702RT frm1702RT:txtPg4Sc5I3.1C1 -> frm1702RT:txtPg4Sc5I6.1C1",
    "1702RT frm1702RT:txtPg4Sc5I6.1C1 -> frm1702RT:txtPg4Sc5I8.1C1",
    "1707 frm1707:txtPg2P4Sch2NameOfCorpStock1 -> frm1707:txtPg2Pt4S2_1Col1",
    "1707 frm1707:txtPg2P4Sch3Particulars1 -> frm1707:txtPg2Pt4S3_1Col1",
    "1801 frm1801v2018:sched2AParticulars_1 -> frm1801v2018:sched3Particulars_1",
    "2200P frm2200P:txtSched1ATC26 -> frm2200P:txtSched1ATC28",
    "2550Q frm2550qv2024:totalTaxPayableNo19Description0 -> frm2550qv2024:totalTaxPayableNo42Description0",
    "2550Q frm2550qv2024:totalTaxPayableNo42Description0 -> frm2550qv2024:totalTaxPayableNo47Description0",
    "2550Q frm2550qv2024:totalTaxPayableNo47Description0 -> frm2550qv2024:totalTaxPayableNo56Description0",
    "2553 frm2553:txt14A -> frm2553:txt18A",
];

/// The most rows the sweep types into a first table.
const MOST_ROWS: usize = 40;

struct Grid {
    /// Per column: label, type, computed.
    columns: Vec<(String, String, bool)>,
    rows: Vec<Vec<String>>,
}

fn items<'a>(value: &'a Value, out: &mut Vec<&'a Value>) {
    match value {
        Value::Object(fields) => {
            if fields.get("keys").is_some_and(Value::is_array)
                && fields.get("cols").is_some_and(Value::is_array)
            {
                out.push(value);
            }
            fields.values().for_each(|field| items(field, out));
        }
        Value::Array(list) => list.iter().for_each(|item| items(item, out)),
        _ => {}
    }
}

fn grids(code: &str) -> Vec<Grid> {
    let Some(form) = schema_entry(code) else {
        return Vec::new();
    };
    let mut found = Vec::new();
    items(form, &mut found);
    found
        .into_iter()
        .map(|item| Grid {
            columns: item["cols"]
                .as_array()
                .into_iter()
                .flatten()
                .map(|col| {
                    (
                        col["l"].as_str().unwrap_or_default().to_string(),
                        col["t"].as_str().unwrap_or_default().to_string(),
                        col["c"].as_bool() == Some(true) || col["c"].as_u64() == Some(1),
                    )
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
        .filter(|grid| !grid.rows.is_empty())
        .collect()
}

fn shown<'a>(values: &'a Value, key: &str) -> &'a str {
    values.get(key).and_then(Value::as_str).unwrap_or_default()
}

/// The row the table's Add row opens: the first it shows blank.
fn add_row(grid: &Grid, values: &Value) -> Option<usize> {
    (0..grid.rows.len()).find(|&r| {
        grid.columns
            .iter()
            .zip(&grid.rows[r])
            .filter(|((_, kind, _), _)| kind != "hidden")
            .all(|((_, kind, _), key)| empty_cell(shown(values, key), kind))
    })
}

/// The column the sweep types each row's name into: the first typed text.
fn name_column(grid: &Grid) -> Option<usize> {
    grid.columns
        .iter()
        .position(|(_, kind, computed)| kind == "text" && !computed)
}

fn refusals(answer: &Value) -> Option<String> {
    answer["rejected"]
        .as_object()
        .filter(|refused| !refused.is_empty())
        .map(|refused| Value::Object(refused.clone()).to_string())
}

#[test]
fn an_added_row_never_changes_an_earlier_row() {
    setup();
    let mut driven: BTreeSet<String> = BTreeSet::new();
    let mut failures: Vec<String> = Vec::new();
    let mut not_driven: Vec<String> = Vec::new();
    for kind in AgentFormKind::all() {
        let code = kind.form_code();
        let grids = grids(code);
        for (a, b) in (1..grids.len()).map(|b| (b - 1, b)) {
            let (first, more) = (&grids[a], &grids[b]);
            if first.columns != more.columns {
                continue;
            }
            let name = format!("{code} {} -> {}", first.rows[0][0], more.rows[0][0]);
            let Some(column) = name_column(first) else {
                not_driven.push(format!("{name}: no typed text column"));
                continue;
            };
            let opened = open_any(code);
            let mut draft = opened["draft"].clone();
            let mut values = opened["values"].clone();
            if let Some((_, answers)) = OPENS_ROWS.iter().find(|(form, _)| *form == code) {
                let edits: Map<String, Value> = answers
                    .iter()
                    .map(|(k, v)| ((*k).to_string(), json!(v)))
                    .collect();
                let answer = fill(code, &draft, Value::Object(edits));
                draft = answer["draft"].clone();
                values = answer["values"].clone();
            }
            // The first table, one row at a time through its Add row.
            let mut typed: Vec<String> = Vec::new();
            let mut refused = None;
            while let Some(r) = add_row(first, &values) {
                if typed.len() == MOST_ROWS {
                    break;
                }
                let text = format!("ROW {}", typed.len() + 1);
                let answer = fill(code, &draft, json!({ first.rows[r][column].clone(): text }));
                if let Some(why) = refusals(&answer) {
                    refused = Some(why);
                    break;
                }
                draft = answer["draft"].clone();
                values = answer["values"].clone();
                typed.push(text);
            }
            if let Some(why) = refused {
                not_driven.push(format!("{name}: row {} refused: {why}", typed.len() + 1));
                continue;
            }
            if typed.is_empty() || add_row(first, &values).is_some() {
                not_driven.push(format!("{name}: the first table did not fill"));
                continue;
            }
            // One more, through the second table's Add row.
            let Some(r) = add_row(more, &values) else {
                not_driven.push(format!("{name}: the second table shows no blank row"));
                continue;
            };
            driven.insert(name.clone());
            let answer = fill(
                code,
                &draft,
                json!({ more.rows[r][column].clone(): "ROW NEW" }),
            );
            if let Some(why) = refusals(&answer) {
                failures.push(format!("{name}: the added row was refused: {why}"));
                continue;
            }
            let after = &answer["values"];
            let listed = |grid: &Grid, text: &str| {
                grid.rows
                    .iter()
                    .any(|row| shown(after, &row[column]).trim().eq_ignore_ascii_case(text))
            };
            for text in &typed {
                if !listed(first, text) && !listed(more, text) {
                    failures.push(format!("{name}: {text} is gone after the added row"));
                }
            }
            if !listed(more, "ROW NEW") {
                failures.push(format!(
                    "{name}: the added row is not listed in the second table"
                ));
            }
        }
    }
    assert!(failures.is_empty(), "{failures:#?}");
    let expected: BTreeSet<String> = DRIVEN.iter().map(|pair| (*pair).to_string()).collect();
    assert_eq!(driven, expected, "not driven: {not_driven:#?}");
}

/// 1700: with four employers the "(add more...)" table lists employer 4 in
/// row 4_1, and its Add row opens 4_2: the fifth employer is a new row.
#[test]
fn a_fifth_1700_employer_is_added_after_the_fourth() {
    setup();
    let opened = open("1700", 0);
    let mut edits = Map::new();
    for (n, name) in ["First", "Second", "Third", "Fourth"].iter().enumerate() {
        edits.insert(
            format!("frm1700:txtPg2I{}PartVIEmployerName1", n + 1),
            json!(name),
        );
    }
    let four = fill("1700", &opened["draft"], Value::Object(edits));
    assert_eq!(four["rejected"], json!({}));
    assert_eq!(
        four["values"]["frm1700:txtPg2I4_1PartVIEmployerName1"],
        "FOURTH"
    );
    assert_eq!(
        four["values"]
            .get("frm1700:txtPg2I4_2PartVIEmployerName1")
            .and_then(Value::as_str)
            .unwrap_or_default(),
        ""
    );
    let five = fill(
        "1700",
        &four["draft"],
        json!({"frm1700:txtPg2I4_2PartVIEmployerName1": "Fifth"}),
    );
    assert_eq!(five["rejected"], json!({}));
    let names: Vec<&str> = five["draft"]["employers"]
        .as_array()
        .unwrap()
        .iter()
        .map(|employer| employer["name"].as_str().unwrap())
        .collect();
    assert_eq!(names, ["First", "Second", "Third", "Fourth", "Fifth"]);
}
