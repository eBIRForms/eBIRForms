use skrifa::MetadataProvider;
use std::env;
use std::fs;
use std::path::Path;

#[allow(dead_code)]
mod error {
    include!("src/error.rs");
}

use error::SheetDataError;

mod json_validate {
    include!("src/json_validate.rs");
}

mod text_coverage {
    include!("src/text_coverage.rs");
}

#[allow(dead_code)]
#[path = "src/bands.rs"]
mod bands;

#[allow(dead_code)]
#[path = "src/derived.rs"]
mod derived;

#[allow(dead_code)]
mod model {
    include!("src/model.rs");
}

#[allow(dead_code)]
#[path = "src/validate.rs"]
mod validate;

fn embedded_font_codepoints() -> std::collections::BTreeSet<u32> {
    let mut codepoints = std::collections::BTreeSet::new();
    for bytes in [
        include_bytes!("fonts/arimo-latin-wght-normal.ttf").as_slice(),
        include_bytes!("fonts/arimo-latin-wght-italic.ttf").as_slice(),
        include_bytes!("fonts/tinos-latin-400-normal.ttf").as_slice(),
        include_bytes!("fonts/tinos-latin-700-normal.ttf").as_slice(),
        include_bytes!("fonts/arimo-symbols-fallback-normal.ttf").as_slice(),
        include_bytes!("fonts/arimo-symbols-fallback-italic.ttf").as_slice(),
    ] {
        let font = skrifa::FontRef::from_index(bytes, 0).expect("vendored font parses");
        for (codepoint, _) in font.charmap().mappings() {
            codepoints.insert(codepoint);
        }
    }
    codepoints
}

fn validate_embedded_font_coverage(required: &std::collections::BTreeSet<char>) {
    let covered = embedded_font_codepoints();
    let missing: Vec<char> = required
        .iter()
        .copied()
        .filter(|ch| !covered.contains(&(*ch as u32)))
        .collect();
    assert!(
        missing.is_empty(),
        "embedded sheet fonts miss required code points: {}",
        missing
            .iter()
            .map(|ch| format!("U+{:04X} {ch:?}", *ch as u32))
            .collect::<Vec<_>>()
            .join(", ")
    );
}

fn main() {
    let manifest = env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR");
    let sheets = Path::new(&manifest).join("../../sheets");
    println!("cargo:rerun-if-changed={}", sheets.display());

    let mut entries = Vec::new();
    if sheets.is_dir() {
        for entry in fs::read_dir(&sheets).expect("read sheets directory") {
            let path = entry.expect("sheets directory entry").path();
            let metadata_name = path
                .file_name()
                .and_then(|name| name.to_str())
                .is_some_and(|name| name.starts_with("._"));
            if !metadata_name && path.extension().is_some_and(|ext| ext == "json") {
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

    let mut required_text = text_coverage::print_value_alphabet();
    let mut generated = String::from("pub(crate) static EMBEDDED_SHEETS: &[(&str, &str)] = &[\n");
    for (slug, path) in entries {
        println!("cargo:rerun-if-changed={}", path.display());
        let text = fs::read_to_string(&path)
            .unwrap_or_else(|error| panic!("read {}: {error}", path.display()));
        let json: serde_json::Value = serde_json::from_str(&text)
            .unwrap_or_else(|error| panic!("{}: sheet data JSON: {error}", path.display()));
        text_coverage::collect_json_text_codepoints(&json, &mut required_text);
        let data = model::SheetData::from_json(&text)
            .unwrap_or_else(|error| panic!("{}: {error}", path.display()));
        if data.slug != slug {
            panic!(
                "{}: file name slug {slug:?} does not match sheet slug {:?}",
                path.display(),
                data.slug
            );
        }
        let path = path.canonicalize().expect("canonical sheet path");
        let path = path
            .to_str()
            .expect("UTF-8 sheet path")
            .replace('\\', "\\\\")
            .replace('"', "\\\"");
        generated.push_str(&format!("    ({slug:?}, include_str!(\"{path}\")),\n"));
    }
    generated.push_str("];\n");
    validate_embedded_font_coverage(&required_text);

    let out = Path::new(&env::var("OUT_DIR").expect("OUT_DIR")).join("embedded_sheets.rs");
    fs::write(out, generated).expect("write embedded sheet registry");
}
