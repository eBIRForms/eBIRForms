//! Positional comparison of every sample plaintext against the real-mshta
//! pre-encryption captures in `crates/bir-core/tests/mshta-oracle/` (see
//! PROVENANCE.md there). Every `<stem>.mshta.xml` is a capture of the
//! official eBIRForms package running in real Windows mshta, offline,
//! with BIR hosts null-routed in the hosts file, the WinINET proxy on
//! a dead port, upload binaries replaced by log-only stubs, and HTTP
//! objects stubbed in the harness copies, driven by the fixture steps. No emulator output is
//! oracle evidence: a fixture without a clean real capture has no file
//! here and is instead named in the UNPROVEN table below, which the test
//! reports on every run and whose exact length is asserted, so it can
//! never pass silently.
//!
//! Key sequences must match exactly. Values may diverge only for keys on
//! the ALLOWLIST below. Both lists only ever shrink: a fix must remove
//! its keys, and the test fails if an allowlisted key stops diverging or
//! an unproven fixture gains a capture without the table being updated.

/// (stem, key) pairs permitted to diverge from the mshta capture today.
/// Empty: the fixed-driver validation-successful captures of the 1701A
/// fixtures proved the reload-bookkeeping keys (`txtDisabledOnSave` /
/// `txtEnabledOnSave`) empty in correct official operation - the populated
/// lists of the first sweep were artifacts of unvalidated, mis-driven
/// captures. buwiz's empty serialization is correct.
const ALLOWLIST: &[(&str, &str)] = &[];

/// Fixtures with no clean real-mshta capture today. Each row names the
/// fixture and the reason its captures are not evidence of correctly
/// driven official behavior. The rows are printed with `eprintln!` on
/// every run - visible in failing output and with `--nocapture` - and,
/// critically, the accounting is exact: the sample/capture/UNPROVEN
/// counts must match and any capture appearing for a listed fixture
/// fails the test, so the table can never pass silently.
const UNPROVEN: &[(&str, &str)] = &[
    (
        "1702RT-122025",
        "the harness-instrumented copy throws repeated init-time script          errors even with zero fixture steps, so no driven capture reaches the          save point; the pristine page itself loads cleanly. The init-time          trigger is not isolated; see docs/proof/1702rt-0605-1707-oracle/README.md",
    ),
    (
        "1702RT-122025-more",
        "same harness-copy init-time failure as 1702RT-122025; whether a          hand-driven user run hits any error is not shown either way — the          blocker for machine captures is the driver, issue #832",
    ),
];

fn parse_records(xml: &str) -> Result<Vec<(String, String)>, String> {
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
            return Err(format!("div body without '=': {body:?}"));
        };
        let key = &body[..eq];
        let after = &body[eq + 1..];
        let suffix = format!("{key}=");
        let val = after.strip_suffix(&suffix).unwrap_or(after);
        out.push((key.to_string(), val.to_string()));
    }
    Ok(out)
}

#[test]
fn plaintext_matches_mshta_capture_beyond_the_allowlist() {
    let base = concat!(env!("CARGO_MANIFEST_DIR"), "/tests");
    let oracle_dir = format!("{base}/mshta-oracle");
    let mut capture_files: Vec<_> = std::fs::read_dir(&oracle_dir)
        .unwrap()
        .filter_map(|e| e.ok())
        .filter(|e| e.file_name().to_string_lossy().ends_with(".mshta.xml"))
        .collect();
    capture_files.sort_by_key(|e| e.file_name());

    let mut sample_stems: Vec<String> = std::fs::read_dir(format!("{base}/sample-payloads"))
        .unwrap()
        .filter_map(|e| e.ok())
        .filter_map(|e| {
            let n = e.file_name().to_string_lossy().to_string();
            n.strip_suffix(".plain.xml").map(|s| s.to_string())
        })
        .collect();
    sample_stems.sort();

    let capture_stems: Vec<String> = capture_files
        .iter()
        .map(|e| {
            e.file_name()
                .to_string_lossy()
                .strip_suffix(".mshta.xml")
                .unwrap()
                .to_string()
        })
        .collect();

    // Every capture must have a sample and every sample a capture or an
    // UNPROVEN row: exact accounting, nothing skipped silently.
    let mut failures = String::new();
    let unproven_stems: std::collections::BTreeSet<&str> =
        UNPROVEN.iter().map(|(s, _)| *s).collect();
    for stem in &capture_stems {
        if !sample_stems.contains(stem) {
            failures.push_str(&format!(
                "{stem}: capture has no sample plaintext
"
            ));
        }
        if unproven_stems.contains(stem.as_str()) {
            failures.push_str(&format!(
                "{stem}: has a capture but is still listed in UNPROVEN - remove the row
"
            ));
        }
    }
    for stem in &sample_stems {
        if !capture_stems.contains(stem) && !unproven_stems.contains(stem.as_str()) {
            failures.push_str(&format!(
                "{stem}: sample has neither a capture nor an UNPROVEN row
"
            ));
        }
    }
    let expected_samples = capture_stems.len() + UNPROVEN.len();
    assert_eq!(
        sample_stems.len(),
        expected_samples,
        "sample count {} != captures {} + unproven {}",
        sample_stems.len(),
        capture_stems.len(),
        UNPROVEN.len()
    );

    if !UNPROVEN.is_empty() {
        let mut report = String::from(
            "fixtures without a clean real-mshta capture (UNPROVEN):
",
        );
        for (stem, reason) in UNPROVEN {
            report.push_str(&format!(
                "  {stem}: {reason}
"
            ));
        }
        eprintln!("{report}");
    }

    let allowed: std::collections::BTreeSet<(&str, &str)> = ALLOWLIST.iter().copied().collect();
    let mut hit: std::collections::BTreeSet<(String, String)> = Default::default();

    for entry in capture_files {
        let fname = entry.file_name().to_string_lossy().to_string();
        let stem = fname.strip_suffix(".mshta.xml").unwrap().to_string();
        let plain_path = format!("{base}/sample-payloads/{stem}.plain.xml");
        let plain_raw = std::fs::read_to_string(&plain_path)
            .unwrap_or_else(|e| panic!("{stem}: cannot read sample plaintext: {e}"));
        let oracle_raw = std::fs::read_to_string(entry.path())
            .unwrap_or_else(|e| panic!("{stem}: cannot read capture: {e}"));
        let oracle = parse_records(&oracle_raw)
            .unwrap_or_else(|e| panic!("{stem}: capture parse failure: {e}"));
        let plain = parse_records(&plain_raw)
            .unwrap_or_else(|e| panic!("{stem}: sample plaintext parse failure: {e}"));
        let okeys: Vec<_> = oracle.iter().map(|(k, _)| k).collect();
        let pkeys: Vec<_> = plain.iter().map(|(k, _)| k).collect();
        if okeys != pkeys {
            failures.push_str(&format!(
                "{stem}: key sequence differs from mshta capture
"
            ));
            continue;
        }
        for ((k, ov), (_, pv)) in oracle.iter().zip(plain.iter()) {
            if ov != pv {
                if allowed.contains(&(stem.as_str(), k.as_str())) {
                    hit.insert((stem.clone(), k.clone()));
                } else {
                    failures.push_str(&format!(
                        "{stem}: {k} capture={ov:?} buwiz={pv:?} (not allowlisted)
"
                    ));
                }
            }
        }
    }
    for entry in ALLOWLIST {
        if !hit.contains(&(entry.0.to_string(), entry.1.to_string())) {
            failures.push_str(&format!(
                "{}: {} no longer diverges - remove it from ALLOWLIST
",
                entry.0, entry.1
            ));
        }
    }
    assert!(failures.is_empty(), "{failures}");
}
