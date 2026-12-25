//! A long text in every text box of every form: whole, once, legible, and
//! never on a sheet of its own.

use std::collections::{BTreeMap, BTreeSet};

use crate::{FilledCell, SheetData};

/// The text fields of each form that take ten letters or more, by the key
/// their box prints, with the most letters the field takes (0: no limit).
type TextFields = BTreeMap<String, BTreeMap<String, usize>>;

pub(crate) fn text_fields() -> TextFields {
    serde_json::from_str(include_str!("../tests/fixtures/text-fields.json")).expect("text fields")
}

/// Words of `letters` letters and spaces that no other field holds.
pub(crate) fn long_text(number: usize, letters: usize) -> String {
    const WORDS: &str = "MANUFACTURING AND WHOLESALE TRADING OF GENERAL MERCHANDISE INCLUDING \
                         MANAGEMENT SERVICES RENDERED FOR COMMERCIAL BUILDINGS ";
    let mut text: String = format!("T{number:03} ")
        .chars()
        .chain(WORDS.chars().cycle())
        .take(letters)
        .collect();
    if text.ends_with(' ') {
        text.pop();
        text.push('S');
    }
    text
}

/// The filled sheet, or what of the return does not print.
pub(crate) fn printed_sheet(
    data: &SheetData,
    fields: &BTreeMap<String, String>,
) -> Result<crate::FilledSheet, String> {
    crate::fill_sheet(data, fields).map_err(|error| match error {
        crate::SheetDataError::Validation(why) => why,
        error => format!("{error:?}"),
    })
}

fn compact(text: &str) -> String {
    text.chars().filter(|c| !c.is_whitespace()).collect()
}

fn printed(cell: &FilledCell) -> String {
    let mut runs: Vec<_> = cell.runs.iter().collect();
    runs.sort_by_key(|run| run.slot_index);
    runs.iter().map(|run| compact(&run.text.text)).collect()
}

/// The own boxes of each of `fields`: those of its joins, else those that
/// name it.
fn boxes_of<'a>(data: &'a SheetData, key: &str) -> Vec<&'a str> {
    let joined = data
        .writer_cells
        .joins
        .iter()
        .find(|join| join.writer_key == key);
    match joined {
        Some(join) => join.html_ids.iter().map(String::as_str).collect(),
        None => data
            .papers
            .iter()
            .flat_map(|paper| &paper.pages)
            .flat_map(|page| &page.cells)
            .filter(|cell| cell.writer_key == key)
            .map(|cell| cell.id.as_str())
            .collect(),
    }
}

#[test]
fn every_long_text_prints_whole_and_once_in_its_own_box() {
    const NO_LIMIT_LETTERS: usize = 120;
    const LONGEST_NAME_LETTERS: usize = 300;
    let text_fields = text_fields();
    let (mut faults, mut texts, mut forms) = (Vec::new(), 0, 0);
    for slug in crate::embedded_slugs() {
        let data = crate::embedded_sheet(slug).expect("embedded sheet");
        forms += 1;
        let limits = &text_fields[slug];
        let headers = crate::fill::later_header_cells(&data);
        let groups = crate::fill::line_group_cells(&data);
        // The lines after a text's first hold what the first leaves.
        let later: BTreeSet<&str> = groups
            .iter()
            .flat_map(|group| group.iter().skip(1).map(|line| line.1.as_str()))
            .collect();
        let fields: BTreeMap<String, String> = limits
            .iter()
            .filter(|(key, _)| !later.contains(key.as_str()))
            .enumerate()
            .map(|(number, (key, limit))| {
                // The tax profile takes a name or an address of any length.
                let low = key.to_ascii_lowercase();
                let letters = match *limit {
                    0 if low.contains("name") || low.contains("addr") => LONGEST_NAME_LETTERS,
                    0 => NO_LIMIT_LETTERS,
                    limit => limit,
                };
                (key.clone(), long_text(number + 1, letters))
            })
            .collect();
        let (_, output) = match crate::fill::lay_out(&data, &fields) {
            Ok(laid_out) => laid_out,
            Err(crate::SheetDataError::Validation(why)) => {
                faults.push(format!("{slug}: no layout: {why}"));
                continue;
            }
            Err(error) => panic!("{slug}: {error}"),
        };
        if !output.taller.is_empty() {
            faults.push(format!(
                "{slug}: rows still ask for height: {:?}",
                output.taller
            ));
        }
        let filled = crate::fill_sheet(&data, &fields).expect("filled sheet");
        let extra = filled.papers.iter().flat_map(|paper| &paper.strips).count();
        if extra > 0 {
            faults.push(format!("{slug}: {extra} strips on an additional sheet"));
        }
        let cells: Vec<&FilledCell> = filled
            .papers
            .iter()
            .flat_map(|paper| &paper.pages)
            .flat_map(|page| &page.cells)
            .collect();
        let floor = crate::fill::text_floor(&data);
        for (key, value) in &fields {
            texts += 1;
            let want = compact(value);
            // The boxes the text goes over: its lines, or its own box.
            let own: Vec<Vec<&str>> = groups
                .iter()
                .find(|group| group.first().is_some_and(|line| line.1 == *key))
                .map_or_else(
                    || {
                        boxes_of(&data, key)
                            .into_iter()
                            .map(|id| vec![id])
                            .collect()
                    },
                    |group| vec![group.iter().map(|line| line.0.as_str()).collect()],
                );
            if own.iter().all(Vec::is_empty) {
                faults.push(format!("{slug} {key}: no box"));
            }
            for ids in own {
                let mine: Vec<&FilledCell> = ids
                    .iter()
                    .filter_map(|id| cells.iter().find(|cell| cell.cell.id == *id).copied())
                    .collect();
                let got: String = mine.iter().map(|cell| printed(cell)).collect();
                let repeated = ids.iter().all(|id| headers.contains(id));
                if !got.eq_ignore_ascii_case(&want) && !(repeated && got.ends_with("...")) {
                    faults.push(format!("{slug} {ids:?} {key}: prints {got:?}"));
                }
                // A form set smaller than that prints at its own size.
                let own_size = mine
                    .iter()
                    .flat_map(|cell| &cell.cell.inputs)
                    .map(|input| input.style.size)
                    .fold(floor, f64::min);
                let least = mine
                    .iter()
                    .flat_map(|cell| &cell.runs)
                    .map(|run| run.text.size)
                    .fold(f64::INFINITY, f64::min);
                // A word that would not fit its box at that size may take less.
                let measure = |text: &str| crate::arimo_width_pt(text, own_size);
                let long_word = value.split(' ').map(measure).fold(0.0, f64::max);
                let narrowest = mine
                    .iter()
                    .map(|cell| {
                        let inset = cell.cell.inputs.first().map_or([0.0; 4], |i| i.inset);
                        cell.cell.w - inset[1] - inset[3]
                    })
                    .fold(f64::MAX, f64::min);
                let least_size = if long_word > narrowest - 10.0 {
                    crate::fill::word_floor(&data).min(own_size)
                } else {
                    own_size
                };
                if least < least_size - 0.05 {
                    faults.push(format!("{slug} {ids:?} {key}: at {least:.2} pt"));
                }
            }
        }
    }
    eprintln!("{texts} texts on {forms} forms");
    assert_eq!(forms, 44);
    assert!(texts > 600, "only {texts} texts");
    assert!(
        faults.is_empty(),
        "{} faults:\n{}",
        faults.len(),
        faults.join("\n")
    );
}

/// Texts of any length up to the most each field takes, some fields empty, on
/// every form: it prints, and each text is whole in its boxes.
#[test]
fn every_form_prints_with_texts_of_any_length() {
    const RETURNS: usize = 12;
    /// The most letters of a field that has no limit.
    const NO_LIMIT_LETTERS: usize = 120;
    // The same lengths in every run.
    let mut seed = 0x2545_f491_4f6c_dd1d_u64;
    let mut random = |below: usize| {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        (seed % below as u64) as usize
    };
    let text_fields = text_fields();
    let (mut faults, mut texts) = (Vec::new(), 0);
    for slug in crate::embedded_slugs() {
        let data = crate::embedded_sheet(slug).expect("embedded sheet");
        let headers = crate::fill::later_header_cells(&data);
        let groups = crate::fill::line_group_cells(&data);
        for number in 0..RETURNS {
            let mut fields = BTreeMap::new();
            for (at, (key, limit)) in text_fields[slug].iter().enumerate() {
                let most = if *limit == 0 {
                    NO_LIMIT_LETTERS
                } else {
                    *limit
                };
                let letters = if random(4) == 0 { 0 } else { random(most + 1) };
                fields.insert(key.clone(), long_text(at + 1, letters));
            }
            let filled = match printed_sheet(&data, &fields) {
                Ok(filled) => filled,
                Err(why) => {
                    faults.push(format!("{slug} return {number}: {why}"));
                    continue;
                }
            };
            let pages = filled.papers.iter().flat_map(|paper| &paper.pages);
            let cells: Vec<&FilledCell> = pages.flat_map(|page| &page.cells).collect();
            let print = |id: &str| {
                let cell = cells.iter().find(|cell| cell.cell.id == id);
                cell.map(|cell| printed(cell)).unwrap_or_default()
            };
            let mut check = |what: &str, want: String, ids: &[&str]| {
                texts += 1;
                let got: String = ids.iter().map(|id| print(id)).collect();
                let repeated = ids.iter().all(|id| headers.contains(*id));
                if !got.eq_ignore_ascii_case(&want) && !(repeated && got.ends_with("...")) {
                    faults.push(format!("{slug} return {number}, {what}: {got:?}"));
                }
            };
            let text = |key: &str| compact(fields.get(key).map_or("", String::as_str));
            for group in &groups {
                let ids: Vec<&str> = group.iter().map(|line| line.0.as_str()).collect();
                let want = group.iter().map(|line| text(&line.1)).collect();
                check(&group[0].1, want, &ids);
            }
            let in_lines = |key: &str| groups.iter().flatten().any(|line| line.1 == key);
            for key in fields.keys().filter(|key| !in_lines(key)) {
                for id in boxes_of(&data, key) {
                    check(key, text(key), &[id]);
                }
            }
        }
    }
    eprintln!("{texts} texts");
    assert!(
        faults.is_empty(),
        "{} faults:\n{}",
        faults.len(),
        faults.join("\n")
    );
}

/// A number is not parted over two lines, in any text box of any form: one in
/// brackets, one with a minus, and with one or three decimals.
#[test]
fn a_number_prints_on_one_line_in_every_box() {
    const NUMBERS: [&str; 4] = [
        "(1,234,567,890.50)",
        "-1,234,567,890.5",
        "1,234,567.891",
        "- 9876543210.12",
    ];
    /// No number prints smaller than this in a box that holds it at 6 pt.
    const NUMBER_LEAST_PT: f64 = 5.9;
    /// The boxes too narrow for a number: a tax type code, a tax declaration's
    /// number and class, and a unit of measure. None takes an amount.
    const TOO_NARROW: [&str; 8] = [
        "0605-1999 p1c18",
        "0619f-2018 p1c20",
        "1801-2018 p2c138",
        "1801-2018 p2c141",
        "1801-2018 p2c147",
        "1801-2018 p2c150",
        "2200p-2020 p2c378",
        "2200p-2020 p2c392",
    ];
    let text_fields = text_fields();
    let (mut faults, mut count, mut least) = (Vec::new(), 0, (f64::INFINITY, String::new()));
    let mut narrow = BTreeSet::new();
    for slug in crate::embedded_slugs() {
        let data = crate::embedded_sheet(slug).expect("embedded sheet");
        let boxes = narrow_boxes(&data, &text_fields[slug]);
        for turn in 0..NUMBERS.len() {
            let number = |at: usize| NUMBERS[(at + turn) % NUMBERS.len()];
            let fields: BTreeMap<String, String> = boxes
                .iter()
                .enumerate()
                .map(|(at, (key, _))| ((*key).clone(), number(at).to_owned()))
                .collect();
            let filled = crate::fill_sheet(&data, &fields).expect("filled sheet");
            let pages = filled.papers.iter().flat_map(|paper| &paper.pages);
            let cells: Vec<&FilledCell> = pages.flat_map(|page| &page.cells).collect();
            for (at, (key, id)) in boxes.iter().enumerate() {
                count += 1;
                let Some(cell) = cells.iter().find(|cell| cell.cell.id == *id) else {
                    faults.push(format!("{slug} {id} {key}: no box"));
                    continue;
                };
                let digits =
                    |text: &str| -> String { text.chars().filter(char::is_ascii_digit).collect() };
                let whole = digits(&printed(cell)).starts_with(&digits(number(at)));
                if !whole || cell.runs.iter().any(|run| run.text.text.contains('\n')) {
                    faults.push(format!("{slug} {id} {key}: prints {:?}", printed(cell)));
                }
                let width = crate::continuation::arimo_width_pt_weight(number(at), 6.0, 400);
                let holds = width <= cell.cell.w - 2.0 * crate::fill::side_space(cell.cell.w);
                for run in &cell.runs {
                    if !holds {
                        // A code box of a few letters: as large as it takes.
                        narrow.insert(format!("{slug} {id}"));
                    } else if run.text.size < least.0 {
                        least = (run.text.size, format!("{slug} {id} {key}"));
                    }
                }
            }
        }
    }
    eprintln!(
        "{count} numbers, the smallest at {:.2} pt in {}",
        least.0, least.1,
    );
    let narrow: Vec<&str> = narrow.iter().map(String::as_str).collect();
    assert_eq!(narrow, TOO_NARROW, "the boxes too narrow for a number");
    assert!(count > 1000, "only {count} numbers");
    assert!(
        least.0 >= NUMBER_LEAST_PT,
        "{} at {:.2} pt",
        least.1,
        least.0
    );
    assert!(faults.is_empty(), "{}", faults.join("\n"));
}

/// The sample of each form with a text of several lines in the narrowest text
/// box of each of its pages, one at a time, and the sheet it grows to.
fn samples_with_a_long_text(
    letters: usize,
    check: impl FnMut(&str, &SheetData, &BTreeMap<String, String>, &SheetData),
) {
    long_texts_on_pages(letters, |_| true, check);
}

/// [`samples_with_a_long_text`] on the pages `wanted` takes.
fn long_texts_on_pages(
    letters: usize,
    wanted: impl Fn(&crate::model::FormPageData) -> bool,
    mut check: impl FnMut(&str, &SheetData, &BTreeMap<String, String>, &SheetData),
) {
    let text_fields = text_fields();
    let mut done = BTreeSet::new();
    for sample in bir_sheet_test_fixtures::print_map_samples() {
        let slug = sample.slug;
        if !done.insert(slug) {
            continue;
        }
        let data = crate::embedded_sheet(slug).expect("embedded sheet");
        let mut pages = BTreeSet::new();
        for (key, id) in narrow_boxes(&data, &text_fields[slug]) {
            let mut own = data.papers.iter().flat_map(|paper| &paper.pages);
            let page = own.find(|page| page.cells.iter().any(|cell| cell.id == *id));
            if !page.is_some_and(&wanted) || !pages.insert(id.split('c').next()) {
                continue;
            }
            let mut fields = sample.fields.clone();
            fields.insert(key.clone(), long_text(1, letters));
            if let Some(grown) = crate::grow::grow_sheet(&data, &fields) {
                check(&format!("{slug} {key}"), &data, &fields, &grown.data);
            }
        }
    }
    assert_eq!(done.len(), 44);
}

/// A value that moves down under a long text, or on to a lettered page, prints
/// as it does on the form's own page: in the same parts, each at the same
/// place in its box. (2553 prints the centavos after a point of its own.)
#[test]
fn a_moved_value_prints_as_on_the_forms_own_page() {
    let (mut faults, mut moved) = (Vec::new(), 0);
    samples_with_a_long_text(3000, |name, data, fields, _| {
        let own: BTreeMap<String, String> = {
            let sample = bir_sheet_test_fixtures::print_map_samples()
                .into_iter()
                .find(|sample| sample.slug == data.slug);
            sample.expect("sample").fields
        };
        let was = crate::fill_sheet(data, &own).expect("filled sheet");
        let is = crate::fill_sheet(data, fields).expect("filled sheet");
        let cells = |filled: &crate::FilledSheet| -> BTreeMap<String, (usize, FilledCell)> {
            let pages = filled.papers.iter().flat_map(|paper| &paper.pages);
            pages
                .enumerate()
                .flat_map(|(at, page)| page.cells.iter().map(move |cell| (at, cell.clone())))
                .map(|(at, cell)| (cell.cell.id.clone(), (at, cell)))
                .collect()
        };
        let is = cells(&is);
        for (id, (page, before)) in cells(&was) {
            let Some((now, after)) = is.get(&id) else {
                faults.push(format!("{name}: {id} is gone"));
                continue;
            };
            if (*now, after.cell.y) == (page, before.cell.y) || before.runs.is_empty() {
                continue;
            }
            moved += 1;
            let parts = |cell: &FilledCell| -> Vec<(String, i64)> {
                let left = cell.cell.x;
                let part = |run: &crate::model::FilledTextRun| {
                    let text = &run.text;
                    let edge = match text.align {
                        crate::model::TextAlign::Right => text.x + text.w - left,
                        crate::model::TextAlign::Center => text.x + text.w / 2.0 - left,
                        _ => text.x - left,
                    } * 10.0;
                    (text.text.replace('\n', " "), edge.round() as i64)
                };
                cell.runs.iter().map(part).collect()
            };
            if after.cell.h == before.cell.h && parts(&before) != parts(after) {
                faults.push(format!(
                    "{name} {id}: {:?} for {:?}",
                    parts(after),
                    parts(&before)
                ));
            }
        }
    });
    eprintln!("{moved} moved values");
    assert!(moved > 2000, "only {moved} moved values");
    assert!(faults.is_empty(), "{}", faults.join("\n"));
}

/// The colour a point of a page has under its lines and letters.
fn shade_at(rules: &[crate::model::RuleData], x: f64, y: f64) -> Option<&str> {
    let covers = |rule: &&crate::model::RuleData| {
        let (y0, y1) = crate::grow::rule_extent(rule);
        let crate::model::RuleData::Rect(rect) = rule else {
            return false;
        };
        let (x0, x1) = crate::grow::rect_across(rect);
        !crate::grow::is_dark(&rect.fill) && x0 <= x && x <= x1 && y0 <= y && y <= y1
    };
    let top = rules.iter().rfind(covers)?;
    let crate::model::RuleData::Rect(rect) = top else {
        return None;
    };
    Some(rect.fill.as_str())
}

/// A box without a field that is one shade from top to bottom stays so where
/// its row gets taller: no white is left at its top or its foot.
#[test]
fn a_taller_row_keeps_its_shade_from_top_to_bottom() {
    let (mut faults, mut count) = (BTreeSet::new(), 0);
    let mut check = |name: &str, data: &SheetData, grown: &SheetData| {
        let pages = |sheet: &SheetData| -> Vec<crate::model::FormPageData> {
            let papers = sheet.papers.iter();
            papers.flat_map(|paper| paper.pages.clone()).collect()
        };
        let own = pages(data);
        for page in pages(grown) {
            for cell in page.cells.iter().filter(|cell| !cell.fillable()) {
                let before = own.iter().find_map(|page| {
                    let cell = page.cells.iter().find(|own| own.id == cell.id)?;
                    Some((page, cell))
                });
                let Some((own_page, before)) = before.filter(|(_, own)| cell.h > own.h + 1.0)
                else {
                    continue;
                };
                for across in [0.1, 0.5, 0.9] {
                    let shades = |page: &crate::model::FormPageData,
                                  cell: &crate::model::CellData| {
                        let x = cell.x + across * cell.w;
                        let steps = (0..=12).map(|step| {
                            let y = cell.y + 1.5 + (cell.h - 3.0) * f64::from(step) / 12.0;
                            shade_at(&page.rules, x, y).map(str::to_owned)
                        });
                        steps.collect::<BTreeSet<_>>()
                    };
                    let was = shades(own_page, before);
                    if was.len() != 1 || was.contains(&None) {
                        continue;
                    }
                    count += 1;
                    let is = shades(&page, cell);
                    if is != was {
                        faults.insert(format!("{name}: {} is {is:?} for {was:?}", cell.id));
                    }
                }
            }
        }
    };
    for letters in [200, 3000] {
        samples_with_a_long_text(letters, |name, data, _, grown| check(name, data, grown));
    }
    // A row whose shades are drawn in two pieces, on one page and over several.
    let data = crate::embedded_sheet("0619f-2018").expect("embedded sheet");
    for letters in [30, 100, 1200] {
        let code = long_text(1, letters);
        let fields = BTreeMap::from([("frm0619F:txtTaxTypeCode".to_owned(), code)]);
        let grown = crate::grow::grow_sheet(&data, &fields).expect("a taller row");
        check("0619f-2018 Item 5", &data, &grown.data);
    }
    eprintln!("{count} shades in taller rows");
    assert!(count > 100, "only {count} shades");
    let faults: Vec<String> = faults.into_iter().collect();
    assert!(faults.is_empty(), "{}", faults.join("\n"));
}

/// The lines across `page` and the upright ones that a lighter ground drawn
/// after them covers in part: from where to where, and how thick.
pub(crate) fn covered_lines(page: &crate::model::FormPageData) -> BTreeSet<String> {
    use crate::grow::{is_across, is_dark, rect_across, rule_extent};
    use crate::model::RuleData;
    let mut lines = BTreeSet::new();
    for (at, line) in page.rules.iter().enumerate() {
        let RuleData::Rect(rect) = line else {
            continue;
        };
        let ((x0, x1), (y0, y1)) = (rect_across(rect), rule_extent(line));
        let upright = is_dark(&rect.fill) && x1 - x0 <= crate::grow::LINE_MAX && y1 - y0 > 6.0;
        if !upright && !is_across(line, page.width) {
            continue;
        }
        // How much of its length and of its thickness a ground covers.
        let (length, thick) = if upright {
            (3.0, 0.4 * (x1 - x0))
        } else {
            (3.0, 0.4 * (y1 - y0))
        };
        let over = page.rules[at + 1..].iter().any(|rule| {
            let RuleData::Rect(other) = rule else {
                return false;
            };
            let ((a, b), (c, d)) = (rect_across(other), rule_extent(rule));
            !is_dark(&other.fill)
                && b.min(x1) - a.max(x0) > if upright { thick } else { length }
                && d.min(y1) - c.max(y0) > if upright { length } else { thick }
        });
        if over {
            lines.insert(if upright {
                format!("upright at {x0:.1}..{x1:.1}")
            } else {
                format!("{x0:.1}..{x1:.1} by {:.2}", y1 - y0)
            });
        }
    }
    lines
}

/// A page cut keeps a page whole to read: the line at the top of its frame is
/// not under the shade of the row it carries on, and an item's number stays
/// with the line it numbers.
#[test]
fn a_cut_covers_no_line_and_parts_no_number_from_its_line() {
    use crate::grow::{is_dark, rect_across, rule_extent, text_across, text_extent};
    use crate::model::{FormPageData, RuleData};
    /// The lines that start right of an item's number, at its foot: how far.
    fn numbered(page: &FormPageData) -> BTreeMap<String, (f64, f64)> {
        let mut found = BTreeMap::new();
        for text in &page.captions {
            let word = text.text.trim();
            if word.is_empty() || word.len() > 3 || !word.bytes().all(|b| b.is_ascii_digit()) {
                continue;
            }
            let (right, foot) = (text_across(text).1, text_extent(text).1);
            for rule in &page.rules {
                let RuleData::Rect(rect) = rule else {
                    continue;
                };
                let ((x0, x1), (y0, y1)) = (rect_across(rect), rule_extent(rule));
                // The writing line in a text's own box stays under the text.
                let in_a_box = page.cells.iter().any(|cell| {
                    cell.fillable()
                        && cell.x < x1
                        && cell.x + cell.w > x0
                        && cell.y < y0
                        && cell.y + cell.h > y0 - 1.0
                });
                let line = is_dark(&rect.fill) && y1 - y0 <= 2.0 && x1 - x0 > 40.0 && !in_a_box;
                if line && (0.0..15.0).contains(&(x0 - right)) && (y0 - foot).abs() < 4.0 {
                    found.insert(text.id.clone(), (x0 - right, y0 - foot));
                }
            }
        }
        found
    }
    /// The upright lines of a page: where each stands, and from where to where.
    fn uprights_of(page: &FormPageData) -> Vec<(f64, (f64, f64))> {
        let uprights = page
            .rules
            .iter()
            .filter(|rule| crate::grow::is_upright(rule));
        uprights
            .filter_map(|rule| match rule {
                RuleData::Rect(rect) => Some((rect_across(rect).0, rule_extent(rule))),
                _ => None,
            })
            .collect()
    }
    let (mut faults, mut pages, mut numbers) = (Vec::new(), 0, 0);
    for letters in [200, 1000, 3000] {
        samples_with_a_long_text(letters, |name, data, _, grown| {
            let own: Vec<_> = data.papers.iter().flat_map(|paper| &paper.pages).collect();
            let known: BTreeSet<String> = own.iter().flat_map(|page| covered_lines(page)).collect();
            let lines: BTreeMap<_, _> = own.iter().flat_map(|page| numbered(page)).collect();
            // The form's own short marks, a comb's or a stray one.
            let marks: Vec<_> = own.iter().flat_map(|page| uprights_of(page)).collect();
            for page in grown.papers.iter().flat_map(|paper| &paper.pages) {
                pages += 1;
                for line in covered_lines(page).difference(&known) {
                    faults.push(format!("{name} {letters}: the line {line} is covered"));
                }
                let lettered = page.cells.iter().any(|cell| cell.id.contains('@'));
                if lettered {
                    for (at, foot) in crate::grow::shades_past_a_line(&page.rules, page.width) {
                        let end = rule_extent(&page.rules[at]).1;
                        faults.push(format!(
                            "{name} {letters}: a shade ends {:.2} under the line at {foot:.1}",
                            end - foot
                        ));
                    }
                }
                let uprights = uprights_of(page);
                let foot = uprights.iter().map(|line| line.1.1).fold(0.0, f64::max);
                let tips = uprights
                    .iter()
                    .filter(|(x, (y0, y1))| {
                        *y1 > foot - 2.5
                            && y1 - y0 > 0.05
                            && y1 - y0 < crate::grow::BOX_TIP + 1.9
                            && !marks.iter().any(|(at, (a, b))| {
                                (at - x).abs() < 0.05 && (b - a - (y1 - y0)).abs() < 0.05
                            })
                    })
                    .count();
                if tips > 0 {
                    faults.push(format!(
                        "{name} {letters}: {tips} tips of boxes at the foot"
                    ));
                }
                if crate::grow_tests::starts_with_a_total(page) {
                    faults.push(format!("{name} {letters}: a page starts with a total"));
                }
                let is = numbered(page);
                for text in &page.captions {
                    if lines.contains_key(&text.id) {
                        numbers += 1;
                        if !is.contains_key(&text.id) {
                            faults.push(format!("{name} {letters}: {:?} lost its line", text.text));
                        }
                    }
                }
            }
        });
    }
    eprintln!("{pages} pages, {numbers} numbers with a line");
    assert!(
        pages > 300 && numbers > 10,
        "{pages} pages, {numbers} numbers"
    );
    assert!(faults.is_empty(), "{}", faults.join("\n"));
}

/// Wherever a page is cut, the declaration and the signatures under it stay on
/// one page, and so does each item's number with the line it numbers.
#[test]
fn a_cut_keeps_the_declaration_with_its_signatures() {
    use crate::grow::{ink_extent, is_dark, rect_across, rule_extent};
    use crate::model::{FormPageData, RuleData};
    let has = |text: &str, words: &str| text.to_ascii_lowercase().contains(words);
    // Not the receiving officer's own, in the stamp's box.
    let signs = |text: &str| has(text, "signator") || has(text, "signature") && !has(text, "ro's");
    // The captions of the signatures under the declaration, and how many
    // lines to write on stand among them.
    let signed = |page: &FormPageData| {
        let declares = |text: &&crate::model::TextData| has(&text.text, "penalties of perjury");
        let top = ink_extent(page.captions.iter().find(declares)?).0;
        let near = |y: f64| (0.0..110.0).contains(&(y - top));
        let names: Vec<_> = page
            .captions
            .iter()
            .filter(|text| signs(&text.text) && near(ink_extent(text).0))
            .collect();
        let end = names
            .iter()
            .map(|text| ink_extent(text).1)
            .fold(top, f64::max);
        let lines = page.rules.iter().filter(|rule| {
            let RuleData::Rect(rect) = rule else {
                return false;
            };
            let ((x0, x1), (y0, y1)) = (rect_across(rect), rule_extent(rule));
            is_dark(&rect.fill)
                && y1 - y0 <= 2.0
                && (40.0..page.width / 2.0).contains(&(x1 - x0))
                && (top..end).contains(&y0)
        });
        let ids: BTreeSet<String> = names.iter().map(|text| text.id.clone()).collect();
        Some((ids, lines.count()))
    };
    let (mut faults, mut forms, mut moved) = (Vec::new(), BTreeSet::new(), 0);
    for letters in (300..=3000).step_by(300) {
        long_texts_on_pages(
            letters,
            |page| signed(page).is_some(),
            |name, data, _, grown| {
                let own = data.papers.iter().flat_map(|paper| &paper.pages);
                let own: Vec<_> = own
                    .enumerate()
                    .filter_map(|(at, page)| Some((at, signed(page)?)))
                    .collect();
                let pages: Vec<_> = grown.papers.iter().flat_map(|paper| &paper.pages).collect();
                let is: Vec<_> = pages.iter().filter_map(|page| signed(page)).collect();
                let was: Vec<_> = own.iter().map(|(_, signed)| signed.clone()).collect();
                if is != was {
                    faults.push(format!("{name} {letters}: {is:?} for {was:?}"));
                }
                moved += usize::from(own.iter().any(|(at, _)| signed(pages[*at]).is_none()));
                forms.insert(data.slug.clone());
            },
        );
    }
    eprintln!(
        "a declaration on {} forms, {moved} times on a lettered page",
        forms.len()
    );
    assert!(forms.len() > 30 && moved > 30, "{forms:?} {moved}");
    assert!(faults.is_empty(), "{}", faults.join("\n"));
}

/// The boxes whose text may end in "...": each repeats, in the header of a
/// later page, the TIN or the name that page 1 prints whole. On every sample
/// its value is among what page 1 prints, and every such box has a value in
/// one sample at least.
#[test]
fn a_later_header_holds_only_what_page_one_prints_whole() {
    let mut open: BTreeMap<&str, BTreeSet<String>> = BTreeMap::new();
    for slug in crate::embedded_slugs() {
        let data = crate::embedded_sheet(slug).expect("embedded sheet");
        let headers = crate::fill::later_header_cells(&data);
        let boxes = data.papers.iter().flat_map(|paper| &paper.pages);
        let boxes = boxes.flat_map(|page| &page.cells);
        // A row of letter boxes without a key holds two boxes that have one.
        let keyed = crate::grow::keyed_ids(&data);
        let boxes = boxes.filter(|cell| {
            headers.contains(cell.id.as_str())
                && cell.fillable()
                && (!cell.writer_key.is_empty() || keyed.contains_key(&cell.id))
        });
        open.insert(slug, boxes.map(|cell| cell.id.clone()).collect());
    }
    let count: usize = open.values().map(BTreeSet::len).sum();
    let mut faults = Vec::new();
    for sample in bir_sheet_test_fixtures::print_map_samples() {
        let data = crate::embedded_sheet(sample.slug).expect("embedded sheet");
        let headers = crate::fill::later_header_cells(&data);
        let filled = crate::fill_sheet(&data, &sample.fields).expect("filled sheet");
        let pages: Vec<_> = filled
            .papers
            .iter()
            .flat_map(|paper| &paper.pages)
            .collect();
        let first = pages[0].cells.iter().map(printed).collect::<String>();
        let first = first.to_ascii_uppercase();
        for cell in pages.iter().skip(1).flat_map(|page| &page.cells) {
            let id = cell.cell.id.as_str();
            let text = printed(cell).to_ascii_uppercase();
            if !headers.contains(id) || text.is_empty() {
                continue;
            }
            // A TIN and a name in one box stand in two on page 1, which may
            // print the branch in three digits. A return with part of a TIN
            // is not filed.
            let name = text.trim_start_matches(|ch: char| ch.is_ascii_digit() || ch == '-');
            let tin = &text[..text.len() - name.len()];
            let digits: String = tin.chars().filter(char::is_ascii_digit).collect();
            let name = name.trim_end_matches("...");
            let of_page_one: String = first.chars().filter(|ch| *ch != '-').collect();
            let nine = &digits[..digits.len().min(9)];
            let partial = (1..9).contains(&digits.len());
            if !(first.contains(name) && (partial || of_page_one.contains(nine))) {
                faults.push(format!("{} {id}: {text:?}", sample.sample));
            }
            if let Some(open) = open.get_mut(sample.slug) {
                open.remove(id);
            }
        }
    }
    open.retain(|_, ids| !ids.is_empty());
    eprintln!("{count} boxes in the headers of later pages");
    assert!(count > 60, "only {count} boxes");
    assert!(open.is_empty(), "no sample fills {open:?}");
    assert!(faults.is_empty(), "{}", faults.join("\n"));
}

/// The text boxes of a form that no other line follows, but those of a later
/// page's header, with the key they print: the narrowest first.
pub(crate) fn narrow_boxes<'a>(
    data: &'a SheetData,
    fields: &'a BTreeMap<String, usize>,
) -> Vec<(&'a String, &'a str)> {
    let headers = crate::fill::later_header_cells(data);
    let groups = crate::fill::line_group_cells(data);
    let mut boxes: Vec<(f64, &String, &str)> = fields
        .keys()
        .filter(|key| {
            !groups
                .iter()
                .any(|group| group.iter().any(|line| line.1 == **key))
        })
        .filter_map(|key| {
            let [id] = boxes_of(data, key)[..] else {
                return None;
            };
            let cell = data
                .papers
                .iter()
                .flat_map(|paper| &paper.pages)
                .flat_map(|page| &page.cells)
                .find(|cell| cell.id == id)?;
            (!headers.contains(id)).then_some((cell.w, key, id))
        })
        .collect();
    boxes.sort_by(|a, b| a.0.total_cmp(&b.0));
    boxes.into_iter().map(|(_, key, id)| (key, id)).collect()
}

/// On all 44 forms, with a text of several pages in a box that takes any
/// length and with a long text in every box: each page a lettered page follows closes its frame, and no
/// lettered page draws a line along another where the form's own page has
/// none.
#[test]
fn long_texts_leave_every_frame_closed_and_no_line_beside_another() {
    let text_fields = text_fields();
    let (mut faults, mut pages, mut forms) = (Vec::new(), 0, BTreeSet::new());
    for slug in crate::embedded_slugs() {
        let data = crate::embedded_sheet(slug).expect("embedded sheet");
        let own: BTreeSet<(i64, i64)> = data
            .papers
            .iter()
            .flat_map(|paper| &paper.pages)
            .flat_map(|page| crate::grow_tests::lines_along_page_lines(&page.rules, page.width))
            .collect();
        let own_pages: usize = data.papers.iter().map(|paper| paper.pages.len()).sum();
        // A page holds 35 lines of a text or more, each of a letter for every
        // 9 pt of the box, and words leave a third of the lines empty.
        let pages_of = |letters: usize, width: f64| {
            let lines = letters as f64 * 1.5 / ((width - 4.0) / 9.0).max(1.0);
            (lines / 35.0).ceil() as usize + 1
        };
        let every_box: BTreeMap<String, String> = text_fields[slug]
            .iter()
            .enumerate()
            .map(|(number, (key, limit))| {
                let letters = if *limit == 0 { 300 } else { *limit };
                (key.clone(), long_text(number, letters))
            })
            .collect();
        // The width of a box, unless it stands in the header its page repeats.
        let width_of = |id: &str| {
            data.papers
                .iter()
                .flat_map(|paper| &paper.pages)
                .find_map(|page| {
                    let cell = page.cells.iter().find(|cell| cell.id == id)?;
                    let header = crate::grow::page_header_bottom(page, page.height);
                    (cell.y >= header - 1.0).then_some(cell.w)
                })
        };
        // Each text makes a row taller by a page of its own at most.
        let every_page = text_fields[slug].len().min(12);
        let cases = narrow_boxes(&data, &text_fields[slug])
            .into_iter()
            .filter(|(key, _)| text_fields[slug][*key] == 0)
            .find_map(|(key, id)| {
                let fields = BTreeMap::from([(key.clone(), long_text(1, 9000))]);
                Some((fields, pages_of(9000, width_of(id)?)))
            })
            .into_iter()
            .chain([(every_box, every_page)]);
        for (case, (fields, more)) in cases.enumerate() {
            let filled = crate::fill_sheet(&data, &fields).expect("fill");
            let count: usize = filled.papers.iter().map(|paper| paper.pages.len()).sum();
            println!("{slug} case {case}: {count} pages of {own_pages}, {more} more at most");
            if count > own_pages + more {
                faults.push(format!(
                    "{slug} case {case}: {count} pages, over {own_pages} and {more}"
                ));
            }
            for paper in &filled.papers {
                for (index, page) in paper.pages.iter().enumerate() {
                    let lettered = |page: &crate::FilledPage| {
                        page.captions
                            .iter()
                            .any(|text| crate::grow_tests::overflow_page_label(&text.text))
                    };
                    let name = format!("{slug} case {case} page {}", index + 1);
                    if paper.pages.get(index + 1).is_some_and(lettered) {
                        for side in crate::grow_tests::open_sides(&page.rules) {
                            faults.push(format!("{name}: {side}"));
                        }
                    }
                    if lettered(page) {
                        pages += 1;
                        forms.insert(slug);
                        let along =
                            crate::grow_tests::lines_along_page_lines(&page.rules, page.width);
                        for line in along.difference(&own) {
                            faults.push(format!("{name}: line {line:?} along another"));
                        }
                    }
                }
            }
        }
    }
    println!("{pages} lettered pages on {} forms", forms.len());
    assert!(forms.len() >= 40, "only {} forms", forms.len());
    assert!(
        faults.is_empty(),
        "{} faults:\n{}",
        faults.len(),
        faults.join("\n")
    );
}

/// Where one text of a table's column prints a little smaller to stay on one
/// line, the other texts of the column print at its size.
#[test]
fn a_column_with_a_slightly_smaller_text_prints_at_one_size() {
    let text_fields = text_fields();
    let (mut faults, mut smaller) = (Vec::new(), 0);
    for slug in crate::embedded_slugs() {
        let data = crate::embedded_sheet(slug).expect("embedded sheet");
        let columns = crate::fill::plain_value_columns(&data);
        let mut keys: BTreeMap<usize, Vec<(&String, &crate::CellData)>> = BTreeMap::new();
        for (key, limit) in &text_fields[slug] {
            let [id] = boxes_of(&data, key)[..] else {
                continue;
            };
            let cell = data
                .papers
                .iter()
                .flat_map(|paper| &paper.pages)
                .flat_map(|page| &page.cells)
                .find(|cell| cell.id == id);
            if let (Some(column), Some(cell)) = (columns.get(id), cell)
                && (*limit == 0 || *limit >= 30)
            {
                keys.entry(*column).or_default().push((key, cell));
            }
        }
        let mut fields = BTreeMap::new();
        for boxes in keys.values() {
            for (row, (key, cell)) in boxes.iter().enumerate() {
                // A word of the widest letters that 7.5 pt or so holds.
                let letters = ((cell.w - 4.0) / 7.5 / 0.944).floor().clamp(2.0, 30.0) as usize;
                let text = if row == 0 {
                    "W".repeat(letters)
                } else {
                    "AB".to_string()
                };
                fields.insert((*key).clone(), text);
            }
        }
        let (sheet, output) = crate::fill::lay_out(&data, &fields).expect("lay out");
        drop(sheet);
        let filled = crate::fill_sheet(&data, &fields).expect("fill");
        let size_of = |id: &str| {
            filled
                .papers
                .iter()
                .flat_map(|paper| &paper.pages)
                .flat_map(|page| &page.cells)
                .find(|cell| cell.cell.id == id)
                .and_then(|cell| match cell.runs.as_slice() {
                    [run] => Some(run.text.size),
                    _ => None,
                })
        };
        for boxes in keys.values() {
            let (_, first) = boxes[0];
            if !output.smaller.contains(&first.id) {
                continue;
            }
            smaller += 1;
            let Some(size) = size_of(&first.id) else {
                faults.push(format!("{slug} {}: not printed", first.id));
                continue;
            };
            for (_, cell) in &boxes[1..] {
                if let Some(other) = size_of(&cell.id)
                    && (other - size).abs() > 0.05
                {
                    faults.push(format!(
                        "{slug} {}: {other:.2} pt under {size:.2} pt",
                        cell.id
                    ));
                }
            }
        }
    }
    println!("{smaller} columns with a smaller text");
    assert!(smaller >= 15, "only {smaller} columns");
    assert!(
        faults.is_empty(),
        "{} faults:\n{}",
        faults.len(),
        faults.join("\n")
    );
}

/// A text longer than a page goes on in its column on the lettered pages
/// after it: every letter is on the paper, in order, each part within its box
/// and its page.
#[test]
fn a_text_longer_than_a_page_goes_on_in_its_column() {
    const LETTERS: usize = 9000;
    let text_fields = text_fields();
    let (mut faults, mut parted, mut forms) = (Vec::new(), 0, BTreeSet::new());
    for slug in crate::embedded_slugs() {
        let data = crate::embedded_sheet(slug).expect("embedded sheet");
        let boxes = narrow_boxes(&data, &text_fields[slug]);
        for (key, id) in boxes.into_iter().take(2) {
            let value = long_text(1, LETTERS);
            let fields = BTreeMap::from([(key.clone(), value.clone())]);
            let (_, output) = match crate::fill::lay_out(&data, &fields) {
                Ok(laid_out) => laid_out,
                Err(error) => {
                    faults.push(format!("{slug} {key}: {error}"));
                    continue;
                }
            };
            if !output.taller.is_empty() {
                faults.push(format!("{slug} {key}: asks for {:?}", output.taller));
            }
            let filled = crate::fill_sheet(&data, &fields).expect("filled sheet");
            let pages = filled.papers.iter().map(|paper| paper.pages.len());
            let own_pages = data.papers.iter().map(|paper| paper.pages.len());
            let labels = crate::overflow_page_labels(slug, &fields).expect("labels");
            let extra = pages.sum::<usize>() - own_pages.sum::<usize>();
            if labels.len() != extra {
                faults.push(format!("{slug} {key}: {labels:?} for {extra} extra pages"));
            }
            let mut got = String::new();
            let mut parts = 0;
            for page in filled.papers.iter().flat_map(|paper| &paper.pages) {
                let own = |cell: &&FilledCell| {
                    cell.cell.id == id || cell.cell.id.starts_with(&format!("{id}~"))
                };
                for cell in page.cells.iter().filter(own) {
                    parts += 1;
                    got += &printed(cell);
                    // The page's header or the table's repeated heading ends
                    // with a line over the part that goes on.
                    let over = page.rules.iter().any(|rule| {
                        let (_, foot) = crate::grow::rule_extent(rule);
                        crate::grow::is_across(rule, page.width) && (foot - cell.cell.y).abs() < 4.0
                    });
                    if parts > 1 && !over {
                        faults.push(format!(
                            "{slug} {key}: no line over {} at {:.1}",
                            cell.cell.id, cell.cell.y
                        ));
                    }
                    let bottom = cell.cell.y + cell.cell.h;
                    if bottom > page.height {
                        faults.push(format!("{slug} {key}: {} ends at {bottom}", cell.cell.id));
                    }
                    for run in &cell.runs {
                        let text = &run.text;
                        let lines = text.text.split('\n').count() as f64;
                        if lines * text.line_height > cell.cell.h + 0.05 {
                            faults.push(format!(
                                "{slug} {key}: {lines} lines in {} of {:.1} pt",
                                cell.cell.id, cell.cell.h
                            ));
                        }
                    }
                }
            }
            if !got.eq_ignore_ascii_case(&compact(&value)) {
                faults.push(format!(
                    "{slug} {key}: {} of {} letters in {parts} parts",
                    got.len(),
                    compact(&value).len()
                ));
            }
            if parts > 1 {
                parted += 1;
                forms.insert(slug);
            }
        }
    }
    eprintln!("{parted} texts over several pages on {} forms", forms.len());
    assert!(
        faults.is_empty(),
        "{} faults:\n{}",
        faults.len(),
        faults.join("\n")
    );
    assert!(forms.len() >= 40, "only {} forms", forms.len());
}

/// The names of page 1 whose box is one short line: a company name longer
/// than the line prints whole, at a readable size.
#[test]
fn a_long_company_name_prints_whole_on_page_one() {
    const NAME: &str = "SAMPLE HOLDINGS AND DEVELOPMENT CORPORATION OF THE PHILIPPINES AND ITS \
                        AFFILIATED TRADING COMPANY INC.";
    for (slug, key, letters) in [
        ("1606-2018", "frm1606:txtBuyerName", 60),
        ("1606-2018", "frm1606:txtSellerName", 60),
        ("1706-2018", "frm1706:txtBuyerName", 60),
        ("1706-2018", "frm1706:txtSellerName", 60),
        ("1701ms-2024", "frm1701MS:txtTaxpayerNo8a", 100),
        ("1701ms-2024", "derived:sp_name", 100),
        ("2550m-2007", "frm2550m:txtTaxPayerName", 100),
    ] {
        let data = crate::embedded_sheet(slug).expect("embedded sheet");
        let name: String = NAME.chars().take(letters).collect();
        assert_eq!(name.len(), letters, "{slug} {key}");
        let fields = BTreeMap::from([(key.to_string(), name.clone())]);
        let filled = crate::fill_sheet(&data, &fields).expect("fill");
        let ids = boxes_of(&data, key);
        let boxes: Vec<&FilledCell> = filled.papers[0].pages[0]
            .cells
            .iter()
            .filter(|cell| ids.contains(&cell.cell.id.as_str()))
            .collect();
        let print: String = boxes.iter().copied().map(printed).collect();
        assert_eq!(print, compact(&name), "{slug} {key} in {ids:?}");
        for run in boxes.iter().flat_map(|cell| &cell.runs) {
            assert!(
                run.text.size >= crate::fill::text_floor(&data) - 0.05,
                "{slug} {key} at {:.2} pt",
                run.text.size
            );
        }
    }
}

/// Every sample of every form, once as filed and once with a long text in
/// every text box: each text keeps its clear space from the lines on both
/// sides of its box, and nothing prints nearer than 24 pt to the foot of the
/// paper, but where BIR's own page does.
#[test]
fn texts_keep_clear_of_their_side_lines_and_pages_of_the_papers_foot() {
    let text_fields = text_fields();
    let mut cases: Vec<(String, &'static str, BTreeMap<String, String>)> =
        bir_sheet_test_fixtures::print_map_samples()
            .into_iter()
            .map(|sample| (sample.sample.clone(), sample.slug, sample.fields))
            .collect();
    for slug in crate::embedded_slugs() {
        let fields = text_fields[slug]
            .iter()
            .enumerate()
            .map(|(number, (key, limit))| {
                let letters = if *limit == 0 { 120 } else { *limit };
                (key.clone(), long_text(number, letters))
            })
            .collect();
        cases.push((format!("{slug} long"), slug, fields));
    }
    let (mut faults, mut texts, mut pages) = (Vec::new(), 0, 0);
    for (name, slug, fields) in cases {
        let data = crate::embedded_sheet(slug).expect("embedded sheet");
        let foot = |height: f64, page: &crate::FormPageData| {
            height - crate::grow::content_bottom(page) * page.transform[3] - page.transform[5]
        };
        let own = data
            .papers
            .iter()
            .flat_map(|paper| paper.pages.iter().map(move |page| (paper.height, page)))
            .map(|(height, page)| foot(height, page))
            .fold(crate::grow::PAPER_FOOT_PT, f64::min);
        let filled = crate::fill_sheet(&data, &fields).expect("fill");
        for (index, (height, page)) in filled
            .papers
            .iter()
            .flat_map(|paper| paper.pages.iter().map(move |page| (paper.height, page)))
            .enumerate()
        {
            pages += 1;
            let as_data = crate::FormPageData {
                width: page.width,
                height: page.height,
                transform: page.transform,
                rules: page.rules.clone(),
                captions: page.captions.clone(),
                cells: page.cells.iter().map(|cell| cell.cell.clone()).collect(),
                bands: Vec::new(),
                rule6_layout: None,
            };
            let under = foot(height, &as_data);
            if under < own - 0.05 {
                faults.push(format!("{name} p{}: {under:.2} pt of foot", index + 1));
            }
            for cell in &page.cells {
                let [run] = cell.runs.as_slice() else {
                    continue;
                };
                let text = &run.text;
                if run.slot_index.is_some()
                    || !cell.cell.comb_slots.is_empty()
                    || cell.cell.inputs.len() != 1
                    || text.align != crate::TextAlign::Left
                    || text.text.trim().is_empty()
                {
                    continue;
                }
                texts += 1;
                let measure = crate::metrics::TextMeasure {
                    face: crate::metrics::Face::of_name(&text.face),
                    word_spacing_pt: text.word_spacing,
                    letter_spacing_pt: text.letter_spacing,
                };
                let widest = text
                    .text
                    .lines()
                    .map(|line| measure.width(line, text.size))
                    .fold(0.0, f64::max);
                let left = text.x - cell.cell.x;
                let right = cell.cell.x + cell.cell.w - text.x - widest;
                let least = crate::fill::side_space(cell.cell.w) - 0.1;
                if left < least || right < least {
                    faults.push(format!(
                        "{name} {}: {left:.2} and {right:.2} pt beside {:?} at {:.2} pt",
                        cell.cell.id, text.text, text.size
                    ));
                }
            }
        }
    }
    println!("{texts} texts on {pages} pages");
    assert!(
        faults.is_empty(),
        "{} faults:\n{}",
        faults.len(),
        faults
            .iter()
            .take(80)
            .cloned()
            .collect::<Vec<_>>()
            .join("\n")
    );
}
