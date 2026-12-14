//! Rendered parity of the native painters.
//!
//! The PDF is rasterized by Poppler's `pdftoppm`; the same `PageOps` are
//! rasterized directly by `vello_cpu`. The two rasterizers antialias with
//! different coverage rules, so the test compares ink masks with a one-pixel
//! tolerance rather than requiring byte-identical pixels. Geometry, clipping,
//! font placement and large paint omissions cannot hide inside that tolerance.

use std::path::Path;
use std::process::Command;

use bir_sheet::pdf::{Fonts, write_pdf};
use bir_sheet::raster::rasterize_page;
use bir_sheet::*;
use serde_json::json;

fn op(value: serde_json::Value) -> Op {
    serde_json::from_value(value).expect("op")
}

fn parity_page() -> PageOps {
    PageOps {
        size_pt: [PAPER_WIDTH_PT, PAPER_HEIGHT_PT],
        ops: vec![
            op(json!({
                "type": "rect", "x": 30.0, "y": 30.0, "w": 150.0, "h": 55.0,
                "fill": "#d82828", "stroke": "#101010", "stroke_width": 2.0,
                "matrix": IDENTITY_MATRIX,
            })),
            op(json!({
                "type": "path", "d": "M 0 0 L 120 10 L 70 85 Z",
                "fill": "#28a050", "stroke": "#2030c8", "stroke_width": 1.5,
                "fill_rule": "nonzero", "matrix": [1.0, 0.0, 0.0, 1.0, 230.0, 30.0],
            })),
            op(json!({
                "type": "text", "face": "Arimo", "size": 16.0,
                "weight": 700, "italic": false, "x": 40.0, "box_x": 40.0, "box_y": 115.0,
                "anchor_y": 140.0, "anchor": "baseline", "pivot": [0.0, 0.0],
                "w": 260.0, "h": 32.0, "align": "left", "matrix": IDENTITY_MATRIX,
                "spacing": {"letter": 0.45, "word": 1.25},
                "line_height": 20.0, "wrap": false, "clip": true, "colour": "#101010",
                "text": "TAX 12345 VALUE",
            })),
            op(json!({
                "type": "text", "face": "Tinos", "size": 13.0,
                "weight": 400, "italic": true, "x": 260.0, "box_x": 40.0, "box_y": 165.0,
                "anchor_y": 190.0, "anchor": "baseline", "pivot": [0.0, 0.0],
                "w": 220.0, "h": 28.0, "align": "center", "matrix": IDENTITY_MATRIX,
                "spacing": {"letter": 0.2, "word": 0.8},
                "line_height": 17.0, "wrap": false, "clip": true, "colour": "#303030",
                "text": "Centered schedule text",
            })),
        ],
    }
}

fn ink_mask(rgba: &[u8], width: usize, height: usize) -> Vec<bool> {
    let mut mask = vec![false; width * height];
    for (index, px) in rgba.as_chunks::<4>().0.iter().enumerate() {
        // The paper is opaque white. Treat every visible non-near-white channel as ink;
        // antialiased fringe pixels count so the compared shape is the painted shape.
        mask[index] = px[3] > 0 && px[..3].iter().any(|channel| *channel < 250);
    }
    mask
}

fn dilate(mask: &[bool], width: usize, height: usize, radius: isize) -> Vec<bool> {
    let mut out = vec![false; mask.len()];
    for y in 0..height as isize {
        for x in 0..width as isize {
            if !mask[y as usize * width + x as usize] {
                continue;
            }
            for dy in -radius..=radius {
                for dx in -radius..=radius {
                    let xx = x + dx;
                    let yy = y + dy;
                    if xx >= 0 && xx < width as isize && yy >= 0 && yy < height as isize {
                        out[yy as usize * width + xx as usize] = true;
                    }
                }
            }
        }
    }
    out
}

fn covered(mask: &[bool], dilated_other: &[bool]) -> (usize, usize) {
    let ink = mask.iter().filter(|ink| **ink).count();
    let hit = mask
        .iter()
        .zip(dilated_other)
        .filter(|(ink, other)| **ink && **other)
        .count();
    (hit, ink)
}

fn bbox(mask: &[bool], width: usize, height: usize) -> Option<(usize, usize, usize, usize)> {
    let mut min_x = usize::MAX;
    let mut min_y = usize::MAX;
    let mut max_x = 0;
    let mut max_y = 0;
    let mut any = false;
    for y in 0..height {
        for x in 0..width {
            if mask[y * width + x] {
                any = true;
                min_x = min_x.min(x);
                min_y = min_y.min(y);
                max_x = max_x.max(x);
                max_y = max_y.max(y);
            }
        }
    }
    any.then_some((min_x, min_y, max_x, max_y))
}

fn write_poppler_png(pdf: &[u8], dir: &Path) -> Option<Vec<u8>> {
    let pdf_path = dir.join("parity.pdf");
    let prefix = dir.join("poppler");
    std::fs::write(&pdf_path, pdf).expect("write parity PDF");
    let status = Command::new("pdftoppm")
        .args(["-f", "1", "-singlefile", "-r", "72", "-png"])
        .arg(&pdf_path)
        .arg(&prefix)
        .status()
        .ok()?;
    if !status.success() {
        return None;
    }
    std::fs::read(dir.join("poppler.png")).ok()
}

fn common_size(a: (usize, usize), b: (usize, usize)) -> (usize, usize) {
    (a.0.min(b.0), a.1.min(b.1))
}

fn crop_rgba(
    rgba: &[u8],
    width: usize,
    height: usize,
    out_width: usize,
    out_height: usize,
) -> Vec<u8> {
    let mut out = Vec::with_capacity(out_width * out_height * 4);
    for y in 0..out_height.min(height) {
        let start = (y * width) * 4;
        let end = start + out_width.min(width) * 4;
        out.extend_from_slice(&rgba[start..end]);
    }
    out
}

#[test]
fn rasterized_native_pdf_matches_the_vello_raster_painter() {
    let page = parity_page();
    let pdf = write_pdf(std::slice::from_ref(&page), &mut Fonts::default()).expect("native PDF");
    let raster = rasterize_page(&page, 72.0).expect("vello raster");
    let temp = tempfile::tempdir().expect("temporary directory");
    let poppler_png = write_poppler_png(&pdf, temp.path())
        .expect("pdftoppm rasterizes the native PDF");
    let decoded = image::load_from_memory(&poppler_png)
        .expect("poppler PNG decodes")
        .to_rgba8();
    let poppler_size = (decoded.width() as usize, decoded.height() as usize);
    let raster_size = (raster.width_px as usize, raster.height_px as usize);
    let (width, height) = common_size(raster_size, poppler_size);
    assert!(
        width > 500 && height > 800,
        "A4 at 72dpi: raster {raster_size:?}, poppler {poppler_size:?}"
    );

    let raster_rgba = crop_rgba(&raster.rgba, raster_size.0, raster_size.1, width, height);
    let poppler_rgba = crop_rgba(
        decoded.as_raw(),
        poppler_size.0,
        poppler_size.1,
        width,
        height,
    );
    let raster_mask = ink_mask(&raster_rgba, width, height);
    let poppler_mask = ink_mask(&poppler_rgba, width, height);
    let raster_wide = dilate(&raster_mask, width, height, 1);
    let poppler_wide = dilate(&poppler_mask, width, height, 1);
    let (raster_hit, raster_ink) = covered(&raster_mask, &poppler_wide);
    let (poppler_hit, poppler_ink) = covered(&poppler_mask, &raster_wide);
    let raster_coverage = raster_hit as f64 / raster_ink.max(1) as f64;
    let poppler_coverage = poppler_hit as f64 / poppler_ink.max(1) as f64;
    let area_ratio = raster_ink as f64 / poppler_ink.max(1) as f64;
    let raster_box = bbox(&raster_mask, width, height).expect("raster ink");
    let poppler_box = bbox(&poppler_mask, width, height).expect("poppler ink");

    assert!(
        raster_coverage >= 0.96,
        "vello ink outside one pixel of the PDF ink: {raster_hit}/{raster_ink} covered ({raster_coverage:.4}), area ratio {area_ratio:.4}, boxes {raster_box:?} vs {poppler_box:?}"
    );
    assert!(
        poppler_coverage >= 0.96,
        "PDF ink outside one pixel of the vello ink: {poppler_hit}/{poppler_ink} covered ({poppler_coverage:.4}), area ratio {area_ratio:.4}, boxes {raster_box:?} vs {poppler_box:?}"
    );
    assert!(
        (0.93..=1.07).contains(&area_ratio),
        "ink area diverges: vello {raster_ink}, PDF {poppler_ink}, ratio {area_ratio:.4}"
    );
    let raster_edges = [raster_box.0, raster_box.1, raster_box.2, raster_box.3];
    let poppler_edges = [poppler_box.0, poppler_box.1, poppler_box.2, poppler_box.3];
    for (index, (raster_edge, poppler_edge)) in
        raster_edges.into_iter().zip(poppler_edges).enumerate()
    {
        let delta = raster_edge.abs_diff(poppler_edge);
        assert!(
            delta <= 2,
            "ink bounding boxes diverge by {delta}px at edge {index}: vello {raster_box:?}, PDF {poppler_box:?}"
        );
    }
}
