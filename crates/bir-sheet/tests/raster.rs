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
                "weight": 700, "italic": true, "x": 30.0, "anchor_y": 80.0,
                "anchor": "middle", "pivot": [0.0, 0.0], "w": 200.0, "h": 20.0,
                "align": "left", "matrix": IDENTITY_MATRIX,
                "spacing": {"letter": 0.0, "word": 0.0},
                "line_height": 12.0, "wrap": false, "colour": "#000000",
                "text": "SAMPLE VALUE",
            })),
        ],
    }
}

#[test]
fn banded_rasters_stitch_to_the_whole_page_byte_for_byte() {
    let page = page();
    let dpi = 150.0;
    let whole = rasterize_page(&page, dpi).expect("whole page");
    assert_eq!(whole.rgba.len(), whole.byte_len());
    assert!(whole.rgba.as_chunks::<4>().0.iter().all(|px| px[3] == 255));

    let third = whole.height_px / 3;
    let cuts = [0, third, third * 2, whole.height_px];
    let mut stitched = Vec::new();
    for band in cuts.windows(2) {
        let part = rasterize_page_band(&page, dpi, band[0], band[1]).expect("band");
        assert_eq!(part.width_px, whole.width_px);
        assert_eq!(part.band_y0_px, band[0]);
        stitched.extend_from_slice(&part.rgba);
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
