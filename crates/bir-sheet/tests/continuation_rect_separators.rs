//! A comb cell whose value prints as one plain rectangle on a continuation
//! strip shows no comb ticks or dividers inside it, as on a form page.

use bir_sheet::RuleData;

#[test]
fn a_plain_rectangle_value_on_a_continuation_strip_has_no_separators_inside() {
    let mut checked = 0usize;
    for sample in bir_sheet_test_fixtures::print_map_samples() {
        let sheet = bir_sheet::embedded_sheet(sample.slug).expect("embedded sheet");
        let filled = bir_sheet::fill_sheet(&sheet, &sample.fields).expect("filled sheet");
        for strip in filled.papers.iter().flat_map(|paper| &paper.strips) {
            for cell in &strip.cells {
                let plain = !cell.cell.comb_slots.is_empty()
                    && cell
                        .runs
                        .iter()
                        .any(|run| run.input_id.is_none() && run.slot_index.is_none());
                if !plain {
                    continue;
                }
                checked += 1;
                let (l, t, r, b) = (
                    cell.cell.x,
                    cell.cell.y,
                    cell.cell.x + cell.cell.w,
                    cell.cell.y + cell.cell.h,
                );
                for rule in &strip.rules {
                    let RuleData::Rect(rect) = rule else {
                        continue;
                    };
                    let inside = rect.x > l + 1.2
                        && rect.x + rect.w < r - 1.2
                        && rect.w < cell.cell.w * 0.5
                        && rect.y < b
                        && rect.y + rect.h > t;
                    assert!(
                        !inside,
                        "{} {} {}: a separator at x {} y {} is left inside the value",
                        sample.sample, strip.id, cell.cell.id, rect.x, rect.y
                    );
                }
            }
        }
    }
    assert!(
        checked > 0,
        "the samples print some plain values on continuation strips"
    );
    println!("checked {checked} plain continuation values");
}
