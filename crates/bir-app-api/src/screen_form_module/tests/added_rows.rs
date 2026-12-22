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
use crate::screen_form_module::added_rows::{REFUSAL, empty_cell, moved, same_reading};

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
/// which earlier entries the return no longer reads.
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
        for _ in 0..grid.rows.len().min(most) {
            let Some(r) = add_row(grid, &screen.values) else {
                break;
            };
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
    // Each kind of transaction opens its own schedule.
    if code == "2552" {
        openings.extend(
            ["primary_offering", "secondary_offering"]
                .map(|kind| vec![("/transaction", json!(kind))]),
        );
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
    "1701A frm1701A:txtmodalPartIVADesc_1C1 [Description] asks: frm1701A:txt42Desc, frm1701A:txt42B",
    "1701A frm1701A:txtmodalPartIVBDesc_1C1 [Description] asks: frm1701A:txt51Desc, frm1701A:txt51B",
    "1702MX frm1702MX:txtPg6Sc6_1Col1 [Description] asks: frm1702MX:txtPg3Sc6I4description, frm1702MX:txtPg3Sc6I4legal",
    "1702RT frm1702RT:txtPg2Pt4I54.1C1 [Description] asks: frm1702RT:txtPg2Pt4I54C1, frm1702RT:txtPg2Pt4I54C2",
    "1702RT frm1702RT:txtPg3Sc1I17i.1C1 [Description] asks: frm1702RT:txtPg3Sc1I17iC1, frm1702RT:txtPg3Sc1I17iC2",
    "1702RT frm1702RT:txtPg3Sc2I4.1C1 [Description] asks: frm1702RT:txtPg3Sc2I4C1, frm1702RT:txtPg3Sc2I4C2, frm1702RT:txtPg3Sc2I4C3",
    "1702RT frm1702RT:txtPg4Sc5I3.1C1 [Description] asks: frm1702RT:txtPg4Sc5I3C1, frm1702RT:txtPg4Sc5I3C2",
    "1702RT frm1702RT:txtPg4Sc5I6.1C1 [Description] asks: frm1702RT:txtPg4Sc5I6C1, frm1702RT:txtPg4Sc5I6C2",
    "1702RT frm1702RT:txtPg4Sc5I8.1C1 [Description] asks: frm1702RT:txtPg4Sc5I8C1, frm1702RT:txtPg4Sc5I8C2",
    "2550Q frm2550qv2024:totalTaxPayableNo19Description0 [Description] asks: frm2550qv2024:addSpecifyNo19",
    "2550Q frm2550qv2024:totalTaxPayableNo42Description0 [Description] asks: frm2550qv2024:addSpecifyNo42",
    "2550Q frm2550qv2024:totalTaxPayableNo47Description0 [Description] asks: frm2550qv2024:addSpecifyNo47",
    "2550Q frm2550qv2024:totalTaxPayableNo56Description0 [Description] asks: frm2550qv2024:addSpecifyNo56",
    // The ATC names its own row's transaction.
    "2553 frm2553:txt14A [ATC] silent: its own row",
];

/// Tables no box of which takes an entry in any return the sweep starts
/// from: their rows are shut behind an answer it does not give. One that
/// opens fails the sweep until it leaves the list.
const SHUT: &[&str] = &[
    "1601FQ drpTreatyCode0",
    "1602Q frm1602Q:txtSched2TreatyCode1",
    "1603Q frm1603Q:Sched1:txtATC1",
    "1701 frm1701:txtPg3IShed6_4Year",
    "1701 frm1701:txtPg4IShed6_9Year",
    "2000 drpATCCode0",
    "2550M txtPeriodCoveredSch80",
    "2551Q drpATC1",
    "2552 frm2552:txtPg2Pt5Sch1Date1",
    "2552 frm2552:txtPg2Pt5Sch2_1Col1",
];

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

/// 1702RT: an item that reads OTHERS holds the total of its added rows, so a
/// third row's amount asks nothing; the entry typed on the item's printed
/// line is asked about when a second row takes its place.
#[test]
fn a_1702rt_added_row_asks_only_about_the_printed_line_it_replaces() {
    setup();
    let opened = open("1702RT", 0);
    let row = |n: usize| {
        json!({
            format!("frm1702RT:txtPg4Sc5I3.{n}C1"): format!("Added {n}"),
            format!("frm1702RT:txtPg4Sc5I3.{n}C2"): (n * 100).to_string(),
        })
    };
    let mut draft = opened["draft"].clone();
    for n in 1..=4 {
        let answer = fill("1702RT", &draft, row(n));
        assert_eq!(answer["rejected"], json!({}), "row {n}");
        assert_eq!(answer["removes"], Value::Null, "row {n}");
        draft = answer["draft"].clone();
    }
    let printed = fill(
        "1702RT",
        &opened["draft"],
        json!({
            "frm1702RT:txtPg4Sc5I3C1": "Printed line",
            "frm1702RT:txtPg4Sc5I3C2": "900",
        }),
    );
    let one = fill("1702RT", &printed["draft"], row(1));
    assert_eq!(one["removes"], Value::Null);
    let two = fill("1702RT", &one["draft"], row(2));
    assert_eq!(
        two["removes"]["keys"],
        json!(["frm1702RT:txtPg4Sc5I3C1", "frm1702RT:txtPg4Sc5I3C2"])
    );
}

/// 2550Q: the first added row of item 19 takes the place of the description
/// typed on the item, which the page asks about; the next row, and an item
/// left blank, ask nothing.
#[test]
fn a_2550q_added_row_asks_about_the_description_it_replaces() {
    setup();
    let start = starts("2550Q").remove(0);
    let added = |n: usize| {
        json!({
            format!("frm2550qv2024:totalTaxPayableNo19Description{n}"): format!("Added {n}"),
            format!("frm2550qv2024:totalTaxPayableNo19Amount{n}"): "100",
        })
    };
    let blank = fill("2550Q", &start["draft"], added(0));
    assert_eq!(blank["rejected"], json!({}));
    assert_eq!(blank["removes"], Value::Null);
    let typed = fill(
        "2550Q",
        &start["draft"],
        json!({"frm2550qv2024:addSpecifyNo19": "Typed on the item"}),
    );
    let one = fill("2550Q", &typed["draft"], added(0));
    assert_eq!(
        one["removes"]["message"],
        "The added rows replace what you typed on item 19. Continue?"
    );
    let two = fill("2550Q", &one["draft"], added(1));
    assert_eq!(two["rejected"], json!({}));
    assert_eq!(two["removes"], Value::Null);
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
