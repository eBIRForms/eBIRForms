//! The WKWebView print oracle helper, end to end.
#![cfg(target_os = "macos")]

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

#[test]
fn wkwebview_oracle_captures_one_official_sample() {
    let directory = tempfile::tempdir().expect("tempdir");
    let output = run_oracle(directory.path(), Some("2551Q-122025Q1"));
    assert_success(&output);
    let manifest = manifest(directory.path());
    assert_eq!(manifest["oracle"], "wkwebview");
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
    assert_eq!(manifest["oracle"], "wkwebview-blank");
    assert_eq!(manifest["samples"], 1);
    assert_eq!(manifest["forms"], 1);
    let artifact = &manifest["artifacts"][0];
    assert_eq!(artifact["stem"], "2551q-2018");
    assert!(artifact["pages"].as_u64().unwrap_or(0) > 0);
    assert!(artifact["content_bytes"].as_u64().unwrap_or(0) > 0);
    assert!(artifact["text_values"].is_array());
    assert!(artifact["text_values_missing"].is_array());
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
#[ignore = "captures every blank form through WKWebView; run explicitly for oracle evidence"]
fn wkwebview_blank_oracle_captures_every_form() {
    let directory = blank_oracle_evidence_dir();
    let output = run_blank_oracle(&directory, None);
    assert_success(&output);
    let manifest = manifest(&directory);
    assert_eq!(manifest["oracle"], "wkwebview-blank");
    assert_eq!(manifest["samples"], 44);
    assert_eq!(manifest["forms"], 44);
    assert_eq!(manifest["artifacts"].as_array().map(Vec::len), Some(44));
    for artifact in manifest["artifacts"].as_array().expect("artifacts") {
        assert!(artifact["pages"].as_u64().unwrap_or(0) > 0);
        assert!(artifact["content_bytes"].as_u64().unwrap_or(0) > 0);
        assert!(artifact["text_values"].is_array());
        assert!(artifact["text_values_missing"].is_array());
    }
    println!("blank WKWebView oracle evidence: {}", directory.display());
}

fn blank_oracle_evidence_dir() -> std::path::PathBuf {
    evidence_dir("print-oracle-blank-evidence")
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
