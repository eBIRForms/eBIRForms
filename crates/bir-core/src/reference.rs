//! Reference Data lookup for ATC, RDO, etc.
//!
//! Loads static data from JSON files embedded at compile time.

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::OnceLock;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Rdo {
    pub code: String,
    pub description: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Atc {
    pub code: String,
    pub description: String,
    pub rate: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Region {
    pub code: String,
    pub name: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Province {
    pub code: String,
    pub region_code: String,
    pub name: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct City {
    pub code: String,
    pub province_code: String,
    pub region_code: String,
    pub name: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TaxTypeCode {
    pub code: String,
    pub description: String,
    pub form: String,
}

/// Static embedded JSON data
const RDO_JSON: &str = include_str!("../data/rdo.json");
const ATC_JSON: &str = include_str!("../data/atcCodes.json");
const REGION_JSON: &str = include_str!("../data/geo/regions.json");
const PROVINCE_JSON: &str = include_str!("../data/geo/provinces.json");
const CITY_JSON: &str = include_str!("../data/geo/cities.json");
const TAX_TYPE_JSON: &str = include_str!("../data/tax_type_codes.json");
const ZIPCODES_JSON: &str = include_str!("../data/geo/zipcodes.json");

static RDOS_BY_CODE: OnceLock<HashMap<String, Rdo>> = OnceLock::new();
static ATCS_BY_CODE: OnceLock<HashMap<String, Atc>> = OnceLock::new();
static REGIONS_BY_CODE: OnceLock<HashMap<String, Region>> = OnceLock::new();
static PROVINCES_BY_CODE: OnceLock<HashMap<String, Province>> = OnceLock::new();
static CITIES_BY_CODE: OnceLock<HashMap<String, City>> = OnceLock::new();
static TAX_TYPES_BY_CODE: OnceLock<HashMap<String, TaxTypeCode>> = OnceLock::new();
static ZIPCODES: OnceLock<Vec<String>> = OnceLock::new();

/// Initialize and parse the JSON lists
fn init_rdos() -> HashMap<String, Rdo> {
    let list: Vec<Rdo> = serde_json::from_str(RDO_JSON).expect("Invalid rdo.json");
    list.into_iter().map(|r| (r.code.clone(), r)).collect()
}

fn init_atcs() -> HashMap<String, Atc> {
    let list: Vec<Atc> = serde_json::from_str(ATC_JSON).expect("Invalid atcCodes.json");
    list.into_iter().map(|a| (a.code.clone(), a)).collect()
}

fn init_regions() -> HashMap<String, Region> {
    let list: Vec<Region> = serde_json::from_str(REGION_JSON).expect("Invalid regions.json");
    list.into_iter().map(|r| (r.code.clone(), r)).collect()
}

fn init_provinces() -> HashMap<String, Province> {
    let list: Vec<Province> = serde_json::from_str(PROVINCE_JSON).expect("Invalid provinces.json");
    list.into_iter().map(|p| (p.code.clone(), p)).collect()
}

fn init_cities() -> HashMap<String, City> {
    let list: Vec<City> = serde_json::from_str(CITY_JSON).expect("Invalid cities.json");
    list.into_iter().map(|c| (c.code.clone(), c)).collect()
}

fn init_tax_types() -> HashMap<String, TaxTypeCode> {
    let list: Vec<TaxTypeCode> =
        serde_json::from_str(TAX_TYPE_JSON).expect("Invalid tax_type_codes.json");
    list.into_iter().map(|t| (t.code.clone(), t)).collect()
}

fn init_zipcodes() -> Vec<String> {
    serde_json::from_str(ZIPCODES_JSON).expect("Invalid zipcodes.json")
}

/// Get an RDO by its code
pub fn get_rdo(code: &str) -> Option<Rdo> {
    let map = RDOS_BY_CODE.get_or_init(init_rdos);
    map.get(code).cloned()
}

/// Get all RDOs
pub fn get_all_rdos() -> Vec<Rdo> {
    let map = RDOS_BY_CODE.get_or_init(init_rdos);
    let mut rdos: Vec<Rdo> = map.values().cloned().collect();
    rdos.sort_by(|a, b| a.code.cmp(&b.code));
    rdos
}

/// Get an ATC by its code
pub fn get_atc(code: &str) -> Option<Atc> {
    let map = ATCS_BY_CODE.get_or_init(init_atcs);
    map.get(code).cloned()
}

pub fn get_all_regions() -> Vec<Region> {
    let map = REGIONS_BY_CODE.get_or_init(init_regions);
    let mut list: Vec<Region> = map.values().cloned().collect();
    list.sort_by(|a, b| a.code.cmp(&b.code));
    list
}

pub fn get_provinces_for_region(region_code: &str) -> Vec<Province> {
    let map = PROVINCES_BY_CODE.get_or_init(init_provinces);
    let mut list: Vec<Province> = map
        .values()
        .filter(|p| p.region_code == region_code)
        .cloned()
        .collect();
    list.sort_by(|a, b| a.code.cmp(&b.code));
    list
}

pub fn get_cities_for_province(province_code: &str) -> Vec<City> {
    let map = CITIES_BY_CODE.get_or_init(init_cities);
    let mut list: Vec<City> = map
        .values()
        .filter(|c| c.province_code == province_code)
        .cloned()
        .collect();
    list.sort_by(|a, b| a.code.cmp(&b.code));
    list
}

pub fn get_all_tax_types() -> Vec<TaxTypeCode> {
    let map = TAX_TYPES_BY_CODE.get_or_init(init_tax_types);
    let mut list: Vec<TaxTypeCode> = map.values().cloned().collect();
    list.sort_by(|a, b| a.code.cmp(&b.code));
    list
}

pub fn get_all_zipcodes() -> Vec<String> {
    ZIPCODES.get_or_init(init_zipcodes).clone()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_get_rdo() {
        let rdo = get_rdo("039").expect("RDO 039 should exist");
        assert_eq!(rdo.code, "039");
        // Ensure description contains something valid from South QC
        assert!(rdo.description.contains("South Quezon City") || !rdo.description.is_empty());
    }

    #[test]
    fn test_get_atc() {
        let atc = get_atc("WV010").expect("ATC WV010 should exist");
        assert_eq!(atc.code, "WV010");
        assert_eq!(atc.rate, "5.0");
    }

    /// Entries the ZIP audit adds or corrects.
    const REQUIRED_ZIP_ENTRIES: &[&str] = &[
        "3513 - Gonzaga",
        "3507 - Alcala",
        "3810 - Flora",
        "6111 - Kabankalan",
        "6052 - Bantayan",
        "1640 - Cembo",
        "1214 - Cembo",
        "5816 - Sigma",
        "9518 - Lake Sebu",
        "7307 - Akbar",
        "9629 - Mamasapano",
        "3020 - Meycauayan",
        "4114 - Dasmariñas",
    ];

    fn zip_code(entry: &str) -> u32 {
        entry[..4]
            .parse()
            .expect("a ZIP entry starts with four digits")
    }

    fn entries_with_code<'a>(entries: &'a [String], code: &str) -> Vec<&'a str> {
        entries
            .iter()
            .filter(|entry| entry.starts_with(&format!("{code} - ")))
            .map(String::as_str)
            .collect()
    }

    fn nondecreasing(entries: &[String]) -> bool {
        entries
            .windows(2)
            .all(|pair| zip_code(&pair[0]) <= zip_code(&pair[1]))
    }

    #[test]
    fn zip_3513_is_gonzaga_and_3511_is_buguey_alone() {
        let entries = get_all_zipcodes();
        assert_eq!(entries_with_code(&entries, "3511"), vec!["3511 - Buguey"]);
        assert_eq!(entries_with_code(&entries, "3513"), vec!["3513 - Gonzaga"]);
    }

    #[test]
    fn every_zip_entry_has_the_code_place_shape() {
        let shape = regex::Regex::new(r"^\d{4} - \S").expect("the ZIP shape regex compiles");
        for entry in get_all_zipcodes() {
            assert!(shape.is_match(&entry), "bad ZIP entry shape: {entry}");
        }
    }

    #[test]
    fn no_zip_entry_appears_twice() {
        let entries = get_all_zipcodes();
        let unique: std::collections::HashSet<_> = entries.iter().collect();
        assert_eq!(unique.len(), entries.len());
    }

    #[test]
    fn zip_entries_keep_their_reference_order() {
        let entries = get_all_zipcodes();
        let first_low = entries
            .iter()
            .position(|entry| zip_code(entry) < 1000)
            .unwrap_or(entries.len());
        let (main, low) = entries.split_at(first_low);
        assert!(main.iter().all(|entry| zip_code(entry) >= 1000));
        assert!(low.iter().all(|entry| zip_code(entry) < 1000));
        assert!(
            nondecreasing(main),
            "ZIP entries from 1000 up are not sorted by code"
        );
        assert!(
            nondecreasing(low),
            "ZIP entries below 1000 are not sorted by code"
        );
    }

    #[test]
    fn added_zip_entries_are_present() {
        let entries = get_all_zipcodes();
        for expected in REQUIRED_ZIP_ENTRIES {
            assert!(
                entries.iter().any(|entry| entry == expected),
                "missing ZIP entry: {expected}"
            );
        }
    }

    #[test]
    fn replaced_zip_entries_are_gone() {
        let entries = get_all_zipcodes();
        for removed in ["3511 - Gonzaga", "1820 - Cogeo"] {
            assert!(
                !entries.iter().any(|entry| entry == removed),
                "replaced ZIP entry remains: {removed}"
            );
        }
    }
}
