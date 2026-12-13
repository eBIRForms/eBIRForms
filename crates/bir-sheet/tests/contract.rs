use bir_sheet::*;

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
            height: PAPER_HEIGHT_PT - 1.0,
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
                        href: "assets/seal.png".to_owned(),
                        x: 5.0,
                        y: 6.0,
                        w: 7.0,
                        h: 8.0,
                        matrix: IDENTITY_MATRIX,
                    }),
                ],
                captions: vec![TextData {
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
                    mid_y: 34.0,
                    origin: [0.0, 8.0],
                    transform: IDENTITY_MATRIX,
                    letter_spacing: 0.1,
                    word_spacing: 0.2,
                    line_height: 9.6,
                    wrap: false,
                }],
                cells: vec![CellData {
                    id: "p1c0".to_owned(),
                    writer_key: "tiny:name".to_owned(),
                    field_name: "name".to_owned(),
                    kind: CellKind::Field,
                    fillable: true,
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

#[test]
fn tiny_sheet_round_trips_through_json() {
    let sheet = tiny_sheet();
    let json = sheet.to_json().expect("serialize");
    let back = SheetData::from_json(&json).expect("deserialize");
    assert_eq!(back, sheet);
}

#[test]
fn tiny_sheet_lays_out_to_known_ops() {
    let sheet = tiny_sheet();
    let mut filled = FilledSheet::empty(&sheet);
    filled.papers[0].pages[0].cells[0].runs.push(FilledTextRun {
        input_id: Some("p1c0-i".to_owned()),
        slot_index: None,
        text: TextData {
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
            mid_y: 56.0,
            origin: [0.0, 0.0],
            transform: IDENTITY_MATRIX,
            letter_spacing: 0.0,
            word_spacing: 0.0,
            line_height: 9.0,
            wrap: false,
        },
    });

    let pages = layout(&filled);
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

    let Op::Text(caption) = &pages[0].ops[3] else {
        panic!("fourth op is the caption")
    };
    assert_eq!(caption.text, "TINY FORM");
    assert_eq!(caption.face, "Arimo");
    assert_eq!(caption.size, 8.0);
    assert_eq!((caption.x, caption.baseline_y), (20.0, 38.0));
    assert_eq!(caption.matrix, [0.5, 0.0, 0.0, 0.5, 10.0, 10.0]);
    assert_eq!(
        caption.spacing,
        TextSpacing {
            letter: 0.1,
            word: 0.2
        }
    );
    assert_eq!(caption.colour, "#112233");
    assert_eq!(caption.weight, 700);
    assert!(!caption.italic);

    let Op::Text(value) = &pages[0].ops[4] else {
        panic!("last op is the value")
    };
    assert_eq!(value.text, "JUANA");
    assert_eq!(value.size, 7.5);
    assert_eq!((value.x, value.baseline_y), (90.0, 56.0));
}

#[test]
fn page_rule_scale_matches_print_html() {
    let folio = fit_scale(612.0, 936.0);
    assert!((folio - (841.89 - 20.0) / 936.0).abs() < 1e-12);
    assert_eq!(fit_scale(400.0, 500.0), 1.0);
    assert_eq!(fit_scale(612.0, 936.0), fit_scale(612.0, 936.0).min(1.0));
}

#[test]
fn paint_visits_ops_in_layout_order() {
    #[derive(Default)]
    struct Seen(Vec<&'static str>);
    impl Painter for Seen {
        fn rect(&mut self, _: &RectOp) {
            self.0.push("rect")
        }
        fn path(&mut self, _: &PathOp) {
            self.0.push("path")
        }
        fn image(&mut self, _: &ImageOp) {
            self.0.push("image")
        }
        fn text(&mut self, _: &TextOp) {
            self.0.push("text")
        }
    }

    let filled = FilledSheet::empty(&tiny_sheet());
    let pages = layout(&filled);
    let mut seen = Seen::default();
    paint(&pages, &mut seen);
    assert_eq!(seen.0, ["rect", "path", "image", "text"]);
}

#[test]
fn filled_sheet_and_flow_strips_round_trip_and_lay_out() {
    let sheet = tiny_sheet();
    let mut filled = FilledSheet::empty(&sheet);
    let strip_text = TextData {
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
        mid_y: 4.5,
        origin: [0.0, 7.0],
        transform: IDENTITY_MATRIX,
        letter_spacing: 0.0,
        word_spacing: 0.0,
        line_height: 9.0,
        wrap: false,
    };
    filled.papers[0].strips.push(FlowStrip {
        kind: FlowStripKind::TestSend,
        id: "test-send".to_owned(),
        placement: FlowPlacement::Overlay { page_index: 0 },
        width: PAPER_WIDTH_PT,
        height: 9.0,
        transform: IDENTITY_MATRIX,
        rules: Vec::new(),
        captions: vec![strip_text.clone()],
        cells: Vec::new(),
    });
    filled.papers[0].strips.push(FlowStrip {
        kind: FlowStripKind::Continuation,
        id: "continuation".to_owned(),
        placement: FlowPlacement::Page,
        width: 612.0,
        height: 936.0,
        transform: fit_transform(612.0, 936.0, 28.9, 10.0),
        rules: Vec::new(),
        captions: vec![strip_text],
        cells: Vec::new(),
    });

    let json = serde_json::to_string(&filled).expect("serialize filled");
    let back: FilledSheet = serde_json::from_str(&json).expect("deserialize filled");
    assert_eq!(back, filled);

    let pages = layout(&filled);
    assert_eq!(pages.len(), 2);
    assert_eq!(pages[0].ops.len(), 5, "overlay appends to the base page");
    assert_eq!(pages[1].ops.len(), 1, "continuation is its own page");
}

#[test]
fn schema_version_is_checked() {
    let mut json = tiny_sheet().to_json().expect("serialize");
    json = json.replace("\"schema_version\":1", "\"schema_version\":999");
    let error = SheetData::from_json(&json).expect_err("wrong schema version fails");
    assert!(matches!(
        error,
        SheetDataError::SchemaVersion {
            found: 999,
            expected: 1
        }
    ));
}
