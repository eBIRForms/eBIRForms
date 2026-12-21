//! A minus in an amount the official page takes none in
//! (`forms/official-entry-kinds.json`, `minus`): its keys let none in
//! (`wholenumber`, `numbersonly`), or leaving the box makes it 0
//! (`setToZeroIfEmpty`, `checkNumValue`). The page draws such a box with
//! `n`, so none is typed or pasted there, and Check refuses a negative that
//! is in the draft some other way.

use super::*;

/// Words a refusal of a negative amount uses on every form.
const REFUSES_A_MINUS: [&str; 7] = [
    "negative",
    "zero or greater",
    "digits only",
    "whole pesos",
    "whole numbers",
    "whole number",
    "in pesos and centavos",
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

/// Check's errors with `typed` in `key`, and the draft Check leaves; `None`
/// when the box does not take it.
fn checked_with(
    kind: AgentFormKind,
    draft: &Value,
    key: &str,
    typed: &str,
) -> Option<(Vec<(String, String)>, Value)> {
    let mut draft = draft.clone();
    agent::fill_as_user(kind, &mut draft, key, &json!(typed)).ok()?;
    let errors = agent::validate(kind, &mut draft)
        .unwrap_or_else(|error| panic!("{} {key} = {typed}: {error}", kind.form_code()));
    Some((errors, draft))
}

/// Every form's Check refuses -5 in every amount the official page takes no
/// minus in, in words about the minus, where the return keeps it. The same
/// return with 5 in that box does not get that refusal.
#[test]
fn check_refuses_a_negative_where_the_official_page_takes_no_minus() {
    setup();
    let (mut boxes, mut refused) = (0, 0);
    let (mut passed, mut never_held) = (Vec::new(), Vec::new());
    for kind in AgentFormKind::all() {
        let code = kind.form_code();
        let typed = boxes_without_a_minus(kind);
        if typed.is_empty() {
            continue;
        }
        let drafts = drafts_of(kind);
        for (key, path) in &typed {
            boxes += 1;
            let (mut held, mut let_through) = (false, false);
            for draft in &drafts {
                let Some((errors, left)) = checked_with(kind, draft, key, "-5") else {
                    continue;
                };
                // A box another answer closes is cleared: nothing to refuse.
                if !holds_a_negative(&left, path) {
                    continue;
                }
                held = true;
                let about_a_minus: Vec<_> = errors
                    .into_iter()
                    .filter(|(_, message)| {
                        let message = message.to_lowercase();
                        REFUSES_A_MINUS.iter().any(|words| message.contains(words))
                    })
                    .collect();
                let plain = checked_with(kind, draft, key, "5").map_or(Vec::new(), |(e, _)| e);
                if about_a_minus.iter().all(|error| plain.contains(error)) {
                    let_through = true;
                }
            }
            if let_through {
                passed.push(format!("{code}: {key} ({path})"));
            } else if held {
                refused += 1;
            } else {
                never_held.push(format!("{code}: {key} ({path})"));
            }
        }
    }
    eprintln!(
        "{boxes} boxes, {refused} refused, {} never held a negative:\n{}",
        never_held.len(),
        never_held.join("\n")
    );
    assert!(
        passed.is_empty(),
        "Check says nothing about a negative in {} boxes:\n{}",
        passed.len(),
        passed.join("\n")
    );
    assert!(boxes > 3000, "{boxes} boxes");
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
        without > 3000 && with > 200,
        "{without} without, {with} with"
    );
}
