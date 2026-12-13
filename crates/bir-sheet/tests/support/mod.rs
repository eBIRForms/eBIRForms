#![allow(dead_code)]

use std::collections::BTreeMap;

use bir_sheet::{FilledCell, FilledSheet, SheetData};

pub fn sheet_data(slug: &str) -> SheetData {
    bir_sheet::embedded_sheet(slug).expect("embedded sheet")
}

pub fn fill_sheet(
    slug: &str,
    fields: &BTreeMap<String, String>,
) -> Result<FilledSheet, bir_sheet::SheetDataError> {
    let data = sheet_data(slug);
    bir_sheet::fill::fill(&data, fields)
}

pub fn filled_cell<'a>(sheet: &'a FilledSheet, id: &str) -> Option<&'a FilledCell> {
    sheet
        .papers
        .iter()
        .flat_map(|paper| &paper.pages)
        .flat_map(|page| &page.cells)
        .find(|cell| cell.cell.id == id)
}

/// The fill equivalent of the HTML oracle's `printed_cell`: concatenated
/// visible runs in slot/input order plus the first explicit font size.
pub fn printed_cell(sheet: &FilledSheet, id: &str) -> (String, Option<f64>) {
    let Some(cell) = filled_cell(sheet, id) else {
        return (String::new(), None);
    };
    let mut runs: Vec<_> = cell.runs.iter().collect();
    runs.sort_by_key(|run| run.slot_index.unwrap_or(u32::MAX));
    let text = runs
        .iter()
        .map(|run| run.text.text.as_str())
        .collect::<Vec<_>>()
        .join("");
    let size = runs.iter().find_map(|run| {
        (!run.text.text.is_empty() || run.input_id.is_none()).then_some(run.text.size)
    });
    (text, size)
}

pub fn printed_slots(sheet: &FilledSheet, id: &str) -> Vec<String> {
    let Some(cell) = filled_cell(sheet, id) else {
        return Vec::new();
    };
    let mut runs: Vec<_> = cell
        .runs
        .iter()
        .filter(|run| run.slot_index.is_some())
        .collect();
    runs.sort_by_key(|run| run.slot_index.unwrap_or(u32::MAX));
    runs.iter().map(|run| run.text.text.clone()).collect()
}

/// A fillable comb amount converted by the uniformity pass is one generated
/// rectangle run rather than per-slot input runs.
pub fn line_not_comb(sheet: &FilledSheet, cell: &str) -> bool {
    filled_cell(sheet, cell).is_some_and(|cell| {
        cell.runs
            .iter()
            .any(|run| run.input_id.is_none() && run.slot_index.is_none())
    })
}

pub fn input_value(sheet: &FilledSheet, id: &str) -> String {
    sheet
        .papers
        .iter()
        .flat_map(|paper| &paper.pages)
        .flat_map(|page| &page.cells)
        .flat_map(|cell| &cell.runs)
        .find(|run| run.input_id.as_deref() == Some(id))
        .map(|run| run.text.text.clone())
        .unwrap_or_default()
}
