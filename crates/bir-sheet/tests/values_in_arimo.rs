//! Typed values print in Arimo on every form (owner decision 2026-12-17).
//! Static form captions keep each form's own typeface.

use std::collections::BTreeSet;

use bir_sheet::{embedded_sheet, fill_sheet};

#[test]
fn every_typed_value_run_uses_arimo_on_all_44_forms() {
    let mut forms_checked = BTreeSet::new();
    let mut value_runs = 0usize;
    let mut non_arimo = Vec::new();
    let mut tinos_captions_preserved = false;

    for sample in bir_sheet_test_fixtures::print_map_samples() {
        let sheet = embedded_sheet(sample.slug).expect("embedded sheet");
        let filled = fill_sheet(&sheet, &sample.fields).expect("filled sheet");
        forms_checked.insert(sample.slug);

        for paper in &filled.papers {
            for page in &paper.pages {
                if page.captions.iter().any(|caption| caption.face == "Tinos") {
                    tinos_captions_preserved = true;
                }
                for cell in &page.cells {
                    for run in &cell.runs {
                        if run.text.text.is_empty() {
                            continue;
                        }
                        value_runs += 1;
                        if run.text.face != "Arimo" {
                            non_arimo.push(format!(
                                "{} {} face={}",
                                sample.sample, cell.cell.id, run.text.face
                            ));
                        }
                    }
                }
            }
            for strip in &paper.strips {
                for cell in &strip.cells {
                    for run in &cell.runs {
                        if run.text.text.is_empty() {
                            continue;
                        }
                        value_runs += 1;
                        if run.text.face != "Arimo" {
                            non_arimo.push(format!(
                                "{} strip {} face={}",
                                sample.sample, cell.cell.id, run.text.face
                            ));
                        }
                    }
                }
            }
        }
    }

    assert_eq!(forms_checked.len(), 44, "must check all 44 forms");
    assert!(value_runs > 0, "samples must produce filled value runs");
    assert!(
        tinos_captions_preserved,
        "static form captions must keep their original Tinos face"
    );
    assert!(
        non_arimo.is_empty(),
        "value runs not in Arimo ({}): {:?}",
        non_arimo.len(),
        &non_arimo[..non_arimo.len().min(10)]
    );
}
