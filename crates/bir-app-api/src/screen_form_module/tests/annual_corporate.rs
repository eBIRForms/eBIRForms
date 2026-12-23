//! PR 8: the annual corporate income tax returns (1702RT, 1702MX, 1702EX)
//! and 1707A against their printed sheets. The oracles are the frozen
//! sheets' own files (html-frozen/<slug>/writer-cells.json captions and
//! joins, index.html's printed text), the official runtime-control
//! inventories, the official keys, and hand lists from the sheets; never
//! this module's own refusal.

use super::*;

/// `(code, frozen sheet slug, rules package)` of the four forms.
const FORMS: [(&str, &str, &str); 4] = [
    ("1702RT", "1702rt-2018c", "1702rt-v2018c"),
    ("1702MX", "1702mx-2018c", "1702mx-v2018c"),
    ("1702EX", "1702ex-2018", "1702ex-v2018c"),
    ("1707A", "1707a-2021", "1707a-v2021"),
];

fn slug_of(code: &str) -> &'static str {
    FORMS.iter().find(|(c, _, _)| *c == code).unwrap().1
}

fn root() -> String {
    format!("{}/../..", env!("CARGO_MANIFEST_DIR"))
}

fn writer_cells(slug: &str) -> Value {
    let path = format!("{}/html-frozen/{slug}/writer-cells.json", root());
    serde_json::from_str(&std::fs::read_to_string(&path).expect("writer-cells"))
        .expect("writer-cells json")
}

/// The frozen sheet's printed words, one space between text runs.
fn sheet_text(slug: &str) -> String {
    let path = format!("{}/html-frozen/{slug}/index.html", root());
    let html = std::fs::read_to_string(&path).expect("frozen sheet");
    let mut text = String::new();
    let mut tag = false;
    for c in html.chars() {
        match c {
            '<' => {
                tag = true;
                text.push(' ');
            }
            '>' => tag = false,
            _ if !tag => text.push(c),
            _ => {}
        }
    }
    text.replace("&amp;", "&")
        .replace('\u{2019}', "'")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

/// The official runtime's control inventory: id -> disabled at load.
fn disabled_at_load(package: &str) -> BTreeMap<String, bool> {
    let path = format!(
        "{}/rules/forms/{package}/fixtures/runtime-control-inventory-v796.json",
        root()
    );
    let inventory: Value = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    inventory["controls"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|c| Some((c["id"].as_str()?.to_string(), c["disabled"] == true)))
        .collect()
}

/// One drawn box: its part, item number, item label, key and type.
#[derive(Clone, Debug)]
struct Drawn {
    part: String,
    no: String,
    label: String,
    key: String,
    t: String,
}

/// Every drawn box, table cells numbered by their row when the table
/// starts at an item number.
fn drawn(code: &str) -> Vec<Drawn> {
    let form = schema_entry(code).unwrap();
    let mut out = Vec::new();
    for part in form["parts"].as_array().unwrap() {
        let name = part["n"].as_str().unwrap().to_string();
        for item in part["items"].as_array().unwrap() {
            let no = item["no"].as_str().unwrap_or("").to_string();
            let label = item["l"].as_str().unwrap_or("").to_string();
            for field in item["f"].as_array().into_iter().flatten() {
                if field["t"] != "hidden" {
                    out.push(Drawn {
                        part: name.clone(),
                        no: no.clone(),
                        label: label.clone(),
                        key: field["k"].as_str().unwrap().to_string(),
                        t: field["t"].as_str().unwrap().to_string(),
                    });
                }
            }
            for (r, row) in item["keys"].as_array().into_iter().flatten().enumerate() {
                let row_no = item["start"]
                    .as_u64()
                    .map_or(String::new(), |start| (start + r as u64).to_string());
                for (c, key) in row.as_array().unwrap().iter().enumerate() {
                    let col = &item["cols"][c];
                    if col["t"] != "hidden" {
                        out.push(Drawn {
                            part: name.clone(),
                            no: row_no.clone(),
                            label: col["l"].as_str().unwrap_or("").to_string(),
                            key: key.as_str().unwrap().to_string(),
                            t: col["t"].as_str().unwrap().to_string(),
                        });
                    }
                }
            }
        }
    }
    out
}

fn drawn_keys(code: &str) -> BTreeSet<String> {
    drawn(code).into_iter().map(|d| d.key).collect()
}

/// The part and item a key is drawn under.
fn placed(code: &str, key: &str) -> Drawn {
    drawn(code)
        .into_iter()
        .find(|d| d.key == key)
        .unwrap_or_else(|| panic!("{code}: {key} is drawn"))
}

/// The keys drawn under item `no` of `part`, in order.
fn item_keys(code: &str, part: &str, no: &str) -> Vec<String> {
    drawn(code)
        .into_iter()
        .filter(|d| d.part == part && d.no == no)
        .map(|d| d.key)
        .collect()
}

/// The printed item number a caption starts with (`7A`, `14C`, `Item 12A`).
fn printed_number(printed: &str) -> Option<String> {
    let printed = printed.strip_prefix("Item ").unwrap_or(printed);
    let head = printed.split_whitespace().next()?;
    let digits = head.trim_end_matches(|c: char| c.is_ascii_uppercase());
    (!digits.is_empty() && digits.chars().all(|c| c.is_ascii_digit()) && head.len() <= 3)
        .then(|| head.to_string())
}

/// writer-cells.json `(writer key, printed caption)` of every join; a
/// `derived:amount:<control>` join (1702EX) is that control's box.
fn printed_captions(code: &str, slug: &str) -> Vec<(String, String)> {
    let cells = writer_cells(slug);
    [
        "joins",
        "money_joins",
        "xbox_joins",
        "peso_joins",
        "date_joins",
    ]
    .iter()
    .flat_map(|list| cells[*list].as_array().cloned().unwrap_or_default())
    .filter_map(|join| {
        let key = join["writer_key"].as_str()?;
        let key = match key.strip_prefix("derived:amount:") {
            Some(control) => format!("frm{code}:{control}"),
            None => key.to_string(),
        };
        Some((key, join["printed"].as_str()?.to_string()))
    })
    .collect()
}

fn printed(code: &str, draft: &Value) -> BTreeMap<String, String> {
    with_database(|db| print_map(db, kind_of(code)?, draft))
        .unwrap()
        .0
}

/// The print document of `draft` (the in-app preview's own fill).
fn document(code: &str, draft: &Value) -> String {
    bir_print::frozen_html::filled_document(slug_of(code), &printed(code, draft)).unwrap()
}

/// `document` after the app's own print preparation and static field render.
fn app_print_document(code: &str, draft: &Value) -> String {
    let slug = slug_of(code);
    let html = document(code, draft);
    crate::static_html::staticize(&crate::print_sheet::prepare_html_for(slug, &html, true))
}

/// The html cell a writer key's join targets.
fn html_cell(slug: &str, key: &str) -> String {
    let cells = writer_cells(slug);
    ["joins", "money_joins", "xbox_joins", "peso_joins"]
        .iter()
        .flat_map(|list| cells[*list].as_array().cloned().unwrap_or_default())
        .find(|j| j["writer_key"] == key)
        .and_then(|j| {
            ["html_id", "peso_html_id"]
                .iter()
                .find_map(|f| j[*f].as_str().map(str::to_string))
        })
        .unwrap_or_else(|| panic!("{slug}: {key} is joined"))
}

fn validate(code: &str, draft: &Value) -> Value {
    call_async(
        "screen_form_validate",
        vec![code.into(), json(draft.clone())],
    )
    .unwrap()
}

fn messages(validated: &Value) -> Vec<String> {
    validated["errors"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|e| e["message"].as_str().map(str::to_string))
        .collect()
}

/// The page's radio-group answer, the way form_page.js sends it: the
/// picked box true, the others false.
fn pick(keys: &[&str], picked: &str) -> Value {
    Value::Object(
        keys.iter()
            .map(|k| {
                (
                    k.to_string(),
                    json!(if *k == picked { "true" } else { "false" }),
                )
            })
            .collect(),
    )
}

/// R3 (every form): each box the sheet prints under an item number is
/// drawn under that number. The oracle is writer-cells.json's printed
/// captions (a caption starting with its item number).
#[test]
fn pr8_boxes_sit_under_their_printed_item_numbers() {
    for (code, slug, _) in FORMS {
        let boxes = drawn(code);
        let mut checked = 0;
        for (key, caption) in printed_captions(code, slug) {
            let Some(number) = printed_number(&caption) else {
                continue;
            };
            let Some(at) = boxes.iter().find(|d| d.key == key) else {
                continue;
            };
            assert_eq!(at.no, number, "{code} {key} prints at {caption:?}");
            checked += 1;
        }
        assert!(checked >= 15, "{code}: {checked} boxes checked");
    }
}

/// R3 (every form): no drawn box sits in an unnumbered "Additional
/// details" group, and the page's last part is "Not on the printed sheet".
#[test]
fn pr8_no_box_is_left_in_additional_details() {
    for (code, _, _) in FORMS {
        for d in drawn(code) {
            assert!(
                d.label != "Additional details",
                "{code} {} in {} item {:?}",
                d.key,
                d.part,
                d.no
            );
        }
    }
}

/// Everything the printed layout leaves out goes to the last part, "Not on
/// the printed sheet", and only these boxes of it are drawn: the profile's
/// line of business, which no sheet prints (writer-cells not_joined).
#[test]
fn pr8_only_named_boxes_are_drawn_off_the_printed_sheet() {
    for (code, slug, expected) in [
        ("1702RT", "1702rt-2018c", vec![]),
        ("1702MX", "1702mx-2018c", vec![]),
        ("1702EX", "1702ex-2018", vec!["frm1702EX:txtLOB"]),
        (
            "1707A",
            "1707a-2021",
            vec!["frm1707Av2021:txtLineOfBusiness"],
        ),
    ] {
        let off: Vec<String> = drawn(code)
            .into_iter()
            .filter(|d| d.part == "Not on the printed sheet")
            .map(|d| d.key)
            .collect();
        assert_eq!(off, expected, "{code}");
        let cells = writer_cells(slug);
        for key in &off {
            assert!(
                cells["not_joined"].as_array().unwrap().iter().any(|e| {
                    e["writer_key"] == *key
                        || e["writer_keys"]
                            .as_array()
                            .is_some_and(|keys| keys.iter().any(|k| k == key))
                }),
                "{code} {key}: the sheet does not print it"
            );
        }
        let form = schema_entry(code).unwrap();
        let last = form["parts"].as_array().unwrap().last().unwrap();
        assert_eq!(last["n"], "Not on the printed sheet", "{code}");
    }
}

const A: &str = "frm1707Av2021:";

fn a(stem: &str) -> String {
    format!("{A}{stem}")
}

/// 1707A R3.0, R3.1, R3.2, R3.5, R5.2, manual-0, manual-2: each printed
/// item holds only its own boxes, in the sheet's order (hand list from
/// html-frozen/1707a-2021/index.html: items 1-5, Part I 6-12A, Part II
/// 13-21); the TIN item is a TIN comb; the penalties are 20A-20C.
#[test]
fn pr8_form_1707a_items_hold_their_printed_boxes() {
    let part_i = "Part I · Background Information";
    let part_ii = "Part II · Computation of Tax";
    for (part, no, stems) in [
        ("Page 1", "4", vec!["txtI3Sheets"]),
        ("Page 1", "5", vec!["rdoI4ATCII030", "rdoI4ATCIC110"]),
        (
            part_i,
            "6",
            vec!["txtI5TIN1", "txtI5TIN2", "txtI5TIN3", "txtI5BranchMask"],
        ),
        (part_i, "7", vec!["rdoI6RDO"]),
        (part_i, "8", vec!["txtI8RegisteredName"]),
        (part_i, "9", vec!["txtI9RegisteredAddress"]),
        (part_i, "9A", vec!["txtI10ZipCode"]),
        (part_i, "10", vec!["txtI7TelNo"]),
        (part_i, "11", vec!["txtI11Email"]),
        (
            part_i,
            "12",
            vec!["rdoI11TaxTreatyYes", "rdoI11TaxTreatyNo"],
        ),
        (part_i, "12A", vec!["txtI11ASpecify"]),
        (part_ii, "18A", vec!["txtI16ATotalTaxPaid"]),
        (part_ii, "18B", vec!["txtI16BTotalTaxPaid"]),
        (part_ii, "18C", vec!["txtI16CTotalTaxPaid"]),
        (part_ii, "20A", vec!["txtI18ASurcharge"]),
        (part_ii, "20B", vec!["txtI18BInterest"]),
        (part_ii, "20C", vec!["txtI18CCompromise"]),
        (part_ii, "20D", vec!["txtI18DPenalties"]),
    ] {
        let expected: Vec<String> = stems.iter().map(|s| a(s)).collect();
        assert_eq!(item_keys("1707A", part, no), expected, "1707A {part} {no}");
    }
    let text = sheet_text("1707a-2021");
    for caption in [
        "6 Taxpayer Identification Number (TIN) 7 RDO Code 8 Seller's Name",
        "9A ZIP Code 10 Contact Number 11 Email Address",
        "12 Are you availing of tax relief under Special Law 12A If yes, please specify",
        "20 Add: Penalties 20A Surcharge ● 20B Interest ● 20C Compromise",
    ] {
        assert!(text.contains(caption), "{caption}");
    }
    // Item 6 is drawn as one TIN comb: three to five text boxes only
    // (form_page.js isTinItem), the page 2 copies elsewhere and hidden.
    let tin: Vec<Drawn> = drawn("1707A")
        .into_iter()
        .filter(|d| d.part == part_i && d.no == "6")
        .collect();
    assert_eq!(tin.len(), 4);
    assert!(tin.iter().all(|d| d.t == "text"), "{tin:?}");
    for stem in [
        "txtI5TIN1P2",
        "txtI5TIN2P2",
        "txtI5TIN3P2",
        "txtI5BranchMaskP2",
        "txtI8RegisteredNameP2",
        "txtI4TCII030",
        "txtI4ATCIC110",
        "txtS1I20TotalCost",
        "txtS1I20TotalSellingPrice",
        "txtS2I21TotalSellingPrice",
        "txtS2I21TotalCost",
    ] {
        assert!(schema_keys("1707A").contains(&a(stem)), "{stem}");
        assert!(
            !drawn_keys("1707A").contains(&a(stem)),
            "{stem} is not drawn"
        );
    }
    for key in ["ModalSched1Length", "ModalSched2Length"] {
        assert!(!drawn_keys("1707A").contains(key), "{key}");
    }
    for stem in [
        "txtS1ModalTotalSellingPrice",
        "txtS1ModalTotalCost",
        "txtS1ModalTotalCapitalGains",
        "txtS1ModalTotalTaxPaid",
        "txtS2ModalTotalSellingPrice",
        "txtS2ModalTotalCost",
        "txtS2ModalTotalCapitalLoss",
    ] {
        assert!(!drawn_keys("1707A").contains(&a(stem)), "{stem}");
    }
}

/// Item 7 RDO Code on every form (1702RT preview.0; 1702MX preview.0;
/// 1702EX R2.2, preview.0, manual-1; 1707A R2.2, preview.0, manual-0): the
/// box drawn at item 7 is the one writer-cells.json joins at "7 RDO Code",
/// filled from the profile and locked with Edit, with the RDO list; the
/// edit stays on this return, prints in that cell, and never reaches the
/// profile. The duplicate the extracted schema drew instead is not drawn.
#[test]
fn pr8_item_7_rdo_comes_from_the_profile_and_prints_on_every_form() {
    setup();
    for (code, key, duplicate) in [
        (
            "1702RT",
            "frm1702RT:drpPg1Pt1I7RDOCode",
            Some("frm1702RT:txtRDO"),
        ),
        (
            "1702MX",
            "frm1702MX:drpPg1Pt1I7RDO",
            Some("frm1702MX:txtPg1Pt1I7RDO"),
        ),
        ("1702EX", "frm1702EX:hdnPg1Pt1I7RDO", None),
        ("1707A", "frm1707Av2021:rdoI6RDO", None),
    ] {
        let slug = slug_of(code);
        let joins = writer_cells(slug);
        assert!(
            joins["joins"]
                .as_array()
                .unwrap()
                .iter()
                .any(|j| j["writer_key"] == key && j["printed"] == "7 RDO Code"),
            "{code}: writer-cells prints {key} at 7 RDO Code"
        );
        let at = placed(code, key);
        assert_eq!(
            (at.part.as_str(), at.no.as_str(), at.t.as_str()),
            ("Part I · Background Information", "7", "sel"),
            "{code}"
        );
        assert_eq!(item_keys(code, &at.part, "7"), [key], "{code}");
        if let Some(duplicate) = duplicate {
            assert!(schema_keys(code).contains(duplicate), "{code}");
            assert!(!drawn_keys(code).contains(duplicate), "{code} {duplicate}");
        }
        let opened = open(code, page_period_of(code));
        assert_eq!(opened["values"][key], "039", "{code}");
        assert_eq!(
            opened["locks"][key],
            agent::Lock::Profile.reason(),
            "{code}"
        );
        assert!(strings(&opened["profile_edit"]).contains(key), "{code}");
        assert!(
            opened["options"][key]
                .as_array()
                .unwrap()
                .iter()
                .any(|o| o["value"] == "040"),
            "{code}"
        );
        let cell = html_cell(slug, key);
        assert_eq!(
            bir_print::frozen_html::printed_text(&document(code, &opened["draft"]), &cell),
            "039",
            "{code}"
        );
        let refused = fill(code, &opened["draft"], json!({ key: "040" }));
        assert!(refused["rejected"].get(key).is_some(), "{code}");
        let edited = fill_unlocked(code, &opened["draft"], json!({ key: "040" }), &[key]);
        assert_eq!(edited["rejected"], json!({}), "{code}");
        assert_eq!(edited["draft"]["rdo_code"], "040", "{code}");
        assert_eq!(
            bir_print::frozen_html::printed_text(&document(code, &edited["draft"]), &cell),
            "040",
            "{code}"
        );
    }
    let profile = with_database(|db| {
        db.get_profile_by_tin(TIN)
            .map_err(|e| HostError::new(e.to_string()))
    })
    .unwrap()
    .unwrap();
    assert_eq!(profile.rdo_code, "039", "the profile is never written");
}

/// 1707A manual-1: the page 2 header TIN is not drawn (form_1707a.rs
/// keeps loadBGData's copy, whose third part repeats the second, for the
/// XML); the print's page 2 TIN comes from the TIN itself.
#[test]
fn pr8_form_1707a_page_2_tin_prints_from_the_tin() {
    setup();
    let opened = open("1707A", 0);
    assert_eq!(
        opened["values"][a("txtI5TIN3P2")],
        "456",
        "the XML copy is unchanged"
    );
    assert!(!drawn_keys("1707A").contains(&a("txtI5TIN3P2")));
    let map = printed("1707A", &opened["draft"]);
    assert!(
        map["derived:tin_digits"].starts_with("123456788"),
        "{}",
        map["derived:tin_digits"]
    );
    let cell = html_cell("1707a-2021", "derived:tin_digits");
    let shown = bir_print::frozen_html::printed_text(&document("1707A", &opened["draft"]), &cell);
    assert!(shown.starts_with("123456788"), "{shown}");
}

/// 1707A preview.1 (items 12 and 12A): item 12's radios are the draft's
/// tax_relief (form_1707a.rs writes Yes when it holds a relief). Yes opens
/// 12A blank, which validation then asks for; the typed relief prints; No
/// clears it, after the page asks.
#[test]
fn pr8_form_1707a_item_12_is_the_returns_tax_relief() {
    setup();
    let (yes, no, specify) = (
        a("rdoI11TaxTreatyYes"),
        a("rdoI11TaxTreatyNo"),
        a("txtI11ASpecify"),
    );
    let opened = open("1707A", 0);
    assert!(opened["locks"].get(&yes).is_none() && opened["locks"].get(&no).is_none());
    assert_eq!(opened["values"][&no], "true");
    let picked = fill("1707A", &opened["draft"], pick(&[&yes, &no], &yes));
    assert_eq!(picked["rejected"], json!({}));
    assert_eq!(picked["draft"]["tax_relief"], "");
    assert_eq!(picked["values"][&yes], "true");
    assert_eq!(picked["values"][&no], "false");
    assert!(
        messages(&validate("1707A", &picked["draft"]))
            .contains(&"Please specify the tax relief on item 12A.".to_string())
    );
    let typed = fill("1707A", &picked["draft"], json!({ &specify: "PEZA" }));
    assert_eq!(typed["draft"]["tax_relief"], "PEZA");
    assert!(typed["removes"].is_null());
    let html = document("1707A", &typed["draft"]);
    let yes_cell = writer_cells("1707a-2021")["xbox_joins"]
        .as_array()
        .unwrap()
        .iter()
        .find(|j| j["writer_key"] == yes.as_str())
        .unwrap()["html_id"]
        .as_str()
        .unwrap()
        .to_string();
    assert_eq!(bir_print::frozen_html::printed_text(&html, &yes_cell), "X");
    // No clears 12A: the page is told first, and Yes is the answer again
    // until it continues.
    let cleared = fill("1707A", &typed["draft"], pick(&[&yes, &no], &no));
    assert!(cleared["draft"]["tax_relief"].is_null());
    assert_eq!(cleared["values"][&no], "true");
    assert_eq!(
        cleared["removes"]["message"],
        "Changing item 12 to No clears item 12A (the relief you specified: PEZA). Continue?"
    );
    assert_eq!(cleared["removes"]["done"], "Cleared item 12A");
    // Nothing typed, nothing to ask.
    let plain = fill("1707A", &picked["draft"], pick(&[&yes, &no], &no));
    assert!(plain["removes"].is_null());
    assert!(plain["draft"]["tax_relief"].is_null());
}

/// 1707A R3.6 and the Part III items: the tax agent's boxes and Part III
/// show their printed captions with a note and no box. The official
/// runtime disables every one at load and this app never writes them, so
/// the print leaves them blank.
#[test]
fn pr8_form_1707a_shut_items_show_their_caption_and_a_note() {
    setup();
    let form = schema_entry("1707A").unwrap();
    let part = |name: &str| -> Vec<Value> {
        form["parts"]
            .as_array()
            .unwrap()
            .iter()
            .find(|p| p["n"] == name)
            .unwrap_or_else(|| panic!("1707A has {name}"))["items"]
            .as_array()
            .unwrap()
            .clone()
    };
    let iii = part("Part III · Details of Payment");
    let numbers: Vec<&str> = iii.iter().map(|it| it["no"].as_str().unwrap()).collect();
    assert_eq!(numbers, ["22", "23", "24", "25"]);
    assert!(iii.iter().all(|it| {
        it["note"]
            .as_str()
            .is_some_and(|n| n.contains("cannot be filled here"))
    }));
    let agent = part("Part II · Computation of Tax").last().unwrap().clone();
    assert!(
        agent["l"]
            .as_str()
            .unwrap()
            .starts_with("Tax Agent Accreditation No.")
    );
    assert!(
        agent["note"]
            .as_str()
            .is_some_and(|n| n.contains("cannot be filled here"))
    );
    let text = sheet_text("1707a-2021");
    assert!(text.contains(
        "22 Cash/Bank Debit Memo ● 23 Check ● 24 Tax Debit Memo ● 25 Others (specify below)"
    ));
    assert!(text.contains("Tax Agent Accreditation No./ Date of Issue Date of Expiry"));
    let shut = disabled_at_load("1707a-v2021");
    let opened = open("1707A", 0);
    let map = printed("1707A", &opened["draft"]);
    let mut keys: Vec<String> = [
        "txtPg1Pt4TaxAcredNo",
        "txtPg1Pt4DateOfIssue",
        "txtPg1Pt4DateOfExpiry",
    ]
    .iter()
    .map(|s| a(s))
    .collect();
    for row in ["BankDebitMemo", "Check", "TaxDebitMemo"] {
        keys.extend((1..=4).map(|c| a(&format!("txtPg1Pt2{row}Col{c}"))));
    }
    keys.extend((1..=5).map(|c| a(&format!("txtPg1Pt2OthersCol{c}"))));
    for key in keys {
        assert_eq!(shut.get(&key), Some(&true), "{key} is disabled at load");
        assert!(schema_keys("1707A").contains(&key));
        assert!(!drawn_keys("1707A").contains(&key), "{key}");
        assert!(map.get(&key).is_none_or(|v| v.trim().is_empty()), "{key}");
    }
}

/// 1707A R3.2, R3.5 and the locked-and-blank invariant: the printed row 4
/// says what fills it (the continuation's row 4, or OTHERS), and the
/// computed column E and row 4 say they are computed.
#[test]
fn pr8_form_1707a_row_4_and_column_e_say_what_fills_them() {
    setup();
    let opened = open("1707A", 0);
    for stem in [
        "txtS1C1DateOfTransactionI4",
        "txtS1C2NameOfCorporateStockI4",
        "txtS2C1DateOfTransactionI4",
        "txtS2C2NameOfCorporateStockI4",
    ] {
        assert_eq!(
            opened["waits"][a(stem)],
            rows_annual_corporate::A_ROW4_WAITS,
            "{stem}"
        );
        assert_eq!(opened["lock_notes"][a(stem)], NOTE_COMPUTED, "{stem}");
    }
    for key in [
        a("txtS1C5CapitalGains_1"),
        a("txtS2C5CapitalLoss_9"),
        a("txtS1C5CapitalGainsI2"),
    ] {
        assert_eq!(opened["lock_notes"][&key], NOTE_COMPUTED, "{key}");
    }
    // With four gains the printed row 4 is the continuation's row 4.
    let four = fill(
        "1707A",
        &opened["draft"],
        json!({
            a("txtS1C2NameOfCorporateStock_1"): "D Corp",
            a("txtS1C3SellingPrice_1"): "250",
        }),
    );
    assert_eq!(four["values"][a("txtS1C2NameOfCorporateStockI4")], "D CORP");
    assert_eq!(amount(&four["values"], &a("txtS1C3SellingPriceI4")), 250.0);
    // With a fifth gain the printed row 4 reads OTHERS with the
    // continuation's totals (form_1707a.rs main_row).
    let mut edits = Map::new();
    for (row, price) in [("I1", "100"), ("I2", "100"), ("I3", "100")] {
        edits.insert(a(&format!("txtS1C3SellingPrice{row}")), json!(price));
    }
    edits.insert(a("txtS1C2NameOfCorporateStock_1"), json!("A CORP"));
    edits.insert(a("txtS1C3SellingPrice_1"), json!("200"));
    edits.insert(a("txtS1C2NameOfCorporateStock_2"), json!("B CORP"));
    edits.insert(a("txtS1C3SellingPrice_2"), json!("300"));
    let filled = fill("1707A", &opened["draft"], Value::Object(edits));
    assert_eq!(
        filled["values"][a("txtS1C2NameOfCorporateStockI4")],
        "OTHERS"
    );
    assert_eq!(
        amount(&filled["values"], &a("txtS1C3SellingPriceI4")),
        500.0
    );
}

/// 1707A R3.3, R3.4: item 9's caption is printed whole and item 12's
/// options are "Yes" and "No" (html-frozen/1707a-2021/index.html).
#[test]
fn pr8_form_1707a_labels_read_as_printed() {
    let nine = placed("1707A", &a("txtI9RegisteredAddress"));
    assert!(
        nine.label
            .ends_with("update registered address by using BIR Form No. 1905)"),
        "{}",
        nine.label
    );
    assert!(
        sheet_text("1707a-2021").contains("update registered address by using BIR Form No. 1905)")
    );
    let form = schema_entry("1707A").unwrap();
    let label = |key: &str| -> String {
        form["parts"]
            .as_array()
            .unwrap()
            .iter()
            .flat_map(|p| p["items"].as_array().unwrap())
            .flat_map(|it| it["f"].as_array().into_iter().flatten())
            .find(|f| f["k"] == key)
            .map(|f| f["l"].as_str().unwrap().to_string())
            .unwrap()
    };
    assert_eq!(label(&a("rdoI11TaxTreatyYes")), "Yes");
    assert_eq!(label(&a("rdoI11TaxTreatyNo")), "No");
    assert_eq!(placed("1707A", &a("txtI16ApplicableTaxRate")).t, "pct");
    assert!(sheet_text("1707a-2021").contains("15% 16 Applicable Tax Rate"));
}

/// The label a drawn field shows.
fn field_label(code: &str, key: &str) -> String {
    let form = schema_entry(code).unwrap();
    form["parts"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|p| p["items"].as_array().unwrap())
        .flat_map(|it| it["f"].as_array().into_iter().flatten())
        .find(|f| f["k"] == key)
        .and_then(|f| f["l"].as_str().map(str::to_string))
        .unwrap_or_else(|| panic!("{code} {key} is a field"))
}

/// The printed caption writer-cells.json gives a key.
fn caption_of(code: &str, key: &str) -> String {
    printed_captions(code, slug_of(code))
        .into_iter()
        .find(|(k, _)| k == key)
        .map(|(_, caption)| caption)
        .unwrap_or_else(|| panic!("{code}: {key} is joined"))
}

/// The radio and option labels of each form read as printed (R3 label
/// findings: 1702RT R3.6; 1702MX R3.9, R3.11; 1702EX R3.6, R3.7; 1707A
/// R3.4): each option's label is the end of its writer-cells xbox caption,
/// without the item's own question or the "ATC" prefix.
#[test]
fn pr8_options_read_as_their_printed_captions() {
    for (code, keys) in [
        (
            "1702RT",
            vec![
                "frm1702RT:rdoPg1I1Calendar",
                "frm1702RT:rdoPg1I3AmmendYes",
                "frm1702RT:rdoPg1I3AmmendNo",
                "frm1702RT:rdoPg1I5Atc",
                "frm1702RT:rdoPg1Pt2I21OverpaymentRefunded",
                "frm1702RT:rdoPg1Pt2I21OverpaymentIssued",
            ],
        ),
        (
            "1702MX",
            vec![
                "frm1702MX:rdoPg1I1Calendar",
                "frm1702MX:rdoPg1I3AmendedYes",
                "frm1702MX:chkPg1I5ATCR1",
                "frm1702MX:rdoPg1Pt2I21Refund",
                "frm1702MX:rdoPg1Pt2I21IssueTCC",
            ],
        ),
        (
            "1702EX",
            vec![
                "frm1702EX:rdoPg1I1Calendar",
                "frm1702EX:rdoPg1I3AmendedYes",
                "frm1702EX:rdoPg1I3AmendedNo",
                "frm1702EX:rdoPg1I4ShortPeriodYes",
                "frm1702EX:rdoPg1I4ShortPeriodNo",
                "frm1702EX:rdoPg1I5ATCR1C3",
                "frm1702EX:rdoPg1I5ATCR2C3",
                "frm1702EX:rdoPg1OverpaymentRefund",
                "frm1702EX:rdoPg1OverpaymentTCC",
                "frm1702EX:rdoPg1OverpaymentCarryOver",
            ],
        ),
        (
            "1707A",
            vec![
                "frm1707Av2021:rdoI11TaxTreatyYes",
                "frm1707Av2021:rdoI11TaxTreatyNo",
            ],
        ),
    ] {
        for key in keys {
            let label = field_label(code, key);
            let caption = caption_of(code, key);
            assert!(
                caption.ends_with(&label),
                "{code} {key}: {label:?} vs printed {caption:?}"
            );
            assert!(!label.starts_with("ATC "), "{code} {key}: {label:?}");
        }
    }
    // 1702MX's instructions A and B: the sheet's own words, without the
    // question repeated (R3.11).
    let text = sheet_text("1702mx-2018c");
    for key in ["frm1702MX:InstAPg2Part4", "frm1702MX:InstBPg2Part4"] {
        let label = field_label("1702MX", key);
        assert!(text.contains(&label), "1702MX {key}: {label:?}");
    }
    // 1702EX item 3: the extracted labels were swapped; Yes is the amended
    // answer (writer-cells "3 Amended Return? Yes").
    assert_eq!(field_label("1702EX", "frm1702EX:rdoPg1I3AmendedYes"), "Yes");
    assert_eq!(field_label("1702EX", "frm1702EX:rdoPg1I3AmendedNo"), "No");
    // Item 1's heading is "For", never its options again.
    for (code, _, _) in FORMS {
        let one: Vec<Drawn> = drawn(code)
            .into_iter()
            .filter(|d| d.part == "Page 1" && d.no == "1")
            .collect();
        assert!(
            !one.is_empty() && one.iter().all(|d| d.label == "For"),
            "{code}: {one:?}"
        );
    }
}

/// R3 labels (1702RT R3.7, R3.8, manual-1; 1702MX R3.10, R3.12, R3.13;
/// 1702EX R3.8; 1707A R3.2, R3.3, R3.5): no drawn label or heading is key
/// text, a counter, or a heading that only repeats its own number; item 9
/// prints its whole caption.
#[test]
fn pr8_no_label_is_key_text_or_a_counter() {
    for (code, slug, _) in FORMS {
        for d in drawn(code) {
            let tail = d.key.rsplit(':').next().unwrap();
            let lower = d.label.to_ascii_lowercase();
            assert!(
                !lower.contains("ctr modal")
                    && !lower.contains("ctrmodal")
                    && !lower.contains("subtotal")
                    && !lower.contains("sub total")
                    && !lower.contains("modal sched")
                    && d.label != tail,
                "{code} {}: {:?}",
                d.key,
                d.label
            );
            assert!(
                !(d.label.starts_with("Item ") && d.label[5..].trim() == d.no),
                "{code} {}: {:?}",
                d.key,
                d.label
            );
        }
        let form = schema_entry(code).unwrap();
        for part in form["parts"].as_array().unwrap() {
            if part["n"] == "Not on the printed sheet" {
                continue;
            }
            for item in part["items"].as_array().unwrap() {
                let heading = item["l"].as_str().unwrap_or("");
                assert!(!heading.contains("Centavos or Less"), "{code}: {heading:?}");
                assert!(!heading.contains(" row "), "{code}: {heading:?}");
                // A heading that is only a key's item ("Item 20T").
                assert!(
                    !(heading.starts_with("Item ") && heading[5..].split_whitespace().count() == 1),
                    "{code}: {heading:?}"
                );
            }
        }
        let nine = drawn(code)
            .into_iter()
            .find(|d| d.part == "Part I · Background Information" && d.no == "9")
            .unwrap();
        assert!(
            nine.label
                .ends_with("update registered address by using BIR Form No. 1905)"),
            "{code}: {}",
            nine.label
        );
        assert!(sheet_text(slug).contains("update registered address by using BIR Form No. 1905)"));
    }
    // 1702RT manual-1: item 49's heading is the printed caption, not the
    // instruction above it.
    assert_eq!(
        placed(
            "1702RT",
            "frm1702RT:txtPg2Pt4I49CreditableTaxWithheldFor4thQuarter"
        )
        .label,
        "Creditable Tax Withheld per BIR Form No. 2307 for the 4th Quarter"
    );
    assert!(
        sheet_text("1702rt-2018c")
            .contains("49 Creditable Tax Withheld per BIR Form No. 2307 for the 4th Quarter")
    );
}

/// No part past the first is a bare page ("Page 5", "Page 6": 1702MX
/// manual-2), and each schedule part holds only its own schedule's boxes
/// (1702MX manual-0, manual-1, manual-3, R3.3; 1702RT manual-0): a key
/// naming a schedule (`Sc2`, `Sc5`) sits in that schedule.
#[test]
fn pr8_schedules_hold_only_their_own_boxes() {
    for (code, _, _) in FORMS {
        let form = schema_entry(code).unwrap();
        for (i, part) in form["parts"].as_array().unwrap().iter().enumerate() {
            let name = part["n"].as_str().unwrap();
            assert!(
                i == 0 || !name.starts_with("Page "),
                "{code}: part {name:?}"
            );
        }
    }
    let schedule_of = |key: &str| -> Option<String> {
        let tail = key.rsplit(':').next().unwrap();
        let at = tail.find("Sc")?;
        let digits: String = tail[at + 2..]
            .chars()
            .take_while(|c| c.is_ascii_digit())
            .collect();
        (!digits.is_empty()).then_some(digits)
    };
    for (prefix, number) in [
        ("Schedule 2 ·", "2"),
        ("Schedule 3 ·", "3"),
        ("Schedule 4 ·", "4"),
        ("Schedule 5 ·", "5"),
        ("Schedule 6 ·", "6"),
        ("Schedule 7 ·", "7"),
        ("Schedule 8 ·", "8"),
        ("Schedule 9 ·", "9"),
        ("Schedule 10 ·", "10"),
    ] {
        let boxes: Vec<Drawn> = drawn("1702MX")
            .into_iter()
            .filter(|d| d.part.starts_with(prefix))
            .collect();
        assert!(!boxes.is_empty(), "1702MX {prefix}");
        for d in boxes {
            // Schedule 10 item 10 keeps the official `Sc2Itm10` key.
            if number == "10" && d.key.contains("Sc2Itm10") {
                continue;
            }
            if let Some(schedule) = schedule_of(&d.key) {
                assert_eq!(schedule, number, "1702MX {} in {}", d.key, d.part);
            }
        }
    }
    // Schedule 1 holds the basis of relief only (txtPg2Pt4I31 to I36).
    let one: Vec<Drawn> = drawn("1702MX")
        .into_iter()
        .filter(|d| d.part.starts_with("Schedule 1 ·"))
        .collect();
    assert_eq!(one.len(), 3 * 5 + 1);
    for d in one {
        let tail = d.key.rsplit(':').next().unwrap();
        assert!(
            (31..=36).any(|n| tail.starts_with(&format!("txtPg2Pt4I{n}"))),
            "1702MX Schedule 1 holds {}",
            d.key
        );
    }
    // ZIP only in Part I item 9A; a registered name only in item 8.
    for (code, _, _) in FORMS {
        for d in drawn(code) {
            if d.no == "9A" {
                assert_eq!(
                    d.part, "Part I · Background Information",
                    "{code} {}",
                    d.key
                );
            }
            if d.key.contains("RegisteredName") || d.key.contains("I8Name") {
                assert_eq!(
                    (d.part.as_str(), d.no.as_str()),
                    ("Part I · Background Information", "8"),
                    "{code} {}",
                    d.key
                );
            }
        }
    }
    // 1702RT manual-0: Schedule I item 8 holds Interest alone, Schedule V
    // item 6 its own row, Part IV has no item 8.
    assert_eq!(
        item_keys(
            "1702RT",
            "Schedule I · Ordinary Allowable Itemized Deductions (attach additional sheet/s, if necessary)",
            "8"
        ),
        ["frm1702RT:txtPg3Sc1I8Interest"]
    );
    assert_eq!(
        item_keys(
            "1702RT",
            "Schedule V · Reconciliation of Net Income per Books Against Taxable Income (attach additional sheet/s, if necessary)",
            "6"
        ),
        ["frm1702RT:txtPg4Sc5I6C1", "frm1702RT:txtPg4Sc5I6C2"]
    );
    assert!(item_keys("1702RT", "Part IV · Computation of Tax", "8").is_empty());
}

/// The page 2-4 header copies (TIN, branch, name) are not drawn on any
/// form; the print still fills each page's header from the TIN and the
/// name (1702RT R3.2, R3.3, R3.4, manual-0; 1702MX R3.1, R3.4, R3.5, R3.8,
/// manual-1; 1702EX R2.0, R3.3, R3.5).
#[test]
fn pr8_page_header_copies_are_not_drawn_and_still_print() {
    setup();
    for (code, keys) in [
        (
            "1702RT",
            vec![
                "frm1702RT:txtPg2TIN1",
                "frm1702RT:txtPg3TIN4",
                "frm1702RT:txtPg4TIN2",
                "frm1702RT:txtPg2RegisteredName",
                "frm1702RT:txtPg3RegisteredName",
                "frm1702RT:txtPg4RegisteredName",
            ],
        ),
        (
            "1702MX",
            vec![
                "frm1702MX:txtPg2TIN1",
                "frm1702MX:txtPg3TIN1",
                "frm1702MX:txtPg4TIN4",
                "frm1702MX:txtPg2RegisteredName",
                "frm1702MX:txtPg3RegisteredName",
                "frm1702MX:txtPg4RegisteredName",
                "frm1702MX:txtPg1AttMTIN1",
                "frm1702MX:txtPg2AttMTIN1",
            ],
        ),
        (
            "1702EX",
            vec![
                "frm1702EX:txtPg2TinC1",
                "frm1702EX:txtPg3TinC4",
                "frm1702EX:txtPg2RegisteredName",
                "frm1702EX:txtPg3RegisteredName",
            ],
        ),
    ] {
        for key in keys {
            assert!(schema_keys(code).contains(key), "{code} {key}");
            assert!(!drawn_keys(code).contains(key), "{code} {key} is drawn");
        }
        let opened = open(code, page_period_of(code));
        let map = printed(code, &opened["draft"]);
        assert!(map["derived:tin_digits"].starts_with("123456788"), "{code}");
    }
}

const EX: &str = "frm1702EX:";

fn ex(stem: &str) -> String {
    format!("{EX}{stem}")
}

/// 1702EX R3.0-R3.3, R3.5, R2.0, manual-1: each printed item holds only
/// its own boxes (hand list from html-frozen/1702ex-2018/index.html); the
/// overpayment choice sits under item 22, where the sheet prints it; the
/// line of business, which the sheet does not print, is the only box off
/// the printed sheet; every profile box is in its Part I item and offers
/// Edit.
#[test]
fn pr8_form_1702ex_items_hold_their_printed_boxes() {
    setup();
    let part_i = "Part I · Background Information";
    let part_ii = "Part II · Total Tax Payable";
    for (part, no, stems) in [
        (
            "Page 1",
            "3",
            vec!["rdoPg1I3AmendedYes", "rdoPg1I3AmendedNo"],
        ),
        (
            "Page 1",
            "4",
            vec!["rdoPg1I4ShortPeriodYes", "rdoPg1I4ShortPeriodNo"],
        ),
        ("Page 1", "5", vec!["rdoPg1I5ATCR1C3", "rdoPg1I5ATCR2C3"]),
        (
            part_i,
            "6",
            vec![
                "txtPg1Pt1I6TINC1",
                "txtPg1Pt1I6TINC2",
                "txtPg1Pt1I6TINC3",
                "txtPg1Pt1I6TINC4",
            ],
        ),
        (part_i, "7", vec!["hdnPg1Pt1I7RDO"]),
        (part_i, "8", vec!["txtPg1Pt1I8RegisteredName"]),
        (part_i, "9", vec!["txtPg1Pt1I9RegisteredAddress"]),
        (part_i, "9A", vec!["txPg1I9ZipCode"]),
        (part_i, "10", vec!["txtPg1Pt1I10DateofIncorporation"]),
        (part_i, "11", vec!["txtPg1Pt1I11ContactNumber"]),
        (part_i, "12", vec!["txtPg1Pt1I12Email"]),
        (
            part_i,
            "17",
            vec!["txtPg1Pt1I17EffectivityFrom", "txtPg1Pt1I17EffectivityTo"],
        ),
        (part_ii, "21", vec!["txtPg1Pt2I21PenaltyCompromise"]),
        (
            part_ii,
            "22",
            vec![
                "txtPg1Pt2I22TotalAmtPayable",
                "rdoPg1OverpaymentRefund",
                "rdoPg1OverpaymentTCC",
                "rdoPg1OverpaymentCarryOver",
            ],
        ),
        (part_ii, "23", vec!["txtPg1P2I23NumOfAttachments"]),
    ] {
        let expected: Vec<String> = stems.iter().map(|s| ex(s)).collect();
        assert_eq!(
            item_keys("1702EX", part, no),
            expected,
            "1702EX {part} {no}"
        );
    }
    let text = sheet_text("1702ex-2018");
    assert!(text.contains("TOTAL AMOUNT PAYABLE / (Overpayment) (Sum of Items 20 and 21) If overpayment, mark one (1) box only."));
    assert!(text.contains("6 Taxpayer Identification Number (TIN) 7 RDO Code 8 Registered Name"));
    let opened = open("1702EX", 0);
    let editable = strings(&opened["profile_edit"]);
    for key in strings(&opened["profile"]) {
        let Some(at) = drawn("1702EX").into_iter().find(|d| d.key == key) else {
            assert!(
                key.contains("Pg2") || key.contains("Pg3"),
                "1702EX {key} is drawn"
            );
            continue;
        };
        assert!(editable.contains(&key), "1702EX {key} offers Edit");
        assert!(
            (at.part == part_i && !at.no.is_empty()) || at.part == "Not on the printed sheet",
            "1702EX {key} in {} {}",
            at.part,
            at.no
        );
    }
    let lob = placed("1702EX", &ex("txtLOB"));
    assert_eq!(
        (lob.part.as_str(), lob.label.as_str()),
        ("Not on the printed sheet", "Line of Business")
    );
}

/// 1702EX manual-0, R7.0: item 11 Contact Number is the profile's phone
/// kept as typed: bound to /contact_number with the profile lock
/// (probe.rs PROFILE_NOT_COMPUTED), drawn as a phone box, never money; Edit
/// keeps the edit on this return and it prints at "11 Contact Number". The
/// other non-amounts the finding names are a count and hidden Part III
/// boxes.
#[test]
fn pr8_form_1702ex_contact_number_is_a_phone_from_the_profile() {
    setup();
    let key = ex("txtPg1Pt1I11ContactNumber");
    let def = kind_of("1702EX").unwrap().definition();
    assert!(matches!(
        def.bindings[&key],
        BoundBox {
            binding: Binding::Text { .. },
            lock: Some(agent::Lock::Profile),
            ..
        }
    ));
    let at = placed("1702EX", &key);
    assert_eq!(at.t, "phone");
    assert!(!schema_computed("1702EX", &key));
    let opened = open("1702EX", 0);
    assert_eq!(opened["values"][&key], "0281234567");
    assert_eq!(opened["locks"][&key], agent::Lock::Profile.reason());
    assert!(strings(&opened["profile_edit"]).contains(&key));
    let edited = fill_unlocked(
        "1702EX",
        &opened["draft"],
        json!({ &key: "09171234567" }),
        &[&key],
    );
    assert_eq!(edited["rejected"], json!({}));
    assert_eq!(edited["draft"]["contact_number"], "09171234567");
    assert_eq!(edited["values"][&key], "09171234567");
    assert_eq!(caption_of("1702EX", &key), "11 Contact Number");
    let cell = html_cell("1702ex-2018", &key);
    assert_eq!(
        bir_print::frozen_html::printed_text(&document("1702EX", &edited["draft"]), &cell),
        "09171234567"
    );
    assert_eq!(
        placed("1702EX", &ex("txtPg1P2I23NumOfAttachments")).t,
        "int"
    );
    for stem in [
        "txtPg1Pt3I24CashC1",
        "txtPg1Pt3I24CashC2",
        "txtPg1Pt3I25CheckC1",
        "txtPg1Pt3I25CheckC2",
    ] {
        assert!(!drawn_keys("1702EX").contains(&ex(stem)), "{stem}");
    }
}

/// 1702EX R5.2: items 8 and 9 are one box each. The draft keeps one
/// registered name and one registered address; the field map cuts them
/// into the official lines (form_1702ex.rs loadBGData) and the print shapes
/// them over the sheet's combs (derived:address_line1-3), so the cut lines
/// are not drawn and the box shows the whole text.
#[test]
fn pr8_form_1702ex_name_and_address_are_one_box_each() {
    setup();
    let key = ex("txtPg1Pt1I9RegisteredAddress");
    for stem in [
        "txtPg1Pt1I8RegisteredName2",
        "txtPg1Pt1I8RegisteredName3",
        "txtPg1Pt1I9RegisteredAddress2",
        "txtPg1Pt1I9RegisteredAddress3",
    ] {
        assert!(schema_keys("1702EX").contains(&ex(stem)));
        assert!(!drawn_keys("1702EX").contains(&ex(stem)), "{stem}");
    }
    let long = "Unit 1201 Twelfth Floor Example Tower, 1234 Very Long Avenue Corner Another Street, Barangay Sample, Quezon City, Metro Manila";
    let opened = open("1702EX", 0);
    let edited = fill_unlocked("1702EX", &opened["draft"], json!({ &key: long }), &[&key]);
    assert_eq!(edited["rejected"], json!({}));
    assert_eq!(edited["draft"]["registered_address"], long);
    assert_eq!(
        edited["values"][&key], long,
        "the box shows the whole address"
    );
    // The official lines, cut by the field map as before, put end to end
    // are what was typed (upper-cased, as loadBGData does).
    let official = agent::field_map(kind_of("1702EX").unwrap(), &edited["draft"]).unwrap();
    let lines: Vec<&str> = ["", "2", "3"]
        .iter()
        .map(|n| official[&format!("{EX}txtPg1Pt1I9RegisteredAddress{n}")].as_str())
        .collect();
    assert!(
        !lines[1].is_empty(),
        "the address runs onto line 2: {lines:?}"
    );
    assert_eq!(
        lines.concat().replace(' ', ""),
        long.to_uppercase().replace(' ', "")
    );
    let map = printed("1702EX", &edited["draft"]);
    assert!(!map["derived:address_line2"].trim().is_empty());
}

/// 1702EX preview.1, as maintainer decision (1702EX shut rows locked like
/// 1702MX) changes it: item 48 is the draft's
/// first other credit, and Schedule 1 item 17d and Schedule 2 row 1 are
/// entries, as the official page enables them at load; each takes a typed
/// amount and the totals recompute through the form's own compute. Schedule 1
/// items 17e-17h and Schedule 2 rows 2-3 are shut at load
/// (runtime-control-inventory-v796.json) and stay so here: a further entry
/// goes in the schedule's (more...) rows, which the refusal and the note
/// say, over their 0.00 too.
#[test]
fn pr8_form_1702ex_other_credits_and_schedule_rows_take_entries() {
    setup();
    let inventory = disabled_at_load("1702ex-v2018c");
    let opened = open("1702EX", 0);
    for key in [
        "txtPg2Pt4I48OtherTaxCrPmtDesc",
        "txtPg2Pt4I48OtherTaxCrPmtAmt",
        "txtPg3Pt6I17OthersDDesc",
        "txtPg3Pt6I17OthersDAmt",
        "txtPg3Pt6S2I1Description",
        "txtPg3Pt6S2I1Amount",
    ] {
        assert_eq!(
            inventory.get(&ex(key)),
            Some(&false),
            "{key} is open at load"
        );
        assert!(opened["locks"].get(ex(key)).is_none(), "{key} is open");
    }
    let attached: Vec<String> = rows_annual_corporate::ex_attached_keys().collect();
    assert_eq!(attached.len(), 14);
    let noted = strings(&opened["notes_always"]);
    for key in &attached {
        assert_eq!(inventory.get(key), Some(&true), "{key} is shut at load");
        let expected_lock = rows_annual_corporate::ex_attached_lock(key).expect(key);
        assert_eq!(opened["locks"][key], expected_lock, "{key}");
        assert_eq!(
            opened["lock_notes"][key], "Enter it in the (more...) rows below.",
            "{key}"
        );
        if key.ends_with("Amt") || key.ends_with("Amount") {
            assert!(noted.contains(key), "{key} says so over its 0.00");
        } else {
            assert_eq!(
                opened["waits"][key], "Enter it in the (more...) rows below.",
                "{key} says so in place while blank"
            );
        }
        let refused = fill("1702EX", &opened["draft"], json!({ key: "100" }));
        assert_eq!(
            refused["rejected"][key],
            format!("`{key}` is {expected_lock}"),
            "{key}"
        );
        assert_eq!(refused["draft"], opened["draft"], "{key}");
        // Assistant `form.fill` refuses with the same schedule-naming reason,
        // never silently leaving 0.00.
        let mut agent_draft = opened["draft"].clone();
        let agent_err = bir_core::forms::agent::fill(
            bir_core::forms::agent::AgentFormKind::from_code("1702EX").unwrap(),
            &mut agent_draft,
            key,
            &json!("100"),
            None,
        )
        .expect_err(key);
        assert!(
            agent_err.contains(expected_lock),
            "{key}: expected `{expected_lock}` in `{agent_err}`"
        );
    }
    let filled = fill(
        "1702EX",
        &opened["draft"],
        json!({
            ex("txtPg2Pt4I48OtherTaxCrPmtDesc"): "Credit A",
            ex("txtPg2Pt4I48OtherTaxCrPmtAmt"): "1500",
            ex("txtPg3Pt6I17OthersDDesc"): "Supplies",
            ex("txtPg3Pt6I17OthersDAmt"): "300",
            ex("txtPg3Pt6S2I1Description"): "Training",
            ex("txtPg3Pt6S2I1LegalBasis"): "RA 1",
            ex("txtPg3Pt6S2I1Amount"): "400",
        }),
    );
    assert_eq!(filled["rejected"], json!({}));
    let v = &filled["values"];
    assert_eq!(amount(v, &ex("txtPg2Pt4I50TotalTaxCrPmt")), 1500.0);
    assert_eq!(
        amount(v, &ex("txtPg3Pt6S1I18TotOrdinaryAllowableItemDeduc")),
        300.0
    );
    assert_eq!(
        amount(v, &ex("txtPg3Pt6S2I5TotSpecialAllowedItemDeduc")),
        400.0
    );
    // The form keeps descriptions in capitals (form_1702ex.rs recompute).
    assert_eq!(
        filled["draft"]["other_credits"][0]["description"],
        "CREDIT A"
    );
    let html = document("1702EX", &filled["draft"]);
    let cell = html_cell("1702ex-2018", &ex("txtPg2Pt4I48OtherTaxCrPmtDesc"));
    assert_eq!(
        bir_print::frozen_html::printed_text(&html, &cell),
        "CREDIT A"
    );
}

/// 1702EX item 49, the second other tax credit: open once item 48 has a
/// description and an amount, as on the official page (`enableCompleteRows`),
/// and counted in item 50. Its note says to fill item 48 first; one batch may
/// hold both rows, in any order.
#[test]
fn item_49_of_1702ex_opens_after_item_48_and_counts() {
    setup();
    let [desc, amt] = rows_annual_corporate::EX_ITEM_49;
    let waits = "Fill item 48 first: its description and its amount.";
    let opened = open("1702EX", 0);
    for key in [desc, amt] {
        assert_eq!(opened["locks"][key], waits, "{key}");
        assert_eq!(opened["lock_notes"][key], waits, "{key}");
    }
    let refused = fill("1702EX", &opened["draft"], json!({ amt: "700" }));
    assert_eq!(refused["rejected"][amt], waits);
    assert_eq!(refused["draft"], opened["draft"]);
    let zero = fill("1702EX", &opened["draft"], json!({ amt: "0", desc: "" }));
    assert_eq!(zero["rejected"], json!({}), "clearing it is no entry");
    // Item 48 needs both its boxes.
    let half = fill(
        "1702EX",
        &opened["draft"],
        json!({ ex("txtPg2Pt4I48OtherTaxCrPmtDesc"): "Credit A" }),
    );
    assert_eq!(half["relocks"][amt], waits);
    let first = fill(
        "1702EX",
        &half["draft"],
        json!({ ex("txtPg2Pt4I48OtherTaxCrPmtAmt"): "1500" }),
    );
    for key in [desc, amt] {
        assert_eq!(first["relocks"][key], Value::Null, "{key} opens");
    }
    let both = fill(
        "1702EX",
        &first["draft"],
        json!({ desc: "Credit B", amt: "700" }),
    );
    assert_eq!(both["rejected"], json!({}));
    assert_eq!(
        amount(&both["values"], &ex("txtPg2Pt4I50TotalTaxCrPmt")),
        2200.0
    );
    // The same four boxes in one batch, item 49's first.
    let batch = fill(
        "1702EX",
        &opened["draft"],
        json!({
            amt: "700",
            desc: "Credit B",
            ex("txtPg2Pt4I48OtherTaxCrPmtAmt"): "1500",
            ex("txtPg2Pt4I48OtherTaxCrPmtDesc"): "Credit A",
        }),
    );
    assert_eq!(batch["rejected"], json!({}));
    assert_eq!(
        batch["draft"]["other_credits"],
        both["draft"]["other_credits"]
    );
    // Kept when saved and opened again, filed in its own boxes, printed.
    save("1702EX", &both["draft"]);
    let again = open("1702EX", 0);
    assert_eq!(again["values"][amt], "700.00");
    assert_eq!(again["locks"][amt], Value::Null);
    let filed = agent::field_map(kind_of("1702EX").unwrap(), &again["draft"]).unwrap();
    assert_eq!(filed[desc], "CREDIT B");
    assert_eq!(filed[amt], "700.00");
    let html = document("1702EX", &again["draft"]);
    assert_eq!(
        bir_print::frozen_html::printed_text(&html, &html_cell("1702ex-2018", desc)),
        "CREDIT B"
    );
}

/// Maintainer decision (1702EX shut rows locked like 1702MX) on a draft stored
/// before it: a 1702EX draft holding
/// values in item 49, Schedule 1 items 17e-17h and Schedule 2 rows 2-3
/// (serialized by the code at e86b1424 from PR 8's stored fixture) keeps
/// filing them unchanged: its field map is the stored draft's, the page
/// shows them, each row it keeps shut says to check it, and the draft saves
/// back byte for byte. Item 49 is open, so it can be corrected.
#[test]
fn p4_8_a_stored_1702ex_keeps_filing_its_shut_rows() {
    let stored_on = chrono::NaiveDate::from_ymd_opt(2026, 10, 18).unwrap();
    bir_core::forms::penalty_items::with_clock(stored_on, || {
        let fixture = include_str!("fixtures/1702ex-attached-pre-p4-8.json").trim_end();
        let id = store_fixture("1702EX", fixture);
        let opened = open("1702EX", 0);
        assert_eq!(opened["draft"]["id"], json!(id));
        let kind = kind_of("1702EX").unwrap();
        let stored: Value = serde_json::from_str(fixture).unwrap();
        let map = agent::field_map(kind, &stored).unwrap();
        assert_eq!(agent::field_map(kind, &opened["draft"]).unwrap(), map);
        for (key, shown) in [
            ("txtPg2Pt4I49OtherTaxCrPmtDesc", "CREDIT B"),
            ("txtPg2Pt4I49OtherTaxCrPmtAmt", "700.00"),
            ("txtPg3Pt6I17OthersHAmt", "50.00"),
            ("txtPg3Pt6S2I3Description", "RESEARCH"),
            ("txtPg3Pt6S2I3Amount", "125.00"),
        ] {
            assert_eq!(map[&ex(key)], shown, "{key} files as stored");
            assert_eq!(opened["values"][ex(key)], shown, "{key} shows as stored");
        }
        for key in rows_annual_corporate::EX_ITEM_49 {
            assert_eq!(opened["locks"][key], Value::Null, "{key} is open");
        }
        // And prints as stored.
        let html = document("1702EX", &opened["draft"]);
        for (key, text) in [
            ("txtPg2Pt4I49OtherTaxCrPmtDesc", "CREDIT B"),
            ("txtPg3Pt6S2I3Description", "RESEARCH"),
        ] {
            let cell = html_cell("1702ex-2018", &ex(key));
            assert_eq!(
                bir_print::frozen_html::printed_text(&html, &cell),
                text,
                "{key} prints as stored"
            );
        }
        let notices: Vec<String> = opened["errors"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|error| error["message"].as_str())
            .filter(|message| message.contains("can't be changed on this page"))
            .map(str::to_string)
            .collect();
        let expected: Vec<String> = [
            "Schedule 1 item 17e",
            "Schedule 1 item 17f",
            "Schedule 1 item 17g",
            "Schedule 1 item 17h",
            "Schedule 2 row 2",
            "Schedule 2 row 3",
        ]
        .iter()
        .map(|item| rows_annual_corporate::ex_attached_notice(item))
        .collect();
        assert_eq!(notices, expected);
        save("1702EX", &opened["draft"]);
        let again = raw_row(id).1;
        let positive_zero = |text: &str| text.replace(":-0.0", ":0.0");
        let strip = |text: &str| {
            let mut value: Value = serde_json::from_str(&positive_zero(text)).unwrap();
            value.as_object_mut().unwrap().remove("profile_baseline");
            value
        };
        // The proven mshta `toFixed` writes positive zero. Resaving this old
        // row therefore normalizes its inert `-0.0` arithmetic residue; the
        // filed values themselves are unchanged.
        if again.contains("\"profile_baseline\"") {
            assert_eq!(strip(&again), strip(fixture), "the stored row");
            let at = again.find(",\"profile_baseline\":").unwrap();
            assert_eq!(
                positive_zero(&format!("{}}}", &again[..at])),
                positive_zero(fixture),
                "byte for byte apart from positive zero"
            );
        } else {
            assert_eq!(
                positive_zero(&again),
                positive_zero(fixture),
                "byte for byte apart from positive zero"
            );
        }
    });
}

/// 1702EX preview.1 (the pop-ups' last fixed lines) and the
/// locked-and-blank invariant: Schedule 1 item 17i, Schedule 2 item 4 and
/// Schedule 3 items 3, 6 and 8 show the first (more...) row, or OTHERS with
/// the subtotal once the pop-up holds two or more (form_1702ex.rs); they
/// say so and say they are computed.
#[test]
fn pr8_form_1702ex_folded_lines_say_what_fills_them() {
    setup();
    let opened = open("1702EX", 0);
    for (stem, expected_note) in [
        (
            "txtPg3Pt6I17OthersIDesc",
            "Enter it in the (more...) rows below.",
        ),
        (
            "txtPg3Pt6S2I4Description",
            "Enter it in the (more...) rows below.",
        ),
        (
            "txtPg3Pt6S3I3NonDeductExpenseOtherIncomeDesc",
            NOTE_COMPUTED,
        ),
        (
            "txtPg3Pt6S3I6NonTaxIncomeAndIncomeSubjectToFinTaxDesc",
            NOTE_COMPUTED,
        ),
        ("txtPg3Pt6S3I8SpecialDeductDesc", NOTE_COMPUTED),
    ] {
        assert_eq!(
            opened["waits"][ex(stem)],
            rows_annual_corporate::EX_FOLDED_WAITS,
            "{stem}"
        );
        assert_eq!(opened["lock_notes"][ex(stem)], expected_note, "{stem}");
    }
    let filled = fill(
        "1702EX",
        &opened["draft"],
        json!({
            ex("txtPg3Pt6S1I17_1Col1"): "Other A",
            ex("txtPg3Pt6S1I17_1Col2"): "100",
        }),
    );
    assert_eq!(filled["values"][ex("txtPg3Pt6I17OthersIDesc")], "OTHER A");
    let filled = fill(
        "1702EX",
        &filled["draft"],
        json!({
            ex("txtPg3Pt6S1I17_2Col1"): "Other B",
            ex("txtPg3Pt6S1I17_2Col2"): "50",
        }),
    );
    assert_eq!(filled["values"][ex("txtPg3Pt6I17OthersIDesc")], "OTHERS");
    assert_eq!(
        amount(&filled["values"], &ex("txtPg3Pt6I17OthersIAmt")),
        150.0
    );
}

/// 1702EX manual-3, R3.1, R3.2: Part III and the signature block show
/// their printed captions with a note and no box: the official runtime
/// disables every one at load and the model does not hold them, so the
/// print leaves them blank.
#[test]
fn pr8_form_1702ex_shut_items_show_their_caption_and_a_note() {
    setup();
    let form = schema_entry("1702EX").unwrap();
    let part = |name: &str| -> Vec<Value> {
        form["parts"]
            .as_array()
            .unwrap()
            .iter()
            .find(|p| p["n"] == name)
            .unwrap()["items"]
            .as_array()
            .unwrap()
            .clone()
    };
    let iii = part("Part III · Details of Payment");
    let numbers: Vec<&str> = iii.iter().map(|it| it["no"].as_str().unwrap()).collect();
    assert_eq!(numbers, ["24", "25", "26", "27"]);
    assert!(iii.iter().all(|it| {
        it["note"]
            .as_str()
            .is_some_and(|n| n.contains("cannot be filled here"))
    }));
    let sign = part("Part II · Total Tax Payable").last().unwrap().clone();
    assert!(
        sign["l"]
            .as_str()
            .unwrap()
            .starts_with("Signature over Printed Name")
    );
    assert!(
        sign["note"]
            .as_str()
            .is_some_and(|n| n.contains("cannot be filled here"))
    );
    let shut = disabled_at_load("1702ex-v2018c");
    let opened = open("1702EX", 0);
    let map = printed("1702EX", &opened["draft"]);
    for stem in [
        "txtPg1Pt3I24CashC1",
        "txtPg1Pt3I24Date",
        "txtPg1Pt3I25CheckC3",
        "txtPg1Pt3I26TaxDebitC2",
        "txtPg1Pt3I27OthersC4",
        "txtPg1Pt2AuthorizedRepresentative",
        "txtPg1Pt2Treasurer",
        "txtPg1Pt2TitleofSignatory",
        "txtPg1Pt2TINofSignatory2",
    ] {
        let key = ex(stem);
        assert_eq!(shut.get(&key), Some(&true), "{key} is disabled at load");
        assert!(!drawn_keys("1702EX").contains(&key), "{key}");
        assert!(
            map.get(&key)
                .is_none_or(|v| v.trim().is_empty() || v == "0"),
            "{key}: {:?}",
            map.get(&key)
        );
    }
}

/// 1702EX R8.0 (not a bug): the sheet prints one penalty line, item 21
/// "Add: Penalty - Compromise", which the official page leaves open for the
/// filer (inventory: not disabled) and form_1702ex.rs keeps as the entered
/// `penalties`; there is no surcharge or interest to compute, so rule 8's
/// computed group does not apply. The entry stays the filer's and item 22
/// recomputes from it.
#[test]
fn pr8_form_1702ex_compromise_stays_the_filers_entry() {
    setup();
    let kind = kind_of("1702EX").unwrap();
    assert!(penalties::groups(kind).is_empty());
    let text = sheet_text("1702ex-2018");
    assert!(text.contains("21 Add: Penalty - Compromise"));
    assert!(!text.contains("Surcharge"));
    let key = ex("txtPg1Pt2I21PenaltyCompromise");
    assert_eq!(disabled_at_load("1702ex-v2018c").get(&key), Some(&false));
    let opened = open("1702EX", 0);
    assert!(opened["locks"].get(&key).is_none());
    let filled = fill("1702EX", &opened["draft"], json!({ &key: "500" }));
    assert_eq!(filled["rejected"], json!({}));
    assert_eq!(
        amount(&filled["values"], &ex("txtPg1Pt2I22TotalAmtPayable")),
        500.0
    );
}

const RT: &str = "frm1702RT:";

fn rt(stem: &str) -> String {
    format!("{RT}{stem}")
}

/// 1702RT R3.0, R3.1, R3.5, manual-0: item 2 holds the year-end month and
/// year; the signature block's boxes sit under their printed captions in
/// Part II; Schedule V item 1, which the extracted schema left out, is
/// drawn and prints; the page counters are not drawn.
#[test]
fn pr8_form_1702rt_items_hold_their_printed_boxes() {
    setup();
    assert_eq!(
        item_keys("1702RT", "Page 1", "2"),
        [rt("ddlPg1I2Month"), rt("txtPg1I2Year")]
    );
    let part_ii = "Part II · Total Tax Payable";
    assert_eq!(
        item_keys("1702RT", part_ii, "21"),
        [
            rt("txtPg1Pt2I21TotalAmount"),
            rt("rdoPg1Pt2I21OverpaymentRefunded"),
            rt("rdoPg1Pt2I21OverpaymentIssued"),
            rt("rdoPg1Pt2I21OverpaymentCarried"),
        ]
    );
    for (key, caption) in [
        (
            "txtSignaturePresident",
            "Signature over Printed Name of President/Principal Officer/Authorized Representative",
        ),
        (
            "txtPg1Pt2Signatory1",
            "Signature over Printed Name of President/Principal Officer/Authorized Representative",
        ),
        (
            "txtPg1Pt2SignatoryTin1",
            "Signature over Printed Name of President/Principal Officer/Authorized Representative",
        ),
        (
            "txtSignatureTreasurer",
            "Signature over Printed Name of Treasurer/Assistant Treasurer",
        ),
        (
            "txtPg1Pt2Signatory2",
            "Signature over Printed Name of Treasurer/Assistant Treasurer",
        ),
        (
            "txtPg1Pt2SignatoryTin2",
            "Signature over Printed Name of Treasurer/Assistant Treasurer",
        ),
    ] {
        let at = placed("1702RT", &rt(key));
        assert_eq!(
            (at.part.as_str(), at.no.as_str(), at.label.as_str()),
            (part_ii, "", caption),
            "{key}"
        );
    }
    assert_eq!(
        caption_of("1702RT", &rt("txtSignaturePresident")),
        "Signature over Printed Name of President/Principal Officer/Authorized Representative"
    );
    for key in ["txtCurrentPage", "txtMaxPage", "txtRDO"] {
        assert!(!drawn_keys("1702RT").contains(&rt(key)), "{key}");
    }
    let net = rt("txtPg4Sc5I1NetIncome");
    let at = placed("1702RT", &net);
    assert_eq!((at.no.as_str(), at.t.as_str()), ("1", "money"));
    let opened = open("1702RT", 0);
    let filled = fill("1702RT", &opened["draft"], json!({ &net: "1800000" }));
    assert_eq!(filled["rejected"], json!({}));
    assert_eq!(
        filled["draft"]["schedule_5"]["item_1_net_income_or_loss_per_books"],
        json!(1_800_000)
    );
    assert_eq!(
        amount(&filled["values"], &rt("txtPg4Sc5I4Total")),
        1_800_000.0
    );
}

/// 1702RT R4.0 and preview.1 (the Part III dates): item 10 and the four
/// Part III dates take a typed MM/DD/YYYY date into the draft's date, an
/// empty box clears it, anything else is refused; the print fills the
/// sheet's MM, DD and YYYY combs from it (writer-cells date_joins).
#[test]
fn pr8_form_1702rt_dates_are_typed_dates() {
    setup();
    let opened = open("1702RT", 0);
    for (stem, path) in [
        ("txtPg1Pt1I10", "/incorporation_date"),
        // The Part III payment date boxes are absent here: the official
        // markup disables every payment input (BIR-Form1702RTv2018C.hta
        // lines 1027-1073), so they are not fillable at all (issue #851).
    ] {
        let key = rt(stem);
        assert_eq!(placed("1702RT", &key).t, "date", "{stem}");
        assert!(opened["locks"].get(&key).is_none(), "{stem} is open");
        let typed = fill("1702RT", &opened["draft"], json!({ &key: "03/15/2016" }));
        assert_eq!(typed["rejected"], json!({}), "{stem}");
        assert_eq!(
            typed["draft"].pointer(path),
            Some(&json!({"year": 2016, "month": 3, "day": 15})),
            "{stem}"
        );
        assert_eq!(typed["values"][&key], "03/15/2016", "{stem}");
        let cleared = fill("1702RT", &typed["draft"], json!({ &key: "" }));
        assert_eq!(cleared["draft"].pointer(path), Some(&Value::Null), "{stem}");
        let refused = fill("1702RT", &typed["draft"], json!({ &key: "2016-03-15" }));
        assert_eq!(
            refused["rejected"][&key],
            rows_annual_corporate::RT_DATE_REFUSAL,
            "{stem}"
        );
        assert_eq!(
            refused["draft"].pointer(path),
            typed["draft"].pointer(path),
            "{stem}"
        );
    }
    let typed = fill(
        "1702RT",
        &opened["draft"],
        json!({ rt("txtPg1Pt1I10"): "03/15/2016" }),
    );
    let cells = writer_cells("1702rt-2018c");
    let join = cells["date_joins"]
        .as_array()
        .unwrap()
        .iter()
        .find(|j| j["writer_key"] == rt("txtPg1Pt1I10").as_str())
        .unwrap()
        .clone();
    let html = document("1702RT", &typed["draft"]);
    let part =
        |field: &str| bir_print::frozen_html::printed_text(&html, join[field].as_str().unwrap());
    assert_eq!(
        (part("mm_html_id"), part("dd_html_id"), part("yyyy_html_id")),
        ("03".into(), "15".into(), "2016".into())
    );
}

/// 1702RT preview.1 (item 21's overpayment choice): the three boxes are
/// the draft's part_ii.overpayment_disposition (bound since PR 8's overpaid
/// seed in sample_payloads/form_1702rt.rs); on an overpaid return the
/// chosen box prints and validation stops asking; the form's own compute
/// clears the choice while item 16 is not an overpayment.
#[test]
fn pr8_form_1702rt_overpayment_choice_is_the_drafts() {
    setup();
    let boxes = [
        rt("rdoPg1Pt2I21OverpaymentRefunded").as_str().to_string(),
        rt("rdoPg1Pt2I21OverpaymentIssued"),
        rt("rdoPg1Pt2I21OverpaymentCarried"),
    ];
    let names: Vec<&str> = boxes.iter().map(String::as_str).collect();
    let opened = open("1702RT", 0);
    let overpaid = fill(
        "1702RT",
        &opened["draft"],
        json!({
            rt("txtPg2Pt4I27Sales"): "1000000",
            rt("txtPg2Pt4I48CreditableTaxWithheldFromPrevious"): "5000000",
        }),
    );
    assert!(amount(&overpaid["values"], &rt("txtPg1Pt2I16NetTax")) < 0.0);
    let ask = "Please select an option for Overpayment Radio Button on Page 1 Part II ";
    assert!(
        messages(&validate("1702RT", &overpaid["draft"]))
            .iter()
            .any(|m| m.starts_with(ask.trim_end()))
    );
    let picked = fill("1702RT", &overpaid["draft"], pick(&names, &boxes[0]));
    assert_eq!(picked["rejected"], json!({}));
    assert_eq!(
        picked["draft"]["part_ii"]["overpayment_disposition"],
        "Refund"
    );
    assert_eq!(picked["values"][&boxes[0]], "true");
    assert!(
        !messages(&validate("1702RT", &picked["draft"]))
            .iter()
            .any(|m| m.starts_with(ask.trim_end()))
    );
    let cell = writer_cells("1702rt-2018c")["xbox_joins"]
        .as_array()
        .unwrap()
        .iter()
        .find(|j| j["writer_key"] == boxes[0].as_str())
        .unwrap()["html_id"]
        .as_str()
        .unwrap()
        .to_string();
    assert_eq!(
        bir_print::frozen_html::printed_text(&document("1702RT", &picked["draft"]), &cell),
        "X"
    );
    // Not an overpayment: the form's compute clears the choice.
    let paid = fill("1702RT", &opened["draft"], pick(&names, &boxes[1]));
    assert!(paid["draft"]["part_ii"]["overpayment_disposition"].is_null());
}

/// 1702RT: the (Add more...) items' amounts and Schedule IV item 1 are
/// entries (probe.rs GATED_ENTRY), and every other derived box says the
/// form computes it (preview.1: Schedule IIIA item 4's B to D).
#[test]
fn pr8_form_1702rt_entries_open_and_computed_boxes_say_so() {
    setup();
    let opened = open("1702RT", 0);
    for stem in [
        "txtPg2Pt4I54C2",
        "txtPg3Sc1I17iC2",
        "txtPg3Sc2I4C3",
        "txtPg4Sc5I3C2",
        "txtPg4Sc5I6C2",
        "txtPg4Sc5I8C2",
        "txtPg4Sc4I1C1",
        "txtPg4Sc4I1C3",
    ] {
        assert!(opened["locks"].get(rt(stem)).is_none(), "{stem} is open");
    }
    let filled = fill(
        "1702RT",
        &opened["draft"],
        json!({ rt("txtPg2Pt4I54C1"): "Credit", rt("txtPg2Pt4I54C2"): "1234" }),
    );
    assert_eq!(filled["rejected"], json!({}));
    assert_eq!(
        amount(&filled["values"], &rt("txtPg2Pt4I55TotalTaxCredits")),
        1234.0
    );
    for stem in [
        "txtPg4Sc3AI4C3",
        "txtPg4Sc3AI4C4",
        "txtPg4Sc3AI4C5",
        "txtPg2Pt4I33TotalGross",
        "txtPg1Pt2I20TotalPenalties",
    ] {
        assert_eq!(opened["lock_notes"][rt(stem)], NOTE_COMPUTED, "{stem}");
    }
    assert_eq!(opened["values"][rt("txtPg4Sc3AI4C3")], "0");
    assert_eq!(
        opened["waits"][rt("txtPg4Sc3AI4C1")],
        rows_annual_corporate::RT_NOLCO_YEAR_WAITS
    );
}

/// 1702RT manual-2, 1702MX manual-4: every amount the sheet prints over a
/// whole-peso comb (writer-cells peso_joins) is a peso box showing whole
/// pesos; Number of Attachments is a count shown empty until typed (the new
/// draft keeps the official zeros, which still file).
#[test]
fn pr8_whole_peso_amounts_and_counts() {
    setup();
    for (code, slug) in [("1702RT", "1702rt-2018c"), ("1702MX", "1702mx-2018c")] {
        let cells = writer_cells(slug);
        let def = kind_of(code).unwrap().definition();
        let mut checked = 0;
        for join in cells["peso_joins"].as_array().unwrap() {
            let key = join["writer_key"].as_str().unwrap();
            let Some(at) = drawn(code).into_iter().find(|d| d.key == key) else {
                continue;
            };
            if at.t == "pct" {
                continue;
            }
            assert_eq!(at.t, "money", "{code} {key}");
            let form = schema_entry(code).unwrap();
            let whole = form["parts"]
                .as_array()
                .unwrap()
                .iter()
                .flat_map(|p| p["items"].as_array().unwrap())
                .flat_map(|it| it["f"].as_array().into_iter().flatten())
                .find(|f| f["k"] == key)
                .is_some_and(|f| f["w"] == true);
            let amount_bound = matches!(
                def.bindings.get(key).map(|b| &b.binding),
                Some(Binding::Amount { .. })
            );
            let official_whole =
                crate::screen_form_module::official_entry::official_whole(code, key) == Some(true);
            assert_eq!(whole, !amount_bound || official_whole, "{code} {key}");
            checked += 1;
        }
        assert!(checked >= 8, "{code}: {checked}");
    }
    for (code, key, zeros) in [
        ("1702RT", "frm1702RT:txtPg1Pt2PagesFilled", "000"),
        ("1702MX", "frm1702MX:txtPg1P2I23NumOfAttachments", "00"),
    ] {
        assert_eq!(placed(code, key).t, "int", "{code}");
        let opened = open(code, 0);
        assert_eq!(
            agent::field_map(kind_of(code).unwrap(), &opened["draft"]).unwrap()[key],
            zeros,
            "{code} files the official zeros"
        );
        assert_eq!(opened["values"][key], "", "{code}");
        let typed = fill(code, &opened["draft"], json!({ key: "2" }));
        assert_eq!(typed["values"][key], "2", "{code}");
    }
}

const MX: &str = "frm1702MX:";

fn mx(stem: &str) -> String {
    format!("{MX}{stem}")
}

/// 1702MX R3.0, validation.0: the date of incorporation (txtPg1Pt1I8) is
/// item 10, where the sheet prints it, so the official message naming
/// "Part I Item 10" sits under item 10.
#[test]
fn pr8_form_1702mx_item_10_is_the_date_of_incorporation() {
    setup();
    let key = mx("txtPg1Pt1I8");
    let at = placed("1702MX", &key);
    assert_eq!(
        (at.part.as_str(), at.no.as_str(), at.t.as_str()),
        ("Part I · Background Information", "10", "date")
    );
    assert_eq!(
        caption_of("1702MX", &key),
        "10 Date of Incorporation/Organization (MM/DD/YYYY)"
    );
    let opened = open("1702MX", 0);
    let validated = validate("1702MX", &opened["draft"]);
    let error = validated["errors"]
        .as_array()
        .unwrap()
        .iter()
        .find(|e| {
            e["message"] == "Please provide Date of Incorporation / Organization (Part I Item 10)."
        })
        .expect("the official message");
    assert!(
        error["keys"]
            .as_array()
            .unwrap()
            .iter()
            .any(|k| k == key.as_str())
    );
}

/// 1702MX R3.14 and the signature block: Part III items 23-26 and the
/// signatories show their printed captions with a note and no box; the
/// official runtime disables every one at load and the field map never
/// writes them.
#[test]
fn pr8_form_1702mx_shut_items_show_their_caption_and_a_note() {
    setup();
    let form = schema_entry("1702MX").unwrap();
    let iii = form["parts"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["n"] == "Part III · Details of Payment")
        .unwrap()["items"]
        .as_array()
        .unwrap()
        .clone();
    let numbers: Vec<&str> = iii.iter().map(|it| it["no"].as_str().unwrap()).collect();
    assert_eq!(numbers, ["23", "24", "25", "26"]);
    assert!(iii.iter().all(|it| {
        it["note"]
            .as_str()
            .is_some_and(|n| n.contains("cannot be filled here"))
    }));
    let shut = disabled_at_load("1702mx-v2018c");
    let opened = open("1702MX", 0);
    let map = printed("1702MX", &opened["draft"]);
    let mut keys: Vec<String> = [
        "txtPg1Pt1I27CheckC3",
        "txtPg1Pt1I27CheckC4",
        "txtPg1Pt1I28TaxDebitC3",
        "txtPg1Pt1I28TaxDebitC4",
        "txtPg1Pt1I29OthersC3",
        "txtPg1Pt1I29OthersC4",
        "txtPg1Pt2TitleofSignatory",
        "txtPg1Pt2TINofSignatory",
        "txtPg1Pt2TitleofSignatory2",
        "txtPg1Pt2TINofSignatory2",
        "txtPg1Pt1I26CashC1",
        "txtPg1Pt1I26CashC2",
    ]
    .iter()
    .map(|s| mx(s))
    .collect();
    keys.extend(
        ["txtPg1Pt1I29Others", "txtPg1Pt1I27CheckC1"]
            .iter()
            .map(|s| mx(s)),
    );
    for key in keys {
        assert_eq!(shut.get(&key), Some(&true), "{key} is disabled at load");
        assert!(!drawn_keys("1702MX").contains(&key), "{key}");
        assert!(map.get(&key).is_none_or(|v| v.trim().is_empty()), "{key}");
    }
}

/// 1702MX R2.2 (not a bug): txtPg1AttMPt5ScAIt6 is not the TIN but an
/// Attachment M annex box (rules/forms/1702mx-v2018c/fields.json: item 6
/// of the annex, at most 10 characters), and the four-page sheet has no
/// annex pages (writer-cells not_joined), so it stays off the page and the
/// print.
#[test]
fn pr8_form_1702mx_annex_box_is_not_the_tin() {
    let key = mx("txtPg1AttMPt5ScAIt6");
    let fields: Value = serde_json::from_str(
        &std::fs::read_to_string(format!("{}/rules/forms/1702mx-v2018c/fields.json", root()))
            .unwrap(),
    )
    .unwrap();
    let field = fields["fields"]
        .as_array()
        .unwrap()
        .iter()
        .find(|f| f["field_key"] == key.as_str())
        .unwrap();
    assert_eq!(field["constraints"]["max_length"], 10);
    assert!(
        writer_cells("1702mx-2018c")["not_joined"]
            .as_array()
            .unwrap()
            .iter()
            .any(|e| {
                e["writer_keys"]
                    .as_array()
                    .is_some_and(|keys| keys.iter().any(|k| k == key.as_str()))
                    && e["reason"].as_str().unwrap().contains("annex")
            })
    );
    assert!(!drawn_keys("1702MX").contains(&key));
}

/// 1702MX Schedule 9 item 1 is typed like items 2 and 3 (probe.rs
/// GATED_ENTRY), and the Schedule 7.1 and 8.1 item 7 years say what fills
/// them.
#[test]
fn pr8_form_1702mx_schedule_9_row_1_and_nolco_years() {
    setup();
    let opened = open("1702MX", 0);
    for stem in [
        "txtPg7Sc9I1",
        "txtPg7Sc9I1CA",
        "txtPg7Sc9I1CB",
        "txtPg7Sc9I1CF",
    ] {
        assert_eq!(
            opened["locks"][mx(stem)],
            json!("MCIT applies to this return."),
            "{stem} is shut until MCIT applies"
        );
    }
    assert_eq!(
        opened["waits"][mx("txtPg3IShed7_7Year")],
        rows_annual_corporate::MX_NOLCO_7_YEAR_WAITS
    );
    assert_eq!(
        opened["waits"][mx("txtPg4IShed8_7Year")],
        rows_annual_corporate::MX_NOLCO_8_YEAR_WAITS
    );
    assert_eq!(
        opened["lock_notes"][mx("txtPg3IShed7_7Year")],
        NOTE_COMPUTED
    );
    // The rates the draft keeps as a PercentInput stay shut with their own
    // reason: they are entries, never "computed".
    assert_ne!(opened["lock_notes"][mx("txtPg2Sc2It14B")], NOTE_COMPUTED);
}

/// 1702MX R3.3, R3.6 and the printed order on every form: within each
/// part the item numbers never go backwards (1702MX's Schedule 5 read 18
/// then 1d), and a schedule's rows follow their schedule.
#[test]
fn pr8_item_numbers_run_forward_in_every_part() {
    let lead = |no: &str| -> Option<u32> {
        let digits: String = no.chars().take_while(|c| c.is_ascii_digit()).collect();
        digits.parse().ok()
    };
    for (code, _, _) in FORMS {
        let form = schema_entry(code).unwrap();
        for part in form["parts"].as_array().unwrap() {
            if part["n"] == "Not on the printed sheet" {
                continue;
            }
            let numbers: Vec<u32> = part["items"]
                .as_array()
                .unwrap()
                .iter()
                .filter_map(|it| lead(it["no"].as_str().unwrap_or("")))
                .collect();
            assert!(
                numbers.windows(2).all(|pair| pair[0] <= pair[1]),
                "{code} {}: {numbers:?}",
                part["n"]
            );
        }
    }
    // 1702MX Schedule 5: items 1 to 18, Schedule 6 rows 1 to 5 in their own
    // part.
    let five: Vec<String> = schema_entry("1702MX").unwrap()["parts"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["n"].as_str().unwrap().starts_with("Schedule 5 ·"))
        .unwrap()["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|it| it["no"].as_str().unwrap().to_string())
        .collect();
    let expected: Vec<String> = (1..=18).map(|n| n.to_string()).collect();
    assert_eq!(five, expected);
}

/// 1702MX R3.11, 1702EX R3.7: item 13's options are the printed methods,
/// never "Method of deduc …".
#[test]
fn pr8_method_of_deduction_options_read_as_printed() {
    for (code, keys) in [
        (
            "1702MX",
            [
                "frm1702MX:rdoPg1Pt1I13MethodOfDeducItemized",
                "frm1702MX:rdoPg1Pt1I13MethodOfDeducOptional",
            ],
        ),
        (
            "1702EX",
            [
                "frm1702EX:rdoPg1Pt1I13MethodOfDeducItemized",
                "frm1702EX:rdoPg1Pt1I13MethodOfDeducOptional",
            ],
        ),
    ] {
        let text = sheet_text(slug_of(code));
        for key in keys {
            let label = field_label(code, key);
            assert!(
                !label.to_ascii_lowercase().contains("method of deduc"),
                "{code} {key}: {label:?}"
            );
            let head = label.split(" [").next().unwrap();
            let head = head.split(" – ").next().unwrap();
            assert!(text.contains(head), "{code} {key}: {head:?} is printed");
        }
    }
}

// ------------------------------------------------------- PR 8 review fixes

/// What a box shows holds nothing: blank, zero or unticked.
fn shows_nothing(values: &Value, key: &str) -> bool {
    let shown = values[key].as_str().unwrap_or_default().trim();
    shown.is_empty()
        || shown == "false"
        || agent::parse_amount(shown).is_some_and(|amount| amount == 0.0)
}

/// An answer that clears boxes the filer typed (the page's flush with the
/// host's `removes`): it asks first, naming every typed box it clears;
/// Cancel keeps the page's draft, which still holds them; Continue applies
/// the answer and clears them; Undo (form_page.js undoRemoval:
/// screen_form_fill of the draft from before the answer, no edits) brings
/// back that draft exactly.
fn asks_then_undoes(code: &str, typed: &Value, answer: Value, lost: &[String]) {
    for key in lost {
        assert!(
            !shows_nothing(&typed["values"], key),
            "{code}: {key} was typed"
        );
    }
    let asked = fill(code, &typed["draft"], answer.clone());
    assert_eq!(asked["rejected"], json!({}), "{code}: {answer}");
    let removes = &asked["removes"];
    let message = removes["message"].as_str().unwrap_or_else(|| {
        panic!("{code}: {answer} asks first: {removes}");
    });
    assert!(message.ends_with("Continue?"), "{code}: {message}");
    let named: BTreeSet<String> = removes["keys"]
        .as_array()
        .unwrap()
        .iter()
        .map(|k| k.as_str().unwrap().to_string())
        .collect();
    for key in lost {
        assert!(named.contains(key), "{code}: {key} is named in {named:?}");
        assert!(
            shows_nothing(&asked["values"], key),
            "{code}: Continue clears {key}: {:?}",
            asked["values"][key]
        );
    }
    assert_eq!(removes["rows"], json!(named.len()), "{code}");
    assert_eq!(
        removes["done"],
        json!(format!(
            "Cleared {} {}",
            named.len(),
            if named.len() == 1 { "box" } else { "boxes" }
        )),
        "{code}"
    );
    // Cancel and Undo: the draft from before the answer, unchanged.
    let back = fill(code, &typed["draft"], json!({}));
    assert_eq!(back["draft"], typed["draft"], "{code}: exactly as before");
    assert!(
        back["removes"].is_null(),
        "{code}: nothing is asked again: {}",
        back["removes"]
    );
    for key in lost {
        assert_eq!(back["values"][key], typed["values"][key], "{code}: {key}");
    }
}

fn typed(code: &str, draft: &Value, edits: Value) -> Value {
    let filled = fill(code, draft, edits.clone());
    assert_eq!(filled["rejected"], json!({}), "{code}: {edits}");
    assert!(filled["removes"].is_null(), "{code}: {edits}");
    filled
}

/// PR 8 review H1: 1702RT Schedule IV column C (Excess MCIT) rows 2 and 3
/// are the form's (recompute writes MCIT less normal income tax; the
/// official page disables them at load, runtime-control-inventory-v796.json
/// source lines 3188 and 3215, like row 1's at 3161): locked, a typed value
/// is refused, and column B, which the probe once bound them to, is
/// untouched.
#[test]
fn pr8_form_1702rt_schedule_iv_column_c_is_the_forms() {
    setup();
    let inventory = disabled_at_load("1702rt-v2018c");
    let opened = open("1702RT", 0);
    let dated = typed(
        "1702RT",
        &opened["draft"],
        json!({ rt("txtPg1Pt1I10"): "01/02/2015", rt("txtPg4Sc4I2C3"): "4000", rt("txtPg4Sc4I3C3"): "3000" }),
    );
    for (row, c, b) in [(1, "txtPg4Sc4I2C4", 4000), (2, "txtPg4Sc4I3C4", 3000)] {
        assert_eq!(inventory.get(&rt(c)), Some(&true), "{c} is shut at load");
        assert!(opened["locks"].get(rt(c)).is_some(), "{c} is locked");
        assert_eq!(opened["lock_notes"][rt(c)], NOTE_COMPUTED, "{c}");
        let refused = fill("1702RT", &dated["draft"], json!({ rt(c): "999" }));
        assert!(refused["rejected"].get(rt(c)).is_some(), "{c} is refused");
        assert_eq!(refused["draft"], dated["draft"], "{c}: nothing changes");
        assert_eq!(
            refused["draft"]["schedule_4"]["rows"][row]["mcit"],
            json!(b),
            "{c}: column B keeps what was typed"
        );
        assert_eq!(amount(&refused["values"], &rt(c)), f64::from(b), "{c}");
    }
}

/// PR 8 review H2 (1702RT): the Optional Standard Deduction clears
/// Schedules I, II and IIIA, the (Add more...) rows and Part V item 57;
/// MCIT no longer applying (a later date of incorporation) clears Schedule
/// IV and items 42 and 45; Amended Return No clears item 51 (oracle:
/// form_1702rt_official.rs official_recompute). Each asks first and Undo
/// brings everything back.
#[test]
fn pr8_form_1702rt_answers_that_clear_typed_boxes_ask_first() {
    setup();
    let opened = open("1702RT", 0);
    let deduction = [
        rt("rdoPg1Pt1I13ItemizedDeduction"),
        rt("rdoPg1Pt1I13OptionalStandard"),
    ];
    let names: Vec<&str> = deduction.iter().map(String::as_str).collect();
    let itemized = typed("1702RT", &opened["draft"], pick(&names, &deduction[0]));
    let osd_lost = [
        rt("txtPg3Sc1I10PensionTrust"),
        rt("txtPg3Sc2I1C3"),
        rt("txtPg2Pt5I57SpecialAllowable"),
        // The single added row typed below is item 17i's line.
        rt("txtPg3Sc1I17iC2"),
    ];
    let typed_osd = typed(
        "1702RT",
        &itemized["draft"],
        json!({
            &osd_lost[0]: "5000",
            rt("txtPg3Sc2I1C1"): "Pension",
            rt("txtPg3Sc2I1C2"): "RA 4917",
            &osd_lost[1]: "600",
            &osd_lost[2]: "100",
            rt("txtPg3Sc1I17i.1C1"): "Training",
            rt("txtPg3Sc1I17i.1C2"): "250",
        }),
    );
    asks_then_undoes("1702RT", &typed_osd, pick(&names, &deduction[1]), &osd_lost);

    let mcit_lost = [
        rt("txtPg4Sc4I1C3"),
        rt("txtPg2Pt4I42MinimumCorporate"),
        rt("txtPg2Pt4I45IncomeTaxPaymentUnderMCIT"),
    ];
    // Item 42 opens once MCIT applies and item 39 is above zero.
    let earning = typed(
        "1702RT",
        &opened["draft"],
        json!({ rt("txtPg1Pt1I10"): "01/02/2015", rt("txtPg2Pt4I27Sales"): "1000000" }),
    );
    let typed_mcit = typed(
        "1702RT",
        &earning["draft"],
        json!({
            rt("txtPg4Sc4I1C1"): "2024",
            &mcit_lost[0]: "1000",
            &mcit_lost[1]: "5000",
            &mcit_lost[2]: "300",
        }),
    );
    asks_then_undoes(
        "1702RT",
        &typed_mcit,
        json!({ rt("txtPg1Pt1I10"): "03/15/2024" }),
        &mcit_lost,
    );

    let amended = typed(
        "1702RT",
        &opened["draft"],
        json!({ rt("rdoPg1I3Ammend"): "Yes" }),
    );
    let item_51 = rt("txtPg2Pt4I51TaxPaidInReturn");
    let typed_51 = typed("1702RT", &amended["draft"], json!({ &item_51: "700" }));
    asks_then_undoes(
        "1702RT",
        &typed_51,
        json!({ rt("rdoPg1I3Ammend"): "No" }),
        &[item_51],
    );
}

/// 1702MX Schedule 3 Item 27 is typed while Amended Return is Yes, shut by
/// Amended Return No, and kept through the app's save, reopen, print and upload.
#[test]
fn mx_disabled_schedule_3_item_27_is_kept_through_reopen_print_and_payload() {
    setup();
    let opened = open_for(TIN, "1702MX", 2024, 0);
    let amended = typed(
        "1702MX",
        &opened["draft"],
        json!({ mx("rdoPg1I3Amended"): "Yes" }),
    );
    let item_27 = [
        mx("txtPg2Sc3It27A"),
        mx("txtPg2Sc3It27B"),
        mx("txtPg2Sc3It27C"),
    ];
    let typed_27 = typed(
        "1702MX",
        &amended["draft"],
        json!({ &item_27[0]: "111", &item_27[1]: "222", &item_27[2]: "333" }),
    );
    let totals_open: Vec<Value> = ["A", "B", "C"]
        .into_iter()
        .map(|column| typed_27["values"][mx(&format!("txtPg2Sc3It32{column}"))].clone())
        .collect();
    let closed = typed(
        "1702MX",
        &typed_27["draft"],
        json!({ mx("rdoPg1I3Amended"): "No" }),
    );
    let totals_closed: Vec<Value> = ["A", "B", "C"]
        .into_iter()
        .map(|column| closed["values"][mx(&format!("txtPg2Sc3It32{column}"))].clone())
        .collect();
    assert_eq!(
        totals_closed, totals_open,
        "totals keep the disabled values"
    );
    for key in &item_27 {
        assert_eq!(
            closed["relock_notes"][key],
            json!("Schedule 3 item 27 is for an amended return."),
            "the kept value is locked, never announced as cleared"
        );
    }

    let completed = typed(
        "1702MX",
        &closed["draft"],
        json!({
            mx("chkPg1I5ATCR2"): "true",
            mx("drpPg1I5ATCR2"): "IC010",
            mx("txtPg1Pt1I8"): "01/02/2015",
            mx("rdoPg1Pt1I13MethodOfDeduc"): "Itemized",
            mx("rdoPg1Pt2I21CarriedOver"): "true",
        }),
    );
    assert_eq!(completed["rejected"], json!({}));
    let saved = save("1702MX", &completed["draft"]);
    let reopened = open_for(TIN, "1702MX", 2024, 0);
    assert_eq!(reopened["draft"], saved["draft"], "reopens as stored");
    let html = app_print_document("1702MX", &reopened["draft"]);
    for (index, key) in item_27.iter().enumerate() {
        assert_eq!(
            reopened["draft"]["schedule_3"]["items_20_to_33"][7]
                [["exempt", "special", "regular"][index]]["amount"],
            json!((index + 1) * 111),
            "stored {key}"
        );
        let cell = html_cell(slug_of("1702MX"), key);
        assert_eq!(
            crate::static_html::cell_text(&html, &cell),
            ((index + 1) * 111).to_string(),
            "print cell for {key}"
        );
    }
    let stored: bir_core::forms::form_1702mx::Form1702MXDraft =
        serde_json::from_value(reopened["draft"].clone()).unwrap();
    let payload = bir_core::official_xml::write(
        bir_core::official_xml::layout(
            bir_core::forms::form_1702mx_official::FORM_1702MX_LAYOUT_ID,
        )
        .unwrap(),
        &stored.to_official_field_map(),
    )
    .unwrap();
    for (key, amount) in [
        ("frm1702MX:txtPg2Sc3It27A", "111"),
        ("frm1702MX:txtPg2Sc3It27B", "222"),
        ("frm1702MX:txtPg2Sc3It27C", "333"),
    ] {
        assert!(
            payload.contains(&format!("{key}={amount}{key}=")),
            "{key} payload"
        );
    }
    let filing = validate("1702MX", &reopened["draft"]);
    assert_eq!(filing["errors"], json!([]), "the screen-edited draft files");
}

/// PR 8 review H2 (1702MX): the Optional Standard Deduction clears column C
/// of Schedules 5, 6 and 7.1; Amended Return No keeps item 27 while disabled;
/// MCIT no longer applying clears Schedule 9 (oracle: form_1702mx_official.rs
/// official_recompute).
#[test]
fn pr8_form_1702mx_answers_that_clear_typed_boxes_ask_first() {
    setup();
    let opened = open("1702MX", 0);
    let method = mx("rdoPg1Pt1I13MethodOfDeduc");
    let itemized = typed("1702MX", &opened["draft"], json!({ &method: "Itemized" }));
    let osd_lost = [mx("txtPg3Sc5Itm1C"), mx("txtPg6Sc6I1CC")];
    let typed_osd = typed(
        "1702MX",
        &itemized["draft"],
        json!({
            &osd_lost[0]: "5000",
            mx("txtPg6Sc6I1description"): "Pension",
            mx("txtPg6Sc6I1legal"): "RA 4917",
            &osd_lost[1]: "300",
        }),
    );
    asks_then_undoes(
        "1702MX",
        &typed_osd,
        json!({ &method: "Optional" }),
        &osd_lost,
    );

    let amended = typed(
        "1702MX",
        &opened["draft"],
        json!({ mx("rdoPg1I3Amended"): "Yes" }),
    );
    let item_27 = [
        mx("txtPg2Sc3It27A"),
        mx("txtPg2Sc3It27B"),
        mx("txtPg2Sc3It27C"),
    ];
    let typed_27 = typed(
        "1702MX",
        &amended["draft"],
        json!({ &item_27[0]: "111", &item_27[1]: "222", &item_27[2]: "333" }),
    );
    let totals_open: Vec<Value> = ["A", "B", "C"]
        .into_iter()
        .map(|column| typed_27["values"][mx(&format!("txtPg2Sc3It32{column}"))].clone())
        .collect();
    let closed = typed(
        "1702MX",
        &typed_27["draft"],
        json!({ mx("rdoPg1I3Amended"): "No" }),
    );
    for (index, key) in item_27.iter().enumerate() {
        assert_eq!(
            closed["draft"]["schedule_3"]["items_20_to_33"][7]
                [["exempt", "special", "regular"][index]]["amount"],
            json!((index + 1) * 111),
            "closed gate keeps {key}"
        );
    }
    let totals_closed: Vec<Value> = ["A", "B", "C"]
        .into_iter()
        .map(|column| closed["values"][mx(&format!("txtPg2Sc3It32{column}"))].clone())
        .collect();
    assert_eq!(
        totals_closed, totals_open,
        "totals keep the disabled values"
    );
    let saved = save("1702MX", &closed["draft"]);
    let reopened = open("1702MX", 0);
    assert_eq!(reopened["draft"], saved["draft"], "reopens as stored");
    let html = app_print_document("1702MX", &reopened["draft"]);
    for (index, key) in item_27.iter().enumerate() {
        assert!(
            !shows_nothing(&reopened["values"], key),
            "stored {key} is shown"
        );
        let cell = html_cell(slug_of("1702MX"), key);
        assert_eq!(
            crate::static_html::cell_text(&html, &cell),
            ((index + 1) * 111).to_string(),
            "print cell for {key}"
        );
    }

    let schedule_9 = mx("txtPg7Sc9I1CB");
    let typed_9 = typed(
        "1702MX",
        &opened["draft"],
        json!({ mx("txtPg1Pt1I8"): "01/02/2015", &schedule_9: "1000" }),
    );
    asks_then_undoes(
        "1702MX",
        &typed_9,
        json!({ mx("txtPg1Pt1I8"): "03/15/2024" }),
        &[schedule_9],
    );
}

/// PR 8 review H2 (1702EX): the Optional Standard Deduction clears items
/// 17D to 17I and the Schedule 2 rows (form_1702ex.rs recompute:
/// disableForOSD).
#[test]
fn pr8_form_1702ex_osd_asks_before_clearing_typed_boxes() {
    setup();
    let opened = open("1702EX", 0);
    let method = ex("rdoPg1Pt1I13MethodOfDeduc");
    let itemized = typed("1702EX", &opened["draft"], json!({ &method: "Itemized" }));
    let lost = [
        ex("txtPg3Pt6S1I1Ammortization"),
        ex("txtPg3Pt6I17OthersDAmt"),
        ex("txtPg3Pt6S2I1Amount"),
    ];
    let typed_osd = typed(
        "1702EX",
        &itemized["draft"],
        json!({
            &lost[0]: "5000",
            ex("txtPg3Pt6I17OthersDDesc"): "Training",
            &lost[1]: "200",
            ex("txtPg3Pt6S2I1Description"): "Pension",
            ex("txtPg3Pt6S2I1LegalBasis"): "RA 4917",
            &lost[2]: "300",
        }),
    );
    asks_then_undoes("1702EX", &typed_osd, json!({ &method: "Optional" }), &lost);
}

/// PR 8 review M2: item 21's overpayment choice, which recompute clears
/// once item 16 is no longer an overpayment, is a typed answer the page
/// asks about first (1702RT and 1702MX).
#[test]
fn pr8_overpayment_choice_cleared_by_an_amount_asks_first() {
    setup();
    for (code, sales, credit, net, refund) in [
        (
            "1702RT",
            rt("txtPg2Pt4I27Sales"),
            rt("txtPg2Pt4I48CreditableTaxWithheldFromPrevious"),
            rt("txtPg1Pt2I16NetTax"),
            rt("rdoPg1Pt2I21OverpaymentRefunded"),
        ),
        (
            "1702MX",
            mx("txtPg2Sc2Itm1C"),
            mx("txtPg2Sc3It20C"),
            mx("txtPg1Pt2I16NetTaxPayable"),
            mx("rdoPg1Pt2I21Refund"),
        ),
    ] {
        let opened = open(code, 0);
        let overpaid = typed(
            code,
            &opened["draft"],
            json!({ &sales: "1000000", &credit: "5000000" }),
        );
        assert!(amount(&overpaid["values"], &net) < 0.0, "{code}");
        let chosen = typed(code, &overpaid["draft"], json!({ &refund: "true" }));
        assert_eq!(
            chosen["draft"]["part_ii"]["overpayment_disposition"], "Refund",
            "{code}"
        );
        asks_then_undoes(code, &chosen, json!({ &credit: "0" }), &[refund]);
    }
}

/// PR 8 review H3: 1702MX's rates (Schedule 1 item 4, Schedule 2 item 14 B
/// and C) are typed as percents: the draft keeps hundredths and the lexeme
/// the official field map writes (form_1702mx_official.rs: item 4 one
/// decimal, items 14 two), so the upload is the official one; 15B and 15C
/// follow; validation passes with the IPA relief complete. A rate with more
/// decimals than the field map writes, or of 100 or more, is refused.
#[test]
fn pr8_form_1702mx_rates_are_typed_percents() {
    setup();
    let opened = open("1702MX", 0);
    for key in [
        "txtPg2Pt4I34SpecialTaxRate",
        "txtPg2Sc2It14B",
        "txtPg2Sc2It14C",
    ] {
        assert_eq!(placed("1702MX", &mx(key)).t, "pct", "{key}");
        assert!(opened["locks"].get(mx(key)).is_none(), "{key} is open");
        assert_eq!(opened["values"][mx(key)], "", "{key}: blank until typed");
    }
    let relief = typed(
        "1702MX",
        &opened["draft"],
        json!({
            mx("Inst"): "APg2Part4",
            mx("rdoPg1Pt1I13MethodOfDeduc"): "Itemized",
            mx("txtPg2Sc2Itm1B"): "1000000",
            mx("txtPg2Sc2Itm1C"): "2000000",
            mx("txtPg2Pt4I31CB"): "PEZA",
            mx("txtPg2Pt4I32CB"): "RA 7916",
            mx("txtPg2Pt4I33CB"): "Manufacturing",
            mx("txtPg2Pt4I35CB"): "01/01/2020",
            mx("txtPg2Pt4I36CB"): "12/31/2030",
        }),
    );
    let relief_errors = |validated: &Value| -> Vec<String> {
        validated["errors"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|e| {
                let field = e["field"].as_str().unwrap_or_default();
                field.starts_with("relief") || field.starts_with("schedule_2.item_14")
            })
            .map(|e| e["message"].as_str().unwrap().to_string())
            .collect()
    };
    assert!(
        !relief_errors(&validate("1702MX", &relief["draft"])).is_empty(),
        "without the special rate the relief is incomplete"
    );
    let rated = typed(
        "1702MX",
        &relief["draft"],
        json!({
            mx("txtPg2Pt4I34SpecialTaxRate"): "5",
            mx("txtPg2Sc2It14B"): "5",
            mx("txtPg2Sc2It14C"): "25%",
        }),
    );
    let draft = &rated["draft"];
    assert_eq!(
        draft["relief_basis"]["special_tax_rate"],
        json!({"hundredths": 500, "raw": "5.0"})
    );
    assert_eq!(
        draft["schedule_2"]["item_14_special_rate"],
        json!({"hundredths": 500, "raw": "5.00"})
    );
    assert_eq!(
        draft["schedule_2"]["item_14_regular_rate"],
        json!({"hundredths": 2500, "raw": "25.00"})
    );
    let map = agent::field_map(kind_of("1702MX").unwrap(), draft).unwrap();
    assert_eq!(map[&mx("txtPg2Pt4I34SpecialTaxRate")], "5.0");
    assert_eq!(map[&mx("txtPg2Sc2It14B")], "5.00");
    assert_eq!(map[&mx("txtPg2Sc2It14C")], "25.00");
    assert_eq!(rated["values"][mx("txtPg2Sc2It14B")], "5.00");
    assert_eq!(amount(&rated["values"], &mx("txtPg2Sc2It15B")), 50_000.0);
    let item_13c = amount(&rated["values"], &mx("txtPg2Sc2It13C"));
    assert!(item_13c > 0.0);
    assert_eq!(
        amount(&rated["values"], &mx("txtPg2Sc2It15C")),
        (item_13c * 0.25 + 0.5).floor()
    );
    assert_eq!(
        relief_errors(&validate("1702MX", draft)),
        Vec::<String>::new(),
        "the IPA relief is complete"
    );
    for (key, text) in [
        ("txtPg2Pt4I34SpecialTaxRate", "5.25"),
        ("txtPg2Sc2It14B", "5.125"),
        ("txtPg2Sc2It14B", "12.55"),
        ("txtPg2Sc2It14C", "12.55"),
        ("txtPg2Sc2It14C", "100"),
        ("txtPg2Sc2It14C", "abc"),
        // Round 2: never wrapped (42949673 * 100 overflows an i32 into 0.04).
        ("txtPg2Sc2It14C", "42949673"),
        ("txtPg2Sc2It14B", "21474837"),
        ("txtPg2Pt4I34SpecialTaxRate", "42949673"),
        // Round 2: a lone "%" is not a rate (blank clears; "%" is refused).
        ("txtPg2Sc2It14B", "%"),
        ("txtPg2Sc2It14B", "5%%"),
    ] {
        let refused = fill("1702MX", draft, json!({ mx(key): text }));
        assert!(refused["rejected"].get(mx(key)).is_some(), "{key} {text}");
        assert_eq!(refused["draft"], *draft, "{key} {text}");
    }
    for key in ["txtPg2Sc2It14B", "txtPg2Sc2It14C"] {
        let tenths = typed("1702MX", draft, json!({ mx(key): "12.5" }));
        assert_eq!(
            tenths["values"][mx(key)],
            "12.50",
            "{key}: one decimal is kept"
        );
    }
    let cleared = typed("1702MX", draft, json!({ mx("txtPg2Sc2It14B"): "" }));
    assert_eq!(
        cleared["draft"]["schedule_2"]["item_14_special_rate"],
        json!({"hundredths": null, "raw": ""})
    );
    assert_eq!(cleared["values"][mx("txtPg2Sc2It14B")], "");
}

/// 1702MX's rate boxes print one digit after the point, so each takes at
/// most one decimal: 12.55 is refused with the reason in the box's message
/// and the draft keeps what it had.
#[test]
fn form_1702mx_rates_take_one_decimal_and_say_why() {
    setup();
    let opened = open("1702MX", 0);
    for key in [
        "txtPg2Pt4I34SpecialTaxRate",
        "txtPg2Sc2It14B",
        "txtPg2Sc2It14C",
    ] {
        let refused = fill("1702MX", &opened["draft"], json!({ mx(key): "12.55" }));
        assert_eq!(
            refused["rejected"][mx(key)],
            rows_annual_corporate::MX_RATE_REFUSAL,
            "{key}"
        );
        assert_eq!(refused["draft"], opened["draft"], "{key}");
    }
}

/// PR 8 review H4 and round 2 item 1: 1702RT item 42 MCIT Due follows the
/// official page (enableMCITFields, computeP2Pt4I42 and computeP2Pt4I43).
/// From 2020 it is the filer's entry while MCIT applies, with net taxable
/// income, with none and with a loss: item 43 is the higher of items 41 and
/// 42, so after a loss the MCIT is the tax due. Otherwise, and on every
/// return before 2020 (where the form computes it while MCIT applies,
/// maintainer decision (pre-2020 MCIT is 2% of gross)), it is locked with its
/// reason and a note, shows its value, and a typed amount is refused. The
/// lock follows the answers as they are typed (the fill's `relocks`).
#[test]
fn pr8_form_1702rt_item_42_follows_the_official_mcit_rule() {
    setup();
    let item_42 = rt("txtPg2Pt4I42MinimumCorporate");
    let def = kind_of("1702RT").unwrap().definition();
    assert!(
        def.fillable().any(|entry| entry.key == item_42),
        "item 42 is bound"
    );
    let opened = open("1702RT", 0);
    assert_eq!(opened["year"], json!(2026));
    let incorporated = typed(
        "1702RT",
        &opened["draft"],
        json!({ rt("txtPg1Pt1I10"): "06/30/2019" }),
    );
    // 2026, MCIT applies: open, item 39 being zero too.
    let [net, due, page_1] = [
        "txtPg2Pt4I39NetTaxable",
        "txtPg2Pt4I43TotalIncomeTax",
        "txtPg1Pt2I14IncomeTax",
    ]
    .map(rt);
    assert_eq!(amount(&incorporated["values"], &net), 0.0);
    assert_eq!(incorporated["relocks"][&item_42], Value::Null);
    assert_eq!(amount(&incorporated["values"], &item_42), 0.0, "shows 0");
    let zero = typed(
        "1702RT",
        &incorporated["draft"],
        json!({ &item_42: "50000" }),
    );
    assert_eq!(amount(&zero["values"], &due), 50_000.0);
    // A loss of 500,000 on a gross income of 1,000,000: the 2% typed is the
    // tax due, in item 43 and in Part II item 14, as on the official page.
    let deduction = [
        "rdoPg1Pt1I13ItemizedDeduction",
        "rdoPg1Pt1I13OptionalStandard",
    ]
    .map(rt);
    let names: Vec<&str> = deduction.iter().map(String::as_str).collect();
    let itemized = typed(
        "1702RT",
        &incorporated["draft"],
        pick(&names, &deduction[0]),
    );
    let loss = typed(
        "1702RT",
        &itemized["draft"],
        json!({
            rt("txtPg2Pt4I27Sales"): "1000000",
            rt("txtPg3Sc1I13Salaries"): "1500000",
        }),
    );
    assert_eq!(amount(&loss["values"], &net), -500_000.0);
    assert_eq!(loss["relocks"][&item_42], Value::Null);
    let owed = typed("1702RT", &loss["draft"], json!({ &item_42: "20000" }));
    for key in [&item_42, &due, &page_1] {
        assert_eq!(amount(&owed["values"], key), 20_000.0, "{key}");
    }
    save("1702RT", &owed["draft"]);
    let reopened = open("1702RT", 0);
    assert_eq!(reopened["locks"].get(&item_42), None);
    for key in [&item_42, &due, &page_1] {
        assert_eq!(amount(&reopened["values"], key), 20_000.0, "{key}");
    }
    // Item 39 above zero: the filer's entry; item 43 follows.
    let earning = typed(
        "1702RT",
        &incorporated["draft"],
        json!({ rt("txtPg2Pt4I27Sales"): "1000000" }),
    );
    assert!(amount(&earning["values"], &net) > 0.0);
    assert_eq!(earning["relocks"][&item_42], Value::Null);
    let mcit = typed("1702RT", &earning["draft"], json!({ &item_42: "500000" }));
    assert_eq!(mcit["draft"]["part_iv"]["item_42_mcit_due"], json!(500_000));
    assert_eq!(
        amount(&mcit["values"], &due),
        500_000.0,
        "item 43 is the larger of items 41 and 42"
    );
    // MCIT not applying yet (incorporated 2024): locked with why.
    let young = typed(
        "1702RT",
        &earning["draft"],
        json!({ rt("txtPg1Pt1I10"): "06/30/2024" }),
    );
    assert_eq!(
        young["relocks"][&item_42],
        rows_annual_corporate::RT_MCIT_REFUSAL
    );
    let refused = fill("1702RT", &young["draft"], json!({ &item_42: "50000" }));
    assert_eq!(
        refused["rejected"][&item_42],
        rows_annual_corporate::RT_MCIT_REFUSAL
    );

    // A 2019 return subject to MCIT (the profile's 2015 start, item 10):
    // locked with the 2% rule, whatever the net (maintainer decision (pre-2020
    // MCIT is 2% of gross): computed).
    let old = open_for(TIN, "1702RT", 2019, 0);
    assert_eq!(old["year"], json!(2019));
    assert_eq!(
        old["locks"][&item_42],
        rows_annual_corporate::RT_MCIT_BEFORE_2020
    );
    assert_eq!(
        old["lock_notes"][&item_42],
        rows_annual_corporate::RT_MCIT_BEFORE_2020_NOTE
    );
    // Not yet subject to MCIT (incorporated 2017): shut until MCIT applies,
    // as from 2020.
    let old_young = typed(
        "1702RT",
        &old["draft"],
        json!({ rt("txtPg1Pt1I10"): "06/30/2017" }),
    );
    assert_eq!(
        old_young["relocks"][&item_42],
        rows_annual_corporate::RT_MCIT_REFUSAL
    );
    let old_earning = typed(
        "1702RT",
        &old["draft"],
        json!({ rt("txtPg1Pt1I10"): "01/02/2010", rt("txtPg2Pt4I27Sales"): "1000000" }),
    );
    assert_eq!(
        old_earning["relocks"][&item_42],
        rows_annual_corporate::RT_MCIT_BEFORE_2020
    );
    assert_eq!(
        old_earning["relock_notes"][&item_42],
        rows_annual_corporate::RT_MCIT_BEFORE_2020_NOTE
    );
    let refused = fill(
        "1702RT",
        &old_earning["draft"],
        json!({ &item_42: "20000" }),
    );
    assert_eq!(
        refused["rejected"][&item_42],
        rows_annual_corporate::RT_MCIT_BEFORE_2020
    );
    // What a 2019 return files (maintainer decision (pre-2020 MCIT is 2% of
    // gross)): item 42 is 2% of item 33,
    // and item 43 the larger of items 41 and 42 (here item 41).
    let map = agent::field_map(kind_of("1702RT").unwrap(), &old_earning["draft"]).unwrap();
    let gross = agent::parse_amount(&map[&rt("txtPg2Pt4I33TotalGross")]).unwrap();
    assert_eq!(gross, 1_000_000.0);
    assert_eq!(agent::parse_amount(&map[&item_42]), Some(20_000.0));
    assert_eq!(
        map[&rt("txtPg2Pt4I43TotalIncomeTax")],
        map[&rt("txtPg2Pt4I41IncomeTaxDue")]
    );
}

/// PR 8 review M1: a 1702RT (Add more...) item whose table holds two or
/// more rows reads OTHERS and the subtotal (official_recompute,
/// saveModalTable): its boxes are then locked, say so, and refuse a write;
/// with one row or none they stay the filer's entries.
#[test]
fn pr8_form_1702rt_folded_items_are_locked_while_folded() {
    setup();
    let opened = open("1702RT", 0);
    let (description, amount_key) = (rt("txtPg3Sc1I17iC1"), rt("txtPg3Sc1I17iC2"));
    for key in [&description, &amount_key] {
        assert!(opened["locks"].get(key).is_none(), "{key} is open");
    }
    let one = typed(
        "1702RT",
        &opened["draft"],
        json!({ &description: "Training", &amount_key: "250" }),
    );
    assert_eq!(amount(&one["values"], &amount_key), 250.0);
    // Round 2: the fill says at once which locks changed (`relocks`).
    for key in [&description, &amount_key] {
        assert_eq!(one["relocks"][key], Value::Null, "{key} is open");
    }
    let folded = typed(
        "1702RT",
        &opened["draft"],
        json!({
            rt("txtPg3Sc1I17i.1C1"): "Training",
            rt("txtPg3Sc1I17i.1C2"): "100",
            rt("txtPg3Sc1I17i.2C1"): "Seminars",
            rt("txtPg3Sc1I17i.2C2"): "200",
        }),
    );
    assert_eq!(folded["values"][&description], "OTHERS");
    for key in [&description, &amount_key] {
        assert_eq!(
            folded["relocks"][key],
            rows_annual_corporate::RT_FOLDED_LOCK,
            "{key} shuts as the second row is added"
        );
        assert_eq!(folded["relock_notes"][key], NOTE_COMPUTED, "{key}");
    }
    let unfolded = typed(
        "1702RT",
        &folded["draft"],
        json!({ rt("txtPg3Sc1I17i.2C1"): "", rt("txtPg3Sc1I17i.2C2"): "0" }),
    );
    for key in [&description, &amount_key] {
        assert_eq!(unfolded["relocks"][key], Value::Null, "{key} opens again");
    }
    assert_eq!(amount(&folded["values"], &amount_key), 300.0);
    for key in [&description, &amount_key] {
        let refused = fill("1702RT", &folded["draft"], json!({ key: "5" }));
        assert_eq!(
            refused["rejected"][key],
            format!("`{key}` is {}", rows_annual_corporate::RT_FOLDED_LOCK)
        );
        assert_eq!(refused["draft"], folded["draft"], "{key}");
    }
    save("1702RT", &folded["draft"]);
    let reopened = open("1702RT", 0);
    for key in [&description, &amount_key] {
        assert_eq!(
            reopened["locks"][key],
            rows_annual_corporate::RT_FOLDED_LOCK,
            "{key}"
        );
    }
    // Schedule II item 4 folds its legal basis too.
    assert_eq!(
        reopened["locks"].get(rt("txtPg3Sc2I4C2")),
        None,
        "an unfolded table leaves its item open"
    );
}

/// PR 8 review L2: a 1702RT date takes a four-digit year only.
#[test]
fn pr8_form_1702rt_dates_need_a_four_digit_year() {
    setup();
    let opened = open("1702RT", 0);
    let key = rt("txtPg1Pt1I10");
    for text in ["03/15/24", "3/15/2024", "03-15-2024", "03/15/20241"] {
        let refused = fill("1702RT", &opened["draft"], json!({ &key: text }));
        assert_eq!(
            refused["rejected"][&key],
            rows_annual_corporate::RT_DATE_REFUSAL,
            "{text}"
        );
        assert_eq!(refused["draft"], opened["draft"], "{text}");
    }
}

/// PR 8 review L3: Number of Attachments shows empty only while a draft
/// holds the new draft's default (`000`, `00`); a typed 0 shows as typed.
#[test]
fn pr8_a_typed_zero_attachment_count_shows() {
    setup();
    for (code, key) in [
        ("1702RT", "frm1702RT:txtPg1Pt2PagesFilled"),
        ("1702MX", "frm1702MX:txtPg1P2I23NumOfAttachments"),
    ] {
        let opened = open(code, 0);
        assert_eq!(opened["values"][key], "", "{code}: the default shows empty");
        let zero = typed(code, &opened["draft"], json!({ key: "0" }));
        assert_eq!(zero["draft"]["number_of_attachments"], "0", "{code}");
        assert_eq!(zero["values"][key], "0", "{code}: a typed 0 shows");
    }
    // Round 2: 1702EX keeps the count as a number (form_1702ex.rs
    // `number_of_attachments: u8`, new drafts 0, filed as "00"): an untyped
    // draft shows empty, a typed count shows; a typed 0 is the default.
    let key = "frm1702EX:txtPg1P2I23NumOfAttachments";
    let opened = open("1702EX", 0);
    assert_eq!(opened["draft"]["number_of_attachments"], json!(0));
    assert_eq!(
        agent::field_map(kind_of("1702EX").unwrap(), &opened["draft"]).unwrap()[key],
        "00",
        "the untyped draft still files the official zeros"
    );
    assert_eq!(opened["values"][key], "", "1702EX: the default shows empty");
    let two = typed("1702EX", &opened["draft"], json!({ key: "2" }));
    assert_eq!(two["values"][key], "02", "1702EX: a typed count shows");
}

/// Maintainer decision D6 (2026-10-18; replaces review item L6's note): a
/// message naming another item number than the printed sheet gives the
/// thing it names reads the printed number. The checks are unchanged.
/// Oracle: the frozen sheets' item numbers, as the page draws them.
#[test]
fn pr8_messages_name_the_printed_item_numbers() {
    setup();
    // 1707A validation.0: the year ended is printed item 2.
    let opened = open("1707A", 0);
    for stem in ["txtI1YearEndMonth", "txtI1YearEndDay", "txtI1YearEndYear"] {
        assert_eq!(placed("1707A", &a(stem)).no, "2", "{stem}");
    }
    assert_eq!(placed("1707A", &a("txtI3Sheets")).no, "4");
    assert_eq!(placed("1707A", &a("txtI16BTotalTaxPaid")).no, "18B");
    let future = fill(
        "1707A",
        &opened["draft"],
        json!({ a("txtI1YearEndMonth"): "12", a("txtI1YearEndDay"): "31", a("txtI1YearEndYear"): "2099" }),
    );
    let found = messages(&validate("1707A", &future["draft"]));
    assert!(
        found
            .iter()
            .any(|m| m == "Year Ended should not be a future date on Item 2."),
        "{found:?}"
    );
    assert!(!found.iter().any(|m| m.contains("on Item 1")), "{found:?}");
    let mut draft = opened["draft"].clone();
    draft["number_of_attached_sheets"] = json!(100);
    let found = messages(&validate("1707A", &draft));
    assert!(
        found
            .iter()
            .any(|m| m == "Item 4 holds at most two digits."),
        "{found:?}"
    );
    // Item 18B's message: the page's own validate clears the amount on an
    // original return first, so the rewording is checked on the message.
    let mut errors = vec![(
        "tax_paid_previous".to_string(),
        "Item 16B applies only to an amended return.".to_string(),
    )];
    rows_annual_corporate::printed_item_numbers(kind_of("1707A").unwrap(), &mut errors);
    assert_eq!(errors[0].1, "Item 18B applies only to an amended return.");

    // 1702RT: Part III's payment rows are items 23 to 26 - and none of them
    // is fillable: the official markup disables every payment input
    // (BIR-Form1702RTv2018C.hta lines 1027-1073, issue #851), so the official
    // null-description validations can never fire and the port does not run
    // them. The printed item numbers are still named on the sheet.
    let rt_open = open("1702RT", 0);
    for (stem, item) in [
        ("txtPg1Pt3I23DebitMemoC4Amount", "23"),
        ("txtPg1Pt3I24CheckC4Amount", "24"),
        ("txtPg1Pt3I25TaxDebitC4Amount", "25"),
    ] {
        assert_eq!(placed("1702RT", &rt(stem)).no, item, "{stem}");
    }
    let paid = fill(
        "1702RT",
        &rt_open["draft"],
        json!({rt("txtPg1Pt3I23DebitMemoC4Amount"): "100"}),
    );
    assert_ne!(
        paid["rejected"],
        json!({}),
        "a disabled payment box must refuse input"
    );
    let found = messages(&validate("1702RT", &paid["draft"]));
    for item in ["23", "24", "25"] {
        let message = format!("Please provide data on Page 1 Part III Item {item}.");
        assert!(
            !found.contains(&message),
            "{message} must not fire: {found:?}"
        );
    }
    // Schedule I's sixth OTHERS row is 17h; the date of incorporation is
    // item 10.
    let mut draft = rt_open["draft"].clone();
    draft["deduction_method"] = json!("Itemized");
    draft["schedule_1"]["other"][4] = json!({"description": "", "amount": 500});
    draft["incorporation_date"] = json!({"year": 2024, "month": 1, "day": 2});
    draft["schedule_4"]["rows"][0]["year"] = json!("2023");
    let found = messages(&validate("1702RT", &draft));
    assert!(
        found.contains(&"Please provide data on Page 3 Schedule 1 Item 17h.".to_string()),
        "{found:?}"
    );
    assert_eq!(placed("1702RT", &rt("txtPg1Pt1I10")).no, "10");
    // (Recompute clears Schedule IV whenever the year could precede the
    // incorporation, so the rewording is checked on the message.)
    let mut errors = vec![(
        "schedule_4.rows[0].year".to_string(),
        "Year incurred cannot be lower than Year of Incorporation [2024] (Page 1 Item 8)."
            .to_string(),
    )];
    rows_annual_corporate::printed_item_numbers(kind_of("1702RT").unwrap(), &mut errors);
    assert_eq!(
        errors[0].1,
        "Year incurred cannot be lower than Year of Incorporation [2024] (Page 1 Item 10)."
    );

    // 1702MX: the registered name is item 8 and the address item 9.
    assert_eq!(placed("1702MX", &mx("txtPg1Pt1I9RegisteredName")).no, "8");
    assert_eq!(
        placed("1702MX", &mx("txtPg1Pt1I10RegisteredAddress")).no,
        "9"
    );
    let mut draft = open("1702MX", 0)["draft"].clone();
    draft["taxpayer_name"] = json!("");
    draft["registered_address"] = json!("");
    let found = messages(&validate("1702MX", &draft));
    for message in [
        "Please provide a Registered Name (Part I Item 8).",
        "Please provide a Registered Address (Part I Item 9).",
    ] {
        assert!(found.iter().any(|m| m == message), "{message}: {found:?}");
    }
}

/// PR 8 review L8: a stored draft of each form opens and saves back with
/// identical JSON (PR 0c's profile_baseline excepted where present), and
/// its field map is unchanged; a rate stored with the older lexeme
/// (PercentInput::from_hundredths: "5.0") keeps it.
#[test]
fn pr8_stored_drafts_open_and_save_unchanged() {
    setup();
    let strip = |mut stored: Value| {
        if let Some(object) = stored.as_object_mut() {
            object.remove("profile_baseline");
        }
        stored
    };
    for (code, edits) in [
        ("1702RT", json!({ rt("txtPg2Pt4I27Sales"): "1000000" })),
        ("1702MX", json!({ mx("txtPg2Sc2Itm1C"): "1000000" })),
        (
            "1702EX",
            json!({ ex("txtPg2Pt4I28SalesReceiptsRevFees"): "1000000" }),
        ),
        ("1707A", json!({ a("txtI3Sheets"): "2" })),
    ] {
        let opened = open(code, 0);
        let mut draft = fill(code, &opened["draft"], edits)["draft"].clone();
        if code == "1702MX" {
            draft["schedule_2"]["item_14_special_rate"] = json!({"hundredths": 500, "raw": "5.0"});
        }
        save(code, &draft);
        let year = opened["year"].as_i64().unwrap();
        let period = opened["period"].as_i64().unwrap();
        let read = || {
            call(
                "get_form_draft",
                vec![TIN.into(), code.into(), year.into(), period.into()],
            )
            .expect("get_form_draft")
        };
        let stored = read();
        let reopened = open(code, 0);
        save(code, &reopened["draft"]);
        let again = read();
        assert_eq!(strip(again.clone()), strip(stored.clone()), "{code}");
        let kind = kind_of(code).unwrap();
        assert_eq!(
            agent::field_map(kind, &again).unwrap(),
            agent::field_map(kind, &stored).unwrap(),
            "{code}"
        );
        if code == "1702MX" {
            assert_eq!(
                again["schedule_2"]["item_14_special_rate"],
                json!({"hundredths": 500, "raw": "5.0"})
            );
        }
    }
}

/// 1702MX's boxes that BIR's page opens while the return is filled in, which
/// the corpus, reading the page as it loads, called computed (probe.rs
/// MX_OPENED): Schedule 3 items 30 and 31, Schedule 5 items 17d to 17i,
/// Schedule 6 rows 2 to 4, Schedule 10 items 2, 3 and 5 to 8, and Schedule 2
/// items 15B and 18C. Each takes what the filer or the assistant types, and
/// the return is saved, opened, printed and filed with it.
#[test]
fn form_1702mx_rows_and_taxes_the_page_opens_are_the_filers() {
    setup();
    let boxes = |stem: &str| ["A", "B", "C"].map(|column| mx(&format!("{stem}{column}")));
    let mut rows: Vec<(Vec<String>, [String; 3])> = Vec::new();
    for item in ["30", "31"] {
        let stem = format!("txtPg2Sc3It{item}");
        rows.push((vec![mx(&stem)], boxes(&stem)));
    }
    for letter in ["d", "e", "f", "g", "h", "i"] {
        rows.push((
            vec![mx(&format!("txtPg3Sc5It17{letter}"))],
            boxes(&format!("txtPg3Sc5Itm17{letter}")),
        ));
    }
    for (row, page, amounts) in [
        (2, 6, ["txtPg6Sc6I2CA", "txtPg3Sc6I2CB", "txtPg6Sc6I2CC"]),
        (3, 6, ["txtPg6Sc6I3CA", "txtPg4Sc6I3CB", "txtPg6Sc6I3CC"]),
        (4, 3, ["txtPg3Sc6I4CA", "txtPg3Sc6I4CB", "txtPg3Sc6I4CC"]),
    ] {
        rows.push((
            ["description", "legal"]
                .map(|text| mx(&format!("txtPg{page}Sc6I{row}{text}")))
                .to_vec(),
            amounts.map(mx),
        ));
    }
    for item in [2, 3, 5, 6, 7, 8] {
        let stem = format!("txtPg4Sc10Itm{item}");
        rows.push((vec![mx(&stem)], boxes(&stem)));
    }
    let [special_tax, minimum_tax] = [mx("txtPg2Sc2It15B"), mx("txtPg2Sc2It18C")];

    // The whole return in one fill, the taxes before what they depend on.
    let mut edits = Map::new();
    let mut shown: Vec<(String, String)> = Vec::new();
    for (n, (texts, amounts)) in (1..).zip(&rows) {
        for text in texts {
            shown.push((text.clone(), format!("Row {n}")));
        }
        for (key, unit) in amounts.iter().zip([1, 10, 100]) {
            shown.push((key.clone(), (unit * n).to_string()));
        }
    }
    shown.push((special_tax.clone(), "75000".into()));
    shown.push((minimum_tax.clone(), "600000".into()));
    edits.extend(shown.iter().map(|(key, value)| (key.clone(), json!(value))));
    for (stem, value) in [
        ("txtPg1Pt1I8", "01/02/2015"),
        ("rdoPg1Pt1I13MethodOfDeduc", "Itemized"),
        ("txtPg2Sc2Itm1B", "2000000"),
        ("txtPg2Sc2Itm2B", "500000"),
        ("txtPg2Sc2Itm1C", "5000000"),
        ("txtPg2Sc2It14B", "5"),
        ("txtPg2Sc2It14C", "25"),
        ("txtPg2Pt4I34SpecialTaxRate", "5"),
        ("txtPg3Sc4Itm1B", "30000"),
        ("txtPg2Sc4Itm2A", "1000"),
        ("txtPg2Sc4Itm2B", "1000"),
        ("txtPg2Sc4Itm2C", "1000"),
    ] {
        edits.insert(mx(stem), json!(value));
    }
    for (item, value) in [
        (31, "Peza"),
        (32, "Ra 7916"),
        (33, "Export"),
        (35, "01/01/2020"),
        (36, "12/31/2026"),
    ] {
        for column in ["A", "B"] {
            edits.insert(mx(&format!("txtPg2Pt4I{item}C{column}")), json!(value));
        }
    }
    let opened = open_for(TIN, "1702MX", 2024, 0);
    let all = typed("1702MX", &opened["draft"], Value::Object(edits.clone()));
    let value = |of: &Value, stem: &str| amount(&of["values"], &mx(stem));
    // Schedule 10 Item 1 is what makes its Item 10 Schedule 2 Item 13.
    let all = typed(
        "1702MX",
        &all["draft"],
        ["A", "B", "C"]
            .into_iter()
            .map(|column| {
                let at = |stem: &str| value(&all, &format!("{stem}{column}"));
                let first = at("txtPg2Sc2It13") - at("txtPg2Sc2Itm10");
                (
                    mx(&format!("txtPg4Sc10Itm1{column}")),
                    json!(first.to_string()),
                )
            })
            .collect(),
    );
    for (key, typed) in &shown {
        let holds = all["values"][key].as_str().unwrap().replace(',', "");
        assert_eq!(holds.to_uppercase(), typed.to_uppercase(), "{key}");
    }
    // Items 30 and 31, rows 3 to 8, rows 9 to 11 and rows 12 to 17.
    for (stem, sum) in [
        ("txtPg2Sc3It32", 1 + 2),
        ("txtPg3Sc5Itm18", 3 + 4 + 5 + 6 + 7 + 8),
        ("txtPg2Sc2Itm9", 9 + 10 + 11),
        ("txtPg4Sc10Itm9", 14 + 15 + 16 + 17),
    ] {
        for (column, unit) in [("A", 1), ("B", 10), ("C", 100)] {
            let key = format!("{stem}{column}");
            assert_eq!(value(&all, &key), f64::from(unit * sum), "{key}");
        }
    }
    assert_eq!(
        value(&all, "txtPg2Sc2It15D"),
        75_000.0 + value(&all, "txtPg2Sc2It15C")
    );
    let [regular, due] = ["txtPg2Sc2It15C", "txtPg2Sc2It19C"].map(|stem| value(&all, stem));
    assert_eq!(due, regular.max(600_000.0));
    let asked = validate("1702MX", &all["draft"]);
    assert_eq!(asked["errors"], json!([]));

    let saved = save("1702MX", &all["draft"]);
    let reopened = open_for(TIN, "1702MX", 2024, 0);
    assert_eq!(reopened["draft"], saved["draft"], "reopens as stored");
    let html = app_print_document("1702MX", &reopened["draft"]);
    let stored: bir_core::forms::form_1702mx::Form1702MXDraft =
        serde_json::from_value(reopened["draft"].clone()).unwrap();
    let payload = bir_core::official_xml::write(
        bir_core::official_xml::layout(
            bir_core::forms::form_1702mx_official::FORM_1702MX_LAYOUT_ID,
        )
        .unwrap(),
        &stored.to_official_field_map(),
    )
    .unwrap();
    for (key, typed) in &shown {
        assert!(reopened["locks"].get(key).is_none(), "{key} is open");
        assert!(!schema_computed("1702MX", key), "{key} is typed");
        let holds = reopened["values"][key].as_str().unwrap();
        let cell = html_cell(slug_of("1702MX"), key);
        let paper = crate::static_html::cell_text(&html, &cell);
        assert_eq!(
            paper.replace([',', ' '], "").to_uppercase(),
            typed.replace(' ', "").to_uppercase(),
            "{key} on paper"
        );
        assert!(
            payload
                .to_uppercase()
                .contains(&format!("{key}={holds}{key}=").to_uppercase()),
            "{key} in BIR's file"
        );
    }

    // The assistant writes each of them too.
    let kind = AgentFormKind::from_code("1702MX").unwrap();
    let mut by_assistant = reopened["draft"].clone();
    for (key, _) in &shown {
        let digits = all["values"][key].as_str().unwrap().replace(',', "");
        let next = if digits.parse::<i64>().is_ok() {
            "7"
        } else {
            "Another"
        };
        agent::fill(kind, &mut by_assistant, key, &json!(next), None)
            .unwrap_or_else(|refused| panic!("{key}: {refused}"));
        let now = values_json(kind, &by_assistant).unwrap();
        let now = now[key].as_str().unwrap();
        assert_eq!(now.to_uppercase(), next.to_uppercase(), "{key}");
    }

    // A row without its text or its amounts, and the minimum tax left blank,
    // are asked for at their own box.
    let keys_of = |edits: Value, says: &str| -> Vec<String> {
        let changed = typed("1702MX", &reopened["draft"], edits);
        let asked = validate("1702MX", &changed["draft"]);
        let errors = asked["errors"].as_array().unwrap();
        let error = errors
            .iter()
            .find(|error| error["message"].as_str().unwrap().contains(says))
            .unwrap_or_else(|| panic!("{says}: {errors:?}"));
        serde_json::from_value(error["keys"].clone()).unwrap()
    };
    let e = &rows[3];
    assert_eq!(
        keys_of(json!({ &e.0[0]: "" }), "Page 3 Schedule 5 Item 17e."),
        e.0
    );
    assert_eq!(
        keys_of(
            json!({ &e.1[0]: "0", &e.1[1]: "0", &e.1[2]: "0" }),
            "Page 3 Schedule 5 Item 17e."
        ),
        e.1
    );
    assert_eq!(
        keys_of(json!({ &minimum_tax: "" }), "Schedule 2 Item 18C"),
        [minimum_tax.clone()]
    );

    // Before the fourth year there is no minimum tax: the date asks before it
    // clears one, and the box is shut, says why, and refuses an amount.
    let young = fill(
        "1702MX",
        &reopened["draft"],
        json!({ mx("txtPg1Pt1I8"): "01/02/2023" }),
    );
    assert!(young["removes"].to_string().contains("18"), "{young}");
    let why = "Schedule 2 item 18 applies once MCIT does: from the fourth taxable year after the year of incorporation (item 10).";
    assert_eq!(young["relocks"][&minimum_tax], why);
    assert_eq!(value(&young, "txtPg2Sc2It18C"), 0.0);
    let refused = fill("1702MX", &young["draft"], json!({ &minimum_tax: "5" }));
    assert_eq!(refused["rejected"][&minimum_tax], why);
}

/// Stored drafts as the save path serialized them before PR 8 (pr0b-push
/// and 84299e34 share this one: form_1702rt*.rs, form_1702mx*.rs,
/// form_1702ex.rs, form_1707a.rs and db/ are unchanged since pr0b-push).
/// The 1702RT draft holds an MCIT in Schedule IV row 2 and the 1702MX draft
/// a rate with the older lexeme ("5.0").
const STORED_DRAFTS: [(&str, &str); 4] = [
    ("1702RT", include_str!("fixtures/pr8_stored_1702rt.json")),
    ("1702MX", include_str!("fixtures/pr8_stored_1702mx.json")),
    ("1702EX", include_str!("fixtures/pr8_stored_1702ex.json")),
    ("1707A", include_str!("fixtures/pr8_stored_1707a.json")),
];

/// Put `fixture` into the database as this TIN's stored draft of `code`
/// for 2026 (row 1 of a fresh database), byte for byte; its row id.
fn store_fixture(code: &str, fixture: &str) -> i64 {
    setup();
    let opened = open(code, 0);
    let id = save(code, &opened["draft"])["id"].as_i64().unwrap();
    assert_eq!(id, 1, "{code}: a fresh database's first row");
    raw_exec(
        "UPDATE form_drafts SET data_json = ?1 WHERE id = ?2",
        &[fixture, &id.to_string()],
    );
    assert_eq!(raw_row(id).1, fixture, "{code}: stored as given");
    id
}

/// Round 2 item 9: each stored draft opens and saves back byte for byte
/// (PR 0c's profile_baseline set aside where present), and its field map
/// is the one the stored bytes give.
#[test]
fn pr8_stored_drafts_save_back_byte_for_byte() {
    // The fixtures were stored on 2026-10-18, and a Draft refreshes its
    // computed penalties (their filing and payment dates) on every open:
    // the round trip runs on that day's clock.
    let stored_on = chrono::NaiveDate::from_ymd_opt(2026, 10, 18).unwrap();
    bir_core::forms::penalty_items::with_clock(stored_on, stored_drafts_round_trip);
}

fn stored_drafts_round_trip() {
    for (code, fixture) in STORED_DRAFTS {
        let id = store_fixture(code, fixture);
        let opened = open(code, 0);
        assert_eq!(opened["draft"]["id"], json!(id), "{code}");
        save(code, &opened["draft"]);
        let again = raw_row(id).1;
        if fixture.contains("\"profile_baseline\"") || again.contains("\"profile_baseline\"") {
            let strip = |text: &str| {
                let mut value: Value = serde_json::from_str(text).unwrap();
                value.as_object_mut().unwrap().remove("profile_baseline");
                value
            };
            assert_eq!(strip(&again), strip(fixture), "{code}");
        } else {
            assert_eq!(again, fixture, "{code}: byte for byte");
        }
        let kind = kind_of(code).unwrap();
        let stored: Value = serde_json::from_str(fixture).unwrap();
        assert_eq!(
            agent::field_map(kind, &opened["draft"]).unwrap(),
            agent::field_map(kind, &stored).unwrap(),
            "{code}: the field map is the stored draft's"
        );
    }
}

/// Round 2 item 5: before the review, 1702RT Schedule IV column C (rows 2
/// and 3) was bound to the row's MCIT, so a stored draft may hold there an
/// amount typed in column C, which files as MCIT. Each such row says so
/// beside its MCIT box; nothing is changed and the stored bytes stay.
#[test]
fn pr8_form_1702rt_column_c_mcit_rows_are_flagged() {
    let fixture = STORED_DRAFTS[0].1;
    let stored: Value = serde_json::from_str(fixture).unwrap();
    assert_eq!(stored["schedule_4"]["rows"][1]["mcit"], json!(4000));
    let id = store_fixture("1702RT", fixture);
    let opened = open("1702RT", 0);
    let row_2 = rt("txtPg4Sc4I2C3");
    let notice = rows_annual_corporate::rt_column_c_notice(2);
    assert_eq!(
        notice,
        "Row 2 holds an MCIT amount that may have been typed in column C; check it before you file."
    );
    let flagged: Vec<&Value> = opened["errors"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|e| e["message"] == notice.as_str())
        .collect();
    assert_eq!(flagged.len(), 1, "{}", opened["errors"]);
    assert_eq!(flagged[0]["keys"], json!([row_2]));
    assert!(
        !opened["errors"]
            .as_array()
            .unwrap()
            .iter()
            .any(|e| e["message"] == rows_annual_corporate::rt_column_c_notice(3).as_str()),
        "row 3 holds no MCIT"
    );
    assert_eq!(amount(&opened["values"], &row_2), 4000.0, "nothing changes");
    assert_eq!(raw_row(id).1, fixture, "the stored bytes stay");
    let validated = validate("1702RT", &opened["draft"]);
    assert!(messages(&validated).contains(&notice));
    // Checked and cleared by the filer: the notice goes.
    let cleared = typed("1702RT", &opened["draft"], json!({ &row_2: "0" }));
    assert!(!messages(&validate("1702RT", &cleared["draft"])).contains(&notice));
}

/// PR 12b review: the column C notice shows only on a Draft. A filed
/// return could never clear it ("check it before you file"), and Check
/// would count it.
#[test]
fn pr8_form_1702rt_column_c_notice_is_not_on_a_filed_return() {
    let fixture = STORED_DRAFTS[0].1;
    assert_eq!(fixture.matches("\"status\":\"Draft\"").count(), 1);
    let notice = rows_annual_corporate::rt_column_c_notice(2);
    for status in ["Queued", "Submitted", "Confirmed"] {
        let filed = fixture.replace("\"status\":\"Draft\"", &format!("\"status\":\"{status}\""));
        let id = store_fixture("1702RT", &filed);
        raw_exec(
            "UPDATE form_drafts SET status = ?1 WHERE id = ?2",
            &[status, &id.to_string()],
        );
        let opened = open("1702RT", 0);
        assert!(!messages(&opened).contains(&notice), "{status}");
        assert!(
            !messages(&validate("1702RT", &opened["draft"])).contains(&notice),
            "{status}"
        );
        assert_eq!(raw_row(id).1, filed, "{status}");
    }
}

/// 1702EX's "(more...)" alerts number pop-up rows "17.2", "4.2", as the
/// paper and the pop-up's own table do.
#[test]
fn pr8_form_1702ex_popup_alerts_name_the_printed_row() {
    setup();
    let kind = kind_of("1702EX").unwrap();
    let mut errors = vec![
        (
            "other_deductions[6]".to_string(),
            "Cannot save. You have an empty description on item 17.2".to_string(),
        ),
        (
            "other_deductions[6]".to_string(),
            "Cannot save.  Amount should not be zero on item 17.2".to_string(),
        ),
        (
            "special_rows[4]".to_string(),
            "Cannot save. Your legal basis is empty on item 4.2".to_string(),
        ),
        (
            "non_taxable_income[5]".to_string(),
            "Cannot save. You have an empty description on item 6.3".to_string(),
        ),
    ];
    rows_annual_corporate::printed_item_numbers(kind, &mut errors);
    let reworded: Vec<&str> = errors.iter().map(|(_, m)| m.as_str()).collect();
    assert_eq!(
        reworded,
        [
            "Cannot save. You have an empty description on item 17.2",
            "Cannot save.  Amount should not be zero on item 17.2",
            "Cannot save. Your legal basis is empty on item 4.2",
            "Cannot save. You have an empty description on item 6.3",
        ]
    );
    // Through the page's validation.
    let mut draft = open("1702EX", 0)["draft"].clone();
    draft["deduction"] = json!("itemized");
    let mut rows: Vec<Value> = (0..6)
        .map(|n| json!({"description": format!("Item {n}"), "amount": 100.0}))
        .collect();
    rows.push(json!({"description": "", "amount": 100.0}));
    draft["other_deductions"] = Value::Array(rows);
    let found = messages(&validate("1702EX", &draft));
    assert!(
        found
            .iter()
            .any(|m| m == "Cannot save. You have an empty description on item 17.2"),
        "{found:?}"
    );
}

/// 1702RT's (Add more...) alerts number a table's rows from its item ("Page
/// 2 Item 54.2", Schedule I's from its letter: "Page 3 Item i.2"), as the
/// paper and the table on the page do.
#[test]
fn pr8_form_1702rt_popup_alerts_name_the_printed_row() {
    setup();
    for (stem, item) in [
        ("txtPg2Pt4I54C1", "54"),
        ("txtPg3Sc1I17iC1", "17"),
        ("txtPg3Sc2I4C1", "4"),
        ("txtPg4Sc5I3C1", "3"),
        ("txtPg4Sc5I6C1", "6"),
        ("txtPg4Sc5I8C1", "8"),
    ] {
        assert_eq!(placed("1702RT", &rt(stem)).no, item, "{stem}");
    }
    let kind = kind_of("1702RT").unwrap();
    let mut errors: Vec<(String, String)> = [
        (
            "txtPg2Pt4I54",
            "Page 2 Item 54.2 Description should not be blank.",
        ),
        (
            "txtPg3Sc1I17i",
            "Page 3 Item i.2 Amount should not be zero.",
        ),
        (
            "txtPg3Sc2I4",
            "Page 3 Item 4.2 Legal Basis should not be blank.",
        ),
        (
            "txtPg4Sc5I3",
            "Page 4 Item 3.3 Description should not be blank.",
        ),
        ("txtPg4Sc5I6", "Page 4 Item 6.2 Amount should not be zero."),
        (
            "txtPg4Sc5I8",
            "Page 4 Item 8.12 Description should not be blank.",
        ),
    ]
    .iter()
    .map(|(row, message)| (format!("more_rows.{row}"), message.to_string()))
    .collect();
    rows_annual_corporate::printed_item_numbers(kind, &mut errors);
    let reworded: Vec<&str> = errors.iter().map(|(_, m)| m.as_str()).collect();
    assert_eq!(
        reworded,
        [
            "Page 2 Item 54.2 Description should not be blank.",
            "Page 3 Item i.2 Amount should not be zero.",
            "Page 3 Item 4.2 Legal Basis should not be blank.",
            "Page 4 Item 3.3 Description should not be blank.",
            "Page 4 Item 6.2 Amount should not be zero.",
            "Page 4 Item 8.12 Description should not be blank.",
        ]
    );
    // Through the page's validation.
    let row = |description: &str, amount: i64| json!({"description": description, "legal_basis": "", "amount": amount});
    let mut draft = open("1702RT", 0)["draft"].clone();
    draft["deduction_method"] = json!("Itemized");
    draft["more_rows"]["item_54"] = json!([row("Credit", 100), row("", 50)]);
    draft["more_rows"]["schedule_1_item_17i"] = json!([row("Expense", 100), row("Other", 0)]);
    let found = messages(&validate("1702RT", &draft));
    for message in [
        "Page 2 Item 54.2 Description should not be blank.",
        "Page 3 Item i.2 Amount should not be zero.",
    ] {
        assert!(found.iter().any(|m| m == message), "{message}: {found:?}");
    }
}

/// Maintainer decision (pre-2020 MCIT is 2% of gross): a 2019 return subject to
/// MCIT computes item 42 as 2% of
/// item 33 (calculations.json 1702rt-item42-mcit), keeps it locked with its
/// reason, and says why under it whatever it shows (`notes_always`); item 43
/// takes it as the larger of items 41 and 42, and items 56, 14, 16 and 21
/// follow. The same return for 2020 keeps item 42 as the filer types it.
#[test]
fn p4_17_a_2019_return_computes_mcit_from_gross_income() {
    setup();
    let item_42 = rt("txtPg2Pt4I42MinimumCorporate");
    let old = open_for(TIN, "1702RT", 2019, 0);
    assert_eq!(
        strings(&old["notes_always"]),
        BTreeSet::from([
            item_42.clone(),
            rt("Pg2Pt4I40IncomeTaxRate"),
            rt("txtPg2Pt5I57SpecialAllowable")
        ]),
        "a 0 item 42 says why too, as items 40 and 57 do (P5-2)"
    );
    // Gross income 2,950,026 (item 33); itemized deductions above it, so
    // item 41 is 0 and MCIT is the tax due.
    let mut draft = old["draft"].clone();
    draft["deduction_method"] = json!("Itemized");
    draft["schedule_1"]["salaries_wages_allowances"] = json!(3_000_000);
    let filled = typed(
        "1702RT",
        &draft,
        json!({
            rt("txtPg2Pt4I27Sales"): "5000000",
            rt("txtPg2Pt4I28LessSales"): "100000",
            rt("txtPg2Pt4I30LessCost"): "2000000",
            rt("txtPg2Pt4I32AddOtherTaxable"): "50026",
        }),
    );
    let values = &filled["values"];
    assert_eq!(amount(values, &rt("txtPg2Pt4I33TotalGross")), 2_950_026.0);
    // 59,000.52 rounds to 59,001.
    assert_eq!(amount(values, &item_42), 59_001.0);
    // Item 39 is 2,950,026 - 3,000,000 = -49,974; the pre-2020 floor
    // (maintainer decision (pre-2020 1702RT items 41 and 42 floored at
    // zero)) keeps item 41 at zero rather than -14,992.
    assert_eq!(amount(values, &rt("txtPg2Pt4I39NetTaxable")), -49_974.0);
    assert_eq!(amount(values, &rt("txtPg2Pt4I41IncomeTaxDue")), 0.0);
    assert_eq!(amount(values, &rt("txtPg2Pt4I43TotalIncomeTax")), 59_001.0);
    assert_eq!(amount(values, &rt("txtPg1Pt2I14IncomeTax")), 59_001.0);
    let net = amount(values, &rt("txtPg2Pt4I56NetTax"));
    assert_eq!(amount(values, &rt("txtPg1Pt2I16NetTax")), net);
    assert_eq!(
        filled["relocks"][&item_42],
        rows_annual_corporate::RT_MCIT_BEFORE_2020
    );
    assert_eq!(
        filled["relock_notes"][&item_42],
        rows_annual_corporate::RT_MCIT_BEFORE_2020_NOTE
    );
    assert_eq!(
        strings(&filled["notes_always"]),
        BTreeSet::from([
            item_42.clone(),
            rt("Pg2Pt4I40IncomeTaxRate"),
            rt("txtPg2Pt5I57SpecialAllowable")
        ])
    );
    // 2020, with a net taxable income: the same return's item 42 is the
    // filer's entry, as before.
    let mut later = filled["draft"].clone();
    later["taxable_year"] = json!(2020);
    later["schedule_1"]["salaries_wages_allowances"] = json!(0);
    let earning = typed(
        "1702RT",
        &later,
        json!({ rt("txtPg2Pt4I27Sales"): "5000000" }),
    );
    assert!(amount(&earning["values"], &rt("txtPg2Pt4I39NetTaxable")) > 0.0);
    let open_2020 = typed("1702RT", &earning["draft"], json!({ &item_42: "70000" }));
    assert_eq!(open_2020["rejected"], json!({}));
    assert_eq!(amount(&open_2020["values"], &item_42), 70_000.0);
    assert_eq!(open_2020["relocks"][&item_42], Value::Null);
    assert_eq!(open_2020["notes_always"], json!([]));
}

/// Maintainer decision (pre-2020 MCIT is 2% of gross) on a draft stored before
/// it: a 2019 return holding
/// another item 42 than the 2% the form now computes is never changed
/// silently; opening it says what item 42 is now and what it held, and once
/// saved (holding the computed amount) it opens without the notice.
#[test]
fn p4_17_a_stored_2019_return_says_item_42_changed() {
    setup();
    let item_42 = rt("txtPg2Pt4I42MinimumCorporate");
    let old = open_for(TIN, "1702RT", 2019, 0);
    let filled = typed(
        "1702RT",
        &old["draft"],
        json!({ rt("txtPg2Pt4I27Sales"): "1000000" }),
    );
    let id = save("1702RT", &filled["draft"])["id"].as_i64().unwrap();
    let mut stored: Value = serde_json::from_str(&raw_row(id).1).unwrap();
    assert_eq!(stored["part_iv"]["item_42_mcit_due"], json!(20_000));
    // As a draft saved before maintainer decision (pre-2020 MCIT is 2% of
    // gross) would hold it: the item 42 it was given.
    stored["part_iv"]["item_42_mcit_due"] = json!(0);
    raw_exec(
        "UPDATE form_drafts SET data_json = ?1 WHERE id = ?2",
        &[&stored.to_string(), &id.to_string()],
    );
    let notice = rows_annual_corporate::rt_item_42_notice_text(20_000, 0);
    assert_eq!(
        notice,
        "Item 42 is now computed for years before 2020: 2% of gross income (item 33) is 20,000; this return held 0. Check the tax due before you file."
    );
    let reopened = open_for(TIN, "1702RT", 2019, 0);
    assert_eq!(amount(&reopened["values"], &item_42), 20_000.0);
    let said: Vec<&Value> = reopened["errors"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|error| error["message"] == notice.as_str())
        .collect();
    assert_eq!(said.len(), 1, "{}", reopened["errors"]);
    assert_eq!(said[0]["keys"], json!([&item_42]));
    save("1702RT", &reopened["draft"]);
    let again = open_for(TIN, "1702RT", 2019, 0);
    assert!(
        again["errors"]
            .as_array()
            .unwrap()
            .iter()
            .all(|error| error["field"] != "part_iv.item_42_mcit_due"),
        "{}",
        again["errors"]
    );
}

/// The messages of `opened`'s errors.
fn messages_of(opened: &Value) -> Vec<String> {
    opened["errors"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|error| error["message"].as_str().map(str::to_string))
        .collect()
}

/// Maintainer decision (pre-2020 1702RT computed like BIR): a 2019 return
/// computes at 30%: item 40 is locked at 30
/// with its reason and says so whatever it shows, a typed rate is refused,
/// item 41 is 30% of item 39, and item 57 (item 35 times 30%) is locked
/// and computed the same way. A 2020 return keeps both the filer's.
#[test]
fn p5_2_a_2019_return_computes_at_30_percent() {
    setup();
    let rate = rt("Pg2Pt4I40IncomeTaxRate");
    let item_57 = rt("txtPg2Pt5I57SpecialAllowable");
    let old = open_for(TIN, "1702RT", 2019, 0);
    for (key, reason, note) in [
        (
            &rate,
            rows_annual_corporate::RT_RATE_BEFORE_2020,
            rows_annual_corporate::RT_RATE_BEFORE_2020_NOTE,
        ),
        (
            &item_57,
            rows_annual_corporate::RT_57_BEFORE_2020,
            rows_annual_corporate::RT_57_BEFORE_2020_NOTE,
        ),
    ] {
        assert_eq!(old["locks"][key], reason, "{key}");
        assert_eq!(old["lock_notes"][key], note, "{key}");
        assert!(strings(&old["notes_always"]).contains(key), "{key}");
        let refused = fill("1702RT", &old["draft"], json!({ key: "25" }));
        assert_eq!(refused["rejected"][key], reason, "{key}");
    }
    assert_eq!(old["values"][&rate], "30");
    let mut draft = old["draft"].clone();
    draft["deduction_method"] = json!("Itemized");
    draft["schedule_2"]["rows"][0] =
        json!({"description": "Seminar", "legal_basis": "RA 1", "amount": 100_001});
    let filled = typed(
        "1702RT",
        &draft,
        json!({ rt("txtPg2Pt4I27Sales"): "1000000" }),
    );
    let v = &filled["values"];
    let net = amount(v, &rt("txtPg2Pt4I39NetTaxable"));
    assert_eq!(net, 899_999.0, "1,000,000 less item 35's 100,001");
    // 30% of 899,999 is 269,999.70.
    assert_eq!(amount(v, &rt("txtPg2Pt4I41IncomeTaxDue")), 270_000.0);
    assert_eq!(amount(v, &rt("txtPg2Pt4I43TotalIncomeTax")), 270_000.0);
    assert_eq!(amount(v, &rt("txtPg1Pt2I14IncomeTax")), 270_000.0);
    // 30% of 100,001 is 30,000.30.
    assert_eq!(amount(v, &item_57), 30_000.0);
    // 2020: the filer's rate and item 57 again.
    let mut later = filled["draft"].clone();
    later["taxable_year"] = json!(2020);
    let reopened = typed(
        "1702RT",
        &later,
        json!({ rt("txtPg2Pt4I27Sales"): "1000000" }),
    );
    assert_eq!(reopened["relocks"][&rate], Value::Null);
    assert_eq!(reopened["relocks"][&item_57], Value::Null);
    let typed_rate = typed("1702RT", &reopened["draft"], json!({ &rate: "25" }));
    assert_eq!(typed_rate["values"][&rate], "25");
    assert_eq!(
        amount(&typed_rate["values"], &rt("txtPg2Pt4I41IncomeTaxDue")),
        225_000.0,
        "25% of 899,999 is 224,999.75"
    );
}

/// Maintainer decisions (pre-2020 MCIT is 2% of gross; pre-2020 1702RT computed
/// like BIR) on a draft stored before them: a 2019 return
/// stored with item 40 at 25%, item 41 at 25% of item 39, item 42 at 0 and
/// item 57 at 0 opens computed (30%, 30% of item 39, 2% of item 33 and
/// item 35 times 30%) and says so item by item with the old and new
/// amounts; its stored bytes are unchanged until it is saved, after which
/// it opens without a notice. A return not yet subject to MCIT whose item
/// 42 is cleared says so, never "2% is 0".
#[test]
fn p5_2_a_stored_2019_return_says_what_changed() {
    setup();
    let old = open_for(TIN, "1702RT", 2019, 0);
    let mut draft = old["draft"].clone();
    draft["deduction_method"] = json!("Itemized");
    draft["schedule_2"]["rows"][0] =
        json!({"description": "Seminar", "legal_basis": "RA 1", "amount": 100_001});
    let filled = typed(
        "1702RT",
        &draft,
        json!({ rt("txtPg2Pt4I27Sales"): "1000000" }),
    );
    let id = save("1702RT", &filled["draft"])["id"].as_i64().unwrap();
    let mut stored: Value = serde_json::from_str(&raw_row(id).1).unwrap();
    // As the code before maintainer decision (pre-2020 1702RT computed like
    // BIR) and maintainer decision (pre-2020 MCIT is 2% of gross) stored it.
    stored["part_iv"]["item_40_income_tax_rate_percent"] = json!(25);
    stored["part_iv"]["item_41_normal_income_tax_due"] = json!(225_000);
    stored["part_iv"]["item_42_mcit_due"] = json!(0);
    stored["part_v"]["item_57_special_allowable_deductions_tax_effect"] = json!(0);
    let bytes = stored.to_string();
    raw_exec(
        "UPDATE form_drafts SET data_json = ?1 WHERE id = ?2",
        &[&bytes, &id.to_string()],
    );
    let reopened = open_for(TIN, "1702RT", 2019, 0);
    assert_eq!(raw_row(id).1, bytes, "opening changes no stored byte");
    let said = messages_of(&reopened);
    for expected in [
        rows_annual_corporate::rt_rate_notice_text(30, 25),
        rows_annual_corporate::rt_item_41_notice_text(270_000, 225_000),
        rows_annual_corporate::rt_item_42_notice_text(20_000, 0),
        rows_annual_corporate::rt_item_57_notice_text(30_000, 0),
    ] {
        assert!(said.contains(&expected), "{expected}\n{said:#?}");
    }
    assert_eq!(
        rows_annual_corporate::rt_rate_notice_text(30, 25),
        "Item 40 is now 30% for years before 2020; this return held 25%. Check the tax due before you file."
    );
    save("1702RT", &reopened["draft"]);
    let again = messages_of(&open_for(TIN, "1702RT", 2019, 0));
    assert!(
        again.iter().all(|m| !m.contains("for years before 2020")),
        "{again:#?}"
    );
    // Not yet subject to MCIT (incorporated 2017): item 42 cleared.
    let mut young: Value = serde_json::from_str(&raw_row(id).1).unwrap();
    young["incorporation_date"] = json!({"year": 2017, "month": 6, "day": 30});
    young["part_iv"]["item_42_mcit_due"] = json!(5_000);
    raw_exec(
        "UPDATE form_drafts SET data_json = ?1 WHERE id = ?2",
        &[&young.to_string(), &id.to_string()],
    );
    let said = messages_of(&open_for(TIN, "1702RT", 2019, 0));
    let not_yet = rows_annual_corporate::rt_item_42_not_yet_notice_text(5_000);
    assert_eq!(
        not_yet,
        "Not yet subject to MCIT (fewer than four years after incorporation); this return held 5,000."
    );
    assert!(said.contains(&not_yet), "{said:#?}");
    assert!(
        said.iter()
            .all(|m| !m.contains("2% of gross income (item 33) is 0"))
    );
    // No incorporation date recorded: MCIT cannot be applied,
    // and the notice gives no four-year reason.
    let mut undated = young.clone();
    undated["incorporation_date"] = Value::Null;
    raw_exec(
        "UPDATE form_drafts SET data_json = ?1 WHERE id = ?2",
        &[&undated.to_string(), &id.to_string()],
    );
    let said = messages_of(&open_for(TIN, "1702RT", 2019, 0));
    let no_date = rows_annual_corporate::rt_item_42_no_date_notice_text(5_000);
    assert_eq!(
        no_date,
        "Item 42 is cleared: no incorporation date is recorded, so MCIT can't be applied; this return held 5,000."
    );
    assert!(said.contains(&no_date), "{said:#?}");
    assert!(said.iter().all(|m| !m.contains("four years")), "{said:#?}");
}

#[test]
fn agent_fill_1702mx_writes_nolco_schedules_7_and_8() {
    setup();
    let kind = AgentFormKind::from_code("1702MX").unwrap();
    let opened = open("1702MX", 0);
    let mut draft = opened["draft"].clone();
    // Schedule 7.1 (Regular NOLCO) rows 4-6 require Itemized Deduction so
    // recompute does not clear them (methodOfDeductionsOptional).
    draft["deduction_method"] = json!("Itemized");
    for (key, value) in [
        ("frm1702MX:txtPg3IShed7_4Year", "2023"),
        ("frm1702MX:txtPg3IShed7_4A", "100000"),
        ("frm1702MX:txtPg3IShed7_4B", "20000"),
        ("frm1702MX:txtPg3IShed7_4C", "10000"),
        ("frm1702MX:txtPg3IShed7_4D", "50000"),
        ("frm1702MX:txtPg3IShed8_4Year", "2023"),
        ("frm1702MX:txtPg4IShed8_4A", "40000"),
        ("frm1702MX:txtPg4IShed8_4B", "5000"),
        ("frm1702MX:txtPg4IShed8_4C", "0"),
        ("frm1702MX:txtPg4IShed8_4D", "15000"),
    ] {
        agent::fill(kind, &mut draft, key, &json!(value), None).unwrap();
    }
    agent::compute(kind, &mut draft).unwrap();
    let map = agent::field_map(kind, &draft).unwrap();
    assert_eq!(map["frm1702MX:txtPg3IShed7_4A"], "100,000.00");
    assert_eq!(map["frm1702MX:txtPg3IShed7_4B"], "20,000.00");
    assert_eq!(map["frm1702MX:txtPg3IShed7_4C"], "10,000.00");
    assert_eq!(map["frm1702MX:txtPg3IShed7_4D"], "50,000.00");
    assert_eq!(map["frm1702MX:txtPg3IShed7_4E"], "20,000");
    assert_eq!(map["frm1702MX:txtPg3IShed78D"], "50,000");
    assert_eq!(map["frm1702MX:txtPg2Sc2It10C"], "50000");
    assert_eq!(map["frm1702MX:txtPg4IShed8_4A"], "40,000.00");
    assert_eq!(map["frm1702MX:txtPg4IShed8_4D"], "15,000.00");
    assert_eq!(map["frm1702MX:txtPg4IShed8_4E"], "20,000");
    assert_eq!(map["frm1702MX:txtPg3IShed88D"], "15,000");
    assert_eq!(map["frm1702MX:txtPg2Sc2It10B"], "15000");
}

/// `wp` is one answer for a whole form: on every peso box of the forms that
/// file whole pesos, on none of the other forms' ones.
#[test]
fn a_form_writes_every_peso_box_in_one_shape() {
    let mut whole = Vec::new();
    for form in form_schemas() {
        let code = form.code.as_deref().unwrap();
        let built = form.built();
        let shapes: std::collections::BTreeSet<bool> = built["parts"]
            .as_array()
            .unwrap()
            .iter()
            .flat_map(|p| p["items"].as_array().unwrap())
            .flat_map(|it| ["f", "cols"].map(|list| it[list].as_array()))
            .flatten()
            .flatten()
            .filter(|f| f["t"] == "money")
            .map(|f| f["wp"] == true)
            .collect();
        assert!(shapes.len() < 2, "{code}");
        if shapes.contains(&true) {
            whole.push(code.to_string());
        }
    }
    whole.sort();
    assert_eq!(whole, ["1701MS", "1702MX", "1702RT"]);
}

/// A message about a 1702RT (Add more...) row sits on that row, in its own
/// schedule: page 4 prints an item 8 in Schedule IIIA and in Schedule V, and
/// page 1 one too.
#[test]
fn a_1702rt_added_row_message_sits_on_its_row() {
    setup();
    let opened = open("1702RT", 0);
    for (row_name, page, item) in [
        ("txtPg2Pt4I54", 2, "54"),
        ("txtPg3Sc1I17i", 3, "i"),
        ("txtPg3Sc2I4", 3, "4"),
        ("txtPg4Sc5I3", 4, "3"),
        ("txtPg4Sc5I6", 4, "6"),
        ("txtPg4Sc5I8", 4, "8"),
    ] {
        let mut edits = Map::new();
        for n in 1..=2 {
            edits.insert(
                format!("frm1702RT:{row_name}.{n}C1"),
                json!(format!("Added {n}")),
            );
        }
        let filled = fill("1702RT", &opened["draft"], Value::Object(edits));
        assert_eq!(filled["rejected"], json!({}), "{row_name}");
        let start = format!("Page {page} Item {item}.1 ");
        let checked = validate("1702RT", &filled["draft"]);
        let error = checked["errors"]
            .as_array()
            .unwrap()
            .iter()
            .find(|error| error["message"].as_str().unwrap().starts_with(&start))
            .unwrap_or_else(|| panic!("{row_name}: {:?}", checked["errors"]));
        let keys = error["keys"].as_array().unwrap();
        assert_eq!(keys.len(), 1, "{row_name}: {error}");
        assert!(
            keys[0]
                .as_str()
                .unwrap()
                .starts_with(&format!("frm1702RT:{row_name}.1C")),
            "{row_name}: {error}"
        );
    }
}
