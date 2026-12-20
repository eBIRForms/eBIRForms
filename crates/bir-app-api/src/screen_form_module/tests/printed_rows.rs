//! A schedule row the return does not hold prints nothing, on every form
//! whose schedules grow row by row; the filed XML keeps the official
//! layout's rows as the official program sends them.

use super::*;

/// A period each form opens for.
fn period_of(code: &str) -> i64 {
    match bir_core::forms::find_form(code).map(|form| form.frequency.clone()) {
        Some(FilingFrequency::Monthly) => 6,
        Some(FilingFrequency::Quarterly) => 2,
        Some(FilingFrequency::OpenEnded) => 1,
        Some(FilingFrequency::Annual) | None => 0,
    }
}

/// The page's own empty box (`schema.ts` `emptyCell`): nothing typed, an
/// unticked choice, a dropdown on its placeholder or a zero amount.
fn empty_on_page(value: &str, kind: &str) -> bool {
    let value = value.trim();
    if value.is_empty() || value == "0" || value.starts_with("catalog:") {
        return true;
    }
    match kind {
        "money" | "num" | "pct" | "int" => value
            .chars()
            .filter(|c| !matches!(c, ',' | '₱' | '%') && !c.is_whitespace())
            .all(|c| matches!(c, '0' | '.' | '-' | '+')),
        "chk" | "radio" => !matches!(value, "true" | "1" | "Y"),
        _ => false,
    }
}

/// Every row of every growing table of `form` (no preprinted row captions):
/// its keys and its columns' types.
fn growing_rows(form: &Value) -> Vec<(String, Vec<(String, String)>)> {
    let mut rows = Vec::new();
    for item in form["parts"]
        .as_array()
        .into_iter()
        .flatten()
        .flat_map(|part| part["items"].as_array().into_iter().flatten())
    {
        let (Some(keys), None) = (item["keys"].as_array(), item.get("row_labels")) else {
            continue;
        };
        let cols = item["cols"].as_array().cloned().unwrap_or_default();
        for (r, row) in keys.iter().enumerate() {
            let cells = row
                .as_array()
                .into_iter()
                .flatten()
                .enumerate()
                .filter_map(|(c, key)| {
                    let kind = cols
                        .get(c)
                        .and_then(|col| col["t"].as_str())
                        .unwrap_or("text");
                    Some((key.as_str()?.to_string(), kind.to_string()))
                })
                .collect();
            rows.push((
                format!("{} row {}", item["l"].as_str().unwrap_or("?"), r + 1),
                cells,
            ));
        }
    }
    rows
}

/// The editor fields a print-key join names: a key, a list of keys, or `{k, when}` entries.
fn join_fields(join: &Value) -> Vec<String> {
    let entries: Vec<&Value> = match join {
        Value::Array(entries) => entries.iter().collect(),
        other => vec![other],
    };
    entries
        .into_iter()
        .filter_map(|entry| {
            entry
                .as_str()
                .or_else(|| entry["k"].as_str())
                .map(str::to_string)
        })
        .collect()
}

#[test]
fn an_empty_return_prints_no_box_of_a_schedule_row_it_does_not_hold() {
    setup();
    let (mut forms, mut rows_checked, mut failures) = (0, 0, Vec::new());
    for kind in AgentFormKind::all() {
        let code = kind.form_code();
        let Some(form) = schema_entry(code) else {
            continue;
        };
        let rows = growing_rows(form);
        if rows.is_empty() {
            continue;
        }
        forms += 1;
        let print_keys = print_keys::print_keys(code);
        let opened = open(code, period_of(code));
        let printed = with_database(|db| print_map(db, kind, &opened["draft"]))
            .unwrap_or_else(|error| panic!("{code} prints: {error:?}"))
            .0;
        for (label, cells) in rows {
            let held = cells.iter().any(|(key, kind)| {
                kind != "hidden"
                    && !empty_on_page(opened["values"][key].as_str().unwrap_or_default(), kind)
            });
            if held {
                continue;
            }
            rows_checked += 1;
            // The row's own boxes, and the boxes printed from them alone (derived:sched1_atc1 from row 1's ATC).
            let own: BTreeSet<&str> = cells.iter().map(|(key, _)| key.as_str()).collect();
            let derived = print_keys.iter().filter_map(|(printed_key, join)| {
                let fields = join_fields(join);
                (!fields.is_empty() && fields.iter().all(|field| own.contains(field.as_str())))
                    .then_some(printed_key.as_str())
            });
            for key in own.iter().copied().chain(derived) {
                if let Some(value) = printed.get(key).filter(|value| !value.trim().is_empty()) {
                    failures.push(format!("{code} {label}: {key} prints {value:?}"));
                }
            }
        }
    }
    assert!(forms >= 30, "forms with growing schedules: {forms}");
    assert!(rows_checked >= 300, "rows not held: {rows_checked}");
    assert!(
        failures.is_empty(),
        "{} boxes of rows not added print on {} forms:\n{}",
        failures.len(),
        failures
            .iter()
            .filter_map(|f| f.split(' ').next())
            .collect::<BTreeSet<_>>()
            .len(),
        failures.join("\n")
    );
}

#[test]
fn the_1602q_sample_prints_schedules_2_and_3_line_2_blank_and_files_the_official_row() {
    setup();
    let fixture: Value = serde_json::from_str(include_str!(
        "../../../tests/v2-print-input/1602Q-2025Q3.print-input.json"
    ))
    .expect("the 1602Q sample");
    let kind = kind_of("1602Q").unwrap();
    let printed = with_database(|db| print_map(db, kind, &fixture["draft"]))
        .expect("1602Q prints")
        .0;
    for (key, value) in [
        ("frm1602Q:txtSched2TreatyCode1", "US"),
        ("frm1602Q:txtSched2ATC1", "WC161"),
        ("frm1602Q:txtSched2Interest1", "30,000.00"),
        ("frm1602Q:txtSched3IPA1", "PEZA"),
        ("frm1602Q:txtSched3TotInterest1", "5,000.00"),
    ] {
        assert_eq!(printed.get(key).map(String::as_str), Some(value), "{key}");
    }
    for key in [
        "frm1602Q:txtSched2TreatyCode2",
        "frm1602Q:txtSched2ATC2",
        "frm1602Q:txtSched2Interest2",
        "frm1602Q:txtSched2TaxRate2",
        "frm1602Q:txtSched2TaxesWithheld2",
        "frm1602Q:txtSched3IPA2",
        "frm1602Q:txtSched3TotInterest2",
        "frm1602Q:txtSched3TaxRate2",
        "frm1602Q:txtSched3TaxWithheld2",
    ] {
        assert_eq!(
            printed.get(key).map(String::as_str).unwrap_or(""),
            "",
            "{key} prints"
        );
    }
    // The filed XML keeps row 2 as the official program sends it.
    let filed = agent::field_map(kind, &fixture["draft"]).expect("1602Q field map");
    assert_eq!(filed["frm1602Q:txtSched2Interest2"], "0.00");
    assert_eq!(filed["frm1602Q:txtSched3TaxWithheld2"], "0.00");
}

/// Rewrites what the print chain builds into the committed print-input
/// fixtures (`tests/v2-print-input` `print_map_fields`, and the blank
/// corpus's `print_map_fields`, `print_zero_default_keys` and
/// `print_state` apart from its revision),
/// key order and layout kept. Run it after a change to what prints, then
/// read the diff: `v2_print_input_identity` and
/// `blank_print_input_fixtures_match_production_print_state` hold them to it.
#[test]
#[ignore = "rewrites the print-input fixtures: cargo test -p bir-app-api write_print_input_fixtures -- --ignored"]
fn write_print_input_fixtures() {
    use_ephemeral_database();
    let manifest = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    for (dir, blank) in [
        (manifest.join("tests/v2-print-input"), false),
        (
            manifest.join("../../scripts/fidelity_gate/blank-print-input"),
            true,
        ),
    ] {
        let mut paths: Vec<_> = std::fs::read_dir(&dir)
            .unwrap_or_else(|error| panic!("read {}: {error}", dir.display()))
            .map(|entry| entry.expect("fixture entry").path())
            .filter(|path| {
                path.extension()
                    .is_some_and(|extension| extension == "json")
            })
            .collect();
        paths.sort();
        for path in paths {
            let mut fixture: Value =
                serde_json::from_str(&std::fs::read_to_string(&path).expect("fixture"))
                    .expect("fixture JSON");
            let stem = fixture["stem"].as_str().expect("fixture stem").to_string();
            let form_code = fixture["form_code"]
                .as_str()
                .expect("fixture form code")
                .to_string();
            let printed = screen_form_print(&args(vec![
                form_code.into(),
                json(fixture["draft"].clone()),
            ]))
            .unwrap_or_else(|error| panic!("{stem}: screen_form_print: {error}"));
            let preview_key = printed
                .get("preview_key")
                .and_then(HostValue::as_str)
                .unwrap_or_else(|| panic!("{stem}: preview key"));
            let state = crate::hooks::default_print_preview_state(preview_key)
                .unwrap_or_else(|| panic!("{stem}: the preview hook received no print state"));
            // Keys keep the order the fixture already has; a key the chain no longer prints goes.
            let fields = state.print_map();
            let mut map = Map::new();
            for key in fixture["print_map_fields"]
                .as_object()
                .into_iter()
                .flatten()
                .map(|(key, _)| key)
            {
                if let Some(value) = fields.get(key) {
                    map.insert(key.clone(), json!(value));
                }
            }
            for (key, value) in fields {
                map.entry(key.clone()).or_insert_with(|| json!(value));
            }
            // A zero default in a row the return does not hold no longer prints.
            if let Some(keys) = fixture["print_zero_default_keys"].as_array().cloned() {
                fixture["print_zero_default_keys"] = Value::Array(
                    keys.into_iter()
                        .filter(|key| {
                            key.as_str()
                                .and_then(|key| map.get(key))
                                .is_some_and(|value| value != "")
                        })
                        .collect(),
                );
            }
            fixture["print_map_fields"] = Value::Object(map);
            if blank {
                let mut actual = serde_json::to_value(&state).expect("print state serializes");
                actual["revision"] = fixture["print_state"]["revision"].clone();
                let mut kept = Map::new();
                let actual = actual.as_object().expect("print state object");
                for (key, value) in fixture["print_state"]
                    .as_object()
                    .expect("fixture print state")
                {
                    kept.insert(
                        key.clone(),
                        actual.get(key).cloned().unwrap_or_else(|| value.clone()),
                    );
                }
                if let Some(old) = kept.get("print_map").cloned() {
                    let mut ordered = Map::new();
                    let new = actual["print_map"].as_object().expect("print map object");
                    for key in old.as_object().into_iter().flatten().map(|(key, _)| key) {
                        if let Some(value) = new.get(key) {
                            ordered.insert(key.clone(), value.clone());
                        }
                    }
                    for (key, value) in new {
                        ordered.entry(key.clone()).or_insert_with(|| value.clone());
                    }
                    kept.insert("print_map".into(), Value::Object(ordered));
                }
                fixture["print_state"] = Value::Object(kept);
            }
            std::fs::write(
                &path,
                serde_json::to_string_pretty(&fixture).expect("fixture JSON"),
            )
            .unwrap_or_else(|error| panic!("write {}: {error}", path.display()));
        }
    }
}
