use std::collections::BTreeMap;

use bir_sheet::*;

fn sheet(slug: &str) -> SheetData {
    embedded_sheet(slug).expect("embedded sheet")
}

fn assert_same_overflow(
    slug: &str,
    fields: &BTreeMap<String, String>,
) -> (bir_print::continuation::OverflowReport, OverflowReport) {
    let data = sheet(slug);
    let oracle = bir_print::continuation::detect_overflow(slug, fields).unwrap();
    let native = detect_overflow(&data, fields).unwrap();
    assert_eq!(
        native.schedules.len(),
        oracle.schedules.len(),
        "{slug} schedule count"
    );
    for (native, oracle) in native.schedules.iter().zip(oracle.schedules.iter()) {
        assert_eq!(native.heading, oracle.heading, "{slug} heading");
        assert_eq!(
            native.printed_capacity, oracle.printed_capacity,
            "{slug} capacity"
        );
        assert_eq!(native.rows.len(), oracle.rows.len(), "{slug} row count");
        for (native_row, oracle_row) in native.rows.iter().zip(oracle.rows.iter()) {
            assert_eq!(
                native_row.row_number, oracle_row.row_number,
                "{slug} row number"
            );
            assert_eq!(native_row.values, oracle_row.values, "{slug} row values");
            assert_eq!(native_row.keys, oracle_row.keys, "{slug} row keys");
        }
        assert_eq!(
            native.columns.len(),
            oracle.columns.len(),
            "{slug} column count"
        );
        for (native_col, oracle_col) in native.columns.iter().zip(oracle.columns.iter()) {
            assert_eq!(
                native_col.heading, oracle_col.heading,
                "{slug} column heading"
            );
            assert_eq!(
                native_col.is_amount, oracle_col.is_amount,
                "{slug} column amount flag"
            );
            assert_eq!(
                native_col.subtotal, oracle_col.subtotal,
                "{slug} column subtotal"
            );
        }
    }
    (oracle, native)
}

fn html_continuation_counts(html: &str) -> (usize, usize) {
    (
        html.matches("<div class=\"page page-continuation-band\"")
            .count(),
        html.matches("<div class=\"page page-continuation\"")
            .count(),
    )
}

fn assert_same_page_counts(slug: &str, fields: &BTreeMap<String, String>, width: f64, height: f64) {
    let data = sheet(slug);
    let doc = bir_print::frozen_html::filled_document_with_report(slug, fields, None).unwrap();
    let strips = continuation_flow_strips(&data, fields, &[], width, height).unwrap();
    let (html_band, html_plain) = html_continuation_counts(&doc.html);
    let native_band = strips
        .iter()
        .filter(|strip| strip.kind == FlowStripKind::Band)
        .count();
    let native_plain = strips
        .iter()
        .filter(|strip| strip.kind == FlowStripKind::Continuation)
        .count();
    assert_eq!(
        native_band, html_band,
        "{slug} band continuation page count"
    );
    assert_eq!(
        native_plain, html_plain,
        "{slug} plain continuation page count"
    );
}

fn sample_2000ot_rows(count: usize) -> BTreeMap<String, String> {
    let mut fields = BTreeMap::new();
    fields.insert("derived:tin".into(), "00012345300000".into());
    fields.insert("frm2000OT:txtTaxpayerName".into(), "JUANA SANTOS".into());
    for index in 0..count {
        fields.insert(
            format!("frm2000OT:sched1A:txtOCTNo{index}"),
            format!("TCT-2026-{:03}", index + 1),
        );
        fields.insert(
            format!("frm2000OT:sched1A:txtFMVSubTot{index}"),
            "1000000.00".into(),
        );
    }
    fields
}

#[test]
fn oracle_matches_2000ot_at_limit_one_over_and_several_pages_over() {
    for count in [5, 6, 30] {
        let fields = sample_2000ot_rows(count);
        assert_same_overflow("2000-ot-2018", &fields);
        assert_same_page_counts("2000-ot-2018", &fields, 612.0, 936.0);
    }
}

#[test]
fn oracle_matches_1707_band_and_plain_fallback_page_counts() {
    let mut fields = BTreeMap::new();
    fields.insert("derived:tin".into(), "00012345300000".into());
    fields.insert("frm1707:txtSellerName".into(), "JUANA SANTOS".into());
    for key in 1..=3 {
        fields.insert(
            format!("frm1707:txtPg2Pt4S2_{key}Col1"),
            format!("CORP {key}"),
        );
        fields.insert(format!("frm1707:txtPg2Pt4S2_{key}Col2"), format!("{key}00"));
        fields.insert(
            format!("frm1707:txtPg2Pt4S2_{key}Col3"),
            format!("CERT-{key}"),
        );
        fields.insert(
            format!("frm1707:txtPg2Pt4S2_{key}Col4"),
            format!("{key}0000.00"),
        );
        fields.insert(
            format!("frm1707:txtPg2Pt4S3_{key}Col1"),
            format!("EXPENSE {key}"),
        );
        fields.insert(
            format!("frm1707:txtPg2Pt4S3_{key}Col2"),
            format!("{key}500.25"),
        );
    }
    assert_same_overflow("1707-2021", &fields);
    assert_same_page_counts("1707-2021", &fields, 612.0, 936.0);
}
