#![cfg(test)]
//! Added rows print inside their own table on the form's pages, never on an
//! additional sheet: every added row once, in order, in its table's columns;
//! a page the rows push onto carries the source page's header as "Page N-A".

use std::collections::{BTreeMap, BTreeSet};

use serde_json::Value;

use crate::added_rows::{AddedRows, added_rows_on_sheet};
use crate::continuation::{POPUP_SCHEDULES, PopupScheduleDef, discover_schedules};
use crate::model::{FilledSheet, FlowStripKind, RuleData, SheetData};

/// How a value prints: as written, or as its digits (an amount, a date, a
/// TIN), which its cells may group, punctuate or split.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Kind {
    Text,
    Digits,
}

/// One value of an added row, where the closing test looks for it.
#[derive(Debug)]
struct AddedValue {
    schedule: String,
    /// The key the value is written under.
    key: String,
    kind: Kind,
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

/// A column's kind: an amount or a date prints as its digits, any other
/// value as written.
fn kind_of(heading: &str, is_amount: bool) -> Kind {
    let heading = heading.to_ascii_lowercase();
    if is_amount || heading.contains("date") || heading.contains("month") {
        Kind::Digits
    } else {
        Kind::Text
    }
}

/// A date unique to its schedule, row and column: "MM/DD/YYYY", or
/// "MM/YYYY" for a month.
fn date_value(schedule: usize, row: usize, column: usize, month_only: bool) -> String {
    let k = row * 5 + column;
    let (month, day, year) = (k / 28 % 12 + 1, k % 28 + 1, 2026 - schedule);
    if month_only {
        format!("{:02}/{year}", k % 12 + 1)
    } else {
        format!("{month:02}/{day:02}/{year}")
    }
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
                    date_value(index, row, column_index, true)
                } else if heading.contains("date") || heading.contains("month") {
                    date_value(index, row, column_index, false)
                } else {
                    format!("S{index}R{row:02}C{column_index}")
                };
                let key = format!("{}{raw}", column.stem);
                fields.insert(key.clone(), value.clone());
                if raw > last && column.stem != crate::continuation::SPLIT_RATE_STEM {
                    let printed = (column.start_idx..=column.end_idx)
                        .map(|idx| format!("{}{idx}", column.stem))
                        .collect();
                    added.push(AddedValue {
                        schedule: spec.heading.clone(),
                        key,
                        kind: kind_of(&column.heading, column.is_amount),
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
    let printed = crate::grow::printed_keys(data);
    for (index, definition) in popups.iter().enumerate() {
        // A popup table's rows from 1 (one that starts with the anchor's
        // own row prints that row under the anchor as well, once a second
        // one is added); a table the form grows itself, past its last row.
        let mapped = mapped(slug, definition);
        let on_form = crate::grow::last_printed_row(definition, &printed);
        // A table the form grows itself has its last printed row filled
        // too, the anchor its added rows' values are excused by.
        let (first, rows_filled) = match (mapped, on_form) {
            (Some(rows), _) => (1, if rows.seeded { extra + 1 } else { extra }),
            (None, Some(last)) => (last, extra + 1),
            (None, None) => {
                waiting.insert(format!("{slug} {}", definition.heading));
                continue;
            }
        };
        for n in first..first + rows_filled {
            for (column_index, column) in definition.columns.iter().enumerate() {
                let heading = column.heading.to_ascii_lowercase();
                let value = if column.is_amount {
                    format!("{}.00", 50_000 + index * 1000 + n * 19 + column_index)
                } else if heading.contains("month/s") || heading.contains("mm/yyyy") {
                    date_value(index + 10, n, column_index, true)
                } else if heading.contains("date") || heading.contains("month") {
                    date_value(index + 10, n, column_index, false)
                } else {
                    format!("P{index}R{n:02}C{column_index}")
                };
                let key = column.key_template.replace("{n}", &n.to_string());
                // A column two parts of one table share (2200-P's tax code)
                // is the first part's.
                if mapped.is_none() && fields.contains_key(&key) {
                    continue;
                }
                fields.insert(key.clone(), value.clone());
                let anchor_value = match (mapped, on_form) {
                    (None, Some(last)) if n == last => continue,
                    (None, Some(last)) => fields
                        .get(&crate::added_rows::added_key(column.key_template, last))
                        .cloned(),
                    _ => None,
                };
                // The anchor cell the column prints in, when the print keys
                // it as the screen does.
                let anchor = match (mapped, on_form) {
                    (Some(rows), _) => rows
                        .print_cells
                        .iter()
                        .find(|(_, template)| *template == column.key_template)
                        .map(|(anchor, _)| anchor.to_string()),
                    (None, Some(last)) => {
                        Some(crate::added_rows::added_key(column.key_template, last))
                            .filter(|anchor| printed.contains(anchor))
                    }
                    (None, None) => None,
                };
                if let Some(anchor) = anchor {
                    added.push(AddedValue {
                        schedule: definition.heading.to_string(),
                        key,
                        kind: kind_of(column.heading, column.is_amount),
                        row: n,
                        column: column_index,
                        value,
                        column_cells: cells_of(data, &keys, &BTreeSet::from([anchor])),
                        anchor_value,
                    });
                }
            }
            // Print-only keys (1700's TIN and amounts from the print map),
            // each a number of its own.
            let print_cells = mapped.map_or(&[][..], |rows| rows.print_cells);
            for (k, (anchor, template)) in print_cells.iter().enumerate() {
                let key = crate::added_rows::added_key(template, n);
                if fields.contains_key(&key) {
                    continue;
                }
                let value = if template.contains("tin") {
                    format!("12345{:04}{:05}", n, k)
                } else {
                    format!("{}", 70_000 + index * 1000 + n * 23 + k)
                };
                fields.insert(key.clone(), value.clone());
                if template.starts_with("derived:") {
                    added.push(AddedValue {
                        schedule: definition.heading.to_string(),
                        key,
                        kind: Kind::Digits,
                        row: n,
                        column: definition.columns.len() + k,
                        value,
                        column_cells: cells_of(data, &keys, &BTreeSet::from([anchor.to_string()])),
                        anchor_value: None,
                    });
                }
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

fn digits(text: &str) -> String {
    text.chars().filter(char::is_ascii_digit).collect()
}

/// The cell ids of the grown sheet that print each key, in join order.
fn key_cells(grown: &SheetData) -> BTreeMap<String, Vec<String>> {
    let joins = &grown.writer_cells;
    let mut cells: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut add =
        |key: &str, ids: Vec<String>| cells.entry(key.to_owned()).or_default().extend(ids);
    for join in &joins.joins {
        add(&join.writer_key, join.html_ids.clone());
    }
    for join in &joins.peso_joins {
        add(&join.writer_key, join.html_ids.clone());
    }
    for join in &joins.xbox_joins {
        add(&join.writer_key, join.html_ids.clone());
    }
    for join in &joins.money_joins {
        for money in &join.cells {
            let mut ids = vec![money.peso_html_id.clone()];
            ids.extend(money.cent_html_id.clone());
            ids.extend(money.decimal_html_id.clone());
            add(&join.writer_key, ids);
        }
    }
    for join in &joins.date_joins {
        let mut ids = vec![join.mm_html_id.clone()];
        ids.extend(join.dd_html_id.clone());
        ids.push(join.yyyy_html_id.clone());
        add(&join.writer_key, ids);
    }
    for join in &joins.derived_joins {
        add(&join.writer_key, vec![join.html_id.clone()]);
    }
    for page in grown.papers.iter().flat_map(|paper| &paper.pages) {
        for cell in &page.cells {
            if !cell.writer_key.is_empty() {
                add(&cell.writer_key, vec![cell.id.clone()]);
            }
        }
    }
    cells
}

/// Where a value written as digits prints: the place of the first of its
/// own cells, all on one page, which together print its digits (an amount
/// may leave its cents out).
fn digit_place(
    filled: &FilledSheet,
    ids: &[String],
    value: &str,
) -> Result<(usize, usize, f64, f64, f64), String> {
    let mut found = Vec::new();
    let mut printed = String::new();
    for id in ids {
        for (paper_index, paper) in filled.papers.iter().enumerate() {
            for (page_index, page) in paper.pages.iter().enumerate() {
                for cell in page.cells.iter().filter(|cell| &cell.cell.id == id) {
                    if found.iter().any(
                        |(_, _, _, _, _, seen): &(usize, usize, f64, f64, f64, String)| seen == id,
                    ) {
                        continue;
                    }
                    printed.extend(cell.runs.iter().map(|run| run.text.text.as_str()));
                    found.push((
                        paper_index,
                        page_index,
                        cell.cell.y,
                        cell.cell.x,
                        cell.cell.w,
                        id.clone(),
                    ));
                }
            }
        }
    }
    let Some(&(paper, page, y, x, w, _)) = found.first() else {
        return Err("prints in no cell of its own on the pages".to_owned());
    };
    if found
        .iter()
        .any(|place| (place.0, place.1) != (paper, page))
    {
        return Err("prints across pages".to_owned());
    }
    let whole = value.split('.').next().unwrap_or(value);
    let shown = digits(&printed);
    if shown == digits(value) || shown == digits(whole) {
        Ok((paper, page, y, x, w))
    } else {
        Err(format!("prints {printed:?}"))
    }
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
            value.kind == Kind::Digits
                || on_pages(&value.value)
                || value.anchor_value.as_deref().is_none_or(on_pages)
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
                .filter(|value| value.kind == Kind::Text)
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
    let grown =
        crate::grow::grow_sheet(data, &fields).map_or_else(|| data.clone(), |grown| grown.data);
    let cells_by_key = key_cells(&grown);
    let mut last: BTreeMap<(String, usize), (usize, usize, f64)> = BTreeMap::new();
    for value in &added {
        let place = match value.kind {
            Kind::Text => match places(&filled, &value.value)[..] {
                [place] => Ok(place),
                ref found => Err(format!("prints {} time(s) on the pages", found.len())),
            },
            Kind::Digits => digit_place(
                &filled,
                cells_by_key.get(&value.key).map_or(&[][..], Vec::as_slice),
                &value.value,
            ),
        };
        let (paper, page, y, x, w) = match place {
            Ok(place) => place,
            Err(why) => {
                failures.push(format!(
                    "{slug} +{extra}: {} row {} column {} ({} = {}) {why}",
                    value.schedule, value.row, value.column, value.key, value.value
                ));
                continue;
            }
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
    let (_, lifts) =
        crate::ops::row_line_clearance_tests::lifts(&format!("{slug} +{extra}"), &filled);
    failures.extend(lifts);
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

/// A "(specify)" field that added rows push onto a lettered page keeps its
/// Rule 6 band there: 2000-OT's Schedule 2 Others, pushed onto Page 2-A by
/// Schedule 1.A's rows, prints its long text whole on that page.
#[test]
fn a_specify_field_pushed_onto_a_lettered_page_prints_its_long_text_there() {
    let data = crate::embedded_sheet("2000-ot-2018").expect("embedded sheet");
    let (mut fields, _) = added_fields(&data, 40, &mut BTreeSet::new());
    let key = "frm2000OT:Sched2:txtOthers";
    let words: Vec<String> = (1..=24).map(|n| format!("WORD{n:02}")).collect();
    fields.insert(key.to_owned(), words.join(" "));
    let filled = crate::fill_sheet(&data, &fields).expect("fill");
    let mut on_pages = String::new();
    let mut field_pages = BTreeSet::new();
    for (paper_index, paper) in filled.papers.iter().enumerate() {
        for (page_index, page) in paper.pages.iter().enumerate() {
            for cell in &page.cells {
                if cell.cell.writer_key == key {
                    field_pages.insert((paper_index, page_index));
                }
                for run in &cell.runs {
                    on_pages.push_str(&run.text.text);
                    on_pages.push(' ');
                }
            }
            for caption in &page.captions {
                on_pages.push_str(&caption.text);
                on_pages.push(' ');
            }
        }
    }
    let printed = data.papers[1].pages.len();
    assert!(
        !field_pages.is_empty()
            && field_pages
                .iter()
                .all(|&(paper, page)| paper == 1 && page >= printed),
        "the Others field prints on {field_pages:?}, not on a lettered page"
    );
    let missing: Vec<&String> = words
        .iter()
        .filter(|word| !on_pages.contains(word.as_str()))
        .collect();
    assert!(missing.is_empty(), "words left off the pages: {missing:?}");
    let on_strips = filled
        .papers
        .iter()
        .flat_map(|paper| &paper.strips)
        .any(|strip| {
            strip
                .cells
                .iter()
                .flat_map(|cell| &cell.runs)
                .any(|run| run.text.text.contains("WORD"))
        });
    assert!(
        !on_strips,
        "the Others text is continued on an additional sheet"
    );
}

/// A popup holding only the anchor's own row adds nothing: the anchor
/// prints that row.
#[test]
fn a_popup_with_only_the_anchors_row_grows_nothing() {
    for rows in crate::added_rows::ADDED_ROWS
        .iter()
        .filter(|rows| rows.seeded)
    {
        let data = crate::embedded_sheet(rows.slug).expect("embedded sheet");
        let fields: BTreeMap<String, String> = rows
            .print_cells
            .iter()
            .map(|(_, template)| (crate::added_rows::added_key(template, 1), "7".to_owned()))
            .collect();
        assert!(
            crate::grow::grow_sheet(&data, &fields).is_none(),
            "{} {} grows with one popup row",
            rows.slug,
            rows.heading
        );
    }
}

/// 1601-EQ's Part II totals its added rows on a line of their own under
/// item 18, "Other Selected ATC", and numbers them on from the form's six
/// rows: 7 and 8, then item 19.
#[test]
fn added_atc_rows_print_under_their_total_line() {
    let data = crate::embedded_sheet("1601eq-2019").expect("embedded sheet");
    let mut fields = BTreeMap::new();
    for (n, atc, base, rate, withheld) in [
        (6, "WI160", "12,345.68", "2", "246.91"),
        (7, "WC010", "88,888.88", "10", "8,888.89"),
        (8, "WC160", "75,432.10", "2", "1,508.64"),
    ] {
        fields.insert(format!("frm1601EQ:txtAtcCd{n}"), atc.to_owned());
        fields.insert(format!("frm1601EQ:txtTaxBase{n}"), base.to_owned());
        fields.insert(format!("frm1601EQ:txtTaxRate{n}"), rate.to_owned());
        fields.insert(
            format!("frm1601EQ:txtTaxbeWithHeld{n}"),
            withheld.to_owned(),
        );
    }
    let filled = crate::fill_sheet(&data, &fields).expect("fill");
    let page = &filled.papers[0].pages[0];
    let caption_y = |text: &str| {
        page.captions
            .iter()
            .filter(|caption| caption.text.trim() == text)
            .map(|caption| caption.transform[3] * caption.y + caption.transform[5])
            .collect::<Vec<_>>()
    };
    let [label] = caption_y("Other Selected ATC")[..] else {
        panic!(
            "one Other Selected ATC line: {:?}",
            caption_y("Other Selected ATC")
        );
    };
    assert_eq!(
        caption_y("(sum of rows 7 and 8 below, which are part of this line)").len(),
        1
    );
    let [eighteen] = caption_y("18")[..] else {
        panic!("item 18 once");
    };
    // Part I has its own items 7 and 8: the rows are those under item 18.
    let under = |text: &str| -> Vec<f64> {
        caption_y(text)
            .into_iter()
            .filter(|y| *y > eighteen)
            .collect()
    };
    let ([seven], [eight], [nineteen]) = (&under("7")[..], &under("8")[..], &under("19")[..])
    else {
        panic!("rows 7 and 8 and item 19 once each under item 18");
    };
    assert!(
        eighteen < label && label < *seven && seven < eight && eight < nineteen,
        "18 at {eighteen}, the line at {label}, 7 at {seven}, 8 at {eight}, 19 at {nineteen}"
    );
    let total: String = page
        .cells
        .iter()
        .filter(|cell| cell.cell.writer_key.starts_with("grow:subtotal:"))
        .flat_map(|cell| &cell.runs)
        .flat_map(|run| run.text.text.chars())
        .filter(char::is_ascii_digit)
        .collect();
    assert_eq!(total, "1039753", "the line's total");
}

#[test]
fn overflow_pages_are_lettered_after_their_source_page() {
    assert!(overflow_page_label("Page 2-A"));
    assert!(overflow_page_label("Page 12-C"));
    assert!(!overflow_page_label("Page 2"));
    assert!(!overflow_page_label("Add'l Sheet"));
    assert!(overflow_page_label("BIR Form 2550M (ENCS)   Page 2-A"));
}

/// The text of every printed cell `ids` names, in page order.
fn printed_text(filled: &FilledSheet, ids: &[String]) -> String {
    filled
        .papers
        .iter()
        .flat_map(|paper| &paper.pages)
        .flat_map(|page| &page.cells)
        .filter(|cell| ids.contains(&cell.cell.id))
        .flat_map(|cell| cell.runs.iter().map(|run| run.text.text.as_str()))
        .collect()
}

#[test]
fn an_added_rows_amount_prints_as_its_tables_own_rows_print_the_same_amount() {
    let sample = bir_sheet_test_fixtures::print_map_samples()
        .into_iter()
        .find(|sample| sample.sample == "1701A-122025-joint-many")
        .expect("the 1701-A sample with twelve item 42 rows");
    let sheet = crate::embedded_sheet(sample.slug).expect("sheet");
    let added = "derived:amount:txtmodalPartIVA_2C2";
    let own = "derived:amount_41A";
    // Whole pesos, and an amount that keeps its centavos.
    for raw in ["     500", "2005.20"] {
        let mut fields = sample.fields.clone();
        fields.insert(added.to_string(), raw.to_string());
        fields.insert(own.to_string(), raw.to_string());
        let grown = crate::grow::grow_sheet(&sheet, &fields)
            .expect("item 42 grows")
            .data;
        let cells = key_cells(&grown);
        let filled = crate::fill_sheet(&sheet, &fields).expect("fill");
        let own_text = printed_text(&filled, &cells[own]);
        assert!(!own_text.trim().is_empty(), "{own} prints {raw:?}");
        assert_eq!(
            printed_text(&filled, &cells[added]),
            own_text,
            "{raw:?} in an added row and in item 41"
        );
    }
}

#[test]
fn an_added_rows_number_fits_its_column_at_one_size_per_table() {
    let mut checked = BTreeSet::new();
    let mut wide = Vec::new();
    // Each table's numbers (their ids up to the row): size and condensing.
    let mut faces: BTreeMap<String, BTreeSet<(i64, i64)>> = BTreeMap::new();
    for sample in bir_sheet_test_fixtures::print_map_samples() {
        let sheet = crate::embedded_sheet(sample.slug).expect("sheet");
        let Some(grown) = crate::grow::grow_sheet(&sheet, &sample.fields) else {
            continue;
        };
        for page in grown.data.papers.iter().flat_map(|paper| &paper.pages) {
            for text in page.captions.iter().filter(|text| {
                text.id.contains('+')
                    && text.text.contains('.')
                    && text
                        .text
                        .chars()
                        .all(|ch| ch.is_ascii_digit() || ch == '.' || ch.is_ascii_lowercase())
            }) {
                let [a, .., e, _] = text.transform;
                let left = text.x + text.pivot[0] * (1.0 - a) + e;
                let right = left
                    + crate::continuation::arimo_width_pt_weight(
                        &text.text,
                        text.size,
                        text.weight,
                    ) * a;
                let middle = text.transform[3] * (text.y + text.h.max(text.line_height) / 2.0)
                    + text.transform[5];
                let next = page
                    .cells
                    .iter()
                    .filter(|cell| {
                        cell.x > left + 1.0 && cell.y <= middle && cell.y + cell.h >= middle
                    })
                    .map(|cell| cell.x)
                    .chain(page.rules.iter().filter_map(|rule| {
                        // A box or line drawn beside the number bounds it too.
                        let RuleData::Rect(rect) = rule else {
                            return None;
                        };
                        let y0 = rect.matrix[3] * rect.y + rect.matrix[5];
                        let y1 = y0 + rect.matrix[3] * rect.h;
                        let x = rect.matrix[0] * rect.x + rect.matrix[4];
                        (crate::grow::is_dark(&rect.fill)
                            && rect.matrix[0] * rect.w <= 2.0
                            && x > left + 1.0
                            && y0 < middle
                            && y1 > middle)
                            .then_some(x)
                    }))
                    .fold(f64::INFINITY, f64::min);
                checked.insert(format!("{} {}", sample.sample, text.text));
                let table = text
                    .id
                    .rsplit_once('-')
                    .map_or(&*text.id, |(table, _)| table);
                faces
                    .entry(format!("{} {table}", sample.sample))
                    .or_default()
                    .insert((
                        (text.size * 1000.0).round() as i64,
                        (text.transform[0] * 1000.0).round() as i64,
                    ));
                if right > next - 0.5 {
                    wide.push(format!(
                        "{} {:?}: ends at {right:.1}, the next cell starts at {next:.1}",
                        sample.sample, text.text
                    ));
                }
            }
        }
    }
    assert!(
        checked.contains("1701A-122025-joint-many 42.12"),
        "the samples number an added row 42.12"
    );
    assert!(
        wide.is_empty(),
        "numbers wider than their column:\n{}",
        wide.join("\n")
    );
    let mixed: Vec<_> = faces.iter().filter(|(_, faces)| faces.len() > 1).collect();
    assert!(
        mixed.is_empty(),
        "tables numbering at more than one size: {mixed:?}"
    );
}

#[test]
fn an_added_row_counts_on_from_the_ordinal_its_tables_last_row_prints() {
    let mut checked = BTreeSet::new();
    let mut wrong = Vec::new();
    for sample in bir_sheet_test_fixtures::print_map_samples() {
        let sheet = crate::embedded_sheet(sample.slug).expect("sheet");
        let Some(grown) = crate::grow::grow_sheet(&sheet, &sample.fields) else {
            continue;
        };
        let ordinal = |text: &str| -> Option<usize> {
            let digits = text.trim().strip_suffix('.').unwrap_or(text.trim());
            (digits.len() <= 2 && digits.bytes().all(|byte| byte.is_ascii_digit()))
                .then(|| digits.parse().ok())
                .flatten()
        };
        let captions: Vec<_> = grown
            .data
            .papers
            .iter()
            .flat_map(|paper| &paper.pages)
            .flat_map(|page| &page.captions)
            .collect();
        // Each copied ordinal's prints, by the caption it copies and its row.
        let mut tables: BTreeMap<&str, BTreeMap<usize, usize>> = BTreeMap::new();
        for text in &captions {
            let Some((own, added)) = text.id.split_once('+') else {
                continue;
            };
            let Some(printed) = ordinal(&text.text) else {
                continue;
            };
            let row: usize = added
                .rsplit_once('-')
                .and_then(|(_, row)| row.split('@').next()?.parse().ok())
                .expect("an added row's id ends in its row");
            tables.entry(own).or_default().insert(row, printed);
        }
        for (own, rows) in tables {
            let anchor = captions
                .iter()
                .find(|text| text.id == own)
                .and_then(|text| ordinal(&text.text));
            let Some((_, &first)) = rows.iter().next() else {
                continue;
            };
            checked.insert(sample.sample.to_string());
            let counting = rows
                .iter()
                .all(|(&row, &printed)| printed + 1 == first + row);
            if !counting || anchor == Some(first) {
                wrong.push(format!(
                    "{} {own}: {rows:?} after {anchor:?}",
                    sample.sample
                ));
            }
        }
    }
    assert!(
        checked.contains("2200M-03132025"),
        "the 2200-M sample adds rows under an Other Metallic Minerals row 2: {checked:?}"
    );
    assert!(
        wrong.is_empty(),
        "added rows not counting on:\n{}",
        wrong.join("\n")
    );
}

/// 1702-MX Schedule 6: every amount column of an added row (4.1, 4.2, ...)
/// has a cell, and each amount prints exactly once.
#[test]
fn every_1702mx_schedule_6_amount_prints_once() {
    let sheet = crate::embedded_sheet("1702mx-2018c").expect("sheet");
    let mut fields = BTreeMap::new();
    fields.insert(
        "frm1702MX:txtPg3Sc6I4description".to_string(),
        "OTHERS".to_string(),
    );
    let mut amounts = Vec::new();
    for (index, letter) in ["A", "B", "C", "D"].iter().enumerate() {
        let value = format!("{}", 9_100_000 + index);
        fields.insert(format!("frm1702MX:txtPg3Sc6I4C{letter}"), value.clone());
        amounts.push(value);
    }
    for n in 1..=3 {
        fields.insert(
            format!("frm1702MX:txtPg6Sc6_{n}Col1"),
            format!("ADDED INCOME {n}"),
        );
        fields.insert(format!("frm1702MX:txtPg6Sc6_{n}Col2"), format!("RR {n}"));
        for column in 3..=6 {
            let value = format!("{}", 9_200_000 + n * 10 + column);
            fields.insert(format!("frm1702MX:txtPg6Sc6_{n}Col{column}"), value.clone());
            amounts.push(value);
        }
    }
    let filled = crate::fill_sheet(&sheet, &fields).expect("fill");
    let printed: Vec<String> = filled
        .papers
        .iter()
        .flat_map(|paper| &paper.pages)
        .flat_map(|page| &page.cells)
        .map(|cell| {
            digits(
                &cell
                    .runs
                    .iter()
                    .map(|run| run.text.text.as_str())
                    .collect::<String>(),
            )
        })
        .collect();
    let wrong: Vec<String> = amounts
        .iter()
        .filter_map(|amount| {
            let times = printed.iter().filter(|text| *text == amount).count();
            (times != 1).then(|| format!("{amount} prints {times} times"))
        })
        .collect();
    assert_eq!(amounts.len(), 16);
    assert!(
        wrong.is_empty(),
        "Schedule 6 amounts:\n{}",
        wrong.join("\n")
    );
}

fn extent_of(text: &crate::model::TextData) -> (f64, f64) {
    let top = text.transform[3] * text.y + text.transform[5];
    (
        top,
        top + text.line_height.max(text.h) * text.transform[3].abs(),
    )
}

fn bottom_of(page: &crate::model::FormPageData) -> f64 {
    let rules = page.rules.iter().filter_map(|rule| match rule {
        RuleData::Rect(rect) => {
            let y0 = rect.matrix[3] * rect.y + rect.matrix[5];
            let y1 = rect.matrix[3] * (rect.y + rect.h) + rect.matrix[5];
            Some(y0.max(y1))
        }
        _ => None,
    });
    let texts = page.captions.iter().map(|text| extent_of(text).1);
    let cells = page.cells.iter().map(|cell| cell.y + cell.h);
    rules.chain(texts).chain(cells).fold(0.0, f64::max)
}

/// Each lettered page with what moved onto it: (sample, page before it,
/// the lettered page, the top of the moved rows).
fn lettered_pages(
    mut each: impl FnMut(&str, f64, &crate::model::FormPageData, &crate::model::FormPageData, f64),
) {
    for sample in bir_sheet_test_fixtures::print_map_samples() {
        let sheet = crate::embedded_sheet(sample.slug).expect("sheet");
        let Some(grown) = crate::grow::grow_sheet(&sheet, &sample.fields) else {
            continue;
        };
        let limit = sheet
            .papers
            .iter()
            .flat_map(|paper| &paper.pages)
            .map(bottom_of)
            .fold(0.0, f64::max);
        for paper in &grown.data.papers {
            for (index, page) in paper.pages.iter().enumerate().skip(1) {
                if !page
                    .captions
                    .iter()
                    .any(|text| overflow_page_label(&text.text))
                {
                    continue;
                }
                let start = page
                    .captions
                    .iter()
                    .filter(|text| !text.id.contains('@'))
                    .map(|text| extent_of(text).0)
                    .chain(
                        page.cells
                            .iter()
                            .filter(|cell| !cell.id.contains('@'))
                            .map(|cell| cell.y),
                    )
                    .fold(f64::INFINITY, f64::min);
                if start.is_finite() {
                    each(&sample.sample, limit, &paper.pages[index - 1], page, start);
                }
            }
        }
    }
}

/// A page keeps what fits: the space left under what it keeps is less than
/// the first block (the section a cut at a section start moves, else the
/// first row) that moved onto its lettered page.
#[test]
fn a_page_keeps_every_block_that_fits_before_its_lettered_page() {
    let mut checked = BTreeSet::new();
    let mut loose = Vec::new();
    lettered_pages(|sample, limit, before, page, start| {
        let moved_tops = |section: bool| {
            page.captions
                .iter()
                .filter(|text| !text.id.contains('@'))
                .filter(move |text| !section || crate::grow::section_start(&text.text))
                .map(|text| extent_of(text).0)
                .collect::<Vec<_>>()
        };
        let opens_section = page.captions.iter().any(|text| {
            !text.id.contains('@')
                && (extent_of(text).0 - start).abs() < 3.0
                && crate::grow::section_start(&text.text)
        });
        let next = if opens_section {
            moved_tops(true)
        } else {
            // Rows of labels alone stay with the first row of fields.
            let rows = || page.cells.iter().filter(|cell| !cell.id.contains('@'));
            let first_field = rows()
                .filter(|cell| cell.field_kind.is_some())
                .map(|cell| cell.y)
                .fold(f64::INFINITY, f64::min);
            rows()
                .map(|cell| cell.y)
                .filter(|y| *y > first_field + 3.0)
                .collect()
        }
        .into_iter()
        .filter(|y| *y > start + 3.0)
        .fold(bottom_of(page), f64::min);
        checked.insert(sample.to_string());
        let free = limit - bottom_of(before);
        if free > next - start + 0.5 {
            loose.push(format!(
                "{sample}: {free:.1} free on the page before, the first moved block is {:.1} tall",
                next - start
            ));
        }
    });
    assert!(
        checked.contains("1701A-122025-joint-many"),
        "the 1701-A sample has a lettered page: {checked:?}"
    );
    assert!(
        loose.is_empty(),
        "blocks moved that fit:\n{}",
        loose.join("\n")
    );
}

/// A lettered page that carries on a table's columns shows the text that
/// labels those columns above the moved rows.
#[test]
fn a_lettered_page_shows_the_column_heading_of_the_table_it_continues() {
    let mut checked = BTreeSet::new();
    let mut missing = Vec::new();
    lettered_pages(|sample, _, before, page, start| {
        if page.captions.iter().any(|text| {
            !text.id.contains('@')
                && (extent_of(text).0 - start).abs() < 3.0
                && crate::grow::part_start(&text.text)
        }) {
            return;
        }
        let mut columns: Vec<(f64, f64)> = page
            .cells
            .iter()
            .filter(|cell| {
                !cell.id.contains('@')
                    && cell.field_kind.is_some()
                    && cell.y < start + 60.0
                    && cell.w > 20.0
                    && cell.w < page.width * 0.4
            })
            .map(|cell| (cell.x, cell.x + cell.w))
            .collect();
        columns.sort_by(|a, b| a.0.total_cmp(&b.0));
        columns.dedup_by(|a, b| (a.0 - b.0).abs() < 1.0);
        if columns.is_empty() {
            return;
        }
        let kept = before
            .cells
            .iter()
            .map(|cell| cell.y + cell.h)
            .fold(0.0, f64::max);
        let part = before
            .captions
            .iter()
            .filter(|text| crate::grow::part_start(&text.text))
            .map(|text| extent_of(text).0)
            .filter(|y| *y < kept)
            .fold(f64::NEG_INFINITY, f64::max);
        let mut rows: BTreeMap<i64, (BTreeSet<usize>, Vec<&str>)> = BTreeMap::new();
        for text in &before.captions {
            let (y0, y1) = extent_of(text);
            let middle = crate::grow::caption_middle(text);
            let y = f64::midpoint(y0, y1);
            let in_row = before
                .cells
                .iter()
                .any(|cell| cell.field_kind.is_some() && cell.y < y && cell.y + cell.h > y);
            let Some(column) = columns
                .iter()
                .position(|(x0, x1)| middle > *x0 && middle < *x1)
            else {
                continue;
            };
            if y0 >= part - 0.5 && y1 <= kept && !in_row && !text.text.trim().is_empty() {
                let row = rows.entry((y0 * 2.0).round() as i64).or_default();
                row.0.insert(column);
                row.1.push(text.text.trim());
            }
        }
        let Some((_, labels)) = rows
            .into_values()
            .rev()
            .find(|(labelled, _)| labelled.len() >= columns.len().min(2))
        else {
            return;
        };
        checked.insert(sample.to_string());
        for label in labels {
            let shown = page
                .captions
                .iter()
                .any(|text| text.text.trim() == label && extent_of(text).0 < start);
            if !shown {
                missing.push(format!("{sample}: {label:?}"));
            }
        }
    });
    assert!(
        checked.contains("1701A-122025-joint-many"),
        "the 1701-A sample's Page 2-A carries on Part IV's columns: {checked:?}"
    );
    assert!(
        missing.is_empty(),
        "column headings missing:\n{}",
        missing.join("\n")
    );
}

/// The lines between a table's added rows are the lines between its own rows:
/// a heavier closing line stands under the last added row only.
#[test]
fn added_rows_are_parted_by_the_tables_own_row_lines() {
    let mut heavy = Vec::new();
    for (name, number, least) in [
        ("1707A-12312023", "4.", 20),
        ("1700-2025-others", "4.", 4),
        ("2200M-03132025", "", 6),
    ] {
        let sample = bir_sheet_test_fixtures::print_map_samples()
            .into_iter()
            .find(|sample| sample.sample == name)
            .expect("a sample with added rows");
        let sheet = crate::embedded_sheet(sample.slug).expect("sheet");
        let grown = crate::grow::grow_sheet(&sheet, &sample.fields).expect("added rows");
        let mut parted = 0;
        for page in grown.data.papers.iter().flat_map(|paper| &paper.pages) {
            let numbers = page.captions.iter().filter(|text| {
                let digits = text.text.trim().strip_prefix(number).unwrap_or("-");
                text.id.contains('+')
                    && !digits.is_empty()
                    && digits.bytes().all(|byte| byte.is_ascii_digit())
            });
            for text in numbers {
                let y = extent_of(text).0;
                // The line above an added row: the nearest one over its number.
                let above = page
                    .rules
                    .iter()
                    .filter_map(|rule| match rule {
                        RuleData::Rect(rect)
                            if crate::grow::is_dark(&rect.fill)
                                && rect.h <= 2.0
                                && rect.w > page.width / 2.0 =>
                        {
                            let y0 = rect.matrix[3] * rect.y + rect.matrix[5];
                            (y0 < y && y0 > y - 25.0).then_some((y0, rect.matrix[3] * rect.h))
                        }
                        _ => None,
                    })
                    .max_by(|a, b| a.0.total_cmp(&b.0));
                // The first row of a lettered page stands under a heading.
                let first = page.captions.iter().any(|other| {
                    let end = extent_of(other).1;
                    other.id.ends_with("-heading") && end < y && y - end < 12.0
                });
                if let Some((_, weight)) = above
                    && !first
                {
                    parted += 1;
                    if weight > 0.6 {
                        heavy.push(format!("{name} {} {:?}: {weight:.2}", text.id, text.text));
                    }
                }
            }
        }
        assert!(parted >= least, "{name}: rows with a line above: {parted}");
    }
    assert!(
        heavy.is_empty(),
        "heavy lines between rows:\n{}",
        heavy.join("\n")
    );
}

/// The page a lettered page follows ends as the form's own pages do: its
/// frame's sides meet a line as heavy as they are, and no heading stands at
/// its foot without the rows it heads.
#[test]
fn a_page_before_its_lettered_page_closes_its_frame_under_its_last_row() {
    let mut checked = BTreeSet::new();
    let mut faults = Vec::new();
    lettered_pages(|sample, _, before, page, start| {
        checked.insert(sample.to_string());
        let lines: Vec<(f64, f64, f64, f64)> = before
            .rules
            .iter()
            .filter_map(|rule| match rule {
                RuleData::Rect(rect) if crate::grow::is_dark(&rect.fill) => {
                    let x = rect.matrix[0] * rect.x + rect.matrix[4];
                    let y = rect.matrix[3] * rect.y + rect.matrix[5];
                    Some((x, y, rect.matrix[0] * rect.w, rect.matrix[3] * rect.h))
                }
                _ => None,
            })
            .collect();
        let foot = lines
            .iter()
            .filter(|(_, _, w, h)| *w <= 2.0 && *h > 10.0)
            .map(|(_, y, _, h)| y + h)
            .fold(0.0, f64::max);
        for (x, y, w, h) in &lines {
            let side = *w >= 0.9 && *w <= 2.0 && *h > 10.0 && y + h > foot - 2.0;
            let closed = lines.iter().any(|(x0, y0, w0, h0)| {
                *w0 > 200.0
                    && *h0 <= 2.0
                    && *h0 >= w - 0.01
                    && *x0 <= x + w + 0.05
                    && x0 + w0 >= x - 0.05
                    && *y0 <= y + h + 0.5
                    && y0 + h0 >= y + h - 0.5
            });
            if side && !closed {
                faults.push(format!("{sample}: side x {x:.2} open at y {:.2}", y + h));
            }
        }
        let last_field = before
            .cells
            .iter()
            .filter(|cell| cell.field_kind.is_some())
            .map(|cell| cell.y + cell.h)
            .fold(0.0, f64::max);
        let opens_section = page.captions.iter().any(|text| {
            !text.id.contains('@')
                && (extent_of(text).0 - start).abs() < 3.0
                && crate::grow::section_start(&text.text)
        });
        for text in &before.captions {
            let (y0, y1) = extent_of(text);
            // The page's notes stand under its last line.
            if y0 >= last_field - 0.5
                && y1 <= foot + 0.5
                && !text.text.trim().is_empty()
                && (!opens_section || crate::grow::section_start(&text.text))
            {
                faults.push(format!("{sample}: {:?} without its rows", text.text));
            }
        }
    });
    assert!(checked.len() >= 14, "samples checked: {checked:?}");
    assert!(faults.is_empty(), "page feet:\n{}", faults.join("\n"));
}
