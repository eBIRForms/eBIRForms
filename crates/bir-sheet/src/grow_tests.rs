#![cfg(test)]
//! Added rows print inside their own table on the form's pages, never on an
//! additional sheet: every added row once, in order, in its table's columns;
//! a page the rows push onto carries the source page's header as "Page N-A".

use std::collections::{BTreeMap, BTreeSet};

use serde_json::Value;

use crate::added_rows::{AddedRows, added_rows_on_sheet};
use crate::continuation::{
    POPUP_SCHEDULES, PopupScheduleDef, discover_schedules, page_prints_registry_rows,
};
use crate::model::{FilledSheet, FlowStripKind, RuleData, SheetData};

/// One value of an added row, where the closing test looks for it.
#[derive(Debug)]
struct AddedValue {
    schedule: String,
    /// The added row's place among its schedule's added rows.
    row: usize,
    column: usize,
    value: String,
    /// The `(x, w)` of every printed cell of the value's column, where the
    /// table's columns are known.
    column_cells: Vec<(f64, f64)>,
    /// The anchor row's value in the same column, where the fields fill it.
    anchor_value: Option<String>,
}

/// A text value's own cells: neither an amount nor a date, so it prints as
/// written.
fn is_text(heading: &str, is_amount: bool) -> bool {
    let heading = heading.to_ascii_lowercase();
    !is_amount && !heading.contains("date") && !heading.contains("month")
}

/// The print key of every keyed cell of a sheet, by cell id.
fn cell_keys(data: &SheetData) -> BTreeMap<String, String> {
    let cells = &data.writer_cells;
    let mut keys = BTreeMap::new();
    for join in &cells.joins {
        for id in &join.html_ids {
            keys.insert(id.clone(), join.writer_key.clone());
        }
    }
    for join in &cells.money_joins {
        for money in &join.cells {
            keys.insert(money.peso_html_id.clone(), join.writer_key.clone());
        }
    }
    for page in data.papers.iter().flat_map(|paper| &paper.pages) {
        for cell in &page.cells {
            if !cell.writer_key.is_empty() {
                keys.insert(cell.id.clone(), cell.writer_key.clone());
            }
        }
    }
    keys
}

/// The `(x, w)` of every cell printing one of `printed`.
fn cells_of(
    data: &SheetData,
    keys: &BTreeMap<String, String>,
    printed: &BTreeSet<String>,
) -> Vec<(f64, f64)> {
    data.papers
        .iter()
        .flat_map(|paper| &paper.pages)
        .flat_map(|page| &page.cells)
        .filter(|cell| keys.get(&cell.id).is_some_and(|key| printed.contains(key)))
        .map(|cell| (cell.x, cell.w))
        .collect()
}

/// A registry schedule's mapped added rows, if its table is mapped.
fn mapped(slug: &str, definition: &PopupScheduleDef) -> Option<&'static AddedRows> {
    added_rows_on_sheet(slug).find(|rows| rows.heading == definition.heading)
}

/// The fields of a return with `extra` rows past every repeatable schedule's
/// printed rows, and the added rows' text values. Registry schedules whose
/// table is not mapped yet are named in `waiting`.
fn added_fields(
    data: &SheetData,
    extra: usize,
    waiting: &mut BTreeSet<String>,
) -> (BTreeMap<String, String>, Vec<AddedValue>) {
    let slug = data.slug.as_str();
    let keys = cell_keys(data);
    let parsed: Value = serde_json::to_value(&data.writer_cells).unwrap();
    let popups: Vec<&PopupScheduleDef> = POPUP_SCHEDULES
        .iter()
        .filter(|definition| definition.slug == slug)
        .collect();
    let mut fields = BTreeMap::new();
    let mut added = Vec::new();
    for (index, spec) in discover_schedules(&parsed).iter().enumerate() {
        if popups
            .iter()
            .any(|popup| popup.heading.eq_ignore_ascii_case(&spec.heading))
        {
            continue;
        }
        let first = spec.columns.iter().map(|c| c.start_idx).min().unwrap_or(1);
        let last = spec.columns.iter().map(|c| c.end_idx).max().unwrap_or(1);
        for raw in first..=last + extra {
            let row = if first == 0 { raw + 1 } else { raw };
            for (column_index, column) in spec.columns.iter().enumerate() {
                if raw <= last && (raw < column.start_idx || raw > column.end_idx) {
                    continue;
                }
                let heading = column.heading.to_ascii_lowercase();
                let value = if column.stem == crate::continuation::SPLIT_RATE_STEM {
                    format!("{}.5", 70 + row)
                } else if column.is_amount {
                    format!("{}.00", 10_000 + index * 1000 + row * 17 + column_index)
                } else if heading.contains("month/s") || heading.contains("mm/yyyy") {
                    "01/2026".to_string()
                } else if heading.contains("date") || heading.contains("month") {
                    format!("01/{:02}/2026", ((row + column_index) % 28) + 1)
                } else {
                    format!("S{index}R{row:02}C{column_index}")
                };
                fields.insert(format!("{}{raw}", column.stem), value.clone());
                if raw > last && is_text(&column.heading, column.is_amount) {
                    let printed = (column.start_idx..=column.end_idx)
                        .map(|idx| format!("{}{idx}", column.stem))
                        .collect();
                    added.push(AddedValue {
                        schedule: spec.heading.clone(),
                        row: raw - last,
                        column: column_index,
                        value,
                        column_cells: cells_of(data, &keys, &printed),
                        anchor_value: fields
                            .get(&format!("{}{}", column.stem, column.end_idx))
                            .cloned(),
                    });
                }
            }
        }
    }
    for (index, definition) in popups.iter().enumerate() {
        let Some(rows) = mapped(slug, definition) else {
            waiting.insert(format!("{slug} {}", definition.heading));
            continue;
        };
        let first = if page_prints_registry_rows(slug) {
            definition.printed_capacity - definition.row_num_base + 1
        } else {
            1
        };
        for n in first..first + extra {
            for (column_index, column) in definition.columns.iter().enumerate() {
                let heading = column.heading.to_ascii_lowercase();
                let value = if column.is_amount {
                    format!("{}.00", 50_000 + index * 1000 + n * 19 + column_index)
                } else if heading.contains("month/s") || heading.contains("mm/yyyy") {
                    "02/2026".to_string()
                } else if heading.contains("date") || heading.contains("month") {
                    format!("02/{:02}/2026", (n % 28) + 1)
                } else {
                    format!("P{index}R{n:02}C{column_index}")
                };
                fields.insert(
                    column.key_template.replace("{n}", &n.to_string()),
                    value.clone(),
                );
                // The anchor cell the column prints in, when the print keys
                // it as the screen does.
                let anchor = rows
                    .print_cells
                    .iter()
                    .find(|(_, template)| *template == column.key_template)
                    .map(|(anchor, _)| anchor.to_string());
                if let Some(anchor) = anchor.filter(|_| is_text(column.heading, column.is_amount)) {
                    added.push(AddedValue {
                        schedule: definition.heading.to_string(),
                        row: n,
                        column: column_index,
                        value,
                        column_cells: cells_of(data, &keys, &BTreeSet::from([anchor])),
                        anchor_value: None,
                    });
                }
            }
            // Print-only keys (1700's TIN and amounts from the print map).
            for (_, template) in rows.print_cells {
                let key = crate::added_rows::added_key(template, n);
                fields
                    .entry(key)
                    .or_insert_with(|| format!("{}", 1_000 + n));
            }
        }
    }
    (fields, added)
}

/// Whether a cell prints `value`: in one run, or one character per slot of
/// a comb.
fn prints(cell: &crate::model::FilledCell, value: &str) -> bool {
    let joined: String = cell.runs.iter().map(|run| run.text.text.trim()).collect();
    joined == value || cell.runs.iter().any(|run| run.text.text.trim() == value)
}

/// Where each page cell run prints `value`: (paper, page, y).
fn places(filled: &FilledSheet, value: &str) -> Vec<(usize, usize, f64, f64, f64)> {
    let mut found = Vec::new();
    for (paper_index, paper) in filled.papers.iter().enumerate() {
        for (page_index, page) in paper.pages.iter().enumerate() {
            for cell in &page.cells {
                if prints(cell, value) {
                    found.push((
                        paper_index,
                        page_index,
                        cell.cell.y,
                        cell.cell.x,
                        cell.cell.w,
                    ));
                }
            }
        }
    }
    found
}

fn overflow_page_label(text: &str) -> bool {
    text.match_indices("Page ").any(|(at, _)| {
        let rest = &text[at + "Page ".len()..];
        let digits = rest.bytes().take_while(u8::is_ascii_digit).count();
        let letters = rest[digits..].strip_prefix('-').map_or(0, |tail| {
            tail.bytes().take_while(u8::is_ascii_uppercase).count()
        });
        digits > 0 && letters > 0
    })
}

fn grow_failures(
    data: &SheetData,
    extra: usize,
    waiting: &mut BTreeSet<String>,
) -> (usize, Vec<String>) {
    let slug = data.slug.as_str();
    let (fields, added) = added_fields(data, extra, waiting);
    if added.is_empty() {
        return (0, Vec::new());
    }
    let mut failures = Vec::new();
    let filled = match crate::fill_sheet(data, &fields) {
        Ok(filled) => filled,
        Err(error) => {
            return (
                added.len(),
                vec![format!(
                    "{slug} +{extra}: fill error: {}",
                    match &error {
                        crate::SheetDataError::Validation(text) =>
                            text.chars().take(600).collect::<String>(),
                        other => format!("{other:?}"),
                    }
                )],
            );
        }
    };
    // A value its column cannot hold (the anchor row's value there does not
    // print whole either) is listed on an additional sheet, as before.
    let on_pages = |value: &str| !places(&filled, value).is_empty();
    let added: Vec<AddedValue> = added
        .into_iter()
        .filter(|value| {
            on_pages(&value.value) || value.anchor_value.as_deref().is_none_or(on_pages)
        })
        .collect();
    // A value too long for its cell is listed among the shortened entries,
    // as the anchor row's value there is.
    let listed = |value: &str| {
        filled
            .papers
            .iter()
            .flat_map(|paper| &paper.strips)
            .filter(|strip| strip.kind != FlowStripKind::Band)
            .any(|strip| strip.cells.iter().any(|cell| prints(cell, value)))
    };
    for paper in &filled.papers {
        for strip in &paper.strips {
            let on_strip = added
                .iter()
                .filter(|value| {
                    value
                        .anchor_value
                        .as_deref()
                        .is_none_or(|anchor| !listed(anchor))
                })
                .filter(|value| strip.cells.iter().any(|cell| prints(cell, &value.value)));
            let count = on_strip.count();
            if strip.kind == FlowStripKind::Band || count > 0 {
                failures.push(format!(
                    "{slug} +{extra}: an additional sheet ({:?} {}) holds {count} added value(s)",
                    strip.kind, strip.id
                ));
            }
        }
    }
    let mut last: BTreeMap<(String, usize), (usize, usize, f64)> = BTreeMap::new();
    for value in &added {
        let found = places(&filled, &value.value);
        let [(paper, page, y, x, w)] = found[..] else {
            failures.push(format!(
                "{slug} +{extra}: {} row {} column {} ({}) prints {} time(s) on the pages",
                value.schedule,
                value.row,
                value.column,
                value.value,
                found.len()
            ));
            continue;
        };
        let key = (value.schedule.clone(), value.column);
        if let Some(before) = last.get(&key)
            && (paper, page, y) <= *before
        {
            failures.push(format!(
                "{slug} +{extra}: {} row {} ({}) prints above the row before it",
                value.schedule, value.row, value.value
            ));
        }
        last.insert(key, (paper, page, y));
        if !value.column_cells.is_empty()
            && !value
                .column_cells
                .iter()
                .any(|(cx, cw)| (cx - x).abs() < 0.5 && (cw - w).abs() < 0.5)
        {
            failures.push(format!(
                "{slug} +{extra}: {} row {} ({}) prints outside its column",
                value.schedule, value.row, value.value
            ));
        }
    }
    for (paper_index, paper) in filled.papers.iter().enumerate() {
        let printed = data
            .papers
            .get(paper_index)
            .map_or(0, |paper| paper.pages.len());
        for (page_index, page) in paper.pages.iter().enumerate().skip(printed) {
            if !page
                .captions
                .iter()
                .any(|caption| overflow_page_label(&caption.text))
            {
                failures.push(format!(
                    "{slug} +{extra}: added page {} of paper {paper_index} has no \"Page N-A\" label",
                    page_index + 1
                ));
            }
            if page
                .rules
                .iter()
                .any(|rule| matches!(rule, RuleData::Image(_)))
            {
                failures.push(format!(
                    "{slug} +{extra}: added page {} of paper {paper_index} prints an image",
                    page_index + 1
                ));
            }
        }
    }
    failures.extend(guide_failures(
        slug,
        extra,
        &filled,
        &added_keys(&fields, &added),
    ));
    (added.len(), failures)
}

/// The keys of the added rows the fields fill.
fn added_keys(fields: &BTreeMap<String, String>, added: &[AddedValue]) -> BTreeSet<String> {
    let values: BTreeSet<&str> = added.iter().map(|value| value.value.as_str()).collect();
    fields
        .iter()
        .filter(|(_, value)| values.contains(value.as_str()))
        .map(|(key, _)| key.clone())
        .collect()
}

/// The form guide on a grown sheet: on every page no two boxes the preview
/// hovers for different keys overlap, and each added row's box sits in one
/// place, on one page and in one row.
fn guide_failures(
    slug: &str,
    extra: usize,
    filled: &FilledSheet,
    added_keys: &BTreeSet<String>,
) -> Vec<String> {
    let mut failures = Vec::new();
    let mut places: BTreeMap<&str, BTreeSet<(usize, usize)>> = BTreeMap::new();
    for (paper_index, paper) in filled.papers.iter().enumerate() {
        for (page_index, page) in paper.pages.iter().enumerate() {
            let hovered: Vec<_> = page
                .cells
                .iter()
                .map(|cell| &cell.cell)
                .filter(|cell| cell.fillable() && !cell.writer_key.is_empty())
                .collect();
            for (index, a) in hovered.iter().enumerate() {
                if added_keys.contains(&a.writer_key) {
                    places
                        .entry(a.writer_key.as_str())
                        .or_default()
                        .insert((paper_index, page_index));
                }
                let (ha, a_box) = (a.hit_box(), a);
                for b in &hovered[index + 1..] {
                    if a_box.writer_key == b.writer_key {
                        continue;
                    }
                    let hb = b.hit_box();
                    let w = (ha.x + ha.w).min(hb.x + hb.w) - ha.x.max(hb.x);
                    let h = (ha.y + ha.h).min(hb.y + hb.h) - ha.y.max(hb.y);
                    if w > 1.0 && h > 1.0 {
                        failures.push(format!(
                            "{slug} +{extra}: guide boxes of {} and {} overlap on paper {paper_index} page {}",
                            a.writer_key,
                            b.writer_key,
                            page_index + 1
                        ));
                    }
                }
            }
        }
    }
    for key in added_keys {
        match places.get(key.as_str()) {
            Some(pages) if pages.len() == 1 => {}
            Some(pages) => failures.push(format!(
                "{slug} +{extra}: the guide box of {key} is on {} pages",
                pages.len()
            )),
            // A key the sheet prints through a print-only key (1700's TIN)
            // has no box of its own.
            None => {}
        }
    }
    failures
}

#[test]
fn every_added_row_prints_inside_its_table() {
    let mut failures = Vec::new();
    let mut waiting = BTreeSet::new();
    let mut checked = 0usize;
    let mut sheets = BTreeSet::new();
    for slug in crate::embedded_slugs() {
        let data = crate::embedded_sheet(slug).expect("embedded sheet");
        for extra in [1, 3, 40] {
            let (values, found) = grow_failures(&data, extra, &mut waiting);
            if values > 0 {
                sheets.insert(slug);
            }
            checked += values;
            failures.extend(found);
        }
    }
    eprintln!(
        "added rows: {checked} values on {} sheets; tables waiting for their map: {}",
        sheets.len(),
        waiting.iter().cloned().collect::<Vec<_>>().join(", ")
    );
    assert!(checked > 0, "no added rows were exercised");
    assert!(
        failures.is_empty(),
        "added rows outside their table ({} total):\n  - {}",
        failures.len(),
        failures.join("\n  - ")
    );
}

#[test]
fn overflow_pages_are_lettered_after_their_source_page() {
    assert!(overflow_page_label("Page 2-A"));
    assert!(overflow_page_label("Page 12-C"));
    assert!(!overflow_page_label("Page 2"));
    assert!(!overflow_page_label("Add'l Sheet"));
    assert!(overflow_page_label("BIR Form 2550M (ENCS)   Page 2-A"));
}
