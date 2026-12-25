//! Every way of starting a return gives it its own period: what New return
//! asks on all 44 forms, and the date a return without one takes in item 1.

use super::*;
use crate::screen_form_module::start_date as item_1_rules;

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
    for date in [
        "",
        "03/2026",
        "13/01/2026",
        "02/31/2026",
        "02/29/2026",
        "tomorrow",
    ] {
        let answer = sample_period(TIN, "2552", json!({ "date": date }));
        assert_eq!(answer, json!({"complete": false}), "{date}");
    }
}

fn tomorrow() -> chrono::NaiveDate {
    chrono::Local::now().date_naive() + chrono::Days::new(1)
}

/// The forms each say which dates their item 1 takes; New return starts
/// nothing on another, and answers with the form's own words.
#[test]
fn new_return_starts_nothing_on_a_date_the_form_refuses() {
    setup();
    let dated: Vec<String> = index_asks()
        .into_iter()
        .filter(|(_, asks)| asks["what"] == "date")
        .map(|(code, _)| code)
        .collect();
    let future = tomorrow().format("%m/%d/%Y").to_string();
    for code in dated
        .iter()
        .filter(|code| !TAKES_A_FUTURE_DAY.contains(&code.as_str()))
    {
        let answer = sample_period(TIN, code, json!({ "date": future }));
        let why = answer["refused"].as_str().unwrap_or_default();
        assert!(!why.is_empty(), "{code}: {answer}");
        assert_eq!(answer["complete"], false, "{code}");
        assert_eq!(answer["sample"], Value::Null, "{code}");
    }
    for code in ["2552", "1707"] {
        let answer = sample_period(TIN, code, json!({"date": "03/15/2017"}));
        let refused = answer["refused"].as_str().unwrap_or_default();
        assert!(refused.contains("not earlier than"), "{code}: {answer}");
    }
}

/// The date forms whose own check takes a day after today: the BIR's page has
/// that rule switched off.
const TAKES_A_FUTURE_DAY: [&str; 2] = ["1606", "1706"];

/// What a form's own item 1 check refuses, item 1 refuses as it is typed,
/// in the form's words, and the return keeps the date it had.
#[test]
fn item_1_refuses_a_date_the_form_refuses() {
    for code in DATED {
        setup();
        let kind = kind_of(code).unwrap();
        let day = tomorrow();
        let [month, date, year] = ["%m", "%d", "%Y"].map(|part| day.format(part).to_string());
        let year_of = u16::try_from(chrono::Datelike::year(&day)).unwrap();
        let draft = with_database(|db| {
            let profile = db.get_profile_for_year(TIN, year_of).unwrap().unwrap();
            load_draft(db, kind, &profile, year_of, 1, true, None).map_err(HostError::new)
        })
        .unwrap();
        let answer = fill(code, &draft, item_1(code, [&month, &date, &year]));
        let rejected = answer["rejected"].as_object().unwrap();
        assert_eq!(rejected.len(), 1, "{code}: one message: {rejected:?}");
        let parts = sample_period_parts(kind);
        let mut later = draft.clone();
        write_typed_period(
            kind,
            &parts,
            &TypedPeriod {
                year: Some(year_of),
                month: month.parse().ok(),
                day: date.parse().ok(),
                ..TypedPeriod::default()
            },
            &mut later,
        )
        .unwrap();
        let own = item_1_rules::date_refusal(kind, &parts, &later).unwrap();
        assert_eq!(rejected.values().next(), Some(&json!(own)), "{code}");
        for (key, _, shown) in period_boxes(code, &answer) {
            let before = values_json(kind, &draft).unwrap();
            assert_eq!(json!(shown), before[&key], "{code}: {key} is kept");
        }
    }
    // An older draft: 2552 is for transactions from 2018.
    setup();
    let kind = kind_of("2552").unwrap();
    let old = with_database(|db| {
        let profile = db.get_profile_for_year(TIN, 2017).unwrap().unwrap();
        load_draft(db, kind, &profile, 2017, 1, true, None).map_err(HostError::new)
    })
    .unwrap();
    let answer = fill("2552", &old, item_1("2552", ["03", "15", "2017"]));
    let rejected = answer["rejected"].as_object().unwrap();
    let why = rejected.values().next().and_then(Value::as_str);
    assert!(why.is_some_and(|why| why.contains("2018")), "{rejected:?}");
}

/// The forms item 1's date names, one return a day.
const DATED: [&str; 5] = ["2552", "2000OT", "2200AN", "2200C", "2200S"];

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
/// the same row, now that day's. Another date moves it again, with every
/// answer it has; the save says what opens it now. Once it is queued its
/// date is set.
#[test]
fn a_return_takes_its_date_in_item_1_and_moves_with_it() {
    for code in DATED {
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
            assert_eq!(dated["relocks"][key], Value::Null, "{code} {key}");
        }
        let saved = save(code, &dated["draft"]);
        assert_eq!(saved["id"], undated["id"], "{code}: one return");
        assert_eq!(saved["stored_period"], 315, "{code}");
        assert_eq!(
            saved["opens"],
            json!({"year": YEAR, "period": 3, "key": 315}),
            "{code}"
        );
        let opened = open_from(code, &saved["opens"]);
        assert_eq!(opened["draft"]["id"], undated["id"], "{code}");

        // An answer beside the date, then the date put right in another month.
        let (note, text) = answer_of(code);
        let answered = fill(code, &opened["draft"], json!({ note: text }));
        assert_eq!(answered["rejected"], json!({}), "{code}");
        let kept = answered["values"][note].clone();
        let moved = fill(code, &answered["draft"], item_1(code, ["05", "02", "2026"]));
        assert_eq!(moved["rejected"], json!({}), "{code}");
        let saved = save(code, &moved["draft"]);
        assert_eq!(saved["id"], undated["id"], "{code}: still one return");
        assert_eq!(
            saved["opens"],
            json!({"year": YEAR, "period": 5, "key": 502}),
            "{code}"
        );
        let opened = open_from(code, &saved["opens"]);
        assert_eq!(opened["draft"]["id"], undated["id"], "{code}");
        assert_eq!(opened["values"][note], kept, "{code}: its answers stay");
        for (key, _, shown) in period_boxes(code, &opened) {
            assert!(!shown.is_empty(), "{code} {key}");
            assert_eq!(opened["locks"][&key], Value::Null, "{code} {key} is open");
        }
        // No return is left on the first day.
        let first = sample_period(TIN, code, json!({"date": "03/15/2026"}));
        assert_eq!(first["existing"], Value::Null, "{code}: {first}");
        // One part put right is a whole date again.
        let (day_box, day) = item_1(code, ["05", "09", "2026"])
            .as_object()
            .unwrap()
            .iter()
            .zip(sample_period_parts(kind_of(code).unwrap()))
            .map(|((key, value), _)| (key.clone(), value.clone()))
            .find(|(_, value)| value.as_str().is_some_and(|text| text.contains("09")))
            .unwrap();
        let ninth = fill(code, &opened["draft"], json!({ day_box: day }));
        assert_eq!(ninth["rejected"], json!({}), "{code}");
        assert_eq!(save(code, &ninth["draft"])["opens"]["key"], 509, "{code}");
        // Emptied, it is no date.
        let blank: Map<String, Value> = item_1(code, ["", "", ""])
            .as_object()
            .unwrap()
            .keys()
            .map(|key| (key.clone(), json!("")))
            .collect();
        let emptied = fill(code, &opened["draft"], Value::Object(blank));
        assert_eq!(emptied["rejected"].as_object().unwrap().len(), 1, "{code}");

        let mut queued = opened["draft"].clone();
        queued["status"] = json!("Queued");
        assert!(
            start_date_opens(kind_of(code).unwrap(), &queued).is_empty(),
            "{code}: a queued return's date is set"
        );
    }
}

/// A box the filer answers on each form, and an answer it takes.
fn answer_of(code: &str) -> (&'static str, &'static str) {
    match code {
        "2552" => ("frm2552:txtPg1I3NoOfSheets", "2"),
        "2000OT" => ("frm2000OT:txtSheets", "2"),
        "2200AN" => ("frm2200ANv2018:txtSheets", "2"),
        "2200C" => ("frm2200C:txtPg1I4NoSheets", "2"),
        "2200S" => ("frm2200S:txtSheets", "2"),
        other => panic!("{other}"),
    }
}

/// A return New return starts begins with the template's answer, else the
/// last return's, on the forms whose period is their own to name. The Form
/// library's blank sample takes neither.
#[test]
fn new_return_starts_with_the_templates_or_the_last_returns_answers() {
    for (code, key, first, second) in CARRIED_ANSWERS {
        setup();
        // One of 2000 or 2307 is started for its period; 0605 and 2307 ask
        // for it on the form.
        let start = |month: i64| {
            let sample = if code == "2000" {
                started_period(code, json!({"year": YEAR, "month": month}))["sample"].clone()
            } else {
                started(code)
            };
            assert!(sample["values"].is_object(), "{code}: {sample}");
            sample
        };
        let dated = |sample: &Value, month: i64| {
            if code == "2000" {
                return sample["draft"].clone();
            }
            let answer = started_period(code, own_period(code, month));
            assert_eq!(answer["complete"], true, "{code}: {answer}");
            answer["sample"]["draft"].clone()
        };
        let answered = |month: i64, text: &str| {
            let draft = dated(&start(month), month);
            let filled = fill(code, &draft, json!({ key: text }));
            assert_eq!(filled["rejected"], json!({}), "{code}");
            assert_eq!(filled["values"][key], text, "{code}");
            let saved = save(code, &filled["draft"]);
            assert_eq!(saved["saved"], true, "{code}: {saved}");
            saved["id"].as_i64().unwrap()
        };
        let pinned = answered(1, first);
        // The last return's, before there is a template.
        let next = start(2);
        assert_eq!(next["values"][key], first, "{code}");
        assert_eq!(next["kept"][key], "last", "{code}");
        call("create_template_from_return", vec![pinned.into()]).unwrap();
        answered(2, second);
        // The template's wins over the last return's, and stays with the
        // period typed on the form.
        let next = start(3);
        assert_eq!(next["values"][key], first, "{code}");
        assert_eq!(next["kept"][key], "template", "{code}");
        assert!(
            !next["blank"]
                .as_array()
                .is_some_and(|blank| blank.contains(&json!(key))),
            "{code}: shown"
        );
        let on_its_day = dated(&next, 3);
        let saved = save(code, &on_its_day);
        assert_eq!(saved["saved"], true, "{code}: {saved}");
        let opened = open_from(code, &saved["opens"]);
        assert_eq!(opened["values"][key], first, "{code}");
        assert_eq!(opened["kept"][key], "template", "{code}");
        // The profile's own boxes stay the profile's.
        let library = sample(code);
        for (box_key, lock) in opened["locks"].as_object().unwrap() {
            if lock == &json!(agent::Lock::Profile.reason()) {
                assert_eq!(
                    next["values"][box_key], library["values"][box_key],
                    "{code}"
                );
            }
        }
        // The Form library's sample is blank.
        assert_ne!(library["values"][key], first, "{code}");
        assert_ne!(library["values"][key], second, "{code}");
        let typed = sample_period(TIN, code, own_period(code, 4));
        assert_ne!(typed["sample"]["values"][key], first, "{code}");
        assert_ne!(typed["sample"]["values"][key], second, "{code}");
    }
}

/// A box that carries on each form New return starts as a sample, with two
/// answers it takes.
const CARRIED_ANSWERS: [(&str, &str, &str, &str); 3] = [
    ("0605", "frm0605:txtNoOfSheets", "2", "3"),
    ("2000", "frm2000:txtSheets", "2", "3"),
    ("2307", "frm2307:txtExpATC1", "WC010", "WC100"),
];

/// A return New return starts, before its period is typed.
fn started(code: &str) -> Value {
    call_async(
        "screen_form_sample",
        vec![TIN.into(), code.into(), true.into()],
    )
    .unwrap_or_else(|error| panic!("{code} starts: {error}"))
}

fn started_period(code: &str, parts: Value) -> Value {
    call_async(
        "screen_form_sample_period",
        vec![TIN.into(), code.into(), json(parts), true.into()],
    )
    .unwrap_or_else(|error| panic!("{code} starts for its period: {error}"))
}

/// The form's own period boxes for a month of the year, as its page sends
/// them.
fn own_period(code: &str, month: i64) -> Value {
    if code == "2000" {
        return json!({"year": YEAR, "month": month});
    }
    let kind = kind_of(code).unwrap();
    let period = TypedPeriod {
        year: Some(u16::try_from(YEAR).unwrap()),
        month: u8::try_from(month).ok(),
        year_end_month: Some(12),
        day: Some(15),
        quarter: u8::try_from((month - 1) / 3 + 1).ok(),
    };
    Value::Object(item_1_rules::boxes_of(
        code,
        &sample_period_parts(kind),
        &period,
    ))
}

/// The dates item 1 refuses, each with its reason, and nothing written.
#[test]
fn item_1_refuses_no_day_another_year_and_a_day_already_saved() {
    for code in ["2552", "2000OT", "2200C"] {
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

/// The boxes of item 1 that are open on `draft`.
pub(super) fn start_date_opens(kind: AgentFormKind, draft: &Value) -> Vec<String> {
    with_database(|db| Ok(item_1_rules::open_item_1(db, kind, draft))).unwrap()
}

/// An amended return is its filed version's day: item 1 stays shut while it
/// is amended and after it is saved.
#[test]
fn an_amended_return_keeps_its_filed_date() {
    for code in DATED {
        setup();
        let started = sample_period(TIN, code, json!({"date": "03/15/2026"}));
        let draft = started["sample"]["draft"].clone();
        let saved = save(code, &draft);
        let opened = open_from(code, &saved["opens"]);
        store_filed(code, &opened["draft"], "Submitted");
        let amended = call_async(
            "screen_form_amend",
            vec![
                TIN.into(),
                code.into(),
                YEAR.into(),
                3i64.into(),
                json(json!(315)),
            ],
        )
        .unwrap_or_else(|error| panic!("{code} amends: {error}"));
        let elsewhere = item_1(code, ["05", "02", "2026"]);
        let shut = |page: &Value, when: &str| {
            for key in elsewhere.as_object().unwrap().keys() {
                assert!(page["locks"][key].is_string(), "{code} {key} {when}");
            }
            let typed = fill(code, &page["draft"], elsewhere.clone());
            assert_eq!(
                typed["rejected"].as_object().unwrap().len(),
                elsewhere.as_object().unwrap().len(),
                "{code} {when}"
            );
        };
        shut(&amended, "while it is amended");
        let stored = save(code, &amended["draft"]);
        assert_eq!(stored["opens"], Value::Null, "{code}");
        let again = open_from(code, &json!({"year": YEAR, "period": 3, "key": 315}));
        assert!(again["filed_original"].is_object(), "{code}");
        shut(&again, "once saved");
    }
}

/// 1606 and 1706: a day that has a return offers it and one more. The second
/// is stored beside the first, whose day it has. The other forms with one
/// return per date offer only the stored one.
#[test]
fn a_second_return_for_one_day_starts_beside_the_first() {
    for code in ["1606", "1706"] {
        setup();
        let day = json!({"date": "03/15/2026"});
        let another = json!({"date": "03/15/2026", "another": true});
        let first = started_period(code, day.clone());
        let first = save(code, &first["sample"]["draft"]);
        assert_eq!(first["saved"], true, "{code}: {first}");

        let asked = started_period(code, day.clone());
        assert!(asked["sample"].is_null(), "{code}: {asked}");
        let actions = asked["existing"]["actions"].as_array().unwrap();
        assert!(actions.contains(&json!("another")), "{code}: {asked}");
        assert_eq!(asked["opens"]["key"], first["stored_period"], "{code}");

        let second = started_period(code, another);
        assert!(second["existing"].is_null(), "{code}: {second}");
        let draft = &second["sample"]["draft"];
        // What the page does between the start and the save keeps the answer.
        let filled = fill(
            code,
            draft,
            json!({ key_bound_to(code, "/tct_number"): "T-67890" }),
        );
        let second = save(code, &filled["draft"]);
        assert_eq!(second["saved"], true, "{code}: {second}");
        assert_ne!(second["id"], first["id"], "{code}");
        assert_ne!(second["stored_period"], first["stored_period"], "{code}");
        let opened = open_from(code, &second["opens"]);
        assert_eq!(opened["draft"]["tct_number"], "T-67890", "{code}");
        assert_eq!(
            period_boxes(code, &opened),
            period_boxes(code, &open_from(code, &first["opens"])),
            "{code}: one day"
        );

        // A sample that was not started as another one is never stored beside
        // the day's return.
        let library = sample_period(TIN, code, json!({"date": "04/20/2026"}));
        let mut moved = library["sample"]["draft"].clone();
        moved["transaction_month"] = json!(3);
        moved["transaction_day"] = json!(15);
        let refused = save(code, &moved);
        assert_eq!(refused["saved"], false, "{code}: {refused}");
    }
    for code in ["1800", "1801", "1707", "2552"] {
        setup();
        let started = started_period(code, json!({"date": "03/15/2026"}));
        save(code, &started["sample"]["draft"]);
        let asked = started_period(code, json!({"date": "03/15/2026", "another": true}));
        let actions = asked["existing"]["actions"].as_array().unwrap();
        assert!(!actions.contains(&json!("another")), "{code}: {asked}");
    }
}
