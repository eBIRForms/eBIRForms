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
use kurbo::{BezPath, PathEl};
use skrifa::MetadataProvider as _;

use crate::ops::{Op, PageOps};
use crate::{TextAlign, TextAnchor};

pub(crate) const ARIMO_NORMAL: &[u8] = include_bytes!("../fonts/arimo-latin-wght-normal.ttf");
pub(crate) const ARIMO_ITALIC: &[u8] = include_bytes!("../fonts/arimo-latin-wght-italic.ttf");
pub(crate) const TINOS_400: &[u8] = include_bytes!("../fonts/tinos-latin-400-normal.ttf");
pub(crate) const TINOS_700: &[u8] = include_bytes!("../fonts/tinos-latin-700-normal.ttf");
pub(crate) const ARIMO_FALLBACK_NORMAL: &[u8] =
    include_bytes!("../fonts/arimo-symbols-fallback-normal.ttf");
pub(crate) const ARIMO_FALLBACK_ITALIC: &[u8] =
    include_bytes!("../fonts/arimo-symbols-fallback-italic.ttf");
const FALLBACK_FAMILY: &str = "Arimo Symbols Fallback";

#[derive(Debug, thiserror::Error)]
pub enum PdfError {
    #[error("krilla: {0:?}")]
    Krilla(krilla::error::KrillaError),
    #[error("a page reports a non-positive size")]
    PageSize,
    #[error("font is missing a required glyph")]
    MissingGlyph,
    #[error("font family {family:?} is not vendored")]
    UnsupportedFontFamily { family: String },
    #[error("a vendored font could not be loaded")]
    FontLoad,
    #[error("font metrics could not be loaded")]
    FontMetrics,
    #[error("invalid SVG path: {0}")]
    InvalidPath(String),
    #[error("invalid paint colour")]
    InvalidColour,
    #[error("PDF image: {0}")]
    Image(String),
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
    fn bytes_for(face: &Face) -> Result<(&'static [u8], bool), PdfError> {
        if face.family.eq_ignore_ascii_case(FALLBACK_FAMILY) {
            return Ok(if face.italic {
                (ARIMO_FALLBACK_ITALIC, true)
            } else {
                (ARIMO_FALLBACK_NORMAL, true)
            });
        }
        let arimo = face.family.eq_ignore_ascii_case("arimo");
        let tinos = face.family.eq_ignore_ascii_case("tinos");
        if !arimo && !tinos {
            return Err(PdfError::UnsupportedFontFamily {
                family: face.family.clone(),
            });
        }
        let bold = face.weight >= 600;
        Ok(match (arimo, face.italic, bold) {
            (true, false, _) => (ARIMO_NORMAL, true),
            (true, true, _) => (ARIMO_ITALIC, true),
            (false, _, false) => (TINOS_400, false),
            (false, _, true) => (TINOS_700, false),
        })
    }

    pub(crate) fn fallback_face(primary: &Face) -> Face {
        Face {
            family: FALLBACK_FAMILY.to_owned(),
            weight: primary.weight,
            italic: primary.italic,
        }
    }

    pub(crate) fn load(&mut self, face: &Face) -> Result<&LoadedFont, PdfError> {
        if !self.faces.contains_key(face) {
            let (bytes, variable) = Self::bytes_for(face)?;
            let data: Vec<u8> = bytes.to_vec();
            let weight = face.weight.clamp(400, 700);
            let coords: Vec<(skrifa::Tag, f32)> = if variable {
                vec![(skrifa::Tag::new(b"wght"), weight as f32)]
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
            }
            .ok_or(PdfError::FontLoad)?;
            let font_ref = skrifa::FontRef::from_index(&data, 0).map_err(|_| PdfError::FontLoad)?;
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
        self.faces.get(face).ok_or(PdfError::FontLoad)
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

/// Which embedded font carries one glyph. Primary is the sheet face; fallback
/// is the vendored Arimo symbols face used only for code points the primary lacks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum GlyphFace {
    Primary,
    Fallback,
}

/// Primary and fallback measurements at one point size. Baseline metrics stay
/// those of the primary face; fallback supplies only uncovered glyphs and
/// their advances, matching browser font fallback at a shared baseline.
pub(crate) struct TextMeasure<'a> {
    primary: Measure<'a>,
    fallback: Measure<'a>,
    pub(crate) ascent: f32,
    pub(crate) descent: f32,
}

impl<'a> TextMeasure<'a> {
    pub(crate) fn new(
        primary: &'a LoadedFont,
        fallback: &'a LoadedFont,
        size: f32,
    ) -> Option<Self> {
        let primary_measure = Measure::new(primary, size)?;
        let fallback_measure = Measure::new(fallback, size)?;
        Some(TextMeasure {
            ascent: primary_measure.ascent,
            descent: primary_measure.descent,
            primary: primary_measure,
            fallback: fallback_measure,
        })
    }

    pub(crate) fn size(&self) -> f32 {
        self.primary.size
    }

    pub(crate) fn glyph(&self, ch: char) -> Option<(skrifa::GlyphId, GlyphFace)> {
        if let Some(glyph) = self.primary.glyph(ch) {
            return Some((glyph, GlyphFace::Primary));
        }
        self.fallback
            .glyph(ch)
            .map(|glyph| (glyph, GlyphFace::Fallback))
    }

    pub(crate) fn advance(&self, glyph: skrifa::GlyphId, face: GlyphFace) -> f32 {
        match face {
            GlyphFace::Primary => self.primary.advance(glyph),
            GlyphFace::Fallback => self.fallback.advance(glyph),
        }
    }
}

/// One positioned glyph for krilla.
pub(crate) struct SheetGlyph {
    pub(crate) id: u32,
    range: Range<usize>,
    pub(crate) x_advance: f32,
    pub(crate) face: GlyphFace,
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
    measure: &TextMeasure,
    letter_spacing: f32,
    word_spacing: f32,
) -> Result<Vec<SheetGlyph>, PdfError> {
    let mut glyphs = Vec::new();
    let chars: Vec<(usize, char)> = text.char_indices().collect();
    let size = measure.size();
    for (index, (byte, ch)) in chars.iter().enumerate() {
        let Some((glyph, face)) = measure.glyph(*ch) else {
            return Err(PdfError::MissingGlyph);
        };
        let mut advance = measure.advance(glyph, face) / size;
        if ch.is_whitespace() {
            advance += word_spacing / size;
        }
        if index + 1 < chars.len() {
            advance += letter_spacing / size;
        }
        glyphs.push(SheetGlyph {
            id: glyph.to_u32(),
            range: *byte..(*byte + ch.len_utf8()),
            x_advance: advance,
            face,
        });
    }
    Ok(glyphs)
}

/// The width of one single-line text with exactly the spacing rules `lay_out`
/// uses: letter spacing after every character but the last, and word spacing
/// after each word separator. Missing characters have no width here because
/// `lay_out` is the fail-closed boundary before painting.
pub(crate) fn spaced_width(
    text: &str,
    measure: &TextMeasure,
    letter_spacing: f32,
    word_spacing: f32,
) -> f32 {
    let chars: Vec<char> = text.chars().collect();
    let mut width = 0.0;
    for (index, ch) in chars.iter().enumerate() {
        if let Some((glyph, face)) = measure.glyph(*ch) {
            width += measure.advance(glyph, face);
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

pub(crate) fn parse_hex_colour(text: &str) -> Option<(u8, u8, u8)> {
    let hex = text.trim().strip_prefix('#')?;
    if !hex.is_ascii() || !hex.bytes().all(|byte| byte.is_ascii_hexdigit()) {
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
    Some((r, g, b))
}

pub(crate) fn parse_color(text: &str) -> Option<rgb::Color> {
    let (r, g, b) = parse_hex_colour(text)?;
    Some(rgb::Color::new(r, g, b))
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

/// One SVG path string as a krilla path. kurbo implements the full SVG path
/// grammar (including smooth commands and arcs) and rejects malformed input
/// instead of truncating it.
fn svg_path(data: &str) -> Result<Option<krilla::geom::Path>, PdfError> {
    let path = BezPath::from_svg(data)
        .map_err(|_| PdfError::InvalidPath("invalid path syntax".to_owned()))?;
    let mut builder = PathBuilder::new();
    for element in path.elements() {
        match element {
            PathEl::MoveTo(point) => builder.move_to(point.x as f32, point.y as f32),
            PathEl::LineTo(point) => builder.line_to(point.x as f32, point.y as f32),
            PathEl::QuadTo(control, point) => builder.quad_to(
                control.x as f32,
                control.y as f32,
                point.x as f32,
                point.y as f32,
            ),
            PathEl::CurveTo(control1, control2, point) => builder.cubic_to(
                control1.x as f32,
                control1.y as f32,
                control2.x as f32,
                control2.y as f32,
                point.x as f32,
                point.y as f32,
            ),
            PathEl::ClosePath => builder.close(),
        }
    }
    Ok(builder.finish())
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

pub(crate) const MAX_DECODED_IMAGE_BYTES: u64 = 1 << 29;

/// Validate one embedded PNG/JPEG before either painter decodes or embeds it.
/// The byte cap is for the RGBA pixels the raster cache would hold; applying
/// the same cap in the PDF painter keeps the accepted image contract identical.
pub(crate) fn validate_image_bytes(mime: &str, bytes: &[u8]) -> Result<(u32, u32, u64), String> {
    let actual_format = image::guess_format(bytes).map_err(|error| error.to_string())?;
    let expected_format = if mime.to_ascii_lowercase().starts_with("image/png;") {
        image::ImageFormat::Png
    } else {
        image::ImageFormat::Jpeg
    };
    if actual_format != expected_format {
        return Err("image bytes do not match the data URL type".to_owned());
    }
    let (width, height) = image::ImageReader::new(std::io::Cursor::new(bytes))
        .with_guessed_format()
        .map_err(|error| error.to_string())?
        .into_dimensions()
        .map_err(|error| error.to_string())?;
    let decoded_bytes = u64::from(width)
        .checked_mul(u64::from(height))
        .and_then(|pixels| pixels.checked_mul(4))
        .ok_or_else(|| "decoded pixel dimensions overflow".to_owned())?;
    if width == 0 || height == 0 || width > u32::from(u16::MAX) || height > u32::from(u16::MAX) {
        return Err(format!("unsupported pixel dimensions {width}x{height}"));
    }
    if decoded_bytes > MAX_DECODED_IMAGE_BYTES {
        return Err(format!(
            "decoded image is {decoded_bytes} bytes, over the {MAX_DECODED_IMAGE_BYTES}-byte limit"
        ));
    }
    Ok((width, height, decoded_bytes))
}

fn push_group_clip(surface: &mut krilla::surface::Surface, op: &crate::ClipOp) {
    let matrix = &op.matrix;
    let point = |x: f64, y: f64| {
        Point::from_xy(
            (matrix[0] * x + matrix[2] * y + matrix[4]) as f32,
            (matrix[1] * x + matrix[3] * y + matrix[5]) as f32,
        )
    };
    let mut builder = PathBuilder::new();
    builder.move_to(point(op.x, op.y).x, point(op.x, op.y).y);
    builder.line_to(point(op.x + op.w, op.y).x, point(op.x + op.w, op.y).y);
    builder.line_to(
        point(op.x + op.w, op.y + op.h).x,
        point(op.x + op.w, op.y + op.h).y,
    );
    builder.line_to(point(op.x, op.y + op.h).x, point(op.x, op.y + op.h).y);
    builder.close();
    if let Some(clip) = builder.finish() {
        surface.push_clip_path(&clip, &FillRule::NonZero);
    }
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

fn required_color(text: &str) -> Result<Option<rgb::Color>, PdfError> {
    if text == "none" || text.is_empty() {
        return Ok(None);
    }
    parse_color(text).map(Some).ok_or(PdfError::InvalidColour)
}

fn draw_rect(surface: &mut krilla::surface::Surface, op: &crate::RectOp) -> Result<(), PdfError> {
    let fill_color = required_color(&op.fill)?;
    let stroke_color = required_color(&op.stroke)?;
    surface.push_transform(&affine(&op.matrix));
    let filled = fill_color.is_some();
    let stroked = stroke_color.is_some() && op.stroke_width > 0.0;
    if let Some(color) = fill_color {
        surface.set_fill(Some(Fill {
            paint: color.into(),
            opacity: NormalizedF32::ONE,
            rule: Default::default(),
        }));
    }
    if stroked && let Some(color) = stroke_color {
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
    Ok(())
}

fn draw_path_op(
    surface: &mut krilla::surface::Surface,
    op: &crate::PathOp,
) -> Result<(), PdfError> {
    let fill_color = required_color(&op.fill)?;
    let stroke_color = required_color(&op.stroke)?;
    let Some(path) = svg_path(&op.d)? else {
        return Ok(());
    };
    surface.push_transform(&affine(&op.matrix));
    let filled = fill_color.is_some();
    let stroked = stroke_color.is_some() && op.stroke_width > 0.0;
    if let Some(color) = fill_color {
        surface.set_fill(Some(Fill {
            paint: color.into(),
            opacity: NormalizedF32::ONE,
            rule: if op.fill_rule == "evenodd" {
                FillRule::EvenOdd
            } else {
                FillRule::NonZero
            },
        }));
    }
    if stroked && let Some(color) = stroke_color {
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
        return Err(PdfError::Image(
            "href is not an embedded data URL".to_owned(),
        ));
    };
    if !crate::ops::supported_image_mime(&mime) {
        return Err(PdfError::Image(format!("unsupported data URL type {mime}")));
    }
    let (width, height, _) = validate_image_bytes(&mime, &bytes).map_err(PdfError::Image)?;
    let image = if mime.to_ascii_lowercase().starts_with("image/png;") {
        krilla::image::Image::from_png(bytes.into(), true)
            .map_err(|error| PdfError::Image(error.to_string()))?
    } else {
        krilla::image::Image::from_jpeg(bytes.into(), true)
            .map_err(|error| PdfError::Image(error.to_string()))?
    };
    if image.size() != (width, height) {
        return Err(PdfError::Image(
            "decoded image dimensions changed after header validation".to_owned(),
        ));
    }
    surface.push_transform(&affine(&op.matrix));
    let scale_x = op.w as f32 / width as f32;
    let scale_y = op.h as f32 / height as f32;
    surface.push_transform(&Transform::from_row(
        scale_x,
        0.0,
        0.0,
        scale_y,
        op.x as f32,
        op.y as f32,
    ));
    if let Some(size) = Size::from_wh(width as f32, height as f32) {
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
    measure: &TextMeasure,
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

/// Lines and their vertical anchors in the run's untransformed source frame.
/// For middle-anchored field text the block is centred on `anchor_y`; for a
/// baseline anchor the first baseline is `anchor_y` and following lines step
/// down by the line height.
pub(crate) fn layout_text_lines(op: &crate::TextOp, measure: &TextMeasure) -> Vec<(String, f64)> {
    let line_height = if op.line_height > 0.0 {
        op.line_height
    } else {
        op.size * 1.2
    };
    let normalized = op.text.replace("\r\n", "\n").replace('\r', "\n");
    let paragraphs: Vec<&str> = normalized.split('\n').collect();
    let mut lines: Vec<String> = Vec::new();
    for paragraph in paragraphs {
        if op.wrap && op.w > 0.0 {
            lines.extend(wrap_line_by_width(
                paragraph,
                op.w as f32,
                measure,
                op.spacing.letter as f32,
                op.spacing.word as f32,
            ));
        } else {
            lines.push(paragraph.to_owned());
        }
    }
    if lines.len() == 1 {
        return vec![(lines.remove(0), op.anchor_y)];
    }
    match op.anchor {
        TextAnchor::Middle => {
            let half = (lines.len() as f64 - 1.0) / 2.0;
            let box_top = op.box_y;
            let box_bottom = box_top + op.h;
            lines
                .into_iter()
                .enumerate()
                .filter_map(|(index, line)| {
                    let y = op.anchor_y + (index as f64 - half) * line_height;
                    if op.clip
                        && op.h > 0.0
                        && (y + line_height / 2.0 <= box_top || y - line_height / 2.0 >= box_bottom)
                    {
                        None
                    } else {
                        Some((line, y))
                    }
                })
                .collect()
        }
        TextAnchor::Baseline => lines
            .into_iter()
            .enumerate()
            .map(|(index, line)| (line, op.anchor_y + index as f64 * line_height))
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
    let colour = required_color(&op.colour)?;
    if op.text.is_empty() || colour.is_none() {
        return Ok(());
    }
    let face = Face {
        family: op.face.clone(),
        weight: op.weight,
        italic: op.italic,
    };
    let fallback_face = Fonts::fallback_face(&face);
    fonts.load(&face)?;
    fonts.load(&fallback_face)?;
    let scratch = fonts.faces.get(&face).expect("loaded face");
    let fallback = fonts
        .faces
        .get(&fallback_face)
        .expect("loaded fallback face");
    let Some(measure) = TextMeasure::new(scratch, fallback, op.size as f32) else {
        return Err(PdfError::FontMetrics);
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
    if let Some(color) = colour {
        surface.set_fill(Some(Fill {
            paint: color.into(),
            opacity: NormalizedF32::ONE,
            rule: Default::default(),
        }));
    }

    let result: Result<(), PdfError> = (|| {
        let lines = layout_text_lines(op, &measure);
        let line_count = lines.len();
        for (line_index, (line, anchor_y)) in lines.into_iter().enumerate() {
            if line.is_empty() {
                continue;
            }
            let mut word_spacing = op.spacing.word as f32;
            if op.align == TextAlign::Justify && op.w > 0.0 && line_index + 1 < line_count {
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
            let mut pen_x = draw_x;
            let mut segment_start = 0usize;
            while segment_start < glyphs.len() {
                let segment_face = glyphs[segment_start].face;
                let mut segment_end = segment_start + 1;
                while segment_end < glyphs.len() && glyphs[segment_end].face == segment_face {
                    segment_end += 1;
                }
                let segment = &glyphs[segment_start..segment_end];
                let font = match segment_face {
                    GlyphFace::Primary => scratch.krilla.clone(),
                    GlyphFace::Fallback => fallback.krilla.clone(),
                };
                surface.draw_glyphs(
                    Point::from_xy(pen_x, baseline_y),
                    segment,
                    font,
                    &line,
                    op.size as f32,
                    false,
                );
                pen_x += segment
                    .iter()
                    .map(|glyph| glyph.x_advance * op.size as f32)
                    .sum::<f32>();
                segment_start = segment_end;
            }
        }
        Ok(())
    })();
    surface.set_fill(None);
    if clipped {
        surface.pop();
    }
    surface.pop();
    result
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
            Op::Rect(op) => draw_rect(&mut surface, op)?,
            Op::Path(op) => draw_path_op(&mut surface, op)?,
            Op::Image(op) => draw_image_op(&mut surface, op)?,
            Op::Text(op) => draw_text_op(&mut surface, fonts, op)?,
            Op::Clip(op) => push_group_clip(&mut surface, op),
            Op::PopClip => surface.pop(),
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
    fn italic_faces_select_the_vendored_italic_arimo() {
        let italic = Face {
            family: "Arimo".to_owned(),
            weight: 400,
            italic: true,
        };
        let (bytes, variable) = Fonts::bytes_for(&italic).expect("vendored italic face");
        assert!(variable);
        assert_eq!(bytes, ARIMO_ITALIC);
    }
    #[test]
    fn arimo_weight_boundaries_select_distinct_variable_font_instances() {
        let mut fonts = Fonts::default();
        let regular = Face {
            family: "Arimo".to_owned(),
            weight: 400,
            italic: false,
        };
        let bold = Face {
            family: "Arimo".to_owned(),
            weight: 700,
            italic: false,
        };
        let regular_coords = fonts
            .load(&regular)
            .expect("regular")
            .normalized_coords
            .clone();
        let bold_coords = fonts.load(&bold).expect("bold").normalized_coords.clone();
        assert_ne!(regular_coords, bold_coords);
    }

    #[test]
    fn non_ascii_hex_is_rejected_before_slicing() {
        assert_eq!(parse_hex_colour("#ééé"), None);
        assert_eq!(parse_hex_colour("#１２３４５６"), None);
    }

    #[test]
    fn signed_hex_is_rejected() {
        assert_eq!(parse_hex_colour("#+00000"), None);
        assert_eq!(parse_hex_colour("#+00"), None);
    }

    #[test]
    fn unclipped_middle_lines_outside_the_box_are_not_dropped() {
        let mut fonts = Fonts::default();
        let face = Face {
            family: "Arimo".to_owned(),
            weight: 400,
            italic: false,
        };
        let loaded = fonts.load(&face).expect("face");
        let measure = TextMeasure::new(loaded, loaded, 10.0).expect("measure");
        let op: crate::TextOp = serde_json::from_value(serde_json::json!({
            "face": "Arimo", "size": 10.0, "weight": 400, "italic": false,
            "x": 20.0, "box_x": 20.0, "box_y": 40.0, "anchor_y": 50.0,
            "anchor": "middle", "pivot": [0.0, 0.0], "w": 100.0, "h": 10.0,
            "align": "left", "matrix": [1.0, 0.0, 0.0, 1.0, 0.0, 0.0],
            "spacing": {"letter": 0.0, "word": 0.0},
            "line_height": 10.0, "wrap": false, "clip": false, "colour": "#000000",
            "text": "ONE\nTWO\nTHREE",
        }))
        .expect("text op");
        assert_eq!(layout_text_lines(&op, &measure).len(), 3);
    }
}
