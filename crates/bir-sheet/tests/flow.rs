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
