#![cfg(test)]

use std::collections::BTreeMap;

use serde_json::Value;

use crate::continuation::{POPUP_SCHEDULES, detect_overflow, discover_schedules};
use crate::model::FlowStrip;

fn strip_corpus(strips: &[FlowStrip]) -> String {
    let mut out = String::new();
    for strip in strips {
        for caption in &strip.captions {
            out.push(' ');
            out.push_str(&caption.text);
        }
        for cell in &strip.cells {
            out.push(' ');
            for run in &cell.runs {
                out.push_str(&run.text.text);
            }
        }
    }
    out.to_ascii_uppercase()
}

fn corpus_contains_value(
    corpus: &str,
    corpus_no_commas: &str,
    corpus_alnum: &str,
    value: &str,
    is_amount: bool,
) -> bool {
    let upper = value.trim().to_ascii_uppercase();
    if upper.is_empty() {
        return true;
    }
    if corpus.contains(&upper) {
        return true;
    }
    if upper.contains('/') {
        let value_alnum: String = upper
            .chars()
            .filter(|ch| ch.is_ascii_alphanumeric())
            .collect();
        if !value_alnum.is_empty() && corpus_alnum.contains(&value_alnum) {
            return true;
        }
    }
    if is_amount {
        let stripped = upper.replace(',', "");
        let whole = stripped.split('.').next().unwrap_or(&stripped);
        if !whole.is_empty() && corpus_no_commas.contains(whole) {
            return true;
        }
    }
    false
}

fn generated_plain_value_box_visible(
    slug: &str,
    schedule: &crate::continuation::OverflowSchedule,
    column_index: usize,
    strip_width: f64,
) -> bool {
    let (widths, _, horizontal_padding) = crate::continuation::continuation_column_width_estimates(
        schedule,
        &schedule.rows,
        schedule.has_total,
        slug,
    );
    let Some(width) = widths.get(column_index).copied() else {
        return false;
    };
    let column_x = 28.0
        + crate::continuation::ROW_NUMBER_COLUMN_PT
        + widths[..column_index].iter().sum::<f64>();
    let text_x = column_x + horizontal_padding / 2.0;
    let text_width = width - horizontal_padding;
    text_width > 0.0 && text_x < strip_width && text_x + text_width > 0.0
}

fn assert_same_overflow_shape(
    slug: &str,
    native: &crate::continuation::OverflowReport,
    oracle: &bir_print::continuation::OverflowReport,
) {
    assert_eq!(
        native.schedules.len(),
        oracle.schedules.len(),
        "{slug} schedule count"
    );
    for (native, oracle) in native.schedules.iter().zip(oracle.schedules.iter()) {
        assert_eq!(native.heading, oracle.heading, "{slug} heading");
        assert_eq!(
            native.printed_capacity, oracle.printed_capacity,
            "{slug} printed capacity"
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
        assert_eq!(native.has_total, oracle.has_total, "{slug} total flag");
        assert_eq!(
            native.columns.len(),
            oracle.columns.len(),
            "{slug} column count"
        );
        for (native, oracle) in native.columns.iter().zip(oracle.columns.iter()) {
            assert_eq!(native.heading, oracle.heading, "{slug} column heading");
            assert_eq!(
                native.is_amount, oracle.is_amount,
                "{slug} column amount flag"
            );
            assert_eq!(native.subtotal, oracle.subtotal, "{slug} column subtotal");
        }
    }
}

fn html_continuation_counts(html: &str) -> (usize, usize) {
    (
        html.matches(r#"<div class="page page-continuation-band""#)
            .count(),
        html.matches(r#"<div class="page page-continuation""#)
            .count(),
    )
}

#[test]
fn every_form_repeatable_schedule_prints_all_overflow_rows_in_flow_strips() {
    let mut failures = Vec::new();
    let mut checked_schedules = 0usize;
    let mut checked_rows = 0usize;

    for slug in crate::embedded_slugs() {
        let data = crate::embedded_sheet(slug).expect("embedded sheet");
        let parsed: Value = serde_json::to_value(&data.writer_cells).unwrap();
        let stem_specs = discover_schedules(&parsed);
        let popup_defs: Vec<&crate::continuation::PopupScheduleDef> = POPUP_SCHEDULES
            .iter()
            .filter(|definition| definition.slug == slug)
            .collect();
        if stem_specs.is_empty() && popup_defs.is_empty() {
            continue;
        }

        let mut fields: BTreeMap<String, String> = BTreeMap::new();
        for (schedule_index, spec) in stem_specs.iter().enumerate() {
            if popup_defs
                .iter()
                .any(|popup| popup.heading.eq_ignore_ascii_case(&spec.heading))
            {
                continue;
            }
            checked_schedules += 1;
            let min_idx = spec
                .columns
                .iter()
                .map(|column| column.start_idx)
                .min()
                .unwrap_or(1);
            let max_idx = spec
                .columns
                .iter()
                .map(|column| column.end_idx)
                .max()
                .unwrap_or(1);
            let extra_start = max_idx + 1;
            let extra_end = max_idx + 3;
            for raw_idx in min_idx..=extra_end {
                let row_num = if min_idx == 0 { raw_idx + 1 } else { raw_idx };
                for (column_index, column) in spec.columns.iter().enumerate() {
                    if raw_idx < extra_start
                        && (raw_idx < column.start_idx || raw_idx > column.end_idx)
                    {
                        continue;
                    }
                    let key = format!("{}{}", column.stem, raw_idx);
                    let is_date = {
                        let heading = column.heading.to_ascii_lowercase();
                        heading.contains("date") || heading.contains("month")
                    };
                    let month_year = {
                        let heading = column.heading.to_ascii_lowercase();
                        heading.contains("month/s") || heading.contains("mm/yyyy")
                    };
                    let value = if column.is_amount {
                        format!(
                            "{}.00",
                            10_000 + schedule_index * 1000 + row_num * 17 + column_index
                        )
                    } else if month_year {
                        "01/2026".to_string()
                    } else if is_date {
                        format!("01/{:02}/2026", ((row_num + column_index) % 28) + 1)
                    } else {
                        format!("S{schedule_index}R{row_num}C{column_index}")
                    };
                    fields.insert(key, value);
                }
            }
        }

        for (popup_index, definition) in popup_defs.iter().enumerate() {
            checked_schedules += 1;
            for n in 1..=3 {
                let row_num = definition.row_num_base + n;
                for (column_index, column) in definition.columns.iter().enumerate() {
                    let key = column.key_template.replace("{n}", &n.to_string());
                    let is_date = {
                        let heading = column.heading.to_ascii_lowercase();
                        heading.contains("date") || heading.contains("month")
                    };
                    let month_year = {
                        let heading = column.heading.to_ascii_lowercase();
                        heading.contains("month/s") || heading.contains("mm/yyyy")
                    };
                    let value = if column.is_amount {
                        format!("{}.00", 50_000 + popup_index * 1000 + n * 19 + column_index)
                    } else if month_year {
                        "02/2026".to_string()
                    } else if is_date {
                        format!("02/{:02}/2026", (n % 28) + 1)
                    } else {
                        format!("P{popup_index}R{row_num}C{column_index}")
                    };
                    fields.insert(key, value);
                }
            }
        }

        let report = match detect_overflow(&data, &fields) {
            Ok(report) => report,
            Err(error) => {
                failures.push(format!("{slug}: detect_overflow error: {error}"));
                continue;
            }
        };
        let oracle_report = match bir_print::continuation::detect_overflow(slug, &fields) {
            Ok(report) => report,
            Err(error) => {
                failures.push(format!("{slug}: oracle detect_overflow error: {error}"));
                continue;
            }
        };
        assert_same_overflow_shape(slug, &report, &oracle_report);
        if report.is_empty() {
            continue;
        }
        checked_rows += report
            .schedules
            .iter()
            .map(|schedule| schedule.rows.len())
            .sum::<usize>();
        let first_page = data
            .papers
            .first()
            .and_then(|paper| paper.pages.first())
            .expect("embedded sheet page");
        let oracle_doc =
            match bir_print::frozen_html::filled_document_with_report(slug, &fields, None) {
                Ok(document) => document,
                Err(error) => {
                    failures.push(format!("{slug}: oracle fill error: {error}"));
                    continue;
                }
            };
        // Truncated entries are emitted by the fill at fit time in the integrated
        // lanes. This row-overflow oracle test must not reverse-infer a second
        // source of truth from rendered HTML, so it exercises continuation with
        // an empty fill-emitted input list, while carrying the band-produced
        // entries exactly as the production seam does. Dedicated continuation
        // tests cover the emitted-entry rendering contract.
        let truncated_entries: Vec<crate::continuation::TruncatedEntry> = Vec::new();
        let band_output =
            match crate::band_continuation::build_band_continuation_strips(&data, &fields, &report)
            {
                Ok(output) => output,
                Err(error) => {
                    failures.push(format!("{slug}: band continuation error: {error}"));
                    continue;
                }
            };
        let fallback_schedules = band_output.fallback_schedules.clone();
        let mut all_truncated_entries = truncated_entries.clone();
        all_truncated_entries.extend(band_output.truncated_entries.iter().cloned());
        let fallback_report = crate::continuation::OverflowReport {
            schedules: band_output.fallback_schedules,
        };
        let plain_strips = match crate::continuation::plain_continuation_strips(
            &data,
            &fields,
            &fallback_report,
            &all_truncated_entries,
            first_page.width,
            first_page.height,
        ) {
            Ok(strips) => strips,
            Err(error) => {
                failures.push(format!("{slug}: plain continuation error: {error}"));
                continue;
            }
        };
        let mut strips = band_output.strips;
        strips.extend(plain_strips);
        let (oracle_band_pages, oracle_plain_pages) = html_continuation_counts(&oracle_doc.html);
        let native_band_pages = strips
            .iter()
            .filter(|strip| strip.kind == crate::model::FlowStripKind::Band)
            .count();
        let native_plain_pages = strips
            .iter()
            .filter(|strip| strip.kind == crate::model::FlowStripKind::Continuation)
            .count();
        if native_band_pages != oracle_band_pages || native_plain_pages != oracle_plain_pages {
            failures.push(format!(
                "{slug}: page count differs: native {native_band_pages} band/{native_plain_pages} plain, oracle {oracle_band_pages} band/{oracle_plain_pages} plain"
            ));
        }
        let corpus = strip_corpus(&strips);
        let corpus_no_commas = corpus.replace(',', "");
        let oracle_corpus = oracle_doc.html.to_ascii_uppercase();
        let oracle_no_commas = oracle_corpus.replace(',', "");
        let oracle_alnum: String = oracle_corpus
            .chars()
            .filter(|ch| ch.is_ascii_alphanumeric())
            .collect();
        let corpus_alnum: String = corpus
            .chars()
            .filter(|ch| ch.is_ascii_alphanumeric())
            .collect();
        let mut missing = Vec::new();
        for schedule in &report.schedules {
            for row in &schedule.rows {
                for (column_index, value) in row.values.iter().enumerate() {
                    let is_amount = schedule
                        .columns
                        .get(column_index)
                        .is_some_and(|column| column.is_amount);
                    let in_native = corpus_contains_value(
                        &corpus,
                        &corpus_no_commas,
                        &corpus_alnum,
                        value,
                        is_amount,
                    );
                    let in_oracle = corpus_contains_value(
                        &oracle_corpus,
                        &oracle_no_commas,
                        &oracle_alnum,
                        value,
                        is_amount,
                    );
                    // Generated plain tables are clipped geometry, unlike the
                    // oracle HTML DOM: text in a column trimmed narrower than
                    // its padding, or entirely past the strip edge, cannot be
                    // a visible native value. The oracle corpus still contains
                    // that DOM text, so only the native expectation is relaxed.
                    let is_plain = fallback_schedules
                        .iter()
                        .any(|fallback| fallback == schedule);
                    let native_expected = !is_plain
                        || generated_plain_value_box_visible(
                            slug,
                            schedule,
                            column_index,
                            first_page.width,
                        );
                    if (native_expected && !in_native) || !in_oracle {
                        missing.push(format!(
                            "{} row {} column {}={value}",
                            schedule.heading, row.row_number, column_index
                        ));
                    }
                }
            }
        }
        if !missing.is_empty() {
            failures.push(format!(
                "{slug}: {} missing overflow value(s), first: {}",
                missing.len(),
                missing.first().unwrap()
            ));
        }
    }

    assert!(
        checked_schedules > 0,
        "no repeatable schedules were exercised"
    );
    assert!(checked_rows > 0, "no overflow rows were exercised");
    assert!(
        failures.is_empty(),
        "flow-strip continuation failures ({} total):\n  - {}",
        failures.len(),
        failures.join("\n  - ")
    );
}
