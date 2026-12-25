//! Every value a return files for a row added to a table is on its paper,
//! and every box of such a row leads somewhere in the form guide.
//!
//! The rows are found by what the return files, not by a list of tables: a
//! sample draft's own arrays are filled up row by row, and every control its
//! XML then holds beyond the return with one row is an added row's (or a
//! printed row's the return did not hold before). Each such control that
//! carries a value must print it, on one page, in a cell of its own key or
//! of the print-only key named for it in [`ADDED_ROWS`]; a value too
//! long for its cell must be listed whole under the form's pages. A control
//! that has neither fails by name.

use super::print_keys::{ADDED_ROWS, key_in, row_in};
use super::*;
use bir_core::forms::queueable::QueueableForm;

const SAMPLES: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/v2-print-input");

/// Added rows checked past a table's printed ones, besides its own most.
const ROWS: &[usize] = &[1, 10, 15, 27, 40];

/// A row's tick boxes: `(form, the filed control, the box on the form's own
/// last row)`.
const TICKED: &[(&str, &str, &str)] = &[
    ("1700", "frm1700:rdoPg2I4_{n}PartVIEmployeeT", "p2c87-i0"),
    ("1700", "frm1700:rdoPg2I4_{n}PartVIEmployeeS", "p2c87-i1"),
];

/// Controls that are no value of a row: `(form, control, what it is)`.
const NOT_A_ROW_VALUE: &[(&str, &str, &str)] = &[
    (
        "2200M",
        "frm2200M:txtSched1ATC{n}",
        "the ATC printed once beside its group of rows",
    ),
    (
        "2552",
        "Pg2Pt5Sch{n}PopLength",
        "how many rows the page's popup holds",
    ),
];

/// The most rows the app lets a return hold in one of its arrays, where it
/// has such a limit.
fn most_rows(code: &str, pointer: &str) -> Option<usize> {
    use bir_core::forms::{
        DYNAMIC_SCHEDULE_ROW_LIMIT, form_1600pt, form_1600vt, form_1600wp, form_1601eq,
        form_1601fq, form_1700, form_1702ex, form_2000, form_2000ot, form_2200m, form_2200p,
        form_2307, form_2552,
    };
    match (code, pointer) {
        ("1600PT", "/atc_rows") => Some(form_1600pt::FORM_1600PT_ATC_OPTIONS.len()),
        ("1600VT", "/atc_rows") => Some(form_1600vt::FORM_1600VT_ATC_OPTIONS.len()),
        // Items 14 and 15.
        ("1600WP", "/atc_rows") => Some(2),
        ("1600WP", "/schedule") => Some(form_1600wp::FORM_1600WP_SCHEDULE_ROWS),
        ("1601EQ", "/schedule") => Some(form_1601eq::FORM_1601EQ_ATC_OPTIONS.len()),
        ("1601FQ", "/schedule") => {
            Some(form_1601fq::Form1601FqCategory::Private.atc_options().len())
        }
        ("1601C", _) | ("2200A", "/others") => Some(DYNAMIC_SCHEDULE_ROW_LIMIT),
        ("2307", _) => Some(form_2307::ROWS_PER_SECTION),
        ("1700", "/employers") => Some(form_1700::FORM_1700_MAX_EMPLOYERS),
        ("1702EX", _) => Some(form_1702ex::FORM_1702EX_MAX_ROWS),
        ("2000", _) => Some(form_2000::FORM_2000_MAX_ROWS),
        ("2000OT", _) => Some(form_2000ot::FORM_2000OT_MAX_ROWS),
        ("2200M", _) => Some(form_2200m::FORM_2200M_MAX_ROWS),
        ("2200P", _) => Some(form_2200p::FORM_2200P_MAX_ROWS),
        ("2552", "/schedule") => Some(form_2552::FORM_2552_MAX_SCHEDULE_ROWS),
        _ => None,
    }
}

/// Every array of rows in a draft, by its JSON pointer.
fn arrays(value: &Value, at: &str, out: &mut Vec<(String, usize)>) {
    match value {
        Value::Object(fields) => fields
            .iter()
            .for_each(|(name, field)| arrays(field, &format!("{at}/{name}"), out)),
        Value::Array(list) if list.first().is_none_or(Value::is_object) => {
            out.push((at.to_owned(), list.len()));
        }
        _ => {}
    }
}

/// Row `by` of an array whose rows are ATCs of the form's own list, each
/// chosen once; its other values are `row`'s.
fn atc_row(code: &str, pointer: &str, row: &Value, by: usize) -> Option<Value> {
    use bir_core::forms::{form_1600pt, form_1600vt, form_1601eq, form_1601fq};
    let mut row = varied(row, by);
    match (code, pointer) {
        ("1600PT", "/atc_rows") => {
            let option = form_1600pt::FORM_1600PT_ATC_OPTIONS.get(by)?;
            row["atc_code"] = json!(option.code);
            row["rate_text"] = json!(option.rate_text);
        }
        ("1600VT", "/atc_rows") => {
            let option = form_1600vt::FORM_1600VT_ATC_OPTIONS.get(by)?;
            row["atc_code"] = json!(option.code);
            row["rate_text"] = json!(option.rate_text);
        }
        ("1601EQ", "/schedule") => {
            row["atc_code"] = json!(form_1601eq::FORM_1601EQ_ATC_OPTIONS.get(by)?.code);
        }
        ("1601FQ", "/schedule") => {
            let options = form_1601fq::Form1601FqCategory::Private.atc_options();
            row["atc_code"] = json!(options.get(by)?.code);
            row["popup_index"] = json!(by);
        }
        _ => return None,
    }
    Some(row)
}

/// Arrays no sample fills, each with a first row (the sample's draft, its
/// form's row shape): the draft then grows like any other.
fn seeded(code: &str, draft: &Value) -> Option<Value> {
    let mut draft = draft.clone();
    let named = json!([{ "description": "SAMPLE ENTRY", "amount": 1250.0 }]);
    match code {
        "1601FQ" => {
            draft["schedule"] = json!([{
                "popup_index": 0, "atc_code": "", "tax_base": 1000.0, "tax_withheld": 0.0
            }]);
        }
        "1701MS" => {
            for column in ["taxpayer", "spouse"] {
                draft[column]["source"] = json!("business");
                draft[column]["tax_option"] = json!("exempt");
                draft[column]["itemized_rows"] = named.clone();
            }
        }
        "1702EX" => draft["other_credits"] = named,
        "1800" => draft["deductions"] = json!([{ "title": "SAMPLE ENTRY", "amount": 1250.0 }]),
        // Two schedules with rows like their neighbour's.
        "2000" => {
            // Only the eDST System's returns hold advance payments, and they
            // hold no Schedule 2 or 4.
            draft["affixture_mode"] = json!("edst");
            draft["schedule3"] = draft["schedule2"].take();
            draft["schedule2"] = json!([]);
            draft["schedule4"] = json!([]);
        }
        "2550M" => draft["schedule_8"] = draft["schedule_6"].clone(),
        _ => return None,
    }
    Some(draft)
}

/// Arrays that take no further row, and why.
const FIXED: &[(&str, &str)] = &[
    ("1600PT /schedule", "five rows on the form"),
    ("1600VT /schedule", "five rows on the form"),
    ("1600WP /atc_rows", "Items 14 and 15"),
    ("1601FQ /schedule1", "five rows on the form"),
    ("1701MS /spouse/itemized_rows", "only their total is filed"),
    (
        "1701MS /taxpayer/itemized_rows",
        "only their total is filed",
    ),
    ("1702EX /other_credits", "two rows on the form"),
    ("1702Q /other_credits", "two rows on the form"),
    ("1707 /buyers", "three rows on the form"),
    ("1707 /sellers", "three rows on the form"),
    ("1800 /deductions", "Items 28 to 32"),
    ("1800 /donees", "donees A to E"),
    ("2200A /schedule", "one row for each printed product"),
    ("2200AN /automobiles", "one row for each printed class"),
    ("2200AN /goods", "one row for each printed class"),
    ("2200AN /other_goods", "two rows on the form"),
    ("2200C /schedule", "ten rows on the form"),
    ("2200S /beverages", "one row for each printed product"),
    ("2200T /others", "three rows on the form"),
    ("2200T /schedule", "one row for each printed product"),
    ("2307 /business_rows", "ten rows on the form"),
    ("2307 /expanded_rows", "ten rows on the form"),
    ("2551Q /schedule_1", "six rows on the form"),
    ("2552 /exempt_transactions", "five rows on the form"),
    ("2552 /non_taxable_transactions", "five rows on the form"),
    ("2553 /schedule", "Items 14 to 18"),
];

/// Arrays of a draft that hold no rows of the form: the app's own notes.
const NOT_ROWS: &[&str] = &["/calculation_issues", "/migration_review_items"];

/// A row like `row`, its amounts its own.
fn varied(row: &Value, by: usize) -> Value {
    let mut row = row.clone();
    if let Some(fields) = row.as_object_mut() {
        for field in fields.values_mut() {
            if let Some(number) = field.as_f64().filter(|number| *number != 0.0)
                && field.is_f64()
            {
                *field = json!(number + by as f64);
            }
        }
    }
    row
}

/// The controls the return's XML holds, with their values.
fn filed(kind: AgentFormKind, draft: &Value) -> Result<BTreeMap<String, String>, String> {
    let xml = match kind {
        AgentFormKind::Form1601C => {
            let draft: bir_core::forms::Form1601CDraft =
                serde_json::from_value(draft.clone()).map_err(|error| error.to_string())?;
            draft.to_bir_xml_payload()
        }
        // No row can be added to its schedule.
        AgentFormKind::Form2551Q => return agent::field_map(kind, draft),
        AgentFormKind::Queueable(queueable) => {
            bir_core::with_queueable_kind!(queueable, F => {
                let draft: F =
                    serde_json::from_value(draft.clone()).map_err(|error| error.to_string())?;
                // These write their rows past the generated layout.
                if matches!(kind.form_code(), "2307" | "2550M" | "2552") {
                    return Ok(draft.field_map());
                }
                let layout = draft.official_layout().map_err(|error| format!("{error:?}"))?;
                bir_core::official_xml::write(&layout, &draft.field_map())
                    .map_err(|error| error.to_string())?
            })
        }
    };
    Ok(xml
        .split("<div>")
        .filter_map(|part| part.split_once("</div>"))
        .filter_map(|(body, _)| {
            let (key, rest) = body.split_once('=')?;
            let raw = rest.strip_suffix(&format!("{key}=")).unwrap_or(rest);
            let value = bir_core::official_xml::js_unescape(raw).unwrap_or_else(|| raw.to_string());
            Some((key.to_string(), value))
        })
        .collect())
}

fn squeezed(text: &str) -> String {
    text.chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_uppercase)
        .collect()
}

/// Whether `printed` shows `value`: its letters and digits, an amount in
/// whole pesos, or a date with a two-digit year.
fn shows(printed: &str, value: &str) -> bool {
    let (shown, wanted) = (squeezed(printed), squeezed(value));
    if shown.contains(&wanted) {
        return true;
    }
    let number = |text: &str| -> Option<f64> {
        text.chars()
            .filter(|c| !matches!(c, ',' | '%') && !c.is_whitespace())
            .collect::<String>()
            .parse()
            .ok()
    };
    if let (Some(shown), Some(wanted)) = (number(printed), number(value)) {
        return (shown - wanted).abs() < 1.0;
    }
    let parts: Vec<&str> = value.split('/').collect();
    matches!(parts[..], [month, day, year]
        if year.len() == 4 && shown.contains(&format!("{month:0>2}{day:0>2}{}", &year[2..])))
}

/// Whether a filed value says nothing: blank, unticked or zero.
fn says_nothing(value: &str) -> bool {
    let value = value.trim();
    value == "false"
        || value
            .chars()
            .all(|c| matches!(c, '0' | '.' | ',' | '%' | '-') || c.is_whitespace())
}

/// A schedule control's column and the number of its row, which it ends with.
fn row_number(key: &str) -> Option<(&str, usize)> {
    let column = key.trim_end_matches(|c: char| c.is_ascii_digit());
    Some((column, key[column.len()..].parse().ok()?))
}

/// What the forms' samples show with their tables filled up.
#[derive(Default)]
struct Found {
    /// How many filed values of added rows were looked for on the paper.
    values: usize,
    /// The arrays that grow.
    growing: BTreeSet<String>,
    /// The filed values the paper leaves out, each named.
    left_out: Vec<String>,
    /// The boxes of added rows, by form and cell, each by its added row: the
    /// field or the note the form guide leads it to, or the key it has none for.
    boxes: BTreeMap<(String, String), BTreeMap<usize, Result<String, String>>>,
}

impl Found {
    fn add(&mut self, other: Self) {
        self.values += other.values;
        self.growing.extend(other.growing);
        self.left_out.extend(other.left_out);
        for (at, rows) in other.boxes {
            self.boxes.entry(at).or_default().extend(rows);
        }
    }
}

/// The added rows' boxes on a filled form: each copy of a box the form prints
/// a value in, by that box's id. A copy leads to a field of the page or says
/// in a note what it holds.
fn guide_boxes(code: &str, form: &bir_sheet::SheetData, filled: &bir_sheet::FilledSheet) -> Found {
    let boxes = form.papers.iter().flat_map(|paper| &paper.pages);
    let boxes: BTreeSet<&str> = boxes
        .flat_map(|page| &page.cells)
        .filter(|cell| cell.fillable() && !cell.writer_key.is_empty())
        .map(|cell| cell.id.as_str())
        .collect();
    let (entry, fields) = (schema_entry(code).expect("form schema"), schema_keys(code));
    let mut found = Found::default();
    let pages = filled.papers.iter().flat_map(|paper| &paper.pages);
    for cell in pages.flat_map(|page| &page.cells).map(|cell| &cell.cell) {
        // A copy's id is its box's, the table and the added row (0 their total).
        let copy = cell.id.split_once('+').filter(|(id, _)| boxes.contains(id));
        let Some((id, row)) = copy.and_then(|(id, copy)| Some((id, copy.split_once('-')?.1)))
        else {
            continue;
        };
        let row = row.parse().unwrap_or_else(|_| panic!("{code} {}", cell.id));
        let key = cell.writer_key.as_str();
        let field = entry["print_keys"][key].as_str().unwrap_or(key);
        let leads = fields.contains(field) || entry["print_notes"][key].is_string();
        let led = if leads && cell.fillable() {
            Ok(field.to_string())
        } else {
            Err(key.to_string())
        };
        let rows = found.boxes.entry((code.into(), id.into())).or_default();
        rows.insert(row, led);
    }
    found
}

/// The values of the rows a return holds beyond its first that its paper
/// leaves out, and the boxes of the rows it adds.
fn left_out(code: &str, one_row: &Value, draft: &Value, name: &str) -> Found {
    let kind = AgentFormKind::from_code(code).expect("form kind");
    let nothing = |error: String| Found {
        left_out: vec![error],
        ..Found::default()
    };
    let (before, after) = match (filed(kind, one_row), filed(kind, draft)) {
        (Ok(before), Ok(after)) => (before, after),
        (Err(error), _) | (_, Err(error)) => return nothing(format!("{name}: no XML: {error}")),
    };
    let slug = crate::bir_module::print_slug_for(code).expect("print sheet");
    let sheet = bir_sheet::embedded_sheet(slug).expect("sheet");
    // The rows the sheet prints of each column: `txtName` with 1 to 6.
    let mut printed_rows: BTreeMap<&str, usize> = BTreeMap::new();
    for cell in sheet
        .papers
        .iter()
        .flat_map(|paper| &paper.pages)
        .flat_map(|page| &page.cells)
    {
        if let Some((column, row)) = row_number(&cell.writer_key) {
            let last = printed_rows.entry(column).or_default();
            *last = row.max(*last);
        }
    }
    let added: Vec<(&String, &String)> = after
        .iter()
        // A return that files its blank rows too (1600WP's ten) holds an
        // added row's controls already, saying nothing.
        .filter(|(key, value)| {
            before.get(*key).is_none_or(|held| {
                says_nothing(held)
                    && !says_nothing(value)
                    && row_number(key).is_some_and(|(column, row)| {
                        printed_rows.get(column).is_some_and(|last| row > *last)
                    })
            })
        })
        .collect();
    if added.is_empty() {
        return Found::default();
    }
    let fields = with_database(|db| print_map(db, kind, draft))
        .unwrap_or_else(|error| panic!("{name} prints: {error:?}"))
        .0;
    let filled = match bir_sheet::fill_sheet(&sheet, &fields) {
        Ok(filled) => filled,
        Err(error) => return nothing(format!("{name}: fill error {error:?}")),
    };
    // What each key prints, and where: one page, one row.
    let mut cells: BTreeMap<&str, (String, BTreeSet<(usize, usize, i64)>)> = BTreeMap::new();
    let mut listed = String::new();
    let mut ticks: BTreeSet<&str> = BTreeSet::new();
    for (paper_index, paper) in filled.papers.iter().enumerate() {
        for (page_index, page) in paper.pages.iter().enumerate() {
            for cell in page
                .cells
                .iter()
                .filter(|cell| !cell.cell.writer_key.is_empty())
            {
                let (text, places) = cells.entry(cell.cell.writer_key.as_str()).or_default();
                text.extend(cell.runs.iter().map(|run| run.text.text.as_str()));
                places.insert((paper_index, page_index, cell.cell.y.round() as i64));
            }
            ticks.extend(
                page.cells
                    .iter()
                    .flat_map(|cell| &cell.runs)
                    .filter(|run| run.text.text.trim() == "X")
                    .filter_map(|run| run.input_id.as_deref()),
            );
        }
        for strip in &paper.strips {
            for run in strip.cells.iter().flat_map(|cell| &cell.runs) {
                listed.push_str(&run.text.text);
            }
        }
    }
    let listed = squeezed(&listed);
    let mut found = guide_boxes(code, &sheet, &filled);
    for (key, value) in added {
        let value = value.trim();
        // An unticked choice is no value.
        if value.is_empty() || value == "false" {
            continue;
        }
        if NOT_A_ROW_VALUE.iter().any(|(form, template, _)| {
            *form == code && (template == key || row_in(template, key).is_some())
        }) {
            continue;
        }
        found.values += 1;
        let ticked = TICKED
            .iter()
            .filter(|(form, ..)| *form == code)
            .find_map(|(_, template, input)| Some((row_in(template, key)?, input)));
        if let Some((row, input)) = ticked {
            let marked = ticks.iter().any(|id| {
                id.strip_prefix(input)
                    .and_then(|copy| copy.strip_prefix('+'))
                    .is_some_and(|copy| copy.ends_with(&format!("-{row}")))
            });
            if !marked {
                found.left_out.push(format!("{name}: {key} is not ticked"));
            }
            continue;
        }
        let through = ADDED_ROWS
            .iter()
            .filter(|(form, ..)| *form == code)
            .find_map(|(_, template, keys)| {
                let row = row_in(template, key)?;
                Some(keys.iter().map(|key| key_in(key, row)).collect::<Vec<_>>())
            })
            .unwrap_or_else(|| vec![key.clone()]);
        let mut printed = String::new();
        let mut missing = false;
        for print_key in &through {
            let Some((text, places)) = cells.get(print_key.as_str()) else {
                found.left_out.push(format!(
                    "{name}: {key} = {value:?} has no cell ({print_key})"
                ));
                missing = true;
                continue;
            };
            if places.len() != 1 {
                found
                    .left_out
                    .push(format!("{name}: {key} prints in {} places", places.len()));
            }
            printed.push_str(text);
        }
        let zero = value
            .chars()
            .all(|c| matches!(c, '0' | '.' | ',' | '%') || c.is_whitespace());
        if missing || shows(&printed, value) || (zero && printed.trim().is_empty()) {
            continue;
        }
        if !listed.contains(&squeezed(value)) {
            found.left_out.push(format!(
                "{name}: {key} = {value:?} prints {printed:?} and is listed nowhere"
            ));
        }
    }
    found
}

/// How many of a row's values say something.
fn informative(row: &Value) -> usize {
    let blank = |value: &Value| value.is_null() || *value == json!("") || *value == json!(0.0);
    row.as_object().map_or(0, |fields| {
        fields.values().filter(|value| !blank(value)).count()
    })
}

/// One form's samples: as they are, and with each of their arrays filled up.
fn form_found(code: &str, samples: &[(String, Value)]) -> Found {
    use_ephemeral_database();
    let kind = AgentFormKind::from_code(code).expect("form kind");
    let mut all = Found::default();
    let (mut growing, mut fixed) = (BTreeSet::new(), BTreeSet::new());
    let mut filled_up = BTreeSet::new();
    for (stem, draft) in samples {
        let mut found = Vec::new();
        arrays(draft, "", &mut found);
        for (pointer, len) in found {
            if len < 1 {
                continue;
            }
            let rows = draft
                .pointer(&pointer)
                .and_then(Value::as_array)
                .expect("rows");
            let with = |rows: Vec<Value>| -> Result<Value, String> {
                let mut draft = draft.clone();
                *draft.pointer_mut(&pointer).expect("rows") = Value::Array(rows);
                agent::compute(kind, &mut draft)?;
                Ok(draft)
            };
            let one_row = match with(rows[..1].to_vec()) {
                Ok(draft) => draft,
                // The draft's own type holds this many, no more and no fewer.
                Err(error) if error.contains("expected an array of length") => continue,
                Err(error) => {
                    all.left_out
                        .push(format!("{stem} {pointer} with 1 row: {error}"));
                    continue;
                }
            };
            let mut check = |rows: Vec<Value>| -> usize {
                let count = rows.len();
                match with(rows) {
                    Ok(draft) => {
                        let name = format!("{stem} {pointer} with {count} rows");
                        let found = left_out(code, &one_row, &draft, &name);
                        let values = found.values;
                        all.add(found);
                        values
                    }
                    Err(error) => {
                        all.left_out
                            .push(format!("{stem} {pointer} with {count} rows: {error}"));
                        0
                    }
                }
            };
            let values = check(rows.clone());
            // The fullest row, repeated: every value of a row is filled.
            let fullest = rows
                .iter()
                .max_by_key(|row| informative(row))
                .expect("a row");
            // A sample's blank rows say nothing; another one fills the table.
            if informative(fullest) == 0 || !filled_up.insert(pointer.clone()) {
                continue;
            }
            let up_to = |total: usize| -> Vec<Value> {
                if atc_row(code, &pointer, fullest, 0).is_some() {
                    return (0..total)
                        .filter_map(|by| atc_row(code, &pointer, fullest, by))
                        .collect();
                }
                let mut rows = rows.clone();
                while rows.last().is_some_and(|row| informative(row) == 0) {
                    rows.pop();
                }
                rows.truncate(total);
                for by in rows.len()..total {
                    rows.push(varied(fullest, by));
                }
                rows
            };
            // An array the return files no further row of, however many it
            // holds, does not grow. (A few more can still fill rows the form
            // has, whose controls its return files blank.)
            let most = most_rows(code, &pointer);
            let first = check(up_to(most.unwrap_or(len + 25)));
            if first <= values {
                fixed.insert(format!("{code} {pointer}"));
                continue;
            }
            growing.insert(format!("{code} {pointer}"));
            for rows in ROWS
                .iter()
                .map(|added| len + added)
                .filter(|rows| most.is_none_or(|most| *rows < most))
            {
                check(up_to(rows));
            }
        }
    }
    for name in fixed.difference(&growing) {
        if !FIXED.iter().any(|(array, _)| array == name) {
            all.left_out
                .push(format!("{name}: a row more files nothing more"));
        }
    }
    all.growing = growing;
    all
}

/// Every form's samples with their tables filled up, walked once for the
/// tests below.
fn all_forms() -> &'static Found {
    static FOUND: std::sync::OnceLock<Found> = std::sync::OnceLock::new();
    FOUND.get_or_init(walk)
}

fn walk() -> Found {
    let mut forms: BTreeMap<String, Vec<(String, Value)>> = BTreeMap::new();
    let mut held: BTreeMap<String, usize> = BTreeMap::new();
    let mut paths: Vec<_> = std::fs::read_dir(SAMPLES)
        .expect("tests/v2-print-input")
        .map(|entry| entry.expect("a sample").path())
        .collect();
    paths.sort();
    for path in paths {
        let sample: Value =
            serde_json::from_str(&std::fs::read_to_string(&path).expect("a sample")).expect("JSON");
        let draft = sample["draft"].clone();
        let code = sample["form_code"].as_str().expect("form code").to_string();
        let stem = sample["stem"].as_str().unwrap_or("?").to_string();
        let mut found = Vec::new();
        arrays(&draft, "", &mut found);
        let of_form = forms.entry(code.clone()).or_default();
        if let Some(seeded) = seeded(&code, &draft) {
            arrays(&seeded, "", &mut found);
            of_form.push((format!("{stem} (filled)"), seeded));
        }
        for (pointer, len) in found {
            let most: &mut usize = held.entry(format!("{code} {pointer}")).or_default();
            *most = len.max(*most);
        }
        of_form.push((stem, draft));
    }
    let empty: Vec<&String> = held
        .iter()
        .filter(|(name, most)| **most == 0 && !NOT_ROWS.iter().any(|note| name.ends_with(note)))
        .map(|(name, _)| name)
        .collect();
    assert!(empty.is_empty(), "no return fills {empty:?}: seed them");
    let forms: Vec<_> = forms.into_iter().collect();
    // The forms share out over a few threads; each has its own database.
    let next = std::sync::atomic::AtomicUsize::new(0);
    let found = std::sync::Mutex::new(Found::default());
    std::thread::scope(|scope| {
        for _ in 0..2 {
            scope.spawn(|| {
                while let Some((code, samples)) =
                    forms.get(next.fetch_add(1, std::sync::atomic::Ordering::Relaxed))
                {
                    let of_form = form_found(code, samples);
                    found.lock().unwrap().add(of_form);
                }
            });
        }
    });
    found.into_inner().unwrap()
}

#[test]
fn every_filed_value_of_an_added_row_is_on_the_paper() {
    let found = all_forms();
    let growing: Vec<&str> = found.growing.iter().map(String::as_str).collect();
    println!(
        "{} filed values; {} arrays grow:\n  {}",
        found.values,
        growing.len(),
        growing.join("\n  ")
    );
    assert!(
        found.left_out.is_empty(),
        "{} filed values of added rows are not on the paper:\n  {}",
        found.left_out.len(),
        found.left_out.join("\n  ")
    );
    assert!(growing.len() >= 40, "only {} arrays grow", growing.len());
    // Its return files all ten rows, blank or not; the sheet prints six.
    assert!(
        growing.contains(&"1600WP /schedule"),
        "1600WP does not grow"
    );
}

/// The first field of the page's table that holds `field`, and how many of
/// its rows there are from that field's on.
fn table_from(code: &str, field: &str) -> Option<(String, usize)> {
    let form = schema_entry(code).expect("form schema");
    form["parts"]
        .as_array()?
        .iter()
        .flat_map(|part| part["items"].as_array().into_iter().flatten())
        .filter_map(|item| item["keys"].as_array())
        .find_map(|rows| {
            let holds = |row: &Value| {
                row.as_array()
                    .is_some_and(|row| row.contains(&json!(field)))
            };
            let at = rows.iter().position(holds)?;
            Some((rows[0][0].as_str()?.to_string(), rows.len() - at))
        })
}

/// Every box of an added row leads to its field of the page, or its note says
/// what it holds: hovering it in the form guide never shows nothing. Left out,
/// and named in the output, are the rows past the last one the page's table
/// holds: a return with more has them on its paper, and the page no field.
#[test]
fn every_box_of_an_added_row_leads_somewhere() {
    let boxes = &all_forms().boxes;
    let mut nowhere = Vec::new();
    let mut past: BTreeMap<(&str, String), usize> = BTreeMap::new();
    for ((code, id), rows) in boxes {
        let first = rows.get(&1).and_then(|led| led.as_deref().ok());
        let table = first.and_then(|field| table_from(code, field));
        for (row, led) in rows {
            match (led, &table) {
                (Ok(_), _) => {}
                (Err(_), Some((table, held))) if row > held => {
                    past.insert((code, table.clone()), *held);
                }
                (Err(key), _) => nowhere.push(format!("{code} {id}, added row {row}: {key}")),
            }
        }
    }
    let forms: BTreeSet<&str> = boxes.keys().map(|(code, _)| code.as_str()).collect();
    println!("{} boxes on {} forms", boxes.len(), forms.len());
    for ((code, table), held) in &past {
        println!("left out: {code}, table of {table}: rows past the {held} added ones it holds");
    }
    assert!(
        nowhere.is_empty(),
        "{} boxes of added rows lead nowhere:\n  {}",
        nowhere.len(),
        nowhere.join("\n  ")
    );
    assert!(forms.len() >= 20, "added rows on {} forms", forms.len());
}
