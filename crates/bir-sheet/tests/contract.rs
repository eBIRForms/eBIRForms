use bir_sheet::*;
use serde_json::Value;
use std::convert::Infallible;

fn input_style() -> InputStyle {
    InputStyle {
        face: "Arimo".to_owned(),
        size: 8.0,
        line_height: 9.6,
        letter_spacing: 0.0,
        weight: 400,
        italic: false,
        colour: "#000000".to_owned(),
        align: TextAlign::Center,
        wrap: false,
    }
}

fn caption() -> TextData {
    TextData {
        id: "p1t0".to_owned(),
        source_index: Some(0),
        text: "TINY FORM".to_owned(),
        x: 20.0,
        y: 30.0,
        w: 0.0,
        h: 0.0,
        face: "Arimo".to_owned(),
        size: 8.0,
        weight: 700,
        italic: false,
        colour: "#112233".to_owned(),
        align: TextAlign::Left,
        anchor: TextAnchor::Baseline,
        anchor_y: 38.0,
        pivot: [0.0, 0.0],
        transform: IDENTITY_MATRIX,
        letter_spacing: 0.1,
        word_spacing: 0.2,
        line_height: 9.6,
        wrap: false,
        clip: false,
        font_fallback: false,
    }
}

fn tiny_sheet() -> SheetData {
    SheetData {
        schema_version: SHEET_DATA_SCHEMA_VERSION,
        slug: "tiny".to_owned(),
        form_id: "tiny-v1".to_owned(),
        negative_style: NegativeStyle::Minus,
        papers: vec![SheetPaperData {
            label: "Tiny".to_owned(),
            flow: false,
            width: PAPER_WIDTH_PT,
            height: PAPER_HEIGHT_PT,
            content_bottom: 100.0,
            pages: vec![FormPageData {
                width: 200.0,
                height: 100.0,
                transform: [0.5, 0.0, 0.0, 0.5, 10.0, 10.0],
                rules: vec![
                    RuleData::Rect(RectRule {
                        x: 1.0,
                        y: 2.0,
                        w: 30.0,
                        h: 4.0,
                        fill: "#000000".to_owned(),
                        stroke: String::new(),
                        stroke_width: 0.0,
                        matrix: IDENTITY_MATRIX,
                    }),
                    RuleData::Path(PathRule {
                        d: "M 0 0 L 10 10".to_owned(),
                        fill: "none".to_owned(),
                        stroke: "#000000".to_owned(),
                        stroke_width: 0.5,
                        fill_rule: "nonzero".to_owned(),
                        matrix: IDENTITY_MATRIX,
                    }),
                    RuleData::Image(ImageRule {
                        href: "data:image/png;base64,AAAA".to_owned(),
                        x: 5.0,
                        y: 6.0,
                        w: 7.0,
                        h: 8.0,
                        matrix: IDENTITY_MATRIX,
                    }),
                ],
                captions: vec![caption()],
                cells: vec![CellData {
                    id: "p1c0".to_owned(),
                    writer_key: "tiny:name".to_owned(),
                    field_name: "name".to_owned(),
                    field_kind: Some(FieldKind::Text),
                    x: 40.0,
                    y: 50.0,
                    w: 100.0,
                    h: 12.0,
                    hit_box: None,
                    inputs: vec![InputData {
                        id: "p1c0-i".to_owned(),
                        source_index: Some(1),
                        name: "name".to_owned(),
                        max_length: Some(20),
                        inset: [1.0, 1.0, 1.0, 1.0],
                        style: input_style(),
                    }],
                    comb: None,
                    comb_slots: Vec::new(),
                }],
                bands: Vec::new(),
                rule6_layout: None,
            }],
        }],
        writer_cells: WriterCellsData {
            form_id: "tiny-v1".to_owned(),
            html_slug: "tiny".to_owned(),
            rule: "test fixture".to_owned(),
            joins: vec![TextJoin {
                writer_key: "tiny:name".to_owned(),
                html_ids: vec!["p1c0".to_owned()],
                catalog_id: None,
                printed: Some("Name".to_owned()),
                reason: Some("fixture".to_owned()),
            }],
            money_joins: Vec::new(),
            peso_joins: Vec::new(),
            date_joins: Vec::new(),
            xbox_joins: Vec::new(),
            derived_joins: Vec::new(),
            rewrites: Vec::new(),
            not_joined: Vec::new(),
            not_joined_cells: Vec::new(),
        },
    }
}

fn value_run() -> TextData {
    TextData {
        id: String::new(),
        source_index: Some(0),
        text: "JUANA".to_owned(),
        x: 41.0,
        y: 51.0,
        w: 98.0,
        h: 10.0,
        face: "Arimo".to_owned(),
        size: 7.5,
        weight: 400,
        italic: false,
        colour: "#000000".to_owned(),
        align: TextAlign::Center,
        anchor: TextAnchor::Middle,
        anchor_y: 56.0,
        pivot: [49.0, 5.0],
        transform: IDENTITY_MATRIX,
        letter_spacing: 0.0,
        word_spacing: 0.0,
        line_height: 9.0,
        wrap: true,
        clip: true,
        font_fallback: false,
    }
}

fn filled_tiny() -> FilledSheet {
    let sheet = tiny_sheet();
    let mut filled = FilledSheet::empty(&sheet);
    filled.papers[0].pages[0].cells[0].runs.push(FilledTextRun {
        backing: None,
        input_id: Some("p1c0-i".to_owned()),
        slot_index: None,
        text: value_run(),
    });
    filled
}

const PLANTED_TIN: &str = "123-456-789";

fn planted_filled() -> FilledSheet {
    let mut filled = filled_with_strips();
    filled.papers[0].pages[0].cells[0].runs[0].text.text = PLANTED_TIN.to_owned();
    for strip in &mut filled.papers[0].strips {
        for caption in &mut strip.captions {
            caption.text = PLANTED_TIN.to_owned();
        }
    }
    filled
}

fn assert_debug_masks<T: std::fmt::Debug>(type_name: &str, value: &T) {
    let debug = format!("{value:?}");
    assert!(
        !debug.contains(PLANTED_TIN),
        "{type_name} debug leaks the planted value: {debug}"
    );
}

#[test]
fn text_data_debug_masks_the_printed_value() {
    let text = planted_filled().papers[0].pages[0].cells[0].runs[0]
        .text
        .clone();
    assert_debug_masks("TextData", &text);
    assert!(format!("{text:?}").contains("<redacted len=11>"));
}

#[test]
fn filled_text_run_debug_masks_the_printed_value() {
    let run = planted_filled().papers[0].pages[0].cells[0].runs[0].clone();
    assert_debug_masks("FilledTextRun", &run);
}

#[test]
fn filled_cell_debug_masks_the_printed_value() {
    let cell = planted_filled().papers[0].pages[0].cells[0].clone();
    assert_debug_masks("FilledCell", &cell);
}

#[test]
fn filled_page_debug_masks_the_printed_value() {
    let page = planted_filled().papers[0].pages[0].clone();
    assert_debug_masks("FilledPage", &page);
}

#[test]
fn filled_paper_debug_masks_the_printed_value() {
    let paper = planted_filled().papers[0].clone();
    assert_debug_masks("FilledPaper", &paper);
}

#[test]
fn filled_sheet_debug_masks_the_printed_value() {
    let filled = planted_filled();
    assert_debug_masks("FilledSheet", &filled);
}

#[test]
fn flow_strip_debug_masks_the_printed_value() {
    let strip = planted_filled().papers[0].strips[0].clone();
    assert_debug_masks("FlowStrip", &strip);
}

fn planted_text_op() -> (PageOps, Op) {
    let pages = layout(&planted_filled()).expect("planted layout");
    let op = pages[0]
        .ops
        .iter()
        .find(|op| matches!(op, Op::Text(text) if text.text == PLANTED_TIN))
        .expect("planted text op")
        .clone();
    (pages[0].clone(), op)
}

#[test]
fn text_op_debug_masks_the_printed_value() {
    let (_, op) = planted_text_op();
    let Op::Text(text) = op else {
        panic!("planted op is text")
    };
    assert_debug_masks("TextOp", &text);
    assert!(format!("{text:?}").contains("<redacted len=11>"));
}

#[test]
fn op_debug_masks_the_printed_value() {
    let (_, op) = planted_text_op();
    assert_debug_masks("Op", &op);
}

#[test]
fn page_ops_debug_masks_the_printed_value() {
    let (page, _) = planted_text_op();
    assert_debug_masks("PageOps", &page);
}

#[test]
fn tiny_sheet_round_trips_through_json() {
    let sheet = tiny_sheet();
    let json = sheet.to_json().expect("serialize");
    let back = SheetData::from_json(&json).expect("deserialize");
    assert_eq!(back, sheet);
}

fn flow_text(sheet: &FilledSheet) -> String {
    sheet
        .papers
        .iter()
        .flat_map(|paper| paper.strips.iter())
        .flat_map(|strip| {
            strip.captions.iter().map(|text| text.text.as_str()).chain(
                strip
                    .cells
                    .iter()
                    .flat_map(|cell| cell.runs.iter())
                    .map(|run| run.text.text.as_str()),
            )
        })
        .collect::<Vec<_>>()
        .join(" ")
}

#[test]
fn short_prefix_truncation_still_carries_the_full_writer_value() {
    let mut sheet = tiny_sheet();
    sheet.papers[0].pages[0].cells[0].w = 8.0;
    let original = "ABCDEFGHIJKLMNOPQRSTUVWXYZ";
    let fields = std::collections::BTreeMap::from([("tiny:name".to_owned(), original.to_owned())]);

    let filled = bir_sheet::fill::fill(&sheet, &fields).expect("tiny fill");
    let rendered = filled.papers[0].pages[0].cells[0]
        .runs
        .iter()
        .map(|run| run.text.text.as_str())
        .collect::<String>();
    assert_eq!(rendered, "...");
    assert!(
        flow_text(&filled).contains(original),
        "the additional sheet carries the original value, not a reverse-inferred prefix"
    );
}

#[test]
fn joined_values_that_reach_nowhere_are_errors_but_control_keys_are_not() {
    let mut sheet = tiny_sheet();
    sheet.papers[0].pages[0].cells[0].inputs.clear();
    sheet.papers[0].pages[0].cells[0].comb_slots.clear();
    let fields = std::collections::BTreeMap::from([
        ("tiny:name".to_owned(), "JOINED VALUE".to_owned()),
        ("ui:modal-counter".to_owned(), "CONTROL".to_owned()),
    ]);
    let error = bir_sheet::fill::fill(&sheet, &fields)
        .expect_err("a joined value that reaches nowhere is rejected");
    let detail = validation_detail(error);
    assert!(detail.contains("tiny:name"), "{detail}");
    assert!(
        !detail.contains("ui:modal-counter"),
        "unjoined control keys are report-only: {detail}"
    );
}

#[test]
fn tiny_sheet_lays_out_to_known_ops() {
    let filled = filled_tiny();
    let pages = layout(&filled).expect("layout");
    assert_eq!(pages.len(), 1);
    assert_eq!(pages[0].size_pt, [595.28, 841.89]);
    assert_eq!(pages[0].ops.len(), 5);

    let Op::Rect(rect) = &pages[0].ops[0] else {
        panic!("first op is the rect")
    };
    assert_eq!((rect.x, rect.y, rect.w, rect.h), (1.0, 2.0, 30.0, 4.0));
    assert_eq!(rect.matrix, [0.5, 0.0, 0.0, 0.5, 10.0, 10.0]);
    assert!(matches!(&pages[0].ops[1], Op::Path(_)));
    assert!(matches!(&pages[0].ops[2], Op::Image(_)));

    let Op::Text(caption_op) = &pages[0].ops[3] else {
        panic!("fourth op is the caption")
    };
    assert_eq!(caption_op.text, "TINY FORM");
    assert_eq!(caption_op.face, "Arimo");
    assert_eq!(caption_op.size, 8.0);
    assert_eq!(caption_op.x, 20.0);
    assert_eq!(caption_op.box_x, 20.0);
    assert_eq!(caption_op.box_y, 30.0);
    assert!(!caption_op.clip);
    assert_eq!(caption_op.anchor_y, 38.0);
    assert_eq!(caption_op.anchor, TextAnchor::Baseline);
    assert_eq!(caption_op.pivot, [20.0, 30.0]);
    assert_eq!(caption_op.matrix, [0.5, 0.0, 0.0, 0.5, 10.0, 10.0]);
    assert_eq!(
        caption_op.spacing,
        TextSpacing {
            letter: 0.1,
            word: 0.2
        }
    );
    assert_eq!(caption_op.colour, "#112233");
    assert_eq!(caption_op.weight, 700);
    assert!(!caption_op.italic);
    assert_eq!(caption_op.line_height, 9.6);
    assert!(!caption_op.wrap);

    let Op::Text(value) = &pages[0].ops[4] else {
        panic!("last op is the value")
    };
    assert_eq!(value.text, "JUANA");
    assert_eq!(value.size, 7.5);
    assert_eq!(value.x, 90.0);
    assert_eq!(value.box_x, 41.0);
    assert_eq!(value.box_y, 51.0);
    assert!(value.clip);
    // The value's baseline sits on a whole CSS pixel of the form page
    // (78 px = 58.5 pt), as the print engine places it, not at the exact centre.
    assert!((value.anchor_y + 7.5 * (1854.0 - 434.0) / 4096.0 - 58.5).abs() < 1e-9);
    assert_eq!(value.anchor, TextAnchor::Middle);
    assert_eq!(value.pivot, [90.0, 56.0]);
    assert!(value.wrap);
    assert_eq!(value.line_height, 9.0);
}

#[test]
fn paper_size_is_honoured_by_layout() {
    let mut filled = filled_tiny();
    filled.papers[0].width = 400.0;
    filled.papers[0].height = 700.0;
    let pages = layout(&filled).expect("layout");
    assert_eq!(pages[0].size_pt, [400.0, 700.0]);
}

#[test]
fn page_rule_scale_and_placement_match_the_writer_css() {
    let folio = fit_scale(612.0, 936.0).expect("folio scale");
    assert!((folio - 0.8780876068376068).abs() < 1e-12);
    assert_eq!(fit_scale(400.0, 500.0).expect("small scale"), 1.0);

    for (height, scale, left) in [
        (792.0, 0.94, 9.75),
        (936.0, 0.8781, 29.25),
        (1008.0, 0.8154, 48.0),
    ] {
        let transform = page_fit_transform(595.28, 841.89, 612.0, height).expect("page transform");
        assert_eq!(transform[0], scale, "{height} scale");
        assert_eq!(transform[1], 0.0);
        assert_eq!(transform[2], 0.0);
        assert_eq!(transform[3], scale, "{height} scale");
        assert_eq!(transform[4], left, "{height} left");
        assert_eq!(transform[5], 9.75);
    }
}

fn writer_reference_page_fit(native_width: f64, native_height: f64) -> [f64; 6] {
    // Reference copy of bir-print/src/print_html.rs's private fit_scale and
    // WebKit page_scale_rule margin arithmetic. Keep this f32: the exactness
    // being pinned is the writer's precision before its `{:.4}` CSS output.
    let paper_width = 595.28f32;
    let paper_height = 841.89f32;
    let safety = 10.0f32;
    let native_width = native_width as f32;
    let native_height = native_height as f32;
    let raw_scale = ((paper_width - 2.0 * safety) / native_width)
        .min((paper_height - 2.0 * safety) / native_height)
        .min(1.0);
    let raw_left = ((paper_width - native_width * raw_scale) / 2.0).max(0.0);
    let css4 = |value: f32| {
        format!("{value:.4}")
            .parse::<f64>()
            .expect("finite writer reference")
    };
    let scale = css4(raw_scale);
    let left = css4(raw_left);
    let snapped_left = (left / 0.75).round() * 0.75;
    [scale, 0.0, 0.0, scale, snapped_left, 9.75]
}

#[test]
fn page_fit_transform_matches_the_writer_f32_arithmetic_over_a_size_sweep() {
    for (width, height, scale) in [
        (612.0, 792.0, 0.94),
        (612.0, 936.0, 0.8781),
        (612.0, 1008.0, 0.8154),
        (612.0, 879.45, 0.9345),
        (576.0, 700.0, 0.9988),
    ] {
        let transform = page_fit_transform(595.28, 841.89, width, height).expect("page fit");
        assert_eq!(transform[0], scale, "{width}x{height} writer scale");
    }

    for width in [560.0, 576.0, 595.28, 612.0, 650.0] {
        for hundredths in (50_000usize..=110_000).step_by(7) {
            let height = hundredths as f64 / 100.0;
            let actual = page_fit_transform(595.28, 841.89, width, height).expect("page fit");
            let expected = writer_reference_page_fit(width, height);
            assert_eq!(
                actual, expected,
                "{width}x{height} diverges from the writer f32 fit"
            );
        }
    }
}

#[test]
fn page_fit_offsets_land_on_the_css_pixel_grid() {
    for (paper, page) in [
        ((595.28, 841.89), (612.0, 936.0)),
        ((595.28, 841.89), (595.28, 841.89)),
    ] {
        let transform = page_fit_transform(paper.0, paper.1, page.0, page.1).expect("page fit");
        for offset in [transform[4], transform[5]] {
            let units = offset / 0.75;
            assert!(
                (units - units.round()).abs() < 1e-9,
                "offset {offset} is not on the 0.75 pt grid"
            );
        }
    }
    let folio = page_fit_transform(595.28, 841.89, 612.0, 936.0).expect("folio fit");
    assert_eq!([folio[4], folio[5]], [29.25, 9.75]);
}

#[test]
fn fit_scale_rejects_zero_negative_and_non_finite_geometry() {
    for (paper, page) in [
        ((0.0, 841.89), (612.0, 936.0)),
        ((595.28, -1.0), (612.0, 936.0)),
        ((595.28, 841.89), (0.0, 936.0)),
        ((595.28, 841.89), (612.0, f64::NAN)),
    ] {
        assert!(fit_scale_for_paper(paper.0, paper.1, page.0, page.1).is_err());
    }
}

#[test]
fn transformed_boxed_run_uses_nonzero_pivot_not_anchor() {
    let mut run = value_run();
    run.x = 10.0;
    run.y = 20.0;
    run.w = 100.0;
    run.h = 20.0;
    run.pivot = [5.0, 5.0];
    run.anchor = TextAnchor::Middle;
    run.anchor_y = 30.0;
    run.transform = [0.0, 1.0, -1.0, 0.0, 0.0, 0.0];

    let mut filled = filled_tiny();
    filled.papers[0].pages[0].cells[0].runs[0].text = run;
    let pages = layout(&filled).expect("layout");
    let Op::Text(op) = &pages[0].ops[4] else {
        panic!("last op is the value")
    };
    assert_eq!(op.anchor_y, 30.0);
    assert_eq!(op.pivot, [15.0, 25.0]);
    assert_eq!(op.matrix, [0.0, 0.5, -0.5, 0.0, 30.0, 15.0]);
}

#[test]
fn paint_visits_ops_in_layout_order_and_propagates_errors() {
    #[derive(Default)]
    struct Seen(Vec<&'static str>);
    impl Painter for Seen {
        type Error = Infallible;
        fn rect(&mut self, _: &RectOp) -> Result<(), Self::Error> {
            self.0.push("rect");
            Ok(())
        }
        fn path(&mut self, _: &PathOp) -> Result<(), Self::Error> {
            self.0.push("path");
            Ok(())
        }
        fn image(&mut self, _: &ImageOp) -> Result<(), Self::Error> {
            self.0.push("image");
            Ok(())
        }
        fn text(&mut self, _: &TextOp) -> Result<(), Self::Error> {
            self.0.push("text");
            Ok(())
        }
        fn push_clip(&mut self, _: &ClipOp) -> Result<(), Self::Error> {
            self.0.push("clip");
            Ok(())
        }
        fn pop_clip(&mut self) -> Result<(), Self::Error> {
            self.0.push("pop");
            Ok(())
        }
    }

    let filled = FilledSheet::empty(&tiny_sheet());
    let pages = layout(&filled).expect("layout");
    let mut seen = Seen::default();
    paint(&pages, &mut seen).expect("paint");
    assert_eq!(seen.0, ["rect", "path", "image", "text"]);

    struct Failing;
    impl Painter for Failing {
        type Error = &'static str;
        fn rect(&mut self, _: &RectOp) -> Result<(), Self::Error> {
            Err("rect failed")
        }
        fn path(&mut self, _: &PathOp) -> Result<(), Self::Error> {
            Ok(())
        }
        fn image(&mut self, _: &ImageOp) -> Result<(), Self::Error> {
            Ok(())
        }
        fn text(&mut self, _: &TextOp) -> Result<(), Self::Error> {
            Ok(())
        }
        fn push_clip(&mut self, _: &ClipOp) -> Result<(), Self::Error> {
            Ok(())
        }
        fn pop_clip(&mut self) -> Result<(), Self::Error> {
            Ok(())
        }
    }
    assert_eq!(paint(&pages, &mut Failing).unwrap_err(), "rect failed");

    let pages = layout(&filled_with_strips()).expect("strip layout");
    let mut seen = Seen::default();
    paint(&pages, &mut seen).expect("strip paint");
    assert_eq!(&seen.0[seen.0.len() - 3..], ["clip", "text", "pop"]);
}

fn strip_text() -> TextData {
    TextData {
        id: "strip".to_owned(),
        source_index: None,
        text: "TEST".to_owned(),
        x: 0.0,
        y: 0.0,
        w: PAPER_WIDTH_PT,
        h: 9.0,
        face: "Arimo".to_owned(),
        size: 7.0,
        weight: 700,
        italic: false,
        colour: "#9f1239".to_owned(),
        align: TextAlign::Center,
        anchor: TextAnchor::Baseline,
        anchor_y: 7.0,
        pivot: [0.0, 0.0],
        transform: IDENTITY_MATRIX,
        letter_spacing: 0.0,
        word_spacing: 0.0,
        line_height: 9.0,
        wrap: false,
        clip: false,
        font_fallback: false,
    }
}

fn filled_with_strips() -> FilledSheet {
    let mut filled = filled_tiny();
    filled.papers[0].strips.push(FlowStrip {
        kind: FlowStripKind::TestSend,
        id: "test-send".to_owned(),
        placement: FlowPlacement::Overlay { page_index: 0 },
        width: PAPER_WIDTH_PT,
        height: 9.0,
        transform: IDENTITY_MATRIX,
        clip: None,
        rules: Vec::new(),
        captions: vec![strip_text()],
        cells: Vec::new(),
    });
    let continuation_transform =
        fit_transform(612.0, 936.0, 28.9, 10.0).expect("continuation transform");
    filled.papers[0].strips.push(FlowStrip {
        kind: FlowStripKind::Continuation,
        id: "continuation".to_owned(),
        placement: FlowPlacement::Page,
        width: 612.0,
        height: 936.0,
        transform: continuation_transform,
        clip: writer_visible_clip_rect(continuation_transform),
        rules: Vec::new(),
        captions: vec![strip_text()],
        cells: Vec::new(),
    });
    filled
}

#[test]
fn filled_sheet_and_flow_strips_round_trip_and_lay_out() {
    let filled = filled_with_strips();
    let json = serde_json::to_string(&filled).expect("serialize filled");
    let back = FilledSheet::from_json(&json).expect("deserialize filled");
    assert_eq!(back, filled);

    let pages = layout(&filled).expect("layout");
    assert_eq!(pages.len(), 2);
    assert_eq!(pages[0].ops.len(), 6, "overlay appends to the base page");
    assert_eq!(
        pages[1].ops.len(),
        3,
        "continuation wraps its text in one group clip"
    );
    assert!(matches!(pages[1].ops[0], Op::Clip(_)));
    assert!(matches!(pages[1].ops[2], Op::PopClip));
}

#[test]
fn clipped_strips_permit_overflow_geometry_and_unclipped_strips_reject_it() {
    let mut filled = filled_with_strips();
    let strip = &mut filled.papers[0].strips[1];
    assert!(strip.clip.is_some());
    strip.captions[0].x = strip.width + 1.0;
    layout(&filled).expect("the group clip bounds overflow ink after layout");

    filled.papers[0].strips[1].clip = None;
    let error = layout(&filled).expect_err("unclipped overflow is invalid");
    assert!(matches!(error, SheetDataError::Validation(_)));
}

#[test]
fn out_of_range_overlay_is_an_error_not_an_abort() {
    let mut filled = filled_tiny();
    filled.papers[0].strips.push(FlowStrip {
        kind: FlowStripKind::TestSend,
        id: "bad-overlay".to_owned(),
        placement: FlowPlacement::Overlay { page_index: 1 },
        width: PAPER_WIDTH_PT,
        height: 9.0,
        transform: IDENTITY_MATRIX,
        clip: None,
        rules: Vec::new(),
        captions: Vec::new(),
        cells: Vec::new(),
    });
    let error = layout(&filled).expect_err("out-of-range overlay");
    assert!(matches!(
        error,
        SheetDataError::Validation(_) | SheetDataError::Layout(_)
    ));
}

#[test]
fn unknown_fields_are_rejected_in_tagged_flow_placement() {
    let mut value = serde_json::to_value(filled_with_strips()).expect("filled value");
    value["papers"][0]["strips"][0]["placement"]["typo"] = Value::from(true);
    let error = FilledSheet::from_json(&value.to_string()).expect_err("unknown placement field");
    assert!(matches!(error, SheetDataError::Json(_)));
}

#[test]
fn schema_version_is_checked_before_the_typed_parse() {
    let error =
        SheetData::from_json(r#"{"schema_version":999}"#).expect_err("wrong schema version");
    assert!(matches!(
        error,
        SheetDataError::SchemaVersion {
            found: 999,
            expected: 1
        }
    ));

    let mut filled = serde_json::to_value(filled_tiny()).expect("filled value");
    filled["schema_version"] = Value::from(999);
    let error = FilledSheet::from_json(&filled.to_string()).expect_err("wrong filled version");
    assert!(matches!(
        error,
        SheetDataError::SchemaVersion {
            found: 999,
            expected: 1
        }
    ));
}

#[test]
fn unknown_fields_are_rejected_on_data_types() {
    let mut value = serde_json::to_value(tiny_sheet()).expect("sheet value");
    value["papers"][0]["pages"][0]["captions"][0]["typo"] = Value::from(true);
    let error = SheetData::from_json(&value.to_string()).expect_err("unknown caption field");
    assert!(matches!(error, SheetDataError::Json(_)));
}

fn comb_cell() -> CellData {
    let input = |index: u32| InputData {
        id: format!("comb-i{index}"),
        source_index: Some(2 + index),
        name: "tin".to_owned(),
        max_length: Some(1),
        inset: [0.0, 0.0, 0.0, 0.0],
        style: input_style(),
    };
    CellData {
        id: "comb-cell".to_owned(),
        writer_key: "tiny:tin".to_owned(),
        field_name: "tin".to_owned(),
        field_kind: Some(FieldKind::Comb),
        x: 50.0,
        y: 70.0,
        w: 110.0,
        h: 10.0,
        hit_box: None,
        inputs: Vec::new(),
        comb: Some(CombData {
            capacity: 4,
            slots: 4,
            pitch: 10.0,
        }),
        comb_slots: vec![
            CombSlotData {
                index: 0,
                x: 50.0,
                y: 70.0,
                w: 9.0,
                h: 10.0,
                input: Some(input(0)),
            },
            CombSlotData {
                index: 1,
                x: 60.0,
                y: 70.0,
                w: 9.0,
                h: 10.0,
                input: Some(input(1)),
            },
            CombSlotData {
                index: 2,
                x: 70.0,
                y: 70.0,
                w: 9.0,
                h: 10.0,
                input: Some(input(2)),
            },
            CombSlotData {
                index: 3,
                x: 150.0,
                y: 70.0,
                w: 9.0,
                h: 10.0,
                input: None,
            },
        ],
    }
}

#[test]
fn comb_geometry_uses_one_page_frame_and_is_validated() {
    let mut sheet = tiny_sheet();
    sheet.papers[0].pages[0].cells.push(comb_cell());
    sheet.writer_cells.joins.push(TextJoin {
        writer_key: "tiny:tin".to_owned(),
        html_ids: vec!["comb-cell".to_owned()],
        catalog_id: None,
        printed: None,
        reason: None,
    });
    let json = sheet.to_json().expect("serialize comb sheet");
    SheetData::from_json(&json).expect("valid comb");
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    schema_validator(
        &root
            .join("schemas/sheet-data.schema.json")
            .to_string_lossy(),
    )
    .validate(&serde_json::from_str::<Value>(&json).expect("comb value"))
    .expect("valid comb matches schema");

    let mut value: Value = serde_json::from_str(&json).expect("comb json");
    value["papers"][0]["pages"][0]["cells"][1]["comb"]["capacity"] = Value::from(3);
    let error = SheetData::from_json(&value.to_string()).expect_err("bad comb capacity");
    assert!(matches!(error, SheetDataError::Validation(_)));

    let mut value: Value = serde_json::from_str(&json).expect("comb json");
    value["papers"][0]["pages"][0]["cells"][1]["comb_slots"][1]["x"] = Value::from(62.0);
    let error = SheetData::from_json(&value.to_string()).expect_err("bad comb pitch");
    assert!(matches!(error, SheetDataError::Validation(_)));
}

fn sheet_with_every_join_kind() -> SheetData {
    let mut sheet = tiny_sheet();
    sheet.writer_cells.money_joins.push(MoneyJoin {
        writer_key: "tiny:money".to_owned(),
        cells: vec![MoneyCells {
            peso_html_id: "p1c0".to_owned(),
            cent_html_id: Some("p1c0-i".to_owned()),
            decimal_html_id: Some("p1c0".to_owned()),
            point_slot: true,
            peso_catalog_id: None,
            cent_catalog_id: None,
        }],
        printed: None,
        reason: None,
    });
    sheet.writer_cells.peso_joins.push(PesoJoin {
        writer_key: "tiny:peso".to_owned(),
        html_ids: vec!["p1c0".to_owned()],
        printed: None,
        reason: None,
    });
    sheet.writer_cells.date_joins.push(DateJoin {
        writer_key: "tiny:date".to_owned(),
        mm_html_id: "p1c0".to_owned(),
        dd_html_id: Some("p1c0-i".to_owned()),
        yyyy_html_id: "p1c0".to_owned(),
        printed: None,
        reason: None,
    });
    sheet.writer_cells.xbox_joins.push(XboxJoin {
        writer_key: "tiny:xbox".to_owned(),
        html_ids: vec!["p1c0".to_owned()],
        catalog_id: None,
        printed: None,
        reason: None,
    });
    sheet
}

#[test]
fn money_peso_date_and_xbox_join_targets_are_validated() {
    let sheet = sheet_with_every_join_kind();
    SheetData::from_json(&sheet.to_json().expect("serialize joins")).expect("all join kinds valid");

    for (html_id, valid) in [("p1c0", true), ("missing-target", false)] {
        let mut value = serde_json::to_value(&sheet).expect("join sheet value");
        value["writer_cells"]["derived_joins"] = serde_json::json!([{
            "writer_key": "tiny:zip",
            "html_id": html_id,
            "op": {"type": "key", "source": "tiny:zip"}
        }]);
        value["writer_cells"]["not_joined"] = serde_json::json!([{
            "writer_keys": ["tiny:zip"],
            "reason": "derived source inventory"
        }]);
        let result = SheetData::from_json(&value.to_string());
        assert_eq!(result.is_ok(), valid, "derived target {html_id}");
    }

    for (list, path) in [
        ("money_joins", "cells/0/peso_html_id"),
        ("peso_joins", "html_ids/0"),
        ("date_joins", "mm_html_id"),
        ("xbox_joins", "html_ids/0"),
    ] {
        let mut value = serde_json::to_value(&sheet).expect("join sheet value");
        let mut part = &mut value["writer_cells"][list];
        if list == "money_joins" {
            part = &mut part[0]["cells"][0]["peso_html_id"];
        } else if path.ends_with("/0") {
            part = &mut part[0]["html_ids"][0];
        } else {
            part = &mut part[0]["mm_html_id"];
        }
        *part = Value::from("missing-target");
        let error = SheetData::from_json(&value.to_string()).expect_err("missing join target");
        assert!(matches!(error, SheetDataError::Validation(_)), "{list}");
    }

    for (op, reason) in [
        (
            serde_json::json!({"type": "key", "source": ""}),
            "empty source",
        ),
        (
            serde_json::json!({"type": "concat", "sources": ["tiny:zip"]}),
            "one-source concat",
        ),
        (
            serde_json::json!({"type": "key", "source": "tiny:other"}),
            "direct source differs from the derived key",
        ),
    ] {
        let mut value = serde_json::to_value(&sheet).expect("join sheet value");
        value["writer_cells"]["derived_joins"] = serde_json::json!([{
            "writer_key": "tiny:zip",
            "html_id": "p1c0",
            "op": op
        }]);
        value["writer_cells"]["not_joined"] = serde_json::json!([{
            "writer_keys": ["tiny:zip", "tiny:other"],
            "reason": "derived source inventory"
        }]);
        let error = SheetData::from_json(&value.to_string())
            .expect_err("invalid derived op shape is rejected on load");
        assert!(matches!(error, SheetDataError::Validation(_)), "{reason}");
    }

    let mut value = serde_json::to_value(&sheet).expect("join sheet value");
    value["writer_cells"]["derived_joins"] = serde_json::json!([
        {
            "writer_key": "tiny:zip",
            "html_id": "p1c0",
            "op": {"type": "key", "source": "tiny:zip"}
        },
        {
            "writer_key": "tiny:zip-2",
            "html_id": "p1c0",
            "op": {"type": "key", "source": "tiny:zip-2"}
        }
    ]);
    value["writer_cells"]["not_joined"] = serde_json::json!([{
        "writer_keys": ["tiny:zip", "tiny:zip-2"],
        "reason": "derived source inventory"
    }]);
    let error = SheetData::from_json(&value.to_string())
        .expect_err("duplicate derived target cell is rejected on load");
    assert!(matches!(error, SheetDataError::Validation(_)));

    let mut value = serde_json::to_value(&sheet).expect("join sheet value");
    value["writer_cells"]["money_joins"][0]["writer_key"] = Value::from("tiny:name");
    let error = SheetData::from_json(&value.to_string())
        .expect_err("writer key duplicated across join kinds");
    assert!(matches!(error, SheetDataError::Validation(_)));
}

#[test]
fn joins_duplicate_ids_and_sheet_metadata_are_validated() {
    let mut value = serde_json::to_value(tiny_sheet()).expect("sheet value");
    value["writer_cells"]["joins"][0]["html_ids"][0] = Value::from("missing-cell");
    let error = SheetData::from_json(&value.to_string()).expect_err("missing join target");
    assert!(matches!(error, SheetDataError::Validation(_)));

    let mut value = serde_json::to_value(tiny_sheet()).expect("sheet value");
    let duplicate_join = value["writer_cells"]["joins"][0].clone();
    value["writer_cells"]["joins"]
        .as_array_mut()
        .expect("joins")
        .push(duplicate_join);
    let error = SheetData::from_json(&value.to_string()).expect_err("duplicate writer key");
    assert!(matches!(error, SheetDataError::Validation(_)));

    let mut value = serde_json::to_value(tiny_sheet()).expect("sheet value");
    value["papers"][0]["pages"][0]["captions"][0]["id"] = Value::from("p1c0");
    let error = SheetData::from_json(&value.to_string()).expect_err("duplicate id");
    assert!(matches!(error, SheetDataError::Validation(_)));

    let mut value = serde_json::to_value(tiny_sheet()).expect("sheet value");
    value["writer_cells"]["html_slug"] = Value::from("other");
    let error = SheetData::from_json(&value.to_string()).expect_err("wrong html slug");
    assert!(matches!(error, SheetDataError::Validation(_)));

    let mut value = serde_json::to_value(tiny_sheet()).expect("sheet value");
    value["papers"][0]["pages"][0]["rules"][2]["href"] = Value::from("assets/seal.png");
    let error = SheetData::from_json(&value.to_string()).expect_err("external image href");
    assert!(matches!(error, SheetDataError::Validation(_)));
}

#[test]
fn embedded_registry_is_unique_and_unknown_slugs_error() {
    let slugs = embedded_slugs();
    let mut sorted = slugs.clone();
    sorted.sort();
    sorted.dedup();
    assert_eq!(slugs.len(), sorted.len(), "embedded slugs are unique");
    for slug in slugs {
        let sheet = embedded_sheet(slug).expect("embedded sheet parses");
        assert_eq!(sheet.slug, slug);
    }
    let error = embedded_sheet("definitely-not-a-sheet").expect_err("unknown slug");
    assert!(matches!(error, SheetDataError::UnknownSheet(_)));
}

#[test]
fn pdf_style_painter_flips_y_down_contract_coordinates() {
    struct PdfSeen {
        paper_height: f64,
        flipped_y: Option<f64>,
    }
    impl Painter for PdfSeen {
        type Error = Infallible;
        fn rect(&mut self, _: &RectOp) -> Result<(), Self::Error> {
            Ok(())
        }
        fn path(&mut self, _: &PathOp) -> Result<(), Self::Error> {
            Ok(())
        }
        fn image(&mut self, _: &ImageOp) -> Result<(), Self::Error> {
            Ok(())
        }
        fn text(&mut self, op: &TextOp) -> Result<(), Self::Error> {
            if op.text == "TINY FORM" {
                let paper_y = op.matrix[1] * op.x + op.matrix[3] * op.anchor_y + op.matrix[5];
                self.flipped_y = Some(self.paper_height - paper_y);
            }
            Ok(())
        }
        fn push_clip(&mut self, _: &ClipOp) -> Result<(), Self::Error> {
            Ok(())
        }
        fn pop_clip(&mut self) -> Result<(), Self::Error> {
            Ok(())
        }
    }

    let filled = FilledSheet::empty(&tiny_sheet());
    let pages = layout(&filled).expect("layout");
    let mut painter = PdfSeen {
        paper_height: pages[0].size_pt[1],
        flipped_y: None,
    };
    paint(&pages, &mut painter).expect("paint");
    assert_eq!(painter.flipped_y, Some(841.89 - 29.0));
}

#[test]
fn baseline_boxed_run_carries_box_top_and_clip_validation_errors() {
    let mut baseline_boxed = filled_tiny();
    baseline_boxed.papers[0].pages[0].cells[0].runs[0]
        .text
        .anchor = TextAnchor::Baseline;
    let pages = layout(&baseline_boxed).expect("boxed baseline layout");
    let Op::Text(op) = &pages[0].ops[4] else {
        panic!("last op is the filled value")
    };
    assert_eq!(op.box_y, 51.0);
    assert!(op.clip);

    let mut invalid = filled_tiny();
    let text = &mut invalid.papers[0].pages[0].cells[0].runs[0].text;
    text.w = 0.0;
    text.h = 0.0;
    text.clip = true;
    text.anchor = TextAnchor::Baseline;
    let error = layout(&invalid).expect_err("clipped zero box is invalid");
    assert!(matches!(error, SheetDataError::Validation(_)));
}

#[test]
fn text_ops_carry_box_left_and_painters_clip_the_transformed_box() {
    let mut filled = filled_tiny();
    let base = value_run();
    filled.papers[0].pages[0].cells[0].runs.clear();
    for align in [TextAlign::Left, TextAlign::Center, TextAlign::Right] {
        let mut text = base.clone();
        text.align = align;
        filled.papers[0].pages[0].cells[0].runs.push(FilledTextRun {
            backing: None,
            input_id: None,
            slot_index: None,
            text,
        });
    }
    let pages = layout(&filled).expect("layout");
    let texts: Vec<&TextOp> = pages[0]
        .ops
        .iter()
        .filter_map(|op| match op {
            Op::Text(text) if text.text == "JUANA" => Some(text),
            _ => None,
        })
        .collect();
    assert_eq!(texts.len(), 3);
    assert_eq!(texts[0].x, 41.0);
    assert_eq!(texts[1].x, 90.0);
    assert_eq!(texts[2].x, 139.0);
    assert!(texts.iter().all(|op| op.box_x == 41.0 && op.box_y == 51.0));

    #[derive(Default)]
    struct ClipSeen(Vec<(f64, f64, f64, f64)>);
    impl Painter for ClipSeen {
        type Error = Infallible;
        fn rect(&mut self, _: &RectOp) -> Result<(), Self::Error> {
            Ok(())
        }
        fn path(&mut self, _: &PathOp) -> Result<(), Self::Error> {
            Ok(())
        }
        fn image(&mut self, _: &ImageOp) -> Result<(), Self::Error> {
            Ok(())
        }
        fn text(&mut self, op: &TextOp) -> Result<(), Self::Error> {
            if op.clip && op.text == "JUANA" {
                let point = |x: f64, y: f64| {
                    (
                        op.matrix[0] * x + op.matrix[2] * y + op.matrix[4],
                        op.matrix[1] * x + op.matrix[3] * y + op.matrix[5],
                    )
                };
                let left_top = point(op.box_x, op.box_y);
                let right_bottom = point(op.box_x + op.w, op.box_y + op.h);
                self.0
                    .push((left_top.0, left_top.1, right_bottom.0, right_bottom.1));
            }
            Ok(())
        }
        fn push_clip(&mut self, _: &ClipOp) -> Result<(), Self::Error> {
            Ok(())
        }
        fn pop_clip(&mut self) -> Result<(), Self::Error> {
            Ok(())
        }
    }

    let mut painter = ClipSeen::default();
    paint(&pages, &mut painter).expect("paint");
    assert_eq!(painter.0.len(), 3);
    for clip in painter.0 {
        assert_eq!(clip, (30.5, 35.5, 79.5, 40.5));
    }
}

#[test]
fn clipped_baseline_anchor_must_stay_inside_the_box() {
    for bad_y in [50.99, 61.01] {
        let mut invalid = filled_tiny();
        let text = &mut invalid.papers[0].pages[0].cells[0].runs[0].text;
        text.anchor = TextAnchor::Baseline;
        text.anchor_y = bad_y;
        let error = layout(&invalid).expect_err("baseline outside the clip box");
        assert!(matches!(error, SheetDataError::Validation(_)));
    }
}

#[test]
fn unclipped_centred_text_uses_its_layout_box_and_justify_stays_left() {
    let pages = layout(&filled_with_strips()).expect("strip layout");
    let Op::Text(strip) = pages[0].ops.last().expect("strip text op") else {
        panic!("overlay op is text")
    };
    assert_eq!(strip.align, TextAlign::Center);
    assert_eq!(strip.x, PAPER_WIDTH_PT / 2.0);
    assert_eq!(strip.w, PAPER_WIDTH_PT);
    assert_eq!(strip.h, 9.0);
    assert_eq!(strip.box_y, 0.0);
    assert!(!strip.clip);

    let mut justified = value_run();
    justified.align = TextAlign::Justify;
    justified.wrap = true;
    let mut filled = filled_tiny();
    filled.papers[0].pages[0].cells[0].runs[0].text = justified;
    let pages = layout(&filled).expect("justified layout");
    let Op::Text(op) = &pages[0].ops[4] else {
        panic!("last op is the filled value")
    };
    assert_eq!(op.align, TextAlign::Justify);
    assert_eq!(op.x, 41.0);
    assert!(op.clip);
}

fn expect_sheet_validation_error(sheet: &SheetData) -> String {
    let json = sheet.to_json().expect("serialize invalid sheet");
    validation_detail(SheetData::from_json(&json).expect_err("sheet must be invalid"))
}

fn validation_detail(error: SheetDataError) -> String {
    match error {
        SheetDataError::Validation(error) => error,
        other => panic!("expected validation error, got {other:?}"),
    }
}

#[test]
fn flow_content_bottom_cross_field_rules_are_validated() {
    let mut sheet = tiny_sheet();
    sheet.papers[0].flow = true;
    sheet.papers[0].content_bottom = 100.0;
    SheetData::from_json(&sheet.to_json().expect("serialize flow sheet"))
        .expect("positive in-paper content bottom is valid");

    for bad_bottom in [0.0, -1.0, PAPER_HEIGHT_PT + 0.01] {
        let mut sheet = tiny_sheet();
        sheet.papers[0].flow = true;
        sheet.papers[0].content_bottom = bad_bottom;
        let error = expect_sheet_validation_error(&sheet);
        assert!(
            error.contains("content_bottom"),
            "unexpected error for {bad_bottom}: {error}"
        );
    }

    let mut sheet = tiny_sheet();
    sheet.papers[0].content_bottom = -0.01;
    let error = expect_sheet_validation_error(&sheet);
    assert!(error.contains("non-negative"), "{error}");
}

#[test]
fn field_kind_agrees_with_comb_slots_and_inputs() {
    let mut sheet = tiny_sheet();
    sheet.papers[0].pages[0].cells[0].field_kind = None;
    let sheet = SheetData::from_json(&sheet.to_json().expect("serialize promoted input"))
        .expect("a joined label cell can carry a promoted input");
    assert!(
        !sheet.papers[0].pages[0].cells[0].fillable(),
        "input carriage alone must not create a hit-testable field"
    );

    let mut sheet = tiny_sheet();
    sheet.papers[0].pages[0].cells.push(comb_cell());
    sheet.papers[0].pages[0].cells[1].field_kind = Some(FieldKind::Text);
    let error = expect_sheet_validation_error(&sheet);
    assert!(error.contains("text field_kind"), "{error}");

    let mut sheet = tiny_sheet();
    sheet.papers[0].pages[0].cells.push(comb_cell());
    sheet.papers[0].pages[0].cells[1].comb = None;
    let error = expect_sheet_validation_error(&sheet);
    assert!(
        error.contains("comb field_kind requires comb geometry"),
        "{error}"
    );

    let mut sheet = tiny_sheet();
    sheet.papers[0].pages[0].cells.push(comb_cell());
    sheet.papers[0].pages[0].cells[1].comb_slots.clear();
    let error = expect_sheet_validation_error(&sheet);
    assert!(
        error.contains("comb field_kind requires comb_slots"),
        "{error}"
    );

    let mut sheet = tiny_sheet();
    sheet.papers[0].pages[0].cells.push(comb_cell());
    sheet.papers[0].pages[0].cells[1].field_kind = None;
    let error = expect_sheet_validation_error(&sheet);
    assert!(
        error.contains("comb geometry requires comb field_kind"),
        "{error}"
    );

    let mut sheet = tiny_sheet();
    sheet.papers[0].pages[0].cells.push(comb_cell());
    sheet.papers[0].pages[0].cells[1].inputs.push(InputData {
        id: "direct-comb-input".to_owned(),
        source_index: Some(20),
        name: "tin".to_owned(),
        max_length: Some(1),
        inset: [0.0, 0.0, 0.0, 0.0],
        style: input_style(),
    });
    let error = expect_sheet_validation_error(&sheet);
    assert!(error.contains("not direct inputs"), "{error}");
}

#[test]
fn middle_anchor_must_be_the_vertical_midpoint() {
    let mut valid = tiny_sheet();
    valid.papers[0].pages[0].captions[0] = value_run();
    SheetData::from_json(&valid.to_json().expect("serialize"))
        .expect("an exact vertical midpoint is valid");

    let mut sheet = valid;
    sheet.papers[0].pages[0].captions[0].anchor_y += 0.02;
    SheetData::from_json(&sheet.to_json().expect("serialize"))
        .expect("the 0.02 point middle-anchor tolerance is inclusive");

    sheet.papers[0].pages[0].captions[0].anchor_y += 0.01;
    let error = expect_sheet_validation_error(&sheet);
    assert!(error.contains("vertical midpoint"), "{error}");
}

#[test]
fn flow_strip_transformed_bounds_are_validated_for_pages_and_overlays() {
    let mut filled = filled_with_strips();
    FilledSheet::from_json(&serde_json::to_string(&filled).expect("serialize"))
        .expect("fixture strips fit the paper");

    filled.papers[0].strips[0].transform = [1.0, 0.0, 0.0, 1.0, 1.0, 0.0];
    filled.papers[0].strips[1].transform = IDENTITY_MATRIX;
    let error = filled
        .validate()
        .expect_err("both strip placements must fit the paper");
    let SheetDataError::Validation(error) = error else {
        panic!("expected validation error")
    };
    assert!(error.contains("strips[0]"), "{error}");
    assert!(error.contains("strips[1]"), "{error}");
}

#[test]
fn singular_transforms_are_rejected() {
    let mut sheet = tiny_sheet();
    sheet.papers[0].pages[0].transform = [1.0, 0.0, 0.0, 0.0, 0.0, 0.0];
    let error = expect_sheet_validation_error(&sheet);
    assert!(error.contains("singular"), "{error}");
}

#[test]
fn non_numeric_transform_entries_are_validation_errors() {
    let mut value = serde_json::to_value(tiny_sheet()).expect("sheet value");
    value["papers"][0]["pages"][0]["transform"][0] = Value::from("bad");
    let error = SheetData::from_json(&value.to_string()).expect_err("non-numeric transform");
    assert!(matches!(error, SheetDataError::Validation(_)), "{error:?}");
}

#[test]
fn transformed_page_bounds_must_stay_on_the_paper() {
    let mut sheet = tiny_sheet();
    sheet.papers[0].pages[0].width = 612.0;
    sheet.papers[0].pages[0].height = 936.0;
    sheet.papers[0].pages[0].transform =
        page_fit_transform(PAPER_WIDTH_PT, PAPER_HEIGHT_PT, 612.0, 936.0).expect("folio transform");
    SheetData::from_json(&sheet.to_json().expect("serialize folio sheet"))
        .expect("612x936 folio fits A4 through the contract transform");

    sheet.papers[0].pages[0].transform = IDENTITY_MATRIX;
    let error = expect_sheet_validation_error(&sheet);
    assert!(error.contains("outside the paper"), "{error}");
}

#[test]
fn comb_slot_input_may_be_missing_in_schema_and_serde() {
    let mut sheet = tiny_sheet();
    sheet.papers[0].pages[0].cells.push(comb_cell());
    sheet.writer_cells.joins.push(TextJoin {
        writer_key: "tiny:tin".to_owned(),
        html_ids: vec!["comb-cell".to_owned()],
        catalog_id: None,
        printed: None,
        reason: None,
    });
    let mut value = serde_json::to_value(&sheet).expect("comb sheet value");
    value["papers"][0]["pages"][0]["cells"][1]["comb_slots"][3]
        .as_object_mut()
        .expect("slot object")
        .remove("input");
    SheetData::from_json(&value.to_string()).expect("missing optional slot input parses");
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    schema_validator(
        &root
            .join("schemas/sheet-data.schema.json")
            .to_string_lossy(),
    )
    .validate(&value)
    .expect("missing optional slot input matches schema");
}

fn schema_validator(path: &str) -> jsonschema::Validator {
    let schema: Value = serde_json::from_str(&std::fs::read_to_string(path).expect("schema file"))
        .expect("schema json");
    jsonschema::validator_for(&schema).expect("valid schema")
}

#[test]
fn committed_text_sources_require_unique_source_indexes() {
    assert!(validate_sheet(&tiny_sheet()).is_ok());

    let mut sheet = tiny_sheet();
    sheet.papers[0].pages[0].captions[0].source_index = None;
    let error = validate_sheet(&sheet)
        .expect_err("a caption without a source index is invalid")
        .to_string();
    assert!(error.contains("missing source index"), "{error}");

    let mut sheet = tiny_sheet();
    sheet.papers[0].pages[0].cells[0].inputs[0].source_index = Some(0);
    let error = validate_sheet(&sheet)
        .expect_err("a duplicate caption/input source index is invalid")
        .to_string();
    assert!(error.contains("duplicates"), "{error}");
}

#[test]
fn validation_rejects_text_outside_the_embedded_print_alphabet() {
    assert!(
        validate_sheet(&tiny_sheet()).is_ok(),
        "the tiny fixture is inside the alphabet"
    );
    let mut sheet = tiny_sheet();
    sheet.papers[0].pages[0].captions[0].text = "BAD 😀".to_owned();
    let error = validate_sheet(&sheet)
        .expect_err("emoji is outside the alphabet")
        .to_string();
    assert!(
        error.contains("U+1F600"),
        "the rejection names the offending scalar: {error}"
    );
    let mut sheet = tiny_sheet();
    sheet.papers[0].pages[0].captions[0].text = "PERCENT ●".to_owned();
    assert!(
        validate_sheet(&sheet).is_ok(),
        "U+25CF is covered by the vendored fallback font"
    );
}

#[test]
fn committed_sheets_pass_structural_validation_without_convert() {
    let mut failures = Vec::new();
    for slug in bir_sheet::embedded_slugs() {
        let data = bir_sheet::embedded_sheet(slug).expect("embedded sheet parses");
        if let Err(error) = bir_sheet::validate_sheet(&data) {
            failures.push(format!("{slug}: {error}"));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn sheet_schema_matches_serde_and_committed_sheets() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let validator = schema_validator(
        &root
            .join("schemas/sheet-data.schema.json")
            .to_string_lossy(),
    );
    let minimal: Value = serde_json::json!({
        "schema_version": 1,
        "slug": "minimal",
        "form_id": "minimal-v1",
        "papers": [{
            "label": "Minimal",
            "width": 595.28,
            "height": 841.89,
            "pages": [{"width": 100.0, "height": 100.0, "bands": []}]
        }],
        "writer_cells": {"derived_joins": [], "rewrites": []}
    });
    validator
        .validate(&minimal)
        .expect("schema accepts serde's defaulted keys when omitted");
    SheetData::from_json(&minimal.to_string()).expect("serde accepts the minimal sheet");

    let value = serde_json::to_value(tiny_sheet()).expect("sheet value");
    validator
        .validate(&value)
        .expect("tiny sheet matches schema");

    let mut unkeyed = serde_json::to_value(tiny_sheet()).expect("sheet value");
    unkeyed["papers"][0]["pages"][0]["cells"][0]["writer_key"] = Value::from("");
    validator
        .validate(&unkeyed)
        .expect("an empty cell writer_key remains valid");
    SheetData::from_json(&unkeyed.to_string()).expect("serde agrees");

    let reject_both = |bad: &Value, label: &str| {
        assert!(!validator.is_valid(bad), "schema rejects {label}");
        assert!(
            SheetData::from_json(&bad.to_string()).is_err(),
            "serde validation rejects {label}"
        );
    };

    let mut bad = value.clone();
    bad["papers"][0]["pages"][0]["captions"][0]["w"] = Value::from(-1.0);
    reject_both(&bad, "negative text width");
    let mut bad = value.clone();
    bad["papers"][0]["pages"][0]["captions"][0]["face"] = Value::from("");
    reject_both(&bad, "empty text face");
    let mut bad = value.clone();
    bad["papers"][0]["pages"][0]["cells"][0]["id"] = Value::from("");
    reject_both(&bad, "empty cell id");
    let mut bad = value.clone();
    bad["writer_cells"]["joins"][0]["writer_key"] = Value::from("");
    reject_both(&bad, "empty join writer_key");
    let mut bad = value.clone();
    bad["papers"][0]["content_bottom"] = Value::from(-0.1);
    reject_both(&bad, "negative content_bottom");
    let mut bad = value.clone();
    bad["papers"][0]["pages"][0]["captions"][0]["w"] = Value::from(10.0);
    bad["papers"][0]["pages"][0]["captions"][0]["h"] = Value::from(0.0);
    reject_both(&bad, "a half-zero text box");
    let mut bad = value.clone();
    bad["papers"][0]["pages"][0]["captions"][0]["w"] = Value::from(10.0);
    bad["papers"][0]["pages"][0]["captions"][0]
        .as_object_mut()
        .expect("caption object")
        .remove("h");
    reject_both(&bad, "a positive width with height defaulted to zero");
    let mut bad = value.clone();
    bad["papers"][0]["pages"][0]["captions"][0]["clip"] = Value::from(true);
    reject_both(&bad, "clipped text without a box");
    let mut bad = value.clone();
    bad["papers"][0]["pages"][0]["captions"][0]["anchor"] = Value::from("middle");
    bad["papers"][0]["pages"][0]["captions"][0]["anchor_y"] = Value::from(0.0);
    reject_both(&bad, "middle-anchored text without a box");
    let mut bad = value.clone();
    bad["papers"][0]["flow"] = Value::from(true);
    bad["papers"][0]["content_bottom"] = Value::from(0.0);
    reject_both(&bad, "flow without a positive content bottom");
    let mut bad = value.clone();
    bad["writer_cells"]["joins"][0]["html_ids"][0] = Value::from("");
    reject_both(&bad, "an empty html_ids target");

    let mut bad = value.clone();
    bad["papers"][0]["pages"][0]["captions"][0]["mid_y"] = Value::from(1.0);
    assert!(!validator.is_valid(&bad), "schema rejects removed fields");
    assert!(
        SheetData::from_json(&bad.to_string()).is_err(),
        "serde rejects them too"
    );

    let sheets = root.join("sheets");
    if sheets.is_dir() {
        let mut count = 0;
        for entry in std::fs::read_dir(sheets).expect("read sheets") {
            let path = entry.expect("sheet entry").path();
            if path
                .extension()
                .is_some_and(|extension| extension == "json")
            {
                let instance: Value =
                    serde_json::from_str(&std::fs::read_to_string(&path).expect("read sheet"))
                        .expect("sheet json");
                validator.validate(&instance).unwrap_or_else(|error| {
                    panic!("{} does not match schema: {error}", path.display())
                });
                SheetData::from_json(&instance.to_string()).unwrap_or_else(|error| {
                    panic!("{} does not match serde: {error}", path.display())
                });
                count += 1;
            }
        }
        assert!(
            count > 0,
            "sheets directory must not contain only non-json files"
        );
    }
}

#[test]
fn filled_model_and_schemas_reject_direct_inputs_on_comb_cells() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let filled_validator = schema_validator(
        &root
            .join("schemas/filled-sheet.schema.json")
            .to_string_lossy(),
    );
    let strip_validator = schema_validator(
        &root
            .join("schemas/flow-strip.schema.json")
            .to_string_lossy(),
    );

    let mut comb = comb_cell();
    comb.inputs.push(InputData {
        id: "comb-direct".to_owned(),
        name: "tin".to_owned(),
        max_length: Some(1),
        inset: [0.0, 0.0, 0.0, 0.0],
        source_index: None,
        style: input_style(),
    });

    let mut page_bad = filled_with_strips();
    page_bad.papers[0].pages[0].cells.push(FilledCell {
        cell: comb.clone(),
        runs: Vec::new(),
    });
    let error = page_bad.validate().expect_err("page comb direct input");
    let detail = validation_detail(error);
    assert!(detail.contains("not direct inputs"), "{detail}");
    let page_value = serde_json::to_value(&page_bad).expect("page filled value");
    assert!(
        !filled_validator.is_valid(&page_value),
        "filled-sheet schema rejects a comb cell with direct inputs"
    );

    let mut strip_bad = filled_with_strips();
    strip_bad.papers[0].strips[1].cells.push(FilledCell {
        cell: comb,
        runs: Vec::new(),
    });
    let error = strip_bad.validate().expect_err("strip comb direct input");
    let detail = validation_detail(error);
    assert!(detail.contains("not direct inputs"), "{detail}");
    let strip_value = serde_json::to_value(&strip_bad.papers[0].strips[1]).expect("strip value");
    assert!(
        !strip_validator.is_valid(&strip_value),
        "flow-strip schema rejects a comb cell with direct inputs"
    );
}

#[test]
fn filled_sheet_flow_strip_and_text_run_schemas_match_serde() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let filled = filled_with_strips();
    let filled_value = serde_json::to_value(&filled).expect("filled value");
    let filled_validator = schema_validator(
        &root
            .join("schemas/filled-sheet.schema.json")
            .to_string_lossy(),
    );
    filled_validator
        .validate(&filled_value)
        .expect("filled sheet matches schema");
    FilledSheet::from_json(&filled_value.to_string()).expect("filled sheet parses");

    let minimal_filled: Value = serde_json::json!({
        "schema_version": 1,
        "slug": "minimal",
        "form_id": "minimal-v1",
        "papers": [{
            "label": "Minimal",
            "width": 595.28,
            "height": 841.89,
            "pages": [{"width": 100.0, "height": 100.0}]
        }]
    });
    filled_validator
        .validate(&minimal_filled)
        .expect("filled schema accepts serde's defaulted keys when omitted");
    FilledSheet::from_json(&minimal_filled.to_string()).expect("minimal filled sheet parses");

    let strip_value = serde_json::to_value(&filled.papers[0].strips[0]).expect("strip value");
    schema_validator(
        &root
            .join("schemas/flow-strip.schema.json")
            .to_string_lossy(),
    )
    .validate(&strip_value)
    .expect("flow strip matches schema");

    let run_value =
        serde_json::to_value(&filled.papers[0].pages[0].cells[0].runs[0]).expect("run value");
    let run_validator = schema_validator(
        &root
            .join("schemas/filled-text-run.schema.json")
            .to_string_lossy(),
    );
    run_validator
        .validate(&run_value)
        .expect("filled text run matches schema");

    let backing = RectRule {
        x: 1.0,
        y: 2.0,
        w: 3.0,
        h: 4.0,
        fill: "#fff".to_owned(),
        stroke: String::new(),
        stroke_width: 0.0,
        matrix: IDENTITY_MATRIX,
    };
    let mut backed_run = filled.papers[0].pages[0].cells[0].runs[0].clone();
    backed_run.backing = Some(backing.clone());
    let backed_value = serde_json::to_value(&backed_run).expect("backed run value");
    run_validator
        .validate(&backed_value)
        .expect("a run backing rectangle matches schema");
    let parsed: FilledTextRun = serde_json::from_value(backed_value).expect("backed run parses");
    assert_eq!(parsed.backing, backed_run.backing);

    let mut backed_filled = filled.clone();
    backed_filled.papers[0].pages[0].cells[0].runs[0].backing = Some(backing);
    filled_validator
        .validate(&serde_json::to_value(&backed_filled).expect("backed filled sheet value"))
        .expect("a filled sheet accepts a run backing rectangle");
}

#[test]
fn malformed_paint_colours_are_rejected_at_validation() {
    for (field, value) in [
        ("caption", "black"),
        ("caption", "#12"),
        ("caption", "#12345g"),
        ("caption", "#11223344"),
        ("rect", "rgb(0,0,0)"),
        ("input", "transparent"),
    ] {
        let mut sheet = tiny_sheet();
        match field {
            "caption" => sheet.papers[0].pages[0].captions[0].colour = value.to_owned(),
            "rect" => {
                let RuleData::Rect(rule) = &mut sheet.papers[0].pages[0].rules[0] else {
                    panic!("first rule is a rect")
                };
                rule.fill = value.to_owned();
            }
            "input" => sheet.papers[0].pages[0].cells[0].inputs[0].style.colour = value.to_owned(),
            _ => unreachable!(),
        }
        let error = expect_sheet_validation_error(&sheet);
        assert!(
            error.contains("hexadecimal"),
            "{field} value {value:?} should be rejected: {error}"
        );
    }

    let mut sheet = tiny_sheet();
    sheet.papers[0].pages[0].captions[0].colour = "#123".to_owned();
    SheetData::from_json(&sheet.to_json().expect("serialize shorthand colour"))
        .expect("#RGB shorthand is valid hexadecimal CSS");
}

#[test]
fn font_weights_are_limited_to_the_vendored_variable_axis() {
    for weight in [0, 1, 399, 701, 1000] {
        let mut sheet = tiny_sheet();
        sheet.papers[0].pages[0].captions[0].weight = weight;
        let error = expect_sheet_validation_error(&sheet);
        assert!(
            error.contains("400..=700"),
            "caption weight {weight} should be rejected: {error}"
        );

        let mut sheet = tiny_sheet();
        sheet.papers[0].pages[0].cells[0].inputs[0].style.weight = weight;
        let error = expect_sheet_validation_error(&sheet);
        assert!(
            error.contains("400..=700"),
            "input weight {weight} should be rejected: {error}"
        );
    }

    for weight in [400, 500, 700] {
        let mut sheet = tiny_sheet();
        sheet.papers[0].pages[0].captions[0].weight = weight;
        sheet.papers[0].pages[0].cells[0].inputs[0].style.weight = weight;
        SheetData::from_json(&sheet.to_json().expect("serialize weight"))
            .expect("weight inside the vendored axis is valid");
    }
}

#[test]
fn validation_rejects_tinos_italic_because_no_italic_face_is_vendored() {
    let mut sheet = tiny_sheet();
    sheet.papers[0].pages[0].captions[0].face = "Tinos".to_owned();
    sheet.papers[0].pages[0].captions[0].italic = true;
    let detail = match sheet.validate() {
        Err(error) => validation_detail(error),
        Ok(()) => panic!("Tinos italic must be rejected"),
    };
    assert!(
        detail.contains("Tinos has no vendored italic face"),
        "{detail}"
    );
}

#[test]
fn validation_accepts_only_the_painter_image_types() {
    for href in [
        "data:image/gif;base64,AAAA",
        "data:image/svg+xml;base64,AAAA",
        "data:image/x-png;base64,AAAA",
    ] {
        let mut sheet = tiny_sheet();
        for rule in &mut sheet.papers[0].pages[0].rules {
            if let RuleData::Image(image) = rule {
                image.href = href.to_owned();
            }
        }
        let detail = match sheet.validate() {
            Err(error) => validation_detail(error),
            Ok(()) => panic!("{href} must be rejected"),
        };
        assert!(
            detail.contains("base64 PNG or JPEG data:image URL"),
            "{href}: {detail}"
        );
    }
}

#[test]
fn continuation_debug_masks_taxpayer_values() {
    let row = OverflowRow {
        row_number: 7,
        values: vec![PLANTED_TIN.to_owned()],
        keys: vec!["frm0000:txtTIN".to_owned()],
    };
    assert_debug_masks("OverflowRow", &row);

    let entry = TruncatedEntry {
        writer_key: "frm0000:txtTIN".to_owned(),
        page_number: 1,
        label: "TIN".to_owned(),
        original_text: PLANTED_TIN.to_owned(),
        rendered_text: PLANTED_TIN.to_owned(),
        kind: TruncationKind::Truncated,
        font_size_pt: 7.5,
    };
    assert_debug_masks("TruncatedEntry", &entry);

    let schedule = OverflowSchedule {
        heading: "Schedule A".to_owned(),
        printed_capacity: 1,
        columns: vec![OverflowColumn {
            heading: "Amount".to_owned(),
            is_amount: true,
            subtotal: Some(PLANTED_TIN.to_owned()),
        }],
        rows: vec![row],
        has_total: true,
    };
    assert_debug_masks("OverflowSchedule", &schedule);

    let report = OverflowReport {
        schedules: vec![schedule],
    };
    assert_debug_masks("OverflowReport", &report);
}

#[test]
fn receipt_page_debug_masks_taxpayer_values() {
    let receipt = ReceiptPage {
        filename: PLANTED_TIN.to_owned(),
        subject: PLANTED_TIN.to_owned(),
        from: PLANTED_TIN.to_owned(),
        to: PLANTED_TIN.to_owned(),
        received_at: PLANTED_TIN.to_owned(),
        email_received_at: Some(PLANTED_TIN.to_owned()),
        authentication_line: Some(PLANTED_TIN.to_owned()),
        body_text: PLANTED_TIN.to_owned(),
        body_html: Some(PLANTED_TIN.to_owned()),
    };
    assert_debug_masks("ReceiptPage", &receipt);
}

#[test]
fn sheet_load_validates_band_row_positions() {
    let mut sheet = embedded_sheet("1801-2018").expect("embedded 1801");
    let band = sheet
        .papers
        .iter_mut()
        .flat_map(|paper| paper.pages.iter_mut())
        .flat_map(|page| page.bands.iter_mut())
        .next()
        .expect("1801 band");
    band.row_y.pop();
    let error = expect_sheet_validation_error(&sheet);
    assert!(error.contains("row_y"), "{error}");
}

#[test]
fn sheet_load_rejects_a_band_row_cell_without_static_cell_data() {
    let json = embedded_sheet_json("1601-fq-2020").expect("embedded sheet json");
    let mut value: Value = serde_json::from_str(json).expect("sheet json");
    let cell = &mut value["papers"][0]["pages"][0]["bands"][0]["rows"][0]["cells"][0]["id"];
    *cell = Value::String("missing-static-cell".to_owned());
    let error = SheetData::from_json(&value.to_string())
        .expect_err("missing static row cell data must reject the sheet");
    let detail = validation_detail(error);
    assert!(detail.contains("has no static cell data"), "{detail}");
}

#[test]
fn sheet_load_rejects_a_rule6_field_outside_its_page_layout() {
    let json = embedded_sheet_json("2550q-2024").expect("embedded sheet json");
    let mut value: Value = serde_json::from_str(json).expect("sheet json");
    let field = &mut value["papers"][0]["pages"][0]["rule6_layout"]["rule6_fields"][0];
    field["band_id"] = Value::String("missing-band".to_owned());
    let error = SheetData::from_json(&value.to_string())
        .expect_err("a missing Rule 6 layout band must reject the sheet");
    let detail = validation_detail(error);
    assert!(
        detail.contains("not one of the page-layout bands"),
        "{detail}"
    );

    let mut value: Value = serde_json::from_str(json).expect("sheet json");
    let field = &mut value["papers"][0]["pages"][0]["rule6_layout"]["rule6_fields"][0];
    field["cell_id"] = Value::String("p2c1".to_owned());
    let error = SheetData::from_json(&value.to_string())
        .expect_err("a cell on another page must reject the sheet");
    let detail = validation_detail(error);
    assert!(detail.contains("missing page cell"), "{detail}");
}
