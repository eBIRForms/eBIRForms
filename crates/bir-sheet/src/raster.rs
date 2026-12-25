//! The native raster painter: `PageOps` as RGBA pixels with `vello_cpu`.
//!
//! The public seam used by print backends is [`rasterize_page`] and
//! [`rasterize_page_band`]. Coordinates in `PageOps` remain PostScript points;
//! `dpi` scales them to device pixels. Band coordinates are device-pixel rows
//! in the whole page, with `y1` exclusive. Rows are top-down, tightly packed,
//! premultiplied RGBA8 (`R, G, B, A` byte order), four bytes per pixel.

use std::collections::HashMap;
use std::sync::Arc;

use glifo::{
    AtlasCacher, AtlasPaint, AtlasSlot, DrawSink, Glyph, GlyphPrepCache, GlyphRenderer, GlyphRun,
    GlyphRunBackend,
};
use vello_common::flatten::FlattenCtx;
use vello_common::geometry::RectU16;
use vello_cpu::color::{AlphaColor, Srgb};
use vello_cpu::kurbo::{Affine, BezPath, Rect, Shape, Stroke};
use vello_cpu::peniko::{Blob, Fill, FontData, ImageAlphaType, ImageSampler};
use vello_cpu::{
    Image, ImageSource, PaintType, PixelMetadata, Pixmap, RasterizerSettings, RenderContext,
    RenderSettings, RenderState, Resources, TargetInit, Tint,
};

use crate::ops::{Op, PageOps};
use crate::pdf::{
    self, Face, GlyphFace, TextMeasure, decode_data_url, horizontal_box_left, lay_out,
    layout_text_lines, parse_hex_colour, spaced_width, vertical_box_top,
};
use crate::{TextAlign, TextAnchor};

const MAX_RASTER_IMAGE_BYTES: u64 = 1 << 30;

fn dimensions_within_limit(width_px: u32, height_px: u32) -> bool {
    width_px <= u32::from(u16::MAX)
        && height_px <= u32::from(u16::MAX)
        && u64::from(width_px)
            .checked_mul(u64::from(height_px))
            .and_then(|pixels| pixels.checked_mul(4))
            .is_some_and(|bytes| bytes <= MAX_RASTER_IMAGE_BYTES)
}

/// One rasterized page or band.
#[derive(Clone, PartialEq)]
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

impl std::fmt::Debug for RasterImage {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("RasterImage")
            .field("width_px", &self.width_px)
            .field("height_px", &self.height_px)
            .field("band_y0_px", &self.band_y0_px)
            .field("dpi_x", &self.dpi_x)
            .field("dpi_y", &self.dpi_y)
            .field("rgba", &format_args!("<{} bytes>", self.rgba.len()))
            .finish()
    }
}

impl RasterImage {
    /// The required byte length of `rgba`.
    pub fn byte_len(&self) -> usize {
        (self.width_px as usize)
            .checked_mul(self.height_px as usize)
            .and_then(|pixels| pixels.checked_mul(4))
            .expect("raster image dimensions overflow usize")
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
    let (width_px, height_px) = page_dimensions_xy_px(page, dpi, dpi)?;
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
    rasterize_page_band_xy_inner(page, dpi_x, dpi_y, y0_px, y1_px, None)
}

/// Worker threads that rasterise one band: none, the band renders on the
/// thread that asks for it. A band's memory is then the same on every
/// machine and every run and grows with the band's height; worker threads
/// each hold scratch of their own, so with them the peak depends on how
/// many happen to be busy at once.
const BAND_WORKERS: u16 = 0;

fn rasterize_page_band_xy_inner(
    page: &PageOps,
    dpi_x: f64,
    dpi_y: f64,
    y0_px: u32,
    y1_px: u32,
    cached_images: Option<&HashMap<String, Image>>,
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
    if !dimensions_within_limit(width_px, height_px) {
        return Err(RasterError::Dimensions {
            width_px,
            height_px,
        });
    }

    const SCENE_PADDING_PX: u32 = 8;
    let padding_before = SCENE_PADDING_PX.min(y0_px);
    let padding_after = SCENE_PADDING_PX.min(height_px - y1_px);
    let scene_y0_px = y0_px - padding_before;
    let scene_height_px = padding_before + band_height_px + padding_after;
    let width = width_px as u16;
    let scene_height = scene_height_px as u16;
    let mut context = RenderContext::new_with(
        width,
        scene_height,
        RenderSettings {
            num_threads: BAND_WORKERS,
            ..RenderSettings::default()
        },
    );
    let mut resources = Resources::new();
    let mut fonts = pdf::Fonts::default();

    let scale_x = dpi_x / 72.0;
    let scale_y = dpi_y / 72.0;
    let base = Affine::translate((0.0, -f64::from(scene_y0_px)))
        * Affine::new([scale_x, 0.0, 0.0, scale_y, 0.0, 0.0]);
    for op in &page.ops {
        draw_op(
            &mut context,
            &mut fonts,
            base,
            scene_y0_px,
            height_px,
            op,
            cached_images,
        )?;
    }

    context.flush();
    let mut pixmap = Pixmap::new(width, band_height_px as u16);
    let settings = RasterizerSettings {
        target_init: TargetInit::Clear(color(255, 255, 255, 255)),
        offset: (
            0,
            -i32::try_from(padding_before).expect("small raster padding"),
        ),
        ..RasterizerSettings::default()
    };
    context.render_with(&mut pixmap, &mut resources, settings);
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

/// A page rasterization session for backends that emit several bands of one page.
///
/// Unlike a retained full-page scene, this session re-records each band into a
/// band-sized renderer. Vector/text work stays band-sized plus fixed per-page
/// setup; embedded images are decoded once into a capped per-page cache rather
/// than once per band. Keeping the page and prevalidated dimensions avoids
/// repeating caller-side setup while preserving byte-exact stitching.
pub struct PageRasterizer<'a> {
    page: &'a PageOps,
    images: HashMap<String, Image>,
    width_px: u32,
    height_px: u32,
    dpi_x: f64,
    dpi_y: f64,
}

impl<'a> PageRasterizer<'a> {
    /// Prepare one page at the same DPI in both axes.
    pub fn new(page: &'a PageOps, dpi: f64) -> Result<Self, RasterError> {
        Self::new_xy(page, dpi, dpi)
    }

    /// Prepare one page with independent horizontal and vertical DPI.
    pub fn new_xy(page: &'a PageOps, dpi_x: f64, dpi_y: f64) -> Result<Self, RasterError> {
        Self::new_xy_with_image_cache_limit(page, dpi_x, dpi_y, pdf::MAX_DECODED_IMAGE_BYTES)
    }

    fn new_xy_with_image_cache_limit(
        page: &'a PageOps,
        dpi_x: f64,
        dpi_y: f64,
        image_cache_limit: u64,
    ) -> Result<Self, RasterError> {
        let (width_px, height_px) = page_dimensions_xy_px(page, dpi_x, dpi_y)?;
        if !dimensions_within_limit(width_px, height_px) {
            return Err(RasterError::Dimensions {
                width_px,
                height_px,
            });
        }
        let mut images = HashMap::new();
        let mut cached_decoded_bytes = 0u64;
        for op in &page.ops {
            if let Op::Image(image_op) = op
                && !images.contains_key(&image_op.href)
            {
                let image = decode_image_brush(image_op)?;
                let image_bytes = decoded_image_bytes(&image)?;
                cached_decoded_bytes =
                    cached_decoded_bytes
                        .checked_add(image_bytes)
                        .ok_or_else(|| {
                            RasterError::Image("decoded image cache size overflow".to_owned())
                        })?;
                if cached_decoded_bytes > image_cache_limit {
                    return Err(RasterError::Image(format!(
                        "decoded image cache is {cached_decoded_bytes} bytes, over the {image_cache_limit}-byte total limit"
                    )));
                }
                images.insert(image_op.href.clone(), image);
            }
        }
        Ok(Self {
            page,
            images,
            width_px,
            height_px,
            dpi_x,
            dpi_y,
        })
    }

    /// Width of the whole page in device pixels.
    pub fn width_px(&self) -> u32 {
        self.width_px
    }

    /// Height of the whole page in device pixels.
    pub fn height_px(&self) -> u32 {
        self.height_px
    }

    /// Rasterize rows `y0_px..y1_px` of the page; `y1_px` is exclusive.
    pub fn rasterize_band(&mut self, y0_px: u32, y1_px: u32) -> Result<RasterImage, RasterError> {
        rasterize_page_band_xy_inner(
            self.page,
            self.dpi_x,
            self.dpi_y,
            y0_px,
            y1_px,
            Some(&self.images),
        )
    }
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
    let (r, g, b) = parse_hex_colour(text)?;
    Some(color(r, g, b, 255))
}

fn paint_color(text: &str) -> Result<Option<AlphaColor<Srgb>>, RasterError> {
    if text == "none" || text.is_empty() {
        Ok(None)
    } else {
        parse_hex_color(text)
            .map(Some)
            .ok_or_else(|| RasterError::Paint("invalid paint colour".to_owned()))
    }
}

fn set_op_transform(context: &mut RenderContext, base: Affine, matrix: &[f64; 6]) {
    context.set_transform(base * affine(matrix));
}

fn draw_op(
    context: &mut RenderContext,
    fonts: &mut pdf::Fonts,
    base: Affine,
    scene_y0_px: u32,
    page_height_px: u32,
    op: &Op,
    cached_images: Option<&HashMap<String, Image>>,
) -> Result<(), RasterError> {
    match op {
        Op::Rect(op) => draw_rect(context, base, scene_y0_px, page_height_px, op),
        Op::Path(op) => draw_path(context, base, scene_y0_px, page_height_px, op),
        Op::Image(op) => {
            if !image_intersects_scene(base, op, scene_y0_px, u32::from(context.height())) {
                return Ok(());
            }
            let brush = match cached_images.and_then(|images| images.get(&op.href)) {
                Some(image) => image.clone(),
                None => decode_image_brush(op)?,
            };
            draw_image(context, base, scene_y0_px, op, &brush)
        }
        Op::Text(op) => draw_text(context, fonts, base, scene_y0_px, page_height_px, op),
        Op::Clip(op) => {
            let clip = Rect::new(op.x, op.y, op.x + op.w, op.y + op.h);
            let transform = base * affine(&op.matrix);
            let quantized = quantized_flattened_fill_path(
                context,
                transform,
                &clip.to_path(0.0),
                scene_y0_px,
                page_height_px,
            );
            let draw_transform = *context.transform();
            context.set_transform(Affine::IDENTITY);
            context.push_clip_path(&quantized);
            context.set_transform(draw_transform);
            Ok(())
        }
        Op::PopClip => {
            context.pop_clip();
            Ok(())
        }
    }
}

fn draw_rect(
    context: &mut RenderContext,
    base: Affine,
    scene_y0_px: u32,
    page_height_px: u32,
    op: &crate::RectOp,
) -> Result<(), RasterError> {
    let transform = base * affine(&op.matrix);
    let rect = Rect::new(op.x, op.y, op.x + op.w, op.y + op.h);
    let fill = paint_color(&op.fill)?;
    let stroke = paint_color(&op.stroke)?;
    if let Some(fill) = fill {
        context.set_paint(fill);
        fill_rect_exact(context, transform, &rect, scene_y0_px, page_height_px);
    }
    if op.stroke_width > 0.0
        && let Some(stroke) = stroke
    {
        context.set_paint(stroke);
        let style = Stroke::new(op.stroke_width);
        quantized_stroke_path(
            context,
            transform,
            &rect.to_path(0.0),
            &style,
            scene_y0_px,
            page_height_px,
        );
    }
    Ok(())
}

fn draw_path(
    context: &mut RenderContext,
    base: Affine,
    scene_y0_px: u32,
    page_height_px: u32,
    op: &crate::PathOp,
) -> Result<(), RasterError> {
    let path = BezPath::from_svg(&op.d)
        .map_err(|_| RasterError::Paint("invalid path syntax".to_owned()))?;
    let transform = base * affine(&op.matrix);
    let fill = paint_color(&op.fill)?;
    let stroke = paint_color(&op.stroke)?;
    if let Some(fill) = fill {
        context.set_paint(fill);
        context.set_fill_rule(if op.fill_rule == "evenodd" {
            Fill::EvenOdd
        } else {
            Fill::NonZero
        });
        quantized_fill_path(context, transform, &path, scene_y0_px, page_height_px);
        context.set_fill_rule(Fill::NonZero);
    }
    if op.stroke_width > 0.0
        && let Some(stroke) = stroke
    {
        context.set_paint(stroke);
        let style = Stroke::new(op.stroke_width);
        quantized_stroke_path(
            context,
            transform,
            &path,
            &style,
            scene_y0_px,
            page_height_px,
        );
    }
    Ok(())
}

fn decode_image_brush(op: &crate::ImageOp) -> Result<Image, RasterError> {
    let Some((mime, bytes)) = decode_data_url(&op.href) else {
        return Err(RasterError::Image(
            "href is not an embedded data URL".to_owned(),
        ));
    };
    if !crate::ops::supported_image_mime(&mime) {
        return Err(RasterError::Image(format!(
            "unsupported data URL type {mime}"
        )));
    }
    let (width, height, _) =
        pdf::validate_image_bytes(&mime, &bytes).map_err(RasterError::Image)?;
    let decoded = image::load_from_memory(&bytes)
        .map_err(|error| RasterError::Image(error.to_string()))?
        .to_rgba8();
    if decoded.width() != width || decoded.height() != height {
        return Err(RasterError::Image(
            "decoded image dimensions changed after header validation".to_owned(),
        ));
    }
    let pixmap = Pixmap::from_parts(
        decoded.into_raw(),
        width as u16,
        height as u16,
        PixelMetadata::new(ImageAlphaType::Alpha, true),
    );
    Ok(Image {
        image: ImageSource::Pixmap(Arc::new(pixmap)),
        sampler: ImageSampler::default(),
    })
}

fn decoded_image_bytes(image: &Image) -> Result<u64, RasterError> {
    let ImageSource::Pixmap(pixmap) = &image.image else {
        return Err(RasterError::Image(
            "cached image is not a pixmap".to_owned(),
        ));
    };
    u64::from(pixmap.width())
        .checked_mul(u64::from(pixmap.height()))
        .and_then(|pixels| pixels.checked_mul(4))
        .ok_or_else(|| RasterError::Image("decoded image size overflow".to_owned()))
}

fn image_intersects_scene(
    base: Affine,
    op: &crate::ImageOp,
    scene_y0_px: u32,
    scene_height_px: u32,
) -> bool {
    let device_transform =
        Affine::translate((0.0, f64::from(scene_y0_px))) * base * affine(&op.matrix);
    let bbox = device_transform
        .transform_rect_bbox(Rect::new(op.x, op.y, op.x + op.w, op.y + op.h))
        .abs();
    let scene_y0 = f64::from(scene_y0_px);
    let scene_y1 = scene_y0 + f64::from(scene_height_px);
    bbox.y1 > scene_y0 && bbox.y0 < scene_y1
}

fn draw_image(
    context: &mut RenderContext,
    base: Affine,
    scene_y0_px: u32,
    op: &crate::ImageOp,
    brush: &Image,
) -> Result<(), RasterError> {
    let ImageSource::Pixmap(pixmap) = &brush.image else {
        return Err(RasterError::Image(
            "cached image is not a pixmap".to_owned(),
        ));
    };
    let width = u32::from(pixmap.width());
    let height = u32::from(pixmap.height());
    context.set_transform(quantized_scene_transform(
        base * affine(&op.matrix),
        scene_y0_px,
    ));
    context.set_paint(brush.clone());
    context.set_paint_transform(
        Affine::translate((op.x, op.y))
            * Affine::scale_non_uniform(op.w / f64::from(width), op.h / f64::from(height)),
    );
    context.fill_rect(&Rect::new(op.x, op.y, op.x + op.w, op.y + op.h));
    context.reset_paint_transform();
    Ok(())
}

struct QuantizingGlyphRenderer<'a> {
    inner: &'a mut RenderContext,
    scene_y0_px: u32,
    page_height_px: u32,
    transform: Affine,
}

fn shifted_whole_transform(transform: Affine, scene_y0_px: u32) -> Affine {
    let [a, b, c, d, e, f] = transform.as_coeffs();
    Affine::new([a, b, c, d, e, f + f64::from(scene_y0_px)])
}

fn quantized_scene_transform(transform: Affine, scene_y0_px: u32) -> Affine {
    let [a, b, c, d, e, f] = shifted_whole_transform(transform, scene_y0_px).as_coeffs();
    Affine::new([
        a,
        b,
        c,
        d,
        f64::from(e as f32),
        f64::from(f as f32) - f64::from(scene_y0_px),
    ])
}

fn full_page_cull(width: u16, page_height_px: u32) -> RectU16 {
    RectU16::new(0, 0, width, page_height_px.min(u32::from(u16::MAX)) as u16)
}

fn quantized_flattened_fill_path(
    context: &mut RenderContext,
    transform: Affine,
    path: &BezPath,
    scene_y0_px: u32,
    page_height_px: u32,
) -> BezPath {
    let whole_transform = shifted_whole_transform(transform, scene_y0_px);
    let cull_bbox = full_page_cull(context.width(), page_height_px);
    let mut lines = Vec::new();
    let mut flatten_ctx = FlattenCtx::default();
    vello_common::flatten::fill(
        context.render_settings().level,
        path,
        whole_transform,
        &mut lines,
        &mut flatten_ctx,
        cull_bbox,
    );
    flattened_lines_path(&lines, scene_y0_px)
}

fn quantized_fill_path(
    context: &mut RenderContext,
    transform: Affine,
    path: &BezPath,
    scene_y0_px: u32,
    page_height_px: u32,
) {
    let flattened =
        quantized_flattened_fill_path(context, transform, path, scene_y0_px, page_height_px);
    context.set_transform(Affine::IDENTITY);
    context.fill_path(&flattened);
}

fn quantized_stroke_path(
    context: &mut RenderContext,
    transform: Affine,
    path: &BezPath,
    stroke: &Stroke,
    scene_y0_px: u32,
    page_height_px: u32,
) {
    let whole_transform = shifted_whole_transform(transform, scene_y0_px);
    let cull_bbox = full_page_cull(context.width(), page_height_px);
    let mut lines = Vec::new();
    let mut flatten_ctx = FlattenCtx::default();
    let mut stroke_ctx = vello_cpu::kurbo::StrokeCtx::default();
    vello_common::flatten::stroke(
        context.render_settings().level,
        path,
        stroke,
        whole_transform,
        &mut lines,
        &mut flatten_ctx,
        &mut stroke_ctx,
        cull_bbox,
    );
    let flattened = flattened_lines_path(&lines, scene_y0_px);
    let fill_rule = *context.fill_rule();
    context.set_transform(Affine::IDENTITY);
    context.set_fill_rule(Fill::NonZero);
    context.fill_path(&flattened);
    context.set_fill_rule(fill_rule);
}

fn fill_rect_exact(
    context: &mut RenderContext,
    transform: Affine,
    rect: &Rect,
    scene_y0_px: u32,
    page_height_px: u32,
) {
    let [_, b, c, ..] = transform.as_coeffs();
    if b.abs() <= 1e-14 && c.abs() <= 1e-14 {
        let whole_transform = shifted_whole_transform(transform, scene_y0_px);
        let transformed = whole_transform.transform_rect_bbox(*rect).abs();
        let scene_offset = f64::from(scene_y0_px);
        let quantized = Rect::new(
            f64::from(transformed.x0 as f32),
            f64::from(transformed.y0 as f32) - scene_offset,
            f64::from(transformed.x1 as f32),
            f64::from(transformed.y1 as f32) - scene_offset,
        );
        context.set_transform(Affine::IDENTITY);
        context.fill_rect(&quantized);
    } else {
        quantized_fill_path(
            context,
            transform,
            &rect.to_path(0.0),
            scene_y0_px,
            page_height_px,
        );
    }
}

fn local_point(point: vello_common::flatten::Point, scene_y0_px: u32) -> vello_cpu::kurbo::Point {
    vello_cpu::kurbo::Point::new(
        f64::from(point.x),
        f64::from(point.y) - f64::from(scene_y0_px),
    )
}

fn flattened_lines_path(lines: &[vello_common::flatten::Line], scene_y0_px: u32) -> BezPath {
    let mut path = BezPath::new();
    let mut index = 0usize;
    while index < lines.len() {
        let start = lines[index].p0;
        path.move_to(local_point(start, scene_y0_px));
        let mut current = start;
        while index < lines.len() {
            let line = lines[index];
            if line.p0 != current {
                break;
            }
            current = line.p1;
            index += 1;
            if line.p1 == start {
                path.close_path();
                break;
            }
            path.line_to(local_point(line.p1, scene_y0_px));
        }
    }
    path
}

impl QuantizingGlyphRenderer<'_> {
    fn fill_quantized_path(&mut self, path: &BezPath) {
        let whole_transform = shifted_whole_transform(self.transform, self.scene_y0_px);
        let cull_bbox = RectU16::new(
            0,
            0,
            self.inner.width(),
            self.page_height_px.min(u32::from(u16::MAX)) as u16,
        );
        let mut lines = Vec::new();
        let mut flatten_ctx = FlattenCtx::default();
        vello_common::flatten::fill(
            self.inner.render_settings().level,
            path,
            whole_transform,
            &mut lines,
            &mut flatten_ctx,
            cull_bbox,
        );
        let flattened = flattened_lines_path(&lines, self.scene_y0_px);
        self.inner.set_transform(Affine::IDENTITY);
        self.inner.fill_path(&flattened);
    }
}

impl DrawSink for QuantizingGlyphRenderer<'_> {
    fn set_transform(&mut self, transform: Affine) {
        self.transform = transform;
    }

    fn set_paint(&mut self, paint: AtlasPaint) {
        self.inner.set_paint(paint);
    }

    fn set_paint_transform(&mut self, transform: Affine) {
        self.inner.set_paint_transform(transform);
    }

    fn fill_path(&mut self, path: &BezPath) {
        self.fill_quantized_path(path);
    }

    fn fill_rect(&mut self, rect: &Rect) {
        self.inner.set_transform(self.transform);
        self.inner.fill_rect(rect);
    }

    fn push_clip_layer(&mut self, clip: &BezPath) {
        self.inner.push_clip_layer(clip);
    }

    fn push_clip_path(&mut self, clip: &BezPath) {
        self.inner.push_clip_path(clip);
    }

    fn push_clip_rect(&mut self, clip: &Rect) {
        self.inner.push_clip_rect(clip);
    }

    fn push_blend_layer(&mut self, blend_mode: vello_cpu::peniko::BlendMode) {
        self.inner.push_blend_layer(blend_mode);
    }

    fn pop_layer(&mut self) {
        self.inner.pop_layer();
    }

    fn pop_clip_path(&mut self) {
        self.inner.pop_clip();
    }

    fn width(&self) -> u16 {
        self.inner.width()
    }

    fn height(&self) -> u16 {
        self.inner.height()
    }
}

impl GlyphRenderer for QuantizingGlyphRenderer<'_> {
    type SavedState = (RenderState, Affine);

    fn save_state(&mut self) -> Self::SavedState {
        (self.inner.save_current_state(), self.transform)
    }

    fn restore_state(&mut self, state: Self::SavedState) {
        self.inner.restore_state(state.0);
        self.transform = state.1;
    }

    fn stroke_path(&mut self, path: &BezPath) {
        self.inner.set_transform(self.transform);
        self.inner.stroke_path(path);
    }

    fn set_paint_image(&mut self, image: Image) {
        self.inner.set_paint(image);
    }

    fn set_tint(&mut self, tint: Option<Tint>) {
        self.inner.set_tint(tint);
    }

    fn get_context_color(&self) -> AlphaColor<Srgb> {
        match self.inner.paint() {
            PaintType::Solid(color) => *color,
            _ => color(0, 0, 0, 255),
        }
    }

    fn current_paint(&self) -> &PaintType {
        self.inner.paint()
    }

    fn atlas_image_source(&self, _atlas_slot: &AtlasSlot) -> ImageSource {
        unreachable!("the glyph atlas is disabled")
    }

    fn atlas_paint_transform(&self, _atlas_slot: &AtlasSlot) -> Affine {
        unreachable!("the glyph atlas is disabled")
    }
}

struct QuantizingGlyphBackend<'a> {
    context: &'a mut RenderContext,
    prep_cache: &'a mut GlyphPrepCache,
    scene_y0_px: u32,
    page_height_px: u32,
}

impl<'a> GlyphRunBackend<'a> for QuantizingGlyphBackend<'a> {
    fn atlas_cache(self, _enabled: bool) -> Self {
        self
    }

    fn fill_glyphs<Glyphs>(
        self,
        run: GlyphRun<'a>,
        glyphs: Glyphs,
    ) -> Result<(), glifo::GlyphRenderError>
    where
        Glyphs: Iterator<Item = Glyph> + Clone,
    {
        let Self {
            context,
            prep_cache,
            scene_y0_px,
            page_height_px,
        } = self;
        let mut glyph_run = run.build(glyphs, prep_cache.as_mut(), AtlasCacher::Disabled);
        let mut renderer = QuantizingGlyphRenderer {
            inner: context,
            scene_y0_px,
            page_height_px,
            transform: Affine::IDENTITY,
        };
        glyph_run.fill_glyphs(&mut renderer)
    }

    fn stroke_glyphs<Glyphs>(
        self,
        run: GlyphRun<'a>,
        glyphs: Glyphs,
    ) -> Result<(), glifo::GlyphRenderError>
    where
        Glyphs: Iterator<Item = Glyph> + Clone,
    {
        let Self {
            context,
            prep_cache,
            scene_y0_px,
            page_height_px,
        } = self;
        let mut glyph_run = run.build(glyphs, prep_cache.as_mut(), AtlasCacher::Disabled);
        let mut renderer = QuantizingGlyphRenderer {
            inner: context,
            scene_y0_px,
            page_height_px,
            transform: Affine::IDENTITY,
        };
        glyph_run.stroke_glyphs(&mut renderer)
    }

    fn render_decoration<Glyphs>(
        self,
        run: GlyphRun<'a>,
        glyphs: Glyphs,
        x_range: core::ops::RangeInclusive<f32>,
        baseline_y: f32,
        offset: f32,
        size: f32,
        buffer: f32,
    ) where
        Glyphs: Iterator<Item = Glyph> + Clone,
    {
        let Self {
            context,
            prep_cache,
            scene_y0_px,
            page_height_px,
        } = self;
        let mut glyph_run = run.build(glyphs, prep_cache.as_mut(), AtlasCacher::Disabled);
        let mut renderer = QuantizingGlyphRenderer {
            inner: context,
            scene_y0_px,
            page_height_px,
            transform: Affine::IDENTITY,
        };
        glyph_run.render_decoration(x_range, baseline_y, offset, size, buffer, &mut renderer);
    }
}

fn draw_text(
    context: &mut RenderContext,
    fonts: &mut pdf::Fonts,
    base: Affine,
    scene_y0_px: u32,
    page_height_px: u32,
    op: &crate::TextOp,
) -> Result<(), RasterError> {
    let paint = paint_color(&op.colour)?;
    if op.text.is_empty() {
        return Ok(());
    }
    let face = Face {
        family: op.face.clone(),
        weight: op.weight,
        italic: op.italic,
    };
    let fallback_face = pdf::Fonts::fallback_face(&face);
    fonts
        .load(&face)
        .map_err(|error| RasterError::Paint(error.to_string()))?;
    fonts
        .load(&fallback_face)
        .map_err(|error| RasterError::Paint(error.to_string()))?;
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
        let transform = base * affine(&op.matrix);
        let quantized = quantized_flattened_fill_path(
            context,
            transform,
            &clip.to_path(0.0),
            scene_y0_px,
            page_height_px,
        );
        let draw_transform = *context.transform();
        context.set_transform(Affine::IDENTITY);
        context.push_clip_path(&quantized);
        context.set_transform(draw_transform);
    }
    let Some(paint) = paint else {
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
            let transform = *context.transform();
            let paint_transform = *context.paint_transform();
            let mut prep_cache = GlyphPrepCache::default();
            glifo::GlyphRunBuilder::new(
                font_data.clone(),
                transform,
                paint_transform,
                QuantizingGlyphBackend {
                    context,
                    prep_cache: &mut prep_cache,
                    scene_y0_px,
                    page_height_px,
                },
            )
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::IDENTITY_MATRIX;

    const RED_1_PNG: &str = "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR4nGP4z8DwHwAFAAH/iZk9HQAAAABJRU5ErkJggg==";
    const BLUE_1_PNG: &str = "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR4nGNgYPj/HwADAgH/5ncLrgAAAABJRU5ErkJggg==";

    fn tiny_image(href: &str) -> Op {
        Op::Image(crate::ImageOp {
            href: href.to_owned(),
            x: 0.0,
            y: 0.0,
            w: 1.0,
            h: 1.0,
            matrix: IDENTITY_MATRIX,
        })
    }

    fn aligned_text_op() -> Op {
        Op::Text(crate::TextOp {
            face: "Arimo".to_owned(),
            size: 12.0,
            weight: 400,
            italic: false,
            x: 25.0,
            box_x: 0.0,
            box_y: 0.0,
            anchor_y: 50.0,
            anchor: crate::TextAnchor::Baseline,
            pivot: [0.0, 0.0],
            w: 25.0,
            h: 50.0,
            align: crate::TextAlign::Right,
            matrix: IDENTITY_MATRIX,
            spacing: crate::ops::TextSpacing {
                letter: 0.0,
                word: 0.0,
            },
            line_height: 12.0,
            wrap: false,
            clip: false,
            font_fallback: false,
            colour: "#000000".to_owned(),
            text: "mmmm".to_owned(),
        })
    }

    fn pixel(rgba: &[u8], width: usize, x: usize, y: usize) -> [u8; 4] {
        let offset = (y * width + x) * 4;
        rgba[offset..offset + 4].try_into().expect("RGBA pixel")
    }

    #[test]
    fn group_clip_clips_after_text_alignment() {
        let text = aligned_text_op();
        let clipped_page = PageOps {
            size_pt: [100.0, 80.0],
            ops: vec![
                Op::Clip(crate::ClipOp {
                    x: 0.0,
                    y: 0.0,
                    w: 20.0,
                    h: 45.0,
                    matrix: IDENTITY_MATRIX,
                }),
                text.clone(),
                Op::PopClip,
            ],
        };
        let unclipped_page = PageOps {
            size_pt: [100.0, 80.0],
            ops: vec![text],
        };
        let clipped = rasterize_page(&clipped_page, 72.0).expect("clipped raster");
        let unclipped = rasterize_page(&unclipped_page, 72.0).expect("unclipped raster");
        let width = clipped.width_px as usize;
        assert_eq!(width, 100);
        assert_eq!(clipped.height_px, 80);
        let mut inside_ink = 0usize;
        for y in 0..45usize {
            for x in 0..20usize {
                let clipped_pixel = pixel(&clipped.rgba, width, x, y);
                assert_eq!(
                    clipped_pixel,
                    pixel(&unclipped.rgba, width, x, y),
                    "clip changed aligned glyph geometry inside the clip at {x},{y}"
                );
                if clipped_pixel != [255, 255, 255, 255] {
                    inside_ink += 1;
                }
            }
            for x in 20..100usize {
                assert_eq!(
                    pixel(&clipped.rgba, width, x, y),
                    [255, 255, 255, 255],
                    "aligned glyph ink escaped the group clip at {x},{y}"
                );
            }
        }
        for y in 45..80usize {
            for x in 0..100usize {
                assert_eq!(
                    pixel(&clipped.rgba, width, x, y),
                    [255, 255, 255, 255],
                    "over-tall glyph ink escaped the group clip at {x},{y}"
                );
            }
        }
        assert!(
            inside_ink > 0,
            "partly visible right-aligned text must keep its ink inside the clip"
        );
    }

    #[test]
    fn page_image_cache_has_a_total_decoded_byte_cap() {
        let page = PageOps {
            size_pt: [10.0, 10.0],
            ops: vec![tiny_image(RED_1_PNG), tiny_image(BLUE_1_PNG)],
        };
        PageRasterizer::new_xy_with_image_cache_limit(&page, 72.0, 72.0, 8)
            .expect("two one-pixel RGBA images exactly fill an 8-byte cache");
        let error = match PageRasterizer::new_xy_with_image_cache_limit(&page, 72.0, 72.0, 7) {
            Err(error) => error,
            Ok(_) => panic!("the second image crosses the total cache cap"),
        };
        assert!(
            matches!(error, RasterError::Image(ref message) if message.contains("-byte total limit")),
            "{error}"
        );
    }
}
