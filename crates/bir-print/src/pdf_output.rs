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

#[cfg(test)]
mod tests {
    use super::*;
    use bir_sheet::pdf::{write_pdf, Fonts};
    use bir_sheet::{Op, PageOps, IDENTITY_MATRIX, PAPER_HEIGHT_PT, PAPER_WIDTH_PT};
    use lopdf::{dictionary, Document, Object, Stream};

    fn rect_op() -> Op {
        serde_json::from_value(serde_json::json!({
            "type": "rect",
            "x": 20.0,
            "y": 20.0,
            "w": 100.0,
            "h": 40.0,
            "fill": "#000000",
            "stroke": "",
            "stroke_width": 0.0,
            "matrix": IDENTITY_MATRIX,
        }))
        .expect("rect op")
    }

    fn native_pdf(page_count: usize, width: f64, height: f64) -> Vec<u8> {
        let page = PageOps {
            size_pt: [width, height],
            ops: vec![rect_op()],
        };
        write_pdf(&vec![page; page_count], &mut Fonts::default()).expect("native PDF")
    }

    fn expectation(page_count: usize) -> PdfExpectation {
        PdfExpectation {
            form_code: "2551Q".to_owned(),
            revision: "2018".to_owned(),
            envelope_hash: "a".repeat(64),
            expected_page_count: page_count,
            width_points: PAPER_WIDTH_PT,
            height_points: PAPER_HEIGHT_PT,
        }
    }

    fn info_string(document: &Document, key: &[u8]) -> Option<String> {
        let info = document.trailer.get(b"Info").ok()?;
        let info = match info {
            Object::Reference(id) => document.get_object(*id).ok()?,
            object => object,
        };
        let value = info.as_dict().ok()?.get(key).ok()?;
        let value = match value {
            Object::Reference(id) => document.get_object(*id).ok()?,
            object => object,
        };
        Some(value.as_string().ok()?.into_owned())
    }

    #[test]
    fn accepts_a_good_native_pdf_and_stamps_the_four_info_keys() {
        let raw = native_pdf(1, PAPER_WIDTH_PT, PAPER_HEIGHT_PT);
        let (stamped, report) = finalize_native_pdf(&raw, &expectation(1)).expect("good PDF");
        assert_eq!(report.page_count, 1);
        crate::html_output::validate_pdf_bytes(&stamped, &expectation(1))
            .expect("stamped bytes revalidate");
        let document = Document::load_mem(&stamped).expect("stamped PDF parses");
        assert_eq!(
            info_string(&document, b"BirFormCode").as_deref(),
            Some("2551Q")
        );
        assert_eq!(
            info_string(&document, b"BirFormRevision").as_deref(),
            Some("2018")
        );
        assert_eq!(
            info_string(&document, b"BirEnvelopeSha256").as_deref(),
            Some("aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa")
        );
        let render_binding =
            info_string(&document, b"BirRenderBindingSha256").expect("render binding hash key");
        assert_eq!(render_binding.len(), 64);
        assert!(render_binding.bytes().all(|byte| byte.is_ascii_hexdigit()));
    }

    #[test]
    fn rejects_off_a4_geometry() {
        let raw = native_pdf(1, PAPER_WIDTH_PT, PAPER_HEIGHT_PT + 1.0);
        let error = finalize_native_pdf(&raw, &expectation(1)).expect_err("off-A4 page");
        assert!(matches!(error, HtmlOutputError::PageGeometry { .. }));
    }

    #[test]
    fn rejects_the_wrong_page_count() {
        let raw = native_pdf(2, PAPER_WIDTH_PT, PAPER_HEIGHT_PT);
        let error = finalize_native_pdf(&raw, &expectation(1)).expect_err("two pages");
        assert!(matches!(
            error,
            HtmlOutputError::PageCount {
                expected: 1,
                actual: 2
            }
        ));
    }

    #[test]
    fn rejects_a_bad_render_binding_hash() {
        let raw = native_pdf(1, PAPER_WIDTH_PT, PAPER_HEIGHT_PT);
        let expectation = expectation(1);
        let (stamped, _) = finalize_native_pdf(&raw, &expectation).expect("good PDF");
        let mut document = Document::load_mem(&stamped).expect("stamped PDF parses");
        let (_, page_id) = document.get_pages().into_iter().next().expect("one page");
        let content_id = document
            .get_page_contents(page_id)
            .into_iter()
            .next()
            .expect("one content stream");
        document.objects.insert(
            content_id,
            Object::Stream(Stream::new(dictionary! {}, b"0 0 m 2 2 l S\n".to_vec())),
        );
        let mut changed = Vec::new();
        document.save_to(&mut changed).expect("changed PDF saves");

        let error = crate::html_output::validate_pdf_bytes(&changed, &expectation)
            .expect_err("changed content no longer matches the stamped render hash");
        assert!(matches!(
            error,
            HtmlOutputError::EvidenceMismatch {
                field: "render binding hash",
                ..
            }
        ));
    }
}
