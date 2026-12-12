//! Every form takes its return's confirmation email from the one decision of
//! [`TaxpayerProfile::confirmation_email`]: the TIN's Buwiz address while the
//! account gives one for the profile's row, else the profile's own email.
//! The table covers every queueable form; adding a form without wiring it
//! fails the count.

use bir_core::profile::TaxpayerProfile;

fn profile_with(confirmation_email: Option<&str>) -> TaxpayerProfile {
    serde_json::from_value(serde_json::json!({
        "id": null,
        "full_name": "Sample Dummy Taxpayer",
        "tin": {
            "segment1": "123",
            "segment2": "456",
            "segment3": "788",
            "branch": "00000"
        },
        "rdo_code": "039",
        "line_of_business": "Sample Consulting Services",
        "registered_address": "123 Sample Street, Barangay Example, Quezon City",
        "zip_code": "1100",
        "phone": "09170000000",
        "email": "sample.taxpayer@example.com",
        "confirmation_email": confirmation_email,
        "default_form_type": "",
        "taxpayer_type": "Individual",
        "business_start_date": "2020-01-15"
    }))
    .expect("dummy profile must deserialize")
}

const BUWIZ: &str = "123456788@buwiz.com";
const OWN: &str = "sample.taxpayer@example.com";

use bir_core::forms::form_0605::Form0605Draft;
use bir_core::forms::form_0619e::Form0619EDraft;
use bir_core::forms::form_0619f::Form0619FDraft;
use bir_core::forms::form_1600pt::Form1600PtDraft;
use bir_core::forms::form_1600vt::Form1600VtDraft;
use bir_core::forms::form_1600wp::Form1600WpDraft;
use bir_core::forms::form_1601c::Form1601CDraft;
use bir_core::forms::form_1601eq::Form1601EqDraft;
use bir_core::forms::form_1601fq::Form1601FqDraft;
use bir_core::forms::form_1602q::Form1602QDraft;
use bir_core::forms::form_1603q::Form1603QDraft;
use bir_core::forms::form_1604c::Form1604cDraft;
use bir_core::forms::form_1604e::Form1604eDraft;
use bir_core::forms::form_1604f::Form1604fDraft;
use bir_core::forms::form_1606::Form1606Draft;
use bir_core::forms::form_1700::Form1700Draft;
use bir_core::forms::form_1701::Form1701Draft;
use bir_core::forms::form_1701a::Form1701ADraft;
use bir_core::forms::form_1701ms::Form1701MsDraft;
use bir_core::forms::form_1701q::Form1701QDraft;
use bir_core::forms::form_1702ex::Form1702ExDraft;
use bir_core::forms::form_1702mx::Form1702MXDraft;
use bir_core::forms::form_1702q::Form1702qDraft;
use bir_core::forms::form_1702rt::Form1702RTDraft;
use bir_core::forms::form_1706::Form1706Draft;
use bir_core::forms::form_1707::Form1707Draft;
use bir_core::forms::form_1707a::Form1707ADraft;
use bir_core::forms::form_1800::Form1800Draft;
use bir_core::forms::form_1801::Form1801Draft;
use bir_core::forms::form_2000::Form2000Draft;
use bir_core::forms::form_2000ot::Form2000OTDraft;
use bir_core::forms::form_2200a::Form2200ADraft;
use bir_core::forms::form_2200an::Form2200ANDraft;
use bir_core::forms::form_2200c::Form2200CDraft;
use bir_core::forms::form_2200m::Form2200MDraft;
use bir_core::forms::form_2200p::Form2200PDraft;
use bir_core::forms::form_2200s::Form2200SDraft;
use bir_core::forms::form_2200t::Form2200TDraft;
use bir_core::forms::form_2550m::Form2550MDraft;
use bir_core::forms::form_2550q::Form2550QDraft;
use bir_core::forms::form_2551q::Form2551QDraft;
use bir_core::forms::form_2552::Form2552Draft;
use bir_core::forms::form_2553::Form2553Draft;

/// The confirmation email each form writes onto a return made from `profile`.
fn written_email(form_type: &str, profile: &TaxpayerProfile) -> String {
    match form_type {
        "0605" => Form0605Draft::new_from_profile(profile, 2025, 1).email,
        "0619E" => Form0619EDraft::new_from_profile(profile, 2025, 1).email,
        "0619F" => Form0619FDraft::new_from_profile(profile, 2025, 1).email,
        "1600PT" => Form1600PtDraft::new_from_profile(profile, 2025, 1)
            .email
            .to_string(),
        "1600VT" => Form1600VtDraft::new_from_profile(profile, 2025, 1)
            .email
            .to_string(),
        "1600WP" => Form1600WpDraft::new_from_profile(profile, 2025, 1).email,
        "1601C" => Form1601CDraft::new_from_profile(profile, 2025, 1).email_address,
        "1601EQ" => Form1601EqDraft::new_from_profile(profile, 2025, 1).email,
        "1601FQ" => Form1601FqDraft::new_from_profile(profile, 2025, 1).email,
        "1602Q" => Form1602QDraft::new_from_profile(profile, 2025, 1).email,
        "1603Q" => Form1603QDraft::new_from_profile(profile, 2025, 1).email,
        "1604C" => Form1604cDraft::new_from_profile(profile, 2025).email,
        "1604E" => Form1604eDraft::new_from_profile(profile, 2025).email,
        "1604F" => Form1604fDraft::new_from_profile(profile, 2025).email,
        "1606" => Form1606Draft::new_from_profile(profile, 2025, 1).email,
        "1700" => Form1700Draft::new_from_profile(profile, 2025).email,
        "1701" => Form1701Draft::new_from_profile(profile, 2025, 1).email,
        "1701A" => Form1701ADraft::new_from_profile(profile, 2025).email,
        "1701MS" => Form1701MsDraft::new_from_profile(profile, 2025).email,
        "1701Q" => Form1701QDraft::new_from_profile(profile, 2025, 1).email,
        "1702EX" => Form1702ExDraft::new_from_profile(profile, 2025).email,
        "1702MX" => Form1702MXDraft::new_from_profile(profile, 2025).email,
        "1702Q" => Form1702qDraft::new_from_profile(profile, 2025, 1).email,
        "1702RT" => Form1702RTDraft::new_from_profile(profile, 2025, 1).email,
        "1706" => Form1706Draft::new_from_profile(profile, 2025, 1).email,
        "1707" => Form1707Draft::new_from_profile(profile, 2025, 1).email,
        "1707A" => Form1707ADraft::new_from_profile(profile, 2025, 1).email,
        "1800" => Form1800Draft::new_from_profile(profile, 2025, 1).email,
        "1801" => Form1801Draft::new_from_profile(profile, 2025, 1).email,
        "2000" => Form2000Draft::new_from_profile(profile, 2025, 1).email,
        "2000OT" => Form2000OTDraft::new_from_profile(profile, 2025).email,
        "2200A" => Form2200ADraft::new_from_profile(profile, 2025, 1).email,
        "2200AN" => Form2200ANDraft::new_from_profile(profile, 2025, 1).email,
        "2200C" => Form2200CDraft::new_from_profile(profile, 2025).email,
        "2200M" => Form2200MDraft::new_from_profile(profile, 2025, 1).email,
        "2200P" => Form2200PDraft::new_from_profile(profile, 2025, 1).email,
        "2200S" => Form2200SDraft::new_from_profile(profile, 2025, 1).email,
        "2200T" => Form2200TDraft::new_from_profile(profile, 2025, 1).email,
        "2550M" => Form2550MDraft::new_from_profile(profile, 2025, 1).email,
        "2550Q" => Form2550QDraft::new_from_profile(profile, 2025, 1).email,
        "2551Q" => Form2551QDraft::new_from_profile(profile, 2025, 1).email,
        "2552" => Form2552Draft::new_from_profile(profile, 2025, 1, 15).email,
        "2553" => Form2553Draft::new_from_profile(profile, 2025, 1).email,
        other => panic!("the table does not know {other}: wire its confirmation email first"),
    }
}

const FORMS: [&str; 43] = [
    "0605", "0619E", "0619F", "1600PT", "1600VT", "1600WP", "1601C", "1601EQ", "1601FQ", "1602Q",
    "1603Q", "1604C", "1604E", "1604F", "1606", "1700", "1701", "1701A", "1701MS", "1701Q",
    "1702EX", "1702MX", "1702Q", "1702RT", "1706", "1707", "1707A", "1800", "1801", "2000",
    "2000OT", "2200A", "2200AN", "2200C", "2200M", "2200P", "2200S", "2200T", "2550M", "2550Q",
    "2551Q", "2552", "2553",
];

#[test]
fn every_form_writes_the_buwiz_address_when_the_profile_carries_one() {
    let profile = profile_with(Some(BUWIZ));
    for form_type in FORMS {
        assert_eq!(
            written_email(form_type, &profile),
            BUWIZ,
            "{form_type} must write the TIN's Buwiz address"
        );
    }
}

#[test]
fn every_form_writes_the_profile_email_when_no_buwiz_address_is_carried() {
    let profile = profile_with(None);
    for form_type in FORMS {
        assert_eq!(
            written_email(form_type, &profile),
            OWN,
            "{form_type} must fall back to the profile's own email"
        );
    }
}
