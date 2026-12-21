//! Explicit derived writer values and print rewrites committed in sheet data.
//!
//! These types carry the donor/estate print semantics that the HTML fill
//! engine used to hold in Rust tables. They are data only: the fill lane owns
//! evaluation, while validation owns referential and shape checks.

use serde::{Deserialize, Serialize};

/// How a derived join composes the value printed in one cell. Source keys are
/// writer keys before print rewrites; `key` and `tick` are direct one-source
/// operations, `line` spreads one value over its target cell, `concat`
/// concatenates sources in order, `short_date` places month, day and the
/// year's last two digits in their own pairs of a six-slot comb, and `whole`
/// and `tenths` print a rate's whole part and its first decimal digit in the
/// two boxes either side of a printed point.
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
    Whole {
        source: String,
    },
    Tenths {
        source: String,
    },
}

impl DerivedJoinOp {
    /// Every writer key this operation reads, in evaluation order.
    pub fn sources(&self) -> Vec<&str> {
        match self {
            Self::Key { source }
            | Self::Line { source }
            | Self::Tick { source }
            | Self::Whole { source }
            | Self::Tenths { source } => {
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

/// Keys the official XML carries that the paper sheet has no box for, beyond
/// the official writer's own `not_joined` (html-frozen is synced from
/// upstream and never edited here): `(sheet, key, reason)`. The converter
/// adds them to each sheet's `not_joined`, and bir-print's frozen writer
/// reads them too.
pub const NATIVE_NOT_JOINED: &[(&str, &str, &str)] = &[
    (
        "1701-2018",
        "frm1701:txtLineBus",
        "not on the paper form: the 1701 sheet has no line-of-business box",
    ),
    (
        "1701-2018",
        "frm1701:txtPg2I1BranchCode",
        "branch code: the sheet preprints 0 0 0 0 0 beside the page 2 TIN comb",
    ),
    (
        "1701a-2018",
        "frm1701A:txtSpouseBranchCode",
        "branch code: the sheet preprints 0 0 0 0 0 beside the spouse's TIN comb",
    ),
];

/// The whole part and the tenths digit of a rate such as `25.00`, `5.0` or
/// `12.5%`: `("25", "0")`, `("5", "0")`, `("12", "5")`. Leading zeros of the
/// whole part drop (`05` prints `5`). Anything that is not a plain rate, or is
/// blank, answers `None` and prints nothing. So does a rate with a digit
/// other than 0 past the tenths (`12.55`): the boxes hold one decimal, and
/// that rate is listed in full on the extra sheet ([`rate_beyond_tenths`]).
pub fn rate_parts(value: &str) -> Option<(String, String)> {
    let (whole, fraction) = plain_rate(value)?;
    if fraction.bytes().skip(1).any(|byte| byte != b'0') {
        return None;
    }
    let whole = whole.trim_start_matches('0');
    let whole = if whole.is_empty() { "0" } else { whole };
    let tenths = fraction.get(..1).unwrap_or("0");
    Some((whole.to_string(), tenths.to_string()))
}

/// Whether `value` is a plain rate whose digits past the tenths are not all
/// 0 (`12.55`, `5.125`): its boxes stay blank and the extra sheet lists it.
pub fn rate_beyond_tenths(value: &str) -> bool {
    plain_rate(value).is_some_and(|(_, fraction)| fraction.bytes().skip(1).any(|byte| byte != b'0'))
}

/// A rate's whole part and decimals, `%` and spaces dropped; `None` unless
/// both are digits and the whole part is not empty.
fn plain_rate(value: &str) -> Option<(&str, &str)> {
    let text = value.trim();
    let text = text.strip_suffix('%').unwrap_or(text).trim_end();
    let (whole, fraction) = text.split_once('.').unwrap_or((text, ""));
    let digits = |part: &str| part.bytes().all(|byte| byte.is_ascii_digit());
    (!whole.is_empty() && digits(whole) && digits(fraction)).then_some((whole, fraction))
}
