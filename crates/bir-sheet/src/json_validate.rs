use serde_json::Value;
use std::collections::HashSet;

fn object<'a>(value: &'a Value, path: &str) -> Result<&'a serde_json::Map<String, Value>, String> {
    value
        .as_object()
        .ok_or_else(|| format!("{path}: expected an object"))
}

fn array<'a>(value: &'a Value, path: &str) -> Result<&'a Vec<Value>, String> {
    value
        .as_array()
        .ok_or_else(|| format!("{path}: expected an array"))
}

fn positive_number(value: &Value, path: &str) -> Result<(), String> {
    match value.as_f64() {
        Some(number) if number.is_finite() && number > 0.0 => Ok(()),
        _ => Err(format!("{path}: expected a positive finite number")),
    }
}

fn collect_input_id(
    input: &Value,
    path: &str,
    ids: &mut HashSet<String>,
    targets: &mut HashSet<String>,
    errors: &mut Vec<String>,
) {
    let Ok(input) = object(input, path).map_err(|error| errors.push(error)) else {
        return;
    };
    if let Some(id) = input
        .get("id")
        .and_then(Value::as_str)
        .filter(|id| !id.is_empty())
    {
        if !ids.insert(id.to_owned()) {
            errors.push(format!("{path}: duplicate id {id:?}"));
        }
        targets.insert(id.to_owned());
    }
    if matches!(input.get("max_length"), Some(Value::Number(number)) if number.as_u64() == Some(0))
    {
        errors.push(format!("{path}: max_length must be at least 1"));
    }
}

fn non_negative_number(value: &Value, path: &str) -> Result<(), String> {
    match value.as_f64() {
        Some(number) if number.is_finite() && number >= 0.0 => Ok(()),
        _ => Err(format!("{path}: expected a non-negative finite number")),
    }
}

fn validate_text_cross_fields(
    text: &serde_json::Map<String, Value>,
    path: &str,
    errors: &mut Vec<String>,
) {
    let anchor = text.get("anchor").and_then(Value::as_str);
    if anchor == Some("middle") {
        let Some((y, h, anchor_y)) = text
            .get("y")
            .and_then(Value::as_f64)
            .zip(text.get("h").and_then(Value::as_f64))
            .zip(text.get("anchor_y").and_then(Value::as_f64))
            .map(|((y, h), anchor_y)| (y, h, anchor_y))
        else {
            return;
        };
        let w = text.get("w").and_then(Value::as_f64).unwrap_or(0.0);
        if w <= 0.0 || h <= 0.0 {
            errors.push(format!(
                "{path}: a middle text anchor requires a positive content box"
            ));
        } else if (anchor_y - (y + h / 2.0)).abs() > 0.02 + 1e-9 {
            errors.push(format!(
                "{path}: middle anchor_y {anchor_y} is not the box vertical midpoint {}",
                y + h / 2.0
            ));
        }
    }
    let clip = text.get("clip").and_then(Value::as_bool).unwrap_or(false);
    let w = text.get("w").and_then(Value::as_f64).unwrap_or(0.0);
    let h = text.get("h").and_then(Value::as_f64).unwrap_or(0.0);
    if clip && (w <= 0.0 || h <= 0.0) {
        errors.push(format!(
            "{path}: clipped text requires a positive layout box"
        ));
    }
    let y = text.get("y").and_then(Value::as_f64);
    let anchor_y = text.get("anchor_y").and_then(Value::as_f64);
    if clip
        && anchor == Some("baseline")
        && w > 0.0
        && h > 0.0
        && let (Some(y), Some(anchor_y)) = (y, anchor_y)
        && (anchor_y < y || anchor_y > y + h)
    {
        errors.push(format!(
            "{path}: clipped baseline anchor_y {anchor_y} lies outside the text box {}..={}",
            y,
            y + h
        ));
    }
}

fn validate_transformed_page_bounds(
    page: &serde_json::Map<String, Value>,
    paper_width: Option<f64>,
    paper_height: Option<f64>,
    path: &str,
    errors: &mut Vec<String>,
) {
    let (Some(page_width), Some(page_height), Some(paper_width), Some(paper_height)) = (
        page.get("width").and_then(Value::as_f64),
        page.get("height").and_then(Value::as_f64),
        paper_width,
        paper_height,
    ) else {
        return;
    };
    if !(page_width > 0.0 && page_height > 0.0 && paper_width > 0.0 && paper_height > 0.0) {
        return;
    }
    let identity = [1.0, 0.0, 0.0, 1.0, 0.0, 0.0];
    let transform: Vec<f64> = match page.get("transform") {
        None => identity.to_vec(),
        Some(Value::Array(values)) => {
            if values.len() != 6 {
                return;
            }
            if let Some(index) = values.iter().position(|value| value.as_f64().is_none()) {
                errors.push(format!(
                    "{path}.transform[{index}]: expected a finite number"
                ));
                return;
            }
            values.iter().filter_map(Value::as_f64).collect()
        }
        Some(_) => return,
    };
    let determinant = transform[0] * transform[3] - transform[1] * transform[2];
    if determinant.abs() < 1e-9 {
        errors.push(format!("{path}: matrix transform is singular"));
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

fn validate_cell(
    cell: &Value,
    path: &str,
    ids: &mut HashSet<String>,
    targets: &mut HashSet<String>,
    errors: &mut Vec<String>,
) {
    let cell_object = match object(cell, path) {
        Ok(object) => object,
        Err(error) => {
            errors.push(error);
            return;
        }
    };
    let id = cell_object
        .get("id")
        .and_then(Value::as_str)
        .unwrap_or_default();
    if id.is_empty() {
        errors.push(format!("{path}: cell id is empty"));
    } else {
        if !ids.insert(id.to_owned()) {
            errors.push(format!("{path}: duplicate id {id:?}"));
        }
        targets.insert(id.to_owned());
    }
    for key in ["w", "h"] {
        if let Some(value) = cell_object.get(key)
            && let Err(error) = positive_number(value, &format!("{path}.{key}"))
        {
            errors.push(error);
        }
    }
    if let Some(inputs) = cell_object.get("inputs").and_then(Value::as_array) {
        for (index, input) in inputs.iter().enumerate() {
            collect_input_id(
                input,
                &format!("{path}.inputs[{index}]"),
                ids,
                targets,
                errors,
            );
        }
    }
    let slot_count = cell_object
        .get("comb_slots")
        .and_then(Value::as_array)
        .map_or(0, Vec::len);
    let field_kind = cell_object.get("field_kind").and_then(Value::as_str);
    let input_count = cell_object
        .get("inputs")
        .and_then(Value::as_array)
        .map_or(0, Vec::len);
    let slot_input_count = cell_object
        .get("comb_slots")
        .and_then(Value::as_array)
        .map_or(0, |slots| {
            slots
                .iter()
                .filter(|slot| slot.get("input").is_some_and(|input| !input.is_null()))
                .count()
        });
    if input_count > 0 && field_kind == Some("comb") {
        errors.push(format!(
            "{path}: a comb cell fills comb slot inputs, not direct inputs"
        ));
    }
    match field_kind {
        Some("comb") => {
            if cell_object.get("comb").is_none_or(Value::is_null) {
                errors.push(format!("{path}: comb field_kind requires comb geometry"));
            }
            if slot_count == 0 {
                errors.push(format!("{path}: comb field_kind requires comb_slots"));
            }
        }
        Some("text")
            if cell_object.get("comb").is_some_and(|comb| !comb.is_null()) || slot_count != 0 =>
        {
            errors.push(format!(
                "{path}: text field_kind cannot have comb geometry or comb_slots"
            ));
        }
        Some("text") => {}
        None => {
            if cell_object.get("comb").is_some_and(|comb| !comb.is_null()) {
                errors.push(format!("{path}: comb geometry requires comb field_kind"));
            }
            if slot_input_count > 0 {
                errors.push(format!("{path}: comb slot inputs require comb field_kind"));
            }
        }
        _ => {}
    }
    if let Some(comb) = cell_object.get("comb").filter(|value| !value.is_null()) {
        match comb.get("capacity").and_then(Value::as_u64) {
            Some(capacity) if capacity != slot_count as u64 => errors.push(format!(
                "{path}: comb capacity {capacity} does not match {slot_count} comb_slots"
            )),
            None => errors.push(format!("{path}: comb capacity is required")),
            _ => {}
        }
        match comb.get("slots").and_then(Value::as_u64) {
            Some(slots) if slots != slot_count as u64 => errors.push(format!(
                "{path}: comb slots {slots} does not match {slot_count} comb_slots"
            )),
            None => errors.push(format!("{path}: comb slots count is required")),
            _ => {}
        }
        match comb.get("pitch").and_then(Value::as_f64) {
            Some(pitch) if !(pitch.is_finite() && pitch > 0.0) => {
                errors.push(format!("{path}: comb pitch must be positive"))
            }
            None => errors.push(format!("{path}: comb pitch is required")),
            _ => {}
        }
        if slot_count == 0 {
            errors.push(format!("{path}: comb has no slots"));
        }
    } else if slot_count != 0 {
        errors.push(format!("{path}: comb_slots require a comb geometry"));
    }
    if let Some(slots) = cell_object.get("comb_slots").and_then(Value::as_array) {
        let mut advances = Vec::new();
        let pitch = cell_object
            .get("comb")
            .and_then(|comb| comb.get("pitch"))
            .and_then(Value::as_f64);
        let mut previous_xy: Option<(f64, f64)> = None;
        for (expected, slot) in slots.iter().enumerate() {
            let slot_path = format!("{path}.comb_slots[{expected}]");
            let Ok(slot_object) = object(slot, &slot_path).map_err(|error| errors.push(error))
            else {
                continue;
            };
            if slot_object.get("index").and_then(Value::as_u64) != Some(expected as u64) {
                errors.push(format!("{slot_path}: slot index is out of order"));
            }
            for key in ["w", "h"] {
                if let Some(value) = slot_object.get(key)
                    && let Err(error) = positive_number(value, &format!("{slot_path}.{key}"))
                {
                    errors.push(error);
                }
            }
            if let (Some(x), Some(y)) = (
                slot_object.get("x").and_then(Value::as_f64),
                slot_object.get("y").and_then(Value::as_f64),
            ) {
                if let Some((previous_x, previous_y)) = previous_xy {
                    let delta = x - previous_x;
                    if (y - previous_y).abs() <= 0.03 && delta.is_finite() && delta > 0.0 {
                        advances.push(delta);
                    }
                }
                previous_xy = Some((x, y));
            }
            if let Some(input) = slot_object.get("input")
                && !input.is_null()
            {
                collect_input_id(input, &slot_path, ids, targets, errors);
            }
        }
        if slots.len() > 1 {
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
                if let Some(pitch) = pitch
                    && (median - pitch).abs() > 0.03
                {
                    errors.push(format!(
                        "{path}: comb pitch {pitch} does not match median slot x advance {median}"
                    ));
                }
            }
        }
    }
}

fn validate_rule6_layout_value(
    layout: &Value,
    form_page: usize,
    cell_ids: &HashSet<String>,
    path: &str,
    errors: &mut Vec<String>,
) {
    let Ok(layout) = object(layout, path).map_err(|error| errors.push(error)) else {
        return;
    };
    match layout.get("page").and_then(Value::as_u64) {
        Some(0) | None => errors.push(format!("{path}: page must be 1-based")),
        Some(page) if page as usize != form_page => errors.push(format!(
            "{path}: page {page} does not match committed form-page sequence {form_page}"
        )),
        _ => {}
    }
    let bands = layout.get("bands").and_then(Value::as_array);
    if bands.is_none_or(Vec::is_empty) {
        errors.push(format!("{path}: bands is empty"));
    }
    let fields = layout.get("rule6_fields").and_then(Value::as_array);
    if fields.is_none_or(Vec::is_empty) {
        errors.push(format!("{path}: rule6_fields is empty"));
    }
    let mut band_ids = HashSet::new();
    if let Some(bands) = bands {
        for (index, band) in bands.iter().enumerate() {
            let band_path = format!("{path}.bands[{index}]");
            let Ok(band) = object(band, &band_path).map_err(|error| errors.push(error)) else {
                continue;
            };
            let id = band.get("id").and_then(Value::as_str).unwrap_or_default();
            if id.is_empty() {
                errors.push(format!("{band_path}: id is empty"));
            } else if !band_ids.insert(id.to_owned()) {
                errors.push(format!("{band_path}: duplicate band id {id:?}"));
            }
            if band
                .get("kind")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .is_empty()
            {
                errors.push(format!("{band_path}: kind is empty"));
            }
            match (
                band.get("y0").and_then(Value::as_f64),
                band.get("y1").and_then(Value::as_f64),
            ) {
                (Some(y0), Some(y1)) if y0.is_finite() && y1.is_finite() && y1 > y0 => {}
                (Some(_), Some(_)) => errors.push(format!(
                    "{band_path}: y0/y1 must be finite and strictly increasing"
                )),
                _ => {}
            }
            if let Some(min_height) = band.get("min_height_pt").and_then(Value::as_f64) {
                if !(min_height.is_finite() && min_height > 0.0) {
                    errors.push(format!(
                        "{band_path}: min_height_pt must be positive and finite"
                    ));
                } else if let (Some(y0), Some(y1)) = (
                    band.get("y0").and_then(Value::as_f64),
                    band.get("y1").and_then(Value::as_f64),
                ) && min_height > y1 - y0
                {
                    errors.push(format!(
                        "{band_path}: min_height_pt exceeds the band height"
                    ));
                }
            }
        }
    }
    let mut field_keys = HashSet::new();
    if let Some(fields) = fields {
        for (index, field) in fields.iter().enumerate() {
            let field_path = format!("{path}.rule6_fields[{index}]");
            let Ok(field) = object(field, &field_path).map_err(|error| errors.push(error)) else {
                continue;
            };
            let key = field
                .get("writer_key")
                .and_then(Value::as_str)
                .unwrap_or_default();
            if key.is_empty() {
                errors.push(format!("{field_path}: writer_key is empty"));
            } else if !field_keys.insert(key.to_owned()) {
                errors.push(format!("{field_path}: duplicate writer_key {key:?}"));
            }
            let cell_id = field
                .get("cell_id")
                .and_then(Value::as_str)
                .unwrap_or_default();
            if cell_id.is_empty() {
                errors.push(format!("{field_path}: cell_id is empty"));
            } else if !cell_ids.contains(cell_id) {
                errors.push(format!(
                    "{field_path}: Rule 6 field references missing page cell {cell_id:?}"
                ));
            }
            let band_id = field
                .get("band_id")
                .and_then(Value::as_str)
                .unwrap_or_default();
            if band_id.is_empty() {
                errors.push(format!("{field_path}: band_id is empty"));
            } else if !band_ids.contains(band_id) {
                errors.push(format!(
                    "{field_path}: band_id {band_id:?} is not one of the page-layout bands"
                ));
            }
            if let Some(y) = field.get("insert_after_y").and_then(Value::as_f64)
                && !(y.is_finite() && y >= 0.0)
            {
                errors.push(format!(
                    "{field_path}: insert_after_y must be finite and non-negative"
                ));
            }
            match (
                field.get("x0").and_then(Value::as_f64),
                field.get("x1").and_then(Value::as_f64),
            ) {
                (Some(x0), Some(x1)) if x0.is_finite() && x1.is_finite() && x1 > x0 => {}
                (Some(_), Some(_)) => errors.push(format!(
                    "{field_path}: x0/x1 must be finite and strictly increasing"
                )),
                _ => {}
            }
        }
    }
}

fn check_target(targets: &HashSet<String>, id: &str, what: &str, errors: &mut Vec<String>) {
    if !targets.contains(id) {
        errors.push(format!("{what} references missing cell or input id {id:?}"));
    }
}

fn validate_join_key(seen: &mut HashSet<String>, key: &str, errors: &mut Vec<String>) {
    if key.is_empty() {
        errors.push("writer join has an empty writer_key".to_owned());
    } else if !seen.insert(key.to_owned()) {
        errors.push(format!("writer key {key:?} is joined more than once"));
    }
}

/// Validate the semantic invariants of one sheet JSON value. This function is
/// shared by the loader and the build script; serde still owns type shape and
/// unknown-field rejection.
pub(crate) fn validate_sheet_value(value: &Value) -> Result<(), String> {
    let mut errors = Vec::new();
    let root = object(value, "sheet")?;
    let slug = root.get("slug").and_then(Value::as_str).unwrap_or_default();
    let form_id = root
        .get("form_id")
        .and_then(Value::as_str)
        .unwrap_or_default();
    if slug.is_empty() {
        errors.push("sheet.slug: empty".to_owned());
    }
    if form_id.is_empty() {
        errors.push("sheet.form_id: empty".to_owned());
    }
    let mut ids = HashSet::new();
    let mut targets = HashSet::new();
    let mut form_page_sequence = 0usize;
    let papers = root
        .get("papers")
        .ok_or_else(|| "sheet.papers: missing".to_owned())?;
    let papers = array(papers, "sheet.papers")?;
    if papers.is_empty() {
        errors.push("sheet.papers: empty".to_owned());
    }
    for (paper_index, paper) in papers.iter().enumerate() {
        let paper_path = format!("papers[{paper_index}]");
        let Ok(paper) = object(paper, &paper_path).map_err(|error| errors.push(error)) else {
            continue;
        };
        for key in ["width", "height"] {
            if let Some(value) = paper.get(key)
                && let Err(error) = positive_number(value, &format!("{paper_path}.{key}"))
            {
                errors.push(error);
            }
        }
        if let Some(value) = paper.get("content_bottom")
            && let Err(error) = non_negative_number(value, &format!("{paper_path}.content_bottom"))
        {
            errors.push(error);
        }
        let paper_width = paper.get("width").and_then(Value::as_f64);
        let paper_height = paper.get("height").and_then(Value::as_f64);
        let content_bottom = paper
            .get("content_bottom")
            .and_then(Value::as_f64)
            .unwrap_or(0.0);
        if paper.get("flow").and_then(Value::as_bool) == Some(true)
            && (content_bottom <= 0.0 || paper_height.is_some_and(|height| content_bottom > height))
        {
            errors.push(format!(
                "{paper_path}: flow requires 0 < content_bottom <= paper height"
            ));
        }
        if let Some(pages) = paper.get("pages").and_then(Value::as_array) {
            if pages.is_empty() {
                errors.push(format!("{paper_path}.pages: empty"));
            }
            for (page_index, page) in pages.iter().enumerate() {
                form_page_sequence += 1;
                let page_path = format!("{paper_path}.pages[{page_index}]");
                let Ok(page) = object(page, &page_path).map_err(|error| errors.push(error)) else {
                    continue;
                };
                for key in ["width", "height"] {
                    if let Some(value) = page.get(key)
                        && let Err(error) = positive_number(value, &format!("{page_path}.{key}"))
                    {
                        errors.push(error);
                    }
                }
                validate_transformed_page_bounds(
                    page,
                    paper_width,
                    paper_height,
                    &page_path,
                    &mut errors,
                );
                if let Some(rules) = page.get("rules").and_then(Value::as_array) {
                    for (rule_index, rule) in rules.iter().enumerate() {
                        let rule_path = format!("{page_path}.rules[{rule_index}]");
                        let kind = rule.get("type").and_then(Value::as_str).unwrap_or_default();
                        if matches!(kind, "rect" | "image") {
                            for key in ["w", "h"] {
                                if let Some(value) = rule.get(key)
                                    && let Err(error) =
                                        positive_number(value, &format!("{rule_path}.{key}"))
                                {
                                    errors.push(error);
                                }
                            }
                        }
                        if kind == "image"
                            && rule
                                .get("href")
                                .and_then(Value::as_str)
                                .is_some_and(str::is_empty)
                        {
                            errors.push(format!("{rule_path}: image href is empty"));
                        }
                        if let Some(width) = rule.get("stroke_width").and_then(Value::as_f64)
                            && (!width.is_finite() || width < 0.0)
                        {
                            errors.push(format!(
                                "{rule_path}: stroke_width cannot be negative or non-finite"
                            ));
                        }
                    }
                }
                if let Some(captions) = page.get("captions").and_then(Value::as_array) {
                    for (index, caption) in captions.iter().enumerate() {
                        if let Ok(caption_object) =
                            object(caption, &format!("{page_path}.captions[{index}]"))
                        {
                            validate_text_cross_fields(
                                caption_object,
                                &format!("{page_path}.captions[{index}]"),
                                &mut errors,
                            );
                        }
                        if let Some(id) = caption
                            .get("id")
                            .and_then(Value::as_str)
                            .filter(|id| !id.is_empty())
                            && !ids.insert(id.to_owned())
                        {
                            errors.push(format!(
                                "{page_path}.captions[{index}]: duplicate id {id:?}"
                            ));
                        }
                    }
                }
                let mut page_targets = HashSet::new();
                let mut page_cell_ids = HashSet::new();
                if let Some(cells) = page.get("cells").and_then(Value::as_array) {
                    for cell in cells {
                        if let Some(id) = cell.get("id").and_then(Value::as_str)
                            && !id.is_empty()
                        {
                            page_cell_ids.insert(id.to_owned());
                        }
                    }
                    for (cell_index, cell) in cells.iter().enumerate() {
                        validate_cell(
                            cell,
                            &format!("{page_path}.cells[{cell_index}]"),
                            &mut ids,
                            &mut page_targets,
                            &mut errors,
                        );
                    }
                }
                if let Some(layout) = page.get("rule6_layout") {
                    validate_rule6_layout_value(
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
    }

    if let Some(writer_cells) = root.get("writer_cells")
        && let Ok(writer_cells) = object(writer_cells, "writer_cells")
    {
        if let Some(found) = writer_cells
            .get("form_id")
            .and_then(Value::as_str)
            .filter(|found| !found.is_empty())
            && found != form_id
        {
            errors.push(format!(
                "writer_cells.form_id {found:?} does not match form_id {form_id:?}"
            ));
        }
        if let Some(found) = writer_cells
            .get("html_slug")
            .and_then(Value::as_str)
            .filter(|found| !found.is_empty())
            && found != slug
        {
            errors.push(format!(
                "writer_cells.html_slug {found:?} does not match slug {slug:?}"
            ));
        }
        let mut writer_keys = HashSet::new();
        for (list, kind) in [
            ("joins", "text join"),
            ("peso_joins", "peso join"),
            ("xbox_joins", "xbox join"),
        ] {
            if let Some(joins) = writer_cells.get(list).and_then(Value::as_array) {
                for join in joins {
                    if let Some(key) = join.get("writer_key").and_then(Value::as_str) {
                        validate_join_key(&mut writer_keys, key, &mut errors);
                    }
                    if let Some(html_ids) = join.get("html_ids").and_then(Value::as_array) {
                        for id in html_ids.iter().filter_map(Value::as_str) {
                            check_target(&targets, id, kind, &mut errors);
                        }
                    }
                }
            }
        }
        if let Some(joins) = writer_cells.get("money_joins").and_then(Value::as_array) {
            for join in joins {
                if let Some(key) = join.get("writer_key").and_then(Value::as_str) {
                    validate_join_key(&mut writer_keys, key, &mut errors);
                }
                if let Some(cells) = join.get("cells").and_then(Value::as_array) {
                    for cell in cells {
                        for key in ["peso_html_id", "cent_html_id", "decimal_html_id"] {
                            if let Some(id) = cell.get(key).and_then(Value::as_str) {
                                check_target(&targets, id, "money join", &mut errors);
                            }
                        }
                    }
                }
            }
        }
        if let Some(joins) = writer_cells.get("date_joins").and_then(Value::as_array) {
            for join in joins {
                if let Some(key) = join.get("writer_key").and_then(Value::as_str) {
                    validate_join_key(&mut writer_keys, key, &mut errors);
                }
                for key in ["mm_html_id", "dd_html_id", "yyyy_html_id"] {
                    if let Some(id) = join.get(key).and_then(Value::as_str) {
                        check_target(&targets, id, "date join", &mut errors);
                    }
                }
            }
        }
        if let Some(joins) = writer_cells.get("derived_joins").and_then(Value::as_array) {
            for join in joins {
                if let Some(key) = join.get("writer_key").and_then(Value::as_str) {
                    validate_join_key(&mut writer_keys, key, &mut errors);
                }
                if let Some(id) = join.get("html_id").and_then(Value::as_str) {
                    check_target(&targets, id, "derived join", &mut errors);
                }
            }
        }
    }

    if errors.is_empty() {
        Ok(())
    } else {
        Err(errors.join("; "))
    }
}
