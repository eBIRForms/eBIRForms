//! 1702MX prints its rates as the paper form draws them: a 2-slot whole-number comb, the printed point, one tenths
//! box and the printed "%". Its Schedule 1 dates, Schedule 6 rows and Schedule 9 continuation columns print in the
//! boxes under their headers.

mod support;

use std::collections::BTreeMap;

use support::{fill_sheet, filled_cell, printed_cell};

fn fields(pairs: &[(&str, &str)]) -> BTreeMap<String, String> {
    pairs
        .iter()
        .map(|(key, value)| (format!("frm1702MX:{key}"), (*value).to_string()))
        .collect()
}

/// The comb slot each non-blank character of `cell` prints in, in slot order.
fn slot_chars(sheet: &bir_sheet::FilledSheet, cell: &str) -> Vec<(u32, String)> {
    let mut chars: Vec<(u32, String)> = filled_cell(sheet, cell)
        .map(|cell| {
            cell.runs
                .iter()
                .filter(|run| !run.text.text.trim().is_empty())
                .filter_map(|run| Some((run.slot_index?, run.text.text.clone())))
                .collect()
        })
        .unwrap_or_default();
    chars.sort();
    chars
}

#[test]
fn rates_print_their_whole_part_and_tenths_either_side_of_the_point() {
    let sheet = fill_sheet(
        "1702mx-2018c",
        &fields(&[
            ("txtPg2Pt4I34SpecialTaxRate", "5.0"),
            ("txtPg2Sc2It14B", "12.5"),
            ("txtPg2Sc2It14C", "25.00"),
        ]),
    )
    .unwrap();
    // A one-digit whole part takes the comb's right slot.
    assert_eq!(slot_chars(&sheet, "p2c30"), [(1, "5".to_string())]);
    assert_eq!(printed_cell(&sheet, "p2c32").0, "0");
    assert_eq!(printed_cell(&sheet, "p2c146").0, "12");
    assert_eq!(printed_cell(&sheet, "p2c148").0, "5");
    assert_eq!(printed_cell(&sheet, "p2c151").0, "25");
    assert_eq!(printed_cell(&sheet, "p2c153").0, "0");
}

#[test]
fn a_blank_or_malformed_rate_prints_nothing() {
    let sheet = fill_sheet(
        "1702mx-2018c",
        &fields(&[("txtPg2Sc2It14B", ""), ("txtPg2Sc2It14C", "n/a")]),
    )
    .unwrap();
    for cell in ["p2c146", "p2c148", "p2c151", "p2c153"] {
        assert_eq!(printed_cell(&sheet, cell).0, "", "{cell}");
    }
}

#[test]
fn rate_parts_split_whole_and_tenths() {
    use bir_sheet::derived::rate_parts;
    let parts = |value| rate_parts(value).map(|(whole, tenths)| format!("{whole}|{tenths}"));
    assert_eq!(parts("25.00").as_deref(), Some("25|0"));
    assert_eq!(parts("5.0").as_deref(), Some("5|0"));
    assert_eq!(parts("12.5%").as_deref(), Some("12|5"));
    assert_eq!(parts("05").as_deref(), Some("5|0"));
    assert_eq!(parts("0.00").as_deref(), Some("0|0"));
    assert_eq!(parts("12.50").as_deref(), Some("12|5"));
    // 12.55 would print as 12.5, a different rate: no parts.
    assert_eq!(parts("12.55"), None);
    assert_eq!(parts("5.125"), None);
    assert_eq!(parts(""), None);
    assert_eq!(parts("."), None);
    assert_eq!(parts("1,5"), None);
    assert_eq!(parts("-5"), None);
}

#[test]
fn schedule_1_dates_schedule_6_rows_and_schedule_9_columns_print() {
    let sheet = fill_sheet(
        "1702mx-2018c",
        &fields(&[
            ("txtPg2Pt4I35CB", "01/15/2024"),
            ("txtPg2Pt4I36CB", "12/31/2028"),
            ("txtPg3Sc6I1CB", "1,234.00"),
            ("txtPg3Sc6I4CD", "9,876.00"),
            ("txtPg7Sc9I2CF", "4,321"),
        ]),
    )
    .unwrap();
    assert_eq!(printed_cell(&sheet, "p2c41").0, "01");
    assert_eq!(printed_cell(&sheet, "p2c42").0, "15");
    assert_eq!(printed_cell(&sheet, "p2c43").0, "2024");
    assert_eq!(printed_cell(&sheet, "p2c57").0, "2028");
    assert!(printed_cell(&sheet, "p3c190").0.contains("1,234"));
    assert!(printed_cell(&sheet, "p3c210").0.contains("9,876"));
    assert_eq!(printed_cell(&sheet, "p4c127").0, "4321");
}

/// A stored rate with a digit other than 0 past the tenths never prints as
/// a different rate: its boxes stay blank and the extra sheet lists it in
/// full under the box's name.
#[test]
fn a_rate_past_the_tenths_leaves_its_boxes_blank_and_is_listed_in_full() {
    let sheet = fill_sheet(
        "1702mx-2018c",
        &fields(&[("txtPg2Sc2It14B", "12.55"), ("txtPg2Sc2It14C", "25.00")]),
    )
    .unwrap();
    assert_eq!(printed_cell(&sheet, "p2c146").0, "");
    assert_eq!(printed_cell(&sheet, "p2c148").0, "");
    assert_eq!(printed_cell(&sheet, "p2c151").0, "25");
    let listed: Vec<String> = sheet
        .papers
        .iter()
        .flat_map(|paper| &paper.strips)
        .flat_map(|strip| &strip.cells)
        .flat_map(|cell| &cell.runs)
        .map(|run| run.text.text.clone())
        .collect();
    assert!(
        listed.iter().any(|text| text.contains("12.55")),
        "the extra sheet lists 12.55 in full: {listed:?}"
    );
    assert!(
        !listed.iter().any(|text| text.contains("25.00")),
        "a rate that fits is not listed: {listed:?}"
    );
}
