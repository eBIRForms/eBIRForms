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

#![allow(
    clippy::collapsible_if,
    clippy::needless_lifetimes,
    clippy::unnecessary_unwrap
)]

use std::collections::BTreeMap;

// ------------------------------------------------------------------------------------------------ the model

/// The parsed document: one [`Sheet`] per `.sheet` (one printed page of paper).
#[derive(Debug, Default, Clone, PartialEq)]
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
#[derive(Debug, Clone, PartialEq)]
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
#[derive(Debug, Clone, PartialEq)]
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
#[derive(Debug, Clone, PartialEq)]
pub struct CellBox {
    pub id: String,
    pub writer_key: String,
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

/// One `<rect>`, `<path>`, or `<image>` of the `.rl` svg layer.
#[derive(Debug, Clone, PartialEq)]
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
#[derive(Debug, Clone, PartialEq)]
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
    /// Whether the frozen HTML marked the family unresolved and relied on
    /// browser font fallback (`data-unresolved="true"`), or the text carries a
    /// glyph outside the nominal embedded face.
    pub font_fallback: bool,
}

// ------------------------------------------------------------------------------------------------ small parsers

fn parse_css_number(value: &str) -> f64 {
    value.trim().parse().unwrap_or_else(|_| {
        panic!("invalid CSS number {value:?}");
    })
}

/// `237.17pt`, `8.04`, `-114.11pt` -> points. Unitless values are already
/// points in the frozen sheets; `px` converts at the CSS 96 px/in grid. Units
/// whose meaning depends on context (`em`, `%`, keywords) are rejected rather
/// than silently read as zero or points.
pub(crate) fn pt(value: &str) -> f64 {
    let value = value.trim();
    if let Some(number) = value.strip_suffix("pt") {
        return parse_css_number(number);
    }
    if let Some(number) = value.strip_suffix("px") {
        return parse_css_number(number) * 0.75;
    }
    if value.contains('%')
        || value
            .chars()
            .any(|c| c.is_ascii_alphabetic() && !matches!(c, 'e' | 'E'))
    {
        panic!("unsupported CSS unit in {value:?}");
    }
    parse_css_number(value)
}

fn line_height_number(value: &str) -> f64 {
    let end = value
        .find(|c: char| {
            !(c.is_ascii_digit() || c == '.' || c == '-' || c == '+' || c == 'e' || c == 'E')
        })
        .unwrap_or(value.len());
    parse_css_number(&value[..end])
}

/// Resolve a CSS `line-height` declaration against `size` (pt).
/// Unitless numbers (e.g. `1.04`) multiply `size`; `pt`/`px`/`em`/`%` convert
/// to points; `"normal"` or non-positive values return `0.0`.
pub(crate) fn parse_line_height(value: &str, size: f64) -> f64 {
    let v = value.trim();
    if v.is_empty() || v.eq_ignore_ascii_case("normal") {
        return 0.0;
    }
    let n = line_height_number(v);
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
    } else if v
        .chars()
        .any(|c| c.is_ascii_alphabetic() && !matches!(c, 'e' | 'E'))
    {
        panic!("unsupported CSS line-height unit in {value:?}");
    } else {
        n * size
    }
}

/// Whether a CSS `white-space` value wraps lines by box width.
pub(crate) fn white_space_wraps(value: Option<&str>) -> bool {
    matches!(
        value.map(str::trim),
        Some("normal" | "pre-wrap" | "pre-line" | "break-spaces")
    )
}

/// `a="1" b='2' c=3` -> [("a","1"),("b","2"),("c","3")], entities decoded.
pub(crate) fn attrs(tag: &str) -> Vec<(String, String)> {
    let bytes = tag.as_bytes();
    let mut out = Vec::new();
    let mut i = 1; // past '<'
    while i < bytes.len() && !bytes[i].is_ascii_whitespace() && bytes[i] != b'>' && bytes[i] != b'/'
    {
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
        while i < bytes.len()
            && bytes[i] != b'='
            && !bytes[i].is_ascii_whitespace()
            && bytes[i] != b'>'
        {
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

pub(crate) fn attr<'a>(attrs: &'a [(String, String)], name: &str) -> Option<&'a str> {
    attrs
        .iter()
        .find(|(n, _)| n == name)
        .map(|(_, v)| v.as_str())
}

/// `prop:value;prop2:value2` -> map (last wins).
pub(crate) fn decls(style: &str) -> BTreeMap<String, String> {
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
                .or_else(|| {
                    entity
                        .strip_prefix('#')
                        .and_then(|dec| dec.parse::<u32>().ok())
                })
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
        let Some(close) = rest[open..].find(')') else {
            break;
        };
        let args = &rest[open + 1..open + close];
        let nums: Vec<f64> = args
            .split(|c: char| c == ',' || c.is_ascii_whitespace())
            .filter_map(|p| {
                let p = p.trim();
                if p.is_empty() { None } else { Some(pt(p)) }
            })
            .collect();
        let f = match name.as_str() {
            "translate" | "translate3d" => [
                1.0,
                0.0,
                0.0,
                1.0,
                nums.first().copied().unwrap_or(0.0),
                nums.get(1).copied().unwrap_or(0.0),
            ],
            "translatex" => [
                1.0,
                0.0,
                0.0,
                1.0,
                nums.first().copied().unwrap_or(0.0),
                0.0,
            ],
            "translatey" => [
                1.0,
                0.0,
                0.0,
                1.0,
                0.0,
                nums.first().copied().unwrap_or(0.0),
            ],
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
pub(crate) fn parse_box(value: &str) -> [f64; 4] {
    let nums: Vec<f64> = value.split_whitespace().map(pt).collect();
    match nums.len() {
        0 => [0.0; 4],
        1 => [nums[0]; 4],
        2 => [nums[0], nums[1], nums[0], nums[1]],
        3 => [nums[0], nums[1], nums[2], nums[1]],
        _ => [nums[0], nums[1], nums[2], nums[3]],
    }
}

/// CSS padding as `[top, right, bottom, left]`, with the shorthand applied
/// before any explicit side. The box a value is aligned in is the content box,
/// so consumers subtract these insets from the element's inset box.
pub(crate) fn padding_box(style: &BTreeMap<String, String>) -> [f64; 4] {
    let all = style
        .get("padding")
        .map(|value| parse_box(value))
        .unwrap_or([0.0; 4]);
    let side =
        |name: &str, index: usize| style.get(name).map(|value| pt(value)).unwrap_or(all[index]);
    [
        side("padding-top", 0),
        side("padding-right", 1),
        side("padding-bottom", 2),
        side("padding-left", 3),
    ]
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
pub(crate) fn resolve_family(list: &str) -> String {
    for part in list.split(',') {
        let name = part.trim().trim_matches('"').trim_matches('\'');
        if name.is_empty()
            || matches!(
                name,
                "sans-serif" | "serif" | "monospace" | "Arial" | "Helvetica"
            )
        {
            continue;
        }
        if let Some(rest) = name.strip_prefix("eBIRForms ") {
            return rest.to_owned();
        }
        return name.to_owned();
    }
    "Arimo".to_owned()
}

pub(crate) fn font_weight(value: Option<&str>) -> u16 {
    match value.map(|v| v.trim().to_ascii_lowercase()).as_deref() {
        Some("bold") => 700,
        Some("normal") | None => 400,
        Some(other) => other.parse::<u16>().unwrap_or(400),
    }
}

// ------------------------------------------------------------------------------------------------ the stylesheet

/// What the `<style>` blocks say that the markup alone does not.
#[derive(Default)]
pub(crate) struct SheetCss {
    /// `.fhN` -> (font-size, line-height, letter-spacing).
    pub(crate) font_classes: BTreeMap<u32, (f64, f64, f64)>,
    /// `.fi` base declarations (font, word-spacing, color).
    pub(crate) field_base: BTreeMap<String, String>,
    /// `#id` -> transform override (a print-overrides rule, `!important`).
    pub(crate) overrides: BTreeMap<String, String>,
    /// `.sheet` declarations (width, height, padding).
    pub(crate) sheet: BTreeMap<String, String>,
    /// `.sheet>.page` declarations: the page's fit, read by `PageFit`.
    pub(crate) page_fit: BTreeMap<String, String>,
    /// `.fi.fs[data-overflow-of]` inset, when the sheet writes one.
    pub(crate) overflow_inset: Option<[f64; 4]>,
}

/// Parse `selector { decls }` rules out of the document's `<style>` blocks.
/// `@`-rules (`@media`, `@font-face`, `@page`) are skipped whole: the media
/// variants restyle for screen or print and must not leak into the drawing.
pub(crate) fn sheet_css(html: &str) -> SheetCss {
    let mut css = SheetCss::default();
    let mut rest = html;
    while let Some(at) = rest.find("<style") {
        let Some(end_open) = rest[at..].find('>') else {
            break;
        };
        let body_start = at + end_open + 1;
        let Some(end) = rest[body_start..].find("</style>") else {
            break;
        };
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
            let Some(close) = clean[pos + open..].find('}') else {
                break;
            };
            let body = &clean[pos + open + 1..pos + open + close];
            pos += open + close + 1;
            let decls = decls(body);
            if let Some(n) = selector
                .strip_prefix(".fh")
                .and_then(|s| s.trim().split(|c: char| !c.is_ascii_digit()).next())
                .and_then(|n| n.parse::<u32>().ok())
            {
                let get = |k: &str| decls.get(k).map(|v| pt(v)).unwrap_or(0.0);
                css.font_classes.insert(
                    n,
                    (get("font-size"), get("line-height"), get("letter-spacing")),
                );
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
            transform: rule
                .get("transform")
                .map(|v| parse_transform(v))
                .unwrap_or(IDENTITY),
            origin: rule
                .get("transform-origin")
                .cloned()
                .unwrap_or_else(|| "0 0".to_owned()),
            margin: rule.get("margin").map(|v| parse_box(v)).unwrap_or([0.0; 4]),
        }
    }

    /// The margins `[top, right, bottom, left]` of a `page_w` x `page_h` page
    /// in the block flow of paper `sheet_w` wide. The zoom form's are the ones
    /// the transform form writes out for the same scale, so the rest of the
    /// layout is one path.
    fn margin(&self, page_w: f64, page_h: f64, sheet_w: f64) -> [f64; 4] {
        match self {
            PageFit::Transform { margin, .. } => [
                margin[0],
                margin[1],
                margin[2],
                crate::ops::snap_device_px(margin[3]),
            ],
            PageFit::Zoom(zoom) => [
                0.0,
                0.0,
                -(1.0 - zoom) * page_h,
                crate::ops::snap_device_px(((sheet_w - page_w * zoom) / 2.0).max(0.0)),
            ],
        }
    }

    /// The page's transform, and its origin in points from the page's top-left.
    fn transform(&self, page_w: f64, page_h: f64) -> (Affine, [f64; 2]) {
        match self {
            // The page's own size resolves `transform-origin` percentages.
            PageFit::Transform {
                transform, origin, ..
            } => (*transform, parse_origin(origin, page_w, page_h)),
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
    pub(crate) sheet: usize,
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
    /// `data-unresolved="true"`: the frozen HTML used browser font fallback.
    font_fallback: bool,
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
            font_fallback: false,
            band_box: None,
        }
    }
}

/// Elements that never have a close tag (defensive; the sheets have none).
fn is_void(name: &str) -> bool {
    matches!(
        name,
        "area"
            | "base"
            | "br"
            | "col"
            | "embed"
            | "hr"
            | "img"
            | "input"
            | "link"
            | "meta"
            | "param"
            | "source"
            | "track"
            | "wbr"
    )
}

/// The innermost open caption or field (text goes to it even through inline tags).
fn capture_of(stack: &[Frame]) -> Option<usize> {
    stack
        .iter()
        .rposition(|f| matches!(f.kind, Kind::Caption | Kind::Field))
}

/// The nearest cell or slot: the containing block a `.t`/`.fi.fs` resolves in.
fn anchor_of(stack: &[Frame]) -> Option<usize> {
    stack
        .iter()
        .rposition(|f| matches!(f.kind, Kind::Cell | Kind::Slot))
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
    stack
        .iter()
        .rev()
        .find(|f| f.kind == Kind::Sheet)
        .map(|f| f.sheet)
        .unwrap_or(0)
}

fn current_page(stack: &[Frame]) -> usize {
    stack
        .iter()
        .rev()
        .find(|f| f.kind == Kind::Page)
        .map(|f| f.page)
        .unwrap_or(0)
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
fn painting_page<'a>(
    doc: &'a mut SheetDoc,
    frame: &Frame,
    stack: &[Frame],
) -> Option<&'a mut FormPage> {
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
    let sheet_w = css
        .sheet
        .get("width")
        .map(|v| pt(v))
        .filter(|v| *v > 0.0)
        .unwrap_or(595.28);
    let sheet_h = css
        .sheet
        .get("height")
        .map(|v| pt(v))
        .filter(|v| *v > 0.0)
        .unwrap_or(840.89);
    let pad_top =
        crate::ops::snap_device_px(css.sheet.get("padding-top").map(|v| pt(v)).unwrap_or(0.0));
    let fit = PageFit::from_rule(&css.page_fit);

    let mut at = 0usize;
    while at < body.len() {
        let Some(found) = body[at..].find('<') else {
            break;
        };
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
        let Some(gt) = body[open..].find('>') else {
            break;
        };
        let tag_end = open + gt;
        let tag = &body[open..=tag_end];
        at = tag_end + 1;
        let closing = tag.starts_with("</");
        let list = if closing { Vec::new() } else { attrs(tag) };
        let name_end = tag[1..]
            .find(|c: char| c.is_ascii_whitespace() || c == '>' || c == '/')
            .map(|i| i + 1)
            .unwrap_or(tag.len());
        let name = tag[1..name_end].to_ascii_lowercase();

        if closing {
            let Some(frame) = stack.pop() else {
                continue;
            };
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
                stack.push(Frame::blank(
                    Kind::Svg,
                    current_sheet(&stack),
                    current_page(&stack),
                ));
            }
            "rect" | "path" | "image" => {
                emit_rule(&mut doc, &stack, name == "image", &list);
                if !tag.ends_with("/>") {
                    stack.push(Frame::blank(
                        Kind::Other,
                        current_sheet(&stack),
                        current_page(&stack),
                    ));
                }
            }
            "div" => open_div(&mut doc, &mut stack, &list, sheet_w, sheet_h, pad_top, &fit),
            "span" => open_span(&mut stack, &list),
            _ => {
                if !is_void(&name) && !tag.ends_with("/>") {
                    stack.push(Frame::blank(
                        Kind::Other,
                        current_sheet(&stack),
                        current_page(&stack),
                    ));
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
    let classes: Vec<String> = attr(list, "class")
        .unwrap_or("")
        .split_whitespace()
        .map(str::to_owned)
        .collect();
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
        font_fallback: attr(list, "data-unresolved").is_some_and(|v| v == "true"),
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
        f.bw = f
            .style
            .get("width")
            .map(|v| pt(v))
            .filter(|v| *v > 0.0)
            .unwrap_or(612.0);
        f.bh = f
            .style
            .get("height")
            .map(|v| pt(v))
            .filter(|v| *v > 0.0)
            .unwrap_or(936.0);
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
                sheet.pages.push(FormPage {
                    transform: IDENTITY,
                    rules: Vec::new(),
                    texts: Vec::new(),
                    fields: Vec::new(),
                    cells: Vec::new(),
                });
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
        if let Some(form) = doc
            .sheets
            .get_mut(sheet)
            .and_then(|s| s.pages.get_mut(page))
        {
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
            && let Some(form) = doc
                .sheets
                .get_mut(sheet)
                .and_then(|s| s.pages.get_mut(page))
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
        stroke: String::new(),
        stroke_width: 0.0,
        fill_rule: String::new(),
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
    let classes: Vec<String> = attr(list, "class")
        .unwrap_or("")
        .split_whitespace()
        .map(str::to_owned)
        .collect();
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
    let sheet = stack
        .iter()
        .rev()
        .find(|f| f.kind == Kind::Sheet)
        .map(|f| f.sheet);
    let page = stack
        .iter()
        .rev()
        .find(|f| f.kind == Kind::Page)
        .map(|f| f.page);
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
        href: attr(list, "href")
            .or_else(|| attr(list, "xlink:href"))
            .unwrap_or("")
            .to_owned(),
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
    let bottom = [
        (0.0, 0.0),
        (frame.bw, 0.0),
        (0.0, frame.bh),
        (frame.bw, frame.bh),
    ]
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
    let size = style
        .get("font-size")
        .map(|v| pt(v))
        .filter(|v| *v > 0.0)
        .unwrap_or(10.0);
    let line_height = style
        .get("line-height")
        .map(|v| pt(v))
        .filter(|v| *v > 0.0)
        .unwrap_or(size * 2355.0 / 2048.0);
    let family = resolve_family(style.get("font-family").map(String::as_str).unwrap_or(""));
    let weight = font_weight(style.get("font-weight").map(String::as_str));
    let italic = style
        .get("font-style")
        .is_some_and(|v| v.as_str() == "italic" || v.as_str() == "oblique");
    let color = style
        .get("color")
        .cloned()
        .unwrap_or_else(|| "#000000".to_owned());
    // A `#id` print-override transform replaces the inline one; the origin
    // stays the inline `transform-origin` (usually `0 Npt`).
    let inline = style
        .get("transform")
        .map(|v| parse_transform(v))
        .unwrap_or(IDENTITY);
    let transform = css
        .overrides
        .get(&frame.id)
        .map(|v| parse_transform(v))
        .unwrap_or(inline);
    let origin = style
        .get("transform-origin")
        .map(|v| parse_origin(v, 0.0, line_height))
        .unwrap_or([0.0, line_height / 2.0]);
    // The run sits at its own left/top, plus any positioned ancestor's offset
    // (a `.t` inside a cell would be cell-relative; the sheets keep them in
    // `.layer-text`, so this is normally the page origin).
    let (ax, ay) = anchor_of(stack)
        .map(|i| {
            let (bx, by, _, _) = box_of(stack, i);
            (bx, by)
        })
        .unwrap_or((0.0, 0.0));
    let x = ax + style.get("left").map(|v| pt(v)).unwrap_or(0.0);
    let y = ay + style.get("top").map(|v| pt(v)).unwrap_or(0.0);
    let letter_spacing = style.get("letter-spacing").map(|v| pt(v)).unwrap_or(0.0);
    let word_spacing = style.get("word-spacing").map(|v| pt(v)).unwrap_or(0.0);
    let font_fallback = frame.font_fallback || text.contains('●');
    let Some(form) = painting_page(doc, &frame, stack) else {
        return unplaced(doc, stack, &text);
    };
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
        font_fallback,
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
    let Some(anchor) = anchor_of(stack) else {
        return unplaced(doc, stack, &text);
    };
    let (mut bx, mut by, mut bw, mut bh) = box_of(stack, anchor);
    let has_explicit_w = frame.style.get("width").is_some_and(|v| !v.contains('%'));
    let has_explicit_h = frame.style.get("height").is_some_and(|v| !v.contains('%'));
    if has_explicit_w {
        if let Some(w) = frame.style.get("width").map(|v| pt(v)).filter(|v| *v > 0.0) {
            bw = w;
        }
    }
    if has_explicit_h {
        if let Some(h) = frame
            .style
            .get("height")
            .map(|v| pt(v))
            .filter(|v| *v > 0.0)
        {
            bh = h;
        }
    }
    let inset = if frame.overflow && !has_explicit_w {
        css.overflow_inset.unwrap_or([0.75, 1.0, 0.75, 1.0])
    } else {
        frame
            .style
            .get("inset")
            .map(|v| parse_box(v))
            .unwrap_or([0.0; 4])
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
    // Padding shrinks the content box the flex layout centres in, for every
    // alignment and for overflow presentations exactly as for ordinary fields.
    let [pad_t, pad_r, pad_b, pad_l] = padding_box(&frame.style);
    let (cx, cy, cw, ch) = (
        bx + pad_l,
        by + pad_t,
        (bw - pad_l - pad_r).max(0.0),
        (bh - pad_t - pad_b).max(0.0),
    );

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
        .or_else(|| {
            css.field_base
                .get("font-size")
                .map(|v| pt(v))
                .filter(|v| *v > 0.0)
        })
        .unwrap_or(8.0);
    let family = frame
        .style
        .get("font-family")
        .map(|v| resolve_family(v))
        .or_else(|| css.field_base.get("font-family").map(|v| resolve_family(v)))
        .unwrap_or_else(|| "Arimo".to_owned());
    let weight = font_weight(
        frame
            .style
            .get("font-weight")
            .map(String::as_str)
            .or(css.field_base.get("font-weight").map(String::as_str)),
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
    let word_spacing = frame
        .style
        .get("word-spacing")
        .map(|v| pt(v))
        .unwrap_or(0.0);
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
    let inline = frame
        .style
        .get("transform")
        .map(|v| parse_transform(v))
        .unwrap_or(IDENTITY);
    let transform = css
        .overrides
        .get(&frame.id)
        .map(|v| parse_transform(v))
        .unwrap_or(inline);
    let origin = frame
        .style
        .get("transform-origin")
        .map(|v| parse_origin(v, cw, ch))
        .unwrap_or([cw / 2.0, ch / 2.0]);
    let Some(form) = painting_page(doc, &frame, stack) else {
        return unplaced(doc, stack, &text);
    };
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
        font_fallback: frame.font_fallback,
    });
}
