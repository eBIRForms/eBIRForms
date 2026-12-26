//! Which box of the printed sheet each writer key prints in, with its printed
//! caption: `writer_cells` of the committed sheets (`sheets/<slug>.json`), read
//! as data for the tests that hold the page against the paper.

use serde_json::Value;

#[derive(serde::Deserialize)]
struct Sheet {
    writer_cells: Value,
}

/// The sheet's join lists. Each join also has `html_id` (or `peso_html_id` and
/// `cent_html_id`), the first cell it prints in, and a `not_joined` entry of one
/// key has it as `writer_key`.
pub(super) fn writer_cells(slug: &str) -> Value {
    let path = format!("{}/../../sheets/{slug}.json", env!("CARGO_MANIFEST_DIR"));
    let text = std::fs::read_to_string(&path).expect("a committed sheet");
    let Sheet { mut writer_cells } = serde_json::from_str(&text).expect("sheet json");
    for list in ["joins", "xbox_joins", "peso_joins"] {
        for join in writer_cells[list].as_array_mut().into_iter().flatten() {
            join["html_id"] = join["html_ids"][0].clone();
        }
    }
    for join in (writer_cells["money_joins"].as_array_mut().into_iter()).flatten() {
        for part in ["peso_html_id", "cent_html_id"] {
            join[part] = join["cells"][0][part].clone();
        }
    }
    for entry in (writer_cells["not_joined"].as_array_mut().into_iter()).flatten() {
        if entry["writer_keys"]
            .as_array()
            .is_some_and(|keys| keys.len() == 1)
        {
            entry["writer_key"] = entry["writer_keys"][0].clone();
        }
    }
    writer_cells
}
