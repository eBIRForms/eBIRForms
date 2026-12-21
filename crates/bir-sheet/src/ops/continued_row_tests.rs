//! Continuation pages: a value keeps clear of the line under its row.

use std::collections::BTreeMap;

use super::{
    PX_PER_PT, VALUE_INK_CLEAR_PT, ink_under_baseline, line_under, placed_values, row_lines,
    value_baseline,
};
use crate::band_continuation::continuation_flow_strips;
use crate::model::FlowStrip;

/// The continuation strips of every print sample, with the sample's name.
fn sample_strips() -> Vec<(String, Vec<FlowStrip>)> {
    bir_sheet_test_fixtures::print_map_samples()
        .into_iter()
        .map(|sample| {
            let sheet = crate::embedded_sheet(sample.slug).expect("embedded sheet");
            let strips = continuation_flow_strips(&sheet, &sample.fields, &[], 612.0, 936.0)
                .expect("continuation strips");
            (sample.sample, strips)
        })
        .collect()
}

/// Every continuation page of every sample, wherever it starts in the printed
/// document (sixteen places within one pixel): the lowest ink of a one-line
/// value, descenders and commas included, stays the floor above the line
/// drawn under its row: the continued rows and the schedule's total copied
/// under them.
#[test]
fn no_continued_value_comes_nearer_than_the_floor_to_the_line_under_its_row() {
    let mut values_checked = 0_usize;
    // sample -> values too near, the nearest of them
    let mut near: BTreeMap<String, (usize, f64, String)> = BTreeMap::new();
    for (sample, strips) in sample_strips() {
        for strip in &strips {
            let lines = row_lines(&strip.rules);
            for place in 0..16 {
                let top = f64::from(place) / 16.0 / PX_PER_PT;
                let values = placed_values(&strip.cells, &strip.rules, strip.transform, top);
                for (cell, runs) in strip.cells.iter().zip(&values) {
                    let Some((line, _)) = line_under(&lines, &cell.cell) else {
                        continue;
                    };
                    for text in runs {
                        if text.text.trim().is_empty() || text.text.contains('\n') {
                            continue;
                        }
                        values_checked += 1;
                        let ink = value_baseline(text) + ink_under_baseline(text, &text.text);
                        let gap = line - ink;
                        if gap < VALUE_INK_CLEAR_PT - 1e-6 {
                            let entry = near.entry(sample.clone()).or_insert((
                                0,
                                f64::INFINITY,
                                String::new(),
                            ));
                            entry.0 += 1;
                            if gap < entry.1 {
                                entry.1 = gap;
                                entry.2 = format!("{} {} {:?}", strip.id, cell.cell.id, text.text);
                            }
                        }
                    }
                }
            }
        }
    }
    assert!(values_checked > 0, "the samples print continuation rows");
    let report: Vec<String> = near
        .iter()
        .map(|(sample, (count, gap, nearest))| {
            format!("{sample}: {count} placements, the nearest {gap:.2} pt ({nearest})")
        })
        .collect();
    assert!(
        report.is_empty(),
        "values nearer than {VALUE_INK_CLEAR_PT} pt to the line under their row, of {values_checked} placements:\n{}",
        report.join("\n")
    );
}

/// The 1801 continuation tables: every continued row is ruled off with the
/// line the form draws between its own rows, not with the heavier line under
/// the table's heading; the bottom row closes on the table's frame line.
#[test]
fn the_1801_continued_rows_are_ruled_with_the_forms_own_row_line() {
    let mut rows_checked = 0_usize;
    let mut heavy = Vec::new();
    for (sample, strips) in sample_strips() {
        if !sample.starts_with("1801-") {
            continue;
        }
        for strip in &strips {
            let lines = row_lines(&strip.rules);
            // The band a continued cell belongs to: its id up to the row
            // (`cont_s0_p0_b0` of `cont_s0_p0_b0_r3_p2c97`).
            let band_of = |id: &str| id.split("_r").next().unwrap_or(id).to_string();
            let mut bottom_rows: std::collections::BTreeMap<String, f64> =
                std::collections::BTreeMap::new();
            for cell in strip
                .cells
                .iter()
                .filter(|cell| cell.cell.id.starts_with("cont_"))
            {
                let bottom = bottom_rows
                    .entry(band_of(&cell.cell.id))
                    .or_insert(f64::NEG_INFINITY);
                *bottom = bottom.max(cell.cell.y + cell.cell.h);
            }
            for cell in strip
                .cells
                .iter()
                .filter(|cell| cell.cell.id.starts_with("cont_"))
            {
                let Some((_, thickness)) = line_under(&lines, &cell.cell) else {
                    continue;
                };
                rows_checked += 1;
                let bottom_row = bottom_rows[&band_of(&cell.cell.id)];
                let closes_table = cell.cell.y + cell.cell.h > bottom_row - 1.0
                    && (thickness - 1.44).abs() < 0.005;
                if (thickness - 0.48).abs() > 0.005 && !closes_table {
                    heavy.push(format!(
                        "{sample} {} {}: {thickness}",
                        strip.id, cell.cell.id
                    ));
                }
            }
        }
    }
    assert!(rows_checked > 0, "the 1801 samples print continued rows");
    assert!(
        heavy.is_empty(),
        "{} of {rows_checked} continued cells stand over another line:\n{}",
        heavy.len(),
        heavy[..heavy.len().min(12)].join("\n")
    );
}
