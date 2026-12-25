//! A minus in an amount the official page takes none in
//! (`forms/official-entry-kinds.json`, `minus`): its keys let none in
//! (`wholenumber`, `numbersonly`), or leaving the box makes it 0
//! (`setToZeroIfEmpty`, `checkNumValue`). The page draws such a box with
//! `n`, so none is typed or pasted there, and Check refuses a negative that
//! is in the draft some other way, as in a saved return.

use super::*;

/// Words a refusal of the amount in a box uses, on every form.
const REFUSES_THE_AMOUNT: [&str; 14] = [
    "negative",
    "zero or greater",
    "digits only",
    "whole pesos",
    "whole numbers",
    "whole number",
    "in pesos and centavos",
    "valid value for tax base",
    "enter tax base for atc",
    "valid amount for item",
    "enter the tax base",
    "date and amount",
    "amount of income payment",
    "enter the bsp reference rate",
];

/// The amounts of form `code` the official page takes no minus in: the
/// draft field each one writes, by key.
fn boxes_without_a_minus(kind: AgentFormKind) -> BTreeMap<String, String> {
    let code = kind.form_code();
    let def = kind.definition();
    bound_page_boxes(code)
        .into_iter()
        .filter(|(_, t, _, _)| matches!(t.as_str(), "money" | "num"))
        .filter(|(key, _, _, _)| official_entry::takes_minus(code, key) == Some(false))
        .filter_map(|(key, _, _, _)| match &def.bindings.get(&key)?.binding {
            Binding::Amount { path, .. } | Binding::Whole { path, .. } => {
                let path = path.clone();
                Some((key, path))
            }
            _ => None,
        })
        .collect()
}

/// The drafts a box is tried in: a new return of the profile, and the Form
/// library's sample, whose optional parts and rows are filled in.
fn drafts_of(kind: AgentFormKind) -> Vec<Value> {
    let code = kind.form_code();
    let fresh = with_database(|db| {
        let profile = db
            .get_profile_by_tin(TIN)
            .map_err(|error| HostError::new(error.to_string()))?
            .expect("the test profile");
        let period = page_period(code, page_period_of(code)).map_err(HostError::new)?;
        load_draft(db, kind, &profile, YEAR as u16, period, true, None).map_err(HostError::new)
    })
    .unwrap_or_else(|error| panic!("{code}: {error:?}"));
    let mut filled = sample(code)["draft"].clone();
    take_sample_mark(&mut filled);
    vec![fresh, filled]
}

/// Whether the draft holds an amount below zero at `path`.
fn holds_a_negative(draft: &Value, path: &str) -> bool {
    match draft.pointer(path) {
        Some(Value::String(text)) => agent::parse_amount(text).is_some_and(|n| n < 0.0),
        Some(value) => value.as_f64().is_some_and(|n| n < 0.0),
        None => false,
    }
}

/// Answers that open the boxes both drafts leave closed: a spouse with
/// income of their own, each tax regime, an amended return.
pub(super) fn openings(code: &str) -> Vec<Vec<(&'static str, Value)>> {
    let both = |shared: &[(&'static str, Value)], each: &[&[(&'static str, Value)]]| {
        each.iter()
            .map(|answers| [shared, answers].concat())
            .collect::<Vec<_>>()
    };
    match code {
        "1700" => both(
            &[
                ("/civil_status", json!("married")),
                ("/spouse_has_income", json!(true)),
                ("/filing_status", json!("joint")),
                ("/foreign_tax_credits", json!(true)),
                ("/spouse/foreign_tax_credits", json!(true)),
                ("/is_amended", json!(true)),
            ],
            &[
                &[
                    ("/taxpayer_type", json!("employee")),
                    ("/spouse/taxpayer_type", json!("employee")),
                ],
                &[
                    ("/taxpayer_type", json!("nranetb")),
                    ("/spouse/taxpayer_type", json!("nranetb")),
                ],
            ],
        ),
        "1701" => both(
            &[
                ("/civil_status", json!("Married")),
                ("/spouse_has_income", json!(true)),
                ("/joint_filing_status", json!("Joint")),
                ("/taxpayer_type", json!("SingleProprietor")),
                ("/spouse/filer_type", json!("SingleProprietor")),
                ("/claims_foreign_tax_credits", json!(true)),
                ("/spouse/claims_foreign_tax_credits", json!(true)),
                ("/is_amended", json!(true)),
            ],
            &[
                &[
                    ("/atc", json!("Ii012")),
                    ("/spouse/atc", json!("Ii012")),
                    ("/deduction_method", json!("Itemized")),
                    ("/spouse/deduction_method", json!("Itemized")),
                ],
                &[
                    ("/atc", json!("Ii012")),
                    ("/spouse/atc", json!("Ii012")),
                    ("/deduction_method", json!("Osd")),
                    ("/spouse/deduction_method", json!("Osd")),
                ],
                &[("/atc", json!("Ii015")), ("/spouse/atc", json!("Ii015"))],
                &[
                    ("/atc", json!("Ii013")),
                    ("/spouse/atc", json!("Ii013")),
                    ("/deduction_method", json!("Itemized")),
                    ("/spouse/deduction_method", json!("Itemized")),
                    ("/has_exempt_income", json!(true)),
                    ("/has_special_rate_income", json!(true)),
                    ("/spouse/has_exempt_income", json!(true)),
                    ("/spouse/has_special_rate_income", json!(true)),
                ],
            ],
        ),
        "1701A" => both(
            &[
                ("/civil_status", json!("married")),
                ("/spouse_has_income", json!(true)),
                ("/filing_status", json!("joint")),
                ("/filer_type", json!("single_proprietor")),
                ("/spouse/filer_type", json!("single_proprietor")),
                ("/foreign_tax_credits", json!(true)),
                ("/spouse/foreign_tax_credits", json!(true)),
                ("/is_amended", json!(true)),
            ],
            &[
                &[("/atc", json!("i_i012")), ("/spouse/atc", json!("i_i012"))],
                &[("/atc", json!("i_i015")), ("/spouse/atc", json!("i_i015"))],
            ],
        ),
        "1701MS" => {
            let mut out = Vec::new();
            for option in ["graduated", "eight_percent", "exempt", "special"] {
                for deduction in ["itemized", "osd"] {
                    out.push(vec![
                        ("/civil_status", json!("married")),
                        ("/filing", json!("jointly")),
                        ("/is_amended", json!(true)),
                        ("/taxpayer/source", json!("mixed")),
                        ("/taxpayer/tax_option", json!(option)),
                        ("/taxpayer/deduction", json!(deduction)),
                        ("/spouse/source", json!("mixed")),
                        ("/spouse/tax_option", json!(option)),
                        ("/spouse/deduction", json!(deduction)),
                    ]);
                }
            }
            out
        }
        "1701Q" => both(
            &[
                ("/has_spouse", json!(true)),
                ("/filer_type", json!("SingleProprietor")),
                ("/spouse_type", json!("SingleProprietor")),
                ("/claims_foreign_tax_credits", json!(true)),
                ("/spouse_claims_foreign_tax_credits", json!(true)),
                ("/is_amended", json!(true)),
            ],
            &[
                &[
                    ("/tax_rate", json!("Graduated")),
                    ("/atc", json!("Ii012")),
                    ("/spouse_atc", json!("Ii012")),
                    ("/deduction_method", json!("Itemized")),
                    ("/spouse_deduction_method", json!("Itemized")),
                ],
                &[
                    ("/tax_rate", json!("Graduated")),
                    ("/atc", json!("Ii012")),
                    ("/spouse_atc", json!("Ii012")),
                    ("/deduction_method", json!("Osd")),
                    ("/spouse_deduction_method", json!("Osd")),
                ],
                &[
                    ("/tax_rate", json!("EightPercent")),
                    ("/atc", json!("Ii015")),
                    ("/spouse_atc", json!("Ii015")),
                ],
            ],
        ),
        "1702Q" => both(
            &[
                ("/quarter", json!(2)),
                ("/atc", json!("IC010_25%")),
                ("/sales", json!(1_000_000.0)),
                ("/is_amended", json!(true)),
                ("/atc_mcit", json!(true)),
                ("/tax_relief", json!(true)),
            ],
            &[
                &[("/deduction", json!("itemized"))],
                &[("/deduction", json!("osd"))],
            ],
        ),
        "2000" => ["constructive", "edst", "loose_stamps"]
            .into_iter()
            .map(|mode| vec![("/affixture_mode", json!(mode))])
            .collect(),
        "2200C" => vec![vec![("/manner", json!("actual_removal"))]],
        "2200S" => ["actual_removal", "prepayment"]
            .into_iter()
            .map(|manner| vec![("/manner", json!(manner))])
            .collect(),
        "2552" => vec![vec![("/transaction", json!("local_stock_exchange"))]],
        "1601FQ" => vec![vec![
            ("/any_tax_withheld", json!(true)),
            ("/category", json!("private")),
            ("/tax_relief", json!("special_rate")),
        ]],
        "1702MX" => vec![vec![("/incorporation_date", json!("01/15/2010"))]],
        _ => Vec::new(),
    }
}

/// A tax code of the official list for each row of the schedule Check reads
/// the amounts of only then: the schedule, and what the code fills in.
fn official_atc(code: &str) -> Option<(&'static str, Vec<(&'static str, Value)>)> {
    let named = |atc: &str, description: &str| {
        vec![
            ("atc_code", json!(atc)),
            ("description", json!(description)),
        ]
    };
    match code {
        "2553" => Some(("/schedule", named("OT010", "PAGCOR"))),
        "2000" => Some((
            "/schedule1",
            named("DS101", "ORIGINAL ISSUE OF SHARES OF STOCKS"),
        )),
        "1601EQ" => Some(("/schedule", vec![("atc_code", json!("WI100"))])),
        "1601FQ" => Some((
            "/schedule",
            vec![("atc_code", json!("WI226")), ("popup_index", json!(0))],
        )),
        _ => None,
    }
}

/// The states a box is tried in: both drafts, both amended, and both with
/// each set of [`openings`] answered.
fn states_of(kind: AgentFormKind) -> Vec<Value> {
    let code = kind.form_code();
    let mut states = drafts_of(kind);
    let amended = vec![("/is_amended", json!(true))];
    let has_amended = states[0].pointer("/is_amended").is_some();
    for answers in openings(code)
        .into_iter()
        .chain(has_amended.then_some(amended))
    {
        for mut draft in drafts_of(kind) {
            for (path, value) in &answers {
                *draft
                    .pointer_mut(path)
                    .unwrap_or_else(|| panic!("{code}: no {path}")) = value.clone();
            }
            agent::validate(kind, &mut draft)
                .unwrap_or_else(|error| panic!("{code} {answers:?}: {error}"));
            states.push(draft);
        }
    }
    states
}

/// `draft` with 5 typed in `key` and, when it is a box of a row, the row's
/// blank boxes filled in as the first row that has them does. A closed box
/// stays as Check leaves it.
fn typed_5(kind: AgentFormKind, draft: &Value, key: &str, path: &str) -> Value {
    let mut draft = draft.clone();
    let parts: Vec<&str> = path.split('/').collect();
    if let Some(at) = parts.iter().rposition(|part| part.parse::<usize>().is_ok()) {
        let rows = parts[..at].join("/");
        let row = format!("{rows}/{}/", parts[at]);
        for (other, bound) in &kind.definition().bindings {
            let Binding::Text { path, date, .. } = &bound.binding else {
                continue;
            };
            let Some(field) = path.strip_prefix(&row) else {
                continue;
            };
            let blank = |value: &Value| value.as_str().is_none_or(|text| text.trim().is_empty());
            if draft.pointer(path).is_some_and(|value| !blank(value)) {
                continue;
            }
            let as_in_another_row = (0..10)
                .filter_map(|n| draft.pointer(&format!("{rows}/{n}/{field}")))
                .find(|value| !blank(value))
                .cloned();
            let value = as_in_another_row
                .unwrap_or_else(|| json!(if date.is_some() { "01/15/2025" } else { "1" }));
            // A box this return closes stays blank.
            let _ = agent::fill_as_user(kind, &mut draft, other, &value);
        }
    }
    let _ = agent::fill_as_user(kind, &mut draft, key, &json!("5"));
    if let Some((schedule, atc)) = official_atc(kind.form_code()) {
        let rows = draft.pointer_mut(schedule).and_then(Value::as_array_mut);
        for row in rows.into_iter().flatten() {
            for (field, value) in &atc {
                row[*field] = value.clone();
            }
        }
    }
    draft
}

/// Every form's Check refuses -5 in every amount the official page takes no
/// minus in, wherever the return keeps it: the -5 is put in the draft, as a
/// saved return would hold it, and the same return with 5 there does not get
/// that refusal. A form that files such a box as 0, as its official page
/// does, has nothing to refuse.
#[test]
fn check_refuses_a_negative_where_the_official_page_takes_no_minus() {
    setup();
    let (mut boxes, mut refused) = (0, 0);
    let (mut passed, mut zeroed, mut misplaced) = (Vec::new(), Vec::new(), Vec::new());
    for kind in AgentFormKind::all() {
        let code = kind.form_code();
        let typed = boxes_without_a_minus(kind);
        if typed.is_empty() {
            continue;
        }
        let states = states_of(kind);
        for (key, path) in &typed {
            boxes += 1;
            let (mut kept, mut let_through) = (false, None);
            for state in &states {
                let mut draft = typed_5(kind, state, key, path);
                let mut plain = draft.clone();
                let plain = agent::validate(kind, &mut plain)
                    .unwrap_or_else(|error| panic!("{code} {key} = 5: {error}"));
                let Some(amount) = draft.pointer_mut(path) else {
                    continue;
                };
                *amount = match &*amount {
                    Value::String(_) => json!("-5"),
                    Value::Number(n) if !n.is_f64() => json!(-5),
                    _ => json!(-5.0),
                };
                let errors = agent::validate(kind, &mut draft)
                    .unwrap_or_else(|error| panic!("{code} {key} = -5: {error}"));
                if !holds_a_negative(&draft, path) {
                    continue;
                }
                kept = true;
                let about_the_amount: Vec<_> = errors
                    .iter()
                    .filter(|error| {
                        let message = error.1.to_lowercase();
                        !plain.contains(error)
                            && REFUSES_THE_AMOUNT
                                .iter()
                                .any(|words| message.contains(words))
                    })
                    .collect();
                // A line that names the item sits under its box.
                for (field, message) in &about_the_amount {
                    if message.starts_with("Enter a non-negative amount on ")
                        && !agent::error_keys(kind, field).contains(key)
                    {
                        misplaced.push(format!("{code}: {key} ({path}) {field}"));
                    }
                }
                if about_the_amount.is_empty() {
                    let new: Vec<_> = errors.into_iter().filter(|e| !plain.contains(e)).collect();
                    let_through = Some(format!("{code}: {key} ({path}) {new:?}"));
                }
            }
            match let_through {
                Some(line) => passed.push(line),
                None if kept => refused += 1,
                None => zeroed.push(format!("{code}: {key} ({path})")),
            }
        }
    }
    eprintln!(
        "{boxes} boxes, {refused} refused, {} filed as 0:\n{}",
        zeroed.len(),
        zeroed.join("\n")
    );
    assert!(
        passed.is_empty(),
        "Check says nothing about a negative in {} boxes:\n{}",
        passed.len(),
        passed.join("\n")
    );
    assert!(misplaced.is_empty(), "{}", misplaced.join("\n"));
    assert!(
        boxes > 2900 && refused > 2600,
        "{boxes} boxes, {refused} refused"
    );
}

/// The page draws `n` on exactly the amounts the official page takes no
/// minus in, and every key of the `minus` list is a number box of its form.
#[test]
fn an_amount_is_drawn_without_a_minus_as_its_official_box() {
    let (mut without, mut with) = (0, 0);
    let mut wrong = Vec::new();
    for kind in AgentFormKind::all() {
        let code = kind.form_code();
        let form = schema_entry(code).unwrap();
        let items = form["parts"]
            .as_array()
            .into_iter()
            .flatten()
            .flat_map(|part| part["items"].as_array().into_iter().flatten());
        let mut drawn = Vec::new();
        for item in items {
            for field in item["f"].as_array().into_iter().flatten() {
                drawn.push((field["k"].clone(), field["t"].clone(), field["n"].clone()));
            }
            for row in item["keys"].as_array().into_iter().flatten() {
                for (c, key) in row.as_array().into_iter().flatten().enumerate() {
                    let col = &item["cols"][c];
                    drawn.push((key.clone(), col["t"].clone(), col["n"].clone()));
                }
            }
        }
        for (key, t, n) in drawn {
            let Some(key) = key.as_str() else {
                continue;
            };
            let amount = matches!(t.as_str(), Some("money" | "num"));
            let ours = n.as_bool().unwrap_or(false);
            match official_entry::takes_minus(code, key) {
                Some(takes) if amount => {
                    if takes {
                        with += 1;
                    } else {
                        without += 1;
                    }
                    if ours == takes {
                        wrong.push(format!("{code}: {key} (n: {ours}, official: {takes})"));
                    }
                }
                _ if ours && !amount => wrong.push(format!("{code}: {key} is no amount")),
                _ => {}
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    assert!(
        without > 2900 && with > 200,
        "{without} without, {with} with"
    );
}
