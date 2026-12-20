//! Official-grid band continuation pages produced from committed sheet data.
//!
//! The HTML engine cloned DOM nodes and then filled them through a second HTML
//! pass. This port uses the committed page, band, cell, caption and writer
//! geometry directly and emits filled flow strips in one pass.

use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use crate::bands::{BandCellRefData, BandRectData, BandTemplateData, BandTextRole};
use crate::continuation::{OverflowReport, OverflowSchedule, parse_schedule_row_and_column_pub};
use crate::fill::{
    default_input_size, fit_plain_text_for_input, format_comb_amount_for_rect,
    format_percentage_rate, format_plain_whole_peso_with_commas, format_rect_amount,
    html_font_size, input_with_writer_value_padding, input_without_encoded_writer_value_padding,
    is_amount_comb_key, is_amount_comb_value, is_amount_typed_cell, is_attachment_count_key,
    is_email_key, is_formatted_money_amount, is_formatted_numeric_quantity,
    is_formatted_whole_peso_amount, is_identifier_cell, is_percentage_rate_cell,
    is_quantity_typed_key, is_rate_cell, is_short_code_cell, is_whole_peso_writer_key, peso_print,
    signed_digits, split_writer_money, word_spacing_for_slug,
};
use crate::metrics::{Face, TextMeasure};
use crate::model::*;
use crate::ops::{
    PAPER_HEIGHT_PT, PAPER_WIDTH_PT, VALUE_INK_CLEAR_PT, ink_under_baseline, lowest_value_baseline,
    page_fit_transform, writer_visible_clip_rect,
};

const PAGE_BOTTOM_MARGIN_PT: f64 = 36.0;
const SECTION_GAP_PT: f64 = 10.0;

/// Output of band continuation production. Schedules whose columns cannot all
/// be matched to committed bands remain for the plain continuation renderer.
#[derive(Clone)]
pub struct BandContinuationOutput {
    pub strips: Vec<FlowStrip>,
    pub fallback_schedules: Vec<OverflowSchedule>,
    pub truncated_entries: Vec<crate::continuation::TruncatedEntry>,
}

impl fmt::Debug for BandContinuationOutput {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("BandContinuationOutput")
            .field("strips_len", &self.strips.len())
            .field("fallback_schedules_len", &self.fallback_schedules.len())
            .finish()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum DatePart {
    Month,
    Day,
    Year,
}

#[derive(Debug, Clone)]
enum CellJoinKind {
    Text {
        col_idx: usize,
        writer_key: String,
    },
    Money {
        col_idx: usize,
        writer_key: String,
        is_peso: bool,
    },
    Peso {
        col_idx: usize,
        writer_key: String,
    },
    Date {
        col_idx: usize,
        writer_key: String,
        part: DatePart,
    },
    Ordinal {
        writer_key: String,
    },
}

#[derive(Clone)]
struct BandFitEvent {
    cell_id: String,
    writer_key: String,
    original_text: String,
    rendered_text: String,
    kind: crate::continuation::TruncationKind,
    font_size_pt: f64,
    row_number: Option<usize>,
}

fn record_band_fit(
    events: &mut Vec<BandFitEvent>,
    cell_id: &str,
    writer_key: &str,
    original_text: &str,
    rendered_text: &str,
    kind: crate::continuation::TruncationKind,
    font_size_pt: f64,
) {
    if original_text.trim().is_empty() {
        return;
    }
    events.retain(|event| event.cell_id != cell_id);
    events.push(BandFitEvent {
        cell_id: cell_id.to_string(),
        writer_key: writer_key.to_string(),
        original_text: original_text.to_string(),
        rendered_text: rendered_text.to_string(),
        kind,
        font_size_pt,
        row_number: None,
    });
}

fn record_plain_fit(
    events: &mut Vec<BandFitEvent>,
    cell_id: &str,
    writer_key: &str,
    original_text: &str,
    fit: &crate::fill::PlainTextFit,
) {
    let kind = if fit.truncated {
        crate::continuation::TruncationKind::Truncated
    } else if fit.two_lines {
        crate::continuation::TruncationKind::Wrapped
    } else {
        crate::continuation::TruncationKind::Shrunk
    };
    record_band_fit(
        events,
        cell_id,
        writer_key,
        original_text,
        &fit.text,
        kind,
        html_font_size(fit.font_size_pt),
    );
}

type MoneyPartsByCol = BTreeMap<usize, (Option<(CellData, String)>, Option<CellData>)>;
type DatePartsByCol = BTreeMap<
    usize,
    (
        Option<(CellData, String)>,
        Option<CellData>,
        Option<CellData>,
    ),
>;

#[derive(Debug, Clone)]
struct MatchedBand<'a> {
    page_index: usize,
    band: &'a BandTemplateData,
    cell_map: BTreeMap<String, CellJoinKind>,
    first_printed_row_cell_ids: Vec<String>,
    /// The schedule columns whose amounts print as one line of text on every
    /// row of an extra sheet, because one amount of the table does.
    text_amount_cols: BTreeSet<usize>,
}

struct ScheduleBandPlan<'a> {
    page_index: usize,
    bands: Vec<MatchedBand<'a>>,
}

#[derive(Debug, Clone)]
struct TotalJoinInfo {
    writer_key: String,
    html_id: String,
    cents_html_id: Option<String>,
    is_money: bool,
    is_peso: bool,
}

fn heading_matches(column_heading: &str, printed_heading: &str) -> bool {
    let column = column_heading.to_ascii_lowercase();
    let printed = printed_heading.to_ascii_lowercase();
    column == printed || column.starts_with(&printed) || printed.starts_with(&column)
}

fn parse_non_schedule_band_caption(
    printed: &str,
    writer_key: &str,
) -> Option<(String, usize, String)> {
    let trimmed = printed.trim();
    if writer_key.starts_with("frm1701A:txt41")
        || writer_key.starts_with("frm1701A:txt42")
        || writer_key.starts_with("derived:amount_41")
        || writer_key.starts_with("derived:amount_42")
    {
        let row_num = if writer_key.contains("41") { 1 } else { 2 };
        let col = trimmed
            .strip_prefix("41 ")
            .or_else(|| trimmed.strip_prefix("42 "))
            .unwrap_or(trimmed);
        let col = col
            .strip_prefix("Other Non-Operating Income ")
            .unwrap_or(col)
            .trim();
        let col = if col == "(specify)" {
            "Other Non-Operating Income (specify)"
        } else {
            col
        };
        return Some((
            "Part IV-A Other Non-Operating Income".to_string(),
            row_num,
            col.to_string(),
        ));
    }
    if writer_key.starts_with("frm1701A:txt50")
        || writer_key.starts_with("frm1701A:txt51")
        || writer_key.starts_with("derived:amount_50")
        || writer_key.starts_with("derived:amount_51")
    {
        let row_num = if writer_key.contains("50") { 1 } else { 2 };
        let col = trimmed
            .strip_prefix("50 ")
            .or_else(|| trimmed.strip_prefix("51 "))
            .unwrap_or(trimmed);
        let col = col
            .strip_prefix("Other Non-Operating Income ")
            .unwrap_or(col)
            .trim();
        let col = if col == "(specify)" {
            "Other Non-Operating Income (specify)"
        } else {
            col
        };
        return Some((
            "Part IV-B Other Non-Operating Income".to_string(),
            row_num,
            col.to_string(),
        ));
    }
    None
}

fn schedule_column_index(sched: &OverflowSchedule, col_heading: &str) -> Option<usize> {
    sched
        .columns
        .iter()
        .position(|column| heading_matches(&column.heading, col_heading))
}

fn digit_tokens(key: &str) -> Vec<(bool, String)> {
    let mut out = Vec::new();
    let mut current = String::new();
    let mut digit = None;
    for ch in key.chars() {
        let is_digit = ch.is_ascii_digit();
        if digit == Some(is_digit) {
            current.push(ch);
        } else {
            if !current.is_empty() {
                out.push((digit.unwrap_or(false), current));
            }
            current = ch.to_string();
            digit = Some(is_digit);
        }
    }
    if !current.is_empty() {
        out.push((digit.unwrap_or(false), current));
    }
    out
}

/// Whether two writer keys are the same repeating-row key shape with exactly
/// one varying decimal row index (fixed digits such as a column number stay
/// identical). Used as a fallback when a repeating row has no printed caption.
fn row_key_shape_match(template_key: &str, overflow_key: &str) -> bool {
    let template = digit_tokens(template_key);
    let overflow = digit_tokens(overflow_key);
    if template.len() != overflow.len() {
        return false;
    }
    let mut differing = 0usize;
    for ((t_digit, t), (o_digit, o)) in template.iter().zip(&overflow) {
        if t_digit != o_digit {
            return false;
        }
        if t == o {
            continue;
        }
        if *t_digit && *o_digit {
            differing += 1;
        } else {
            return false;
        }
    }
    differing == 1
}

fn caption_joins(
    data: &SheetData,
    sched: &OverflowSchedule,
) -> (
    BTreeMap<String, CellJoinKind>,
    Vec<Vec<String>>,
    Vec<String>,
) {
    let mut html_to_col: BTreeMap<String, CellJoinKind> = BTreeMap::new();
    let mut col_row1_ids: Vec<Vec<String>> = vec![Vec::new(); sched.columns.len()];
    let mut ord_row1_ids = Vec::new();

    for join in &data.writer_cells.joins {
        let Some(printed) = join.printed.as_deref() else {
            continue;
        };
        let parsed = parse_schedule_row_and_column_pub(printed)
            .or_else(|| parse_non_schedule_band_caption(printed, &join.writer_key));
        let Some((sched_name, row_num, col_heading)) = parsed else {
            continue;
        };
        if !sched_name.eq_ignore_ascii_case(&sched.heading) {
            continue;
        }
        if join.writer_key.starts_with("derived:")
            && (join.writer_key.to_ascii_lowercase().contains("seq")
                || col_heading.to_ascii_lowercase().contains("seq"))
        {
            for html_id in &join.html_ids {
                html_to_col.insert(
                    html_id.clone(),
                    CellJoinKind::Ordinal {
                        writer_key: join.writer_key.clone(),
                    },
                );
                if row_num == 1 {
                    ord_row1_ids.push(html_id.clone());
                }
            }
            continue;
        }
        let Some(col_idx) = schedule_column_index(sched, &col_heading) else {
            continue;
        };
        for html_id in &join.html_ids {
            html_to_col.insert(
                html_id.clone(),
                CellJoinKind::Text {
                    col_idx,
                    writer_key: join.writer_key.clone(),
                },
            );
            if row_num == 1 {
                col_row1_ids[col_idx].push(html_id.clone());
            }
        }
    }

    for join in &data.writer_cells.money_joins {
        let Some(printed) = join.printed.as_deref() else {
            continue;
        };
        let parsed = parse_schedule_row_and_column_pub(printed)
            .or_else(|| parse_non_schedule_band_caption(printed, &join.writer_key));
        let Some((sched_name, row_num, col_heading)) = parsed else {
            continue;
        };
        if !sched_name.eq_ignore_ascii_case(&sched.heading) {
            continue;
        }
        let Some(col_idx) = schedule_column_index(sched, &col_heading) else {
            continue;
        };
        for cells in &join.cells {
            html_to_col.insert(
                cells.peso_html_id.clone(),
                CellJoinKind::Money {
                    col_idx,
                    writer_key: join.writer_key.clone(),
                    is_peso: true,
                },
            );
            if row_num == 1 {
                col_row1_ids[col_idx].push(cells.peso_html_id.clone());
            }
            if let Some(cent_html_id) = &cells.cent_html_id {
                html_to_col.insert(
                    cent_html_id.clone(),
                    CellJoinKind::Money {
                        col_idx,
                        writer_key: join.writer_key.clone(),
                        is_peso: false,
                    },
                );
            }
        }
    }

    for join in &data.writer_cells.peso_joins {
        let Some(printed) = join.printed.as_deref() else {
            continue;
        };
        let parsed = parse_schedule_row_and_column_pub(printed)
            .or_else(|| parse_non_schedule_band_caption(printed, &join.writer_key));
        let Some((sched_name, row_num, col_heading)) = parsed else {
            continue;
        };
        if !sched_name.eq_ignore_ascii_case(&sched.heading) {
            continue;
        }
        let Some(col_idx) = schedule_column_index(sched, &col_heading) else {
            continue;
        };
        for html_id in &join.html_ids {
            html_to_col.insert(
                html_id.clone(),
                CellJoinKind::Peso {
                    col_idx,
                    writer_key: join.writer_key.clone(),
                },
            );
            if row_num == 1 {
                col_row1_ids[col_idx].push(html_id.clone());
            }
        }
    }

    for join in &data.writer_cells.date_joins {
        let Some(printed) = join.printed.as_deref() else {
            continue;
        };
        let Some((sched_name, row_num, col_heading)) = parse_schedule_row_and_column_pub(printed)
        else {
            continue;
        };
        if !sched_name.eq_ignore_ascii_case(&sched.heading) {
            continue;
        }
        let Some(col_idx) = schedule_column_index(sched, &col_heading) else {
            continue;
        };
        for (html_id, part) in [
            (&join.mm_html_id, DatePart::Month),
            (&join.yyyy_html_id, DatePart::Year),
        ] {
            html_to_col.insert(
                html_id.clone(),
                CellJoinKind::Date {
                    col_idx,
                    writer_key: join.writer_key.clone(),
                    part,
                },
            );
            if row_num == 1 {
                col_row1_ids[col_idx].push(html_id.clone());
            }
        }
        if let Some(html_id) = &join.dd_html_id {
            html_to_col.insert(
                html_id.clone(),
                CellJoinKind::Date {
                    col_idx,
                    writer_key: join.writer_key.clone(),
                    part: DatePart::Day,
                },
            );
            if row_num == 1 {
                col_row1_ids[col_idx].push(html_id.clone());
            }
        }
    }

    (html_to_col, col_row1_ids, ord_row1_ids)
}

fn form_pages(data: &SheetData) -> Vec<(usize, &FormPageData)> {
    let mut pages = Vec::new();
    let mut index = 0usize;
    for paper in &data.papers {
        for page in &paper.pages {
            pages.push((index, page));
            index += 1;
        }
    }
    pages
}

fn printed_caption_for_writer_key<'a>(data: &'a SheetData, writer_key: &str) -> Option<&'a str> {
    let mut found = None;
    let mut consider = |key: &str, printed: Option<&'a String>| {
        if found.is_none() && key == writer_key {
            found = printed
                .filter(|printed| !printed.trim().is_empty())
                .map(String::as_str);
        }
    };
    for join in &data.writer_cells.joins {
        consider(&join.writer_key, join.printed.as_ref());
    }
    for join in &data.writer_cells.money_joins {
        consider(&join.writer_key, join.printed.as_ref());
    }
    for join in &data.writer_cells.peso_joins {
        consider(&join.writer_key, join.printed.as_ref());
    }
    for join in &data.writer_cells.date_joins {
        consider(&join.writer_key, join.printed.as_ref());
    }
    for join in &data.writer_cells.derived_joins {
        consider(&join.writer_key, join.printed.as_ref());
    }
    found
}

fn paper_containing_form_page(data: &SheetData, page_index: usize) -> Option<&SheetPaperData> {
    let mut seen = 0usize;
    for paper in &data.papers {
        if page_index < seen + paper.pages.len() {
            return Some(paper);
        }
        seen += paper.pages.len();
    }
    None
}

fn cell_printed_caption<'a>(data: &'a SheetData, html_id: &str) -> Option<&'a str> {
    for join in &data.writer_cells.joins {
        if join.html_ids.iter().any(|id| id == html_id) {
            return join.printed.as_deref();
        }
    }
    for join in &data.writer_cells.peso_joins {
        if join.html_ids.iter().any(|id| id == html_id) {
            return join.printed.as_deref();
        }
    }
    for join in &data.writer_cells.money_joins {
        if join.cells.iter().any(|cells| {
            cells.peso_html_id == html_id || cells.cent_html_id.as_deref() == Some(html_id)
        }) {
            return join.printed.as_deref();
        }
    }
    for join in &data.writer_cells.date_joins {
        if join.mm_html_id == html_id
            || join.dd_html_id.as_deref() == Some(html_id)
            || join.yyyy_html_id == html_id
        {
            return join.printed.as_deref();
        }
    }
    None
}

fn cell_writer_key(data: &SheetData, html_id: &str) -> Option<String> {
    for join in &data.writer_cells.joins {
        if join.html_ids.iter().any(|id| id == html_id) {
            return Some(join.writer_key.clone());
        }
    }
    for join in &data.writer_cells.peso_joins {
        if join.html_ids.iter().any(|id| id == html_id) {
            return Some(join.writer_key.clone());
        }
    }
    for join in &data.writer_cells.money_joins {
        for cells in &join.cells {
            if cells.peso_html_id == html_id || cells.cent_html_id.as_deref() == Some(html_id) {
                return Some(join.writer_key.clone());
            }
        }
    }
    for join in &data.writer_cells.date_joins {
        if join.mm_html_id == html_id
            || join.dd_html_id.as_deref() == Some(html_id)
            || join.yyyy_html_id == html_id
        {
            return Some(join.writer_key.clone());
        }
    }
    None
}

fn xbox_join_for_cell<'a>(data: &'a SheetData, cell: &CellData) -> Option<&'a XboxJoin> {
    data.writer_cells.xbox_joins.iter().find(|join| {
        join.html_ids.iter().any(|id| {
            id == &cell.id
                || cell.inputs.iter().any(|input| input.id == *id)
                || cell
                    .comb_slots
                    .iter()
                    .any(|slot| slot.input.as_ref().is_some_and(|input| input.id == *id))
        })
    })
}

fn writer_is_checked(value: &str) -> bool {
    matches!(value.trim(), "true" | "TRUE" | "1" | "Y" | "y" | "X" | "x")
}

fn match_schedule_to_bands<'a>(
    data: &'a SheetData,
    sched: &OverflowSchedule,
) -> Option<ScheduleBandPlan<'a>> {
    let (html_to_col, col_row1_ids, ord_row1_ids) = caption_joins(data, sched);
    if html_to_col.is_empty() {
        return None;
    }

    let first_row = sched.rows.first()?;
    let mut matched_bands = Vec::new();
    let mut covered_cols = BTreeSet::new();
    for (page_index, page) in form_pages(data) {
        for band in &page.bands {
            let Some(template_row) = band.rows.get(band.template_row as usize) else {
                continue;
            };
            let mut cell_map = BTreeMap::new();
            let mut row1_ids = Vec::new();
            let mut has_data_col = false;
            for cell in &template_row.cells {
                if let Some(kind) = html_to_col.get(&cell.id) {
                    match kind {
                        CellJoinKind::Text { col_idx, .. }
                        | CellJoinKind::Money { col_idx, .. }
                        | CellJoinKind::Peso { col_idx, .. }
                        | CellJoinKind::Date { col_idx, .. } => {
                            has_data_col = true;
                            covered_cols.insert(*col_idx);
                            row1_ids.extend(col_row1_ids[*col_idx].iter().cloned());
                        }
                        CellJoinKind::Ordinal { .. } => {
                            row1_ids.extend(ord_row1_ids.iter().cloned());
                        }
                    }
                    cell_map.insert(cell.id.clone(), kind.clone());
                    continue;
                }

                // Captionless rows (notably generated popup rows) can still be
                // matched by the repeating writer-key shape committed in the cell.
                let Some(template_key) = cell_writer_key(data, &cell.id).or_else(|| {
                    page.cells
                        .iter()
                        .find(|candidate| candidate.id == cell.id)
                        .map(|candidate| candidate.writer_key.clone())
                        .filter(|key| !key.is_empty())
                }) else {
                    continue;
                };
                if let Some(printed) = cell_printed_caption(data, &cell.id)
                    && let Some((printed_schedule, _, _)) =
                        parse_schedule_row_and_column_pub(printed)
                            .or_else(|| parse_non_schedule_band_caption(printed, &template_key))
                    && !printed_schedule.eq_ignore_ascii_case(&sched.heading)
                {
                    continue;
                }
                if let Some((col_idx, _)) = first_row
                    .keys
                    .iter()
                    .enumerate()
                    .find(|(_, overflow_key)| row_key_shape_match(&template_key, overflow_key))
                {
                    has_data_col = true;
                    covered_cols.insert(col_idx);
                    row1_ids.extend(col_row1_ids[col_idx].iter().cloned());
                    cell_map.insert(
                        cell.id.clone(),
                        CellJoinKind::Text {
                            col_idx,
                            writer_key: template_key,
                        },
                    );
                } else if template_key.starts_with("derived:")
                    && template_key.to_ascii_lowercase().contains("seq")
                {
                    cell_map.insert(
                        cell.id.clone(),
                        CellJoinKind::Ordinal {
                            writer_key: template_key,
                        },
                    );
                }
            }
            if has_data_col && !cell_map.is_empty() {
                row1_ids.sort();
                row1_ids.dedup();
                matched_bands.push(MatchedBand {
                    page_index,
                    band,
                    cell_map,
                    first_printed_row_cell_ids: row1_ids,
                    text_amount_cols: BTreeSet::new(),
                });
            }
        }
    }

    if matched_bands.is_empty() || covered_cols.len() < sched.columns.len() {
        return None;
    }
    let page_index = matched_bands[0].page_index;
    matched_bands.retain(|band| band.page_index == page_index);
    matched_bands.sort_by(|a, b| {
        a.band
            .row_y
            .first()
            .unwrap_or(&0.0)
            .partial_cmp(b.band.row_y.first().unwrap_or(&0.0))
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    Some(ScheduleBandPlan {
        page_index,
        bands: matched_bands,
    })
}

fn cell_join_writer_key(kind: &CellJoinKind) -> &str {
    match kind {
        CellJoinKind::Text { writer_key, .. }
        | CellJoinKind::Money { writer_key, .. }
        | CellJoinKind::Peso { writer_key, .. }
        | CellJoinKind::Date { writer_key, .. }
        | CellJoinKind::Ordinal { writer_key } => writer_key,
    }
}

/// Whether a join is a schedule's total: its key and its printed caption say
/// total, and neither is a sub-total.
fn is_total_join(writer_key: &str, printed: &str) -> bool {
    let key_lower = writer_key.to_ascii_lowercase();
    let printed_lower = printed.to_ascii_lowercase();
    (key_lower.contains("total") || key_lower.contains("tot"))
        && !key_lower.contains("subtot")
        && printed_lower.contains("total")
        && !printed_lower.contains("sub-total")
}

/// A writer key's namespace: everything up to and including its last colon
/// (`frm1801v2018:`), as [`find_schedule_total_join`] derives it.
fn writer_namespace(writer_key: &str) -> Option<&str> {
    writer_key.rfind(':').map(|colon| &writer_key[..=colon])
}

/// The schedule a printed caption names (`"schedule 1"` from "TOTAL
/// (Schedule 1)"), lower-cased, if it names one.
fn named_schedule(printed: &str) -> Option<String> {
    let lower = printed.to_ascii_lowercase();
    let at = lower.find("schedule")?;
    let name: String = lower[at + "schedule".len()..]
        .trim_start()
        .chars()
        .take_while(|ch| ch.is_ascii_alphanumeric())
        .collect();
    (!name.is_empty()).then(|| format!("schedule {name}"))
}

/// The printed caption of the join that writes `writer_key`, if any.
fn join_printed<'a>(data: &'a SheetData, writer_key: &str) -> Option<&'a str> {
    let cells = &data.writer_cells;
    cells
        .joins
        .iter()
        .filter(|join| join.writer_key == writer_key)
        .find_map(|join| join.printed.as_deref())
        .or_else(|| {
            cells
                .money_joins
                .iter()
                .filter(|join| join.writer_key == writer_key)
                .find_map(|join| join.printed.as_deref())
        })
        .or_else(|| {
            cells
                .peso_joins
                .iter()
                .filter(|join| join.writer_key == writer_key)
                .find_map(|join| join.printed.as_deref())
        })
}

/// The other totals printed on the row of `total` (1801 Schedule 1's
/// Conjugal/Communal total beside its Exclusive one), left to right. A
/// sibling shares the total's writer-key namespace, and when both captions
/// name a schedule it is the same one, as [`find_schedule_total_join`] asks
/// of the total itself.
fn row_sibling_totals(
    data: &SheetData,
    page: &FormPageData,
    total: &TotalJoinInfo,
) -> Vec<TotalJoinInfo> {
    let Some(total_cell) = page.cells.iter().find(|cell| cell.id == total.html_id) else {
        return Vec::new();
    };
    let total_namespace = writer_namespace(&total.writer_key);
    let total_schedule = join_printed(data, &total.writer_key).and_then(named_schedule);
    let on_row = |html_id: &str| {
        page.cells.iter().find(|cell| {
            cell.id == html_id && cell.id != total.html_id && (cell.y - total_cell.y).abs() < 1.0
        })
    };
    let mut out: Vec<(f64, TotalJoinInfo)> = Vec::new();
    let mut add = |writer_key: &str,
                   printed: Option<&str>,
                   html_id: Option<&str>,
                   cents_html_id: Option<&str>,
                   is_money: bool,
                   is_peso: bool| {
        if writer_key == total.writer_key || !is_total_join(writer_key, printed.unwrap_or("")) {
            return;
        }
        if writer_namespace(writer_key) != total_namespace {
            return;
        }
        if let (Some(theirs), Some(ours)) =
            (printed.and_then(named_schedule), total_schedule.as_ref())
            && theirs != *ours
        {
            return;
        }
        let Some(cell) = html_id.and_then(on_row) else {
            return;
        };
        if out.iter().any(|(_, info)| info.html_id == cell.id) {
            return;
        }
        out.push((
            cell.x,
            TotalJoinInfo {
                writer_key: writer_key.to_string(),
                html_id: cell.id.clone(),
                cents_html_id: cents_html_id.map(str::to_string),
                is_money,
                is_peso,
            },
        ));
    };
    for join in &data.writer_cells.joins {
        add(
            &join.writer_key,
            join.printed.as_deref(),
            join.html_ids.first().map(String::as_str),
            None,
            false,
            false,
        );
    }
    for join in &data.writer_cells.money_joins {
        if let Some(cells) = join.cells.first() {
            add(
                &join.writer_key,
                join.printed.as_deref(),
                Some(cells.peso_html_id.as_str()),
                cells.cent_html_id.as_deref(),
                true,
                false,
            );
        }
    }
    for join in &data.writer_cells.peso_joins {
        add(
            &join.writer_key,
            join.printed.as_deref(),
            join.html_ids.first().map(String::as_str),
            None,
            false,
            true,
        );
    }
    out.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
    out.into_iter().map(|(_, info)| info).collect()
}

fn find_schedule_total_join(
    data: &SheetData,
    sched: &OverflowSchedule,
    matched_bands: &[MatchedBand<'_>],
) -> Option<TotalJoinInfo> {
    // Mirror the HTML continuation writer: derive a writer-key namespace from
    // the keys that target this schedule's matched band cells. In practice the
    // official keys carry one form-level colon, so this is the form namespace;
    // a printed schedule mention still wins when several schedules share it.
    let namespaces: BTreeSet<String> = matched_bands
        .iter()
        .flat_map(|band| band.cell_map.values().map(cell_join_writer_key))
        .filter_map(|key| writer_namespace(key).map(str::to_string))
        .collect();
    let sched_lower = sched.heading.to_ascii_lowercase();
    let mut best_exact = None;
    let mut best_same_ns = None;
    let mut best_mentions = None;

    let mut consider = |writer_key: &str,
                        printed: Option<&str>,
                        html_id: Option<&str>,
                        cents_html_id: Option<&str>,
                        is_money: bool,
                        is_peso: bool| {
        let printed = printed.unwrap_or("");
        let printed_lower = printed.to_ascii_lowercase();
        if !is_total_join(writer_key, printed) {
            return;
        }
        let same_ns = namespaces
            .iter()
            .any(|namespace| writer_key.starts_with(namespace));
        let mentions_sched = printed_lower.contains(&sched_lower);
        if !same_ns && !mentions_sched {
            return;
        }
        let Some(html_id) = html_id else {
            return;
        };
        let info = TotalJoinInfo {
            writer_key: writer_key.to_string(),
            html_id: html_id.to_string(),
            cents_html_id: cents_html_id.map(str::to_string),
            is_money,
            is_peso,
        };
        if same_ns && mentions_sched {
            if best_exact.is_none() {
                best_exact = Some(info);
            }
        } else if same_ns && best_same_ns.is_none() {
            best_same_ns = Some(info);
        } else if mentions_sched && best_mentions.is_none() {
            best_mentions = Some(info);
        }
    };

    for join in &data.writer_cells.joins {
        consider(
            &join.writer_key,
            join.printed.as_deref(),
            join.html_ids.first().map(String::as_str),
            None,
            false,
            false,
        );
    }
    for join in &data.writer_cells.money_joins {
        if let Some(cells) = join.cells.first() {
            consider(
                &join.writer_key,
                join.printed.as_deref(),
                Some(cells.peso_html_id.as_str()),
                cells.cent_html_id.as_deref(),
                true,
                false,
            );
        }
    }
    for join in &data.writer_cells.peso_joins {
        consider(
            &join.writer_key,
            join.printed.as_deref(),
            join.html_ids.first().map(String::as_str),
            None,
            false,
            true,
        );
    }
    best_exact.or(best_same_ns).or(best_mentions)
}

#[allow(clippy::too_many_arguments)]
fn copy_total_strip(
    strip: &mut FlowStrip,
    data: &SheetData,
    page: &FormPageData,
    fields: &BTreeMap<String, String>,
    total: &TotalJoinInfo,
    cursor_y: f64,
    shared_boundary: Option<f64>,
    official_page_number: usize,
    events: &mut Vec<BandFitEvent>,
) {
    let Some(total_cell) = page.cells.iter().find(|cell| cell.id == total.html_id) else {
        return;
    };
    let top = total_cell.y - 1.0;
    let bottom = total_cell.y + total_cell.h + 1.0;
    let total_y = cursor_y - SECTION_GAP_PT;
    let top_line_middle = total_top_line(page, total);
    // It lies on the line under the last continued row, where that line was
    // left for it, so the boundary is one line.
    let dy = match (shared_boundary, top_line_middle) {
        (Some(boundary), Some(middle)) => boundary - middle,
        _ => total_y - top,
    };
    let cell_bottom = total_cell.y + total_cell.h;
    for rule in &page.rules {
        match rule {
            // A line starting below the TOTAL cell is the top edge of what
            // follows it on the form (1801's next schedule), not this row's.
            RuleData::Rect(rect) if rect.y > cell_bottom + 0.3 => {}
            RuleData::Rect(rect) => {
                if let Some(clipped) = clip_rect(rect, top, bottom, dy) {
                    strip.rules.push(clipped);
                }
            }
            _ => {
                let (_, y, _, h) = rule_bounds(rule);
                if y + h > top && y < bottom {
                    strip.rules.push(shift_rule(rule, dy));
                }
            }
        }
    }
    let mut texts: Vec<&TextData> = page
        .captions
        .iter()
        .filter(|text| text.y >= top - 0.5 && text.y < bottom - 2.0)
        .collect();
    texts.sort_by(|a, b| a.x.partial_cmp(&b.x).unwrap_or(std::cmp::Ordering::Equal));
    let last_index = texts.len().saturating_sub(1);
    for (index, text) in texts.into_iter().enumerate() {
        let mut copied = shift_text(text, dy);
        if index == last_index && !text.text.is_empty() {
            copied.text = format!("{} (as on page {official_page_number})", text.text);
        }
        strip.captions.push(copied);
    }

    fill_total_cell(strip, data, page, fields, total, dy, events);
    for sibling in row_sibling_totals(data, page, total) {
        fill_total_cell(strip, data, page, fields, &sibling, dy, events);
    }
}

/// One total of the continued TOTAL row, `dy` below its place on the form.
fn fill_total_cell(
    strip: &mut FlowStrip,
    data: &SheetData,
    page: &FormPageData,
    fields: &BTreeMap<String, String>,
    total: &TotalJoinInfo,
    dy: f64,
    events: &mut Vec<BandFitEvent>,
) {
    let Some(total_cell) = page.cells.iter().find(|cell| cell.id == total.html_id) else {
        return;
    };
    let value = fields.get(&total.writer_key).cloned().unwrap_or_default();
    let cloned_total = clone_cell(
        total_cell,
        format!("{}-total-{}", strip.id, total.html_id),
        dy,
    );
    if total.is_money {
        let cloned_cents = total.cents_html_id.as_deref().and_then(|cents_id| {
            page.cells
                .iter()
                .find(|cell| cell.id == cents_id)
                .map(|cents_cell| {
                    clone_cell(cents_cell, format!("{}-total-{}", strip.id, cents_id), dy)
                })
        });
        let cells = money_continuation_cells(
            data,
            &cloned_total,
            cloned_cents.as_ref(),
            Some(&total.html_id),
        );
        match money_join_print(
            &value,
            data.negative_style,
            cells.peso_slot_count,
            cells.cent_slot_count,
        ) {
            MoneyJoinPrint::Split {
                peso: peso_text,
                cents: cents_text,
            } => {
                strip
                    .cells
                    .push(filled_cell(data, cells.peso, &peso_text, true, events));
                if let Some(cents_cell) = cells.cents {
                    strip
                        .cells
                        .push(filled_cell(data, cents_cell, &cents_text, true, events));
                }
            }
            MoneyJoinPrint::Rect(text) => {
                strip.cells.push(filled_amount_rect_cell(
                    data,
                    &cells.union_rect,
                    &text,
                    events,
                ));
            }
        }
    } else if total.is_peso {
        strip.cells.push(fill_whole_peso_continuation_cell(
            data,
            cloned_total,
            &value,
            &total.writer_key,
            events,
        ));
    } else {
        strip
            .cells
            .push(filled_cell(data, cloned_total, &value, false, events));
    }
}

fn strip_transform(width: f64, height: f64) -> [f64; 6] {
    page_fit_transform(PAPER_WIDTH_PT, PAPER_HEIGHT_PT, width, height)
        .expect("positive continuation strip geometry")
}

fn rule_bounds(rule: &RuleData) -> (f64, f64, f64, f64) {
    match rule {
        RuleData::Rect(rect) => (rect.x, rect.y, rect.w, rect.h),
        RuleData::Image(image) => (image.x, image.y, image.w, image.h),
        RuleData::Path(_) => (0.0, 0.0, f64::INFINITY, f64::INFINITY),
    }
}

fn shift_rule(rule: &RuleData, dy: f64) -> RuleData {
    let mut shifted = rule.clone();
    match &mut shifted {
        RuleData::Rect(rect) => rect.y += dy,
        RuleData::Image(image) => image.y += dy,
        RuleData::Path(path) => path.matrix[5] += dy,
    }
    shifted
}

/// `rect` as far as it lies in the band `top..bottom`, moved down by `dy`. A
/// line is never cut through its thickness: a horizontal line is taken whole
/// when its middle lies in the band, else not at all, and an upright line is
/// cut along its length only. A fill is cut to the band.
fn clip_rect(rect: &RectRule, top: f64, bottom: f64, dy: f64) -> Option<RuleData> {
    const LINE_PT: f64 = 3.0;
    let rect_bottom = rect.y + rect.h;
    if rect_bottom <= top + 0.2 || rect.y >= bottom - 0.2 {
        return None;
    }
    let mut clipped = rect.clone();
    if rect.h <= LINE_PT && rect.w >= rect.h {
        let middle = rect.y + rect.h / 2.0;
        if middle < top || middle >= bottom {
            return None;
        }
        clipped.y = rect.y + dy;
        return Some(RuleData::Rect(clipped));
    }
    let y0 = rect.y.max(top);
    let y1 = rect_bottom.min(bottom);
    if y1 - y0 <= 0.05 {
        return None;
    }
    clipped.y = y0 + dy;
    clipped.h = y1 - y0;
    Some(RuleData::Rect(clipped))
}

fn shift_text(text: &TextData, dy: f64) -> TextData {
    let mut shifted = text.clone();
    shifted.y += dy;
    shifted.anchor_y += dy;
    shifted
}

fn band_rect_rule(rect: &BandRectData, dy: f64) -> RuleData {
    RuleData::Rect(RectRule {
        x: rect.x,
        y: rect.y + dy,
        w: rect.w,
        h: rect.h,
        fill: rect.fill.clone(),
        stroke: String::new(),
        stroke_width: 0.0,
        matrix: IDENTITY_MATRIX,
    })
}

#[allow(clippy::too_many_arguments)]
fn input_text_data(
    data: &SheetData,
    _cell: &CellData,
    input: &InputData,
    value: impl Into<String>,
    x: f64,
    y: f64,
    w: f64,
    h: f64,
) -> TextData {
    let style = &input.style;
    TextData {
        source_index: input.source_index,
        id: format!("{}-run", input.id),
        text: value.into(),
        x,
        y,
        w,
        h,
        face: "Arimo".to_string(),
        size: default_input_size(data, input),
        weight: style.weight,
        italic: style.italic,
        colour: style.colour.clone(),
        align: style.align,
        anchor: TextAnchor::Middle,
        anchor_y: y + h / 2.0,
        pivot: [w / 2.0, h / 2.0],
        transform: IDENTITY_MATRIX,
        letter_spacing: style.letter_spacing,
        word_spacing: 0.0,
        line_height: style.line_height,
        wrap: style.wrap,
        clip: true,
        font_fallback: false,
    }
}

fn clone_cell(cell: &CellData, id: String, dy: f64) -> CellData {
    let mut cloned = cell.clone();
    cloned.id = id;
    cloned.y += dy;
    if let Some(hit_box) = &mut cloned.hit_box {
        hit_box.y += dy;
    }
    for (index, input) in cloned.inputs.iter_mut().enumerate() {
        input.id = format!("{}-i{index}", cloned.id);
        input.name = cloned.id.clone();
    }
    for slot in cloned.comb_slots.iter_mut() {
        slot.y += dy;
        if let Some(input) = &mut slot.input {
            input.id = format!("{}-s{}", cloned.id, slot.index);
            input.name = cloned.id.clone();
        }
    }
    cloned
}

fn filled_cell(
    data: &SheetData,
    cell: CellData,
    value: &str,
    right_align_comb: bool,
    events: &mut Vec<BandFitEvent>,
) -> FilledCell {
    filled_cell_with_format_key(data, cell, value, right_align_comb, None, events)
}

fn filled_amount_rect_cell(
    data: &SheetData,
    cell: &CellData,
    value: &str,
    events: &mut Vec<BandFitEvent>,
) -> FilledCell {
    let input = cell
        .comb_slots
        .first()
        .and_then(|slot| slot.input.as_ref())
        .or_else(|| cell.inputs.first());
    let Some(input) = input else {
        return FilledCell {
            cell: cell.clone(),
            runs: Vec::new(),
        };
    };
    let measure = TextMeasure {
        face: Face::Arimo,
        word_spacing_pt: word_spacing_for_slug(&data.slug),
        letter_spacing_pt: input.style.letter_spacing,
    };
    let size = measure.fit((cell.w - 4.0).max(1.0), value, 9.0);
    if size + crate::fill::FIT_EPSILON_PT < 9.0 {
        record_band_fit(
            events,
            &cell.id,
            &cell.writer_key,
            value,
            value,
            crate::continuation::TruncationKind::Shrunk,
            html_font_size(size),
        );
    }
    let x = cell.x + 1.0;
    let y = cell.y + 0.75;
    let w = (cell.w - 3.0).max(1.0);
    let h = (cell.h - 1.5).max(1.0);
    let mut text = input_text_data(data, cell, input, value.to_string(), x, y, w, h);
    text.align = TextAlign::Right;
    text.size = html_font_size(size);
    text.line_height = 0.0;
    FilledCell {
        cell: cell.clone(),
        runs: vec![FilledTextRun {
            backing: None,
            input_id: None,
            slot_index: None,
            text,
        }],
    }
}

fn filled_cell_with_format_key(
    data: &SheetData,
    cell: CellData,
    value: &str,
    right_align_comb: bool,
    format_key: Option<&str>,
    events: &mut Vec<BandFitEvent>,
) -> FilledCell {
    filled_cell_on_side(
        data,
        cell,
        value,
        right_align_comb,
        format_key,
        false,
        events,
    )
}

/// In one continuation table every peso amount sits on the same side of its
/// box: where a figure of its row or of its column prints on the right, the
/// amount follows, and the amounts of its own row and column follow it in
/// turn. A column runs through every sheet of the schedule, its total included.
fn align_schedule_amounts(
    data: &SheetData,
    strips: &mut [FlowStrip],
    events: &mut Vec<BandFitEvent>,
) {
    let half_points = |value: f64| (value * 2.0).round() as i64;
    let figure_side = |cell: &FilledCell, with_centavos: bool| -> Option<TextAlign> {
        let [run] = cell.runs.as_slice() else {
            return None;
        };
        let text = &run.text.text;
        (run.slot_index.is_none()
            && run.text.align != TextAlign::Center
            && (is_formatted_money_amount(text)
                || (!with_centavos && is_formatted_whole_peso_amount(text)))
            && !is_identifier_cell(&cell.cell.writer_key, None))
        .then_some(run.text.align)
    };
    // Every pass moves at least one amount to the right for good.
    let amounts: usize = strips.iter().map(|strip| strip.cells.len()).sum();
    for _ in 0..amounts {
        let mut right_rows = BTreeSet::new();
        let mut right_columns = BTreeSet::new();
        for (sheet, strip) in strips.iter().enumerate() {
            for cell in &strip.cells {
                if figure_side(cell, false) == Some(TextAlign::Right) {
                    let cell = &cell.cell;
                    right_rows.insert((sheet, half_points(cell.y), half_points(cell.h)));
                    right_columns.insert((half_points(cell.x), half_points(cell.w)));
                }
            }
        }
        let mut moved = false;
        for (sheet, strip) in strips.iter_mut().enumerate() {
            for cell in strip.cells.iter_mut() {
                let row = (sheet, half_points(cell.cell.y), half_points(cell.cell.h));
                let column = (half_points(cell.cell.x), half_points(cell.cell.w));
                if figure_side(cell, true).is_some_and(|side| side != TextAlign::Right)
                    && (right_rows.contains(&row) || right_columns.contains(&column))
                {
                    let value = cell.runs[0].text.text.clone();
                    *cell = filled_cell_on_side(
                        data,
                        cell.cell.clone(),
                        &value,
                        false,
                        None,
                        true,
                        events,
                    );
                    moved = true;
                }
            }
        }
        if !moved {
            break;
        }
    }
}

/// `amount_on_right`: a peso amount with centavos prints on the right of its
/// box, whatever its field's own alignment.
#[allow(clippy::too_many_arguments)]
fn filled_cell_on_side(
    data: &SheetData,
    cell: CellData,
    value: &str,
    right_align_comb: bool,
    format_key: Option<&str>,
    amount_on_right: bool,
    events: &mut Vec<BandFitEvent>,
) -> FilledCell {
    let mut runs = Vec::new();
    let key = format_key.unwrap_or(&cell.writer_key);
    let mut print = Cow::Borrowed(value);
    if !is_email_key(key) {
        print = Cow::Owned(print.to_ascii_uppercase());
    }
    if !cell.comb_slots.is_empty()
        && is_attachment_count_key(key)
        && !print.is_empty()
        && print.bytes().all(|byte| byte.is_ascii_digit())
        && print.len() < cell.comb_slots.len()
    {
        print = Cow::Owned(format!("{print:0>width$}", width = cell.comb_slots.len()));
    }
    // A market value typed without separators prints like the amounts
    // beside it, as on the form's own pages.
    if cell.comb_slots.is_empty()
        && crate::fill::is_typed_market_value_key(key)
        && let Some(amount) =
            crate::fill::typed_amount_print(key, print.as_ref(), data.negative_style)
    {
        print = Cow::Owned(amount);
    }
    let value = print.as_ref();
    if !cell.comb_slots.is_empty() {
        let chars: Vec<String> = value.chars().map(|ch| ch.to_string()).collect();
        let slots = cell.comb_slots.len();
        let amount_comb = is_amount_comb_value(value)
            && (is_amount_comb_key(key) || is_formatted_money_amount(value));
        let centavos_in_peso_comb = is_amount_comb_key(key) && value.contains('.');
        if amount_comb && (chars.len() > slots || centavos_in_peso_comb) {
            let formatted = format_comb_amount_for_rect(value, data.negative_style);
            return filled_amount_rect_cell(data, &cell, &formatted, events);
        }
        if chars.len() > slots {
            // The HTML engine moves an over-capacity value out of the comb and
            // prints it whole on the continuation white band. Keep the full
            // value as one run rather than silently losing its edge digits.
            if let Some(input) = cell
                .comb_slots
                .first()
                .and_then(|slot| slot.input.as_ref())
                .or_else(|| cell.inputs.first())
            {
                let x = cell.x + 2.0;
                let y = cell.y + 0.75;
                let w = (cell.w - 3.0).max(1.0);
                let h = (cell.h - 1.5).max(1.0);
                let fitting_room = (cell.w - 4.0).max(1.0);
                let default_size = default_input_size(data, input);
                let width_at_style_size = crate::continuation::arimo_width_pt(value, default_size)
                    + input.style.letter_spacing * value.chars().count() as f64;
                let size = if width_at_style_size > fitting_room && width_at_style_size > 0.0 {
                    ((default_size * fitting_room / width_at_style_size) * 100.0).floor() / 100.0
                } else {
                    default_size
                };
                if size + crate::fill::FIT_EPSILON_PT < default_size {
                    record_band_fit(
                        events,
                        &cell.id,
                        &cell.writer_key,
                        value,
                        value,
                        crate::continuation::TruncationKind::Shrunk,
                        size,
                    );
                }
                let mut text = input_text_data(data, &cell, input, value.to_string(), x, y, w, h);
                text.align = TextAlign::Left;
                text.size = size;
                runs.push(FilledTextRun {
                    backing: None,
                    input_id: None,
                    slot_index: None,
                    text,
                });
            }
        } else {
            let start = if right_align_comb {
                slots.saturating_sub(chars.len())
            } else {
                0
            };
            for (slot_index, slot) in cell.comb_slots.iter().enumerate() {
                let input = slot.input.as_ref().or_else(|| cell.inputs.first());
                let Some(input) = input else {
                    continue;
                };
                let ch = slot_index
                    .checked_sub(start)
                    .and_then(|offset| chars.get(offset))
                    .cloned()
                    .unwrap_or_default();
                runs.push(FilledTextRun {
                    backing: None,
                    input_id: Some(input.id.clone()),
                    slot_index: Some(slot.index),
                    text: input_text_data(data, &cell, input, ch, slot.x, slot.y, slot.w, slot.h),
                });
            }
        }
    } else if !value.is_empty()
        && let Some(input) = cell.inputs.first()
    {
        let caption = cell_printed_caption(data, &cell.id)
            .or_else(|| printed_caption_for_writer_key(data, key));
        let is_rate = is_rate_cell(key, caption);
        let formatted_rate = (is_rate && is_percentage_rate_cell(key, caption))
            .then(|| format_percentage_rate(value, false))
            .flatten();
        let center_short_code = !is_rate
            && is_short_code_cell(key, caption, formatted_rate.as_deref().unwrap_or(value));
        let formatted_plain_whole_peso = (!is_rate
            && !center_short_code
            && is_whole_peso_writer_key(key)
            && is_amount_typed_cell(key, caption)
            && (is_formatted_whole_peso_amount(value) || is_formatted_money_amount(value)))
        .then(|| format_plain_whole_peso_with_commas(value, data.negative_style))
        .flatten();
        let display = formatted_rate
            .as_deref()
            .or(formatted_plain_whole_peso.as_deref())
            .unwrap_or(value);
        let right_align_numeric = !is_rate
            && !center_short_code
            && ((is_amount_typed_cell(key, caption)
                && (is_formatted_money_amount(value) || is_formatted_whole_peso_amount(value)))
                || (is_quantity_typed_key(key) && is_formatted_numeric_quantity(value))
                || (amount_on_right
                    && is_formatted_money_amount(value)
                    && !is_identifier_cell(key, caption)));
        let figure = right_align_numeric
            || (!is_rate
                && (is_formatted_money_amount(value) || is_formatted_whole_peso_amount(value)))
            || is_identifier_cell(key, caption);
        let unpadded_input =
            input_without_encoded_writer_value_padding(data, key, caption, input, &cell);
        // An amount that follows its table to the right fits the box it is
        // drawn in, 2 pt from the edge where the box has the room.
        let follows_to_right =
            right_align_numeric && !crate::fill::writer_statically_right_aligned(key, caption);
        let padded_draw_input = right_align_numeric.then(|| {
            let padded = input_with_writer_value_padding(data, key, caption, input, &cell);
            if follows_to_right {
                crate::fill::input_following_to_right(data, &cell, padded, display)
            } else {
                padded
            }
        });
        let fitting_input = match &padded_draw_input {
            Some(padded) if follows_to_right => padded,
            Some(_) => input,
            None => unpadded_input.as_ref().unwrap_or(input),
        };
        let draw_input = if right_align_numeric {
            padded_draw_input
                .as_ref()
                .expect("right-aligned draw input")
        } else {
            fitting_input
        };
        let x = cell.x + draw_input.inset[3];
        let y = cell.y + draw_input.inset[0];
        let w = (cell.w - draw_input.inset[3] - draw_input.inset[1]).max(0.0);
        let h = (cell.h - draw_input.inset[0] - draw_input.inset[2]).max(0.0);
        let fit = fit_plain_text_for_input(
            data,
            cell.w,
            cell.h,
            fitting_input,
            display,
            !right_align_numeric,
            figure,
        );
        let mut text = input_text_data(data, &cell, draw_input, display.to_string(), x, y, w, h);
        text.align = if (is_rate || center_short_code) && !display.is_empty() {
            TextAlign::Center
        } else if right_align_numeric {
            TextAlign::Right
        } else {
            draw_input.style.align
        };
        if let Some(fit) = fit {
            record_plain_fit(events, &cell.id, &cell.writer_key, display, &fit);
            text.text = fit.text;
            text.size = html_font_size(fit.font_size_pt);
            text.line_height = if fit.two_lines {
                crate::fill::multiline_input_pitch(fit.font_size_pt)
            } else {
                draw_input.style.line_height
            };
        } else {
            text.size = default_input_size(data, draw_input);
        }
        runs.push(FilledTextRun {
            backing: None,
            input_id: Some(input.id.clone()),
            slot_index: None,
            text,
        });
    }
    FilledCell { cell, runs }
}

fn fill_whole_peso_continuation_cell(
    data: &SheetData,
    cell: CellData,
    value: &str,
    format_key: &str,
    events: &mut Vec<BandFitEvent>,
) -> FilledCell {
    let cell_id = cell.id.clone();
    let filled = match peso_print(value, data.negative_style) {
        crate::fill::PesoPrint::Boxes(pesos) if pesos.chars().count() <= cell.comb_slots.len() => {
            filled_cell_with_format_key(data, cell, &pesos, true, Some(format_key), events)
        }
        crate::fill::PesoPrint::Boxes(pesos) => {
            let formatted = format_comb_amount_for_rect(&pesos, data.negative_style);
            filled_amount_rect_cell(data, &cell, &formatted, events)
        }
        crate::fill::PesoPrint::Rect(text) => filled_amount_rect_cell(data, &cell, &text, events),
    };
    let logical = format_comb_amount_for_rect(value, data.negative_style);
    reconcile_money_fit_events(events, std::slice::from_ref(&cell_id), &logical);
    filled
}

fn split_writer_date(value: &str) -> Option<(String, Option<String>, String)> {
    let value = value.trim();
    let parts: Vec<&str> = if value.contains('-') {
        let iso: Vec<&str> = value.split('-').collect();
        match iso.as_slice() {
            [year, month, day] if year.len() == 4 => vec![month, day, year],
            _ => return None,
        }
    } else {
        value.split('/').collect()
    };
    if parts
        .iter()
        .any(|part| part.is_empty() || !part.chars().all(|ch| ch.is_ascii_digit()))
    {
        return None;
    }
    let two = |part: &str| (part.len() <= 2).then(|| format!("{part:0>2}"));
    match parts.as_slice() {
        [month, day, year] if year.len() == 4 => {
            Some((two(month)?, Some(two(day)?), year.to_string()))
        }
        [month, year] if year.len() == 4 => Some((two(month)?, None, year.to_string())),
        _ => None,
    }
}

fn is_whole_peso_comb_key(key: &str) -> bool {
    key.starts_with("derived:p2_")
        || key.starts_with("derived:p3_")
        || key.starts_with("derived:tp_p")
        || key.starts_with("derived:sp_p")
        || key.starts_with("derived:amount_")
}

fn is_numeric_zero(value: &str) -> bool {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        return true;
    }
    let bare: String = trimmed
        .chars()
        .filter(|ch| *ch != ',' && *ch != '(' && *ch != ')')
        .collect();
    bare.parse::<f64>().is_ok_and(|amount| amount == 0.0)
}

fn continuation_writer_key(
    row: &crate::continuation::OverflowRow,
    col_idx: usize,
    fallback: &str,
) -> String {
    row.keys
        .get(col_idx)
        .cloned()
        .unwrap_or_else(|| fallback.to_string())
}

fn reconcile_money_fit_events(
    events: &mut Vec<BandFitEvent>,
    cell_ids: &[String],
    logical_text: &str,
) {
    let Some(first) = cell_ids
        .iter()
        .filter_map(|id| events.iter().position(|event| event.cell_id == *id))
        .min()
    else {
        return;
    };
    events[first].original_text = logical_text.to_string();
    events[first].rendered_text = logical_text.to_string();
    let keep = events[first].cell_id.clone();
    events.retain(|event| !cell_ids.contains(&event.cell_id) || event.cell_id == keep);
}

enum MoneyJoinPrint {
    Split { peso: String, cents: String },
    Rect(String),
}

fn money_rect_print(value: &str, negative_style: NegativeStyle) -> String {
    match split_writer_money(value) {
        Some((negative, peso, cents)) => {
            format_rect_amount(negative, &peso, Some(&cents), negative_style)
        }
        None => format_comb_amount_for_rect(value, negative_style),
    }
}

fn money_join_print(
    value: &str,
    negative_style: NegativeStyle,
    peso_slot_count: usize,
    cent_slot_count: usize,
) -> MoneyJoinPrint {
    match split_writer_money(value) {
        Some((negative, peso, cents)) => {
            let zero = peso.chars().chain(cents.chars()).all(|ch| ch == '0');
            if negative && !zero && negative_style == NegativeStyle::Parentheses {
                MoneyJoinPrint::Rect(format_rect_amount(
                    negative,
                    &peso,
                    Some(&cents),
                    negative_style,
                ))
            } else {
                let signed_peso = signed_digits(negative, &peso, &cents, negative_style);
                if cent_slot_count == 2 && signed_peso.chars().count() <= peso_slot_count {
                    MoneyJoinPrint::Split {
                        peso: signed_peso,
                        cents,
                    }
                } else {
                    MoneyJoinPrint::Rect(format_rect_amount(
                        negative,
                        &peso,
                        Some(&cents),
                        negative_style,
                    ))
                }
            }
        }
        None => MoneyJoinPrint::Rect(format_comb_amount_for_rect(value, negative_style)),
    }
}

fn subset_comb_cell(template: &CellData, suffix: &str, slots: &[CombSlotData]) -> CellData {
    let mut cell = template.clone();
    cell.id = format!("{}{}", template.id, suffix);
    cell.comb_slots = slots.to_vec();
    if let Some(comb) = &mut cell.comb {
        comb.capacity = slots.len() as u32;
        comb.slots = slots.len() as u32;
    }
    if !slots.is_empty() {
        let left = slots
            .iter()
            .map(|slot| slot.x)
            .fold(f64::INFINITY, f64::min);
        let top = slots
            .iter()
            .map(|slot| slot.y)
            .fold(f64::INFINITY, f64::min);
        let right = slots
            .iter()
            .map(|slot| slot.x + slot.w)
            .fold(f64::NEG_INFINITY, f64::max);
        let bottom = slots
            .iter()
            .map(|slot| slot.y + slot.h)
            .fold(f64::NEG_INFINITY, f64::max);
        cell.x = left;
        cell.y = top;
        cell.w = right - left;
        cell.h = bottom - top;
        if let Some(hit_box) = &mut cell.hit_box {
            hit_box.x = cell.x;
            hit_box.y = cell.y;
            hit_box.w = cell.w;
            hit_box.h = cell.h;
        }
    }
    cell
}

fn union_money_rect_cell(peso: &CellData, cents: Option<&CellData>) -> CellData {
    let Some(cents) = cents else {
        return peso.clone();
    };
    let mut cell = peso.clone();
    let left = cell.x.min(cents.x);
    let top = cell.y.min(cents.y);
    let right = (cell.x + cell.w).max(cents.x + cents.w);
    let bottom = (cell.y + cell.h).max(cents.y + cents.h);
    cell.x = left;
    cell.y = top;
    cell.w = right - left;
    cell.h = bottom - top;
    if let Some(hit_box) = &mut cell.hit_box {
        hit_box.x = cell.x;
        hit_box.y = cell.y;
        hit_box.w = cell.w;
        hit_box.h = cell.h;
    }
    cell
}

fn money_cells_for_source_id<'a>(data: &'a SheetData, source_id: &str) -> Option<&'a MoneyCells> {
    data.writer_cells
        .money_joins
        .iter()
        .flat_map(|join| join.cells.iter())
        .find(|cells| {
            cells.peso_html_id == source_id
                || cells.decimal_html_id.as_deref() == Some(source_id)
                || cells.cent_html_id.as_deref() == Some(source_id)
        })
}

struct MoneyContinuationCells {
    peso: CellData,
    cents: Option<CellData>,
    union_rect: CellData,
    peso_slot_count: usize,
    cent_slot_count: usize,
}

fn money_continuation_cells(
    data: &SheetData,
    peso_cell: &CellData,
    cents_cell: Option<&CellData>,
    source_id_override: Option<&str>,
) -> MoneyContinuationCells {
    if let Some(cents_cell) = cents_cell {
        return MoneyContinuationCells {
            peso: peso_cell.clone(),
            cents: Some(cents_cell.clone()),
            union_rect: union_money_rect_cell(peso_cell, Some(cents_cell)),
            peso_slot_count: peso_cell.comb_slots.len(),
            cent_slot_count: cents_cell.comb_slots.len(),
        };
    }

    let source_id = source_id_override
        .or_else(|| continuation_source_cell_id(&peso_cell.id))
        .unwrap_or(&peso_cell.id);
    let point_slot =
        money_cells_for_source_id(data, source_id).is_some_and(|cells| cells.point_slot);
    let mut peso_slots: Vec<CombSlotData> = peso_cell
        .comb_slots
        .iter()
        .filter(|slot| slot.input.is_some())
        .cloned()
        .collect();
    let mut cent_slots = None;
    if peso_slots.len() >= 5 {
        let cents = peso_slots.split_off(peso_slots.len() - 2);
        let point_is_gap = match (peso_slots.last(), cents.first()) {
            (Some(last), Some(first)) => first.index > last.index + 1,
            _ => false,
        };
        if point_slot && !point_is_gap {
            peso_slots.pop();
        }
        cent_slots = Some(cents);
    }
    if let Some(cent_slots) = cent_slots {
        let peso = subset_comb_cell(peso_cell, "-peso", &peso_slots);
        let cents = subset_comb_cell(peso_cell, "-cents", &cent_slots);
        MoneyContinuationCells {
            union_rect: peso_cell.clone(),
            peso_slot_count: peso.comb_slots.len(),
            cent_slot_count: cents.comb_slots.len(),
            peso,
            cents: Some(cents),
        }
    } else {
        MoneyContinuationCells {
            peso: peso_cell.clone(),
            cents: None,
            union_rect: peso_cell.clone(),
            peso_slot_count: peso_cell.comb_slots.len(),
            cent_slot_count: 0,
        }
    }
}

fn ordinal_text_data(template: &TextData, row_number: usize, dy: f64) -> TextData {
    let mut text = shift_text(template, dy);
    if !text.id.is_empty() {
        text.id = format!("{}-r{row_number}", text.id);
    }
    let is_letter = template.text.len() == 1 && template.text.as_bytes()[0].is_ascii_uppercase();
    text.text = if is_letter && (1..=26).contains(&row_number) {
        ((b'A' + row_number as u8 - 1) as char).to_string()
    } else {
        row_number.to_string()
    };
    text
}

fn detect_page_header_bottom(page: &FormPageData, first_band_y: f64) -> f64 {
    let first_section_y = page
        .captions
        .iter()
        .filter(|text| {
            let low = text.text.trim().to_ascii_lowercase();
            text.y > 70.0
                && (low.starts_with("part ")
                    || low.starts_with("schedule ")
                    || low.starts_with("1.a"))
        })
        .map(|text| text.y)
        .fold(first_band_y, f64::min);
    let has_header_tin = page.captions.iter().any(|text| {
        text.y < first_section_y
            && (text.text.trim().eq_ignore_ascii_case("TIN")
                || text.text.contains("Taxpayer")
                || text.text.contains("Donor")
                || text.text.contains("Decedent"))
    });
    if has_header_tin {
        let max_cell_bottom = page
            .cells
            .iter()
            .filter(|cell| cell.field_kind.is_some() && cell.y < first_section_y - 2.0)
            .map(|cell| cell.y + cell.h)
            .filter(|bottom| *bottom <= first_section_y + 1.0)
            .fold(0.0_f64, f64::max);
        if max_cell_bottom > 40.0 {
            return max_cell_bottom + 0.5;
        }
    }
    let title_box_bottom = page
        .rules
        .iter()
        .filter_map(|rule| match rule {
            RuleData::Rect(rect) if rect.w > 400.0 && rect.h >= 0.5 && rect.y > 60.0 => {
                (rect.y + rect.h <= first_section_y + 0.5).then_some(rect.y + rect.h)
            }
            _ => None,
        })
        .fold(0.0_f64, f64::max);
    if title_box_bottom > 60.0 {
        return title_box_bottom + 0.5;
    }
    (first_section_y - 1.5).max(85.0)
}

fn find_band_header_top(
    page: &FormPageData,
    prev_bottom: f64,
    table_top_y: f64,
    band: &BandTemplateData,
) -> f64 {
    let min_top = prev_bottom.max(table_top_y - 48.0);
    let heavy_rule_above = page
        .rules
        .iter()
        .filter_map(|rule| match rule {
            RuleData::Rect(rect)
                if rect.w > 400.0
                    && rect.h >= 0.9
                    && rect.y >= min_top - 2.0
                    && rect.y <= table_top_y - 10.0 =>
            {
                Some(rect.y)
            }
            _ => None,
        })
        .fold(None::<f64>, |acc, y| {
            Some(acc.map_or(y, |prev| prev.max(y)))
        });
    if let Some(hr_y) = heavy_rule_above {
        let band_y0 = band.row_y.first().copied().unwrap_or(table_top_y);
        let mut top = hr_y;
        for spanning in &band.spanning {
            let sp_top = band_y0 + spanning.d_top;
            if sp_top >= min_top - 2.0 && sp_top < top && top - sp_top <= 36.0 {
                top = sp_top;
            }
        }
        for text in &page.captions {
            if text.y >= min_top && text.y < top && top - text.y <= 16.0 {
                let low = text.text.to_ascii_lowercase();
                if low.starts_with("schedule ") || low.starts_with("part ") {
                    top = text.y - 1.5;
                }
            }
        }
        return top.max(min_top);
    }
    min_top
}

fn header_ranges(
    page: &FormPageData,
    header_bottom_y: f64,
    bands: &[MatchedBand<'_>],
) -> Vec<(f64, f64)> {
    let mut ranges = Vec::with_capacity(bands.len());
    let mut prev_bottom = header_bottom_y;
    for matched in bands {
        let band_y0 = matched.band.row_y.first().copied().unwrap_or(0.0);
        let row1_min_y = matched
            .first_printed_row_cell_ids
            .iter()
            .filter_map(|id| {
                page.cells
                    .iter()
                    .find(|cell| cell.id == *id)
                    .map(|cell| cell.y)
            })
            .fold(band_y0, f64::min);
        let table_top_y = row1_min_y.min(band_y0);
        let header_top = find_band_header_top(page, prev_bottom, table_top_y, matched.band);
        ranges.push((header_top, table_top_y));
        prev_bottom = matched.band.row_y.last().copied().unwrap_or(band_y0) + 0.5;
    }
    ranges
}

fn copied_header_has_identity(page: &FormPageData, header_bottom_y: f64) -> bool {
    page.captions.iter().any(|text| {
        text.y < header_bottom_y - 1.0
            && (text.text.trim().eq_ignore_ascii_case("TIN")
                || text.text.contains("Taxpayer")
                || text.text.contains("Donor")
                || text.text.contains("Decedent"))
    })
}

fn identity_caption(id: String, value: String, x: f64, y: f64, w: f64) -> TextData {
    let size = 7.5;
    let line_height = size * 1.2;
    TextData {
        source_index: None,
        id,
        text: value,
        x,
        y,
        w,
        h: line_height,
        face: "Arimo".to_string(),
        size,
        weight: 700,
        italic: false,
        colour: "#000000".to_string(),
        align: TextAlign::Left,
        anchor: TextAnchor::Baseline,
        anchor_y: crate::model::baseline_y_for_middle("Arimo", size, y + line_height / 2.0),
        pivot: [w / 2.0, line_height / 2.0],
        transform: IDENTITY_MATRIX,
        letter_spacing: 0.0,
        word_spacing: 0.0,
        line_height,
        wrap: false,
        clip: false,
        font_fallback: false,
    }
}

fn emit_identity_strip(
    strip: &mut FlowStrip,
    data: &SheetData,
    fields: &BTreeMap<String, String>,
    cursor_y: f64,
) -> f64 {
    let meta = crate::continuation::extract_header_meta_pub(&data.slug, fields);
    let strip_y = cursor_y;
    let strip_h = 15.0;
    let strip_x = 22.0;
    let strip_w = strip.width - 44.0;
    strip.rules.push(RuleData::Rect(RectRule {
        x: strip_x,
        y: strip_y,
        w: strip_w,
        h: strip_h,
        fill: "#e6e6e6".to_string(),
        stroke: String::new(),
        stroke_width: 0.0,
        matrix: IDENTITY_MATRIX,
    }));
    for (x, y, w, h) in [
        (strip_x, strip_y, strip_w, 0.75),
        (strip_x, strip_y + strip_h - 0.75, strip_w, 0.75),
        (strip_x, strip_y, 0.75, strip_h),
        (strip_x + strip_w - 0.75, strip_y, 0.75, strip_h),
    ] {
        strip.rules.push(RuleData::Rect(RectRule {
            x,
            y,
            w,
            h,
            fill: "#000000".to_string(),
            stroke: String::new(),
            stroke_width: 0.0,
            matrix: IDENTITY_MATRIX,
        }));
    }
    let mut parts = Vec::new();
    if !meta.tin.is_empty() {
        parts.push(format!("TIN: {}", meta.tin));
    }
    if !meta.taxpayer_name.is_empty() {
        parts.push(format!("Taxpayer: {}", meta.taxpayer_name));
    }
    if !meta.period.is_empty() {
        parts.push(format!("Period: {}", meta.period));
    }
    strip.captions.push(identity_caption(
        format!("{}-identity", strip.id),
        parts.join("   |   "),
        strip_x + 4.0,
        strip_y + 3.0,
        strip_w - 8.0,
    ));
    strip_y + strip_h + 6.0
}

fn copy_header(
    strip: &mut FlowStrip,
    data: &SheetData,
    page: &FormPageData,
    fields: &BTreeMap<String, String>,
    header_bottom_y: f64,
    events: &mut Vec<BandFitEvent>,
) {
    for rule in &page.rules {
        let (_, y, _, h) = rule_bounds(rule);
        if y < header_bottom_y && y + h <= header_bottom_y + 2.0 {
            strip.rules.push(rule.clone());
        } else if let RuleData::Rect(rect) = rule
            && y < header_bottom_y
            && let Some(clipped) = clip_rect(rect, y, header_bottom_y, 0.0)
        {
            // A line running on past the header (the page frame's left and
            // right edges) is drawn down to the header's bottom, so the
            // copied header and TIN band stay closed at both sides.
            strip.rules.push(clipped);
        }
    }
    for text in &page.captions {
        if text.y < header_bottom_y - 1.0 {
            let mut copied = text.clone();
            if copied.text.starts_with("Page ") {
                copied.text = "Add'l Sheet".to_string();
            }
            strip.captions.push(copied);
        }
    }
    for cell in &page.cells {
        if cell.y >= header_bottom_y - 1.0 {
            continue;
        }
        let mut cloned = clone_cell(cell, format!("{}-band-header-{}", strip.id, cell.id), 0.0);
        let xbox = xbox_join_for_cell(data, cell);
        let value = if let Some(join) = xbox {
            let checked = fields
                .get(&join.writer_key)
                .is_some_and(|value| writer_is_checked(value));
            if checked {
                "X".to_string()
            } else {
                String::new()
            }
        } else {
            let key = if cell.writer_key.is_empty() {
                cell_writer_key(data, &cell.id).unwrap_or_default()
            } else {
                cell.writer_key.clone()
            };
            fields.get(&key).cloned().unwrap_or_default()
        };
        if xbox.is_none() {
            cloned.writer_key = cell_writer_key(data, &cell.id).unwrap_or_default();
        }
        let mut filled = filled_cell(data, cloned, &value, false, events);
        if xbox.is_some() {
            for run in &mut filled.runs {
                run.text.align = TextAlign::Center;
            }
        }
        strip.cells.push(filled);
    }
}

/// The line the form draws under the rows of `band`, and the row top it is
/// drawn at: the band's template line where that stands between two rows,
/// else the line under the row continued rows are cloned from. A band's first
/// line can be the heavier line under its heading, its last the table's
/// bottom edge.
/// The frame a band's rows stand in: its two outermost uprights, when both
/// are at least `FRAME_WEIGHT_MIN_PT` wide.
#[derive(Clone)]
struct BandFrame {
    left: f64,
    right: f64,
    weight: f64,
    fill: String,
}

const FRAME_WEIGHT_MIN_PT: f64 = 1.0;

fn band_frame(band: &BandTemplateData) -> Option<BandFrame> {
    let uprights: Vec<_> = band
        .spanning
        .iter()
        .map(|spanning| &spanning.rect)
        .filter(|rect| rect.w < rect.h.max(3.0))
        .collect();
    let left = uprights
        .iter()
        .min_by(|a, b| a.x.partial_cmp(&b.x).unwrap_or(std::cmp::Ordering::Equal))?;
    let right = uprights.iter().max_by(|a, b| {
        (a.x + a.w)
            .partial_cmp(&(b.x + b.w))
            .unwrap_or(std::cmp::Ordering::Equal)
    })?;
    (left.w >= FRAME_WEIGHT_MIN_PT && right.w >= FRAME_WEIGHT_MIN_PT && right.x > left.x).then(
        || BandFrame {
            left: left.x,
            right: right.x + right.w,
            weight: left.w.min(right.w),
            fill: left.fill.clone(),
        },
    )
}

/// The middle of the TOTAL row's top line, the highest line across the row
/// at its top; `None` when the page has no TOTAL cell or the row no such line.
fn total_top_line(page: &FormPageData, total: &TotalJoinInfo) -> Option<f64> {
    let total_cell = page.cells.iter().find(|cell| cell.id == total.html_id)?;
    let top = total_cell.y - 1.0;
    page.rules
        .iter()
        .filter_map(|rule| match rule {
            RuleData::Rect(rect) if rect.h <= 3.0 && rect.w > 50.0 && rect.w >= rect.h => {
                let middle = rect.y + rect.h / 2.0;
                (middle >= top && middle <= total_cell.y + 0.5).then_some(middle)
            }
            _ => None,
        })
        .min_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal))
}

fn row_line(band: &BandTemplateData) -> (&[BandRectData], f64) {
    let at = |index: usize| {
        let rects = band.boundaries.get(index)?;
        (!rects.is_empty()).then_some((rects.as_slice(), *band.row_y.get(index)?))
    };
    let template = band.template_boundary as usize;
    let between_rows = template > 0 && template + 1 < band.boundaries.len();
    between_rows
        .then(|| at(template))
        .flatten()
        .or_else(|| at(band.template_row as usize + 1))
        .or_else(|| at(template))
        .unwrap_or((&[], 0.0))
}

/// The height of a continued row of `band`: that of the form's row it is
/// cloned from, never the band's shortest row, and tall enough that the
/// lowest ink of an amount at the row's size (its comma, or the bracket of a
/// negative amount) stays `VALUE_INK_CLEAR_PT` above the line under
/// the row wherever the pixel grid puts its baseline.
fn continued_row_pitch(data: &SheetData, page: &FormPageData, band: &BandTemplateData) -> f64 {
    let template = band.template_row as usize;
    let (Some(&row_top), Some(row)) = (band.row_y.get(template), band.rows.get(template)) else {
        return band.row_pitch;
    };
    let own_height = band
        .row_y
        .get(template + 1)
        .map_or(band.row_pitch, |bottom| bottom - row_top);
    let (line, line_row_top) = row_line(band);
    let amount_marks = match data.negative_style {
        NegativeStyle::Minus => "0123456789,.-",
        NegativeStyle::Parentheses => "0123456789,.()",
    };
    let mut pitch = band.row_pitch.max(own_height);
    for cell_ref in &row.cells {
        let Some(cell) = page.cells.iter().find(|cell| cell.id == cell_ref.id) else {
            continue;
        };
        if !cell.comb_slots.is_empty() {
            continue;
        }
        // How far under its row's top the form draws the line under this box.
        let Some(line_drop) = line
            .iter()
            .filter(|rect| rect.x < cell.x + cell.w && rect.x + rect.w > cell.x)
            .map(|rect| rect.y - line_row_top)
            .min_by(f64::total_cmp)
        else {
            continue;
        };
        let amount = filled_cell(data, cell.clone(), "0.00", false, &mut Vec::new());
        let [run] = amount.runs.as_slice() else {
            continue;
        };
        let lowest_ink =
            lowest_value_baseline(&run.text) + ink_under_baseline(&run.text, amount_marks);
        pitch = pitch.max(lowest_ink - row_top + VALUE_INK_CLEAR_PT - line_drop);
    }
    // Sheet geometry is kept to a hundredth of a point.
    (pitch * 100.0 - 1e-6).ceil() / 100.0
}

#[allow(clippy::too_many_arguments)]
fn emit_band_rows(
    strip: &mut FlowStrip,
    data: &SheetData,
    page: &FormPageData,
    matched: &MatchedBand<'_>,
    rows: &[crate::continuation::OverflowRow],
    band_top_y: f64,
    pitch: f64,
    band_index: usize,
    schedule_index: usize,
    continuation_page_index: usize,
    total_follows: bool,
    header_above: bool,
    events: &mut Vec<BandFitEvent>,
) -> Result<Option<f64>, String> {
    let band = matched.band;
    let Some(template_row) = band.rows.get(band.template_row as usize) else {
        return Err(format!(
            "band {} template_row {} is outside {} rows",
            band.id,
            band.template_row,
            band.rows.len()
        ));
    };
    let Some(template_y) = band.row_y.get(band.template_row as usize).copied() else {
        return Err(format!(
            "band {} template row_y {} is outside {} positions",
            band.id,
            band.template_row,
            band.row_y.len()
        ));
    };
    let row_count = rows.len();
    let band_bottom_y = band_top_y + row_count as f64 * pitch;

    let template_boundary = band
        .boundaries
        .get(band.template_boundary as usize)
        .cloned()
        .unwrap_or_default();
    let boundary_base_y = band
        .row_y
        .get(band.template_boundary as usize)
        .copied()
        .unwrap_or(template_y);
    // The table's top line is the band's template line; every row is ruled
    // off with the line the form draws under its own rows.
    let (row_rule, row_rule_base_y) = row_line(band);
    // Where the TOTAL row follows, the line under the last row is the TOTAL
    // row's own top line: it is not drawn here, and its middle is returned
    // for the TOTAL row to put its top line on.
    let mut shared_boundary = None;
    // A table whose sides are frame lines is closed at their weight: its top
    // line and the line under its last row run from side to side at the
    // sides' weight, not as row rules.
    let frame = band_frame(band);
    let row_rule_weight = row_rule.iter().map(|rect| rect.h).fold(0.0, f64::max);
    let frame = frame.filter(|frame| frame.weight > row_rule_weight + 0.01);
    for index in 0..=row_count {
        let (rects, base_y) = if index == 0 {
            (template_boundary.as_slice(), boundary_base_y)
        } else {
            (row_rule, row_rule_base_y)
        };
        let dy = (band_top_y + index as f64 * pitch) - base_y;
        if total_follows && index == row_count && index > 0 {
            shared_boundary = rects.first().map(|rect| rect.y + dy + rect.h / 2.0);
            if shared_boundary.is_some() {
                continue;
            }
        }
        // Under a copied header strip the top line is the form's own.
        let closes = (index == 0 && !header_above) || index == row_count;
        if let (Some(frame), true) = (frame.as_ref(), closes) {
            let middle = rects
                .first()
                .map_or(band_top_y + index as f64 * pitch, |first| {
                    first.y + dy + first.h / 2.0
                });
            strip.rules.push(RuleData::Rect(RectRule {
                x: frame.left,
                y: middle - frame.weight / 2.0,
                w: frame.right - frame.left,
                h: frame.weight,
                fill: frame.fill.clone(),
                stroke: String::new(),
                stroke_width: 0.0,
                matrix: IDENTITY_MATRIX,
            }));
            continue;
        }
        for rect in rects {
            strip.rules.push(band_rect_rule(rect, dy));
        }
    }
    let reach_down = frame.as_ref().map_or(0.24, |frame| frame.weight / 2.0);
    let reach_up = if header_above { 0.24 } else { reach_down };
    for spanning in &band.spanning {
        strip.rules.push(RuleData::Rect(RectRule {
            x: spanning.rect.x,
            y: band_top_y - reach_up,
            w: spanning.rect.w,
            h: (band_bottom_y - band_top_y) + reach_up + reach_down,
            fill: spanning.rect.fill.clone(),
            stroke: String::new(),
            stroke_width: 0.0,
            matrix: IDENTITY_MATRIX,
        }));
    }

    for (row_index, row) in rows.iter().enumerate() {
        let row_y = band_top_y + row_index as f64 * pitch;
        let dy = row_y - template_y;
        for rect in &template_row.rules {
            strip.rules.push(band_rect_rule(rect, dy));
        }
        // A continued row prints its row number; the template row's other
        // marks (decimal dots, % signs, slashes) are not repeated.
        for text in &template_row.texts {
            if text.role != Some(BandTextRole::Enumerated) {
                continue;
            }
            if let Some(caption) = page.captions.iter().find(|caption| caption.id == text.id) {
                strip
                    .captions
                    .push(ordinal_text_data(caption, row.row_number, dy));
            }
        }

        let row_cells_start = strip.cells.len();
        let mut money_parts_by_col: MoneyPartsByCol = BTreeMap::new();
        let mut date_parts_by_col: DatePartsByCol = BTreeMap::new();
        let uniform_rect_cols = &matched.text_amount_cols;

        for cell_ref in &template_row.cells {
            let Some(source_cell) = page.cells.iter().find(|cell| cell.id == cell_ref.id) else {
                return Err(format!(
                    "band row cell {} has no static cell data",
                    cell_ref.id
                ));
            };
            let synthetic_id = format!(
                "cont_s{schedule_index}_p{continuation_page_index}_b{band_index}_r{row_index}_{}",
                cell_ref.id
            );
            let mut cloned = clone_cell(source_cell, synthetic_id, dy);
            let Some(join) = matched.cell_map.get(&cell_ref.id) else {
                strip.cells.push(FilledCell {
                    cell: cloned,
                    runs: Vec::new(),
                });
                continue;
            };
            match join {
                CellJoinKind::Text {
                    col_idx,
                    writer_key,
                } => {
                    let format_key = writer_key.clone();
                    cloned.writer_key = continuation_writer_key(row, *col_idx, writer_key);
                    let value = crate::continuation::split_rate_part(
                        writer_key,
                        row.values.get(*col_idx).cloned().unwrap_or_default(),
                    );
                    let whole_peso_comb =
                        !cloned.comb_slots.is_empty() && is_whole_peso_comb_key(writer_key);
                    if whole_peso_comb {
                        if value.trim().is_empty() && uniform_rect_cols.contains(col_idx) {
                            strip
                                .cells
                                .push(filled_amount_rect_cell(data, &cloned, "", events));
                        } else if is_numeric_zero(&value) && !uniform_rect_cols.contains(col_idx) {
                            strip.cells.push(FilledCell {
                                cell: cloned,
                                runs: Vec::new(),
                            });
                        } else if is_numeric_zero(&value) {
                            // A zero prints as the form page prints this
                            // column's zero: the value as entered.
                            let text = format_comb_amount_for_rect(&value, data.negative_style);
                            strip
                                .cells
                                .push(filled_amount_rect_cell(data, &cloned, &text, events));
                        } else if uniform_rect_cols.contains(col_idx) {
                            let text = match peso_print(&value, data.negative_style) {
                                crate::fill::PesoPrint::Boxes(pesos) => {
                                    format_comb_amount_for_rect(&pesos, data.negative_style)
                                }
                                crate::fill::PesoPrint::Rect(text) => text,
                            };
                            strip
                                .cells
                                .push(filled_amount_rect_cell(data, &cloned, &text, events));
                        } else {
                            strip.cells.push(fill_whole_peso_continuation_cell(
                                data,
                                cloned,
                                &value,
                                &format_key,
                                events,
                            ));
                        }
                    } else if !cloned.comb_slots.is_empty()
                        && uniform_rect_cols.contains(col_idx)
                        && (value.trim().is_empty() || is_amount_comb_value(&value))
                    {
                        let text = format_comb_amount_for_rect(&value, data.negative_style);
                        strip
                            .cells
                            .push(filled_amount_rect_cell(data, &cloned, &text, events));
                    } else {
                        strip.cells.push(filled_cell_with_format_key(
                            data,
                            cloned,
                            &value,
                            false,
                            Some(&format_key),
                            events,
                        ));
                    }
                }
                CellJoinKind::Peso {
                    col_idx,
                    writer_key,
                } => {
                    let format_key = writer_key.clone();
                    cloned.writer_key = continuation_writer_key(row, *col_idx, writer_key);
                    let value = row.values.get(*col_idx).cloned().unwrap_or_default();
                    if uniform_rect_cols.contains(col_idx) && value.trim().is_empty() {
                        strip
                            .cells
                            .push(filled_amount_rect_cell(data, &cloned, "", events));
                    } else if uniform_rect_cols.contains(col_idx) {
                        let text = match peso_print(&value, data.negative_style) {
                            crate::fill::PesoPrint::Boxes(pesos) => {
                                format_comb_amount_for_rect(&pesos, data.negative_style)
                            }
                            crate::fill::PesoPrint::Rect(text) => text,
                        };
                        strip
                            .cells
                            .push(filled_amount_rect_cell(data, &cloned, &text, events));
                    } else {
                        strip.cells.push(fill_whole_peso_continuation_cell(
                            data,
                            cloned,
                            &value,
                            &format_key,
                            events,
                        ));
                    }
                }
                CellJoinKind::Money {
                    col_idx,
                    writer_key,
                    is_peso,
                } => {
                    cloned.writer_key = continuation_writer_key(row, *col_idx, writer_key);
                    let entry = money_parts_by_col.entry(*col_idx).or_default();
                    if *is_peso {
                        entry.0 = Some((
                            cloned,
                            row.values.get(*col_idx).cloned().unwrap_or_default(),
                        ));
                    } else {
                        entry.1 = Some(cloned);
                    }
                }
                CellJoinKind::Date {
                    col_idx,
                    writer_key,
                    part,
                } => {
                    cloned.writer_key = continuation_writer_key(row, *col_idx, writer_key);
                    let entry = date_parts_by_col.entry(*col_idx).or_default();
                    match part {
                        DatePart::Month => {
                            entry.0 = Some((
                                cloned,
                                row.values.get(*col_idx).cloned().unwrap_or_default(),
                            ))
                        }
                        DatePart::Day => entry.1 = Some(cloned),
                        DatePart::Year => entry.2 = Some(cloned),
                    }
                }
                CellJoinKind::Ordinal { writer_key } => {
                    cloned.writer_key.clone_from(writer_key);
                    strip.cells.push(filled_cell(
                        data,
                        cloned,
                        &row.row_number.to_string(),
                        false,
                        events,
                    ));
                }
            }
        }

        for (col_idx, (peso, cents)) in money_parts_by_col {
            let Some((peso_cell, value)) = peso else {
                continue;
            };
            let peso_id = peso_cell.id.clone();
            let cents_id = cents.as_ref().map(|cell| cell.id.clone());
            let cells = money_continuation_cells(data, &peso_cell, cents.as_ref(), None);
            let print = if uniform_rect_cols.contains(&col_idx) {
                MoneyJoinPrint::Rect(if value.trim().is_empty() {
                    String::new()
                } else {
                    money_rect_print(&value, data.negative_style)
                })
            } else if value.trim().is_empty() {
                // A blank row of a column that keeps its combs keeps them too.
                MoneyJoinPrint::Split {
                    peso: String::new(),
                    cents: String::new(),
                }
            } else {
                money_join_print(
                    &value,
                    data.negative_style,
                    cells.peso_slot_count,
                    cells.cent_slot_count,
                )
            };
            match print {
                MoneyJoinPrint::Split {
                    peso: peso_text,
                    cents: cents_text,
                } => {
                    strip
                        .cells
                        .push(filled_cell(data, cells.peso, &peso_text, true, events));
                    if let Some(cents_cell) = cells.cents {
                        strip
                            .cells
                            .push(filled_cell(data, cents_cell, &cents_text, true, events));
                    }
                }
                MoneyJoinPrint::Rect(text) => {
                    strip.cells.push(filled_amount_rect_cell(
                        data,
                        &cells.union_rect,
                        &text,
                        events,
                    ));
                }
            }
            let ids: Vec<String> = std::iter::once(peso_id).chain(cents_id).collect();
            let logical_text = money_rect_print(&value, data.negative_style);
            reconcile_money_fit_events(events, &ids, &logical_text);
        }
        for (_, (month, day, year)) in date_parts_by_col {
            let Some((month_cell, value)) = month else {
                continue;
            };
            if let Some((month_text, day_text, year_text)) = split_writer_date(&value) {
                strip
                    .cells
                    .push(filled_cell(data, month_cell, &month_text, false, events));
                if let (Some(day_cell), Some(day_text)) = (day, day_text) {
                    strip
                        .cells
                        .push(filled_cell(data, day_cell, &day_text, false, events));
                }
                if let Some(year_cell) = year {
                    strip
                        .cells
                        .push(filled_cell(data, year_cell, &year_text, false, events));
                }
            } else {
                strip.cells.push(FilledCell {
                    cell: month_cell,
                    runs: Vec::new(),
                });
                if let Some(day_cell) = day {
                    strip.cells.push(FilledCell {
                        cell: day_cell,
                        runs: Vec::new(),
                    });
                }
                if let Some(year_cell) = year {
                    strip.cells.push(FilledCell {
                        cell: year_cell,
                        runs: Vec::new(),
                    });
                }
            }
        }

        let template_order: BTreeMap<&str, usize> = template_row
            .cells
            .iter()
            .enumerate()
            .map(|(index, cell)| (cell.id.as_str(), index))
            .collect();
        strip.cells[row_cells_start..].sort_by_key(|cell| {
            continuation_source_cell_id(&cell.cell.id)
                .and_then(|source_id| template_order.get(source_id))
                .copied()
                .unwrap_or(usize::MAX)
        });
    }
    Ok(shared_boundary)
}

/// Cell edges that meet do so within the width of the rule between them
/// (0.24 to 0.48 pt on the committed sheets).
const SHARED_EDGE_PT: f64 = 0.6;

/// One schedule's tables as its extra sheet draws them. A column that no
/// field writes and that carries no heading or printed text is left out, and
/// the text field beside it takes its width. A table where one amount prints
/// as text prints every amount column of every row as text.
struct SheetTables {
    page: FormPageData,
    bands: Vec<BandTemplateData>,
    text_amount_cols: Vec<BTreeSet<usize>>,
}

impl SheetTables {
    fn matched<'a>(&'a self, index: usize, matched: &MatchedBand<'_>) -> MatchedBand<'a> {
        MatchedBand {
            page_index: matched.page_index,
            band: &self.bands[index],
            cell_map: matched.cell_map.clone(),
            first_printed_row_cell_ids: matched.first_printed_row_cell_ids.clone(),
            text_amount_cols: self.text_amount_cols[index].clone(),
        }
    }
}

fn sheet_tables(
    data: &SheetData,
    page: &FormPageData,
    plan: &ScheduleBandPlan<'_>,
    header_ranges: &[(f64, f64)],
    sched: &OverflowSchedule,
) -> SheetTables {
    let mut tables = SheetTables {
        page: page.clone(),
        bands: Vec::new(),
        text_amount_cols: Vec::new(),
    };
    for (matched, (header_top, _)) in plan.bands.iter().zip(header_ranges) {
        let mut band = matched.band.clone();
        for (unused, text) in unused_columns(page, matched, *header_top) {
            drop_column(&mut tables.page, &mut band, &unused, &text);
        }
        tables
            .text_amount_cols
            .push(amount_columns_as_text(data, page, matched, sched));
        tables.bands.push(band);
    }
    tables
}

/// The template cells of a table column that no field writes and that has no
/// heading or printed text, each with the text field beside it.
fn unused_columns(
    page: &FormPageData,
    matched: &MatchedBand<'_>,
    header_top: f64,
) -> Vec<(BandCellRefData, BandCellRefData)> {
    let band = matched.band;
    let Some(template) = band.rows.get(band.template_row as usize) else {
        return Vec::new();
    };
    let bottom = band.row_y.last().copied().unwrap_or(header_top);
    let cell = |id: &str| page.cells.iter().find(|cell| cell.id == id);
    let unwritten = |id: &str| {
        !matched.cell_map.contains_key(id)
            && cell(id).is_none_or(|cell| {
                cell.writer_key.is_empty() && cell.inputs.is_empty() && cell.comb_slots.is_empty()
            })
    };
    let text_field = |id: &str| {
        matched.cell_map.contains_key(id)
            && cell(id).is_some_and(|cell| !cell.inputs.is_empty() && cell.comb_slots.is_empty())
    };
    let mut out = Vec::new();
    for unused in &template.cells {
        if !unwritten(&unused.id) {
            continue;
        }
        let (left, right) = (unused.x, unused.x + unused.w);
        let inside = |x: f64| x >= left - SHARED_EDGE_PT && x < right - SHARED_EDGE_PT;
        let printed = band
            .rows
            .iter()
            .flat_map(|row| &row.texts)
            .any(|text| inside(text.x))
            || page.captions.iter().any(|caption| {
                inside(caption.x)
                    && caption.y >= header_top - 0.5
                    && caption.y < bottom
                    && !caption.text.trim().is_empty()
            });
        if printed {
            continue;
        }
        let beside = template.cells.iter().find(|text| {
            text_field(&text.id)
                && ((text.x + text.w - left).abs() <= SHARED_EDGE_PT
                    || (text.x - right).abs() <= SHARED_EDGE_PT)
        });
        if let Some(text) = beside {
            out.push((unused.clone(), text.clone()));
        }
    }
    out
}

/// Leave one unused column out of a table on every row and give its width to
/// the text field beside it, with the field's box in the form guide.
fn drop_column(
    page: &mut FormPageData,
    band: &mut BandTemplateData,
    unused: &BandCellRefData,
    text: &BandCellRefData,
) {
    let (left, right) = (unused.x, unused.x + unused.w);
    let shared_edge = if text.x < left { left } else { right };
    let within = |x: f64, w: f64| x >= left - SHARED_EDGE_PT && x + w <= right + SHARED_EDGE_PT;
    let widen = |x: &mut f64, w: &mut f64| {
        let end = (*x + *w).max(right);
        *x = x.min(left);
        *w = end - *x;
    };
    let mut dropped = BTreeSet::new();
    let mut widened = BTreeSet::new();
    for row in &mut band.rows {
        for cell in &row.cells {
            if cell.col == unused.col {
                dropped.insert(cell.id.clone());
            } else if cell.col == text.col {
                widened.insert(cell.id.clone());
            }
        }
        row.cells.retain(|cell| cell.col != unused.col);
        for cell in row.cells.iter_mut().filter(|cell| cell.col == text.col) {
            widen(&mut cell.x, &mut cell.w);
        }
        row.rules.retain(|rule| !within(rule.x, rule.w));
    }
    band.spanning
        .retain(|line| (line.rect.x + line.rect.w / 2.0 - shared_edge).abs() > SHARED_EDGE_PT);
    page.cells.retain(|cell| !dropped.contains(&cell.id));
    for cell in page
        .cells
        .iter_mut()
        .filter(|cell| widened.contains(&cell.id))
    {
        widen(&mut cell.x, &mut cell.w);
        if let Some(hit_box) = &mut cell.hit_box {
            widen(&mut hit_box.x, &mut hit_box.w);
        }
    }
}

/// Every amount column of a table when any amount of the schedule, on any of
/// its rows, prints as text; none otherwise.
fn amount_columns_as_text(
    data: &SheetData,
    page: &FormPageData,
    matched: &MatchedBand<'_>,
    sched: &OverflowSchedule,
) -> BTreeSet<usize> {
    let band = matched.band;
    let Some(template) = band.rows.get(band.template_row as usize) else {
        return BTreeSet::new();
    };
    let cell = |id: &str| page.cells.iter().find(|cell| cell.id == id);
    let values = |col: usize| {
        sched
            .rows
            .iter()
            .map(move |row| row.values.get(col).cloned().unwrap_or_default())
    };
    let peso_as_text = |value: &str, slots: usize| {
        !is_numeric_zero(value)
            && match peso_print(value, data.negative_style) {
                crate::fill::PesoPrint::Rect(_) => true,
                crate::fill::PesoPrint::Boxes(pesos) => pesos.chars().count() > slots,
            }
    };
    let cents_cells: BTreeMap<usize, &CellData> = template
        .cells
        .iter()
        .filter_map(|cell_ref| match matched.cell_map.get(&cell_ref.id) {
            Some(CellJoinKind::Money {
                col_idx,
                is_peso: false,
                ..
            }) => cell(&cell_ref.id).map(|cents| (*col_idx, cents)),
            _ => None,
        })
        .collect();
    let mut amount_cols = BTreeSet::new();
    let mut as_text = false;
    for cell_ref in &template.cells {
        let (Some(kind), Some(source)) = (matched.cell_map.get(&cell_ref.id), cell(&cell_ref.id))
        else {
            continue;
        };
        let slots = source.comb_slots.len();
        match kind {
            CellJoinKind::Text {
                col_idx,
                writer_key,
            } if slots > 0 => {
                if is_whole_peso_comb_key(writer_key) {
                    amount_cols.insert(*col_idx);
                    as_text |= values(*col_idx).any(|value| peso_as_text(&value, slots));
                } else if sched
                    .columns
                    .get(*col_idx)
                    .is_some_and(|column| column.is_amount)
                {
                    amount_cols.insert(*col_idx);
                    let amount_key = is_amount_comb_key(writer_key);
                    as_text |= values(*col_idx).any(|value| {
                        is_amount_comb_value(&value)
                            && (amount_key || is_formatted_money_amount(&value))
                            && (value.chars().count() > slots
                                || (amount_key && value.contains('.')))
                    });
                }
            }
            CellJoinKind::Peso { col_idx, .. } => {
                amount_cols.insert(*col_idx);
                as_text |= values(*col_idx).any(|value| peso_as_text(&value, slots));
            }
            CellJoinKind::Money {
                col_idx,
                is_peso: true,
                ..
            } => {
                amount_cols.insert(*col_idx);
                let cells =
                    money_continuation_cells(data, source, cents_cells.get(col_idx).copied(), None);
                as_text |= values(*col_idx).any(|value| {
                    !value.trim().is_empty()
                        && matches!(
                            money_join_print(
                                &value,
                                data.negative_style,
                                cells.peso_slot_count,
                                cells.cent_slot_count,
                            ),
                            MoneyJoinPrint::Rect(_)
                        )
                });
            }
            _ => {}
        }
    }
    if as_text {
        amount_cols
    } else {
        BTreeSet::new()
    }
}

fn render_band_schedule_strips(
    data: &SheetData,
    fields: &BTreeMap<String, String>,
    sched: &OverflowSchedule,
    schedule_index: usize,
    plan: &ScheduleBandPlan<'_>,
    events: &mut Vec<BandFitEvent>,
) -> Result<Vec<FlowStrip>, String> {
    let Some((_, page)) = form_pages(data)
        .into_iter()
        .find(|(index, _)| *index == plan.page_index)
    else {
        return Err(format!(
            "band continuation page {} missing for {}",
            plan.page_index + 1,
            data.slug
        ));
    };
    let first_band_y = plan.bands[0].band.row_y.first().copied().unwrap_or(160.0);
    let header_bottom_y = detect_page_header_bottom(page, first_band_y);
    let ranges = header_ranges(page, header_bottom_y, &plan.bands);
    let header_has_identity = copied_header_has_identity(page, header_bottom_y);
    let identity_height = if header_has_identity { 0.0 } else { 21.0 };
    let content_bottom_y = paper_containing_form_page(data, plan.page_index)
        .and_then(|paper| {
            crate::flow::strip_content_bottom_y(paper.content_bottom, page.width, page.height)
        })
        .unwrap_or(page.height - PAGE_BOTTOM_MARGIN_PT);
    let usable_height = content_bottom_y - (header_bottom_y + 6.0 + identity_height);
    let fixed_headers_height: f64 = ranges
        .iter()
        .map(|(top, bottom)| (bottom - top).max(0.0) + SECTION_GAP_PT)
        .sum();
    let total_join = find_schedule_total_join(data, sched, &plan.bands);
    let total_height = total_join
        .as_ref()
        .and_then(|total| {
            page.cells
                .iter()
                .find(|cell| cell.id == total.html_id)
                .map(|cell| cell.h + 6.0)
        })
        .unwrap_or(0.0);
    let pitches: Vec<f64> = plan
        .bands
        .iter()
        .map(|matched| continued_row_pitch(data, page, matched.band))
        .collect();
    let per_row_height: f64 = pitches.iter().sum();
    let max_rows_per_page = if per_row_height > 0.1 {
        ((usable_height - fixed_headers_height - total_height) / per_row_height)
            .floor()
            .max(1.0) as usize
    } else {
        15
    };

    let tables = sheet_tables(data, page, plan, &ranges, sched);

    let mut strips = Vec::new();
    let mut row_offset = 0usize;
    let mut continuation_page_index = 0usize;
    while row_offset < sched.rows.len() {
        let row_end = (row_offset + max_rows_per_page).min(sched.rows.len());
        let is_last_page = row_end == sched.rows.len();
        let rows = &sched.rows[row_offset..row_end];
        let transform = strip_transform(page.width, page.height);
        let mut strip = FlowStrip {
            kind: FlowStripKind::Band,
            id: format!("page-continuation-s{schedule_index}-p{continuation_page_index}"),
            placement: FlowPlacement::Page,
            width: page.width,
            height: page.height,
            transform,
            clip: writer_visible_clip_rect(transform),
            rules: Vec::new(),
            captions: Vec::new(),
            cells: Vec::new(),
        };
        copy_header(&mut strip, data, page, fields, header_bottom_y, events);
        let mut cursor_y = header_bottom_y + 4.0;
        if !header_has_identity {
            cursor_y = emit_identity_strip(&mut strip, data, fields, cursor_y);
        }
        let mut shared_boundary = None;
        for (band_index, ((matched, (header_top, header_bottom)), pitch)) in
            plan.bands.iter().zip(&ranges).zip(&pitches).enumerate()
        {
            let header_height = (header_bottom - header_top).max(0.0);
            let dy_header = cursor_y - header_top;
            let header_rules_from = strip.rules.len();
            for rule in &page.rules {
                match rule {
                    RuleData::Rect(rect) => {
                        if let Some(clipped) =
                            clip_rect(rect, *header_top, *header_bottom, dy_header)
                        {
                            strip.rules.push(clipped);
                        }
                    }
                    _ => {
                        let (_, y, _, h) = rule_bounds(rule);
                        if y + h > *header_top && y < *header_bottom {
                            strip.rules.push(shift_rule(rule, dy_header));
                        }
                    }
                }
            }
            // A header whose sides start at its top edge takes the line the
            // form draws along that edge, which belongs to the row above it
            // on the form's own page, so the copy does not stand open.
            let header_top_y = cursor_y;
            let copied = &strip.rules[header_rules_from..];
            let side_weight = copied
                .iter()
                .filter_map(|rule| {
                    let (_, y, w, h) = rule_bounds(rule);
                    (h > 3.0 && w <= 3.0 && (y - header_top_y).abs() <= 0.5).then_some(w)
                })
                .fold(None, |most: Option<f64>, w| {
                    Some(most.map_or(w, |m| m.max(w)))
                });
            let sides_start_at_top = side_weight.is_some();
            let top_drawn = copied.iter().any(|rule| {
                let (_, y, w, h) = rule_bounds(rule);
                h <= 3.0 && w > 50.0 && (y - header_top_y).abs() <= 1.0
            });
            if header_height > 0.5 && sides_start_at_top && !top_drawn {
                let edge_line = page
                    .rules
                    .iter()
                    .filter(|rule| {
                        let (_, y, w, h) = rule_bounds(rule);
                        h <= 3.0
                            && w > 50.0
                            && y + h >= *header_top - 1.5
                            && y + h <= *header_top + 0.5
                    })
                    .max_by(|a, b| rule_bounds(a).2.total_cmp(&rule_bounds(b).2));
                if let Some(line) = edge_line {
                    let (_, y, _, h) = rule_bounds(line);
                    // Its lower edge meets the header's top, as on the form,
                    // and it is as heavy as the sides it closes.
                    let mut closed = shift_rule(line, dy_header - (y + h - *header_top));
                    if let (RuleData::Rect(rect), Some(weight)) = (&mut closed, side_weight)
                        && rect.h < weight
                    {
                        rect.y -= weight - rect.h;
                        rect.h = weight;
                    }
                    strip.rules.push(closed);
                }
            }
            let header_texts: Vec<&TextData> = page
                .captions
                .iter()
                .filter(|text| text.y >= *header_top - 0.5 && text.y < *header_bottom - 0.5)
                .collect();
            let already_continued = header_texts.iter().any(|text| {
                let lower = text.text.to_ascii_lowercase();
                lower.contains("continuation") || lower.contains("continued")
            });
            let has_attach_note = header_texts
                .iter()
                .any(|text| is_additional_sheet_note(&text.text));
            // The rows sit under a drawn header only where the header's
            // rules reach down to them; a header standing clear above an
            // empty slice leaves the rows' top line to close the table.
            const HEADER_MEETS_ROWS_PT: f64 = 1.0;
            let header_above = header_height > 0.5
                && strip.rules[header_rules_from..].iter().any(|rule| {
                    let (_, y, _, h) = rule_bounds(rule);
                    y + h >= cursor_y + header_height - HEADER_MEETS_ROWS_PT
                });
            let sched_lower = sched.heading.to_ascii_lowercase();
            let mut marked_continued = already_continued;
            for text in header_texts {
                let mut copied = shift_text(text, dy_header);
                if !marked_continued && has_attach_note && is_additional_sheet_note(&text.text) {
                    copied.text = continued_note(&text.text);
                    marked_continued = true;
                } else if !marked_continued
                    && !has_attach_note
                    && !text.text.is_empty()
                    && (text.text.to_ascii_lowercase().contains(&sched_lower)
                        || (band_index == 0
                            && (text.text.starts_with("1.A") || text.text.starts_with("Schedule"))))
                {
                    copied.text = format!("{} (continued)", text.text);
                    marked_continued = true;
                }
                strip.captions.push(copied);
            }

            let band_top_y = cursor_y + header_height;
            // The line under the last row is left for the TOTAL row only
            // where that row is drawn with a top line of its own.
            let total_follows = is_last_page
                && band_index + 1 == plan.bands.len()
                && total_join
                    .as_ref()
                    .is_some_and(|total| total_top_line(page, total).is_some());
            shared_boundary = emit_band_rows(
                &mut strip,
                data,
                &tables.page,
                &tables.matched(band_index, matched),
                rows,
                band_top_y,
                *pitch,
                band_index,
                schedule_index,
                continuation_page_index,
                total_follows,
                header_above,
                events,
            )?;
            cursor_y = band_top_y + rows.len() as f64 * pitch + SECTION_GAP_PT;
        }
        if is_last_page && let Some(total) = &total_join {
            copy_total_strip(
                &mut strip,
                data,
                page,
                fields,
                total,
                cursor_y,
                shared_boundary,
                plan.page_index + 1,
                events,
            );
        }
        strips.push(strip);
        row_offset = row_end;
        continuation_page_index += 1;
    }
    align_schedule_amounts(data, &mut strips, events);
    Ok(strips)
}

/// Produce the complete continuation flow for one draft: cloned official-grid
/// band pages first, then one coherent set of plain pages for fallback
/// schedules and truncated entries, matching the HTML engine's ordering.
pub fn continuation_flow_strips(
    data: &SheetData,
    fields: &BTreeMap<String, String>,
    truncated_entries: &[crate::continuation::TruncatedEntry],
    width: f64,
    height: f64,
) -> Result<Vec<FlowStrip>, String> {
    let report = crate::continuation::detect_overflow(data, fields)?;
    continuation_flow_strips_for_report(data, fields, &report, truncated_entries, width, height)
}

/// Produce continuation flow pages for an overflow report the main fill has
/// already computed, so detection and preview warnings share one row decision.
pub fn continuation_flow_strips_for_report(
    data: &SheetData,
    fields: &BTreeMap<String, String>,
    report: &OverflowReport,
    truncated_entries: &[crate::continuation::TruncatedEntry],
    width: f64,
    height: f64,
) -> Result<Vec<FlowStrip>, String> {
    let band_output = build_band_continuation_strips(data, fields, report)?;
    let fallback_report = OverflowReport {
        schedules: band_output.fallback_schedules,
    };
    let mut strips = band_output.strips;
    let mut all_truncated_entries = truncated_entries.to_vec();
    all_truncated_entries.extend(band_output.truncated_entries);
    strips.extend(crate::continuation::plain_continuation_strips(
        data,
        fields,
        &fallback_report,
        &all_truncated_entries,
        width,
        height,
    )?);
    Ok(strips)
}

/// The header's note asking for more sheets ("attach additional sheet/s",
/// "use additional sheet/s, if necessary"). On a continuation sheet it reads
/// "(continued)" in the note's own place, so the heading keeps its width.
fn is_additional_sheet_note(text: &str) -> bool {
    let lower = text.to_ascii_lowercase();
    lower.contains("attach additional") || lower.contains("use additional")
}

/// The continuation sheet's form of a caption carrying the additional-sheet
/// note: the note becomes "(continued)" and any heading before it stays.
fn continued_note(text: &str) -> String {
    let lower = text.to_ascii_lowercase();
    let heading = lower
        .find("attach additional")
        .or_else(|| lower.find("use additional"))
        .and_then(|at| text[..at].rfind('('))
        .map_or("", |open| text[..open].trim_end());
    if heading.is_empty() {
        "(continued)".to_string()
    } else {
        format!("{heading} (continued)")
    }
}

fn printed_label_for_writer_key(data: &SheetData, writer_key: &str) -> Option<String> {
    let mut found = None;
    let mut consider = |key: &str, printed: Option<&String>| {
        if found.is_none() && key == writer_key {
            found = printed
                .filter(|printed| !printed.trim().is_empty())
                .map(|printed| crate::fill::format_printed_label(printed));
        }
    };
    for join in &data.writer_cells.joins {
        consider(&join.writer_key, join.printed.as_ref());
    }
    for join in &data.writer_cells.money_joins {
        consider(&join.writer_key, join.printed.as_ref());
    }
    for join in &data.writer_cells.peso_joins {
        consider(&join.writer_key, join.printed.as_ref());
    }
    for join in &data.writer_cells.date_joins {
        consider(&join.writer_key, join.printed.as_ref());
    }
    for join in &data.writer_cells.derived_joins {
        consider(&join.writer_key, join.printed.as_ref());
    }
    found
}

fn continuation_source_cell_id(cell_id: &str) -> Option<&str> {
    let rest = cell_id.strip_prefix("cont_s")?;
    let parts: Vec<&str> = rest.splitn(5, '_').collect();
    (parts.len() == 5).then_some(parts[4])
}

fn replace_row_number_in_label(label: &str, row_number: usize) -> String {
    let Some(pos) = label.find("row ") else {
        return label.to_string();
    };
    let after = &label[pos + 4..];
    let digits = after
        .bytes()
        .take_while(|byte| byte.is_ascii_digit())
        .count();
    if digits == 0 {
        return label.to_string();
    }
    format!("{}row {row_number}{}", &label[..pos], &after[digits..])
}

fn band_fit_entries(
    data: &SheetData,
    strips: &[FlowStrip],
    events: Vec<BandFitEvent>,
) -> Vec<crate::continuation::TruncatedEntry> {
    let official_pages: usize = data.papers.iter().map(|paper| paper.pages.len()).sum();
    let printed_labels = crate::fill::printed_label_map(data);
    let mut entries = Vec::new();
    for (strip_index, strip) in strips.iter().enumerate() {
        for cell in &strip.cells {
            let Some(event) = events.iter().find(|event| event.cell_id == cell.cell.id) else {
                continue;
            };
            let source_label = continuation_source_cell_id(&event.cell_id)
                .and_then(|source_id| printed_labels.get(source_id))
                .map(|printed| crate::fill::format_printed_label(printed))
                .map(|label| {
                    event
                        .row_number
                        .map(|row_number| replace_row_number_in_label(&label, row_number))
                        .unwrap_or(label)
                });
            let label = source_label
                .or_else(|| printed_label_for_writer_key(data, &event.writer_key))
                .or_else(|| crate::fill::nearest_printed_caption(&strip.captions, &cell.cell))
                .unwrap_or_else(|| "Form entry".to_string());
            entries.push(crate::continuation::TruncatedEntry {
                writer_key: event.writer_key.clone(),
                page_number: official_pages + strip_index + 1,
                label,
                original_text: event.original_text.clone(),
                rendered_text: event.rendered_text.clone(),
                kind: event.kind,
                font_size_pt: event.font_size_pt,
            });
        }
    }
    entries
}

/// Build official-grid continuation strips for every schedule whose columns
/// are covered by committed band metadata.
pub fn build_band_continuation_strips(
    data: &SheetData,
    fields: &BTreeMap<String, String>,
    report: &OverflowReport,
) -> Result<BandContinuationOutput, String> {
    let mut strips = Vec::new();
    let mut fallback_schedules = Vec::new();
    let mut fit_events = Vec::new();
    if report.is_empty() {
        return Ok(BandContinuationOutput {
            strips,
            fallback_schedules,
            truncated_entries: Vec::new(),
        });
    }
    for (schedule_index, sched) in report.schedules.iter().enumerate() {
        if let Some(plan) = match_schedule_to_bands(data, sched) {
            strips.extend(render_band_schedule_strips(
                data,
                fields,
                sched,
                schedule_index,
                &plan,
                &mut fit_events,
            )?);
        } else {
            fallback_schedules.push(sched.clone());
        }
    }
    let row_number_by_key: BTreeMap<&str, usize> = report
        .schedules
        .iter()
        .flat_map(|schedule| {
            schedule.rows.iter().flat_map(|row| {
                row.keys
                    .iter()
                    .map(move |key| (key.as_str(), row.row_number))
            })
        })
        .collect();
    for event in &mut fit_events {
        event.row_number = row_number_by_key.get(event.writer_key.as_str()).copied();
    }
    let truncated_entries = band_fit_entries(data, &strips, fit_events);
    Ok(BandContinuationOutput {
        strips,
        fallback_schedules,
        truncated_entries,
    })
}

#[cfg(test)]
mod continued_row_height_tests {
    use super::{continued_row_pitch, form_pages};

    /// Every band of the 44 forms: a continued row is at least as tall as the
    /// form's row it is cloned from and as the band's own pitch; the bands
    /// the ink floor makes taller than that are the tightest tables, on page
    /// 2 of 1801, 2550M, 2550Q and 2552 (height in points of the form's
    /// frame, before and after).
    #[test]
    fn the_ink_floor_makes_only_the_tightest_tables_taller_than_the_forms_row() {
        let mut bands = 0_usize;
        let mut taller = Vec::new();
        for slug in crate::embedded_slugs() {
            let sheet = crate::embedded_sheet(slug).expect("embedded sheet");
            for (_, page) in form_pages(&sheet) {
                for band in &page.bands {
                    bands += 1;
                    let template = band.template_row as usize;
                    let own = band
                        .row_y
                        .get(template + 1)
                        .map_or(band.row_pitch, |bottom| bottom - band.row_y[template])
                        .max(band.row_pitch);
                    let pitch = continued_row_pitch(&sheet, page, band);
                    assert!(
                        pitch > own - 0.005,
                        "{slug} {}: {pitch} under {own}",
                        band.id
                    );
                    if pitch > own + 0.005 {
                        taller.push(format!("{slug} {} {own:.2} -> {pitch:.2}", band.id));
                    }
                }
            }
        }
        assert_eq!(bands, 76);
        assert_eq!(
            taller,
            [
                "1801-2018 p2g0 8.88 -> 9.64",
                "1801-2018 p2g1 8.88 -> 9.64",
                "1801-2018 p2g2 8.76 -> 9.58",
                "1801-2018 p2g3 8.76 -> 9.58",
                "1801-2018 p2g4 8.76 -> 9.58",
                "1801-2018 p2g5 8.88 -> 9.64",
                "1801-2018 p2g6 9.12 -> 10.00",
                "2550m-2007 p2g0 10.08 -> 10.81",
                "2550m-2007 p2g1 10.08 -> 10.81",
                "2550m-2007 p2g2 10.08 -> 10.81",
                "2550m-2007 p2g3 10.08 -> 10.81",
                "2550m-2007 p2g4 10.08 -> 10.81",
                "2550m-2007 p2g5 10.08 -> 10.81",
                "2550m-2007 p2g6 10.08 -> 10.81",
                "2550q-2024 p2g0 8.50 -> 9.68",
                "2550q-2024 p2g1 9.21 -> 10.04",
                "2550q-2024 p2g2 8.50 -> 9.68",
                "2552-2018 p2g0 10.80 -> 11.15",
                "2552-2018 p2g1 10.80 -> 11.15",
                "2552-2018 p2g2 10.80 -> 11.15",
                "2552-2018 p2g4 10.80 -> 11.15",
                "2552-2018 p2g5 10.80 -> 11.15",
                "2552-2018 p2g6 10.80 -> 11.15",
            ]
        );
    }
}

#[cfg(test)]
mod continued_heading_tests {
    use crate::metrics::Face;
    use crate::{TextAlign, TextData};

    /// The extent of a caption along its line from the regular-weight
    /// advances: no wider than the printed text, so an overlap found here
    /// is one the print shows.
    fn extent(text: &TextData) -> (f64, f64) {
        let width = Face::of_name(&text.face).ems(text.text.trim_end()) * text.size;
        let start = match text.align {
            TextAlign::Center => text.x + (text.w - width) / 2.0,
            TextAlign::Right => text.x + text.w - width,
            _ => text.x,
        };
        (start, start + width)
    }

    #[test]
    fn the_additional_sheet_note_becomes_continued_and_its_heading_stays() {
        use super::continued_note;
        assert_eq!(
            continued_note(
                "VAT Withheld on Sales to Government (Attach additional sheets, if necessary)"
            ),
            "VAT Withheld on Sales to Government (continued)"
        );
        assert_eq!(
            continued_note("(use additional sheet/s, if necessary)"),
            "(continued)"
        );
        assert_eq!(
            continued_note("Attach additional sheet/s, if necessary) "),
            "(continued)"
        );
    }

    #[test]
    fn a_continued_heading_never_runs_into_a_caption_on_its_line() {
        let mut headings = 0usize;
        let mut hits = Vec::new();
        let mut continued_2000 = 0usize;
        for sample in bir_sheet_test_fixtures::print_map_samples() {
            let sheet = crate::embedded_sheet(sample.slug).expect("embedded sheet");
            let filled = crate::fill_sheet(&sheet, &sample.fields).expect("filled sheet");
            for strip in filled.papers.iter().flat_map(|paper| &paper.strips) {
                for heading in strip
                    .captions
                    .iter()
                    .filter(|caption| caption.text.contains("(continued)"))
                {
                    headings += 1;
                    if sample.sample == "2000-062025" {
                        continued_2000 += 1;
                    }
                    let (start, end) = extent(heading);
                    let hit = strip.captions.iter().find(|other| {
                        if std::ptr::eq(*other, heading)
                            || other.text.trim().is_empty()
                            || (other.y - heading.y).abs() >= 2.0
                        {
                            return false;
                        }
                        let (other_start, other_end) = extent(other);
                        other_start < end - 0.5 && other_end > start + 0.5
                    });
                    if let Some(other) = hit {
                        hits.push(format!(
                            "{} {}: {:?} at {:.1},{:.1} w{:.1} {:?} runs into {:?} at {:.1},{:.1} w{:.1} {:?}",
                            sample.sample, strip.id, heading.text, heading.x, heading.y, heading.w, heading.align,
                            other.text, other.x, other.y, other.w, other.align
                        ));
                    }
                }
            }
        }
        assert!(headings > 0, "the samples continue some headings");
        assert!(
            continued_2000 > 0,
            "the 2000 sample continues its schedule headings beside their notes"
        );
        assert!(
            hits.is_empty(),
            "{} continued headings collide:\n{}",
            hits.len(),
            hits.join("\n")
        );
    }
}
