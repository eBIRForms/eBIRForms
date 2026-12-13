//! The banded raster seam used by native print backends.

use bir_sheet::raster::{RasterError, rasterize_page, rasterize_page_band};
use bir_sheet::*;
use serde_json::json;

fn op(value: serde_json::Value) -> Op {
    serde_json::from_value(value).expect("op")
}

fn page() -> PageOps {
    PageOps {
        size_pt: [PAPER_WIDTH_PT, PAPER_HEIGHT_PT],
        ops: vec![
            op(json!({
                "type": "rect", "x": 20.0, "y": 20.0, "w": 100.0, "h": 40.0,
                "fill": "#000000", "stroke": "#ff0000", "stroke_width": 1.0,
                "matrix": IDENTITY_MATRIX,
            })),
            op(json!({
                "type": "path", "d": "M 0 0 L 100 80 L 30 90 Z",
                "fill": "#00ff00", "stroke": "#0000ff", "stroke_width": 0.5,
                "fill_rule": "nonzero", "matrix": IDENTITY_MATRIX,
            })),
            op(json!({
                "type": "text", "face": "Arimo", "size": 10.0,
                "weight": 700, "italic": true, "x": 30.0, "box_x": 30.0, "box_y": 70.0, "anchor_y": 80.0,
                "anchor": "middle", "pivot": [0.0, 0.0], "w": 200.0, "h": 20.0,
                "align": "left", "matrix": IDENTITY_MATRIX,
                "spacing": {"letter": 0.0, "word": 0.0},
                "line_height": 12.0, "wrap": false, "clip": true, "colour": "#000000",
                "text": "SAMPLE VALUE",
            })),
        ],
    }
}

#[test]
fn banded_rasters_stitch_to_the_whole_page_byte_for_byte() {
    let mut page = page();
    // Deep fractional edges reproduce the large-coordinate cancellation that
    // banding must not introduce; 64-row bands at 300 dpi are the print case.
    page.ops.extend([
        op(json!({
            "type": "rect", "x": 10.37, "y": 790.19, "w": 500.0, "h": 0.37,
            "fill": "#000000", "stroke": "none", "stroke_width": 0.0,
            "matrix": IDENTITY_MATRIX,
        })),
        op(json!({
            "type": "path", "d": "M 20.31 805.73 L 520.31 805.73 L 520.31 806.10 L 20.31 806.10 Z",
            "fill": "#000000", "stroke": "none", "stroke_width": 0.0,
            "fill_rule": "nonzero", "matrix": IDENTITY_MATRIX,
        })),
        op(json!({
            "type": "text", "face": "Arimo", "size": 9.0,
            "weight": 400, "italic": false, "x": 30.17, "box_x": 30.17, "box_y": 810.13, "anchor_y": 820.37,
            "anchor": "baseline", "pivot": [0.0, 0.0], "w": 200.0, "h": 10.0,
            "align": "left", "matrix": IDENTITY_MATRIX,
            "spacing": {"letter": 0.0, "word": 0.0},
            "line_height": 10.0, "wrap": false, "clip": false, "colour": "#000000",
            "text": "DEEP BAND EDGE",
        })),
    ]);
    let dpi = 300.0;
    let band_rows = 64;
    let whole = rasterize_page(&page, dpi).expect("whole page");
    assert_eq!(whole.rgba.len(), whole.byte_len());
    assert!(whole.rgba.as_chunks::<4>().0.iter().all(|px| px[3] == 255));

    let mut stitched = Vec::new();
    let mut y0 = 0;
    while y0 < whole.height_px {
        let y1 = (y0 + band_rows).min(whole.height_px);
        let part = rasterize_page_band(&page, dpi, y0, y1).expect("band");
        assert_eq!(part.width_px, whole.width_px);
        assert_eq!(part.band_y0_px, y0);
        stitched.extend_from_slice(&part.rgba);
        y0 = y1;
    }
    assert_eq!(stitched, whole.rgba);
}

#[test]
fn invalid_bands_are_errors() {
    let page = page();
    let whole = rasterize_page(&page, 150.0).expect("whole page");
    let error = rasterize_page_band(&page, 150.0, whole.height_px, whole.height_px)
        .expect_err("empty band");
    assert!(matches!(error, RasterError::InvalidBand { .. }));
    assert!(rasterize_page(&page, 0.0).is_err());
}

fn text_page(clip: bool, box_x: f64, box_y: f64) -> PageOps {
    aligned_text_page("left", 30.0, clip, box_x, box_y)
}

fn aligned_text_page(align: &str, x: f64, clip: bool, box_x: f64, box_y: f64) -> PageOps {
    PageOps {
        size_pt: [PAPER_WIDTH_PT, PAPER_HEIGHT_PT],
        ops: vec![op(json!({
            "type": "text", "face": "Arimo", "size": 20.0,
            "weight": 400, "italic": false, "x": x, "box_x": box_x, "box_y": box_y, "anchor_y": 50.0,
            "anchor": "baseline", "pivot": [0.0, 0.0], "w": 200.0, "h": 10.0,
            "align": align, "matrix": IDENTITY_MATRIX,
            "spacing": {"letter": 0.0, "word": 0.0},
            "line_height": 20.0, "wrap": false, "clip": clip, "colour": "#000000",
            "text": "SAMPLE VALUE",
        }))],
    }
}

fn ink_pixels(page: &PageOps) -> usize {
    rasterize_page(page, 72.0)
        .expect("raster")
        .rgba
        .as_chunks::<4>()
        .0
        .iter()
        .filter(|px| px[..3].iter().any(|channel| *channel < 250))
        .count()
}

#[test]
fn clip_is_explicit_and_box_y_positions_the_clip() {
    let clipped_away = ink_pixels(&text_page(true, 30.0, 0.0));
    let unclipped = ink_pixels(&text_page(false, 30.0, 0.0));
    let clipped_in = ink_pixels(&text_page(true, 30.0, 45.0));
    assert_eq!(
        clipped_away, 0,
        "clip=true clips glyphs outside box_y..box_y+h"
    );
    assert!(
        unclipped > 100,
        "clip=false paints the same run despite the box"
    );
    assert!(
        clipped_in > 100,
        "moving box_y over the baseline admits the same run: clipped_in={clipped_in}, unclipped={unclipped}"
    );
}

#[test]
fn clip_box_x_is_the_left_edge_for_left_center_and_right() {
    for (align, x) in [("left", 30.0), ("center", 130.0), ("right", 230.0)] {
        let admitted = ink_pixels(&aligned_text_page(align, x, true, 30.0, 45.0));
        let clipped_away = ink_pixels(&aligned_text_page(align, x, true, 500.0, 45.0));
        assert!(
            admitted > 100,
            "{align}: a box_x over the glyphs admits ink, got {admitted}"
        );
        assert_eq!(
            clipped_away, 0,
            "{align}: moving box_x away clips the whole run independently of the alignment anchor"
        );
    }
}
