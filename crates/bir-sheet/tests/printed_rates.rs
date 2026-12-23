//! A rate the form prints as text is the rate the return files: 1602-Q's two
//! on foreign currency deposits print as filed, in the place and type of the
//! form's own, and every other one agrees with the stored returns.

mod support;

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use bir_core::forms::form_1602q::Form1602QDraft;
use bir_sheet::derived::PRINTED_RATES;
use bir_sheet::{Op, TextOp};
use support::{fill_sheet, sheet_data};

/// The rates that print as the form's own text alone, each with the captions
/// that say it on the paper, left to right.
const FIXED_RATES: [(&str, &str, &[&str]); 7] = [
    ("1603q-2018", "frm1603Q:Sched1:txtDivisor1", &["p2t41"]),
    ("1603q-2018", "frm1603Q:Sched1:txtDivisor2", &["p2t46"]),
    ("1603q-2018", "frm1603Q:Sched1:txtTaxRate1", &["p2t42"]),
    ("1603q-2018", "frm1603Q:Sched1:txtTaxRate2", &["p2t47"]),
    ("1707-2021", "frm1707:txtPg1P2I13AppTaxRate", &["p1t93"]),
    (
        "1707a-2021",
        "frm1707Av2021:txtI16ApplicableTaxRate",
        &["p1t85"],
    ),
    (
        "1801-2018",
        "frm1801v2018:txtTaxRate",
        &["p1t95", "p1t94", "p1t96"],
    ),
];

/// `15%`, `15` and `6.0 %` as numbers.
fn percent(text: &str) -> Option<f64> {
    text.trim().trim_end_matches('%').trim_end().parse().ok()
}

/// The texts of the paper that say a whole percentage, in the form's order.
fn printed_percentages(slug: &str, fields: &BTreeMap<String, String>) -> Vec<TextOp> {
    let filled = fill_sheet(slug, fields).expect("filled");
    let pages = bir_sheet::layout(&filled).expect("laid out");
    pages
        .into_iter()
        .flat_map(|page| page.ops)
        .filter_map(|op| match op {
            Op::Text(text) => Some(text),
            _ => None,
        })
        .filter(|text| {
            text.text
                .strip_suffix('%')
                .is_some_and(|digits| digits.bytes().all(|byte| byte.is_ascii_digit()))
        })
        .collect()
}

/// 1602-Q, Schedule 1, Items 13 and 14: 15% for the quarters up to June 2025
/// and 20% from July on. The other rates of the page stay the form's own.
#[test]
fn the_deposit_rates_of_1602q_print_as_filed() {
    let blank = printed_percentages("1602q-2019", &BTreeMap::new());
    let own: Vec<&str> = blank.iter().map(|text| text.text.as_str()).collect();
    assert_eq!(own.iter().filter(|rate| **rate == "15%").count(), 2);
    assert!(own.contains(&"20%"), "{own:?}");

    let profile = bir_sheet_test_fixtures::dummy_profile("1602Q", "Corporation");
    for (year, quarter, rate) in [
        (2024, 4, "15%"),
        (2025, 2, "15%"),
        (2025, 3, "20%"),
        (2026, 1, "20%"),
    ] {
        let fields = Form1602QDraft::new_from_profile(&profile, year, quarter).to_print_field_map();
        for key in ["txtSched1TaxRate13", "txtSched1TaxRate14"] {
            assert_eq!(
                fields[&format!("frm1602Q:{key}")],
                rate,
                "{year} Q{quarter}"
            );
        }
        let expected: Vec<TextOp> = blank
            .iter()
            .cloned()
            .map(|mut text| {
                if text.text == "15%" {
                    text.text = rate.to_owned();
                }
                text
            })
            .collect();
        assert!(
            printed_percentages("1602q-2019", &fields) == expected,
            "{year} Q{quarter}: the two rates say {rate} where the form has its own"
        );
    }
}

/// Every rate a return files and the paper has as text, on all 44 forms: the
/// stored returns file what the paper says.
#[test]
fn a_filed_rate_agrees_with_the_one_the_paper_says() {
    // A rate the sheets call preprinted is in one of the two lists.
    let mut preprinted = BTreeSet::new();
    for slug in bir_sheet::embedded_slugs() {
        for row in sheet_data(slug).writer_cells.not_joined {
            if row.reason.contains("preprinted") {
                let rates = row
                    .writer_keys
                    .into_iter()
                    .filter(|key| key.contains("Rate") || key.contains("Divisor"));
                preprinted.extend(rates.map(|key| (slug, key)));
            }
        }
    }
    let mut on_paper: BTreeMap<(&str, String), Vec<&str>> = BTreeMap::new();
    for (slug, key, captions) in FIXED_RATES {
        on_paper.insert((slug, key.to_owned()), captions.to_vec());
    }
    for (slug, caption, key) in PRINTED_RATES {
        on_paper.insert((slug, (*key).to_owned()), vec![caption]);
    }
    assert_eq!(
        on_paper.keys().cloned().collect::<BTreeSet<_>>(),
        preprinted
    );

    let samples = Path::new(env!("CARGO_MANIFEST_DIR")).join("../bir-app-api/tests/v2-print-input");
    let mut seen = BTreeSet::new();
    let mut wrong = Vec::new();
    for entry in std::fs::read_dir(samples).expect("the stored returns") {
        let path = entry.expect("entry").path();
        let sample: serde_json::Value =
            serde_json::from_slice(&std::fs::read(&path).expect("read")).expect("json");
        let slug = sample["slug"].as_str().expect("slug");
        let rates: Vec<_> = on_paper.iter().filter(|((of, _), _)| *of == slug).collect();
        if rates.is_empty() {
            continue;
        }
        let fields: BTreeMap<String, String> =
            serde_json::from_value(sample["print_map_fields"].clone()).expect("fields");
        let filled = fill_sheet(slug, &fields).expect("filled");
        let text_of = |id: &str| {
            let mut captions = filled
                .papers
                .iter()
                .flat_map(|paper| &paper.pages)
                .flat_map(|page| &page.captions);
            captions
                .find(|caption| caption.id == id)
                .map(|caption| caption.text.as_str())
        };
        for ((_, key), captions) in rates {
            let Some(filed) = fields.get(key).and_then(|value| percent(value)) else {
                continue;
            };
            seen.insert((slug.to_owned(), key.clone()));
            let paper: String = captions.iter().filter_map(|id| text_of(id)).collect();
            if percent(&paper) != Some(filed) {
                wrong.push(format!(
                    "{path:?}: {key} files {filed}, the paper says {paper:?}"
                ));
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    assert_eq!(
        seen.len(),
        on_paper.len(),
        "each rate has a stored return: {seen:?}"
    );
}
