//! Validation and evidence stamping for the native (non-WebView) PDF path.
//!
//! `html_output.rs` owns the shared geometry and evidence machinery; this
//! module applies it to PDFs the native painter wrote, without any of the
//! WebKit normalization (CSS-pixel media boxes, single-page captures, merges).
//! The flow mirrors `finalize_pdf_export`: validate the untouched output,
//! bind the render hash of its exact structure, stamp the four info keys,
//! revalidate the stamped bytes.

use lopdf::Document;

use crate::html_output::{
    apply_pdf_evidence, ensure_reserved_evidence_absent, render_binding_hash,
    validate_pdf_structure, HtmlOutputError, PdfExpectation, PdfValidationReport,
};

/// Validate and stamp a native PDF in memory.
///
/// Returns the stamped bytes on success. Fails closed on any structural
/// deviation (page count, A4 within 0.25 pt, rotation, empty pages), on
/// pre-existing evidence keys, or if the reloaded stamped bytes fail the
/// evidence check.
pub fn finalize_native_pdf(
    bytes: &[u8],
    expectation: &PdfExpectation,
) -> Result<(Vec<u8>, PdfValidationReport), HtmlOutputError> {
    expectation.validate()?;
    let mut document = Document::load_mem(bytes)
        .map_err(|error| HtmlOutputError::InvalidPdf(error.to_string()))?;
    ensure_reserved_evidence_absent(&document)?;
    let report = validate_pdf_structure(&document, expectation)?;
    let hash = render_binding_hash(&document, expectation)?;
    apply_pdf_evidence(&mut document, expectation, &hash);
    let mut stamped = Vec::new();
    document
        .save_to(&mut stamped)
        .map_err(|error| HtmlOutputError::Io(std::io::Error::other(error.to_string())))?;
    // Revalidate the exact stamped bytes: structure again, and the evidence
    // keys bind the reloaded graph.
    crate::html_output::validate_pdf_bytes(&stamped, expectation)?;
    Ok((stamped, report))
}
