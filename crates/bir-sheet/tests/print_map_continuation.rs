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
                            }))
                        || prints_number(&corpus, value);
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

/// Whether `corpus` prints the number `value` holds, in any of the sheet's
/// forms: a rate `10.0` printed `10 %`, an amount `1,000.00` printed `1000`.
fn prints_number(corpus: &str, value: &str) -> bool {
    let Ok(wanted) = value.replace(',', "").trim().parse::<f64>() else {
        return false;
    };
    corpus
        .split(|ch: char| !(ch.is_ascii_digit() || ch == '.' || ch == ','))
        .filter_map(|token| token.replace(',', "").trim_matches('.').parse::<f64>().ok())
        .any(|number| (number - wanted).abs() < 0.005)
}

/// Everything the continuation pages of `strips` print, one text per line.
fn printed_text(strips: &[FlowStrip]) -> String {
    strips
        .iter()
        .flat_map(|strip| {
            strip.captions.iter().map(|text| text.text.clone()).chain(
                strip
                    .cells
                    .iter()
                    .map(|cell| cell.runs.iter().map(|run| run.text.text.as_str()).collect::<String>()),
            )
        })
        .collect::<Vec<_>>()
        .join("\n")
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

/// Each printed schedule column's writer stem and its last printed row:
/// `frm1601EQ:txtTaxBase` printed for rows 1 to 6 is (`frm1601EQ:txtTaxBase`, 6).
fn printed_row_columns(data: &SheetData) -> BTreeMap<String, usize> {
    let joins = data
        .writer_cells
        .joins
        .iter()
        .map(|join| (&join.writer_key, &join.printed))
        .chain(data.writer_cells.money_joins.iter().map(|join| (&join.writer_key, &join.printed)))
        .chain(data.writer_cells.peso_joins.iter().map(|join| (&join.writer_key, &join.printed)));
    let mut columns = BTreeMap::new();
    for (key, printed) in joins {
        if !printed.as_deref().is_some_and(|text| text.to_ascii_lowercase().contains(" row ")) {
            continue;
        }
        let digits = key.len() - key.trim_end_matches(|ch: char| ch.is_ascii_digit()).len();
        if digits == 0 {
            continue;
        }
        let (stem, row) = key.split_at(key.len() - digits);
        let row: usize = row.parse().expect("row digits");
        let last = columns.entry(stem.to_string()).or_insert(row);
        *last = (*last).max(row);
    }
    columns
}

/// Samples whose continuation pages still leave some of these values out:
/// their sheets name the continued rows in other ways (2200M's (A) and (B)
/// columns, 2200P's rows named by product code, 2200S's rows named by key
/// template). The test fails when a sample leaves values out and is not
/// listed here, and when a listed sample prints them all.
const KNOWN_GAPS: &[&str] = &["2200M-03132025", "2200P-03132025", "2200S-06292025"];

/// Every value a sample holds past a printed schedule's last row, in every
/// column the sheet prints for that schedule, is printed on the continuation
/// pages (1601EQ's Part II rows 7 and 8: ATC, tax base, tax rate and tax
/// withheld).
#[test]
fn continued_rows_print_every_printed_column() {
    let mut dropped = Vec::new();
    let mut continued = 0;
    for sample in bir_sheet_test_fixtures::print_map_samples() {
        let data = embedded_sheet(sample.slug).expect("embedded sheet");
        let columns = printed_row_columns(&data);
        // A blank or a zero amount prints nothing, on the sheet as on its
        // continuation pages.
        let blank = |value: &str| {
            value.trim().is_empty() || value.replace(',', "").trim().parse::<f64>().is_ok_and(|number| number == 0.0)
        };
        let past: Vec<&String> = sample
            .fields
            .iter()
            .filter(|(_, value)| !blank(value))
            .filter_map(|(key, _)| {
                let digits = key.len() - key.trim_end_matches(|ch: char| ch.is_ascii_digit()).len();
                let (stem, row) = key.split_at(key.len() - digits);
                let row: usize = row.parse().ok()?;
                columns.get(stem).is_some_and(|last| row > *last).then_some(key)
            })
            .collect();
        if past.is_empty() {
            continue;
        }
        continued += 1;
        let corpus = printed_text(&strips_for_sample(&sample, &[]));
        let corpus_alnum = alnum(&corpus);
        for key in past {
            let value = sample.fields[key].trim();
            let printed = corpus.contains(value)
                || (alnum(value).len() >= 2 && corpus_alnum.contains(&alnum(value)))
                || prints_number(&corpus, value);
            if !printed {
                dropped.push(format!("{}: {key} = {value:?}", sample.sample));
            }
        }
    }
    assert!(continued >= 10, "only {continued} samples continue a schedule");
    let gaps: std::collections::BTreeSet<&str> =
        dropped.iter().filter_map(|line| line.split(':').next()).collect();
    let known: std::collections::BTreeSet<&str> = KNOWN_GAPS.iter().copied().collect();
    assert_eq!(gaps, known, "continuation pages leave out these values:\n{}", dropped.join("\n"));
}

#[test]
fn a_column_named_before_its_part_reads_as_that_column() {
    assert_eq!(
        parse_schedule_row_and_column_pub("Tax Base, Part II row 7"),
        Some(("Part II".to_string(), 7, "Tax Base".to_string()))
    );
    assert_eq!(
        parse_schedule_row_and_column_pub("ATC, Part II row 1 (item 13)"),
        Some(("Part II".to_string(), 1, "ATC".to_string()))
    );
    // The other shapes read as before.
    assert_eq!(
        parse_schedule_row_and_column_pub("OCT/TCT/CCT No. (Schedule 1.A row 1)"),
        Some(("Schedule 1.A".to_string(), 1, "OCT/TCT/CCT No.".to_string()))
    );
    assert_eq!(
        parse_schedule_row_and_column_pub("Schedule 1 continuation row 1 FMV per TD"),
        Some(("Schedule 1".to_string(), 1, "FMV per TD".to_string()))
    );
}
