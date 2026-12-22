//! The branch beside every TIN prints from the return, never from the zeros
//! BIR prints in the boxes of a blank form.

use std::collections::{BTreeMap, BTreeSet};

use crate::fill::BRANCH_KEYS;
use crate::model::{FilledPage, FilledSheet, TextData};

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
            fields.insert(key.clone(), format!("246813579{branch}"));
        }
        if let Some((tin3, branch_key)) = BRANCH_KEYS.iter().find(|(tin3, _)| tin3 == key) {
            fields.insert((*tin3).to_string(), "579".to_string());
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
                    .find(|run| run.text.text == "5")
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
