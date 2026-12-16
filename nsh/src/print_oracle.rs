//! The WKWebView print oracle, while the frozen HTML sheets are still the reference.
//!
//! The helper binary uses these fixtures to fill today's HTML print path with the official dummy
//! payloads, capture it through the same hidden WKWebView production printing uses, and write a
//! manifest the native-PDF comparison can consume. The binary is a separate target because the
//! capture needs a process whose main thread runs its CoreFoundation run loop, which services
//! the main dispatch queue while preserving main-thread identity.
//!
//! PDFKit extraction does not carry every split comb glyph correctly (a visible digit can extract
//! as another digit), so the manifest records exactly which rendered values the oracle text carries;
//! the native-PDF comparison must match that carried subset rather than inventing a stronger oracle.
//! Wrong-page and wrong-form negative controls belong to that comparison harness, not to capture.

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

const SAMPLE_DIR: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../crates/bir-core/tests/sample-payloads"
);
const EXPECTED_FORM_COUNT: usize = 44;
// Print's paper is exact A4: PDFKit's print operation uses the same constants as the native sheet.
// The WK capture rectangle is fractional CSS geometry, not a floored whole-pixel clip.
#[cfg(any(target_os = "macos", test))]
const ORACLE_WIDTH_PT: f64 = bir_app_api::print_sheet::PAPER_WIDTH_PT as f64;
#[cfg(any(target_os = "macos", test))]
const ORACLE_HEIGHT_PT: f64 = bir_app_api::print_sheet::PAPER_HEIGHT_PT as f64;
#[cfg(target_os = "macos")]
const PAGE_TOLERANCE_PT: f64 = 0.05;
// Bitmaps need integer dimensions. The pin rasterizes exact-A4 pages into the smallest whole
// CSS-pixel grid that covers the page, so container metadata and producer timestamps cannot affect it.
const RASTER_WIDTH_PX: usize = 794;
const RASTER_HEIGHT_PX: usize = 1123;

/// One print oracle input. Filled samples use their payload stem; blank samples use the print slug.
#[derive(Debug, Clone, PartialEq)]
pub struct OracleSample {
    /// The artifact stem (`2551Q-122025Q1`, the 2307 fixture's invented stem, or a blank print slug).
    pub stem: String,
    /// The form code the print API takes.
    pub form_code: String,
    /// The frozen HTML print slug.
    pub slug: String,
    /// The print writer keys and values.
    pub fields: BTreeMap<String, String>,
    /// The sample tax year used to build its draft.
    pub year: u16,
    /// The sample filing period used to build its draft.
    pub period: u8,
}

/// What the WKWebView capture of one sample proved.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OracleArtifact {
    /// The payload stem.
    pub stem: String,
    /// The form code.
    pub form_code: String,
    /// The frozen HTML print slug.
    pub slug: String,
    /// The PDF file name inside the oracle output directory.
    pub pdf_file: String,
    /// The filled static HTML file name inside the oracle output directory.
    pub html_file: String,
    /// SHA-256 of the exact HTML handed to WKWebView.
    pub html_sha256: String,
    /// SHA-256 of the captured PDF. WebKit does not make this byte-stable across identical captures.
    pub pdf_sha256: String,
    /// SHA-256 of the pages rasterized onto the fixed CSS-pixel grid; this is the enforceable PDF pin.
    pub normalized_raster_sha256: String,
    /// Normalized raster width in pixels.
    pub raster_width_px: usize,
    /// Normalized raster height in pixels.
    pub raster_height_px: usize,
    /// Captured pages.
    pub pages: usize,
    /// First-page width in PDF points.
    pub width_pt: f64,
    /// First-page height in PDF points.
    pub height_pt: f64,
    /// Captured PDF size in bytes.
    pub pdf_bytes: u64,
    /// Drawing instructions in all pages.
    pub content_bytes: u32,
    /// Nonempty visible input values, short ones included, in the filled HTML.
    pub text_values: Vec<String>,
    /// Count of `text_values`.
    pub text_values_total: usize,
    /// Visible values PDFKit's text extraction carries.
    pub text_values_checked: usize,
    /// Visible values PDFKit's text extraction does not carry (split comb glyphs can extract incorrectly).
    pub text_values_missing: Vec<String>,
}

/// The structural and text checks of one capture.
#[derive(Debug, Clone, PartialEq)]
pub struct OracleValidation {
    /// Captured pages.
    pub pages: usize,
    /// First-page width in PDF points.
    pub width_pt: f64,
    /// First-page height in PDF points.
    pub height_pt: f64,
    /// Drawing instructions in all pages.
    pub content_bytes: u32,
    /// SHA-256 of the pages rasterized onto the fixed CSS-pixel grid.
    pub normalized_raster_sha256: String,
    /// Nonempty visible input values, short ones included, in the filled HTML.
    pub text_values: Vec<String>,
    /// Count of `text_values`.
    pub text_values_total: usize,
    /// Visible values PDFKit's text extraction carries.
    pub text_values_checked: usize,
    /// Visible values PDFKit's text extraction does not carry (split comb glyphs can extract incorrectly).
    pub text_values_missing: Vec<String>,
}

/// Every official dummy payload, plus the 2307 certificate fixture that has no official payload.
pub fn samples() -> Result<Vec<OracleSample>, String> {
    let directory = PathBuf::from(SAMPLE_DIR);
    let entries = std::fs::read_dir(&directory)
        .map_err(|error| format!("Cannot read {}: {error}", directory.display()))?;
    let mut samples = Vec::new();
    for entry in entries {
        let entry = entry.map_err(|error| format!("Cannot list samples: {error}"))?;
        let name = entry.file_name().to_string_lossy().into_owned();
        let Some(stem) = name.strip_suffix(".official.xml") else {
            continue;
        };
        let form_code = stem
            .split('-')
            .next()
            .ok_or_else(|| format!("Sample {stem} has no form code"))?
            .to_owned();
        let slug = bir_app_api::print_slug_for(&form_code)
            .ok_or_else(|| format!("Sample {stem} names unknown form {form_code}"))?
            .to_owned();
        let xml = std::fs::read_to_string(entry.path())
            .map_err(|error| format!("Cannot read {}: {error}", entry.path().display()))?;
        let mut sample = OracleSample {
            stem: stem.to_owned(),
            form_code,
            slug,
            fields: parse_official_xml(&xml),
            year: 2025,
            period: 1,
        };
        let (year, period) = sample_year_period(&sample);
        sample.year = year;
        sample.period = period;
        samples.push(sample);
    }
    samples.push(sample_2307());
    samples.sort_by(|left, right| left.stem.cmp(&right.stem));
    let forms: BTreeSet<&str> = samples
        .iter()
        .map(|sample| sample.form_code.as_str())
        .collect();
    if forms.len() != EXPECTED_FORM_COUNT {
        return Err(format!(
            "Oracle samples cover {} forms, not {EXPECTED_FORM_COUNT}",
            forms.len()
        ));
    }
    if samples.iter().any(|sample| sample.fields.is_empty()) {
        return Err("An oracle sample has no print fields".to_owned());
    }
    Ok(samples)
}

/// One blank print input for every form covered by the official sample corpus.
pub fn blank_samples() -> Result<Vec<OracleSample>, String> {
    let mut slugs = BTreeMap::new();
    for sample in samples()? {
        slugs
            .entry(sample.form_code)
            .or_insert((sample.slug, sample.year, sample.period));
    }
    if slugs.len() != EXPECTED_FORM_COUNT {
        return Err(format!(
            "Blank oracle inputs cover {} forms, not {EXPECTED_FORM_COUNT}",
            slugs.len()
        ));
    }
    Ok(slugs
        .into_iter()
        .map(|(form_code, (slug, year, period))| OracleSample {
            stem: slug.clone(),
            form_code,
            slug,
            fields: BTreeMap::new(),
            year,
            period,
        })
        .collect())
}

/// Capture `html` through the same hidden WKWebView production printing uses.
#[cfg(target_os = "macos")]
pub fn capture_pdf(html: &str) -> Result<Vec<u8>, String> {
    crate::print::wkwebview_oracle_pdf(html)
}

/// Capture is macOS-only; other platforms have no WKWebView oracle.
#[cfg(not(target_os = "macos"))]
pub fn capture_pdf(_html: &str) -> Result<Vec<u8>, String> {
    Err("The WKWebView print oracle runs on macOS only.".to_owned())
}

/// Rasterize every PDF page onto the fixed CSS-pixel print grid and hash the RGBA bytes. The PDF
/// container hash is informational only: WKWebView changes timestamps/ids between byte-identical captures.
#[cfg(target_os = "macos")]
fn normalized_raster_hash(path: &Path) -> Result<String, String> {
    use objc2_core_foundation::{CGPoint, CGRect, CGSize};
    use objc2_foundation::{NSString, NSURL};
    use std::ffi::c_void;

    #[link(name = "CoreGraphics", kind = "framework")]
    unsafe extern "C" {
        fn CGPDFDocumentCreateWithURL(url: *mut c_void) -> *mut c_void;
        fn CGPDFDocumentGetNumberOfPages(document: *mut c_void) -> usize;
        fn CGPDFDocumentGetPage(document: *mut c_void, page: usize) -> *mut c_void;
        fn CGPDFPageGetBoxRect(page: *mut c_void, box_type: i32) -> CGRect;
        fn CGColorSpaceCreateDeviceRGB() -> *mut c_void;
        fn CGBitmapContextCreate(
            data: *mut c_void,
            width: usize,
            height: usize,
            bits_per_component: usize,
            bytes_per_row: usize,
            color_space: *mut c_void,
            bitmap_info: u32,
        ) -> *mut c_void;
        fn CGContextSetRGBFillColor(
            context: *mut c_void,
            red: f64,
            green: f64,
            blue: f64,
            alpha: f64,
        );
        fn CGContextFillRect(context: *mut c_void, rect: CGRect);
        fn CGContextScaleCTM(context: *mut c_void, sx: f64, sy: f64);
        fn CGContextDrawPDFPage(context: *mut c_void, page: *mut c_void);
        fn CGContextFlush(context: *mut c_void);
    }
    #[link(name = "CoreFoundation", kind = "framework")]
    unsafe extern "C" {
        fn CFRelease(object: *mut c_void);
    }

    let path = path.display().to_string();
    // SAFETY: CoreGraphics' documented C API. The NSURL outlives document creation; Core
    // Foundation objects returned by Create functions are released exactly once. Each bitmap
    // context writes only inside its owned RGBA buffer and is flushed before that buffer is hashed.
    unsafe {
        let url = NSURL::fileURLWithPath(&NSString::from_str(&path));
        let document = CGPDFDocumentCreateWithURL((&*url as *const NSURL).cast_mut().cast());
        if document.is_null() {
            return Err(format!("CoreGraphics cannot open the oracle PDF {path}"));
        }
        let color_space = CGColorSpaceCreateDeviceRGB();
        if color_space.is_null() {
            CFRelease(document);
            return Err("CoreGraphics has no device RGB color space".to_owned());
        }
        let pages = CGPDFDocumentGetNumberOfPages(document);
        let mut digest = Sha256::new();
        for page_number in 1..=pages {
            let page = CGPDFDocumentGetPage(document, page_number);
            if page.is_null() {
                CFRelease(color_space);
                CFRelease(document);
                return Err(format!("CoreGraphics cannot read PDF page {page_number}"));
            }
            let media = CGPDFPageGetBoxRect(page, 0);
            let width = RASTER_WIDTH_PX;
            let height = RASTER_HEIGHT_PX;
            let mut rgba = vec![0u8; width * height * 4];
            // kCGImageAlphaPremultipliedLast. The byte order is fixed by this bitmap, not by PDF metadata.
            let context = CGBitmapContextCreate(
                rgba.as_mut_ptr().cast(),
                width,
                height,
                8,
                width * 4,
                color_space,
                1,
            );
            if context.is_null() {
                CFRelease(color_space);
                CFRelease(document);
                return Err("CoreGraphics cannot create the normalized raster context".to_owned());
            }
            CGContextSetRGBFillColor(context, 1.0, 1.0, 1.0, 1.0);
            CGContextFillRect(
                context,
                CGRect::new(
                    CGPoint::new(0.0, 0.0),
                    CGSize::new(width as f64, height as f64),
                ),
            );
            CGContextScaleCTM(
                context,
                width as f64 / media.size.width,
                height as f64 / media.size.height,
            );
            CGContextDrawPDFPage(context, page);
            CGContextFlush(context);
            digest.update(&rgba);
            CFRelease(context);
        }
        CFRelease(color_space);
        CFRelease(document);
        let digest = digest.finalize();
        Ok(digest.iter().map(|byte| format!("{byte:02x}")).collect())
    }
}

/// Validate the captured PDF against the filled HTML and the values visible in it.
#[cfg(target_os = "macos")]
pub fn validate_oracle_pdf(
    path: &Path,
    pdf: &[u8],
    html: &str,
    values_html: &str,
) -> Result<OracleValidation, String> {
    validate_oracle_pdf_inner(path, pdf, html, values_html, true)
}

/// Validate a blank-form capture. Empty input values are expected; any default values that are present still have to survive extraction.
#[cfg(target_os = "macos")]
pub fn validate_blank_oracle_pdf(
    path: &Path,
    pdf: &[u8],
    html: &str,
    values_html: &str,
) -> Result<OracleValidation, String> {
    validate_oracle_pdf_inner(path, pdf, html, values_html, false)
}

#[cfg(target_os = "macos")]
fn validate_oracle_pdf_inner(
    path: &Path,
    pdf: &[u8],
    html: &str,
    values_html: &str,
    require_values: bool,
) -> Result<OracleValidation, String> {
    let probe = crate::print::probe_pdf_for_oracle(path)?;
    let expected_pages = sheet_count(html);
    if probe.pages as usize != expected_pages {
        return Err(format!(
            "The oracle PDF has {} pages; the HTML has {expected_pages} sheets",
            probe.pages
        ));
    }
    let sizes = page_sizes(pdf)?;
    if sizes.len() != expected_pages {
        return Err(format!(
            "The oracle PDF parses as {} pages, not {expected_pages}",
            sizes.len()
        ));
    }
    for (index, (width, height, content_bytes)) in sizes.iter().enumerate() {
        if (width - ORACLE_WIDTH_PT).abs() > PAGE_TOLERANCE_PT
            || (height - ORACLE_HEIGHT_PT).abs() > PAGE_TOLERANCE_PT
        {
            return Err(format!(
                "Oracle page {} is {width:.2}x{height:.2} pt, not {ORACLE_WIDTH_PT:.2}x{ORACLE_HEIGHT_PT:.2} pt",
                index + 1
            ));
        }
        if *content_bytes == 0 {
            return Err(format!("Oracle page {} is blank", index + 1));
        }
    }
    if probe.content_bytes == 0 {
        return Err("The oracle PDF has blank pages".to_owned());
    }
    let normalized_raster_sha256 = normalized_raster_hash(path)?;
    let text = crate::print::pdf_text_for_oracle(path);
    let values = visible_values(values_html);
    let compact_text = compact(&text);
    let (checked, missing) = split_carried_values(&values, &compact_text)?;
    if values.is_empty() {
        if require_values {
            return Err("The filled oracle HTML has no visible values to check".to_owned());
        }
    } else if missing.len() == values.len() {
        return Err(
            "PDFKit's text extraction carries none of the visible oracle values".to_owned(),
        );
    }
    let total = values.len();
    let (width_pt, height_pt) = sizes
        .first()
        .map(|(width, height, _)| (*width, *height))
        .unwrap_or((0.0, 0.0));
    Ok(OracleValidation {
        pages: probe.pages as usize,
        width_pt,
        height_pt,
        content_bytes: probe.content_bytes,
        normalized_raster_sha256,
        text_values: values,
        text_values_total: total,
        text_values_checked: checked,
        text_values_missing: missing,
    })
}

/// Validate is implemented by the macOS helper; other platforms have no WKWebView oracle.
#[cfg(not(target_os = "macos"))]
pub fn validate_oracle_pdf(
    _path: &Path,
    _pdf: &[u8],
    _html: &str,
    _values_html: &str,
) -> Result<OracleValidation, String> {
    Err("The WKWebView print oracle runs on macOS only.".to_owned())
}

/// Validate is implemented by the macOS helper; other platforms have no WKWebView oracle.
#[cfg(not(target_os = "macos"))]
pub fn validate_blank_oracle_pdf(
    _path: &Path,
    _pdf: &[u8],
    _html: &str,
    _values_html: &str,
) -> Result<OracleValidation, String> {
    Err("The WKWebView print oracle runs on macOS only.".to_owned())
}

/// `artifact` fields derived from a validated capture.
pub fn artifact(
    sample: &OracleSample,
    validation: &OracleValidation,
    html: &str,
    pdf: &[u8],
) -> OracleArtifact {
    OracleArtifact {
        stem: sample.stem.clone(),
        form_code: sample.form_code.clone(),
        slug: sample.slug.clone(),
        pdf_file: format!("{}.pdf", sample.stem),
        html_file: format!("{}.html", sample.stem),
        html_sha256: sha256_hex(html.as_bytes()),
        pdf_sha256: sha256_hex(pdf),
        normalized_raster_sha256: validation.normalized_raster_sha256.clone(),
        raster_width_px: RASTER_WIDTH_PX,
        raster_height_px: RASTER_HEIGHT_PX,
        pages: validation.pages,
        width_pt: validation.width_pt,
        height_pt: validation.height_pt,
        pdf_bytes: pdf.len() as u64,
        content_bytes: validation.content_bytes,
        text_values: validation.text_values.clone(),
        text_values_total: validation.text_values_total,
        text_values_checked: validation.text_values_checked,
        text_values_missing: validation.text_values_missing.clone(),
    }
}

/// A SHA-256 digest in lower hex.
pub fn sha256_hex(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    digest.iter().map(|byte| format!("{byte:02x}")).collect()
}

#[cfg(any(target_os = "macos", test))]
fn sheet_count(html: &str) -> usize {
    html.split('<')
        .skip(1)
        .filter(|piece| {
            if piece.starts_with(['/', '!', '?']) {
                return false;
            }
            let Some(end) = piece.find('>') else {
                return false;
            };
            attribute(&piece[..end], "class")
                .is_some_and(|class| class.split_ascii_whitespace().any(|name| name == "sheet"))
        })
        .count()
}

#[cfg(target_os = "macos")]
fn page_sizes(pdf: &[u8]) -> Result<Vec<(f64, f64, usize)>, String> {
    let document = lopdf::Document::load_mem(pdf).map_err(|error| format!("Not a PDF: {error}"))?;
    document
        .get_pages()
        .into_values()
        .map(|id| {
            let page = document
                .get_dictionary(id)
                .map_err(|error| format!("A PDF page has no dictionary: {error}"))?;
            let media = page
                .get(b"MediaBox")
                .and_then(|media| media.as_array())
                .map_err(|error| format!("A PDF page has no MediaBox: {error}"))?;
            let number = |at: usize| {
                media
                    .get(at)
                    .and_then(|n| n.as_float().ok())
                    .map_or(0.0, f64::from)
            };
            let content_bytes = document
                .get_page_content(id)
                .map_or(0, |content| content.len());
            Ok((number(2) - number(0), number(3) - number(1), content_bytes))
        })
        .collect()
}

/// Split exact carried values from PDFKit extraction misses. A value that appears only with different
/// casing is a real print mismatch, not an extraction gap: it must fail even though extraction itself
/// cannot reliably carry every comb glyph in order.
#[cfg(any(target_os = "macos", test))]
fn split_carried_values(
    values: &[String],
    compact_text: &str,
) -> Result<(usize, Vec<String>), String> {
    let folded_text = compact_text.to_lowercase();
    let mut checked = 0;
    let mut missing = Vec::new();
    for value in values {
        let exact = compact(value);
        if compact_text.contains(&exact) {
            checked += 1;
        } else if folded_text.contains(&exact.to_lowercase()) {
            return Err(
                "PDFKit's text extraction carries a visible oracle value only in a different case"
                    .to_owned(),
            );
        } else {
            missing.push(value.clone());
        }
    }
    Ok((checked, missing))
}

#[cfg(any(target_os = "macos", test))]
fn visible_values(html: &str) -> Vec<String> {
    let mut values = BTreeSet::new();
    let mut slots: BTreeMap<String, BTreeMap<usize, String>> = BTreeMap::new();
    for piece in html.split("<input").skip(1) {
        let Some(end) = piece.find('>') else {
            continue;
        };
        let tag = &piece[..end];
        let Some(value) = attribute(tag, "value") else {
            continue;
        };
        let value = decode_entities(&value);
        if let Some(slot) = attribute(tag, "data-slot-index").and_then(|n| n.parse().ok()) {
            let name = attribute(tag, "name")
                .or_else(|| attribute(tag, "id"))
                .unwrap_or_default();
            slots.entry(name).or_default().insert(slot, value);
        } else if !value.trim().is_empty() {
            values.insert(value);
        }
    }
    for chars in slots.values() {
        let value: String = chars.values().map(String::as_str).collect();
        if !value.trim().is_empty() {
            values.insert(value);
        }
    }
    values.into_iter().collect()
}

#[cfg(any(target_os = "macos", test))]
fn attribute(tag: &str, name: &str) -> Option<String> {
    let needle = format!("{name}=\"");
    let start = tag.find(&needle)? + needle.len();
    let end = tag[start..].find('"')? + start;
    Some(tag[start..end].to_owned())
}

#[cfg(any(target_os = "macos", test))]
fn compact(text: &str) -> String {
    // Extraction differs in whitespace, never in case: the oracle compares the exact printed value.
    text.chars().filter(|ch| !ch.is_whitespace()).collect()
}

#[cfg(any(target_os = "macos", test))]
fn decode_entities(text: &str) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some(at) = rest.find('&') {
        out.push_str(&rest[..at]);
        rest = &rest[at + 1..];
        let Some(end) = rest.find(';') else {
            out.push('&');
            out.push_str(rest);
            return out;
        };
        let entity = &rest[..end];
        if let Some(ch) = decode_entity(entity) {
            out.push(ch);
        } else {
            out.push('&');
            out.push_str(entity);
            out.push(';');
        }
        rest = &rest[end + 1..];
    }
    out.push_str(rest);
    out
}

#[cfg(any(target_os = "macos", test))]
fn decode_entity(entity: &str) -> Option<char> {
    match entity {
        "amp" => return Some('&'),
        "lt" => return Some('<'),
        "gt" => return Some('>'),
        "quot" => return Some('"'),
        "apos" => return Some('\''),
        _ => {}
    }
    let digits = entity.strip_prefix('#')?;
    let value = if digits.starts_with(['x', 'X']) {
        u32::from_str_radix(&digits[1..], 16).ok()?
    } else {
        digits.parse().ok()?
    };
    char::from_u32(value)
}

fn parse_official_xml(xml: &str) -> BTreeMap<String, String> {
    let mut map = BTreeMap::new();
    let mut rest = xml;
    while let Some(open) = rest.find("<div>") {
        rest = &rest[open + 5..];
        let Some(close) = rest.find("</div>") else {
            break;
        };
        let body = &rest[..close];
        rest = &rest[close + 6..];
        let Some(eq) = body.find('=') else {
            continue;
        };
        let key = &body[..eq];
        let after_eq = &body[eq + 1..];
        let suffix = format!("{key}=");
        let raw = after_eq.strip_suffix(&suffix).unwrap_or(after_eq);
        map.insert(key.to_owned(), js_unescape_official(raw));
    }
    map
}

fn js_unescape_official(text: &str) -> String {
    bir_core::official_xml::js_unescape(text).unwrap_or_else(|| text.to_owned())
}

fn dummy_profile(form_code: &str, taxpayer_type: &str) -> bir_core::profile::TaxpayerProfile {
    serde_json::from_value(serde_json::json!({
        "id": null,
        "full_name": "Sample Dummy Taxpayer",
        "tin": {
            "segment1": "123",
            "segment2": "456",
            "segment3": "788",
            "branch": "00000"
        },
        "rdo_code": "039",
        "line_of_business": "Sample Consulting Services",
        "registered_address": "123 Sample Street, Barangay Example, Quezon City",
        "zip_code": "1100",
        "phone": "09170000000",
        "email": "sample.taxpayer@example.com",
        "default_form_type": form_code,
        "taxpayer_type": taxpayer_type,
        "business_start_date": "2020-01-15",
        "tax_elections": [{
            "taxable_year": 2025,
            "election": "GraduatedUnspecified",
            "elected_at": "2025-01-15T00:00:00",
            "source_form": "sample"
        }]
    }))
    .expect("dummy profile must deserialize")
}

fn sample_taxpayer_type(form_code: &str) -> &'static str {
    match form_code {
        "0605" | "1700" | "1701" | "1701A" | "1701MS" | "1701Q" | "1706" | "1707" | "1707A"
        | "1800" | "2307" | "2551Q" => "Individual",
        "1801" => "Estate",
        _ => "Corporation",
    }
}

fn sample_year_period(sample: &OracleSample) -> (u16, u8) {
    if sample.year != 2025 || sample.period != 1 {
        return (sample.year, sample.period);
    }
    let suffix = sample
        .stem
        .split_once('-')
        .map(|(_, suffix)| suffix)
        .unwrap_or_default();
    let digit_len = suffix
        .bytes()
        .take_while(|byte| byte.is_ascii_digit())
        .count();
    let digits = &suffix[..digit_len];
    let quarter = suffix[digit_len..]
        .strip_prefix('Q')
        .and_then(|quarter| quarter.parse::<u8>().ok());
    let four_digit_month_year = digits.len() == 4
        && digits
            .get(..2)
            .and_then(|month| month.parse::<u8>().ok())
            .is_some_and(|month| (1..=12).contains(&month));
    let year_digits = if quarter.is_some() {
        digits
    } else if digits.len() >= 8 {
        &digits[4..8]
    } else if digits.len() == 6 {
        &digits[2..6]
    } else if four_digit_month_year {
        &digits[2..4]
    } else {
        digits
    };
    let year = if year_digits.len() == 4 {
        year_digits.parse::<u16>().unwrap_or(2025)
    } else if year_digits.len() == 2 {
        2000 + year_digits.parse::<u16>().unwrap_or(25)
    } else {
        2025
    };
    if let Some(quarter) = quarter {
        return (year, quarter);
    }
    let entry_numbered = matches!(
        sample.form_code.as_str(),
        "0605" | "1606" | "1706" | "1707" | "1707A" | "1800" | "1801" | "2000OT" | "2307" | "2552"
    );
    if entry_numbered {
        return (year, 1);
    }
    let annual = matches!(
        sample.form_code.as_str(),
        "1604C"
            | "1604E"
            | "1604F"
            | "1700"
            | "1701"
            | "1701A"
            | "1701MS"
            | "1702EX"
            | "1702MX"
            | "1702RT"
    );
    if annual {
        return (year, 0);
    }
    let month = digits
        .get(..2)
        .and_then(|month| month.parse::<u8>().ok())
        .unwrap_or(1)
        .clamp(1, 12);
    (year, month)
}

/// Today's Print-button document for a blank return of one form: the fresh draft production opens,
/// then `print_map` (including its official zero defaults) and `preview_document_parts`.
pub fn blank_print_document(
    db: &bir_core::db::Database,
    sample: &OracleSample,
) -> Result<bir_app_api::screen_form_module::OfficialPrintDocument, String> {
    let kind = bir_core::forms::agent::AgentFormKind::from_code(&sample.form_code)
        .ok_or_else(|| format!("{} names unknown form {}", sample.stem, sample.form_code))?;
    let profile = dummy_profile(&sample.form_code, sample_taxpayer_type(&sample.form_code));
    let draft = bir_app_api::screen_form_module::load_draft(
        db,
        kind,
        &profile,
        sample.year,
        sample.period,
        true,
        None,
    )?;
    bir_app_api::screen_form_module::print_document_for_draft(
        db,
        kind,
        &draft,
        bir_app_api::screen_form_module::OfficialPrintImportReport {
            importer: "blank profile draft".to_string(),
            applied_keys: Vec::new(),
            skipped_keys: BTreeMap::new(),
            refused_keys: BTreeMap::new(),
            normalized_enrollment_metadata: false,
            importer_error: None,
        },
    )
}

/// Today's real Print-button document for one oracle sample.
pub fn real_print_document(
    db: &bir_core::db::Database,
    sample: &OracleSample,
) -> Result<bir_app_api::screen_form_module::OfficialPrintDocument, String> {
    let kind = bir_core::forms::agent::AgentFormKind::from_code(&sample.form_code)
        .ok_or_else(|| format!("{} names unknown form {}", sample.stem, sample.form_code))?;
    if sample.form_code == "2307" {
        let draft = serde_json::to_value(draft_2307()).map_err(|error| error.to_string())?;
        return bir_app_api::screen_form_module::print_document_for_draft(
            db,
            kind,
            &draft,
            bir_app_api::screen_form_module::OfficialPrintImportReport {
                importer: "pinned 2307 certificate fixture".to_string(),
                applied_keys: Vec::new(),
                skipped_keys: BTreeMap::new(),
                refused_keys: BTreeMap::new(),
                normalized_enrollment_metadata: false,
                importer_error: None,
            },
        );
    }
    let path = PathBuf::from(SAMPLE_DIR).join(format!("{}.official.xml", sample.stem));
    let xml = std::fs::read_to_string(&path)
        .map_err(|error| format!("cannot read {}: {error}", path.display()))?;
    let profile = dummy_profile(&sample.form_code, sample_taxpayer_type(&sample.form_code));
    let (year, period) = sample_year_period(sample);
    bir_app_api::screen_form_module::official_print_document(db, kind, &profile, year, period, &xml)
}

/// The v2 print document of the sample as a dry-run test send. Production decides the warning in
/// `print_map` from the stored lifecycle facts; this mutates those facts before the same print call.
pub fn test_send_print_document(
    db: &bir_core::db::Database,
    sample: &OracleSample,
) -> Result<bir_app_api::screen_form_module::OfficialPrintDocument, String> {
    let kind = bir_core::forms::agent::AgentFormKind::from_code(&sample.form_code)
        .ok_or_else(|| format!("{} names unknown form {}", sample.stem, sample.form_code))?;
    let base = real_print_document(db, sample)?;
    let mut draft = base.draft.clone();
    let lifecycle = if draft["lifecycle"].is_object() {
        &mut draft["lifecycle"]
    } else {
        &mut draft
    };
    lifecycle["status"] = serde_json::json!("Submitted");
    lifecycle["submitted_dry_run"] = serde_json::json!(true);
    bir_app_api::screen_form_module::print_document_for_draft(db, kind, &draft, base.import)
}

/// The v2 print document of the sample with `held_keys` blank, as a Form library sample prints them.
pub fn held_box_sample_print_document(
    db: &bir_core::db::Database,
    sample: &OracleSample,
    held_keys: &[String],
) -> Result<bir_app_api::screen_form_module::OfficialPrintDocument, String> {
    let kind = bir_core::forms::agent::AgentFormKind::from_code(&sample.form_code)
        .ok_or_else(|| format!("{} names unknown form {}", sample.stem, sample.form_code))?;
    let base = real_print_document(db, sample)?;
    bir_app_api::screen_form_module::print_document_for_sample_draft(
        db,
        kind,
        &base.draft,
        held_keys,
        base.import,
    )
}

fn draft_2307() -> bir_core::forms::form_2307::Form2307Draft {
    use bir_core::forms::form_2307::{Form2307Draft, Form2307Row, Form2307Signatory};

    let profile = dummy_profile("2307", "Individual");
    let mut draft = Form2307Draft::new_from_profile(&profile, 2025, 1);
    draft.lifecycle.created_at = "2025-12-01T01:02:03+00:00".into();
    draft.payee_tin1 = "222".into();
    draft.payee_tin2 = "333".into();
    draft.payee_tin3 = "444".into();
    draft.payee_tin_branch = "00001".into();
    draft.payee_name = "ACME SUPPLIES CO".into();
    draft.payee_registered_address = "9 SUPPLIER ROAD".into();
    draft.payee_zip_code = "3513".into();
    draft.payee_foreign_address = "10 DOWNING ST".into();
    let rows = |description: &str, atc_prefix: &str| {
        (0..10)
            .map(|row| Form2307Row {
                description: format!("{description} ROW {}", row + 1),
                atc: format!("{atc_prefix}{row:02}"),
                ..Form2307Row::default()
            })
            .collect::<Vec<_>>()
    };
    draft.expanded_rows = rows("EXPANDED WITHHOLDING", "WI1");
    draft.business_rows = rows("BUSINESS TAX", "WB0");
    draft.payor_signatory = Form2307Signatory {
        name: "JUANA SANTOS".into(),
        title_or_designation: "PRESIDENT".into(),
        tin: "111222333".into(),
        tax_agent_accreditation_number: "TA-PAYOR-001".into(),
        tax_agent_date_of_issue: "01/15/2025".into(),
        tax_agent_date_of_expiry: "01/15/2028".into(),
    };
    draft.payee_signatory = Form2307Signatory {
        name: "PEDRO CRUZ".into(),
        title_or_designation: "CFO".into(),
        tin: "444555666".into(),
        tax_agent_accreditation_number: "TA-PAYEE-002".into(),
        tax_agent_date_of_issue: "02/20/2025".into(),
        tax_agent_date_of_expiry: "02/20/2028".into(),
    };
    draft.recompute();
    draft
}

fn sample_2307() -> OracleSample {
    let draft = draft_2307();
    OracleSample {
        stem: "2307-2025Q1".to_owned(),
        form_code: "2307".to_owned(),
        slug: bir_app_api::print_slug_for("2307")
            .expect("2307 has a print slug")
            .to_owned(),
        fields: draft.to_print_field_map(),
        year: 2025,
        period: 1,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn official_samples_cover_every_form() {
        let samples = samples().expect("samples");
        assert_eq!(samples.len(), 80);
        let forms: BTreeSet<&str> = samples
            .iter()
            .map(|sample| sample.form_code.as_str())
            .collect();
        assert_eq!(forms.len(), 44);
        assert!(samples.iter().all(|sample| !sample.fields.is_empty()));
    }

    #[test]
    fn blank_v2_documents_use_the_print_map_and_zero_defaults() {
        let db = bir_core::db::Database::open_ephemeral().expect("scratch database");
        let samples = blank_samples().expect("blank samples");
        assert_eq!(samples.len(), 44);
        let slugs: BTreeSet<&str> = samples.iter().map(|sample| sample.slug.as_str()).collect();
        assert_eq!(slugs.len(), 44);
        assert!(samples.iter().all(|sample| sample.fields.is_empty()));
        let sample = samples
            .iter()
            .find(|sample| sample.stem == "2551q-2018")
            .expect("2551Q blank sample");
        let document = blank_print_document(&db, sample).expect("2551Q blank print document");
        assert_eq!(
            document.writer,
            "screen_form_module::print_map + bir_module::preview_document_parts"
        );
        assert!(sheet_count(&document.html) > 0);
        assert!(
            !document.zero_default_keys.is_empty(),
            "print_map must apply at least one official zero default on a blank form"
        );
        assert!(
            !visible_values(&document.editable_html).is_empty(),
            "the blank profile draft still prints visible profile and zero-default values"
        );
    }

    #[test]
    fn real_print_documents_use_print_formatting_and_expose_unmapped_rows() {
        let db = bir_core::db::Database::open_ephemeral().expect("scratch database");
        let samples = samples().expect("samples");
        let document = |stem: &str| {
            let sample = samples
                .iter()
                .find(|sample| sample.stem == stem)
                .expect(stem);
            real_print_document(&db, sample).expect(stem)
        };
        assert_eq!(
            document("1700-2025").fields["frm1700:txtPg1I10Email"],
            "sample.taxpayer@example.com"
        );
        assert_eq!(
            document("1606-06152025_T123456").fields["frm1606:txtTotalN"],
            "48"
        );
        assert_eq!(
            document("1707-06302025").fields["frm1707:txtPg1I6SellerTIN1"],
            "111-222-333-00000"
        );
        let schedules = document("2550Q-122025Q1-schedules");
        assert!(
            schedules.draft["schedule_1"]
                .as_array()
                .expect("schedule rows")
                .len()
                > 2
        );
        assert!(!schedules.fields.contains_key("txtDatePurchase12"));
    }

    #[test]
    fn v2_covers_test_send_and_held_box_sample_printing() {
        let db = bir_core::db::Database::open_ephemeral().expect("scratch database");
        let samples = samples().expect("samples");
        let sample = samples
            .iter()
            .find(|sample| sample.stem == "1601C-062025")
            .expect("1601C sample");

        let test_send = test_send_print_document(&db, sample).expect("test-send print document");
        assert!(test_send.test_send);
        assert!(
            test_send
                .html
                .contains("Test send: not filed. Nothing reached the BIR."),
            "the v2 document carries the dry-run test-send sheet marking"
        );

        let base = real_print_document(&db, sample).expect("1601C print document");
        let held = base
            .fields
            .iter()
            .find(|(_, value)| matches!(value.as_str(), "0" | "0.00"))
            .map(|(key, _)| key.clone())
            .expect("1601C has an official zero-default printed box");
        let document = held_box_sample_print_document(&db, sample, std::slice::from_ref(&held))
            .expect("held-box sample print document");
        assert_eq!(
            document.fields.get(&held).map(String::as_str),
            Some(""),
            "the v2 sample path clears held boxes after print_map's zero defaults"
        );
    }

    #[test]
    fn oracle_page_size_matches_print_a4() {
        let width_css = f64::from(bir_app_api::print_sheet::PAPER_WIDTH_PT) * (96.0 / 72.0);
        let height_css = f64::from(bir_app_api::print_sheet::PAPER_HEIGHT_PT) * (96.0 / 72.0);
        assert!((width_css - 793.7067).abs() < 0.001);
        assert!((height_css - 1122.52).abs() < 0.001);
        assert_eq!(
            ORACLE_WIDTH_PT,
            f64::from(bir_app_api::print_sheet::PAPER_WIDTH_PT)
        );
        assert_eq!(
            ORACLE_HEIGHT_PT,
            f64::from(bir_app_api::print_sheet::PAPER_HEIGHT_PT)
        );
        assert_eq!(RASTER_WIDTH_PX, width_css.ceil() as usize);
        assert_eq!(RASTER_HEIGHT_PX, height_css.ceil() as usize);
    }

    #[test]
    fn carried_text_requires_exact_case_but_allows_extraction_gaps() {
        let values = vec!["Mc".to_owned(), "039".to_owned()];
        let error = split_carried_values(&values, "mc398")
            .expect_err("a case-folded carried value is a print mismatch");
        assert!(error.contains("different case"));
        assert!(
            split_carried_values(&["mc".to_owned()], "MC").is_err(),
            "the case check is symmetric"
        );
        assert_eq!(
            split_carried_values(&values, "Mc398").expect("exact value plus one extraction gap"),
            (1, vec!["039".to_owned()])
        );
    }

    #[test]
    fn blank_oracle_1702mx_uses_the_mmyy_year() {
        let db = bir_core::db::Database::open_ephemeral().expect("scratch database");
        let sample = blank_samples()
            .expect("blank samples")
            .into_iter()
            .find(|sample| sample.stem == "1702mx-2018c")
            .expect("1702MX blank sample");
        let document = blank_print_document(&db, &sample).expect("1702MX blank print document");
        assert_eq!(document.draft["taxable_year"].as_u64(), Some(2025));
    }

    #[test]
    fn blank_oracle_1600wp_uses_the_pinned_day() {
        let db = bir_core::db::Database::open_ephemeral().expect("scratch database");
        let sample = blank_samples()
            .expect("blank samples")
            .into_iter()
            .find(|sample| sample.stem == "1600wp-2010")
            .expect("1600WP blank sample");
        let document = blank_print_document(&db, &sample).expect("1600WP blank print document");
        assert_eq!(document.fields["derived:att_from_dd"], "15");
        assert_eq!(document.fields["derived:att_to_dd"], "15");
    }

    #[test]
    fn mmyy_suffixes_parse_as_month_and_two_digit_year() {
        let sample = |stem: &str| OracleSample {
            stem: stem.to_owned(),
            form_code: "1702MX".to_owned(),
            slug: "1702mx-2018c".to_owned(),
            fields: BTreeMap::new(),
            year: 2025,
            period: 1,
        };
        assert_eq!(sample_year_period(&sample("1702MX-0625-fiscal")), (2025, 0));
        assert_eq!(sample_year_period(&sample("1702MX-1225")), (2025, 0));
        assert_eq!(sample_year_period(&sample("1702MX-122025")), (2025, 0));
    }

    #[test]
    fn sheet_count_includes_additional_sheet_classes() {
        let html = r#"<div class="sheet">one</div><div class="sheet sheet-flow">two</div><section class="receipt sheet">three</section><div class="sheetish">no</div>"#;
        assert_eq!(sheet_count(html), 3);
    }

    #[test]
    fn digitless_stems_fall_back_without_panicking() {
        let sample = OracleSample {
            stem: "entry-certificate".to_owned(),
            form_code: "2307".to_owned(),
            slug: "2307-2018".to_owned(),
            fields: BTreeMap::new(),
            year: 2025,
            period: 1,
        };
        assert_eq!(sample_year_period(&sample), (2025, 1));
    }

    #[test]
    fn input_values_decode_entities() {
        let html = r#"<input name="a" value="A &amp; B&#10;C"><input name="b" value=""><input name="short" value="Y"><input name="case" value="Mc">"#;
        assert_eq!(
            visible_values(html),
            vec!["A & B\nC".to_owned(), "Mc".to_owned(), "Y".to_owned()]
        );
        assert_eq!(compact("McCase"), "McCase");
    }

    #[test]
    fn comb_slots_join_in_slot_order() {
        let html = r#"<input name="amount" data-slot-index="2" value="C"><input name="amount" data-slot-index="0" value="A"><input name="amount" data-slot-index="1" value="B">"#;
        assert_eq!(visible_values(html), vec!["ABC".to_owned()]);
    }
}
