use crate::dummy_profile;
use bir_core::crypto::{BIR_IAF_PASSPHRASE, compress_and_encrypt, decrypt_and_decompress};
use bir_core::forms::form_2550q::{
    Form2550QAdditionalItemRow, Form2550QAdvanceVatRow, Form2550QCapitalGoodRow,
    Form2550QCreditableVatRow, Form2550QDate, Form2550QDraft, Form2550QTaxpayerClassification,
};
use bir_core::forms::queueable::QueueableForm;
use sha2::{Digest, Sha256};

pub(crate) fn sample_2550q() -> Form2550QDraft {
    let mut draft =
        Form2550QDraft::new_from_profile(&dummy_profile("2550Q", "Corporation"), 2025, 1);
    draft.taxpayer_classification = Some(Form2550QTaxpayerClassification::Small);
    draft.part_iv.item_31a_vatable_sales = Some(1_250_000.0);
    draft.part_iv.item_32a_zero_rated_sales = Some(200_000.0);
    draft.part_iv.item_33a_exempt_sales = Some(50_000.0);
    draft.part_iv.item_44a_domestic_purchases = Some(400_000.0);
    // `saveEncryptedProfile` stamps the PC date; the steps pin it to this day.
    draft.date_filed = Form2550QDate::new(2025, 4, 25).ok();
    draft.recompute();
    draft
}

/// [`crate::check_sample`] for 2550Q, whose upload appends
/// `<dateFiled>yyyy/mm/dd</dateFiled>\n` after the layout's trailer.
fn check_sample_2550q(
    draft: &Form2550QDraft,
    stem: &str,
    plaintext: &str,
    official_encrypt_sha256: &str,
) {
    let (controls, date_filed) = plaintext
        .split_once("<dateFiled>")
        .expect("2550Q upload appends <dateFiled>");
    let date = date_filed
        .strip_suffix("</dateFiled>\n")
        .expect("<dateFiled> closes the upload");
    assert_eq!(date.len(), 10, "dateFiled is yyyy/mm/dd");
    let layout = draft.official_layout().expect("official layout");
    let fields = bir_core::official_xml::read(&layout, controls)
        .expect("sample follows the official layout");
    assert!(!fields.is_empty());

    let encrypted = compress_and_encrypt(plaintext.as_bytes(), BIR_IAF_PASSPHRASE)
        .expect("sample payload must encrypt");
    let decrypted =
        decrypt_and_decompress(&encrypted, BIR_IAF_PASSPHRASE).expect("sample must decrypt");
    assert_eq!(
        decrypted,
        plaintext.as_bytes(),
        "encryption must round-trip"
    );

    let dir = crate::samples_dir();
    let plain_path = dir.join(format!("{stem}.plain.xml"));
    let iaf_path = dir.join(format!("{stem}.iaf.xml"));
    let updating = std::env::var_os("UPDATE_SAMPLE_PAYLOADS").is_some();
    if updating {
        std::fs::write(&plain_path, plaintext).unwrap();
        std::fs::write(&iaf_path, &encrypted).unwrap();
    }
    let official_path = dir.join(format!("{stem}.official.xml"));
    let official = std::fs::read_to_string(&official_path)
        .unwrap_or_else(|e| panic!("missing {}: {e}", official_path.display()));
    assert_eq!(
        plaintext, official,
        "{stem}: our plaintext differs from the official upload (saveEncryptedProfile) output"
    );
    let digest: String = Sha256::digest(&encrypted)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    assert_eq!(
        digest, official_encrypt_sha256,
        "{stem}: compress_and_encrypt no longer matches the official Encrypt.exe output"
    );
    if updating {
        return;
    }
    assert_eq!(std::fs::read_to_string(&plain_path).unwrap(), plaintext);
    assert_eq!(std::fs::read(&iaf_path).unwrap(), encrypted);
}

#[test]
fn form_2550q_sample_payload_is_current() {
    let draft = sample_2550q();
    // The exact plaintext the generic queue worker uploads.
    let payload = draft
        .official_payload()
        .unwrap_or_else(|errors| panic!("dummy 2550Q must validate: {errors:?}"));
    check_sample_2550q(
        &draft,
        "2550Q-122025Q1",
        &payload,
        "bb3a8b4412d8dc50ae619bd3249f0d47de01418a4a46a358239fb51ee9dd8d3f",
    );
}

fn date(year: u16, month: u8, day: u8) -> Option<Form2550QDate> {
    Some(Form2550QDate::new(year, month, day).expect("valid date"))
}

/// The 2550Q sample with three rows in each of Schedules 1, 3 and 4, entered
/// through the official `addlistSched1/3/4` modals.
pub(crate) fn sample_2550q_schedules() -> Form2550QDraft {
    let mut draft = sample_2550q();
    let capital = |d, code: &str, what: &str, amount, tax, est, rec| Form2550QCapitalGoodRow {
        purchase_or_import_date: d,
        source_code: code.to_string(),
        description: what.to_string(),
        purchase_or_import_amount: Some(amount),
        input_tax: Some(tax),
        estimated_life_months: Some(est),
        recognized_life_months: Some(rec),
        ..Form2550QCapitalGoodRow::default()
    };
    draft.schedule_1 = vec![
        capital(
            date(2021, 1, 15),
            "D",
            "OFFICE BUILDING",
            1_000_000.0,
            120_000.0,
            60,
            60,
        ),
        capital(
            date(2020, 6, 30),
            "I",
            "FORKLIFT",
            500_000.0,
            60_000.0,
            48,
            48,
        ),
        capital(
            date(2019, 11, 2),
            "D",
            "GENERATOR SET",
            250_000.5,
            30_000.06,
            36,
            40,
        ),
    ];
    let creditable = |from, to, agent: &str, income, tax| Form2550QCreditableVatRow {
        period_from: from,
        period_to: to,
        withholding_agent_name: agent.to_string(),
        income_payment: Some(income),
        tax_withheld: Some(tax),
        ..Form2550QCreditableVatRow::default()
    };
    draft.schedule_3 = vec![
        creditable(
            date(2025, 1, 1),
            date(2025, 1, 31),
            "ABC GOVERNMENT AGENCY",
            100_000.0,
            5_000.0,
        ),
        creditable(
            date(2025, 2, 1),
            date(2025, 2, 28),
            "XYZ STATE COLLEGE",
            200_000.0,
            10_000.0,
        ),
        creditable(
            date(2025, 3, 1),
            date(2025, 3, 31),
            "DEPARTMENT OF EDUCATION",
            50_000.25,
            2_500.01,
        ),
    ];
    let advance = |from, to, miller: &str, receipt: &str, amount| Form2550QAdvanceVatRow {
        period_from: from,
        period_to: to,
        miller_name: miller.to_string(),
        taxpayer_name: "SAMPLE DUMMY TAXPAYER".to_string(),
        official_receipt_number: receipt.to_string(),
        amount_paid: Some(amount),
        ..Form2550QAdvanceVatRow::default()
    };
    draft.schedule_4 = vec![
        advance(
            date(2025, 1, 5),
            date(2025, 1, 20),
            "PRIME RICE MILL",
            "OR12345",
            15_000.0,
        ),
        advance(
            date(2025, 2, 3),
            date(2025, 2, 18),
            "GOLDEN GRAIN MILL",
            "OR22222",
            8_500.5,
        ),
        advance(
            date(2025, 3, 10),
            date(2025, 3, 25),
            "NORTH SUGAR MILL",
            "A1B2C3",
            1_200.75,
        ),
    ];
    draft
        .ensure_repeating_row_ids()
        .expect("rows get stable identities");
    draft.recompute();
    draft
}

#[test]
fn form_2550q_schedule_rows_sample_payload_is_current() {
    let draft = sample_2550q_schedules();
    let payload = draft
        .official_payload()
        .unwrap_or_else(|errors| panic!("2550Q with schedule rows must validate: {errors:?}"));
    check_sample_2550q(
        &draft,
        "2550Q-122025Q1-schedules",
        &payload,
        "6c689c3c28fe65e8ff0e973203ff62370a38cd2be8f1bda212f6d471883f0a14",
    );
}

/// The 2550Q sample with rows in the item 19, 42, 47 and 56 "(Add more...)"
/// popups, entered through the official `addTblSpecifyNo*` / `addColNo*` /
/// `saveAndCloseNo*` functions.
pub(crate) fn sample_2550q_specify() -> Form2550QDraft {
    let mut draft = sample_2550q();
    let rows = |rows: &[(&str, f64)]| {
        rows.iter()
            .map(|(description, amount)| Form2550QAdditionalItemRow {
                instance_id: None,
                description: (*description).to_string(),
                amount: Some(*amount),
            })
            .collect::<Vec<_>>()
    };
    draft.item_19_additional_rows = rows(&[
        ("REFUND APPLIED", 100.0),
        ("TAX CREDIT CERTIFICATE", 2_200.5),
        ("OTHER PAYMENT", 3.25),
    ]);
    draft.item_42_additional_rows = rows(&[("INPUT TAX A", 1_000.0), ("INPUT TAX B", 234.56)]);
    draft.item_47_additional_rows = rows(&[
        ("PURCHASE A", 5_000.0),
        ("PURCHASE B", 1_234.5),
        ("PURCHASE C", 10.05),
    ]);
    draft.item_56_additional_rows = rows(&[
        ("DEDUCTION A", 300.0),
        ("DEDUCTION B", 45.67),
        ("DEDUCTION C", 1_000.01),
    ]);
    draft
        .ensure_repeating_row_ids()
        .expect("rows get stable identities");
    draft.recompute();
    draft
}

#[test]
fn form_2550q_specify_popup_rows_sample_payload_is_current() {
    let draft = sample_2550q_specify();
    let payload = draft
        .official_payload()
        .unwrap_or_else(|errors| panic!("2550Q with popup rows must validate: {errors:?}"));
    check_sample_2550q(
        &draft,
        "2550Q-122025Q1-specify",
        &payload,
        "a3a4649262a958bbff252db21cbe92e6abe51f24e7521f3a204ef83bbe071498",
    );
}

/// Every sample draft above, for the agent-form probe (`agent_forms`).
pub(crate) fn agent_seeds() -> Vec<serde_json::Value> {
    vec![
        serde_json::to_value(sample_2550q()).expect("sample serializes"),
        serde_json::to_value(sample_2550q_schedules()).expect("sample serializes"),
        serde_json::to_value(sample_2550q_specify()).expect("sample serializes"),
    ]
}

/// Schedule 2 files Item 33 and Item 34 again, the two input taxes typed there
/// and what the official page works out of them: the exempt sales' share.
#[test]
fn form_2550q_schedule_2_files_the_share_of_the_exempt_sales() {
    use bir_core::forms::agent::{self, AgentFormKind};

    let mut own = sample_2550q();
    own.part_iv.item_31a_vatable_sales = Some(100_000.0);
    own.part_iv.item_32a_zero_rated_sales = Some(0.0);
    own.part_iv.item_33a_exempt_sales = Some(8_888.0);
    own.schedule_2
        .input_tax_directly_attributable_to_exempt_sales = Some(5.0);
    own.schedule_2.input_tax_not_directly_attributable = Some(1_111.0);
    own.recompute();
    let payload = own.official_payload().expect("a return with exempt sales");
    for (key, amount) in [
        ("sched2InputTaxDirect", "5.00"),
        ("sched2VatExemptSale", "8,888.00"),
        ("sched2AmountInputTax", "1,111.00"),
        ("sched2TotalSales", "108,888.00"),
        ("sched2TotalRatable", "90.69"),
        ("sched2TotalAttr", "95.69"),
    ] {
        let key = format!("frm2550qv2024:{key}");
        assert!(
            payload.contains(&format!("<div>{key}={amount}{key}=</div>")),
            "{key} files {amount}"
        );
    }

    // The same return typed box by box is the same file.
    let kind = AgentFormKind::from_code("2550Q").expect("2550Q kind");
    let mut typed = serde_json::to_value(sample_2550q()).expect("sample serializes");
    for (key, amount) in [
        ("vatableSales", "100,000.00"),
        ("zeroRatedSales", "0.00"),
        ("exemptSales", "8,888.00"),
        ("sched2InputTaxDirect", "5.00"),
        ("sched2AmountInputTax", "1,111.00"),
    ] {
        let key = format!("frm2550qv2024:{key}");
        agent::fill_as_user(kind, &mut typed, &key, &amount.into())
            .unwrap_or_else(|error| panic!("{key}: {error}"));
    }
    agent::compute(kind, &mut typed).expect("compute succeeds");
    let typed: Form2550QDraft = serde_json::from_value(typed).expect("a 2550Q draft");
    assert_eq!(typed.official_payload().expect("the same return"), payload);
}

#[test]
fn form_2550q_schedule_3_rows_0_and_1_are_writable_via_agent_fill() {
    use bir_core::forms::agent::{self, AgentFormKind};
    use std::collections::BTreeSet;

    let kind = AgentFormKind::from_code("2550Q").expect("2550Q kind");
    let def = kind.definition();
    let computed: BTreeSet<&str> = def
        .boxes
        .iter()
        .filter(|b| b.computed || b.layout_only)
        .map(|b| b.key.as_str())
        .collect();
    assert!(
        !computed.contains("txtTotalTaxWithHeld30") && !computed.contains("txtTotalTaxWithHeld31"),
        "Schedule 3 rows 0 and 1 tax withheld must be writable for form.fill"
    );

    let base = Form2550QDraft::new_from_profile(&dummy_profile("2550Q", "Corporation"), 2025, 1);
    let mut draft = serde_json::to_value(&base).expect("base serializes");
    for (k, v) in [
        ("txtTotalTaxWithHeld30", "5,000.00"),
        ("txtTotalTaxWithHeld31", "10,000.00"),
    ] {
        agent::fill_as_user(
            kind,
            &mut draft,
            k,
            &serde_json::Value::String(v.to_string()),
        )
        .unwrap_or_else(|e| panic!("fill_as_user failed for {k}={v:?}: {e}"));
    }
    agent::compute(kind, &mut draft).expect("compute succeeds");
    let map = agent::field_map(kind, &draft).expect("field map");
    assert_eq!(
        map.get("txtTotalTaxWithHeld30").map(String::as_str),
        Some("5,000.00")
    );
    assert_eq!(
        map.get("txtTotalTaxWithHeld31").map(String::as_str),
        Some("10,000.00")
    );
    assert_eq!(
        map.get("sched3TotalTax").map(String::as_str),
        Some("15,000.00")
    );
    assert_eq!(
        map.get("frm2550qv2024:creditableVat").map(String::as_str),
        Some("15,000.00")
    );
}

#[test]
fn form_2552_part_vi_num_shares_rows_2_to_5_are_writable_via_agent_fill() {
    use bir_core::forms::agent::{self, AgentFormKind};
    use bir_core::forms::form_2552::Form2552Draft;

    let kind = AgentFormKind::from_code("2552").expect("2552 kind");
    let base = Form2552Draft::new_from_profile(&dummy_profile("2552", "Corporation"), 2025, 3, 15);
    let mut draft = serde_json::to_value(&base).expect("2552 draft serializes");
    let edits = [
        ("frm2552:txtPg2Pt6NumShares2", "250.00"),
        ("frm2552:txtPg2Pt6NumShares3", "350.00"),
        ("frm2552:txtPg2Pt6NumShares4", "450.00"),
        ("frm2552:txtPg2Pt6NumShares5", "550.00"),
    ];
    for (k, v) in edits {
        agent::fill_as_user(
            kind,
            &mut draft,
            k,
            &serde_json::Value::String(v.to_string()),
        )
        .unwrap_or_else(|e| panic!("2552 Part VI {k} must be writable: {e}"));
    }
    let map = agent::field_map(kind, &draft).expect("field map");
    for (k, expected) in edits {
        assert_eq!(
            map.get(k).map(String::as_str),
            Some(expected),
            "mismatch for {k}"
        );
    }
}
