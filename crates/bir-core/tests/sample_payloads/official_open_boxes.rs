//! A box shut because the form works it out must really be worked out.
//!
//! `tests/fixtures/official-open-boxes.json` lists, per form, the boxes a
//! person can type in on the official 7.9.6 page at some time: open in the
//! page's markup, or opened by one of its scripts (an answer, the row above).
//! A box that is shut as the page shows it, such as 2550M's copies of Items
//! 13A and 15 in Schedules 4 and 5, is not one.
//! A box of that list which the app shuts as computed, and which no sample
//! draft files as anything but zero or blank, cannot be filled at all: its
//! amount never reaches the return.

use std::collections::{BTreeMap, BTreeSet};

use bir_core::forms::agent::{self, AgentFormKind};

/// Such a box that is right as it is: form, box, why.
const RIGHT_AS_THEY_ARE: &[(&str, &str, &str)] = &[];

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
