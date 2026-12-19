//! `forms/print-key-sources.json`: the editor field each printed box shows,
//! so the form guide outlines every box a field prints and every printed box
//! leads back to its field.
//!
//! `write_print_key_sources` (ignored) reads the map off the forms on every
//! committed sample draft (`tests/v2-print-input`); the in-step test keeps
//! it true to the sheets and the editor's schema.

use super::*;

const SOURCES: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../forms/print-key-sources.json");
/// The printed keys no editor field explains, for a person to read (not committed).
const REPORT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../forms/print-key-sources.unexplained.txt");
const SAMPLES: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/v2-print-input");

/// Every box the form page draws: key -> its type (`t`). Page copies and
/// other `hidden` fields are not drawn.
fn shown_fields(form: &Value) -> BTreeMap<String, Value> {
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
    let sheet = bir_sheet::embedded_sheet(slug).unwrap_or_else(|error| panic!("{code} sheet: {error}"));
    for cell in sheet.papers.iter().flat_map(|paper| &paper.pages).flat_map(|page| &page.cells) {
        if !cell.writer_key.is_empty() {
            cells.entry(cell.writer_key.clone()).or_default().push(cell.id.clone());
        }
    }
    cells
}

/// Whether the page draws the field a printed key names, as the page looks it up (`session.ts` `editorKeyOf`).
fn drawn(shown: &BTreeMap<String, Value>, key: &str) -> bool {
    shown.contains_key(key) || shown.contains_key(&format!("{key}#occurrence-1"))
}

fn sample_drafts(code: &str) -> Vec<Value> {
    let mut drafts = Vec::new();
    for entry in std::fs::read_dir(SAMPLES).expect("tests/v2-print-input") {
        let path = entry.expect("a sample").path();
        let sample: Value = serde_json::from_str(&std::fs::read_to_string(&path).expect("a sample")).expect("JSON");
        if sample["form_code"] == code {
            drafts.push(sample["draft"].clone());
        }
    }
    drafts
}

/// Values to type into a box to see where it prints: its own kind's first.
fn trials(field: &Value, current: &str) -> Vec<String> {
    let kind = field["t"].as_str().unwrap_or("text");
    let mut out: Vec<String> = match kind {
        "chk" | "radio" => vec![if matches!(current, "true" | "1" | "Y") { "false" } else { "true" }.into()],
        "sel" => field["o"]
            .as_array()
            .into_iter()
            .flatten()
            .chain(field["options"].as_array().into_iter().flatten())
            .filter_map(|option| option.as_str().or_else(|| option["v"].as_str()).or_else(|| option["value"].as_str()))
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
        out.extend(["1", "2", "3"].iter().filter(|option| **option != current).map(|option| option.to_string()));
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
        _ if typed.chars().any(|c| c.is_ascii_alphabetic()) && !typed.contains('@') => printed.contains(&typed.to_uppercase()),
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

/// Text in a comparable form: letters and digits only, upper case.
fn plain(value: &str) -> String {
    value.chars().filter(char::is_ascii_alphanumeric).collect::<String>().to_uppercase()
}

/// A box printing a whole row (a TIN's digits, a date's parts) goes to the row's first box: the page outlines the
/// row's boxes together.
fn one_row<'a>(shown: &BTreeMap<String, Value>, keys: &[&'a String]) -> Option<&'a String> {
    let row = |key: &String| shown[key.as_str()]["row_at"].as_u64();
    if keys.len() < 2 || !keys.iter().all(|key| row(key) == row(keys[0])) {
        return None;
    }
    keys.iter().copied().min_by_key(|key| shown[key.as_str()]["place"].as_u64())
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
                || (last.chars().next().is_some_and(|c| c.is_ascii_digit()) && name.eq_ignore_ascii_case(&format!("txt{last}")))
                || (last.chars().any(|c| c.is_ascii_digit())
                    && last.chars().any(|c| c.is_ascii_alphabetic())
                    && name.to_ascii_lowercase().ends_with(&last.to_ascii_lowercase()))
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
    with_database(|db| print_map(db, kind, draft)).ok().map(|printed| printed.0)
}

#[test]
#[ignore = "writes forms/print-key-sources.json (cargo test -p bir-app-api write_print_key_sources -- --ignored); forms/print-key-sources.unexplained.txt lists the boxes no field explains"]
fn write_print_key_sources() {
    setup();
    let mut sources = Map::new();
    let mut report = String::new();
    for kind in AgentFormKind::all() {
        let code = kind.form_code();
        let Some(form) = schema_entry(code) else {
            continue;
        };
        let shown = shown_fields(form);
        let cells = printed_cells(code);
        let unexplained: BTreeSet<&String> = cells.keys().filter(|key| !drawn(&shown, key)).collect();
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
                let printed = plain(&printed);
                if printed.len() < 3 || printed.chars().all(|c| c == '0') || printed == "TRUE" || printed == "FALSE" {
                    continue;
                }
                for (field, value) in &values {
                    let value = plain(value);
                    if !shown.contains_key(field) || value == "TRUE" || value == "FALSE" {
                        continue;
                    }
                    if value == printed || (printed.len() >= 6 && value.contains(&printed)) {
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
                    let Ok(rejected) = apply_screen_edits(kind, &mut changed, &edits, true, &every_key) else {
                        continue;
                    };
                    if rejected.contains_key(key) {
                        continue;
                    }
                    let Some(after) = print_of(kind, &changed) else {
                        continue;
                    };
                    let moved: Vec<&String> =
                        unexplained.iter().copied().filter(|printed| base.get(*printed) != after.get(*printed)).collect();
                    if moved.is_empty() && after == base {
                        continue;
                    }
                    for printed in moved {
                        let piece = shows_piece(&typed, kind_of_box, after.get(printed).map(String::as_str).unwrap_or_default());
                        let seen = evidence.entry(printed.clone()).or_default().moved_by.entry(key.clone()).or_default();
                        *seen |= piece;
                    }
                    break;
                }
            }
        }
        let mut map = Map::new();
        let mut left = Vec::new();
        for key in &unexplained {
            let here = evidence.remove(*key).unwrap_or_default();
            let strong: Vec<&String> = here.moved_by.iter().filter(|(_, piece)| **piece).map(|(key, _)| key).collect();
            let equal_and_moved: Vec<&String> = here.equal_to.iter().filter(|key| here.moved_by.contains_key(*key)).collect();
            // A box printing a whole row (a TIN's digits, a date's parts) goes to the row's first box: the page
            // outlines the row's boxes together.
            let source = if strong.len() == 1 {
                Some(strong[0])
            } else if let Some(first) = one_row(&shown, &strong) {
                Some(first)
            } else if equal_and_moved.len() == 1 {
                Some(equal_and_moved[0])
            } else if here.moved_by.len() == 1 {
                here.moved_by.keys().next()
            } else if let Some(first) = one_row(&shown, &here.moved_by.keys().collect::<Vec<_>>()) {
                Some(first)
            } else if here.moved_by.is_empty() && here.equal_to.len() == 1 {
                here.equal_to.iter().next()
            } else if let Some(first) = one_row(&shown, &here.parts.iter().collect::<Vec<_>>()).filter(|_| here.moved_by.is_empty()) {
                Some(first)
            } else {
                None
            };
            let named = named_by(key, &shown);
            let named_and_equal: Vec<&String> = named.iter().filter(|key| here.equal_to.contains(*key)).collect();
            // A drawn box the printed key names by itself wins (`derived:sched1_rate1` is `txtATCRate1`, which the
            // ATC choice fills); else the evidence; else a name among the equal values.
            // The page-header TIN digits are the taxpayer's: the form's first TIN row (a signatory's TIN can match it).
            let first_tin = (key.as_str() == "derived:tin_digits")
                .then(|| {
                    shown
                        .iter()
                        .filter(|(field, _)| field.rsplit(':').next().is_some_and(|name| name.to_ascii_lowercase().ends_with("tin1")))
                        .min_by_key(|(_, box_)| box_["place"].as_u64())
                        .map(|(field, _)| field.clone())
                })
                .flatten();
            let source = if first_tin.is_some() {
                first_tin
            } else if named.len() == 1 {
                Some(named[0].clone())
            } else {
                source.cloned()
            }
                .or_else(|| (named_and_equal.len() == 1).then(|| named_and_equal[0].clone()));
            let source = source.as_ref();
            match source {
                Some(source) => {
                    map.insert((*key).clone(), json!(source));
                }
                None => left.push((key, format!(
                    "  {key} (boxes {}) prints {:?}; moved by {:?}; equal to {:?}",
                    cells[*key].join(", "),
                    here.printed,
                    here.moved_by.keys().collect::<Vec<_>>(),
                    here.equal_to
                ))),
            }
        }
        // A numbered box with no evidence of its own (an empty sample row) follows its numbered siblings: when
        // `derived:sched1_atc1` shows `drpATC1`, `derived:sched1_atc3` shows `drpATC3`.
        let mut still = Vec::new();
        for (key, line) in left {
            let sibling = numbered(key).and_then(|(stem, number)| {
                map.iter().find_map(|(other, target)| {
                    let (other_stem, other_number) = numbered(other)?;
                    let base = target.as_str()?.strip_suffix(other_number).filter(|_| other_stem == stem)?;
                    let target = format!("{base}{number}");
                    drawn(&shown, &target).then_some(target)
                })
            });
            match sibling {
                Some(target) => {
                    map.insert((*key).clone(), json!(target));
                }
                None => still.push(line),
            }
        }
        let mut left = still;
        left.sort();
        if !left.is_empty() {
            report.push_str(&format!("{code}: {} printed keys no editor field explains\n{}\n", left.len(), left.join("\n")));
        }
        if !map.is_empty() {
            sources.insert(code.to_string(), Value::Object(map));
        }
    }
    let mut text = serde_json::to_string_pretty(&Value::Object(sources)).expect("JSON");
    text.push('\n');
    std::fs::write(SOURCES, text).expect("forms/print-key-sources.json");
    std::fs::write(REPORT, report).expect("the report");
}

#[test]
fn print_key_sources_name_printed_keys_and_drawn_fields() {
    let sources = print_keys::sources().as_object().expect("an object by form");
    let mut wrong = Vec::new();
    for (code, map) in sources {
        let Some(form) = schema_entry(code) else {
            wrong.push(format!("{code}: no such form"));
            continue;
        };
        let shown = shown_fields(form);
        let cells = printed_cells(code);
        for (printed, field) in map.as_object().expect("printed key -> field") {
            let field = field.as_str().unwrap_or_default();
            if !cells.contains_key(printed) {
                wrong.push(format!("{code}: {printed} is printed in no box"));
            }
            if drawn(&shown, printed) {
                wrong.push(format!("{code}: {printed} is a drawn field itself"));
            }
            if !drawn(&shown, field) {
                wrong.push(format!("{code}: {printed} -> {field}, a field the page does not draw"));
            }
        }
        assert_eq!(form["print_keys"], *map, "{code}: the built schema carries its print keys");
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn the_1602q_page_resolves_its_address_relief_and_page_2_name() {
    let keys = &print_keys::sources()["1602Q"];
    assert_eq!(keys["derived:address_line1"], "frm1602Q:txtAddress");
    assert_eq!(keys["derived:line:address_line2"], "frm1602Q:txtAddress");
    assert_eq!(keys["derived:line:tax_relief_specify"], "frm1602Q:lstSpecialTax");
    assert_eq!(keys["frm1602Q:txtPage2Agent"], "frm1602Q:txtTaxpayerName");
}

