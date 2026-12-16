//! The WKWebView print oracle helper, end to end.
#![cfg(all(target_os = "macos", feature = "print-oracle"))]

use serde_json::Value;
use std::path::Path;
use std::process::{Command, Output};

fn run_oracle(output: &Path, filter: Option<&str>) -> Output {
    run_oracle_mode(output, filter, false)
}

fn run_blank_oracle(output: &Path, filter: Option<&str>) -> Output {
    run_oracle_mode(output, filter, true)
}

fn run_oracle_mode(output: &Path, filter: Option<&str>, blank: bool) -> Output {
    let mut command = Command::new(env!("CARGO_BIN_EXE_print-oracle"));
    // The v2 flag is explicit here: it is the production print_map -> preview_document_parts path.
    command.arg("--v2");
    if blank {
        command.arg("--blank");
    }
    command
        .arg(output)
        .env("BUWIZ_NO_KEYCHAIN", "1")
        .env("EBIR_TEST_ENV", "1")
        .env("BIR_AUTH_BYPASS", "1")
        .env("BIR_SFTP_DRY_RUN", "1")
        .env_remove("BIR_SFTP_LIVE");
    if let Some(filter) = filter {
        command.arg(filter);
    }
    command.output().expect("print-oracle runs")
}

fn manifest(output: &Path) -> Value {
    let json = std::fs::read_to_string(output.join("manifest.json")).expect("manifest is written");
    serde_json::from_str(&json).expect("manifest is JSON")
}

fn assert_success(output: &Output) {
    assert!(
        output.status.success(),
        "print-oracle failed\nstdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
}

fn pinned_blank_v2_manifest() -> Value {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("repo root")
        .join("docs/proof/print-oracle/blank-v2-manifest.json");
    let json = std::fs::read_to_string(&path).unwrap_or_else(|error| {
        let error = bir_core::logging::redact_secrets(&error.to_string());
        panic!("cannot read {}: {error}", path.display())
    });
    serde_json::from_str(&json).expect("committed blank v2 pins are JSON")
}

/// The macOS that renders this run, as `sw_vers` names it: (product version, build).
fn running_macos() -> (String, String) {
    let field = |flag: &str| {
        let output = Command::new("sw_vers")
            .arg(flag)
            .output()
            .expect("sw_vers runs");
        assert!(output.status.success(), "sw_vers {flag} failed");
        String::from_utf8(output.stdout)
            .expect("sw_vers prints UTF-8")
            .trim()
            .to_owned()
    };
    (field("-productVersion"), field("-buildVersion"))
}

/// Whether the raster pins apply to this run. They were rendered by one macOS WebKit build (`raster_macos`), and only
/// that build reproduces them; `Err` holds the line that says why they are not compared here.
fn raster_pins_apply(pinned: &Value, running: &(String, String)) -> Result<(), String> {
    let recorded = &pinned["raster_macos"];
    let version = recorded["product_version"]
        .as_str()
        .expect("the pins record raster_macos.product_version");
    let build = recorded["build"]
        .as_str()
        .expect("the pins record raster_macos.build");
    if version == running.0 && build == running.1 {
        Ok(())
    } else {
        Err(format!(
            "raster pins recorded on macOS {version} ({build}), this is macOS {} ({}): raster not compared",
            running.0, running.1
        ))
    }
}

/// Compares every pin exactly. What WebKit itself produces (`normalized_raster_sha256` and the values found in the
/// PDF text layer) is compared only on the recorded macOS build. Returns whether those were compared.
fn assert_blank_v2_pins_match(
    generated: &Value,
    pinned: &Value,
    running: &(String, String),
) -> bool {
    let rasters = match raster_pins_apply(pinned, running) {
        Ok(()) => true,
        Err(line) => {
            println!("{line}");
            false
        }
    };
    assert_eq!(generated["oracle"], "wkwebview-blank-v2");
    assert_eq!(generated["oracle"], pinned["oracle"]);
    assert_eq!(generated["samples"], pinned["samples"]);
    assert_eq!(generated["forms"], pinned["forms"]);
    let generated_artifacts = generated["artifacts"]
        .as_array()
        .expect("generated artifacts");
    let pinned_artifacts = pinned["artifacts"].as_array().expect("pinned artifacts");
    assert_eq!(generated_artifacts.len(), 44);
    assert_eq!(generated_artifacts.len(), pinned_artifacts.len());
    for (generated, pinned) in generated_artifacts.iter().zip(pinned_artifacts) {
        assert_eq!(generated["stem"], pinned["stem"]);
        for key in [
            "form_code",
            "slug",
            "html_sha256",
            "raster_width_px",
            "raster_height_px",
            "pages",
            "width_pt",
            "height_pt",
            "zero_default_values",
            "text_values_total",
        ] {
            assert_eq!(
                generated[key], pinned[key],
                "{} pin {key} drifted",
                generated["stem"]
            );
        }
        if rasters {
            for key in [
                "normalized_raster_sha256",
                "text_values_checked",
                "text_values_missing",
            ] {
                assert_eq!(
                    generated[key], pinned[key],
                    "{} pin {key} drifted",
                    generated["stem"]
                );
            }
        }
    }
    rasters
}

/// 44 blank pins with one raster and one HTML hash, recorded on macOS 26.5.2 (25F84).
fn pin_fixture(raster: &str, html: &str) -> Value {
    let artifacts: Vec<Value> = (0..44)
        .map(|index| {
            serde_json::json!({
                "stem": format!("form-{index}"),
                "form_code": "0605",
                "slug": format!("form-{index}"),
                "html_sha256": html,
                "normalized_raster_sha256": raster,
                "raster_width_px": 794,
                "raster_height_px": 1123,
                "pages": 1,
                "width_pt": 595.28,
                "height_pt": 841.89,
                "zero_default_values": 7,
                "text_values_total": 15,
                "text_values_checked": 15,
                "text_values_missing": [],
            })
        })
        .collect();
    serde_json::json!({
        "oracle": "wkwebview-blank-v2",
        "raster_macos": { "product_version": "26.5.2", "build": "25F84" },
        "samples": 44,
        "forms": 44,
        "artifacts": artifacts,
    })
}

#[test]
fn raster_pins_are_compared_only_on_the_recorded_macos_build() {
    let pinned = pin_fixture("raster-a", "html-a");
    let recorded = ("26.5.2".to_owned(), "25F84".to_owned());
    let other = ("26.6".to_owned(), "25G5".to_owned());

    // The recorded build compares the rasters: equal ones pass, a different one fails.
    assert!(assert_blank_v2_pins_match(
        &pin_fixture("raster-a", "html-a"),
        &pinned,
        &recorded
    ));
    let drifted = pin_fixture("raster-b", "html-a");
    assert!(
        std::panic::catch_unwind(|| assert_blank_v2_pins_match(&drifted, &pinned, &recorded))
            .is_err(),
        "a different raster on the recorded build fails"
    );

    // Another build leaves only the raster out, and says so.
    assert!(!assert_blank_v2_pins_match(&drifted, &pinned, &other));
    assert_eq!(
        raster_pins_apply(&pinned, &other),
        Err(
            "raster pins recorded on macOS 26.5.2 (25F84), this is macOS 26.6 (25G5): raster not compared"
                .to_owned()
        )
    );
    // A build that matches on the version alone is still another build.
    assert!(raster_pins_apply(&pinned, &("26.5.2".to_owned(), "25F85".to_owned())).is_err());
    // Every other pin is still compared there.
    let html_drifted = pin_fixture("raster-b", "html-b");
    assert!(
        std::panic::catch_unwind(|| assert_blank_v2_pins_match(&html_drifted, &pinned, &other))
            .is_err(),
        "a different page HTML fails on any build"
    );
}

#[test]
fn wkwebview_oracle_captures_one_official_sample() {
    let directory = tempfile::tempdir().expect("tempdir");
    let output = run_oracle(directory.path(), Some("2551Q-122025Q1"));
    assert_success(&output);
    let manifest = manifest(directory.path());
    assert_eq!(manifest["oracle"], "wkwebview-filled-v2");
    assert_eq!(manifest["samples"], 1);
    let artifact = &manifest["artifacts"][0];
    assert_eq!(artifact["stem"], "2551Q-122025Q1");
    assert!(artifact["pages"].as_u64().unwrap_or(0) > 0);
    assert!(artifact["content_bytes"].as_u64().unwrap_or(0) > 0);
    assert!(artifact["text_values_checked"].as_u64().unwrap_or(0) > 0);
    assert!(
        artifact["text_values_checked"].as_u64().unwrap_or(0)
            <= artifact["text_values_total"].as_u64().unwrap_or(0)
    );
    assert!(artifact["text_values"].is_array());
    assert!(artifact["text_values_missing"].is_array());
    assert!(directory.path().join("2551Q-122025Q1.pdf").is_file());
    assert!(directory.path().join("2551Q-122025Q1.html").is_file());
}

#[test]
fn wkwebview_blank_oracle_captures_one_empty_form() {
    let directory = tempfile::tempdir().expect("tempdir");
    let output = run_blank_oracle(directory.path(), Some("2551q-2018"));
    assert_success(&output);
    let manifest = manifest(directory.path());
    assert_eq!(manifest["oracle"], "wkwebview-blank-v2");
    assert_eq!(manifest["samples"], 1);
    assert_eq!(manifest["forms"], 1);
    let artifact = &manifest["artifacts"][0];
    assert_eq!(artifact["stem"], "2551q-2018");
    assert!(artifact["pages"].as_u64().unwrap_or(0) > 0);
    assert!(artifact["content_bytes"].as_u64().unwrap_or(0) > 0);
    assert!(artifact["text_values"].is_array());
    assert!(artifact["text_values_missing"].is_array());
    assert!(
        artifact["zero_default_values"].as_u64().unwrap_or(0) > 0,
        "the blank v2 print_map carries at least one official zero-default box"
    );
    assert!(directory.path().join("2551q-2018.pdf").is_file());
    assert!(directory.path().join("2551q-2018.html").is_file());
}

#[test]
#[ignore = "captures every official sample through WKWebView; run explicitly for oracle evidence"]
fn wkwebview_oracle_captures_every_form_sample() {
    let directory = oracle_evidence_dir();
    let output = run_oracle(&directory, None);
    assert_success(&output);
    let manifest = manifest(&directory);
    assert_eq!(manifest["samples"], 80);
    assert_eq!(manifest["forms"], 44);
    assert_eq!(manifest["artifacts"].as_array().map(Vec::len), Some(80));
    for artifact in manifest["artifacts"].as_array().expect("artifacts") {
        assert!(artifact["pages"].as_u64().unwrap_or(0) > 0);
        assert!(artifact["content_bytes"].as_u64().unwrap_or(0) > 0);
        assert!(artifact["text_values_checked"].as_u64().unwrap_or(0) > 0);
        assert!(
            artifact["text_values_checked"].as_u64().unwrap_or(0)
                <= artifact["text_values_total"].as_u64().unwrap_or(0)
        );
    }
    println!("full WKWebView oracle evidence: {}", directory.display());
}

#[test]
fn wkwebview_blank_v2_oracle_matches_committed_pins() {
    let directory = tempfile::tempdir().expect("tempdir");
    let output = run_blank_oracle(directory.path(), None);
    assert_success(&output);
    let generated = manifest(directory.path());
    assert_eq!(generated["samples"], 44);
    assert_eq!(generated["forms"], 44);
    assert_eq!(generated["artifacts"].as_array().map(Vec::len), Some(44));
    assert_blank_v2_pins_match(&generated, &pinned_blank_v2_manifest(), &running_macos());
}

fn oracle_evidence_dir() -> std::path::PathBuf {
    evidence_dir("print-oracle-evidence")
}

fn evidence_dir(name: &str) -> std::path::PathBuf {
    if let Some(target) = std::env::var_os("CARGO_TARGET_DIR") {
        let directory = std::path::PathBuf::from(target).join(name);
        if directory.exists() {
            std::fs::remove_dir_all(&directory).expect("old oracle evidence is removable");
        }
        std::fs::create_dir_all(&directory).expect("oracle evidence directory");
        return directory;
    }
    let directory = tempfile::tempdir().expect("tempdir");
    let path = directory.path().to_owned();
    std::mem::forget(directory);
    path
}
