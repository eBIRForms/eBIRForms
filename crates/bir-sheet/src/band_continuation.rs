//! Official-grid band continuation pages produced from committed sheet data.
//!
//! The HTML engine cloned DOM nodes and then filled them through a second HTML
//! pass. This port uses the committed page, band, cell, caption and writer
//! geometry directly and emits filled flow strips in one pass.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use crate::bands::{BandRectData, BandTemplateData, BandTextRole};
use crate::continuation::{OverflowReport, OverflowSchedule, parse_schedule_row_and_column_pub};
use crate::metrics::{
    Face, TextMeasure, floor_size, is_breakable_whitespace, trim_wrap_end, trim_wrap_start,
};
use crate::model::*;
use crate::ops::{PAPER_WIDTH_PT, fit_scale, fit_transform, writer_visible_clip_rect};

const PAGE_BOTTOM_MARGIN_PT: f64 = 36.0;
const PLAIN_TEXT_MIN_PT: f64 = 7.5;
const PLAIN_TWO_LINE_HEIGHT_FACTOR: f64 = 2.08;
const FIT_EPSILON_PT: f64 = 0.02;
const PRINT_FONT_FLOOR_SLUGS: [&str; 8] = [
    "1601c-2018",
    "1602q-2019",
    "1603q-2018",
    "1604f-2018",
    "1801-2018",
    "2200a-2020",
    "2550m-2007",
    "2550q-2024",
];

const SECTION_GAP_PT: f64 = 10.0;

/// Output of band continuation production. Schedules whose columns cannot all
/// be matched to committed bands remain for the plain continuation renderer.
#[derive(Debug, Clone)]
pub struct BandContinuationOutput {
    pub strips: Vec<FlowStrip>,
    pub fallback_schedules: Vec<OverflowSchedule>,
    /// Fit-time entries emitted while filling these band pages. They are a
    /// producer alongside the base fill's entries, never reverse-inferred
    /// from rendered output.
    pub truncated_entries: Vec<crate::continuation::TruncatedEntry>,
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
        cent_shares_peso_comb: bool,
        point_slot: bool,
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

struct MoneyPesoPart {
    cell: CellData,
    value: String,
    cent_shares_peso_comb: bool,
    point_slot: bool,
}

type MoneyPartsByCol = BTreeMap<usize, (Option<MoneyPesoPart>, Option<CellData>)>;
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
}

struct ScheduleBandPlan<'a> {
    page_index: usize,
    bands: Vec<MatchedBand<'a>>,
}

#[derive(Debug, Clone)]
struct TotalJoinInfo {
    writer_key: String,
    printed: String,
    html_id: String,
    cents_html_id: Option<String>,
    cent_shares_peso_comb: bool,
    point_slot: bool,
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
                    cent_shares_peso_comb: cells.cent_html_id.is_none(),
                    point_slot: cells.point_slot,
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
                        cent_shares_peso_comb: false,
                        point_slot: false,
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

fn paper_containing_form_page(data: &SheetData, page_index: usize) -> Option<&SheetPaperData> {
    let mut index = 0usize;
    for paper in &data.papers {
        if page_index < index + paper.pages.len() {
            return Some(paper);
        }
        index += paper.pages.len();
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

fn key_namespace(key: &str) -> Option<&str> {
    let first = key.find(':')?;
    let second = key[first + 1..].find(':').map(|at| first + 1 + at)?;
    Some(&key[..=second])
}

fn find_schedule_total_join(data: &SheetData, sched: &OverflowSchedule) -> Option<TotalJoinInfo> {
    let namespaces: BTreeSet<&str> = sched
        .rows
        .iter()
        .flat_map(|row| row.keys.iter())
        .filter_map(|key| key_namespace(key))
        .collect();
    let sched_lower = sched.heading.to_ascii_lowercase();
    let mut best_same_ns = None;
    let mut best_mentions = None;

    let mut consider = |writer_key: &str,
                        printed: Option<&str>,
                        html_id: Option<&str>,
                        cents_html_id: Option<&str>,
                        cent_shares_peso_comb: bool,
                        point_slot: bool,
                        is_money: bool,
                        is_peso: bool| {
        let printed = printed.unwrap_or("");
        let key_lower = writer_key.to_ascii_lowercase();
        let printed_lower = printed.to_ascii_lowercase();
        let is_total = (key_lower.contains("total") || key_lower.contains("tot"))
            && !key_lower.contains("subtot")
            && printed_lower.contains("total")
            && !printed_lower.contains("sub-total");
        if !is_total {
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
            printed: printed.to_string(),
            html_id: html_id.to_string(),
            cents_html_id: cents_html_id.map(str::to_string),
            cent_shares_peso_comb,
            point_slot,
            is_money,
            is_peso,
        };
        if same_ns && (mentions_sched || best_same_ns.is_none()) {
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
                cells.cent_html_id.is_none(),
                cells.point_slot,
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
            false,
            false,
            true,
        );
    }
    best_same_ns.or(best_mentions)
}

fn push_total_fit_entry(
    truncated_entries: &mut Vec<crate::continuation::TruncatedEntry>,
    total: &TotalJoinInfo,
    official_page_number: usize,
    outcome: &CellFitOutcome,
    original_text: &str,
    rendered_text: &str,
) {
    if original_text.is_empty() {
        return;
    }
    let label = if total.printed.trim().is_empty() {
        "Schedule total".to_string()
    } else {
        total.printed.clone()
    };
    truncated_entries.push(crate::continuation::TruncatedEntry {
        writer_key: total.writer_key.clone(),
        page_number: official_page_number,
        label,
        original_text: original_text.to_string(),
        rendered_text: rendered_text.to_string(),
        kind: outcome.kind,
        font_size_pt: outcome.font_size_pt,
    });
}

struct TotalStripContext<'a> {
    data: &'a SheetData,
    page: &'a FormPageData,
    fields: &'a BTreeMap<String, String>,
    total: &'a TotalJoinInfo,
    cursor_y: f64,
    official_page_number: usize,
}

fn copy_total_strip(
    strip: &mut FlowStrip,
    context: TotalStripContext<'_>,
    truncated_entries: &mut Vec<crate::continuation::TruncatedEntry>,
) {
    let data = context.data;
    let page = context.page;
    let fields = context.fields;
    let total = context.total;
    let cursor_y = context.cursor_y;
    let official_page_number = context.official_page_number;
    let Some(total_cell) = page.cells.iter().find(|cell| cell.id == total.html_id) else {
        return;
    };
    let top = total_cell.y - 1.0;
    let bottom = total_cell.y + total_cell.h + 1.0;
    let total_y = cursor_y - SECTION_GAP_PT;
    let dy = total_y - top;
    for rule in &page.rules {
        match rule {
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

    let value = fields.get(&total.writer_key).cloned().unwrap_or_default();
    let cloned_total = clone_cell(
        total_cell,
        format!("{}-total-{}", strip.id, total.html_id),
        dy,
    );
    if total.is_money {
        let cents_cell = total
            .cents_html_id
            .as_deref()
            .and_then(|cents_id| page.cells.iter().find(|cell| cell.id == cents_id))
            .map(|cell| {
                clone_cell(
                    cell,
                    format!(
                        "{}-total-{}",
                        strip.id,
                        total.cents_html_id.as_deref().unwrap_or_default()
                    ),
                    dy,
                )
            });
        let (render_peso_cell, render_cents_cell) = money_render_cells(
            &cloned_total,
            cents_cell.as_ref(),
            total.cent_shares_peso_comb,
            total.point_slot,
        );
        let peso_slot_count = render_peso_cell.comb_slots.len();
        let cent_slot_count = render_cents_cell
            .as_ref()
            .map_or(0, |cell| cell.comb_slots.len());
        match money_join_print(
            &value,
            data.negative_style,
            peso_slot_count,
            cent_slot_count,
        ) {
            MoneyJoinPrint::Split { peso, cents } => {
                let peso_fitted = filled_cell_formatted_with_fit(
                    data,
                    render_peso_cell,
                    &peso,
                    true,
                    false,
                    false,
                    false,
                );
                let cents_fitted = render_cents_cell.map(|render_cents_cell| {
                    filled_cell_formatted_with_fit(
                        data,
                        render_cents_cell,
                        &cents,
                        true,
                        false,
                        false,
                        false,
                    )
                });
                let fit_outcome = [
                    peso_fitted.1.as_ref(),
                    cents_fitted
                        .as_ref()
                        .and_then(|(_, outcome)| outcome.as_ref()),
                ]
                .into_iter()
                .flatten()
                .min_by(|a, b| {
                    a.font_size_pt
                        .partial_cmp(&b.font_size_pt)
                        .unwrap_or(std::cmp::Ordering::Equal)
                });
                if let Some(outcome) = fit_outcome {
                    push_total_fit_entry(
                        truncated_entries,
                        total,
                        official_page_number,
                        outcome,
                        &value,
                        &value,
                    );
                }
                strip.cells.push(peso_fitted.0);
                if let Some((cents_cell, _)) = cents_fitted {
                    strip.cells.push(cents_cell);
                }
            }
            MoneyJoinPrint::Rect(text) => {
                let fitted =
                    filled_money_rect_with_fit(data, &cloned_total, cents_cell.as_ref(), &text);
                if let Some(outcome) = fitted.1.as_ref() {
                    push_total_fit_entry(
                        truncated_entries,
                        total,
                        official_page_number,
                        outcome,
                        &value,
                        &value,
                    );
                }
                strip.cells.push(fitted.0);
            }
        }
    } else if total.is_peso {
        match peso_print_for_cell(&value, data.negative_style, &cloned_total) {
            PesoPrint::Boxes(print) => {
                let fitted = filled_cell_formatted_with_fit(
                    data,
                    cloned_total,
                    &print,
                    true,
                    false,
                    false,
                    false,
                );
                if let Some(outcome) = fitted.1.as_ref() {
                    push_total_fit_entry(
                        truncated_entries,
                        total,
                        official_page_number,
                        outcome,
                        &value,
                        &value,
                    );
                }
                strip.cells.push(fitted.0);
            }
            PesoPrint::Rect(text) => {
                let fitted = filled_money_rect_with_fit(data, &cloned_total, None, &text);
                if let Some(outcome) = fitted.1.as_ref() {
                    push_total_fit_entry(
                        truncated_entries,
                        total,
                        official_page_number,
                        outcome,
                        &value,
                        &value,
                    );
                }
                strip.cells.push(fitted.0);
            }
        }
    } else {
        let fitted =
            filled_cell_formatted_with_fit(data, cloned_total, &value, false, false, false, false);
        if let Some(outcome) = fitted.1.as_ref() {
            push_total_fit_entry(
                truncated_entries,
                total,
                official_page_number,
                outcome,
                &outcome.original_text,
                &outcome.rendered_text,
            );
        }
        strip.cells.push(fitted.0);
    }
}

fn strip_transform(width: f64, height: f64) -> [f64; 6] {
    let scale = fit_scale(width, height).expect("positive continuation strip geometry");
    let left = ((PAPER_WIDTH_PT - width * scale) / 2.0).max(0.0);
    fit_transform(width, height, left, 10.0).expect("positive continuation strip geometry")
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

fn clip_rect(rect: &RectRule, top: f64, bottom: f64, dy: f64) -> Option<RuleData> {
    let rect_bottom = rect.y + rect.h;
    if rect_bottom <= top + 0.2 || rect.y >= bottom - 0.2 {
        return None;
    }
    let y0 = rect.y.max(top);
    let y1 = rect_bottom.min(bottom);
    if y1 - y0 <= 0.05 {
        return None;
    }
    let mut clipped = rect.clone();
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

fn input_text_data(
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
        id: format!("{}-run", input.id),
        text: value.into(),
        x,
        y,
        w,
        h,
        face: style.face.clone(),
        size: style.size,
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

#[derive(Clone)]
struct PlainTextFit {
    text: String,
    font_size_pt: f64,
    two_lines: bool,
    truncated: bool,
}

impl fmt::Debug for PlainTextFit {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("PlainTextFit")
            .field("text", &crate::model::RedactedText(&self.text))
            .field("font_size_pt", &self.font_size_pt)
            .field("two_lines", &self.two_lines)
            .finish()
    }
}

struct CellFitOutcome {
    original_text: String,
    rendered_text: String,
    kind: crate::continuation::TruncationKind,
    font_size_pt: f64,
}

impl fmt::Debug for CellFitOutcome {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("CellFitOutcome")
            .field(
                "original_text",
                &crate::model::RedactedText(&self.original_text),
            )
            .field(
                "rendered_text",
                &crate::model::RedactedText(&self.rendered_text),
            )
            .field("kind", &self.kind)
            .field("font_size_pt", &self.font_size_pt)
            .finish()
    }
}

fn word_spacing_for_slug(slug: &str) -> f64 {
    match slug {
        "0605-1999" => -0.1071,
        "0619f-2018" => -0.0351,
        "1600-pt-2018" => 0.2778,
        "1600wp-2010" => 0.0546,
        "1604c-2018" => -0.1757,
        "1604e-2018" => 0.1518,
        "1604f-2018" => 0.3238,
        "1700-2018" => -0.0217,
        "1701-2018" => 0.0066,
        "1701a-2018" => -0.0217,
        "1701q-2018" => -0.0287,
        "1702ex-2018" | "1702rt-2018c" => -0.0544,
        "1702mx-2018c" => -0.0095,
        "1702q-2018" => 0.0051,
        "1707-2018" | "1707a-2021" => -0.0259,
        "1800-2018" => 0.0094,
        "2200p-2020" => 0.0235,
        "2307-2018" => 0.0507,
        "2550m-2007" => -0.0025,
        "2550q-2024" => 0.0094,
        "2552-2018" => -0.0257,
        _ => 0.0,
    }
}

fn print_floor_for_sheet(data: &SheetData) -> f64 {
    if !PRINT_FONT_FLOOR_SLUGS.contains(&data.slug.as_str()) {
        return PLAIN_TEXT_MIN_PT;
    }
    const A4_W: f64 = 595.28;
    const A4_H: f64 = 841.89;
    const SAFETY: f64 = 10.0;
    let Some(page) = data.papers.first().and_then(|paper| paper.pages.first()) else {
        return PLAIN_TEXT_MIN_PT;
    };
    let scale = ((A4_W - 2.0 * SAFETY) / page.width)
        .min((A4_H - 2.0 * SAFETY) / page.height)
        .min(1.0);
    if scale >= 1.0 || scale <= 0.0 {
        PLAIN_TEXT_MIN_PT
    } else {
        (((PLAIN_TEXT_MIN_PT / scale) + 0.000001) * 20.0).ceil() / 20.0
    }
}

fn default_input_size(data: &SheetData, input: &InputData) -> f64 {
    if PRINT_FONT_FLOOR_SLUGS.contains(&data.slug.as_str()) {
        input.style.size.max(print_floor_for_sheet(data))
    } else {
        input.style.size
    }
}

fn fit_plain_text_for_input(
    data: &SheetData,
    width: f64,
    height: f64,
    input: &InputData,
    text: &str,
    allow_wrap: bool,
    amount: bool,
) -> Option<PlainTextFit> {
    let measure = TextMeasure {
        face: Face::of_name(&input.style.face),
        word_spacing_pt: word_spacing_for_slug(&data.slug),
        letter_spacing_pt: input.style.letter_spacing,
    };
    let default_size = default_input_size(data, input);
    let room = width - input.inset[1] - input.inset[3];
    if measure.width(text, default_size) <= room + FIT_EPSILON_PT {
        return None;
    }
    let shrunk = shrunk_room(room);
    if amount {
        return Some(PlainTextFit {
            text: text.to_string(),
            font_size_pt: measure.fit(shrunk, text, default_size),
            two_lines: false,
            truncated: false,
        });
    }
    let min_pt = a4_min_text_pt_for_sheet(data).min(default_size.max(PLAIN_TEXT_MIN_PT));
    let start_size = default_size.max(min_pt);
    let default_inner_height = (height - input.inset[0] - input.inset[2]).max(0.0);
    let needed_two_line = min_pt * PLAIN_TWO_LINE_HEIGHT_FACTOR;
    let inner_height = if default_inner_height >= needed_two_line {
        default_inner_height
    } else if height - 0.80 >= needed_two_line {
        height - 0.80
    } else if height - 0.20 >= needed_two_line {
        height - 0.20
    } else {
        default_inner_height
    };
    if allow_wrap && inner_height >= needed_two_line {
        let top_two_line =
            floor_size((inner_height / PLAIN_TWO_LINE_HEIGHT_FACTOR).min(start_size)).max(min_pt);
        if let Some((l1, l2, sz)) = fit_two_lines(&measure, shrunk, text, top_two_line, min_pt) {
            return Some(PlainTextFit {
                text: format!("{l1}\n{l2}"),
                font_size_pt: sz,
                two_lines: true,
                truncated: false,
            });
        }
        if let Some((l1, l2)) =
            wrap_and_truncate_two_lines_mode(&measure, shrunk, text, min_pt, true)
        {
            return Some(PlainTextFit {
                text: format!("{l1}\n{l2}"),
                font_size_pt: min_pt,
                two_lines: true,
                truncated: true,
            });
        }
    }
    let single_size = measure.fit(shrunk, text, start_size);
    if single_size >= min_pt {
        return Some(PlainTextFit {
            text: text.to_string(),
            font_size_pt: single_size,
            two_lines: false,
            truncated: false,
        });
    }
    if let Some(truncated) = truncate_with_ellipsis_mode(&measure, shrunk, text, min_pt, true) {
        return Some(PlainTextFit {
            text: truncated,
            font_size_pt: min_pt,
            two_lines: false,
            truncated: true,
        });
    }
    Some(PlainTextFit {
        text: "...".to_string(),
        font_size_pt: min_pt,
        two_lines: false,
        truncated: true,
    })
}

fn a4_min_text_pt_for_sheet(data: &SheetData) -> f64 {
    const A4_W: f64 = 595.28;
    const A4_H: f64 = 841.89;
    const SAFETY: f64 = 10.0;
    let Some(page) = data.papers.first().and_then(|paper| paper.pages.first()) else {
        return PLAIN_TEXT_MIN_PT;
    };
    let scale = ((A4_W - 2.0 * SAFETY) / page.width)
        .min((A4_H - 2.0 * SAFETY) / page.height)
        .min(1.0);
    if scale >= 1.0 || scale <= 0.0 {
        PLAIN_TEXT_MIN_PT
    } else {
        (((PLAIN_TEXT_MIN_PT / scale) + 0.000001) * 20.0).ceil() / 20.0
    }
}

fn shrunk_room(room: f64) -> f64 {
    (room - 1.0).max(room.min(1.0))
}

fn fit_two_lines(
    measure: &TextMeasure,
    room: f64,
    text: &str,
    max_size: f64,
    min_size: f64,
) -> Option<(String, String, f64)> {
    // Floor the minimum on the same 0.01 pt grid as fit() so the comparison is like for like for every caller.
    let min_size = floor_size(min_size);
    let mut best: Option<(String, String, f64, usize)> = None;
    let mut consider = |l1: &str, l2: &str| {
        if l1.is_empty() || l2.is_empty() {
            return;
        }
        let s1 = measure.fit(room, l1, max_size);
        let s2 = measure.fit(room, l2, max_size);
        let sz = s1.min(s2);
        if sz < min_size {
            return;
        }
        let l1_chars = l1.chars().count();
        let better = match &best {
            None => true,
            Some((_, _, best_sz, best_l1)) => {
                sz > *best_sz + 1e-6 || ((sz - *best_sz).abs() <= 1e-6 && l1_chars > *best_l1)
            }
        };
        if better {
            best = Some((l1.to_string(), l2.to_string(), sz, l1_chars));
        }
    };

    let mut had_space = false;
    for (idx, ch) in text.char_indices() {
        if is_breakable_whitespace(ch) {
            had_space = true;
            let l1 = trim_wrap_end(&text[..idx]);
            let l2 = trim_wrap_start(&text[idx + ch.len_utf8()..]);
            consider(l1, l2);
        }
    }
    if !had_space {
        for (idx, _) in text.char_indices().skip(1) {
            if text[..idx].ends_with('\u{a0}') || text[idx..].starts_with('\u{a0}') {
                continue;
            }
            consider(&text[..idx], &text[idx..]);
        }
    }
    best.map(|(l1, l2, sz, _)| (l1, l2, sz))
}

fn wrap_and_truncate_two_lines_mode(
    measure: &TextMeasure,
    room: f64,
    text: &str,
    size: f64,
    whole_words: bool,
) -> Option<(String, String)> {
    let mut last_fit_char = 0;
    let mut last_fit_space = None;
    for (idx, ch) in text.char_indices() {
        let end = idx + ch.len_utf8();
        let slice = trim_wrap_end(&text[..end]);
        if !slice.is_empty() && measure.width(slice, size) <= room {
            last_fit_char = end;
            if is_breakable_whitespace(ch) {
                last_fit_space = Some(idx);
            }
        } else if !ch.is_whitespace() {
            break;
        }
    }
    let split_at = match last_fit_space.filter(|&pos| !trim_wrap_end(&text[..pos]).is_empty()) {
        Some(pos) => pos,
        None if whole_words => return None,
        None => last_fit_char,
    };
    if split_at == 0 || split_at >= text.len() {
        return None;
    }
    let l1 = trim_wrap_end(&text[..split_at]).to_string();
    let rest = trim_wrap_start(&text[split_at..]);
    if l1.is_empty() || rest.is_empty() {
        return None;
    }
    let l2 = truncate_with_ellipsis_mode(measure, room, rest, size, whole_words)?;
    Some((l1, l2))
}

fn truncate_with_ellipsis_mode(
    measure: &TextMeasure,
    room: f64,
    text: &str,
    size: f64,
    whole_words: bool,
) -> Option<String> {
    if measure.width("...", size) > room {
        return None;
    }
    let mut best_end = 0;
    for (idx, ch) in text.char_indices() {
        let end = idx + ch.len_utf8();
        let candidate = format!("{}...", trim_wrap_end(&text[..end]));
        if measure.width(&candidate, size) <= room {
            best_end = end;
        } else {
            break;
        }
    }
    let prefix = trim_wrap_end(&text[..best_end]);
    // A Rule 6 band ends on a whole word: a fragment cut mid-word prints as
    // if it were a word of its own. Back off to the last word boundary the
    // fit reached. A single word longer than the room still cuts at the
    // character: there is no whole word to keep.
    if whole_words && best_end < text.len() {
        let at_word_end = text[best_end..].starts_with(is_breakable_whitespace)
            || text[..best_end].ends_with(is_breakable_whitespace);
        if !at_word_end && let Some(space) = prefix.rfind(is_breakable_whitespace) {
            let word_end = trim_wrap_end(&prefix[..space]);
            if !word_end.is_empty() {
                return Some(format!("{word_end}..."));
            }
        }
    }
    Some(format!("{prefix}..."))
}

fn is_rate_cell(writer_key: &str, caption: Option<&str>) -> bool {
    if writer_key.starts_with("derived:") {
        return false;
    }
    let Some(caption) = caption else {
        return false;
    };
    let kl = writer_key.to_ascii_lowercase();
    let pl = caption.to_ascii_lowercase();
    if [
        "export", "taxable", "due", "stock", "payment", "excise", "vat", "amount", "income",
    ]
    .iter()
    .any(|bad| kl.contains(bad))
    {
        return false;
    }
    if [
        "amount",
        "income",
        "tax due",
        "payment",
        "export",
        "taxable",
        "stock",
        "(whole)",
        "(tenths)",
        "(decimals)",
    ]
    .iter()
    .any(|bad| pl.contains(bad))
    {
        return false;
    }
    pl.contains("tax rate")
        || pl.contains("schedule 2 rate")
        || pl.contains("schedule 3 rate")
        || pl.ends_with(" rate")
}

fn is_percentage_rate_cell(writer_key: &str, caption: Option<&str>) -> bool {
    if writer_key.starts_with("frm2200") || writer_key.starts_with("frm2000") {
        return false;
    }
    is_rate_cell(writer_key, caption)
}

fn is_identifier_cell(writer_key: &str, caption: Option<&str>) -> bool {
    let key = writer_key.split("__cont_").next().unwrap_or(writer_key);
    let last = key.rsplit(':').next().unwrap_or(key);
    let lower = last.to_ascii_lowercase();
    // A description (`txtATCDesc`, `tp_atc_description`), a TIN-and-name
    // header, or a check box or radio button (`chkTIN`, `rdoPg1I5Atc`,
    // `optATC_1`, `rbATC_1`), which holds a tick, not an identifier.
    let control = ["chk", "rdo", "opt", "rb"].iter().any(|prefix| {
        last.strip_prefix(prefix)
            .and_then(|rest| rest.bytes().next())
            .is_some_and(|b| b.is_ascii_uppercase() || b.is_ascii_digit() || b == b'_')
    });
    if lower.contains("desc") || lower.contains("page_header") || control {
        return false;
    }
    if lower.contains("branch") {
        return true;
    }
    let bytes = last.as_bytes();
    // `TIN` or `ATC` in capitals as a word of its own: after the start, a
    // non-capital, or a one-letter capital prefix (`I18STIN1`, the
    // spouse's TIN), never inside a longer capital run (`ACCOUNTING`); and
    // before the end, a digit, `_`, `of` (`TINofSignatory`), `Code`/`Cd`
    // (`drpATCCode1`, `txtAtcCd1`), or one capital letter that starts no
    // word (`txtTINE1`, `txtTINC1`, `drpPg1I5ATCR1`), never a word of its
    // own (`TINStatus`).
    let capitals = |needle: &str| {
        last.match_indices(needle).any(|(at, _)| {
            let upper = |i: usize| bytes.get(i).is_some_and(u8::is_ascii_uppercase);
            let before = at == 0 || !upper(at - 1) || at == 1 || !upper(at - 2);
            let rest = &last[at + needle.len()..];
            let r = rest.as_bytes();
            let after = rest.is_empty()
                || r[0].is_ascii_digit()
                || r[0] == b'_'
                || (rest.starts_with("of")
                    && r.get(2)
                        .is_none_or(|b| b.is_ascii_uppercase() || b.is_ascii_digit()))
                || rest.starts_with("Code")
                || rest.starts_with("Cd")
                || (r[0].is_ascii_uppercase() && r.get(1).is_none_or(|b| !b.is_ascii_lowercase()));
            before && after
        })
    };
    if capitals("TIN") || capitals("ATC") {
        return true;
    }
    let word_at = |at: usize, len: usize, lowercase: bool| {
        let before_ok = !lowercase || at == 0 || bytes[at - 1] == b'_';
        let after = bytes.get(at + len).copied();
        let after_ok = match after {
            None => true,
            Some(b) if lowercase => b == b'_' || b.is_ascii_uppercase() || b.is_ascii_digit(),
            Some(b) => !b.is_ascii_lowercase(),
        };
        before_ok && after_ok
    };
    for (needle, lowercase) in [("Tin", false), ("Atc", false), ("tin", true), ("atc", true)] {
        let mut from = 0;
        while let Some(rel) = last[from..].find(needle) {
            let at = from + rel;
            if word_at(at, needle.len(), lowercase) {
                return true;
            }
            from = at + 1;
        }
    }
    let Some(caption) = caption else {
        return false;
    };
    let caption = match caption
        .trim()
        .strip_suffix(')')
        .and_then(|c| c.rfind('(').map(|at| &c[..at]))
    {
        Some(head) => head.trim(),
        None => caption.trim(),
    };
    !caption.to_ascii_lowercase().contains("desc")
        && caption
            .rsplit(|c: char| !c.is_ascii_alphanumeric())
            .find(|word| !word.is_empty())
            .is_some_and(|word| word == "TIN" || word == "ATC")
}

fn is_short_code_cell(writer_key: &str, caption: Option<&str>, value: &str) -> bool {
    let trimmed = value.trim();
    if trimmed.is_empty() || trimmed.chars().count() > 12 {
        return false;
    }
    let kl = writer_key.to_ascii_lowercase();
    let tail = kl.rsplit(':').next().unwrap_or(&kl);
    let pl = caption.unwrap_or("").to_ascii_lowercase();
    if tail.contains("desc")
        || tail.contains("name")
        || tail.contains("nature")
        || tail.contains("addr")
        || pl.contains("description")
        || pl.contains("nature")
        || pl.contains("name")
    {
        return false;
    }
    tail.contains("atc")
        || tail.contains("treaty")
        || tail.contains("taxtype")
        || tail.contains("taxcode")
        || pl.ends_with(" atc")
        || pl == "atc"
        || pl.contains("tax type code")
        || pl.contains("treaty code")
}

fn format_percentage_rate(raw: &str, preprinted_percent: bool) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty()
        || !trimmed.chars().all(|c| c.is_ascii_digit() || c == '.')
        || !trimmed.chars().any(|c| c.is_ascii_digit())
        || trimmed.matches('.').count() > 1
    {
        return None;
    }
    let normalized = if let Some((whole, frac)) = trimmed.split_once('.') {
        let frac = frac.trim_end_matches('0');
        let whole = if whole.is_empty() { "0" } else { whole };
        if frac.is_empty() {
            whole.to_string()
        } else {
            format!("{whole}.{frac}")
        }
    } else {
        trimmed.to_string()
    };
    if preprinted_percent {
        Some(normalized)
    } else {
        Some(format!("{normalized} %"))
    }
}

fn is_quantity_typed_key(key: &str) -> bool {
    let lower = key.to_ascii_lowercase();
    let tail = lower.rsplit(':').next().unwrap_or(&lower);
    for excluded in [
        "rate",
        "percent",
        "pct",
        "taxdec",
        "taxpayer",
        "taxagent",
        "taxableyear",
        "txttin",
        "_tin",
        "tin_",
        "tin1",
        "tin2",
        "tin3",
        "tin4",
        "zip",
        "rdo",
        "date",
        "month",
        "year",
        "day",
        "name",
        "title",
        "addr",
        "email",
        "phone",
        "tel",
        "atc",
        "desc",
        "particular",
        "location",
        "class",
        "oct",
        "tct",
        "cct",
        "sheet",
        "page",
        "seq",
        "memo",
        "bank",
        "check",
        "ror",
        "drawee",
        "code",
        "kind",
        "type",
        "status",
        "remarks",
        "cert",
    ] {
        if tail.contains(excluded) {
            return false;
        }
    }
    [
        "area",
        "share",
        "qty",
        "quantity",
        "volume",
        "metric",
        "liter",
        "gram",
        "kilo",
        "weight",
        "installment",
        "txttotaln",
    ]
    .iter()
    .any(|token| tail.contains(token))
}

fn is_formatted_money_amount(value: &str) -> bool {
    let value = value.trim().strip_prefix('-').unwrap_or(value.trim());
    let Some((whole, cents)) = value.split_once('.') else {
        return false;
    };
    cents.len() == 2
        && cents.bytes().all(|byte| byte.is_ascii_digit())
        && !whole.is_empty()
        && whole.bytes().any(|byte| byte.is_ascii_digit())
        && whole
            .bytes()
            .all(|byte| byte.is_ascii_digit() || byte == b',')
}

fn is_formatted_whole_peso_amount(value: &str) -> bool {
    let trimmed = value.trim();
    let value = if let Some(inner) = trimmed
        .strip_prefix('(')
        .and_then(|value| value.strip_suffix(')'))
    {
        inner.trim()
    } else {
        trimmed.strip_prefix('-').unwrap_or(trimmed)
    };
    !value.is_empty()
        && !value.contains('.')
        && value.bytes().any(|byte| byte.is_ascii_digit())
        && value
            .bytes()
            .all(|byte| byte.is_ascii_digit() || byte == b',')
}

fn group_thousands(digits: &str) -> String {
    let trimmed = digits.trim_start_matches('0');
    let digits = if trimmed.is_empty() { "0" } else { trimmed };
    let mut out = String::with_capacity(digits.len() + digits.len() / 3);
    for (index, ch) in digits.chars().enumerate() {
        let remaining = digits.len() - index;
        if index > 0 && remaining.is_multiple_of(3) {
            out.push(',');
        }
        out.push(ch);
    }
    out
}

fn is_whole_peso_writer_key(key: &str) -> bool {
    let lower = key.to_ascii_lowercase();
    [
        "frm1700:",
        "frm1701:",
        "frm1701a:",
        "frm1701ms:",
        "frm1701q:",
        "frm1702ex:",
        "frm1702mx:",
        "frm1702q:",
        "frm1702rt:",
    ]
    .iter()
    .any(|prefix| lower.starts_with(prefix))
}

fn format_plain_whole_peso_with_commas(text: &str, style: NegativeStyle) -> Option<String> {
    let trimmed = text.trim();
    let (negative, inner) =
        if let Some(inner) = trimmed.strip_prefix('(').and_then(|s| s.strip_suffix(')')) {
            (true, inner.trim())
        } else if let Some(rest) = trimmed.strip_prefix('-') {
            (true, rest.trim())
        } else {
            (false, trimmed)
        };
    let (prefix, suffix) = match (negative, style) {
        (false, _) => ("", ""),
        (true, NegativeStyle::Minus) => ("-", ""),
        (true, NegativeStyle::Parentheses) => ("(", ")"),
    };
    if let Some((whole_part, cents_part)) = inner.split_once('.') {
        if cents_part.len() != 2 || !cents_part.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        let clean_whole: String = whole_part
            .bytes()
            .filter(|b| *b != b',')
            .map(char::from)
            .collect();
        if clean_whole.is_empty() || !clean_whole.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        let grouped = group_thousands(&clean_whole);
        let zero = clean_whole
            .bytes()
            .chain(cents_part.bytes())
            .all(|b| b == b'0');
        let (prefix, suffix) = if zero { ("", "") } else { (prefix, suffix) };
        if cents_part == "00" {
            return Some(format!("{prefix}{grouped}{suffix}"));
        }
        return Some(format!("{prefix}{grouped}.{cents_part}{suffix}"));
    }
    if trimmed.contains(',') {
        return None;
    }
    if inner.len() <= 3 || !inner.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    Some(format!("{prefix}{}{suffix}", group_thousands(inner)))
}

fn is_formatted_numeric_quantity(value: &str) -> bool {
    let value = value.trim().strip_prefix('-').unwrap_or(value.trim());
    if value.is_empty() {
        return false;
    }
    let (whole, fraction) = match value.split_once('.') {
        Some((whole, fraction)) => (whole, Some(fraction)),
        None => (value, None),
    };
    if whole.is_empty()
        || !whole.bytes().any(|byte| byte.is_ascii_digit())
        || !whole
            .bytes()
            .all(|byte| byte.is_ascii_digit() || byte == b',')
    {
        return false;
    }
    fraction.is_none_or(|fraction| {
        !fraction.is_empty() && fraction.bytes().all(|byte| byte.is_ascii_digit())
    })
}

fn is_amount_typed_key(key: &str) -> bool {
    let lower = key.to_ascii_lowercase();
    let tail = lower.rsplit(':').next().unwrap_or(&lower);
    if tail.starts_with("txtreceipt") || tail.starts_with("txttotaln") {
        return false;
    }
    for excluded in [
        "rate",
        "percent",
        "pct",
        "area",
        "share",
        "qty",
        "quantity",
        "volume",
        "metric",
        "liter",
        "gram",
        "kilo",
        "weight",
        "ratio",
        "unit",
        "count",
        "taxdec",
        "taxdebit",
        "taxpayer",
        "taxagent",
        "taxableyear",
        "txttin",
        "_tin",
        "tin_",
        "tin1",
        "tin2",
        "tin3",
        "tin4",
        "zip",
        "rdo",
        "date",
        "month",
        "year",
        "day",
        "name",
        "title",
        "addr",
        "email",
        "phone",
        "tel",
        "atc",
        "desc",
        "particular",
        "location",
        "class",
        "oct",
        "tct",
        "cct",
        "sheet",
        "page",
        "seq",
        "memo",
        "bank",
        "check",
        "ror",
        "drawee",
        "num",
        "no_",
        "code",
        "kind",
        "type",
        "status",
        "remarks",
    ] {
        if tail.contains(excluded) {
            return false;
        }
    }
    [
        "_base",
        "_withheld",
        "amount",
        "amt",
        "fairmarketvalue",
        "fmv",
        "zonal",
        "ftd",
        "total",
        "tax",
        "income",
        "payment",
        "payable",
        "value",
        "gross",
        "net",
        "deduct",
        "credit",
        "surcharge",
        "interest",
        "compromise",
        "penalt",
        "remit",
        "price",
        "cost",
        "sales",
        "receipt",
        "purchase",
        "loss",
        "claim",
        "estate",
        "realprop",
        "fam_",
        "personalprop",
        "business_",
        "transfer",
        "gift",
        "asset",
        "liab",
        "equity",
        "capital",
        "profit",
        "expense",
        "revenue",
        "allowance",
        "exemption",
        "withholding",
        "withheld",
        "base",
        "shed7_",
        "shed8_",
        "due",
        "paid",
        "overpay",
        "refund",
        "balance",
        "dividend",
        "royalt",
        "compensation",
        "benefit",
        "gain",
        "proceed",
        "consideration",
    ]
    .iter()
    .any(|token| tail.contains(token))
}

fn is_amount_typed_cell(key: &str, caption: Option<&str>) -> bool {
    if let Some(caption) = caption {
        let lower = caption.to_ascii_lowercase();
        let words: Vec<&str> = lower
            .split(|ch: char| !ch.is_ascii_alphanumeric())
            .filter(|word| !word.is_empty())
            .collect();
        for excluded_phrase in [
            "%",
            "percent",
            "taxable year",
            "calendar year",
            "fiscal year",
            "year ended",
            "year incurred",
            "year of",
            "description",
            "classification",
            "remarks",
            "taxpayer identification",
            "address",
            "email",
            "phone",
            "title",
            "quantity",
            "volume",
        ] {
            if lower.contains(excluded_phrase) {
                return false;
            }
        }
        for excluded_word in [
            "rate", "rates", "date", "dates", "tin", "zip", "rdo", "atc", "code", "codes", "seq",
            "sheet", "sheets", "page", "pages", "name", "names", "tel", "area", "share", "shares",
            "qty", "unit", "units", "count", "stock", "stocks",
        ] {
            if words.contains(&excluded_word) {
                return false;
            }
        }
        if lower.ends_with(" year") {
            return false;
        }
        if is_amount_typed_key(key) {
            return true;
        }
        return [
            "sales",
            "receipt",
            "revenue",
            "fees",
            "returns",
            "cost",
            "gross",
            "income",
            "deduct",
            "nolco",
            "credit",
            "payment",
            "tax",
            "mcit",
            "amount",
            "total",
            "balance",
            "payable",
            "overpay",
            "excess",
            "loss",
            "allowance",
            "exemption",
            "dividend",
            "royalt",
            "compensation",
            "expense",
            "asset",
            "liabilit",
            "equity",
            "capital",
            "profit",
            "fmv",
            "zonal",
            "value",
            "surcharge",
            "interest",
            "compromise",
            "penalt",
            "withheld",
            "withholding",
            "remit",
            "refund",
        ]
        .iter()
        .any(|token| lower.contains(token));
    }
    is_amount_typed_key(key)
}

fn has_preprinted_percent_beside(page: &FormPageData, cell: &CellData) -> bool {
    page.captions.iter().any(|caption| {
        caption.text.trim() == "%"
            && (caption.y - cell.y).abs() <= cell.h.max(14.0)
            && caption.x >= cell.x
            && caption.x <= cell.x + cell.w + 22.0
    })
}

/// The plain-input half of the HTML writer's numeric placement rule. Amounts
/// right-align only when the key or caption is amount-typed; quantity columns
/// right-align numeric quantities. A decimal in an untyped column such as
/// 1801's EXCLUSIVE column stays left-aligned, as today's print does.
fn writer_right_align_numeric(key: &str, caption: Option<&str>, value: &str) -> bool {
    (is_amount_typed_cell(key, caption)
        && (is_formatted_money_amount(value) || is_formatted_whole_peso_amount(value)))
        || (is_quantity_typed_key(key) && is_formatted_numeric_quantity(value))
}

fn html_font_size(size: f64) -> f64 {
    (size * 100.0).round() / 100.0
}

fn filled_cell_formatted_with_fit(
    data: &SheetData,
    cell: CellData,
    value: &str,
    right_align_comb: bool,
    right_align_numeric: bool,
    center_text: bool,
    figure_text: bool,
) -> (FilledCell, Option<CellFitOutcome>) {
    let mut runs = Vec::new();
    let mut fit_outcome = None;
    if !cell.comb_slots.is_empty() {
        let chars: Vec<String> = value.chars().map(|ch| ch.to_string()).collect();
        let slots = cell.comb_slots.len();
        if chars.len() > slots {
            // The HTML engine moves an over-capacity value out of the comb and
            // prints it whole on the continuation white band. Keep the full
            // value as one run rather than silently losing its edge digits.
            if let (Some(slot), Some(input)) = (
                cell.comb_slots.first(),
                cell.comb_slots
                    .first()
                    .and_then(|slot| slot.input.as_ref())
                    .or_else(|| cell.inputs.first()),
            ) {
                let x = cell.x + 2.0;
                let y = cell.y + 0.75;
                let w = (cell.w - 3.0).max(1.0);
                let h = (cell.h - 1.5).max(1.0);
                let fitting_room = (cell.w - 4.0).max(1.0);
                let width_at_style_size =
                    crate::continuation::arimo_width_pt(value, input.style.size)
                        + input.style.letter_spacing * value.chars().count() as f64;
                let size = if width_at_style_size > fitting_room && width_at_style_size > 0.0 {
                    ((input.style.size * fitting_room / width_at_style_size) * 100.0).floor()
                        / 100.0
                } else {
                    input.style.size
                };
                if size + FIT_EPSILON_PT < input.style.size {
                    fit_outcome = Some(CellFitOutcome {
                        original_text: value.to_string(),
                        rendered_text: value.to_string(),
                        kind: crate::continuation::TruncationKind::Shrunk,
                        font_size_pt: size,
                    });
                }
                let mut text = input_text_data(&cell, input, value.to_string(), x, y, w, h);
                text.align = TextAlign::Left;
                text.size = size;
                runs.push(FilledTextRun {
                    input_id: Some(input.id.clone()),
                    slot_index: Some(slot.index),
                    text,
                });
            }
        } else {
            let start = if right_align_comb {
                slots.saturating_sub(chars.len())
            } else {
                0
            };
            for (offset, ch) in chars.iter().enumerate() {
                let slot_index = start + offset;
                if slot_index >= slots {
                    break;
                }
                let slot = &cell.comb_slots[slot_index];
                let input = slot.input.as_ref().or_else(|| cell.inputs.first());
                let Some(input) = input else {
                    continue;
                };
                let x = slot.x;
                let y = slot.y;
                runs.push(FilledTextRun {
                    input_id: Some(input.id.clone()),
                    slot_index: Some(slot.index),
                    text: input_text_data(&cell, input, ch.clone(), x, y, slot.w, slot.h),
                });
            }
        }
    } else if !value.is_empty()
        && let Some(input) = cell.inputs.first()
    {
        let x = cell.x + input.inset[3];
        let y = cell.y + input.inset[0];
        let w = (cell.w - input.inset[3] - input.inset[1]).max(0.0);
        let h = (cell.h - input.inset[0] - input.inset[2]).max(0.0);
        let fit = fit_plain_text_for_input(
            data,
            cell.w,
            cell.h,
            input,
            value,
            !right_align_numeric,
            figure_text,
        );
        let (print, raw_size, line_height) = match &fit {
            Some(fit) => (
                fit.text.as_str(),
                fit.font_size_pt,
                if fit.two_lines {
                    fit.font_size_pt * 1.04
                } else {
                    input.style.line_height
                },
            ),
            None => (
                value,
                default_input_size(data, input),
                input.style.line_height,
            ),
        };
        if let Some(fit) = &fit {
            let kind = if fit.truncated {
                crate::continuation::TruncationKind::Truncated
            } else if fit.two_lines {
                crate::continuation::TruncationKind::Wrapped
            } else {
                crate::continuation::TruncationKind::Shrunk
            };
            fit_outcome = Some(CellFitOutcome {
                original_text: value.to_string(),
                rendered_text: fit.text.clone(),
                kind,
                font_size_pt: fit.font_size_pt,
            });
        }
        let mut text = input_text_data(&cell, input, print.to_string(), x, y, w, h);
        text.size = if fit.is_some() {
            html_font_size(raw_size)
        } else {
            raw_size
        };
        text.line_height = line_height;
        if center_text {
            text.align = TextAlign::Center;
        } else if right_align_numeric {
            text.align = TextAlign::Right;
        }
        runs.push(FilledTextRun {
            input_id: Some(input.id.clone()),
            slot_index: None,
            text,
        });
    }
    (FilledCell { cell, runs }, fit_outcome)
}

#[allow(clippy::too_many_arguments)]
fn filled_cell_formatted(
    data: &SheetData,
    cell: CellData,
    value: &str,
    right_align_comb: bool,
    right_align_numeric: bool,
    center_text: bool,
    figure_text: bool,
) -> FilledCell {
    filled_cell_formatted_with_fit(
        data,
        cell,
        value,
        right_align_comb,
        right_align_numeric,
        center_text,
        figure_text,
    )
    .0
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

fn split_writer_money(value: &str) -> Option<(bool, String, String)> {
    let cleaned: String = value
        .chars()
        .filter(|ch| *ch != ',' && !ch.is_whitespace())
        .collect();
    let (negative, cleaned) = if let Some(rest) = cleaned.strip_prefix('-') {
        (true, rest)
    } else if let Some(inner) = cleaned
        .strip_prefix('(')
        .and_then(|inner| inner.strip_suffix(')'))
    {
        (true, inner)
    } else {
        (false, cleaned.as_str())
    };
    if cleaned.is_empty() {
        return None;
    }
    let (peso, cents) = match cleaned.split_once('.') {
        Some((peso, cents)) => (peso, cents),
        None => (cleaned, "00"),
    };
    if peso.chars().any(|ch| !ch.is_ascii_digit()) {
        return None;
    }
    if cents.is_empty() || cents.len() > 2 || cents.chars().any(|ch| !ch.is_ascii_digit()) {
        return None;
    }
    Some((negative, peso.to_string(), format!("{cents:0<2}")))
}

fn negative_sign(body: &str, negative_style: NegativeStyle) -> String {
    match negative_style {
        NegativeStyle::Parentheses => format!("({body})"),
        NegativeStyle::Minus => format!("-{body}"),
    }
}

fn signed_digits(negative: bool, digits: &str, cents: &str, style: NegativeStyle) -> String {
    let zero = digits.chars().chain(cents.chars()).all(|ch| ch == '0');
    if !negative || zero {
        return digits.to_string();
    }
    negative_sign(digits, style)
}

fn format_rect_amount(
    negative: bool,
    peso_digits: &str,
    cents: Option<&str>,
    style: NegativeStyle,
) -> String {
    let grouped = group_thousands(peso_digits);
    let body = match cents {
        Some(c) => format!("{grouped}.{c}"),
        None => grouped,
    };
    if !negative || (peso_digits.chars().all(|c| c == '0') && cents.unwrap_or("00") == "00") {
        return body;
    }
    negative_sign(&body, style)
}

fn format_comb_amount_for_rect(raw: &str, style: NegativeStyle) -> String {
    let trimmed = raw.trim();
    let (negative, inner) =
        if let Some(s) = trimmed.strip_prefix('(').and_then(|s| s.strip_suffix(')')) {
            (true, s.trim())
        } else if let Some(s) = trimmed.strip_prefix('-') {
            (true, s.trim())
        } else {
            (false, trimmed)
        };
    let clean: String = inner.chars().filter(|&c| c != ',').collect();
    if let Some((p, c)) = clean.split_once('.') {
        if !p.is_empty()
            && p.bytes().all(|b| b.is_ascii_digit())
            && c.bytes().all(|b| b.is_ascii_digit())
        {
            return format_rect_amount(negative, p, Some(c), style);
        }
    } else if !clean.is_empty() && clean.bytes().all(|b| b.is_ascii_digit()) {
        return format_rect_amount(negative, &clean, None, style);
    }
    trimmed.to_string()
}

enum MoneyJoinPrint {
    Split { peso: String, cents: String },
    Rect(String),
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

fn input_comb_slots(cell: &CellData) -> Vec<CombSlotData> {
    let mut slots: Vec<CombSlotData> = cell
        .comb_slots
        .iter()
        .filter(|slot| slot.input.is_some())
        .cloned()
        .collect();
    slots.sort_by_key(|slot| slot.index);
    slots
}

fn writable_comb_cell(template: &CellData, suffix: &str) -> CellData {
    let slots = input_comb_slots(template);
    if slots.len() == template.comb_slots.len() {
        template.clone()
    } else {
        subset_comb_cell(template, suffix, &slots)
    }
}

/// Returns the logical peso and centavo cells the writer fills. A money join
/// without a separate centavo cell stores both parts in the peso comb: the
/// last two slots are centavos and a real decimal-point slot is blank.
fn money_render_cells(
    peso_cell: &CellData,
    cents_cell: Option<&CellData>,
    cent_shares_peso_comb: bool,
    point_slot: bool,
) -> (CellData, Option<CellData>) {
    if let Some(cents_cell) = cents_cell {
        return (
            writable_comb_cell(peso_cell, "-money-peso"),
            Some(writable_comb_cell(cents_cell, "-money-cents")),
        );
    }
    let input_slots = input_comb_slots(peso_cell);
    if !cent_shares_peso_comb || input_slots.len() < 5 {
        return (peso_cell.clone(), None);
    }
    let len = input_slots.len();
    let cent_start = len - 2;
    let cent_first_index = input_slots[cent_start].index;
    let before_cent_index = input_slots[cent_start - 1].index;
    let point_is_gap = cent_first_index > before_cent_index + 1;
    let point_len = usize::from(point_slot && !point_is_gap);
    let peso_end = len - 2 - point_len;
    let peso = subset_comb_cell(peso_cell, "-money-peso", &input_slots[..peso_end]);
    let cents = subset_comb_cell(peso_cell, "-money-cents", &input_slots[cent_start..]);
    (peso, Some(cents))
}

enum PesoPrint {
    Boxes(String),
    Rect(String),
}

fn peso_join_print(value: &str, style: NegativeStyle) -> PesoPrint {
    match split_writer_money(value) {
        Some((negative, peso, cents)) if cents == "00" => {
            let peso = peso.trim_start_matches('0');
            let digits = if peso.is_empty() { "0" } else { peso };
            PesoPrint::Boxes(signed_digits(negative, digits, "", style))
        }
        Some((negative, peso, cents)) => {
            PesoPrint::Rect(format_rect_amount(negative, &peso, Some(&cents), style))
        }
        None => PesoPrint::Rect(format_comb_amount_for_rect(value, style)),
    }
}

fn peso_print_for_cell(value: &str, style: NegativeStyle, cell: &CellData) -> PesoPrint {
    match peso_join_print(value, style) {
        PesoPrint::Boxes(digits)
            if !cell.comb_slots.is_empty() && digits.chars().count() > cell.comb_slots.len() =>
        {
            PesoPrint::Rect(format_comb_amount_for_rect(&digits, style))
        }
        print => print,
    }
}

fn money_rect_cell(peso_cell: &CellData, cents_cell: Option<&CellData>) -> CellData {
    let input = peso_cell
        .inputs
        .first()
        .or_else(|| {
            peso_cell
                .comb_slots
                .iter()
                .find_map(|slot| slot.input.as_ref())
        })
        .or_else(|| {
            cents_cell.and_then(|cents| {
                cents
                    .inputs
                    .first()
                    .or_else(|| cents.comb_slots.iter().find_map(|slot| slot.input.as_ref()))
            })
        })
        .cloned();
    let mut rect = peso_cell.clone();
    if let Some(cents) = cents_cell {
        let left = rect.x.min(cents.x);
        let top = rect.y.min(cents.y);
        let right = (rect.x + rect.w).max(cents.x + cents.w);
        let bottom = (rect.y + rect.h).max(cents.y + cents.h);
        rect.x = left;
        rect.y = top;
        rect.w = right - left;
        rect.h = bottom - top;
        if let Some(hit_box) = &mut rect.hit_box {
            hit_box.x = left;
            hit_box.y = top;
            hit_box.w = rect.w;
            hit_box.h = rect.h;
        }
    }
    rect.comb = None;
    rect.comb_slots.clear();
    if rect.field_kind == Some(FieldKind::Comb) {
        rect.field_kind = Some(FieldKind::Text);
    }
    if let Some(mut input) = input {
        input.id = format!("{}-rect", rect.id);
        input.name = rect.id.clone();
        input.inset = [0.75, 1.0, 0.75, 1.0];
        rect.inputs = vec![input];
    }
    rect
}

fn filled_money_rect_with_fit(
    data: &SheetData,
    peso_cell: &CellData,
    cents_cell: Option<&CellData>,
    text: &str,
) -> (FilledCell, Option<CellFitOutcome>) {
    filled_cell_formatted_with_fit(
        data,
        money_rect_cell(peso_cell, cents_cell),
        text,
        false,
        true,
        false,
        true,
    )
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
) {
    for rule in &page.rules {
        let (_, y, _, h) = rule_bounds(rule);
        if y < header_bottom_y && y + h <= header_bottom_y + 2.0 {
            strip.rules.push(rule.clone());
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
        let cloned = clone_cell(cell, format!("{}-band-header-{}", strip.id, cell.id), 0.0);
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
        let mut filled = filled_cell_formatted(data, cloned, &value, false, false, false, false);
        if xbox.is_some() {
            for run in &mut filled.runs {
                run.text.align = TextAlign::Center;
            }
        }
        strip.cells.push(filled);
    }
}

#[allow(clippy::too_many_arguments)]
fn band_entry_label(schedule_heading: &str, row_number: usize, caption: Option<&str>) -> String {
    let caption = caption.map(str::trim).filter(|caption| !caption.is_empty());
    match caption {
        Some(caption) if !schedule_heading.trim().is_empty() => {
            format!("{schedule_heading}, row {row_number}, {caption}")
        }
        Some(caption) => format!("Row {row_number}, {caption}"),
        None => "Form entry".to_string(),
    }
}

fn push_fitted_cell(
    cells: &mut Vec<FilledCell>,
    truncated_entries: &mut Vec<crate::continuation::TruncatedEntry>,
    fitted: (FilledCell, Option<CellFitOutcome>),
    writer_key: String,
    page_number: usize,
    label: String,
) {
    let (filled, outcome) = fitted;
    if let Some(outcome) = outcome
        && !outcome.original_text.is_empty()
    {
        truncated_entries.push(crate::continuation::TruncatedEntry {
            writer_key,
            page_number,
            label,
            original_text: outcome.original_text,
            rendered_text: outcome.rendered_text,
            kind: outcome.kind,
            font_size_pt: outcome.font_size_pt,
        });
    }
    cells.push(filled);
}

#[allow(clippy::too_many_arguments)]
fn emit_band_rows(
    strip: &mut FlowStrip,
    data: &SheetData,
    page: &FormPageData,
    matched: &MatchedBand<'_>,
    rows: &[crate::continuation::OverflowRow],
    columns: &[crate::continuation::OverflowColumn],
    band_top_y: f64,
    band_index: usize,
    schedule_index: usize,
    continuation_page_index: usize,
    schedule_heading: &str,
    page_number: usize,
    truncated_entries: &mut Vec<crate::continuation::TruncatedEntry>,
) -> Result<(), String> {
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
    let pitch = band.row_pitch;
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
    for index in 0..=row_count {
        let dy = (band_top_y + index as f64 * pitch) - boundary_base_y;
        for rect in &template_boundary {
            strip.rules.push(band_rect_rule(rect, dy));
        }
    }
    for spanning in &band.spanning {
        strip.rules.push(RuleData::Rect(RectRule {
            x: spanning.rect.x,
            y: band_top_y - 0.24,
            w: spanning.rect.w,
            h: (band_bottom_y - band_top_y) + 0.48,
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
        for text in &template_row.texts {
            if text.role == Some(BandTextRole::Enumerated) {
                if let Some(caption) = page.captions.iter().find(|caption| caption.id == text.id) {
                    strip
                        .captions
                        .push(ordinal_text_data(caption, row.row_number, dy));
                }
            } else if let Some(caption) = page.captions.iter().find(|caption| caption.id == text.id)
            {
                let mut copied = shift_text(caption, dy);
                if !copied.id.is_empty() {
                    copied.id = format!("{}-r{}", copied.id, row.row_number);
                }
                strip.captions.push(copied);
            }
        }

        let mut money_parts_by_col: MoneyPartsByCol = BTreeMap::new();
        let mut date_parts_by_col: DatePartsByCol = BTreeMap::new();

        macro_rules! push_band_cell {
            ($cell:expr, $value:expr, $right_comb:expr, $right_numeric:expr, $center:expr, $figure:expr, $caption:expr) => {{
                let entry_writer_key = $cell.writer_key.clone();
                let fitted = filled_cell_formatted_with_fit(
                    data,
                    $cell,
                    $value,
                    $right_comb,
                    $right_numeric,
                    $center,
                    $figure,
                );
                push_fitted_cell(
                    &mut strip.cells,
                    truncated_entries,
                    fitted,
                    entry_writer_key,
                    page_number,
                    band_entry_label(schedule_heading, row.row_number, $caption),
                );
            }};
        }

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
                    cloned.writer_key = continuation_writer_key(row, *col_idx, writer_key);
                    let value = row.values.get(*col_idx).cloned().unwrap_or_default();
                    let whole_peso_comb =
                        !cloned.comb_slots.is_empty() && is_whole_peso_comb_key(writer_key);
                    let mut use_amount_rect = false;
                    let print = if whole_peso_comb && is_numeric_zero(&value) {
                        String::new()
                    } else if whole_peso_comb {
                        match peso_print_for_cell(&value, data.negative_style, &cloned) {
                            PesoPrint::Boxes(peso) => peso,
                            PesoPrint::Rect(text) => {
                                use_amount_rect = true;
                                text
                            }
                        }
                    } else {
                        value
                    };
                    if use_amount_rect {
                        cloned = money_rect_cell(&cloned, None);
                    }
                    let caption = columns.get(*col_idx).map(|column| column.heading.as_str());
                    let is_rate = is_rate_cell(writer_key, caption);
                    let formatted_rate = (is_rate && is_percentage_rate_cell(writer_key, caption))
                        .then(|| {
                            format_percentage_rate(
                                &print,
                                has_preprinted_percent_beside(page, &cloned),
                            )
                        })
                        .flatten();
                    let center_short_code = !is_rate
                        && is_short_code_cell(
                            writer_key,
                            caption,
                            formatted_rate.as_deref().unwrap_or(&print),
                        );
                    let formatted_plain_whole_peso = (!is_rate
                        && !center_short_code
                        && is_whole_peso_writer_key(writer_key)
                        && is_amount_typed_cell(writer_key, caption)
                        && (is_formatted_whole_peso_amount(&print)
                            || is_formatted_money_amount(&print)))
                    .then(|| format_plain_whole_peso_with_commas(&print, data.negative_style))
                    .flatten();
                    let display = formatted_rate
                        .as_deref()
                        .or(formatted_plain_whole_peso.as_deref())
                        .unwrap_or(&print);
                    let right_align_numeric = !is_rate
                        && !center_short_code
                        && writer_right_align_numeric(writer_key, caption, &print);
                    let figure_text = right_align_numeric
                        || (!is_rate
                            && (is_formatted_money_amount(&print)
                                || is_formatted_whole_peso_amount(&print)))
                        || is_identifier_cell(writer_key, caption);
                    push_band_cell!(
                        cloned,
                        display,
                        false,
                        right_align_numeric,
                        is_rate || center_short_code,
                        figure_text,
                        caption
                    );
                }
                CellJoinKind::Peso {
                    col_idx,
                    writer_key,
                } => {
                    cloned.writer_key = continuation_writer_key(row, *col_idx, writer_key);
                    let value = row.values.get(*col_idx).cloned().unwrap_or_default();
                    let mut use_amount_rect = false;
                    let print = match peso_print_for_cell(&value, data.negative_style, &cloned) {
                        PesoPrint::Boxes(peso) => peso,
                        PesoPrint::Rect(text) => {
                            use_amount_rect = true;
                            text
                        }
                    };
                    if use_amount_rect {
                        cloned = money_rect_cell(&cloned, None);
                    }
                    push_band_cell!(
                        cloned,
                        &print,
                        true,
                        false,
                        false,
                        false,
                        columns.get(*col_idx).map(|column| column.heading.as_str())
                    );
                }
                CellJoinKind::Money {
                    col_idx,
                    writer_key,
                    is_peso,
                    cent_shares_peso_comb,
                    point_slot,
                } => {
                    cloned.writer_key = continuation_writer_key(row, *col_idx, writer_key);
                    let entry = money_parts_by_col.entry(*col_idx).or_default();
                    if *is_peso {
                        entry.0 = Some(MoneyPesoPart {
                            cell: cloned,
                            value: row.values.get(*col_idx).cloned().unwrap_or_default(),
                            cent_shares_peso_comb: *cent_shares_peso_comb,
                            point_slot: *point_slot,
                        });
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
                    strip.cells.push(filled_cell_formatted(
                        data,
                        cloned,
                        &row.row_number.to_string(),
                        false,
                        false,
                        false,
                        false,
                    ));
                }
            }
        }

        for (col_idx, (peso, cents)) in money_parts_by_col {
            let Some(peso_part) = peso else {
                continue;
            };
            let peso_cell = peso_part.cell;
            let value = peso_part.value;
            let (render_peso_cell, render_cents_cell) = money_render_cells(
                &peso_cell,
                cents.as_ref(),
                peso_part.cent_shares_peso_comb,
                peso_part.point_slot,
            );
            let peso_slot_count = render_peso_cell.comb_slots.len();
            let cent_slot_count = render_cents_cell
                .as_ref()
                .map_or(0, |cell| cell.comb_slots.len());
            let entry_writer_key = peso_cell.writer_key.clone();
            let (peso_fitted, cents_fitted) = match money_join_print(
                &value,
                data.negative_style,
                peso_slot_count,
                cent_slot_count,
            ) {
                MoneyJoinPrint::Split {
                    peso: peso_text,
                    cents: cents_text,
                } => {
                    let peso_fitted = filled_cell_formatted_with_fit(
                        data,
                        render_peso_cell,
                        &peso_text,
                        true,
                        false,
                        false,
                        false,
                    );
                    let cents_fitted = render_cents_cell.map(|cents_cell| {
                        filled_cell_formatted_with_fit(
                            data,
                            cents_cell,
                            &cents_text,
                            true,
                            false,
                            false,
                            false,
                        )
                    });
                    (peso_fitted, cents_fitted)
                }
                MoneyJoinPrint::Rect(text) => {
                    let rect_fitted =
                        filled_money_rect_with_fit(data, &peso_cell, cents.as_ref(), &text);
                    (rect_fitted, None)
                }
            };
            let fit_font_size = [
                peso_fitted.1.as_ref(),
                cents_fitted
                    .as_ref()
                    .and_then(|(_, outcome)| outcome.as_ref()),
            ]
            .into_iter()
            .flatten()
            .map(|outcome| outcome.font_size_pt)
            .min_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
            if let Some(font_size_pt) = fit_font_size
                && !value.is_empty()
            {
                truncated_entries.push(crate::continuation::TruncatedEntry {
                    writer_key: entry_writer_key,
                    page_number,
                    label: band_entry_label(
                        schedule_heading,
                        row.row_number,
                        columns.get(col_idx).map(|column| column.heading.as_str()),
                    ),
                    original_text: value.clone(),
                    rendered_text: value.clone(),
                    kind: crate::continuation::TruncationKind::Shrunk,
                    font_size_pt,
                });
            }
            strip.cells.push(peso_fitted.0);
            if let Some((cents_cell, _)) = cents_fitted {
                strip.cells.push(cents_cell);
            }
        }
        for (_, (month, day, year)) in date_parts_by_col {
            let Some((month_cell, value)) = month else {
                continue;
            };
            if let Some((month_text, day_text, year_text)) = split_writer_date(&value) {
                strip.cells.push(filled_cell_formatted(
                    data,
                    month_cell,
                    &month_text,
                    false,
                    false,
                    false,
                    false,
                ));
                if let (Some(day_cell), Some(day_text)) = (day, day_text) {
                    strip.cells.push(filled_cell_formatted(
                        data, day_cell, &day_text, false, false, false, false,
                    ));
                }
                if let Some(year_cell) = year {
                    strip.cells.push(filled_cell_formatted(
                        data, year_cell, &year_text, false, false, false, false,
                    ));
                }
            } else {
                strip.cells.push(FilledCell {
                    cell: month_cell,
                    runs: Vec::new(),
                });
            }
        }
    }
    Ok(())
}

fn render_band_schedule_strips(
    data: &SheetData,
    fields: &BTreeMap<String, String>,
    sched: &OverflowSchedule,
    schedule_index: usize,
    plan: &ScheduleBandPlan<'_>,
    first_page_number: usize,
    truncated_entries: &mut Vec<crate::continuation::TruncatedEntry>,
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
    let total_join = find_schedule_total_join(data, sched);
    let total_height = total_join
        .as_ref()
        .and_then(|total| {
            page.cells
                .iter()
                .find(|cell| cell.id == total.html_id)
                .map(|cell| cell.h + 6.0)
        })
        .unwrap_or(0.0);
    let per_row_height: f64 = plan.bands.iter().map(|band| band.band.row_pitch).sum();
    let max_rows_per_page = if per_row_height > 0.1 {
        ((usable_height - fixed_headers_height - total_height) / per_row_height)
            .floor()
            .max(1.0) as usize
    } else {
        15
    };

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
        copy_header(&mut strip, data, page, fields, header_bottom_y);
        let mut cursor_y = header_bottom_y + 6.0;
        if !header_has_identity {
            cursor_y = emit_identity_strip(&mut strip, data, fields, cursor_y);
        }
        for (band_index, (matched, (header_top, header_bottom))) in
            plan.bands.iter().zip(&ranges).enumerate()
        {
            let header_height = (header_bottom - header_top).max(0.0);
            let dy_header = cursor_y - header_top;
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
                .any(|text| text.text.to_ascii_lowercase().contains("attach additional"));
            let sched_lower = sched.heading.to_ascii_lowercase();
            let mut marked_continued = already_continued;
            for text in header_texts {
                let mut copied = shift_text(text, dy_header);
                if !marked_continued
                    && has_attach_note
                    && text.text.to_ascii_lowercase().contains("attach additional")
                {
                    copied.text = "(continued)".to_string();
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
            emit_band_rows(
                &mut strip,
                data,
                page,
                matched,
                rows,
                &sched.columns,
                band_top_y,
                band_index,
                schedule_index,
                continuation_page_index,
                &sched.heading,
                first_page_number + continuation_page_index,
                truncated_entries,
            )?;
            cursor_y = band_top_y + rows.len() as f64 * matched.band.row_pitch + SECTION_GAP_PT;
        }
        if is_last_page && let Some(total) = &total_join {
            copy_total_strip(
                &mut strip,
                TotalStripContext {
                    data,
                    page,
                    fields,
                    total,
                    cursor_y,
                    official_page_number: plan.page_index + 1,
                },
                truncated_entries,
            );
        }
        strips.push(strip);
        row_offset = row_end;
        continuation_page_index += 1;
    }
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
    let mut all_truncated_entries = truncated_entries.to_vec();
    all_truncated_entries.extend(band_output.truncated_entries);
    let mut strips = band_output.strips;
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

/// Build official-grid continuation strips for every schedule whose columns
/// are covered by committed band metadata.
pub fn build_band_continuation_strips(
    data: &SheetData,
    fields: &BTreeMap<String, String>,
    report: &OverflowReport,
) -> Result<BandContinuationOutput, String> {
    let mut strips = Vec::new();
    let mut fallback_schedules = Vec::new();
    let mut truncated_entries = Vec::new();
    if report.is_empty() {
        return Ok(BandContinuationOutput {
            strips,
            fallback_schedules,
            truncated_entries: Vec::new(),
        });
    }
    let form_page_count = data
        .papers
        .iter()
        .map(|paper| paper.pages.len())
        .sum::<usize>();
    let mut next_page_number = form_page_count + 1;
    for (schedule_index, sched) in report.schedules.iter().enumerate() {
        if let Some(plan) = match_schedule_to_bands(data, sched) {
            let produced = render_band_schedule_strips(
                data,
                fields,
                sched,
                schedule_index,
                &plan,
                next_page_number,
                &mut truncated_entries,
            )?;
            next_page_number += produced.len();
            strips.extend(produced);
        } else {
            fallback_schedules.push(sched.clone());
        }
    }
    Ok(BandContinuationOutput {
        strips,
        fallback_schedules,
        truncated_entries,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shrunk_schedule_total_produces_an_additional_sheet_entry() {
        let data = crate::embedded_sheet("1600wp-2010").expect("embedded 1600WP");
        let mut page = data.papers[0].pages[0].clone();
        let cursor_y = {
            let cell = page
                .cells
                .iter_mut()
                .find(|cell| cell.id == "p1c243")
                .expect("1600WP tax-withheld total cell");
            cell.w = 28.0;
            cell.inputs[0].inset[1] = 0.5;
            cell.inputs[0].inset[3] = 0.5;
            cell.y
        };
        let total = TotalJoinInfo {
            writer_key: "fixture:total".into(),
            printed: "Schedule 1.1 Total Tax Required to be Withheld".into(),
            html_id: "p1c243".into(),
            cents_html_id: None,
            cent_shares_peso_comb: false,
            point_slot: false,
            is_money: true,
            is_peso: false,
        };
        let value = "12345678901234567890.00";
        let fields = BTreeMap::from([(total.writer_key.clone(), value.to_string())]);
        let mut strip = FlowStrip {
            kind: FlowStripKind::Band,
            id: "test-total-strip".into(),
            placement: FlowPlacement::Page,
            width: 612.0,
            height: 120.0,
            transform: IDENTITY_MATRIX,
            clip: None,
            rules: Vec::new(),
            captions: Vec::new(),
            cells: Vec::new(),
        };
        let mut entries = Vec::new();
        copy_total_strip(
            &mut strip,
            TotalStripContext {
                data: &data,
                page: &page,
                fields: &fields,
                total: &total,
                cursor_y,
                official_page_number: 1,
            },
            &mut entries,
        );
        assert_eq!(entries.len(), 1, "entries: {entries:?}");
        assert_eq!(entries[0].kind, crate::continuation::TruncationKind::Shrunk);
        assert!(entries[0].font_size_pt < 5.0);
        assert!(entries[0].prints_on_additional_sheet());
        assert_eq!(entries[0].page_number, 1);
        assert_eq!(entries[0].original_text, value);
    }

    #[test]
    fn nonzero_parenthesised_negative_money_uses_one_rectangle() {
        for value in ["-1234.50", "(1234.50)"] {
            let MoneyJoinPrint::Rect(text) =
                money_join_print(value, NegativeStyle::Parentheses, 10, 2)
            else {
                panic!("parenthesised negative money must leave the split boxes");
            };
            assert_eq!(text, "(1,234.50)");
        }
        assert!(matches!(
            money_join_print("-0.00", NegativeStyle::Parentheses, 10, 2),
            MoneyJoinPrint::Split { .. }
        ));
    }

    #[test]
    fn over_capacity_money_uses_one_union_rectangle() {
        let MoneyJoinPrint::Rect(text) =
            money_join_print("12345678901.00", NegativeStyle::Minus, 10, 2)
        else {
            panic!("an eleven-digit peso amount cannot fit ten peso boxes");
        };
        assert_eq!(text, "12,345,678,901.00");

        let MoneyJoinPrint::Rect(negative) =
            money_join_print("-1234567890.00", NegativeStyle::Minus, 10, 2)
        else {
            panic!("the minus sign occupies one peso box in the capacity check");
        };
        assert_eq!(negative, "-1,234,567,890.00");

        assert!(matches!(
            money_join_print("1234567890.00", NegativeStyle::Minus, 10, 2),
            MoneyJoinPrint::Split { .. }
        ));
    }

    #[test]
    fn negative_money_split_boxes_use_the_minus_style() {
        let MoneyJoinPrint::Split { peso, cents } =
            money_join_print("-1234.50", NegativeStyle::Minus, 10, 2)
        else {
            panic!("minus-style negative money still fits its split boxes");
        };
        assert_eq!((peso, cents), ("-1234".to_owned(), "50".to_owned()));
    }

    #[test]
    fn shared_money_comb_splits_input_slots_around_the_printed_point() {
        let data = crate::embedded_sheet("2200s-2018").expect("embedded 2200S");
        let cell = data.papers[0]
            .pages
            .iter()
            .flat_map(|page| page.cells.iter())
            .find(|cell| cell.id == "p1c60")
            .expect("2200S shared money comb");
        let (peso, cents) = money_render_cells(cell, None, true, true);
        let peso_indexes: Vec<u32> = peso.comb_slots.iter().map(|slot| slot.index).collect();
        let cents = cents.expect("the last two input slots are centavos");
        let cent_indexes: Vec<u32> = cents.comb_slots.iter().map(|slot| slot.index).collect();
        assert_eq!(peso_indexes, (0..=10).collect::<Vec<_>>());
        assert_eq!(cent_indexes, vec![12, 13]);
    }

    #[test]
    fn negative_peso_print_uses_the_sheet_style() {
        let PesoPrint::Boxes(parenthesised) =
            peso_join_print("-1234.00", NegativeStyle::Parentheses)
        else {
            panic!("whole-peso parenthesised negative stays in the peso boxes");
        };
        assert_eq!(parenthesised, "(1234)");
        let PesoPrint::Boxes(minus) = peso_join_print("-1234.00", NegativeStyle::Minus) else {
            panic!("whole-peso minus negative stays in the peso boxes");
        };
        assert_eq!(minus, "-1234");
    }

    #[test]
    fn negative_peso_centavos_use_one_rectangle() {
        let PesoPrint::Rect(parenthesised) =
            peso_join_print("-1234.50", NegativeStyle::Parentheses)
        else {
            panic!("centavos cannot print in a whole-peso comb");
        };
        assert_eq!(parenthesised, "(1,234.50)");
        let PesoPrint::Rect(minus) = peso_join_print("-1234.50", NegativeStyle::Minus) else {
            panic!("centavos cannot print in a whole-peso comb");
        };
        assert_eq!(minus, "-1,234.50");
    }
}
