//! Committed sheet data and the single print-geometry path.
//!
//! The crate contains no renderer and no markup parser: static sheets are
//! generated data, filling produces `FilledSheet`, and `layout` is the only
//! geometry source consumed by canvas, PDF and raster painters.
//!
//! All contract coordinates are PostScript points in a y-down coordinate
//! system whose origin is the top-left of the referenced page, strip or
//! paper. PDF user space is y-up, so a PDF painter must flip vertically when
//! it consumes `PageOps`; canvas-like targets normally use the contract's
//! coordinates unchanged.

pub mod added_rows;
pub mod band_continuation;
pub mod bands;
#[cfg(any(feature = "convert", test))]
mod comb_marks;
pub mod continuation;
pub mod derived;
mod error;
pub mod fill;
pub mod flow;
mod grow;
mod json_validate;
mod metrics;
mod model;
mod ops;
#[cfg(any(feature = "convert", test))]
mod page_shape;
pub mod pdf;
mod print_keys;
mod print_state;
mod printable;
pub mod raster;
mod tall_rows;
pub mod validate;

#[cfg(test)]
mod branch_tests;
#[cfg(test)]
mod grow_tests;
#[cfg(test)]
mod line_words_tests;
#[cfg(test)]
mod long_text_tests;
#[cfg(test)]
mod p2b_safety_tests;

#[cfg(feature = "convert")]
pub mod convert;

pub use band_continuation::*;
pub use continuation::*;
pub use error::SheetDataError;
pub use fill::fill as fill_sheet;
pub use flow::*;
pub use grow::overflow_page_labels;
pub use model::*;
pub use ops::*;
pub use print_keys::*;
pub use print_state::*;
pub use validate::*;

use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};

mod embedded {
    include!(concat!(env!("OUT_DIR"), "/embedded_sheets.rs"));
}

/// The slugs whose `sheets/<slug>.json` files were embedded when this crate
/// was built. P0 builds may have an empty registry; P1 fills it with the 44 forms.
pub fn embedded_slugs() -> Vec<&'static str> {
    embedded::EMBEDDED_SHEETS
        .iter()
        .map(|(slug, _)| *slug)
        .collect()
}

/// The embedded JSON for `slug`, if the build included it.
pub fn embedded_sheet_json(slug: &str) -> Option<&'static str> {
    embedded::EMBEDDED_SHEETS
        .iter()
        .find_map(|(name, json)| (*name == slug).then_some(*json))
}

/// Comb/date facts the on-screen form schema needs from one committed sheet,
/// in writer-cells order. `slots` is the comb capacity for a text join;
/// `date` marks a key printed through MM/DD/YYYY combs. This compact build-time
/// registry is derived from the same validated committed sheet data but avoids
/// parsing full sheet geometry in the screen-schema path.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub struct ScreenCellMetadata {
    pub writer_key: &'static str,
    pub slots: Option<u32>,
    pub printed: &'static str,
    pub date: bool,
}

/// The compact screen-schema metadata for `slug`, or an empty slice for a
/// sheet the build did not embed.
pub fn screen_cell_metadata(slug: &str) -> &'static [ScreenCellMetadata] {
    embedded::SCREEN_CELL_METADATA
        .iter()
        .find_map(|(name, cells)| (*name == slug).then_some(*cells))
        .unwrap_or(&[])
}

fn embedded_cache() -> &'static Mutex<HashMap<String, Arc<SheetData>>> {
    static CACHE: OnceLock<Mutex<HashMap<String, Arc<SheetData>>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

/// Load one embedded sheet and validate its schema version, semantic data and
/// slug. Parsed sheets are cached; callers receive a clone, so no caller can
/// mutate the shared parse.
pub fn embedded_sheet(slug: &str) -> Result<SheetData, SheetDataError> {
    shared_sheet(slug).map(|data| SheetData::clone(&data))
}

/// [`embedded_sheet`] without the copy, for what only reads it.
pub(crate) fn shared_sheet(slug: &str) -> Result<Arc<SheetData>, SheetDataError> {
    let mut cache = embedded_cache()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    if let Some(data) = cache.get(slug) {
        return Ok(Arc::clone(data));
    }
    let data = Arc::new(embedded_sheet_from_registry(
        slug,
        embedded::EMBEDDED_SHEETS,
    )?);
    cache.insert(slug.to_owned(), Arc::clone(&data));
    Ok(data)
}

fn embedded_sheet_from_registry(
    slug: &str,
    registry: &[(&'static str, &'static str)],
) -> Result<SheetData, SheetDataError> {
    let json = registry
        .iter()
        .find_map(|(name, json)| (*name == slug).then_some(*json))
        .ok_or_else(|| SheetDataError::UnknownSheet(slug.to_owned()))?;
    let data = SheetData::from_json(json)?;
    if data.slug != slug {
        return Err(SheetDataError::SlugMismatch {
            slug: slug.to_owned(),
            found: data.slug,
        });
    }
    Ok(data)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn embedded_registry_loads_and_rejects_bad_slugs() {
        let json = r#"{
            "schema_version": 1,
            "slug": "actual",
            "form_id": "actual-v1",
            "papers": [{
                "label": "Actual",
                "width": 595.28,
                "height": 841.89,
                "pages": [{"width": 100.0, "height": 100.0, "bands": []}]
            }],
            "writer_cells": {"derived_joins": [], "rewrites": []}
        }"#;
        let registry = [("actual", json)];
        let sheet = embedded_sheet_from_registry("actual", &registry).expect("embedded sheet");
        assert_eq!(sheet.slug, "actual");

        let error =
            embedded_sheet_from_registry("requested", &registry).expect_err("mismatched slug");
        assert!(matches!(
            error,
            SheetDataError::UnknownSheet(ref missing) if missing == "requested"
        ));

        let error =
            embedded_sheet_from_registry("wrong", &[("wrong", json)]).expect_err("mismatched slug");
        assert!(matches!(
            error,
            SheetDataError::SlugMismatch { ref slug, ref found }
                if slug == "wrong" && found == "actual"
        ));
    }
}
