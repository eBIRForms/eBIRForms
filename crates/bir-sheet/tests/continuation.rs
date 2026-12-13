use std::collections::BTreeMap;

use bir_sheet::*;

fn sheet(slug: &str) -> SheetData {
    embedded_sheet(slug).expect("embedded sheet")
}

fn sample_2000ot_15_rows() -> BTreeMap<String, String> {
    let mut f = BTreeMap::new();
    f.insert("derived:tin".into(), "00012345300000".into());
    f.insert("frm2000OT:txtTaxpayerName".into(), "JUANA SANTOS".into());
    f.insert("frm2000OT:txtDateMonth".into(), "01".into());
    f.insert("frm2000OT:txtDateDay".into(), "15".into());
    f.insert("frm2000OT:txtDateYear".into(), "2026".into());

    for i in 0..15 {
        let n = i + 1;
        let fmv = 10_000_000.0 + (n as f64) * 1_000_000.0;
        f.insert(
            format!("frm2000OT:sched1A:txtOCTNo{i}"),
            format!("TCT-2026-{n:03}"),
        );
        f.insert(
            format!("frm2000OT:sched1A:txtTaxDecNo{i}"),
            format!("TD-2026-{n:03}"),
        );
        f.insert(
            format!("frm2000OT:sched1A:txtLoc{i}"),
            format!("MAKATI CITY PARCEL {n}"),
        );
        f.insert(format!("frm2000OT:sched1A:txtLot{i}"), "LOT".into());
        f.insert(
            format!("frm2000OT:sched1A:txtClassification{i}"),
            "CR".into(),
        );
        f.insert(
            format!("frm2000OT:sched1A:txtArea{i}"),
            format!("{}.00", 200 + n * 10),
        );
        f.insert(
            format!("frm2000OT:sched1A:txtFMVCol1{i}"),
            format!("{:.2}", fmv - 500_000.0),
        );
        f.insert(
            format!("frm2000OT:sched1A:txtFMVCol2{i}"),
            format!("{fmv:.2}"),
        );
        f.insert(
            format!("frm2000OT:sched1A:txtFMVSubTot{i}"),
            format!("{fmv:.2}"),
        );
    }
    f
}

fn sample_1800_18_rows() -> BTreeMap<String, String> {
    let mut f = BTreeMap::new();
    f.insert("frm1800v2018:txtTIN1".into(), "000".into());
    f.insert("frm1800v2018:txtTIN2".into(), "123".into());
    f.insert("frm1800v2018:txtTIN3".into(), "453".into());
    f.insert("frm1800v2018:txtTaxpayerName".into(), "JUANA SANTOS".into());
    f.insert("frm1800v2018:txtDateMonth".into(), "02".into());
    f.insert("frm1800v2018:txtDateDay".into(), "10".into());
    f.insert("frm1800v2018:txtDateYear".into(), "2026".into());

    for i in 0..18 {
        let n = i + 1;
        f.insert(
            format!("frm1800v2018:schedA:txtParticulars{i}"),
            format!("Cash gift to donee #{n} — bank transfer reference REF-2026-{n:03}"),
        );
        f.insert(
            format!("frm1800v2018:schedA:txtFairMarketValue{i}"),
            format!("{:.2}", 100_000.0 * n as f64),
        );
    }
    f
}

fn sample_1600wp_10_rows() -> BTreeMap<String, String> {
    let mut f = BTreeMap::new();
    f.insert("frm1600WP:txtTIN1".into(), "000".into());
    f.insert("frm1600WP:txtTIN2".into(), "123".into());
    f.insert("frm1600WP:txtTIN3".into(), "453".into());
    f.insert("frm1600WP:txtBranchCode".into(), "00000".into());
    f.insert("frm1600WP:txtTaxpayerName".into(), "JUANA SANTOS".into());
    f.insert("derived:from_date".into(), "03152026".into());

    for i in 1..=10 {
        let amt = 50_000.0 * i as f64;
        let tax = amt * 0.10;
        f.insert(
            format!("frm1600WP:dtSched:txtTin{i}"),
            format!("123-456-{:03}-00000", 780 + i),
        );
        f.insert(
            format!("frm1600WP:dtSched:txtFullname{i}"),
            format!("PAYEE WINNER NUMBER {i}"),
        );
        f.insert(format!("frm1600WP:dtSched:drpAtcCode{i}"), "WB191".into());
        f.insert(
            format!("frm1600WP:dtSched:naturePayment{i}"),
            "Winnings or prizes in horse races".into(),
        );
        f.insert(format!("frm1600WP:dtSched:amount{i}"), format!("{amt:.2}"));
        f.insert(format!("frm1600WP:dtSched:txtRatePercent{i}"), "10%".into());
        f.insert(
            format!("frm1600WP:dtSched:taxWithheld{i}"),
            format!("{tax:.2}"),
        );
    }
    f
}

fn strip_text(strip: &FlowStrip) -> String {
    strip
        .captions
        .iter()
        .map(|text| text.text.as_str())
        .chain(
            strip
                .cells
                .iter()
                .flat_map(|cell| cell.runs.iter().map(|run| run.text.text.as_str())),
        )
        .collect::<Vec<_>>()
        .join("\n")
}

#[test]
fn detects_2000ot_15_rows_overflow() {
    let data = sheet("2000-ot-2018");
    let fields = sample_2000ot_15_rows();
    let report = detect_overflow(&data, &fields).unwrap();
    assert_eq!(report.schedules.len(), 1);
    let sched = &report.schedules[0];
    assert_eq!(sched.heading, "Schedule 1.A");
    assert_eq!(sched.printed_capacity, 5);
    assert_eq!(sched.rows.len(), 10);
    assert_eq!(sched.rows[0].row_number, 6);
    assert_eq!(sched.rows[9].row_number, 15);
    assert_eq!(sched.columns.len(), 9);
    assert_eq!(sched.columns[0].heading, "OCT/TCT/CCT No.");
    assert_eq!(
        sched.columns[8].heading,
        "Sub-total (between Columns 1 & 2)"
    );
    assert!(sched.has_total);
    assert_eq!(sched.columns[8].subtotal.as_deref(), Some("205,000,000.00"));
    assert_eq!(
        report.warning_lines(),
        vec!["Schedule 1.A: 10 rows are on an additional sheet"]
    );
}

#[test]
fn detects_1800_18_rows_overflow() {
    let data = sheet("1800-2018");
    let fields = sample_1800_18_rows();
    let report = detect_overflow(&data, &fields).unwrap();
    assert_eq!(report.schedules.len(), 1);
    let sched = &report.schedules[0];
    assert_eq!(sched.heading, "Schedule A");
    assert_eq!(sched.printed_capacity, 5);
    assert_eq!(sched.rows.len(), 13);
    assert_eq!(sched.rows[0].row_number, 6);
    assert_eq!(sched.rows[12].row_number, 18);
    assert_eq!(sched.columns.len(), 2);
    assert_eq!(sched.columns[0].heading, "Particulars");
    assert_eq!(sched.columns[1].heading, "Fair Market Value");
    assert!(sched.has_total);
    assert_eq!(sched.columns[1].subtotal.as_deref(), Some("15,600,000.00"));
    assert_eq!(
        report.warning_lines(),
        vec!["Schedule A: 13 rows are on an additional sheet"]
    );
}

#[test]
fn detects_1600wp_non_growable_overflow() {
    let data = sheet("1600wp-2010");
    let fields = sample_1600wp_10_rows();
    let report = detect_overflow(&data, &fields).unwrap();
    assert_eq!(report.schedules.len(), 1);
    let sched = &report.schedules[0];
    assert_eq!(sched.heading, "Schedule 1.1");
    assert_eq!(sched.printed_capacity, 6);
    assert_eq!(sched.rows.len(), 4);
    assert_eq!(sched.rows[0].row_number, 7);
    assert_eq!(sched.rows[3].row_number, 10);
    assert_eq!(sched.columns.len(), 7);
    assert_eq!(sched.columns[0].heading, "TIN");
    assert_eq!(sched.columns[1].heading, "Individual/Corporation");
    assert_eq!(
        report.warning_lines(),
        vec!["Schedule 1.1: 4 rows are on an additional sheet"]
    );
}

#[test]
fn continuation_coverage_starts_after_the_printed_rows() {
    assert!(!continuation_covers_key(
        "1601c-2018",
        "frm1601c:sched1:txtMonthYear0"
    ));
    assert!(!continuation_covers_key(
        "2200a-2020",
        "frm2200Av2020:txtSched1_xa_others3_Atc"
    ));
    assert!(continuation_covers_key(
        "1601c-2018",
        "frm1601c:sched1:txtMonthYear3"
    ));
    assert!(continuation_covers_key(
        "2200a-2020",
        "frm2200Av2020:txtSched1_xa_others4_Atc"
    ));
}

#[test]
fn detects_1601c_schedule_i_fourth_row_overflow() {
    let data = sheet("1601c-2018");
    let mut fields = BTreeMap::new();
    for i in 0..4 {
        fields.insert(
            format!("frm1601c:sched1:txtMonthYear{i}"),
            format!("0{}/2026", i + 1),
        );
        fields.insert(
            format!("frm1601c:sched1:txtDatePaid{i}"),
            format!("0{}/10/2026", i + 1),
        );
        fields.insert(
            format!("frm1601c:sched1:txtBankCode{i}"),
            format!("AAB-{i}"),
        );
        fields.insert(format!("frm1601c:sched1:txtNumber{i}"), format!("REF-{i}"));
        fields.insert(
            format!("frm1601c:sched1:txtTaxPaid{i}"),
            "100.00".to_string(),
        );
        fields.insert(
            format!("frm1601c:sched1:txtShouldTaxDue{i}"),
            "125.00".to_string(),
        );
        fields.insert(
            format!("frm1601c:sched1:txtAdjustments{i}"),
            "25.00".to_string(),
        );
    }
    let report = detect_overflow(&data, &fields).unwrap();
    let sched = report
        .schedules
        .iter()
        .find(|s| s.heading == "Schedule I")
        .expect("Schedule I overflow");
    assert_eq!(sched.printed_capacity, 3);
    assert_eq!(sched.rows.len(), 1);
    assert_eq!(sched.rows[0].row_number, 4);
    assert_eq!(sched.rows[0].values[0], "04/2026");
}

#[test]
fn no_overflow_produces_empty_report_and_no_continuation_strips() {
    let data = sheet("2000-ot-2018");
    let mut fields = BTreeMap::new();
    for i in 0..5 {
        fields.insert(format!("frm2000OT:sched1A:txtOCTNo{i}"), format!("TCT-{i}"));
        fields.insert(
            format!("frm2000OT:sched1A:txtFMVSubTot{i}"),
            "1000000.00".into(),
        );
    }
    let report = detect_overflow(&data, &fields).unwrap();
    assert!(report.is_empty());
    assert_eq!(report.summary(), None);
    assert!(plain_continuation_strips(&data, &fields, &report, &[], 612.0, 936.0).is_empty());
}

#[test]
fn continuation_strip_carries_header_columns_rows_and_subtotal() {
    let data = sheet("2000-ot-2018");
    let fields = sample_2000ot_15_rows();
    let report = detect_overflow(&data, &fields).unwrap();
    let strips = plain_continuation_strips(&data, &fields, &report, &[], 612.0, 936.0);
    assert_eq!(strips.len(), 1);
    assert_eq!(strips[0].kind, FlowStripKind::Continuation);
    assert_eq!(strips[0].placement, FlowPlacement::Page);
    let text = strip_text(&strips[0]);
    for expected in [
        "BIR Form No. 2000-OT",
        "Documentary Stamp Tax Declaration/Return (One-Time Transactions)",
        "Additional sheet",
        "TIN: 000-123-453-00000",
        "Taxpayer's Name: JUANA SANTOS",
        "01/15/2026",
        "Schedule 1.A (continued)",
        "TCT-2026-006",
        "TCT-2026-015",
        "Subtotal (additional rows)",
        "205,000,000.00",
    ] {
        assert!(text.contains(expected), "missing {expected:?}\n{text}");
    }
}
