//! Rule 6 specify-band composition on committed sheet data.
//!
//! This is the structured-data port of the frozen writer's
//! `compose_rule6_cell_and_band`, `apply_rule6_specify_bands` and
//! `shift_page_and_insert_rule6`. The static page geometry is edited before
//! layout: rows below an inserted band move down, frame rules stretch or stop
//! exactly as the sheet's row segments do, and the continuation text is part
//! of the originating cell's value runs.

use std::collections::BTreeMap;

use crate::continuation::{TruncatedEntry, TruncationKind};
use crate::fill::{
    default_input_size, format_printed_label, html_font_size, nearest_printed_caption,
    print_floor_for_sheet, printed_label_map, shrunk_room, truncate_with_ellipsis_mode,
    word_spacing_for_slug,
};
use crate::metrics::{Face, TextMeasure, is_breakable_whitespace, trim_wrap_end, trim_wrap_start};
use crate::model::{
    CellData, FilledCell, FilledPage, FilledSheet, FilledTextRun, InputData, RectRule,
    Rule6FieldData, Rule6PageLayoutData, RuleData, SheetData, TextAlign, TextAnchor, TextData,
};

const RULE6_MAX_BAND_LINES: usize = 6;
const RULE6_BAND_FLOOR_PT: f64 = 120.0;
const RULE6_PITCH_PT: f64 = 11.0;

enum Rule6Composition {
    CellOnly {
        cell: String,
        size: f64,
    },
    Split {
        cell: String,
        band: String,
        band_lines: usize,
        size: f64,
        truncated: bool,
    },
    Legacy,
}

struct Rule6Insertion {
    cell_id: String,
    cut_y: f64,
    dh: f64,
    x0: f64,
    x1: f64,
    text_x: f64,
    text_w: f64,
    display: String,
    font_size_pt: f64,
    greys: Vec<(f64, f64)>,
    grey_edges: Vec<f64>,
    row_cells_bottom: f64,
}

fn measure_for_input(data: &SheetData, input: Option<&InputData>) -> TextMeasure {
    TextMeasure {
        face: input.map_or(Face::Arimo, |input| Face::of_name(&input.style.face)),
        word_spacing_pt: word_spacing_for_slug(&data.slug),
        // The writer's generated Rule 6 inputs are plain `.fi`, never the
        // originating cell's `.fh*` class; the frozen sheets' `.fi` rule has
        // no letter-spacing of its own.
        letter_spacing_pt: 0.0,
    }
}

/// How much of `text` fits on one line `room` pt wide at `size` pt, as a byte
/// length of the consumed prefix, preferring a word boundary.
fn wrap_one_line_at(measure: &TextMeasure, room: f64, text: &str, size: f64) -> usize {
    let trimmed_end = trim_wrap_end(text);
    if !trimmed_end.is_empty() && measure.width(trimmed_end, size) <= room {
        return text.len();
    }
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
    let split_at = last_fit_space
        .filter(|&pos| !trim_wrap_end(&text[..pos]).is_empty())
        .unwrap_or(last_fit_char);
    let split_at = if split_at > 0
        && text[..split_at].ends_with('\u{a0}')
        && text[split_at..].starts_with('\u{a0}')
    {
        let mut start = split_at;
        while start > 0 && text[..start].ends_with('\u{a0}') {
            start -= '\u{a0}'.len_utf8();
        }
        start
    } else {
        split_at
    };
    if split_at == 0 {
        return 0;
    }
    let mut consumed = split_at.min(text.len());
    while consumed < text.len() {
        let Some(ch) = text[consumed..].chars().next() else {
            break;
        };
        if !is_breakable_whitespace(ch) {
            break;
        }
        consumed += ch.len_utf8();
    }
    consumed
}

/// Greedy whole-word wrap over the cell's line followed by the band lines.
fn wrap_lines_at(
    measure: &TextMeasure,
    widths: &[f64],
    text: &str,
    size: f64,
) -> Option<Vec<String>> {
    let mut lines = Vec::new();
    let mut rest = trim_wrap_start(text);
    for (i, room) in widths.iter().enumerate() {
        if rest.is_empty() {
            return Some(lines);
        }
        let consumed = wrap_one_line_at(measure, *room, rest, size);
        if consumed == 0 {
            return None;
        }
        lines.push(trim_wrap_end(&rest[..consumed]).to_string());
        rest = trim_wrap_start(&rest[consumed..]);
        if !rest.is_empty() && rest.chars().all(|ch| ch == '\u{a0}') {
            rest = "";
        }
        if i + 1 == widths.len() && !rest.is_empty() {
            return None;
        }
    }
    if rest.is_empty() { Some(lines) } else { None }
}

fn rule6_band_lines_cap(line_budget: f64, pitch_pt: f64) -> usize {
    let candidates = ((line_budget - 1.0) / pitch_pt).floor().max(0.0) as usize;
    if candidates == 1 && line_budget < pitch_pt + 1.0 {
        0
    } else {
        candidates
    }
}

fn compose_rule6_cell_and_band(
    measure: &TextMeasure,
    print_floor_pt: f64,
    cell_room: Option<f64>,
    band_room: f64,
    full_val: &str,
    max_lines: usize,
) -> Rule6Composition {
    let Some(cr) = cell_room else {
        return Rule6Composition::Legacy;
    };
    if cr < 12.0 || max_lines == 0 {
        return Rule6Composition::Legacy;
    }
    let mut widths = vec![cr];
    widths.extend(std::iter::repeat_n(band_room, max_lines));
    let floor_pt = print_floor_pt.max(7.5);
    let mut hundredths = (850f64.max(floor_pt * 100.0)).round() as i64;
    let floor = (floor_pt * 100.0).round() as i64;
    while hundredths >= floor {
        let size = hundredths as f64 / 100.0;
        if let Some(lines) = wrap_lines_at(measure, &widths, full_val, size) {
            if lines.len() <= 1 {
                return Rule6Composition::CellOnly {
                    cell: lines.first().cloned().unwrap_or_default(),
                    size,
                };
            }
            return Rule6Composition::Split {
                cell: lines[0].clone(),
                band: lines[1..].join("\n"),
                band_lines: lines.len() - 1,
                size,
                truncated: false,
            };
        }
        hundredths -= 1;
    }

    let size = floor_pt;
    let c1 = wrap_one_line_at(measure, cr, full_val, size);
    if c1 == 0 {
        return Rule6Composition::Legacy;
    }
    let cell = trim_wrap_end(&full_val[..c1]).to_string();
    if cell.is_empty() {
        return Rule6Composition::Legacy;
    }
    let mut rest = trim_wrap_start(&full_val[c1..]).to_string();
    let mut band_lines = Vec::new();
    for line_no in 0..max_lines {
        if rest.is_empty() {
            break;
        }
        if line_no + 1 == max_lines {
            let consumed = wrap_one_line_at(measure, band_room, &rest, size);
            let fits = consumed >= trim_wrap_end(&rest).len();
            if fits {
                band_lines.push(trim_wrap_end(&rest).to_string());
                rest.clear();
            } else {
                let Some(trunc) =
                    truncate_with_ellipsis_mode(measure, band_room, &rest, size, true)
                else {
                    return Rule6Composition::Legacy;
                };
                band_lines.push(trunc);
            }
            break;
        }
        let consumed = wrap_one_line_at(measure, band_room, &rest, size);
        if consumed == 0 {
            return Rule6Composition::Legacy;
        }
        band_lines.push(trim_wrap_end(&rest[..consumed]).to_string());
        rest = trim_wrap_start(&rest[consumed..]).to_string();
    }
    if band_lines.is_empty() {
        return Rule6Composition::Legacy;
    }
    Rule6Composition::Split {
        cell,
        band: band_lines.join("\n"),
        band_lines: band_lines.len(),
        size,
        truncated: !rest.is_empty(),
    }
}

fn value_cell_geometry(page: &FilledPage) -> Vec<(String, f64, f64, f64, f64)> {
    page.cells
        .iter()
        .filter(|cell| !cell.cell.inputs.is_empty() || !cell.cell.comb_slots.is_empty())
        .map(|cell| {
            (
                cell.cell.id.clone(),
                cell.cell.x,
                cell.cell.y,
                cell.cell.w,
                cell.cell.h,
            )
        })
        .collect()
}

fn row_bottom_frame_line_y(page: &FilledPage, x0: f64, x1: f64, after_y: f64) -> Option<f64> {
    let mut best = None;
    for rule in &page.rules {
        let RuleData::Rect(rect) = rule else {
            continue;
        };
        let spans_row = rect.w >= (x1 - x0) * 0.8 && rect.x <= x0 + 2.0 && rect.h <= 2.0;
        if spans_row && rect.y > after_y + 0.1 && rect.y <= after_y + 8.0 {
            best = Some(best.map_or(rect.y, |old: f64| old.min(rect.y)));
        }
    }
    best
}

fn rule6_band_width(x0: f64, x1: f64) -> f64 {
    (x1 - x0 - 3.0).max(10.0)
}

fn rule6_place_band(
    x0: f64,
    x1_full: f64,
    base_cut_y: f64,
    cell_id: &str,
    value_cells: &[(String, f64, f64, f64, f64)],
) -> (f64, f64) {
    let mut x1 = x1_full;
    let mut cut_y = base_cut_y;
    for _ in 0..8 {
        let mut narrow = None;
        let mut move_below = None;
        for (id, left, top, _width, height) in value_cells {
            if id == cell_id {
                continue;
            }
            let bottom = top + height;
            if *top >= cut_y - 0.05 || bottom - (cut_y + 0.5) <= 0.05 {
                continue;
            }
            let limit = *left;
            if *left > x0 + 1.0 && rule6_band_width(x0, limit) >= RULE6_BAND_FLOOR_PT {
                narrow = Some(narrow.map_or(limit, |n: f64| n.min(limit)));
            } else {
                move_below = Some(move_below.map_or(bottom, |m: f64| m.max(bottom)));
            }
        }
        if let Some(bottom) = move_below {
            cut_y = bottom + 0.5;
            continue;
        }
        if let Some(limit) = narrow
            && limit < x1 - 0.05
        {
            x1 = limit;
            continue;
        }
        break;
    }
    (x1, cut_y)
}

fn input_room(cell: &CellData, input: &InputData) -> f64 {
    cell.w - input.inset[3] - input.inset[1]
}

fn input_column(cell: &CellData, input: Option<&InputData>) -> Option<(f64, f64)> {
    let input = input?;
    Some((
        cell.x + input.inset[3],
        (cell.w - input.inset[3] - input.inset[1]).max(0.0),
    ))
}

fn first_input(cell: &CellData) -> Option<&InputData> {
    cell.inputs
        .first()
        .or_else(|| cell.comb_slots.iter().find_map(|slot| slot.input.as_ref()))
}

fn replace_cell_text_run(cell: &mut FilledCell, text: &str, size: f64) {
    let size = html_font_size(size);
    if let Some(run) = cell.runs.first_mut() {
        run.text.text = text.to_string();
        run.text.size = size;
        run.text.line_height = 0.0;
    } else if let Some(input) = first_input(&cell.cell) {
        let box_x = cell.cell.x + input.inset[3];
        let box_y = cell.cell.y + input.inset[0];
        let box_w = (cell.cell.w - input.inset[3] - input.inset[1]).max(1.0);
        let box_h = (cell.cell.h - input.inset[0] - input.inset[2]).max(1.0);
        cell.runs.push(FilledTextRun {
            backing: None,
            input_id: (!input.id.is_empty()).then(|| input.id.clone()),
            slot_index: None,
            text: TextData {
                source_index: input.source_index,
                id: String::new(),
                text: text.to_string(),
                x: box_x,
                y: box_y,
                w: box_w,
                h: box_h,
                face: input.style.face.clone(),
                size,
                weight: input.style.weight,
                italic: input.style.italic,
                colour: input.style.colour.clone(),
                align: input.style.align,
                anchor: TextAnchor::Middle,
                anchor_y: box_y + box_h / 2.0,
                pivot: [box_w / 2.0, box_h / 2.0],
                transform: crate::model::IDENTITY_MATRIX,
                letter_spacing: input.style.letter_spacing,
                word_spacing: 0.0,
                line_height: 0.0,
                wrap: input.style.wrap,
                clip: true,
                font_fallback: false,
            },
        });
    }
}

fn global_page_number(data: &SheetData, paper_index: usize, page_index: usize) -> usize {
    data.papers
        .iter()
        .take(paper_index)
        .map(|paper| paper.pages.len())
        .sum::<usize>()
        + page_index
        + 1
}

#[allow(clippy::too_many_arguments)]
fn update_entry(
    entries: &mut Vec<TruncatedEntry>,
    data: &SheetData,
    paper_index: usize,
    page_index: usize,
    r6: &Rule6FieldData,
    full_text: &str,
    rendered_text: &str,
    truncated: bool,
    size: f64,
    fallback_label: &str,
) {
    if truncated {
        if let Some(entry) = entries
            .iter_mut()
            .find(|entry| entry.writer_key == r6.writer_key)
        {
            entry.original_text = full_text.to_string();
            entry.rendered_text = rendered_text.to_string();
            entry.kind = TruncationKind::Truncated;
            entry.font_size_pt = html_font_size(size);
        } else {
            entries.push(TruncatedEntry {
                writer_key: r6.writer_key.clone(),
                page_number: global_page_number(data, paper_index, page_index),
                label: fallback_label.to_string(),
                original_text: full_text.to_string(),
                rendered_text: rendered_text.to_string(),
                kind: TruncationKind::Truncated,
                font_size_pt: html_font_size(size),
            });
        }
    } else {
        entries.retain(|entry| entry.writer_key != r6.writer_key);
    }
}

fn collect_insertions(
    data: &SheetData,
    paper_index: usize,
    page_index: usize,
    page: &mut FilledPage,
    layout: &Rule6PageLayoutData,
    fields: &BTreeMap<String, String>,
    entries: &mut Vec<TruncatedEntry>,
) -> Vec<Rule6Insertion> {
    let mut insertions = Vec::new();
    let mut cell_only_rewrites = Vec::new();
    let value_cells = value_cell_geometry(page);
    let pitch_pt = RULE6_PITCH_PT;
    let min_cut = layout
        .rule6_fields
        .iter()
        .map(|field| field.insert_after_y)
        .fold(f64::INFINITY, f64::min);
    let trailing_budget = (layout
        .bands
        .iter()
        .filter(|band| band.kind == "trailing_space")
        .map(|band| (band.y1 - band.y0).max(0.0))
        .sum::<f64>()
        - 4.0)
        .max(0.0);
    let elastic_budget: f64 = layout
        .bands
        .iter()
        .filter(|band| band.kind == "elastic_box" && band.y0 >= min_cut - 0.5)
        .filter_map(|band| {
            band.min_height_pt
                .map(|mh| (band.y1 - band.y0 - mh).max(0.0))
        })
        .sum();
    let mut line_budget = trailing_budget + elastic_budget;

    for r6 in &layout.rule6_fields {
        let Some(raw_val) = fields
            .get(&r6.writer_key)
            .map(|value| value.trim())
            .filter(|value| !value.is_empty())
        else {
            continue;
        };
        // The writer composes the raw print-map value. Its initial cell fill
        // may upper-case that value for print, but the Rule 6 rewrite (when
        // a band is inserted) carries the raw composition text.
        let full_val = raw_val;
        let Some(cell_index) = page
            .cells
            .iter()
            .position(|cell| cell.cell.id == r6.cell_id)
        else {
            continue;
        };
        let (cell_data, input, had_font_fit) = {
            let cell = &page.cells[cell_index];
            let input = first_input(&cell.cell).cloned();
            let had_font_fit = input.as_ref().is_some_and(|input| {
                cell.runs.iter().any(|run| {
                    !run.text.text.is_empty()
                        && run.text.size + 0.005 < default_input_size(data, input)
                })
            });
            (cell.cell.clone(), input, had_font_fit)
        };
        let had_truncation = entries
            .iter()
            .any(|entry| entry.writer_key == r6.writer_key);
        if !had_font_fit && !had_truncation {
            continue;
        }
        let measure = measure_for_input(data, input.as_ref());

        let row_right = value_cells
            .iter()
            .map(|(_, left, _, width, _)| left + width)
            .fold(r6.x1, f64::max);
        let frame_snap = row_bottom_frame_line_y(page, r6.x0, row_right, r6.insert_after_y)
            .or_else(|| {
                layout
                    .bands
                    .iter()
                    .find(|band| band.id == r6.band_id)
                    .and_then(|band| {
                        (band.y1 > r6.insert_after_y && (band.y1 - r6.insert_after_y) <= 6.0)
                            .then_some(band.y1)
                    })
            });
        let base_cut_y = frame_snap.unwrap_or(r6.insert_after_y);
        let (x1, cut_y) = rule6_place_band(r6.x0, r6.x1, base_cut_y, &r6.cell_id, &value_cells);

        let (mut row_x0, mut row_x1) = (r6.x0, x1);
        let mut greys = Vec::new();
        let same_row = |top: f64| (top - cell_data.y).abs() < 4.0;
        row_x0 = value_cells
            .iter()
            .filter(|(_, _, top, _, _)| same_row(*top))
            .map(|(_, left, _, _, _)| *left)
            .fold(row_x0, f64::min);
        row_x1 = value_cells
            .iter()
            .filter(|(_, _, top, _, _)| same_row(*top))
            .map(|(_, left, _, width, _)| left + width)
            .fold(row_x1, f64::max);
        let mut spans: Vec<(f64, f64)> = value_cells
            .iter()
            .filter(|(id, left, top, _, _)| {
                same_row(*top) && *id != r6.cell_id && *left > cell_data.x + cell_data.w - 2.0
            })
            .map(|(_, left, _, width, _)| (*left, *width))
            .collect();
        spans.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap());
        if let Some((first_left, _)) = spans.first().copied() {
            greys = vec![(first_left, (row_x1 - first_left).max(1.0))];
        }
        let mut grey_edges: Vec<f64> = spans.iter().map(|(left, _)| *left).collect();
        if let Some((left, width)) = spans.last() {
            grey_edges.push(left + width);
        }
        let row_cells_bottom = value_cells
            .iter()
            .filter(|(_, _, top, _, _)| same_row(*top))
            .map(|(_, _, top, _, height)| top + height)
            .fold(f64::NEG_INFINITY, f64::max);

        let text_right = greys.first().map(|(left, _)| left - 4.0).unwrap_or(row_x1);
        let room = shrunk_room(((text_right - row_x0) - 6.0).max(20.0));
        let cell_room = input
            .as_ref()
            .map(|input| shrunk_room(input_room(&cell_data, input)));
        let lines_cap = rule6_band_lines_cap(line_budget, pitch_pt);
        let cap = lines_cap.min(RULE6_MAX_BAND_LINES);
        let composed = compose_rule6_cell_and_band(
            &measure,
            print_floor_for_sheet(data),
            cell_room,
            room,
            full_val,
            cap,
        );
        if matches!(composed, Rule6Composition::Legacy) {
            continue;
        }
        // A cell-only rewrite is provisional while the scan is open: the
        // writer drops it when no insertion survives, but keeps it when any
        // other Rule 6 value inserts a band on the same page.
        let (cell_text, cell_size, band_parts) = match composed {
            Rule6Composition::CellOnly { cell, size } => {
                cell_only_rewrites.push((r6.cell_id.clone(), r6.writer_key.clone(), cell, size));
                continue;
            }
            Rule6Composition::Split {
                cell,
                band,
                band_lines,
                size,
                truncated,
            } => (cell, size, Some((band, band_lines, truncated))),
            Rule6Composition::Legacy => unreachable!(),
        };
        replace_cell_text_run(&mut page.cells[cell_index], &cell_text, cell_size);
        let Some((band_display, band_lines, band_truncated)) = band_parts else {
            continue;
        };
        let dh = (pitch_pt * band_lines as f64 + 1.0).max(pitch_pt + 1.0);
        line_budget -= dh;
        let (text_x, text_w) = input_column(&cell_data, input.as_ref())
            .map(|(x, w)| (x + 1.0, (w - 4.0).max(10.0)))
            .unwrap_or((r6.x0 + 1.5, 60.0));
        let rendered_official = format!("{cell_text}\n{band_display}");
        let fallback_label = printed_label_map(data)
            .get(&r6.cell_id)
            .map(|label| format_printed_label(label))
            .or_else(|| nearest_printed_caption(&page.captions, &cell_data))
            .unwrap_or_else(|| "Form entry".to_string());
        update_entry(
            entries,
            data,
            paper_index,
            page_index,
            r6,
            full_val,
            &rendered_official,
            band_truncated,
            cell_size,
            &fallback_label,
        );
        insertions.push(Rule6Insertion {
            cell_id: r6.cell_id.clone(),
            cut_y,
            dh,
            x0: row_x0,
            x1: row_x1,
            text_x,
            text_w,
            display: band_display,
            font_size_pt: cell_size,
            greys,
            grey_edges,
            row_cells_bottom,
        });
    }
    insertions.sort_by(|a, b| a.cut_y.total_cmp(&b.cut_y));
    // The HTML writer rewrites a cell-only composition as it scans, then
    // discards the whole rewritten page when no band insertion survives.
    // Once any insertion survives, those rewrites are part of the shifted
    // page, so keep them only at the same point in the decision.
    if !insertions.is_empty() {
        for (cell_id, writer_key, text, size) in cell_only_rewrites {
            if let Some(cell) = page.cells.iter_mut().find(|cell| cell.cell.id == cell_id) {
                replace_cell_text_run(cell, &text, size);
            }
            entries.retain(|entry| entry.writer_key != writer_key);
        }
    }
    insertions
}

fn rule6_delta_top(
    y: f64,
    insertions: &[Rule6Insertion],
    elastic_cut_y: f64,
    elastic_shrink: f64,
) -> f64 {
    let mut delta = 0.0;
    for insertion in insertions {
        if y >= insertion.cut_y - 0.5 {
            delta += insertion.dh;
        }
    }
    if elastic_shrink > 0.0 && y >= elastic_cut_y - 0.5 {
        delta -= elastic_shrink;
    }
    delta
}

fn rule6_delta_bot(
    y_top: f64,
    y_bot: f64,
    insertions: &[Rule6Insertion],
    elastic_cut_y: f64,
    elastic_shrink: f64,
) -> f64 {
    let mut delta = 0.0;
    for insertion in insertions {
        if y_top >= insertion.cut_y - 0.5 || y_bot > insertion.cut_y + 1.5 {
            delta += insertion.dh;
        }
    }
    if elastic_shrink > 0.0 && (y_top >= elastic_cut_y - 0.5 || y_bot > elastic_cut_y + 1.5) {
        delta -= elastic_shrink;
    }
    delta
}

fn comb_cells(page: &FilledPage) -> Vec<(f64, f64, f64, f64)> {
    page.cells
        .iter()
        .filter(|cell| cell.cell.comb.is_some() || !cell.cell.comb_slots.is_empty())
        .map(|cell| (cell.cell.x, cell.cell.w, cell.cell.y, cell.cell.h))
        .collect()
}

fn is_comb_tick(comb_cells: &[(f64, f64, f64, f64)], x: f64, y: f64, h: f64) -> bool {
    h < 20.0
        && comb_cells.iter().any(|&(left, width, top, height)| {
            x > left + 3.0 && x < left + width - 3.0 && y < top + height - 0.5 && y + h > top + 0.5
        })
}

fn shift_rect(
    rect: &mut RectRule,
    insertions: &[Rule6Insertion],
    elastic_cut_y: f64,
    elastic_shrink: f64,
    verticals: &[(f64, f64, f64, f64)],
    comb_cells: &[(f64, f64, f64, f64)],
) {
    let x = rect.x;
    let y = rect.y;
    let w = rect.w;
    let h = rect.h;
    let in_input_column = insertions.iter().any(|ins| {
        h <= 1.6
            && x >= ins.text_x - 0.75
            && x + w <= ins.text_x + ins.text_w + 1.5
            && y > ins.cut_y - 8.0
            && y <= ins.cut_y + 0.75
    });
    let (d_top, mut d_bot) = if in_input_column {
        (0.0, 0.0)
    } else {
        (
            rule6_delta_top(y, insertions, elastic_cut_y, elastic_shrink),
            rule6_delta_bot(y, y + h, insertions, elastic_cut_y, elastic_shrink),
        )
    };
    if w <= 1.6 {
        let inside_comb = is_comb_tick(comb_cells, x, y, h);
        if inside_comb {
            d_bot = d_top;
        } else if h >= 3.0 {
            let continues_below = |x: f64, cut: f64| {
                verticals
                    .iter()
                    .any(|&(vx, vy, _vw, _vh)| (vx - x).abs() <= 1.0 && (vy - cut).abs() <= 0.75)
            };
            for insertion in insertions {
                if ((y + h) - insertion.cut_y).abs() <= 0.75 && continues_below(x, insertion.cut_y)
                {
                    d_bot += insertion.dh;
                }
            }
        }
    }
    if w > 1.6 {
        d_bot = d_top;
    }

    let tick_clip = w <= 1.6 && is_comb_tick(comb_cells, x, y, h);
    let strip_clip = |new_y: f64, new_h: f64| -> f64 {
        if !tick_clip {
            return new_h;
        }
        let mut clipped = new_h;
        let mut prior = 0.0;
        for insertion in insertions {
            let strip_top = insertion.cut_y + prior;
            let strip_bottom = strip_top + insertion.dh;
            if new_y < strip_top - 0.05
                && new_y + clipped > strip_top + 0.05
                && new_y + clipped < strip_bottom + 0.05
            {
                clipped = (strip_top - new_y).max(0.1);
            }
            prior += insertion.dh;
        }
        clipped
    };

    if d_top.abs() > 1e-4 || (d_bot - d_top).abs() > 1e-4 {
        let new_y = y + d_top;
        let new_h = strip_clip(new_y, (h + d_bot - d_top).max(0.1));
        rect.y = new_y;
        rect.h = new_h;
    } else {
        let clipped = strip_clip(y, h);
        if (clipped - h).abs() > 1e-4 {
            rect.h = clipped;
        }
    }
}

fn shift_text(
    text: &mut TextData,
    insertions: &[Rule6Insertion],
    elastic_cut_y: f64,
    elastic_shrink: f64,
) {
    let d_top = rule6_delta_top(text.y, insertions, elastic_cut_y, elastic_shrink);
    let d_bot = rule6_delta_bot(
        text.y,
        text.y + text.h,
        insertions,
        elastic_cut_y,
        elastic_shrink,
    );
    if d_top.abs() > 1e-4 {
        text.y += d_top;
        text.anchor_y += d_top;
    }
    if (d_bot - d_top).abs() > 1e-4 {
        text.h = (text.h + d_bot - d_top).max(1.0);
    }
}

fn shift_cell_contents(cell: &mut FilledCell, d_top: f64, d_bottom_delta: f64) {
    if let Some(hit) = &mut cell.cell.hit_box {
        hit.y += d_top;
        hit.h = (hit.h + d_bottom_delta).max(1.0);
    }
    for slot in &mut cell.cell.comb_slots {
        slot.y += d_top;
    }
    for run in &mut cell.runs {
        if let Some(backing) = &mut run.backing {
            backing.y += d_top;
        }
        run.text.y += d_top;
        run.text.anchor_y += d_top;
        // A comb digit box is fixed-height inside the outer cell; only a
        // plain inset input stretches when the outer cell spans a cut.
        if run.slot_index.is_none() && d_bottom_delta.abs() > 1e-4 {
            run.text.h = (run.text.h + d_bottom_delta).max(1.0);
        }
    }
}

fn append_rect(page: &mut FilledPage, x: f64, y: f64, w: f64, h: f64, fill: &str) {
    page.rules.push(RuleData::Rect(RectRule {
        x,
        y,
        w,
        h,
        fill: fill.to_string(),
        stroke: String::new(),
        stroke_width: 0.0,
        matrix: crate::model::IDENTITY_MATRIX,
    }));
}

#[allow(clippy::too_many_arguments)]
fn generated_band_run(
    ins: &Rule6Insertion,
    input: Option<&InputData>,
    word_spacing: f64,
    text: &str,
    x: f64,
    y: f64,
    w: f64,
    h: f64,
) -> FilledTextRun {
    let face = input.map_or("Arimo".to_string(), |input| input.style.face.clone());
    FilledTextRun {
        backing: None,
        input_id: None,
        slot_index: None,
        text: TextData {
            source_index: None,
            id: String::new(),
            text: text.to_string(),
            x,
            y,
            w,
            h,
            face,
            size: html_font_size(ins.font_size_pt),
            weight: 400,
            italic: false,
            colour: "#000000".to_string(),
            align: TextAlign::Left,
            anchor: TextAnchor::Middle,
            anchor_y: y + h / 2.0,
            pivot: [w / 2.0, h / 2.0],
            transform: crate::model::IDENTITY_MATRIX,
            letter_spacing: 0.0,
            word_spacing,
            line_height: 0.0,
            wrap: false,
            clip: true,
            font_fallback: false,
        },
    }
}

fn shift_page_and_insert_rule6(
    page: &mut FilledPage,
    insertions: &[Rule6Insertion],
    word_spacing: f64,
    elastic_cut_y: f64,
    elastic_shrink: f64,
) {
    if insertions.is_empty() {
        return;
    }
    let mut verticals = Vec::new();
    for rule in &page.rules {
        if let RuleData::Rect(rect) = rule
            && rect.w <= 1.6
            && rect.h >= 3.0
        {
            verticals.push((rect.x, rect.y, rect.w, rect.h));
        }
    }
    let combs = comb_cells(page);
    for rule in &mut page.rules {
        if let RuleData::Rect(rect) = rule {
            shift_rect(
                rect,
                insertions,
                elastic_cut_y,
                elastic_shrink,
                &verticals,
                &combs,
            );
        }
    }
    for caption in &mut page.captions {
        shift_text(caption, insertions, elastic_cut_y, elastic_shrink);
    }
    for cell in &mut page.cells {
        let y = cell.cell.y;
        let h = cell.cell.h;
        let d_top = rule6_delta_top(y, insertions, elastic_cut_y, elastic_shrink);
        let d_bot = rule6_delta_bot(y, y + h, insertions, elastic_cut_y, elastic_shrink);
        if d_top.abs() > 1e-4 {
            cell.cell.y += d_top;
        }
        let bottom_delta = d_bot - d_top;
        if bottom_delta.abs() > 1e-4 {
            cell.cell.h = (h + bottom_delta).max(1.0);
        }
        shift_cell_contents(cell, d_top, bottom_delta);
    }

    let mut prior_dh = 0.0;
    for ins in insertions {
        let y = ins.cut_y + prior_dh;
        let snap = |edge: f64, right: bool| -> f64 {
            verticals
                .iter()
                .filter(|&(_, vy, _, vh)| {
                    *vh >= 8.0 && *vy < ins.cut_y + ins.dh && *vy + *vh > ins.cut_y
                })
                .map(|&(vx, _, vw, _)| if right { vx + vw } else { vx })
                .filter(|candidate| (candidate - edge).abs() <= 1.2)
                .min_by(|a, b| (a - edge).abs().partial_cmp(&(b - edge).abs()).unwrap())
                .unwrap_or(edge)
        };
        let x0 = snap(ins.x0, false);
        let x1 = snap(ins.x1, true);
        let width = (x1 - x0).max(10.0);
        let height = ins.dh;
        append_rect(
            page,
            x0 + 1.0,
            y + 0.25,
            (width - 2.0).max(1.0),
            (height - 0.5).max(1.0),
            "#ffffff",
        );
        for (gx, gw) in &ins.greys {
            append_rect(
                page,
                gx + 0.5,
                y + 0.25,
                (gw - 1.0).max(1.0),
                (height - 0.5).max(1.0),
                "#d9d9d9",
            );
        }
        for edge_x in &ins.grey_edges {
            if let Some(&(vx, _, vw, _)) = verticals.iter().find(|&&(vx, vy, vw, vh)| {
                *edge_x >= vx - 1.0
                    && *edge_x <= vx + vw + 1.0
                    && vy <= ins.cut_y + 1.0
                    && vy + vh >= ins.cut_y - 1.0
            }) {
                append_rect(page, vx, y, vw, height, "#000000");
            }
        }
        append_rect(page, x0, y, width, 0.5, "#000000");
        append_rect(page, x0, y + height - 0.5, width, 0.5, "#000000");
        append_rect(page, x0, y, 1.2, height, "#000000");
        append_rect(page, x1 - 1.2, y, 1.2, height, "#000000");

        let lift = ins.row_cells_bottom - (ins.cut_y + 0.5);
        let pad = if lift > 0.0 && lift <= 2.0 { lift } else { 0.0 };
        let band_x = ins.x0 + 1.5;
        let band_y = y + 0.5 + pad;
        let text_right = ins
            .greys
            .first()
            .map(|(left, _)| left - 4.0)
            .unwrap_or(ins.x1);
        let text_width = (text_right - ins.x0 - 4.0).max(20.0);
        let input = page
            .cells
            .iter()
            .find(|cell| cell.cell.id == ins.cell_id)
            .and_then(|cell| first_input(&cell.cell).cloned());
        for (line_index, line) in ins.display.split('\n').enumerate() {
            let run_y = band_y + line_index as f64 * RULE6_PITCH_PT + 1.0;
            let run = generated_band_run(
                ins,
                input.as_ref(),
                word_spacing,
                line,
                band_x + 3.0,
                run_y,
                text_width.max(1.0),
                RULE6_PITCH_PT,
            );
            if let Some(cell) = page
                .cells
                .iter_mut()
                .find(|cell| cell.cell.id == ins.cell_id)
            {
                cell.runs.push(run);
            }
        }
        prior_dh += ins.dh;
    }
}

/// Apply every Rule 6 specify band declared by the committed page data.
/// The raw print map is intentional: it is the same value the HTML writer's
/// composition reads, while the cell's own filled run may already have been
/// upper-cased for print.
pub(crate) fn apply_rule6_specify_bands(
    data: &SheetData,
    filled: &mut FilledSheet,
    fields: &BTreeMap<String, String>,
    entries: &mut Vec<TruncatedEntry>,
) {
    for paper_index in 0..data.papers.len() {
        for page_index in 0..data.papers[paper_index].pages.len() {
            let Some(layout) = data.papers[paper_index].pages[page_index]
                .rule6_layout
                .clone()
            else {
                continue;
            };
            if layout.rule6_fields.is_empty() {
                continue;
            }
            let page = &mut filled.papers[paper_index].pages[page_index];
            let insertions = collect_insertions(
                data,
                paper_index,
                page_index,
                page,
                &layout,
                fields,
                entries,
            );
            if insertions.is_empty() {
                continue;
            }
            let total_dh: f64 = insertions.iter().map(|insertion| insertion.dh).sum();
            let trailing_room = (layout
                .bands
                .iter()
                .filter(|band| band.kind == "trailing_space")
                .map(|band| (band.y1 - band.y0).max(0.0))
                .sum::<f64>()
                - 4.0)
                .max(0.0);
            let last_cut = insertions.last().map_or(0.0, |insertion| insertion.cut_y);
            let (elastic_cut_y, elastic_shrink) = if total_dh > trailing_room {
                let needed = total_dh - trailing_room;
                layout
                    .bands
                    .iter()
                    .find(|band| band.kind == "elastic_box" && band.y0 >= last_cut - 0.5)
                    .and_then(|elastic| {
                        let min_h = elastic.min_height_pt?;
                        let available = (elastic.y1 - elastic.y0 - min_h).max(0.0);
                        let shrink = needed.min(available);
                        (shrink > 0.1).then_some((elastic.y0 + min_h, shrink))
                    })
                    .unwrap_or((f64::INFINITY, 0.0))
            } else {
                (f64::INFINITY, 0.0)
            };
            shift_page_and_insert_rule6(
                page,
                &insertions,
                word_spacing_for_slug(&data.slug),
                elastic_cut_y,
                elastic_shrink,
            );
        }
    }
}
