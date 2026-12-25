//! The words of a text over several lines, as they stand on the paper: two
//! texts typed one by one with a space between them, one text that was cut
//! without one.

use std::collections::BTreeMap;

use crate::long_text_tests::long_text;
use crate::{FilledCell, FilledSheet};

/// The words in some boxes, one box after the other. A box of its own for
/// each letter leaves a space where one is empty.
fn words<'a>(cells: impl IntoIterator<Item = &'a FilledCell>) -> Vec<String> {
    let mut text = String::new();
    for cell in cells {
        let mut runs: Vec<_> = cell.runs.iter().collect();
        runs.sort_by_key(|run| run.slot_index);
        let mut before = None;
        for run in runs {
            if before.is_some_and(|before| run.slot_index > Some(before + 1)) {
                text.push(' ');
            }
            before = run.slot_index;
            text.push_str(&run.text.text);
        }
        text.push(' ');
    }
    split(&text)
}

fn split(text: &str) -> Vec<String> {
    text.split_whitespace().map(str::to_string).collect()
}

fn cells(filled: &FilledSheet) -> impl Iterator<Item = &FilledCell> {
    let pages = filled.papers.iter().flat_map(|paper| &paper.pages);
    pages.flat_map(|page| &page.cells)
}

#[test]
fn lines_typed_one_by_one_have_a_space_between_them() {
    let (mut faults, mut typed_groups, mut cut_groups) = (Vec::new(), Vec::new(), 0);
    for slug in crate::embedded_slugs() {
        let data = crate::embedded_sheet(slug).expect("embedded sheet");
        for (lines, typed) in crate::fill::line_groups_of(&data) {
            let slots = lines[0].2;
            let first_key = &lines[0].1;
            let mut check = |first: &str, second: &str, want: Vec<String>| {
                let fields = BTreeMap::from([
                    (first_key.clone(), first.to_string()),
                    (lines[1].1.clone(), second.to_string()),
                ]);
                let letters = (first.len(), second.len());
                let filled = crate::fill_sheet(&data, &fields).expect("filled sheet");
                let own = lines.iter().filter_map(|(id, ..)| {
                    let mut all = cells(&filled);
                    all.find(|cell| cell.cell.id == *id)
                });
                let got = words(own);
                if got != want {
                    faults.push(format!("{slug} {first_key}, {letters:?} letters: {got:?}"));
                }
            };
            if typed {
                typed_groups.push(format!("{slug} {first_key}"));
                // Lines up to their boxes, one letter over them, and BIR's most.
                let own = lines[1].2;
                for letters in [slots, slots + 1, 50] {
                    for later in [0, 1, own, own + 1, slots, 50] {
                        let (first, second) = (long_text(1, letters), long_text(2, later));
                        check(&first, &second, split(&format!("{first} {second}")));
                    }
                }
            } else {
                cut_groups += 1;
                // One text, cut in a word at a letter past the first line.
                let whole = long_text(1, 90);
                let bytes = whole.as_bytes();
                let cut = (slots + 1..whole.len())
                    .find(|at| bytes[at - 1] != b' ' && bytes[*at] != b' ')
                    .expect("a word");
                let (first, second) = whole.split_at(cut);
                check(first, second, split(&whole));
            }
        }
    }
    assert!(faults.is_empty(), "{}", faults.join("\n"));
    // Every other item over several lines is one name or one address.
    let employer = |row| format!("1700-2018 frm1700:txtPg2I{row}PartVIEmployerName1");
    assert_eq!(typed_groups, [1, 2, 3, 4].map(employer));
    assert_eq!(cut_groups, 39, "texts of one name or address");
}

#[test]
fn an_employer_has_a_space_between_its_lines_in_every_row() {
    const FIRST: &str = "DEPARTMENT OF EDUCATION SCHOOLS DIVISION OFFICE";
    const SECOND: &str = "CITY OF SAN JOSE DEL MONTE";
    let data = crate::embedded_sheet("1700-2018").expect("embedded sheet");
    let key = |row: &str, line| format!("frm1700:txtPg2I{row}PartVIEmployerName{line}");
    // The three rows over the last one, which reads OTHERS, and the added rows.
    let rows = ["1", "2", "3", "4_1", "4_2", "4_3"];
    let mut fields = BTreeMap::from([(key("4", 1), "OTHERS".to_string())]);
    for row in rows {
        fields.insert(key(row, 1), FIRST.to_string());
        fields.insert(key(row, 2), SECOND.to_string());
    }
    let filled = crate::fill_sheet(&data, &fields).expect("filled sheet");
    let printed = words(cells(&filled));
    let name = split(&format!("{FIRST} {SECOND}"));
    let times = printed.windows(name.len()).filter(|words| *words == name);
    assert_eq!(times.count(), rows.len(), "{printed:?}");
}
