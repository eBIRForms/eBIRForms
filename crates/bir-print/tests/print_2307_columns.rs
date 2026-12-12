//! Form 2307's columns print independently: every writer key the sheet joins,
//! filled alone with its own value, prints that value into exactly its own
//! cell and nowhere else -- never spread over the row's other columns, never
//! in two columns at once.
//!
//! This is the test that would have caught the merged-cell defect the html
//! repo's C08/C09 correct.py records repair: the lattice had merged the
//! nature-of-payment, ATC and month-1 boxes of every Part III payment row
//! into one cell whose inputs share a single `name=`, so any value joined to
//! it printed into every column of the merge at once.

use bir_print::frozen_html::{filled_document, printed_cell};
use std::collections::BTreeMap;
use std::path::PathBuf;

fn frozen_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../html-frozen")
}

fn writer_cells_joins() -> Vec<(String, Vec<String>)> {
    let text = std::fs::read_to_string(frozen_root().join("2307-2018/writer-cells.json")).unwrap();
    let json: serde_json::Value = serde_json::from_str(&text).unwrap();
    json["joins"]
        .as_array()
        .unwrap()
        .iter()
        .map(|join| {
            let key = join["writer_key"].as_str().unwrap().to_string();
            let mut ids: Vec<String> = join
                .get("html_ids")
                .and_then(|ids| ids.as_array())
                .map(|ids| {
                    ids.iter()
                        .map(|id| id.as_str().unwrap().to_string())
                        .collect()
                })
                .unwrap_or_default();
            if let Some(id) = join.get("html_id").and_then(|id| id.as_str()) {
                ids.insert(0, id.to_string());
            }
            (key, ids)
        })
        .collect()
}

/// The comb slot count of a cell in the frozen markup, if it is a comb.
fn comb_capacity(html: &str, cell: &str) -> Option<usize> {
    let marker = format!("data-field-name=\"{cell}\"");
    let at = html.find(&marker)?;
    let head = &html[..at];
    let div_start = head.rfind("<div")?;
    let div = &html[div_start..at + marker.len()];
    let cap_marker = "data-comb-capacity=\"";
    let cap_at = div.find(cap_marker)? + cap_marker.len();
    let end = div[cap_at..].find('"')?;
    div[cap_at..cap_at + end].parse().ok()
}

/// A filler value that fits its target: letters only, so no amount machinery
/// re-reads it, exactly the comb's capacity in a comb, three letters in a
/// plain input. One key prints at a time, so distinctness across keys is not
/// needed -- recognizability is.
fn filler(capacity: Option<usize>) -> String {
    match capacity {
        Some(cap) => "Q".repeat(cap),
        None => "QQQ".to_string(),
    }
}

#[test]
fn every_joined_key_prints_into_exactly_its_own_cell() {
    let html = std::fs::read_to_string(frozen_root().join("2307-2018/index.html")).unwrap();
    let joins = writer_cells_joins();
    assert!(
        joins.len() >= 180,
        "the sheet joins its keys: {}",
        joins.len()
    );
    let mut failures: Vec<String> = Vec::new();
    for (key, ids) in &joins {
        let first = ids.first().cloned().unwrap_or_default();
        let value = filler(comb_capacity(&html, &first));
        let mut fields = BTreeMap::new();
        fields.insert(key.clone(), value.clone());
        let doc = filled_document("2307-2018", &fields)
            .unwrap_or_else(|err| panic!("{key}: the sheet must fill: {err}"));
        // The value shows in the key's own cell, exactly.
        for id in ids {
            let (printed, _) = printed_cell(&doc, id);
            if printed != value {
                failures.push(format!(
                    "{key}: own cell {id} shows {printed:?}, not {value:?}"
                ));
            }
        }
        // ... and nothing prints anywhere else on the page: with only one key
        // filled, every printed text input of the document must belong to
        // this join's own cells. Any non-empty input outside them is the
        // merged-column defect itself.
        for (name, printed_value) in non_empty_text_inputs(&doc) {
            if !printed_value.is_empty() && !ids.iter().any(|id| id == &name) {
                failures.push(format!(
                    "{key}: input of foreign cell {name} shows {printed_value:?}"
                ));
            }
        }
    }
    assert!(
        failures.is_empty(),
        "columns are not independent ({}):\n  - {}",
        failures.len(),
        failures.join("\n  - ")
    );
}

/// `(name, value)` of every text-ish input of the document. Checkbox and
/// radio inputs carry static values, so they are excluded.
fn non_empty_text_inputs(document: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let mut scan = 0;
    while let Some(rel) = document[scan..].find("<input") {
        let start = scan + rel;
        let Some(gt) = document[start..].find('>') else {
            break;
        };
        let tag = &document[start..start + gt + 1];
        scan = start + gt + 1;
        let input_type = attr_value(tag, "type").unwrap_or("text");
        if input_type != "text" {
            continue;
        }
        let Some(name) = attr_value(tag, "name") else {
            continue;
        };
        let value = attr_value(tag, "value").unwrap_or("").to_string();
        if !value.is_empty() {
            out.push((name.to_string(), value));
        }
    }
    out
}

fn attr_value<'a>(tag: &'a str, key: &str) -> Option<&'a str> {
    let needle = format!("{key}=\"");
    let at = tag.find(&needle)? + needle.len();
    let end = tag[at..].find('"')?;
    Some(&tag[at..at + end])
}

/// Writes the proof document: every payment row's columns filled with a
/// distinct readable value each, for the 400% pictures of the first, middle
/// and last rows and both totals rows. Run:
/// `cargo test -p bir-print --test print_2307_columns write_proof -- --ignored`
#[test]
#[ignore = "writes the proof document"]
fn write_proof_document() {
    let out =
        bir_core::test_env::var("PROOF_OUT").unwrap_or_else(|_| "/tmp/2307-proof.html".to_string());
    let mut fields = BTreeMap::new();
    for (prefix, tag) in [("Exp", "E"), ("Bus", "B")] {
        for n in 1..=10 {
            fields.insert(
                format!("frm2307:txt{prefix}Desc{n}"),
                format!("{tag}D{n:02}"),
            );
            fields.insert(format!("frm2307:txt{prefix}ATC{n}"), format!("W{n}0"));
            for m in 1..=3 {
                fields.insert(
                    format!("frm2307:txt{prefix}Month{m}{n}"),
                    format!("{m}{n}11.1{n}"),
                );
            }
            fields.insert(
                format!("frm2307:txt{prefix}Total{n}"),
                format!("4{n}44.4{n}"),
            );
            fields.insert(format!("frm2307:txt{prefix}Tax{n}"), format!("5{n}5.5{n}"));
        }
        for (suffix, value) in [
            ("TotalMonth1", "6111.16"),
            ("TotalMonth2", "6222.26"),
            ("TotalMonth3", "6333.36"),
            ("GrandTotal", "6444.46"),
            ("TotalTax", "655.56"),
        ] {
            fields.insert(format!("frm2307:txt{prefix}{suffix}"), value.to_string());
        }
    }
    let doc = filled_document("2307-2018", &fields).unwrap();
    std::fs::write(&out, doc).unwrap();
    eprintln!("wrote {out}");
}

fn encode_index(mut index: usize, len: usize) -> String {
    let mut chars = vec!['A'; len];
    for pos in (0..len).rev() {
        chars[pos] = char::from(b'A' + (index % 26) as u8);
        index /= 26;
    }
    chars.into_iter().collect()
}

/// Every key the sheet joins, filled TOGETHER with its own distinct value:
/// printed once, each cell read back shows exactly its own key's value, so
/// no column's content can be another's copy. The values are letters sized
/// to the target (a comb's capacity, three letters in a plain input), each
/// unique within its length class.
#[test]
fn all_keys_filled_together_print_their_own_values() {
    let html = std::fs::read_to_string(frozen_root().join("2307-2018/index.html")).unwrap();
    let joins = writer_cells_joins();
    let mut fields = BTreeMap::new();
    let mut expected: Vec<(String, String, String)> = Vec::new();
    for (index, (key, ids)) in joins.iter().enumerate() {
        let first = ids.first().cloned().unwrap_or_default();
        let len = comb_capacity(&html, &first).unwrap_or(3).min(5);
        let value = encode_index(index, len);
        fields.insert(key.clone(), value.clone());
        for id in ids {
            expected.push((key.clone(), id.clone(), value.clone()));
        }
    }
    let doc = filled_document("2307-2018", &fields).unwrap();
    let mut failures: Vec<String> = Vec::new();
    let mut seen: BTreeMap<String, String> = BTreeMap::new();
    for (key, id, value) in &expected {
        let (printed, _) = printed_cell(&doc, id);
        if printed != *value {
            failures.push(format!(
                "{key}: cell {id} shows {printed:?}, not its own {value:?}"
            ));
        }
        if !printed.is_empty() {
            if let Some(other) = seen.get(&printed) {
                if other != key {
                    failures.push(format!("{printed:?} prints for both {other} and {key}"));
                }
            } else {
                seen.insert(printed, key.clone());
            }
        }
    }
    assert!(
        failures.is_empty(),
        "together-fill is not faithful ({}):\n  - {}",
        failures.len(),
        failures.join("\n  - ")
    );
}

fn not_joined_writer_keys() -> Vec<String> {
    let text = std::fs::read_to_string(frozen_root().join("2307-2018/writer-cells.json")).unwrap();
    let json: serde_json::Value = serde_json::from_str(&text).unwrap();
    json["not_joined"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|entry| {
            let mut keys: Vec<String> = entry
                .get("writer_keys")
                .and_then(|keys| keys.as_array())
                .map(|keys| {
                    keys.iter()
                        .map(|key| key.as_str().unwrap().to_string())
                        .collect()
                })
                .unwrap_or_default();
            if let Some(key) = entry.get("writer_key").and_then(|key| key.as_str()) {
                keys.push(key.to_string());
            }
            keys
        })
        .collect()
}

fn profile() -> bir_core::profile::TaxpayerProfile {
    serde_json::from_value(serde_json::json!({
        "id": null,
        "tin": { "segment1": "000", "segment2": "123", "segment3": "453", "branch": "00001" },
        "rdo_code": "044",
        "full_name": "SANTOS, JUANA",
        "registered_address": "123 RIZAL AVE, MAKATI CITY",
        "zip_code": "1200",
        "phone": "09171234567",
        "email": "juana.santos@example.test",
        "line_of_business": "SERVICES",
        "default_form_type": "2307"
    }))
    .unwrap()
}

fn full_draft() -> bir_core::forms::form_2307::Form2307Draft {
    use bir_core::forms::form_2307::Form2307Draft;
    let mut draft = Form2307Draft::new_from_profile(&profile(), 2026, 1);
    draft.payee_tin1 = "222".to_string();
    draft.payee_tin2 = "333".to_string();
    draft.payee_tin3 = "444".to_string();
    draft.payee_tin_branch = "1".to_string();
    draft.payee_name = "PAYEE INC".to_string();
    draft.payee_registered_address = "PAYEE ADDRESS".to_string();
    draft.payee_zip_code = "1000".to_string();
    for row in draft
        .expanded_rows
        .iter_mut()
        .chain(draft.business_rows.iter_mut())
    {
        row.description = "DESC".to_string();
        row.atc = "WC010".to_string();
        row.month1 = Some(10.0);
        row.month2 = Some(20.0);
        row.month3 = Some(30.0);
        row.tax_withheld = Some(6.0);
    }
    for signatory in [&mut draft.payor_signatory, &mut draft.payee_signatory] {
        signatory.name = "SIGNER".to_string();
        signatory.title_or_designation = "OFFICER".to_string();
        signatory.tin = "111222333000".to_string();
        signatory.tax_agent_accreditation_number = "TA-001".to_string();
        signatory.tax_agent_date_of_issue = "01/02/2025".to_string();
        signatory.tax_agent_date_of_expiry = "03/04/2028".to_string();
    }
    draft.recompute();
    draft
}

#[test]
fn a_full_drafts_derived_keys_are_exactly_the_joined_and_not_joined_ones() {
    let map = full_draft().to_print_field_map();
    let emitted: std::collections::BTreeSet<String> = map
        .keys()
        .filter(|key| key.starts_with("derived:"))
        .cloned()
        .collect();
    let mut expected: std::collections::BTreeSet<String> = writer_cells_joins()
        .iter()
        .map(|(key, _)| key.clone())
        .filter(|key| key.starts_with("derived:"))
        .collect();
    expected.extend(
        not_joined_writer_keys()
            .into_iter()
            .filter(|key| key.starts_with("derived:")),
    );
    assert_eq!(
        emitted,
        expected,
        "the draft's derived keys disagree with writer-cells.json: \
         emitted-not-joined {:?}, joined-not-emitted {:?}",
        emitted.difference(&expected).collect::<Vec<_>>(),
        expected.difference(&emitted).collect::<Vec<_>>(),
    );
}

#[test]
fn an_untyped_certificate_prints_nothing_in_the_date_combs_or_payee_branch() {
    let draft = bir_core::forms::form_2307::Form2307Draft::new_from_profile(&profile(), 2026, 1);
    let doc = filled_document("2307-2018", &draft.to_print_field_map()).unwrap();
    for (key, ids) in writer_cells_joins() {
        let is_date_comb = key.starts_with("derived:payor_i")
            || key.starts_with("derived:payor_e")
            || key.starts_with("derived:payee_i")
            || key.starts_with("derived:payee_e");
        if !is_date_comb && key != "frm2307:txtPayeeBranchCode" {
            continue;
        }
        for id in ids {
            let (printed, _) = printed_cell(&doc, &id);
            assert!(
                printed.is_empty(),
                "{key} -> {id} printed {printed:?} on an untyped certificate"
            );
        }
    }
}

#[test]
fn a_full_certificate_prints_its_tax_agent_dates_digit_by_digit() {
    let doc = filled_document("2307-2018", &full_draft().to_print_field_map()).unwrap();
    let expected: Vec<(&str, &str)> = vec![
        ("derived:payor_issue_mm", "01"),
        ("derived:payor_issue_dd", "02"),
        ("derived:payor_issue_yyyy", "2025"),
        ("derived:payor_expiry_mm", "03"),
        ("derived:payor_expiry_dd", "04"),
        ("derived:payor_expiry_yyyy", "2028"),
        ("derived:payee_issue_mm", "01"),
        ("derived:payee_issue_dd", "02"),
        ("derived:payee_issue_yyyy", "2025"),
        ("derived:payee_expiry_mm", "03"),
        ("derived:payee_expiry_dd", "04"),
        ("derived:payee_expiry_yyyy", "2028"),
    ];
    let joins = writer_cells_joins();
    for (key, value) in expected {
        let (_, ids) = joins.iter().find(|(k, _)| k == key).unwrap();
        let (printed, _) = printed_cell(&doc, &ids[0]);
        assert_eq!(printed, value, "{key}");
    }
    // And the real payee branch pads only its typed digit.
    let (_, ids) = joins
        .iter()
        .find(|(k, _)| k == "frm2307:txtPayeeBranchCode")
        .unwrap();
    let (printed, _) = printed_cell(&doc, &ids[0]);
    assert_eq!(printed, "00001", "payee branch");
}
