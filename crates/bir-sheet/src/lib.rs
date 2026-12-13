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

pub mod band_continuation;
pub mod bands;
pub mod continuation;
pub mod derived;
pub mod flow;
mod json_validate;
mod model;
mod ops;
pub mod validate;

#[cfg(test)]
mod p2b_safety_tests;

#[cfg(feature = "convert")]
pub mod convert;

pub use band_continuation::*;
pub use continuation::*;
pub use flow::*;
pub use model::*;
pub use ops::*;
pub use validate::*;

use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};

mod embedded {
    include!(concat!(env!("OUT_DIR"), "/embedded_sheets.rs"));
}

#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum SheetDataError {
    #[error("sheet data JSON: {0}")]
    Json(#[from] serde_json::Error),
    #[error("sheet data schema version {found}, expected {expected}")]
    SchemaVersion { found: u32, expected: u32 },
    #[error("invalid sheet data: {0}")]
    Validation(String),
    #[error("sheet layout: {0}")]
    Layout(String),
    #[error("no embedded sheet named {0:?}")]
    UnknownSheet(String),
    #[error("embedded sheet {slug:?} declares slug {found:?}")]
    SlugMismatch { slug: String, found: String },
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

fn embedded_cache() -> &'static Mutex<HashMap<String, SheetData>> {
    static CACHE: OnceLock<Mutex<HashMap<String, SheetData>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

/// Load one embedded sheet and validate its schema version, semantic data and
/// slug. Parsed sheets are cached; callers receive a clone, so no caller can
/// mutate the shared parse.
pub fn embedded_sheet(slug: &str) -> Result<SheetData, SheetDataError> {
    let mut cache = embedded_cache()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    if let Some(data) = cache.get(slug) {
        return Ok(data.clone());
    }
    let data = embedded_sheet_from_registry(slug, embedded::EMBEDDED_SHEETS)?;
    cache.insert(slug.to_owned(), data.clone());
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
