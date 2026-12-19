//! A tax code box whose code prefix the form prints itself prints the typed
//! code once: the prefix comes from the form, the value adds only the rest.
//! 2200AN Schedule 1B "Others (specify)" prints "XG" in both of its boxes.

use std::collections::BTreeMap;

use bir_sheet::{FilledSheet, TextAnchor, embedded_sheet, fill_sheet};

const SLUG: &str = "2200an-2018";
const BOXES: [(&str, &str); 2] = [
    ("frm2200ANv2018:txtXGOthers1", "p2c245"),
    ("frm2200ANv2018:txtXGOthers2", "p2c253"),
];

/// What `cell` prints: its runs' text joined, and each run's type size and
/// baseline (`None` when the run is not placed by its baseline).
fn printed(filled: &FilledSheet, cell: &str) -> (String, Vec<(f64, Option<f64>)>) {
    let runs: Vec<_> = filled
        .papers
        .iter()
        .flat_map(|paper| &paper.pages)
        .flat_map(|page| &page.cells)
        .filter(|filled_cell| filled_cell.cell.id == cell)
        .flat_map(|filled_cell| &filled_cell.runs)
        .collect();
    (
        runs.iter().map(|run| run.text.text.as_str()).collect(),
        runs.iter()
            .map(|run| {
                let baseline = (run.text.anchor == TextAnchor::Baseline
                    && run.text.transform == [1.0, 0.0, 0.0, 1.0, 0.0, 0.0])
                .then_some(run.text.anchor_y);
                (run.text.size, baseline)
            })
            .collect(),
    )
}

/// The form's own "XG" caption inside `cell`: its type size and baseline.
fn printed_prefix(cell: &str) -> (f64, f64) {
    let sheet = embedded_sheet(SLUG).expect("embedded sheet");
    let page = sheet
        .papers
        .iter()
        .flat_map(|paper| &paper.pages)
        .find(|page| page.cells.iter().any(|candidate| candidate.id == cell))
        .expect("the page of the cell");
    let c = page
        .cells
        .iter()
        .find(|candidate| candidate.id == cell)
        .expect("the cell");
    let prefixes: Vec<_> = page
        .captions
        .iter()
        .filter(|caption| {
            caption.text == "XG"
                && caption.x >= c.x
                && caption.x <= c.x + c.w
                && caption.y >= c.y
                && caption.y <= c.y + c.h
        })
        .collect();
    assert_eq!(prefixes.len(), 1, "{cell} prints one XG of its own");
    let prefix = prefixes[0];
    assert_eq!(prefix.anchor, TextAnchor::Baseline);
    assert_eq!(prefix.transform[..4], [1.0, 0.0, 0.0, 1.0]);
    (prefix.size, prefix.anchor_y + prefix.transform[5])
}

#[test]
fn the_others_code_box_prints_the_code_once() {
    let sheet = embedded_sheet(SLUG).expect("embedded sheet");
    for (typed, expected) in [
        ("XG130", "130"),
        ("xg130", "130"),
        (" XG130 ", "130"),
        ("130", "130"),
        ("XG", ""),
        ("", ""),
    ] {
        for (key, cell) in BOXES {
            let fields = BTreeMap::from([(key.to_string(), typed.to_string())]);
            let filled = fill_sheet(&sheet, &fields).expect("filled sheet");
            let (text, runs) = printed(&filled, cell);
            assert_eq!(
                text, expected,
                "{cell} prints {expected:?} after the form's XG for the value {typed:?}"
            );
            let (prefix_size, prefix_baseline) = printed_prefix(cell);
            for (size, baseline) in runs {
                assert!(
                    (size - prefix_size).abs() < 0.01,
                    "{cell} prints {text:?} at {size} pt beside the form's XG at {prefix_size} pt"
                );
                assert!(
                    baseline.is_some_and(|baseline| (baseline - prefix_baseline).abs() < 0.001),
                    "{cell} prints {text:?} on the baseline {baseline:?}, the form's XG on {prefix_baseline}"
                );
            }
        }
    }
}

#[test]
fn the_2200an_samples_print_each_others_code_once() {
    let mut codes = 0usize;
    for sample in bir_sheet_test_fixtures::print_map_samples() {
        if sample.slug != SLUG {
            continue;
        }
        let sheet = embedded_sheet(sample.slug).expect("embedded sheet");
        let filled = fill_sheet(&sheet, &sample.fields).expect("filled sheet");
        for (key, cell) in BOXES {
            let typed = sample.fields.get(key).map(String::as_str).unwrap_or("");
            let rest = typed.trim().strip_prefix("XG").unwrap_or(typed.trim());
            let (text, _) = printed(&filled, cell);
            assert_eq!(
                text, rest,
                "{} {cell} for the value {typed:?}",
                sample.sample
            );
            codes += usize::from(!rest.is_empty());
        }
    }
    assert!(codes > 0, "a 2200AN sample types an Others tax code");
}
