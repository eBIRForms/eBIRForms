use bir_sheet::{FlowStripKind, embedded_sheet, fill_sheet, layout};

#[test]
fn fill_sheet_adds_continuation_flow_strips_for_overflowing_rows() {
    let sample = bir_sheet_test_fixtures::print_map_samples()
        .into_iter()
        .find(|sample| sample.slug == "1801-2018" && sample.sample == "1801-09162025")
        .expect("1801 overflow sample");
    let sheet = embedded_sheet(sample.slug).expect("embedded sheet");
    let official_pages: usize = sheet.papers.iter().map(|paper| paper.pages.len()).sum();
    let filled = fill_sheet(&sheet, &sample.fields).expect("fill");
    let strips: Vec<_> = filled
        .papers
        .iter()
        .flat_map(|paper| paper.strips.iter())
        .filter(|strip| {
            matches!(
                strip.kind,
                FlowStripKind::Continuation | FlowStripKind::Band
            )
        })
        .collect();
    assert!(
        !strips.is_empty(),
        "overflowing schedule rows must produce continuation or band strips"
    );
    assert!(
        strips.iter().any(|strip| !strip.cells.is_empty()),
        "continuation strips must carry filled row cells"
    );
    let output_pages = layout(&filled).expect("layout").len();
    assert!(
        output_pages > official_pages,
        "continuation strips must become output pages: official {official_pages}, output {output_pages}"
    );
}

#[test]
fn band_amount_fit_entry_carries_the_whole_logical_amount() {
    let mut fields = std::collections::BTreeMap::new();
    fields.insert("derived:tin".into(), "00012345300000".into());
    fields.insert("frm2000OT:txtTaxpayerName".into(), "JUANA SANTOS".into());
    for index in 0..6 {
        fields.insert(
            format!("frm2000OT:sched1A:txtOCTNo{index}"),
            if index == 5 {
                "TCT-2026-006-EXTRAORDINARILY-LONG-OVERFLOW-IDENTIFIER".into()
            } else {
                format!("TCT-2026-{:03}", index + 1)
            },
        );
        fields.insert(
            format!("frm2000OT:sched1A:txtFMVSubTot{index}"),
            if index == 5 {
                "123456789012345678901234567890123456789012345678901234567890.00".into()
            } else {
                "1000000.00".into()
            },
        );
    }
    let sheet = embedded_sheet("2000-ot-2018").expect("embedded sheet");
    let report = bir_sheet::detect_overflow(&sheet, &fields).expect("overflow report");
    let band_output =
        bir_sheet::build_band_continuation_strips(&sheet, &fields, &report).expect("band strips");
    let filled = fill_sheet(&sheet, &fields).expect("fill");
    let printed: String = filled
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
        .collect();
    let entry = band_output
        .truncated_entries
        .iter()
        .find(|entry| entry.font_size_pt < 5.0)
        .expect("the fitted band amount emits a very-small entry");
    assert_eq!(
        entry.writer_key, "frm2000OT:sched1A:txtFMVSubTot5",
        "the entry names the exact overflow-row writer key"
    );
    // The market value is typed without separators and prints like the
    // amounts beside it, grouped in thousands.
    assert_eq!(
        entry.original_text,
        "123,456,789,012,345,678,901,234,567,890,123,456,789,012,345,678,901,234,567,890.00"
    );
    assert_eq!(
        entry.rendered_text,
        "123,456,789,012,345,678,901,234,567,890,123,456,789,012,345,678,901,234,567,890.00"
    );
    assert!(
        printed
            .matches(
                "123,456,789,012,345,678,901,234,567,890,123,456,789,012,345,678,901,234,567,890.00"
            )
            .count()
            >= 2,
        "additional sheet repeats the whole fitted amount rather than a peso-run prefix"
    );
    let text_entry = band_output
        .truncated_entries
        .iter()
        .find(|entry| {
            entry.original_text == "TCT-2026-006-EXTRAORDINARILY-LONG-OVERFLOW-IDENTIFIER"
        })
        .expect("the fitted band text emits an entry");
    assert_eq!(
        text_entry.writer_key, "frm2000OT:sched1A:txtOCTNo5",
        "plain band entries also name the exact overflow-row writer key"
    );
    assert_eq!(
        text_entry.label, "Schedule 1.A, row 6, OCT/TCT/CCT No.",
        "band entries carry the oracle's official label with the overflow row number"
    );
}
