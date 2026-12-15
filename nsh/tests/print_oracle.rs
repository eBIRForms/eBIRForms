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

fn assert_blank_v2_pins_match(generated: &Value, pinned: &Value) {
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
            "normalized_raster_sha256",
            "raster_width_px",
            "raster_height_px",
            "pages",
            "width_pt",
            "height_pt",
            "zero_default_values",
            "text_values_total",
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
    assert_blank_v2_pins_match(&generated, &pinned_blank_v2_manifest());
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
