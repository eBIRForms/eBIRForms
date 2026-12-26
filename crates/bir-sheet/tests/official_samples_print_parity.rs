//! Sheet-data equivalent of the 1702MX official-sample print parity test.
//!
//! The input is the same print map the HTML writer consumes. Values are read
//! from `FilledSheet` cells rather than HTML nodes, while the comparison keeps
//! the oracle's amount, TIN, checkbox and date semantics.

use bir_core::official_xml;
use bir_sheet::{FilledCell, FilledSheet, MoneyCells};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .expect("repo root")
}

fn cell_text(cell: &FilledCell) -> String {
    let mut runs: Vec<_> = cell.runs.iter().collect();
    runs.sort_by_key(|run| run.slot_index.unwrap_or(u32::MAX));
    runs.iter()
        .map(|run| run.text.text.as_str())
        .collect::<Vec<_>>()
        .join("")
}

/// Every printed cell value in the filled sheet, keyed by the frozen sheet's
/// stable cell id. Official pages win over cloned continuation cells.
fn all_printed_cells(sheet: &FilledSheet) -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    for paper in &sheet.papers {
        for page in &paper.pages {
            for cell in &page.cells {
                out.entry(cell.cell.id.clone())
                    .or_insert_with(|| cell_text(cell));
            }
        }
        for strip in &paper.strips {
            for cell in &strip.cells {
                out.entry(cell.cell.id.clone())
                    .or_insert_with(|| cell_text(cell));
            }
        }
    }
    out
}

/// The signed number an amount text holds: commas and spaces dropped,
/// `(123)` and `-123` both negative. `None` for anything that is not a number.
fn amount_value(s: &str) -> Option<f64> {
    let trimmed = s.trim();
    if trimmed.is_empty() {
        return None;
    }
    let (negative, inner) = match trimmed.strip_prefix('(').and_then(|v| v.strip_suffix(')')) {
        Some(inner) => (true, inner.trim()),
        None => match trimmed.strip_prefix('-') {
            Some(rest) => (true, rest.trim()),
            None => (false, trimmed),
        },
    };
    let cleaned: String = inner
        .chars()
        .filter(|&c| c != ',' && !c.is_whitespace())
        .collect();
    if cleaned.is_empty() || !cleaned.chars().all(|c| c.is_ascii_digit() || c == '.') {
        return None;
    }
    let magnitude: f64 = cleaned.parse().ok()?;
    Some(if negative { -magnitude } else { magnitude })
}

/// What a joined key holds, which decides how its print is compared.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Kind {
    Amount,
    Tin,
    Text,
}

/// The 1702MX amount keys, from the official layout: its `numbertext`
/// entries and the controls the official page starts at `0`.
fn official_amount_keys() -> BTreeSet<String> {
    let path = repo_root().join("crates/bir-core/data/official-xml/1702mx-v2018c.json");
    let layout: Value =
        serde_json::from_str(&std::fs::read_to_string(path).expect("1702mx layout"))
            .expect("parse 1702mx layout");
    layout["entries"]
        .as_array()
        .expect("layout entries")
        .iter()
        .filter(|entry| {
            entry.get("number").is_some() || matches!(entry["default"].as_str(), Some("0" | "0.00"))
        })
        .filter_map(|entry| entry["key"].as_str().map(str::to_string))
        .collect()
}

/// An official value written the way `formatCurrency()` writes an amount:
/// grouped digits with two decimals.
fn is_currency_text(s: &str) -> bool {
    let body = s.trim();
    let body = body.strip_prefix('-').unwrap_or(body);
    let Some((whole, cents)) = body.split_once('.') else {
        return false;
    };
    cents.len() == 2
        && cents.bytes().all(|b| b.is_ascii_digit())
        && !whole.is_empty()
        && whole.bytes().all(|b| b.is_ascii_digit() || b == b',')
}

fn kind_of(key: &str, official: &str, amounts: &BTreeSet<String>) -> Kind {
    if amounts.contains(key) || is_currency_text(official) {
        Kind::Amount
    } else if key.to_ascii_uppercase().contains("TIN") {
        Kind::Tin
    } else {
        Kind::Text
    }
}

fn values_match(official: &str, printed: &str, kind: Kind) -> bool {
    let off = official.trim();
    let prt = printed.trim();
    if off == prt {
        return true;
    }
    match kind {
        Kind::Amount => {
            // Official untouched zero amount boxes print blank; typed or
            // computed zero may print as zero.
            if amount_value(off) == Some(0.0) && prt.is_empty() {
                return true;
            }
            match (amount_value(off), amount_value(prt)) {
                (Some(a), Some(b)) => (a - b).abs() < 1e-6,
                _ => false,
            }
        }
        Kind::Tin => {
            let digits = |s: &str| s.chars().filter(char::is_ascii_digit).collect::<String>();
            off.chars().all(|c| c.is_ascii_digit())
                && prt
                    .chars()
                    .all(|c| c.is_ascii_digit() || c == '-' || c == ' ')
                && digits(off) == digits(prt)
        }
        Kind::Text => false,
    }
}

/// Official keys in `1702MX` that are not joined on the 4-page sheet and may
/// stay blank. No joined key is exempted.
const MX_ALLOWED_UNJOINED_BLANK: &[&str] = &[
    "frm1702MX:drpPg3Sc1I11CB",
    "frm1702MX:txtPg2Pt4I34SpecialTaxRate",
    "frm1702MX:txtPg2Sc2It14B",
    "frm1702MX:txtPg2Sc2It14C",
    "frm1702MX:txtPg2Pt4I35CA",
    "frm1702MX:txtPg2Pt4I35CB",
    "frm1702MX:txtPg2Pt4I35CC",
    "frm1702MX:txtPg2Pt4I36CA",
    "frm1702MX:txtPg2Pt4I36CB",
    "frm1702MX:txtPg2Pt4I36CC",
];

fn first_cell<'a>(cells: &'a BTreeMap<String, String>, ids: &[String]) -> &'a str {
    ids.first()
        .and_then(|id| cells.get(id))
        .map(String::as_str)
        .unwrap_or("")
}

fn money_text(cells: &BTreeMap<String, String>, money: &MoneyCells) -> String {
    if let Some(decimal) = money.decimal_html_id.as_ref() {
        return cells.get(decimal).cloned().unwrap_or_default();
    }
    let peso = cells
        .get(money.peso_html_id.as_str())
        .map(String::as_str)
        .unwrap_or("")
        .trim();
    let cent = money
        .cent_html_id
        .as_ref()
        .and_then(|id| cells.get(id))
        .map(String::as_str)
        .unwrap_or("")
        .trim();
    if peso.is_empty() && cent.is_empty() {
        String::new()
    } else if cent.is_empty() {
        peso.to_string()
    } else {
        format!("{peso}.{cent}")
    }
}

/// The base official layout plus the Schedule 6 modal rows present in this
/// sample plaintext, mirroring `Form1702MXDraft::official_layout` without
/// requiring the draft object that produced the committed fixture map.
fn layout_for_official_text(plaintext: &str) -> Result<official_xml::OfficialLayout, String> {
    use bir_core::forms::official_inputs::{RowInsertion, extend_layout};
    use official_xml::Entry;

    let base = official_xml::layout("1702mx-v2018c").map_err(|error| error.to_string())?;
    let rows = (1..=99)
        .filter(|n| plaintext.contains(&format!("frm1702MX:txtPg6Sc6_{n}Col1=")))
        .collect::<Vec<_>>();
    if rows.is_empty() {
        return Ok(base.clone());
    }
    let key_of = |entry: &Entry| match entry {
        Entry::Bool { key, .. } | Entry::Value { key, .. } => key.clone(),
    };
    let subtotal = "frm1702MX:txtPg6Sc6_SubTotalCA";
    let at = base
        .entries
        .iter()
        .position(|entry| key_of(entry) == subtotal)
        .filter(|&at| at > 0)
        .ok_or_else(|| format!("no entry ahead of {subtotal}"))?;
    let mut copies = Vec::new();
    for n in rows {
        for column in 1..=6 {
            let id = format!("frm1702MX:txtPg6Sc6_{n}Col{column}");
            let template = if column <= 2 {
                "frm1702MX:txtPg3Sc6I4description"
            } else {
                subtotal
            };
            copies.push((template.to_string(), id));
        }
    }
    extend_layout(
        base,
        &[RowInsertion {
            after: key_of(&base.entries[at - 1]),
            copies,
        }],
    )
}

fn verify_1702mx_sample(stem: &str) -> Vec<String> {
    let root = repo_root();
    let fixture = bir_sheet_test_fixtures::print_map_sample("1702mx-2018c", stem)
        .unwrap_or_else(|| panic!("print-map fixture {stem}"));
    let sheet = bir_sheet::embedded_sheet("1702mx-2018c").expect("embedded 1702mx");
    let filled = bir_sheet::fill_sheet(&sheet, &fixture.fields).expect("fill 1702mx");
    let cells = all_printed_cells(&filled);
    let map = &fixture.fields;

    let official_path = root
        .join("crates/bir-core/tests/sample-payloads")
        .join(format!("{stem}.official.xml"));
    let official_text = std::fs::read_to_string(&official_path).expect("official xml");
    let layout = layout_for_official_text(&official_text).expect("1702mx layout");
    let official = official_xml::read(&layout, &official_text).expect("official parse");

    let wc = &sheet.writer_cells;
    let allowed_unjoined: BTreeSet<&str> = MX_ALLOWED_UNJOINED_BLANK.iter().copied().collect();
    let amounts = official_amount_keys();
    let mut failures = Vec::new();

    // 1. Plain and comb text joins.
    for join in &wc.joins {
        let key = join.writer_key.as_str();
        assert!(
            !allowed_unjoined.contains(key),
            "key {key} is in MX_ALLOWED_UNJOINED_BLANK but is joined"
        );
        if key.starts_with("derived:") {
            let expected = map.get(key).map(String::as_str).unwrap_or("");
            let printed = first_cell(&cells, &join.html_ids);
            // A name prints in capitals, on two lines where one is short.
            let named = key == "derived:atc_description"
                && printed.replace('\n', " ") == expected.to_ascii_uppercase();
            if !named && !values_match(expected, printed, kind_of(key, expected, &amounts)) {
                failures.push(format!(
                    "{stem} derived {key}: map={expected:?} printed={printed:?}"
                ));
            }
            continue;
        }
        // The stacked address comb wraps line 1 onto lines 2/3.
        if key == "frm1702MX:txtPg1Pt1I10RegisteredAddress" {
            let off = official.get(key).map(String::as_str).unwrap_or("").trim();
            let combined = ["p1c40", "p1c41", "p1c42"]
                .iter()
                .filter_map(|id| cells.get(*id).map(|s| s.trim()))
                .filter(|s| !s.is_empty())
                .collect::<Vec<_>>()
                .join(" ");
            if off != combined {
                failures.push(format!(
                    "{stem} stacked address {key}: official={off:?} printed={combined:?}"
                ));
            }
            continue;
        }
        if key == "frm1702MX:txtPg1Pt1I10RegisteredAddress2"
            || key == "frm1702MX:txtPg1Pt1I10RegisteredAddress3"
        {
            continue;
        }
        let off = official.get(key).map(String::as_str).unwrap_or("");
        let printed = first_cell(&cells, &join.html_ids);
        let kind = if key == "frm1702MX:txtPg1P2I23NumOfAttachments" {
            Kind::Amount
        } else {
            kind_of(key, off, &amounts)
        };
        if !values_match(off, printed, kind) {
            failures.push(format!(
                "{stem} join {key}: official={off:?} printed={printed:?}"
            ));
        }
    }

    // 2. Peso joins and money joins.
    for join in &wc.peso_joins {
        let key = join.writer_key.as_str();
        let off = official.get(key).map(String::as_str).unwrap_or("");
        let printed = first_cell(&cells, &join.html_ids);
        if !values_match(off, printed, Kind::Amount) {
            failures.push(format!(
                "{stem} peso join {key}: official={off:?} printed={printed:?}"
            ));
        }
    }
    for join in &wc.money_joins {
        let key = join.writer_key.as_str();
        let off = official.get(key).map(String::as_str).unwrap_or("");
        let printed = join
            .cells
            .first()
            .map(|money| money_text(&cells, money))
            .unwrap_or_default();
        if !values_match(off, &printed, Kind::Amount) {
            failures.push(format!(
                "{stem} money join {key}: official={off:?} printed={printed:?}"
            ));
        }
    }

    // 3. Checkboxes: the frozen sheet prints `X` when selected.
    for join in &wc.xbox_joins {
        let key = join.writer_key.as_str();
        let off = official.get(key).map(String::as_str).unwrap_or("false");
        let off_bool = off.eq_ignore_ascii_case("true") || off == "1";
        let printed = first_cell(&cells, &join.html_ids);
        let printed_bool =
            printed.eq_ignore_ascii_case("true") || printed.eq_ignore_ascii_case("X");
        if off_bool != printed_bool {
            failures.push(format!(
                "{stem} xbox {key}: official={off:?} printed={printed:?}"
            ));
        }
    }

    // 4. Date joins (`MM/DD/YYYY`).
    for join in &wc.date_joins {
        let key = join.writer_key.as_str();
        let mm = cells
            .get(&join.mm_html_id)
            .map(String::as_str)
            .unwrap_or("")
            .trim();
        let dd = join
            .dd_html_id
            .as_ref()
            .and_then(|id| cells.get(id))
            .map(String::as_str)
            .unwrap_or("")
            .trim();
        let yyyy = cells
            .get(&join.yyyy_html_id)
            .map(String::as_str)
            .unwrap_or("")
            .trim();
        let off = official.get(key).map(String::as_str).unwrap_or("").trim();
        let printed = if mm.is_empty() && dd.is_empty() && yyyy.is_empty() {
            String::new()
        } else {
            format!("{mm}/{dd}/{yyyy}")
        };
        if off != printed {
            failures.push(format!(
                "{stem} date {key}: official={off:?} printed={printed:?}"
            ));
        }
    }

    failures
}

#[test]
fn form_1702mx_official_samples_print_every_joined_key_exact() {
    let mut all_failures = Vec::new();
    all_failures.extend(verify_1702mx_sample("1702MX-1225"));
    all_failures.extend(verify_1702mx_sample("1702MX-0625-fiscal"));
    all_failures.extend(verify_1702mx_sample("1702MX-1225-sched6"));
    assert!(
        all_failures.is_empty(),
        "1702MX official sample print mismatches ({}):\n{}",
        all_failures.len(),
        all_failures.join("\n")
    );
}
