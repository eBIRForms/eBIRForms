//! Capture the WKWebView print oracle.
//!
//! Usage: `print-oracle [--v2] [--blank] OUTPUT_DIR [STEM]`. Filled and blank captures both use the
//! production `print_map -> preview_document_parts` path; `--v2` remains accepted for the original
//! harness name. The main thread runs its CoreFoundation run loop while a worker captures each sheet.

#[cfg(target_os = "macos")]
use nsh_app_ebirforms::print_oracle;
#[cfg(target_os = "macos")]
use serde::Serialize;
#[cfg(target_os = "macos")]
use std::collections::BTreeSet;
#[cfg(target_os = "macos")]
use std::path::{Path, PathBuf};

#[cfg(target_os = "macos")]
#[derive(Serialize)]
struct V2Artifact {
    #[serde(flatten)]
    artifact: print_oracle::OracleArtifact,
    input_file: String,
    writer: String,
    importer: String,
    applied_keys: usize,
    skipped_keys: usize,
    refused_keys: usize,
    receipt_page: bool,
    test_send: bool,
    zero_default_values: usize,
}

#[cfg(target_os = "macos")]
#[derive(Serialize)]
struct V2Manifest {
    oracle: &'static str,
    artifact_version: u32,
    samples: usize,
    forms: usize,
    artifacts: Vec<V2Artifact>,
}

#[cfg(target_os = "macos")]
fn main() {
    install_application();
    let args: Vec<String> = std::env::args().collect();
    std::thread::spawn(move || {
        let code = match run(&args) {
            Ok(summary) => {
                println!("{summary}");
                0
            }
            Err(error) => {
                let error = bir_core::logging::redact_secrets(&error);
                eprintln!("print-oracle: {error}");
                1
            }
        };
        std::process::exit(code);
    });
    objc2_core_foundation::CFRunLoop::run();
}

#[cfg(target_os = "macos")]
fn run(args: &[String]) -> Result<String, String> {
    let usage = "usage: print-oracle [--v2] [--blank] OUTPUT_DIR [STEM]";
    let mut blank = false;
    let mut positional = Vec::new();
    for arg in args.iter().skip(1) {
        match arg.as_str() {
            "--blank" => blank = true,
            "--v2" => {}
            "--help" | "-h" => return Err(usage.to_owned()),
            _ => positional.push(arg.as_str()),
        }
    }
    let Some(output) = positional.first() else {
        return Err(usage.to_owned());
    };
    let output = PathBuf::from(output);
    std::fs::create_dir_all(&output)
        .map_err(|error| format!("cannot create {}: {error}", output.display()))?;
    let filter = positional.get(1).copied();
    let samples = if blank {
        print_oracle::blank_samples()?
    } else {
        print_oracle::samples()?
    };
    let selected: Vec<_> = samples
        .iter()
        .filter(|sample| filter.is_none_or(|filter| sample.stem.contains(filter)))
        .collect();
    if selected.is_empty() {
        return Err(match filter {
            Some(filter) => format!("no oracle sample matches {filter:?}"),
            None => "no oracle samples".to_owned(),
        });
    }
    run_v2(&output, filter, blank, &selected)
}

#[cfg(target_os = "macos")]
fn run_v2(
    output: &Path,
    filter: Option<&str>,
    blank: bool,
    selected: &[&print_oracle::OracleSample],
) -> Result<String, String> {
    let db = bir_core::db::Database::open_ephemeral()
        .map_err(|error| format!("cannot open the scratch database: {error}"))?;
    let mut artifacts = Vec::new();
    for (index, sample) in selected.iter().enumerate() {
        eprintln!(
            "print-oracle-v2: {}/{} {}",
            index + 1,
            selected.len(),
            sample.stem
        );
        let document = if blank {
            print_oracle::blank_print_document(&db, sample)
        } else {
            print_oracle::real_print_document(&db, sample)
        }
        .map_err(|error| format!("{}: {error}", sample.stem))?;
        let html = document.html.clone();
        let pdf = print_oracle::capture_pdf(&html)?;
        let pdf_path = output.join(format!("{}.pdf", sample.stem));
        std::fs::write(&pdf_path, &pdf).map_err(|error| write_error(&pdf_path, error))?;
        let html_path = output.join(format!("{}.html", sample.stem));
        std::fs::write(&html_path, &html).map_err(|error| write_error(&html_path, error))?;
        let validation = if blank {
            print_oracle::validate_blank_oracle_pdf(&pdf_path, &pdf, &html, &document.editable_html)
        } else {
            print_oracle::validate_oracle_pdf(&pdf_path, &pdf, &html, &document.editable_html)
        }
        .map_err(|error| format!("{}: {error}", sample.stem))?;
        let input_file = format!("{}.print-input.json", sample.stem);
        let input_path = output.join(&input_file);
        let input = serde_json::json!({
            "stem": sample.stem,
            "form_code": sample.form_code,
            "slug": sample.slug,
            "writer": document.writer,
            "print_map_fields": document.fields,
            "zero_default_keys": &document.zero_default_keys,
            "receipt_page": document.receipt_page,
            "test_send": document.test_send,
            "draft": document.draft,
            "import": document.import,
        });
        std::fs::write(
            &input_path,
            serde_json::to_string_pretty(&input)
                .map_err(|error| format!("cannot encode {}: {error}", input_path.display()))?,
        )
        .map_err(|error| write_error(&input_path, error))?;
        let zero_default_values = document.zero_default_keys.len();
        let artifact = print_oracle::artifact(sample, &validation, &html, &pdf);
        artifacts.push(V2Artifact {
            applied_keys: document.import.applied_keys.len(),
            skipped_keys: document.import.skipped_keys.len(),
            refused_keys: document.import.refused_keys.len(),
            importer: document.import.importer.clone(),
            writer: document.writer.clone(),
            input_file,
            receipt_page: document.receipt_page,
            test_send: document.test_send,
            zero_default_values,
            artifact,
        });
    }
    let forms: BTreeSet<&str> = artifacts
        .iter()
        .map(|artifact| artifact.artifact.form_code.as_str())
        .collect();
    let manifest = V2Manifest {
        oracle: if blank {
            "wkwebview-blank-v2"
        } else {
            "wkwebview-filled-v2"
        },
        artifact_version: 2,
        samples: artifacts.len(),
        forms: forms.len(),
        artifacts,
    };
    let manifest_path = output.join("manifest.json");
    let manifest_json = serde_json::to_string_pretty(&manifest)
        .map_err(|error| format!("cannot encode the oracle manifest: {error}"))?;
    std::fs::write(&manifest_path, manifest_json)
        .map_err(|error| write_error(&manifest_path, error))?;
    Ok(format!(
        "print-oracle-v2: {} {} samples across {} forms in {} (filter {})",
        manifest.samples,
        if blank { "blank" } else { "filled" },
        manifest.forms,
        output.display(),
        filter.unwrap_or("all")
    ))
}

#[cfg(target_os = "macos")]
fn write_error(path: &Path, error: std::io::Error) -> String {
    format!("cannot write {}: {error}", path.display())
}

#[cfg(target_os = "macos")]
fn install_application() {
    use objc2::msg_send;
    use objc2::rc::Retained;
    use objc2::runtime::{AnyClass, AnyObject, Bool};

    #[link(name = "AppKit", kind = "framework")]
    unsafe extern "C" {}

    // SAFETY: AppKit's documented API, on the process main thread before its run loop starts.
    unsafe {
        let Some(class) = AnyClass::get(c"NSApplication") else {
            return;
        };
        let app: Retained<AnyObject> = msg_send![class, sharedApplication];
        let _: Bool = msg_send![&app, setActivationPolicy: 1isize];
        let _: () = msg_send![&app, finishLaunching];
    }
}

#[cfg(not(target_os = "macos"))]
fn main() {
    eprintln!("print-oracle: the WKWebView oracle runs on macOS only");
    std::process::exit(2);
}
