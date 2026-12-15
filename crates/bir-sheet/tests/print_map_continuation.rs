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

fn alnum(text: &str) -> String {
    text.chars()
        .filter(|ch| ch.is_ascii_alphanumeric())
        .map(|ch| ch.to_ascii_uppercase())
        .collect()
}

#[test]
fn v2_print_map_fixtures_drive_continuation_counts_and_contents() {
    let samples = bir_sheet_test_fixtures::print_map_samples();
    let v2_samples = samples.iter().take(80).collect::<Vec<_>>();
    assert_eq!(v2_samples.len(), 80);
    assert_eq!(v2_samples[0].sample, "1600PT-062025");
    assert_eq!(v2_samples[79].sample, "2307-certificate");

    let expected_pages = [
        ("1601EQ-2025Q1", 1usize, 0usize),
        ("1700-2025-others", 0, 1),
        ("1701A-122025-joint-many", 1, 0),
        ("1701A-122025-joint-more", 1, 0),
        ("1701A-122025-more", 1, 0),
        ("1702EX-122025-popups", 0, 2),
        ("1707-07152025", 1, 1),
        ("1707-08292025", 1, 1),
        ("1707A-12312023", 0, 2),
        ("1707A-12312024", 0, 1),
        ("1800-03112025", 2, 0),
        ("1801-09152025", 2, 0),
        ("1801-09162025", 6, 0),
        ("2000-062025", 2, 0),
        ("2000OT-06152025", 1, 0),
        ("2000OT-06162025", 0, 1),
        ("2200M-03132025", 0, 1),
        ("2200M-03142025", 0, 1),
        ("2200P-03132025", 0, 1),
        ("2200S-06292025", 0, 1),
    ];

    for sample in v2_samples {
        let data = embedded_sheet(sample.slug).expect("embedded sheet");
        let report = detect_overflow(&data, &sample.fields)
            .unwrap_or_else(|error| panic!("{} detect overflow: {error}", sample.sample));
        let output = build_band_continuation_strips(&data, &sample.fields, &report)
            .unwrap_or_else(|error| panic!("{} band continuation: {error}", sample.sample));
        let truncated_entries = Vec::new();
        let fallback_report = OverflowReport {
            schedules: output.fallback_schedules,
        };
        let first_page = data.papers[0].pages[0].clone();
        let plain = plain_continuation_strips(
            &data,
            &sample.fields,
            &fallback_report,
            &truncated_entries,
            first_page.width,
            first_page.height,
        );
        if let Some((_, expected_band, expected_plain)) = expected_pages
            .iter()
            .find(|(name, _, _)| *name == sample.sample)
        {
            assert_eq!(
                (output.strips.len(), plain.len()),
                (*expected_band, *expected_plain),
                "{} continuation page count",
                sample.sample
            );
        } else {
            assert!(
                output.strips.is_empty() && plain.is_empty(),
                "{} unexpectedly produced continuation pages",
                sample.sample
            );
        }

        let mut strips = output.strips;
        strips.extend(plain);
        let corpus = strips
            .iter()
            .flat_map(|strip| {
                strip
                    .captions
                    .iter()
                    .map(|text| text.text.clone())
                    .chain(strip.cells.iter().map(|cell| {
                        cell.runs
                            .iter()
                            .map(|run| run.text.text.as_str())
                            .collect::<String>()
                    }))
                    .collect::<Vec<_>>()
            })
            .collect::<Vec<_>>()
            .join("\n");
        let corpus_alnum = alnum(&corpus);
        let corpus_no_commas = corpus.replace(',', "");
        for schedule in &report.schedules {
            for row in &schedule.rows {
                for (column_index, value) in row.values.iter().enumerate() {
                    let value = value.trim();
                    if value.is_empty() {
                        continue;
                    }
                    let amount = schedule
                        .columns
                        .get(column_index)
                        .is_some_and(|column| column.is_amount);
                    let present = corpus.contains(value)
                        || (!amount
                            && alnum(value).len() >= 2
                            && corpus_alnum.contains(&alnum(value)))
                        || (amount && corpus_no_commas.contains(&value.replace(',', "")))
                        || (amount
                            && value.split_once('.').is_some_and(|(whole, _)| {
                                corpus_no_commas.contains(&whole.replace(',', ""))
                            }));
                    assert!(
                        present,
                        "{} missing schedule value {value:?} from row {}",
                        sample.sample, row.row_number
                    );
                }
            }
        }
        if !strips.is_empty() {
            let mut filled = FilledSheet::empty(&data);
            filled.papers[0].strips.extend(strips);
            filled
                .validate()
                .unwrap_or_else(|error| panic!("{} flow strips validate: {error}", sample.sample));
        }
    }
}

fn strips_for_sample(
    sample: &bir_sheet_test_fixtures::PrintMapSample,
    truncated_entries: &[TruncatedEntry],
) -> Vec<FlowStrip> {
    let data = embedded_sheet(sample.slug).expect("embedded sheet");
    let report = detect_overflow(&data, &sample.fields).expect("detect overflow");
    let output =
        build_band_continuation_strips(&data, &sample.fields, &report).expect("band continuation");
    let fallback_report = OverflowReport {
        schedules: output.fallback_schedules,
    };
    let first_page = data.papers[0].pages[0].clone();
    let mut strips = output.strips;
    strips.extend(plain_continuation_strips(
        &data,
        &sample.fields,
        &fallback_report,
        truncated_entries,
        first_page.width,
        first_page.height,
    ));
    strips
}

fn transformed_anchor_y(strip: &FlowStrip, text: &str) -> f64 {
    strip
        .cells
        .iter()
        .flat_map(|cell| cell.runs.iter())
        .find(|run| run.text.text == text)
        .map(|run| strip.transform[3] * run.text.anchor_y + strip.transform[5])
        .unwrap_or_else(|| panic!("missing strip value {text:?}"))
}

#[test]
fn continuation_strip_values_match_v2_oracle_vertical_positions() {
    let samples = bir_sheet_test_fixtures::print_map_samples();
    let by_name = |name: &str| {
        samples
            .iter()
            .find(|sample| sample.sample == name)
            .unwrap_or_else(|| panic!("missing print-map sample {name}"))
    };

    let strips = strips_for_sample(by_name("1707A-12312023"), &[]);
    let gain = transformed_anchor_y(&strips[0], "GAIN CO 4");
    assert!(
        (gain - 141.465).abs() <= 0.5,
        "1707A continuation row baseline {gain} differs from the v2 oracle 141.465"
    );

    let strips = strips_for_sample(by_name("1702EX-122025-popups"), &[]);
    let ra = transformed_anchor_y(&strips[0], "RA 0004");
    assert!(
        (ra - 235.641).abs() <= 0.5,
        "1702EX continuation row baseline {ra} differs from the v2 oracle 235.641"
    );

    let entries = [TruncatedEntry {
        writer_key: "fixture".into(),
        page_number: 2,
        label: "Schedule 1, row 9, (XM060 other 1) Description (specify)".into(),
        original_text: "SAND AND GRAVEL".into(),
        rendered_text: "truncated...".into(),
        kind: TruncationKind::Truncated,
        font_size_pt: 7.5,
    }];
    let strips = strips_for_sample(by_name("2200M-03142025"), &entries);
    let sand = transformed_anchor_y(&strips[0], "SAND AND GRAVEL");
    assert!(
        (sand - 258.033).abs() <= 0.5,
        "2200M truncated-entry baseline {sand} differs from the v2 oracle 258.033"
    );
}
