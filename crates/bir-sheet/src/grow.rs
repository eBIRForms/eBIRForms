//! Added rows grow their own table on the form's pages.
//!
//! A schedule's rows past the ones its form prints (the official program's
//! "(add more...)" rows, and rows a form adds to its own table) print inside
//! the table, right under its last printed row, the anchor: each added row is
//! a copy of the anchor row, keyed to the added row's own values and numbered
//! after the anchor (1700's 4.1, 4.2, …). Everything below the anchor moves
//! down; what no longer fits on the page goes onto new pages right after it,
//! each carrying the page's header (form number, title, TIN, name) and
//! labelled after the page it continues ("Page 2-A"), and a table cut there
//! repeats its column heading first.
//!
//! The rows are grown in the sheet itself, before it is filled, so a grown
//! sheet fills, lays out and validates as any other.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use serde_json::Value;

use crate::added_rows::{added_key, added_rows_on_sheet};
use crate::continuation::PopupScheduleDef;
use crate::model::{
    CellData, FormPageData, InputData, RectRule, RuleData, SheetData, SheetPaperData, TextData,
    WriterCellsData,
};
use crate::tall_rows::TallerCells;

/// Whether a page the added rows push onto prints the source page's barcode
/// image. Its code text (such as "1700 01/18ENCS P2") prints either way.
pub(crate) const OVERFLOW_PAGE_PRINTS_BARCODE: bool = false;

/// The note an added row of a subtotalled anchor prints beside its number:
/// its amounts are already inside the anchor row's.
const PART_OF_ROW: &str = "part of row";

/// The thickest a rule is and still a line, in sheet units.
pub(crate) const LINE_MAX: f64 = 2.0;

/// CSS pixels per sheet unit, as the print engine counts them.
const PX_PER_UNIT: f64 = 4.0 / 3.0;

/// The most pages one page's added rows push onto.
const MAX_OVERFLOW_PAGES: usize = 200;

/// The letters of the `index`-th page (0 for the first) that continues a
/// page: A, B, …, Z, AA.
fn overflow_letters(index: usize) -> String {
    let mut letters = String::new();
    let mut n = index + 1;
    while n > 0 {
        n -= 1;
        letters.insert(0, char::from(b'A' + (n % 26) as u8));
        n /= 26;
    }
    letters
}

/// `text` with its "Page N" continued by `letters` ("Page 2" → "Page 2-A"),
/// wherever in the caption it stands, and that label alone; `None` when it
/// names no page. The page is named by its place in the form, `number`: BIR's
/// 2000 prints "Page 1" on its second page too.
fn relabel(text: &str, number: usize, letters: &str) -> Option<(String, String)> {
    let mut from = 0;
    while let Some(at) = text[from..].find("Page ") {
        let start = from + at + "Page ".len();
        let digits = text[start..].bytes().take_while(u8::is_ascii_digit).count();
        if digits > 0 {
            let end = start + digits;
            return Some((
                format!("{}{number}-{letters}{}", &text[..start], &text[end..]),
                format!("Page {number}-{letters}"),
            ));
        }
        from = start;
    }
    None
}

/// The name of a sheet's page `number` (counted from 1, lettered pages
/// included) as its paper prints it: a lettered page's own label ("Page
/// 2-A"), any other page's number among the form's own pages.
pub(crate) fn printed_page_name(data: &SheetData, number: usize) -> String {
    let lettered = |page: &FormPageData| {
        page.captions
            .iter()
            .filter(|text| text.id.contains(LETTERED_ID))
            .find_map(|text| {
                text.text.match_indices("Page ").find_map(|(at, _)| {
                    let name = text.text[at + "Page ".len()..]
                        .split(char::is_whitespace)
                        .next()?;
                    let (digits, letters) = name.split_once('-')?;
                    let named = !digits.is_empty()
                        && digits.bytes().all(|byte| byte.is_ascii_digit())
                        && !letters.is_empty()
                        && letters.bytes().all(|byte| byte.is_ascii_uppercase());
                    named.then(|| format!("Page {name}"))
                })
            })
    };
    let pages: usize = data.papers.iter().map(|paper| paper.pages.len()).sum();
    // An extra sheet's own number goes on from the form's last page.
    let mut own = number.saturating_sub(pages);
    let mut name = None;
    for page in data
        .papers
        .iter()
        .flat_map(|paper| &paper.pages)
        .take(number)
    {
        name = lettered(page);
        own += usize::from(name.is_none());
    }
    name.unwrap_or_else(|| format!("Page {own}"))
}

/// What the ids of a lettered page's copied header hold and no other id does.
const LETTERED_ID: char = '@';

/// A sheet grown by its added rows, and the schedules grown in it.
pub(crate) struct GrownSheet {
    pub(crate) data: SheetData,
    /// The values the grown sheet prints beyond the return's own: each
    /// "Other Selected ATC" line's total, and each date a lettered page's
    /// header repeats, by its key.
    pub(crate) fields: BTreeMap<String, String>,
    /// The label of each page the rows were carried on to ("Page 2-A"), in
    /// print order.
    pub(crate) page_labels: Vec<String>,
}

/// The labels ("Page 2-A", "Page 2-B") of the pages a return's added rows
/// and long texts are carried on to, in print order: none when it all fits on
/// the form's own pages.
///
/// `slug` names the form's sheet and `fields` is its print map, as for
/// [`crate::fill_sheet`], which lays the return out in the same way. No sheet
/// is filled for it, so that the app can ask after every edit.
///
/// # Errors
///
/// When no sheet is embedded for `slug`, or it does not load.
pub fn overflow_page_labels(
    slug: &str,
    fields: &BTreeMap<String, String>,
) -> Result<Vec<String>, crate::SheetDataError> {
    let sheet = crate::shared_sheet(slug)?;
    let fields = crate::printable::printable_fields(fields);
    Ok(grow_sheet(&sheet, &fields).map_or_else(Vec::new, |grown| grown.page_labels))
}

/// How a column names an added row's key: added row `n` is row
/// `last + n` of the column's key template.
#[derive(Debug)]
pub(crate) struct AddedKey {
    template: String,
    last: usize,
}

impl AddedKey {
    pub(crate) fn new(template: impl Into<String>, last: usize) -> Self {
        Self {
            template: template.into(),
            last,
        }
    }

    /// The key of added row `n`.
    pub(crate) fn key(&self, n: usize) -> String {
        added_key(&self.template, self.last + n)
    }

    /// The added row a key names, if it is one of this column's.
    fn row_of(&self, key: &str) -> Option<usize> {
        let (prefix, suffix) = self.template.split_once("{n}")?;
        let middle = key.strip_prefix(prefix)?.strip_suffix(suffix)?;
        if middle.is_empty() || !middle.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        middle
            .parse::<usize>()
            .ok()?
            .checked_sub(self.last)
            .filter(|n| *n > 0)
    }
}

/// The highest row index the sheet prints of a registry table the form
/// fills by adding rows to itself (1601-C Schedule I, the 2200 schedules):
/// its added row `n` is row `last + n`, printed under the last one.
pub(crate) fn last_printed_row(
    definition: &PopupScheduleDef,
    printed: &HashSet<String>,
) -> Option<usize> {
    definition
        .columns
        .iter()
        .flat_map(|column| {
            (0..=MAX_PRINTED_ROW).filter(|n| printed.contains(&added_key(column.key_template, *n)))
        })
        .max()
}

/// The highest row index looked for on a sheet.
const MAX_PRINTED_ROW: usize = 200;

/// Every print key of `data`.
pub(crate) fn printed_keys(data: &SheetData) -> HashSet<String> {
    keyed_ids(data).into_values().collect()
}

/// One table with added rows.
struct Table {
    /// The anchor row's printed number or letter.
    anchor: String,
    /// What dotted added rows are numbered under.
    number: String,
    /// Each anchor cell's print key, with its added rows' keys.
    columns: Vec<(String, AddedKey)>,
    /// How added row `n` is numbered.
    numbering: Numbering,
    /// The added rows filled in.
    rows: usize,
    /// The line totalling the added rows under the anchor row, if the form
    /// has one.
    subtotal: Option<Subtotal>,
}

/// The line under a table's anchor row that totals its added rows, made
/// from the line under the table: "Other Selected ATC", its note naming the
/// rows, and their total in the line's amount.
struct Subtotal {
    key: String,
    value: String,
    note: String,
}

/// The tables whose added rows the form totals on a line of their own under
/// the anchor row, numbered on from the anchor's row ids (1601-EQ's rows 7,
/// 8, … under item 18): `(sheet, table heading, the anchor row's printed
/// number, the summed column's key stem)`.
const SUBTOTAL_TABLES: &[(&str, &str, &str, &str)] = &[
    ("1601eq-2019", "Part II", "18", "frm1601EQ:txtTaxbeWithHeld"),
    (
        "1601-fq-2020",
        "Part II",
        "19",
        "frm1601FQ:txtTaxbeWithHeld",
    ),
];

/// A table of a form whose rows are its numbered items (13 to 17), so that
/// no caption names it a schedule: the form adds rows to it and totals them
/// on a line of their own, as the tables of [`SUBTOTAL_TABLES`].
pub(crate) struct ItemTable {
    pub(crate) slug: &'static str,
    pub(crate) heading: &'static str,
    /// The anchor row's printed number.
    anchor: &'static str,
    /// The anchor row's place in the table: its keys' row index.
    pub(crate) last: usize,
    /// The summed column's key stem.
    summed: &'static str,
    /// Each column's key template, `{n}` the row.
    pub(crate) columns: &'static [&'static str],
}

impl ItemTable {
    /// Each anchor cell's print key, with its added rows' keys.
    pub(crate) fn columns(&self) -> Vec<(String, AddedKey)> {
        self.columns
            .iter()
            .map(|template| {
                (
                    added_key(template, self.last),
                    AddedKey::new(*template, self.last),
                )
            })
            .collect()
    }
}

/// Part II of 1600-PT and 1600-VT: the ATCs past the five the form prints
/// (its "Other Selected ATC" rows).
pub(crate) const ITEM_TABLES: &[ItemTable] = &[
    ItemTable {
        slug: "1600-pt-2018",
        heading: "Part II",
        anchor: "17",
        last: 5,
        summed: "frm1600PT:txtPg1P2TaxWithheld",
        columns: &[
            "frm1600PT:txtAtcCd{n}",
            "frm1600PT:txtPg1P2TaxBase{n}",
            "derived:rate{n}",
            "frm1600PT:txtPg1P2TaxWithheld{n}",
        ],
    },
    ItemTable {
        slug: "1600-vt-2018",
        heading: "Part II",
        anchor: "17",
        last: 5,
        summed: "frm1600VT:txtPg1P2TaxWithheld",
        columns: &[
            "frm1600VT:txtAtcCd{n}",
            "frm1600VT:txtPg1P2TaxBase{n}",
            "derived:rate{n}",
            "frm1600VT:txtPg1P2TaxWithheld{n}",
        ],
    },
];

/// The label of the line totalling the added rows.
const SUBTOTAL_LABEL: &str = "Other Selected ATC";

/// An amount in centavos, as the return writes it ("1,234.50", "-12").
fn centavos(text: &str) -> Option<i64> {
    let text: String = text
        .chars()
        .filter(|c| *c != ',' && !c.is_whitespace())
        .collect();
    let negative = text.starts_with('-') || text.starts_with('(');
    let figures = text.trim_matches(|c| matches!(c, '-' | '(' | ')'));
    if figures.is_empty() {
        return None;
    }
    let (whole, fraction) = figures.split_once('.').unwrap_or((figures, ""));
    let whole: i64 = if whole.is_empty() {
        0
    } else {
        whole.parse().ok()?
    };
    let fraction: i64 = format!("{fraction:0<2}").get(..2)?.parse().ok()?;
    let value = whole * 100 + fraction;
    Some(if negative { -value } else { value })
}

/// Centavos as an amount with grouped pesos: "10,397.53".
fn amount(centavos: i64) -> String {
    let pesos = (centavos.abs() / 100).to_string();
    let mut grouped = String::new();
    for (index, digit) in pesos.chars().enumerate() {
        if index > 0 && (pesos.len() - index).is_multiple_of(3) {
            grouped.push(',');
        }
        grouped.push(digit);
    }
    let sign = if centavos < 0 { "-" } else { "" };
    format!("{sign}{grouped}.{:02}", centavos.abs() % 100)
}

impl Subtotal {
    /// The line for added rows `last + 1 ..= last + rows` of the column
    /// `stem`.
    fn new(
        data: &SheetData,
        heading: &str,
        stem: &str,
        last: usize,
        rows: usize,
        fields: &BTreeMap<String, String>,
    ) -> Self {
        let total: i64 = (1..=rows)
            .filter_map(|n| fields.get(&format!("{stem}{}", last + n)))
            .filter_map(|value| centavos(value))
            .sum();
        let (first, end) = (last + 1, last + rows);
        let note = match rows {
            1 => format!("(row {first} below, which is part of this line)"),
            2 => format!("(sum of rows {first} and {end} below, which are part of this line)"),
            _ => format!("(sum of rows {first} to {end} below, which are part of this line)"),
        };
        Self {
            key: format!("grow:subtotal:{}:{heading}", data.slug),
            value: amount(total),
            note,
        }
    }
}

enum Numbering {
    /// `{anchor}.{n}`, the anchor holding the added rows' subtotal.
    Dotted,
    /// The rows go on counting from the anchor's number.
    Counting(usize),
    /// The rows print no number, as a form's own added rows do.
    Unnumbered,
}

impl Table {
    fn number(&self, n: usize) -> Option<String> {
        match self.numbering {
            Numbering::Dotted => Some(format!("{}.{n}", self.number)),
            Numbering::Counting(anchor) => Some((anchor + n).to_string()),
            Numbering::Unnumbered => None,
        }
    }

    /// The name of added row `n` in a label: its printed number, or for an
    /// unnumbered table its place under the anchor row.
    fn row_name(&self, n: usize) -> RowName {
        self.number(n).map_or_else(
            || {
                let last = self.columns.first().map_or(0, |(_, added)| added.last);
                RowName::Under { n, last }
            },
            RowName::Printed,
        )
    }
}

/// How a label names an added row.
enum RowName {
    /// The number the row prints.
    Printed(String),
    /// Row `n` under the anchor row, which its own label numbers (its keys
    /// may count from 0); `last` is the anchor's number where it does not.
    Under { n: usize, last: usize },
}

/// The label of an anchor cell's join, `printed`, renamed for the added row
/// `row`: its row number (with the anchor row's own name in brackets after
/// it) becomes the added row's, or the added row is named after it.
fn added_row_label(printed: &str, row: &RowName) -> String {
    let name = |anchor: Option<usize>| match row {
        RowName::Printed(number) => number.clone(),
        RowName::Under { n, last } => (anchor.unwrap_or(*last) + n).to_string(),
    };
    let numbered = printed.find(" row ").and_then(|at| {
        let after = &printed[at + 5..];
        let digits = after.bytes().take_while(u8::is_ascii_digit).count();
        Some((at, after[..digits].parse().ok()?, &after[digits..]))
    });
    let Some((at, anchor, mut rest)) = numbered else {
        return format!("{printed}, row {}", name(None));
    };
    let row = name(Some(anchor));
    // A row's name holds a figure ("(XM060 other 2)"); a column's letter
    // ("(C) Description") stays.
    if let Some(named) = rest.strip_prefix(" (")
        && let Some(close) = named.find(')')
        && named[..close].bytes().any(|byte| byte.is_ascii_digit())
    {
        rest = &named[close + 1..];
    }
    format!("{} row {row}{rest}", &printed[..at])
}

/// The form tables whose added rows go on counting from the anchor: the
/// official form numbers them (2000-OT Schedule 1.A: 1, 2, 3, …).
const COUNTING_TABLES: &[(&str, &str)] = &[("2000-ot-2018", "1.A")];

/// `key` with the number it counts its row by left open, when it is the key
/// `above` (the same column's, one row up) counted on by one and otherwise
/// the same: `drpATCCode2` under `drpATCCode1`.
fn counted_key(above: &str, key: &str) -> Option<AddedKey> {
    let bytes = key.as_bytes();
    let mut at = 0;
    while at < bytes.len() {
        if !bytes[at].is_ascii_digit() {
            at += 1;
            continue;
        }
        let end = at
            + bytes[at..]
                .iter()
                .take_while(|byte| byte.is_ascii_digit())
                .count();
        if let Ok(row) = key[at..end].parse::<usize>()
            && row > 0
            && format!("{}{}{}", &key[..at], row - 1, &key[end..]) == above
        {
            return Some(AddedKey::new(
                format!("{}{{n}}{}", &key[..at], &key[end..]),
                row,
            ));
        }
        at = end;
    }
    None
}

/// The keyed cells of a table's anchor row that `columns` leaves out, each
/// with its added rows' keys: a cell printing what the row above prints in
/// the same column, counted on by one (2000's ATC and payment date, 1801's
/// Classification, 1601-FQ's rate in whole percent and tenths). So an added
/// row prints every cell its anchor row prints.
pub(crate) fn counted_columns(
    data: &SheetData,
    keys: &HashMap<String, String>,
    columns: &[(String, AddedKey)],
) -> Vec<(String, AddedKey)> {
    let mut found: Vec<(String, AddedKey)> = Vec::new();
    for page in data.papers.iter().flat_map(|paper| &paper.pages) {
        let anchors: Vec<&CellData> = page
            .cells
            .iter()
            .filter(|cell| {
                cell_key(cell, keys)
                    .is_some_and(|key| columns.iter().any(|(anchor, _)| anchor == key))
            })
            .collect();
        for cell in &page.cells {
            let Some(key) = cell_key(cell, keys) else {
                continue;
            };
            let in_row = anchors.iter().any(|anchor| {
                cell.y >= anchor.y - 0.5 && cell.y + cell.h <= anchor.y + anchor.h + 0.5
            });
            if !in_row
                || columns
                    .iter()
                    .chain(&found)
                    .any(|(anchor, _)| anchor == key)
            {
                continue;
            }
            let counted = page
                .cells
                .iter()
                .filter(|above| {
                    (above.x - cell.x).abs() < 0.5
                        && (above.w - cell.w).abs() < 0.5
                        && above.y < cell.y
                })
                .max_by(|a, b| a.y.total_cmp(&b.y))
                .and_then(|above| cell_key(above, keys))
                .and_then(|above| counted_key(above, key));
            if let Some(added) = counted {
                found.push((key.clone(), added));
            }
        }
    }
    found
}

/// A schedule the form's captions name row by row, that its return may add
/// rows to.
pub(crate) struct CaptionedTable {
    pub(crate) heading: String,
    /// The row index its first and last printed rows' keys carry.
    first: usize,
    pub(crate) last: usize,
    /// Each anchor cell's print key, with its added rows' keys.
    pub(crate) columns: Vec<(String, AddedKey)>,
}

/// Every [`CaptionedTable`] of `data` that neither the registry nor the
/// added rows' map holds.
pub(crate) fn captioned_tables(data: &SheetData) -> Vec<CaptionedTable> {
    let registry: Vec<&str> = crate::continuation::POPUP_SCHEDULES
        .iter()
        .filter(|definition| definition.slug == data.slug)
        .map(|definition| definition.heading)
        .collect();
    let mapped: HashSet<&str> = added_rows_on_sheet(&data.slug)
        .flat_map(|rows| rows.print_cells.iter().map(|(anchor, _)| *anchor))
        .collect();
    let keys = keyed_ids(data);
    let parsed: Value = serde_json::to_value(&data.writer_cells).unwrap_or(Value::Null);
    crate::continuation::discover_schedules(&parsed)
        .into_iter()
        .filter(|spec| {
            !registry
                .iter()
                .any(|heading| heading.eq_ignore_ascii_case(&spec.heading))
        })
        .filter_map(|spec| {
            let last = spec.columns.iter().map(|column| column.end_idx).max()?;
            let first = spec
                .columns
                .iter()
                .map(|column| column.start_idx)
                .min()
                .unwrap_or(1);
            let mut columns: Vec<_> = spec
                .columns
                .iter()
                .filter(|column| column.end_idx == last)
                .map(|column| {
                    (
                        format!("{}{last}", column.stem),
                        AddedKey::new(format!("{}{{n}}", column.stem), last),
                    )
                })
                .collect();
            if columns
                .iter()
                .any(|(anchor, _)| mapped.contains(anchor.as_str()))
            {
                return None;
            }
            columns.extend(counted_columns(data, &keys, &columns));
            Some(CaptionedTable {
                heading: spec.heading,
                first,
                last,
                columns,
            })
        })
        .collect()
}

/// The tables of `data` with rows added in `fields`.
fn tables(data: &SheetData, fields: &BTreeMap<String, String>) -> Vec<Table> {
    let filled = |key: &String| {
        fields
            .get(key)
            .is_some_and(|value| !value.trim().is_empty())
    };
    let added_rows = |columns: &[(String, AddedKey)]| {
        fields
            .keys()
            .filter(|key| filled(key))
            .filter_map(|key| columns.iter().find_map(|(_, added)| added.row_of(key)))
            .max()
            .unwrap_or(0)
    };
    let mut tables = Vec::new();
    for rows in added_rows_on_sheet(&data.slug) {
        let columns: Vec<_> = rows
            .print_cells
            .iter()
            .map(|(anchor, template)| (anchor.to_string(), AddedKey::new(*template, 0)))
            .collect();
        // A popup that starts with the anchor's own row grows from its
        // second row on, and then prints every row under the anchor.
        let count = match added_rows(&columns) {
            1 if rows.seeded => 0,
            count => count,
        };
        if count > 0 {
            tables.push(Table {
                anchor: rows.anchor.to_string(),
                number: rows.number.to_string(),
                columns,
                numbering: Numbering::Dotted,
                rows: count,
                subtotal: None,
            });
        }
    }
    // The registry tables the form grows itself: unnumbered rows under its
    // last printed row. Parts of one table that share a column (2200-P's
    // two parts of one row) grow as one table, counting the rows by every
    // column of each.
    let printed = printed_keys(data);
    let mut on_form: Vec<Table> = Vec::new();
    for definition in crate::continuation::POPUP_SCHEDULES
        .iter()
        .filter(|definition| {
            definition.slug == data.slug
                && added_rows_on_sheet(&data.slug).all(|rows| rows.heading != definition.heading)
        })
    {
        let Some(last) = last_printed_row(definition, &printed) else {
            continue;
        };
        let columns: Vec<_> = definition
            .columns
            .iter()
            .map(|column| {
                (
                    added_key(column.key_template, last),
                    AddedKey::new(column.key_template, last),
                )
            })
            .collect();
        let count = added_rows(&columns);
        let columns: Vec<_> = columns
            .into_iter()
            .filter(|(anchor, _)| printed.contains(anchor))
            .collect();
        let shared = on_form.iter_mut().find(|table| {
            table
                .columns
                .iter()
                .any(|(anchor, _)| columns.iter().any(|(other, _)| other == anchor))
        });
        match shared {
            Some(table) => {
                for column in columns {
                    if table.columns.iter().all(|(anchor, _)| *anchor != column.0) {
                        table.columns.push(column);
                    }
                }
                table.rows = table.rows.max(count);
            }
            None => on_form.push(Table {
                anchor: String::new(),
                number: String::new(),
                columns,
                numbering: Numbering::Unnumbered,
                rows: count,
                subtotal: None,
            }),
        }
    }
    tables.extend(
        on_form
            .into_iter()
            .filter(|table| table.rows > 0 && !table.columns.is_empty()),
    );
    for table in ITEM_TABLES.iter().filter(|table| table.slug == data.slug) {
        let columns = table.columns();
        let count = added_rows(&columns);
        if count > 0 {
            tables.push(Table {
                anchor: table.anchor.to_string(),
                number: table.anchor.to_string(),
                columns,
                numbering: Numbering::Counting(table.last),
                rows: count,
                subtotal: Some(Subtotal::new(
                    data,
                    table.heading,
                    table.summed,
                    table.last,
                    count,
                    fields,
                )),
            });
        }
    }
    for CaptionedTable {
        heading,
        first,
        last,
        columns,
    } in captioned_tables(data)
    {
        let count = added_rows(&columns);
        if count > 0 {
            let anchor = if first == 0 { last + 1 } else { last };
            let totalled = SUBTOTAL_TABLES
                .iter()
                .find(|(slug, part, ..)| data.slug == *slug && heading.contains(part));
            let (label, numbering, subtotal) = match totalled {
                // The rows go on from the anchor's row id under their line.
                Some((_, _, label, stem)) => (
                    label.to_string(),
                    Numbering::Counting(anchor),
                    Some(Subtotal::new(data, &heading, stem, last, count, fields)),
                ),
                None if COUNTING_TABLES
                    .iter()
                    .any(|(slug, part)| data.slug == *slug && heading.contains(part)) =>
                {
                    (anchor.to_string(), Numbering::Counting(anchor), None)
                }
                None => (anchor.to_string(), Numbering::Unnumbered, None),
            };
            tables.push(Table {
                anchor: label,
                number: anchor.to_string(),
                columns,
                numbering,
                rows: count,
                subtotal,
            });
        }
    }
    tables
}

/// The print key of every cell and input a join fills, by its id.
pub(crate) fn joined_ids(cells: &WriterCellsData) -> HashMap<String, String> {
    let mut keys = HashMap::new();
    let mut put = |id: &str, key: &str| {
        keys.insert(id.to_string(), key.to_string());
    };
    for join in &cells.joins {
        join.html_ids
            .iter()
            .for_each(|id| put(id, &join.writer_key));
    }
    for join in &cells.money_joins {
        for money in &join.cells {
            for id in [
                Some(&money.peso_html_id),
                money.cent_html_id.as_ref(),
                money.decimal_html_id.as_ref(),
            ]
            .into_iter()
            .flatten()
            {
                put(id, &join.writer_key);
            }
        }
    }
    for join in &cells.peso_joins {
        join.html_ids
            .iter()
            .for_each(|id| put(id, &join.writer_key));
    }
    for join in &cells.date_joins {
        for id in [
            Some(&join.mm_html_id),
            join.dd_html_id.as_ref(),
            Some(&join.yyyy_html_id),
        ]
        .into_iter()
        .flatten()
        {
            put(id, &join.writer_key);
        }
    }
    for join in &cells.xbox_joins {
        join.html_ids
            .iter()
            .for_each(|id| put(id, &join.writer_key));
    }
    for join in &cells.derived_joins {
        put(&join.html_id, &join.writer_key);
    }
    keys
}

/// The print key of every cell and input a join or the cell itself keys, by
/// its id.
pub(crate) fn keyed_ids(data: &SheetData) -> HashMap<String, String> {
    let mut keys = joined_ids(&data.writer_cells);
    for page in data.papers.iter().flat_map(|paper| &paper.pages) {
        for cell in &page.cells {
            if !cell.writer_key.is_empty() {
                keys.insert(cell.id.clone(), cell.writer_key.clone());
            }
        }
    }
    keys
}

/// Every id a cell answers to: its own, its inputs' and its slots' inputs'.
fn cell_ids(cell: &CellData) -> impl Iterator<Item = &str> {
    std::iter::once(cell.id.as_str())
        .chain(cell.inputs.iter().map(|input| input.id.as_str()))
        .chain(
            cell.comb_slots
                .iter()
                .filter_map(|slot| slot.input.as_ref().map(|input| input.id.as_str())),
        )
}

/// The print key a cell prints, if any.
fn cell_key<'a>(cell: &CellData, keys: &'a HashMap<String, String>) -> Option<&'a String> {
    cell_ids(cell).find_map(|id| keys.get(id))
}

/// A page item's vertical extent on the page.
pub(crate) fn rule_extent(rule: &RuleData) -> (f64, f64) {
    let span = |m: [f64; 6], y: f64, h: f64| {
        let (a, b) = (m[3] * y + m[5], m[3] * (y + h) + m[5]);
        (a.min(b), a.max(b))
    };
    match rule {
        RuleData::Rect(rect) => span(rect.matrix, rect.y, rect.h),
        RuleData::Image(image) => span(image.matrix, image.y, image.h),
        RuleData::Path(path) => {
            let numbers: Vec<f64> = path
                .d
                .split(|ch: char| !(ch.is_ascii_digit() || ch == '.' || ch == '-'))
                .filter_map(|part| part.parse().ok())
                .collect();
            let ys = numbers.iter().skip(1).step_by(2);
            let m = path.matrix;
            let (lo, hi) = ys.fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), y| {
                let page = m[3] * y + m[5];
                (lo.min(page), hi.max(page))
            });
            if lo.is_finite() { (lo, hi) } else { (0.0, 0.0) }
        }
    }
}

pub(crate) fn text_extent(text: &TextData) -> (f64, f64) {
    let top = text.transform[3] * text.y + text.transform[5];
    (
        top,
        top + text.line_height.max(text.h) * text.transform[3].abs(),
    )
}

/// A caption's extent for a cut to keep whole: what its letters cover. Its
/// line's box runs past them above the capitals and, where no letter goes
/// below the line, under it, and may hang over the row it stands in.
pub(crate) fn ink_extent(text: &TextData) -> (f64, f64) {
    let (y0, y1) = text_extent(text);
    let line = y1 - y0;
    let below = text.text.chars().any(|c| "gjpqyQ,;()[]{}|_/".contains(c));
    (
        y0 + line * 0.15,
        y1 - line * if below { 0.03 } else { 0.18 },
    )
}

/// Moves a rule down by `dy` page units. A rectangle keeps its page's matrix
/// (lines of one matrix are joined where they meet) and moves within it.
pub(crate) fn shift_rule(rule: &mut RuleData, dy: f64) {
    match rule {
        RuleData::Rect(rect) if rect.matrix[3] > 0.0 => rect.y += dy / rect.matrix[3],
        RuleData::Rect(rect) => rect.matrix[5] += dy,
        RuleData::Image(image) => image.matrix[5] += dy,
        RuleData::Path(path) => path.matrix[5] += dy,
    }
}

/// Moves a caption down by `dy` page units: one its matrix only scales
/// (upright, or condensed as 1701-A's Part V heading) by its own box, its
/// place and its baseline (the pivot is the box's own, so it moves along and
/// the caption moves by `dy` whatever the scale), so that what reads its
/// place from the box sees where it prints; a turned one by its matrix.
pub(crate) fn shift_text(text: &mut TextData, dy: f64) {
    if text.transform[1] == 0.0 && text.transform[2] == 0.0 {
        text.y += dy;
        text.anchor_y += dy;
    } else {
        text.transform[5] += dy;
    }
}

/// The room kept between an added row's number and the cell right of it.
const NUMBER_PAD: f64 = 1.0;

/// The white between an added row's number and the value after it in one
/// cell, as the form's own rows leave.
const VALUE_GAP: f64 = 2.5;

/// The narrowest an added row's number is condensed to before its size goes
/// down.
const NUMBER_MIN_CONDENSE: f64 = 0.7;

/// How a table's added-row numbers are narrowed to fit the space their
/// anchor's number has before the next cell: condensed first, as the form
/// condenses its own captions, then smaller. One fit serves every number of
/// the table, so 42.1 prints as 42.12 does.
#[derive(Clone, Copy)]
struct NumberFit {
    condense: f64,
    size: f64,
}

impl NumberFit {
    /// The fit `widest` needs in `room` at the anchor number's face, if it is
    /// wider than that.
    fn of(anchor: &TextData, widest: &str, room: f64) -> Option<Self> {
        if !room.is_finite() || room <= 0.0 || anchor.align != crate::TextAlign::Left {
            return None;
        }
        let width = crate::continuation::arimo_width_pt_weight(widest, anchor.size, anchor.weight)
            * anchor.transform[0];
        if width <= room {
            return None;
        }
        let condense = (room / width).max(NUMBER_MIN_CONDENSE);
        let size = if width * condense > room {
            anchor.size * room / (width * condense)
        } else {
            anchor.size
        };
        Some(Self { condense, size })
    }

    /// Narrows `number`, condensed about its left edge, which stays where
    /// the anchor's number starts.
    fn apply(self, number: &mut TextData) {
        number.pivot[0] = 0.0;
        number.transform[0] *= self.condense;
        number.size = self.size;
    }
}

/// The room `number` has in its row, from its left edge: back to the line or
/// cell edge left of it, and on to the next cell, box or value.
fn number_room(number: &TextData, cells: &[CellData], rules: &[RuleData]) -> (f64, f64) {
    let left = number.x + number.transform[4];
    let (y0, y1) = text_extent(number);
    let middle = f64::midpoint(y0, y1);
    // A box drawn in the cell (1700's check boxes) bounds it too.
    let drawn: Vec<(f64, f64)> = rules
        .iter()
        .filter_map(|rule| {
            let RuleData::Rect(rect) = rule else {
                return None;
            };
            let (y0, y1) = rule_extent(rule);
            let (x0, x1) = rect_across(rect);
            (is_dark(&rect.fill) && x1 - x0 <= LINE_MAX && y0 < middle && y1 > middle)
                .then_some((x0, x1))
        })
        .collect();
    let before = cells
        .iter()
        .map(|cell| cell.x)
        .chain(drawn.iter().map(|line| line.1))
        .filter(|x| *x <= left)
        .fold(f64::NEG_INFINITY, f64::max);
    let after = cells
        .iter()
        .map(|cell| cell.x)
        .chain(drawn.iter().map(|line| line.0))
        .filter(|x| *x > left + 1.0)
        .fold(f64::INFINITY, f64::min);
    (left - before - NUMBER_PAD, after - left - NUMBER_PAD)
}

/// How the numbers of rows that count on from their table's last row stay
/// clear of the values beside them: a longer number (10 after 9) starts
/// further left, as the forms' own do, and where that is not enough every
/// number of the table is narrowed alike.
struct CountedFit {
    room: f64,
    narrowed: Option<NumberFit>,
}

impl CountedFit {
    fn of(anchor: &TextData, rows: usize, cells: &[CellData], rules: &[RuleData]) -> Self {
        let (before, mut room) = number_room(anchor, cells, rules);
        // A value printing right after the number, in the same cell.
        let left = anchor.x + anchor.transform[4];
        for cell in cells {
            for input in &cell.inputs {
                let start = cell.x + input.inset[3] - left;
                if input.style.align == crate::TextAlign::Left && start > 1.0 {
                    room = room.min(start);
                }
            }
        }
        let widest = (1..=rows)
            .filter_map(|n| counted_ordinal(&anchor.text, n))
            .map(|number| (number_width(anchor, &number), number))
            .max_by(|a, b| a.0.total_cmp(&b.0));
        let before = if before.is_finite() {
            before.max(0.0)
        } else {
            0.0
        };
        Self {
            room,
            narrowed: widest
                .and_then(|(_, number)| NumberFit::of(anchor, number.trim(), room + before)),
        }
    }

    fn apply(&self, number: &mut TextData) {
        if let Some(fit) = self.narrowed {
            fit.apply(number);
        }
        let over = number_width(number, &number.text) - self.room;
        if number.align == crate::TextAlign::Left && over > 0.0 && over.is_finite() {
            number.transform[4] -= over;
        }
    }
}

/// The width of `number` set as `like` is.
fn number_width(like: &TextData, number: &str) -> f64 {
    crate::continuation::arimo_width_pt_weight(number.trim(), like.size, like.weight)
        * like.transform[0]
}

pub(crate) fn shift_cell(cell: &mut CellData, dy: f64) {
    cell.y += dy;
    if let Some(hit) = &mut cell.hit_box {
        hit.y += dy;
    }
    for slot in &mut cell.comb_slots {
        slot.y += dy;
    }
}

/// A rectangle's piece between page heights `top` and `bottom`.
fn rect_piece(rule: &RuleData, top: f64, bottom: f64) -> Option<RuleData> {
    let RuleData::Rect(rect) = rule else {
        return None;
    };
    let scale = rect.matrix[3];
    if scale <= 0.0 {
        return None;
    }
    let (y0, y1) = rule_extent(rule);
    let (from, to) = (y0.max(top), y1.min(bottom));
    if to - from <= 0.05 {
        return None;
    }
    let mut piece = rect.clone();
    piece.y = (from - rect.matrix[5]) / scale;
    piece.h = (to - from) / scale;
    Some(RuleData::Rect(piece))
}

fn rename_input(input: &mut InputData, suffix: &str, renamed: &mut BTreeMap<String, String>) {
    let new = format!("{}{suffix}", input.id);
    renamed.insert(input.id.clone(), new.clone());
    input.id = new;
}

/// A copy of `cell` with every id given `suffix`, recorded in `renamed`.
fn renamed_cell(cell: &CellData, suffix: &str, renamed: &mut BTreeMap<String, String>) -> CellData {
    let mut copy = cell.clone();
    let id = format!("{}{suffix}", cell.id);
    renamed.insert(cell.id.clone(), id.clone());
    copy.id = id;
    for input in &mut copy.inputs {
        rename_input(input, suffix, renamed);
    }
    for slot in &mut copy.comb_slots {
        if let Some(input) = &mut slot.input {
            rename_input(input, suffix, renamed);
        }
    }
    copy
}

/// Joins the renamed cells of a page's header: each copied id prints the
/// same key as its original, so it joins the original's join; a date or a
/// derived value, whose join holds one set of cells, is joined once more on
/// the copied ones.
fn join_copies(data: &mut SheetData, renamed: &BTreeMap<String, String>) {
    let cells = &mut data.writer_cells;
    let id = |old: &String| renamed.get(old).cloned();
    for join in &mut cells.joins {
        let ids: Vec<_> = join.html_ids.iter().filter_map(id).collect();
        join.html_ids.extend(ids);
    }
    for join in &mut cells.money_joins {
        let parts: Vec<_> = join
            .cells
            .iter()
            .filter_map(|part| copied_money(part, renamed))
            .collect();
        join.cells.extend(parts);
    }
    for join in &mut cells.peso_joins {
        let ids: Vec<_> = join.html_ids.iter().filter_map(id).collect();
        join.html_ids.extend(ids);
    }
    for join in &mut cells.xbox_joins {
        let ids: Vec<_> = join.html_ids.iter().filter_map(id).collect();
        join.html_ids.extend(ids);
    }
    let dates: Vec<_> = cells
        .date_joins
        .iter()
        .filter_map(|join| {
            let mut copy = join.clone();
            copy.mm_html_id = id(&join.mm_html_id)?;
            copy.dd_html_id = join.dd_html_id.as_ref().and_then(id);
            copy.yyyy_html_id = id(&join.yyyy_html_id)?;
            // A sheet joins a date's key once: the copy has its own, which
            // `copied_dates` gives the date's value.
            let page = copy.mm_html_id.rsplit_once(LETTERED_ID)?.1;
            copy.writer_key = format!("{}{LETTERED_ID}{page}", join.writer_key);
            Some(copy)
        })
        .collect();
    cells.date_joins.extend(dates);
    let derived: Vec<_> = cells
        .derived_joins
        .iter()
        .filter_map(|join| {
            let mut copy = join.clone();
            copy.html_id = id(&join.html_id)?;
            // As for a date: one key each.
            let page = copy.html_id.rsplit_once(LETTERED_ID)?.1;
            copy.writer_key = format!("{}{LETTERED_ID}{page}", join.writer_key);
            Some(copy)
        })
        .collect();
    cells.derived_joins.extend(derived);
}

/// The value of each date a lettered page's header repeats, by the copy's key.
fn copied_dates(data: &SheetData, fields: &BTreeMap<String, String>) -> BTreeMap<String, String> {
    data.writer_cells
        .date_joins
        .iter()
        .filter_map(|join| {
            let (source, _) = join.writer_key.rsplit_once(LETTERED_ID)?;
            Some((join.writer_key.clone(), fields.get(source)?.clone()))
        })
        .collect()
}

fn copied_money(
    part: &crate::model::MoneyCells,
    renamed: &BTreeMap<String, String>,
) -> Option<crate::model::MoneyCells> {
    let id = |old: &String| renamed.get(old).cloned();
    let mut copy = part.clone();
    copy.peso_html_id = id(&part.peso_html_id)?;
    copy.cent_html_id = part.cent_html_id.as_ref().and_then(id);
    copy.decimal_html_id = part.decimal_html_id.as_ref().and_then(id);
    Some(copy)
}

/// Adds a join for each join of an anchor cell copied into added row `n`: on
/// the copy's ids, keyed by the added row's key (`rekey` maps an anchor key
/// to it; a join it maps to `None` is not copied).
fn join_added_row(
    data: &mut SheetData,
    renamed: &BTreeMap<String, String>,
    rekey: &dyn Fn(&str) -> Option<String>,
    row: Option<&RowName>,
) {
    let cells = &mut data.writer_cells;
    let id = |old: &String| renamed.get(old).cloned();
    let label = |printed: &Option<String>| match (printed, row) {
        (Some(printed), Some(row)) => Some(added_row_label(printed, row)),
        _ => printed.clone(),
    };
    let mut joins = Vec::new();
    for join in &cells.joins {
        let ids: Vec<_> = join.html_ids.iter().filter_map(id).collect();
        if let (false, Some(key)) = (ids.is_empty(), rekey(&join.writer_key)) {
            let mut copy = join.clone();
            copy.writer_key = key;
            copy.html_ids = ids;
            copy.printed = label(&join.printed);
            joins.push(copy);
        }
    }
    cells.joins.extend(joins);
    let mut money = Vec::new();
    for join in &cells.money_joins {
        let parts: Vec<_> = join
            .cells
            .iter()
            .filter_map(|part| copied_money(part, renamed))
            .collect();
        if let (false, Some(key)) = (parts.is_empty(), rekey(&join.writer_key)) {
            let mut copy = join.clone();
            copy.writer_key = key;
            copy.cells = parts;
            copy.printed = label(&join.printed);
            money.push(copy);
        }
    }
    cells.money_joins.extend(money);
    let mut pesos = Vec::new();
    for join in &cells.peso_joins {
        let ids: Vec<_> = join.html_ids.iter().filter_map(id).collect();
        if let (false, Some(key)) = (ids.is_empty(), rekey(&join.writer_key)) {
            let mut copy = join.clone();
            copy.writer_key = key;
            copy.html_ids = ids;
            copy.printed = label(&join.printed);
            pesos.push(copy);
        }
    }
    cells.peso_joins.extend(pesos);
    let mut dates = Vec::new();
    for join in &cells.date_joins {
        let (Some(mm), Some(yyyy)) = (id(&join.mm_html_id), id(&join.yyyy_html_id)) else {
            continue;
        };
        if let Some(key) = rekey(&join.writer_key) {
            let mut copy = join.clone();
            copy.writer_key = key;
            copy.mm_html_id = mm;
            copy.dd_html_id = join.dd_html_id.as_ref().and_then(id);
            copy.yyyy_html_id = yyyy;
            copy.printed = label(&join.printed);
            dates.push(copy);
        }
    }
    cells.date_joins.extend(dates);
    let mut xboxes = Vec::new();
    for join in &cells.xbox_joins {
        let ids: Vec<_> = join.html_ids.iter().filter_map(id).collect();
        if let (false, Some(key)) = (ids.is_empty(), rekey(&join.writer_key)) {
            let mut copy = join.clone();
            copy.writer_key = key;
            copy.html_ids = ids;
            copy.printed = label(&join.printed);
            xboxes.push(copy);
        }
    }
    cells.xbox_joins.extend(xboxes);
    // What the print drops or pads in the table's own row (2200-AN's
    // preprinted "XG") it does in the added one.
    let rewrites: Vec<_> = cells
        .rewrites
        .iter()
        .filter_map(|rewrite| {
            let mut copy = rewrite.clone();
            copy.writer_key = rekey(&rewrite.writer_key)?;
            Some(copy)
        })
        .collect();
    for rewrite in rewrites {
        if !cells.rewrites.contains(&rewrite) {
            cells.rewrites.push(rewrite);
        }
    }
}

/// One row slice of a table on a page: where its anchor row sits.
struct Slice {
    table: usize,
    top: f64,
    bottom: f64,
    /// The cells of the anchor row printing one of the table's columns.
    anchor_cells: Vec<usize>,
    /// The height of the line totalling the added rows, under the anchor
    /// row (none when the table has no such line).
    lead: f64,
}

impl Slice {
    fn pitch(&self) -> f64 {
        self.bottom - self.top
    }

    /// How far the table grows by `rows` added rows.
    fn grown(&self, rows: usize) -> f64 {
        self.lead + self.pitch() * rows as f64
    }
}

/// The anchor row slices of `tables` on `page`, lowest first.
fn slices(page: &FormPageData, tables: &[Table], keys: &HashMap<String, String>) -> Vec<Slice> {
    let mut slices = Vec::new();
    for (table_index, table) in tables.iter().enumerate() {
        let anchors: BTreeSet<&str> = table.columns.iter().map(|(key, _)| key.as_str()).collect();
        let mut cells: Vec<usize> = page
            .cells
            .iter()
            .enumerate()
            .filter(|(_, cell)| {
                cell_key(cell, keys).is_some_and(|key| anchors.contains(key.as_str()))
            })
            .map(|(index, _)| index)
            .collect();
        cells.sort_by(|a, b| page.cells[*a].y.total_cmp(&page.cells[*b].y));
        let mut group: Vec<Slice> = Vec::new();
        for index in cells {
            let cell = &page.cells[index];
            match group.last_mut() {
                Some(slice) if cell.y < slice.bottom - 1.0 => {
                    slice.bottom = slice.bottom.max(cell.y + cell.h);
                    slice.anchor_cells.push(index);
                }
                _ => group.push(Slice {
                    table: table_index,
                    top: cell.y,
                    bottom: cell.y + cell.h,
                    anchor_cells: vec![index],
                    lead: 0.0,
                }),
            }
        }
        // The totalling line is as tall as the line under the anchor row,
        // which it copies.
        if table.subtotal.is_some() {
            for slice in &mut group {
                slice.lead = page
                    .cells
                    .iter()
                    .filter(|cell| (cell.y - slice.bottom).abs() < 0.6)
                    .map(|cell| cell.h)
                    .fold(0.0, f64::max);
            }
        }
        slices.extend(group);
    }
    slices.sort_by(|a, b| b.bottom.total_cmp(&a.bottom));
    slices
}

/// Grows `slice` on `page` by `table`'s added rows: every item of the anchor
/// row copied once per added row under it, everything below moved down and
/// every line crossing the anchor row's bottom stretched.
fn grow_slice(
    page: &mut FormPageData,
    slice: &Slice,
    table: &Table,
    keys: &HashMap<String, String>,
    prefix: &str,
    renamed: &mut Vec<(BTreeMap<String, String>, usize)>,
) {
    let (top, bottom, pitch, lead) = (slice.top, slice.bottom, slice.pitch(), slice.lead);
    let grow = slice.grown(table.rows);
    let inside = |y0: f64, y1: f64| y0 >= top - 0.2 && y1 <= bottom + 1.0;
    let below = |y0: f64| y0 >= bottom - 0.5;

    // A fill running down from above into the row (a shaded column ending
    // with it) repeats as its piece within the row.
    let row_rules: Vec<RuleData> = page
        .rules
        .iter()
        .filter_map(|rule| {
            let (y0, y1) = rule_extent(rule);
            if inside(y0, y1) {
                Some(rule.clone())
            } else if y0 < top - 0.2 && y1 > top + 1.0 && y1 <= bottom + 1.0 {
                rect_piece(rule, top, y1)
            } else {
                None
            }
        })
        .collect();
    // Where the anchor row closes the table with a heavier line than the one
    // between its rows, that line goes under the last added row.
    let (row_rules, last_rules) = inner_lines(page, row_rules, (top, bottom));
    let row_texts: Vec<TextData> = page
        .captions
        .iter()
        .filter(|text| {
            let (y0, y1) = text_extent(text);
            y0 >= top - 0.5 && (y0 + y1) / 2.0 <= bottom + 0.5
        })
        .cloned()
        .collect();
    let row_cells: Vec<CellData> = page
        .cells
        .iter()
        .filter(|cell| cell.y >= top - 0.5 && cell.y + cell.h <= bottom + 0.5)
        .cloned()
        .collect();
    // The line under the anchor row, which the totalling line copies in
    // place before it moves down: its own lines and fills (the line at its
    // top stays the anchor row's), captions and cells.
    let line_end = bottom + lead + 1.0;
    let line_rules: Vec<RuleData> = page
        .rules
        .iter()
        .filter(|_| lead > 0.0)
        .filter_map(|rule| {
            let (y0, y1) = rule_extent(rule);
            if y0 >= bottom - 0.2 && y1 > bottom + 1.0 && y1 <= line_end {
                Some(rule.clone())
            } else if y0 < bottom - 0.2 && y1 > bottom + 1.0 && y1 <= line_end {
                rect_piece(rule, bottom, y1)
            } else {
                None
            }
        })
        .collect();
    let line_texts: Vec<TextData> = page
        .captions
        .iter()
        .filter(|_| lead > 0.0)
        .filter(|text| {
            let (y0, y1) = text_extent(text);
            y0 >= bottom - 0.5 && (y0 + y1) / 2.0 <= bottom + lead + 0.5
        })
        .cloned()
        .collect();
    let line_cells: Vec<CellData> = page
        .cells
        .iter()
        .filter(|_| lead > 0.0)
        .filter(|cell| cell.y >= bottom - 0.5 && cell.y + cell.h <= bottom + lead + 0.5)
        .cloned()
        .collect();

    for rule in &mut page.rules {
        let (y0, y1) = rule_extent(rule);
        if inside(y0, y1) {
            continue;
        }
        if below(y0) {
            shift_rule(rule, grow);
        } else if y0 < bottom - 0.5
            && y1 > bottom + 1.0
            && let RuleData::Rect(rect) = rule
            && rect.matrix[3] > 0.0
        {
            rect.h += grow / rect.matrix[3];
        }
    }
    for text in &mut page.captions {
        let (y0, y1) = text_extent(text);
        let in_row = y0 >= top - 0.5 && (y0 + y1) / 2.0 <= bottom + 0.5;
        if !in_row && below(y0) {
            shift_text(text, grow);
        }
    }
    for cell in &mut page.cells {
        let in_row = cell.y >= top - 0.5 && cell.y + cell.h <= bottom + 0.5;
        if !in_row && below(cell.y) {
            shift_cell(cell, grow);
        }
    }

    let anchors: BTreeSet<&str> = table.columns.iter().map(|(key, _)| key.as_str()).collect();
    // The anchor's number, and an empty label cell wide enough for the note.
    let ordinal = row_texts
        .iter()
        .find(|text| text.text.trim() == table.anchor)
        .cloned();
    // The cell of the row a caption stands in.
    let holds = |cell: &CellData, text: &TextData| {
        let (y0, y1) = text_extent(text);
        let (left, middle) = (text.x + text.transform[4], f64::midpoint(y0, y1));
        left >= cell.x - 0.5
            && left < cell.x + cell.w
            && middle >= cell.y
            && middle <= cell.y + cell.h
    };
    let note_room = matches!(table.numbering, Numbering::Dotted)
        && ordinal.as_ref().is_some_and(|ordinal| {
            row_cells.iter().any(|cell| {
                cell.w >= 100.0
                    && cell.inputs.is_empty()
                    && cell.comb_slots.is_empty()
                    && cell_key(cell, keys).is_none()
                    && holds(cell, ordinal)
            })
        });
    // A number standing right before its item's label (2550-Q's "42 Others
    // (Specify)") has no room for the added row's longer one: the added rows
    // print their number alone there, the label standing over them.
    let label_words: BTreeSet<String> = ordinal
        .as_ref()
        .filter(|_| matches!(table.numbering, Numbering::Dotted))
        .and_then(|ordinal| {
            let cell = row_cells.iter().find(|cell| holds(cell, ordinal))?;
            let words: Vec<&TextData> = row_texts
                .iter()
                .filter(|text| text.id != ordinal.id && holds(cell, text))
                .filter(|text| text.text.chars().any(char::is_alphabetic))
                .collect();
            let widest = (1..=table.rows)
                .filter_map(|n| table.number(n))
                .map(|number| {
                    crate::continuation::arimo_width_pt_weight(
                        &number,
                        ordinal.size,
                        ordinal.weight,
                    ) * ordinal.transform[0]
                })
                .fold(0.0, f64::max);
            let end = ordinal.x + ordinal.transform[4] + widest + NUMBER_PAD;
            words
                .iter()
                .any(|text| text.x + text.transform[4] < end)
                .then(|| words.iter().map(|text| text.id.clone()).collect())
        })
        .unwrap_or_default();
    if let Some(subtotal) = &table.subtotal {
        subtotal_line(
            page,
            subtotal,
            (&line_rules, &line_texts, &line_cells),
            &format!("{prefix}0"),
            renamed,
        );
    }
    // Every added row's number takes the fit its widest number needs.
    let number_fit = row_texts
        .iter()
        .find(|text| text.text.trim() == table.anchor)
        .and_then(|anchor| {
            let width = |number: &String| {
                crate::continuation::arimo_width_pt_weight(number, anchor.size, anchor.weight)
            };
            let widest = (1..=table.rows)
                .filter_map(|n| table.number(n))
                .max_by(|a, b| width(a).total_cmp(&width(b)))?;
            let (_, room) = number_room(anchor, &row_cells, &row_rules);
            NumberFit::of(anchor, &widest, room)
        });
    // A number standing in the cell of its row's own value (1702-MX's
    // Schedule 6): the added rows' values start after their longer numbers,
    // all at one place.
    let value_start = ordinal
        .as_ref()
        .filter(|_| matches!(table.numbering, Numbering::Dotted))
        .and_then(|ordinal| {
            let cell = row_cells
                .iter()
                .find(|cell| !cell.inputs.is_empty() && holds(cell, ordinal))?;
            let widest = (1..=table.rows)
                .filter_map(|n| table.number(n))
                .map(|number| {
                    crate::continuation::arimo_width_pt_weight(
                        &number,
                        ordinal.size,
                        ordinal.weight,
                    ) * ordinal.transform[0]
                })
                .fold(0.0, f64::max);
            let end = ordinal.x + ordinal.transform[4] + widest + VALUE_GAP;
            Some((cell.id.clone(), end - cell.x))
        });
    // An unnumbered table's anchor row that prints one ordinal: its added
    // rows count on from it.
    let counted = {
        let mut ordinals = row_texts
            .iter()
            .filter(|text| counted_ordinal(&text.text, 0).is_some());
        match (ordinals.next(), ordinals.next()) {
            (Some(ordinal), None) if matches!(table.numbering, Numbering::Unnumbered) => {
                Some(ordinal.id.clone())
            }
            _ => None,
        }
    };
    let counted_fit = counted
        .as_ref()
        .and_then(|id| row_texts.iter().find(|text| text.id == *id))
        .map(|anchor| CountedFit::of(anchor, table.rows, &row_cells, &row_rules));
    let mut copies: Vec<(usize, RuleData)> = Vec::new();
    for n in 1..=table.rows {
        let dy = lead + pitch * n as f64;
        let suffix = format!("{prefix}{n}");
        let lines = if n == table.rows {
            &last_rules
        } else {
            &row_rules
        };
        for rule in lines {
            let mut copy = rule.clone();
            shift_rule(&mut copy, dy);
            copies.push((n, copy));
        }
        for text in &row_texts {
            if label_words.contains(&text.id) {
                continue;
            }
            let mut copy = text.clone();
            copy.id = format!("{}{suffix}", text.id);
            if counted.as_deref() == Some(text.id.as_str())
                && let Some(number) = counted_ordinal(&text.text, n)
            {
                copy.text = number;
                if let Some(fit) = &counted_fit {
                    fit.apply(&mut copy);
                }
            } else if text.text.trim() == table.anchor {
                let Some(number) = table.number(n) else {
                    continue;
                };
                copy.text = number;
                if let Some(fit) = number_fit {
                    fit.apply(&mut copy);
                }
            }
            shift_text(&mut copy, dy);
            page.captions.push(copy);
        }
        if note_room && let Some(ordinal) = &ordinal {
            let mut note = ordinal.clone();
            note.id = format!("{}{suffix}-note", ordinal.id);
            note.text = format!("{PART_OF_ROW} {}", table.anchor);
            note.weight = 400;
            note.size = note.size.min(7.5);
            note.transform[4] += 22.0;
            shift_text(&mut note, dy);
            page.captions.push(note);
        }
        let mut ids = BTreeMap::new();
        for cell in &row_cells {
            let mut copy = renamed_cell(cell, &suffix, &mut ids);
            if let Some((_, start)) = value_start.as_ref().filter(|(id, _)| *id == cell.id) {
                // A check mark or a single letter stays in its own drawn box.
                for input in &mut copy.inputs {
                    if input.style.align == crate::TextAlign::Left && input.max_length != Some(1) {
                        input.inset[3] = input.inset[3].max(*start);
                    }
                }
            }
            let key = cell_key(cell, keys);
            copy.writer_key = match key.filter(|key| anchors.contains(key.as_str())) {
                Some(key) if !cell.writer_key.is_empty() => table
                    .columns
                    .iter()
                    .find(|(anchor, _)| anchor == key)
                    .map(|(_, added)| added.key(n))
                    .unwrap_or_default(),
                _ => String::new(),
            };
            shift_cell(&mut copy, dy);
            page.cells.push(copy);
        }
        renamed.push((ids, n));
    }
    push_rows(&mut page.rules, copies);
}

/// Adds the rules of added rows, each with its row's number, to a page's. A
/// line between two rows prints over the ground of the row under it, so that
/// it keeps its thickness, and so does a page's upright line that runs on
/// through the added rows, unless the form's own ground hides it.
fn push_rows(rules: &mut Vec<RuleData>, copies: Vec<(usize, RuleData)>) {
    let grounds: Vec<(usize, RectRule)> = copies
        .iter()
        .filter_map(|(row, rule)| match rule {
            RuleData::Rect(rect) if !is_dark(&rect.fill) => Some((*row, rect.clone())),
            _ => None,
        })
        .collect();
    let own_grounds: Vec<(usize, RectRule)> = rules
        .iter()
        .enumerate()
        .filter_map(|(at, rule)| match rule {
            RuleData::Rect(rect) if !is_dark(&rect.fill) => Some((at, rect.clone())),
            _ => None,
        })
        .collect();
    let meets = |ground: &RectRule, (x0, x1): (f64, f64), (y0, y1): (f64, f64)| {
        let (left, right) = rect_across(ground);
        right.min(x1) - left.max(x0) > 0.05
            && (ground.y + ground.h).min(y1) - ground.y.max(y0) > 0.05
    };
    let runs_through = |(at, rule): (usize, &RuleData)| {
        let RuleData::Rect(line) = rule else {
            return false;
        };
        let (across, down) = (rect_across(line), rule_extent(rule));
        is_dark(&line.fill)
            && across.1 - across.0 <= LINE_MAX
            && down.1 - down.0 > across.1 - across.0
            && grounds
                .iter()
                .any(|(_, ground)| meets(ground, across, down))
            && !own_grounds
                .iter()
                .any(|(over, ground)| *over > at && meets(ground, across, down))
    };
    let upright: BTreeSet<usize> = rules
        .iter()
        .enumerate()
        .filter(|(at, rule)| runs_through((*at, rule)))
        .map(|(at, _)| at)
        .collect();
    let under_a_ground = |row: usize, rule: &RuleData| {
        let RuleData::Rect(line) = rule else {
            return false;
        };
        let ((x0, x1), (y0, y1)) = (rect_across(line), rule_extent(rule));
        is_dark(&line.fill)
            && y1 - y0 <= LINE_MAX
            && x1 - x0 > y1 - y0
            && grounds.iter().any(|(of, ground)| {
                let (left, right) = rect_across(ground);
                *of != row
                    && right.min(x1) > left.max(x0)
                    && (ground.y + ground.h).min(y1) - ground.y.max(y0) > 0.05
            })
    };
    // Row 0 is the page's own.
    let own = std::mem::take(rules).into_iter().enumerate();
    let (lines, rest): (Vec<_>, Vec<_>) = own
        .map(|(at, rule)| (upright.contains(&at), 0, rule))
        .chain(copies.into_iter().map(|(row, rule)| (false, row, rule)))
        .partition(|(upright, row, rule)| *upright || under_a_ground(*row, rule));
    rules.extend(rest.into_iter().chain(lines).map(|(_, _, rule)| rule));
}

/// The rules of a table's anchor row and added rows but the last, and those
/// of the last one: where the row closes its table with a heavier line than
/// the one between the table's rows (the one at the row's top), that line
/// stands under the last row only. The others, the anchor row on the page
/// too, take the line between rows, and what ended at the heavier line runs
/// on to theirs.
fn inner_lines(
    page: &mut FormPageData,
    row_rules: Vec<RuleData>,
    (top, bottom): (f64, f64),
) -> (Vec<RuleData>, Vec<RuleData>) {
    let width = page.width;
    // The height of a dark line across at `y`.
    let line_at = |rule: &RuleData, y: f64, reach: f64| {
        let RuleData::Rect(rect) = rule else {
            return None;
        };
        let (y0, y1) = rule_extent(rule);
        let (x0, x1) = rect_across(rect);
        (is_dark(&rect.fill)
            && y1 - y0 <= LINE_MAX
            && x1 - x0 >= width / 2.0
            && (f64::midpoint(y0, y1) - y).abs() <= reach)
            .then_some(y1 - y0)
    };
    let at_top: Vec<&RuleData> = page
        .rules
        .iter()
        .filter(|rule| line_at(rule, top, 0.8).is_some())
        .collect();
    let thickness = |rule: &RuleData| {
        let (y0, y1) = rule_extent(rule);
        y1 - y0
    };
    let Some(thinnest) = at_top
        .iter()
        .min_by(|a, b| thickness(a).total_cmp(&thickness(b)))
    else {
        return (row_rules.clone(), row_rules);
    };
    // A line drawn as more than one stroke is all of them.
    let (y0, y1) = rule_extent(thinnest);
    let mut inner: Vec<RuleData> = at_top
        .iter()
        .filter(|rule| {
            let (top, bottom) = rule_extent(rule);
            top <= y1 && bottom >= y0
        })
        .map(|rule| (*rule).clone())
        .collect();
    let weight = inner.iter().map(thickness).fold(0.0, f64::max);
    let heavier = |rule: &RuleData| {
        rule_extent(rule).1 <= bottom + 1.0
            && line_at(rule, bottom, 2.0).is_some_and(|own| own > weight + 0.2)
    };
    let Some(closing) = row_rules
        .iter()
        .filter(|rule| heavier(rule))
        .map(|rule| rule_extent(rule).0)
        .reduce(f64::min)
    else {
        return (row_rules.clone(), row_rules);
    };
    inner
        .iter_mut()
        .for_each(|rule| shift_rule(rule, bottom - top));
    let open = |rules: &[RuleData]| -> Vec<RuleData> {
        let mut open: Vec<RuleData> = rules
            .iter()
            .filter(|rule| !heavier(rule))
            .cloned()
            .map(|mut rule| {
                let (y0, y1) = rule_extent(&rule);
                if y1 >= closing - 0.5
                    && y1 < bottom
                    && y0 < closing - LINE_MAX
                    && let RuleData::Rect(rect) = &mut rule
                    && rect.matrix[3] > 0.0
                {
                    rect.h += (bottom - y1) / rect.matrix[3];
                }
                rule
            })
            .collect();
        open.extend(inner.iter().cloned());
        open
    };
    let rows = open(&row_rules);
    page.rules = open(&page.rules);
    (rows, row_rules)
}

/// The line totalling a table's added rows, put where the line under the
/// anchor row was: its rules and amount, the label "Other Selected ATC" in
/// bold where the line's number or label began and the note naming the rows
/// after it. Its cells' renames go into `renamed` as added row 0.
fn subtotal_line(
    page: &mut FormPageData,
    subtotal: &Subtotal,
    (rules, texts, cells): (&[RuleData], &[TextData], &[CellData]),
    suffix: &str,
    renamed: &mut Vec<(BTreeMap<String, String>, usize)>,
) {
    page.rules.extend(rules.iter().cloned());
    let is_number = |text: &TextData| {
        let text = text.text.trim();
        !text.is_empty() && text.bytes().all(|b| b.is_ascii_digit())
    };
    let is_words = |text: &TextData| text.text.chars().any(char::is_alphabetic);
    let start = texts.iter().find(|text| is_number(text)).cloned();
    let mut label = None;
    let mut note = None;
    for text in texts {
        if is_number(text) {
            continue;
        }
        let mut copy = text.clone();
        copy.id = format!("{}{suffix}", text.id);
        if is_words(text) && text.text.trim_start().starts_with('(') {
            copy.text = subtotal.note.clone();
            note = Some(copy);
        } else if is_words(text) {
            if label.is_some() {
                continue;
            }
            copy.text = SUBTOTAL_LABEL.to_string();
            copy.weight = 700;
            if let Some(start) = &start {
                copy.x = start.x;
                copy.transform = start.transform;
            }
            label = Some(copy);
        } else {
            page.captions.push(copy);
        }
    }
    if let Some(label) = label {
        let mut note = note.unwrap_or_else(|| {
            let mut note = label.clone();
            note.id = format!("{}-note", label.id);
            note.size = (label.size * 0.84).min(7.56);
            note
        });
        note.text = subtotal.note.clone();
        note.weight = 400;
        let scale = if label.transform[0] > 0.0 {
            label.transform[0]
        } else {
            1.0
        };
        let width = crate::continuation::arimo_width_pt_weight(SUBTOTAL_LABEL, label.size, 700);
        note.transform = label.transform;
        note.x = label.x + (width + 3.0) / scale;
        page.captions.push(label);
        page.captions.push(note);
    }
    let mut ids = BTreeMap::new();
    for cell in cells {
        let mut copy = renamed_cell(cell, suffix, &mut ids);
        if !copy.writer_key.is_empty() {
            copy.writer_key = subtotal.key.clone();
        }
        page.cells.push(copy);
    }
    renamed.push((ids, 0));
}

/// A grown table on its page, for cutting the page.
struct GrownTable {
    /// The table's column heading on the page before it grew.
    heading: (f64, f64),
    /// The top of the table's first row, on the grown page.
    first_row: f64,
    /// The lines between its added rows (the first under the anchor row, the
    /// last under the last added row), on the grown page.
    row_lines: Vec<f64>,
    /// The bottom of the table on the grown page: rows under the added ones
    /// (such as totals) stay with it.
    end: f64,
    /// The top of the table's last row, where its last two rows under the
    /// added ones stay together (1700's 5A and 5B).
    last_row: f64,
    /// The captions of the label cells merged over its rows, each with how
    /// far under the top of a page's first row it stands.
    labels: Vec<(TextData, f64)>,
}

impl GrownTable {
    fn moved(&mut self, by: impl Fn(f64) -> f64) {
        self.first_row = by(self.first_row);
        self.row_lines.iter_mut().for_each(|line| *line = by(*line));
        self.end = by(self.end);
        self.last_row = by(self.last_row);
    }

    /// Whether a cut at `y` would leave the table's last row on its own.
    fn parts_trailer(&self, y: f64) -> bool {
        let last = self.row_lines.last().copied().unwrap_or(self.end);
        y > last + 0.5 && y > self.last_row - 1.0 && y < self.end - 0.5
    }

    /// Whether a cut at `y` parts the added rows from the label cells merged
    /// over the rows above them.
    fn parts_labels(&self, y: f64) -> bool {
        let (first, last) = match self.row_lines.as_slice() {
            [first, .., last] => (*first, *last),
            _ => return false,
        };
        y >= first - 0.5 && y < last - 0.5
    }
}

/// The captions of the label cells merged over the anchor row of `slice` and
/// rows above it (2200-M's tax code XM060), each with how far under the top
/// of the first row that a page carries on it stands: as in its own cell, or
/// in the middle of the row where the cell holds it lower.
fn group_labels(page: &FormPageData, slice: &Slice) -> Vec<(TextData, f64)> {
    let mut labels = Vec::new();
    for cell in &page.cells {
        let merged = !cell.fillable()
            && cell.y < slice.top - 1.0
            && cell.y + cell.h > slice.bottom - 1.0
            && slice.anchor_cells.iter().all(|&index| {
                let anchor = &page.cells[index];
                anchor.x >= cell.x + cell.w - 1.0 || anchor.x + anchor.w <= cell.x + 1.0
            });
        if !merged {
            continue;
        }
        let texts: Vec<&TextData> = page
            .captions
            .iter()
            .filter(|text| {
                let (y0, y1) = text_extent(text);
                let (across, down) = (caption_middle(text), (y0 + y1) / 2.0);
                !text.text.trim().is_empty()
                    && across > cell.x
                    && across < cell.x + cell.w
                    && down > cell.y
                    && down < cell.y + cell.h
            })
            .collect();
        let (first, last) = texts
            .iter()
            .map(|text| text_extent(text))
            .fold((f64::INFINITY, 0.0_f64), |(first, last), (y0, y1)| {
                (first.min(y0), last.max(y1))
            });
        let middle = ((slice.pitch() - (last - first)) / 2.0).max(0.0);
        let under = (first - cell.y).min(middle);
        labels.extend(
            texts
                .into_iter()
                .map(|text| (text.clone(), text_extent(text).0 - first + under)),
        );
    }
    labels
}

/// Whether `colour` is the paper's own: ink of it under the last row shows
/// nothing (1706 carries its drafters' initials there).
fn is_paper_white(colour: &str) -> bool {
    matches!(
        colour.to_ascii_lowercase().as_str(),
        "#ffffff" | "#fff" | "white"
    )
}

/// How far down a page's own items reach.
pub(crate) fn content_bottom(page: &FormPageData) -> f64 {
    let rules = page
        .rules
        .iter()
        .filter(|rule| match rule {
            RuleData::Rect(rect) => !is_paper_white(&rect.fill),
            RuleData::Path(_) => false,
            RuleData::Image(_) => true,
        })
        .map(|rule| rule_extent(rule).1);
    let texts = page
        .captions
        .iter()
        .filter(|text| !is_paper_white(&text.colour))
        .map(|text| text_extent(text).1);
    let cells = page.cells.iter().map(|cell| cell.y + cell.h);
    rules.chain(texts).chain(cells).fold(0.0, f64::max)
}

/// Where the header of `page` ends: over the title of its first part or
/// schedule, whatever stands above `first_table`, and never under another box
/// than those of the taxpayer's row.
pub(crate) fn page_header_bottom(page: &FormPageData, first_table: f64) -> f64 {
    let bottom = crate::band_continuation::detect_page_header_bottom(page, first_table);
    let bottom = under_taxpayer_row(page, bottom).unwrap_or(bottom);
    page.captions
        .iter()
        .filter(|text| section_start(&text.text))
        .map(|text| text_extent(text).0)
        .filter(|top| *top < bottom - 1.0)
        .map(|top| section_top(page, top))
        .fold(bottom, f64::min)
        .max(header_frame_bottom(page, bottom).unwrap_or(0.0))
}

/// The top of what follows the row of the TIN and the name, where that row is
/// the first of `page` and more boxes stand between it and `bottom`: 1701
/// titles the first table of its page 3 "3.B - For 8% ..." and of its page 4
/// "(Continuation of Schedule 6)".
fn under_taxpayer_row(page: &FormPageData, bottom: f64) -> Option<f64> {
    let boxes = || page.cells.iter().filter(|cell| cell.field_kind.is_some());
    let first = boxes().min_by(|a, b| a.y.total_cmp(&b.y))?;
    let in_row = |cell: &&CellData| (cell.y - first.y).abs() < 1.0;
    let names_taxpayer = boxes()
        .filter(in_row)
        .filter_map(|cell| cell.writer_key.strip_prefix("derived:"))
        .any(|key| key.contains("tin") || key.contains("page_header"));
    let row_bottom = boxes()
        .filter(in_row)
        .map(|cell| cell.y + cell.h)
        .fold(0.0, f64::max);
    let more = boxes().any(|cell| cell.y > row_bottom - 1.0 && cell.y + cell.h <= bottom);
    let next = page
        .captions
        .iter()
        .filter(|text| !text.text.trim().is_empty())
        .map(|text| text_extent(text).0)
        .filter(|top| *top > row_bottom - 1.0)
        .reduce(f64::min)?;
    (names_taxpayer && more).then(|| section_top(page, next))
}

/// The bottom line of the header's frame, where it closes a little under the
/// header's last field, over the frame that follows it.
fn header_frame_bottom(page: &FormPageData, bottom: f64) -> Option<f64> {
    /// How far under the header's last field its frame closes, at most.
    const REACH: f64 = 12.0;
    /// The space between two frames, at most.
    const BETWEEN: f64 = 3.0;
    let mut lines: Vec<(f64, f64)> = page
        .rules
        .iter()
        .filter(|rule| is_across(rule, page.width))
        .map(rule_extent)
        .filter(|line| line.0 >= bottom)
        .collect();
    lines.sort_by(|a, b| a.0.total_cmp(&b.0));
    let (first, next) = (lines.first()?, lines.get(1)?);
    let clear = page
        .captions
        .iter()
        .map(|text| text_extent(text).0)
        .all(|top| top < bottom - 1.0 || top >= first.0);
    (clear && first.0 <= bottom + REACH && (0.05..=BETWEEN).contains(&(next.0 - first.1)))
        .then_some(first.1)
}

/// Whether `rule` is the form's barcode: the only picture as wide as a column.
/// The others are the seal and the pictures of its captions.
pub(crate) fn is_barcode(rule: &RuleData) -> bool {
    const BARCODE_MIN_WIDTH: f64 = 100.0;
    matches!(rule, RuleData::Image(image) if image.w * image.matrix[0] >= BARCODE_MIN_WIDTH)
}

/// The clear space a page number keeps from the header's lines, pt.
pub(crate) const LABEL_CLEAR_PT: f64 = 1.0;

/// The least a page number keeps from the lines of a row too low for more, pt.
pub(crate) const LABEL_TIGHT_PT: f64 = 0.5;

/// How much smaller a page number prints at most.
const LABEL_SHRINK: f64 = 0.75;

/// Moves a page number that would stand on or against a line of the header
/// into the middle of the row under that line, a little smaller where the row
/// is too low for it.
fn clear_of_lines(label: &mut TextData, rules: &[RuleData], width: f64) {
    let (top, bottom) = ink_extent(label);
    let mut lines: Vec<(f64, f64)> = rules
        .iter()
        .filter(|rule| is_across(rule, width))
        .map(rule_extent)
        .collect();
    lines.sort_by(|a, b| a.0.total_cmp(&b.0));
    let room_under = |under: f64| {
        lines
            .iter()
            .find(|line| line.0 > under + 0.5)
            .map_or(f64::INFINITY, |line| line.0 - under)
    };
    // The first row under a line it meets that holds it, a little smaller.
    let met = || {
        lines
            .iter()
            .filter(|(y0, y1)| *y0 < bottom + LABEL_CLEAR_PT && *y1 > top - LABEL_CLEAR_PT)
            .map(|line| line.1)
    };
    let holds =
        |under: &f64| room_under(*under) - 2.0 * LABEL_TIGHT_PT >= LABEL_SHRINK * (bottom - top);
    let Some(under) = met().find(holds).or_else(|| met().next_back()) else {
        return;
    };
    let room = room_under(under);
    let fits = ((room - 2.0 * LABEL_TIGHT_PT) / (bottom - top)).clamp(LABEL_SHRINK, 1.0);
    label.size *= fits;
    label.line_height *= fits;
    label.anchor_y = label.y + (label.anchor_y - label.y) * fits;
    label.pivot[1] *= fits;
    let (top, bottom) = ink_extent(label);
    let clear = ((room - (bottom - top)) / 2.0).clamp(0.0, 2.0);
    shift_text(label, under + clear - top);
}

/// Where a caption prints across, from its left edge to its right.
pub(crate) fn text_across(text: &TextData) -> (f64, f64) {
    let left = text.transform[0] * text.x + text.transform[4];
    (left, 2.0 * caption_middle(text) - left)
}

/// Whether the letters of two captions meet.
pub(crate) fn texts_meet(a: &TextData, b: &TextData) -> bool {
    let meet = |a: (f64, f64), b: (f64, f64)| a.0 < b.1 - 0.3 && b.0 < a.1 - 0.3;
    !a.text.trim().is_empty()
        && !b.text.trim().is_empty()
        && meet(ink_extent(a), ink_extent(b))
        && meet(text_across(a), text_across(b))
}

/// Moves a page number that would stand on another caption of the header to
/// the right end of its row, inside the frame.
fn clear_of_texts(label: &mut TextData, texts: &[TextData], rules: &[RuleData], width: f64) {
    const FRAME_CLEAR_PT: f64 = 5.0;
    if !texts.iter().any(|text| texts_meet(label, text)) {
        return;
    }
    let right = rules
        .iter()
        .filter(|rule| is_across(rule, width))
        .filter_map(|rule| match rule {
            RuleData::Rect(rect) => Some(rect_across(rect).1),
            _ => None,
        })
        .reduce(f64::max);
    if let Some(right) = right {
        label.x += (right - FRAME_CLEAR_PT - text_across(label).1) / label.transform[0];
    }
}

/// The page's header: everything above `bottom`, with new ids, the page label
/// continued by `letters` and, unless overflow pages print it, no barcode;
/// with it the label it prints ("Page 2-A").
fn header_copy(
    page: &FormPageData,
    bottom: f64,
    (page_number, letters): (usize, &str),
    suffix: &str,
    renamed: &mut BTreeMap<String, String>,
) -> (Vec<RuleData>, Vec<TextData>, Vec<CellData>, Option<String>) {
    // A line running on past the header (the page's frame) keeps its part
    // beside the header.
    let rules: Vec<RuleData> = page
        .rules
        .iter()
        .filter(|rule| OVERFLOW_PAGE_PRINTS_BARCODE || !is_barcode(rule))
        .filter_map(|rule| {
            let (y0, y1) = rule_extent(rule);
            if y0 >= bottom {
                None
            } else if y1 <= bottom + 2.0 || matches!(rule, RuleData::Image(_)) {
                Some(rule.clone())
            } else {
                rect_piece(rule, y0, bottom)
            }
        })
        .collect();
    let mut printed_label = None;
    let mut texts: Vec<TextData> = page
        .captions
        .iter()
        .filter(|text| {
            let (top, end) = ink_extent(text);
            text_extent(text).0 < bottom - 1.0 && f64::midpoint(top, end) < bottom
        })
        .map(|text| {
            let mut copy = text.clone();
            copy.id = format!("{}{suffix}", text.id);
            if let Some((text, label)) = relabel(&copy.text, page_number, letters) {
                copy.text = text;
                printed_label.get_or_insert(label);
            }
            copy
        })
        .collect();
    // A page that prints no page number gets one, under its edition ("January
    // 2010 (ENCS)").
    if printed_label.is_none()
        && let Some(edition) = texts
            .iter()
            .filter(|text| text.text.contains("(ENCS)"))
            .min_by(|a, b| text_extent(a).0.total_cmp(&text_extent(b).0))
    {
        let mut label = edition.clone();
        label.id = format!("{}-page", edition.id);
        label.text = format!("Page {page_number}-{letters}");
        printed_label = Some(label.text.clone());
        shift_text(&mut label, edition.line_height.max(edition.size));
        clear_of_lines(&mut label, &rules, page.width);
        clear_of_texts(&mut label, &texts, &rules, page.width);
        texts.push(label);
    }
    let cells = page
        .cells
        .iter()
        .filter(|cell| cell.y < bottom - 1.0)
        .map(|cell| renamed_cell(cell, suffix, renamed))
        .collect();
    (rules, texts, cells, printed_label)
}

/// How far apart two rows of a table may stand (a label row such as `Add:
/// Other Income` between them) for the table to run on through them.
const LABEL_ROW: f64 = 40.0;

/// How tall a table's column heading, its title with it, is at most.
const HEADING_MAX: f64 = 100.0;

/// The column heading of the table whose anchor row is `slice`: what stands
/// between the last field above the table's first row and that row. The
/// table's rows run up from the anchor's to the row labelling its columns, or
/// to the section it starts.
fn column_heading(page: &FormPageData, slice: &Slice) -> (f64, f64) {
    let columns: Vec<(f64, f64)> = slice
        .anchor_cells
        .iter()
        .map(|index| &page.cells[*index])
        .filter(|cell| cell.field_kind.is_some())
        .map(|cell| (cell.x, cell.w))
        .collect();
    let same_column = |cell: &CellData| {
        cell.field_kind.is_some()
            && columns
                .iter()
                .any(|(x, w)| (cell.x - x).abs() < 0.5 && (cell.w - w).abs() < 0.5)
    };
    let heads = |from: f64, to: f64| {
        let between = |text: &&TextData| {
            let (y0, y1) = text_extent(text);
            y0 >= from - 1.0 && y1 <= to + 1.0
        };
        let labelled: BTreeSet<usize> = page
            .captions
            .iter()
            .filter(between)
            .filter(|text| !text.text.trim().is_empty())
            .filter_map(|text| {
                let x = caption_middle(text);
                columns.iter().position(|(x0, w)| x > *x0 && x < x0 + w)
            })
            .collect();
        // A row with a field of its own is an item of the form, not a heading.
        let is_item = page.cells.iter().any(|cell| {
            cell.field_kind.is_some() && cell.y >= from - 1.0 && cell.y + cell.h <= to + 1.0
        });
        !is_item && labelled.len() >= columns.len().clamp(1, 2)
            || page
                .captions
                .iter()
                .filter(between)
                .any(|text| section_start(&text.text))
    };
    let mut first_row = slice.top;
    while let Some(above) = page
        .cells
        .iter()
        .filter(|cell| same_column(cell))
        .filter(|cell| cell.y < first_row - 0.5 && cell.y + cell.h <= first_row + 3.0)
        .max_by(|a, b| (a.y + a.h).total_cmp(&(b.y + b.h)))
    {
        let end = above.y + above.h;
        if end < first_row - 3.0 && (first_row - end > LABEL_ROW || heads(end, first_row)) {
            break;
        }
        first_row = above.y;
    }
    let field_above = page
        .cells
        .iter()
        .filter(|cell| cell.field_kind.is_some() && cell.y + cell.h <= first_row - 0.5)
        .map(|cell| cell.y + cell.h)
        .fold(0.0, f64::max);
    let above = field_above.max(first_row - HEADING_MAX);
    // A heading that opens with its section's title starts at that title's
    // row, without what closes the row above (the line under a name).
    let title = page
        .captions
        .iter()
        .filter(|text| !text.text.trim().is_empty())
        .map(|text| (text_extent(text).0, section_start(&text.text)))
        .filter(|(y, _)| *y >= above - 0.5 && *y < first_row)
        .min_by(|a, b| a.0.total_cmp(&b.0).then(b.1.cmp(&a.1)))
        .filter(|(_, section)| *section)
        .map_or(above, |(y, _)| section_top(page, y));
    (above.max(title), first_row)
}

/// The page-space left edge of a caption.
fn caption_left(text: &TextData) -> f64 {
    text.transform[0] * text.x + text.transform[4]
}

/// The page-space middle of a caption across.
pub(crate) fn caption_middle(text: &TextData) -> f64 {
    let width = if text.w > 0.0 {
        text.w
    } else {
        crate::continuation::arimo_width_pt_weight(&text.text, text.size, text.weight)
    };
    text.transform[0] * (text.x + width / 2.0) + text.transform[4]
}

/// The bottom of the table whose anchor row is `slice`, on the page before it
/// grew: the lowest end of the column lines running from its heading through
/// the anchor row's bottom.
fn table_end(page: &FormPageData, slice: &Slice, heading_top: f64) -> f64 {
    page.rules
        .iter()
        .filter_map(|rule| {
            let RuleData::Rect(rect) = rule else {
                return None;
            };
            let (y0, y1) = rule_extent(rule);
            let thin = (rect.matrix[0] * rect.w).abs() <= 3.0;
            (thin && y0 >= heading_top - 2.0 && y0 < slice.bottom - 0.5 && y1 > slice.bottom + 1.0)
                .then_some(y1)
        })
        .fold(slice.bottom, f64::max)
        .min(section_top(page, next_section(page, slice.bottom)))
        .min(slice.bottom + TRAILER_ROWS * slice.pitch())
}

/// The rows under a table's added ones that stay with them at most (1700's
/// 5A and 5B).
const TRAILER_ROWS: f64 = 4.0;

/// The top of the first section heading ("Part …", "Schedule …") below `y`.
fn next_section(page: &FormPageData, y: f64) -> f64 {
    page.captions
        .iter()
        .filter(|text| section_start(&text.text))
        .map(|text| text_extent(text).0)
        .filter(|top| *top > y + 0.5)
        .fold(f64::INFINITY, f64::min)
}

/// Whether `text` opens a part, a schedule or a section of a part: a page is
/// best cut above it.
pub(crate) fn section_start(text: &str) -> bool {
    part_start(text) || subsection_start(text)
}

/// Whether `text` opens a part or schedule of a form: a table of its own. The
/// label of an added row ("part of row 4") opens none.
pub(crate) fn part_start(text: &str) -> bool {
    let low = text.trim_start().to_ascii_lowercase();
    low.starts_with("part ") && !low.starts_with("part of ") || low.starts_with("schedule ")
}

/// Whether `text` opens a section of a part, as `IV.B – ...` does.
fn subsection_start(text: &str) -> bool {
    let text = text.trim_start();
    let numeral = text
        .bytes()
        .take_while(|byte| b"IVX".contains(byte))
        .count();
    let rest = &text.as_bytes()[numeral..];
    numeral > 0
        && rest.first() == Some(&b'.')
        && rest.get(1).is_some_and(u8::is_ascii_uppercase)
        && rest
            .get(2)
            .is_none_or(|byte| *byte == b' ' || !byte.is_ascii())
}

/// How far a section's first caption may stand under the line its row starts
/// with.
const SECTION_LINE_GAP: f64 = 6.0;

/// Where the row of a section's caption (its top at `y`) starts: at its cell,
/// which meets the row above in the middle of the line between them, else at
/// the line across the page right above it, else at the caption.
fn section_top(page: &FormPageData, y: f64) -> f64 {
    let near = |top: &f64| *top <= y + 0.3 && *top >= y - SECTION_LINE_GAP;
    let cells = page.cells.iter().map(|cell| cell.y);
    let lines = page
        .rules
        .iter()
        .filter(|rule| is_across(rule, page.width))
        .map(|rule| rule_extent(rule).0);
    cells
        .filter(near)
        .reduce(f64::max)
        .or_else(|| lines.filter(near).reduce(f64::max))
        .unwrap_or(y)
}

/// Whether `cell` carries on the text of a box of the page before.
fn is_continued(cell: &CellData) -> bool {
    cell.id.contains('~')
}

/// Whether a cut at `y` would leave a heading at the foot of the page
/// without the rows it heads: a section's title with no field under it, or,
/// where no section starts at the cut, any row of labels alone.
fn leaves_heading(page: &FormPageData, y: f64) -> bool {
    let last_field = page
        .cells
        .iter()
        .filter(|cell| takes_values(cell) && cell.y + cell.h <= y + 0.5)
        .map(|cell| cell.y + cell.h)
        .fold(0.0, f64::max);
    let at_section = page.captions.iter().any(|text| {
        section_start(&text.text) && (section_top(page, text_extent(text).0) - y).abs() < 0.5
    });
    page.captions.iter().any(|text| {
        let (y0, y1) = text_extent(text);
        y0 >= last_field - 0.5
            && y1 <= y + 0.5
            && !text.text.trim().is_empty()
            && (!at_section || section_start(&text.text))
    })
}

/// Whether a page cut at `y` would start with the total of the rows it leaves
/// behind: a row takes values right over the cut and a total stands under it.
fn starts_with_total(page: &FormPageData, y: f64) -> bool {
    let row_over = page
        .cells
        .iter()
        .any(|cell| takes_values(cell) && (cell.y + cell.h - y).abs() < 1.6);
    row_over && is_total_row(page, y)
}

/// Whether `cell` prints a value: a field, a text carried on from the page
/// before, or an amount the form works out.
pub(crate) fn takes_values(cell: &CellData) -> bool {
    cell.fillable() || is_continued(cell) || !cell.inputs.is_empty()
}

/// The print keys of each form that show no entry of the filer: amounts the
/// form works out, and what it prints by itself.
pub(crate) fn worked_out(slug: &str) -> &'static HashSet<String> {
    static FORMS: std::sync::LazyLock<HashMap<String, HashSet<String>>> =
        std::sync::LazyLock::new(|| {
            serde_json::from_str(include_str!("worked_out.json")).expect("print keys by form")
        });
    static NONE: std::sync::LazyLock<HashSet<String>> = std::sync::LazyLock::new(HashSet::new);
    FORMS.get(slug).unwrap_or(&NONE)
}

/// Whether a printed value says something: a box the filer left alone shows
/// nothing or a zero.
pub(crate) fn says_something(value: &str) -> bool {
    value != "false" && value.contains(|c: char| c.is_alphanumeric() && c != '0')
}

/// The cells of `grown` that print an entry the filer made in `fields`: any
/// value but zero in an added row, or one that the form does not work out.
/// `keys` are the grown sheet's, `own` the form's.
fn entered_cells(
    grown: &SheetData,
    fields: &BTreeMap<String, String>,
    keys: &HashMap<String, String>,
    own: &HashMap<String, String>,
) -> HashSet<String> {
    let worked_out = worked_out(&grown.slug);
    let entered = |cell: &CellData| {
        let value = cell_key(cell, keys)
            .and_then(|key| fields.get(key))
            .map_or("", |value| value.trim());
        let form_cell = cell.id.split('+').next().unwrap_or(&cell.id);
        let typed = cell_ids(cell)
            .chain([form_cell])
            .filter_map(|id| own.get(id))
            .any(|key| !worked_out.contains(key));
        says_something(value) && (typed || cell.id.contains('+'))
    };
    grown
        .papers
        .iter()
        .flat_map(|paper| &paper.pages)
        .flat_map(|page| &page.cells)
        .filter(|cell| entered(cell))
        .map(|cell| cell.id.clone())
        .collect()
}

/// Whether a page is needed for what `page` holds from `top` to `bottom`: an
/// entry of the filer (one of `entered`, or a text carried on) or a whole
/// part of the form that starts there. What the page repeats of the one
/// before is neither.
fn needs_a_page(page: &FormPageData, top: f64, bottom: f64, entered: &HashSet<String>) -> bool {
    let inside = |y: f64| y >= top - 0.5 && y < bottom - 0.5;
    page.cells.iter().any(|cell| {
        !cell.id.contains(LETTERED_ID)
            && (is_continued(cell) || entered.contains(&cell.id))
            && inside(cell.y)
    }) || page.captions.iter().any(|text| {
        !text.id.contains(LETTERED_ID) && section_start(&text.text) && inside(text_extent(text).0)
    })
}

/// The first word of a label, after its number.
fn first_word(text: &str) -> Option<&str> {
    text.split(|c: char| !c.is_alphabetic())
        .find(|word| word.len() > 1)
}

/// Whether the row of `page` that starts at `y` takes values and its label
/// starts with "Total". A note in brackets under the label is not the label.
pub(crate) fn is_total_row(page: &FormPageData, y: f64) -> bool {
    let bottom = page
        .cells
        .iter()
        .filter(|cell| takes_values(cell))
        .filter(|cell| (cell.y - y).abs() < 1.0)
        .map(|cell| cell.y + cell.h)
        .fold(f64::INFINITY, f64::min);
    if bottom.is_infinite() {
        return false;
    }
    page.captions
        .iter()
        .filter(|text| {
            let (y0, y1) = text_extent(text);
            let middle = f64::midpoint(y0, y1);
            let words = text.text.chars().any(|c| c.is_ascii_lowercase())
                || first_word(&text.text).is_some_and(|word| word.eq_ignore_ascii_case("total"));
            let note = text.text.trim_start().starts_with('(');
            middle > y && middle < bottom && words && !note
        })
        .min_by(|a, b| caption_left(a).total_cmp(&caption_left(b)))
        .and_then(|text| first_word(&text.text))
        .is_some_and(|word| word.eq_ignore_ascii_case("total"))
}

/// The part of a page's height under its header that a repeated column heading
/// may take: a row taller than the rest is parted.
const TALL_ROW_ROOM: f64 = 120.0;

/// How much taller than the form's own a repeated page header may print.
const HEADER_GROWTH_MAX: f64 = 100.0;

/// How far up a lettered page moves the content it takes, at least: less
/// would leave as much for the page after it, without an end.
const MOVED_MIN: f64 = 10.0;

/// How much of a long text goes over with rows the filer left blank.
const LAST_LINES: f64 = 36.0;

/// The room a page that parts a tall row keeps for its closing line.
const CLOSING_ROOM: f64 = 2.0;

fn whole_pixels_down(length: f64) -> f64 {
    (length / 0.75).floor() * 0.75
}

/// The box of `cell_id` that goes on from `part` pages before.
pub(crate) fn continued_box(cell_id: &str, part: usize) -> String {
    format!("{cell_id}{CONTINUED_ID}{part}")
}

/// What the id of a box carries before the number of its part, when a row
/// taller than a page parts it over several.
const CONTINUED_ID: char = '~';

/// Parts the boxes of `page` that the cut at `cut` crosses: each keeps what is
/// over the cut, and the page gets a box under it for the rest.
fn part_boxes(page: &mut FormPageData, cut: f64) {
    let mut rests = Vec::new();
    for cell in &mut page.cells {
        if cell.y >= cut - 0.3 || cell.y + cell.h <= cut + 0.3 {
            continue;
        }
        let (own, part) = match cell.id.split_once(CONTINUED_ID) {
            Some((own, part)) => (own, part.parse().unwrap_or(0)),
            None => (cell.id.as_str(), 0),
        };
        rests.push(CellData {
            id: continued_box(own, part + 1),
            writer_key: String::new(),
            field_name: String::new(),
            field_kind: None,
            x: cell.x,
            y: cut,
            w: cell.w,
            h: cell.y + cell.h - cut,
            hit_box: None,
            inputs: Vec::new(),
            comb: None,
            comb_slots: Vec::new(),
        });
        cell.h = cut - cell.y;
        if let Some(hit) = &mut cell.hit_box {
            hit.h = hit.h.min(cell.h);
        }
    }
    page.cells.extend(rests);
}

/// Where a band's rules and captions come from: the table's own column
/// heading from the page before it grew, a column-label band from the page
/// being cut (both stand where they stood above the cut).
struct BandSource<'a> {
    rules: &'a [RuleData],
    captions: &'a [TextData],
}

fn page_rows_from<'a>(
    source: &'a FormPageData,
    page: &'a FormPageData,
    columns: Option<f64>,
) -> BandSource<'a> {
    let from = if columns.is_some() { page } else { source };
    BandSource {
        rules: &from.rules,
        captions: &from.captions,
    }
}

/// The band of a page that labels the columns a cut at `cut` carries on
/// (`A) Taxpayer/Filer | B) Spouse`): the lowest row of captions above the
/// cut, inside the part the cut continues, standing over the columns of the
/// fields right under the cut, in no row of fields. `None` where the cut starts a
/// part or schedule. Returns its top, bottom and the left of its columns.
fn column_labels(page: &FormPageData, header_bottom: f64, cut: f64) -> Option<(f64, f64, f64)> {
    let mut columns: Vec<(f64, f64)> = page
        .cells
        .iter()
        .filter(|cell| {
            cell.field_kind.is_some()
                && cell.y >= cut - 0.3
                && cell.y < cut + 60.0
                && cell.w > 20.0
                && cell.w < page.width * 0.4
        })
        .map(|cell| (cell.x, cell.x + cell.w))
        .collect();
    columns.sort_by(|a, b| a.0.total_cmp(&b.0));
    columns.dedup_by(|a, b| (a.0 - b.0).abs() < 1.0);
    let part = page
        .captions
        .iter()
        .filter(|text| part_start(&text.text))
        .map(|text| text_extent(text).0)
        .filter(|y| *y <= cut + SECTION_LINE_GAP + 0.3)
        .fold(header_bottom, f64::max);
    if columns.is_empty() || part >= cut - 3.0 {
        return None;
    }
    let column_of = |text: &TextData| {
        let (y0, y1) = text_extent(text);
        let middle = caption_middle(text);
        let y = f64::midpoint(y0, y1);
        let in_row = page
            .cells
            .iter()
            .any(|cell| cell.field_kind.is_some() && cell.y < y && cell.y + cell.h > y);
        (y0 >= part - 0.5
            && y0 >= header_bottom
            && y1 <= cut + 0.3
            && !in_row
            && !text.text.trim().is_empty())
        .then(|| {
            columns
                .iter()
                .position(|(x0, x1)| middle > *x0 && middle < *x1)
        })
        .flatten()
    };
    // Each row of column captions (by its top): the columns it labels.
    let mut rows: BTreeMap<i64, (f64, f64, BTreeSet<usize>)> = BTreeMap::new();
    for text in &page.captions {
        if let Some(column) = column_of(text) {
            let (y0, y1) = text_extent(text);
            let row = rows
                .entry((y0 * 2.0).round() as i64)
                .or_insert((y0, y1, BTreeSet::new()));
            row.1 = row.1.max(y1);
            row.2.insert(column);
        }
    }
    // A row labels the columns that go on only where one of their boxes
    // stands between it and the cut: else it labels another table.
    let goes_on = |column: usize, bottom: f64| {
        let (x0, x1) = columns[column];
        page.cells.iter().any(|cell| {
            cell.field_kind.is_some()
                && (cell.x - x0).abs() < 1.0
                && (cell.x + cell.w - x1).abs() < 1.0
                && cell.y >= bottom - 2.0
                && cell.y < cut - 1.0
        })
    };
    let wanted = columns.len().min(2);
    let (top, bottom, _) = rows.into_values().rev().find(|(_, bottom, labelled)| {
        labelled.len() >= wanted && labelled.iter().any(|column| goes_on(*column, *bottom))
    })?;
    let left = columns[0].0;
    let lines: Vec<(f64, f64)> = page
        .rules
        .iter()
        .filter(|rule| {
            let RuleData::Rect(rect) = rule else {
                return false;
            };
            let (y0, y1) = rule_extent(rule);
            let (x0, x1) = rect_across(rect);
            y1 - y0 <= LINE_MAX && x1 - x0 >= 20.0 && x1 > left && x0 < columns[columns.len() - 1].1
        })
        .map(rule_extent)
        .collect();
    let band_top = lines
        .iter()
        .map(|(_, y1)| *y1)
        .filter(|y| *y <= top + 0.5)
        .fold(top - 1.0, f64::max)
        .min(top);
    let band_bottom = lines
        .iter()
        .map(|(y0, _)| *y0)
        .filter(|y| *y >= bottom - 0.5)
        .fold(bottom + 1.0, f64::min)
        .max(bottom);
    Some((band_top, band_bottom, left))
}

/// The paper a page that grows leaves blank at its foot, at least: more than
/// any printer's own margin.
pub(crate) const PAPER_FOOT_PT: f64 = 24.0;

/// How far down a grown page fills: to [`PAPER_FOOT_PT`] over the paper's
/// edge, or as far as the sheet's fullest page does where that is lower.
pub(crate) fn fill_limit(data: &SheetData) -> f64 {
    let pages = || {
        data.papers
            .iter()
            .flat_map(|paper| paper.pages.iter().map(move |page| (paper.height, page)))
    };
    let foot = pages()
        .map(|(height, page)| {
            let foot = (height - PAPER_FOOT_PT - page.transform[5]) / page.transform[3];
            foot.min(page.height)
        })
        .fold(f64::INFINITY, f64::min);
    let fullest = pages()
        .map(|(_, page)| content_bottom(page))
        .fold(0.0, f64::max);
    if foot.is_finite() {
        fullest.max(foot)
    } else {
        fullest
    }
}

/// Moves what no longer fits on the page at `paper.pages[index]` onto new
/// pages right after it, each with the page's header and, where a table is
/// cut, its column heading. `grown_tables` holds each grown table's column
/// heading on `source` (the page before it grew) and its rows' extent on the
/// grown page. Returns the new pages' labels, in order.
#[allow(clippy::too_many_arguments)]
fn paginate(
    data: &mut SheetData,
    paper_index: usize,
    page_index: usize,
    source: &FormPageData,
    limit: f64,
    mut grown_tables: Vec<GrownTable>,
    footer: Option<f64>,
    page_number: usize,
    entered: &HashSet<String>,
) -> Vec<String> {
    let mut page_labels = Vec::new();
    // The page's notes under its last full-width line stay on it, under
    // what it keeps.
    let footer_texts: Vec<TextData> = match footer {
        Some(line) => {
            let page = &mut data.papers[paper_index].pages[page_index];
            let (notes, rest): (Vec<_>, Vec<_>) = page.captions.drain(..).partition(|text| {
                text_extent(text).0 >= line - 0.5 && !is_paper_white(&text.colour)
            });
            page.captions = rest;
            notes
        }
        None => Vec::new(),
    };
    let footer_top = footer_texts
        .iter()
        .map(|text| text_extent(text).0)
        .fold(f64::INFINITY, f64::min);
    let footer_height = footer_texts
        .iter()
        .map(|text| text_extent(text).1 - footer_top)
        .fold(0.0, f64::max);
    let first_table = grown_tables
        .iter()
        .map(|table| table.heading.0)
        .fold(f64::INFINITY, f64::min);
    let header_bottom = page_header_bottom(source, first_table.min(limit));
    let mut index = page_index;
    let paper_height = data.papers[paper_index].height;
    let mut overflow = 0usize;
    // A cut falls below the content a page starts with, so every page moves
    // something on.
    let mut floor = header_bottom + 20.0;
    // A page holds at least one row, so this many pages hold any table.
    while overflow < MAX_OVERFLOW_PAGES {
        let page = &data.papers[paper_index].pages[index];
        let limit = if index == page_index {
            limit - footer_height
        } else {
            limit
        };
        if content_bottom(page) <= limit + 0.5 {
            break;
        }
        let unsplit: Vec<(f64, f64)> = page
            .cells
            .iter()
            .map(|cell| (cell.y, cell.y + cell.h))
            .chain(
                page.captions
                    .iter()
                    .filter(|text| !is_paper_white(&text.colour))
                    .map(ink_extent),
            )
            .chain(
                page.rules
                    .iter()
                    .filter(|rule| !matches!(rule, RuleData::Rect(_)))
                    .map(rule_extent),
            )
            .chain(writing_lines(page))
            .collect();
        let straddled = |cut: f64| {
            unsplit
                .iter()
                .any(|(y0, y1)| *y0 < cut - 0.3 && *y1 > cut + 0.3)
        };
        // A row of labels under a table opens what follows it.
        let starts_with_values = |y: f64| {
            let mut cells = page.cells.iter().filter(|cell| takes_values(cell));
            cells.any(|cell| (cell.y - y).abs() < 1.0)
        };
        let allowed = |y: &f64| {
            *y > floor
                && *y <= limit
                && !straddled(*y)
                && !leaves_heading(page, *y)
                && !starts_with_total(page, *y)
                && !(starts_with_values(*y)
                    && grown_tables.iter().any(|table| table.parts_trailer(*y)))
        };
        // Both pages of a cut are needed.
        let both_needed = |y: f64| {
            needs_a_page(page, header_bottom, y, entered)
                && needs_a_page(page, y, f64::INFINITY, entered)
        };
        // The notes under a table stay with its last row: alone they would
        // stand under a repeated heading that heads nothing.
        let parts_notes = |y: f64| {
            grown_tables.iter().any(|table| {
                let under = |cell: &CellData| cell.y > y - 1.0 && cell.y < table.end - 0.5;
                y > table.first_row + 0.5
                    && y < table.end - 0.5
                    && !page
                        .cells
                        .iter()
                        .any(|cell| takes_values(cell) && under(cell))
            })
        };
        // The page keeps what fits: it is cut at the lowest section start
        // that fits, or, where added rows run on below that, at the lowest
        // row, else at the lowest place no item crosses.
        let place = |strict: bool| {
            let lowest = |places: &mut dyn Iterator<Item = f64>| -> Option<f64> {
                places
                    .filter(|y| allowed(y) && (!strict || both_needed(*y) && !parts_notes(*y)))
                    .reduce(f64::max)
            };
            let section = lowest(
                &mut page
                    .captions
                    .iter()
                    .filter(|text| section_start(&text.text))
                    .map(|text| section_top(page, text_extent(text).0)),
            );
            let added = lowest(
                &mut grown_tables
                    .iter()
                    .flat_map(|table| table.row_lines.iter().copied()),
            );
            let row = lowest(&mut page.cells.iter().map(|cell| cell.y));
            let row = row.into_iter().chain(added).reduce(f64::max);
            section
                .filter(|section| added.is_none_or(|added| *section >= added - 0.5))
                .or(row)
                .or_else(|| lowest(&mut unsplit.iter().map(|(y0, _)| *y0)))
        };
        // A row taller than a page is cut where the page is full, and its
        // text goes on in its column.
        let full = limit - header_bottom - TALL_ROW_ROOM;
        let tall = page
            .cells
            .iter()
            .any(|cell| cell.y < limit && cell.y + cell.h > limit && cell.h > full);
        let found = place(true);
        let rest = if found.is_some() || tall {
            None
        } else {
            place(false)
        };
        // Where only rows the filer left blank would move on, the last lines
        // of the long text over them go with them.
        let long_text = rest
            .filter(|y| !needs_a_page(page, *y, f64::INFINITY, entered))
            .and_then(|y| {
                page.cells
                    .iter()
                    .filter(|cell| cell.h > full && cell.y + cell.h <= y + 0.5)
                    .map(|cell| whole_pixels_down(cell.y + cell.h - LAST_LINES))
                    .reduce(f64::max)
            });
        let cut = match (found.or(rest), long_text) {
            (_, Some(cut)) => {
                part_boxes(&mut data.papers[paper_index].pages[index], cut);
                cut
            }
            (Some(cut), None) => cut,
            (None, None) if tall => {
                let cut = whole_pixels_down(limit - CLOSING_ROOM);
                part_boxes(&mut data.papers[paper_index].pages[index], cut);
                cut
            }
            (None, None) => {
                // Tests name the page; a printed form is cut at its end.
                let tolerated = !cfg!(test);
                assert!(
                    tolerated,
                    "{} page {page_number}: no place to cut from {floor} to {limit}: {:?}",
                    data.slug,
                    page.cells
                        .iter()
                        .map(|cell| cell.y)
                        .filter(|y| *y > floor && *y <= limit)
                        .map(|y| {
                            let over = unsplit
                                .iter()
                                .filter(|(y0, y1)| *y0 < y - 0.3 && *y1 > y + 0.3)
                                .map(|(y0, y1)| format!("{y0:.1}..{y1:.1}"))
                                .collect::<BTreeSet<_>>();
                            let heading = leaves_heading(page, y);
                            let total = starts_with_total(page, y);
                            format!("{y:.1} over {over:?}, heading {heading}, total {total}")
                        })
                        .collect::<BTreeSet<_>>()
                );
                limit
            }
        };

        let suffix = format!("{LETTERED_ID}{}", overflow + 1);
        let letters = overflow_letters(overflow);
        let mut renamed = BTreeMap::new();
        let (mut rules, mut texts, mut cells, label) = header_copy(
            source,
            header_bottom,
            (page_number, &letters),
            &suffix,
            &mut renamed,
        );
        page_labels.extend(label);
        // Below the header and every line of it (its bottom border runs a
        // little under the header's own bottom): where the page's first frame
        // under the header starts, when one starts right there, so the pair
        // of lines keeps the form's own spacing.
        let header_lines = rules
            .iter()
            .filter(|rule| is_across(rule, source.width))
            .map(|rule| rule_extent(rule).1)
            .fold(header_bottom - HEADER_GAP, f64::max);
        // The line the page draws right under its header (the top of the
        // frame that follows it) is drawn on the new page as it is, and
        // what moves starts on it.
        let junction = first_frame_line(source, header_lines, header_bottom);
        if let Some(line) = junction
            && !rules.iter().any(|rule| {
                (rule_extent(rule).0 - rule_extent(line).0).abs() < 0.05
                    && is_across(rule, source.width)
            })
        {
            rules.push(line.clone());
        }
        // A page whose header and first frame share their line has none: what
        // moves starts on the header's own last line.
        let junction_line = junction.map(rule_extent).or_else(|| {
            rules
                .iter()
                .filter(|rule| is_across(rule, source.width))
                .map(rule_extent)
                .filter(|(_, y1)| *y1 >= header_bottom - HEADER_GAP)
                .max_by(|a, b| a.0.total_cmp(&b.0))
        });
        let junction_top = junction_line.map(|(y0, _)| y0);
        // The lines the new page draws under its header: a line the move
        // brings this near one is the same boundary, drawn once.
        let boundaries: Vec<f64> = rules
            .iter()
            .filter(|rule| is_across(rule, source.width))
            .map(|rule| rule_extent(rule).0)
            .collect();
        let at_boundary = |rule: &RuleData, dy: f64| {
            is_across(rule, source.width)
                && boundaries
                    .iter()
                    .any(|line| (rule_extent(rule).0 + dy - line).abs() < BOUNDARY_NEAR)
        };
        let heading = grown_tables
            .iter()
            .find(|table| cut > table.first_row + 0.5 && cut < table.end - 0.5)
            .map(|table| (table.heading.0.max(header_bottom), table.heading.1));
        // The band the new page repeats over the moved rows: the cut table's
        // own column heading, else the row labelling the columns they carry on.
        let page = &data.papers[paper_index].pages[index];
        let columns = if heading.is_none() {
            column_labels(page, header_bottom, cut)
        } else {
            None
        };
        let bands: Vec<(f64, f64, Option<f64>)> = columns
            .map(|(top, bottom, left)| (top, bottom, Some(left)))
            .into_iter()
            .chain(heading.map(|(top, bottom)| (top, bottom, None)))
            .collect();
        // What comes first under the header stands under its line as it stood
        // under its own.
        let (first, on) = match bands.first() {
            Some(&(top, _, None)) => (top, source),
            Some(&(top, _, Some(_))) => (top, page),
            None => (cut, page),
        };
        let own_line = on
            .rules
            .iter()
            .filter(|rule| is_across(rule, source.width))
            .map(rule_extent)
            .filter(|(y0, _)| (y0 - first).abs() <= BOUNDARY_NEAR)
            .max_by(|a, b| a.0.total_cmp(&b.0));
        let header_end = match (junction_line, own_line) {
            (Some((_, under)), Some((_, own))) => under + first - own,
            (Some((_, under)), None) => under,
            (None, _) => rules
                .iter()
                .map(|rule| rule_extent(rule).1)
                .fold(header_bottom + 2.0, f64::max),
        };
        let room: f64 = bands.iter().map(|(top, bottom, _)| bottom - top).sum();
        // Values snap to whole pixels counted from the top of the printed
        // document: the moved rows keep the pixel phase they had on their own
        // page, so every value stands in its row as it stood there.
        // The new page starts `overflow + 1` pages of this paper below its
        // source page, each as tall as the paper (as the print engine stacks
        // them); the rows move by the fraction of a pixel that offset leaves,
        // whatever the height.
        let offset = (overflow + 1) as f64 * paper_height;
        let phase = (offset * PX_PER_UNIT).fract();
        let dy = (((header_end + room - cut) * PX_PER_UNIT - phase).ceil() + phase) / PX_PER_UNIT;
        let top = cut + dy;
        // The rest stays on its page where a new one would take nothing over.
        if cut - top < MOVED_MIN {
            let tolerated = !cfg!(test);
            assert!(
                tolerated,
                "{} page {page_number}: a lettered page starts at {top:.1}, for a cut at {cut:.1}",
                data.slug
            );
            break;
        }
        // A row that goes on from the page before has no line over it.
        let goes_on = !page.rules.iter().any(|rule| {
            let (y0, y1) = rule_extent(rule);
            let on_cut = y0 < cut + 1.0 && (y0 >= cut - 0.3 || y1 > cut + 0.3);
            on_cut && is_across(rule, source.width)
        });
        let mut band_end = top - room;
        let mut heading_foot = Vec::new();
        for (band, &(heading_top, heading_bottom, left)) in bands.iter().enumerate() {
            band_end += heading_bottom - heading_top;
            // Each band ends where the next (or the moved rows) begins; the
            // line under it is the next one's top border, or over a row that
            // goes on the band's own.
            let dy = band_end - heading_bottom;
            let own_foot = goes_on && band + 1 == bands.len();
            let rows_from = page_rows_from(source, page, left);
            for rule in rows_from.rules {
                let (y0, y1) = rule_extent(rule);
                let border = y0 >= heading_bottom - 1.5 && y1 - y0 <= LINE_MAX;
                let foot = own_foot
                    && border
                    && y0 < heading_bottom + 1.0
                    && is_across(rule, source.width);
                // The top band's top border is the line under the header.
                if band == 0 && y0 <= heading_top + BOUNDARY_NEAR && at_boundary(rule, dy) {
                    continue;
                }
                if foot || (y0 >= heading_top - 0.2 && y1 <= heading_bottom + 0.5 && !border) {
                    let mut copy = rule.clone();
                    shift_rule(&mut copy, dy);
                    // The ground of a row that goes on would print over it.
                    let place = if foot { &mut heading_foot } else { &mut rules };
                    place.push(copy);
                } else if y0 < heading_bottom - 0.5
                    && y1 > heading_bottom + 0.5
                    && let RuleData::Rect(rect) = rule
                    && {
                        let (x0, x1) = rect_across(rect);
                        x1 - x0 <= LINE_MAX
                    }
                {
                    // A side running down into the band (the frame's) goes on
                    // beside it from the junction, a column's line from where
                    // it starts in the band.
                    let mut moved = rule.clone();
                    shift_rule(&mut moved, dy);
                    let from = match junction_top {
                        _ if y0 > heading_top + BOUNDARY_NEAR => y0 + dy,
                        Some(junction) if band == 0 => junction,
                        _ => heading_top + dy,
                    };
                    rules.extend(rect_piece(&moved, from, heading_bottom + dy));
                }
            }
            for text in rows_from.captions {
                let (y0, _) = text_extent(text);
                let middle = caption_middle(text);
                if y0 >= heading_top - 0.5
                    && y0 < heading_bottom - 0.5
                    && left.is_none_or(|left| middle > left)
                {
                    let mut copy = text.clone();
                    copy.id = format!(
                        "{}{suffix}-{}",
                        text.id,
                        if left.is_some() { "columns" } else { "heading" }
                    );
                    shift_text(&mut copy, dy);
                    texts.push(copy);
                }
            }
        }
        // Rows moved off the label cell of their group carry its label on.
        for (label, under) in grown_tables
            .iter()
            .filter(|table| table.parts_labels(cut))
            .flat_map(|table| &table.labels)
        {
            let mut copy = label.clone();
            copy.id = format!("{}{suffix}-label", label.id);
            let dy = top + under - text_extent(label).0;
            shift_text(&mut copy, dy);
            texts.push(copy);
        }
        floor = top + 1.0;
        for table in &mut grown_tables {
            table.moved(|y| {
                if y >= cut - 0.3 {
                    y + dy
                } else {
                    f64::NEG_INFINITY
                }
            });
        }

        let page = &mut data.papers[paper_index].pages[index];
        // The frame the cut crosses closes on both pages with its own lines:
        // its bottom line under what the page keeps, its top line where its
        // sides go on on the new page.
        let from = cut - (top - header_bottom);
        // A frame whose top line lies on the cut goes to the new page whole.
        let rules_cut = frame_start(&page.rules, cut).unwrap_or(cut);
        let close = frame_closes(
            &page.rules,
            rules_cut,
            (from, header_bottom, junction_top),
            dy,
        );
        let mut frame_top: Vec<RuleData> = close.top;
        frame_top.retain(|rule| !at_boundary(rule, 0.0));
        let closed = !close.bottom.is_empty();
        let mut kept_rules = Vec::new();
        for rule in page.rules.drain(..) {
            let (y0, y1) = rule_extent(&rule);
            if y0 >= rules_cut - 0.3 {
                if at_boundary(&rule, dy) {
                    continue;
                }
                let mut moved = rule;
                shift_rule(&mut moved, dy);
                rules.push(moved);
            } else if y1 > cut + LINE_MAX
                && let RuleData::Rect(rect) = &rule
                && {
                    // A line lying across the cut stays whole.
                    let (x0, x1) = rect_across(rect);
                    y1 - y0 > LINE_MAX || x1 - x0 <= y1 - y0
                }
            {
                // The line goes on from the header down; a repeated heading
                // has its own piece of it.
                let from = if bands.is_empty() {
                    close.from.max(y0)
                } else {
                    cut
                };
                if let Some(mut lower) = rect_piece(&rule, from, y1) {
                    shift_rule(&mut lower, dy);
                    rules.push(lower);
                }
                // The tip of a box that starts at the cut is no part of the page
                // before it.
                if cut - y0 >= BOX_TIP || !is_upright(&rule) {
                    kept_rules.extend(rect_piece(&rule, y0, cut + close.weight));
                }
            } else {
                let on_cut = y1 > cut + 0.3 && is_across(&rule, source.width);
                // The top edge of a box under the cut goes with its box.
                if y1 > cut + 0.3
                    && !on_cut
                    && let RuleData::Rect(rect) = &rule
                    && is_dark(&rect.fill)
                {
                    let (x0, x1) = rect_across(rect);
                    let edge_of = |y: f64, cell: &CellData| {
                        (y - cut).abs() < 1.0
                            && (x0 - cell.x).abs() < 1.5
                            && (x1 - cell.x - cell.w).abs() < 1.5
                    };
                    let under = page.cells.iter().any(|cell| edge_of(cell.y, cell));
                    let over = page.cells.iter().any(|cell| edge_of(cell.y + cell.h, cell));
                    if under {
                        let mut edge = rule.clone();
                        shift_rule(&mut edge, dy);
                        rules.push(edge);
                        if !over {
                            continue;
                        }
                    }
                }
                // The line between the rows the cut parts: the line under a
                // repeated heading too, and on the page it leaves the frame's
                // own bottom line takes its place.
                if on_cut && !bands.is_empty() && !at_boundary(&rule, dy) {
                    let mut under = rule.clone();
                    shift_rule(&mut under, dy);
                    rules.push(under);
                }
                if !(on_cut && closed) {
                    kept_rules.push(rule);
                }
            }
        }
        // Last, so that no shade the cut parts prints over it, on the page it
        // leaves and on the new one.
        kept_rules.extend(close.bottom);
        if let Some(junction) = junction_top {
            let on_junction = |rule: &RuleData| {
                is_across(rule, source.width) && (rule_extent(rule).0 - junction).abs() < 0.05
            };
            frame_top.extend(rules.extract_if(.., |rule| on_junction(rule)));
        }
        rules.extend(frame_top);
        rules.extend(heading_foot);
        if let Some(line) = junction_line {
            end_at_sides(&mut rules, line, source.width);
        }
        end_shades_at_lines(&mut rules, source.width);
        close_foot(&mut kept_rules);
        page.rules = kept_rules;
        let (stay, go): (Vec<_>, Vec<_>) = page
            .captions
            .drain(..)
            .partition(|text| text_extent(text).0 < cut - 0.3);
        page.captions = stay;
        texts.extend(go.into_iter().map(|mut text| {
            shift_text(&mut text, dy);
            text
        }));
        let (stay, go): (Vec<_>, Vec<_>) =
            page.cells.drain(..).partition(|cell| cell.y < cut - 0.3);
        page.cells = stay;
        cells.extend(go.into_iter().map(|mut cell| {
            shift_cell(&mut cell, dy);
            cell
        }));
        let new_page = FormPageData {
            width: source.width,
            height: source.height,
            transform: source.transform,
            rules,
            captions: texts,
            cells,
            bands: Vec::new(),
            rule6_layout: None,
        };
        data.papers[paper_index].pages.insert(index + 1, new_page);
        join_copies(data, &renamed);
        index += 1;
        overflow += 1;
    }
    let page = &mut data.papers[paper_index].pages[page_index];
    // A page that is not cut keeps its notes where they moved to, or as far
    // down as the page runs.
    let dy = if overflow == 0 {
        (limit - footer_top - footer_height).min(0.0)
    } else {
        content_bottom(page) + 1.0 - footer_top
    };
    page.captions
        .extend(footer_texts.into_iter().map(|mut text| {
            shift_text(&mut text, dy);
            text
        }));
    page_labels
}

/// How much of a box's side may stand over a page's cut and still be the tip
/// of a box under it.
pub(crate) const BOX_TIP: f64 = 1.5;

/// Whether `rule` is a black line from top to bottom, however short.
pub(crate) fn is_upright(rule: &RuleData) -> bool {
    let RuleData::Rect(rect) = rule else {
        return false;
    };
    let (x0, x1) = rect_across(rect);
    is_dark(&rect.fill) && x1 - x0 <= LINE_MAX
}

/// How far under a line a shade may end that belongs to the row over it.
const SHADE_OVERRUN: f64 = 1.0;

/// The shades that end just under a line across the page, with nothing shaded
/// going on from there, and that line's lower edge: a strip of the shade
/// would show under the line.
pub(crate) fn shades_past_a_line(rules: &[RuleData], width: f64) -> Vec<(usize, f64)> {
    let lines: Vec<(f64, f64)> = rules
        .iter()
        .filter(|rule| is_across(rule, width))
        .map(rule_extent)
        .collect();
    let shade = |rule: &RuleData| match rule {
        RuleData::Rect(rect)
            if !is_dark(&rect.fill)
                && !matches!(rect.fill.to_ascii_lowercase().as_str(), "#ffffff" | "#fff") =>
        {
            Some((rect_across(rect), rule_extent(rule)))
        }
        _ => None,
    };
    let shades: Vec<_> = rules.iter().filter_map(shade).collect();
    rules
        .iter()
        .enumerate()
        .filter_map(|(at, rule)| {
            let ((x0, x1), (y0, y1)) = shade(rule)?;
            let (_, foot) = lines
                .iter()
                .find(|(top, foot)| y0 < *top && y1 > foot + 0.05 && y1 <= foot + SHADE_OVERRUN)?;
            let goes_on = shades.iter().any(|((a, b), (c, d))| {
                b.min(x1) > a.max(x0) && *c > y0 + 0.05 && *c <= y1 + 0.3 && *d > y1 + 0.3
            });
            (!goes_on).then_some((at, *foot))
        })
        .collect()
}

/// Ends every such shade at its line.
fn end_shades_at_lines(rules: &mut [RuleData], width: f64) {
    for (at, foot) in shades_past_a_line(rules, width) {
        let (top, _) = rule_extent(&rules[at]);
        if let Some(piece) = rect_piece(&rules[at], top, foot) {
            rules[at] = piece;
        }
    }
}

/// The page-space extent across of a rectangle.
pub(crate) fn rect_across(rect: &RectRule) -> (f64, f64) {
    let (a, b) = (
        rect.matrix[0] * rect.x + rect.matrix[4],
        rect.matrix[0] * (rect.x + rect.w) + rect.matrix[4],
    );
    (a.min(b), a.max(b))
}

/// Whether a fill draws a line (black, or a check box's dark grey), not a
/// shade or white.
pub(crate) fn is_dark(fill: &str) -> bool {
    matches!(
        fill.to_ascii_lowercase().as_str(),
        "#000000" | "#000" | "black" | "#404040"
    )
}

/// Whether `rule` is a black line across most of a page `width` wide.
pub(crate) fn is_across(rule: &RuleData, width: f64) -> bool {
    let RuleData::Rect(rect) = rule else {
        return false;
    };
    if !is_dark(&rect.fill) {
        return false;
    }
    let (y0, y1) = rule_extent(rule);
    let (x0, x1) = rect_across(rect);
    y1 - y0 <= LINE_MAX && x1 - x0 >= width / 2.0
}

/// What of `page` is signed or written on by hand, each kept whole on one
/// page: a line of no box, shorter than half the page, with the space over it
/// that the writing and the item's number take and the caption under it; and
/// the declaration with the signatures under it.
fn writing_lines(page: &FormPageData) -> Vec<(f64, f64)> {
    const LEAST_WIDTH: f64 = 40.0;
    const WRITING_ROOM: f64 = 12.0;
    const CAPTION_NEAR: f64 = 4.0;
    const SIGNATURES_NEAR: f64 = 110.0;
    let lines = page.rules.iter().filter_map(|rule| {
        let RuleData::Rect(rect) = rule else {
            return None;
        };
        let ((x0, x1), (y0, y1)) = (rect_across(rect), rule_extent(rule));
        let short = (LEAST_WIDTH..page.width / 2.0).contains(&(x1 - x0));
        let of_a_box = || {
            page.cells.iter().any(|cell| {
                cell.fillable()
                    && cell.x < x1
                    && cell.x + cell.w > x0
                    && ((cell.y - y0).abs() < 2.0 || (cell.y + cell.h - y0).abs() < 2.0)
            })
        };
        if !is_dark(&rect.fill) || y1 - y0 > LINE_MAX || !short || of_a_box() {
            return None;
        }
        let caption_end = page
            .captions
            .iter()
            .filter(|text| {
                let ((left, right), (top, _)) = (text_across(text), ink_extent(text));
                left < x1 && right > x0 && (-0.5..CAPTION_NEAR).contains(&(top - y1))
            })
            .map(|text| ink_extent(text).1)
            .fold(y1, f64::max);
        // A box right over the line ends the room.
        let room = page
            .cells
            .iter()
            .map(|cell| cell.y + cell.h)
            .filter(|end| (y0 - WRITING_ROOM..=y0).contains(end))
            .fold(y0 - WRITING_ROOM, f64::max);
        Some((room, caption_end + 0.5))
    });
    let declarations = page.captions.iter().filter_map(|text| {
        let has = |text: &TextData, words: &str| text.text.to_ascii_lowercase().contains(words);
        // Not the receiving officer's own, in the stamp's box.
        let signs =
            |text: &TextData| has(text, "signator") || has(text, "signature") && !has(text, "ro's");
        let top = ink_extent(text).0;
        has(text, "penalties of perjury").then(|| {
            let end = page
                .captions
                .iter()
                .filter(|text| signs(text))
                .map(ink_extent)
                .filter(|(y0, _)| (0.0..SIGNATURES_NEAR).contains(&(y0 - top)))
                .map(|(_, y1)| y1)
                .fold(top, f64::max);
            (top, end)
        })
    });
    lines.chain(declarations).collect()
}

/// The page's first line across it right under its header, below the
/// header's own last line (`header_lines`) and within [`HEADER_GAP`] of the
/// header's bottom: the top of the frame that follows the header.
fn first_frame_line(
    page: &FormPageData,
    header_lines: f64,
    header_bottom: f64,
) -> Option<&RuleData> {
    page.rules
        .iter()
        .filter(|rule| {
            let y0 = rule_extent(rule).0;
            is_across(rule, page.width)
                && y0 > header_lines + 0.05
                && y0 <= header_bottom.max(header_lines) + HEADER_GAP
        })
        .min_by(|a, b| rule_extent(a).0.total_cmp(&rule_extent(b).0))
}

/// The ordinal `text` prints (`2`, ` 2.`), counted on by `n` (`3`, ` 3.`),
/// as the form's own rows count; `None` for any other text.
fn counted_ordinal(text: &str, n: usize) -> Option<String> {
    let trimmed = text.trim();
    let digits = trimmed.strip_suffix('.').unwrap_or(trimmed);
    let value: usize = digits.parse().ok()?;
    (digits.len() <= 2 && digits.bytes().all(|byte| byte.is_ascii_digit()))
        .then(|| text.replacen(digits, &(value + n).to_string(), 1))
}

/// How near a line moved onto a new page may come to a line under its header
/// and still be the same boundary.
const BOUNDARY_NEAR: f64 = 2.5;

/// How far under a page's header a frame may start and still be the
/// header's neighbour, kept at that distance on a new page.
const HEADER_GAP: f64 = 3.0;

/// An upright rectangle of a page, by its place among the page's rules.
struct Drawn {
    index: usize,
    dark: bool,
    x: (f64, f64),
    y: (f64, f64),
}

impl Drawn {
    fn width(&self) -> f64 {
        self.x.1 - self.x.0
    }

    fn height(&self) -> f64 {
        self.y.1 - self.y.0
    }
}

/// Draws the line that closes the frame at the foot of a cut page, where the
/// form's own line does not reach from side to side or a shade covers it: as
/// thick as the frame's sides.
fn close_foot(rules: &mut Vec<RuleData>) {
    /// A frame's side, not a column's hairline.
    const SIDE_MIN: f64 = 0.9;
    /// A frame this wide or wider closes; so wide is its line at least.
    const FRAME_MIN: f64 = 200.0;
    let drawn: Vec<Drawn> = rules
        .iter()
        .enumerate()
        .filter_map(|(index, rule)| {
            let RuleData::Rect(rect) = rule else {
                return None;
            };
            Some(Drawn {
                index,
                dark: is_dark(&rect.fill),
                x: rect_across(rect),
                y: rule_extent(rule),
            })
        })
        .collect();
    let uprights: Vec<&Drawn> = drawn
        .iter()
        .filter(|line| line.dark && line.width() <= LINE_MAX && line.height() > 10.0)
        .collect();
    let foot = uprights.iter().map(|side| side.y.1).fold(0.0, f64::max);
    let sides: Vec<&Drawn> = uprights
        .into_iter()
        .filter(|side| side.width() >= SIDE_MIN && side.y.1 > foot - 2.0)
        .collect();
    let left = sides
        .iter()
        .map(|side| side.x.0)
        .fold(f64::INFINITY, f64::min);
    let right = sides.iter().map(|side| side.x.1).fold(0.0, f64::max);
    let weight = sides.iter().map(|side| side.width()).fold(0.0, f64::max);
    if right - left < FRAME_MIN {
        return;
    }
    let lines: Vec<&Drawn> = drawn
        .iter()
        .filter(|line| {
            line.dark
                && line.height() <= LINE_MAX
                && line.width() > FRAME_MIN
                && line.y.0 <= foot + 0.5
                && line.y.1 >= foot - 0.5
        })
        .collect();
    let closes = |line: &Drawn| {
        let (x, y) = (
            f64::midpoint(line.x.0, line.x.1),
            f64::midpoint(line.y.0, line.y.1),
        );
        let covered = drawn.iter().any(|over| {
            over.index > line.index
                && !over.dark
                && (over.x.0..=over.x.1).contains(&x)
                && (over.y.0..=over.y.1).contains(&y)
        });
        line.height() >= weight - 0.01
            && line.x.0 <= left + 0.05
            && line.x.1 >= right - 0.05
            && !covered
    };
    if lines.iter().any(|line| closes(line)) {
        return;
    }
    // Where the form's own line is, if only a piece of it, else under the
    // sides.
    let own = lines.first().copied().or_else(|| {
        drawn.iter().find(|line| {
            line.dark
                && line.height() <= LINE_MAX
                && line.width() > line.height()
                && line.height() >= weight - 0.01
                && (line.y.1 - foot).abs() < 0.5
        })
    });
    let (top, height) = own.map_or((foot, weight), |line| (line.y.0, line.height().max(weight)));
    let pieces: BTreeSet<usize> = drawn
        .iter()
        .filter(|line| {
            line.dark
                && line.width() > line.height()
                && line.y.0 >= top - 0.05
                && line.y.1 <= top + height + 0.05
                && line.x.0 >= left - 0.05
                && line.x.1 <= right + 0.05
        })
        .map(|line| line.index)
        .collect();
    let mut index = 0;
    rules.retain(|_| {
        index += 1;
        !pieces.contains(&(index - 1))
    });
    rules.push(RuleData::Rect(RectRule {
        x: left,
        y: top,
        w: right - left,
        h: height,
        fill: "#000000".to_string(),
        stroke: String::new(),
        stroke_width: 0.0,
        matrix: crate::model::IDENTITY_MATRIX,
    }));
}

/// The top of a frame that starts with its line on the cut, where no other
/// frame crosses the cut.
fn frame_start(rules: &[RuleData], cut: f64) -> Option<f64> {
    /// A frame's side, not a column's hairline.
    const SIDE_MIN: f64 = 0.9;
    let sides: Vec<((f64, f64), f64)> = rules
        .iter()
        .filter_map(|rule| {
            let RuleData::Rect(rect) = rule else {
                return None;
            };
            let (x, y) = (rect_across(rect), rule_extent(rule));
            let side = is_dark(&rect.fill)
                && (SIDE_MIN..=LINE_MAX).contains(&(x.1 - x.0))
                && y.0 < cut - 0.3
                && y.1 > cut + LINE_MAX;
            side.then_some((x, y.0))
        })
        .collect();
    let left = sides.iter().map(|(x, _)| x.0).reduce(f64::min)?;
    let right = sides.iter().map(|(x, _)| x.1).reduce(f64::max)?;
    let top = sides.iter().map(|(_, y)| *y).reduce(f64::min)?;
    (right - left >= 200.0 && top > cut - LINE_MAX).then_some(top)
}

/// The lines closing a frame a cut crosses, for both pages of the cut.
struct FrameClose {
    /// The frame's bottom line, starting at the cut: the page that keeps the
    /// rows above draws its sides down to it.
    bottom: Vec<RuleData>,
    /// The frame's top line where its sides start on the new page.
    top: Vec<RuleData>,
    /// How far the bottom line reaches under the cut.
    weight: f64,
    /// Where the frame's lines go on from on the new page, on the page
    /// before it moves.
    from: f64,
}

/// The lines closing the frame a cut at `cut` crosses (its outermost sides
/// running across the cut): its sides go on on the new page from `from` (or
/// from the frame's top, when that is lower), moved by `dy`. A frame whose
/// sides run up through the page's header (above `header_bottom`) goes on
/// from the header's copy, and needs no top line of its own.
fn frame_closes(
    rules: &[RuleData],
    cut: f64,
    (from, header_bottom, junction): (f64, f64, Option<f64>),
    dy: f64,
) -> FrameClose {
    let none = FrameClose {
        bottom: Vec::new(),
        top: Vec::new(),
        weight: 0.0,
        from,
    };
    let uprights: Vec<(f64, f64, f64, f64)> = rules
        .iter()
        .filter_map(|rule| {
            let RuleData::Rect(rect) = rule else {
                return None;
            };
            let (y0, y1) = rule_extent(rule);
            let (x0, x1) = rect_across(rect);
            (is_dark(&rect.fill) && x1 - x0 <= LINE_MAX && y1 - y0 > LINE_MAX)
                .then_some((x0, x1, y0, y1))
        })
        .collect();
    // A side drawn in pieces, one for each added row, is one line.
    let sides: Vec<(f64, f64, f64, f64)> = uprights
        .iter()
        .filter(|(_, _, y0, y1)| *y0 < cut - 0.3 && *y1 > cut - 0.6)
        .map(|&(x0, x1, mut y0, mut y1)| {
            let pieces = || {
                uprights
                    .iter()
                    .filter(|other| (other.0 - x0).abs() < 0.3 && (other.1 - x1).abs() < 0.3)
            };
            while let Some(next) = pieces().find(|other| other.2 <= y1 + 0.6 && other.3 > y1 + 0.3)
            {
                y1 = next.3;
            }
            while let Some(next) = pieces().find(|other| other.3 >= y0 - 0.6 && other.2 < y0 - 0.3)
            {
                y0 = next.2;
            }
            (x0, x1, y0, y1)
        })
        .filter(|(_, _, _, y1)| *y1 > cut + 0.3)
        .collect();
    let (Some(left), Some(right)) = (
        sides.iter().min_by(|a, b| a.0.total_cmp(&b.0)),
        sides.iter().max_by(|a, b| a.1.total_cmp(&b.1)),
    ) else {
        return none;
    };
    if right.0 - left.1 < 20.0 {
        return none;
    }
    // A line across the whole frame meeting its sides at `y`.
    let across_at = |y: f64| -> Vec<RuleData> {
        rules
            .iter()
            .filter(|rule| {
                let RuleData::Rect(rect) = rule else {
                    return false;
                };
                let (y0, y1) = rule_extent(rule);
                let (x0, x1) = rect_across(rect);
                y1 - y0 <= LINE_MAX
                    && (y0 - 1.0..=y1 + 1.0).contains(&y)
                    && x0 <= left.1 + 1.0
                    && x1 >= right.0 - 1.0
            })
            .cloned()
            .collect()
    };
    let frame_top = left.2.max(right.2);
    let frame_bottom = left.3.min(right.3);
    let mut weight: f64 = 0.0;
    let bottom = across_at(frame_bottom)
        .into_iter()
        .map(|mut line| {
            let (y0, y1) = rule_extent(&line);
            weight = weight.max(y1 - y0);
            shift_rule(&mut line, cut - y0);
            line
        })
        .collect();
    // A frame starting right under the header starts at the junction on the
    // new page, whose line is its top; any other where its lines go on.
    let own_top = frame_top >= header_bottom - HEADER_GAP;
    let at_junction = own_top && frame_top <= header_bottom + HEADER_GAP;
    let start = match junction {
        Some(junction) if at_junction => junction,
        _ => from.max(frame_top) + dy,
    };
    let top = across_at(frame_top)
        .into_iter()
        .filter(|_| own_top && !(at_junction && junction.is_some()))
        .map(|mut line| {
            let (y0, _) = rule_extent(&line);
            shift_rule(&mut line, start - y0);
            line
        })
        .collect();
    FrameClose {
        bottom,
        top,
        weight,
        from: if own_top { start - dy } else { from },
    }
}

/// How far apart the frames of a form's parts end at most, from side to side.
const FRAMES_ALIKE: f64 = 1.5;

/// Ends the line across the page from `top` to `foot`, the first under a
/// lettered page's header, flush with the sides that go down from it. It is
/// the top line of the frame that stands there on the form's own page, and the
/// frame of the part that moved may be a hair wider or narrower (1701-MS's
/// Part III). What the header keeps of that frame's own sides, a stub under
/// the line, goes where a side of the moved part starts in the line.
fn end_at_sides(rules: &mut Vec<RuleData>, (top, foot): (f64, f64), width: f64) {
    let sides: Vec<((f64, f64), f64)> = rules
        .iter()
        .filter_map(|rule| {
            let RuleData::Rect(rect) = rule else {
                return None;
            };
            let (y0, y1) = rule_extent(rule);
            (is_upright(rule) && y0 < top + LINE_MAX && y1 > top + 2.0 * LINE_MAX)
                .then(|| (rect_across(rect), y0))
        })
        .collect();
    let left = sides.iter().min_by(|a, b| a.0.0.total_cmp(&b.0.0)).copied();
    let right = sides.iter().max_by(|a, b| a.0.1.total_cmp(&b.0.1)).copied();
    let (Some(((left, _), left_from)), Some(((_, right), right_from))) = (left, right) else {
        return;
    };
    let near = |end: f64, side: f64| (end - side).abs() < FRAMES_ALIKE;
    rules.retain(|rule| {
        let RuleData::Rect(rect) = rule else {
            return true;
        };
        let (y0, y1) = rule_extent(rule);
        let (x0, x1) = rect_across(rect);
        let stub = is_upright(rule) && (y0 - top).abs() < 0.05 && y1 <= top + 2.0 * LINE_MAX;
        !(stub
            && ((near(x0, left) && left_from <= foot) || (near(x1, right) && right_from <= foot)))
    });
    for rule in rules.iter_mut() {
        if !is_across(rule, width) || (rule_extent(rule).0 - top).abs() > 0.05 {
            continue;
        }
        let RuleData::Rect(rect) = rule else {
            continue;
        };
        let (x0, x1) = rect_across(rect);
        let x0 = if near(x0, left) { left } else { x0 };
        let x1 = if near(x1, right) { right } else { x1 };
        rect.x = (x0 - rect.matrix[4]) / rect.matrix[0];
        rect.w = (x1 - x0) / rect.matrix[0];
    }
}

/// The page's lowest full-width line, when only notes follow it.
fn footer_line(page: &FormPageData) -> Option<f64> {
    let line = page
        .rules
        .iter()
        .filter_map(|rule| {
            let RuleData::Rect(rect) = rule else {
                return None;
            };
            let (y0, y1) = rule_extent(rule);
            let wide = (rect.matrix[0] * rect.w).abs() >= page.width * 0.6;
            (wide && y1 - y0 <= 3.0).then_some(y1)
        })
        .fold(f64::NAN, f64::max);
    if line.is_nan() {
        return None;
    }
    let below_cells = page.cells.iter().any(|cell| cell.y >= line - 0.5);
    let notes = page
        .captions
        .iter()
        .any(|text| text_extent(text).0 >= line - 0.5);
    (notes && !below_cells).then_some(line)
}

/// Gives every copied caption and input its own place in the sheet's source
/// order: the first of each source index keeps it, a copy after it takes the
/// next one past the sheet's last.
fn renumber_copies(papers: &mut [SheetPaperData]) {
    let pages = || papers.iter().flat_map(|paper| &paper.pages);
    let inputs = |page: &FormPageData| -> Vec<u32> {
        page.cells
            .iter()
            .flat_map(|cell| {
                cell.inputs.iter().chain(
                    cell.comb_slots
                        .iter()
                        .filter_map(|slot| slot.input.as_ref()),
                )
            })
            .filter_map(|input| input.source_index)
            .collect()
    };
    let last = pages()
        .flat_map(|page| {
            let mut all = inputs(page);
            all.extend(page.captions.iter().filter_map(|text| text.source_index));
            all
        })
        .max()
        .unwrap_or(0);
    let mut next = last;
    let mut seen = BTreeSet::new();
    let mut place = |index: &mut Option<u32>| {
        if let Some(value) = index
            && !seen.insert(*value)
        {
            next += 1;
            *value = next;
        }
    };
    for page in papers.iter_mut().flat_map(|paper| paper.pages.iter_mut()) {
        for text in &mut page.captions {
            place(&mut text.source_index);
        }
        for cell in &mut page.cells {
            for input in &mut cell.inputs {
                place(&mut input.source_index);
            }
            for slot in &mut cell.comb_slots {
                if let Some(input) = &mut slot.input {
                    place(&mut input.source_index);
                }
            }
        }
    }
}

/// `data` grown by the rows `fields` adds to its tables and by what its long
/// texts need, or `None` when it prints as it is.
pub(crate) fn grow_sheet(
    data: &SheetData,
    fields: &BTreeMap<String, String>,
) -> Option<GrownSheet> {
    crate::fill::grown_to_fit(data, fields, &crate::fill::OwnPages::of(data))
}

/// `data` grown by the rows `fields` adds to its tables and with the boxes
/// `taller` names as tall as it says, cut into the pages it prints on; `None`
/// when nothing grows.
pub(crate) fn grow_rows(
    data: &SheetData,
    fields: &BTreeMap<String, String>,
    taller: &TallerCells,
) -> Option<GrownSheet> {
    let tables = tables(data, fields);
    if tables.is_empty() && taller.is_empty() {
        return None;
    }
    let keys = keyed_ids(data);
    let checks = crate::fill::x_mark_boxes(data);
    let limit = fill_limit(data);
    let mut grown = data.clone();
    // Its pages are no longer the form's own, which these name by number.
    for page in grown.papers.iter_mut().flat_map(|paper| &mut paper.pages) {
        page.rule6_layout = None;
    }
    let mut totals = BTreeMap::new();
    let mut page_labels = Vec::new();
    let mut form_pages_before = 0;
    for paper_index in 0..grown.papers.len() {
        let mut page_index = 0;
        let mut source_pages = 0;
        while page_index < grown.papers[paper_index].pages.len() {
            let mut source = grown.papers[paper_index].pages[page_index].clone();
            source_pages += 1;
            let page_number = form_pages_before + source_pages;
            let found = slices(&source, &tables, &keys);
            let stretched = source
                .cells
                .iter()
                .any(|cell| taller.contains_key(&cell.id));
            if found.is_empty() && !stretched {
                page_index += 1;
                continue;
            }
            let mut renamed = Vec::new();
            // Each table's column heading on the page before it grew, and its
            // rows' extent once the page has grown. Slices grow lowest first,
            // so each one moves the tables already grown below it.
            let mut extents: Vec<GrownTable> = Vec::new();
            for (number, slice) in found.iter().enumerate() {
                let table = &tables[slice.table];
                let before = renamed.len();
                let page = &mut grown.papers[paper_index].pages[page_index];
                grow_slice(
                    page,
                    slice,
                    table,
                    &keys,
                    &format!("+{number}-"),
                    &mut renamed,
                );
                let grow = slice.grown(table.rows);
                for below in &mut extents {
                    below.moved(|y| y + grow);
                }
                let heading = column_heading(&source, slice);
                let end = table_end(&source, slice, heading.0);
                let closes = end < slice.bottom + TRAILER_ROWS * slice.pitch() - 0.5;
                extents.push(GrownTable {
                    heading,
                    first_row: heading.1,
                    row_lines: (0..=table.rows)
                        .map(|n| slice.bottom + slice.lead + slice.pitch() * n as f64)
                        .collect(),
                    end: end + grow,
                    last_row: if closes {
                        end + grow - slice.pitch()
                    } else {
                        f64::INFINITY
                    },
                    labels: group_labels(&source, slice),
                });
                let added: Vec<_> = renamed.drain(before..).collect();
                for (ids, n) in added {
                    let columns = &table.columns;
                    let row = (table.subtotal.is_none() || n > 0).then(|| table.row_name(n));
                    join_added_row(
                        &mut grown,
                        &ids,
                        &|key| match (&table.subtotal, n) {
                            // The totalling line's amount prints the total.
                            (Some(subtotal), 0) => Some(subtotal.key.clone()),
                            _ => columns
                                .iter()
                                .find(|(anchor, _)| anchor == key)
                                .map(|(_, added)| added.key(n)),
                        },
                        row.as_ref(),
                    );
                }
                if let Some(subtotal) = &table.subtotal {
                    totals.insert(subtotal.key.clone(), subtotal.value.clone());
                }
            }
            // The page's band templates describe its rows as they were; only
            // the continuation of tables that did not grow reads them, from
            // the sheet before it grew.
            grown.papers[paper_index].pages[page_index].bands.clear();
            let page_count = grown.papers[paper_index].pages.len();
            let grow: f64 = found
                .iter()
                .map(|slice| slice.grown(tables[slice.table].rows))
                .sum();
            let mut footer = footer_line(&source).map(|line| line + grow);
            let room = limit - page_header_bottom(&source, limit) - TALL_ROW_ROOM;
            let page = &mut grown.papers[paper_index].pages[page_index];
            for (bottom, by) in crate::tall_rows::stretch_rows(page, taller, &checks, room) {
                let moved = |y: f64| if y >= bottom - 1.0 { y + by } else { y };
                for table in &mut extents {
                    table.moved(moved);
                }
                footer = footer.map(moved);
            }
            // The lettered pages repeat the page's header as it prints, or as
            // the form has it where a text in it takes too much of a page:
            // the copies of that text then end in "...".
            let mut printed = source.clone();
            let moves = crate::tall_rows::stretch_rows(&mut printed, taller, &checks, room);
            let header = page_header_bottom(&source, limit);
            let growth: f64 = moves
                .iter()
                .filter(|(bottom, _)| *bottom <= header + 1.0)
                .map(|(_, by)| by)
                .sum();
            if growth <= HEADER_GROWTH_MAX {
                source = printed;
                for (bottom, by) in moves {
                    for table in &mut extents {
                        for y in [&mut table.heading.0, &mut table.heading.1] {
                            *y += if *y >= bottom - 1.0 { by } else { 0.0 };
                        }
                    }
                }
            }
            let entered = entered_cells(&grown, fields, &keyed_ids(&grown), &keys);
            page_labels.extend(paginate(
                &mut grown,
                paper_index,
                page_index,
                &source,
                limit,
                extents,
                footer,
                page_number,
                &entered,
            ));
            page_index += grown.papers[paper_index].pages.len() - page_count + 1;
        }
        form_pages_before += source_pages;
    }
    renumber_copies(&mut grown.papers);
    let mut values = copied_dates(&grown, fields);
    values.extend(totals);
    Some(GrownSheet {
        data: grown,
        fields: values,
        page_labels,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The header a lettered page repeats keeps every picture of its page's
    /// header but the barcode, for every page of every form.
    #[test]
    fn a_repeated_header_keeps_its_pictures_but_the_barcode() {
        let (mut faults, mut seals) = (Vec::new(), 0);
        for slug in crate::embedded_slugs() {
            let data = crate::embedded_sheet(slug).expect("embedded sheet");
            let pages = data.papers.iter().flat_map(|paper| &paper.pages);
            for (index, page) in pages.enumerate() {
                let name = format!("{slug} page {}", index + 1);
                let bottom = page_header_bottom(page, content_bottom(page));
                let (rules, ..) =
                    header_copy(page, bottom, (index + 1, "A"), "@1", &mut BTreeMap::new());
                let pictures = |rules: &[RuleData]| -> Vec<RuleData> {
                    let picture = |rule: &&RuleData| matches!(rule, RuleData::Image(_));
                    rules.iter().filter(picture).cloned().collect()
                };
                let own: Vec<RuleData> = pictures(&page.rules)
                    .into_iter()
                    .filter(|rule| rule_extent(rule).0 < bottom)
                    .collect();
                if own.iter().filter(|rule| is_barcode(rule)).count() > 1 {
                    faults.push(format!("{name}: more than one barcode"));
                }
                let expected: Vec<RuleData> =
                    own.into_iter().filter(|rule| !is_barcode(rule)).collect();
                if pictures(&rules) != expected {
                    faults.push(format!("{name}: a picture of the header is missing"));
                }
                let square = |rule: &RuleData| {
                    let RuleData::Image(image) = rule else {
                        return false;
                    };
                    let (wide, tall) = (image.matrix[0], image.matrix[3].abs());
                    tall > 20.0 && wide < 2.0 * tall
                };
                if index == 0 {
                    if !expected.iter().any(square) {
                        faults.push(format!("{name}: no seal"));
                    }
                    seals += 1;
                }
            }
        }
        assert!(faults.is_empty(), "{}", faults.join("\n"));
        assert_eq!(seals, 44, "forms whose first page was read");
    }

    #[test]
    fn overflow_pages_take_letters_after_their_page() {
        assert_eq!(overflow_letters(0), "A");
        assert_eq!(overflow_letters(1), "B");
        assert_eq!(overflow_letters(25), "Z");
        assert_eq!(overflow_letters(26), "AA");
        assert_eq!(
            relabel("BIR Form 2550M - February 2007 (ENCS)   Page 2", 2, "A"),
            Some((
                "BIR Form 2550M - February 2007 (ENCS)   Page 2-A".to_owned(),
                "Page 2-A".to_owned()
            ))
        );
        assert_eq!(
            relabel("Page 1", 2, "A"),
            Some(("Page 2-A".to_owned(), "Page 2-A".to_owned()))
        );
        assert_eq!(relabel("Page", 1, "A"), None);
    }

    #[test]
    fn an_added_rows_label_names_its_own_row() {
        assert_eq!(
            added_row_label(
                "Schedule 1 row 10 (XM060 other 2) Description (specify)",
                &RowName::Under { n: 1, last: 10 }
            ),
            "Schedule 1 row 11 Description (specify)"
        );
        assert_eq!(
            added_row_label(
                "Schedule 1 continuation row 10 (XM060 other 2) Description",
                &RowName::Under { n: 2, last: 10 }
            ),
            "Schedule 1 continuation row 12 Description"
        );
        assert_eq!(
            added_row_label(
                "Part IV 42 Description",
                &RowName::Printed("42.2".to_owned())
            ),
            "Part IV 42 Description, row 42.2"
        );
        // Keys that count from 0: the second row's end in 1.
        assert_eq!(
            added_row_label(
                "Schedule 1 row 2 (C) Description",
                &RowName::Under { n: 1, last: 1 }
            ),
            "Schedule 1 row 3 (C) Description"
        );
    }

    #[test]
    fn a_page_is_cut_above_parts_schedules_and_their_sections() {
        assert!(section_start("Part V – Background Information on Spouse"));
        assert!(section_start("IV.B – For 8% Income Tax Rate"));
        assert!(section_start("IV.C"));
        assert!(!section_start("i.e. the amount"));
        assert!(!section_start("IV"));
        assert!(!section_start("V.A.T."));
        assert!(!part_start("IV.B – For 8% Income Tax Rate"));
    }

    #[test]
    fn an_added_row_counts_on_from_its_anchors_ordinal() {
        assert_eq!(counted_ordinal("2", 1).as_deref(), Some("3"));
        assert_eq!(counted_ordinal(" 2.", 8).as_deref(), Some(" 10."));
        assert_eq!(counted_ordinal("4%", 1), None);
        assert_eq!(counted_ordinal("XM060", 1), None);
        assert_eq!(counted_ordinal("2025", 1), None);
    }

    #[test]
    fn a_template_key_names_its_added_row() {
        let key = AddedKey::new("frm1700:txtPg2I4_{n}PartVIEmployerName1", 0);
        assert_eq!(
            key.row_of("frm1700:txtPg2I4_12PartVIEmployerName1"),
            Some(12)
        );
        assert_eq!(key.row_of("frm1700:txtPg2I4PartVIEmployerName1"), None);
        let stem = AddedKey::new("frm1800:txtSchedA{n}", 5);
        assert_eq!(stem.key(2), "frm1800:txtSchedA7");
        assert_eq!(stem.row_of("frm1800:txtSchedA7"), Some(2));
        assert_eq!(stem.row_of("frm1800:txtSchedA5"), None);
    }
}
