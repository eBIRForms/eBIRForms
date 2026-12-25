//! The print-zero-default key catalog derived from committed sheet data.

use std::collections::BTreeMap;

use crate::SheetData;

fn is_text_only_caption(caption: &str) -> bool {
    (caption.contains("legal basis")
        || caption.contains("registered activity")
        || caption.contains("description")
        || caption.contains("specify"))
        && !caption.contains("amount")
        && !caption.contains("tax")
        && !caption.contains("rate")
        && !caption.contains("number")
        && !caption.contains("no.")
}

/// The printed writer keys of one loaded sheet, paired with whether their
/// printed captions describe non-numeric text boxes. This carries forward
/// `bir-print`'s RULES 7 contract without reading writer-cells HTML metadata.
pub fn printed_writer_keys_for(data: &SheetData) -> BTreeMap<String, bool> {
    let mut keys = BTreeMap::new();
    for join in &data.writer_cells.joins {
        let caption = join
            .printed
            .as_deref()
            .unwrap_or_default()
            .to_ascii_lowercase();
        keys.insert(join.writer_key.clone(), is_text_only_caption(&caption));
    }
    for join in &data.writer_cells.derived_joins {
        // key/line/concat entries and a rate's whole and tenths parts
        // correspond to joins in the HTML writer; short-date/tick operations
        // were xbox or special fills there, not text joins.
        if !matches!(
            join.op,
            crate::derived::DerivedJoinOp::Line { .. }
                | crate::derived::DerivedJoinOp::Concat { .. }
                | crate::derived::DerivedJoinOp::Key { .. }
                | crate::derived::DerivedJoinOp::Whole { .. }
                | crate::derived::DerivedJoinOp::Tenths { .. }
        ) {
            continue;
        }
        let caption = join
            .printed
            .as_deref()
            .unwrap_or_default()
            .to_ascii_lowercase();
        keys.insert(join.writer_key.clone(), is_text_only_caption(&caption));
    }
    for join in &data.writer_cells.money_joins {
        keys.insert(join.writer_key.clone(), false);
    }
    keys
}

/// Every official writer key mapped to a printed text or money box on `slug`.
/// An unknown or invalid committed slug answers an empty map, as the HTML
/// metadata version did.
pub fn printed_writer_keys(slug: &str) -> BTreeMap<String, bool> {
    crate::embedded_sheet(slug)
        .map(|data| printed_writer_keys_for(&data))
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The keys that print only on a page carrying nothing but its header,
    /// which the sheets leave out.
    const HEADER_ONLY_PAGE_KEYS: [(&str, &str); 2] = [
        ("1601eq-2019", "derived:tin_digits"),
        ("1602q-2019", "frm1602Q:txtPage3Agent"),
    ];

    /// The keys of the boxes the frozen pages name no answer for or only draw
    /// (`convert/drawn_boxes.rs`): the sheets alone print them.
    const SHEET_ONLY_KEYS: [(&str, &str); 14] = [
        ("1701ms-2024", "frm1701MS:authorizeRepresentative"),
        ("1701ms-2024", "frm1701MS:printedName"),
        ("1702mx-2018c", "derived:atc_description"),
        ("1702rt-2018c", "derived:atc_description"),
        ("2550m-2007", "derived:line:tax_relief_specify"),
        ("2550m-2007", "derived:sched1_industry1"),
        ("2550m-2007", "derived:sched1_industry2"),
        ("2550m-2007", "derived:sched1_industry3"),
        ("2550m-2007", "derived:sched1_industry4"),
        ("2550m-2007", "txtAmountInputnotDirectSched5"),
        ("2550m-2007", "txtInputTaxnotDirectSched4"),
        ("2550q-2024", "frm2550qv2024:sched2AmountInputTax"),
        ("2550q-2024", "frm2550qv2024:sched2TotalSales"),
        ("2550q-2024", "frm2550qv2024:sched2VatExemptSale"),
    ];

    #[test]
    fn printed_writer_keys_match_the_html_metadata_contract() {
        for slug in crate::embedded_slugs() {
            let mut committed = printed_writer_keys(slug);
            let mut html = bir_print::frozen_html::printed_writer_keys(slug);
            for (_, key) in SHEET_ONLY_KEYS.iter().filter(|(s, _)| *s == slug) {
                assert!(!html.contains_key(*key), "{slug}: the page names {key}");
                assert!(committed.remove(*key).is_some(), "{slug}: {key} is stale");
            }
            for (_, key) in HEADER_ONLY_PAGE_KEYS.iter().filter(|(s, _)| *s == slug) {
                assert!(html.remove(*key).is_some(), "{slug}: {key} is stale");
            }
            if committed != html {
                let extra: Vec<_> = committed
                    .keys()
                    .filter(|key| !html.contains_key(*key))
                    .collect();
                let missing: Vec<_> = html
                    .keys()
                    .filter(|key| !committed.contains_key(*key))
                    .collect();
                let different: Vec<_> = committed
                    .keys()
                    .filter(|key| {
                        html.get(*key)
                            .is_some_and(|value| committed[*key] != *value)
                    })
                    .collect();
                panic!("{slug}: extra={extra:?} missing={missing:?} different={different:?}");
            }
        }
    }
}
