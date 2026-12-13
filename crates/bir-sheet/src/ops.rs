use serde::{Deserialize, Serialize};

use crate::model::{FilledSheet, RuleData, TextAlign, TextData};

pub const PAPER_WIDTH_PT: f64 = 595.28;
pub const PAPER_HEIGHT_PT: f64 = 841.89;
pub const SAFETY_PT: f64 = 10.0;

/// The print_html folio fit: never enlarge, and keep the safety inset inside A4.
pub fn fit_scale(native_width: f64, native_height: f64) -> f64 {
    ((PAPER_WIDTH_PT - 2.0 * SAFETY_PT) / native_width)
        .min((PAPER_HEIGHT_PT - 2.0 * SAFETY_PT) / native_height)
        .min(1.0)
}

/// The affine of a native form page placed at `(x, y)` on the paper and scaled
/// by the page rule. Continuation layout supplies the placement; callers never
/// rederive the scale.
pub fn fit_transform(native_width: f64, native_height: f64, x: f64, y: f64) -> [f64; 6] {
    let scale = fit_scale(native_width, native_height);
    [scale, 0.0, 0.0, scale, x, y]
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

/// The CSS transform of a text run: transform about its origin, in the same
/// order the canvas applies it.
pub fn text_transform(text: &TextData) -> [f64; 6] {
    let ox = text.x + text.origin[0];
    let oy = text.y + text.origin[1];
    multiply(
        multiply(translation(ox, oy), text.transform),
        translation(-ox, -oy),
    )
}

/// One output page after the paper rule. `size_pt` is the physical page size.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PageOps {
    pub size_pt: [f64; 2],
    pub ops: Vec<Op>,
}

/// A drawing operation. Geometry fields are in the operation's source
/// coordinate system; `matrix` maps that system into paper coordinates. Page
/// fit, page placement and element transforms are already folded into it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Op {
    Rect(RectOp),
    Path(PathOp),
    Image(ImageOp),
    Text(TextOp),
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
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
pub struct PathOp {
    pub d: String,
    pub fill: String,
    pub stroke: String,
    pub stroke_width: f64,
    pub fill_rule: String,
    pub matrix: [f64; 6],
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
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
    pub letter: f64,
    pub word: f64,
}

/// `x` and `baseline_y` are the run's untransformed text coordinates. Apply
/// `matrix` to that point and to the glyph advance/scale when painting.
/// `w`/`h` are the field content box (`0` for an unclipped caption). `x` is
/// already the anchor `align` names: the left edge, centre or right edge.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TextOp {
    pub face: String,
    pub size: f64,
    pub weight: u16,
    pub italic: bool,
    pub x: f64,
    pub baseline_y: f64,
    pub w: f64,
    pub h: f64,
    pub align: TextAlign,
    pub matrix: [f64; 6],
    pub spacing: TextSpacing,
    /// CSS line height in points, for multi-line field values.
    pub line_height: f64,
    /// Whether the field wraps at its content width.
    pub wrap: bool,
    pub colour: String,
    pub text: String,
}

fn text_op(text: &TextData, page_matrix: [f64; 6]) -> Op {
    Op::Text(TextOp {
        face: text.face.clone(),
        size: text.size,
        weight: text.weight,
        italic: text.italic,
        x: match text.align {
            TextAlign::Left => text.x,
            TextAlign::Center => text.x + text.w / 2.0,
            TextAlign::Right => text.x + text.w,
        },
        baseline_y: if text.w > 0.0 && text.h > 0.0 {
            text.mid_y
        } else {
            text.y + text.origin[1]
        },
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
        colour: text.colour.clone(),
        text: text.text.clone(),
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

/// The one geometry source for preview canvas, PDF and raster output. Paint
/// order is the sheet order: rules, captions, then final field value runs.
pub fn layout(filled: &FilledSheet) -> Vec<PageOps> {
    let mut pages = Vec::new();
    for paper in &filled.papers {
        for page in &paper.pages {
            let page_matrix = page.transform;
            let mut ops = Vec::new();
            ops.extend(page.rules.iter().map(|rule| rule_op(rule, page_matrix)));
            ops.extend(page.captions.iter().map(|text| text_op(text, page_matrix)));
            for cell in &page.cells {
                ops.extend(cell.runs.iter().map(|run| text_op(&run.text, page_matrix)));
            }
            pages.push(PageOps {
                size_pt: [PAPER_WIDTH_PT, PAPER_HEIGHT_PT],
                ops,
            });
        }
        let base_pages = pages.len() - paper.pages.len();
        for strip in &paper.strips {
            let matrix = strip.transform;
            let mut ops = Vec::new();
            ops.extend(strip.rules.iter().map(|rule| rule_op(rule, matrix)));
            ops.extend(strip.captions.iter().map(|text| text_op(text, matrix)));
            for cell in &strip.cells {
                ops.extend(cell.runs.iter().map(|run| text_op(&run.text, matrix)));
            }
            match strip.placement {
                crate::FlowPlacement::Page => pages.push(PageOps {
                    size_pt: [PAPER_WIDTH_PT, PAPER_HEIGHT_PT],
                    ops,
                }),
                crate::FlowPlacement::Overlay { page_index } => {
                    let target = base_pages + page_index;
                    assert!(
                        target < pages.len(),
                        "flow strip overlay targets missing page {page_index}"
                    );
                    pages[target].ops.extend(ops);
                }
            }
        }
    }
    pages
}

/// A target-independent drawing sink. Implementations may be canvas, PDF or
/// raster painters; `paint` feeds them exactly the same operation stream.
pub trait Painter {
    fn begin_page(&mut self, _page: &PageOps) {}
    fn rect(&mut self, op: &RectOp);
    fn path(&mut self, op: &PathOp);
    fn image(&mut self, op: &ImageOp);
    fn text(&mut self, op: &TextOp);
    fn end_page(&mut self, _page: &PageOps) {}
}

/// Paint every page in order. Page boundaries are implicit in the order of
/// the input slice; multi-page painters consume one `PageOps` at a time.
pub fn paint(pages: &[PageOps], painter: &mut impl Painter) {
    for page in pages {
        painter.begin_page(page);
        for op in &page.ops {
            match op {
                Op::Rect(op) => painter.rect(op),
                Op::Path(op) => painter.path(op),
                Op::Image(op) => painter.image(op),
                Op::Text(op) => painter.text(op),
            }
        }
        painter.end_page(page);
    }
}
