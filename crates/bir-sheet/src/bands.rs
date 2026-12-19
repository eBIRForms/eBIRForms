//! Repeating-row band and row-template data used by continuation filling.
//!
//! Unless a field says otherwise, coordinates and sizes are points in the
//! owning form page's frame, the same frame as `FormPageData::cells`.

use serde::{Deserialize, Serialize};

use crate::model::CellData;

/// One horizontal or vertical rule fragment belonging to a repeating-row band.
/// `x/y` are the fragment's top-left in form-page points and `w/h` its size in
/// points. Unlike `RectRule`, this metadata keeps the frozen rule id because
/// band audit and continuation layout refer to individual fragments.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BandRectData {
    pub id: Option<String>,
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
    pub fill: String,
}

/// A vertical rule spanning a band. `d_top` and `d_bottom` are point offsets
/// from the first row top and last row bottom respectively.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BandSpanningData {
    pub rect: BandRectData,
    pub d_top: f64,
    pub d_bottom: f64,
}

/// The formgen kind of a repeating-row band.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum BandKind {
    RepeatingRows,
}

/// One cell's membership and measured box in a band row. Full input and comb
/// data lives in the page's `CellData` with the same id; these refs preserve
/// row grouping and row/column order.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BandCellRefData {
    pub id: String,
    pub row: u32,
    pub col: u32,
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

/// The role of one text fragment in a band row.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum BandTextRole {
    Enumerated,
}

/// One printed text fragment in a band row. `x` and `baseline_y` are form-page
/// points. `style` is the frozen CSS declaration string needed to reconstruct
/// the exact prototype text run; `baseline_offset_pt` is the baseline offset
/// in points and `scale_x` the optional horizontal scale factor.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BandTextData {
    pub id: String,
    pub row: u32,
    pub role: Option<BandTextRole>,
    pub text: String,
    pub x: f64,
    pub baseline_y: f64,
    pub style: String,
    pub baseline_offset_pt: f64,
    pub scale_x: Option<f64>,
}

/// One pre-rendered band row. `y` is the row top in form-page points. Nested
/// rule, cell and text coordinates are also in the form-page frame, not
/// row-relative, because this is measured geometry for this concrete row.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BandRowData {
    pub index: u32,
    pub y: f64,
    pub rules: Vec<BandRectData>,
    pub cells: Vec<BandCellRefData>,
    pub texts: Vec<BandTextData>,
}

/// The anonymous prototype row parsed from a `<template>` element. Cell and
/// slot `x` values are form-page horizontal positions, but their `y` values are
/// row-relative points (`0` at the prototype row top). Prototype input ids and
/// names are empty because the frozen template omits them; the fill assigns
/// synthetic ids when it clones the row.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RowTemplateData {
    pub cells: Vec<CellData>,
}

/// A repeating-row band and, when the frozen sheet carries one, its row
/// prototype. `row_pitch`, entries of `row_y`, and all nested coordinates are
/// points in the owning form page's frame unless a nested type says otherwise.
/// `row_y` has one entry per row top plus the final row bottom.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BandTemplateData {
    pub id: String,
    pub kind: BandKind,
    pub capacity: u32,
    pub rendered_rows: u32,
    pub row_pitch: f64,
    pub row_y: Vec<f64>,
    pub template_row: u32,
    pub template_boundary: u32,
    pub ordinal_column: Option<[f64; 2]>,
    pub boundaries: Vec<Vec<BandRectData>>,
    pub spanning: Vec<BandSpanningData>,
    pub rows: Vec<BandRowData>,
    pub template: Option<RowTemplateData>,
}

fn finite(value: f64) -> bool {
    value.is_finite()
}

fn validate_rect(rect: &BandRectData, path: &str, errors: &mut Vec<String>) {
    if rect.id.as_deref().is_some_and(str::is_empty) {
        errors.push(format!("{path}: id cannot be empty when present"));
    }
    if !finite(rect.x) || !finite(rect.y) || !finite(rect.w) || !finite(rect.h) {
        errors.push(format!("{path}: geometry must be finite"));
    }
    if rect.w < 0.0 || rect.h < 0.0 {
        errors.push(format!("{path}: width and height cannot be negative"));
    }
}

impl BandTemplateData {
    /// Validate the semantic shape continuation layout relies on before any
    /// indexing. Serde checks field types, but not the row-position contract.
    pub fn validate(&self, path: &str, errors: &mut Vec<String>) {
        if self.id.is_empty() {
            errors.push(format!("{path}: id is empty"));
        }
        if self.capacity == 0 {
            errors.push(format!("{path}: capacity cannot be zero"));
        }
        if self.rendered_rows > self.capacity {
            errors.push(format!(
                "{path}: rendered_rows {} exceeds capacity {}",
                self.rendered_rows, self.capacity
            ));
        }
        if self.rows.len() != self.rendered_rows as usize {
            errors.push(format!(
                "{path}: rows length {} does not match rendered_rows {}",
                self.rows.len(),
                self.rendered_rows
            ));
        }
        if self.row_y.len() != self.capacity as usize + 1 {
            errors.push(format!(
                "{path}: row_y length {} does not match capacity + 1 ({})",
                self.row_y.len(),
                self.capacity as usize + 1
            ));
        }
        if !finite(self.row_pitch) || self.row_pitch <= 0.0 {
            errors.push(format!("{path}: row_pitch must be positive and finite"));
        }
        if self.row_y.iter().any(|y| !finite(*y)) {
            errors.push(format!("{path}: row_y entries must be finite"));
        }
        if self.row_y.windows(2).any(|pair| pair[1] <= pair[0]) {
            errors.push(format!("{path}: row_y entries must strictly increase"));
        }
        if self.template_row as usize >= self.rows.len() {
            errors.push(format!(
                "{path}: template_row {} outside {} rows",
                self.template_row,
                self.rows.len()
            ));
        }
        if let Some([x0, x1]) = self.ordinal_column
            && (!finite(x0) || !finite(x1) || x1 <= x0)
        {
            errors.push(format!(
                "{path}: ordinal_column must be finite and increasing"
            ));
        }
        for (group_index, group) in self.boundaries.iter().enumerate() {
            for (rect_index, rect) in group.iter().enumerate() {
                validate_rect(
                    rect,
                    &format!("{path}.boundaries[{group_index}][{rect_index}]"),
                    errors,
                );
            }
        }
        for (index, spanning) in self.spanning.iter().enumerate() {
            let span_path = format!("{path}.spanning[{index}]");
            validate_rect(&spanning.rect, &format!("{span_path}.rect"), errors);
            if !finite(spanning.d_top) || !finite(spanning.d_bottom) {
                errors.push(format!("{span_path}: offsets must be finite"));
            }
        }
        let mut row_indices = std::collections::BTreeSet::new();
        for (row_index, row) in self.rows.iter().enumerate() {
            let row_path = format!("{path}.rows[{row_index}]");
            if !row_indices.insert(row.index) {
                errors.push(format!("{row_path}: duplicate row index {}", row.index));
            }
            if row.index as usize != row_index {
                errors.push(format!(
                    "{row_path}: index {} does not match row order",
                    row.index
                ));
            }
            if !finite(row.y) {
                errors.push(format!("{row_path}: y must be finite"));
            } else if self
                .row_y
                .get(row_index)
                .is_some_and(|expected| (row.y - expected).abs() > 0.01)
            {
                errors.push(format!(
                    "{row_path}: y {} does not match row_y[{row_index}]",
                    row.y
                ));
            }
            for (rect_index, rect) in row.rules.iter().enumerate() {
                validate_rect(rect, &format!("{row_path}.rules[{rect_index}]"), errors);
            }
            for (cell_index, cell) in row.cells.iter().enumerate() {
                let cell_path = format!("{row_path}.cells[{cell_index}]");
                if cell.id.is_empty() {
                    errors.push(format!("{cell_path}: id is empty"));
                }
                if !finite(cell.x)
                    || !finite(cell.y)
                    || !finite(cell.w)
                    || !finite(cell.h)
                    || cell.w <= 0.0
                    || cell.h <= 0.0
                {
                    errors.push(format!(
                        "{cell_path}: geometry must be finite with positive width and height"
                    ));
                }
            }
            for (text_index, text) in row.texts.iter().enumerate() {
                let text_path = format!("{row_path}.texts[{text_index}]");
                if text.id.is_empty() {
                    errors.push(format!("{text_path}: id is empty"));
                }
                if !finite(text.x)
                    || !finite(text.baseline_y)
                    || !finite(text.baseline_offset_pt)
                    || text.scale_x.is_some_and(|scale| !finite(scale))
                {
                    errors.push(format!("{text_path}: text geometry must be finite"));
                }
                if text.style.is_empty() {
                    errors.push(format!("{text_path}: style is empty"));
                }
            }
        }
    }
}
