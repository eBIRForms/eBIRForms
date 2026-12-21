//! Added rows: a schedule's rows past the ones its form prints.
//!
//! The official eBIRForms keeps such rows in an "(add more...)" table and
//! files them as rows of their own (1700's `4_1`, `4_2`, …): the form's last
//! printed row, the anchor, then reads what the official program prints
//! there (1700's Item 4: OTHERS with the added rows' subtotal), and the
//! added rows print under it as 4.1, 4.2, … inside the same table.
//!
//! One table, read by the screen and the print alike: for each schedule, the
//! anchor row's boxes as the screen keys them and as the sheet prints them,
//! each with its added row's box (`{n}` the added row: 1 for `4_1`).

/// One schedule's added rows.
#[derive(Debug)]
pub struct AddedRows {
    /// The form code, as the screen names it.
    pub form_code: &'static str,
    /// The print sheet.
    pub slug: &'static str,
    /// The schedule, as the continuation registry heads it.
    pub heading: &'static str,
    /// The draft's array of the schedule's rows.
    pub rows: &'static str,
    /// The rows the form prints; the last of them is the anchor.
    pub printed_rows: usize,
    /// The anchor row's printed number or letter: added row `n` prints as
    /// `{anchor}.{n}` (1700's 4.1, 1707's D.1).
    pub anchor: &'static str,
    /// Whether the page locks the anchor row: the filer writes the fourth
    /// row on in the added rows' table, so the anchor only ever shows them.
    pub anchor_locked: bool,
    /// Each anchor box as the screen keys it, with its added row's box.
    pub boxes: &'static [(&'static str, &'static str)],
    /// Each anchor cell's print key, with its added row's print key.
    pub print_cells: &'static [(&'static str, &'static str)],
}

impl AddedRows {
    /// The anchor row's number an added row prints: `4.1` for row 1.
    pub fn number(&self, n: usize) -> String {
        format!("{}.{n}", self.anchor)
    }
}

/// A key template's key for added row `n`.
pub fn added_key(template: &str, n: usize) -> String {
    template.replace("{n}", &n.to_string())
}

/// Every schedule with added rows on `form_code`.
pub fn added_rows(form_code: &str) -> impl Iterator<Item = &'static AddedRows> + use<'_> {
    ADDED_ROWS
        .iter()
        .filter(move |rows| rows.form_code == form_code)
}

/// Every schedule with added rows printed on sheet `slug`.
pub fn added_rows_on_sheet(slug: &str) -> impl Iterator<Item = &'static AddedRows> + use<'_> {
    ADDED_ROWS.iter().filter(move |rows| rows.slug == slug)
}

const FORM_1700_SCHEDULE_1: &[(&str, &str)] = &[
    (
        "frm1700:rdoPg2I4PartVIEmployeeT",
        "frm1700:rdoPg2I4_{n}PartVIEmployeeT",
    ),
    (
        "frm1700:rdoPg2I4PartVIEmployeeS",
        "frm1700:rdoPg2I4_{n}PartVIEmployeeS",
    ),
    (
        "frm1700:txtPg2I4PartVIEmployerName1",
        "frm1700:txtPg2I4_{n}PartVIEmployerName1",
    ),
    (
        "frm1700:txtPg2I4PartVIEmployerName2",
        "frm1700:txtPg2I4_{n}PartVIEmployerName2",
    ),
    (
        "frm1700:txtPg2I4PartVIEmployerTIN1",
        "frm1700:txtPg2I4_{n}PartVIEmployerTIN1",
    ),
    (
        "frm1700:txtPg2I4PartVIEmployerTIN2",
        "frm1700:txtPg2I4_{n}PartVIEmployerTIN2",
    ),
    (
        "frm1700:txtPg2I4PartVIEmployerTIN3",
        "frm1700:txtPg2I4_{n}PartVIEmployerTIN3",
    ),
    (
        "frm1700:txtPg2I4PartVIEmployerBranchCode",
        "frm1700:txtPg2I4_{n}PartVIEmployerBranchCode",
    ),
    (
        "frm1700:txtPg2ISched1c_4REG",
        "frm1700:txtPg2ISched1c_4_{n}REG",
    ),
    (
        "frm1700:txtPg2ISched1d_4CIFR",
        "frm1700:txtPg2ISched1d_4_{n}CIFR",
    ),
    (
        "frm1700:txtPg2ISched1e_4TW",
        "frm1700:txtPg2ISched1e_4_{n}TW",
    ),
];

/// 1700 prints the employer's TIN and the amounts from the print map's
/// derived keys (bir-core `Form1700Draft::to_print_field_map`).
const FORM_1700_SCHEDULE_1_PRINT: &[(&str, &str)] = &[
    (
        "frm1700:rdoPg2I4PartVIEmployeeT",
        "frm1700:rdoPg2I4_{n}PartVIEmployeeT",
    ),
    (
        "frm1700:rdoPg2I4PartVIEmployeeS",
        "frm1700:rdoPg2I4_{n}PartVIEmployeeS",
    ),
    (
        "frm1700:txtPg2I4PartVIEmployerName1",
        "frm1700:txtPg2I4_{n}PartVIEmployerName1",
    ),
    (
        "frm1700:txtPg2I4PartVIEmployerName2",
        "frm1700:txtPg2I4_{n}PartVIEmployerName2",
    ),
    ("derived:employer4_tin", "derived:employer4_{n}_tin"),
    ("derived:amount_sched1_4c", "derived:amount_sched1_4_{n}c"),
    ("derived:amount_sched1_4d", "derived:amount_sched1_4_{n}d"),
    ("derived:amount_sched1_4e", "derived:amount_sched1_4_{n}e"),
];

const FORM_1707_SCHEDULE_2: &[(&str, &str)] = &[
    (
        "frm1707:txtPg2P4Sch2NameOfCorpStock4",
        "frm1707:txtPg2Pt4S2_{n}Col1",
    ),
    (
        "frm1707:txtPg2P4Sch2NoOfShares4",
        "frm1707:txtPg2Pt4S2_{n}Col2",
    ),
    (
        "frm1707:txtPg2P4Sch2StockCertNo4",
        "frm1707:txtPg2Pt4S2_{n}Col3",
    ),
    (
        "frm1707:txtPg2P4Sch2TaxBaseSellPrice4",
        "frm1707:txtPg2Pt4S2_{n}Col4",
    ),
];

const FORM_1707_SCHEDULE_3: &[(&str, &str)] = &[
    (
        "frm1707:txtPg2P4Sch3Particulars4",
        "frm1707:txtPg2Pt4S3_{n}Col1",
    ),
    ("frm1707:txtPg2P4Sch3Amount4", "frm1707:txtPg2Pt4S3_{n}Col2"),
];

const FORM_1707A_SCHEDULE_1: &[(&str, &str)] = &[
    (
        "frm1707Av2021:txtS1C1DateOfTransactionI4",
        "frm1707Av2021:txtS1C1DateOfTransaction_{n}",
    ),
    (
        "frm1707Av2021:txtS1C2NameOfCorporateStockI4",
        "frm1707Av2021:txtS1C2NameOfCorporateStock_{n}",
    ),
    (
        "frm1707Av2021:txtS1C3SellingPriceI4",
        "frm1707Av2021:txtS1C3SellingPrice_{n}",
    ),
    (
        "frm1707Av2021:txtS1C4CostI4",
        "frm1707Av2021:txtS1C4Cost_{n}",
    ),
    (
        "frm1707Av2021:txtS1C5CapitalGainsI4",
        "frm1707Av2021:txtS1C5CapitalGains_{n}",
    ),
    (
        "frm1707Av2021:txtS1C6TaxPaidI4",
        "frm1707Av2021:txtS1C6TaxPaid_{n}",
    ),
];

const FORM_1707A_SCHEDULE_2: &[(&str, &str)] = &[
    (
        "frm1707Av2021:txtS2C1DateOfTransactionI4",
        "frm1707Av2021:txtS2C1DateOfTransaction_{n}",
    ),
    (
        "frm1707Av2021:txtS2C2NameOfCorporateStockI4",
        "frm1707Av2021:txtS2C2NameOfCorporateStock_{n}",
    ),
    (
        "frm1707Av2021:txtS2C3SellingPriceI4",
        "frm1707Av2021:txtS2C3SellingPrice_{n}",
    ),
    (
        "frm1707Av2021:txtS2C4CostI4",
        "frm1707Av2021:txtS2C4Cost_{n}",
    ),
    (
        "frm1707Av2021:txtS2C5CapitalLossI4",
        "frm1707Av2021:txtS2C5CapitalLoss_{n}",
    ),
];

/// Every schedule with added rows, form by form.
pub const ADDED_ROWS: &[AddedRows] = &[
    AddedRows {
        form_code: "1700",
        slug: "1700-2018",
        heading: "Schedule 1",
        rows: "employers",
        printed_rows: 4,
        anchor: "4",
        anchor_locked: false,
        boxes: FORM_1700_SCHEDULE_1,
        print_cells: FORM_1700_SCHEDULE_1_PRINT,
    },
    AddedRows {
        form_code: "1707",
        slug: "1707-2021",
        heading: "Schedule 2",
        rows: "shares",
        printed_rows: 4,
        anchor: "D",
        anchor_locked: false,
        boxes: FORM_1707_SCHEDULE_2,
        print_cells: FORM_1707_SCHEDULE_2,
    },
    AddedRows {
        form_code: "1707",
        slug: "1707-2021",
        heading: "Schedule 3",
        rows: "expenses",
        printed_rows: 4,
        anchor: "D",
        anchor_locked: false,
        boxes: FORM_1707_SCHEDULE_3,
        print_cells: FORM_1707_SCHEDULE_3,
    },
    AddedRows {
        form_code: "1707A",
        slug: "1707a-2021",
        heading: "Schedule 1",
        rows: "gains",
        printed_rows: 4,
        anchor: "4",
        anchor_locked: true,
        boxes: FORM_1707A_SCHEDULE_1,
        print_cells: FORM_1707A_SCHEDULE_1,
    },
    AddedRows {
        form_code: "1707A",
        slug: "1707a-2021",
        heading: "Schedule 2",
        rows: "losses",
        printed_rows: 4,
        anchor: "4",
        anchor_locked: true,
        boxes: FORM_1707A_SCHEDULE_2,
        print_cells: FORM_1707A_SCHEDULE_2,
    },
];

#[cfg(test)]
mod tests {
    use std::collections::{BTreeMap, BTreeSet};

    use super::*;
    use crate::continuation::POPUP_SCHEDULES;
    use crate::model::{FormPageData, SheetData};

    /// The print key of every keyed cell of a sheet, by cell id: its own key,
    /// else the writer join that targets it.
    fn cell_keys(data: &SheetData) -> BTreeMap<String, String> {
        let cells = &data.writer_cells;
        let mut keys = BTreeMap::new();
        for join in &cells.joins {
            for id in &join.html_ids {
                keys.insert(id.clone(), join.writer_key.clone());
            }
        }
        for join in &cells.money_joins {
            for money in &join.cells {
                for id in [
                    Some(&money.peso_html_id),
                    money.cent_html_id.as_ref(),
                    money.decimal_html_id.as_ref(),
                ]
                .into_iter()
                .flatten()
                {
                    keys.insert(id.clone(), join.writer_key.clone());
                }
            }
        }
        for join in &cells.peso_joins {
            for id in &join.html_ids {
                keys.insert(id.clone(), join.writer_key.clone());
            }
        }
        for join in &cells.date_joins {
            for id in [
                Some(&join.mm_html_id),
                join.dd_html_id.as_ref(),
                Some(&join.yyyy_html_id),
            ]
            .into_iter()
            .flatten()
            {
                keys.insert(id.clone(), join.writer_key.clone());
            }
        }
        for join in &cells.xbox_joins {
            for id in &join.html_ids {
                keys.insert(id.clone(), join.writer_key.clone());
            }
        }
        for page in pages(data) {
            for cell in &page.cells {
                if !cell.writer_key.is_empty() {
                    keys.insert(cell.id.clone(), cell.writer_key.clone());
                }
            }
        }
        keys
    }

    fn pages(data: &SheetData) -> impl Iterator<Item = &FormPageData> {
        data.papers.iter().flat_map(|paper| paper.pages.iter())
    }

    /// Every column the continuation registry lists for a schedule with added
    /// rows is one of its added rows' boxes, on screen or in print.
    #[test]
    fn every_registry_column_is_an_added_row_box() {
        for rows in ADDED_ROWS {
            let entry = POPUP_SCHEDULES
                .iter()
                .find(|entry| entry.slug == rows.slug && entry.heading == rows.heading)
                .unwrap_or_else(|| panic!("{} {}: no registry entry", rows.slug, rows.heading));
            assert_eq!(
                entry.printed_capacity, rows.printed_rows,
                "{} {}",
                rows.slug, rows.heading
            );
            assert_eq!(
                entry.row_num_base + 1,
                rows.printed_rows,
                "{} {}: added row 1 is the anchor's row",
                rows.slug,
                rows.heading
            );
            let boxes: BTreeSet<&str> = rows
                .boxes
                .iter()
                .chain(rows.print_cells)
                .map(|(_, added)| *added)
                .collect();
            for column in entry.columns {
                assert!(
                    boxes.contains(column.key_template),
                    "{} {}: {} is no added row box",
                    rows.slug,
                    rows.heading,
                    column.key_template
                );
            }
        }
    }

    /// Every anchor print key is printed on its sheet, and every keyed cell
    /// beside the anchor's cells (its middle within one of their rows, inside
    /// the table) is one of them: the whole anchor row is mapped.
    #[test]
    fn every_anchor_row_cell_is_mapped() {
        for rows in ADDED_ROWS {
            let data = crate::embedded_sheet(rows.slug).expect("embedded sheet");
            let keys = cell_keys(&data);
            let anchor: BTreeSet<&str> = rows.print_cells.iter().map(|(key, _)| *key).collect();
            for key in &anchor {
                assert!(
                    keys.values().any(|printed| printed == key),
                    "{} {}: {key} prints nowhere",
                    rows.slug,
                    rows.heading
                );
            }
            for page in pages(&data) {
                let mapped: Vec<_> = page
                    .cells
                    .iter()
                    .filter(|cell| {
                        keys.get(&cell.id)
                            .is_some_and(|key| anchor.contains(key.as_str()))
                    })
                    .collect();
                let Some(left) = mapped.iter().map(|cell| cell.x).reduce(f64::min) else {
                    continue;
                };
                let right = mapped
                    .iter()
                    .map(|cell| cell.x + cell.w)
                    .fold(f64::MIN, f64::max);
                for cell in &page.cells {
                    let Some(key) = keys.get(&cell.id) else {
                        continue;
                    };
                    let middle = cell.y + cell.h / 2.0;
                    let beside = mapped
                        .iter()
                        .any(|row| middle > row.y && middle < row.y + row.h);
                    let inside = cell.x >= left - 0.5 && cell.x + cell.w <= right + 0.5;
                    assert!(
                        !(beside && inside) || anchor.contains(key.as_str()),
                        "{} {}: {} ({key}) sits in the anchor row unmapped",
                        rows.slug,
                        rows.heading,
                        cell.id
                    );
                }
            }
        }
    }

    #[test]
    fn an_added_row_prints_under_its_anchor() {
        let rows = added_rows("1700").next().expect("1700 Schedule 1");
        assert_eq!(rows.number(2), "4.2");
        assert_eq!(
            added_key(rows.print_cells[4].1, 2),
            "derived:employer4_2_tin"
        );
        assert_eq!(added_rows_on_sheet("1707a-2021").count(), 2);
        let shares = added_rows("1707").next().expect("1707 Schedule 2");
        assert_eq!(shares.number(1), "D.1");
    }
}
