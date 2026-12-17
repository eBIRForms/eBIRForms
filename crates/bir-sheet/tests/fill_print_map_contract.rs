use std::collections::BTreeMap;

use bir_core::forms::form_1700::Form1700Draft;
mod support;

use support::{fill_sheet, filled_cell, printed_cell, printed_slots, sheet_data};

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

#[test]
fn right_aligned_amounts_fit_their_drawn_padded_box() {
    let key = "frm2200P:txtSched1BasicExciseTaxDue6";
    let fields = BTreeMap::from([(key.to_string(), "125,000.10".to_string())]);

    let mut padded = sheet_data("2200p-2020");
    let mut drawn_width = None;
    for paper in &mut padded.papers {
        for page in &mut paper.pages {
            for cell in &mut page.cells {
                if cell.id == "p2c108" {
                    for input in &mut cell.inputs {
                        // Lane-A's padded conversion of this input is 1.44 + 2 pt.
                        input.inset[1] = 3.44;
                        drawn_width = Some(cell.w - input.inset[1] - input.inset[3]);
                    }
                }
            }
        }
    }
    let drawn_width = drawn_width.expect("p2c108 input");
    let padded = bir_sheet::fill::fill(&padded, &fields).expect("fill padded sheet");
    assert_eq!(
        printed_cell(&padded, "p2c108"),
        ("125,000.10".to_string(), Some(7.75))
    );
    let cell = filled_cell(&padded, "p2c108").expect("p2c108 filled cell");
    let run = cell.runs.first().expect("p2c108 run");
    assert!(
        run.text.w <= drawn_width + 0.01,
        "amount run width {} must fit drawn padded box width {drawn_width}",
        run.text.w
    );
}

#[test]
fn dotted_amount_cells_use_two_pt_padding_outside_the_peso_cents_split() {
    let fields = BTreeMap::from([("frm0605:txtTax19".to_string(), "1,234".to_string())]);

    let filled = fill_sheet("0605-1999", &fields).expect("fill dotted amount cell");
    let cell = filled_cell(&filled, "p1c56").expect("dotted amount cell");
    let run = cell
        .runs
        .iter()
        .find(|run| run.input_id.as_deref() == Some("p1c56-i"))
        .expect("whole-peso input run");
    let right_gap = cell.cell.x + cell.cell.w - run.text.x - run.text.w;
    assert!(
        (right_gap - 2.75).abs() < 0.001,
        "the writer's generic right padding is the input's 0.75 pt inset plus 2 pt, got {right_gap}"
    );
}

#[test]
fn encoded_numeric_padding_is_dynamic_by_printed_value() {
    let key = "frm1801v2018:sched1AArea_1";
    let mut data = sheet_data("1801-2018");
    for paper in &mut data.papers {
        for page in &mut paper.pages {
            for cell in &mut page.cells {
                if cell.id == "p2c140" {
                    for input in &mut cell.inputs {
                        // Lane-A's padded conversion of this input is 0.96 + 2 pt.
                        input.inset[1] = 2.96;
                    }
                }
            }
        }
    }
    let right_gap = |filled: &bir_sheet::FilledSheet| {
        let cell = filled_cell(filled, "p2c140").expect("area cell");
        let run = cell
            .runs
            .iter()
            .find(|run| run.input_id.as_deref() == Some("p2c140-i"))
            .expect("area input run");
        cell.cell.x + cell.cell.w - run.text.x - run.text.w
    };

    let text = BTreeMap::from([(key.to_string(), "text".to_string())]);
    let filled = bir_sheet::fill::fill(&data, &text).expect("fill nonnumeric quantity");
    assert!(
        (right_gap(&filled) - 0.96).abs() < 0.001,
        "ordinary text takes the writer's unpadded left-aligned input box"
    );

    let numeric = BTreeMap::from([(key.to_string(), "123".to_string())]);
    let filled = bir_sheet::fill::fill(&data, &numeric).expect("fill numeric quantity");
    assert!(
        (right_gap(&filled) - 2.96).abs() < 0.001,
        "a numeric quantity keeps the writer's generated right value padding"
    );
}

#[test]
fn numeric_padding_round_trips_encoded_and_unencoded_inputs() {
    let key = "frm1801v2018:sched1AArea_1";
    let right_gap = |filled: &bir_sheet::FilledSheet| {
        let cell = filled_cell(filled, "p2c140").expect("area cell");
        let run = cell
            .runs
            .iter()
            .find(|run| run.input_id.as_deref() == Some("p2c140-i"))
            .expect("area input run");
        cell.cell.x + cell.cell.w - run.text.x - run.text.w
    };
    let numeric = BTreeMap::from([(key.to_string(), "123".to_string())]);

    let encoded_data = sheet_data("1801-2018");
    let encoded = bir_sheet::fill::fill(&encoded_data, &numeric).expect("fill encoded input");
    assert!((right_gap(&encoded) - 2.96).abs() < 0.001);

    let mut unencoded_data = sheet_data("1801-2018");
    for paper in &mut unencoded_data.papers {
        for page in &mut paper.pages {
            for cell in &mut page.cells {
                if cell.id == "p2c140" {
                    for input in &mut cell.inputs {
                        input.inset[1] = 0.48;
                    }
                }
            }
        }
    }
    let unencoded =
        bir_sheet::fill::fill(&unencoded_data, &numeric).expect("fill unencoded numeric quantity");
    assert!(
        (right_gap(&unencoded) - 2.48).abs() < 0.001,
        "the writer adds 2 pt to the input's own 0.48 pt inset, got {}",
        right_gap(&unencoded)
    );
    let text = BTreeMap::from([(key.to_string(), "text".to_string())]);
    let unencoded_text =
        bir_sheet::fill::fill(&unencoded_data, &text).expect("fill unencoded text");
    assert!(
        (right_gap(&unencoded_text) - 0.48).abs() < 0.001,
        "ordinary text uses the unpadded input box, got {}",
        right_gap(&unencoded_text)
    );
}

#[test]
fn description_inputs_do_not_take_numeric_value_padding() {
    let key = "frm2200P:txtSched1PlaceOfRemoval1";
    let fields = BTreeMap::from([(key.to_string(), "123".to_string())]);

    let filled = fill_sheet("2200p-2020", &fields).expect("fill place of removal");
    let cell = filled_cell(&filled, "p2c29").expect("place of removal cell");
    let run = cell
        .runs
        .iter()
        .find(|run| run.input_id.as_deref() == Some("p2c29-i"))
        .expect("place of removal input run");
    let right_gap = cell.cell.x + cell.cell.w - run.text.x - run.text.w;
    assert!(
        (right_gap - 0.48).abs() < 0.001,
        "a description-class input keeps its 0.48 pt inset even when the value is numeric, got {right_gap}"
    );
}

#[test]
fn xbox_targets_print_the_check_without_the_writer_bool() {
    let fields = BTreeMap::from([("frm1701:rdoPg1I2AmendedYes".to_string(), "true".to_string())]);

    let filled = fill_sheet("1701-2018", &fields).expect("fill xbox target");
    assert_eq!(printed_cell(&filled, "p1c7").0, "X");

    let unchecked = BTreeMap::from([(
        "frm1701:rdoPg1I2AmendedYes".to_string(),
        "false".to_string(),
    )]);
    let filled = fill_sheet("1701-2018", &unchecked).expect("fill unchecked xbox target");
    assert_eq!(printed_cell(&filled, "p1c7").0, "");
}

#[test]
fn form_1600wp_schedule_totals_print_zeroes_through_fill_sheet() {
    let fields = BTreeMap::from([
        ("derived:sched_total_amount".to_string(), "0.00".to_string()),
        (
            "frm1600WP:dtSched:TotaltaxWithheld".to_string(),
            "0.00".to_string(),
        ),
    ]);

    let filled = fill_sheet("1600wp-2010", &fields).expect("fill 1600WP totals");
    assert_eq!(printed_cell(&filled, "p1c241").0, "0.00");
    assert_eq!(printed_cell(&filled, "p1c243").0, "0.00");
    for cell_id in ["p1c241", "p1c243"] {
        let cell = filled_cell(&filled, cell_id).expect("total cell");
        let run = cell
            .runs
            .iter()
            .find(|run| run.text.text == "0.00")
            .expect("total value run");
        let content_right = run.text.x + run.text.w;
        let cell_right = cell.cell.x + cell.cell.w;
        assert!(
            (cell_right - content_right - 3.92).abs() < 0.001,
            "{cell_id} keeps the writer's 1.92 pt input inset and 2 pt right value padding"
        );
    }
}

#[test]
fn preprinted_branch_comb_copies_the_adjacent_tin_input_style() {
    let data = sheet_data("1701-2018");
    let donor = data
        .papers
        .iter()
        .flat_map(|paper| &paper.pages)
        .flat_map(|page| &page.cells)
        .find(|cell| cell.id == "p2c13")
        .and_then(|cell| cell.comb_slots.iter().find_map(|slot| slot.input.as_ref()))
        .expect("spouse TIN3 donor input");

    let fields = BTreeMap::from([(
        "frm1701:txtPg2I1BranchCode".to_string(),
        "00001".to_string(),
    )]);
    let filled = fill_sheet("1701-2018", &fields).expect("fill spouse branch");
    assert_eq!(printed_cell(&filled, "p2c15").0, "00001");
    let cell = filled_cell(&filled, "p2c15").expect("spouse branch comb");
    let runs: Vec<_> = cell
        .runs
        .iter()
        .filter(|run| !run.text.text.is_empty())
        .collect();
    assert_eq!(runs.len(), 5, "one injected input per branch-code digit");
    for run in &runs {
        assert_eq!(run.text.size, donor.style.size);
        assert_eq!(run.text.line_height, donor.style.line_height);
        assert_eq!(run.text.letter_spacing, donor.style.letter_spacing);
        assert_eq!(run.text.align, donor.style.align);
    }

    let final_slot = &cell.cell.comb_slots[4];
    let final_run = runs
        .iter()
        .find(|run| run.slot_index == Some(4) && run.text.text == "1")
        .expect("the final injected branch digit");
    let backing = final_run
        .backing
        .as_ref()
        .expect("the writer's white replacement-input backing");
    assert_eq!(backing.fill, "#fff");
    assert_eq!(backing.x, final_slot.x);
    assert_eq!(backing.y, final_slot.y);
    assert_eq!(backing.w, final_slot.w);
    assert_eq!(backing.h, final_slot.h);

    let pages = bir_sheet::layout(&filled).expect("layout branch backing");
    let mut preprinted_zeros = Vec::new();
    let mut backing_op = None;
    for (page_index, page) in pages.iter().enumerate() {
        for (op_index, op) in page.ops.iter().enumerate() {
            match op {
                bir_sheet::Op::Text(text) if text.text == "0 0 0 0 0 " => {
                    preprinted_zeros.push((page_index, op_index));
                }
                bir_sheet::Op::Rect(rect)
                    if rect.fill == "#fff"
                        && rect.x == final_slot.x
                        && rect.y == final_slot.y
                        && rect.w == final_slot.w
                        && rect.h == final_slot.h =>
                {
                    backing_op = Some((page_index, op_index));
                }
                _ => {}
            }
        }
    }
    let (backing_page, backing_index) = backing_op.expect("white backing operation");
    let zero_index = preprinted_zeros
        .iter()
        .find_map(|(page, index)| (*page == backing_page).then_some(*index))
        .expect("preprinted branch zeros on the backing page");
    assert!(
        backing_index > zero_index,
        "the backing paints after the preprinted zeros and covers them"
    );
    // The comb line ink beside the backing repaints right after it, so the
    // box never wipes it; the final digit run follows those lines.
    let after = &pages[backing_page].ops[backing_index + 1..];
    let repainted = after
        .iter()
        .take_while(|op| matches!(op, bir_sheet::Op::Rect(rect) if rect.w.min(rect.h) <= 2.0))
        .count();
    assert!(
        after[..repainted]
            .iter()
            .any(|op| matches!(op, bir_sheet::Op::Rect(rect) if rect.fill == "#000000")),
        "the comb lines the backing borders repaint after it"
    );
    match &after[repainted] {
        bir_sheet::Op::Text(text) => assert_eq!(text.text, "1"),
        op => panic!("the final digit run follows the backing and its repainted lines: {op:?}"),
    }
}

#[test]
fn money_join_targets_do_not_fill_twice_when_they_carry_writer_key_metadata() {
    let key = "frm1600PT:txtPg1P2I18TotTaxWithheld";
    let mut data = sheet_data("1600-pt-2018");
    for paper in &mut data.papers {
        for page in &mut paper.pages {
            for cell in &mut page.cells {
                if matches!(cell.id.as_str(), "p1c100" | "p1c102") {
                    cell.writer_key = key.to_string();
                }
            }
        }
    }
    let fields = BTreeMap::from([(key.to_string(), "4253.70".to_string())]);

    let filled = bir_sheet::fill::fill(&data, &fields).expect("fill money join metadata");
    assert_eq!(
        printed_slots(&filled, "p1c100"),
        vec!["", "", "", "", "", "", "", "", "4", "2", "5", "3"]
    );
    assert_eq!(printed_slots(&filled, "p1c102"), vec!["7", "0"]);
    for id in ["p1c100", "p1c102"] {
        let cell = filled_cell(&filled, id).expect(id);
        assert!(
            !cell.runs.iter().any(|run| run.text.text == "4,253.70"),
            "{id} also has the whole amount as a direct-fill rectangle"
        );
    }
}

#[test]
fn malformed_print_dates_leave_the_date_blank_without_failing_the_sheet() {
    let data = sheet_data("1801-2018");
    for value in ["not-a-date", "03/03/25", "March 3, 2025", "N/A"] {
        let fields = BTreeMap::from([("frm1801v2018:cashDate".to_string(), value.to_string())]);
        let filled = bir_sheet::fill::fill(&data, &fields)
            .expect("the writer drops an unfitted date without failing the sheet");
        for id in ["p1c133", "p1c134", "p1c135"] {
            assert!(
                printed_slots(&filled, id)
                    .iter()
                    .all(|slot| slot.is_empty()),
                "{id} prints something for {value}: {:?}",
                printed_slots(&filled, id)
            );
        }
    }
}

#[test]
fn date_join_geometry_defects_error_instead_of_printing_blank() {
    let fields = BTreeMap::from([(
        "frm1801v2018:cashDate".to_string(),
        "03/03/2025".to_string(),
    )]);

    let mut missing = sheet_data("1801-2018");
    missing.papers[0].pages[0]
        .cells
        .retain(|cell| cell.id != "p1c133");
    let error = bir_sheet::fill::fill(&missing, &fields)
        .expect_err("a missing date cell is sheet geometry corruption");
    let bir_sheet::SheetDataError::Validation(detail) = error else {
        panic!("expected a structural validation error: {error}");
    };
    assert!(detail.contains("p1c133"), "{detail}");

    let mut short_comb = sheet_data("1801-2018");
    let cell = short_comb.papers[0].pages[0]
        .cells
        .iter_mut()
        .find(|cell| cell.id == "p1c134")
        .expect("day cell");
    cell.comb_slots.pop();
    if let Some(comb) = &mut cell.comb {
        comb.capacity = 1;
        comb.slots = 1;
    }
    let error = bir_sheet::fill::fill(&short_comb, &fields)
        .expect_err("a date slot-count mismatch is sheet geometry corruption");
    let bir_sheet::SheetDataError::Validation(detail) = error else {
        panic!("expected a structural validation error: {error}");
    };
    assert!(
        detail.contains("target p1c134 has 1 usable comb slots for 2 date digits"),
        "{detail}"
    );
}

#[test]
fn calendar_invalid_numeric_dates_print_their_digits_as_the_writer_does() {
    let data = sheet_data("1801-2018");
    let fields = BTreeMap::from([(
        "frm1801v2018:cashDate".to_string(),
        "13/45/2025".to_string(),
    )]);

    let filled = bir_sheet::fill::fill(&data, &fields).expect("numeric date digits print");
    assert_eq!(printed_slots(&filled, "p1c133"), vec!["1", "3"]);
    assert_eq!(printed_slots(&filled, "p1c134"), vec!["4", "5"]);
    assert_eq!(printed_slots(&filled, "p1c135"), vec!["2", "0", "2", "5"]);
}

#[test]
fn invalid_donor_or_estate_short_date_parts_print_blank_without_failing_the_sheet() {
    let data = sheet_data("1801-2018");
    for (key, value) in [
        ("frm1801v2018:txtDateMonth", "March"),
        ("frm1801v2018:txtDateDay", "001"),
        ("frm1801v2018:txtDateYear", "x"),
    ] {
        let fields = BTreeMap::from([(key.to_string(), value.to_string())]);
        let filled = bir_sheet::fill::fill(&data, &fields)
            .expect("the writer drops an invalid short-date part");
        assert!(
            printed_slots(&filled, "p1c4")
                .iter()
                .all(|slot| slot.is_empty()),
            "{key}={value} printed {:?}",
            printed_slots(&filled, "p1c4")
        );
    }

    let blank_zeroes = BTreeMap::from([
        ("frm1801v2018:txtDateMonth".to_string(), "0".to_string()),
        ("frm1801v2018:txtDateDay".to_string(), "00".to_string()),
        ("frm1801v2018:txtDateYear".to_string(), "0".to_string()),
    ]);
    bir_sheet::fill::fill(&data, &blank_zeroes).expect("all-zero empty date parts stay blank");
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
fn multiline_input_uses_webkit_whole_css_pixel_pitch_and_centre_anchor() {
    for (slug, sample, cell_id, text, pitch) in [
        (
            "0605-1999",
            "0605-12312025090203",
            "p1c33",
            "SAMPLE CONSULTING\nSERVICES",
            9.0,
        ),
        (
            "2000-dst-2018",
            "2000-062025",
            "p2c31",
            "P1.5/200 * 90/365\nDAYS",
            9.0,
        ),
    ] {
        let filled =
            bir_sheet_test_fixtures::filled_print_map_sample(slug, sample).expect("fixture fills");
        let cell = filled_cell(&filled, cell_id).expect("multiline cell");
        let run = cell
            .runs
            .iter()
            .find(|run| run.text.text.contains('\n'))
            .expect("two-line run");

        assert_eq!(run.text.text, text, "{slug}");
        assert!(
            (run.text.line_height - pitch).abs() < 0.001,
            "{slug} pitch {} != {pitch}",
            run.text.line_height
        );
        assert!(
            (run.text.anchor_y - (run.text.y + run.text.h / 2.0)).abs() < 0.001,
            "{slug} multiline block is centred in its input content box"
        );
    }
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
