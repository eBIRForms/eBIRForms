//! PDF oracle comparison harness used by native print lanes.
//!
//! The harness rasterizes both sides through the same pure-Rust PDF renderer,
//! searches a bounded translation, and reports the approved ink-difference
//! metrics. It deliberately compares visual output rather than PDF internals;
//! structural page/font facts are reported separately.

use std::collections::{BTreeMap, BTreeSet};

use hayro::hayro_interpret::InterpreterSettings;
use hayro::hayro_interpret::hayro_syntax::Pdf;
use hayro::hayro_interpret::util::TransformExt;
use hayro::kurbo::Affine;
use hayro::vello_cpu::color::palette::css::WHITE;
use hayro::vello_cpu::{
    Pixmap, RasterizerSettings, RenderContext, RenderSettings as VelloRenderSettings, Resources,
    TargetInit,
};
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

#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize)]
pub struct CompareOptions {
    pub dpi: f64,
    pub max_shift_px: i32,
    /// Fractional steps per pixel. One means integer-pixel shifts; eight means
    /// the experimental eighth-pixel search used for WebKit placement analysis.
    pub subpixel_steps: i32,
    pub max_over16_percent: f64,
    pub max_mean_diff: f64,
    /// Worker count for the exhaustive metric search. Zero uses available
    /// parallelism; batch runs set one because they parallelize samples instead.
    pub metrics_workers: usize,
}

impl Default for CompareOptions {
    fn default() -> Self {
        Self {
            dpi: DEFAULT_DPI,
            max_shift_px: DEFAULT_MAX_SHIFT_PX,
            subpixel_steps: 1,
            max_over16_percent: DEFAULT_MAX_OVER16_PERCENT,
            max_mean_diff: DEFAULT_MAX_MEAN_DIFF,
            metrics_workers: 0,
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

#[derive(Debug, Clone, PartialEq, serde::Serialize)]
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

#[derive(Debug, Clone, PartialEq, serde::Serialize)]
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
    let reference_needs_fonts = document_has_text_operators(&reference_document);
    let reference_fonts_embedded = fonts_embedded(&reference_document, reference_needs_fonts);
    let native_fonts_embedded = fonts_embedded(&native_document, reference_needs_fonts)
        && text_pages_have_font_resources(&reference_document, &native_document);
    let pass = page_count_match
        && !pages.is_empty()
        && pages.iter().all(|page| page.pass)
        && native_fonts_embedded
        && pages.iter().all(|page| page.a4);
    Ok(CompareReport {
        reference_pages,
        native_pages,
        page_count_match,
        reference_fonts_embedded,
        native_fonts_embedded,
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

fn page_has_text_operators(document: &Document, page_id: lopdf::ObjectId) -> bool {
    document
        .get_page_content(page_id)
        .map(|content| {
            content
                .split(|byte| {
                    byte.is_ascii_whitespace() || matches!(byte, b'[' | b']' | b'(' | b')')
                })
                .any(|token| matches!(token, b"BT" | b"Tj" | b"TJ"))
        })
        .unwrap_or(false)
}

fn document_has_text_operators(document: &Document) -> bool {
    document
        .get_pages()
        .into_iter()
        .any(|(_, page_id)| page_has_text_operators(document, page_id))
}

fn dereference<'a>(document: &'a Document, object: &'a Object) -> &'a Object {
    match object {
        Object::Reference(reference) => document.get_object(*reference).unwrap_or(object),
        object => object,
    }
}

fn page_has_font_resource(document: &Document, page_id: lopdf::ObjectId) -> bool {
    let Some(resources) = inherited_page_value(document, page_id, b"Resources") else {
        return false;
    };
    let Ok(resources) = dereference(document, resources).as_dict() else {
        return false;
    };
    let Ok(fonts) = resources.get(b"Font") else {
        return false;
    };
    dereference(document, fonts)
        .as_dict()
        .map(|fonts| !fonts.is_empty())
        .unwrap_or(false)
}

fn text_pages_have_font_resources(reference: &Document, native: &Document) -> bool {
    let native_pages = native.get_pages();
    for (page_number, reference_page_id) in reference.get_pages() {
        if !page_has_text_operators(reference, reference_page_id) {
            continue;
        }
        let Some(native_page_id) = native_pages.get(&page_number).copied() else {
            return false;
        };
        if !page_has_font_resource(native, native_page_id) {
            return false;
        }
    }
    true
}

fn fonts_embedded(document: &Document, require_fonts: bool) -> bool {
    let mut font_objects = 0usize;
    for object in document.objects.values() {
        let Object::Dictionary(dictionary) = object else {
            continue;
        };
        if dictionary.get(b"Type").ok().and_then(|x| x.as_name().ok()) != Some(b"Font") {
            continue;
        }
        font_objects += 1;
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
    // A drawing-only fixture has no font objects to embed. When the oracle
    // contains text, though, a zero-font native PDF has failed closed rather
    // than vacuously passing the embedding check.
    !require_fonts || font_objects > 0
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

    let steps = options.subpixel_steps.max(1);
    let mut phases = BTreeSet::new();
    let mut shifts = Vec::new();
    let limit = options.max_shift_px * steps;
    for ny in -limit..=limit {
        for nx in -limit..=limit {
            let integer_x = nx.div_euclid(steps);
            let integer_y = ny.div_euclid(steps);
            let phase_x = nx.rem_euclid(steps);
            let phase_y = ny.rem_euclid(steps);
            phases.insert((phase_x, phase_y));
            shifts.push((nx, ny, integer_x, integer_y, phase_x, phase_y));
        }
    }

    let mut shifts_by_phase: BTreeMap<(i32, i32), Vec<_>> = BTreeMap::new();
    for shift in &shifts {
        shifts_by_phase
            .entry((shift.4, shift.5))
            .or_default()
            .push(*shift);
    }

    // Fractional displacement changes antialiasing, so fractional phases are
    // rendered lazily. A quarter-pixel lattice is searched first, then the
    // eighth-pixel phases adjacent to its winner. That usually proves a passing
    // shift after 25 or fewer renders instead of 64. If it does not pass, the
    // remaining phases are rendered and the search becomes exhaustive, so a
    // failure is never caused by the staged search.
    let mut phase_lumas: BTreeMap<(i32, i32), Vec<u8>> = BTreeMap::new();
    let render_phase =
        |phase_x: i32, phase_y: i32, phase_lumas: &mut BTreeMap<(i32, i32), Vec<u8>>| {
            phase_lumas.entry((phase_x, phase_y)).or_insert_with(|| {
                let native = render_page(
                    native_page,
                    native_cache,
                    interpreter,
                    render_settings,
                    scale,
                    width_px,
                    height_px,
                    pad + f64::from(phase_x) / f64::from(steps),
                    pad + f64::from(phase_y) / f64::from(steps),
                );
                luma(&native)
            });
        };

    let coarse_stride = if steps > 1 { 2 } else { 1 };
    let mut evaluated = Vec::new();
    let mut seen = BTreeSet::new();
    for (phase_x, phase_y) in phases
        .iter()
        .copied()
        .filter(|(phase_x, phase_y)| phase_x % coarse_stride == 0 && phase_y % coarse_stride == 0)
    {
        render_phase(phase_x, phase_y, &mut phase_lumas);
        for shift in &shifts_by_phase[&(phase_x, phase_y)] {
            if seen.insert((shift.0, shift.1)) {
                evaluated.push(*shift);
            }
        }
    }
    let coarse_best = best_shift(
        &reference_luma,
        &phase_lumas,
        width_px as usize,
        height_px as usize,
        &evaluated,
        options.metrics_workers,
        options.max_shift_px as usize + 2,
    );

    let center_x = coarse_best.nx.rem_euclid(steps);
    let center_y = coarse_best.ny.rem_euclid(steps);
    let mut refined_phases = BTreeSet::new();
    for offset_y in -1..=1 {
        for offset_x in -1..=1 {
            refined_phases.insert((
                (center_x + offset_x).rem_euclid(steps),
                (center_y + offset_y).rem_euclid(steps),
            ));
        }
    }
    for (phase_x, phase_y) in refined_phases {
        render_phase(phase_x, phase_y, &mut phase_lumas);
        for shift in &shifts_by_phase[&(phase_x, phase_y)] {
            if seen.insert((shift.0, shift.1)) {
                evaluated.push(*shift);
            }
        }
    }
    let mut best = best_shift(
        &reference_luma,
        &phase_lumas,
        width_px as usize,
        height_px as usize,
        &evaluated,
        options.metrics_workers,
        options.max_shift_px as usize + 2,
    );

    if best.over16 > options.max_over16_percent || best.mean > options.max_mean_diff {
        for (phase_x, phase_y) in phases {
            render_phase(phase_x, phase_y, &mut phase_lumas);
            for shift in &shifts_by_phase[&(phase_x, phase_y)] {
                if seen.insert((shift.0, shift.1)) {
                    evaluated.push(*shift);
                }
            }
        }
        best = best_shift(
            &reference_luma,
            &phase_lumas,
            width_px as usize,
            height_px as usize,
            &evaluated,
            options.metrics_workers,
            options.max_shift_px as usize + 2,
        );
    }
    let over16 = best.over16;
    let mean = best.mean;
    let shift_x = f64::from(best.nx) / f64::from(steps);
    let shift_y = f64::from(best.ny) / f64::from(steps);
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
    let mut context = RenderContext::new_with(
        width_px as u16,
        height_px as u16,
        VelloRenderSettings {
            num_threads: 0,
            ..VelloRenderSettings::default()
        },
    );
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

fn luma(pixmap: &Pixmap) -> Vec<u8> {
    pixmap
        .data()
        .iter()
        .map(|pixel| {
            ((u32::from(pixel.r) * 299 + u32::from(pixel.g) * 587 + u32::from(pixel.b) * 114)
                / 1000) as u8
        })
        .collect()
}

#[derive(Clone, Copy, Debug)]
struct ShiftCandidate {
    over16: f64,
    mean: f64,
    nx: i32,
    ny: i32,
}

fn better_candidate(left: ShiftCandidate, right: ShiftCandidate) -> bool {
    left.over16
        .total_cmp(&right.over16)
        .then(left.mean.total_cmp(&right.mean))
        .then((left.nx.abs() + left.ny.abs()).cmp(&(right.nx.abs() + right.ny.abs())))
        .then(left.nx.cmp(&right.nx))
        .then(left.ny.cmp(&right.ny))
        .is_lt()
}

fn best_shift(
    reference: &[u8],
    phase_lumas: &BTreeMap<(i32, i32), Vec<u8>>,
    width: usize,
    height: usize,
    shifts: &[(i32, i32, i32, i32, i32, i32)],
    metrics_workers: usize,
    border: usize,
) -> ShiftCandidate {
    let workers = if metrics_workers == 0 {
        std::thread::available_parallelism()
            .map(|count| count.get())
            .unwrap_or(1)
    } else {
        metrics_workers
    }
    .min(shifts.len());
    let chunk_size = shifts.len().div_ceil(workers);
    std::thread::scope(|scope| {
        let mut handles = Vec::new();
        for chunk in shifts.chunks(chunk_size) {
            handles.push(scope.spawn(move || {
                let mut local: Option<ShiftCandidate> = None;
                for &(nx, ny, integer_x, integer_y, phase_x, phase_y) in chunk {
                    let native = &phase_lumas[&(phase_x, phase_y)];
                    let (over16, mean) = metrics_shifted(
                        reference, native, width, height, integer_x, integer_y, border,
                    );
                    let candidate = ShiftCandidate {
                        over16,
                        mean,
                        nx,
                        ny,
                    };
                    if local.is_none_or(|current| better_candidate(candidate, current)) {
                        local = Some(candidate);
                    }
                }
                local.expect("non-empty shift chunk")
            }));
        }
        let mut best: Option<ShiftCandidate> = None;
        for handle in handles {
            let candidate = handle.join().expect("shift worker panicked");
            if best.is_none_or(|current| better_candidate(candidate, current)) {
                best = Some(candidate);
            }
        }
        best.expect("at least one shift")
    })
}

/// Compare the overlapping pixels for an integer translation. Positive dx/dy
/// move native ink right/down. The comparison canvas carries a white margin two
/// pixels wider than the maximum shift, so pixels outside the overlap are white
/// on both sides and contribute zero to both aggregates.
fn metrics_shifted(
    reference: &[u8],
    native: &[u8],
    width: usize,
    height: usize,
    dx: i32,
    dy: i32,
    border: usize,
) -> (f64, f64) {
    debug_assert_eq!(reference.len(), native.len());
    debug_assert_eq!(reference.len(), width * height);
    let copy_width = width.saturating_sub(dx.unsigned_abs() as usize);
    let copy_height = height.saturating_sub(dy.unsigned_abs() as usize);
    if copy_width <= border * 2 || copy_height <= border * 2 {
        return (100.0, 255.0);
    }
    let reference_x = dx.max(0) as usize;
    let native_x = (-dx).max(0) as usize;
    let reference_y = dy.max(0) as usize;
    let native_y = (-dy).max(0) as usize;
    let mut over16 = 0usize;
    let mut sum = 0u64;
    let inner_width = copy_width - border * 2;
    let inner_height = copy_height - border * 2;
    for row in border..copy_height - border {
        let reference_start = (reference_y + row) * width + reference_x + border;
        let native_start = (native_y + row) * width + native_x + border;
        let reference_row = &reference[reference_start..reference_start + inner_width];
        let native_row = &native[native_start..native_start + inner_width];
        let mut row_over16 = 0u32;
        let mut row_sum = 0u32;
        for (&left, &right) in reference_row.iter().zip(native_row) {
            let diff = left.abs_diff(right);
            row_over16 += u32::from(diff > 16);
            row_sum += u32::from(diff);
        }
        over16 += row_over16 as usize;
        sum += u64::from(row_sum);
    }
    let count = (inner_width * inner_height) as f64;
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

    fn text_op() -> Op {
        serde_json::from_value(serde_json::json!({
            "type": "text",
            "face": "Arimo",
            "size": 10.0,
            "weight": 400,
            "italic": false,
            "x": 20.0,
            "box_x": 20.0,
            "box_y": 40.0,
            "anchor_y": 50.0,
            "anchor": "baseline",
            "pivot": [0.0, 0.0],
            "w": 200.0,
            "h": 20.0,
            "align": "left",
            "matrix": IDENTITY_MATRIX,
            "spacing": {"letter": 0.0, "word": 0.0},
            "line_height": 12.0,
            "wrap": false,
            "clip": true,
            "colour": "#000000",
            "text": "CAPTION"
        }))
        .expect("text op")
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
    fn metrics_exclude_the_comparison_border() {
        let width = 20;
        let height = 10;
        let border = 2;
        let reference = vec![0u8; width * height];
        let mut native = vec![0u8; width * height];
        native[0] = 255;
        let (over16, mean) = metrics_shifted(&reference, &native, width, height, 0, 0, border);
        assert_eq!((over16, mean), (0.0, 0.0));

        native[border * width + border] = 255;
        let (over16, mean) = metrics_shifted(&reference, &native, width, height, 0, 0, border);
        let page_pixels = ((width - border * 2) * (height - border * 2)) as f64;
        assert_eq!(over16, 100.0 / page_pixels);
        assert_eq!(mean, 255.0 / page_pixels);
    }

    #[test]
    fn a_text_oracle_requires_font_objects_in_the_native_pdf() {
        let reference = pdf(vec![text_op()]);
        assert!(document_has_text_operators(
            &Document::load_mem(&reference).expect("reference parses")
        ));
        let drawing_only = pdf(vec![rect(100.0)]);
        let report = compare_pdf_bytes(&reference, &drawing_only, fast_options()).unwrap();
        assert!(!report.native_fonts_embedded, "{report:?}");
        assert!(!report.pass, "{report:?}");

        let with_text = reference.clone();
        let report = compare_pdf_bytes(&reference, &with_text, fast_options()).unwrap();
        assert!(report.native_fonts_embedded, "{report:?}");
    }

    #[test]
    fn subpixel_search_renders_the_fractional_phase() {
        let reference = pdf(vec![rect(100.0)]);
        let native = pdf(vec![rect(101.0)]);
        let options = CompareOptions {
            subpixel_steps: 8,
            ..fast_options()
        };
        let report = compare_pdf_bytes(&reference, &native, options).unwrap();
        assert!(report.pass, "{report:?}");
        assert_eq!(report.pages.len(), 1);
        assert!(
            (report.pages[0].shift_x_px + 0.5).abs() < 0.01,
            "expected a -0.5 px shift, got {report:?}"
        );

        let integer = compare_pdf_bytes(
            &reference,
            &native,
            CompareOptions {
                subpixel_steps: 1,
                ..fast_options()
            },
        )
        .unwrap();
        assert!(
            report.pages[0].mean_diff <= integer.pages[0].mean_diff,
            "subpixel {report:?} was worse than integer {integer:?}"
        );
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
