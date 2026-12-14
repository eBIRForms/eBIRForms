use std::fmt;

#[derive(thiserror::Error)]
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

impl fmt::Debug for SheetDataError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Json(_) => f.write_str("Json(<redacted>)"),
            Self::SchemaVersion { found, expected } => f
                .debug_struct("SchemaVersion")
                .field("found", found)
                .field("expected", expected)
                .finish(),
            Self::Validation(_) => f.write_str("Validation(<redacted>)"),
            Self::Layout(_) => f.write_str("Layout(<redacted>)"),
            Self::UnknownSheet(slug) => f.debug_tuple("UnknownSheet").field(slug).finish(),
            Self::SlugMismatch { slug, found } => f
                .debug_struct("SlugMismatch")
                .field("slug", slug)
                .field("found", found)
                .finish(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::SheetDataError;

    #[test]
    fn error_debug_masks_planted_values() {
        let error = SheetDataError::Validation("bad taxpayer value 123-456-789".to_owned());
        let debug = format!("{error:?}");
        assert!(!debug.contains("123-456-789"), "{debug}");
        assert!(!debug.contains("bad taxpayer value"), "{debug}");
    }
}
