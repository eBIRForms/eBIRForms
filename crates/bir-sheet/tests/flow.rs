use bir_sheet::*;

#[test]
fn receipt_strip_is_a_page_and_carries_the_receipt_text() {
    let receipt = ReceiptPage {
        filename: "receipt.eml".to_string(),
        subject: "EBS eMail Receipt".to_string(),
        from: "bir@example.test".to_string(),
        to: "filer@example.test".to_string(),
        received_at: "2026-01-02T03:04:05Z".to_string(),
        email_received_at: Some("02 Jan 2026 03:04".to_string()),
        authentication_line: Some("Sender authentication passed".to_string()),
        body_text: "fallback must not print".to_string(),
        body_html: Some("<p>This confirms <b>receipt</b>.</p><p>Second paragraph.</p>".to_string()),
    };
    let strip = receipt_strips(&receipt, 612.0, 936.0)
        .into_iter()
        .next()
        .expect("one receipt page");
    assert_eq!(strip.kind, FlowStripKind::Receipt);
    assert_eq!(strip.placement, FlowPlacement::Page);
    let expected_transform = page_fit_transform(PAPER_WIDTH_PT, PAPER_HEIGHT_PT, 612.0, 936.0)
        .expect("receipt folio transform");
    assert_eq!(strip.transform, expected_transform);
    assert_eq!(
        [expected_transform[4], expected_transform[5]],
        [28.875, 10.125]
    );
    let text = strip
        .captions
        .iter()
        .map(|line| line.text.as_str())
        .collect::<Vec<_>>()
        .join("\n");
    assert!(!text.contains("File: receipt.eml"));
    assert!(text.contains("EBS eMail Receipt"));
    assert!(text.contains("02 Jan 2026 03:04"));
    assert!(text.contains("Sender authentication passed"));
    assert!(text.contains("This confirms receipt."));
    assert!(text.contains("Second paragraph."));
    assert!(!text.contains("fallback must not print"));
    assert!(!text.contains("<b>"));
    assert!(text.contains("<bir@example.test>"));

    let no_sender = ReceiptPage {
        from: String::new(),
        ..receipt
    };
    let strips = receipt_strips(&no_sender, 612.0, 936.0);
    assert!(
        strips[0]
            .captions
            .iter()
            .all(|line| !line.text.contains('<'))
    );
}

#[test]
fn test_send_warns_every_base_and_flow_page() {
    let sheet = embedded_sheet("0619e-2018").expect("embedded sheet");
    let mut filled = FilledSheet::empty(&sheet);
    let receipt = ReceiptPage {
        filename: "receipt.eml".to_string(),
        subject: "subject".to_string(),
        from: "from".to_string(),
        to: "to".to_string(),
        received_at: "date".to_string(),
        email_received_at: None,
        authentication_line: None,
        body_text: "body".to_string(),
        body_html: None,
    };
    filled.papers[0]
        .strips
        .extend(receipt_strips(&receipt, 612.0, 936.0));
    apply_test_send_strips(&mut filled);

    let warning = "Test send: not filed. Nothing reached the BIR.";
    assert_eq!(
        filled.papers[0]
            .strips
            .iter()
            .filter(|strip| strip.kind == FlowStripKind::TestSend)
            .count(),
        filled.papers[0].pages.len()
    );
    assert!(filled.papers[0].strips.iter().any(|strip| {
        strip.kind == FlowStripKind::Receipt
            && strip.captions.iter().any(|line| line.text == warning)
    }));
    for paper in &filled.papers {
        for strip in paper
            .strips
            .iter()
            .filter(|strip| strip.kind == FlowStripKind::TestSend)
        {
            assert!(strip.captions.iter().any(|line| line.text == warning));
            assert_eq!(strip.width, paper.width);
            assert_eq!(strip.height, 9.0);
            assert_eq!(strip.transform, IDENTITY_MATRIX);
            let FlowPlacement::Overlay { page_index } = strip.placement else {
                panic!("a test-send warning overlays a form page")
            };
            let page_top = paper.pages[page_index].transform[5];
            assert!(
                strip.height <= page_top,
                "the warning stays in the {page_top} pt paper margin above the scaled form"
            );
        }
    }
    filled.validate().expect("flow strips validate");
    let pages = layout(&filled).expect("flow layout");
    assert!(pages.len() > sheet.papers[0].pages.len());
    assert!(
        pages
            .iter()
            .all(|page| { page.size_pt == [PAPER_WIDTH_PT, PAPER_HEIGHT_PT] })
    );
}

fn assert_identity_matrix(matrix: [f64; 6]) {
    let expected = IDENTITY_MATRIX;
    for index in 0..6 {
        assert!(
            (matrix[index] - expected[index]).abs() < 1e-9,
            "matrix[{index}] is {}, expected {}",
            matrix[index],
            expected[index]
        );
    }
}

#[test]
fn test_send_base_warning_baseline_and_descender_stay_inside_nine_points() {
    let sheet = embedded_sheet("0619e-2018").expect("embedded sheet");
    let mut filled = FilledSheet::empty(&sheet);
    apply_test_send_strips(&mut filled);

    let pages = layout(&filled).expect("flow layout");
    let caption = pages[0]
        .ops
        .iter()
        .find_map(|op| match op {
            Op::Text(text) if text.text == "Test send: not filed. Nothing reached the BIR." => {
                Some(text)
            }
            _ => None,
        })
        .expect("base-page warning");

    assert_identity_matrix(caption.matrix);
    assert!((caption.anchor_y - 6.926_757_812_5).abs() < 1e-9);
    let descent = caption.size * 434.0 / 2048.0;
    assert!(caption.anchor_y > 0.0);
    assert!(caption.anchor_y < 9.0);
    assert!(caption.anchor_y + descent <= 9.0 + 1e-9);
}

#[test]
fn test_send_flow_page_warning_uses_the_absolute_writer_strip() {
    let sheet = embedded_sheet("0619e-2018").expect("embedded sheet");
    let mut filled = FilledSheet::empty(&sheet);
    let paper_width = filled.papers[0].width;
    let width = 612.0;
    let height = 936.0;
    let transform = page_fit_transform(PAPER_WIDTH_PT, PAPER_HEIGHT_PT, width, height)
        .expect("flow strip transform");
    filled.papers[0].strips.push(FlowStrip {
        kind: FlowStripKind::Continuation,
        id: "page-continuation".to_string(),
        placement: FlowPlacement::Page,
        width,
        height,
        transform,
        clip: writer_visible_clip_rect(transform),
        rules: Vec::new(),
        captions: Vec::new(),
        cells: Vec::new(),
    });
    apply_test_send_strips(&mut filled);

    let base_pages = filled.papers[0].pages.len();
    let pages = layout(&filled).expect("flow layout");
    let continuation_page = &pages[base_pages];
    let rule = continuation_page
        .ops
        .iter()
        .find_map(|op| match op {
            Op::Rect(rect) if rect.fill == "#ffffff" => Some(rect),
            _ => None,
        })
        .expect("warning background");
    assert_eq!(rule.x, 0.0);
    assert_eq!(rule.y, 0.0);
    assert_eq!(rule.w, paper_width);
    assert_eq!(rule.h, 9.0);
    assert_identity_matrix(rule.matrix);

    let caption = continuation_page
        .ops
        .iter()
        .find_map(|op| match op {
            Op::Text(text) if text.text == "Test send: not filed. Nothing reached the BIR." => {
                Some(text)
            }
            _ => None,
        })
        .expect("continuation warning");
    assert_eq!(caption.box_x, 0.0);
    assert_eq!(caption.box_y, 0.0);
    assert_eq!(caption.w, paper_width);
    assert_eq!(caption.h, 9.0);
    assert_identity_matrix(caption.matrix);
}

#[test]
fn receipt_body_wraps_and_paginates_without_losing_lines() {
    let long = format!(
        "{} {}",
        "W".repeat(700),
        (0..120)
            .map(|n| format!("line-{n}"))
            .collect::<Vec<_>>()
            .join("\n")
    );
    let receipt = ReceiptPage {
        filename: "receipt.eml".to_string(),
        subject: "subject".to_string(),
        from: "from".to_string(),
        to: "to".to_string(),
        received_at: "date".to_string(),
        email_received_at: None,
        authentication_line: None,
        body_text: long.clone(),
        body_html: None,
    };
    let strips = receipt_strips(&receipt, 612.0, 936.0);
    assert!(strips.len() > 1, "long receipt must paginate");
    let joined = strips
        .iter()
        .flat_map(|strip| &strip.captions)
        .filter(|caption| caption.id.starts_with("receipt-body-"))
        .map(|caption| caption.text.as_str())
        .collect::<Vec<_>>()
        .join(" ");
    assert!(joined.contains("line-0"));
    assert!(joined.contains("line-119"));
    for strip in &strips {
        for caption in &strip.captions {
            assert!(caption.y + caption.h <= strip.height + 0.02, "{caption:?}");
        }
    }
}
