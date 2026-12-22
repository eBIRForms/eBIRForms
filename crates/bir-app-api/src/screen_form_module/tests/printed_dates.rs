//! Every date prints whole: a one-digit month or day fills both of its boxes
//! on all 44 forms.
//!
//! Each form is filled twice, dated 5 March and dated 25 December, from its
//! committed sample returns and from a new return typed on the page. A box
//! that shows the date prints as many characters both times.

use super::*;
use bir_core::forms::agent::DatePart;

const EARLY: [&str; 3] = ["3", "5", "2025"];
const LATE: [&str; 3] = ["12", "25", "2025"];

/// The date boxes no return below moves, by form and key with its numbers left
/// out, and how many there are. The test prints every one by its whole key.
const NOT_REACHED: &[(&str, usize)] = &[
    // No field of the return stands behind these: BIR's pages keep them closed.
    ("1601C frm#c:sched#:txtDatePaid#", 1),
    ("1702RT frm#RT:txtPg#Pt#I#CheckC#Date", 1),
    ("1702RT frm#RT:txtPg#Pt#I#DebitMemoC#Date", 1),
    ("1702RT frm#RT:txtPg#Pt#I#OthersC#Date", 1),
    ("1702RT frm#RT:txtPg#Pt#I#TaxDebitDate", 1),
    ("1707A frm#Av#:txtS#C#DateOfTransactionI#", 2),
    ("2551Q frm#Qv#:txtDate#", 4),
    ("2551Q txtDateExpiry", 1),
    ("2551Q txtDateIssue", 1),
    // A year alone, the same in both dates.
    ("1604C frm#c:txtRefYear", 1),
    ("1701Q frm#q:txtBirthYear", 1),
    // Rows of a table past the ones the page opens. Their dates are kept as whole
    // dates and written in two digits a month and a day.
    ("2000 frm#:sched#:txtPaymentDate#", 3),
    ("2000 frm#:sched#:txtRemittanceDate#", 2),
    ("2550M txtPeriodCoveredSch#", 10),
    ("2550Q txtDate#", 10),
    ("2550Q txtDate#To#", 10),
    ("2550Q txtDateCovered#", 10),
    ("2550Q txtDateCovered#To#", 10),
    ("2550Q txtDatePurchase#", 10),
    ("2552 frm#:txtPg#Pt#Sch#Date#", 8),
    ("2552 frm#:txtPg#Pt#Sch#_#Col#", 24),
];

/// A key with each number in it as `#`.
pub(super) fn family(code: &str, key: &str) -> String {
    let mut out = format!("{code} ");
    let mut in_number = false;
    for c in key.chars() {
        if !c.is_ascii_digit() {
            out.push(c);
        } else if !in_number {
            out.push('#');
        }
        in_number = c.is_ascii_digit();
    }
    out
}

/// Move every date a stored draft holds to `date`, each kept in its own shape:
/// a whole date's text, or a month and a day kept as numbers.
fn redate(value: &mut Value, name: &str, date: [&str; 3]) {
    let [month, day, year] = date;
    match value {
        Value::Object(fields) => {
            for (name, value) in fields {
                redate(value, name, date);
            }
        }
        Value::Array(list) => {
            for value in list {
                redate(value, name, date);
            }
        }
        Value::String(text) => {
            if chrono::NaiveDate::parse_from_str(text, "%Y-%m-%d").is_ok() {
                *text = format!("{year}-{month:0>2}-{day:0>2}");
            } else if chrono::NaiveDate::parse_from_str(text, "%m/%d/%Y").is_ok() {
                *text = format!("{month:0>2}/{day:0>2}/{year}");
            }
        }
        Value::Number(number) if number.is_u64() => {
            if name == "month" || name.ends_with("_month") {
                *value = json!(month.parse::<u64>().unwrap());
            } else if name == "day" || name.ends_with("_day") {
                *value = json!(day.parse::<u64>().unwrap());
            }
        }
        _ => {}
    }
}

/// The edits that type `date` into every date box of the page: a whole date
/// as the page sends it, a month or a day box as the filer may type it.
fn typed_dates(kind: AgentFormKind, date: [&str; 3]) -> Map<String, Value> {
    let [month, day, year] = date;
    let mut edits = Map::new();
    for (key, t) in screen_types(kind.form_code()) {
        if t == "date" {
            edits.insert(key, json!(format!("{month:0>2}/{day:0>2}/{year}")));
        }
    }
    for (key, bound) in &kind.definition().bindings {
        let part = match &bound.binding {
            Binding::Text {
                part: Some(part), ..
            } => match part {
                DatePart::Month => month,
                DatePart::Day => day,
                DatePart::Year => year,
            },
            Binding::Whole { path, .. } | Binding::Text { path, .. } => {
                match path.rsplit(['/', '_']).next() {
                    Some("month") => month,
                    Some("day") => day,
                    _ => continue,
                }
            }
            _ => continue,
        };
        edits.insert(key.clone(), json!(part));
    }
    edits
}

/// What every box of the form's sheet prints for a print map, by the box's id.
fn printed(slug: &str, fields: &BTreeMap<String, String>) -> BTreeMap<String, String> {
    let filled = bir_print::frozen_html::filled_document(slug, fields).expect("prints");
    let sheet = bir_sheet::embedded_sheet(slug).expect("a sheet");
    sheet
        .papers
        .iter()
        .flat_map(|paper| &paper.pages)
        .flat_map(|page| &page.cells)
        .map(|cell| {
            let text = bir_print::frozen_html::printed_text(&filled, &cell.id);
            (cell.id.clone(), text)
        })
        .collect()
}

#[test]
fn a_one_digit_month_or_day_fills_both_boxes_on_every_form() {
    setup();
    let is_date = |text: &str| {
        !text.is_empty()
            && text
                .chars()
                .all(|c| c.is_ascii_digit() || "/- ".contains(c))
    };
    let mut short = Vec::new();
    let mut undated = Vec::new();
    let mut unreached = Vec::new();
    let mut families: BTreeMap<String, usize> = BTreeMap::new();
    for kind in AgentFormKind::all() {
        let code = kind.form_code();
        let slug = crate::bir_module::print_slug_for(code).expect("a sheet");
        let mut pairs: Vec<[Value; 2]> = super::print_key_sources::sample_drafts(code)
            .into_iter()
            .map(|draft| {
                [EARLY, LATE].map(|date| {
                    let mut draft = draft.clone();
                    redate(&mut draft, "", date);
                    draft
                })
            })
            .collect();
        let opened = open(code, page_period_of(code));
        pairs.push([EARLY, LATE].map(|date| {
            let edits = typed_dates(kind, date);
            let filled = fill(code, &opened["draft"], Value::Object(edits.clone()));
            let mut draft = filled["draft"].clone();
            // A date the page only shows, set when the return is made
            // (2000-OT item 1), is moved in the draft.
            for (key, text) in &edits {
                if filled["rejected"].get(key).is_some()
                    && text.as_str().is_some_and(|text| text.contains('/'))
                    && let Some(Binding::Text {
                        path, part: None, ..
                    }) = kind.definition().bindings.get(key).map(|b| &b.binding)
                    && draft.pointer(path).is_some_and(Value::is_string)
                {
                    set_draft_path(&mut draft, path, text.clone());
                }
            }
            draft
        }));
        let mut dated = BTreeSet::new();
        // A return prints only when a date moves a value no return before it
        // moved: the other samples show the same boxes again.
        let mut moved = BTreeSet::new();
        for pair in &pairs {
            let [early, late] = pair.each_ref().map(|draft| {
                let (fields, _, _) =
                    with_database(|db| print_map(db, kind, draft)).expect("a print map");
                fields
            });
            let before = moved.len();
            moved.extend(
                early
                    .keys()
                    .chain(late.keys())
                    .filter(|key| early.get(*key) != late.get(*key))
                    .cloned(),
            );
            if moved.len() == before {
                continue;
            }
            let early = printed(slug, &early);
            for (id, late) in printed(slug, &late) {
                let early = &early[&id];
                if *early == late || !is_date(early) || !is_date(&late) {
                    continue;
                }
                dated.insert(id.clone());
                if early.chars().count() != late.chars().count() {
                    short.push(format!("{code} {id}: {early:?} beside {late:?}"));
                }
            }
        }
        println!("{code}: {} boxes follow the date: {dated:?}", dated.len());
        // Every date box of the page whose value no return above moved.
        for key in typed_dates(kind, EARLY).keys() {
            let printed_key = key.split('#').next().unwrap_or(key);
            if !moved.contains(printed_key) {
                unreached.push(format!("{code} {key}"));
                *families.entry(family(code, key)).or_default() += 1;
            }
        }
        if code == "1706" {
            let boxes = print_cells_of(
                slug,
                &["frm1706:txtDateMonthI", "frm1706:txtDateDayI"].map(str::to_string),
            );
            for id in boxes {
                assert!(dated.contains(&id), "1706 item 28's {id} is not reached");
            }
        }
        if dated.is_empty() {
            undated.push(code);
        }
    }
    println!("not reached: {unreached:#?}");
    let expected: BTreeMap<String, usize> = NOT_REACHED
        .iter()
        .map(|(family, count)| (family.to_string(), *count))
        .collect();
    assert_eq!(families, expected, "date boxes no return here moves");
    short.sort();
    short.dedup();
    assert!(
        short.is_empty(),
        "dates printed short:\n{}",
        short.join("\n")
    );
    // These four print no typed date: BIR's pages keep the tax agent's and the
    // payments' date boxes closed, and their period is a year and a quarter.
    undated.sort();
    assert_eq!(
        undated,
        ["1601EQ", "1601FQ", "1602Q", "1603Q"],
        "forms with no date box printed"
    );
}
