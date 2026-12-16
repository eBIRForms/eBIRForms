use serde::{Deserialize, Serialize};

use crate::SheetDataError;
use crate::model::{ClipRect, FilledSheet, RectRule, RuleData, TextAlign, TextAnchor, TextData};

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

/// Snap a layout offset to the CSS pixel grid used by the print engines
/// (0.75 pt at the HTML path's 96 px/in conversion).
pub(crate) fn snap_css_px(value: f64) -> f64 {
    (value / 0.75).round() * 0.75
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
    let left = snap_css_px(round_css_rule4(f64::from(raw_left)));
    Ok([scale, 0.0, 0.0, scale, left, snap_css_px(SAFETY_PT)])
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
    let line_px = (text.line_height * PX_PER_PT).floor();
    if text.anchor != TextAnchor::Middle
        || text.transform != crate::model::IDENTITY_MATRIX
        || text.wrap
        || text.text.contains('\n')
        || line_px <= 0.0
        || text.size <= 0.0
    {
        return text.clone();
    }
    let (ascent, descent, units) = match text.face.as_str() {
        "Tinos" => (1825.0, 443.0, 2048.0),
        _ => (1854.0, 434.0, 2048.0),
    };
    let size_px = text.size * PX_PER_PT;
    let ascent_px = (ascent / units * size_px).round();
    let descent_px = (descent / units * size_px).round();
    let top_px = text.y * PX_PER_PT;
    let box_px = text.h * PX_PER_PT;
    let baseline_px = top_px
        + (box_px - line_px) / 2.0
        + ((line_px - (ascent_px + descent_px)) / 2.0).floor()
        + ascent_px;
    let threshold = ((document_top * PX_PER_PT).fract() + VALUE_BASELINE_ROUNDING_PX).fract();
    let snapped_px = (baseline_px - threshold).ceil();
    // Painters put a middle anchor's baseline (ascent - descent) / 2 below it.
    let mut placed = text.clone();
    placed.anchor_y = snapped_px / PX_PER_PT - text.size * (ascent - descent) / (2.0 * units);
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
/// A gap this small between a fill and a line still wipes the line's edge
/// pixels in a renderer that rounds fills outwards.
const BORDER_TOUCH_PT: f64 = 0.02;
/// Pieces thinner than this are rounding residue, not ink.
const PIECE_MIN_PT: f64 = 1e-4;

fn paints(colour: &str) -> bool {
    !colour.is_empty() && colour != "none"
}

/// `#rgb` and `#rrggbb` are the opaque colours committed sheets use.
fn opaque(colour: &str) -> bool {
    colour.starts_with('#') && matches!(colour.len(), 4 | 7)
}

fn is_line(rule: &RectRule) -> bool {
    let thin = rule.w.min(rule.h);
    let long = rule.w.max(rule.h);
    paints(&rule.fill) && thin > 0.0 && thin <= LINE_MAX_PT && long >= 2.0 * thin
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

/// The parts of `line` that no later opaque rectangle paints over: exactly the
/// ink of the line that shows when the rules paint in sheet order.
fn visible_pieces(line: &RectRule, later: &[RuleData]) -> Vec<RectRule> {
    let mut pieces = vec![line.clone()];
    for rule in later {
        let RuleData::Rect(cover) = rule else {
            continue;
        };
        if !opaque(&cover.fill) || cover.matrix != line.matrix {
            continue;
        }
        pieces = pieces
            .iter()
            .flat_map(|piece| subtract(piece, cover))
            .collect();
        if pieces.is_empty() {
            break;
        }
    }
    pieces
}

/// The paint order of a page's or strip's rules. Every line (border, rule,
/// comb tick, divider) is reduced to the ink that shows when the rules paint
/// in sheet order and the value runs' backing boxes (which paint above all
/// rules) cover what they cover; those pieces paint after all fills, paths and
/// images. The printed ink is the same as in sheet order, but no fill edge that
/// only meets a line can wipe it in a renderer that rounds fills outwards. The
/// second value is the index of the first line piece.
pub(crate) fn rule_paint_order(
    rules: &[RuleData],
    backings: &[RuleData],
) -> (Vec<RuleData>, usize) {
    let mut areas = Vec::with_capacity(rules.len());
    let mut lines = Vec::new();
    for (index, rule) in rules.iter().enumerate() {
        match rule {
            RuleData::Rect(line) if is_line(line) => lines.extend(
                visible_pieces(line, &rules[index + 1..])
                    .iter()
                    .flat_map(|piece| visible_pieces(piece, backings))
                    .map(RuleData::Rect),
            ),
            _ => areas.push(rule.clone()),
        }
    }
    // The pieces no longer overlap, so their order changes no ink; light ones
    // paint first so a white rule can never wipe the edge of a dark one.
    lines.sort_by(|a, b| lightness(b).total_cmp(&lightness(a)));
    let first_line = areas.len();
    areas.extend(lines);
    (areas, first_line)
}

/// 0 for black, 1 for white; colours that are not `#rgb`/`#rrggbb` count as dark.
fn lightness(rule: &RuleData) -> f64 {
    let RuleData::Rect(rect) = rule else {
        return 0.0;
    };
    let hex = rect.fill.trim_start_matches('#');
    let channels: Vec<u32> = match hex.len() {
        3 => hex
            .chars()
            .filter_map(|c| c.to_digit(16).map(|v| v * 17))
            .collect(),
        6 => (0..3)
            .filter_map(|i| u32::from_str_radix(&hex[2 * i..2 * i + 2], 16).ok())
            .collect(),
        _ => Vec::new(),
    };
    if channels.len() == 3 && rect.fill.starts_with('#') {
        f64::from(channels.iter().sum::<u32>()) / (3.0 * 255.0)
    } else {
        0.0
    }
}

/// After a value run's backing box: the line pieces it meets, painted again
/// so the box never wipes the edge of a line it only meets. (The parts of lines
/// a backing covers were already left out by `rule_paint_order`.)
fn lines_after_backing<'a>(
    backing: &'a RectRule,
    lines: &'a [RuleData],
) -> impl Iterator<Item = RuleData> + 'a {
    lines
        .iter()
        .filter_map(move |rule| match rule {
            RuleData::Rect(line)
                if line.matrix == backing.matrix
                    && line.x <= backing.x + backing.w + BORDER_TOUCH_PT
                    && backing.x <= line.x + line.w + BORDER_TOUCH_PT
                    && line.y <= backing.y + backing.h + BORDER_TOUCH_PT
                    && backing.y <= line.y + line.h + BORDER_TOUCH_PT =>
            {
                Some(subtract(line, backing))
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

/// The one geometry source for preview canvas, PDF and raster output. Paint
/// order is: rules in `rule_paint_order`, captions, then final field value
/// runs; a run's backing rectangle immediately precedes that run.
///
/// The result is an error rather than a panic when committed or filled data
/// is invalid. In particular an overlay index is checked against the owning
/// paper's form-page list before it is added to that paper's output-page base.
pub fn layout(filled: &FilledSheet) -> Result<Vec<PageOps>, SheetDataError> {
    filled.validate()?;
    let mut pages: Vec<PageOps> = Vec::new();
    let document_top = |pages: &[PageOps]| pages.iter().map(|page| page.size_pt[1]).sum::<f64>();
    for (paper_index, paper) in filled.papers.iter().enumerate() {
        if !positive_finite(paper.width) || !positive_finite(paper.height) {
            return Err(invalid_geometry(format!(
                "papers[{paper_index}] has invalid paper size {}x{}",
                paper.width, paper.height
            )));
        }
        let paper_base = pages.len();
        for page in &paper.pages {
            if !positive_finite(page.width) || !positive_finite(page.height) {
                return Err(invalid_geometry(format!(
                    "papers[{paper_index}] has invalid form-page size {}x{}",
                    page.width, page.height
                )));
            }
            let page_matrix = page.transform;
            let top = document_top(&pages);
            let mut ops = Vec::new();
            let (rules, first_line) = rule_paint_order(&page.rules, &backings_of(&page.cells));
            ops.extend(rules.iter().map(|rule| rule_op(rule, page_matrix)));
            ops.extend(page.captions.iter().map(|text| text_op(text, page_matrix)));
            for cell in &page.cells {
                for run in &cell.runs {
                    if let Some(backing) = &run.backing {
                        ops.push(rule_op(&RuleData::Rect(backing.clone()), page_matrix));
                        ops.extend(
                            lines_after_backing(backing, &rules[first_line..])
                                .map(|rule| rule_op(&rule, page_matrix)),
                        );
                    }
                    ops.push(text_op(&value_on_pixel_grid(&run.text, top), page_matrix));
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
            let (rules, first_line) = rule_paint_order(&strip.rules, &backings_of(&strip.cells));
            ops.extend(rules.iter().map(|rule| rule_op(rule, matrix)));
            ops.extend(strip.captions.iter().map(|text| text_op(text, matrix)));
            for cell in &strip.cells {
                for run in &cell.runs {
                    if let Some(backing) = &run.backing {
                        ops.push(rule_op(&RuleData::Rect(backing.clone()), matrix));
                        ops.extend(
                            lines_after_backing(backing, &rules[first_line..])
                                .map(|rule| rule_op(&rule, matrix)),
                        );
                    }
                    ops.push(text_op(&value_on_pixel_grid(&run.text, top), matrix));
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
    fn a_half_covered_line_keeps_only_the_half_that_shows() {
        let rules = [
            rect(10.0, 0.0, 1.0, 20.0, "#000000"),
            rect(10.5, 0.0, 30.0, 20.0, "#ffffff"),
        ];
        assert_eq!(
            boxes(&rule_paint_order(&rules, &[]).0),
            vec![
                (10.5, 0.0, 30.0, 20.0, "#ffffff"),
                (10.0, 0.0, 0.5, 20.0, "#000000"),
            ]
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
    fn a_transparent_or_differently_placed_fill_hides_nothing() {
        let line = rect(20.0, 0.0, 0.5, 20.0, "#000000");
        let mut moved = rect(5.0, 0.4, 40.0, 19.2, "#ffffff");
        if let RuleData::Rect(area) = &mut moved {
            area.matrix = [1.0, 0.0, 0.0, 1.0, 3.0, 0.0];
        }
        let rules = [line.clone(), rect(5.0, 0.4, 40.0, 19.2, "none"), moved];
        let (ordered, first_line) = rule_paint_order(&rules, &[]);
        assert_eq!(first_line, 2);
        assert_eq!(ordered[2], line);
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
