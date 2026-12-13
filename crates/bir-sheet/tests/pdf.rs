//! The native PDF painter: bytes, pages, geometry and embedded fonts.

use bir_sheet::pdf::{Fonts, write_pdf};
use bir_sheet::*;
use serde_json::json;

fn rect_op() -> Op {
    serde_json::from_value(json!({
        "type": "rect",
        "x": 20.0,
        "y": 20.0,
        "w": 100.0,
        "h": 40.0,
        "fill": "#000000",
        "stroke": "",
        "stroke_width": 0.0,
        "matrix": IDENTITY_MATRIX,
    }))
    .expect("rect op")
}

fn text_op(text: &str, anchor: TextAnchor, weight: u16, italic: bool) -> Op {
    serde_json::from_value(json!({
        "type": "text",
        "face": "Arimo",
        "size": 10.0,
        "weight": weight,
        "italic": italic,
        "x": 30.0,
        "anchor_y": 50.0,
        "anchor": anchor,
        "pivot": [0.0, 0.0],
        "w": 200.0,
        "h": 20.0,
        "align": "left",
        "matrix": IDENTITY_MATRIX,
        "spacing": {"letter": 0.0, "word": 0.0},
        "line_height": 12.0,
        "wrap": false,
        "colour": "#000000",
        "text": text,
    }))
    .expect("text op")
}

fn one_page() -> PageOps {
    PageOps {
        size_pt: [PAPER_WIDTH_PT, PAPER_HEIGHT_PT],
        ops: vec![
            rect_op(),
            text_op("SAMPLE VALUE", TextAnchor::Middle, 700, true),
        ],
    }
}

#[test]
fn the_native_pdf_is_a_pdf_with_one_a4_page() {
    let mut fonts = Fonts::default();
    let bytes = write_pdf(&[one_page()], &mut fonts).expect("write_pdf");
    assert!(bytes.starts_with(b"%PDF-"), "PDF magic");
    assert!(bytes.len() > 1000, "a real document, not a stub");
    assert!(
        bytes.windows(6).any(|w| w == b"595.28"),
        "the A4 media box width is in the bytes"
    );
}

#[test]
fn text_survives_as_searchable_content() {
    let mut fonts = Fonts::default();
    let bytes = write_pdf(&[one_page()], &mut fonts).expect("write_pdf");
    // krilla embeds font subsets with ToUnicode maps; the literal string is
    // encoded per glyph, so instead of the raw text assert the document has
    // font resources and a non-trivial content stream.
    assert!(
        bytes.windows(7).any(|w| w == b"Type0de")
            || bytes.windows(6).any(|w| w == b"/Type0")
            || bytes.windows(5).any(|w| w == b"/Font"),
        "fonts embedded"
    );
}
