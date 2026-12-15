use serde::{Deserialize, Serialize};

use crate::SheetDataError;
use crate::model::{ClipRect, FilledSheet, RuleData, TextAlign, TextAnchor, TextData};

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
    let scale = fit_scale_for_paper(paper_width, paper_height, native_width, native_height)?;
    let left = snap_css_px(((paper_width - native_width * scale) / 2.0).max(0.0));
    Ok([scale, 0.0, 0.0, scale, left, snap_css_px(SAFETY_PT)])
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

fn clip_op(clip: ClipRect, strip_matrix: [f64; 6]) -> Op {
    Op::Clip(ClipOp {
        x: clip.x,
        y: clip.y,
        w: clip.w,
        h: clip.h,
        matrix: strip_matrix,
    })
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

fn writer_css_4dp(value: f64) -> f64 {
    (value * 10_000.0).round() / 10_000.0
}

/// WebKit's print painter snaps the form page's box and vector art to whole
/// CSS pixels, but keeps text glyph positioning on the fractional CSS margin
/// written by the print rule. `page.transform` is committed in the snapped
/// art frame; return the unsnapped writer margin when, and only when, the
/// transform is that standard WebKit folio fit. The small tolerance keeps
/// explicit test and custom transforms outside this compatibility rule.
fn standard_webkit_text_left(
    transform: [f64; 6],
    paper_width: f64,
    paper_height: f64,
    page_width: f64,
    page_height: f64,
) -> Option<f64> {
    if (transform[1]).abs() > 1e-9
        || (transform[2]).abs() > 1e-9
        || (transform[0] - transform[3]).abs() > 1e-9
    {
        return None;
    }
    let exact_scale =
        fit_scale_for_paper(paper_width, paper_height, page_width, page_height).ok()?;
    let written_scale = writer_css_4dp(exact_scale);
    if (transform[0] - written_scale).abs() > 1e-6 {
        return None;
    }
    let exact_left = ((paper_width - page_width * exact_scale) / 2.0).max(0.0);
    let written_left = writer_css_4dp(exact_left);
    let snapped_left = snap_css_px(exact_left);
    let snapped_top = snap_css_px(SAFETY_PT);
    if (transform[4] - snapped_left).abs() > 0.03 || (transform[5] - snapped_top).abs() > 0.03 {
        return None;
    }
    Some(written_left)
}

/// The pinned WKWebView output behaves as if pagination used a continuous
/// CSS-pixel coordinate space: each physical tile origin is the floored integer
/// pixel containing that page's fractional start, while the sheet's ten-point
/// padding is snapped relative to the tile. For exact-A4 output this produces
/// the observed 9.75/10.5 pt alternation on the first pages; using the fragment
/// formula keeps the same rule for longer documents instead of hard-coding page
/// parity.
fn webkit_sheet_top_pt(paper_height: f64, output_page_index: usize) -> Option<f64> {
    if !positive_finite(paper_height) {
        return None;
    }
    const CSS_PX_PER_PT: f64 = 4.0 / 3.0;
    let page_height_px = paper_height * CSS_PX_PER_PT;
    let fragment_start_px = output_page_index as f64 * page_height_px;
    let tile_origin_px = fragment_start_px.floor();
    let exact_top_px = fragment_start_px + SAFETY_PT * CSS_PX_PER_PT - tile_origin_px;
    let top = exact_top_px.round() * 0.75;
    top.is_finite().then_some(top)
}

fn form_page_matrices(
    page: &crate::model::FilledPage,
    paper: &crate::model::FilledPaper,
    output_page_index: usize,
) -> ([f64; 6], [f64; 6]) {
    let mut art_matrix = page.transform;
    let mut text_matrix = page.transform;
    let standard = standard_webkit_text_left(
        page.transform,
        paper.width,
        paper.height,
        page.width,
        page.height,
    );
    if let Some(writer_left) = standard {
        text_matrix[4] += writer_left - art_matrix[4];
    }
    if standard.is_some()
        && let Some(sheet_top) = webkit_sheet_top_pt(paper.height, output_page_index)
    {
        art_matrix[5] = sheet_top;
        text_matrix[5] = sheet_top;
    }
    (art_matrix, text_matrix)
}

/// The one geometry source for preview canvas, PDF and raster output. Paint
/// order is the sheet order: rules, captions, then final field value runs.
///
/// The result is an error rather than a panic when committed or filled data
/// is invalid. In particular an overlay index is checked against the owning
/// paper's form-page list before it is added to that paper's output-page base.
pub fn layout(filled: &FilledSheet) -> Result<Vec<PageOps>, SheetDataError> {
    filled.validate()?;
    let mut pages = Vec::new();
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
            let output_page_index = pages.len();
            let (art_matrix, text_matrix) = form_page_matrices(page, paper, output_page_index);
            let mut ops = Vec::new();
            ops.extend(page.rules.iter().map(|rule| rule_op(rule, art_matrix)));
            ops.extend(page.captions.iter().map(|text| text_op(text, text_matrix)));
            for cell in &page.cells {
                ops.extend(cell.runs.iter().map(|run| text_op(&run.text, text_matrix)));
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
            let matrix = strip.transform;
            let mut ops = Vec::new();
            if let Some(clip) = strip.clip {
                ops.push(clip_op(clip, matrix));
            }
            ops.extend(strip.rules.iter().map(|rule| rule_op(rule, matrix)));
            ops.extend(strip.captions.iter().map(|text| text_op(text, matrix)));
            for cell in &strip.cells {
                ops.extend(cell.runs.iter().map(|run| text_op(&run.text, matrix)));
            }
            if strip.clip.is_some() {
                ops.push(Op::PopClip);
            }
            match strip.placement {
                crate::FlowPlacement::Page => pages.push(PageOps {
                    size_pt: [paper.width, paper.height],
                    ops,
                }),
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
                    let Some(target_page) = pages.get_mut(target) else {
                        return Err(SheetDataError::Layout(format!(
                            "flow strip overlay output page {target} is missing"
                        )));
                    };
                    target_page.ops.extend(ops);
                }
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
