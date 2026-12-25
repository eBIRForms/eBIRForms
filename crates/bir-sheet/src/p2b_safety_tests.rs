#![cfg(test)]

use std::collections::{BTreeMap, BTreeSet};

use serde_json::Value;

use crate::continuation::{
    POPUP_SCHEDULES, detect_overflow, discover_schedules, page_prints_registry_rows,
};
use crate::model::FlowStrip;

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

fn html_unescape(text: &str) -> String {
    text.replace("&#10;", "\n")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&apos;", "'")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&amp;", "&")
}

fn html_attr<'a>(tag: &'a str, name: &str) -> Option<&'a str> {
    for prefix in [format!(" {name}=\""), format!("{name}=\"")] {
        if let Some(at) = tag.find(&prefix) {
            let start = at + prefix.len();
            if let Some(end) = tag[start..].find('"') {
                return Some(&tag[start..start + end]);
            }
        }
    }
    None
}

fn oracle_plain_rows(html: &str) -> Vec<(usize, Vec<String>)> {
    let mut rows = Vec::new();
    let mut pos = 0usize;
    while let Some(row_rel) = html[pos..].find("<tr") {
        let row_start = pos + row_rel;
        let Some(row_close_rel) = html[row_start..].find("</tr>") else {
            break;
        };
        let row_end = row_start + row_close_rel;
        let row_html = &html[row_start..row_end];
        let mut cells = Vec::new();
        let mut cell_pos = 0usize;
        while let Some(cell_rel) = row_html[cell_pos..].find("<td") {
            let cell_start = cell_pos + cell_rel;
            let Some(gt_rel) = row_html[cell_start..].find('>') else {
                break;
            };
            let content_start = cell_start + gt_rel + 1;
            let Some(close_rel) = row_html[content_start..].find("</td>") else {
                break;
            };
            cells.push(html_unescape(
                &row_html[content_start..content_start + close_rel],
            ));
            cell_pos = content_start + close_rel + 5;
        }
        if let Some(row_number) = cells
            .first()
            .and_then(|cell| cell.trim().parse::<usize>().ok())
        {
            rows.push((row_number, cells.into_iter().skip(1).collect()));
        }
        pos = row_end + 5;
    }
    rows
}

fn parse_plain_number_id(id: &str) -> Option<(usize, usize)> {
    let rest = id.strip_prefix("continuation-s")?;
    let (schedule, rest) = rest.split_once("-r")?;
    let row = rest.strip_suffix("-number")?;
    Some((schedule.parse().ok()?, row.parse().ok()?))
}

fn parse_plain_cell_id(id: &str) -> Option<(usize, usize, usize)> {
    let rest = id.strip_prefix("continuation-s")?;
    let (schedule, rest) = rest.split_once("-r")?;
    let (row, column) = rest.split_once("-c")?;
    Some((
        schedule.parse().ok()?,
        row.parse().ok()?,
        column.parse().ok()?,
    ))
}

fn plain_cell_text(cell: &crate::model::FilledCell) -> String {
    cell.runs
        .iter()
        .map(|run| run.text.text.as_str())
        .collect::<String>()
}

fn native_plain_rows(strips: &[FlowStrip]) -> Vec<(usize, Vec<(String, String)>)> {
    let mut rows: Vec<(usize, Vec<(String, String)>)> = Vec::new();
    for strip in strips
        .iter()
        .filter(|strip| strip.kind == crate::model::FlowStripKind::Continuation)
    {
        let mut pending_row_number = None;
        for cell in &strip.cells {
            if parse_plain_number_id(&cell.cell.id).is_some() {
                pending_row_number = plain_cell_text(cell).trim().parse::<usize>().ok();
                continue;
            }
            let Some((_, _, column)) = parse_plain_cell_id(&cell.cell.id) else {
                continue;
            };
            if column == 0 || rows.is_empty() {
                rows.push((pending_row_number.unwrap_or(0), Vec::new()));
            }
            rows.last_mut()
                .expect("row just pushed")
                .1
                .push((cell.cell.writer_key.clone(), plain_cell_text(cell)));
        }
    }
    rows
}

fn band_schedule_indexes(strips: &[FlowStrip]) -> std::collections::BTreeSet<usize> {
    strips
        .iter()
        .filter(|strip| strip.kind == crate::model::FlowStripKind::Band)
        .filter_map(|strip| {
            strip
                .id
                .strip_prefix("page-continuation-s")?
                .split_once("-p")?
                .0
                .parse()
                .ok()
        })
        .collect()
}

fn div_fragment(html: &str, start: usize) -> Option<(usize, usize)> {
    let mut pos = start;
    let mut depth = 0usize;
    while pos < html.len() {
        let rel = html[pos..].find('<')?;
        let at = pos + rel;
        if html[at..].starts_with("<div") {
            depth += 1;
        } else if html[at..].starts_with("</div") {
            depth = depth.saturating_sub(1);
            if depth == 0 {
                let end = html[at..].find('>').map(|end| at + end + 1)?;
                return Some((start, end));
            }
        }
        let gt = html[at..].find('>')?;
        pos = at + gt + 1;
    }
    None
}

fn oracle_band_cells(html: &str) -> Vec<(String, String, String)> {
    let mut out = Vec::new();
    let mut pos = 0usize;
    while let Some(rel) = html[pos..].find("id=\"cont_s") {
        let id_at = pos + rel + 4;
        let Some(div_rel) = html[..id_at].rfind("<div") else {
            pos = id_at;
            continue;
        };
        let div_start = div_rel;
        let Some((_, end)) = div_fragment(html, div_start) else {
            break;
        };
        let fragment = &html[div_start..end];
        let open_end = fragment.find('>').unwrap_or(fragment.len());
        let open = &fragment[..open_end + 1];
        let Some(id) = html_attr(open, "id").map(str::to_string) else {
            pos = end;
            continue;
        };
        let key = html_attr(open, "data-upload-key").unwrap_or("").to_string();
        let mut text = String::new();
        let mut input_pos = 0usize;
        while let Some(input_rel) = fragment[input_pos..].find("<input") {
            let input_start = input_pos + input_rel;
            let Some(gt_rel) = fragment[input_start..].find('>') else {
                break;
            };
            let tag = &fragment[input_start..input_start + gt_rel + 1];
            if let Some(value) = html_attr(tag, "value") {
                text.push_str(&html_unescape(value));
            }
            input_pos = input_start + gt_rel + 1;
        }
        out.push((id, key, text));
        pos = end;
    }
    out
}

fn native_band_cells(strips: &[FlowStrip]) -> Vec<(String, String, String)> {
    let mut out = Vec::new();
    for strip in strips
        .iter()
        .filter(|strip| strip.kind == crate::model::FlowStripKind::Band)
    {
        for cell in &strip.cells {
            if !cell.cell.id.starts_with("cont_s") {
                continue;
            }
            let mut runs: Vec<_> = cell.runs.iter().collect();
            runs.sort_by_key(|run| run.slot_index.unwrap_or(0));
            let text = runs
                .iter()
                .map(|run| run.text.text.as_str())
                .collect::<String>();
            out.push((cell.cell.id.clone(), cell.cell.writer_key.clone(), text));
        }
    }
    out
}

/// The 1701A Part IV-A and IV-B columns between the description and the
/// taxpayer amount, which no field writes.
const COLUMNS_LEFT_OUT: [&str; 2] = ["p2c30", "p2c63"];

fn continuation_exact_failures(
    strips: &[FlowStrip],
    oracle_html: &str,
    report: &crate::continuation::OverflowReport,
) -> Vec<String> {
    let mut failures = Vec::new();
    let band_indexes = band_schedule_indexes(strips);
    let expected_plain: Vec<&crate::continuation::OverflowRow> = report
        .schedules
        .iter()
        .enumerate()
        .filter(|(index, _)| !band_indexes.contains(index))
        .flat_map(|(_, schedule)| schedule.rows.iter())
        .collect();
    let oracle_rows = oracle_plain_rows(oracle_html);
    let native_rows = native_plain_rows(strips);
    if oracle_rows.len() != expected_plain.len() || native_rows.len() != expected_plain.len() {
        failures.push(format!(
            "plain row count: native {}, oracle {}, report {}",
            native_rows.len(),
            oracle_rows.len(),
            expected_plain.len()
        ));
    } else {
        for (index, ((oracle_number, oracle_values), (native_number, native_values))) in
            oracle_rows.iter().zip(native_rows.iter()).enumerate()
        {
            let expected = expected_plain[index];
            if *oracle_number != expected.row_number || *native_number != expected.row_number {
                failures.push(format!(
                    "plain row {index}: numbers native {native_number}, oracle {oracle_number}, report {}",
                    expected.row_number
                ));
            }
            let native_text: Vec<&str> = native_values
                .iter()
                .map(|(_, text)| text.as_str())
                .collect();
            let oracle_text: Vec<&str> = oracle_values.iter().map(String::as_str).collect();
            if native_text != oracle_text {
                failures.push(format!(
                    "plain row {index}: cell text native {native_text:?}, oracle {oracle_text:?}"
                ));
            }
            let native_keys: Vec<&str> =
                native_values.iter().map(|(key, _)| key.as_str()).collect();
            if native_keys != expected.keys.iter().map(String::as_str).collect::<Vec<_>>() {
                failures.push(format!(
                    "plain row {index}: keys native {native_keys:?}, report {:?}",
                    expected.keys
                ));
            }
        }
    }

    let native_cells = native_band_cells(strips);
    let native_ids: BTreeSet<&str> = native_cells.iter().map(|(id, ..)| id.as_str()).collect();
    // An extra sheet leaves out a column that no field writes beside a text
    // field (`uniform_text_columns` pins it); the HTML sheet still clones it.
    let oracle_cells: Vec<_> = oracle_band_cells(oracle_html)
        .into_iter()
        .filter(|(id, key, text)| {
            !(key.is_empty()
                && text.is_empty()
                && !native_ids.contains(id.as_str())
                && COLUMNS_LEFT_OUT.contains(&id.rsplit('_').next().unwrap_or(id)))
        })
        .collect();
    if oracle_cells.len() != native_cells.len() {
        failures.push(format!(
            "band cell count: native {}, oracle {}",
            native_cells.len(),
            oracle_cells.len()
        ));
    } else {
        let mut band_failures = 0usize;
        for (index, ((oracle_id, oracle_key, oracle_text), (native_id, native_key, native_text))) in
            oracle_cells.iter().zip(native_cells.iter()).enumerate()
        {
            let mut mismatch = Vec::new();
            if native_id != oracle_id {
                mismatch.push(format!("id native {native_id}, oracle {oracle_id}"));
            }
            // A market value typed without separators prints like the amounts
            // beside it, grouped in thousands (`fill::typed_amount_tests`
            // pins the print); the HTML sheet shows the digits as typed.
            let oracle_print = if crate::fill::is_typed_market_value_key(native_key) {
                grouped_in_thousands(oracle_text)
            } else {
                oracle_text.clone()
            };
            // Where the HTML sheet cuts a text short, the native one may hold
            // it whole.
            let whole = oracle_print.strip_suffix("...").is_some_and(|start| {
                native_text.starts_with(start) && !native_text.ends_with("...")
            });
            if *native_text != oracle_print && !whole {
                mismatch.push(format!(
                    "text native {native_text:?}, oracle {oracle_text:?}"
                ));
            }
            // The HTML sheet marks only the primary input of a logical value
            // with data-upload-key: never the row ordinal, cents/day/year
            // companions, labels or decorative clones. Lane-A cells can still
            // carry their metadata writer key there, so the exact key check is
            // for the oracle-marked primary cells.
            if !oracle_key.is_empty() && native_key != oracle_key {
                mismatch.push(format!("key native {native_key:?}, oracle {oracle_key:?}"));
            }
            if !mismatch.is_empty() {
                band_failures += 1;
                if band_failures <= 5 {
                    failures.push(format!(
                        "band cell {index} ({oracle_id}): {}",
                        mismatch.join("; ")
                    ));
                }
            }
        }
        if band_failures > 5 {
            failures.push(format!("band cells: {band_failures} mismatches total"));
        }
    }
    failures
}

/// `12345.00` as `12,345.00`; any other text unchanged.
fn grouped_in_thousands(text: &str) -> String {
    let (whole, cents) = text.split_once('.').unwrap_or((text, ""));
    let digits = |part: &str| part.bytes().all(|byte| byte.is_ascii_digit());
    if whole.is_empty() || !digits(whole) || !digits(cents) {
        return text.to_string();
    }
    let mut grouped = String::new();
    for (index, digit) in whole.chars().enumerate() {
        if index > 0 && (whole.len() - index).is_multiple_of(3) {
            grouped.push(',');
        }
        grouped.push(digit);
    }
    if text.contains('.') {
        grouped.push('.');
        grouped.push_str(cents);
    }
    grouped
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
                    let value = if column.stem == crate::continuation::SPLIT_RATE_STEM {
                        // A percent, as the rate's narrow cell holds it.
                        format!("{}.5", 70 + row_num)
                    } else if column.is_amount {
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

        // Where the page prints a registry entry's first rows itself (2200M,
        // 2200P, 2200S), the overflow rows are the three past them.
        for (popup_index, definition) in popup_defs.iter().enumerate() {
            checked_schedules += 1;
            let first = if page_prints_registry_rows(slug) {
                definition.printed_capacity - definition.row_num_base + 1
            } else {
                1
            };
            for n in first..first + 3 {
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
        let truncated_entries = bir_print::continuation::collect_truncated_entries(
            slug,
            &oracle_doc.html,
            &oracle_report,
        )
        .into_iter()
        .map(|entry| crate::continuation::TruncatedEntry {
            writer_key: String::new(),
            page_number: entry.page_number,
            label: entry.label,
            original_text: entry.full_text.clone(),
            rendered_text: entry.full_text,
            kind: crate::continuation::TruncationKind::Truncated,
            font_size_pt: 0.0,
        })
        .collect::<Vec<_>>();
        let strips = match crate::band_continuation::continuation_flow_strips_for_report(
            &data,
            &fields,
            &report,
            &truncated_entries,
            first_page.width,
            first_page.height,
        ) {
            Ok(strips) => strips,
            Err(error) => {
                failures.push(format!("{slug}: continuation_flow_strips error: {error}"));
                continue;
            }
        };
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
        for failure in continuation_exact_failures(&strips, &oracle_doc.html, &report) {
            failures.push(format!("{slug}: {failure}"));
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
