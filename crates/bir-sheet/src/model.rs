use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::fmt;

use crate::bands::BandTemplateData;
use crate::derived::{DerivedJoinData, WriterRewriteData};

pub const SHEET_DATA_SCHEMA_VERSION: u32 = 1;
pub const FILLED_SHEET_SCHEMA_VERSION: u32 = 1;
pub const IDENTITY_MATRIX: [f64; 6] = [1.0, 0.0, 0.0, 1.0, 0.0, 0.0];

pub(crate) fn identity_matrix() -> [f64; 6] {
    IDENTITY_MATRIX
}

pub(crate) struct RedactedText<'a>(pub(crate) &'a str);

impl fmt::Debug for RedactedText<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "<redacted len={}>", self.0.chars().count())
    }
}

fn finite(value: f64) -> bool {
    value.is_finite()
}

fn positive(value: f64) -> bool {
    value.is_finite() && value > 0.0
}

fn validate_affine(matrix: [f64; 6], path: &str, errors: &mut Vec<String>) {
    if !matrix.iter().copied().all(finite) {
        errors.push(format!("{path}: matrix values must be finite"));
        return;
    }
    let determinant = matrix[0] * matrix[3] - matrix[1] * matrix[2];
    if determinant.abs() < 1e-9 {
        errors.push(format!("{path}: matrix transform is singular"));
    }
}

fn validate_transformed_page_bounds(
    page_width: f64,
    page_height: f64,
    transform: [f64; 6],
    paper_width: f64,
    paper_height: f64,
    path: &str,
    errors: &mut Vec<String>,
) {
    if !(positive(page_width)
        && positive(page_height)
        && positive(paper_width)
        && positive(paper_height))
        || !transform.iter().copied().all(finite)
    {
        return;
    }
    let tolerance = 0.25;
    for (x, y) in [
        (0.0, 0.0),
        (page_width, 0.0),
        (0.0, page_height),
        (page_width, page_height),
    ] {
        let paper_x = transform[0] * x + transform[2] * y + transform[4];
        let paper_y = transform[1] * x + transform[3] * y + transform[5];
        if paper_x < -tolerance
            || paper_y < -tolerance
            || paper_x > paper_width + tolerance
            || paper_y > paper_height + tolerance
        {
            errors.push(format!(
                "{path}: transformed page bounds fall outside the paper at corner ({x}, {y}) -> ({paper_x}, {paper_y})"
            ));
            return;
        }
    }
}

fn valid_paint_colour(value: &str) -> bool {
    if value.is_empty() || value == "none" {
        return true;
    }
    let Some(hex) = value.trim().strip_prefix('#') else {
        return false;
    };
    matches!(hex.len(), 3 | 6) && hex.bytes().all(|byte| byte.is_ascii_hexdigit())
}

fn validate_paint_colour(value: &str, path: &str, field: &str, errors: &mut Vec<String>) {
    if !valid_paint_colour(value) {
        errors.push(format!(
            "{path}: {field} must be empty, none, #RGB or #RRGGBB hexadecimal"
        ));
    }
}

fn validate_rule(rule: &RuleData, path: &str, errors: &mut Vec<String>) {
    match rule {
        RuleData::Rect(rule) => {
            if !finite(rule.x) || !finite(rule.y) || !positive(rule.w) || !positive(rule.h) {
                errors.push(format!(
                    "{path}: rect geometry must be finite with positive width and height"
                ));
            }
            if !finite(rule.stroke_width) || rule.stroke_width < 0.0 {
                errors.push(format!(
                    "{path}: rect stroke_width cannot be negative or non-finite"
                ));
            }
            validate_affine(rule.matrix, path, errors);
            validate_paint_colour(&rule.fill, path, "fill", errors);
            validate_paint_colour(&rule.stroke, path, "stroke", errors);
        }
        RuleData::Path(rule) => {
            if !finite(rule.stroke_width) || rule.stroke_width < 0.0 {
                errors.push(format!(
                    "{path}: path stroke_width cannot be negative or non-finite"
                ));
            }
            validate_affine(rule.matrix, path, errors);
            validate_paint_colour(&rule.fill, path, "fill", errors);
            validate_paint_colour(&rule.stroke, path, "stroke", errors);
        }
        RuleData::Image(rule) => {
            let lower_href = rule.href.to_ascii_lowercase();
            let supported_href = [
                "data:image/png;base64,",
                "data:image/jpeg;base64,",
                "data:image/jpg;base64,",
            ]
            .iter()
            .any(|prefix| lower_href.starts_with(prefix));
            if !supported_href {
                errors.push(format!(
                    "{path}: image href must be a base64 PNG or JPEG data:image URL"
                ));
            }
            if !finite(rule.x) || !finite(rule.y) || !positive(rule.w) || !positive(rule.h) {
                errors.push(format!(
                    "{path}: image geometry must be finite with positive width and height"
                ));
            }
            validate_affine(rule.matrix, path, errors);
        }
    }
}

fn validate_clip_rect(clip: &ClipRect, path: &str, errors: &mut Vec<String>) {
    if !finite(clip.x) || !finite(clip.y) || !positive(clip.w) || !positive(clip.h) {
        errors.push(format!(
            "{path}: clip geometry must be finite with positive width and height"
        ));
    }
}

fn validate_child_box(
    child: (f64, f64, f64, f64),
    bounds: (f64, f64),
    path: &str,
    errors: &mut Vec<String>,
) {
    let (x, y, w, h) = child;
    let (width, height) = bounds;
    let tolerance = 0.02;
    if x < -tolerance || y < -tolerance || x + w > width + tolerance || y + h > height + tolerance {
        errors.push(format!(
            "{path}: child box ({x}, {y}, {w}, {h}) falls outside strip bounds {width}x{height}"
        ));
    }
}

fn validate_text_geometry(text: &TextData, path: &str, errors: &mut Vec<String>) {
    validate_paint_colour(&text.colour, path, "colour", errors);
    if text.face.is_empty() {
        errors.push(format!("{path}: text face is empty"));
    }
    if text.face.eq_ignore_ascii_case("tinos") && text.italic {
        errors.push(format!("{path}: Tinos has no vendored italic face"));
    }
    if !positive(text.size) {
        errors.push(format!("{path}: text size must be positive"));
    }
    if !(400..=700).contains(&text.weight) {
        errors.push(format!("{path}: weight must be in 400..=700"));
    }
    if !finite(text.x)
        || !finite(text.y)
        || !finite(text.w)
        || !finite(text.h)
        || !finite(text.anchor_y)
        || !finite(text.line_height)
        || !finite(text.letter_spacing)
        || !finite(text.word_spacing)
    {
        errors.push(format!("{path}: text geometry must be finite"));
    }
    if text.w < 0.0 || text.h < 0.0 {
        errors.push(format!("{path}: text box size cannot be negative"));
    }
    if (text.w == 0.0) != (text.h == 0.0) {
        errors.push(format!(
            "{path}: text box width and height must be positive together or zero together"
        ));
    }
    if text.clip && (text.w == 0.0 || text.h == 0.0) {
        errors.push(format!(
            "{path}: clipped text requires a positive layout box"
        ));
    }
    if text.clip
        && text.anchor == TextAnchor::Baseline
        && text.w > 0.0
        && text.h > 0.0
        && (text.anchor_y < text.y || text.anchor_y > text.y + text.h)
    {
        errors.push(format!(
            "{path}: clipped baseline anchor_y {} lies outside the text box {}..={}",
            text.anchor_y,
            text.y,
            text.y + text.h
        ));
    }
    if text.anchor == TextAnchor::Middle {
        if text.w == 0.0 || text.h == 0.0 {
            errors.push(format!(
                "{path}: a middle text anchor requires a positive content box"
            ));
        } else if (text.anchor_y - (text.y + text.h / 2.0)).abs() > 0.02 + 1e-9 {
            errors.push(format!(
                "{path}: middle anchor_y {} is not the box vertical midpoint {}",
                text.anchor_y,
                text.y + text.h / 2.0
            ));
        }
    }
    if text.line_height < 0.0 {
        errors.push(format!("{path}: line_height cannot be negative"));
    }
    if !finite(text.pivot[0]) || !finite(text.pivot[1]) {
        errors.push(format!("{path}: pivot must be finite"));
    }
    validate_affine(text.transform, path, errors);
}

fn validate_text(text: &TextData, path: &str, ids: &mut HashSet<String>, errors: &mut Vec<String>) {
    if !text.id.is_empty() && !ids.insert(text.id.clone()) {
        errors.push(format!("{path}: duplicate id {:?}", text.id));
    }
    validate_text_geometry(text, path, errors);
}

fn validate_input(
    input: &InputData,
    path: &str,
    ids: &mut HashSet<String>,
    enforce_unique_ids: bool,
    errors: &mut Vec<String>,
) {
    if enforce_unique_ids && !input.id.is_empty() && !ids.insert(input.id.clone()) {
        errors.push(format!("{path}: duplicate id {:?}", input.id));
    }
    if matches!(input.max_length, Some(0)) {
        errors.push(format!("{path}: max_length must be at least 1"));
    }
    if !input.inset.iter().copied().all(finite) {
        errors.push(format!("{path}: inset values must be finite"));
    }
    if !positive(input.style.size) {
        errors.push(format!("{path}: input style size must be positive"));
    }
    validate_paint_colour(&input.style.colour, path, "style.colour", errors);
    if !(400..=700).contains(&input.style.weight) {
        errors.push(format!("{path}: input style weight must be in 400..=700"));
    }
    if !finite(input.style.line_height) || !finite(input.style.letter_spacing) {
        errors.push(format!("{path}: input style geometry must be finite"));
    }
    if input.style.line_height < 0.0 {
        errors.push(format!(
            "{path}: input style line_height cannot be negative"
        ));
    }
}

fn validate_cell(
    cell: &CellData,
    path: &str,
    ids: &mut HashSet<String>,
    targets: &mut HashSet<String>,
    enforce_unique_ids: bool,
    errors: &mut Vec<String>,
) {
    if cell.id.is_empty() {
        errors.push(format!("{path}: cell id is empty"));
    } else {
        if enforce_unique_ids && !ids.insert(cell.id.clone()) {
            errors.push(format!("{path}: duplicate id {:?}", cell.id));
        }
        targets.insert(cell.id.clone());
    }
    if !finite(cell.x) || !finite(cell.y) || !positive(cell.w) || !positive(cell.h) {
        errors.push(format!(
            "{path}: cell geometry must be finite with positive width and height"
        ));
    }
    if let Some(hit_box) = cell.hit_box
        && (!finite(hit_box.x)
            || !finite(hit_box.y)
            || !positive(hit_box.w)
            || !positive(hit_box.h))
    {
        errors.push(format!(
            "{path}: hit_box must be finite with positive width and height"
        ));
    }
    for (index, input) in cell.inputs.iter().enumerate() {
        let input_path = format!("{path}.inputs[{index}]");
        if !input.id.is_empty() {
            targets.insert(input.id.clone());
        }
        validate_input(input, &input_path, ids, enforce_unique_ids, errors);
    }
    if !cell.inputs.is_empty() && cell.field_kind == Some(FieldKind::Comb) {
        errors.push(format!(
            "{path}: a comb cell fills comb slot inputs, not direct inputs"
        ));
    }
    match cell.field_kind {
        Some(FieldKind::Comb) => {
            if cell.comb.is_none() {
                errors.push(format!("{path}: comb field_kind requires comb geometry"));
            }
            if cell.comb_slots.is_empty() {
                errors.push(format!("{path}: comb field_kind requires comb_slots"));
            }
        }
        Some(FieldKind::Text) => {
            if cell.comb.is_some() || !cell.comb_slots.is_empty() {
                errors.push(format!(
                    "{path}: text field_kind cannot have comb geometry or comb_slots"
                ));
            }
        }
        None => {
            if cell.comb.is_some() {
                errors.push(format!("{path}: comb geometry requires comb field_kind"));
            }
            if cell.comb_slots.iter().any(|slot| slot.input.is_some()) {
                errors.push(format!("{path}: comb slot inputs require comb field_kind"));
            }
        }
    }
    if let Some(comb) = &cell.comb {
        let count = cell.comb_slots.len() as u32;
        if comb.capacity != count {
            errors.push(format!(
                "{path}: comb capacity {} does not match {count} comb_slots",
                comb.capacity
            ));
        }
        if comb.slots != count {
            errors.push(format!(
                "{path}: comb slots {} does not match {count} comb_slots",
                comb.slots
            ));
        }
        if !positive(comb.pitch) {
            errors.push(format!("{path}: comb pitch must be positive"));
        }
        if count == 0 {
            errors.push(format!("{path}: comb has no slots"));
        }
        for (expected, slot) in cell.comb_slots.iter().enumerate() {
            let slot_path = format!("{path}.comb_slots[{expected}]");
            if slot.index != expected as u32 {
                errors.push(format!(
                    "{slot_path}: slot index {} is out of order",
                    slot.index
                ));
            }
            if !finite(slot.x) || !finite(slot.y) || !positive(slot.w) || !positive(slot.h) {
                errors.push(format!(
                    "{slot_path}: slot geometry must be finite with positive width and height"
                ));
            }
            if let Some(input) = &slot.input {
                if !input.id.is_empty() {
                    targets.insert(input.id.clone());
                }
                validate_input(input, &slot_path, ids, enforce_unique_ids, errors);
            }
        }
        if cell.comb_slots.len() > 1 {
            let mut advances: Vec<f64> = cell
                .comb_slots
                .windows(2)
                .filter(|pair| (pair[1].y - pair[0].y).abs() <= 0.03)
                .map(|pair| pair[1].x - pair[0].x)
                .filter(|delta| finite(*delta) && *delta > 0.0)
                .collect();
            advances.sort_by(f64::total_cmp);
            if advances.is_empty() {
                errors.push(format!(
                    "{path}: comb has no positive same-row slot advance"
                ));
            } else {
                let middle = advances.len() / 2;
                let median = if advances.len() % 2 == 1 {
                    advances[middle]
                } else {
                    f64::midpoint(advances[middle - 1], advances[middle])
                };
                if (median - comb.pitch).abs() > 0.03 {
                    errors.push(format!(
                        "{path}: comb pitch {} does not match median slot x advance {median}",
                        comb.pitch
                    ));
                }
            }
        }
    } else if !cell.comb_slots.is_empty() {
        errors.push(format!("{path}: comb_slots require a comb geometry"));
    }
}

fn validate_rule6_layout(
    layout: &Rule6PageLayoutData,
    form_page: usize,
    cell_ids: &HashSet<&str>,
    path: &str,
    errors: &mut Vec<String>,
) {
    if layout.page == 0 {
        errors.push(format!("{path}: page must be 1-based"));
    } else if layout.page as usize != form_page {
        errors.push(format!(
            "{path}: page {} does not match committed form-page sequence {form_page}",
            layout.page
        ));
    }
    if layout.rule6_fields.is_empty() {
        errors.push(format!("{path}: rule6_fields is empty"));
    }
    if layout.bands.is_empty() {
        errors.push(format!("{path}: bands is empty"));
    }
    let mut band_ids = HashSet::new();
    for (index, band) in layout.bands.iter().enumerate() {
        let band_path = format!("{path}.bands[{index}]");
        if band.id.is_empty() {
            errors.push(format!("{band_path}: id is empty"));
        } else if !band_ids.insert(band.id.as_str()) {
            errors.push(format!("{band_path}: duplicate band id {:?}", band.id));
        }
        if band.kind.is_empty() {
            errors.push(format!("{band_path}: kind is empty"));
        }
        if !finite(band.y0) || !finite(band.y1) || band.y1 <= band.y0 {
            errors.push(format!(
                "{band_path}: y0/y1 must be finite and strictly increasing"
            ));
        }
        if let Some(min_height) = band.min_height_pt {
            if !positive(min_height) {
                errors.push(format!(
                    "{band_path}: min_height_pt must be positive and finite"
                ));
            } else if finite(band.y0) && finite(band.y1) && min_height > band.y1 - band.y0 {
                errors.push(format!(
                    "{band_path}: min_height_pt exceeds the band height"
                ));
            }
        }
    }
    let mut field_keys = HashSet::new();
    for (index, field) in layout.rule6_fields.iter().enumerate() {
        let field_path = format!("{path}.rule6_fields[{index}]");
        if field.writer_key.is_empty() {
            errors.push(format!("{field_path}: writer_key is empty"));
        } else if !field_keys.insert(field.writer_key.as_str()) {
            errors.push(format!(
                "{field_path}: duplicate writer_key {:?}",
                field.writer_key
            ));
        }
        if field.cell_id.is_empty() {
            errors.push(format!("{field_path}: cell_id is empty"));
        } else {
            if !cell_ids.contains(field.cell_id.as_str()) {
                errors.push(format!(
                    "{field_path}: Rule 6 field references missing page cell {:?}",
                    field.cell_id
                ));
            }
        }
        if field.band_id.is_empty() {
            errors.push(format!("{field_path}: band_id is empty"));
        } else if !band_ids.contains(field.band_id.as_str()) {
            errors.push(format!(
                "{field_path}: band_id {:?} is not one of the page-layout bands",
                field.band_id
            ));
        }
        if !finite(field.insert_after_y) || field.insert_after_y < 0.0 {
            errors.push(format!(
                "{field_path}: insert_after_y must be finite and non-negative"
            ));
        }
        if !finite(field.x0) || !finite(field.x1) || field.x1 <= field.x0 {
            errors.push(format!(
                "{field_path}: x0/x1 must be finite and strictly increasing"
            ));
        }
    }
}

fn validate_join_key(seen: &mut HashSet<String>, key: &str, errors: &mut Vec<String>) {
    if key.is_empty() {
        errors.push("writer join has an empty writer_key".to_owned());
    } else if !seen.insert(key.to_owned()) {
        errors.push(format!("writer key {key:?} is joined more than once"));
    }
}

fn check_target(targets: &HashSet<String>, id: &str, what: &str, errors: &mut Vec<String>) {
    if !targets.contains(id) {
        errors.push(format!("{what} references missing cell or input id {id:?}"));
    }
}

fn check_target_list(
    targets: &HashSet<String>,
    ids: &[String],
    what: &str,
    errors: &mut Vec<String>,
) {
    if ids.is_empty() {
        errors.push(format!("{what} has no target cell or input ids"));
    }
    for id in ids {
        check_target(targets, id, what, errors);
    }
}

/// The static, committed sheet: paper geometry, print rules, captions,
/// fillable cells and the writer joins that put values in those cells.
///
/// All coordinates, sizes, line heights, insets, pitches and letter/word
/// spacing are PostScript points (1/72 inch). CSS pixels are a generator
/// input concern and are converted before data reaches this contract.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SheetData {
    pub schema_version: u32,
    pub slug: String,
    pub form_id: String,
    #[serde(default)]
    pub negative_style: NegativeStyle,
    pub papers: Vec<SheetPaperData>,
    pub writer_cells: WriterCellsData,
}

impl SheetData {
    pub fn from_json(json: &str) -> Result<Self, crate::SheetDataError> {
        let value: serde_json::Value = serde_json::from_str(json)?;
        if let Some(found) = value.get("schema_version").and_then(|v| v.as_u64())
            && found != u64::from(SHEET_DATA_SCHEMA_VERSION)
        {
            return Err(crate::SheetDataError::SchemaVersion {
                found: u32::try_from(found).unwrap_or(u32::MAX),
                expected: SHEET_DATA_SCHEMA_VERSION,
            });
        }
        crate::json_validate::validate_sheet_value(&value)
            .map_err(crate::SheetDataError::Validation)?;
        let data: Self = serde_json::from_value(value)?;
        data.validate()?;
        crate::validate::validate_sheet(&data)
            .map_err(|error| crate::SheetDataError::Validation(error.to_string()))?;
        Ok(data)
    }

    pub fn to_json(&self) -> Result<String, crate::SheetDataError> {
        Ok(serde_json::to_string(self)?)
    }

    /// Validate the semantic rules serde cannot express. Construction in Rust
    /// is not exempt: bad committed geometry must become an error long before
    /// layout, never a release-build abort.
    pub fn validate(&self) -> Result<(), crate::SheetDataError> {
        let mut errors = Vec::new();
        if self.schema_version != SHEET_DATA_SCHEMA_VERSION {
            errors.push(format!(
                "schema_version {} does not match {SHEET_DATA_SCHEMA_VERSION}",
                self.schema_version
            ));
        }
        if self.slug.is_empty() {
            errors.push("slug is empty".to_owned());
        }
        if self.form_id.is_empty() {
            errors.push("form_id is empty".to_owned());
        }
        if self.papers.is_empty() {
            errors.push("papers is empty".to_owned());
        }
        let mut ids = HashSet::new();
        let mut targets = HashSet::new();
        let mut form_page_sequence = 0usize;
        for (paper_index, paper) in self.papers.iter().enumerate() {
            let paper_path = format!("papers[{paper_index}]");
            if !positive(paper.width) || !positive(paper.height) {
                errors.push(format!(
                    "{paper_path}: paper width and height must be positive"
                ));
            }
            if !finite(paper.content_bottom) || paper.content_bottom < 0.0 {
                errors.push(format!(
                    "{paper_path}: content_bottom must be finite and non-negative"
                ));
            }
            if paper.flow && (paper.content_bottom <= 0.0 || paper.content_bottom > paper.height) {
                errors.push(format!(
                    "{paper_path}: flow requires 0 < content_bottom <= paper height"
                ));
            }
            if paper.pages.is_empty() {
                errors.push(format!("{paper_path}: pages is empty"));
            }
            for (page_index, page) in paper.pages.iter().enumerate() {
                form_page_sequence += 1;
                let page_path = format!("{paper_path}.pages[{page_index}]");
                if !positive(page.width) || !positive(page.height) {
                    errors.push(format!(
                        "{page_path}: page width and height must be positive"
                    ));
                }
                validate_affine(page.transform, &page_path, &mut errors);
                validate_transformed_page_bounds(
                    page.width,
                    page.height,
                    page.transform,
                    paper.width,
                    paper.height,
                    &page_path,
                    &mut errors,
                );
                for (index, rule) in page.rules.iter().enumerate() {
                    validate_rule(rule, &format!("{page_path}.rules[{index}]"), &mut errors);
                }
                for (index, text) in page.captions.iter().enumerate() {
                    validate_text(
                        text,
                        &format!("{page_path}.captions[{index}]"),
                        &mut ids,
                        &mut errors,
                    );
                }
                let page_cell_ids: HashSet<&str> = page
                    .cells
                    .iter()
                    .map(|cell| cell.id.as_str())
                    .filter(|id| !id.is_empty())
                    .collect();
                let mut page_targets = HashSet::new();
                for (index, cell) in page.cells.iter().enumerate() {
                    validate_cell(
                        cell,
                        &format!("{page_path}.cells[{index}]"),
                        &mut ids,
                        &mut page_targets,
                        true,
                        &mut errors,
                    );
                }
                for (index, band) in page.bands.iter().enumerate() {
                    band.validate(&format!("{page_path}.bands[{index}]"), &mut errors);
                }
                if let Some(layout) = &page.rule6_layout {
                    validate_rule6_layout(
                        layout,
                        form_page_sequence,
                        &page_cell_ids,
                        &format!("{page_path}.rule6_layout"),
                        &mut errors,
                    );
                }
                targets.extend(page_targets);
            }
        }

        let cells = &self.writer_cells;
        if !cells.form_id.is_empty() && cells.form_id != self.form_id {
            errors.push(format!(
                "writer_cells.form_id {:?} does not match form_id {:?}",
                cells.form_id, self.form_id
            ));
        }
        if !cells.html_slug.is_empty() && cells.html_slug != self.slug {
            errors.push(format!(
                "writer_cells.html_slug {:?} does not match slug {:?}",
                cells.html_slug, self.slug
            ));
        }
        let mut writer_keys = HashSet::new();
        for join in &cells.joins {
            validate_join_key(&mut writer_keys, &join.writer_key, &mut errors);
            check_target_list(&targets, &join.html_ids, "text join", &mut errors);
        }
        for join in &cells.money_joins {
            validate_join_key(&mut writer_keys, &join.writer_key, &mut errors);
            if join.cells.is_empty() {
                errors.push("money join has no target cells".to_owned());
            }
            for money in &join.cells {
                check_target(&targets, &money.peso_html_id, "money join", &mut errors);
                if let Some(id) = &money.cent_html_id {
                    check_target(&targets, id, "money join", &mut errors);
                }
                if let Some(id) = &money.decimal_html_id {
                    check_target(&targets, id, "money join", &mut errors);
                }
            }
        }
        for join in &cells.peso_joins {
            validate_join_key(&mut writer_keys, &join.writer_key, &mut errors);
            check_target_list(&targets, &join.html_ids, "peso join", &mut errors);
        }
        for join in &cells.date_joins {
            validate_join_key(&mut writer_keys, &join.writer_key, &mut errors);
            check_target(&targets, &join.mm_html_id, "date join", &mut errors);
            if let Some(id) = &join.dd_html_id {
                check_target(&targets, id, "date join", &mut errors);
            }
            check_target(&targets, &join.yyyy_html_id, "date join", &mut errors);
        }
        for join in &cells.xbox_joins {
            validate_join_key(&mut writer_keys, &join.writer_key, &mut errors);
            check_target_list(&targets, &join.html_ids, "xbox join", &mut errors);
        }
        for not_joined in &cells.not_joined {
            if not_joined.writer_keys.is_empty() {
                errors.push("not_joined has no writer keys".to_owned());
            }
            if not_joined.writer_keys.iter().any(|key| key.is_empty()) {
                errors.push("not_joined contains an empty writer key".to_owned());
            }
            if not_joined.reason.is_empty() {
                errors.push("not_joined has an empty reason".to_owned());
            }
        }
        for not_joined_cell in &cells.not_joined_cells {
            check_target(
                &targets,
                &not_joined_cell.html_id,
                "not-joined cell",
                &mut errors,
            );
            if not_joined_cell.reason.is_empty() {
                errors.push("not_joined_cells contains an empty reason".to_owned());
            }
        }
        for issue in crate::validate::validation_issues(self) {
            errors.push(format!("{}: {}", issue.path, issue.message));
        }
        if errors.is_empty() {
            Ok(())
        } else {
            Err(crate::SheetDataError::Validation(errors.join("; ")))
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum NegativeStyle {
    #[default]
    Minus,
    Parentheses,
}

/// One output paper. `width` and `height` are the physical paper size in
/// points, y-down from the paper's top-left. They are not the browser's
/// `.sheet` content-box height. Flow sheets may produce extra output pages;
/// every output page still has this size.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SheetPaperData {
    pub label: String,
    /// True when content can continue onto generated flow pages. A missing
    /// `flow` means false, and a missing `content_bottom` means zero: both are
    /// explicit compatibility defaults, never inferred from geometry.
    #[serde(default)]
    pub flow: bool,
    pub width: f64,
    pub height: f64,
    #[serde(default)]
    pub content_bottom: f64,
    pub pages: Vec<FormPageData>,
}

/// One form page. `transform` is the final form-page-to-paper affine after
/// the paper fit and page placement; every consumer uses it unchanged. Missing
/// matrices in this contract mean the identity transform by explicit default.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FormPageData {
    pub width: f64,
    pub height: f64,
    #[serde(default = "identity_matrix")]
    pub transform: [f64; 6],
    #[serde(default)]
    pub rules: Vec<RuleData>,
    #[serde(default)]
    pub captions: Vec<TextData>,
    #[serde(default)]
    pub cells: Vec<CellData>,
    /// Repeating-row bands on this form page, in source order. Band and row
    /// geometry is in this page's point frame except where a nested type
    /// documents row-relative coordinates.
    #[serde(default)]
    pub bands: Vec<BandTemplateData>,
    /// The Rule 6 page-layout contract copied from the writer's
    /// `formgen-page-layout` metadata. Present only on pages that have Rule 6
    /// specify fields; absent on every other page and in older sheet data.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rule6_layout: Option<Rule6PageLayoutData>,
}

/// The page-layout facts the Rule 6 writer reads for one form page. `bands`
/// is the page's vertical band segmentation, not the repeating-row templates
/// in [`FormPageData::bands`]. All coordinates are in the form page's point
/// frame.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Rule6PageLayoutData {
    /// The writer layout's 1-based form-page number. It must match this
    /// page's sequence in the committed sheet.
    pub page: u32,
    #[serde(default)]
    pub bands: Vec<Rule6LayoutBandData>,
    #[serde(default)]
    pub rule6_fields: Vec<Rule6FieldData>,
}

/// One vertical page-layout band used by Rule 6 room accounting and elastic
/// shrinking. `kind` is the writer's kind string (`trailing_space`,
/// `elastic_box`, `plain_block`, and the other formgen kinds).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Rule6LayoutBandData {
    pub id: String,
    pub kind: String,
    pub y0: f64,
    pub y1: f64,
    #[serde(default)]
    pub min_height_pt: Option<f64>,
}

/// One inline "(specify)" field that can overflow onto an inserted Rule 6
/// band. `x0`/`x1` are the row span in form-page points; `insert_after_y` is
/// the writer's unsnapped row-bottom position in the same frame.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Rule6FieldData {
    pub writer_key: String,
    pub cell_id: String,
    pub band_id: String,
    pub insert_after_y: f64,
    pub x0: f64,
    pub x1: f64,
}

/// A painted print rule in form-page points. The enum keeps the operation
/// kind explicit while preserving the source order in `FormPageData::rules`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
#[non_exhaustive]
pub enum RuleData {
    Rect(RectRule),
    Path(PathRule),
    Image(ImageRule),
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RectRule {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
    /// SVG/CSS paint colour. Empty means no fill; it is not black.
    #[serde(default)]
    pub fill: String,
    /// SVG/CSS paint colour. Empty means no stroke; it is not black.
    #[serde(default)]
    pub stroke: String,
    #[serde(default)]
    pub stroke_width: f64,
    #[serde(default = "identity_matrix")]
    pub matrix: [f64; 6],
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PathRule {
    pub d: String,
    /// SVG/CSS paint colour. Empty means no fill; it is not black.
    #[serde(default)]
    pub fill: String,
    /// SVG/CSS paint colour. Empty means no stroke; it is not black.
    #[serde(default)]
    pub stroke: String,
    #[serde(default)]
    pub stroke_width: f64,
    /// SVG fill-rule name; empty means the painter's default nonzero rule.
    #[serde(default)]
    pub fill_rule: String,
    #[serde(default = "identity_matrix")]
    pub matrix: [f64; 6],
}

/// An image exactly fills its `x/y/w/h` box after `matrix`; no aspect-ratio
/// fitting is applied. `href` is a self-contained `data:image/...` URL, so a
/// committed sheet remains printable after it is embedded and no external
/// resolution or filesystem access is part of the contract. Painters report
/// an undecodable image through their `Painter::Error`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ImageRule {
    pub href: String,
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
    #[serde(default = "identity_matrix")]
    pub matrix: [f64; 6],
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum TextAlign {
    #[default]
    Left,
    Center,
    Right,
    Justify,
}

/// The vertical anchor a painter uses for a text run. `Baseline` is the
/// alphabetic baseline; `Middle` is the vertical midpoint of the content
/// box for boxed field text.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum TextAnchor {
    Baseline,
    Middle,
}

/// The alphabetic baseline corresponding to a middle-anchored run in one of
/// the frozen print faces. The factors are the hhea ascent/descent metrics of
/// the committed Arimo and Tinos fonts; the HTML canvas path used the same
/// centre-of-line-box contract.
pub(crate) fn baseline_y_for_middle(face: &str, size: f64, middle_y: f64) -> f64 {
    let (ascent, descent, units) = match face {
        "Tinos" => (1825.0, 443.0, 2048.0),
        _ => (1854.0, 434.0, 2048.0),
    };
    middle_y + size * (ascent - descent) / (2.0 * units)
}

/// A resolved text run in form-page points. Captions use this statically;
/// filled values use it inside `FilledTextRun` after the fill chooses the
/// final size and split.
///
/// `x` is the run box's left edge and `y` its top in y-down page coordinates.
/// Positive `w`/`h` are the alignment and layout box; `clip` decides whether glyphs are
/// clipped to that box, so centred or right-aligned unclipped text still keeps
/// its positive layout width. `TextOp` carries this left edge separately as
/// `box_x` because its `x` is the alignment anchor. `anchor_y` is the absolute
/// y in the owning page or strip coordinate frame of the vertical anchor named
/// by `anchor`; it is required so a missing field cannot silently draw at the
/// page top. `pivot` is the transform-origin relative to `x`/`y` (the CSS
/// box-centre semantics are made explicit by the generator). It is independent
/// of `anchor_y`.
#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TextData {
    #[serde(default)]
    pub id: String,
    /// Zero-based ordinal of the source text element in the print document.
    /// Captions and field-value spans share one ordering. Generated text that
    /// did not come from the source document leaves this unset.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_index: Option<u32>,
    pub text: String,
    pub x: f64,
    pub y: f64,
    #[serde(default)]
    pub w: f64,
    #[serde(default)]
    pub h: f64,
    pub face: String,
    pub size: f64,
    #[serde(default = "default_weight")]
    pub weight: u16,
    #[serde(default)]
    pub italic: bool,
    #[serde(default = "default_colour")]
    pub colour: String,
    #[serde(default)]
    pub align: TextAlign,
    pub anchor: TextAnchor,
    pub anchor_y: f64,
    pub pivot: [f64; 2],
    #[serde(default = "identity_matrix")]
    pub transform: [f64; 6],
    /// Letter spacing in points.
    #[serde(default)]
    pub letter_spacing: f64,
    /// Word spacing in points.
    #[serde(default)]
    pub word_spacing: f64,
    /// Line box height in points. Zero means the face's natural line height.
    #[serde(default)]
    pub line_height: f64,
    /// Whether long text wraps inside its content box before shrinking.
    #[serde(default)]
    pub wrap: bool,
    /// Whether painters clip glyphs to the positive `w`/`h` layout box.
    /// Required explicitly: unclipped runs must say `false`, even when the
    /// box dimensions are zero.
    pub clip: bool,
    /// Whether this run needs font fallback beyond its nominal embedded face:
    /// the frozen HTML marked the family unresolved, or the text carries a
    /// glyph the embedded face does not cover.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub font_fallback: bool,
}

fn default_weight() -> u16 {
    400
}

fn default_colour() -> String {
    "#000000".to_owned()
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum FieldKind {
    #[default]
    Text,
    Comb,
}

/// The effective hit box SheetDoc exposes for a cell. Label and continuation
/// cells can hit-test a smaller or derived box while keeping their raw
/// geometry for the fill and continuation layout.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CellHitBox {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

/// A catalogued cell and the geometry its inputs need. `x/y/w/h` are the raw
/// cell box in form-page points. Direct inputs fill the cell box; comb inputs
/// fill their slot boxes. Inputs can also belong to a label cell when the print
/// filler promotes an explicitly joined empty box; that carriage does not make
/// the cell a hit-testable form field. Non-fillable cells stay in the data
/// because overflow and continuation layout use their positions.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CellData {
    pub id: String,
    #[serde(default)]
    pub writer_key: String,
    #[serde(default)]
    pub field_name: String,
    #[serde(default)]
    pub field_kind: Option<FieldKind>,
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
    #[serde(default)]
    pub hit_box: Option<CellHitBox>,
    #[serde(default)]
    pub inputs: Vec<InputData>,
    #[serde(default)]
    pub comb: Option<CombData>,
    #[serde(default)]
    pub comb_slots: Vec<CombSlotData>,
}

impl CellData {
    pub fn hit_box(&self) -> CellHitBox {
        self.hit_box.unwrap_or(CellHitBox {
            x: self.x,
            y: self.y,
            w: self.w,
            h: self.h,
        })
    }

    /// A cell hit-tests as a form field exactly when the generator gave it a
    /// field kind.
    pub fn fillable(&self) -> bool {
        self.field_kind.is_some()
    }
}

/// Comb input geometry. Capacity and slots both mean the number of slot boxes
/// and must equal it. `pitch` is the nominal x advance between consecutive
/// slot left edges in the same page-absolute coordinate frame as cells and
/// runs: it is the median same-row advance, so print-rule quantization and a
/// deliberate wide section gap do not make the exact slot boxes ambiguous.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CombData {
    pub capacity: u32,
    pub slots: u32,
    pub pitch: f64,
}

/// One comb slot. Its box is page-absolute, the same frame as the owning
/// cell and every text run; consumers must not add the cell origin again.
/// `input` is `None` for a printed or caption-covered slot the fill cannot
/// use; the box remains because it is part of the visible comb geometry.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CombSlotData {
    pub index: u32,
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
    pub input: Option<InputData>,
}

/// The geometry-independent input data the fill needs. `inset` is the input's
/// inset inside its cell or slot box `[top, right, bottom, left]`, in points.
/// Lane-A sheet data has no explicit writer-value-padding marker yet; newer
/// sheets fold the HTML writer's generated 1/2 pt right padding into this
/// inset. The fill therefore detects that conversion from the uniform inset
/// fractions for compatibility with pre-padding sheets.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct InputData {
    #[serde(default)]
    pub id: String,
    /// Zero-based ordinal of this input's replacement span in the print
    /// document. Captions and field-value spans share one ordering. Inputs in
    /// row templates are not rendered source elements and leave this unset.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_index: Option<u32>,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub max_length: Option<u32>,
    #[serde(default)]
    pub inset: [f64; 4],
    pub style: InputStyle,
}

/// The field typeface and placement rules resolved from the sheet's font
/// classes and input style. Values may be shrunk by the fill; the final size
/// belongs to `FilledTextRun`, not here.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct InputStyle {
    pub face: String,
    pub size: f64,
    /// Line box height in points; zero means the face's natural line height.
    #[serde(default)]
    pub line_height: f64,
    /// Letter spacing in points.
    #[serde(default)]
    pub letter_spacing: f64,
    #[serde(default = "default_weight")]
    pub weight: u16,
    #[serde(default)]
    pub italic: bool,
    #[serde(default = "default_colour")]
    pub colour: String,
    #[serde(default)]
    pub align: TextAlign,
    #[serde(default)]
    pub wrap: bool,
}

/// The writer-cell joins after every built-in and per-sheet merge. `html_id`
/// names are kept because they are the stable frozen-sheet cell/input ids.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WriterCellsData {
    #[serde(default)]
    pub form_id: String,
    #[serde(default)]
    pub html_slug: String,
    #[serde(default)]
    pub rule: String,
    #[serde(default)]
    pub joins: Vec<TextJoin>,
    #[serde(default)]
    pub money_joins: Vec<MoneyJoin>,
    #[serde(default)]
    pub peso_joins: Vec<PesoJoin>,
    #[serde(default)]
    pub date_joins: Vec<DateJoin>,
    #[serde(default)]
    pub xbox_joins: Vec<XboxJoin>,
    /// Explicit derived writer values (donor/estate line, concat, short-date
    /// and tick semantics), the single source for those operations.
    #[serde(default)]
    pub derived_joins: Vec<DerivedJoinData>,
    /// Print-only rewrites applied before writer values are joined.
    #[serde(default)]
    pub rewrites: Vec<WriterRewriteData>,
    #[serde(default)]
    pub not_joined: Vec<NotJoined>,
    #[serde(default)]
    pub not_joined_cells: Vec<NotJoinedCell>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TextJoin {
    pub writer_key: String,
    pub html_ids: Vec<String>,
    #[serde(default)]
    pub catalog_id: Option<String>,
    #[serde(default)]
    pub printed: Option<String>,
    #[serde(default)]
    pub reason: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MoneyCells {
    pub peso_html_id: String,
    #[serde(default)]
    pub cent_html_id: Option<String>,
    #[serde(default)]
    pub decimal_html_id: Option<String>,
    #[serde(default)]
    pub point_slot: bool,
    #[serde(default)]
    pub peso_catalog_id: Option<String>,
    #[serde(default)]
    pub cent_catalog_id: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MoneyJoin {
    pub writer_key: String,
    pub cells: Vec<MoneyCells>,
    #[serde(default)]
    pub printed: Option<String>,
    #[serde(default)]
    pub reason: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PesoJoin {
    pub writer_key: String,
    pub html_ids: Vec<String>,
    #[serde(default)]
    pub printed: Option<String>,
    #[serde(default)]
    pub reason: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DateJoin {
    pub writer_key: String,
    pub mm_html_id: String,
    #[serde(default)]
    pub dd_html_id: Option<String>,
    pub yyyy_html_id: String,
    #[serde(default)]
    pub printed: Option<String>,
    #[serde(default)]
    pub reason: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct XboxJoin {
    pub writer_key: String,
    pub html_ids: Vec<String>,
    #[serde(default)]
    pub catalog_id: Option<String>,
    #[serde(default)]
    pub printed: Option<String>,
    #[serde(default)]
    pub reason: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NotJoined {
    pub writer_keys: Vec<String>,
    pub reason: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NotJoinedCell {
    pub html_id: String,
    pub reason: String,
}

/// The sheet after filling: the static geometry plus every final value run.
/// It is self-contained so layout never consults a fill map or another model.
#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FilledSheet {
    pub schema_version: u32,
    pub slug: String,
    pub form_id: String,
    pub papers: Vec<FilledPaper>,
}

impl FilledSheet {
    /// The unfilled form of static sheet data, ready for a fill to attach runs.
    pub fn empty(data: &SheetData) -> Self {
        Self {
            schema_version: FILLED_SHEET_SCHEMA_VERSION,
            slug: data.slug.clone(),
            form_id: data.form_id.clone(),
            papers: data
                .papers
                .iter()
                .map(|paper| FilledPaper {
                    label: paper.label.clone(),
                    flow: paper.flow,
                    width: paper.width,
                    height: paper.height,
                    content_bottom: paper.content_bottom,
                    pages: paper
                        .pages
                        .iter()
                        .map(|page| FilledPage {
                            width: page.width,
                            height: page.height,
                            transform: page.transform,
                            rules: page.rules.clone(),
                            captions: page.captions.clone(),
                            cells: page
                                .cells
                                .iter()
                                .map(|cell| FilledCell {
                                    cell: cell.clone(),
                                    runs: Vec::new(),
                                })
                                .collect(),
                        })
                        .collect(),
                    strips: Vec::new(),
                })
                .collect(),
        }
    }

    pub fn from_json(json: &str) -> Result<Self, crate::SheetDataError> {
        let value: serde_json::Value = serde_json::from_str(json)?;
        if let Some(found) = value.get("schema_version").and_then(|v| v.as_u64())
            && found != u64::from(FILLED_SHEET_SCHEMA_VERSION)
        {
            return Err(crate::SheetDataError::SchemaVersion {
                found: u32::try_from(found).unwrap_or(u32::MAX),
                expected: FILLED_SHEET_SCHEMA_VERSION,
            });
        }
        let data: Self = serde_json::from_value(value)?;
        data.validate()?;
        Ok(data)
    }

    pub fn validate(&self) -> Result<(), crate::SheetDataError> {
        let mut errors = Vec::new();
        if self.schema_version != FILLED_SHEET_SCHEMA_VERSION {
            errors.push(format!(
                "filled schema_version {} does not match {FILLED_SHEET_SCHEMA_VERSION}",
                self.schema_version
            ));
        }
        if self.papers.is_empty() {
            errors.push("papers is empty".to_owned());
        }
        for (paper_index, paper) in self.papers.iter().enumerate() {
            let paper_path = format!("papers[{paper_index}]");
            if !positive(paper.width) || !positive(paper.height) {
                errors.push(format!(
                    "{paper_path}: paper width and height must be positive"
                ));
            }
            if !finite(paper.content_bottom) || paper.content_bottom < 0.0 {
                errors.push(format!(
                    "{paper_path}: content_bottom must be finite and non-negative"
                ));
            }
            if paper.flow && (paper.content_bottom <= 0.0 || paper.content_bottom > paper.height) {
                errors.push(format!(
                    "{paper_path}: flow requires 0 < content_bottom <= paper height"
                ));
            }
            if paper.pages.is_empty() && paper.strips.is_empty() {
                errors.push(format!("{paper_path}: pages is empty"));
            }
            for (page_index, page) in paper.pages.iter().enumerate() {
                let mut ids = HashSet::new();
                let mut targets = HashSet::new();
                let page_path = format!("{paper_path}.pages[{page_index}]");
                if !positive(page.width) || !positive(page.height) {
                    errors.push(format!(
                        "{page_path}: page width and height must be positive"
                    ));
                }
                validate_affine(page.transform, &page_path, &mut errors);
                validate_transformed_page_bounds(
                    page.width,
                    page.height,
                    page.transform,
                    paper.width,
                    paper.height,
                    &page_path,
                    &mut errors,
                );
                for (index, rule) in page.rules.iter().enumerate() {
                    validate_rule(rule, &format!("{page_path}.rules[{index}]"), &mut errors);
                }
                for (index, text) in page.captions.iter().enumerate() {
                    validate_text(
                        text,
                        &format!("{page_path}.captions[{index}]"),
                        &mut ids,
                        &mut errors,
                    );
                }
                for (index, cell) in page.cells.iter().enumerate() {
                    validate_cell(
                        &cell.cell,
                        &format!("{page_path}.cells[{index}]"),
                        &mut ids,
                        &mut targets,
                        false,
                        &mut errors,
                    );
                    for (run_index, run) in cell.runs.iter().enumerate() {
                        let run_path = format!("{page_path}.cells[{index}].runs[{run_index}]");
                        if let Some(backing) = &run.backing {
                            validate_rule(
                                &RuleData::Rect(backing.clone()),
                                &format!("{run_path}.backing"),
                                &mut errors,
                            );
                        }
                        validate_text_geometry(&run.text, &run_path, &mut errors);
                    }
                }
            }
            for (strip_index, strip) in paper.strips.iter().enumerate() {
                let mut ids = HashSet::new();
                let mut targets = HashSet::new();
                let strip_path = format!("{paper_path}.strips[{strip_index}]");
                if !positive(strip.width) || !positive(strip.height) {
                    errors.push(format!(
                        "{strip_path}: strip width and height must be positive"
                    ));
                }
                validate_affine(strip.transform, &strip_path, &mut errors);
                validate_transformed_page_bounds(
                    strip.width,
                    strip.height,
                    strip.transform,
                    paper.width,
                    paper.height,
                    &strip_path,
                    &mut errors,
                );
                if let Some(clip) = &strip.clip {
                    validate_clip_rect(clip, &strip_path, &mut errors);
                }
                let strict_child_bounds = strip.clip.is_none();
                for (index, rule) in strip.rules.iter().enumerate() {
                    let rule_path = format!("{strip_path}.rules[{index}]");
                    validate_rule(rule, &rule_path, &mut errors);
                    if strict_child_bounds {
                        match rule {
                            RuleData::Rect(rect) => validate_child_box(
                                (rect.x, rect.y, rect.w, rect.h),
                                (strip.width, strip.height),
                                &rule_path,
                                &mut errors,
                            ),
                            RuleData::Image(image) => validate_child_box(
                                (image.x, image.y, image.w, image.h),
                                (strip.width, strip.height),
                                &rule_path,
                                &mut errors,
                            ),
                            RuleData::Path(_) => {}
                        }
                    }
                }
                for (index, text) in strip.captions.iter().enumerate() {
                    let text_path = format!("{strip_path}.captions[{index}]");
                    validate_text(text, &text_path, &mut ids, &mut errors);
                    if strict_child_bounds {
                        validate_child_box(
                            (text.x, text.y, text.w, text.h),
                            (strip.width, strip.height),
                            &text_path,
                            &mut errors,
                        );
                    }
                }
                for (index, cell) in strip.cells.iter().enumerate() {
                    let cell_path = format!("{strip_path}.cells[{index}]");
                    validate_cell(
                        &cell.cell,
                        &cell_path,
                        &mut ids,
                        &mut targets,
                        false,
                        &mut errors,
                    );
                    if strict_child_bounds {
                        validate_child_box(
                            (cell.cell.x, cell.cell.y, cell.cell.w, cell.cell.h),
                            (strip.width, strip.height),
                            &cell_path,
                            &mut errors,
                        );
                    }
                    for (run_index, run) in cell.runs.iter().enumerate() {
                        let run_path = format!("{strip_path}.cells[{index}].runs[{run_index}]");
                        if let Some(backing) = &run.backing {
                            validate_rule(
                                &RuleData::Rect(backing.clone()),
                                &format!("{run_path}.backing"),
                                &mut errors,
                            );
                        }
                        validate_text_geometry(&run.text, &run_path, &mut errors);
                    }
                }
                if let FlowPlacement::Overlay { page_index } = strip.placement
                    && page_index >= paper.pages.len()
                {
                    errors.push(format!(
                        "{strip_path}: overlay page_index {page_index} has only {} pages",
                        paper.pages.len()
                    ));
                }
            }
        }
        if errors.is_empty() {
            Ok(())
        } else {
            Err(crate::SheetDataError::Validation(errors.join("; ")))
        }
    }
}

#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FilledPaper {
    pub label: String,
    #[serde(default)]
    pub flow: bool,
    pub width: f64,
    pub height: f64,
    #[serde(default)]
    pub content_bottom: f64,
    pub pages: Vec<FilledPage>,
    /// Continuation, band, receipt and test-send strips. Lane B owns the
    /// fill/layout seam; continuation and band producers write through it.
    #[serde(default)]
    pub strips: Vec<FlowStrip>,
}

impl FilledPaper {
    /// The size of the paper's first printed page: its form page's own, or
    /// that of the first strip that is a page of its own. A BIR letter opened
    /// by itself has only such strips.
    pub fn first_page_size(&self) -> Option<(f64, f64)> {
        let strip_page = || {
            self.strips
                .iter()
                .find(|strip| strip.placement == FlowPlacement::Page)
                .map(|strip| (strip.width, strip.height))
        };
        self.pages
            .first()
            .map(|page| (page.width, page.height))
            .or_else(strip_page)
    }
}

#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FilledPage {
    pub width: f64,
    pub height: f64,
    #[serde(default = "identity_matrix")]
    pub transform: [f64; 6],
    #[serde(default)]
    pub rules: Vec<RuleData>,
    #[serde(default)]
    pub captions: Vec<TextData>,
    #[serde(default)]
    pub cells: Vec<FilledCell>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum FlowStripKind {
    Continuation,
    Band,
    Receipt,
    TestSend,
}

/// Where a flow strip prints. Continuation, band and receipt strips are
/// normally separate pages; a test-send strip overlays one existing form page.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
#[non_exhaustive]
pub enum FlowPlacement {
    Page,
    Overlay { page_index: usize },
}

/// A rectangular clip region in a flow strip's own y-down coordinate frame.
/// Unlike a text run's layout-box clip, this is a group clip: painters align
/// and lay out every child from its unchanged geometry first, then discard ink
/// outside the rectangle after transforming it with the strip matrix.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ClipRect {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

/// A self-contained flow strip. Geometry is in the strip's own y-down points;
/// `transform` maps it into paper coordinates and already includes its
/// placement. Overlay `page_index` is an index in the owning paper's `pages`,
/// not in the final output page list. Width and height are the strip's own
/// positive extent before `transform`; layout validates them but does not
/// otherwise need them because every child carries explicit geometry. When
/// `clip` is present, child geometry may extend beyond the strip's nominal
/// extent and the emitted clip operation bounds the visible ink instead.
#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FlowStrip {
    pub kind: FlowStripKind,
    #[serde(default)]
    pub id: String,
    pub placement: FlowPlacement,
    pub width: f64,
    pub height: f64,
    #[serde(default = "identity_matrix")]
    pub transform: [f64; 6],
    #[serde(default)]
    pub clip: Option<ClipRect>,
    #[serde(default)]
    pub rules: Vec<RuleData>,
    #[serde(default)]
    pub captions: Vec<TextData>,
    #[serde(default)]
    pub cells: Vec<FilledCell>,
}

#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FilledCell {
    pub cell: CellData,
    #[serde(default)]
    pub runs: Vec<FilledTextRun>,
}

/// One final printed value run. `input_id` and `slot_index` preserve the
/// fill's slot split; `text` carries the exact text printed in that run.
#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FilledTextRun {
    #[serde(default)]
    pub input_id: Option<String>,
    #[serde(default)]
    pub slot_index: Option<u32>,
    /// A rectangle painted immediately before this run, in the run's source
    /// coordinate frame. Generated replacement inputs use it for opaque
    /// backing over preprinted form text.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub backing: Option<RectRule>,
    pub text: TextData,
}

impl fmt::Debug for TextData {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("TextData")
            .field("id", &self.id)
            .field("source_index", &self.source_index)
            .field("text", &RedactedText(&self.text))
            .field("x", &self.x)
            .field("y", &self.y)
            .field("w", &self.w)
            .field("h", &self.h)
            .field("face", &self.face)
            .field("size", &self.size)
            .field("weight", &self.weight)
            .field("italic", &self.italic)
            .field("colour", &self.colour)
            .field("align", &self.align)
            .field("anchor", &self.anchor)
            .field("anchor_y", &self.anchor_y)
            .field("pivot", &self.pivot)
            .field("transform", &self.transform)
            .field("letter_spacing", &self.letter_spacing)
            .field("word_spacing", &self.word_spacing)
            .field("line_height", &self.line_height)
            .field("wrap", &self.wrap)
            .field("clip", &self.clip)
            .field("font_fallback", &self.font_fallback)
            .finish()
    }
}

impl fmt::Debug for FilledSheet {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("FilledSheet")
            .field("schema_version", &self.schema_version)
            .field("slug", &self.slug)
            .field("form_id", &self.form_id)
            .field("papers_len", &self.papers.len())
            .finish()
    }
}

impl fmt::Debug for FilledPaper {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("FilledPaper")
            .field("label", &self.label)
            .field("flow", &self.flow)
            .field("width", &self.width)
            .field("height", &self.height)
            .field("content_bottom", &self.content_bottom)
            .field("pages_len", &self.pages.len())
            .field("strips_len", &self.strips.len())
            .finish()
    }
}

impl fmt::Debug for FilledPage {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("FilledPage")
            .field("width", &self.width)
            .field("height", &self.height)
            .field("transform", &self.transform)
            .field("rules_len", &self.rules.len())
            .field("captions_len", &self.captions.len())
            .field("cells_len", &self.cells.len())
            .finish()
    }
}

impl fmt::Debug for FlowStrip {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("FlowStrip")
            .field("kind", &self.kind)
            .field("id", &self.id)
            .field("placement", &self.placement)
            .field("width", &self.width)
            .field("height", &self.height)
            .field("transform", &self.transform)
            .field("clip", &self.clip)
            .field("rules_len", &self.rules.len())
            .field("captions_len", &self.captions.len())
            .field("cells_len", &self.cells.len())
            .finish()
    }
}

impl fmt::Debug for FilledCell {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("FilledCell")
            .field("cell_id", &self.cell.id)
            .field("writer_key", &self.cell.writer_key)
            .field("runs", &self.runs)
            .finish()
    }
}

impl fmt::Debug for FilledTextRun {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("FilledTextRun")
            .field("input_id", &self.input_id)
            .field("slot_index", &self.slot_index)
            .field("backing", &self.backing)
            .field("text", &self.text)
            .finish()
    }
}
