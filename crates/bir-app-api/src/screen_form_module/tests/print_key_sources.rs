//! `forms/print-key-sources.json`: the editor field each printed box shows,
//! so the form guide outlines every box a field prints and every printed box
//! leads back to its field.
//!
//! `write_print_key_sources` (ignored) reads the map off the forms on every
//! committed sample draft (`tests/v2-print-input`); the in-step test keeps
//! it true to the sheets and the editor's schema.

use super::*;

const SOURCES: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../forms/print-key-sources.json"
);
/// The printed keys no editor field shows, and why: generated with the sources and committed.
const EXCEPTIONS: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../forms/print-key-exceptions.json"
);
/// The printed keys no editor field explains, for a person to read (not committed).
const REPORT: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../forms/print-key-sources.unexplained.txt"
);
const SAMPLES: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/v2-print-input");

/// Every box the form page draws: key -> its type (`t`). Page copies and
/// other `hidden` fields are not drawn.
pub(super) fn shown_fields(form: &Value) -> BTreeMap<String, Value> {
    let mut place = 0;
    let mut shown = BTreeMap::new();
    let items = form["parts"]
        .as_array()
        .into_iter()
        .flatten()
        .flat_map(|part| part["items"].as_array().into_iter().flatten());
    for (row_at, item) in items.enumerate() {
        let mut field_of = |key: &str, mut field: Value| {
            place += 1;
            field["row_at"] = json!(row_at);
            field["place"] = json!(place);
            shown.insert(key.to_string(), field);
        };
        for field in item["f"].as_array().into_iter().flatten() {
            if let Some(key) = field["k"].as_str().filter(|_| field["t"] != "hidden") {
                field_of(key, field.clone());
            }
        }
        let cols = item["cols"].as_array().cloned().unwrap_or_default();
        for row in item["keys"].as_array().into_iter().flatten() {
            for (c, key) in row.as_array().into_iter().flatten().enumerate() {
                let col = cols.get(c).cloned().unwrap_or(Value::Null);
                if let Some(key) = key.as_str().filter(|_| col["t"] != "hidden") {
                    field_of(key, col);
                }
            }
        }
    }
    shown
}

/// Every key the form's sheet prints into a box, with the boxes' ids.
fn printed_cells(code: &str) -> BTreeMap<String, Vec<String>> {
    let mut cells: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let Some(slug) = crate::bir_module::print_slug_for(code) else {
        return cells;
    };
    let sheet =
        bir_sheet::embedded_sheet(slug).unwrap_or_else(|error| panic!("{code} sheet: {error}"));
    for cell in sheet
        .papers
        .iter()
        .flat_map(|paper| &paper.pages)
        .flat_map(|page| &page.cells)
    {
        if !cell.writer_key.is_empty() {
            cells
                .entry(cell.writer_key.clone())
                .or_default()
                .push(cell.id.clone());
        }
    }
    cells
}

/// Whether the page draws the field a printed key names, as the page looks it up (`session.ts` `editorKeyOf`).
fn drawn(shown: &BTreeMap<String, Value>, key: &str) -> bool {
    shown.contains_key(key) || shown.contains_key(&format!("{key}#occurrence-1"))
}

pub(super) fn sample_drafts(code: &str) -> Vec<Value> {
    let mut drafts = Vec::new();
    // By file name, so every system reads the samples in one order.
    let mut paths: Vec<_> = std::fs::read_dir(SAMPLES)
        .expect("tests/v2-print-input")
        .map(|entry| entry.expect("a sample").path())
        .collect();
    paths.sort();
    for path in paths {
        let sample: Value =
            serde_json::from_str(&std::fs::read_to_string(&path).expect("a sample")).expect("JSON");
        if sample["form_code"] == code {
            drafts.push(sample["draft"].clone());
        }
    }
    drafts
}

/// Values to type into a box to see where it prints: its own kind's first.
pub(super) fn trials(field: &Value, current: &str) -> Vec<String> {
    let kind = field["t"].as_str().unwrap_or("text");
    let mut out: Vec<String> = match kind {
        "chk" | "radio" => vec![
            if matches!(current, "true" | "1" | "Y") {
                "false"
            } else {
                "true"
            }
            .into(),
        ],
        "sel" => field["o"]
            .as_array()
            .into_iter()
            .flatten()
            .chain(field["options"].as_array().into_iter().flatten())
            .filter_map(|option| {
                option
                    .as_str()
                    .or_else(|| option["v"].as_str())
                    .or_else(|| option["value"].as_str())
            })
            .filter(|option| *option != current && *option != "0")
            .map(str::to_string)
            .collect(),
        "money" | "num" => vec!["987,654.32".into(), "98,765".into()],
        "int" => vec!["97531".into(), "7".into()],
        "pct" => vec!["7".into(), "7.5".into()],
        "date" => vec!["11/22/2023".into(), "2023-11-22".into()],
        "email" => vec!["zq@example.com".into()],
        "phone" => vec!["09998887777".into()],
        _ => Vec::new(),
    };
    // A list without its options in the schema (a return's ATC list) takes a position in it.
    if kind == "sel" && out.is_empty() {
        out.extend(
            ["1", "2", "3"]
                .iter()
                .filter(|option| **option != current)
                .map(|option| option.to_string()),
        );
    }
    if !matches!(kind, "chk" | "radio" | "sel") {
        out.extend(["ZQXW", "987", "9876"].map(String::from));
    }
    out
}

/// Whether a printed value shows a piece of what was typed.
fn shows_piece(typed: &str, kind: &str, printed: &str) -> bool {
    let printed = printed.to_uppercase();
    if printed.trim().is_empty() {
        return false;
    }
    match kind {
        "chk" | "radio" => false,
        "sel" => true,
        _ if typed.chars().any(|c| c.is_ascii_alphabetic()) && !typed.contains('@') => {
            printed.contains(&typed.to_uppercase())
        }
        _ => {
            let digits: String = typed.chars().filter(char::is_ascii_digit).collect();
            let shown: String = printed.chars().filter(char::is_ascii_digit).collect();
            ["987", "9876", "98765", "97531", "2023", "7"]
                .iter()
                .any(|piece| digits.contains(piece) && shown.contains(piece))
                || printed.contains(&typed.to_uppercase())
        }
    }
}

/// The pesos a whole-peso comb prints ("   600000", "(1500)" for an overpayment), or None for other text.
fn whole_pesos(printed: &str) -> Option<i64> {
    let digits = printed
        .trim()
        .trim_start_matches('(')
        .trim_end_matches(')')
        .trim();
    (!digits.is_empty() && digits.chars().all(|c| c.is_ascii_digit()))
        .then(|| digits.parse().ok())
        .flatten()
        .filter(|pesos| *pesos != 0)
}

/// The whole pesos of an amount the page holds ("600,000.00" -> 600000), or None for other text.
fn amount_pesos(value: &str) -> Option<i64> {
    let number: String = value
        .chars()
        .filter(|c| !matches!(c, ',' | '₱') && !c.is_whitespace())
        .collect();
    let amount: f64 = number.parse().ok().filter(|_| number.contains('.'))?;
    Some(amount.trunc().abs() as i64)
}

/// Text in a comparable form: letters and digits only, upper case.
fn plain(value: &str) -> String {
    value
        .chars()
        .filter(char::is_ascii_alphanumeric)
        .collect::<String>()
        .to_uppercase()
}

/// A box printing a whole row (a TIN's digits, a date's parts) goes to the row's first box: the page outlines the
/// row's boxes together.
fn one_row<'a>(shown: &BTreeMap<String, Value>, keys: &[&'a String]) -> Option<&'a String> {
    let row = |key: &String| shown[key.as_str()]["row_at"].as_u64();
    if keys.len() < 2 || !keys.iter().all(|key| row(key) == row(keys[0])) {
        return None;
    }
    keys.iter()
        .copied()
        .min_by_key(|key| shown[key.as_str()]["place"].as_u64())
}

#[derive(Default)]
struct Evidence {
    /// Editor key -> whether a change to it printed a piece of what was typed.
    moved_by: BTreeMap<String, bool>,
    /// Editor keys whose value the printed value is (or is a long piece of).
    equal_to: BTreeSet<String>,
    /// Editor keys whose value is a piece of the printed value (a TIN group in the printed digits).
    parts: BTreeSet<String>,
    printed: String,
}

/// The drawn fields a printed key names by itself: `derived:txtTax3` -> `…:txtTax3`, `derived:amount_20A` -> `…:txt20A`.
fn named_by(printed: &str, shown: &BTreeMap<String, Value>) -> Vec<String> {
    let Some(tail) = printed.strip_prefix("derived:") else {
        return Vec::new();
    };
    let tail = tail.strip_prefix("line:").unwrap_or(tail);
    let last = tail.rsplit(['_', ':']).next().unwrap_or(tail);
    shown
        .keys()
        .filter(|key| {
            let name = key.rsplit(':').next().unwrap_or(key);
            *key == tail
                || key.ends_with(&format!(":{tail}"))
                || name.eq_ignore_ascii_case(tail)
                || (last.chars().next().is_some_and(|c| c.is_ascii_digit())
                    && name.eq_ignore_ascii_case(&format!("txt{last}")))
                || (last.chars().any(|c| c.is_ascii_digit())
                    && last.chars().any(|c| c.is_ascii_alphabetic())
                    && name
                        .to_ascii_lowercase()
                        .ends_with(&last.to_ascii_lowercase()))
        })
        .cloned()
        .collect()
}

/// A key and its trailing number: `derived:sched1_atc3` -> (`derived:sched1_atc`, `3`).
fn numbered(key: &str) -> Option<(&str, &str)> {
    let stem = key.trim_end_matches(|c: char| c.is_ascii_digit());
    (stem.len() < key.len() && !stem.is_empty()).then(|| (stem, &key[stem.len()..]))
}

fn print_of(kind: AgentFormKind, draft: &Value) -> Option<BTreeMap<String, String>> {
    with_database(|db| print_map(db, kind, draft))
        .ok()
        .map(|printed| printed.0)
}

#[test]
#[ignore = "writes forms/print-key-sources.json (cargo test -p bir-app-api write_print_key_sources -- --ignored); forms/print-key-sources.unexplained.txt lists the boxes no field explains"]
fn write_print_key_sources() {
    setup();
    let mut sources = Map::new();
    let mut all_exceptions = Map::new();
    let mut report: Vec<(String, String, String)> = Vec::new();
    for kind in AgentFormKind::all() {
        let code = kind.form_code();
        let Some(form) = schema_entry(code) else {
            continue;
        };
        let shown = shown_fields(form);
        let cells = printed_cells(code);
        let unexplained: BTreeSet<&String> =
            cells.keys().filter(|key| !drawn(&shown, key)).collect();
        if unexplained.is_empty() {
            continue;
        }
        let every_key: BTreeSet<String> = shown.keys().cloned().collect();
        let mut evidence: BTreeMap<String, Evidence> = BTreeMap::new();
        for draft in sample_drafts(code) {
            let Some(base) = print_of(kind, &draft) else {
                continue;
            };
            // The page's own values, by the editor's keys.
            let values: BTreeMap<String, String> = values_json(kind, &draft)
                .ok()
                .and_then(|values| values.as_object().cloned())
                .unwrap_or_default()
                .into_iter()
                .filter_map(|(key, value)| Some((key, value.as_str()?.to_string())))
                .collect();
            for key in &unexplained {
                let printed = base.get(*key).cloned().unwrap_or_default();
                let here = evidence.entry((*key).clone()).or_default();
                if here.printed.is_empty() {
                    here.printed = printed.clone();
                }
                let pesos = whole_pesos(&printed);
                let printed = plain(&printed);
                if printed.len() < 3
                    || printed.chars().all(|c| c == '0')
                    || printed == "TRUE"
                    || printed == "FALSE"
                {
                    continue;
                }
                for (field, raw) in &values {
                    let value = plain(raw);
                    if !shown.contains_key(field) || value == "TRUE" || value == "FALSE" {
                        continue;
                    }
                    // A whole-peso comb prints one amount's pesos ("   600000" is 600,000.00).
                    let same_pesos = pesos.is_some() && pesos == amount_pesos(raw);
                    if value == printed
                        || same_pesos
                        || (printed.len() >= 6 && value.contains(&printed))
                    {
                        here.equal_to.insert(field.clone());
                    } else if value.len() >= 3
                        && value.len() < printed.len()
                        && !value.chars().all(|c| c == '0')
                        && printed.contains(&value)
                    {
                        here.parts.insert(field.clone());
                    }
                }
            }
            for (key, field) in &shown {
                let current = values.get(key).map(String::as_str).unwrap_or_default();
                let kind_of_box = field["t"].as_str().unwrap_or("text");
                for typed in trials(field, current) {
                    let mut changed = draft.clone();
                    let edits = Map::from_iter([(key.clone(), json!(typed))]);
                    let Ok(rejected) =
                        apply_screen_edits(kind, &mut changed, &edits, true, &every_key)
                    else {
                        continue;
                    };
                    if rejected.contains_key(key) {
                        continue;
                    }
                    let Some(after) = print_of(kind, &changed) else {
                        continue;
                    };
                    let moved: Vec<&String> = unexplained
                        .iter()
                        .copied()
                        .filter(|printed| base.get(*printed) != after.get(*printed))
                        .collect();
                    if moved.is_empty() && after == base {
                        continue;
                    }
                    for printed in moved {
                        let piece = shows_piece(
                            &typed,
                            kind_of_box,
                            after.get(printed).map(String::as_str).unwrap_or_default(),
                        );
                        let seen = evidence
                            .entry(printed.clone())
                            .or_default()
                            .moved_by
                            .entry(key.clone())
                            .or_default();
                        *seen |= piece;
                    }
                    break;
                }
            }
        }
        let in_xml = official_xml_keys(code);
        // The joins (forms/print-key-joins.json) settle their keys first: the form's own print writer names them.
        let joined = print_keys::joined(code);
        let no_field = &print_keys::joins()["no_field"][code];
        // The later lines of a text the page takes in one box lead to that box.
        let first_line: BTreeMap<String, String> = combs::pools(code)
            .into_iter()
            .flat_map(|(first, pool)| {
                let later: Vec<String> = pool.keys.into_iter().skip(1).collect();
                later.into_iter().map(move |line| (line, first.clone()))
            })
            .collect();
        let mut map = joined.clone();
        let mut exceptions = Map::new();
        let mut left: Vec<(&String, Evidence)> = Vec::new();
        for key in &unexplained {
            let here = evidence.remove(*key).unwrap_or_default();
            if joined.contains_key(*key) {
                continue;
            }
            if no_field["keys"]
                .as_array()
                .is_some_and(|keys| keys.iter().any(|k| k == *key))
            {
                let reason = no_field["why"]
                    .as_str()
                    .expect("a no_field reason")
                    .to_string();
                report.push((
                    code.to_string(),
                    reason.clone(),
                    format!("  {key} (boxes {})", cells[*key].join(", ")),
                ));
                exceptions.insert((*key).clone(), json!(reason));
                continue;
            }
            match first_line
                .get(*key)
                .cloned()
                .or_else(|| source_of(key, &here, &shown))
            {
                Some(source) => {
                    map.insert((*key).clone(), json!(source));
                }
                None => left.push((key, here)),
            }
        }
        // Boxes with no evidence of their own (an empty sample row, a spouse column on a single return) follow their
        // mapped siblings: `derived:sched1_atc1` shows `drpATC1`, so `derived:sched1_atc3` shows `drpATC3`; the
        // taxpayer's `derived:tp_p4_8` shows `…No8a`, so the spouse's `derived:sp_p4_8` shows `…No8b`.
        for (key, here) in left {
            if let Some(target) = sibling_of(key, &map, &shown) {
                map.insert(key.clone(), json!(target));
                continue;
            }
            // A sheet key the page draws no field for (none, or only a hidden one) that prints nothing: nobody fills it.
            let reason = if !key.starts_with("derived:") && here.printed.trim().is_empty() {
                if in_xml.contains(key.as_str()) {
                    "no editor field; the official XML carries it".to_string()
                } else {
                    "no editor field; paper only".to_string()
                }
            } else if here.moved_by.len() > 1 && here.equal_to.is_empty() {
                format!(
                    "computed from {}",
                    here.moved_by.keys().cloned().collect::<Vec<_>>().join(", ")
                )
            } else {
                "unproven".to_string()
            };
            let line = format!(
                "  {key} (boxes {}) prints {:?}: {reason}; moved by {:?}; equal to {:?}",
                cells[key].join(", "),
                here.printed,
                here.moved_by.keys().collect::<Vec<_>>(),
                here.equal_to
            );
            report.push((code.to_string(), reason.clone(), line));
            exceptions.insert(key.clone(), json!(reason));
        }
        // The sources file keeps only what the evidence found; the joins file holds the rest.
        map.retain(|key, _| !joined.contains_key(key));
        if !map.is_empty() {
            sources.insert(code.to_string(), Value::Object(map));
        }
        if !exceptions.is_empty() {
            all_exceptions.insert(code.to_string(), Value::Object(exceptions));
        }
    }
    for (path, value) in [
        (SOURCES, Value::Object(sources)),
        (EXCEPTIONS, Value::Object(all_exceptions)),
    ] {
        let mut text = serde_json::to_string_pretty(&value).expect("JSON");
        text.push('\n');
        std::fs::write(path, text).unwrap_or_else(|error| panic!("{path}: {error}"));
    }
    // The person's view: the sheet boxes no editor field fills, the official XML's first, then the rest.
    report.sort();
    let mut text = String::new();
    for heading in [
        "no editor field; the official XML carries it",
        "no editor field; paper only",
        "fixed by the form",
        "computed from",
        "unproven",
    ] {
        let lines: Vec<String> = report
            .iter()
            .filter(|(_, reason, _)| reason.starts_with(heading))
            .map(|(code, _, line)| format!("{code}{line}"))
            .collect();
        text.push_str(&format!(
            "{heading} ({}):\n{}\n\n",
            lines.len(),
            lines.join("\n")
        ));
    }
    std::fs::write(REPORT, text).expect("the report");
}

/// The editor field a printed key shows, from the evidence, or None.
fn source_of(key: &String, here: &Evidence, shown: &BTreeMap<String, Value>) -> Option<String> {
    // The page-header TIN digits are the taxpayer's: the form's first TIN row (a signatory's TIN can match it).
    if key.as_str() == "derived:tin_digits" {
        let first_tin = shown
            .iter()
            .filter(|(field, _)| {
                field
                    .rsplit(':')
                    .next()
                    .is_some_and(|name| name.to_ascii_lowercase().ends_with("tin1"))
            })
            .min_by_key(|(_, field)| field["place"].as_u64())
            .map(|(field, _)| field.clone());
        if first_tin.is_some() {
            return first_tin;
        }
    }
    // A drawn box the printed key names by itself (`derived:Sched2:txtTax3`, `derived:amount_20A` -> `txt20A`).
    let named = named_by(key, shown);
    if named.len() == 1 {
        return Some(named[0].clone());
    }
    let strong: Vec<&String> = here
        .moved_by
        .iter()
        .filter(|(_, piece)| **piece)
        .map(|(key, _)| key)
        .collect();
    let equal_and_moved: Vec<&String> = here
        .equal_to
        .iter()
        .filter(|key| here.moved_by.contains_key(*key))
        .collect();
    let movers: Vec<&String> = here.moved_by.keys().collect();
    // A printed text that only a tick moves is not that tick's box (unproven): the tick decides whether it prints.
    let tick =
        |field: &String| matches!(shown[field.as_str()]["t"].as_str(), Some("chk" | "radio"));
    let source = if strong.len() == 1 {
        Some(strong[0])
    } else if let Some(first) = one_row(shown, &strong) {
        Some(first)
    } else if equal_and_moved.len() == 1 {
        Some(equal_and_moved[0])
    } else if movers.len() == 1 && !tick(movers[0]) {
        Some(movers[0])
    } else if let Some(first) = one_row(shown, &movers).filter(|first| !tick(first)) {
        Some(first)
    } else if here.equal_to.len() == 1 {
        here.equal_to.iter().next()
    } else if let Some(first) =
        one_row(shown, &here.parts.iter().collect::<Vec<_>>()).filter(|_| here.moved_by.is_empty())
    {
        Some(first)
    } else {
        let named_and_equal: Vec<&String> = named
            .iter()
            .filter(|key| here.equal_to.contains(*key))
            .collect();
        (named_and_equal.len() == 1).then(|| named_and_equal[0])
    };
    source.cloned()
}

/// A mapped sibling's field, carried over to a box with no evidence of its own: a numbered row's twin, or the
/// spouse column's twin of the taxpayer column (`tp_` -> `…a`, `sp_` -> `…b`).
fn sibling_of(
    key: &str,
    map: &Map<String, Value>,
    shown: &BTreeMap<String, Value>,
) -> Option<String> {
    if let Some((stem, number)) = numbered(key) {
        let numbered_twin = map.iter().find_map(|(other, target)| {
            let (other_stem, other_number) = numbered(other)?;
            let base = target
                .as_str()?
                .strip_suffix(other_number)
                .filter(|_| other_stem == stem)?;
            let target = format!("{base}{number}");
            drawn(shown, &target).then_some(target)
        });
        if numbered_twin.is_some() {
            return numbered_twin;
        }
    }
    let (twin, from, to) = if let Some(rest) = key.strip_prefix("derived:sp_") {
        (format!("derived:tp_{rest}"), 'a', 'b')
    } else if let Some(rest) = key.strip_prefix("derived:tp_") {
        (format!("derived:sp_{rest}"), 'b', 'a')
    } else {
        return None;
    };
    let target = map.get(&twin)?.as_str()?;
    let target = format!("{}{to}", target.strip_suffix(from)?);
    drawn(shown, &target).then_some(target)
}

/// The control keys the official program's XML carries for the form.
fn official_xml_keys(code: &str) -> BTreeSet<String> {
    use bir_core::official_xml::{Entry, layout, primary_layout_id_for_form_code};
    let Some(layout) = primary_layout_id_for_form_code(code).and_then(|id| layout(id).ok()) else {
        return BTreeSet::new();
    };
    layout
        .entries
        .iter()
        .map(|entry| match entry {
            Entry::Bool { key, .. } | Entry::Value { key, .. } => key.clone(),
        })
        .collect()
}

/// The editor keys a join names, and the boxes its `when` conditions read.
fn join_parts(join: &Value) -> (Vec<String>, Vec<String>) {
    let mut keys = Vec::new();
    let mut conditions = Vec::new();
    let entries: Vec<&Value> = match join {
        Value::Array(entries) => entries.iter().collect(),
        other => vec![other],
    };
    for entry in entries {
        if let Some(key) = entry.as_str() {
            keys.push(key.to_string());
        } else {
            keys.push(entry["k"].as_str().expect("a join entry's k").to_string());
            conditions.extend(
                entry["when"]
                    .as_object()
                    .into_iter()
                    .flatten()
                    .map(|(key, _)| key.clone()),
            );
        }
    }
    (keys, conditions)
}

/// The keys a join names whose `when` holds on these editor values.
fn join_holds(join: &Value, values: &BTreeMap<String, String>) -> Vec<String> {
    let entries: Vec<&Value> = match join {
        Value::Array(entries) => entries.iter().collect(),
        other => vec![other],
    };
    entries
        .into_iter()
        .filter_map(|entry| match entry.as_str() {
            Some(key) => Some(key.to_string()),
            None => entry["when"]
                .as_object()
                .into_iter()
                .flatten()
                .all(|(key, value)| values.get(key).map(String::as_str) == value.as_str())
                .then(|| entry["k"].as_str().unwrap_or_default().to_string()),
        })
        .collect()
}

#[test]
fn print_key_sources_name_printed_keys_and_drawn_fields() {
    let mut codes: BTreeSet<String> = print_keys::sources()
        .as_object()
        .expect("an object by form")
        .keys()
        .cloned()
        .collect();
    codes.extend(
        print_keys::joins()["forms"]
            .as_object()
            .expect("joins by form")
            .keys()
            .cloned(),
    );
    let mut wrong = Vec::new();
    for code in codes {
        let Some(form) = schema_entry(&code) else {
            wrong.push(format!("{code}: no such form"));
            continue;
        };
        let shown = shown_fields(form);
        let cells = printed_cells(&code);
        let map = print_keys::print_keys(&code);
        for (printed, join) in &map {
            if !cells.contains_key(printed) {
                wrong.push(format!("{code}: {printed} is printed in no box"));
            }
            if drawn(&shown, printed) {
                wrong.push(format!("{code}: {printed} is a drawn field itself"));
            }
            let (keys, conditions) = join_parts(join);
            for field in keys.iter().chain(&conditions) {
                if !drawn(&shown, field) {
                    wrong.push(format!(
                        "{code}: {printed} -> {field}, a field the page does not draw"
                    ));
                }
            }
        }
        assert_eq!(
            form["print_keys"],
            Value::Object(map),
            "{code}: the built schema carries its print keys"
        );
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// What the joins print wrong on one form's committed samples, and how many joined boxes printed a value. A joined box
/// that prints a value needs a joined field that holds one; a box joined to one field (one key, or one `{k, when}`
/// that holds) prints that field's own value, a piece of it (an address line, a date's or a TIN's part) or its whole
/// pesos, so a box joined to the wrong row or person fails.
fn join_mismatches(kind: AgentFormKind, joined: &Map<String, Value>) -> (Vec<String>, usize) {
    let code = kind.form_code();
    let mut wrong = Vec::new();
    let mut checked = 0;
    for draft in sample_drafts(code) {
        let Some(printed) = print_of(kind, &draft) else {
            continue;
        };
        let values: BTreeMap<String, String> = values_json(kind, &draft)
            .ok()
            .and_then(|values| values.as_object().cloned())
            .unwrap_or_default()
            .into_iter()
            .filter_map(|(key, value)| Some((key, value.as_str()?.to_string())))
            .collect();
        for (key, join) in joined {
            let shown = printed
                .get(key)
                .map(|value| value.trim())
                .unwrap_or_default();
            if shown.is_empty()
                || shown == "false"
                || shown.chars().all(|c| matches!(c, '0' | '.' | ',' | ' '))
            {
                continue;
            }
            checked += 1;
            let holds = join_holds(join, &values);
            let holding: Vec<&String> = holds
                .iter()
                .filter(|field| {
                    values
                        .get(*field)
                        .is_some_and(|value| !value.trim().is_empty() && value != "false")
                })
                .collect();
            if holding.is_empty() {
                wrong.push(format!(
                    "{code}: {key} prints {shown:?} but none of {join} holds a value"
                ));
                continue;
            }
            let [field] = holds.as_slice() else {
                continue;
            };
            let value = &values[field];
            let (printed_plain, value_plain) = (plain(shown), plain(value));
            let marks = matches!(shown, "true" | "X" | "x");
            // A place picker holds its PSGC code and prints the place's name (a region its short name).
            let place = bir_core::forms::excise_places::place_name(value.trim())
                .filter(|_| {
                    value.trim().len() == 9 && value.trim().chars().all(|c| c.is_ascii_digit())
                })
                .is_some_and(|name| {
                    [name, name.split(" - ").next().unwrap_or(name)]
                        .iter()
                        .any(|name| plain(name) == printed_plain)
                });
            let same = marks
                || printed_plain.is_empty()
                || place
                || value_plain == printed_plain
                // A field holding the printed text inside more (a name in its full line) prints it; one or two
                // characters sit inside almost any value, so a print that short must equal its field, unless the
                // box is a `derived:` part the sheet splits off its field (a month's digit, a rate's tenths).
                || ((printed_plain.len() >= 3 || key.starts_with("derived:"))
                    && value_plain.contains(&printed_plain))
                // A box printing a whole row (a TIN's digits) is joined to the row's first box.
                || (value_plain.len() >= 3 && printed_plain.starts_with(&value_plain))
                || (whole_pesos(shown).is_some() && whole_pesos(shown) == amount_pesos(value));
            if !same {
                wrong.push(format!(
                    "{code}: {key} prints {shown:?} but its field {field} holds {value:?}"
                ));
            }
        }
    }
    (wrong, checked)
}

/// Every join shows its own field's data on every committed sample (join_mismatches).
#[test]
fn every_join_prints_from_a_field_that_holds_a_value() {
    setup();
    let mut wrong = Vec::new();
    let mut checked = 0;
    for kind in AgentFormKind::all() {
        let joined = print_keys::joined(kind.form_code());
        if joined.is_empty() {
            continue;
        }
        let (here, count) = join_mismatches(kind, &joined);
        wrong.extend(here);
        checked += count;
    }
    assert!(
        checked >= 100,
        "only {checked} joined boxes printed a value on the samples"
    );
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// The red control: 1701MS with the taxpayer's and the spouse's item 23 joins swapped prints each from the other's field,
/// and join_mismatches says so. (Item 23, not 19: both samples print 0 in item 19, so a swap there shows nothing.)
#[test]
fn swapped_taxpayer_and_spouse_joins_are_caught() {
    setup();
    let kind = AgentFormKind::all()
        .into_iter()
        .find(|kind| kind.form_code() == "1701MS")
        .expect("1701MS");
    let mut joined = print_keys::joined("1701MS");
    let (tp, sp) = ("derived:tp_p2_23", "derived:sp_p2_23");
    let (tp_join, sp_join) = (joined[tp].clone(), joined[sp].clone());
    assert_ne!(tp_join, sp_join);
    joined.insert(tp.into(), sp_join);
    joined.insert(sp.into(), tp_join);
    let (wrong, _) = join_mismatches(kind, &joined);
    assert!(
        wrong.iter().any(|line| line.contains(tp)),
        "the swapped {tp} passed: {wrong:?}"
    );
    assert!(
        wrong.iter().any(|line| line.contains(sp)),
        "the swapped {sp} passed: {wrong:?}"
    );
}

/// The red control for short prints: a plain box printing one or two characters, joined to another field that
/// merely contains them (a month's digit inside a TIN), is caught. The case is the first such pair on the committed samples.
#[test]
fn a_short_print_joined_to_a_field_that_merely_contains_it_is_caught() {
    setup();
    let mut case = None;
    'forms: for kind in AgentFormKind::all() {
        for draft in sample_drafts(kind.form_code()) {
            let Some(printed) = print_of(kind, &draft) else {
                continue;
            };
            let values: BTreeMap<String, String> = values_json(kind, &draft)
                .ok()
                .and_then(|values| values.as_object().cloned())
                .unwrap_or_default()
                .into_iter()
                .filter_map(|(key, value)| Some((key, value.as_str()?.to_string())))
                .collect();
            for (key, shown) in &printed {
                let short = plain(shown.trim());
                if key.starts_with("derived:")
                    || !(1..=2).contains(&short.len())
                    || short.chars().all(|c| c == '0')
                    || matches!(shown.trim(), "true" | "false" | "X" | "x")
                {
                    continue;
                }
                let holder = values.iter().find(|(field, value)| {
                    let value_plain = plain(value);
                    *field != key
                        && value_plain.len() >= 3
                        && value_plain.contains(&short)
                        && amount_pesos(value) != whole_pesos(shown)
                });
                if let Some((field, _)) = holder {
                    case = Some((kind, key.clone(), field.clone()));
                    break 'forms;
                }
            }
        }
    }
    let (kind, key, field) = case.expect("a sample prints a one- or two-character box");
    let joined = Map::from_iter([(key.clone(), json!(field))]);
    let (wrong, checked) = join_mismatches(kind, &joined);
    assert!(checked >= 1, "{key} printed nothing on the samples");
    assert!(
        wrong.iter().any(|line| line.contains(&key)),
        "{key} joined to {field} passed: {wrong:?}"
    );
}

#[test]
fn the_1602q_page_resolves_its_address_relief_and_page_2_name() {
    let keys = &print_keys::sources()["1602Q"];
    assert_eq!(keys["derived:address_line1"], "frm1602Q:txtAddress");
    assert_eq!(keys["derived:line:address_line2"], "frm1602Q:txtAddress");
    assert_eq!(
        keys["derived:line:tax_relief_specify"],
        "frm1602Q:lstSpecialTax"
    );
    assert_eq!(keys["frm1602Q:txtPage2Agent"], "frm1602Q:txtTaxpayerName");
}

/// Every printed box with a key leads to a field the page draws, through its own key or `print_keys`, or is on the
/// committed exception list with its reason; a box added to a sheet without either fails here.
#[test]
fn every_printed_box_leads_to_a_drawn_field_or_is_an_exception() {
    let exceptions: Value = serde_json::from_str(include_str!(
        "../../../../../forms/print-key-exceptions.json"
    ))
    .expect("forms/print-key-exceptions.json");
    let mut reasons = vec![
        "no editor field; the official XML carries it",
        "no editor field; paper only",
    ];
    reasons.extend(
        print_keys::joins()["no_field"]
            .as_object()
            .into_iter()
            .flatten()
            .filter_map(|(_, family)| family["why"].as_str()),
    );
    let mut wrong = Vec::new();
    let mut forms = 0;
    for kind in AgentFormKind::all() {
        let code = kind.form_code();
        let Some(form) = schema_entry(code) else {
            continue;
        };
        forms += 1;
        let shown = shown_fields(form);
        let keys = &form["print_keys"];
        let excepted = &exceptions[code];
        for (key, boxes) in printed_cells(code) {
            let mapped = keys
                .get(&key)
                .is_some_and(|join| join_parts(join).0.iter().any(|field| drawn(&shown, field)));
            let reason = excepted[&key].as_str();
            match (drawn(&shown, &key) || mapped, reason) {
                (true, Some(reason)) => wrong.push(format!(
                    "{code}: {key} leads to a field yet is excepted ({reason})"
                )),
                (false, None) => wrong.push(format!(
                    "{code}: {key} (boxes {}) leads to no field and is no exception",
                    boxes.join(", ")
                )),
                (false, Some(reason))
                    if !reasons.contains(&reason) && !reason.starts_with("computed from ") =>
                {
                    wrong.push(format!("{code}: {key}: unknown reason {reason:?}"))
                }
                _ => {}
            }
        }
        for key in excepted
            .as_object()
            .into_iter()
            .flatten()
            .map(|(key, _)| key)
        {
            if !printed_cells(code).contains_key(key) {
                wrong.push(format!("{code}: excepted {key} is printed in no box"));
            }
        }
    }
    assert_eq!(forms, 44, "every form");
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// The keys a printed box's join (or the box itself) shows.
fn join_targets(value: &Value) -> Vec<String> {
    match value {
        Value::String(key) => vec![key.clone()],
        Value::Array(entries) => entries
            .iter()
            .filter_map(|entry| {
                entry
                    .as_str()
                    .map(str::to_string)
                    .or_else(|| entry["k"].as_str().map(str::to_string))
            })
            .collect(),
        _ => Vec::new(),
    }
}

/// Every key sheet `slug` prints beside the keys its cells carry: the writer keys of its text, money, peso, date
/// and check box joins (a box inside a shared cell is joined by its own input), and the keys a derived join reads
/// (a short date from its month, day and year, a TIN comb from its parts, a tick from its key).
fn sheet_joined_keys(sheet: &Value) -> BTreeSet<String> {
    fn strings(value: &Value, out: &mut BTreeSet<String>) {
        match value {
            Value::String(text) => {
                out.insert(text.clone());
            }
            Value::Array(items) => items.iter().for_each(|item| strings(item, out)),
            Value::Object(map) => map
                .iter()
                .filter(|(name, _)| name.as_str() != "type")
                .for_each(|(_, item)| strings(item, out)),
            _ => {}
        }
    }
    let cells = &sheet["writer_cells"];
    let mut keys = BTreeSet::new();
    for list in [
        "joins",
        "money_joins",
        "peso_joins",
        "date_joins",
        "xbox_joins",
        "derived_joins",
    ] {
        for join in cells[list].as_array().into_iter().flatten() {
            if let Some(key) = join["writer_key"].as_str() {
                keys.insert(key.to_string());
            }
            strings(&join["op"], &mut keys);
        }
    }
    keys
}

/// Every drawn field form `kind`'s official XML carries that no key on a sheet cell names, by key: whether a trial
/// edit moves a printed box (any key the sheet prints, its joins' included), is refused, or never moves one, with the
/// official program's reason the sheet records for a key it leaves without a box. None when every such field is on a
/// cell.
fn form_print_gaps(kind: AgentFormKind) -> Option<Map<String, Value>> {
    let root = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");
    let code = kind.form_code();
    let form = schema_entry(code)?;
    let shown = shown_fields(form);
    let xml = official_xml_keys(code);
    let cells = printed_cells(code);
    let mut mapped: BTreeSet<String> = cells.keys().cloned().collect();
    for (printed, join) in print_keys::print_keys(code) {
        if cells.contains_key(&printed) {
            mapped.extend(join_targets(&join));
        }
    }
    // Every key the sheet prints: its cells' keys and its own joins' keys.
    let mut printed_keys: BTreeSet<String> = cells.keys().cloned().collect();
    // The official program's reason a key has no box (the sheet's not_joined), by key.
    let mut official: BTreeMap<String, String> = BTreeMap::new();
    if let Some(slug) = crate::bir_module::print_slug_for(code) {
        let path = format!("{root}/sheets/{slug}.json");
        if let Ok(text) = std::fs::read_to_string(&path) {
            let sheet: Value = serde_json::from_str(&text).unwrap_or(Value::Null);
            printed_keys.extend(sheet_joined_keys(&sheet));
            for row in sheet["writer_cells"]["not_joined"]
                .as_array()
                .into_iter()
                .flatten()
            {
                let reason = row["reason"].as_str().unwrap_or_default().to_string();
                for key in row["writer_keys"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(Value::as_str)
                {
                    official.insert(key.to_string(), reason.clone());
                }
                if let Some(key) = row["writer_key"].as_str() {
                    official.insert(key.to_string(), reason.clone());
                }
            }
        }
    }
    let candidates: Vec<&String> = shown
        .keys()
        .filter(|key| {
            let base = key.split('#').next().unwrap_or(key);
            xml.contains(base) && !mapped.contains(*key) && !mapped.contains(base)
        })
        .collect();
    if candidates.is_empty() {
        return None;
    }
    let every_key: BTreeSet<String> = shown.keys().cloned().collect();
    let mut found: BTreeMap<String, Value> = BTreeMap::new();
    for draft in sample_drafts(code) {
        let Some(base) = print_of(kind, &draft) else {
            continue;
        };
        let values: BTreeMap<String, String> = values_json(kind, &draft)
            .ok()
            .and_then(|values| values.as_object().cloned())
            .unwrap_or_default()
            .into_iter()
            .filter_map(|(key, value)| Some((key, value.as_str()?.to_string())))
            .collect();
        for key in &candidates {
            if found
                .get(*key)
                .is_some_and(|seen| seen["status"] == "moves a printed box")
            {
                continue;
            }
            let field = &shown[*key];
            let current = values.get(*key).map(String::as_str).unwrap_or_default();
            let mut status = json!({"status": "never moves a printed box"});
            let mut tried = false;
            for typed in trials(field, current) {
                let mut changed = draft.clone();
                let edits = Map::from_iter([((*key).clone(), json!(typed))]);
                let Ok(rejected) = apply_screen_edits(kind, &mut changed, &edits, true, &every_key)
                else {
                    continue;
                };
                if let Some(why) = rejected.get(*key) {
                    if !tried {
                        status = json!({"status": "refused", "why": why});
                    }
                    continue;
                }
                tried = true;
                let Some(after) = print_of(kind, &changed) else {
                    continue;
                };
                let moved: Vec<&String> = printed_keys
                    .iter()
                    .filter(|printed| base.get(*printed) != after.get(*printed))
                    .collect();
                if !moved.is_empty() {
                    status = json!({"status": "moves a printed box", "boxes": moved});
                    break;
                }
                status = json!({"status": "never moves a printed box"});
            }
            // A box that moves for any sample moves, whichever sample came first.
            let keep = match found.get(*key) {
                None => true,
                Some(seen) => {
                    status["status"] == "moves a printed box"
                        || (seen["status"] == "refused" && status["status"] != "refused")
                }
            };
            if keep {
                found.insert((*key).clone(), status);
            }
        }
    }
    let mut entries = Map::new();
    for key in candidates {
        let mut entry = found
            .remove(key)
            .unwrap_or_else(|| json!({"status": "no sample"}));
        let field = &shown[key];
        entry["label"] = field["l"].clone();
        entry["type"] = field["t"].clone();
        if let Some(reason) = official.get(key.split('#').next().unwrap_or(key)) {
            entry["official_reason"] = json!(reason);
        }
        entries.insert(key.clone(), entry);
    }
    Some(entries)
}

#[test]
#[ignore = "writes forms/print-gaps.json: every drawn field the official XML carries that no printed box shows (cargo test -p bir-app-api write_print_gaps -- --ignored)"]
fn write_print_gaps() {
    setup();
    let root = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");
    let mut out = Map::new();
    for kind in AgentFormKind::all() {
        if let Some(entries) = form_print_gaps(kind) {
            out.insert(kind.form_code().to_string(), Value::Object(entries));
        }
    }
    let path = format!("{root}/forms/print-gaps.json");
    std::fs::write(
        &path,
        serde_json::to_string_pretty(&Value::Object(out)).unwrap() + "\n",
    )
    .unwrap();
}

/// Drawn fields the official XML carries that no trial moves a printed box for, with no reason in their sheet's
/// `not_joined`: (form, key, why). Each one prints through a join a trial cannot reach; a key with no box takes
/// its reason in the sheet's `not_joined` instead.
const PRINTS_OR_REASON_EXCEPTIONS: &[(&str, &str, &str)] = &[
    (
        "1700",
        "frm1700:rdoPg2I1PartVIEmployeeT",
        "prints as the upper box of Schedule 1 row 1's mark cell (p2c72-i0, an X-box join); a trial cannot move a radio's box",
    ),
    (
        "1700",
        "frm1700:rdoPg2I3PartVIEmployeeT",
        "prints as the upper box of Schedule 1 row 3's mark cell (p2c82-i0, an X-box join); a trial cannot move a radio's box",
    ),
    (
        "1700",
        "frm1700:rdoPg2I4PartVIEmployeeT",
        "prints as the upper box of Schedule 1 row 4's mark cell (p2c87-i0, an X-box join); a trial cannot move a radio's box",
    ),
    (
        "1801",
        "frm1801v2018:txtDateYear",
        "prints its last two digits in the date comb p1c4 (a short-date join); a trial cannot move a derived join's source",
    ),
];

/// Every drawn field the official XML carries prints in a box, moves one, or has a reason: the official program's
/// (the sheet's `not_joined`) or a named exception above.
#[test]
fn every_drawn_official_field_prints_or_has_a_reason() {
    setup();
    let mut unexplained = Vec::new();
    let mut matched = BTreeSet::new();
    for kind in AgentFormKind::all() {
        let code = kind.form_code();
        let Some(entries) = form_print_gaps(kind) else {
            continue;
        };
        for (key, entry) in &entries {
            if entry["status"] != "never moves a printed box"
                || entry.get("official_reason").is_some()
            {
                continue;
            }
            match PRINTS_OR_REASON_EXCEPTIONS
                .iter()
                .find(|(form, named, _)| *form == code && named == key)
            {
                Some(_) => {
                    matched.insert((code, key.clone()));
                }
                None => unexplained.push(format!("{code} {key}")),
            }
        }
    }
    assert!(
        unexplained.is_empty(),
        "{} drawn fields print nowhere and have no reason:\n{}",
        unexplained.len(),
        unexplained.join("\n")
    );
    let stale: Vec<_> = PRINTS_OR_REASON_EXCEPTIONS
        .iter()
        .filter(|(form, key, _)| !matched.contains(&(*form, key.to_string())))
        .map(|(form, key, _)| format!("{form} {key}"))
        .collect();
    assert!(
        stale.is_empty(),
        "exceptions that now print or carry a reason: {stale:?}"
    );
}

const PRINT_BOXES: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../forms/print-boxes.json");

/// Every box each form's sheet prints a value into, for the form guide's coverage test (nsh reads it; the sheets are
/// too large to load there): form code -> [[cell id, writer key, page]], in sheet order.
fn print_boxes() -> Value {
    let mut out = Map::new();
    for kind in AgentFormKind::all() {
        let code = kind.form_code();
        let Some(slug) = crate::bir_module::print_slug_for(code) else {
            continue;
        };
        let sheet =
            bir_sheet::embedded_sheet(slug).unwrap_or_else(|error| panic!("{code} sheet: {error}"));
        let mut boxes = Vec::new();
        let mut page_no = 0;
        for page in sheet.papers.iter().flat_map(|paper| &paper.pages) {
            page_no += 1;
            for cell in &page.cells {
                if !cell.writer_key.is_empty() {
                    boxes.push(json!([cell.id, cell.writer_key, page_no]));
                }
            }
        }
        out.insert(code.to_string(), Value::Array(boxes));
    }
    Value::Object(out)
}

#[test]
#[ignore = "writes forms/print-boxes.json from the sheets (cargo test -p bir-app-api write_print_boxes -- --ignored)"]
fn write_print_boxes() {
    std::fs::write(
        PRINT_BOXES,
        serde_json::to_string(&print_boxes()).unwrap() + "\n",
    )
    .unwrap();
}

#[test]
fn print_boxes_match_the_sheets() {
    let committed: Value = serde_json::from_str(
        &std::fs::read_to_string(PRINT_BOXES).expect("forms/print-boxes.json"),
    )
    .expect("JSON");
    assert!(
        committed == print_boxes(),
        "forms/print-boxes.json is stale: run write_print_boxes"
    );
}

const PRINT_BOX_RECTS: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../forms/print-box-rects.json"
);

/// Where every cell of each form's sheet sits, for the guide-box test (nsh reads it; the sheets are too large to load
/// there): form code -> [[page, cell id, writer key, x, y, w, h]] in sheet order, in form-page points to 0.01. A box
/// the preview hovers (a fillable cell with a writer key) gives its writer key and its hit box; any other cell (a
/// label, a heading) gives "" and its whole rectangle.
fn print_box_rects() -> Value {
    let round = |value: f64| (value * 100.0).round() / 100.0;
    let mut out = Map::new();
    for kind in AgentFormKind::all() {
        let code = kind.form_code();
        let Some(slug) = crate::bir_module::print_slug_for(code) else {
            continue;
        };
        let sheet =
            bir_sheet::embedded_sheet(slug).unwrap_or_else(|error| panic!("{code} sheet: {error}"));
        let mut cells = Vec::new();
        let mut page_no = 0;
        for page in sheet.papers.iter().flat_map(|paper| &paper.pages) {
            page_no += 1;
            for cell in &page.cells {
                let hovered = cell.fillable() && !cell.writer_key.is_empty();
                let (key, x, y, w, h) = if hovered {
                    let hit = cell.hit_box();
                    (cell.writer_key.as_str(), hit.x, hit.y, hit.w, hit.h)
                } else {
                    ("", cell.x, cell.y, cell.w, cell.h)
                };
                cells.push(json!([
                    page_no,
                    cell.id,
                    key,
                    round(x),
                    round(y),
                    round(w),
                    round(h)
                ]));
            }
        }
        out.insert(code.to_string(), Value::Array(cells));
    }
    Value::Object(out)
}

#[test]
#[ignore = "writes forms/print-box-rects.json from the sheets (cargo test -p bir-app-api write_print_box_rects -- --ignored)"]
fn write_print_box_rects() {
    std::fs::write(
        PRINT_BOX_RECTS,
        serde_json::to_string(&print_box_rects()).unwrap() + "\n",
    )
    .unwrap();
}

#[test]
fn print_box_rects_match_the_sheets() {
    let committed: Value = serde_json::from_str(
        &std::fs::read_to_string(PRINT_BOX_RECTS).expect("forms/print-box-rects.json"),
    )
    .expect("JSON");
    assert!(
        committed == print_box_rects(),
        "forms/print-box-rects.json is stale: run write_print_box_rects"
    );
}

/// Every printed box no editor field shows (an exception or a `no_field` key) has a note in forms/print-box-notes.json,
/// and every note belongs to such a box: a printed box never shows nothing on hover.
#[test]
fn print_box_notes_cover_every_unfilled_box() {
    let exceptions: Value = serde_json::from_str(include_str!(
        "../../../../../forms/print-key-exceptions.json"
    ))
    .expect("forms/print-key-exceptions.json");
    let mut wrong = Vec::new();
    for kind in AgentFormKind::all() {
        let code = kind.form_code();
        let mut unfilled: std::collections::BTreeSet<String> = exceptions[code]
            .as_object()
            .into_iter()
            .flatten()
            .map(|(key, _)| key.clone())
            .collect();
        unfilled.extend(
            print_keys::joins()["no_field"][code]["keys"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
                .map(str::to_string),
        );
        let notes = print_keys::print_notes(code);
        for key in &unfilled {
            match notes.get(key).and_then(Value::as_str) {
                Some(note) if !note.trim().is_empty() => {}
                _ => wrong.push(format!("{code}: {key} has no note")),
            }
        }
        for key in notes.keys().filter(|key| !unfilled.contains(*key)) {
            wrong.push(format!("{code}: {key} has a note but leads to a field"));
        }
        if !notes.is_empty() {
            assert_eq!(
                schema_entry(code).expect("a schema")["print_notes"],
                Value::Object(notes),
                "{code}: the schema carries its notes"
            );
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn probe_boxes_never_tried() {
    setup();
    for kind in AgentFormKind::all() {
        for (key, entry) in form_print_gaps(kind).into_iter().flatten() {
            if entry["status"] == "refused" || entry["status"] == "no sample" {
                println!("GAP {} {key} {entry}", kind.form_code());
            }
        }
    }
}
