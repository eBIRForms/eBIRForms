use crate::dummy_profile;
use crate::sample_payloads::penalty_items::{self, Deadline, day};
use bir_core::forms::form_1601eq::{Form1601EqCategory, Form1601EqDraft, form_1601eq_atc_option};
use bir_core::forms::queueable::QueueableForm as _;

pub(crate) fn sample_1601eq() -> Form1601EqDraft {
    let mut draft =
        Form1601EqDraft::new_from_profile(&dummy_profile("1601EQ", "Corporation"), 2025, 1);
    draft.set_any_tax_withheld(true);
    draft.set_category(Form1601EqCategory::Private);
    // Eight ATCs: six on page 1 and two "Other Selected ATC" rows.
    let bases = [
        ("WC160", 75_432.1),
        ("WI010", 123_456.789),
        ("WI100", 1_000.005),
        ("WI120", 999.995),
        ("WI157", 50_000.0),
        ("WI158", 250_000.0),
        ("WI160", 12_345.675),
        ("WC010", 88_888.88),
    ];
    for (code, _) in bases {
        draft.add_atc(code).unwrap();
    }
    for (code, base) in bases {
        let row = draft
            .schedule
            .iter_mut()
            .find(|row| row.atc_code == code)
            .unwrap();
        row.tax_base = base;
    }
    draft.remittance_first_month = 1_000.0;
    draft.remittance_second_month = 2_000.505;
    draft.surcharge = 25.5;
    draft.interest = 10.0;
    draft.keep_entered_penalties();
    draft.recompute();
    assert!(form_1601eq_atc_option("WC160").is_some());
    draft
}

#[test]
fn form_1601eq_sample_payload_is_current() {
    let draft = sample_1601eq();
    let payload = draft
        .to_bir_xml_payload()
        .unwrap_or_else(|errors| panic!("dummy 1601EQ must validate: {errors:?}"));
    crate::check_sample_with_layout(
        "1601EQ-2025Q1",
        &draft.official_layout().unwrap(),
        &payload,
        "8981c2f874bbc7418237eebf3cd37a240a54041387807a9ef32a3b4915624d9e",
    );
}

/// Q1 2025: due the last day of April 2025.
#[test]
fn form_1601eq_penalty_items_follow_the_shared_model() {
    penalty_items::check(sample_1601eq, Deadline::Calendar(day(2025, 4, 30)));
}

#[test]
fn pre_whitespace_fix_queue_is_refused_before_any_send() {
    crate::assert_pre_whitespace_fix_queue_is_refused(sample_1601eq());
}

/// Every sample draft above, for the agent-form probe (`agent_forms`).
pub(crate) fn agent_seeds() -> Vec<serde_json::Value> {
    // Overpaid (Item 30 below zero): the only state in which the Item 30
    // option is kept, so the probe can bind its checkboxes.
    let mut overpaid = sample_1601eq();
    overpaid.remittance_first_month = 5_000_000.0;
    overpaid.recompute();
    assert!(
        overpaid.total_amount_due < 0.0,
        "the overpaid seed is overpaid"
    );
    overpaid.over_remittance = bir_core::forms::form_1601eq::Form1601EqOverRemittance::Refund;
    overpaid.recompute();
    vec![
        serde_json::to_value(sample_1601eq()).expect("sample serializes"),
        serde_json::to_value(overpaid).expect("overpaid sample serializes"),
    ]
}
