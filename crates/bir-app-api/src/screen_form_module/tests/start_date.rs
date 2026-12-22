//! Every way of starting a return gives it its own period: what New return
//! asks on all 44 forms, and the date a return without one takes in item 1.

use super::*;

/// The periods New return offers a form it asks nothing about.
fn offered(code: &str) -> Vec<i64> {
    match schema_entry(code).unwrap()["freq"].as_str().unwrap() {
        "Monthly" => vec![1, 12],
        "Quarterly" => vec![1, 4],
        "Annual" => vec![0],
        _ => vec![1],
    }
}

/// The answers New return sends for a form's `asks`: two of them, two
/// different returns.
fn answers(what: &str) -> [Value; 2] {
    match what {
        "date" => [json!({"date": "03/15/2026"}), json!({"date": "05/02/2026"})],
        "month" => [
            json!({"year": YEAR, "month": 3}),
            json!({"year": YEAR, "month": 5}),
        ],
        "quarter" => [
            json!({"year": YEAR, "quarter": 1}),
            json!({"year": YEAR, "quarter": 2}),
        ],
        other => panic!("no answer for `{other}`"),
    }
}

fn index_asks() -> Vec<(String, Value)> {
    call("screen_forms_index", vec![])
        .expect("index")
        .as_array()
        .unwrap()
        .iter()
        .map(|row| (row["c"].as_str().unwrap().to_string(), row["asks"].clone()))
        .collect()
}

/// The form's period boxes, as the page shows them.
fn period_boxes(code: &str, opened: &Value) -> Vec<(String, PeriodPart, String)> {
    sample_period_parts(kind_of(code).unwrap())
        .into_iter()
        .map(|(key, part)| {
            let shown = opened["values"][&key].as_str().unwrap_or_default();
            (key.clone(), part, shown.trim().to_string())
        })
        .collect()
}

/// All 44 forms, opened every way: no box of a return's own period is ever
/// both blank and locked. A period New return offers fills it; a return
/// opened without its answer leaves the box open to type in.
#[test]
fn no_form_opens_with_its_own_period_blank_and_locked() {
    setup();
    let asks = index_asks();
    assert_eq!(asks.len(), 44);
    let mut stuck = Vec::new();
    for (code, _) in &asks {
        for period in offered(code) {
            let opened = open(code, period);
            for (key, _, shown) in period_boxes(code, &opened) {
                if shown.is_empty() && opened["locks"][&key].is_string() {
                    stuck.push(format!("{code} period {period}: {key}"));
                }
            }
        }
    }
    assert!(stuck.is_empty(), "{stuck:#?}");
}

/// New return asks for a day exactly where the page would lock one the filer
/// never gave, or where each day is a return of its own.
#[test]
fn new_return_asks_for_every_date_that_names_a_return() {
    setup();
    for (code, asks) in index_asks() {
        let kind = kind_of(&code).unwrap();
        let locks = agent::locks(
            kind,
            &agent::FromProfile {
                draft: open(&code, offered(&code)[0])["draft"].clone(),
                values: Default::default(),
            },
        );
        let names_the_return = sample_period_parts(kind).iter().any(|(key, part)| {
            matches!(part, PeriodPart::Day | PeriodPart::Date)
                && locks.get(key) == Some(&json!(agent::Lock::Identity.reason()))
        });
        let by_date = names_the_return
            || (NUMBERED_FORMS.contains(&code.as_str())
                && !["0605", "1707A", "2307"].contains(&code.as_str()));
        assert_eq!(asks["what"] == "date", by_date, "{code}: {asks}");
    }
}

/// Each answer starts a return for exactly that period; the same answer
/// opens the saved one, another answer another return.
#[test]
fn each_answer_starts_its_own_return_and_finds_it_again() {
    for (code, asks) in index_asks() {
        let Some(what) = asks["what"].as_str().filter(|what| *what != "form") else {
            continue;
        };
        setup();
        let mut ids = BTreeSet::new();
        for answer in answers(what) {
            let started = sample_period(TIN, &code, answer.clone());
            assert_eq!(started["complete"], true, "{code} {answer}");
            assert_eq!(started["existing"], Value::Null, "{code} {answer}");
            let sample = &started["sample"];
            assert_eq!(sample["period_set"], true, "{code} {answer}");
            for (key, part, shown) in period_boxes(&code, sample) {
                assert!(!shown.is_empty(), "{code} {answer}: {key} ({part:?})");
            }
            let saved = save(&code, &sample["draft"]);
            assert_eq!(saved["saved"], true, "{code} {answer}: {saved}");
            assert!(ids.insert(saved["id"].as_i64().unwrap()), "{code}");
            let again = sample_period(TIN, &code, answer.clone());
            assert!(again["existing"].is_object(), "{code} {answer}: {again}");
            let opened = open_from(&code, &again["opens"]);
            assert_eq!(opened["draft"]["id"], saved["id"], "{code} {answer}");
        }
    }
}

/// An answer that is not a whole day starts nothing.
#[test]
fn a_date_that_is_no_day_starts_nothing() {
    setup();
    for date in ["", "03/2026", "13/01/2026", "tomorrow"] {
        let answer = sample_period(TIN, "2552", json!({ "date": date }));
        assert_eq!(answer, json!({"complete": false}), "{date}");
    }
}

/// Item 1 as the page sends it for a day.
fn item_1(code: &str, [month, day, year]: [&str; 3]) -> Value {
    let boxes = sample_period_parts(kind_of(code).unwrap())
        .into_iter()
        .map(|(key, part)| {
            let text = match part {
                PeriodPart::Month => month.to_string(),
                PeriodPart::Day => day.to_string(),
                PeriodPart::Year => year.to_string(),
                PeriodPart::Date => format!("{month}/{day}/{year}"),
                other => panic!("{code}: {other:?}"),
            };
            (key, Value::from(text))
        });
    Value::Object(boxes.collect())
}

/// A Draft saved without its date takes it in item 1 and stays one return:
/// the same row, now that day's.
#[test]
fn a_return_saved_without_its_date_takes_it_in_item_1() {
    for code in ["2552", "2000OT", "2200AN", "2200S"] {
        setup();
        let undated = save(code, &open(code, 3)["draft"]);
        let opened = open_from(
            code,
            &json!({"year": YEAR, "period": 3, "key": undated["stored_period"]}),
        );
        let date = item_1(code, ["03", "15", "2026"]);
        for key in date.as_object().unwrap().keys() {
            assert_eq!(opened["locks"][key], Value::Null, "{code} {key} is open");
        }
        let dated = fill(code, &opened["draft"], date.clone());
        assert_eq!(dated["rejected"], json!({}), "{code}");
        for key in date.as_object().unwrap().keys() {
            assert!(dated["relocks"][key].is_string(), "{code} {key} shuts");
        }
        let saved = save(code, &dated["draft"]);
        assert_eq!(saved["id"], undated["id"], "{code}: one return");
        assert_eq!(saved["stored_period"], 315, "{code}");
        let again = sample_period(TIN, code, json!({"date": "03/15/2026"}));
        let opened = open_from(code, &again["opens"]);
        assert_eq!(opened["draft"]["id"], undated["id"], "{code}");
        for (key, _, shown) in period_boxes(code, &opened) {
            assert!(!shown.is_empty(), "{code} {key}");
            assert!(opened["locks"][&key].is_string(), "{code} {key} is set");
        }
    }
}

/// The dates item 1 refuses, each with its reason, and nothing written.
#[test]
fn item_1_refuses_no_day_another_year_and_a_day_already_saved() {
    for code in ["2552", "2000OT"] {
        setup();
        let taken = sample_period(TIN, code, json!({"date": "03/15/2026"}));
        save(code, &taken["sample"]["draft"]);
        let undated = open(code, 1)["draft"].clone();
        let undated = if undated["id"].is_null() {
            undated
        } else {
            // 2000OT opens this year's latest Draft: build one with no date.
            let kind = kind_of(code).unwrap();
            with_database(|db| {
                let profile = db.get_profile_for_year(TIN, 2026).unwrap().unwrap();
                load_draft(db, kind, &profile, 2026, 1, true, None).map_err(HostError::new)
            })
            .unwrap()
        };
        for (date, why) in [
            (["02", "31", "2026"], rows_as_needed::DATE_ERROR.to_string()),
            (
                ["03", "15", "2025"],
                "This return is for 2026. Start a return for another year with New return.".into(),
            ),
            (
                ["03", "15", "2026"],
                format!(
                    "A {code} return for 03/15/2026 is already saved. Open that one, or type another date."
                ),
            ),
        ] {
            let edits = item_1(code, date);
            let answer = fill(code, &undated, edits.clone());
            let rejected = answer["rejected"].as_object().unwrap();
            let first = &period_boxes(code, &answer)[0].0;
            assert_eq!(rejected.len(), 1, "{code} {date:?}: one message");
            assert_eq!(rejected[first], json!(why), "{code} {date:?}");
            for key in edits.as_object().unwrap().keys() {
                assert_eq!(answer["relocks"][key], Value::Null, "{code} {key}");
            }
            for (key, _, shown) in period_boxes(code, &answer) {
                let before = values_json(kind_of(code).unwrap(), &undated).unwrap();
                assert_eq!(json!(shown), before[&key], "{code} {date:?}: {key} is kept");
            }
        }
    }
}
