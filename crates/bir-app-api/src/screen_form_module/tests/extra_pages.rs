//! The line under the attachment count box: the labels of the lettered pages a
//! return's added rows print on, the same as the filled form prints, and never
//! a change to the return.

use super::row_moves::open_any;
use super::*;
use crate::screen_form_module::extra_pages::count_box;

const COUNT_1700: &str = "frm1700:txtPg1I37NumberOfAttachments";

/// The forms with no line: four print no count box, 1701MS's takes no typing
/// (it files 00), and 2551Q's Item 5 counts BIR's own Schedule 1 continuation
/// sheets.
const NO_LINE: &[&str] = &["0619E", "0619F", "1701MS", "2307", "2550Q", "2551Q"];

fn employer(row: &str) -> String {
    format!("frm1700:txtPg2I{row}PartVIEmployerName1")
}

/// A 1700 with four employers, and the rows it takes past them.
fn four_employers() -> Value {
    let opened = open("1700", 0);
    let mut edits = Map::new();
    for row in ["1", "2", "3", "4"] {
        edits.insert(employer(row), json!(format!("Employer {row}")));
    }
    let answer = fill("1700", &opened["draft"], Value::Object(edits));
    assert_eq!(answer["rejected"], json!({}));
    answer["draft"].clone()
}

fn labels(answer: &Value) -> Vec<String> {
    answer["extra_pages"]["labels"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|label| label.as_str().unwrap().to_string())
        .collect()
}

/// Check's messages but those about an employer row.
fn messages_but_the_rows(answer: &Value) -> Vec<Value> {
    answer["errors"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|error| !error["field"].as_str().unwrap().starts_with("employers["))
        .cloned()
        .collect()
}

/// The lettered page names the filled sheet of `draft` prints, in order.
fn printed_labels(code: &str, draft: &Value) -> Vec<String> {
    let slug = crate::bir_module::print_slug_for(code).unwrap();
    let (fields, _, _) = with_database(|db| print_map(db, kind_of(code).unwrap(), draft)).unwrap();
    let sheet = bir_sheet::embedded_sheet(slug).unwrap();
    let filled = bir_sheet::fill_sheet(&sheet, &fields).unwrap();
    filled
        .papers
        .iter()
        .flat_map(|paper| &paper.pages)
        .filter_map(|page| {
            page.captions.iter().find_map(|caption| {
                let words: Vec<&str> = caption.text.split_whitespace().collect();
                let at = words.iter().position(|word| *word == "Page")?;
                let number = words.get(at + 1)?;
                let (digits, letters) = number.split_once('-')?;
                (digits.bytes().all(|byte| byte.is_ascii_digit())
                    && letters.bytes().all(|byte| byte.is_ascii_uppercase()))
                .then(|| format!("Page {number}"))
            })
        })
        .collect()
}

/// Every form but six has its count box: a box the page draws and the filer
/// types in. A new return, with no row added, has no line.
#[test]
fn the_line_stands_under_a_box_the_filer_types_in() {
    setup();
    let mut without = BTreeSet::new();
    let mut locked = Vec::new();
    for form in schema() {
        let code = form["c"].as_str().unwrap();
        let Some(key) = count_box(code) else {
            without.insert(code);
            continue;
        };
        assert!(schema_keys(code).contains(key), "{code} draws {key}");
        let opened = open_any(code);
        if opened["locks"].get(key).is_some() {
            locked.push(code);
        }
        assert_eq!(opened["extra_pages"], Value::Null, "{code}");
    }
    assert!(locked.is_empty(), "locked: {locked:?}");
    assert_eq!(without, NO_LINE.iter().copied().collect());
}

/// 1700: employers are added until two lettered pages print. At every step
/// the labels are those of the filled form, and the return is as the filer
/// typed it: the count box stays empty and only the added rows bring messages.
#[test]
fn the_labels_are_the_printed_ones_and_the_return_stays_as_typed() {
    setup();
    let mut draft = four_employers();
    let four = validated("1700", &draft);
    let messages = messages_but_the_rows(&four);
    let mut seen = BTreeSet::from([labels(&four).len()]);
    for n in 2..=60 {
        let answer = fill(
            "1700",
            &draft,
            json!({ employer(&format!("4_{n}")): format!("Added {n}") }),
        );
        assert_eq!(answer["rejected"], json!({}), "row 4_{n}");
        draft = answer["draft"].clone();
        let checked = validated("1700", &draft);
        let told = labels(&checked);
        assert_eq!(told, printed_labels("1700", &draft), "{n} rows");
        if !told.is_empty() {
            assert_eq!(checked["extra_pages"]["key"], COUNT_1700);
        }
        assert_eq!(checked["values"][COUNT_1700], "");
        assert_eq!(messages_but_the_rows(&checked), messages, "{n} rows");
        assert!(checked["draft"].get("extra_pages").is_none());
        if seen.insert(told.len()) {
            eprintln!("4_{n}: {told:?}");
        }
        if told.len() >= 2 {
            break;
        }
    }
    assert_eq!(seen, BTreeSet::from([0, 1, 2]));
}

/// A return that is no longer a Draft takes no count, so it has no line.
#[test]
fn a_queued_return_has_no_line() {
    setup();
    let mut draft = four_employers();
    for n in 2..=60 {
        draft = fill(
            "1700",
            &draft,
            json!({ employer(&format!("4_{n}")): "Added" }),
        )["draft"]
            .clone();
        if !labels(&validated("1700", &draft)).is_empty() {
            break;
        }
    }
    assert!(!labels(&validated("1700", &draft)).is_empty());
    draft["status"] = json!("Queued");
    assert_eq!(validated("1700", &draft)["extra_pages"], Value::Null);
}
