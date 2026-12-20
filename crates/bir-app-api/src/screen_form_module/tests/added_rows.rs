//! A table's Add row only ever adds a row.
//!
//! A printed schedule and its continuation table (1700's Items 1-4 and rows
//! 4_1, 4_2, …; 1707's and 1707A's rows 1-4 and each schedule's rows 4 on)
//! hold one list of draft rows. This sweep finds every such pair on every form by
//! what the tables write: two tables whose rows land in the same draft
//! array. It fills the first table one row at a time through its Add row
//! (the first row it shows blank), each row's name and amount in one fill,
//! then adds two more rows through the second table's Add row, the way the
//! page does. Every row typed before must still read the same in one of the
//! two tables, and each added row must be listed in the second.

use super::row_moves::{OPENS_ROWS, open_any};
use super::*;
use crate::screen_form_module::added_rows::{REFUSAL, empty_cell};

/// The pairs the sweep drives, as "<form> <first table's first box> ->
/// <second table's first box>": the second table's rows land in the same
/// draft array as the first's. A pair found that is not listed fails the
/// sweep, so a new one is looked at; a listed one no longer driven fails too.
const DRIVEN: &[&str] = &[
    "1700 frm1700:rdoPg2I1PartVIEmployeeT -> frm1700:rdoPg2I4_1PartVIEmployeeT",
    "1707 frm1707:txtPg2P4Sch2NameOfCorpStock1 -> frm1707:txtPg2Pt4S2_1Col1",
    "1707 frm1707:txtPg2P4Sch3Particulars1 -> frm1707:txtPg2Pt4S3_1Col1",
    "1707A frm1707Av2021:txtS1C1DateOfTransactionI1 -> frm1707Av2021:txtS1C1DateOfTransaction_1",
    "2200M frm2200M:txtSched1_PlaceOfRemoval1 -> frm2200M:txtSched1ATC11",
    "2200M frm2200M:txtSched1_PlaceOfRemoval1 -> frm2200M:txtSched1_PlaceOfRemoval4",
    "2200M frm2200M:txtSched1_PlaceOfRemoval1 -> frm2200M:txtSched1_description9",
    "2200M frm2200M:txtSched1_PlaceOfRemoval4 -> frm2200M:txtSched1ATC11",
    "2200M frm2200M:txtSched1_PlaceOfRemoval4 -> frm2200M:txtSched1_description9",
    "2200M frm2200M:txtSched1_description9 -> frm2200M:txtSched1ATC11",
    "2200P frm2200P:txtSched1ATC26 -> frm2200P:txtSched1ATC28",
    "2200P frm2200P:txtSched1PlaceOfRemoval1 -> frm2200P:txtSched1ATC26",
    "2200P frm2200P:txtSched1PlaceOfRemoval1 -> frm2200P:txtSched1ATC28",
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

/// The column the sweep types each row's amount into: the first typed money.
fn amount_column(grid: &Grid) -> Option<usize> {
    grid.columns
        .iter()
        .position(|(_, kind, computed)| kind == "money" && !computed)
}

/// The draft array the text landed in: the pointer of the string that reads
/// it, up to its row number.
fn array_of(draft: &Value, text: &str) -> Option<String> {
    fn find(value: &Value, text: &str, at: &str) -> Option<String> {
        match value {
            Value::String(s) if s.trim().eq_ignore_ascii_case(text) => Some(at.to_string()),
            Value::Object(fields) => fields
                .iter()
                .find_map(|(k, v)| find(v, text, &format!("{at}/{k}"))),
            Value::Array(items) => items
                .iter()
                .enumerate()
                .find_map(|(n, v)| find(v, text, &format!("{at}/{n}"))),
            _ => None,
        }
    }
    let at = find(draft, text, "")?;
    let parts: Vec<&str> = at.split('/').collect();
    let row = parts
        .iter()
        .rposition(|part| part.parse::<usize>().is_ok())?;
    Some(parts[..row].join("/"))
}

/// A return and its screen as a sequence of fills leaves them.
#[derive(Clone)]
struct Screen {
    draft: Value,
    values: Value,
}

impl Screen {
    /// One row through the table's Add row: its name, and its amount in the
    /// same fill (the name alone when the amount is refused). `None` when
    /// the table shows no blank row; the refusal when the row is refused.
    fn add(
        &mut self,
        code: &str,
        grid: &Grid,
        text: &str,
        amount: &str,
    ) -> Option<Result<(), String>> {
        let r = add_row(grid, &self.values)?;
        let row = &grid.rows[r];
        let name = row[name_column(grid)?].clone();
        let mut tries = vec![json!({ name.clone(): text })];
        if let Some(column) = amount_column(grid) {
            tries.insert(
                0,
                json!({ name.clone(): text, row[column].clone(): amount }),
            );
        }
        let mut why = String::new();
        for edits in tries {
            let answer = fill(code, &self.draft, edits);
            match refusals(&answer) {
                None => {
                    self.draft = answer["draft"].clone();
                    self.values = answer["values"].clone();
                    return Some(Ok(()));
                }
                Some(refused) => why = refused,
            }
        }
        Some(Err(why))
    }

    fn lists(&self, grid: &Grid, text: &str) -> bool {
        let Some(column) = name_column(grid) else {
            return false;
        };
        grid.rows.iter().any(|row| {
            shown(&self.values, &row[column])
                .trim()
                .eq_ignore_ascii_case(text)
        })
    }
}

#[test]
fn an_added_row_never_changes_an_earlier_row() {
    setup();
    let mut driven: BTreeSet<String> = BTreeSet::new();
    let mut failures: Vec<String> = Vec::new();
    for kind in AgentFormKind::all() {
        let code = kind.form_code();
        let grids = grids(code);
        for (a, first) in grids.iter().enumerate() {
            if name_column(first).is_none() {
                continue;
            }
            let opened = open_any(code);
            let mut screen = Screen {
                draft: opened["draft"].clone(),
                values: opened["values"].clone(),
            };
            if let Some((_, answers)) = OPENS_ROWS.iter().find(|(form, _)| *form == code) {
                let edits: Map<String, Value> = answers
                    .iter()
                    .map(|(k, v)| ((*k).to_string(), json!(v)))
                    .collect();
                let answer = fill(code, &screen.draft, Value::Object(edits));
                screen.draft = answer["draft"].clone();
                screen.values = answer["values"].clone();
            }
            // The first table, one row at a time, until it is full or a row
            // is refused (a printed row the continuation fills, a row shut).
            let mut typed: Vec<String> = Vec::new();
            while typed.len() < MOST_ROWS {
                let text = format!("ROW {}", typed.len() + 1);
                let amount = format!("{}", 100 * (typed.len() + 1));
                match screen.add(code, first, &text, &amount) {
                    Some(Ok(())) => typed.push(text),
                    _ => break,
                }
            }
            let Some(list) = typed.first().and_then(|text| array_of(&screen.draft, text)) else {
                continue;
            };
            for more in grids.iter().skip(a + 1) {
                if name_column(more).is_none() {
                    continue;
                }
                let mut tried = screen.clone();
                match tried.add(code, more, "ROW NEW 1", "1000") {
                    Some(Ok(())) => {}
                    // The guard refused it: the table's Add row opened a
                    // row the screen showed blank that the draft holds.
                    Some(Err(why)) if why.contains(REFUSAL) => {
                        failures.push(format!(
                            "{code} {} -> {}: Add row after {} rows opened a held row",
                            first.rows[0][0],
                            more.rows[0][0],
                            typed.len()
                        ));
                        continue;
                    }
                    _ => continue,
                }
                if array_of(&tried.draft, "ROW NEW 1").as_ref() != Some(&list) {
                    continue;
                }
                let name = format!("{code} {} -> {}", first.rows[0][0], more.rows[0][0]);
                driven.insert(name.clone());
                let mut earlier = typed.clone();
                for added in ["ROW NEW 1", "ROW NEW 2"] {
                    if added == "ROW NEW 2" {
                        match tried.add(code, more, added, "2000") {
                            None => break,
                            Some(Err(why)) => {
                                failures.push(format!("{name}: {added} was refused: {why}"));
                                break;
                            }
                            Some(Ok(())) => {}
                        }
                    }
                    for text in &earlier {
                        if !tried.lists(first, text) && !tried.lists(more, text) {
                            failures.push(format!("{name}: {text} is gone after {added}"));
                        }
                    }
                    if !tried.lists(more, added) {
                        failures.push(format!("{name}: {added} is not listed in the second table"));
                    }
                    earlier.push(added.to_string());
                }
            }
        }
    }
    assert!(failures.is_empty(), "{failures:#?}");
    let expected: BTreeSet<String> = DRIVEN.iter().map(|pair| (*pair).to_string()).collect();
    assert_eq!(driven, expected);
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

/// 1700: a sixth employer typed with its amounts in one fill is a new row;
/// Item 4's OTHERS subtotal follows it, and all six employers are kept.
#[test]
fn a_sixth_1700_employer_with_its_amounts_in_one_fill_is_kept() {
    setup();
    let opened = open("1700", 0);
    let name = |row: &str| format!("frm1700:txtPg2I{row}PartVIEmployerName1");
    let mut edits = Map::new();
    for (row, employer) in [
        ("1", "First"),
        ("2", "Second"),
        ("3", "Third"),
        ("4", "Fourth"),
    ] {
        edits.insert(name(row), json!(employer));
    }
    let four = fill("1700", &opened["draft"], Value::Object(edits));
    let five = fill("1700", &four["draft"], json!({ name("4_2"): "Fifth" }));
    assert_eq!(five["rejected"], json!({}));
    let six = fill(
        "1700",
        &five["draft"],
        json!({
            name("4_3"): "Sixth",
            "frm1700:txtPg2ISched1c_4_3REG": "1000",
            "frm1700:txtPg2ISched1d_4_3CIFR": "200",
            "frm1700:txtPg2ISched1e_4_3TW": "50",
        }),
    );
    assert_eq!(six["rejected"], json!({}));
    let names: Vec<&str> = six["draft"]["employers"]
        .as_array()
        .unwrap()
        .iter()
        .map(|employer| employer["name"].as_str().unwrap())
        .collect();
    assert_eq!(
        names,
        ["First", "Second", "Third", "Fourth", "Fifth", "Sixth"]
    );
    assert_eq!(
        six["values"]["frm1700:txtPg2I4PartVIEmployerName1"],
        "OTHERS"
    );
}

/// 1707A: with four gains (and four losses) each continuation table lists
/// the fourth in its row 4, so its Add row opens row 5; a fifth and then a
/// sixth row typed with every amount in one fill are kept after the rest.
#[test]
fn a_fifth_and_sixth_1707a_gain_and_loss_are_added_after_the_fourth() {
    setup();
    let opened = open("1707A", 1);
    let row = |schedule: &str, n: &str, corporation: &str| {
        let key = |column: &str| format!("frm1707Av2021:txt{schedule}{column}{n}");
        let mut edits = Map::new();
        edits.insert(key("C1DateOfTransaction"), json!("03/15/2026"));
        edits.insert(key("C2NameOfCorporateStock"), json!(corporation));
        edits.insert(key("C3SellingPrice"), json!("1000"));
        edits.insert(key("C4Cost"), json!("400"));
        if schedule == "S1" {
            edits.insert(key("C6TaxPaid"), json!("10"));
        }
        edits
    };
    let mut edits = Map::new();
    for (n, at) in ["I1", "I2", "I3", "_1"].iter().enumerate() {
        edits.extend(row("S1", at, &format!("Gain {}", n + 1)));
        edits.extend(row("S2", at, &format!("Loss {}", n + 1)));
    }
    let mut answer = fill("1707A", &opened["draft"], Value::Object(edits));
    assert_eq!(answer["rejected"], json!({}));
    for schedule in ["S1", "S2"] {
        let fourth = format!("frm1707Av2021:txt{schedule}C2NameOfCorporateStock_1");
        let expected = if schedule == "S1" { "GAIN 4" } else { "LOSS 4" };
        assert_eq!(answer["values"][&fourth], expected, "{schedule} row 4");
    }
    for (at, n) in [("_2", 5), ("_3", 6)] {
        let mut edits = row("S1", at, &format!("Gain {n}"));
        edits.extend(row("S2", at, &format!("Loss {n}")));
        answer = fill("1707A", &answer["draft"], Value::Object(edits));
        assert_eq!(answer["rejected"], json!({}), "row {n}");
    }
    for (rows, word) in [("gains", "Gain"), ("losses", "Loss")] {
        let names: Vec<&str> = answer["draft"][rows]
            .as_array()
            .unwrap()
            .iter()
            .map(|row| row["corporation"].as_str().unwrap())
            .collect();
        let expected: Vec<String> = (1..=6).map(|n| format!("{word} {n}")).collect();
        assert_eq!(names, expected, "{rows}");
    }
}

/// 1707: with four shares (and four expenses) each continuation table lists
/// the fourth in its row 1, so its Add row opens row 2; a fifth and then a
/// sixth row typed with every amount in one fill are kept after the rest.
#[test]
fn a_fifth_and_sixth_1707_share_and_expense_are_added_after_the_fourth() {
    setup();
    let opened = open("1707", 1);
    let share = |n: usize, cells: [&str; 4]| -> Map<String, Value> {
        let values = [
            format!("Share {n}"),
            "1000".to_string(),
            format!("C-{n}"),
            "5000".to_string(),
        ];
        cells
            .iter()
            .zip(values)
            .map(|(key, value)| (format!("frm1707:{key}"), json!(value)))
            .collect()
    };
    let expense = |n: usize, cells: [&str; 2]| -> Map<String, Value> {
        cells
            .iter()
            .zip([format!("Expense {n}"), "250".to_string()])
            .map(|(key, value)| (format!("frm1707:{key}"), json!(value)))
            .collect()
    };
    let mut edits = Map::new();
    for n in 1..=4 {
        edits.extend(share(
            n,
            [
                &format!("txtPg2P4Sch2NameOfCorpStock{n}"),
                &format!("txtPg2P4Sch2NoOfShares{n}"),
                &format!("txtPg2P4Sch2StockCertNo{n}"),
                &format!("txtPg2P4Sch2TaxBaseSellPrice{n}"),
            ],
        ));
        edits.extend(expense(
            n,
            [
                &format!("txtPg2P4Sch3Particulars{n}"),
                &format!("txtPg2P4Sch3Amount{n}"),
            ],
        ));
    }
    let mut answer = fill("1707", &opened["draft"], Value::Object(edits));
    assert_eq!(answer["rejected"], json!({}));
    assert_eq!(answer["values"]["frm1707:txtPg2Pt4S2_1Col1"], "SHARE 4");
    assert_eq!(answer["values"]["frm1707:txtPg2Pt4S3_1Col1"], "EXPENSE 4");
    for (k, n) in [(2, 5), (3, 6)] {
        let mut edits = share(
            n,
            [
                &format!("txtPg2Pt4S2_{k}Col1"),
                &format!("txtPg2Pt4S2_{k}Col2"),
                &format!("txtPg2Pt4S2_{k}Col3"),
                &format!("txtPg2Pt4S2_{k}Col4"),
            ],
        );
        edits.extend(expense(
            n,
            [
                &format!("txtPg2Pt4S3_{k}Col1"),
                &format!("txtPg2Pt4S3_{k}Col2"),
            ],
        ));
        answer = fill("1707", &answer["draft"], Value::Object(edits));
        assert_eq!(answer["rejected"], json!({}), "row {n}");
    }
    for (rows, field, word) in [
        ("shares", "corporation", "Share"),
        ("expenses", "particulars", "Expense"),
    ] {
        let names: Vec<String> = answer["draft"][rows]
            .as_array()
            .unwrap()
            .iter()
            .map(|row| row[field].as_str().unwrap().to_uppercase())
            .collect();
        let expected: Vec<String> = (1..=6)
            .map(|n| format!("{word} {n}").to_uppercase())
            .collect();
        assert_eq!(names, expected, "{rows}");
    }
}
