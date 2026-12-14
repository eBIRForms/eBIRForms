//! PDF oracle comparison harness used by native print lanes.
//!
//! The harness rasterizes both sides through the same pure-Rust PDF renderer,
//! searches a bounded translation, and reports the approved ink-difference
//! metrics. It deliberately compares visual output rather than PDF internals;
//! structural page/font facts are reported separately.

use hayro::hayro_interpret::InterpreterSettings;
use hayro::hayro_interpret::hayro_syntax::Pdf;
use hayro::hayro_interpret::util::TransformExt;
use hayro::kurbo::Affine;
use hayro::vello_cpu::color::palette::css::WHITE;
use hayro::vello_cpu::{Pixmap, RasterizerSettings, RenderContext, Resources, TargetInit};
use hayro::{RenderCache, RenderSettings, render_into};
use lopdf::{Document, Object};

/// Approved comparison thresholds.
pub const DEFAULT_MAX_OVER16_PERCENT: f64 = 8.0;
pub const DEFAULT_MAX_MEAN_DIFF: f64 = 12.0;
pub const DEFAULT_MAX_SHIFT_PX: i32 = 3;
pub const DEFAULT_DPI: f64 = 150.0;
pub const A4_WIDTH_PT: f64 = 595.28;
pub const A4_HEIGHT_PT: f64 = 841.89;
pub const A4_TOLERANCE_PT: f64 = 0.25;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CompareOptions {
    pub dpi: f64,
    pub max_shift_px: i32,
    /// Fractional steps per pixel. One means integer-pixel shifts; eight means
    /// the experimental eighth-pixel search used for WebKit placement analysis.
    pub subpixel_steps: i32,
    pub max_over16_percent: f64,
    pub max_mean_diff: f64,
}

impl Default for CompareOptions {
    fn default() -> Self {
        Self {
            dpi: DEFAULT_DPI,
            max_shift_px: DEFAULT_MAX_SHIFT_PX,
            subpixel_steps: 1,
            max_over16_percent: DEFAULT_MAX_OVER16_PERCENT,
            max_mean_diff: DEFAULT_MAX_MEAN_DIFF,
        }
    }
}

#[derive(Debug, thiserror::Error)]
pub enum CompareError {
    #[error("read {path}: {source}")]
    Io {
        path: String,
        source: std::io::Error,
    },
    #[error("parse PDF {name}: {reason}")]
    Pdf { name: String, reason: String },
    #[error("page {page} is missing in {name}")]
    MissingPage { name: &'static str, page: usize },
    #[error("render dimensions are too large: {width}x{height}px")]
    Dimensions { width: u32, height: u32 },
}

#[derive(Debug, Clone, PartialEq)]
pub struct PageReport {
    pub page: usize,
    pub width_pt: f64,
    pub height_pt: f64,
    pub a4: bool,
    pub over16_percent: f64,
    pub mean_diff: f64,
    pub shift_x_px: f64,
    pub shift_y_px: f64,
    pub pass: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct CompareReport {
    pub reference_pages: usize,
    pub native_pages: usize,
    pub page_count_match: bool,
    pub reference_fonts_embedded: bool,
    pub native_fonts_embedded: bool,
    pub pages: Vec<PageReport>,
    pub pass: bool,
}

pub fn compare_pdf_files(
    reference_path: &str,
    native_path: &str,
    options: CompareOptions,
) -> Result<CompareReport, CompareError> {
    let reference = std::fs::read(reference_path).map_err(|source| CompareError::Io {
        path: reference_path.to_owned(),
        source,
    })?;
    let native = std::fs::read(native_path).map_err(|source| CompareError::Io {
        path: native_path.to_owned(),
        source,
    })?;
    compare_pdf_bytes(&reference, &native, options)
}

pub fn compare_pdf_bytes(
    reference_bytes: &[u8],
    native_bytes: &[u8],
    options: CompareOptions,
) -> Result<CompareReport, CompareError> {
    let reference_document =
        Document::load_mem(reference_bytes).map_err(|error| CompareError::Pdf {
            name: "reference".to_owned(),
            reason: error.to_string(),
        })?;
    let native_document = Document::load_mem(native_bytes).map_err(|error| CompareError::Pdf {
        name: "native".to_owned(),
        reason: error.to_string(),
    })?;
    let reference_pdf = Pdf::new(reference_bytes.to_vec()).map_err(|error| CompareError::Pdf {
        name: "reference".to_owned(),
        reason: error.to_string(),
    })?;
    let native_pdf = Pdf::new(native_bytes.to_vec()).map_err(|error| CompareError::Pdf {
        name: "native".to_owned(),
        reason: error.to_string(),
    })?;

    let reference_pages = reference_pdf.pages().len();
    let native_pages = native_pdf.pages().len();
    let page_count_match = reference_pages == native_pages;
    let mut pages = Vec::new();
    if page_count_match {
        let reference_cache = RenderCache::new();
        let native_cache = RenderCache::new();
        let interpreter = InterpreterSettings::default();
        let render_settings = RenderSettings::default();
        for index in 0..reference_pages {
            let reference_page = &reference_pdf.pages()[index];
            let native_page = &native_pdf.pages()[index];
            let (width_pt, height_pt) = media_box_size(&native_document, index + 1)
                .unwrap_or_else(|| page_dimensions_pt(native_page));
            pages.push(compare_page(
                reference_page,
                native_page,
                &reference_cache,
                &native_cache,
                &interpreter,
                &render_settings,
                options,
                index + 1,
                width_pt,
                height_pt,
            )?);
        }
    }
    let pass = page_count_match
        && !pages.is_empty()
        && pages.iter().all(|page| page.pass)
        && fonts_embedded(&native_document)
        && pages.iter().all(|page| page.a4);
    Ok(CompareReport {
        reference_pages,
        native_pages,
        page_count_match,
        reference_fonts_embedded: fonts_embedded(&reference_document),
        native_fonts_embedded: fonts_embedded(&native_document),
        pass,
        pages,
    })
}

fn page_dimensions_pt(page: &hayro::hayro_syntax::page::Page<'_>) -> (f64, f64) {
    let (width, height) = page.render_dimensions();
    (f64::from(width), f64::from(height))
}

fn media_box_size(document: &Document, one_based_page: usize) -> Option<(f64, f64)> {
    let (_, page_id) = document
        .get_pages()
        .into_iter()
        .find(|(number, _)| *number as usize == one_based_page)?;
    let object = inherited_page_value(document, page_id, b"MediaBox")?;
    let object = match object {
        Object::Reference(reference) => document.get_object(*reference).ok()?,
        object => object,
    };
    let array = object.as_array().ok()?;
    if array.len() != 4 {
        return None;
    }
    let mut values = [0.0; 4];
    for (index, value) in array.iter().enumerate() {
        values[index] = object_number(document, value)?;
    }
    Some((values[2] - values[0], values[3] - values[1]))
}

fn inherited_page_value<'a>(
    document: &'a Document,
    mut object_id: lopdf::ObjectId,
    key: &[u8],
) -> Option<&'a Object> {
    for _ in 0..64 {
        let dictionary = document.get_dictionary(object_id).ok()?;
        if let Ok(value) = dictionary.get(key) {
            return Some(value);
        }
        object_id = dictionary.get(b"Parent").ok()?.as_reference().ok()?;
    }
    None
}

fn object_number(document: &Document, object: &Object) -> Option<f64> {
    match object {
        Object::Integer(value) => Some(*value as f64),
        Object::Real(value) => Some(f64::from(*value)),
        Object::Reference(reference) => {
            object_number(document, document.get_object(*reference).ok()?)
        }
        _ => None,
    }
}

fn fonts_embedded(document: &Document) -> bool {
    for object in document.objects.values() {
        let Object::Dictionary(dictionary) = object else {
            continue;
        };
        if dictionary.get(b"Type").ok().and_then(|x| x.as_name().ok()) != Some(b"Font") {
            continue;
        }
        let subtype = dictionary
            .get(b"Subtype")
            .ok()
            .and_then(|x| x.as_name().ok());
        if subtype == Some(b"Type3") {
            continue;
        }
        if subtype == Some(b"Type0") {
            if !type0_font_embedded(document, dictionary) {
                return false;
            }
            continue;
        }
        let Ok(descriptor) = dictionary.get(b"FontDescriptor") else {
            return false;
        };
        if !descriptor_has_font_file(document, descriptor, 0) {
            return false;
        }
    }
    // A drawing-only fixture has no font objects to embed; embedding is
    // vacuously satisfied. Real sheet output does carry font objects.
    true
}

fn type0_font_embedded(document: &Document, dictionary: &lopdf::Dictionary) -> bool {
    let Ok(descendants) = dictionary.get(b"DescendantFonts") else {
        return false;
    };
    let descendants = match descendants {
        Object::Reference(reference) => document.get_object(*reference).ok().unwrap_or(descendants),
        object => object,
    };
    let Ok(array) = descendants.as_array() else {
        return false;
    };
    !array.is_empty()
        && array.iter().all(|descendant| {
            let descendant = match descendant {
                Object::Reference(reference) => {
                    document.get_object(*reference).ok().unwrap_or(descendant)
                }
                object => object,
            };
            let Ok(descendant) = descendant.as_dict() else {
                return false;
            };
            let Ok(descriptor) = descendant.get(b"FontDescriptor") else {
                return false;
            };
            descriptor_has_font_file(document, descriptor, 0)
        })
}

fn descriptor_has_font_file(document: &Document, object: &Object, depth: usize) -> bool {
    if depth > 8 {
        return false;
    }
    let object = match object {
        Object::Reference(reference) => match document.get_object(*reference) {
            Ok(object) => object,
            Err(_) => return false,
        },
        object => object,
    };
    let Ok(dictionary) = object.as_dict() else {
        return false;
    };
    [b"FontFile".as_slice(), b"FontFile2", b"FontFile3"]
        .iter()
        .any(|key| dictionary.get(key).is_ok())
}

#[allow(clippy::too_many_arguments)]
fn compare_page<'a>(
    reference_page: &'a hayro::hayro_syntax::page::Page<'a>,
    native_page: &'a hayro::hayro_syntax::page::Page<'a>,
    reference_cache: &RenderCache<'a>,
    native_cache: &RenderCache<'a>,
    interpreter: &InterpreterSettings,
    render_settings: &RenderSettings,
    options: CompareOptions,
    page_number: usize,
    width_pt: f64,
    height_pt: f64,
) -> Result<PageReport, CompareError> {
    let scale = options.dpi / 72.0;
    let pad = f64::from(options.max_shift_px) + 2.0;
    let (reference_width, reference_height) = reference_page.render_dimensions();
    let (native_width, native_height) = native_page.render_dimensions();
    let width_px = (f64::from(reference_width.max(native_width)) * scale + pad * 2.0).ceil() as u32;
    let height_px =
        (f64::from(reference_height.max(native_height)) * scale + pad * 2.0).ceil() as u32;
    if width_px > u32::from(u16::MAX) || height_px > u32::from(u16::MAX) {
        return Err(CompareError::Dimensions {
            width: width_px,
            height: height_px,
        });
    }
    let reference = render_page(
        reference_page,
        reference_cache,
        interpreter,
        render_settings,
        scale,
        width_px,
        height_px,
        pad,
        pad,
    );
    let reference_luma = luma(&reference);
    let native_base = render_page(
        native_page,
        native_cache,
        interpreter,
        render_settings,
        scale,
        width_px,
        height_px,
        pad,
        pad,
    );
    let native_base_luma = luma(&native_base);

    let mut best: Option<(f64, f64, f64, f64)> = None;
    let steps = options.subpixel_steps.max(1);
    let limit = options.max_shift_px * steps;
    for iy in -limit..=limit {
        for ix in -limit..=limit {
            let dx = f64::from(ix) / f64::from(steps);
            let dy = f64::from(iy) / f64::from(steps);
            let native_luma = if dx.fract() == 0.0 && dy.fract() == 0.0 {
                shift_luma(
                    &native_base_luma,
                    width_px as usize,
                    height_px as usize,
                    dx as i32,
                    dy as i32,
                )
            } else {
                let native = render_page(
                    native_page,
                    native_cache,
                    interpreter,
                    render_settings,
                    scale,
                    width_px,
                    height_px,
                    pad + dx,
                    pad + dy,
                );
                luma(&native)
            };
            let (over16, mean) = metrics(&reference_luma, &native_luma);
            let candidate = (over16, mean, dx, dy);
            if best.is_none_or(|current| {
                candidate.0 < current.0 || (candidate.0 == current.0 && candidate.1 < current.1)
            }) {
                best = Some(candidate);
            }
        }
    }
    let (over16, mean, shift_x, shift_y) = best.expect("at least one shift");
    let a4 = (width_pt - A4_WIDTH_PT).abs() <= A4_TOLERANCE_PT
        && (height_pt - A4_HEIGHT_PT).abs() <= A4_TOLERANCE_PT;
    let pass = over16 <= options.max_over16_percent && mean <= options.max_mean_diff && a4;
    Ok(PageReport {
        page: page_number,
        width_pt,
        height_pt,
        a4,
        over16_percent: over16,
        mean_diff: mean,
        shift_x_px: shift_x,
        shift_y_px: shift_y,
        pass,
    })
}

#[allow(clippy::too_many_arguments)]
fn render_page<'a>(
    page: &'a hayro::hayro_syntax::page::Page<'a>,
    cache: &RenderCache<'a>,
    interpreter: &InterpreterSettings,
    render_settings: &RenderSettings,
    scale: f64,
    width_px: u32,
    height_px: u32,
    x_px: f64,
    y_px: f64,
) -> Pixmap {
    let mut context = RenderContext::new(width_px as u16, height_px as u16);
    let transform = Affine::translate((x_px, y_px))
        * Affine::scale_non_uniform(scale, scale)
        * page.initial_transform(true).to_kurbo();
    render_into(
        page,
        cache,
        interpreter,
        render_settings,
        &mut context,
        transform,
    );
    context.flush();
    let mut pixmap = Pixmap::new(context.width(), context.height());
    context.render_with(
        &mut pixmap,
        &mut Resources::default(),
        RasterizerSettings {
            target_init: TargetInit::Clear(WHITE),
            ..RasterizerSettings::default()
        },
    );
    pixmap
}

fn luma(pixmap: &Pixmap) -> Vec<u32> {
    pixmap
        .data()
        .iter()
        .map(|pixel| {
            (u32::from(pixel.r) * 299 + u32::from(pixel.g) * 587 + u32::from(pixel.b) * 114) / 1000
        })
        .collect()
}

fn shift_luma(base: &[u32], width: usize, height: usize, dx: i32, dy: i32) -> Vec<u32> {
    let mut shifted = vec![255u32; base.len()];
    for y in 0..height {
        let source_y = y as i32 - dy;
        if !(0..height as i32).contains(&source_y) {
            continue;
        }
        for x in 0..width {
            let source_x = x as i32 - dx;
            if (0..width as i32).contains(&source_x) {
                shifted[y * width + x] = base[source_y as usize * width + source_x as usize];
            }
        }
    }
    shifted
}

fn metrics(reference: &[u32], native: &[u32]) -> (f64, f64) {
    debug_assert_eq!(reference.len(), native.len());
    let mut over16 = 0usize;
    let mut sum = 0u64;
    for (&left, &right) in reference.iter().zip(native) {
        let diff = left.abs_diff(right);
        over16 += usize::from(diff > 16);
        sum += u64::from(diff);
    }
    let count = reference.len() as f64;
    (over16 as f64 * 100.0 / count, sum as f64 / count)
}

#[cfg(test)]
mod tests {
    use super::*;
    use bir_sheet::pdf::{Fonts, write_pdf};
    use bir_sheet::{IDENTITY_MATRIX, Op, PAPER_HEIGHT_PT, PAPER_WIDTH_PT, PageOps};

    fn rect(x: f64) -> Op {
        serde_json::from_value(serde_json::json!({
            "type": "rect", "x": x, "y": 100.0, "w": 300.0, "h": 500.0,
            "fill": "#000000", "stroke": "none", "stroke_width": 0.0,
            "matrix": IDENTITY_MATRIX,
        }))
        .unwrap()
    }

    fn fast_options() -> CompareOptions {
        CompareOptions {
            dpi: 36.0,
            max_shift_px: 1,
            ..CompareOptions::default()
        }
    }

    fn pdf(ops: Vec<Op>) -> Vec<u8> {
        write_pdf(
            &[PageOps {
                size_pt: [PAPER_WIDTH_PT, PAPER_HEIGHT_PT],
                ops,
            }],
            &mut Fonts::default(),
        )
        .unwrap()
    }

    #[test]
    fn identical_pdfs_pass_and_different_content_is_a_negative_control() {
        let reference = pdf(vec![rect(100.0)]);
        let same = reference.clone();
        let report = compare_pdf_bytes(&reference, &same, fast_options()).unwrap();
        assert!(report.pass, "{report:?}");
        assert!(report.native_fonts_embedded);
        assert_eq!(report.pages.len(), 1);
        assert!(report.pages[0].over16_percent < 0.001);

        let different = pdf(vec![rect(250.0)]);
        let negative = compare_pdf_bytes(&reference, &different, fast_options()).unwrap();
        assert!(!negative.pass, "{negative:?}");
        assert!(negative.pages[0].over16_percent > 1.0);
    }

    #[test]
    fn swapped_pages_are_a_wrong_page_negative_control() {
        let first = PageOps {
            size_pt: [PAPER_WIDTH_PT, PAPER_HEIGHT_PT],
            ops: vec![rect(80.0)],
        };
        let second = PageOps {
            size_pt: [PAPER_WIDTH_PT, PAPER_HEIGHT_PT],
            ops: vec![rect(250.0)],
        };
        let forward = write_pdf(&[first.clone(), second.clone()], &mut Fonts::default()).unwrap();
        let swapped = write_pdf(&[second, first], &mut Fonts::default()).unwrap();
        let report = compare_pdf_bytes(&forward, &swapped, fast_options()).unwrap();
        assert!(!report.pass);
        assert!(report.pages.iter().any(|page| !page.pass));
    }

    #[test]
    fn wrong_page_count_is_a_negative_control() {
        let one = pdf(vec![rect(100.0)]);
        let two = write_pdf(
            &[
                PageOps {
                    size_pt: [PAPER_WIDTH_PT, PAPER_HEIGHT_PT],
                    ops: vec![rect(100.0)],
                },
                PageOps {
                    size_pt: [PAPER_WIDTH_PT, PAPER_HEIGHT_PT],
                    ops: vec![rect(100.0)],
                },
            ],
            &mut Fonts::default(),
        )
        .unwrap();
        let report = compare_pdf_bytes(&one, &two, fast_options()).unwrap();
        assert!(!report.page_count_match);
        assert!(!report.pass);
    }
}
