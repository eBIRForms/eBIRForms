//! Positional comparison of every sample plaintext against the official
//! oracle evidence (see `crates/bir-core/tests/mshta-oracle/PROVENANCE.md`):
//! the real-mshta pre-encryption capture for fixtures whose capture is clean,
//! the corrected `<stem>.oracle.xml` (official scripts executed through
//! tools/official-xml/runtime.js driven by the fixture steps) for fixtures
//! whose mshta capture is corrupted by documented driving/validation/script
//! failures of the sweep itself.
//!
//! Key sequences must match exactly - the sweep proved 78/79 key-sequence
//! equality and every key-sequence defect class is already fixed. Values may
//! diverge only for keys on the ALLOWLIST below, each annotated with its
//! triage cluster. The list only ever shrinks: a fix must remove its keys,
//! and the test fails if an allowlisted key stops diverging.

/// (stem, key) pairs permitted to diverge from the mshta oracle today.
const ALLOWLIST: &[(&str, &str)] = &[
    // The one documented accepted difference: the official application records
    // which inputs were enabled/disabled after its validate-and-lock flow into
    // these UI-reload bookkeeping keys (BIR-Form1701A.hta lines 5097-5120: the
    // lists are built from $(".disabledInputs")/enabledInputs classes that only
    // exist after validation marks them). buwiz writes the keys empty - key
    // sequence parity holds, and the values are reload-time UI state with no
    // filing semantic; faithful reproduction requires porting the form's entire
    // enablement flow. Real-mshta evidence: the sweep's successful-save captures
    // carry the populated lists (issue #815).
    ("1701A-122025-joint", "frm1701A:txtDisabledOnSave"),
    ("1701A-122025-joint", "frm1701A:txtEnabledOnSave"),
    ("1701A-122025-joint-many", "frm1701A:txtDisabledOnSave"),
    ("1701A-122025-joint-many", "frm1701A:txtEnabledOnSave"),
    ("1701A-122025-joint-more", "frm1701A:txtDisabledOnSave"),
    ("1701A-122025-joint-more", "frm1701A:txtEnabledOnSave"),
];

fn parse_records(xml: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let mut rest = xml;
    while let Some(open) = rest.find("<div>") {
        rest = &rest[open + 5..];
        let Some(close) = rest.find("</div>") else {
            break;
        };
        let body = &rest[..close];
        rest = &rest[close + 6..];
        let Some(eq) = body.find('=') else {
            continue;
        };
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
        let stem: &'static str = Box::leak(
            fname
                .strip_suffix(".mshta.xml")
                .unwrap()
                .to_string()
                .into_boxed_str(),
        );
        let plain_path = format!("{base}/sample-payloads/{stem}.plain.xml");
        let Ok(plain_raw) = std::fs::read_to_string(&plain_path) else {
            continue;
        };
        let corrected = entry.path().with_file_name(format!("{stem}.oracle.xml"));
        let oracle_path = if corrected.exists() {
            corrected
        } else {
            entry.path()
        };
        let oracle_raw = std::fs::read_to_string(oracle_path).unwrap();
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
                    failures.push_str(&format!(
                        "{stem}: {k} oracle={ov:?} buwiz={pv:?} (not allowlisted)\n"
                    ));
                }
            }
        }
    }
    for entry in ALLOWLIST {
        if !hit.contains(&(entry.0.to_string(), entry.1.to_string())) {
            // Only count shrink-hits for fixtures that exist; report stale entries.
            failures.push_str(&format!(
                "{}: {} no longer diverges - remove it from ALLOWLIST\n",
                entry.0, entry.1
            ));
        }
    }
    assert!(failures.is_empty(), "{failures}");
}
