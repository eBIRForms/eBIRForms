#![cfg(feature = "convert")]

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

use bir_print::frozen_html::{filled_document, merged_writer_cells_json};
use bir_print::print_html::{inject_override, prepare_html, staticize};
use bir_sheet::SheetData;
use bir_sheet::convert::{convert, sheetdoc, sheetdoc_from_data};
use bir_sheet::derived::DerivedJoinOp;
use sha2::{Digest, Sha256};

/// The forms whose last page carries only its header in the HTML: what it
/// listed is in the form guide.
const HEADER_ONLY_LAST_PAGE: [&str; 2] = ["1601eq-2019", "1602q-2019"];

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn slugs() -> Vec<String> {
    let mut out: Vec<String> = fs::read_dir(root().join("html-frozen"))
        .unwrap()
        .filter_map(|entry| {
            let path = entry.ok()?.path();
            (path.is_dir() && path.join("index.html").exists())
                .then(|| path.file_name().unwrap().to_string_lossy().into_owned())
        })
        .collect();
    out.sort();
    out
}

fn oracle_writer_map(writers: &serde_json::Value) -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    let mut insert = |cell: Option<&str>, key: Option<&str>| {
        if let (Some(cell), Some(key)) = (cell, key)
            && !cell.is_empty()
            && !key.is_empty()
        {
            out.insert(cell.to_string(), key.to_string());
        }
    };
    for group in ["joins", "peso_joins", "xbox_joins"] {
        if let Some(rows) = writers.get(group).and_then(|rows| rows.as_array()) {
            for row in rows {
                let key = row.get("writer_key").and_then(|v| v.as_str());
                for cell in row
                    .get("html_id")
                    .and_then(|v| v.as_str())
                    .into_iter()
                    .chain(
                        row.get("html_ids")
                            .and_then(|v| v.as_array())
                            .into_iter()
                            .flatten()
                            .filter_map(|v| v.as_str()),
                    )
                {
                    insert(Some(cell), key);
                }
            }
        }
    }
    if let Some(rows) = writers.get("money_joins").and_then(|rows| rows.as_array()) {
        for row in rows {
            let key = row.get("writer_key").and_then(|v| v.as_str());
            for name in [
                "peso_html_id",
                "cent_html_id",
                "decimal_html_id",
                "peso_html_ids",
                "cent_html_ids",
                "decimal_html_ids",
            ] {
                match row.get(name) {
                    Some(serde_json::Value::String(cell)) => insert(Some(cell), key),
                    Some(serde_json::Value::Array(cells)) => {
                        for cell in cells.iter().filter_map(|v| v.as_str()) {
                            insert(Some(cell), key);
                        }
                    }
                    _ => {}
                }
            }
        }
    }
    if let Some(rows) = writers.get("date_joins").and_then(|rows| rows.as_array()) {
        for row in rows {
            let key = row.get("writer_key").and_then(|v| v.as_str());
            for name in ["mm_html_id", "dd_html_id", "yyyy_html_id"] {
                insert(row.get(name).and_then(|v| v.as_str()), key);
            }
        }
    }
    out
}

fn converted(slug: &str) -> (SheetData, sheetdoc::SheetDoc) {
    let empty = BTreeMap::new();
    let html = filled_document(slug, &empty).unwrap();
    let html = prepare_html(&html);
    let override_path = root().join("print-overrides").join(format!("{slug}.css"));
    let html = match fs::read_to_string(override_path) {
        Ok(css) => inject_override(slug, &html, &css),
        Err(_) => html,
    };
    let static_html = staticize(&html);
    let writers = merged_writer_cells_json(slug).expect("merged writer-cells");
    let writer_map = oracle_writer_map(&writers);
    let input_html =
        fs::read_to_string(root().join("html-frozen").join(slug).join("index.html")).unwrap();
    let data = convert(slug, &static_html, &input_html, &writers).unwrap();
    let oracle = sheetdoc::parse_with_writers(&static_html, &writer_map);
    (data, oracle)
}

fn oracle_rule6_pages(slug: &str) -> BTreeMap<usize, serde_json::Value> {
    let html =
        fs::read_to_string(root().join("html-frozen").join(slug).join("index.html")).unwrap();
    const START_TAG: &str = "<script type=\"application/json\" id=\"formgen-page-layout\">";
    let Some((start, _)) = html.match_indices(START_TAG).next() else {
        return BTreeMap::new();
    };
    let json_start = start + START_TAG.len();
    let end = html[json_start..].find("</script>").unwrap();
    let script: serde_json::Value =
        serde_json::from_str(&html[json_start..json_start + end]).unwrap();
    script
        .get("pages")
        .and_then(|pages| pages.as_array())
        .unwrap()
        .iter()
        .filter(|page| {
            page.get("rule6_fields")
                .and_then(|fields| fields.as_array())
                .is_some_and(|fields| !fields.is_empty())
        })
        .map(|page| {
            (
                page.get("page").and_then(|page| page.as_u64()).unwrap() as usize,
                page.clone(),
            )
        })
        .collect()
}

#[test]
fn rule6_inventory_matches_the_writer_page_layout_metadata() {
    let mut forms = Vec::new();
    let mut page_count = 0usize;
    let mut field_count = 0usize;
    for slug in slugs() {
        let oracle = oracle_rule6_pages(&slug);
        let (data, _) = converted(&slug);
        let committed: BTreeMap<_, _> = data
            .papers
            .iter()
            .flat_map(|paper| &paper.pages)
            .enumerate()
            .filter_map(|(index, page)| {
                page.rule6_layout.as_ref().map(|layout| (index + 1, layout))
            })
            .collect();
        assert_eq!(
            committed.keys().copied().collect::<Vec<_>>(),
            oracle.keys().copied().collect::<Vec<_>>(),
            "{slug}: Rule 6 page inventory"
        );
        if !oracle.is_empty() {
            forms.push(slug.clone());
        }
        for (page_number, oracle_page) in &oracle {
            let layout = committed[page_number];
            assert_eq!(layout.page as usize, *page_number, "{slug}");
            let oracle_fields = oracle_page.get("rule6_fields").unwrap();
            assert_eq!(
                serde_json::to_value(&layout.rule6_fields).unwrap(),
                *oracle_fields,
                "{slug}: page {page_number} Rule 6 fields"
            );
            let oracle_band_rows = oracle_page
                .get("bands")
                .and_then(|bands| bands.as_array())
                .unwrap();
            let oracle_bands: BTreeMap<_, _> = oracle_band_rows
                .iter()
                .map(|band| (band.get("id").and_then(|id| id.as_str()).unwrap(), band))
                .collect();
            assert_eq!(
                layout.bands.len(),
                oracle_bands.len(),
                "{slug}: page {page_number} Rule 6 band inventory"
            );
            assert_eq!(
                layout
                    .bands
                    .iter()
                    .map(|band| band.id.as_str())
                    .collect::<Vec<_>>(),
                oracle_band_rows
                    .iter()
                    .map(|band| band.get("id").and_then(|id| id.as_str()).unwrap())
                    .collect::<Vec<_>>(),
                "{slug}: page {page_number} Rule 6 band order"
            );
            for band in &layout.bands {
                let oracle_band = oracle_bands[band.id.as_str()];
                for (committed, key) in [
                    (serde_json::json!(band.kind), "kind"),
                    (serde_json::json!(band.y0), "y0"),
                    (serde_json::json!(band.y1), "y1"),
                    (serde_json::json!(band.min_height_pt), "min_height_pt"),
                ] {
                    assert_eq!(
                        &committed,
                        oracle_band.get(key).unwrap(),
                        "{slug}: page {page_number} band {} {key}",
                        band.id
                    );
                }
            }
            page_count += 1;
            field_count += layout.rule6_fields.len();
        }
    }
    assert_eq!(
        forms,
        [
            "1601c-2018",
            "1603q-2018",
            "1606-2018",
            "1700-2018",
            "1701-2018",
            "1701a-2018",
            "1701ms-2024",
            "1701q-2018",
            "1702mx-2018c",
            "1706-2018",
            "2000-ot-2018",
            "2550q-2024",
            "2551q-2018",
        ]
    );
    assert_eq!((page_count, field_count), (16, 31));
}

#[test]
fn generated_sheets_match_or_check() {
    let regenerate = std::env::var_os("BIR_SHEET_GENERATE").is_some();
    let out_dir = root().join("sheets");
    fs::create_dir_all(&out_dir).unwrap();
    let mut changed = Vec::new();
    for slug in slugs() {
        let (data, _) = converted(&slug);
        let json = serde_json::to_string_pretty(&data).unwrap() + "\n";
        let path = out_dir.join(format!("{slug}.json"));
        let existing = fs::read_to_string(&path).unwrap_or_default();
        if regenerate {
            if existing != json {
                fs::write(&path, json).unwrap();
                changed.push(slug);
            }
        } else {
            assert_eq!(
                existing, json,
                "{slug}: sheet data is stale; regenerate with BIR_SHEET_GENERATE=1"
            );
        }
    }
    if regenerate {
        eprintln!("generated {} sheets", changed.len());
    }
}

#[test]
fn money_join_targets_carry_writer_key_metadata() {
    let mut targets = 0usize;
    for slug in slugs() {
        let (data, _) = converted(&slug);
        let cells: BTreeMap<_, _> = data
            .papers
            .iter()
            .flat_map(|paper| &paper.pages)
            .flat_map(|page| &page.cells)
            .map(|cell| (cell.id.as_str(), cell))
            .collect();
        for join in &data.writer_cells.money_joins {
            for money_cells in &join.cells {
                for id in [
                    Some(money_cells.peso_html_id.as_str()),
                    money_cells.cent_html_id.as_deref(),
                    money_cells.decimal_html_id.as_deref(),
                ]
                .into_iter()
                .flatten()
                {
                    targets += 1;
                    assert_eq!(
                        cells.get(id).map(|cell| cell.writer_key.as_str()),
                        Some(join.writer_key.as_str()),
                        "{slug}: money target {id} lost its writer key"
                    );
                }
            }
        }
    }
    assert_eq!(targets, 1144, "money join target inventory");
}

#[test]
fn whole_peso_date_and_xbox_targets_carry_writer_key_metadata() {
    let (data, _) = converted("1701-2018");
    let cells: BTreeMap<_, _> = data
        .papers
        .iter()
        .flat_map(|paper| &paper.pages)
        .flat_map(|page| &page.cells)
        .map(|cell| (cell.id.as_str(), cell))
        .collect();
    for (html_id, writer_key) in [
        ("p1c87", "frm1701:txtPg1I22ATaxDue"),
        ("p1c45", "frm1701:txtPg1I10BirthDate"),
        ("p1c46", "frm1701:txtPg1I10BirthDate"),
        ("p1c47", "frm1701:txtPg1I10BirthDate"),
        ("p1c7", "frm1701:rdoPg1I2AmendedYes"),
    ] {
        assert_eq!(
            cells.get(html_id).map(|cell| cell.writer_key.as_str()),
            Some(writer_key),
            "1701-2018 target {html_id} lost its writer key"
        );
    }
}

#[test]
fn empty_joined_schedule_total_cells_carry_promoted_inputs() {
    let (data, _) = converted("1600wp-2010");
    let cells: BTreeMap<_, _> = data
        .papers
        .iter()
        .flat_map(|paper| &paper.pages)
        .flat_map(|page| &page.cells)
        .map(|cell| (cell.id.as_str(), cell))
        .collect();
    for html_id in ["p1c241", "p1c243"] {
        let cell = cells
            .get(html_id)
            .unwrap_or_else(|| panic!("missing {html_id}"));
        assert_eq!(
            cell.inputs.len(),
            1,
            "{html_id} must carry one promoted input"
        );
        let input = &cell.inputs[0];
        assert_eq!(input.id, format!("{html_id}-i"));
        assert_eq!(input.name, html_id);
        // Amount value-padding normalization widens the print filler injected
        // input's raw 1.92 pt right inset by two trailing slots.
        assert_eq!(input.inset, [0.96, 3.92, 0.96, 2.0]);
    }
}

#[test]
fn donor_estate_derived_joins_remove_superseded_exclusions() {
    for (slug, writer_keys, html_ids) in [
        (
            "1800-2018",
            vec!["frm1800v2018:txtZipCode", "frm1800v2018:TaxTreaty"],
            vec!["p1c26", "p1c57"],
        ),
        (
            "1801-2018",
            vec![
                "frm1801v2018:txtDateMonth",
                "frm1801v2018:txtDateDay",
                "frm1801v2018:txtDateYear",
                "frm1801v2018:txtTINE1",
                "frm1801v2018:txtTINE2",
                "frm1801v2018:txtTINE3",
                "frm1801v2018:txtBranchCodeE",
                "frm1801v2018:telephoneNumber",
                "frm1801v2018:treatyY",
                "frm1801v2018:freq_Mon",
                "frm1801v2018:freq_Qtr",
                "frm1801v2018:freq_Semi",
                "frm1801v2018:freq_Other",
                "frm1801v2018:freqOtherInput",
                "frm1801v2018:txtInstallmentYear",
            ],
            vec![
                "p1c4", "p1c31", "p1c32", "p1c33", "p1c38", "p1c50", "p1c51", "p1c52", "p1c53",
                "p1c197", "p1c201",
            ],
        ),
    ] {
        let (data, _) = converted(slug);
        for writer_key in writer_keys {
            assert!(
                !data
                    .writer_cells
                    .not_joined
                    .iter()
                    .any(|row| row.writer_keys.iter().any(|key| key == writer_key)),
                "{slug}: superseded writer key {writer_key} remains not_joined"
            );
        }
        for html_id in html_ids {
            assert!(
                !data
                    .writer_cells
                    .not_joined_cells
                    .iter()
                    .any(|row| row.html_id == html_id),
                "{slug}: derived target {html_id} remains not_joined_cells"
            );
        }
    }
}

/// Every place a value prints in is a box to press: the cell a join names, or
/// the one that holds the input it names, is fillable and carries its key. No
/// such box is also listed with a reason to stay blank.
#[test]
fn every_join_target_is_a_box_with_its_key() {
    let mut targets = 0usize;
    let mut wrong = Vec::new();
    for slug in slugs() {
        let (data, _) = converted(&slug);
        let mut cells = BTreeMap::new();
        for cell in data
            .papers
            .iter()
            .flat_map(|paper| &paper.pages)
            .flat_map(|page| &page.cells)
        {
            cells.insert(cell.id.as_str(), cell);
            cells.extend(cell.inputs.iter().map(|input| (input.id.as_str(), cell)));
        }
        let mut check = |kind: &str, id: &str, key: &str| {
            targets += 1;
            let boxed = |cell: &&bir_sheet::CellData| cell.fillable() && cell.writer_key == key;
            if !cells.get(id).is_some_and(boxed) {
                wrong.push(format!("{slug}: {id} is no box of the {kind} {key}"));
            }
        };
        let joins = &data.writer_cells;
        for join in &joins.joins {
            for id in &join.html_ids {
                check("text", id, &join.writer_key);
            }
        }
        for join in &joins.money_joins {
            for money_cells in &join.cells {
                for id in [
                    Some(money_cells.peso_html_id.as_str()),
                    money_cells.cent_html_id.as_deref(),
                    money_cells.decimal_html_id.as_deref(),
                ]
                .into_iter()
                .flatten()
                {
                    check("money", id, &join.writer_key);
                }
            }
        }
        for join in &joins.peso_joins {
            for id in &join.html_ids {
                check("peso", id, &join.writer_key);
            }
        }
        for join in &joins.date_joins {
            for id in [
                Some(join.mm_html_id.as_str()),
                join.dd_html_id.as_deref(),
                Some(join.yyyy_html_id.as_str()),
            ]
            .into_iter()
            .flatten()
            {
                check("date", id, &join.writer_key);
            }
        }
        for join in &joins.xbox_joins {
            for id in &join.html_ids {
                check("tick", id, &join.writer_key);
            }
        }
        for join in &joins.derived_joins {
            check("derived value", &join.html_id, &join.writer_key);
        }
        for row in &joins.not_joined_cells {
            let cell = cells.get(row.html_id.as_str());
            if let Some(cell) = cell.filter(|cell| !cell.writer_key.is_empty()) {
                let id = &cell.id;
                wrong.push(format!("{slug}: {id} has a key and a reason to stay blank"));
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    assert_eq!(targets, 7135, "places the forms print a value in");
}

#[test]
fn form_2307_signature_lines_match_the_v2_print_positions() {
    let (data, _) = converted("2307-2018");
    let page = &data.papers[0].pages[0];
    for (cell_id, oracle_x) in [
        ("p1c127", 46.826690673828125),
        ("p1c193", 46.82973861694336),
    ] {
        let cell = page
            .cells
            .iter()
            .find(|cell| cell.id == cell_id)
            .expect("signature cell");
        let input = cell.inputs.first().expect("signature input");
        assert_eq!(
            input.style.align,
            bir_sheet::TextAlign::Left,
            "{cell_id} follows the print path's left layout"
        );
        let print_x = (cell.x + input.inset[3]) * page.transform[0] + page.transform[4];
        assert!(
            (print_x - oracle_x).abs() <= 0.5,
            "{cell_id}: converted left edge {print_x} differs from v2 oracle {oracle_x} by {}",
            (print_x - oracle_x).abs()
        );
    }
}

#[test]
fn font_fallback_is_committed_for_every_bullet_caption() {
    let mut bullet_forms = BTreeSet::new();
    let mut fallback_forms = BTreeSet::new();
    let mut bullets = 0usize;
    let mut fallback = 0usize;
    for slug in slugs() {
        let (data, _) = converted(&slug);
        for caption in data
            .papers
            .iter()
            .flat_map(|paper| &paper.pages)
            .flat_map(|page| &page.captions)
        {
            if caption.font_fallback {
                fallback += 1;
                fallback_forms.insert(slug.clone());
            }
            if caption.text.contains('●') {
                bullets += 1;
                bullet_forms.insert(slug.clone());
                assert!(
                    caption.font_fallback,
                    "{slug}: caption {} needs the U+25CF fallback but does not say so",
                    caption.id
                );
                assert!(
                    caption.size > 0.0 && caption.colour != "#00000000" && caption.colour != "none",
                    "{slug}: caption {} has no visible ink geometry",
                    caption.id
                );
            }
        }
    }
    assert_eq!(bullets, 471, "U+25CF caption inventory");
    assert_eq!(bullet_forms.len(), 23, "forms using U+25CF captions");
    assert_eq!(fallback, 550, "font-fallback caption inventory");
    assert_eq!(fallback_forms.len(), 26, "forms using font fallback");
}

#[test]
fn malformed_writer_and_band_data_are_errors() {
    let writers = |extra: serde_json::Value| {
        let mut value = serde_json::json!({
            "form_id": "test-form",
            "joins": [],
            "money_joins": [],
            "peso_joins": [],
            "date_joins": [],
            "xbox_joins": []
        });
        for (key, child) in extra.as_object().expect("object") {
            value[key] = child.clone();
        }
        value
    };
    let convert_with = |input_html: &str, writers: &serde_json::Value| {
        bir_sheet::convert::convert("0605-1999", "", input_html, writers)
    };
    assert!(
        convert_with(
            r#"<script type="application/json" id="formgen-bands">not json</script>"#,
            &writers(serde_json::json!({})),
        )
        .is_err(),
        "bad band JSON must not become an empty band list"
    );
    assert!(
        convert_with(
            r#"<script type="application/json" id="formgen-bands">[{"id":"b","page":0,"capacity":1,"rendered_rows":1,"row_y":[0,1]}]</script>"#,
            &writers(serde_json::json!({})),
        )
        .is_err(),
        "band page zero must be an error"
    );
    assert!(
        convert_with(
            "",
            &writers(serde_json::json!({
                "money_joins": [{
                    "writer_key": "frm:test",
                    "peso_html_ids": ["p1c1", "p1c2"],
                    "cent_html_ids": ["p1c3"]
                }]
            })),
        )
        .is_err(),
        "zip-truncated money targets must be an error"
    );
    let nested_cell_missing_x = r#"<script type="application/json" id="formgen-bands">[{"id":"b","page":1,"kind":"repeating_rows","capacity":1,"rendered_rows":1,"row_pitch_pt":10,"row_y":[0,10],"template_row":0,"template_boundary":0,"ordinal_column":null,"boundaries":[],"spanning":[],"rows":[{"index":0,"y":0,"rules":[],"cells":[{"id":"p1c1","row":0,"col":0,"y":0,"w":10,"h":5}],"texts":[]}]}]</script>"#;
    assert!(
        convert_with(nested_cell_missing_x, &writers(serde_json::json!({}))).is_err(),
        "a nested band cell missing x must not silently become zero"
    );
    let nested_rect_missing_fill = r#"<script type="application/json" id="formgen-bands">[{"id":"b","page":1,"kind":"repeating_rows","capacity":1,"rendered_rows":1,"row_pitch_pt":10,"row_y":[0,10],"template_row":0,"template_boundary":0,"ordinal_column":null,"boundaries":[],"spanning":[],"rows":[{"index":0,"y":0,"rules":[{"id":"r1","x":0,"y":0,"w":10,"h":1}],"cells":[],"texts":[]}]}]</script>"#;
    assert!(
        convert_with(nested_rect_missing_fill, &writers(serde_json::json!({}))).is_err(),
        "a nested band rule missing fill must not silently become empty"
    );
    assert!(
        convert_with(
            "",
            &writers(serde_json::json!({
                "money_joins": [{
                    "writer_key": "",
                    "peso_html_id": "p1c1",
                    "cent_html_id": "p1c3"
                }]
            })),
        )
        .is_err(),
        "an empty money writer key must be an error"
    );
}

#[test]
fn unsupported_css_units_are_errors_and_px_converts() {
    let html = |left: &str| {
        format!(
            r#"<html><body><div class="sheet"><div class="page" style="width:612pt;height:936pt"><div class="t" style="left:{left};top:10pt;font-size:8pt;line-height:8pt">X</div></div></div></body></html>"#
        )
    };
    let doc = bir_sheet::convert::sheetdoc::parse_with_writers(
        &html("1px"),
        &std::collections::BTreeMap::new(),
    );
    assert_eq!(doc.sheets[0].pages[0].texts[0].x, 0.75);
    assert!(
        std::panic::catch_unwind(|| {
            bir_sheet::convert::sheetdoc::parse_with_writers(
                &html("1em"),
                &std::collections::BTreeMap::new(),
            );
        })
        .is_err(),
        "em geometry must be rejected instead of reading as zero"
    );
}

#[test]
fn writer_right_aligned_amounts_carry_print_value_padding() {
    let (data, _) = converted("1600-pt-2018");
    let cells: BTreeMap<_, _> = data
        .papers
        .iter()
        .flat_map(|paper| &paper.pages)
        .flat_map(|page| &page.cells)
        .map(|cell| (cell.id.as_str(), cell))
        .collect();
    let amount = cells["p2c19"].inputs.first().expect("amount input");
    assert_eq!(amount.inset[1], 2.48, "right value inset includes 2 pt");
    let rate = cells["p2c20"].inputs.first().expect("rate input");
    assert_eq!(rate.inset[1], 0.48, "centred rates are not right padded");

    let (decimal_data, _) = converted("0605-1999");
    let decimal_cells: BTreeMap<_, _> = decimal_data
        .papers
        .iter()
        .flat_map(|paper| &paper.pages)
        .flat_map(|page| &page.cells)
        .map(|cell| (cell.id.as_str(), cell))
        .collect();
    let decimal = decimal_cells["p1c56"]
        .inputs
        .first()
        .expect("decimal input");
    assert_eq!(
        decimal.inset[1], 1.75,
        "preprinted-decimal peso values use 1 pt"
    );

    let (text_data, _) = converted("2307-2018");
    let text_cells: BTreeMap<_, _> = text_data
        .papers
        .iter()
        .flat_map(|paper| &paper.pages)
        .flat_map(|page| &page.cells)
        .map(|cell| (cell.id.as_str(), cell))
        .collect();
    let description = text_cells["p1c34"]
        .inputs
        .first()
        .expect("description input");
    assert_eq!(
        description.inset[1], 0.96,
        "description text is not numeric padding"
    );
    let month_amount = text_cells["p1c195"]
        .inputs
        .first()
        .expect("month amount input");
    assert_eq!(
        month_amount.inset[1], 2.96,
        "month amount columns are numeric"
    );

    let (quarterly_data, _) = converted("2550q-2024");
    let quarterly_cells: BTreeMap<_, _> = quarterly_data
        .papers
        .iter()
        .flat_map(|paper| &paper.pages)
        .flat_map(|page| &page.cells)
        .map(|cell| (cell.id.as_str(), cell))
        .collect();
    let income_payment = quarterly_cells["p2c219"]
        .inputs
        .first()
        .expect("income-payment amount input");
    assert_eq!(
        income_payment.inset[1], 2.5,
        "txtIncomePayment is numeric despite the txt/In boundary"
    );

    let (quarterly_data, _) = converted("1601-fq-2020");
    let quarterly_cells: BTreeMap<_, _> = quarterly_data
        .papers
        .iter()
        .flat_map(|paper| &paper.pages)
        .flat_map(|page| &page.cells)
        .map(|cell| (cell.id.as_str(), cell))
        .collect();
    let nature = quarterly_cells["p2c19"]
        .inputs
        .first()
        .expect("nature input");
    assert_eq!(
        nature.inset[1], 0.48,
        "nature-of-payment text is not numeric"
    );
    let amount = quarterly_cells["p2c20"]
        .inputs
        .first()
        .expect("amount input");
    assert_eq!(amount.inset[1], 2.48, "the paired amount column is numeric");
}

#[test]
fn repeated_money_targets_keep_the_first_and_repeat_boxes() {
    for (slug, writer_key, first, repeat) in [
        (
            "1606-2018",
            "frm1606:txtTax",
            ("p1c70", "p1c72"),
            ("p2c131", "p2c133"),
        ),
        (
            "1706-2018",
            "frm1706:txtTax",
            ("p1c84", "p1c86"),
            ("p2c152", "p2c154"),
        ),
    ] {
        let (data, _) = converted(slug);
        let join = data
            .writer_cells
            .money_joins
            .iter()
            .find(|join| join.writer_key == writer_key)
            .expect("repeated money join");
        let pairs: Vec<(&str, &str)> = join
            .cells
            .iter()
            .filter_map(|cell| {
                cell.cent_html_id
                    .as_deref()
                    .map(|cent| (cell.peso_html_id.as_str(), cent))
            })
            .collect();
        assert_eq!(pairs, vec![first, repeat], "{slug} repeated targets");
    }
}

fn repeated_writer_targets(data: &SheetData) -> BTreeMap<String, BTreeSet<Vec<String>>> {
    let mut targets: BTreeMap<String, BTreeSet<Vec<String>>> = BTreeMap::new();
    let mut add = |writer_key: &str, target: Vec<String>| {
        targets
            .entry(writer_key.to_string())
            .or_default()
            .insert(target);
    };
    for join in &data.writer_cells.joins {
        for html_id in &join.html_ids {
            add(&join.writer_key, vec![html_id.clone()]);
        }
    }
    for join in &data.writer_cells.peso_joins {
        for html_id in &join.html_ids {
            add(&join.writer_key, vec![html_id.clone()]);
        }
    }
    for join in &data.writer_cells.xbox_joins {
        for html_id in &join.html_ids {
            add(&join.writer_key, vec![html_id.clone()]);
        }
    }
    for join in &data.writer_cells.money_joins {
        for cell in &join.cells {
            add(
                &join.writer_key,
                [
                    cell.peso_html_id.clone(),
                    cell.cent_html_id.clone().unwrap_or_default(),
                    cell.decimal_html_id.clone().unwrap_or_default(),
                ]
                .into_iter()
                .filter(|id| !id.is_empty())
                .collect(),
            );
        }
    }
    for join in &data.writer_cells.date_joins {
        add(
            &join.writer_key,
            [
                join.mm_html_id.clone(),
                join.dd_html_id.clone().unwrap_or_default(),
                join.yyyy_html_id.clone(),
            ]
            .into_iter()
            .filter(|id| !id.is_empty())
            .collect(),
        );
    }
    targets
        .into_iter()
        .filter(|(_, targets)| targets.len() > 1)
        .collect()
}

#[test]
fn repeated_writer_target_inventory_is_committed() {
    let mut forms = 0usize;
    let mut keys = 0usize;
    for slug in slugs() {
        let (data, _) = converted(&slug);
        let repeated = repeated_writer_targets(&data);
        forms += usize::from(!repeated.is_empty());
        keys += repeated.len();
    }
    assert_eq!(forms, 8, "forms with repeated writer targets");
    assert_eq!(keys, 12, "writer keys with repeated targets");
}

#[test]
fn embedded_form_layouts_to_physical_a4() {
    let data = bir_sheet::embedded_sheet("1707-2021").expect("embedded sheet");
    let filled = bir_sheet::FilledSheet::empty(&data);
    let pages = bir_sheet::layout(&filled).expect("layout");
    assert_eq!(
        pages[0].size_pt,
        [bir_sheet::PAPER_WIDTH_PT, bir_sheet::PAPER_HEIGHT_PT]
    );
}

#[test]
fn sheet_digest_inventory_matches() {
    let regenerate = std::env::var_os("BIR_SHEET_GENERATE").is_some();
    let mut lines = String::new();
    for slug in slugs() {
        let json = fs::read_to_string(root().join("sheets").join(format!("{slug}.json"))).unwrap();
        lines.push_str(&format!(
            "{}  {:x}
",
            slug,
            Sha256::digest(json.as_bytes())
        ));
    }
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/sheet-digests.txt");
    if regenerate {
        fs::write(&path, lines).unwrap();
    } else {
        assert_eq!(
            fs::read_to_string(&path).unwrap_or_default(),
            lines,
            "sheet digest inventory is stale"
        );
    }
}

#[test]
fn band_and_derived_inventory_is_committed() {
    let mut forms_with_bands = 0usize;
    let mut bands = 0usize;
    let mut templates = 0usize;
    let mut derived_joins = 0usize;
    let mut rewrites = 0usize;
    for slug in slugs() {
        let (data, _) = converted(&slug);
        let form_bands: Vec<_> = data
            .papers
            .iter()
            .flat_map(|paper| &paper.pages)
            .flat_map(|page| &page.bands)
            .collect();
        forms_with_bands += usize::from(!form_bands.is_empty());
        bands += form_bands.len();
        templates += form_bands
            .iter()
            .filter(|band| band.template.is_some())
            .count();
        derived_joins += data.writer_cells.derived_joins.len();
        rewrites += data.writer_cells.rewrites.len();
    }
    assert_eq!(forms_with_bands, 28, "forms carrying band data");
    assert_eq!(bands, 76, "committed repeating-row bands");
    assert_eq!(templates, 61, "committed row templates");
    assert_eq!(
        derived_joins, 19,
        "committed derived joins (donor/estate, rate parts)"
    );
    assert_eq!(rewrites, 7, "committed print rewrites");
}

#[test]
fn source_indexes_pin_interleaved_print_document_order() {
    let (data, _) = converted("1707a-2021");
    let page = &data.papers[1].pages[0];
    let caption_index = |id: &str| {
        page.captions
            .iter()
            .find(|caption| caption.id == id)
            .unwrap_or_else(|| panic!("missing caption {id}"))
            .source_index
            .expect("caption source index")
    };
    let input_index = |id: &str| {
        page.cells
            .iter()
            .flat_map(|cell| {
                cell.inputs.iter().chain(
                    cell.comb_slots
                        .iter()
                        .filter_map(|slot| slot.input.as_ref()),
                )
            })
            .find(|input| input.id == id)
            .unwrap_or_else(|| panic!("missing input {id}"))
            .source_index
            .expect("input source index")
    };
    assert_eq!(input_index("p2c17-i"), 821);
    assert_eq!(caption_index("p2t20"), 822);
    assert_eq!(input_index("p2c19-s0"), 823);
    assert_eq!(input_index("p2c76-i"), 897);
    assert_eq!(caption_index("p2t48"), 898);
    assert_eq!(input_index("p2c78-s0"), 899);
}

#[test]
fn generated_sheet_data_validates() {
    let mut failures = Vec::new();
    for slug in slugs() {
        let (data, _) = converted(&slug);
        if let Err(error) = bir_sheet::validate_sheet(&data) {
            failures.push(format!("{slug}: {error}"));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn one_form_structurally_matches_the_html_oracle() {
    let (data, oracle) = converted("0619e-2018");
    let rebuilt = sheetdoc_from_data(&data);
    assert_eq!(
        oracle.unread, None,
        "0619e oracle has unread words: {:?}",
        oracle.unread
    );
    assert_eq!(rebuilt.sheets.len(), oracle.sheets.len());
    for (left, right) in rebuilt.sheets.iter().zip(&oracle.sheets) {
        assert_eq!(left.label, right.label);
        assert_eq!(left.flow, right.flow);
        assert_eq!(left.width, right.width);
        assert_eq!(left.height, right.height);
        assert_eq!(left.pages.len(), right.pages.len());
        for (left_page, right_page) in left.pages.iter().zip(&right.pages) {
            assert_eq!(left_page.transform, right_page.transform);
            assert_eq!(left_page.rules, right_page.rules);
            assert_eq!(left_page.texts, right_page.texts);
            assert_eq!(left_page.cells, right_page.cells);
        }
    }
}

/// Lines the sheets draw where BIR's own page shows them (`convert/lines.rs`):
/// again after the white field over them, and how many...
const DRAWN_AGAIN: [(&str, usize); 2] = [("0605-1999", 2), ("2550m-2007", 17)];
/// ...or raised by their own height, over the line of their row.
const RAISED: [(&str, usize); 3] = [("1702mx-2018c", 2), ("2200a-2020", 3), ("2200t-2020", 3)];
/// Lines the sheets draw up to the line they stop short of on BIR's page: two
/// corners of the boxes for the tax codes, and two pieces of a page's frame.
const REACH_FURTHER: [(&str, usize); 5] = [
    ("1702ex-2018", 2),
    ("1702mx-2018c", 2),
    ("1702q-2018", 2),
    ("1702rt-2018c", 2),
    ("2550m-2007", 2),
];

/// The boxes only the sheets have an input for: those BIR's page only draws
/// (`convert/drawn_boxes.rs`), and the totals the HTML gives an input when it
/// is filled.
const DRAWN_BOXES: &[(&str, &[&str])] = &[
    ("1600wp-2010", &["p1c241", "p1c243"]),
    ("1701ms-2024", &["p1c286b"]),
    ("1702mx-2018c", &["p1c162b"]),
    ("2550m-2007", &["p2c217b", "p2c223b"]),
    ("2550q-2024", &["p2c254b", "p2c254c", "p2c256b"]),
];

/// The second of two ticks in one cell of the HTML, which the sheets give a
/// box of its own (`convert/tick_cells.rs`).
const SECOND_TICKS: &[(&str, &[&str])] = &[
    (
        "1700-2018",
        &[
            "p1c13b", "p1c60b", "p1c75b", "p2c72b", "p2c77b", "p2c82b", "p2c87b",
        ],
    ),
    ("1701-2018", &["p2c36b", "p2c54b", "p2c59b"]),
    ("1701a-2018", &["p2c139b"]),
];

fn boxes_of(slug: &str, lists: &[(&str, &[&'static str])]) -> Vec<&'static str> {
    let of_form = lists.iter().filter(|(form, _)| *form == slug);
    of_form
        .flat_map(|(_, cells)| cells.iter().copied())
        .collect()
}

/// The boxes that end where one of those starts, that lead to the other of
/// their cell's two ticks, or that are the letter boxes beside a cell's words:
/// the HTML's are another size.
const OWN_SIZES: [(&str, &str); 13] = [
    ("1604f-2018", "p1c36"),
    ("1700-2018", "p1c60"),
    ("1701ms-2024", "p1c286"),
    ("1800-2018", "p1c15"),
    ("1800-2018", "p1c26"),
    ("1801-2018", "p1c13"),
    ("1801-2018", "p1c31"),
    ("1801-2018", "p1c32"),
    ("1801-2018", "p1c33"),
    ("1801-2018", "p1c112"),
    ("2200a-2020", "p1c111"),
    ("2200s-2018", "p1c29"),
    ("2552-2018", "p1c28"),
];

/// The form's boxes in the HTML with what only the sheets know of them, and
/// how many the HTML gives no key.
fn as_the_sheet_has_them(
    slug: &str,
    oracle: &[sheetdoc::CellBox],
    sheet: &[sheetdoc::CellBox],
) -> (Vec<sheetdoc::CellBox>, usize) {
    let mut keyed = 0;
    let boxes = oracle.iter().map(|cell| {
        let mut cell = cell.clone();
        let own = sheet.iter().find(|own| own.id == cell.id);
        if let Some(own) = own.filter(|own| cell.writer_key != own.writer_key) {
            if cell.writer_key.is_empty() {
                cell.writer_key.clone_from(&own.writer_key);
                keyed += 1;
            }
        }
        if let Some(own) = own.filter(|_| OWN_SIZES.contains(&(slug, cell.id.as_str()))) {
            let (was, is) = (
                [cell.x, cell.y, cell.w, cell.h],
                [own.x, own.y, own.w, own.h],
            );
            assert_ne!(was, is, "{slug} {}: the HTML's size", cell.id);
            [cell.x, cell.y, cell.w, cell.h] = is;
        }
        cell
    });
    (boxes.collect(), keyed)
}

/// Takes the lines out of both that go further at one end in `sheet` than in
/// `oracle`, by a line's weight or a row at most, and counts them.
fn without_lines_that_reach_further(
    sheet: &mut Vec<sheetdoc::Rule>,
    oracle: &mut Vec<sheetdoc::Rule>,
) -> usize {
    let is_line = |rule: &sheetdoc::Rule| {
        !rule.image && rule.path.is_empty() && rule.fill == "#000000" && rule.w.min(rule.h) < 2.0
    };
    let near = |a: f64, b: f64| (a - b).abs() < 0.006;
    let further = |rule: &sheetdoc::Rule, line: &sheetdoc::Rule| {
        let ends = |from: f64, length: f64, was_from: f64, was_length: f64| {
            let more = length - was_length;
            (0.4..=9.2).contains(&more)
                && (near(from, was_from) || near(from + length, was_from + was_length))
        };
        near(rule.x, line.x)
            && near(rule.w, line.w)
            && line.h > line.w
            && ends(rule.y, rule.h, line.y, line.h)
            || near(rule.y, line.y)
                && near(rule.h, line.h)
                && line.w > line.h
                && ends(rule.x, rule.w, line.x, line.w)
    };
    let mut count = 0;
    let mut at = 0;
    while at < oracle.len() {
        let line = &oracle[at];
        let longer = sheet
            .iter()
            .position(|rule| is_line(line) && is_line(rule) && further(rule, line));
        match longer {
            Some(longer) if !sheet.contains(line) => {
                sheet.remove(longer);
                oracle.remove(at);
                count += 1;
            }
            _ => at += 1,
        }
    }
    count
}

/// Takes the lines `sheet` draws later than `oracle` out of both, and counts
/// them: black, as wide as they were, their foot where it was.
fn without_lines_drawn_again(
    sheet: &mut Vec<sheetdoc::Rule>,
    oracle: &mut Vec<sheetdoc::Rule>,
) -> usize {
    let is_line = |rule: &sheetdoc::Rule| {
        !rule.image && rule.path.is_empty() && rule.fill == "#000000" && rule.w.min(rule.h) < 1.0
    };
    let (mut at, mut count) = (0, 0);
    while at < sheet.len().min(oracle.len()) {
        let line = &oracle[at];
        if sheet[at] == *line || !line.path.is_empty() && sheet[at].path == line.path {
            at += 1;
            continue;
        }
        let again = sheet[at..].iter().position(|rule| {
            is_line(line)
                && is_line(rule)
                && (rule.x, rule.w) == (line.x, line.w)
                && rule.y >= line.y
                && (rule.y + rule.h - line.y - line.h).abs() < 0.006
        });
        let Some(later) = again.filter(|later| *later > 0) else {
            break;
        };
        sheet.remove(at + later);
        oracle.remove(at);
        count += 1;
    }
    count
}

#[test]
fn every_form_structurally_matches_the_html_oracle() {
    let mut failures = Vec::new();
    let mut drawn_again: BTreeMap<String, usize> = BTreeMap::new();
    let mut raised_lines: BTreeMap<String, usize> = BTreeMap::new();
    let mut further_lines: BTreeMap<String, usize> = BTreeMap::new();
    let mut peso_strikes: BTreeMap<String, usize> = BTreeMap::new();
    let mut thicker_frames: BTreeMap<String, usize> = BTreeMap::new();
    let (mut own_count, mut own_keys) = (0, 0);
    for slug in slugs() {
        let (data, oracle) = converted(&slug);
        let rebuilt = sheetdoc_from_data(&data);
        if oracle.unread.is_some() {
            failures.push(format!("{slug}: unread {:?}", oracle.unread));
            continue;
        }
        // A last page that carries only its header is not in the sheet.
        let header_only = usize::from(HEADER_ONLY_LAST_PAGE.contains(&slug.as_str()));
        if rebuilt.sheets.len() + header_only != oracle.sheets.len() {
            failures.push(format!(
                "{slug}: sheets {}/{}",
                rebuilt.sheets.len(),
                oracle.sheets.len()
            ));
            continue;
        }
        for (sheet_index, (left, right)) in rebuilt.sheets.iter().zip(&oracle.sheets).enumerate() {
            let label = right.label.replace(
                &format!(" of {}", oracle.sheets.len()),
                &format!(" of {}", rebuilt.sheets.len()),
            );
            if left.label != label
                || left.flow != right.flow
                || left.width != right.width
                || left.height != right.height
            {
                failures.push(format!("{slug}: paper {sheet_index}"));
                break;
            }
            if left.pages.len() != right.pages.len() {
                failures.push(format!(
                    "{slug}: sheet {sheet_index} pages {}/{}",
                    left.pages.len(),
                    right.pages.len()
                ));
                break;
            }
            for (page_index, (left_page, right_page)) in
                left.pages.iter().zip(&right.pages).enumerate()
            {
                if left_page.transform != right_page.transform {
                    failures.push(format!(
                        "{slug}: sheet {sheet_index} page {page_index} transform"
                    ));
                    break;
                }
                if left_page.texts != right_page.texts {
                    failures.push(format!(
                        "{slug}: sheet {sheet_index} page {page_index} captions {}/{}",
                        left_page.texts.len(),
                        right_page.texts.len()
                    ));
                    break;
                }
                let own_boxes = [DRAWN_BOXES, SECOND_TICKS].map(|list| boxes_of(&slug, list));
                let own_boxes = own_boxes.concat();
                let left_cells: Vec<_> = left_page
                    .cells
                    .iter()
                    .filter(|cell| !own_boxes.contains(&cell.id.as_str()))
                    .cloned()
                    .collect();
                own_count += left_page.cells.len() - left_cells.len();
                let (right_cells, keyed) =
                    as_the_sheet_has_them(&slug, &right_page.cells, &left_cells);
                own_keys += keyed;
                if left_cells != right_cells {
                    let left_ids: std::collections::BTreeSet<_> =
                        left_cells.iter().map(|cell| cell.id.as_str()).collect();
                    let right_ids: std::collections::BTreeSet<_> =
                        right_cells.iter().map(|cell| cell.id.as_str()).collect();
                    let extra: Vec<_> = left_ids.difference(&right_ids).copied().collect();
                    failures.push(format!(
                        "{slug}: sheet {sheet_index} page {page_index} cells {}/{} extra {:?}",
                        left_cells.len(),
                        right_page.cells.len(),
                        extra
                    ));
                    break;
                }
                let (mut left_rules, mut right_rules) =
                    (left_page.rules.clone(), right_page.rules.clone());
                if REACH_FURTHER.iter().any(|(form, _)| *form == slug) {
                    *further_lines.entry(slug.clone()).or_default() +=
                        without_lines_that_reach_further(&mut left_rules, &mut right_rules);
                }
                if DRAWN_AGAIN.iter().any(|(form, _)| *form == slug) {
                    *drawn_again.entry(slug.clone()).or_default() +=
                        without_lines_drawn_again(&mut left_rules, &mut right_rules);
                }
                if left_rules.len() != right_rules.len() {
                    failures.push(format!(
                        "{slug}: sheet {sheet_index} page {page_index} rules {}/{}",
                        left_rules.len(),
                        right_rules.len()
                    ));
                    break;
                }
                for (rule_index, (left_rule, right_rule)) in
                    left_rules.iter().zip(&right_rules).enumerate()
                {
                    let same_kind = left_rule.image == right_rule.image
                        && left_rule.path.is_empty() == right_rule.path.is_empty();
                    let same_paint = left_rule.x == right_rule.x
                        && left_rule.y == right_rule.y
                        && left_rule.w == right_rule.w
                        && left_rule.h == right_rule.h
                        && left_rule.fill == right_rule.fill
                        && left_rule.href == right_rule.href
                        && left_rule.path == right_rule.path
                        && left_rule.stroke == right_rule.stroke
                        && left_rule.stroke_width == right_rule.stroke_width
                        && left_rule.fill_rule == right_rule.fill_rule
                        && left_rule.matrix == right_rule.matrix;
                    // A path's x/y/w/h are SVG element attributes, not paint geometry; the data model keeps the painted path itself.
                    let same_path = !left_rule.path.is_empty()
                        && left_rule.path == right_rule.path
                        && left_rule.fill == right_rule.fill
                        && left_rule.stroke == right_rule.stroke
                        && left_rule.stroke_width == right_rule.stroke_width
                        && left_rule.fill_rule == right_rule.fill_rule
                        && left_rule.matrix == right_rule.matrix;
                    // A peso sign's strike sits on its P as the sheet prints it
                    // (`ops::place_peso_strikes`): only its left edge and
                    // width differ from the oracle's.
                    let placed_peso_strike = same_kind
                        && !same_paint
                        && !left_rule.image
                        && left_rule.path.is_empty()
                        && left_rule.y == right_rule.y
                        && left_rule.h == right_rule.h
                        && left_rule.h <= 1.0
                        && left_rule.w.max(right_rule.w) <= 12.0
                        && (left_rule.x - right_rule.x).abs() <= 7.0
                        && left_rule.fill == right_rule.fill
                        && left_rule.stroke == right_rule.stroke
                        && left_rule.stroke_width == right_rule.stroke_width
                        && left_rule.matrix == right_rule.matrix;
                    if placed_peso_strike {
                        *peso_strikes.entry(slug.clone()).or_default() += 1;
                        continue;
                    }
                    let raised = same_kind
                        && !left_rule.image
                        && left_rule.path.is_empty()
                        && left_rule.x == right_rule.x
                        && (left_rule.w, left_rule.h) == (right_rule.w, right_rule.h)
                        && left_rule.h < 1.0
                        && (right_rule.y - left_rule.y - left_rule.h).abs() < 0.006
                        && left_rule.fill == right_rule.fill
                        && left_rule.matrix == right_rule.matrix;
                    if raised {
                        *raised_lines.entry(slug.clone()).or_default() += 1;
                        continue;
                    }
                    // A frame closes as thick as its sides
                    // (`page_shape::close_frames`): its closing line and the
                    // ends of its sides reach further, nothing else.
                    let closes_frame = same_kind
                        && !same_paint
                        && !left_rule.image
                        && left_rule.path.is_empty()
                        && left_rule.x == right_rule.x
                        && (0.0..=1.0).contains(&(right_rule.y - left_rule.y))
                        && left_rule.w == right_rule.w
                        && (0.0..=1.5).contains(&(left_rule.h - right_rule.h))
                        && left_rule.w.min(left_rule.h) <= 1.5
                        && left_rule.fill == right_rule.fill
                        && left_rule.stroke == right_rule.stroke
                        && left_rule.stroke_width == right_rule.stroke_width
                        && left_rule.matrix == right_rule.matrix;
                    if closes_frame {
                        *thicker_frames.entry(slug.clone()).or_default() += 1;
                        continue;
                    }
                    if !same_kind || (!same_paint && !same_path) {
                        failures.push(format!(
                            "{slug}: sheet {sheet_index} page {page_index} rule {rule_index}"
                        ));
                        break;
                    }
                }
                if failures.last().is_some_and(|failure| {
                    failure.starts_with(&format!("{slug}: sheet {sheet_index} page {page_index}"))
                }) {
                    break;
                }
            }
        }
    }
    assert!(
        failures.is_empty(),
        "{}",
        failures.join(
            "
"
        )
    );
    assert_eq!(
        peso_strikes,
        BTreeMap::from([
            ("1701-2018".to_string(), 2),
            ("1701a-2018".to_string(), 2),
            ("1701q-2018".to_string(), 4),
        ]),
        "peso-sign strikes placed on their P"
    );
    let named = |lines: &[(&str, usize)]| -> BTreeMap<String, usize> {
        lines
            .iter()
            .map(|(slug, count)| (slug.to_string(), *count))
            .collect()
    };
    let listed = [DRAWN_BOXES, SECOND_TICKS].concat();
    let listed: usize = listed.iter().map(|(_, cells)| cells.len()).sum();
    assert_eq!(own_count, listed, "boxes only the sheets have");
    assert_eq!(own_keys, 38, "boxes the HTML has and names no key for");
    assert_eq!(drawn_again, named(&DRAWN_AGAIN), "lines drawn again");
    assert_eq!(
        raised_lines,
        named(&RAISED),
        "lines raised over their row's"
    );
    assert_eq!(
        further_lines,
        named(&REACH_FURTHER),
        "lines drawn up to the line they close a box or the frame with"
    );
    assert_eq!(
        thicker_frames
            .keys()
            .map(String::as_str)
            .collect::<Vec<_>>(),
        [
            "0619f-2018",
            "1601c-2018",
            "1603q-2018",
            "2200a-2020",
            "2200c-2018",
            "2200t-2020",
            "2551q-2018",
        ],
        "forms with a frame closed as thick as its sides: {thicker_frames:?}"
    );
}

fn quoted_attr(tag: &str, name: &str) -> Option<String> {
    let needle = format!("{name}=\"");
    let at = tag.find(&needle)? + needle.len();
    let end = tag[at..].find('"')? + at;
    Some(tag[at..end].to_string())
}

fn raw_input_ids(slug: &str) -> std::collections::BTreeSet<String> {
    let html =
        fs::read_to_string(root().join("html-frozen").join(slug).join("index.html")).unwrap();
    let mut out = std::collections::BTreeSet::new();
    let mut rest = html.as_str();
    let mut template_depth = 0usize;
    while let Some(at) = rest.find('<') {
        let after = &rest[at..];
        let Some(end) = after.find('>') else {
            break;
        };
        let tag = &after[..=end];
        if tag.starts_with("<template") {
            template_depth += 1;
        } else if tag.starts_with("</template") {
            template_depth = template_depth.saturating_sub(1);
        } else if template_depth == 0
            && tag.starts_with("<input")
            && let Some(id) = quoted_attr(tag, "id")
        {
            out.insert(id);
        }
        rest = &after[end + 1..];
    }
    out
}

fn raw_input_names(slug: &str) -> BTreeSet<String> {
    let html =
        fs::read_to_string(root().join("html-frozen").join(slug).join("index.html")).unwrap();
    let mut out = BTreeSet::new();
    let mut rest = html.as_str();
    while let Some(at) = rest.find('<') {
        let after = &rest[at..];
        let Some(end) = after.find('>') else {
            break;
        };
        let tag = &after[..=end];
        if tag.starts_with("<input")
            && let Some(name) = quoted_attr(tag, "name")
        {
            out.insert(name);
        }
        rest = &after[end + 1..];
    }
    out
}

fn expected_input_ids(slug: &str, data: &SheetData) -> BTreeSet<String> {
    let mut out = raw_input_ids(slug);
    if HEADER_ONLY_LAST_PAGE.contains(&slug) {
        let page = format!("p{}c", data.papers.len() + 1);
        out.retain(|id| !id.starts_with(&page));
    }
    let drawn = boxes_of(slug, DRAWN_BOXES).into_iter();
    out.extend(drawn.map(|cell| format!("{cell}-i")));
    let mut targets = BTreeSet::new();
    for join in &data.writer_cells.joins {
        targets.extend(join.html_ids.iter().cloned());
    }
    for join in &data.writer_cells.derived_joins {
        if matches!(
            join.op,
            DerivedJoinOp::Key { .. } | DerivedJoinOp::Line { .. } | DerivedJoinOp::Concat { .. }
        ) {
            targets.insert(join.html_id.clone());
        }
    }
    let html =
        fs::read_to_string(root().join("html-frozen").join(slug).join("index.html")).unwrap();
    let names = raw_input_names(slug);
    for html_id in targets {
        if names.contains(&html_id) {
            continue;
        }
        let needle = format!("<div id=\"{html_id}\"");
        let Some(start) = html.find(&needle) else {
            continue;
        };
        let Some(gt_rel) = html[start..].find('>') else {
            continue;
        };
        let open_end = start + gt_rel + 1;
        if html[open_end..].starts_with("</div>") {
            out.insert(format!("{html_id}-i"));
        }
    }
    out
}

fn data_input_ids(data: &SheetData) -> std::collections::BTreeSet<String> {
    let mut out = std::collections::BTreeSet::new();
    for paper in &data.papers {
        for page in &paper.pages {
            for cell in &page.cells {
                out.extend(
                    cell.inputs
                        .iter()
                        .filter(|input| !input.id.is_empty())
                        .map(|input| input.id.clone()),
                );
                out.extend(
                    cell.comb_slots
                        .iter()
                        .filter_map(|slot| slot.input.as_ref())
                        .filter(|input| !input.id.is_empty())
                        .map(|input| input.id.clone()),
                );
            }
        }
    }
    out
}

#[test]
fn every_non_template_input_is_committed_exactly_once() {
    for slug in slugs() {
        let (data, _) = converted(&slug);
        assert_eq!(
            data_input_ids(&data),
            expected_input_ids(&slug, &data),
            "{slug}: input inventory differs"
        );
    }
}
