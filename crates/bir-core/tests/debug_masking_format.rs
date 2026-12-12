// Masking fixtures fill one sensitive field of an otherwise-default row at a time.
#![allow(clippy::field_reassign_with_default)]

use bir_core::forms::{FilingPeriod, FilingStatus};
use bir_core::profile::TaxpayerProfile;
use std::fmt::Debug;

const TIN: &str = "123-456-789-000";
const COMPACT_TIN: &str = "123456789000";
const NAME: &str = "Juana Dela Cruz";
const ADDRESS: &str = "1 Invented Street";
const PHONE: &str = "09170000000";
const EMAIL: &str = "juana@example.com";
const TIN_TAIL: &str = "789-000";
const ACCESS_TOKEN: &str = "invented-access-token";
const REFRESH_TOKEN: &str = "invented-refresh-token";

fn assert_masked<T: Debug>(type_name: &str, value: &T) {
    let debug = format!("{value:?}");
    for raw in [TIN, COMPACT_TIN, NAME, ADDRESS, PHONE, EMAIL] {
        assert!(
            !debug.contains(raw),
            "{type_name} debug leaks {raw}: {debug}"
        );
    }
    assert!(
        debug.contains("•••") || debug.contains("***-***-789"),
        "{type_name} did not print a mask: {debug}"
    );
}

fn assert_shows<T: Debug>(type_name: &str, value: &T, needles: &[&str]) {
    let debug = format!("{value:?}");
    for needle in needles {
        assert!(
            debug.contains(needle),
            "{type_name} debug hides {needle}: {debug}"
        );
    }
}

fn taxpayer_profile() -> TaxpayerProfile {
    serde_json::from_value(serde_json::json!({
        "id": null, "full_name": NAME,
        "tin": {"segment1":"123","segment2":"456","segment3":"789","branch":"000"},
        "rdo_code":"000", "line_of_business":"Invented Services",
        "registered_address":ADDRESS, "zip_code":"1000", "phone":PHONE,
        "email":EMAIL, "default_form_type":"2551Qv2018"
    }))
    .expect("invented taxpayer profile fixture")
}

#[test]
fn form_debug_output_masks_invented_taxpayer_values() {
    let profile = taxpayer_profile();
    {
        let value = bir_core::forms::form_1604f::Form1604fDraft::new_from_profile(&profile, 2024);
        assert_masked("Form1604fDraft", &value);
    }
    {
        let value = bir_core::forms::form_1604f::Form1604fDraft::new_from_profile(&profile, 2024);
        assert_shows("Form1604fDraft", &value, &["taxable_year", "2024"]);
    }
    {
        let value =
            bir_core::forms::form_1701q::Form1701QDraft::new_from_profile(&profile, 2024, 1);
        assert_shows("Form1701QDraft", &value, &["taxable_year", "quarter"]);
    }
    {
        let value =
            bir_core::forms::form_1701q::Form1701QDraft::new_from_profile(&profile, 2024, 1);
        assert_masked("Form1701QDraft", &value);
    }
    {
        let value =
            bir_core::forms::form_2550m::Form2550MDraft::new_from_profile(&profile, 2024, 1);
        assert_masked("Form2550MDraft", &value);
    }
    {
        let value =
            bir_core::forms::form_2200s::Form2200SDraft::new_from_profile(&profile, 2024, 1);
        assert_masked("Form2200SDraft", &value);
    }
    {
        let value =
            bir_core::forms::form_2550q::Form2550QDraft::new_from_profile(&profile, 2024, 1);
        assert_masked("Form2550QDraft", &value);
    }
    {
        let value =
            bir_core::forms::form_1601c::Form1601CDraft::new_from_profile(&profile, 2024, 1);
        assert_masked("Form1601CDraft", &value);
    }
    {
        let value =
            bir_core::forms::form_2551q::Form2551QDraft::new_from_profile(&profile, 2024, 1);
        assert_masked("Form2551QDraft", &value);
    }
    {
        let value =
            bir_core::forms::form_1702q::Form1702qDraft::new_from_profile(&profile, 2024, 1);
        assert_masked("Form1702qDraft", &value);
    }
    {
        let value = bir_core::forms::form_1604c::Form1604cDraft::new_from_profile(&profile, 2024);
        assert_masked("Form1604cDraft", &value);
    }
    {
        let value =
            bir_core::forms::form_1702rt::Form1702RTDraft::new_from_profile(&profile, 2024, 1);
        assert_masked("Form1702RTDraft", &value);
    }
    {
        let value =
            bir_core::forms::form_1603q::Form1603QDraft::new_from_profile(&profile, 2024, 1);
        assert_masked("Form1603QDraft", &value);
    }
    {
        let value =
            bir_core::forms::form_1600vt::Form1600VtDraft::new_from_profile(&profile, 2024, 1);
        assert_masked("Form1600VtDraft", &value);
    }
    {
        let value = bir_core::forms::form_1706::Form1706Draft::new_from_profile(&profile, 2024, 1);
        assert_masked("Form1706Draft", &value);
    }
    {
        let value =
            bir_core::forms::form_1602q::Form1602QDraft::new_from_profile(&profile, 2024, 1);
        assert_masked("Form1602QDraft", &value);
    }
    {
        let value =
            bir_core::forms::form_1600wp::Form1600WpDraft::new_from_profile(&profile, 2024, 1);
        assert_masked("Form1600WpDraft", &value);
    }
    {
        let value = bir_core::forms::form_1801::Form1801Draft::new_from_profile(&profile, 2024, 1);
        assert_masked("Form1801Draft", &value);
    }
    {
        let value =
            bir_core::forms::form_0619f::Form0619FDraft::new_from_profile(&profile, 2024, 1);
        assert_masked("Form0619FDraft", &value);
    }
    {
        let value =
            bir_core::forms::form_2200a::Form2200ADraft::new_from_profile(&profile, 2024, 1);
        assert_masked("Form2200ADraft", &value);
    }
    {
        let value =
            bir_core::forms::form_1600pt::Form1600PtDraft::new_from_profile(&profile, 2024, 1);
        assert_masked("Form1600PtDraft", &value);
    }
    {
        let value =
            bir_core::forms::form_1601eq::Form1601EqDraft::new_from_profile(&profile, 2024, 1);
        assert_masked("Form1601EqDraft", &value);
    }
    {
        let value = bir_core::forms::form_1702mx::Form1702MXDraft::new_from_profile(&profile, 2024);
        assert_masked("Form1702MXDraft", &value);
    }
    {
        let value = bir_core::forms::form_1800::Form1800Draft::new_from_profile(&profile, 2024, 1);
        assert_masked("Form1800Draft", &value);
    }
    {
        let value =
            bir_core::forms::form_1601fq::Form1601FqDraft::new_from_profile(&profile, 2024, 1);
        assert_masked("Form1601FqDraft", &value);
    }
    {
        let value = bir_core::forms::form_1606::Form1606Draft::new_from_profile(&profile, 2024, 1);
        assert_masked("Form1606Draft", &value);
    }
    {
        let value = bir_core::forms::form_1707::Form1707Draft::new_from_profile(&profile, 2024, 1);
        assert_masked("Form1707Draft", &value);
    }
    {
        let value = bir_core::forms::form_1700::Form1700Draft::new_from_profile(&profile, 2024);
        assert_masked("Form1700Draft", &value);
    }
    {
        let value = bir_core::forms::form_2200c::Form2200CDraft::new_from_profile(&profile, 2024);
        assert_masked("Form2200CDraft", &value);
    }
    {
        let value = bir_core::forms::form_1701a::Form1701ADraft::new_from_profile(&profile, 2024);
        assert_masked("Form1701ADraft", &value);
    }
    {
        let value =
            bir_core::forms::form_2200an::Form2200ANDraft::new_from_profile(&profile, 2024, 1);
        assert_masked("Form2200ANDraft", &value);
    }
    {
        let value = bir_core::forms::form_2000ot::Form2000OTDraft::new_from_profile(&profile, 2024);
        assert_masked("Form2000OTDraft", &value);
    }
    {
        let value = bir_core::forms::form_1702ex::Form1702ExDraft::new_from_profile(&profile, 2024);
        assert_masked("Form1702ExDraft", &value);
    }
    {
        let value = bir_core::forms::form_2307::Form2307Draft {
            id: None,
            payee_tin: TIN.to_string(),
            payee_name: NAME.to_string(),
            payor_tin: TIN.to_string(),
            payor_name: NAME.to_string(),
            issue_date: chrono::NaiveDate::from_ymd_opt(2024, 1, 1).unwrap(),
            income_payments: vec![],
            total_amount: 0.0,
            total_tax_withheld: 0.0,
            status: FilingStatus::Draft,
            created_at: String::new(),
            updated_at: String::new(),
        };
        assert_masked("Form2307Draft", &value);
    }
    {
        let value = bir_core::forms::form_2000::Form2000Draft::new_from_profile(&profile, 2024, 1);
        assert_masked("Form2000Draft", &value);
    }
    {
        let value =
            bir_core::forms::form_1707a::Form1707ADraft::new_from_profile(&profile, 2024, 1);
        assert_masked("Form1707ADraft", &value);
    }
    {
        let value = bir_core::forms::form_1701::Form1701Draft::new_from_profile(&profile, 2024, 1);
        assert_masked("Form1701Draft", &value);
    }
    {
        let value =
            bir_core::forms::form_0619e::Form0619EDraft::new_from_profile(&profile, 2024, 1);
        assert_masked("Form0619EDraft", &value);
    }
    {
        let value = bir_core::forms::form_0605::Form0605Draft::new_from_profile(&profile, 2024, 1);
        assert_masked("Form0605Draft", &value);
    }
    {
        let value =
            bir_core::forms::form_2200m::Form2200MDraft::new_from_profile(&profile, 2024, 1);
        assert_masked("Form2200MDraft", &value);
    }
    {
        let value = bir_core::forms::form_2553::Form2553Draft::new_from_profile(&profile, 2024, 1);
        assert_masked("Form2553Draft", &value);
    }
    {
        let value = bir_core::forms::form_1701ms::Form1701MsDraft::new_from_profile(&profile, 2024);
        assert_masked("Form1701MsDraft", &value);
    }
    {
        let value = bir_core::forms::form_1604e::Form1604eDraft::new_from_profile(&profile, 2024);
        assert_masked("Form1604eDraft", &value);
    }
    {
        let value =
            bir_core::forms::form_2200t::Form2200TDraft::new_from_profile(&profile, 2024, 1);
        assert_masked("Form2200TDraft", &value);
    }
    {
        let value =
            bir_core::forms::form_2552::Form2552Draft::new_from_profile(&profile, 2024, 1, 1);
        assert_masked("Form2552Draft", &value);
    }
    {
        let value =
            bir_core::forms::form_2200p::Form2200PDraft::new_from_profile(&profile, 2024, 1);
        assert_masked("Form2200PDraft", &value);
    }
    {
        let mut value = bir_core::forms::form_2550m::Form2550MAdvancePaymentRow::default();
        value.taxpayer_name = NAME.to_string();
        assert_masked("Form2550MAdvancePaymentRow", &value);
    }
    {
        let mut value = bir_core::forms::form_2550q::Form2550QAdvanceVatRow::default();
        value.miller_name = NAME.to_string();
        value.taxpayer_name = NAME.to_string();
        assert_masked("Form2550QAdvanceVatRow", &value);
    }
    {
        let mut value = bir_core::forms::form_1600vt::Form1600VtScheduleRow::default();
        value.tin = TIN.to_string();
        value.payee_name = NAME.to_string();
        assert_masked("Form1600VtScheduleRow", &value);
    }
    {
        let mut value = bir_core::forms::form_1600wp::Form1600WpScheduleRow::default();
        value.tin = TIN.to_string();
        value.payee_name = NAME.to_string();
        assert_masked("Form1600WpScheduleRow", &value);
    }
    {
        let mut value = bir_core::forms::form_1600pt::Form1600PtScheduleRow::default();
        value.tin = TIN.to_string();
        value.payee_name = NAME.to_string();
        assert_masked("Form1600PtScheduleRow", &value);
    }
    {
        let mut value = bir_core::forms::form_1800::Form1800Donee::default();
        value.name = NAME.to_string();
        value.tin = TIN.to_string();
        assert_masked("Form1800Donee", &value);
    }
    {
        let mut value = bir_core::forms::form_1707::Form1707Party::default();
        value.name = NAME.to_string();
        value.address = ADDRESS.to_string();
        value.tin = TIN.to_string();
        assert_masked("Form1707Party", &value);
    }
    {
        let mut value = bir_core::forms::form_1700::Form1700Employer::default();
        value.name = NAME.to_string();
        value.tin = TIN.to_string();
        assert_masked("Form1700Employer", &value);
    }
    {
        let mut value = bir_core::forms::form_1700::Form1700Spouse::default();
        value.tin = TIN.to_string();
        value.name = NAME.to_string();
        value.contact_number = PHONE.to_string();
        assert_masked("Form1700Spouse", &value);
    }
    {
        let mut value = bir_core::forms::form_1701a::Form1701ASpouse::default();
        value.tin = TIN.to_string();
        value.name = NAME.to_string();
        value.contact_number = PHONE.to_string();
        assert_masked("Form1701ASpouse", &value);
    }
    {
        let mut value = bir_core::forms::form_1701::Form1701EmployerRow::default();
        value.employer_name = NAME.to_string();
        value.employer_tin = TIN.to_string();
        assert_masked("Form1701EmployerRow", &value);
    }
    {
        let mut value = bir_core::forms::form_1701::Form1701Spouse::default();
        value.tin = TIN.to_string();
        value.name = NAME.to_string();
        value.contact_number = PHONE.to_string();
        assert_masked("Form1701Spouse", &value);
    }
    {
        let mut value = bir_core::forms::form_1701ms::Form1701MsSpouseInfo::default();
        value.tin = TIN.to_string();
        value.name = NAME.to_string();
        value.email = EMAIL.to_string();
        value.contact_number = PHONE.to_string();
        assert_masked("Form1701MsSpouseInfo", &value);
    }
    {
        let mut value = bir_core::forms::form_1801::Form1801Business::default();
        value.name = NAME.to_string();
        value.address = ADDRESS.to_string();
        assert_masked("Form1801Business", &value);
    }
    {
        let value = bir_core::forms::FormDraftSummary {
            id: 1,
            tin: TIN.to_string(),
            form_code: "2551Q".to_string(),
            taxable_year: 2024,
            quarter: Some(1),
            month: None,
            status: FilingStatus::Draft,
            updated_at: String::new(),
        };
        assert_masked("FormDraftSummary", &value);
    }
    {
        let value = bir_core::forms::agent::DraftIdentity {
            tin: TIN.to_string(),
            taxable_year: 2024,
            period: FilingPeriod::Quarterly(1),
            status: FilingStatus::Draft,
        };
        assert_masked("DraftIdentity", &value);
    }
    {
        let draft =
            bir_core::forms::form_2551q::Form2551QDraft::new_from_profile(&profile, 2024, 1);
        let value = bir_core::integration::mapper::FormDraftOutput::Form2551Q(draft);
        assert_masked("FormDraftOutput", &value);
    }
}

#[test]
fn core_data_debug_output_masks_invented_taxpayer_values() {
    {
        let profile = taxpayer_profile();
        assert_masked("TaxpayerProfile", &profile);
        let debug = format!("{profile:?}");
        assert!(
            !debug.contains(TIN_TAIL),
            "TaxpayerProfile debug leaks the TIN tail: {debug}"
        );
    }

    use bir_core::db::{AlertAction, AlertSeverity};
    use bir_core::filing_queue::{QueueAuthSource, QueueAuthorization};
    use bir_core::tax_profile::{BranchName, Taxpayer};
    use std::collections::BTreeMap;

    assert_masked(
        "QueueAuthorization",
        &QueueAuthorization::new("2551Q", TIN, "2024Q1", QueueAuthSource::Gui),
    );
    assert_shows(
        "QueueAuthorization",
        &QueueAuthorization::new("2551Q", TIN, "2024Q1", QueueAuthSource::Gui),
        &[
            "form_code",
            "2551Q",
            "period",
            "2024Q1",
            "completion",
            "source",
        ],
    );
    assert_masked(
        "LegacyProfile",
        &bir_core::legacy_migration::LegacyProfile {
            source_path: std::path::PathBuf::new(),
            tin: TIN.to_string(),
            branch: "000".to_string(),
            full_name: NAME.to_string(),
            rdo_code: "000".to_string(),
            line_of_business: "Invented Services".to_string(),
            registered_address: ADDRESS.to_string(),
            zip_code: "1000".to_string(),
            phone: PHONE.to_string(),
            email: EMAIL.to_string(),
            default_form_type: "2551Qv2018".to_string(),
        },
    );
    assert_masked(
        "LegacyReturn",
        &bir_core::legacy_migration::LegacyReturn {
            source_path: std::path::PathBuf::new(),
            raw_file: vec![],
            sha256: String::new(),
            tin: TIN.to_string(),
            branch: "000".to_string(),
            form_identity: "2551Qv2018".to_string(),
            form_id: None,
            period: "2024Q1".to_string(),
            amendment_version: None,
            email_copy: Some(EMAIL.to_string()),
            encrypted: false,
            fields: BTreeMap::new(),
        },
    );
    assert_masked(
        "CorRegistrationFacts",
        &bir_core::profile::CorRegistrationFacts {
            tin: Some(TIN.to_string()),
            registration_date: None,
            registered_name: NAME.to_string(),
            trade_name: Some(NAME.to_string()),
            registered_address: ADDRESS.to_string(),
            rdo_code: "000".to_string(),
            line_of_business_code: None,
            line_of_business_description: "Invented Services".to_string(),
        },
    );
    let mut year_facts = bir_core::tax_profile::YearFacts::default();
    year_facts.line_of_business = Some("Invented Services".to_string());
    assert_masked("YearFacts", &year_facts);
    let mut patch = bir_core::tax_profile::YearFactsPatch::default();
    patch.line_of_business = Some(Some("Invented Services".to_string()));
    assert_masked("YearFactsPatch", &patch);
    assert_masked(
        "BranchName",
        &BranchName {
            tin: TIN.to_string(),
            name: NAME.to_string(),
        },
    );
    assert_masked(
        "Taxpayer",
        &Taxpayer {
            tin_root: "123456789".to_string(),
            name: NAME.to_string(),
            taxpayer_type: bir_core::profile::TaxpayerType::Individual,
            taxpayer_type_confirmed: true,
            birth_date: None,
            grouping_review: None,
            created_at: String::new(),
            updated_at: String::new(),
            archived: false,
        },
    );
    {
        let taxpayer = Taxpayer {
            tin_root: "123456789".to_string(),
            name: NAME.to_string(),
            taxpayer_type: bir_core::profile::TaxpayerType::Individual,
            taxpayer_type_confirmed: true,
            birth_date: None,
            grouping_review: None,
            created_at: String::new(),
            updated_at: String::new(),
            archived: false,
        };
        assert_shows("Taxpayer", &taxpayer, &["taxpayer_type", "archived"]);
    }
    assert_masked(
        "ResolvedBranch",
        &bir_core::tax_profile::ResolvedBranch {
            tin: TIN.to_string(),
            tin_root: "123456789".to_string(),
            branch_code: "00000".to_string(),
            name: NAME.to_string(),
            is_head_office: true,
            facts: BTreeMap::new(),
        },
    );
    assert_masked(
        "GroupingReview",
        &bir_core::tax_profile::GroupingReview {
            differing_names: vec![BranchName {
                tin: TIN.to_string(),
                name: NAME.to_string(),
            }],
            missing_head_office: false,
            head_office_candidates: vec![TIN.to_string()],
            resolved_at: None,
        },
    );
    assert_masked(
        "AppAlert",
        &bir_core::db::AppAlert {
            id: 1,
            tin: Some(TIN.to_string()),
            kind: "invented".to_string(),
            severity: AlertSeverity::Info,
            title: NAME.to_string(),
            detail: format!("{NAME} {EMAIL}"),
            action: AlertAction::None,
            occurrences: 1,
            first_seen_at: String::new(),
            last_seen_at: String::new(),
        },
    );
    assert_masked(
        "GoogleCalendarCredential",
        &bir_core::google_calendar::GoogleCalendarCredential {
            email: EMAIL.to_string(),
            access_token: ACCESS_TOKEN.to_string(),
            refresh_token: REFRESH_TOKEN.to_string(),
            expires_at_unix: 0,
        },
    );
    {
        let credential = bir_core::google_calendar::GoogleCalendarCredential {
            email: EMAIL.to_string(),
            access_token: ACCESS_TOKEN.to_string(),
            refresh_token: REFRESH_TOKEN.to_string(),
            expires_at_unix: 0,
        };
        let debug = format!("{credential:?}");
        assert!(
            !debug.contains(ACCESS_TOKEN),
            "GoogleCalendarCredential debug leaks the access token: {debug}"
        );
        assert!(
            !debug.contains(REFRESH_TOKEN),
            "GoogleCalendarCredential debug leaks the refresh token: {debug}"
        );
    }
    assert_masked(
        "GoogleCalendarConnection",
        &bir_core::google_calendar::GoogleCalendarConnection {
            configured: true,
            connected_email: Some(EMAIL.to_string()),
        },
    );
    assert_masked(
        "OfficialSavefile",
        &bir_core::official_import::OfficialSavefile {
            tin: TIN.to_string(),
            form_type: "2551Q".to_string(),
            period_code: "2024Q1".to_string(),
            email: EMAIL.to_string(),
            year: 2024,
            quarter: Some(1),
            month: None,
        },
    );
    assert_masked(
        "Submission",
        &bir_core::db::Submission {
            id: None,
            tin: TIN.to_string(),
            form_type: "2551Q".to_string(),
            period: "2024Q1".to_string(),
            status: "draft".to_string(),
            form_data: BTreeMap::from([("name".to_string(), NAME.to_string())]),
            submitted_at: None,
            filename: Some(format!("{TIN}-2551Q.xml")),
            created_at: None,
            updated_at: None,
        },
    );
    assert_masked(
        "SubmissionReceipt",
        &bir_core::db::SubmissionReceipt {
            id: None,
            filename: format!("{TIN}-2551Q.xml"),
            tin: TIN.to_string(),
            form_type: "2551Q".to_string(),
            period: "2024Q1".to_string(),
            received_date: String::new(),
            received_time: String::new(),
            source_from: Some(EMAIL.to_string()),
            raw_text: NAME.to_string(),
            raw_html: None,
            email_received_at: None,
            authentication: None,
            created_at: None,
        },
    );
    {
        let receipt = bir_core::db::SubmissionReceipt {
            id: Some(7),
            filename: format!("{TIN}-2551Q.xml"),
            tin: TIN.to_string(),
            form_type: "2551Q".to_string(),
            period: "2024Q1".to_string(),
            received_date: String::new(),
            received_time: String::new(),
            source_from: Some(EMAIL.to_string()),
            raw_text: NAME.to_string(),
            raw_html: None,
            email_received_at: None,
            authentication: None,
            created_at: None,
        };
        assert_shows(
            "SubmissionReceipt",
            &receipt,
            &["form_type", "2551Q", "period", "2024Q1"],
        );
    }
    assert_masked(
        "PenaltyCache",
        &bir_core::db::PenaltyCache {
            id: None,
            tin: TIN.to_string(),
            form_type: "2551Q".to_string(),
            period: "2024Q1".to_string(),
            penalty_amount: 0.0,
            reason: NAME.to_string(),
            is_high_risk: false,
            calculated_at: String::new(),
        },
    );
    assert_masked(
        "SendGrant",
        &bir_core::db::SendGrant {
            tin: TIN.to_string(),
            form: "2551Q".to_string(),
            granted_at: String::new(),
        },
    );

    assert_masked(
        "ProfileCalendarLink",
        &bir_core::db::ProfileCalendarLink {
            profile_tin: TIN.to_string(),
            google_calendar_id: "invented-calendar".to_string(),
            calendar_name: NAME.to_string(),
            enabled: true,
            last_synced_at: None,
            last_error: Some(format!("{NAME} {EMAIL}")),
        },
    );
    assert_masked(
        "CalendarEventLink",
        &bir_core::db::CalendarEventLink {
            profile_tin: TIN.to_string(),
            obligation_key: "2551Q".to_string(),
            google_event_id: "invented-event".to_string(),
            content_hash: String::new(),
            taxable_year: 2024,
            form_code: "2551Q".to_string(),
            period_label: "Q1".to_string(),
        },
    );
    assert_masked(
        "EffectiveYearFacts",
        &bir_core::tax_profile::EffectiveYearFacts {
            tin: TIN.to_string(),
            year: 2024,
            facts: bir_core::tax_profile::YearFacts::default(),
            head_office_tin: TIN.to_string(),
            election_recorded: false,
            fallback_elections: vec![],
        },
    );
    assert_masked(
        "InboxOAuthPersistResult",
        &bir_core::db::InboxOAuthPersistResult {
            email: EMAIL.to_string(),
            updated_tins: vec![TIN.to_string()],
        },
    );
    assert_masked(
        "FormTemplate",
        &bir_core::tax_profile::FormTemplate {
            id: 1,
            tin: TIN.to_string(),
            form_code: "2551Q".to_string(),
            fields: BTreeMap::new(),
            source: bir_core::tax_profile::TemplateSource::Copy {
                from_tin: TIN.to_string(),
            },
            created_at: String::new(),
            updated_at: String::new(),
        },
    );
    assert_masked(
        "TemplateSource",
        &bir_core::tax_profile::TemplateSource::Copy {
            from_tin: TIN.to_string(),
        },
    );
    assert_masked(
        "RoomRecord",
        &bir_core::rooms::RoomRecord {
            room_id: bir_core::rooms::RoomId::parse(&"0".repeat(32)).unwrap(),
            origin: "https://example.invalid".to_string(),
            user_id: NAME.to_string(),
            email: Some(EMAIL.to_string()),
            created_at: String::new(),
            from_legacy: false,
            practice: false,
        },
    );
    assert_masked(
        "TaxpayerWithBranches",
        &bir_core::tax_profile::TaxpayerWithBranches {
            taxpayer: Taxpayer {
                tin_root: "123456789".to_string(),
                name: NAME.to_string(),
                taxpayer_type: bir_core::profile::TaxpayerType::Individual,
                taxpayer_type_confirmed: true,
                birth_date: None,
                grouping_review: None,
                created_at: String::new(),
                updated_at: String::new(),
                archived: false,
            },
            branches: vec![],
        },
    );
    assert_masked(
        "Claimant",
        &bir_core::legacy_claim::Claimant {
            server_url: "https://example.invalid".to_string(),
            user_id: NAME.to_string(),
            email: Some(EMAIL.to_string()),
            practice: false,
        },
    );
    assert_masked(
        "FileName",
        &bir_submit::client::FileName {
            tin: TIN.to_string(),
            form: "2551Q".to_string(),
            period: "2024Q1".to_string(),
            email: EMAIL.to_string(),
        },
    );
    assert_masked(
        "Receipt",
        &bir_submit::receipt::Receipt {
            sub: NAME.to_string(),
            tin: TIN.to_string(),
            form_type: "2551Q".to_string(),
            period: "2024Q1".to_string(),
            filename: format!("{TIN}-2551Q.xml"),
            xml_sha256: String::new(),
            payload_sha256: String::new(),
            remote_path: format!("/{TIN}-2551Q.xml"),
            mode: "dry_run".to_string(),
            status: "dry_run".to_string(),
            iat: 0,
            jti: None,
        },
    );
}
