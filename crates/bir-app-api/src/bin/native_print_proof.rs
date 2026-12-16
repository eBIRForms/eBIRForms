//! Writes final native PDFs for the independent real-path print-input corpus.
//!
//! Usage: `native_print_proof <print-input-dir> <output-dir>`. Every
//! `*.print-input.json` becomes `<stem>.pdf`; a manifest JSON on stdout records
//! the artifact bytes, SHA-256, page count and committed page geometry.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde_json::{Value, json};
use sha2::Digest;

fn string<'a>(input: &'a Value, key: &str, path: &Path) -> Result<&'a str, String> {
    input
        .get(key)
        .and_then(Value::as_str)
        .ok_or_else(|| format!("{}: missing string `{key}`", path.display()))
}

fn fixture(path: &Path) -> Result<(String, bir_sheet::PrintState, String), String> {
    let text =
        std::fs::read_to_string(path).map_err(|error| format!("{}: {error}", path.display()))?;
    let input: Value = serde_json::from_str(&text)
        .map_err(|error| format!("{}: not JSON: {error}", path.display()))?;
    let stem = string(&input, "stem", path)?.to_owned();
    let slug = string(&input, "slug", path)?;
    let form_code = string(&input, "form_code", path)?.to_owned();
    let print_map = input
        .get("print_map_fields")
        .and_then(Value::as_object)
        .ok_or_else(|| format!("{}: missing object `print_map_fields`", path.display()))?;
    let mut fields = BTreeMap::new();
    for (key, value) in print_map {
        let value = value
            .as_str()
            .ok_or_else(|| format!("{}: print_map_fields.{key} is not a string", path.display()))?;
        fields.insert(key.clone(), value.to_owned());
    }
    let test_send = input
        .get("test_send")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    // Transport ordering is metadata and is not part of the hashed input;
    // one fixed positive revision keeps this proof independent of app state.
    let state = bir_sheet::PrintState::new(slug, 1, fields, None, test_send)
        .map_err(|error| format!("{}: invalid print state: {error}", path.display()))?;
    Ok((stem, state, form_code))
}

fn sha256_hex(bytes: &[u8]) -> String {
    sha2::Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

fn run(input_dir: &Path, output_dir: &Path) -> Result<(), String> {
    let mut paths: Vec<PathBuf> = std::fs::read_dir(input_dir)
        .map_err(|error| format!("{}: {error}", input_dir.display()))?
        .map(|entry| entry.map(|entry| entry.path()))
        .collect::<Result<Vec<_>, std::io::Error>>()
        .map_err(|error| format!("{}: {error}", input_dir.display()))?
        .into_iter()
        .filter(|path| {
            path.file_name()
                .and_then(|name| name.to_str())
                .is_some_and(|name| name.ends_with(".print-input.json"))
        })
        .collect();
    paths.sort();
    if paths.is_empty() {
        return Err(format!(
            "{}: no *.print-input.json files",
            input_dir.display()
        ));
    }
    std::fs::create_dir_all(output_dir)
        .map_err(|error| format!("{}: {error}", output_dir.display()))?;
    let mut artifacts = Vec::new();
    for path in paths {
        let (stem, state, form_code) = fixture(&path)?;
        let pdf = bir_app_api::native_print::native_pdf_for(&state, &form_code)
            .map_err(|error| format!("{}: {error}", path.display()))?;
        let file = format!("{stem}.pdf");
        std::fs::write(output_dir.join(&file), &pdf.bytes)
            .map_err(|error| format!("{}: {error}", output_dir.join(&file).display()))?;
        artifacts.push(json!({
            "stem": stem,
            "file": file,
            "bytes": pdf.bytes.len(),
            "sha256": sha256_hex(&pdf.bytes),
            "page_count": pdf.page_count,
            "width_points": pdf.width_points,
            "height_points": pdf.height_points,
        }));
    }
    let report = serde_json::to_string_pretty(&json!({"artifacts": artifacts}))
        .map_err(|_| "the proof report could not be written as JSON".to_owned())?;
    println!("{report}");
    Ok(())
}

fn main() {
    let args: Vec<PathBuf> = std::env::args_os().skip(1).map(PathBuf::from).collect();
    if args.len() != 2 {
        eprintln!("usage: native_print_proof <print-input-dir> <output-dir>");
        std::process::exit(2);
    }
    if let Err(error) = run(&args[0], &args[1]) {
        eprintln!(
            "native print proof: {}",
            bir_core::logging::redact_secrets(&error.to_string())
        );
        std::process::exit(1);
    }
}
