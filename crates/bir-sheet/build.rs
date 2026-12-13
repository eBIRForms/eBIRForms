use std::env;
use std::fs;
use std::path::Path;

mod json_validate {
    include!("src/json_validate.rs");
}

fn main() {
    let manifest = env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR");
    let sheets = Path::new(&manifest).join("../../sheets");
    println!("cargo:rerun-if-changed={}", sheets.display());

    let mut entries = Vec::new();
    if sheets.is_dir() {
        for entry in fs::read_dir(&sheets).expect("read sheets directory") {
            let path = entry.expect("sheets directory entry").path();
            if path.extension().is_some_and(|ext| ext == "json") {
                let slug = path
                    .file_stem()
                    .and_then(|stem| stem.to_str())
                    .unwrap_or_else(|| panic!("non-UTF-8 sheet file name {}", path.display()))
                    .to_owned();
                entries.push((slug, path));
            }
        }
    }
    entries.sort_by(|a, b| a.0.cmp(&b.0));

    let mut generated = String::from("pub(crate) static EMBEDDED_SHEETS: &[(&str, &str)] = &[\n");
    for (slug, path) in entries {
        let text = fs::read_to_string(&path)
            .unwrap_or_else(|error| panic!("read {}: {error}", path.display()));
        let value: serde_json::Value = serde_json::from_str(&text)
            .unwrap_or_else(|error| panic!("parse {}: {error}", path.display()));
        let found = value.get("schema_version").and_then(|value| value.as_u64());
        if found != Some(1) {
            panic!(
                "{}: sheet data schema version {found:?}, expected 1",
                path.display()
            );
        }
        json_validate::validate_sheet_value(&value)
            .unwrap_or_else(|error| panic!("{}: {error}", path.display()));
        let path = path.canonicalize().expect("canonical sheet path");
        let path = path
            .to_str()
            .expect("UTF-8 sheet path")
            .replace('\\', "\\\\")
            .replace('"', "\\\"");
        generated.push_str(&format!("    ({slug:?}, include_str!(\"{path}\")),\n"));
    }
    generated.push_str("];\n");

    let out = Path::new(&env::var("OUT_DIR").expect("OUT_DIR")).join("embedded_sheets.rs");
    fs::write(out, generated).expect("write embedded sheet registry");
}
