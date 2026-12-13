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
