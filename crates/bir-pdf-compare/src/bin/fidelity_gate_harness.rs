//! Native PDF generator for the committed oracle fidelity gate.
//!
//! Usage:
//!   fidelity_gate_harness blank OUTPUT_DIR
//!   fidelity_gate_harness filled PRINT_INPUT_DIR OUTPUT_DIR
//!
//! The path is exactly committed sheet -> fill -> layout -> PDF, with no
//! oracle-specific placement adjustments or substitutions.

use std::collections::BTreeMap;
use std::path::Path;

use bir_sheet::pdf::{Fonts, write_pdf};
use bir_sheet::{FilledSheet, embedded_sheet, embedded_slugs, fill_sheet, layout};

fn write_pages(stem: &str, pages: &[bir_sheet::PageOps], out: &Path) {
    let pdf = write_pdf(pages, &mut Fonts::default()).expect("pdf");
    std::fs::write(out.join(format!("{stem}.pdf")), pdf).expect("write pdf");
    println!("{stem} pages={}", pages.len());
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.as_slice() {
        [mode, out] if mode == "blank" => {
            std::fs::create_dir_all(out).expect("output directory");
            let out = Path::new(out);
            let mut slugs: Vec<_> = embedded_slugs();
            slugs.sort_unstable();
            for slug in slugs {
                let data = embedded_sheet(slug).expect("embedded sheet");
                let filled = FilledSheet::empty(&data);
                let pages = layout(&filled).expect("layout");
                write_pages(slug, &pages, out);
            }
        }
        [mode, input_dir, out] if mode == "filled" => {
            std::fs::create_dir_all(out).expect("output directory");
            let out = Path::new(out);
            let mut inputs: Vec<_> = std::fs::read_dir(input_dir)
                .expect("input directory")
                .map(|entry| entry.expect("input entry").path())
                .filter(|path| {
                    path.file_name()
                        .and_then(|name| name.to_str())
                        .is_some_and(|name| name.ends_with(".print-input.json"))
                })
                .collect();
            inputs.sort();
            for input in inputs {
                let stem = input
                    .file_name()
                    .and_then(|name| name.to_str())
                    .expect("utf8 input name")
                    .trim_end_matches(".print-input.json")
                    .to_owned();
                let json: serde_json::Value = serde_json::from_str(
                    &std::fs::read_to_string(&input).expect("read print input"),
                )
                .expect("parse print input");
                let slug = json["slug"].as_str().expect("print input slug");
                let fields: BTreeMap<String, String> = json["print_map_fields"]
                    .as_object()
                    .expect("print map fields object")
                    .iter()
                    .map(|(key, value)| {
                        (
                            key.clone(),
                            value
                                .as_str()
                                .expect("print-map field values are strings")
                                .to_owned(),
                        )
                    })
                    .collect();
                let data = embedded_sheet(slug).expect("embedded sheet");
                let filled = fill_sheet(&data, &fields).expect("fill sheet");
                let pages = layout(&filled).expect("layout");
                write_pages(&stem, &pages, out);
            }
        }
        _ => {
            eprintln!(
                "usage: fidelity_gate_harness blank OUTPUT_DIR | fidelity_gate_harness filled PRINT_INPUT_DIR OUTPUT_DIR"
            );
            std::process::exit(2);
        }
    }
}
