use std::collections::{BTreeMap, HashMap};

use bir_sheet::{FilledPage, FilledSheet, RuleData, SheetData};

fn special_fields(value: &str) -> BTreeMap<String, String> {
    let sample = bir_sheet_test_fixtures::print_map_samples()
        .into_iter()
        .find(|sample| sample.sample == "1701MS-122025-special")
        .unwrap();
    let mut fields = sample.fields.clone();
    fields.insert(
        "derived:foreign_tax_credits_description".to_string(),
        value.to_string(),
    );
    fields
}

fn fill_1701ms(fields: &BTreeMap<String, String>) -> (SheetData, FilledSheet) {
    let sheet = bir_sheet::embedded_sheet("1701ms-2024").unwrap();
    let filled = bir_sheet::fill_sheet(&sheet, fields).unwrap();
    (sheet, filled)
}

fn oracle_html(fields: &BTreeMap<String, String>) -> String {
    bir_print::frozen_html::filled_document_with_report("1701ms-2024", fields, None)
        .unwrap()
        .html
}

fn attr<'a>(tag: &'a str, name: &str) -> Option<&'a str> {
    let needle = format!(" {name}=\"");
    let at = tag.find(&needle)? + needle.len();
    let end = tag[at..].find('"')? + at;
    Some(&tag[at..end])
}

fn style_pt(style: &str, name: &str) -> Option<f64> {
    style.split(';').find_map(|declaration| {
        let declaration = declaration.trim();
        let value = declaration.strip_prefix(name)?.strip_prefix(':')?.trim();
        value.strip_suffix("pt")?.parse().ok()
    })
}

fn cents(value: f64) -> i64 {
    (value * 100.0).round() as i64
}

#[derive(Default, PartialEq, Eq, Debug)]
struct OracleGeometry {
    rects: Vec<(i64, i64, i64, i64, String)>,
    cells: HashMap<String, (i64, i64, i64, i64)>,
    captions: HashMap<String, (i64, i64)>,
}

fn oracle_page(html: &str, page_number: usize) -> &str {
    let start = html.find(&format!("id=\"page-{page_number}\"")).unwrap();
    let next = format!("id=\"page-{}\"", page_number + 1);
    let end = [
        html[start..].find(&next).map(|at| start + at),
        html[start..]
            .find("class=\"page page-continuation")
            .map(|at| start + at),
        html[start..].find("</body>").map(|at| start + at),
    ]
    .into_iter()
    .flatten()
    .min()
    .unwrap_or(html.len());
    &html[start..end]
}

fn oracle_geometry(html: &str, page_number: usize, prefix: &str) -> OracleGeometry {
    let page = oracle_page(html, page_number);
    let mut geometry = OracleGeometry::default();
    let mut scan = 0;
    while let Some(rel) = page[scan..].find("<rect ") {
        let start = scan + rel;
        let Some(end_rel) = page[start..].find('>') else {
            break;
        };
        let tag = &page[start..start + end_rel + 1];
        let number = |name: &str| {
            attr(tag, name)
                .and_then(|value| value.parse::<f64>().ok())
                .map(cents)
                .unwrap_or(0)
        };
        geometry.rects.push((
            number("x"),
            number("y"),
            number("width"),
            number("height"),
            attr(tag, "fill").unwrap_or("").to_string(),
        ));
        scan = start + end_rel + 1;
    }

    scan = 0;
    while let Some(rel) = page[scan..].find("<div ") {
        let start = scan + rel;
        let Some(end_rel) = page[start..].find('>') else {
            break;
        };
        let tag = &page[start..start + end_rel + 1];
        scan = start + end_rel + 1;
        let Some(id) = attr(tag, "id") else {
            continue;
        };
        let Some(style) = attr(tag, "style") else {
            continue;
        };
        if id.starts_with(&format!("{prefix}c")) {
            let values = ["left", "top", "width", "height"].map(|name| style_pt(style, name));
            if let [Some(x), Some(y), Some(w), Some(h)] = values {
                geometry
                    .cells
                    .insert(id.to_string(), (cents(x), cents(y), cents(w), cents(h)));
            }
        } else if id.starts_with(&format!("{prefix}t"))
            && let (Some(x), Some(y)) = (style_pt(style, "left"), style_pt(style, "top"))
        {
            geometry
                .captions
                .insert(id.to_string(), (cents(x), cents(y)));
        }
    }
    geometry.rects.sort();
    geometry
}

fn native_geometry(page: &FilledPage) -> OracleGeometry {
    let mut geometry = OracleGeometry::default();
    for rule in &page.rules {
        if let RuleData::Rect(rect) = rule {
            geometry.rects.push((
                cents(rect.x),
                cents(rect.y),
                cents(rect.w),
                cents(rect.h),
                rect.fill.clone(),
            ));
        }
    }
    geometry.rects.sort();
    for cell in &page.cells {
        let cell = &cell.cell;
        geometry.cells.insert(
            cell.id.clone(),
            (cents(cell.x), cents(cell.y), cents(cell.w), cents(cell.h)),
        );
    }
    for caption in &page.captions {
        geometry
            .captions
            .insert(caption.id.clone(), (cents(caption.x), cents(caption.y)));
    }
    geometry
}

fn oracle_band_boxes(html: &str, page_number: usize, cell_id: &str) -> Vec<(i64, i64, i64, i64)> {
    let page = oracle_page(html, page_number);
    let marker = format!("data-rule6-band=\"true\" data-rule6-of=\"{cell_id}\"");
    let at = page.find(&marker).unwrap();
    let div_start = page[..at].rfind("<div").unwrap();
    let div_end = page[at..].find("</div>").unwrap() + at;
    let div = &page[div_start..div_end];
    let tag_end = div.find('>').unwrap();
    let div_tag = &div[..tag_end + 1];
    let div_style = attr(div_tag, "style").unwrap();
    let div_x = style_pt(div_style, "left").unwrap();
    let div_y = style_pt(div_style, "top").unwrap();
    let mut boxes = Vec::new();
    let mut scan = tag_end + 1;
    while let Some(rel) = div[scan..].find("<input") {
        let start = scan + rel;
        let end = div[start..].find('>').unwrap() + start + 1;
        let tag = &div[start..end];
        let style = attr(tag, "style").unwrap();
        let top = style_pt(style, "top").unwrap();
        let width = style_pt(style, "width").unwrap();
        let height = style_pt(style, "height").unwrap();
        boxes.push((
            cents(div_x + 3.0),
            cents(div_y + top + 1.0),
            cents(width),
            cents(height),
        ));
        scan = end;
    }
    boxes
}

fn oracle_input_value(html: &str, page_number: usize, cell_id: &str) -> String {
    let page = oracle_page(html, page_number);
    let cell_at = page.find(&format!("<div id=\"{cell_id}\"")).unwrap();
    let input_at = page[cell_at..].find("<input").unwrap() + cell_at;
    let input_end = page[input_at..].find('>').unwrap() + input_at + 1;
    attr(&page[input_at..input_end], "value")
        .unwrap_or("")
        .to_string()
}

fn oracle_band_texts(html: &str, page_number: usize, cell_id: &str) -> Vec<String> {
    let page = oracle_page(html, page_number);
    let marker = format!("data-rule6-band=\"true\" data-rule6-of=\"{cell_id}\"");
    let at = page.find(&marker).unwrap();
    let div_start = page[..at].rfind("<div").unwrap();
    let div_end = page[at..].find("</div>").unwrap() + at;
    let div = &page[div_start..div_end];
    let mut texts = Vec::new();
    let mut scan = 0;
    while let Some(rel) = div[scan..].find("<input") {
        let start = scan + rel;
        let end = div[start..].find('>').unwrap() + start + 1;
        texts.push(html_unescape(attr(&div[start..end], "value").unwrap_or("")));
        scan = end;
    }
    texts
}

fn native_generated_boxes(
    filled: &FilledSheet,
    paper_index: usize,
    page_index: usize,
    cell_id: &str,
) -> Vec<(i64, i64, i64, i64)> {
    filled.papers[paper_index].pages[page_index]
        .cells
        .iter()
        .find(|cell| cell.cell.id == cell_id)
        .unwrap()
        .runs
        .iter()
        .filter(|run| run.input_id.is_none())
        .map(|run| {
            (
                cents(run.text.x),
                cents(run.text.y),
                cents(run.text.w),
                cents(run.text.h),
            )
        })
        .collect()
}

/// The page's rectangles are the oracle's, with two exceptions. The sheet
/// places a peso sign's strike on its P as the P prints
/// (`ops::place_peso_strikes`), so only its left edge and width differ. And it
/// closes a frame as thick as its sides (`page_shape::close_frames`), so its
/// thin closing line and the lower ends of its sides differ.
fn assert_rects_match_oracle(
    native: &[(i64, i64, i64, i64, String)],
    oracle: &[(i64, i64, i64, i64, String)],
) {
    let mut only_oracle = oracle.to_vec();
    let mut only_native = Vec::new();
    for rect in native {
        match only_oracle.iter().position(|other| other == rect) {
            Some(at) => {
                only_oracle.remove(at);
            }
            None => only_native.push(rect.clone()),
        }
    }
    let by_row = |rect: &(i64, i64, i64, i64, String)| (rect.1, rect.0);
    only_native.sort_by_key(by_row);
    only_oracle.sort_by_key(by_row);
    type Rect = (i64, i64, i64, i64, String);
    let strike = |placed: &Rect, drawn: &Rect| {
        placed.1 == drawn.1
            && placed.3 == drawn.3
            && placed.3 <= 100
            && placed.2.max(drawn.2) <= 1200
            && (placed.0 - drawn.0).abs() <= 700
    };
    let closing = |thick: &Rect, thin: &Rect| {
        let line = thick.2 > 25_000 && thin.3 < thick.3 && thick.3 == 144;
        let side = thick.2 == 144 && thick.1 == thin.1 && thick.3 > thin.3;
        thick.0 == thin.0
            && thick.2 == thin.2
            && (line || side)
            && (thin.1 - thick.1).abs() <= 100
            && (thick.1 + thick.3 - thin.1 - thin.3).abs() <= 150
    };
    let named = only_native.len() == only_oracle.len()
        && only_native.iter().zip(&only_oracle).all(|(native, drawn)| {
            native.4 == drawn.4 && (strike(native, drawn) || closing(native, drawn))
        });
    assert!(
        named,
        "page rectangle geometry: only native {only_native:?}, only the oracle {only_oracle:?}"
    );
}

fn assert_page_geometry_matches_oracle(
    html: &str,
    filled: &FilledSheet,
    paper_index: usize,
    page_index: usize,
    page_number: usize,
    prefix: &str,
) {
    let oracle = oracle_geometry(html, page_number, prefix);
    let native = native_geometry(&filled.papers[paper_index].pages[page_index]);
    assert_rects_match_oracle(&native.rects, &oracle.rects);
    assert_eq!(native.cells, oracle.cells, "page 2 cell geometry");
    let sheet = bir_sheet::embedded_sheet(&filled.slug).unwrap();
    let printed = &sheet.papers[paper_index].pages[page_index].captions;
    for (id, position) in &oracle.captions {
        // The oracle leaves BIR's zeros behind a branch; native prints the
        // branch in their place (`branch_tests`).
        let zeros = printed
            .iter()
            .any(|caption| caption.id == *id && caption.text.chars().all(|c| c == '0' || c == ' '));
        if zeros && !native.captions.contains_key(id) {
            continue;
        }
        assert_eq!(
            native.captions.get(id),
            Some(position),
            "caption {id} position"
        );
    }
}

fn cell<'a>(filled: &'a FilledSheet, id: &str) -> &'a bir_sheet::FilledCell {
    filled.papers[1].pages[0]
        .cells
        .iter()
        .find(|cell| cell.cell.id == id)
        .unwrap()
}

fn close(actual: f64, expected: f64) {
    assert!((actual - expected).abs() < 0.005, "{actual} != {expected}");
}

#[test]
fn uppercase_specify_inserts_the_oracle_band_and_exact_page_geometry() {
    let fields = special_fields("SAMPLE FOREIGN CREDIT");
    let html = oracle_html(&fields);
    assert_eq!(oracle_page(&html, 2).matches("data-rule6-band").count(), 1);
    let (_, filled) = fill_1701ms(&fields);
    assert_page_geometry_matches_oracle(&html, &filled, 1, 0, 2, "p2");

    let cell = cell(&filled, "p2c177");
    let texts: Vec<&str> = cell.runs.iter().map(|run| run.text.text.as_str()).collect();
    assert_eq!(texts, ["SAMPLE FOREIGN", "CREDIT"]);
    assert_eq!(cell.runs[0].input_id.as_deref(), Some("p2c177-i"));
    assert_eq!(cell.runs[1].input_id, None);
    close(cell.runs[1].text.x, 18.6);
    close(cell.runs[1].text.y, 761.28);
    close(cell.runs[1].text.w, 305.7);
    close(cell.runs[1].text.h, 11.0);
    close(cell.runs[1].text.size, 8.5);
}

#[test]
fn cell_only_rewrite_survives_when_another_band_inserts() {
    let mut fields = special_fields("Sample foreign credit");
    fields.insert(
        "derived:other_credits_description".to_string(),
        "SAMPLE OTHER CREDIT SAMPLE OTHER CREDIT SAMPLE OTHER CREDIT".to_string(),
    );
    let html = oracle_html(&fields);
    let oracle_text = oracle_input_value(&html, 2, "p2c177");
    let (_, filled) = fill_1701ms(&fields);
    assert_page_geometry_matches_oracle(&html, &filled, 1, 0, 2, "p2");
    let native_text = cell(&filled, "p2c177").runs[0].text.text.clone();
    assert_eq!(native_text, oracle_text);
    assert_eq!(oracle_text, "Sample foreign credit");
    assert!(
        !bir_print::frozen_html::overflow_warnings(&html)
            .iter()
            .any(|warning| warning.value.contains("Sample foreign credit"))
    );
    assert!(
        !filled
            .papers
            .iter()
            .flat_map(|paper| &paper.strips)
            .flat_map(|strip| &strip.cells)
            .flat_map(|cell| &cell.runs)
            .any(|run| run.text.text.contains("Sample foreign credit"))
    );
    assert!(
        cell(&filled, "p2c179")
            .runs
            .iter()
            .any(|run| run.input_id.is_none())
    );
    assert!(
        !cell(&filled, "p2c177")
            .runs
            .iter()
            .any(|run| run.input_id.is_none())
    );
}

#[test]
fn mixed_case_cell_only_composition_keeps_the_oracle_legacy_output() {
    let fields = special_fields("Sample foreign credit");
    let html = oracle_html(&fields);
    assert_eq!(oracle_page(&html, 2).matches("data-rule6-band").count(), 0);
    let (_, filled) = fill_1701ms(&fields);
    assert_page_geometry_matches_oracle(&html, &filled, 1, 0, 2, "p2");

    let cell = cell(&filled, "p2c177");
    assert_eq!(cell.runs.len(), 1);
    assert_eq!(cell.runs[0].text.text, "SAMPLE FOREIGN...");
    close(cell.runs[0].text.size, 8.55);
}

fn html_unescape(text: &str) -> String {
    text.replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
}

fn oracle_rule6_texts(html: &str) -> (Vec<String>, bool) {
    let input_at = html.find("id=\"p2c177-i\"").unwrap();
    let tag_start = html[..input_at].rfind('<').unwrap();
    let tag_end = html[input_at..].find('>').unwrap() + input_at + 1;
    let input_tag = &html[tag_start..tag_end];
    let mut texts = vec![html_unescape(attr(input_tag, "value").unwrap())];

    let band_at = html
        .find("data-rule6-band=\"true\" data-rule6-of=\"p2c177\"")
        .unwrap();
    let band_end = html[band_at..].find("</div>").unwrap() + band_at;
    let band = &html[band_at..band_end];
    let mut truncated = false;
    let mut scan = 0;
    while let Some(rel) = band[scan..].find("<input") {
        let start = scan + rel;
        let end = band[start..].find('>').unwrap() + start + 1;
        let tag = &band[start..end];
        texts.push(html_unescape(attr(tag, "value").unwrap()));
        truncated |= tag.contains("data-writer-value=");
        scan = end;
    }
    (texts, truncated)
}

#[test]
fn a_too_long_rule6_band_truncates_whole_words_and_carries_the_full_value() {
    let full = "UNIT 1203 TWELFTH FLOOR CURVE BUILDING BONIFACIO GLOBAL CITY TAGUIG METRO MANILA "
        .repeat(12);
    let fields = special_fields(&full);
    let html = oracle_html(&fields);
    let (oracle_texts, oracle_truncated) = oracle_rule6_texts(&html);
    assert!(oracle_truncated);
    let (_, filled) = fill_1701ms(&fields);
    assert_page_geometry_matches_oracle(&html, &filled, 1, 0, 2, "p2");

    let cell = cell(&filled, "p2c177");
    let native_texts: Vec<&str> = cell.runs.iter().map(|run| run.text.text.as_str()).collect();
    assert_eq!(native_texts, oracle_texts);
    let last = native_texts.last().unwrap();
    assert!(last.ends_with("..."));
    let stem = last.strip_suffix("...").unwrap();
    let last_word = stem.split_whitespace().last().unwrap();
    assert!(
        full.split_whitespace().any(|word| word == last_word),
        "the ellipsis follows a whole printed word"
    );

    // The table may run over more than one additional sheet.
    let sheets: Vec<_> = filled.papers[1]
        .strips
        .iter()
        .filter(|strip| {
            strip
                .captions
                .iter()
                .any(|caption| caption.text.starts_with("Entries continued from the form"))
        })
        .collect();
    assert!(
        !sheets.is_empty(),
        "truncated Rule 6 entry continuation strip"
    );
    assert!(
        sheets
            .iter()
            .flat_map(|strip| &strip.cells)
            .any(|cell| { cell.runs.iter().any(|run| run.text.text == full.trim()) }),
        "the full untruncated Rule 6 value reaches the additional sheet"
    );
}

#[test]
fn simultaneous_rule6_insertions_shift_like_the_oracle() {
    let mut fields = BTreeMap::new();
    fields.insert(
        "derived:foreign_tax_credits_description".to_string(),
        "UNIT 1203 TWELFTH FLOOR CURVE BUILDING BONIFACIO GLOBAL CITY TAGUIG METRO MANILA UNIT 1203 TWELFTH FLOOR CURVE BUILDING".to_string(),
    );
    fields.insert(
        "derived:other_credits_description".to_string(),
        "SECOND SPECIFY TEXT WITH MANY WORDS TO EXERCISE THE OTHER CREDITS BAND WRAPPING AND SHIFTING BEHAVIOR".to_string(),
    );
    let html = oracle_html(&fields);
    assert_eq!(oracle_page(&html, 2).matches("data-rule6-band").count(), 2);
    let (_, filled) = fill_1701ms(&fields);
    assert_page_geometry_matches_oracle(&html, &filled, 1, 0, 2, "p2");
    assert!(
        cell(&filled, "p2c177")
            .runs
            .iter()
            .filter(|run| run.input_id.is_none())
            .count()
            > 1
    );
    assert!(
        cell(&filled, "p2c179")
            .runs
            .iter()
            .filter(|run| run.input_id.is_none())
            .count()
            > 1
    );
}

#[test]
fn rule6_band_shifts_the_branch_with_its_boxes() {
    let long = "ITEM 41 SPECIFY TEXT WITH ENOUGH WORDS TO WRAP INTO A RULE 6 BAND ".repeat(5);
    let fields = BTreeMap::from([
        ("frm1701A:txt41Desc".to_string(), long),
        ("frm1701A:txtSpouseTIN3".to_string(), "453".to_string()),
        (
            "frm1701A:txtSpouseBranchCode".to_string(),
            "00001".to_string(),
        ),
    ]);
    let sheet = bir_sheet::embedded_sheet("1701a-2018").unwrap();
    let original_slot_y = sheet.papers[1].pages[0]
        .cells
        .iter()
        .find(|cell| cell.id == "p2c124")
        .unwrap()
        .comb_slots[4]
        .y;
    let filled = bir_sheet::fill_sheet(&sheet, &fields).unwrap();
    let cell = cell(&filled, "p2c124");
    let final_slot = &cell.cell.comb_slots[4];
    assert!(
        final_slot.y > original_slot_y + 10.0,
        "the Rule 6 band insertion shifts the spouse branch comb"
    );
    let final_run = cell
        .runs
        .iter()
        .find(|run| run.slot_index == Some(4) && run.text.text == "1")
        .expect("the final injected spouse branch digit");
    close(final_run.text.x, final_slot.x);
    close(final_run.text.y, final_slot.y);
}

/// Rule 6 fields whose lines break at other words than the HTML oracle's:
/// (slug, writer key, the lines the sheet prints for the test's long value,
/// why). The words, their order and the text boxes still equal the oracle's.
const NATIVE_LINE_BREAKS: &[(&str, &str, &[&str], &str)] = &[(
    "1603q-2018",
    "frm1603Q:txt16Other",
    &[
        "UNIT 1203 TWELFTH FLOOR CURVE",
        "BUILDING BONIFACIO GLOBAL CITY TAGUIG METRO MANILA UNIT 1203 TWELFTH",
        "FLOOR CURVE BUILDING BONIFACIO GLOBAL CITY",
    ],
    "values print in Arimo on all 44 forms (owner decision 2026-12-17); Arimo is wider than the oracle's face, so a line holds one word less",
)];

#[test]
fn every_committed_rule6_field_matches_the_oracle_page() {
    let long = "UNIT 1203 TWELFTH FLOOR CURVE BUILDING BONIFACIO GLOBAL CITY TAGUIG METRO MANILA UNIT 1203 TWELFTH FLOOR CURVE BUILDING BONIFACIO GLOBAL CITY";
    let mut count = 0;
    for slug in bir_sheet::embedded_slugs() {
        let sheet = bir_sheet::embedded_sheet(slug).unwrap();
        for (paper_index, paper) in sheet.papers.iter().enumerate() {
            for (page_index, page) in paper.pages.iter().enumerate() {
                let Some(layout) = &page.rule6_layout else {
                    continue;
                };
                for rule6 in &layout.rule6_fields {
                    count += 1;
                    let mut fields = BTreeMap::new();
                    fields.insert(rule6.writer_key.clone(), long.to_string());
                    let html =
                        bir_print::frozen_html::filled_document_with_report(slug, &fields, None)
                            .unwrap()
                            .html;
                    let filled = bir_sheet::fill_sheet(&sheet, &fields).unwrap();
                    assert_page_geometry_matches_oracle(
                        &html,
                        &filled,
                        paper_index,
                        page_index,
                        layout.page as usize,
                        &format!("p{}", layout.page),
                    );
                    assert_eq!(
                        native_generated_boxes(&filled, paper_index, page_index, &rule6.cell_id),
                        oracle_band_boxes(&html, layout.page as usize, &rule6.cell_id),
                        "{slug} {} Rule 6 text box geometry",
                        rule6.writer_key
                    );
                    let mut oracle_texts = vec![html_unescape(&oracle_input_value(
                        &html,
                        layout.page as usize,
                        &rule6.cell_id,
                    ))];
                    oracle_texts.extend(oracle_band_texts(
                        &html,
                        layout.page as usize,
                        &rule6.cell_id,
                    ));
                    let cell = filled.papers[paper_index].pages[page_index]
                        .cells
                        .iter()
                        .find(|cell| cell.cell.id == rule6.cell_id)
                        .unwrap();
                    let native_texts: Vec<&str> =
                        cell.runs.iter().map(|run| run.text.text.as_str()).collect();
                    let pinned = NATIVE_LINE_BREAKS.iter().find(|(pinned_slug, key, _, _)| {
                        *pinned_slug == slug && *key == rule6.writer_key
                    });
                    if let Some((_, _, lines, reason)) = pinned {
                        assert_eq!(
                            native_texts, *lines,
                            "{slug} {} Rule 6 composed text ({reason})",
                            rule6.writer_key
                        );
                        assert_ne!(
                            native_texts, oracle_texts,
                            "{slug} {} breaks its lines where the oracle does: its NATIVE_LINE_BREAKS pin is stale",
                            rule6.writer_key
                        );
                        assert_eq!(
                            native_texts.join(" "),
                            oracle_texts.join(" "),
                            "{slug} {} prints the oracle's words in the oracle's order",
                            rule6.writer_key
                        );
                    } else {
                        assert_eq!(
                            native_texts, oracle_texts,
                            "{slug} {} Rule 6 composed text",
                            rule6.writer_key
                        );
                    }
                    assert!(
                        cell.runs
                            .iter()
                            .any(|run| run.input_id.is_none() && !run.text.text.is_empty()),
                        "{slug} {} did not compose a Rule 6 band",
                        rule6.writer_key
                    );
                }
            }
        }
    }
    assert_eq!(count, 31);
}

#[test]
fn elastic_box_shrinkage_matches_the_oracle() {
    let value = "UNIT 1203 TWELFTH FLOOR CURVE BUILDING BONIFACIO GLOBAL CITY TAGUIG METRO MANILA "
        .repeat(8);
    let mut fields = BTreeMap::new();
    fields.insert("frm1601c:txt20Other".to_string(), value);
    let html = bir_print::frozen_html::filled_document_with_report("1601c-2018", &fields, None)
        .unwrap()
        .html;
    assert_eq!(oracle_page(&html, 1).matches("data-rule6-band").count(), 1);
    assert_eq!(
        oracle_page(&html, 1)
            .matches("data-overflow-of=\"p1c223\"")
            .count(),
        2
    );

    let sheet = bir_sheet::embedded_sheet("1601c-2018").unwrap();
    let filled = bir_sheet::fill_sheet(&sheet, &fields).unwrap();
    assert_page_geometry_matches_oracle(&html, &filled, 0, 0, 1, "p1");
    let cell = filled.papers[0].pages[0]
        .cells
        .iter()
        .find(|cell| cell.cell.id == "p1c223")
        .unwrap();
    let generated: Vec<&str> = cell
        .runs
        .iter()
        .filter(|run| run.input_id.is_none())
        .map(|run| run.text.text.as_str())
        .collect();
    assert_eq!(generated.len(), 2);
    assert!(generated[1].ends_with("..."));
}
