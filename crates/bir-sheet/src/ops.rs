use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::SheetDataError;
use crate::model::{
    CellData, ClipRect, FilledSheet, RectRule, RuleData, TextAlign, TextAnchor, TextData,
};

/// The self-contained raster image types both print painters support.
pub(crate) fn supported_image_mime(mime: &str) -> bool {
    matches!(
        mime.to_ascii_lowercase().as_str(),
        "image/png;base64" | "image/jpeg;base64" | "image/jpg;base64"
    )
}

/// ISO A4 in PostScript points, rounded to the same hundredths the HTML path
/// used. These remain the default paper constants; committed paper data may
/// name another positive size and layout honours that size.
pub const PAPER_WIDTH_PT: f64 = 595.28;
pub const PAPER_HEIGHT_PT: f64 = 841.89;
pub const SAFETY_PT: f64 = 10.0;

fn invalid_geometry(message: impl Into<String>) -> SheetDataError {
    SheetDataError::Validation(message.into())
}

fn positive_finite(value: f64) -> bool {
    value.is_finite() && value > 0.0
}

/// The device pixel the print lays a page's origin on: WebKit on a 2x Mac
/// display, two device pixels per 0.75 pt CSS pixel.
const DEVICE_PX_PT: f64 = 0.375;

/// Snap a page offset (the sheet's top padding, the centring margin) to the
/// device pixel grid the print lays it on.
pub(crate) fn snap_device_px(value: f64) -> f64 {
    (value / DEVICE_PX_PT).round() * DEVICE_PX_PT
}

/// The folio fit for one output paper: never enlarge, and keep the safety
/// inset inside the paper. All sizes are y-down points. Zero, negative and
/// non-finite sizes are data errors, never a silent scale.
pub fn fit_scale_for_paper(
    paper_width: f64,
    paper_height: f64,
    native_width: f64,
    native_height: f64,
) -> Result<f64, SheetDataError> {
    if !positive_finite(paper_width)
        || !positive_finite(paper_height)
        || !positive_finite(native_width)
        || !positive_finite(native_height)
        || paper_width <= 2.0 * SAFETY_PT
        || paper_height <= 2.0 * SAFETY_PT
    {
        return Err(invalid_geometry(format!(
            "fit geometry must be positive, finite and larger than the safety inset: paper {paper_width}x{paper_height}, page {native_width}x{native_height}"
        )));
    }
    Ok(((paper_width - 2.0 * SAFETY_PT) / native_width)
        .min((paper_height - 2.0 * SAFETY_PT) / native_height)
        .min(1.0))
}

/// The A4 form of the print_html folio fit.
pub fn fit_scale(native_width: f64, native_height: f64) -> Result<f64, SheetDataError> {
    fit_scale_for_paper(PAPER_WIDTH_PT, PAPER_HEIGHT_PT, native_width, native_height)
}

/// The affine of a native form page placed at `(x, y)` on an explicitly sized
/// paper and scaled by the page rule. Use `page_fit_transform` when the
/// standard contract placement is intended; explicit strip placement may use
/// this lower-level function directly.
pub fn fit_transform_for_paper(
    paper_width: f64,
    paper_height: f64,
    native_width: f64,
    native_height: f64,
    x: f64,
    y: f64,
) -> Result<[f64; 6], SheetDataError> {
    let scale = fit_scale_for_paper(paper_width, paper_height, native_width, native_height)?;
    if !x.is_finite() || !y.is_finite() {
        return Err(invalid_geometry("page placement must be finite"));
    }
    Ok([scale, 0.0, 0.0, scale, x, y])
}

/// The A4 convenience form of `fit_transform_for_paper`.
pub fn fit_transform(
    native_width: f64,
    native_height: f64,
    x: f64,
    y: f64,
) -> Result<[f64; 6], SheetDataError> {
    fit_transform_for_paper(
        PAPER_WIDTH_PT,
        PAPER_HEIGHT_PT,
        native_width,
        native_height,
        x,
        y,
    )
}

/// The writer-visible part of the outer `.sheet`, expressed in the source
/// coordinate frame of a scale/translate strip transform. The HTML writer's
/// continuation pages use `height:auto;overflow:visible`, so the only outer
/// clip is the A4 sheet box: its right edge is the paper width and its bottom
/// edge is one point above the physical paper bottom (`height:840.89` on an
/// 841.89 pt page), while the page itself carries the 10 pt safety inset.
/// Returning the inverse in source units is what lets native flow output keep
/// the writer's overflow geometry unchanged while clipping ink in the same
/// place. A rotated or skewed strip has no axis-aligned source rectangle, so
/// this affine-only seam declines it rather than silently clipping elsewhere.
pub fn writer_visible_clip_rect(transform: [f64; 6]) -> Option<ClipRect> {
    if !transform.iter().all(|value| value.is_finite()) {
        return None;
    }
    let [a, b, c, d, e, f] = transform;
    if a <= 0.0 || d <= 0.0 || b.abs() > 1e-9 || c.abs() > 1e-9 {
        return None;
    }
    let x0 = -e / a;
    let y0 = -f / d;
    let x1 = (PAPER_WIDTH_PT - e) / a;
    let y1 = (PAPER_HEIGHT_PT - 1.0 - f) / d;
    if x1 <= x0 || y1 <= y0 {
        return None;
    }
    Some(ClipRect {
        x: x0,
        y: y0,
        w: x1 - x0,
        h: y1 - y0,
    })
}

/// The standard page placement from the HTML print path: horizontally centred
/// on the paper (clamped at the left edge) and 10 points from the paper top.
/// The returned affine maps y-down form-page coordinates into y-down paper
/// coordinates.
pub fn page_fit_transform(
    paper_width: f64,
    paper_height: f64,
    native_width: f64,
    native_height: f64,
) -> Result<[f64; 6], SheetDataError> {
    fit_scale_for_paper(paper_width, paper_height, native_width, native_height)?;
    let paper_width32 = paper_width as f32;
    let paper_height32 = paper_height as f32;
    let native_width32 = native_width as f32;
    let native_height32 = native_height as f32;
    if ![
        paper_width32,
        paper_height32,
        native_width32,
        native_height32,
    ]
    .iter()
    .all(|value| value.is_finite() && *value > 0.0)
    {
        return Err(invalid_geometry(
            "page fit geometry must be finite in the writer's f32 arithmetic",
        ));
    }
    // Mirror bir-print/src/print_html.rs::fit_scale exactly: the writer does
    // this arithmetic in f32 before serialising the CSS number.
    let safety32 = SAFETY_PT as f32;
    let raw_scale = ((paper_width32 - 2.0 * safety32) / native_width32)
        .min((paper_height32 - 2.0 * safety32) / native_height32)
        .min(1.0);
    let scale = round_css_rule4(f64::from(raw_scale));
    // print_html.rs centres with the unrounded f32 scale, then serialises the
    // margin itself to the same four CSS decimals as the scale.
    let raw_left = ((paper_width32 - native_width32 * raw_scale) / 2.0).max(0.0);
    let left = snap_device_px(round_css_rule4(f64::from(raw_left)));
    Ok([scale, 0.0, 0.0, scale, left, snap_device_px(SAFETY_PT)])
}

fn round_css_rule4(value: f64) -> f64 {
    format!("{value:.4}")
        .parse()
        .expect("finite CSS rule number")
}

/// Matrix multiplication for `[a,b,c,d,e,f]` affine matrices: `outer * inner`.
pub fn multiply(outer: [f64; 6], inner: [f64; 6]) -> [f64; 6] {
    [
        outer[0] * inner[0] + outer[2] * inner[1],
        outer[1] * inner[0] + outer[3] * inner[1],
        outer[0] * inner[2] + outer[2] * inner[3],
        outer[1] * inner[2] + outer[3] * inner[3],
        outer[0] * inner[4] + outer[2] * inner[5] + outer[4],
        outer[1] * inner[4] + outer[3] * inner[5] + outer[5],
    ]
}

fn translation(x: f64, y: f64) -> [f64; 6] {
    [1.0, 0.0, 0.0, 1.0, x, y]
}

/// The transform of a text run about its explicit pivot, in the same order the
/// canvas applies it. `pivot` is relative to the run box's top-left and has no
/// effect on where the text baseline or middle anchor is painted.
pub fn text_transform(text: &TextData) -> [f64; 6] {
    let ox = text.x + text.pivot[0];
    let oy = text.y + text.pivot[1];
    multiply(
        multiply(translation(ox, oy), text.transform),
        translation(-ox, -oy),
    )
}

/// One output page after the paper rule. `size_pt` is the physical paper size
/// in y-down points, copied from the filled sheet's paper data.
#[derive(Clone, PartialEq, Serialize, Deserialize)]
pub struct PageOps {
    pub size_pt: [f64; 2],
    pub ops: Vec<Op>,
}

/// A drawing operation. Geometry fields are in the operation's source
/// coordinate system, whose origin is the top-left of that source and whose y
/// axis points down; `matrix` maps that system into y-down paper coordinates
/// with the same origin direction. Page fit, page placement and element
/// transforms are already folded into it.
#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
#[non_exhaustive]
pub enum Op {
    Rect(RectOp),
    Path(PathOp),
    Image(ImageOp),
    Text(TextOp),
    Clip(ClipOp),
    PopClip,
}

/// A rectangular group clip. Its coordinates are in the same source frame as
/// the strip children it surrounds; `matrix` maps that frame into paper
/// coordinates. Painters apply the clip before painting the following
/// operations and remove it at `PopClip`, after each child's own alignment,
/// wrapping and transform have been resolved.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct ClipOp {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
    pub matrix: [f64; 6],
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct RectOp {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
    pub fill: String,
    pub stroke: String,
    pub stroke_width: f64,
    pub matrix: [f64; 6],
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct PathOp {
    pub d: String,
    pub fill: String,
    pub stroke: String,
    pub stroke_width: f64,
    pub fill_rule: String,
    pub matrix: [f64; 6],
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct ImageOp {
    pub href: String,
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
    pub matrix: [f64; 6],
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct TextSpacing {
    /// Extra spacing after each glyph, in points.
    pub letter: f64,
    /// Extra spacing after each word separator, in points.
    pub word: f64,
}

/// `x` is the untransformed horizontal anchor `align` names: the left edge,
/// centre, right edge or justified box. `anchor_y` is the untransformed
/// vertical position named by `anchor` (alphabetic baseline or content-box
/// middle), independent of `pivot`. A painter transforms those points and the
/// glyph coordinate system by `matrix`; `size`, `line_height` and `spacing`
/// stay in untransformed source points. `pivot` is the absolute source-frame
/// transform pivot, recorded so consumers can audit the folded matrix.
///
/// Positive `w` and `h` are the horizontal-alignment and layout box in the
/// untransformed source frame. When `clip` is true, glyphs outside that box are
/// clipped after horizontal alignment and wrapping, then the clip is
/// transformed with the run. `box_x` and `box_y` are the box's untransformed
/// left and top, carried separately from the alignment anchor and `anchor_y`
/// so every boxed run can still be clipped. Width and height are either
/// positive together or zero together; a zero box is valid for any unclipped
/// run.
/// `line_height` zero means the face's natural line height. `wrap` controls
/// whether lines wrap inside the content box before any fill-side shrinking;
/// `Justify` justifies every wrapped line except the last to that box width.
#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct TextOp {
    pub face: String,
    pub size: f64,
    pub weight: u16,
    pub italic: bool,
    pub x: f64,
    pub box_x: f64,
    pub box_y: f64,
    pub anchor_y: f64,
    pub anchor: TextAnchor,
    pub pivot: [f64; 2],
    pub w: f64,
    pub h: f64,
    pub align: TextAlign,
    pub matrix: [f64; 6],
    pub spacing: TextSpacing,
    pub line_height: f64,
    pub wrap: bool,
    pub clip: bool,
    /// Whether the source run needs glyph fallback beyond its nominal face.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub font_fallback: bool,
    pub colour: String,
    pub text: String,
}

impl std::fmt::Debug for PageOps {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PageOps")
            .field("size_pt", &self.size_pt)
            .field("ops", &self.ops)
            .finish()
    }
}

impl std::fmt::Debug for Op {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Rect(op) => f.debug_tuple("Rect").field(op).finish(),
            Self::Path(op) => f.debug_tuple("Path").field(op).finish(),
            Self::Image(op) => f.debug_tuple("Image").field(op).finish(),
            Self::Text(op) => f.debug_tuple("Text").field(op).finish(),
            Self::Clip(op) => f.debug_tuple("Clip").field(op).finish(),
            Self::PopClip => f.write_str("PopClip"),
        }
    }
}

impl std::fmt::Debug for TextOp {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("TextOp")
            .field("face", &self.face)
            .field("size", &self.size)
            .field("weight", &self.weight)
            .field("italic", &self.italic)
            .field("x", &self.x)
            .field("box_x", &self.box_x)
            .field("box_y", &self.box_y)
            .field("anchor_y", &self.anchor_y)
            .field("anchor", &self.anchor)
            .field("pivot", &self.pivot)
            .field("w", &self.w)
            .field("h", &self.h)
            .field("align", &self.align)
            .field("matrix", &self.matrix)
            .field("spacing", &self.spacing)
            .field("line_height", &self.line_height)
            .field("wrap", &self.wrap)
            .field("clip", &self.clip)
            .field("font_fallback", &self.font_fallback)
            .field("colour", &self.colour)
            .field("text", &crate::model::RedactedText(&self.text))
            .finish()
    }
}

fn text_op(text: &TextData, page_matrix: [f64; 6]) -> Op {
    Op::Text(TextOp {
        face: text.face.clone(),
        size: text.size,
        weight: text.weight,
        italic: text.italic,
        x: match text.align {
            TextAlign::Left | TextAlign::Justify => text.x,
            TextAlign::Center => text.x + text.w / 2.0,
            TextAlign::Right => text.x + text.w,
        },
        box_x: text.x,
        box_y: text.y,
        anchor_y: text.anchor_y,
        anchor: text.anchor,
        pivot: [text.x + text.pivot[0], text.y + text.pivot[1]],
        w: text.w,
        h: text.h,
        align: text.align,
        matrix: multiply(page_matrix, text_transform(text)),
        spacing: TextSpacing {
            letter: text.letter_spacing,
            word: text.word_spacing,
        },
        line_height: text.line_height,
        wrap: text.wrap,
        clip: text.clip,
        font_fallback: text.font_fallback,
        colour: text.colour.clone(),
        text: text.text.clone(),
    })
}

/// CSS pixels per point.
const PX_PER_PT: f64 = 4.0 / 3.0;
/// Where the print engine's rounding of a value baseline falls, in CSS pixels
/// (measured on 27,000 values in today's printed documents, macOS print).
const VALUE_BASELINE_ROUNDING_PX: f64 = 0.16;

/// A value run placed the way the print engine places a flex-centred field
/// value: on whole CSS pixels of its own frame. That is the form page's (or
/// flow strip's) sheet-data frame, before its fit transform onto the paper:
/// the print engine lays the form out there and scales the laid-out page. The
/// line box is a whole number of pixels high and centred in the field box, the
/// baseline sits a whole number of pixels into the line box (rounded font
/// ascent and descent), and the result rounds to a whole pixel with a
/// threshold set by where the sheet starts in the printed document
/// (`document_top`: the summed height, in points, of the output pages before
/// it). The threshold repeats with every whole pixel of `document_top`, so a
/// value lands less than one pixel from its exact place on any sheet.
///
/// Runs that are not middle-anchored single lines (a wrapped or two-line value
/// has more than one baseline), are transformed, or have no line height keep
/// their exact placement.
fn value_on_pixel_grid(text: &TextData, document_top: f64) -> TextData {
    if !sits_on_pixel_grid(text) {
        return text.clone();
    }
    let baseline_px = line_box_baseline_px(&text.face, text.size, text.line_height, text.y, text.h);
    let threshold = ((document_top * PX_PER_PT).fract() + VALUE_BASELINE_ROUNDING_PX).fract();
    let snapped_px = (baseline_px - threshold).ceil();
    // Painters put a middle anchor's baseline (ascent - descent) / 2 below it.
    let mut placed = text.clone();
    placed.anchor_y = snapped_px / PX_PER_PT - middle_anchor_drop(text);
    placed
}

/// Whether `value_on_pixel_grid` places the run: a middle-anchored single
/// line with a line height, in its frame's own axes (its digits may be
/// narrower than the face's).
fn sits_on_pixel_grid(text: &TextData) -> bool {
    text.anchor == TextAnchor::Middle
        && text.transform[1..] == crate::model::IDENTITY_MATRIX[1..]
        && !text.wrap
        && !text.text.contains('\n')
        && (text.line_height * PX_PER_PT).floor() > 0.0
        && text.size > 0.0
}

/// The face's ascent, descent and units per em.
fn vertical_metrics(text: &TextData) -> (f64, f64, f64) {
    face_vertical_metrics(&text.face)
}

fn face_vertical_metrics(face: &str) -> (f64, f64, f64) {
    match face {
        "Tinos" => (1825.0, 443.0, 2048.0),
        _ => (1854.0, 434.0, 2048.0),
    }
}

/// Where the print engine puts the baseline of a one-line value in the field
/// box `y..y + h` before it rounds to a whole pixel, in CSS pixels: the line
/// box is a whole number of pixels high and centred in the field box, and the
/// baseline sits a whole number of pixels into it.
fn line_box_baseline_px(face: &str, size: f64, line_height: f64, y: f64, h: f64) -> f64 {
    let line_px = (line_height * PX_PER_PT).floor();
    let (ascent, descent, units) = face_vertical_metrics(face);
    let size_px = size * PX_PER_PT;
    let ascent_px = (ascent / units * size_px).round();
    let descent_px = (descent / units * size_px).round();
    let top_px = y * PX_PER_PT;
    let box_px = h * PX_PER_PT;
    top_px
        + (box_px - line_px) / 2.0
        + ((line_px - (ascent_px + descent_px)) / 2.0).floor()
        + ascent_px
}

/// The baseline of a one-line value in the field box `y..y + h`, in points,
/// before the pixel grid moves it by less than one CSS pixel.
pub(crate) fn value_baseline_before_rounding(
    face: &str,
    size: f64,
    line_height: f64,
    y: f64,
    h: f64,
) -> f64 {
    line_box_baseline_px(face, size, line_height, y, h) / PX_PER_PT
}

/// The lowest place the baseline of a value run can print, in points of its
/// frame: a value on the pixel grid lands less than one CSS pixel under its
/// exact place, wherever its sheet starts in the printed document.
pub(crate) fn lowest_value_baseline(text: &TextData) -> f64 {
    if sits_on_pixel_grid(text) {
        let exact = line_box_baseline_px(&text.face, text.size, text.line_height, text.y, text.h);
        (exact + 1.0) / PX_PER_PT
    } else {
        value_baseline(text)
    }
}

/// The baseline of a value run where it stands, in points of its frame.
pub(crate) fn value_baseline(text: &TextData) -> f64 {
    match text.anchor {
        TextAnchor::Baseline => text.anchor_y,
        TextAnchor::Middle => text.anchor_y + middle_anchor_drop(text),
    }
}

/// How far the outline of the lowest of `marks` reaches under the baseline
/// of `text`, in points of its frame.
pub(crate) fn ink_under_baseline(text: &TextData, marks: &str) -> f64 {
    let font = caption_font(&text.face, text.weight, text.italic);
    let face = font.measures(text.size);
    marks
        .chars()
        .filter_map(|mark| {
            let bounds = face.glyphs.bounds(face.charmap.map(mark)?)?;
            Some(-f64::from(bounds.y_min) * face.unit)
        })
        .fold(0.0, f64::max)
}

/// How far the outline of the tallest of `marks` reaches over the baseline
/// of `text`, in points of its frame.
pub(crate) fn ink_over_baseline(text: &TextData, marks: &str) -> f64 {
    let font = caption_font(&text.face, text.weight, text.italic);
    let face = font.measures(text.size);
    marks
        .chars()
        .filter_map(|mark| {
            let bounds = face.glyphs.bounds(face.charmap.map(mark)?)?;
            Some(f64::from(bounds.y_max) * face.unit)
        })
        .fold(0.0, f64::max)
}

/// The least white between the ink of a one-line value and the line drawn
/// under its box, in points of its frame.
pub(crate) const VALUE_INK_CLEAR_PT: f64 = 0.25;
/// The thickest line a form rules a row with: the frame of 2550M.
const ROW_LINE_MAX_PT: f64 = 2.0;
/// How far from the edge of a box its line is drawn at most, outside it or
/// (the heavy rule along the foot of a box) inside it.
const ROW_LINE_REACH_PT: f64 = 2.0;
/// No character of a value reaches deeper under its baseline than this part
/// of its type size.
const DEEPEST_INK_EMS: f64 = 0.3;
/// No character of a value reaches higher over its baseline than this part of
/// its type size.
const TALLEST_INK_EMS: f64 = 1.0;

/// The black horizontal lines among the rules of one page or strip.
pub(crate) fn row_lines(rules: &[RuleData]) -> Vec<&RectRule> {
    rules
        .iter()
        .filter_map(|rule| match rule {
            RuleData::Rect(rect) => Some(rect),
            _ => None,
        })
        .filter(|rect| {
            rect.fill.eq_ignore_ascii_case("#000000")
                && rect.h > 0.0
                && rect.h <= ROW_LINE_MAX_PT
                && rect.w > 4.0 * rect.h
                && rect.matrix == crate::model::IDENTITY_MATRIX
        })
        .collect()
}

/// Whether `line` runs along at least half the width of `cell`.
fn runs_along(line: &RectRule, cell: &CellData) -> bool {
    (line.x + line.w).min(cell.x + cell.w) - line.x.max(cell.x) >= cell.w / 2.0
}

/// The top and thickness of the line drawn under `cell`: the nearest of
/// `lines` from the middle of the box down to just under it.
pub(crate) fn line_under(lines: &[&RectRule], cell: &CellData) -> Option<(f64, f64)> {
    lines
        .iter()
        .filter(|line| {
            runs_along(line, cell)
                && line.y >= cell.y + cell.h / 2.0
                && line.y <= cell.y + cell.h + ROW_LINE_REACH_PT
        })
        .map(|line| (line.y, line.h))
        .min_by(|a, b| a.0.total_cmp(&b.0))
}

/// The top of the line `cell` stands on: the line under it (`line_under`)
/// where that is drawn along the foot of the box. A line higher in the box
/// is a writing line inside it.
pub(crate) fn line_under_box(lines: &[&RectRule], cell: &CellData) -> Option<f64> {
    line_under(lines, cell)
        .filter(|(top, thickness)| top + thickness >= cell.y + cell.h - ROW_LINE_REACH_PT)
        .map(|(top, _)| top)
}

/// The lower edge of the line drawn over `cell`: the nearest of `lines`
/// from just over the box down to its middle.
pub(crate) fn line_over(lines: &[&RectRule], cell: &CellData) -> Option<f64> {
    lines
        .iter()
        .filter(|line| {
            runs_along(line, cell)
                && line.y + line.h <= cell.y + cell.h / 2.0
                && line.y + line.h >= cell.y - ROW_LINE_REACH_PT
        })
        .map(|line| line.y + line.h)
        .max_by(f64::total_cmp)
}

/// The largest type `text` can print in between two lines `white` points
/// apart: its own ink, and that of any digit or comma, keeps
/// `VALUE_INK_CLEAR_PT` from both.
pub(crate) fn largest_type_between_lines(text: &TextData, white: f64) -> f64 {
    if white >= (TALLEST_INK_EMS + DEEPEST_INK_EMS) * text.size + 2.0 * VALUE_INK_CLEAR_PT {
        return text.size;
    }
    let marks = format!("0123456789,{}", text.text);
    let ink = ink_over_baseline(text, &marks) + ink_under_baseline(text, &marks);
    (text.size * (white - 2.0 * VALUE_INK_CLEAR_PT) / ink).min(text.size)
}

/// How far `text` can rise in `cell`: its top ink stays inside the box and
/// `VALUE_INK_CLEAR_PT` under the line over it.
fn room_over(lines: &[&RectRule], cell: &CellData, text: &TextData) -> f64 {
    let ceiling =
        line_over(lines, cell).map_or(cell.y, |line| (line + VALUE_INK_CLEAR_PT).max(cell.y));
    (value_baseline(text) - ink_over_baseline(text, &text.text) - ceiling).max(0.0)
}

/// How far `text` can sink in `cell`: its lowest ink stays inside the box and
/// `VALUE_INK_CLEAR_PT` over the line under it.
fn room_under(lines: &[&RectRule], cell: &CellData, text: &TextData) -> f64 {
    let foot = cell.y + cell.h;
    let floor =
        line_under_box(lines, cell).map_or(foot, |line| (line - VALUE_INK_CLEAR_PT).min(foot));
    (floor - value_baseline(text) - ink_under_baseline(text, &text.text)).max(0.0)
}

/// Moves the values of a table row whose ink would come nearer than
/// `VALUE_INK_CLEAR_PT` to the line under its box: the one-line values of
/// the row rise together by what the row lacks, so they keep one baseline,
/// and no further than the top ink of each stays in its box and the same
/// distance under the line over it. A row whose ink runs into the line over
/// it sinks the same way. No line or type size changes. A value over a
/// writing line inside its box stands where the fill put it.
fn move_rows_clear_of_their_lines(
    placed: &mut [Vec<TextData>],
    cells: &[crate::model::FilledCell],
    rules: &[RuleData],
    matrix: [f64; 6],
) {
    let lines = row_lines(rules);
    if lines.is_empty() {
        return;
    }
    // row top -> (the cell's height on paper, the cell)
    let mut tops: BTreeMap<i64, Vec<(f64, usize)>> = BTreeMap::new();
    for (cell_index, cell) in cells.iter().enumerate() {
        if placed[cell_index].iter().any(sits_on_pixel_grid) {
            let top = ((matrix[3] * cell.cell.y + matrix[5]) * 2.0).round() as i64;
            tops.entry(top)
                .or_default()
                .push((matrix[3] * cell.cell.h, cell_index));
        }
    }
    for mut row_cells in tops.into_values() {
        row_cells.sort_by(|a, b| a.0.total_cmp(&b.0));
        for row in row_cells.chunk_by(|lower, taller| taller.0 - lower.0 <= ROW_HEIGHT_REACH_PT) {
            let (mut lack, mut hidden) = (0.0_f64, 0.0_f64);
            for &(_, cell_index) in row {
                let cell = &cells[cell_index].cell;
                if let Some(line) = line_over(&lines, cell) {
                    for text in placed[cell_index]
                        .iter()
                        .filter(|text| sits_on_pixel_grid(text))
                    {
                        let white = value_baseline(text) - line;
                        if white < TALLEST_INK_EMS * text.size {
                            hidden = hidden.max(ink_over_baseline(text, &text.text) - white);
                        }
                    }
                }
                let Some(line) = line_under_box(&lines, cell) else {
                    continue;
                };
                for text in placed[cell_index]
                    .iter()
                    .filter(|text| sits_on_pixel_grid(text))
                {
                    let white = line - value_baseline(text);
                    if white < VALUE_INK_CLEAR_PT + DEEPEST_INK_EMS * text.size {
                        let ink = ink_under_baseline(text, &text.text);
                        lack = lack.max(VALUE_INK_CLEAR_PT - (white - ink));
                    }
                }
            }
            let room = |of: fn(&[&RectRule], &CellData, &TextData) -> f64| {
                row.iter()
                    .flat_map(|&(_, cell_index)| {
                        let (cell, lines) = (&cells[cell_index].cell, &lines);
                        placed[cell_index]
                            .iter()
                            .filter(|text| sits_on_pixel_grid(text))
                            .map(move |text| of(lines, cell, text))
                    })
                    .fold(f64::INFINITY, f64::min)
            };
            let down = if lack > 0.0 {
                -lack.min(room(room_over))
            } else if hidden > 0.0 {
                (hidden + VALUE_INK_CLEAR_PT).min(room(room_under))
            } else {
                continue;
            };
            for &(_, cell_index) in row {
                for text in &mut placed[cell_index] {
                    if sits_on_pixel_grid(text) {
                        text.anchor_y += down;
                    }
                }
            }
        }
    }
}

/// Opens the box of a one-line value to its ink, as far as its cell goes: the
/// box leaves a margin inside the lines of its row, and painters clip to it,
/// which in a low row would take the top off the value.
fn open_boxes_to_their_ink(placed: &mut [Vec<TextData>], cells: &[crate::model::FilledCell]) {
    for (texts, cell) in placed.iter_mut().zip(cells) {
        let (cell_top, cell_foot) = (cell.cell.y, cell.cell.y + cell.cell.h);
        for text in texts {
            let baseline = value_baseline(text);
            let foot = text.y + text.h;
            let near = baseline - TALLEST_INK_EMS * text.size < text.y
                || baseline + DEEPEST_INK_EMS * text.size > foot;
            if !near || !text.clip || !sits_on_pixel_grid(text) {
                continue;
            }
            let top = (baseline - ink_over_baseline(text, &text.text))
                .max(cell_top)
                .min(text.y);
            let foot = (baseline + ink_under_baseline(text, &text.text))
                .min(cell_foot)
                .max(foot);
            (text.y, text.h) = (top, foot - top);
        }
    }
}

/// How far below a middle anchor painters put the run's baseline.
fn middle_anchor_drop(text: &TextData) -> f64 {
    let (ascent, descent, units) = vertical_metrics(text);
    text.size * (ascent - descent) / (2.0 * units)
}

/// The farthest a value moves to share its row's baseline, in CSS pixels.
const ROW_BASELINE_REACH_PX: i64 = 2;

/// The most the boxes of one table row differ in height, in points on paper.
const ROW_HEIGHT_REACH_PT: f64 = 1.0;

/// The value runs of one form page or flow strip, cell by cell in paint
/// order: each on the pixel grid (`value_on_pixel_grid`), and single-line
/// values of one size in one table row on one baseline.
///
/// A table row is the cells that share one top on paper, to half a point,
/// with heights within a point of each other: the boxes of one row are not
/// always drawn to one height (2550M draws the first group of its TIN
/// shorter than the other three). Each cell rounds its own value onto the
/// grid from its own field box and line height, so neighbours can land a
/// pixel or two apart; those within reach move to the baseline most cells of
/// the row sit on (the upper one when cells split evenly). A value farther
/// away sits in a different part of its cell and stays.
///
/// Last, a row whose ink would come nearer than `VALUE_INK_CLEAR_PT` to the
/// line drawn under its boxes (among `rules`) rises by what it lacks, and one
/// whose ink runs into the line over them sinks
/// (`move_rows_clear_of_their_lines`), off the grid: it ends less than one
/// pixel from its exact place. The box of a value then opens to its ink
/// (`open_boxes_to_their_ink`).
fn placed_values(
    cells: &[crate::model::FilledCell],
    rules: &[RuleData],
    matrix: [f64; 6],
    document_top: f64,
) -> Vec<Vec<TextData>> {
    let mut placed: Vec<Vec<TextData>> = cells
        .iter()
        .map(|cell| {
            cell.runs
                .iter()
                .map(|run| value_on_pixel_grid(&run.text, document_top))
                .collect()
        })
        .collect();
    let half_points = |value: f64| (value * 2.0).round() as i64;
    let baseline_px =
        |text: &TextData| ((text.anchor_y + middle_anchor_drop(text)) * PX_PER_PT).round() as i64;
    /// A value run: its cell's height on paper, its cell and its run.
    type RowRun = (f64, usize, usize);
    // (top, type size) -> the runs of the cells with that top
    let mut tops: BTreeMap<(i64, i64), Vec<RowRun>> = BTreeMap::new();
    for (cell_index, cell) in cells.iter().enumerate() {
        let top = half_points(matrix[3] * cell.cell.y + matrix[5]);
        let height = matrix[3] * cell.cell.h;
        for (run_index, text) in placed[cell_index].iter().enumerate() {
            if sits_on_pixel_grid(text) {
                let size = (text.size * 100.0).round() as i64;
                tops.entry((top, size))
                    .or_default()
                    .push((height, cell_index, run_index));
            }
        }
    }
    for mut runs in tops.into_values() {
        runs.sort_by(|a, b| a.0.total_cmp(&b.0));
        for row in runs.chunk_by(|lower, taller| taller.0 - lower.0 <= ROW_HEIGHT_REACH_PT) {
            let mut cells_on: BTreeMap<i64, BTreeSet<usize>> = BTreeMap::new();
            for &(_, cell_index, run_index) in row {
                cells_on
                    .entry(baseline_px(&placed[cell_index][run_index]))
                    .or_default()
                    .insert(cell_index);
            }
            let Some(shared) = cells_on
                .iter()
                .max_by_key(|(baseline, cells)| (cells.len(), std::cmp::Reverse(**baseline)))
                .map(|(baseline, _)| *baseline)
            else {
                continue;
            };
            for &(_, cell_index, run_index) in row {
                let text = &mut placed[cell_index][run_index];
                let step = shared - baseline_px(text);
                if step != 0 && step.abs() <= ROW_BASELINE_REACH_PX {
                    text.anchor_y += step as f64 / PX_PER_PT;
                }
            }
        }
    }
    move_rows_clear_of_their_lines(&mut placed, cells, rules, matrix);
    open_boxes_to_their_ink(&mut placed, cells);
    placed
}

fn clip_op(clip: ClipRect, strip_matrix: [f64; 6]) -> Op {
    Op::Clip(ClipOp {
        x: clip.x,
        y: clip.y,
        w: clip.w,
        h: clip.h,
        matrix: strip_matrix,
    })
}

/// The thickest filled rectangle that is still a line (a border, rule, comb
/// tick or divider) rather than an area fill, in source points.
const LINE_MAX_PT: f64 = 2.0;
/// Pieces thinner than this are rounding residue, not ink.
const PIECE_MIN_PT: f64 = 1e-4;

fn paints(colour: &str) -> bool {
    !colour.is_empty() && colour != "none"
}

/// The red, green and blue of an `#rgb` or `#rrggbb` colour: the opaque
/// colours committed sheets use. Any other colour is not known to be opaque.
pub(crate) fn rgb(colour: &str) -> Option<[u8; 3]> {
    let hex = colour.strip_prefix('#')?;
    let channel = |i: usize, n: usize| {
        u8::from_str_radix(&hex[i * n..i * n + n], 16)
            .ok()
            .map(|v| if n == 1 { v * 17 } else { v })
    };
    match hex.len() {
        3 => Some([channel(0, 1)?, channel(1, 1)?, channel(2, 1)?]),
        6 => Some([channel(0, 2)?, channel(1, 2)?, channel(2, 2)?]),
        _ => None,
    }
}

fn same_colour(a: &str, b: &str) -> bool {
    matches!((rgb(a), rgb(b)), (Some(a), Some(b)) if a == b)
}

/// A filled, unstroked rectangle in a known opaque colour that is thin and
/// long: a border, rule, comb tick or divider.
fn is_line(rule: &RectRule) -> bool {
    let thin = rule.w.min(rule.h);
    let long = rule.w.max(rule.h);
    rgb(&rule.fill).is_some()
        && !paints(&rule.stroke)
        && thin > 0.0
        && thin <= LINE_MAX_PT
        && long >= 2.0 * thin
}

/// Page-space bounds (x0, y0, x1, y1) of what a rule can paint.
type Bounds = [f64; 4];

const EVERYWHERE: Bounds = [
    f64::NEG_INFINITY,
    f64::NEG_INFINITY,
    f64::INFINITY,
    f64::INFINITY,
];

fn page_bounds(local: kurbo::Rect, matrix: [f64; 6], stroke_width: f64) -> Bounds {
    let local = local.abs().inflate(stroke_width / 2.0, stroke_width / 2.0);
    let page = kurbo::Affine::new(matrix).transform_rect_bbox(local);
    [page.x0, page.y0, page.x1, page.y1]
}

fn rect_bounds(rect: &RectRule) -> Bounds {
    let stroke = if paints(&rect.stroke) {
        rect.stroke_width
    } else {
        0.0
    };
    page_bounds(
        kurbo::Rect::new(rect.x, rect.y, rect.x + rect.w, rect.y + rect.h),
        rect.matrix,
        stroke,
    )
}

/// What a rule painted after a line does to it.
enum Cover<'a> {
    /// Paints nothing.
    Nothing,
    /// An unstroked rectangle in a known opaque colour: its exact area.
    Rect(&'a RectRule, Bounds),
    /// A path painted in one known opaque colour: only its bounds are known,
    /// and over a line of that colour it changes no ink.
    OneColour(&'a str, Bounds),
    /// Anything else that paints (a path of two colours, an image, a stroked
    /// or non-opaque rectangle): only its bounds are known.
    Other(Bounds),
}

fn cover_of(rule: &RuleData) -> Cover<'_> {
    match rule {
        RuleData::Rect(rect) if rgb(&rect.fill).is_some() && !paints(&rect.stroke) => {
            Cover::Rect(rect, rect_bounds(rect))
        }
        RuleData::Rect(rect) if paints(&rect.fill) || paints(&rect.stroke) => {
            Cover::Other(rect_bounds(rect))
        }
        RuleData::Rect(_) => Cover::Nothing,
        RuleData::Path(path) => {
            let stroke = if paints(&path.stroke) {
                path.stroke_width
            } else {
                0.0
            };
            if !paints(&path.fill) && stroke <= 0.0 {
                return Cover::Nothing;
            }
            let bounds = kurbo::BezPath::from_svg(&path.d)
                .map(|shape| page_bounds(kurbo::Shape::bounding_box(&shape), path.matrix, stroke))
                .unwrap_or(EVERYWHERE);
            match (paints(&path.fill), stroke > 0.0) {
                (true, false) if rgb(&path.fill).is_some() => Cover::OneColour(&path.fill, bounds),
                (false, true) if rgb(&path.stroke).is_some() => {
                    Cover::OneColour(&path.stroke, bounds)
                }
                (true, true) if same_colour(&path.fill, &path.stroke) => {
                    Cover::OneColour(&path.fill, bounds)
                }
                _ => Cover::Other(bounds),
            }
        }
        RuleData::Image(image) => Cover::Other(page_bounds(
            kurbo::Rect::new(image.x, image.y, image.x + image.w, image.y + image.h),
            image.matrix,
            0.0,
        )),
    }
}

/// `piece` without the part `cover` paints over, as up to four rectangles.
fn subtract(piece: &RectRule, cover: &RectRule) -> Vec<RectRule> {
    let (x0, y0, x1, y1) = (piece.x, piece.y, piece.x + piece.w, piece.y + piece.h);
    let (cx0, cy0, cx1, cy1) = (
        cover.x.max(x0),
        cover.y.max(y0),
        (cover.x + cover.w).min(x1),
        (cover.y + cover.h).min(y1),
    );
    if cx1 - cx0 <= PIECE_MIN_PT || cy1 - cy0 <= PIECE_MIN_PT {
        return vec![piece.clone()];
    }
    let part = |x: f64, y: f64, w: f64, h: f64| {
        let mut part = piece.clone();
        (part.x, part.y, part.w, part.h) = (x, y, w, h);
        part
    };
    [
        part(x0, y0, x1 - x0, cy0 - y0),
        part(x0, cy1, x1 - x0, y1 - cy1),
        part(x0, cy0, cx0 - x0, cy1 - cy0),
        part(cx1, cy0, x1 - cx1, cy1 - cy0),
    ]
    .into_iter()
    .filter(|part| part.w > PIECE_MIN_PT && part.h > PIECE_MIN_PT)
    .collect()
}

fn overlaps(a: &Bounds, b: &Bounds) -> bool {
    a[0] < b[2] - PIECE_MIN_PT
        && b[0] < a[2] - PIECE_MIN_PT
        && a[1] < b[3] - PIECE_MIN_PT
        && b[1] < a[3] - PIECE_MIN_PT
}

/// `bounds` in `line`'s own frame as a rectangle of its colour, or `None`
/// when they are unbounded or the frame cannot be inverted.
fn bounds_in_frame(bounds: &Bounds, line: &RectRule) -> Option<RectRule> {
    if bounds.iter().any(|v| !v.is_finite()) || kurbo::Affine::new(line.matrix).determinant() == 0.0
    {
        return None;
    }
    let local = kurbo::Affine::new(line.matrix)
        .inverse()
        .transform_rect_bbox(kurbo::Rect::new(bounds[0], bounds[1], bounds[2], bounds[3]));
    let mut area = line.clone();
    (area.x, area.y, area.w, area.h) = (local.x0, local.y0, local.width(), local.height());
    Some(area)
}

fn intersection(piece: &RectRule, area: &RectRule) -> Option<RectRule> {
    let mut part = piece.clone();
    part.x = piece.x.max(area.x);
    part.y = piece.y.max(area.y);
    part.w = (piece.x + piece.w).min(area.x + area.w) - part.x;
    part.h = (piece.y + piece.h).min(area.y + area.h) - part.y;
    (part.w > PIECE_MIN_PT && part.h > PIECE_MIN_PT).then_some(part)
}

/// Whether a colour is ink (nearer black than white).
fn is_ink(fill: &str) -> bool {
    rgb(fill).is_some_and(|[r, g, b]| u32::from(r) + u32::from(g) + u32::from(b) < 3 * 128)
}

/// Whether `area` (a cover's bounds in the line's own frame) takes in only
/// part of an ink line's thickness: the cover's edge runs along the line.
fn edge_runs_along(line: &RectRule, area: &RectRule) -> bool {
    let (thin, long) = (line.w.min(line.h), line.w.max(line.h));
    if !is_ink(&line.fill) || long < 2.0 * thin {
        return false;
    }
    let ((near, far), (from, to)) = if line.w < line.h {
        ((line.x, line.x + line.w), (area.x, area.x + area.w))
    } else {
        ((line.y, line.y + line.h), (area.y, area.y + area.h))
    };
    from > near + PIECE_MIN_PT || to < far - PIECE_MIN_PT
}

/// One weight along an ink line: `shown` is what later rules leave of
/// `within` (the line, or a stretch of it). Wherever any part of the line's
/// thickness shows, its whole thickness is returned, so a fill whose edge
/// runs along the line never thins it; a stretch hidden across the whole
/// thickness stays hidden. A light line, and a piece too short to have a
/// direction, are returned as they show.
fn at_full_weight(line: &RectRule, within: &RectRule, shown: Vec<RectRule>) -> Vec<RectRule> {
    let (thin, long) = (line.w.min(line.h), line.w.max(line.h));
    if !is_ink(&line.fill) || long < 2.0 * thin {
        return shown;
    }
    let upright = line.w < line.h;
    let mut spans: Vec<(f64, f64)> = shown
        .iter()
        .map(|piece| {
            if upright {
                (piece.y, piece.y + piece.h)
            } else {
                (piece.x, piece.x + piece.w)
            }
        })
        .collect();
    spans.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut joined: Vec<(f64, f64)> = Vec::with_capacity(spans.len());
    for (from, to) in spans {
        match joined.last_mut() {
            Some(last) if from <= last.1 + PIECE_MIN_PT => last.1 = last.1.max(to),
            _ => joined.push((from, to)),
        }
    }
    joined
        .into_iter()
        .map(|(from, to)| {
            let mut piece = within.clone();
            if upright {
                (piece.y, piece.h) = (from, to - from);
            } else {
                (piece.x, piece.w) = (from, to - from);
            }
            piece
        })
        .collect()
}

/// How a line paints: the pieces that move after the fills (the ink that
/// shows in sheet order, given what paints after the line, at the line's one
/// weight), and the pieces that keep the line's place in sheet order.
#[derive(Default)]
struct LinePieces {
    moved: Vec<RectRule>,
    kept: Vec<RectRule>,
    /// A cover of unknown area lies on the line and left it whole.
    whole_under_cover: bool,
}

/// How the covers of unknown area cut a line.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Cut {
    /// As the line paints: a cover that changes none of its ink leaves it
    /// whole.
    Painted,
    /// At the bounds of every such cover that lies on it: the pieces the
    /// captions keep clear of.
    EveryCover,
}

/// Whether a rectangle painted after `line` leaves it whole: it is of the
/// line's own colour, or it is a lighter line that crosses it (a white rule
/// drawn across grey cells passes over the dark lines between them and never
/// cuts them). A lighter line that runs along the line, as the white between
/// the two lines of a double rule, covers what it covers.
fn leaves_whole(cover: &RectRule, line: &RectRule) -> bool {
    let sum =
        |colour: &str| rgb(colour).map(|[r, g, b]| u32::from(r) + u32::from(g) + u32::from(b));
    let lighter = matches!(
        (sum(&cover.fill), sum(&line.fill)),
        (Some(cover), Some(line)) if cover > line
    );
    same_colour(&cover.fill, &line.fill)
        || (lighter
            && is_line(cover)
            && !paints(&cover.stroke)
            && (cover.w < cover.h) != (line.w < line.h))
}

/// A later rectangle of the line's own colour changes no ink and leaves the
/// line whole, and so does a lighter line crossing it ([leaves_whole]); any
/// other rectangle of another colour removes what it covers across the line's
/// whole thickness, and an ink line it overlaps along its length keeps its
/// whole thickness there ([at_full_weight]). A later path painted in the
/// line's own colour changes no ink either. Where something else whose exact
/// area is not known (a path, an image, a stroked, non-opaque or differently
/// placed rectangle) lies across the line's whole thickness, the line's ink
/// inside that cover's bounds keeps its place in sheet order, so the cover
/// still paints over it as before; a cover whose edge only runs along an ink
/// line, inside its thickness, leaves the line whole at its one weight.
/// With [Cut::EveryCover] every cover of unknown area cuts the line at its
/// bounds, whatever ink it changes.
fn visible_pieces(line: &RectRule, later: &[Cover<'_>], cut: Cut) -> LinePieces {
    let reach = rect_bounds(line);
    let mut pieces = LinePieces {
        moved: vec![line.clone()],
        ..LinePieces::default()
    };
    for cover in later {
        match cover {
            Cover::Nothing => {}
            Cover::Rect(rect, _) if rect.matrix == line.matrix => {
                if leaves_whole(rect, line) {
                    continue;
                }
                pieces.moved = pieces
                    .moved
                    .iter()
                    .flat_map(|piece| subtract(piece, rect))
                    .collect();
            }
            Cover::OneColour(colour, bounds)
                if cut == Cut::Painted && same_colour(colour, &line.fill) =>
            {
                pieces.whole_under_cover |= overlaps(&reach, bounds);
            }
            Cover::Rect(_, bounds) | Cover::OneColour(_, bounds) | Cover::Other(bounds) => {
                if !overlaps(&reach, bounds) {
                    continue;
                }
                let Some(area) = bounds_in_frame(bounds, line) else {
                    return LinePieces {
                        kept: vec![line.clone()],
                        ..LinePieces::default()
                    };
                };
                if cut == Cut::Painted && edge_runs_along(line, &area) {
                    pieces.whole_under_cover = true;
                    continue;
                }
                let under: Vec<_> = pieces
                    .moved
                    .iter()
                    .filter_map(|piece| intersection(piece, &area))
                    .collect();
                pieces.kept.extend(under);
                pieces.moved = pieces
                    .moved
                    .iter()
                    .flat_map(|piece| subtract(piece, &area))
                    .collect();
            }
        }
        if pieces.moved.is_empty() && !pieces.kept.is_empty() {
            break;
        }
    }
    // What shows of the line shows at its whole thickness, clear of the ink
    // that keeps its place.
    pieces.moved = at_full_weight(line, line, pieces.moved);
    for kept in &pieces.kept {
        pieces.moved = pieces
            .moved
            .iter()
            .flat_map(|piece| subtract(piece, kept))
            .collect();
    }
    // Kept ink paints in sheet order, under every later rule; what a later
    // rectangle of another colour covers there never shows.
    for cover in later {
        if let Cover::Rect(rect, _) = cover
            && rect.matrix == line.matrix
            && !leaves_whole(rect, line)
        {
            pieces.kept = pieces
                .kept
                .iter()
                .flat_map(|piece| subtract(piece, rect))
                .collect();
        }
    }
    pieces
}

/// The paint order of a page's or strip's rules. Every line (border, rule,
/// comb tick, divider) is reduced to the stretches that show when the rules
/// paint in sheet order and the value runs' backing boxes (which paint above
/// all rules) cover what they cover; those pieces paint after all other rules,
/// each at the line's whole thickness. A fill covers the same lines as in
/// sheet order, but no fill edge that meets a line or runs along it can thin
/// it or wipe it in a renderer that rounds fills outwards. The part of a
/// line that passes under a path of another colour, an image or another rule
/// of unknown area keeps its place. The moved ink pieces are joined so that
/// each line is drawn once, and small ink that keeps its place is not drawn
/// again inside them ([lines_once]). The second value is the index of the
/// first moved line piece.
pub(crate) fn rule_paint_order(
    rules: &[RuleData],
    backings: &[RuleData],
) -> (Vec<RuleData>, usize) {
    let (mut areas, pieces, _) = rule_pieces(rules, backings, Cut::Painted);
    let lines = lines_once(&mut areas, pieces);
    let first_line = areas.len();
    areas.extend(lines);
    (areas, first_line)
}

/// The rules that keep their place in sheet order, and the line pieces that
/// paint after them, each piece as the fills and backings cut it from its
/// line ([rule_paint_order] joins them for painting; the captions keep clear
/// of them as they are cut). The third value says whether a cover of unknown
/// area left a line whole under it: then the captions keep clear of the
/// pieces of [Cut::EveryCover] instead.
fn rule_pieces(
    rules: &[RuleData],
    backings: &[RuleData],
    cut: Cut,
) -> (Vec<RuleData>, Vec<RuleData>, bool) {
    let covers: Vec<Cover<'_>> = rules.iter().map(cover_of).collect();
    let backing_covers: Vec<Cover<'_>> = backings.iter().map(cover_of).collect();
    let mut areas = Vec::with_capacity(rules.len());
    let mut lines = Vec::new();
    let mut whole_under_cover = false;
    for (index, rule) in rules.iter().enumerate() {
        let RuleData::Rect(line) = rule else {
            areas.push(rule.clone());
            continue;
        };
        if !is_line(line) {
            areas.push(rule.clone());
            continue;
        }
        let after_rules = visible_pieces(line, &covers[index + 1..], cut);
        whole_under_cover |= after_rules.whole_under_cover;
        areas.extend(after_rules.kept.into_iter().map(RuleData::Rect));
        for piece in &after_rules.moved {
            let after_backings = visible_pieces(piece, &backing_covers, cut);
            whole_under_cover |= after_backings.whole_under_cover;
            areas.extend(after_backings.kept.into_iter().map(RuleData::Rect));
            lines.extend(after_backings.moved.into_iter().map(RuleData::Rect));
        }
    }
    // Pieces of different colours no longer overlap, so their order changes no
    // ink; light ones paint first so a white rule can never wipe the edge of a
    // dark one.
    lines.sort_by(|a, b| lightness(b).total_cmp(&lightness(a)));
    (areas, lines, whole_under_cover)
}

/// The line pieces as they paint: each ink line once (its pieces joined, a
/// line stored again on it left out), light lines before dark ones. Small ink
/// that keeps its place among `areas` (a stub too short to be a line, the
/// stretch of a line under a picture) is not drawn again where one of these
/// lines draws it: the lines paint after every area, so that ink shows either
/// way. Nor is a shape that lies whole inside one ([in_a_line]).
fn lines_once(areas: &mut Vec<RuleData>, pieces: Vec<RuleData>) -> Vec<RuleData> {
    let mut lines = line_joins::drawn_once(pieces);
    lines.sort_by(|a, b| lightness(b).total_cmp(&lightness(a)));
    let ink: Vec<&RectRule> = lines
        .iter()
        .filter_map(|rule| match rule {
            RuleData::Rect(line) if is_ink(&line.fill) => Some(line),
            _ => None,
        })
        .collect();
    let mut once = Vec::with_capacity(areas.len());
    for rule in areas.drain(..) {
        if in_a_line(&rule, &ink) {
            continue;
        }
        let small = match &rule {
            RuleData::Rect(rect) => {
                is_ink(&rect.fill) && !paints(&rect.stroke) && rect.w.min(rect.h) <= LINE_MAX_PT
            }
            _ => false,
        };
        let RuleData::Rect(rect) = rule else {
            once.push(rule);
            continue;
        };
        if !small {
            once.push(RuleData::Rect(rect));
            continue;
        }
        let mut parts = vec![rect];
        for line in &ink {
            if parts.is_empty() {
                break;
            }
            if line.matrix != parts[0].matrix || !same_colour(&line.fill, &parts[0].fill) {
                continue;
            }
            parts = parts.iter().flat_map(|part| subtract(part, line)).collect();
        }
        once.extend(parts.into_iter().map(RuleData::Rect));
    }
    *areas = once;
    lines
}

/// How far a shape may reach out of a line and still lie whole inside it: rows
/// that move carry both along, each rounded by itself.
const INSIDE_PT: f64 = 0.01;

/// Whether `rule` is a shape in the colour of one of `lines` and whole inside
/// it, as the drawings squashed flat on 2550M's page are: it adds no ink, but
/// would show beside the line where a screen draws lines on whole pixels.
fn in_a_line(rule: &RuleData, lines: &[&RectRule]) -> bool {
    reach_out_of_lines(rule, lines).is_some_and(|reach| reach <= INSIDE_PT)
}

/// How far a shape reaches out of the line of its colour that it lies in best.
fn reach_out_of_lines(rule: &RuleData, lines: &[&RectRule]) -> Option<f64> {
    let (RuleData::Path(_), Cover::OneColour(colour, shape)) = (rule, cover_of(rule)) else {
        return None;
    };
    lines
        .iter()
        .filter(|line| same_colour(&line.fill, colour))
        .map(|line| {
            let around = rect_bounds(line);
            [
                around[0] - shape[0],
                around[1] - shape[1],
                shape[2] - around[2],
                shape[3] - around[3],
            ]
            .into_iter()
            .fold(0.0, f64::max)
        })
        .reduce(f64::min)
}

/// 0 for black, 1 for white; colours that are not `#rgb`/`#rrggbb` count as dark.
fn lightness(rule: &RuleData) -> f64 {
    let RuleData::Rect(rect) = rule else {
        return 0.0;
    };
    rgb(&rect.fill).map_or(0.0, |[r, g, b]| {
        f64::from(u32::from(r) + u32::from(g) + u32::from(b)) / (3.0 * 255.0)
    })
}

/// How far past a backing box's edge a renderer that rounds the box outwards
/// can paint it: one device pixel at 48 dpi or finer.
const BACKING_EDGE_PT: f64 = 1.5;

/// After a value run's backing box: the line ink within `BACKING_EDGE_PT` of
/// it, painted again so the box never wipes the edge of a line it only meets.
/// Only that band is repainted, never a whole line over captions or earlier
/// values, and a line in the backing's own colour is not repainted (the box
/// cannot change its ink). The parts of lines a backing covers were already
/// left out by `rule_paint_order`; a line the backing's edge runs along is
/// repainted at its whole thickness.
fn lines_after_backing<'a>(
    backing: &'a RectRule,
    lines: &'a [RuleData],
) -> impl Iterator<Item = RuleData> + 'a {
    let mut band = backing.clone();
    band.x -= BACKING_EDGE_PT;
    band.y -= BACKING_EDGE_PT;
    band.w += 2.0 * BACKING_EDGE_PT;
    band.h += 2.0 * BACKING_EDGE_PT;
    lines
        .iter()
        .filter_map(move |rule| match rule {
            RuleData::Rect(line)
                if line.matrix == backing.matrix && !same_colour(&line.fill, &backing.fill) =>
            {
                let mut near = line.clone();
                near.x = line.x.max(band.x);
                near.y = line.y.max(band.y);
                near.w = (line.x + line.w).min(band.x + band.w) - near.x;
                near.h = (line.y + line.h).min(band.y + band.h) - near.y;
                (near.w > PIECE_MIN_PT && near.h > PIECE_MIN_PT)
                    .then(|| at_full_weight(line, &near, subtract(&near, backing)))
            }
            _ => None,
        })
        .flatten()
        .map(RuleData::Rect)
}

fn backings_of(cells: &[crate::model::FilledCell]) -> Vec<RuleData> {
    cells
        .iter()
        .flat_map(|cell| cell.runs.iter())
        .filter_map(|run| run.backing.clone().map(RuleData::Rect))
        .collect()
}

fn rule_op(rule: &RuleData, page_matrix: [f64; 6]) -> Op {
    match rule {
        RuleData::Rect(rule) => Op::Rect(RectOp {
            x: rule.x,
            y: rule.y,
            w: rule.w,
            h: rule.h,
            fill: rule.fill.clone(),
            stroke: rule.stroke.clone(),
            stroke_width: rule.stroke_width,
            matrix: multiply(page_matrix, rule.matrix),
        }),
        RuleData::Path(rule) => Op::Path(PathOp {
            d: rule.d.clone(),
            fill: rule.fill.clone(),
            stroke: rule.stroke.clone(),
            stroke_width: rule.stroke_width,
            fill_rule: rule.fill_rule.clone(),
            matrix: multiply(page_matrix, rule.matrix),
        }),
        RuleData::Image(rule) => Op::Image(ImageOp {
            href: rule.href.clone(),
            x: rule.x,
            y: rule.y,
            w: rule.w,
            h: rule.h,
            matrix: multiply(page_matrix, rule.matrix),
        }),
    }
}

/// The widest inset-shadow ring recognised, in sheet points.
const SHADOW_RING_MAX_PT: f64 = 1.0;
const SHADOW_FIT_PT: f64 = 0.005;

/// The four rectangles of one cell's inset-shadow ring (top, bottom, left and
/// right, in that order, one colour, each as thick as the ring), as the sheet
/// gives a box drawn with an inset shadow. Returns the box and the ring width.
fn inset_ring(rules: &[RuleData]) -> Option<(RectRule, f64)> {
    let [
        RuleData::Rect(top),
        RuleData::Rect(bottom),
        RuleData::Rect(left),
        RuleData::Rect(right),
    ] = rules
    else {
        return None;
    };
    let near = |a: f64, b: f64| (a - b).abs() <= SHADOW_FIT_PT;
    let identity = crate::model::identity_matrix();
    let t = top.h;
    let (x, y, w) = (top.x, top.y, top.w);
    let h = bottom.y + bottom.h - y;
    let plain = [top, bottom, left, right].iter().all(|rect| {
        rect.matrix == identity
            && !paints(&rect.stroke)
            && rgb(&rect.fill).is_some()
            && same_colour(&rect.fill, &top.fill)
    });
    let ring = plain
        && t > 0.0
        && t <= SHADOW_RING_MAX_PT
        && w > 2.0 * t
        && h > 2.0 * t
        && near(bottom.x, x)
        && near(bottom.w, w)
        && near(bottom.h, t)
        && near(left.x, x)
        && near(left.y, y + t)
        && near(left.w, t)
        && near(left.h, h - 2.0 * t)
        && near(right.x, x + w - t)
        && near(right.y, y + t)
        && near(right.w, t)
        && near(right.h, h - 2.0 * t);
    ring.then(|| {
        let mut cell = top.clone();
        cell.h = h;
        (cell, t)
    })
}

/// A page's or strip's rules with every box that the sheet draws as an
/// inset-shadow ring drawn as plain lines instead ([line_joins::ring_lines]):
/// each edge once, at the weight of the box's other lines, beside the form
/// lines that show (a line a later fill hides draws no edge). The lines stand
/// after every other rule, as a box's shadow paints above the form's lines.
fn rings_as_lines(rules: &[RuleData]) -> Vec<RuleData> {
    let mut rest = Vec::with_capacity(rules.len());
    let mut rings = Vec::new();
    let mut at = 0;
    while at < rules.len() {
        match rules.get(at..at + 4).and_then(inset_ring) {
            Some(ring) => {
                rings.push(ring);
                at += 4;
            }
            None => {
                rest.push(rules[at].clone());
                at += 1;
            }
        }
    }
    if rings.is_empty() {
        return rest;
    }
    let (mut areas, pieces, _) = rule_pieces(&rest, &[], Cut::Painted);
    let lines = lines_once(&mut areas, pieces);
    let shown: Vec<RuleData> = lines.into_iter().chain(areas).collect();
    let lines = line_joins::ring_lines(&rings, &shown);
    rest.extend(lines.into_iter().map(RuleData::Rect));
    rest
}

/// A form page's rules ready to paint: the areas in sheet order, the line
/// pieces that paint after them, and the rules as the captions keep clear of
/// them.
struct PageLines {
    areas: Vec<RuleData>,
    lines: Vec<RuleData>,
    caption_rules: Vec<Op>,
    /// The line pieces as stored, before any is joined, left out or moved.
    stored: Vec<RuleData>,
}

fn lines_of_page(page: &crate::model::FilledPage) -> PageLines {
    let page_rules = rings_as_lines(&page.rules);
    let backings = backings_of(&page.cells);
    let (mut areas, pieces, whole_under_cover) = rule_pieces(&page_rules, &backings, Cut::Painted);
    // The captions keep clear of the form's lines as the fills and every
    // other cover cut them, however the pieces are joined, left whole or
    // brought to one weight for painting.
    let caption_rules = if whole_under_cover {
        let (areas, pieces, _) = rule_pieces(&page_rules, &backings, Cut::EveryCover);
        areas
            .iter()
            .chain(&pieces)
            .map(|rule| rule_op(rule, page.transform))
            .collect()
    } else {
        areas
            .iter()
            .chain(&pieces)
            .map(|rule| rule_op(rule, page.transform))
            .collect()
    };
    let stored = pieces.clone();
    let lines = lines_once(&mut areas, pieces);
    PageLines {
        areas,
        lines,
        caption_rules,
        stored,
    }
}

/// How many points on paper one unit of a frame is, where the frame is
/// only scaled and moved: not a number for any other frame.
fn frame_scale(transform: [f64; 6]) -> f64 {
    let [a, b, c, d, _, _] = transform;
    if b == 0.0 && c == 0.0 && a > 0.0 && (a - d).abs() <= 1e-9 {
        a
    } else {
        f64::NAN
    }
}

/// Each form page's rules ready to paint, paper by paper, and each edge the
/// edge step merged, dropped or moved on that page.
fn form_lines(filled: &FilledSheet) -> (Vec<Vec<PageLines>>, Vec<Vec<double_edges::Moved>>) {
    let mut form_lines = lines_one_weight(filled);
    let moves = form_lines
        .iter_mut()
        .flatten()
        .map(|page_lines| {
            let fills = page_lines.areas.clone();
            let moves = double_edges::edges_once(&mut page_lines.lines, &mut page_lines.areas);
            // A fill that ended on a stored line reaches the line it prints
            // as, whichever step joined, left out, thinned or moved it.
            let printed_as = double_edges::left_out(&page_lines.stored, &page_lines.lines);
            double_edges::fills_follow(&mut page_lines.areas, &printed_as);
            // Grey pieces thin enough to be line pieces are fills too.
            double_edges::fills_follow(&mut page_lines.lines, &printed_as);
            double_edges::ground_ends_at_boxes(&mut page_lines.lines, &fills, &page_lines.areas);
            moves
        })
        .collect();
    (form_lines, moves)
}

/// Each edge the edge step merged, dropped or moved, form page by form page.
#[cfg(test)]
fn edge_moves(filled: &FilledSheet) -> Vec<Vec<double_edges::Moved>> {
    form_lines(filled).1
}

/// Each form page's line pieces as the sheet stores them, cut where a fill
/// or a value's backing covers them, before any is joined, left out or moved.
#[cfg(test)]
fn stored_pieces(filled: &FilledSheet) -> Vec<Vec<RuleData>> {
    filled
        .papers
        .iter()
        .flat_map(|paper| &paper.pages)
        .map(|page| {
            let page_rules = rings_as_lines(&page.rules);
            rule_pieces(&page_rules, &backings_of(&page.cells), Cut::Painted).1
        })
        .collect()
}

/// Each form page's line pieces and fills after the edge step, form page by
/// form page.
#[cfg(test)]
fn lines_after_edges(filled: &FilledSheet) -> Vec<(Vec<RuleData>, Vec<RuleData>)> {
    form_lines(filled)
        .0
        .into_iter()
        .flatten()
        .map(|page_lines| (page_lines.lines, page_lines.areas))
        .collect()
}

/// Each form page's line pieces after the comb step: one weight per comb.
fn lines_one_weight(filled: &FilledSheet) -> Vec<Vec<PageLines>> {
    let mut form_lines: Vec<Vec<PageLines>> = filled
        .papers
        .iter()
        .map(|paper| paper.pages.iter().map(lines_of_page).collect())
        .collect();
    comb_lines::one_weight(
        &mut form_lines
            .iter_mut()
            .flatten()
            .zip(filled.papers.iter().flat_map(|paper| &paper.pages))
            .map(|(page_lines, page)| comb_lines::Page {
                lines: &mut page_lines.lines,
                cells: &page.cells,
                scale: frame_scale(page.transform),
            })
            .collect::<Vec<_>>(),
    );
    form_lines
}

/// The one geometry source for preview canvas, PDF and raster output. Paint
/// order is: rules in `rule_paint_order`, captions, then final field value
/// runs; a run's backing rectangle immediately precedes that run.
///
/// The result is an error rather than a panic when committed or filled data
/// is invalid. In particular an overlay index is checked against the owning
/// paper's form-page list before it is added to that paper's output-page base.
///
/// On every page the fills of one colour that touch are joined into one area
/// (`fill_areas`), so no painter shows an edge inside it.
pub fn layout(filled: &FilledSheet) -> Result<Vec<PageOps>, SheetDataError> {
    let mut pages = layout_pieces(filled)?;
    for page in &mut pages {
        fill_areas::join_fill_areas(&mut page.ops);
    }
    Ok(pages)
}

/// `layout` with every stored rectangle as its own operation, before the
/// fills that touch are joined.
pub(crate) fn layout_pieces(filled: &FilledSheet) -> Result<Vec<PageOps>, SheetDataError> {
    filled.validate()?;
    let mut pages: Vec<PageOps> = Vec::new();
    let document_top = |pages: &[PageOps]| pages.iter().map(|page| page.size_pt[1]).sum::<f64>();
    let (form_lines, _) = form_lines(filled);
    for (paper_index, (paper, paper_lines)) in filled.papers.iter().zip(form_lines).enumerate() {
        if !positive_finite(paper.width) || !positive_finite(paper.height) {
            return Err(invalid_geometry(format!(
                "papers[{paper_index}] has invalid paper size {}x{}",
                paper.width, paper.height
            )));
        }
        let paper_base = pages.len();
        for (page, page_lines) in paper.pages.iter().zip(paper_lines) {
            if !positive_finite(page.width) || !positive_finite(page.height) {
                return Err(invalid_geometry(format!(
                    "papers[{paper_index}] has invalid form-page size {}x{}",
                    page.width, page.height
                )));
            }
            let page_matrix = page.transform;
            let top = document_top(&pages);
            let mut ops = Vec::new();
            let PageLines {
                areas: mut rules,
                lines,
                caption_rules: mut captions,
                ..
            } = page_lines;
            let caption_start = captions.len();
            captions.extend(page.captions.iter().map(|text| text_op(text, page_matrix)));
            clear_captions_from_lines(&mut captions, caption_start);
            let first_line = rules.len();
            rules.extend(lines);
            ops.extend(rules.iter().map(|rule| rule_op(rule, page_matrix)));
            ops.extend(captions.drain(caption_start..));
            let values = placed_values(&page.cells, &page.rules, page_matrix, top);
            for (cell, values) in page.cells.iter().zip(&values) {
                for (run, value) in cell.runs.iter().zip(values) {
                    if let Some(backing) = &run.backing {
                        ops.push(rule_op(&RuleData::Rect(backing.clone()), page_matrix));
                        ops.extend(
                            lines_after_backing(backing, &rules[first_line..])
                                .map(|rule| rule_op(&rule, page_matrix)),
                        );
                    }
                    ops.push(text_op(value, page_matrix));
                }
            }
            pages.push(PageOps {
                size_pt: [paper.width, paper.height],
                ops,
            });
        }
        for strip in &paper.strips {
            if !positive_finite(strip.width) || !positive_finite(strip.height) {
                return Err(invalid_geometry(format!(
                    "papers[{paper_index}] strip {:?} has invalid size {}x{}",
                    strip.id, strip.width, strip.height
                )));
            }
            let target = match strip.placement {
                crate::FlowPlacement::Page => None,
                crate::FlowPlacement::Overlay { page_index } => {
                    if page_index >= paper.pages.len() {
                        return Err(SheetDataError::Layout(format!(
                            "flow strip overlay targets page {page_index}, but paper {paper_index} has {} pages",
                            paper.pages.len()
                        )));
                    }
                    let target = paper_base.checked_add(page_index).ok_or_else(|| {
                        SheetDataError::Layout("flow strip overlay page index overflow".to_owned())
                    })?;
                    if target >= pages.len() {
                        return Err(SheetDataError::Layout(format!(
                            "flow strip overlay output page {target} is missing"
                        )));
                    }
                    Some(target)
                }
            };
            let top = document_top(&pages[..target.unwrap_or(pages.len())]);
            let matrix = strip.transform;
            let mut ops = Vec::new();
            if let Some(clip) = strip.clip {
                ops.push(clip_op(clip, matrix));
            }
            let strip_rules = rings_as_lines(&strip.rules);
            let (mut rules, first_line) =
                rule_paint_order(&strip_rules, &backings_of(&strip.cells));
            let mut strip_lines = rules.split_off(first_line);
            let fills = rules.clone();
            let _ = double_edges::edges_once(&mut strip_lines, &mut rules);
            double_edges::ground_ends_at_boxes(&mut strip_lines, &fills, &rules);
            rules.extend(strip_lines);
            ops.extend(rules.iter().map(|rule| rule_op(rule, matrix)));
            ops.extend(strip.captions.iter().map(|text| text_op(text, matrix)));
            let values = placed_values(&strip.cells, &strip.rules, matrix, top);
            for (cell, values) in strip.cells.iter().zip(&values) {
                for (run, value) in cell.runs.iter().zip(values) {
                    if let Some(backing) = &run.backing {
                        ops.push(rule_op(&RuleData::Rect(backing.clone()), matrix));
                        ops.extend(
                            lines_after_backing(backing, &rules[first_line..])
                                .map(|rule| rule_op(&rule, matrix)),
                        );
                    }
                    ops.push(text_op(value, matrix));
                }
            }
            if strip.clip.is_some() {
                ops.push(Op::PopClip);
            }
            match target {
                None => pages.push(PageOps {
                    size_pt: [paper.width, paper.height],
                    ops,
                }),
                Some(target) => pages[target].ops.extend(ops),
            }
        }
    }
    Ok(pages)
}

/// A vendored face on the instance a run prints in. Arimo and its symbols
/// fallback are variable fonts: the painters pick the instance by the run's
/// weight, and so does every measurement of a caption.
struct CaptionFont {
    font: skrifa::FontRef<'static>,
    coords: Vec<skrifa::instance::NormalizedCoord>,
}

impl CaptionFont {
    fn of(bytes: &'static [u8], weight: u16) -> Self {
        use skrifa::MetadataProvider;

        let font = skrifa::FontRef::new(bytes).expect("vendored font");
        let weight = f32::from(weight.clamp(400, 700));
        let coords = font
            .axes()
            .location([(skrifa::Tag::new(b"wght"), weight)])
            .coords()
            .to_vec();
        CaptionFont { font, coords }
    }

    fn location(&self) -> skrifa::instance::LocationRef<'_> {
        skrifa::instance::LocationRef::new(&self.coords)
    }

    /// The face's character map and its glyph and face metrics in font units,
    /// with what one font unit is at `size`. The painters scale font units
    /// the same way; a face asked for its metrics at a size rounds them.
    fn measures(&self, size: f64) -> CaptionMeasures<'_> {
        use skrifa::MetadataProvider;
        use skrifa::instance::Size;

        let face = self.font.metrics(Size::unscaled(), self.location());
        CaptionMeasures {
            charmap: self.font.charmap(),
            glyphs: self.font.glyph_metrics(Size::unscaled(), self.location()),
            unit: size / f64::from(face.units_per_em),
            ascent: f64::from(face.ascent),
            descent: f64::from(face.descent),
        }
    }
}

/// What `CaptionFont::measures` gives.
struct CaptionMeasures<'a> {
    charmap: skrifa::charmap::Charmap<'a>,
    glyphs: skrifa::metrics::GlyphMetrics<'a>,
    /// One font unit at the run's size.
    unit: f64,
    /// The face's ascent and (negative) descent, in font units.
    ascent: f64,
    descent: f64,
}

/// The vendored face a caption prints in.
fn caption_font(face: &str, weight: u16, italic: bool) -> CaptionFont {
    let bytes = if face.eq_ignore_ascii_case("tinos") {
        if weight >= 600 {
            crate::pdf::TINOS_700
        } else {
            crate::pdf::TINOS_400
        }
    } else if italic {
        crate::pdf::ARIMO_ITALIC
    } else {
        crate::pdf::ARIMO_NORMAL
    };
    CaptionFont::of(bytes, weight)
}

/// The vendored face that prints the characters a caption's own face lacks.
fn caption_fallback_font(weight: u16, italic: bool) -> CaptionFont {
    let bytes = if italic {
        crate::pdf::ARIMO_FALLBACK_ITALIC
    } else {
        crate::pdf::ARIMO_FALLBACK_NORMAL
    };
    CaptionFont::of(bytes, weight)
}

/// One character of an untransformed (scaled and moved only) text run, in
/// page space.
struct GlyphBox {
    byte_idx: usize,
    ch: char,
    pen_x_local: f64,
    #[cfg_attr(not(any(feature = "convert", test)), allow(dead_code))]
    gx1: f64,
    /// The advance box drawn in by 15% on each side: what the caption pass
    /// keeps clear of lines.
    ink_x0: f64,
    ink_x1: f64,
    /// The left and right edges of the glyph's outline.
    outline_x0: f64,
    outline_x1: f64,
    y0: f64,
    y1: f64,
}

/// The run's baseline and the box of each of its characters; `None` for a
/// rotated or skewed run.
fn glyph_boxes(t: &TextOp) -> Option<(f64, Vec<GlyphBox>)> {
    let m = t.matrix;
    if m[1].abs() > 1e-3 || m[2].abs() > 1e-3 || m[0].abs() < 1e-6 || m[3].abs() < 1e-6 {
        return None;
    }
    let (sx, sy, tx, ty) = (m[0], m[3], m[4], m[5]);
    let font = caption_font(&t.face, t.weight, t.italic);
    let own = font.measures(t.size);
    // The symbols face prints what the caption's own face lacks, at its own
    // advances.
    let fallback = t
        .text
        .chars()
        .any(|ch| own.charmap.map(ch).is_none())
        .then(|| caption_fallback_font(t.weight, t.italic));
    let fallback = fallback.as_ref().map(|face| face.measures(t.size));
    let ascent = own.ascent * own.unit;
    let descent = (-own.descent).max(0.0) * own.unit;
    let base_y_local = match t.anchor {
        TextAnchor::Baseline => t.anchor_y,
        TextAnchor::Middle => t.anchor_y + (ascent - descent) / 2.0,
    };
    let base_y = sy * base_y_local + ty;
    let mut pen_x = t.x;
    let mut out = Vec::with_capacity(t.text.len());
    for (byte_idx, ch) in t.text.char_indices() {
        let glyph = [Some(&own), fallback.as_ref()]
            .into_iter()
            .flatten()
            .find_map(|face| Some((face.charmap.map(ch)?, face)));
        let adv = glyph
            .and_then(|(gid, face)| Some(f64::from(face.glyphs.advance_width(gid)?) * face.unit))
            .unwrap_or(t.size * 0.5);
        let extra = if ch.is_whitespace() {
            t.spacing.word + t.spacing.letter
        } else {
            t.spacing.letter
        };
        let gx0 = sx * pen_x + tx;
        let gx1 = sx * (pen_x + adv) + tx;
        let gw = (gx1 - gx0).abs();
        // The glyph's outline box in points: left, bottom, right, top.
        let bounds = glyph.and_then(|(gid, face)| {
            let b = face.glyphs.bounds(gid)?;
            Some([b.x_min, b.y_min, b.x_max, b.y_max].map(|v| f64::from(v) * face.unit))
        });
        let (y0, y1) = bounds
            .map(|b| (base_y - sy * b[3], base_y - sy * b[1]))
            .unwrap_or((base_y - sy * ascent, base_y + sy * descent));
        let (outline_a, outline_b) = bounds
            .map(|b| (sx * (pen_x + b[0]) + tx, sx * (pen_x + b[2]) + tx))
            .unwrap_or((gx0, gx1));
        out.push(GlyphBox {
            byte_idx,
            ch,
            pen_x_local: pen_x,
            gx1: gx0.max(gx1),
            ink_x0: gx0.min(gx1) + 0.15 * gw,
            ink_x1: gx0.max(gx1) - 0.15 * gw,
            outline_x0: outline_a.min(outline_b),
            outline_x1: outline_a.max(outline_b),
            y0: y0.min(y1),
            y1: y0.max(y1),
        });
        pen_x += adv + extra;
    }
    Some((base_y, out))
}

/// The widest and thickest dark rule that can be a peso sign's strike, in
/// points.
const PESO_STRIKE_MAX_PT: [f64; 2] = [12.0, 1.0];
/// How far a peso strike reaches past each side of its P, in ems.
#[cfg(feature = "convert")]
const PESO_STRIKE_OVERHANG_EM: f64 = 0.04;
/// The least room a peso strike leaves to the next character, in points.
#[cfg(feature = "convert")]
const PESO_STRIKE_CLEAR_PT: f64 = 0.15;

/// A capital P that stands for the peso sign: the next printed character is a
/// digit.
#[cfg(any(feature = "convert", test))]
fn is_peso_p(glyphs: &[GlyphBox], index: usize) -> bool {
    glyphs[index].ch == 'P'
        && glyphs[index + 1..]
            .iter()
            .find(|glyph| !glyph.ch.is_whitespace())
            .is_some_and(|glyph| glyph.ch.is_ascii_digit())
}

/// Whether the bar `[x0, y0, x1, y1]` is drawn through the stem of `p`: a
/// short thin rule between the P's baseline and its top, on or beside it.
#[cfg(any(feature = "convert", test))]
fn strikes_through(bar: Bounds, p: &GlyphBox) -> bool {
    let [x0, y0, x1, y1] = bar;
    x1 - x0 <= PESO_STRIKE_MAX_PT[0]
        && y1 - y0 <= PESO_STRIKE_MAX_PT[1]
        && x1 - x0 > y1 - y0
        && y0 >= p.y0
        && y1 <= p.y1
        && x0 <= p.gx1 + 2.0
        && x1 >= p.outline_x0 - 2.0
}

/// A single line of text that starts at its box's left edge, with the place
/// of each of its characters on the page.
#[cfg(any(feature = "convert", test))]
struct PlacedRun {
    run: TextOp,
    baseline: f64,
    glyphs: Vec<GlyphBox>,
}

#[cfg(any(feature = "convert", test))]
fn placed_runs(runs: impl Iterator<Item = TextOp>) -> Vec<PlacedRun> {
    runs.filter(|run| {
        matches!(run.align, TextAlign::Left | TextAlign::Justify)
            && !run.wrap
            && !run.text.contains('\n')
    })
    .filter_map(|run| {
        let (baseline, glyphs) = glyph_boxes(&run)?;
        Some(PlacedRun {
            run,
            baseline,
            glyphs,
        })
    })
    .collect()
}

/// The left and right edges of the ink of one character between the page
/// heights `y0` and `y1`; `None` when its outline has no ink on that row.
#[cfg(any(feature = "convert", test))]
fn row_extent(placed: &PlacedRun, glyph: &GlyphBox, y0: f64, y1: f64) -> Option<(f64, f64)> {
    use skrifa::MetadataProvider;
    use skrifa::instance::Size;
    use skrifa::outline::OutlinePen;

    /// Collects where an outline, flattened to short lines, crosses the row
    /// `lo..=hi` (font space: y grows upwards).
    struct Row {
        lo: f32,
        hi: f32,
        at: (f32, f32),
        start: (f32, f32),
        extent: Option<(f32, f32)>,
    }

    impl Row {
        fn line(&mut self, to: (f32, f32)) {
            let from = std::mem::replace(&mut self.at, to);
            let (bottom, top) = (from.1.min(to.1), from.1.max(to.1));
            if top < self.lo || bottom > self.hi {
                return;
            }
            let (a, b) = if (to.1 - from.1).abs() < f32::EPSILON {
                (from.0, to.0)
            } else {
                let x_at = |y: f32| from.0 + (to.0 - from.0) * (y - from.1) / (to.1 - from.1);
                (x_at(bottom.max(self.lo)), x_at(top.min(self.hi)))
            };
            let (left, right) = (a.min(b), a.max(b));
            self.extent = Some(match self.extent {
                Some((x0, x1)) => (x0.min(left), x1.max(right)),
                None => (left, right),
            });
        }

        fn curve(&mut self, point: impl Fn(f32) -> (f32, f32)) {
            const STEPS: u8 = 8;
            for step in 1..=STEPS {
                self.line(point(f32::from(step) / f32::from(STEPS)));
            }
        }
    }

    impl OutlinePen for Row {
        fn move_to(&mut self, x: f32, y: f32) {
            self.at = (x, y);
            self.start = (x, y);
        }
        fn line_to(&mut self, x: f32, y: f32) {
            self.line((x, y));
        }
        fn quad_to(&mut self, cx0: f32, cy0: f32, x: f32, y: f32) {
            let from = self.at;
            self.curve(|t| {
                let u = 1.0 - t;
                (
                    u * u * from.0 + 2.0 * u * t * cx0 + t * t * x,
                    u * u * from.1 + 2.0 * u * t * cy0 + t * t * y,
                )
            });
        }
        fn curve_to(&mut self, cx0: f32, cy0: f32, cx1: f32, cy1: f32, x: f32, y: f32) {
            let from = self.at;
            self.curve(|t| {
                let u = 1.0 - t;
                (
                    u * u * u * from.0
                        + 3.0 * u * u * t * cx0
                        + 3.0 * u * t * t * cx1
                        + t * t * t * x,
                    u * u * u * from.1
                        + 3.0 * u * u * t * cy0
                        + 3.0 * u * t * t * cy1
                        + t * t * t * y,
                )
            });
        }
        fn close(&mut self) {
            let start = self.start;
            self.line(start);
        }
    }

    let run = &placed.run;
    let (sx, sy, tx) = (run.matrix[0], run.matrix[3], run.matrix[4]);
    let face = caption_font(&run.face, run.weight, run.italic);
    let font = &face.font;
    let outline = font.outline_glyphs().get(font.charmap().map(glyph.ch)?)?;
    let rows = [(placed.baseline - y0) / sy, (placed.baseline - y1) / sy];
    let mut row = Row {
        lo: rows[0].min(rows[1]) as f32,
        hi: rows[0].max(rows[1]) as f32,
        at: (0.0, 0.0),
        start: (0.0, 0.0),
        extent: None,
    };
    outline
        .draw((Size::new(run.size as f32), face.location()), &mut row)
        .ok()?;
    let (x0, x1) = row.extent?;
    let page = |x: f32| sx * (glyph.pen_x_local + f64::from(x)) + tx;
    Some((page(x0).min(page(x1)), page(x0).max(page(x1))))
}

/// The ink nearest to the middle of the P `runs[run_index].glyphs[index]`
/// on the row `y0..y1`, among every other character: the right edge of what
/// lies to its left and the left edge of what lies to its right. `None` when
/// another character's ink lies across that middle.
#[cfg(any(feature = "convert", test))]
fn row_neighbours(
    runs: &[PlacedRun],
    run_index: usize,
    index: usize,
    y0: f64,
    y1: f64,
) -> Option<(f64, f64)> {
    let p = &runs[run_index].glyphs[index];
    let centre = (p.outline_x0 + p.outline_x1) / 2.0;
    let mut neighbours = (f64::NEG_INFINITY, f64::INFINITY);
    for (other_run, placed) in runs.iter().enumerate() {
        for (other_index, other) in placed.glyphs.iter().enumerate() {
            if (other_run == run_index && other_index == index)
                || other.ch.is_whitespace()
                || other.y1 <= y0
                || other.y0 >= y1
            {
                continue;
            }
            let Some((x0, x1)) = row_extent(placed, other, y0, y1) else {
                continue;
            };
            if x1 <= centre {
                neighbours.0 = neighbours.0.max(x1);
            } else if x0 >= centre {
                neighbours.1 = neighbours.1.min(x0);
            } else {
                return None;
            }
        }
    }
    Some(neighbours)
}

/// The form draws its peso sign as a capital P with a short rule through the
/// stem. Each such rule is centred on the outline of its P, reaching a little
/// past both sides and keeping clear of every other character of the page's
/// captions. A rule with no room to cross the stem that way stays where the
/// form drew it.
#[cfg(feature = "convert")]
pub(crate) fn place_peso_strikes(rules: &mut [RuleData], captions: &[TextData]) {
    let runs = placed_runs(captions.iter().filter_map(|caption| {
        match text_op(caption, crate::model::IDENTITY_MATRIX) {
            Op::Text(run) => Some(run),
            _ => None,
        }
    }));
    for (run_index, placed) in runs.iter().enumerate() {
        for index in (0..placed.glyphs.len()).filter(|index| is_peso_p(&placed.glyphs, *index)) {
            let p = &placed.glyphs[index];
            for rule in rules.iter_mut() {
                let RuleData::Rect(rect) = rule else {
                    continue;
                };
                let m = rect.matrix;
                if rgb(&rect.fill).is_none_or(|[r, g, b]| r >= 128 || g >= 128 || b >= 128)
                    || paints(&rect.stroke)
                    || m[1] != 0.0
                    || m[2] != 0.0
                    || m[0] <= 0.0
                    || m[3] <= 0.0
                {
                    continue;
                }
                let bar = [
                    m[0] * rect.x + m[4],
                    m[3] * rect.y + m[5],
                    m[0] * (rect.x + rect.w) + m[4],
                    m[3] * (rect.y + rect.h) + m[5],
                ];
                if !strikes_through(bar, p) {
                    continue;
                }
                let Some(stem) = row_extent(placed, p, bar[1], bar[3]) else {
                    continue;
                };
                let Some((left, right)) = row_neighbours(
                    &runs,
                    run_index,
                    index,
                    bar[1] - PESO_STRIKE_CLEAR_PT,
                    bar[3] + PESO_STRIKE_CLEAR_PT,
                ) else {
                    continue;
                };
                let centre = (p.outline_x0 + p.outline_x1) / 2.0;
                let overhang =
                    PESO_STRIKE_OVERHANG_EM * placed.run.size * placed.run.matrix[0].abs();
                let half = ((p.outline_x1 - p.outline_x0) / 2.0 + overhang)
                    .min(centre - left - PESO_STRIKE_CLEAR_PT)
                    .min(right - centre - PESO_STRIKE_CLEAR_PT);
                // Both ends of the strike show past the stem it crosses.
                if centre - half >= stem.0 - PESO_STRIKE_CLEAR_PT
                    || centre + half <= stem.1 + PESO_STRIKE_CLEAR_PT
                {
                    continue;
                }
                let round = |v: f64| (v * 100.0).round() / 100.0;
                rect.x = round((centre - half - m[4]) / m[0]);
                rect.w = round(2.0 * half / m[0]);
            }
        }
    }
}

/// The thickest dark rectangle that is a line, in points.
const THIN_PT: f64 = 1.3;
/// The thickest dark rectangle that is a rule, in points.
const RULE_MAX_PT: f64 = 4.5;
/// How much of a character a rule has to pass, in points, to count as beside
/// it.
const OVERLAP_PT: f64 = 0.25;
/// The gap a caption keeps from the rule above and the rule below it.
const CAPTION_CLEAR_PT: f64 = 0.25;
/// A caption nearer than this to a thick rule is fitted between its rules.
const CAPTION_TOUCH_PT: f64 = 0.2;
/// The gap a part of a caption keeps from the column lines beside it.
const SIDE_CLEAR_PT: f64 = 0.6;
/// A part of a caption nearer than this to a column line is moved off it.
const SIDE_TOUCH_PT: f64 = 0.5;
/// Captions whose baselines differ by no more than this stand on one line.
const SAME_LINE_PT: f64 = 0.15;
/// The smallest share of its size a caption is printed at to fit.
const SMALLEST_FIT: f64 = 0.75;
/// A caption nearer than this to an edge of its cell starts or ends there.
const CELL_EDGE_PT: f64 = 3.0;
/// Characters that draw a line of their own and may cross a rule.
const DRAWN_LINE_CHARS: &str = "_|";
/// A caption whose ink is nearer than this to a thin line stands on it.
const LINE_TOUCH_PT: f64 = 0.05;
/// Rows of item numbers no farther apart than this many times their size
/// belong to one table.
const TABLE_ROW_PITCH: f64 = 4.0;
/// The space between two words of a caption, in ems: a caption moved
/// sideways keeps this far from the caption next to it.
const WORD_GAP_EMS: f64 = 0.25;

/// A dark rule of a page: a line, or a bar up to `RULE_MAX_PT` thick.
#[derive(Clone, Copy)]
struct LineRect {
    x0: f64,
    y0: f64,
    x1: f64,
    y1: f64,
    horiz: bool,
}

impl LineRect {
    fn thickness(&self) -> f64 {
        (self.x1 - self.x0).min(self.y1 - self.y0)
    }
}

/// Where a caption stands: its baseline, its size on the page and the box of
/// each of its characters that prints ink.
#[derive(Clone)]
struct Standing {
    base: f64,
    size: f64,
    glyphs: Vec<Bounds>,
    ink: Bounds,
}

impl Standing {
    fn of(t: &TextOp) -> Option<Self> {
        let (base, glyphs) = glyph_boxes(t)?;
        let glyphs: Vec<Bounds> = glyphs
            .iter()
            .filter(|g| !g.ch.is_whitespace() && !DRAWN_LINE_CHARS.contains(g.ch))
            .map(|g| [g.outline_x0, g.y0, g.outline_x1, g.y1])
            .collect();
        let ink = glyphs.iter().copied().reduce(|a, b| {
            [
                a[0].min(b[0]),
                a[1].min(b[1]),
                a[2].max(b[2]),
                a[3].max(b[3]),
            ]
        })?;
        Some(Standing {
            base,
            size: t.size * t.matrix[3].abs(),
            glyphs,
            ink,
        })
    }

    /// The same caption `dy` further down the page.
    fn lowered(&self, dy: f64) -> Self {
        let lower = |b: &Bounds| [b[0], b[1] + dy, b[2], b[3] + dy];
        Standing {
            base: self.base + dy,
            size: self.size,
            glyphs: self.glyphs.iter().map(lower).collect(),
            ink: lower(&self.ink),
        }
    }

    /// The lower edge of the nearest rule above the caption and the upper
    /// edge of the nearest rule below it. A short mark inside the text (a
    /// peso sign's strike) is no such rule.
    fn band(&self, rules: &[LineRect]) -> (f64, f64) {
        let middle = (self.ink[1] + self.ink[3]) / 2.0;
        let (mut top, mut bottom) = (f64::NEG_INFINITY, f64::INFINITY);
        for rule in rules.iter().filter(|rule| rule.horiz) {
            let inside = rule.y0 >= self.ink[1] && rule.y1 <= self.ink[3];
            if (inside && rule.x1 - rule.x0 < PESO_STRIKE_MAX_PT[0])
                || !self
                    .glyphs
                    .iter()
                    .any(|g| g[2].min(rule.x1) - g[0].max(rule.x0) > OVERLAP_PT)
            {
                continue;
            }
            if rule.y1 <= middle {
                top = top.max(rule.y1);
            } else if rule.y0 >= middle {
                bottom = bottom.min(rule.y0);
            }
        }
        (top, bottom)
    }

    /// How near the caption stands to the nearest thick rule above or below
    /// it, or to the nearest thin line; negative when it runs into one.
    fn rule_gap(&self, rules: &[LineRect], thick: bool) -> f64 {
        let mut nearest = f64::INFINITY;
        for rule in rules
            .iter()
            .filter(|rule| rule.horiz && (rule.thickness() > THIN_PT) == thick)
        {
            for g in &self.glyphs {
                if g[2].min(rule.x1) - g[0].max(rule.x0) <= OVERLAP_PT {
                    continue;
                }
                let gap = if g[1] + g[3] < rule.y0 + rule.y1 {
                    rule.y0 - g[3]
                } else {
                    g[1] - rule.y1
                };
                nearest = nearest.min(gap);
            }
        }
        nearest
    }

    /// How far the ink of two captions is apart; negative when their
    /// characters' boxes overlap.
    fn gap_to(&self, other: &Standing) -> f64 {
        let apart = |a: &Bounds, b: &Bounds| {
            let dx = (a[0] - b[2]).max(b[0] - a[2]);
            let dy = (a[1] - b[3]).max(b[1] - a[3]);
            if dx > 0.0 && dy > 0.0 {
                dx.hypot(dy)
            } else {
                dx.max(dy)
            }
        };
        if apart(&self.ink, &other.ink) > 2.0 * CELL_EDGE_PT {
            return f64::INFINITY;
        }
        let mut nearest = f64::INFINITY;
        for a in &self.glyphs {
            for b in &other.glyphs {
                nearest = nearest.min(apart(a, b));
            }
        }
        nearest
    }
}

/// Whether two captions stand between the same two rules.
fn same_band(a: (f64, f64), b: (f64, f64)) -> bool {
    let same = |a: f64, b: f64| a == b || (a - b).abs() < 0.1;
    same(a.0, b.0) && same(a.1, b.1)
}

/// Whether a caption between the rules `outer` has at least the room of one
/// between the rules `inner`.
fn band_holds(outer: (f64, f64), inner: (f64, f64)) -> bool {
    outer.0 <= inner.0 + 0.1 && outer.1 >= inner.1 - 0.1
}

/// Whether two captions print in one face, weight and size.
fn same_style(a: &TextOp, b: &TextOp) -> bool {
    a.face == b.face
        && a.weight == b.weight
        && a.italic == b.italic
        && (a.size - b.size).abs() < 0.01
        && (a.matrix[0] - b.matrix[0]).abs() < 1e-6
        && (a.matrix[3] - b.matrix[3]).abs() < 1e-6
}

/// Fits captions between the rules above and below them.
///
/// A caption that touches or runs into a thick rule, or that stands on a thin
/// line of a cell too low for it, moves off it by the least distance,
/// together with the other captions of its line that have its room. Lines of one heading that stand one above the other keep
/// the pitch the sheet gave them, or their size when that is less. What
/// does not fit between its rules at its size prints smaller, each caption
/// about the edge of its cell it starts or ends at, or else about its middle.
/// A caption that would end up nearer to another caption than `CAPTION_CLEAR_PT`
/// and nearer than it stood, or that would have to shrink below
/// `SMALLEST_FIT`, stays where it was.
///
/// `sheet_rows` holds each caption's vertical place on the sheet, before any
/// pass moved it.
fn fit_captions_between_rules(captions: &mut [Op], sheet_rows: &[f64], rules: &[LineRect]) {
    let moved = captions.iter().zip(sheet_rows).any(|(op, row)| match op {
        Op::Text(t) => t.matrix[5] != *row,
        _ => false,
    });
    if !moved && !rules.iter().any(|rule| rule.horiz) {
        return;
    }
    let now: Vec<Option<Standing>> = captions
        .iter()
        .map(|op| match op {
            Op::Text(t) => Standing::of(t),
            _ => None,
        })
        .collect();
    let sheet: Vec<Option<Standing>> = captions
        .iter()
        .zip(&now)
        .zip(sheet_rows)
        .map(|((op, now), row)| match op {
            Op::Text(t) => now.as_ref().map(|now| now.lowered(*row - t.matrix[5])),
            _ => None,
        })
        .collect();
    let text = |index: usize| match &captions[index] {
        Op::Text(t) => Some(t),
        _ => None,
    };
    // The lines of one heading around `index`, from the top one down.
    let stack_of = |index: usize| -> Vec<usize> {
        let mut stack = vec![index];
        loop {
            let found = (0..sheet.len()).find(|other| {
                if stack.contains(other) {
                    return false;
                }
                let (Some(a), Some(b)) = (&sheet[*other], text(*other)) else {
                    return false;
                };
                stack.iter().any(|member| {
                    let (Some(c), Some(d)) = (&sheet[*member], text(*member)) else {
                        return false;
                    };
                    let pitch = (a.base - c.base).abs();
                    same_style(b, d)
                        && pitch > SAME_LINE_PT
                        && pitch <= 1.6 * c.size
                        && a.ink[2].min(c.ink[2]) - a.ink[0].max(c.ink[0]) > OVERLAP_PT
                        && same_band(a.band(rules), c.band(rules))
                })
            });
            match found {
                Some(other) => stack.push(other),
                None => break,
            }
        }
        stack.sort_by(|a, b| {
            let base = |index: &usize| sheet[*index].as_ref().map_or(0.0, |s| s.base);
            base(a).total_cmp(&base(b))
        });
        stack
    };

    // Each fitted caption: its index, its share of its size and its baseline.
    let mut fitted: Vec<Vec<(usize, f64, f64)>> = Vec::new();
    let mut seen = vec![false; captions.len()];
    for index in 0..captions.len() {
        let (Some(here), Some(on_sheet), Some(t)) = (&now[index], &sheet[index], text(index))
        else {
            continue;
        };
        if seen[index] {
            continue;
        }
        let touches = here.rule_gap(rules, true) < CAPTION_TOUCH_PT || {
            let (top, bottom) = here.band(rules);
            here.rule_gap(rules, false) < LINE_TOUCH_PT
                && here.ink[3] - here.ink[1] + 2.0 * CAPTION_CLEAR_PT > bottom - top
        };
        if !touches && t.matrix[5] == sheet_rows[index] {
            continue;
        }
        let stack = stack_of(index);
        let pushed_together = stack.windows(2).any(|pair| {
            let pitch =
                |standings: &[Option<Standing>]| match (&standings[pair[0]], &standings[pair[1]]) {
                    (Some(upper), Some(lower)) => lower.base - upper.base,
                    _ => f64::INFINITY,
                };
            pitch(&now) < pitch(&sheet).min(on_sheet.size) - 0.05
        });
        if !touches && !pushed_together {
            continue;
        }
        let clear = CAPTION_CLEAR_PT;
        let plan: Option<Vec<(usize, f64, f64)>> = if stack.len() > 1 {
            let standings: Vec<&Standing> =
                stack.iter().filter_map(|i| sheet[*i].as_ref()).collect();
            let (first, last) = (standings[0], standings[standings.len() - 1]);
            let (top, bottom) = (first.band(rules).0, last.band(rules).1);
            let (rise, fall) = (first.base - first.ink[1], last.ink[3] - last.base);
            let closest: Vec<f64> = standings
                .windows(2)
                .map(|pair| (pair[1].base - pair[0].base).min(pair[0].size.max(pair[1].size)))
                .collect();
            let room = (bottom - clear) - (top + clear);
            let mut bases: Vec<f64> = standings.iter().map(|s| s.base).collect();
            let count = bases.len();
            if rise + closest.iter().sum::<f64>() + fall <= room {
                // Only the lines that have to move do.
                bases[0] = bases[0].max(top + clear + rise);
                bases[count - 1] = bases[count - 1].min(bottom - clear - fall);
                for i in (0..count - 1).rev() {
                    bases[i] = bases[i].min(bases[i + 1] - closest[i]);
                }
                if bases[0] < top + clear + rise {
                    bases[0] = top + clear + rise;
                    for i in 1..count {
                        bases[i] = bases[i].max(bases[i - 1] + closest[i - 1]);
                    }
                }
                Some(
                    stack
                        .iter()
                        .zip(&bases)
                        .map(|(i, base)| (*i, 1.0, *base))
                        .collect(),
                )
            } else {
                let share = room / (rise + closest.iter().sum::<f64>() + fall);
                (share >= SMALLEST_FIT).then(|| {
                    bases[0] = top + clear + share * rise;
                    for i in 1..count {
                        bases[i] = bases[i - 1] + share * closest[i - 1];
                    }
                    stack
                        .iter()
                        .zip(&bases)
                        .map(|(i, base)| (*i, share, *base))
                        .collect()
                })
            }
        } else {
            let band = on_sheet.band(rules);
            let line: Vec<usize> = (0..sheet.len())
                .filter(|other| {
                    *other == index
                        || sheet[*other].as_ref().is_some_and(|mate| {
                            !seen[*other]
                                && (mate.base - on_sheet.base).abs() <= SAME_LINE_PT
                                && band_holds(mate.band(rules), band)
                        })
                })
                .collect();
            // Where the line's baseline may stand when its captions print
            // at `share` of their size.
            let limits = |share: f64| {
                let (mut lo, mut hi) = (f64::NEG_INFINITY, f64::INFINITY);
                for mate in line.iter().filter_map(|i| sheet[*i].as_ref()) {
                    let offset = mate.base - on_sheet.base;
                    lo = lo.max(band.0 + clear - share * (offset - (mate.base - mate.ink[1])));
                    hi = hi.min(band.1 - clear - share * (offset + (mate.ink[3] - mate.base)));
                }
                (lo, hi)
            };
            let (lo, hi) = limits(1.0);
            let placed = if lo <= hi {
                Some((1.0, on_sheet.base.clamp(lo, hi)))
            } else {
                let (lo, hi) = limits(SMALLEST_FIT);
                (lo <= hi).then(|| {
                    let (mut small, mut large) = (SMALLEST_FIT, 1.0);
                    for _ in 0..40 {
                        let share = (small + large) / 2.0;
                        let (lo, hi) = limits(share);
                        if lo <= hi {
                            small = share;
                        } else {
                            large = share;
                        }
                    }
                    let (lo, hi) = limits(small);
                    (small, (lo + hi) / 2.0)
                })
            };
            placed.map(|(share, base)| {
                line.iter()
                    .filter_map(|i| {
                        let mate = sheet[*i].as_ref()?;
                        Some((*i, share, base + share * (mate.base - on_sheet.base)))
                    })
                    .collect()
            })
        };
        for member in &stack {
            seen[*member] = true;
        }
        if let Some(plan) = plan {
            for (member, _, _) in &plan {
                seen[*member] = true;
            }
            fitted.push(plan);
        }
    }

    let columns: Vec<LineRect> = rules.iter().copied().filter(|rule| !rule.horiz).collect();
    for plan in fitted {
        let before: Vec<Op> = plan.iter().map(|(i, _, _)| captions[*i].clone()).collect();
        for (member, share, base) in &plan {
            let (Some(on_sheet), Op::Text(t)) = (&sheet[*member], &mut captions[*member]) else {
                continue;
            };
            let m = &mut t.matrix;
            m[5] = sheet_rows[*member];
            if *share < 1.0 {
                // The edge of its cell the caption starts or ends at, else
                // its middle, keeps its place.
                let beside = |edge: f64, left: bool| {
                    columns.iter().any(|rule| {
                        rule.y1.min(on_sheet.ink[3]) - rule.y0.max(on_sheet.ink[1])
                            > (on_sheet.ink[3] - on_sheet.ink[1]) / 2.0
                            && if left {
                                rule.x1 <= edge && edge - rule.x1 <= CELL_EDGE_PT
                            } else {
                                rule.x0 >= edge && rule.x0 - edge <= CELL_EDGE_PT
                            }
                    })
                };
                let fixed = if beside(on_sheet.ink[0], true) {
                    on_sheet.ink[0]
                } else if beside(on_sheet.ink[2], false) {
                    on_sheet.ink[2]
                } else {
                    (on_sheet.ink[0] + on_sheet.ink[2]) / 2.0
                };
                m[0] *= share;
                m[3] *= share;
                m[4] = share * m[4] + (1.0 - share) * fixed;
                m[5] = share * m[5] + (1.0 - share) * on_sheet.base;
            }
            m[5] += base - on_sheet.base;
        }
        // Nothing fitted may end up in a rule or nearer to another caption.
        let members: Vec<usize> = plan.iter().map(|(i, _, _)| *i).collect();
        let sound = plan.iter().all(|(member, _, _)| {
            let (Some(was), Op::Text(t)) = (&now[*member], &captions[*member]) else {
                return true;
            };
            let Some(is) = Standing::of(t) else {
                return false;
            };
            let band = is.band(rules);
            is.ink[1] - band.0 >= CAPTION_CLEAR_PT - 0.01
                && band.1 - is.ink[3] >= CAPTION_CLEAR_PT - 0.01
                && (0..now.len()).all(|other| {
                    members.contains(&other)
                        || now[other].as_ref().is_none_or(|other| {
                            is.gap_to(other) >= was.gap_to(other).min(CAPTION_CLEAR_PT) - 0.01
                        })
                })
        });
        if !sound {
            for ((member, _, _), op) in plan.iter().zip(before) {
                captions[*member] = op;
            }
        }
    }
}

/// The first character of the word after a column line that stands in a
/// space of the run, when a word of the run stands nearer to that line than
/// `SIDE_TOUCH_PT` or reaches into it.
fn word_beside_column_line(glyphs: &[GlyphBox], columns: &[LineRect]) -> Option<usize> {
    let inked = |g: &&GlyphBox| !g.ch.is_whitespace();
    let top = glyphs
        .iter()
        .filter(inked)
        .map(|g| g.y0)
        .fold(f64::INFINITY, f64::min);
    let bottom = glyphs
        .iter()
        .filter(inked)
        .map(|g| g.y1)
        .fold(f64::NEG_INFINITY, f64::max);
    let mut found: Option<(f64, usize)> = None;
    for rule in columns {
        if rule.y1.min(bottom) - rule.y0.max(top) <= (bottom - top) / 2.0 {
            continue;
        }
        // The first character past the middle of the line, and the last
        // one before it: a line through a word is no column line of the run.
        let centre = (rule.x0 + rule.x1) / 2.0;
        let Some(after) = glyphs
            .iter()
            .position(|g| !g.ch.is_whitespace() && (g.outline_x0 + g.outline_x1) / 2.0 >= centre)
        else {
            continue;
        };
        let Some(before) = glyphs[..after].iter().rposition(|g| !g.ch.is_whitespace()) else {
            continue;
        };
        if before + 1 == after {
            continue;
        }
        let nearest = (rule.x0 - glyphs[before].outline_x1).min(glyphs[after].outline_x0 - rule.x1);
        if nearest < SIDE_TOUCH_PT && found.is_none_or(|(x, _)| rule.x0 < x) {
            found = Some((rule.x0, after));
        }
    }
    found.map(|(_, after)| after)
}

/// Moves a part of a caption off a column line it stands nearer to than
/// `SIDE_TOUCH_PT`, by the least distance that leaves `SIDE_CLEAR_PT` on both
/// its sides. A part wider than its column allows stays where it is.
fn stand_clear_in_column(t: &mut TextOp, columns: &[LineRect]) {
    let Some(standing) = Standing::of(t) else {
        return;
    };
    let ink = standing.ink;
    let middle = (ink[0] + ink[2]) / 2.0;
    let (mut left, mut right) = (f64::NEG_INFINITY, f64::INFINITY);
    for rule in columns {
        if rule.y1.min(ink[3]) - rule.y0.max(ink[1]) <= (ink[3] - ink[1]) / 2.0 {
            continue;
        }
        if rule.x1 <= middle {
            left = left.max(rule.x1);
        } else if rule.x0 >= middle {
            right = right.min(rule.x0);
        }
    }
    let (gap_left, gap_right) = (ink[0] - left, right - ink[2]);
    if gap_left.min(gap_right) >= SIDE_TOUCH_PT
        || right - left < ink[2] - ink[0] + 2.0 * SIDE_CLEAR_PT
    {
        return;
    }
    let dx = if gap_left < gap_right {
        SIDE_CLEAR_PT - gap_left
    } else {
        gap_right - SIDE_CLEAR_PT
    };
    t.matrix[4] += dx;
}

/// Whether a caption is the number of an item: up to three digits, with a
/// capital letter or two after them ("14", "20A").
fn is_item_label(text: &str) -> bool {
    let text = text.trim();
    let digits = text.chars().take_while(char::is_ascii_digit).count();
    let letters = &text[digits..];
    (1..=3).contains(&digits)
        && letters.len() <= 2
        && letters.chars().all(|c| c.is_ascii_uppercase())
}

/// Whether the number of an item carries a letter ("20A", not "20").
fn is_lettered(text: &str) -> bool {
    text.chars().any(|c| c.is_ascii_uppercase())
}

/// The column lines beside a caption: the right edge of the nearest one on
/// its left and the left edge of the nearest one on its right. A line is
/// beside a caption when it passes more than half the caption's height and
/// every character of the caption has its middle on one side of it; a line
/// between two characters is `word_beside_column_line`'s, and a line that
/// only meets the top or the foot of the caption belongs to the row below or
/// above it.
fn columns_beside(standing: &Standing, columns: &[LineRect]) -> (f64, f64) {
    let (top, bottom) = (standing.ink[1], standing.ink[3]);
    let (mut left, mut right) = (f64::NEG_INFINITY, f64::INFINITY);
    for rule in columns {
        if bottom.min(rule.y1) - top.max(rule.y0) <= (bottom - top) / 2.0 {
            continue;
        }
        let before = standing
            .glyphs
            .iter()
            .filter(|g| g[0] + g[2] <= rule.x0 + rule.x1)
            .count();
        if before == 0 {
            left = left.max(rule.x1);
        } else if before == standing.glyphs.len() {
            right = right.min(rule.x0);
        }
    }
    (left, right)
}

/// Keeps captions off the column lines beside them.
///
/// A caption nearer than `CAPTION_TOUCH_PT` to a line beside it moves off it
/// by the least distance that leaves `SIDE_CLEAR_PT` on both its sides, or
/// to the middle of its room where the room is less, down to
/// `CAPTION_CLEAR_PT` on both sides. The numbers of the items of one table
/// (`is_item_label`, one style, all with a letter or all without, on rows no
/// farther apart than `TABLE_ROW_PITCH` sizes) are fitted together: when one
/// of them is wider than the room between its lines, all of them print
/// smaller by one share, each about its middle and on its baseline. Any
/// other caption wider than its room prints smaller the same way, together
/// with the other lines of its heading.
/// A move that would bring a caption nearer to another caption than a space
/// between two words (`WORD_GAP_EMS`), and nearer than it stood, is not made.
fn fit_captions_between_columns(captions: &mut [Op], rules: &[LineRect]) {
    let columns: Vec<LineRect> = rules.iter().copied().filter(|rule| !rule.horiz).collect();
    if columns.is_empty() {
        return;
    }
    let clear = CAPTION_CLEAR_PT;
    let now: Vec<Option<Standing>> = captions
        .iter()
        .map(|op| match op {
            Op::Text(t) => Standing::of(t),
            _ => None,
        })
        .collect();
    let beside: Vec<(f64, f64)> = now
        .iter()
        .map(|standing| match standing {
            Some(standing) => columns_beside(standing, &columns),
            None => (f64::NEG_INFINITY, f64::INFINITY),
        })
        .collect();
    // The numbers of the table of the item number `index`.
    let table_of = |index: usize, captions: &[Op]| -> Vec<usize> {
        let (Some(here), Op::Text(label)) = (&now[index], &captions[index]) else {
            return vec![index];
        };
        let mut rows: Vec<(f64, usize)> = (0..captions.len())
            .filter_map(|other| match (&now[other], &captions[other]) {
                (Some(standing), Op::Text(t))
                    if is_item_label(&t.text)
                        && is_lettered(&t.text) == is_lettered(&label.text)
                        && same_style(t, label) =>
                {
                    Some((standing.base, other))
                }
                _ => None,
            })
            .collect();
        rows.sort_by(|a, b| a.0.total_cmp(&b.0));
        let at = rows
            .iter()
            .position(|(_, other)| *other == index)
            .unwrap_or(0);
        let pitch = TABLE_ROW_PITCH * here.size;
        let (mut first, mut last) = (at, at);
        while first > 0 && rows[first].0 - rows[first - 1].0 <= pitch {
            first -= 1;
        }
        while last + 1 < rows.len() && rows[last + 1].0 - rows[last].0 <= pitch {
            last += 1;
        }
        rows[first..=last].iter().map(|(_, other)| *other).collect()
    };

    // The lines of the heading the caption `index` is a line of.
    let heading_of = |index: usize, captions: &[Op]| -> Vec<usize> {
        let mut lines = vec![index];
        loop {
            let found = (0..captions.len()).find(|other| {
                if lines.contains(other) {
                    return false;
                }
                let (Some(a), Op::Text(b)) = (&now[*other], &captions[*other]) else {
                    return false;
                };
                lines.iter().any(|line| {
                    let (Some(c), Op::Text(d)) = (&now[*line], &captions[*line]) else {
                        return false;
                    };
                    let pitch = (a.base - c.base).abs();
                    same_style(b, d)
                        && pitch > SAME_LINE_PT
                        && pitch <= 1.6 * c.size
                        && a.ink[2].min(c.ink[2]) - a.ink[0].max(c.ink[0]) > OVERLAP_PT
                        && same_band(a.band(rules), c.band(rules))
                })
            });
            match found {
                Some(other) => lines.push(other),
                None => break,
            }
        }
        lines
    };

    let mut seen = vec![false; captions.len()];
    for index in 0..captions.len() {
        let Some(here) = &now[index] else {
            continue;
        };
        let (left, right) = beside[index];
        if seen[index] || (here.ink[0] - left).min(right - here.ink[2]) >= CAPTION_TOUCH_PT {
            continue;
        }
        let label = matches!(&captions[index], Op::Text(t) if is_item_label(&t.text));
        let family = if label {
            table_of(index, captions)
        } else {
            heading_of(index, captions)
        };
        for member in &family {
            seen[*member] = true;
        }
        // The largest share of its size at which every member has its room.
        let share = family
            .iter()
            .filter_map(|member| {
                let (left, right) = beside[*member];
                let ink = now[*member].as_ref()?.ink;
                Some((right - left - 2.0 * clear) / (ink[2] - ink[0]))
            })
            .fold(1.0, f64::min);
        if share < SMALLEST_FIT {
            continue;
        }
        for member in &family {
            let (Some(was), Op::Text(t)) = (&now[*member], &mut captions[*member]) else {
                continue;
            };
            let (left, right) = beside[*member];
            let middle = (was.ink[0] + was.ink[2]) / 2.0;
            let half = share * (was.ink[2] - was.ink[0]) / 2.0;
            if share < 1.0 {
                let m = &mut t.matrix;
                m[0] *= share;
                m[3] *= share;
                m[4] = share * m[4] + (1.0 - share) * middle;
                m[5] = share * m[5] + (1.0 - share) * was.base;
            }
            let (gap_left, gap_right) = (middle - half - left, right - (middle + half));
            let room = gap_left + gap_right;
            // A number that stood on a line is moved off it even where the
            // smaller size alone frees it.
            let touched = (was.ink[0] - left).min(right - was.ink[2]) < CAPTION_TOUCH_PT;
            if !touched || room < 2.0 * clear - 1e-6 {
                continue;
            }
            let fitted = t.clone();
            let word_gap = WORD_GAP_EMS * was.size;
            for stand in [(room / 2.0).min(SIDE_CLEAR_PT), (room / 2.0).min(clear)] {
                let dx = if gap_left < gap_right {
                    stand - gap_left
                } else {
                    gap_right - stand
                };
                t.matrix[4] = fitted.matrix[4] + dx;
                // Not nearer to another caption than it stood.
                let sound = Standing::of(t).is_some_and(|is| {
                    (0..now.len()).all(|other| {
                        family.contains(&other)
                            || now[other].as_ref().is_none_or(|other| {
                                is.gap_to(other) >= was.gap_to(other).min(word_gap) - 0.01
                            })
                    })
                });
                if sound {
                    break;
                }
                *t = fitted.clone();
            }
        }
    }
}

/// Keeps static form captions clear of dark rules.
fn clear_captions_from_lines(ops: &mut Vec<Op>, caption_start: usize) {
    const SKIP_CROSS: &str = "_|-—–/\\()[]{}.,:;●";

    fn is_dark_hex(col: &str) -> bool {
        let Some(hex) = col.strip_prefix('#') else {
            return false;
        };
        let full: String = if hex.len() == 3 {
            hex.chars().flat_map(|c| [c, c]).collect()
        } else if hex.len() == 6 {
            hex.to_string()
        } else {
            return false;
        };
        let r = u8::from_str_radix(&full[0..2], 16).ok();
        let g = u8::from_str_radix(&full[2..4], 16).ok();
        let b = u8::from_str_radix(&full[4..6], 16).ok();
        matches!((r, g, b), (Some(r), Some(g), Some(b)) if r < 128 && g < 128 && b < 128)
    }

    fn inter(ax0: f64, ay0: f64, ax1: f64, ay1: f64, b: LineRect) -> (f64, f64) {
        (
            (ax1.min(b.x1) - ax0.max(b.x0)).max(0.0),
            (ay1.min(b.y1) - ay0.max(b.y0)).max(0.0),
        )
    }

    let mut rules = Vec::new();
    for op in &ops[..caption_start] {
        if let Op::Rect(r) = op {
            if !is_dark_hex(&r.fill) {
                continue;
            }
            let m = r.matrix;
            if m[1].abs() > 1e-4 || m[2].abs() > 1e-4 {
                continue;
            }
            let x0 = (m[0] * r.x + m[4]).min(m[0] * (r.x + r.w) + m[4]);
            let x1 = (m[0] * r.x + m[4]).max(m[0] * (r.x + r.w) + m[4]);
            let y0 = (m[3] * r.y + m[5]).min(m[3] * (r.y + r.h) + m[5]);
            let y1 = (m[3] * r.y + m[5]).max(m[3] * (r.y + r.h) + m[5]);
            let (w, h) = (x1 - x0, y1 - y0);
            if w.min(h) <= RULE_MAX_PT && w.max(h) > 1.0 {
                rules.push(LineRect {
                    x0,
                    y0,
                    x1,
                    y1,
                    horiz: w >= h,
                });
            }
        }
    }
    if rules.is_empty() {
        return;
    }
    let lines: Vec<LineRect> = rules
        .iter()
        .copied()
        .filter(|rule| rule.thickness() <= THIN_PT)
        .collect();
    let sheet_rows: Vec<f64> = ops[caption_start..]
        .iter()
        .map(|op| match op {
            Op::Text(t) => t.matrix[5],
            _ => 0.0,
        })
        .collect();

    // Pass 2: nudge captions vertically when glyphs cross a horizontal line.
    for op in &mut ops[caption_start..] {
        let Op::Text(t) = op else {
            continue;
        };
        let Some((base_y, glyphs)) = glyph_boxes(t) else {
            continue;
        };
        let mut push_up = 0.0_f64;
        let mut push_down = 0.0_f64;
        for g in &glyphs {
            if g.ch.is_whitespace() || SKIP_CROSS.contains(g.ch) {
                continue;
            }
            for &lr in &lines {
                if !lr.horiz || (g.ch == 'P' && (lr.x1 - lr.x0) < 8.0) {
                    continue;
                }
                let (iw, ih) = inter(g.ink_x0, g.y0, g.ink_x1, g.y1, lr);
                if iw > OVERLAP_PT && ih > OVERLAP_PT {
                    let mid_y = (lr.y0 + lr.y1) / 2.0;
                    if mid_y >= base_y - 0.8 {
                        push_up = push_up.max(g.y1 - lr.y0);
                    } else if mid_y <= base_y - 0.8 {
                        push_down = push_down.max(lr.y1 - g.y0);
                    }
                }
            }
        }
        let dy = if push_up > 0.0 && push_down == 0.0 {
            -(push_up + 0.25).min(2.5)
        } else if push_down > 0.0 && push_up == 0.0 {
            (push_down + 0.25).min(2.5)
        } else {
            0.0
        };
        if dy != 0.0 {
            let safe = glyphs.iter().all(|g| {
                if g.ch.is_whitespace() || SKIP_CROSS.contains(g.ch) {
                    return true;
                }
                lines.iter().all(|&lr| {
                    if !lr.horiz || (g.ch == 'P' && (lr.x1 - lr.x0) < 8.0) {
                        return true;
                    }
                    let (iw, ih) = inter(g.ink_x0, g.y0 + dy, g.ink_x1, g.y1 + dy, lr);
                    !(iw > OVERLAP_PT && ih > OVERLAP_PT)
                })
            });
            if safe {
                t.matrix[5] += dy;
            }
        }
    }

    fit_captions_between_rules(&mut ops[caption_start..], &sheet_rows, &rules);

    // Pass 3: clear vertical line crossings (shift single-word captions or split multi-column captions).
    let columns: Vec<LineRect> = rules.iter().copied().filter(|rule| !rule.horiz).collect();
    let mut extra_ops = Vec::new();
    // The captions this pass moved or cut into parts.
    let mut parts = Vec::new();
    for (index, op) in ops.iter_mut().enumerate().skip(caption_start) {
        let Op::Text(t) = op else {
            continue;
        };
        let mut parted = false;
        while let Some((_, glyphs)) = glyph_boxes(t) {
            let mut hit: Option<(usize, LineRect)> = None;
            for (gi, g) in glyphs.iter().enumerate() {
                if g.ch.is_whitespace() || SKIP_CROSS.contains(g.ch) {
                    continue;
                }
                if let Some(&lr) = lines.iter().find(|&&lr| {
                    if lr.horiz {
                        return false;
                    }
                    let (iw, ih) = inter(g.ink_x0, g.y0, g.ink_x1, g.y1, lr);
                    iw > OVERLAP_PT && ih > OVERLAP_PT
                }) {
                    hit = Some((gi, lr));
                    break;
                }
            }
            let Some((gi, lr)) = hit else {
                // A column line in a space of the run, with a word nearly on
                // it: the run parts there, each part to its own column.
                let Some(after) = word_beside_column_line(&glyphs, &columns) else {
                    break;
                };
                let mut rest = t.clone();
                rest.text = t.text[glyphs[after].byte_idx..].to_string();
                rest.x = glyphs[after].pen_x_local;
                t.text = t.text[..glyphs[after].byte_idx].trim_end().to_string();
                extra_ops.push(Op::Text(std::mem::replace(t, rest)));
                parted = true;
                continue;
            };
            let g = &glyphs[gi];
            let dx = (lr.x1 - g.ink_x0 + 0.35).clamp(0.0, 4.0);
            if dx <= 0.0 {
                break;
            }
            parted = true;
            let has_prior_word = glyphs[..gi].iter().any(|p| !p.ch.is_whitespace());
            if !has_prior_word {
                t.matrix[4] += dx;
                break;
            }
            let word_start_gi = glyphs[..=gi]
                .iter()
                .rposition(|p| p.ch.is_whitespace())
                .map(|ws| ws + 1)
                .unwrap_or(gi);
            let split_byte = glyphs[word_start_gi].byte_idx;
            let suffix_x = glyphs[word_start_gi].pen_x_local;
            let prefix = t.text[..split_byte].trim_end().to_string();
            let suffix = t.text[split_byte..].to_string();
            if prefix.is_empty() || suffix.is_empty() {
                t.matrix[4] += dx;
                break;
            }
            let mut next_op = t.clone();
            next_op.text = suffix;
            next_op.x = suffix_x;
            next_op.matrix[4] += dx;
            t.text = prefix;
            let prefix_op = std::mem::replace(t, next_op);
            extra_ops.push(Op::Text(prefix_op));
        }
        if parted {
            parts.push(index);
        }
    }
    parts.extend(ops.len()..ops.len() + extra_ops.len());
    ops.extend(extra_ops);
    for index in parts {
        if let Op::Text(t) = &mut ops[index] {
            stand_clear_in_column(t, &columns);
        }
    }
    fit_captions_between_columns(&mut ops[caption_start..], &rules);
}

/// A target-independent drawing sink. Implementations may be canvas, PDF or
/// raster painters; `paint` feeds them exactly the same operation stream and
/// stops at the first error a painter reports.
pub trait Painter {
    type Error;

    fn begin_page(&mut self, _page: &PageOps) -> Result<(), Self::Error> {
        Ok(())
    }
    fn rect(&mut self, op: &RectOp) -> Result<(), Self::Error>;
    fn path(&mut self, op: &PathOp) -> Result<(), Self::Error>;
    fn image(&mut self, op: &ImageOp) -> Result<(), Self::Error>;
    fn text(&mut self, op: &TextOp) -> Result<(), Self::Error>;
    fn push_clip(&mut self, op: &ClipOp) -> Result<(), Self::Error>;
    fn pop_clip(&mut self) -> Result<(), Self::Error>;
    fn end_page(&mut self, _page: &PageOps) -> Result<(), Self::Error> {
        Ok(())
    }
}

/// Paint every page in order. Page boundaries are implicit in the order of
/// the input slice; multi-page painters consume one `PageOps` at a time.
pub fn paint<P: Painter + ?Sized>(pages: &[PageOps], painter: &mut P) -> Result<(), P::Error> {
    for page in pages {
        painter.begin_page(page)?;
        for op in &page.ops {
            match op {
                Op::Rect(op) => painter.rect(op)?,
                Op::Path(op) => painter.path(op)?,
                Op::Image(op) => painter.image(op)?,
                Op::Text(op) => painter.text(op)?,
                Op::Clip(op) => painter.push_clip(op)?,
                Op::PopClip => painter.pop_clip()?,
            }
        }
        painter.end_page(page)?;
    }
    Ok(())
}

mod fill_areas;

#[cfg(test)]
mod continued_row_tests;

#[cfg(test)]
pub(crate) mod row_line_clearance_tests;

#[cfg(test)]
mod whole_text_tests;

#[cfg(test)]
mod excise_place_tests;

#[cfg(test)]
mod x_mark_tests;

mod line_joins;

mod comb_lines;

#[cfg(test)]
mod comb_line_tests;

mod double_edges;

#[cfg(test)]
mod double_edge_tests;

#[cfg(test)]
mod line_presence_tests;

#[cfg(test)]
mod line_join_tests;

#[cfg(test)]
mod line_weight_tests;

#[cfg(test)]
mod paint_order_tests {
    use super::*;
    use crate::model::identity_matrix;

    fn rect(x: f64, y: f64, w: f64, h: f64, fill: &str) -> RuleData {
        RuleData::Rect(RectRule {
            x,
            y,
            w,
            h,
            fill: fill.to_owned(),
            stroke: String::new(),
            stroke_width: 0.0,
            matrix: identity_matrix(),
        })
    }

    fn boxes(rules: &[RuleData]) -> Vec<(f64, f64, f64, f64, &str)> {
        rules
            .iter()
            .map(|rule| match rule {
                RuleData::Rect(r) => (r.x, r.y, r.w, r.h, r.fill.as_str()),
                _ => panic!("only rectangles here"),
            })
            .collect()
    }

    #[test]
    fn a_line_a_later_fill_only_meets_paints_after_it_and_a_covered_one_stays_hidden() {
        let rules = [
            rect(10.0, 0.0, 0.5, 20.0, "#000000"),
            rect(10.5, 0.0, 30.0, 20.0, "#ffffff"),
            rect(50.0, 0.0, 0.5, 20.0, "#000000"),
            rect(49.0, 0.0, 10.0, 20.0, "#d9d9d9"),
        ];
        let (ordered, first_line) = rule_paint_order(&rules, &[]);
        assert_eq!(first_line, 2);
        assert_eq!(
            boxes(&ordered),
            vec![
                (10.5, 0.0, 30.0, 20.0, "#ffffff"),
                (49.0, 0.0, 10.0, 20.0, "#d9d9d9"),
                (10.0, 0.0, 0.5, 20.0, "#000000"),
            ]
        );
    }

    #[test]
    fn a_white_rule_paints_before_the_black_divider_it_meets() {
        let rules = [
            rect(164.42, 126.26, 0.48, 18.36, "#000000"),
            rect(164.9, 137.18, 56.31, 0.48, "#ffffff"),
        ];
        assert_eq!(
            boxes(&rule_paint_order(&rules, &[]).0),
            vec![
                (164.9, 137.18, 56.31, 0.48, "#ffffff"),
                (164.42, 126.26, 0.48, 18.36, "#000000"),
            ]
        );
    }

    #[test]
    fn a_line_a_later_fill_runs_along_keeps_its_whole_weight() {
        let rules = [
            rect(10.0, 0.0, 1.0, 20.0, "#000000"),
            rect(10.5, 0.0, 30.0, 20.0, "#ffffff"),
        ];
        assert_eq!(
            boxes(&rule_paint_order(&rules, &[]).0),
            vec![
                (10.5, 0.0, 30.0, 20.0, "#ffffff"),
                (10.0, 0.0, 1.0, 20.0, "#000000"),
            ]
        );
    }

    #[test]
    fn a_line_has_one_weight_where_a_fill_runs_along_part_of_its_length() {
        let rules = [
            rect(0.0, 10.0, 60.0, 0.75, "#000000"),
            rect(20.0, 10.375, 25.0, 19.0, "#ffffff"),
        ];
        assert_eq!(
            boxes(&rule_paint_order(&rules, &[]).0),
            vec![
                (20.0, 10.375, 25.0, 19.0, "#ffffff"),
                (0.0, 10.0, 60.0, 0.75, "#000000"),
            ]
        );
    }

    #[test]
    fn fills_that_together_hide_a_stretch_of_a_line_keep_it_hidden() {
        let rules = [
            rect(0.0, 10.0, 60.0, 1.0, "#000000"),
            rect(20.0, 0.0, 20.0, 10.5, "#ffffff"),
            rect(20.0, 10.5, 20.0, 12.0, "#d9d9d9"),
        ];
        assert_eq!(
            boxes(&rule_paint_order(&rules, &[]).0),
            vec![
                (20.0, 0.0, 20.0, 10.5, "#ffffff"),
                (20.0, 10.5, 20.0, 12.0, "#d9d9d9"),
                (0.0, 10.0, 20.0, 1.0, "#000000"),
                (40.0, 10.0, 20.0, 1.0, "#000000"),
            ]
        );
    }

    #[test]
    fn a_light_line_under_a_later_fill_keeps_only_the_part_that_shows() {
        let rules = [
            rect(10.0, 0.0, 1.0, 20.0, "#ffffff"),
            rect(10.5, 0.0, 30.0, 20.0, "#d9d9d9"),
        ];
        assert_eq!(
            boxes(&rule_paint_order(&rules, &[]).0),
            vec![
                (10.5, 0.0, 30.0, 20.0, "#d9d9d9"),
                (10.0, 0.0, 0.5, 20.0, "#ffffff"),
            ]
        );
    }

    #[test]
    fn a_backing_whose_edge_runs_along_a_line_leaves_it_at_its_whole_weight() {
        let (rules, first_line) = rule_paint_order(
            &[rect(0.0, 20.0, 400.0, 0.75, "#000000")],
            &[rect(100.0, 20.375, 50.0, 19.5, "#ffffff")],
        );
        assert_eq!(
            boxes(&rules[first_line..]),
            vec![(0.0, 20.0, 400.0, 0.75, "#000000")]
        );
        let RuleData::Rect(backing) = rect(100.0, 20.375, 50.0, 19.5, "#ffffff") else {
            unreachable!()
        };
        let repainted: Vec<_> = lines_after_backing(&backing, &rules[first_line..]).collect();
        assert_eq!(
            boxes(&repainted),
            vec![(
                100.0 - BACKING_EDGE_PT,
                20.0,
                50.0 + 2.0 * BACKING_EDGE_PT,
                0.75,
                "#000000"
            )]
        );
    }

    #[test]
    fn an_input_box_over_a_comb_still_hides_the_ticks_it_covers() {
        let rules = [
            rect(20.0, 0.0, 0.5, 20.0, "#000000"),
            rect(30.0, 15.0, 0.5, 4.0, "#000000"),
            rect(5.0, 0.4, 40.0, 19.2, "#ffffff"),
        ];
        assert_eq!(
            boxes(&rule_paint_order(&rules, &[]).0),
            vec![
                (5.0, 0.4, 40.0, 19.2, "#ffffff"),
                (20.0, 0.0, 0.5, 0.4, "#000000"),
                (20.0, 0.4 + 19.2, 0.5, 20.0 - (0.4 + 19.2), "#000000"),
            ]
        );
    }

    #[test]
    fn a_transparent_fill_hides_nothing() {
        let line = rect(20.0, 0.0, 0.5, 20.0, "#000000");
        let rules = [line.clone(), rect(5.0, 0.4, 40.0, 19.2, "none")];
        let (ordered, first_line) = rule_paint_order(&rules, &[]);
        assert_eq!(first_line, 1);
        assert_eq!(ordered[1], line);
    }

    fn path(d: &str, fill: &str) -> RuleData {
        RuleData::Path(crate::model::PathRule {
            d: d.to_owned(),
            fill: fill.to_owned(),
            stroke: String::new(),
            stroke_width: 0.0,
            fill_rule: String::new(),
            matrix: identity_matrix(),
        })
    }

    #[test]
    fn the_part_of_a_line_under_a_later_path_image_or_odd_fill_keeps_its_place() {
        let line = rect(20.0, 0.0, 0.5, 20.0, "#000000");
        let mut moved = rect(5.0, 0.5, 40.0, 19.0, "#ffffff");
        if let RuleData::Rect(area) = &mut moved {
            area.matrix = [1.0, 0.0, 0.0, 1.0, 3.0, 0.0];
        }
        let image = RuleData::Image(crate::model::ImageRule {
            href: String::new(),
            x: 15.0,
            y: 5.0,
            w: 10.0,
            h: 10.0,
            matrix: identity_matrix(),
        });
        for (cover, (y0, y1)) in [
            (path("M 10 5 h 20 v 10 h -20 Z", "#ffffff"), (5.0, 15.0)),
            (path("M 10 5 L 30 5 L 30 15 Z", "#808080"), (5.0, 15.0)),
            (image, (5.0, 15.0)),
            (moved, (0.5, 19.5)),
            (
                rect(15.0, 5.0, 10.0, 10.0, "rgba(255,255,255,0.5)"),
                (5.0, 15.0),
            ),
        ] {
            let (ordered, first_line) = rule_paint_order(&[line.clone(), cover.clone()], &[]);
            let spans: Vec<_> = ordered
                .iter()
                .map(|rule| match rule {
                    RuleData::Rect(r) if r.w == 0.5 => Some((r.y, r.y + r.h)),
                    _ => None,
                })
                .collect();
            assert_eq!(first_line, 2, "{cover:?}");
            assert_eq!(
                ordered[1], cover,
                "the cover still paints over the part it reaches"
            );
            assert_eq!(
                spans[0],
                Some((y0, y1)),
                "{cover:?}: the overlapped part keeps its place"
            );
            let moved: Vec<_> = spans[2..].iter().flatten().copied().collect();
            assert_eq!(
                moved,
                vec![(0.0, y0), (y1, 20.0)],
                "{cover:?}: the rest moves after the fills"
            );
        }
    }

    #[test]
    fn a_path_of_the_line_s_own_colour_leaves_the_line_whole() {
        let line = rect(20.0, 0.0, 0.5, 20.0, "#000000");
        let mut stroked = path("M 10 5 L 30 15", "none");
        if let RuleData::Path(shape) = &mut stroked {
            shape.stroke = "#000".to_owned();
            shape.stroke_width = 0.75;
        }
        for cover in [path("M 10 5 L 30 5 L 30 15 Z", "#000000"), stroked] {
            let (ordered, first_line) = rule_paint_order(&[line.clone(), cover.clone()], &[]);
            assert_eq!(first_line, 1, "{cover:?}");
            assert_eq!(ordered, vec![cover, line.clone()]);
        }
    }

    #[test]
    fn a_cover_whose_edge_runs_along_an_ink_line_leaves_the_line_whole() {
        // A frame line 2 pt wide; a picture and a grey stroke each reach 0.6 pt
        // into its thickness along part of its length.
        let line = rect(17.0, 0.0, 2.0, 100.0, "#000000");
        let image = RuleData::Image(crate::model::ImageRule {
            href: String::new(),
            x: 18.4,
            y: 20.0,
            w: 60.0,
            h: 40.0,
            matrix: identity_matrix(),
        });
        let mut stroke = path("M 18.7 30 L 40 60", "none");
        if let RuleData::Path(shape) = &mut stroke {
            shape.stroke = "#d9d9d9".to_owned();
            shape.stroke_width = 0.6;
        }
        for cover in [
            image,
            stroke,
            path("M 18.4 20 h 60 v 40 h -60 Z", "#ffffff"),
        ] {
            let (ordered, first_line) = rule_paint_order(&[line.clone(), cover.clone()], &[]);
            assert_eq!(first_line, 1, "{cover:?}");
            assert_eq!(ordered, vec![cover, line.clone()]);
        }
        // A light line is cut as before: only an ink line has one weight to keep.
        let light = rect(17.0, 0.0, 2.0, 100.0, "#ffffff");
        let cover = path("M 18.4 20 h 60 v 40 h -60 Z", "#d9d9d9");
        let (_, first_line) = rule_paint_order(&[light, cover], &[]);
        assert_eq!(
            first_line, 2,
            "the light line's part in the bounds keeps its place"
        );
    }

    #[test]
    fn for_the_captions_a_line_is_cut_at_every_cover_whatever_ink_it_changes() {
        // A black stroke across an upright black line: the line paints whole,
        // and the captions keep clear of the pieces the stroke's bounds cut.
        let line = rect(20.0, 0.0, 0.5, 20.0, "#000000");
        let mut stroke = path("M 10 5 L 30 15", "none");
        if let RuleData::Path(shape) = &mut stroke {
            shape.stroke = "#000".to_owned();
            shape.stroke_width = 0.75;
        }
        let rules = [line.clone(), stroke.clone()];
        let (areas, pieces, whole_under_cover) = rule_pieces(&rules, &[], Cut::Painted);
        assert!(whole_under_cover);
        assert_eq!((areas, pieces), (vec![stroke], vec![line]));
        let (areas, pieces, whole_under_cover) = rule_pieces(&rules, &[], Cut::EveryCover);
        assert!(!whole_under_cover);
        assert_eq!(
            areas.len(),
            2,
            "the stretch in the stroke's bounds keeps its place"
        );
        assert_eq!(
            pieces.len(),
            2,
            "the line above and below the stroke's bounds"
        );
        let lengths: f64 = areas
            .iter()
            .chain(&pieces)
            .filter_map(|rule| match rule {
                RuleData::Rect(piece) => Some(piece.h),
                _ => None,
            })
            .sum();
        assert!((lengths - 20.0).abs() < 1e-9, "{lengths}");
    }

    #[test]
    fn a_stub_too_short_to_be_a_line_is_not_drawn_again_inside_a_line() {
        // A stub wholly inside a line, and one at the foot of an upright line
        // that reaches into the rule the line stands on.
        let rules = [
            rect(35.0, 10.0, 1.2, 0.72, "#000000"),
            rect(50.0, 30.0, 0.48, 0.64, "#000000"),
            rect(22.0, 10.0, 70.0, 0.72, "#000000"),
            rect(50.0, 20.0, 0.48, 10.24, "#000000"),
            rect(0.0, 30.0, 100.0, 0.64, "#000000"),
        ];
        let (ordered, first_line) = rule_paint_order(&rules, &[]);
        assert_eq!(first_line, 0, "no stub is left among the areas");
        assert_eq!(ordered.len(), 3);
        // A stub clear of every line, and one of another colour, stay.
        let rules = [
            rect(35.0, 12.0, 1.2, 0.72, "#000000"),
            rect(35.0, 10.0, 1.2, 0.72, "#808080"),
            rect(22.0, 10.0, 70.0, 0.72, "#000000"),
        ];
        let (ordered, first_line) = rule_paint_order(&rules, &[]);
        assert_eq!(first_line, 2);
        assert_eq!(ordered[..2], rules[..2]);
    }

    /// A shape without height, as BIR's own pages have them.
    fn flat_shape(y: f64, colour: &str) -> RuleData {
        let mut shape = path(&format!("M 30 {y} C 32 {y} 34 {y} 36 {y} Z"), "none");
        if let RuleData::Path(shape) = &mut shape {
            shape.stroke = colour.to_owned();
            shape.stroke_width = 0.72;
        }
        shape
    }

    #[test]
    fn a_shape_whole_inside_a_line_is_not_drawn_beside_it() {
        let line = rect(20.0, 10.0, 70.0, 1.92, "#000000");
        let rules = [flat_shape(10.48, "#000000"), line.clone()];
        assert_eq!(rule_paint_order(&rules, &[]).0, vec![line.clone()]);
        // Moved with the line, it may reach out of it by a rounding.
        let rules = [flat_shape(10.355, "#000000"), line.clone()];
        assert_eq!(rule_paint_order(&rules, &[]).0, vec![line.clone()]);
        // One that reaches out of the line, and one of another colour, stay.
        for shape in [flat_shape(10.2, "#000000"), flat_shape(10.48, "#808080")] {
            let (ordered, _) = rule_paint_order(&[shape.clone(), line.clone()], &[]);
            assert_eq!(ordered, vec![shape, line.clone()]);
        }
    }

    /// The forms whose own pages have shapes inside their lines, and none of
    /// these shapes is drawn, on a page of the form or an added one, however
    /// far a text moves its rows; one that is drawn reaches clear of the line.
    #[test]
    fn no_page_draws_a_shape_inside_a_line() {
        const CLEAR_PT: f64 = 0.05;
        let mut forms = std::collections::BTreeSet::new();
        let mut filled_sheets = Vec::new();
        for sample in bir_sheet_test_fixtures::print_map_samples() {
            let sheet = crate::embedded_sheet(sample.slug).expect("embedded sheet");
            let line_of_business = "frm2550m:txtLineBus";
            if sample.fields.contains_key(line_of_business) && !forms.contains(sample.slug) {
                // Longer and longer texts, to several pages, move 2550M's
                // rows down its page and to added ones.
                for words in [20, 45, 80, 130, 210, 340, 500] {
                    let mut fields = sample.fields.clone();
                    fields.insert(line_of_business.to_owned(), "TRADE ".repeat(words));
                    let filled = crate::fill_sheet(&sheet, &fields).expect("long text");
                    filled_sheets.push((sample.slug, format!("{words} words"), filled));
                }
                forms.insert(sample.slug);
            }
            let filled = crate::fill_sheet(&sheet, &sample.fields).expect("sample fill");
            filled_sheets.push((sample.slug, sample.sample.to_string(), filled));
        }
        assert_eq!(forms.len(), 1, "2550M prints a long line of business");
        forms.clear();
        for (slug, name, filled) in &filled_sheets {
            for page in filled.papers.iter().flat_map(|paper| &paper.pages) {
                let drawn = lines_of_page(page);
                let lines: Vec<&RectRule> = drawn
                    .lines
                    .iter()
                    .filter_map(|rule| match rule {
                        RuleData::Rect(line) if is_ink(&line.fill) => Some(line),
                        _ => None,
                    })
                    .collect();
                if page.rules.iter().any(|rule| in_a_line(rule, &lines)) {
                    forms.insert(*slug);
                }
                let left = drawn.areas.iter().filter(|rule| {
                    reach_out_of_lines(rule, &lines).is_some_and(|reach| reach < CLEAR_PT)
                });
                assert_eq!(left.count(), 0, "{slug} {name}");
            }
        }
        let forms: Vec<&str> = forms.into_iter().collect();
        assert_eq!(forms, ["0605-1999", "2550m-2007", "2553-1999"]);
    }

    #[test]
    fn overlapping_covers_keep_each_part_of_a_line_once() {
        let rules = [
            rect(20.0, 0.0, 0.5, 20.0, "#000000"),
            path("M 10 2 h 20 v 10 h -20 Z", "#ffffff"),
            path("M 10 6 h 20 v 10 h -20 Z", "#ffffff"),
        ];
        let (ordered, _) = rule_paint_order(&rules, &[]);
        let mut spans: Vec<_> = ordered
            .iter()
            .filter_map(|rule| match rule {
                RuleData::Rect(r) => Some((r.y, r.y + r.h)),
                _ => None,
            })
            .collect();
        spans.sort_by(|a, b| a.0.total_cmp(&b.0));
        assert_eq!(
            spans,
            vec![(0.0, 2.0), (2.0, 12.0), (12.0, 16.0), (16.0, 20.0)],
            "each part of the line paints once"
        );
    }

    #[test]
    fn a_path_that_only_touches_a_line_does_not_hold_it_back() {
        let rules = [
            rect(10.0, 0.0, 0.5, 20.0, "#000000"),
            path("M 10.5 0 h 10 v 20 h -10 Z", "#ffffff"),
        ];
        let (ordered, first_line) = rule_paint_order(&rules, &[]);
        assert_eq!(first_line, 1);
        assert_eq!(ordered, vec![rules[1].clone(), rules[0].clone()]);
    }

    #[test]
    fn a_path_clear_of_a_line_lets_it_paint_after_the_fills_it_meets() {
        let rules = [
            rect(10.0, 0.0, 0.5, 20.0, "#000000"),
            rect(10.5, 0.0, 30.0, 20.0, "#ffffff"),
            path("M 60 0 h 5 v 5 h -5 Z", "#000000"),
        ];
        let (ordered, first_line) = rule_paint_order(&rules, &[]);
        assert_eq!(first_line, 2);
        assert_eq!(ordered[2], rules[0]);
    }

    #[test]
    fn a_stroked_rectangle_is_not_a_line_and_keeps_its_whole_place() {
        let mut stroked = rect(10.0, 0.0, 0.5, 20.0, "#000000");
        if let RuleData::Rect(line) = &mut stroked {
            line.stroke = "#000000".to_owned();
            line.stroke_width = 0.5;
        }
        let rules = [stroked, rect(10.5, 0.0, 30.0, 20.0, "#ffffff")];
        assert_eq!(rule_paint_order(&rules, &[]), (rules.to_vec(), 2));
    }

    #[test]
    fn crossing_lines_of_one_colour_stay_whole() {
        let mut rules = vec![rect(100.0, 0.0, 0.5, 400.0, "#000000")];
        for row in 0..10 {
            rules.push(rect(0.0, 20.0 + 30.0 * f64::from(row), 300.0, 0.5, "#000"));
        }
        let (ordered, first_line) = rule_paint_order(&rules, &[]);
        assert_eq!(first_line, 0);
        assert_eq!(
            ordered.len(),
            11,
            "no line is cut where another of its colour crosses it"
        );
    }

    #[test]
    fn a_backing_repaints_only_the_line_ink_beside_it_and_never_a_line_of_its_own_colour() {
        let (rules, first_line) = rule_paint_order(
            &[
                rect(0.0, 20.0, 400.0, 0.5, "#000000"),
                rect(0.0, 40.0, 400.0, 0.5, "#ffffff"),
            ],
            &[rect(100.0, 20.5, 50.0, 19.5, "#ffffff")],
        );
        let RuleData::Rect(backing) = rect(100.0, 20.5, 50.0, 19.5, "#ffffff") else {
            unreachable!()
        };
        let repainted: Vec<_> = lines_after_backing(&backing, &rules[first_line..]).collect();
        assert_eq!(
            boxes(&repainted),
            vec![(
                100.0 - BACKING_EDGE_PT,
                20.0,
                50.0 + 2.0 * BACKING_EDGE_PT,
                0.5,
                "#000000"
            )],
            "only the black line's ink within the edge band; the white line is left alone"
        );
    }

    #[test]
    fn a_backing_box_repaints_the_lines_it_meets_but_not_what_it_covers() {
        let (rules, first_line) = rule_paint_order(
            &[
                rect(10.0, 0.0, 0.5, 20.0, "#000000"),
                rect(25.0, 0.0, 0.5, 20.0, "#000000"),
                rect(40.0, 0.0, 0.5, 20.0, "#000000"),
            ],
            &[rect(10.5, 0.0, 20.0, 20.0, "#fff")],
        );
        let RuleData::Rect(backing) = rect(10.5, 0.0, 20.0, 20.0, "#fff") else {
            unreachable!()
        };
        assert_eq!(
            boxes(&rules[first_line..]),
            vec![
                (10.0, 0.0, 0.5, 20.0, "#000000"),
                (40.0, 0.0, 0.5, 20.0, "#000000"),
            ],
            "the line under the backing is left out"
        );
        let repainted: Vec<_> = lines_after_backing(&backing, &rules[first_line..]).collect();
        assert_eq!(boxes(&repainted), vec![(10.0, 0.0, 0.5, 20.0, "#000000")]);
    }
}

#[cfg(test)]
mod value_grid_tests {
    use super::*;

    fn value(face: &str, y: f64, h: f64, size: f64, line_height: f64) -> TextData {
        TextData {
            id: String::new(),
            source_index: None,
            text: "1".to_owned(),
            x: 10.0,
            y,
            w: 12.0,
            h,
            face: face.to_owned(),
            size,
            weight: 400,
            italic: false,
            colour: "#000000".to_owned(),
            align: TextAlign::Center,
            anchor: TextAnchor::Middle,
            anchor_y: y + h / 2.0,
            pivot: [6.0, h / 2.0],
            transform: crate::model::IDENTITY_MATRIX,
            letter_spacing: 0.0,
            word_spacing: 0.0,
            line_height,
            wrap: false,
            clip: true,
            font_fallback: false,
        }
    }

    /// The baseline a painter draws a middle-anchored run at, in CSS pixels.
    fn baseline_px(text: &TextData) -> f64 {
        let (ascent, descent) = if text.face == "Tinos" {
            (1825.0, 443.0)
        } else {
            (1854.0, 434.0)
        };
        (text.anchor_y + text.size * (ascent - descent) / 4096.0) * PX_PER_PT
    }

    const A4_HEIGHT_PT: f64 = 841.89;

    #[test]
    fn values_sit_on_the_baselines_the_print_engine_printed() {
        // Field boxes from the printed documents, with the baseline the print
        // engine put each value on (CSS pixels from the form page top).
        for (face, sheet, y, h, size, line_height, printed) in [
            ("Tinos", 0, 150.26, 17.46, 10.488, 17.46, 217.0),
            ("Arimo", 0, 111.74, 19.44, 8.04, 19.44, 166.0),
            ("Arimo", 0, 171.26, 15.9, 8.064, 15.9, 243.0),
            ("Arimo", 1, 194.78, 13.8, 8.04, 13.8, 273.0),
            ("Tinos", 1, 93.14, 15.36, 8.55, 15.36, 138.0),
            ("Arimo", 2, 110.54, 18.12, 9.0, 18.12, 164.0),
            ("Arimo", 3, 142.22, 9.96, 8.91, 9.96, 200.0),
        ] {
            let placed = value_on_pixel_grid(
                &value(face, y, h, size, line_height),
                f64::from(sheet) * A4_HEIGHT_PT,
            );
            assert!(
                (baseline_px(&placed) - printed).abs() < 1e-6,
                "{face} {size}pt in a {h}pt box at {y}pt on sheet {sheet}: baseline {} px, printed {printed} px",
                baseline_px(&placed)
            );
        }
    }

    #[test]
    fn the_same_box_rounds_by_where_its_sheet_starts_in_the_document() {
        let text = value("Arimo", 92.66, 16.56, 8.55, 16.56);
        let printed: Vec<f64> = (4..=6)
            .map(|sheet| baseline_px(&value_on_pixel_grid(&text, f64::from(sheet) * A4_HEIGHT_PT)))
            .collect();
        assert_eq!(printed, vec![139.0, 138.0, 139.0]);
    }

    /// The exact baseline before rounding, in CSS pixels.
    fn exact_px(text: &TextData) -> f64 {
        let size_px = text.size * PX_PER_PT;
        let (ascent, descent) = (
            (1854.0 / 2048.0 * size_px).round(),
            (434.0 / 2048.0 * size_px).round(),
        );
        let line_px = (text.line_height * PX_PER_PT).floor();
        text.y * PX_PER_PT
            + (text.h * PX_PER_PT - line_px) / 2.0
            + ((line_px - (ascent + descent)) / 2.0).floor()
            + ascent
    }

    #[test]
    fn on_any_sheet_a_value_lands_on_a_whole_pixel_less_than_one_pixel_from_its_place() {
        let text = value("Arimo", 92.66, 16.56, 8.55, 16.56);
        let exact = exact_px(&text);
        for tenth in 0..200 {
            // Document tops in tenths of a pixel, past the 0.84 phase where
            // the threshold wraps (A4 sheet 17 starts 0.84 px into a pixel).
            let top = f64::from(tenth) * 0.1 / PX_PER_PT + 17.0 * A4_HEIGHT_PT;
            let placed = baseline_px(&value_on_pixel_grid(&text, top));
            assert!(
                (placed - placed.round()).abs() < 1e-6,
                "top {top}: {placed}"
            );
            assert!(
                (placed - exact).abs() < 1.0,
                "top {top}: {placed} vs {exact}"
            );
        }
    }

    #[test]
    fn a_whole_pixel_more_document_above_a_sheet_changes_nothing() {
        let text = value("Arimo", 92.66, 16.56, 8.55, 16.56);
        for sheet in 0..40 {
            let top = f64::from(sheet) * A4_HEIGHT_PT;
            assert_eq!(
                value_on_pixel_grid(&text, top),
                value_on_pixel_grid(&text, top + 3.0 / PX_PER_PT),
                "sheet {sheet}"
            );
        }
    }

    #[test]
    fn a_two_line_or_wrapped_value_keeps_its_exact_place() {
        let mut two_lines = value("Arimo", 92.66, 26.0, 8.0, 9.2);
        two_lines.text = "first line\nsecond line".to_owned();
        assert_eq!(value_on_pixel_grid(&two_lines, 0.0), two_lines);
        let mut wrapped = value("Arimo", 92.66, 26.0, 8.0, 9.2);
        wrapped.wrap = true;
        assert_eq!(value_on_pixel_grid(&wrapped, 0.0), wrapped);
    }

    #[test]
    fn baseline_anchored_or_transformed_runs_keep_their_place() {
        let mut caption = value("Arimo", 92.66, 16.56, 8.55, 16.56);
        caption.anchor = TextAnchor::Baseline;
        caption.anchor_y = 101.3;
        assert_eq!(value_on_pixel_grid(&caption, 0.0), caption);
        let mut turned = value("Arimo", 92.66, 16.56, 8.55, 16.56);
        turned.transform = [0.0, 1.0, -1.0, 0.0, 0.0, 0.0];
        assert_eq!(value_on_pixel_grid(&turned, 0.0), turned);
    }
}

#[cfg(test)]
mod row_baseline_tests {
    //! Every committed form, blank and through the print-map samples, placed
    //! by `placed_values`: single-line values of one size in one table row
    //! sit on one baseline.
    use std::collections::BTreeMap;

    use super::*;
    use crate::model::FilledCell;

    fn baseline_px(text: &TextData) -> i64 {
        ((text.anchor_y + middle_anchor_drop(text)) * PX_PER_PT).round() as i64
    }

    /// The cells, rules, matrix and document top of one form page or flow
    /// strip.
    type Frame<'a> = (&'a [FilledCell], &'a [RuleData], [f64; 6], f64);

    /// Every form page and flow strip, as `layout` hands them to
    /// `placed_values`.
    fn frames(filled: &FilledSheet) -> Vec<Frame<'_>> {
        let mut frames = Vec::new();
        let mut tops: Vec<f64> = Vec::new();
        let mut next_top = 0.0;
        for paper in &filled.papers {
            let paper_base = tops.len();
            for page in &paper.pages {
                frames.push((
                    page.cells.as_slice(),
                    page.rules.as_slice(),
                    page.transform,
                    next_top,
                ));
                tops.push(next_top);
                next_top += paper.height;
            }
            for strip in &paper.strips {
                let top = match strip.placement {
                    crate::FlowPlacement::Overlay { page_index } => tops[paper_base + page_index],
                    _ => {
                        tops.push(next_top);
                        next_top += paper.height;
                        tops[tops.len() - 1]
                    }
                };
                frames.push((
                    strip.cells.as_slice(),
                    strip.rules.as_slice(),
                    strip.transform,
                    top,
                ));
            }
        }
        frames
    }

    fn on_grid_alone(cells: &[FilledCell], top: f64) -> Vec<Vec<TextData>> {
        cells
            .iter()
            .map(|cell| {
                cell.runs
                    .iter()
                    .map(|run| value_on_pixel_grid(&run.text, top))
                    .collect()
            })
            .collect()
    }

    fn check(label: &str, filled: &FilledSheet, moved: &mut usize, failures: &mut Vec<String>) {
        for (frame, (cells, rules, matrix, top)) in frames(filled).into_iter().enumerate() {
            let values = placed_values(cells, rules, matrix, top);
            // (row top, type size) -> (cell height, baseline, cell)
            type RowValue<'a> = (f64, i64, &'a str);
            let mut rows: BTreeMap<(i64, i64), Vec<RowValue<'_>>> = BTreeMap::new();
            for (cell, values) in cells.iter().zip(&values) {
                let top = ((matrix[3] * cell.cell.y + matrix[5]) * 2.0).round() as i64;
                let height = matrix[3] * cell.cell.h;
                for text in values.iter().filter(|text| sits_on_pixel_grid(text)) {
                    rows.entry((top, (text.size * 100.0).round() as i64))
                        .or_default()
                        .push((height, baseline_px(text), &cell.cell.id));
                }
            }
            for ((row_top, size), values) in &rows {
                for (index, one) in values.iter().enumerate() {
                    for other in &values[index + 1..] {
                        let apart = (one.1 - other.1).abs();
                        if (one.0 - other.0).abs() <= ROW_HEIGHT_REACH_PT
                            && (1..=ROW_BASELINE_REACH_PX).contains(&apart)
                        {
                            failures.push(format!(
                                "{label} frame {frame}, row at {:.1} pt, {:.2} pt values: {} and {} sit {apart} px apart",
                                *row_top as f64 / 2.0,
                                *size as f64 / 100.0,
                                one.2,
                                other.2,
                            ));
                        }
                    }
                }
            }
            *moved += values
                .iter()
                .flatten()
                .zip(on_grid_alone(cells, top).iter().flatten())
                .filter(|(shared, alone)| shared != alone)
                .count();
        }
    }

    #[test]
    fn single_line_values_of_one_size_in_one_table_row_share_one_baseline() {
        let mut moved = 0;
        let mut failures = Vec::new();
        for slug in crate::embedded_slugs() {
            let sheet = crate::embedded_sheet(slug).expect("embedded sheet");
            let filled = crate::fill_sheet(&sheet, &BTreeMap::new()).expect("blank fill");
            check(&format!("{slug} blank"), &filled, &mut moved, &mut failures);
        }
        for sample in bir_sheet_test_fixtures::print_map_samples() {
            let sheet = crate::embedded_sheet(sample.slug).expect("embedded sheet");
            let filled = crate::fill_sheet(&sheet, &sample.fields).expect("sample fill");
            check(&sample.sample, &filled, &mut moved, &mut failures);
        }
        assert!(
            failures.is_empty(),
            "{} rows:\n{}",
            failures.len(),
            failures.join("\n")
        );
        assert!(
            moved > 0,
            "the samples hold rows whose cells round a pixel apart"
        );
    }

    /// Whether a writer key names a TIN or one group of its digits.
    fn names_a_tin(key: &str) -> bool {
        let name = key.rsplit(':').next().unwrap_or(key);
        name.contains("TIN")
            || name.contains("Tin")
            || name.starts_with("tin")
            || name.contains("_tin")
    }

    /// The groups of digits a form draws for one TIN, each a comb of its own,
    /// print on one baseline: on every form, through every print sample.
    #[test]
    fn the_digit_groups_of_a_tin_share_one_baseline() {
        let mut forms: BTreeSet<&str> = BTreeSet::new();
        let mut failures = Vec::new();
        for sample in bir_sheet_test_fixtures::print_map_samples() {
            let sheet = crate::embedded_sheet(sample.slug).expect("embedded sheet");
            let filled = crate::fill_sheet(&sheet, &sample.fields).expect("sample fill");
            for (frame, (cells, rules, matrix, top)) in frames(&filled).into_iter().enumerate() {
                let values = placed_values(cells, rules, matrix, top);
                // (row top, type size) -> baseline -> the TIN's combs
                type Combs<'a> = BTreeMap<i64, BTreeSet<&'a str>>;
                let mut tins: BTreeMap<(i64, i64), Combs<'_>> = BTreeMap::new();
                for (cell, values) in cells.iter().zip(&values) {
                    let comb = cell.cell.comb.is_some() || !cell.cell.comb_slots.is_empty();
                    if !comb || !names_a_tin(&cell.cell.writer_key) {
                        continue;
                    }
                    let top = ((matrix[3] * cell.cell.y + matrix[5]) * 2.0).round() as i64;
                    for text in values.iter().filter(|text| sits_on_pixel_grid(text)) {
                        tins.entry((top, (text.size * 100.0).round() as i64))
                            .or_default()
                            .entry(baseline_px(text))
                            .or_default()
                            .insert(&cell.cell.id);
                    }
                }
                for ((row_top, _), baselines) in &tins {
                    if baselines.values().map(BTreeSet::len).sum::<usize>() > 1 {
                        forms.insert(sample.slug);
                    }
                    if baselines.len() > 1 {
                        failures.push(format!(
                            "{} frame {frame}, TIN at {:.1} pt: baselines {baselines:?} px",
                            sample.sample,
                            *row_top as f64 / 2.0,
                        ));
                    }
                }
            }
        }
        assert!(
            failures.is_empty(),
            "{} TINs:\n{}",
            failures.len(),
            failures.join("\n")
        );
        assert!(
            forms.contains("2550m-2007"),
            "2550M prints its TIN in groups: {forms:?}"
        );
        assert_eq!(
            forms.len(),
            39,
            "forms that print a TIN in groups: {forms:?}"
        );
    }

    /// Rows the native print check found a pixel or two apart.
    const NAMED_ROWS: [(&str, &[&str]); 7] = [
        ("1600wp-2010", &["p1c54", "p1c55", "p1c56", "p1c57"]),
        (
            "1600wp-2010",
            &["p1c62", "p1c63", "p1c64", "p1c65", "p1c66", "p1c67"],
        ),
        ("1702mx-2018c", &["p3c193", "p3c194"]),
        ("1702mx-2018c", &["p3c199", "p3c200"]),
        ("1702mx-2018c", &["p3c205", "p3c206"]),
        (
            "2200a-2020",
            &["p3c96", "p3c97", "p3c98", "p3c99", "p3c101", "p3c102"],
        ),
        (
            "2200t-2020",
            &["p3c132", "p3c133", "p3c134", "p3c135", "p3c137", "p3c138"],
        ),
    ];

    #[test]
    fn the_rows_the_print_check_named_sit_on_one_baseline() {
        let samples = bir_sheet_test_fixtures::print_map_samples();
        for (slug, row) in NAMED_ROWS {
            let (mut printed, mut apart_alone) = (0, false);
            for sample in samples.iter().filter(|sample| sample.slug == slug) {
                let sheet = crate::embedded_sheet(slug).expect("embedded sheet");
                let filled = crate::fill_sheet(&sheet, &sample.fields).expect("sample fill");
                for (cells, rules, matrix, top) in frames(&filled) {
                    let baselines = |values: Vec<Vec<TextData>>| -> Vec<i64> {
                        let mut at: Vec<i64> = cells
                            .iter()
                            .zip(&values)
                            .filter(|(cell, _)| row.contains(&cell.cell.id.as_str()))
                            .flat_map(|(_, values)| values)
                            .filter(|text| sits_on_pixel_grid(text))
                            .map(baseline_px)
                            .collect();
                        at.sort_unstable();
                        at.dedup();
                        at
                    };
                    let shared = baselines(placed_values(cells, rules, matrix, top));
                    if shared.is_empty() {
                        continue;
                    }
                    printed += 1;
                    assert_eq!(
                        shared.len(),
                        1,
                        "{} {row:?}: baselines {shared:?} px",
                        sample.sample
                    );
                    apart_alone |= baselines(on_grid_alone(cells, top)).len() > 1;
                }
            }
            assert!(printed > 0, "{slug} {row:?}: a sample prints the row");
            assert!(
                apart_alone,
                "{slug} {row:?}: its cells round apart on their own"
            );
        }
    }
}

#[cfg(test)]
mod form_paint_order_tests {
    //! Every committed form, blank and through the print-map samples, laid out
    //! by `layout`: no line is painted over by a later fill except where a
    //! path, image or other rule of unknown area overlaps it (that part keeps
    //! its place in sheet order), and after the captions only backing boxes and
    //! the line ink within `BACKING_EDGE_PT` of each paint.
    use std::collections::BTreeMap;

    use super::*;

    /// Contacts shorter than this along a line are corners, not edges.
    const ALONG_MIN_PT: f64 = 1.0;
    /// A gap this small between a fill and a line still wipes the line's edge
    /// pixels in a renderer that rounds fills outwards.
    const BORDER_TOUCH_PT: f64 = 0.02;

    fn rule_of(op: &Op) -> Option<RuleData> {
        Some(match op {
            Op::Rect(rect) => RuleData::Rect(RectRule {
                x: rect.x,
                y: rect.y,
                w: rect.w,
                h: rect.h,
                fill: rect.fill.clone(),
                stroke: rect.stroke.clone(),
                stroke_width: rect.stroke_width,
                matrix: rect.matrix,
            }),
            Op::Path(path) => RuleData::Path(crate::model::PathRule {
                d: path.d.clone(),
                fill: path.fill.clone(),
                stroke: path.stroke.clone(),
                stroke_width: path.stroke_width,
                fill_rule: path.fill_rule.clone(),
                matrix: path.matrix,
            }),
            Op::Image(image) => RuleData::Image(crate::model::ImageRule {
                href: image.href.clone(),
                x: image.x,
                y: image.y,
                w: image.w,
                h: image.h,
                matrix: image.matrix,
            }),
            _ => return None,
        })
    }

    /// 0 touched, 1 half covered, 2 fully covered by `area` over more than
    /// `ALONG_MIN_PT` of the line, or `None`.
    fn contact(line: &RectRule, area: &RectRule) -> Option<usize> {
        let vertical = line.h > line.w;
        let (across, along, width) = if vertical {
            (
                (line.x + line.w).min(area.x + area.w) - line.x.max(area.x),
                (line.y + line.h).min(area.y + area.h) - line.y.max(area.y),
                line.w,
            )
        } else {
            (
                (line.y + line.h).min(area.y + area.h) - line.y.max(area.y),
                (line.x + line.w).min(area.x + area.w) - line.x.max(area.x),
                line.h,
            )
        };
        if along <= ALONG_MIN_PT || across < -BORDER_TOUCH_PT {
            return None;
        }
        Some(if across <= BORDER_TOUCH_PT {
            0
        } else if across < width - BORDER_TOUCH_PT {
            1
        } else {
            2
        })
    }

    /// Lines painted over by a later fill of another colour, and rules other
    /// than backings and their edge repaints painted after the first caption.
    fn faults(ops: &[Op]) -> (Vec<String>, Vec<String>) {
        let rules: Vec<Option<RuleData>> = ops.iter().map(rule_of).collect();
        let mut painted_over = Vec::new();
        for (index, rule) in rules.iter().enumerate() {
            let Some(RuleData::Rect(line)) = rule else {
                continue;
            };
            if !is_line(line) {
                continue;
            }
            let later: Vec<&RuleData> = rules[index + 1..].iter().flatten().collect();
            let unknown_cover = later.iter().any(|rule| match cover_of(rule) {
                Cover::Other(bounds) => overlaps(&rect_bounds(line), &bounds),
                Cover::OneColour(colour, bounds) => {
                    !same_colour(colour, &line.fill) && overlaps(&rect_bounds(line), &bounds)
                }
                Cover::Rect(rect, bounds) => {
                    rect.matrix != line.matrix && overlaps(&rect_bounds(line), &bounds)
                }
                Cover::Nothing => false,
            });
            if unknown_cover {
                continue;
            }
            for (offset, rule) in later.iter().enumerate() {
                let RuleData::Rect(area) = rule else {
                    continue;
                };
                if area.matrix != line.matrix
                    || rgb(&area.fill).is_none()
                    || same_colour(&area.fill, &line.fill)
                    || area.w.min(area.h) <= LINE_MAX_PT
                {
                    continue;
                }
                let Some(kind) = contact(line, area) else {
                    continue;
                };
                let repainted = later[offset + 1..].iter().any(|rule| {
                    matches!(rule, RuleData::Rect(copy) if same_colour(&copy.fill, &line.fill)
                        && contact(copy, area).is_some()
                        && copy.x <= line.x.max(area.x - BACKING_EDGE_PT) + PIECE_MIN_PT
                        && copy.y <= line.y.max(area.y - BACKING_EDGE_PT) + PIECE_MIN_PT)
                });
                if !repainted {
                    painted_over.push(format!(
                        "{} line {:.2},{:.2} {:.2}x{:.2} under {} {:.2},{:.2} {:.2}x{:.2}",
                        ["touched", "half covered", "covered"][kind],
                        line.x,
                        line.y,
                        line.w,
                        line.h,
                        area.fill,
                        area.x,
                        area.y,
                        area.w,
                        area.h
                    ));
                    break;
                }
            }
        }
        let mut late = Vec::new();
        let first_text = ops.iter().position(|op| matches!(op, Op::Text(_)));
        let mut backing: Option<RectRule> = None;
        for op in &ops[first_text.unwrap_or(ops.len())..] {
            if matches!(op, Op::Clip(_)) {
                // An overlay strip follows, in its own paint order.
                break;
            }
            match (op, rule_of(op)) {
                (Op::Text(_), _) => backing = None,
                (_, Some(RuleData::Rect(rect))) if backing.is_none() && !is_line(&rect) => {
                    backing = Some(rect);
                }
                (_, Some(RuleData::Rect(rect))) => {
                    let near = backing.as_ref().is_some_and(|b| {
                        rect.x >= b.x - BACKING_EDGE_PT - PIECE_MIN_PT
                            && rect.y >= b.y - BACKING_EDGE_PT - PIECE_MIN_PT
                            && rect.x + rect.w <= b.x + b.w + BACKING_EDGE_PT + PIECE_MIN_PT
                            && rect.y + rect.h <= b.y + b.h + BACKING_EDGE_PT + PIECE_MIN_PT
                    });
                    if !near {
                        late.push(format!(
                            "{:.2},{:.2} {:.2}x{:.2}",
                            rect.x, rect.y, rect.w, rect.h
                        ));
                    }
                }
                (_, Some(_)) => late.push("a path or image".to_owned()),
                _ => {}
            }
        }
        (painted_over, late)
    }

    fn check(label: &str, filled: &FilledSheet, failures: &mut Vec<String>) {
        for (page_index, page) in layout(filled).expect("layout").iter().enumerate() {
            let (painted_over, late) = faults(&page.ops);
            for fault in painted_over.iter().chain(late.iter()).take(3) {
                failures.push(format!("{label} page {}: {fault}", page_index + 1));
            }
        }
    }

    #[test]
    fn no_line_is_painted_over_and_nothing_but_backings_and_their_edges_follow_the_captions() {
        let slugs = crate::embedded_slugs();
        assert_eq!(slugs.len(), 44, "{slugs:?}");
        let mut failures = Vec::new();
        for slug in &slugs {
            let sheet = crate::embedded_sheet(slug).expect("embedded sheet");
            let filled = crate::fill_sheet(&sheet, &BTreeMap::new()).expect("blank fill");
            check(&format!("{slug} blank"), &filled, &mut failures);
        }
        for sample in bir_sheet_test_fixtures::print_map_samples() {
            let sheet = crate::embedded_sheet(sample.slug).expect("embedded sheet");
            let filled = crate::fill_sheet(&sheet, &sample.fields).expect("sample fill");
            check(&sample.sample, &filled, &mut failures);
        }
        assert!(failures.is_empty(), "{}", failures.join("\n"));
    }

    fn op(rule: RuleData) -> Op {
        rule_op(&rule, crate::model::IDENTITY_MATRIX)
    }

    fn rect(x: f64, y: f64, w: f64, h: f64, fill: &str) -> RuleData {
        RuleData::Rect(RectRule {
            x,
            y,
            w,
            h,
            fill: fill.to_owned(),
            stroke: String::new(),
            stroke_width: 0.0,
            matrix: crate::model::IDENTITY_MATRIX,
        })
    }

    #[test]
    fn the_check_sees_a_fill_painted_over_a_border_and_a_line_painted_over_a_caption() {
        let (painted_over, _) = faults(&[
            op(rect(10.0, 0.0, 0.5, 20.0, "#000000")),
            op(rect(10.0, 0.0, 30.0, 20.0, "#ffffff")),
        ]);
        assert_eq!(painted_over.len(), 1);
        let caption = Op::Text(
            serde_json::from_value(serde_json::json!({
                "face": "Arimo", "size": 8.0, "weight": 400, "italic": false, "x": 0.0,
                "box_x": 0.0, "box_y": 0.0, "anchor_y": 8.0, "anchor": "baseline",
                "pivot": [0.0, 0.0], "w": 0.0, "h": 0.0, "align": "left",
                "matrix": [1.0, 0.0, 0.0, 1.0, 0.0, 0.0],
                "spacing": {"letter": 0.0, "word": 0.0}, "line_height": 0.0, "wrap": false,
                "clip": false, "font_fallback": false, "colour": "#000000", "text": "A"
            }))
            .expect("text op"),
        );
        let (_, late) = faults(&[caption, op(rect(0.0, 4.0, 300.0, 0.5, "#000000"))]);
        assert_eq!(late.len(), 1);
    }
}

#[cfg(test)]
mod caption_model_tests {
    //! The caption passes measure each character where the painters print it:
    //! on the weight instance of its face, and in the symbols face where its
    //! own face lacks the character.
    use super::*;

    #[test]
    fn every_caption_character_stands_where_the_painters_print_it() {
        let mut fonts = crate::pdf::Fonts::default();
        let (mut bold, mut symbols) = (0_usize, 0_usize);
        for slug in crate::embedded_slugs() {
            let sheet = crate::embedded_sheet(slug).expect("embedded sheet");
            let captions = sheet
                .papers
                .iter()
                .flat_map(|paper| &paper.pages)
                .flat_map(|page| &page.captions);
            for caption in captions {
                let Op::Text(run) = text_op(caption, crate::model::IDENTITY_MATRIX) else {
                    unreachable!("a caption is text");
                };
                let Some((_, glyphs)) = glyph_boxes(&run) else {
                    continue;
                };
                let face = crate::pdf::Face {
                    family: run.face.clone(),
                    weight: run.weight,
                    italic: run.italic,
                };
                let fallback = crate::pdf::Fonts::fallback_face(&face);
                fonts.load(&face).expect("caption face");
                fonts.load(&fallback).expect("symbols face");
                let measure = crate::pdf::TextMeasure::new(
                    &fonts.faces[&face],
                    &fonts.faces[&fallback],
                    run.size as f32,
                )
                .expect("face metrics");
                let printed = crate::pdf::lay_out(
                    &run.text,
                    &measure,
                    run.spacing.letter as f32,
                    run.spacing.word as f32,
                )
                .expect("printed glyphs");
                assert_eq!(glyphs.len(), printed.len(), "{slug} {:?}", run.text);
                let mut pen = run.x;
                for (glyph, printed) in glyphs.iter().zip(&printed) {
                    assert!(
                        (glyph.pen_x_local - pen).abs() < 0.01,
                        "{slug} {:?}: {:?} is measured at {:.3} and printed at {pen:.3}",
                        run.text,
                        glyph.ch,
                        glyph.pen_x_local
                    );
                    pen += f64::from(printed.x_advance) * run.size;
                }
                bold += usize::from(run.weight >= 600);
                symbols += usize::from(
                    printed
                        .iter()
                        .any(|glyph| glyph.face == crate::pdf::GlyphFace::Fallback),
                );
            }
        }
        assert!(
            bold > 0 && symbols > 0,
            "the forms print {bold} bold captions and {symbols} with symbols"
        );
    }
}

#[cfg(test)]
mod peso_strike_tests {
    //! The form draws its peso sign as a capital P with a short rule through
    //! the stem. On every printed page that rule is centred on its P, shows on
    //! both sides of the stem and touches no other character: measured on the
    //! ink of the page as the raster painter prints it at 1200 dpi.
    use std::collections::BTreeMap;

    use super::*;

    const DPI: f64 = 1200.0;
    const PX_PER_POINT: f64 = DPI / 72.0;
    /// How far the middle of a strike may stand from the middle of its P.
    const OFF_CENTRE_PT: f64 = 0.1;
    /// Around the P and its strike, the part of the page that is measured.
    const MARGIN_PT: f64 = 12.0;

    /// Dark, unrotated rectangles of a page, each with its `[x0, y0, x1, y1]`.
    fn dark_bars(page: &PageOps) -> Vec<(&RectOp, Bounds)> {
        page.ops
            .iter()
            .filter_map(|op| match op {
                Op::Rect(rect)
                    if rgb(&rect.fill).is_some_and(|[r, g, b]| r < 128 && g < 128 && b < 128)
                        && rect.matrix[1] == 0.0
                        && rect.matrix[2] == 0.0 =>
                {
                    let m = rect.matrix;
                    let (x0, x1) = (m[0] * rect.x + m[4], m[0] * (rect.x + rect.w) + m[4]);
                    let (y0, y1) = (m[3] * rect.y + m[5], m[3] * (rect.y + rect.h) + m[5]);
                    Some((rect, [x0.min(x1), y0.min(y1), x0.max(x1), y0.max(y1)]))
                }
                _ => None,
            })
            .collect()
    }

    /// The printed ink of one part of a page: which of its pixels are dark.
    struct Ink {
        width: usize,
        height: usize,
        dark: Vec<bool>,
    }

    impl Ink {
        /// The page's pixel rows `rows` between its pixel columns `columns`.
        fn of(page: &PageOps, rows: [u32; 2], columns: [usize; 2]) -> Self {
            let image = crate::raster::rasterize_page_band(page, DPI, rows[0], rows[1])
                .expect("rasterized band");
            let stride = image.width_px as usize;
            let columns = [columns[0].min(stride), columns[1].min(stride)];
            let height = image.height_px as usize;
            let dark = (0..height)
                .flat_map(|y| (columns[0]..columns[1]).map(move |x| (y * stride + x) * 4))
                .map(|red| image.rgba[red] < 128)
                .collect();
            Ink {
                width: columns[1] - columns[0],
                height,
                dark,
            }
        }

        /// The dark pixels as `(x, y)`.
        fn pixels(&self) -> impl Iterator<Item = (usize, usize)> + '_ {
            (0..self.dark.len())
                .filter(|index| self.dark[*index])
                .map(|index| (index % self.width, index / self.width))
        }

        /// A number for each pixel: zero where the page is blank, and one
        /// number for all the pixels of each connected shape of ink.
        fn shapes(&self) -> Vec<usize> {
            let mut shape_of = vec![0_usize; self.dark.len()];
            let mut shapes = 0;
            for start in 0..self.dark.len() {
                if !self.dark[start] || shape_of[start] != 0 {
                    continue;
                }
                shapes += 1;
                shape_of[start] = shapes;
                let mut open = vec![start];
                while let Some(index) = open.pop() {
                    let (x, y) = (index % self.width, index / self.width);
                    for ny in y.saturating_sub(1)..=(y + 1).min(self.height - 1) {
                        for nx in x.saturating_sub(1)..=(x + 1).min(self.width - 1) {
                            let next = ny * self.width + nx;
                            if self.dark[next] && shape_of[next] == 0 {
                                shape_of[next] = shapes;
                                open.push(next);
                            }
                        }
                    }
                }
            }
            shape_of
        }
    }

    /// The first and last of the numbers.
    fn span(numbers: impl Iterator<Item = usize>) -> Option<(usize, usize)> {
        numbers.fold(None, |span, number| match span {
            Some((first, last)) => Some((number.min(first), number.max(last))),
            None => Some((number, number)),
        })
    }

    #[test]
    fn every_peso_strike_is_centred_on_its_p_and_touches_no_other_character() {
        let mut strikes: BTreeMap<&str, usize> = BTreeMap::new();
        for slug in crate::embedded_slugs() {
            let sheet = crate::embedded_sheet(slug).expect("embedded sheet");
            let filled = crate::fill_sheet(&sheet, &BTreeMap::new()).expect("blank fill");
            for (page_index, page) in layout(&filled).expect("layout").iter().enumerate() {
                // The model only finds each sign; the ink is what is measured.
                let runs = placed_runs(page.ops.iter().filter_map(|op| match op {
                    Op::Text(run) => Some(run.clone()),
                    _ => None,
                }));
                let text = PageOps {
                    size_pt: page.size_pt,
                    ops: page
                        .ops
                        .iter()
                        .filter(|op| matches!(op, Op::Text(_)))
                        .cloned()
                        .collect(),
                };
                let bars = dark_bars(page);
                let signs = runs.iter().enumerate().flat_map(|(run_index, placed)| {
                    let glyphs = &placed.glyphs;
                    (0..glyphs.len())
                        .filter(|index| is_peso_p(glyphs, *index))
                        .map(move |index| (run_index, placed, index))
                });
                for (run_index, placed, index) in signs {
                    let p = &placed.glyphs[index];
                    for (rect, bar) in bars.iter().filter(|(_, bar)| strikes_through(*bar, p)) {
                        *strikes.entry(slug).or_default() += 1;
                        let at = format!(
                            "{slug} page {}: the strike at {:.2}..{:.2}",
                            page_index + 1,
                            bar[0],
                            bar[2]
                        );
                        let px = |pt: f64| (pt * PX_PER_POINT).max(0.0);
                        let rows = [px(p.y0 - 1.0).floor() as u32, px(p.y1 + 1.0).ceil() as u32];
                        let columns = [
                            px(bar[0] - MARGIN_PT).floor() as usize,
                            px(bar[2] + MARGIN_PT).ceil() as usize,
                        ];
                        let glyphs = Ink::of(&text, rows, columns);
                        let strike = Ink::of(
                            &PageOps {
                                size_pt: page.size_pt,
                                ops: vec![Op::Rect((*rect).clone())],
                            },
                            rows,
                            columns,
                        );
                        let (bar_left, bar_right) =
                            span(strike.pixels().map(|(x, _)| x)).expect("the strike prints");
                        let (bar_top, bar_bottom) =
                            span(strike.pixels().map(|(_, y)| y)).expect("the strike prints");
                        // The P is the shape of ink the strike crosses.
                        let shape_of = glyphs.shapes();
                        let mut crossed: BTreeMap<usize, usize> = BTreeMap::new();
                        for y in bar_top..=bar_bottom {
                            let reach =
                                bar_left.saturating_sub(1)..=(bar_right + 1).min(glyphs.width - 1);
                            for x in reach {
                                let shape = shape_of[y * glyphs.width + x];
                                if shape != 0 {
                                    *crossed.entry(shape).or_default() += 1;
                                }
                            }
                        }
                        assert_eq!(
                            crossed.len(),
                            1,
                            "{at} touches {} characters",
                            crossed.len()
                        );
                        let p_shape = *crossed.keys().next().expect("one character");
                        let of_p =
                            |(x, y): &(usize, usize)| shape_of[y * glyphs.width + x] == p_shape;
                        let (p_left, p_right) = span(glyphs.pixels().filter(of_p).map(|(x, _)| x))
                            .expect("the P prints");
                        let off_centre = ((bar_left + bar_right) as f64
                            - (p_left + p_right) as f64)
                            / 2.0
                            / PX_PER_POINT;
                        assert!(
                            off_centre.abs() < OFF_CENTRE_PT,
                            "{at} stands {off_centre:.2} pt off the middle of its P"
                        );
                        let (stem_left, stem_right) = span(
                            glyphs
                                .pixels()
                                .filter(of_p)
                                .filter(|(_, y)| (bar_top..=bar_bottom).contains(y))
                                .map(|(x, _)| x),
                        )
                        .expect("the strike crosses the P");
                        assert!(
                            bar_left < stem_left && stem_right < bar_right,
                            "{at} does not show on both sides of the stem of its P"
                        );
                        // What the converter places the strike by agrees with
                        // the ink: the stem, and the room to the next characters.
                        let on_page = |column: usize| (columns[0] + column) as f64 / PX_PER_POINT;
                        let stem = row_extent(placed, p, bar[1], bar[3])
                            .unwrap_or_else(|| panic!("{at} is not on the stem of its P"));
                        assert!(
                            (stem.0 - on_page(stem_left)).abs() < OFF_CENTRE_PT
                                && (stem.1 - on_page(stem_right + 1)).abs() < OFF_CENTRE_PT,
                            "{at}: the stem is measured at {:.2}..{:.2} and printed at {:.2}..{:.2}",
                            stem.0,
                            stem.1,
                            on_page(stem_left),
                            on_page(stem_right + 1)
                        );
                        let (left, right) = row_neighbours(&runs, run_index, index, bar[1], bar[3])
                            .unwrap_or_else(|| panic!("{at} lies under another character"));
                        assert!(
                            left < bar[0] && bar[2] < right,
                            "{at} touches the next character (ink ends at {left:.2}, starts at {right:.2})"
                        );
                    }
                }
            }
        }
        assert_eq!(
            strikes,
            BTreeMap::from([("1701-2018", 2), ("1701a-2018", 2), ("1701q-2018", 4)]),
            "the peso signs the forms print"
        );
    }
}

#[cfg(test)]
mod raster_invariance_tests {
    //! The paint order prints the sheet's ink with every line once, at its one
    //! weight: at 600 dpi a page's rules and backings painted in sheet order
    //! and in `layout`'s order differ only in the rounding at edges where a
    //! fill meets a line (no more than two device pixels wide), inside the
    //! stored ink lines themselves, and on a stored line just past its end. A
    //! line along which a fill's edge runs prints at its whole thickness, a
    //! line stored again on a heavier one is that heavier line, and a comb's
    //! mark or end brought to its form's weight keeps its middle: inside a
    //! stored line there is ink at the pixel or within one line width of it
    //! (or, where a mark was brought to the height of its comb, a little
    //! further along the line); where the edge step recorded a line as merged,
    //! dropped or moved, there is ink across from it in the line it prints as.
    //! Past a stored line's end only ink is new: a gap closed between two
    //! stretches of one line, a mark brought to its comb's height or to the
    //! line it rises from, and the line the edge step drew for recorded lines. No fill, and nothing else outside a stored
    //! ink line, differs.
    use std::collections::BTreeMap;

    use super::*;

    const DPI: f64 = 600.0;
    /// How far along a stored line, in device pixels, a comb mark brought to
    /// its comb's height or a closed gap reaches: 1.5 pt.
    const ALONG_PX: f64 = 1.5 * DPI / 72.0;
    /// How far across a stored line, in device pixels, the ink of a line
    /// brought to another weight reaches past it.
    const ACROSS_PX: f64 = 2.0;

    fn sheet_order(filled: &FilledSheet, index: usize, laid: &PageOps) -> PageOps {
        assert!(filled.papers.iter().all(|paper| paper.strips.is_empty()));
        let page = filled
            .papers
            .iter()
            .flat_map(|paper| paper.pages.iter())
            .nth(index)
            .expect("form page");
        // Inset-shadow rings print as their lines in both orders.
        let rules = rings_as_lines(&page.rules);
        let mut ops: Vec<Op> = rules
            .iter()
            .map(|rule| rule_op(rule, page.transform))
            .collect();
        ops.extend(
            backings_of(&page.cells)
                .iter()
                .map(|backing| rule_op(backing, page.transform)),
        );
        PageOps {
            size_pt: laid.size_pt,
            ops,
        }
    }

    fn without_text(page: &PageOps) -> PageOps {
        PageOps {
            size_pt: page.size_pt,
            ops: page
                .ops
                .iter()
                .filter(|op| !matches!(op, Op::Text(_)))
                .cloned()
                .collect(),
        }
    }

    /// The stored ink lines of a form page, in device pixels.
    fn ink_lines(filled: &FilledSheet, index: usize) -> Vec<[f64; 4]> {
        let page = filled
            .papers
            .iter()
            .flat_map(|paper| paper.pages.iter())
            .nth(index)
            .expect("form page");
        let scale = DPI / 72.0;
        page.rules
            .iter()
            .filter_map(|rule| match rule {
                RuleData::Rect(line) if is_line(line) && is_ink(&line.fill) => {
                    let [x0, y0, x1, y1] = rect_bounds(&RectRule {
                        matrix: multiply(page.transform, line.matrix),
                        ..line.clone()
                    });
                    Some([x0 * scale, y0 * scale, x1 * scale, y1 * scale])
                }
                _ => None,
            })
            .collect()
    }

    /// Each line the edge step merged, dropped or moved on a form page and the
    /// line it prints as, in device pixels.
    fn moves_px(filled: &FilledSheet, index: usize) -> Vec<([f64; 4], [f64; 4])> {
        let page = filled
            .papers
            .iter()
            .flat_map(|paper| paper.pages.iter())
            .nth(index)
            .expect("form page");
        let scale = DPI / 72.0;
        let px = |area: [f64; 4]| {
            let [x0, y0, x1, y1] = rect_bounds(&RectRule {
                x: area[0],
                y: area[1],
                w: area[2] - area[0],
                h: area[3] - area[1],
                fill: String::new(),
                stroke: String::new(),
                stroke_width: 0.0,
                matrix: page.transform,
            });
            [x0 * scale, y0 * scale, x1 * scale, y1 * scale]
        };
        edge_moves(filled)[index]
            .iter()
            .map(|moved| (px(moved.from), px(moved.into)))
            .collect()
    }

    /// Whether a pixel lies within `area`, a pixel's rounding apart.
    fn within(area: &[f64; 4], px: f64, py: f64) -> bool {
        px + 1.0 >= area[0] && px <= area[2] + 1.0 && py + 1.0 >= area[1] && py <= area[3] + 1.0
    }

    /// Differing pixels, and those whose whole 3x3 neighbourhood also differs
    /// (a difference wider than two pixels).
    fn differences(
        a: &crate::raster::RasterImage,
        b: &crate::raster::RasterImage,
    ) -> (usize, Vec<(usize, usize)>) {
        let (w, h) = (a.width_px as usize, a.height_px as usize);
        let differs: Vec<bool> = a
            .rgba
            .as_chunks::<4>()
            .0
            .iter()
            .zip(b.rgba.as_chunks::<4>().0)
            .map(|(p, q)| p.iter().zip(q).any(|(x, y)| x.abs_diff(*y) > 64))
            .collect();
        let wide = (1..h - 1)
            .flat_map(|y| (1..w - 1).map(move |x| (x, y)))
            .filter(|&(x, y)| {
                (y - 1..=y + 1).all(|yy| (x - 1..=x + 1).all(|xx| differs[yy * w + xx]))
            })
            .collect();
        (differs.iter().filter(|d| **d).count(), wide)
    }

    #[test]
    fn reordered_rules_print_the_sheet_order_ink_with_each_line_at_its_whole_weight() {
        let mut cases: Vec<(String, FilledSheet, usize)> = [
            "2551q-2018",
            "1800-2018",
            "1702ex-2018",
            "0605-1999",
            "2553-1999",
        ]
        .into_iter()
        .map(|slug| {
            let sheet = crate::embedded_sheet(slug).expect("embedded sheet");
            (
                slug.to_owned(),
                crate::fill_sheet(&sheet, &BTreeMap::new()).expect("blank fill"),
                0,
            )
        })
        .collect();
        // The branch digits stand in a comb of their own (1701 page 2, the
        // spouse's branch code).
        let sheet = crate::embedded_sheet("1701-2018").expect("embedded sheet");
        let fields = BTreeMap::from([
            ("frm1701:txtPg2I1TIN3".to_owned(), "453".to_owned()),
            ("frm1701:txtPg2I1BranchCode".to_owned(), "00001".to_owned()),
        ]);
        let filled = crate::fill_sheet(&sheet, &fields).expect("branch fill");
        let index = filled
            .papers
            .iter()
            .flat_map(|paper| paper.pages.iter())
            .position(|page| {
                page.cells
                    .iter()
                    .any(|cell| cell.cell.id == "p2c15" && cell.runs.len() == 5)
            })
            .expect("the page with the five branch digits");
        cases.push(("1701-2018 branch digits".to_owned(), filled, index));
        let mut wide_areas = Vec::new();
        let mut whole_lines = 0usize;
        for (label, filled, index) in &cases {
            let laid = without_text(&layout(filled).expect("layout")[*index]);
            let old = sheet_order(filled, *index, &laid);
            let a = crate::raster::rasterize_page(&old, DPI).expect("sheet order raster");
            let b = crate::raster::rasterize_page(&laid, DPI).expect("layout raster");
            let (differing, wide) = differences(&a, &b);
            let lines = ink_lines(filled, *index);
            let moves = moves_px(filled, *index);
            let (w, h) = (b.width_px as usize, b.height_px as usize);
            // Whether `layout` paints ink within `reach` pixels of a point.
            let ink_near = |px: f64, py: f64, reach: [f64; 2]| {
                let span = |at: f64, reach: f64, size: usize| {
                    ((at - reach).floor().max(0.0) as usize)
                        ..=((at + reach).ceil() as usize).min(size - 1)
                };
                span(py, reach[1], h).any(|y| {
                    span(px, reach[0], w).any(|x| {
                        b.rgba[4 * (y * w + x)..4 * (y * w + x) + 3]
                            .iter()
                            .map(|channel| u32::from(*channel))
                            .sum::<u32>()
                            < 3 * 128
                    })
                })
            };
            let (mut stray, mut bare) = (0usize, 0usize);
            for &(x, y) in &wide {
                let (px, py) = (x as f64, y as f64);
                let inside = lines.iter().find(|line| within(line, px, py));
                let moved = moves.iter().find(|(from, _)| within(from, px, py));
                if let Some((_, into)) = moved {
                    // On a line the edge step recorded (the pixel lies in that
                    // line's own area, not merely near it): the line it prints
                    // as has ink across from the pixel.
                    whole_lines += 1;
                    let reach = if into[3] - into[1] > into[2] - into[0] {
                        [
                            (px - into[0]).abs().max((px - into[2]).abs()) + 1.0,
                            ALONG_PX,
                        ]
                    } else {
                        [
                            ALONG_PX,
                            (py - into[1]).abs().max((py - into[3]).abs()) + 1.0,
                        ]
                    };
                    if !ink_near(px, py, reach) {
                        bare += 1;
                    }
                } else if let Some(line) = inside {
                    // Inside a stored ink line: its ink is at the pixel, within
                    // one line width of it, or a little further along the line.
                    let (wide_x, wide_y) = (line[2] - line[0], line[3] - line[1]);
                    let width = wide_x.min(wide_y).max(1.0);
                    let across = width;
                    let reach = if wide_y > wide_x {
                        [across, ALONG_PX]
                    } else {
                        [ALONG_PX, across]
                    };
                    whole_lines += 1;
                    if !ink_near(px, py, reach) {
                        bare += 1;
                    }
                } else {
                    // Past the end of a stored ink line, on that line, and ink.
                    let drawn_for_moved = moves.iter().any(|(_, into)| within(into, px, py));
                    let on_a_line = drawn_for_moved
                        || lines.iter().any(|line| {
                            let across = ACROSS_PX;
                            let (reach_x, reach_y) = if line[3] - line[1] > line[2] - line[0] {
                                (across, ALONG_PX)
                            } else {
                                (ALONG_PX, across)
                            };
                            px + reach_x >= line[0]
                                && px <= line[2] + reach_x
                                && py + reach_y >= line[1]
                                && py <= line[3] + reach_y
                        });
                    if !(on_a_line && ink_near(px, py, [0.0, 0.0])) {
                        stray += 1;
                    }
                }
            }
            if stray + bare > 0 {
                wide_areas.push(format!(
                    "{label}: {differing} px differ; in areas wider than two pixels, {stray} lie outside every stored ink line and {bare} inside one with none of its ink near"
                ));
            }
        }
        assert!(wide_areas.is_empty(), "{}", wide_areas.join("\n"));
        assert!(
            whole_lines > 0,
            "the sample pages hold lines a fill's edge runs along"
        );
    }
}

#[cfg(test)]
mod ring_line_tests {
    use super::*;
    use crate::model::identity_matrix;

    fn rect(x: f64, y: f64, w: f64, h: f64) -> RuleData {
        RuleData::Rect(RectRule {
            x,
            y,
            w,
            h,
            fill: "#000000".to_owned(),
            stroke: String::new(),
            stroke_width: 0.0,
            matrix: identity_matrix(),
        })
    }

    fn ring(x: f64, y: f64, w: f64, h: f64, t: f64) -> Vec<RuleData> {
        vec![
            rect(x, y, w, t),
            rect(x, y + h - t, w, t),
            rect(x, y + t, t, h - 2.0 * t),
            rect(x + w - t, y + t, t, h - 2.0 * t),
        ]
    }

    /// Left, top, right and bottom of every rule, in hundredths, sorted.
    fn boxes(rules: &[RuleData]) -> Vec<[i64; 4]> {
        let mut boxes: Vec<_> = rules
            .iter()
            .map(|rule| match rule {
                RuleData::Rect(r) => {
                    [r.x, r.y, r.x + r.w, r.y + r.h].map(|v| (v * 100.0).round() as i64)
                }
                other => panic!("not a rectangle: {other:?}"),
            })
            .collect();
        boxes.sort_unstable();
        boxes
    }

    #[test]
    fn a_box_drawn_as_a_ring_prints_as_four_plain_lines() {
        let out = rings_as_lines(&ring(10.0, 10.0, 20.0, 10.0, 0.72));
        assert_eq!(
            boxes(&out),
            vec![
                [1000, 1000, 1072, 2000],
                [1000, 1000, 3000, 1072],
                [1000, 1928, 3000, 2000],
                [2928, 1000, 3000, 2000],
            ]
        );
    }

    #[test]
    fn neighbouring_rings_share_one_line_between_them() {
        let mut rules = ring(10.0, 10.0, 20.0, 10.0, 0.72);
        rules.extend(ring(30.0, 10.0, 12.0, 10.0, 0.72));
        assert_eq!(
            boxes(&rings_as_lines(&rules)),
            vec![
                [1000, 1000, 1072, 2000],
                [1000, 1000, 4200, 1072],
                [1000, 1928, 4200, 2000],
                [2964, 1000, 3036, 2000],
                [4128, 1000, 4200, 2000],
            ],
            "one top, one bottom, and one divider of the ring's width on the shared edge"
        );
    }

    #[test]
    fn a_ring_edge_on_or_beside_a_form_line_is_that_line() {
        // The form's own box, 0.76 thick: its top, bottom and left lines
        // overlap the rings' edges, its right line lies 0.4 past the last ring.
        let form = vec![
            rect(9.6, 9.6, 33.0, 0.76),
            rect(9.6, 19.64, 33.0, 0.76),
            rect(9.6, 9.6, 0.76, 10.8),
            rect(42.4, 9.6, 0.76, 10.8),
        ];
        let mut rules = form.clone();
        rules.extend(ring(10.0, 10.0, 20.0, 10.0, 0.72));
        rules.extend(ring(30.0, 10.0, 12.0, 10.0, 0.72));
        let out = rings_as_lines(&rules);
        assert_eq!(&out[..4], &form[..], "the form's lines stay as they are");
        assert_eq!(
            boxes(&out[4..]),
            vec![[2962, 1000, 3038, 2000]],
            "only the divider is left, at the weight of the box's lines"
        );
    }

    #[test]
    fn a_ring_line_reaches_the_form_line_that_stands_for_the_ring_s_corner() {
        // The form's line lies 0.3 under the ring: it is the box's bottom
        // edge, and the ring's sides reach it.
        let mut rules = vec![rect(5.0, 20.3, 30.0, 0.72)];
        rules.extend(ring(10.0, 10.0, 20.0, 10.0, 0.72));
        assert_eq!(
            boxes(&rings_as_lines(&rules)),
            vec![
                [500, 2030, 3500, 2102],
                [1000, 1000, 1072, 2102],
                [1000, 1000, 3000, 1072],
                [2928, 1000, 3000, 2102],
            ]
        );
    }

    #[test]
    fn a_hairline_beside_a_ring_does_not_stand_for_its_edge() {
        let mut rules = vec![rect(5.0, 10.1, 30.0, 0.2)];
        rules.extend(ring(10.0, 10.0, 20.0, 10.0, 0.72));
        let out = rings_as_lines(&rules);
        assert_eq!(out.len(), 5, "the hairline and the ring's four lines");
        assert!(boxes(&out).contains(&[1000, 1000, 3000, 1072]));
    }

    #[test]
    fn a_form_line_a_later_fill_hides_does_not_stand_for_a_ring_s_edge() {
        // A line on the ring's left edge, and a white fill over it: the line
        // does not show, so the ring's own edge is drawn.
        let mut rules = vec![rect(9.9, 9.0, 0.72, 12.0)];
        rules.push(RuleData::Rect(RectRule {
            fill: "#ffffff".to_owned(),
            ..match rect(5.0, 5.0, 30.0, 20.0) {
                RuleData::Rect(area) => area,
                other => panic!("not a rectangle: {other:?}"),
            }
        }));
        rules.extend(ring(10.0, 10.0, 20.0, 10.0, 0.72));
        let out = rings_as_lines(&rules);
        assert_eq!(
            boxes(&out[2..]),
            vec![
                [1000, 1000, 1072, 2000],
                [1000, 1000, 3000, 1072],
                [1000, 1928, 3000, 2000],
                [2928, 1000, 3000, 2000],
            ]
        );
    }

    #[test]
    fn a_ring_line_ends_on_the_line_it_meets_and_not_on_one_further_out() {
        // The box's bottom line overlaps the ring's bottom edge; a section
        // line lies 0.5 under the ring, and a hairline 0.1 above it.
        let mut rules = vec![
            rect(5.0, 19.6, 30.0, 0.76),
            rect(5.0, 20.5, 30.0, 0.8),
            rect(5.0, 9.7, 30.0, 0.2),
        ];
        rules.extend(ring(10.0, 10.0, 20.0, 10.0, 0.72));
        let out = rings_as_lines(&rules);
        let sides: Vec<[i64; 4]> = boxes(&out[3..])
            .into_iter()
            .filter(|side| side[3] - side[1] > side[2] - side[0])
            .collect();
        assert_eq!(
            sides,
            vec![[998, 1000, 1074, 2000], [2926, 1000, 3002, 2000]],
            "the sides, at the weight of the box's bottom line, end on the ring's own edges"
        );
    }

    #[test]
    fn every_edge_of_every_ring_is_ink_on_the_forms_that_store_rings() {
        let mut edges = 0usize;
        let mut bare = Vec::new();
        for slug in ["0605-1999", "1600wp-2010", "2550m-2007", "2553-1999"] {
            let sheet = crate::embedded_sheet(slug).expect("embedded sheet");
            let filled =
                crate::fill_sheet(&sheet, &std::collections::BTreeMap::new()).expect("blank fill");
            for page in filled.papers.iter().flat_map(|paper| &paper.pages) {
                let mut rings = Vec::new();
                let mut at = 0;
                while at < page.rules.len() {
                    match page.rules.get(at..at + 4).and_then(inset_ring) {
                        Some(ring) => {
                            rings.push(ring);
                            at += 4;
                        }
                        None => at += 1,
                    }
                }
                let (drawn, _) =
                    rule_paint_order(&rings_as_lines(&page.rules), &backings_of(&page.cells));
                let ink: Vec<&RectRule> = drawn
                    .iter()
                    .filter_map(|rule| match rule {
                        RuleData::Rect(rect) if is_ink(&rect.fill) => Some(rect),
                        _ => None,
                    })
                    .collect();
                for (cell, width) in &rings {
                    let (right, bottom) = (cell.x + cell.w, cell.y + cell.h);
                    // Each edge: where it lies across, and its length between
                    // the ring's corners.
                    for (name, upright, near, far, from, to) in [
                        ("top", false, cell.y, cell.y + width, cell.x, right),
                        ("bottom", false, bottom - width, bottom, cell.x, right),
                        ("left", true, cell.x, cell.x + width, cell.y, bottom),
                        ("right", true, right - width, right, cell.y, bottom),
                    ] {
                        edges += 1;
                        // Ink within the ring's width of the edge, along it.
                        let mut along: Vec<(f64, f64)> = ink
                            .iter()
                            .filter(|rect| rect.matrix == cell.matrix)
                            .map(|rect| {
                                if upright {
                                    ((rect.x, rect.x + rect.w), (rect.y, rect.y + rect.h))
                                } else {
                                    ((rect.y, rect.y + rect.h), (rect.x, rect.x + rect.w))
                                }
                            })
                            .filter(|((ink_near, ink_far), _)| {
                                (ink_near - far).max(near - ink_far) < *width
                            })
                            .map(|(_, span)| span)
                            .collect();
                        along.sort_by(|a, b| a.0.total_cmp(&b.0));
                        let mut reach = from + width;
                        for (ink_from, ink_to) in along {
                            if ink_from > reach + 0.02 {
                                break;
                            }
                            reach = reach.max(ink_to);
                        }
                        if reach < to - width - 0.02 {
                            bare.push(format!(
                                "{slug}: {name} edge of the ring at {:.2},{:.2} is bare from {reach:.2}",
                                cell.x, cell.y
                            ));
                        }
                    }
                }
            }
        }
        assert_eq!(edges, 35 * 4, "ring edges checked");
        assert!(bare.is_empty(), "{}", bare.join("\n"));
    }

    #[test]
    fn rectangles_that_only_look_like_part_of_a_ring_stay_rectangles() {
        let mut rules = ring(10.0, 10.0, 20.0, 10.0, 0.72);
        if let RuleData::Rect(right) = &mut rules[3] {
            right.x += 0.1;
        }
        assert_eq!(rings_as_lines(&rules), rules);
        let thick = ring(10.0, 10.0, 20.0, 10.0, 1.5);
        assert_eq!(rings_as_lines(&thick), thick);
        let mut grey = ring(10.0, 10.0, 20.0, 10.0, 0.72);
        if let RuleData::Rect(left) = &mut grey[2] {
            left.fill = "#c0c0c0".to_owned();
        }
        assert_eq!(rings_as_lines(&grey), grey);
    }

    #[test]
    fn the_forms_that_store_rings_draw_them_as_lines_and_no_picture_of_a_ring() {
        let mut found = std::collections::BTreeMap::new();
        for slug in crate::embedded_slugs() {
            let sheet = crate::embedded_sheet(slug).expect("embedded sheet");
            let filled =
                crate::fill_sheet(&sheet, &std::collections::BTreeMap::new()).expect("blank fill");
            let (mut rings, mut pictures) = (0usize, 0usize);
            for rules in filled.papers.iter().flat_map(|paper| {
                paper
                    .pages
                    .iter()
                    .map(|page| &page.rules)
                    .chain(paper.strips.iter().map(|strip| &strip.rules))
            }) {
                pictures += rules
                    .iter()
                    .filter(|rule| matches!(rule, RuleData::Image(_)))
                    .count();
                let mut at = 0;
                while at < rules.len() {
                    if rules.get(at..at + 4).and_then(inset_ring).is_some() {
                        rings += 1;
                        at += 4;
                    } else {
                        at += 1;
                    }
                }
            }
            let drawn = layout(&filled)
                .expect("layout")
                .iter()
                .flat_map(|page| &page.ops)
                .filter(|op| matches!(op, Op::Image(_)))
                .count();
            assert_eq!(drawn, pictures, "{slug}: only the sheet's own pictures");
            if rings > 0 {
                found.insert(slug, rings);
            }
        }
        assert_eq!(
            found,
            std::collections::BTreeMap::from([
                ("0605-1999", 7),
                ("1600wp-2010", 14),
                ("2550m-2007", 7),
                ("2553-1999", 7),
            ])
        );
    }
}

#[cfg(test)]
mod caption_fit_tests {
    //! On every page of the 44 forms, the captions as the caption pass leaves
    //! them: clear of the thick rules above and below them and of the lines
    //! of a cell too low for them, clear of the column lines beside the
    //! parts the pass moved or cut and beside the item labels, and with the
    //! lines of one heading as far apart as the sheet set them.
    use std::sync::OnceLock;

    use super::*;

    /// A rule thicker than this is a thick rule, up to `THICKEST_PT`.
    const LINE_PT: f64 = 1.3;
    const THICKEST_PT: f64 = 4.5;
    /// How much of a character a rule has to pass to stand above or below it.
    const BESIDE_PT: f64 = 0.25;
    /// The least gap between a caption and a thick rule.
    const RULE_GAP_PT: f64 = 0.2;
    /// The least gap between a part of a caption and a column line.
    const COLUMN_GAP_PT: f64 = 0.5;
    /// The room a part needs on both sides to be moved off a column line.
    const COLUMN_ROOM_PT: f64 = 0.6;
    /// A caption nearer than this to a thin line stands on it.
    const LINE_GAP_PT: f64 = 0.05;
    /// The gap a fitted caption keeps from the rules of its cell.
    const FIT_GAP_PT: f64 = 0.25;

    /// One caption: its run, its baseline and the box of each inked character.
    struct Caption {
        run: TextOp,
        base: f64,
        glyphs: Vec<Bounds>,
        /// For each character box, whether a space comes before it.
        after_space: Vec<bool>,
    }

    impl Caption {
        fn of(run: &TextOp) -> Option<Self> {
            let (base, boxes) = glyph_boxes(run)?;
            let mut glyphs = Vec::new();
            let mut after_space = Vec::new();
            let mut space = false;
            for g in &boxes {
                if g.ch.is_whitespace() {
                    space = true;
                } else if !"_|".contains(g.ch) {
                    glyphs.push([g.outline_x0, g.y0, g.outline_x1, g.y1]);
                    after_space.push(space);
                    space = false;
                }
            }
            (!glyphs.is_empty()).then(|| Caption {
                run: run.clone(),
                base,
                glyphs,
                after_space,
            })
        }

        fn ink(&self) -> Bounds {
            self.glyphs.iter().fold(
                [
                    f64::INFINITY,
                    f64::INFINITY,
                    f64::NEG_INFINITY,
                    f64::NEG_INFINITY,
                ],
                |a, b| {
                    [
                        a[0].min(b[0]),
                        a[1].min(b[1]),
                        a[2].max(b[2]),
                        a[3].max(b[3]),
                    ]
                },
            )
        }

        fn size(&self) -> f64 {
            self.run.size * self.run.matrix[3].abs()
        }

        /// Whether a column line stands beside this caption's line of text.
        fn beside(&self, rule: &Bounds) -> bool {
            let ink = self.ink();
            rule[3].min(ink[3]) - rule[1].max(ink[1]) > (ink[3] - ink[1]) / 2.0
        }
    }

    struct Page {
        name: String,
        /// Dark rules up to `THICKEST_PT` thick: `[x0, y0, x1, y1]`.
        rules: Vec<Bounds>,
        /// The captions where the sheet has them, and as the pass leaves them:
        /// the same index is the same caption, and the parts the pass cut off
        /// follow.
        sheet: Vec<Option<Caption>>,
        laid: Vec<Option<Caption>>,
    }

    fn pages() -> &'static [Page] {
        static PAGES: OnceLock<Vec<Page>> = OnceLock::new();
        PAGES.get_or_init(|| {
            let mut pages = Vec::new();
            for slug in crate::embedded_slugs() {
                let sheet = crate::embedded_sheet(slug).expect("embedded sheet");
                let filled = crate::fill_sheet(&sheet, &std::collections::BTreeMap::new())
                    .expect("blank fill");
                let laid = layout(&filled).expect("layout");
                let form_pages = filled.papers.iter().flat_map(|paper| &paper.pages);
                for (number, (page, laid)) in form_pages.zip(&laid).enumerate() {
                    let start = laid
                        .ops
                        .iter()
                        .position(|op| matches!(op, Op::Text(_)))
                        .unwrap_or(laid.ops.len());
                    let mut ops = laid.ops[..start].to_vec();
                    let rules = ops
                        .iter()
                        .filter_map(|op| match op {
                            Op::Rect(rect)
                                if rgb(&rect.fill)
                                    .is_some_and(|[r, g, b]| r < 128 && g < 128 && b < 128)
                                    && rect.matrix[1] == 0.0
                                    && rect.matrix[2] == 0.0 =>
                            {
                                let m = rect.matrix;
                                let (x0, x1) =
                                    (m[0] * rect.x + m[4], m[0] * (rect.x + rect.w) + m[4]);
                                let (y0, y1) =
                                    (m[3] * rect.y + m[5], m[3] * (rect.y + rect.h) + m[5]);
                                let b = [x0.min(x1), y0.min(y1), x0.max(x1), y0.max(y1)];
                                let (w, h) = (b[2] - b[0], b[3] - b[1]);
                                (w.min(h) <= THICKEST_PT && w.max(h) > 1.0).then_some(b)
                            }
                            _ => None,
                        })
                        .collect();
                    let runs = |ops: &[Op]| -> Vec<Option<Caption>> {
                        ops.iter()
                            .map(|op| match op {
                                Op::Text(run) => Caption::of(run),
                                _ => None,
                            })
                            .collect()
                    };
                    let on_sheet: Vec<Op> = page
                        .captions
                        .iter()
                        .map(|caption| text_op(caption, page.transform))
                        .collect();
                    ops.extend(on_sheet.iter().cloned());
                    clear_captions_from_lines(&mut ops, start);
                    pages.push(Page {
                        name: format!("{slug} p{}", number + 1),
                        rules,
                        sheet: runs(&on_sheet),
                        laid: runs(&ops[start..]),
                    });
                }
            }
            pages
        })
    }

    fn flat(rule: &Bounds) -> bool {
        rule[2] - rule[0] >= rule[3] - rule[1]
    }

    fn fail(found: &[String], what: &str) {
        assert!(
            found.is_empty(),
            "{} {what}:\n{}",
            found.len(),
            found.join("\n")
        );
    }

    #[test]
    fn no_caption_stands_on_or_in_a_thick_rule() {
        let mut found = Vec::new();
        for page in pages() {
            let thick: Vec<&Bounds> = page
                .rules
                .iter()
                .filter(|rule| flat(rule) && rule[3] - rule[1] > LINE_PT)
                .collect();
            for caption in page.laid.iter().flatten() {
                let mut nearest: Option<(f64, f64)> = None;
                for g in &caption.glyphs {
                    for rule in thick
                        .iter()
                        .filter(|rule| g[2].min(rule[2]) - g[0].max(rule[0]) > BESIDE_PT)
                    {
                        let gap = if g[1] + g[3] < rule[1] + rule[3] {
                            rule[1] - g[3]
                        } else {
                            g[1] - rule[3]
                        };
                        if nearest.is_none_or(|(least, _)| gap < least) {
                            nearest = Some((gap, rule[3] - rule[1]));
                        }
                    }
                }
                if let Some((gap, rule)) = nearest.filter(|(gap, _)| *gap < RULE_GAP_PT - 1e-6) {
                    found.push(format!(
                        "{} {:?}: {gap:.2} pt from a {rule:.1} pt rule",
                        page.name, caption.run.text
                    ));
                }
            }
        }
        fail(&found, "captions touch or run into a thick rule");
    }

    #[test]
    fn a_part_of_a_caption_keeps_a_gap_from_the_column_lines_beside_it() {
        let mut found = Vec::new();
        for page in pages() {
            let columns: Vec<&Bounds> = page.rules.iter().filter(|rule| !flat(rule)).collect();
            for (index, caption) in page.laid.iter().enumerate() {
                let Some(caption) = caption else {
                    continue;
                };
                let ink = caption.ink();
                // A column line in a space of the run: the words on its two
                // sides keep off it.
                for rule in columns.iter().filter(|rule| caption.beside(rule)) {
                    if caption
                        .glyphs
                        .iter()
                        .any(|g| g[0] < rule[2] && g[2] > rule[0])
                    {
                        continue;
                    }
                    let Some(after) = caption.glyphs.iter().position(|g| g[0] >= rule[2]) else {
                        continue;
                    };
                    if after == 0 || !caption.after_space[after] {
                        continue;
                    }
                    let gap = (rule[0] - caption.glyphs[after - 1][2])
                        .min(caption.glyphs[after][0] - rule[2]);
                    if gap < COLUMN_GAP_PT - 1e-6 {
                        found.push(format!(
                            "{} {:?}: a word {gap:.2} pt from the column line at {:.1}",
                            page.name, caption.run.text, rule[0]
                        ));
                    }
                }
                // A part the pass moved sideways or cut off keeps off the
                // lines of its column, when the column has the room.
                let on_sheet = page.sheet.get(index).and_then(Option::as_ref);
                if on_sheet.is_some_and(|sheet| {
                    sheet.run.text == caption.run.text
                        && (sheet.run.matrix[4] - caption.run.matrix[4]).abs() < 1e-9
                        && (sheet.run.matrix[0] - caption.run.matrix[0]).abs() < 1e-9
                }) {
                    continue;
                }
                let middle = (ink[0] + ink[2]) / 2.0;
                let (mut left, mut right) = (f64::NEG_INFINITY, f64::INFINITY);
                for rule in columns.iter().filter(|rule| caption.beside(rule)) {
                    if rule[2] <= middle {
                        left = left.max(rule[2]);
                    } else if rule[0] >= middle {
                        right = right.min(rule[0]);
                    }
                }
                let gap = (ink[0] - left).min(right - ink[2]);
                if gap < COLUMN_GAP_PT - 1e-6
                    && right - left >= ink[2] - ink[0] + 2.0 * COLUMN_ROOM_PT
                {
                    found.push(format!(
                        "{} {:?}: {gap:.2} pt from a line of its column, which is {:.1} pt wide for {:.1} pt of text",
                        page.name,
                        caption.run.text,
                        right - left,
                        ink[2] - ink[0]
                    ));
                }
            }
        }
        fail(&found, "parts of captions stand on a column line");
    }

    #[test]
    fn the_lines_of_one_heading_stay_as_far_apart_as_the_sheet_set_them() {
        let mut found = Vec::new();
        let mut headings = 0_usize;
        for page in pages() {
            let between = |a: &Caption, b: &Caption| {
                let (ia, ib) = (a.ink(), b.ink());
                page.rules.iter().any(|rule| {
                    flat(rule)
                        && rule[1] > a.base
                        && rule[3] < b.base
                        && rule[0] < ia[2].min(ib[2])
                        && rule[2] > ia[0].max(ib[0])
                })
            };
            for (upper_index, upper) in page.sheet.iter().enumerate() {
                for (lower_index, lower) in page.sheet.iter().enumerate() {
                    let (Some(upper), Some(lower)) = (upper, lower) else {
                        continue;
                    };
                    let pitch = lower.base - upper.base;
                    let (a, b) = (&upper.run, &lower.run);
                    let (ia, ib) = (upper.ink(), lower.ink());
                    if pitch <= 0.15
                        || pitch > 1.6 * upper.size()
                        || a.face != b.face
                        || a.weight != b.weight
                        || a.italic != b.italic
                        || (upper.size() - lower.size()).abs() > 0.01
                        || ia[2].min(ib[2]) - ia[0].max(ib[0]) <= BESIDE_PT
                        || between(upper, lower)
                    {
                        continue;
                    }
                    headings += 1;
                    let (Some(Some(upper_laid)), Some(Some(lower_laid))) =
                        (page.laid.get(upper_index), page.laid.get(lower_index))
                    else {
                        continue;
                    };
                    if upper_laid.run.text != a.text || lower_laid.run.text != b.text {
                        continue;
                    }
                    let share = upper_laid.size() / upper.size();
                    let least = pitch.min(upper.size()) * share;
                    let laid = lower_laid.base - upper_laid.base;
                    if laid < least - 0.05 {
                        found.push(format!(
                            "{} {:?} over {:?}: {laid:.2} pt apart, the sheet has {pitch:.2} pt at {:.2} pt",
                            page.name,
                            a.text,
                            b.text,
                            upper.size()
                        ));
                    }
                }
            }
        }
        assert!(headings > 0, "no heading of several lines was found");
        fail(&found, "headings have their lines pushed together");
    }

    fn item_label(text: &str) -> bool {
        let text = text.trim();
        let digits = text.chars().take_while(char::is_ascii_digit).count();
        let letters = &text[digits..];
        (1..=3).contains(&digits)
            && letters.len() <= 2
            && letters.chars().all(|c| c.is_ascii_uppercase())
    }

    #[test]
    fn no_caption_too_tall_for_its_cell_stands_on_a_line_of_it() {
        let mut found = Vec::new();
        for page in pages() {
            for caption in page.laid.iter().flatten() {
                let ink = caption.ink();
                let middle = (ink[1] + ink[3]) / 2.0;
                let (mut top, mut bottom) = (f64::NEG_INFINITY, f64::INFINITY);
                let mut nearest = f64::INFINITY;
                for rule in page.rules.iter().filter(|rule| flat(rule)) {
                    let under: Vec<&Bounds> = caption
                        .glyphs
                        .iter()
                        .filter(|g| g[2].min(rule[2]) - g[0].max(rule[0]) > BESIDE_PT)
                        .collect();
                    if under.is_empty() {
                        continue;
                    }
                    if rule[3] <= middle {
                        top = top.max(rule[3]);
                    } else if rule[1] >= middle {
                        bottom = bottom.min(rule[1]);
                    } else {
                        continue;
                    }
                    if rule[3] - rule[1] <= LINE_PT {
                        for g in under {
                            nearest = nearest.min(if rule[3] <= middle {
                                g[1] - rule[3]
                            } else {
                                rule[1] - g[3]
                            });
                        }
                    }
                }
                if nearest < LINE_GAP_PT - 1e-6 && ink[3] - ink[1] + 2.0 * FIT_GAP_PT > bottom - top
                {
                    found.push(format!(
                        "{} {:?}: {nearest:.2} pt from a line of its cell, {:.2} pt high in {:.2} pt",
                        page.name,
                        caption.run.text,
                        ink[3] - ink[1],
                        bottom - top
                    ));
                }
            }
        }
        fail(
            &found,
            "captions too tall for their cell stand on a line of it",
        );
    }

    #[test]
    fn no_item_label_touches_a_line_beside_it() {
        let mut found = Vec::new();
        for page in pages() {
            let columns: Vec<&Bounds> = page.rules.iter().filter(|rule| !flat(rule)).collect();
            for caption in page.laid.iter().flatten() {
                if !item_label(&caption.run.text) {
                    continue;
                }
                let mut nearest = f64::INFINITY;
                for rule in &columns {
                    for g in caption
                        .glyphs
                        .iter()
                        .filter(|g| g[3].min(rule[3]) - g[1].max(rule[1]) > BESIDE_PT)
                    {
                        nearest = nearest.min((g[0] - rule[2]).max(rule[0] - g[2]));
                    }
                }
                if nearest < RULE_GAP_PT - 1e-6 {
                    found.push(format!(
                        "{} {:?}: {nearest:.2} pt from a line beside it",
                        page.name, caption.run.text
                    ));
                }
            }
        }
        fail(&found, "item labels touch or cross a line beside them");
    }

    #[test]
    fn no_caption_runs_into_a_line_beside_it() {
        let mut found = Vec::new();
        for page in pages() {
            let columns: Vec<&Bounds> = page.rules.iter().filter(|rule| !flat(rule)).collect();
            for caption in page.laid.iter().flatten() {
                let ink = caption.ink();
                let mut nearest = f64::INFINITY;
                for rule in &columns {
                    // A line beside the caption: along more than half its
                    // height, with every character on one side of it.
                    if ink[3].min(rule[3]) - ink[1].max(rule[1]) <= (ink[3] - ink[1]) / 2.0 {
                        continue;
                    }
                    let before = caption
                        .glyphs
                        .iter()
                        .filter(|g| g[0] + g[2] <= rule[0] + rule[2])
                        .count();
                    if before == 0 {
                        nearest = nearest.min(ink[0] - rule[2]);
                    } else if before == caption.glyphs.len() {
                        nearest = nearest.min(rule[0] - ink[2]);
                    }
                }
                // Ink that meets a line by less than a hair does not show.
                if nearest < -LINE_GAP_PT {
                    found.push(format!(
                        "{} {:?}: {:.2} pt into a line beside it",
                        page.name, caption.run.text, -nearest
                    ));
                }
            }
        }
        fail(&found, "captions run into a line beside them");
    }

    #[test]
    fn the_item_labels_of_one_row_print_at_one_size() {
        let mut found = Vec::new();
        for page in pages() {
            let labels: Vec<(&Caption, &Caption)> = page
                .sheet
                .iter()
                .zip(&page.laid)
                .filter_map(|(sheet, laid)| Some((sheet.as_ref()?, laid.as_ref()?)))
                .filter(|(sheet, laid)| {
                    item_label(&sheet.run.text) && sheet.run.text == laid.run.text
                })
                .collect();
            for (index, (sheet, laid)) in labels.iter().enumerate() {
                for (other_sheet, other_laid) in &labels[index + 1..] {
                    let (a, b) = (&sheet.run, &other_sheet.run);
                    if (sheet.base - other_sheet.base).abs() <= 0.15
                        && a.face == b.face
                        && a.weight == b.weight
                        && (sheet.size() - other_sheet.size()).abs() <= 0.01
                        && (laid.size() - other_laid.size()).abs() > 0.01
                    {
                        found.push(format!(
                            "{} {:?} at {:.2} pt beside {:?} at {:.2} pt",
                            page.name,
                            a.text,
                            laid.size(),
                            b.text,
                            other_laid.size()
                        ));
                    }
                }
            }
        }
        fail(&found, "item labels of one row print at two sizes");
    }
}
