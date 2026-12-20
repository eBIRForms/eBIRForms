//! Shared dummy print-map fixtures for the transitional sheet golden tests.
//!
//! The constructors are the same source files `bir-core`'s sample-payload
//! integration test uses. They are included here so the sheet lane compares
//! the exact sample maps instead of a copied inventory. Test-only assertions
//! inside those files are compiled but never run in this library crate.

use bir_core::crypto::{BIR_IAF_PASSPHRASE, compress_and_encrypt, decrypt_and_decompress};
use bir_core::filing_queue::QueueAuthSource;
use bir_core::forms::FilingStatus;
use bir_core::forms::queueable::QueueableForm;
use bir_core::official_xml;
use bir_core::profile::TaxpayerProfile;
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::fmt;
use std::path::PathBuf;

#[allow(dead_code, unused_imports, unused_variables)]
pub(crate) mod sample_payloads;

pub fn dummy_profile(default_form_type: &str, taxpayer_type: &str) -> TaxpayerProfile {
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
        "default_form_type": default_form_type,
        "taxpayer_type": taxpayer_type,
        "business_start_date": "2020-01-15",
        "tax_elections": [{
            "taxable_year": 2025,
            "election": "GraduatedUnspecified",
            "elected_at": "2025-01-15T00:00:00",
            "source_form": "sample"
        }]
    }))
    .expect("dummy profile must deserialize")
}

pub fn samples_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../bir-core/tests/sample-payloads")
}

#[allow(dead_code)]
pub(crate) fn assert_pre_whitespace_fix_queue_is_refused<F: QueueableForm>(mut draft: F) {
    draft
        .queue(QueueAuthSource::Gui)
        .unwrap_or_else(|errors| panic!("sample must queue: {errors:?}"));
    let mut old_map = draft.field_map();
    let mut spaced = 0;
    for (key, value) in old_map.iter_mut() {
        if (key.contains("TaxRate") || key.contains("RatePercent")) && !value.is_empty() {
            *value = format!(" {value}");
            spaced += 1;
        }
    }
    assert!(spaced > 0, "sample must serialize at least one ATC rate");
    let mut hasher = Sha256::new();
    hasher.update(format!("ebirforms:{}:queued-submission:v1\0", F::FORM_TYPE).as_bytes());
    hasher.update(serde_json::to_vec(&old_map).unwrap());
    draft.lifecycle_mut().queued_submission_fingerprint = Some(hex::encode(hasher.finalize()));

    let errors = draft
        .revalidate_queued_before_submission()
        .expect_err("a pre-fix queued fingerprint must not match the fixed serializer");
    assert!(
        errors.iter().any(|(field, message)| field == "queued_submission_fingerprint"
            && message == "Submission fields changed after the return was queued; review the return and queue it again"),
        "{errors:?}"
    );
    assert_eq!(draft.lifecycle().status, FilingStatus::Draft);
    let visible = draft
        .lifecycle()
        .submission_error
        .as_deref()
        .unwrap_or_default();
    assert!(
        visible.contains("Submission blocked by queue revalidation")
            && visible.contains("review the return and queue it again"),
        "{visible}"
    );
    assert!(
        draft.lifecycle().submission_claim_token.is_none(),
        "the refusal happens before a submission claim or transport send"
    );
}

#[allow(dead_code)]
pub(crate) fn check_sample(
    stem: &str,
    form_id: &str,
    plaintext: &str,
    official_encrypt_sha256: &str,
) {
    let layout = official_xml::layout(form_id).expect("official layout");
    check_sample_with_layout(stem, layout, plaintext, official_encrypt_sha256);
}

#[allow(dead_code)]
pub(crate) fn check_sample_with_layout(
    stem: &str,
    layout: &official_xml::OfficialLayout,
    plaintext: &str,
    official_encrypt_sha256: &str,
) {
    let fields = official_xml::read(layout, plaintext).expect("sample follows the official layout");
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

    let dir = samples_dir();
    let plain_path = dir.join(format!("{stem}.plain.xml"));
    let iaf_path = dir.join(format!("{stem}.iaf.xml"));
    let updating = std::env::var_os("UPDATE_SAMPLE_PAYLOADS").is_some();
    if updating {
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(&plain_path, plaintext).unwrap();
        std::fs::write(&iaf_path, &encrypted).unwrap();
    }

    let official_plain_path = dir.join(format!("{stem}.official.xml"));
    let official_plain =
        std::fs::read_to_string(&official_plain_path).expect("missing official sample plaintext");
    assert_eq!(
        plaintext, official_plain,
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
    let committed =
        std::fs::read_to_string(&plain_path).expect("missing committed sample plaintext");
    assert_eq!(
        committed, plaintext,
        "{stem}: serializer output changed; rerun with UPDATE_SAMPLE_PAYLOADS=1 if intended"
    );
    assert_eq!(
        std::fs::read(&iaf_path).unwrap(),
        encrypted,
        "{stem}: encrypted sample is stale"
    );
}

/// One named print-map fixture. `sample` is stable because it becomes part of
/// the golden file name.
#[derive(Clone)]
pub struct PrintMapSample {
    pub slug: &'static str,
    pub sample: String,
    pub fields: BTreeMap<String, String>,
}

impl fmt::Debug for PrintMapSample {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("PrintMapSample")
            .field("slug", &self.slug)
            .field("sample", &self.sample)
            .field("fields_len", &self.fields.len())
            .finish()
    }
}

/// The frozen sheet slug an official sample stem uses.
fn frozen_slug_for_sample(stem: &str) -> &'static str {
    let prefix = stem.split('-').next().unwrap_or(stem);
    match prefix {
        "0605" => "0605-1999",
        "0619E" => "0619e-2018",
        "0619F" => "0619f-2018",
        "1600WP" => "1600wp-2010",
        "1600PT" => "1600-pt-2018",
        "1600VT" => "1600-vt-2018",
        "1601C" => "1601c-2018",
        "1601EQ" => "1601eq-2019",
        "1601FQ" => "1601-fq-2020",
        "1602Q" => "1602q-2019",
        "1603Q" => "1603q-2018",
        "1604C" => "1604c-2018",
        "1604E" => "1604e-2018",
        "1604F" => "1604f-2018",
        "1606" => "1606-2018",
        "1700" => "1700-2018",
        "1701" => "1701-2018",
        "1701A" => "1701a-2018",
        "1701MS" => "1701ms-2024",
        "1701Q" => "1701q-2018",
        "1702EX" => "1702ex-2018",
        "1702MX" => "1702mx-2018c",
        "1702Q" => "1702q-2018",
        "1702RT" => "1702rt-2018c",
        "1706" => "1706-2018",
        "1707" => "1707-2021",
        "1707A" => "1707a-2021",
        "1800" => "1800-2018",
        "1801" => "1801-2018",
        "2000" => "2000-dst-2018",
        "2000OT" => "2000-ot-2018",
        "2200A" => "2200a-2020",
        "2200AN" => "2200an-2018",
        "2200C" => "2200c-2018",
        "2200M" => "2200m-2018",
        "2200P" => "2200p-2020",
        "2200S" => "2200s-2018",
        "2200T" => "2200t-2020",
        "2550M" => "2550m-2007",
        "2550Q" => "2550q-2024",
        "2551Q" => "2551q-2018",
        "2552" => "2552-2018",
        "2553" => "2553-1999",
        other => panic!("unmapped sample stem prefix {other} ({stem})"),
    }
}

fn official_print_samples() -> Vec<PrintMapSample> {
    use bir_core::forms::queueable::QueueableForm;

    let samples: Vec<(&'static str, BTreeMap<String, String>)> = vec![
        (
            "1600PT-062025",
            sample_payloads::form_1600pt::sample_1600pt().to_print_field_map(),
        ),
        (
            "1600PT-072025",
            sample_payloads::form_1600pt::sample_1600pt_private().to_print_field_map(),
        ),
        (
            "1600PT-082025",
            sample_payloads::form_1600pt::sample_1600pt_other_atcs().to_print_field_map(),
        ),
        (
            "1600VT-062025",
            sample_payloads::form_1600vt::sample_1600vt().to_print_field_map(),
        ),
        (
            "1600VT-072025",
            sample_payloads::form_1600vt::sample_1600vt_private().to_print_field_map(),
        ),
        (
            "1600VT-082025",
            sample_payloads::form_1600vt::sample_1600vt_other_atcs().to_print_field_map(),
        ),
        (
            "1601C-062025",
            sample_payloads::form_1601c::sample_1601c().to_print_field_map(),
        ),
        (
            "1601EQ-2025Q1",
            sample_payloads::form_1601eq::sample_1601eq().to_print_field_map(),
        ),
        (
            "1601FQ-2025Q2",
            sample_payloads::form_1601fq::sample_1601fq().to_print_field_map(),
        ),
        (
            "1602Q-2025Q3",
            sample_payloads::form_1602q::sample_1602q().to_print_field_map(),
        ),
        (
            "1603Q-2025Q3",
            sample_payloads::form_1603q::sample_1603q().to_print_field_map(),
        ),
        (
            "1604C-2025",
            sample_payloads::form_1604c::sample_1604c().to_print_field_map(),
        ),
        (
            "1604E-2025",
            sample_payloads::form_1604e::sample_1604e().to_print_field_map(),
        ),
        (
            "1604F-2025",
            sample_payloads::form_1604f::sample_1604f().to_print_field_map(),
        ),
        (
            "1606-06152025_T123456",
            sample_payloads::form_1606::sample_1606().to_print_field_map(),
        ),
        (
            "1700-2025",
            sample_payloads::form_1700::sample_1700().to_print_field_map(),
        ),
        (
            "1700-2025-joint",
            sample_payloads::form_1700::sample_1700_joint().to_print_field_map(),
        ),
        (
            "1700-2025-others",
            sample_payloads::form_1700::sample_1700_others().to_print_field_map(),
        ),
        (
            "1701A-122025",
            sample_payloads::form_1701a::sample_1701a().to_print_field_map(),
        ),
        (
            "1701A-122025-joint",
            sample_payloads::form_1701a::sample_1701a_joint().to_print_field_map(),
        ),
        (
            "1701A-122025-joint-many",
            sample_payloads::form_1701a::sample_1701a_joint_many().to_print_field_map(),
        ),
        (
            "1701A-122025-joint-more",
            sample_payloads::form_1701a::sample_1701a_joint_more().to_print_field_map(),
        ),
        (
            "1701A-122025-more",
            sample_payloads::form_1701a::sample_1701a_more().to_print_field_map(),
        ),
        (
            "1701MS-122025",
            sample_payloads::form_1701ms::sample_1701ms().to_print_field_map(),
        ),
        (
            "1701MS-122025-special",
            sample_payloads::form_1701ms::sample_1701ms_special().to_print_field_map(),
        ),
        (
            "1702EX-122025",
            sample_payloads::form_1702ex::sample_1702ex().to_print_field_map(),
        ),
        (
            "1702EX-122025-popups",
            sample_payloads::form_1702ex::sample_1702ex_popups().to_print_field_map(),
        ),
        (
            "1702MX-0625-fiscal",
            sample_payloads::form_1702mx::sample_1702mx_fiscal().to_print_field_map(),
        ),
        (
            "1702MX-1225",
            sample_payloads::form_1702mx::sample_1702mx().to_print_field_map(),
        ),
        (
            "1702MX-1225-sched6",
            sample_payloads::form_1702mx::sample_1702mx_schedule_6_rows().to_print_field_map(),
        ),
        (
            "1702Q-2025Q2",
            sample_payloads::form_1702q::sample_1702q().to_print_field_map(),
        ),
        (
            "1702RT-122025-more",
            sample_payloads::form_1702rt::sample_1702rt_more_rows().to_print_field_map(),
        ),
        (
            "1706-03152025_T123456",
            sample_payloads::form_1706::sample_1706().to_print_field_map(),
        ),
        (
            "1707-06302025",
            sample_payloads::form_1707::sample_1707().to_print_field_map(),
        ),
        (
            "1707-07152025",
            sample_payloads::form_1707::sample_1707_with_popups().to_print_field_map(),
        ),
        (
            "1707-08292025",
            sample_payloads::form_1707::sample_1707_many_rows().to_print_field_map(),
        ),
        (
            "1707A-12312023",
            sample_payloads::form_1707a::sample_1707a_many_rows().to_print_field_map(),
        ),
        (
            "1707A-12312024",
            sample_payloads::form_1707a::sample_1707a_with_popup().to_print_field_map(),
        ),
        (
            "1707A-12312025",
            sample_payloads::form_1707a::sample_1707a().to_print_field_map(),
        ),
        (
            "1800-03102025",
            sample_payloads::form_1800::sample_1800().to_print_field_map(),
        ),
        (
            "1800-03112025",
            sample_payloads::form_1800::sample_1800_many_rows().to_print_field_map(),
        ),
        (
            "1801-06052025",
            sample_payloads::form_1801::sample_1801().to_print_field_map(),
        ),
        (
            "1801-09152025",
            sample_payloads::form_1801::sample_1801_with_tax_and_added_rows().to_print_field_map(),
        ),
        (
            "1801-09162025",
            sample_payloads::form_1801::sample_1801_many_rows().to_print_field_map(),
        ),
        (
            "2000-062025",
            sample_payloads::form_2000::sample_2000().to_print_field_map(),
        ),
        (
            "2000OT-06152025",
            sample_payloads::form_2000ot::sample_2000ot().to_print_field_map(),
        ),
        (
            "2000OT-06162025",
            sample_payloads::form_2000ot::sample_2000ot_shares().to_print_field_map(),
        ),
        (
            "2200A-03142025",
            sample_payloads::form_2200a::sample_2200a().to_print_field_map(),
        ),
        (
            "2200AN-06302025",
            sample_payloads::form_2200an::sample_2200an().to_print_field_map(),
        ),
        (
            "2200C-06302025",
            sample_payloads::form_2200c::sample_2200c().to_print_field_map(),
        ),
        (
            "2200M-03132025",
            sample_payloads::form_2200m::sample_2200m_many_rows().to_print_field_map(),
        ),
        (
            "2200M-03142025",
            sample_payloads::form_2200m::sample_2200m().to_print_field_map(),
        ),
        (
            "2200P-03132025",
            sample_payloads::form_2200p::sample_2200p_many_rows().to_print_field_map(),
        ),
        (
            "2200P-03142025",
            sample_payloads::form_2200p::sample_2200p().to_print_field_map(),
        ),
        (
            "2200S-06292025",
            sample_payloads::form_2200s::sample_2200s_many_rows().to_print_field_map(),
        ),
        (
            "2200S-06302025",
            sample_payloads::form_2200s::sample_2200s().to_print_field_map(),
        ),
        (
            "2200T-03142025",
            sample_payloads::form_2200t::sample_2200t().to_print_field_map(),
        ),
        (
            "2550M-062022",
            sample_payloads::form_2550m::sample_2550m().print_field_map(),
        ),
        (
            "2551Q-122025Q1",
            sample_payloads::form_2551q::sample_2551q().to_print_field_map(),
        ),
        (
            "2552-03142025",
            sample_payloads::form_2552::sample_2552().print_field_map(),
        ),
        (
            "2553-122025Q1",
            sample_payloads::form_2553::sample_2553().to_print_field_map(),
        ),
        (
            "0605-12312025090203",
            sample_payloads::form_0605::sample_0605().print_field_map(),
        ),
        (
            "1701-122025",
            sample_payloads::form_1701::sample_1701().to_print_field_map(),
        ),
        (
            "1701-122025-joint",
            sample_payloads::form_1701::sample_1701_joint().to_print_field_map(),
        ),
        (
            "1701Q-2025Q2",
            sample_payloads::form_1701q::sample_1701q().to_print_field_map(),
        ),
        (
            "1702RT-122025",
            sample_payloads::form_1702rt::sample_1702rt().to_print_field_map(),
        ),
        (
            "1702RT-122025-small-loss",
            sample_payloads::form_1702rt::sample_1702rt_small_loss().to_print_field_map(),
        ),
        (
            "2550M-072022",
            sample_payloads::form_2550m::sample_2550m_schedule_1().print_field_map(),
        ),
        (
            "2550M-082022",
            sample_payloads::form_2550m::sample_2550m_capital_goods().print_field_map(),
        ),
        (
            "2550M-092022",
            sample_payloads::form_2550m::sample_2550m_credits().print_field_map(),
        ),
        (
            "2550Q-122025Q1",
            sample_payloads::form_2550q::sample_2550q().to_print_field_map(),
        ),
        (
            "2550Q-122025Q1-schedules",
            sample_payloads::form_2550q::sample_2550q_schedules().to_print_field_map(),
        ),
        (
            "2550Q-122025Q1-specify",
            sample_payloads::form_2550q::sample_2550q_specify().to_print_field_map(),
        ),
        (
            "0619E-062025",
            sample_payloads::form_0619e::sample_0619e().print_field_map(),
        ),
        (
            "0619F-062025WF",
            sample_payloads::form_0619f::sample_0619f().print_field_map(),
        ),
        (
            "1600WP-06152025",
            sample_payloads::form_1600wp::sample_two_atcs().print_field_map(),
        ),
        (
            "1600WP-07012025",
            sample_payloads::form_1600wp::sample_one_atc().print_field_map(),
        ),
        (
            "1600WP-08312025",
            sample_payloads::form_1600wp::sample_no_atc().print_field_map(),
        ),
        (
            "2552-03122025",
            sample_payloads::form_2552::sample_2552_add_more().print_field_map(),
        ),
    ];
    samples
        .into_iter()
        .map(|(sample, fields)| PrintMapSample {
            slug: frozen_slug_for_sample(sample),
            sample: sample.to_string(),
            fields,
        })
        .collect()
}

fn print_2307_joins() -> Vec<(String, Vec<String>)> {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../html-frozen/2307-2018/writer-cells.json");
    let text = std::fs::read_to_string(path).expect("2307 writer-cells");
    let json: serde_json::Value = serde_json::from_str(&text).expect("2307 writer-cells json");
    json["joins"]
        .as_array()
        .expect("2307 joins")
        .iter()
        .map(|join| {
            let key = join["writer_key"].as_str().expect("writer_key").to_string();
            let mut ids: Vec<String> = join
                .get("html_ids")
                .and_then(|ids| ids.as_array())
                .map(|ids| {
                    ids.iter()
                        .map(|id| id.as_str().expect("html id").to_string())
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

fn print_2307_comb_capacity(html: &str, cell: &str) -> Option<usize> {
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

fn print_2307_filler(capacity: Option<usize>) -> String {
    match capacity {
        Some(cap) => "Q".repeat(cap),
        None => "QQQ".to_string(),
    }
}

fn encode_index(mut index: usize, len: usize) -> String {
    let mut chars = vec!['A'; len];
    for pos in (0..len).rev() {
        chars[pos] = char::from(b'A' + (index % 26) as u8);
        index /= 26;
    }
    chars.into_iter().collect()
}

fn print_2307_samples() -> Vec<PrintMapSample> {
    let html_path =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../html-frozen/2307-2018/index.html");
    let html = std::fs::read_to_string(html_path).expect("2307 frozen html");
    let joins = print_2307_joins();
    let mut out = Vec::new();

    for (key, ids) in &joins {
        let first = ids.first().cloned().unwrap_or_default();
        let value = print_2307_filler(print_2307_comb_capacity(&html, &first));
        let mut fields = BTreeMap::new();
        fields.insert(key.clone(), value);
        out.push(PrintMapSample {
            slug: "2307-2018",
            sample: format!("2307-column-{key}"),
            fields,
        });
    }

    let mut fields = BTreeMap::new();
    for (index, (key, ids)) in joins.iter().enumerate() {
        let first = ids.first().cloned().unwrap_or_default();
        let len = print_2307_comb_capacity(&html, &first).unwrap_or(3).min(5);
        fields.insert(key.clone(), encode_index(index, len));
    }
    out.push(PrintMapSample {
        slug: "2307-2018",
        sample: "2307-columns-all-together".to_string(),
        fields,
    });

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
    out.push(PrintMapSample {
        slug: "2307-2018",
        sample: "2307-columns-proof".to_string(),
        fields,
    });

    out
}

fn tin_branch_profile(branch: &str) -> TaxpayerProfile {
    serde_json::from_value(serde_json::json!({
        "id": null,
        "tin": { "segment1": "000", "segment2": "123", "segment3": "453", "branch": branch },
        "rdo_code": "044",
        "full_name": "SANTOS, JUANA",
        "registered_address": "123 RIZAL AVE, MAKATI CITY",
        "zip_code": "1200",
        "phone": "09171234567",
        "email": "juana.santos@example.test",
        "line_of_business": "SERVICES",
        "default_form_type": "2000"
    }))
    .expect("tin branch profile")
}

fn shaped_tin_profile(tin1: &str, tin2: &str, tin3: &str, branch: &str) -> TaxpayerProfile {
    let mut profile = tin_branch_profile(branch);
    profile.tin.segment1 = tin1.to_string();
    profile.tin.segment2 = tin2.to_string();
    profile.tin.segment3 = tin3.to_string();
    profile
}

fn tin_branch_maps(profile: &TaxpayerProfile) -> Vec<(&'static str, BTreeMap<String, String>)> {
    use bir_core::forms::form_1707a::Form1707ADraft;
    use bir_core::forms::form_2000::Form2000Draft;
    use bir_core::forms::form_2200a::Form2200ADraft;
    use bir_core::forms::form_2200an::Form2200ANDraft;
    use bir_core::forms::form_2200c::Form2200CDraft;
    use bir_core::forms::form_2200p::Form2200PDraft;
    use bir_core::forms::form_2200s::Form2200SDraft;
    use bir_core::forms::queueable::QueueableForm;

    vec![
        (
            "2200s-2018",
            Form2200SDraft::new_from_profile(profile, 2025, 3).print_field_map(),
        ),
        (
            "2200an-2018",
            Form2200ANDraft::new_from_profile(profile, 2025, 3).print_field_map(),
        ),
        (
            "1707a-2021",
            Form1707ADraft::new_from_profile(profile, 2025, 1).print_field_map(),
        ),
        (
            "2200a-2020",
            Form2200ADraft::new_from_profile(profile, 2025, 3).print_field_map(),
        ),
        (
            "2200p-2020",
            Form2200PDraft::new_from_profile(profile, 2025, 3).print_field_map(),
        ),
        (
            "2200c-2018",
            Form2200CDraft::new_from_profile(profile, 2025).print_field_map(),
        ),
        (
            "2000-dst-2018",
            Form2000Draft::new_from_profile(profile, 2025, 3).print_field_map(),
        ),
    ]
}

fn tin_branch_samples() -> Vec<PrintMapSample> {
    let mut out = Vec::new();
    for branch in ["", "1", "001", "123", "1234", "12345"] {
        let label = if branch.is_empty() {
            "none".to_string()
        } else {
            branch.to_string()
        };
        for (slug, fields) in tin_branch_maps(&tin_branch_profile(branch)) {
            out.push(PrintMapSample {
                slug,
                sample: format!("tin-branch-{label}"),
                fields,
            });
        }
    }
    for (label, profile) in [
        ("partial", shaped_tin_profile("123", "456", "78", "")),
        ("empty", shaped_tin_profile("", "", "", "")),
    ] {
        for (slug, fields) in tin_branch_maps(&profile) {
            out.push(PrintMapSample {
                slug,
                sample: format!("tin-{label}"),
                fields,
            });
        }
    }
    out
}

/// Every print-map sample the transitional golden harness covers: the 79
/// official upload samples, 2307's unfiled certificate sample and its column
/// isolation payloads, and the TIN/branch shapes pinned by the HTML tests.
pub fn print_map_samples() -> Vec<PrintMapSample> {
    let mut out = official_print_samples();
    out.push(PrintMapSample {
        slug: "2307-2018",
        sample: "2307-certificate".to_string(),
        fields: sample_payloads::form_2307::sample_2307().to_print_field_map(),
    });
    out.extend(print_2307_samples());
    out.extend(tin_branch_samples());
    out
}

/// 1601FQ with eight Part II rows: rows 7 and 8 continue past the six the
/// sheet prints, each with its ATC, tax base, rate and tax withheld.
fn sample_1601fq_more_rows() -> BTreeMap<String, String> {
    let mut draft = sample_payloads::form_1601fq::sample_1601fq();
    // Popup positions not yet on the return.
    for index in [1, 3, 4] {
        draft.add_atc(index).expect("a 1601FQ ATC");
    }
    for (row, base) in draft
        .schedule
        .iter_mut()
        .filter(|row| row.tax_base == 0.0)
        .zip([60_000.0, 70_000.0, 80_000.0])
    {
        row.tax_base = base;
    }
    draft.recompute();
    draft.to_print_field_map()
}

/// The print-map samples plus samples that only continuation tests read:
/// returns with more schedule rows than their sheets print (1601FQ's eight
/// Part II rows).
pub fn continuation_samples() -> Vec<PrintMapSample> {
    let mut out = print_map_samples();
    out.push(PrintMapSample {
        slug: "1601-fq-2020",
        sample: "1601FQ-2025Q2-eight-rows".to_string(),
        fields: sample_1601fq_more_rows(),
    });
    out
}

/// The named print-map sample used by the transitional golden harness.
pub fn print_map_sample(slug: &str, sample: &str) -> Option<PrintMapSample> {
    print_map_samples()
        .into_iter()
        .find(|fixture| fixture.slug == slug && fixture.sample == sample)
}

/// Fill the embedded sheet for one named print-map sample.
///
/// This is the committed fixture entry point for native renderers and PDF
/// generators: pass the same slug/sample pair used by the golden harness and
/// receive the ready-to-layout `FilledSheet`, with no local adapter or HTML
/// writer input conversion.
pub fn filled_print_map_sample(
    slug: &str,
    sample: &str,
) -> Result<bir_sheet::FilledSheet, bir_sheet::SheetDataError> {
    let fixture = print_map_sample(slug, sample).ok_or_else(|| {
        bir_sheet::SheetDataError::Validation(format!(
            "unknown print-map sample {sample} for sheet {slug}"
        ))
    })?;
    let sheet = bir_sheet::embedded_sheet(fixture.slug)?;
    bir_sheet::fill_sheet(&sheet, &fixture.fields)
}
