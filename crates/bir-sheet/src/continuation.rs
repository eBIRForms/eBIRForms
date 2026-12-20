//! Overflow detection and plain continuation sheet production.
//!
//! Ported from the HTML print engine's continuation logic. Detection and
//! pagination keep the same row/page decisions; rendering produces geometric
//! `FlowStrip` data instead of markup.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use serde::Serialize;
use serde_json::Value;

use crate::derived::DerivedJoinOp;
use crate::model::{
    CellData, FilledCell, FilledSheet, FilledTextRun, FlowPlacement, FlowStrip, FlowStripKind,
    IDENTITY_MATRIX, RectRule, RuleData, SheetData, TextAlign, TextAnchor, TextData,
};
use crate::ops::{PAPER_HEIGHT_PT, PAPER_WIDTH_PT, page_fit_transform, writer_visible_clip_rect};

const MAX_ROWS_PER_PAGE: usize = 20;

/// One column in an overflowing schedule table.
#[derive(Clone, PartialEq, Eq, Serialize)]
pub struct OverflowColumn {
    pub heading: String,
    pub is_amount: bool,
    pub subtotal: Option<String>,
}

/// One overflowing schedule row with its continuing 1-based row number and
/// cell values in official column order.
#[derive(Clone, PartialEq, Eq, Serialize)]
pub struct OverflowRow {
    pub row_number: usize,
    pub values: Vec<String>,
    /// The writer key of each value, in the same order: the upload control
    /// the row's cell holds.
    pub keys: Vec<String>,
}

/// All overflowing rows of a single schedule.
#[derive(Clone, PartialEq, Eq, Serialize)]
pub struct OverflowSchedule {
    pub heading: String,
    pub printed_capacity: usize,
    pub columns: Vec<OverflowColumn>,
    pub rows: Vec<OverflowRow>,
    pub has_total: bool,
}

impl OverflowSchedule {
    /// Human-readable warning line for print preview banners.
    pub fn warning_line(&self) -> String {
        let count = self.rows.len();
        if count == 1 {
            format!("{}: 1 row is on an additional sheet", self.heading)
        } else {
            format!("{}: {count} rows are on an additional sheet", self.heading)
        }
    }
}

/// How the fill altered a value that did not fit its printed box as-is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum TruncationKind {
    /// The whole value printed, at a smaller size than its box's default.
    Shrunk,
    /// The whole value printed over more than one line.
    Wrapped,
    /// The rendered text was shortened, normally with an ellipsis.
    Truncated,
}

/// The writer's legibility threshold: a whole value shrunk below this size is
/// repeated on the additional sheet.
pub(crate) const LEGIBLE_MIN_PT: f64 = 5.0;

/// One writer value the fill had to shrink, wrap or truncate. `original_text`
/// is the full print value known at the fit decision; `rendered_text` is the
/// logical text that reached the official sheet. The additional sheet lists
/// only the entries today's HTML writer lists, through
/// [`TruncatedEntry::prints_on_additional_sheet`].
#[derive(Clone, PartialEq, Serialize)]
pub struct TruncatedEntry {
    pub writer_key: String,
    pub page_number: usize,
    pub label: String,
    pub original_text: String,
    pub rendered_text: String,
    pub kind: TruncationKind,
    pub font_size_pt: f64,
}

impl TruncatedEntry {
    /// Whether today's HTML writer carries this entry onto the additional
    /// sheet: truncated text, plus whole shrunk amounts and identifiers below
    /// the writer's legibility threshold. Merely wrapped or slightly shrunk
    /// text stays only on the official sheet, exactly as the HTML print does.
    pub fn prints_on_additional_sheet(&self) -> bool {
        matches!(self.kind, TruncationKind::Truncated)
            || (matches!(self.kind, TruncationKind::Shrunk) && self.font_size_pt < LEGIBLE_MIN_PT)
    }
}

/// Structured overflow report for one filled return.
#[derive(Clone, Default, PartialEq, Eq, Serialize)]
pub struct OverflowReport {
    pub schedules: Vec<OverflowSchedule>,
}

impl OverflowReport {
    pub fn is_empty(&self) -> bool {
        self.schedules.is_empty()
    }

    pub fn total_overflow_rows(&self) -> usize {
        self.schedules.iter().map(|s| s.rows.len()).sum()
    }

    /// One warning line per overflowing schedule, e.g.
    /// `"Schedule A: 8 rows are on an additional sheet"`.
    pub fn warning_lines(&self) -> Vec<String> {
        self.schedules
            .iter()
            .map(OverflowSchedule::warning_line)
            .collect()
    }

    /// Combined single-string warning summary, or `None` when nothing overflows.
    pub fn summary(&self) -> Option<String> {
        if self.schedules.is_empty() {
            None
        } else {
            Some(self.warning_lines().join("; "))
        }
    }
}

impl fmt::Debug for OverflowColumn {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("OverflowColumn")
            .field("heading", &self.heading)
            .field("is_amount", &self.is_amount)
            .field(
                "subtotal",
                &self
                    .subtotal
                    .as_deref()
                    .map(crate::model::RedactedText)
                    .map(|redacted| format!("{redacted:?}")),
            )
            .finish()
    }
}

impl fmt::Debug for OverflowRow {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("OverflowRow")
            .field("row_number", &self.row_number)
            .field("values_len", &self.values.len())
            .field("keys", &self.keys)
            .finish()
    }
}

impl fmt::Debug for OverflowSchedule {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("OverflowSchedule")
            .field("heading", &crate::model::RedactedText(&self.heading))
            .field("printed_capacity", &self.printed_capacity)
            .field("columns_len", &self.columns.len())
            .field("rows_len", &self.rows.len())
            .field("has_total", &self.has_total)
            .finish()
    }
}

impl fmt::Debug for TruncatedEntry {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("TruncatedEntry")
            .field("writer_key", &self.writer_key)
            .field("page_number", &self.page_number)
            .field("label", &crate::model::RedactedText(&self.label))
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

impl fmt::Debug for OverflowReport {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("OverflowReport")
            .field("schedules_len", &self.schedules.len())
            .finish()
    }
}

#[derive(Debug, Clone)]
pub(crate) struct ColumnSpec {
    pub(crate) stem: String,
    pub(crate) heading: String,
    pub(crate) is_amount: bool,
    pub(crate) start_idx: usize,
    pub(crate) end_idx: usize,
}

#[derive(Debug, Clone)]
pub(crate) struct ScheduleSpec {
    pub(crate) heading: String,
    pub(crate) columns: Vec<ColumnSpec>,
    pub(crate) has_total: bool,
}

// Detection builds on the writer-key inventory and also inspects `not_joined`
// keys whose writer-key stem belongs to a repeating schedule past its printed
// row capacity (such as 2000-OT Schedule 1.A rows 6–15 or 1600WP Schedule 1.1
// rows 7–10, which `writer-cells.json` records as `not_joined` overflow rows).
fn joined_writer_keys(data: &SheetData) -> BTreeSet<&str> {
    data.writer_cells
        .joins
        .iter()
        .map(|join| join.writer_key.as_str())
        .chain(
            data.writer_cells
                .money_joins
                .iter()
                .map(|join| join.writer_key.as_str()),
        )
        .chain(
            data.writer_cells
                .peso_joins
                .iter()
                .map(|join| join.writer_key.as_str()),
        )
        .chain(
            data.writer_cells
                .date_joins
                .iter()
                .map(|join| join.writer_key.as_str()),
        )
        .chain(
            data.writer_cells
                .xbox_joins
                .iter()
                .map(|join| join.writer_key.as_str()),
        )
        .chain(
            data.writer_cells
                .derived_joins
                .iter()
                .map(|join| join.writer_key.as_str()),
        )
        .collect()
}

fn date_part(text: &str) -> Option<&str> {
    let text = text.trim();
    (!text.is_empty() && text.chars().all(|c| c.is_ascii_digit()) && text.chars().any(|c| c != '0'))
        .then_some(text)
}

fn two_slots(text: &str, year: bool) -> Option<String> {
    let digits = date_part(text)?;
    match (year, digits.len()) {
        (true, n) if n >= 2 => Some(digits[n - 2..].to_string()),
        (false, 1 | 2) => Some(format!("{digits:0>2}")),
        _ => None,
    }
}

fn donor_estate_unchosen(data: &SheetData, key: &str, value: &str) -> bool {
    let value = value.trim();
    data.writer_cells.derived_joins.iter().any(|join| {
        matches!(&join.op, DerivedJoinOp::ShortDate { month, day, year }
            if [month, day, year].iter().any(|source| source.as_str() == key))
    }) && !value.is_empty()
        && value.chars().all(|c| c == '0')
}

fn donor_estate_prints(data: &SheetData, key: &str, value: &str) -> Option<bool> {
    data.writer_cells
        .derived_joins
        .iter()
        .find_map(|join| match &join.op {
            DerivedJoinOp::ShortDate { month, day, year } if key == month || key == day => {
                Some(two_slots(value, false).is_some())
            }
            DerivedJoinOp::ShortDate { year, .. } if key == year => {
                Some(two_slots(value, true).is_some())
            }
            op => op.sources().contains(&key).then_some(true),
        })
}

/// Writer keys with values but no printed box on the fixed official sheet.
/// `not_joined` rows are evidence, not print joins; donor/estate derived
/// operations print their sources through the committed derived operations.
fn unprinted_writer_keys(data: &SheetData, fields: &BTreeMap<String, String>) -> BTreeSet<String> {
    let joined = joined_writer_keys(data);
    let documented: BTreeSet<&str> = data
        .writer_cells
        .not_joined
        .iter()
        .flat_map(|row| row.writer_keys.iter().map(String::as_str))
        .collect();
    fields
        .iter()
        .filter(|(key, value)| {
            !value.trim().is_empty()
                && !joined.contains(key.as_str())
                && !documented.contains(key.as_str())
                && !donor_estate_unchosen(data, key, value)
                && donor_estate_prints(data, key, value) != Some(true)
        })
        .map(|(key, _)| key.clone())
        .collect()
}

pub fn detect_overflow(
    data: &SheetData,
    fields: &BTreeMap<String, String>,
) -> Result<OverflowReport, String> {
    let slug = data.slug.as_str();
    let parsed: Value = serde_json::to_value(&data.writer_cells)
        .map_err(|e| format!("failed to encode writer cells for {slug}: {e}"))?;

    // Collect every non-empty key that is NOT printed on the frozen sheet:
    // 1) keys returned by frozen_html::unprinted_keys (completely unmapped)
    // 2) keys listed in writer-cells.json `not_joined` (many forms document
    //    their overflow schedule rows there so the coverage gate passes).
    let mut unprinted: BTreeSet<String> = unprinted_writer_keys(data, fields);
    let not_joined = collect_not_joined_keys(&parsed);
    for (key, value) in fields {
        if !value.trim().is_empty() && not_joined.contains(key.as_str()) {
            unprinted.insert(key.clone());
        }
    }

    if unprinted.is_empty() {
        return Ok(OverflowReport::default());
    }

    let specs = discover_schedules(&parsed);
    let mut schedules = Vec::new();

    for spec in specs {
        let mut overflow_indices: BTreeSet<usize> = BTreeSet::new();
        for col in &spec.columns {
            for key in &unprinted {
                if let Some(idx) = match_stem_index(key, &col.stem)
                    && idx > col.end_idx
                {
                    overflow_indices.insert(idx);
                }
            }
        }
        if overflow_indices.is_empty() {
            continue;
        }

        let printed_capacity = spec
            .columns
            .iter()
            .map(|c| c.end_idx.saturating_sub(c.start_idx) + 1)
            .max()
            .unwrap_or(0);
        let base_idx = spec.columns.iter().map(|c| c.start_idx).min().unwrap_or(0);

        let mut rows = Vec::new();
        let mut col_sums: Vec<f64> = vec![0.0; spec.columns.len()];
        let mut col_has_numeric: Vec<bool> = vec![false; spec.columns.len()];

        for idx in overflow_indices {
            let mut values = Vec::with_capacity(spec.columns.len());
            let mut keys = Vec::with_capacity(spec.columns.len());
            let mut has_meaningful_value = false;
            for col in &spec.columns {
                let key = format!("{}{}", col.stem, idx);
                let val = fields
                    .get(&key)
                    .map(|s| s.trim().to_string())
                    .unwrap_or_default();
                if is_meaningful_cell(&val) {
                    has_meaningful_value = true;
                }
                values.push(val);
                keys.push(key);
            }
            if !has_meaningful_value {
                continue;
            }
            for (ci, (col, val)) in spec.columns.iter().zip(values.iter()).enumerate() {
                if col.is_amount
                    && let Some(num) = parse_amount(val)
                {
                    col_sums[ci] += num;
                    col_has_numeric[ci] = true;
                }
            }
            let row_number = idx.saturating_sub(base_idx) + 1;
            rows.push(OverflowRow {
                row_number,
                values,
                keys,
            });
        }

        if rows.is_empty() {
            continue;
        }

        let columns = spec
            .columns
            .iter()
            .enumerate()
            .map(|(ci, col)| {
                let subtotal = if spec.has_total && col.is_amount && col_has_numeric[ci] {
                    Some(format_amount(col_sums[ci], slug))
                } else {
                    None
                };
                OverflowColumn {
                    heading: col.heading.clone(),
                    is_amount: col.is_amount,
                    subtotal,
                }
            })
            .collect();

        schedules.push(OverflowSchedule {
            heading: spec.heading,
            printed_capacity,
            columns,
            rows,
            has_total: spec.has_total,
        });
    }

    // Also detect popup/modal overflow rows whose writer keys use a separate
    // popup naming scheme from the printed rows (1700, 1701A, 1702EX, 1702MX,
    // 1702RT, 1707, 1707A).
    let popups = detect_popup_overflow(slug, fields, &unprinted);
    // 2200M's discovered schedule joins the page's two groups into one table
    // too wide for the cells' inner pad; its registry entries print the
    // groups apart. Once either group has extra rows, the joined table goes,
    // so no column prints twice.
    if slug == "2200m-2018" && !popups.is_empty() {
        schedules.retain(|s| !s.heading.eq_ignore_ascii_case("Schedule 1"));
    }
    for popup_sched in popups {
        if let Some(existing) = schedules
            .iter_mut()
            .find(|s| s.heading.eq_ignore_ascii_case(&popup_sched.heading))
        {
            // 1601C writer-cell discovery misses the columns whose cells use
            // specialized split-date joins, and 2200P's and 2200S's Others rows
            // are discovered from their one captioned column only, so their
            // explicit runtime-row shapes are fuller. Other registry entries
            // keep their long-standing discovered shapes; replacing those
            // changes established continuation formatting.
            let replaces = matches!(slug, "1601c-2018" | "2200p-2020" | "2200s-2018")
                && popup_sched.columns.len() > existing.columns.len();
            if replaces {
                *existing = popup_sched;
            }
        } else {
            schedules.push(popup_sched);
        }
    }

    Ok(OverflowReport { schedules })
}

/// The entries of one sheet, where two would read the same each naming the
/// row of its box.
fn with_rows_named(
    entries: Vec<&TruncatedEntry>,
    sheet_keys: &BTreeSet<&str>,
) -> Vec<TruncatedEntry> {
    let keyed: Vec<(&str, Option<&str>)> = entries
        .iter()
        .map(|entry| (entry.label.as_str(), Some(entry.writer_key.as_str())))
        .collect();
    let labels = row_named_labels(&keyed, sheet_keys);
    entries
        .into_iter()
        .zip(labels)
        .map(|(entry, label)| TruncatedEntry {
            label,
            ..entry.clone()
        })
        .collect()
}
/// The row number a writer key ends in ("frm2200P:txtSched1UnitOfMeasure26"
/// → "26"), if it ends in one.
fn key_row(key: &str) -> Option<&str> {
    let stem = key.trim_end_matches(|c: char| c.is_ascii_digit());
    let row = &key[stem.len()..];
    (!row.is_empty()).then_some(row)
}

/// A label that names the row of its box: "Others, Unit of Measure column"
/// on row 26 reads "Others row 26, Unit of Measure column".
fn row_named(label: &str, row: &str) -> String {
    match label.split_once(", ") {
        Some((head, tail)) => format!("{head} row {row}, {tail}"),
        None => format!("{label}, row {row}"),
    }
}

/// The row of the sheet a writer key prints on: the number it ends in, one
/// more where the sheet numbers that key from 0 (prints its stem with "0").
fn sheet_row(key: &str, sheet_keys: &BTreeSet<&str>) -> Option<usize> {
    let digits = key_row(key)?;
    let stem = &key[..key.len() - digits.len()];
    let first = usize::from(sheet_keys.contains(format!("{stem}0").as_str()));
    Some(digits.parse::<usize>().ok()? + first)
}

/// The labels of one sheet's entries, given with the writer key each prints.
/// Where two or more share a label and their keys end in distinct row
/// numbers, each names its row. A key's rows count from 1 when the sheet
/// (`sheet_keys`, the writer keys it prints) numbers that key from 0.
fn row_named_labels(entries: &[(&str, Option<&str>)], sheet_keys: &BTreeSet<&str>) -> Vec<String> {
    let mut labels: Vec<String> = entries.iter().map(|(label, _)| label.to_string()).collect();
    let mut groups: BTreeMap<&str, Vec<usize>> = BTreeMap::new();
    for (index, (label, _)) in entries.iter().enumerate() {
        groups.entry(label).or_default().push(index);
    }
    for (label, members) in groups {
        if members.len() < 2 || label_row(label).is_some() {
            continue;
        }
        let Some(rows) = members
            .iter()
            .map(|&index| sheet_row(entries[index].1?, sheet_keys))
            .collect::<Option<Vec<usize>>>()
        else {
            continue;
        };
        if rows.iter().collect::<BTreeSet<_>>().len() != rows.len() {
            continue;
        }
        for (&index, row) in members.iter().zip(rows) {
            labels[index] = row_named(label, &row.to_string());
        }
    }
    labels
}

/// The row an entry's label names ("Schedule 1 continuation, row 9, ..." →
/// "9"), if it names one.
fn label_row(label: &str) -> Option<&str> {
    let mut words = label
        .split(|c: char| c.is_whitespace() || c == ',')
        .filter(|word| !word.is_empty());
    while let Some(word) = words.next() {
        if word.eq_ignore_ascii_case("row") {
            return words
                .next()
                .filter(|number| number.chars().all(|c| c.is_ascii_digit()));
        }
    }
    None
}

/// The box whose value a form copies into `key`: 2200M prints each row's
/// description again beside its (G) to (L) columns.
fn copied_from(key: &str) -> Option<String> {
    key.strip_prefix("frm2200M:txtSched1_descriptionCont")
        .map(|row| format!("frm2200M:txtSched1_description{row}"))
}

/// The field a box prints: the one the form copies it from, if any.
fn source_key(key: &str) -> String {
    copied_from(key).unwrap_or_else(|| key.to_string())
}

/// Whether two entries name one shortened value: the same full text on the
/// same page from one field, printed in its own box or in a box the form
/// copies it into (2200M's continuation description).
fn same_shortened_value(a: &TruncatedEntry, b: &TruncatedEntry) -> bool {
    a.page_number == b.page_number
        && a.original_text == b.original_text
        && source_key(&a.writer_key) == source_key(&b.writer_key)
}

/// The entries an extra sheet lists: those printed whole on it, each
/// shortened value once.
fn listed_once(entries: &[TruncatedEntry]) -> Vec<&TruncatedEntry> {
    let mut listed: Vec<&TruncatedEntry> = Vec::new();
    for entry in entries
        .iter()
        .filter(|entry| entry.prints_on_additional_sheet())
    {
        if !listed.iter().any(|kept| same_shortened_value(kept, entry)) {
            listed.push(entry);
        }
    }
    listed
}

/// One planned plain continuation page in a coherent additional-sheet sequence.
struct PlainPagePlan<'a> {
    schedule_chunks: Vec<ScheduleChunk<'a>>,
    truncated_entries: Vec<TruncatedEntry>,
    truncated_is_continuation: bool,
}

// Width budget of a continuation page's content column: the 612 pt folio page
// minus 28 pt of padding on each side.
const CONTINUATION_CONTENT_WIDTH_PT: f64 = 556.0;
pub(crate) const ROW_NUMBER_COLUMN_PT: f64 = 22.0;
const SUBTOTAL_HORIZONTAL_PADDING_PT: f64 = 8.0;
// An amount column of a wide continuation table fits "999,999,999.99" at the
// 7.5 pt print floor (#576) with room to spare: in Arimo that string is about
// 44 pt of figures (eleven digits at 0.556 em plus two commas and a period at
// 0.278 em), plus cell padding and borders.
const WIDE_AMOUNT_COLUMN_PT: f64 = 57.0;
// The wide table prints at the 7.5 pt floor for filled values (#576).
const WIDE_TABLE_FONT_PT: f64 = 7.5;
// A measured text column is its content width plus this much for the cell's
// padding and borders.
const WIDE_CELL_PADDING_PT: f64 = 4.75;

const CONTINUATION_PAGE_VERTICAL_PADDING_PT: f64 = 48.0;
const CONTINUATION_HEADER_HEIGHT_PT: f64 = 86.0;
const CONTINUATION_BOTTOM_SAFETY_PT: f64 = 24.0;
const TRUNCATED_ENTRY_FONT_PT: f64 = 8.6;
const TRUNCATED_FULL_ENTRY_COLUMN_PT: f64 = 322.48;
const TRUNCATED_PAGE_COLUMN_PT: f64 = 55.6;
const TRUNCATED_LABEL_COLUMN_PT: f64 = 177.92;
const TRUNCATED_LABEL_WEIGHT: u16 = 600;
const TRUNCATED_CELL_HORIZONTAL_PADDING_PT: f64 = 8.0;

/// The width of one character in Arimo, in em. Arimo is metrically compatible
/// with Arial: digits and most lowercase letters are 0.556 em, capitals run
/// from 0.278 (I) to 0.944 (W), punctuation is narrow. Anything outside this
/// table measures as half an em, close enough for column sizing — the
/// declared widths are rounded up afterwards.
fn arimo_em_width(c: char) -> f64 {
    match c {
        '0'..='9' => 0.556,
        'a' | 'b' | 'd' | 'e' | 'g' | 'h' | 'n' | 'o' | 'p' | 'q' | 'u' => 0.556,
        'c' | 'k' | 's' | 'v' | 'x' | 'y' | 'z' => 0.5,
        'f' | 't' | '.' | ',' | ' ' | '!' | ':' | ';' => 0.277832,
        'i' | 'j' | 'l' => 0.222168,
        '\'' => 0.190918,
        '|' => 0.259766,
        'r' => 0.333,
        'm' => 0.833,
        'w' => 0.722,
        '(' | ')' => 0.333008,
        '[' | ']' => 0.277832,
        '{' | '}' => 0.333984,
        '-' => 0.333008,
        '_' => 0.556152,
        '/' | '\\' => 0.278,
        'A' | 'E' | 'K' | 'S' | 'V' | 'X' | 'Y' => 0.667,
        'B' => 0.722,
        'C' | 'D' | 'H' | 'N' | 'R' | 'U' => 0.722,
        'F' | 'T' | 'Z' => 0.611,
        'G' | 'O' | 'Q' => 0.778,
        'I' => 0.278,
        'J' => 0.5,
        'L' => 0.556,
        'M' => 0.833,
        'P' => 0.667,
        'W' => 0.944,
        '#' | '?' | '$' => 0.556152,
        '%' => 0.88916,
        '@' => 1.015137,
        '&' => 0.666992,
        '*' => 0.38916,
        '+' | '=' | '<' | '>' | '~' => 0.583984,
        '"' => 0.35498,
        '^' => 0.469238,
        '`' => 0.333008,
        '\u{00a0}' => 0.277832,
        '\u{2013}' => 0.556152,
        '\u{2014}' => 1.0,
        '\u{2018}' | '\u{2019}' => 0.222168,
        '\u{201c}' | '\u{201d}' => 0.333008,
        '\u{2022}' => 0.350098,
        _ => 0.5,
    }
}

/// Width of one character in bold Arimo, in em. Static bold Arimo is not
/// width-compatible with regular Arimo: most lowercase letters and a few
/// capitals are wider. Continuation column sizing must use these widths for
/// bold headers and subtotal rows because that is what the browser's automatic
/// table layout measures.
fn arimo_bold_em_width(c: char) -> f64 {
    match c {
        '0'..='9' => 0.556,
        'a' => 0.556,
        'b' | 'd' | 'g' | 'h' | 'n' | 'o' | 'p' | 'q' | 'u' => 0.611,
        'c' | 'e' | 'k' | 's' | 'v' | 'x' | 'y' | 'z' => 0.556,
        'f' | 't' => 0.333,
        '.' | ',' | ' ' | '!' | ';' => 0.278,
        ':' => 0.333,
        'i' | 'j' | 'l' => 0.278,
        '\'' => 0.238,
        '|' => 0.26,
        'r' => 0.389,
        'm' => 0.889,
        'w' => 0.778,
        '(' | ')' => 0.333,
        '[' | ']' => 0.278,
        '{' | '}' => 0.334,
        '-' => 0.333,
        '_' => 0.556,
        '/' | '\\' => 0.278,
        'A' | 'B' | 'C' | 'D' | 'H' | 'K' | 'N' | 'R' | 'U' => 0.722,
        'E' | 'S' | 'V' | 'X' | 'Y' => 0.667,
        'F' | 'L' | 'T' | 'Z' => 0.611,
        'G' | 'O' | 'Q' => 0.778,
        'I' => 0.278,
        'J' => 0.5,
        'M' => 0.833,
        'P' => 0.667,
        'W' => 0.944,
        '#' | '?' | '$' => 0.556,
        '%' => 0.889,
        '@' => 1.015,
        '&' => 0.667,
        '*' => 0.389,
        '+' | '=' | '<' | '>' | '~' => 0.584,
        '"' => 0.355,
        '^' => 0.469,
        '`' => 0.333,
        '\u{00a0}' => 0.278,
        '\u{2013}' => 0.556,
        '\u{2014}' => 1.0,
        '\u{2018}' | '\u{2019}' => 0.222,
        '\u{201c}' | '\u{201d}' => 0.333,
        '\u{2022}' => 0.35,
        _ => 0.5,
    }
}

/// The width of `text` in Arimo at `font_size` points, summed over the
/// per-character advances. Bold text uses the static bold face's advances;
/// they differ from regular even when the painter instances a variable font.
fn arimo_width_pt_weight(text: &str, font_size: f64, weight: u16) -> f64 {
    let width = if weight >= 600 {
        arimo_bold_em_width
    } else {
        arimo_em_width
    };
    text.chars().map(width).sum::<f64>() * font_size
}

/// The width of regular `text` in Arimo at `font_size` points, summed over the
/// per-character advances.
/// Measure regular Arimo advance width in points, excluding letter spacing.
pub fn arimo_width_pt(text: &str, font_size: f64) -> f64 {
    arimo_width_pt_weight(text, font_size, 400)
}

fn round_up_tenth(width: f64) -> f64 {
    (width * 10.0).ceil() / 10.0
}

fn numeric_valued_text(text: &str) -> bool {
    !text.trim().is_empty() && parse_amount(text).is_some()
}

/// The least width a wide-table column may keep: every numeric-valued cell
/// stays whole at its widest value, while ordinary text may wrap at word
/// boundaries but does not split its widest word merely to fit the page.
fn wide_column_numeric_floor(sched: &OverflowSchedule, index: usize) -> f64 {
    let column = &sched.columns[index];
    if column.is_amount {
        return WIDE_AMOUNT_COLUMN_PT;
    }
    let mut numeric_widest = 0.0f64;
    for row in &sched.rows {
        if let Some(value) = row.values.get(index)
            && numeric_valued_text(value)
        {
            numeric_widest = numeric_widest.max(arimo_width_pt(value, WIDE_TABLE_FONT_PT));
        }
    }
    if numeric_widest > 0.0 {
        numeric_widest + WIDE_CELL_PADDING_PT
    } else {
        1.0
    }
}

fn wide_column_floor(sched: &OverflowSchedule, index: usize) -> f64 {
    let column = &sched.columns[index];
    if column.is_amount {
        return WIDE_AMOUNT_COLUMN_PT;
    }
    let mut word_widest = 0.0f64;
    for word in column.heading.split_whitespace() {
        word_widest = word_widest.max(arimo_width_pt(word, WIDE_TABLE_FONT_PT));
    }
    for row in &sched.rows {
        let Some(value) = row.values.get(index) else {
            continue;
        };
        if !numeric_valued_text(value) {
            for word in value.split_whitespace() {
                word_widest = word_widest.max(arimo_width_pt(word, WIDE_TABLE_FONT_PT));
            }
        }
    }
    (word_widest + WIDE_CELL_PADDING_PT).max(wide_column_numeric_floor(sched, index))
}

/// The side on which a box of the form's page prints its entry: the side of
/// its one plain value, or the end from which its comb is written. `None`
/// for an empty box and for a comb filled from end to end.
fn printed_side(cell: &FilledCell) -> Option<TextAlign> {
    let written: Vec<&FilledTextRun> = cell
        .runs
        .iter()
        .filter(|run| !run.text.text.trim().is_empty())
        .collect();
    if let [run] = written.as_slice()
        && run.slot_index.is_none()
    {
        return Some(match run.text.align {
            TextAlign::Justify => TextAlign::Left,
            side => side,
        });
    }
    let slots = written.iter().filter_map(|run| run.slot_index);
    let (first, last) = (slots.clone().min()?, slots.max()?);
    let at_start = first == 0;
    let at_end = last as usize + 1 == cell.cell.comb_slots.len();
    match (at_start, at_end) {
        (true, false) => Some(TextAlign::Left),
        (false, true) => Some(TextAlign::Right),
        _ => None,
    }
}

/// A column of a schedule on the form's page: its heading and its side; no
/// side where the page prints no entry in the column, or prints its entries
/// on more than one side.
type PageColumn = (String, Option<TextAlign>);

/// The side on which each column of a schedule stands on the form's own
/// page, read from the rows the page prints. An extra sheet continues every
/// column on that side.
#[derive(Debug, Default)]
pub(crate) struct PageColumnSides {
    /// A schedule's heading with its columns in order.
    schedules: Vec<(String, Vec<PageColumn>)>,
}

impl PageColumnSides {
    pub(crate) fn read(data: &SheetData, pages: &FilledSheet) -> Self {
        let Ok(parsed) = serde_json::to_value(&data.writer_cells) else {
            return Self::default();
        };
        let mut printed: BTreeMap<&str, TextAlign> = BTreeMap::new();
        for cell in pages
            .papers
            .iter()
            .flat_map(|paper| &paper.pages)
            .flat_map(|page| &page.cells)
        {
            if let Some(side) = printed_side(cell) {
                printed.insert(cell.cell.writer_key.as_str(), side);
            }
        }
        // A runtime-row schedule reads its columns from its own key template
        // on the rows the page prints (2200P's rows 26 and 27); it comes first,
        // so its fuller columns stand for a schedule discovered under the
        // same heading.
        let popups = POPUP_SCHEDULES
            .iter()
            .filter(|def| def.slug == data.slug)
            .map(|def| {
                let columns = def
                    .columns
                    .iter()
                    .map(|column| {
                        let mut sides = (0..=def.printed_capacity).filter_map(|n| {
                            printed
                                .get(column.key_template.replace("{n}", &n.to_string()).as_str())
                                .copied()
                        });
                        let side = sides
                            .next()
                            .filter(|side| sides.all(|other| other == *side));
                        (column.heading.to_string(), side)
                    })
                    .collect();
                (def.heading.to_string(), columns)
            })
            .collect::<Vec<_>>();
        let schedules = popups
            .into_iter()
            .chain(discover_schedules(&parsed).into_iter().map(|spec| {
                let columns = spec
                    .columns
                    .iter()
                    .map(|column| {
                        let mut sides = (column.start_idx..=column.end_idx).filter_map(|row| {
                            printed
                                .get(format!("{}{row}", column.stem).as_str())
                                .copied()
                        });
                        let side = sides
                            .next()
                            .filter(|side| sides.all(|other| other == *side));
                        (column.heading.clone(), side)
                    })
                    .collect();
                (spec.heading, columns)
            }))
            .collect();
        Self { schedules }
    }

    /// The side of column `index` of `sched` on the form's page: the column
    /// of the page's schedule with the same heading, at the same place or,
    /// where the extra sheet lists other columns, the only one so headed.
    /// Where several of the page's schedules share the heading, the first
    /// that gives the column a side does (a runtime-row schedule whose keys
    /// the page never prints gives none).
    fn of(&self, sched: &OverflowSchedule, index: usize) -> Option<TextAlign> {
        let heading = sched.columns[index].heading.as_str();
        self.schedules
            .iter()
            .filter(|(schedule, _)| schedule.eq_ignore_ascii_case(&sched.heading))
            .find_map(|(_, columns)| side_in(columns, index, heading))
    }
}

/// The side of the column headed `heading` among `columns`: the one at
/// `index` when it is so headed, else the only one so headed.
fn side_in(columns: &[PageColumn], index: usize, heading: &str) -> Option<TextAlign> {
    let same = |(column, _): &&PageColumn| column.eq_ignore_ascii_case(heading);
    if let Some(column) = columns.get(index).filter(same) {
        return column.1;
    }
    let mut headed = columns.iter().filter(same);
    let column = headed.next()?;
    headed.next().is_none().then_some(column.1).flatten()
}

/// The side of a column of an extra sheet, heading included. An amount column
/// prints on the right. Any other column stands on the side on which the
/// form's own page prints it. Where the page prints no entry in it to read
/// the side from, a column whose every entry is a figure with centavos or a
/// typed quantity (a number of shares, an area) prints on the right, so one
/// row's figures all sit on the same side, and any other column on the left.
fn column_side(sched: &OverflowSchedule, index: usize, page: &PageColumnSides) -> TextAlign {
    if sched.columns[index].is_amount {
        return TextAlign::Right;
    }
    if let Some(side) = page.of(sched, index) {
        return side;
    }
    let entries: Vec<(&str, &str)> = sched
        .rows
        .iter()
        .filter_map(|row| {
            let key = row.keys.get(index).map_or("", String::as_str);
            Some((key, row.values.get(index)?.trim()))
        })
        .filter(|(_, value)| !value.is_empty())
        .collect();
    let figures = !entries.is_empty()
        && (entries
            .iter()
            .all(|(_, value)| crate::fill::is_formatted_money_amount(value))
            || entries.iter().all(|(key, value)| {
                crate::fill::is_quantity_typed_key(key)
                    && crate::fill::is_formatted_numeric_quantity(value)
            }));
    if figures {
        TextAlign::Right
    } else {
        TextAlign::Left
    }
}

fn free_text_column(column: &OverflowColumn) -> bool {
    let heading = column.heading.to_lowercase();
    heading.contains("place of removal") || heading.contains("description")
}

/// Column widths of a wide table. Amount columns are fixed at the width that
/// fits "999,999,999.99"; each text column is as wide as its widest value
/// across the schedule's rows — words of the header label included, since a
/// value or token narrower than the column breaks mid-token at this size —
/// measured with the Arimo advances at the 7.5 pt floor plus the cell padding.
/// What is left of the content width goes to the free-text columns (Place of
/// Removal and the Description columns), whose values vary most. Every
/// declared width is a multiple of 0.1 pt rounded up. Widths are trimmed
/// toward the 534 pt the row-number column leaves of the 556 pt content
/// width, but fixed amount columns and measured numeric floors can sum above
/// that budget; like the writer, the table then keeps its intrinsic width
/// instead of failing.
fn wide_column_widths(sched: &OverflowSchedule) -> Vec<f64> {
    let mut widths: Vec<f64> = sched
        .columns
        .iter()
        .enumerate()
        .map(|(index, column)| {
            if column.is_amount {
                return WIDE_AMOUNT_COLUMN_PT;
            }
            let mut widest = 0.0f64;
            for word in column.heading.split_whitespace() {
                widest = widest.max(arimo_width_pt(word, WIDE_TABLE_FONT_PT));
            }
            for row in &sched.rows {
                if let Some(value) = row.values.get(index) {
                    widest = widest.max(arimo_width_pt(value, WIDE_TABLE_FONT_PT));
                }
            }
            widest + WIDE_CELL_PADDING_PT
        })
        .collect();
    for width in widths.iter_mut() {
        *width = round_up_tenth(*width);
    }
    let budget = CONTINUATION_CONTENT_WIDTH_PT - ROW_NUMBER_COLUMN_PT;
    let total: f64 = widths.iter().sum();
    if total > budget {
        trim_widths_to_budget(&mut widths, sched, budget);
        return widths;
    }
    let leftover = budget - total;
    let targets: Vec<usize> = sched
        .columns
        .iter()
        .enumerate()
        .filter(|(_, column)| {
            let heading = column.heading.to_lowercase();
            heading.contains("place of removal") || heading.contains("description")
        })
        .map(|(index, _)| index)
        .collect();
    if !targets.is_empty() {
        // Rounded down, so the rounded-up declared widths never pass 556 pt.
        let share = (leftover / targets.len() as f64 * 10.0).floor() / 10.0;
        if share > 0.0 {
            for index in targets {
                widths[index] += share;
            }
        }
    }
    trim_widths_to_budget(&mut widths, sched, budget);
    widths
}

/// The floor of an amount column no row of `sched` fills: the longest word of
/// its heading. `None` for any other column.
fn empty_amount_floor(sched: &OverflowSchedule, index: usize) -> Option<f64> {
    let column = &sched.columns[index];
    let empty = sched.rows.iter().all(|row| {
        row.values
            .get(index)
            .is_none_or(|value| value.trim().is_empty())
    });
    (column.is_amount && empty).then(|| {
        column
            .heading
            .split_whitespace()
            .map(|word| arimo_width_pt(word, WIDE_TABLE_FONT_PT))
            .fold(0.0, f64::max)
            + WIDE_CELL_PADDING_PT
    })
}

/// Trim the declared widths toward the content budget: take the excess out of
/// the widest shrinkable text column, subject to that pass's floor.
fn trim_widths_to_budget(widths: &mut [f64], sched: &OverflowSchedule, budget: f64) {
    // Description/place columns give up room first, then other text columns.
    // Their preferred floors keep whole words intact. If those floors alone
    // cannot fit the paper, the last pass lets non-numeric text break between
    // characters (the cells already use `overflow-wrap:break-word`); numeric
    // values keep their measured floor in every pass. Widths are rounded up to
    // tenths, so do the trimming in integer tenths as well: rounding a tiny
    // fractional reduction back to the same tenth otherwise leaves the widest
    // candidate unchanged forever.
    let preferred_floors: Vec<f64> = (0..widths.len())
        .map(|index| wide_column_floor(sched, index))
        .collect();
    let minimum_floors: Vec<f64> = (0..widths.len())
        .map(|index| wide_column_numeric_floor(sched, index))
        .collect();
    for (free_text_only, use_minimum_floor) in [(true, false), (false, false), (false, true)] {
        for _ in 0..1000 {
            let total: f64 = widths.iter().sum();
            let excess = total - budget;
            if excess <= 1e-9 {
                return;
            }
            let widest = widths
                .iter()
                .enumerate()
                .filter(|(index, width)| {
                    let column = &sched.columns[*index];
                    if column.is_amount || (free_text_only && !free_text_column(column)) {
                        return false;
                    }
                    let floor = if use_minimum_floor {
                        minimum_floors[*index]
                    } else {
                        preferred_floors[*index]
                    };
                    ceil_tenths(**width) > ceil_tenths(floor)
                })
                .max_by(|(_, a), (_, b)| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal))
                .map(|(index, _)| index);
            let Some(widest) = widest else {
                break;
            };
            let floor = if use_minimum_floor {
                minimum_floors[widest]
            } else {
                preferred_floors[widest]
            };
            let width_units = ceil_tenths(widths[widest]);
            let floor_units = ceil_tenths(floor);
            let excess_units = (excess * 10.0).ceil().max(1.0) as i64;
            widths[widest] = (width_units - excess_units).max(floor_units) as f64 / 10.0;
        }
    }
    // Last, an amount column no row fills gives up its room, down to the
    // longest word of its heading: a table still wider than the paper takes
    // the room from a column with nothing to print.
    for _ in 0..1000 {
        let total: f64 = widths.iter().sum();
        let excess = total - budget;
        if excess <= 1e-9 {
            return;
        }
        let widest = (0..widths.len())
            .filter_map(|index| Some((index, empty_amount_floor(sched, index)?)))
            .filter(|(index, floor)| widths[*index] > round_up_tenth(*floor) + 0.05)
            .max_by(|a, b| widths[a.0].total_cmp(&widths[b.0]));
        let Some((index, floor)) = widest else {
            return;
        };
        widths[index] =
            (((widths[index] - excess) * 10.0).floor() / 10.0).max(round_up_tenth(floor));
    }
}

fn ceil_tenths(width: f64) -> i64 {
    (width * 10.0).ceil() as i64
}

/// Estimate the wrapped line count of one table cell at the continuation font.
fn estimated_wrapped_lines(
    text: &str,
    width: f64,
    font_size: f64,
    horizontal_padding: f64,
    weight: u16,
) -> usize {
    let available = (width - horizontal_padding - 1.0).max(font_size * 0.8);
    let mut lines = 0usize;
    let space_width = arimo_width_pt_weight(" ", font_size, weight);
    for source_line in text.lines() {
        let mut current = 0.0f64;
        let mut line_count = 1usize;
        for word in source_line.split_whitespace() {
            for (piece_index, piece) in word.split_inclusive('-').enumerate() {
                let piece_width = arimo_width_pt_weight(piece, font_size, weight);
                if piece_width > available {
                    let extra = (piece_width / available).ceil() as usize;
                    if current > 0.0 {
                        line_count += extra;
                        current = 0.0;
                    } else {
                        line_count += extra - 1;
                    }
                    continue;
                }
                let leading_space = if piece_index == 0 && current > 0.0 {
                    space_width
                } else {
                    0.0
                };
                let needed = current + leading_space + piece_width;
                if needed > available && current > 0.0 {
                    line_count += 1;
                    current = piece_width;
                } else {
                    current = needed;
                }
            }
        }
        lines += line_count;
    }
    lines.max(1)
}

/// Estimate a `white-space:pre-wrap` cell. Unlike ordinary HTML text, every
/// space keeps its width; a line may break after that whitespace. A word moves
/// whole to the next line when it fits there, and only a run too wide for an
/// empty line is broken inside.
fn pre_wrap_lines(
    text: &str,
    width: f64,
    font_size: f64,
    horizontal_padding: f64,
    weight: u16,
) -> Vec<String> {
    let available = (width - horizontal_padding - 1.0).max(font_size * 0.8);
    let mut lines = Vec::new();
    for source_line in text.lines() {
        let mut current = 0.0f64;
        let mut line = String::new();
        let mut token = String::new();
        let mut token_was_space: Option<bool> = None;
        let mut tokens = Vec::new();
        for ch in source_line.chars() {
            let is_space = ch.is_whitespace();
            if token_was_space.is_some_and(|was| was != is_space) {
                tokens.push((std::mem::take(&mut token), token_was_space.unwrap_or(false)));
            }
            token_was_space = Some(is_space);
            token.push(ch);
        }
        if !token.is_empty() {
            tokens.push((token, token_was_space.unwrap_or(false)));
        }

        for (token, is_space) in tokens {
            if is_space {
                for ch in token.chars() {
                    let ch_width = arimo_width_pt_weight(&ch.to_string(), font_size, weight);
                    if current + ch_width > available && current > 0.0 {
                        lines.push(std::mem::take(&mut line));
                        current = 0.0;
                    }
                    current += ch_width;
                    line.push(ch);
                }
                continue;
            }
            for piece in token.split_inclusive('-') {
                let piece_width = arimo_width_pt_weight(piece, font_size, weight);
                if piece_width > available {
                    if current > 0.0 {
                        lines.push(std::mem::take(&mut line));
                        current = 0.0;
                    }
                    for ch in piece.chars() {
                        let ch_width = arimo_width_pt_weight(&ch.to_string(), font_size, weight);
                        if current + ch_width > available && current > 0.0 {
                            lines.push(std::mem::take(&mut line));
                            current = 0.0;
                        }
                        current += ch_width;
                        line.push(ch);
                    }
                    continue;
                }
                if current + piece_width > available && current > 0.0 {
                    lines.push(std::mem::take(&mut line));
                    current = 0.0;
                }
                current += piece_width;
                line.push_str(piece);
            }
        }
        lines.push(line);
    }
    if lines.is_empty() {
        lines.push(String::new());
    }
    lines
}

fn estimated_pre_wrap_lines(
    text: &str,
    width: f64,
    font_size: f64,
    horizontal_padding: f64,
    weight: u16,
) -> usize {
    pre_wrap_lines(text, width, font_size, horizontal_padding, weight).len()
}

fn longest_breakable_width_pt(text: &str, font_size: f64, weight: u16) -> f64 {
    text.split_whitespace()
        .flat_map(|word| word.split_inclusive('-'))
        .map(|piece| arimo_width_pt_weight(piece, font_size, weight))
        .fold(0.0, f64::max)
}

/// Approximate WebKit's automatic table layout for the plain continuation
/// tables. Columns first receive their intrinsic minimum and maximum content
/// widths, measured with bold advances for bold headers and subtotals. The
/// fixed row-number column is removed before the auto columns are distributed.
/// This keeps date and description columns wide enough for the oracle's
/// two-line headers instead of the equal-width columns wrapping to three lines.
fn auto_column_widths(
    sched: &OverflowSchedule,
    rows: &[OverflowRow],
    include_subtotal: bool,
    slug: &str,
    font_size: f64,
    horizontal_padding: f64,
) -> Vec<f64> {
    // Collapsed 0.75 pt borders contribute one border width to a column, not
    // one full border on each side.
    let frame_width = horizontal_padding + 0.75;
    let mut minimum = Vec::with_capacity(sched.columns.len());
    let mut maximum = Vec::with_capacity(sched.columns.len());
    let subtotal_label_column = sched
        .columns
        .iter()
        .position(|column| column.subtotal.is_none());
    for (index, column) in sched.columns.iter().enumerate() {
        let mut max_content = arimo_width_pt_weight(&column.heading, font_size, 700);
        let mut min_content = longest_breakable_width_pt(&column.heading, font_size, 700);
        for row in rows {
            let Some(value) = row.values.get(index) else {
                continue;
            };
            let display = if column.is_amount {
                parse_amount(value)
                    .map(|amount| format_amount(amount, slug))
                    .unwrap_or_else(|| value.clone())
            } else {
                value.clone()
            };
            let full_width = arimo_width_pt(&display, font_size);
            max_content = max_content.max(full_width);
            if column.is_amount {
                min_content = min_content.max(full_width);
            } else {
                min_content = min_content.max(longest_breakable_width_pt(&display, font_size, 400));
            }
        }
        if include_subtotal {
            if let Some(subtotal) = &column.subtotal {
                let width = arimo_width_pt_weight(subtotal, font_size, 700);
                max_content = max_content.max(width);
                min_content = min_content.max(width);
            } else if subtotal_label_column == Some(index) {
                let label = "Subtotal (additional rows)";
                max_content = max_content.max(arimo_width_pt_weight(label, font_size, 700));
                min_content = min_content.max(longest_breakable_width_pt(label, font_size, 700));
            }
        }
        maximum.push(max_content + frame_width);
        minimum.push((min_content + frame_width).min(max_content + frame_width));
    }
    // WebKit's automatic table layout starts every auto column at its
    // intrinsic minimum, then redistributes the table's remaining width in
    // column order in proportion to each remaining column's intrinsic maximum.
    // This is deliberately sequential: columns already visited are removed
    // from both the remaining width and the remaining maximum total. If that
    // over-allocates, columns are shrunk in reverse order in proportion to
    // their width beyond the minimum.
    let table_auto_width = CONTINUATION_CONTENT_WIDTH_PT - ROW_NUMBER_COLUMN_PT;
    let mut computed = minimum.clone();
    let mut available = table_auto_width - computed.iter().sum::<f64>();
    if available > 0.0 {
        available += computed.iter().sum::<f64>();
        let mut total_auto: f64 = maximum.iter().sum();
        for index in 0..computed.len() {
            if total_auto <= 0.0 {
                break;
            }
            let candidate = available * maximum[index] / total_auto;
            computed[index] = computed[index].max(candidate);
            available -= computed[index];
            total_auto -= maximum[index];
        }
        if available > 0.0 {
            let mut remaining = computed.len();
            for index in (0..computed.len()).rev() {
                if remaining == 0 {
                    break;
                }
                let extra = available / remaining as f64;
                computed[index] += extra;
                available -= extra;
                remaining -= 1;
            }
        }
    }
    if available < 0.0 {
        let mut width_beyond_minimum: f64 = computed
            .iter()
            .zip(&minimum)
            .map(|(width, min)| width - min)
            .sum();
        for index in (0..computed.len()).rev() {
            if width_beyond_minimum <= 0.0 {
                break;
            }
            let beyond = computed[index] - minimum[index];
            let reduction = available * beyond / width_beyond_minimum;
            computed[index] += reduction;
            available -= reduction;
            width_beyond_minimum -= beyond;
            if available >= 0.0 {
                break;
            }
        }
    }
    computed
}

pub(crate) fn continuation_column_width_estimates(
    sched: &OverflowSchedule,
    rows: &[OverflowRow],
    include_subtotal: bool,
    slug: &str,
) -> (Vec<f64>, f64, f64) {
    let wide = sched.columns.len() >= 10;
    if wide {
        (wide_column_widths(sched), 7.5, 2.0)
    } else {
        (
            auto_column_widths(sched, rows, include_subtotal, slug, 8.6, 8.0),
            8.6,
            8.0,
        )
    }
}

fn estimated_schedule_row_height(
    sched: &OverflowSchedule,
    row: &OverflowRow,
    widths: &[f64],
    font_size: f64,
    horizontal_padding: f64,
) -> f64 {
    let wide = sched.columns.len() >= 10;
    let vertical_padding = if wide { 4.75 } else { 6.75 };
    let lines = sched
        .columns
        .iter()
        .enumerate()
        .map(|(index, column)| {
            if column.is_amount {
                // Amount cells are white-space:nowrap in the HTML writer.
                return 1usize;
            }
            let value = row.values.get(index).map(String::as_str).unwrap_or("");
            estimated_wrapped_lines(value, widths[index], font_size, horizontal_padding, 400)
        })
        .max()
        .unwrap_or(1) as f64;
    lines * print_line_height(font_size) + vertical_padding
}

fn estimated_schedule_overhead(sched: &OverflowSchedule, widths: &[f64], font_size: f64) -> f64 {
    let horizontal_padding = if sched.columns.len() >= 10 { 2.0 } else { 8.0 };
    let header_lines = sched
        .columns
        .iter()
        .enumerate()
        .map(|(index, column)| {
            estimated_wrapped_lines(
                &column.heading,
                widths[index],
                font_size,
                horizontal_padding,
                700,
            )
        })
        .max()
        .unwrap_or(1) as f64;
    // Section heading and table margin, plus the repeating table header.
    4.0 + print_line_height(font_size)
        + 4.0
        + header_lines * print_line_height(font_size)
        + 5.0
        + 14.0
}

fn estimated_schedule_subtotal_height(
    sched: &OverflowSchedule,
    widths: &[f64],
    font_size: f64,
    _horizontal_padding: f64,
) -> f64 {
    let label_lines = sched
        .columns
        .iter()
        .position(|column| column.subtotal.is_none())
        .map(|index| {
            estimated_wrapped_lines(
                "Subtotal (additional rows)",
                widths[index],
                font_size,
                SUBTOTAL_HORIZONTAL_PADDING_PT,
                700,
            )
        })
        .unwrap_or(1);
    label_lines as f64 * print_line_height(font_size) + 7.75
}

/// Height of one rendered chunk using the same rows and subtotal inclusion as
/// the renderer. Pagination first uses the schedule-wide estimate above for
/// continuity with the HTML writer, then this exact chunk estimate as a safety
/// pass so a narrower chunk cannot wrap rows below the paper.
fn estimated_rendered_chunk_height(
    sched: &OverflowSchedule,
    rows: &[OverflowRow],
    is_last_chunk: bool,
    slug: &str,
) -> f64 {
    let (widths, font_size, horizontal_padding) =
        continuation_column_width_estimates(sched, rows, is_last_chunk, slug);
    let mut height = estimated_schedule_overhead(sched, &widths, font_size);
    for row in rows {
        height += estimated_schedule_row_height(sched, row, &widths, font_size, horizontal_padding);
    }
    if is_last_chunk
        && sched.has_total
        && sched.columns.iter().any(|column| column.subtotal.is_some())
    {
        height += estimated_schedule_subtotal_height(sched, &widths, font_size, horizontal_padding);
    }
    height
}

fn truncated_entry_line_count(entry: &TruncatedEntry) -> usize {
    // Browser `overflow-wrap` packing uses word boundaries first and splits
    // only an unbreakable run. Greedy per-character packing underestimates
    // spaced text because it can start the next word on the previous line.
    estimated_pre_wrap_lines(
        &entry.original_text,
        TRUNCATED_FULL_ENTRY_COLUMN_PT,
        TRUNCATED_ENTRY_FONT_PT,
        TRUNCATED_CELL_HORIZONTAL_PADDING_PT,
        400,
    )
}

/// The lines the "Item / Field" label of `entry` needs in its column.
fn truncated_label_line_count(entry: &TruncatedEntry) -> usize {
    estimated_wrapped_lines(
        &entry.label,
        TRUNCATED_LABEL_COLUMN_PT,
        TRUNCATED_ENTRY_FONT_PT,
        TRUNCATED_CELL_HORIZONTAL_PADDING_PT,
        TRUNCATED_LABEL_WEIGHT,
    )
}

/// The lines a row of the table takes: the most any of its cells needs, the
/// label or the full entry.
fn truncated_entry_row_lines(entry: &TruncatedEntry) -> usize {
    truncated_entry_line_count(entry).max(truncated_label_line_count(entry))
}

fn truncated_entry_row_height(entry: &TruncatedEntry) -> f64 {
    truncated_entry_row_lines(entry) as f64 * print_line_height(TRUNCATED_ENTRY_FONT_PT) + 6.75
}

fn truncated_section_header_height() -> f64 {
    16.35 + print_line_height(TRUNCATED_ENTRY_FONT_PT) + 6.75
}

fn truncated_entry_fresh_line_capacity(
    max_rows_per_page: usize,
    max_rendered_height: f64,
) -> usize {
    let row_capacity = max_rows_per_page.saturating_sub(2).max(1);
    let height_capacity = ((max_rendered_height - truncated_section_header_height() - 6.75)
        / print_line_height(TRUNCATED_ENTRY_FONT_PT))
    .floor()
    .max(1.0) as usize;
    row_capacity.min(height_capacity)
}

fn split_truncated_entry_for_pages(
    entry: &TruncatedEntry,
    max_lines: usize,
) -> Vec<TruncatedEntry> {
    let lines = pre_wrap_lines(
        &entry.original_text,
        TRUNCATED_FULL_ENTRY_COLUMN_PT,
        TRUNCATED_ENTRY_FONT_PT,
        TRUNCATED_CELL_HORIZONTAL_PADDING_PT,
        400,
    );
    if lines.len() <= max_lines {
        return vec![entry.clone()];
    }
    lines
        .chunks(max_lines.max(1))
        .map(|chunk| TruncatedEntry {
            original_text: chunk.join("\n"),
            ..entry.clone()
        })
        .collect()
}

fn paginate_plain_pages<'a>(
    schedules: &'a [OverflowSchedule],
    truncated_entries: &'a [&'a TruncatedEntry],
    max_rows_per_page: usize,
    max_rendered_height: f64,
    slug: &str,
) -> Vec<PlainPagePlan<'a>> {
    let mut pages: Vec<PlainPagePlan<'a>> = Vec::new();
    let mut current_scheds: Vec<ScheduleChunk<'a>> = Vec::new();
    let mut used_rows = 0usize;

    let mut used_height = 0.0f64;
    for sched in schedules {
        let mut offset = 0usize;
        let (widths, font_size, horizontal_padding) =
            continuation_column_width_estimates(sched, &sched.rows, sched.has_total, slug);
        let overhead = estimated_schedule_overhead(sched, &widths, font_size);
        while offset < sched.rows.len() {
            let header_cost = 2usize;
            let mut first_height = estimated_schedule_row_height(
                sched,
                &sched.rows[offset],
                &widths,
                font_size,
                horizontal_padding,
            );
            if offset + 1 == sched.rows.len()
                && sched.has_total
                && sched.columns.iter().any(|column| column.subtotal.is_some())
            {
                first_height += estimated_schedule_subtotal_height(
                    sched,
                    &widths,
                    font_size,
                    horizontal_padding,
                );
            }
            if !current_scheds.is_empty()
                && (used_rows + header_cost + 1 > max_rows_per_page
                    || used_height + overhead + first_height > max_rendered_height)
            {
                pages.push(PlainPagePlan {
                    schedule_chunks: current_scheds,
                    truncated_entries: Vec::new(),
                    truncated_is_continuation: false,
                });
                current_scheds = Vec::new();
                used_rows = 0;
                used_height = 0.0;
            }
            let avail = max_rows_per_page
                .saturating_sub(used_rows + header_cost)
                .max(1);
            let mut end = offset;
            let mut estimated_height = overhead;
            while end < sched.rows.len() && end - offset < avail {
                let candidate_is_last = end + 1 == sched.rows.len();
                let mut row_height = estimated_schedule_row_height(
                    sched,
                    &sched.rows[end],
                    &widths,
                    font_size,
                    horizontal_padding,
                );
                if candidate_is_last
                    && sched.has_total
                    && sched.columns.iter().any(|column| column.subtotal.is_some())
                {
                    row_height += estimated_schedule_subtotal_height(
                        sched,
                        &widths,
                        font_size,
                        horizontal_padding,
                    );
                }
                if end > offset && used_height + estimated_height + row_height > max_rendered_height
                {
                    break;
                }
                if end == offset
                    && used_height + estimated_height + row_height > max_rendered_height
                {
                    if current_scheds.is_empty() {
                        // One pathological row can be taller than a sheet. The
                        // writer keeps that row boundary whole rather than
                        // failing or dropping the continuation flow.
                        end += 1;
                    }
                    break;
                }
                estimated_height += row_height;
                end += 1;
            }
            if end == offset {
                if !current_scheds.is_empty() {
                    pages.push(PlainPagePlan {
                        schedule_chunks: current_scheds,
                        truncated_entries: Vec::new(),
                        truncated_is_continuation: false,
                    });
                    current_scheds = Vec::new();
                    used_rows = 0;
                    used_height = 0.0;
                    continue;
                }
                // The row loop keeps one over-tall row whole on an empty
                // page; force the same termination guarantee if future fitting
                // logic reaches this branch.
                end = offset + 1;
            }
            // Re-fit the selected rows with the column widths this chunk will
            // actually render. Automatic table columns are content-dependent:
            // rows excluded from the chunk can widen or narrow it, changing
            // wrapping and therefore the rendered height. Move rows forward
            // rather than letting the rendered table cross the paper bottom.
            let (end, chunk_height) = {
                let mut fitted_end = end;
                loop {
                    let rendered_height = estimated_rendered_chunk_height(
                        sched,
                        &sched.rows[offset..fitted_end],
                        fitted_end == sched.rows.len(),
                        slug,
                    );
                    if used_height + rendered_height <= max_rendered_height {
                        break (fitted_end, rendered_height);
                    }
                    if fitted_end == offset + 1 {
                        if !current_scheds.is_empty() {
                            break (fitted_end, f64::INFINITY);
                        }
                        // A freshly started row is emitted whole even when its
                        // rendered height crosses the page body, matching the
                        // writer's row-boundary rule.
                        break (fitted_end, rendered_height);
                    }
                    fitted_end -= 1;
                }
            };
            if used_height + chunk_height > max_rendered_height && !current_scheds.is_empty() {
                pages.push(PlainPagePlan {
                    schedule_chunks: current_scheds,
                    truncated_entries: Vec::new(),
                    truncated_is_continuation: false,
                });
                current_scheds = Vec::new();
                used_rows = 0;
                used_height = 0.0;
                continue;
            }
            let is_last = end == sched.rows.len();
            current_scheds.push(ScheduleChunk {
                schedule: sched,
                rows: &sched.rows[offset..end],
                is_last_chunk_of_schedule: is_last,
            });
            used_rows += header_cost + (end - offset);
            used_height += chunk_height;
            offset = end;
        }
    }

    if truncated_entries.is_empty() {
        if !current_scheds.is_empty() {
            pages.push(PlainPagePlan {
                schedule_chunks: current_scheds,
                truncated_entries: Vec::new(),
                truncated_is_continuation: false,
            });
        }
        return pages;
    }

    let line_capacity = truncated_entry_fresh_line_capacity(max_rows_per_page, max_rendered_height);
    let truncated_entries: Vec<TruncatedEntry> = truncated_entries
        .iter()
        .flat_map(|entry| split_truncated_entry_for_pages(entry, line_capacity))
        .collect();
    let mut current_truncated: Vec<TruncatedEntry> = Vec::new();
    let mut started_truncated = false;
    let mut current_is_cont = false;

    for entry in truncated_entries {
        let entry_lines = truncated_entry_row_lines(&entry);
        let entry_cost = entry_lines.max(1);
        let entry_height = truncated_entry_row_height(&entry);
        let header_rows = if current_truncated.is_empty() { 2 } else { 0 };
        let header_height = if current_truncated.is_empty() {
            truncated_section_header_height()
        } else {
            0.0
        };
        let has_content = !current_scheds.is_empty() || !current_truncated.is_empty();
        if has_content
            && (used_rows + header_rows + entry_cost > max_rows_per_page
                || used_height + header_height + entry_height > max_rendered_height)
        {
            pages.push(PlainPagePlan {
                schedule_chunks: current_scheds,
                truncated_entries: current_truncated,
                truncated_is_continuation: current_is_cont,
            });
            current_scheds = Vec::new();
            current_truncated = Vec::new();
            used_rows = 0;
            used_height = 0.0;
            current_is_cont = started_truncated;
        }
        if current_truncated.is_empty() {
            // Entries are pre-split to the fresh-page line capacity, so this
            // header plus one fragment always fits instead of failing the flow.
            used_rows += 2;
            used_height += truncated_section_header_height();
        }
        current_truncated.push(entry);
        started_truncated = true;
        used_rows += entry_cost;
        used_height += entry_height;
    }

    if !current_scheds.is_empty() || !current_truncated.is_empty() {
        pages.push(PlainPagePlan {
            schedule_chunks: current_scheds,
            truncated_entries: current_truncated,
            truncated_is_continuation: current_is_cont,
        });
    }

    pages
}

struct ScheduleChunk<'a> {
    schedule: &'a OverflowSchedule,
    rows: &'a [OverflowRow],
    is_last_chunk_of_schedule: bool,
}

fn collect_not_joined_keys(parsed: &Value) -> BTreeSet<String> {
    let mut keys = BTreeSet::new();
    if let Some(arr) = parsed.get("not_joined").and_then(Value::as_array) {
        for entry in arr {
            if let Some(k) = entry.get("writer_key").and_then(Value::as_str) {
                keys.insert(k.to_string());
            }
            if let Some(ks) = entry.get("writer_keys").and_then(Value::as_array) {
                for k in ks.iter().filter_map(Value::as_str) {
                    keys.insert(k.to_string());
                }
            }
        }
    }
    keys
}

struct RawJoin {
    writer_key: String,
    printed: String,
    is_money_section: bool,
}

pub(crate) fn discover_schedules(parsed: &Value) -> Vec<ScheduleSpec> {
    let mut raw_joins = Vec::new();
    for (section, is_money) in [
        ("joins", false),
        ("money_joins", true),
        ("peso_joins", true),
    ] {
        if let Some(arr) = parsed.get(section).and_then(Value::as_array) {
            for item in arr {
                let Some(wk) = item.get("writer_key").and_then(Value::as_str) else {
                    continue;
                };
                let printed = item
                    .get("printed")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string();
                raw_joins.push(RawJoin {
                    writer_key: wk.to_string(),
                    printed,
                    is_money_section: is_money,
                });
            }
        }
    }

    // Group row-like joins by (schedule_heading, inferred_key_group) so:
    // - stems ending in a fixed column digit (`txtFMVCol1` + `0..4`,
    //   `txtFMVCol2` + `0..4`) never collide, AND
    // - a column whose row-1 caption is fuller than row-2..N (e.g.
    //   `Sub-total (between Columns 1 & 2)` vs `Sub-total`) stays one column
    //   with row 1's full official heading.
    struct ColGroup {
        first_order: usize,
        schedule_heading: String,
        col_heading: String,
        group_key: String,
        is_money_section: bool,
        /// (1-based printed row number from caption, writer_key)
        entries: Vec<(usize, String)>,
    }

    let mut col_groups: Vec<ColGroup> = Vec::new();
    for (order, join) in raw_joins.iter().enumerate() {
        let writer_key = match split_rate_source(&join.writer_key) {
            Some(source) => source,
            None if join.writer_key.starts_with("derived:") => continue,
            None => join.writer_key.clone(),
        };
        if !looks_like_schedule_row_caption(&join.printed) {
            continue;
        }
        let Some((schedule_heading, row_num, col_heading)) =
            parse_schedule_row_and_column(&join.printed)
        else {
            continue;
        };
        if schedule_heading.is_empty() || col_heading.is_empty() {
            continue;
        }
        let group_key = infer_column_group_key(&writer_key, row_num, &col_heading);
        if let Some(existing) = col_groups.iter_mut().find(|g| {
            g.schedule_heading.eq_ignore_ascii_case(&schedule_heading)
                && g.group_key.eq_ignore_ascii_case(&group_key)
        }) {
            existing.entries.push((row_num, writer_key));
            existing.is_money_section |= join.is_money_section;
            if row_num == 1 && col_heading.len() > existing.col_heading.len() {
                existing.col_heading = col_heading;
            }
        } else {
            col_groups.push(ColGroup {
                first_order: order,
                schedule_heading,
                col_heading,
                group_key,
                is_money_section: join.is_money_section,
                entries: vec![(row_num, writer_key)],
            });
        }
    }

    // Derive exact (stem, start_idx, end_idx) from the longest common prefix
    // of each column's writer keys.
    struct DiscoveredCol {
        first_order: usize,
        schedule_heading: String,
        col: ColumnSpec,
    }

    let mut discovered_cols = Vec::new();
    for mut group in col_groups {
        if group.entries.len() < 2 {
            continue;
        }
        group.entries.sort_by_key(|(r, _)| *r);
        let keys: Vec<&str> = group.entries.iter().map(|(_, k)| k.as_str()).collect();
        let Some((stem, start_idx, end_idx)) =
            group_stem_and_range(&group.group_key, &keys).or_else(|| derive_stem_and_range(&keys))
        else {
            continue;
        };
        let is_amount = group.is_money_section || infer_is_amount(&group.col_heading, &stem);
        discovered_cols.push(DiscoveredCol {
            first_order: group.first_order,
            schedule_heading: group.schedule_heading,
            col: ColumnSpec {
                stem,
                heading: group.col_heading,
                is_amount,
                start_idx,
                end_idx,
            },
        });
    }

    discovered_cols.sort_by_key(|c| c.first_order);

    // Group columns into schedules in order of first appearance.
    let mut schedules: Vec<ScheduleSpec> = Vec::new();
    for dc in discovered_cols {
        if let Some(existing) = schedules
            .iter_mut()
            .find(|s| s.heading.eq_ignore_ascii_case(&dc.schedule_heading))
        {
            existing.columns.push(dc.col);
        } else {
            let has_total = schedule_has_total(&raw_joins, &dc.schedule_heading, &dc.col.stem);
            schedules.push(ScheduleSpec {
                heading: dc.schedule_heading,
                columns: vec![dc.col],
                has_total,
            });
        }
    }

    schedules
}

fn schedule_has_total(raw_joins: &[RawJoin], schedule_heading: &str, sample_stem: &str) -> bool {
    // Check if any join in the same schedule namespace or with a matching
    // schedule caption mentions "total" (excluding per-row "sub-total").
    let ns_prefix = sample_stem
        .rfind(':')
        .map(|i| &sample_stem[..=i])
        .unwrap_or("");
    let sched_lower = schedule_heading.to_ascii_lowercase();

    for j in raw_joins {
        let key_lower = j.writer_key.to_ascii_lowercase();
        let pr_lower = j.printed.to_ascii_lowercase();
        let in_same_ns = !ns_prefix.is_empty() && j.writer_key.starts_with(ns_prefix);
        let mentions_sched = pr_lower.contains(&sched_lower);
        let is_total_key = (key_lower.contains("total") && !key_lower.contains("subtot"))
            || (pr_lower.contains("total") && !pr_lower.contains("sub-total"));
        if is_total_key && (in_same_ns || mentions_sched) {
            return true;
        }
    }
    // Also default to true if the schedule has at least one amount column and
    // a matching `not_joined` total exists (e.g. 1600WP Schedule 1.1 carries
    // its total in Part II); wait — for 1600WP the official Schedule 1.1 has no
    // total box, so returning false here accurately matches the official sheet!
    false
}

/// The writer key a continued row prints for a rate the sheet splits over a
/// whole-percent comb and a tenths box: 1601FQ's Part II rate
/// (`derived:rate{n}_whole` and `derived:rate{n}_tenths`, both made from
/// `frm1601FQ:txtTaxRate{n}`) prints as that row's rate in its Tax Rate
/// column; the tenths half adds no column of its own.
fn split_rate_source(writer_key: &str) -> Option<String> {
    let row = writer_key
        .strip_prefix("derived:rate")?
        .strip_suffix("_whole")?;
    (!row.is_empty() && row.chars().all(|ch| ch.is_ascii_digit()))
        .then(|| format!("{SPLIT_RATE_STEM}{row}"))
}

/// The writer stem of the rate [`split_rate_source`] reads: 1601FQ's Part II
/// rate, a percent such as `15.0`.
pub(crate) const SPLIT_RATE_STEM: &str = "frm1601FQ:txtTaxRate";

/// The part of a split rate (`15.0`) a sheet cell prints, as the form's own
/// print map splits it: the whole percent (`15`) in a `derived:rate{n}_whole`
/// comb, the tenths (`0`) in a `derived:rate{n}_tenths` box. Any other cell
/// prints the value as it is.
pub(crate) fn split_rate_part(cell_writer_key: &str, value: String) -> String {
    let Some(rest) = cell_writer_key.strip_prefix("derived:rate") else {
        return value;
    };
    let row_digits = |row: &str| !row.is_empty() && row.chars().all(|ch| ch.is_ascii_digit());
    let rate = value.trim();
    let (whole, tenths) = rate.split_once('.').unwrap_or((rate, ""));
    match (rest.strip_suffix("_whole"), rest.strip_suffix("_tenths")) {
        (Some(row), _) if row_digits(row) => whole.to_string(),
        (_, Some(row)) if row_digits(row) => tenths.chars().take(1).collect(),
        _ => value,
    }
}

fn infer_column_group_key(writer_key: &str, row_num: usize, col_heading: &str) -> String {
    if row_num >= 1 {
        let zero_based = (row_num - 1).to_string();
        if let Some(stem) = writer_key.strip_suffix(&zero_based) {
            return format!("stem0:{stem}");
        }
        let one_based = row_num.to_string();
        if let Some(stem) = writer_key.strip_suffix(&one_based) {
            return format!("stem1:{stem}");
        }
    }
    format!("col:{col_heading}")
}

/// The stem and printed index range of a column whose writer keys end in
/// their row's own number (a `stem0:` or `stem1:` group): the stem stays the
/// group's own where the page skips rows of that column (2200M's (A) column
/// prints rows 1-3, 9 and 10), and the range runs from its first printed
/// index to its last.
fn group_stem_and_range(group_key: &str, keys: &[&str]) -> Option<(String, usize, usize)> {
    let stem = group_key
        .strip_prefix("stem0:")
        .or_else(|| group_key.strip_prefix("stem1:"))?;
    let indices = keys
        .iter()
        .map(|key| match_stem_index(key, stem))
        .collect::<Option<Vec<usize>>>()?;
    Some((
        stem.to_string(),
        *indices.iter().min()?,
        *indices.iter().max()?,
    ))
}

fn derive_stem_and_range(keys: &[&str]) -> Option<(String, usize, usize)> {
    if keys.len() < 2 {
        return None;
    }
    // Longest common prefix of all keys, then step back if needed so that
    // every remaining suffix is a non-empty ASCII integer (e.g. for
    // `txtDatePurchase10`, `txtDatePurchase11`, `txtDatePurchase12`, LCP is
    // `txtDatePurchase1`, which leaves `0, 1, 2` — still valid; if keys span
    // `9` and `10`, LCP stops before `9`/`1`, leaving `9, 10`).
    let first = keys[0].as_bytes();
    let mut prefix_len = first.len();
    for k in &keys[1..] {
        let kb = k.as_bytes();
        prefix_len = prefix_len.min(kb.len());
        let mut i = 0;
        while i < prefix_len && first[i] == kb[i] {
            i += 1;
        }
        prefix_len = i;
    }
    // If the LCP splits a multi-digit row index (e.g. `txtDatePurchase10..13`
    // has LCP `txtDatePurchase1`), check whether stepping back 0 or 1 digits
    // yields consecutive indices. Prefer the longest prefix where all suffixes
    // parse as consecutive non-negative integers (except step back when a
    // suffix would be empty).
    loop {
        let stem = &keys[0][..prefix_len];
        let mut indices: Vec<usize> = Vec::with_capacity(keys.len());
        let mut all_ok = true;
        for k in keys {
            let suffix = &k[prefix_len..];
            if suffix.is_empty() || !suffix.bytes().all(|b| b.is_ascii_digit()) {
                all_ok = false;
                break;
            }
            match suffix.parse::<usize>() {
                Ok(n) => indices.push(n),
                Err(_) => {
                    all_ok = false;
                    break;
                }
            }
        }
        if all_ok {
            indices.sort_unstable();
            indices.dedup();
            let start = indices[0];
            let end = *indices.last().unwrap();
            if indices.len() >= 2 && end - start + 1 == indices.len() {
                return Some((stem.to_string(), start, end));
            }
        }
        if prefix_len == 0 || !first[prefix_len - 1].is_ascii_digit() {
            return None;
        }
        prefix_len -= 1;
    }
}

fn match_stem_index(key: &str, stem: &str) -> Option<usize> {
    let rest = key.strip_prefix(stem)?;
    if rest.is_empty() || !rest.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    rest.parse::<usize>().ok()
}

fn looks_like_schedule_row_caption(printed: &str) -> bool {
    let lower = printed.to_ascii_lowercase();
    lower.contains(" row ") && (lower.contains("schedule ") || lower.contains("part "))
}

/// Extract `(schedule_heading, row_number, column_heading)` from a
/// `writer-cells.json` `printed` caption. Handles both common shapes:
/// - `"OCT/TCT/CCT No. (Schedule 1.A row 1)"` -> `("Schedule 1.A", 1, "OCT/TCT/CCT No.")`
/// - `"Schedule A row 1 Particulars"` -> `("Schedule A", 1, "Particulars")`
/// - `"Schedule 1.1 row 1 Individual/Corporation"` -> `("Schedule 1.1", 1, "Individual/Corporation")`
/// - `"Schedule 1 continuation row 1 FMV per TD"` -> `("Schedule 1", 1, "FMV per TD")`
pub fn parse_schedule_row_and_column_pub(printed: &str) -> Option<(String, usize, String)> {
    parse_schedule_row_and_column(printed)
}

fn parse_schedule_row_and_column(printed: &str) -> Option<(String, usize, String)> {
    let trimmed = printed.trim();

    // Shape 1: "<column> (Schedule <X> [continuation] row <N>)"
    if let Some(open) = trimmed.rfind('(')
        && trimmed.ends_with(')')
    {
        let inside = trimmed[open + 1..trimmed.len() - 1].trim();
        if let Some((sched, row_num, _)) = extract_schedule_row_and_after(inside) {
            let col = trimmed[..open].trim().to_string();
            return Some((sched, row_num, col));
        }
    }

    // Shape 3: "<column>, <part> row <N>", with at most a note in
    // parentheses after the row ("ATC, Part II row 1 (item 13)",
    // "Tax Base, Part II row 1"): the column comes before the comma.
    if let Some((before, row_num, after_row)) = extract_schedule_row_and_after(trimmed)
        && (after_row.is_empty() || (after_row.starts_with('(') && after_row.ends_with(')')))
        && let Some((col, sched)) = before.rsplit_once(", ")
        && !col.trim().is_empty()
        && !sched.trim().is_empty()
    {
        return Some((sched.trim().to_string(), row_num, col.trim().to_string()));
    }

    // Shape 2: "Schedule <X> [continuation] row <N> <column>"
    if let Some((sched, row_num, after_row)) = extract_schedule_row_and_after(trimmed) {
        let col = after_row
            .trim_start_matches(|c: char| c == ':' || c == '-' || c == ',' || c.is_whitespace());
        return Some((sched, row_num, without_row_name(col).to_string()));
    }

    None
}

/// A column caption without the name of its row the caption may carry right
/// after the row number: 2200M's "(XM060 other 1) (A)" heads the page's
/// "(A)" column. Only a note holding a figure names a row; a column letter or
/// formula ("(B) Name of Corporate Stock", "(E = C-D) Capital Gains") stays.
fn without_row_name(column: &str) -> &str {
    let Some(note) = column.strip_prefix('(') else {
        return column;
    };
    let Some((name, rest)) = note.split_once(')') else {
        return column;
    };
    let rest = rest.trim_start();
    if name.contains('(') || !name.bytes().any(|b| b.is_ascii_digit()) || rest.is_empty() {
        return column;
    }
    rest
}

fn extract_schedule_row_and_after(s: &str) -> Option<(String, usize, &str)> {
    let lower = s.to_ascii_lowercase();
    let row_pos = lower.find(" row ")?;
    let before = s[..row_pos].trim();
    let after = s[row_pos + 5..].trim_start();
    let digits_end = after.bytes().take_while(|b| b.is_ascii_digit()).count();
    let (row_num, rest) = if digits_end > 0 {
        let n = after[..digits_end].parse::<usize>().ok()?;
        (n, after[digits_end..].trim_start())
    } else if after
        .as_bytes()
        .first()
        .is_some_and(|b| b.is_ascii_uppercase())
        && after
            .as_bytes()
            .get(1)
            .is_none_or(|b| !b.is_ascii_alphanumeric())
    {
        // Lettered rows such as "Schedule 2 row A Name of Corporate Stock" (1707).
        let n = (after.as_bytes()[0] - b'A') as usize + 1;
        (n, after[1..].trim_start())
    } else {
        return None;
    };
    // Normalize trailing "continuation" so Schedule 1 and Schedule 1 continuation merge
    let sched = strip_trailing_word_ci(before, "continuation")
        .trim()
        .to_string();
    if sched.is_empty() {
        return None;
    }
    Some((sched, row_num, rest))
}

pub(crate) struct PopupColDef {
    /// Key template with `{n}` replaced by the 1-based popup row index.
    pub(crate) key_template: &'static str,
    pub(crate) heading: &'static str,
    pub(crate) is_amount: bool,
}

pub(crate) struct PopupScheduleDef {
    pub(crate) slug: &'static str,
    pub(crate) heading: &'static str,
    pub(crate) printed_capacity: usize,
    /// Continuing row number for popup index `n = 1` is `row_num_base + n`.
    pub(crate) row_num_base: usize,
    pub(crate) has_total: bool,
    pub(crate) columns: &'static [PopupColDef],
}

/// Complete registry of forms in `crates/bir-core/src/forms/` whose overflow
/// ("Add more..." / popup / modal / runtime-added) rows need an explicit
/// continuation shape because writer-cells.json cannot discover it:
/// - `1700-2018` (`form_1700.rs`): Schedule 1 (`4_{n}` employer & comp keys)
/// - `1701a-2018` (`form_1701a.rs`): Part IV-A (`txtmodalPartIVA*_{n}C1..3`) &
///   Part IV-B (`txtmodalPartIVB*_{n}C1..3`)
/// - `1702ex-2018` (`form_1702ex.rs`): 5 popups (`txtPg3Pt6{S1I17,S2I4,S3I3,S3I6,S3I8}_{n}Col*`)
/// - `1702mx-2018c` (`form_1702mx_official.rs`): Schedule 6 (`txtPg6Sc6_{n}Col1..6`)
/// - `1702rt-2018c` (`form_1702rt_official.rs`): 6 modals (`<rowName>.{n}C1..3`)
/// - `1707-2021` (`form_1707.rs`): Schedule 2 (`txtPg2Pt4S2_{k}Col1..4`) &
///   Schedule 3 (`txtPg2Pt4S3_{k}Col1..2`)
/// - `1707a-2021` (`form_1707a.rs`): Schedule 1 (`txtS1C*_{k}`) & Schedule 2 (`txtS2C*_{k}`)
pub(crate) const POPUP_SCHEDULES: &[PopupScheduleDef] = &[
    // 1601C Schedule I: the printed sheet has rows 0-2; the official
    // `addSchedule` runtime handler appends rows under the same zero-based stems.
    PopupScheduleDef {
        slug: "1601c-2018",
        heading: "Schedule I",
        printed_capacity: 3,
        row_num_base: 1,
        has_total: true,
        columns: &[
            PopupColDef {
                key_template: "frm1601c:sched1:txtMonthYear{n}",
                heading: "1 Previous Month/s",
                is_amount: false,
            },
            PopupColDef {
                key_template: "frm1601c:sched1:txtDatePaid{n}",
                heading: "2 Date Paid",
                is_amount: false,
            },
            PopupColDef {
                key_template: "frm1601c:sched1:txtBankCode{n}",
                heading: "3 Drawee Bank/Bank Code/Agency",
                is_amount: false,
            },
            PopupColDef {
                key_template: "frm1601c:sched1:txtNumber{n}",
                heading: "4 Number",
                is_amount: false,
            },
            PopupColDef {
                key_template: "frm1601c:sched1:txtTaxPaid{n}",
                heading: "5 Tax Paid",
                is_amount: true,
            },
            PopupColDef {
                key_template: "frm1601c:sched1:txtShouldTaxDue{n}",
                heading: "6 Should be Tax Due for the Month",
                is_amount: true,
            },
            PopupColDef {
                key_template: "frm1601c:sched1:txtAdjustments{n}",
                heading: "7 Adjustments",
                is_amount: true,
            },
        ],
    },
    // 2200A Schedule 1 Others: the printed sheet has rows 1-3; `sched1Fields`
    // generates runtime rows from suffix 4 upward.
    PopupScheduleDef {
        slug: "2200a-2020",
        heading: "Schedule 1 Others",
        printed_capacity: 3,
        row_num_base: 0,
        has_total: true,
        columns: &[
            PopupColDef {
                key_template: "frm2200Av2020:txtSched1_xa_others{n}_Atc",
                heading: "ATC",
                is_amount: false,
            },
            PopupColDef {
                key_template: "frm2200Av2020:txtSched1_xa_others{n}_Desc",
                heading: "Description",
                is_amount: false,
            },
            PopupColDef {
                key_template: "frm2200Av2020:txtSched1_xa_others{n}_Bracket",
                heading: "Tax Bracket/Unit of Measure",
                is_amount: false,
            },
            PopupColDef {
                key_template: "frm2200Av2020:txtSched1_xa_others{n}_Rate",
                heading: "Applicable Tax Rate",
                is_amount: false,
            },
            PopupColDef {
                key_template: "frm2200Av2020:txtSched1_xa_others{n}_Export",
                heading: "Export/Exempt",
                is_amount: true,
            },
            PopupColDef {
                key_template: "frm2200Av2020:txtSched1_xa_others{n}_Taxable",
                heading: "Taxable",
                is_amount: true,
            },
            PopupColDef {
                key_template: "frm2200Av2020:txtSched1_xa_others{n}_Due",
                heading: "Tax Due",
                is_amount: true,
            },
        ],
    },
    // 2200M Schedule 1: the printed sheet has rows 1 to 10, and an added row
    // continues the numbering from 11. Its fifteen columns do not fit one
    // table with the cells' inner pad, so they print as the page groups them,
    // in two tables of the same rows: Schedule 1 (the locally extracted
    // minerals) and Schedule 1 – continuation (the imported minerals and the
    // total tax due), each led by the row's description.
    PopupScheduleDef {
        slug: "2200m-2018",
        heading: "Schedule 1",
        printed_capacity: 10,
        row_num_base: 0,
        has_total: true,
        columns: &[
            PopupColDef {
                key_template: "frm2200M:txtSched1_description{n}",
                heading: "Description (specify)",
                is_amount: false,
            },
            PopupColDef {
                key_template: "frm2200M:txtSched1_PlaceOfRemoval{n}",
                heading: "Place of Removal",
                is_amount: false,
            },
            PopupColDef {
                key_template: "frm2200M:txtSched1_VOMRITaxableA{n}",
                heading: "(A)",
                is_amount: false,
            },
            PopupColDef {
                key_template: "frm2200M:txtSched1_VOMRIExemptB{n}",
                heading: "(B)",
                is_amount: false,
            },
            PopupColDef {
                key_template: "frm2200M:txtSched1_LocallyExtractedRateC{n}",
                heading: "(C)",
                is_amount: false,
            },
            PopupColDef {
                key_template: "frm2200M:txtSched1_LocallyExtractedRateD{n}",
                heading: "(D)",
                is_amount: false,
            },
            PopupColDef {
                key_template: "frm2200M:txtSched1_LocallyExtractedTaxRateE{n}",
                heading: "(E)",
                is_amount: false,
            },
            PopupColDef {
                key_template: "frm2200M:txtSched1_LocallyExtractedTaxDueF{n}",
                heading: "(F)",
                is_amount: true,
            },
        ],
    },
    PopupScheduleDef {
        slug: "2200m-2018",
        heading: "Schedule 1 – continuation",
        printed_capacity: 10,
        row_num_base: 0,
        has_total: true,
        columns: &[
            PopupColDef {
                key_template: "frm2200M:txtSched1_descriptionCont{n}",
                heading: "Description",
                is_amount: false,
            },
            PopupColDef {
                key_template: "frm2200M:txtSched1_ImportedTaxableG{n}",
                heading: "(G)",
                is_amount: false,
            },
            PopupColDef {
                key_template: "frm2200M:txtSched1_ImportedExemptH{n}",
                heading: "(H)",
                is_amount: false,
            },
            PopupColDef {
                key_template: "frm2200M:txtSched1_ImportedTaxRate{n}",
                heading: "(I)",
                is_amount: false,
            },
            PopupColDef {
                key_template: "frm2200M:txtSched1_ImportedTaxDue{n}",
                heading: "(J)",
                is_amount: true,
            },
            PopupColDef {
                key_template: "frm2200M:txtSched1_TaxDueAdjustment{n}",
                heading: "(K)",
                is_amount: true,
            },
            PopupColDef {
                key_template: "frm2200M:txtSched1_TotalTaxDue{n}",
                heading: "(L) Total Tax Due",
                is_amount: true,
            },
        ],
    },
    // 2200P Schedule 1 Others (specify): the printed sheet has the schedule's
    // rows 26 and 27; runtime rows continue the schedule's numbering from 28.
    // Its fourteen columns print as the page groups them, in two tables of the
    // same rows: the taxable removals, then the tax-paid, exempt and
    // conditional tax-free removals with the excise tax due (headed "Exempt
    // Removals" so the heading keeps to one line).
    PopupScheduleDef {
        slug: "2200p-2020",
        heading: "Schedule 1 Others (specify)",
        printed_capacity: 27,
        row_num_base: 0,
        has_total: true,
        columns: &[
            PopupColDef {
                key_template: "frm2200P:txtSched1ATC{n}",
                heading: "ATC",
                is_amount: false,
            },
            PopupColDef {
                key_template: "frm2200P:txtSched1Description{n}",
                heading: "Description",
                is_amount: false,
            },
            PopupColDef {
                key_template: "frm2200P:txtSched1UnitOfMeasure{n}",
                heading: "Unit of Measure",
                is_amount: false,
            },
            PopupColDef {
                key_template: "frm2200P:txtSched1ApplicableRate{n}",
                heading: "Applicable Rate",
                is_amount: false,
            },
            PopupColDef {
                key_template: "frm2200P:txtSched1PlaceOfRemoval{n}",
                heading: "Place of Removal",
                is_amount: false,
            },
            PopupColDef {
                key_template: "frm2200P:txtSched1LocalManuProd{n}",
                heading: "Locally Manufactured/Produced",
                is_amount: true,
            },
            PopupColDef {
                key_template: "frm2200P:txtSched1Imported{n}",
                heading: "Imported",
                is_amount: true,
            },
            PopupColDef {
                key_template: "frm2200P:txtSched1TotTaxRemovals{n}",
                heading: "Total Taxable Removals",
                is_amount: true,
            },
        ],
    },
    PopupScheduleDef {
        slug: "2200p-2020",
        heading: "Schedule 1 Others (specify), Exempt Removals",
        printed_capacity: 27,
        row_num_base: 0,
        has_total: true,
        columns: &[
            PopupColDef {
                key_template: "frm2200P:txtSched1ATC{n}",
                heading: "ATC",
                is_amount: false,
            },
            PopupColDef {
                key_template: "frm2200P:txtSched1TaxPaidImported{n}",
                heading: "Tax-Paid Imported Stocks",
                is_amount: true,
            },
            PopupColDef {
                key_template: "frm2200P:txtSched1UnderBond{n}",
                heading: "Under Bond",
                is_amount: true,
            },
            PopupColDef {
                key_template: "frm2200P:txtSched1Exports{n}",
                heading: "Exports",
                is_amount: true,
            },
            PopupColDef {
                key_template: "frm2200P:txtSched1Others{n}",
                heading: "Others (Special Law or International Agreement)",
                is_amount: true,
            },
            PopupColDef {
                key_template: "frm2200P:txtSched1TotTaxPaid{n}",
                heading: "Total Tax-Paid/Exempt/Conditional Tax-Free Removals",
                is_amount: true,
            },
            PopupColDef {
                key_template: "frm2200P:txtSched1BasicExciseTaxDue{n}",
                heading: "Basic Excise Tax Due",
                is_amount: true,
            },
        ],
    },
    // 2200S Schedule 1 Others: the printed sheet has rows 1 and 2 (key
    // suffixes 0 and 1); runtime rows continue from suffix 2 (row 3).
    PopupScheduleDef {
        slug: "2200s-2018",
        heading: "Schedule 1 Others",
        printed_capacity: 2,
        row_num_base: 1,
        has_total: true,
        columns: &[
            PopupColDef {
                key_template: "frm2200S:txtsched1Atc{n}",
                heading: "ATC",
                is_amount: false,
            },
            PopupColDef {
                key_template: "frm2200S:txtsched1Desc{n}",
                heading: "Description",
                is_amount: false,
            },
            PopupColDef {
                key_template: "frm2200S:txtsched1TaxBracket{n}",
                heading: "Tax Bracket",
                is_amount: false,
            },
            PopupColDef {
                key_template: "frm2200S:txtsched1AppTaxRate{n}",
                heading: "Tax Rate",
                is_amount: false,
            },
            PopupColDef {
                key_template: "frm2200S:txtsched1SalesValue{n}",
                heading: "Sales Value",
                is_amount: true,
            },
            PopupColDef {
                key_template: "frm2200S:txtsched1VolumeRemovals{n}",
                heading: "Volume of Removals",
                is_amount: true,
            },
            PopupColDef {
                key_template: "frm2200S:txtsched1BasicTaxDue{n}",
                heading: "Basic Tax Due",
                is_amount: true,
            },
        ],
    },
    // 1707
    PopupScheduleDef {
        slug: "1707-2021",
        heading: "Schedule 2",
        printed_capacity: 4,
        row_num_base: 3,
        has_total: true,
        columns: &[
            PopupColDef {
                key_template: "frm1707:txtPg2Pt4S2_{n}Col1",
                heading: "Name of Corporate Stock",
                is_amount: false,
            },
            PopupColDef {
                key_template: "frm1707:txtPg2Pt4S2_{n}Col2",
                heading: "No. of Shares",
                is_amount: false,
            },
            PopupColDef {
                key_template: "frm1707:txtPg2Pt4S2_{n}Col3",
                heading: "Stock Certificate Number",
                is_amount: false,
            },
            PopupColDef {
                key_template: "frm1707:txtPg2Pt4S2_{n}Col4",
                heading: "Taxable Base/Selling Price",
                is_amount: true,
            },
        ],
    },
    PopupScheduleDef {
        slug: "1707-2021",
        heading: "Schedule 3",
        printed_capacity: 4,
        row_num_base: 3,
        has_total: true,
        columns: &[
            PopupColDef {
                key_template: "frm1707:txtPg2Pt4S3_{n}Col1",
                heading: "Particulars",
                is_amount: false,
            },
            PopupColDef {
                key_template: "frm1707:txtPg2Pt4S3_{n}Col2",
                heading: "Amount",
                is_amount: true,
            },
        ],
    },
    // 1701A
    PopupScheduleDef {
        slug: "1701a-2018",
        heading: "Part IV-A Other Non-Operating Income",
        printed_capacity: 2,
        row_num_base: 41,
        has_total: true,
        columns: &[
            PopupColDef {
                key_template: "frm1701A:txtmodalPartIVADesc_{n}C1",
                heading: "Other Non-Operating Income (specify)",
                is_amount: false,
            },
            PopupColDef {
                key_template: "frm1701A:txtmodalPartIVA_{n}C2",
                heading: "A) Taxpayer/Filer",
                is_amount: true,
            },
            PopupColDef {
                key_template: "frm1701A:txtmodalPartIVA_{n}C3",
                heading: "B) Spouse",
                is_amount: true,
            },
        ],
    },
    PopupScheduleDef {
        slug: "1701a-2018",
        heading: "Part IV-B Other Non-Operating Income",
        printed_capacity: 2,
        row_num_base: 50,
        has_total: true,
        columns: &[
            PopupColDef {
                key_template: "frm1701A:txtmodalPartIVBDesc_{n}C1",
                heading: "Other Non-Operating Income (specify)",
                is_amount: false,
            },
            PopupColDef {
                key_template: "frm1701A:txtmodalPartIVB_{n}C2",
                heading: "A) Taxpayer/Filer",
                is_amount: true,
            },
            PopupColDef {
                key_template: "frm1701A:txtmodalPartIVB_{n}C3",
                heading: "B) Spouse",
                is_amount: true,
            },
        ],
    },
    // 1707A
    PopupScheduleDef {
        slug: "1707a-2021",
        heading: "Schedule 1",
        printed_capacity: 4,
        row_num_base: 3,
        has_total: true,
        columns: &[
            PopupColDef {
                key_template: "frm1707Av2021:txtS1C1DateOfTransaction_{n}",
                heading: "(A) Date of Transaction (MM/DD/YYYY)",
                is_amount: false,
            },
            PopupColDef {
                key_template: "frm1707Av2021:txtS1C2NameOfCorporateStock_{n}",
                heading: "(B) Name of Corporate Stock",
                is_amount: false,
            },
            PopupColDef {
                key_template: "frm1707Av2021:txtS1C3SellingPrice_{n}",
                heading: "(C) Selling Price",
                is_amount: true,
            },
            PopupColDef {
                key_template: "frm1707Av2021:txtS1C4Cost_{n}",
                heading: "(D) Cost",
                is_amount: true,
            },
            PopupColDef {
                key_template: "frm1707Av2021:txtS1C5CapitalGains_{n}",
                heading: "(E = C-D) Capital Gains",
                is_amount: true,
            },
            PopupColDef {
                key_template: "frm1707Av2021:txtS1C6TaxPaid_{n}",
                heading: "(F) Tax Paid",
                is_amount: true,
            },
        ],
    },
    PopupScheduleDef {
        slug: "1707a-2021",
        heading: "Schedule 2",
        printed_capacity: 4,
        row_num_base: 3,
        has_total: true,
        columns: &[
            PopupColDef {
                key_template: "frm1707Av2021:txtS2C1DateOfTransaction_{n}",
                heading: "(A) Date of Transaction (MM/DD/YYYY)",
                is_amount: false,
            },
            PopupColDef {
                key_template: "frm1707Av2021:txtS2C2NameOfCorporateStock_{n}",
                heading: "(B) Name of Corporate Stock",
                is_amount: false,
            },
            PopupColDef {
                key_template: "frm1707Av2021:txtS2C3SellingPrice_{n}",
                heading: "(C) Selling Price",
                is_amount: true,
            },
            PopupColDef {
                key_template: "frm1707Av2021:txtS2C4Cost_{n}",
                heading: "(D) Cost",
                is_amount: true,
            },
            PopupColDef {
                key_template: "frm1707Av2021:txtS2C5CapitalLoss_{n}",
                heading: "(E = C-D) Capital Loss",
                is_amount: true,
            },
        ],
    },
    // 1700
    PopupScheduleDef {
        slug: "1700-2018",
        heading: "Schedule 1",
        printed_capacity: 4,
        row_num_base: 3,
        has_total: true,
        columns: &[
            PopupColDef {
                key_template: "frm1700:txtPg2I4_{n}PartVIEmployerName1",
                heading: "Name of Employer",
                is_amount: false,
            },
            PopupColDef {
                key_template: "frm1700:txtPg2I4_{n}PartVIEmployerName2",
                heading: "Name of Employer (line 2)",
                is_amount: false,
            },
            PopupColDef {
                key_template: "frm1700:txtPg2I4_{n}PartVIEmployerTIN1",
                heading: "TIN (1)",
                is_amount: false,
            },
            PopupColDef {
                key_template: "frm1700:txtPg2I4_{n}PartVIEmployerTIN2",
                heading: "TIN (2)",
                is_amount: false,
            },
            PopupColDef {
                key_template: "frm1700:txtPg2I4_{n}PartVIEmployerTIN3",
                heading: "TIN (3)",
                is_amount: false,
            },
            PopupColDef {
                key_template: "frm1700:txtPg2I4_{n}PartVIEmployerBranchCode",
                heading: "Branch Code",
                is_amount: false,
            },
            PopupColDef {
                key_template: "frm1700:txtPg2ISched1c_4_{n}REG",
                heading: "Gross Compensation Income (Regular)",
                is_amount: true,
            },
            PopupColDef {
                key_template: "frm1700:txtPg2ISched1d_4_{n}CIFR",
                heading: "Compensation Income (Subject to Final/Other)",
                is_amount: true,
            },
            PopupColDef {
                key_template: "frm1700:txtPg2ISched1e_4_{n}TW",
                heading: "Tax Withheld",
                is_amount: true,
            },
        ],
    },
    // 1702EX
    PopupScheduleDef {
        slug: "1702ex-2018",
        heading: "Schedule 1 Item 17",
        printed_capacity: 6,
        row_num_base: 5,
        has_total: true,
        columns: &[
            PopupColDef {
                key_template: "frm1702EX:txtPg3Pt6S1I17_{n}Col1",
                heading: "Description",
                is_amount: false,
            },
            PopupColDef {
                key_template: "frm1702EX:txtPg3Pt6S1I17_{n}Col2",
                heading: "Amount",
                is_amount: true,
            },
        ],
    },
    PopupScheduleDef {
        slug: "1702ex-2018",
        heading: "Schedule 2",
        printed_capacity: 4,
        row_num_base: 3,
        has_total: true,
        columns: &[
            PopupColDef {
                key_template: "frm1702EX:txtPg3Pt6S2I4_{n}Col1",
                heading: "Description",
                is_amount: false,
            },
            PopupColDef {
                key_template: "frm1702EX:txtPg3Pt6S2I4_{n}Col2",
                heading: "Legal Basis",
                is_amount: false,
            },
            PopupColDef {
                key_template: "frm1702EX:txtPg3Pt6S2I4_{n}Col3",
                heading: "Amount",
                is_amount: true,
            },
        ],
    },
    PopupScheduleDef {
        slug: "1702ex-2018",
        heading: "Schedule 3 Item 3",
        printed_capacity: 2,
        row_num_base: 1,
        has_total: true,
        columns: &[
            PopupColDef {
                key_template: "frm1702EX:txtPg3Pt6S3I3_{n}Col1",
                heading: "Description",
                is_amount: false,
            },
            PopupColDef {
                key_template: "frm1702EX:txtPg3Pt6S3I3_{n}Col2",
                heading: "Amount",
                is_amount: true,
            },
        ],
    },
    PopupScheduleDef {
        slug: "1702ex-2018",
        heading: "Schedule 3 Item 6",
        printed_capacity: 2,
        row_num_base: 1,
        has_total: true,
        columns: &[
            PopupColDef {
                key_template: "frm1702EX:txtPg3Pt6S3I6_{n}Col1",
                heading: "Description",
                is_amount: false,
            },
            PopupColDef {
                key_template: "frm1702EX:txtPg3Pt6S3I6_{n}Col2",
                heading: "Amount",
                is_amount: true,
            },
        ],
    },
    PopupScheduleDef {
        slug: "1702ex-2018",
        heading: "Schedule 3 Item 8",
        printed_capacity: 2,
        row_num_base: 1,
        has_total: true,
        columns: &[
            PopupColDef {
                key_template: "frm1702EX:txtPg3Pt6S3I8_{n}Col1",
                heading: "Description",
                is_amount: false,
            },
            PopupColDef {
                key_template: "frm1702EX:txtPg3Pt6S3I8_{n}Col2",
                heading: "Amount",
                is_amount: true,
            },
        ],
    },
    // 1702MX
    PopupScheduleDef {
        slug: "1702mx-2018c",
        heading: "Schedule 6",
        printed_capacity: 4,
        row_num_base: 3,
        has_total: true,
        columns: &[
            PopupColDef {
                key_template: "frm1702MX:txtPg6Sc6_{n}Col1",
                heading: "Description",
                is_amount: false,
            },
            PopupColDef {
                key_template: "frm1702MX:txtPg6Sc6_{n}Col2",
                heading: "Legal Basis",
                is_amount: false,
            },
            PopupColDef {
                key_template: "frm1702MX:txtPg6Sc6_{n}Col3",
                heading: "Column A",
                is_amount: true,
            },
            PopupColDef {
                key_template: "frm1702MX:txtPg6Sc6_{n}Col4",
                heading: "Column B",
                is_amount: true,
            },
            PopupColDef {
                key_template: "frm1702MX:txtPg6Sc6_{n}Col5",
                heading: "Column C",
                is_amount: true,
            },
            PopupColDef {
                key_template: "frm1702MX:txtPg6Sc6_{n}Col6",
                heading: "Column D",
                is_amount: true,
            },
        ],
    },
    // 1702RT
    PopupScheduleDef {
        slug: "1702rt-2018c",
        heading: "Part IV Item 54",
        printed_capacity: 2,
        row_num_base: 1,
        has_total: true,
        columns: &[
            PopupColDef {
                key_template: "frm1702RT:txtPg2Pt4I54.{n}C1",
                heading: "Description",
                is_amount: false,
            },
            PopupColDef {
                key_template: "frm1702RT:txtPg2Pt4I54.{n}C2",
                heading: "Amount",
                is_amount: true,
            },
        ],
    },
    PopupScheduleDef {
        slug: "1702rt-2018c",
        heading: "Schedule I Item 17i",
        printed_capacity: 6,
        row_num_base: 5,
        has_total: true,
        columns: &[
            PopupColDef {
                key_template: "frm1702RT:txtPg3Sc1I17i.{n}C1",
                heading: "Description",
                is_amount: false,
            },
            PopupColDef {
                key_template: "frm1702RT:txtPg3Sc1I17i.{n}C2",
                heading: "Amount",
                is_amount: true,
            },
        ],
    },
    PopupScheduleDef {
        slug: "1702rt-2018c",
        heading: "Schedule II",
        printed_capacity: 4,
        row_num_base: 3,
        has_total: true,
        columns: &[
            PopupColDef {
                key_template: "frm1702RT:txtPg3Sc2I4.{n}C1",
                heading: "Description",
                is_amount: false,
            },
            PopupColDef {
                key_template: "frm1702RT:txtPg3Sc2I4.{n}C2",
                heading: "Legal Basis",
                is_amount: false,
            },
            PopupColDef {
                key_template: "frm1702RT:txtPg3Sc2I4.{n}C3",
                heading: "Amount",
                is_amount: true,
            },
        ],
    },
    PopupScheduleDef {
        slug: "1702rt-2018c",
        heading: "Schedule V Item 3",
        printed_capacity: 2,
        row_num_base: 1,
        has_total: true,
        columns: &[
            PopupColDef {
                key_template: "frm1702RT:txtPg4Sc5I3.{n}C1",
                heading: "Description",
                is_amount: false,
            },
            PopupColDef {
                key_template: "frm1702RT:txtPg4Sc5I3.{n}C2",
                heading: "Amount",
                is_amount: true,
            },
        ],
    },
    PopupScheduleDef {
        slug: "1702rt-2018c",
        heading: "Schedule V Item 6",
        printed_capacity: 2,
        row_num_base: 1,
        has_total: true,
        columns: &[
            PopupColDef {
                key_template: "frm1702RT:txtPg4Sc5I6.{n}C1",
                heading: "Description",
                is_amount: false,
            },
            PopupColDef {
                key_template: "frm1702RT:txtPg4Sc5I6.{n}C2",
                heading: "Amount",
                is_amount: true,
            },
        ],
    },
    PopupScheduleDef {
        slug: "1702rt-2018c",
        heading: "Schedule V Item 8",
        printed_capacity: 2,
        row_num_base: 1,
        has_total: true,
        columns: &[
            PopupColDef {
                key_template: "frm1702RT:txtPg4Sc5I8.{n}C1",
                heading: "Description",
                is_amount: false,
            },
            PopupColDef {
                key_template: "frm1702RT:txtPg4Sc5I8.{n}C2",
                heading: "Amount",
                is_amount: true,
            },
        ],
    },
];

fn match_template_index(key: &str, template: &str) -> Option<usize> {
    let (prefix, suffix) = template.split_once("{n}")?;
    let rest = key.strip_prefix(prefix)?.strip_suffix(suffix)?;
    if rest.is_empty() || !rest.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    rest.parse::<usize>().ok()
}

fn strip_transform(width: f64, height: f64) -> [f64; 6] {
    page_fit_transform(PAPER_WIDTH_PT, PAPER_HEIGHT_PT, width, height)
        .expect("positive continuation strip geometry")
}

/// WebKit snaps the continuation table's CSS-pixel line boxes to whole
/// device pixels at print scale. In points that is `floor(size * 1.3 * 4/3)`
/// times 0.75, so the 8.6 pt table face has a 10.5 pt line box rather than
/// the unrounded 11.18 pt CSS default.
fn print_line_height(size: f64) -> f64 {
    ((size * 1.3 * 4.0 / 3.0).floor() * 0.75).max(size)
}

fn continuation_baseline_y(face: &str, size: f64, line_height: f64, line_box_top: f64) -> f64 {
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

#[allow(clippy::too_many_arguments)]
fn continuation_text(
    id: impl Into<String>,
    value: impl Into<String>,
    x: f64,
    y: f64,
    w: f64,
    size: f64,
    weight: u16,
    colour: &str,
    align: TextAlign,
) -> TextData {
    TextData {
        source_index: None,
        id: id.into(),
        text: value.into(),
        x,
        y,
        w,
        h: print_line_height(size),
        face: "Arimo".to_string(),
        size,
        weight,
        italic: false,
        colour: colour.to_string(),
        align,
        anchor: TextAnchor::Baseline,
        anchor_y: continuation_baseline_y("Arimo", size, print_line_height(size), y),
        pivot: [w / 2.0, print_line_height(size) / 2.0],
        transform: IDENTITY_MATRIX,
        letter_spacing: 0.0,
        word_spacing: 0.0,
        line_height: print_line_height(size),
        wrap: true,
        clip: false,
        font_fallback: false,
    }
}

#[allow(clippy::too_many_arguments)]
fn continuation_value(
    id: impl Into<String>,
    value: impl Into<String>,
    x: f64,
    y: f64,
    w: f64,
    h: f64,
    size: f64,
    weight: u16,
    colour: &str,
    align: TextAlign,
) -> FilledCell {
    let id = id.into();
    let text = continuation_text(
        format!("{id}-run"),
        value,
        x,
        y,
        w,
        size,
        weight,
        colour,
        align,
    );
    FilledCell {
        cell: CellData {
            id,
            writer_key: String::new(),
            field_name: String::new(),
            field_kind: None,
            x,
            y,
            w,
            h,
            hit_box: None,
            inputs: Vec::new(),
            comb: None,
            comb_slots: Vec::new(),
        },
        runs: vec![FilledTextRun {
            backing: None,
            input_id: None,
            slot_index: None,
            text,
        }],
    }
}

fn border_rect(x: f64, y: f64, w: f64, h: f64) -> RuleData {
    RuleData::Rect(RectRule {
        x,
        y,
        w,
        h,
        fill: String::new(),
        stroke: "#000000".to_string(),
        stroke_width: 0.75,
        matrix: IDENTITY_MATRIX,
    })
}

/// Place a generated table header caption as the browser does for
/// `vertical-align: bottom`: the wrapped line stack ends inside the cell's
/// bottom padding rather than starting at the cell's top padding.
#[allow(clippy::too_many_arguments)]
fn bottom_aligned_header_text(
    id: String,
    value: String,
    x: f64,
    cell_y: f64,
    cell_height: f64,
    w: f64,
    font_size: f64,
    align: TextAlign,
    lines: usize,
) -> TextData {
    let line_height = print_line_height(font_size);
    // Three points of bottom padding plus the collapsed bottom border's
    // three-quarter point frame. The top padding is only spare space once the
    // line stack is bottom-aligned.
    let y = cell_y + cell_height - 3.75 - lines as f64 * line_height;
    let mut text = continuation_text(id, value, x, y, w, font_size, 700, "#000000", align);
    text.h = lines as f64 * line_height;
    text
}

fn emit_schedule_chunk(
    strip: &mut FlowStrip,
    chunk: &ScheduleChunk<'_>,
    slug: &str,
    y: &mut f64,
    schedule_index: usize,
    page: &PageColumnSides,
) {
    let sched = chunk.schedule;
    let rows = chunk.rows;
    let first_row = rows.first().map(|row| row.row_number).unwrap_or(0);
    let last_row = rows.last().map(|row| row.row_number).unwrap_or(0);
    strip.captions.push(continuation_text(
        format!("continuation-schedule-{schedule_index}-heading"),
        format!("{} (continued)", sched.heading),
        28.0,
        *y,
        330.0,
        9.5,
        700,
        "#000000",
        TextAlign::Left,
    ));
    strip.captions.push(continuation_text(
        format!("continuation-schedule-{schedule_index}-rows"),
        format!(
            "Rows {}–{} (continuing after {} printed rows)",
            first_row, last_row, sched.printed_capacity
        ),
        320.0,
        *y + 0.5,
        264.0,
        8.6,
        400,
        "#444444",
        TextAlign::Right,
    ));
    *y += 16.35;

    let wide_table = sched.columns.len() >= 10;
    let (widths, font_size, horizontal_padding) =
        continuation_column_width_estimates(sched, rows, chunk.is_last_chunk_of_schedule, slug);
    let row_x = 28.0;
    let mut col_x = row_x + ROW_NUMBER_COLUMN_PT;
    let header_height = sched
        .columns
        .iter()
        .enumerate()
        .map(|(index, column)| {
            estimated_wrapped_lines(
                &column.heading,
                widths[index],
                font_size,
                horizontal_padding,
                700,
            ) as f64
        })
        .fold(1.0_f64, f64::max)
        * print_line_height(font_size)
        + if wide_table { 4.75 } else { 6.75 };
    let total_width = ROW_NUMBER_COLUMN_PT + widths.iter().sum::<f64>();

    strip
        .rules
        .push(border_rect(row_x, *y, total_width, header_height));
    strip.captions.push(bottom_aligned_header_text(
        format!("continuation-schedule-{schedule_index}-number-heading"),
        "#".to_string(),
        row_x + 1.0,
        *y,
        header_height,
        ROW_NUMBER_COLUMN_PT - 2.0,
        font_size,
        TextAlign::Center,
        1,
    ));
    for (column_index, column) in sched.columns.iter().enumerate() {
        strip
            .rules
            .push(border_rect(col_x, *y, widths[column_index], header_height));
        let heading_lines = estimated_wrapped_lines(
            &column.heading,
            widths[column_index],
            font_size,
            horizontal_padding,
            700,
        );
        strip.captions.push(bottom_aligned_header_text(
            format!("continuation-schedule-{schedule_index}-column-{column_index}"),
            column.heading.clone(),
            col_x + horizontal_padding / 2.0,
            *y,
            header_height,
            (widths[column_index] - horizontal_padding).max(0.1),
            font_size,
            column_side(sched, column_index, page),
            heading_lines,
        ));
        col_x += widths[column_index];
    }
    *y += header_height;

    for (row_index, row) in rows.iter().enumerate() {
        let row_height =
            estimated_schedule_row_height(sched, row, &widths, font_size, horizontal_padding);
        strip
            .rules
            .push(border_rect(row_x, *y, ROW_NUMBER_COLUMN_PT, row_height));
        let row_text_top_padding = if wide_table { 2.0 } else { 3.0 };
        strip.cells.push(continuation_value(
            format!("continuation-s{schedule_index}-r{row_index}-number"),
            row.row_number.to_string(),
            row_x + 1.0,
            *y + row_text_top_padding,
            ROW_NUMBER_COLUMN_PT - 2.0,
            row_height - row_text_top_padding,
            font_size,
            400,
            "#333333",
            TextAlign::Center,
        ));
        col_x = row_x + ROW_NUMBER_COLUMN_PT;
        for (column_index, column) in sched.columns.iter().enumerate() {
            let value = row.values.get(column_index).cloned().unwrap_or_default();
            let display = if column.is_amount {
                parse_amount(&value)
                    .map(|amount| format_amount(amount, slug))
                    .unwrap_or(value)
            } else {
                value
            };
            strip
                .rules
                .push(border_rect(col_x, *y, widths[column_index], row_height));
            let content_width = (widths[column_index] - horizontal_padding).max(0.1);
            let mut cell = continuation_value(
                format!("continuation-s{schedule_index}-r{row_index}-c{column_index}"),
                display,
                col_x + horizontal_padding / 2.0,
                *y + row_text_top_padding,
                content_width,
                row_height - row_text_top_padding,
                font_size,
                400,
                "#000000",
                column_side(sched, column_index, page),
            );
            cell.cell.writer_key = row.keys.get(column_index).cloned().unwrap_or_default();
            strip.cells.push(cell);
            col_x += widths[column_index];
        }
        *y += row_height;
    }

    if chunk.is_last_chunk_of_schedule
        && sched.has_total
        && sched.columns.iter().any(|column| column.subtotal.is_some())
    {
        let label_column = sched
            .columns
            .iter()
            .position(|column| column.subtotal.is_none());
        let label_lines = label_column
            .map(|index| {
                estimated_wrapped_lines(
                    "Subtotal (additional rows)",
                    widths[index],
                    font_size,
                    SUBTOTAL_HORIZONTAL_PADDING_PT,
                    700,
                )
            })
            .unwrap_or(1);
        let subtotal_height = label_lines as f64 * print_line_height(font_size) + 7.75;
        strip.rules.push(border_rect(
            row_x,
            *y,
            ROW_NUMBER_COLUMN_PT,
            subtotal_height,
        ));
        col_x = row_x + ROW_NUMBER_COLUMN_PT;
        let mut labeled = false;
        for (column_index, column) in sched.columns.iter().enumerate() {
            strip.rules.push(border_rect(
                col_x,
                *y,
                widths[column_index],
                subtotal_height,
            ));
            if let Some(subtotal) = &column.subtotal {
                strip.cells.push(continuation_value(
                    format!("continuation-s{schedule_index}-subtotal-c{column_index}"),
                    subtotal.clone(),
                    col_x + SUBTOTAL_HORIZONTAL_PADDING_PT / 2.0,
                    *y + 3.0,
                    (widths[column_index] - SUBTOTAL_HORIZONTAL_PADDING_PT).max(0.1),
                    subtotal_height - 3.0,
                    font_size,
                    700,
                    "#000000",
                    TextAlign::Right,
                ));
            } else if !labeled {
                labeled = true;
                strip.captions.push(continuation_text(
                    format!("continuation-s{schedule_index}-subtotal-label"),
                    "Subtotal (additional rows)",
                    col_x + SUBTOTAL_HORIZONTAL_PADDING_PT / 2.0,
                    *y + 3.0,
                    (widths[column_index] - SUBTOTAL_HORIZONTAL_PADDING_PT).max(0.1),
                    font_size,
                    700,
                    "#000000",
                    TextAlign::Left,
                ));
            }
            col_x += widths[column_index];
        }
        *y += subtotal_height;
    }
    *y += 14.0;
}

fn continuation_content_bottom_y(data: &SheetData, width: f64, height: f64) -> f64 {
    data.papers
        .iter()
        .filter(|paper| paper.width > 0.0 && paper.height > 0.0)
        .filter_map(|paper| {
            crate::flow::strip_content_bottom_y(paper.content_bottom, width, height)
        })
        .min_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal))
        .unwrap_or(height - CONTINUATION_PAGE_VERTICAL_PADDING_PT / 2.0)
}

/// Render the plain continuation flow pages for `report` and the truncated
/// entries. Pagination and text content follow the HTML continuation engine;
/// geometry is the geometric equivalent of its fixed A4 table layout.
pub fn plain_continuation_strips(
    data: &SheetData,
    fields: &BTreeMap<String, String>,
    report: &OverflowReport,
    truncated_entries: &[TruncatedEntry],
    width: f64,
    height: f64,
) -> Result<Vec<FlowStrip>, String> {
    let page_sides = if report.schedules.is_empty() {
        PageColumnSides::default()
    } else {
        crate::fill::page_column_sides(data, fields)
    };
    plain_continuation_strips_beside(
        data,
        fields,
        report,
        truncated_entries,
        width,
        height,
        &page_sides,
    )
}

/// The plain extra sheets of a draft, each schedule column on the side
/// `page_sides` read for it from the form's own filled pages.
pub(crate) fn plain_continuation_strips_beside(
    data: &SheetData,
    fields: &BTreeMap<String, String>,
    report: &OverflowReport,
    truncated_entries: &[TruncatedEntry],
    width: f64,
    height: f64,
    page_sides: &PageColumnSides,
) -> Result<Vec<FlowStrip>, String> {
    let named = with_rows_named(listed_once(truncated_entries), &joined_writer_keys(data));
    let truncated_entries: Vec<&TruncatedEntry> = named.iter().collect();
    if report.is_empty() && truncated_entries.is_empty() {
        return Ok(Vec::new());
    }
    let slug = data.slug.as_str();
    let meta = extract_header_meta(slug, fields);
    let content_bottom_y = continuation_content_bottom_y(data, width, height);
    let page_body_budget = content_bottom_y
        - CONTINUATION_PAGE_VERTICAL_PADDING_PT / 2.0
        - CONTINUATION_HEADER_HEIGHT_PT
        - CONTINUATION_BOTTOM_SAFETY_PT;
    let pages = paginate_plain_pages(
        &report.schedules,
        &truncated_entries,
        MAX_ROWS_PER_PAGE,
        page_body_budget,
        slug,
    );
    let total_pages = pages.len();
    let mut out = Vec::new();

    for (page_index, page) in pages.iter().enumerate() {
        let page_number = page_index + 1;
        let sheet_label = if total_pages == 1 {
            "Additional sheet".to_string()
        } else {
            format!("Additional sheet ({page_number} of {total_pages})")
        };
        let transform = strip_transform(width, height);
        let mut strip = FlowStrip {
            kind: FlowStripKind::Continuation,
            id: if page_index == 0 {
                "page-continuation".to_string()
            } else {
                format!("page-continuation-{page_number}")
            },
            placement: FlowPlacement::Page,
            width,
            height,
            transform,
            clip: writer_visible_clip_rect(transform),
            rules: Vec::new(),
            captions: Vec::new(),
            cells: Vec::new(),
        };

        strip.captions.push(continuation_text(
            format!("continuation-p{page_number}-form-number"),
            meta.form_number.clone(),
            28.0,
            24.0,
            330.0,
            11.0,
            700,
            "#000000",
            TextAlign::Left,
        ));
        let mut sheet_label_text = continuation_text(
            format!("continuation-p{page_number}-sheet-label"),
            sheet_label.to_uppercase(),
            330.0,
            26.25,
            254.0,
            9.0,
            700,
            "#000000",
            TextAlign::Right,
        );
        sheet_label_text.letter_spacing = 0.4;
        strip.captions.push(sheet_label_text);
        let form_title_y = 24.0 + print_line_height(11.0) + 2.0;
        if !meta.form_title.is_empty() {
            strip.captions.push(continuation_text(
                format!("continuation-p{page_number}-form-title"),
                meta.form_title.clone(),
                28.0,
                form_title_y,
                556.0,
                8.5,
                400,
                "#222222",
                TextAlign::Left,
            ));
        }
        let mut metadata_top = form_title_y + print_line_height(8.5) + 8.0;
        if !page.truncated_entries.is_empty() {
            let note_y = form_title_y + print_line_height(8.5) + 3.0;
            strip.captions.push(continuation_text(
                format!("continuation-p{page_number}-truncated-note"),
                "Entries shortened with \"...\" on the form are printed in full below.",
                28.0,
                note_y,
                556.0,
                7.5,
                400,
                "#444444",
                TextAlign::Left,
            ));
            metadata_top = note_y + print_line_height(7.5) + 8.0;
        }
        let metadata_text_y = metadata_top + 2.0;
        // The HTML metadata row bolds only the labels. Keeping label and value
        // in separate runs matters because static bold Arimo has wider advances
        // than regular Arimo; one regular run would place every metadata value
        // several points too far left.
        let tin_label = "TIN:";
        let tin_label_w = arimo_width_pt_weight(tin_label, 8.0, 700);
        let metadata_space_w = arimo_width_pt(" ", 8.0);
        strip.captions.push(continuation_text(
            format!("continuation-p{page_number}-tin-label"),
            tin_label,
            28.0,
            metadata_text_y,
            120.0,
            8.0,
            700,
            "#444444",
            TextAlign::Left,
        ));
        let tin_value_x = 28.0 + tin_label_w + metadata_space_w;
        strip.cells.push(continuation_value(
            format!("continuation-p{page_number}-tin"),
            meta.tin.clone(),
            tin_value_x,
            metadata_text_y,
            156.0 - (tin_value_x - 28.0),
            10.4,
            8.0,
            400,
            "#000000",
            TextAlign::Left,
        ));
        let taxpayer_label = "Taxpayer's Name:";
        let taxpayer_label_w = arimo_width_pt_weight(taxpayer_label, 8.0, 700);
        strip.captions.push(continuation_text(
            format!("continuation-p{page_number}-taxpayer-label"),
            taxpayer_label,
            184.0,
            metadata_text_y,
            180.0,
            8.0,
            700,
            "#444444",
            TextAlign::Left,
        ));
        let taxpayer_value_x = 184.0 + taxpayer_label_w + metadata_space_w;
        strip.cells.push(continuation_value(
            format!("continuation-p{page_number}-taxpayer"),
            meta.taxpayer_name.clone(),
            taxpayer_value_x,
            metadata_text_y,
            256.0 - (taxpayer_value_x - 184.0),
            10.4,
            8.0,
            400,
            "#000000",
            TextAlign::Left,
        ));
        if let Some((label, value)) = &meta.period {
            let period_label = format!("{label}:");
            let period_label_w = arimo_width_pt_weight(&period_label, 8.0, 700);
            let value_w = arimo_width_pt(value, 8.0);
            let right = 440.0 + 144.0;
            let value_x = right - value_w;
            let label_x = value_x - metadata_space_w - period_label_w;
            strip.captions.push(continuation_text(
                format!("continuation-p{page_number}-period-label"),
                period_label,
                label_x,
                metadata_text_y,
                (right - label_x).max(1.0),
                8.0,
                700,
                "#444444",
                TextAlign::Left,
            ));
            strip.cells.push(continuation_value(
                format!("continuation-p{page_number}-period"),
                value.clone(),
                440.0,
                metadata_text_y,
                144.0,
                10.4,
                8.0,
                400,
                "#000000",
                TextAlign::Right,
            ));
        }
        let metadata_table_height = print_line_height(8.0) + 4.0;
        let header_rule_y = metadata_top + metadata_table_height + 8.0 + 0.75;
        strip.rules.push(RuleData::Path(crate::model::PathRule {
            d: format!("M 28 {header_rule_y} L 584 {header_rule_y}"),
            fill: String::new(),
            stroke: "#000000".to_string(),
            stroke_width: 1.5,
            fill_rule: String::new(),
            matrix: IDENTITY_MATRIX,
        }));

        // WebKit leaves one device pixel after the header rule in print.
        let mut y = metadata_top + metadata_table_height + 8.0 + 1.5 + 12.0 + 0.75;
        for (schedule_index, chunk) in page.schedule_chunks.iter().enumerate() {
            emit_schedule_chunk(&mut strip, chunk, slug, &mut y, schedule_index, page_sides);
        }

        if !page.truncated_entries.is_empty() {
            let section_heading = if page.truncated_is_continuation {
                "Entries continued from the form (continued)"
            } else {
                "Entries continued from the form"
            };
            strip.captions.push(continuation_text(
                format!("continuation-p{page_number}-truncated-heading"),
                section_heading,
                28.0,
                y,
                330.0,
                9.5,
                700,
                "#000000",
                TextAlign::Left,
            ));
            strip.captions.push(continuation_text(
                format!("continuation-p{page_number}-truncated-subheading"),
                "Full text of entries shortened with \"...\" on the form",
                320.0,
                y + 0.5,
                264.0,
                8.6,
                400,
                "#444444",
                TextAlign::Right,
            ));
            y += 16.35;
            let widths = [
                TRUNCATED_PAGE_COLUMN_PT,
                TRUNCATED_LABEL_COLUMN_PT,
                TRUNCATED_FULL_ENTRY_COLUMN_PT,
            ];
            let headings = ["Page", "Item / Field", "Full Entry"];
            let header_height = print_line_height(TRUNCATED_ENTRY_FONT_PT) + 6.75;
            let mut x = 28.0;
            for (column_index, (width, heading)) in widths.iter().zip(headings).enumerate() {
                strip.rules.push(border_rect(x, y, *width, header_height));
                strip.captions.push(continuation_text(
                    format!("continuation-p{page_number}-truncated-column-{column_index}"),
                    heading,
                    x + 4.0,
                    y + 3.0,
                    width - 8.0,
                    TRUNCATED_ENTRY_FONT_PT,
                    700,
                    "#000000",
                    if column_index == 0 {
                        TextAlign::Center
                    } else {
                        TextAlign::Left
                    },
                ));
                x += width;
            }
            y += header_height;
            for (entry_index, entry) in page.truncated_entries.iter().enumerate() {
                let row_height = truncated_entry_row_height(entry);
                let values = [
                    format!("Page {}", entry.page_number),
                    entry.label.clone(),
                    entry.original_text.clone(),
                ];
                x = 28.0;
                for (column_index, (width, value)) in widths.iter().zip(values).enumerate() {
                    strip.rules.push(border_rect(x, y, *width, row_height));
                    let mut cell = continuation_value(
                        format!(
                            "continuation-p{page_number}-truncated-r{entry_index}-c{column_index}"
                        ),
                        value,
                        x + 4.0,
                        y + 3.0,
                        width - 8.0,
                        row_height - 3.0,
                        TRUNCATED_ENTRY_FONT_PT,
                        if column_index == 1 {
                            TRUNCATED_LABEL_WEIGHT
                        } else {
                            400
                        },
                        if column_index == 0 {
                            "#333333"
                        } else {
                            "#000000"
                        },
                        if column_index == 0 {
                            TextAlign::Center
                        } else {
                            TextAlign::Left
                        },
                    );
                    if column_index > 0
                        && let Some(run) = cell.runs.first_mut()
                    {
                        run.text.h = row_height - 3.0;
                        run.text.pivot[1] = run.text.h / 2.0;
                    }
                    strip.cells.push(cell);
                    x += width;
                }
                y += row_height;
            }
        }
        out.push(strip);
    }
    Ok(out)
}

/// Detect and render every plain continuation page for one draft.
pub fn continuation_strips(
    data: &SheetData,
    fields: &BTreeMap<String, String>,
    truncated_entries: &[TruncatedEntry],
    width: f64,
    height: f64,
) -> Result<Vec<FlowStrip>, String> {
    let report = detect_overflow(data, fields)?;
    plain_continuation_strips(data, fields, &report, truncated_entries, width, height)
}

/// Whether the explicit runtime-row continuation registry prints this writer key.
/// These keys have no box on the fixed official sheet precisely because they are
/// runtime-added rows; their printed home is the continuation sheet.
pub fn continuation_covers_key(slug: &str, key: &str) -> bool {
    POPUP_SCHEDULES.iter().any(|def| {
        def.slug == slug
            && def.columns.iter().any(|col| {
                match_template_index(key, col.key_template)
                    .is_some_and(|n| def.row_num_base + n > def.printed_capacity)
            })
    })
}

/// Whether the form's page prints a registry entry's rows up to its printed
/// capacity from the entry's own key templates (2200M, 2200P, 2200S). A key of
/// such a row that the page leaves out (2200M prints A and B only on some of
/// its first ten rows) is no extra row.
pub(crate) fn page_prints_registry_rows(slug: &str) -> bool {
    matches!(slug, "2200m-2018" | "2200p-2020" | "2200s-2018")
}

fn detect_popup_overflow(
    slug: &str,
    fields: &BTreeMap<String, String>,
    unprinted: &BTreeSet<String>,
) -> Vec<OverflowSchedule> {
    let mut out = Vec::new();
    for def in POPUP_SCHEDULES {
        if def.slug != slug {
            continue;
        }
        let mut indices: BTreeSet<usize> = BTreeSet::new();
        for col in def.columns {
            for key in unprinted {
                if let Some(n) = match_template_index(key, col.key_template) {
                    indices.insert(n);
                }
            }
        }
        if indices.is_empty() {
            continue;
        }
        let mut rows = Vec::new();
        let mut col_sums: Vec<f64> = vec![0.0; def.columns.len()];
        let mut col_has_numeric: Vec<bool> = vec![false; def.columns.len()];
        for n in indices {
            if page_prints_registry_rows(slug) && def.row_num_base + n <= def.printed_capacity {
                continue;
            }
            let mut values = Vec::with_capacity(def.columns.len());
            let mut keys = Vec::with_capacity(def.columns.len());
            let mut has_meaningful = false;
            for col in def.columns {
                let key = col.key_template.replace("{n}", &n.to_string());
                let val = fields
                    .get(&key)
                    .map(|s| s.trim().to_string())
                    .unwrap_or_default();
                if is_meaningful_cell(&val) {
                    has_meaningful = true;
                }
                values.push(val);
                keys.push(key);
            }
            if !has_meaningful {
                continue;
            }
            for (ci, (col, val)) in def.columns.iter().zip(values.iter()).enumerate() {
                if col.is_amount
                    && let Some(num) = parse_amount(val)
                {
                    col_sums[ci] += num;
                    col_has_numeric[ci] = true;
                }
            }
            rows.push(OverflowRow {
                row_number: def.row_num_base + n,
                values,
                keys,
            });
        }
        if rows.is_empty() {
            continue;
        }
        let columns = def
            .columns
            .iter()
            .enumerate()
            .map(|(ci, col)| {
                let subtotal = if def.has_total && col.is_amount && col_has_numeric[ci] {
                    Some(format_amount(col_sums[ci], slug))
                } else {
                    None
                };
                OverflowColumn {
                    heading: col.heading.to_string(),
                    is_amount: col.is_amount,
                    subtotal,
                }
            })
            .collect();
        out.push(OverflowSchedule {
            heading: def.heading.to_string(),
            printed_capacity: def.printed_capacity,
            columns,
            rows,
            has_total: def.has_total,
        });
    }
    out
}

fn strip_trailing_word_ci<'a>(s: &'a str, word: &str) -> &'a str {
    let lower = s.to_ascii_lowercase();
    if lower.ends_with(word) {
        let cut = s.len() - word.len();
        if cut == 0 || s.as_bytes()[cut - 1].is_ascii_whitespace() {
            return s[..cut].trim_end();
        }
    }
    s
}

fn infer_is_amount(heading: &str, stem: &str) -> bool {
    let h = heading.to_ascii_lowercase();
    let s = stem.to_ascii_lowercase();

    // Non-amount columns even if they contain words like "tax" or "no."
    if h.contains("declaration")
        || h.contains("tax rate")
        || h.ends_with("rate")
        || h.contains("area")
        || h.contains("tin")
        || h.contains("atc")
        || h.contains("seq")
        || h.contains("oct/")
        || h.contains("tct/")
        || h.contains("cert")
        || h.contains("no. of shares")
        || h.contains("life")
        || s.contains("rate")
        || s.contains("area")
        || s.contains("taxdec")
        || s.contains("tin")
        || s.contains("atc")
    {
        return false;
    }

    h.contains("amount")
        || h.contains("fair market")
        || h.contains("fmv")
        || h.contains("value")
        || h.contains("sub-total")
        || h.contains("subtotal")
        || h.contains("total")
        || h.contains("withheld")
        || h.contains("tax due")
        || h.contains("tax paid")
        || h.contains("dst paid")
        || h.contains("tax base")
        || h.contains("input tax")
        || h.contains("exclusive")
        || h.contains("conjugal")
        || h.contains("deduction")
        || h.contains("price")
        || h.contains("cost")
        || h.contains("sales")
        || h.contains("purchases")
        || s.contains("fmv")
        || s.contains("amount")
        || s.contains("withheld")
        || s.contains("taxdue")
        || s.contains("dstpaid")
        || s.contains("parval")
}

fn is_meaningful_cell(val: &str) -> bool {
    let t = val.trim();
    if t.is_empty() || t == "-" || t == "false" {
        return false;
    }
    if let Some(n) = parse_amount(t) {
        return n.abs() > 0.000_001;
    }
    true
}

pub(crate) fn parse_amount(val: &str) -> Option<f64> {
    let cleaned: String = val
        .trim()
        .chars()
        .filter(|c| *c != ',' && *c != ' ' && *c != '₱')
        .collect();
    if cleaned.is_empty() {
        return None;
    }
    cleaned.parse::<f64>().ok()
}

/// A column total, grouped, with a negative in the form's official
/// [`frozen_html::NegativeStyle`] (brackets on 1702MX, 1702RT and 1707A,
/// a minus elsewhere).
pub(crate) fn format_amount(value: f64, slug: &str) -> String {
    let negative = value < -0.005;
    let abs = value.abs();
    let formatted = format!("{abs:.2}");
    let (whole, frac) = formatted.split_once('.').unwrap_or((&formatted, "00"));
    let mut with_commas = String::with_capacity(whole.len() + whole.len() / 3);
    for (i, ch) in whole.chars().rev().enumerate() {
        if i > 0 && i % 3 == 0 {
            with_commas.push(',');
        }
        with_commas.push(ch);
    }
    let whole_grouped: String = with_commas.chars().rev().collect();
    if negative {
        if ["1702mx-2018c", "1702rt-2018c", "1707a-2021"].contains(&slug) {
            format!("({whole_grouped}.{frac})")
        } else {
            format!("-{whole_grouped}.{frac}")
        }
    } else {
        format!("{whole_grouped}.{frac}")
    }
}

struct HeaderMeta {
    form_number: String,
    form_title: String,
    tin: String,
    taxpayer_name: String,
    period: Option<(&'static str, String)>,
}

pub struct HeaderMetaPub {
    pub tin: String,
    pub taxpayer_name: String,
    pub period: String,
}

impl fmt::Debug for HeaderMetaPub {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("HeaderMetaPub")
            .field("tin", &crate::model::RedactedText(&self.tin))
            .field(
                "taxpayer_name",
                &crate::model::RedactedText(&self.taxpayer_name),
            )
            .field("period", &crate::model::RedactedText(&self.period))
            .finish()
    }
}

pub fn extract_header_meta_pub(slug: &str, fields: &BTreeMap<String, String>) -> HeaderMetaPub {
    let m = extract_header_meta(slug, fields);
    HeaderMetaPub {
        tin: m.tin,
        taxpayer_name: m.taxpayer_name,
        period: m.period.map(|(_, v)| v).unwrap_or_default(),
    }
}

fn registry_form_title(code: &str) -> &'static str {
    let compact = code
        .trim()
        .to_ascii_uppercase()
        .chars()
        .filter(|ch| ch.is_ascii_alphanumeric())
        .collect::<String>();
    match compact.as_str() {
        "0605" => "Payment Form",
        "1905" => "Application for Registration Information Update / Correction / Cancellation",
        "1600" => "Monthly Remittance Return of VAT and Other Percentage Taxes Withheld",
        "1600PT" => "Monthly Remittance Return of Other Percentage Taxes Withheld",
        "1600VT" => "Monthly Remittance Return of Value-Added Tax Withheld",
        "1600WP" => "Remittance Return of Percentage Tax on Winnings and Prizes",
        "1601C" => "Monthly Remittance Return of Income Taxes Withheld on Compensation",
        "1601E" => "Monthly Remittance Return of Creditable Income Taxes Withheld (Expanded)",
        "1601F" => "Monthly Remittance Return of Final Income Tax Withheld",
        "0619F" => "Monthly Remittance Form for Final Income Taxes Withheld",
        "2307" => "Certificate of Creditable Tax Withheld at Source",
        "1601FQ" => "Quarterly Remittance Return of Final Income Taxes Withheld",
        "1602" => "Monthly Remittance Return of Final Income Taxes Withheld",
        "1602Q" => {
            "Quarterly Remittance Return of Final Taxes Withheld on Interest Paid on Deposits and Yield on Deposit Substitutes / Trusts / Etc."
        }
        "1603" => "Quarterly Remittance Return of Final Income Taxes Withheld",
        "1603Q" => {
            "Quarterly Remittance Return of Final Income Taxes Withheld on Fringe Benefits Paid to Employees Other Than Rank and File"
        }
        "1604C" => "Annual Information Return of Income Taxes Withheld on Compensation",
        "1604F" => {
            "Annual Information Return of Income Payments Subjected to Final Withholding Taxes"
        }
        "1604CF" => {
            "Annual Information Return of Income Taxes Withheld on Compensation and Final Withholding Taxes (pre-2018)"
        }
        "1604E" => "Annual Information Return of Creditable Income Taxes Withheld",
        "1606" => {
            "Withholding Tax Remittance Return for Onerous Transfer of Real Property Other Than Capital Asset (Including Taxable and Exempt)"
        }
        "0620" => {
            "Monthly Remittance Form of Tax Withheld on the Amount Withdrawn from the Decedent's Deposit Account"
        }
        "2316" => "Certificate of Compensation Payment / Tax Withheld",
        "1700" => "Annual Income Tax Return (Purely Compensation)",
        "1701Q" => "Quarterly Income Tax Return for Individuals, Estates and Trusts",
        "1701" => "Annual Income Tax Return for Individuals, Estates and Trusts",
        "1701A" => "Annual Income Tax Return (8% / OSD)",
        "1702Q" => "Quarterly Income Tax Return for Corporations, Partnerships and Cooperatives",
        "1702" => "Annual Income Tax Return for Corporations, Partnerships and Cooperatives",
        "1702RT" => "Annual Income Tax Return — Regular Taxable",
        "1702EX" => "Annual Income Tax Return — Tax-Exempt",
        "1702MX" => "Annual Income Tax Return — Mixed Income",
        "1704" => "Improperly Accumulated Earnings Tax Return",
        "2550M" => "Monthly Value-Added Tax Declaration",
        "2550Q" => "Quarterly Value-Added Tax Return",
        "2551Q" => "Quarterly Percentage Tax Return",
        "2551M" => "Monthly Percentage Tax Return",
        "2552" => "Percentage Tax Return on Transactions Involving Shares of Stock",
        "2553" => "Percentage Tax Payable Under Special Laws",
        "2000" => "Documentary Stamp Tax Declaration/Return",
        "2000OT" => "Documentary Stamp Tax Declaration/Return (One-Time Transactions)",
        "2200A" => "Excise Tax Return for Alcohol Products",
        "2200AN" => "Excise Tax Return for Automobiles and Non-Essential Goods",
        "2200M" => "Excise Tax Return for Mineral Products",
        "2200P" => "Excise Tax Return for Petroleum Products",
        "2200T" => "Excise Tax Return for Tobacco Products",
        "2200C" => "Excise Tax Return for Cosmetic Procedures",
        "2200S" => "Excise Tax Return for Sweetened Beverages",
        "0619E" => "Monthly Remittance Form for Creditable Income Taxes Withheld (Expanded)",
        "1601EQ" => "Quarterly Remittance Return of Creditable Income Taxes Withheld (Expanded)",
        "1701MS" => "Annual Income Tax Return for Micro and Small Taxpayers",
        "1706" => "Capital Gains Tax Return (Real Properties)",
        "1707" => {
            "Capital Gains Tax Return (For Onerous Transfer of Shares of Stock Not Traded Through the Local Stock Exchange)"
        }
        "1707A" => "Annual Capital Gains Tax Return (Shares of Stock Not Traded)",
        "1800" => "Donor's Tax Return",
        "1801" => "Estate Tax Return",
        _ => "",
    }
}

fn extract_header_meta(slug: &str, fields: &BTreeMap<String, String>) -> HeaderMeta {
    let raw_code = slug_to_form_code(slug);
    let form_number = format!("BIR Form No. {raw_code}");
    let form_title = registry_form_title(&raw_code).to_string();

    let tin = extract_tin(fields);
    let taxpayer_name = extract_taxpayer_name(fields);

    let period = extract_return_period(slug, fields);

    HeaderMeta {
        form_number,
        form_title,
        tin,
        taxpayer_name,
        period,
    }
}

fn slug_to_form_code(slug: &str) -> String {
    // Strip trailing -YYYY or -YYYYc revision suffix
    let base = match slug.rfind('-') {
        Some(i) if slug[i + 1..].chars().take(4).all(|c| c.is_ascii_digit()) => &slug[..i],
        _ => slug,
    };
    let upper = base.to_ascii_uppercase();
    // Normalize known slug variants like "2000-DST" -> "2000"
    upper.strip_suffix("-DST").unwrap_or(&upper).to_string()
}

fn extract_tin(fields: &BTreeMap<String, String>) -> String {
    let br = first_top_level_digits_ci(
        fields,
        &[
            "txtBranchCode",
            "branchCode",
            "branchCode_1",
            "txtTIN4",
            "txtPg1TIN4",
            "txtBranch",
            "txtPg1I4BranchCode",
            "txtPg1Pt1I6BranchCode",
            "txtPg1Pt1I6TINC4",
            "BranchMaskP1",
            "txtI5BranchCode",
            "txtBranchCode1",
        ],
        5,
    )
    .unwrap_or_default();

    let mut nine_digit_fallback: Option<String> = None;
    for derived_key in [
        "derived:tin",
        "derived:tin_digits",
        "derived:tp_tin",
        "derived:seller_tin",
        "derived:buyer_tin",
    ] {
        if let Some(d) = fields.get(derived_key).filter(|v| !v.trim().is_empty()) {
            let digits: String = d.chars().filter(char::is_ascii_digit).collect();
            if digits.len() >= 12 {
                return format_tin_digits(&digits);
            }
            if digits.len() == 9 {
                let base = format!("{}-{}-{}", &digits[0..3], &digits[3..6], &digits[6..9]);
                if !br.is_empty() {
                    return format!("{base}-{br}");
                }
                if nine_digit_fallback.is_none() {
                    nine_digit_fallback = Some(base);
                }
            }
        }
    }
    let t1 = first_top_level_digits_ci(
        fields,
        &[
            "txtTIN1",
            "txtPg1TIN1",
            "tinA",
            "txtPg1I4TIN1",
            "txtPg1Pt1I6TINC1",
            "txtPg1I6SellerTIN0",
            "txtI5TIN1",
        ],
        3,
    )
    .unwrap_or_default();
    let t2 = first_top_level_digits_ci(
        fields,
        &[
            "txtTIN2",
            "txtPg1TIN2",
            "tinB",
            "txtPg1I4TIN2",
            "txtPg1Pt1I6TINC2",
            "txtPg1I6SellerTIN1",
            "txtI5TIN2",
        ],
        3,
    )
    .unwrap_or_default();
    let t3 = first_top_level_digits_ci(
        fields,
        &[
            "txtTIN3",
            "txtPg1TIN3",
            "tinC",
            "txtPg1I4TIN3",
            "txtPg1Pt1I6TINC3",
            "txtPg1I6SellerTIN2",
            "txtI5TIN3",
        ],
        3,
    )
    .unwrap_or_default();
    if !t1.is_empty() && !t2.is_empty() && !t3.is_empty() {
        if br.is_empty() {
            return format!("{t1}-{t2}-{t3}");
        }
        return format!("{t1}-{t2}-{t3}-{br}");
    }
    nine_digit_fallback.unwrap_or_else(|| "—".to_string())
}

/// Match a top-level filer TIN or branch-code key (`key` has at most one `:`
/// namespace separator, excluding schedule/row keys like `frm1600WP:dtSched:txtTin1`
/// or `frmDummy:sched1:txtTIN1`) whose trimmed value is `1..=max_digits` ASCII digits.
fn first_top_level_digits_ci(
    fields: &BTreeMap<String, String>,
    suffixes: &[&str],
    max_digits: usize,
) -> Option<String> {
    for suffix in suffixes {
        for (key, value) in fields {
            if key.matches(':').count() > 1 {
                continue;
            }
            let tail = key.rsplit(':').next().unwrap_or(key);
            if tail.eq_ignore_ascii_case(suffix) {
                let trimmed = value.trim();
                if !trimmed.is_empty()
                    && trimmed.len() <= max_digits
                    && trimmed.chars().all(|c| c.is_ascii_digit())
                {
                    return Some(trimmed.to_string());
                }
            }
        }
    }
    None
}

fn first_matching_field_ci(fields: &BTreeMap<String, String>, suffixes: &[&str]) -> Option<String> {
    for suffix in suffixes {
        for (key, value) in fields {
            let tail = key.rsplit(':').next().unwrap_or(key);
            if tail.eq_ignore_ascii_case(suffix) {
                let trimmed = value.trim();
                if !trimmed.is_empty() {
                    return Some(trimmed.to_string());
                }
            }
        }
    }
    None
}

fn join_matching_fields_ci(fields: &BTreeMap<String, String>, suffixes: &[&str]) -> Option<String> {
    let mut parts = Vec::new();
    for suffix in suffixes {
        if let Some(val) = first_matching_field_ci(fields, &[suffix]) {
            parts.push(val);
        }
    }
    if parts.is_empty() {
        None
    } else {
        Some(parts.join(" "))
    }
}

fn extract_taxpayer_name(fields: &BTreeMap<String, String>) -> String {
    // Single-field taxpayer / seller / withholding-agent / donor / estate name keys across all 43 forms.
    if let Some(name) = first_matching_field_ci(
        fields,
        &[
            "txtTaxpayerName",
            "registeredName",
            "taxpayerName",
            "txtDonorName",
            "txtAgentName",
            "txtWithholdingAgentName",
            "txtPg1Pt1I7WithholdingAgentsName",
            "txtWthhldngAgntsNme",
            "txtSellerName",
            "txtPg1I7TaxpayerName",
            "txtPg1I8TaxpayerName",
            "txtTaxpayerNo8a",
            "txtI8RegisteredName",
            "registeredName_1",
            "txtPg1Pt1I7RegisteredName",
            "txtPg1Pt1I6RegisteredName",
            "txtPg1Pt1I6Name",
            "txtTPName",
        ],
    ) {
        return name;
    }
    // Multi-line / split name keys (1702MX, 1702RT, 1707, 1702EX, 1702Q).
    for group in [
        &[
            "txtPg1Pt1I9RegisteredName",
            "txtPg1Pt1I9RegisteredName2",
            "txtPg1Pt1I9RegisteredName3",
        ][..],
        &["txtPg1Pt1I8Name1", "txtPg1Pt1I8Name2", "txtPg1Pt1I8Name3"][..],
        &[
            "txtPg1I6SellerName0",
            "txtPg1I6SellerName1",
            "txtPg1I6SellerName2",
        ][..],
        &["name_line1", "name_line2", "name_line3"][..],
    ] {
        if let Some(joined) = join_matching_fields_ci(fields, group) {
            return joined;
        }
    }
    "—".to_string()
}

fn format_tin_digits(raw: &str) -> String {
    let digits: String = raw.chars().filter(|c| c.is_ascii_digit()).collect();
    if digits.len() >= 12 {
        format!(
            "{}-{}-{}-{}",
            &digits[0..3],
            &digits[3..6],
            &digits[6..9],
            &digits[9..]
        )
    } else if digits.len() == 9 {
        format!("{}-{}-{}", &digits[0..3], &digits[3..6], &digits[6..9])
    } else {
        raw.trim().to_string()
    }
}

fn period_header_label(slug: &str) -> &'static str {
    let s = slug.to_ascii_lowercase();
    if s.starts_with("2000-ot")
        || s.starts_with("1606")
        || s.starts_with("1706")
        || s.starts_with("1707-")
        || s.starts_with("2552")
    {
        "Date of Transaction"
    } else if s.starts_with("1800") {
        "Date of Donation"
    } else if s.starts_with("1801") {
        "Date of Death"
    } else if s.starts_with("1600wp") {
        "Date of Withholding"
    } else if s.starts_with("1707a") {
        "Year Ended"
    } else if s.starts_with("2200") {
        "Date"
    } else {
        "Return Period"
    }
}

fn is_valid_date_part(val: &str) -> bool {
    let t = val.trim();
    !t.is_empty() && !t.chars().all(|c| c == '0')
}

fn extract_return_period(
    slug: &str,
    fields: &BTreeMap<String, String>,
) -> Option<(&'static str, String)> {
    let label = period_header_label(slug);
    // 1. Explicit date (transaction date / date of donation / date of withholding)
    if let Some(d) = fields
        .get("derived:from_date")
        .filter(|v| is_valid_date_part(v))
    {
        return Some((label, format_mmddyyyy(d)));
    }
    let m = first_matching_field(
        fields,
        &[
            "txtDateMonth",
            "DateWithholdingMonth",
            "txtPg1I1Month",
            "ddlPg1I2Date",
            "txtMonth1",
            "txtMonth",
            "rtnMonth",
        ],
    )
    .filter(|v| is_valid_date_part(v));
    let d = first_matching_field(
        fields,
        &[
            "txtDateDay",
            "DateWithholdingDay",
            "txtPg1I1Day",
            "txtDay",
            "txtDate",
        ],
    )
    .filter(|v| is_valid_date_part(v));
    let y = first_matching_field(
        fields,
        &[
            "txtDateYear",
            "DateWithholdingYear",
            "txtPg1I1Year",
            "txtPg1I2YearEnd",
            "txtYear",
            "txtForYr",
            "rtnYear",
            "txtYearEnded",
        ],
    )
    .filter(|v| is_valid_date_part(v));

    if let (Some(mm), Some(dd), Some(yyyy)) = (&m, &d, &y) {
        return Some((label, format!("{mm}/{dd}/{yyyy}")));
    }
    if let (Some(mm), Some(yyyy)) = (&m, &y) {
        return Some((label, format!("{mm}/{yyyy}")));
    }
    if let Some(yyyy) = y {
        return Some((label, yyyy));
    }
    None
}

fn format_mmddyyyy(raw: &str) -> String {
    let digits: String = raw.chars().filter(|c| c.is_ascii_digit()).collect();
    if digits.len() == 8 {
        format!("{}/{}/{}", &digits[0..2], &digits[2..4], &digits[4..8])
    } else {
        raw.trim().to_string()
    }
}

fn first_matching_field(fields: &BTreeMap<String, String>, suffixes: &[&str]) -> Option<String> {
    for suffix in suffixes {
        for (k, v) in fields {
            if k.ends_with(suffix) && !v.trim().is_empty() {
                return Some(v.trim().to_string());
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_row_named_label_counts_rows_as_the_sheet_numbers_its_keys() {
        // 2000-DST prints its ATC boxes from drpATCCode0: rows 2 and 3 alone
        // still read rows 2 and 3. 2200P's rows 26 and 27 have no row 0.
        let sheet_keys: BTreeSet<&str> = [
            "drpATCCode0",
            "drpATCCode1",
            "drpATCCode2",
            "frm2200P:txtSched1UnitOfMeasure26",
            "frm2200P:txtSched1UnitOfMeasure27",
        ]
        .into_iter()
        .collect();
        let labels = row_named_labels(
            &[
                ("ATC", Some("drpATCCode1")),
                ("ATC", Some("drpATCCode2")),
                (
                    "Others, Unit of Measure column",
                    Some("frm2200P:txtSched1UnitOfMeasure26"),
                ),
                (
                    "Others, Unit of Measure column",
                    Some("frm2200P:txtSched1UnitOfMeasure27"),
                ),
                ("Total", Some("txtTotal1")),
            ],
            &sheet_keys,
        );
        assert_eq!(
            labels,
            [
                "ATC, row 2",
                "ATC, row 3",
                "Others row 26, Unit of Measure column",
                "Others row 27, Unit of Measure column",
                "Total",
            ]
        );
    }

    /// 2200M's Schedule 1 boxes `stem`{n} with `value`, as the form writes them.
    fn report_2200m(cells: &[(&str, &str)]) -> OverflowReport {
        let fields: BTreeMap<String, String> = cells
            .iter()
            .map(|(key, value)| (format!("frm2200M:txtSched1_{key}"), (*value).to_string()))
            .collect();
        let sheet = crate::embedded_sheet("2200m-2018").expect("embedded sheet");
        detect_overflow(&sheet, &fields).expect("overflow report")
    }

    #[test]
    fn a_2200m_box_its_page_leaves_out_on_the_first_ten_rows_is_no_extra_row() {
        // The page prints (A) on rows 1-3, 9 and 10 only, and (F) on all ten.
        let report = report_2200m(&[
            ("VOMRITaxableA4", "1000.00"),
            ("LocallyExtractedTaxDueF4", "50.00"),
            ("description11", "OTHER MINERAL ROW 11"),
            ("LocallyExtractedTaxDueF11", "500.00"),
        ]);
        let rows: Vec<(&str, usize)> = report
            .schedules
            .iter()
            .flat_map(|schedule| {
                schedule
                    .rows
                    .iter()
                    .map(move |row| (schedule.heading.as_str(), row.row_number))
            })
            .collect();
        assert_eq!(rows, [("Schedule 1", 11)]);
        let subtotal = report.schedules[0]
            .columns
            .iter()
            .find(|column| column.heading == "(F)")
            .and_then(|column| column.subtotal.as_deref());
        assert_eq!(subtotal, Some("500.00"), "(F) adds only the extra rows");
    }

    #[test]
    fn a_2200m_row_with_only_g_to_l_prints_once_in_the_second_table() {
        let report = report_2200m(&[("ImportedTaxableG11", "100.00")]);
        let headings: Vec<&str> = report
            .schedules
            .iter()
            .map(|schedule| schedule.heading.as_str())
            .collect();
        assert_eq!(headings, ["Schedule 1 \u{2013} continuation"]);
        let g_columns = report
            .schedules
            .iter()
            .flat_map(|schedule| &schedule.columns)
            .filter(|column| column.heading == "(G)")
            .count();
        assert_eq!(g_columns, 1, "(G) prints once: {report:#?}");
    }

    fn continuation_column(heading: &str, is_amount: bool) -> OverflowColumn {
        OverflowColumn {
            heading: heading.to_string(),
            is_amount,
            subtotal: None,
        }
    }

    fn continuation_row(row_number: usize, values: &[&str]) -> OverflowRow {
        OverflowRow {
            row_number,
            values: values.iter().map(|value| (*value).to_string()).collect(),
            keys: Vec::new(),
        }
    }

    fn assert_strip_has_writer_visible_clip(strip: &FlowStrip) {
        let clip = strip.clip.expect("continuation strip carries a group clip");
        assert!(
            clip.x < 0.0 && clip.y < 0.0,
            "the visible sheet rect starts before the strip origin: {clip:?}"
        );
        assert!(
            clip.x + clip.w > strip.width && clip.y + clip.h > strip.height,
            "the visible sheet rect is wider and taller than the nominal strip: {clip:?} for {}x{}",
            strip.width,
            strip.height
        );
        let expected_transform =
            page_fit_transform(PAPER_WIDTH_PT, PAPER_HEIGHT_PT, strip.width, strip.height)
                .expect("continuation page transform");
        let expected = writer_visible_clip_rect(expected_transform).expect("continuation clip");
        assert!((clip.x + clip.w - (expected.x + expected.w)).abs() < 0.1);
        assert!((clip.y + clip.h - (expected.y + expected.h)).abs() < 0.1);
    }

    fn assert_strips_layout(data: &SheetData, strips: Vec<FlowStrip>) -> Vec<crate::ops::PageOps> {
        assert!(!strips.is_empty());
        for strip in &strips {
            assert_strip_has_writer_visible_clip(strip);
        }
        let mut filled = crate::model::FilledSheet::empty(data);
        filled.papers[0].strips.extend(strips);
        crate::ops::layout(&filled).expect("clipped continuation strips lay out")
    }

    #[test]
    fn wide_subtotals_use_the_writer_four_point_side_padding() {
        let mut columns = vec![continuation_column("Description", false)];
        columns.extend((0..9).map(|index| OverflowColumn {
            heading: format!("Amount {index}"),
            is_amount: true,
            subtotal: Some("1,000.00".into()),
        }));
        let sched = OverflowSchedule {
            heading: "Wide Schedule".into(),
            printed_capacity: 1,
            columns,
            rows: vec![continuation_row(
                2,
                &[
                    "DESCRIPTION",
                    "1.00",
                    "1.00",
                    "1.00",
                    "1.00",
                    "1.00",
                    "1.00",
                    "1.00",
                    "1.00",
                    "1.00",
                ],
            )],
            has_total: true,
        };
        let (widths, _, _) =
            continuation_column_width_estimates(&sched, &sched.rows, true, "2200m-2018");
        let rows = sched.rows.as_slice();
        let chunk = ScheduleChunk {
            schedule: &sched,
            rows,
            is_last_chunk_of_schedule: true,
        };
        let mut strip = FlowStrip {
            kind: FlowStripKind::Continuation,
            id: "test".into(),
            placement: FlowPlacement::Page,
            width: 1200.0,
            height: 500.0,
            transform: IDENTITY_MATRIX,
            clip: None,
            rules: Vec::new(),
            captions: Vec::new(),
            cells: Vec::new(),
        };
        let mut y = 20.0;
        emit_schedule_chunk(
            &mut strip,
            &chunk,
            "2200m-2018",
            &mut y,
            0,
            &PageColumnSides::default(),
        );
        let label = strip
            .captions
            .iter()
            .find(|caption| caption.id == "continuation-s0-subtotal-label")
            .expect("subtotal label");
        assert!((label.x - (28.0 + ROW_NUMBER_COLUMN_PT + 4.0)).abs() < 1e-9);
        assert!((label.w - (widths[0] - 8.0)).abs() < 1e-9);
        let amount = strip
            .cells
            .iter()
            .flat_map(|cell| cell.runs.iter())
            .find(|run| run.text.id == "continuation-s0-subtotal-c1-run")
            .expect("first subtotal amount");
        assert_eq!(amount.text.x, 28.0 + ROW_NUMBER_COLUMN_PT + widths[0] + 4.0);
        assert_eq!(amount.text.w, widths[1] - 8.0);
    }

    #[test]
    fn automatic_widths_break_hyphenated_text_before_the_amount_column() {
        let sched = OverflowSchedule {
            heading: "Schedule 2".into(),
            printed_capacity: 1,
            columns: vec![
                continuation_column("Description", false),
                continuation_column("Legal Basis", false),
                continuation_column("Amount", true),
            ],
            rows: vec![continuation_row(
                2,
                &[
                    "RESEARCH-AND-DEVELOPMENT-EXPENSES-FOR-NEW-PRODUCT-LINE",
                    "CREATE-IRR-RULE-III-SECTION-5(B)(2)-REVENUE-REGULATIONS-2024",
                    "99,999,999.00",
                ],
            )],
            has_total: false,
        };

        let widths = auto_column_widths(&sched, &sched.rows, false, "1702ex-2018", 8.6, 8.0);
        let amount_right = ROW_NUMBER_COLUMN_PT + widths.iter().sum::<f64>();
        assert!(
            amount_right <= CONTINUATION_CONTENT_WIDTH_PT + 0.01,
            "amount column ends at {amount_right}, outside {}",
            CONTINUATION_CONTENT_WIDTH_PT
        );
    }

    #[test]
    fn pagination_refits_rows_with_the_chunk_column_widths() {
        let mut rows = Vec::new();
        for index in 0..18 {
            let legal_basis = if index == 0 {
                "A long legal basis reference that competes for automatic table width in the first chunk"
            } else {
                "RA"
            };
            rows.push(continuation_row(
                index + 2,
                &[
                    "A moderate length deduction description that wraps when the automatic table column becomes narrower",
                    legal_basis,
                    "1,000.00",
                ],
            ));
        }
        rows.push(continuation_row(
            20,
            &[
                "A very much longer final deduction description whose maximum intrinsic width makes the schedule-wide automatic table column much wider than the first chunk column with still more automatic table width competition with still more automatic table width competition with still more automatic table width competition with still more automatic table width competition with still more automatic table width competition with still more automatic table width competition with still more automatic table width competition with still more automatic table width competition",
                "1,000.00",
            ],
        ));
        let sched = OverflowSchedule {
            heading: "Schedule 2".into(),
            printed_capacity: 1,
            columns: vec![
                continuation_column("Description", false),
                continuation_column("Legal Basis", false),
                continuation_column("Amount", true),
            ],
            rows,
            has_total: false,
        };
        let first_rows = &sched.rows[..18];
        let (wide_widths, font_size, horizontal_padding) =
            continuation_column_width_estimates(&sched, &sched.rows, false, "1702ex-2018");
        let wide_height = estimated_schedule_overhead(&sched, &wide_widths, font_size)
            + first_rows
                .iter()
                .map(|row| {
                    estimated_schedule_row_height(
                        &sched,
                        row,
                        &wide_widths,
                        font_size,
                        horizontal_padding,
                    )
                })
                .sum::<f64>();
        let narrow_height =
            estimated_rendered_chunk_height(&sched, first_rows, false, "1702ex-2018");
        assert!(
            narrow_height > wide_height,
            "test shape must exercise chunk-specific wrapping: narrow {narrow_height}, wide {wide_height}"
        );
        let max_height = (wide_height + narrow_height) / 2.0;

        let schedules = [sched.clone()];
        let pages = paginate_plain_pages(&schedules, &[], 20, max_height, "1702ex-2018");
        assert!(!pages.is_empty());
        assert!(
            pages[0].schedule_chunks[0].rows.len() < 18,
            "the first chunk must move rows forward once its own narrower columns are measured"
        );
        for page in &pages {
            for chunk in &page.schedule_chunks {
                let height = estimated_rendered_chunk_height(
                    chunk.schedule,
                    chunk.rows,
                    chunk.is_last_chunk_of_schedule,
                    "1702ex-2018",
                );
                assert!(
                    height <= max_height,
                    "chunk of {} rows renders at {height}, above {max_height}",
                    chunk.rows.len()
                );
            }
        }
    }
    #[test]
    fn full_entry_measurement_breaks_at_word_boundaries() {
        let words = (0..10).map(|_| "W".repeat(25)).collect::<Vec<_>>();
        let entry = TruncatedEntry {
            writer_key: "fixture".into(),
            page_number: 1,
            label: "Fixture".into(),
            original_text: words.join(" "),
            rendered_text: "truncated...".into(),
            kind: TruncationKind::Truncated,
            font_size_pt: TRUNCATED_ENTRY_FONT_PT,
        };
        assert_eq!(truncated_entry_line_count(&entry), 10);
    }

    #[test]
    fn full_entry_measurement_preserves_repeated_pre_wrap_spaces() {
        let words = (0..4).map(|_| "n".repeat(14)).collect::<Vec<_>>();
        let entry = TruncatedEntry {
            writer_key: "fixture".into(),
            page_number: 1,
            label: "Fixture".into(),
            original_text: words.join("        "),
            rendered_text: "truncated...".into(),
            kind: TruncationKind::Truncated,
            font_size_pt: TRUNCATED_ENTRY_FONT_PT,
        };
        assert_eq!(truncated_entry_line_count(&entry), 2);
    }

    #[test]
    fn tall_truncated_entries_split_across_pages_without_dropping_overflow_rows() {
        let long = "W".repeat(2_000);
        let entry = TruncatedEntry {
            writer_key: "fixture".into(),
            page_number: 1,
            label: "Fixture".into(),
            original_text: long.clone(),
            rendered_text: "truncated...".into(),
            kind: TruncationKind::Truncated,
            font_size_pt: TRUNCATED_ENTRY_FONT_PT,
        };
        let sched = OverflowSchedule {
            heading: "Schedule".into(),
            printed_capacity: 1,
            columns: vec![continuation_column("Description", false)],
            rows: vec![
                continuation_row(2, &["OVERFLOW ROW ONE"]),
                continuation_row(3, &["OVERFLOW ROW TWO"]),
            ],
            has_total: false,
        };
        let entries = [&entry];
        let schedules = [sched.clone()];
        let pages = paginate_plain_pages(&schedules, &entries, 20, 650.0, "fixture");
        assert!(
            pages.len() > 1,
            "the tall entry must span additional sheets"
        );
        assert!(
            pages
                .iter()
                .flat_map(|page| &page.schedule_chunks)
                .flat_map(|chunk| chunk.rows)
                .count()
                == 2,
            "overflow rows must survive entry pagination"
        );
        let planned: String = pages
            .iter()
            .flat_map(|page| &page.truncated_entries)
            .flat_map(|part| part.original_text.chars())
            .filter(|ch| !ch.is_whitespace())
            .collect();
        assert_eq!(planned, long);
        assert!(
            pages
                .iter()
                .map(|page| page.truncated_entries.len())
                .sum::<usize>()
                > 1,
            "the entry must be represented by more than one page fragment"
        );

        let data = crate::embedded_sheet("1702mx-2018c").expect("embedded 1702MX");
        let report = OverflowReport {
            schedules: vec![sched],
        };
        let strips = plain_continuation_strips(
            &data,
            &BTreeMap::new(),
            &report,
            std::slice::from_ref(&entry),
            612.0,
            936.0,
        )
        .expect("continuation strips are produced");
        let rendered: String = strips
            .iter()
            .flat_map(|strip| &strip.cells)
            .filter(|cell| cell.cell.id.ends_with("-c2"))
            .flat_map(|cell| cell.runs.iter())
            .flat_map(|run| run.text.text.chars())
            .filter(|ch| !ch.is_whitespace())
            .collect();
        assert_eq!(rendered, long);
    }

    #[test]
    fn overwide_fixed_columns_follow_the_writer_without_a_native_only_error() {
        let mut columns = vec![continuation_column("Description", false)];
        columns.extend((0..10).map(|index| continuation_column(&format!("Amount {index}"), true)));
        let mut values = vec!["DESCRIPTION".to_string()];
        values.extend((0..10).map(|_| "1,000.00".to_string()));
        let sched = OverflowSchedule {
            heading: "Overwide Fixed Schedule".into(),
            printed_capacity: 1,
            columns,
            rows: vec![OverflowRow {
                row_number: 2,
                values,
                keys: Vec::new(),
            }],
            has_total: false,
        };
        let data = crate::embedded_sheet("2200m-2018").expect("embedded 2200M");
        let report = OverflowReport {
            schedules: vec![sched],
        };
        let strips = plain_continuation_strips(&data, &BTreeMap::new(), &report, &[], 612.0, 936.0)
            .expect("the writer emits the fixed-width table instead of failing");
        assert_strips_layout(&data, strips);
    }

    #[test]
    fn automatic_table_intrinsic_minima_keep_geometry_under_the_writer_clip() {
        let mut columns = vec![continuation_column("Description", false)];
        columns.extend((0..8).map(|index| continuation_column(&format!("Amount {index}"), true)));
        let mut values = vec!["DESCRIPTION".to_string()];
        values.extend((0..8).map(|_| "999,999,999.99".to_string()));
        let sched = OverflowSchedule {
            heading: "Automatic Overwide Schedule".into(),
            printed_capacity: 1,
            columns,
            rows: vec![OverflowRow {
                row_number: 2,
                values,
                keys: Vec::new(),
            }],
            has_total: false,
        };
        let widths = auto_column_widths(&sched, &sched.rows, false, "fixture", 8.6, 8.0);
        assert!(
            28.0 + ROW_NUMBER_COLUMN_PT + widths.iter().sum::<f64>() > 612.0,
            "test shape must exceed the physical strip: {}",
            widths.iter().sum::<f64>()
        );
        let data = crate::embedded_sheet("2200m-2018").expect("embedded 2200M");
        let report = OverflowReport {
            schedules: vec![sched],
        };
        let strips = plain_continuation_strips(&data, &BTreeMap::new(), &report, &[], 612.0, 936.0)
            .expect("automatic intrinsic minima clip instead of failing layout");
        assert_strips_layout(&data, strips);
    }

    fn form_2200m_schedule1_shape(amount: &str) -> (OverflowSchedule, BTreeMap<String, String>) {
        let headings = [
            ("Place of Removal", false),
            ("(A)", false),
            ("(B)", false),
            ("(F)", true),
            ("(C)", false),
            ("(D)", false),
            ("(XM060 other 1) Description (specify)", false),
            ("(XM060 other 1) (E)", false),
            ("(G)", false),
            ("(H)", false),
            ("(J)", true),
            ("(K)", true),
            ("(L) Total Tax Due", true),
            ("(XM060 other 1) Description", false),
            ("(XM060 other 1) (I)", false),
        ];
        let keys = [
            "frm2200M:txtSched1_PlaceOfRemoval11",
            "frm2200M:txtSched1_VOMRITaxableA11",
            "frm2200M:txtSched1_VOMRIExemptB11",
            "frm2200M:txtSched1_LocallyExtractedTaxDueF11",
            "frm2200M:txtSched1_LocallyExtractedRateC11",
            "frm2200M:txtSched1_LocallyExtractedRateD11",
            "frm2200M:txtSched1_description11",
            "frm2200M:txtSched1_LocallyExtractedTaxRateE11",
            "frm2200M:txtSched1_ImportedTaxableG11",
            "frm2200M:txtSched1_ImportedExemptH11",
            "frm2200M:txtSched1_ImportedTaxDue11",
            "frm2200M:txtSched1_TaxDueAdjustment11",
            "frm2200M:txtSched1_TotalTaxDue11",
            "frm2200M:txtSched1_descriptionCont11",
            "frm2200M:txtSched1_ImportedTaxRate11",
        ];
        let values = [
            "PROVINCE", amount, amount, amount, amount, amount, "MINERAL", "4.00", amount, amount,
            amount, amount, amount, "", "4.00",
        ];
        let sched = OverflowSchedule {
            heading: "Schedule 1".into(),
            printed_capacity: 10,
            columns: headings
                .iter()
                .map(|(heading, is_amount)| OverflowColumn {
                    heading: (*heading).to_string(),
                    is_amount: *is_amount,
                    subtotal: None,
                })
                .collect(),
            rows: vec![OverflowRow {
                row_number: 11,
                values: values.iter().map(|value| (*value).to_string()).collect(),
                keys: keys.iter().map(|key| (*key).to_string()).collect(),
            }],
            has_total: true,
        };
        let fields = keys
            .iter()
            .zip(values.iter())
            .map(|(key, value)| ((*key).to_string(), (*value).to_string()))
            .collect();
        (sched, fields)
    }

    #[test]
    fn form_2200m_schedule1_unformatted_values_trim_to_the_column_budget() {
        let (sched, _) = form_2200m_schedule1_shape("999999999");
        let (widths, _, _) =
            continuation_column_width_estimates(&sched, &sched.rows, true, "2200m-2018");
        let column_width: f64 = widths.iter().sum();
        assert!(
            column_width <= CONTINUATION_CONTENT_WIDTH_PT - ROW_NUMBER_COLUMN_PT + 0.001,
            "unformatted numeric floors leave room after text columns trim: {column_width}"
        );
    }

    #[test]
    fn form_2200m_schedule1_formatted_values_keep_geometry_under_the_writer_clip() {
        let (sched, fields) = form_2200m_schedule1_shape("100,000,000.00");
        let (widths, _, horizontal_padding) =
            continuation_column_width_estimates(&sched, &sched.rows, true, "2200m-2018");
        let column_width: f64 = widths.iter().sum();
        let border_right_edge = 28.0 + ROW_NUMBER_COLUMN_PT + column_width;
        assert!(
            (column_width - 611.2).abs() < 0.15,
            "text columns must trim to their floors without the rounding stall: {column_width}"
        );
        assert!(
            border_right_edge > 612.0,
            "formatted numeric floors must keep the writer's overwide shape: right edge {border_right_edge}"
        );

        let data = crate::embedded_sheet("2200m-2018").expect("embedded 2200M");
        let report = OverflowReport {
            schedules: vec![sched],
        };
        let strips = plain_continuation_strips(&data, &fields, &report, &[], 612.0, 936.0)
            .expect("2200M Schedule 1 follows the writer without a width error");
        let strip = strips.first().expect("continuation strip");
        let clip = strip.clip.expect("writer-visible group clip");
        let clip_right = clip.x + clip.w;
        assert!(
            clip_right > strip.width,
            "the writer clip is wider than the nominal strip"
        );

        let rightmost_rule_right = strip
            .rules
            .iter()
            .filter_map(|rule| match rule {
                RuleData::Rect(rect) => Some(rect.x + rect.w),
                _ => None,
            })
            .fold(0.0_f64, f64::max);
        assert!(
            (rightmost_rule_right - border_right_edge).abs() < 0.02,
            "border geometry is preserved at {rightmost_rule_right}, expected {border_right_edge}"
        );
        assert!(rightmost_rule_right > clip_right);
        for rect in strip.rules.iter().filter_map(|rule| match rule {
            RuleData::Rect(rect) => Some(rect),
            _ => None,
        }) {
            assert!(
                (rect.x - clip_right).abs() > 0.02 && (rect.x + rect.w - clip_right).abs() > 0.02,
                "clipping must not invent a vertical border at the clip edge"
            );
        }

        let amount_column = 12;
        let amount = strip
            .cells
            .iter()
            .find(|cell| cell.cell.id == "continuation-s0-r0-c12")
            .expect("final amount cell");
        let expected_right =
            28.0 + ROW_NUMBER_COLUMN_PT + widths[..=amount_column].iter().sum::<f64>()
                - horizontal_padding / 2.0;
        let run = amount.runs.first().expect("amount run");
        assert!(
            !run.text.clip,
            "the group clip must not rewrite the text box"
        );
        assert_eq!(run.text.x, amount.cell.x);
        assert_eq!(run.text.w, amount.cell.w);
        assert!(
            (run.text.x + run.text.w - expected_right).abs() < 1e-9,
            "right-aligned amount anchor geometry changed: {} + {} != {expected_right}",
            run.text.x,
            run.text.w
        );

        let pages = assert_strips_layout(&data, strips);
        let op = pages
            .iter()
            .flat_map(|page| &page.ops)
            .filter_map(|op| match op {
                crate::ops::Op::Text(text) if text.text == "100,000,000.00" => Some(text),
                _ => None,
            })
            .max_by(|left, right| left.x.total_cmp(&right.x))
            .expect("rightmost amount text op");
        assert!(
            (op.x - expected_right).abs() < 1e-9,
            "right alignment is anchored after the unchanged source geometry"
        );
    }

    #[test]
    fn partly_visible_over_tall_row_ink_stays_under_the_writer_clip() {
        let sched = OverflowSchedule {
            heading: "Schedule".into(),
            printed_capacity: 1,
            columns: vec![continuation_column("Description", false)],
            rows: vec![continuation_row(
                2,
                &[&"very long wrapping text\n".repeat(140)],
            )],
            has_total: false,
        };
        let schedules = [sched.clone()];
        let pages = paginate_plain_pages(&schedules, &[], 20, 120.0, "fixture");
        assert_eq!(pages.len(), 1);
        assert_eq!(pages[0].schedule_chunks.len(), 1);
        assert_eq!(pages[0].schedule_chunks[0].rows.len(), 1);
        let rendered_height = estimated_rendered_chunk_height(&sched, &sched.rows, true, "fixture");
        assert!(
            rendered_height > 120.0,
            "test shape must exceed the page budget: {rendered_height}"
        );

        let data = crate::embedded_sheet("2200m-2018").expect("embedded 2200M");
        let report = OverflowReport {
            schedules: vec![sched],
        };
        let strips = plain_continuation_strips(&data, &BTreeMap::new(), &report, &[], 612.0, 936.0)
            .expect("the over-tall row is kept whole and clipped like the writer");
        let strip = strips.first().expect("continuation strip");
        let clip = strip.clip.expect("writer-visible group clip");
        let clip_bottom = clip.y + clip.h;
        let cell = strip
            .cells
            .iter()
            .find(|cell| cell.cell.id == "continuation-s0-r0-c0")
            .expect("the partly visible row cell remains in the strip");
        let run = cell
            .runs
            .first()
            .expect("the partly visible row run remains");
        assert!(
            !run.text.clip,
            "the group clip must not rewrite the text box"
        );
        assert!(
            run.text.anchor_y < clip_bottom,
            "the first visible baseline is inside the writer clip: {} < {clip_bottom}",
            run.text.anchor_y
        );
        assert!(
            cell.cell.y + cell.cell.h > clip_bottom,
            "the row box must retain its ink-bearing overflow past the clip bottom: {} + {} <= {clip_bottom}",
            cell.cell.y,
            cell.cell.h
        );
        assert!(
            estimated_wrapped_lines(
                &run.text.text,
                run.text.w,
                run.text.size,
                0.0,
                run.text.weight,
            ) as f64
                * run.text.line_height
                > clip_bottom - run.text.y,
            "the retained text must have ink beyond the clip bottom"
        );
        assert_strips_layout(&data, strips);
    }
}

#[cfg(test)]
mod page_side_tests {
    //! A column of an extra sheet stands on the side on which the form's own
    //! page prints it.
    use std::collections::BTreeSet;

    use super::{
        OverflowColumn, OverflowSchedule, POPUP_SCHEDULES, PageColumnSides, discover_schedules,
        match_stem_index, match_template_index, printed_side,
    };
    use crate::model::{FilledCell, TextAlign};

    /// A continued column: its sample, schedule and heading, its side on the
    /// extra sheet and its side on the form's page ("-" where the page
    /// prints no entry in it, or prints its entries on more than one side).
    type Column = (String, String, String, String, String);

    /// The continued columns of every sample for which the form's page gives
    /// no side, named by their runtime-row schedule: rows added in a popup
    /// whose keys the page never prints (1700, 1702-EX), and the dates of
    /// 1707A. An amount column prints on the right, any other by what it
    /// holds.
    const UNREAD: &[(&str, &str, &str, &str)] = &[
        ("1700-2025-others", "Schedule 1", "Branch Code", "Left"),
        (
            "1700-2025-others",
            "Schedule 1",
            "Compensation Income (Subject to Final/Other)",
            "Right",
        ),
        (
            "1700-2025-others",
            "Schedule 1",
            "Gross Compensation Income (Regular)",
            "Right",
        ),
        ("1700-2025-others", "Schedule 1", "Name of Employer", "Left"),
        ("1700-2025-others", "Schedule 1", "TIN (1)", "Left"),
        ("1700-2025-others", "Schedule 1", "TIN (2)", "Left"),
        ("1700-2025-others", "Schedule 1", "TIN (3)", "Left"),
        ("1700-2025-others", "Schedule 1", "Tax Withheld", "Right"),
        (
            "1702EX-122025-popups",
            "Schedule 1 Item 17",
            "Amount",
            "Right",
        ),
        (
            "1702EX-122025-popups",
            "Schedule 1 Item 17",
            "Description",
            "Left",
        ),
        ("1702EX-122025-popups", "Schedule 2", "Amount", "Right"),
        ("1702EX-122025-popups", "Schedule 2", "Description", "Left"),
        ("1702EX-122025-popups", "Schedule 2", "Legal Basis", "Left"),
        (
            "1702EX-122025-popups",
            "Schedule 3 Item 3",
            "Amount",
            "Right",
        ),
        (
            "1702EX-122025-popups",
            "Schedule 3 Item 3",
            "Description",
            "Left",
        ),
        (
            "1702EX-122025-popups",
            "Schedule 3 Item 6",
            "Amount",
            "Right",
        ),
        (
            "1702EX-122025-popups",
            "Schedule 3 Item 6",
            "Description",
            "Left",
        ),
        (
            "1702EX-122025-popups",
            "Schedule 3 Item 8",
            "Amount",
            "Right",
        ),
        (
            "1702EX-122025-popups",
            "Schedule 3 Item 8",
            "Description",
            "Left",
        ),
        (
            "1707A-12312023",
            "Schedule 1",
            "(A) Date of Transaction (MM/DD/YYYY)",
            "Left",
        ),
        (
            "1707A-12312023",
            "Schedule 2",
            "(A) Date of Transaction (MM/DD/YYYY)",
            "Left",
        ),
        (
            "1707A-12312024",
            "Schedule 1",
            "(A) Date of Transaction (MM/DD/YYYY)",
            "Left",
        ),
        (
            "1707A-12312024",
            "Schedule 2",
            "(A) Date of Transaction (MM/DD/YYYY)",
            "Left",
        ),
    ];

    fn column(sample: &str, schedule: &str, heading: &str, sheet: &str, page: &str) -> Column {
        (
            sample.into(),
            schedule.into(),
            heading.into(),
            sheet.into(),
            page.into(),
        )
    }

    #[test]
    fn a_column_takes_its_side_from_the_first_same_headed_page_schedule_that_gives_one() {
        // A runtime-row schedule whose keys the page never prints gives no
        // side; the discovered schedule of the same heading does.
        let sides = PageColumnSides {
            schedules: vec![
                ("Schedule 1".into(), vec![("Name of Employer".into(), None)]),
                (
                    "Schedule 1".into(),
                    vec![
                        ("Name of Employer".into(), Some(TextAlign::Left)),
                        ("TIN".into(), Some(TextAlign::Center)),
                    ],
                ),
            ],
        };
        let schedule = OverflowSchedule {
            heading: "Schedule 1".into(),
            printed_capacity: 4,
            columns: ["Name of Employer", "TIN"]
                .into_iter()
                .map(|heading| OverflowColumn {
                    heading: heading.into(),
                    is_amount: false,
                    subtotal: None,
                })
                .collect(),
            rows: Vec::new(),
            has_total: false,
        };
        assert_eq!(sides.of(&schedule, 0), Some(TextAlign::Left));
        assert_eq!(sides.of(&schedule, 1), Some(TextAlign::Center));
    }

    #[test]
    fn a_column_of_an_extra_sheet_stands_as_on_the_page_of_the_form() {
        let mut columns: BTreeSet<Column> = BTreeSet::new();
        for sample in bir_sheet_test_fixtures::print_map_samples() {
            let sheet = crate::embedded_sheet(sample.slug).expect("embedded sheet");
            let filled = crate::fill_sheet(&sheet, &sample.fields).expect("filled sheet");
            let parsed = serde_json::to_value(&sheet.writer_cells).expect("writer cells");
            let specs = discover_schedules(&parsed);
            let page_cells: Vec<&FilledCell> = filled
                .papers
                .iter()
                .flat_map(|paper| &paper.pages)
                .flat_map(|page| &page.cells)
                .collect();
            for (strip, cell) in filled
                .papers
                .iter()
                .flat_map(|paper| &paper.strips)
                .flat_map(|strip| strip.cells.iter().map(move |cell| (strip, cell)))
            {
                // A value of a schedule row: "continuation-s0-r2-c1".
                let number = |part: &str, letter: char| {
                    part.strip_prefix(letter)
                        .filter(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
                        .map(str::to_string)
                };
                let parts: Vec<&str> = cell.cell.id.split('-').collect();
                let ["continuation", schedule, row, value] = parts.as_slice() else {
                    continue;
                };
                let (Some(schedule), Some(_), Some(value)) =
                    (number(schedule, 's'), number(row, 'r'), number(value, 'c'))
                else {
                    continue;
                };
                let Some(sheet_side) = printed_side(cell) else {
                    continue;
                };
                let caption = |id: String| {
                    strip
                        .captions
                        .iter()
                        .find(|caption| caption.id == id)
                        .map_or("", |caption| caption.text.as_str())
                };
                // The column of the form's page that the value continues: the
                // one of its own field, or the one headed as the popup's.
                let key = cell.cell.writer_key.as_str();
                let all = || {
                    specs
                        .iter()
                        .flat_map(|spec| spec.columns.iter().map(move |column| (spec, column)))
                };
                let popup = || {
                    let (def, popup) = POPUP_SCHEDULES
                        .iter()
                        .filter(|def| def.slug == sample.slug)
                        .flat_map(|def| def.columns.iter().map(move |column| (def, column)))
                        .find(|(_, column)| {
                            match_template_index(key, column.key_template).is_some()
                        })?;
                    all().find(|(spec, column)| {
                        spec.heading.eq_ignore_ascii_case(def.heading)
                            && column.heading.eq_ignore_ascii_case(popup.heading)
                    })
                };
                // A runtime-row column no discovered column stands for: its
                // own key template on the rows the form's page prints.
                let popup_rows = || {
                    POPUP_SCHEDULES
                        .iter()
                        .filter(|def| def.slug == sample.slug)
                        .flat_map(|def| def.columns.iter().map(move |column| (def, column)))
                        .find(|(_, column)| {
                            match_template_index(key, column.key_template).is_some()
                        })
                        .map(|(def, column)| {
                            let keys: Vec<String> = (0..=def.printed_capacity)
                                .map(|n| column.key_template.replace("{n}", &n.to_string()))
                                .collect();
                            (def.heading.to_string(), column.heading.to_string(), keys)
                        })
                };
                let Some((schedule_heading, column_heading, page_keys)) = all()
                    .find(|(_, column)| match_stem_index(key, &column.stem).is_some())
                    .or_else(popup)
                    .map(|(spec, continued)| {
                        let keys: Vec<String> = (continued.start_idx..=continued.end_idx)
                            .map(|row| format!("{}{row}", continued.stem))
                            .collect();
                        (spec.heading.clone(), continued.heading.clone(), keys)
                    })
                    .or_else(popup_rows)
                else {
                    // No column of the form's page is found for it: named
                    // by the headings of the extra sheet.
                    columns.insert(column(
                        &sample.sample,
                        caption(format!("continuation-schedule-{schedule}-heading")),
                        caption(format!("continuation-schedule-{schedule}-column-{value}")),
                        &format!("{sheet_side:?}"),
                        "-",
                    ));
                    continue;
                };
                let on_page: BTreeSet<String> = page_keys
                    .iter()
                    .flat_map(|key| {
                        page_cells
                            .iter()
                            .filter(move |cell| &cell.cell.writer_key == key)
                    })
                    .filter_map(|cell| printed_side(cell))
                    .map(|side| format!("{side:?}"))
                    .collect();
                let page_side = match on_page.len() {
                    1 => on_page.into_iter().next().unwrap_or_default(),
                    _ => "-".to_string(),
                };
                columns.insert(column(
                    &sample.sample,
                    &schedule_heading,
                    &column_heading,
                    &format!("{sheet_side:?}"),
                    &page_side,
                ));
            }
        }
        let apart: Vec<&Column> = columns
            .iter()
            .filter(|(_, _, _, sheet, page)| page != "-" && sheet != page)
            .collect();
        assert!(
            apart.is_empty(),
            "{} columns of an extra sheet stand on another side than on the form's page:\n{apart:#?}",
            apart.len()
        );
        // The shares of 2000-OT stand on the right as on its page; the
        // shares and the certificate numbers of 1707, written from the left
        // on its page, on the left.
        for named in [
            column(
                "2000OT-06162025",
                "Schedule 1.B",
                "Number of Shares Sold (b)",
                "Right",
                "Right",
            ),
            column(
                "1707-08292025",
                "Schedule 2",
                "No. of Shares",
                "Left",
                "Left",
            ),
            column(
                "1707-08292025",
                "Schedule 2",
                "Stock Certificate Number",
                "Left",
                "Left",
            ),
        ] {
            assert!(columns.contains(&named), "{named:?} in\n{columns:#?}");
        }
        let unread: BTreeSet<(&str, &str, &str, &str)> = columns
            .iter()
            .filter(|column| column.4 == "-")
            .map(|(sample, schedule, heading, sheet, _)| {
                (
                    sample.as_str(),
                    schedule.as_str(),
                    heading.as_str(),
                    sheet.as_str(),
                )
            })
            .collect();
        assert_eq!(
            unread,
            UNREAD.iter().copied().collect(),
            "all: {columns:#?}"
        );
    }
}

#[cfg(test)]
mod entries_table_tests {
    //! The table "Entries continued from the form" of an extra sheet: a row
    //! is as tall as the most lines any of its cells needs, and every line of
    //! a label or an entry stands inside its row.
    use std::collections::BTreeMap;

    use crate::model::{IDENTITY_MATRIX, RectRule, RuleData, TextAlign, TextData};
    use crate::pdf::{Face, Fonts, TextMeasure, layout_text_lines, spaced_width};
    use crate::{TextOp, TextSpacing};

    /// The samples whose table holds rows that a label makes taller than the
    /// entry beside it, with the number of those rows.
    const TALLER: &[(&str, usize)] = &[
        ("1701MS-122025", 1),
        ("1701MS-122025-special", 2),
        ("2200M-03132025", 1),
        ("2200M-03142025", 1),
        ("2200P-03132025", 2),
        ("2200P-03142025", 2),
    ];

    /// The heading of every table of an extra sheet keeps to one line: a
    /// second line would run into the table below it.
    #[test]
    fn every_continuation_table_heading_keeps_to_one_line() {
        let mut fonts = Fonts::default();
        let mut wrapped = Vec::new();
        let mut checked = 0;
        for sample in bir_sheet_test_fixtures::continuation_samples() {
            let sheet = crate::embedded_sheet(sample.slug).expect("embedded sheet");
            let filled = crate::fill_sheet(&sheet, &sample.fields).expect("filled sheet");
            for caption in filled
                .papers
                .iter()
                .flat_map(|paper| &paper.strips)
                .flat_map(|strip| &strip.captions)
                .filter(|caption| {
                    caption.id.starts_with("continuation-")
                        && caption.id.ends_with("-heading")
                        && !caption.id.ends_with("-number-heading")
                })
            {
                checked += 1;
                if baselines(&mut fonts, caption).len() != 1 {
                    wrapped.push(format!("{}: {:?}", sample.sample, caption.text));
                }
            }
        }
        assert!(checked > 20, "only {checked} headings were laid out");
        assert!(wrapped.is_empty(), "headings over two lines: {wrapped:#?}");
    }

    /// The baselines of the lines `text` is painted in.
    fn baselines(fonts: &mut Fonts, text: &TextData) -> Vec<f64> {
        laid_out(fonts, text)
            .into_iter()
            .map(|(_, baseline, _)| baseline)
            .collect()
    }

    /// The lines `text` is painted in, each with its baseline and its drawn
    /// width.
    fn laid_out(fonts: &mut Fonts, text: &TextData) -> Vec<(String, f64, f64)> {
        let face = Face {
            family: text.face.clone(),
            weight: text.weight,
            italic: text.italic,
        };
        let loaded = fonts.load(&face).expect("face");
        let measure = TextMeasure::new(loaded, loaded, text.size as f32).expect("measure");
        let op = TextOp {
            face: text.face.clone(),
            size: text.size,
            weight: text.weight,
            italic: text.italic,
            x: match text.align {
                TextAlign::Left | TextAlign::Justify => text.x,
                TextAlign::Center => text.x + text.w / 2.0,
                TextAlign::Right => text.x + text.w,
            },
            box_x: text.x,
            box_y: text.y,
            anchor_y: text.anchor_y,
            anchor: text.anchor,
            pivot: [text.x + text.pivot[0], text.y + text.pivot[1]],
            w: text.w,
            h: text.h,
            align: text.align,
            matrix: IDENTITY_MATRIX,
            spacing: TextSpacing {
                letter: text.letter_spacing,
                word: text.word_spacing,
            },
            line_height: text.line_height,
            wrap: text.wrap,
            clip: text.clip,
            font_fallback: text.font_fallback,
            colour: text.colour.clone(),
            text: text.text.clone(),
        };
        layout_text_lines(&op, &measure)
            .into_iter()
            .map(|(line, baseline)| {
                let width = spaced_width(
                    &line,
                    &measure,
                    text.letter_spacing as f32,
                    text.word_spacing as f32,
                );
                (line, baseline, f64::from(width))
            })
            .collect()
    }

    /// Whether a text of an extra sheet stands in one of its tables: a
    /// schedule's headings, rows and subtotals, and the rows and headings of
    /// "Entries continued from the form".
    fn in_a_table(id: &str) -> bool {
        let id = id.strip_suffix("-run").unwrap_or(id);
        let Some(rest) = id.strip_prefix("continuation-") else {
            return false;
        };
        rest.strip_prefix('s')
            .is_some_and(|tail| tail.starts_with(|c: char| c.is_ascii_digit()))
            || (rest.starts_with("schedule-")
                && (rest.contains("-column-") || rest.ends_with("-number-heading")))
            || rest.contains("-truncated-r")
            || rest.contains("-truncated-column-")
    }

    /// Every table text of every sample's extra sheets, with the cells drawn
    /// on its strip: (sample, cells, texts).
    fn table_texts() -> Vec<(String, Vec<RectRule>, Vec<TextData>)> {
        let mut out = Vec::new();
        for sample in bir_sheet_test_fixtures::continuation_samples() {
            let sheet = crate::embedded_sheet(sample.slug).expect("embedded sheet");
            let filled = crate::fill_sheet(&sheet, &sample.fields).expect("filled sheet");
            for strip in filled.papers.iter().flat_map(|paper| &paper.strips) {
                let texts = strip
                    .captions
                    .iter()
                    .chain(
                        strip
                            .cells
                            .iter()
                            .flat_map(|cell| cell.runs.iter().map(|run| &run.text)),
                    )
                    .filter(|text| in_a_table(&text.id) && !text.text.trim().is_empty())
                    .cloned()
                    .collect::<Vec<_>>();
                if texts.is_empty() {
                    continue;
                }
                let cells = strip
                    .rules
                    .iter()
                    .filter_map(|rule| match rule {
                        RuleData::Rect(rect) => Some(rect.clone()),
                        _ => None,
                    })
                    .collect();
                out.push((sample.sample.to_string(), cells, texts));
            }
        }
        out
    }

    /// The inner pad of a table's cell: half of its 8 pt horizontal padding.
    const INNER_PAD_PT: f64 = 4.0;

    /// Every text of an extra sheet's tables keeps the inner pad from the
    /// left and right borders of its cell, measured from the drawn glyphs.
    #[test]
    fn every_table_text_keeps_the_inner_pad_from_its_borders() {
        let mut fonts = Fonts::default();
        let mut touching = Vec::new();
        let mut checked = 0;
        for (sample, cells, texts) in table_texts() {
            for text in &texts {
                let (cx, cy) = (text.x + text.w / 2.0, text.y + text.h.min(6.0) / 2.0);
                let Some(cell) = cells
                    .iter()
                    .filter(|r| r.x <= cx && cx <= r.x + r.w && r.y <= cy && cy <= r.y + r.h)
                    .min_by(|a, b| (a.w * a.h).total_cmp(&(b.w * b.h)))
                else {
                    touching.push(format!("{sample}: {:?} stands in no cell", text.text));
                    continue;
                };
                for (line, _, width) in laid_out(&mut fonts, text) {
                    checked += 1;
                    let (left, right) = match text.align {
                        TextAlign::Left | TextAlign::Justify => (text.x, text.x + width),
                        TextAlign::Center => {
                            let centre = text.x + text.w / 2.0;
                            (centre - width / 2.0, centre + width / 2.0)
                        }
                        TextAlign::Right => (text.x + text.w - width, text.x + text.w),
                    };
                    if left < cell.x + INNER_PAD_PT - 0.05
                        || right > cell.x + cell.w - INNER_PAD_PT + 0.05
                    {
                        touching.push(format!(
                            "{sample}: {line:?} spans {left:.1}..{right:.1} in a cell {:.1}..{:.1}",
                            cell.x,
                            cell.x + cell.w
                        ));
                    }
                }
            }
        }
        assert!(checked > 500, "only {checked} lines were measured");
        assert!(
            touching.is_empty(),
            "texts within the inner pad: {touching:#?}"
        );
    }

    /// No word of an extra sheet's tables is broken across two lines: a line
    /// ends at a space, or after a hyphen or a slash.
    #[test]
    fn no_table_text_breaks_a_word_across_lines() {
        let mut fonts = Fonts::default();
        let mut broken = Vec::new();
        let mut wrapped = 0;
        for (sample, _, texts) in table_texts() {
            for text in &texts {
                let lines = laid_out(&mut fonts, text);
                if lines.len() < 2 {
                    continue;
                }
                wrapped += 1;
                let whole = text.text.split_whitespace().collect::<Vec<_>>().join(" ");
                let mut rest = whole.as_str();
                for (index, (line, _, _)) in lines.iter().enumerate() {
                    let line = line.trim();
                    let Some(after) = rest.strip_prefix(line) else {
                        break;
                    };
                    let last = index + 1 == lines.len();
                    if !last && !after.starts_with(' ') && !line.ends_with(['-', '/']) {
                        broken.push(format!("{sample}: {:?} breaks after {line:?}", text.text));
                    }
                    rest = after.trim_start();
                }
            }
        }
        assert!(wrapped > 20, "only {wrapped} texts take more than one line");
        assert!(broken.is_empty(), "words broken across lines: {broken:#?}");
    }

    /// Each shortened value is listed once: 2200M's copy of a row's
    /// description in a second box of the same row is not a second entry.
    #[test]
    fn each_shortened_value_is_listed_once() {
        let mut entries = 0;
        let mut listed: BTreeMap<String, usize> = BTreeMap::new();
        for (sample, _, texts) in table_texts() {
            for text in &texts {
                let id = text.id.strip_suffix("-run").unwrap_or(&text.id);
                let Some((_, tail)) = id.split_once("-truncated-r") else {
                    continue;
                };
                if tail.ends_with("-c2") {
                    entries += 1;
                    if sample.starts_with("2200M") && text.text == "SAND AND GRAVEL" {
                        *listed.entry(sample.clone()).or_default() += 1;
                    }
                }
            }
        }
        assert!(entries > 10, "only {entries} entries were listed");
        assert!(
            !listed.is_empty(),
            "no 2200M sample lists its shortened description"
        );
        assert!(
            listed.values().all(|count| *count == 1),
            "SAND AND GRAVEL listed more than once: {listed:?}"
        );
    }

    /// Two boxes of one row that hold the same text are two entries; a box
    /// the form copies from another is not.
    #[test]
    fn only_a_copied_box_shares_an_entry() {
        let entry = |key: &str, label: &str| super::TruncatedEntry {
            writer_key: key.into(),
            page_number: 2,
            label: label.into(),
            original_text: "SAND AND GRAVEL".into(),
            rendered_text: "SAND AND...".into(),
            kind: super::TruncationKind::Truncated,
            font_size_pt: 8.0,
        };
        let entries = [
            entry(
                "frm2200M:txtSched1_description9",
                "Schedule 1, row 9, Description",
            ),
            entry(
                "frm2200M:txtSched1_descriptionCont9",
                "Schedule 1 continuation, row 9, Description",
            ),
            entry(
                "frm2200M:txtSched1_PlaceOfRemoval9",
                "Schedule 1, row 9, Place of Removal",
            ),
        ];
        let keys: Vec<&str> = super::listed_once(&entries)
            .iter()
            .map(|entry| entry.writer_key.as_str())
            .collect();
        assert_eq!(
            keys,
            [
                "frm2200M:txtSched1_description9",
                "frm2200M:txtSched1_PlaceOfRemoval9"
            ]
        );
    }

    /// No two entries of one sheet share a label: where two would read the
    /// same, each names its row.
    #[test]
    fn no_two_entries_of_one_sheet_share_a_label() {
        let mut labels: BTreeMap<String, Vec<String>> = BTreeMap::new();
        for (sample, _, texts) in table_texts() {
            for text in &texts {
                let id = text.id.strip_suffix("-run").unwrap_or(&text.id);
                if id
                    .split_once("-truncated-r")
                    .is_some_and(|(_, tail)| tail.ends_with("-c1"))
                {
                    labels
                        .entry(sample.clone())
                        .or_default()
                        .push(text.text.clone());
                }
            }
        }
        let mut shared = Vec::new();
        for (sample, labels) in &labels {
            for (index, label) in labels.iter().enumerate() {
                if labels[..index].contains(label) {
                    shared.push(format!("{sample}: {label:?}"));
                }
            }
        }
        assert!(
            labels.values().map(Vec::len).sum::<usize>() > 10,
            "too few entries: {labels:#?}"
        );
        assert!(
            labels
                .iter()
                .any(|(sample, labels)| sample.starts_with("2200P")
                    && labels
                        .iter()
                        .any(|label| label == "Others row 26, Unit of Measure column")),
            "a 2200P sample names the row of its shortened unit of measure: {labels:#?}"
        );
        assert!(shared.is_empty(), "labels listed twice: {shared:#?}");
    }

    #[test]
    fn every_line_of_a_label_or_an_entry_stands_inside_its_row() {
        // Arimo: how far its ink reaches over and under the baseline, in ems.
        const OVER: f64 = 0.74;
        const UNDER: f64 = 0.22;
        let mut fonts = Fonts::default();
        let mut problems = Vec::new();
        let mut rows = 0_usize;
        let mut taller: BTreeMap<String, usize> = BTreeMap::new();
        for sample in bir_sheet_test_fixtures::print_map_samples() {
            let sheet = crate::embedded_sheet(sample.slug).expect("embedded sheet");
            let filled = crate::fill_sheet(&sheet, &sample.fields).expect("filled sheet");
            for strip in filled.papers.iter().flat_map(|paper| &paper.strips) {
                // (page, row) -> the lines of its label and of its entry
                let mut lines_of: BTreeMap<(String, String), (usize, usize)> = BTreeMap::new();
                for cell in &strip.cells {
                    // "continuation-p1-truncated-r0-c1"
                    let parts: Vec<&str> = cell.cell.id.split('-').collect();
                    let ["continuation", page, "truncated", row, column] = parts.as_slice() else {
                        continue;
                    };
                    let [run] = cell.runs.as_slice() else {
                        panic!(
                            "{} {}: {} runs",
                            sample.sample,
                            cell.cell.id,
                            cell.runs.len()
                        );
                    };
                    // The row's lines: 3 pt over the cell, and its bottom.
                    let (top, bottom) = (cell.cell.y - 3.0, cell.cell.y + cell.cell.h);
                    let lines = baselines(&mut fonts, &run.text);
                    for (index, baseline) in lines.iter().enumerate() {
                        let over = baseline - OVER * run.text.size;
                        let under = baseline + UNDER * run.text.size;
                        if over < top || under > bottom {
                            problems.push(format!(
                                "{} {} line {} of {}: ink {over:.2} to {under:.2}, row {top:.2} to {bottom:.2}",
                                sample.sample,
                                cell.cell.id,
                                index + 1,
                                lines.len()
                            ));
                        }
                    }
                    let row = lines_of
                        .entry(((*page).to_string(), (*row).to_string()))
                        .or_default();
                    match *column {
                        "c1" => row.0 = lines.len(),
                        "c2" => row.1 = lines.len(),
                        _ => {}
                    }
                }
                rows += lines_of.len();
                let grew = lines_of
                    .values()
                    .filter(|(label, entry)| label > entry)
                    .count();
                if grew > 0 {
                    *taller.entry(sample.sample.to_string()).or_default() += grew;
                }
            }
        }
        assert!(
            problems.is_empty(),
            "{} lines outside their row, of {rows} rows:\n{}",
            problems.len(),
            problems.join("\n")
        );
        assert!(rows > 0, "the samples print entries on an extra sheet");
        let named: BTreeMap<String, usize> = TALLER
            .iter()
            .map(|(sample, rows)| ((*sample).to_string(), *rows))
            .collect();
        assert_eq!(taller, named, "of {rows} rows");
    }
}
