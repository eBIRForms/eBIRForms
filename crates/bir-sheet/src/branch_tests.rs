//! The branch beside every TIN prints from the return, never from the zeros
//! BIR prints in the boxes of a blank form.

use std::collections::{BTreeMap, BTreeSet};

use crate::fill::BRANCH_KEYS;
use crate::model::{CellData, FilledCell, FilledPage, FilledSheet, TextData};

/// The zeros BIR prints on `page`, by where each caption starts.
fn printed_zeros(page: &FilledPage) -> Vec<(f64, f64)> {
    page.captions
        .iter()
        .filter(|caption| {
            let text = caption.text.trim();
            !text.is_empty() && text.chars().all(|c| c == '0' || c == ' ')
        })
        .map(|caption| {
            (
                caption.x + caption.transform[4],
                caption.anchor_y + caption.transform[5],
            )
        })
        .collect()
}

/// Every comb of the sheet with branch boxes that have no input: its cell,
/// the digits it prints and whether BIR's zeros stand in those boxes.
fn branch_combs(filled: &FilledSheet) -> Vec<(String, Vec<TextData>, bool)> {
    let mut combs = Vec::new();
    for page in filled.papers.iter().flat_map(|paper| &paper.pages) {
        let zeros = printed_zeros(page);
        for cell in &page.cells {
            let slots: Vec<_> = cell
                .cell
                .comb_slots
                .iter()
                .filter(|slot| slot.input.is_none())
                .collect();
            let header = cell.cell.comb_slots.len() == 14 && slots.len() == 5;
            let beside_a_tin = cell.cell.comb_slots.len() == 5
                && slots.len() == 5
                && page.cells.iter().any(|tin| {
                    BRANCH_KEYS
                        .iter()
                        .any(|(key, _)| *key == tin.cell.writer_key)
                        && (tin.cell.y - cell.cell.y).abs() <= 3.0
                        && (0.0..90.0).contains(&(cell.cell.x - tin.cell.x))
                });
            if !(header || beside_a_tin) {
                continue;
            }
            let (left, top) = (slots[0].x, slots[0].y);
            let (right, bottom) = (slots[4].x + slots[4].w, top + slots[4].h);
            let bir_prints = zeros
                .iter()
                .any(|(x, y)| (left - 1.0..right).contains(x) && (top..=bottom).contains(y));
            let digits = cell
                .runs
                .iter()
                .filter(|run| slots.iter().any(|slot| run.slot_index == Some(slot.index)))
                .map(|run| run.text.clone())
                .collect();
            combs.push((cell.cell.id.clone(), digits, bir_prints));
        }
    }
    combs
}

/// Nine different digits: a missing, doubled or swapped one shows.
const TIN: &str = "284613597";

/// `branch` behind every TIN of the form, and the TIN's own digits.
fn fields(slug: &str, branch: &str) -> BTreeMap<String, String> {
    let sheet = crate::embedded_sheet(slug).unwrap();
    let mut fields = BTreeMap::new();
    for cell in sheet
        .papers
        .iter()
        .flat_map(|paper| &paper.pages)
        .flat_map(|page| &page.cells)
    {
        let key = &cell.writer_key;
        if key.starts_with("derived:tin_digits") {
            fields.insert(key.clone(), format!("{TIN}{branch}"));
        }
        if let Some((tin3, branch_key)) = BRANCH_KEYS.iter().find(|(tin3, _)| tin3 == key) {
            fields.insert((*tin3).to_string(), TIN[6..].to_string());
            fields.insert((*branch_key).to_string(), branch.to_string());
        }
    }
    fields
}

#[test]
fn the_branch_prints_from_the_return_in_the_type_of_the_tin_on_every_form() {
    let mut forms = BTreeSet::new();
    let mut keys: BTreeSet<&str> = BTreeSet::new();
    for slug in crate::embedded_slugs() {
        let blank = crate::fill_sheet(&crate::embedded_sheet(slug).unwrap(), &BTreeMap::new());
        let blank = branch_combs(&blank.unwrap());
        for (id, digits, bir_prints) in &blank {
            assert!(
                digits.is_empty() && *bir_prints,
                "{slug} {id}: a blank form keeps BIR's zeros"
            );
        }
        for branch in ["00012", "00000"] {
            let fields = fields(slug, branch);
            let filled = crate::fill_sheet(&crate::embedded_sheet(slug).unwrap(), &fields).unwrap();
            let combs = branch_combs(&filled);
            assert_eq!(combs.len(), blank.len(), "{slug}");
            for (id, digits, bir_prints) in combs {
                forms.insert(slug);
                let text: String = digits.iter().map(|digit| digit.text.as_str()).collect();
                assert_eq!(text, branch, "{slug} {id}");
                assert!(!bir_prints, "{slug} {id}: BIR's zeros behind the branch");
                let page = filled
                    .papers
                    .iter()
                    .flat_map(|paper| &paper.pages)
                    .find(|page| page.cells.iter().any(|cell| cell.cell.id == id))
                    .unwrap();
                let own = page.cells.iter().find(|cell| cell.cell.id == id).unwrap();
                let tin = page
                    .cells
                    .iter()
                    .filter(|cell| {
                        (cell.cell.y - own.cell.y).abs() <= 3.0 && cell.cell.x <= own.cell.x
                    })
                    .flat_map(|cell| &cell.runs)
                    .find(|run| run.text.text == TIN[8..])
                    .unwrap_or_else(|| panic!("{slug} {id}: the TIN prints beside it"));
                for digit in &digits {
                    assert_eq!(
                        (&digit.face, digit.size, digit.weight, &digit.colour),
                        (
                            &tin.text.face,
                            tin.text.size,
                            tin.text.weight,
                            &tin.text.colour
                        ),
                        "{slug} {id}"
                    );
                    assert!(
                        (digit.anchor_y + digit.transform[5]
                            - tin.text.anchor_y
                            - tin.text.transform[5])
                            .abs()
                            < 0.1,
                        "{slug} {id}: the branch stands on the TIN's line"
                    );
                }
            }
            keys.extend(
                BRANCH_KEYS
                    .iter()
                    .map(|(tin3, _)| *tin3)
                    .filter(|tin3| fields.contains_key(*tin3)),
            );
        }
    }
    assert_eq!(forms.len(), 11, "{forms:?}");
    assert_eq!(keys.len(), BRANCH_KEYS.len(), "a key no form prints");
}

/// Where `cells`, the boxes of one TIN, do not print `whole` with one digit in
/// each box. A box is the one the middle of its digit stands in, counted from
/// the left; a slot the form draws its dash in is not one.
fn faults_in_boxes(name: &str, cells: &[&FilledCell], whole: &str) -> Vec<String> {
    let mut faults = Vec::new();
    let mut boxes: Vec<(f64, f64)> = cells
        .iter()
        .flat_map(|cell| {
            let slots = &cell.cell.comb_slots;
            let no_input = slots.iter().filter(|slot| slot.input.is_none()).count();
            let dash = move |input: bool| !input && no_input == 1;
            slots
                .iter()
                .filter(move |slot| !dash(slot.input.is_some()))
                .map(|slot| (slot.x, slot.x + slot.w))
        })
        .collect();
    boxes.sort_by(|a, b| a.0.total_cmp(&b.0));
    if boxes.len() < whole.len() {
        faults.push(format!("{name}: {} boxes", boxes.len()));
    }
    let mut found: Vec<String> = vec![String::new(); boxes.len()];
    let runs = cells.iter().flat_map(|cell| &cell.runs);
    for run in runs.filter(|run| !run.text.text.trim().is_empty()) {
        let middle = run.text.x + run.text.w / 2.0;
        match boxes
            .iter()
            .position(|(x0, x1)| (*x0..*x1).contains(&middle))
        {
            Some(place) => found[place] += run.text.text.trim(),
            None => faults.push(format!("{name}: {:?} in no box", run.text.text)),
        }
    }
    for (place, (found, digit)) in found.iter().zip(whole.chars()).enumerate() {
        if *found != digit.to_string() {
            faults.push(format!(
                "{name}: box {} has {found:?} for {digit:?}",
                place + 1
            ));
        }
    }
    faults
}

/// The digits of a TIN printed as one text, whatever dashes or line ends part
/// them.
fn digits_of_text(cell: &FilledCell) -> String {
    let text: String = cell.runs.iter().map(|run| run.text.text.trim()).collect();
    text.chars()
        .filter(|ch| *ch != '-' && !ch.is_whitespace())
        .collect()
}

/// Every TIN of page 1, the taxpayer's and any other party's: three boxes for
/// each of its three parts and five for its branch, or its one text.
#[test]
fn page_one_prints_all_fourteen_digits_of_every_tin_each_in_its_box() {
    let (mut faults, mut boxed, mut as_text) = (Vec::new(), BTreeSet::new(), BTreeSet::new());
    for slug in crate::embedded_slugs() {
        let sheet = crate::embedded_sheet(slug).unwrap();
        let mut cells: Vec<_> = sheet.papers[0].pages[0].cells.iter().collect();
        cells.sort_by(|a, b| a.x.total_cmp(&b.x));
        let inputs = |cell: &CellData| {
            let slots = cell.comb_slots.iter();
            slots.filter(|slot| slot.input.is_some()).count()
        };
        let is_tin = |cell: &CellData| cell.writer_key.to_ascii_lowercase().contains("tin");
        // Each TIN: its cells from the left with the key and the digits of each.
        let mut tins: Vec<Vec<(String, String, std::ops::Range<usize>)>> = Vec::new();
        for third in cells
            .iter()
            .filter(|cell| is_tin(cell) && inputs(cell) == 3)
        {
            let row = || cells.iter().filter(|cell| (cell.y - third.y).abs() <= 3.0);
            let parts: Vec<_> = row()
                .filter(|cell| is_tin(cell) && inputs(cell) == 3 && cell.x <= third.x)
                .collect();
            if parts.len() % 3 != 0 {
                continue;
            }
            let Some(branch) = row().find(|cell| cell.x > third.x && cell.comb_slots.len() == 5)
            else {
                faults.push(format!("{slug} {}: no boxes for the branch", third.id));
                continue;
            };
            let branch_key = BRANCH_KEYS.iter().find(|(key, _)| *key == third.writer_key);
            let branch_key = branch_key.map_or(branch.writer_key.as_str(), |(_, key)| key);
            let mut tin: Vec<_> = parts[parts.len() - 3..]
                .iter()
                .enumerate()
                .map(|(at, cell)| (cell.id.clone(), cell.writer_key.clone(), at * 3..at * 3 + 3))
                .collect();
            tin.push((branch.id.clone(), branch_key.to_owned(), 9..14));
            tins.push(tin);
        }
        for cell in cells.iter().filter(|cell| is_tin(cell)) {
            if inputs(cell) == 14 || (cell.comb_slots.is_empty() && !cell.inputs.is_empty()) {
                tins.push(vec![(cell.id.clone(), cell.writer_key.clone(), 0..14)]);
            }
        }
        if tins.is_empty() {
            faults.push(format!("{slug}: no TIN on page 1"));
        }
        for branch in ["00000", "00012", "70456"] {
            let whole = format!("{TIN}{branch}");
            let fields = tins
                .iter()
                .flatten()
                .map(|(_, key, digits)| (key.clone(), whole[digits.clone()].to_owned()))
                .collect();
            let filled = crate::fill_sheet(&sheet, &fields).unwrap();
            let page = &filled.papers[0].pages[0];
            for tin in &tins {
                let name = format!("{slug} {} {branch}", tin[0].0);
                let cells: Vec<_> = tin
                    .iter()
                    .filter_map(|(id, ..)| page.cells.iter().find(|cell| cell.cell.id == *id))
                    .collect();
                if cells[0].cell.comb_slots.is_empty() {
                    let digits = digits_of_text(cells[0]);
                    if digits != whole {
                        faults.push(format!("{name}: prints {digits:?}"));
                    }
                    as_text.insert(slug);
                } else {
                    faults.extend(faults_in_boxes(&name, &cells, &whole));
                    boxed.insert(slug);
                }
            }
        }
    }
    eprintln!(
        "page 1: the TIN in boxes on {} forms, as text on {as_text:?}",
        boxed.len()
    );
    assert!(faults.is_empty(), "{}", faults.join("\n"));
    let forms: BTreeSet<_> = boxed.union(&as_text).collect();
    assert_eq!(forms.len(), crate::embedded_slugs().len());
}

/// The TIN in the header of every later page, on every form that has one:
/// each of its fourteen digits stands in its own box, in the return's order;
/// a header that prints it as one text has the whole text.
#[test]
fn every_header_prints_all_fourteen_digits_of_the_tin_each_in_its_box() {
    let (mut faults, mut boxed, mut as_text) = (Vec::new(), BTreeSet::new(), BTreeSet::new());
    let mut without = BTreeSet::new();
    for slug in crate::embedded_slugs() {
        let sheet = crate::embedded_sheet(slug).unwrap();
        let headers = crate::fill::later_header_cells(&sheet);
        let keyed = crate::grow::keyed_ids(&sheet);
        let key_of = |cell: &CellData| {
            let joined = keyed.get(&cell.id).cloned();
            joined.unwrap_or_else(|| cell.writer_key.clone())
        };
        let is_tin = |key: &str| {
            let key = key.to_ascii_lowercase();
            key.starts_with("derived:") && (key.contains("tin") || key.contains("page_header"))
        };
        let pages: Vec<_> = sheet.papers.iter().flat_map(|paper| &paper.pages).collect();
        let wanted: BTreeSet<(usize, String)> = pages
            .iter()
            .enumerate()
            .skip(1)
            .flat_map(|(at, page)| page.cells.iter().map(move |cell| (at, cell)))
            .filter(|(_, cell)| headers.contains(cell.id.as_str()) && is_tin(&key_of(cell)))
            .map(|(at, cell)| (at, cell.id.clone()))
            .collect();
        let with_tin: BTreeSet<usize> = wanted.iter().map(|(at, _)| *at).collect();
        for page in (1..pages.len()).filter(|page| !with_tin.contains(page)) {
            without.insert(format!("{slug} p{}", page + 1));
        }
        for branch in ["00000", "00012", "70456"] {
            let whole = format!("{TIN}{branch}");
            let mut fields = BTreeMap::new();
            for (at, id) in &wanted {
                let cell = pages[*at].cells.iter().find(|cell| cell.id == *id).unwrap();
                let key = key_of(cell);
                let name = if key.contains("page_header") {
                    "MANGO"
                } else {
                    ""
                };
                fields.insert(key, format!("{whole}{name}"));
            }
            let filled = crate::fill_sheet(&sheet, &fields).unwrap();
            let printed: Vec<_> = filled
                .papers
                .iter()
                .flat_map(|paper| &paper.pages)
                .collect();
            for (at, id) in &wanted {
                let name = format!("{slug} {id} {branch}");
                let Some(cell) = printed
                    .get(*at)
                    .and_then(|page| page.cells.iter().find(|cell| cell.cell.id == *id))
                else {
                    faults.push(format!("{name}: the page does not print"));
                    continue;
                };
                if cell.cell.comb_slots.is_empty() {
                    let digits = digits_of_text(cell);
                    if digits != whole {
                        faults.push(format!("{name}: prints {digits:?}"));
                    }
                    as_text.insert(slug);
                    continue;
                }
                boxed.insert(slug);
                faults.extend(faults_in_boxes(&name, &[cell], &whole));
            }
        }
    }
    eprintln!(
        "the TIN in boxes on {} forms, as text on {as_text:?}; no TIN header on {without:?}",
        boxed.len()
    );
    assert!(faults.is_empty(), "{}", faults.join("\n"));
    assert!(boxed.len() + as_text.len() > 25, "{boxed:?} {as_text:?}");
}

/// A row that grows for a long text moves the branch with its boxes.
#[test]
fn a_taller_row_above_moves_the_branch_with_its_tin() {
    let place = |described: &str| {
        let fields = BTreeMap::from([
            ("frm1701A:txt41Desc".to_owned(), described.to_owned()),
            ("frm1701A:txtSpouseTIN3".to_owned(), "453".to_owned()),
            (
                "frm1701A:txtSpouseBranchCode".to_owned(),
                "00012".to_owned(),
            ),
        ]);
        let filled =
            crate::fill_sheet(&crate::embedded_sheet("1701a-2018").unwrap(), &fields).unwrap();
        let row_of = |digits: &str, key: &str| {
            let cell = filled
                .papers
                .iter()
                .flat_map(|paper| paper.pages.iter().flat_map(|page| &page.cells))
                .find(|cell| {
                    let printed: String =
                        cell.runs.iter().map(|run| run.text.text.as_str()).collect();
                    printed == digits
                        && cell.runs.iter().all(|run| run.slot_index.is_some())
                        && (key.is_empty() || cell.cell.writer_key == key)
                })
                .unwrap_or_else(|| panic!("{digits} prints in boxes"));
            let text = &cell.runs[0].text;
            text.anchor_y + text.transform[5]
        };
        let (tin, branch) = (row_of("453", "frm1701A:txtSpouseTIN3"), row_of("00012", ""));
        assert!((tin - branch).abs() < 0.1, "{tin} and {branch}");
        branch
    };
    let long = "OTHER INCOME WITH ENOUGH WORDS TO FILL SEVERAL LINES OF ITS BOX ".repeat(5);
    assert!(place(&long) > place("OTHER INCOME") + 10.0);
}
