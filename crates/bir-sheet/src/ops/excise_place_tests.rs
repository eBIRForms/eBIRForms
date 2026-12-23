//! The places of the seven excise returns (Items 10 to 13): the region, the
//! province and the city print by name, each whole inside the boxes under its
//! own caption, however long the name is. The file for the BIR carries their
//! codes.

use std::collections::{BTreeMap, BTreeSet};

use bir_core::forms::excise_places;
use bir_core::forms::queueable::{QueueableForm, QueueableKind};
use serde_json::{Value, json};

use super::row_line_clearance_tests::frames;
use super::whole_text_tests::ink_of;
use super::{Op, placed_values, text_op};
use crate::pdf::Fonts;

/// The boxes of one level of a place: the printed key, the first and the last
/// of its boxes.
type Boxes = (&'static str, u32, u32);

/// A return, its place in the draft and the boxes of the region, the province
/// and the city.
const PLACES: &[(&str, &str, [Boxes; 3])] = &[
    (
        "2200A",
        "/place_of_production",
        in_one_comb("derived:place_of_production", [0, 5, 24, 40]),
    ),
    (
        "2200A",
        "/place_of_removal",
        in_one_comb("derived:place_of_removal", [0, 5, 24, 40]),
    ),
    (
        "2200AN",
        "/place_of_production",
        [
            ("derived:line:item10_region", 0, 5),
            ("derived:line:item10_province", 0, 18),
            ("derived:line:item10_city", 0, 14),
        ],
    ),
    (
        "2200AN",
        "/place_of_removal",
        [
            ("derived:line:item11_region", 0, 5),
            ("derived:line:item11_province", 0, 18),
            ("derived:line:item11_city", 0, 14),
        ],
    ),
    (
        "2200C",
        "/place",
        in_one_comb("derived:place", [0, 5, 24, 40]),
    ),
    (
        "2200M",
        "/place_of_production",
        [
            ("derived:line:item10_region", 0, 5),
            ("derived:line:item10_province", 0, 18),
            ("derived:line:item10_city", 0, 14),
        ],
    ),
    (
        "2200M",
        "/place_of_removal",
        [
            ("derived:line:item11_region", 0, 5),
            ("derived:line:item11_province", 0, 18),
            ("derived:line:item11_city", 0, 14),
        ],
    ),
    (
        "2200P",
        "/place_of_production",
        in_one_comb("derived:place_of_production", [0, 5, 24, 40]),
    ),
    (
        "2200P",
        "/place_of_removal",
        in_one_comb("derived:place_of_removal", [0, 5, 24, 40]),
    ),
    (
        "2200S",
        "/place_of_production",
        in_one_comb("derived:place_of_production", [0, 5, 23, 36]),
    ),
    (
        "2200S",
        "/place_of_removal",
        in_one_comb("derived:place_of_removal", [0, 5, 23, 36]),
    ),
    (
        "2200T",
        "/place_of_production",
        [
            ("derived:line:item10_region", 0, 4),
            ("derived:line:item10_province", 0, 18),
            ("derived:line:item10_city", 0, 15),
        ],
    ),
    (
        "2200T",
        "/place_of_removal",
        [
            ("derived:line:item11_region", 0, 4),
            ("derived:line:item11_province", 0, 18),
            ("derived:line:item11_city", 0, 15),
        ],
    ),
];

/// Three levels in one comb, by the first box of each and the comb's boxes.
const fn in_one_comb(key: &'static str, from: [u32; 4]) -> [Boxes; 3] {
    [
        (key, from[0], from[1] - 1),
        (key, from[1], from[2] - 1),
        (key, from[2], from[3] - 1),
    ]
}

/// The return's print map and its file for the BIR with `place` at `at`.
fn printed_and_filed(
    code: &str,
    at: &str,
    place: [&str; 3],
) -> (BTreeMap<String, String>, BTreeMap<String, String>) {
    let samples = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../bir-app-api/tests/v2-print-input");
    let sample = std::fs::read_dir(samples)
        .expect("the samples")
        .map(|entry| entry.expect("a sample").path())
        .filter(|path| {
            let name = path.file_name().and_then(|name| name.to_str());
            name.is_some_and(|name| name.starts_with(&format!("{code}-")))
        })
        .min()
        .unwrap_or_else(|| panic!("no sample of {code}"));
    let sample: Value =
        serde_json::from_str(&std::fs::read_to_string(sample).expect("a sample")).expect("JSON");
    let mut draft = sample["draft"].clone();
    let [region, province, city] = place;
    *draft.pointer_mut(at).expect("the place") =
        json!({"region": region, "province": province, "city": city});
    let kind = QueueableKind::from_form_code(code).expect("a return");
    bir_core::with_queueable_kind!(kind, F => {
        let draft: F = serde_json::from_value(draft).expect("a draft");
        (draft.print_field_map(), draft.field_map())
    })
}

/// A form's places with the shortest and the longest name of each level, and
/// one with a letter that is not plain ASCII (LOS BAÑOS).
fn places_of(code: &str) -> BTreeSet<[&'static str; 3]> {
    let names = |place: &[&'static str; 3]| {
        bir_core::forms::print_map::place_names(place[0], place[1], place[2])
    };
    let printed = |place: &[&'static str; 3]| names(place).map(|name| name.chars().count());
    let all: Vec<[&'static str; 3]> = excise_places::regions(code)
        .into_iter()
        .flat_map(|(region, _)| {
            let provinces = excise_places::provinces(code, region);
            provinces.into_iter().flat_map(move |(province, _)| {
                let cities = excise_places::cities(code, region, province);
                cities
                    .into_iter()
                    .map(move |(city, _)| [region, province, city])
            })
        })
        .collect();
    (0..3)
        .flat_map(|level| {
            [
                all.iter().min_by_key(|place| printed(place)[level]),
                all.iter().max_by_key(|place| printed(place)[level]),
            ]
        })
        .chain([all
            .iter()
            .find(|place| names(place).iter().any(|name| !name.is_ascii()))])
        .flatten()
        .copied()
        .collect()
}

#[test]
fn a_place_prints_its_names_each_whole_in_its_own_boxes_on_every_excise_return() {
    let mut fonts = Fonts::default();
    let mut faults = Vec::new();
    let (mut names_read, mut longer_than_its_boxes) = (0, 0);
    for (code, at, boxes) in PLACES {
        let slug = bir_sheet_test_fixtures::print_map_samples()
            .into_iter()
            .find(|sample| sample.sample.starts_with(&format!("{code}-")))
            .unwrap_or_else(|| panic!("no sample of {code}"))
            .slug;
        let sheet = crate::embedded_sheet(slug).expect("embedded sheet");
        for place in places_of(code) {
            let (fields, filed) = printed_and_filed(code, at, place);
            for level in place {
                assert!(
                    filed.values().any(|value| value == level),
                    "{code}: the file for the BIR carries {level}"
                );
            }
            let names = bir_core::forms::print_map::place_names(place[0], place[1], place[2]);
            let filled = crate::fill_sheet(&sheet, &fields).expect("a filled sheet");
            // The ink of every value in the place's boxes: where it lies and
            // what it says.
            let mut inks: Vec<(&str, [f64; 4], String)> = Vec::new();
            let mut slots: BTreeMap<(&str, u32), (f64, f64)> = BTreeMap::new();
            for (_, cells, rules, matrix, top) in frames(&filled) {
                for (cell, values) in cells.iter().zip(placed_values(cells, rules, matrix, top)) {
                    let Some((key, ..)) = boxes
                        .iter()
                        .find(|(key, ..)| *key == cell.cell.writer_key.as_str())
                    else {
                        continue;
                    };
                    for slot in &cell.cell.comb_slots {
                        slots.insert((key, slot.index), (slot.x, slot.x + slot.w));
                    }
                    for value in &values {
                        let Op::Text(text) = text_op(value, matrix) else {
                            unreachable!("a value is a text");
                        };
                        if !text.text.trim().is_empty() {
                            let ink = ink_of(&text, &mut fonts).expect("no line is left out");
                            inks.push((key, ink, text.text.clone()));
                        }
                    }
                }
            }
            inks.sort_by(|a, b| a.1[0].total_cmp(&b.1[0]));
            let mut inside = 0;
            for ((key, first, last), name) in boxes.iter().zip(&names) {
                names_read += 1;
                let (left, right) = (slots[&(*key, *first)].0, slots[&(*key, *last)].1);
                let own: Vec<&(&str, [f64; 4], String)> = inks
                    .iter()
                    .filter(|(of, ink, _)| {
                        of == key && ink[0] >= left - 0.02 && ink[2] <= right + 0.02
                    })
                    .collect();
                inside += own.len();
                longer_than_its_boxes +=
                    usize::from(name.chars().count() > (last - first + 1) as usize);
                let letters = |text: &str| -> String {
                    text.chars().filter(|c| !c.is_whitespace()).collect()
                };
                let shown: String = own.iter().map(|(.., text)| letters(text)).collect();
                if shown != letters(name) {
                    faults.push(format!(
                        "{code}{at} {place:?}: {shown:?} stands in the boxes of {name:?}"
                    ));
                }
            }
            if inside != inks.len() {
                faults.push(format!(
                    "{code}{at} {place:?}: a name runs out of its boxes: {inks:?}"
                ));
            }
        }
    }
    assert!(names_read > 150, "{names_read} names read");
    assert!(
        longer_than_its_boxes > 60,
        "{longer_than_its_boxes} names longer than their boxes"
    );
    assert!(faults.is_empty(), "{}", faults.join("\n"));
}
