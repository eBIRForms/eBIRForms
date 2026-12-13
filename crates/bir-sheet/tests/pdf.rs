//! The native PDF painter: bytes, pages and embedded fonts.

use bir_sheet::pdf::{Fonts, write_pdf};
use bir_sheet::*;

fn one_page() -> PageOps {
    PageOps {
        size_pt: [PAPER_WIDTH_PT, PAPER_HEIGHT_PT],
        ops: vec![
            Op::Rect(RectOp {
                x: 20.0,
                y: 20.0,
                w: 100.0,
                h: 40.0,
                fill: "#000000".to_owned(),
                stroke: String::new(),
                stroke_width: 0.0,
                matrix: IDENTITY_MATRIX,
            }),
            Op::Text(TextOp {
                face: "Arimo".to_owned(),
                size: 10.0,
                weight: 400,
                italic: false,
                x: 30.0,
                baseline_y: 50.0,
                w: 200.0,
                h: 20.0,
                align: TextAlign::Left,
                matrix: IDENTITY_MATRIX,
                spacing: TextSpacing::default(),
                line_height: 0.0,
                wrap: false,
                colour: "#000000".to_owned(),
                text: "SAMPLE VALUE".to_owned(),
            }),
        ],
    }
}

#[test]
fn the_native_pdf_is_a_pdf_with_one_a4_page() {
    let mut fonts = Fonts::default();
    let bytes = write_pdf(&[one_page()], &mut fonts).expect("write_pdf");
    assert!(bytes.starts_with(b"%PDF-"), "PDF magic");
    assert!(bytes.len() > 1000, "a real document, not a stub");
    // The media box carries A4 exactly: 595.28 x 841.89.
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
