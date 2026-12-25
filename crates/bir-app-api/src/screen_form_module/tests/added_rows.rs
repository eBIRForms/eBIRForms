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
use crate::screen_form_module::added_rows::{
    REFUSAL, column_name, empty_cell, moved, same_reading,
};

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
    "2552 frm2552:txtPg2Pt5Sch1Date1 -> frm2552:txtPg2Pt5Sch1_1Col1",
    "2552 frm2552:txtPg2Pt5Sch2Date1 -> frm2552:txtPg2Pt5Sch2_1Col1",
    "2552 frm2552:txtPg2Pt5Sch3Date1 -> frm2552:txtPg2Pt5Sch3_1Col1",
];

/// Tables without a typed text column, which this sweep cannot tell rows
/// apart in: it leaves them out. The Add row sweep below fills them in.
const UNNAMED: &[&str] = &[
    "1600PT frm1600PT:txtAtcCd1",
    "1600PT frm1600PT:txtAtcCd6",
    "1600VT frm1600VT:txtAtcCd1",
    "1600VT frm1600VT:txtAtcCd6",
    "1600WP frm1600WP:txtAtcCode1",
    "1601EQ frm1601EQ:txtAtcCd1",
    "1601EQ frm1601EQ:txtAtcCd7",
    "1601FQ drpTreatyCode0",
    "1601FQ frm1601FQ:txtAtcCode1",
    "1601FQ frm1601FQ:txtAtcCode7",
    "1701 frm1701:txtPg3IShed6_4Year",
    "2000 drpATCCode0",
    "2200A frm2200Av2020:txtSched1_1A_2020_Export",
    "2200A frm2200Av2020:txtSched1_1B_2020_Export",
    "2200A frm2200Av2020:txtSched1_2A_2020A_Export",
    "2200A frm2200Av2020:txtSched1_2A_2020_Export",
    "2200A frm2200Av2020:txtSched1_2B_2020_Export",
    "2200A frm2200Av2020:txtSched1_2C_2020_Export",
    "2200A frm2200Av2020:txtSched1_2D_2020_Export",
    "2200A frm2200Av2020:txtSched1_3A_2020A_Export",
    "2200A frm2200Av2020:txtSched1_3A_2020_Export",
    "2200A frm2200Av2020:txtSched1_3B_2020_Export",
    "2200C frm2200C:CPPexmpt1",
    "2200M frm2200M:LocallyExtractedRate1",
    "2200M frm2200M:txtSched1_ImportedTaxableG1",
    "2200M frm2200M:txtSched1_ImportedTaxableG9",
    "2200M frm2200M:txtSched1_VOMRITaxableA4",
    "2200T frm2200Tv2020:txtSched1_1A_2020_Export",
    "2200T frm2200Tv2020:txtSched1_1B_2020_Export",
    "2200T frm2200Tv2020:txtSched1_1C_2020_Export",
    "2200T frm2200Tv2020:txtSched1_2_2020_Export",
    "2200T frm2200Tv2020:txtSched1_3A_2020_Export",
    "2200T frm2200Tv2020:txtSched1_3B_2020_Export",
    "2200T frm2200Tv2020:txtSched1_4A_2020_Export",
    "2200T frm2200Tv2020:txtSched1_4B_2020_Export",
    "2200T frm2200Tv2020:txtSched1_5_2020_Export",
    "2200T frm2200Tv2020:txtSched1_6_10ml_Export",
    "2200T frm2200Tv2020:txtSched1_7A_2020_Export",
    "2200T frm2200Tv2020:txtSched1_7B_2020_Export",
    "2200T frm2200Tv2020:txtSched1_xt080_Export",
    "2550M frm2550m:txtAtcCde1",
    "2551Q drpATC1",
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
                        column_name(col["l"].as_str().unwrap_or_default()).to_string(),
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

/// The row the sweep fills in next: the one Add row opens or, in a table
/// whose rows come with something in them (a rate, a code the form names),
/// the first not yet `done` with a typed box left blank.
fn next_row(grid: &Grid, values: &Value, done: &BTreeSet<usize>) -> Option<usize> {
    add_row(grid, values).or_else(|| {
        (0..grid.rows.len()).find(|r| {
            !done.contains(r)
                && grid
                    .columns
                    .iter()
                    .zip(&grid.rows[*r])
                    .any(|((_, kind, computed), key)| {
                        !computed && kind != "hidden" && empty_cell(shown(values, key), kind)
                    })
        })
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
    /// every row of the table has a name; the refusal when the row is refused.
    fn add(
        &mut self,
        code: &str,
        grid: &Grid,
        text: &str,
        amount: &str,
    ) -> Option<Result<(), String>> {
        let named = name_column(grid)?;
        // 2552's Schedule 1 prints its rate on every row, blank or not.
        let r = add_row(grid, &self.values).or_else(|| {
            grid.rows
                .iter()
                .position(|row| shown(&self.values, &row[named]).trim().is_empty())
        })?;
        let row = &grid.rows[r];
        let name = row[named].clone();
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
    let mut unnamed: BTreeSet<String> = BTreeSet::new();
    for kind in AgentFormKind::all() {
        let code = kind.form_code();
        let grids = grids(code);
        let starts = starts(code);
        unnamed.extend(
            grids
                .iter()
                .filter(|grid| name_column(grid).is_none())
                .map(|grid| format!("{code} {}", grid.rows[0][0])),
        );
        for (start, (a, first)) in starts
            .iter()
            .flat_map(|start| grids.iter().enumerate().map(move |table| (start, table)))
        {
            if name_column(first).is_none() {
                continue;
            }
            let mut screen = Screen {
                draft: start["draft"].clone(),
                values: start["values"].clone(),
            };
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
    let expected: BTreeSet<String> = UNNAMED.iter().map(|table| (*table).to_string()).collect();
    assert_eq!(unnamed, expected);
    let expected: BTreeSet<String> = DRIVEN.iter().map(|pair| (*pair).to_string()).collect();
    assert_eq!(driven, expected);
}

/// Every table of added rows names its rows as the paper prints them, on
/// every form that has one, and no other table does.
#[test]
fn an_added_rows_table_counts_as_the_paper_prints_it() {
    setup();
    let mut named = Vec::new();
    for form in bir_sheet::added_rows::ADDED_ROWS
        .iter()
        .map(|rows| rows.form_code)
        .collect::<BTreeSet<_>>()
    {
        let schema = schema_entry(form).expect("schema");
        for item in schema["parts"]
            .as_array()
            .expect("parts")
            .iter()
            .flat_map(|part| part["items"].as_array().expect("items"))
        {
            let Some(numbers) = item["row_numbers"].as_array() else {
                continue;
            };
            assert_eq!(numbers.len(), item["keys"].as_array().expect("keys").len());
            let first = numbers[0].as_str().expect("number");
            assert_eq!(
                numbers[1],
                format!("{}.2", first.strip_suffix(".1").expect("row 1")),
                "{form}"
            );
            named.push(format!("{form} {first}"));
        }
    }
    let mut printed: Vec<String> = bir_sheet::added_rows::ADDED_ROWS
        .iter()
        .map(|rows| format!("{} {}", rows.form_code, rows.number(1)))
        .collect();
    named.sort();
    printed.sort();
    assert_eq!(named, printed);
}

/// 1700: a message about an added employer names its row as the page and the
/// paper do.
#[test]
fn a_1700_message_names_the_added_row() {
    setup();
    let mut draft = open("1700", 0)["draft"].clone();
    let row = |name: &str| json!({"name": name, "tin": "", "regular": 1000.0});
    draft["employers"] = json!([row("A"), row("B"), row("C"), row("D"), row("E")]);
    let checked = validated("1700", &draft);
    assert!(
        checked["errors"]
            .to_string()
            .contains("Please enter Employer's TIN on Part VI Item 4.2B"),
        "{}",
        checked["errors"]
    );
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

/// Values typed into boxes of one row (or one box outside the tables), each
/// with its box's type.
#[derive(Clone)]
struct Typed {
    boxes: String,
    cells: Vec<(String, String)>,
}

/// What the page asked before a row was added, and what was gone after it.
struct Asked {
    at: String,
    message: Option<String>,
    gone: Vec<String>,
}

fn loose_boxes(part: &Value) -> Vec<(String, String)> {
    part["items"]
        .as_array()
        .into_iter()
        .flatten()
        .flat_map(|item| item["f"].as_array().into_iter().flatten())
        .filter(|field| !(field["c"].as_bool() == Some(true) || field["c"].as_u64() == Some(1)))
        .filter_map(|field| {
            Some((
                field["k"].as_str()?.to_string(),
                field["t"].as_str()?.to_string(),
            ))
        })
        .collect()
}

/// What the sweep types into a box of `kind`, the `n`th it types: amounts
/// and names that come once in the return, in the forms a box may ask for.
fn entries(kind: &str, n: usize, options: &Value, key: &str) -> Vec<String> {
    match kind {
        "money" | "num" | "int" | "pct" => {
            vec![(10_007 + n * 1_013).to_string(), (n % 90 + 7).to_string()]
        }
        "sel" => {
            let offered: Vec<String> = options[key]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|option| option["value"].as_str())
                .filter(|value| !value.trim().is_empty())
                .map(str::to_string)
                .collect();
            let count = offered.len();
            offered
                .into_iter()
                .cycle()
                .skip(n)
                .take(count.min(40))
                .collect()
        }
        "radio" | "chk" => vec!["true".to_string()],
        _ => vec![
            format!("ENTRY {n}"),
            format!("{:02}/{:02}/{}", n % 12 + 1, n % 28 + 1, YEAR),
            format!("{:02}/{:02}/{}", n % 12 + 1, n % 28 + 1, YEAR - 1),
            format!("{:02}/{}", n % 12 + 1, YEAR - 1),
            format!("{:03}", n % 899 + 100),
            format!("{:05}", n % 899 + 100),
            format!("{:09}", 100_000_000 + n * 7),
            (n % 9 + 1).to_string(),
        ],
    }
}

/// Each table row and each box outside the tables, as the filer reads it:
/// its typed boxes that hold something, by type.
fn read_rows(all: &[Grid], parts: &[Value], values: &Value) -> Vec<Vec<(String, String)>> {
    let reading = |kind: &str, key: &str| {
        let value = shown(values, key);
        (!empty_cell(value, kind)).then(|| (kind.to_string(), same_reading(value, kind)))
    };
    let rows = all.iter().flat_map(|grid| {
        grid.rows.iter().map(|row| {
            grid.columns
                .iter()
                .zip(row)
                .filter(|((_, kind, computed), _)| !computed && kind != "hidden")
                .filter_map(|((_, kind, _), key)| reading(kind, key))
                .collect::<Vec<_>>()
        })
    });
    let loose = parts
        .iter()
        .flat_map(loose_boxes)
        .map(|(key, kind)| reading(&kind, &key).into_iter().collect::<Vec<_>>());
    rows.chain(loose).filter(|row| !row.is_empty()).collect()
}

/// Whether one row (or box) reads every value of `typed`.
fn still_reads(rows: &[Vec<(String, String)>], typed: &Typed) -> bool {
    rows.iter()
        .any(|row| typed.cells.iter().all(|cell| row.contains(cell)))
}

/// Types a value into a box, trying each form it may ask for, the one its
/// column (`label`) took last first: the answer and what was typed, or
/// `None` when the box takes none.
fn type_into(
    code: &str,
    screen: &Screen,
    options: &Value,
    (label, kind, key): (&str, &str, &str),
    n: usize,
    took: &mut BTreeMap<String, usize>,
) -> Option<(Value, String)> {
    let mut texts: Vec<(usize, String)> = entries(kind, n, options, key)
        .into_iter()
        .enumerate()
        .collect();
    let last = took.get(label).copied().unwrap_or(0);
    texts.sort_by_key(|(form, _)| *form != last);
    texts.into_iter().find_map(|(form, text)| {
        let answer = fill(code, &screen.draft, json!({ key: text.clone() }));
        refusals(&answer).is_none().then(|| {
            took.insert(label.to_string(), form);
            (answer, text)
        })
    })
}

/// Fills every table of `part` through its Add row, one box at a time as
/// the row's drawer does, and says after each box what the page asked and
/// which earlier entries the return no longer reads. Returns the tables a
/// row was typed in and the boxes outside them that took an entry.
fn fill_tables(
    code: &str,
    parts: &[Value],
    part: &Value,
    start: &Value,
    printed_first: bool,
    out: &mut Vec<Asked>,
) -> BTreeSet<String> {
    let all = grids(code);
    let mut here = Vec::new();
    items(part, &mut here);
    let firsts: Vec<&str> = here
        .iter()
        .filter_map(|item| item["keys"][0][0].as_str())
        .collect();
    let mut options = start["options"].clone();
    let mut screen = Screen {
        draft: start["draft"].clone(),
        values: start["values"].clone(),
    };
    let mut filled = BTreeSet::new();
    let mut typed: Vec<Typed> = Vec::new();
    let mut n = 0usize;
    let mut took = BTreeMap::new();
    if printed_first {
        for (key, kind) in loose_boxes(part) {
            if matches!(kind.as_str(), "radio" | "chk" | "sel")
                || !empty_cell(shown(&screen.values, &key), &kind)
            {
                continue;
            }
            n += 1;
            if let Some((answer, text)) =
                type_into(code, &screen, &options, (&key, &kind, &key), n, &mut took)
            {
                screen.draft = answer["draft"].clone();
                screen.values = answer["values"].clone();
                options = answer["options"].clone();
                filled.insert(format!("{code} {key}"));
                typed.push(Typed {
                    boxes: key,
                    cells: vec![(kind.clone(), same_reading(&text, &kind))],
                });
            }
        }
        let rows = read_rows(&all, parts, &screen.values);
        typed.retain(|entry| still_reads(&rows, entry));
    }
    let is_here = |grid: &Grid| firsts.contains(&grid.rows[0][0].as_str());
    for (at, grid) in all.iter().enumerate() {
        // A table another goes on from (its columns again, on this part or a
        // later one) is filled up first; any other takes enough rows for its
        // item to read OTHERS and its total to change.
        let goes_on = all[at + 1..]
            .iter()
            .any(|more| is_here(more) && more.columns == grid.columns);
        if !goes_on && !is_here(grid) {
            continue;
        }
        let name = &grid.rows[0][0];
        let most = if goes_on { MOST_ROWS } else { 4 };
        let mut done = BTreeSet::new();
        for _ in 0..grid.rows.len().min(most) {
            let Some(r) = next_row(grid, &screen.values, &done) else {
                break;
            };
            done.insert(r);
            let mut keys = grid.rows[r].clone();
            let mut took_one = false;
            let mut current = Typed {
                boxes: format!("{name} row {}", r + 1),
                cells: Vec::new(),
            };
            for column in 0..grid.columns.len() {
                let (label, kind, computed) = &grid.columns[column];
                let key = keys[column].clone();
                if *computed
                    || kind == "hidden"
                    || !empty_cell(shown(&screen.values, &key), kind)
                    || (kind == "radio" && current.cells.iter().any(|(k, _)| k == "radio"))
                {
                    continue;
                }
                n += 1;
                let Some((answer, text)) =
                    type_into(code, &screen, &options, (label, kind, &key), n, &mut took)
                else {
                    continue;
                };
                let rows = read_rows(&all, parts, &answer["values"]);
                let gone: Vec<String> = typed
                    .iter()
                    .filter(|entry| !still_reads(&rows, entry))
                    .map(|entry| entry.boxes.clone())
                    .collect();
                let message = answer["removes"]["message"].as_str().map(str::to_string);
                if message.is_some() || !gone.is_empty() {
                    out.push(Asked {
                        at: format!("{code} {name} [{label}]"),
                        message,
                        gone,
                    });
                }
                typed.retain(|entry| still_reads(&rows, entry));
                let mut with = current.clone();
                with.cells.push((kind.clone(), same_reading(&text, kind)));
                if still_reads(&rows, &with) {
                    current = with;
                } else {
                    // The return's answers keep this box shut; or the row
                    // no longer reads what was typed in it before.
                    if !still_reads(&rows, &current) {
                        out.push(Asked {
                            at: format!("{code} {name} [{label}]"),
                            message: answer["removes"]["message"].as_str().map(str::to_string),
                            gone: vec!["its own row".to_string()],
                        });
                        current.cells.clear();
                    }
                }
                // The drawer follows a row that sorts elsewhere, into the
                // printed table too.
                if let Some(to) = answer["moved_rows"][&key].as_str()
                    && let Some(row) = all
                        .iter()
                        .filter(|other| other.columns == grid.columns)
                        .flat_map(|other| &other.rows)
                        .find(|row| row.iter().any(|k| k == to))
                {
                    keys = row.clone();
                }
                took_one |= answer["draft"] != screen.draft;
                screen.draft = answer["draft"].clone();
                screen.values = answer["values"].clone();
                options = answer["options"].clone();
            }
            if !took_one {
                break;
            }
            filled.insert(format!("{code} {name}"));
            if !current.cells.is_empty() {
                typed.push(current);
            }
        }
    }
    filled
}

/// The returns a form's tables are filled in: as it opens, with each set of
/// answers that opens more of it, and the Form library's sample.
fn starts(code: &str) -> Vec<Value> {
    let opened = open_any(code);
    let mut edits = Map::new();
    if let Some((_, answers)) = OPENS_ROWS.iter().find(|(form, _)| *form == code) {
        edits.extend(answers.iter().map(|(k, v)| ((*k).to_string(), json!(v))));
    }
    let mut found = vec![fill(code, &opened["draft"], Value::Object(edits.clone()))];
    let mut openings = super::minus_entry::openings(code);
    // Schedule 8 opens with an amount in item 13A.
    if code == "2550M" {
        openings.push(vec![("/sales_to_government", json!(50_000.0))]);
    }
    for answers in openings {
        let mut draft = opened["draft"].clone();
        for (path, value) in answers {
            if let Some(field) = draft.pointer_mut(path) {
                *field = value;
            }
        }
        found.push(fill(code, &draft, Value::Object(edits.clone())));
    }
    // Schedule 2 of 1602Q opens with Yes to item 13; each kind of
    // transaction opens its own schedule of 2552.
    let answers: &[&str] = match code {
        "1602Q" => &["frm1602Q:OptSpecialTax1"],
        "2552" => &[
            "frm2552:rdoPg1I11TransactionPrimary",
            "frm2552:rdoPg1I11TransactionSecondary",
        ],
        _ => &[],
    };
    for key in answers {
        found.push(fill(code, &opened["draft"], json!({ *key: "true" })));
    }
    // The Form library's sample answers what these leave open.
    let mut draft = sample(code)["draft"].clone();
    take_sample_mark(&mut draft);
    found.push(fill(code, &draft, json!({})));
    found
}

/// Entries an added row takes the place of, as "<form> <table's first box>
/// [<the column typed into>] <asks or silent>: <the boxes>". Each is typed on
/// the printed line of an item whose added rows then fill that line (OTHERS
/// with their total). A new one fails the sweep, and so does a listed one
/// that no longer goes.
const REPLACED: &[&str] = &[
    // The ATC names its own row's transaction.
    "2553 frm2553:txt14A [ATC] silent: its own row",
];

/// Tables no box of which takes an entry in any return the sweep starts
/// from: their rows are shut behind an answer it does not give. One that
/// opens fails the sweep until it leaves the list.
const SHUT: &[&str] = &[];

/// How many tests share the forms, so they run beside each other.
const SHARES: usize = 4;

/// Adding a row asks the filer to continue only when an entry of theirs
/// leaves the return, value by value: over every table of every form, with
/// and without the item's printed line filled in first.
#[test]
fn add_row_asks_only_when_a_typed_entry_goes_1() {
    asks_only_when_a_typed_entry_goes(0);
}

#[test]
fn add_row_asks_only_when_a_typed_entry_goes_2() {
    asks_only_when_a_typed_entry_goes(1);
}

#[test]
fn add_row_asks_only_when_a_typed_entry_goes_3() {
    asks_only_when_a_typed_entry_goes(2);
}

#[test]
fn add_row_asks_only_when_a_typed_entry_goes_4() {
    asks_only_when_a_typed_entry_goes(3);
}

fn asks_only_when_a_typed_entry_goes(share: usize) {
    setup();
    let mut codes: BTreeSet<&str> = BTreeSet::new();
    let mut replaced: BTreeSet<String> = BTreeSet::new();
    let mut needless: BTreeSet<String> = BTreeSet::new();
    let mut shut: BTreeSet<String> = BTreeSet::new();
    for kind in AgentFormKind::all().into_iter().skip(share).step_by(SHARES) {
        let code = kind.form_code();
        codes.insert(code);
        let Some(form) = schema_entry(code) else {
            continue;
        };
        let parts: Vec<Value> = form["parts"].as_array().cloned().unwrap_or_default();
        let mut out = Vec::new();
        let mut filled: BTreeSet<String> = BTreeSet::new();
        let starts = starts(code);
        for (s, start) in starts.iter().enumerate() {
            for part in &parts {
                let mut here = Vec::new();
                items(part, &mut here);
                if here.is_empty() {
                    continue;
                }
                filled.extend(fill_tables(code, &parts, part, start, false, &mut out));
                if s == 1 || starts.len() <= 4 {
                    filled.extend(fill_tables(code, &parts, part, start, true, &mut out));
                }
            }
        }
        shut.extend(
            grids(code)
                .iter()
                .map(|grid| format!("{code} {}", grid.rows[0][0]))
                .filter(|table| !filled.contains(table)),
        );
        // The items' own lines the sweep never typed in, by their boxes.
        shut.extend(
            crate::screen_form_module::added_rows::printed_lines(kind, 0)
                .into_iter()
                .flat_map(|(item, boxes, _)| {
                    boxes
                        .into_iter()
                        .map(move |(line, _)| (format!("{code} {line}"), item))
                })
                .filter(|(line, _)| !filled.contains(line))
                .map(|(line, item)| format!("{line} (item {item})")),
        );
        for asked in out {
            if asked.gone.is_empty() {
                needless.insert(format!("{}: {:?}", asked.at, asked.message));
            } else {
                let how = if asked.message.is_some() {
                    "asks"
                } else {
                    "silent"
                };
                replaced.insert(format!("{} {how}: {}", asked.at, asked.gone.join(", ")));
            }
        }
    }
    let listed = |lines: &[&str]| -> BTreeSet<String> {
        lines
            .iter()
            .filter(|line| {
                line.split(' ')
                    .next()
                    .is_some_and(|code| codes.contains(code))
            })
            .map(|line| (*line).to_string())
            .collect()
    };
    assert_eq!(
        (needless, replaced, shut),
        (BTreeSet::new(), listed(REPLACED), listed(SHUT))
    );
}

/// 1700: a fifth employer moves employer 4, with a TIN and amounts, from
/// Item 4 to row 4_1. Every value of it is there, so nothing is asked.
#[test]
fn a_fifth_1700_employer_asks_nothing_and_keeps_the_fourth() {
    setup();
    let start = starts("1700").remove(1);
    let row = |n: &str, employer: usize| -> Map<String, Value> {
        let key = |stem: &str| format!("frm1700:txtPg2I{n}PartVIEmployer{stem}");
        [
            (key("Name1"), format!("Employer {employer}")),
            (key("TIN1"), format!("10{employer}")),
            (key("TIN2"), format!("20{employer}")),
            (key("TIN3"), format!("30{employer}")),
            (key("BranchCode"), "00000".to_string()),
            (
                format!("frm1700:txtPg2ISched1c_{n}REG"),
                format!("{employer}000"),
            ),
            (
                format!("frm1700:txtPg2ISched1e_{n}TW"),
                format!("{employer}00"),
            ),
        ]
        .into_iter()
        .map(|(key, value)| (key, json!(value)))
        .collect()
    };
    let mut edits = Map::new();
    for n in 1..=4 {
        edits.extend(row(&n.to_string(), n));
    }
    let four = fill("1700", &start["draft"], Value::Object(edits));
    assert_eq!(four["rejected"], json!({}));
    let mut draft = four["draft"].clone();
    for (key, value) in row("4_2", 5) {
        let answer = fill("1700", &draft, json!({ key.clone(): value }));
        assert_eq!(answer["rejected"], json!({}), "{key}");
        assert_eq!(answer["removes"], Value::Null, "{key}");
        draft = answer["draft"].clone();
    }
    let was = &four["draft"]["employers"];
    let now = &draft["employers"];
    for n in 0..4 {
        assert_eq!(now[n], was[n], "employer {}", n + 1);
    }
    assert_eq!(now.as_array().unwrap().len(), 5);
}

/// 2552: a sixth and seventh transaction join the five printed ones in each
/// schedule, box by box as the row's drawer types them. Row 5 reads OTHERS,
/// its entry stays as the added rows' first, and nothing is asked.
#[test]
fn a_sixth_and_seventh_2552_transaction_are_added_after_the_fifth() {
    setup();
    for (schedule, kind) in [(1, "LSE"), (2, "Primary"), (3, "Secondary")] {
        let answer = format!("frm2552:rdoPg1I11Transaction{kind}");
        let mut now = fill(
            "2552",
            &open_any("2552")["draft"],
            json!({ answer: "true" }),
        );
        let key = |n: usize, field: &str, column: u8| {
            let boxes = format!("frm2552:txtPg2Pt5Sch{schedule}");
            if n <= 5 {
                format!("{boxes}{field}{n}")
            } else {
                format!("{boxes}_{}Col{column}", n - 4)
            }
        };
        for n in 1..=7 {
            for (field, column, value) in [
                ("Date", 1, format!("03/{n:02}/2026")),
                ("Seller", 2, format!("Seller {n}")),
                ("TaxBase", 6, format!("{n}000")),
            ] {
                let key = key(n, field, column);
                now = fill("2552", &now["draft"], json!({ key.clone(): value }));
                assert_eq!(now["rejected"], json!({}), "{key}");
                assert_eq!(now["removes"], Value::Null, "{key}");
            }
        }
        let sellers: Vec<&str> = now["draft"]["schedule"]
            .as_array()
            .unwrap()
            .iter()
            .map(|row| row["seller"].as_str().unwrap())
            .collect();
        let expected: Vec<String> = (1..=7).map(|n| format!("Seller {n}")).collect();
        assert_eq!(sellers, expected, "Schedule {schedule}");
        assert_eq!(now["values"][key(5, "Seller", 2)], "OTHERS");
        let first = format!("frm2552:txtPg2Pt5Sch{schedule}_1Col2");
        assert_eq!(now["values"][first], "SELLER 5");
    }
}

/// What a test types in a box of an item that takes added rows: words in a
/// description or legal basis, else an amount.
fn entry(kind: AgentFormKind, key: &str, words: &str, amount: &str) -> Value {
    let is_text = matches!(
        kind.definition()
            .bindings
            .get(key)
            .map(|bound| &bound.binding),
        Some(Binding::Text { .. })
    );
    json!(if is_text { words } else { amount })
}

/// The draft without what no two fills share: its times and its rows' IDs.
/// An amount whose text is blank is blank, whether it counts as none or zero.
fn plain(draft: &Value) -> Value {
    let mut draft = draft.clone();
    fn strip(value: &mut Value) {
        match value {
            Value::Object(fields) => {
                for name in ["created_at", "updated_at", "instance_id"] {
                    fields.remove(name);
                }
                if fields.get("raw") == Some(&json!(""))
                    && fields
                        .get("amount")
                        .is_some_and(|amount| amount.as_f64().is_none_or(|n| n == 0.0))
                {
                    fields.insert("amount".to_string(), Value::Null);
                }
                fields.values_mut().for_each(strip);
            }
            Value::Array(items) => items.iter_mut().for_each(strip),
            _ => {}
        }
    }
    strip(&mut draft);
    draft
}

/// The items whose added rows and printed line are one list, on every form:
/// an entry typed on the line shows as row 1; the next row joins it without
/// a question, and the return is the one whose rows were typed as rows;
/// deleting that row leaves the line as it was typed, and deleting row 1
/// leaves it empty.
#[test]
fn an_entry_typed_on_the_printed_line_is_row_1_of_its_added_rows() {
    row_1_is_the_line("First");
}

/// A filer's own OTHERS or VARIOUS is an entry like any other: the number of
/// rows says when the line reads their total, never its words.
#[test]
fn others_typed_on_the_printed_line_is_row_1_of_its_added_rows() {
    row_1_is_the_line("OTHERS");
}

#[test]
fn various_typed_on_the_printed_line_is_row_1_of_its_added_rows() {
    row_1_is_the_line("VARIOUS");
}

fn row_1_is_the_line(word: &str) {
    setup();
    let mut proven = BTreeSet::new();
    // Items with a start that takes every box of the line.
    let mut whole = BTreeSet::new();
    for kind in AgentFormKind::all() {
        let code = kind.form_code();
        let lines = crate::screen_form_module::added_rows::printed_lines(kind, 0);
        let second = crate::screen_form_module::added_rows::printed_lines(kind, 1);
        for (at, (item, boxes, one_is_the_line)) in lines.iter().enumerate() {
            let line = |to_row: bool| -> Value {
                let typed = boxes.iter().map(|(printed, row)| {
                    let key = if to_row { row } else { printed };
                    (key.clone(), entry(kind, printed, word, "900"))
                });
                Value::Object(typed.collect())
            };
            let row_2: Map<String, Value> = second[at]
                .1
                .iter()
                .map(|(printed, row)| (row.clone(), entry(kind, printed, "Second", "100")))
                .collect();
            for start in starts(code) {
                let on_line = fill(code, &start["draft"], line(false));
                let shown = |answer: &Value, key: &str| answer["values"][key].clone();
                let taken: Vec<&(String, String)> = boxes
                    .iter()
                    .filter(|(printed, _)| on_line["rejected"][printed].is_null())
                    .collect();
                // Shut in this start: an answer keeps the item closed.
                if taken.len() < boxes.len().min(2) {
                    continue;
                }
                let place = format!("{code} item {item}");
                if taken.len() == boxes.len() {
                    whole.insert(place.clone());
                }
                let reads = |answer: &Value, key: &str| {
                    same_reading(shown(answer, key).as_str().unwrap_or_default(), "money")
                };
                for (printed, row) in &taken {
                    assert_eq!(
                        reads(&on_line, row),
                        reads(&on_line, printed),
                        "{place}: {row}"
                    );
                }
                let mut draft = on_line["draft"].clone();
                for (key, value) in &row_2 {
                    let answer = fill(code, &draft, json!({ key.clone(): value.clone() }));
                    if boxes
                        .iter()
                        .all(|(printed, _)| on_line["rejected"][printed].is_null())
                    {
                        assert_eq!(answer["rejected"], json!({}), "{place}: {key}");
                    }
                    assert_eq!(answer["removes"], Value::Null, "{place}: {key}");
                    draft = answer["draft"].clone();
                }
                // The same rows typed as rows, box by box as the drawer does.
                let mut as_rows = start.clone();
                for (key, value) in line(true).as_object().unwrap() {
                    as_rows = fill(code, &as_rows["draft"], json!({ key.clone(): value }));
                    assert_eq!(as_rows["removes"], Value::Null, "{place}: {key}");
                }
                let as_rows = fill(code, &as_rows["draft"], Value::Object(row_2.clone()));
                assert_eq!(plain(&draft), plain(&as_rows["draft"]), "{place}: two rows");

                let remove = |draft: &Value, keys: Vec<String>| {
                    call(
                        "screen_form_remove_row",
                        vec![code.into(), json(draft.clone()), json(json!(keys))],
                    )
                    .unwrap_or_else(|error| panic!("{place}: {error}"))
                };
                let one = remove(&draft, row_2.keys().cloned().collect());
                if *one_is_the_line {
                    assert_eq!(
                        plain(&one["draft"]),
                        plain(&on_line["draft"]),
                        "{place}: one row"
                    );
                }
                for (printed, row) in &taken {
                    assert_eq!(
                        shown(&one, printed),
                        shown(&on_line, printed),
                        "{place}: {printed}"
                    );
                    assert_eq!(reads(&one, row), reads(&on_line, printed), "{place}: {row}");
                }
                let none = remove(
                    &one["draft"],
                    boxes.iter().map(|(_, row)| row.clone()).collect(),
                );
                for (printed, _) in &taken {
                    let left = none["values"][printed].as_str().unwrap_or_default();
                    assert!(
                        crate::screen_form_module::added_rows::empty_cell(left, "money"),
                        "{place}: {printed} reads {left}"
                    );
                }
                proven.insert(place);
            }
        }
    }
    let every: BTreeSet<String> = AgentFormKind::all()
        .into_iter()
        .flat_map(|kind| {
            crate::screen_form_module::added_rows::printed_lines(kind, 0)
                .into_iter()
                .map(move |(item, ..)| format!("{} item {item}", kind.form_code()))
        })
        .collect();
    assert_eq!(every.len(), 13);
    assert_eq!(proven, every);
    assert_eq!(whole, every);
}

/// 1701A: an entry under item 42 is asked about when the ATC closes Part
/// IV.A, whether it is on the item's line or a row stored on its own.
#[test]
fn a_1701a_single_added_row_is_asked_about_when_the_atc_closes_its_part() {
    setup();
    // One filer on the graduated rates: no spouse keeps the part open.
    let mut draft = open_any("1701A")["draft"].clone();
    draft["filer_type"] = json!("single_proprietor");
    draft["atc"] = json!("i_i012");
    let start = fill(
        "1701A",
        &draft,
        json!({
            "frm1701A:txtmodalPartIVADesc_1C1": "Rent",
            "frm1701A:txtmodalPartIVA_1C2": "500",
        }),
    );
    assert_eq!(start["rejected"], json!({}));
    assert_eq!(
        start["draft"]["taxpayer"]["other_income_42"].as_f64(),
        Some(500.0)
    );
    let asks = |draft: &Value| {
        schema_keys("1701A")
            .iter()
            .filter(|key| key.to_lowercase().contains("atc"))
            .map(|key| fill("1701A", draft, json!({ key.clone(): "true" })))
            .filter(|answer| {
                answer["draft"]["other_income_more"] == json!([])
                    && answer["draft"]["other_income_42_description"] == json!("")
            })
            .map(|answer| answer["removes"]["message"].clone())
            .collect::<Vec<_>>()
    };
    let on_the_line = asks(&start["draft"]);
    assert!(!on_the_line.is_empty(), "an ATC closes Part IV.A");
    assert!(on_the_line.iter().all(Value::is_string), "{on_the_line:?}");
    // As returns saved before hold it: one row, the line empty.
    let mut stored = start["draft"].clone();
    stored["other_income_more"] =
        json!([{"description": "Rent", "taxpayer": 500.0, "spouse": 0.0}]);
    stored["other_income_42_description"] = json!("");
    stored["taxpayer"]["other_income_42"] = json!(0.0);
    let on_its_own = asks(&stored);
    assert!(!on_its_own.is_empty());
    assert!(on_its_own.iter().all(Value::is_string), "{on_its_own:?}");
}

/// Two employers that read the same are two entries: when one goes, the
/// other does not stand in for it.
#[test]
fn a_row_that_reads_the_same_never_stands_in_for_one_that_went() {
    setup();
    let opened = open("1700", 0);
    let kind = kind_of("1700").unwrap();
    let name = |n: usize| format!("frm1700:txtPg2I{n}PartVIEmployerName1");
    let with = |names: &[&str]| {
        let edits: Map<String, Value> = names
            .iter()
            .enumerate()
            .map(|(n, employer)| (name(n + 1), json!(employer)))
            .collect();
        fill("1700", &opened["draft"], Value::Object(edits))["draft"].clone()
    };
    let moved = moved(
        kind,
        &with(&["Same", "Same", "Other"]),
        &with(&["Other", "Same"]),
        &Map::new(),
    );
    assert!(moved.contains(&name(3)));
    assert!(!moved.contains(&name(1)) && !moved.contains(&name(2)));
}

/// A caption names an added row as the paper prints it (4.1), never by its
/// key (4_1).
#[test]
fn no_caption_names_a_row_by_its_key() {
    let digits = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    let by_key = |label: &str| {
        label
            .split(|c: char| !c.is_ascii_alphanumeric() && c != '_')
            .filter_map(|word| word.split_once('_'))
            .any(|(item, row)| digits(item) && digits(row))
    };
    let mut named = Vec::new();
    for form in schema() {
        for item in form["parts"]
            .as_array()
            .unwrap()
            .iter()
            .flat_map(|part| part["items"].as_array().unwrap())
        {
            let boxes = ["f", "cols"]
                .into_iter()
                .flat_map(|list| item[list].as_array().into_iter().flatten());
            for said in std::iter::once(item).chain(boxes) {
                let label = said["l"].as_str().unwrap_or_default();
                if by_key(label) {
                    named.push(format!("{} {label}", form["c"]));
                }
            }
        }
    }
    assert_eq!(named, Vec::<String>::new());
}

/// A row the same fill typed never stands in for one that went, even when
/// it reads the same.
#[test]
fn a_row_the_same_fill_typed_never_stands_in_for_one_that_went() {
    setup();
    let kind = kind_of("1700").unwrap();
    let name = |n: usize| format!("frm1700:txtPg2I{n}PartVIEmployerName1");
    let opened = open("1700", 0);
    let with = |names: &[&str]| {
        let edits: Map<String, Value> = names
            .iter()
            .enumerate()
            .map(|(n, text)| (name(n + 1), json!(text)))
            .collect();
        fill("1700", &opened["draft"], Value::Object(edits))["draft"].clone()
    };
    let (was, now) = (with(&["Gone", "Kept"]), with(&["Kept", "Gone"]));
    // Row 2 of the return after was typed by this fill; row 1 moved there.
    let typed = Map::from_iter([(name(2), json!("Gone"))]);
    let there = moved(kind, &was, &now, &typed);
    assert!(there.contains(&name(2)), "Kept is in row 1");
    assert!(!there.contains(&name(1)), "Gone was typed anew");
}

/// 1702RT: with eight added rows, an amount typed in one of them changes the
/// item's own total, which the form fills, so nothing is asked.
#[test]
fn an_added_row_s_new_amount_asks_nothing_about_its_item_s_total() {
    setup();
    let opened = open("1702RT", 0);
    for (item, amount) in [
        ("txtPg2Pt4I54", 2),
        ("txtPg3Sc1I17i", 2),
        ("txtPg3Sc2I4", 3),
        ("txtPg4Sc5I3", 2),
        ("txtPg4Sc5I6", 2),
        ("txtPg4Sc5I8", 2),
    ] {
        let row = |n: usize, column: usize| format!("frm1702RT:{item}.{n}C{column}");
        let mut edits = Map::new();
        for n in 1..=8 {
            for column in 1..amount {
                edits.insert(row(n, column), json!(format!("Added {n}")));
            }
            if n < 7 {
                edits.insert(row(n, amount), json!((n * 100).to_string()));
            }
        }
        let filled = fill("1702RT", &opened["draft"], Value::Object(edits));
        assert_eq!(filled["rejected"], json!({}), "{item}");
        let total = format!("frm1702RT:{item}C{amount}");
        let answer = fill(
            "1702RT",
            &filled["draft"],
            json!({ row(7, amount): "3875" }),
        );
        assert_eq!(answer["rejected"], json!({}), "{item}");
        assert_eq!(answer["removes"], Value::Null, "{item}");
        assert_ne!(answer["values"][&total], filled["values"][&total], "{item}");
    }
}

/// An item whose single added row is its line, with an entry on the line.
struct Lined {
    kind: AgentFormKind,
    place: String,
    /// The line's boxes, each with row 1's that shows the same.
    boxes: Vec<(String, String)>,
    /// Row 2 as the test types it.
    row_2: Map<String, Value>,
    /// The return the item is empty in.
    start: Value,
    on_line: Value,
    /// Both rows of the return that holds them, and the draft array.
    rows: Vec<Value>,
    path: String,
}

impl Lined {
    fn code(&self) -> &'static str {
        self.kind.form_code()
    }

    /// What the line's boxes read.
    fn line(&self, answer: &Value) -> Vec<Value> {
        self.boxes
            .iter()
            .map(|(printed, _)| answer["values"][printed].clone())
            .collect()
    }

    /// `draft` as a return saved before holds it: `row` stored on its own.
    fn with_stored(&self, draft: &Value, row: &Value) -> Value {
        let mut draft = draft.clone();
        *draft.pointer_mut(&self.path).unwrap() = json!([row]);
        draft
    }

    /// The boxes that take an amount.
    fn amounts(&self) -> Vec<&(String, String)> {
        self.boxes
            .iter()
            .filter(|(printed, _)| entry(self.kind, printed, "words", "1") == json!("1"))
            .collect()
    }
}

fn lined_items() -> Vec<Lined> {
    let mut found = Vec::new();
    for kind in AgentFormKind::all() {
        let code = kind.form_code();
        let lines = crate::screen_form_module::added_rows::printed_lines(kind, 0);
        let second = crate::screen_form_module::added_rows::printed_lines(kind, 1);
        for ((item, boxes, one_is_the_line), (_, more, _)) in lines.into_iter().zip(second) {
            if !one_is_the_line {
                continue;
            }
            let typed: Map<String, Value> = boxes
                .iter()
                .map(|(printed, _)| (printed.clone(), entry(kind, printed, "First", "900")))
                .collect();
            let row_2: Map<String, Value> = more
                .iter()
                .map(|(printed, row)| (row.clone(), entry(kind, printed, "Second", "100")))
                .collect();
            let place = format!("{code} item {item}");
            let (start, on_line) = starts(code)
                .into_iter()
                .find_map(|start| {
                    let on_line = fill(code, &start["draft"], Value::Object(typed.clone()));
                    (on_line["rejected"] == json!({})).then_some((start, on_line))
                })
                .unwrap_or_else(|| panic!("{place}: a start takes the whole line"));
            let two = fill(code, &on_line["draft"], Value::Object(row_2.clone()));
            let path = array_of(&two["draft"], "Second").unwrap();
            let rows = two["draft"].pointer(&path).unwrap().as_array().unwrap();
            assert_eq!(rows.len(), 2, "{place}");
            found.push(Lined {
                kind,
                place,
                boxes,
                row_2,
                start,
                on_line,
                rows: rows.clone(),
                path,
            });
        }
    }
    assert_eq!(found.len(), 9);
    found
}

/// A return saved before can hold an entry on the line and one row beside
/// it. Deleting that row leaves the line as the filer typed it.
#[test]
fn deleting_a_row_stored_beside_a_typed_line_keeps_the_line() {
    setup();
    for item in lined_items() {
        let place = &item.place;
        let draft = item.with_stored(&item.on_line["draft"], &item.rows[1]);
        let row_1: Vec<&String> = item.boxes.iter().map(|(_, row)| row).collect();
        let left = call(
            "screen_form_remove_row",
            vec![item.code().into(), json(draft), json(json!(row_1))],
        )
        .unwrap_or_else(|error| panic!("{place}: {error}"));
        assert_eq!(item.line(&left), item.line(&item.on_line), "{place}");
        assert_eq!(
            left["draft"].pointer(&item.path),
            Some(&json!([])),
            "{place}"
        );
    }
}

/// Row 1 is the line: a new amount in either is a correction, and taking
/// row 2 away box by box puts row 1 back on the line. Nothing is asked.
#[test]
fn correcting_row_1_and_emptying_row_2_ask_nothing() {
    setup();
    for item in lined_items() {
        let (code, place) = (item.code(), &item.place);
        for (printed, row) in &item.boxes {
            let typed = entry(item.kind, printed, "Renamed", "950");
            let reads = |answer: &Value, key: &str| {
                let shown = answer["values"][key].as_str().unwrap_or_default();
                shown.to_uppercase()
            };
            for key in [printed, row] {
                let now = fill(code, &item.on_line["draft"], json!({ key.clone(): typed }));
                assert_eq!(now["rejected"], json!({}), "{place}: {key}");
                assert_eq!(now["removes"], Value::Null, "{place}: {key}");
                assert_eq!(reads(&now, printed), reads(&now, row), "{place}: {key}");
                assert_ne!(
                    reads(&now, printed),
                    reads(&item.on_line, printed),
                    "{place}: {key}"
                );
            }
        }
        let mut now = fill(
            code,
            &item.on_line["draft"],
            Value::Object(item.row_2.clone()),
        );
        for (_, row) in item.amounts() {
            let edited = fill(code, &now["draft"], json!({ row.clone(): "950" }));
            assert_eq!(edited["removes"], Value::Null, "{place}: {row} of two");
        }
        for (key, typed) in &item.row_2 {
            let empty = if typed == &json!("100") { "0" } else { "" };
            now = fill(code, &now["draft"], json!({ key.clone(): empty }));
            assert_eq!(now["rejected"], json!({}), "{place}: {key}");
            assert_eq!(now["removes"], Value::Null, "{place}: {key}");
        }
        assert_eq!(
            plain(&now["draft"]),
            plain(&item.on_line["draft"]),
            "{place}"
        );
    }
}

/// A return saved before can hold a single row with the line empty. The
/// first edit anywhere puts it on the line, where it counts; nothing went,
/// so nothing is asked.
#[test]
fn an_edit_elsewhere_puts_a_single_stored_row_on_the_line_unasked() {
    setup();
    for item in lined_items() {
        let (code, place) = (item.code(), &item.place);
        let draft = item.with_stored(&item.start["draft"], &item.rows[0]);
        let form = schema_entry(code).unwrap();
        let elsewhere = form["parts"]
            .as_array()
            .unwrap()
            .iter()
            .flat_map(loose_boxes)
            .filter(|(key, kind)| {
                kind == "money" && !item.boxes.iter().any(|(printed, _)| printed == key)
            })
            .find_map(|(key, _)| {
                let answer = fill(code, &draft, json!({ key.clone(): "120" }));
                (answer["rejected"] == json!({})).then_some((key, answer))
            });
        let (key, answer) = elsewhere.unwrap_or_else(|| panic!("{place}: another box"));
        assert_eq!(answer["removes"], Value::Null, "{place}: {key}");
        assert_eq!(item.line(&answer), item.line(&item.on_line), "{place}");
        assert_eq!(
            answer["draft"].pointer(&item.path),
            Some(&json!([])),
            "{place}"
        );
    }
}

/// 1702RT: an amount typed in row 2 before its description counts at once
/// with the line's, and Check asks for the description.
#[test]
fn a_1702rt_amount_counts_before_its_description() {
    setup();
    let items: Vec<Lined> = lined_items()
        .into_iter()
        .filter(|item| item.code() == "1702RT")
        .collect();
    assert_eq!(items.len(), 6);
    for item in items {
        let place = &item.place;
        let [(printed, _)] = item.amounts()[..] else {
            panic!("{place}: one amount");
        };
        let is_amount = |value: &Value| value == &json!("100");
        let (amount, words): (Vec<_>, Vec<_>) = item
            .row_2
            .iter()
            .map(|(key, value)| (key.clone(), value.clone()))
            .partition(|(_, value)| is_amount(value));
        let first = fill(
            "1702RT",
            &item.on_line["draft"],
            Value::Object(amount.into_iter().collect()),
        );
        assert_eq!(first["removes"], Value::Null, "{place}");
        let total = |answer: &Value| {
            answer["values"][printed]
                .as_str()
                .and_then(bir_core::forms::agent::parse_amount)
        };
        assert_eq!(total(&first), Some(1000.0), "{place}");
        let mut draft = first["draft"].clone();
        let errors = bir_core::forms::agent::validate(item.kind, &mut draft).unwrap();
        assert!(
            errors
                .iter()
                .any(|(_, message)| message.contains("Description should not be blank.")),
            "{place}: {errors:?}"
        );
        let both = fill(
            "1702RT",
            &first["draft"],
            Value::Object(words.into_iter().collect()),
        );
        assert_eq!(total(&both), Some(1000.0), "{place}");
        assert_eq!(
            both["draft"].pointer(&item.path),
            Some(&json!(item.rows)),
            "{place}"
        );
    }
}

/// Every item with a printed line, the line's boxes (each with row 1's), row
/// 2's, and the return the line was typed in with what it was before.
type TypedLine = (
    &'static str,
    String,
    Vec<(String, String)>,
    Vec<String>,
    Value,
    Value,
);

fn typed_lines() -> Vec<TypedLine> {
    let mut found = Vec::new();
    for kind in AgentFormKind::all() {
        let code = kind.form_code();
        let lines = crate::screen_form_module::added_rows::printed_lines(kind, 0);
        let second = crate::screen_form_module::added_rows::printed_lines(kind, 1);
        for ((item, boxes, _), (_, more, _)) in lines.into_iter().zip(second) {
            let typed: Map<String, Value> = boxes
                .iter()
                .map(|(printed, _)| (printed.clone(), entry(kind, printed, "First", "900")))
                .collect();
            let place = format!("{code} item {item}");
            let (start, on_line) = starts(code)
                .into_iter()
                .find_map(|start| {
                    let on_line = fill(code, &start["draft"], Value::Object(typed.clone()));
                    (on_line["rejected"] == json!({})).then_some((start, on_line))
                })
                .unwrap_or_else(|| panic!("{place}: a start takes the whole line"));
            let row_2 = more.into_iter().map(|(_, row)| row).collect();
            found.push((code, place, boxes, row_2, start, on_line));
        }
    }
    assert_eq!(found.len(), 13);
    found
}

/// One call that writes two different entries on the line and in row 1 keeps
/// row 1 as sent and refuses the whole line: no cell of one joins the other,
/// also where row 1 leaves that cell out.
#[test]
fn two_entries_in_one_call_never_mix() {
    setup();
    for (code, place, boxes, _, start, _) in typed_lines() {
        let kind = kind_of(code).unwrap();
        for (printed, row) in &boxes {
            let other = entry(kind, printed, "Other", "100");
            let row_1 = json!({ row.clone(): other });
            let alone = fill(code, &start["draft"], row_1.clone());
            assert_eq!(alone["rejected"], json!({}), "{place}: {row}");
            let mut both = row_1.as_object().unwrap().clone();
            for (printed, _) in &boxes {
                both.insert(printed.clone(), entry(kind, printed, "First", "900"));
            }
            let now = fill(code, &start["draft"], Value::Object(both));
            let mut refused: Vec<&String> = now["rejected"].as_object().unwrap().keys().collect();
            let mut line: Vec<&String> = boxes.iter().map(|(printed, _)| printed).collect();
            refused.sort();
            line.sort();
            assert_eq!(refused, line, "{place}: {row}");
            assert_eq!(
                plain(&now["draft"]),
                plain(&alone["draft"]),
                "{place}: {row}"
            );
        }
    }
}

/// A blank written to a row that is not there makes no row and leaves the
/// line whole, whatever else the call writes on it.
#[test]
fn a_blank_row_never_splits_the_line() {
    setup();
    for (code, place, boxes, row_2, _, on_line) in typed_lines() {
        let kind = kind_of(code).unwrap();
        let mut edits: Map<String, Value> = boxes
            .iter()
            .filter(|(printed, _)| entry(kind, printed, "words", "1") == json!("1"))
            .map(|(printed, _)| (printed.clone(), json!("950")))
            .collect();
        // Some lines take words only, as 1702MX's: the form has the amounts.
        if edits.is_empty() {
            let (printed, _) = boxes.last().unwrap();
            edits.insert(printed.clone(), json!("Changed"));
        }
        let alone = fill(code, &on_line["draft"], Value::Object(edits.clone()));
        assert_eq!(alone["rejected"], json!({}), "{place}");
        for key in &row_2 {
            edits.insert(key.clone(), json!(""));
        }
        let now = fill(code, &on_line["draft"], Value::Object(edits));
        assert_eq!(now["rejected"], json!({}), "{place}");
        assert_eq!(now["removes"], Value::Null, "{place}");
        assert_eq!(plain(&now["draft"]), plain(&alone["draft"]), "{place}");
    }
}

/// A return saved before with one row stored: beside an empty line the row
/// is the line's entry, written in both once; beside a typed line it is its
/// own, and a further row in the same call refuses the line's boxes, each
/// with the row to fill instead.
#[test]
fn an_older_return_s_stored_row_is_counted_once() {
    setup();
    for item in lined_items() {
        let (code, place) = (item.code(), &item.place);
        let older = item.with_stored(&item.start["draft"], &item.rows[0]);
        let mut twice = Map::new();
        for (printed, row) in &item.boxes {
            let value = entry(item.kind, printed, "First", "900");
            twice.insert(printed.clone(), value.clone());
            twice.insert(row.clone(), value);
        }
        let now = fill(code, &older, Value::Object(twice));
        assert_eq!(now["rejected"], json!({}), "{place}");
        assert_eq!(
            plain(&now["draft"]),
            plain(&item.on_line["draft"]),
            "{place}"
        );

        let beside = item.with_stored(&item.on_line["draft"], &item.rows[1]);
        let further: Map<String, Value> =
            crate::screen_form_module::added_rows::printed_lines(item.kind, 1)
                .into_iter()
                .flat_map(|(_, boxes, _)| boxes)
                .filter(|(_, row)| item.row_2.contains_key(row))
                .map(|(printed, row)| (row, entry(item.kind, &printed, "Third", "50")))
                .chain(item.boxes.iter().map(|(printed, _)| {
                    (printed.clone(), entry(item.kind, printed, "Changed", "1"))
                }))
                .collect();
        let now = fill(code, &beside, Value::Object(further));
        for (printed, row) in &item.boxes {
            let why = now["rejected"][printed].as_str().unwrap_or_default();
            assert!(why.contains(row.as_str()), "{place}: {printed}: {why}");
        }
        let rows = now["draft"]
            .pointer(&item.path)
            .unwrap()
            .as_array()
            .unwrap();
        assert_eq!(rows.len(), 3, "{place}");
        assert_eq!(rows[..2], item.rows[..], "{place}");
    }
}

/// The tables with an alert that names an added row, as "<form> <row 2>".
const ALERTS_NAME: &[&str] = &[
    "1700 4.2",
    "1702MX 4.2",
    "1702RT 3.2",
    "1702RT 4.2",
    "1702RT 54.2",
    "1702RT 6.2",
    "1702RT 8.2",
    "1702RT i.2",
    "1707 D.2",
    "1707A 4.2",
];

/// The tables a half-filled added row 2 gives no alert with a row number in:
/// this sweep says nothing about their wording. 1702EX's ("on item 17.2")
/// is read in `annual_corporate`, 2552's ("Item #5.2") comes from its form.
const ALERTS_SILENT: &[&str] = &[
    "1701A 42.2",
    "1701A 51.2",
    "1702EX 17.2",
    "1702EX 3.2",
    "1702EX 4.2",
    "1702EX 6.2",
    "1702EX 8.2",
    "2550Q 19.2",
    "2550Q 42.2",
    "2550Q 47.2",
    "2550Q 56.2",
    "2552 5.2",
];

/// A new alert about added row 2 names that row as the page and the paper
/// do (4.2, D.2, 54.2), never by its place among the added rows.
#[test]
fn an_alert_names_an_added_row_as_the_paper_prints_it() {
    setup();
    let said = |draft: &Value, code: &str| -> BTreeSet<String> {
        validated(code, draft)["errors"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|error| error["message"].as_str().map(str::to_string))
            .collect()
    };
    let names = |message: &str, name: &str| {
        message
            .match_indices(name)
            .any(|(at, _)| !message[at + name.len()..].starts_with(|c: char| c.is_ascii_digit()))
    };
    let (mut named, mut silent) = (BTreeSet::new(), BTreeSet::new());
    let mut wrong = Vec::new();
    for code in bir_sheet::added_rows::ADDED_ROWS
        .iter()
        .map(|rows| rows.form_code)
        .collect::<BTreeSet<_>>()
    {
        let kind = kind_of(code).unwrap();
        let grids = grids(code);
        let mut tables = Vec::new();
        items(schema_entry(code).unwrap(), &mut tables);
        for (at, table) in grids.iter().enumerate() {
            let Some(second) = tables
                .iter()
                .find(|item| item["keys"][0][0] == table.rows[0][0].as_str())
                .and_then(|item| item["row_numbers"][1].as_str())
            else {
                continue;
            };
            silent.insert(format!("{code} {second}"));
            for start in starts(code) {
                let mut screen = Screen {
                    draft: start["draft"].clone(),
                    values: start["values"].clone(),
                };
                // The printed rows first, where the added ones follow them.
                if at > 0 && name_column(&grids[at - 1]).is_some() {
                    for n in 1..=3 {
                        screen.add(code, &grids[at - 1], &format!("PRINTED {n}"), "100");
                    }
                }
                let row = |r: usize, whole: bool| -> Value {
                    let cells = table.columns.iter().zip(&table.rows[r]);
                    Value::Object(
                        cells
                            .filter(|((_, kind, computed), _)| {
                                !computed && (kind == "text" || whole && kind == "money")
                            })
                            .take(if whole { usize::MAX } else { 1 })
                            .map(|(_, key)| (key.clone(), entry(kind, key, "ADDED", "900")))
                            .collect(),
                    )
                };
                let one = fill(code, &screen.draft, row(0, true));
                let two = fill(code, &one["draft"], row(1, false));
                for message in said(&two["draft"], code).difference(&said(&one["draft"], code)) {
                    if names(message, second) {
                        named.insert(format!("{code} {second}"));
                    }
                    if names(&message.to_lowercase(), "row 2") || message.contains("Additional") {
                        wrong.push(format!("{code} {second}: {message}"));
                    }
                }
            }
        }
    }
    assert_eq!(wrong, Vec::<String>::new());
    let listed = |tables: &[&str]| -> BTreeSet<String> {
        tables.iter().map(|table| (*table).to_string()).collect()
    };
    silent.retain(|table| !named.contains(table));
    assert_eq!(named, listed(ALERTS_NAME));
    assert_eq!(silent, listed(ALERTS_SILENT));
}

/// 1707A: a fault in the fifth gain is in row 4.2, one in printed row 2 is
/// in row 2.
#[test]
fn a_1707a_message_tells_added_row_2_from_printed_row_2() {
    setup();
    let opened = open("1707A", 0);
    for (schedule, name) in [("gains", "Schedule 1"), ("losses", "Schedule 2")] {
        let whole = json!({
            "date": "01/15/2024", "corporation": "SAMPLE CORP",
            "selling_price": 300.0, "cost": 100.0,
        });
        let faulty = json!({
            "date": "", "corporation": "SAMPLE CORP", "selling_price": 300.0, "cost": 100.0,
        });
        for (at, row) in [(1, "row 2"), (3, "row 4.1"), (4, "row 4.2")] {
            let mut rows = vec![whole.clone(); 5];
            rows[at] = faulty.clone();
            let mut draft = opened["draft"].clone();
            for (field, value) in draft[schedule][0].as_object().cloned().unwrap_or_default() {
                for row in &mut rows {
                    if row[&field].is_null() {
                        row[&field] = value.clone();
                    }
                }
            }
            draft[schedule] = json!(rows);
            let checked = validated("1707A", &draft);
            let said =
                format!("There is an empty item on  {name}. Please fill in all items in {row}");
            let found: Vec<&str> = checked["errors"]
                .as_array()
                .unwrap()
                .iter()
                .filter_map(|error| error["message"].as_str())
                .filter(|message| message.contains("Please fill in all items"))
                .collect();
            assert_eq!(found, [said.as_str()], "{schedule} {at}");
        }
    }
}

/// 1702MX Schedule 6: each check of the added rows names the first row it
/// is about and sits on that row's boxes.
#[test]
fn a_1702mx_added_row_message_names_its_row() {
    setup();
    let kind = kind_of("1702MX").unwrap();
    let draft = starts("1702MX").pop().unwrap()["draft"].clone();
    let cell = |n: usize, column: usize| format!("frm1702MX:txtPg6Sc6_{n}Col{column}");
    let rows = |second: Value| {
        let mut edits = Map::from_iter([
            (cell(1, 1), json!("FIRST")),
            (cell(1, 2), json!("RA 1")),
            (cell(1, 3), json!("900")),
        ]);
        edits.extend(second.as_object().cloned().unwrap());
        let filled = fill("1702MX", &draft, Value::Object(edits));
        assert_eq!(filled["rejected"], json!({}));
        filled["draft"].clone()
    };
    let faults = [
        (
            json!({ cell(2, 1): "SECOND" }),
            "Schedule 6 Item 4.2: Please fill up Description and Legal Basis and Amount for A or B or C before you can save",
        ),
        (
            json!({ cell(2, 1): "TOO LONG BY FAR", cell(2, 2): "RA 2", cell(2, 3): "100" }),
            "Schedule 6 Item 4.2: Description and Legal Basis hold at most 8 characters each.",
        ),
    ];
    for (second, said) in faults {
        let mut draft = rows(second.clone());
        // A long text is one the list held before; the page's box cuts it.
        if let Some(text) = second.get(cell(2, 1)) {
            draft["schedule_6"]["more_rows"][1]["description"] = text.clone();
        }
        let checked = validated(kind.form_code(), &draft);
        let error = checked["errors"]
            .as_array()
            .unwrap()
            .iter()
            .find(|error| error["message"] == said)
            .unwrap_or_else(|| panic!("{said}: {}", checked["errors"]));
        let keys = error["keys"].as_array().unwrap();
        assert!(!keys.is_empty(), "{error}");
        for key in keys {
            let key = key.as_str().unwrap();
            assert!(key.starts_with("frm1702MX:txtPg6Sc6_2Col"), "{error}");
        }
    }
}
