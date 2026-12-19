use std::collections::BTreeMap;

use bir_sheet::*;

fn plain_continuation_strips(
    data: &SheetData,
    fields: &BTreeMap<String, String>,
    report: &OverflowReport,
    truncated_entries: &[TruncatedEntry],
    width: f64,
    height: f64,
) -> Vec<FlowStrip> {
    bir_sheet::plain_continuation_strips(data, fields, report, truncated_entries, width, height)
        .expect("plain continuation pages")
}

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
    let expected_transform = page_fit_transform(PAPER_WIDTH_PT, PAPER_HEIGHT_PT, 612.0, 936.0)
        .expect("plain continuation transform");
    assert_eq!(strips[0].transform, expected_transform);
    assert_eq!(
        [expected_transform[4], expected_transform[5]],
        [28.875, 10.125]
    );
    let mut filled = FilledSheet::empty(&data);
    filled.papers[0].strips.extend(strips.clone());
    filled
        .validate()
        .expect("plain continuation strips validate");
    let text = strip_text(&strips[0]);
    for expected in [
        "BIR Form No. 2000-OT",
        "Documentary Stamp Tax Declaration/Return (One-Time Transactions)",
        "ADDITIONAL SHEET",
        "TIN:",
        "000-123-453-00000",
        "Taxpayer's Name:",
        "JUANA SANTOS",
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

#[test]
fn drafts_at_limit_one_over_and_several_pages_over_keep_the_html_row_decisions() {
    let data = sheet("2000-ot-2018");
    let mut one_over = BTreeMap::new();
    one_over.insert("derived:tin".into(), "00012345300000".into());
    one_over.insert("frm2000OT:txtTaxpayerName".into(), "JUANA SANTOS".into());
    for i in 0..=5 {
        one_over.insert(format!("frm2000OT:sched1A:txtOCTNo{i}"), format!("TCT-{i}"));
        one_over.insert(
            format!("frm2000OT:sched1A:txtFMVSubTot{i}"),
            "1000000.00".into(),
        );
    }
    let report = detect_overflow(&data, &one_over).unwrap();
    assert_eq!(report.schedules.len(), 1);
    assert_eq!(report.schedules[0].rows.len(), 1);
    assert_eq!(report.schedules[0].rows[0].row_number, 6);

    let mut several = sample_2000ot_15_rows();
    for i in 15..30 {
        let n = i + 1;
        several.insert(
            format!("frm2000OT:sched1A:txtOCTNo{i}"),
            format!("TCT-2026-{n:03}"),
        );
        several.insert(
            format!("frm2000OT:sched1A:txtFMVSubTot{i}"),
            "1000000.00".into(),
        );
    }
    let report = detect_overflow(&data, &several).unwrap();
    assert_eq!(report.schedules[0].rows.len(), 25);
    let strips = plain_continuation_strips(&data, &several, &report, &[], 612.0, 936.0);
    assert!(
        strips.len() >= 2,
        "25 overflow rows must span several plain pages"
    );
    let row_numbers = strips
        .iter()
        .flat_map(|strip| strip.cells.iter())
        .filter(|cell| cell.cell.id.ends_with("-number"))
        .filter_map(|cell| cell.runs.first())
        .filter_map(|run| run.text.text.parse::<usize>().ok())
        .collect::<Vec<_>>();
    assert_eq!(row_numbers.first(), Some(&6));
    assert_eq!(row_numbers.last(), Some(&30));
    assert_eq!(row_numbers.len(), 25);
}

fn one_column_schedule(
    heading: &str,
    rows: usize,
    values: impl Fn(usize) -> String,
    subtotal: Option<String>,
) -> OverflowSchedule {
    let has_total = subtotal.is_some();
    OverflowSchedule {
        heading: heading.into(),
        printed_capacity: 5,
        columns: vec![OverflowColumn {
            heading: "Description".into(),
            is_amount: false,
            subtotal,
        }],
        rows: (1..=rows)
            .map(|row_number| OverflowRow {
                row_number,
                values: vec![values(row_number)],
                keys: Vec::new(),
            })
            .collect(),
        has_total,
    }
}

#[test]
fn a_last_rows_subtotal_counts_against_the_remaining_page_height() {
    let short_schedule = one_column_schedule("Schedule A", 13, |row| format!("SHORT {row}"), None);
    let tall_text = "x ".repeat(3500);
    let total_schedule = OverflowSchedule {
        heading: "Schedule B".into(),
        printed_capacity: 5,
        columns: vec![OverflowColumn {
            heading: "Amount".into(),
            is_amount: false,
            subtotal: Some("1,000.00".into()),
        }],
        rows: vec![OverflowRow {
            row_number: 6,
            values: vec![tall_text.clone()],
            keys: Vec::new(),
        }],
        has_total: true,
    };
    let report = OverflowReport {
        schedules: vec![short_schedule, total_schedule],
    };
    let data = sheet("2000-ot-2018");
    let strips = plain_continuation_strips(&data, &BTreeMap::new(), &report, &[], 612.0, 936.0);
    assert_eq!(strips.len(), 2);
    let first = strips[0]
        .cells
        .iter()
        .flat_map(|cell| cell.runs.iter())
        .map(|run| run.text.text.as_str())
        .collect::<String>();
    let second = strips[1]
        .cells
        .iter()
        .flat_map(|cell| cell.runs.iter())
        .map(|run| run.text.text.as_str())
        .collect::<String>();
    assert!(first.contains("SHORT 13"), "first page text: {first}");
    assert!(!first.contains(&tall_text));
    assert!(second.contains(&tall_text));
    assert!(second.contains("1,000.00"));
}

#[test]
fn wide_tables_keep_original_geometry_under_the_writer_clip() {
    let mut columns = vec![
        OverflowColumn {
            heading: "Description".into(),
            is_amount: false,
            subtotal: None,
        },
        OverflowColumn {
            heading: "Place of Removal".into(),
            is_amount: false,
            subtotal: None,
        },
        OverflowColumn {
            heading: "Taxable Volume".into(),
            is_amount: false,
            subtotal: None,
        },
    ];
    for index in 0..9 {
        columns.push(OverflowColumn {
            heading: format!("Amount {index}"),
            is_amount: true,
            subtotal: None,
        });
    }
    for index in 0..5 {
        columns.push(OverflowColumn {
            heading: format!("Rate {index}"),
            is_amount: false,
            subtotal: None,
        });
    }
    let mut values = vec!["X".repeat(20), "X".repeat(20), "999,999,999,999.99".into()];
    values.extend((0..9).map(|_| "1,000.00".to_string()));
    values.extend((0..5).map(|_| "4%".to_string()));
    let report = OverflowReport {
        schedules: vec![OverflowSchedule {
            heading: "Schedule 1".into(),
            printed_capacity: 10,
            columns,
            rows: vec![OverflowRow {
                row_number: 11,
                values,
                keys: Vec::new(),
            }],
            has_total: false,
        }],
    };
    let data = sheet("2200m-2018");
    let strips = plain_continuation_strips(&data, &BTreeMap::new(), &report, &[], 612.0, 936.0);
    assert_eq!(strips.len(), 1);
    let strip = &strips[0];
    let clip = strip
        .clip
        .expect("wide continuation table has a group clip");
    assert!(
        clip.x + clip.w > strip.width,
        "the writer-visible clip is wider than the nominal strip"
    );
    let rightmost_cell = strip
        .cells
        .iter()
        .map(|cell| cell.cell.x + cell.cell.w)
        .fold(0.0_f64, f64::max);
    assert!(
        rightmost_cell > strip.width,
        "the original overwide geometry must not be rewritten to the strip width: rightmost {rightmost_cell}, strip {}",
        strip.width
    );
    for column in 0..17 {
        assert!(
            strip
                .cells
                .iter()
                .any(|cell| cell.cell.id == format!("continuation-s0-r0-c{column}")),
            "column {column} value cell was dropped"
        );
    }
}

#[test]
fn truncated_entries_produce_plain_pages_even_without_row_overflow() {
    let data = sheet("1702mx-2018c");
    let truncated = vec![TruncatedEntry {
        writer_key: "writer:registeredName".into(),
        page_number: 1,
        label: "Registered Name".into(),
        original_text: "VERY LONG REGISTERED NAME FOR TEST".into(),
        rendered_text: "VERY LONG REGISTERED...".into(),
        kind: bir_sheet::TruncationKind::Truncated,
        font_size_pt: 6.5,
    }];
    let strips = plain_continuation_strips(
        &data,
        &BTreeMap::new(),
        &OverflowReport::default(),
        &truncated,
        612.0,
        936.0,
    );
    assert_eq!(strips.len(), 1);
    let text = strips[0]
        .captions
        .iter()
        .map(|caption| caption.text.as_str())
        .chain(
            strips[0]
                .cells
                .iter()
                .flat_map(|cell| cell.runs.iter())
                .map(|run| run.text.text.as_str()),
        )
        .collect::<Vec<_>>()
        .join(" ");
    assert!(text.contains("Entries continued from the form"), "{text}");
    assert!(text.contains("Registered Name"));
    assert!(text.contains("VERY LONG REGISTERED NAME FOR TEST"));
}

#[test]
fn form_2550m_continuation_period_matches_the_writer_year_only() {
    let fields = BTreeMap::from([
        ("frm2550m:RtnYear".to_string(), "08".to_string()),
        ("frm2550m:txtYear".to_string(), "2022".to_string()),
    ]);
    assert_eq!(
        extract_header_meta_pub("2550m-2007", &fields).period,
        "2022"
    );

    let truncated = [TruncatedEntry {
        writer_key: "writer:description".into(),
        page_number: 1,
        label: "Description".into(),
        original_text: "LONG DESCRIPTION".into(),
        rendered_text: "LONG...".into(),
        kind: TruncationKind::Truncated,
        font_size_pt: 6.5,
    }];
    for (height, expected_transform) in [
        (1008.0, [0.8154, 0.0, 0.0, 0.8154, 48.0, 10.125]),
        (936.0, [0.8781, 0.0, 0.0, 0.8781, 28.875, 10.125]),
    ] {
        let strips = plain_continuation_strips(
            &sheet("2550m-2007"),
            &fields,
            &OverflowReport::default(),
            &truncated,
            612.0,
            height,
        );
        assert_eq!(
            strips[0].transform, expected_transform,
            "{height} transform"
        );
        let period = strips[0]
            .cells
            .iter()
            .find(|cell| cell.cell.id == "continuation-p1-period")
            .and_then(|cell| cell.runs.first())
            .expect("2550M continuation period");
        assert_eq!(period.text.text, "2022");
        assert_eq!(period.text.x, 440.0, "{height} period x");
        assert_eq!(period.text.y, 73.5, "{height} period y");
    }
}

#[test]
fn continuation_header_uses_oracle_casing_spacing_and_print_line_boxes() {
    let data = sheet("2000-ot-2018");
    let fields = sample_2000ot_15_rows();
    let report = detect_overflow(&data, &fields).unwrap();
    let strips = plain_continuation_strips(&data, &fields, &report, &[], 612.0, 936.0);
    let strip = strips.first().expect("continuation strip");
    let sheet_label = strip
        .captions
        .iter()
        .find(|caption| caption.id == "continuation-p1-sheet-label")
        .expect("sheet label");
    assert_eq!(sheet_label.text, "ADDITIONAL SHEET");
    assert_eq!(sheet_label.letter_spacing, 0.4);
    let first_value = strip
        .cells
        .iter()
        .find(|cell| cell.cell.id == "continuation-s0-r0-c0")
        .and_then(|cell| cell.runs.first())
        .expect("first continuation value");
    assert_eq!(first_value.text.line_height, 10.5);
    assert_eq!(first_value.text.h, 10.5);
    let tin = strip
        .cells
        .iter()
        .find(|cell| cell.cell.id == "continuation-p1-tin")
        .and_then(|cell| cell.runs.first())
        .expect("TIN metadata");
    assert!((tin.text.y - 60.75).abs() < 0.001, "{}", tin.text.y);
    assert!(
        strip.rules.iter().any(|rule| matches!(
            rule,
            RuleData::Path(path) if path.d == "M 28 81.25 L 584 81.25"
        )),
        "missing continuation header rule at the oracle flow position"
    );
}

#[test]
fn continuation_metadata_splits_bold_labels_from_regular_values() {
    let data = sheet("2000-ot-2018");
    let fields = sample_2000ot_15_rows();
    let report = detect_overflow(&data, &fields).unwrap();
    let strips = plain_continuation_strips(&data, &fields, &report, &[], 612.0, 936.0);
    let strip = strips.first().expect("continuation strip");
    let tin_label = strip
        .captions
        .iter()
        .find(|caption| caption.id == "continuation-p1-tin-label")
        .expect("TIN label");
    assert_eq!(tin_label.text, "TIN:");
    assert_eq!(tin_label.weight, 700);
    let tin_value = strip
        .cells
        .iter()
        .find(|cell| cell.cell.id == "continuation-p1-tin")
        .and_then(|cell| cell.runs.first())
        .expect("TIN value");
    assert_eq!(tin_value.text.text, "000-123-453-00000");
    assert_eq!(tin_value.text.weight, 400);
    assert!(tin_value.text.x > tin_label.x);
}

#[test]
fn continuation_table_headers_bottom_align_their_wrapped_line_stacks() {
    let sample = bir_sheet_test_fixtures::print_map_samples()
        .into_iter()
        .find(|sample| sample.sample == "1707A-12312023")
        .expect("1707A print-map fixture");
    let data = sheet(sample.slug);
    let report = detect_overflow(&data, &sample.fields).unwrap();
    let strips = plain_continuation_strips(&data, &sample.fields, &report, &[], 612.0, 936.0);
    let strip = strips.first().expect("1707A continuation strip");
    let header_rule = strip
        .rules
        .iter()
        .filter_map(|rule| match rule {
            RuleData::Rect(rect) => Some(rect),
            _ => None,
        })
        .find(|rect| rect.x == 50.0 && rect.y > 100.0)
        .expect("first generated table header rule");
    for (id, lines) in [
        ("continuation-schedule-0-number-heading", 1usize),
        ("continuation-schedule-0-column-0", 2),
        ("continuation-schedule-0-column-3", 1),
    ] {
        let caption = strip
            .captions
            .iter()
            .find(|caption| caption.id == id)
            .expect("header caption");
        assert_eq!(caption.h, lines as f64 * 10.5, "{id}");
        assert!(
            (caption.y + caption.h - (header_rule.y + header_rule.h - 3.75)).abs() < 0.001,
            "{id} bottom {} != cell content bottom {}",
            caption.y + caption.h,
            header_rule.y + header_rule.h - 3.75
        );
    }
}

#[test]
fn popup_table_widths_use_bold_intrinsic_widths_and_webkit_distribution() {
    let data = sheet("1702ex-2018");
    let mut fields = BTreeMap::new();
    for (row, description, basis, amount) in [
        (1, "DEDUCTION FOUR", "RA 0004", "4,000.00"),
        (2, "DEDUCTION FIVE", "RA 0005", "5,000.00"),
    ] {
        fields.insert(
            format!("frm1702EX:txtPg3Pt6S2I4_{row}Col1"),
            description.into(),
        );
        fields.insert(format!("frm1702EX:txtPg3Pt6S2I4_{row}Col2"), basis.into());
        fields.insert(format!("frm1702EX:txtPg3Pt6S2I4_{row}Col3"), amount.into());
    }
    let report = detect_overflow(&data, &fields).unwrap();
    let strips = plain_continuation_strips(&data, &fields, &report, &[], 612.0, 936.0);
    let strip = strips.first().expect("continuation strip");
    let widths = (0..3)
        .map(|column| {
            strip
                .cells
                .iter()
                .find(|cell| cell.cell.id == format!("continuation-s0-r0-c{column}"))
                .unwrap_or_else(|| panic!("missing column {column}"))
                .cell
                .w
                + 8.0
        })
        .collect::<Vec<_>>();
    assert!(
        (284.0..=290.0).contains(&widths[0]),
        "description column width {:?}",
        widths
    );
    assert!(
        (139.0..=146.0).contains(&widths[1]),
        "legal-basis column width {:?}",
        widths
    );
    assert!(
        (101.0..=108.0).contains(&widths[2]),
        "amount column width {:?}",
        widths
    );
}

#[test]
fn plain_continuation_capacity_uses_committed_content_bottom() {
    let mut data = sheet("2000-ot-2018");
    let fields = sample_2000ot_15_rows();
    let report = detect_overflow(&data, &fields).unwrap();
    data.papers[0].content_bottom = 831.6516;
    let tall = plain_continuation_strips(&data, &fields, &report, &[], 612.0, 936.0).len();
    data.papers[0].content_bottom = 300.0;
    let short = plain_continuation_strips(&data, &fields, &report, &[], 612.0, 936.0).len();
    assert!(
        short > tall,
        "short content bottom must repaginate: short={short}, tall={tall}"
    );
}

#[test]
fn wrapped_only_entries_do_not_produce_continuation_pages() {
    let data = sheet("1702mx-2018c");
    let entries = vec![TruncatedEntry {
        writer_key: "frm1702MX:txtTaxpayerName".into(),
        page_number: 1,
        label: "Registered Name".into(),
        original_text: "A WRAPPED BUT COMPLETE NAME".into(),
        rendered_text: "A WRAPPED BUT\nCOMPLETE NAME".into(),
        kind: TruncationKind::Wrapped,
        font_size_pt: 7.5,
    }];
    assert!(
        plain_continuation_strips(
            &data,
            &BTreeMap::new(),
            &OverflowReport::default(),
            &entries,
            612.0,
            936.0,
        )
        .is_empty()
    );
}

#[test]
fn shrunk_entries_follow_the_writer_legibility_threshold() {
    let data = sheet("1702mx-2018c");
    let entry = |kind, font_size_pt| TruncatedEntry {
        writer_key: "frm1702MX:txtTaxpayerName".into(),
        page_number: 1,
        label: "Registered Name".into(),
        original_text: "12345678901234567890".into(),
        rendered_text: "12345678901234567890".into(),
        kind,
        font_size_pt,
    };
    assert!(
        plain_continuation_strips(
            &data,
            &BTreeMap::new(),
            &OverflowReport::default(),
            &[entry(TruncationKind::Shrunk, 4.99)],
            612.0,
            936.0,
        )
        .len()
            == 1
    );
    assert!(
        plain_continuation_strips(
            &data,
            &BTreeMap::new(),
            &OverflowReport::default(),
            &[entry(TruncationKind::Shrunk, 5.0)],
            612.0,
            936.0,
        )
        .is_empty()
    );
}

#[test]
fn truncated_entries_are_measured_and_repaginated_with_real_widths() {
    let data = sheet("2000-ot-2018");
    let fields = BTreeMap::new();
    let entries = (0..10)
        .map(|index| TruncatedEntry {
            writer_key: format!("frm2000OT:sched1A:txtLoc{index}"),
            page_number: 1,
            label: format!("Item {index}"),
            original_text: "W".repeat(70),
            rendered_text: format!("{}...", "W".repeat(30)),
            kind: TruncationKind::Truncated,
            font_size_pt: 7.5,
        })
        .collect::<Vec<_>>();
    let strips = plain_continuation_strips(
        &data,
        &fields,
        &OverflowReport {
            schedules: Vec::new(),
        },
        &entries,
        612.0,
        936.0,
    );
    assert!(
        strips.len() > 1,
        "70 wide uppercase characters cannot be treated as one line"
    );
    let first_row = strips[0]
        .cells
        .iter()
        .find(|cell| cell.cell.id == "continuation-p1-truncated-r0-c2")
        .and_then(|cell| cell.runs.first())
        .expect("full-entry cell");
    assert!(
        first_row.text.h > 20.0,
        "measured row height {:?}",
        first_row
    );
}

#[test]
fn low_committed_content_bottom_keeps_an_over_tall_row_whole_like_the_writer() {
    let mut data = sheet("2000-ot-2018");
    let mut fields = BTreeMap::new();
    fields.insert("derived:tin".into(), "00012345300000".into());
    fields.insert("frm2000OT:txtTaxpayerName".into(), "JUANA SANTOS".into());
    for i in 0..=5 {
        fields.insert(format!("frm2000OT:sched1A:txtOCTNo{i}"), format!("TCT-{i}"));
        fields.insert(
            format!("frm2000OT:sched1A:txtFMVSubTot{i}"),
            "1000000.00".into(),
        );
    }
    let report = detect_overflow(&data, &fields).unwrap();
    assert_eq!(report.schedules[0].rows.len(), 1);
    data.papers[0].content_bottom = 150.0;
    let strips = bir_sheet::plain_continuation_strips(&data, &fields, &report, &[], 612.0, 936.0)
        .expect("the writer keeps one over-tall row whole instead of failing");
    assert!(!strips.is_empty());
}
