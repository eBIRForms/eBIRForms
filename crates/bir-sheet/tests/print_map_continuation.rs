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

/// Each printed schedule column's writer stem, its last printed row and the
/// schedule its captions name: `frm1601EQ:txtTaxBase` printed for rows 1 to 6
/// of Part II is (`frm1601EQ:txtTaxBase`, (6, "Part II")).
fn printed_row_columns(data: &SheetData) -> BTreeMap<String, (usize, String)> {
    let joins = data
        .writer_cells
        .joins
        .iter()
        .map(|join| (&join.writer_key, &join.printed))
        .chain(
            data.writer_cells
                .money_joins
                .iter()
                .map(|join| (&join.writer_key, &join.printed)),
        )
        .chain(
            data.writer_cells
                .peso_joins
                .iter()
                .map(|join| (&join.writer_key, &join.printed)),
        );
    let mut columns: BTreeMap<String, (usize, String)> = BTreeMap::new();
    for (key, printed) in joins {
        let Some(printed) = printed
            .as_deref()
            .filter(|text| text.to_ascii_lowercase().contains(" row "))
        else {
            continue;
        };
        let digits = key.len() - key.trim_end_matches(|ch: char| ch.is_ascii_digit()).len();
        if digits == 0 {
            continue;
        }
        let (stem, row) = key.split_at(key.len() - digits);
        let row: usize = row.parse().expect("row digits");
        let schedule = parse_schedule_row_and_column_pub(printed)
            .map(|(schedule, ..)| schedule)
            .unwrap_or_default();
        let entry = columns.entry(stem.to_string()).or_insert((row, schedule));
        entry.0 = entry.0.max(row);
    }
    columns
}

/// Values whose continuation rows still leave them out, per sample, exactly:
/// their sheets name the continued rows in other ways (2200M's (A) column,
/// 2200P's rows named by product code, 2200S's rows named by key template).
/// The test fails when a sample leaves out a value not listed here, and when
/// a listed value prints.
const KNOWN_GAPS: &[(&str, &[&str])] = &[
    (
        "2200M-03132025",
        &[
            "frm2200M:txtSched1_VOMRITaxableA13",
            "frm2200M:txtSched1_VOMRITaxableA14",
            "frm2200M:txtSched1_VOMRITaxableA15",
            "frm2200M:txtSched1_VOMRITaxableA16",
        ],
    ),
    (
        "2200P-03132025",
        &[
            "frm2200P:txtSched1ATC30",
            "frm2200P:txtSched1ATC31",
            "frm2200P:txtSched1BasicExciseTaxDue28",
            "frm2200P:txtSched1BasicExciseTaxDue29",
            "frm2200P:txtSched1BasicExciseTaxDue30",
            "frm2200P:txtSched1BasicExciseTaxDue31",
            "frm2200P:txtSched1Exports28",
            "frm2200P:txtSched1Exports29",
            "frm2200P:txtSched1Exports30",
            "frm2200P:txtSched1Exports31",
            "frm2200P:txtSched1Imported28",
            "frm2200P:txtSched1Imported29",
            "frm2200P:txtSched1Imported30",
            "frm2200P:txtSched1Imported31",
            "frm2200P:txtSched1PlaceOfRemoval28",
            "frm2200P:txtSched1PlaceOfRemoval29",
            "frm2200P:txtSched1PlaceOfRemoval30",
            "frm2200P:txtSched1PlaceOfRemoval31",
        ],
    ),
    (
        "2200S-06292025",
        &[
            "frm2200S:txtsched1AppTaxRate2",
            "frm2200S:txtsched1AppTaxRate3",
            "frm2200S:txtsched1AppTaxRate4",
            "frm2200S:txtsched1Atc2",
            "frm2200S:txtsched1Atc3",
            "frm2200S:txtsched1Atc4",
            "frm2200S:txtsched1BasicTaxDue2",
            "frm2200S:txtsched1BasicTaxDue3",
            "frm2200S:txtsched1BasicTaxDue4",
            "frm2200S:txtsched1SalesValue2",
            "frm2200S:txtsched1SalesValue3",
            "frm2200S:txtsched1SalesValue4",
            "frm2200S:txtsched1TaxBracket2",
            "frm2200S:txtsched1TaxBracket3",
            "frm2200S:txtsched1TaxBracket4",
            "frm2200S:txtsched1VolumeRemovals2",
            "frm2200S:txtsched1VolumeRemovals3",
            "frm2200S:txtsched1VolumeRemovals4",
        ],
    ),
];

/// The texts each continuation row prints in cells that name no writer key
/// (a plain strip's), left to right, one line each.
fn continuation_rows(strips: &[FlowStrip]) -> Vec<Vec<String>> {
    let mut rows: BTreeMap<String, Vec<(f64, String)>> = BTreeMap::new();
    for strip in strips {
        for cell in &strip.cells {
            let text: String = cell.runs.iter().map(|run| run.text.text.as_str()).collect();
            if text.trim().is_empty() || !cell.cell.writer_key.is_empty() {
                continue;
            }
            let line = (cell.cell.y * 2.0).round();
            rows.entry(format!("{}|{line}", strip.id))
                .or_default()
                .push((cell.cell.x, text));
        }
    }
    rows.into_values()
        .map(|mut cells| {
            cells.sort_by(|a, b| a.0.total_cmp(&b.0));
            cells.into_iter().map(|(_, text)| text).collect()
        })
        .collect()
}

/// Whether one continuation row prints `value`: as a cell's text, or, for a
/// number, as one cell (`10 %` for a rate `10.0`) or as two cells side by
/// side: pesos and centavos (`88888` `88` for `88,888.88`), or a whole
/// percent and its tenths (`10` `0` for `10.0`).
fn row_prints(row: &[String], value: &str) -> bool {
    let read = |text: &str| text.replace([',', '%'], "").trim().parse::<f64>().ok();
    if let Some(number) = read(value) {
        let same = |text: &str| read(text).is_some_and(|printed| (printed - number).abs() < 0.005);
        return row.iter().any(|text| same(text))
            || row.windows(2).any(|pair| {
                let cents = pair[1].trim();
                (1..=2).contains(&cents.len())
                    && cents.chars().all(|ch| ch.is_ascii_digit())
                    && same(&format!("{}.{cents}", pair[0].trim()))
            });
    }
    let wanted = alnum(value);
    !wanted.is_empty() && alnum(&row.concat()).contains(&wanted)
}

/// Whether `value` is a number equal to zero ("0.00", "0").
fn is_zero(value: &str) -> bool {
    value
        .replace(',', "")
        .parse::<f64>()
        .is_ok_and(|number| number == 0.0)
}

/// Whether the sheet prints a zero in `stem`'s column as a blank: its last
/// printed row, `last`, holding 0.00 shows no text on the page.
fn zero_prints_blank(
    data: &SheetData,
    fields: &BTreeMap<String, String>,
    stem: &str,
    last: usize,
) -> bool {
    let key = format!("{stem}{last}");
    let mut fields = fields.clone();
    fields.insert(key.clone(), "0.00".to_string());
    let Ok(filled) = fill_sheet(data, &fields) else {
        return false;
    };
    let cells: Vec<&FilledCell> = filled
        .papers
        .iter()
        .flat_map(|paper| &paper.pages)
        .flat_map(|page| &page.cells)
        .filter(|cell| cell.cell.writer_key == key)
        .collect();
    !cells.is_empty()
        && cells
            .iter()
            .all(|cell| cell.runs.iter().all(|run| run.text.text.trim().is_empty()))
}

/// The texts the continuation pages print in the cells written for `key`
/// (a band row's cells name the row's own writer key), left to right.
fn cells_for_key(strips: &[FlowStrip], key: &str) -> Vec<String> {
    let mut cells: Vec<(f64, String)> = strips
        .iter()
        .flat_map(|strip| &strip.cells)
        .filter(|cell| cell.cell.writer_key == key)
        .map(|cell| {
            (
                cell.cell.x,
                cell.runs.iter().map(|run| run.text.text.as_str()).collect(),
            )
        })
        .collect();
    cells.sort_by(|a, b| a.0.total_cmp(&b.0));
    cells.into_iter().map(|(_, text)| text).collect()
}

/// Every value a sample holds past a printed schedule's last row, in every
/// column the sheet prints for that schedule, is printed in its own row of
/// the continuation pages (1601EQ's Part II rows 7 and 8: ATC, tax base, tax
/// rate and tax withheld): in the cells written for its key, or, on a plain
/// strip, in the line that prints the most of its row's values. A zero counts
/// as nothing to print only in a column the sheet itself leaves blank for zero,
/// and a row holding only zeros is a blank row with nothing to continue.
#[test]
fn continued_rows_print_every_printed_column() {
    let mut dropped: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut lines = Vec::new();
    let mut continued = 0;
    for sample in bir_sheet_test_fixtures::continuation_samples() {
        let data = embedded_sheet(sample.slug).expect("embedded sheet");
        let columns = printed_row_columns(&data);
        let mut blank_zero: BTreeMap<String, bool> = BTreeMap::new();
        // Per continued row (its schedule, its number): its keys and values.
        let mut rows: BTreeMap<(String, usize), Vec<(&String, &str)>> = BTreeMap::new();
        for (key, value) in &sample.fields {
            let value = value.trim();
            if value.is_empty() {
                continue;
            }
            let digits = key.len() - key.trim_end_matches(|ch: char| ch.is_ascii_digit()).len();
            let (stem, row) = key.split_at(key.len() - digits);
            let Ok(row) = row.parse::<usize>() else {
                continue;
            };
            let Some((last, schedule)) = columns.get(stem).filter(|(last, _)| row > *last) else {
                continue;
            };
            if is_zero(value)
                && *blank_zero
                    .entry(stem.to_string())
                    .or_insert_with(|| zero_prints_blank(&data, &sample.fields, stem, *last))
            {
                continue;
            }
            rows.entry((schedule.clone(), row))
                .or_default()
                .push((key, value));
        }
        // A row holding nothing but zeros is a blank row the return fills
        // with its computed 0.00: there is no row to continue.
        rows.retain(|_, values| values.iter().any(|(_, value)| !is_zero(value)));
        if rows.is_empty() {
            continue;
        }
        continued += 1;
        let strips = strips_for_sample(&sample, &[]);
        let plain = continuation_rows(&strips);
        for values in rows.values() {
            let own = plain.iter().max_by_key(|row| {
                values
                    .iter()
                    .filter(|(_, value)| row_prints(row, value))
                    .count()
            });
            for (key, value) in values {
                let cells = cells_for_key(&strips, key);
                let printed = if cells.is_empty() {
                    own.is_some_and(|row| row_prints(row, value))
                } else {
                    row_prints(&cells, value)
                };
                if !printed {
                    dropped
                        .entry(sample.sample.clone())
                        .or_default()
                        .push((*key).clone());
                    lines.push(format!(
                        "{}: {key} = {value:?} (its cells print {cells:?})",
                        sample.sample
                    ));
                }
            }
        }
    }
    assert!(
        continued >= 10,
        "only {continued} samples continue a schedule"
    );
    for keys in dropped.values_mut() {
        keys.sort();
    }
    let known: BTreeMap<String, Vec<String>> = KNOWN_GAPS
        .iter()
        .map(|(sample, keys)| {
            (
                sample.to_string(),
                keys.iter().map(|key| key.to_string()).collect(),
            )
        })
        .collect();
    assert_eq!(
        dropped,
        known,
        "continuation rows leave out these values:\n{}",
        lines.join("\n")
    );
}

/// 1601FQ's rate, split on the sheet over a whole-percent comb and a tenths
/// box, prints on a continued row the same way: `10.0` as `10` and `0`.
#[test]
fn a_continued_rows_split_rate_prints_its_whole_percent_and_tenths_apart() {
    let sample = bir_sheet_test_fixtures::continuation_samples()
        .into_iter()
        .find(|sample| sample.sample == "1601FQ-2025Q2-eight-rows")
        .expect("the eight-row 1601FQ sample");
    let strips = strips_for_sample(&sample, &[]);
    for row in [7, 8] {
        let key = format!("frm1601FQ:txtTaxRate{row}");
        let rate = sample.fields[&key].trim().to_string();
        let (whole, tenths) = rate.split_once('.').expect("a rate with tenths");
        assert_eq!(
            cells_for_key(&strips, &key),
            vec![
                whole.to_string(),
                tenths.chars().take(1).collect::<String>()
            ],
            "row {row}'s rate {rate}"
        );
    }
}

/// A filled 1600WP row past the page's rows (row 7: payee, ATC, amount, rate
/// and 123.45 withheld) prints its tax withheld on its continued row, with
/// the rest of that row.
#[test]
fn a_continued_1600wp_row_prints_its_tax_withheld() {
    let mut sample = bir_sheet_test_fixtures::continuation_samples()
        .into_iter()
        .find(|sample| sample.sample == "1600WP-06152025")
        .expect("the 1600WP sample");
    for (stem, value) in [
        ("txtTin", "123456789000"),
        ("txtFullname", "SANTOS, MARIA SEVEN"),
        ("drpAtcCode", "WB191"),
        ("amount", "3,086.25"),
        ("txtRatePercent", "4.0"),
        ("taxWithheld", "123.45"),
    ] {
        sample
            .fields
            .insert(format!("frm1600WP:dtSched:{stem}7"), value.to_string());
    }
    let strips = strips_for_sample(&sample, &[]);
    let key = "frm1600WP:dtSched:taxWithheld7";
    let cells = cells_for_key(&strips, key);
    // A band row names its key on its cells; a plain strip prints the row as
    // one line, found by the payee's name.
    let printed = if cells.is_empty() {
        continuation_rows(&strips)
            .into_iter()
            .find(|row| row_prints(row, "SANTOS, MARIA SEVEN"))
            .unwrap_or_default()
    } else {
        cells
    };
    assert!(row_prints(&printed, "123.45"), "row 7 prints {printed:?}");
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
