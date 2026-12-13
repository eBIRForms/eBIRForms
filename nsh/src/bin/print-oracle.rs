//! Capture the WKWebView print oracle.
//!
//! Usage: `print-oracle [--blank] OUTPUT_DIR [STEM]`. The main thread runs its CoreFoundation run loop
//! (which services the main dispatch queue with main-thread identity) while a worker fills and
//! captures each HTML sheet, then writes `<stem>.html`, `<stem>.pdf` and `manifest.json`.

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
struct Manifest {
    oracle: &'static str,
    artifact_version: u32,
    samples: usize,
    forms: usize,
    artifacts: Vec<print_oracle::OracleArtifact>,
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
    let usage = "usage: print-oracle [--blank] OUTPUT_DIR [STEM]";
    let blank = args.get(1).is_some_and(|arg| arg == "--blank");
    let output_index = if blank { 2 } else { 1 };
    let Some(output) = args.get(output_index) else {
        return Err(usage.to_owned());
    };
    if output == "--help" || output == "-h" {
        return Err(usage.to_owned());
    }
    let output = PathBuf::from(output);
    std::fs::create_dir_all(&output)
        .map_err(|error| format!("cannot create {}: {error}", output.display()))?;
    let filter = args.get(output_index + 1).map(String::as_str);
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
    let mut artifacts = Vec::new();
    for (index, sample) in selected.iter().enumerate() {
        eprintln!(
            "print-oracle: {}/{} {}",
            index + 1,
            selected.len(),
            sample.stem
        );
        let documents = if blank {
            print_oracle::blank_html_parts(sample)?
        } else {
            print_oracle::filled_html_parts(sample)?
        };
        let html = documents.static_html.clone();
        eprintln!(
            "print-oracle: {} {}",
            if blank { "blank" } else { "filled" },
            sample.stem
        );
        let pdf = print_oracle::capture_pdf(&html)?;
        eprintln!("print-oracle: captured {}", sample.stem);
        let pdf_path = output.join(format!("{}.pdf", sample.stem));
        std::fs::write(&pdf_path, &pdf).map_err(|error| write_error(&pdf_path, error))?;
        std::fs::write(output.join(format!("{}.html", sample.stem)), &html)
            .map_err(|error| write_error(&output.join(format!("{}.html", sample.stem)), error))?;
        let validation = if blank {
            print_oracle::validate_blank_oracle_pdf(&pdf_path, &pdf, &html, &documents.editable)
        } else {
            print_oracle::validate_oracle_pdf(&pdf_path, &pdf, &html, &documents.editable)
        }
        .map_err(|error| format!("{}: {error}", sample.stem))?;
        artifacts.push(print_oracle::artifact(sample, &validation, &html, &pdf));
    }
    let forms: BTreeSet<&str> = artifacts
        .iter()
        .map(|artifact| artifact.form_code.as_str())
        .collect();
    let manifest = Manifest {
        oracle: if blank {
            "wkwebview-blank"
        } else {
            "wkwebview"
        },
        artifact_version: 1,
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
        "print-oracle: {} {} samples across {} forms in {}",
        manifest.samples,
        if blank { "blank" } else { "filled" },
        manifest.forms,
        output.display()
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
