//! A new return starts with the last one's answers as they stood: every box
//! it copies shows the same, and the recipe made for the assistant fills the
//! same.
//!
//! Every form that copies anything gets twelve returns, each with a next one.
//! Return n answers each copied box with its nth choice, the ticks first, then
//! the lists, then what is typed, so a box is copied beside the others it was
//! answered with. Then the next period's return is opened, and the recipe made
//! for that period is checked and filled in there with every question of it
//! answered as on the return before. A box outside a table that none of the
//! twelve holds an answer in gets one more, on which it is answered last.
//!
//! The answers a next return asks again are in `ASKED_AGAIN`, each with its
//! reason; one more or one less fails.
//!
//! Not tried: the choices of a list beyond twelve spread over it, a template's
//! own answers, and the amounts and dates, which are never copied.
use super::asked_boxes::{Drawn, Edits, Page, drawn_boxes};
use super::fact_asks::set_facts;
use super::*;
use bir_core::forms::agent::carry;
use bir_core::tax_profile::YearFactsPatch;

const RETURNS: usize = 12;

/// The answers of the items that open a spouse's part: the first set on seven
/// returns, so its boxes meet each of their choices, then each other set once.
const SPOUSE: &[(&str, &[&[(&str, &str)]])] = &[
    (
        "1700",
        &[
            &[
                ("frm1700:rdoPg1I15CivilStatusM", "true"),
                ("frm1700:rdoPg1I16SpouseHasIncomeY", "true"),
                ("frm1700:rdoPg1I17FilingStatusJ", "true"),
            ],
            &[
                ("frm1700:rdoPg1I15CivilStatusM", "true"),
                ("frm1700:rdoPg1I16SpouseHasIncomeY", "true"),
                ("frm1700:rdoPg1I17FilingStatusS", "true"),
            ],
            &[
                ("frm1700:rdoPg1I15CivilStatusM", "true"),
                ("frm1700:rdoPg1I16SpouseHasIncomeN", "true"),
            ],
            &[("frm1700:rdoPg1I15CivilStatusS", "true")],
            &[("frm1700:rdoPg1I15CivilStatusLS", "true")],
            &[("frm1700:rdoPg1I15CivilStatusW", "true")],
        ],
    ),
    (
        "1701",
        &[
            &[
                ("frm1701:rdoPg1I16CivilStatusM", "true"),
                ("frm1701:rdoPg1I17SpouseIncomeYes", "true"),
                ("frm1701:rdoPg1I18FilingStatusJ", "true"),
            ],
            &[
                ("frm1701:rdoPg1I16CivilStatusM", "true"),
                ("frm1701:rdoPg1I17SpouseIncomeYes", "true"),
                ("frm1701:rdoPg1I18FilingStatusS", "true"),
            ],
            &[
                ("frm1701:rdoPg1I16CivilStatusM", "true"),
                ("frm1701:rdoPg1I17SpouseIncomeNo", "true"),
            ],
            &[("frm1701:rdoPg1I16CivilStatusS", "true")],
            &[("frm1701:rdoPg1I16CivilStatusLS", "true")],
            &[("frm1701:rdoPg1I16CivilStatusW", "true")],
        ],
    ),
    (
        "1701A",
        &[
            &[
                ("frm1701A:optCivilStatus_2", "true"),
                ("frm1701A:optSpouseIncome_1", "true"),
                ("frm1701A:optFilingStatus_1", "true"),
            ],
            &[
                ("frm1701A:optCivilStatus_2", "true"),
                ("frm1701A:optSpouseIncome_1", "true"),
                ("frm1701A:optFilingStatus_2", "true"),
            ],
            &[
                ("frm1701A:optCivilStatus_2", "true"),
                ("frm1701A:optSpouseIncome_2", "true"),
            ],
            &[("frm1701A:optCivilStatus_1", "true")],
            &[("frm1701A:optCivilStatus_3", "true")],
            &[("frm1701A:optCivilStatus_4", "true")],
        ],
    ),
    (
        "1701MS",
        &[
            &[
                ("frm1701MS:civilStatus", "Married"),
                ("frm1701MS:txtIfMarriedJointlyNo5", "true"),
            ],
            &[
                ("frm1701MS:civilStatus", "Married"),
                ("frm1701MS:txtIfMarriedSeparatelyNo5", "true"),
            ],
            &[
                ("frm1701MS:civilStatus", "Married"),
                ("frm1701MS:txtIfMarriedNotApplicableNo5", "true"),
            ],
            &[("frm1701MS:civilStatus", "Single")],
        ],
    ),
    (
        "1701Q",
        &[
            &[(rows_income_q::CIVIL_STATUS, "Married")],
            &[(rows_income_q::CIVIL_STATUS, "Single")],
        ],
    ),
];

/// Where a next return stands apart from the last one.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Told {
    /// None of the returns holds an answer in the box.
    Never,
    /// The next return keeps what a new one shows there.
    Page,
    /// The assistant's run does not hold the last return's answer there.
    Assistant,
}

/// The answers a next return asks again: form, who asks, the boxes and why.
/// `#` stands for the number at the end of a row's box.
const ASKED_AGAIN: &[(&str, Told, &[&str], &str)] = &[
    (
        "1600PT",
        Told::Never,
        &["frm1600PT:txtAtcCd#"],
        "An ATC stands in one row only, and the last rows are left without one.",
    ),
    (
        "1600PT",
        Told::Page,
        &["AtcCode#", "frm1600PT:txtAtcCd#"],
        "The rows of the return are typed anew.",
    ),
    (
        "1600VT",
        Told::Never,
        &["AtcCode#", "frm1600VT:txtAtcCd#"],
        "An ATC stands in one row only, and the last rows are left without one.",
    ),
    (
        "1600VT",
        Told::Page,
        &["AtcCode#", "frm1600VT:txtAtcCd#"],
        "The rows of the return are typed anew.",
    ),
    (
        "1601C",
        Told::Never,
        &["frm1601c:txtAddress2"],
        "The address is one box, filled from the profile.",
    ),
    (
        "1601EQ",
        Told::Never,
        &["frm1601EQ:txtAtcCd#"],
        "An ATC stands in one row only, and the last rows are left without one.",
    ),
    (
        "1601EQ",
        Told::Page,
        &["frm1601EQ:txtAtcCd#"],
        "The ATCs wait for item 11, which each return asks.",
    ),
    (
        "1601EQ",
        Told::Assistant,
        &["frm1601EQ:txtAtcCd#"],
        "The ATCs wait for item 11, which each return asks.",
    ),
    (
        "1601FQ",
        Told::Never,
        &["frm1601FQ:txtAtcCode#"],
        "An ATC stands in one row only, and the last rows are left without one.",
    ),
    (
        "1601FQ",
        Told::Page,
        &["frm1601FQ:txtAtcCode#"],
        "The ATCs wait for item 11, which each return asks.",
    ),
    (
        "1601FQ",
        Told::Assistant,
        &[
            "frm1601FQ:txtAtcCode#",
            "drpATCCode#",
            "drpTreatyCode#",
            "txtRate#",
        ],
        "The rows wait for item 11 and for the relief under a treaty, answered in the same run.",
    ),
    (
        "1602Q",
        Told::Never,
        &["frm1602Q:OverRemittance#"],
        "Open when item 28 is below zero; amounts are not copied.",
    ),
    (
        "1700",
        Told::Never,
        &[
            "frm1700:rdoPg2I1PartVIEmployeeT",
            "frm1700:rdoPg2I2PartVIEmployeeT",
            "frm1700:rdoPg2I3PartVIEmployeeT",
            "frm1700:rdoPg2I4PartVIEmployeeT",
            "frm1700:rdoPg2I1PartVIEmployeeS",
            "frm1700:rdoPg2I2PartVIEmployeeS",
            "frm1700:rdoPg2I3PartVIEmployeeS",
            "frm1700:rdoPg2I4PartVIEmployeeS",
        ],
        "The tick goes with its row's employer, who is not copied.",
    ),
    (
        "1700",
        Told::Page,
        &[
            "frm1700:txtPg2I45Desc",
            "frm1700:txtPg2I49Desc",
            "frm1700:txtPg2I51Desc",
        ],
        "The description goes with its amount, which is not copied.",
    ),
    (
        "1701",
        Told::Never,
        &[
            "frm1701:rdoPg1OverpaymentRefund",
            "frm1701:rdoPg1OverpaymentTCC",
            "frm1701:rdoPg1OverpaymentCarryOver",
        ],
        "Taken with an overpayment only; amounts are not copied.",
    ),
    (
        "1701",
        Told::Page,
        &[
            "frm1701:chkPg2IShed1a_1Taxpayer",
            "frm1701:chkPg2IShed2a_2Taxpayer",
        ],
        "The tick goes with its row's employer, who is not copied.",
    ),
    (
        "1701",
        Told::Page,
        &["frm1701:txtPg3IShed4_17dDesc"],
        "The description goes with its amount, which is not copied.",
    ),
    (
        "1701",
        Told::Assistant,
        &["frm1701:txtPg2I2SpouseRDOCode"],
        "The spouse's part opens in the same run.",
    ),
    (
        "1701A",
        Told::Never,
        &["frm1701A:optATC_#", "frm1701A:optSpouseATC_#"],
        "The other ATCs of a type of filer and a rate the test does not pair.",
    ),
    (
        "1701A",
        Told::Never,
        &["frm1701A:optRefund_#"],
        "Taken with an overpayment only; amounts are not copied.",
    ),
    (
        "1701A",
        Told::Assistant,
        &["frm1701A:optSpouseATC_#", "frm1701A:optSpouseTaxRate_#"],
        "The spouse's type of filer, answered in the same run, clears them.",
    ),
    (
        "1701MS",
        Told::Never,
        &[
            "frm1701MS:txtToBeRefunded",
            "frm1701MS:txtToBeIssued",
            "frm1701MS:txtToBeCarried",
        ],
        "Taken with an overpayment only; amounts are not copied.",
    ),
    (
        "1701MS",
        Told::Page,
        &[
            "frm1701MS:txtTaxpayerNo13a",
            "frm1701MS:txtTaxpayerNo13b",
            "frm1701MS:txtTaxpayerNo14a",
            "frm1701MS:txtTaxpayerNo14b",
            "frm1701MS:txtTaxpayerNo15a",
            "frm1701MS:txtTaxpayerNo15b",
            "frm1701MS:txtTaxpayerNo17a",
            "frm1701MS:txtTaxpayerNo17b",
            "frm1701MS:txtSpouseNo17a",
            "frm1701MS:txtSpouseNo17b",
        ],
        "Open under the rate of item 12, which each return asks.",
    ),
    (
        "1701MS",
        Told::Assistant,
        &[
            "frm1701MS:txtTaxpayerNo#",
            "frm1701MS:txtTaxpayerNo13b",
            "frm1701MS:txtTaxpayerNo14b",
            "frm1701MS:txtTaxpayerNo15b",
            "taxCodeDropdown",
        ],
        "The recipe asks item 12 in two questions, and the last answer stands.",
    ),
    (
        "1701Q",
        Told::Page,
        &[
            "frm1701q:optSpouseATC_#",
            "frm1701q:optSpouseForeignTaxCred_#",
            "frm1701q:optSpouseType_#",
            "frm1701q:txtSpouseCitizenship",
            "frm1701q:txtSpouseForeignTaxNum",
            "frm1701q:txtSpouseName",
            "frm1701q:txtSpouseRDOCode",
        ],
        "The spouse's part opens with the Civil Status, which each return asks.",
    ),
    (
        "1701Q",
        Told::Page,
        &["frm1701q:txt43Desc", "frm1701q:txt48Desc"],
        "The description goes with its amount, which is not copied.",
    ),
    (
        "1701Q",
        Told::Assistant,
        &[
            "frm1701q:optSpouseATC",
            "frm1701q:optSpouseForeignTaxCred",
            "frm1701q:optSpouseMethod",
            "frm1701q:optSpouseTaxRate",
            "frm1701q:optSpouseType",
            "frm1701q:txtSpouseCitizenship",
            "frm1701q:txtSpouseForeignTaxNum",
            "frm1701q:txtSpouseName",
            "frm1701q:txtSpouseRDOCode",
            "frm1701q:txt48Desc",
        ],
        "The spouse's part opens with the Civil Status, which each return asks.",
    ),
    (
        "1702EX",
        Told::Never,
        &[
            "frm1702EX:rdoPg1OverpaymentRefund",
            "frm1702EX:rdoPg1OverpaymentTCC",
            "frm1702EX:rdoPg1OverpaymentCarryOver",
        ],
        "Taken with an overpayment only; amounts are not copied.",
    ),
    (
        "1702MX",
        Told::Never,
        &[
            "frm1702MX:rdoPg1Pt2I21Refund",
            "frm1702MX:rdoPg1Pt2I21IssueTCC",
            "frm1702MX:rdoPg1Pt2I21CarriedOver",
        ],
        "Taken with an overpayment only; amounts are not copied.",
    ),
    (
        "1702RT",
        Told::Never,
        &[
            "frm1702RT:rdoPg1Pt2I21OverpaymentRefunded",
            "frm1702RT:rdoPg1Pt2I21OverpaymentIssued",
            "frm1702RT:rdoPg1Pt2I21OverpaymentCarried",
        ],
        "Taken with an overpayment only; amounts are not copied.",
    ),
    (
        "2000",
        Told::Page,
        &["drpATCCode#"],
        "The list takes its own option values, the copy brings the ATC's name.",
    ),
    (
        "2000",
        Told::Page,
        &["ds106modYes", "ds106modNo"],
        "Each debt instrument has its own term.",
    ),
    (
        "2550M",
        Told::Assistant,
        &["frm2550m:lstSpecialTax", "frm2550m:txtAtcCde#"],
        "The recipe has no choices for a row's ATC, and item 11's Yes sets its kind.",
    ),
    (
        "2550Q",
        Told::Assistant,
        &["frm2550qv2024:addSpecifyNo#"],
        "The recipe leaves the descriptions out.",
    ),
];

/// A box's name with `#` for the number it ends with.
fn row_name(key: &str) -> String {
    let name = key.trim_end_matches(|c: char| c.is_ascii_digit());
    if name.len() == key.len() {
        key.to_string()
    } else {
        format!("{name}#")
    }
}

/// The entry of `ASKED_AGAIN` for the box, by its place in the table.
fn asked_again(code: &str, told: Told, key: &str) -> Option<usize> {
    let name = row_name(key);
    ASKED_AGAIN.iter().position(|(form, who, keys, _)| {
        *form == code && *who == told && keys.iter().any(|k| *k == key || *k == name)
    })
}

fn open_at(code: &str, (year, period): (i64, i64)) -> Value {
    call_async(
        "screen_form_open",
        vec![TIN.into(), code.into(), year.into(), period.into()],
    )
    .unwrap_or_else(|error| panic!("{code} {year}/{period} opens: {error}"))
}

/// What a box shows; nothing for a blank, an unticked box or a zero.
fn shown<'a>(values: &'a Value, key: &str) -> &'a str {
    let text = values[key].as_str().unwrap_or("").trim();
    if carry::is_blank_value(text) {
        ""
    } else {
        text
    }
}

/// Ticks are answered first, then lists, then what is typed.
fn turn_of(b: &Drawn) -> usize {
    match b.kind.as_str() {
        "radio" | "chk" => 0,
        "sel" => 1,
        _ => 2,
    }
}

/// How many returns in a row keep each item's tick: one, two or four, so the
/// items meet in every pair of their answers.
fn strides(boxes: &[Drawn]) -> BTreeMap<String, usize> {
    let items = boxes.iter().filter(|b| b.group.first() == Some(&b.key));
    items
        .enumerate()
        .map(|(at, b)| {
            let most = (RETURNS / b.group.len()).max(1);
            // A spouse's part is open on the first seven returns only.
            let kept = if b.key.contains("pouse") {
                1
            } else {
                [1, 2, 4][at % 3]
            };
            (b.key.clone(), kept.min(most))
        })
        .collect()
}

/// The box's answer on return `n`; none for a radio whose turn it is not.
fn nth(b: &Drawn, strides: &BTreeMap<String, usize>, page: &Page, n: usize) -> Option<String> {
    let choices = match b.kind.as_str() {
        "radio" | "chk" if !b.group.is_empty() => {
            let turn = b.group.iter().position(|key| *key == b.key)?;
            let kept = strides.get(&b.group[0]).copied().unwrap_or(1);
            return (n / kept % b.group.len() == turn).then(|| "true".to_string());
        }
        "radio" | "chk" => vec!["true".to_string(), "false".to_string()],
        "sel" => b.listed(page),
        _ => b.samples(page),
    };
    let apart = (choices.len() / RETURNS).max(1);
    let row = b.row.map_or(0, |(_, row)| row);
    let place = (n * apart + row).checked_rem(choices.len())?;
    Some(choices[place].clone())
}

/// The answers of `SPOUSE` on return `n`.
fn spouse_answers(code: &str, n: usize) -> &'static [(&'static str, &'static str)] {
    SPOUSE
        .iter()
        .find(|(form, _)| *form == code)
        .map_or(&[], |(_, sets)| {
            sets[n.saturating_sub(6).min(sets.len() - 1)]
        })
}

/// `page` with every one of `boxes` answered as on return `n`. A box that
/// another answer opens takes its own in a later round.
fn answered(code: &str, mut page: Page, boxes: &[Drawn], n: usize) -> Page {
    for (key, value) in spouse_answers(code, n) {
        page = page.after(code, &[(key.to_string(), value.to_string())]).0;
    }
    let strides = strides(boxes);
    for turn in [0, 0, 0, 0, 1, 2, 0, 1, 2, 0, 1, 2] {
        let edits: Edits = boxes
            .iter()
            .filter(|b| turn_of(b) == turn)
            .filter_map(|b| Some((b, nth(b, &strides, &page, n)?)))
            .filter(|(b, value)| page.values[&b.key].as_str() != Some(value.as_str()))
            .flat_map(|(b, value)| b.put(&value))
            .collect();
        if !edits.is_empty() {
            page = page.after(code, &edits).0;
        }
    }
    page
}

/// The assistant's run for the next return, each question of its recipe
/// answered as on the return before, `last`: the answers it does not take, and
/// the copied boxes that then hold another one.
#[cfg(feature = "agent")]
fn assisted(
    code: &str,
    (year, period): (i64, i64),
    last: &BTreeMap<String, String>,
) -> Vec<(String, String)> {
    use gpui_agent::AgentHost;
    let mut assistant = crate::agent::Session::new(crate::agent::UiQueue::discarding());
    assistant.set_db(crate::bir_module::database_handle().unwrap(), None);
    let mut invoke = |name: &str, args: Value| {
        assistant
            .dispatch(&gpui_agent::protocol::Op::Invoke {
                name: name.into(),
                args,
            })
            .unwrap_or_else(|error| panic!("{code} {name}: {error}"))
            .value
            .unwrap_or_default()
    };
    let form = json!({"code": code, "tin": TIN, "year": year, "period": period});
    let made = invoke("recipe.generate", form.clone());
    let kind = kind_of(code).unwrap();
    let def = kind.definition();
    let mut fields = Map::new();
    for (name, key) in made["params"].as_object().into_iter().flatten() {
        let question = &made["input_schema"]["properties"][name];
        let key = key.as_str().unwrap();
        let asked = question["x-carry"].as_str().unwrap_or("");
        let was = def.box_value(key, last);
        match question.get("default") {
            Some(value) => fields.insert(key.to_string(), value.clone()),
            None if was.is_empty() => continue,
            None if ["left_open", "election", "fact"].contains(&asked) => {
                fields.insert(key.to_string(), json!(was))
            }
            None => continue,
        };
    }
    let mut check = form.clone();
    check["fields"] = json!(fields);
    let run = invoke("form.check", check);
    let refused = run["refused"].as_object().into_iter().flatten();
    let mut told: Vec<(String, String)> = refused
        .map(|(key, why)| (key.clone(), format!("refused: {why}")))
        .collect();
    let dropped = run["discarded"].as_array().into_iter().flatten();
    told.extend(dropped.map(|key| (key.as_str().unwrap().to_string(), "dropped".to_string())));
    invoke("form.open", form);
    invoke("form.fill", json!({"fields": fields}));
    let filled = invoke("form.fields", json!({}));
    for b in filled["boxes"].as_array().into_iter().flatten() {
        let key = b["key"].as_str().unwrap();
        let (is, was) = (b["value"].as_str().unwrap_or(""), def.box_value(key, last));
        if carry::carried_boxes(kind).contains(&key)
            && !carry::is_blank_value(&was)
            && is.trim() != was.trim()
        {
            told.push((key.to_string(), format!("{was:?} became {is:?}")));
        }
    }
    told
}

/// Built without the assistant, there is no recipe to run.
#[cfg(not(feature = "agent"))]
fn assisted(_: &str, _: (i64, i64), _: &BTreeMap<String, String>) -> Vec<(String, String)> {
    Vec::new()
}

/// Where the next returns stood apart from the last ones so far.
#[derive(Default)]
struct Seen {
    /// The copied boxes a return held an answer in.
    held: BTreeSet<String>,
    apart: BTreeSet<(Told, String, String)>,
    /// What a next return shows that is neither the last answer nor its own.
    wrong: BTreeSet<String>,
}

/// One form's returns: the period of the last one and of the next, what the
/// next shows with none before it, and the copied boxes.
struct Copying {
    code: &'static str,
    before: (i64, i64),
    after: (i64, i64),
    alone: Value,
    copied: BTreeSet<String>,
}

impl Copying {
    /// Saves `page` as the last return and opens the next one beside it.
    fn compare(&self, page: &Page, seen: &mut Seen) {
        save(self.code, &page.draft);
        // The profile learns the category of withholding agent from its box.
        if let Some(category) = page.draft["withholding_agent_category"].as_str() {
            set_facts(
                TIN,
                YearFactsPatch {
                    is_government_withholding_entity: Some(Some(category == "Government")),
                    ..YearFactsPatch::default()
                },
            );
        }
        let last = open_at(self.code, self.before)["values"].clone();
        let next = open_at(self.code, self.after);
        for key in &self.copied {
            let was = shown(&last, key);
            if was.is_empty() {
                continue;
            }
            seen.held.insert(key.clone());
            let is = shown(&next["values"], key);
            if is == was {
                continue;
            }
            let became = format!("{was:?} became {is:?}");
            if is != shown(&self.alone, key) {
                let said = format!("{key}: {became}, not a new return's either");
                seen.wrong.insert(said);
            } else if let Some(mark) = next["kept"][key].as_str() {
                seen.wrong.insert(format!("{key}: {became}, marked {mark}"));
            } else {
                seen.apart.insert((Told::Page, key.clone(), became));
            }
        }
        let last: BTreeMap<String, String> = last
            .as_object()
            .unwrap()
            .iter()
            .filter_map(|(key, value)| Some((key.clone(), value.as_str()?.to_string())))
            .collect();
        for (key, told) in assisted(self.code, self.after, &last) {
            seen.apart.insert((Told::Assistant, key, told));
        }
    }
}

/// `page` with `b` answered after all others, and what the page says when it
/// does not take the answer.
fn answered_last(code: &str, page: &Page, b: &Drawn) -> (Page, String) {
    let answer = match b.kind.as_str() {
        "radio" | "chk" => "true".to_string(),
        "sel" => b.listed(page).first().cloned().unwrap_or_default(),
        _ => b.samples(page).last().cloned().unwrap_or_default(),
    };
    let (_, off) = page.checked(code);
    let (next, refused) = page.after(code, &b.put(&answer));
    let said = [off.get(&b.key), page.locks.get(&b.key), refused.get(&b.key)];
    let said = said.into_iter().flatten().find_map(Value::as_str);
    (next, said.unwrap_or("it keeps no answer").to_string())
}

fn copies(code: &'static str) {
    let kind = kind_of(code).unwrap();
    let (before, after) = match page_period_of(code) {
        0 => ((YEAR - 1, 0), (YEAR, 0)),
        period => ((YEAR, period), (YEAR, period + 1)),
    };
    setup();
    let form = Copying {
        code,
        before,
        after,
        alone: open_at(code, after)["values"].clone(),
        copied: carry::carried_boxes(kind)
            .into_iter()
            .flat_map(|key| carry::page_keys(kind, key))
            .collect(),
    };
    let spouse: BTreeSet<&str> = SPOUSE
        .iter()
        .filter(|(form, _)| *form == code)
        .flat_map(|(_, sets)| sets.iter().flat_map(|set| set.iter().map(|(key, _)| *key)))
        .collect();
    let drawn = drawn_boxes(code);
    // Beside the copied boxes, the ticks that may open one.
    let boxes: Vec<Drawn> = drawn
        .iter()
        .filter(|b| form.copied.contains(&b.key) || turn_of(b) == 0 && !b.key.contains("mend"))
        .filter(|b| !spouse.contains(b.key.as_str()))
        // The choices of BIR's own pop-up, ticked by the rows' ATC lists.
        .filter(|b| !b.key.starts_with("AtcCode"))
        .cloned()
        .collect();
    let answers = |n: usize| {
        setup();
        answered(code, Page::of(&open_at(code, before)), &boxes, n)
    };
    let mut seen = Seen::default();
    for n in 0..RETURNS {
        form.compare(&answers(n), &mut seen);
    }
    for b in drawn.iter().filter(|b| form.copied.contains(&b.key)) {
        if seen.held.contains(&b.key) {
            continue;
        }
        let mut said = "a row that no return fills".to_string();
        if b.row.is_none() {
            let page;
            (page, said) = answered_last(code, &answers(0), b);
            form.compare(&page, &mut seen);
        }
        if !seen.held.contains(&b.key) {
            seen.apart.insert((Told::Never, b.key.clone(), said));
        }
    }
    let mut lines: Vec<String> = seen.wrong.into_iter().collect();
    let mut met = BTreeSet::new();
    for (told, key, said) in &seen.apart {
        match asked_again(code, *told, key) {
            Some(entry) => {
                met.insert(entry);
            }
            None => lines.push(format!("{told:?} {key}: {said}")),
        }
    }
    let assistant = cfg!(feature = "agent");
    for (entry, (form, told, keys, _)) in ASKED_AGAIN.iter().enumerate() {
        if *form == code && !met.contains(&entry) && (assistant || *told != Told::Assistant) {
            lines.push(format!("{told:?} {keys:?}: not any more, take it out"));
        }
    }
    assert!(
        lines.is_empty(),
        "{code}, {} of {} boxes copied\n{}",
        seen.held.len(),
        form.copied.len(),
        lines.join("\n")
    );
}

macro_rules! forms {
    ($($name:ident $code:literal)*) => {
        $(#[test]
        fn $name() {
            copies($code);
        })*

        const COPYING: &[&str] = &[$($code),*];
    };
}

forms! {
    form_0605 "0605"
    form_0619e "0619E"
    form_0619f "0619F"
    form_1600pt "1600PT"
    form_1600vt "1600VT"
    form_1600wp "1600WP"
    form_1601c "1601C"
    form_1601eq "1601EQ"
    form_1601fq "1601FQ"
    form_1602q "1602Q"
    form_1603q "1603Q"
    form_1604c "1604C"
    form_1604e "1604E"
    form_1604f "1604F"
    form_1700 "1700"
    form_1701 "1701"
    form_1701a "1701A"
    form_1701ms "1701MS"
    form_1701q "1701Q"
    form_1702ex "1702EX"
    form_1702mx "1702MX"
    form_1702q "1702Q"
    form_1702rt "1702RT"
    form_2000 "2000"
    form_2307 "2307"
    form_2550m "2550M"
    form_2550q "2550Q"
    form_2551q "2551Q"
}

#[test]
fn every_form_that_copies_is_tried() {
    let copying: BTreeSet<&str> = AgentFormKind::all()
        .into_iter()
        .filter(|kind| !carry::carried_boxes(*kind).is_empty())
        .map(|kind| kind.form_code())
        .collect();
    assert_eq!(COPYING.iter().copied().collect::<BTreeSet<_>>(), copying);
}
