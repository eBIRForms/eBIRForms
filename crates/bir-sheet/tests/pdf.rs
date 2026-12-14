//! The native PDF painter: bytes, pages, geometry, text and embedded fonts.

use bir_sheet::pdf::{Fonts, PdfError, write_pdf};
use bir_sheet::*;
use lopdf::Document;
use serde_json::json;

fn text_pdf(anchor: TextAnchor, align: TextAlign, weight: u16, italic: bool) -> Vec<u8> {
    text_pdf_at(anchor, align, weight, italic, 120.0)
}

fn text_pdf_at(anchor: TextAnchor, align: TextAlign, weight: u16, italic: bool, x: f64) -> Vec<u8> {
    text_pdf_result_at(anchor, align, weight, italic, x, "SAMPLE VALUE").expect("write_pdf")
}

fn text_pdf_result_at(
    anchor: TextAnchor,
    align: TextAlign,
    weight: u16,
    italic: bool,
    x: f64,
    text: &str,
) -> Result<Vec<u8>, PdfError> {
    text_pdf_result_with_face(anchor, align, weight, italic, x, "Arimo", text)
}

fn text_pdf_result_with_face(
    anchor: TextAnchor,
    align: TextAlign,
    weight: u16,
    italic: bool,
    x: f64,
    face: &str,
    text: &str,
) -> Result<Vec<u8>, PdfError> {
    let align = match align {
        TextAlign::Left => "left",
        TextAlign::Center => "center",
        TextAlign::Right => "right",
        TextAlign::Justify => "justify",
        _ => unreachable!("future alignment is outside this test"),
    };
    let anchor = match anchor {
        TextAnchor::Baseline => "baseline",
        TextAnchor::Middle => "middle",
        _ => unreachable!("future anchor is outside this test"),
    };
    let op: Op = serde_json::from_value(json!({
        "type": "text",
        "face": face,
        "size": 10.0,
        "weight": weight,
        "italic": italic,
        "x": x,
        "box_x": 20.0,
        "box_y": 40.0,
        "anchor_y": 50.0,
        "anchor": anchor,
        "pivot": [0.0, 0.0],
        "w": 200.0,
        "h": 20.0,
        "align": align,
        "matrix": IDENTITY_MATRIX,
        "spacing": {"letter": 0.0, "word": 0.0},
        "line_height": 12.0,
        "wrap": false,
        "clip": true,
        "colour": "#000000",
        "text": text,
    }))
    .expect("text op");
    let page = PageOps {
        size_pt: [PAPER_WIDTH_PT, PAPER_HEIGHT_PT],
        ops: vec![op],
    };
    write_pdf(&[page], &mut Fonts::default())
}

fn a4_test_page() -> PageOps {
    PageOps {
        size_pt: [PAPER_WIDTH_PT, PAPER_HEIGHT_PT],
        ops: Vec::new(),
    }
}

fn inherited_page_value<'a>(
    document: &'a Document,
    mut object_id: lopdf::ObjectId,
    key: &[u8],
) -> Option<&'a lopdf::Object> {
    for _ in 0..64 {
        let dictionary = document.get_dictionary(object_id).ok()?;
        if let Ok(value) = dictionary.get(key) {
            return Some(value);
        }
        object_id = dictionary.get(b"Parent").ok()?.as_reference().ok()?;
    }
    None
}

fn object_number(document: &Document, object: &lopdf::Object) -> Option<f64> {
    match object {
        lopdf::Object::Integer(value) => Some(*value as f64),
        lopdf::Object::Real(value) => Some(f64::from(*value)),
        lopdf::Object::Reference(reference) => {
            object_number(document, document.get_object(*reference).ok()?)
        }
        _ => None,
    }
}

fn media_box(document: &Document, page_id: lopdf::ObjectId) -> [f64; 4] {
    let object = inherited_page_value(document, page_id, b"MediaBox").expect("inherited MediaBox");
    let object = match object {
        lopdf::Object::Reference(reference) => {
            document.get_object(*reference).expect("MediaBox object")
        }
        object => object,
    };
    let array = object.as_array().expect("MediaBox array");
    assert_eq!(array.len(), 4, "MediaBox coordinate count");
    let mut coordinates = [0.0; 4];
    for (index, coordinate) in array.iter().enumerate() {
        coordinates[index] =
            object_number(document, coordinate).expect("numeric MediaBox coordinate");
    }
    coordinates
}

fn content_and_document(bytes: &[u8]) -> (Document, String) {
    let document = Document::load_mem(bytes).expect("native PDF parses");
    let (_, page_id) = document.get_pages().into_iter().next().expect("one page");
    let content = document
        .get_page_content(page_id)
        .expect("page content decompresses");
    (
        document,
        String::from_utf8(content).expect("content stream is UTF-8"),
    )
}

fn text_matrix(content: &str) -> [f64; 6] {
    let before = &content[..content.find("Tm").expect("text matrix")];
    let values: Vec<f64> = before
        .split_whitespace()
        .rev()
        .take(6)
        .map(|part| part.parse::<f64>().expect("matrix number"))
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .collect();
    values.try_into().expect("six matrix numbers")
}

#[test]
fn the_native_pdf_is_a_pdf_with_one_exact_a4_page() {
    let bytes = text_pdf(TextAnchor::Baseline, TextAlign::Left, 400, false);
    assert!(bytes.starts_with(b"%PDF-"), "PDF magic");
    let document = Document::load_mem(&bytes).expect("native PDF parses");
    assert_eq!(document.get_pages().len(), 1);
    assert!(
        bytes.windows(6).any(|w| w == b"595.28"),
        "the A4 media box width is in the bytes"
    );
    assert!(
        bytes.windows(6).any(|w| w == b"841.89"),
        "the A4 media box height is in the bytes"
    );
}

#[test]
fn every_page_media_box_is_exact_a4() {
    let bytes = write_pdf(
        &[a4_test_page(), a4_test_page(), a4_test_page()],
        &mut Fonts::default(),
    )
    .expect("write_pdf");
    let exact_box = b"/MediaBox[0 0 595.28 841.89]";
    let serialized_boxes = bytes
        .windows(exact_box.len())
        .filter(|part| *part == exact_box)
        .count();
    assert_eq!(
        serialized_boxes, 3,
        "every serialized page MediaBox uses the exact A4 decimal dimensions"
    );
    let document = Document::load_mem(&bytes).expect("native PDF parses");
    assert_eq!(document.get_pages().len(), 3);
    for (_, page_id) in document.get_pages() {
        let coordinates = media_box(&document, page_id);
        let width = coordinates[2] - coordinates[0];
        let height = coordinates[3] - coordinates[1];
        assert!(
            (width - 595.28).abs() <= 0.00005,
            "MediaBox width {width} in {coordinates:?}"
        );
        assert!(
            (height - 841.89).abs() <= 0.00005,
            "MediaBox height {height} in {coordinates:?}"
        );
    }
}

#[test]
fn pdf_output_flips_the_y_down_contract_into_pdf_user_space_once() {
    let bytes = text_pdf(TextAnchor::Baseline, TextAlign::Left, 400, false);
    let (_, content) = content_and_document(&bytes);
    assert!(
        content.starts_with("q 1 0 0 -1 0 841.89 cm"),
        "krilla's single page-root y-flip is present: {content:?}"
    );
    assert_eq!(
        text_matrix(&content),
        [1.0, 0.0, 0.0, -1.0, 120.0, 50.0],
        "a baseline anchor lands at its untransformed contract coordinates"
    );
}

#[test]
fn middle_anchor_uses_font_metrics_not_the_baseline() {
    let bytes = text_pdf(TextAnchor::Middle, TextAlign::Left, 400, false);
    let (_, content) = content_and_document(&bytes);
    let matrix = text_matrix(&content);
    assert_eq!(matrix[4], 120.0);
    assert!(
        matrix[5] > 52.0 && matrix[5] < 55.0,
        "middle anchor is centered from ascent/descent, got {}",
        matrix[5]
    );
}

#[test]
fn horizontal_alignments_share_one_center() {
    let left = text_pdf(TextAnchor::Baseline, TextAlign::Left, 400, false);
    let center = text_pdf(TextAnchor::Baseline, TextAlign::Center, 400, false);
    let right = text_pdf(TextAnchor::Baseline, TextAlign::Right, 400, false);
    let left_x = text_matrix(&content_and_document(&left).1)[4];
    let center_x = text_matrix(&content_and_document(&center).1)[4];
    let right_x = text_matrix(&content_and_document(&right).1)[4];
    assert!(
        (center_x - left_x - (right_x - center_x)).abs() < 0.01,
        "center is halfway between left and right glyph starts: {left_x} {center_x} {right_x}"
    );
    assert!(center_x < 120.0 && right_x < center_x);
}

#[test]
fn text_is_selectable_and_fonts_are_embedded() {
    let bytes = text_pdf(TextAnchor::Baseline, TextAlign::Left, 700, true);
    let (document, content) = content_and_document(&bytes);
    assert!(content.contains("BT"), "text operators are present");
    let mut has_font_file = false;
    let mut has_to_unicode = false;
    let mut has_italic_arimo = false;
    for object in document.objects.values() {
        let Ok(dictionary) = object.as_dict() else {
            continue;
        };
        has_font_file |= dictionary.has(b"FontFile2") || dictionary.has(b"FontFile3");
        has_to_unicode |= dictionary.has(b"ToUnicode");
        if let Ok(name) = dictionary.get(b"BaseFont").and_then(|name| name.as_name()) {
            has_italic_arimo |= name
                .windows(b"Arimo-Italic".len())
                .any(|part| part == b"Arimo-Italic");
        }
    }
    assert!(has_font_file, "font program embedded");
    assert!(has_to_unicode, "ToUnicode map makes text selectable");
    assert!(has_italic_arimo, "the italic vendored face was selected");
}

#[test]
fn arimo_and_tinos_are_embedded_as_subset_fonts() {
    for (face, expected_name) in [("Arimo", b"Arimo-Regular"), ("Tinos", b"Tinos-Regular")] {
        let bytes = text_pdf_result_with_face(
            TextAnchor::Baseline,
            TextAlign::Left,
            400,
            false,
            120.0,
            face,
            "SAMPLE VALUE",
        )
        .expect("write_pdf");
        let (document, _) = content_and_document(&bytes);
        let mut found_subset = false;
        for object in document.objects.values() {
            let Ok(dictionary) = object.as_dict() else {
                continue;
            };
            let Ok(name) = dictionary.get(b"BaseFont").and_then(|name| name.as_name()) else {
                continue;
            };
            let Some(split) = name.iter().position(|byte| *byte == b'+') else {
                continue;
            };
            let (subset, base) = name.split_at(split);
            found_subset |= subset.len() == 6
                && subset.iter().all(u8::is_ascii_uppercase)
                && base[1..] == expected_name[..];
        }
        assert!(found_subset, "{face} is embedded as a subset font");
    }
}

#[test]
fn black_circle_falls_back_to_an_embedded_symbols_font() {
    let bytes = text_pdf_result_at(
        TextAnchor::Baseline,
        TextAlign::Left,
        700,
        false,
        120.0,
        "0\u{25cf}00",
    )
    .expect("the vendored fallback covers U+25CF");
    let document = Document::load_mem(&bytes).expect("fallback PDF parses");
    let font_files = document
        .objects
        .values()
        .filter(|object| {
            object.as_dict().is_ok_and(|dictionary| {
                dictionary.has(b"FontFile2") || dictionary.has(b"FontFile3")
            })
        })
        .count();
    assert!(
        font_files >= 2,
        "primary and fallback font programs are embedded in the PDF"
    );
    let (_, content) = content_and_document(&bytes);
    assert!(
        content.matches("BT").count() >= 2,
        "primary and fallback glyphs are painted as separate same-baseline runs: {content:?}"
    );
}

#[test]
fn a_missing_glyph_is_an_error_not_dropped_text() {
    let error = text_pdf_result_at(
        TextAnchor::Baseline,
        TextAlign::Left,
        400,
        false,
        120.0,
        "VALUE \u{4e2d}",
    )
    .expect_err("the vendored Latin faces do not contain this glyph");
    assert!(matches!(error, PdfError::MissingGlyph));
    let debug = format!("{error:?}");
    assert!(
        !debug.contains('\u{4e2d}') && !debug.contains("4e2d") && !debug.contains("4E2D"),
        "missing-glyph diagnostics do not carry taxpayer characters: {debug}"
    );
}

#[test]
fn clip_is_explicit_in_the_pdf_content_stream() {
    let clipped = text_pdf(TextAnchor::Baseline, TextAlign::Left, 400, false);
    let (_, clipped_content) = content_and_document(&clipped);
    assert!(
        clipped_content.contains("W\nn"),
        "clip=true writes a clip path"
    );

    let unclipped_json = json!({
        "type": "text",
        "face": "Arimo",
        "size": 10.0,
        "weight": 400,
        "italic": false,
        "x": 120.0,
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
        "clip": false,
        "colour": "#000000",
        "text": "SAMPLE VALUE",
    });
    let op: Op = serde_json::from_value(unclipped_json).expect("unclipped text op");
    let page = PageOps {
        size_pt: [PAPER_WIDTH_PT, PAPER_HEIGHT_PT],
        ops: vec![op],
    };
    let unclipped = write_pdf(&[page], &mut Fonts::default()).expect("unclipped PDF");
    let (_, unclipped_content) = content_and_document(&unclipped);
    assert!(
        !unclipped_content.contains("W\nn"),
        "clip=false leaves the run unclipped even with a positive box"
    );
}

#[test]
fn clip_box_x_is_the_left_edge_for_left_center_and_right() {
    for (align, x) in [
        (TextAlign::Left, 20.0),
        (TextAlign::Center, 120.0),
        (TextAlign::Right, 220.0),
    ] {
        let clipped = text_pdf_at(TextAnchor::Baseline, align, 400, false, x);
        let (_, content) = content_and_document(&clipped);
        assert!(
            content.contains("20 801.89 m 220 801.89 l"),
            "{align:?} clips at [box_x, box_y, w, h], not at the alignment anchor: {content:?}"
        );
    }
}

#[test]
fn unknown_font_families_are_errors() {
    let error = text_pdf_result_with_face(
        TextAnchor::Baseline,
        TextAlign::Left,
        400,
        false,
        120.0,
        "Arial",
        "SAMPLE VALUE",
    )
    .expect_err("only the vendored Arimo and Tinos families are supported");
    assert!(matches!(error, PdfError::UnsupportedFontFamily { .. }));
}

fn one_path_pdf(d: &str) -> Result<Vec<u8>, PdfError> {
    let op: Op = serde_json::from_value(json!({
        "type": "path",
        "d": d,
        "fill": "#000000",
        "stroke": "",
        "stroke_width": 0.0,
        "fill_rule": "nonzero",
        "matrix": IDENTITY_MATRIX,
    }))
    .expect("path op");
    let page = PageOps {
        size_pt: [PAPER_WIDTH_PT, PAPER_HEIGHT_PT],
        ops: vec![op],
    };
    write_pdf(&[page], &mut Fonts::default())
}

#[test]
fn svg_smooth_and_arc_commands_are_supported_and_malformed_paths_error() {
    one_path_pdf("M 10 10 C 20 10 20 20 30 20 S 40 30 50 30 T 60 40 Z")
        .expect("smooth cubic and quadratic commands are supported");
    one_path_pdf("M 10 10 A 5 5 0 0 1 30 30 Z").expect("SVG arcs are supported");
    let error = one_path_pdf("M 10 10 L 20").expect_err("short line data is malformed");
    assert!(matches!(error, PdfError::InvalidPath(_)));
    let error = one_path_pdf("M 10 10 X 20 20").expect_err("unknown commands are rejected");
    assert!(matches!(error, PdfError::InvalidPath(_)));
}

fn rect_pdf(stroke: &str, stroke_width: f64) -> Vec<u8> {
    let op: Op = serde_json::from_value(json!({
        "type": "rect",
        "x": 20.0,
        "y": 20.0,
        "w": 40.0,
        "h": 20.0,
        "fill": "#000000",
        "stroke": stroke,
        "stroke_width": stroke_width,
        "matrix": IDENTITY_MATRIX,
    }))
    .expect("rect op");
    let page = PageOps {
        size_pt: [PAPER_WIDTH_PT, PAPER_HEIGHT_PT],
        ops: vec![op],
    };
    write_pdf(&[page], &mut Fonts::default()).expect("rect PDF")
}

#[test]
fn zero_width_stroke_is_not_a_pdf_hairline() {
    let zero = rect_pdf("#ff0000", 0.0);
    let none = rect_pdf("", 0.0);
    assert_eq!(
        content_and_document(&zero).1,
        content_and_document(&none).1,
        "stroke_width 0 paints no stroke, as CSS does"
    );
}

fn one_op_pdf(value: serde_json::Value) -> Result<Vec<u8>, PdfError> {
    let op: Op = serde_json::from_value(value).expect("op");
    let page = PageOps {
        size_pt: [PAPER_WIDTH_PT, PAPER_HEIGHT_PT],
        ops: vec![op],
    };
    write_pdf(&[page], &mut Fonts::default())
}

#[test]
fn malformed_colours_are_pdf_errors_even_without_paint() {
    for (kind, field) in [
        ("rect", "fill"),
        ("rect", "stroke"),
        ("path", "fill"),
        ("text", "colour"),
    ] {
        let mut value = if kind == "rect" {
            json!({
                "type": "rect", "x": 20.0, "y": 20.0, "w": 40.0, "h": 20.0,
                "fill": "#000000", "stroke": "none", "stroke_width": 0.0,
                "matrix": IDENTITY_MATRIX,
            })
        } else if kind == "path" {
            json!({
                "type": "path", "d": "M 0 0 L 10 10", "fill": "#000000",
                "stroke": "none", "stroke_width": 0.0, "fill_rule": "nonzero",
                "matrix": IDENTITY_MATRIX,
            })
        } else {
            json!({
                "type": "text", "face": "Arimo", "size": 10.0, "weight": 400,
                "italic": false, "x": 20.0, "box_x": 20.0, "box_y": 40.0,
                "anchor_y": 50.0, "anchor": "baseline", "pivot": [0.0, 0.0],
                "w": 200.0, "h": 20.0, "align": "left", "matrix": IDENTITY_MATRIX,
                "spacing": {"letter": 0.0, "word": 0.0}, "line_height": 12.0,
                "wrap": false, "clip": false, "colour": "#000000", "text": "SAMPLE",
            })
        };
        value[field] = json!("not-a-colour");
        let error = one_op_pdf(value).expect_err("malformed colour");
        assert!(
            matches!(error, PdfError::InvalidColour),
            "{kind}.{field}: {error}"
        );
    }

    let mut zero_width = json!({
        "type": "rect", "x": 20.0, "y": 20.0, "w": 40.0, "h": 20.0,
        "fill": "none", "stroke": "not-a-colour", "stroke_width": 0.0,
        "matrix": IDENTITY_MATRIX,
    });
    let error = one_op_pdf(zero_width.clone()).expect_err("invalid zero-width stroke colour");
    assert!(matches!(error, PdfError::InvalidColour));
    zero_width["stroke"] = json!("#0000");
    let error = one_op_pdf(zero_width).expect_err("alpha hex is invalid");
    assert!(matches!(error, PdfError::InvalidColour));
}

#[test]
fn unusable_pdf_images_are_errors() {
    for href in [
        "https://example.invalid/image.png",
        "data:image/gif;base64,AAAA",
        "data:image/png;base64,AAAA",
    ] {
        let error = one_op_pdf(json!({
            "type": "image", "href": href, "x": 20.0, "y": 20.0, "w": 10.0, "h": 10.0,
            "matrix": IDENTITY_MATRIX,
        }))
        .expect_err("unusable image");
        assert!(matches!(error, PdfError::Image(_)), "{href}: {error}");
    }
}

#[test]
fn every_representative_filled_value_is_extractable_text() {
    let values = [
        "123456789012",
        "JUANA D. DELA CRUZ",
        "1234 SAMPLE STREET, BARANGAY CENTRAL, MAKATI CITY",
        "juana.delacruz@example.com",
        "1,234,567.89",
        "02/29/2024",
        "EXPENSE 2",
        "DEDUCTION 2",
        "OTHER CREDIT 2",
        "0\u{25cf}00",
        "Ñandú Latin-letters 0123456789",
        "AŸB",
        "A\u{39c}B",
    ];
    let ops = values
        .iter()
        .enumerate()
        .map(|(index, value)| {
            let y = 20.0 + index as f64 * 14.0;
            serde_json::from_value(json!({
                "type": "text",
                "face": "Arimo",
                "size": 8.0,
                "weight": 400,
                "italic": false,
                "x": 20.0,
                "box_x": 20.0,
                "box_y": y - 8.0,
                "anchor_y": y,
                "anchor": "baseline",
                "pivot": [0.0, 0.0],
                "w": 550.0,
                "h": 10.0,
                "align": "left",
                "matrix": IDENTITY_MATRIX,
                "spacing": {"letter": 0.0, "word": 0.0},
                "line_height": 10.0,
                "wrap": false,
                "clip": false,
                "colour": "#000000",
                "text": value,
            }))
            .expect("filled value text op")
        })
        .collect();
    let page = PageOps {
        size_pt: [PAPER_WIDTH_PT, PAPER_HEIGHT_PT],
        ops,
    };
    let bytes = write_pdf(&[page], &mut Fonts::default()).expect("filled value PDF");
    let extracted = pdf_extract::extract_text_from_mem(&bytes).expect("extract PDF text");
    let compact_extracted: String = extracted.chars().filter(|ch| !ch.is_whitespace()).collect();
    for value in values {
        if value.contains('\u{25cf}') || value.contains('Ÿ') || value.contains('\u{39c}') {
            let compact_value: String = value.chars().filter(|ch| !ch.is_whitespace()).collect();
            assert!(
                compact_extracted.contains(&compact_value),
                "filled value {value:?} is missing from extracted text: {extracted:?}"
            );
        } else {
            assert!(
                extracted.contains(value),
                "filled value {value:?} is missing from extracted text: {extracted:?}"
            );
        }
    }
}

fn ordered_input_run(
    input: &InputData,
    slot_index: Option<u32>,
    text: &str,
    x: f64,
    y: f64,
    w: f64,
    h: f64,
) -> FilledTextRun {
    FilledTextRun {
        input_id: Some(input.id.clone()),
        slot_index,
        text: TextData {
            id: String::new(),
            source_index: None,
            text: text.to_owned(),
            x,
            y,
            w,
            h,
            face: input.style.face.clone(),
            size: input.style.size,
            weight: input.style.weight,
            italic: input.style.italic,
            colour: input.style.colour.clone(),
            align: input.style.align,
            anchor: TextAnchor::Middle,
            anchor_y: y + h / 2.0,
            pivot: [w / 2.0, h / 2.0],
            transform: IDENTITY_MATRIX,
            letter_spacing: input.style.letter_spacing,
            word_spacing: 0.0,
            line_height: input.style.line_height,
            wrap: false,
            clip: true,
            font_fallback: false,
        },
    }
}

#[test]
fn extracted_1707a_page_two_text_follows_source_document_order() {
    let sheet = embedded_sheet("1707a-2021").expect("embedded 1707A");
    let mut filled = FilledSheet::empty(&sheet);
    let (c17, input17, c17_box, c19, slots19) = {
        let page = &filled.papers[1].pages[0];
        let c17 = page
            .cells
            .iter()
            .position(|cell| cell.cell.id == "p2c17")
            .expect("selling price cell");
        let input17 = page.cells[c17].cell.inputs[0].clone();
        let cell = &page.cells[c17].cell;
        let c17_box = (
            cell.x + input17.inset[3],
            cell.y + input17.inset[0],
            cell.w - input17.inset[1] - input17.inset[3],
            cell.h - input17.inset[0] - input17.inset[2],
        );
        let c19 = page
            .cells
            .iter()
            .position(|cell| cell.cell.id == "p2c19")
            .expect("next row date cell");
        let slots19: Vec<_> = page.cells[c19]
            .cell
            .comb_slots
            .iter()
            .filter(|slot| slot.index <= 1)
            .map(|slot| {
                (
                    slot.index,
                    slot.input.clone().expect("date digit input"),
                    slot.x,
                    slot.y,
                    slot.w,
                    slot.h,
                )
            })
            .collect();
        (c17, input17, c17_box, c19, slots19)
    };
    let page = &mut filled.papers[1].pages[0];
    page.cells[c17].runs.push(ordered_input_run(
        &input17,
        None,
        "500,000.00",
        c17_box.0,
        c17_box.1,
        c17_box.2,
        c17_box.3,
    ));
    for ((index, input, x, y, w, h), digit) in slots19.into_iter().zip(['0', '6']) {
        page.cells[c19].runs.push(ordered_input_run(
            &input,
            Some(index),
            &digit.to_string(),
            x,
            y,
            w,
            h,
        ));
    }

    let pages = layout(&filled).expect("1707A layout");
    let bytes = write_pdf(&pages, &mut Fonts::default()).expect("1707A PDF");
    let extracted = pdf_extract::extract_text_from_mem(&bytes).expect("extract 1707A text");
    let compact: String = extracted.chars().filter(|ch| !ch.is_whitespace()).collect();
    let amount_at = compact
        .find("500,000.00")
        .expect("the v2 oracle's first schedule amount is rendered");
    // The v2 oracle's compact extraction has the boundary `500,000.0006`:
    // browser paint order emits the value layer after the captions. The print
    // document order instead puts row ordinal caption p2t20 ("1") between the
    // amount and the next row's 06 date month: p2c17-i 821, p2t20 822,
    // p2c19-s0 823, p2c19-s1 824.
    assert!(
        compact[amount_at..].starts_with("500,000.00106"),
        "amount, row ordinal and next-row date digits are out of document order: {:?}",
        &compact[amount_at..compact.len().min(amount_at + 80)]
    );
}
