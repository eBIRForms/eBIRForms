//! An amount the official page shows in two boxes: typed at its item, and
//! shown again in a box that takes no typing. 1702RT's Item 58 is Item 52,
//! and 2550M's Schedules 4 and 5 show the sales of Items 13A and 15, whose
//! share of the input tax they work out. (2550Q's Schedule 2 and Item 33 are
//! in [`super::gated_rows`].)

use super::typed_boxes::{open_in, taken};
use super::*;

/// The amounts a person may type in either of their boxes: the form, the
/// amount's place in the draft with `{n}` for a row, and why. 2552's rows
/// after the fifth are typed in a window of the official page, so its list of
/// open boxes does not name them.
const TYPED_IN_EACH: [(&str, &str, &str); 4] = [
    (
        "1606",
        "/gross_selling_price",
        "Item 21, open on an installment sale, starts as Item 28A's gross selling price",
    ),
    ("2552", "/schedule/{n}/number_of_shares", BY_SCHEDULE),
    ("2552", "/schedule/{n}/tax_base", BY_SCHEDULE),
    ("2552", "/schedule/{n}/tax_rate", BY_SCHEDULE),
];
const BY_SCHEDULE: &str = "a sale stands in Schedule 1, 2 or 3, each with boxes of its own";

/// On all 44 forms one stored amount has one box to type it in, or the
/// official page takes it in each of them. A box the official page shuts is
/// worked out here too: what was typed in it would change the item it shows.
#[test]
fn an_amount_shown_twice_is_typed_only_where_the_official_page_takes_it() {
    setup();
    let official: BTreeMap<String, BTreeSet<String>> = serde_json::from_str(include_str!(
        "../../../../bir-core/tests/fixtures/official-open-boxes.json"
    ))
    .unwrap();
    let mut wrong = Vec::new();
    let mut in_each = BTreeSet::new();
    for kind in AgentFormKind::all() {
        let code = kind.form_code();
        let mut boxes: BTreeMap<&str, Vec<&String>> = BTreeMap::new();
        for (key, bound) in &kind.definition().bindings {
            if let Binding::Amount { path, .. } | Binding::Whole { path, .. } = &bound.binding {
                boxes.entry(path).or_default().push(key);
            }
        }
        for (path, keys) in boxes.into_iter().filter(|(_, keys)| keys.len() > 1) {
            let place: Vec<&str> = path
                .split('/')
                .map(|part| match part.parse::<usize>() {
                    Ok(_) => "{n}",
                    Err(_) => part,
                })
                .collect();
            let place = place.join("/");
            let in_each_there = TYPED_IN_EACH
                .iter()
                .any(|(form, named, _)| *form == code && *named == place);
            let (typed_there, shut_there): (Vec<_>, Vec<_>) = keys.into_iter().partition(|key| {
                official
                    .get(kind.package())
                    .is_some_and(|open| open.contains(*key))
            });
            wrong.extend(
                shut_there
                    .into_iter()
                    .filter(|key| !in_each_there && !schema_computed(code, key))
                    .map(|key| format!("{code}: {key} takes {path}, shut on the official page")),
            );
            let typed_here = typed_there
                .into_iter()
                .filter(|key| !schema_computed(code, key));
            if typed_here.count() > 1 {
                in_each.insert((code, place));
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    let named: BTreeSet<(&str, String)> = TYPED_IN_EACH
        .iter()
        .map(|(code, place, _)| (*code, place.to_string()))
        .collect();
    assert_eq!(in_each, named, "one box per amount, or the reason for two");
}

/// Item 58, Special Tax Credits, follows Item 52 and takes nothing itself. A
/// return keeps the amount once, and files it at both items as the official
/// page does.
#[test]
fn item_58_of_1702rt_shows_item_52_in_a_locked_box() {
    setup();
    let credits = "frm1702RT:txtPg2Pt452SpecialTaxCredits";
    let again = "frm1702RT:txtPg2Pt5I58AddSpecialTax";
    let kind = kind_of("1702RT").unwrap();
    let opened = open("1702RT", 0);
    assert_eq!(opened["lock_notes"][again], "Computed by the form.");
    assert_eq!(opened["locks"][credits], Value::Null);

    let typed = taken("1702RT", &opened["draft"], json!({ credits: "1000" }));
    assert_eq!(typed["values"][again], "1,000");
    let refused = fill("1702RT", &typed["draft"], json!({ again: "7000" }));
    assert!(refused["rejected"][again].is_string());
    assert_eq!(refused["draft"], typed["draft"]);
    agent::fill(
        kind,
        &mut typed["draft"].clone(),
        again,
        &json!("7000"),
        None,
    )
    .expect_err("the assistant types Item 52 at Item 52");

    save("1702RT", &typed["draft"]);
    let reopened = open("1702RT", 0);
    let filed = agent::field_map(kind, &reopened["draft"]).unwrap();
    let recorded =
        include_str!("../../../../bir-core/tests/sample-payloads/1702RT-122025.official.xml");
    for key in [credits, again] {
        assert_eq!(reopened["values"][key], "1,000", "{key}");
        assert_eq!(filed[key], "1,000", "{key}");
        assert!(
            recorded.contains(&format!("<div>{key}=1,000{key}=</div>")),
            "{key} in BIR's file"
        );
    }
}

/// One of 2550M's two schedules that share input tax out by an item's sales.
struct Schedule {
    name: &'static str,
    /// The item as the page names it, and its box.
    item: &'static str,
    sales: &'static str,
    /// The schedule's box that shows the item again.
    copy: &'static str,
    /// The input tax for these sales alone, and for no one sale.
    boxes: [&'static str; 2],
    /// The schedule in the draft.
    stored: &'static str,
    /// What Check says about input tax without the item.
    asks: &'static str,
}

const SCHEDULES: [Schedule; 2] = [
    Schedule {
        name: "Schedule 4",
        item: "Item 13A, Sales to Government",
        sales: "frm2550m:txtTax13A",
        copy: "txtTaxableSaleSched4",
        boxes: ["txtinputtaxSched4", "txtInputTaxnotDirectSched4"],
        stored: "schedule_4",
        asks: "Please enter a valid value on Item 13A to be able to load the Schedule 4.",
    },
    Schedule {
        name: "Schedule 5",
        item: "Item 15, Exempt Sales/Receipts",
        sales: "frm2550m:txtTax15",
        copy: "txtTotSaleSched5",
        boxes: ["txtinputtaxSched5", "txtAmountInputnotDirectSched5"],
        stored: "schedule_5",
        asks: "Please enter a valid value on Item 15 to be able to load the Schedule 5.",
    },
];

impl Schedule {
    fn lock(&self) -> String {
        format!("opens with an amount in {}.", self.item)
    }

    fn note(&self) -> String {
        format!("Opens with an amount in {}.", self.item)
    }

    fn cleared(&self) -> String {
        format!(
            "The input tax typed in {} was cleared: {}, has no amount.",
            self.name, self.item
        )
    }
}

/// A new 2550M of a month that still has both schedules.
fn november_2020() -> Value {
    open_in("2550M", 2020, 11)
}

#[test]
fn the_input_taxes_of_2550m_open_with_the_sales_that_share_them_out() {
    setup();
    let kind = kind_of("2550M").unwrap();
    let opened = november_2020();
    let assistant = |key: &str| {
        let mut draft = opened["draft"].clone();
        agent::fill(kind, &mut draft, key, &json!("1111"), None)
            .expect_err("shut for the assistant too")
    };
    for schedule in &SCHEDULES {
        let (sales, copy) = (schedule.sales, schedule.copy);
        assert_eq!(opened["locks"][sales], Value::Null, "{sales}");
        assert_eq!(opened["lock_notes"][copy], "Computed by the form.");
        assistant(copy);
        for key in schedule.boxes {
            assert_eq!(opened["lock_notes"][key], schedule.note(), "{key}");
            assert!(strings(&opened["notes_always"]).contains(key), "{key}");
            let refused = fill("2550M", &opened["draft"], json!({ key: "1111" }));
            assert_eq!(refused["rejected"][key], schedule.lock(), "{key}");
            assert_eq!(refused["draft"], opened["draft"], "{key}");
            taken("2550M", &opened["draft"], json!({ key: "0" }));
            assert!(assistant(key).ends_with(&schedule.lock()), "{key}");
        }

        let sold = taken("2550M", &opened["draft"], json!({ sales: "5000" }));
        for other in &SCHEDULES {
            for key in other.boxes {
                let open = other.name == schedule.name;
                assert_eq!(sold["relocks"][key].is_null(), open, "{sales}: {key}");
            }
        }
        let refused = fill("2550M", &sold["draft"], json!({ copy: "7000" }));
        assert!(refused["rejected"][copy].is_string(), "{copy}");
        assert_eq!(refused["draft"], sold["draft"], "{copy}");
    }
}

/// Both schedules typed in one go, with the amounts BIR's own package was
/// given in its recorded run (its page opens Schedule 4 in every month): the
/// sales are written first, and the file's lines are those of that run.
#[test]
fn the_schedules_of_2550m_file_what_the_official_page_files() {
    setup();
    let recorded =
        include_str!("../../../../bir-core/tests/sample-payloads/2550M-062022.official.xml");
    let typed = taken(
        "2550M",
        &november_2020()["draft"],
        json!({
            "txtinputtaxSched4": "18000",
            "txtInputTaxnotDirectSched4": "1200",
            "txtinputtaxSched5": "100",
            "txtAmountInputnotDirectSched5": "300",
            "frm2550m:txtTax13A": "250000.01",
            "frm2550m:txtTax14": "40000",
            "frm2550m:txtTax15": "12345.67",
        }),
    );
    let stored: bir_core::forms::form_2550m::Form2550MDraft =
        serde_json::from_value(typed["draft"].clone()).unwrap();
    let payload = bir_core::official_xml::write(
        bir_core::official_xml::layout(bir_core::forms::form_2550m::FORM_2550M_FORM_ID).unwrap(),
        &stored.to_bir_field_map(),
    )
    .unwrap();
    let schedules = |payload: &str| -> Vec<String> {
        payload
            .split("<div>")
            .filter(|line| {
                ["Sched4=", "Sched5=", "txtTax20B=", "txtTax20C="]
                    .iter()
                    .any(|field| line.contains(field))
            })
            .map(|line| line.split("</div>").next().unwrap().to_string())
            .collect()
    };
    assert_eq!(schedules(recorded).len(), 16);
    assert_eq!(schedules(&payload), schedules(recorded));
    for schedule in &SCHEDULES {
        assert_eq!(
            typed["values"][schedule.copy], typed["values"][schedule.sales],
            "{}",
            schedule.name
        );
    }
}

/// What was typed for the sales goes with them, and the page says so once.
/// Another amount there keeps it.
#[test]
fn emptying_the_sales_of_2550m_clears_their_input_taxes() {
    setup();
    let opened = november_2020();
    for schedule in &SCHEDULES {
        let sales = schedule.sales;
        let [direct, shared] = schedule.boxes;
        let typed = taken(
            "2550M",
            &opened["draft"],
            json!({ direct: "100", shared: "300", sales: "5000" }),
        );
        let less = taken("2550M", &typed["draft"], json!({ sales: "0.01" }));
        assert_eq!(less["values"][direct], "100.00");
        assert_eq!(less["values"][shared], "300.00");

        let cleared = taken("2550M", &typed["draft"], json!({ sales: "0" }));
        let filed = agent::field_map(kind_of("2550M").unwrap(), &cleared["draft"]).unwrap();
        for key in schedule.boxes {
            assert_eq!(cleared["values"][key], "0.00", "{key}");
            assert_eq!(filed[key], "0.00", "{key}");
            assert_eq!(cleared["relock_notes"][key], schedule.cleared(), "{key}");
        }
        assert_eq!(
            cleared["draft"][schedule.stored], opened["draft"][schedule.stored],
            "as on a new return"
        );
        assert_eq!(validated("2550M", &cleared["draft"])["errors"], json!([]));
        let next = taken(
            "2550M",
            &cleared["draft"],
            json!({ "frm2550m:txtTax14": "900" }),
        );
        assert_eq!(next["relock_notes"][shared], schedule.note());
    }
}

/// A saved draft, or a file made in BIR's program, may hold input tax without
/// its sales. It opens as it was with both boxes open, Check asks for the
/// item, and either way out works: the item typed, or the amounts emptied.
#[test]
fn a_2550m_stored_with_input_taxes_and_no_sales_opens_as_it_was() {
    let kind = kind_of("2550M").unwrap();
    for schedule in &SCHEDULES {
        setup();
        let sales = schedule.sales;
        let [direct, shared] = schedule.boxes;
        let saved = save("2550M", &november_2020()["draft"]);
        let mut held = saved["draft"].clone();
        held[schedule.stored] = json!({
            "direct_input_tax": 100.0,
            "not_direct_input_tax": 300.0,
        });
        agent::compute(kind, &mut held).unwrap();
        raw_exec(
            "UPDATE form_drafts SET data_json = ?1 WHERE id = ?2",
            &[&held.to_string(), &stored_id(&saved).to_string()],
        );

        let opened = november_2020();
        assert_eq!(
            agent::field_map(kind, &opened["draft"]).unwrap(),
            agent::field_map(kind, &held).unwrap()
        );
        assert!(!opened["notes"].to_string().contains(&schedule.cleared()));
        for (key, text) in [(direct, "100.00"), (shared, "300.00")] {
            assert_eq!(opened["values"][key], text, "{key}");
            assert_eq!(opened["locks"][key], Value::Null, "{key} is open");
        }
        let asked = validated("2550M", &opened["draft"])["errors"].clone();
        assert_eq!(asked[0]["message"], schedule.asks, "{asked}");
        assert_eq!(asked[0]["keys"][0], sales);

        let sold = taken("2550M", &opened["draft"], json!({ sales: "5000" }));
        assert_eq!(sold["values"][direct], "100.00");
        assert_eq!(sold["values"][shared], "300.00");
        assert_eq!(validated("2550M", &sold["draft"])["errors"], json!([]));

        let one = taken("2550M", &opened["draft"], json!({ direct: "0" }));
        for key in schedule.boxes {
            assert_eq!(one["relocks"][key], Value::Null, "{key}: 300.00 is left");
        }
        let none = taken("2550M", &one["draft"], json!({ shared: "0" }));
        for key in schedule.boxes {
            assert_eq!(none["relocks"][key], schedule.lock(), "{key}");
            assert_eq!(none["relock_notes"][key], schedule.note(), "{key}");
        }
        assert_eq!(validated("2550M", &none["draft"])["errors"], json!([]));
    }
}
