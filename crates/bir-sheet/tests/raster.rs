//! The banded raster seam used by native print backends.

use std::collections::BTreeMap;

use bir_sheet::raster::{
    PageRasterizer, RasterError, rasterize_page, rasterize_page_band, rasterize_page_band_xy,
};
use bir_sheet::*;
use serde_json::json;

const TWO_PIXEL_PNG: &str = "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAIAAAACCAYAAABytg0kAAAAEklEQVR4nGP4z8DwHwyBNBgAAEnICff5q7YNAAAAAElFTkSuQmCC";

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
            "type": "image", "href": TWO_PIXEL_PNG, "x": 31.37, "y": 790.23, "w": 43.0, "h": 17.0,
            "matrix": IDENTITY_MATRIX,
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
        op(json!({
            "type": "text", "face": "Arimo", "size": 9.0,
            "weight": 400, "italic": false, "x": 230.17, "box_x": 230.17, "box_y": 812.23, "anchor_y": 820.37,
            "anchor": "baseline", "pivot": [0.0, 0.0], "w": 100.0, "h": 6.31,
            "align": "left", "matrix": IDENTITY_MATRIX,
            "spacing": {"letter": 0.0, "word": 0.0},
            "line_height": 10.0, "wrap": false, "clip": true, "colour": "#000000",
            "text": "CLIPPED EDGE",
        })),
        op(json!({
            "type": "path", "d": "M -30.0 818.73 L 620.0 818.73 L 620.0 850.0 L -30.0 850.0 Z",
            "fill": "#000000", "stroke": "none", "stroke_width": 0.0,
            "fill_rule": "nonzero", "matrix": IDENTITY_MATRIX,
        })),
    ]);
    let dpi = 300.0;
    let band_rows = 64;
    let whole = rasterize_page(&page, dpi).expect("whole page");
    assert_eq!(whole.rgba.len(), whole.byte_len());
    assert!(whole.rgba.as_chunks::<4>().0.iter().all(|px| px[3] == 255));

    let mut stitched = Vec::new();
    let mut bands = PageRasterizer::new(&page, dpi).expect("band rasterizer");
    let mut y0 = 0;
    while y0 < whole.height_px {
        let y1 = (y0 + band_rows).min(whole.height_px);
        let part = bands.rasterize_band(y0, y1).expect("band");
        assert_eq!(part.width_px, whole.width_px);
        assert_eq!(part.band_y0_px, y0);
        stitched.extend_from_slice(&part.rgba);
        y0 = y1;
    }
    assert_eq!(stitched, whole.rgba);
}

#[test]
fn non_square_dpi_scales_x_and_y_independently() {
    let page = PageOps {
        size_pt: [PAPER_WIDTH_PT, PAPER_HEIGHT_PT],
        ops: vec![op(json!({
            "type": "rect", "x": 72.0, "y": 72.0, "w": 72.0, "h": 72.0,
            "fill": "#000000", "stroke": "none", "stroke_width": 0.0,
            "matrix": IDENTITY_MATRIX,
        }))],
    };
    let dpi_x = 72.0;
    let dpi_y = 144.0;
    let height_px = (PAPER_HEIGHT_PT * dpi_y / 72.0).ceil() as u32;
    let raster = rasterize_page_band_xy(&page, dpi_x, dpi_y, 0, height_px).expect("raster");
    assert_eq!(
        raster.width_px,
        (PAPER_WIDTH_PT * dpi_x / 72.0).ceil() as u32
    );
    assert_eq!(raster.height_px, height_px);
    assert_eq!(raster.dpi_x, dpi_x);
    assert_eq!(raster.dpi_y, dpi_y);

    let px = |x: usize, y: usize| {
        let at = (y * raster.width_px as usize + x) * 4;
        raster.rgba[at..at + 3].iter().all(|channel| *channel < 10)
    };
    assert!(px(100, 200), "the 72pt square reaches x=100,y=200");
    assert!(
        !px(100, 100),
        "vertical scaling is independent, not the horizontal DPI"
    );
    assert!(
        !px(150, 200),
        "horizontal scaling is independent, not the vertical DPI"
    );
}

#[test]
fn short_hex_fill_paints_over_underlying_ink() {
    let page = PageOps {
        size_pt: [PAPER_WIDTH_PT, PAPER_HEIGHT_PT],
        ops: vec![
            op(json!({
                "type": "rect", "x": 20.0, "y": 20.0, "w": 10.0, "h": 10.0,
                "fill": "#000000", "stroke": "none", "stroke_width": 0.0,
                "matrix": IDENTITY_MATRIX,
            })),
            op(json!({
                "type": "rect", "x": 20.0, "y": 20.0, "w": 10.0, "h": 10.0,
                "fill": "#fff", "stroke": "none", "stroke_width": 0.0,
                "matrix": IDENTITY_MATRIX,
            })),
            op(json!({
                "type": "rect", "x": 40.0, "y": 20.0, "w": 10.0, "h": 10.0,
                "fill": "#000000", "stroke": "none", "stroke_width": 0.0,
                "matrix": IDENTITY_MATRIX,
            })),
            op(json!({
                "type": "rect", "x": 40.0, "y": 20.0, "w": 10.0, "h": 10.0,
                "fill": "#fff0", "stroke": "none", "stroke_width": 0.0,
                "matrix": IDENTITY_MATRIX,
            })),
        ],
    };
    let raster = rasterize_page(&page, 72.0).expect("raster");
    let at = (25 * raster.width_px as usize + 25) * 4;
    assert_eq!(&raster.rgba[at..at + 4], &[255, 255, 255, 255]);
    let transparent_at = (25 * raster.width_px as usize + 45) * 4;
    assert_eq!(
        &raster.rgba[transparent_at..transparent_at + 4],
        &[0, 0, 0, 255]
    );
}

#[test]
fn branch_digit_backing_covers_preprinted_zero_in_raster() {
    let fields = BTreeMap::from([(
        "frm1701:txtPg2I1BranchCode".to_string(),
        "00001".to_string(),
    )]);
    let sheet = embedded_sheet("1701-2018").expect("1701 sheet");
    let filled = fill_sheet(&sheet, &fields).expect("fill 1701 branch");
    let pages = layout(&filled).expect("layout 1701 branch");
    let mut backing_location = None;
    for (page_index, page) in pages.iter().enumerate() {
        for op_index in 0..page.ops.len().saturating_sub(1) {
            if let (Op::Rect(rect), Op::Text(text)) = (&page.ops[op_index], &page.ops[op_index + 1])
                && rect.fill == "#fff"
                && rect.w < 20.0
                && rect.h < 20.0
                && text.text == "1"
            {
                backing_location = Some((page_index, op_index, rect.clone()));
            }
        }
    }
    let (page_index, backing_index, backing) =
        backing_location.expect("the final branch digit backing");
    let page = &pages[page_index];
    let covered = rasterize_page(page, 72.0).expect("covered raster");
    let mut uncovered_page = page.clone();
    uncovered_page.ops.remove(backing_index);
    let uncovered = rasterize_page(&uncovered_page, 72.0).expect("uncovered raster");

    let pixel = |image: &bir_sheet::raster::RasterImage, x: usize, y: usize| -> [u8; 4] {
        let at = (y * image.width_px as usize + x) * 4;
        image.rgba[at..at + 4].try_into().expect("RGBA pixel")
    };
    let matrix = backing.matrix;
    let point = |x: f64, y: f64| {
        (
            matrix[0] * x + matrix[2] * y + matrix[4],
            matrix[1] * x + matrix[3] * y + matrix[5],
        )
    };
    let corners = [
        point(backing.x, backing.y),
        point(backing.x + backing.w, backing.y),
        point(backing.x, backing.y + backing.h),
        point(backing.x + backing.w, backing.y + backing.h),
    ];
    let x0 = corners
        .iter()
        .map(|point| point.0)
        .fold(f64::INFINITY, f64::min)
        .floor() as usize;
    let x1 = corners
        .iter()
        .map(|point| point.0)
        .fold(f64::NEG_INFINITY, f64::max)
        .ceil() as usize;
    let y0 = corners
        .iter()
        .map(|point| point.1)
        .fold(f64::INFINITY, f64::min)
        .floor() as usize;
    let y1 = corners
        .iter()
        .map(|point| point.1)
        .fold(f64::NEG_INFINITY, f64::max)
        .ceil() as usize;
    let mut covered_pixels = 0;
    for y in y0..y1 {
        for x in x0..x1 {
            let before = pixel(&uncovered, x, y);
            let after = pixel(&covered, x, y);
            if before[..3].iter().all(|channel| *channel < 30)
                && after[..3].iter().all(|channel| *channel > 250)
            {
                covered_pixels += 1;
            }
        }
    }
    assert!(
        covered_pixels > 0,
        "at least one preprinted zero pixel is white once the backing paints"
    );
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

#[test]
fn zero_six_one_nine_e_decimal_dots_render_through_the_fallback_font() {
    // 0619E uses small BLACK CIRCLE placeholders at the decimal point of each
    // amount comb. These positions are the sheet's own decimal rows, with
    // the sheet page transform applied in each op.
    let rows = [
        338.017265625,
        356.017265625,
        374.767265625,
        403.267265625,
        422.017265625,
        440.017265625,
        458.017265625,
        476.767265625,
        635.767265625,
        654.517265625,
        672.517265625,
        701.017265625,
    ];
    let page = PageOps {
        size_pt: [PAPER_WIDTH_PT, PAPER_HEIGHT_PT],
        ops: rows
            .iter()
            .map(|anchor_y| {
                op(json!({
                    "type": "text", "face": "Arimo", "size": 5.04,
                    "weight": 700, "italic": false, "x": 556.18, "box_x": 556.18,
                    "box_y": anchor_y - 5.04, "anchor_y": anchor_y,
                    "anchor": "baseline", "pivot": [0.0, 3.645], "w": 0.0, "h": 0.0,
                    "align": "left", "matrix": [0.94, 0.0, 0.0, 0.94, 10.0, 10.0],
                    "spacing": {"letter": 0.0, "word": 0.0},
                    "line_height": 5.04, "wrap": false, "clip": false, "colour": "#000000",
                    "text": "\u{25cf}",
                }))
            })
            .collect(),
    };
    let dpi = 300.0;
    let image = rasterize_page(&page, dpi).expect("fallback dot raster");
    let pixels = image.rgba.as_chunks::<4>().0;
    let px_per_pt = dpi / 72.0;
    let mut total_ink = 0usize;
    for anchor_y in rows {
        let center_x = ((0.94 * 556.18 + 10.0) * px_per_pt).round() as i32;
        let baseline_y = ((0.94 * anchor_y + 10.0) * px_per_pt).round() as i32;
        let x0 = center_x - (3.0 * px_per_pt) as i32;
        let x1 = center_x + (3.0 * px_per_pt) as i32;
        let y0 = baseline_y - (4.0 * px_per_pt) as i32;
        let y1 = baseline_y + (2.0 * px_per_pt) as i32;
        let mut ink = 0usize;
        for y in y0.max(0)..y1.min(image.height_px as i32) {
            for x in x0.max(0)..x1.min(image.width_px as i32) {
                let px = pixels[y as usize * image.width_px as usize + x as usize];
                if px[..3].iter().any(|channel| *channel < 200) {
                    ink += 1;
                }
            }
        }
        total_ink += ink;
        assert!(
            ink >= 20,
            "the decimal dot at anchor_y {anchor_y} is visible, got {ink} dark pixels"
        );
    }
    assert!(
        total_ink >= 12 * 20,
        "all twelve decimal dots are visible at print resolution, got {total_ink} dark pixels"
    );
}

#[test]
fn none_and_empty_text_colours_paint_nothing_in_the_raster() {
    for colour in ["none", ""] {
        let page = PageOps {
            size_pt: [PAPER_WIDTH_PT, PAPER_HEIGHT_PT],
            ops: vec![op(json!({
                "type": "text", "face": "Arimo", "size": 10.0,
                "weight": 400, "italic": false, "x": 30.0, "box_x": 30.0, "box_y": 40.0, "anchor_y": 50.0,
                "anchor": "baseline", "pivot": [0.0, 0.0], "w": 200.0, "h": 20.0,
                "align": "left", "matrix": IDENTITY_MATRIX,
                "spacing": {"letter": 0.0, "word": 0.0},
                "line_height": 12.0, "wrap": false, "clip": false, "colour": colour,
                "text": "INVISIBLE SAMPLE",
            }))],
        };
        let raster = rasterize_page(&page, 72.0).expect("raster");
        assert!(
            raster.rgba.iter().all(|byte| *byte == 255),
            "colour {colour:?} must leave the white paper untouched"
        );
    }
}

#[test]
fn shorthand_hex_colours_match_the_pdf_painter() {
    for (hex, expected) in [("#000", [0, 0, 0]), ("#f00", [255, 0, 0])] {
        let page = PageOps {
            size_pt: [PAPER_WIDTH_PT, PAPER_HEIGHT_PT],
            ops: vec![op(json!({
                "type": "rect", "x": 20.0, "y": 20.0, "w": 4.0, "h": 4.0,
                "fill": hex, "stroke": "none", "stroke_width": 0.0,
                "matrix": IDENTITY_MATRIX,
            }))],
        };
        let raster = rasterize_page(&page, 72.0).expect("raster");
        let x = 22usize;
        let y = 22usize;
        let at = (y * raster.width_px as usize + x) * 4;
        assert_eq!(&raster.rgba[at..at + 3], &expected, "{hex}");
    }

    let alpha_hex_page = PageOps {
        size_pt: [PAPER_WIDTH_PT, PAPER_HEIGHT_PT],
        ops: vec![op(json!({
            "type": "rect", "x": 20.0, "y": 20.0, "w": 4.0, "h": 4.0,
            "fill": "#0000", "stroke": "none", "stroke_width": 0.0,
            "matrix": IDENTITY_MATRIX,
        }))],
    };
    let error = rasterize_page(&alpha_hex_page, 72.0).expect_err("#RGBA is invalid input");
    assert!(
        matches!(error, RasterError::Paint(ref message) if message == "invalid paint colour"),
        "#RGBA is outside validation and the PDF painter's accepted hex forms: {error}"
    );
}

#[test]
fn overlarge_decoded_images_error_before_decoding() {
    // Only the PNG header is real here: dimension preflight must reject the
    // 576 MiB decoded size before the truncated pixel stream is read.
    let huge_header_png = "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAALuAAAC7gCAYAAABRRYzxAAAACUlEQVR4nGMAAAABAAFe/335AAAAAElFTkSuQmCC";
    let page = PageOps {
        size_pt: [PAPER_WIDTH_PT, PAPER_HEIGHT_PT],
        ops: vec![op(json!({
            "type": "image", "href": huge_header_png, "x": 20.0, "y": 20.0, "w": 40.0, "h": 40.0,
            "matrix": IDENTITY_MATRIX,
        }))],
    };
    let error = rasterize_page(&page, 72.0).expect_err("oversized decoded image");
    assert!(
        matches!(error, RasterError::Image(ref message) if message.contains("-byte limit")),
        "{error}"
    );

    let mismatched = huge_header_png.replacen("data:image/png;", "data:image/jpeg;", 1);
    let page = PageOps {
        size_pt: [PAPER_WIDTH_PT, PAPER_HEIGHT_PT],
        ops: vec![op(json!({
            "type": "image", "href": mismatched, "x": 20.0, "y": 20.0, "w": 40.0, "h": 40.0,
            "matrix": IDENTITY_MATRIX,
        }))],
    };
    let error = rasterize_page(&page, 72.0).expect_err("MIME/image mismatch");
    assert!(
        matches!(error, RasterError::Image(ref message) if message.contains("do not match")),
        "{error}"
    );
}

#[test]
fn malformed_colours_and_masked_path_errors_are_fail_closed() {
    for paint in ["fill", "stroke", "colour"] {
        let mut value = json!({
            "type": "rect", "x": 20.0, "y": 20.0, "w": 4.0, "h": 4.0,
            "fill": "#000000", "stroke": "none", "stroke_width": 0.0,
            "matrix": IDENTITY_MATRIX,
        });
        if paint == "colour" {
            value = json!({
                "type": "text", "face": "Arimo", "size": 10.0,
                "weight": 400, "italic": false, "x": 30.0, "box_x": 30.0, "box_y": 40.0, "anchor_y": 50.0,
                "anchor": "baseline", "pivot": [0.0, 0.0], "w": 200.0, "h": 20.0,
                "align": "left", "matrix": IDENTITY_MATRIX,
                "spacing": {"letter": 0.0, "word": 0.0},
                "line_height": 12.0, "wrap": false, "clip": false, "colour": "#000000",
                "text": "SAMPLE",
            });
        }
        value[paint] = json!("not-a-colour");
        let page = PageOps {
            size_pt: [PAPER_WIDTH_PT, PAPER_HEIGHT_PT],
            ops: vec![op(value)],
        };
        let error = rasterize_page(&page, 72.0).expect_err("malformed colour");
        assert!(
            matches!(error, RasterError::Paint(ref message) if message == "invalid paint colour"),
            "{paint}: {error}"
        );
    }

    let secretish_path = "M taxpayer-secret 0 L 10 10";
    let page = PageOps {
        size_pt: [PAPER_WIDTH_PT, PAPER_HEIGHT_PT],
        ops: vec![op(json!({
            "type": "path", "d": secretish_path,
            "fill": "#000000", "stroke": "none", "stroke_width": 0.0,
            "fill_rule": "nonzero", "matrix": IDENTITY_MATRIX,
        }))],
    };
    let error = rasterize_page(&page, 72.0).expect_err("malformed path");
    let message = error.to_string();
    assert!(message.contains("invalid path syntax"), "{message}");
    assert!(
        !message.contains("taxpayer-secret"),
        "path input must not leak into errors: {message}"
    );
}

#[test]
fn oversized_total_raster_bytes_are_rejected_before_allocation() {
    let page = PageOps {
        size_pt: [65_535.0, 65_535.0],
        ops: Vec::new(),
    };
    let error = rasterize_page(&page, 72.0).expect_err("huge page");
    assert!(matches!(error, RasterError::Dimensions { .. }));
}
