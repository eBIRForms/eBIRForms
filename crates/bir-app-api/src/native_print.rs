//! Final native print/PDF bytes shared by platform output lanes.
//!
//! The chain is the committed-sheet fill the canvas draws, the embedded-font
//! writer, then validation/evidence stamping. Platform shells hand the returned
//! final bytes to their system print or share surface; they do not stamp,
//! rasterize, or render HTML again.

use bir_print::pdf_output::PdfExpectation;
use bir_sheet::PrintState;

/// A final native PDF and the committed page geometry it validates against.
#[derive(Debug, Clone, PartialEq)]
pub struct NativePdf {
    /// Validated and evidence-stamped bytes. These are the print/share handoff bytes.
    pub bytes: Vec<u8>,
    /// Every page's width in PDF points.
    pub width_points: f64,
    /// Every page's height in PDF points.
    pub height_points: f64,
    /// How many printed pages the committed sheet made.
    pub page_count: usize,
}

/// The laid-out pages of the committed-sheet fill the canvas draws.
pub fn native_pages_for(input: &PrintState) -> Result<Vec<bir_sheet::PageOps>, String> {
    let filled = bir_sheet::filled_for(input)
        .map_err(|error| format!("The committed sheet did not fill: {error}"))?;
    bir_sheet::layout(&filled)
        .map_err(|error| format!("The committed sheet did not lay out: {error}"))
}

/// The form revision encoded as the print slug's last component (`2551q-2018` -> `2018`).
/// `PrintState::revision` is transport ordering, not the form revision evidence key.
/// A BIR letter opened by itself is no form and has no revision: its slug stands for one.
pub fn form_revision_for_slug(slug: &str) -> Result<&str, String> {
    if slug == bir_sheet::CONFIRMATION_SLUG {
        return Ok(slug);
    }
    slug.rsplit_once('-')
        .map(|(_, revision)| revision)
        .filter(|revision| {
            !revision.is_empty()
                && revision.bytes().all(|byte| byte.is_ascii_alphanumeric())
                && revision.bytes().any(|byte| byte.is_ascii_digit())
        })
        .ok_or_else(|| format!("The print slug {slug} does not carry a form revision."))
}

/// The final native PDF bytes of already laid-out committed-sheet pages: the
/// writer output validated and evidence-stamped once.
pub fn native_pdf_pages_for(
    input: &PrintState,
    form_code: &str,
    pages: &[bir_sheet::PageOps],
) -> Result<NativePdf, String> {
    let mut fonts = bir_sheet::pdf::Fonts::default();
    let bytes = bir_sheet::pdf::write_pdf(pages, &mut fonts)
        .map_err(|error| format!("The native PDF could not be written: {error}"))?;
    let first = pages
        .first()
        .ok_or_else(|| "The committed sheet produced no pages.".to_owned())?;
    let width = first.size_pt[0];
    let height = first.size_pt[1];
    if pages.iter().any(|page| {
        (page.size_pt[0] - width).abs() > 0.01 || (page.size_pt[1] - height).abs() > 0.01
    }) {
        return Err("The committed sheet produced pages of more than one paper size.".to_owned());
    }
    let expectation = PdfExpectation {
        form_code: form_code.to_owned(),
        revision: form_revision_for_slug(input.slug())?.to_owned(),
        envelope_hash: input.envelope_hash().to_owned(),
        expected_page_count: pages.len(),
        width_points: width,
        height_points: height,
    };
    let (stamped, _) = bir_print::pdf_output::finalize_native_pdf(&bytes, &expectation)
        .map_err(|error| format!("The native PDF did not validate: {error}"))?;
    Ok(NativePdf {
        bytes: stamped,
        width_points: width,
        height_points: height,
        page_count: pages.len(),
    })
}

/// The final native PDF bytes of the same committed-sheet fill the canvas draws.
pub fn native_pdf_for(input: &PrintState, form_code: &str) -> Result<NativePdf, String> {
    let pages = native_pages_for(input)?;
    native_pdf_pages_for(input, form_code, &pages)
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use super::*;

    fn print_state(revision: u64) -> PrintState {
        PrintState::new("2551q-2018", revision, BTreeMap::new(), None, false).expect("print state")
    }

    fn bytes_contain(bytes: &[u8], needle: &[u8]) -> bool {
        bytes.windows(needle.len()).any(|window| window == needle)
    }

    #[test]
    fn the_form_revision_comes_from_the_print_slug_not_transport_ordering() {
        assert_eq!(form_revision_for_slug("2551q-2018").unwrap(), "2018");
        assert_eq!(form_revision_for_slug("1600-pt-2018").unwrap(), "2018");
        assert_eq!(form_revision_for_slug("1702rt-2018c").unwrap(), "2018c");
        assert_eq!(
            form_revision_for_slug(bir_sheet::CONFIRMATION_SLUG).unwrap(),
            "confirmation",
            "a letter opened by itself prints without a form revision"
        );
        assert!(form_revision_for_slug("2551q").is_err());
        assert!(form_revision_for_slug("2551q-abc").is_err());
    }

    #[test]
    fn the_native_pdf_is_final_stamped_a4_and_deterministic() {
        let input = print_state(7);
        let first = native_pdf_for(&input, "2551Q").expect("native PDF");
        let second = native_pdf_for(&input, "2551Q").expect("second native PDF");
        assert!(first.page_count > 0);
        assert!(
            (first.width_points - 595.28).abs() < 0.01
                && (first.height_points - 841.89).abs() < 0.01,
            "{}x{}",
            first.width_points,
            first.height_points
        );
        assert_eq!(
            first.bytes, second.bytes,
            "the same PrintState writes the same final bytes"
        );
        assert!(
            bytes_contain(&first.bytes, b"BirFormCode"),
            "the form evidence key is stamped"
        );
        assert!(
            bytes_contain(&first.bytes, input.envelope_hash().as_bytes()),
            "the PrintState envelope evidence is stamped"
        );
        assert!(bytes_contain(&first.bytes, b"BirRenderBindingSha256"));
    }
}
