//! The native raster painter: `PageOps` as RGBA pixels with `vello_cpu`.
//!
//! The public seam used by print backends is [`rasterize_page`] and
//! [`rasterize_page_band`]. Coordinates in `PageOps` remain PostScript points;
//! `dpi` scales them to device pixels. Band coordinates are device-pixel rows
//! in the whole page, with `y1` exclusive. Rows are top-down, tightly packed,
//! premultiplied RGBA8 (`R, G, B, A` byte order), four bytes per pixel.

use std::sync::Arc;

use vello_cpu::color::{AlphaColor, Srgb};
use vello_cpu::kurbo::{Affine, BezPath, Rect, Shape, Stroke};
use vello_cpu::peniko::{Blob, Fill, FontData, ImageAlphaType, ImageSampler};
use vello_cpu::{
    Glyph, Image, ImageSource, PixelMetadata, Pixmap, RasterizerSettings, RenderContext, Resources,
};

use crate::ops::{Op, PageOps};
use crate::pdf::{
    self, Face, GlyphFace, TextMeasure, decode_data_url, horizontal_box_left, lay_out,
    layout_text_lines, spaced_width, vertical_box_top,
};
use crate::{TextAlign, TextAnchor};

/// One rasterized page or band.
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub struct RasterImage {
    /// Width in device pixels.
    pub width_px: u32,
    /// Height of this image in device pixels. For a band this is `y1_px - y0_px`.
    pub height_px: u32,
    /// First whole-page device-pixel row present in `rgba`. Zero for a whole page.
    pub band_y0_px: u32,
    /// The horizontal DPI used to convert sheet points to device pixels.
    pub dpi_x: f64,
    /// The vertical DPI used to convert sheet points to device pixels.
    pub dpi_y: f64,
    /// Top-down, tightly packed, premultiplied RGBA8 bytes (`R, G, B, A`).
    pub rgba: Vec<u8>,
}

impl RasterImage {
    /// The required byte length of `rgba`.
    pub fn byte_len(&self) -> usize {
        self.width_px as usize * self.height_px as usize * 4
    }
}

/// Rasterization failures. Invalid content is an error rather than a silent
/// blank page; unsupported optional paint details are reported by name.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum RasterError {
    #[error("raster DPI must be finite and greater than zero, got {0}")]
    InvalidDpi(f64),
    #[error("invalid raster band {y0_px}..{y1_px} for page height {height_px}px")]
    InvalidBand {
        y0_px: u32,
        y1_px: u32,
        height_px: u32,
    },
    #[error("raster dimensions {width_px}x{height_px}px exceed the renderer limit")]
    Dimensions { width_px: u32, height_px: u32 },
    #[error("raster image decode: {0}")]
    Image(String),
    #[error("raster paint: {0}")]
    Paint(String),
}

/// Rasterize one whole page at `dpi`.
///
/// This is exactly [`rasterize_page_band`] for the full device-pixel height;
/// the banded seam is the canonical implementation, so whole-page and stitched
/// band output agree byte for byte.
pub fn rasterize_page(page: &PageOps, dpi: f64) -> Result<RasterImage, RasterError> {
    let (width_px, height_px) = page_dimensions_px(page, dpi)?;
    let _ = width_px;
    rasterize_page_band(page, dpi, 0, height_px)
}

/// Rasterize rows `y0_px..y1_px` of one page at `dpi`.
///
/// `y0_px` and `y1_px` are whole-page device-pixel rows; `y1_px` is exclusive.
/// The returned image's row zero is whole-page row `y0_px`. The paper is
/// opaque white. Painting is clipped to the band, but the rasterizer still
/// uses the same unprefixed page coordinates as a whole-page render, so a
/// vector edge crossing the band boundary rasterizes identically in every
/// band.
pub fn rasterize_page_band(
    page: &PageOps,
    dpi: f64,
    y0_px: u32,
    y1_px: u32,
) -> Result<RasterImage, RasterError> {
    rasterize_page_band_xy(page, dpi, dpi, y0_px, y1_px)
}

/// Rasterize rows `y0_px..y1_px` of one page with independent horizontal and vertical DPI.
///
/// Printers with non-square resolution need both axes scaled independently; the output pixels are
/// already at device resolution, so the print backend must not resample them afterward.
pub fn rasterize_page_band_xy(
    page: &PageOps,
    dpi_x: f64,
    dpi_y: f64,
    y0_px: u32,
    y1_px: u32,
) -> Result<RasterImage, RasterError> {
    let (width_px, height_px) = page_dimensions_xy_px(page, dpi_x, dpi_y)?;
    if y0_px >= y1_px || y1_px > height_px {
        return Err(RasterError::InvalidBand {
            y0_px,
            y1_px,
            height_px,
        });
    }
    let band_height_px = y1_px - y0_px;
    if width_px > u32::from(u16::MAX) || height_px > u32::from(u16::MAX) {
        return Err(RasterError::Dimensions {
            width_px,
            height_px,
        });
    }

    let width = width_px as u16;
    let band_height = band_height_px as u16;
    // The context is only the band being emitted, not the whole page. Translating the page by the
    // whole-number band origin preserves the same device-pixel coordinates and edge coverage while
    // bounding rasterizer memory to one band.
    let mut context = RenderContext::new(width, band_height);
    let mut resources = Resources::new();
    let mut fonts = pdf::Fonts::default();

    // Paper is opaque white, including pixels no sheet op touches.
    context.set_paint(color(255, 255, 255, 255));
    context.fill_rect(&Rect::new(
        0.0,
        0.0,
        f64::from(width_px),
        f64::from(band_height_px),
    ));

    let scale_x = dpi_x / 72.0;
    let scale_y = dpi_y / 72.0;
    let base = Affine::new([scale_x, 0.0, 0.0, scale_y, 0.0, -f64::from(y0_px)]);
    for op in &page.ops {
        draw_op(&mut context, &mut resources, &mut fonts, base, op)?;
    }

    context.flush();
    let mut pixmap = Pixmap::new(width, band_height);
    context.render_with(&mut pixmap, &mut resources, RasterizerSettings::default());
    let rgba = pixmap.data_as_u8_slice().to_vec();
    let image = RasterImage {
        width_px,
        height_px: band_height_px,
        band_y0_px: y0_px,
        dpi_x,
        dpi_y,
        rgba,
    };
    debug_assert_eq!(image.rgba.len(), image.byte_len());
    Ok(image)
}

fn page_dimensions_px(page: &PageOps, dpi: f64) -> Result<(u32, u32), RasterError> {
    page_dimensions_xy_px(page, dpi, dpi)
}

fn page_dimensions_xy_px(
    page: &PageOps,
    dpi_x: f64,
    dpi_y: f64,
) -> Result<(u32, u32), RasterError> {
    for dpi in [dpi_x, dpi_y] {
        if !dpi.is_finite() || dpi <= 0.0 {
            return Err(RasterError::InvalidDpi(dpi));
        }
    }
    let width = (page.size_pt[0] * dpi_x / 72.0).ceil();
    let height = (page.size_pt[1] * dpi_y / 72.0).ceil();
    if width > f64::from(u32::MAX) || height > f64::from(u32::MAX) {
        return Err(RasterError::Dimensions {
            width_px: u32::MAX,
            height_px: u32::MAX,
        });
    }
    Ok((width as u32, height as u32))
}

fn affine(matrix: &[f64; 6]) -> Affine {
    Affine::new(*matrix)
}

fn color(r: u8, g: u8, b: u8, a: u8) -> AlphaColor<Srgb> {
    AlphaColor::from_rgba8(r, g, b, a)
}

fn parse_hex_color(text: &str) -> Option<AlphaColor<Srgb>> {
    let hex = text.trim().strip_prefix('#')?;
    let (r, g, b, a) = match hex.len() {
        6 => (
            u8::from_str_radix(&hex[0..2], 16).ok()?,
            u8::from_str_radix(&hex[2..4], 16).ok()?,
            u8::from_str_radix(&hex[4..6], 16).ok()?,
            255,
        ),
        8 => (
            u8::from_str_radix(&hex[0..2], 16).ok()?,
            u8::from_str_radix(&hex[2..4], 16).ok()?,
            u8::from_str_radix(&hex[4..6], 16).ok()?,
            u8::from_str_radix(&hex[6..8], 16).ok()?,
        ),
        _ => return None,
    };
    Some(color(r, g, b, a))
}

fn paint_color(text: &str) -> Option<AlphaColor<Srgb>> {
    if text == "none" || text.is_empty() {
        None
    } else {
        parse_hex_color(text)
    }
}

fn set_op_transform(context: &mut RenderContext, base: Affine, matrix: &[f64; 6]) {
    context.set_transform(base * affine(matrix));
}

fn draw_op(
    context: &mut RenderContext,
    resources: &mut Resources,
    fonts: &mut pdf::Fonts,
    base: Affine,
    op: &Op,
) -> Result<(), RasterError> {
    match op {
        Op::Rect(op) => draw_rect(context, base, op),
        Op::Path(op) => draw_path(context, base, op),
        Op::Image(op) => draw_image(context, base, op),
        Op::Text(op) => draw_text(context, resources, fonts, base, op),
    }
}

fn draw_rect(
    context: &mut RenderContext,
    base: Affine,
    op: &crate::RectOp,
) -> Result<(), RasterError> {
    set_op_transform(context, base, &op.matrix);
    let rect = Rect::new(op.x, op.y, op.x + op.w, op.y + op.h);
    if let Some(fill) = paint_color(&op.fill) {
        context.set_paint(fill);
        context.fill_rect(&rect);
    }
    if let Some(stroke) = paint_color(&op.stroke) {
        context.set_paint(stroke);
        context.set_stroke(Stroke::new(op.stroke_width));
        context.stroke_path(&rect.to_path(0.0));
    }
    Ok(())
}

fn draw_path(
    context: &mut RenderContext,
    base: Affine,
    op: &crate::PathOp,
) -> Result<(), RasterError> {
    let path = BezPath::from_svg(&op.d)
        .map_err(|error| RasterError::Paint(format!("path {}: {error}", op.d)))?;
    set_op_transform(context, base, &op.matrix);
    if let Some(fill) = paint_color(&op.fill) {
        context.set_paint(fill);
        context.set_fill_rule(if op.fill_rule == "evenodd" {
            Fill::EvenOdd
        } else {
            Fill::NonZero
        });
        context.fill_path(&path);
        context.set_fill_rule(Fill::NonZero);
    }
    if let Some(stroke) = paint_color(&op.stroke) {
        context.set_paint(stroke);
        context.set_stroke(Stroke::new(op.stroke_width));
        context.stroke_path(&path);
    }
    Ok(())
}

fn draw_image(
    context: &mut RenderContext,
    base: Affine,
    op: &crate::ImageOp,
) -> Result<(), RasterError> {
    let Some((mime, bytes)) = decode_data_url(&op.href) else {
        return Err(RasterError::Image(
            "href is not an embedded data URL".to_owned(),
        ));
    };
    if !(mime.contains("png") || mime.contains("jpeg") || mime.contains("jpg")) {
        return Err(RasterError::Image(format!(
            "unsupported data URL type {mime}"
        )));
    }
    let decoded = image::load_from_memory(&bytes)
        .map_err(|error| RasterError::Image(error.to_string()))?
        .to_rgba8();
    let width = decoded.width();
    let height = decoded.height();
    if width == 0 || height == 0 || width > u32::from(u16::MAX) || height > u32::from(u16::MAX) {
        return Err(RasterError::Image(format!(
            "unsupported pixel dimensions {width}x{height}"
        )));
    }
    let pixmap = Pixmap::from_parts(
        decoded.into_raw(),
        width as u16,
        height as u16,
        PixelMetadata::new(ImageAlphaType::Alpha, true),
    );
    let brush = Image {
        image: ImageSource::Pixmap(Arc::new(pixmap)),
        sampler: ImageSampler::default(),
    };

    set_op_transform(context, base, &op.matrix);
    context.set_paint(brush);
    context.set_paint_transform(
        Affine::translate((op.x, op.y))
            * Affine::scale_non_uniform(op.w / f64::from(width), op.h / f64::from(height)),
    );
    context.fill_rect(&Rect::new(op.x, op.y, op.x + op.w, op.y + op.h));
    context.reset_paint_transform();
    Ok(())
}

fn draw_text(
    context: &mut RenderContext,
    resources: &mut Resources,
    fonts: &mut pdf::Fonts,
    base: Affine,
    op: &crate::TextOp,
) -> Result<(), RasterError> {
    if op.text.is_empty() {
        return Ok(());
    }
    let face = Face {
        family: op.face.clone(),
        weight: op.weight,
        italic: op.italic,
    };
    let fallback_face = pdf::Fonts::fallback_face(&face);
    if fonts.load(&face).is_none() {
        return Err(RasterError::Paint(format!(
            "font family {:?} is not vendored",
            op.face
        )));
    }
    if fonts.load(&fallback_face).is_none() {
        return Err(RasterError::Paint(
            "the vendored fallback font is unavailable".to_owned(),
        ));
    }
    let loaded = fonts.faces.get(&face).expect("loaded face");
    let fallback_loaded = fonts
        .faces
        .get(&fallback_face)
        .expect("loaded fallback face");
    let Some(measure) = TextMeasure::new(loaded, fallback_loaded, op.size as f32) else {
        return Err(RasterError::Paint(format!(
            "font metrics for {:?} are unavailable",
            op.face
        )));
    };

    set_op_transform(context, base, &op.matrix);
    let clipped = op.clip;
    if clipped {
        let clip = Rect::new(
            horizontal_box_left(op),
            vertical_box_top(op),
            horizontal_box_left(op) + op.w,
            vertical_box_top(op) + op.h,
        );
        context.push_clip_path(&clip.to_path(0.0));
    }
    let Some(paint) = paint_color(&op.colour) else {
        if clipped {
            context.pop_clip();
        }
        return Ok(());
    };
    context.set_paint(paint);

    let primary_font_data = FontData::new(Blob::new(loaded.font_ref_data.clone()), 0);
    let fallback_font_data = FontData::new(Blob::new(fallback_loaded.font_ref_data.clone()), 0);
    let primary_coords: Vec<i16> = loaded
        .normalized_coords
        .iter()
        .map(|coord| coord.to_bits())
        .collect();
    let fallback_coords: Vec<i16> = fallback_loaded
        .normalized_coords
        .iter()
        .map(|coord| coord.to_bits())
        .collect();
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
        let mut x = match op.align {
            TextAlign::Center => op.x as f32 - width / 2.0,
            TextAlign::Right => op.x as f32 - width,
            TextAlign::Left | TextAlign::Justify => op.x as f32,
        };
        let baseline_y = match op.anchor {
            TextAnchor::Baseline => anchor_y as f32,
            TextAnchor::Middle => anchor_y as f32 + (measure.ascent + measure.descent) / 2.0,
        };
        let laid_out = lay_out(&line, &measure, op.spacing.letter as f32, word_spacing)
            .map_err(|error| RasterError::Paint(error.to_string()))?;
        let mut positioned = Vec::with_capacity(laid_out.len());
        for glyph in laid_out {
            positioned.push((
                glyph.face,
                Glyph {
                    id: glyph.id,
                    x,
                    y: baseline_y,
                },
            ));
            x += glyph.x_advance * op.size as f32;
        }
        let mut segment_start = 0usize;
        while segment_start < positioned.len() {
            let segment_face = positioned[segment_start].0;
            let mut segment_end = segment_start + 1;
            while segment_end < positioned.len() && positioned[segment_end].0 == segment_face {
                segment_end += 1;
            }
            let (font_data, coords) = match segment_face {
                GlyphFace::Primary => (&primary_font_data, &primary_coords),
                GlyphFace::Fallback => (&fallback_font_data, &fallback_coords),
            };
            context
                .glyph_run(resources, font_data)
                .font_size(op.size as f32)
                .normalized_coords(coords)
                .fill_glyphs(
                    positioned[segment_start..segment_end]
                        .iter()
                        .map(|(_, glyph)| *glyph),
                )
                .map_err(|error| RasterError::Paint(error.to_string()))?;
            segment_start = segment_end;
        }
    }

    if clipped {
        context.pop_clip();
    }
    Ok(())
}
