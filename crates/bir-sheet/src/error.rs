use std::fmt;

#[derive(thiserror::Error)]
#[non_exhaustive]
pub enum SheetDataError {
    // Display is a user/log boundary: serde details can quote the payload,
    // so they stay out of it just as they stay out of Debug.
    #[error("sheet data JSON is invalid")]
    Json(#[from] serde_json::Error),
    #[error("sheet data schema version {found}, expected {expected}")]
    SchemaVersion { found: u32, expected: u32 },
    // The structural detail remains available to Rust pattern matchers, but
    // Display cannot prove which part of it is a taxpayer value.
    #[error("sheet data is invalid")]
    Validation(String),
    #[error("sheet layout is invalid")]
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

    #[test]
    fn error_display_masks_planted_values() {
        for error in [
            SheetDataError::Validation("bad taxpayer value 123-456-789".to_owned()),
            SheetDataError::Layout("layout near taxpayer value 123-456-789".to_owned()),
        ] {
            let display = error.to_string();
            assert!(!display.contains("123-456-789"), "{display}");
            assert!(!display.contains("taxpayer value"), "{display}");
        }
    }
}
