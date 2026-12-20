//! Tables print alike, on every page of all 44 forms and every sample,
//! blank and filled.
//!
//! - An amount that prints as one line of text takes its table with it: every
//!   amount of its row on the same page, and on an extra sheet every row of
//!   its column too. A line of text never stands beside a comb.
//! - A converted amount is one text over its peso and centavo boxes: no comb
//!   mark or decimal mark is left in either.
//! - An extra sheet draws no column that no field writes and that carries no
//!   heading or text beside a text field: the text field takes its width.
//! - A converted text keeps 2 pt from every upright ink line beside it, a
//!   heavy frame drawn on its cell edge included.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use bir_sheet::{FilledCell, FilledSheet, RuleData, SheetData, TextData};

/// Cells of one row: their middles lie within this many points (row heights
/// differ by a rule's width between cells).
const SAME_ROW_PT: f64 = 1.5;
/// Cell edges that meet do so within the width of the rule between them.
const SHARED_EDGE_PT: f64 = 0.6;
/// How far a comb mark may sit from a box's side and still be its border, as
/// the fill reads separators (a border is drawn on the edge, half outside).
const SIDE_PT: f64 = 1.2;

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .expect("repo root")
}

/// Every form blank, every committed sample, and the extra-sheet cases the
/// samples do not reach.
fn documents() -> Vec<(String, String, BTreeMap<String, String>)> {
    let mut docs = Vec::new();
    let mut slugs = bir_sheet::embedded_slugs();
    slugs.sort();
    for slug in slugs {
        docs.push((format!("blank {slug}"), slug.to_owned(), BTreeMap::new()));
    }
    let dir = repo_root().join("crates/bir-app-api/tests/v2-print-input");
    let mut inputs: Vec<PathBuf> = std::fs::read_dir(&dir)
        .expect("sample dir")
        .map(|entry| entry.expect("entry").path())
        .filter(|path| path.to_string_lossy().ends_with(".print-input.json"))
        .collect();
    inputs.sort();
    for input in inputs {
        let value: serde_json::Value =
            serde_json::from_slice(&std::fs::read(&input).expect("read")).expect("json");
        let slug = value["slug"].as_str().expect("slug").to_owned();
        let fields = value["print_map_fields"]
            .as_object()
            .expect("fields")
            .iter()
            .map(|(key, value)| (key.clone(), value.as_str().unwrap_or_default().to_owned()))
            .collect();
        let name = input.file_name().unwrap().to_string_lossy().to_string();
        docs.push((name, slug, fields));
    }
    docs.push((
        "1701A Part IV-A, twelve rows with centavos".to_owned(),
        "1701a-2018".to_owned(),
        other_income_1701a(12, |n| format!("{}.{:02}", 1000 * n + 5, (n * 10) % 100)),
    ));
    docs.push((
        "1701A Part IV-A, one row too long for its comb".to_owned(),
        "1701a-2018".to_owned(),
        other_income_1701a(6, |n| {
            if n == 4 {
                "123456789.00".to_owned()
            } else {
                format!("{}.00", 1000 * n)
            }
        }),
    ));
    docs.push((
        "1701A Part IV-A, zero rows on the page and the extra sheet".to_owned(),
        "1701a-2018".to_owned(),
        zero_rows_1701a(),
    ));
    docs
}

/// Part IV-A of 1701A over nine rows: row 2 has centavos (the table prints as
/// text), rows 1, 5 and 9 are zero in both columns, spouse amounts are zero.
fn zero_rows_1701a() -> BTreeMap<String, String> {
    let mut fields = other_income_1701a(9, |n| match n {
        1 | 5 | 9 => "0.00".to_owned(),
        2 => "2000.50".to_owned(),
        _ => format!("{}.00", 1000 * n),
    });
    fields.insert("frm1701A:txtmodalPartIVA_9C3".to_owned(), "0".to_owned());
    // The page lines the app derives from the rows: 41 zero, 42 with centavos.
    for (key, value) in [
        ("derived:amount_41A", "0.00"),
        ("derived:amount_41B", "0"),
        ("derived:amount_42A", "2000.50"),
        ("derived:amount_42B", "0.00"),
    ] {
        fields.insert(key.to_owned(), value.to_owned());
    }
    fields
}

/// Part IV-A of 1701A with `rows` taxpayer amounts and blank spouse amounts.
fn other_income_1701a(rows: usize, amount: impl Fn(usize) -> String) -> BTreeMap<String, String> {
    let mut fields = BTreeMap::new();
    fields.insert("frm1701A:txtCtrmodalPartIVA".to_owned(), rows.to_string());
    for n in 1..=rows {
        fields.insert(
            format!("frm1701A:txtmodalPartIVADesc_{n}C1"),
            format!("OTHER INCOME {n}"),
        );
        fields.insert(format!("frm1701A:txtmodalPartIVA_{n}C2"), amount(n));
        fields.insert(format!("frm1701A:txtmodalPartIVA_{n}C3"), "0.00".to_owned());
    }
    fields
}

fn fill(slug: &str, fields: &BTreeMap<String, String>) -> (SheetData, FilledSheet) {
    let data = bir_sheet::embedded_sheet(slug).expect("sheet");
    let sheet = bir_sheet::fill::fill(&data, fields).expect("fill");
    (data, sheet)
}

/// The committed cell an extra sheet's cell was cloned from.
fn source_id(id: &str) -> &str {
    let tail = id.rsplit('_').next().unwrap_or(id);
    tail.trim_end_matches("-peso").trim_end_matches("-cents")
}

/// The cells that print a peso amount, and each peso cell's centavo cell.
fn amount_cells(data: &SheetData) -> (BTreeSet<String>, BTreeMap<String, String>) {
    let cells = &data.writer_cells;
    let mut amounts = BTreeSet::new();
    let mut cents = BTreeMap::new();
    for money in cells.money_joins.iter().flat_map(|join| &join.cells) {
        let peso = money
            .decimal_html_id
            .clone()
            .unwrap_or(money.peso_html_id.clone());
        amounts.insert(money.peso_html_id.clone());
        amounts.insert(peso.clone());
        if let Some(cent) = &money.cent_html_id {
            cents.insert(peso, cent.clone());
        }
    }
    for join in &cells.peso_joins {
        amounts.extend(join.html_ids.iter().cloned());
    }
    const AMOUNT_KEYS: [&str; 6] = [
        "derived:amount_",
        "derived:tp_p",
        "derived:sp_p",
        "derived:p2_",
        "derived:p3_",
        "derived:Sched",
    ];
    for join in &cells.joins {
        if AMOUNT_KEYS
            .iter()
            .any(|prefix| join.writer_key.starts_with(prefix))
        {
            amounts.extend(join.html_ids.iter().cloned());
        }
    }
    (amounts, cents)
}

/// A comb cell that prints as one line of text.
fn text_run(cell: &FilledCell) -> Option<&TextData> {
    if cell.cell.comb_slots.is_empty() {
        return None;
    }
    cell.runs
        .iter()
        .find(|run| run.input_id.is_none() && run.slot_index.is_none())
        .map(|run| &run.text)
}

/// One page or extra sheet as the checks read it.
struct Sheet<'a> {
    name: String,
    schedule: Option<String>,
    rules: &'a [RuleData],
    captions: &'a [TextData],
    cells: &'a [FilledCell],
}

fn sheets<'a>(name: &str, filled: &'a FilledSheet) -> Vec<Sheet<'a>> {
    let mut out = Vec::new();
    for (paper_index, paper) in filled.papers.iter().enumerate() {
        for (page_index, page) in paper.pages.iter().enumerate() {
            out.push(Sheet {
                name: format!("{name} paper {} page {}", paper_index + 1, page_index + 1),
                schedule: None,
                rules: &page.rules,
                captions: &page.captions,
                cells: &page.cells,
            });
        }
        for strip in &paper.strips {
            out.push(Sheet {
                name: format!("{name} {}", strip.id),
                schedule: strip
                    .id
                    .strip_prefix("page-continuation-")
                    .and_then(|rest| rest.split('-').next())
                    .map(str::to_owned),
                rules: &strip.rules,
                captions: &strip.captions,
                cells: &strip.cells,
            });
        }
    }
    out
}

fn middle(cell: &FilledCell) -> f64 {
    cell.cell.y + cell.cell.h / 2.0
}

/// The amount cells of a sheet a check reads: each with whether it prints as
/// text. A centavo box that a converted amount covers belongs to that amount.
fn amounts_on<'a>(sheet: &Sheet<'a>, amounts: &BTreeSet<String>) -> Vec<(&'a FilledCell, bool)> {
    let covered: Vec<(f64, f64, f64, f64)> = sheet
        .cells
        .iter()
        .filter(|cell| text_run(cell).is_some())
        .map(|cell| {
            (
                cell.cell.x,
                cell.cell.y,
                cell.cell.x + cell.cell.w,
                cell.cell.y + cell.cell.h,
            )
        })
        .collect();
    sheet
        .cells
        .iter()
        .filter(|cell| !cell.cell.comb_slots.is_empty())
        .filter(|cell| amounts.contains(source_id(&cell.cell.id)))
        .filter(|cell| {
            text_run(cell).is_some()
                || !covered.iter().any(|(l, t, r, b)| {
                    cell.cell.x >= l - SHARED_EDGE_PT
                        && cell.cell.x + cell.cell.w <= r + SHARED_EDGE_PT
                        && middle(cell) > *t
                        && middle(cell) < *b
                })
        })
        .map(|cell| (cell, text_run(cell).is_some()))
        .collect()
}

#[test]
fn a_text_amount_never_stands_beside_a_comb_amount() {
    let mut faults = Vec::new();
    for (name, slug, fields) in documents() {
        let (data, filled) = fill(&slug, &fields);
        let (amounts, _) = amount_cells(&data);
        let mut columns: BTreeMap<(String, String), BTreeSet<bool>> = BTreeMap::new();
        for sheet in sheets(&name, &filled) {
            let cells = amounts_on(&sheet, &amounts);
            for (text, _) in cells.iter().filter(|(_, text)| *text) {
                let combs: Vec<&str> = cells
                    .iter()
                    .filter(|(cell, as_text)| {
                        !as_text && (middle(cell) - middle(text)).abs() <= SAME_ROW_PT
                    })
                    .map(|(cell, _)| source_id(&cell.cell.id))
                    .collect();
                if !combs.is_empty() {
                    faults.push(format!(
                        "{}: text {} beside comb {combs:?}",
                        sheet.name,
                        source_id(&text.cell.id)
                    ));
                }
            }
            if let Some(schedule) = &sheet.schedule {
                for (cell, as_text) in &cells {
                    columns
                        .entry((schedule.clone(), source_id(&cell.cell.id).to_owned()))
                        .or_default()
                        .insert(*as_text);
                }
            }
        }
        for ((schedule, column), kinds) in columns {
            if kinds.len() > 1 {
                faults.push(format!(
                    "{name} extra sheet {schedule}: column {column} prints text on some rows and combs on others"
                ));
            }
        }
    }
    assert!(
        faults.is_empty(),
        "{} places where a text amount stands beside a comb:\n{}",
        faults.len(),
        faults.join("\n")
    );
}

/// A comb mark or decimal mark inside a box, away from its sides.
fn marks_inside(sheet: &Sheet<'_>, (l, t, r, b): (f64, f64, f64, f64)) -> usize {
    let inside_x = |x: f64, w: f64| x > l + SIDE_PT && x + w < r - SIDE_PT;
    let ticks = sheet
        .rules
        .iter()
        .filter(|rule| match rule {
            RuleData::Rect(rect) => {
                rect.w < (r - l) * 0.5
                    && rect.h > rect.w
                    && inside_x(rect.x, rect.w)
                    && rect.y + rect.h / 2.0 > t
                    && rect.y + rect.h / 2.0 < b
            }
            _ => false,
        })
        .count();
    let points = sheet
        .captions
        .iter()
        .filter(|caption| matches!(caption.text.trim(), "." | "●"))
        .filter(|caption| inside_x(caption.x, 0.0) && caption.y > t - 1.0 && caption.y < b)
        .count();
    ticks + points
}

#[test]
fn a_converted_amount_is_one_text_over_its_peso_and_centavo_boxes() {
    let mut faults = Vec::new();
    for (name, slug, fields) in documents() {
        let (data, filled) = fill(&slug, &fields);
        let (amounts, cents) = amount_cells(&data);
        for sheet in sheets(&name, &filled) {
            for cell in sheet.cells {
                let Some(text) = text_run(cell) else {
                    continue;
                };
                let source = source_id(&cell.cell.id);
                if !amounts.contains(source) {
                    continue;
                }
                let mut bounds = (
                    cell.cell.x,
                    cell.cell.y,
                    cell.cell.x + cell.cell.w,
                    cell.cell.y + cell.cell.h,
                );
                let cent_cell = cents.get(source).and_then(|cent| {
                    sheet.cells.iter().find(|other| {
                        source_id(&other.cell.id) == cent
                            && (middle(other) - middle(cell)).abs() <= SAME_ROW_PT
                    })
                });
                if let Some(cent) = cent_cell {
                    let right = cent.cell.x + cent.cell.w;
                    bounds = (
                        bounds.0.min(cent.cell.x),
                        bounds.1,
                        bounds.2.max(right),
                        bounds.3,
                    );
                    if cent.runs.iter().any(|run| !run.text.text.is_empty()) {
                        faults.push(format!("{}: {source} centavos print apart", sheet.name));
                    }
                    if text.x + text.w < right - 3.0 {
                        faults.push(format!(
                            "{}: {source} text ends at {:.2}, short of its centavo box {right:.2}",
                            sheet.name,
                            text.x + text.w
                        ));
                    }
                }
                let marks = marks_inside(&sheet, bounds);
                if marks > 0 {
                    faults.push(format!(
                        "{}: {source} keeps {marks} comb or decimal marks inside its text",
                        sheet.name
                    ));
                }
            }
        }
    }
    assert!(
        faults.is_empty(),
        "{} converted amounts are not one text:\n{}",
        faults.len(),
        faults.join("\n")
    );
}

/// How far a converted text keeps from the ink drawn round it.
const TEXT_OFF_INK_PT: f64 = 2.0;
/// Measuring and stored numbers round to the hundredth of a point.
const ROUNDING_PT: f64 = 0.01;

fn is_ink(colour: &str) -> bool {
    let hex = colour.trim_start_matches('#');
    hex.len() == 6
        && u32::from_str_radix(hex, 16)
            .is_ok_and(|rgb| (rgb >> 16) + ((rgb >> 8) & 0xff) + (rgb & 0xff) < 384)
}

#[test]
fn a_converted_text_keeps_its_inset_from_every_ink_line_beside_it() {
    let mut faults = Vec::new();
    let mut texts = 0;
    for (name, slug, fields) in documents() {
        let (data, filled) = fill(&slug, &fields);
        let (amounts, _) = amount_cells(&data);
        for sheet in sheets(&name, &filled) {
            for cell in sheet.cells {
                let Some(text) = text_run(cell) else {
                    continue;
                };
                if text.text.trim().is_empty() || !amounts.contains(source_id(&cell.cell.id)) {
                    continue;
                }
                texts += 1;
                let width = bir_sheet::arimo_width_pt(&text.text, text.size)
                    + text.letter_spacing * text.text.chars().count() as f64;
                let (right, top, bottom) = (text.x + text.w, text.y, text.y + text.h);
                let left = right - width;
                for rule in sheet.rules {
                    let RuleData::Rect(line) = rule else {
                        continue;
                    };
                    if line.h <= line.w
                        || !is_ink(&line.fill)
                        || line.y >= bottom
                        || line.y + line.h <= top
                    {
                        continue;
                    }
                    let gap = if line.x >= right {
                        line.x - right
                    } else if line.x + line.w <= left {
                        left - (line.x + line.w)
                    } else {
                        0.0
                    };
                    if gap < TEXT_OFF_INK_PT - ROUNDING_PT {
                        faults.push(format!(
                            "{}: {} {:?} is {gap:.2} pt from the ink line at {:.2}..{:.2}",
                            sheet.name,
                            source_id(&cell.cell.id),
                            text.text,
                            line.x,
                            line.x + line.w
                        ));
                    }
                }
            }
        }
    }
    // 353 converted amounts on the inputs when this check was written.
    assert!(texts >= 353, "only {texts} converted texts were checked");
    assert!(
        faults.is_empty(),
        "{} converted texts nearer than {TEXT_OFF_INK_PT} pt to ink, of {texts}:\n{}",
        faults.len(),
        faults.join("\n")
    );
}

/// The columns of the forms' tables that no field writes, that carry no
/// heading or text inside the table, and that stand beside a text field: the
/// tables holding them, as "slug band". The form page draws them (official grey filler); an extra sheet
/// does not.
fn unused_table_columns() -> BTreeSet<String> {
    let mut found = BTreeSet::new();
    for slug in bir_sheet::embedded_slugs() {
        let data = bir_sheet::embedded_sheet(slug).expect("sheet");
        for page in data.papers.iter().flat_map(|paper| &paper.pages) {
            let cells: BTreeMap<&str, &bir_sheet::CellData> = page
                .cells
                .iter()
                .map(|cell| (cell.id.as_str(), cell))
                .collect();
            for band in &page.bands {
                let (Some(top), Some(bottom)) = (band.row_y.first(), band.row_y.last()) else {
                    continue;
                };
                for row in &band.rows {
                    for unused in &row.cells {
                        let Some(cell) = cells.get(unused.id.as_str()) else {
                            continue;
                        };
                        if !(cell.writer_key.is_empty()
                            && cell.inputs.is_empty()
                            && cell.comb_slots.is_empty())
                        {
                            continue;
                        }
                        let (left, right) = (cell.x, cell.x + cell.w);
                        let inside =
                            |x: f64| x >= left - SHARED_EDGE_PT && x < right - SHARED_EDGE_PT;
                        let printed = page.captions.iter().any(|caption| {
                            inside(caption.x)
                                && caption.y >= *top
                                && caption.y < *bottom + band.row_pitch
                                && !caption.text.trim().is_empty()
                        }) || band
                            .rows
                            .iter()
                            .flat_map(|row| &row.texts)
                            .any(|text| inside(text.x) && !text.text.trim().is_empty());
                        if printed {
                            continue;
                        }
                        let beside = row.cells.iter().any(|other| {
                            cells.get(other.id.as_str()).is_some_and(|text| {
                                !text.inputs.is_empty()
                                    && text.comb_slots.is_empty()
                                    && ((text.x + text.w - left).abs() <= SHARED_EDGE_PT
                                        || (text.x - right).abs() <= SHARED_EDGE_PT)
                            })
                        });
                        if beside {
                            found.insert(format!("{slug} {}", band.id));
                        }
                    }
                }
            }
        }
    }
    found
}

#[test]
fn an_extra_sheet_draws_no_unused_column_beside_a_text_field() {
    let named: BTreeSet<String> = ["1701-2018 p4g1", "1701a-2018 p2g0", "1701a-2018 p2g1"]
        .into_iter()
        .map(str::to_owned)
        .collect();
    assert_eq!(
        unused_table_columns(),
        named,
        "the tables with an unused column beside a text field"
    );
    let mut faults = Vec::new();
    let mut checked = 0;
    for (name, slug, fields) in documents() {
        let (_, filled) = fill(&slug, &fields);
        for sheet in sheets(&name, &filled) {
            if sheet.schedule.is_none() {
                continue;
            }
            let text_field =
                |cell: &FilledCell| !cell.cell.inputs.is_empty() && cell.cell.comb_slots.is_empty();
            for unused in sheet.cells {
                let cell = &unused.cell;
                if !(cell.writer_key.is_empty()
                    && cell.inputs.is_empty()
                    && cell.comb_slots.is_empty())
                {
                    continue;
                }
                let (left, right) = (cell.x, cell.x + cell.w);
                let printed = sheet.captions.iter().any(|caption| {
                    caption.x >= left - SHARED_EDGE_PT
                        && caption.x < right - SHARED_EDGE_PT
                        && caption.y < cell.y + cell.h
                        && !caption.text.trim().is_empty()
                });
                if printed {
                    continue;
                }
                let beside = sheet.cells.iter().find(|other| {
                    text_field(other)
                        && (middle(other) - middle(unused)).abs() <= SAME_ROW_PT
                        && ((other.cell.x + other.cell.w - left).abs() <= SHARED_EDGE_PT
                            || (other.cell.x - right).abs() <= SHARED_EDGE_PT)
                });
                checked += 1;
                if let Some(text) = beside {
                    faults.push(format!(
                        "{}: empty column {} ({left:.2}..{right:.2}) beside text field {}",
                        sheet.name,
                        source_id(&cell.id),
                        source_id(&text.cell.id)
                    ));
                }
            }
        }
    }
    assert!(checked > 0, "no extra-sheet cell was checked");
    assert!(
        faults.is_empty(),
        "{} unused columns drawn on extra sheets:\n{}",
        faults.len(),
        faults.join("\n")
    );
}

fn is_zero(value: &str) -> bool {
    let bare: String = value
        .trim()
        .chars()
        .filter(|ch| !matches!(ch, ',' | '(' | ')' | '-'))
        .collect();
    !bare.is_empty() && bare.parse::<f64>().is_ok_and(|amount| amount == 0.0)
}

/// An extra sheet prints a zero in a table that prints as text exactly as its
/// form page prints a zero in the same column; a row nobody filled in stays
/// blank.
#[test]
fn an_extra_sheet_prints_a_zero_as_its_form_page_does() {
    let mut faults = Vec::new();
    let mut zeros = 0;
    let mut matched = 0;
    for (name, slug, fields) in documents() {
        let (data, filled) = fill(&slug, &fields);
        let (amounts, _) = amount_cells(&data);
        let all = sheets(&name, &filled);
        // Each form page column (by its left edge) and the zero texts it
        // prints as text.
        let mut page_zeros: BTreeMap<(String, i64), BTreeSet<String>> = BTreeMap::new();
        for sheet in all.iter().filter(|sheet| sheet.schedule.is_none()) {
            for (cell, text) in amounts_on(sheet, &amounts) {
                if let (true, Some(run)) = (text, text_run(cell))
                    && is_zero(&run.text)
                {
                    page_zeros
                        .entry((name.clone(), (cell.cell.x * 2.0).round() as i64))
                        .or_default()
                        .insert(run.text.trim().to_owned());
                }
            }
        }
        for sheet in all.iter().filter(|sheet| sheet.schedule.is_some()) {
            for (cell, text) in amounts_on(sheet, &amounts) {
                if !text {
                    continue;
                }
                let printed = text_run(cell).map(|run| run.text.trim()).unwrap_or("");
                let value = fields
                    .get(&cell.cell.writer_key)
                    .map(|v| v.trim())
                    .unwrap_or("");
                let id = source_id(&cell.cell.id);
                if value.is_empty() {
                    if !printed.is_empty() {
                        faults.push(format!(
                            "{}: {id} prints {printed:?} on a row nobody filled in",
                            sheet.name
                        ));
                    }
                    continue;
                }
                if !is_zero(value) {
                    continue;
                }
                zeros += 1;
                if printed.is_empty() || !is_zero(printed) {
                    faults.push(format!(
                        "{}: {id} zero {value:?} prints {printed:?}",
                        sheet.name
                    ));
                    continue;
                }
                let key = (name.clone(), (cell.cell.x * 2.0).round() as i64);
                if let Some(page) = page_zeros.get(&key) {
                    matched += 1;
                    if !page.contains(printed) {
                        faults.push(format!(
                            "{}: {id} zero prints {printed:?}, its form page column prints {page:?}",
                            sheet.name
                        ));
                    }
                }
            }
        }
    }
    assert!(
        faults.is_empty(),
        "{} extra-sheet zeros unlike their page, of {zeros} ({matched} beside a page zero):\n{}",
        faults.len(),
        faults.join("\n")
    );
    // 47 zeros, 12 beside a page zero, on the inputs when this was written.
    assert!(
        zeros >= 47 && matched >= 12,
        "only {zeros} zeros, {matched} beside a page zero"
    );
}

/// The owner's case: the description takes the unused column's width, so it
/// reaches the taxpayer amount on every row of the extra sheet.
#[test]
fn the_1701a_description_reaches_the_taxpayer_amount_on_its_extra_sheet() {
    let fields = other_income_1701a(12, |n| format!("{n}000.50"));
    let (_, filled) = fill("1701a-2018", &fields);
    let strips: Vec<_> = filled
        .papers
        .iter()
        .flat_map(|paper| &paper.strips)
        .filter(|strip| strip.id.starts_with("page-continuation-"))
        .collect();
    assert!(!strips.is_empty(), "twelve rows need an extra sheet");
    let mut rows = 0;
    for strip in strips {
        for description in strip
            .cells
            .iter()
            .filter(|cell| source_id(&cell.cell.id) == "p2c29")
        {
            rows += 1;
            let amount = strip
                .cells
                .iter()
                .find(|cell| {
                    source_id(&cell.cell.id) == "p2c31"
                        && (middle(cell) - middle(description)).abs() <= SAME_ROW_PT
                })
                .expect("taxpayer amount in the row");
            let end = description.cell.x + description.cell.w;
            assert!(
                (end - amount.cell.x).abs() <= SHARED_EDGE_PT,
                "{}: description ends at {end:.2}, the amount starts at {:.2}",
                strip.id,
                amount.cell.x
            );
            if let Some(hit) = &description.cell.hit_box {
                assert!(
                    hit.x + hit.w >= end - SHARED_EDGE_PT,
                    "{}: form guide box stops short",
                    strip.id
                );
            }
        }
    }
    assert_eq!(rows, 12, "all twelve rows print on the extra sheet");
    let printed: BTreeSet<String> = filled
        .papers
        .iter()
        .flat_map(|paper| &paper.strips)
        .flat_map(|strip| &strip.cells)
        .filter(|cell| source_id(&cell.cell.id) == "p2c31")
        .filter_map(text_run)
        .map(|text| text.text.trim().to_owned())
        .collect();
    let expected: BTreeSet<String> = (1..=12).map(|n| format!("{n},000.50")).collect();
    assert_eq!(
        printed, expected,
        "the twelve taxpayer amounts print on the extra sheet"
    );
}
