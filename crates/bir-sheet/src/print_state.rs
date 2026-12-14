//! The print values handed from the app API to a host preview.
//!
//! `PrintState` is a value object: the print writer map after print zero defaults, the receipt or
//! test-send choice, and the preview revision that owns them. It never travels as markup. `filled_for`
//! is the single conversion from that state into sheet geometry input.

use std::collections::BTreeMap;
use std::fmt;

use crate::{ReceiptPage, SheetDataError};

/// Everything needed to fill one print preview revision.
#[derive(Clone, PartialEq)]
pub struct PrintState {
    slug: String,
    revision: u32,
    print_map: BTreeMap<String, String>,
    receipt: Option<ReceiptPage>,
    test_send: bool,
}

impl PrintState {
    /// The state of one preview revision. `print_map` is exactly the print writer map after print zero defaults.
    pub fn new(
        slug: impl Into<String>,
        revision: u32,
        print_map: BTreeMap<String, String>,
        receipt: Option<ReceiptPage>,
        test_send: bool,
    ) -> Self {
        Self {
            slug: slug.into(),
            revision,
            print_map,
            receipt,
            test_send,
        }
    }

    pub fn slug(&self) -> &str {
        &self.slug
    }

    pub fn revision(&self) -> u32 {
        self.revision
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
}

impl fmt::Debug for PrintState {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("PrintState")
            .field("slug", &self.slug)
            .field("revision", &self.revision)
            .field("print_map_entries", &self.print_map.len())
            .field("receipt", &self.receipt.as_ref().map(|_| "<redacted>"))
            .field("test_send", &self.test_send)
            .finish()
    }
}

/// Fill the committed sheet named by `state`, then add the stateful flow output exactly as the print path does.
pub fn filled_for(state: &PrintState) -> Result<crate::FilledSheet, SheetDataError> {
    let data = crate::embedded_sheet(state.slug())?;
    let mut filled = crate::fill_sheet(&data, state.print_map())?;
    if state.test_send() {
        crate::apply_test_send_strips(&mut filled);
    } else if let Some(receipt) = state.receipt() {
        let Some((width, height)) = data
            .papers
            .last()
            .and_then(|paper| paper.pages.first())
            .map(|page| (page.width, page.height))
        else {
            return Err(SheetDataError::Validation(
                "the print sheet has no page for its receipt".to_owned(),
            ));
        };
        let strip = crate::receipt_strip(receipt, width, height);
        let Some(paper) = filled.papers.last_mut() else {
            return Err(SheetDataError::Validation(
                "the print sheet has no paper for its receipt".to_owned(),
            ));
        };
        paper.strips.push(strip);
    }
    filled.validate()?;
    Ok(filled)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn print_state_fills_the_embedded_sheet_and_keeps_values_out_of_debug() {
        let mut print_map = BTreeMap::new();
        print_map.insert("frm2551q:txtTIN1".to_owned(), "000".to_owned());
        let state = PrintState::new("2551q-2018", 7, print_map, None, false);
        let filled = filled_for(&state).expect("filled sheet");
        assert!(!filled.papers.is_empty());
        let debug = format!("{state:?}");
        assert!(debug.contains("2551q-2018"));
        assert!(!debug.contains("frm2551q:txtTIN1"));
    }

    #[test]
    fn print_state_applies_test_send_strips() {
        let state = PrintState::new("2551q-2018", 1, BTreeMap::new(), None, true);
        let filled = filled_for(&state).expect("filled sheet");
        assert!(filled.papers.iter().any(|paper| !paper.strips.is_empty()));
    }
}
