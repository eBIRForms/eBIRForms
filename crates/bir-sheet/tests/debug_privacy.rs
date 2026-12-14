const PLANTED: &str = "planted-taxpayer-value-123-456-789";

fn assert_masks(debug: String) {
    assert!(
        !debug.contains(PLANTED),
        "Debug output exposes the planted value: {debug}"
    );
}

#[test]
fn flow_receipt_debug_masks_values() {
    let receipt = bir_sheet::ReceiptPage {
        filename: PLANTED.to_string(),
        subject: PLANTED.to_string(),
        from: PLANTED.to_string(),
        to: PLANTED.to_string(),
        received_at: PLANTED.to_string(),
        email_received_at: Some(PLANTED.to_string()),
        authentication_line: Some(PLANTED.to_string()),
        body_text: PLANTED.to_string(),
        body_html: Some(PLANTED.to_string()),
    };
    assert_masks(format!("{receipt:?}"));
}

#[test]
fn continuation_debug_masks_values() {
    let row = bir_sheet::OverflowRow {
        row_number: 21,
        values: vec![PLANTED.to_string()],
        keys: vec!["writer-key".to_string()],
    };
    assert_masks(format!("{row:?}"));

    let entry = bir_sheet::TruncatedEntry {
        writer_key: "writer-key".to_string(),
        page_number: 1,
        label: PLANTED.to_string(),
        original_text: PLANTED.to_string(),
        rendered_text: PLANTED.to_string(),
        kind: bir_sheet::TruncationKind::Truncated,
        font_size_pt: 6.5,
    };
    assert_masks(format!("{entry:?}"));

    let column = bir_sheet::OverflowColumn {
        heading: "Amount".to_string(),
        is_amount: true,
        subtotal: Some(PLANTED.to_string()),
    };
    assert_masks(format!("{column:?}"));

    let schedule = bir_sheet::OverflowSchedule {
        heading: PLANTED.to_string(),
        printed_capacity: 1,
        columns: vec![column],
        rows: vec![row],
        has_total: false,
    };
    assert_masks(format!("{schedule:?}"));
    assert_masks(format!(
        "{:?}",
        bir_sheet::OverflowReport {
            schedules: vec![schedule]
        }
    ));
}

#[test]
fn header_and_band_output_debug_mask_values() {
    let header = bir_sheet::HeaderMetaPub {
        tin: PLANTED.to_string(),
        taxpayer_name: PLANTED.to_string(),
        period: PLANTED.to_string(),
    };
    assert_masks(format!("{header:?}"));

    let output = bir_sheet::BandContinuationOutput {
        strips: Vec::new(),
        fallback_schedules: Vec::new(),
        truncated_entries: Vec::new(),
    };
    let debug = format!("{output:?}");
    assert!(debug.contains("strips_len"));
    assert!(debug.contains("fallback_schedules_len"));
}

#[test]
fn fill_error_debug_masks_values() {
    let error = bir_sheet::SheetDataError::Validation(format!("bad value {PLANTED}"));
    assert_masks(format!("{error:?}"));
}
