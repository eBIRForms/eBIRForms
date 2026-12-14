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

use crate::ops::{Op, PageOps};
use crate::{TextAlign, TextAnchor};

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
    #[error("{0}")]
    Paint(String),
    #[error("a sheet font has no glyph for {0:?}")]
    MissingGlyph(char),
}

/// A typeface key: the sheet families are Arimo and Tinos, weights on the
/// variable `wght` axis for Arimo and 400/700 static for Tinos.
#[derive(Clone, PartialEq, Eq, Hash)]
pub(crate) struct Face {
    pub(crate) family: String,
    pub(crate) weight: u16,
    pub(crate) italic: bool,
}

/// One loaded face: the krilla font (embedded and subset by krilla) and the
/// skrifa metrics source.
pub(crate) struct LoadedFont {
    pub(crate) krilla: Font,
    pub(crate) units_per_em: f32,
    pub(crate) font_ref_data: Arc<Vec<u8>>,
    /// Normalized variation coordinates in font-axis order (the wght axis for Arimo).
    pub(crate) normalized_coords: Vec<skrifa::instance::NormalizedCoord>,
}

/// The face cache. `Fonts::default()` is the ready painter state.
#[derive(Default)]
pub struct Fonts {
    pub(crate) faces: HashMap<Face, LoadedFont>,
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

    pub(crate) fn load(&mut self, face: &Face) -> Option<&LoadedFont> {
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
            let location = font_ref.axes().location(coords.iter().copied());
            let normalized_coords = location.coords().to_vec();
            let metrics = skrifa::metrics::Metrics::new(
                &font_ref,
                skrifa::instance::Size::unscaled(),
                skrifa::instance::LocationRef::new(&normalized_coords),
            );
            self.faces.insert(
                face.clone(),
                LoadedFont {
                    krilla: font,
                    units_per_em: metrics.units_per_em as f32,
                    font_ref_data: Arc::new(data),
                    normalized_coords,
                },
            );
        }
        self.faces.get(face)
    }
}

/// skrifa metrics for one face: glyph id and advance of one char, in points at `size`.
pub(crate) struct Measure<'a> {
    font_ref: skrifa::FontRef<'a>,
    glyph_metrics: skrifa::metrics::GlyphMetrics<'a>,
    upem: f32,
    size: f32,
    pub(crate) ascent: f32,
    pub(crate) descent: f32,
}

impl<'a> Measure<'a> {
    pub(crate) fn new(loaded: &'a LoadedFont, size: f32) -> Option<Self> {
        let font_ref = skrifa::FontRef::from_index(loaded.font_ref_data.as_slice(), 0).ok()?;
        let location = skrifa::instance::LocationRef::new(&loaded.normalized_coords);
        let glyph_metrics = font_ref.glyph_metrics(skrifa::instance::Size::unscaled(), location);
        let metrics =
            skrifa::metrics::Metrics::new(&font_ref, skrifa::instance::Size::unscaled(), location);
        let scale = size / loaded.units_per_em;
        Some(Measure {
            font_ref,
            glyph_metrics,
            upem: loaded.units_per_em,
            size,
            ascent: metrics.ascent * scale,
            descent: metrics.descent * scale,
        })
    }

    pub(crate) fn glyph(&self, ch: char) -> Option<skrifa::GlyphId> {
        self.font_ref.charmap().map(ch)
    }

    /// The advance of one glyph in points, before spacing.
    pub(crate) fn advance(&self, glyph: skrifa::GlyphId) -> f32 {
        self.glyph_metrics.advance_width(glyph).unwrap_or(0.0) * self.size / self.upem
    }
}

/// One positioned glyph for krilla.
pub(crate) struct SheetGlyph {
    pub(crate) id: u32,
    range: Range<usize>,
    pub(crate) x_advance: f32,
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
pub(crate) fn lay_out(
    text: &str,
    measure: &Measure,
    letter_spacing: f32,
    word_spacing: f32,
) -> Result<Vec<SheetGlyph>, PdfError> {
    let mut glyphs = Vec::new();
    let chars: Vec<(usize, char)> = text.char_indices().collect();
    for (index, (byte, ch)) in chars.iter().enumerate() {
        let Some(glyph) = measure.glyph(*ch) else {
            return Err(PdfError::MissingGlyph(*ch));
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
    Ok(glyphs)
}

/// The width of one single-line text with exactly the spacing rules `lay_out`
/// uses: letter spacing after every character but the last, and word spacing
/// after each word separator.
pub(crate) fn spaced_width(
    text: &str,
    measure: &Measure,
    letter_spacing: f32,
    word_spacing: f32,
) -> f32 {
    let chars: Vec<char> = text.chars().collect();
    let mut width = 0.0;
    for (index, ch) in chars.iter().enumerate() {
        if let Some(glyph) = measure.glyph(*ch) {
            width += measure.advance(glyph);
        }
        if ch.is_whitespace() {
            width += word_spacing;
        }
        if index + 1 < chars.len() {
            width += letter_spacing;
        }
    }
    width
}

pub(crate) fn parse_color(text: &str) -> Option<rgb::Color> {
    let hex = text.trim().strip_prefix('#')?;
    if !hex.is_ascii() {
        return None;
    }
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

pub(crate) fn decode_data_url(url: &str) -> Option<(String, Vec<u8>)> {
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
    if stroked && let Some(color) = parse_color(&op.stroke) {
        surface.set_stroke(Some(Stroke {
            paint: color.into(),
            width: op.stroke_width as f32,
            ..Default::default()
        }));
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

fn draw_path_op(
    surface: &mut krilla::surface::Surface,
    op: &crate::PathOp,
) -> Result<(), PdfError> {
    let Some(path) = svg_path(&op.d) else {
        return Err(PdfError::Paint(
            "a sheet path could not be parsed".to_owned(),
        ));
    };
    surface.push_transform(&affine(&op.matrix));
    let filled = op.fill != "none" && !op.fill.is_empty();
    let stroked = op.stroke != "none" && !op.stroke.is_empty();
    if filled && let Some(mut fill) = fill_of(&op.fill) {
        fill.rule = if op.fill_rule == "evenodd" {
            FillRule::EvenOdd
        } else {
            FillRule::NonZero
        };
        surface.set_fill(Some(fill));
    }
    if stroked && let Some(color) = parse_color(&op.stroke) {
        surface.set_stroke(Some(Stroke {
            paint: color.into(),
            width: op.stroke_width as f32,
            ..Default::default()
        }));
    }
    if filled || stroked {
        surface.draw_path(&path);
    }
    surface.set_fill(None);
    surface.set_stroke(None);
    surface.pop();
    Ok(())
}

fn draw_image_op(
    surface: &mut krilla::surface::Surface,
    op: &crate::ImageOp,
) -> Result<(), PdfError> {
    let Some((mime, bytes)) = decode_data_url(&op.href) else {
        return Err(PdfError::Paint(
            "a sheet image is not an embedded data URL".to_owned(),
        ));
    };
    let image = if mime.contains("png") {
        krilla::image::Image::from_png(bytes.into(), true).ok()
    } else if mime.contains("jpeg") || mime.contains("jpg") {
        krilla::image::Image::from_jpeg(bytes.into(), true).ok()
    } else {
        None
    };
    let Some(image) = image else {
        return Err(PdfError::Paint(format!(
            "a sheet image could not be decoded as {mime}"
        )));
    };
    let (iw, ih) = image.size();
    if iw == 0 || ih == 0 {
        return Err(PdfError::Paint("a sheet image has no pixels".to_owned()));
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
    Ok(())
}

/// Wrap one explicit paragraph to `max_width`, breaking at spaces or tabs and
/// falling back to a character break when one unbroken token is too long. This
/// is the same line-breaking contract as the canvas preview; it is not a
/// general-purpose Unicode line breaker.
pub(crate) fn wrap_line_by_width(
    line: &str,
    max_width: f32,
    measure: &Measure,
    letter_spacing: f32,
    word_spacing: f32,
) -> Vec<String> {
    let width = |text: &str| spaced_width(text, measure, letter_spacing, word_spacing);
    if line.is_empty() || max_width <= 0.0 || width(line) <= max_width {
        return vec![line.to_owned()];
    }
    let mut out = Vec::new();
    let mut rest = line;
    while !rest.is_empty() {
        if width(rest) <= max_width {
            out.push(rest.to_owned());
            break;
        }
        let positions: Vec<usize> = rest
            .char_indices()
            .map(|(index, _)| index)
            .chain(std::iter::once(rest.len()))
            .collect();
        let mut low = 1usize;
        let mut high = positions.len().saturating_sub(1);
        let mut best = 1usize;
        while low <= high && high > 0 {
            let mid = (low + high) / 2;
            let byte = positions[mid];
            if width(&rest[..byte]) <= max_width {
                best = mid;
                low = mid + 1;
            } else {
                high = mid.saturating_sub(1);
            }
        }
        let end = positions[best];
        let mut split = None;
        for (index, ch) in rest[..end].char_indices().rev() {
            if ch == ' ' || ch == '\t' {
                split = Some((index, ch.len_utf8()));
                break;
            }
        }
        if let Some((space, space_len)) = split.filter(|(space, _)| *space > 0) {
            out.push(rest[..space].trim_end().to_owned());
            rest = rest[space + space_len..].trim_start();
        } else {
            out.push(rest[..end].to_owned());
            rest = &rest[end..];
        }
    }
    if out.is_empty() {
        out.push(String::new());
    }
    out
}

/// One laid-out line. `paragraph_end` is true for the last visual line of an
/// explicit paragraph; justification stops there even when more paragraphs follow.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct LayoutLine {
    pub(crate) text: String,
    pub(crate) y: f64,
    pub(crate) paragraph_end: bool,
}

/// Lines and their vertical anchors in the run's untransformed source frame.
/// For middle-anchored field text the block is centred on `anchor_y`; for a
/// baseline anchor the first baseline is `anchor_y` and following lines step
/// down by the line height.
pub(crate) fn layout_text_lines(op: &crate::TextOp, measure: &Measure) -> Vec<LayoutLine> {
    let line_height = if op.line_height > 0.0 {
        op.line_height
    } else {
        op.size * 1.2
    };
    let normalized = op.text.replace("\r\n", "\n").replace('\r', "\n");
    let mut lines: Vec<(String, bool)> = Vec::new();
    for paragraph in normalized.split('\n') {
        let paragraph_lines = if op.wrap && op.w > 0.0 {
            wrap_line_by_width(
                paragraph,
                op.w as f32,
                measure,
                op.spacing.letter as f32,
                op.spacing.word as f32,
            )
        } else {
            vec![paragraph.to_owned()]
        };
        let last = paragraph_lines.len().saturating_sub(1);
        for (index, line) in paragraph_lines.into_iter().enumerate() {
            lines.push((line, index == last));
        }
    }
    if lines.len() == 1 {
        let (text, paragraph_end) = lines.remove(0);
        return vec![LayoutLine {
            text,
            y: op.anchor_y,
            paragraph_end,
        }];
    }
    match op.anchor {
        TextAnchor::Middle => {
            let half = (lines.len() as f64 - 1.0) / 2.0;
            let box_top = op.box_y;
            let box_bottom = box_top + op.h;
            lines
                .into_iter()
                .enumerate()
                .filter_map(|(index, (line, paragraph_end))| {
                    let y = op.anchor_y + (index as f64 - half) * line_height;
                    if op.clip
                        && op.h > 0.0
                        && (y + line_height / 2.0 <= box_top || y - line_height / 2.0 >= box_bottom)
                    {
                        None
                    } else {
                        Some(LayoutLine {
                            text: line,
                            y,
                            paragraph_end,
                        })
                    }
                })
                .collect()
        }
        TextAnchor::Baseline => lines
            .into_iter()
            .enumerate()
            .map(|(index, (line, paragraph_end))| LayoutLine {
                text: line,
                y: op.anchor_y + index as f64 * line_height,
                paragraph_end,
            })
            .collect(),
    }
}

pub(crate) fn horizontal_box_left(op: &crate::TextOp) -> f64 {
    op.box_x
}

pub(crate) fn vertical_box_top(op: &crate::TextOp) -> f64 {
    op.box_y
}

fn draw_text_op(
    surface: &mut krilla::surface::Surface,
    fonts: &mut Fonts,
    op: &crate::TextOp,
) -> Result<(), PdfError> {
    if op.text.is_empty() {
        return Ok(());
    }
    let face = Face {
        family: op.face.clone(),
        weight: op.weight,
        italic: op.italic,
    };
    if fonts.load(&face).is_none() {
        return Err(PdfError::Paint(format!(
            "font family {:?} is not vendored",
            op.face
        )));
    }
    let scratch = fonts.faces.get(&face).expect("loaded face");
    let Some(measure) = Measure::new(scratch, op.size as f32) else {
        return Err(PdfError::Paint(format!(
            "font metrics for {:?} are unavailable",
            op.face
        )));
    };

    // krilla's page surface is y-down like PageOps and applies the PDF
    // user-space y-flip in its page root transform. The op matrix already has
    // the explicit pivot folded into it, so `pivot` is audit data here rather
    // than a second transform or a text anchor.
    surface.push_transform(&affine(&op.matrix));

    let clipped = op.clip;
    if clipped {
        push_box_clip(
            surface,
            horizontal_box_left(op) as f32,
            vertical_box_top(op) as f32,
            op.w as f32,
            op.h as f32,
        );
    }
    if let Some(fill) = fill_of(&op.colour) {
        surface.set_fill(Some(fill));
    }

    let draw = (|| {
        let lines = layout_text_lines(op, &measure);
        for line in lines.into_iter() {
            let anchor_y = line.y;
            let paragraph_end = line.paragraph_end;
            let line = line.text;
            if line.is_empty() {
                continue;
            }
            let mut word_spacing = op.spacing.word as f32;
            if op.align == TextAlign::Justify && op.w > 0.0 && !paragraph_end {
                let spaces = line.chars().filter(|ch| ch.is_whitespace()).count();
                if spaces > 0 {
                    let natural = spaced_width(
                        &line,
                        &measure,
                        op.spacing.letter as f32,
                        op.spacing.word as f32,
                    );
                    word_spacing += ((op.w as f32 - natural) / spaces as f32).max(0.0);
                }
            }
            let width = spaced_width(&line, &measure, op.spacing.letter as f32, word_spacing);
            // `x` is already the anchor the contract names: left edge, centre or
            // right edge. It is not always the content box's left edge.
            let draw_x = match op.align {
                TextAlign::Center => op.x as f32 - width / 2.0,
                TextAlign::Right => op.x as f32 - width,
                TextAlign::Left | TextAlign::Justify => op.x as f32,
            };
            let baseline_y = match op.anchor {
                TextAnchor::Baseline => anchor_y as f32,
                TextAnchor::Middle => anchor_y as f32 + (measure.ascent + measure.descent) / 2.0,
            };
            let glyphs = lay_out(&line, &measure, op.spacing.letter as f32, word_spacing)?;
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
        Ok(())
    })();
    surface.set_fill(None);
    if clipped {
        surface.pop();
    }
    surface.pop();
    draw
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
            Op::Rect(op) => {
                draw_rect(&mut surface, op);
                Ok(())
            }
            Op::Path(op) => draw_path_op(&mut surface, op),
            Op::Image(op) => draw_image_op(&mut surface, op),
            Op::Text(op) => draw_text_op(&mut surface, fonts, op),
        }?;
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

    #[test]
    fn arimo_weight_selects_distinct_variable_font_instances() {
        let mut fonts = Fonts::default();
        for italic in [false, true] {
            let regular = Face {
                family: "Arimo".to_owned(),
                weight: 400,
                italic,
            };
            let bold = Face {
                family: "Arimo".to_owned(),
                weight: 700,
                italic,
            };
            let regular = fonts.load(&regular).expect("regular Arimo").krilla.clone();
            let bold = fonts.load(&bold).expect("bold Arimo").krilla.clone();
            assert_ne!(
                regular, bold,
                "weights must select distinct variable-font instances (italic={italic})"
            );
        }
    }

    #[test]
    fn vendored_faces_cover_sheet_bullets_and_peso() {
        let mut fonts = Fonts::default();
        let faces = [
            Face {
                family: "Arimo".to_owned(),
                weight: 400,
                italic: false,
            },
            Face {
                family: "Arimo".to_owned(),
                weight: 400,
                italic: true,
            },
            Face {
                family: "Tinos".to_owned(),
                weight: 400,
                italic: false,
            },
            Face {
                family: "Tinos".to_owned(),
                weight: 700,
                italic: false,
            },
        ];
        for face in faces {
            let loaded = fonts.load(&face).expect("vendored face");
            let measure = Measure::new(loaded, 10.0).expect("face metrics");
            for ch in ['●', '≈', '₱'] {
                assert!(
                    measure.glyph(ch).is_some(),
                    "{} {} italic={} covers {ch}",
                    face.family,
                    face.weight,
                    face.italic
                );
            }
        }
    }

    #[test]
    fn italic_faces_select_the_vendored_italic_arimo() {
        let italic = Face {
            family: "Arimo".to_owned(),
            weight: 400,
            italic: true,
        };
        let (bytes, variable) = Fonts::bytes_for(&italic);
        assert!(variable);
        assert_eq!(bytes, ARIMO_ITALIC);
    }

    #[test]
    fn a_character_without_a_font_glyph_is_an_error() {
        let mut fonts = Fonts::default();
        let face = Face {
            family: "Arimo".to_owned(),
            weight: 400,
            italic: false,
        };
        let loaded = fonts.load(&face).expect("vendored face");
        let measure = Measure::new(loaded, 10.0).expect("face metrics");
        let error = match lay_out("A😀", &measure, 0.0, 0.0) {
            Err(error) => error,
            Ok(_) => panic!("an unsupported glyph must refuse the PDF paint"),
        };
        assert!(matches!(error, PdfError::MissingGlyph('😀')));
    }

    #[test]
    fn write_pdf_reports_a_missing_glyph_after_balancing_the_surface() {
        let pages = [PageOps {
            size_pt: [100.0, 100.0],
            ops: vec![Op::Text(text_op("A😀", true))],
        }];
        let error = match write_pdf(&pages, &mut Fonts::default()) {
            Err(error) => error,
            Ok(_) => panic!("an unsupported glyph must refuse the PDF paint"),
        };
        assert!(matches!(error, PdfError::MissingGlyph('😀')));
    }

    fn with_measure<T>(run: impl FnOnce(&Measure<'_>) -> T) -> T {
        let mut fonts = Fonts::default();
        let face = Face {
            family: "Arimo".to_owned(),
            weight: 400,
            italic: false,
        };
        let loaded = fonts.load(&face).expect("vendored face");
        let measure = Measure::new(loaded, 10.0).expect("face metrics");
        run(&measure)
    }

    #[test]
    fn spaced_width_is_the_sum_of_the_painted_glyph_advances() {
        with_measure(|measure| {
            let text = "A width proof";
            let width = spaced_width(text, measure, 0.5, 1.25);
            let painted: f32 = lay_out(text, measure, 0.5, 1.25)
                .expect("glyph layout")
                .iter()
                .map(|glyph| glyph.x_advance * measure.size)
                .sum();
            assert!(
                (width - painted).abs() < 0.0001,
                "width {width}, painted advance {painted}"
            );
        });
    }

    #[test]
    fn wrap_measurement_includes_letter_and_word_spacing() {
        with_measure(|measure| {
            let text = "aaaa aaaa";
            let plain = spaced_width(text, measure, 0.0, 0.0);
            let spaced = spaced_width(text, measure, 2.0, 3.0);
            assert!(spaced > plain, "spacing must widen the measured line");
            let max_width = (plain + spaced) / 2.0;
            assert_eq!(
                wrap_line_by_width(text, max_width, measure, 0.0, 0.0),
                vec![text.to_owned()]
            );
            assert!(
                wrap_line_by_width(text, max_width, measure, 2.0, 3.0).len() > 1,
                "the spaced line no longer fits the same width"
            );
        });
    }

    fn text_op(text: &str, clip: bool) -> crate::TextOp {
        crate::TextOp {
            face: "Arimo".to_owned(),
            size: 10.0,
            weight: 400,
            italic: false,
            x: 0.0,
            box_x: 0.0,
            box_y: 0.0,
            anchor_y: 20.0,
            anchor: TextAnchor::Middle,
            pivot: [0.0, 0.0],
            w: 200.0,
            h: 12.0,
            align: TextAlign::Left,
            matrix: [1.0, 0.0, 0.0, 1.0, 0.0, 0.0],
            spacing: crate::TextSpacing {
                letter: 0.0,
                word: 0.0,
            },
            line_height: 12.0,
            wrap: false,
            clip,
            colour: "#000000".to_owned(),
            text: text.to_owned(),
        }
    }

    #[test]
    fn explicit_line_breaks_carry_paragraph_ends() {
        let lines =
            with_measure(|measure| layout_text_lines(&text_op("first\nsecond", false), measure));
        assert_eq!(
            lines
                .iter()
                .map(|line| (line.text.as_str(), line.paragraph_end))
                .collect::<Vec<_>>(),
            vec![("first", true), ("second", true)]
        );
    }

    #[test]
    fn middle_anchor_overflow_drops_lines_only_when_clipped() {
        let text = "one\ntwo\nthree\nfour";
        let unclipped = with_measure(|measure| layout_text_lines(&text_op(text, false), measure));
        let clipped = with_measure(|measure| layout_text_lines(&text_op(text, true), measure));
        assert_eq!(unclipped.len(), 4, "an unclipped overflow is not dropped");
        assert!(
            clipped.len() < unclipped.len(),
            "the clipped box drops lines outside it"
        );
    }

    #[test]
    fn non_ascii_colour_text_is_not_sliced_or_misread() {
        assert_eq!(parse_color("#é00000"), None);
        assert_eq!(parse_color("#000000"), Some(rgb::Color::new(0, 0, 0)));
    }
}
