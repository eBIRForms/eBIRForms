use bir_core::TaxpayerProfile;
use bir_core::forms::form_1604c::Form1604cDraft;
use bir_core::forms::form_1604e::Form1604eDraft;
use bir_core::forms::form_1606::{Form1606Draft, Form1606PropertyClass, Form1606Transaction};
use bir_core::forms::form_1701::{
    Form1701Atc, Form1701CivilStatus, Form1701Draft, Form1701EmployerRow,
    Form1701JointFilingStatus, Form1701Party,
};
use bir_core::forms::form_1701ms::Form1701MsDraft;
use bir_core::forms::form_1702mx::{Form1702MXDeductionMethod, Form1702MXDraft, WholePeso};
use bir_core::forms::form_1702rt::Form1702RTDraft;
use bir_core::forms::form_1706::{Form1706Draft, Form1706PropertyClass, Form1706TransactionType};
use bir_core::forms::form_1707a::Form1707ADraft;
use bir_core::forms::form_1800::{
    Form1800Donee, Form1800Draft, Form1800PersonalProperty, Form1800RealProperty,
};
use bir_core::forms::form_1801::{
    Form1801Draft, Form1801Particular, Form1801RealProperty, Form1801Split,
};
use bir_core::forms::form_2200a::Form2200ADraft;
use bir_core::forms::form_2200s::{
    Form2200SBeverageRow, Form2200SDraft, Form2200SManner, Form2200SOtherRow,
};
use bir_core::forms::form_2550m::{Form2550MAllocation, Form2550MDraft, Form2550MTaxRelief};
use bir_core::forms::form_2550q::Form2550QDraft;
use bir_core::forms::queueable::QueueableForm;
mod support;

use std::collections::BTreeMap;

use bir_sheet::RuleData;
use serde_json::json;
use support::{
    fill_sheet as filled_document, input_value, printed_cell, printed_slots, sheet_data,
};

/// The signed number an amount cell prints: commas dropped, `(123)` and
/// `-123` both negative. Amounts compare as numbers so the sheet's own way of
/// showing a negative (parentheses on 1702MX) and its thousands separators
/// pass, while a lost sign or digit fails.
fn amount(printed: &str) -> Option<i64> {
    let t = printed.trim().replace(',', "");
    let (negative, digits) = match t.strip_prefix('(').and_then(|v| v.strip_suffix(')')) {
        Some(inner) => (true, inner.to_string()),
        None => match t.strip_prefix('-') {
            Some(rest) => (true, rest.to_string()),
            None => (false, t.clone()),
        },
    };
    let magnitude: i64 = digits.parse().ok()?;
    Some(if negative { -magnitude } else { magnitude })
}

fn demo_profile() -> TaxpayerProfile {
    serde_json::from_value(json!({
        "id": null,
        "tin": { "segment1": "000", "segment2": "123", "segment3": "453", "branch": "00000" },
        "rdo_code": "044",
        "full_name": "SANTOS, JUANA",
        "registered_address": "123 RIZAL AVE, MAKATI CITY",
        "zip_code": "1200",
        "phone": "09171234567",
        "email": "juana.santos@example.test",
        "line_of_business": "SERVICES",
        "default_form_type": "2551Q"
    }))
    .unwrap()
}

#[test]
fn form_1801_prints_item5_tin_items_16_and_24_and_specify_boxes() {
    let profile = demo_profile();
    let mut d = Form1801Draft::new_from_profile(&profile, 2025, 1);
    d.death_month = 2;
    d.death_day = 14;
    d.death_year = 2025;
    d.administrator_name = "SANTOS, JUANITO".into();
    d.administrator_tin = "000456789".into();
    d.administrator_branch_code = "00001".into();
    d.real_properties.push(Form1801RealProperty {
        title_number: "TCT-1001".into(),
        tax_declaration_number: "TD-2001".into(),
        location: "MAKATI CITY".into(),
        lot_or_improvement: "LOT".into(),
        area: "500 SQM".into(),
        classification: "RESIDENTIAL".into(),
        fmv_per_tax_declaration: "150000000.25".into(),
        fmv_per_zonal_value: "210345678.55".into(),
        value: Form1801Split {
            exclusive: 210_345_678.55,
            conjugal: 140_234_567.35,
        },
    });
    d.other_personal.push(Form1801Particular {
        particulars: "TIME DEPOSIT ACCOUNT".into(),
        value: Form1801Split {
            exclusive: 12_345_678.40,
            conjugal: 24_680_135.20,
        },
    });
    d.ordinary_deductions.claims_against_estate = Form1801Split {
        exclusive: 5_100_000.15,
        conjugal: 3_200_000.25,
    };
    d.ordinary_deductions.others_description = "COURT-APPROVED FUNERAL CLAIMS".into();
    d.ordinary_deductions.others = Form1801Split {
        exclusive: 1_250_000.50,
        conjugal: 750_000.25,
    };
    d.other_special_deduction_description = "SPECIAL TREATY ALLOWANCE".into();
    d.other_special_deduction = 4_500_000.75;
    // Keep this print fixture independent of the wall clock: the return's
    // death date would otherwise accrue penalties after its one-year due date.
    d.penalty.penalty_overrides.surcharge = Some(0.0);
    d.penalty.penalty_overrides.interest = Some(0.0);
    d.penalty.penalty_overrides.compromise = Some(0.0);
    d.compute();

    let map = d.print_field_map();
    let doc = filled_document("1801-2018", &map).expect("1801-2018 render");

    assert_eq!(printed_cell(&doc, "p1c13").0, "000");
    assert_eq!(printed_cell(&doc, "p1c14").0, "123");
    assert_eq!(printed_cell(&doc, "p1c15").0, "453");
    assert_eq!(printed_cell(&doc, "p1c56").0, "292323706");
    assert_eq!(printed_cell(&doc, "p1c57").0, "57");
    assert_eq!(printed_cell(&doc, "p1c112").0, "17539422");
    assert_eq!(printed_cell(&doc, "p1c114").0, "39");
    assert_eq!(printed_cell(&doc, "p2c259").0, "SPECIAL TREATY ALLOWANCE");
    assert_eq!(
        printed_cell(&doc, "p2c261").0,
        "COURT-APPROVED FUNERAL CLAIMS"
    );
}

#[test]
fn form_1800_prints_item_14_total_net_gifts() {
    let profile = demo_profile();
    let mut d = Form1800Draft::new_from_profile(&profile, 2025, 1);
    d.donation_month = 3;
    d.donation_day = 15;
    d.donation_year = 2025;
    d.donees.push(Form1800Donee {
        name: "SANTOS, PEDRO".into(),
        tin: "00098765400000".into(),
    });
    d.personal_properties.push(Form1800PersonalProperty {
        particulars: "CASH GIFT SAVINGS".into(),
        fair_market_value: 123_456_789.45,
    });
    d.real_properties.push(Form1800RealProperty {
        title_number: "TCT-9001".into(),
        tax_declaration_number: "TD-8001".into(),
        location: "MAKATI CITY".into(),
        lot_or_improvement: "LOT".into(),
        classification: "RESIDENTIAL".into(),
        area: "300 SQM".into(),
        fmv_per_tax_declaration: "85000000.00".into(),
        fmv_per_zonal_value: "110222333.50".into(),
        fair_market_value: 110_222_333.50,
    });
    d.compute();

    let map = d.print_field_map();
    let doc = filled_document("1800-2018", &map).expect("1800-2018 render");

    assert_eq!(printed_cell(&doc, "p1c62").0, "233429122");
    assert_eq!(printed_cell(&doc, "p1c64").0, "95");
    assert_eq!(printed_cell(&doc, "p1c70").0, "14005747");
    assert_eq!(printed_cell(&doc, "p1c72").0, "38");
}

#[test]
fn form_1701_prints_schedule1_employer_names_and_tins() {
    let profile = demo_profile();
    let mut d = Form1701Draft::new_from_profile(&profile, 2025, 12);
    d.civil_status = Some(Form1701CivilStatus::Married);
    d.spouse_has_income = Some(true);
    d.joint_filing_status = Some(Form1701JointFilingStatus::Joint);
    d.spouse.name = "SANTOS, JUANITO".into();
    d.spouse.tin = "00045678900000".into();
    d.spouse_rdo_code = "044".into();
    // Schedule 1 exists for a compensation-income column. The spouse column
    // exists only on a joint return; without these answers the official
    // disable handlers correctly clear a spouse employer row.
    d.atc = Some(Form1701Atc::Ii011);
    d.joint_filing_status = Some(Form1701JointFilingStatus::Joint);
    d.spouse.atc = Some(Form1701Atc::Ii011);
    d.employers[0] = Form1701EmployerRow {
        owner: Some(Form1701Party::Taxpayer),
        employer_name: "ACME PACIFIC HOLDINGS CORPORATION PHILIPPINES".into(),
        employer_tin: "00077788800001".into(),
        compensation_income: Some(125_456_789.45),
        tax_withheld: Some(31_234_567.89),
    };
    d.employers[1] = Form1701EmployerRow {
        owner: Some(Form1701Party::Spouse),
        employer_name: "MANILA GLOBAL ENTERPRISES INCORPORATED".into(),
        employer_tin: "00099911100002".into(),
        compensation_income: Some(110_222_333.50),
        tax_withheld: Some(25_111_222.25),
    };
    d.compute();

    let map = d.print_field_map();
    let doc = filled_document("1701-2018", &map).expect("1701-2018 render");

    assert_eq!(input_value(&doc, "p2c54-i0"), "X");
    assert_eq!(
        printed_cell(&doc, "p2c55").0,
        "ACME PACIFIC HOLDINGS CORPORATION"
    );
    assert_eq!(printed_cell(&doc, "p2c56").0, "PHILIPPINES");
    assert_eq!(printed_cell(&doc, "p2c58").0, "00077788800001");

    assert_eq!(input_value(&doc, "p2c59-i1"), "X");
    assert_eq!(printed_cell(&doc, "p2c60").0, "MANILA GLOBAL ENTERPRISES");
    assert_eq!(printed_cell(&doc, "p2c61").0, "INCORPORATED");
    assert_eq!(printed_cell(&doc, "p2c63").0, "00099911100002");

    // Space right at char 35 must not leave a leading space on line 2
    d.employers[0].employer_name = "PHILIPPINE NATIONAL INFRASTRUCTURE CORP".into();
    let doc2 = filled_document("1701-2018", &d.print_field_map()).expect("1701-2018 render");
    assert_eq!(
        printed_cell(&doc2, "p2c55").0,
        "PHILIPPINE NATIONAL INFRASTRUCTURE"
    );
    assert_eq!(printed_cell(&doc2, "p2c56").0, "CORP");
}

#[test]
fn form_1604c_prints_two_digit_year_after_preprinted_20() {
    let profile = demo_profile();
    let d = Form1604cDraft::new_from_profile(&profile, 2025);
    assert_eq!(
        d.to_bir_field_map()
            .get("frm1604c:txtYear")
            .map(String::as_str),
        Some("2025")
    );
    let map = d.to_print_field_map();
    assert_eq!(map.get("frm1604c:txtYear").map(String::as_str), Some("25"));
    let doc = filled_document("1604c-2018", &map).expect("1604c-2018 render");
    assert_eq!(printed_cell(&doc, "p1c4").0, "25");

    // Years outside 2000..=2099 print blank rather than a wrong century after preprinted "20"
    let d1999 = Form1604cDraft::new_from_profile(&profile, 1999);
    let doc1999 = filled_document("1604c-2018", &d1999.to_print_field_map()).unwrap();
    assert_eq!(printed_cell(&doc1999, "p1c4").0, "");
    assert_eq!(d1999.to_bir_field_map()["frm1604c:txtYear"], "1999");
}

#[test]
fn form_1604e_prints_two_digit_year_after_preprinted_20() {
    let profile = demo_profile();
    let d = Form1604eDraft::new_from_profile(&profile, 2025);
    assert_eq!(
        d.to_bir_field_map()
            .get("frm1604e:txtYear")
            .map(String::as_str),
        Some("2025")
    );
    let map = d.to_print_field_map();
    assert_eq!(map.get("frm1604e:txtYear").map(String::as_str), Some("25"));
    let doc = filled_document("1604e-2018", &map).expect("1604e-2018 render");
    assert_eq!(printed_cell(&doc, "p1c4").0, "25");

    // Years outside 2000..=2099 print blank rather than a wrong century after preprinted "20"
    let d1999 = Form1604eDraft::new_from_profile(&profile, 1999);
    let doc1999 = filled_document("1604e-2018", &d1999.to_print_field_map()).unwrap();
    assert_eq!(printed_cell(&doc1999, "p1c4").0, "");
    assert_eq!(d1999.to_bir_field_map()["frm1604e:txtYear"], "1999");
}

#[test]
fn form_1707a_prints_item_12a_tax_relief_specify() {
    let profile = demo_profile();
    let mut d = Form1707ADraft::new_from_profile(&profile, 2025, 12);
    d.tax_relief = Some("PH-US TAX TREATY".to_string());
    d.recompute();

    let map = d.to_print_field_map();
    let doc = filled_document("1707a-2021", &map).expect("1707a-2021 render");
    assert_eq!(printed_cell(&doc, "p1c42").0, "X");
    assert_eq!(printed_cell(&doc, "p1c207").0, "PH-US TAX TREATY");
}

#[test]
fn form_2200a_prints_part_iv_payment_details() {
    let profile = demo_profile();
    let mut d = Form2200ADraft::new_from_profile(&profile, 2025, 3);
    d.day = 15;
    d.payment.cash_bank = "BDO".into();
    d.payment.cash_number = "100201".into();
    d.payment.cash_date = "03/15/2025".into();
    d.payment.cash_amount = "123,456,789.12".into();
    d.payment.check_bank = "BPI".into();
    d.payment.check_number = "200302".into();
    d.payment.check_date = "03/16/2025".into();
    d.payment.check_amount = "234,567,890.34".into();
    d.payment.tax_number = "300403".into();
    d.payment.tax_date = "03/17/2025".into();
    d.payment.tax_amount = "345,678,901.56".into();
    d.payment.others_details = "EPAY".into();
    d.payment.others_bank = "MBTC".into();
    d.payment.others_number = "400504".into();
    d.payment.others_date = "03/18/2025".into();
    d.payment.others_amount = "456,789,012.78".into();
    d.recompute();

    let map = d.to_print_field_map();
    let doc = filled_document("2200a-2020", &map).expect("2200a-2020 render");
    assert_eq!(
        printed_cell(&doc, "p1c108").0,
        "BDO  10020103152025  12345678912"
    );
    assert_eq!(
        printed_cell(&doc, "p1c110").0,
        "BPI  20030203162025  23456789034"
    );
    assert_eq!(
        printed_cell(&doc, "p1c111").0,
        "30040303172025  34567890156"
    );
    assert_eq!(printed_cell(&doc, "p1c113").0, "EPAY");
    assert_eq!(
        printed_cell(&doc, "p1c114").0,
        "MBTC 40050403182025  45678901278"
    );
}

#[test]
fn form_2200s_prints_schedule1_rows_and_part_iii_items() {
    let profile = demo_profile();
    let mut d = Form2200SDraft::new_from_profile(&profile, 2025, 3);
    d.manner = Form2200SManner::ActualRemoval;
    d.beverages.resize(10, Form2200SBeverageRow::default());
    d.balance_carried_over = 1_238.24;
    d.creditable_excise_tax = 1_255.25;
    d.tax_payment = 1_340.30;
    d.beverages[0].sales_value = 123_456_789.12;
    d.beverages[0].volume = 10_000.50;
    d.beverages[8].sales_value = 234_567_890.34;
    d.beverages[8].volume = 5_000.25;
    d.others = vec![Form2200SOtherRow {
        atc: "XB010".into(),
        description: "CUSTOM SYRUP MIX".into(),
        tax_bracket: "PER LITER".into(),
        rate: 6.0,
        sales_value: 9_876_543.21,
        volume: 1_500.00,
        basic_tax_due: 0.0,
    }];
    d.recompute();

    let map = d.to_print_field_map();
    let doc = filled_document("2200s-2018", &map).expect("2200s-2018 render");

    // Page 1 Items 19A, 19B, 25A (already joined via decimal_html_id)
    assert_eq!(printed_cell(&doc, "p1c62").0, "123824");
    assert_eq!(printed_cell(&doc, "p1c64").0, "125525");
    assert_eq!(printed_cell(&doc, "p1c84").0, "134030");

    // Page 2 Schedule 1 fixed rows (XB010 = row 0, XB090 = row 8)
    assert_eq!(printed_cell(&doc, "p2c27").0, "123,456,789.12");
    assert_eq!(printed_cell(&doc, "p2c28").0, "10,000.50");
    assert_eq!(printed_cell(&doc, "p2c29").0, "60,003.00");
    assert_eq!(printed_cell(&doc, "p2c83").0, "234,567,890.34");
    assert_eq!(printed_cell(&doc, "p2c84").0, "5,000.25");
    assert_eq!(printed_cell(&doc, "p2c85").0, "60,003.00");

    // form-review/RULES.md section 7: untouched fixed-row amount boxes stay
    // blank even though the upload carries zero.
    assert_eq!(printed_cell(&doc, "p2c34").0, "");
    assert_eq!(printed_cell(&doc, "p2c35").0, "");
    assert_eq!(printed_cell(&doc, "p2c36").0, "");

    // Page 2 Schedule 1 Others row 1
    assert_eq!(printed_cell(&doc, "p2c100").0, "XB010");
    assert_eq!(printed_cell(&doc, "p2c102").0, "PER LITER");
    assert_eq!(printed_cell(&doc, "p2c103").0, "6.00");
    assert_eq!(printed_cell(&doc, "p2c104").0, "9,876,543.21");
    assert_eq!(printed_cell(&doc, "p2c105").0, "1,500.00");
    assert_eq!(printed_cell(&doc, "p2c106").0, "9,000.00");
    // Grand total still prints
    assert_eq!(printed_cell(&doc, "p2c115").0, "129,006.00");
}

#[test]
fn form_1702mx_prints_part_ii_and_schedule_1_details() {
    let profile = demo_profile();
    let mut d = Form1702MXDraft::new_from_profile(&profile, 2025);
    d.relief_details.investment_promotion_agency = ["PEZA".into(), "BOI".into(), "SBMA".into()];
    d.relief_details.legal_basis = ["RA 7916".into(), "EO 226".into(), "RA 7227".into()];
    d.relief_details.registered_activity =
        ["IT BPO".into(), "EXPORT MFG".into(), "LOGISTICS".into()];
    d.schedule_2.items[0].exempt.set(WholePeso(123_456_789));
    d.schedule_2.items[0].special.set(WholePeso(234_567_890));
    d.schedule_2.items[0].regular.set(WholePeso(345_678_901));
    d.schedule_3.items_20_to_33[0]
        .regular
        .set(WholePeso(10_000_000));
    d.penalty.penalty_overrides.surcharge = Some(1_234.0);
    d.penalty.penalty_overrides.interest = Some(2_345.0);
    d.penalty.penalty_overrides.compromise = Some(3_456.0);
    d.recompute();

    let map = d.to_print_field_map();
    let doc = filled_document("1702mx-2018c", &map).expect("1702mx-2018c render");

    // Part II Items 14-21 (whole-peso combs), compared as signed numbers
    assert_eq!(
        amount(&printed_cell(&doc, "p1c59").0),
        Some(d.part_ii.item_14_total_tax_due_or_overpayment.0)
    );
    assert_eq!(
        amount(&printed_cell(&doc, "p1c61").0),
        Some(d.part_ii.item_15_total_tax_credits.0)
    );
    assert_eq!(
        amount(&printed_cell(&doc, "p1c63").0),
        Some(d.part_ii.item_16_net_tax_payable_or_overpayment.0)
    );
    assert_eq!(amount(&printed_cell(&doc, "p1c66").0), Some(1234));
    assert_eq!(amount(&printed_cell(&doc, "p1c68").0), Some(2345));
    assert_eq!(amount(&printed_cell(&doc, "p1c70").0), Some(3456));
    assert_eq!(amount(&printed_cell(&doc, "p1c72").0), Some(7035));

    // Schedule 1 Items 1-3 (Investment Promotion Agency, Legal Basis, Registered Activity)
    assert_eq!(printed_cell(&doc, "p2c17").0, "PEZA");
    assert_eq!(printed_cell(&doc, "p2c18").0, "BOI");
    assert_eq!(printed_cell(&doc, "p2c19").0, "SBMA");
    assert_eq!(printed_cell(&doc, "p2c21").0, "RA 7916");
    assert_eq!(printed_cell(&doc, "p2c22").0, "EO 226");
    assert_eq!(printed_cell(&doc, "p2c23").0, "RA 7227");
    assert_eq!(printed_cell(&doc, "p2c25").0, "IT BPO");
    assert_eq!(printed_cell(&doc, "p2c26").0, "EXPORT MFG");
    assert_eq!(printed_cell(&doc, "p2c27").0, "LOGISTICS");

    // Schedule 2 sales row
    assert_eq!(amount(&printed_cell(&doc, "p2c70").0), Some(123_456_789));
    assert_eq!(amount(&printed_cell(&doc, "p2c71").0), Some(234_567_890));
    assert_eq!(amount(&printed_cell(&doc, "p2c72").0), Some(345_678_901));
}

/// Item 13 of 1702-MX: the method of deduction the return holds has the X, in
/// the box BIR's page shows beside its name, and the other box is empty.
#[test]
fn form_1702mx_ticks_the_method_of_deduction() {
    let mut draft = Form1702MXDraft::new_from_profile(&demo_profile(), 2025);
    for (method, ticked, empty) in [
        (Form1702MXDeductionMethod::Itemized, "p1c162b", "p1c56"),
        (
            Form1702MXDeductionMethod::OptionalStandard,
            "p1c56",
            "p1c162b",
        ),
    ] {
        draft.deduction_method = method;
        let doc = filled_document("1702mx-2018c", &draft.to_print_field_map()).expect("1702mx");
        assert_eq!(printed_cell(&doc, ticked).0, "X", "{method:?}");
        assert_eq!(printed_cell(&doc, empty).0, "", "{method:?}");
    }

    // The page shows the first of them as a picture: its cell stands in the middle of it.
    let page = &sheet_data("1702mx-2018c").papers[0].pages[0];
    let cell = page.cells.iter().find(|cell| cell.id == "p1c162b");
    let cell = cell.expect("the box of the itemized deduction");
    let middle = |from: f64, length: f64| from + length / 2.0;
    let around = page.rules.iter().any(|rule| {
        let RuleData::Image(image) = rule else {
            return false;
        };
        let [w, _, _, h, x, y] = image.matrix;
        (middle(x, w) - middle(cell.x, cell.w)).abs() < 0.1
            && (middle(y, h) - middle(cell.y, cell.h)).abs() < 0.5
    });
    assert!(around, "{} {}", cell.x, cell.y);
}

/// What a box prints, its lines joined.
fn printed_text(doc: &bir_sheet::FilledSheet, id: &str) -> String {
    printed_cell(doc, id).0.replace('\n', " ")
}

/// Asserts that each box prints the value the return files under its key, in
/// capitals as all typed text.
fn prints_as_filed<F: QueueableForm>(slug: &str, draft: &F, places: &[(&str, &str, &str)]) {
    let filed = draft.field_map();
    let doc = filled_document(slug, &draft.print_field_map()).expect(slug);
    for (cell, key, value) in places {
        assert_eq!(filed[*key], *value, "{slug}: filed {key}");
        let printed = printed_text(&doc, cell);
        assert_eq!(printed, value.to_ascii_uppercase(), "{slug}: printed {key}");
    }
}

/// The blanks among a form's words and over its lines print what is filed.
#[test]
fn the_blanks_of_a_form_print_the_filed_values() {
    let profile = demo_profile();

    let mut draft = Form2550QDraft::new_from_profile(&profile, 2025, 2);
    draft.part_iv.item_31a_vatable_sales = Some(100_000.0);
    draft.part_iv.item_33a_exempt_sales = Some(8_888.0);
    let schedule = &mut draft.schedule_2;
    schedule.input_tax_directly_attributable_to_exempt_sales = Some(20_000.0);
    schedule.input_tax_not_directly_attributable = Some(1_111.0);
    draft.recompute();
    prints_as_filed(
        "2550q-2024",
        &draft,
        &[
            ("p2c254b", "frm2550qv2024:sched2VatExemptSale", "8,888.00"),
            ("p2c256b", "frm2550qv2024:sched2TotalSales", "108,888.00"),
            ("p2c254c", "frm2550qv2024:sched2AmountInputTax", "1,111.00"),
        ],
    );

    let mut draft = Form2550MDraft::new_from_profile(&profile, 2020, 7);
    let shared = |not_direct_input_tax| Form2550MAllocation {
        direct_input_tax: 0.0,
        not_direct_input_tax,
    };
    draft.sales_to_government = 250_000.0;
    draft.exempt_sales = 12_345.67;
    draft.schedule_4 = Some(shared(1_200.0));
    draft.schedule_5 = Some(shared(300.0));
    draft.recompute();
    prints_as_filed(
        "2550m-2007",
        &draft,
        &[
            ("p2c217b", "txtInputTaxnotDirectSched4", "1,200.00"),
            ("p2c223b", "txtAmountInputnotDirectSched5", "300.00"),
        ],
    );

    // Item 34 prints as it is typed, letters too.
    for number in ["123-456-789-00000", "123 456 789 (PRC 0012345)"] {
        let mut draft = Form1701MsDraft::new_from_profile(&profile, 2025);
        draft.signatory_name = "Juana Santos".into();
        draft.authorized_representative = number.into();
        prints_as_filed(
            "1701ms-2024",
            &draft,
            &[
                ("p1c286", "frm1701MS:printedName", "Juana Santos"),
                ("p1c286b", "frm1701MS:authorizeRepresentative", number),
            ],
        );
    }
}

/// A box for the name of a code prints the name of the code that is filed,
/// and nothing without one.
#[test]
fn the_names_of_filed_codes_print() {
    let profile = demo_profile();
    let names = |slug: &str, fields: BTreeMap<String, String>, cells: &[&str]| -> Vec<String> {
        let doc = filled_document(slug, &fields).expect(slug);
        cells.iter().map(|id| printed_text(&doc, id)).collect()
    };

    let mut draft = Form2550MDraft::new_from_profile(&profile, 2022, 7);
    let cells = ["p1c23", "p2c153", "p2c0", "p2c4", "p2c8"];
    draft.recompute();
    let printed = names("2550m-2007", draft.to_print_field_map(), &cells);
    assert_eq!(printed, ["", "", "", "", ""]);
    draft.tax_relief = Form2550MTaxRelief::SpecialRate;
    for code in ["VB010", "VC010", "VT010"] {
        draft.add_sales_atc(code).unwrap();
    }
    draft.recompute();
    let printed = names("2550m-2007", draft.to_print_field_map(), &cells);
    assert_eq!(
        printed,
        [
            "SPECIAL RATE",
            "VAT-ON BUSINESS SERVICES-IN GENERAL",
            "VAT -ON CONSTRUCTION",
            "VAT -ON WHOLESALE AND RETAIL TRADE",
            "",
        ]
    );

    let mut draft = Form1702RTDraft::new_from_profile(&profile, 2025, 12);
    draft.atc.other_code = "IC020".into();
    for (selected, name) in [(false, ""), (true, "TAXABLE PARTNERSHIP - JAN 1, 2009")] {
        draft.atc.other_selected = selected;
        let printed = names("1702rt-2018c", draft.to_print_field_map(), &["p1c17"]);
        assert_eq!(printed, [name]);
    }

    let mut draft = Form1702MXDraft::new_from_profile(&profile, 2025);
    draft.atc.other_code = "IC030".into();
    for (selected, name) in [(false, ""), (true, "PROPRIETARY EDUCATIONAL INSTITUTIONS")] {
        draft.atc.other_selected = selected;
        let printed = names("1702mx-2018c", draft.to_print_field_map(), &["p1c17"]);
        assert_eq!(printed, [name]);
    }
}

/// The class of the property prints in its rows of Schedule 1 on page 2: the
/// form's own letters for a listed class, and for "Others (Specify)" the filed
/// text, in the row of the land and in the row of the improvement. A return
/// without a market value, as on a foreclosure sale, has it in the first row.
#[test]
fn the_class_of_a_property_prints_in_its_rows() {
    let profile = demo_profile();
    let words = [
        "School site",
        "Land of a cooperative, used as a school and a covered market",
    ];
    let rows = ["p2c41", "p2c48"];

    let mut draft = Form1606Draft::new_from_profile(&profile, 2025, 7);
    draft.property_class = Some(Form1606PropertyClass::Industrial);
    draft.fmv_land_tax_declaration = Some(1_250_000.0);
    let doc = filled_document("1606-2018", &draft.to_print_field_map()).expect("1606");
    assert_eq!(rows.map(|cell| printed_text(&doc, cell)), ["I", ""]);
    draft.property_class = Some(Form1606PropertyClass::Others);
    draft.fmv_improvements_bir = Some(480_000.0);
    for text in words {
        draft.property_class_other = text.into();
        let filed = draft.to_bir_field_map()["frm1606:j_id393_7"].to_uppercase();
        let doc = filled_document("1606-2018", &draft.to_print_field_map()).expect("1606");
        assert_eq!(rows.map(|cell| printed_text(&doc, cell)), [&*filed; 2]);
    }
    draft.set_transaction(Form1606Transaction::ForeclosureSale);
    let doc = filled_document("1606-2018", &draft.to_print_field_map()).expect("1606");
    let filed = draft.to_bir_field_map()["frm1606:j_id393_7"].to_uppercase();
    assert_eq!(rows.map(|cell| printed_text(&doc, cell)), [&*filed, ""]);

    let mut draft = Form1706Draft::new_from_profile(&profile, 2025, 7);
    draft.property_class = Some(Form1706PropertyClass::Industrial);
    draft.fmv_land_tax_declaration = Some(1_250_000.0);
    let doc = filled_document("1706-2018", &draft.to_print_field_map()).expect("1706");
    assert_eq!(rows.map(|cell| printed_text(&doc, cell)), ["I", ""]);
    draft.property_class = Some(Form1706PropertyClass::Others);
    draft.fmv_improvements_bir = Some(480_000.0);
    for text in words {
        draft.property_class_other = text.into();
        let filed = draft.to_bir_field_map()["frm1706:j_id391:_7"].to_uppercase();
        let doc = filled_document("1706-2018", &draft.to_print_field_map()).expect("1706");
        assert_eq!(rows.map(|cell| printed_text(&doc, cell)), [&*filed; 2]);
    }
    draft.set_transaction_type(Form1706TransactionType::ForeclosureSale);
    let doc = filled_document("1706-2018", &draft.to_print_field_map()).expect("1706");
    let filed = draft.to_bir_field_map()["frm1706:j_id391:_7"].to_uppercase();
    assert_eq!(rows.map(|cell| printed_text(&doc, cell)), [&*filed, ""]);
}

#[test]
fn form_2200a_part_iv_never_truncates_or_drops_negative_sign() {
    let profile = demo_profile();

    // 1. Fitting case unchanged byte for byte
    let mut fit = Form2200ADraft::new_from_profile(&profile, 2026, 1);
    fit.payment.cash_bank = "BDO".into();
    fit.payment.cash_number = "123456".into();
    fit.payment.cash_date = "01/15/2026".into();
    fit.payment.cash_amount = "500.00".into();
    // 2. 0.05 (leading zero peso + centavos)
    fit.payment.check_bank = "BPI".into();
    fit.payment.check_number = "654321".into();
    fit.payment.check_date = "01/16/2026".into();
    fit.payment.check_amount = "0.05".into();
    // 3. 12-digit amount with centavos (1 over 11-slot peso comb)
    fit.payment.tax_number = "TDM001".into();
    fit.payment.tax_date = "01/17/2026".into();
    fit.payment.tax_amount = "123,456,789,012.34".into();
    // 4. 13-digit amount (2 over 11-slot peso comb)
    fit.payment.others_bank = "LBP".into();
    fit.payment.others_number = "OTH001".into();
    fit.payment.others_date = "01/18/2026".into();
    fit.payment.others_amount = "1,234,567,890,123.45".into();
    let map = fit.to_print_field_map();
    let doc = filled_document("2200a-2020", &map).expect("2200a-2020 render");

    assert_eq!(
        printed_cell(&doc, "p1c108").0,
        "BDO  12345601152026        50000",
        "fitting cash row must remain byte-for-byte unchanged"
    );
    assert_eq!(
        printed_cell(&doc, "p1c110").0,
        "BPI  65432101162026          005",
        "0.05 must print 0 in peso units and 05 in centavos"
    );
    assert_eq!(
        printed_cell(&doc, "p1c111").0,
        "TDM00101172026             123,456,789,012.34",
        "12-digit amount must stand whole over its boxes"
    );
    assert_eq!(
        printed_cell(&doc, "p1c114").0,
        "LBP  OTH00101182026             1,234,567,890,123.45",
        "13-digit amount must stand whole over its boxes"
    );

    // 5. Negative amount, 6. Bank 1 char over 5, 7. Number 1 char over 6
    let mut edges = Form2200ADraft::new_from_profile(&profile, 2026, 1);
    edges.payment.cash_bank = "BDO".into();
    edges.payment.cash_number = "123456".into();
    edges.payment.cash_date = "01/15/2026".into();
    edges.payment.cash_amount = "-500.00".into();
    edges.payment.check_bank = "BDO-QC".into(); // 6 chars (1 over 5)
    edges.payment.check_number = "654321".into();
    edges.payment.check_date = "01/16/2026".into();
    edges.payment.check_amount = "250.00".into();
    edges.payment.others_bank = "LBP".into();
    edges.payment.others_number = "1234567".into(); // 7 chars (1 over 6)
    edges.payment.others_date = "01/18/2026".into();
    edges.payment.others_amount = "750.00".into();
    let map2 = edges.to_print_field_map();
    let doc2 = filled_document("2200a-2020", &map2).expect("2200a-2020 edge render");

    assert_eq!(
        printed_cell(&doc2, "p1c108").0,
        "BDO  12345601152026             -500.00",
        "negative amount must keep its sign"
    );
    assert_eq!(
        printed_cell(&doc2, "p1c110").0,
        "     65432101162026        25000BDO-QC",
        "6-char bank must stand whole over its boxes"
    );
    assert_eq!(
        printed_cell(&doc2, "p1c114").0,
        "LBP        01182026        750001234567",
        "7-char number must stand whole over its boxes"
    );
}

/// Bank, number, date and amount of a payment share one row of boxes: each
/// stays in the boxes of its column, whatever the others hold.
#[test]
fn a_payment_row_keeps_each_part_in_the_boxes_of_its_column() {
    let mut draft = Form2200ADraft::new_from_profile(&demo_profile(), 2026, 1);
    // Item 25: a date between texts too long for their boxes.
    draft.payment.cash_bank = "LANDBANK".into();
    draft.payment.cash_number = "CHK-0012345".into();
    draft.payment.cash_date = "01/15/2026".into();
    draft.payment.cash_amount = "123,456,789,012.00".into();
    // Item 26: a date alone. Item 28: a number alone.
    draft.payment.check_date = "01/16/2026".into();
    draft.payment.others_number = "654321".into();
    let doc = filled_document("2200a-2020", &draft.to_print_field_map()).expect("2200a-2020");
    for (cell, boxes) in [
        ("p1c108", format!("{:11}01152026{:13}", "", "")),
        ("p1c110", format!("{:11}01162026{:13}", "", "")),
        ("p1c114", format!("{:5}654321{:21}", "", "")),
    ] {
        assert_eq!(printed_slots(&doc, cell).concat(), boxes, "{cell}");
    }
}
