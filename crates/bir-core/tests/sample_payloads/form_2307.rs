//! Dummy 2307 certificate for the agent-form probe. The certificate is
//! never filed, so it has no XML payload sample; the probe still needs one
//! fully shaped draft to derive how its page writes the official boxes.

use crate::dummy_profile;
use bir_core::forms::FormValidator;
use bir_core::forms::form_2307::{Form2307Draft, Form2307Row, Form2307Signatory};

/// A certificate with every text box represented. Amount and period boxes
/// stay empty here: their model type is nullable, and the probe discovers
/// both the type and the printed echo by filling them itself.
pub(crate) fn sample_2307() -> Form2307Draft {
    let profile = dummy_profile("2307", "Individual");
    let mut draft = Form2307Draft::new_from_profile(&profile, 2025, 1);
    draft.lifecycle.created_at = "2025-12-01T01:02:03+00:00".into();
    draft.payee_tin1 = "222".into();
    draft.payee_tin2 = "333".into();
    draft.payee_tin3 = "444".into();
    draft.payee_tin_branch = "00001".into();
    draft.payee_name = "ACME SUPPLIES CO".into();
    draft.payee_registered_address = "9 SUPPLIER ROAD".into();
    draft.payee_zip_code = "3513".into();
    draft.payee_foreign_address = "10 DOWNING ST".into();
    draft.expanded_rows = rows("EXPANDED WITHHOLDING", "WI1");
    draft.business_rows = rows("BUSINESS TAX", "WB0");
    draft.payor_signatory = Form2307Signatory {
        name: "JUANA SANTOS".into(),
        title_or_designation: "PRESIDENT".into(),
        tin: "111222333".into(),
        ..Form2307Signatory::default()
    };
    draft.payee_signatory = Form2307Signatory {
        name: "PEDRO CRUZ".into(),
        title_or_designation: "CFO".into(),
        tin: "444555666".into(),
        ..Form2307Signatory::default()
    };
    draft.recompute();
    draft
}

fn rows(description: &str, atc_prefix: &str) -> Vec<Form2307Row> {
    (0..10)
        .map(|row| Form2307Row {
            description: format!("{description} ROW {}", row + 1),
            atc: format!("{atc_prefix}{row:02}"),
            ..Form2307Row::default()
        })
        .collect()
}

#[test]
fn form_2307_agent_seed_is_a_valid_certificate() {
    let draft = sample_2307();
    assert!(draft.validate().is_empty());
    assert_eq!(draft.expanded_rows.len(), 10);
    assert_eq!(draft.business_rows.len(), 10);
}

/// Every sample draft above, for the agent-form probe (`agent_forms`).
pub(crate) fn agent_seeds() -> Vec<serde_json::Value> {
    vec![serde_json::to_value(sample_2307()).expect("sample serializes")]
}
