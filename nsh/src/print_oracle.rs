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
const ORACLE_WIDTH_PT: f64 = 594.75;
const ORACLE_HEIGHT_PT: f64 = 841.5;
const PAGE_TOLERANCE_PT: f64 = 0.05;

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
    /// SHA-256 of the captured PDF.
    pub pdf_sha256: String,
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
    /// Nonempty visible input values of at least three characters in the filled HTML.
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
    /// Nonempty visible input values of at least three characters in the filled HTML.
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
        samples.push(OracleSample {
            stem: stem.to_owned(),
            form_code,
            slug,
            fields: parse_official_xml(&xml),
        });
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
        slugs.entry(sample.form_code).or_insert(sample.slug);
    }
    if slugs.len() != EXPECTED_FORM_COUNT {
        return Err(format!(
            "Blank oracle inputs cover {} forms, not {EXPECTED_FORM_COUNT}",
            slugs.len()
        ));
    }
    Ok(slugs
        .into_iter()
        .map(|(form_code, slug)| OracleSample {
            stem: slug.clone(),
            form_code,
            slug,
            fields: BTreeMap::new(),
        })
        .collect())
}

/// Today's filled print HTML, before and after the static-print transform.
#[derive(Debug, Clone, PartialEq)]
pub struct OracleHtml {
    /// The filled editable document: input values before staticize turns them into spans.
    pub editable: String,
    /// The exact static HTML today's hidden web view receives.
    pub static_html: String,
}

/// Today's filled print HTML, before and after the static-print transform.
pub fn filled_html_parts(sample: &OracleSample) -> Result<OracleHtml, String> {
    let filled = bir_print::frozen_html::filled_document(&sample.slug, &sample.fields)
        .map_err(|error| format!("{} does not fill: {error}", sample.stem))?;
    let prepared = bir_app_api::print_sheet::prepare_html_for(&sample.slug, &filled, true);
    let static_html = bir_app_api::static_html::staticize(&prepared);
    Ok(OracleHtml {
        editable: prepared,
        static_html,
    })
}

/// The exact static HTML today's hidden web view receives for `sample`.
pub fn filled_html(sample: &OracleSample) -> Result<String, String> {
    filled_html_parts(sample).map(|html| html.static_html)
}

/// Today's print HTML for the empty form, before and after the static-print transform.
pub fn blank_html_parts(sample: &OracleSample) -> Result<OracleHtml, String> {
    let empty = BTreeMap::new();
    let filled = bir_print::frozen_html::filled_document(&sample.slug, &empty)
        .map_err(|error| format!("{} does not build blank: {error}", sample.stem))?;
    let prepared = bir_app_api::print_sheet::prepare_html_for(&sample.slug, &filled, true);
    let static_html = bir_app_api::static_html::staticize(&prepared);
    Ok(OracleHtml {
        editable: prepared,
        static_html,
    })
}

/// Capture `html` through the same hidden WKWebView production printing uses.
#[cfg(any(target_os = "macos", target_os = "ios"))]
pub fn capture_pdf(html: &str) -> Result<Vec<u8>, String> {
    crate::print::wkwebview_oracle_pdf(html)
}

/// Capture is Apple-only; other platforms have no WKWebView oracle.
#[cfg(not(any(target_os = "macos", target_os = "ios")))]
pub fn capture_pdf(_html: &str) -> Result<Vec<u8>, String> {
    Err("The WKWebView print oracle runs on macOS or iOS only.".to_owned())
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
    let text = crate::print::pdf_text_for_oracle(path);
    let values = visible_values(values_html);
    let compact_text = compact(&text);
    let missing: Vec<String> = values
        .iter()
        .filter(|value| !compact_text.contains(&compact(value)))
        .cloned()
        .collect();
    if values.is_empty() {
        if require_values {
            return Err("The filled oracle HTML has no visible values to check".to_owned());
        }
    } else if missing.len() == values.len() {
        return Err(
            "PDFKit's text extraction carries none of the visible oracle values".to_owned(),
        );
    }
    let checked = values.len() - missing.len();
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

fn sheet_count(html: &str) -> usize {
    html.matches("<div class=\"sheet").count()
}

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
        } else if value.trim().chars().count() >= 3 {
            values.insert(value);
        }
    }
    for chars in slots.values() {
        let value: String = chars.values().map(String::as_str).collect();
        if value.trim().chars().count() >= 3 {
            values.insert(value);
        }
    }
    values.into_iter().collect()
}

fn attribute(tag: &str, name: &str) -> Option<String> {
    let needle = format!("{name}=\"");
    let start = tag.find(&needle)? + needle.len();
    let end = tag[start..].find('"')? + start;
    Some(tag[start..end].to_owned())
}

fn compact(text: &str) -> String {
    text.chars()
        .filter(|ch| !ch.is_whitespace())
        .flat_map(char::to_uppercase)
        .collect()
}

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
    let bytes = text.as_bytes();
    let mut out = String::with_capacity(text.len());
    let mut at = 0usize;
    while at < bytes.len() {
        if bytes[at] == b'%' {
            if at + 5 < bytes.len()
                && bytes[at + 1] == b'u'
                && let Ok(code) = u32::from_str_radix(&text[at + 2..at + 6], 16)
                && let Some(ch) = char::from_u32(code)
            {
                out.push(ch);
                at += 6;
                continue;
            } else if at + 2 < bytes.len()
                && let Ok(byte) = u8::from_str_radix(&text[at + 1..at + 3], 16)
            {
                out.push(byte as char);
                at += 3;
                continue;
            }
        }
        out.push(bytes[at] as char);
        at += 1;
    }
    out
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
    let year_digits = if quarter.is_some() {
        digits
    } else if digits.len() >= 8 {
        &digits[4..8]
    } else if digits.len() == 6 {
        &digits[2..6]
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
    let month = digits[..2].parse::<u8>().unwrap_or(1).clamp(1, 12);
    (year, month)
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
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn official_samples_cover_every_form_and_fill_static_html() {
        let samples = samples().expect("samples");
        assert_eq!(samples.len(), 80);
        for sample in &samples {
            let html = filled_html(sample).unwrap_or_else(|error| {
                panic!("{} must fill the frozen HTML: {error}", sample.stem)
            });
            assert!(sheet_count(&html) > 0, "{} has no sheets", sample.stem);
            if sample.stem == "2551Q-122025Q1" {
                let documents = filled_html_parts(sample).expect("2551Q fills");
                assert!(
                    !visible_values(&documents.editable).is_empty(),
                    "2551Q editable HTML has no visible values"
                );
            }
        }
    }

    #[test]
    fn blank_samples_cover_every_form_once_and_build_static_html() {
        let samples = blank_samples().expect("blank samples");
        assert_eq!(samples.len(), 44);
        let slugs: BTreeSet<&str> = samples.iter().map(|sample| sample.slug.as_str()).collect();
        assert_eq!(slugs.len(), 44);
        assert!(samples.iter().all(|sample| sample.fields.is_empty()));
        for sample in &samples {
            let html = blank_html_parts(sample).unwrap_or_else(|error| {
                panic!("{} must build the blank frozen HTML: {error}", sample.stem)
            });
            assert!(
                sheet_count(&html.static_html) > 0,
                "{} has no sheets",
                sample.stem
            );
        }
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
    fn input_values_decode_entities() {
        let html = r#"<input name="a" value="A &amp; B&#10;C"><input name="b" value="">"#;
        assert_eq!(visible_values(html), vec!["A & B\nC".to_owned()]);
    }

    #[test]
    fn comb_slots_join_in_slot_order() {
        let html = r#"<input name="amount" data-slot-index="2" value="C"><input name="amount" data-slot-index="0" value="A"><input name="amount" data-slot-index="1" value="B">"#;
        assert_eq!(visible_values(html), vec!["ABC".to_owned()]);
    }
}
