//! Conversion of the frozen HTML sheets into committed [`SheetData`].
//!
//! This module is compile-time optional because it is generation tooling, not
//! part of the runtime print path. It keeps the HTML parser byte-for-byte in
//! `sheetdoc.rs` so the committed data can be compared against the HTML oracle
//! while that oracle still exists.

use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use serde::Deserialize;
use serde_json::Value;

use crate::SheetDataError;
use crate::bands::*;
use crate::derived::*;
use crate::model::*;
use crate::ops::{PAPER_HEIGHT_PT, PAPER_WIDTH_PT};

mod drawn_boxes;
mod lines;
pub mod sheetdoc;

use sheetdoc::{
    SheetDoc, attr, attrs, decls, font_weight, padding_box, parse_box, parse_line_height, pt,
    resolve_family, sheet_css, white_space_wraps,
};

fn conversion_error(message: impl Into<String>) -> SheetDataError {
    SheetDataError::Validation(message.into())
}

/// Zero-based source positions of rendered caption and field-value elements.
/// Inputs inside `<template>` row prototypes are skipped: a template is not a
/// rendered source element. The frozen sheet replaces inputs with spans in
/// place, so this input-document ordering is the printed document ordering.
fn scan_source_order(html: &str) -> Result<BTreeMap<String, u32>, SheetDataError> {
    let mut order = BTreeMap::new();
    let mut next = 0u32;
    let mut template_depth = 0usize;
    let mut rest = html;
    while let Some(at) = rest.find('<') {
        let after = &rest[at..];
        let Some(end) = after.find('>') else {
            break;
        };
        let tag = &after[..=end];
        rest = &after[end + 1..];
        if tag.starts_with("<script") {
            let Some(close) = rest.find("</script>") else {
                break;
            };
            rest = &rest[close + "</script>".len()..];
            continue;
        }
        if tag.starts_with("<template") {
            template_depth += 1;
            continue;
        }
        if tag.starts_with("</template") {
            template_depth = template_depth.saturating_sub(1);
            continue;
        }
        if template_depth > 0 || tag.starts_with("</") || tag.starts_with("<!") {
            continue;
        }
        let list = attrs(tag);
        let classes: Vec<_> = attr(&list, "class")
            .unwrap_or_default()
            .split_whitespace()
            .collect();
        let is_caption = tag.starts_with("<div") && classes.contains(&"t");
        let is_field_input = tag.starts_with("<input") && classes.contains(&"fi");
        if !is_caption && !is_field_input {
            continue;
        }
        let id = attr(&list, "id").unwrap_or_default();
        if id.is_empty() {
            return Err(conversion_error(
                "rendered caption or field input without an id",
            ));
        }
        if order.insert(id.to_string(), next).is_some() {
            return Err(conversion_error(format!(
                "duplicate rendered text element id {id}"
            )));
        }
        next = next
            .checked_add(1)
            .ok_or_else(|| conversion_error("too many rendered text elements"))?;
    }
    Ok(order)
}

fn source_index(
    order: &BTreeMap<String, u32>,
    id: &str,
    context: &str,
) -> Result<u32, SheetDataError> {
    order.get(id).copied().ok_or_else(|| {
        conversion_error(format!(
            "{context}: rendered text element {id} has no source order"
        ))
    })
}

#[derive(Deserialize)]
struct Rule6LayoutScriptDoc {
    pages: Vec<Rule6LayoutScriptPage>,
}

#[derive(Deserialize)]
struct Rule6LayoutScriptPage {
    page: usize,
    bands: Vec<Rule6LayoutScriptBand>,
    #[serde(default)]
    rule6_fields: Vec<Rule6LayoutScriptField>,
}

#[derive(Deserialize)]
struct Rule6LayoutScriptBand {
    id: String,
    kind: String,
    y0: f64,
    y1: f64,
    min_height_pt: Option<f64>,
}

#[derive(Deserialize)]
struct Rule6LayoutScriptField {
    writer_key: String,
    cell_id: String,
    band_id: String,
    insert_after_y: f64,
    x0: f64,
    x1: f64,
}

/// Parse the writer's raw `formgen-page-layout` script. Conversion must use
/// `input_html`, not the staticized print HTML: staticizing strips every
/// script block. Only the fields consumed by the Rule 6 writer are committed;
/// the script's drawing inventories stay derivable from the sheet geometry.
fn scan_rule6_layouts(
    input_html: &str,
) -> Result<BTreeMap<usize, Rule6PageLayoutData>, SheetDataError> {
    const START_TAG: &str = "<script type=\"application/json\" id=\"formgen-page-layout\">";
    let mut starts = input_html.match_indices(START_TAG);
    let Some((script_start, _)) = starts.next() else {
        return Ok(BTreeMap::new());
    };
    if starts.next().is_some() {
        return Err(conversion_error("duplicate formgen-page-layout script"));
    }
    let json_start = script_start + START_TAG.len();
    let Some(end) = input_html[json_start..].find("</script>") else {
        return Err(conversion_error("unterminated formgen-page-layout script"));
    };
    let script: Rule6LayoutScriptDoc =
        serde_json::from_str(&input_html[json_start..json_start + end]).map_err(|error| {
            conversion_error(format!("invalid formgen-page-layout JSON: {error}"))
        })?;
    let mut layouts = BTreeMap::new();
    for page in script.pages {
        if page.rule6_fields.is_empty() {
            continue;
        }
        let layout = Rule6PageLayoutData {
            page: u32::try_from(page.page)
                .map_err(|_| conversion_error("formgen-page-layout page exceeds u32"))?,
            bands: page
                .bands
                .into_iter()
                .map(|band| Rule6LayoutBandData {
                    id: band.id,
                    kind: band.kind,
                    y0: band.y0,
                    y1: band.y1,
                    min_height_pt: band.min_height_pt,
                })
                .collect(),
            rule6_fields: page
                .rule6_fields
                .into_iter()
                .map(|field| Rule6FieldData {
                    writer_key: field.writer_key,
                    cell_id: field.cell_id,
                    band_id: field.band_id,
                    insert_after_y: field.insert_after_y,
                    x0: field.x0,
                    x1: field.x1,
                })
                .collect(),
        };
        if layouts.insert(page.page, layout).is_some() {
            return Err(conversion_error(format!(
                "duplicate formgen-page-layout page {}",
                page.page
            )));
        }
    }
    Ok(layouts)
}

/// Convert `html` (already prepared, overridden and staticized) into static
/// sheet data. `writers` must be the merged writer-cells JSON for `slug`.
pub fn convert(
    slug: &str,
    html: &str,
    input_html: &str,
    writers: &Value,
) -> Result<SheetData, SheetDataError> {
    let writer_map = cell_writer_map(writers);
    let doc = sheetdoc::parse_with_writers(html, &writer_map);
    let mut writer_cells = writer_cells_data(slug, writers)?;
    let rule6_layouts = scan_rule6_layouts(input_html)?;
    let input_html = promote_empty_joined_cells(input_html, &writer_cells);
    let source_order = scan_source_order(&input_html)?;
    let (scanned, page_sizes) = scan_inputs(&input_html);
    let css = sheet_css(html);
    let mut bands = scan_bands(&input_html, &css)?;
    let join_contexts = cell_join_contexts(&writer_cells);
    let mut papers = Vec::new();
    let mut page_sequence = 0usize;
    for sheet in &doc.sheets {
        let mut pages = Vec::new();
        for page in &sheet.pages {
            page_sequence += 1;
            let global_page = page_sequence;
            let hitboxes: BTreeMap<_, _> = page
                .cells
                .iter()
                .map(|cell| (cell.id.as_str(), cell))
                .collect();
            let mut cells = Vec::new();
            for scanned_cell in scanned.iter().filter(|cell| cell.page == global_page) {
                let all_inputs: Vec<InputData> = scanned_cell
                    .inputs
                    .iter()
                    .map(|input| input_data(input, &css, &source_order))
                    .collect::<Result<_, _>>()?;
                let mut inputs: Vec<InputData> = scanned_cell
                    .inputs
                    .iter()
                    .zip(&all_inputs)
                    .filter(|(source, _)| source.slot_index.is_none())
                    .map(|(_, input)| input.clone())
                    .collect();
                inputs.sort_by(|a, b| a.id.cmp(&b.id));
                if join_contexts
                    .get(scanned_cell.id.as_str())
                    .is_some_and(|contexts| {
                        contexts
                            .iter()
                            .any(|(key, printed)| writer_right_aligns_cell(key, *printed))
                    })
                {
                    let value_padding = if has_preprinted_decimal_mark(page, scanned_cell) {
                        1.0
                    } else {
                        2.0
                    };
                    let static_right: BTreeMap<_, _> = scanned_cell
                        .inputs
                        .iter()
                        .filter(|source| source.slot_index.is_none())
                        .map(|source| (source.id.as_str(), padding_box(&source.style)[1]))
                        .collect();
                    for input in &mut inputs {
                        input.inset[1] += value_padding
                            - static_right.get(input.id.as_str()).copied().unwrap_or(0.0);
                    }
                }
                // A continuation-row template clones its static prototype row's
                // input geometry, including writer value padding.
                for (_, band) in bands
                    .iter_mut()
                    .filter(|(band_page, _)| *band_page == global_page as u32)
                {
                    if let Some(template) = band.template.as_mut() {
                        for template_cell in template
                            .cells
                            .iter_mut()
                            .filter(|cell| cell.id == scanned_cell.id)
                        {
                            for (template_input, static_input) in
                                template_cell.inputs.iter_mut().zip(&inputs)
                            {
                                template_input.inset = static_input.inset;
                            }
                        }
                    }
                }
                let hit = hitboxes.get(scanned_cell.id.as_str());
                let (hit_box, writer_key) = match hit {
                    Some(hit)
                        if (hit.x - scanned_cell.x).abs() > 0.001
                            || (hit.y - scanned_cell.y).abs() > 0.001
                            || (hit.w - scanned_cell.w).abs() > 0.001
                            || (hit.h - scanned_cell.h).abs() > 0.001 =>
                    {
                        (
                            Some(CellHitBox {
                                x: hit.x,
                                y: hit.y,
                                w: hit.w,
                                h: hit.h,
                            }),
                            hit.writer_key.clone(),
                        )
                    }
                    Some(hit) => (None, hit.writer_key.clone()),
                    None => (None, String::new()),
                };
                // The browser print path lays 2307's composed signature lines
                // out from the left edge even though the frozen input carries
                // a nominal centered-control style. Keep that value-placement
                // semantics in the committed input data.
                if matches!(
                    writer_key.as_str(),
                    "derived:payor_signature_line" | "derived:payee_signature_line"
                ) {
                    for input in &mut inputs {
                        input.style.align = TextAlign::Left;
                    }
                }
                cells.push(CellData {
                    id: scanned_cell.id.clone(),
                    writer_key,
                    field_name: scanned_cell.field_name.clone(),
                    field_kind: scanned_cell.field_kind.as_deref().map(field_kind),
                    x: scanned_cell.x,
                    y: scanned_cell.y,
                    w: scanned_cell.w,
                    h: scanned_cell.h,
                    hit_box,
                    inputs,
                    comb: comb_data(scanned_cell),
                    comb_slots: scanned_cell
                        .slots
                        .iter()
                        .map(|slot| {
                            let input = scanned_cell
                                .inputs
                                .iter()
                                .zip(&all_inputs)
                                .find(|(source, _)| source.slot_index == Some(slot.index))
                                .map(|(_, input)| input.clone());
                            CombSlotData {
                                index: slot.index as u32,
                                x: scanned_cell.x + slot.x,
                                y: scanned_cell.y + slot.y,
                                w: slot.w,
                                h: slot.h,
                                input,
                            }
                        })
                        .collect(),
                });
            }
            let next = source_order.values().max().map_or(0, |last| last + 1);
            drawn_boxes::place(slug, global_page, &mut cells, next)?;
            let mut rules: Vec<RuleData> = page.rules.iter().map(rule_data).collect();
            let captions: Vec<TextData> = page
                .texts
                .iter()
                .map(|text| text_data(text, &source_order))
                .collect::<Result<_, _>>()?;
            crate::ops::place_peso_strikes(&mut rules, &captions);
            crate::page_shape::close_frames(&mut rules);
            // A continuation-row template repeats its static row's slots.
            for id in
                crate::comb_marks::put_combs_on_drawn_marks(&mut cells, &rules, page.transform[0])
            {
                let Some(moved) = cells.iter().find(|cell| cell.id == id) else {
                    continue;
                };
                for (_, band) in bands
                    .iter_mut()
                    .filter(|(band_page, _)| *band_page == global_page as u32)
                {
                    let Some(template) = band.template.as_mut() else {
                        continue;
                    };
                    for template_cell in template.cells.iter_mut().filter(|cell| cell.id == id) {
                        template_cell.comb.clone_from(&moved.comb);
                        for (template_slot, slot) in
                            template_cell.comb_slots.iter_mut().zip(&moved.comb_slots)
                        {
                            template_slot.x = slot.x;
                            template_slot.w = slot.w;
                        }
                    }
                }
            }
            lines::as_bir_shows_them(slug, global_page, &mut rules);
            pages.push(FormPageData {
                width: page_sizes
                    .get(global_page.saturating_sub(1))
                    .map(|size| size.0)
                    .filter(|w| *w > 0.0)
                    .unwrap_or_else(|| page_width(page)),
                height: page_sizes
                    .get(global_page.saturating_sub(1))
                    .map(|size| size.1)
                    .filter(|h| *h > 0.0)
                    .unwrap_or_else(|| page_height(page)),
                transform: page.transform,
                rules,
                captions,
                cells,
                bands: bands
                    .iter()
                    .filter(|(band_page, _)| *band_page == global_page as u32)
                    .map(|(_, band)| band.clone())
                    .collect(),
                rule6_layout: rule6_layouts.get(&global_page).cloned(),
            });
        }
        papers.push(SheetPaperData {
            label: sheet.label.clone(),
            flow: sheet.flow,
            // The browser sheet is one point shorter than the physical page so
            // Chromium does not spill it onto a second page. The contract is
            // the physical A4 print target; page transforms already carry the
            // browser-fit geometry inside it.
            width: PAPER_WIDTH_PT,
            height: PAPER_HEIGHT_PT,
            content_bottom: sheet.content_bottom,
            pages,
        });
    }
    drop_header_only_pages(&mut papers, &mut writer_cells);
    Ok(SheetData {
        schema_version: SHEET_DATA_SCHEMA_VERSION,
        slug: slug.to_string(),
        form_id: writers
            .get("form_id")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string(),
        negative_style: negative_style(slug),
        papers,
        writer_cells,
    })
}

/// Takes out every page that carries nothing but its header, so it is neither
/// shown, printed nor counted, with the joins of its cells. A value that
/// printed nowhere else is named as not printed.
fn drop_header_only_pages(papers: &mut Vec<SheetPaperData>, cells: &mut WriterCellsData) {
    let mut dropped = BTreeSet::new();
    for paper in papers.iter_mut() {
        paper.pages.retain(|page| {
            let only_header = crate::page_shape::holds_only_its_header(page);
            if only_header {
                dropped.extend(page.cells.iter().map(|cell| cell.id.clone()));
            }
            !only_header
        });
    }
    if dropped.is_empty() {
        return;
    }
    papers.retain(|paper| !paper.pages.is_empty());
    let count = papers.len();
    for (index, paper) in papers.iter_mut().enumerate() {
        paper.label = format!("Page {} of {count}", index + 1);
    }
    let mut unprinted = Vec::new();
    cells.joins.retain_mut(|join| {
        join.html_ids.retain(|id| !dropped.contains(id));
        let prints = !join.html_ids.is_empty();
        if !prints {
            unprinted.push(join.writer_key.clone());
        }
        prints
    });
    cells
        .not_joined_cells
        .retain(|cell| !dropped.contains(&cell.html_id));
    if !unprinted.is_empty() {
        cells.not_joined.push(NotJoined {
            writer_keys: unprinted,
            reason: "the header of a page that carries nothing else, which is not printed"
                .to_string(),
        });
    }
}

/// Re-parse committed data into the oracle [`SheetDoc`] shape for parity tests.
/// Rules, captions and hit boxes round-trip exactly; input values are static
/// data and therefore do not appear as fields until the fill port creates them.
pub fn sheetdoc_from_data(data: &SheetData) -> SheetDoc {
    let mut sheets = Vec::new();
    for paper in &data.papers {
        let mut pages = Vec::new();
        for page in &paper.pages {
            pages.push(sheetdoc::FormPage {
                transform: page.transform,
                rules: page.rules.iter().map(legacy_rule).collect(),
                texts: page.captions.iter().map(legacy_text).collect(),
                fields: Vec::new(),
                cells: page
                    .cells
                    .iter()
                    .filter_map(|cell| {
                        if !cell.fillable() {
                            return None;
                        }
                        let hit = cell.hit_box.unwrap_or(CellHitBox {
                            x: cell.x,
                            y: cell.y,
                            w: cell.w,
                            h: cell.h,
                        });
                        (hit.w > 0.0 && hit.h > 0.0).then(|| sheetdoc::CellBox {
                            id: cell.id.clone(),
                            writer_key: cell.writer_key.clone(),
                            x: hit.x,
                            y: hit.y,
                            w: hit.w,
                            h: hit.h,
                        })
                    })
                    .collect(),
            });
        }
        sheets.push(sheetdoc::Sheet {
            label: paper.label.clone(),
            flow: paper.flow,
            width: paper.width,
            // The temporary HTML oracle sees the browser's spill-avoidance
            // content box, one point shorter than the physical paper carried
            // by the committed contract.
            height: if (paper.height - PAPER_HEIGHT_PT).abs() <= 0.01 {
                PAPER_HEIGHT_PT - 1.0
            } else {
                paper.height
            },
            pages,
            content_bottom: paper.content_bottom,
        });
    }
    SheetDoc {
        sheets,
        unread: None,
    }
}

fn page_width(page: &sheetdoc::FormPage) -> f64 {
    page.rules
        .iter()
        .map(|r| r.x + r.w)
        .chain(page.cells.iter().map(|c| c.x + c.w))
        .fold(0.0, f64::max)
}

fn page_height(page: &sheetdoc::FormPage) -> f64 {
    page.rules
        .iter()
        .map(|r| r.y + r.h)
        .chain(page.cells.iter().map(|c| c.y + c.h))
        .fold(0.0, f64::max)
}

fn rule_data(rule: &sheetdoc::Rule) -> RuleData {
    if rule.image {
        RuleData::Image(ImageRule {
            href: rule.href.clone(),
            x: rule.x,
            y: rule.y,
            w: rule.w,
            h: rule.h,
            matrix: rule.matrix,
        })
    } else if !rule.path.is_empty() {
        RuleData::Path(PathRule {
            d: rule.path.clone(),
            fill: rule.fill.clone(),
            stroke: rule.stroke.clone(),
            stroke_width: rule.stroke_width,
            fill_rule: rule.fill_rule.clone(),
            matrix: rule.matrix,
        })
    } else {
        RuleData::Rect(RectRule {
            x: rule.x,
            y: rule.y,
            w: rule.w,
            h: rule.h,
            fill: rule.fill.clone(),
            stroke: rule.stroke.clone(),
            stroke_width: rule.stroke_width,
            matrix: rule.matrix,
        })
    }
}

fn legacy_rule(rule: &RuleData) -> sheetdoc::Rule {
    match rule {
        RuleData::Rect(rule) => sheetdoc::Rule {
            image: false,
            x: rule.x,
            y: rule.y,
            w: rule.w,
            h: rule.h,
            fill: rule.fill.clone(),
            href: String::new(),
            path: String::new(),
            stroke: rule.stroke.clone(),
            stroke_width: rule.stroke_width,
            fill_rule: String::new(),
            matrix: rule.matrix,
        },
        RuleData::Path(rule) => sheetdoc::Rule {
            image: false,
            x: 0.0,
            y: 0.0,
            w: 0.0,
            h: 0.0,
            fill: rule.fill.clone(),
            href: String::new(),
            path: rule.d.clone(),
            stroke: rule.stroke.clone(),
            stroke_width: rule.stroke_width,
            fill_rule: rule.fill_rule.clone(),
            matrix: rule.matrix,
        },
        RuleData::Image(rule) => sheetdoc::Rule {
            image: true,
            x: rule.x,
            y: rule.y,
            w: rule.w,
            h: rule.h,
            fill: String::new(),
            href: rule.href.clone(),
            path: String::new(),
            stroke: String::new(),
            stroke_width: 0.0,
            fill_rule: String::new(),
            matrix: rule.matrix,
        },
    }
}

/// The alphabetic baseline of a caption line box from the frozen fonts' hhea
/// metrics, reproducing the print engine's integer CSS-pixel rounding.
fn caption_baseline_y(face: &str, size: f64, line_height: f64, line_box_top: f64) -> f64 {
    let (ascent, descent, units) = match face {
        "Tinos" => (1825.0, 443.0, 2048.0),
        _ => (1854.0, 434.0, 2048.0),
    };
    let size_px = size * 4.0 / 3.0;
    let line_px = line_height * 4.0 / 3.0;
    let ascent_px = (ascent / units * size_px).round();
    let descent_px = (descent / units * size_px).round();
    let baseline_px = ((line_px - (ascent_px + descent_px)) / 2.0 + ascent_px).floor();
    line_box_top + baseline_px * 0.75
}

fn text_data(
    text: &sheetdoc::Text,
    source_order: &BTreeMap<String, u32>,
) -> Result<TextData, SheetDataError> {
    Ok(TextData {
        id: text.id.clone(),
        source_index: Some(source_index(source_order, &text.id, "caption")?),
        text: text.text.clone(),
        x: text.x,
        y: text.y,
        w: text.w,
        h: text.h,
        face: text.family.clone(),
        size: text.size,
        weight: text.weight,
        italic: text.italic,
        colour: text.color.clone(),
        align: match text.align {
            1 => TextAlign::Center,
            2 => TextAlign::Right,
            _ => TextAlign::Left,
        },
        anchor: TextAnchor::Baseline,
        anchor_y: caption_baseline_y(&text.family, text.size, text.line_height, text.y),
        pivot: text.origin,
        transform: text.transform,
        letter_spacing: text.letter_spacing,
        word_spacing: text.word_spacing,
        line_height: text.line_height,
        wrap: text.wrap,
        clip: false,
        font_fallback: text.font_fallback,
    })
}

fn legacy_text(text: &TextData) -> sheetdoc::Text {
    sheetdoc::Text {
        id: text.id.clone(),
        text: text.text.clone(),
        x: text.x,
        y: text.y,
        w: text.w,
        h: text.h,
        family: text.face.clone(),
        size: text.size,
        weight: text.weight,
        italic: text.italic,
        color: text.colour.clone(),
        align: match text.align {
            TextAlign::Left => 0,
            TextAlign::Center => 1,
            TextAlign::Right => 2,
            TextAlign::Justify => 0,
        },
        mid_y: text.y + text.line_height / 2.0,
        origin: text.pivot,
        transform: text.transform,
        letter_spacing: text.letter_spacing,
        word_spacing: text.word_spacing,
        line_height: text.line_height,
        wrap: text.wrap,
        font_fallback: text.font_fallback,
    }
}

fn negative_style(slug: &str) -> NegativeStyle {
    match slug {
        "1702mx-2018c" | "1702rt-2018c" | "1707a-2021" => NegativeStyle::Parentheses,
        _ => NegativeStyle::Minus,
    }
}

fn field_kind(kind: &str) -> FieldKind {
    if kind == "comb" {
        FieldKind::Comb
    } else {
        FieldKind::Text
    }
}

fn comb_data(cell: &ScannedCell) -> Option<CombData> {
    cell.comb_slots.map(|_| {
        let count = cell.slots.len() as u32;
        let mut advances: Vec<f64> = cell
            .slots
            .windows(2)
            .filter(|pair| (pair[1].y - pair[0].y).abs() <= 0.03)
            .map(|pair| pair[1].x - pair[0].x)
            .filter(|delta| delta.is_finite() && *delta > 0.0)
            .collect();
        advances.sort_by(f64::total_cmp);
        let pitch = if advances.is_empty() {
            cell.comb_pitch.unwrap_or(1.0)
        } else {
            let middle = advances.len() / 2;
            if advances.len() % 2 == 1 {
                advances[middle]
            } else {
                f64::midpoint(advances[middle - 1], advances[middle])
            }
        };
        CombData {
            capacity: count,
            slots: count,
            pitch,
        }
    })
}

/// Join targets by cell id, with the writer key and printed caption the HTML
/// writer uses to classify the value in that cell.
fn insert_join_context<'a>(
    out: &mut BTreeMap<String, Vec<(&'a str, Option<&'a str>)>>,
    cell: &str,
    key: &'a str,
    printed: Option<&'a str>,
) {
    let contexts = out.entry(cell.to_string()).or_default();
    if !contexts.iter().any(|(k, p)| *k == key && *p == printed) {
        contexts.push((key, printed));
    }
}

fn cell_join_contexts(
    writer_cells: &WriterCellsData,
) -> BTreeMap<String, Vec<(&str, Option<&str>)>> {
    let mut out: BTreeMap<String, Vec<(&str, Option<&str>)>> = BTreeMap::new();
    for join in &writer_cells.joins {
        for cell in &join.html_ids {
            insert_join_context(&mut out, cell, &join.writer_key, join.printed.as_deref());
        }
    }
    for join in &writer_cells.money_joins {
        for cells in &join.cells {
            insert_join_context(
                &mut out,
                &cells.peso_html_id,
                &join.writer_key,
                join.printed.as_deref(),
            );
            if let Some(cell) = &cells.cent_html_id {
                insert_join_context(&mut out, cell, &join.writer_key, join.printed.as_deref());
            }
            if let Some(cell) = &cells.decimal_html_id {
                insert_join_context(&mut out, cell, &join.writer_key, join.printed.as_deref());
            }
        }
    }
    for join in &writer_cells.peso_joins {
        for cell in &join.html_ids {
            insert_join_context(&mut out, cell, &join.writer_key, join.printed.as_deref());
        }
    }
    out
}

/// Whether the HTML writer takes the right-aligned numeric branch for this
/// joined cell. The value check is dynamic there; committed data encodes the
/// branch for the amount/quantity cells whose nonempty writer values are
/// numeric by contract. Rate cells take the centre branch instead.
fn writer_right_aligns_cell(key: &str, caption: Option<&str>) -> bool {
    !is_rate_cell(key, caption)
        && !is_non_numeric_writer_key(key)
        && (is_amount_typed_cell(key, caption) || is_quantity_typed_key(key))
}

/// Split a writer key at punctuation and camel/alphanumeric boundaries.
fn key_tokens(key: &str) -> Vec<String> {
    let mut tokens = Vec::new();
    let mut current = String::new();
    let mut previous = None::<char>;
    for ch in key.chars() {
        if !ch.is_ascii_alphanumeric() {
            if !current.is_empty() {
                tokens.push(current.to_ascii_lowercase());
                current.clear();
            }
            previous = None;
            continue;
        }
        let boundary = previous.is_some_and(|prev| {
            ((prev.is_ascii_lowercase() || prev.is_ascii_digit()) && ch.is_ascii_uppercase())
                || (prev.is_ascii_alphabetic() && ch.is_ascii_digit())
                || (prev.is_ascii_digit() && ch.is_ascii_alphabetic())
        });
        if boundary && !current.is_empty() {
            tokens.push(current.to_ascii_lowercase());
            current.clear();
        }
        current.push(ch);
        previous = Some(ch);
    }
    if !current.is_empty() {
        tokens.push(current.to_ascii_lowercase());
    }
    tokens
}

/// Keys whose values are text or alphanumeric identifiers even when their
/// printed caption also contains an amount word. Token matching avoids the
/// false positives of substring matching (`txtInputTax` contains `tin` only
/// across the `txt`/`Input` boundary).
fn is_non_numeric_writer_key(key: &str) -> bool {
    let tokens = key_tokens(key);
    let lower = key.to_ascii_lowercase();
    if lower
        .rsplit(':')
        .next()
        .unwrap_or(&lower)
        .starts_with("txtreceipt")
    {
        return true;
    }
    if lower.contains("officialreceiptnumber") {
        return false;
    }
    let quantity = tokens.iter().any(|token| {
        matches!(
            token.as_str(),
            "area"
                | "share"
                | "shares"
                | "qty"
                | "quantity"
                | "volume"
                | "metric"
                | "liter"
                | "gram"
                | "kilo"
                | "weight"
                | "installment"
                | "installments"
        )
    });
    tokens.iter().any(|token| {
        matches!(
            token.as_str(),
            "desc"
                | "description"
                | "nat"
                | "nature"
                | "name"
                | "addr"
                | "address"
                | "email"
                | "phone"
                | "title"
                | "taxpayer"
                | "tin"
                | "atc"
                | "code"
                | "zip"
                | "rdo"
                | "date"
                | "status"
                | "remarks"
                | "class"
                | "classification"
                | "location"
                | "particular"
                | "particulars"
                | "oct"
                | "tct"
                | "cct"
                | "bank"
                | "check"
                | "ror"
                | "drawee"
                | "kind"
                | "type"
                | "cert"
        ) || (!quantity && matches!(token.as_str(), "no" | "number"))
    })
}

fn path_bbox(path: &str) -> Option<(f64, f64, f64, f64)> {
    let mut numbers = Vec::new();
    let mut current = String::new();
    for ch in path.chars().chain(std::iter::once(' ')) {
        if ch.is_ascii_digit() || matches!(ch, '-' | '+' | '.') {
            current.push(ch);
        } else if !current.is_empty() {
            if let Ok(value) = current.parse::<f64>() {
                numbers.push(value);
            }
            current.clear();
        }
    }
    let xs: Vec<f64> = numbers.iter().step_by(2).copied().collect();
    let ys: Vec<f64> = numbers.iter().skip(1).step_by(2).copied().collect();
    if xs.is_empty() || ys.is_empty() {
        return None;
    }
    let min_x = xs.iter().copied().fold(f64::INFINITY, f64::min);
    let max_x = xs.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    let min_y = ys.iter().copied().fold(f64::INFINITY, f64::min);
    let max_y = ys.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    Some((min_x, max_x, min_y, max_y))
}

/// Whether the cell carries the sheet's own decimal point in the position
/// the HTML writer uses for split peso/centavo output. Those generated peso
/// values use 1 pt of right padding rather than the ordinary numeric 2 pt.
fn has_preprinted_decimal_mark(page: &sheetdoc::FormPage, cell: &ScannedCell) -> bool {
    if cell.w < 30.0 {
        return false;
    }
    let in_zone = |cx: f64, cy: f64| {
        let right_gap = (cell.x + cell.w) - cx;
        cx >= cell.x + cell.w * 0.5
            && cx <= cell.x + cell.w - 8.0
            && (8.0..=38.0).contains(&right_gap)
            && cy >= cell.y + cell.h * 0.35
            && cy <= cell.y + cell.h + 1.0
    };
    for text in &page.texts {
        if text.text.trim() == "." && in_zone(text.x + 1.0, text.y + 3.0) {
            return true;
        }
    }
    page.rules.iter().any(|rule| {
        let Some((x0, x1, y0, y1)) = (!rule.path.is_empty())
            .then(|| path_bbox(&rule.path))
            .flatten()
        else {
            return false;
        };
        let (width, height) = (x1 - x0, y1 - y0);
        (0.4..=4.0).contains(&width)
            && (0.4..=4.0).contains(&height)
            && in_zone((x0 + x1) / 2.0, (y0 + y1) / 2.0)
    })
}

/// Whether a writer key represents a currency/money amount field, ported from
/// the HTML writer's amount/quantity classification.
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

/// Whether a joined cell represents an amount, using the same caption
/// exclusions as the HTML writer.
fn is_amount_typed_cell(key: &str, caption: Option<&str>) -> bool {
    if let Some(caption) = caption {
        let pl = caption.to_ascii_lowercase();
        let words: Vec<&str> = pl
            .split(|c: char| !c.is_ascii_alphanumeric())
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
            if pl.contains(excluded_phrase) {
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
        if pl.ends_with(" year") {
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
        .any(|token| pl.contains(token));
    }
    is_amount_typed_key(key)
}

/// Whether a writer key represents a numeric quantity column that the HTML
/// writer right-aligns in plain cells.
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

/// Whether a joined cell is a rate box, which the HTML writer centres instead
/// of right-aligning as money.
fn is_rate_cell(key: &str, caption: Option<&str>) -> bool {
    if key.starts_with("derived:") {
        return false;
    }
    let Some(caption) = caption else {
        return false;
    };
    let key_lower = key.to_ascii_lowercase();
    let caption_lower = caption.to_ascii_lowercase();
    if [
        "export", "taxable", "due", "stock", "payment", "excise", "vat", "amount", "income",
    ]
    .iter()
    .any(|bad| key_lower.contains(bad))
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
    .any(|bad| caption_lower.contains(bad))
    {
        return false;
    }
    caption_lower.contains("tax rate")
        || caption_lower.contains("schedule 2 rate")
        || caption_lower.contains("schedule 3 rate")
        || caption_lower.ends_with(" rate")
}

fn input_data(
    input: &ScannedInput,
    css: &sheetdoc::SheetCss,
    source_order: &BTreeMap<String, u32>,
) -> Result<InputData, SheetDataError> {
    let style = &input.style;
    let fh = input
        .classes
        .iter()
        .find_map(|class| class.strip_prefix("fh"))
        .and_then(|n| n.parse::<u32>().ok())
        .and_then(|n| css.font_classes.get(&n).copied());
    let size = style
        .get("font-size")
        .map(|v| pt(v))
        .filter(|v| *v > 0.0)
        .or_else(|| fh.map(|f| f.0).filter(|v| *v > 0.0))
        .or_else(|| {
            css.field_base
                .get("font-size")
                .map(|v| pt(v))
                .filter(|v| *v > 0.0)
        })
        .unwrap_or(8.0);
    let line_height = style
        .get("line-height")
        .map(|v| parse_line_height(v, size))
        .filter(|v| *v > 0.0)
        .or_else(|| fh.map(|f| f.1).filter(|v| *v > 0.0))
        .unwrap_or(size * 1.2);
    Ok(InputData {
        id: input.id.clone(),
        source_index: if input.id.is_empty() {
            None
        } else {
            Some(source_index(source_order, &input.id, "input")?)
        },
        name: input.name.clone(),
        max_length: input.maxlength.map(|n| n as u32),
        inset: {
            let [pad_t, pad_r, pad_b, pad_l] = padding_box(&input.style);
            [
                input.inset[0] + pad_t,
                input.inset[1] + pad_r,
                input.inset[2] + pad_b,
                input.inset[3] + pad_l,
            ]
        },
        style: InputStyle {
            face: style
                .get("font-family")
                .map(|v| resolve_family(v))
                .or_else(|| css.field_base.get("font-family").map(|v| resolve_family(v)))
                .unwrap_or_else(|| "Arimo".to_string()),
            size,
            line_height,
            letter_spacing: style
                .get("letter-spacing")
                .map(|v| pt(v))
                .or_else(|| fh.map(|f| f.2))
                .unwrap_or(0.0),
            weight: font_weight(
                style
                    .get("font-weight")
                    .map(String::as_str)
                    .or(css.field_base.get("font-weight").map(String::as_str)),
            ),
            italic: style
                .get("font-style")
                .map(String::as_str)
                .or(css.field_base.get("font-style").map(String::as_str))
                .is_some_and(|v| v == "italic" || v == "oblique"),
            colour: style
                .get("color")
                .cloned()
                .or_else(|| css.field_base.get("color").cloned())
                .unwrap_or_else(|| "#000000".to_string()),
            align: if input.classes.iter().any(|class| class == "fc")
                || style.get("text-align").is_some_and(|v| v == "center")
            {
                TextAlign::Center
            } else if style.get("text-align").is_some_and(|v| v == "right") {
                TextAlign::Right
            } else {
                TextAlign::Left
            },
            wrap: white_space_wraps(
                style
                    .get("white-space")
                    .or_else(|| css.field_base.get("white-space"))
                    .map(String::as_str),
            ),
        },
    })
}

#[derive(Clone)]
struct ScannedInput {
    id: String,
    name: String,
    maxlength: Option<usize>,
    inset: [f64; 4],
    classes: Vec<String>,
    style: BTreeMap<String, String>,
    slot_index: Option<usize>,
}

impl fmt::Debug for ScannedInput {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ScannedInput")
            .field("id", &RedactedText(&self.id))
            .field("name", &RedactedText(&self.name))
            .field("maxlength", &self.maxlength)
            .field("inset", &self.inset)
            .field("classes", &self.classes.len())
            .field("style", &self.style.len())
            .field("slot_index", &self.slot_index)
            .finish()
    }
}

#[derive(Debug, Clone)]
struct ScannedSlot {
    index: usize,
    x: f64,
    y: f64,
    w: f64,
    h: f64,
}

#[derive(Clone)]
struct ScannedCell {
    page: usize,
    id: String,
    field_name: String,
    field_kind: Option<String>,
    x: f64,
    y: f64,
    w: f64,
    h: f64,
    comb_slots: Option<usize>,
    comb_pitch: Option<f64>,
    slots: Vec<ScannedSlot>,
    inputs: Vec<ScannedInput>,
}

impl fmt::Debug for ScannedCell {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ScannedCell")
            .field("page", &self.page)
            .field("id", &RedactedText(&self.id))
            .field("field_name", &RedactedText(&self.field_name))
            .field(
                "field_kind",
                &self
                    .field_kind
                    .as_deref()
                    .map(|kind| format!("<redacted len={}>", kind.chars().count())),
            )
            .field("x", &self.x)
            .field("y", &self.y)
            .field("w", &self.w)
            .field("h", &self.h)
            .field("comb_slots", &self.comb_slots)
            .field("comb_pitch", &self.comb_pitch)
            .field("slots", &self.slots)
            .field("inputs", &self.inputs)
            .finish()
    }
}

#[derive(Debug)]
struct OpenDiv {
    role: &'static str,
    cell: usize,
}

fn raw_input_names(html: &str) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    let mut rest = html;
    while let Some(at) = rest.find('<') {
        let after = &rest[at..];
        let Some(end) = after.find('>') else {
            break;
        };
        let tag = &after[..=end];
        if tag.starts_with("<input")
            && let Some(name) = attr(&attrs(tag), "name")
        {
            out.insert(name.to_string());
        }
        rest = &after[end + 1..];
    }
    out
}

/// Apply the print filler's empty-joined-cell promotion before scanning.
///
/// The upstream 1600WP sheet emits its Schedule 1.1 total cells as empty
/// label boxes; the HTML fill injects exactly this input shape at fill time.
/// The committed sheet must therefore carry those inputs without editing the
/// frozen HTML fixture. Text-like derived donor/estate joins are included for
/// the same reason the print engine inserts them into its text joins.
fn promote_empty_joined_cells<'a>(html: &'a str, writer_cells: &WriterCellsData) -> Cow<'a, str> {
    let mut targets = BTreeSet::new();
    for join in &writer_cells.joins {
        targets.extend(join.html_ids.iter().cloned());
    }
    for join in &writer_cells.derived_joins {
        if matches!(
            join.op,
            DerivedJoinOp::Key { .. } | DerivedJoinOp::Line { .. } | DerivedJoinOp::Concat { .. }
        ) {
            targets.insert(join.html_id.clone());
        }
    }
    let existing = raw_input_names(html);
    let missing: Vec<String> = targets
        .into_iter()
        .filter(|target| !existing.contains(target))
        .collect();
    if missing.is_empty() {
        return Cow::Borrowed(html);
    }
    let mut out = html.to_string();
    for html_id in missing {
        let needle = format!("<div id=\"{html_id}\"");
        let Some(start) = out.find(&needle) else {
            continue;
        };
        let Some(gt_rel) = out[start..].find('>') else {
            continue;
        };
        let open_end = start + gt_rel + 1;
        if !out[open_end..].starts_with("</div>") {
            continue;
        }
        let injected = format!(
            "<input type=\"text\" class=\"fi fh5\" id=\"{html_id}-i\" name=\"{html_id}\" style=\"inset:0.96pt 1.92pt 0.96pt 2pt\" autocomplete=\"off\" spellcheck=\"false\">"
        );
        out.insert_str(open_end, &injected);
    }
    Cow::Owned(out)
}

fn scan_inputs(html: &str) -> (Vec<ScannedCell>, Vec<(f64, f64)>) {
    let mut cells: Vec<ScannedCell> = Vec::new();
    let mut page_sizes: Vec<(f64, f64)> = Vec::new();
    let mut open: Vec<OpenDiv> = Vec::new();
    let mut page = 0usize;
    let mut rest = html;
    let mut template_depth = 0usize;
    while let Some(at) = rest.find('<') {
        let after = &rest[at..];
        let end = after.find('>').map(|n| at + n + 1).unwrap_or(rest.len());
        let tag = &rest[at..end];
        if tag.starts_with("<template") {
            template_depth += 1;
            rest = &rest[end.min(rest.len())..];
            continue;
        }
        if tag.starts_with("</template") {
            template_depth = template_depth.saturating_sub(1);
            rest = &rest[end.min(rest.len())..];
            continue;
        }
        if template_depth > 0 {
            rest = &rest[end.min(rest.len())..];
            continue;
        }
        if tag.starts_with("<div") {
            let list = attrs(tag);
            let class = attr(&list, "class").unwrap_or_default();
            let classes: Vec<_> = class.split_whitespace().collect();
            let self_closing = tag.trim_end_matches('>').ends_with('/');
            if classes.iter().any(|c| c.starts_with("page"))
                || attr(&list, "id").is_some_and(|id| id.starts_with("page-"))
            {
                if let Some(id) = attr(&list, "id").and_then(|id| id.strip_prefix("page-")) {
                    page = page.max(
                        id.split('-')
                            .next()
                            .and_then(|n| n.parse().ok())
                            .unwrap_or(page + 1),
                    );
                } else if page == 0 {
                    page = 1;
                }
                let style = decls(attr(&list, "style").unwrap_or_default());
                let size = (
                    style.get("width").map(|v| pt(v)).unwrap_or(0.0),
                    style.get("height").map(|v| pt(v)).unwrap_or(0.0),
                );
                if page_sizes.len() < page {
                    page_sizes.resize(page, (0.0, 0.0));
                }
                if size.0 > 0.0 {
                    page_sizes[page - 1] = size;
                }
                if !self_closing {
                    open.push(OpenDiv {
                        role: "page",
                        cell: usize::MAX,
                    });
                }
            } else if classes.contains(&"c") {
                let id = attr(&list, "id")
                    .or_else(|| attr(&list, "data-cell-id"))
                    .unwrap_or_default()
                    .to_string();
                let style = decls(attr(&list, "style").unwrap_or_default());
                let cell = ScannedCell {
                    page,
                    id,
                    field_name: attr(&list, "data-field-name")
                        .unwrap_or_default()
                        .to_string(),
                    field_kind: attr(&list, "data-field-kind").map(str::to_string),
                    x: style.get("left").map(|v| pt(v)).unwrap_or(0.0),
                    y: style.get("top").map(|v| pt(v)).unwrap_or(0.0),
                    w: style.get("width").map(|v| pt(v)).unwrap_or(0.0),
                    h: style.get("height").map(|v| pt(v)).unwrap_or(0.0),
                    comb_slots: attr(&list, "data-comb-slots").and_then(|v| v.parse().ok()),
                    comb_pitch: attr(&list, "data-comb-pitch").map(pt),
                    slots: Vec::new(),
                    inputs: Vec::new(),
                };
                cells.push(cell);
                if !self_closing {
                    open.push(OpenDiv {
                        role: "cell",
                        cell: cells.len() - 1,
                    });
                }
            } else if classes.contains(&"s") {
                if let Some(cell_at) = open.iter().rposition(|div| div.role == "cell") {
                    let cell_index = open[cell_at].cell;
                    let style = decls(attr(&list, "style").unwrap_or_default());
                    let index = cells[cell_index].slots.len();
                    cells[cell_index].slots.push(ScannedSlot {
                        index,
                        x: style.get("left").map(|v| pt(v)).unwrap_or(0.0),
                        y: style.get("top").map(|v| pt(v)).unwrap_or(0.0),
                        w: style.get("width").map(|v| pt(v)).unwrap_or(0.0),
                        h: style.get("height").map(|v| pt(v)).unwrap_or(0.0),
                    });
                    if !self_closing {
                        open.push(OpenDiv {
                            role: "slot",
                            cell: cell_index,
                        });
                    }
                } else if !self_closing {
                    open.push(OpenDiv {
                        role: "other",
                        cell: usize::MAX,
                    });
                }
            } else if !self_closing {
                open.push(OpenDiv {
                    role: "other",
                    cell: usize::MAX,
                });
            }
        } else if tag.starts_with("<input") {
            let list = attrs(tag);
            let cell_index = open
                .iter()
                .rposition(|div| div.role == "slot" || div.role == "cell")
                .map(|at| open[at].cell)
                .filter(|index| *index != usize::MAX);
            if let Some(cell_index) = cell_index {
                let in_slot = open.iter().rposition(|div| div.role == "slot").is_some();
                let style = decls(attr(&list, "style").unwrap_or_default());
                let classes: Vec<String> = attr(&list, "class")
                    .unwrap_or_default()
                    .split_whitespace()
                    .map(str::to_string)
                    .collect();
                let id = attr(&list, "id").unwrap_or_default().to_string();
                let slot_index = if in_slot {
                    attr(&list, "data-slot-index")
                        .and_then(|v| v.parse().ok())
                        .or_else(|| id.rsplit("-s").next().and_then(|n| n.parse().ok()))
                } else {
                    None
                };
                cells[cell_index].inputs.push(ScannedInput {
                    id,
                    name: attr(&list, "data-name")
                        .or_else(|| attr(&list, "name"))
                        .unwrap_or_default()
                        .to_string(),
                    maxlength: attr(&list, "maxlength").and_then(|v| v.parse().ok()),
                    inset: style.get("inset").map(|v| parse_box(v)).unwrap_or([0.0; 4]),
                    classes,
                    style,
                    slot_index,
                });
            }
        } else if tag.starts_with("</div") {
            open.pop();
        }
        rest = &rest[end.min(rest.len())..];
    }
    for (index, cell) in cells.iter_mut().enumerate() {
        if cell.id.is_empty() {
            cell.id = format!("p{}cgen{index}", cell.page);
        }
    }
    (cells, page_sizes)
}

fn cell_writer_map(writers: &Value) -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    let mut insert = |cell: Option<&str>, key: Option<&str>| {
        if let (Some(cell), Some(key)) = (cell, key)
            && !cell.is_empty()
            && !key.is_empty()
        {
            out.insert(cell.to_string(), key.to_string());
        }
    };
    for group in ["joins", "peso_joins", "xbox_joins"] {
        if let Some(rows) = writers.get(group).and_then(Value::as_array) {
            for row in rows {
                let key = row.get("writer_key").and_then(Value::as_str);
                for cell in row
                    .get("html_id")
                    .and_then(Value::as_str)
                    .into_iter()
                    .chain(
                        row.get("html_ids")
                            .and_then(Value::as_array)
                            .into_iter()
                            .flatten()
                            .filter_map(Value::as_str),
                    )
                {
                    insert(Some(cell), key);
                }
            }
        }
    }
    if let Some(rows) = writers.get("money_joins").and_then(Value::as_array) {
        for row in rows {
            let key = row.get("writer_key").and_then(Value::as_str);
            for name in [
                "peso_html_id",
                "cent_html_id",
                "decimal_html_id",
                "peso_html_ids",
                "cent_html_ids",
                "decimal_html_ids",
            ] {
                match row.get(name) {
                    Some(Value::String(cell)) => insert(Some(cell), key),
                    Some(Value::Array(cells)) => {
                        for cell in cells.iter().filter_map(Value::as_str) {
                            insert(Some(cell), key);
                        }
                    }
                    _ => {}
                }
            }
        }
    }
    if let Some(rows) = writers.get("date_joins").and_then(Value::as_array) {
        for row in rows {
            let key = row.get("writer_key").and_then(Value::as_str);
            for name in ["mm_html_id", "dd_html_id", "yyyy_html_id"] {
                insert(row.get(name).and_then(Value::as_str), key);
            }
        }
    }
    out
}

fn string_list(row: &Value, one: &str, many: &str) -> Vec<String> {
    let mut out: Vec<String> = row
        .get(one)
        .and_then(Value::as_str)
        .map(|value| vec![value.to_string()])
        .unwrap_or_default();
    for value in row
        .get(many)
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
    {
        if !out.iter().any(|seen| seen == value) {
            out.push(value.to_string());
        }
    }
    out
}

fn writer_cells_data(slug: &str, writers: &Value) -> Result<WriterCellsData, SheetDataError> {
    let rows = |name: &str| {
        writers
            .get(name)
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default()
    };
    let text = |row: &Value, name: &str| row.get(name).and_then(Value::as_str).map(str::to_string);
    let required_text =
        |row: &Value, name: &str, context: &str| -> Result<String, SheetDataError> {
            text(row, name)
                .filter(|value| !value.is_empty())
                .ok_or_else(|| conversion_error(format!("{context}: missing or empty {name}")))
        };
    let required_ids = |row: &Value,
                        one: &str,
                        many: &str,
                        context: &str|
     -> Result<Vec<String>, SheetDataError> {
        let ids = string_list(row, one, many);
        if ids.is_empty() || ids.iter().any(|id| id.is_empty()) {
            Err(conversion_error(format!(
                "{context}: missing or empty {one}/{many} target"
            )))
        } else {
            Ok(ids)
        }
    };

    let mut joins = Vec::new();
    for (at, row) in rows("joins").iter().enumerate() {
        let context = format!("writer_cells.joins[{at}]");
        joins.push(TextJoin {
            writer_key: required_text(row, "writer_key", &context)?,
            html_ids: required_ids(row, "html_id", "html_ids", &context)?,
            catalog_id: text(row, "catalog_id"),
            printed: text(row, "printed"),
            reason: text(row, "reason"),
        });
    }

    let mut money_joins = Vec::new();
    for (at, row) in rows("money_joins").iter().enumerate() {
        let context = format!("writer_cells.money_joins[{at}]");
        let writer_key = required_text(row, "writer_key", &context)?;
        let pesos = string_list(row, "peso_html_id", "peso_html_ids");
        let cents = string_list(row, "cent_html_id", "cent_html_ids");
        let decimals = string_list(row, "decimal_html_id", "decimal_html_ids");
        if pesos.len() != cents.len() {
            return Err(conversion_error(format!(
                "{context}: {} peso targets do not match {} cent targets",
                pesos.len(),
                cents.len()
            )));
        }
        if pesos.iter().any(|id| id.is_empty())
            || cents.iter().any(|id| id.is_empty())
            || decimals.iter().any(|id| id.is_empty())
        {
            return Err(conversion_error(format!(
                "{context}: money target id is empty"
            )));
        }
        let point_slot = row
            .get("point_slot")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        let mut cells: Vec<MoneyCells> = pesos
            .into_iter()
            .zip(cents)
            .map(|(peso_html_id, cent_html_id)| MoneyCells {
                peso_html_id,
                cent_html_id: Some(cent_html_id),
                decimal_html_id: None,
                point_slot: false,
                peso_catalog_id: text(row, "peso_catalog_id"),
                cent_catalog_id: text(row, "cent_catalog_id"),
            })
            .collect();
        cells.extend(decimals.into_iter().map(|peso_html_id| MoneyCells {
            peso_html_id,
            cent_html_id: None,
            decimal_html_id: None,
            point_slot,
            peso_catalog_id: text(row, "peso_catalog_id"),
            cent_catalog_id: None,
        }));
        if cells.is_empty() {
            return Err(conversion_error(format!(
                "{context}: money join has no target cells"
            )));
        }
        money_joins.push(MoneyJoin {
            writer_key,
            cells,
            printed: text(row, "printed"),
            reason: text(row, "reason"),
        });
    }

    let mut peso_joins = Vec::new();
    for (at, row) in rows("peso_joins").iter().enumerate() {
        let context = format!("writer_cells.peso_joins[{at}]");
        peso_joins.push(PesoJoin {
            writer_key: required_text(row, "writer_key", &context)?,
            html_ids: required_ids(row, "html_id", "html_ids", &context)?,
            printed: text(row, "printed"),
            reason: text(row, "reason"),
        });
    }

    let mut date_joins = Vec::new();
    for (at, row) in rows("date_joins").iter().enumerate() {
        let context = format!("writer_cells.date_joins[{at}]");
        date_joins.push(DateJoin {
            writer_key: required_text(row, "writer_key", &context)?,
            mm_html_id: required_text(row, "mm_html_id", &context)?,
            dd_html_id: text(row, "dd_html_id"),
            yyyy_html_id: required_text(row, "yyyy_html_id", &context)?,
            printed: text(row, "printed"),
            reason: text(row, "reason"),
        });
    }

    let mut xbox_joins = Vec::new();
    for (at, row) in rows("xbox_joins").iter().enumerate() {
        let context = format!("writer_cells.xbox_joins[{at}]");
        xbox_joins.push(XboxJoin {
            writer_key: required_text(row, "writer_key", &context)?,
            html_ids: required_ids(row, "html_id", "html_ids", &context)?,
            catalog_id: text(row, "catalog_id"),
            printed: text(row, "printed"),
            reason: text(row, "reason"),
        });
    }

    let mut not_joined_cells = Vec::new();
    for (at, row) in rows("not_joined_cells").iter().enumerate() {
        let context = format!("writer_cells.not_joined_cells[{at}]");
        not_joined_cells.push(NotJoinedCell {
            html_id: required_text(row, "html_id", &context)?,
            reason: text(row, "reason").unwrap_or_default(),
        });
    }

    let mut data = WriterCellsData {
        form_id: text(writers, "form_id").unwrap_or_default(),
        html_slug: text(writers, "html_slug").unwrap_or_default(),
        rule: text(writers, "rule").unwrap_or_default(),
        joins,
        money_joins,
        peso_joins,
        date_joins,
        xbox_joins,
        derived_joins: donor_estate_joins(slug),
        rewrites: print_rewrites(slug),
        not_joined: rows("not_joined")
            .iter()
            .map(|row| NotJoined {
                writer_keys: string_list(row, "writer_key", "writer_keys"),
                reason: text(row, "reason").unwrap_or_default(),
            })
            .chain(native_not_joined(slug))
            .collect(),
        not_joined_cells,
    };
    remove_donor_estate_exclusions(&mut data);
    drawn_boxes::join(slug, &mut data);
    Ok(data)
}

fn native_not_joined(slug: &str) -> impl Iterator<Item = NotJoined> + '_ {
    crate::derived::NATIVE_NOT_JOINED
        .iter()
        .filter(move |(sheet, _, _)| *sheet == slug)
        .map(|(_, key, reason)| NotJoined {
            writer_keys: vec![(*key).to_string()],
            reason: (*reason).to_string(),
        })
}

// ------------------------------------------------------------------------------------------------ band templates

fn required_json_string(row: &Value, name: &str, context: &str) -> Result<String, SheetDataError> {
    row.get(name)
        .and_then(Value::as_str)
        .filter(|value| !value.is_empty())
        .map(str::to_string)
        .ok_or_else(|| conversion_error(format!("{context}: missing or empty {name}")))
}

fn required_json_u32(row: &Value, name: &str, context: &str) -> Result<u32, SheetDataError> {
    row.get(name)
        .and_then(Value::as_u64)
        .and_then(|value| u32::try_from(value).ok())
        .ok_or_else(|| conversion_error(format!("{context}: missing or invalid {name}")))
}

fn required_json_f64(row: &Value, name: &str, context: &str) -> Result<f64, SheetDataError> {
    row.get(name)
        .and_then(Value::as_f64)
        .ok_or_else(|| conversion_error(format!("{context}: missing or invalid {name}")))
}

fn required_json_array<'a>(
    row: &'a Value,
    name: &str,
    context: &str,
) -> Result<&'a [Value], SheetDataError> {
    row.get(name)
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .ok_or_else(|| conversion_error(format!("{context}: missing or invalid {name} array")))
}

fn band_rect(row: &Value, context: &str) -> Result<BandRectData, SheetDataError> {
    Ok(BandRectData {
        id: Some(required_json_string(row, "id", context)?),
        x: required_json_f64(row, "x", context)?,
        y: required_json_f64(row, "y", context)?,
        w: required_json_f64(row, "w", context)?,
        h: required_json_f64(row, "h", context)?,
        fill: required_json_string(row, "fill", context)?,
    })
}

fn template_cell_data(
    cell: &ScannedCell,
    css: &sheetdoc::SheetCss,
) -> Result<CellData, SheetDataError> {
    let all_inputs: Vec<InputData> = cell
        .inputs
        .iter()
        .map(|input| input_data(input, css, &BTreeMap::new()))
        .collect::<Result<_, _>>()?;
    let mut inputs: Vec<InputData> = cell
        .inputs
        .iter()
        .zip(&all_inputs)
        .filter(|(source, _)| source.slot_index.is_none())
        .map(|(_, input)| input.clone())
        .collect();
    inputs.sort_by(|a, b| a.id.cmp(&b.id));
    Ok(CellData {
        id: cell.id.clone(),
        writer_key: String::new(),
        field_name: cell.field_name.clone(),
        field_kind: cell.field_kind.as_deref().map(field_kind),
        x: cell.x,
        y: cell.y,
        w: cell.w,
        h: cell.h,
        hit_box: None,
        inputs,
        comb: comb_data(cell),
        comb_slots: cell
            .slots
            .iter()
            .map(|slot| {
                let input = cell
                    .inputs
                    .iter()
                    .zip(&all_inputs)
                    .find(|(source, _)| source.slot_index == Some(slot.index))
                    .map(|(_, input)| input.clone());
                CombSlotData {
                    index: slot.index as u32,
                    x: cell.x + slot.x,
                    y: cell.y + slot.y,
                    w: slot.w,
                    h: slot.h,
                    input,
                }
            })
            .collect(),
    })
}

/// Parse every real `<template ...>` row prototype. The frozen scripts also
/// mention `<template>` in comments; real prototype tags always carry attrs.
fn scan_templates(
    html: &str,
    css: &sheetdoc::SheetCss,
) -> Result<BTreeMap<String, RowTemplateData>, SheetDataError> {
    let mut out = BTreeMap::new();
    let mut rest = html;
    while let Some(at) = rest.find("<template") {
        let after = &rest[at..];
        if !after["<template".len()..]
            .chars()
            .next()
            .is_some_and(char::is_whitespace)
        {
            rest = &after["<template".len()..];
            continue;
        }
        let Some(gt) = after.find('>') else {
            break;
        };
        let tag = &after[..=gt];
        let list = attrs(tag);
        let inner_start = gt + 1;
        let Some(close) = after[inner_start..].find("</template>") else {
            break;
        };
        let inner = &after[inner_start..inner_start + close];
        let band = attr(&list, "data-band")
            .map(str::to_string)
            .or_else(|| {
                attr(&list, "id")
                    .and_then(|id| id.strip_prefix("band-template-"))
                    .map(str::to_string)
            })
            .unwrap_or_default();
        if !band.is_empty() {
            let (cells, _) = scan_inputs(inner);
            out.insert(
                band,
                RowTemplateData {
                    cells: cells
                        .iter()
                        .map(|cell| template_cell_data(cell, css))
                        .collect::<Result<_, _>>()?,
                },
            );
        }
        rest = &after[inner_start + close + "</template>".len()..];
    }
    Ok(out)
}

fn scan_bands(
    html: &str,
    css: &sheetdoc::SheetCss,
) -> Result<Vec<(u32, BandTemplateData)>, SheetDataError> {
    let Some(id_pos) = html.find("id=\"formgen-bands\"") else {
        return Ok(Vec::new());
    };
    let Some(gt_rel) = html[id_pos..].find('>') else {
        return Err(conversion_error("formgen-bands script tag is unterminated"));
    };
    let content_start = id_pos + gt_rel + 1;
    let Some(end_rel) = html[content_start..].find("</script>") else {
        return Err(conversion_error("formgen-bands script tag has no close"));
    };
    let json_str = html[content_start..content_start + end_rel].trim();
    let rows = match serde_json::from_str::<Value>(json_str) {
        Ok(Value::Array(rows)) => rows,
        Ok(_) => return Err(conversion_error("formgen-bands JSON is not an array")),
        Err(_) => return Err(conversion_error("formgen-bands JSON is invalid")),
    };
    let templates = scan_templates(html, css)?;
    rows.iter()
        .enumerate()
        .map(|(band_at, band)| {
            let context = format!("formgen-bands[{band_at}]");
            let id = required_json_string(band, "id", &context)?;
            let page = required_json_u32(band, "page", &context)?;
            if page == 0 {
                return Err(conversion_error(format!("{context}: page must be 1-based")));
            }
            let capacity = required_json_u32(band, "capacity", &context)?;
            let rendered_rows = required_json_u32(band, "rendered_rows", &context)?;
            let data = BandTemplateData {
                id: id.clone(),
                kind: BandKind::RepeatingRows,
                capacity,
                rendered_rows,
                row_pitch: required_json_f64(band, "row_pitch_pt", &context)?,
                row_y: {
                    let values = band.get("row_y").and_then(Value::as_array).ok_or_else(|| {
                        conversion_error(format!("{context}: missing row_y array"))
                    })?;
                    values
                        .iter()
                        .map(|value| {
                            value.as_f64().ok_or_else(|| {
                                conversion_error(format!("{context}: non-numeric row_y entry"))
                            })
                        })
                        .collect::<Result<Vec<_>, _>>()?
                },
                template_row: required_json_u32(band, "template_row", &context)?,
                template_boundary: required_json_u32(band, "template_boundary", &context)?,
                ordinal_column: band
                    .get("ordinal_column")
                    .and_then(Value::as_array)
                    .and_then(|v| Some([v.first()?.as_f64()?, v.get(1)?.as_f64()?])),
                boundaries: {
                    let groups = required_json_array(band, "boundaries", &context)?;
                    groups
                        .iter()
                        .enumerate()
                        .map(|(group_at, group)| {
                            let group_context = format!("{context}.boundaries[{group_at}]");
                            group
                                .as_array()
                                .map(Vec::as_slice)
                                .ok_or_else(|| {
                                    conversion_error(format!(
                                        "{group_context}: missing or invalid boundary array"
                                    ))
                                })?
                                .iter()
                                .enumerate()
                                .map(|(rect_at, rect)| {
                                    band_rect(rect, &format!("{group_context}[{rect_at}]"))
                                })
                                .collect::<Result<Vec<_>, _>>()
                        })
                        .collect::<Result<Vec<_>, _>>()?
                },
                spanning: {
                    let spans = required_json_array(band, "spanning", &context)?;
                    spans
                        .iter()
                        .enumerate()
                        .map(|(span_at, span)| {
                            let span_context = format!("{context}.spanning[{span_at}]");
                            Ok::<BandSpanningData, SheetDataError>(BandSpanningData {
                                rect: band_rect(
                                    span.get("rect").ok_or_else(|| {
                                        conversion_error(format!("{span_context}: missing rect"))
                                    })?,
                                    &format!("{span_context}.rect"),
                                )?,
                                d_top: required_json_f64(span, "d_top", &span_context)?,
                                d_bottom: required_json_f64(span, "d_bottom", &span_context)?,
                            })
                        })
                        .collect::<Result<Vec<_>, _>>()?
                },
                rows: {
                    let rows = band.get("rows").and_then(Value::as_array).ok_or_else(|| {
                        conversion_error(format!("{context}: missing rows array"))
                    })?;
                    rows.iter()
                        .enumerate()
                        .map(|(row_at, row)| {
                            let row_context = format!("{context}.rows[{row_at}]");
                            Ok::<BandRowData, SheetDataError>(BandRowData {
                                index: required_json_u32(row, "index", &row_context)?,
                                y: required_json_f64(row, "y", &row_context)?,
                                rules: required_json_array(row, "rules", &row_context)?
                                    .iter()
                                    .enumerate()
                                    .map(|(rect_at, rect)| {
                                        band_rect(rect, &format!("{row_context}.rules[{rect_at}]"))
                                    })
                                    .collect::<Result<Vec<_>, _>>()?,
                                cells: required_json_array(row, "cells", &row_context)?
                                    .iter()
                                    .enumerate()
                                    .map(|(cell_at, cell)| {
                                        let cell_context =
                                            format!("{row_context}.cells[{cell_at}]");
                                        Ok::<BandCellRefData, SheetDataError>(BandCellRefData {
                                            id: required_json_string(cell, "id", &cell_context)?,
                                            row: required_json_u32(cell, "row", &cell_context)?,
                                            col: required_json_u32(cell, "col", &cell_context)?,
                                            x: required_json_f64(cell, "x", &cell_context)?,
                                            y: required_json_f64(cell, "y", &cell_context)?,
                                            w: required_json_f64(cell, "w", &cell_context)?,
                                            h: required_json_f64(cell, "h", &cell_context)?,
                                        })
                                    })
                                    .collect::<Result<Vec<_>, _>>()?,
                                texts: required_json_array(row, "texts", &row_context)?
                                    .iter()
                                    .enumerate()
                                    .map(|(text_at, text)| {
                                        let text_context =
                                            format!("{row_context}.texts[{text_at}]");
                                        let role = match text.get("role") {
                                            None | Some(Value::Null) => None,
                                            Some(Value::String(role)) if role == "enumerated" => {
                                                Some(BandTextRole::Enumerated)
                                            }
                                            Some(_) => {
                                                return Err(conversion_error(format!(
                                                    "{text_context}: invalid role"
                                                )));
                                            }
                                        };
                                        Ok::<BandTextData, SheetDataError>(BandTextData {
                                            id: required_json_string(text, "id", &text_context)?,
                                            row: required_json_u32(text, "row", &text_context)?,
                                            role,
                                            text: required_json_string(
                                                text,
                                                "text",
                                                &text_context,
                                            )?,
                                            x: required_json_f64(text, "x", &text_context)?,
                                            baseline_y: required_json_f64(
                                                text,
                                                "baseline_y",
                                                &text_context,
                                            )?,
                                            style: required_json_string(
                                                text,
                                                "style",
                                                &text_context,
                                            )?,
                                            baseline_offset_pt: required_json_f64(
                                                text,
                                                "baseline_offset_pt",
                                                &text_context,
                                            )?,
                                            scale_x: text.get("scale_x").and_then(Value::as_f64),
                                        })
                                    })
                                    .collect::<Result<Vec<_>, _>>()?,
                            })
                        })
                        .collect::<Result<Vec<_>, _>>()?
                },
                template: templates.get(&id).cloned(),
            };
            Ok((page, data))
        })
        .collect()
}

// ------------------------------------------------------------------------------------------------ donor/estate writer semantics

fn derived_join(html_id: &str, writer_key: String, op: DerivedJoinOp) -> DerivedJoinData {
    DerivedJoinData {
        writer_key,
        html_id: html_id.to_string(),
        op,
        printed: None,
        reason: None,
    }
}

/// Apply the same exclusion removal as the print engine's donor/estate merge.
/// A derived join that would collide with an existing key or target is not
/// active and does not remove the frozen audit entry.
fn remove_donor_estate_exclusions(data: &mut WriterCellsData) {
    let mut keys = BTreeSet::new();
    let mut targets = BTreeSet::new();
    for join in &data.joins {
        keys.insert(join.writer_key.as_str());
        targets.extend(join.html_ids.iter().map(String::as_str));
    }
    for join in &data.money_joins {
        keys.insert(join.writer_key.as_str());
        for cells in &join.cells {
            targets.insert(cells.peso_html_id.as_str());
            if let Some(id) = &cells.cent_html_id {
                targets.insert(id.as_str());
            }
            if let Some(id) = &cells.decimal_html_id {
                targets.insert(id.as_str());
            }
        }
    }
    for join in &data.peso_joins {
        keys.insert(join.writer_key.as_str());
        targets.extend(join.html_ids.iter().map(String::as_str));
    }
    for join in &data.date_joins {
        keys.insert(join.writer_key.as_str());
        targets.insert(join.mm_html_id.as_str());
        if let Some(id) = &join.dd_html_id {
            targets.insert(id.as_str());
        }
        targets.insert(join.yyyy_html_id.as_str());
    }
    for join in &data.xbox_joins {
        keys.insert(join.writer_key.as_str());
        targets.extend(join.html_ids.iter().map(String::as_str));
    }

    let mut removed_keys = BTreeSet::new();
    let mut removed_cells = BTreeSet::new();
    for join in &data.derived_joins {
        if targets.contains(join.html_id.as_str()) || keys.contains(join.writer_key.as_str()) {
            continue;
        }
        removed_keys.insert(join.writer_key.clone());
        removed_keys.extend(join.op.sources().into_iter().map(str::to_string));
        removed_cells.insert(join.html_id.clone());
    }
    for row in &mut data.not_joined {
        row.writer_keys.retain(|key| !removed_keys.contains(key));
    }
    data.not_joined.retain(|row| !row.writer_keys.is_empty());
    data.not_joined_cells
        .retain(|row| !removed_cells.contains(&row.html_id));
}

fn donor_estate_joins(slug: &str) -> Vec<DerivedJoinData> {
    let mut out = Vec::new();
    if slug == "1801-2018" {
        out.push(derived_join(
            "p1c4",
            "derived:pr10:p1c4".to_string(),
            DerivedJoinOp::ShortDate {
                month: "frm1801v2018:txtDateMonth".to_string(),
                day: "frm1801v2018:txtDateDay".to_string(),
                year: "frm1801v2018:txtDateYear".to_string(),
            },
        ));
        out.push(derived_join(
            "p1c31",
            "derived:pr10:p1c31".to_string(),
            DerivedJoinOp::Concat {
                sources: vec![
                    "frm1801v2018:txtTINE1".to_string(),
                    "frm1801v2018:txtTINE2".to_string(),
                    "frm1801v2018:txtTINE3".to_string(),
                ],
            },
        ));
        out.push(derived_join(
            "p1c32",
            "frm1801v2018:txtBranchCodeE".to_string(),
            DerivedJoinOp::Key {
                source: "frm1801v2018:txtBranchCodeE".to_string(),
            },
        ));
        out.push(derived_join(
            "p1c33",
            "derived:line:pr10:p1c33".to_string(),
            DerivedJoinOp::Line {
                source: "frm1801v2018:telephoneNumber".to_string(),
            },
        ));
        out.push(derived_join(
            "p1c38",
            "derived:line:pr10:p1c38".to_string(),
            DerivedJoinOp::Line {
                source: "frm1801v2018:treatyY".to_string(),
            },
        ));
        for (cell, source) in [
            ("p1c50", "frm1801v2018:freq_Mon"),
            ("p1c53", "frm1801v2018:freq_Qtr"),
            ("p1c51", "frm1801v2018:freq_Semi"),
            ("p1c52", "frm1801v2018:freq_Other"),
        ] {
            out.push(derived_join(
                cell,
                source.to_string(),
                DerivedJoinOp::Tick {
                    source: source.to_string(),
                },
            ));
        }
        out.push(derived_join(
            "p1c197",
            "frm1801v2018:freqOtherInput".to_string(),
            DerivedJoinOp::Key {
                source: "frm1801v2018:freqOtherInput".to_string(),
            },
        ));
        out.push(derived_join(
            "p1c201",
            "frm1801v2018:txtInstallmentYear".to_string(),
            DerivedJoinOp::Key {
                source: "frm1801v2018:txtInstallmentYear".to_string(),
            },
        ));
    } else if slug == "1800-2018" {
        out.push(derived_join(
            "p1c26",
            "frm1800v2018:txtZipCode".to_string(),
            DerivedJoinOp::Key {
                source: "frm1800v2018:txtZipCode".to_string(),
            },
        ));
        out.push(derived_join(
            "p1c57",
            "derived:line:pr10:p1c57".to_string(),
            DerivedJoinOp::Line {
                source: "frm1800v2018:TaxTreaty".to_string(),
            },
        ));
    }
    out.extend(rate_joins(slug));
    out
}

/// Rates the sheet prints as a 2-slot whole-number comb, a printed point, one
/// tenths box and a printed "%": the whole part and the tenths digit of one
/// editor rate, each in its own cell.
fn rate_joins(slug: &str) -> Vec<DerivedJoinData> {
    let rows: &[(&str, &str, &str, &str, &str)] = &[
        (
            "1702mx-2018c",
            "frm1702MX:txtPg2Pt4I34SpecialTaxRate",
            "p2c30",
            "p2c32",
            "Schedule 1 item 4 Special Tax Rate, column B",
        ),
        (
            "1702mx-2018c",
            "frm1702MX:txtPg2Sc2It14B",
            "p2c146",
            "p2c148",
            "Schedule 2 item 14 Applicable Income Tax Rate, column B",
        ),
        (
            "1702mx-2018c",
            "frm1702MX:txtPg2Sc2It14C",
            "p2c151",
            "p2c153",
            "Schedule 2 item 14 Applicable Income Tax Rate, column C",
        ),
    ];
    let mut out = Vec::new();
    for (sheet, source, whole, tenths, printed) in rows {
        if *sheet != slug {
            continue;
        }
        for (cell, part, op) in [
            (
                whole,
                "whole",
                DerivedJoinOp::Whole {
                    source: (*source).to_string(),
                },
            ),
            (
                tenths,
                "tenths",
                DerivedJoinOp::Tenths {
                    source: (*source).to_string(),
                },
            ),
        ] {
            let mut join = derived_join(cell, format!("derived:rate_{part}:{cell}"), op);
            join.printed = Some(format!("{printed} ({part})"));
            join.reason = Some(format!(
                "the {part} box of the rate: a 2-slot comb, the printed point, one box, \"%\""
            ));
            out.push(join);
        }
    }
    out
}

fn print_rewrites(slug: &str) -> Vec<WriterRewriteData> {
    let rows: &[(&str, &str, WriterRewrite)] = &[
        (
            "1800-2018",
            "frm1800v2018:txtMonth",
            WriterRewrite::ZeroBlank,
        ),
        (
            "1800-2018",
            "frm1800v2018:txtDate",
            WriterRewrite::ZeroBlank,
        ),
        (
            "1800-2018",
            "frm1800v2018:txtYear",
            WriterRewrite::TwoDigitYear,
        ),
        ("1800-2018", "frm1800v2018:txtZipCode", WriterRewrite::Trim),
        (
            "1801-2018",
            "frm1801v2018:txtBranchCodeE",
            WriterRewrite::ZeroPad { width: 5 },
        ),
        // The two "Others (specify)" tax code boxes print "XG" themselves.
        (
            "2200an-2018",
            "frm2200ANv2018:txtXGOthers1",
            WriterRewrite::WithoutPrefix {
                prefix: "XG".to_string(),
            },
        ),
        (
            "2200an-2018",
            "frm2200ANv2018:txtXGOthers2",
            WriterRewrite::WithoutPrefix {
                prefix: "XG".to_string(),
            },
        ),
    ];
    rows.iter()
        .filter(|(sheet, _, _)| *sheet == slug)
        .map(|(_, writer_key, rewrite)| WriterRewriteData {
            writer_key: (*writer_key).to_string(),
            rewrite: rewrite.clone(),
        })
        .collect()
}

/// Sheet/cell ids and pages whose scan is knowingly approximate.
pub fn conversion_notes(data: &SheetData) -> Vec<String> {
    let mut notes = Vec::new();
    let mut ids = BTreeSet::new();
    for paper in &data.papers {
        for page in &paper.pages {
            for cell in &page.cells {
                if !ids.insert(cell.id.clone()) {
                    notes.push(format!("duplicate cell id {}", cell.id));
                }
            }
            if page.width <= 0.0 || page.height <= 0.0 {
                notes.push(format!("{} has no positive page extent", paper.label));
            }
        }
    }
    notes
}

#[cfg(test)]
mod tests {
    use super::*;

    fn assert_close(actual: f64, expected: f64) {
        assert!(
            (actual - expected).abs() < 1e-9,
            "actual {actual}, expected {expected}"
        );
    }

    #[test]
    fn caption_baseline_uses_hhea_metrics_and_css_pixel_rounding() {
        for (face, size, line_height, offset) in [
            ("Arimo", 10.0, 12.0, 9.0),
            ("Arimo", 7.9, 9.48, 7.5),
            ("Arimo", 8.0, 9.6, 7.5),
            ("Tinos", 7.9, 9.48, 6.75),
            ("Tinos", 12.0, 14.4, 11.25),
        ] {
            assert_close(
                caption_baseline_y(face, size, line_height, 20.0),
                20.0 + offset,
            );
        }
    }

    #[test]
    fn sheetdoc_padded_right_aligned_overflow_field_uses_the_content_box() {
        let html = r#"<!doctype html><html><head><style>
.sheet{width:595.28pt;height:841pt;padding-top:10pt}
.sheet>.page{transform:scale(1);transform-origin:0 0;margin:0 0 0 0}
.fi{font-family:Arimo;font-size:8pt;line-height:9.6pt}
</style></head><body>
<div class="sheet"><div class="page" style="width:612pt;height:936pt">
<div class="c f" id="p1c1" style="left:10pt;top:20pt;width:100pt;height:20pt">
<span class="fi fs" id="p1c1-i" data-name="tiny:amount" data-overflow-of="p1c1" style="inset:1pt 2pt 3pt 4pt;width:94pt;text-align:right;padding-right:2pt;padding-left:4pt;padding-top:1pt;padding-bottom:3pt">123</span>
</div></div></div></body></html>"#;
        let doc = sheetdoc::parse(html);
        let field = &doc.sheets[0].pages[0].fields[0];
        assert_eq!(field.align, 2);
        assert_close(field.x, 18.0);
        assert_close(field.y, 22.0);
        assert_close(field.w, 88.0);
        assert_close(field.h, 12.0);
    }

    #[test]
    fn source_order_interleaves_captions_and_inputs_and_skips_templates() {
        let order = scan_source_order(
            r#"<div class="t" id="p1t0"></div>
               <input class="fi fh3" id="p1c0-i">
               <div class="t note" id="p1t1"></div>
               <template><input class="fi fh3" id="template-input"></template>
               <script>document.write('<input class="fi fh3" id="script-input">')</script>
               <input class="fi fh3" id="p1c1-i">"#,
        )
        .expect("source order");
        assert_eq!(order.get("p1t0"), Some(&0));
        assert_eq!(order.get("p1c0-i"), Some(&1));
        assert_eq!(order.get("p1t1"), Some(&2));
        assert_eq!(order.get("p1c1-i"), Some(&3));
        assert!(!order.contains_key("template-input"));
        assert!(!order.contains_key("script-input"));
    }

    #[test]
    fn input_data_folds_padding_into_the_effective_content_inset() {
        let style =
            decls("inset:1pt 2pt 3pt 4pt;text-align:right;padding-right:2pt;padding-left:1pt");
        let input = ScannedInput {
            id: "p1c1-i".to_string(),
            name: "p1c1".to_string(),
            maxlength: None,
            inset: parse_box("1pt 2pt 3pt 4pt"),
            classes: Vec::new(),
            style,
            slot_index: None,
        };
        let source_order = BTreeMap::from([("p1c1-i".to_string(), 7)]);
        let converted = input_data(&input, &sheetdoc::SheetCss::default(), &source_order)
            .expect("input converts");
        assert_eq!(converted.source_index, Some(7));
        assert_eq!(converted.inset, [1.0, 4.0, 3.0, 5.0]);
        assert_eq!(converted.style.align, TextAlign::Right);
        assert!(
            input_data(&input, &sheetdoc::SheetCss::default(), &BTreeMap::new()).is_err(),
            "a rendered input without a source index is an error"
        );
    }
}
