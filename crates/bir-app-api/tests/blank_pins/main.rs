//! The HTML of the 44 blank pages of the old print, with the pins of docs/proof/print-oracle beside them.
#![allow(dead_code, unused_imports, clippy::all)]
mod print_oracle;

#[test]
fn blank_pins() {
    let out = std::path::PathBuf::from(std::env::var("PINS_OUT").expect("PINS_OUT"));
    let html_dir = out.join("html");
    std::fs::create_dir_all(&html_dir).unwrap();
    let pins: serde_json::Value = serde_json::from_str(
        &std::fs::read_to_string(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../docs/proof/print-oracle/blank-v2-manifest.json"
        ))
        .unwrap(),
    )
    .unwrap();
    let db = bir_core::db::Database::open_ephemeral().unwrap();
    let mut lines = String::new();
    for sample in print_oracle::blank_samples().unwrap() {
        let document = print_oracle::blank_print_document(&db, &sample).unwrap();
        let hash = print_oracle::sha256_hex(document.html.as_bytes());
        let pin = pins["artifacts"]
            .as_array()
            .unwrap()
            .iter()
            .find(|pin| pin["stem"] == sample.stem.as_str())
            .unwrap();
        let same = pin["html_sha256"] == hash.as_str();
        lines.push_str(&format!(
            "{} {} {hash} zero defaults {} (pinned {})\n",
            if same { "same" } else { "CHANGED" },
            sample.stem,
            document.zero_default_keys.len(),
            pin["zero_default_values"]
        ));
        std::fs::write(html_dir.join(format!("{}.html", sample.stem)), &document.html).unwrap();
        std::fs::write(html_dir.join(format!("{}.values.html", sample.stem)), &document.editable_html).unwrap();
    }
    println!("{lines}");
    std::fs::write(out.join("pins.txt"), lines).unwrap();
}
