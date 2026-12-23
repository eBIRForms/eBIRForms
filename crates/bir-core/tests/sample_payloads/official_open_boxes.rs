//! A box shut because the form works it out must really be worked out.
//!
//! `tests/fixtures/official-open-boxes.json` lists, per form, the boxes a
//! person can type in on the official 7.9.6 page at some time: open in the
//! page's markup, or opened by one of its scripts (an answer, the row above).
//! A box of that list which the app shuts as computed, and which no sample
//! draft files as anything but zero or blank, cannot be filled at all: its
//! amount never reaches the return.

use std::collections::{BTreeMap, BTreeSet};

use bir_core::forms::agent::{self, AgentFormKind};

/// Such a box that is right as it is: form, box, why.
const RIGHT_AS_THEY_ARE: &[(&str, &str, &str)] = &[
    (
        "1702ex-v2018c",
        "frm1702EX:txtPg3Pt6I17OthersEAmt",
        "entered in the Schedule 1 item 17 (more...) rows, which item 17i shows",
    ),
    (
        "1702ex-v2018c",
        "frm1702EX:txtPg3Pt6I17OthersFAmt",
        "entered in the Schedule 1 item 17 (more...) rows, which item 17i shows",
    ),
    (
        "1702ex-v2018c",
        "frm1702EX:txtPg3Pt6I17OthersGAmt",
        "entered in the Schedule 1 item 17 (more...) rows, which item 17i shows",
    ),
    (
        "1702ex-v2018c",
        "frm1702EX:txtPg3Pt6I17OthersHAmt",
        "entered in the Schedule 1 item 17 (more...) rows, which item 17i shows",
    ),
    (
        "1702ex-v2018c",
        "frm1702EX:txtPg3Pt6S2I2Amount",
        "entered in the Schedule 2 (more...) rows, which item 4 shows",
    ),
    (
        "1702ex-v2018c",
        "frm1702EX:txtPg3Pt6S2I3Amount",
        "entered in the Schedule 2 (more...) rows, which item 4 shows",
    ),
];

/// Such a box that is in repair; it leaves this list with its repair.
const IN_REPAIR: &[(&str, &[&str])] = &[
    (
        "1702mx-v2018c",
        &[
            "frm1702MX:txtPg2Sc2It18C",
            "frm1702MX:txtPg2Sc2It18D",
            "frm1702MX:txtPg2Sc3It30A",
            "frm1702MX:txtPg2Sc3It30B",
            "frm1702MX:txtPg2Sc3It30C",
            "frm1702MX:txtPg2Sc3It30D",
            "frm1702MX:txtPg2Sc3It31",
            "frm1702MX:txtPg2Sc3It31A",
            "frm1702MX:txtPg2Sc3It31B",
            "frm1702MX:txtPg2Sc3It31C",
            "frm1702MX:txtPg2Sc3It31D",
            "frm1702MX:txtPg3Sc5Itm17dA",
            "frm1702MX:txtPg3Sc5Itm17dB",
            "frm1702MX:txtPg3Sc5Itm17dC",
            "frm1702MX:txtPg3Sc5Itm17dD",
            "frm1702MX:txtPg3Sc5It17e",
            "frm1702MX:txtPg3Sc5Itm17eA",
            "frm1702MX:txtPg3Sc5Itm17eB",
            "frm1702MX:txtPg3Sc5Itm17eC",
            "frm1702MX:txtPg3Sc5Itm17eD",
            "frm1702MX:txtPg3Sc5It17f",
            "frm1702MX:txtPg3Sc5Itm17fA",
            "frm1702MX:txtPg3Sc5Itm17fB",
            "frm1702MX:txtPg3Sc5Itm17fC",
            "frm1702MX:txtPg3Sc5Itm17fD",
            "frm1702MX:txtPg3Sc5It17g",
            "frm1702MX:txtPg3Sc5Itm17gA",
            "frm1702MX:txtPg3Sc5Itm17gB",
            "frm1702MX:txtPg3Sc5Itm17gC",
            "frm1702MX:txtPg3Sc5Itm17gD",
            "frm1702MX:txtPg3Sc5It17h",
            "frm1702MX:txtPg3Sc5Itm17hA",
            "frm1702MX:txtPg3Sc5Itm17hB",
            "frm1702MX:txtPg3Sc5Itm17hC",
            "frm1702MX:txtPg3Sc5Itm17hD",
            "frm1702MX:txtPg3Sc5It17i",
            "frm1702MX:txtPg3Sc5Itm17iA",
            "frm1702MX:txtPg3Sc5Itm17iB",
            "frm1702MX:txtPg3Sc5Itm17iC",
            "frm1702MX:txtPg3Sc5Itm17iD",
            "frm1702MX:txtPg4Sc10Itm2A",
            "frm1702MX:txtPg4Sc10Itm2B",
            "frm1702MX:txtPg4Sc10Itm2C",
            "frm1702MX:txtPg4Sc10Itm2D",
            "frm1702MX:txtPg4Sc10Itm3",
            "frm1702MX:txtPg4Sc10Itm3A",
            "frm1702MX:txtPg4Sc10Itm3B",
            "frm1702MX:txtPg4Sc10Itm3C",
            "frm1702MX:txtPg4Sc10Itm3D",
            "frm1702MX:txtPg4Sc10Itm5A",
            "frm1702MX:txtPg4Sc10Itm5B",
            "frm1702MX:txtPg4Sc10Itm5C",
            "frm1702MX:txtPg4Sc10Itm5D",
            "frm1702MX:txtPg4Sc10Itm6",
            "frm1702MX:txtPg4Sc10Itm6A",
            "frm1702MX:txtPg4Sc10Itm6B",
            "frm1702MX:txtPg4Sc10Itm6C",
            "frm1702MX:txtPg4Sc10Itm6D",
            "frm1702MX:txtPg4Sc10Itm7A",
            "frm1702MX:txtPg4Sc10Itm7B",
            "frm1702MX:txtPg4Sc10Itm7C",
            "frm1702MX:txtPg4Sc10Itm7D",
            "frm1702MX:txtPg4Sc10Itm8",
            "frm1702MX:txtPg4Sc10Itm8A",
            "frm1702MX:txtPg4Sc10Itm8B",
            "frm1702MX:txtPg4Sc10Itm8C",
            "frm1702MX:txtPg4Sc10Itm8D",
        ],
    ),
    (
        "2000-v2018",
        &[
            "frm2000:sched1:txtTaxDue0",
            "frm2000:sched1:txtTaxDue1",
            "frm2000:sched1:txtTaxDue2",
        ],
    ),
];

/// Zero, blank or an unticked box, however the form writes it.
fn holds_nothing(value: &str) -> bool {
    value == "false"
        || value
            .chars()
            .all(|c| matches!(c, '0' | '.' | ',' | '-' | ' '))
}

#[test]
fn a_box_open_on_the_official_page_is_typed_or_worked_out() {
    let open: BTreeMap<String, BTreeSet<String>> =
        serde_json::from_str(include_str!("../fixtures/official-open-boxes.json"))
            .expect("official-open-boxes.json reads");
    let samples: BTreeMap<&str, Vec<serde_json::Value>> =
        super::agent_seeds().into_iter().collect();
    let mut shut: BTreeSet<(String, String)> = BTreeSet::new();
    for kind in AgentFormKind::all() {
        let package = kind.package();
        let def = kind.definition();
        let Some(open) = open.get(package) else {
            // The official program has no page for the certificate.
            assert_eq!(package, "2307-v2018", "{package}: no list of open boxes");
            continue;
        };
        let known: BTreeSet<&str> = def.boxes.iter().map(|entry| entry.key.as_str()).collect();
        for key in open {
            assert!(known.contains(key.as_str()), "{package}: no box {key}");
        }
        let filed: Vec<BTreeMap<String, String>> = samples[&*kind.form_code().to_ascii_lowercase()]
            .iter()
            .map(|draft| agent::field_map(kind, draft).expect("sample maps"))
            .collect();
        for entry in &def.boxes {
            if (entry.computed || entry.required == "computed")
                && open.contains(&entry.key)
                && filed
                    .iter()
                    .filter_map(|map| map.get(&entry.key))
                    .all(|value| holds_nothing(value))
            {
                shut.insert((package.to_string(), entry.key.clone()));
            }
        }
    }
    let listed: BTreeSet<(String, String)> = RIGHT_AS_THEY_ARE
        .iter()
        .map(|(package, key, _)| (package.to_string(), key.to_string()))
        .chain(IN_REPAIR.iter().flat_map(|(package, keys)| {
            keys.iter()
                .map(|key| (package.to_string(), key.to_string()))
        }))
        .collect();
    let unknown: Vec<_> = shut.difference(&listed).collect();
    assert!(
        unknown.is_empty(),
        "shut as computed, always zero, and open on the official page: {unknown:#?}\n\
         Let the filer type it (probe.rs FILER_TYPED), or say why not in RIGHT_AS_THEY_ARE."
    );
    let done: Vec<_> = listed.difference(&shut).collect();
    assert!(
        done.is_empty(),
        "no longer shut and zero; take it out of the list: {done:#?}"
    );
}
