use std::collections::BTreeMap;

use bir_sheet::*;

fn sheet(slug: &str) -> SheetData {
    embedded_sheet(slug).expect("embedded sheet")
}

fn strip_text(strip: &FlowStrip) -> String {
    strip
        .captions
        .iter()
        .map(|text| text.text.as_str())
        .chain(strip.cells.iter().map(|cell| {
            cell.runs
                .iter()
                .map(|run| run.text.text.as_str())
                .collect::<String>()
                .leak() as &str
        }))
        .collect::<Vec<_>>()
        .join("\n")
}

fn sample_2000ot_15_rows() -> BTreeMap<String, String> {
    let mut fields = BTreeMap::new();
    fields.insert("derived:tin".into(), "00012345300000".into());
    fields.insert("derived:pg2_tin".into(), "00012345300000".into());
    fields.insert("frm2000OT:txtTaxpayerName".into(), "JUANA SANTOS".into());
    fields.insert("frm2000OT:txtPg2TaxpayerName".into(), "JUANA SANTOS".into());
    fields.insert("frm2000OT:txtDateMonth".into(), "01".into());
    fields.insert("frm2000OT:txtDateDay".into(), "15".into());
    fields.insert("frm2000OT:txtDateYear".into(), "2026".into());
    for i in 0..15 {
        let n = i + 1;
        let fmv = 10_000_000.0 + n as f64 * 1_000_000.0;
        fields.insert(
            format!("frm2000OT:sched1A:txtOCTNo{i}"),
            format!("TCT-2026-{n:03}"),
        );
        fields.insert(
            format!("frm2000OT:sched1A:txtTaxDecNo{i}"),
            format!("TD-2026-{n:03}"),
        );
        fields.insert(
            format!("frm2000OT:sched1A:txtLoc{i}"),
            format!("MAKATI CITY PARCEL {n}"),
        );
        fields.insert(format!("frm2000OT:sched1A:txtLot{i}"), "LOT".into());
        fields.insert(
            format!("frm2000OT:sched1A:txtClassification{i}"),
            "CR".into(),
        );
        fields.insert(
            format!("frm2000OT:sched1A:txtArea{i}"),
            format!("{}.00", 200 + n * 10),
        );
        fields.insert(
            format!("frm2000OT:sched1A:txtFMVCol1{i}"),
            format!("{:.2}", fmv - 500_000.0),
        );
        fields.insert(
            format!("frm2000OT:sched1A:txtFMVCol2{i}"),
            format!("{fmv:.2}"),
        );
        fields.insert(
            format!("frm2000OT:sched1A:txtFMVSubTot{i}"),
            format!("{fmv:.2}"),
        );
    }
    fields
}

#[test]
fn band_continuation_shrinks_wide_quantity_values_instead_of_clipping() {
    let data = sheet("1801-2018");
    let mut fields = BTreeMap::new();
    fields.insert("derived:tin".into(), "00012345300000".into());
    fields.insert("frm1801v2018:txtTaxpayerName".into(), "JUANA SANTOS".into());
    fields.insert("frm1801v2018:sched1Area_3".into(), "120000".into());
    fields.insert("frm1801v2018:sched1Fmv_3".into(), "270000".into());
    fields.insert("frm1801v2018:sched1Zonal_3".into(), "300000".into());
    fields.insert("frm1801v2018:sched1Exc_3".into(), "300,000.38".into());
    let report = detect_overflow(&data, &fields).unwrap();
    assert!(
        !report.schedules.is_empty(),
        "the single overflow area row must be detected"
    );
    let output = build_band_continuation_strips(&data, &fields, &report).unwrap();
    let expected_transform = page_fit_transform(
        PAPER_WIDTH_PT,
        PAPER_HEIGHT_PT,
        data.papers[0].pages[0].width,
        data.papers[0].pages[0].height,
    )
    .expect("folio transform");
    assert!(
        output
            .strips
            .iter()
            .all(|strip| strip.transform == expected_transform),
        "band continuation uses the writer's snapped folio transform"
    );
    assert_eq!(
        [expected_transform[4], expected_transform[5]],
        [28.875, 10.125]
    );
    let cell = output
        .strips
        .iter()
        .flat_map(|strip| &strip.cells)
        .find(|cell| cell.cell.id.contains("p2c101"))
        .expect("schedule 1 area cell");
    let run = cell.runs.first().expect("area text run");
    assert_eq!(run.text.text, "120000", "the value stays whole");
    assert_eq!(run.text.align, TextAlign::Right);
    assert!(
        run.text.size < cell.cell.inputs[0].style.size,
        "fixed-size {} would clip in the content box; shrunk to {}",
        cell.cell.inputs[0].style.size,
        run.text.size
    );
    let measured_width = arimo_width_pt(&run.text.text, run.text.size)
        + run.text.letter_spacing * run.text.text.chars().count() as f64;
    assert!(
        measured_width <= run.text.w + 0.02,
        "measured width {measured_width} exceeds the emitted clip width {}",
        run.text.w
    );
    for (cell_fragment, expected) in [
        ("p2c115", TextAlign::Right),
        ("p2c116", TextAlign::Right),
        ("p2c117", TextAlign::Right),
    ] {
        let cell = output
            .strips
            .iter()
            .flat_map(|strip| &strip.cells)
            .find(|cell| cell.cell.id.contains(cell_fragment))
            .unwrap_or_else(|| panic!("missing {cell_fragment}"));
        let run = &cell.runs.first().expect("numeric run").text;
        assert_eq!(run.align, expected, "{cell_fragment}");
        let right_gap = cell.cell.x + cell.cell.w - run.x - run.w;
        if expected == TextAlign::Right {
            assert!(
                (right_gap - 2.96).abs() < 0.001,
                "{cell_fragment} keeps the writer input inset plus 2 pt right padding, got {right_gap}"
            );
        }
    }
}

#[test]
fn band_continuation_carries_2000ot_overflow_rows_on_the_official_grid() {
    let data = sheet("2000-ot-2018");
    let fields = sample_2000ot_15_rows();
    let report = detect_overflow(&data, &fields).unwrap();
    let output = build_band_continuation_strips(&data, &fields, &report).unwrap();
    assert!(
        output.fallback_schedules.is_empty(),
        "unexpected plain fallback"
    );
    assert!(!output.strips.is_empty());
    let mut filled = FilledSheet::empty(&data);
    filled.papers[0].strips.extend(output.strips.clone());
    filled
        .validate()
        .expect("band continuation strips validate");
    assert!(
        output
            .strips
            .iter()
            .all(|strip| strip.kind == FlowStripKind::Band)
    );
    let text = output
        .strips
        .iter()
        .map(strip_text)
        .collect::<Vec<_>>()
        .join("\n");
    assert!(
        text.contains("TCT-2026-006"),
        "first overflow row missing\n{text}"
    );
    assert!(
        text.contains("TCT-2026-015"),
        "last overflow row missing\n{text}"
    );
    assert!(
        text.contains("JUANA SANTOS"),
        "header taxpayer missing\n{text}"
    );
    assert!(text.to_ascii_lowercase().contains("continu"));
}

#[test]
fn band_continuation_1600wp_continues_sequence_numbers_7_to_10() {
    let data = sheet("1600wp-2010");
    let mut fields = BTreeMap::new();
    fields.insert("derived:tin".into(), "00012345300000".into());
    fields.insert("frm1600WP:txtTaxpayerName".into(), "JUANA SANTOS".into());
    fields.insert("frm1600WP:AmendedReturn_1".into(), "true".into());
    fields.insert("frm1600WP:AmendedReturn_2".into(), "false".into());
    fields.insert("frm1600WP:AnyTaxHeld_1".into(), "true".into());
    fields.insert("frm1600WP:AnyTaxHeld_2".into(), "false".into());
    for i in 1..=10 {
        if i <= 6 {
            fields.insert(format!("derived:sched_seq{i}"), i.to_string());
        }
        fields.insert(
            format!("frm1600WP:dtSched:txtFullname{i}"),
            format!("PAYEE {i}"),
        );
        fields.insert(
            format!("frm1600WP:dtSched:amount{i}"),
            format!("{}.00", i * 1000),
        );
        fields.insert(
            format!("frm1600WP:dtSched:taxWithheld{i}"),
            format!("{}.00", i * 100),
        );
        fields.insert(
            format!("frm1600WP:dtSched:drpAtcCode{i}"),
            "WC010".to_string(),
        );
        fields.insert(
            format!("frm1600WP:dtSched:txtRatePercent{i}"),
            "1.50".to_string(),
        );
    }
    let report = detect_overflow(&data, &fields).unwrap();
    let output = build_band_continuation_strips(&data, &fields, &report).unwrap();
    assert!(
        output.fallback_schedules.is_empty(),
        "unexpected plain fallback"
    );
    let identity = output.strips[0]
        .captions
        .iter()
        .find(|caption| caption.id.ends_with("-identity"))
        .expect("fallback taxpayer identity strip");
    assert!(identity.text.contains("TIN: 000-123-453-00000"));
    assert!(identity.text.contains("Taxpayer: JUANA SANTOS"));
    for (box_id, expected) in [("p1c5", "X"), ("p1c6", ""), ("p1c8", "X"), ("p1c9", "")] {
        let cell = output.strips[0]
            .cells
            .iter()
            .find(|cell| cell.cell.id.ends_with(box_id))
            .expect("copied checkbox cell");
        assert_eq!(
            cell.runs
                .iter()
                .map(|run| run.text.text.as_str())
                .collect::<String>(),
            expected,
            "checkbox {box_id} must print only its checked glyph"
        );
        assert!(
            cell.runs
                .iter()
                .all(|run| run.text.align == TextAlign::Center)
        );
    }
    let text = output
        .strips
        .iter()
        .map(strip_text)
        .collect::<Vec<_>>()
        .join("\n");
    for n in 7..=10 {
        assert!(
            text.contains(&format!("PAYEE {n}")),
            "PAYEE {n} missing\n{text}"
        );
        assert!(
            output
                .strips
                .iter()
                .any(|strip| strip.cells.iter().any(|cell| {
                    cell.runs
                        .iter()
                        .map(|run| run.text.text.as_str())
                        .collect::<String>()
                        == n.to_string()
                })),
            "sequence {n} missing"
        );
    }
    let rate_run = output
        .strips
        .iter()
        .flat_map(|strip| &strip.cells)
        .flat_map(|cell| &cell.runs)
        .find(|run| run.text.text == "1.5 %")
        .expect("formatted continuation rate");
    assert_eq!(rate_run.text.align, TextAlign::Center);
    let atc_run = output
        .strips
        .iter()
        .flat_map(|strip| &strip.cells)
        .flat_map(|cell| &cell.runs)
        .find(|run| run.text.text == "WC010")
        .expect("continuation ATC short code");
    assert_eq!(atc_run.text.align, TextAlign::Center);
}

#[test]
fn band_continuation_handles_2552_two_schedules_simultaneously() {
    let data = sheet("2552-2018");
    let mut fields = BTreeMap::new();
    fields.insert("derived:tin".into(), "00012345300000".into());
    fields.insert("frm2552:txtTaxpayerName".into(), "JUANA SANTOS".into());
    fields.insert("frm2552:txtYearEnded".into(), "2026".into());
    for row_no in 1..=8 {
        fields.insert(
            format!("frm2552:txtPg2Pt5Sch1Seller{row_no}"),
            format!("S1-{row_no}"),
        );
        fields.insert(
            format!("frm2552:txtPg2Pt5Sch1TaxDue{row_no}"),
            format!("{}.00", row_no * 100),
        );
        fields.insert(
            format!("frm2552:txtPg2Pt5Sch2Seller{row_no}"),
            format!("S2-{row_no}"),
        );
        fields.insert(
            format!("frm2552:txtPg2Pt5Sch2TaxDue{row_no}"),
            format!("{}.00", row_no * 500),
        );
    }
    fields.insert("frm2552:txtPg2Pt5Sch1TaxDueTot".into(), "3600.00".into());
    fields.insert("frm2552:txtPg2Pt5Sch2TaxDueTot".into(), "18000.00".into());
    let report = detect_overflow(&data, &fields).unwrap();
    assert_eq!(report.schedules.len(), 2);
    let output = build_band_continuation_strips(&data, &fields, &report).unwrap();
    assert!(
        output.fallback_schedules.is_empty(),
        "fallbacks: {:?}",
        output
            .fallback_schedules
            .iter()
            .map(|s| &s.heading)
            .collect::<Vec<_>>()
    );
    assert!(
        output
            .strips
            .iter()
            .any(|strip| strip.id == "page-continuation-s0-p0")
    );
    assert!(
        output
            .strips
            .iter()
            .any(|strip| strip.id == "page-continuation-s1-p0")
    );
    let text = output
        .strips
        .iter()
        .map(strip_text)
        .collect::<Vec<_>>()
        .join("\n");
    assert!(text.contains("S1-6") && text.contains("S2-8"), "{text}");
    assert!(text.contains("3600.00"), "schedule 1 total missing");
    assert!(text.contains("18000.00"), "schedule 2 total missing");
    assert!(
        text.contains("(as on page 2)"),
        "total repeat label missing"
    );
}

#[test]
fn band_continuation_handles_1701a_popup_rows_on_cloned_bands() {
    let data = sheet("1701a-2018");
    let mut fields = BTreeMap::new();
    fields.insert("derived:tin".into(), "00012345300000".into());
    fields.insert("frm1701A:txtTaxpayerName".into(), "JUANA SANTOS".into());
    for n in 1..=3 {
        fields.insert(
            format!("frm1701A:txtmodalPartIVADesc_{n}C1"),
            format!("OTHER INC A {n}"),
        );
        fields.insert(
            format!("frm1701A:txtmodalPartIVA_{n}C2"),
            format!("{n}0000.00"),
        );
        fields.insert(
            format!("frm1701A:txtmodalPartIVA_{n}C3"),
            format!("{n}500.00"),
        );
        fields.insert(
            format!("frm1701A:txtmodalPartIVBDesc_{n}C1"),
            format!("OTHER INC B {n}"),
        );
        fields.insert(
            format!("frm1701A:txtmodalPartIVB_{n}C2"),
            format!("{n}2000.00"),
        );
        fields.insert(
            format!("frm1701A:txtmodalPartIVB_{n}C3"),
            format!("{n}300.00"),
        );
    }
    let report = detect_overflow(&data, &fields).unwrap();
    assert_eq!(report.schedules.len(), 2);
    let output = build_band_continuation_strips(&data, &fields, &report).unwrap();
    assert!(
        output.fallback_schedules.is_empty(),
        "fallbacks: {:?}",
        output
            .fallback_schedules
            .iter()
            .map(|s| &s.heading)
            .collect::<Vec<_>>()
    );
    let text = output
        .strips
        .iter()
        .map(strip_text)
        .collect::<Vec<_>>()
        .join("\n");
    assert!(text.contains("OTHER INC A 1"), "missing A row\n{text}");
    assert!(text.contains("OTHER INC B 3"), "missing B row\n{text}");
}

#[test]
fn negative_money_uses_the_writer_rectangle_for_each_negative_style() {
    let mut parentheses = BTreeMap::new();
    parentheses.insert("frm1702RT:txtPg3Sc2I4.1C1".into(), "LOSS ITEM".into());
    parentheses.insert("frm1702RT:txtPg3Sc2I4.1C2".into(), "LEGAL".into());
    parentheses.insert("frm1702RT:txtPg3Sc2I4.1C3".into(), "-5000.01".into());
    let data = sheet("1702rt-2018c");
    let report = detect_overflow(&data, &parentheses).unwrap();
    let output = build_band_continuation_strips(&data, &parentheses, &report).unwrap();
    let text = output
        .strips
        .iter()
        .map(strip_text)
        .collect::<Vec<_>>()
        .join("\n");
    assert!(
        text.contains("(5,000.01)"),
        "parenthesised negative must leave the split boxes as one rectangle\n{text}"
    );
    assert!(!text.contains("-5000.01"), "{text}");
    let (cell, run) = output
        .strips
        .iter()
        .flat_map(|strip| strip.cells.iter())
        .flat_map(|cell| cell.runs.iter().map(move |run| (cell, run)))
        .find(|(_, run)| run.text.text == "(5,000.01)")
        .expect("parenthesised amount rectangle");
    let right_gap = cell.cell.x + cell.cell.w - run.text.x - run.text.w;
    assert!(
        (right_gap - 2.0).abs() < 0.001,
        "the writer rectangle keeps 1 pt of input inset and 1 pt of right padding, got {right_gap}"
    );

    let long_amount = "-12345678901234.99".to_string();
    let minus_fields = BTreeMap::from([
        ("derived:tin".into(), "00012345300000".into()),
        ("frm1707:txtSellerName".into(), "JUANA SANTOS".into()),
        (
            "frm1707:txtPg2Pt4S3_1Col1".into(),
            "NEGATIVE OVER CAPACITY".into(),
        ),
        ("frm1707:txtPg2Pt4S3_1Col2".into(), long_amount),
    ]);
    let data = sheet("1707-2021");
    let report = detect_overflow(&data, &minus_fields).unwrap();
    let output = build_band_continuation_strips(&data, &minus_fields, &report).unwrap();
    let text = output
        .strips
        .iter()
        .map(strip_text)
        .collect::<Vec<_>>()
        .join("\n");
    assert!(
        text.contains("-12,345,678,901,234.99"),
        "over-capacity minus negative must use one union rectangle\n{text}"
    );
}

#[test]
fn popup_detection_is_ported_for_explicit_runtime_rows() {
    let mut f1707a = BTreeMap::new();
    f1707a.insert(
        "frm1707Av2021:txtS1C2NameOfCorporateStock_1".into(),
        "ALPHA CORP".into(),
    );
    f1707a.insert(
        "frm1707Av2021:txtS1C3SellingPrice_1".into(),
        "50000.00".into(),
    );
    assert_eq!(
        detect_overflow(&sheet("1707a-2021"), &f1707a)
            .unwrap()
            .schedules
            .len(),
        1
    );

    let mut f1700 = BTreeMap::new();
    f1700.insert(
        "frm1700:txtPg2I4_1PartVIEmployerName1".into(),
        "ACME INC".into(),
    );
    f1700.insert("frm1700:txtPg2ISched1c_4_1REG".into(), "120000.00".into());
    assert_eq!(
        detect_overflow(&sheet("1700-2018"), &f1700)
            .unwrap()
            .schedules
            .len(),
        1
    );

    let mut f1702ex = BTreeMap::new();
    f1702ex.insert("frm1702EX:txtPg3Pt6S2I4_1Col1".into(), "SPECIAL DED".into());
    f1702ex.insert("frm1702EX:txtPg3Pt6S2I4_1Col3".into(), "9000.00".into());
    assert_eq!(
        detect_overflow(&sheet("1702ex-2018"), &f1702ex)
            .unwrap()
            .schedules
            .len(),
        1
    );

    let mut f1702mx = BTreeMap::new();
    f1702mx.insert("frm1702MX:txtPg6Sc6_1Col1".into(), "MX DED".into());
    f1702mx.insert("frm1702MX:txtPg6Sc6_1Col3".into(), "8000.00".into());
    assert_eq!(
        detect_overflow(&sheet("1702mx-2018c"), &f1702mx)
            .unwrap()
            .schedules
            .len(),
        1
    );

    let mut f1702rt = BTreeMap::new();
    f1702rt.insert("frm1702RT:txtPg3Sc2I4.1C1".into(), "RT DED".into());
    f1702rt.insert("frm1702RT:txtPg3Sc2I4.1C3".into(), "7000.00".into());
    assert_eq!(
        detect_overflow(&sheet("1702rt-2018c"), &f1702rt)
            .unwrap()
            .schedules
            .len(),
        1
    );
}

#[test]
fn unified_continuation_mixes_band_and_plain_fallback_pages() {
    let data = sheet("1707-2021");
    let mut fields = BTreeMap::new();
    fields.insert("derived:tin".into(), "00012345300000".into());
    fields.insert("frm1707:txtSellerName".into(), "JUANA SANTOS".into());
    for k in 1..=3 {
        fields.insert(format!("frm1707:txtPg2Pt4S2_{k}Col1"), format!("CORP {k}"));
        fields.insert(format!("frm1707:txtPg2Pt4S2_{k}Col2"), format!("{}00", k));
        fields.insert(format!("frm1707:txtPg2Pt4S2_{k}Col3"), format!("CERT-{k}"));
        fields.insert(
            format!("frm1707:txtPg2Pt4S2_{k}Col4"),
            format!("{k}0000.00"),
        );
        fields.insert(
            format!("frm1707:txtPg2Pt4S3_{k}Col1"),
            format!("EXPENSE {k}"),
        );
        fields.insert(format!("frm1707:txtPg2Pt4S3_{k}Col2"), format!("{k}500.25"));
    }
    let strips = continuation_flow_strips(&data, &fields, &[], 612.0, 936.0).unwrap();
    assert!(strips.iter().any(|strip| strip.kind == FlowStripKind::Band));
    assert!(
        strips
            .iter()
            .any(|strip| strip.kind == FlowStripKind::Continuation)
    );
    let band_pos = strips
        .iter()
        .position(|strip| strip.kind == FlowStripKind::Band)
        .unwrap();
    let plain_pos = strips
        .iter()
        .position(|strip| strip.kind == FlowStripKind::Continuation)
        .unwrap();
    assert!(
        band_pos < plain_pos,
        "band pages must precede plain fallback pages"
    );
    let text = strips.iter().map(strip_text).collect::<Vec<_>>().join("\n");
    assert!(text.contains("EXPENSE 1"));
    assert!(text.contains("CORP 1"));
}

#[test]
fn popup_detection_is_ported_for_the_other_registered_popup_forms() {
    let cases: &[(&str, &[(&str, &str)])] = &[
        (
            "1702mx-2018c",
            &[
                ("frm1702MX:txtPg6Sc6_1Col1", "MX DED"),
                ("frm1702MX:txtPg6Sc6_1Col3", "8000.00"),
            ],
        ),
        (
            "1702rt-2018c",
            &[
                ("frm1702RT:txtPg3Sc2I4.1C1", "RT DED"),
                ("frm1702RT:txtPg3Sc2I4.1C3", "7000.00"),
            ],
        ),
    ];
    for (slug, entries) in cases {
        let data = sheet(slug);
        let fields = entries
            .iter()
            .map(|(key, value)| ((*key).to_string(), (*value).to_string()))
            .collect::<BTreeMap<_, _>>();
        let report = detect_overflow(&data, &fields).unwrap();
        assert_eq!(report.schedules.len(), 1, "{slug}");
    }
}

#[test]
fn overwide_band_values_are_kept_whole_instead_of_losing_comb_edge_digits() {
    let data = sheet("1707-2021");
    let long_amount = format!("{}.99", "9".repeat(90));
    let fields = BTreeMap::from([
        ("derived:tin".into(), "00012345300000".into()),
        ("frm1707:txtSellerName".into(), "JUANA SANTOS".into()),
        (
            "frm1707:txtPg2Pt4S3_1Col1".into(),
            "EXTREMELY LONG DOCUMENTARY STAMP TAX AND BROKERAGE EXPENSE DESCRIPTION FOR WHITE BAND TEST".into(),
        ),
        (
            "frm1707:txtPg2Pt4S3_1Col2".into(),
            long_amount.clone(),
        ),
    ]);
    let report = detect_overflow(&data, &fields).unwrap();
    let output = build_band_continuation_strips(&data, &fields, &report).unwrap();
    assert_eq!(output.strips.len(), 1);
    let text = strip_text(&output.strips[0]);
    assert!(
        text.contains("EXTREMELY LONG DOCUMENTARY STAMP TAX AND BROKERAGE EXPENSE DESCRIPTION")
    );
    let digits = "9".repeat(90);
    let mut groups = Vec::new();
    let mut rest = digits.as_str();
    while rest.len() > 3 {
        let split = rest.len() - 3;
        groups.push(&rest[split..]);
        rest = &rest[..split];
    }
    groups.push(rest);
    groups.reverse();
    let rect_amount = format!("{}.99", groups.join(","));
    assert!(text.contains(&rect_amount), "{text}");
    let amount_entries = output
        .truncated_entries
        .iter()
        .filter(|entry| entry.writer_key == "frm1707:txtPg2Pt4S3_1Col2")
        .collect::<Vec<_>>();
    assert_eq!(amount_entries.len(), 1, "{:?}", output.truncated_entries);
    let amount_entry = amount_entries[0];
    assert_eq!(amount_entry.kind, TruncationKind::Shrunk);
    assert_eq!(
        amount_entry.original_text,
        "999,999,999,999,999,999,999,999,999,999,999,999,999,999,999,999,999,999,999,999,999,999,999,999,999,999,999,999,999,999.99"
    );
    assert_eq!(
        amount_entry.rendered_text,
        "999,999,999,999,999,999,999,999,999,999,999,999,999,999,999,999,999,999,999,999,999,999,999,999,999,999,999,999,999,999.99",
        "the oracle formats amount overflow with thousands separators"
    );
    assert!(
        amount_entry.prints_on_additional_sheet(),
        "whole shrunk amount must be listed: {:?}",
        amount_entry.font_size_pt
    );
    let description = output.strips[0]
        .cells
        .iter()
        .flat_map(|cell| cell.runs.iter().map(move |run| (cell, run)))
        .find(|(_, run)| run.text.text.starts_with("EXTREMELY LONG DOCUMENTARY"))
        .expect("overwide description run");
    assert_eq!(description.1.text.align, TextAlign::Left);
    assert!(description.1.text.x >= description.0.cell.x);
    assert!(
        description.1.text.x + description.1.text.w <= description.0.cell.x + description.0.cell.w,
        "overwide run box escapes its cell"
    );
}

#[test]
fn band_capacity_uses_committed_content_bottom() {
    let mut data = sheet("2000-ot-2018");
    let fields = sample_2000ot_15_rows();
    let report = detect_overflow(&data, &fields).unwrap();
    let normal = build_band_continuation_strips(&data, &fields, &report)
        .unwrap()
        .strips
        .len();
    assert!(normal > 0);
    for paper in &mut data.papers {
        paper.content_bottom = 240.0;
    }
    let constrained = build_band_continuation_strips(&data, &fields, &report)
        .unwrap()
        .strips
        .len();
    assert!(
        constrained > normal,
        "lower content_bottom must reduce page capacity: normal {normal}, constrained {constrained}"
    );
}

#[test]
fn malformed_band_row_positions_return_an_error() {
    let mut data = sheet("2000-ot-2018");
    let fields = sample_2000ot_15_rows();
    let report = detect_overflow(&data, &fields).unwrap();
    let band = data
        .papers
        .iter_mut()
        .flat_map(|paper| paper.pages.iter_mut())
        .flat_map(|page| page.bands.iter_mut())
        .next()
        .expect("2000-OT band");
    band.row_y.clear();
    let error = build_band_continuation_strips(&data, &fields, &report)
        .expect_err("short row_y must not be indexed");
    assert!(error.contains("row_y"), "{error}");
}

#[test]
fn malformed_band_row_positions_are_rejected_on_load() {
    let data = sheet("2000-ot-2018");
    let mut value = serde_json::to_value(&data).unwrap();
    let band = value
        .get_mut("papers")
        .and_then(serde_json::Value::as_array_mut)
        .and_then(|papers| papers.get_mut(1))
        .and_then(|paper| paper.get_mut("pages"))
        .and_then(serde_json::Value::as_array_mut)
        .and_then(|pages| pages.first_mut())
        .and_then(|page| page.get_mut("bands"))
        .and_then(serde_json::Value::as_array_mut)
        .and_then(|bands| bands.first_mut())
        .expect("2000-OT band");
    band["row_y"] = serde_json::json!([]);
    let error = SheetData::from_json(&serde_json::to_string(&value).unwrap())
        .expect_err("short row_y must be rejected while loading");
    let bir_sheet::SheetDataError::Validation(detail) = error else {
        panic!("expected a structural validation error: {error}");
    };
    assert!(detail.contains("row_y"), "{detail}");
}

#[test]
fn band_plain_text_uses_writer_fit_and_ellipsis_truncation() {
    let data = sheet("1801-2018");
    let mut fields = BTreeMap::new();
    fields.insert("derived:tin".into(), "00012345300000".into());
    fields.insert("frm1801v2018:txtTaxpayerName".into(), "JUANA SANTOS".into());
    fields.insert("frm1801v2018:sched1Area_3".into(), "120000".into());
    fields.insert(
        "frm1801v2018:sched1Loc_3".into(),
        "EXTREMELY LONG LOCATION DESCRIPTION THAT CANNOT FIT THE OFFICIAL BAND CELL".into(),
    );
    let report = detect_overflow(&data, &fields).unwrap();
    let output = build_band_continuation_strips(&data, &fields, &report).unwrap();
    let cell = output
        .strips
        .iter()
        .flat_map(|strip| &strip.cells)
        .find(|cell| cell.cell.id.contains("p2c99"))
        .expect("schedule 1 location cell");
    let run = cell.runs.first().expect("location text run");
    assert!(run.text.text.ends_with("..."), "{}", run.text.text);
    assert!(run.text.x + run.text.w <= cell.cell.x + cell.cell.w + 0.02);
    let entry = output
        .truncated_entries
        .iter()
        .find(|entry| entry.writer_key == "frm1801v2018:sched1Loc_3")
        .expect("band fit emits the truncated location at fit time");
    assert_eq!(entry.kind, TruncationKind::Truncated);
    assert_eq!(
        entry.original_text,
        "EXTREMELY LONG LOCATION DESCRIPTION THAT CANNOT FIT THE OFFICIAL BAND CELL"
    );
    assert_eq!(entry.rendered_text, run.text.text);
    assert!(entry.prints_on_additional_sheet());
    assert!(entry.label.contains("row 3"), "{}", entry.label);

    let strips =
        continuation_flow_strips_for_report(&data, &fields, &report, &[], 612.0, 936.0).unwrap();
    let plain_text = strips
        .iter()
        .filter(|strip| strip.kind == FlowStripKind::Continuation)
        .flat_map(|strip| strip.cells.iter())
        .flat_map(|cell| cell.runs.iter())
        .map(|run| run.text.text.as_str())
        .collect::<Vec<_>>()
        .join("\n");
    assert!(
        plain_text
            .contains("EXTREMELY LONG LOCATION DESCRIPTION THAT CANNOT FIT THE OFFICIAL BAND CELL"),
        "the additional sheet carries the full location"
    );
}

#[test]
fn literal_ellipsis_in_a_wrapped_band_value_is_not_mistaken_for_truncation() {
    let mut data = sheet("1801-2018");
    for cell in data
        .papers
        .iter_mut()
        .flat_map(|paper| paper.pages.iter_mut())
        .flat_map(|page| page.cells.iter_mut())
    {
        if cell.id == "p2c99" {
            cell.h = 30.0;
        }
    }
    let mut fields = BTreeMap::new();
    fields.insert("derived:tin".into(), "00012345300000".into());
    fields.insert("frm1801v2018:txtTaxpayerName".into(), "JUANA SANTOS".into());
    fields.insert("frm1801v2018:sched1Area_3".into(), "120000".into());
    fields.insert(
        "frm1801v2018:sched1Loc_3".into(),
        "AAAAAAAAAAAAAAAAAAAAAAAAA ... BBBBBBBBBBBBBBBBBBBBBBBBB".into(),
    );
    let report = detect_overflow(&data, &fields).unwrap();
    let output = build_band_continuation_strips(&data, &fields, &report).unwrap();
    let entry = output
        .truncated_entries
        .iter()
        .find(|entry| entry.writer_key == "frm1801v2018:sched1Loc_3")
        .expect("wrapped band fit emits an entry");
    assert_eq!(entry.kind, TruncationKind::Wrapped, "{entry:?}");
    assert!(entry.rendered_text.contains('\n'), "{entry:?}");
    assert_eq!(
        entry.rendered_text.replace('\n', " "),
        "AAAAAAAAAAAAAAAAAAAAAAAAA ... BBBBBBBBBBBBBBBBBBBBBBBBB"
    );
    assert!(
        !entry.prints_on_additional_sheet(),
        "an intact wrapped value must stay off the additional sheet"
    );
}
