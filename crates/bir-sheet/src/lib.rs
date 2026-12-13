//! Committed sheet data and the single print-geometry path.
//!
//! The crate contains no renderer and no markup parser: static sheets are
//! generated data, filling produces `FilledSheet`, and `layout` is the only
//! geometry source consumed by canvas, PDF and raster painters.

pub mod band_continuation;
pub mod bands;
pub mod continuation;
pub mod derived;
pub mod flow;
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

mod embedded {
    include!(concat!(env!("OUT_DIR"), "/embedded_sheets.rs"));
}

#[derive(Debug, thiserror::Error)]
pub enum SheetDataError {
    #[error("sheet data JSON: {0}")]
    Json(#[from] serde_json::Error),
    #[error("sheet data schema version {found}, expected {expected}")]
    SchemaVersion { found: u32, expected: u32 },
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

/// Load one embedded sheet and validate its schema version and slug.
pub fn embedded_sheet(slug: &str) -> Result<SheetData, SheetDataError> {
    let json =
        embedded_sheet_json(slug).ok_or_else(|| SheetDataError::UnknownSheet(slug.to_owned()))?;
    let data = SheetData::from_json(json)?;
    if data.slug != slug {
        return Err(SheetDataError::SlugMismatch {
            slug: slug.to_owned(),
            found: data.slug,
        });
    }
    Ok(data)
}
