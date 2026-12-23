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

fn print(folder: &str, slug: &str, fields: &Fields, file: &str) {
    let dir =
        std::path::PathBuf::from(std::env::var("EVIDENCE_OUT").expect("EVIDENCE_OUT")).join(folder);
    std::fs::create_dir_all(&dir).expect("folder");
    let form = crate::embedded_sheet(slug).expect("sheet");
    let filled = crate::fill_sheet(&form, fields).expect("fill");
    let pages = crate::layout(&filled).expect("layout");
    let pdf = crate::pdf::write_pdf(&pages, &mut crate::pdf::Fonts::default()).expect("PDF");
    std::fs::write(dir.join(format!("{file}.pdf")), pdf).expect("file");
    let added = crate::overflow_page_labels(slug, fields).expect("labels");
    eprintln!(
        "PRINT|{folder}/{file}.pdf|{slug}|{} pages|{}",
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

/// The seven excise returns with a place whose city has the longest name, and one whose province has.
#[test]
fn places_of_the_excise_returns() {
    use bir_core::forms::excise_places::{cities, provinces, regions};
    use bir_core::forms::queueable::{QueueableForm, QueueableKind};
    let samples = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../bir-app-api/tests/v2-print-input");
    for code in [
        "2200A", "2200AN", "2200C", "2200M", "2200P", "2200S", "2200T",
    ] {
        let path = std::fs::read_dir(&samples)
            .expect("the samples")
            .map(|entry| entry.expect("a sample").path())
            .filter(|path| {
                path.file_name()
                    .unwrap()
                    .to_string_lossy()
                    .starts_with(&format!("{code}-"))
            })
            .min()
            .expect("a sample");
        let sample: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(path).expect("text")).expect("JSON");
        let slug = bir_sheet_test_fixtures::print_map_samples()
            .into_iter()
            .find(|sample| sample.sample.starts_with(&format!("{code}-")))
            .expect("a sample")
            .slug;
        let mut all = Vec::new();
        for (region, _) in regions(code) {
            for (province, _) in provinces(code, region) {
                for (city, _) in cities(code, region, province) {
                    all.push([region, province, city]);
                }
            }
        }
        let length = |place: &[&str; 3], level: usize| {
            bir_core::forms::print_map::place_names(place[0], place[1], place[2])[level]
                .chars()
                .count()
        };
        let city = *all
            .iter()
            .max_by_key(|place| length(place, 2))
            .expect("a place");
        let province = *all
            .iter()
            .filter(|place| length(place, 0) > 5)
            .max_by_key(|place| length(place, 1))
            .expect("a place");
        let mut draft = sample["draft"].clone();
        for (at, place) in [
            ("/place", city),
            ("/place_of_production", city),
            ("/place_of_removal", province),
        ] {
            if let Some(slot) = draft.pointer_mut(at) {
                *slot =
                    serde_json::json!({"region": place[0], "province": place[1], "city": place[2]});
            }
        }
        let kind = QueueableKind::from_form_code(code).expect("a return");
        let fields = bir_core::with_queueable_kind!(kind, F => {
            serde_json::from_value::<F>(draft).expect("a draft").print_field_map()
        });
        print(
            "filled",
            slug,
            &fields,
            &format!("{}-places", code.to_lowercase()),
        );
    }
}

/// Texts longer than their boxes, or in a box that stood empty, the way the app prints them.
#[test]
fn texts_whole_on_the_paper() {
    use serde_json::json;
    let address = "UNIT 1204 SAMPLE TOWER ONE, 1234 SAMPLE AVENUE CORNER EXAMPLE STREET, BARANGAY SAN ANTONIO VILLAGE, PASIG CITY, METRO MANILA, SECOND DISTRICT";
    let employer = "SAMPLE MANUFACTURING AND TRADING CORPORATION OF THE PHILIPPINES, INCORPORATED";
    let changes = [
        (
            "0605",
            vec![
                ("/manner_of_payment", json!("Others")),
                (
                    "/other_manner_description",
                    json!("SETTLEMENT OF A PRIOR YEAR, SECOND PART"),
                ),
            ],
        ),
        ("1604F", vec![("/zip_code", json!("1100-A"))]),
        (
            "1701",
            vec![
                ("/employers/0/owner", json!("Taxpayer")),
                ("/employers/0/employer_name", json!(employer)),
                ("/employers/1/owner", json!("Spouse")),
                ("/employers/1/employer_name", json!("SHORT NAME, INC.")),
            ],
        ),
        (
            "2200A",
            vec![
                ("/payment/cash_bank", json!("BDO")),
                ("/payment/cash_number", json!("123456")),
                ("/payment/cash_date", json!("03/15/2025")),
                ("/payment/cash_amount", json!("1,234.50")),
                ("/payment/check_bank", json!("LANDBANK")),
                ("/payment/check_number", json!("CHK-0012345")),
                ("/payment/check_date", json!("03/15/2025")),
                ("/payment/check_amount", json!("123,456,789,012.00")),
                ("/payment/tax_number", json!("TDM-0012345")),
                ("/payment/tax_date", json!("03/15/2025")),
                ("/payment/tax_amount", json!("85,000.00")),
            ],
        ),
        ("1600PT", vec![("/registered_address", json!(address))]),
        ("1600VT", vec![("/registered_address", json!(address))]),
        ("2200C", vec![("/registered_address", json!(address))]),
        ("2200M", vec![("/registered_address", json!(address))]),
        ("2200P", vec![("/registered_address", json!(address))]),
        ("2552", vec![("/registered_address", json!(address))]),
    ];
    for (code, values) in changes {
        changed(
            code,
            &format!("{}-whole-texts", code.to_lowercase()),
            values,
        );
    }
}

/// The payments of 2200-A with short entries, and Item 13 of 1702-MX with each answer.
#[test]
fn payments_and_the_method_of_deduction() {
    use serde_json::json;
    let short = vec![
        ("/payment/cash_bank", json!("BDO")),
        ("/payment/cash_number", json!("123456")),
        ("/payment/cash_date", json!("03/15/2025")),
        ("/payment/cash_amount", json!("1,234.50")),
        ("/payment/check_bank", json!("BPI")),
        ("/payment/check_number", json!("654321")),
        ("/payment/check_date", json!("03/16/2025")),
        ("/payment/check_amount", json!("85,000.00")),
        ("/payment/tax_number", json!("778899")),
        ("/payment/tax_date", json!("03/17/2025")),
        ("/payment/tax_amount", json!("12,000.00")),
    ];
    changed("2200A", "2200a-short-payments", short);
    for (method, file) in [
        ("Itemized", "1702mx-itemized"),
        ("OptionalStandard", "1702mx-standard"),
    ] {
        changed("1702MX", file, vec![("/deduction_method", json!(method))]);
    }
}

/// The first sample of a form with these values in its return, printed.
fn changed(code: &str, file: &str, values: Vec<(&str, serde_json::Value)>) {
    use bir_core::forms::queueable::{QueueableForm, QueueableKind};
    let samples = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../bir-app-api/tests/v2-print-input");
    let path = std::fs::read_dir(&samples)
        .expect("the samples")
        .map(|entry| entry.expect("a sample").path())
        .filter(|path| {
            path.file_name()
                .unwrap()
                .to_string_lossy()
                .starts_with(&format!("{code}-"))
        })
        .min()
        .expect("a sample");
    let sample: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(path).expect("text")).expect("JSON");
    let slug = bir_sheet_test_fixtures::print_map_samples()
        .into_iter()
        .find(|sample| sample.sample.starts_with(&format!("{code}-")))
        .expect("a sample")
        .slug;
    let mut draft = sample["draft"].clone();
    for (at, value) in values {
        *draft
            .pointer_mut(at)
            .unwrap_or_else(|| panic!("{code} has no {at}")) = value;
    }
    let kind = QueueableKind::from_form_code(code).expect("a return");
    let fields = bir_core::with_queueable_kind!(kind, F => {
        serde_json::from_value::<F>(draft).expect("a draft").print_field_map()
    });
    print("filled", slug, &fields, file);
}
