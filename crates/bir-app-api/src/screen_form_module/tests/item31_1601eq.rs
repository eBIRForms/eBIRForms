//! 1601EQ item 31 (Item 30 in the BIR's own program): an over-remittance is
//! refunded, turned into a tax credit certificate or carried over, and the
//! filer says which.

use super::*;

/// The three choices as the sheet prints them, each with what the return
/// keeps.
const CHOICES: [(&str, &str); 3] = [
    ("frm1601EQ:ifCarriedOver", "carried_over"),
    ("frm1601EQ:ifRefund", "refund"),
    ("frm1601EQ:ifIssueCert", "tax_credit_certificate"),
];
/// Item 20, the remittance of the quarter's first month.
const REMITTED: &str = "frm1601EQ:txtTax20";
const TAG: &str = "Needs item 31 below zero (an over-remittance)";

fn validate(draft: &Value) -> Value {
    call_async(
        "screen_form_validate",
        vec!["1601EQ".into(), json(draft.clone())],
    )
    .unwrap()
}

/// The boxes the message asking for a choice stands at; none when it is not
/// asked.
fn asked(draft: &Value) -> Vec<String> {
    validate(draft)["errors"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|error| error["field"] == "over_remittance")
        .flat_map(|error| error["keys"].as_array().unwrap().clone())
        .map(|key| key.as_str().unwrap().to_string())
        .collect()
}

/// Which of the three boxes a map of values has ticked.
fn ticked(value: impl Fn(&str) -> Option<String>) -> Vec<&'static str> {
    CHOICES
        .iter()
        .map(|(key, _)| *key)
        .filter(|key| {
            let shown = value(key).unwrap_or_else(|| panic!("{key} has a value"));
            assert!(shown == "true" || shown == "false", "{key} is {shown:?}");
            shown == "true"
        })
        .collect()
}

fn on_page(values: &Value) -> Vec<&'static str> {
    ticked(|key| values[key].as_str().map(str::to_string))
}

/// The three boxes are the filer's: tick boxes of the BIR's own page, shut
/// there until item 31 is below zero, and none of them worked out here.
#[test]
fn the_three_choices_are_boxes_the_filer_ticks() {
    let page: Value = serde_json::from_str(include_str!(
        "../../../../../rules/forms/1601eq-v2018/fixtures/runtime-control-inventory-v796.json"
    ))
    .expect("the official page's controls");
    let form = schema_entry("1601EQ").unwrap();
    let item = form["parts"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|part| part["items"].as_array().unwrap())
        .find(|item| item["no"] == "31")
        .expect("item 31");
    let fields = item["f"].as_array().unwrap();
    assert_eq!(fields.len(), 1 + CHOICES.len());
    for ((key, _), field) in CHOICES.iter().zip(&fields[1..]) {
        let official = page["static_controls"]
            .as_array()
            .unwrap()
            .iter()
            .find(|control| control["id"] == *key)
            .unwrap_or_else(|| panic!("{key} is a control of the official page"));
        assert_eq!(official["control_kind"], "checkbox", "{key}");
        assert_eq!(official["disabled"], true, "{key}");
        assert_eq!(field["k"], *key);
        assert_eq!(field["t"], "chk", "{key}");
        assert_eq!(field.get("c"), None, "{key} is not worked out");
    }
}

/// They open with an over-remittance, one at a time, and the choice is
/// saved, reopened, printed and in the file.
#[test]
fn an_over_remittance_takes_one_of_the_three_choices() {
    setup();
    let every: Vec<String> = CHOICES.iter().map(|(key, _)| key.to_string()).collect();
    let take = |draft: &Value, edits: Value| -> Value {
        let filled = fill("1601EQ", draft, edits.clone());
        assert_eq!(filled["rejected"], json!({}), "{edits}");
        filled
    };
    let opened = open("1601EQ", 3);
    assert!(asked(&opened["draft"]).is_empty());
    for (key, _) in CHOICES {
        assert_eq!(opened["off"][key], TAG);
        let early = fill("1601EQ", &opened["draft"], json!({ key: "true" }));
        assert_eq!(early["rejected"], json!({ key: TAG }));
    }

    let overpaid = take(&opened["draft"], json!({ REMITTED: "1000" }));
    assert_eq!(amount(&overpaid["values"], "frm1601EQ:txtTax30"), -1000.0);
    let checked = validate(&overpaid["draft"]);
    for (key, _) in CHOICES {
        assert_eq!(checked["off"].get(key), None, "{key} is open");
        assert_eq!(opened["locks"].get(key), None, "{key} has no lock");
    }
    let mut boxes = asked(&overpaid["draft"]);
    boxes.sort();
    let mut expected = every.clone();
    expected.sort();
    assert_eq!(boxes, expected, "the message is at the three boxes");

    // Each in turn, over the one before it.
    let kind = kind_of("1601EQ").unwrap();
    let mut draft = overpaid["draft"].clone();
    for (key, held) in CHOICES {
        let chosen = take(&draft, json!({ key: "true" }));
        assert_eq!(chosen["draft"]["over_remittance"], held);
        assert_eq!(on_page(&chosen["values"]), [key]);
        assert!(asked(&chosen["draft"]).is_empty(), "{key} answers it");
        let filed = agent::field_map(kind, &chosen["draft"]).unwrap();
        assert_eq!(ticked(|key| filed.get(key).cloned()), [key], "the file");
        let saved = save("1601EQ", &chosen["draft"]);
        let (printed, _, _) = with_database(|db| print_map(db, kind, &saved["draft"])).unwrap();
        assert_eq!(ticked(|key| printed.get(key).cloned()), [key], "the print");
        let reopened = open("1601EQ", 3);
        assert_eq!(on_page(&reopened["values"]), [key], "reopened");
        assert_eq!(reopened["off"].get(key), None);
        draft = reopened["draft"].clone();
    }

    // Unticked, it is asked again; with nothing over, there is no choice.
    let (last, _) = CHOICES[2];
    let unticked = take(&draft, json!({ last: "false" }));
    assert!(on_page(&unticked["values"]).is_empty());
    assert_eq!(asked(&unticked["draft"]).len(), 3);
    let nothing_over = take(&draft, json!({ REMITTED: "0" }));
    assert!(on_page(&nothing_over["values"]).is_empty());
    assert!(asked(&nothing_over["draft"]).is_empty());
    for (key, _) in CHOICES {
        assert_eq!(validate(&nothing_over["draft"])["off"][key], TAG);
    }
}

/// The choice is that quarter's own money: the next quarter's return starts
/// with none ticked and asks for it, and a recipe made for the assistant
/// takes it as an answer of its own instead of proposing the last one.
#[test]
fn the_choice_is_asked_again_every_quarter() {
    setup();
    let kind = kind_of("1601EQ").unwrap();
    for (key, held) in CHOICES {
        let last = open("1601EQ", 2);
        let last = fill("1601EQ", &last["draft"], json!({ REMITTED: "1000" }));
        let last = fill("1601EQ", &last["draft"], json!({ key: "true" }));
        assert_eq!(on_page(&last["values"]), [key]);
        let last = save("1601EQ", &last["draft"])["draft"].clone();
        assert_eq!(last["over_remittance"], held);

        let next = open("1601EQ", 3);
        assert!(on_page(&next["values"]).is_empty(), "after {key}");
        let over = fill("1601EQ", &next["draft"], json!({ REMITTED: "1000" }));
        assert!(on_page(&over["values"]).is_empty(), "after {key}");
        assert_eq!(asked(&over["draft"]).len(), CHOICES.len());

        let made = agent::recipe::generate(&agent::recipe::Inputs {
            kind,
            tin: TIN,
            template: None,
            previous: &[last],
            options: agent::recipe::Options::default(),
        })
        .unwrap();
        let (name, _) = made
            .params
            .iter()
            .find(|(_, key)| *key == "frm1601EQ:if")
            .expect("the choice is one of the recipe's questions");
        let question = &made.input_schema["properties"][name];
        assert_eq!(question["x-carry"], "left_open", "{question}");
        assert_eq!(question.get("default"), None, "{question}");
        let required = made.input_schema["required"].as_array().unwrap();
        assert!(!required.contains(&json!(name)), "only when it applies");
    }
}
