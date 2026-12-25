//! A row keeps its amounts when its return re-sorts its rows.
//!
//! 1601EQ keeps its ATCs in popup order, and so do other returns: their
//! compute re-sorts the rows while the page's boxes are bound by row number.
//! The row drawer writes one box at a time, so after a code that sorts
//! elsewhere it must follow its row (`moved_rows`) or its next box lands on
//! whichever row took the number. This sweep finds every schedule over every
//! form whose rows re-sort, drives it the way the drawer does (a code, then
//! its amount, each its own fill), edits a row to a code that sorts
//! elsewhere, deletes a row and adds it again, and checks after each step
//! that every amount stays with its code, in the draft and in the field map
//! the return files. It also drives the same steps by row number, as the
//! drawer did before it followed its row, and says per schedule whether
//! that lost data.

use super::*;

/// Answers a schedule needs before its rows take a code, by form.
pub(super) const OPENS_ROWS: &[(&str, &[(&str, &str)])] = &[
    (
        "1600PT",
        &[
            ("frm1600PT:rdoPg1I3TaxWithheldYes", "true"),
            ("frm1600PT:rdoPg1I10CategoryofWthholdAgentPriv", "true"),
        ],
    ),
    (
        "1600VT",
        &[
            ("frm1600VT:rdoPg1I3TaxWithheldYes", "true"),
            ("frm1600VT:rdoPg1I10CategoryofWthholdAgentPriv", "true"),
        ],
    ),
    (
        "1600WP",
        &[
            ("frm1600WP:AnyTaxHeld_1", "true"),
            ("frm1600WP:CategoryAgent_P", "true"),
        ],
    ),
    (
        "1601EQ",
        &[
            ("frm1601EQ:optWithheld:Y", "true"),
            ("frm1601EQ:optCategory:P", "true"),
        ],
    ),
    (
        "1601FQ",
        &[
            ("frm1601FQ:TaxWithheld_1", "true"),
            ("frm1601FQ:CatAgent_P", "true"),
        ],
    ),
];
/// Forms with a schedule whose rows re-sort, as this sweep finds them. A
/// form found re-sorting that is not listed fails the sweep, so a new one is
/// looked at; a listed one that no longer re-sorts fails too.
const SORTED: &[&str] = &["1600PT", "1600VT", "1600WP", "1601EQ", "1601FQ", "2550M"];
/// Schedules with a code list and an amount the sweep cannot drive from a
/// new return: their rows are shut behind an answer `OPENS_ROWS` does not
/// give, or come filled. A sorting form gated like that would otherwise
/// drop out of the sweep without a word, so the list is pinned.
const SKIPPED: &[&str] = &[
    "2551Q drpATC / txtATCAmt",
    "2553 frm2553:txt14B / frm2553:txt14C",
    "1601FQ drpTreatyCode / txtAmtIncomePay",
    "1801 frm1801v2018:sched4Rdo_ / frm1801v2018:sched4Exc_",
    "2000 drpATCCode / frm2000:sched1:txtTaxBase",
];

pub(super) fn open_any(code: &str) -> Value {
    [1i64, 3, 0, 6, 7, 12]
        .into_iter()
        .find_map(|period| {
            call_async(
                "screen_form_open",
                vec![TIN.into(), code.into(), YEAR.into(), period.into()],
            )
            .ok()
        })
        .unwrap_or_else(|| panic!("{code} opens"))
}

/// A schedule's boxes: per row, the code box and the amount box, in page
/// order (a schedule the page draws as two tables is one schedule).
#[derive(Clone)]
struct Table {
    name: String,
    code: Vec<String>,
    amount: Vec<String>,
    rows: Vec<Vec<String>>,
}

fn stem(key: &str) -> &str {
    key.trim_end_matches(|ch: char| ch.is_ascii_digit())
}

fn schedule_items<'a>(value: &'a Value, out: &mut Vec<&'a Value>) {
    match value {
        Value::Object(fields) => {
            if fields.get("keys").is_some_and(Value::is_array)
                && fields.get("cols").is_some_and(Value::is_array)
            {
                out.push(value);
            }
            fields.values().for_each(|field| schedule_items(field, out));
        }
        Value::Array(items) => items.iter().for_each(|item| schedule_items(item, out)),
        _ => {}
    }
}

/// Every schedule of `code` with a code column that offers a list and a
/// typed money column, from the page's schema and the open answer's lists.
fn tables(code: &str, options: &Value) -> Vec<Table> {
    let Some(form) = schema_entry(code) else {
        return Vec::new();
    };
    let mut items = Vec::new();
    schedule_items(form, &mut items);
    let mut found: Vec<Table> = Vec::new();
    for item in items {
        let cols = item["cols"].as_array().unwrap();
        let rows: Vec<Vec<String>> = item["keys"]
            .as_array()
            .unwrap()
            .iter()
            .map(|row| {
                row.as_array()
                    .map(|keys| {
                        keys.iter()
                            .map(|key| key.as_str().unwrap_or_default().to_string())
                            .collect()
                    })
                    .unwrap_or_default()
            })
            .collect();
        let Some(first) = rows.first() else {
            continue;
        };
        let listed = |index: usize| {
            first
                .get(index)
                .is_some_and(|key| options[key].as_array().is_some_and(|list| list.len() >= 2))
        };
        let Some(code_col) = (0..cols.len()).find(|&index| listed(index)) else {
            continue;
        };
        let typed_money = |index: usize| {
            let col = &cols[index];
            col["t"] == "money"
                && !(col["c"].as_bool() == Some(true) || col["c"].as_u64() == Some(1))
        };
        let Some(amount_col) = (0..cols.len()).find(|&index| typed_money(index)) else {
            continue;
        };
        let code_keys: Vec<String> = rows
            .iter()
            .filter_map(|row| row.get(code_col).cloned())
            .collect();
        let amount_keys: Vec<String> = rows
            .iter()
            .filter_map(|row| row.get(amount_col).cloned())
            .collect();
        let name = format!("{} / {}", stem(&code_keys[0]), stem(&amount_keys[0]));
        match found.iter_mut().find(|table| table.name == name) {
            Some(table) => {
                table.code.extend(code_keys);
                table.amount.extend(amount_keys);
                table.rows.extend(rows);
            }
            None => found.push(Table {
                name,
                code: code_keys,
                amount: amount_keys,
                rows,
            }),
        }
    }
    found.retain(|table| table.code.len() >= 2 && table.code.len() == table.amount.len());
    found
}

/// The values a code box offers, in list order, blanks left out.
fn codes(options: &Value, key: &str) -> Vec<String> {
    options[key]
        .as_array()
        .map(|list| {
            list.iter()
                .filter_map(|option| option["value"].as_str())
                .filter(|value| !value.trim().is_empty())
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default()
}

fn amount_of(text: &str) -> f64 {
    text.replace(',', "").trim().parse().unwrap_or(0.0)
}

/// The (code, amount) pairs the page shows in `table`, blanks left out,
/// sorted.
fn shown(kind: AgentFormKind, draft: &Value, table: &Table) -> Vec<(String, f64)> {
    let values = values_json(kind, draft).expect("the page's values");
    let mut pairs: Vec<(String, f64)> = table
        .code
        .iter()
        .zip(&table.amount)
        .filter_map(|(code, amount)| {
            let code = values[code].as_str().unwrap_or_default().trim().to_string();
            (!code.is_empty())
                .then(|| (code, amount_of(values[amount].as_str().unwrap_or_default())))
        })
        .collect();
    pairs.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.total_cmp(&b.1)));
    pairs
}

/// Whether the return files each (code, amount) pair on one row: in the
/// field map the upload writes, the boxes of one row share a row number,
/// and the row that holds the code holds the amount.
fn files_pairs(kind: AgentFormKind, draft: &Value, pairs: &[(String, f64)]) -> Result<(), String> {
    let map = agent::field_map(kind, draft)?;
    let mut rows: BTreeMap<String, Vec<&str>> = BTreeMap::new();
    for (key, value) in &map {
        let digits = key.len() - stem(key).len();
        if digits > 0 {
            rows.entry(key[stem(key).len()..].to_string())
                .or_default()
                .push(value);
        }
    }
    for (code, amount) in pairs {
        if amount.abs() < 0.005 {
            continue;
        }
        let paired = rows.values().any(|row| {
            row.iter().any(|value| value.trim() == code)
                && row
                    .iter()
                    .any(|value| (amount_of(value) - amount).abs() < 0.005)
        });
        if !paired {
            return Err(format!("the upload does not file {code} with {amount}"));
        }
    }
    Ok(())
}

/// A schedule driven the way the row drawer does: one fill per box, the
/// drawer at a row number that follows its row (or stays at its number, as
/// the page did before it followed its row).
struct Drawer<'a> {
    code: &'a str,
    kind: AgentFormKind,
    table: &'a Table,
    draft: Value,
    follow: bool,
    /// The last fill said the rows changed order with no row certain.
    resorted: bool,
}

impl Drawer<'_> {
    fn write(&mut self, key: &str, value: &str) -> Result<Map<String, Value>, String> {
        let answer = fill(self.code, &self.draft, json!({ key: value }));
        if let Some(refused) = answer["rejected"]
            .as_object()
            .filter(|refused| !refused.is_empty())
        {
            return Err(format!(
                "{key} = {value} was refused: {}",
                Value::Object(refused.clone())
            ));
        }
        self.draft = answer["draft"].clone();
        self.resorted = answer["rows_resorted"] == json!(true);
        Ok(answer["moved_rows"]
            .as_object()
            .cloned()
            .unwrap_or_default())
    }

    /// The row's number after a fill: where the fill says its box went.
    fn follow(&self, row: usize, key: &str, moved: &Map<String, Value>) -> Result<usize, String> {
        if !self.follow {
            return Ok(row);
        }
        // A fill of one row's box always knows where that row went.
        if self.resorted {
            return Err(format!("the fill of {key} lost track of its row"));
        }
        Ok(moved
            .get(key)
            .and_then(Value::as_str)
            .and_then(|to| {
                self.table
                    .rows
                    .iter()
                    .position(|keys| keys.iter().any(|k| k == to))
            })
            .unwrap_or(row))
    }

    /// One row: its code, then its amount, as two fills.
    fn enter(&mut self, row: usize, code: &str, amount: &str) -> Result<(), String> {
        let key = self.table.code[row].clone();
        let moved = self.write(&key, code)?;
        let row = self.follow(row, &key, &moved)?;
        self.write(&self.table.amount[row].clone(), amount)?;
        Ok(())
    }

    /// The row that shows `code` with `amount` (two list entries can show
    /// the same ATC: 1600PT's catalog lists some ATCs twice).
    fn row_of(&self, code: &str, amount: f64) -> Option<usize> {
        let values = values_json(self.kind, &self.draft).ok()?;
        (0..self.table.code.len()).find(|&row| {
            values[&self.table.code[row]]
                .as_str()
                .is_some_and(|text| text.trim() == code)
                && (amount_of(values[&self.table.amount[row]].as_str().unwrap_or_default())
                    - amount)
                    .abs()
                    < 0.005
        })
    }

    fn filled(&self) -> usize {
        shown(self.kind, &self.draft, self.table).len()
    }
}

/// What the page shows in a code box for list value `option` (1600PT's
/// lists carry `catalog:<position>`; the box shows the ATC).
fn shown_code(
    code: &str,
    kind: AgentFormKind,
    table: &Table,
    start: &Value,
    option: &str,
) -> String {
    let answer = fill(code, start, json!({ table.code[0].clone(): option }));
    values_json(kind, &answer["draft"]).unwrap()[&table.code[0]]
        .as_str()
        .unwrap_or_default()
        .trim()
        .to_string()
}

/// The drawer's steps on one schedule: rows entered so each new one sorts
/// before the others, a row's code changed to one that sorts elsewhere, a
/// row deleted and added again. After each step the page shows, and the
/// upload files, every amount with the code it was typed with.
fn run(
    code: &str,
    kind: AgentFormKind,
    table: &Table,
    start: &Value,
    list: &[String],
    follow: bool,
) -> Result<(), String> {
    let mut drawer = Drawer {
        code,
        kind,
        table,
        draft: start.clone(),
        follow,
        resorted: false,
    };
    let mut expected: Vec<(String, f64)> = Vec::new();
    let check = |drawer: &Drawer, expected: &[(String, f64)], step: &str| -> Result<(), String> {
        let mut want = expected.to_vec();
        want.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.total_cmp(&b.1)));
        let got = shown(kind, &drawer.draft, table);
        let same = got.len() == want.len()
            && got
                .iter()
                .zip(&want)
                .all(|(a, b)| a.0 == b.0 && (a.1 - b.1).abs() < 0.005);
        if !same {
            return Err(format!(
                "after {step}: the page shows {got:?}, typed {want:?}"
            ));
        }
        files_pairs(kind, &drawer.draft, &want).map_err(|why| format!("after {step}: {why}"))
    };
    // Rows in reverse list order: each new row sorts before the ones above.
    let count = table.code.len().min(3).min(list.len());
    let picks: Vec<String> = (0..count).rev().map(|index| list[index].clone()).collect();
    let text = |option: &str| shown_code(code, kind, table, start, option);
    for (row, pick) in picks.iter().enumerate() {
        let amount = 100 * (row + 1);
        drawer.enter(drawer.filled(), pick, &amount.to_string())?;
        expected.push((text(pick), amount as f64));
        check(&drawer, &expected, &format!("row {} ({pick})", row + 1))?;
    }
    // The first row's code changed to one that sorts before it, then its amount.
    if let Some(other) = list.iter().find(|candidate| !picks.contains(candidate)) {
        let first = text(&picks[0]);
        let row = drawer
            .row_of(&first, 100.0)
            .ok_or("the first row is gone")?;
        let key = table.code[row].clone();
        let moved = drawer.write(&key, other)?;
        let row = drawer.follow(row, &key, &moved)?;
        drawer.write(&table.amount[row].clone(), "400")?;
        let at = expected
            .iter()
            .position(|(shown, amount)| *shown == first && *amount == 100.0)
            .unwrap();
        expected.remove(at);
        expected.push((text(other), 400.0));
        check(&drawer, &expected, &format!("{first} changed to {other}"))?;
    }
    // The last row entered deleted, then added again.
    let last = picks.last().unwrap().clone();
    let last_text = text(&last);
    let last_amount = (100 * count) as f64;
    let row = drawer
        .row_of(&last_text, last_amount)
        .ok_or("the last row is gone")?;
    let keys: Vec<&str> = table.rows[row].iter().map(String::as_str).collect();
    drawer.draft = remove_row(code, &drawer.draft, &keys)["draft"].clone();
    let at = expected
        .iter()
        .position(|(shown, amount)| *shown == last_text && *amount == last_amount)
        .unwrap();
    expected.remove(at);
    check(&drawer, &expected, &format!("{last_text} deleted"))?;
    drawer.enter(drawer.filled(), &last, "500")?;
    expected.push((last_text.clone(), 500.0));
    check(&drawer, &expected, &format!("{last_text} added again"))
}

#[test]
fn every_re_sorting_schedule_keeps_each_amount_with_its_code() {
    setup();
    let mut found_sorting: BTreeSet<String> = BTreeSet::new();
    let mut lines = Vec::new();
    let mut failures = Vec::new();
    let mut skipped: Vec<String> = Vec::new();
    let mut lost_before = 0;
    for kind in AgentFormKind::all() {
        let code = kind.form_code();
        let opened = open_any(code);
        let mut draft = opened["draft"].clone();
        let mut options = opened["options"].clone();
        if let Some((_, answers)) = OPENS_ROWS.iter().find(|(form, _)| *form == code) {
            let edits: Map<String, Value> = answers
                .iter()
                .map(|(k, v)| ((*k).to_string(), json!(v)))
                .collect();
            let answer = fill(code, &draft, Value::Object(edits));
            draft = answer["draft"].clone();
            options = answer["options"].clone();
        }
        for table in tables(code, &options) {
            let list = codes(&options, &table.code[0]);
            if list.len() < 2 || shown(kind, &draft, &table).len() > 0 {
                skipped.push(format!("{code} {}", table.name));
                continue;
            }
            // Does it re-sort? Two rows in reverse list order, one fill each.
            let mut probe = Drawer {
                code,
                kind,
                table: &table,
                draft: draft.clone(),
                follow: false,
                resorted: false,
            };
            let first_move = probe.write(&table.code[0], &list[1]);
            let first_resorted = probe.resorted;
            let second_move = if first_move.is_ok() {
                probe.write(&table.code[1], &list[0])
            } else {
                Err(String::new())
            };
            let (Ok(first_move), Ok(second_move)) = (first_move, second_move) else {
                skipped.push(format!("{code} {}", table.name));
                continue;
            };
            let values = values_json(kind, &probe.draft).unwrap();
            // Row 1's code taken away: when another row comes to row 1, the fill says where row 1 went (or that the rows changed
            // order); when no row moves, it says nothing, and the drawer stays.
            let cleared = fill(code, &probe.draft, json!({ table.code[0].clone(): "" }));
            if cleared["rejected"]
                .as_object()
                .is_none_or(|refused| refused.is_empty())
            {
                let after = values_json(kind, &cleared["draft"]).unwrap();
                let second = values[&table.code[1]]
                    .as_str()
                    .unwrap_or_default()
                    .trim()
                    .to_string();
                let shifted = !second.is_empty()
                    && after[&table.code[0]].as_str().unwrap_or_default().trim() == second;
                let answered = cleared["moved_rows"]
                    .as_object()
                    .is_some_and(|moved| !moved.is_empty())
                    || cleared["rows_resorted"] == json!(true);
                lines.push(format!(
                    "{code} {}: clearing row 1's code moves the rows below: {shifted}",
                    table.name
                ));
                if shifted != answered {
                    failures.push(format!(
                        "{code} {}: clearing row 1's code {} the rows below, and the fill answered {}",
                        table.name,
                        if shifted { "moved" } else { "kept" },
                        json!({"moved_rows": cleared["moved_rows"], "rows_resorted": cleared["rows_resorted"]})
                    ));
                }
            }
            let first = values[&table.code[0]]
                .as_str()
                .unwrap_or_default()
                .trim()
                .to_string();
            if first.is_empty() || first != shown_code(code, kind, &table, &draft, &list[0]) {
                // Rows that stay where they are written move nothing.
                if !first_move.is_empty()
                    || !second_move.is_empty()
                    || first_resorted
                    || probe.resorted
                {
                    failures.push(format!(
                        "{code} {}: rows that keep their places answered a move",
                        table.name
                    ));
                }
                continue;
            }
            found_sorting.insert(code.to_string());
            let before = run(code, kind, &table, &draft, &list, false);
            let after = run(code, kind, &table, &draft, &list, true);
            lines.push(format!(
                "{code} {}: drawer at its old number (before) {}; drawer following its row {}",
                table.name,
                before.as_ref().map_or_else(
                    |why| format!("LOSES DATA ({why})"),
                    |()| "kept every amount".into()
                ),
                after.as_ref().map_or_else(
                    |why| format!("LOSES DATA ({why})"),
                    |()| "keeps every amount".into()
                ),
            ));
            if before.is_err() {
                lost_before += 1;
            }
            if let Err(why) = after {
                failures.push(format!("{code} {}: {why}", table.name));
            }
        }
    }
    println!("{}", lines.join("\n"));
    let listed: BTreeSet<String> = SORTED.iter().map(|form| (*form).to_string()).collect();
    assert_eq!(
        found_sorting,
        listed,
        "the re-sorting schedules changed; per schedule:\n{}",
        lines.join("\n")
    );
    assert!(failures.is_empty(), "{}", failures.join("\n"));
    // The control: a drawer that stays at its number loses data, so the
    // sweep drives the case the fix is for.
    assert!(
        lost_before > 0,
        "the drawer at its old number kept every amount; per schedule:\n{}",
        lines.join("\n")
    );
    let pinned: Vec<String> = SKIPPED.iter().map(|name| (*name).to_string()).collect();
    assert_eq!(
        skipped,
        pinned,
        "the schedules the sweep cannot drive changed ({} now)",
        skipped.len()
    );
}

/// The owner's case: 1601EQ, six ATC rows, then a 7th whose ATC sorts
/// among them (WI040 between WI030 and WI050), its tax base typed after.
#[test]
fn a_seventh_1601eq_atc_that_sorts_among_the_six_keeps_its_tax_base() {
    setup();
    let opened = open("1601EQ", 1);
    let mut draft = fill(
        "1601EQ",
        &opened["draft"],
        json!({"frm1601EQ:optWithheld:Y": "true", "frm1601EQ:optCategory:P": "true"}),
    )["draft"]
        .clone();
    let rows = [
        ("WI010", "10000"),
        ("WI011", "20000"),
        ("WI020", "30000"),
        ("WI030", "40000"),
        ("WI050", "50000"),
        ("WI060", "60000"),
        ("WI040", "70000"),
    ];
    let mut moves = Vec::new();
    for (index, (atc, base)) in rows.iter().enumerate() {
        let mut n = index + 1;
        let answer = fill(
            "1601EQ",
            &draft,
            json!({ format!("frm1601EQ:txtAtcCd{n}"): atc }),
        );
        assert_eq!(answer["rejected"], json!({}), "{atc}");
        draft = answer["draft"].clone();
        if let Some(to) = answer["moved_rows"][format!("frm1601EQ:txtAtcCd{n}")].as_str() {
            moves.push((n, to.to_string()));
            n = to.trim_start_matches("frm1601EQ:txtAtcCd").parse().unwrap();
        }
        let answer = fill(
            "1601EQ",
            &draft,
            json!({ format!("frm1601EQ:txtTaxBase{n}"): base }),
        );
        assert_eq!(answer["rejected"], json!({}), "{atc} {base}");
        draft = answer["draft"].clone();
    }
    assert_eq!(moves, vec![(7, "frm1601EQ:txtAtcCd5".to_string())]);
    let held: Vec<(String, f64)> = draft["schedule"]
        .as_array()
        .unwrap()
        .iter()
        .map(|row| {
            (
                row["atc_code"].as_str().unwrap().to_string(),
                row["tax_base"].as_f64().unwrap(),
            )
        })
        .collect();
    let want: Vec<(String, f64)> = [
        ("WI010", 10000.0),
        ("WI011", 20000.0),
        ("WI020", 30000.0),
        ("WI030", 40000.0),
        ("WI040", 70000.0),
        ("WI050", 50000.0),
        ("WI060", 60000.0),
    ]
    .iter()
    .map(|(atc, base)| ((*atc).to_string(), *base))
    .collect();
    assert_eq!(held, want);
    let kind = AgentFormKind::from_code("1601EQ").unwrap();
    let values = values_json(kind, &draft).unwrap();
    for (n, (atc, base)) in want.iter().enumerate() {
        let n = n + 1;
        assert_eq!(values[format!("frm1601EQ:txtAtcCd{n}")], json!(atc));
        assert_eq!(
            amount_of(values[format!("frm1601EQ:txtTaxBase{n}")].as_str().unwrap()),
            *base
        );
    }
    files_pairs(kind, &draft, &want).unwrap();
}

/// A draft an older build stored with an amount already on the wrong row is
/// opened as it is: nothing guesses which amount the filer meant.
#[test]
fn a_stored_draft_with_shifted_amounts_is_left_as_it_is() {
    setup();
    let opened = open("1601EQ", 1);
    let mut draft = fill(
        "1601EQ",
        &opened["draft"],
        json!({
            "frm1601EQ:optWithheld:Y": "true",
            "frm1601EQ:optCategory:P": "true",
            "frm1601EQ:txtAtcCd1": "WI040",
            "frm1601EQ:txtAtcCd2": "WI060",
            "frm1601EQ:txtTaxBase2": "70000",
        }),
    )["draft"]
        .clone();
    let stored = draft["schedule"].clone();
    draft = fill(
        "1601EQ",
        &draft,
        json!({"frm1601EQ:txtEmail": "sample@example.com"}),
    )["draft"]
        .clone();
    assert_eq!(draft["schedule"], stored);
}

/// 1601EQ rows entered through the drawer, one fill per box, following each
/// row: `(row number to open, ATC, tax base)`; a blank ATC keeps the row's
/// ATC and writes only its tax base. Returns the draft and the (ATC, tax
/// base) pairs it files, sorted.
fn drawer_1601eq(steps: &[(usize, &str, &str)]) -> (Value, Vec<(String, f64)>) {
    let opened = open("1601EQ", 1);
    let mut draft = fill(
        "1601EQ",
        &opened["draft"],
        json!({"frm1601EQ:optWithheld:Y": "true", "frm1601EQ:optCategory:P": "true"}),
    )["draft"]
        .clone();
    for (row, atc, base) in steps {
        let mut n = *row;
        if !atc.is_empty() {
            let answer = fill(
                "1601EQ",
                &draft,
                json!({ format!("frm1601EQ:txtAtcCd{n}"): atc }),
            );
            assert_eq!(answer["rejected"], json!({}), "row {n} {atc}");
            draft = answer["draft"].clone();
            if let Some(to) = answer["moved_rows"][format!("frm1601EQ:txtAtcCd{n}")].as_str() {
                n = to.trim_start_matches("frm1601EQ:txtAtcCd").parse().unwrap();
            }
        }
        let answer = fill(
            "1601EQ",
            &draft,
            json!({ format!("frm1601EQ:txtTaxBase{n}"): base }),
        );
        assert_eq!(answer["rejected"], json!({}), "row {n} {base}");
        draft = answer["draft"].clone();
    }
    let kind = AgentFormKind::from_code("1601EQ").unwrap();
    let values = values_json(kind, &draft).unwrap();
    let mut pairs: Vec<(String, f64)> = (1..=30)
        .filter_map(|n| {
            let atc = values[format!("frm1601EQ:txtAtcCd{n}")]
                .as_str()?
                .trim()
                .to_string();
            let base = amount_of(
                values[format!("frm1601EQ:txtTaxBase{n}")]
                    .as_str()
                    .unwrap_or_default(),
            );
            (!atc.is_empty()).then_some((atc, base))
        })
        .collect();
    pairs.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.total_cmp(&b.1)));
    files_pairs(kind, &draft, &pairs).unwrap();
    (draft, pairs)
}

fn pairs(list: &[(&str, f64)]) -> Vec<(String, f64)> {
    let mut out: Vec<(String, f64)> = list
        .iter()
        .map(|(atc, base)| ((*atc).to_string(), *base))
        .collect();
    out.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.total_cmp(&b.1)));
    out
}

/// Two rows with the same tax base and different ATCs, then rows that sort
/// before both: each tax base stays with its own ATC.
#[test]
fn rows_with_the_same_tax_base_are_never_confused() {
    setup();
    let (_, filed) = drawer_1601eq(&[
        (1, "WI060", "50000"),
        (2, "WI050", "50000"),
        (3, "WI010", "70000"),
        (4, "WI020", "50000"),
    ]);
    assert_eq!(
        filed,
        pairs(&[
            ("WI010", 70000.0),
            ("WI020", 50000.0),
            ("WI050", 50000.0),
            ("WI060", 50000.0)
        ])
    );
    // A row's ATC changed to one that sorts first while another row holds
    // the same tax base: the new tax base goes on the changed row.
    let (draft, filed) = drawer_1601eq(&[
        (1, "WI050", "50000"),
        (2, "WI060", "50000"),
        (2, "WI011", "60000"),
    ]);
    assert_eq!(
        filed,
        pairs(&[("WI011", 60000.0), ("WI050", 50000.0)]),
        "{}",
        draft["schedule"]
    );
}

/// 1601EQ takes each ATC on one row only ("already selected", as the
/// official popup offers each ATC once), so no two rows hold the same ATC;
/// the rows that remain keep their tax bases.
#[test]
fn a_second_row_with_an_atc_already_on_the_return_is_refused() {
    setup();
    let (draft, filed) = drawer_1601eq(&[(1, "WI060", "10000"), (2, "WI010", "30000")]);
    assert_eq!(filed, pairs(&[("WI010", 30000.0), ("WI060", 10000.0)]));
    let answer = fill("1601EQ", &draft, json!({"frm1601EQ:txtAtcCd3": "WI060"}));
    assert_eq!(
        answer["rejected"],
        json!({"frm1601EQ:txtAtcCd3": "WI060 is already selected."})
    );
    assert_eq!(answer["draft"]["schedule"], draft["schedule"]);
}

/// A fill that writes two rows' codes at once, so that no row is certain to
/// be the one written, and re-sorts: it says the rows changed order, the
/// drawer closes, and the tax base typed on the row opened again by its ATC
/// goes on that ATC, every other row keeping what it held.
#[test]
fn a_fill_that_changes_two_rows_and_re_sorts_closes_the_drawer() {
    setup();
    let (draft, _) = drawer_1601eq(&[
        (1, "WI010", "10000"),
        (2, "WI020", "20000"),
        (3, "WI030", "30000"),
    ]);
    let answer = fill(
        "1601EQ",
        &draft,
        json!({"frm1601EQ:txtAtcCd1": "WI060", "frm1601EQ:txtAtcCd2": "WI050"}),
    );
    assert_eq!(answer["rejected"], json!({}));
    assert_eq!(answer["moved_rows"], json!({}));
    assert_eq!(answer["rows_resorted"], json!(true));
    let kind = AgentFormKind::from_code("1601EQ").unwrap();
    let rows_of = |draft: &Value| -> Vec<(String, f64)> {
        let values = values_json(kind, draft).unwrap();
        let mut rows: Vec<(String, f64)> = (1..=3)
            .map(|n| {
                (
                    values[format!("frm1601EQ:txtAtcCd{n}")]
                        .as_str()
                        .unwrap()
                        .to_string(),
                    amount_of(values[format!("frm1601EQ:txtTaxBase{n}")].as_str().unwrap()),
                )
            })
            .collect();
        rows.sort_by(|a, b| a.0.cmp(&b.0));
        rows
    };
    let draft = answer["draft"].clone();
    let held = rows_of(&draft);
    let values = values_json(kind, &draft).unwrap();
    let row = (1..=30)
        .find(|n| values[format!("frm1601EQ:txtAtcCd{n}")] == json!("WI060"))
        .expect("WI060 is on a row");
    let draft = fill(
        "1601EQ",
        &draft,
        json!({ format!("frm1601EQ:txtTaxBase{row}"): "60000" }),
    )["draft"]
        .clone();
    let want: Vec<(String, f64)> = held
        .iter()
        .map(|(atc, base)| (atc.clone(), if atc == "WI060" { 60000.0 } else { *base }))
        .collect();
    let filed = rows_of(&draft);
    assert_eq!(filed, want);
    files_pairs(kind, &draft, &filed).unwrap();
}

/// A row's ATC taken away on 1601EQ removes the row: its tax base goes with
/// it and the rows below move up. The removed row is as blank as the rows
/// after it, so no row is certainly its own: the fill names no row and says
/// the rows re-sorted, and the drawer closes rather than show the row that
/// moved up.
#[test]
fn clearing_a_rows_code_closes_its_drawer() {
    setup();
    let (draft, _) = drawer_1601eq(&[
        (1, "WI010", "10000"),
        (2, "WI020", "20000"),
        (3, "WI030", "30000"),
    ]);
    let answer = fill("1601EQ", &draft, json!({"frm1601EQ:txtAtcCd2": ""}));
    assert_eq!(answer["rejected"], json!({}));
    assert_eq!(answer["moved_rows"], json!({}));
    assert_eq!(answer["rows_resorted"], json!(true));
    let kind = AgentFormKind::from_code("1601EQ").unwrap();
    let values = values_json(kind, &answer["draft"]).unwrap();
    assert_eq!(values["frm1601EQ:txtAtcCd2"], json!("WI030"));
    assert_eq!(
        amount_of(values["frm1601EQ:txtTaxBase2"].as_str().unwrap()),
        30000.0
    );
    assert_eq!(
        values["frm1601EQ:txtAtcCd3"]
            .as_str()
            .unwrap_or_default()
            .trim(),
        ""
    );
    assert_eq!(
        amount_of(values["frm1601EQ:txtTaxBase3"].as_str().unwrap_or("0")),
        0.0
    );
}
