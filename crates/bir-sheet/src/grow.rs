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

use std::collections::{BTreeMap, BTreeSet, HashMap};

use serde_json::Value;

use crate::added_rows::{added_key, added_rows_on_sheet};
use crate::model::{
    CellData, FormPageData, InputData, Rule6FieldData, Rule6LayoutBandData, Rule6PageLayoutData,
    RuleData, SheetData, SheetPaperData, TextData,
};

/// Whether a page the added rows push onto prints the source page's barcode
/// image. Its code text (such as "1700 01/18ENCS P2") prints either way.
pub(crate) const OVERFLOW_PAGE_PRINTS_BARCODE: bool = false;

/// The note an added row of a subtotalled anchor prints beside its number:
/// its amounts are already inside the anchor row's.
const PART_OF_ROW: &str = "part of row";

/// The thickest a rule is and still a line, in sheet units.
const LINE_MAX: f64 = 2.0;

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
/// wherever in the caption it stands; `None` when it names no page.
fn relabel(text: &str, letters: &str) -> Option<String> {
    let mut from = 0;
    while let Some(at) = text[from..].find("Page ") {
        let start = from + at + "Page ".len();
        let digits = text[start..].bytes().take_while(u8::is_ascii_digit).count();
        if digits > 0 {
            let end = start + digits;
            return Some(format!("{}-{letters}{}", &text[..end], &text[end..]));
        }
        from = start;
    }
    None
}

/// A sheet grown by its added rows, and the schedules grown in it.
pub(crate) struct GrownSheet {
    pub(crate) data: SheetData,
    /// The headings of the schedules whose added rows print in their table.
    pub(crate) headings: BTreeSet<String>,
}

/// How a column names an added row's key.
enum AddedKey {
    Template(&'static str),
    Stem { stem: String, last: usize },
}

impl AddedKey {
    fn key(&self, n: usize) -> String {
        match self {
            Self::Template(template) => added_key(template, n),
            Self::Stem { stem, last } => format!("{stem}{}", last + n),
        }
    }

    /// The added row a key names, if it is one of this column's.
    fn row_of(&self, key: &str) -> Option<usize> {
        let (prefix, suffix, base) = match self {
            Self::Template(template) => {
                let (prefix, suffix) = template.split_once("{n}")?;
                (prefix, suffix, 0)
            }
            Self::Stem { stem, last } => (stem.as_str(), "", *last),
        };
        let middle = key.strip_prefix(prefix)?.strip_suffix(suffix)?;
        if middle.is_empty() || !middle.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        middle
            .parse::<usize>()
            .ok()?
            .checked_sub(base)
            .filter(|n| *n > 0)
    }
}

/// One table with added rows.
struct Table {
    heading: String,
    /// The anchor row's printed number or letter.
    anchor: String,
    /// Each anchor cell's print key, with its added rows' keys.
    columns: Vec<(String, AddedKey)>,
    /// How added row `n` is numbered.
    numbering: Numbering,
    /// The added rows filled in.
    rows: usize,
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
            Numbering::Dotted => Some(format!("{}.{n}", self.anchor)),
            Numbering::Counting(anchor) => Some((anchor + n).to_string()),
            Numbering::Unnumbered => None,
        }
    }
}

/// The form tables whose added rows go on counting from the anchor: the
/// official form numbers them (2000-OT Schedule 1.A: 1, 2, 3, …).
const COUNTING_TABLES: &[(&str, &str)] = &[("2000-ot-2018", "1.A")];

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
            .map(|(anchor, template)| (anchor.to_string(), AddedKey::Template(template)))
            .collect();
        let count = added_rows(&columns);
        if count > 0 {
            tables.push(Table {
                heading: rows.heading.to_string(),
                anchor: rows.anchor.to_string(),
                columns,
                numbering: Numbering::Dotted,
                rows: count,
            });
        }
    }
    let registry: Vec<&str> = crate::continuation::POPUP_SCHEDULES
        .iter()
        .filter(|definition| definition.slug == data.slug)
        .map(|definition| definition.heading)
        .collect();
    let parsed: Value = serde_json::to_value(&data.writer_cells).unwrap_or(Value::Null);
    for spec in crate::continuation::discover_schedules(&parsed) {
        if registry
            .iter()
            .any(|heading| heading.eq_ignore_ascii_case(&spec.heading))
        {
            continue;
        }
        let Some(last) = spec.columns.iter().map(|column| column.end_idx).max() else {
            continue;
        };
        let first = spec
            .columns
            .iter()
            .map(|column| column.start_idx)
            .min()
            .unwrap_or(1);
        let columns: Vec<_> = spec
            .columns
            .iter()
            .filter(|column| column.end_idx == last)
            .map(|column| {
                (
                    format!("{}{last}", column.stem),
                    AddedKey::Stem {
                        stem: column.stem.clone(),
                        last,
                    },
                )
            })
            .collect();
        let count = added_rows(&columns);
        if count > 0 {
            let anchor = if first == 0 { last + 1 } else { last };
            tables.push(Table {
                heading: spec.heading.clone(),
                anchor: anchor.to_string(),
                columns,
                numbering: if COUNTING_TABLES
                    .iter()
                    .any(|(slug, part)| data.slug == *slug && spec.heading.contains(part))
                {
                    Numbering::Counting(anchor)
                } else {
                    Numbering::Unnumbered
                },
                rows: count,
            });
        }
    }
    tables
}

/// The print key of every cell and input a join or the cell itself keys, by
/// its id.
fn keyed_ids(data: &SheetData) -> HashMap<String, String> {
    let cells = &data.writer_cells;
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
    for page in data.papers.iter().flat_map(|paper| &paper.pages) {
        for cell in &page.cells {
            if !cell.writer_key.is_empty() {
                put(&cell.id, &cell.writer_key);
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
fn rule_extent(rule: &RuleData) -> (f64, f64) {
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

fn text_extent(text: &TextData) -> (f64, f64) {
    let top = text.transform[3] * text.y + text.transform[5];
    (
        top,
        top + text.line_height.max(text.h) * text.transform[3].abs(),
    )
}

/// Moves a rule down by `dy` page units. A rectangle keeps its page's matrix
/// (lines of one matrix are joined where they meet) and moves within it.
fn shift_rule(rule: &mut RuleData, dy: f64) {
    match rule {
        RuleData::Rect(rect) if rect.matrix[3] > 0.0 => rect.y += dy / rect.matrix[3],
        RuleData::Rect(rect) => rect.matrix[5] += dy,
        RuleData::Image(image) => image.matrix[5] += dy,
        RuleData::Path(path) => path.matrix[5] += dy,
    }
}

fn shift_text(text: &mut TextData, dy: f64) {
    text.transform[5] += dy;
}

fn shift_cell(cell: &mut CellData, dy: f64) {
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
/// same key as its original, so it joins the original's join (a date or a
/// derived join keeps one cell, so its copy stays blank).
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
) {
    let cells = &mut data.writer_cells;
    let id = |old: &String| renamed.get(old).cloned();
    let mut joins = Vec::new();
    for join in &cells.joins {
        let ids: Vec<_> = join.html_ids.iter().filter_map(id).collect();
        if let (false, Some(key)) = (ids.is_empty(), rekey(&join.writer_key)) {
            let mut copy = join.clone();
            copy.writer_key = key;
            copy.html_ids = ids;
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
            xboxes.push(copy);
        }
    }
    cells.xbox_joins.extend(xboxes);
}

/// One row slice of a table on a page: where its anchor row sits.
struct Slice {
    table: usize,
    top: f64,
    bottom: f64,
    /// The cells of the anchor row printing one of the table's columns.
    anchor_cells: Vec<usize>,
}

impl Slice {
    fn pitch(&self) -> f64 {
        self.bottom - self.top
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
                }),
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
    let (top, bottom, pitch) = (slice.top, slice.bottom, slice.pitch());
    let grow = pitch * table.rows as f64;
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
    if let Some(layout) = &mut page.rule6_layout {
        // The page's trailing space takes the added rows: its top moves
        // down, its bottom stays.
        for band in &mut layout.bands {
            let trailing = band.kind == TRAILING_SPACE;
            if band.y0 >= bottom - 0.5 {
                band.y0 += grow;
                band.y1 = if trailing {
                    band.y1.max(band.y0 + 1.0)
                } else {
                    band.y1 + grow
                };
            } else if band.y1 > bottom - 0.5 && !trailing {
                band.y1 += grow;
            }
        }
        for field in &mut layout.rule6_fields {
            if field.insert_after_y >= bottom - 0.5 {
                field.insert_after_y += grow;
            }
        }
    }

    let anchors: BTreeSet<&str> = table.columns.iter().map(|(key, _)| key.as_str()).collect();
    // The anchor's number, and an empty label cell wide enough for the note.
    let ordinal = row_texts
        .iter()
        .find(|text| text.text.trim() == table.anchor)
        .cloned();
    let note_room = matches!(table.numbering, Numbering::Dotted)
        && row_cells.iter().any(|cell| {
            cell.w >= 100.0
                && cell.inputs.is_empty()
                && cell.comb_slots.is_empty()
                && cell_key(cell, keys).is_none()
        });
    for n in 1..=table.rows {
        let dy = pitch * n as f64;
        let suffix = format!("{prefix}{n}");
        for rule in &row_rules {
            let mut copy = rule.clone();
            shift_rule(&mut copy, dy);
            page.rules.push(copy);
        }
        for text in &row_texts {
            let mut copy = text.clone();
            copy.id = format!("{}{suffix}", text.id);
            if text.text.trim() == table.anchor {
                let Some(number) = table.number(n) else {
                    continue;
                };
                copy.text = number;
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
}

impl GrownTable {
    fn moved(&mut self, by: impl Fn(f64) -> f64) {
        self.first_row = by(self.first_row);
        self.row_lines.iter_mut().for_each(|line| *line = by(*line));
        self.end = by(self.end);
    }

    /// Whether a cut at `y` would part the rows under the added ones.
    fn parts_trailer(&self, y: f64) -> bool {
        let last = self.row_lines.last().copied().unwrap_or(self.end);
        y > last + 0.5 && y < self.end - 0.5
    }
}

/// How far down a page's own items reach.
fn content_bottom(page: &FormPageData) -> f64 {
    let rules = page
        .rules
        .iter()
        .filter(|rule| !matches!(rule, RuleData::Path(_)))
        .map(|rule| rule_extent(rule).1);
    let texts = page.captions.iter().map(|text| text_extent(text).1);
    let cells = page.cells.iter().map(|cell| cell.y + cell.h);
    rules.chain(texts).chain(cells).fold(0.0, f64::max)
}

/// The page's header: everything above `bottom`, with new ids, the page label
/// turned into `label` and, unless overflow pages print it, no barcode image.
fn header_copy(
    page: &FormPageData,
    bottom: f64,
    (page_number, letters): (usize, &str),
    suffix: &str,
    renamed: &mut BTreeMap<String, String>,
) -> (Vec<RuleData>, Vec<TextData>, Vec<CellData>) {
    // A line running on past the header (the page's frame) keeps its part
    // beside the header.
    let rules = page
        .rules
        .iter()
        .filter(|rule| OVERFLOW_PAGE_PRINTS_BARCODE || !matches!(rule, RuleData::Image(_)))
        .filter_map(|rule| {
            let (y0, y1) = rule_extent(rule);
            if y0 >= bottom {
                None
            } else if y1 <= bottom + 2.0 {
                Some(rule.clone())
            } else {
                rect_piece(rule, y0, bottom)
            }
        })
        .collect();
    let mut labelled = false;
    let mut texts: Vec<TextData> = page
        .captions
        .iter()
        .filter(|text| text_extent(text).0 < bottom - 1.0)
        .map(|text| {
            let mut copy = text.clone();
            copy.id = format!("{}{suffix}", text.id);
            if let Some(label) = relabel(&copy.text, letters) {
                copy.text = label;
                labelled = true;
            }
            copy
        })
        .collect();
    // A page that prints no page number gets one, on the line under its
    // edition ("January 2010 (ENCS)").
    if !labelled
        && let Some(edition) = texts
            .iter()
            .filter(|text| text.text.contains("(ENCS)"))
            .min_by(|a, b| text_extent(a).0.total_cmp(&text_extent(b).0))
    {
        let mut label = edition.clone();
        label.id = format!("{}-page", edition.id);
        label.text = format!("Page {page_number}-{letters}");
        shift_text(&mut label, edition.line_height.max(edition.size));
        texts.push(label);
    }
    let cells = page
        .cells
        .iter()
        .filter(|cell| cell.y < bottom - 1.0)
        .map(|cell| renamed_cell(cell, suffix, renamed))
        .collect();
    (rules, texts, cells)
}

/// The column heading of the table whose anchor row is `slice`: the items
/// between the last field above the table's first row and that row.
fn column_heading(page: &FormPageData, slice: &Slice) -> (f64, f64) {
    let anchor_columns: Vec<(f64, f64)> = slice
        .anchor_cells
        .iter()
        .map(|index| (page.cells[*index].x, page.cells[*index].w))
        .collect();
    let same_column = |cell: &CellData| {
        anchor_columns
            .iter()
            .any(|(x, w)| (cell.x - x).abs() < 0.5 && (cell.w - w).abs() < 0.5)
    };
    let mut first_row = slice.top;
    while let Some(above) = page
        .cells
        .iter()
        .filter(|cell| same_column(cell))
        .filter(|cell| cell.y < first_row - 0.5 && (cell.y + cell.h - first_row).abs() <= 3.0)
        .map(|cell| cell.y)
        .reduce(f64::min)
    {
        first_row = above;
    }
    let field_above = page
        .cells
        .iter()
        .filter(|cell| cell.field_kind.is_some() && cell.y + cell.h <= first_row - 0.5)
        .map(|cell| cell.y + cell.h)
        .fold(0.0, f64::max);
    (field_above.max(first_row - 60.0), first_row)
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
        .min(next_section(page, slice.bottom))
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

fn section_start(text: &str) -> bool {
    let low = text.trim_start().to_ascii_lowercase();
    low.starts_with("part ") || low.starts_with("schedule ")
}

/// Moves what no longer fits on the page at `paper.pages[index]` onto new
/// pages right after it, each with the page's header and, where a table is
/// cut, its column heading. `grown_tables` holds each grown table's column
/// heading on `source` (the page before it grew) and its rows' extent on the
/// grown page.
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
) {
    // The page's notes under its last full-width line stay on it, under
    // what it keeps.
    let footer_texts: Vec<TextData> = match footer {
        Some(line) => {
            let page = &mut data.papers[paper_index].pages[page_index];
            let (notes, rest): (Vec<_>, Vec<_>) = page
                .captions
                .drain(..)
                .partition(|text| text_extent(text).0 >= line - 0.5);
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
    let header_bottom =
        crate::band_continuation::detect_page_header_bottom(source, first_table.min(limit));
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
            .chain(page.captions.iter().map(text_extent))
            .chain(
                page.rules
                    .iter()
                    .filter(|rule| !matches!(rule, RuleData::Rect(_)))
                    .map(rule_extent),
            )
            .collect();
        let straddled = |cut: f64| {
            unsplit
                .iter()
                .any(|(y0, y1)| *y0 < cut - 0.3 && *y1 > cut + 0.3)
        };
        let allowed = |y: &f64| {
            *y > floor
                && *y <= limit
                && !straddled(*y)
                && !grown_tables.iter().any(|table| table.parts_trailer(*y))
        };
        // The lowest section start or added-row line that fits, else the
        // lowest place no item crosses.
        let sections = page
            .captions
            .iter()
            .filter(|text| section_start(&text.text))
            .map(|text| text_extent(text).0);
        let lines = grown_tables
            .iter()
            .flat_map(|table| table.row_lines.iter().copied());
        let preferred = sections
            .chain(lines)
            .filter(allowed)
            .fold(f64::NAN, f64::max);
        let any = unsplit
            .iter()
            .map(|(y0, _)| *y0)
            .filter(allowed)
            .fold(f64::NAN, f64::max);
        let cut = [preferred, any, limit]
            .into_iter()
            .find(|y| !y.is_nan())
            .unwrap_or(limit);

        let suffix = format!("@{}", overflow + 1);
        let letters = overflow_letters(overflow);
        let mut renamed = BTreeMap::new();
        let (mut rules, mut texts, mut cells) = header_copy(
            source,
            header_bottom,
            (page_number, &letters),
            &suffix,
            &mut renamed,
        );
        // Below the header and every line of it (its bottom border runs a
        // little under the header's own bottom).
        let header_end = rules
            .iter()
            .map(|rule| rule_extent(rule).1)
            .fold(header_bottom + 2.0, f64::max);
        let heading = grown_tables
            .iter()
            .find(|table| cut > table.first_row + 0.5 && cut < table.end - 0.5)
            .map(|table| table.heading);
        let room = heading.map_or(0.0, |(heading_top, heading_bottom)| {
            heading_bottom - heading_top
        });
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
        if let Some((heading_top, heading_bottom)) = heading {
            // The column heading ends where the moved rows begin; the line
            // they were cut at is its bottom border.
            let dy = top - heading_bottom;
            for rule in &source.rules {
                let (y0, y1) = rule_extent(rule);
                let border = y0 >= heading_bottom - 1.5 && y1 - y0 <= LINE_MAX;
                if y0 >= heading_top - 0.2 && y1 <= heading_bottom + 0.5 && !border {
                    let mut copy = rule.clone();
                    shift_rule(&mut copy, dy);
                    rules.push(copy);
                }
            }
            for text in &source.captions {
                let (y0, _) = text_extent(text);
                if y0 >= heading_top - 0.5 && y0 < heading_bottom - 0.5 {
                    let mut copy = text.clone();
                    copy.id = format!("{}{suffix}-heading", text.id);
                    shift_text(&mut copy, dy);
                    texts.push(copy);
                }
            }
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
        let mut kept_rules = Vec::new();
        for rule in page.rules.drain(..) {
            let (y0, y1) = rule_extent(&rule);
            if y0 >= cut - 0.3 {
                let mut moved = rule;
                shift_rule(&mut moved, dy);
                rules.push(moved);
            } else if y1 > cut + 0.3 && matches!(rule, RuleData::Rect(_)) {
                // The line goes on from the header down, beside the column
                // heading too.
                let from = (cut - (top - header_bottom)).max(y0);
                if let Some(mut lower) = rect_piece(&rule, from, y1) {
                    shift_rule(&mut lower, dy);
                    rules.push(lower);
                }
                kept_rules.extend(rect_piece(&rule, y0, cut));
            } else {
                kept_rules.push(rule);
            }
        }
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
        let moved: BTreeSet<String> = go.iter().map(|cell| cell.id.clone()).collect();
        cells.extend(go.into_iter().map(|mut cell| {
            shift_cell(&mut cell, dy);
            cell
        }));
        let new_layout = page.rule6_layout.take().and_then(|layout| {
            let (kept, carried) = split_rule6(layout, &moved, cut, dy, top, source.height, &suffix);
            page.rule6_layout = kept;
            carried
        });
        let new_page = FormPageData {
            width: source.width,
            height: source.height,
            transform: source.transform,
            rules,
            captions: texts,
            cells,
            bands: Vec::new(),
            rule6_layout: new_layout,
        };
        data.papers[paper_index].pages.insert(index + 1, new_page);
        join_copies(data, &renamed);
        index += 1;
        overflow += 1;
    }
    let page = &mut data.papers[paper_index].pages[page_index];
    let dy = if overflow == 0 {
        0.0
    } else {
        content_bottom(page) + 1.0 - footer_top
    };
    page.captions
        .extend(footer_texts.into_iter().map(|mut text| {
            shift_text(&mut text, dy);
            text
        }));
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

/// Renumbers every Rule 6 layout after pages were added.
/// The Rule 6 band kind that takes what a page grows by.
const TRAILING_SPACE: &str = "trailing_space";

/// A page's Rule 6 layout cut at `cut`: the part that stays, with trailing
/// space from the cut down, and the part that goes with the cells in
/// `moved` onto the next page, moved by `dy` under its header (which ends at
/// `top`), with trailing space down to `height`. A part with no field is
/// `None`.
fn split_rule6(
    layout: Rule6PageLayoutData,
    moved: &BTreeSet<String>,
    cut: f64,
    dy: f64,
    top: f64,
    height: f64,
    suffix: &str,
) -> (Option<Rule6PageLayoutData>, Option<Rule6PageLayoutData>) {
    let trailing = |id: String, y0: f64| Rule6LayoutBandData {
        id,
        kind: TRAILING_SPACE.to_owned(),
        y0,
        y1: height.max(y0 + 1.0),
        min_height_pt: None,
    };
    let mut kept_bands: Vec<Rule6LayoutBandData> = layout
        .bands
        .iter()
        .filter(|band| band.y0 < cut - 0.3 && band.kind != TRAILING_SPACE)
        .cloned()
        .map(|mut band| {
            band.y1 = band.y1.min(cut);
            band
        })
        .collect();
    kept_bands.push(trailing(format!("grow{suffix}-kept"), cut));
    let mut carried_bands = vec![Rule6LayoutBandData {
        id: format!("grow{suffix}-header"),
        kind: "page_header".to_owned(),
        y0: 0.0,
        y1: top,
        min_height_pt: None,
    }];
    carried_bands.extend(
        layout
            .bands
            .iter()
            .filter(|band| band.y1 > cut + 0.3 && band.kind != TRAILING_SPACE)
            .map(|band| Rule6LayoutBandData {
                id: format!("{}{suffix}", band.id),
                y0: band.y0.max(cut) + dy,
                y1: band.y1 + dy,
                ..band.clone()
            }),
    );
    let end = carried_bands.iter().map(|band| band.y1).fold(top, f64::max);
    carried_bands.push(trailing(format!("grow{suffix}-trailing"), end));
    // A field goes with its cell, and points at the band it now lies in.
    let within = |bands: &[Rule6LayoutBandData], y: f64| {
        bands
            .iter()
            .find(|band| band.y0 <= y && y < band.y1)
            .or(bands.last())
            .map_or_else(String::new, |band| band.id.clone())
    };
    let page = layout.page;
    let (mut kept_fields, mut carried_fields) = (Vec::new(), Vec::new());
    for mut field in layout.rule6_fields {
        if moved.contains(&field.cell_id) {
            field.insert_after_y += dy;
            field.band_id = within(&carried_bands, field.insert_after_y);
            carried_fields.push(field);
        } else {
            field.band_id = within(&kept_bands, field.insert_after_y);
            kept_fields.push(field);
        }
    }
    let part = |bands: Vec<Rule6LayoutBandData>, fields: Vec<Rule6FieldData>| {
        (!fields.is_empty()).then_some(Rule6PageLayoutData {
            page,
            bands,
            rule6_fields: fields,
        })
    };
    (
        part(kept_bands, kept_fields),
        part(carried_bands, carried_fields),
    )
}

fn renumber_rule6(papers: &mut [SheetPaperData]) {
    let mut sequence = 0u32;
    for page in papers.iter_mut().flat_map(|paper| paper.pages.iter_mut()) {
        sequence += 1;
        if let Some(layout) = &mut page.rule6_layout {
            layout.page = sequence;
        }
    }
}

/// `data` grown by the rows `fields` adds to its tables, or `None` when no
/// table has added rows.
pub(crate) fn grow_sheet(
    data: &SheetData,
    fields: &BTreeMap<String, String>,
) -> Option<GrownSheet> {
    let tables = tables(data, fields);
    if tables.is_empty() {
        return None;
    }
    let keys = keyed_ids(data);
    // A grown page fills down as far as the sheet's fullest page does.
    let limit = data
        .papers
        .iter()
        .flat_map(|paper| &paper.pages)
        .map(content_bottom)
        .fold(0.0, f64::max);
    let mut grown = data.clone();
    let mut headings = BTreeSet::new();
    let mut form_pages_before = 0;
    for paper_index in 0..grown.papers.len() {
        let mut page_index = 0;
        let mut source_pages = 0;
        while page_index < grown.papers[paper_index].pages.len() {
            let source = grown.papers[paper_index].pages[page_index].clone();
            source_pages += 1;
            let page_number = form_pages_before + source_pages;
            let found = slices(&source, &tables, &keys);
            if found.is_empty() {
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
                let grow = slice.pitch() * table.rows as f64;
                for below in &mut extents {
                    below.moved(|y| y + grow);
                }
                let heading = column_heading(&source, slice);
                let end = table_end(&source, slice, heading.0);
                extents.push(GrownTable {
                    heading,
                    first_row: heading.1,
                    row_lines: (0..=table.rows)
                        .map(|n| slice.bottom + slice.pitch() * n as f64)
                        .collect(),
                    end: end + grow,
                });
                let added: Vec<_> = renamed.drain(before..).collect();
                for (ids, n) in added {
                    let columns = &table.columns;
                    join_added_row(&mut grown, &ids, &|key| {
                        columns
                            .iter()
                            .find(|(anchor, _)| anchor == key)
                            .map(|(_, added)| added.key(n))
                    });
                }
                headings.insert(table.heading.clone());
            }
            // The page's band templates describe its rows as they were; only
            // the continuation of tables that did not grow reads them, from
            // the sheet before it grew.
            grown.papers[paper_index].pages[page_index].bands.clear();
            let page_count = grown.papers[paper_index].pages.len();
            let grow: f64 = found
                .iter()
                .map(|slice| slice.pitch() * tables[slice.table].rows as f64)
                .sum();
            let footer = footer_line(&source).map(|line| line + grow);
            paginate(
                &mut grown,
                paper_index,
                page_index,
                &source,
                limit,
                extents,
                footer,
                page_number,
            );
            page_index += grown.papers[paper_index].pages.len() - page_count + 1;
        }
        form_pages_before += source_pages;
    }
    renumber_rule6(&mut grown.papers);
    renumber_copies(&mut grown.papers);
    Some(GrownSheet {
        data: grown,
        headings,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn overflow_pages_take_letters_after_their_page() {
        assert_eq!(overflow_letters(0), "A");
        assert_eq!(overflow_letters(1), "B");
        assert_eq!(overflow_letters(25), "Z");
        assert_eq!(overflow_letters(26), "AA");
        assert_eq!(
            relabel("BIR Form 2550M - February 2007 (ENCS)   Page 2", "A").as_deref(),
            Some("BIR Form 2550M - February 2007 (ENCS)   Page 2-A")
        );
        assert_eq!(relabel("Page", "A"), None);
    }

    #[test]
    fn a_template_key_names_its_added_row() {
        let key = AddedKey::Template("frm1700:txtPg2I4_{n}PartVIEmployerName1");
        assert_eq!(
            key.row_of("frm1700:txtPg2I4_12PartVIEmployerName1"),
            Some(12)
        );
        assert_eq!(key.row_of("frm1700:txtPg2I4PartVIEmployerName1"), None);
        let stem = AddedKey::Stem {
            stem: "frm1800:txtSchedA".to_string(),
            last: 5,
        };
        assert_eq!(stem.key(2), "frm1800:txtSchedA7");
        assert_eq!(stem.row_of("frm1800:txtSchedA7"), Some(2));
        assert_eq!(stem.row_of("frm1800:txtSchedA5"), None);
    }
}
