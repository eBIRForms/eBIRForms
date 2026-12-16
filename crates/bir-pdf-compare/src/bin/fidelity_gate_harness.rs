//! Native PDF generator for the committed oracle fidelity gate.
//!
//! Usage:
//!   fidelity_gate_harness blank PRINT_INPUT_DIR OUTPUT_DIR
//!   fidelity_gate_harness filled PRINT_INPUT_DIR OUTPUT_DIR
//!
//! The path is exactly committed sheet -> fill -> layout -> PDF, with no
//! oracle-specific placement adjustments or substitutions.

use std::collections::BTreeMap;
use std::path::Path;

use bir_sheet::pdf::{Fonts, write_pdf};
use bir_sheet::{FlowPlacement, embedded_sheet, fill_sheet, layout};

fn transform_point(matrix: [f64; 6], x: f64, y: f64) -> (f64, f64) {
    (
        matrix[0] * x + matrix[2] * y + matrix[4],
        matrix[1] * x + matrix[3] * y + matrix[5],
    )
}

fn transformed_rect(x: f64, y: f64, w: f64, h: f64, matrix: [f64; 6]) -> (f64, f64, f64, f64) {
    let points = [
        transform_point(matrix, x, y),
        transform_point(matrix, x + w, y),
        transform_point(matrix, x, y + h),
        transform_point(matrix, x + w, y + h),
    ];
    let x0 = points
        .iter()
        .map(|point| point.0)
        .fold(f64::INFINITY, f64::min);
    let y0 = points
        .iter()
        .map(|point| point.1)
        .fold(f64::INFINITY, f64::min);
    let x1 = points
        .iter()
        .map(|point| point.0)
        .fold(f64::NEG_INFINITY, f64::max);
    let y1 = points
        .iter()
        .map(|point| point.1)
        .fold(f64::NEG_INFINITY, f64::max);
    (x0, y0, x1 - x0, y1 - y0)
}

fn cell_scope_json(cell: &bir_sheet::FilledCell, matrix: [f64; 6]) -> serde_json::Value {
    let data = &cell.cell;
    let (x, y, w, h) = transformed_rect(data.x, data.y, data.w, data.h, matrix);
    let comb_slots: Vec<_> = data
        .comb_slots
        .iter()
        .map(|slot| {
            let (sx, sy, sw, sh) = transformed_rect(slot.x, slot.y, slot.w, slot.h, matrix);
            serde_json::json!({
                "index": slot.index,
                "x": sx,
                "y": sy,
                "w": sw,
                "h": sh,
                "input": slot.input.as_ref(),
            })
        })
        .collect();
    serde_json::json!({
        "id": data.id,
        "writer_key": data.writer_key,
        "field_name": data.field_name,
        "field_kind": data.field_kind,
        "x": x,
        "y": y,
        "w": w,
        "h": h,
        "inputs": [],
        "comb_slots": comb_slots,
    })
}

fn write_cell_scope(
    stem: &str,
    data: &bir_sheet::SheetData,
    filled: &bir_sheet::FilledSheet,
    out: &Path,
) {
    let mut pages: Vec<Vec<serde_json::Value>> = Vec::new();
    for paper in &filled.papers {
        let paper_base = pages.len();
        for page in &paper.pages {
            pages.push(
                page.cells
                    .iter()
                    .filter(|cell| cell.cell.field_kind.is_some())
                    .map(|cell| cell_scope_json(cell, page.transform))
                    .collect(),
            );
        }
        for strip in &paper.strips {
            let target = match strip.placement {
                FlowPlacement::Page => {
                    pages.push(Vec::new());
                    pages.len() - 1
                }
                FlowPlacement::Overlay { page_index } => paper_base + page_index,
                _ => unreachable!("flow placement variants are exhaustive in this crate version"),
            };
            pages[target].extend(
                strip
                    .cells
                    .iter()
                    .filter(|cell| cell.cell.field_kind.is_some())
                    .map(|cell| cell_scope_json(cell, strip.transform)),
            );
        }
    }
    let scope = serde_json::json!({
        "schema_version": data.schema_version,
        "slug": data.slug,
        "form_id": data.form_id,
        "negative_style": data.negative_style,
        "papers": [{
            "label": "filled-layout",
            "flow": false,
            "width": filled.papers.first().map(|paper| paper.width).unwrap_or(595.0),
            "height": filled.papers.first().map(|paper| paper.height).unwrap_or(842.0),
            "content_bottom": 0.0,
            "pages": pages.into_iter().map(|cells| serde_json::json!({
                "width": 595.0,
                "height": 842.0,
                "transform": [1.0, 0.0, 0.0, 1.0, 0.0, 0.0],
                "rules": [],
                "captions": [],
                "cells": cells,
            })).collect::<Vec<_>>(),
        }],
        "writer_cells": data.writer_cells,
    });
    std::fs::write(
        out.join(format!("{stem}.cells.json")),
        serde_json::to_string(&scope).expect("serialize cell scope"),
    )
    .expect("write cell scope");
}

fn write_pages(stem: &str, pages: &[bir_sheet::PageOps], out: &Path) {
    let pdf = write_pdf(pages, &mut Fonts::default()).expect("pdf");
    std::fs::write(out.join(format!("{stem}.pdf")), pdf).expect("write pdf");
    println!("{stem} pages={}", pages.len());
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.as_slice() {
        [mode, input_dir, out] if mode == "blank" || mode == "filled" => {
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
            assert!(
                !inputs.is_empty(),
                "{mode} print-input directory must not be empty"
            );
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
                write_cell_scope(&stem, &data, &filled, out);
            }
        }
        _ => {
            eprintln!(
                "usage: fidelity_gate_harness blank PRINT_INPUT_DIR OUTPUT_DIR | fidelity_gate_harness filled PRINT_INPUT_DIR OUTPUT_DIR"
            );
            std::process::exit(2);
        }
    }
}
