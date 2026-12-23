#![allow(warnings, clippy::all)]
//! Throw-away branch only: the prints of #1354 as PDFs.
//! Everything in them is made up.
use std::collections::{BTreeMap, BTreeSet};

type Fields = BTreeMap<String, String>;

fn sample(slug: &str) -> Fields {
    let mut all = bir_sheet_test_fixtures::print_map_samples().into_iter();
    all.find(|sample| sample.slug == slug)
        .unwrap_or_else(|| panic!("no sample of {slug}"))
        .fields
}

/// The sample of a form with these values in the place of its own.
fn with(slug: &str, values: &[(&str, &str)]) -> Fields {
    let mut fields = sample(slug);
    for (key, value) in values {
        fields.insert(key.to_string(), value.to_string());
    }
    fields
}

fn words(letters: usize) -> String {
    "CRUSHED LIMESTONE AND DOLOMITE FOR CEMENT MANUFACTURING, SCREENED AND WASHED AT THE QUARRY SITE "
        .chars()
        .cycle()
        .take(letters)
        .collect::<String>()
        .trim_end()
        .to_string()
}

fn print(folder: &str, slug: &str, fields: &Fields, name: &str) {
    let dir =
        std::path::PathBuf::from(std::env::var("EVIDENCE_OUT").expect("EVIDENCE_OUT")).join(folder);
    std::fs::create_dir_all(&dir).expect("folder");
    let form = crate::embedded_sheet(slug).expect("sheet");
    let filled = crate::fill_sheet(&form, fields).expect("fill");
    let pages = crate::layout(&filled).expect("layout");
    let pdf = crate::pdf::write_pdf(&pages, &mut crate::pdf::Fonts::default()).expect("PDF");
    std::fs::write(dir.join(format!("{name}.pdf")), pdf).expect("file");
    let added = crate::overflow_page_labels(slug, fields).expect("labels");
    eprintln!(
        "PRINT|{folder}/{name}.pdf|{slug}|{} pages|{}",
        pages.len(),
        added.join(", ")
    );
}

#[test]
fn blank_forms() {
    for slug in crate::embedded_slugs() {
        print("blank", slug, &BTreeMap::new(), slug);
    }
}

#[test]
fn filled_forms() {
    let filled = |slug: &str, fields: &Fields, name: &str| print("filled", slug, fields, name);
    filled("2550m-2007", &sample("2550m-2007"), "2550m-sample");
    filled(
        "2550m-2007",
        &with("2550m-2007", &[("frm2550m:txtLineBus", &words(1500))]),
        "2550m-tall-row",
    );
    filled("0605-1999", &sample("0605-1999"), "0605-sample");
    filled(
        "1702mx-2018c",
        &with(
            "1702mx-2018c",
            &[
                ("frm1702MX:txtPg2Sc3It30", "SAMPLE CREDIT, SPECIFIED"),
                ("frm1702MX:txtPg2Sc3It31", "ANOTHER SAMPLE CREDIT"),
            ],
        ),
        "1702mx-items-30-31",
    );
    for (slug, base) in [
        ("2200a-2020", "frm2200Av2020:txtSched1_xa_others"),
        ("2200t-2020", "frm2200Tv2020:txtSched1_xt_others"),
    ] {
        let mut fields = sample(slug);
        for (row, code, text) in [
            (1, "990", "SAMPLE PRODUCT, SPECIFIED"),
            (2, "991", "ANOTHER SAMPLE PRODUCT"),
            (3, "992", "A THIRD SAMPLE PRODUCT"),
        ] {
            for (column, value) in [
                ("Atc", code),
                ("Desc", text),
                ("Bracket", "SAMPLE"),
                ("Rate", "10.00"),
                ("Export", "0.00"),
                ("Taxable", "1,000.00"),
                ("Due", "10,000.00"),
            ] {
                fields.insert(format!("{base}{row}_{column}"), value.to_string());
            }
        }
        filled(slug, &fields, &format!("{}-others-specified", &slug[..5]));
    }
    let item_18 = [
        ("derived:tp_atc", "II012"),
        ("derived:tp_atc_description", "BUSINESS INCOME"),
        ("derived:sp_atc", "II014"),
        ("derived:sp_atc_description", "INCOME FROM PROFESSION"),
    ];
    filled(
        "1701ms-2024",
        &with("1701ms-2024", &item_18),
        "1701ms-item-18",
    );
    let long = words(4000);
    filled(
        "1701ms-2024",
        &with("1701ms-2024", &[("derived:sp_atc_description", &long)]),
        "1701ms-long-text",
    );
    let form = crate::embedded_sheet("2550q-2024").expect("sheet");
    let mut rows = sample("2550q-2024");
    rows.extend(crate::grow_tests::added_fields(&form, 15, &mut BTreeSet::new()).0);
    filled("2550q-2024", &rows, "2550q-15-added-rows");
}

/// 1702-Q page 2 with one percentage in Schedule 1 (special), Schedule 2 and Schedule 3 at once. The page leaves
/// all three open for a fiscal year that ends in August 2022.
#[test]
fn rates_of_1702q() {
    let profile = bir_sheet_test_fixtures::dummy_profile("1702Q", "Corporation");
    for (typed, name) in [
        ("0.00", "0"),
        ("1.00", "1"),
        ("1.5", "1.5"),
        ("2.00", "2"),
        ("5.00", "5"),
        ("10.00", "10"),
        ("12.5", "12.5"),
        ("25.00", "25"),
    ] {
        let mut draft =
            bir_core::forms::form_1702q::Form1702qDraft::new_from_profile(&profile, 2022, 2);
        draft.atc = "IC010_25%".to_string();
        draft.atc_mcit = true;
        draft.year_end_month = 8;
        draft.tax_period_basis = bir_core::forms::form_2551q::TaxPeriodBasis::Fiscal;
        draft.special.sales = 200_000.0;
        draft.sales = 300_000.0;
        draft.mcit_gross_income_q1 = 300_000.0;
        draft.special.rate = typed.parse().expect("a rate");
        draft.regular_rate_text = typed.to_string();
        draft.mcit_rate_text = typed.to_string();
        draft.recompute();
        print(
            "filled",
            "1702q-2018",
            &draft.to_print_field_map(),
            &format!("1702q-rates-{name}"),
        );
    }
}
