//! Region / province / city options of the excise returns' "Place of
//! Production" and "Place of Removal" items (2200S, 2200AN, ...).
//!
//! `data/excise-places.json` is the official `xml/region.xml`,
//! `province.xml` and `city.xml` (eBIRForms 7.9.6.2.1). Each page keeps the
//! rows whose form-type column contains its own code (`indexOf('2200S')`)
//! and fills its selects with `value=<code>` behind a `00` placeholder.
//! The names are for the page and the print; the upload carries the codes. An
//! `Ñ` is written out here (`DASMARIÑAS`), where those files hold a `?`.

use std::collections::BTreeMap;
use std::sync::OnceLock;

use serde::Deserialize;

#[derive(Deserialize)]
struct Places {
    regions: Vec<(String, String, String)>,
    provinces: Vec<(String, String, String, String)>,
    cities: Vec<(String, String, String, String, String)>,
}

fn places() -> &'static Places {
    static PLACES: OnceLock<Places> = OnceLock::new();
    PLACES.get_or_init(|| {
        serde_json::from_str(include_str!("../../data/excise-places.json"))
            .expect("excise-places.json is valid")
    })
}

/// `(code, name)` of the regions a form's page offers.
pub fn regions(form: &str) -> Vec<(&'static str, &'static str)> {
    places()
        .regions
        .iter()
        .filter(|(_, _, forms)| forms.contains(form))
        .map(|(code, name, _)| (code.as_str(), name.as_str()))
        .collect()
}

/// `(code, name)` of a region's provinces (`getProvince`).
pub fn provinces(form: &str, region: &str) -> Vec<(&'static str, &'static str)> {
    places()
        .provinces
        .iter()
        .filter(|(r, _, _, forms)| r == region && forms.contains(form))
        .map(|(_, code, name, _)| (code.as_str(), name.as_str()))
        .collect()
}

/// `(code, name)` of a province's cities (`getCity`).
pub fn cities(form: &str, region: &str, province: &str) -> Vec<(&'static str, &'static str)> {
    places()
        .cities
        .iter()
        .filter(|(r, p, _, _, forms)| r == region && p == province && forms.contains(form))
        .map(|(_, _, code, name, _)| (code.as_str(), name.as_str()))
        .collect()
}

/// A region, province and city the page's three selects can hold together.
pub fn is_official_place(form: &str, region: &str, province: &str, city: &str) -> bool {
    regions(form).iter().any(|(code, _)| *code == region)
        && provinces(form, region)
            .iter()
            .any(|(code, _)| *code == province)
        && cities(form, region, province)
            .iter()
            .any(|(code, _)| *code == city)
}

/// The name shown for a code, if any.
pub fn place_name(code: &str) -> Option<&'static str> {
    let p = places();
    p.regions
        .iter()
        .find(|r| r.0 == code)
        .map(|r| r.1.as_str())
        .or_else(|| {
            p.provinces
                .iter()
                .find(|r| r.1 == code)
                .map(|r| r.2.as_str())
        })
        .or_else(|| p.cities.iter().find(|r| r.2 == code).map(|r| r.3.as_str()))
}

/// Region, province and city codes of one place item.
#[derive(Debug, Clone, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
pub struct ExcisePlace {
    pub region: String,
    pub province: String,
    pub city: String,
}

impl ExcisePlace {
    /// The select values: `00` for an unselected level.
    pub fn values(&self) -> [String; 3] {
        let value = |code: &str| {
            if code.is_empty() {
                "00".to_string()
            } else {
                code.to_string()
            }
        };
        [
            value(&self.region),
            value(&self.province),
            value(&self.city),
        ]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn place_lists_follow_the_official_xml() {
        assert_eq!(regions("2200S").len(), 17);
        let ncr = regions("2200S")
            .into_iter()
            .find(|(_, name)| name.contains("NCR"))
            .map(|(code, _)| code)
            .expect("NCR");
        let provinces = provinces("2200S", ncr);
        assert!(!provinces.is_empty());
        let (province, _) = provinces[0];
        let (city, _) = cities("2200S", ncr, province)[0];
        assert!(is_official_place("2200S", ncr, province, city));
        assert!(!is_official_place("2200S", ncr, province, "999999999"));
    }

    #[test]
    fn every_place_name_is_whole_and_the_same_in_both_lists() {
        let places = places();
        let names = (places.regions.iter().map(|row| &row.1))
            .chain(places.provinces.iter().map(|row| &row.2))
            .chain(places.cities.iter().map(|row| &row.3));
        for name in names {
            assert!(!name.contains(['?', '\u{fffd}']), "{name}");
        }
        assert_eq!(place_name("042106000"), Some("DASMARIÑAS"));
        assert_eq!(place_name("043411000"), Some("LOS BAÑOS"));
        for (_, province, ..) in &places.provinces {
            let mut here: Vec<_> = (places.cities.iter())
                .filter(|row| row.1 == *province)
                .map(|row| (row.2.clone(), row.3.clone()))
                .collect();
            let mut there: Vec<_> = crate::reference::get_cities_for_province(province)
                .into_iter()
                .map(|city| (city.code, city.name))
                .collect();
            here.sort();
            there.sort();
            assert_eq!(here, there, "province {province}");
        }
    }
}

/// One line for a printed comb that several items share: each `(slot,
/// text)` starts at its slot and is cut one slot short of the next part (and
/// at `width`), so the values sit under their own captions.
fn shared_comb_line(parts: &[(usize, &str)], width: usize) -> String {
    let mut slots = vec![' '; width];
    for (index, (start, text)) in parts.iter().enumerate() {
        let end = parts
            .get(index + 1)
            .map_or(width, |(next, _)| next.saturating_sub(1))
            .min(width);
        for (slot, ch) in (*start..end).zip(text.trim().chars()) {
            slots[slot] = ch;
        }
    }
    slots.into_iter().collect::<String>().trim_end().to_string()
}

/// The boxes of a comb that Region, Province and City share, by the first of
/// each and the comb's number of boxes.
pub type PlaceBoxes = ([usize; 3], usize);

/// Item 10 or 11 of a sheet whose region, province and city share one comb
/// under the captions Region, Province and City: their names, each in its own
/// boxes (see [`shared_comb`]).
pub fn shared_place_comb(
    key: &str,
    place: [&str; 3],
    (first, boxes): PlaceBoxes,
) -> BTreeMap<String, String> {
    let [region, province, city] = place;
    let names = super::print_map::place_names(region, province, city);
    let items: Vec<(usize, &str)> = first
        .into_iter()
        .zip(names.iter().map(String::as_str))
        .collect();
    shared_comb(key, &items, boxes)
}

/// The values of a printed comb that several items share, under its `key`:
/// each of `items` (its first box and its text) a letter a box from there on.
/// An item longer than its own boxes, which end where the next item's start,
/// prints whole over them: it goes under `{key}@{first box}-{last box}`.
pub fn shared_comb(key: &str, items: &[(usize, &str)], boxes: usize) -> BTreeMap<String, String> {
    let mut values = BTreeMap::new();
    let mut letters = Vec::new();
    for (index, (first, text)) in items.iter().enumerate() {
        let end = items.get(index + 1).map_or(boxes, |(next, _)| *next);
        let text = text.trim();
        if text.chars().count() <= end - first {
            letters.push((*first, text));
        } else {
            values.insert(format!("{key}@{first}-{}", end - 1), text.to_string());
        }
    }
    let mut line = vec![' '; boxes];
    for (first, text) in letters {
        for (slot, ch) in line[first..].iter_mut().zip(text.chars()) {
            *slot = ch;
        }
    }
    let line: String = line.into_iter().collect();
    values.insert(key.to_string(), line.trim_end().to_string());
    values
}

/// The contact number and email that share one printed comb (2200-A,
/// 2200-C, 2200-P, 1707-A): the number from slot 0, the email from
/// `email_slot`, as [`shared_comb_line`] places them. When either part would
/// be cut, the whole value is returned instead (number padded to the email
/// slot, or followed by one space when it is longer), so the print filler
/// prints the full line in smaller type rather than losing characters.
pub fn contact_email_comb_line(
    contact: &str,
    email: &str,
    email_slot: usize,
    width: usize,
) -> String {
    let (contact, email) = (contact.trim(), email.trim());
    if email.is_empty() {
        return contact.to_string();
    }
    let contact_fits = contact.chars().count() < email_slot;
    let email_fits = email_slot + email.chars().count() <= width;
    if contact_fits && email_fits {
        return shared_comb_line(&[(0, contact), (email_slot, email)], width);
    }
    if contact.chars().count() < email_slot {
        format!("{contact:<email_slot$}{email}")
    } else {
        format!("{contact} {email}")
    }
}

#[cfg(test)]
mod shared_comb_tests {
    use super::{contact_email_comb_line, shared_comb, shared_comb_line, shared_place_comb};

    fn values(pairs: &[(&str, &str)]) -> std::collections::BTreeMap<String, String> {
        pairs
            .iter()
            .map(|(key, value)| (key.to_string(), value.to_string()))
            .collect()
    }

    #[test]
    fn a_shared_comb_keeps_every_item_whole_in_its_own_boxes() {
        // A text that fills its boxes to the last one, one a letter longer.
        assert_eq!(
            shared_comb(
                "line",
                &[(0, "09171234567"), (12, "RETAIL"), (20, "4711")],
                24
            ),
            values(&[("line", "09171234567 RETAIL  4711")])
        );
        assert_eq!(
            shared_comb("line", &[(0, "0917"), (4, "12345"), (8, "4711")], 12),
            values(&[("line", "0917    4711"), ("line@4-7", "12345")])
        );
        assert_eq!(
            shared_comb("line", &[(0, "12345"), (4, ""), (8, "47111")], 12),
            values(&[("line", ""), ("line@0-3", "12345"), ("line@8-11", "47111")])
        );
        assert_eq!(
            shared_comb("line", &[(0, " "), (4, "")], 8),
            values(&[("line", "")])
        );
    }

    #[test]
    fn a_place_prints_its_names_each_in_its_own_boxes() {
        let boxes = ([0, 5, 24], 40);
        assert_eq!(
            shared_place_comb("place", ["130000000", "137400000", "137404000"], boxes),
            values(&[("place", "NCR  NCR THIRD DISTRICT QUEZON CITY"),])
        );
        assert_eq!(
            shared_place_comb("place", ["040000000", "", "00"], boxes),
            values(&[("place", ""), ("place@0-4", "REGION IV-A")])
        );
    }

    #[test]
    fn contact_email_line_keeps_long_values_whole() {
        assert_eq!(
            contact_email_comb_line("0917", "a@b.ph", 12, 40),
            "0917        a@b.ph"
        );
        let long = "andrea.mae.galang.accounting@example.com.ph";
        assert_eq!(
            contact_email_comb_line("09171234567", long, 12, 40),
            format!("09171234567 {long}")
        );
        assert_eq!(
            contact_email_comb_line("(02) 8123-4567 loc 89", "a@b.ph", 12, 40),
            "(02) 8123-4567 loc 89 a@b.ph"
        );
        assert_eq!(contact_email_comb_line("", "", 12, 40), "");
    }

    #[test]
    fn parts_start_at_their_slots_and_stop_before_the_next() {
        assert_eq!(
            shared_comb_line(&[(0, "0917123"), (4, "a@b.ph")], 12),
            "091 a@b.ph"
        );
        assert_eq!(shared_comb_line(&[(0, ""), (2, "xyz")], 4), "  xy");
    }
}
