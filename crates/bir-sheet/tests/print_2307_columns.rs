//! Form 2307's columns print independently in the committed-sheet fill:
//! every joined writer key, alone or together with the others, prints its own
//! value into exactly its own cells and nowhere else.

mod support;

use std::collections::{BTreeMap, BTreeSet};
use support::{fill_sheet as filled_document, printed_cell, sheet_data};

fn data() -> bir_sheet::SheetData {
    sheet_data("2307-2018")
}

fn writer_cells_joins() -> Vec<(String, Vec<String>)> {
    data()
        .writer_cells
        .joins
        .iter()
        .map(|join| (join.writer_key.clone(), join.html_ids.clone()))
        .collect()
}

fn comb_capacity(cell: &str) -> Option<usize> {
    data()
        .papers
        .iter()
        .flat_map(|paper| &paper.pages)
        .flat_map(|page| &page.cells)
        .find(|candidate| candidate.id == cell)
        .and_then(|cell| cell.comb.as_ref().map(|comb| comb.capacity as usize))
}

/// A filler value that fits its target: letters only, so no amount machinery
/// re-reads it, exactly the comb's capacity in a comb, three letters in a
/// plain input.
fn filler(capacity: Option<usize>) -> String {
    match capacity {
        Some(cap) => "Q".repeat(cap),
        None => "QQQ".to_string(),
    }
}

fn non_empty_cells(sheet: &bir_sheet::FilledSheet) -> Vec<(String, String)> {
    sheet
        .papers
        .iter()
        .flat_map(|paper| &paper.pages)
        .flat_map(|page| &page.cells)
        .filter_map(|cell| {
            let text = printed_cell(sheet, &cell.cell.id).0;
            (!text.is_empty()).then(|| (cell.cell.id.clone(), text))
        })
        .collect()
}

#[test]
fn every_joined_key_prints_into_exactly_its_own_cell() {
    let joins = writer_cells_joins();
    assert!(
        joins.len() >= 180,
        "the sheet joins its keys: {}",
        joins.len()
    );
    let mut failures: Vec<String> = Vec::new();
    for (key, ids) in &joins {
        let first = ids.first().cloned().unwrap_or_default();
        let value = filler(comb_capacity(&first));
        let mut fields = BTreeMap::new();
        fields.insert(key.clone(), value.clone());
        let doc = filled_document("2307-2018", &fields)
            .unwrap_or_else(|err| panic!("{key}: the sheet must fill: {err}"));
        for id in ids {
            let (printed, _) = printed_cell(&doc, id);
            if printed != value {
                failures.push(format!(
                    "{key}: own cell {id} shows {printed:?}, not {value:?}"
                ));
            }
        }
        for (name, printed_value) in non_empty_cells(&doc) {
            if !ids.iter().any(|id| id == &name) {
                failures.push(format!(
                    "{key}: foreign cell {name} shows {printed_value:?}"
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

fn encode_index(mut index: usize, len: usize) -> String {
    let mut chars = vec!['A'; len];
    for pos in (0..len).rev() {
        chars[pos] = char::from(b'A' + (index % 26) as u8);
        index /= 26;
    }
    chars.into_iter().collect()
}

#[test]
fn all_keys_filled_together_print_their_own_values() {
    let joins = writer_cells_joins();
    let mut fields = BTreeMap::new();
    let mut expected: Vec<(String, String, String)> = Vec::new();
    for (index, (key, ids)) in joins.iter().enumerate() {
        let first = ids.first().cloned().unwrap_or_default();
        let len = comb_capacity(&first).unwrap_or(3).min(5);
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
    data()
        .writer_cells
        .not_joined
        .iter()
        .flat_map(|entry| entry.writer_keys.clone())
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
    let emitted: BTreeSet<String> = map
        .keys()
        .filter(|key| key.starts_with("derived:"))
        .cloned()
        .collect();
    let mut expected: BTreeSet<String> = writer_cells_joins()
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
        "the draft's derived keys disagree with the sheet joins: \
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
    let (_, ids) = joins
        .iter()
        .find(|(k, _)| k == "frm2307:txtPayeeBranchCode")
        .unwrap();
    let (printed, _) = printed_cell(&doc, &ids[0]);
    assert_eq!(printed, "00001", "payee branch");
}
