//! Validation and evidence stamping for native and oracle PDF output.
//!
//! Owns the shared PDF geometry/evidence types and validators
//! ([`PdfExpectation`], [`PdfValidationReport`], [`HtmlOutputError`],
//! [`validate_pdf_bytes`], [`validate_pdf_file`]) and [`finalize_native_pdf`]
//! for PDFs the native painter writes, without any WebKit normalization.

use lopdf::{Dictionary, Document, Object, ObjectId};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::BTreeSet;
use std::path::Path;

pub(crate) const GEOMETRY_TOLERANCE_POINTS: f64 = 0.25;
const FORM_CODE_INFO_KEY: &[u8] = b"BirFormCode";
const REVISION_INFO_KEY: &[u8] = b"BirFormRevision";
#[cfg(test)]
pub(crate) const ENVELOPE_HASH_INFO_KEY: &[u8] = b"BirEnvelopeSha256";
#[cfg(not(test))]
const ENVELOPE_HASH_INFO_KEY: &[u8] = b"BirEnvelopeSha256";
const RENDER_BINDING_HASH_INFO_KEY: &[u8] = b"BirRenderBindingSha256";
const RENDER_BINDING_HASH_DOMAIN: &[u8] = b"ebirforms-envelope-render-binding-v1\0";

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PdfExpectation {
    pub form_code: String,
    pub revision: String,
    pub envelope_hash: String,
    pub expected_page_count: usize,
    pub width_points: f64,
    pub height_points: f64,
}

impl PdfExpectation {
    pub fn validate(&self) -> Result<(), HtmlOutputError> {
        if self.form_code.trim().is_empty() {
            return Err(HtmlOutputError::InvalidExpectation(
                "form code must not be empty".to_string(),
            ));
        }
        if self.revision.trim().is_empty() {
            return Err(HtmlOutputError::InvalidExpectation(
                "revision must not be empty".to_string(),
            ));
        }
        if self.envelope_hash.len() != 64
            || !self
                .envelope_hash
                .bytes()
                .all(|byte| byte.is_ascii_hexdigit())
        {
            return Err(HtmlOutputError::InvalidExpectation(
                "envelope hash must be a 64-character SHA-256 hex digest".to_string(),
            ));
        }
        if self.expected_page_count == 0 {
            return Err(HtmlOutputError::InvalidExpectation(
                "expected page count must be greater than zero".to_string(),
            ));
        }
        if !self.width_points.is_finite()
            || !self.height_points.is_finite()
            || self.width_points <= 0.0
            || self.height_points <= 0.0
        {
            return Err(HtmlOutputError::InvalidExpectation(
                "paper geometry must be finite and positive".to_string(),
            ));
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct PdfValidationReport {
    pub page_count: usize,
    pub width_points: f64,
    pub height_points: f64,
}

#[derive(Debug, thiserror::Error)]
pub enum HtmlOutputError {
    #[error("invalid PDF expectation: {0}")]
    InvalidExpectation(String),
    #[error("invalid PDF bytes: {0}")]
    InvalidPdf(String),
    #[error("PDF page count mismatch: expected {expected}, found {actual}")]
    PageCount { expected: usize, actual: usize },
    #[error("PDF page {page} has invalid {box_name}: {reason}")]
    InvalidPageBox {
        page: u32,
        box_name: &'static str,
        reason: String,
    },
    #[error(
        "PDF page {page} {box_name} mismatch: expected [0, 0, {expected_width}, {expected_height}], found {actual:?}"
    )]
    PageGeometry {
        page: u32,
        box_name: &'static str,
        expected_width: f64,
        expected_height: f64,
        actual: [f64; 4],
    },
    #[error("PDF page {page} has unexpected rotation {rotation}")]
    UnexpectedRotation { page: u32, rotation: f64 },
    #[error("PDF page {page} has no drawing content")]
    EmptyPage { page: u32 },
    #[error("PDF evidence {field} mismatch: expected {expected:?}, found {actual:?}")]
    EvidenceMismatch {
        field: &'static str,
        expected: String,
        actual: Option<String>,
    },
    #[error("platform PDF unexpectedly contains reserved eBIRForms evidence field {field}")]
    PreexistingEvidence { field: &'static str },
    #[error("PDF output path is invalid: {0}")]
    InvalidPath(String),
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
}

pub fn validate_pdf_file(
    path: &Path,
    expectation: &PdfExpectation,
) -> Result<PdfValidationReport, HtmlOutputError> {
    expectation.validate()?;
    let document =
        Document::load(path).map_err(|error| HtmlOutputError::InvalidPdf(error.to_string()))?;
    validate_pdf_document(&document, expectation)
}

pub fn validate_pdf_bytes(
    bytes: &[u8],
    expectation: &PdfExpectation,
) -> Result<PdfValidationReport, HtmlOutputError> {
    expectation.validate()?;
    let document = Document::load_mem(bytes)
        .map_err(|error| HtmlOutputError::InvalidPdf(error.to_string()))?;
    validate_pdf_document(&document, expectation)
}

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
    validate_pdf_bytes(&stamped, expectation)?;
    Ok((stamped, report))
}

fn validate_pdf_document(
    document: &Document,
    expectation: &PdfExpectation,
) -> Result<PdfValidationReport, HtmlOutputError> {
    let report = validate_pdf_structure(document, expectation)?;
    validate_pdf_evidence(document, expectation)?;
    Ok(report)
}

pub(crate) fn validate_pdf_structure(
    document: &Document,
    expectation: &PdfExpectation,
) -> Result<PdfValidationReport, HtmlOutputError> {
    let pages = document.get_pages();
    if pages.len() != expectation.expected_page_count {
        return Err(HtmlOutputError::PageCount {
            expected: expectation.expected_page_count,
            actual: pages.len(),
        });
    }

    for (page_number, page_id) in pages {
        let media_box = inherited_page_box(document, page_id, b"MediaBox", page_number)?;
        validate_page_geometry(
            page_number,
            "MediaBox",
            media_box,
            expectation.width_points,
            expectation.height_points,
        )?;

        let crop_box = match inherited_page_value(document, page_id, b"CropBox") {
            Some(value) => parse_page_box(document, value, page_number, "CropBox")?,
            None => media_box,
        };
        validate_page_geometry(
            page_number,
            "CropBox",
            crop_box,
            expectation.width_points,
            expectation.height_points,
        )?;

        validate_zero_rotation(document, page_id, page_number)?;

        let content = document
            .get_page_content(page_id)
            .map_err(|error| HtmlOutputError::InvalidPdf(error.to_string()))?;
        if content.iter().all(u8::is_ascii_whitespace) {
            return Err(HtmlOutputError::EmptyPage { page: page_number });
        }
    }

    Ok(PdfValidationReport {
        page_count: expectation.expected_page_count,
        width_points: expectation.width_points,
        height_points: expectation.height_points,
    })
}

fn validate_pdf_evidence(
    document: &Document,
    expectation: &PdfExpectation,
) -> Result<(), HtmlOutputError> {
    let info = document_info_dictionary(document);
    for (key, field, expected) in [
        (
            FORM_CODE_INFO_KEY,
            "form code",
            expectation.form_code.as_str(),
        ),
        (REVISION_INFO_KEY, "revision", expectation.revision.as_str()),
        (
            ENVELOPE_HASH_INFO_KEY,
            "envelope hash",
            expectation.envelope_hash.as_str(),
        ),
    ] {
        let actual = info
            .as_ref()
            .and_then(|dictionary| dictionary.get(key).ok())
            .and_then(|value| resolved_object(document, value))
            .and_then(|value| value.as_string().ok())
            .map(|value| value.into_owned());
        if actual.as_deref() != Some(expected) {
            return Err(HtmlOutputError::EvidenceMismatch {
                field,
                expected: expected.to_string(),
                actual,
            });
        }
    }
    let expected_render_binding_hash = render_binding_hash(document, expectation)?;
    let actual_render_binding_hash = info
        .as_ref()
        .and_then(|dictionary| dictionary.get(RENDER_BINDING_HASH_INFO_KEY).ok())
        .and_then(|value| resolved_object(document, value))
        .and_then(|value| value.as_string().ok())
        .map(|value| value.into_owned());
    if actual_render_binding_hash.as_deref() != Some(expected_render_binding_hash.as_str()) {
        return Err(HtmlOutputError::EvidenceMismatch {
            field: "render binding hash",
            expected: expected_render_binding_hash,
            actual: actual_render_binding_hash,
        });
    }
    Ok(())
}

pub(crate) fn apply_pdf_evidence(
    document: &mut Document,
    expectation: &PdfExpectation,
    render_binding_hash: &str,
) {
    let mut info = document_info_dictionary(document).unwrap_or_default();
    info.set(
        FORM_CODE_INFO_KEY,
        Object::string_literal(expectation.form_code.as_bytes()),
    );
    info.set(
        REVISION_INFO_KEY,
        Object::string_literal(expectation.revision.as_bytes()),
    );
    info.set(
        ENVELOPE_HASH_INFO_KEY,
        Object::string_literal(expectation.envelope_hash.as_bytes()),
    );
    info.set(
        RENDER_BINDING_HASH_INFO_KEY,
        Object::string_literal(render_binding_hash.as_bytes()),
    );
    let info_id = document.add_object(info);
    document.trailer.set("Info", info_id);
}

pub(crate) fn ensure_reserved_evidence_absent(document: &Document) -> Result<(), HtmlOutputError> {
    let Some(info) = document_info_dictionary(document) else {
        return Ok(());
    };
    for (key, field) in [
        (FORM_CODE_INFO_KEY, "form code"),
        (REVISION_INFO_KEY, "revision"),
        (ENVELOPE_HASH_INFO_KEY, "envelope hash"),
        (RENDER_BINDING_HASH_INFO_KEY, "render binding hash"),
    ] {
        if info.has(key) {
            return Err(HtmlOutputError::PreexistingEvidence { field });
        }
    }
    Ok(())
}

pub(crate) fn render_binding_hash(
    document: &Document,
    expectation: &PdfExpectation,
) -> Result<String, HtmlOutputError> {
    let pages = document.get_pages();
    let mut hasher = Sha256::new();
    hasher.update(RENDER_BINDING_HASH_DOMAIN);
    hash_bytes(&mut hasher, expectation.form_code.as_bytes());
    hash_bytes(&mut hasher, expectation.revision.as_bytes());
    hash_bytes(&mut hasher, expectation.envelope_hash.as_bytes());
    hasher.update((expectation.expected_page_count as u64).to_be_bytes());
    hasher.update(expectation.width_points.to_bits().to_be_bytes());
    hasher.update(expectation.height_points.to_bits().to_be_bytes());
    hash_length(&mut hasher, pages.len());

    let mut visited = BTreeSet::new();
    for (page_number, page_id) in pages {
        hasher.update(b"page\0");
        hasher.update(page_number.to_be_bytes());
        let page = document
            .get_dictionary(page_id)
            .map_err(|error| HtmlOutputError::InvalidPdf(error.to_string()))?;
        hash_dictionary(document, page, &mut hasher, &mut visited, &[b"Parent"])?;
    }
    Ok(format!("{:x}", hasher.finalize()))
}

fn hash_object(
    document: &Document,
    object: &Object,
    hasher: &mut Sha256,
    visited: &mut BTreeSet<ObjectId>,
) -> Result<(), HtmlOutputError> {
    match object {
        Object::Null => hasher.update(b"null\0"),
        Object::Boolean(value) => {
            hasher.update(b"bool\0");
            hasher.update([u8::from(*value)]);
        }
        Object::Integer(value) => {
            hasher.update(b"integer\0");
            hasher.update(value.to_be_bytes());
        }
        Object::Real(value) => {
            hasher.update(b"real\0");
            hasher.update(value.to_bits().to_be_bytes());
        }
        Object::Name(value) => {
            hasher.update(b"name\0");
            hash_bytes(hasher, value);
        }
        Object::String(value, format) => {
            hasher.update(b"string\0");
            hasher.update([match format {
                lopdf::StringFormat::Literal => 0,
                lopdf::StringFormat::Hexadecimal => 1,
            }]);
            hash_bytes(hasher, value);
        }
        Object::Array(values) => {
            hasher.update(b"array\0");
            hash_length(hasher, values.len());
            for value in values {
                hash_object(document, value, hasher, visited)?;
            }
        }
        Object::Dictionary(dictionary) => {
            hasher.update(b"dictionary\0");
            hash_dictionary(document, dictionary, hasher, visited, &[])?;
        }
        Object::Stream(stream) => {
            hasher.update(b"stream\0");
            hash_dictionary(document, &stream.dict, hasher, visited, &[])?;
            hash_bytes(hasher, &stream.content);
        }
        Object::Reference(object_id) => {
            hasher.update(b"reference\0");
            hasher.update(object_id.0.to_be_bytes());
            hasher.update(object_id.1.to_be_bytes());
            if visited.insert(*object_id) {
                let resolved = document
                    .get_object(*object_id)
                    .map_err(|error| HtmlOutputError::InvalidPdf(error.to_string()))?;
                hash_object(document, resolved, hasher, visited)?;
            } else {
                hasher.update(b"visited\0");
            }
        }
    }
    Ok(())
}

fn hash_dictionary(
    document: &Document,
    dictionary: &Dictionary,
    hasher: &mut Sha256,
    visited: &mut BTreeSet<ObjectId>,
    ignored_keys: &[&[u8]],
) -> Result<(), HtmlOutputError> {
    let mut entries = dictionary
        .iter()
        .filter(|(key, _)| !ignored_keys.contains(&key.as_slice()))
        .collect::<Vec<_>>();
    entries.sort_unstable_by_key(|(left, _)| *left);
    hash_length(hasher, entries.len());
    for (key, value) in entries {
        hash_bytes(hasher, key);
        hash_object(document, value, hasher, visited)?;
    }
    Ok(())
}

fn hash_bytes(hasher: &mut Sha256, bytes: &[u8]) {
    hash_length(hasher, bytes.len());
    hasher.update(bytes);
}

fn hash_length(hasher: &mut Sha256, length: usize) {
    hasher.update((length as u64).to_be_bytes());
}

fn document_info_dictionary(document: &Document) -> Option<Dictionary> {
    let info = document.trailer.get(b"Info").ok()?;
    resolved_object(document, info)?.as_dict().ok().cloned()
}

pub(crate) fn inherited_page_box(
    document: &Document,
    page_id: ObjectId,
    key: &[u8],
    page_number: u32,
) -> Result<[f64; 4], HtmlOutputError> {
    let value = inherited_page_value(document, page_id, key).ok_or_else(|| {
        HtmlOutputError::InvalidPageBox {
            page: page_number,
            box_name: "MediaBox",
            reason: "missing inherited page box".to_string(),
        }
    })?;
    parse_page_box(document, value, page_number, "MediaBox")
}

pub(crate) fn inherited_page_value<'a>(
    document: &'a Document,
    mut object_id: ObjectId,
    key: &[u8],
) -> Option<&'a Object> {
    for _ in 0..64 {
        let dictionary = document.get_dictionary(object_id).ok()?;
        if let Ok(value) = dictionary.get(key) {
            return Some(value);
        }
        object_id = dictionary.get(b"Parent").ok()?.as_reference().ok()?;
    }
    None
}

pub(crate) fn parse_page_box(
    document: &Document,
    value: &Object,
    page_number: u32,
    box_name: &'static str,
) -> Result<[f64; 4], HtmlOutputError> {
    let value =
        resolved_object(document, value).ok_or_else(|| HtmlOutputError::InvalidPageBox {
            page: page_number,
            box_name,
            reason: "indirect page box could not be resolved".to_string(),
        })?;
    let values = value
        .as_array()
        .map_err(|_| HtmlOutputError::InvalidPageBox {
            page: page_number,
            box_name,
            reason: "page box must be an array".to_string(),
        })?;
    if values.len() != 4 {
        return Err(HtmlOutputError::InvalidPageBox {
            page: page_number,
            box_name,
            reason: format!(
                "page box must have four coordinates, found {}",
                values.len()
            ),
        });
    }
    let mut parsed = [0.0; 4];
    for (index, coordinate) in values.iter().enumerate() {
        parsed[index] =
            object_number(document, coordinate).ok_or_else(|| HtmlOutputError::InvalidPageBox {
                page: page_number,
                box_name,
                reason: format!("coordinate {index} is not a finite number"),
            })?;
    }
    if parsed[2] <= parsed[0] || parsed[3] <= parsed[1] {
        return Err(HtmlOutputError::InvalidPageBox {
            page: page_number,
            box_name,
            reason: "upper-right coordinates must exceed lower-left coordinates".to_string(),
        });
    }
    Ok(parsed)
}

pub(crate) fn validate_page_geometry(
    page: u32,
    box_name: &'static str,
    actual: [f64; 4],
    expected_width: f64,
    expected_height: f64,
) -> Result<(), HtmlOutputError> {
    let expected = [0.0, 0.0, expected_width, expected_height];
    if actual
        .iter()
        .zip(expected)
        .any(|(actual, expected)| (actual - expected).abs() > GEOMETRY_TOLERANCE_POINTS)
    {
        return Err(HtmlOutputError::PageGeometry {
            page,
            box_name,
            expected_width,
            expected_height,
            actual,
        });
    }
    Ok(())
}

pub(crate) fn validate_zero_rotation(
    document: &Document,
    page_id: ObjectId,
    page_number: u32,
) -> Result<(), HtmlOutputError> {
    let Some(rotation) = inherited_page_value(document, page_id, b"Rotate") else {
        return Ok(());
    };
    let rotation =
        object_number(document, rotation).ok_or_else(|| HtmlOutputError::InvalidPageBox {
            page: page_number,
            box_name: "Rotate",
            reason: "rotation must be a finite number".to_string(),
        })?;
    if rotation.abs() > f64::EPSILON {
        return Err(HtmlOutputError::UnexpectedRotation {
            page: page_number,
            rotation,
        });
    }
    Ok(())
}

fn object_number(document: &Document, value: &Object) -> Option<f64> {
    let value = resolved_object(document, value)?;
    let number = match value {
        Object::Integer(value) => *value as f64,
        Object::Real(value) => f64::from(*value),
        _ => return None,
    };
    number.is_finite().then_some(number)
}

fn resolved_object<'a>(document: &'a Document, mut value: &'a Object) -> Option<&'a Object> {
    for _ in 0..64 {
        match value {
            Object::Reference(object_id) => value = document.get_object(*object_id).ok()?,
            _ => return Some(value),
        }
    }
    None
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
        validate_pdf_bytes(&stamped, &expectation(1))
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

        let error = validate_pdf_bytes(&changed, &expectation)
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
