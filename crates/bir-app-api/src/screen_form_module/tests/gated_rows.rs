//! Gated schedule/specification boxes: shut by their official condition,
//! opened by the controlling answer, and either cleared with one notice when
//! the official handler clears them or kept silently when it only disables.

use super::*;

fn payload_map(code: &str, draft: &Value) -> std::collections::BTreeMap<String, String> {
    agent::field_map(kind_of(code).unwrap(), draft).unwrap()
}

fn printed_map(code: &str, draft: &Value) -> std::collections::BTreeMap<String, String> {
    let kind = kind_of(code).unwrap();
    with_database(|db| print_map(db, kind, draft)).unwrap().0
}

fn notes_seen(keys: &[String]) -> Vec<String> {
    call("screen_form_notes_seen", vec![json(json!(keys))])
        .expect("notes seen")
        .as_array()
        .expect("recorded notes")
        .iter()
        .filter_map(|key| key.as_str().map(str::to_string))
        .collect()
}

fn note_texts(opened: &Value) -> Vec<String> {
    opened["notes"]
        .as_array()
        .expect("notes array")
        .iter()
        .filter_map(|note| note["text"].as_str().map(str::to_string))
        .collect()
}

fn note_keys(opened: &Value) -> Vec<String> {
    opened["notes"]
        .as_array()
        .expect("notes array")
        .iter()
        .filter_map(|note| note["key"].as_str().map(str::to_string))
        .collect()
}

#[test]
fn gated_row_lock_notes_are_looked_up_by_form_and_key() {
    setup();
    let rt = open("1702RT", 0);
    assert_eq!(
        rt["lock_notes"]["frm1702RT:txtPg2Pt4I51TaxPaidInReturn"],
        json!("Item 51 is for an amended return.")
    );
    let mx = open("1702MX", 0);
    assert_eq!(
        mx["lock_notes"]["frm1702MX:txtPg2Sc3It27A"],
        json!("Schedule 3 item 27 is for an amended return.")
    );
    let dst = open("2000", 6);
    assert_eq!(
        dst["lock_notes"]["frm2000:txtTax15A"],
        json!("Item 15A is for an amended return.")
    );
    let annual_a = open("1701A", 0);
    assert_eq!(
        annual_a["lock_notes"]["frm1701A:txt23B"],
        json!("Column B is for a joint return.")
    );
    assert_eq!(
        bir_core::forms::agent::gated_rows::lock_note(
            "1702RT",
            "frm1702RT:txtPg2Pt4I51TaxPaidInReturn",
            "MCIT applies to this return."
        ),
        None,
        "another layer's coincidentally shared reason must not borrow this gate's note"
    );
}

#[test]
fn kept_gates_refuse_assistant_writes_while_shut() {
    setup();
    for (code, key) in [
        ("2000", "frm2000:txtTax15A"),
        ("1702MX", "frm1702MX:txtPg2Sc3It27A"),
        ("1701MS", "frm1701MS:txtTaxPaidPreviouslyFiledNo6a"),
        ("1701MS", "frm1701MS:txtTaxPaidPreviouslyFiledNo6b"),
        ("1701A", "frm1701A:txt61B"),
    ] {
        let opened = open(code, 0);
        let kind = kind_of(code).unwrap();
        let mut draft = opened["draft"].clone();
        let refusal = agent::fill(kind, &mut draft, key, &json!("100"), None)
            .expect_err("the assistant cannot write a shut kept box");
        let lower = refusal.to_lowercase();
        assert!(
            lower.contains("amended") || lower.contains("short-period"),
            "{code} {key} refusal: {refusal}"
        );
    }
}

#[test]
fn kept_gates_refuse_page_writes_while_shut() {
    setup();
    for (code, key) in [
        ("2000", "frm2000:txtTax15A"),
        ("1702MX", "frm1702MX:txtPg2Sc3It27A"),
        ("1701MS", "frm1701MS:txtTaxPaidPreviouslyFiledNo6a"),
    ] {
        let opened = open(code, 0);
        let refused = fill(code, &opened["draft"], json!({ key: "100" }));
        assert!(
            refused["rejected"].get(key).is_some(),
            "{code} {key} refuses a new amount while shut: {:?}",
            refused["rejected"]
        );
    }

    // Column B cases need the spouse column itself open; the credit gate
    // stays shut because the return is original and full-year.
    let ms = open("1701MS", 0);
    let ms_joint = fill(
        "1701MS",
        &ms["draft"],
        json!({
            "frm1701MS:civilStatus": "Married",
            "frm1701MS:txtIfMarriedJointlyNo5": "true",
        }),
    );
    let key = "frm1701MS:txtTaxPaidPreviouslyFiledNo6b";
    let refused = fill("1701MS", &ms_joint["draft"], json!({ key: "100" }));
    assert!(
        refused["rejected"].get(key).is_some(),
        "1701MS column B refuses a new amount while shut: {:?}",
        refused["rejected"]
    );

    let annual = open("1701A", 0);
    let annual_joint = fill(
        "1701A",
        &annual["draft"],
        json!({
            "frm1701A:optCivilStatus_2": "true",
            "frm1701A:optSpouseIncome_1": "true",
            "frm1701A:optFilingStatus_1": "true",
        }),
    );
    let key = "frm1701A:txt61B";
    let refused = fill("1701A", &annual_joint["draft"], json!({ key: "100" }));
    assert!(
        refused["rejected"].get(key).is_some(),
        "1701A 61B refuses a new amount while shut: {:?}",
        refused["rejected"]
    );
}

#[test]
fn a_item61b_opens_on_an_amended_return_even_without_joint_filing() {
    setup();
    let kind = kind_of("1701A").unwrap();
    let fresh = open("1701A", 0);
    let mut draft = fresh["draft"].clone();
    agent::fill(
        kind,
        &mut draft,
        "frm1701A:optAmendedReturn_1",
        &json!("true"),
        None,
    )
    .unwrap();
    agent::fill(kind, &mut draft, "frm1701A:txt61B", &json!("666"), None)
        .expect("enableAllControl opens 61B on Amended Yes even when joint filing is off");
    assert_eq!(draft["spouse_column"]["previously_filed"], 666.0);
}

#[test]
fn ms_item_6_transition_zeroing_is_host_wide() {
    setup();
    let kind = kind_of("1701MS").unwrap();
    let fresh = open("1701MS", 0);

    let mut amended = fresh["draft"].clone();
    amended["civil_status"] = json!("married");
    amended["filing"] = json!("jointly");
    agent::fill(
        kind,
        &mut amended,
        "frm1701MS:txtAmendedYesNo2",
        &json!("true"),
        None,
    )
    .unwrap();
    agent::fill(
        kind,
        &mut amended,
        "frm1701MS:txtTaxPaidPreviouslyFiledNo6a",
        &json!("444"),
        None,
    )
    .unwrap();
    agent::fill(
        kind,
        &mut amended,
        "frm1701MS:txtTaxPaidPreviouslyFiledNo6b",
        &json!("555"),
        None,
    )
    .unwrap();
    agent::fill(
        kind,
        &mut amended,
        "frm1701MS:txtAmendedNoNo2",
        &json!("true"),
        None,
    )
    .unwrap();
    assert_eq!(amended["taxpayer"]["previously_filed"], 0.0);
    assert_eq!(amended["spouse"]["previously_filed"], 0.0);

    // The Yes radio's sibling `false` write is not the Amended-No click.
    let mut sibling = fresh["draft"].clone();
    agent::fill(
        kind,
        &mut sibling,
        "frm1701MS:txtAmendedYesNo2",
        &json!("true"),
        None,
    )
    .unwrap();
    agent::fill(
        kind,
        &mut sibling,
        "frm1701MS:txtTaxPaidPreviouslyFiledNo6a",
        &json!("444"),
        None,
    )
    .unwrap();
    agent::fill(
        kind,
        &mut sibling,
        "frm1701MS:txtAmendedYesNo2",
        &json!("false"),
        None,
    )
    .unwrap();
    assert_eq!(sibling["taxpayer"]["previously_filed"], 0.0);

    // The Item 11/12/17 handlers reset Part II through Part VI in the official
    // runtime; Item 6 is in that reset list independently of Amended.
    let mut source_reset = fresh["draft"].clone();
    agent::fill(
        kind,
        &mut source_reset,
        "frm1701MS:txtAmendedYesNo2",
        &json!("true"),
        None,
    )
    .unwrap();
    agent::fill(
        kind,
        &mut source_reset,
        "frm1701MS:txtTaxPaidPreviouslyFiledNo6a",
        &json!("444"),
        None,
    )
    .unwrap();
    agent::fill(
        kind,
        &mut source_reset,
        "frm1701MS:txtTaxpayerNo11a",
        &json!("true"),
        None,
    )
    .unwrap();
    assert_eq!(source_reset["taxpayer"]["previously_filed"], 0.0);
    agent::fill(
        kind,
        &mut source_reset,
        "frm1701MS:txtTaxPaidPreviouslyFiledNo6a",
        &json!("444"),
        None,
    )
    .unwrap();
    agent::fill(
        kind,
        &mut source_reset,
        "frm1701MS:txtTaxpayerNo17b",
        &json!("true"),
        None,
    )
    .unwrap();
    assert_eq!(
        source_reset["taxpayer"]["previously_filed"], 0.0,
        "the Item 17 handler uses the same official reset"
    );

    let mut spouse_reset = fresh["draft"].clone();
    spouse_reset["civil_status"] = json!("married");
    spouse_reset["filing"] = json!("jointly");
    agent::fill(
        kind,
        &mut spouse_reset,
        "frm1701MS:txtAmendedYesNo2",
        &json!("true"),
        None,
    )
    .unwrap();
    agent::fill(
        kind,
        &mut spouse_reset,
        "frm1701MS:txtTaxPaidPreviouslyFiledNo6b",
        &json!("555"),
        None,
    )
    .unwrap();
    agent::fill(
        kind,
        &mut spouse_reset,
        "frm1701MS:txtTaxpayerNo12b1",
        &json!("true"),
        None,
    )
    .unwrap();
    assert_eq!(spouse_reset["spouse"]["previously_filed"], 0.0);
    agent::fill(
        kind,
        &mut spouse_reset,
        "frm1701MS:txtTaxPaidPreviouslyFiledNo6b",
        &json!("555"),
        None,
    )
    .unwrap();
    agent::fill(
        kind,
        &mut spouse_reset,
        "frm1701MS:txtSpouseNo17b",
        &json!("true"),
        None,
    )
    .unwrap();
    assert_eq!(
        spouse_reset["spouse"]["previously_filed"], 0.0,
        "the spouse Item 17 handler uses the same official reset"
    );

    // Group-choice writes are the member radio clicks in the official page.
    let mut group_reset = fresh["draft"].clone();
    group_reset["civil_status"] = json!("married");
    group_reset["filing"] = json!("jointly");
    agent::fill(
        kind,
        &mut group_reset,
        "frm1701MS:txtAmendedYesNo2",
        &json!("true"),
        None,
    )
    .unwrap();
    for (key, value, path) in [
        (
            "frm1701MS:txtTaxpayerNo17",
            "a",
            "/taxpayer/previously_filed",
        ),
        (
            "frm1701MS:txtTaxpayerNo12",
            "c",
            "/taxpayer/previously_filed",
        ),
        (
            "frm1701MS:txtTaxpayerNo12",
            "b1",
            "/spouse/previously_filed",
        ),
        (
            "frm1701MS:txtTaxpayerNo11",
            "a1",
            "/spouse/previously_filed",
        ),
        ("frm1701MS:txtSpouseNo17", "b", "/spouse/previously_filed"),
    ] {
        let amount_key = if path.contains("taxpayer") {
            "frm1701MS:txtTaxPaidPreviouslyFiledNo6a"
        } else {
            "frm1701MS:txtTaxPaidPreviouslyFiledNo6b"
        };
        agent::fill(kind, &mut group_reset, amount_key, &json!("444"), None).unwrap();
        agent::fill(kind, &mut group_reset, key, &json!(value), None).unwrap();
        assert_eq!(
            group_reset.pointer(path).cloned().unwrap_or(Value::Null),
            json!(0.0),
            "{key}={value} uses the official member-radio reset"
        );
    }

    // marriedJointly itself ends in validateAmendedReturn. A filing-status
    // write on an unamended return therefore zeroes both columns too.
    let mut filing_reset = fresh["draft"].clone();
    filing_reset["civil_status"] = json!("married");
    filing_reset["filing"] = json!("jointly");
    filing_reset["taxpayer"]["previously_filed"] = json!(444.0);
    filing_reset["spouse"]["previously_filed"] = json!(555.0);
    agent::fill(
        kind,
        &mut filing_reset,
        "frm1701MS:txtIfMarriedSeparatelyNo5",
        &json!("true"),
        None,
    )
    .unwrap();
    assert_eq!(filing_reset["taxpayer"]["previously_filed"], 0.0);
    assert_eq!(filing_reset["spouse"]["previously_filed"], 0.0);
}

#[test]
fn form_2552_tax_relief_specification_is_gated_and_said_once() {
    setup();
    let spec = "frm2552:txtPg1Pt1I10TaxReliefSpec";
    let yes = "frm2552:rdoPg1I10TaxReliefYes";
    let no = "frm2552:rdoPg1I10TaxReliefNo";
    let opened = open("2552", 1);

    let refused = fill("2552", &opened["draft"], json!({ spec: "SPECIAL LAW" }));
    assert_eq!(
        refused["rejected"][spec],
        json!("Item 10 tax relief is Yes.")
    );
    assert_eq!(refused["draft"]["tax_relief_specification"], "");
    let numeric_zero = fill("2552", &opened["draft"], json!({ spec: 0 }));
    assert!(
        numeric_zero["rejected"].get(spec).is_none(),
        "a JSON numeric zero is the same clear as the string zero: {:?}",
        numeric_zero["rejected"]
    );
    let mut assistant_draft = opened["draft"].clone();
    let refusal = bir_core::forms::agent::fill(
        kind_of("2552").expect("2552 kind"),
        &mut assistant_draft,
        spec,
        &json!("ASSISTANT WRITE"),
        None,
    )
    .expect_err("the assistant cannot write a shut specification");
    assert!(
        refusal.contains("Item 10 tax relief is Yes"),
        "assistant refusal: {refusal}"
    );

    let batch = fill(
        "2552",
        &opened["draft"],
        json!({ yes: "true", spec: "SPECIAL LAW" }),
    );
    assert!(
        batch["rejected"].get(spec).is_none(),
        "opened in the same batch: {:?}",
        batch["rejected"]
    );
    assert_eq!(batch["draft"]["tax_relief_specification"], "SPECIAL LAW");

    let closed = fill("2552", &batch["draft"], json!({ no: "true" }));
    assert_eq!(closed["draft"]["tax_relief_specification"], "");
    assert_eq!(
        closed["relock_notes"][spec],
        json!("The tax-relief specification was cleared: Item 10 is not Yes.")
    );
    assert_eq!(payload_map("2552", &closed["draft"])[spec], "");
    assert_eq!(printed_map("2552", &closed["draft"])[spec], "");

    // The page reported that clearing inline. Validation may rewrite the
    // draft, but the save that follows still marks exactly that gate seen:
    // reopening does not offer the same clearing again.
    let saved = save("2552", &batch["draft"]);
    let closed = fill("2552", &saved["draft"], json!({ no: "true" }));
    let checked = validated("2552", &closed["draft"]);
    save("2552", &checked["draft"]);
    let reopened = open("2552", 1);
    assert!(
        !note_texts(&reopened)
            .iter()
            .any(|text| text.contains("tax-relief specification was cleared")),
        "inline-reported clearing repeated: {:?}",
        reopened["notes"]
    );

    // A stored pre-gate draft is the old-draft case: opening clears it, the
    // pending sentence survives a failed first open, and seen once it does
    // not repeat. Write the dormant bytes below the row so this is the old
    // draft case rather than a page fill the page already reported inline.
    let saved_old = save("2552", &open("2552", 2)["draft"]);
    let old_id = saved_old["id"].as_i64().expect("old draft id");
    let mut old = saved_old["draft"].clone();
    old["tax_relief_specification"] = json!("DORMANT RELIEF");
    let old_bytes = serde_json::to_string(&old).expect("old draft json");
    raw_exec(
        "UPDATE form_drafts SET data_json = ?1 WHERE id = ?2",
        &[&old_bytes, &old_id.to_string()],
    );
    let first = open("2552", 2);
    assert_eq!(first["draft"]["tax_relief_specification"], "");
    assert!(
        note_texts(&first)
            .iter()
            .any(|text| text.contains("tax-relief specification was cleared")),
        "first notes: {:?}",
        first["notes"]
    );
    let second = open("2552", 2);
    assert!(
        note_texts(&second)
            .iter()
            .any(|text| text.contains("tax-relief specification was cleared")),
        "unseen repeat notes: {:?}",
        second["notes"]
    );
    let recorded = notes_seen(&note_keys(&second));
    assert!(!recorded.is_empty());
    let third = open("2552", 2);
    assert!(
        !note_texts(&third)
            .iter()
            .any(|text| text.contains("tax-relief specification was cleared")),
        "seen notes: {:?}",
        third["notes"]
    );

    // A row really stored before this gate (not one re-saved through the new
    // compute) still carries the dormant text. Opening it must force the
    // recompute/save even when the profile has not moved, then offer the note.
    let saved = save("2552", &open("2552", 3)["draft"]);
    let id = saved["id"].as_i64().expect("saved draft id");
    let mut legacy = saved["draft"].clone();
    legacy["tax_relief_specification"] = json!("LEGACY DORMANT RELIEF");
    let bytes = serde_json::to_string(&legacy).expect("legacy draft json");
    raw_exec(
        "UPDATE form_drafts SET data_json = ?1 WHERE id = ?2",
        &[&bytes, &id.to_string()],
    );
    let reopened = open("2552", 3);
    assert_eq!(reopened["draft"]["tax_relief_specification"], "");
    assert!(
        note_texts(&reopened)
            .iter()
            .any(|text| text.contains("tax-relief specification was cleared")),
        "legacy open notes: {:?}",
        reopened["notes"]
    );
    let (_, stored_json) = raw_row(id);
    assert!(
        !stored_json.contains("LEGACY DORMANT RELIEF"),
        "the open saved the clearing: {stored_json}"
    );
}

#[test]
fn a_batch_writes_an_opening_date_before_a_gated_mcit_row() {
    setup();
    let date = "frm1702RT:txtPg1Pt1I10";
    let year = "frm1702RT:txtPg4Sc4I1C1";
    let opened = open("1702RT", 0);
    let young = fill("1702RT", &opened["draft"], json!({date: "06/30/2024"}));
    assert_eq!(
        young["relocks"][year],
        json!("MCIT applies to this return."),
        "the row starts shut: {:?}",
        young["relocks"]
    );

    let mut batch = serde_json::Map::new();
    batch.insert(year.to_string(), json!("2023"));
    batch.insert(date.to_string(), json!("06/30/2019"));
    let opened_by_batch = fill("1702RT", &young["draft"], Value::Object(batch));
    assert!(
        opened_by_batch["rejected"].get(year).is_none(),
        "the date opens the row before the row write is judged: {:?}",
        opened_by_batch["rejected"]
    );
    assert_eq!(
        opened_by_batch["draft"]["schedule_4"]["rows"][0]["year"],
        "2023"
    );
}

#[test]
fn a_batch_writes_the_1701_owner_tick_before_a_gated_spouse_name() {
    setup();
    let spouse_name = "frm1701:txtPg2IShed1a_1SName";
    let spouse_tick = "frm1701:chkPg2IShed1a_1Spouse";
    let joint = fill(
        "1701",
        &open("1701", 0)["draft"],
        json!({
            "frm1701:rdoPg1I16CivilStatusM": "true",
            "frm1701:rdoPg1I17SpouseIncomeYes": "true",
            "frm1701:rdoPg1I18FilingStatusJ": "true",
            "frm1701:rdoPg2I4ATC_II011": "true",
        }),
    );

    // Insertion order puts the gated write first. The owner tick is the
    // answer that opens it, so the batch planner must apply that alias first.
    let mut batch = serde_json::Map::new();
    batch.insert(spouse_name.to_string(), json!("SPOUSE EMPLOYER"));
    batch.insert(spouse_tick.to_string(), json!("true"));
    let filled = fill("1701", &joint["draft"], Value::Object(batch));
    assert!(
        filled["rejected"].get(spouse_name).is_none(),
        "the owner tick opens the name before it is judged: {:?}",
        filled["rejected"]
    );
    assert_eq!(
        filled["draft"]["employers"][0]["employer_name"],
        "SPOUSE EMPLOYER"
    );
}

#[test]
fn form_2000_other_party_and_balance_are_gated() {
    setup();
    let name = "frm2000:txtOtherName";
    let tin = "frm2000:txtOtherTIN";
    let balance = "frm2000:txtTax15A";
    let opened = open("2000", 6);

    for (key, value) in [
        (name, json!("Lender Corp")),
        (tin, json!("123-456-789")),
        (balance, json!("250")),
    ] {
        let refused = fill("2000", &opened["draft"], json!({ key: value }));
        assert!(
            refused["rejected"].get(key).is_some(),
            "{key} closed: {:?}",
            refused["rejected"]
        );
    }

    let creditor = fill(
        "2000",
        &opened["draft"],
        json!({"frm2000:optParty_1": "true"}),
    );
    let named = fill(
        "2000",
        &creditor["draft"],
        json!({ name: "Lender Corp", tin: "123-456-789" }),
    );
    for key in [name, tin] {
        assert!(
            named["rejected"].get(key).is_none(),
            "creditor opens {key}: {:?}",
            named["rejected"]
        );
    }
    assert_eq!(named["draft"]["other_party_name"], "Lender Corp");
    assert_eq!(named["draft"]["other_party_tin"], "123-456-789");

    let none = fill(
        "2000",
        &named["draft"],
        json!({"frm2000:optParty_3": "true"}),
    );
    assert_eq!(none["draft"]["other_party_name"], "");
    assert_eq!(none["draft"]["other_party_tin"], "");
    for key in [name, tin] {
        assert_eq!(
            none["relock_notes"][key],
            json!("The other-party details need Item 11 Creditor or Debtor."),
            "the removal question and its Undo toast already say this clearing"
        );
    }

    let amended = fill(
        "2000",
        &opened["draft"],
        json!({"frm2000:AmendedRtn_1": "true"}),
    );
    let typed = fill("2000", &amended["draft"], json!({ balance: "250" }));
    assert!(
        typed["rejected"].get(balance).is_none(),
        "amended opens 15A: {:?}",
        typed["rejected"]
    );
    assert_eq!(typed["draft"]["balance_carried_over"], 250.0);
}

#[test]
fn form_1707_other_detail_and_installment_rows_are_gated() {
    setup();
    let detail = "frm1707:txtPg1I9TransDescSpec";
    let group = "frm1707:rdoPg1I9TransDesc";
    let selling = "frm1707:txtPg2P4Sch1I1SellPrice";
    let collection_date = "frm1707:txtPg2P4Sch1I8DateCollection";
    let total_collection = "frm1707:txtPg2P4Sch1I9TotCollection";
    let opened = open("1707", 1);

    for (key, value) in [
        (detail, json!("OTHER DETAIL")),
        (selling, json!("1000")),
        (collection_date, json!("01/02/2026")),
        (total_collection, json!("250")),
    ] {
        let refused = fill("1707", &opened["draft"], json!({ key: value }));
        assert!(
            refused["rejected"].get(key).is_some(),
            "{key} closed: {:?}",
            refused["rejected"]
        );
    }

    let other = fill(
        "1707",
        &opened["draft"],
        json!({ group: "Others", detail: "OTHER DETAIL" }),
    );
    assert!(
        other["rejected"].get(detail).is_none(),
        "Others opens the detail: {:?}",
        other["rejected"]
    );
    assert_eq!(other["draft"]["transaction_description"], "OTHER DETAIL");

    let cash = fill("1707", &other["draft"], json!({ group: "Cash" }));
    assert_eq!(cash["draft"]["transaction_description"], "");
    assert_eq!(
        cash["relock_notes"][detail],
        json!("The transaction detail was cleared: Item 9 is not Others.")
    );

    let installment = fill(
        "1707",
        &opened["draft"],
        json!({
            group: "Installment",
            selling: "1000",
            collection_date: "01/02/2026",
            total_collection: "250",
        }),
    );
    assert!(
        installment["rejected"].get(selling).is_none(),
        "Installment opens Schedule 1: {:?}",
        installment["rejected"]
    );
    assert_eq!(installment["draft"]["installment"]["selling_price"], 1000.0);

    let closed = fill("1707", &installment["draft"], json!({ group: "Cash" }));
    assert_eq!(closed["draft"]["installment"]["selling_price"], 0.0);
    for key in [selling, collection_date, total_collection] {
        assert_eq!(
            closed["relock_notes"][key],
            json!("Schedule 1 was cleared: Item 9 is not Installment Sale.")
        );
    }
}

#[test]
fn form_1701_employer_amounts_typed_before_the_owner_tick_survive() {
    setup();
    let opened = open("1701", 0);
    let income = "frm1701:txtPg2IShed1c_1CI";
    let withheld = "frm1701:txtPg2IShed1c_1TW";
    let typed = fill(
        "1701",
        &opened["draft"],
        json!({ income: "1000", withheld: "100" }),
    );
    assert_eq!(
        typed["draft"]["employers"][0]["compensation_income"],
        1000.0
    );
    assert_eq!(typed["draft"]["employers"][0]["tax_withheld"], 100.0);

    let compensation = fill(
        "1701",
        &typed["draft"],
        json!({"frm1701:rdoPg1I7ATC_II013": "true"}),
    );
    assert_eq!(
        compensation["draft"]["employers"][0]["compensation_income"], 1000.0,
        "answering Item 7 after the amounts does not wipe them"
    );
    let owned = fill(
        "1701",
        &compensation["draft"],
        json!({"frm1701:chkPg2IShed1a_1Taxpayer": "true"}),
    );
    assert_eq!(owned["draft"]["employers"][0]["owner"], "Taxpayer");
    assert_eq!(
        owned["draft"]["employers"][0]["compensation_income"],
        1000.0
    );
    assert_eq!(owned["draft"]["employers"][0]["tax_withheld"], 100.0);
}

#[test]
fn form_1701_employer_owner_switch_clears_only_the_name_and_says_so() {
    setup();
    let taxpayer_name = "frm1701:txtPg2IShed1a_1TPName";
    let spouse_name = "frm1701:txtPg2IShed1a_1SName";
    let taxpayer_tick = "frm1701:chkPg2IShed1a_1Taxpayer";
    let spouse_tick = "frm1701:chkPg2IShed1a_1Spouse";

    for (first_owner, first_tick, first_name, second_tick, other_name, notice_key, new_owner) in [
        (
            "Taxpayer",
            taxpayer_tick,
            taxpayer_name,
            spouse_tick,
            spouse_name,
            taxpayer_name,
            "spouse",
        ),
        (
            "Spouse",
            spouse_tick,
            spouse_name,
            taxpayer_tick,
            taxpayer_name,
            spouse_name,
            "taxpayer",
        ),
    ] {
        let opened = open("1701", 0);
        let joint = fill(
            "1701",
            &opened["draft"],
            json!({
                "frm1701:rdoPg1I16CivilStatusM": "true",
                "frm1701:rdoPg1I17SpouseIncomeYes": "true",
                "frm1701:rdoPg1I18FilingStatusJ": "true",
                "frm1701:rdoPg1I7ATC_II013": "true",
                "frm1701:rdoPg2I4ATC_II011": "true",
            }),
        );
        let owned = fill("1701", &joint["draft"], json!({ first_tick: "true" }));
        assert_eq!(owned["draft"]["employers"][0]["owner"], first_owner);
        let mut with_details = fill(
            "1701",
            &owned["draft"],
            json!({
                first_name: "ACME",
                "frm1701:txtPg2IShed1c_1CI": "1000",
                "frm1701:txtPg2IShed1c_1TW": "100",
            }),
        );
        with_details["draft"]["employers"][0]["employer_tin"] = json!("12345678900000");
        let switched = fill(
            "1701",
            &with_details["draft"],
            json!({ second_tick: "true" }),
        );
        let row = &switched["draft"]["employers"][0];
        assert_ne!(row["owner"], first_owner);
        assert_eq!(row["employer_name"], "");
        assert_eq!(row["employer_tin"], "12345678900000");
        assert_eq!(row["compensation_income"], 1000.0);
        assert_eq!(row["tax_withheld"], 100.0);
        let payload = payload_map("1701", &switched["draft"]);
        assert_eq!(
            payload.get(other_name).map(String::as_str).unwrap_or(""),
            "",
            "the old owner's employer must not file under the {new_owner}"
        );
        for (tin_key, part) in [
            ("frm1701:txtPg2IShed1a_TIN1", "123"),
            ("frm1701:txtPg2IShed1a_TIN2", "456"),
            ("frm1701:txtPg2IShed1a_TIN3", "789"),
        ] {
            assert_eq!(payload[tin_key], part, "the switch keeps the TIN");
        }
        assert_eq!(payload["frm1701:txtPg2IShed1c_1CI"], "1,000.00");
        assert_eq!(payload["frm1701:txtPg2IShed1c_1TW"], "100.00");
        assert_eq!(
            switched["relock_notes"][notice_key],
            json!(format!(
                "Employer row 1's employer name was cleared when the row was marked for the {new_owner}."
            )),
            "the owner switch says once that the employer name was cleared"
        );
    }
}

#[test]
fn form_1701_employer_row_notice_covers_content_without_a_name_and_names_the_owner() {
    setup();
    let opened = open("1701", 0);
    let taxpayer_name = "frm1701:txtPg2IShed1a_1TPName";
    let compensation = fill(
        "1701",
        &opened["draft"],
        json!({
            "frm1701:rdoPg1I7ATC_II013": "true",
            "frm1701:chkPg2IShed1a_1Taxpayer": "true",
            "frm1701:txtPg2IShed1c_1CI": "1000",
            "frm1701:txtPg2IShed1c_1TW": "100",
        }),
    );
    assert_eq!(compensation["draft"]["employers"][0]["employer_name"], "");
    let closed = fill(
        "1701",
        &compensation["draft"],
        json!({"frm1701:rdoPg1I7ATC_II012": "true"}),
    );
    assert_eq!(
        closed["draft"]["employers"][0]["compensation_income"],
        serde_json::Value::Null
    );
    assert_eq!(
        closed["relock_notes"][taxpayer_name],
        json!(
            "Employer row 1 was cleared: Schedule 1 applies only to compensation income of the taxpayer."
        ),
        "a row with no name but typed amounts is still reported, in the taxpayer's words"
    );
}

#[test]
fn form_1701_spouse_item27_foreign_and_schedule5_are_gated() {
    setup();
    let opened = open("1701", 0);
    let spouse_name = "frm1701:txtPg2IShed1a_1SName";
    let item27 = "frm1701:txtPg3IShed3_27Desc";
    let foreign = "frm1701:txtPg1I14ForeignTaxNumber";
    let sched5 = "frm1701:txtPg3IShed5_1Desc";

    for (key, value) in [
        (spouse_name, json!("SPOUSE EMPLOYER")),
        (item27, json!("OTHER EIGHT PERCENT")),
        (foreign, json!("FTN-1")),
        (sched5, json!("ITEMIZED COST")),
    ] {
        let refused = fill("1701", &opened["draft"], json!({ key: value }));
        assert!(
            refused["rejected"].get(key).is_some(),
            "{key} closed: {:?}",
            refused["rejected"]
        );
    }

    let compensation_without_owner = fill(
        "1701",
        &opened["draft"],
        json!({"frm1701:rdoPg2I4ATC_II011": "true"}),
    );
    let unowned = fill(
        "1701",
        &compensation_without_owner["draft"],
        json!({ spouse_name: "SPOUSE EMPLOYER" }),
    );
    assert_eq!(
        unowned["rejected"][spouse_name],
        json!("Schedule 1 row 1 or 2 is marked for the taxpayer or the spouse.")
    );

    let taxpayer_key = "frm1701:txtPg2IShed1a_1TPName";
    assert_eq!(
        bir_core::forms::agent::gated_rows::lock_note(
            "1701",
            taxpayer_key,
            "The taxpayer's ATC is compensation income (ATC II011, II013 or II016)."
        ),
        Some("Schedule 1 is for compensation income of the taxpayer.")
    );

    let joint = fill(
        "1701",
        &opened["draft"],
        json!({
            "frm1701:rdoPg1I16CivilStatusM": "true",
            "frm1701:rdoPg1I17SpouseIncomeYes": "true",
            "frm1701:rdoPg1I18FilingStatusJ": "true",
            "frm1701:rdoPg2I4ATC_II011": "true",
            "frm1701:chkPg2IShed1a_1Spouse": "true",
        }),
    );
    let named = fill(
        "1701",
        &joint["draft"],
        json!({ spouse_name: "SPOUSE EMPLOYER" }),
    );
    assert!(
        named["rejected"].get(spouse_name).is_none(),
        "joint spouse compensation opens the name: {:?}",
        named["rejected"]
    );
    assert_eq!(
        named["draft"]["employers"][0]["employer_name"],
        "SPOUSE EMPLOYER"
    );
    let separate = fill(
        "1701",
        &named["draft"],
        json!({"frm1701:rdoPg1I18FilingStatusS": "true"}),
    );
    assert_eq!(separate["draft"]["employers"][0]["employer_name"], "");
    assert_eq!(
        separate["relock_notes"][spouse_name],
        json!(
            "Employer row 1 was cleared: Schedule 1 applies only to compensation income on a joint return."
        )
    );

    let eight = fill(
        "1701",
        &opened["draft"],
        json!({"frm1701:rdoPg1I7ATC_II015": "true"}),
    );
    let described = fill(
        "1701",
        &eight["draft"],
        json!({ item27: "OTHER EIGHT PERCENT" }),
    );
    assert!(
        described["rejected"].get(item27).is_none(),
        "8% opens item 27's description: {:?}",
        described["rejected"]
    );
    assert_eq!(
        described["draft"]["computations"]["schedule_3_descriptions"]["27"],
        "OTHER EIGHT PERCENT"
    );
    let graduated = fill(
        "1701",
        &described["draft"],
        json!({"frm1701:rdoPg1I7ATC_II012": "true"}),
    );
    assert!(graduated["draft"]["computations"]["schedule_3_descriptions"]["27"].is_null());
    assert_eq!(
        graduated["relock_notes"][item27],
        json!("The Schedule 3 item 27 description was cleared: it applies only to the 8% rate.")
    );

    let foreign_yes = fill(
        "1701",
        &opened["draft"],
        json!({"frm1701:rdoPg1I13ForeignTaxCreditsYes": "true"}),
    );
    let numbered = fill("1701", &foreign_yes["draft"], json!({ foreign: "FTN-1" }));
    assert!(
        numbered["rejected"].get(foreign).is_none(),
        "foreign-tax Yes opens item 14: {:?}",
        numbered["rejected"]
    );
    assert_eq!(numbered["draft"]["foreign_tax_number"], "FTN-1");
    let foreign_no = fill(
        "1701",
        &numbered["draft"],
        json!({"frm1701:rdoPg1I13ForeignTaxCreditsNo": "true"}),
    );
    assert_eq!(foreign_no["draft"]["foreign_tax_number"], "");
    assert_eq!(
        foreign_no["relock_notes"][foreign],
        json!("The foreign tax number was cleared: Item 13 is not Yes.")
    );

    let itemized = fill(
        "1701",
        &opened["draft"],
        json!({
            "frm1701:rdoPg1I7ATC_II012": "true",
            "frm1701:rdoPg1I21AMethodDeductionI": "true",
        }),
    );
    let typed = fill(
        "1701",
        &itemized["draft"],
        json!({ sched5: "ITEMIZED COST" }),
    );
    assert!(
        typed["rejected"].get(sched5).is_none(),
        "graduated itemized opens Schedule 5: {:?}",
        typed["rejected"]
    );
    assert_eq!(
        typed["draft"]["computations"]["schedule_5_taxpayer"][0]["description"],
        "ITEMIZED COST"
    );
    let osd = fill(
        "1701",
        &typed["draft"],
        json!({"frm1701:rdoPg1I21AMethodDeductionO": "true"}),
    );
    assert_eq!(
        osd["draft"]["computations"]["schedule_5_taxpayer"][0]["description"],
        ""
    );
    assert_eq!(
        osd["relock_notes"][sched5],
        json!(
            "Schedule 5 row 1 was cleared: it applies only to graduated rates with itemized deductions."
        )
    );
}

#[test]
fn form_1706_property_class_other_detail_is_gated() {
    setup();
    let detail = "frm1706:j_id391:_7";
    let group = "frm1706:j_id391";
    let opened = open("1706", 1);

    let refused = fill("1706", &opened["draft"], json!({ detail: "OTHER CLASS" }));
    assert_eq!(
        refused["rejected"][detail],
        json!("Item 15 classification is Others.")
    );

    let other = fill(
        "1706",
        &opened["draft"],
        json!({ group: "8", detail: "OTHER CLASS" }),
    );
    assert!(
        other["rejected"].get(detail).is_none(),
        "Others opens the detail: {:?}",
        other["rejected"]
    );
    assert_eq!(other["draft"]["property_class_other"], "OTHER CLASS");

    let residential = fill("1706", &other["draft"], json!({ group: "1" }));
    assert_eq!(residential["draft"]["property_class_other"], "");
    assert_eq!(
        residential["relock_notes"][detail],
        json!("The property-class detail was cleared: Item 15 is not Others.")
    );
}

#[test]
fn form_1701a_joint_rate_and_foreign_boxes_are_gated() {
    setup();
    let opened = open("1701A", 0);
    let second = "frm1701A:txt23B";
    let graduated_amount = "frm1701A:txt36A";
    let eight_amount = "frm1701A:txt47A";
    let foreign = "frm1701A:txtForeignTaxNumber";

    for key in [second, graduated_amount, eight_amount, foreign] {
        let refused = fill("1701A", &opened["draft"], json!({ key: "100" }));
        assert!(
            refused["rejected"].get(key).is_some(),
            "{key} closed: {:?}",
            refused["rejected"]
        );
    }

    let joint = fill(
        "1701A",
        &opened["draft"],
        json!({
            "frm1701A:optCivilStatus_2": "true",
            "frm1701A:optSpouseIncome_1": "true",
            "frm1701A:optFilingStatus_1": "true",
        }),
    );
    let typed_second = fill("1701A", &joint["draft"], json!({ second: "100" }));
    assert!(
        typed_second["rejected"].get(second).is_none(),
        "joint filing opens column B: {:?}",
        typed_second["rejected"]
    );
    let separate = fill(
        "1701A",
        &typed_second["draft"],
        json!({"frm1701A:optFilingStatus_2": "true"}),
    );
    assert_eq!(
        separate["draft"]["spouse_column"]["second_installment"],
        0.0
    );
    assert_eq!(
        separate["relock_notes"][second],
        json!("Column B was cleared: it applies only to a joint return.")
    );

    let graduated = fill(
        "1701A",
        &opened["draft"],
        json!({
            "frm1701A:optTaxType_1": "true",
            "frm1701A:optATC_1": "true",
        }),
    );
    let typed_graduated = fill(
        "1701A",
        &graduated["draft"],
        json!({ graduated_amount: "100" }),
    );
    assert!(
        typed_graduated["rejected"].get(graduated_amount).is_none(),
        "graduated opens Part IV-A: {:?}",
        typed_graduated["rejected"]
    );

    let eight = fill(
        "1701A",
        &typed_graduated["draft"],
        json!({"frm1701A:optATC_3": "true"}),
    );
    assert_eq!(eight["draft"]["taxpayer"]["sales"], 0.0);
    assert_eq!(
        eight["relock_notes"][graduated_amount],
        json!("This schedule was cleared: it applies only to graduated rates.")
    );
    let typed_eight = fill("1701A", &eight["draft"], json!({ eight_amount: "100" }));
    assert!(
        typed_eight["rejected"].get(eight_amount).is_none(),
        "8% opens Part IV-B: {:?}",
        typed_eight["rejected"]
    );

    let foreign_yes = fill(
        "1701A",
        &opened["draft"],
        json!({"frm1701A:optForeignTaxCredits_1": "true"}),
    );
    let numbered = fill("1701A", &foreign_yes["draft"], json!({ foreign: "FTN-1" }));
    assert!(
        numbered["rejected"].get(foreign).is_none(),
        "foreign-tax Yes opens item 14: {:?}",
        numbered["rejected"]
    );
    let foreign_no = fill(
        "1701A",
        &numbered["draft"],
        json!({"frm1701A:optForeignTaxCredits_2": "true"}),
    );
    assert_eq!(foreign_no["draft"]["foreign_tax_number"], "");
    assert_eq!(
        foreign_no["relock_notes"][foreign],
        json!("The foreign tax number was cleared: Item 13 is not Yes.")
    );
}

#[test]
fn form_1701a_zeroing_an_open_column_box_is_not_a_shut_column_clearing() {
    setup();
    let amount = "frm1701A:txt36A";
    let spouse_amount = "frm1701A:txt36B";
    let opened = open("1701A", 0);
    let graduated = fill(
        "1701A",
        &opened["draft"],
        json!({
            "frm1701A:optTaxType_1": "true",
            "frm1701A:optATC_1": "true",
        }),
    );
    assert_eq!(
        graduated["relocks"][amount],
        Value::Null,
        "graduated column A is open"
    );
    assert!(
        graduated["relocks"][spouse_amount].is_string(),
        "column B is shut without a joint return"
    );
    let typed = fill("1701A", &graduated["draft"], json!({ amount: "100" }));
    assert_eq!(typed["draft"]["taxpayer"]["sales"], 100.0);
    let zeroed = fill("1701A", &typed["draft"], json!({ amount: "0" }));
    assert_eq!(zeroed["draft"]["taxpayer"]["sales"], 0.0);
    let cleared = "This schedule was cleared: it applies only to graduated rates.";
    assert_ne!(
        zeroed["relock_notes"][amount],
        json!(cleared),
        "zeroing the open box is not the shut column's clearing"
    );
    assert_ne!(
        zeroed["relock_notes"][spouse_amount],
        json!(cleared),
        "nothing in the shut column was typed or cleared"
    );
    save("1701A", &zeroed["draft"]);
    assert_eq!(
        raw_count(
            "SELECT count(*) FROM settings WHERE key LIKE 'notice_pending:1701a_graduated_schedule:%'"
        ),
        0,
        "the assistant/save path records no false pending notice"
    );
}

#[test]
fn form_1701ms_column_a_boxes_are_gated() {
    setup();
    let opened = open("1701MS", 0);
    let gross = "frm1701MS:txtGrossa";
    let sales = "frm1701MS:txtSalesRevenueNo5a";
    let cost = "frm1701MS:txtCostofSalesNo8a";
    let relief = "frm1701MS:txtTaxpayerNo13a";
    let relief_from = "frm1701MS:txtTaxpayerNo16a";
    let relief_to = "frm1701MS:txtTaxpayerNo16a1";
    let nolco = "frm1701MS:txtNetOperatingLossNo10a";
    let eight = "frm1701MS:txtSalesRevenuesFeesANo19a";
    let previous = "frm1701MS:txtTaxPaidPreviouslyFiledNo6a";

    for key in [
        gross,
        sales,
        cost,
        relief,
        relief_from,
        relief_to,
        nolco,
        eight,
        previous,
    ] {
        let refused = fill("1701MS", &opened["draft"], json!({ key: "100" }));
        assert!(
            refused["rejected"].get(key).is_some(),
            "{key} closed: {:?}",
            refused["rejected"]
        );
    }

    let graduated_business = fill(
        "1701MS",
        &opened["draft"],
        json!({
            "frm1701MS:txtTaxpayerNo11a": "true",
            "frm1701MS:txtTaxpayerNo12b": "true",
        }),
    );
    let typed_sales = fill(
        "1701MS",
        &graduated_business["draft"],
        json!({ sales: "100" }),
    );
    assert!(
        typed_sales["rejected"].get(sales).is_none(),
        "business graduated opens Schedule B1: {:?}",
        typed_sales["rejected"]
    );

    let itemized = fill(
        "1701MS",
        &typed_sales["draft"],
        json!({"frm1701MS:txtTaxpayerNo17a": "true"}),
    );
    let typed_cost = fill(
        "1701MS",
        &itemized["draft"],
        json!({ cost: "100", nolco: "25" }),
    );
    for key in [cost, nolco] {
        assert!(
            typed_cost["rejected"].get(key).is_none(),
            "itemized opens {key}: {:?}",
            typed_cost["rejected"]
        );
    }
    assert_eq!(typed_cost["draft"]["taxpayer"]["nolco"], 25.0);

    let mixed = fill(
        "1701MS",
        &opened["draft"],
        json!({"frm1701MS:txtTaxpayerNo11b": "true"}),
    );
    let typed_gross = fill("1701MS", &mixed["draft"], json!({ gross: "100" }));
    assert!(
        typed_gross["rejected"].get(gross).is_none(),
        "mixed income opens Schedule A: {:?}",
        typed_gross["rejected"]
    );

    let exempt = fill(
        "1701MS",
        &opened["draft"],
        json!({"frm1701MS:txtTaxpayerNo12d": "true"}),
    );
    let typed_relief = fill(
        "1701MS",
        &exempt["draft"],
        json!({ relief: "100", relief_from: "01/01/2026", relief_to: "12/31/2026" }),
    );
    for key in [relief, relief_from, relief_to] {
        assert!(
            typed_relief["rejected"].get(key).is_none(),
            "exempt opens {key}: {:?}",
            typed_relief["rejected"]
        );
    }

    let eight_rate = fill(
        "1701MS",
        &opened["draft"],
        json!({
            "frm1701MS:txtTaxpayerNo11a": "true",
            "frm1701MS:txtTaxpayerNo12c": "true",
        }),
    );
    let typed_eight = fill("1701MS", &eight_rate["draft"], json!({ eight: "100" }));
    assert!(
        typed_eight["rejected"].get(eight).is_none(),
        "8% opens Schedule B2: {:?}",
        typed_eight["rejected"]
    );

    let amended = fill(
        "1701MS",
        &opened["draft"],
        json!({"frm1701MS:txtAmendedYesNo2": "true"}),
    );
    let typed_previous = fill("1701MS", &amended["draft"], json!({ previous: "100" }));
    assert!(
        typed_previous["rejected"].get(previous).is_none(),
        "amended opens the prior payment: {:?}",
        typed_previous["rejected"]
    );
}

#[test]
fn form_1701ms_special_rate_business_keeps_cost_of_sales() {
    setup();
    let cost = "frm1701MS:txtCostofSalesNo8a";
    let sales = "frm1701MS:txtSalesRevenueNo5a";
    let opened = open("1701MS", 0);
    let joint = fill(
        "1701MS",
        &opened["draft"],
        json!({
            "frm1701MS:civilStatus": "Married",
            "frm1701MS:txtIfMarriedJointlyNo5": "true",
        }),
    );
    let special = fill(
        "1701MS",
        &joint["draft"],
        json!({
            "frm1701MS:txtTaxpayerNo11a": "true",
            "frm1701MS:txtTaxpayerNo12e": "true",
            "frm1701MS:txtTaxpayerNo11a1": "true",
            "frm1701MS:txtTaxpayerNo12d1": "true",
        }),
    );
    assert_eq!(special["draft"]["taxpayer"]["tax_option"], "special");
    assert_eq!(special["draft"]["spouse"]["tax_option"], "exempt");
    // BIR-Form1701MS.hta incomeIsSubjectToTP L10287-10288 (spouse L10539)
    // ticks Itemized before disabling Item 17, so the payload and print must
    // keep that tick even though the filer cannot change the locked radio.
    for (column, yes, no) in [
        (
            "taxpayer",
            "frm1701MS:txtTaxpayerNo17a",
            "frm1701MS:txtTaxpayerNo17b",
        ),
        (
            "spouse",
            "frm1701MS:txtSpouseNo17a",
            "frm1701MS:txtSpouseNo17b",
        ),
    ] {
        assert_eq!(
            special["draft"][column]["deduction"], "itemized",
            "{column}"
        );
        assert_eq!(
            payload_map("1701MS", &special["draft"])[yes],
            "true",
            "{yes}"
        );
        assert_eq!(
            payload_map("1701MS", &special["draft"])[no],
            "false",
            "{no}"
        );
        assert_eq!(
            printed_map("1701MS", &special["draft"])[yes],
            "true",
            "print {yes}"
        );
        assert_eq!(
            printed_map("1701MS", &special["draft"])[no],
            "false",
            "print {no}"
        );
    }
    let with_sales = fill("1701MS", &special["draft"], json!({ sales: "1000" }));
    let typed = fill("1701MS", &with_sales["draft"], json!({ cost: "400" }));
    assert!(
        typed["rejected"].get(cost).is_none(),
        "special-rate business income opens cost of sales: {:?}",
        typed["rejected"]
    );
    assert_eq!(typed["draft"]["taxpayer"]["cost_of_sales"], 400.0);
    assert_eq!(typed["draft"]["taxpayer"]["gross_income"], 600.0);
}

#[test]
fn form_1702rt_mcit_and_prior_payment_boxes_are_gated() {
    setup();
    let opened = open("1702RT", 0);
    let item45 = "frm1702RT:txtPg2Pt4I45IncomeTaxPaymentUnderMCIT";
    let item51 = "frm1702RT:txtPg2Pt4I51TaxPaidInReturn";
    let row_year = "frm1702RT:txtPg4Sc4I1C1";

    // The demo corporation is old enough that MCIT is its opening ATC;
    // a recent incorporation date closes the MCIT fields first.
    let regular_start = fill(
        "1702RT",
        &opened["draft"],
        json!({"frm1702RT:txtPg1Pt1I10": "01/02/2024"}),
    );
    for (key, value) in [
        (item45, json!("100")),
        (item51, json!("100")),
        (row_year, json!("2025")),
    ] {
        let refused = fill("1702RT", &regular_start["draft"], json!({ key: value }));
        assert!(
            refused["rejected"].get(key).is_some(),
            "{key} closed: {:?}",
            refused["rejected"]
        );
    }

    let mcit = fill(
        "1702RT",
        &regular_start["draft"],
        json!({"frm1702RT:txtPg1Pt1I10": "01/02/2020"}),
    );
    let typed45 = fill("1702RT", &mcit["draft"], json!({ item45: "100" }));
    assert!(
        typed45["rejected"].get(item45).is_none(),
        "MCIT opens item 45: {:?}",
        typed45["rejected"]
    );
    let typed_row = fill("1702RT", &typed45["draft"], json!({ row_year: "2025" }));
    assert!(
        typed_row["rejected"].get(row_year).is_none(),
        "MCIT opens Schedule 4: {:?}",
        typed_row["rejected"]
    );
    let regular = fill(
        "1702RT",
        &typed_row["draft"],
        json!({"frm1702RT:txtPg1Pt1I10": "01/02/2024"}),
    );
    assert_eq!(regular["draft"]["schedule_4"]["rows"][0]["year"], "");
    assert_eq!(
        regular["relock_notes"][row_year],
        json!("Schedule 4 row 1 was cleared: MCIT does not apply.")
    );

    let amended = fill(
        "1702RT",
        &opened["draft"],
        json!({"frm1702RT:rdoPg1I3AmmendYes": "true"}),
    );
    let typed51 = fill("1702RT", &amended["draft"], json!({ item51: "100" }));
    assert!(
        typed51["rejected"].get(item51).is_none(),
        "amended opens item 51: {:?}",
        typed51["rejected"]
    );
    let unamended = fill(
        "1702RT",
        &typed51["draft"],
        json!({"frm1702RT:rdoPg1I3AmmendNo": "true"}),
    );
    assert_eq!(
        unamended["draft"]["part_iv"]["tax_credits"]["item_51_tax_paid_on_previous_return"],
        0
    );
    assert_eq!(
        unamended["relock_notes"][item51],
        json!("Item 51 was cleared: this is not an amended return.")
    );
}

#[test]
fn form_1702mx_item27_and_schedule9_are_gated() {
    setup();
    let opened = open("1702MX", 0);
    let item27 = "frm1702MX:txtPg2Sc3It27A";
    let row_year = "frm1702MX:txtPg7Sc9I1";

    for (key, value) in [(item27, json!("100")), (row_year, json!("2025"))] {
        let refused = fill("1702MX", &opened["draft"], json!({ key: value }));
        assert!(
            refused["rejected"].get(key).is_some(),
            "{key} closed: {:?}",
            refused["rejected"]
        );
    }

    let amended = fill(
        "1702MX",
        &opened["draft"],
        json!({"frm1702MX:rdoPg1I3AmendedYes": "true"}),
    );
    let typed27 = fill("1702MX", &amended["draft"], json!({ item27: "100" }));
    assert!(
        typed27["rejected"].get(item27).is_none(),
        "amended opens Schedule 3 item 27: {:?}",
        typed27["rejected"]
    );
    let unamended = fill(
        "1702MX",
        &typed27["draft"],
        json!({"frm1702MX:rdoPg1I3AmendedNo": "true"}),
    );
    assert_eq!(
        unamended["draft"]["schedule_3"]["items_20_to_33"][7]["exempt"]["amount"],
        100
    );
    assert_eq!(
        unamended["relock_notes"][item27],
        json!("Schedule 3 item 27 is for an amended return."),
        "a kept value gets the lock note, never a clearing announcement"
    );
    assert_eq!(payload_map("1702MX", &unamended["draft"])[item27], "100");
    assert_eq!(printed_map("1702MX", &unamended["draft"])[item27], "100");

    // Item 5's MCIT box is derived: the four-year incorporation rule is
    // what opens Schedule 9.
    let mcit = fill(
        "1702MX",
        &opened["draft"],
        json!({"frm1702MX:txtPg1Pt1I8": "01/01/2020"}),
    );
    let typed_row = fill("1702MX", &mcit["draft"], json!({ row_year: "2025" }));
    assert!(
        typed_row["rejected"].get(row_year).is_none(),
        "MCIT opens Schedule 9: {:?}",
        typed_row["rejected"]
    );
    let regular = fill(
        "1702MX",
        &typed_row["draft"],
        json!({"frm1702MX:txtPg1Pt1I8": "01/01/2024"}),
    );
    assert_eq!(regular["draft"]["schedule_9"]["rows"][0]["year"], "");
    assert_eq!(
        regular["relock_notes"][row_year],
        json!("Schedule 9 row 1 was cleared: MCIT does not apply.")
    );
}

#[test]
fn blanking_an_earlier_1702mx_mcit_row_keeps_the_notice_on_the_right_stable_line() {
    setup();
    let opened = open("1702MX", 0);
    let row1 = "frm1702MX:txtPg7Sc9I1";
    let row2 = "frm1702MX:txtPg7Sc9I2";
    let date = "frm1702MX:txtPg1Pt1I8";

    let mcit = fill("1702MX", &opened["draft"], json!({ date: "01/01/2020" }));
    let typed1 = fill("1702MX", &mcit["draft"], json!({ row1: "2024" }));
    let typed2 = fill("1702MX", &typed1["draft"], json!({ row2: "2025" }));
    assert_eq!(typed2["draft"]["schedule_9"]["rows"][0]["year"], "2024");
    assert_eq!(typed2["draft"]["schedule_9"]["rows"][1]["year"], "2025");

    let deleted = fill("1702MX", &typed2["draft"], json!({ row1: "" }));
    assert_eq!(deleted["draft"]["schedule_9"]["rows"][0]["year"], "");
    assert_eq!(
        deleted["draft"]["schedule_9"]["rows"][1]["year"], "2025",
        "these printed lines are fixed slots; blanking line 1 does not move line 2"
    );

    let closed = fill("1702MX", &deleted["draft"], json!({ date: "01/01/2024" }));
    assert_eq!(closed["draft"]["schedule_9"]["rows"][1]["year"], "");
    assert_eq!(
        closed["relock_notes"][row2],
        json!("Schedule 9 row 2 was cleared: MCIT does not apply.")
    );
    assert_eq!(
        closed["relock_notes"][row1],
        json!("Schedule 9 applies only when MCIT applies."),
        "the blanked first line must not take the second line's notice"
    );
    let clearances = bir_core::forms::agent::gated_rows::clearances(
        AgentFormKind::from_code("1702MX").unwrap(),
        &deleted["draft"],
        &closed["draft"],
    );
    assert_eq!(
        clearances
            .iter()
            .map(|clearance| clearance.gate.as_str())
            .collect::<Vec<_>>(),
        vec!["1702mx_schedule9_mcit:mcit-line-2"],
        "{clearances:?}"
    );

    // The same row key carries the open migration's pending note: once the
    // page records it seen, reopening does not offer it again. Rewrite the
    // stored bytes so this is the legacy-row case, not a fill the page has
    // already reported inline.
    let saved = save("1702MX", &typed2["draft"]);
    let id = saved["id"].as_i64().expect("1702MX draft id");
    let mut legacy = saved["draft"].clone();
    legacy["incorporation_date"] = json!("01/01/2024");
    let bytes = serde_json::to_string(&legacy).expect("legacy 1702MX json");
    raw_exec(
        "UPDATE form_drafts SET data_json = ?1 WHERE id = ?2",
        &[&bytes, &id.to_string()],
    );
    let migrated = open("1702MX", 0);
    assert_eq!(migrated["draft"]["schedule_9"]["rows"][1]["year"], "");
    assert!(
        note_texts(&migrated)
            .iter()
            .any(|text| text.contains("Schedule 9 row 2 was cleared")),
        "migration notes: {:?}",
        migrated["notes"]
    );
    let recorded = notes_seen(&note_keys(&migrated));
    assert!(
        recorded
            .iter()
            .any(|key| key.contains(":1702mx_schedule9_mcit:mcit-line-2:")),
        "row-keyed seen keys: {recorded:?}"
    );
    let reopened = open("1702MX", 0);
    assert!(
        !note_texts(&reopened)
            .iter()
            .any(|text| text.contains("Schedule 9 row 2 was cleared")),
        "seen row-keyed note repeated: {:?}",
        reopened["notes"]
    );
}

const EXEMPT_SALES: &str = "frm2550qv2024:exemptSales";
const EXEMPT_SALES_COPY: &str = "frm2550qv2024:sched2VatExemptSale";
/// Schedule 2's typed amounts: for the exempt sales alone, and for no one sale.
const EXEMPT_INPUT_TAX: [&str; 2] = [
    "frm2550qv2024:sched2InputTaxDirect",
    "frm2550qv2024:sched2AmountInputTax",
];
const EXEMPT_INPUT_TAX_LOCK: &str = "opens with an amount in Item 33, Exempt Sales.";
const EXEMPT_INPUT_TAX_NOTE: &str = "Opens with an amount in Item 33, Exempt Sales.";
const EXEMPT_INPUT_TAX_CLEARED: &str =
    "The input tax typed in Schedule 2 was cleared: Item 33, Exempt Sales, has no amount.";

/// A 2550Q with exempt sales of 8,888.00 in all sales of 108,888.00, and input
/// taxes of 5.00 and 1,111.00 in Schedule 2, all typed at once.
fn with_exempt_input_tax() -> Value {
    let [direct, shared] = EXEMPT_INPUT_TAX;
    let typed = fill(
        "2550Q",
        &open("2550Q", 1)["draft"],
        json!({
            direct: "5",
            shared: "1111",
            "frm2550qv2024:vatableSales": "100000",
            EXEMPT_SALES: "8888",
        }),
    );
    assert_eq!(typed["rejected"], json!({}), "Item 33 is written first");
    typed
}

/// Schedule 2's VAT Exempt Sale is Item 33 again, as its Total Sales is Item
/// 34: it follows what is typed there and takes nothing itself.
#[test]
fn schedule_2_of_2550q_shows_item_33_in_a_locked_box() {
    setup();
    let opened = open("2550Q", 1);
    let total = "frm2550qv2024:sched2TotalSales";
    assert_eq!(opened["locks"][EXEMPT_SALES_COPY], opened["locks"][total]);
    assert_eq!(
        opened["lock_notes"][EXEMPT_SALES_COPY],
        "Computed by the form."
    );
    assert_eq!(opened["locks"][EXEMPT_SALES], Value::Null);

    let typed = with_exempt_input_tax();
    assert_eq!(typed["values"][EXEMPT_SALES_COPY], "8,888.00");
    assert_eq!(typed["values"][total], "108,888.00");
    let refused = fill(
        "2550Q",
        &typed["draft"],
        json!({ EXEMPT_SALES_COPY: "7000" }),
    );
    assert!(refused["rejected"][EXEMPT_SALES_COPY].is_string());
    assert!(as_needed::draft_same(&refused["draft"], &typed["draft"]));
    let mut draft = typed["draft"].clone();
    agent::fill(
        kind_of("2550Q").unwrap(),
        &mut draft,
        EXEMPT_SALES_COPY,
        &json!("7000"),
        None,
    )
    .expect_err("the assistant types Item 33 at Item 33");

    let moved = fill("2550Q", &typed["draft"], json!({ EXEMPT_SALES: "7000" }));
    assert_eq!(moved["values"][EXEMPT_SALES_COPY], "7,000.00");
    assert_eq!(
        payload_map("2550Q", &moved["draft"])[EXEMPT_SALES_COPY],
        "7,000.00"
    );
}

#[test]
fn the_input_taxes_of_2550q_schedule_2_open_with_item_33() {
    setup();
    let opened = open("2550Q", 1);
    let said_always = |page: &Value, key: &str| {
        let keys = page["notes_always"].as_array().expect("keys");
        keys.contains(&json!(key))
    };
    for key in EXEMPT_INPUT_TAX {
        assert_eq!(opened["lock_notes"][key], EXEMPT_INPUT_TAX_NOTE, "{key}");
        assert!(said_always(&opened, key), "{key} reads 0.00");
        let refused = fill("2550Q", &opened["draft"], json!({ key: "1111" }));
        assert_eq!(refused["rejected"][key], EXEMPT_INPUT_TAX_LOCK, "{key}");
        assert!(
            as_needed::draft_same(&refused["draft"], &opened["draft"]),
            "{key}"
        );
        let zero = fill("2550Q", &opened["draft"], json!({ key: "0" }));
        assert_eq!(zero["rejected"], json!({}), "{key}: nothing to clear");
        let refusal = agent::fill(
            kind_of("2550Q").unwrap(),
            &mut opened["draft"].clone(),
            key,
            &json!("1111"),
            None,
        )
        .expect_err("shut for the assistant too");
        assert!(refusal.ends_with(EXEMPT_INPUT_TAX_LOCK), "{refusal}");
    }
    for nothing in ["0", "-8888"] {
        let still = fill("2550Q", &opened["draft"], json!({ EXEMPT_SALES: nothing }));
        for key in EXEMPT_INPUT_TAX {
            assert_eq!(still["relocks"][key], EXEMPT_INPUT_TAX_LOCK, "{nothing}");
        }
    }

    let typed = with_exempt_input_tax();
    for key in EXEMPT_INPUT_TAX {
        assert_eq!(typed["relocks"][key], Value::Null, "{key} is open");
        assert!(!said_always(&typed, key), "{key}");
    }
    let shown = |key: &str| typed["values"][format!("frm2550qv2024:{key}")].clone();
    assert_eq!(shown("sched2TotalRatable"), "90.69");
    assert_eq!(shown("sched2TotalAttr"), "95.69");
}

/// What was typed for the exempt sales goes with Item 33, and the page says so
/// once. Another amount there keeps it.
#[test]
fn emptying_item_33_of_2550q_clears_the_input_taxes_of_schedule_2() {
    setup();
    let typed = with_exempt_input_tax();
    let [direct, shared] = EXEMPT_INPUT_TAX;
    let less = fill("2550Q", &typed["draft"], json!({ EXEMPT_SALES: "0.01" }));
    assert_eq!(less["values"][direct], "5.00");
    assert_eq!(less["values"][shared], "1,111.00");

    let stored = save("2550Q", &typed["draft"]);
    let cleared = fill("2550Q", &stored["draft"], json!({ EXEMPT_SALES: "0" }));
    assert_eq!(cleared["rejected"], json!({}));
    let filed = payload_map("2550Q", &cleared["draft"]);
    for key in EXEMPT_INPUT_TAX {
        assert_eq!(cleared["values"][key], "0.00", "{key}");
        assert_eq!(filed[key], "0.00", "{key}");
        assert_eq!(
            cleared["relock_notes"][key], EXEMPT_INPUT_TAX_CLEARED,
            "{key}"
        );
    }
    assert_eq!(filed["frm2550qv2024:sched2TotalAttr"], "0.00");

    let next = fill(
        "2550Q",
        &cleared["draft"],
        json!({ "frm2550qv2024:vatableSales": "90000" }),
    );
    assert_eq!(next["relock_notes"][shared], EXEMPT_INPUT_TAX_NOTE);
    save("2550Q", &cleared["draft"]);
    let reopened = open("2550Q", 1);
    assert_eq!(reopened["values"][shared], "0.00");
    assert!(!note_texts(&reopened).contains(&EXEMPT_INPUT_TAX_CLEARED.to_string()));
}

/// BIR's own page only greys the two boxes, so a return may hold amounts there
/// that count in its tax while Item 33 has none. It opens as it was, and both
/// boxes stay open until the filer has emptied them.
#[test]
fn a_2550q_stored_with_input_taxes_and_no_item_33_opens_as_it_was() {
    setup();
    let kind = kind_of("2550Q").unwrap();
    let [direct, shared] = EXEMPT_INPUT_TAX;
    let saved = save("2550Q", &open("2550Q", 1)["draft"]);
    let mut held = saved["draft"].clone();
    held["schedule_2"]["input_tax_directly_attributable_to_exempt_sales"] = json!(5.0);
    held["schedule_2"]["input_tax_not_directly_attributable"] = json!(1111.0);
    agent::compute(kind, &mut held).unwrap();
    raw_exec(
        "UPDATE form_drafts SET data_json = ?1 WHERE id = ?2",
        &[&held.to_string(), &stored_id(&saved).to_string()],
    );

    let opened = open("2550Q", 1);
    assert_eq!(
        payload_map("2550Q", &opened["draft"]),
        payload_map("2550Q", &held)
    );
    assert_eq!(opened["values"][direct], "5.00");
    assert_eq!(opened["values"][shared], "1,111.00");
    assert_eq!(opened["values"]["frm2550qv2024:sched2TotalAttr"], "5.00");
    assert!(!note_texts(&opened).contains(&EXEMPT_INPUT_TAX_CLEARED.to_string()));
    for key in EXEMPT_INPUT_TAX {
        assert_eq!(opened["locks"][key], Value::Null, "{key} is open");
    }

    let corrected = fill("2550Q", &opened["draft"], json!({ direct: "3" }));
    assert_eq!(corrected["rejected"], json!({}));
    assert_eq!(corrected["values"][direct], "3.00");
    let one = fill("2550Q", &corrected["draft"], json!({ direct: "0" }));
    for key in EXEMPT_INPUT_TAX {
        assert_eq!(one["relocks"][key], Value::Null, "{key}: 1,111.00 is left");
    }
    let none = fill("2550Q", &one["draft"], json!({ shared: "0" }));
    for key in EXEMPT_INPUT_TAX {
        assert_eq!(none["relocks"][key], EXEMPT_INPUT_TAX_LOCK, "{key}");
        assert_eq!(none["relock_notes"][key], EXEMPT_INPUT_TAX_NOTE, "{key}");
    }
}

/// A return that keeps the texts of its boxes beside their amounts passes Check
/// only while the two agree: a corrected Item 33 corrects its copy's text too.
#[test]
fn a_corrected_item_33_of_2550q_agrees_with_the_kept_texts() {
    setup();
    let [direct, shared] = EXEMPT_INPUT_TAX;
    let mut kept = with_exempt_input_tax()["draft"].clone();
    let texts = &mut kept["raw_editor_state"]["singleton_fields"];
    for (key, text) in [
        (EXEMPT_SALES, "8,888.00"),
        (EXEMPT_SALES_COPY, "8,888.00"),
        (direct, "5.00"),
        (shared, "1,111.00"),
    ] {
        texts[key] = json!({ "state": "text", "text": text });
    }
    let checked = |draft: &Value| validated("2550Q", draft)["errors"].to_string();
    assert!(!checked(&kept).contains("raw_editor"));
    for corrected in ["7000", "0"] {
        let filled = fill("2550Q", &kept, json!({ EXEMPT_SALES: corrected }));
        let errors = checked(&filled["draft"]);
        assert!(!errors.contains("raw_editor"), "{corrected}: {errors}");
    }
}
