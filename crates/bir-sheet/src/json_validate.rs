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

fn validate_text_value(text: &Value, path: &str, errors: &mut Vec<String>) {
    let Ok(text) = object(text, path).map_err(|error| errors.push(error)) else {
        return;
    };
    if text
        .get("face")
        .and_then(Value::as_str)
        .is_some_and(str::is_empty)
    {
        errors.push(format!("{path}: text face is empty"));
    }
    let w = text.get("w").and_then(Value::as_f64).unwrap_or(0.0);
    let h = text.get("h").and_then(Value::as_f64).unwrap_or(0.0);
    let y = text.get("y").and_then(Value::as_f64).unwrap_or(0.0);
    let anchor_y = text.get("anchor_y").and_then(Value::as_f64).unwrap_or(0.0);
    if text.get("anchor").and_then(Value::as_str) == Some("middle") {
        if w == 0.0 || h == 0.0 {
            errors.push(format!(
                "{path}: a middle text anchor requires a positive content box"
            ));
        }
        if (anchor_y - (y + h / 2.0)).abs() > 0.01 {
            errors.push(format!("{path}: a middle text anchor_y must equal y + h/2"));
        }
    }
    if text.get("clip").and_then(Value::as_bool) == Some(true) && (w == 0.0 || h == 0.0) {
        errors.push(format!("{path}: clipping requires a positive content box"));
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
    let inputs_len = cell_object
        .get("inputs")
        .and_then(Value::as_array)
        .map_or(0, Vec::len);
    let slot_count = cell_object
        .get("comb_slots")
        .and_then(Value::as_array)
        .map_or(0, Vec::len);
    let has_comb = cell_object.get("comb").is_some_and(|comb| !comb.is_null());
    match cell_object.get("field_kind").and_then(Value::as_str) {
        Some("text") if has_comb || slot_count != 0 || inputs_len == 0 => errors.push(format!(
            "{path}: text field_kind requires direct inputs and no comb geometry"
        )),
        Some("comb") if !has_comb || slot_count == 0 || inputs_len != 0 => errors.push(format!(
            "{path}: comb field_kind requires comb slots and no direct inputs"
        )),
        None if has_comb || slot_count != 0 || inputs_len != 0 => errors.push(format!(
            "{path}: a cell without field_kind must have no inputs or comb geometry"
        )),
        _ => {}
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
        if paper.get("flow").and_then(Value::as_bool) == Some(true) {
            let bottom = paper
                .get("content_bottom")
                .and_then(Value::as_f64)
                .unwrap_or(0.0);
            let height = paper.get("height").and_then(Value::as_f64).unwrap_or(0.0);
            if bottom <= 0.0 || bottom > height {
                errors.push(format!(
                    "{paper_path}: flow content_bottom must be positive and no greater than the paper height"
                ));
            }
        }
        if let Some(pages) = paper.get("pages").and_then(Value::as_array) {
            if pages.is_empty() {
                errors.push(format!("{paper_path}.pages: empty"));
            }
            for (page_index, page) in pages.iter().enumerate() {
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
                if let (
                    Some(matrix),
                    Some(page_width),
                    Some(page_height),
                    Some(paper_width),
                    Some(paper_height),
                ) = (
                    page.get("transform").and_then(Value::as_array),
                    page.get("width").and_then(Value::as_f64),
                    page.get("height").and_then(Value::as_f64),
                    paper.get("width").and_then(Value::as_f64),
                    paper.get("height").and_then(Value::as_f64),
                ) && matrix.len() == 6
                {
                    let matrix: Vec<f64> = matrix.iter().filter_map(Value::as_f64).collect();
                    if matrix.len() == 6 {
                        let mut xs = Vec::new();
                        let mut ys = Vec::new();
                        for x in [0.0, page_width] {
                            for y in [0.0, page_height] {
                                xs.push(matrix[0] * x + matrix[2] * y + matrix[4]);
                                ys.push(matrix[1] * x + matrix[3] * y + matrix[5]);
                            }
                        }
                        let min_x = xs.iter().copied().fold(f64::INFINITY, f64::min);
                        let max_x = xs.iter().copied().fold(f64::NEG_INFINITY, f64::max);
                        let min_y = ys.iter().copied().fold(f64::INFINITY, f64::min);
                        let max_y = ys.iter().copied().fold(f64::NEG_INFINITY, f64::max);
                        if min_x < -0.25
                            || min_y < -0.25
                            || max_x > paper_width + 0.25
                            || max_y > paper_height + 0.25
                        {
                            errors.push(format!(
                                "{page_path}: transformed page bounds do not fit the paper"
                            ));
                        }
                    }
                }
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
                        validate_text_value(
                            caption,
                            &format!("{page_path}.captions[{index}]"),
                            &mut errors,
                        );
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
                if let Some(cells) = page.get("cells").and_then(Value::as_array) {
                    for (cell_index, cell) in cells.iter().enumerate() {
                        validate_cell(
                            cell,
                            &format!("{page_path}.cells[{cell_index}]"),
                            &mut ids,
                            &mut targets,
                            &mut errors,
                        );
                    }
                }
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
    }

    if errors.is_empty() {
        Ok(())
    } else {
        Err(errors.join("; "))
    }
}
