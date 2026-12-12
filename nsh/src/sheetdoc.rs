//! The frozen print sheet as native drawing ops (the HTML->NSH spike).
//!
//! The print preview's document is static HTML: one `.sheet` per printed page,
//! `.page` boxes in points, an inline SVG `.rl` of rule rects and images,
//! absolutely positioned `.t` caption runs and `.c` cells whose `.fi.fs`
//! spans carry the filled values. This module parses that markup into a
//! [`SheetDoc`] the `SheetPage` component draws with the canvas — no web view,
//! no HTML layout engine. The HTML stays the intermediate format (the PDF and
//! the printout still come from the platform's web engine); only the preview's
//! pixels move to NSH.
//!
//! The parser reads only what the pipeline writes: `bir-print`'s frozen sheets,
//! `print_sheet::prepare_html_for`'s paper CSS (the page's fit in both forms
//! it writes, `transform` and `zoom`: see `PageFit`) and per-form overrides,
//! and `static_html::staticize`'s span conversion. Coordinates stay in points
//! end to end; the TSX side scales the whole sheet onto the window.
//!
//! Known gaps against a browser: `letter-spacing` and `word-spacing` are not
//! applied (canvas has no such property; the per-form `scaleX` overrides were
//! tuned on WebKit, so condensed captions may drift a few tenths of a point),
//! and `transform-origin` percentages on `.t` runs (which have no measurable
//! width here) fall back to 0.

use std::collections::BTreeMap;

// ------------------------------------------------------------------------------------------------ the model

/// The parsed document: one [`Sheet`] per `.sheet` (one printed page of paper).
#[derive(Debug, Default)]
pub struct SheetDoc {
    pub sheets: Vec<Sheet>,
    /// The first words inside a sheet that the canvases would leave out: running HTML this
    /// parser does not lay out (a receipt's email, a continuation table, the "Test send: not
    /// filed" strip), or a caption or a field value it has no place for (a value outside any
    /// cell or slot, a caption outside every page). A document that has such words is not drawn
    /// on canvases (`print::sheet_document_for`). Never logged: the words can be a taxpayer's.
    pub unread: Option<String>,
}

/// One `.sheet`: the paper box and the form `.page`s drawn on it.
#[derive(Debug)]
pub struct Sheet {
    /// The `.sheet`'s `data-preview-label` ("Page 1 of 2").
    pub label: String,
    /// A flow sheet (`.sheet-flow`) grows with its content instead of a fixed height.
    pub flow: bool,
    /// Paper size in points (595.28 x 840.89 for A4).
    pub width: f64,
    pub height: f64,
    /// The form pages on the paper, top to bottom.
    pub pages: Vec<FormPage>,
    /// The lowest painted bottom of its pages (for flow sheets' auto height).
    pub content_bottom: f64,
}

/// One `.page` (the form itself, e.g. 612x936 Folio) fitted onto its sheet.
#[derive(Debug)]
pub struct FormPage {
    /// Form-page point -> sheet point affine `[a, b, c, d, e, f]` (the paper's
    /// scale, origin and margins already folded in). Draw with `ctx.transform`.
    pub transform: [f64; 6],
    /// The `.rl` rule layer, in document order: rects and images interleaved.
    pub rules: Vec<Rule>,
    /// `.t` caption runs, in document order (they paint under the cells).
    pub texts: Vec<Text>,
    /// `.fi.fs` field values, in document order (they paint over the captions).
    pub fields: Vec<Text>,
    /// The fillable cells (`.c.f` boxes) with their writer keys, in form-page
    /// points, for the preview's hover/click hit testing.
    pub cells: Vec<CellBox>,
}

/// One fillable cell's hit box and the writer key whose value fills it.
#[derive(Debug, Clone)]
pub struct CellBox {
    pub id: String,
    pub writer_key: String,
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

/// One `<rect>`, `<path>`, or `<image>` of the `.rl` svg layer.
#[derive(Debug)]
pub struct Rule {
    /// `true` for `<image>` (draw `href`), `false` for `<rect>` or `<path>`.
    pub image: bool,
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
    /// The element's `fill` CSS color (`#000000` in the frozen sheets).
    pub fill: String,
    /// The image's `href` (`data:image/png;base64,...` after inlining).
    pub href: String,
    /// The `<path>` element's `d` attribute, empty for `<rect>`/`<image>`.
    pub path: String,
    /// The element's `stroke` CSS color, empty when absent.
    pub stroke: String,
    /// The element's `stroke-width` in points, `0.0` when absent.
    pub stroke_width: f64,
    /// The element's `fill-rule` (`"evenodd"` or empty).
    pub fill_rule: String,
    /// The svg element's `transform="matrix(...)"`, identity when absent.
    pub matrix: [f64; 6],
}

/// A positioned text run (`.t` caption or `.fi.fs` field), resolved to points.
#[derive(Debug)]
pub struct Text {
    /// The element id (`p1t0`, `p1c4-s2`, ...), for tests and overrides.
    pub id: String,
    pub text: String,
    /// The run's box top-left in form-page points. For fields this is the
    /// content box the value is aligned inside; for captions the `.t` div's
    /// `left`/`top`.
    pub x: f64,
    pub y: f64,
    /// The alignment box (fields only; 0 for captions, which shrink to fit).
    pub w: f64,
    pub h: f64,
    /// Canvas font family ("Arimo", "Tinos"), resolved from the
    /// `"eBIRForms X", X, ...` stack.
    pub family: String,
    /// Font size in points.
    pub size: f64,
    /// Font weight (400/700).
    pub weight: u16,
    pub italic: bool,
    /// CSS color (`#000000`).
    pub color: String,
    /// `0` left, `1` center, `2` right (canvas `textAlign`).
    pub align: u32,
    /// The y to pass with `textBaseline: "middle"`: the vertical center of the
    /// caption's line box, or of the field's content box. Canvas's `middle`
    /// baseline lands on `y + (ascent - descent) / 2`, which is where CSS puts
    /// the baseline of a line box centred the same way.
    pub mid_y: f64,
    /// CSS `transform-origin`, in points relative to (`x`, `y`).
    pub origin: [f64; 2],
    /// The element's own `transform` as an affine (identity when none). A
    /// print-override `#id{transform:...}` replaces the inline transform but
    /// keeps the inline `transform-origin`.
    pub transform: [f64; 6],
    /// CSS `letter-spacing` in points, 0.0 when none.
    pub letter_spacing: f64,
    /// CSS `word-spacing` in points, 0.0 when none.
    pub word_spacing: f64,
    /// CSS `line-height` in points (resolved against `size` when unitless).
    pub line_height: f64,
    /// Whether CSS `white-space` wraps by box width (`normal`, `pre-wrap`,
    /// `pre-line`, `break-spaces`); false for `pre` / `nowrap`.
    pub wrap: bool,
}

// ------------------------------------------------------------------------------------------------ small parsers

/// `237.17pt`, `8.04`, `-114.11pt` -> the number. The sheets only write `pt`.
fn pt(value: &str) -> f64 {
    let value = value.trim();
    let end = value
        .find(|c: char| !(c.is_ascii_digit() || c == '.' || c == '-' || c == '+' || c == 'e' || c == 'E'))
        .unwrap_or(value.len());
    value[..end].parse().unwrap_or(0.0)
}

/// Resolve a CSS `line-height` declaration against `size` (pt).
/// Unitless numbers (e.g. `1.04`) multiply `size`; `pt`/`px`/`em`/`%` convert
/// to points; `"normal"` or non-positive values return `0.0`.
fn parse_line_height(value: &str, size: f64) -> f64 {
    let v = value.trim();
    if v.is_empty() || v.eq_ignore_ascii_case("normal") {
        return 0.0;
    }
    let n = pt(v);
    if n <= 0.0 {
        return 0.0;
    }
    if v.ends_with("pt") {
        n
    } else if v.ends_with("px") {
        n * 0.75
    } else if v.ends_with("em") {
        n * size
    } else if v.ends_with('%') {
        n * size / 100.0
    } else {
        n * size
    }
}

/// Whether a CSS `white-space` value wraps lines by box width.
fn white_space_wraps(value: Option<&str>) -> bool {
    matches!(
        value.map(str::trim),
        Some("normal" | "pre-wrap" | "pre-line" | "break-spaces")
    )
}

/// `a="1" b='2' c=3` -> [("a","1"),("b","2"),("c","3")], entities decoded.
fn attrs(tag: &str) -> Vec<(String, String)> {
    let bytes = tag.as_bytes();
    let mut out = Vec::new();
    let mut i = 1; // past '<'
    while i < bytes.len() && !bytes[i].is_ascii_whitespace() && bytes[i] != b'>' && bytes[i] != b'/' {
        i += 1;
    }
    while i < bytes.len() {
        while i < bytes.len() && (bytes[i].is_ascii_whitespace() || bytes[i] == b'/') {
            i += 1;
        }
        if i >= bytes.len() || bytes[i] == b'>' {
            break;
        }
        let name_start = i;
        while i < bytes.len() && bytes[i] != b'=' && !bytes[i].is_ascii_whitespace() && bytes[i] != b'>' {
            i += 1;
        }
        let name = tag[name_start..i].to_owned();
        while i < bytes.len() && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        let mut value = String::new();
        if i < bytes.len() && bytes[i] == b'=' {
            i += 1;
            while i < bytes.len() && bytes[i].is_ascii_whitespace() {
                i += 1;
            }
            if i < bytes.len() && (bytes[i] == b'"' || bytes[i] == b'\'') {
                let quote = bytes[i];
                i += 1;
                let start = i;
                while i < bytes.len() && bytes[i] != quote {
                    i += 1;
                }
                value = tag[start..i].to_owned();
                i += 1;
            } else {
                let start = i;
                while i < bytes.len() && !bytes[i].is_ascii_whitespace() && bytes[i] != b'>' {
                    i += 1;
                }
                value = tag[start..i].to_owned();
            }
        }
        out.push((name, decode_entities(&value)));
    }
    out
}

fn attr<'a>(attrs: &'a [(String, String)], name: &str) -> Option<&'a str> {
    attrs.iter().find(|(n, _)| n == name).map(|(_, v)| v.as_str())
}

/// `prop:value;prop2:value2` -> map (last wins).
fn decls(style: &str) -> BTreeMap<String, String> {
    let mut map = BTreeMap::new();
    for part in style.split(';') {
        if let Some((name, value)) = part.split_once(':') {
            map.insert(name.trim().to_ascii_lowercase(), value.trim().to_owned());
        }
    }
    map
}

/// `&amp;` `&lt;` `&gt;` `&quot;` `&#39;` `&nbsp;` `&#NNN;` `&#xHH;`.
fn decode_entities(text: &str) -> String {
    if !text.contains('&') {
        return text.to_owned();
    }
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find('&') {
        out.push_str(&rest[..at]);
        rest = &rest[at..];
        let Some(end) = rest.find(';') else {
            out.push('&');
            break;
        };
        let entity = &rest[1..end];
        let decoded = match entity {
            "amp" => Some('&'),
            "lt" => Some('<'),
            "gt" => Some('>'),
            "quot" => Some('"'),
            "apos" | "#39" => Some('\''),
            "nbsp" => Some('\u{a0}'),
            _ => entity
                .strip_prefix("#x")
                .or_else(|| entity.strip_prefix("#X"))
                .and_then(|hex| u32::from_str_radix(hex, 16).ok())
                .or_else(|| entity.strip_prefix('#').and_then(|dec| dec.parse::<u32>().ok()))
                .and_then(char::from_u32),
        };
        match decoded {
            Some(c) => out.push(c),
            None => {
                out.push('&');
                out.push_str(entity);
                out.push(';');
            }
        }
        rest = &rest[end + 1..];
    }
    out.push_str(rest);
    out
}

// ------------------------------------------------------------------------------------------------ css

/// An affine `[a, b, c, d, e, f]` (canvas `transform` order).
type Affine = [f64; 6];

const IDENTITY: Affine = [1.0, 0.0, 0.0, 1.0, 0.0, 0.0];

fn affine_mul(m: Affine, n: Affine) -> Affine {
    [
        m[0] * n[0] + m[2] * n[1],
        m[1] * n[0] + m[3] * n[1],
        m[0] * n[2] + m[2] * n[3],
        m[1] * n[2] + m[3] * n[3],
        m[0] * n[4] + m[2] * n[5] + m[4],
        m[1] * n[4] + m[3] * n[5] + m[5],
    ]
}

/// `translate(1pt,2pt) scaleX(0.5) matrix(...)`: the functions post-multiply
/// left to right, as CSS composes a transform list.
fn parse_transform(value: &str) -> Affine {
    let mut m = IDENTITY;
    let mut rest = value;
    while let Some(open) = rest.find('(') {
        let before = rest[..open].trim_end();
        let name = before
            .rsplit(|c: char| c.is_ascii_whitespace() || c == ')')
            .next()
            .unwrap_or("")
            .to_ascii_lowercase();
        let Some(close) = rest[open..].find(')') else { break };
        let args = &rest[open + 1..open + close];
        let nums: Vec<f64> = args
            .split(|c: char| c == ',' || c.is_ascii_whitespace())
            .filter_map(|p| {
                let p = p.trim();
                if p.is_empty() { None } else { Some(pt(p)) }
            })
            .collect();
        let f = match name.as_str() {
            "translate" | "translate3d" => [1.0, 0.0, 0.0, 1.0, nums.first().copied().unwrap_or(0.0), nums.get(1).copied().unwrap_or(0.0)],
            "translatex" => [1.0, 0.0, 0.0, 1.0, nums.first().copied().unwrap_or(0.0), 0.0],
            "translatey" => [1.0, 0.0, 0.0, 1.0, 0.0, nums.first().copied().unwrap_or(0.0)],
            "scale" | "scale3d" => {
                let sx = nums.first().copied().unwrap_or(1.0);
                let sy = nums.get(1).copied().unwrap_or(sx);
                [sx, 0.0, 0.0, sy, 0.0, 0.0]
            }
            "scalex" => {
                let s = nums.first().copied().unwrap_or(1.0);
                [s, 0.0, 0.0, 1.0, 0.0, 0.0]
            }
            "scaley" => {
                let s = nums.first().copied().unwrap_or(1.0);
                [1.0, 0.0, 0.0, s, 0.0, 0.0]
            }
            "matrix" if nums.len() == 6 => [nums[0], nums[1], nums[2], nums[3], nums[4], nums[5]],
            _ => IDENTITY,
        };
        m = affine_mul(m, f);
        rest = &rest[open + close + 1..];
    }
    m
}

/// `transform-origin:0 7.48pt` -> points relative to the element's top-left.
/// `w`/`h` resolve percentages and the `center`/`right`/`bottom` keywords.
fn parse_origin(value: &str, w: f64, h: f64) -> [f64; 2] {
    let mut parts = value.split_whitespace();
    let x = parts.next().unwrap_or("50%");
    let y = parts.next().unwrap_or("50%");
    let one = |v: &str, full: f64| -> f64 {
        let v = v.trim();
        if let Some(pct) = v.strip_suffix('%') {
            return pct.parse::<f64>().unwrap_or(50.0) / 100.0 * full;
        }
        match v {
            "left" | "top" => 0.0,
            "center" => full / 2.0,
            "right" | "bottom" => full,
            _ => pt(v),
        }
    };
    [one(x, w), one(y, h)]
}

/// `margin:0 0 -114.11pt 28.9452pt` or `inset:...` -> [top, right, bottom, left].
fn parse_box(value: &str) -> [f64; 4] {
    let nums: Vec<f64> = value.split_whitespace().map(pt).collect();
    match nums.len() {
        0 => [0.0; 4],
        1 => [nums[0]; 4],
        2 => [nums[0], nums[1], nums[0], nums[1]],
        3 => [nums[0], nums[1], nums[2], nums[1]],
        _ => [nums[0], nums[1], nums[2], nums[3]],
    }
}

/// Collapse two adjoining vertical margins as CSS does for block siblings.
fn collapse_margin(a: f64, b: f64) -> f64 {
    if a >= 0.0 && b >= 0.0 {
        a.max(b)
    } else if a < 0.0 && b < 0.0 {
        a.min(b)
    } else {
        a + b
    }
}

/// `"eBIRForms Arimo", Arimo, Arial` -> "Arimo": the first family the app
/// registers (the frozen fonts' own names are Arimo and Tinos).
fn resolve_family(list: &str) -> String {
    for part in list.split(',') {
        let name = part.trim().trim_matches('"').trim_matches('\'');
        if name.is_empty() || matches!(name, "sans-serif" | "serif" | "monospace" | "Arial" | "Helvetica") {
            continue;
        }
        if let Some(rest) = name.strip_prefix("eBIRForms ") {
            return rest.to_owned();
        }
        return name.to_owned();
    }
    "Arimo".to_owned()
}

fn font_weight(value: Option<&str>) -> u16 {
    match value.map(|v| v.trim().to_ascii_lowercase()).as_deref() {
        Some("bold") => 700,
        Some("normal") | None => 400,
        Some(other) => other.parse::<u16>().unwrap_or(400),
    }
}

// ------------------------------------------------------------------------------------------------ the stylesheet

/// What the `<style>` blocks say that the markup alone does not.
#[derive(Default)]
struct SheetCss {
    /// `.fhN` -> (font-size, line-height, letter-spacing).
    font_classes: BTreeMap<u32, (f64, f64, f64)>,
    /// `.fi` base declarations (font, word-spacing, color).
    field_base: BTreeMap<String, String>,
    /// `#id` -> transform override (a print-overrides rule, `!important`).
    overrides: BTreeMap<String, String>,
    /// `.sheet` declarations (width, height, padding).
    sheet: BTreeMap<String, String>,
    /// `.sheet>.page` declarations: the page's fit, read by `PageFit`.
    page_fit: BTreeMap<String, String>,
    /// `.fi.fs[data-overflow-of]` inset, when the sheet writes one.
    overflow_inset: Option<[f64; 4]>,
}

/// Parse `selector { decls }` rules out of the document's `<style>` blocks.
/// `@`-rules (`@media`, `@font-face`, `@page`) are skipped whole: the media
/// variants restyle for screen or print and must not leak into the drawing.
fn sheet_css(html: &str) -> SheetCss {
    let mut css = SheetCss::default();
    let mut rest = html;
    while let Some(at) = rest.find("<style") {
        let Some(end_open) = rest[at..].find('>') else { break };
        let body_start = at + end_open + 1;
        let Some(end) = rest[body_start..].find("</style>") else { break };
        let text = &rest[body_start..body_start + end];
        rest = &rest[body_start + end + 8..];
        // Blank out comments and @-rule blocks so neither leaks into selectors.
        let bytes = text.as_bytes();
        let mut clean: Vec<u8> = Vec::with_capacity(bytes.len());
        let mut i = 0;
        while i < bytes.len() {
            if bytes[i] == b'/' && i + 1 < bytes.len() && bytes[i + 1] == b'*' {
                match text[i + 2..].find("*/") {
                    Some(end) => i += 2 + end + 2,
                    None => break,
                }
                clean.push(b' ');
            } else if bytes[i] == b'@' {
                let mut depth = 0i32;
                let mut j = i;
                while j < bytes.len() {
                    match bytes[j] {
                        b'{' => depth += 1,
                        b'}' => {
                            depth -= 1;
                            if depth == 0 {
                                j += 1;
                                break;
                            }
                        }
                        b';' if depth == 0 => {
                            j += 1;
                            break;
                        }
                        _ => {}
                    }
                    j += 1;
                }
                i = j;
            } else {
                clean.push(bytes[i]);
                i += 1;
            }
        }
        let clean = String::from_utf8_lossy(&clean);
        let mut pos = 0;
        while let Some(open) = clean[pos..].find('{') {
            let selector = clean[pos..pos + open].trim().to_owned();
            let Some(close) = clean[pos + open..].find('}') else { break };
            let body = &clean[pos + open + 1..pos + open + close];
            pos += open + close + 1;
            let decls = decls(body);
            if let Some(n) = selector
                .strip_prefix(".fh")
                .and_then(|s| s.trim().split(|c: char| !c.is_ascii_digit()).next())
                .and_then(|n| n.parse::<u32>().ok())
            {
                let get = |k: &str| decls.get(k).map(|v| pt(v)).unwrap_or(0.0);
                css.font_classes.insert(n, (get("font-size"), get("line-height"), get("letter-spacing")));
            } else if selector == ".fi" {
                for (k, v) in decls {
                    css.field_base.insert(k, v);
                }
            } else if let Some(id) = selector.strip_prefix('#') {
                if let Some(transform) = decls.get("transform") {
                    css.overrides.insert(id.to_owned(), transform.clone());
                }
            } else if selector == ".sheet" {
                for (k, v) in decls {
                    css.sheet.insert(k, v);
                }
            } else if selector.replace(' ', "") == ".sheet>.page" {
                for (k, v) in decls {
                    css.page_fit.insert(k, v);
                }
            } else if selector.contains("data-overflow-of") {
                if let Some(inset) = decls.get("inset") {
                    css.overflow_inset = Some(parse_box(inset));
                }
            }
        }
    }
    css
}

/// How the `.sheet>.page` rule fits a form page onto its paper. The paper CSS
/// (`bir-print`'s `print_html`) writes the rule in the form the host's web
/// engine prints by, and both forms put the same scaled page at the same place.
#[derive(Debug)]
enum PageFit {
    /// WebKit hosts (macOS, Linux, iOS):
    /// `transform:scale(s);transform-origin:0 0;margin:0 0 -Bpt Lpt`. A
    /// transform keeps the page's own layout box, so the rule centres it with
    /// `L` and pulls its bottom edge up by `B`, what the scale shrinks.
    Transform {
        transform: Affine,
        /// `transform-origin` as written; percentages resolve against the page.
        origin: String,
        /// `[top, right, bottom, left]`.
        margin: [f64; 4],
    },
    /// Chromium hosts (Windows, Android): `zoom:s;margin:0 auto`. Zoom scales
    /// the layout box itself and the auto margins centre it.
    Zoom(f64),
}

impl PageFit {
    fn from_rule(rule: &BTreeMap<String, String>) -> Self {
        // The paper CSS writes the zoom factor as a plain number.
        if let Some(zoom) = rule.get("zoom").map(|v| pt(v)).filter(|zoom| *zoom > 0.0) {
            return PageFit::Zoom(zoom);
        }
        PageFit::Transform {
            transform: rule.get("transform").map(|v| parse_transform(v)).unwrap_or(IDENTITY),
            origin: rule.get("transform-origin").cloned().unwrap_or_else(|| "0 0".to_owned()),
            margin: rule.get("margin").map(|v| parse_box(v)).unwrap_or([0.0; 4]),
        }
    }

    /// The margins `[top, right, bottom, left]` of a `page_w` x `page_h` page
    /// in the block flow of paper `sheet_w` wide. The zoom form's are the ones
    /// the transform form writes out for the same scale, so the rest of the
    /// layout is one path.
    fn margin(&self, page_w: f64, page_h: f64, sheet_w: f64) -> [f64; 4] {
        match self {
            PageFit::Transform { margin, .. } => *margin,
            PageFit::Zoom(zoom) => [
                0.0,
                0.0,
                -(1.0 - zoom) * page_h,
                ((sheet_w - page_w * zoom) / 2.0).max(0.0),
            ],
        }
    }

    /// The page's transform, and its origin in points from the page's top-left.
    fn transform(&self, page_w: f64, page_h: f64) -> (Affine, [f64; 2]) {
        match self {
            // The page's own size resolves `transform-origin` percentages.
            PageFit::Transform { transform, origin, .. } => (*transform, parse_origin(origin, page_w, page_h)),
            PageFit::Zoom(zoom) => ([*zoom, 0.0, 0.0, *zoom, 0.0, 0.0], [0.0, 0.0]),
        }
    }
}

// ------------------------------------------------------------------------------------------------ the tokenizer

/// What a stack frame is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    Sheet,
    Page,
    Cell,
    Slot,
    Caption,
    Field,
    Svg,
    Other,
}

/// One open element while scanning the body.
#[derive(Debug)]
struct Frame {
    kind: Kind,
    /// The sheet this frame belongs to (index into `doc.sheets`).
    sheet: usize,
    /// The form page it belongs to (index into `sheets[sheet].pages`).
    page: usize,
    id: String,
    classes: Vec<String>,
    style: BTreeMap<String, String>,
    /// `data-overflow-of` was present (fields get the alternate inset).
    overflow: bool,
    /// Positioned box in points: cells are page-relative, slots cell-relative.
    bx: f64,
    by: f64,
    bw: f64,
    bh: f64,
    /// Captions and fields accumulate their text here.
    text: String,
    /// Sheet flow state: the next page's layout top and the last page's
    /// bottom margin (sibling margins collapse).
    cursor_y: f64,
    prev_bottom_margin: f64,
    /// The `.page`'s margin (from the `.sheet>.page` rule).
    margin: [f64; 4],
    /// A `.c.f` cell accepts input (it is a hit-test candidate).
    is_fillable: bool,
    /// The cell's `data-cell-kind` (`field`, `label`, `mixed`).
    cell_kind: String,
    /// A Rule 6 continuation band's `data-rule6-of` (its origin cell's id).
    rule6_of: String,
    /// The first child field span's `data-name` when it is a writer key.
    stamped_writer_key: String,
    /// A label cell's input inset `[top, right, bottom, left]` (the specify
    /// input region inside the caption's box).
    label_inset: Option<[f64; 4]>,
    /// A Rule 6 band's child span union, cell-relative `(x, y, w, h)`.
    band_box: Option<(f64, f64, f64, f64)>,
}

impl Frame {
    fn blank(kind: Kind, sheet: usize, page: usize) -> Self {
        Frame {
            kind,
            sheet,
            page,
            id: String::new(),
            classes: Vec::new(),
            style: BTreeMap::new(),
            overflow: false,
            bx: 0.0,
            by: 0.0,
            bw: 0.0,
            bh: 0.0,
            text: String::new(),
            cursor_y: 0.0,
            prev_bottom_margin: 0.0,
            margin: [0.0; 4],
            is_fillable: false,
            cell_kind: String::new(),
            rule6_of: String::new(),
            stamped_writer_key: String::new(),
            label_inset: None,
            band_box: None,
        }
    }
}

/// Elements that never have a close tag (defensive; the sheets have none).
fn is_void(name: &str) -> bool {
    matches!(name, "area" | "base" | "br" | "col" | "embed" | "hr" | "img" | "input" | "link" | "meta" | "param" | "source" | "track" | "wbr")
}

/// The innermost open caption or field (text goes to it even through inline tags).
fn capture_of(stack: &[Frame]) -> Option<usize> {
    stack.iter().rposition(|f| matches!(f.kind, Kind::Caption | Kind::Field))
}

/// The nearest cell or slot: the containing block a `.t`/`.fi.fs` resolves in.
fn anchor_of(stack: &[Frame]) -> Option<usize> {
    stack.iter().rposition(|f| matches!(f.kind, Kind::Cell | Kind::Slot))
}

/// A positioned frame's box in form-page points (a slot adds its cell's).
fn box_of(stack: &[Frame], at: usize) -> (f64, f64, f64, f64) {
    let f = &stack[at];
    if f.kind == Kind::Slot
        && let Some(cell_at) = stack[..at].iter().rposition(|g| g.kind == Kind::Cell)
    {
        let (cx, cy, _, _) = box_of(stack, cell_at);
        return (cx + f.bx, cy + f.by, f.bw, f.bh);
    }
    (f.bx, f.by, f.bw, f.bh)
}

fn current_sheet(stack: &[Frame]) -> usize {
    stack.iter().rev().find(|f| f.kind == Kind::Sheet).map(|f| f.sheet).unwrap_or(0)
}

fn current_page(stack: &[Frame]) -> usize {
    stack.iter().rev().find(|f| f.kind == Kind::Page).map(|f| f.page).unwrap_or(0)
}

fn page_mut<'a>(doc: &'a mut SheetDoc, sheet: usize, page: usize) -> Option<&'a mut FormPage> {
    doc.sheets.get_mut(sheet)?.pages.get_mut(page)
}

/// Whether the open frames hold a `.sheet`: only what sits in one is on the paper.
fn in_sheet(stack: &[Frame]) -> bool {
    stack.iter().any(|f| f.kind == Kind::Sheet)
}

/// The page a caption or a field paints on: the open `.page` of the open `.sheet` it sits in.
/// None anywhere else, where a frame's sheet and page are only the document's first.
fn painting_page<'a>(doc: &'a mut SheetDoc, frame: &Frame, stack: &[Frame]) -> Option<&'a mut FormPage> {
    if !in_sheet(stack) || !stack.iter().any(|f| f.kind == Kind::Page) {
        return None;
    }
    page_mut(doc, frame.sheet, frame.page)
}

/// Words of the paper the canvases will not paint: running HTML that no caption or field holds,
/// or a caption or a field this parser has no place for. The document keeps the first of them,
/// 60 characters at most (`SheetDoc::unread`).
fn leave_unread(doc: &mut SheetDoc, words: &str) {
    if doc.unread.is_none() {
        let words = words.trim();
        if !words.is_empty() {
            doc.unread = Some(words.chars().take(60).collect());
        }
    }
}

/// A caption or a field with no place on a page. On the paper (inside a sheet) the canvases
/// would leave its words out, so the document reports them unread; outside every sheet it is
/// not on the paper.
fn unplaced(doc: &mut SheetDoc, stack: &[Frame], words: &str) {
    if in_sheet(stack) {
        leave_unread(doc, words);
    }
}

/// Parse the static sheet document into a [`SheetDoc`]. The print path parses with the cell
/// writer map; this bare form is the tests' shorthand.
#[cfg(test)]
pub fn parse(html: &str) -> SheetDoc {
    parse_with_writers(html, &BTreeMap::new())
}

/// Parse the static sheet document into a [`SheetDoc`], resolving every
/// fillable cell's writer key through `writers` (cell id -> writer key, from
/// `bir-print`'s `cell_writer_map`).
pub fn parse_with_writers(html: &str, writers: &BTreeMap<String, String>) -> SheetDoc {
    let css = sheet_css(html);
    let body_start = html
        .find("<body")
        .and_then(|at| html[at..].find('>').map(|end| at + end + 1))
        .unwrap_or(0);
    let body_end = html.rfind("</body>").unwrap_or(html.len()).max(body_start);
    let body = &html[body_start..body_end];

    let mut doc = SheetDoc::default();
    let mut stack: Vec<Frame> = Vec::new();

    // The paper box and the `.sheet>.page` fit, from the injected CSS.
    let sheet_w = css.sheet.get("width").map(|v| pt(v)).filter(|v| *v > 0.0).unwrap_or(595.28);
    let sheet_h = css.sheet.get("height").map(|v| pt(v)).filter(|v| *v > 0.0).unwrap_or(840.89);
    let pad_top = css.sheet.get("padding-top").map(|v| pt(v)).unwrap_or(0.0);
    let fit = PageFit::from_rule(&css.page_fit);

    let mut at = 0usize;
    while at < body.len() {
        let Some(found) = body[at..].find('<') else { break };
        let open = at + found;
        // Text before the tag belongs to the innermost caption/field. Words in a sheet that
        // none holds are running HTML: the document says it has them (`SheetDoc::unread`).
        if open > at {
            if let Some(cap) = capture_of(&stack) {
                let decoded = decode_entities(&body[at..open]);
                stack[cap].text.push_str(&decoded);
            } else if doc.unread.is_none() && in_sheet(&stack) {
                leave_unread(&mut doc, &decode_entities(&body[at..open]));
            }
        }
        if body[open..].starts_with("<!--") {
            match body[open..].find("-->") {
                Some(end) => at = open + end + 3,
                None => break,
            }
            continue;
        }
        let Some(gt) = body[open..].find('>') else { break };
        let tag_end = open + gt;
        let tag = &body[open..=tag_end];
        at = tag_end + 1;
        let closing = tag.starts_with("</");
        let list = if closing { Vec::new() } else { attrs(tag) };
        let name_end = tag[1..].find(|c: char| c.is_ascii_whitespace() || c == '>' || c == '/')
            .map(|i| i + 1)
            .unwrap_or(tag.len());
        let name = tag[1..name_end].to_ascii_lowercase();

        if closing {
            let Some(frame) = stack.pop() else { continue };
            match frame.kind {
                Kind::Caption => emit_caption(&mut doc, &css, frame, &stack),
                Kind::Field => emit_field(&mut doc, &css, frame, &stack),
                Kind::Page => close_page(&mut doc, frame, &fit),
                Kind::Cell => close_cell(&mut doc, writers, frame),
                _ => {}
            }
            continue;
        }

        match name.as_str() {
            "style" | "script" => {
                let close_tag = format!("</{name}>");
                if let Some(end) = body[at..].find(&close_tag) {
                    at += end + close_tag.len();
                }
            }
            "svg" => {
                stack.push(Frame::blank(Kind::Svg, current_sheet(&stack), current_page(&stack)));
            }
            "rect" | "path" | "image" => {
                emit_rule(&mut doc, &stack, name == "image", &list);
                if !tag.ends_with("/>") {
                    stack.push(Frame::blank(Kind::Other, current_sheet(&stack), current_page(&stack)));
                }
            }
            "div" => open_div(&mut doc, &mut stack, &list, sheet_w, sheet_h, pad_top, &fit),
            "span" => open_span(&mut stack, &list),
            _ => {
                if !is_void(&name) && !tag.ends_with("/>") {
                    stack.push(Frame::blank(Kind::Other, current_sheet(&stack), current_page(&stack)));
                }
            }
        }
    }

    // Flow sheets grow to their content (min-height is the fixed paper height).
    for sheet in &mut doc.sheets {
        if sheet.flow {
            sheet.height = sheet.height.max(sheet.content_bottom);
        }
    }
    doc
}

/// A `<div>`: sheet, page, cell, slot, caption or plain box.
fn open_div(
    doc: &mut SheetDoc,
    stack: &mut Vec<Frame>,
    list: &[(String, String)],
    sheet_w: f64,
    sheet_h: f64,
    pad_top: f64,
    fit: &PageFit,
) {
    let classes: Vec<String> = attr(list, "class").unwrap_or("").split_whitespace().map(str::to_owned).collect();
    let has = |name: &str| classes.iter().any(|c| c == name);
    let is_sheet = has("sheet");
    let is_flow = has("sheet-flow");
    let is_page = has("page") || classes.iter().any(|c| c.starts_with("page-"));
    let is_cell = has("c");
    let is_slot = has("s");
    let is_caption = has("t");
    let (sheet, page) = (current_sheet(stack), current_page(stack));
    let mut f = Frame {
        id: attr(list, "id").unwrap_or("").to_owned(),
        classes,
        style: decls(attr(list, "style").unwrap_or("")),
        ..Frame::blank(Kind::Other, sheet, page)
    };
    let style_pt = |f: &Frame, name: &str| f.style.get(name).map(|v| pt(v)).unwrap_or(0.0);

    if is_sheet {
        f.kind = Kind::Sheet;
        doc.sheets.push(Sheet {
            label: attr(list, "data-preview-label").unwrap_or("").to_owned(),
            flow: is_flow,
            width: sheet_w,
            height: sheet_h,
            pages: Vec::new(),
            content_bottom: 0.0,
        });
        f.sheet = doc.sheets.len() - 1;
        f.cursor_y = pad_top;
        f.prev_bottom_margin = 0.0;
        stack.push(f);
    } else if is_page {
        f.kind = Kind::Page;
        f.bw = f.style.get("width").map(|v| pt(v)).filter(|v| *v > 0.0).unwrap_or(612.0);
        f.bh = f.style.get("height").map(|v| pt(v)).filter(|v| *v > 0.0).unwrap_or(936.0);
        f.margin = fit.margin(f.bw, f.bh, sheet_w);
        // Block flow inside the sheet: the border box starts below the
        // collapsed margin under the previous page.
        if let Some(sheet_frame) = stack.iter_mut().rev().find(|g| g.kind == Kind::Sheet) {
            let gap = collapse_margin(sheet_frame.prev_bottom_margin, f.margin[0]);
            f.bx = f.margin[3];
            f.by = sheet_frame.cursor_y + gap;
            sheet_frame.cursor_y = f.by + f.bh;
            sheet_frame.prev_bottom_margin = f.margin[2];
            let sheet_idx = sheet_frame.sheet;
            if let Some(sheet) = doc.sheets.get_mut(sheet_idx) {
                sheet.pages.push(FormPage { transform: IDENTITY, rules: Vec::new(), texts: Vec::new(), fields: Vec::new(), cells: Vec::new() });
                f.page = sheet.pages.len() - 1;
            }
        } else {
            f.bx = f.margin[3];
            f.by = pad_top + f.margin[0];
        }
        stack.push(f);
    } else if is_cell {
        f.kind = Kind::Cell;
        f.bx = style_pt(&f, "left");
        f.by = style_pt(&f, "top");
        f.bw = style_pt(&f, "width");
        f.bh = style_pt(&f, "height");
        f.is_fillable = f.classes.iter().any(|c| c == "f");
        f.cell_kind = attr(list, "data-cell-kind").unwrap_or("").to_owned();
        f.rule6_of = attr(list, "data-rule6-of").unwrap_or("").to_owned();
        if let Some(form) = doc.sheets.get_mut(sheet).and_then(|s| s.pages.get_mut(page)) {
            push_cell_chrome(&mut form.rules, &f.style, f.bx, f.by, f.bw, f.bh);
        }
        stack.push(f);
    } else if is_slot {
        f.kind = Kind::Slot;
        f.bx = style_pt(&f, "left");
        f.by = style_pt(&f, "top");
        f.bw = style_pt(&f, "width");
        f.bh = style_pt(&f, "height");
        if let Some(cell) = stack.iter().rev().find(|g| g.kind == Kind::Cell)
            && let Some(form) = doc.sheets.get_mut(sheet).and_then(|s| s.pages.get_mut(page))
        {
            push_slot_chrome(
                &mut form.rules,
                &f.style,
                cell.bx + f.bx,
                cell.by + f.by,
                f.bw,
                f.bh,
            );
        }
        stack.push(f);
    } else if is_caption {
        f.kind = Kind::Caption;
        stack.push(f);
    } else {
        stack.push(f);
    }
}

/// Solid filled rectangle rule in page points.
fn solid_rect(x: f64, y: f64, w: f64, h: f64, fill: String) -> Rule {
    Rule {
        image: false,
        x,
        y,
        w,
        h,
        fill,
        href: String::new(),
        path: String::new(),
        fill_rule: String::new(),
        stroke: String::new(),
        stroke_width: 0.0,
        matrix: IDENTITY,
    }
}

/// Emit rules for a `.c` cell's inline `background` fill (`#hex`) and uniform
/// `box-shadow:inset 0 0 0 <spread> <color>` border so cells that paint over
/// the `.rl` SVG layer (such as comb-segment cells and shaded spacers) render
/// identically on the canvas.
fn push_cell_chrome(
    rules: &mut Vec<Rule>,
    style: &BTreeMap<String, String>,
    x: f64,
    y: f64,
    w: f64,
    h: f64,
) {
    if w <= 0.0 || h <= 0.0 {
        return;
    }
    if let Some(bg) = style.get("background").map(|s| s.trim()) {
        if bg.starts_with('#') && !bg.contains(char::is_whitespace) {
            rules.push(solid_rect(x, y, w, h, bg.to_owned()));
        }
    }
    if let Some(bs) = style.get("box-shadow").map(|s| s.trim()) {
        let tokens: Vec<&str> = bs.split_whitespace().collect();
        if tokens.len() == 6 && tokens[0].eq_ignore_ascii_case("inset") {
            let ox = pt(tokens[1]);
            let oy = pt(tokens[2]);
            let blur = pt(tokens[3]);
            let spread = pt(tokens[4]);
            let color = tokens[5];
            if ox == 0.0 && oy == 0.0 && blur == 0.0 && spread > 0.0 && !color.is_empty() {
                let t = spread.min(w / 2.0).min(h / 2.0);
                rules.push(solid_rect(x, y, w, t, color.to_owned()));
                rules.push(solid_rect(x, y + h - t, w, t, color.to_owned()));
                let inner_h = (h - 2.0 * t).max(0.0);
                if inner_h > 0.0 {
                    rules.push(solid_rect(x, y + t, t, inner_h, color.to_owned()));
                    rules.push(solid_rect(x + w - t, y + t, t, inner_h, color.to_owned()));
                }
            }
        }
    }
}

/// Emit rules for a `.s` comb slot's inline `background:linear-gradient(...)`
/// tick mark (e.g. `linear-gradient(#000,#000) right bottom / 0.72pt 5.76pt no-repeat`).
fn push_slot_chrome(
    rules: &mut Vec<Rule>,
    style: &BTreeMap<String, String>,
    x: f64,
    y: f64,
    w: f64,
    h: f64,
) {
    if w <= 0.0 || h <= 0.0 {
        return;
    }
    let Some(bg) = style.get("background").map(|s| s.trim()) else {
        return;
    };
    let lower = bg.to_ascii_lowercase();
    let Some(g_start) = lower.find("linear-gradient(") else {
        return;
    };
    let after_open = g_start + "linear-gradient(".len();
    let Some(rel_close) = bg[after_open..].find(')') else {
        return;
    };
    let g_close = after_open + rel_close;
    let color = bg[after_open..g_close]
        .split(',')
        .next()
        .map(str::trim)
        .unwrap_or("");
    if color.is_empty() {
        return;
    }
    let rest = bg[g_close + 1..].trim();
    let Some((pos_part, size_part)) = rest.split_once('/') else {
        return;
    };
    let size_tokens: Vec<&str> = size_part.split_whitespace().collect();
    if size_tokens.len() < 2 {
        return;
    }
    let tw = pt(size_tokens[0]);
    let th = pt(size_tokens[1]);
    if tw <= 0.0 || th <= 0.0 {
        return;
    }
    let pos_lower = pos_part.to_ascii_lowercase();
    let rx = if pos_lower.contains("right") {
        x + w - tw
    } else if pos_lower.contains("center") {
        x + (w - tw) / 2.0
    } else {
        x
    };
    let ry = if pos_lower.contains("bottom") {
        y + h - th
    } else if pos_lower.contains("center") {
        y + (h - th) / 2.0
    } else {
        y
    };
    rules.push(solid_rect(rx, ry, tw, th, color.to_owned()));
}

/// A `<span>`: a `.fi.fs` field becomes a [`Kind::Field`]; anything else is
/// a plain box (its text is ignored). A field span inside a fillable cell
/// also feeds the cell's hit-box metadata (stamped writer key, the label
/// cell's input inset, the Rule 6 band's text-area union).
fn open_span(stack: &mut Vec<Frame>, list: &[(String, String)]) {
    let classes: Vec<String> = attr(list, "class").unwrap_or("").split_whitespace().map(str::to_owned).collect();
    let is_field = classes.iter().any(|c| c == "fi") && classes.iter().any(|c| c == "fs");
    let (sheet, page) = (current_sheet(stack), current_page(stack));
    if is_field {
        let id = attr(list, "id").unwrap_or("").to_owned();
        let style = decls(attr(list, "style").unwrap_or(""));
        if let Some(cell_at) = stack.iter().rposition(|f| f.kind == Kind::Cell) {
            let in_slot = stack[cell_at + 1..].iter().any(|f| f.kind == Kind::Slot);
            let cell = &mut stack[cell_at];
            if cell.is_fillable {
                if cell.stamped_writer_key.is_empty()
                    && let Some(name) = attr(list, "data-name")
                {
                    if !name.is_empty() && name != id && !looks_like_cell_id(name) {
                        cell.stamped_writer_key = name.to_owned();
                    }
                }
                if !in_slot {
                    if cell.cell_kind == "label" && cell.label_inset.is_none() {
                        if let Some(inset) = style.get("inset") {
                            cell.label_inset = Some(parse_box(inset));
                        }
                    }
                    if !cell.rule6_of.is_empty() {
                        let sx = style.get("left").map(|v| pt(v)).unwrap_or(0.0);
                        let sy = style.get("top").map(|v| pt(v)).unwrap_or(0.0);
                        let sw = style.get("width").map(|v| pt(v)).unwrap_or(0.0);
                        let sh = style.get("height").map(|v| pt(v)).unwrap_or(0.0);
                        if sw > 0.0 && sh > 0.0 {
                            cell.band_box = Some(match cell.band_box {
                                Some((x, y, w, h)) => (
                                    x.min(sx),
                                    y.min(sy),
                                    (x + w).max(sx + sw) - x.min(sx),
                                    (y + h).max(sy + sh) - y.min(sy),
                                ),
                                None => (sx, sy, sw, sh),
                            });
                        }
                    }
                }
            }
        }
        stack.push(Frame {
            id,
            classes,
            style,
            overflow: attr(list, "data-overflow-of").is_some(),
            ..Frame::blank(Kind::Field, sheet, page)
        });
    } else {
        stack.push(Frame::blank(Kind::Other, sheet, page));
    }
}

/// A `<rect>`/`<path>`/`<image>` of the `.rl` svg becomes a [`Rule`] on the open `.page` of the
/// open `.sheet`. Outside any page it is not drawn on page 1 and reports the document unread so
/// the preview keeps the HTML path.
fn emit_rule(doc: &mut SheetDoc, stack: &[Frame], image: bool, list: &[(String, String)]) {
    let sheet = stack.iter().rev().find(|f| f.kind == Kind::Sheet).map(|f| f.sheet);
    let page = stack.iter().rev().find(|f| f.kind == Kind::Page).map(|f| f.page);
    let Some(form) = sheet.zip(page).and_then(|(s, p)| page_mut(doc, s, p)) else {
        leave_unread(doc, "rule outside page");
        return;
    };
    let num = |name: &str| attr(list, name).map(pt).unwrap_or(0.0);
    let matrix = attr(list, "transform")
        .filter(|t| t.to_ascii_lowercase().starts_with("matrix("))
        .map(parse_transform)
        .unwrap_or(IDENTITY);
    form.rules.push(Rule {
        image,
        x: num("x"),
        y: num("y"),
        w: num("width"),
        h: num("height"),
        fill: attr(list, "fill").unwrap_or("").to_owned(),
        href: attr(list, "href").or_else(|| attr(list, "xlink:href")).unwrap_or("").to_owned(),
        path: attr(list, "d").unwrap_or("").to_owned(),
        stroke: attr(list, "stroke").unwrap_or("").to_owned(),
        stroke_width: num("stroke-width"),
        fill_rule: attr(list, "fill-rule").unwrap_or("").to_owned(),
        matrix,
    });
}

/// The `.page` closes: fold its layout position, the `.sheet>.page` transform,
/// origin and margins into the form-page -> sheet affine.
fn close_page(doc: &mut SheetDoc, frame: Frame, fit: &PageFit) {
    let (m, origin) = fit.transform(frame.bw, frame.bh);
    // visual = pos + O + L*(p - O) + t, with L the transform's linear part and t its own
    // translation: the constant term is pos + O + t - L*O.
    let l_ox = m[0] * origin[0] + m[2] * origin[1];
    let l_oy = m[1] * origin[0] + m[3] * origin[1];
    let transform = [
        m[0],
        m[1],
        m[2],
        m[3],
        frame.bx + origin[0] + m[4] - l_ox,
        frame.by + origin[1] + m[5] - l_oy,
    ];
    // Where the page's paint ends on the sheet: its box through the fit. A page the fit scales
    // down ends above its layout box (the paper CSS pulls the next box up by the same amount),
    // and a flow sheet wraps what is painted.
    let bottom = [(0.0, 0.0), (frame.bw, 0.0), (0.0, frame.bh), (frame.bw, frame.bh)]
        .iter()
        .map(|(x, y)| transform[1] * x + transform[3] * y + transform[5])
        .fold(f64::MIN, f64::max);
    if let Some(sheet) = doc.sheets.get_mut(frame.sheet) {
        if let Some(form) = sheet.pages.get_mut(frame.page) {
            form.transform = transform;
        }
        sheet.content_bottom = sheet.content_bottom.max(bottom);
    }
}

/// `p1c7`, `p2c15`, `p1c100_clone2` -> true: cell ids are page-indexed
/// (`p<page>c<n>`), writer keys never are.
fn looks_like_cell_id(s: &str) -> bool {
    let b = s.as_bytes();
    b.len() >= 3 && b[0] == b'p' && b[1].is_ascii_digit() && b[2] == b'c'
}

/// A fillable `.c.f` cell closes: record its hit box and writer key for the
/// preview's hover/click overlay.
fn close_cell(doc: &mut SheetDoc, writers: &BTreeMap<String, String>, frame: Frame) {
    if !frame.is_fillable {
        return;
    }
    let cell_id = if !frame.rule6_of.is_empty() {
        frame.rule6_of.clone()
    } else {
        frame.id.clone()
    };
    let (x, y, w, h) = if !frame.rule6_of.is_empty() && frame.band_box.is_some() {
        let (bx, by, bw, bh) = frame.band_box.unwrap();
        (frame.bx + bx, frame.by + by, bw, bh)
    } else if frame.cell_kind == "label" && frame.label_inset.is_some() {
        let [t, r, b, l] = frame.label_inset.unwrap();
        (
            frame.bx + l,
            frame.by + t,
            (frame.bw - l - r).max(0.0),
            (frame.bh - t - b).max(0.0),
        )
    } else {
        (frame.bx, frame.by, frame.bw, frame.bh)
    };
    let writer_key = if !frame.stamped_writer_key.is_empty() {
        frame.stamped_writer_key.clone()
    } else {
        writers.get(&cell_id).cloned().unwrap_or_default()
    };
    if w > 0.0 && h > 0.0 && !cell_id.is_empty() {
        if let Some(form) = page_mut(doc, frame.sheet, frame.page) {
            form.cells.push(CellBox {
                id: cell_id,
                writer_key,
                x,
                y,
                w,
                h,
            });
        }
    }
}

/// A `.t` caption run -> [`Text`] on the open page.
fn emit_caption(doc: &mut SheetDoc, css: &SheetCss, frame: Frame, stack: &[Frame]) {
    let text = frame.text.trim_end_matches('\n').to_owned();
    if text.trim().is_empty() {
        return;
    }
    let style = &frame.style;
    let size = style.get("font-size").map(|v| pt(v)).filter(|v| *v > 0.0).unwrap_or(10.0);
    let line_height = style.get("line-height").map(|v| pt(v)).filter(|v| *v > 0.0).unwrap_or(size * 1.2);
    let family = resolve_family(style.get("font-family").map(String::as_str).unwrap_or(""));
    let weight = font_weight(style.get("font-weight").map(String::as_str));
    let italic = style.get("font-style").is_some_and(|v| v.as_str() == "italic" || v.as_str() == "oblique");
    let color = style.get("color").cloned().unwrap_or_else(|| "#000000".to_owned());
    // A `#id` print-override transform replaces the inline one; the origin
    // stays the inline `transform-origin` (usually `0 Npt`).
    let inline = style.get("transform").map(|v| parse_transform(v)).unwrap_or(IDENTITY);
    let transform = css.overrides.get(&frame.id).map(|v| parse_transform(v)).unwrap_or(inline);
    let origin = style
        .get("transform-origin")
        .map(|v| parse_origin(v, 0.0, line_height))
        .unwrap_or([0.0, line_height / 2.0]);
    // The run sits at its own left/top, plus any positioned ancestor's offset
    // (a `.t` inside a cell would be cell-relative; the sheets keep them in
    // `.layer-text`, so this is normally the page origin).
    let (ax, ay) = anchor_of(stack).map(|i| {
        let (bx, by, _, _) = box_of(stack, i);
        (bx, by)
    }).unwrap_or((0.0, 0.0));
    let x = ax + style.get("left").map(|v| pt(v)).unwrap_or(0.0);
    let y = ay + style.get("top").map(|v| pt(v)).unwrap_or(0.0);
    let letter_spacing = style.get("letter-spacing").map(|v| pt(v)).unwrap_or(0.0);
    let word_spacing = style.get("word-spacing").map(|v| pt(v)).unwrap_or(0.0);
    let Some(form) = painting_page(doc, &frame, stack) else { return unplaced(doc, stack, &text) };
    form.texts.push(Text {
        id: frame.id,
        text,
        x,
        y,
        w: 0.0,
        h: 0.0,
        family,
        size,
        weight,
        italic,
        color,
        align: 0,
        mid_y: y + line_height / 2.0,
        origin,
        transform,
        letter_spacing,
        word_spacing,
        line_height,
        wrap: false,
    });
}

/// A `.fi.fs` field span -> [`Text`] on the open page.
fn emit_field(doc: &mut SheetDoc, css: &SheetCss, frame: Frame, stack: &[Frame]) {
    let text = frame.text.trim_end_matches('\n').to_owned();
    if text.is_empty() {
        return;
    }
    // The box: the enclosing slot, or the enclosing cell shrunk by `inset`
    // (a slot's own `inset:0` fills it; `data-overflow-of` uses the sheet's
    // alternate inset). A value outside any cell or slot has no box to sit in.
    let Some(anchor) = anchor_of(stack) else { return unplaced(doc, stack, &text) };
    let (mut bx, mut by, mut bw, mut bh) = box_of(stack, anchor);
    let has_explicit_w = frame.style.get("width").is_some_and(|v| !v.contains('%'));
    let has_explicit_h = frame.style.get("height").is_some_and(|v| !v.contains('%'));
    if has_explicit_w {
        if let Some(w) = frame.style.get("width").map(|v| pt(v)).filter(|v| *v > 0.0) {
            bw = w;
        }
    }
    if has_explicit_h {
        if let Some(h) = frame.style.get("height").map(|v| pt(v)).filter(|v| *v > 0.0) {
            bh = h;
        }
    }
    let inset = if frame.overflow && !has_explicit_w {
        css.overflow_inset.unwrap_or([0.75, 1.0, 0.75, 1.0])
    } else {
        frame.style.get("inset").map(|v| parse_box(v)).unwrap_or([0.0; 4])
    };
    let top = frame.style.get("top").map(|v| pt(v)).unwrap_or(inset[0]);
    let right = frame.style.get("right").map(|v| pt(v)).unwrap_or(inset[1]);
    let bottom = frame.style.get("bottom").map(|v| pt(v)).unwrap_or(inset[2]);
    let left = frame.style.get("left").map(|v| pt(v)).unwrap_or(inset[3]);
    bx += left;
    by += top;
    if !has_explicit_w {
        bw = (bw - left - right).max(0.0);
    }
    if !has_explicit_h {
        bh = (bh - top - bottom).max(0.0);
    }
    // Padding shrinks the content box the flex layout centres in.
    let pad = |name: &str| frame.style.get(name).map(|v| pt(v)).unwrap_or(0.0);
    let pad_all = pad("padding");
    let (pad_l, pad_r, pad_t, pad_b) = (
        if frame.style.contains_key("padding-left") { pad("padding-left") } else { pad_all },
        if frame.style.contains_key("padding-right") {
            if frame.overflow && frame.style.get("text-align").is_some_and(|v| v == "right") {
                0.0
            } else {
                pad("padding-right")
            }
        } else {
            pad_all
        },
        if frame.style.contains_key("padding-top") { pad("padding-top") } else { pad_all },
        if frame.style.contains_key("padding-bottom") { pad("padding-bottom") } else { pad_all },
    );
    let (cx, cy, cw, ch) = (bx + pad_l, by + pad_t, (bw - pad_l - pad_r).max(0.0), (bh - pad_t - pad_b).max(0.0));

    // Type: `.fi` base, `.fhN` class, inline style on top.
    let fh = frame
        .classes
        .iter()
        .find_map(|c| c.strip_prefix("fh"))
        .and_then(|n| n.parse::<u32>().ok())
        .and_then(|n| css.font_classes.get(&n).copied());
    let size = frame
        .style
        .get("font-size")
        .map(|v| pt(v))
        .filter(|v| *v > 0.0)
        .or_else(|| fh.map(|f| f.0).filter(|v| *v > 0.0))
        .or_else(|| css.field_base.get("font-size").map(|v| pt(v)).filter(|v| *v > 0.0))
        .unwrap_or(8.0);
    let family = frame
        .style
        .get("font-family")
        .map(|v| resolve_family(v))
        .or_else(|| css.field_base.get("font-family").map(|v| resolve_family(v)))
        .unwrap_or_else(|| "Arimo".to_owned());
    let weight = font_weight(
        frame.style.get("font-weight").map(String::as_str).or(css.field_base.get("font-weight").map(String::as_str)),
    );
    let italic = frame
        .style
        .get("font-style")
        .map(String::as_str)
        .or(css.field_base.get("font-style").map(String::as_str))
        .is_some_and(|v| v == "italic" || v == "oblique");
    let color = frame
        .style
        .get("color")
        .cloned()
        .or_else(|| css.field_base.get("color").cloned())
        .unwrap_or_else(|| "#000000".to_owned());
    // `.fi.fs` is `display:flex`; `.fc` sets `justify-content:center`, else
    // flex-start. (`text-align` does not apply inside a flex container.)
    let align = if frame.classes.iter().any(|c| c == "fc")
        || frame.style.get("text-align").is_some_and(|v| v == "center")
    {
        1
    } else if frame.style.get("text-align").is_some_and(|v| v == "right") {
        2
    } else {
        0
    };
    let letter_spacing = frame
        .style
        .get("letter-spacing")
        .map(|v| pt(v))
        .or_else(|| fh.map(|f| f.2))
        .unwrap_or(0.0);
    let word_spacing = frame.style.get("word-spacing").map(|v| pt(v)).unwrap_or(0.0);
    let line_height = frame
        .style
        .get("line-height")
        .map(|v| parse_line_height(v, size))
        .filter(|v| *v > 0.0)
        .or_else(|| fh.map(|f| f.1).filter(|v| *v > 0.0))
        .unwrap_or(size * 1.2);
    let wrap = white_space_wraps(
        frame
            .style
            .get("white-space")
            .or_else(|| css.field_base.get("white-space"))
            .map(String::as_str),
    );
    // `align-items:center` puts the text's line box centre on the content
    // box's centre.
    let mid_y = cy + ch / 2.0;
    let inline = frame.style.get("transform").map(|v| parse_transform(v)).unwrap_or(IDENTITY);
    let transform = css.overrides.get(&frame.id).map(|v| parse_transform(v)).unwrap_or(inline);
    let origin = frame
        .style
        .get("transform-origin")
        .map(|v| parse_origin(v, cw, ch))
        .unwrap_or([cw / 2.0, ch / 2.0]);
    let Some(form) = painting_page(doc, &frame, stack) else { return unplaced(doc, stack, &text) };
    form.fields.push(Text {
        id: frame.id,
        text,
        x: cx,
        y: cy,
        w: cw,
        h: ch,
        family,
        size,
        weight,
        italic,
        color,
        align,
        mid_y,
        origin,
        transform,
        letter_spacing,
        word_spacing,
        line_height,
        wrap,
    });
}

// ------------------------------------------------------------------------------------------------ tests

#[cfg(test)]
mod tests {
    use super::*;

    /// Scratch helper, run by name with `-- --ignored`: writes the staticized
    /// sheet of each slug to the system's temporary folder as
    /// `sheet-<slug>.html`, for inspection while building the parser.
    #[test]
    #[ignore = "writes sheets to the temporary folder for inspection; run by name"]
    fn dump_static_sheet() {
        let fields = std::collections::BTreeMap::new();
        for slug in ["1604c-2018", "0605-1999", "2551q-2018"] {
            let html = bir_print::frozen_html::filled_document_with_receipt(slug, &fields, None)
                .expect("filled document");
            let html = bir_app_api::static_html::staticize(&bir_app_api::print_sheet::prepare_html_for(
                slug, &html, true,
            ));
            let path = std::env::temp_dir().join(format!("sheet-{slug}.html"));
            std::fs::write(&path, &html).expect("write dump");
            eprintln!("wrote {} ({} bytes)", path.display(), html.len());
        }
    }

    /// A small document exercising every item kind the parser emits.
    #[test]
    fn parses_a_small_sheet() {
        let html = r##"<!doctype html><html><head><style>
.fi { font-family:"eBIRForms Arimo", Arimo, sans-serif; font-weight:400; word-spacing:-0.1pt }
.fh4 { font-size:8.04pt;line-height:11.28pt;letter-spacing:-0.02pt }
.sheet { width:595.28pt;height:840.89pt;padding-top:10pt }
.sheet>.page { transform:scale(0.8781);transform-origin:0 0;margin:0 0 -114.11pt 28.9452pt }
#p1t0 { transform:translateY(0.78pt) scaleX(0.96782) !important }
</style><style>.fi.fs{display:flex;align-items:center;justify-content:flex-start}</style></head>
<body><div class="sheet" data-preview-label="Page 1 of 1"><div class="page page-1" style="width:612pt;height:936pt">
<svg class="rl" viewBox="0 0 612 936"><rect x="21.84" y="51.6" width="1.44" height="63.26" fill="#000000"/><image href="data:image/png;base64,AAAA" x="0" y="0" width="1" height="1" transform="matrix(43.2,0,0,36,212.52,13.2)"/></svg>
<div class="layer-text"><div class="t" id="p1t0" style="left:237.17pt;top:18.75pt;font-family:&quot;eBIRForms Arimo&quot;, Arimo;font-size:8.04pt;font-weight:700;line-height:8.96pt;color:#000000;transform:translateY(1.14pt);transform-origin:0 7.48pt">  HELLO &amp; GOODBYE  </div></div>
<div class="c f" id="p1c4" style="left:135.02pt;top:115.34pt;width:73.59pt;height:22.56pt"><div class="s" data-slot="2" style="left:36.72pt;top:0.48pt;width:18.36pt;height:20.64pt"><span class="fi fh4 fc fs" id="p1c4-s2">X</span></div></div>
<div class="c f" id="p1c8" style="left:306.24pt;top:119.88pt;width:13.68pt;height:12.24pt"><span class="fi fh4 fs" id="p1c8-i" style="inset:0.48pt">AB</span></div>
</div></div></body></html>"##;
        let doc = parse(html);
        assert_eq!(doc.sheets.len(), 1);
        // Every word is a caption's or a field's.
        assert_eq!(doc.unread, None);
        let sheet = &doc.sheets[0];
        assert_eq!(sheet.label, "Page 1 of 1");
        assert!(!sheet.flow);
        assert_eq!(sheet.pages.len(), 1);
        let page = &sheet.pages[0];
        // scale(0.8781) about (0,0) at position (28.9452, 10): e=28.9452, f=10.
        assert!((page.transform[0] - 0.8781).abs() < 1e-6);
        assert!((page.transform[4] - 28.9452).abs() < 1e-6);
        assert!((page.transform[5] - 10.0).abs() < 1e-6);
        // One rect and one image, in order.
        assert_eq!(page.rules.len(), 2);
        assert!(!page.rules[0].image);
        assert!((page.rules[0].x - 21.84).abs() < 1e-6);
        assert!(page.rules[1].image);
        assert_eq!(page.rules[1].href, "data:image/png;base64,AAAA");
        // The caption keeps its spaces and entity, picks up the override.
        assert_eq!(page.texts.len(), 1);
        let cap = &page.texts[0];
        assert_eq!(cap.text, "  HELLO & GOODBYE  ");
        assert_eq!(cap.id, "p1t0");
        assert!((cap.transform[0] - 0.96782).abs() < 1e-6, "override scaleX wins");
        assert!((cap.transform[5] - 0.78).abs() < 1e-6);
        // The slot field: box = cell (135.02,115.34) + slot (36.72,0.48).
        assert_eq!(page.fields.len(), 2);
        let slot_field = page.fields.iter().find(|t| t.id == "p1c4-s2").unwrap();
        assert!((slot_field.x - (135.02 + 36.72)).abs() < 1e-6);
        assert!((slot_field.y - (115.34 + 0.48)).abs() < 1e-6);
        assert!((slot_field.w - 18.36).abs() < 1e-6);
        assert_eq!(slot_field.align, 1, "fc centres");
        assert_eq!(slot_field.family, "Arimo");
        // The cell field: box = cell shrunk by inset 0.48.
        let cell_field = page.fields.iter().find(|t| t.id == "p1c8-i").unwrap();
        assert!((cell_field.x - (306.24 + 0.48)).abs() < 1e-6);
        assert!((cell_field.w - (13.68 - 0.96)).abs() < 1e-6);
        assert_eq!(cell_field.text, "AB");
    }

    /// The paper CSS fits the page by `zoom` with auto margins on Windows and
    /// Android, and by `transform` with written-out margins elsewhere
    /// (`print_html`'s `page_scale_rule`). Either form puts the page, and the
    /// page after it, at the same place.
    #[test]
    fn the_zoom_fit_lands_where_the_transform_fit_does() {
        let fits = |rule: &str| -> Vec<[f64; 6]> {
            let html = format!(
                r##"<!doctype html><html><head><style>
.sheet {{ width:595.28pt;height:840.89pt;padding-top:10pt }}
.sheet>.page {{ {rule} }}
</style></head>
<body><div class="sheet"><div class="page page-1" style="width:612pt;height:936pt"></div><div class="page page-2" style="width:612pt;height:936pt"></div></div></body></html>"##
            );
            parse(&html).sheets[0].pages.iter().map(|page| page.transform).collect()
        };
        let by_transform = fits("transform:scale(0.5);transform-origin:0 0;margin:0 0 -468pt 144.64pt");
        let by_zoom = fits("zoom:0.5;margin:0 auto");
        assert_eq!(by_zoom.len(), 2);
        assert_eq!(by_transform.len(), 2);
        for (zoom, transform) in by_zoom.iter().zip(&by_transform) {
            for (z, t) in zoom.iter().zip(transform) {
                assert!((z - t).abs() < 1e-9, "zoom {by_zoom:?} against transform {by_transform:?}");
            }
        }
        // Half size, centred on the 595.28pt paper under its 10pt top padding;
        // the second page starts where the first one's scaled box ends.
        assert!((by_zoom[0][0] - 0.5).abs() < 1e-9);
        assert!((by_zoom[0][3] - 0.5).abs() < 1e-9);
        assert!((by_zoom[0][4] - 144.64).abs() < 1e-9);
        assert!((by_zoom[0][5] - 10.0).abs() < 1e-9);
        assert!((by_zoom[1][5] - 478.0).abs() < 1e-9);
        // The factor the paper CSS writes for a Folio page on A4.
        let folio = fits("zoom:0.8781;margin:0 auto;break-after:auto;page-break-after:auto");
        assert!((folio[0][0] - 0.8781).abs() < 1e-9);
        assert!((folio[0][4] - 28.9414).abs() < 1e-9);
        assert!((folio[0][5] - 10.0).abs() < 1e-9);
    }

    /// One fixed sheet (or a flow sheet) holding one page of `page_h` points under `rule`.
    fn one_page(sheet_class: &str, rule: &str, page_h: f64) -> SheetDoc {
        parse(&format!(
            r##"<!doctype html><html><head><style>
.sheet {{ width:595.28pt;height:840.89pt;padding-top:10pt }}
.sheet>.page {{ {rule} }}
</style></head>
<body><div class="{sheet_class}"><div class="page page-1" style="width:612pt;height:{page_h}pt"></div></div></body></html>"##
        ))
    }

    /// The page's own transform may carry a translation: it moves the page by that much, once,
    /// whatever the origin. (The paper CSS writes a scale only.)
    #[test]
    fn a_page_transform_with_a_translate_moves_the_page_by_it() {
        let at = |rule: &str| one_page("sheet", rule, 936.0).sheets[0].pages[0].transform;
        let plain = at("transform:scale(0.5);transform-origin:0 0;margin:0 0 -468pt 144.64pt");
        let moved = at("transform:translate(7pt,3pt) scale(0.5);transform-origin:0 0;margin:0 0 -468pt 144.64pt");
        assert!((moved[0] - 0.5).abs() < 1e-9 && (moved[3] - 0.5).abs() < 1e-9, "{moved:?}");
        assert!((moved[4] - (plain[4] + 7.0)).abs() < 1e-9, "{moved:?} against {plain:?}");
        assert!((moved[5] - (plain[5] + 3.0)).abs() < 1e-9, "{moved:?} against {plain:?}");
        // About the page's centre: visual = pos + O + L*(p - O) + t. The page is at (0, 10), O is
        // (306, 468) and L*O (153, 234), so its corner lands at (0 + 306 + 7 - 153, 10 + 468 + 3 - 234).
        let centred = at("transform:translate(7pt,3pt) scale(0.5);transform-origin:306pt 468pt;margin:0");
        assert!((centred[4] - 160.0).abs() < 1e-9, "{centred:?}");
        assert!((centred[5] - 247.0).abs() < 1e-9, "{centred:?}");
    }

    /// A flow sheet wraps what its pages paint. A page the fit scales down ends above its layout
    /// box, so the sheet keeps the paper's height instead of growing by what the scale took off
    /// (about 114pt for a Folio page), in either form of the fit.
    #[test]
    fn a_flow_sheet_wraps_the_scaled_page_not_its_layout_box() {
        for rule in [
            "transform:scale(0.8781);transform-origin:0 0;margin:0 0 -114.0984pt 28.9414pt",
            "zoom:0.8781;margin:0 auto",
        ] {
            let doc = one_page("sheet sheet-flow", rule, 936.0);
            let sheet = &doc.sheets[0];
            assert!(sheet.flow);
            // 10 + 936 x 0.8781 = 831.9016, under the paper's 840.89.
            assert!((sheet.content_bottom - 831.9016).abs() < 1e-6, "{rule}: {}", sheet.content_bottom);
            assert!((sheet.height - 840.89).abs() < 1e-9, "{rule}: {}", sheet.height);
            // A longer page grows the sheet to where its paint ends: 10 + 1200 x 0.8781.
            let long = one_page("sheet sheet-flow", rule, 1200.0);
            assert!((long.sheets[0].height - 1063.72).abs() < 1e-6, "{rule}: {}", long.sheets[0].height);
            // A fixed sheet never grows.
            let fixed = one_page("sheet", rule, 1200.0);
            assert!((fixed.sheets[0].height - 840.89).abs() < 1e-9, "{rule}: {}", fixed.sheets[0].height);
        }
    }

    /// Words no caption or field holds are running HTML this parser does not lay out: the
    /// document says it has them, so the canvases leave it to the page.
    #[test]
    fn words_outside_captions_and_fields_are_reported_unread() {
        let document = |sheets: &str| {
            format!(
                r##"<!doctype html><html><head><style>
.sheet {{ width:595.28pt;height:840.89pt;padding-top:10pt }}
</style></head><body><a class="doc-link" href="guide.html">Guide</a>{sheets}</body></html>"##
            )
        };
        // Captions (through their inline tags), fields and the space between tags are read. The
        // link outside the sheets is not on the paper.
        let read = parse(&document(
            r##"<div class="sheet"> <div class="page page-1" style="width:612pt;height:936pt">
<div class="layer-text"><div class="t" id="p1t0" style="left:1pt;top:1pt">Caption <b>bold</b></div></div>
<div class="c f" id="p1c1" style="left:1pt;top:20pt;width:50pt;height:12pt"><span class="fi fs" id="p1c1-i">VALUE</span></div>&nbsp;
</div></div>"##,
        ));
        assert_eq!(read.unread, None);
        assert_eq!(read.sheets[0].pages[0].texts[0].text, "Caption bold");
        // The strip above a test send's form.
        let strip = parse(&document(
            r##"<div class="sheet"><div class="test-send-warning">Test send: not filed.</div><div class="page page-1" style="width:612pt;height:936pt"></div></div>"##,
        ));
        assert_eq!(strip.unread.as_deref(), Some("Test send: not filed."));
        // A receipt's email, on its flow sheet. Only the first words are kept, and only 60 characters.
        let receipt = parse(&document(
            r##"<div class="sheet"><div class="page page-1" style="width:612pt;height:936pt"></div></div><div class="sheet sheet-flow"><div class="page page-receipt" style="width:612pt;min-height:936pt;height:auto"><div class="receipt-html"><p>Your return was received by the Bureau of Internal Revenue on the date shown.</p><p>Second</p></div></div></div>"##,
        ));
        assert_eq!(receipt.unread.as_deref(), Some("Your return was received by the Bureau of Internal Revenue o"));
        assert!(receipt.sheets[1].flow);
    }

    /// A caption or a field value the parser has no place for would be missing from the canvases
    /// too: its words are reported unread like running HTML's, so the document stays with the page.
    #[test]
    fn a_caption_or_field_with_no_place_on_a_page_is_reported_unread() {
        let document = |sheets: &str| {
            format!(
                r##"<!doctype html><html><head><style>
.sheet {{ width:595.28pt;height:840.89pt;padding-top:10pt }}
</style></head><body>{sheets}</body></html>"##
            )
        };
        let on_page = |inner: &str| {
            document(&format!(
                r##"<div class="sheet"><div class="page page-1" style="width:612pt;height:936pt">{inner}</div></div>"##
            ))
        };
        // In its cell the value is a field of the page: read, and drawn.
        let placed = parse(&on_page(
            r##"<div class="c f" id="p1c1" style="left:1pt;top:20pt;width:50pt;height:12pt"><span class="fi fs" id="p1c1-i">VALUE</span></div>"##,
        ));
        assert_eq!(placed.unread, None);
        assert_eq!(placed.sheets[0].pages[0].fields[0].text, "VALUE");
        // The same value outside any `.c` or `.s` box has no box to sit in: not drawn, and reported.
        let loose = parse(&on_page(r##"<span class="fi fs" id="loose">VALUE</span>"##));
        assert!(loose.sheets[0].pages[0].fields.is_empty());
        assert_eq!(loose.unread.as_deref(), Some("VALUE"));
        // Only the first 60 characters are kept, as for running HTML.
        let long = parse(&on_page(&format!(r##"<span class="fi fs" id="loose">{}</span>"##, "9".repeat(80))));
        assert_eq!(long.unread.as_deref(), Some("9".repeat(60).as_str()));
        // A caption on a sheet but outside every page: no page paints it, and none takes it over.
        let caption = parse(&document(
            r##"<div class="sheet"><div class="page page-1" style="width:612pt;height:936pt"></div><div class="t" id="t0" style="left:1pt;top:1pt">Loose caption</div></div>"##,
        ));
        assert!(caption.sheets[0].pages[0].texts.is_empty());
        assert_eq!(caption.unread.as_deref(), Some("Loose caption"));
        // A value in its cell, the cell on a sheet that has no page.
        let cell = parse(&document(
            r##"<div class="sheet"><div class="c f" id="c1" style="left:1pt;top:20pt;width:50pt;height:12pt"><span class="fi fs" id="c1-i">VALUE</span></div></div>"##,
        ));
        assert!(cell.sheets[0].pages.is_empty());
        assert_eq!(cell.unread.as_deref(), Some("VALUE"));
        // Outside every sheet nothing is on the paper: no sheet's page paints it, nothing is reported.
        let outside = parse(&document(
            r##"<div class="sheet"><div class="page page-1" style="width:612pt;height:936pt"></div></div><div class="t" id="t0" style="left:1pt;top:1pt">Not on the paper</div><span class="fi fs" id="loose">VALUE</span>"##,
        ));
        assert_eq!(outside.unread, None);
        assert!(outside.sheets[0].pages[0].texts.is_empty());
        assert!(outside.sheets[0].pages[0].fields.is_empty());
    }

    /// The real documents: a plain 2551Q is read whole; with BIR's receipt page, or sent as a
    /// test, it holds words that are no caption and no field.
    #[test]
    fn a_real_2551q_is_read_whole_until_it_carries_a_receipt_or_the_test_send_strip() {
        let fields = std::collections::BTreeMap::new();
        let sheets = |html: &str| {
            parse(&bir_app_api::static_html::staticize(&bir_app_api::print_sheet::prepare_html_for(
                "2551q-2018", html, true,
            )))
        };
        let plain = sheets(&bir_print::frozen_html::filled_document("2551q-2018", &fields).expect("filled document"));
        assert_eq!(plain.unread, None);
        assert!(plain.sheets.len() >= 2 && plain.sheets.iter().all(|sheet| !sheet.flow));

        let receipt = bir_print::frozen_html::ReceiptPage {
            to: "juana@example.com".to_owned(),
            body_text: "Your return was received.".to_owned(),
            ..Default::default()
        };
        let confirmed = sheets(
            &bir_print::frozen_html::filled_document_with_receipt("2551q-2018", &fields, Some(&receipt))
                .expect("filled document"),
        );
        assert!(confirmed.unread.is_some());
        assert!(confirmed.sheets.last().is_some_and(|sheet| sheet.flow), "the receipt page is a flow sheet");

        let test_send = sheets(
            &bir_print::frozen_html::filled_document_test_send("2551q-2018", &fields).expect("test-send print"),
        );
        assert_eq!(test_send.unread.as_deref(), Some("Test send: not filed. Nothing reached the BIR."));
    }

    /// The real 1604C sheet parses to one page with its full census.
    #[test]
    fn parses_the_real_1604c_sheet() {
        let fields: BTreeMap<String, String> = [
            ("p1c22", "JUANA DE LOS SANTOS"),
            ("p1c24", "123 EXAMPLE STREET BRGY SAN JOSE"),
            ("p1c8", "1"),
            ("p1c4", "0012"),
        ]
        .iter()
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect();
        let html = bir_print::frozen_html::filled_document_with_receipt("1604c-2018", &fields, None)
            .expect("filled document");
        let html = bir_app_api::static_html::staticize(&bir_app_api::print_sheet::prepare_html_for(
            "1604c-2018", &html, true,
        ));
        let doc = parse(&html);
        assert_eq!(doc.sheets.len(), 1);
        let sheet = &doc.sheets[0];
        assert_eq!(sheet.pages.len(), 1);
        let page = &sheet.pages[0];
        assert!(page.rules.len() > 500, "rules: {}", page.rules.len());
        assert!(page.texts.len() > 100, "captions: {}", page.texts.len());
        // Only filled slots emit: 19 + 30 + 1 + 4 chars across the combs and texts.
        assert!(page.fields.len() > 40, "fields: {}", page.fields.len());
        let filled: Vec<&str> = page.fields.iter().map(|t| t.text.as_str()).collect();
        assert!(filled.contains(&"J"), "comb slot of JUANA...");
        assert!(filled.contains(&"1"), "the p1c8 text field");
        let cap = page.texts.iter().find(|t| t.id == "p1t0").expect("p1t0");
        assert!(cap.text.contains("REPUBLIC OF THE PHILIPPINES"), "{}", cap.text);
        assert!((cap.transform[0] - 0.97357).abs() < 1e-4, "override scaleX: {}", cap.transform[0]);
        // Sheet is A4, page is Folio scaled on, centred under the top padding:
        // the same place whichever form of the fit this host's paper CSS writes.
        assert!((sheet.width - 595.28).abs() < 0.01);
        assert!((page.transform[0] - 0.8781).abs() < 1e-3);
        assert!((page.transform[4] - 28.945).abs() < 0.01, "left: {}", page.transform[4]);
        assert!((page.transform[5] - 10.0).abs() < 0.01, "top: {}", page.transform[5]);
    }

    #[test]
    fn parses_1604c_fields_and_writer_keys() {
        let profile: bir_core::TaxpayerProfile = serde_json::from_value(serde_json::json!({
            "full_name": "JUANA SANTOS",
            "tin": { "segment1": "000", "segment2": "123", "segment3": "453", "branch": "00000" },
            "rdo_code": "039",
            "line_of_business": "RETAIL",
            "registered_address": "QUEZON CITY",
            "zip_code": "1100",
            "phone": "8123456",
            "email": "juana@example.com",
            "default_form_type": "1604C",
            "taxpayer_type": "Individual"
        }))
        .expect("valid profile");
        let mut draft = bir_core::forms::form_1604c::Form1604cDraft::new_from_profile(&profile, 2026);
        draft.is_amended = true;
        draft.number_of_attached_sheets = 12;
        draft.top_withholding_agent = true;
        draft.refunds_released = true;

        let map = draft.to_print_field_map();
        let html = bir_print::frozen_html::filled_document("1604c-2018", &map)
            .expect("filled 1604C document");
        let html = bir_app_api::static_html::staticize(&bir_app_api::print_sheet::prepare_html_for(
            "1604c-2018",
            &html,
            true,
        ));
        let writers = bir_print::frozen_html::cell_writer_map("1604c-2018");
        assert!(!writers.is_empty(), "1604C writer-cells.json must map");
        let doc = parse_with_writers(&html, &writers);
        assert_eq!(doc.unread, None, "every word of a plain 1604C is a caption or a field");
        assert_eq!(doc.sheets.len(), 1, "1604C is a one-page form");
        assert!(!doc.sheets[0].flow, "1604C sheet must not be a flow sheet");

        let page1 = &doc.sheets[0].pages[0];
        let joined: String = page1
            .fields
            .iter()
            .map(|f| f.text.as_str())
            .collect::<Vec<_>>()
            .join("");
        for expected in ["JUANA", "SANTOS", "QUEZON", "CITY", "039", "1100", "12"] {
            assert!(
                joined.contains(expected),
                "expected {expected:?} among 1604C parsed fields: {joined}"
            );
        }
        assert!(
            !page1.cells.is_empty(),
            "1604C page 1 must emit cells with writer keys"
        );
        for c in &page1.cells {
            assert!(c.w > 0.0 && c.h > 0.0, "cell {} has no area", c.id);
        }
    }

    #[test]
    fn parses_2551q_fields() {
        let profile: bir_core::TaxpayerProfile = serde_json::from_value(serde_json::json!({
            "full_name": "JUANA SANTOS",
            "tin": { "segment1": "000", "segment2": "123", "segment3": "453", "branch": "00000" },
            "rdo_code": "039",
            "line_of_business": "RETAIL",
            "registered_address": "QUEZON CITY",
            "zip_code": "1100",
            "phone": "09123456789",
            "email": "juana@example.com",
            "default_form_type": "2551Qv2018",
            "taxpayer_type": "Individual"
        })).expect("valid profile");
        let mut draft = bir_core::forms::form_2551q::Form2551QDraft::new_from_profile(&profile, 2026, 3);
        draft.tax_relief = true;
        draft.tax_relief_specification = "1".into(); // choice 1: Special Rate
        let map = draft.to_print_field_map();
        let html = bir_print::frozen_html::filled_document("2551q-2018", &map)
            .expect("filled document");
        let html = bir_app_api::static_html::staticize(&bir_app_api::print_sheet::prepare_html_for(
            "2551q-2018", &html, true,
        ));
        let doc = parse(&html);
        let page = &doc.sheets[0].pages[0];
        let p1c42_texts: Vec<String> = page
            .fields
            .iter()
            .filter(|f| f.id.starts_with("p1c42"))
            .map(|f| f.text.clone())
            .collect();
        let combined = p1c42_texts.join("");
        assert_eq!(combined, "SPECIAL RATE", "Item 12A must print text equivalent, not '1'");

        // Now test choice 2: International Tax Treaty
        draft.tax_relief_specification = "2".into();
        let map = draft.to_print_field_map();
        let html = bir_print::frozen_html::filled_document("2551q-2018", &map)
            .expect("filled document");
        let html = bir_app_api::static_html::staticize(&bir_app_api::print_sheet::prepare_html_for(
            "2551q-2018", &html, true,
        ));
        let doc = parse(&html);
        let page = &doc.sheets[0].pages[0];
        let treaty_field = page
            .fields
            .iter()
            .find(|f| f.text.contains("INTERNATIONAL TAX TREATY"));
        assert!(
            treaty_field.is_some(),
            "Item 12A must print 'INTERNATIONAL TAX TREATY', not '2'"
        );

        // Test overwide amount (Item 19 negative overpayment) spans union width
        draft.creditable_tax_withheld = 299_999_999_999.99;
        draft.total_tax_credits = 299_999_999_999.99;
        draft.tax_payable = -299_999_999_999.99;
        let map = draft.to_print_field_map();
        let html = bir_print::frozen_html::filled_document("2551q-2018", &map)
            .expect("filled document");
        let html = bir_app_api::static_html::staticize(&bir_app_api::print_sheet::prepare_html_for(
            "2551q-2018", &html, true,
        ));
        let doc = parse(&html);
        let page = &doc.sheets[0].pages[0];
        let item19 = page
            .fields
            .iter()
            .find(|f| f.text.contains("-299,999,999,999.99"))
            .expect("Item 19 overwide amount must be present in doc");
        assert_eq!(item19.align, 2, "overwide amount must be right-aligned");
        assert!(item19.w > 90.0, "overwide amount must span across both pesos and centavos: got {}", item19.w);

        // Test Rule 6 multi-line specify strip (Line 1 in cell, Line 2 and Line 3 on strip)
        draft.other_tax_credit = 500.0;
        draft.other_tax_credit_description = "WORDONE WORDTWO WORDTHREE WORDFOUR WORDFIVE WORDSIX".into();
        let map = draft.to_print_field_map();
        let html = bir_print::frozen_html::filled_document("2551q-2018", &map)
            .expect("filled document");
        let html = bir_app_api::static_html::staticize(&bir_app_api::print_sheet::prepare_html_for(
            "2551q-2018", &html, true,
        ));
        let doc = parse(&html);
        let page = &doc.sheets[0].pages[0];
        let specify_runs: Vec<&Text> = page
            .fields
            .iter()
            .filter(|f| f.text.contains("WORD"))
            .collect();
        assert!(specify_runs.len() >= 2, "Rule 6 specify must split across cell and strip: found {:?}", specify_runs.iter().map(|f| &f.text).collect::<Vec<_>>());
        for i in 1..specify_runs.len() {
            assert!(specify_runs[i].y > specify_runs[i - 1].y, "continuation lines must be placed below previous lines: {} vs {}", specify_runs[i].y, specify_runs[i - 1].y);
        }
    }

    /// The preview's hit boxes: a filled 2551Q parses its cells with their writer keys —
    /// the TIN's digit groups, the split Calendar/Fiscal charboxes (ticked or not), the money
    /// joins' peso and cent cells, Schedule 1's printed rows, and Item 17's specify box with
    /// the label cut out.
    #[test]
    fn parses_2551q_cells_with_writer_keys() {
        let profile: bir_core::TaxpayerProfile = serde_json::from_value(serde_json::json!({
            "full_name": "JUANA SANTOS",
            "tin": { "segment1": "000", "segment2": "123", "segment3": "453", "branch": "00000" },
            "rdo_code": "039",
            "line_of_business": "RETAIL",
            "registered_address": "QUEZON CITY",
            "zip_code": "1100",
            "phone": "09123456789",
            "email": "juana@example.com",
            "default_form_type": "2551Qv2018",
            "taxpayer_type": "Individual"
        })).expect("valid profile");
        let mut draft = bir_core::forms::form_2551q::Form2551QDraft::new_from_profile(&profile, 2026, 3);
        for row in draft.schedule_1.iter_mut() {
            row.taxable_amount = 1000.0;
            row.recompute();
        }
        draft.recompute(None);
        let map = draft.to_print_field_map();
        let html = bir_print::frozen_html::filled_document("2551q-2018", &map).expect("filled document");
        let html = bir_app_api::static_html::staticize(&bir_app_api::print_sheet::prepare_html_for(
            "2551q-2018", &html, true,
        ));
        let writers = bir_print::frozen_html::cell_writer_map("2551q-2018");
        assert!(!writers.is_empty(), "2551Q's writer-cells.json must map");
        let doc = parse_with_writers(&html, &writers);
        assert_eq!(doc.unread, None, "every word of a plain 2551Q is a caption or a field");
        let page1 = &doc.sheets[0].pages[0];
        let page2 = &doc.sheets[1].pages[0];
        let key_of = |page: &FormPage, id: &str| -> Option<String> {
            page.cells.iter().find(|c| c.id == id).map(|c| c.writer_key.clone())
        };

        // The TIN's four digit groups [3]-[3]-[3]-[5].
        assert_eq!(key_of(page1, "p1c20").as_deref(), Some("frm2551Qv2018:txtTIN1"));
        assert_eq!(key_of(page1, "p1c22").as_deref(), Some("frm2551Qv2018:txtTIN2"));
        assert_eq!(key_of(page1, "p1c24").as_deref(), Some("frm2551Qv2018:txtTIN3"));
        assert_eq!(key_of(page1, "p1c26").as_deref(), Some("frm2551Qv2018:txtBranchCode"));

        // Calendar vs Fiscal: both boxes, ticked or not.
        assert_eq!(key_of(page1, "p1c7").as_deref(), Some("frm2551Qv2018:forThe_1"));
        assert_eq!(key_of(page1, "p1c8").as_deref(), Some("frm2551Qv2018:forThe_2"));

        // Item 15's money join: the peso and the centavo cell share the one writer key.
        assert_eq!(key_of(page1, "p1c55").as_deref(), Some("frm2551Qv2018:txt15"));
        assert_eq!(key_of(page1, "p1c57").as_deref(), Some("frm2551Qv2018:txt15"));

        // Schedule 1's row 1 (printed cells).
        assert_eq!(key_of(page2, "p2c14").as_deref(), Some("derived:sched1_atc1"));
        assert_eq!(key_of(page2, "p2c15").as_deref(), Some("txtATCAmt1"));
        assert_eq!(key_of(page2, "p2c18").as_deref(), Some("derived:sched1_rate1"));
        assert_eq!(key_of(page2, "p2c20").as_deref(), Some("txtATCDue1"));

        // Item 17's specify box is cut out of its label cell (the label's words are not hit area).
        let specify = page1.cells.iter().find(|c| c.id == "p1c187").expect("p1c187 cell");
        assert_eq!(specify.writer_key, "frm2551Qv2018:txt17Specify");
        let cell = page1.cells.iter().find(|c| c.id == "p1c187").expect("p1c187");
        assert!(cell.x > 100.0 && cell.w < 400.0, "the specify hit box must be the input region, not the whole label line: {:?}", cell);

        // Every emitted box has a positive size.
        for sheet in &doc.sheets {
            for page in &sheet.pages {
                for c in &page.cells {
                    assert!(c.w > 0.0 && c.h > 0.0, "cell {} has no area", c.id);
                }
            }
        }
    }

    #[test]
    fn parses_svg_path_rules_in_rl_layer() {
        let html = r##"<!doctype html><html><head><style>
.sheet{width:595.28pt;height:841.89pt;padding:24pt 24pt}
.page{width:612pt;height:936pt}
.sheet>.page{transform:scale(0.8471);transform-origin:top left}
</style></head><body>
<div class="sheet"><div class="page">
<svg class="rl" viewBox="0 0 612 936">
  <path d="M29.28 140.64L34.32 138L29.28 135.6Z" fill="#000000" fill-rule="evenodd"/>
  <path d="M567.12 307.92C567.12 307.92 565.2 307.92 563.28 307.92Z" fill="#000000" stroke="#000000" stroke-width="0.72"/>
</svg>
</div></div></body></html>"##;
        let doc = parse(html);
        assert_eq!(doc.unread, None);
        let page = &doc.sheets[0].pages[0];
        assert_eq!(page.rules.len(), 2);
        assert!(!page.rules[0].image);
        assert_eq!(page.rules[0].path, "M29.28 140.64L34.32 138L29.28 135.6Z");
        assert_eq!(page.rules[0].fill, "#000000");
        assert_eq!(page.rules[0].fill_rule, "evenodd");
        assert_eq!(page.rules[0].stroke, "");
        assert_eq!(page.rules[0].stroke_width, 0.0);

        assert_eq!(page.rules[1].stroke, "#000000");
        assert!((page.rules[1].stroke_width - 0.72).abs() < 1e-6);
    }

    #[test]
    fn a_rule_outside_any_page_is_reported_unread() {
        let html = r##"<!doctype html><html><head><style>
.sheet{width:595.28pt;height:841.89pt;padding:24pt 24pt}
.page{width:612pt;height:936pt}
.sheet>.page{transform:scale(0.8471);transform-origin:top left}
</style></head><body>
<div class="sheet"><div class="page"></div></div>
<svg class="rl" viewBox="0 0 612 936">
  <rect x="10" y="20" width="30" height="40" fill="#000000"/>
  <path d="M0 0L10 10Z" fill="#000000"/>
</svg>
</body></html>"##;
        let doc = parse(html);
        assert!(doc.unread.is_some(), "a rule outside any page must mark the document unread");
        assert!(
            doc.sheets[0].pages[0].rules.is_empty(),
            "a rule outside any page must not be drawn on page 1"
        );
    }

    #[test]
    fn absolute_left_right_split_spans_do_not_overlap() {
        let html = r##"<!doctype html><html><head><style>
.sheet{width:595.28pt;height:841.89pt;padding:24pt 24pt}
.page{width:612pt;height:936pt}
.sheet>.page{transform:scale(0.8471);transform-origin:top left}
.c{position:absolute}
.fi{position:absolute;inset:0;font-family:Arimo,sans-serif;font-size:8pt;color:#000000}
</style></head><body>
<div class="sheet"><div class="page">
  <div class="c" id="p1c10" style="left:250pt;top:300pt;width:134pt;height:14pt">
    <span class="fi fs" style="position:absolute;top:0.75pt;bottom:0.75pt;left:1pt;right:26pt;text-align:right;padding-right:1pt">12,345,678</span>
    <span class="fi fs" style="position:absolute;top:0.75pt;bottom:0.75pt;left:108pt;right:1pt;text-align:left;padding-left:1pt">90</span>
  </div>
</div></div></body></html>"##;
        let doc = parse(html);
        assert_eq!(doc.unread, None);
        let fields = &doc.sheets[0].pages[0].fields;
        assert_eq!(fields.len(), 2);
        let peso = &fields[0];
        let cents = &fields[1];
        assert_eq!(peso.text, "12,345,678");
        assert_eq!(cents.text, "90");
        assert_eq!(peso.align, 2);
        assert_eq!(cents.align, 0);
        // Cell is 250..384 (width 134). Peso: left=1, right=26, padding-right=1 -> 251..357 (w=106).
        // Cents: left=108, right=1, padding-left=1 -> 359..383 (w=24).
        assert!((peso.x - 251.0).abs() < 0.01, "peso.x={}", peso.x);
        assert!((peso.w - 106.0).abs() < 0.01, "peso.w={}", peso.w);
        assert!((cents.x - 359.0).abs() < 0.01, "cents.x={}", cents.x);
        assert!((cents.w - 24.0).abs() < 0.01, "cents.w={}", cents.w);
        assert!(peso.x + peso.w < cents.x, "peso and cents boxes must not overlap");
        assert!((peso.h - 12.5).abs() < 0.01, "peso.h={} (14 - 0.75 - 0.75)", peso.h);
    }
    #[test]
    fn parses_cell_background_inset_border_and_slot_comb_tick() {
        let html = r#"<!doctype html><html><head><style id="preview-paper">
.sheet{width:595.28pt;height:840.89pt;padding-top:10pt}
.sheet>.page{transform:scale(1);margin:0}
</style></head><body>
<div class="sheet" data-preview-label="Page 1 of 1">
  <div class="page" style="width:612pt;height:936pt">
    <div id="p1c23" class="c f" data-cell-kind="field" style="left:30pt;top:246pt;width:33.9pt;height:18.96pt;background:#fff;box-shadow:inset 0 0 0 0.72pt #000">
      <div class="s" data-slot="0" style="left:0pt;top:0.75pt;width:11.3pt;height:17.46pt;background:linear-gradient(#000,#000) right bottom / 0.72pt 5.76pt no-repeat">
        <span class="fi fs" id="p1c23-s0">0</span>
      </div>
    </div>
    <div id="p1c24" class="c" data-cell-kind="shaded" style="left:63.9pt;top:246pt;width:12.57pt;height:18.96pt;background:#c0c0c0;box-shadow:inset 0 0 0 0.72pt #000"></div>
  </div>
</div>
</body></html>"#;
        let doc = parse(html);
        let rules = &doc.sheets[0].pages[0].rules;
        // p1c23: 1 white fill + 4 border edges + 1 slot comb tick = 6 rules
        // p1c24: 1 gray fill + 4 border edges = 5 rules -> total 11 rules
        assert_eq!(rules.len(), 11, "expected 11 cell/slot chrome rules, got {}", rules.len());
        assert_eq!(rules[0].fill, "#fff");
        assert!((rules[0].x - 30.0).abs() < 0.01);
        assert!((rules[0].w - 33.9).abs() < 0.01);
        // Comb tick at right bottom of slot 0: x = 30 + 11.3 - 0.72 = 40.58, y = 246 + 0.75 + 17.46 - 5.76 = 258.45
        let tick = &rules[5];
        assert_eq!(tick.fill, "#000");
        assert!((tick.x - 40.58).abs() < 0.01, "tick.x={}", tick.x);
        assert!((tick.y - 258.45).abs() < 0.01, "tick.y={}", tick.y);
        assert!((tick.w - 0.72).abs() < 0.01);
        assert!((tick.h - 5.76).abs() < 0.01);
        // Shaded spacer fill
        assert_eq!(rules[6].fill, "#c0c0c0");
        assert!((rules[6].x - 63.9).abs() < 0.01);
}
    #[test]
    fn parses_word_spacing_on_caption_and_field_runs() {
        let html = r#"<!doctype html><style>
            .sheet { width: 612pt; height: 936pt }
            .fi { font-family: "eBIRForms Arimo", Arimo, sans-serif; font-weight: 400 }
        </style>
        <div class="sheet" data-sheet="1">
          <div class="page page-1" style="width:612pt;height:936pt">
            <div class="t" id="p1t38" style="left:0;top:173.25pt;font-size:12pt;font-weight:700;letter-spacing:0.0575pt;word-spacing:7.7298pt;transform:translate(395.11pt,0.83pt) scaleX(0.820047);transform-origin:0 11pt">0 0</div>
            <div class="t" id="p1t39" style="left:0;top:173.25pt;font-size:12pt;font-weight:700;transform:translate(424.51pt,0.83pt);transform-origin:0 11pt">0</div>
          </div>
        </div>"#;
        let doc = parse(html);
        let texts = &doc.sheets[0].pages[0].texts;
        assert_eq!(texts.len(), 2);
        assert!((texts[0].word_spacing - 7.7298).abs() < 1e-4, "got {}", texts[0].word_spacing);
        assert!((texts[0].letter_spacing - 0.0575).abs() < 1e-4, "got {}", texts[0].letter_spacing);
        assert_eq!(texts[1].word_spacing, 0.0);
}
    #[test]
    fn parses_field_line_height_and_wrap() {
        let html = r#"<!doctype html><html><head><style>
.fi{font-family:"eBIRForms Arimo",Arial,sans-serif;font-size:9pt;color:#000}
.fh14{font-size:10pt;line-height:11pt}
</style></head><body><div class="sheet" style="width:595.28pt;height:841.89pt"><div class="page" style="width:612pt;height:936pt">
<div id="p1c17" class="c f" style="left:420.96pt;top:188.64pt;width:167.04pt;height:19.44pt"><span class="fi fh14 fs" id="p1c17-i" style="inset:0.24pt;font-size:9pt;line-height:1.04">SPECIAL ECONOMIC ZONE&#10;ENTERPRISE</span></div>
<div id="p1c18" class="c f" style="left:10pt;top:10pt;width:100pt;height:20pt"><span class="fi fh14 fs" id="p1c18-i" style="inset:0pt;white-space:pre-wrap">WRAPPED VALUE</span></div>
</div></div></body></html>"#;
        let doc = parse(html);
        let fields = &doc.sheets[0].pages[0].fields;
        assert_eq!(fields[0].text, "SPECIAL ECONOMIC ZONE\nENTERPRISE");
        assert!((fields[0].line_height - 9.0 * 1.04).abs() < 1e-4, "got {}", fields[0].line_height);
        assert!(!fields[0].wrap);
        assert_eq!(fields[1].text, "WRAPPED VALUE");
        assert!((fields[1].line_height - 11.0).abs() < 1e-4, "got {}", fields[1].line_height);
        assert!(fields[1].wrap);
}

    #[test]
    fn parses_2550m_whole_with_filled_values() {
        let mut fields = std::collections::BTreeMap::new();
        fields.insert("frm2550m:txtSheets".to_owned(), "4".to_owned());
        fields.insert("frm2550m:txtTax12A".to_owned(), "1234567.89".to_owned());
        fields.insert("frm2550m:txtTax14".to_owned(), "234567.89".to_owned());
        let raw = bir_print::frozen_html::filled_document("2550m-2007", &fields)
            .expect("filled 2550m-2007 document");
        let html = bir_app_api::static_html::staticize(
            &bir_app_api::print_sheet::prepare_html_for("2550m-2007", &raw, true),
        );
        let writers = bir_print::frozen_html::cell_writer_map("2550m-2007");
        let doc = parse_with_writers(&html, &writers);
        assert_eq!(doc.unread, None, "2550M must have no unread words");
        assert_eq!(doc.sheets.len(), 2, "2550M has two printed pages");
        assert!(doc.sheets.iter().all(|s| !s.flow), "2550M must have no flow sheets");
    }

    #[test]
    fn non_self_closing_svg_rules_match_self_closing_and_keep_stack_balanced() {
        let self_closing = r##"<!doctype html><html><head><style>
.fi{font-family:"eBIRForms Arimo",Arial,sans-serif;font-size:9pt;color:#000}
</style></head><body><div class="sheet" style="width:595.28pt;height:841.89pt"><div class="page" style="width:612pt;height:936pt">
<svg class="rl" viewBox="0 0 612 936"><g><rect x="10" y="20" width="100" height="1.5" fill="#000000"/><rect x="10" y="40" width="50" height="2" fill="#cccccc"/><image x="20" y="5" width="30" height="30" href="data:image/png;base64,AA=="/></g></svg>
<div id="p1c1" class="c f" style="left:10pt;top:60pt;width:80pt;height:12pt"><span class="fi fh14 fs" id="p1c1-i" style="inset:0pt">AFTER</span></div>
<div id="p1c2" class="c f" style="left:10pt;top:80pt;width:80pt;height:12pt"><svg viewBox="0 0 80 12"><rect x="0" y="10" width="80" height="1" fill="#000000"/></svg><span class="fi fh14 fs" id="p1c2-i" style="inset:0pt">SAME CELL</span></div>
</div></div></body></html>"##;
        let explicit_close = r##"<!doctype html><html><head><style>
.fi{font-family:"eBIRForms Arimo",Arial,sans-serif;font-size:9pt;color:#000}
</style></head><body><div class="sheet" style="width:595.28pt;height:841.89pt"><div class="page" style="width:612pt;height:936pt">
<svg class="rl" viewBox="0 0 612 936"><g><rect x="10" y="20" width="100" height="1.5" fill="#000000"></rect><rect x="10" y="40" width="50" height="2" fill="#cccccc"></rect><image x="20" y="5" width="30" height="30" href="data:image/png;base64,AA=="></image></g></svg>
<div id="p1c1" class="c f" style="left:10pt;top:60pt;width:80pt;height:12pt"><span class="fi fh14 fs" id="p1c1-i" style="inset:0pt">AFTER</span></div>
<div id="p1c2" class="c f" style="left:10pt;top:80pt;width:80pt;height:12pt"><svg viewBox="0 0 80 12"><rect x="0" y="10" width="80" height="1" fill="#000000"></rect></svg><span class="fi fh14 fs" id="p1c2-i" style="inset:0pt">SAME CELL</span></div>
</div></div></body></html>"##;
        let a = parse(self_closing);
        let b = parse(explicit_close);
        assert_eq!(a.unread, None);
        assert_eq!(b.unread, None);
        assert_eq!(a.sheets.len(), 1);
        assert_eq!(b.sheets.len(), 1);
        assert_eq!(b.sheets[0].pages.len(), 1);
        let pa = &a.sheets[0].pages[0];
        let pb = &b.sheets[0].pages[0];
        assert_eq!(pa.rules.len(), 4);
        assert_eq!(pb.rules.len(), 4);
        for (ra, rb) in pa.rules.iter().zip(pb.rules.iter()) {
            assert_eq!(ra.image, rb.image);
            assert_eq!((ra.x, ra.y, ra.w, ra.h), (rb.x, rb.y, rb.w, rb.h));
            assert_eq!(ra.fill, rb.fill);
        }
        assert_eq!(pa.fields.len(), 2);
        assert_eq!(pb.fields.len(), 2);
        assert_eq!(pb.fields[0].id, "p1c1-i");
        assert_eq!(pb.fields[0].text, "AFTER");
        assert_eq!(pb.fields[1].id, "p1c2-i");
        assert_eq!(pb.fields[1].text, "SAME CELL");
        assert_eq!(
            (pb.fields[1].x, pb.fields[1].y, pb.fields[1].w, pb.fields[1].h),
            (10.0, 80.0, 80.0, 12.0),
            "field after <rect></rect> inside the same cell must inherit that cell's box on page 0"
        );
        assert_eq!(pb.cells.len(), 2);
        assert_eq!(pb.cells[1].id, "p1c2");
        assert_eq!(
            (pb.cells[1].x, pb.cells[1].y, pb.cells[1].w, pb.cells[1].h),
            (pa.cells[1].x, pa.cells[1].y, pa.cells[1].w, pa.cells[1].h)
        );
    }
}
