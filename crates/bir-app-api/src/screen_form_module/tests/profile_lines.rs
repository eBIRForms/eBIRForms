//! A registered name or address of the tax profile is one box on the page,
//! whatever number of lines the paper prints it on (the owner's finding of
//! 2026-12-20 on 1702RT and 1702MX item 8).

use super::*;

const RT_NAME: [&str; 3] = [
    "frm1702RT:txtPg1Pt1I8Name1",
    "frm1702RT:txtPg1Pt1I8Name2",
    "frm1702RT:txtPg1Pt1I8Name3",
];
const RT_ADDRESS: [&str; 3] = [
    "frm1702RT:txtPg1Pt1I9Address1",
    "frm1702RT:txtPg1Pt1I9Address2",
    "frm1702RT:txtPg1Pt1I9Address3",
];
const MX_NAME: [&str; 3] = [
    "frm1702MX:txtPg1Pt1I9RegisteredName",
    "frm1702MX:txtPg1Pt1I9RegisteredName2",
    "frm1702MX:txtPg1Pt1I9RegisteredName3",
];
const MX_ADDRESS: [&str; 3] = [
    "frm1702MX:txtPg1Pt1I10RegisteredAddress",
    "frm1702MX:txtPg1Pt1I10RegisteredAddress2",
    "frm1702MX:txtPg1Pt1I10RegisteredAddress3",
];

/// The text boxes one item of the page draws for a registered name or an
/// address, by key.
fn name_and_address_boxes(code: &str) -> Vec<(String, Vec<String>)> {
    schema_entry(code).unwrap()["parts"]
        .as_array()
        .into_iter()
        .flatten()
        .flat_map(|part| part["items"].as_array().into_iter().flatten())
        .flat_map(|item| {
            let of = |words: &[&str]| -> Vec<String> {
                item["f"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter(|field| field["t"] == "text")
                    .filter_map(|field| field["k"].as_str())
                    .filter(|key| {
                        let key = key.to_ascii_lowercase();
                        !key.contains("mail") && words.iter().any(|word| key.contains(word))
                    })
                    .map(str::to_string)
                    .collect()
            };
            let item_name = format!("{} {}", item["no"], item["l"]);
            [
                (
                    format!("{item_name}: name"),
                    // 1701MS keys its taxpayer's name 8a (8b is the spouse's).
                    of(&[
                        "registeredname",
                        "taxpayername",
                        "i8name",
                        "regname",
                        "taxpayerno8a",
                    ]),
                ),
                (format!("{item_name}: address"), of(&["address"])),
            ]
        })
        .filter(|(_, keys)| !keys.is_empty())
        .collect()
}

/// On every form, an item asks for a registered name or an address in one
/// box: no second box of the same item takes text.
#[test]
fn every_form_takes_a_registered_name_or_address_in_one_box() {
    setup();
    let mut twice = Vec::new();
    let mut without = Vec::new();
    for kind in AgentFormKind::all() {
        let code = kind.form_code();
        let boxes = name_and_address_boxes(code);
        if boxes.is_empty() {
            without.push(code);
        }
        let opened = open(code, page_period_of(code));
        for (item, keys) in boxes {
            let taken: Vec<&String> = keys
                .iter()
                .filter(|key| {
                    let typed =
                        fill_unlocked(code, &opened["draft"], json!({ *key: "ZQXJ 12" }), &[key]);
                    typed["rejected"] == json!({})
                })
                .collect();
            if taken.len() > 1 {
                twice.push(format!("{code} {item}: {taken:?}"));
            }
        }
    }
    assert!(twice.is_empty(), "{twice:#?}");
    assert!(
        without.is_empty(),
        "no name or address box found: {without:?}"
    );
}

/// Items 8 and 9 of 1702RT and 1702MX: one box, filled from the tax profile
/// and locked; the later lines are not on the page and take no text.
#[test]
fn the_corporate_returns_name_and_address_are_one_locked_box() {
    setup();
    for (code, lines) in [
        ("1702RT", RT_NAME),
        ("1702RT", RT_ADDRESS),
        ("1702MX", MX_NAME),
        ("1702MX", MX_ADDRESS),
    ] {
        let opened = open(code, 0);
        let pools = combs::pools(code);
        assert_eq!(pools[lines[0]].keys, lines, "{code}");
        assert!(opened["locks"][lines[0]].is_string(), "{code} {}", lines[0]);
        for line in &lines[1..] {
            let refused = fill_unlocked(code, &opened["draft"], json!({ *line: "OTHER" }), &[line]);
            assert!(refused["rejected"][line].is_string(), "{code} {line}");
        }
    }
}

/// What the native print puts in `cells`, in their order, what each other box
/// of its pages prints, and what its added pages print, spaces aside.
fn on_paper(
    slug: &str,
    fields: &BTreeMap<String, String>,
    cells: &[String],
) -> (String, Vec<String>, String) {
    let sheet = bir_sheet::embedded_sheet(slug).expect("a sheet");
    let filled = bir_sheet::fill_sheet(&sheet, fields).expect("prints");
    let runs = |cell: &bir_sheet::FilledCell| -> String {
        cell.runs.iter().map(|run| run.text.text.as_str()).collect()
    };
    let lines: String = cells
        .iter()
        .flat_map(|id| {
            filled
                .papers
                .iter()
                .flat_map(|paper| &paper.pages)
                .flat_map(|page| &page.cells)
                .filter(move |cell| cell.cell.id == *id)
        })
        .map(runs)
        .collect();
    let others = filled
        .papers
        .iter()
        .flat_map(|paper| &paper.pages)
        .flat_map(|page| &page.cells)
        .filter(|cell| !cells.contains(&cell.cell.id))
        .map(|cell| squeezed(&runs(cell)))
        .collect();
    let added: String = filled
        .papers
        .iter()
        .flat_map(|paper| &paper.strips)
        .flat_map(|strip| {
            let captions = strip.captions.iter().map(|caption| caption.text.clone());
            captions.chain(strip.cells.iter().map(runs))
        })
        .collect();
    (squeezed(&lines), others, squeezed(&added))
}

/// A name or address of the profile longer than the paper's lines is filed
/// under BIR's keys, 100 letters a line on 1702RT and whole on line 1 of
/// 1702MX as BIR's page loads it, and the check takes it. The paper prints
/// every letter: whole over the lines, or on the additional sheet. A smaller
/// box that repeats it on a later page prints it whole too, or ends in "..."
/// with the whole text on the additional sheet; no box cuts it unsaid.
#[test]
fn a_long_name_or_address_is_filed_and_printed_whole() {
    setup();
    for (code, lines, path, lengths) in [
        (
            "1702RT",
            RT_NAME,
            "/registered_name_lines/0",
            &[81, 99, 300][..],
        ),
        (
            "1702RT",
            RT_ADDRESS,
            "/registered_address_lines/0",
            &[63, 300][..],
        ),
        ("1702MX", MX_NAME, "/taxpayer_name", &[81, 99, 300][..]),
        ("1702MX", MX_ADDRESS, "/registered_address", &[63, 300][..]),
    ] {
        let kind = kind_of(code).unwrap();
        let slug = crate::bir_module::print_slug_for(code).unwrap();
        let opened = open(code, 0);
        let cells = print_cells_of(slug, &lines.map(str::to_string));
        for &length in lengths {
            let case = format!("{code} {path} {length}");
            let text = address_of(length);
            let mut draft = opened["draft"].clone();
            set_draft_path(&mut draft, path, json!(text));
            agent::compute(kind, &mut draft).unwrap();
            assert_eq!(
                validated(code, &draft)["errors"],
                validated(code, &opened["draft"])["errors"],
                "{case}"
            );
            let map = agent::field_map(kind, &draft).unwrap();
            let filed = lines.map(|key| map[key].clone());
            let expected = if code == "1702RT" && length > 100 {
                [&text[..100], &text[100..200], &text[200..]].map(str::to_string)
            } else {
                [text.clone(), String::new(), String::new()]
            };
            assert_eq!(filed, expected, "{case}");
            let (fields, _, _) = with_database(|db| print_map(db, kind, &draft)).unwrap();
            let (printed, others, added) = on_paper(slug, &fields, &cells);
            let whole = squeezed(&text);
            let repeats: Vec<&String> = others
                .iter()
                .filter(|other| other.starts_with(&whole[..12]))
                .collect();
            for repeat in &repeats {
                assert!(
                    **repeat == whole || repeat.ends_with("..."),
                    "{case}: a later page cuts it to {repeat}"
                );
            }
            let shortened = printed != whole || repeats.iter().any(|repeat| **repeat != whole);
            let on_added = added.matches(&whole).count();
            println!(
                "{case}: over the lines {}, repeated on later pages {}, in full on the added pages {on_added}",
                if printed == whole {
                    "whole"
                } else {
                    "shortened"
                },
                repeats.len(),
            );
            assert_eq!(
                on_added > 0,
                shortened,
                "{case}: the lines print {printed}, later pages {repeats:?}, the added pages {added}"
            );
        }
    }
}

/// 1601C's item 9 the same way: an address of 150 letters is filed 100 and
/// 50 letters and prints whole over its two lines.
#[test]
fn a_long_1601c_address_is_filed_and_printed_whole() {
    setup();
    let kind = kind_of("1601C").unwrap();
    let slug = crate::bir_module::print_slug_for("1601C").unwrap();
    let opened = open("1601C", 7);
    let text = address_of(150);
    let mut draft = opened["draft"].clone();
    set_draft_path(&mut draft, "/registered_address", json!(text));
    agent::compute(kind, &mut draft).unwrap();
    assert_eq!(
        validated("1601C", &draft)["errors"],
        validated("1601C", &opened["draft"])["errors"]
    );
    let map = agent::field_map(kind, &draft).unwrap();
    assert_eq!(map["frm1601c:txtAddress"], text[..100]);
    assert_eq!(map["frm1601c:txtAddress2"], text[100..]);
    let (fields, _, _) = with_database(|db| print_map(db, kind, &draft)).unwrap();
    let cells = print_cells_of(
        slug,
        &["derived:address_line1", "derived:line:address_line2"].map(str::to_string),
    );
    let (printed, _, added) = on_paper(slug, &fields, &cells);
    let whole = squeezed(&text);
    let on_added = added.matches(&whole).count();
    assert!(
        (printed == whole && on_added == 0) || (printed != whole && on_added == 1),
        "the lines print {printed}, the added pages {added}"
    );
}

/// A stored draft with other text on a later line keeps the profile's name
/// and address, and says once that the other text went.
#[test]
fn other_text_on_a_later_line_goes_and_is_said_once() {
    setup();
    for (period, code, path, said) in [
        (
            0,
            "1702RT",
            "/registered_name_lines/1",
            "Item 8 held other text",
        ),
        (
            0,
            "1702MX",
            "/registered_name_lines/2",
            "Item 8 held other text",
        ),
        (
            0,
            "1702MX",
            "/registered_address_lines/1",
            "Item 9 held other text",
        ),
        (
            4,
            "1601C",
            "/registered_address_2",
            "Item 9 held other text",
        ),
    ] {
        let opened = open(code, period);
        let saved = save(code, &opened["draft"]);
        let id = saved["id"].as_i64().expect("saved draft id");
        let mut stored = saved["draft"].clone();
        set_draft_path(&mut stored, path, json!("OTHER TEXT"));
        let bytes = serde_json::to_string(&stored).unwrap();
        raw_exec(
            "UPDATE form_drafts SET data_json = ?1 WHERE id = ?2",
            &[&bytes, &id.to_string()],
        );
        let says = |opened: &Value| {
            opened["notes"]
                .as_array()
                .into_iter()
                .flatten()
                .filter(|note| {
                    note["text"]
                        .as_str()
                        .is_some_and(|text| text.contains(said))
                })
                .filter_map(|note| note["key"].as_str().map(str::to_string))
                .collect::<Vec<_>>()
        };
        let first = open(code, period);
        assert_eq!(
            first["draft"].pointer(path),
            Some(&json!("")),
            "{code} {path}"
        );
        let shown = says(&first);
        assert_eq!(shown.len(), 1, "{code} {path}: {}", first["notes"]);
        call("screen_form_notes_seen", vec![json(json!(shown))]).expect("notes seen");
        assert!(
            says(&open(code, period)).is_empty(),
            "{code} {path}: said once"
        );
    }
}

/// A return that left Draft keeps, shows and files what it was filed with.
#[test]
fn a_filed_return_keeps_its_later_lines() {
    setup();
    for (code, period, lines, path) in [
        ("1702RT", 0, &RT_NAME[..], "/registered_name_lines/1"),
        ("1702MX", 0, &MX_NAME[..], "/registered_name_lines/1"),
        ("1702MX", 0, &MX_ADDRESS[..], "/registered_address_lines/1"),
        (
            "1601C",
            5,
            &["frm1601c:txtAddress", "frm1601c:txtAddress2"][..],
            "/registered_address_2",
        ),
    ] {
        let kind = kind_of(code).unwrap();
        let mut filed = open(code, period)["draft"].clone();
        set_draft_path(&mut filed, path, json!("OTHER TEXT"));
        filed["status"] = json!("Submitted");
        agent::compute(kind, &mut filed).unwrap();
        assert_eq!(filed.pointer(path), Some(&json!("OTHER TEXT")), "{code}");
        assert_eq!(
            agent::field_map(kind, &filed).unwrap()[lines[1]],
            "OTHER TEXT",
            "{code}"
        );
        let shown = combs::pool_texts(kind, &filed)[lines[0]].to_string();
        assert!(shown.contains("OTHER TEXT"), "{code}: {shown}");
    }
}

/// An address the filer edited on this return is kept whole, the profile's
/// own words at its start included, and shortening it says nothing.
#[test]
fn an_address_edited_on_the_return_keeps_every_line() {
    setup();
    for (code, period, head) in [
        ("1702RT", 0, RT_ADDRESS[0]),
        ("1601C", 6, "frm1601c:txtAddress"),
    ] {
        let opened = open(code, period);
        let profile = opened["pools"][head].as_str().unwrap().to_string();
        assert!(!profile.is_empty(), "{code}");
        for more in ["X".repeat(39), "ANNEX BUILDING".to_string()] {
            let typed = format!("{profile} {more}");
            let edited = fill_unlocked(code, &opened["draft"], json!({ head: typed }), &[head]);
            assert_eq!(edited["rejected"], json!({}), "{code}");
            assert_eq!(edited["pools"][head], typed, "{code}");
            let shorter = fill_unlocked(
                code,
                &edited["draft"],
                json!({ head: "1 SHORT ST" }),
                &[head],
            );
            assert_eq!(shorter["pools"][head], "1 SHORT ST", "{code}");
            let notes = shorter["relock_notes"].to_string();
            assert!(!notes.contains("held other text"), "{code}: {notes}");
        }
    }
}
