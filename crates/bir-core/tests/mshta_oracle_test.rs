//! Positional comparison of every sample plaintext against the real-mshta
//! pre-encryption oracle captured on Windows (the all-forms sweep, see
//! issue #815 and `crates/bir-core/tests/mshta-oracle/PROVENANCE.md`).
//!
//! Key sequences must match exactly - the sweep proved 78/79 key-sequence
//! equality and every key-sequence defect class is already fixed. Values may
//! diverge only for keys on the ALLOWLIST below, each annotated with its
//! triage cluster. The list only ever shrinks: a fix must remove its keys,
//! and the test fails if an allowlisted key stops diverging.

/// (stem, key) pairs permitted to diverge from the mshta oracle today.
const ALLOWLIST: &[(&str, &str)] = &[
    ("1601FQ-2025Q2", "frm1601FQ:txtCurrentPage"), // C: mshta harness artifact (proven, see issue #815)
    ("1604C-2025", "frm1604c:txt12"), // C: likely harness artifact - verify once then exclude
    ("1606-06152025_T123456", "frm1606:txtLess"), // A: txtLess comma-formatting
    ("1700-2025-others", "frm1700:txtPg1I26A"), // B: computation-chain round-amount gaps
    ("1700-2025-others", "frm1700:txtPg1I27A"), // B: computation-chain round-amount gaps
    ("1700-2025-others", "frm1700:txtPg1I28A"), // B: computation-chain round-amount gaps
    ("1700-2025-others", "frm1700:txtPg1I30A"), // B: computation-chain round-amount gaps
    ("1700-2025-others", "frm1700:txtPg1I35A"), // B: computation-chain round-amount gaps
    ("1700-2025-others", "frm1700:txtPg1I36"), // B: computation-chain round-amount gaps
    ("1700-2025-others", "frm1700:txtPg2I42A"), // B: computation-chain round-amount gaps
    ("1700-2025-others", "frm1700:txtPg2I44A"), // B: computation-chain round-amount gaps
    ("1700-2025-others", "frm1700:txtPg2I46A"), // B: computation-chain round-amount gaps
    ("1700-2025-others", "frm1700:txtPg2I47A"), // B: computation-chain round-amount gaps
    ("1700-2025-others", "frm1700:txtPg2I54A"), // B: computation-chain round-amount gaps
    ("1700-2025-others", "frm1700:txtPg2I58A"), // B: computation-chain round-amount gaps
    ("1700-2025-others", "frm1700:txtPg2I59A"), // B: computation-chain round-amount gaps
    ("1700-2025-others", "frm1700:txtPg2ISched1c_5AREG"), // B: computation-chain round-amount gaps
    ("1700-2025-others", "frm1700:txtPg2ISched1e_5ATW"), // B: computation-chain round-amount gaps
    ("1701-122025", "frm1701:rdoPg1I21TaxRateG"), // B: validation-cascade vs radio-serialization
    ("1701-122025", "frm1701:rdoPg1I6TaxpayerTypeC"), // B: validation-cascade vs radio-serialization
    ("1701-122025", "frm1701:rdoPg1I6TaxpayerTypeS"), // B: validation-cascade vs radio-serialization
    ("1701-122025", "frm1701:txtPg1I22ATaxDue"), // B: validation-cascade vs radio-serialization
    ("1701-122025", "frm1701:txtPg1I24ATaxPayable"), // B: validation-cascade vs radio-serialization
    ("1701-122025", "frm1701:txtPg1I26A"), // B: validation-cascade vs radio-serialization
    ("1701-122025", "frm1701:txtPg1I31ATotalAmtPyble"), // B: validation-cascade vs radio-serialization
    ("1701-122025", "frm1701:txtPg1I32AggregateAmtPyble"), // B: validation-cascade vs radio-serialization
    ("1701-122025", "frm1701:txtPg2IShed3_24A"), // B: validation-cascade vs radio-serialization
    ("1701-122025", "frm1701:txtPg2IShed3_25A"), // B: validation-cascade vs radio-serialization
    ("1701-122025", "frm1701:txtPg4ISc6_1A"), // B: validation-cascade vs radio-serialization
    ("1701-122025", "frm1701:txtPg4ISc6_5A"), // B: validation-cascade vs radio-serialization
    ("1701-122025-joint", "frm1701:chkPg2IShed2a_2Spouse"), // B: validation-cascade vs radio-serialization
    ("1701-122025-joint", "frm1701:rdoPg1I21TaxRateP"), // B: validation-cascade vs radio-serialization
    ("1701-122025-joint", "frm1701:rdoPg1I6TaxpayerTypeP"), // B: validation-cascade vs radio-serialization
    ("1701-122025-joint", "frm1701:rdoPg2I12TaxRateG"), // B: validation-cascade vs radio-serialization
    ("1701-122025-joint", "frm1701:rdoPg2I3SpouseTypeC"), // B: validation-cascade vs radio-serialization
    ("1701-122025-joint", "frm1701:rdoPg2I3SpouseTypeS"), // B: validation-cascade vs radio-serialization
    ("1701-122025-joint", "frm1701:txtPg1I22ATaxDue"), // B: validation-cascade vs radio-serialization
    ("1701-122025-joint", "frm1701:txtPg1I22BTaxDue"), // B: validation-cascade vs radio-serialization
    ("1701-122025-joint", "frm1701:txtPg1I24ATaxPayable"), // B: validation-cascade vs radio-serialization
    ("1701-122025-joint", "frm1701:txtPg1I24BTaxPayable"), // B: validation-cascade vs radio-serialization
    ("1701-122025-joint", "frm1701:txtPg1I26A"), // B: validation-cascade vs radio-serialization
    ("1701-122025-joint", "frm1701:txtPg1I26B"), // B: validation-cascade vs radio-serialization
    ("1701-122025-joint", "frm1701:txtPg1I31ATotalAmtPyble"), // B: validation-cascade vs radio-serialization
    ("1701-122025-joint", "frm1701:txtPg1I31BTotalAmtPyble"), // B: validation-cascade vs radio-serialization
    ("1701-122025-joint", "frm1701:txtPg1I32AggregateAmtPyble"), // B: validation-cascade vs radio-serialization
    ("1701-122025-joint", "frm1701:txtPg2IShed3_10B"), // B: validation-cascade vs radio-serialization
    ("1701-122025-joint", "frm1701:txtPg2IShed3_11B"), // B: validation-cascade vs radio-serialization
    ("1701-122025-joint", "frm1701:txtPg2IShed3_12B"), // B: validation-cascade vs radio-serialization
    ("1701-122025-joint", "frm1701:txtPg2IShed3_13B"), // B: validation-cascade vs radio-serialization
    ("1701-122025-joint", "frm1701:txtPg2IShed3_14B"), // B: validation-cascade vs radio-serialization
    ("1701-122025-joint", "frm1701:txtPg2IShed3_15B"), // B: validation-cascade vs radio-serialization
    ("1701-122025-joint", "frm1701:txtPg2IShed3_16B"), // B: validation-cascade vs radio-serialization
    ("1701-122025-joint", "frm1701:txtPg2IShed3_18B"), // B: validation-cascade vs radio-serialization
    ("1701-122025-joint", "frm1701:txtPg2IShed3_23B"), // B: validation-cascade vs radio-serialization
    ("1701-122025-joint", "frm1701:txtPg2IShed3_24B"), // B: validation-cascade vs radio-serialization
    ("1701-122025-joint", "frm1701:txtPg2IShed3_25B"), // B: validation-cascade vs radio-serialization
    ("1701-122025-joint", "frm1701:txtPg2IShed3_8B"), // B: validation-cascade vs radio-serialization
    ("1701-122025-joint", "frm1701:txtPg2IShed3_9B"), // B: validation-cascade vs radio-serialization
    ("1701-122025-joint", "frm1701:txtPg3IShed3_30A"), // B: validation-cascade vs radio-serialization
    ("1701-122025-joint", "frm1701:txtPg3IShed3_31A"), // B: validation-cascade vs radio-serialization
    ("1701-122025-joint", "frm1701:txtPg3IShed3_32A"), // B: validation-cascade vs radio-serialization
    ("1701-122025-joint", "frm1701:txtPg3IShed4_17dB"), // B: validation-cascade vs radio-serialization
    ("1701-122025-joint", "frm1701:txtPg3IShed4_18B"), // B: validation-cascade vs radio-serialization
    ("1701-122025-joint", "frm1701:txtPg3IShed4_1B"), // B: validation-cascade vs radio-serialization
    ("1701-122025-joint", "frm1701:txtPg3IShed4_2B"), // B: validation-cascade vs radio-serialization
    ("1701-122025-joint", "frm1701:txtPg3IShed5_4Amt"), // B: validation-cascade vs radio-serialization
    ("1701-122025-joint", "frm1701:txtPg3IShed5_4Desc"), // B: validation-cascade vs radio-serialization
    ("1701-122025-joint", "frm1701:txtPg3IShed5_6"), // B: validation-cascade vs radio-serialization
    ("1701-122025-joint", "frm1701:txtPg4ISc6_1A"), // B: validation-cascade vs radio-serialization
    ("1701-122025-joint", "frm1701:txtPg4ISc6_1B"), // B: validation-cascade vs radio-serialization
    ("1701-122025-joint", "frm1701:txtPg4ISc6_5A"), // B: validation-cascade vs radio-serialization
    ("1701-122025-joint", "frm1701:txtPg4ISc6_5B"), // B: validation-cascade vs radio-serialization
    ("1701-122025-joint", "frm1701:txtPg4IShed6_13D"), // B: validation-cascade vs radio-serialization
    ("1701-122025-joint", "frm1701:txtPg4IShed6_9A"), // B: validation-cascade vs radio-serialization
    ("1701-122025-joint", "frm1701:txtPg4IShed6_9B"), // B: validation-cascade vs radio-serialization
    ("1701-122025-joint", "frm1701:txtPg4IShed6_9D"), // B: validation-cascade vs radio-serialization
    ("1701-122025-joint", "frm1701:txtPg4IShed6_9E"), // B: validation-cascade vs radio-serialization
    ("1701A-122025-joint", "frm1701A:txtDisabledOnSave"), // A: txtDisabled/EnabledOnSave bookkeeping fields not serialized
    ("1701A-122025-joint", "frm1701A:txtEnabledOnSave"), // A: txtDisabled/EnabledOnSave bookkeeping fields not serialized
    ("1701A-122025-joint-many", "frm1701A:txtDisabledOnSave"), // A: txtDisabled/EnabledOnSave bookkeeping fields not serialized
    ("1701A-122025-joint-many", "frm1701A:txtEnabledOnSave"), // A: txtDisabled/EnabledOnSave bookkeeping fields not serialized
    ("1701A-122025-joint-more", "frm1701A:txtDisabledOnSave"), // A: txtDisabled/EnabledOnSave bookkeeping fields not serialized
    ("1701A-122025-joint-more", "frm1701A:txtEnabledOnSave"), // A: txtDisabled/EnabledOnSave bookkeeping fields not serialized
    ("1702Q-2025Q2", "frm1702q:txtTelNum"), // C: likely harness artifact - verify once then exclude
    ("1702RT-122025", "frm1702RT:txtPg1Pt3I23DebitMemoC1"), // A/B: popup formatting+uppercase; one key stack-space-suspect
    ("1702RT-122025", "frm1702RT:txtPg1Pt3I23DebitMemoC4Amount"), // A/B: popup formatting+uppercase; one key stack-space-suspect
    ("1702RT-122025", "frm1702RT:txtPg4Sc3AI4C6"), // A/B: popup formatting+uppercase; one key stack-space-suspect
    ("1702RT-122025-more", "frm1702RT:txtPg1Pt3I23DebitMemoC1"), // A/B: popup formatting+uppercase; one key stack-space-suspect
    ("1702RT-122025-more", "frm1702RT:txtPg1Pt3I23DebitMemoC4Amount"), // A/B: popup formatting+uppercase; one key stack-space-suspect
    ("1702RT-122025-more", "frm1702RT:txtPg4Sc5I8.4C2"), // A/B: popup formatting+uppercase; one key stack-space-suspect
    ("1706-03152025_T123456", "frm1706:txtFMVBIR"), // C: mshta harness artifact (proven, see issue #815)
    ("1706-03152025_T123456", "frm1706:txtFMVImprovements"), // C: mshta harness artifact (proven, see issue #815)
    ("1706-03152025_T123456", "frm1706:txtFMVLI"), // C: mshta harness artifact (proven, see issue #815)
    ("1706-03152025_T123456", "frm1706:txtFMVLand"), // C: mshta harness artifact (proven, see issue #815)
    ("1706-03152025_T123456", "frm1706:txtFMVZonal"), // C: mshta harness artifact (proven, see issue #815)
    ("2000-062025", "frm2000:sched1:txtTaxDue1"), // B: DST chain 2-peso gaps + schedule row activation
    ("2000-062025", "frm2000:sched1:txtTaxRate1"), // B: DST chain 2-peso gaps + schedule row activation
    ("2000-062025", "frm2000:sched1:txtTotalDue1"), // B: DST chain 2-peso gaps + schedule row activation
    ("2000-062025", "frm2000:txtTax14"), // B: DST chain 2-peso gaps + schedule row activation
    ("2000-062025", "frm2000:txtTax16"), // B: DST chain 2-peso gaps + schedule row activation
    ("2000-062025", "frm2000:txtTax18"), // B: DST chain 2-peso gaps + schedule row activation
    ("2200A-03142025", "frm2200Av2020:rdoCode"), // A: RDO key - arbitrate harness vs defect
    ("2200M-03132025", "frm2200M:rdoPg1Pt1I6RDO"), // A: RDO key - arbitrate harness vs defect
    ("2200M-03142025", "frm2200M:rdoPg1Pt1I6RDO"), // A: RDO key - arbitrate harness vs defect
    ("2200P-03132025", "frm2200P:rdoPg1Pt1I6RDO"), // A: RDO key - arbitrate harness vs defect
    ("2200P-03142025", "frm2200P:rdoPg1Pt1I6RDO"), // A: RDO key - arbitrate harness vs defect
    ("2200T-03142025", "frm2200Tv2020:rdoCode"), // A: RDO key - arbitrate harness vs defect
];

fn parse_records(xml: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let mut rest = xml;
    while let Some(open) = rest.find("<div>") {
        rest = &rest[open + 5..];
        let Some(close) = rest.find("</div>") else { break };
        let body = &rest[..close];
        rest = &rest[close + 6..];
        let Some(eq) = body.find('=') else { continue };
        let key = &body[..eq];
        let after = &body[eq + 1..];
        let suffix = format!("{key}=");
        let val = after.strip_suffix(&suffix).unwrap_or(after);
        out.push((key.to_string(), val.to_string()));
    }
    out
}

#[test]
fn plaintext_matches_mshta_oracle_beyond_the_allowlist() {
    let base = concat!(env!("CARGO_MANIFEST_DIR"), "/tests");
    let mut oracle_files: Vec<_> = std::fs::read_dir(format!("{base}/mshta-oracle"))
        .unwrap()
        .filter_map(|e| e.ok())
        .filter(|e| e.file_name().to_string_lossy().ends_with(".mshta.xml"))
        .collect();
    oracle_files.sort_by_key(|e| e.file_name());
    assert!(oracle_files.len() >= 79, "mshta oracle store incomplete");

    let allowed: std::collections::BTreeSet<(&str, &str)> = ALLOWLIST.iter().copied().collect();
    let mut hit: std::collections::BTreeSet<(String, String)> = Default::default();
    let mut failures = String::new();

    for entry in oracle_files {
        let fname = entry.file_name().to_string_lossy().to_string();
        let stem: &'static str = Box::leak(fname.strip_suffix(".mshta.xml").unwrap().to_string().into_boxed_str());
        let plain_path = format!("{base}/sample-payloads/{stem}.plain.xml");
        let Ok(plain_raw) = std::fs::read_to_string(&plain_path) else { continue };
        let oracle_raw = std::fs::read_to_string(entry.path()).unwrap();
        let oracle = parse_records(&oracle_raw);
        let plain = parse_records(&plain_raw);
        let okeys: Vec<_> = oracle.iter().map(|(k, _)| k).collect();
        let pkeys: Vec<_> = plain.iter().map(|(k, _)| k).collect();
        if okeys != pkeys {
            failures.push_str(&format!("{stem}: key sequence differs from mshta oracle\n"));
            continue;
        }
        for ((k, ov), (_, pv)) in oracle.iter().zip(plain.iter()) {
            if ov != pv {
                if allowed.contains(&(stem, k.as_str())) {
                    hit.insert((stem.to_string(), k.clone()));
                } else {
                    failures.push_str(&format!("{stem}: {k} oracle={ov:?} buwiz={pv:?} (not allowlisted)\n"));
                }
            }
        }
    }
    for entry in ALLOWLIST {
        if !hit.contains(&(entry.0.to_string(), entry.1.to_string())) {
            // Only count shrink-hits for fixtures that exist; report stale entries.
            failures.push_str(&format!("{}: {} no longer diverges - remove it from ALLOWLIST\n", entry.0, entry.1));
        }
    }
    assert!(failures.is_empty(), "{failures}");
}
