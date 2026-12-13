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
                        name: "name".to_owned(),
                        max_length: Some(20),
                        inset: [1.0, 1.0, 1.0, 1.0],
                        style: input_style(),
                    }],
                    comb: None,
                    comb_slots: Vec::new(),
                }],
                bands: Vec::new(),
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
    }
}

fn filled_tiny() -> FilledSheet {
    let sheet = tiny_sheet();
    let mut filled = FilledSheet::empty(&sheet);
    filled.papers[0].pages[0].cells[0].runs.push(FilledTextRun {
        input_id: Some("p1c0-i".to_owned()),
        slot_index: None,
        text: value_run(),
    });
    filled
}

#[test]
fn tiny_sheet_round_trips_through_json() {
    let sheet = tiny_sheet();
    let json = sheet.to_json().expect("serialize");
    let back = SheetData::from_json(&json).expect("deserialize");
    assert_eq!(back, sheet);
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
    assert_eq!(value.anchor_y, 56.0);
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
fn page_rule_scale_and_placement_match_print_html_numbers() {
    let folio = fit_scale(612.0, 936.0).expect("folio scale");
    assert!((folio - 0.8780876068376068).abs() < 1e-12);
    assert_eq!(fit_scale(400.0, 500.0).expect("small scale"), 1.0);

    let transform = page_fit_transform(595.28, 841.89, 612.0, 936.0).expect("page transform");
    assert!((transform[0] - 0.8780876068376068).abs() < 1e-12);
    assert_eq!(transform[1], 0.0);
    assert_eq!(transform[2], 0.0);
    assert!((transform[3] - 0.8780876068376068).abs() < 1e-12);
    assert!((transform[4] - 28.94519230769231).abs() < 1e-12);
    assert_eq!(transform[5], 10.0);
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
    }
    assert_eq!(paint(&pages, &mut Failing).unwrap_err(), "rect failed");
}

fn strip_text() -> TextData {
    TextData {
        id: "strip".to_owned(),
        text: "TEST".to_owned(),
        x: 0.0,
        y: 0.0,
        w: 0.0,
        h: 0.0,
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
        rules: Vec::new(),
        captions: vec![strip_text()],
        cells: Vec::new(),
    });
    filled.papers[0].strips.push(FlowStrip {
        kind: FlowStripKind::Continuation,
        id: "continuation".to_owned(),
        placement: FlowPlacement::Page,
        width: 612.0,
        height: 936.0,
        transform: fit_transform(612.0, 936.0, 28.9, 10.0).expect("continuation transform"),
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
    assert_eq!(pages[1].ops.len(), 1, "continuation is its own page");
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

fn schema_validator(path: &str) -> jsonschema::Validator {
    let schema: Value = serde_json::from_str(&std::fs::read_to_string(path).expect("schema file"))
        .expect("schema json");
    jsonschema::validator_for(&schema).expect("valid schema")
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
    schema_validator(
        &root
            .join("schemas/filled-text-run.schema.json")
            .to_string_lossy(),
    )
    .validate(&run_value)
    .expect("filled text run matches schema");
}
