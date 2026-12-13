//! Repeating-row band and row-template data used by continuation filling.
//!
//! Unless a field says otherwise, coordinates and sizes are points in the
//! owning form page's frame, the same frame as `FormPageData::cells`.

use serde::{Deserialize, Serialize};

use crate::model::{CellData, CellKind};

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
    pub kind: CellKind,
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

/// The anonymous prototype row parsed from a `<template>` element. Cell `x`
/// values are form-page horizontal positions, but cell and slot `y` values are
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
