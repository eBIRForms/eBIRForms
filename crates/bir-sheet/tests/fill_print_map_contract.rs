use bir_core::forms::form_1700::Form1700Draft;
mod support;

use support::{fill_sheet, printed_cell};

#[test]
fn fill_sheet_consumes_the_print_map_and_preserves_typed_email_case() {
    let typed = "Sample.Taxpayer@Example.COM";
    let mut profile = bir_sheet_test_fixtures::dummy_profile("1700", "Individual");
    profile.email = typed.to_string();
    let draft = Form1700Draft::new_from_profile(&profile, 2025);
    let print_map = draft.to_print_field_map();
    assert_eq!(print_map["frm1700:txtPg1I10Email"], typed);

    let filled = fill_sheet("1700-2018", &print_map).expect("fill 1700");
    assert_eq!(printed_cell(&filled, "p1c34").0, typed);
}

#[test]
fn committed_print_map_fixture_returns_a_filled_sheet() {
    let filled = bir_sheet_test_fixtures::filled_print_map_sample("1700-2018", "1700-2025")
        .expect("committed fixture fills");
    assert_eq!(
        printed_cell(&filled, "p1c34").0,
        "sample.taxpayer@example.com"
    );
}

fn strip_cell<'a>(
    sheet: &'a bir_sheet::FilledSheet,
    id: &str,
) -> Option<&'a bir_sheet::FilledCell> {
    sheet
        .papers
        .iter()
        .flat_map(|paper| &paper.strips)
        .flat_map(|strip| &strip.cells)
        .find(|cell| cell.cell.id == id)
}

fn strip_text(cell: &bir_sheet::FilledCell) -> String {
    let mut runs: Vec<_> = cell.runs.iter().collect();
    runs.sort_by_key(|run| run.slot_index.unwrap_or(u32::MAX));
    runs.iter()
        .map(|run| run.text.text.as_str())
        .collect::<Vec<_>>()
        .join("")
}

#[test]
fn continuation_strip_rows_keep_the_html_clone_geometry_and_text_fit() {
    let filled =
        bir_sheet_test_fixtures::filled_print_map_sample("1701a-2018", "1701A-122025-more")
            .expect("fixture fills");
    let cell = strip_cell(&filled, "cont_s0_p0_b0_r0_p2c62").expect("cloned description cell");

    // Today's HTML continuation starts the cloned table at the page header's
    // bottom plus 4 pt (while reserving 6 pt when it measures capacity). For
    // 1701A Part IV-B that is 110.14 + 4 + the 10.56 pt column header.
    assert!(
        (cell.cell.y - 124.70).abs() < 0.01,
        "cell y {}",
        cell.cell.y
    );
    assert_eq!(strip_text(cell), "RENTAL INCOME");
    let run = cell.runs.first().expect("description run");
    assert!((run.text.y - 125.18).abs() < 0.01, "run y {}", run.text.y);
    assert!(
        (run.text.anchor_y - 133.82).abs() < 0.01,
        "anchor {}",
        run.text.anchor_y
    );
    assert_eq!(run.text.size, 9.0);
}
