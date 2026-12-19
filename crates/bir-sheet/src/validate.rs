//! Structural validation of committed sheet data.
//!
//! This validator is deliberately data-only. It does not know form schemas; it
//! checks internal referential integrity, unique ids in their owning scopes,
//! and the shape invariants continuation filling relies on.

use std::collections::{BTreeMap, BTreeSet};

use crate::derived::WriterRewrite;
use crate::model::SheetData;

/// One validation failure, addressed by a JSON-like path inside the sheet.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ValidationIssue {
    pub path: String,
    pub message: String,
}

/// All structural issues found in one sheet.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SheetValidationError {
    issues: Vec<ValidationIssue>,
}

impl SheetValidationError {
    pub fn issues(&self) -> &[ValidationIssue] {
        &self.issues
    }
}

impl std::fmt::Display for SheetValidationError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        for (at, issue) in self.issues.iter().enumerate() {
            if at > 0 {
                writeln!(f)?;
            }
            write!(f, "{}: {}", issue.path, issue.message)?;
        }
        Ok(())
    }
}

impl std::error::Error for SheetValidationError {}

fn issue(path: String, message: impl Into<String>) -> ValidationIssue {
    ValidationIssue {
        path,
        message: message.into(),
    }
}

fn validate_text_alphabet(text: &str, path: String, issues: &mut Vec<ValidationIssue>) {
    for ch in text.chars() {
        let allowed = ch.is_ascii() && !ch.is_control()
            || matches!(ch, '½' | '–' | '‘' | '’' | '“' | '”' | '…' | '●');
        if !allowed {
            issues.push(issue(
                path,
                format!("text contains unsupported code point U+{:04X}", ch as u32),
            ));
            return;
        }
    }
}

fn validate_source_index(
    source_index: Option<u32>,
    path: String,
    seen: &mut BTreeMap<u32, String>,
    issues: &mut Vec<ValidationIssue>,
) {
    let Some(index) = source_index else {
        issues.push(issue(path, "missing source index"));
        return;
    };
    if let Some(first) = seen.insert(index, path.clone()) {
        issues.push(issue(
            path,
            format!("source index {index} duplicates {first}"),
        ));
    }
}

/// Every structural issue in `data`, in deterministic document order.
pub fn validation_issues(data: &SheetData) -> Vec<ValidationIssue> {
    let mut issues = Vec::new();
    let mut all_cell_ids = BTreeSet::new();
    let mut writer_keys = BTreeSet::new();
    for join in &data.writer_cells.joins {
        writer_keys.insert(join.writer_key.as_str());
    }
    for join in &data.writer_cells.money_joins {
        writer_keys.insert(join.writer_key.as_str());
    }
    for join in &data.writer_cells.peso_joins {
        writer_keys.insert(join.writer_key.as_str());
    }
    for join in &data.writer_cells.date_joins {
        writer_keys.insert(join.writer_key.as_str());
    }
    for join in &data.writer_cells.xbox_joins {
        writer_keys.insert(join.writer_key.as_str());
    }
    for row in &data.writer_cells.not_joined {
        writer_keys.extend(row.writer_keys.iter().map(String::as_str));
    }
    // Derived operations are themselves the committed declaration of writer
    // sources that the HTML filler composed without a direct sheet join. Once
    // a superseded not_joined audit row is removed, those source keys may exist
    // nowhere else in the static sheet data.
    for join in &data.writer_cells.derived_joins {
        writer_keys.insert(join.writer_key.as_str());
        writer_keys.extend(join.op.sources());
    }

    let documented_writer_keys = writer_keys.clone();
    let mut derived_keys = BTreeSet::new();
    let mut derived_cells = BTreeSet::new();
    for (at, join) in data.writer_cells.derived_joins.iter().enumerate() {
        let path = format!("writer_cells.derived_joins[{at}]");
        if join.writer_key.is_empty() {
            issues.push(issue(
                format!("{path}.writer_key"),
                "derived writer key is empty",
            ));
        }
        if !derived_keys.insert(join.writer_key.as_str()) {
            issues.push(issue(
                format!("{path}.writer_key"),
                "duplicate derived writer key",
            ));
        }
        if !derived_cells.insert(join.html_id.as_str()) {
            issues.push(issue(
                format!("{path}.html_id"),
                "duplicate derived target cell",
            ));
        }
        let sources = join.op.sources();
        if sources.iter().any(|source| source.is_empty()) {
            issues.push(issue(
                format!("{path}.op"),
                "derived op has an empty source key",
            ));
        }
        if sources.is_empty() {
            issues.push(issue(format!("{path}.op"), "derived op has no source keys"));
        }
        for source in &sources {
            if !documented_writer_keys.contains(source) {
                issues.push(issue(
                    format!("{path}.op"),
                    format!("derived op source key {source} is not in the writer inventory"),
                ));
            }
        }
        match &join.op {
            crate::derived::DerivedJoinOp::Key { source }
            | crate::derived::DerivedJoinOp::Tick { source } => {
                if source != &join.writer_key {
                    issues.push(issue(
                        format!("{path}.op"),
                        "direct key/tick source must be the derived writer key",
                    ));
                }
            }
            crate::derived::DerivedJoinOp::Concat { sources } if sources.len() < 2 => {
                issues.push(issue(
                    format!("{path}.op"),
                    "concat needs at least two sources",
                ));
            }
            _ => {}
        }
        writer_keys.insert(join.writer_key.as_str());
        writer_keys.extend(sources);
    }
    for (at, rewrite) in data.writer_cells.rewrites.iter().enumerate() {
        let path = format!("writer_cells.rewrites[{at}]");
        if !writer_keys.contains(rewrite.writer_key.as_str()) {
            issues.push(issue(
                format!("{path}.writer_key"),
                "rewrite key is not a joined, derived or documented writer key",
            ));
        }
        if matches!(rewrite.rewrite, WriterRewrite::ZeroPad { width: 0 }) {
            issues.push(issue(
                format!("{path}.rewrite.width"),
                "zero_pad width must be positive",
            ));
        }
        if matches!(&rewrite.rewrite, WriterRewrite::WithoutPrefix { prefix } if prefix.trim().is_empty())
        {
            issues.push(issue(
                format!("{path}.rewrite.prefix"),
                "without_prefix needs the prefix the form prints",
            ));
        }
    }

    let mut sheet_cell_ids = BTreeSet::new();
    let mut sheet_input_ids = BTreeSet::new();
    let mut sheet_band_ids = BTreeSet::new();
    let mut source_indices = BTreeMap::new();
    for (paper_at, paper) in data.papers.iter().enumerate() {
        for (page_at, page) in paper.pages.iter().enumerate() {
            let page_path = format!("papers[{paper_at}].pages[{page_at}]");
            for (caption_at, caption) in page.captions.iter().enumerate() {
                validate_text_alphabet(
                    &caption.text,
                    format!("{page_path}.captions[{caption_at}].text"),
                    &mut issues,
                );
                validate_source_index(
                    caption.source_index,
                    format!("{page_path}.captions[{caption_at}].source_index"),
                    &mut source_indices,
                    &mut issues,
                );
            }
            let mut cell_ids = BTreeSet::new();
            for (cell_at, cell) in page.cells.iter().enumerate() {
                if !cell.id.is_empty() {
                    cell_ids.insert(cell.id.as_str());
                    if !sheet_cell_ids.insert(cell.id.as_str()) {
                        issues.push(issue(
                            format!("{page_path}.cells[{cell_at}].id"),
                            "duplicate cell id in sheet",
                        ));
                    }
                }
                for input in cell.inputs.iter().chain(
                    cell.comb_slots
                        .iter()
                        .filter_map(|slot| slot.input.as_ref()),
                ) {
                    validate_source_index(
                        input.source_index,
                        format!("{page_path}.cells[{cell_at}].inputs.source_index"),
                        &mut source_indices,
                        &mut issues,
                    );
                    if !input.id.is_empty() && !sheet_input_ids.insert(input.id.as_str()) {
                        issues.push(issue(
                            format!("{page_path}.cells[{cell_at}]"),
                            format!("duplicate input id {} in sheet", input.id),
                        ));
                    }
                }
            }
            all_cell_ids.extend(cell_ids.iter().copied());

            for (band_at, band) in page.bands.iter().enumerate() {
                let path = format!("{page_path}.bands[{band_at}]");
                if !sheet_band_ids.insert(band.id.as_str()) {
                    issues.push(issue(format!("{path}.id"), "duplicate band id in sheet"));
                }
                if band.capacity as usize != band.rows.len() {
                    issues.push(issue(
                        format!("{path}.capacity"),
                        format!(
                            "capacity {} does not match {} rows",
                            band.capacity,
                            band.rows.len()
                        ),
                    ));
                }
                if band.rendered_rows as usize != band.rows.len() {
                    issues.push(issue(
                        format!("{path}.rendered_rows"),
                        format!(
                            "rendered_rows {} does not match {} rows",
                            band.rendered_rows,
                            band.rows.len()
                        ),
                    ));
                }
                if band.row_y.len() != band.rows.len() + 1 {
                    issues.push(issue(
                        format!("{path}.row_y"),
                        "row_y must contain one top per row plus the final bottom",
                    ));
                }
                if band.template_row as usize >= band.rows.len() {
                    issues.push(issue(
                        format!("{path}.template_row"),
                        "template_row is outside rows",
                    ));
                }
                if band.template_boundary as usize >= band.boundaries.len() {
                    issues.push(issue(
                        format!("{path}.template_boundary"),
                        "template_boundary is outside boundaries",
                    ));
                }
                let mut row_indices = BTreeSet::new();
                for (row_at, row) in band.rows.iter().enumerate() {
                    if !row_indices.insert(row.index) {
                        issues.push(issue(
                            format!("{path}.rows[{row_at}].index"),
                            "duplicate row index in band",
                        ));
                    }
                    let mut row_cell_ids = BTreeSet::new();
                    for cell in &row.cells {
                        if !row_cell_ids.insert(cell.id.as_str()) {
                            issues.push(issue(
                                format!("{path}.rows[{row_at}].cells"),
                                format!("duplicate row cell id {}", cell.id),
                            ));
                        }
                        if let Some(static_cell) = page.cells.iter().find(|item| item.id == cell.id)
                        {
                            let geometry_differs = (static_cell.x - cell.x).abs() > 0.01
                                || (static_cell.y - cell.y).abs() > 0.01
                                || (static_cell.w - cell.w).abs() > 0.01
                                || (static_cell.h - cell.h).abs() > 0.01;
                            if geometry_differs {
                                issues.push(issue(
                                    format!("{path}.rows[{row_at}].cells"),
                                    format!(
                                        "row cell {} does not match its static cell geometry",
                                        cell.id
                                    ),
                                ));
                            }
                        } else {
                            issues.push(issue(
                                format!("{path}.rows[{row_at}].cells"),
                                format!("row cell {} has no static cell data", cell.id),
                            ));
                        }
                    }
                    for (text_at, text) in row.texts.iter().enumerate() {
                        validate_text_alphabet(
                            &text.text,
                            format!("{path}.rows[{row_at}].texts[{text_at}].text"),
                            &mut issues,
                        );
                        if !page.captions.iter().any(|caption| caption.id == text.id) {
                            issues.push(issue(
                                format!("{path}.rows[{row_at}].texts"),
                                format!("row text {} has no caption data", text.id),
                            ));
                        }
                    }
                }
                if let Some(template) = &band.template {
                    let mut template_ids = BTreeSet::new();
                    for cell in &template.cells {
                        for input in cell.inputs.iter().chain(
                            cell.comb_slots
                                .iter()
                                .filter_map(|slot| slot.input.as_ref()),
                        ) {
                            if !input.id.is_empty() || !input.name.is_empty() {
                                issues.push(issue(
                                    format!("{path}.template.cells"),
                                    format!(
                                        "template input for cell {} must keep empty id and name",
                                        cell.id
                                    ),
                                ));
                            }
                        }
                        if !template_ids.insert(cell.id.as_str()) {
                            issues.push(issue(
                                format!("{path}.template.cells"),
                                format!("duplicate template cell id {}", cell.id),
                            ));
                        }
                    }
                    if let Some(template_row) = band.rows.get(band.template_row as usize) {
                        let concrete: BTreeSet<_> = template_row
                            .cells
                            .iter()
                            .map(|cell| cell.id.as_str())
                            .collect();
                        if template_ids != concrete {
                            issues.push(issue(
                                format!("{path}.template.cells"),
                                "template cell ids do not match the template row",
                            ));
                        }
                        for template_cell in &template.cells {
                            let Some(row_cell) = template_row
                                .cells
                                .iter()
                                .find(|cell| cell.id == template_cell.id)
                            else {
                                continue;
                            };
                            let expected_y = template_row.y + template_cell.y;
                            let geometry_differs = (template_cell.x - row_cell.x).abs() > 0.01
                                || (expected_y - row_cell.y).abs() > 0.01
                                || (template_cell.w - row_cell.w).abs() > 0.01
                                || (template_cell.h - row_cell.h).abs() > 0.01;
                            if geometry_differs {
                                issues.push(issue(
                                    format!("{path}.template.cells"),
                                    format!(
                                        "template cell {} does not match its row prototype geometry",
                                        template_cell.id
                                    ),
                                ));
                            }
                            if let Some(static_cell) =
                                page.cells.iter().find(|cell| cell.id == template_cell.id)
                            {
                                let inputs_match = template_cell.inputs.len()
                                    == static_cell.inputs.len()
                                    && template_cell.inputs.iter().zip(&static_cell.inputs).all(
                                        |(template_input, static_input)| {
                                            template_input.max_length == static_input.max_length
                                                && template_input.inset == static_input.inset
                                                && template_input.style == static_input.style
                                        },
                                    );
                                let slots_match = template_cell.comb_slots.len()
                                    == static_cell.comb_slots.len()
                                    && template_cell
                                        .comb_slots
                                        .iter()
                                        .zip(&static_cell.comb_slots)
                                        .all(|(template_slot, static_slot)| {
                                            let input_match =
                                                match (&template_slot.input, &static_slot.input) {
                                                    (Some(template_input), Some(static_input)) => {
                                                        template_input.max_length
                                                            == static_input.max_length
                                                            && template_input.inset
                                                                == static_input.inset
                                                            && template_input.style
                                                                == static_input.style
                                                    }
                                                    (None, None) => true,
                                                    _ => false,
                                                };
                                            template_slot.index == static_slot.index
                                                && template_slot.x == static_slot.x
                                                && (template_row.y + template_slot.y
                                                    - static_slot.y)
                                                    .abs()
                                                    <= 0.01
                                                && template_slot.w == static_slot.w
                                                && template_slot.h == static_slot.h
                                                && input_match
                                        });
                                if template_cell.field_kind != static_cell.field_kind
                                    || template_cell.comb != static_cell.comb
                                    || !inputs_match
                                    || !slots_match
                                {
                                    issues.push(issue(
                                        format!("{path}.template.cells"),
                                        format!(
                                            "template cell {} does not match its row input data",
                                            template_cell.id
                                        ),
                                    ));
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    for (at, join) in data.writer_cells.derived_joins.iter().enumerate() {
        if !all_cell_ids.contains(join.html_id.as_str()) {
            issues.push(issue(
                format!("writer_cells.derived_joins[{at}].html_id"),
                format!(
                    "derived target cell {} has no static cell data",
                    join.html_id
                ),
            ));
        }
    }
    issues
}

/// Validate `data`, returning every structural issue when any exist.
pub fn validate_sheet(data: &SheetData) -> Result<(), SheetValidationError> {
    let issues = validation_issues(data);
    if issues.is_empty() {
        Ok(())
    } else {
        Err(SheetValidationError { issues })
    }
}
