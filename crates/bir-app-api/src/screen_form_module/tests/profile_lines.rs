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

/// What the native print puts in `cells`, in their order, and what each other
/// box of its pages prints, spaces aside.
fn on_paper(
    slug: &str,
    fields: &BTreeMap<String, String>,
    cells: &[String],
) -> (String, Vec<String>) {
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
    (squeezed(&lines), others)
}

/// A name or address of the profile longer than the paper's lines is filed
/// under BIR's keys, 100 letters a line on 1702RT and whole on line 1 of
/// 1702MX as BIR's page loads it, and the check takes it. The paper prints
/// every letter over the lines of page 1. A smaller box that repeats it on a
/// later page prints it whole too, or ends in "..."; no box cuts it unsaid.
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
            // The later pages' small boxes take the same name.
            let is_name = path.contains("name");
            if is_name {
                set_draft_path(&mut draft, "/taxpayer_name", json!(text));
            }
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
            let (printed, others) = on_paper(slug, &fields, &cells);
            let whole = squeezed(&text);
            assert_eq!(printed, whole, "{case}: page 1's lines");
            let repeats: Vec<&String> = others
                .iter()
                .filter(|other| other.starts_with(&whole[..12]))
                .collect();
            assert_eq!(repeats.len(), if is_name { 3 } else { 0 }, "{case}");
            for repeat in &repeats {
                assert!(
                    **repeat == whole || repeat.ends_with("..."),
                    "{case}: a later page cuts it to {repeat}"
                );
            }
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
    let (printed, _) = on_paper(slug, &fields, &cells);
    let whole = squeezed(&text);
    assert_eq!(printed, whole, "item 9's lines");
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
        ("1702MX", 0, MX_ADDRESS[0]),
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

/// Give the tax profile a registered name and address.
fn set_profile_lines(name: &str, address: &str) {
    with_database(|db| {
        let mut profile = db
            .get_profile_by_tin(TIN)
            .map_err(|error| HostError::new(error.to_string()))?
            .expect("profile");
        profile.full_name = name.into();
        profile.registered_address = address.into();
        db.save_profile(profile)
            .map(|_| ())
            .map_err(|error| HostError::new(error.to_string()))
    })
    .unwrap();
}

/// Rewrite the stored return `id`.
fn rewrite(id: i64, change: impl FnOnce(&mut Value)) {
    let mut stored: Value = serde_json::from_str(&raw_row(id).1).unwrap();
    change(&mut stored);
    raw_exec(
        "UPDATE form_drafts SET data_json = ?1 WHERE id = ?2",
        &[&serde_json::to_string(&stored).unwrap(), &id.to_string()],
    );
}

/// What opening a return says about text under a name or address.
fn said(opened: &Value) -> Vec<String> {
    opened["notes"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|note| note["text"].as_str())
        .filter(|text| text.contains("held other text"))
        .map(str::to_string)
        .collect()
}

/// A stored draft whose name or address the filer typed on into the later
/// lines opens with one text holding all of it, says nothing was removed, and
/// keeps it when the profile changes later.
#[test]
fn a_stored_text_typed_over_its_lines_opens_as_one() {
    for (code, keys, first, lines) in [
        (
            "1702MX",
            MX_ADDRESS,
            "/registered_address",
            "/registered_address_lines",
        ),
        (
            "1702MX",
            MX_NAME,
            "/taxpayer_name",
            "/registered_name_lines",
        ),
        (
            "1702RT",
            RT_NAME,
            "/registered_name_lines/0",
            "/registered_name_lines",
        ),
    ] {
        for edited in [keys[0], keys[1]] {
            setup();
            let id = save(code, &open(code, 0)["draft"])["id"].as_i64().unwrap();
            rewrite(id, |stored| {
                stored["profile_edits"] = json!([edited]);
                set_draft_path(stored, first, json!("12 MABINI ST"));
                set_draft_path(stored, &format!("{lines}/1"), json!("BARANGAY UNO"));
                set_draft_path(stored, &format!("{lines}/2"), json!("MAKATI CITY"));
            });
            let whole = "12 MABINI ST BARANGAY UNO MAKATI CITY";
            let opened = open(code, 0);
            assert_eq!(
                opened["draft"].pointer(first),
                Some(&json!(whole)),
                "{edited}"
            );
            assert_eq!(said(&opened), Vec::<String>::new(), "{edited}");
            let saved = save(code, &opened["draft"]);
            let map = agent::field_map(kind_of(code).unwrap(), &saved["draft"]).unwrap();
            assert_eq!(
                keys.map(|key| map[key].as_str()),
                [whole, "", ""],
                "{edited}"
            );
            set_profile_lines("ACME, INC.", "1 NEW ROAD, PASIG CITY");
            let later = open(code, 0);
            assert_eq!(
                later["draft"].pointer(first),
                Some(&json!(whole)),
                "{edited}: kept"
            );
            assert_eq!(said(&later), Vec::<String>::new(), "{edited}");
        }
    }
}

/// A stored 1601C address whose first line is exactly 100 letters, the last of
/// a word: typed on the return it takes a space before line 2, and a file's
/// own cut takes none. On a draft with its profile baseline and on one without.
#[test]
fn a_typed_1601c_line_of_a_hundred_letters_keeps_its_space() {
    let line = format!("{} STREET", "A".repeat(93));
    assert_eq!(line.chars().count(), 100);
    for (typed, between) in [(true, " "), (false, "")] {
        for baseline in [true, false] {
            setup();
            let id = save("1601C", &open("1601C", 4)["draft"])["id"]
                .as_i64()
                .unwrap();
            rewrite(id, |stored| {
                set_draft_path(stored, "/registered_address", json!(line));
                set_draft_path(stored, "/registered_address_2", json!("MAKATI CITY"));
                stored["profile_edits"] = if typed {
                    json!(["frm1601c:txtAddress"])
                } else {
                    json!([])
                };
                if !baseline {
                    stored["profile_baseline"] = json!({});
                }
            });
            let whole = format!("{line}{between}MAKATI CITY");
            let opened = open("1601C", 4);
            let saved = save("1601C", &opened["draft"]);
            for draft in [&opened["draft"], &saved["draft"]] {
                assert_eq!(
                    draft["registered_address"], whole,
                    "typed {typed}, baseline {baseline}"
                );
                assert_eq!(draft["registered_address_2"], "");
            }
        }
    }
}

/// On 1702MX a later line that repeats the first line's last words stays, and
/// text typed after a file's joined lines does not bring them back: on a draft
/// with its profile baseline and on one without.
#[test]
fn a_1702mx_text_takes_its_stored_lines_once() {
    for (first, list) in [
        ("/registered_address", "/registered_address_lines"),
        ("/taxpayer_name", "/registered_name_lines"),
    ] {
        for (text, lines, whole) in [
            (
                "12 RIZAL ST SAN JUAN",
                ["12 RIZAL ST SAN JUAN", "SAN JUAN", ""],
                "12 RIZAL ST SAN JUAN SAN JUAN",
            ),
            (
                "12 MABINI ST BARANGAY UNO MAKATI CITY 1200",
                ["12 MABINI ST", "BARANGAY UNO", "MAKATI CITY"],
                "12 MABINI ST BARANGAY UNO MAKATI CITY 1200",
            ),
        ] {
            for baseline in [true, false] {
                setup();
                let id = save("1702MX", &open("1702MX", 0)["draft"])["id"]
                    .as_i64()
                    .unwrap();
                rewrite(id, |stored| {
                    set_draft_path(stored, first, json!(text));
                    set_draft_path(stored, list, json!(lines));
                    if !baseline {
                        stored["profile_baseline"] = json!({});
                    }
                });
                let opened = open("1702MX", 0);
                let drafts = [
                    opened["draft"].clone(),
                    save("1702MX", &opened["draft"])["draft"].clone(),
                    open("1702MX", 0)["draft"].clone(),
                ];
                for draft in drafts {
                    assert_eq!(
                        draft.pointer(first),
                        Some(&json!(whole)),
                        "{first}, baseline {baseline}"
                    );
                }
            }
        }
    }
}

/// A profile's name or address of exactly 100 letters is whole on line 1:
/// other text under it is not taken for the rest of a cut line, and the
/// page says that it went.
#[test]
fn a_name_or_address_of_exactly_a_hundred_letters_takes_no_later_line() {
    let text = address_of(100);
    assert_eq!(text.chars().count(), 100);
    for (code, period, path, head) in [
        ("1702RT", 0, "/registered_name_lines/1", RT_NAME[0]),
        ("1702RT", 0, "/registered_address_lines/1", RT_ADDRESS[0]),
        ("1702MX", 0, "/registered_name_lines/1", MX_NAME[0]),
        ("1702MX", 0, "/registered_address_lines/1", MX_ADDRESS[0]),
        ("1601C", 4, "/registered_address_2", "frm1601c:txtAddress"),
    ] {
        setup();
        set_profile_lines(&text, &text);
        let id = save(code, &open(code, period)["draft"])["id"]
            .as_i64()
            .unwrap();
        rewrite(id, |stored| {
            set_draft_path(stored, path, json!("OTHER TEXT"))
        });
        let opened = open(code, period);
        assert_eq!(opened["draft"].pointer(path), Some(&json!("")), "{path}");
        assert_eq!(
            combs::pool_texts(kind_of(code).unwrap(), &opened["draft"])
                .get(head)
                .cloned()
                .unwrap_or_else(|| opened["values"][head].clone()),
            json!(text),
            "{code} {path}"
        );
        assert_eq!(said(&opened).len(), 1, "{code} {path}: {}", opened["notes"]);
    }
}

/// An amendment of a return filed with text on the later lines keeps every word
/// of it, from its opening to its first save. The filed return stays as it was
/// filed.
#[test]
fn an_amendment_keeps_every_later_line_of_the_filed_return() {
    for (code, period, path) in [
        ("1702RT", 0, "/registered_name_lines/1"),
        ("1702RT", 0, "/registered_address_lines/1"),
        ("1702MX", 0, "/registered_name_lines/1"),
        ("1702MX", 0, "/registered_address_lines/1"),
        ("1601C", 4, "/registered_address_2"),
    ] {
        setup();
        let kind = kind_of(code).unwrap();
        let id = store_filed(code, &open(code, period)["draft"], "Submitted");
        rewrite(id, |stored| {
            set_draft_path(stored, path, json!("OTHER TEXT"))
        });
        let filed = raw_row(id).1;
        let amended = call_async(
            "screen_form_amend",
            vec![TIN.into(), code.into(), YEAR.into(), period.into()],
        )
        .unwrap_or_else(|error| panic!("{code} {path}: {error}"));
        assert_eq!(raw_row(id).1, filed, "{code} {path}: the filed return");
        let touched = fill(code, &amended["draft"], json!({}));
        let saved = save(code, &touched["draft"]);
        let opened = open(code, period);
        for draft in [
            &amended["draft"],
            &touched["draft"],
            &saved["draft"],
            &opened["draft"],
        ] {
            let kept = agent::field_map(kind, draft)
                .unwrap()
                .values()
                .any(|value| value.contains("OTHER TEXT"));
            assert!(kept, "{code} {path}: gone");
        }
        assert_eq!(said(&opened), Vec::<String>::new(), "{code} {path}");
    }
}

/// What each box of page 1 prints, in the sheet's order, spaces aside.
fn page_one(kind: AgentFormKind, draft: &Value) -> Vec<String> {
    let slug = crate::bir_module::print_slug_for(kind.form_code()).expect("a sheet");
    let (fields, _, _) = with_database(|db| print_map(db, kind, draft)).expect("a print map");
    let sheet = bir_sheet::embedded_sheet(slug).expect("a sheet");
    let filled = bir_sheet::fill_sheet(&sheet, &fields).expect("prints");
    filled.papers[0].pages[0]
        .cells
        .iter()
        .map(|cell| {
            let text: String = cell.runs.iter().map(|run| run.text.text.as_str()).collect();
            squeezed(&text)
        })
        .collect()
}

/// The page 1 boxes that do not hold the longest name or address the return
/// takes, all of them the long-text change's (texts whole in taller rows, no
/// additional sheet): each leaves this list when its box prints it whole.
const CUT_ON_PAGE_ONE: &[&str] = &[
    "0605 frm0605:txtAddress",
    "1604E frm1604e:txtAddress",
    "1606 frm1606:txtBuyerAddress",
    "1606 frm1606:txtBuyerName",
    "1606 frm1606:txtSellerAddress",
    "1606 frm1606:txtSellerName",
    "1700 frm1700:txtPg1I21SpouseName",
    "1706 frm1706:txtBuyerAddress",
    "1706 frm1706:txtBuyerName",
    "1706 frm1706:txtSellerAddress",
    "1706 frm1706:txtSellerName",
    "1707 frm1707:txtPg1I6SellerName0",
    "1707 frm1707:txtPg1I6SellerName1",
    "1707 frm1707:txtPg1I6SellerName2",
    "1707 frm1707:txtPg1I7BuyerName0",
    "1707 frm1707:txtPg1I7BuyerName1",
    "1707 frm1707:txtPg1I7BuyerName2",
    "1800 frm1800v2018:txtDoneeNameA",
    "1800 frm1800v2018:txtDoneeNameB",
    "1800 frm1800v2018:txtDoneeNameC",
    "1800 frm1800v2018:txtDoneeNameD",
    "1800 frm1800v2018:txtDoneeNameE",
    "1801 frm1801v2018:registeredAddress_1",
    "2200AN frm2200ANv2018:txtAddress",
    "2307 frm2307:txtPayeeAddress",
    "2307 frm2307:txtPayeeForeignAddress",
    "2307 frm2307:txtPayeeName",
    "2307 frm2307:txtPayorAddress",
    "2307 frm2307:txtPayorName",
    "2550M frm2550m:txtAddress",
];
/// Name and address boxes that take no text on a new return, by family and
/// count: rows past the ones the page opens, most of them of a later page, and
/// 0605's box with no field of the return. The test prints every one by its
/// whole key.
const CLOSED: &[(&str, usize)] = &[
    ("0605 frm#:txtOthersName", 1),
    ("1600WP frm#WP:dtSched:txtFullname#", 10),
    ("1700 frm#:txtPg#I#_#PartVIEmployerName#", 24),
    ("1701 frm#:txtPg#IShed#a_#TPName", 2),
    ("2550M txtNameAgent#", 5),
    ("2550M txtNameAgentSch#", 5),
    ("2550M txtNameMillerSch#", 5),
    ("2550M txtNameTaxPayerSch#", 5),
    ("2550Q txtNameOfMiller#", 10),
    ("2550Q txtNameOfTaxpayer#", 10),
    ("2550Q txtNameWithHoldingAgent#", 10),
];
/// Boxes of the page that page 1 of the paper has no cell for, the same way.
const NOT_ON_PAGE_ONE: &[(&str, usize)] = &[
    ("1701MS frm#MS:printedName", 1),
    ("1706 frm#:txtSellerRAddress", 1),
    ("1707 frm#:ProfileAddress#", 1),
    ("1707 frm#:ProfileName", 1),
    ("1707A frm#Av#:txtS#C#NameOfCorporateStock_#", 20),
    ("1801 frm#v#:sched#Address_#", 5),
    ("1801 frm#v#:sched#Name_#", 5),
    ("2000OT frm#OT:sched#B:txtNameOfCorpStock#", 10),
];

/// How many boxes of each family (`printed_dates::family`) `keys` names.
fn families(keys: &[(&str, String)]) -> Vec<(String, usize)> {
    let mut counts: BTreeMap<String, usize> = BTreeMap::new();
    for (code, key) in keys {
        *counts
            .entry(super::printed_dates::family(code, key))
            .or_default() += 1;
    }
    counts.into_iter().collect()
}

fn named(list: &[(&str, usize)]) -> Vec<(String, usize)> {
    list.iter()
        .map(|(family, count)| (family.to_string(), *count))
        .collect()
}

/// The answers that open a name box of page 1.
const OPENED_BY: &[(&str, &[(&str, &str)])] = &[
    (
        "frm1700:txtPg1I21SpouseName",
        &[
            ("frm1700:rdoPg1I15CivilStatusM", "true"),
            ("frm1700:rdoPg1I16SpouseHasIncomeY", "true"),
            ("frm1700:rdoPg1I17FilingStatusJ", "true"),
        ],
    ),
    (
        "frm1701A:txtSpouseName",
        &[
            ("frm1701A:optCivilStatus_2", "true"),
            ("frm1701A:optSpouseIncome_1", "true"),
            ("frm1701A:optFilingStatus_1", "true"),
        ],
    ),
    ("frm2000:txtOtherName", &[("frm2000:optParty_1", "true")]),
    (
        "frm1701q:txtSpouseName",
        &[(rows_income_q::CIVIL_STATUS, "Married")],
    ),
    (
        "frm1701MS:txtTaxpayerNo8b",
        &[
            ("frm1701MS:civilStatus", "Married"),
            ("frm1701MS:txtIfMarriedJointlyNo5", "true"),
        ],
    ),
];

/// The sheet's page a printed key stands on, by the form's own joins.
fn page_of(joins: &Value, key: &str) -> Option<bool> {
    joins["joins"]
        .as_array()?
        .iter()
        .find(|join| join["writer_key"] == key)
        .and_then(|join| join["html_id"].as_str())
        .map(|id| id.starts_with("p1c"))
}

/// On all 44 forms, page 1 prints every letter of the longest name or address
/// (up to 300 letters) each of its boxes takes and the return's own check
/// accepts. The boxes it does not reach or that cannot hold it are named
/// above; what page 1 cuts is not whole, even when the rest prints elsewhere.
#[test]
fn page_one_prints_every_name_and_address_whole_on_every_form() {
    setup();
    let (mut cut, mut closed, mut elsewhere) = (Vec::new(), Vec::new(), Vec::new());
    let mut without = Vec::new();
    for kind in AgentFormKind::all() {
        let code = kind.form_code();
        let slug = crate::bir_module::print_slug_for(code).expect("a sheet");
        let joins: Value = serde_json::from_str(
            &std::fs::read_to_string(format!(
                "{}/../../html-frozen/{slug}/writer-cells.json",
                env!("CARGO_MANIFEST_DIR")
            ))
            .unwrap(),
        )
        .unwrap();
        let opened = open(code, page_period_of(code));
        let pools = combs::pools(code);
        let mut whole = 0;
        for (key, t) in screen_types(code) {
            let lower = key.to_ascii_lowercase();
            let named = ["name", "nme", "address", "taxpayerno8"]
                .iter()
                .any(|word| lower.contains(word));
            let later_line = pools.values().any(|pool| pool.keys[1..].contains(&key));
            let on_page = page_of(&joins, &key);
            if t != "text"
                || !named
                || lower.contains("mail")
                || later_line
                || on_page == Some(false)
            {
                continue;
            }
            let mut draft = opened["draft"].clone();
            for (answer, value) in OPENED_BY
                .iter()
                .filter(|(opens, _)| *opens == key)
                .flat_map(|(_, answers)| *answers)
            {
                let opened = fill(code, &draft, json!({ *answer: value }));
                assert_eq!(opened["rejected"], json!({}), "{code} {answer}");
                draft = opened["draft"].clone();
            }
            let accepted = validated(code, &draft)["errors"].clone();
            let most = field_length(code, &key).map_or(300, |most| most.min(300) as usize);
            let mut typed = None;
            let mut longest = None;
            for length in [most, 160, 150, 100, 50] {
                if length > most {
                    continue;
                }
                let text = address_of(length).replace("UNIT", "ZQXJ");
                let filled = fill_unlocked(code, &draft, json!({ &key: text }), &[&key]);
                if filled["rejected"] != json!({}) {
                    break;
                }
                let errors = validated(code, &filled["draft"])["errors"].clone();
                let more = |list: &Value| list.as_array().map_or(0, Vec::len);
                // A second seller is asked for more than a name: with no length
                // the check accepts, the longest the box takes.
                longest = longest.or_else(|| Some((text.clone(), filled["draft"].clone())));
                if more(&errors) <= more(&accepted) {
                    typed = Some((text, filled["draft"].clone()));
                    break;
                }
            }
            let Some((text, filled)) = typed.or(longest) else {
                closed.push((code, key));
                continue;
            };
            let shown: String = page_one(kind, &filled)
                .into_iter()
                .zip(page_one(kind, &draft))
                .filter(|(now, was)| now != was)
                .map(|(now, _)| now)
                .collect();
            if shown.is_empty() {
                elsewhere.push((code, key));
            } else if shown.contains(&squeezed(&text)) {
                whole += 1;
            } else {
                println!("{code} {key} ({}): {shown}", text.len());
                cut.push(format!("{code} {key}"));
            }
        }
        println!("{code}: {whole} name and address boxes whole on page 1");
        if whole == 0 {
            without.push(code);
        }
    }
    println!("without: {without:?}");
    println!("closed: {closed:#?}\nelsewhere: {elsewhere:#?}\ncut: {cut:#?}");
    cut.sort();
    assert_eq!(cut, CUT_ON_PAGE_ONE, "names and addresses page 1 cuts");
    assert_eq!(
        without,
        ["1606", "1706", "1707"],
        "no box whole on page 1 (all of theirs are named above)"
    );
    assert_eq!(families(&closed), named(CLOSED), "boxes that take no text");
    assert_eq!(
        families(&elsewhere),
        named(NOT_ON_PAGE_ONE),
        "boxes with no cell on page 1"
    );
}
