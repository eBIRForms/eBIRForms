//! The native PDF painter: `PageOps` as a PDF with krilla.
//!
//! Real selectable text (one glyph run per text op, TrueType subsets embedded
//! by krilla), the sheet rules as vector paths and the embedded data-URL
//! images drawn into their boxes. Text layout follows the canvas semantics the
//! print preview uses: true CSS letter-spacing and word-spacing folded into
//! the glyph advances, field runs clipped to their content box, captions
//! unclipped.
//!
//! Fonts come from the vendored files in `crates/bir-sheet/fonts/` (the single
//! source for canvas, PDF and raster output, OFL 1.1) and are embedded with
//! `include_bytes!`, so the painter needs no filesystem.

use std::collections::HashMap;
use std::ops::Range;
use std::sync::Arc;

use krilla::Document;
use krilla::color::rgb;
use krilla::geom::{PathBuilder, Point, Size, Transform};
use krilla::num::NormalizedF32;
use krilla::page::PageSettings;
use krilla::paint::{Fill, FillRule, Stroke};
use krilla::text::{Font, GlyphId};
use skrifa::MetadataProvider as _;

use crate::TextAlign;
use crate::ops::{Op, PageOps};

const ARIMO_NORMAL: &[u8] = include_bytes!("../fonts/arimo-latin-wght-normal.ttf");
const ARIMO_ITALIC: &[u8] = include_bytes!("../fonts/arimo-latin-wght-italic.ttf");
const TINOS_400: &[u8] = include_bytes!("../fonts/tinos-latin-400-normal.ttf");
const TINOS_700: &[u8] = include_bytes!("../fonts/tinos-latin-700-normal.ttf");

#[derive(Debug, thiserror::Error)]
pub enum PdfError {
    #[error("krilla: {0:?}")]
    Krilla(krilla::error::KrillaError),
    #[error("a page reports a non-positive size")]
    PageSize,
}

/// A typeface key: the sheet families are Arimo and Tinos, weights on the
/// variable `wght` axis for Arimo and 400/700 static for Tinos.
#[derive(Clone, PartialEq, Eq, Hash)]
struct Face {
    family: String,
    weight: u16,
    italic: bool,
}

/// One loaded face: the krilla font (embedded and subset by krilla) and the
/// skrifa metrics source.
struct LoadedFont {
    krilla: Font,
    units_per_em: f32,
    font_ref_data: Arc<Vec<u8>>,
    /// User-space variation coordinates (the wght axis for Arimo).
    coords: Vec<(skrifa::Tag, f32)>,
}

/// The face cache. `Fonts::default()` is the ready painter state.
#[derive(Default)]
pub struct Fonts {
    faces: HashMap<Face, LoadedFont>,
}

impl Fonts {
    fn bytes_for(face: &Face) -> (&'static [u8], bool) {
        let arimo = face.family.eq_ignore_ascii_case("arimo");
        let bold = face.weight >= 600;
        match (arimo, face.italic, bold) {
            (true, false, _) => (ARIMO_NORMAL, true),
            (true, true, _) => (ARIMO_ITALIC, true),
            (false, _, false) => (TINOS_400, false),
            (false, _, true) => (TINOS_700, false),
        }
    }

    fn load(&mut self, face: &Face) -> Option<&LoadedFont> {
        if !self.faces.contains_key(face) {
            let (bytes, variable) = Self::bytes_for(face);
            let data: Vec<u8> = bytes.to_vec();
            let coords: Vec<(skrifa::Tag, f32)> = if variable {
                vec![(skrifa::Tag::new(b"wght"), face.weight as f32)]
            } else {
                Vec::new()
            };
            let krilla_coords: Vec<(krilla::text::Tag, f32)> = coords
                .iter()
                .map(|(_, v)| (krilla::text::Tag::new(b"wght"), *v))
                .collect();
            let font = if krilla_coords.is_empty() {
                Font::new(data.clone().into(), 0)
            } else {
                Font::new_variable(data.clone().into(), 0, &krilla_coords)
            }?;
            let font_ref = skrifa::FontRef::from_index(&data, 0).ok()?;
            let metrics = skrifa::metrics::Metrics::new(
                &font_ref,
                skrifa::instance::Size::unscaled(),
                skrifa::instance::LocationRef::default(),
            );
            self.faces.insert(
                face.clone(),
                LoadedFont {
                    krilla: font,
                    units_per_em: metrics.units_per_em as f32,
                    font_ref_data: Arc::new(data),
                    coords,
                },
            );
        }
        self.faces.get(face)
    }
}

/// skrifa metrics for one face: glyph id and advance of one char, in points at `size`.
struct Measure<'a> {
    font_ref: skrifa::FontRef<'a>,
    glyph_metrics: skrifa::metrics::GlyphMetrics<'a>,
    upem: f32,
    size: f32,
    /// Distance in points from a field line's centre position to the alphabetic
    /// baseline PDF text needs (canvas `textBaseline = "middle"` semantics).
    middle_baseline_offset: f32,
}

impl<'a> Measure<'a> {
    fn new(loaded: &'a LoadedFont, size: f32) -> Option<Self> {
        let font_ref = skrifa::FontRef::from_index(loaded.font_ref_data.as_slice(), 0).ok()?;
        // The face's variation location in normalized space, so bold widths are
        // the variable font's true bold widths. Faces are bounded (two families,
        // two weights, two styles), so the leaked location per measure is small;
        // the raster painter shares this module and should intern them per face
        // when it lands.
        let location: &'static skrifa::instance::Location = Box::leak(Box::new(
            font_ref.axes().location(loaded.coords.iter().copied()),
        ));
        let glyph_metrics = font_ref.glyph_metrics(skrifa::instance::Size::unscaled(), location);
        let font_metrics =
            skrifa::metrics::Metrics::new(&font_ref, skrifa::instance::Size::new(size), location);
        Some(Measure {
            font_ref,
            glyph_metrics,
            upem: loaded.units_per_em,
            size,
            middle_baseline_offset: (font_metrics.ascent + font_metrics.descent) / 2.0,
        })
    }

    fn glyph(&self, ch: char) -> Option<skrifa::GlyphId> {
        self.font_ref.charmap().map(ch)
    }

    /// The advance of one glyph in points, before spacing.
    fn advance(&self, glyph: skrifa::GlyphId) -> f32 {
        self.glyph_metrics.advance_width(glyph).unwrap_or(0.0) * self.size / self.upem
    }

    /// The width of `text` in points (no spacing).
    fn width(&self, text: &str) -> f32 {
        text.chars()
            .filter_map(|ch| self.glyph(ch).map(|g| self.advance(g)))
            .sum()
    }
}

/// One positioned glyph for krilla.
struct SheetGlyph {
    id: u32,
    range: Range<usize>,
    x_advance: f32,
}

impl krilla::text::Glyph for SheetGlyph {
    fn glyph_id(&self) -> GlyphId {
        GlyphId::new(self.id)
    }
    fn text_range(&self) -> Range<usize> {
        self.range.clone()
    }
    fn x_advance(&self, size: f32) -> f32 {
        self.x_advance * size
    }
    fn x_offset(&self, size: f32) -> f32 {
        let _ = size;
        0.0
    }
    fn y_offset(&self, size: f32) -> f32 {
        let _ = size;
        0.0
    }
    fn y_advance(&self, size: f32) -> f32 {
        let _ = size;
        0.0
    }
    fn location(&self) -> Option<krilla::surface::Location> {
        None
    }
}

/// The glyphs of `text` with CSS letter-spacing and word-spacing folded into
/// the advances (spacing follows every glyph but the last, so it folds into
/// the previous glyph's advance), each advance in units of the font size.
fn lay_out(
    text: &str,
    measure: &Measure,
    letter_spacing: f32,
    word_spacing: f32,
) -> Vec<SheetGlyph> {
    let mut glyphs = Vec::new();
    let chars: Vec<(usize, char)> = text.char_indices().collect();
    for (index, (byte, ch)) in chars.iter().enumerate() {
        let Some(glyph) = measure.glyph(*ch) else {
            continue;
        };
        let mut advance = measure.advance(glyph) / measure.size;
        if ch.is_whitespace() {
            advance += word_spacing / measure.size;
        }
        if index + 1 < chars.len() {
            advance += letter_spacing / measure.size;
        }
        glyphs.push(SheetGlyph {
            id: glyph.to_u32(),
            range: *byte..(*byte + ch.len_utf8()),
            x_advance: advance,
        });
    }
    glyphs
}

/// The width letter-spacing adds across a text: (chars - 1) x spacing.
fn letter_width(text: &str, spacing: f32) -> f32 {
    let count = text.chars().count();
    if count > 1 {
        (count - 1) as f32 * spacing
    } else {
        0.0
    }
}

fn parse_color(text: &str) -> Option<rgb::Color> {
    let hex = text.trim().strip_prefix('#')?;
    let (r, g, b) = match hex.len() {
        6 => (
            u8::from_str_radix(&hex[0..2], 16).ok()?,
            u8::from_str_radix(&hex[2..4], 16).ok()?,
            u8::from_str_radix(&hex[4..6], 16).ok()?,
        ),
        3 => (
            u8::from_str_radix(&hex[0..1].repeat(2), 16).ok()?,
            u8::from_str_radix(&hex[1..2].repeat(2), 16).ok()?,
            u8::from_str_radix(&hex[2..3].repeat(2), 16).ok()?,
        ),
        _ => return None,
    };
    Some(rgb::Color::new(r, g, b))
}

fn fill_of(color: &str) -> Option<Fill> {
    Some(Fill {
        paint: parse_color(color)?.into(),
        opacity: NormalizedF32::ONE,
        rule: Default::default(),
    })
}

fn affine(m: &[f64; 6]) -> Transform {
    Transform::from_row(
        m[0] as f32,
        m[1] as f32,
        m[2] as f32,
        m[3] as f32,
        m[4] as f32,
        m[5] as f32,
    )
}

/// One SVG path string as a krilla path (M L H V C Q Z, absolute and relative).
fn svg_path(data: &str) -> Option<krilla::geom::Path> {
    let mut builder = PathBuilder::new();
    let mut chars = data.chars().peekable();
    let mut command = ' ';
    let mut cursor = (0.0f32, 0.0f32);
    let mut start = (0.0f32, 0.0f32);

    fn numbers(chars: &mut std::iter::Peekable<std::str::Chars>) -> Vec<f32> {
        let mut out = Vec::new();
        loop {
            while matches!(chars.peek(), Some(c) if c.is_whitespace() || *c == ',') {
                chars.next();
            }
            let mut text = String::new();
            while let Some(&c) = chars.peek() {
                if c.is_ascii_digit() || c == '.' || c == '-' || c == '+' || c == 'e' || c == 'E' {
                    if (c == '-' || c == '+')
                        && !text.is_empty()
                        && !text.ends_with('e')
                        && !text.ends_with('E')
                    {
                        break;
                    }
                    text.push(c);
                    chars.next();
                } else {
                    break;
                }
            }
            if text.is_empty() {
                break;
            }
            match text.parse::<f32>() {
                Ok(value) => out.push(value),
                Err(_) => break,
            }
        }
        out
    }

    while let Some(&c) = chars.peek() {
        if c.is_alphabetic() {
            command = c;
            chars.next();
            if command == 'Z' || command == 'z' {
                builder.close();
                cursor = start;
                continue;
            }
        }
        let relative = command.is_ascii_lowercase();
        let values = numbers(&mut chars);
        let at = |index: usize, base: (f32, f32)| -> (f32, f32) {
            let (x, y) = (values[index], values[index + 1]);
            if relative {
                (base.0 + x, base.1 + y)
            } else {
                (x, y)
            }
        };
        match command.to_ascii_uppercase() {
            'M' => {
                if values.len() < 2 {
                    break;
                }
                let (x, y) = at(0, cursor);
                builder.move_to(x, y);
                cursor = (x, y);
                start = cursor;
                command = if relative { 'l' } else { 'L' };
            }
            'L' => {
                if values.len() < 2 {
                    break;
                }
                let (x, y) = at(0, cursor);
                builder.line_to(x, y);
                cursor = (x, y);
            }
            'H' => {
                if values.is_empty() {
                    break;
                }
                let x = if relative {
                    cursor.0 + values[0]
                } else {
                    values[0]
                };
                builder.line_to(x, cursor.1);
                cursor = (x, cursor.1);
            }
            'V' => {
                if values.is_empty() {
                    break;
                }
                let y = if relative {
                    cursor.1 + values[0]
                } else {
                    values[0]
                };
                builder.line_to(cursor.0, y);
                cursor = (cursor.0, y);
            }
            'C' => {
                if values.len() < 6 {
                    break;
                }
                let (x1, y1) = at(0, cursor);
                let (x2, y2) = at(2, cursor);
                let (x, y) = at(4, cursor);
                builder.cubic_to(x1, y1, x2, y2, x, y);
                cursor = (x, y);
            }
            'Q' => {
                if values.len() < 4 {
                    break;
                }
                let (x1, y1) = at(0, cursor);
                let (x, y) = at(2, cursor);
                builder.quad_to(x1, y1, x, y);
                cursor = (x, y);
            }
            _ => break,
        }
    }
    builder.finish()
}

fn decode_data_url(url: &str) -> Option<(String, Vec<u8>)> {
    let head = url.strip_prefix("data:")?;
    let comma = head.find(',')?;
    let mime = &head[..comma];
    let body = &head[comma + 1..];
    use base64::Engine;
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(body)
        .ok()?;
    Some((mime.to_owned(), bytes))
}

fn push_box_clip(surface: &mut krilla::surface::Surface, x: f32, y: f32, w: f32, h: f32) {
    let mut builder = PathBuilder::new();
    builder.move_to(x, y);
    builder.line_to(x + w, y);
    builder.line_to(x + w, y + h);
    builder.line_to(x, y + h);
    builder.close();
    if let Some(clip) = builder.finish() {
        surface.push_clip_path(&clip, &FillRule::NonZero);
    }
}

fn draw_rect(surface: &mut krilla::surface::Surface, op: &crate::RectOp) {
    surface.push_transform(&affine(&op.matrix));
    let filled = op.fill != "none" && !op.fill.is_empty();
    let stroked = op.stroke != "none" && !op.stroke.is_empty();
    if let Some(fill) = if filled { fill_of(&op.fill) } else { None } {
        surface.set_fill(Some(fill));
    }
    if stroked {
        if let Some(color) = parse_color(&op.stroke) {
            surface.set_stroke(Some(Stroke {
                paint: color.into(),
                width: op.stroke_width as f32,
                ..Default::default()
            }));
        }
    }
    if filled || stroked {
        let mut builder = PathBuilder::new();
        let (x, y, w, h) = (op.x as f32, op.y as f32, op.w as f32, op.h as f32);
        builder.move_to(x, y);
        builder.line_to(x + w, y);
        builder.line_to(x + w, y + h);
        builder.line_to(x, y + h);
        builder.close();
        if let Some(rect) = builder.finish() {
            surface.draw_path(&rect);
        }
    }
    surface.set_fill(None);
    surface.set_stroke(None);
    surface.pop();
}

fn draw_path_op(surface: &mut krilla::surface::Surface, op: &crate::PathOp) {
    let Some(path) = svg_path(&op.d) else {
        return;
    };
    surface.push_transform(&affine(&op.matrix));
    let filled = op.fill != "none" && !op.fill.is_empty();
    let stroked = op.stroke != "none" && !op.stroke.is_empty();
    if filled {
        if let Some(mut fill) = fill_of(&op.fill) {
            fill.rule = if op.fill_rule == "evenodd" {
                FillRule::EvenOdd
            } else {
                FillRule::NonZero
            };
            surface.set_fill(Some(fill));
        }
    }
    if stroked {
        if let Some(color) = parse_color(&op.stroke) {
            surface.set_stroke(Some(Stroke {
                paint: color.into(),
                width: op.stroke_width as f32,
                ..Default::default()
            }));
        }
    }
    if filled || stroked {
        surface.draw_path(&path);
    }
    surface.set_fill(None);
    surface.set_stroke(None);
    surface.pop();
}

fn draw_image_op(surface: &mut krilla::surface::Surface, op: &crate::ImageOp) {
    // Sheet images are embedded data URLs. Any other href shape cannot be
    // resolved by a renderer-agnostic painter and is skipped.
    let Some((mime, bytes)) = decode_data_url(&op.href) else {
        return;
    };
    let image = if mime.contains("png") {
        krilla::image::Image::from_png(bytes.into(), true).ok()
    } else if mime.contains("jpeg") || mime.contains("jpg") {
        krilla::image::Image::from_jpeg(bytes.into(), true).ok()
    } else {
        None
    };
    let Some(image) = image else {
        return;
    };
    let (iw, ih) = image.size();
    if iw == 0 || ih == 0 {
        return;
    }
    surface.push_transform(&affine(&op.matrix));
    let scale_x = op.w as f32 / iw as f32;
    let scale_y = op.h as f32 / ih as f32;
    surface.push_transform(&Transform::from_row(
        scale_x,
        0.0,
        0.0,
        scale_y,
        op.x as f32,
        op.y as f32,
    ));
    if let Some(size) = Size::from_wh(iw as f32, ih as f32) {
        surface.draw_image(image, size);
    }
    surface.pop();
    surface.pop();
}

fn draw_text_op(surface: &mut krilla::surface::Surface, fonts: &mut Fonts, op: &crate::TextOp) {
    if op.text.is_empty() {
        return;
    }
    let face = Face {
        family: op.face.clone(),
        weight: op.weight,
        italic: op.italic,
    };
    if fonts.load(&face).is_none() {
        return;
    }
    let scratch = fonts.faces.get(&face).unwrap();
    let Some(measure) = Measure::new(scratch, op.size as f32) else {
        return;
    };

    surface.push_transform(&affine(&op.matrix));

    let clipped = op.w > 0.0 && op.h > 0.0;
    let box_x = match op.align {
        TextAlign::Center => op.x as f32 - op.w as f32 / 2.0,
        TextAlign::Right => op.x as f32 - op.w as f32,
        TextAlign::Left => op.x as f32,
    };
    let box_y = op.baseline_y as f32 - op.h as f32 / 2.0;
    if clipped {
        push_box_clip(surface, box_x, box_y, op.w as f32, op.h as f32);
    }
    if let Some(fill) = fill_of(&op.colour) {
        surface.set_fill(Some(fill));
    }
    for (line, baseline_y) in field_lines(op, &measure) {
        let width = measure.width(&line) + letter_width(&line, op.spacing.letter as f32);
        // `x` is the alignment anchor named by `align`, never the text's left edge.
        let draw_x = match op.align {
            TextAlign::Center => op.x as f32 - width / 2.0,
            TextAlign::Right => op.x as f32 - width,
            TextAlign::Left => op.x as f32,
        };
        let glyphs = lay_out(
            &line,
            &measure,
            op.spacing.letter as f32,
            op.spacing.word as f32,
        );
        if !glyphs.is_empty() {
            surface.draw_glyphs(
                Point::from_xy(draw_x, baseline_y),
                &glyphs,
                scratch.krilla.clone(),
                &line,
                op.size as f32,
                false,
            );
        }
    }
    surface.set_fill(None);
    if clipped {
        surface.pop();
    }
    surface.pop();
}

/// The largest prefix of `text` fitting `max_width`, preferably ending at a word boundary.
fn wrap_prefix(text: &str, max_width: f32, measure: &Measure) -> usize {
    let mut last_fit = 0;
    for (index, _) in text.char_indices().skip(1) {
        if measure.width(&text[..index]) <= max_width {
            last_fit = index;
        } else {
            break;
        }
    }
    if measure.width(text) <= max_width {
        return text.len();
    }
    let first = text
        .char_indices()
        .nth(1)
        .map(|(index, _)| index)
        .unwrap_or(text.len());
    let fit = last_fit.max(first);
    text[..fit]
        .rfind(char::is_whitespace)
        .filter(|space| *space > 0)
        .unwrap_or(fit)
}

/// One field value as its visible lines and centred baselines, matching the canvas's
/// middle-baseline layout: explicit line breaks always split; wrapping fields wrap at
/// their content width; the block stays centred on the first-line baseline contract.
fn field_lines(op: &crate::TextOp, measure: &Measure) -> Vec<(String, f32)> {
    if op.w <= 0.0 || op.h <= 0.0 {
        return vec![(op.text.clone(), op.baseline_y as f32)];
    }
    // A field's contract y is the centred line position (what the canvas's middle
    // baseline uses). PDF glyph placement wants the alphabetic baseline instead.
    let field_baseline = op.baseline_y as f32 + measure.middle_baseline_offset;
    let normalized = op.text.replace("\r\n", "\n").replace('\r', "\n");
    let mut lines: Vec<String> = Vec::new();
    for paragraph in normalized.split('\n') {
        let mut rest = paragraph;
        while op.wrap && measure.width(rest) > op.w as f32 && !rest.is_empty() {
            let at = wrap_prefix(rest, op.w as f32, measure);
            let (line, tail) = rest.split_at(at);
            lines.push(line.trim_end().to_owned());
            rest = tail.trim_start();
        }
        lines.push(rest.to_owned());
    }
    if lines.len() == 1 {
        return vec![(lines.remove(0), field_baseline)];
    }
    let line_height = if op.line_height > 0.0 {
        op.line_height as f32
    } else {
        op.size as f32 * 1.2
    };
    let half = (lines.len() - 1) as f32 / 2.0;
    lines
        .into_iter()
        .enumerate()
        .map(|(index, line)| (line, field_baseline + (index as f32 - half) * line_height))
        .collect()
}

/// One page: white paper, then the operations in order.
fn draw_page(
    document: &mut Document,
    fonts: &mut Fonts,
    page_ops: &PageOps,
) -> Result<(), PdfError> {
    let Some(settings) =
        PageSettings::from_wh(page_ops.size_pt[0] as f32, page_ops.size_pt[1] as f32)
    else {
        return Err(PdfError::PageSize);
    };
    let mut page = document.start_page_with(settings);
    let mut surface = page.surface();
    // White paper.
    surface.set_fill(Some(Fill {
        paint: rgb::Color::new(255, 255, 255).into(),
        opacity: NormalizedF32::ONE,
        rule: Default::default(),
    }));
    let mut builder = PathBuilder::new();
    builder.move_to(0.0, 0.0);
    builder.line_to(page_ops.size_pt[0] as f32, 0.0);
    builder.line_to(page_ops.size_pt[0] as f32, page_ops.size_pt[1] as f32);
    builder.line_to(0.0, page_ops.size_pt[1] as f32);
    builder.close();
    if let Some(rect) = builder.finish() {
        surface.draw_path(&rect);
    }
    surface.set_fill(None);
    for op in &page_ops.ops {
        match op {
            Op::Rect(op) => draw_rect(&mut surface, op),
            Op::Path(op) => draw_path_op(&mut surface, op),
            Op::Image(op) => draw_image_op(&mut surface, op),
            Op::Text(op) => draw_text_op(&mut surface, fonts, op),
        }
    }
    surface.finish();
    page.finish();
    Ok(())
}

/// The whole laid-out sheet as one PDF.
pub fn write_pdf(pages: &[PageOps], fonts: &mut Fonts) -> Result<Vec<u8>, PdfError> {
    let mut document = Document::new();
    for page in pages {
        draw_page(&mut document, fonts, page)?;
    }
    document.finish().map_err(PdfError::Krilla)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text_op(w: f64, h: f64) -> crate::TextOp {
        crate::TextOp {
            face: "Arimo".to_owned(),
            size: 10.0,
            weight: 400,
            italic: false,
            x: 30.0,
            baseline_y: 50.0,
            w,
            h,
            align: crate::TextAlign::Left,
            matrix: crate::IDENTITY_MATRIX,
            spacing: crate::TextSpacing::default(),
            line_height: 12.0,
            wrap: false,
            colour: "#000000".to_owned(),
            text: "SAMPLE VALUE".to_owned(),
        }
    }

    #[test]
    fn a_field_midline_becomes_an_alphabetic_baseline_but_a_caption_does_not() {
        let mut fonts = Fonts::default();
        let face = Face {
            family: "Arimo".to_owned(),
            weight: 400,
            italic: false,
        };
        assert!(fonts.load(&face).is_some());
        let loaded = fonts.faces.get(&face).unwrap();
        let measure = Measure::new(loaded, 10.0).expect("Arimo metrics");
        assert!(measure.middle_baseline_offset > 0.0);

        let field = field_lines(&text_op(200.0, 20.0), &measure);
        assert_eq!(field.len(), 1);
        assert!((field[0].1 - (50.0 + measure.middle_baseline_offset)).abs() < 0.001);

        let caption = field_lines(&text_op(0.0, 0.0), &measure);
        assert_eq!(caption.len(), 1);
        assert_eq!(caption[0].1, 50.0);
    }
}
