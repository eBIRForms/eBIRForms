//! The structured input envelope of one print preview revision.
//!
//! `PrintState` replaces filled HTML as the app-to-host transport. Its print
//! map is exactly the print writer map produced by the form's print chain
//! (`to_print_field_map`, after print zero defaults), never upload serialization
//! or a differently derived map.

use std::collections::BTreeMap;
use std::fmt;

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::{FilledSheet, ReceiptPage, SheetDataError};

pub const PRINT_STATE_SCHEMA_VERSION: u32 = 1;
/// Standalone BIR confirmation email preview (receipt strips only, no form pages).
pub const CONFIRMATION_SLUG: &str = "confirmation";

/// One immutable print input snapshot. `revision` is assigned by the preview
/// owner and is transport ordering metadata, not part of the hashed input.
#[derive(Clone, PartialEq)]
pub struct PrintState {
    schema_version: u32,
    slug: String,
    revision: u64,
    envelope_hash: String,
    print_map: BTreeMap<String, String>,
    receipt: Option<ReceiptPage>,
    test_send: bool,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct PrintStateWire {
    schema_version: u32,
    slug: String,
    revision: u64,
    envelope_hash: String,
    print_map: BTreeMap<String, String>,
    receipt: Option<ReceiptPage>,
    test_send: bool,
}

#[derive(Serialize)]
struct PrintStateEnvelope<'a> {
    schema_version: u32,
    slug: &'a str,
    print_map: &'a BTreeMap<String, String>,
    receipt: Option<&'a ReceiptPage>,
    test_send: bool,
}

#[derive(thiserror::Error)]
#[non_exhaustive]
pub enum PrintStateError {
    #[error("print state schema version {found}, expected {expected}")]
    SchemaVersion { found: u32, expected: u32 },
    #[error("print state revision must be positive")]
    InvalidRevision,
    #[error("print state slug must not be empty")]
    InvalidSlug,
    #[error("print state JSON is invalid")]
    Json(#[from] serde_json::Error),
    #[error("print state envelope hash does not match its input")]
    EnvelopeHashMismatch,
    #[error("print state envelope hash must be lowercase SHA-256 hex")]
    InvalidEnvelopeHash,
}

impl fmt::Debug for PrintStateError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::SchemaVersion { found, expected } => f
                .debug_struct("SchemaVersion")
                .field("found", found)
                .field("expected", expected)
                .finish(),
            Self::InvalidRevision => f.write_str("InvalidRevision"),
            Self::InvalidSlug => f.write_str("InvalidSlug"),
            Self::Json(_) => f.write_str("Json(<redacted>)"),
            Self::EnvelopeHashMismatch => f.write_str("EnvelopeHashMismatch"),
            Self::InvalidEnvelopeHash => f.write_str("InvalidEnvelopeHash"),
        }
    }
}

fn hash_is_sha256_hex(hash: &str) -> bool {
    hash.len() == 64
        && hash
            .bytes()
            .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
}

impl PrintState {
    /// Construct one validated print input envelope.
    ///
    /// `print_map` must be exactly the form's print-chain writer map
    /// (`to_print_field_map` after print zero defaults). `receipt` and
    /// `test_send` are exactly the facts passed to today's HTML writer.
    pub fn new(
        slug: impl Into<String>,
        revision: u64,
        print_map: BTreeMap<String, String>,
        receipt: Option<ReceiptPage>,
        test_send: bool,
    ) -> Result<Self, PrintStateError> {
        let slug = slug.into();
        if revision == 0 {
            return Err(PrintStateError::InvalidRevision);
        }
        if slug.is_empty() {
            return Err(PrintStateError::InvalidSlug);
        }
        let envelope_hash = envelope_hash(
            PRINT_STATE_SCHEMA_VERSION,
            &slug,
            &print_map,
            receipt.as_ref(),
            test_send,
        )?;
        Ok(Self {
            schema_version: PRINT_STATE_SCHEMA_VERSION,
            slug,
            revision,
            envelope_hash,
            print_map,
            receipt,
            test_send,
        })
    }

    pub fn schema_version(&self) -> u32 {
        self.schema_version
    }

    pub fn slug(&self) -> &str {
        &self.slug
    }

    pub fn revision(&self) -> u64 {
        self.revision
    }

    pub fn envelope_hash(&self) -> &str {
        &self.envelope_hash
    }

    /// The privacy-safe key a host may pass to a renderer instead of values.
    pub fn render_key(&self) -> String {
        format!("print-state-v1:{}", self.envelope_hash)
    }

    pub fn print_map(&self) -> &BTreeMap<String, String> {
        &self.print_map
    }

    pub fn receipt(&self) -> Option<&ReceiptPage> {
        self.receipt.as_ref()
    }

    pub fn test_send(&self) -> bool {
        self.test_send
    }

    pub fn to_json(&self) -> Result<String, PrintStateError> {
        serde_json::to_string(self).map_err(PrintStateError::Json)
    }

    pub fn from_json(json: &str) -> Result<Self, PrintStateError> {
        let wire = serde_json::from_str::<PrintStateWire>(json).map_err(PrintStateError::Json)?;
        Self::from_wire(wire)
    }

    fn from_wire(wire: PrintStateWire) -> Result<Self, PrintStateError> {
        if wire.schema_version != PRINT_STATE_SCHEMA_VERSION {
            return Err(PrintStateError::SchemaVersion {
                found: wire.schema_version,
                expected: PRINT_STATE_SCHEMA_VERSION,
            });
        }
        if !hash_is_sha256_hex(&wire.envelope_hash) {
            return Err(PrintStateError::InvalidEnvelopeHash);
        }
        let state = Self::new(
            wire.slug,
            wire.revision,
            wire.print_map,
            wire.receipt,
            wire.test_send,
        )?;
        if state.envelope_hash != wire.envelope_hash {
            return Err(PrintStateError::EnvelopeHashMismatch);
        }
        Ok(state)
    }
}

/// Hash the exact UTF-8 input bytes as serde_json writes them. There is no
/// Unicode or whitespace normalization: equal inputs are produced by the same
/// print-map code path, and today's HTML writer does not normalize them either.
fn envelope_hash(
    schema_version: u32,
    slug: &str,
    print_map: &BTreeMap<String, String>,
    receipt: Option<&ReceiptPage>,
    test_send: bool,
) -> Result<String, PrintStateError> {
    let envelope = PrintStateEnvelope {
        schema_version,
        slug,
        print_map,
        // A test-send render strips the receipt rather than drawing it, so
        // receipt bytes cannot make an otherwise identical input repaint.
        receipt: if test_send { None } else { receipt },
        test_send,
    };
    let canonical = serde_json::to_vec(&envelope).map_err(PrintStateError::Json)?;
    Ok(format!("{:x}", Sha256::digest(&canonical)))
}

impl Serialize for PrintState {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: serde::Serializer,
    {
        PrintStateWire {
            schema_version: self.schema_version,
            slug: self.slug.clone(),
            revision: self.revision,
            envelope_hash: self.envelope_hash.clone(),
            print_map: self.print_map.clone(),
            receipt: self.receipt.clone(),
            test_send: self.test_send,
        }
        .serialize(serializer)
    }
}

impl<'de> Deserialize<'de> for PrintState {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        let wire = PrintStateWire::deserialize(deserializer)?;
        Self::from_wire(wire).map_err(serde::de::Error::custom)
    }
}

impl fmt::Debug for PrintState {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("PrintState")
            .field("schema_version", &self.schema_version)
            .field("slug", &self.slug)
            .field("revision", &self.revision)
            .field("envelope_hash", &self.envelope_hash)
            .field("print_map_entries", &self.print_map.len())
            .field("print_map", &"<redacted>")
            .field("receipt", &self.receipt)
            .field("test_send", &self.test_send)
            .finish()
    }
}

/// Fill the committed sheet for one structured print input.
///
/// A test send follows today's writer exactly: the dry-run warning is applied
/// and any receipt is ignored. Otherwise a confirmed return's receipt facts
/// produce receipt flow pages after the form pages.
pub fn filled_for(state: &PrintState) -> Result<FilledSheet, SheetDataError> {
    if state.slug() == CONFIRMATION_SLUG {
        let receipt = state.receipt().ok_or_else(|| {
            SheetDataError::Validation("confirmation print state requires a receipt".into())
        })?;
        let width = crate::ops::PAPER_WIDTH_PT;
        let height = crate::ops::PAPER_HEIGHT_PT;
        let strips = crate::receipt_strips(receipt, width, height);
        let filled = FilledSheet {
            schema_version: crate::FILLED_SHEET_SCHEMA_VERSION,
            form_id: "confirmation".to_owned(),
            slug: CONFIRMATION_SLUG.to_owned(),
            papers: vec![crate::FilledPaper {
                label: "confirmation".to_owned(),
                width,
                height,
                flow: true,
                content_bottom: height,
                pages: Vec::new(),
                strips,
            }],
        };
        filled.validate()?;
        return Ok(filled);
    }
    let data = crate::embedded_sheet(state.slug())?;
    let mut filled = crate::fill_sheet(&data, state.print_map())?;
    if state.test_send() {
        crate::apply_test_send_strips(&mut filled);
    } else if let Some(receipt) = state.receipt() {
        let (width, height) = filled
            .papers
            .first()
            .and_then(|paper| paper.pages.first())
            .map(|page| (page.width, page.height))
            .ok_or_else(|| {
                SheetDataError::Validation(
                    "print state sheet has no page for its receipt strip".into(),
                )
            })?;
        let strips = crate::receipt_strips(receipt, width, height);
        let paper = filled.papers.last_mut().ok_or_else(|| {
            SheetDataError::Validation(
                "print state sheet has no paper for its receipt strips".into(),
            )
        })?;
        paper.strips.extend(strips);
    }
    filled.validate()?;
    Ok(filled)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn state() -> PrintState {
        let fields = BTreeMap::from([
            ("frm2551Qv2018:txtTIN1".to_string(), "123".to_string()),
            (
                "frm2551Qv2018:registeredName".to_string(),
                "PLANTED TIN 123-456-789".to_string(),
            ),
        ]);
        PrintState::new("2551q-2018", 1, fields, None, false).expect("state")
    }

    #[test]
    fn print_state_round_trip() {
        let state = state();
        let json = state.to_json().expect("serialize");
        let back = PrintState::from_json(&json).expect("round trip");
        assert_eq!(back, state);
    }

    #[test]
    fn print_state_rejects_a_tampered_hash() {
        let json = state().to_json().expect("serialize");
        let tampered = json.replace("2551q-2018", "2552-x");
        assert!(
            matches!(
                PrintState::from_json(&tampered),
                Err(PrintStateError::EnvelopeHashMismatch)
            ),
            "tampered JSON must not round trip"
        );
    }

    #[test]
    fn print_state_rejects_unknown_receipt_fields() {
        let mut state = state();
        state.receipt = Some(ReceiptPage {
            filename: "receipt.xml".to_owned(),
            ..ReceiptPage::default()
        });
        let mut json: serde_json::Value =
            serde_json::from_str(&state.to_json().expect("serialize")).expect("json");
        json["receipt"]["unexpected"] = serde_json::Value::String("ignored".to_owned());
        let error = PrintState::from_json(&serde_json::to_string(&json).expect("json"))
            .expect_err("unknown receipt field");
        assert!(matches!(error, PrintStateError::Json(_)));
    }

    #[test]
    fn print_state_debug_masks_planted_tin() {
        let debug = format!("{:?}", state());
        assert!(debug.contains("print_map_entries"));
        assert!(!debug.contains("PLANTED TIN"), "{debug}");
        assert!(!debug.contains("123-456-789"), "{debug}");
    }

    #[test]
    fn print_state_debug_masks_receipt_text() {
        let mut state = state();
        state.receipt = Some(receipt());
        let debug = format!("{state:?}");
        assert!(!debug.contains("Confirmation body"), "{debug}");
        assert!(!debug.contains("taxpayer@example.test"), "{debug}");
        assert!(!debug.contains("Sender authenticated"), "{debug}");
    }

    #[test]
    fn test_send_hash_ignores_receipt_bytes_the_fill_ignores() {
        let fields = BTreeMap::new();
        let with_receipt =
            PrintState::new("2551q-2018", 1, fields.clone(), Some(receipt()), true).expect("state");
        let without_receipt = PrintState::new("2551q-2018", 1, fields, None, true).expect("state");
        assert_eq!(
            with_receipt.envelope_hash(),
            without_receipt.envelope_hash()
        );
    }

    #[test]
    fn error_display_masks_value_bearing_payloads() {
        let validation =
            crate::SheetDataError::Validation("bad print value PLANTED TIN 123-456-789".to_owned())
                .to_string();
        assert!(!validation.contains("PLANTED TIN"), "{validation}");
        assert!(!validation.contains("123-456-789"), "{validation}");
        let json = PrintStateError::Json(
            serde_json::from_str::<serde_json::Value>("not json PLANTED TIN 123-456-789")
                .expect_err("invalid JSON"),
        )
        .to_string();
        assert!(!json.contains("PLANTED TIN"), "{json}");
        assert!(!json.contains("123-456-789"), "{json}");
    }

    fn receipt() -> ReceiptPage {
        ReceiptPage {
            filename: "receipt.eml".into(),
            subject: "Tax Return Receipt Confirmation".into(),
            from: "ebirforms-noreply@bir.gov.ph".into(),
            to: "taxpayer@example.test".into(),
            received_at: "2025-12-31 10:00".into(),
            email_received_at: Some("2025-12-31 10:01".into()),
            authentication_line: Some("Sender authenticated".into()),
            body_text: "Confirmation body".into(),
            body_html: Some("<p>Confirmation body</p>".into()),
        }
    }

    #[test]
    fn filled_for_appends_the_receipt_facts_as_one_flow_page() {
        let state = PrintState::new("2551q-2018", 1, BTreeMap::new(), Some(receipt()), false)
            .expect("state");
        let filled = filled_for(&state).expect("filled");
        let strips = &filled.papers.last().expect("paper").strips;
        assert!(
            strips.iter().any(|strip| {
                strip.kind == crate::FlowStripKind::Receipt
                    && strip.placement == crate::FlowPlacement::Page
            }),
            "receipt strips: {strips:?}"
        );
    }

    #[test]
    fn filled_for_long_receipt_keeps_its_last_line() {
        let mut receipt = receipt();
        receipt.body_html = None;
        receipt.body_text = format!(
            "{} {}",
            "W".repeat(700),
            (0..120)
                .map(|n| format!("line-{n}"))
                .collect::<Vec<_>>()
                .join("\n")
        );
        let state =
            PrintState::new("2551q-2018", 1, BTreeMap::new(), Some(receipt), false).expect("state");

        let filled = filled_for(&state).expect("filled");
        let strips: Vec<_> = filled
            .papers
            .iter()
            .flat_map(|paper| paper.strips.iter())
            .filter(|strip| strip.kind == crate::FlowStripKind::Receipt)
            .collect();
        assert!(strips.len() > 1, "long receipt paginates: {strips:?}");
        let last = strips.last().expect("last receipt page");
        assert!(
            last.captions
                .iter()
                .any(|caption| caption.text.contains("line-119")),
            "last receipt page keeps the final line"
        );
    }

    #[test]
    fn filled_for_applies_test_send_strips_instead_of_a_receipt() {
        let state = PrintState::new("2551q-2018", 1, BTreeMap::new(), Some(receipt()), true)
            .expect("state");
        let filled = filled_for(&state).expect("filled");
        let strips: Vec<_> = filled
            .papers
            .iter()
            .flat_map(|paper| paper.strips.iter())
            .collect();
        assert!(!strips.is_empty(), "test-send strips are present");
        assert!(
            strips
                .iter()
                .all(|strip| strip.kind == crate::FlowStripKind::TestSend),
            "test send replaces receipt output"
        );
    }
}
