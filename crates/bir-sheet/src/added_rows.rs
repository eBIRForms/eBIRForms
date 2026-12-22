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
    /// The draft's array of the schedule's rows; empty when the screen
    /// keeps them in the form's own popup (an entry for the print only).
    pub rows: &'static str,
    /// The rows the form prints; the last of them is the anchor.
    pub printed_rows: usize,
    /// The anchor row's printed number or letter.
    pub anchor: &'static str,
    /// What added row `n` is numbered under: `{number}.{n}` (1700's 4.1,
    /// 1707's D.1, 1702-EX line i's 17.1).
    pub number: &'static str,
    /// Whether the form's popup starts with the anchor's own row: one row
    /// prints on the anchor alone, and from two on the anchor prints OTHERS
    /// with their subtotal and every popup row prints under it.
    pub seeded: bool,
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
        format!("{}.{n}", self.number)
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

/// The number 1701-A Part IV.B's added rows print under. The official popup
/// prints `42.{n}` there too, copied from Part IV.A's; the paper numbers
/// them under Item 51. Set to "42" to follow the official popup.
const FORM_1701A_PART_IV_B_NUMBER: &str = "51";

const FORM_1701A_PART_IV_A: &[(&str, &str)] = &[
    ("frm1701A:txt42Desc", "frm1701A:txtmodalPartIVADesc_{n}C1"),
    ("derived:amount_42A", "derived:amount:txtmodalPartIVA_{n}C2"),
    ("derived:amount_42B", "derived:amount:txtmodalPartIVA_{n}C3"),
];

const FORM_1701A_PART_IV_B: &[(&str, &str)] = &[
    ("frm1701A:txt51Desc", "frm1701A:txtmodalPartIVBDesc_{n}C1"),
    ("derived:amount_51A", "derived:amount:txtmodalPartIVB_{n}C2"),
    ("derived:amount_51B", "derived:amount:txtmodalPartIVB_{n}C3"),
];

/// 1702-EX prints its amounts in whole pesos from the print map's derived
/// keys (bir-core `Form1702EXDraft::to_print_field_map`).
const FORM_1702EX_SCHEDULE_1_ITEM_17: &[(&str, &str)] = &[
    (
        "frm1702EX:txtPg3Pt6I17OthersIDesc",
        "frm1702EX:txtPg3Pt6S1I17_{n}Col1",
    ),
    (
        "derived:amount:txtPg3Pt6I17OthersIAmt",
        "derived:amount:txtPg3Pt6S1I17_{n}Col2",
    ),
];

const FORM_1702EX_SCHEDULE_2: &[(&str, &str)] = &[
    (
        "frm1702EX:txtPg3Pt6S2I4Description",
        "frm1702EX:txtPg3Pt6S2I4_{n}Col1",
    ),
    (
        "frm1702EX:txtPg3Pt6S2I4LegalBasis",
        "frm1702EX:txtPg3Pt6S2I4_{n}Col2",
    ),
    (
        "derived:amount:txtPg3Pt6S2I4Amount",
        "derived:amount:txtPg3Pt6S2I4_{n}Col3",
    ),
];

const FORM_1702EX_SCHEDULE_3_ITEM_3: &[(&str, &str)] = &[
    (
        "frm1702EX:txtPg3Pt6S3I3NonDeductExpenseOtherIncomeDesc",
        "frm1702EX:txtPg3Pt6S3I3_{n}Col1",
    ),
    (
        "derived:amount:txtPg3Pt6S3I3NonDeductExpenseOtherIncomeAmt",
        "derived:amount:txtPg3Pt6S3I3_{n}Col2",
    ),
];

const FORM_1702EX_SCHEDULE_3_ITEM_6: &[(&str, &str)] = &[
    (
        "frm1702EX:txtPg3Pt6S3I6NonTaxIncomeAndIncomeSubjectToFinTaxDesc",
        "frm1702EX:txtPg3Pt6S3I6_{n}Col1",
    ),
    (
        "derived:amount:txtPg3Pt6S3I6NonTaxIncomeAndIncomeSubjectToFinTaxAmt",
        "derived:amount:txtPg3Pt6S3I6_{n}Col2",
    ),
];

const FORM_1702EX_SCHEDULE_3_ITEM_8: &[(&str, &str)] = &[
    (
        "frm1702EX:txtPg3Pt6S3I8SpecialDeductDesc",
        "frm1702EX:txtPg3Pt6S3I8_{n}Col1",
    ),
    (
        "derived:amount:txtPg3Pt6S3I8SpecialDeductAmt",
        "derived:amount:txtPg3Pt6S3I8_{n}Col2",
    ),
];

/// 1702-MX Schedule 6 prints its rows' description, legal basis and four
/// amounts.
const FORM_1702MX_SCHEDULE_6: &[(&str, &str)] = &[
    (
        "frm1702MX:txtPg3Sc6I4description",
        "frm1702MX:txtPg6Sc6_{n}Col1",
    ),
    ("frm1702MX:txtPg3Sc6I4legal", "frm1702MX:txtPg6Sc6_{n}Col2"),
    ("frm1702MX:txtPg3Sc6I4CA", "frm1702MX:txtPg6Sc6_{n}Col3"),
    ("frm1702MX:txtPg3Sc6I4CB", "frm1702MX:txtPg6Sc6_{n}Col4"),
    ("frm1702MX:txtPg3Sc6I4CC", "frm1702MX:txtPg6Sc6_{n}Col5"),
    ("frm1702MX:txtPg3Sc6I4CD", "frm1702MX:txtPg6Sc6_{n}Col6"),
];

const FORM_1702RT_PART_IV_ITEM_54: &[(&str, &str)] = &[
    ("frm1702RT:txtPg2Pt4I54C1", "frm1702RT:txtPg2Pt4I54.{n}C1"),
    ("frm1702RT:txtPg2Pt4I54C2", "frm1702RT:txtPg2Pt4I54.{n}C2"),
];

const FORM_1702RT_SCHEDULE_I_ITEM_17I: &[(&str, &str)] = &[
    ("frm1702RT:txtPg3Sc1I17iC1", "frm1702RT:txtPg3Sc1I17i.{n}C1"),
    ("frm1702RT:txtPg3Sc1I17iC2", "frm1702RT:txtPg3Sc1I17i.{n}C2"),
];

const FORM_1702RT_SCHEDULE_II: &[(&str, &str)] = &[
    ("frm1702RT:txtPg3Sc2I4C1", "frm1702RT:txtPg3Sc2I4.{n}C1"),
    ("frm1702RT:txtPg3Sc2I4C2", "frm1702RT:txtPg3Sc2I4.{n}C2"),
    ("frm1702RT:txtPg3Sc2I4C3", "frm1702RT:txtPg3Sc2I4.{n}C3"),
];

const FORM_1702RT_SCHEDULE_V_ITEM_3: &[(&str, &str)] = &[
    ("frm1702RT:txtPg4Sc5I3C1", "frm1702RT:txtPg4Sc5I3.{n}C1"),
    ("frm1702RT:txtPg4Sc5I3C2", "frm1702RT:txtPg4Sc5I3.{n}C2"),
];

const FORM_1702RT_SCHEDULE_V_ITEM_6: &[(&str, &str)] = &[
    ("frm1702RT:txtPg4Sc5I6C1", "frm1702RT:txtPg4Sc5I6.{n}C1"),
    ("frm1702RT:txtPg4Sc5I6C2", "frm1702RT:txtPg4Sc5I6.{n}C2"),
];

const FORM_1702RT_SCHEDULE_V_ITEM_8: &[(&str, &str)] = &[
    ("frm1702RT:txtPg4Sc5I8C1", "frm1702RT:txtPg4Sc5I8.{n}C1"),
    ("frm1702RT:txtPg4Sc5I8C2", "frm1702RT:txtPg4Sc5I8.{n}C2"),
];

/// 2552 Part V's popup (its rows 5.1, 5.2, … from the fifth on): the row's
/// columns (a) to (c) in the schedule's upper half, (d) to (h) in its lower.
const FORM_2552_SCHEDULE_1: &[(&str, &str)] = &[
    (
        "frm2552:txtPg2Pt5Sch1Date5",
        "frm2552:txtPg2Pt5Sch1_{n}Col1",
    ),
    (
        "frm2552:txtPg2Pt5Sch1Seller5",
        "frm2552:txtPg2Pt5Sch1_{n}Col2",
    ),
    (
        "frm2552:txtPg2Pt5Sch1Buyer5",
        "frm2552:txtPg2Pt5Sch1_{n}Col3",
    ),
    (
        "frm2552:txtPg2Pt5Sch1Corp5",
        "frm2552:txtPg2Pt5Sch1_{n}Col4",
    ),
    (
        "frm2552:txtPg2Pt5Sch1NumShares5",
        "frm2552:txtPg2Pt5Sch1_{n}Col5",
    ),
    (
        "frm2552:txtPg2Pt5Sch1TaxBase5",
        "frm2552:txtPg2Pt5Sch1_{n}Col6",
    ),
    (
        "frm2552:txtPg2Pt5Sch1TaxRate5",
        "frm2552:txtPg2Pt5Sch1_{n}Col7",
    ),
    (
        "frm2552:txtPg2Pt5Sch1TaxDue5",
        "frm2552:txtPg2Pt5Sch1_{n}Col8",
    ),
];

const FORM_2552_SCHEDULE_2: &[(&str, &str)] = &[
    (
        "frm2552:txtPg2Pt5Sch2Date5",
        "frm2552:txtPg2Pt5Sch2_{n}Col1",
    ),
    (
        "frm2552:txtPg2Pt5Sch2Seller5",
        "frm2552:txtPg2Pt5Sch2_{n}Col2",
    ),
    (
        "frm2552:txtPg2Pt5Sch2Buyer5",
        "frm2552:txtPg2Pt5Sch2_{n}Col3",
    ),
    (
        "frm2552:txtPg2Pt5Sch2Corp5",
        "frm2552:txtPg2Pt5Sch2_{n}Col4",
    ),
    (
        "frm2552:txtPg2Pt5Sch2NumShares5",
        "frm2552:txtPg2Pt5Sch2_{n}Col5",
    ),
    (
        "frm2552:txtPg2Pt5Sch2TaxBase5",
        "frm2552:txtPg2Pt5Sch2_{n}Col6",
    ),
    (
        "frm2552:txtPg2Pt5Sch2TaxRate5",
        "frm2552:txtPg2Pt5Sch2_{n}Col7",
    ),
    (
        "frm2552:txtPg2Pt5Sch2TaxDue5",
        "frm2552:txtPg2Pt5Sch2_{n}Col8",
    ),
];

const FORM_2552_SCHEDULE_3: &[(&str, &str)] = &[
    (
        "frm2552:txtPg2Pt5Sch3Date5",
        "frm2552:txtPg2Pt5Sch3_{n}Col1",
    ),
    (
        "frm2552:txtPg2Pt5Sch3Seller5",
        "frm2552:txtPg2Pt5Sch3_{n}Col2",
    ),
    (
        "frm2552:txtPg2Pt5Sch3Buyer5",
        "frm2552:txtPg2Pt5Sch3_{n}Col3",
    ),
    (
        "frm2552:txtPg2Pt5Sch3Corp5",
        "frm2552:txtPg2Pt5Sch3_{n}Col4",
    ),
    (
        "frm2552:txtPg2Pt5Sch3NumShares5",
        "frm2552:txtPg2Pt5Sch3_{n}Col5",
    ),
    (
        "frm2552:txtPg2Pt5Sch3TaxBase5",
        "frm2552:txtPg2Pt5Sch3_{n}Col6",
    ),
    (
        "frm2552:txtPg2Pt5Sch3TaxRate5",
        "frm2552:txtPg2Pt5Sch3_{n}Col7",
    ),
    (
        "frm2552:txtPg2Pt5Sch3TaxDue5",
        "frm2552:txtPg2Pt5Sch3_{n}Col8",
    ),
];

/// 2550-Q's "Others (Specify)" items: their popup's rows print from the
/// print map's keys (bir-core `Form2550QDraft::to_print_field_map`), counted
/// from 1.
const FORM_2550Q_ITEM_19: &[(&str, &str)] = &[
    (
        "frm2550qv2024:addSpecifyNo19",
        "derived:item19_{n}_description",
    ),
    (
        "frm2550qv2024:otherCreditsNo19",
        "derived:item19_{n}_amount",
    ),
];

const FORM_2550Q_ITEM_42: &[(&str, &str)] = &[
    (
        "frm2550qv2024:addSpecifyNo42",
        "derived:item42_{n}_description",
    ),
    ("frm2550qv2024:otherSpecify42", "derived:item42_{n}_amount"),
];

/// The popup files a row's purchases (column A) only: its input tax (column
/// B) has no value to print.
const FORM_2550Q_ITEM_47: &[(&str, &str)] = &[
    (
        "frm2550qv2024:addSpecifyNo47",
        "derived:item47_{n}_description",
    ),
    ("frm2550qv2024:otherSpecify47", "derived:item47_{n}_amount"),
    ("otherSpecify47B", "derived:item47_{n}_input_tax"),
];

const FORM_2550Q_ITEM_56: &[(&str, &str)] = &[
    (
        "frm2550qv2024:addSpecifyNo56",
        "derived:item56_{n}_description",
    ),
    ("frm2550qv2024:otherSpecify56", "derived:item56_{n}_amount"),
];

/// A form popup's table, printed only: `(form, sheet, heading, printed rows,
/// anchor label, number, anchor cells)`.
const fn popup(
    form_code: &'static str,
    slug: &'static str,
    heading: &'static str,
    printed_rows: usize,
    anchor: &'static str,
    number: &'static str,
    print_cells: &'static [(&'static str, &'static str)],
) -> AddedRows {
    AddedRows {
        form_code,
        slug,
        heading,
        rows: "",
        printed_rows,
        anchor,
        number,
        seeded: true,
        anchor_locked: false,
        boxes: &[],
        print_cells,
    }
}

/// Every schedule with added rows, form by form.
pub const ADDED_ROWS: &[AddedRows] = &[
    AddedRows {
        form_code: "1700",
        slug: "1700-2018",
        heading: "Schedule 1",
        rows: "employers",
        printed_rows: 4,
        anchor: "4",
        number: "4",
        seeded: false,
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
        number: "D",
        seeded: false,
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
        number: "D",
        seeded: false,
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
        number: "4",
        seeded: false,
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
        number: "4",
        seeded: false,
        anchor_locked: true,
        boxes: FORM_1707A_SCHEDULE_2,
        print_cells: FORM_1707A_SCHEDULE_2,
    },
    popup(
        "1701A",
        "1701a-2018",
        "Part IV-A Other Non-Operating Income",
        2,
        "42",
        "42",
        FORM_1701A_PART_IV_A,
    ),
    popup(
        "1701A",
        "1701a-2018",
        "Part IV-B Other Non-Operating Income",
        2,
        "51",
        FORM_1701A_PART_IV_B_NUMBER,
        FORM_1701A_PART_IV_B,
    ),
    popup(
        "1702EX",
        "1702ex-2018",
        "Schedule 1 Item 17",
        6,
        "i",
        "17",
        FORM_1702EX_SCHEDULE_1_ITEM_17,
    ),
    popup(
        "1702EX",
        "1702ex-2018",
        "Schedule 2",
        4,
        "4",
        "4",
        FORM_1702EX_SCHEDULE_2,
    ),
    popup(
        "1702EX",
        "1702ex-2018",
        "Schedule 3 Item 3",
        2,
        "3",
        "3",
        FORM_1702EX_SCHEDULE_3_ITEM_3,
    ),
    popup(
        "1702EX",
        "1702ex-2018",
        "Schedule 3 Item 6",
        2,
        "6",
        "6",
        FORM_1702EX_SCHEDULE_3_ITEM_6,
    ),
    popup(
        "1702EX",
        "1702ex-2018",
        "Schedule 3 Item 8",
        2,
        "8",
        "8",
        FORM_1702EX_SCHEDULE_3_ITEM_8,
    ),
    popup(
        "1702MX",
        "1702mx-2018c",
        "Schedule 6",
        4,
        "4",
        "4",
        FORM_1702MX_SCHEDULE_6,
    ),
    popup(
        "1702RT",
        "1702rt-2018c",
        "Part IV Item 54",
        2,
        "54",
        "54",
        FORM_1702RT_PART_IV_ITEM_54,
    ),
    popup(
        "1702RT",
        "1702rt-2018c",
        "Schedule I Item 17i",
        6,
        "i",
        "i",
        FORM_1702RT_SCHEDULE_I_ITEM_17I,
    ),
    popup(
        "1702RT",
        "1702rt-2018c",
        "Schedule II",
        4,
        "4",
        "4",
        FORM_1702RT_SCHEDULE_II,
    ),
    popup(
        "1702RT",
        "1702rt-2018c",
        "Schedule V Item 3",
        2,
        "3",
        "3",
        FORM_1702RT_SCHEDULE_V_ITEM_3,
    ),
    popup(
        "1702RT",
        "1702rt-2018c",
        "Schedule V Item 6",
        2,
        "6",
        "6",
        FORM_1702RT_SCHEDULE_V_ITEM_6,
    ),
    popup(
        "1702RT",
        "1702rt-2018c",
        "Schedule V Item 8",
        2,
        "8",
        "8",
        FORM_1702RT_SCHEDULE_V_ITEM_8,
    ),
    popup(
        "2552",
        "2552-2018",
        "Part V Schedule 1",
        5,
        "5",
        "5",
        FORM_2552_SCHEDULE_1,
    ),
    popup(
        "2552",
        "2552-2018",
        "Part V Schedule 2",
        5,
        "5",
        "5",
        FORM_2552_SCHEDULE_2,
    ),
    popup(
        "2552",
        "2552-2018",
        "Part V Schedule 3",
        5,
        "5",
        "5",
        FORM_2552_SCHEDULE_3,
    ),
    popup(
        "2550Q",
        "2550q-2024",
        "Item 19",
        1,
        "19",
        "19",
        FORM_2550Q_ITEM_19,
    ),
    popup(
        "2550Q",
        "2550q-2024",
        "Item 42",
        1,
        "42",
        "42",
        FORM_2550Q_ITEM_42,
    ),
    popup(
        "2550Q",
        "2550q-2024",
        "Item 47",
        1,
        "47",
        "47",
        FORM_2550Q_ITEM_47,
    ),
    popup(
        "2550Q",
        "2550q-2024",
        "Item 56",
        1,
        "56",
        "56",
        FORM_2550Q_ITEM_56,
    ),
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
            let Some(entry) = POPUP_SCHEDULES
                .iter()
                .find(|entry| entry.slug == rows.slug && entry.heading == rows.heading)
            else {
                // 2552's and 2550-Q's popups never printed on an extra sheet.
                assert!(
                    matches!(rows.slug, "2552-2018" | "2550q-2024"),
                    "{} {}: no registry entry",
                    rows.slug,
                    rows.heading
                );
                continue;
            };
            assert_eq!(
                entry.printed_capacity, rows.printed_rows,
                "{} {}",
                rows.slug, rows.heading
            );
            // A popup's rows are numbered under the item, whatever the
            // registry counts (1702-EX's line i holds Item 17's popup).
            assert!(
                rows.seeded || entry.row_num_base + 1 == rows.printed_rows,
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
            // An amount may print through the print map's whole-peso key.
            let printed = |template: &str| {
                boxes.contains(template)
                    || template.split_once(':').is_some_and(|(_, control)| {
                        boxes.contains(format!("derived:amount:{control}").as_str())
                    })
            };
            for column in entry.columns {
                assert!(
                    printed(column.key_template),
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
        let item_17 = added_rows("1702EX").next().expect("1702-EX Schedule 1");
        assert_eq!(
            (item_17.anchor, item_17.number(2)),
            ("i", "17.2".to_owned())
        );
        let part_iv_b = added_rows("1701A").nth(1).expect("1701-A Part IV.B");
        assert_eq!(part_iv_b.number(1), "51.1");
    }
}
