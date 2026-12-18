//! Explicit derived writer values and print rewrites committed in sheet data.
//!
//! These types carry the donor/estate print semantics that the HTML fill
//! engine used to hold in Rust tables. They are data only: the fill lane owns
//! evaluation, while validation owns referential and shape checks.

use serde::{Deserialize, Serialize};

/// How a derived join composes the value printed in one cell. Source keys are
/// writer keys before print rewrites; `key` and `tick` are direct one-source
/// operations, `line` spreads one value over its target cell, `concat`
/// concatenates sources in order, and `short_date` places month, day and the
/// year's last two digits in their own pairs of a six-slot comb.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
#[non_exhaustive]
pub enum DerivedJoinOp {
    Key {
        source: String,
    },
    Line {
        source: String,
    },
    Concat {
        sources: Vec<String>,
    },
    ShortDate {
        month: String,
        day: String,
        year: String,
    },
    Tick {
        source: String,
    },
}

impl DerivedJoinOp {
    /// Every writer key this operation reads, in evaluation order.
    pub fn sources(&self) -> Vec<&str> {
        match self {
            Self::Key { source } | Self::Line { source } | Self::Tick { source } => {
                vec![source.as_str()]
            }
            Self::Concat { sources } => sources.iter().map(String::as_str).collect(),
            Self::ShortDate { month, day, year } => {
                vec![month.as_str(), day.as_str(), year.as_str()]
            }
        }
    }
}

/// One derived writer value and the cell it prints in. `writer_key` is the
/// stable key the fill uses for the composed value, including for short dates
/// where the operation writes individual comb slots rather than one text
/// value.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DerivedJoinData {
    pub writer_key: String,
    pub html_id: String,
    pub op: DerivedJoinOp,
    pub printed: Option<String>,
    pub reason: Option<String>,
}

/// A print-only rewrite applied to one writer value before joining.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
#[non_exhaustive]
pub enum WriterRewrite {
    /// A numeric month/day part whose all-zero or absent value prints blank;
    /// otherwise it is zero-padded to two digits.
    ZeroBlank,
    /// A year whose last two digits print; all-zero or absent prints blank.
    TwoDigitYear,
    /// Trim surrounding whitespace.
    Trim,
    /// Left-pad digits with zeroes to `width` characters.
    ZeroPad { width: u32 },
    /// The form prints `prefix` itself in the cell: a value that starts with
    /// it (ASCII case-insensitively) prints only what follows, so the prefix
    /// alone prints blank. Any other value prints as it is.
    WithoutPrefix { prefix: String },
}

/// The writer key one print rewrite applies to.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WriterRewriteData {
    pub writer_key: String,
    pub rewrite: WriterRewrite,
}
