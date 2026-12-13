use serde::{Deserialize, Serialize};

use crate::bands::BandTemplateData;
use crate::derived::{DerivedJoinData, WriterRewriteData};

pub const SHEET_DATA_SCHEMA_VERSION: u32 = 1;
pub const IDENTITY_MATRIX: [f64; 6] = [1.0, 0.0, 0.0, 1.0, 0.0, 0.0];

pub(crate) fn identity_matrix() -> [f64; 6] {
    IDENTITY_MATRIX
}

/// The static, committed sheet: paper geometry, print rules, captions,
/// fillable cells and the writer joins that put values in those cells.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SheetData {
    pub schema_version: u32,
    pub slug: String,
    pub form_id: String,
    #[serde(default)]
    pub negative_style: NegativeStyle,
    pub papers: Vec<SheetPaperData>,
    pub writer_cells: WriterCellsData,
}

impl SheetData {
    pub fn from_json(json: &str) -> Result<Self, crate::SheetDataError> {
        let data: Self = serde_json::from_str(json)?;
        if data.schema_version != SHEET_DATA_SCHEMA_VERSION {
            return Err(crate::SheetDataError::SchemaVersion {
                found: data.schema_version,
                expected: SHEET_DATA_SCHEMA_VERSION,
            });
        }
        Ok(data)
    }

    pub fn to_json(&self) -> Result<String, crate::SheetDataError> {
        Ok(serde_json::to_string(self)?)
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NegativeStyle {
    #[default]
    Minus,
    Parentheses,
}

/// One printed sheet. Fixed forms usually have one; flow sheets grow over
/// their pages and any flow strips produced by the fill.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SheetPaperData {
    pub label: String,
    #[serde(default)]
    pub flow: bool,
    pub width: f64,
    pub height: f64,
    #[serde(default)]
    pub content_bottom: f64,
    pub pages: Vec<FormPageData>,
}

/// One form page. `transform` is the final form-page-to-paper affine after
/// the paper fit and page placement; every consumer uses it unchanged.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FormPageData {
    pub width: f64,
    pub height: f64,
    #[serde(default = "identity_matrix")]
    pub transform: [f64; 6],
    #[serde(default)]
    pub rules: Vec<RuleData>,
    #[serde(default)]
    pub captions: Vec<TextData>,
    #[serde(default)]
    pub cells: Vec<CellData>,
    /// Repeating-row bands on this form page, in source order. Band and row
    /// geometry is in this page's point frame except where a nested type
    /// documents row-relative coordinates.
    pub bands: Vec<BandTemplateData>,
}

/// A painted print rule in form-page points. The enum keeps the operation
/// kind explicit while preserving the source order in `FormPageData::rules`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum RuleData {
    Rect(RectRule),
    Path(PathRule),
    Image(ImageRule),
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RectRule {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
    #[serde(default)]
    pub fill: String,
    #[serde(default)]
    pub stroke: String,
    #[serde(default)]
    pub stroke_width: f64,
    #[serde(default = "identity_matrix")]
    pub matrix: [f64; 6],
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PathRule {
    pub d: String,
    #[serde(default)]
    pub fill: String,
    #[serde(default)]
    pub stroke: String,
    #[serde(default)]
    pub stroke_width: f64,
    #[serde(default)]
    pub fill_rule: String,
    #[serde(default = "identity_matrix")]
    pub matrix: [f64; 6],
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ImageRule {
    pub href: String,
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
    #[serde(default = "identity_matrix")]
    pub matrix: [f64; 6],
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TextAlign {
    #[default]
    Left,
    Center,
    Right,
}

/// A resolved text run in form-page points. Captions use this statically;
/// filled values use it inside `FilledTextRun` after the fill chooses the
/// final size and split.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TextData {
    #[serde(default)]
    pub id: String,
    pub text: String,
    pub x: f64,
    pub y: f64,
    #[serde(default)]
    pub w: f64,
    #[serde(default)]
    pub h: f64,
    pub face: String,
    pub size: f64,
    #[serde(default = "default_weight")]
    pub weight: u16,
    #[serde(default)]
    pub italic: bool,
    #[serde(default = "default_colour")]
    pub colour: String,
    #[serde(default)]
    pub align: TextAlign,
    #[serde(default)]
    pub mid_y: f64,
    #[serde(default)]
    pub origin: [f64; 2],
    #[serde(default = "identity_matrix")]
    pub transform: [f64; 6],
    #[serde(default)]
    pub letter_spacing: f64,
    #[serde(default)]
    pub word_spacing: f64,
    #[serde(default)]
    pub line_height: f64,
    #[serde(default)]
    pub wrap: bool,
}

fn default_weight() -> u16 {
    400
}

fn default_colour() -> String {
    "#000000".to_owned()
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CellKind {
    #[default]
    Field,
    Label,
    Mixed,
    Blank,
    Shaded,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FieldKind {
    #[default]
    Text,
    Comb,
}

/// The effective hit box SheetDoc exposes for a cell. Label and Rule 6 cells
/// can hit-test a smaller or derived box while keeping their raw geometry for
/// the fill and continuation layout.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct CellHitBox {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

/// A catalogued cell and the geometry its inputs need. `x/y/w/h` are the raw
/// cell box in form-page points. Direct inputs fill the cell box; comb inputs
/// fill their slot boxes. Non-fillable label/blank/shaded cells stay in the
/// data because overflow and continuation layout use their positions.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CellData {
    pub id: String,
    #[serde(default)]
    pub writer_key: String,
    #[serde(default)]
    pub field_name: String,
    pub kind: CellKind,
    #[serde(default)]
    pub fillable: bool,
    #[serde(default)]
    pub field_kind: Option<FieldKind>,
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
    #[serde(default)]
    pub hit_box: Option<CellHitBox>,
    #[serde(default)]
    pub inputs: Vec<InputData>,
    #[serde(default)]
    pub comb: Option<CombData>,
    #[serde(default)]
    pub comb_slots: Vec<CombSlotData>,
}

impl CellData {
    pub fn hit_box(&self) -> CellHitBox {
        self.hit_box.unwrap_or(CellHitBox {
            x: self.x,
            y: self.y,
            w: self.w,
            h: self.h,
        })
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CombData {
    #[serde(default)]
    pub capacity: Option<u32>,
    #[serde(default)]
    pub slots: Option<u32>,
    #[serde(default)]
    pub pitch: Option<f64>,
}

/// One comb slot. Its box is relative to the owning cell, as in the sheet.
/// `input` is `None` for a printed or caption-covered slot the fill cannot use.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CombSlotData {
    pub index: u32,
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
    pub input: Option<InputData>,
}

/// The geometry-independent input data the fill needs. `inset` is the input's
/// inset inside its cell or slot box `[top, right, bottom, left]`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct InputData {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub max_length: Option<u32>,
    #[serde(default)]
    pub inset: [f64; 4],
    pub style: InputStyle,
}

/// The field typeface and placement rules resolved from the sheet's font
/// classes and input style. Values may be shrunk by the fill; the final size
/// belongs to `FilledTextRun`, not here.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct InputStyle {
    pub face: String,
    pub size: f64,
    #[serde(default)]
    pub line_height: f64,
    #[serde(default)]
    pub letter_spacing: f64,
    #[serde(default = "default_weight")]
    pub weight: u16,
    #[serde(default)]
    pub italic: bool,
    #[serde(default = "default_colour")]
    pub colour: String,
    #[serde(default)]
    pub align: TextAlign,
    #[serde(default)]
    pub wrap: bool,
}

/// The writer-cell joins after every built-in and per-sheet merge. `html_id`
/// names are kept because they are the stable frozen-sheet cell ids.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct WriterCellsData {
    #[serde(default)]
    pub form_id: String,
    #[serde(default)]
    pub html_slug: String,
    #[serde(default)]
    pub rule: String,
    #[serde(default)]
    pub joins: Vec<TextJoin>,
    #[serde(default)]
    pub money_joins: Vec<MoneyJoin>,
    #[serde(default)]
    pub peso_joins: Vec<PesoJoin>,
    #[serde(default)]
    pub date_joins: Vec<DateJoin>,
    #[serde(default)]
    pub xbox_joins: Vec<XboxJoin>,
    /// Explicit derived writer values (donor/estate line, concat, short-date
    /// and tick semantics), the single source for those operations.
    pub derived_joins: Vec<DerivedJoinData>,
    /// Print-only rewrites applied before writer values are joined.
    pub rewrites: Vec<WriterRewriteData>,
    #[serde(default)]
    pub not_joined: Vec<NotJoined>,
    #[serde(default)]
    pub not_joined_cells: Vec<NotJoinedCell>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TextJoin {
    pub writer_key: String,
    pub html_ids: Vec<String>,
    #[serde(default)]
    pub catalog_id: Option<String>,
    #[serde(default)]
    pub printed: Option<String>,
    #[serde(default)]
    pub reason: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MoneyCells {
    pub peso_html_id: String,
    #[serde(default)]
    pub cent_html_id: Option<String>,
    #[serde(default)]
    pub decimal_html_id: Option<String>,
    #[serde(default)]
    pub point_slot: bool,
    #[serde(default)]
    pub peso_catalog_id: Option<String>,
    #[serde(default)]
    pub cent_catalog_id: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MoneyJoin {
    pub writer_key: String,
    pub cells: Vec<MoneyCells>,
    #[serde(default)]
    pub printed: Option<String>,
    #[serde(default)]
    pub reason: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PesoJoin {
    pub writer_key: String,
    pub html_ids: Vec<String>,
    #[serde(default)]
    pub printed: Option<String>,
    #[serde(default)]
    pub reason: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DateJoin {
    pub writer_key: String,
    pub mm_html_id: String,
    #[serde(default)]
    pub dd_html_id: Option<String>,
    pub yyyy_html_id: String,
    #[serde(default)]
    pub printed: Option<String>,
    #[serde(default)]
    pub reason: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct XboxJoin {
    pub writer_key: String,
    pub html_ids: Vec<String>,
    #[serde(default)]
    pub catalog_id: Option<String>,
    #[serde(default)]
    pub printed: Option<String>,
    #[serde(default)]
    pub reason: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NotJoined {
    pub writer_keys: Vec<String>,
    pub reason: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NotJoinedCell {
    pub html_id: String,
    pub reason: String,
}

/// The sheet after filling: the static geometry plus every final value run.
/// It is self-contained so layout never consults a fill map or another model.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FilledSheet {
    pub schema_version: u32,
    pub slug: String,
    pub form_id: String,
    pub papers: Vec<FilledPaper>,
}

impl FilledSheet {
    /// The unfilled form of static sheet data, ready for a fill to attach runs.
    pub fn empty(data: &SheetData) -> Self {
        Self {
            schema_version: data.schema_version,
            slug: data.slug.clone(),
            form_id: data.form_id.clone(),
            papers: data
                .papers
                .iter()
                .map(|paper| FilledPaper {
                    label: paper.label.clone(),
                    flow: paper.flow,
                    width: paper.width,
                    height: paper.height,
                    content_bottom: paper.content_bottom,
                    pages: paper
                        .pages
                        .iter()
                        .map(|page| FilledPage {
                            width: page.width,
                            height: page.height,
                            transform: page.transform,
                            rules: page.rules.clone(),
                            captions: page.captions.clone(),
                            cells: page
                                .cells
                                .iter()
                                .map(|cell| FilledCell {
                                    cell: cell.clone(),
                                    runs: Vec::new(),
                                })
                                .collect(),
                        })
                        .collect(),
                    strips: Vec::new(),
                })
                .collect(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FilledPaper {
    pub label: String,
    #[serde(default)]
    pub flow: bool,
    pub width: f64,
    pub height: f64,
    #[serde(default)]
    pub content_bottom: f64,
    pub pages: Vec<FilledPage>,
    /// Continuation, band, receipt and test-send strips. Lane A owns their
    /// production; the type is the stable seam the fill and layout share.
    #[serde(default)]
    pub strips: Vec<FlowStrip>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FilledPage {
    pub width: f64,
    pub height: f64,
    #[serde(default = "identity_matrix")]
    pub transform: [f64; 6],
    #[serde(default)]
    pub rules: Vec<RuleData>,
    #[serde(default)]
    pub captions: Vec<TextData>,
    #[serde(default)]
    pub cells: Vec<FilledCell>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FlowStripKind {
    Continuation,
    Band,
    Receipt,
    TestSend,
}

/// Where a flow strip prints. Continuation, band and receipt strips are
/// normally separate pages; a test-send strip overlays one existing form page.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum FlowPlacement {
    Page,
    Overlay { page_index: usize },
}

/// A self-contained flow strip. Geometry is in the strip's own points;
/// `transform` maps it into paper coordinates and already includes its
/// placement. Overlay `page_index` is an index in the owning paper's
/// `pages`, not in the final output page list.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FlowStrip {
    pub kind: FlowStripKind,
    #[serde(default)]
    pub id: String,
    pub placement: FlowPlacement,
    pub width: f64,
    pub height: f64,
    #[serde(default = "identity_matrix")]
    pub transform: [f64; 6],
    #[serde(default)]
    pub rules: Vec<RuleData>,
    #[serde(default)]
    pub captions: Vec<TextData>,
    #[serde(default)]
    pub cells: Vec<FilledCell>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FilledCell {
    #[serde(flatten)]
    pub cell: CellData,
    #[serde(default)]
    pub runs: Vec<FilledTextRun>,
}

/// One final printed value run. `input_id` and `slot_index` preserve the
/// fill's slot split; `text` carries the exact text printed in that run.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FilledTextRun {
    #[serde(default)]
    pub input_id: Option<String>,
    #[serde(default)]
    pub slot_index: Option<u32>,
    #[serde(flatten)]
    pub text: TextData,
}
