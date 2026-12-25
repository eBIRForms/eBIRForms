//! Shared state and fail-closed validation for HTML print and WebKit PDF oracle output.

#[cfg(test)]
use crate::pdf_output::ENVELOPE_HASH_INFO_KEY;
use crate::pdf_output::{
    apply_pdf_evidence, ensure_reserved_evidence_absent, inherited_page_box, inherited_page_value,
    parse_page_box, render_binding_hash, validate_page_geometry, validate_pdf_structure,
    validate_zero_rotation, GEOMETRY_TOLERANCE_POINTS,
};
pub use crate::pdf_output::{
    validate_pdf_bytes, validate_pdf_file, HtmlOutputError, PdfExpectation, PdfValidationReport,
};
use lopdf::{dictionary, Document, Object, Stream};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

const WKPDF_CSS_PIXELS_PER_POINT: f64 = 96.0 / 72.0;

/// Create a unique, hidden sibling file for a platform PDF backend.
///
/// The backend may overwrite this empty file. Call [`finalize_pdf_export`] only
/// after the platform reports success. Failed callers should use
/// [`discard_pdf_export_temp`].
pub fn create_pdf_export_temp(destination: &Path) -> Result<PathBuf, HtmlOutputError> {
    let parent = destination.parent().ok_or_else(|| {
        HtmlOutputError::InvalidPath(format!("{} has no parent directory", destination.display()))
    })?;
    if !parent.is_dir() {
        return Err(HtmlOutputError::InvalidPath(format!(
            "destination directory does not exist: {}",
            parent.display()
        )));
    }
    let file_name = destination
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or_else(|| {
            HtmlOutputError::InvalidPath(format!(
                "destination has no valid file name: {}",
                destination.display()
            ))
        })?;
    let temporary = tempfile::Builder::new()
        .prefix(&format!(".{file_name}."))
        .suffix(".partial.pdf")
        .tempfile_in(parent)?;
    let (file, path) = temporary
        .keep()
        .map_err(|error| HtmlOutputError::Io(error.error))?;
    drop(file);
    Ok(path)
}

pub fn discard_pdf_export_temp(path: &Path) -> Result<(), HtmlOutputError> {
    match fs::remove_file(path) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(error.into()),
    }
}

/// Test helper for constructing a finalized PDF without exercising a native backend.
#[cfg(test)]
fn stamp_pdf_evidence(path: &Path, expectation: &PdfExpectation) -> Result<(), HtmlOutputError> {
    expectation.validate()?;
    let mut document =
        Document::load(path).map_err(|error| HtmlOutputError::InvalidPdf(error.to_string()))?;
    ensure_reserved_evidence_absent(&document)?;
    validate_pdf_structure(&document, expectation)?;
    let render_binding_hash = render_binding_hash(&document, expectation)?;
    apply_pdf_evidence(&mut document, expectation, &render_binding_hash);
    document
        .save(path)
        .map_err(|error| HtmlOutputError::Io(std::io::Error::other(error.to_string())))?;
    Ok(())
}

/// Normalize one raw macOS `WKWebView.createPDF` page from CSS pixels to PDF points.
///
/// WebKit emits the configured DOM capture rectangle using one PDF point per
/// CSS pixel. The renderer measures paper at 96 CSS pixels per inch, while PDF
/// paper uses 72 points per inch. This function accepts only that exact 4:3
/// source geometry, materializes the expected page boxes, and wraps the
/// decoded vector content in a 0.75 coordinate transform.
///
/// # Errors
///
/// Returns an error for malformed or multi-page PDFs, pre-stamped evidence,
/// arbitrary page geometry, nonzero rotation, external streams, interactive
/// or alternate visual state, empty content, or serialization failure.
pub fn normalize_wkpdf_page_from_css_pixels(
    raw_page: &[u8],
    expectation: &PdfExpectation,
) -> Result<Vec<u8>, HtmlOutputError> {
    expectation.validate()?;
    let mut document = Document::load_mem(raw_page)
        .map_err(|error| HtmlOutputError::InvalidPdf(error.to_string()))?;
    ensure_reserved_evidence_absent(&document)?;
    reject_unsupported_wkpdf_state(&document)?;

    let pages = document.get_pages();
    if pages.len() != 1 {
        return Err(HtmlOutputError::PageCount {
            expected: 1,
            actual: pages.len(),
        });
    }
    let (page_number, page_id) = pages
        .into_iter()
        .next()
        .ok_or_else(|| HtmlOutputError::InvalidPdf("WKPDF capture has no page".to_string()))?;

    let raw_width = expectation.width_points * WKPDF_CSS_PIXELS_PER_POINT;
    let raw_height = expectation.height_points * WKPDF_CSS_PIXELS_PER_POINT;
    let media_box = inherited_page_box(&document, page_id, b"MediaBox", page_number)?;
    validate_wkpdf_capture_geometry(page_number, media_box, raw_width, raw_height)?;
    // Per ISO 32000, an absent CropBox inherits the MediaBox. That is the
    // exact shape emitted by WKWebView.createPDF on current macOS, so validate
    // the effective CropBox rather than requiring a redundant dictionary key.
    let crop_box = match inherited_page_value(&document, page_id, b"CropBox") {
        Some(value) => parse_page_box(&document, value, page_number, "CropBox")?,
        None => media_box,
    };
    validate_page_geometry(
        page_number,
        "CropBox",
        crop_box,
        media_box[2] - media_box[0],
        media_box[3] - media_box[1],
    )?;
    validate_zero_rotation(&document, page_id, page_number)?;

    let content = document
        .get_page_content(page_id)
        .map_err(|error| HtmlOutputError::InvalidPdf(error.to_string()))?;
    if content.iter().all(u8::is_ascii_whitespace) {
        return Err(HtmlOutputError::EmptyPage { page: page_number });
    }
    // WebKit accepts fractional capture rectangles but emits whole-unit PDF pages. The capture
    // rectangle is therefore the next whole CSS pixel; crop its fractional right and bottom edges
    // back to exact A4 before scaling CSS pixels to points. The crop's lower-left translation keeps
    // the current sheet's bottom edge at output y=0 rather than carrying a sliver of the next sheet.
    let crop_x = 0.0;
    let crop_y = (media_box[3] - media_box[1] - raw_height).max(0.0);
    let scale_x = expectation.width_points / raw_width;
    let scale_y = expectation.height_points / raw_height;
    let translate_x = -crop_x * scale_x;
    let translate_y = -crop_y * scale_y;
    let matrix = format!(
        "q\n{} 0 0 {} {} {} cm\n",
        pdf_matrix_number(scale_x),
        pdf_matrix_number(scale_y),
        pdf_matrix_number(translate_x),
        pdf_matrix_number(translate_y)
    );
    let mut normalized_content = Vec::with_capacity(matrix.len() + content.len() + b"\nQ\n".len());
    normalized_content.extend_from_slice(matrix.as_bytes());
    normalized_content.extend_from_slice(&content);
    if !content.ends_with(b"\n") {
        normalized_content.push(b'\n');
    }
    normalized_content.extend_from_slice(b"Q\n");
    let content_id = document.add_object(Stream::new(dictionary! {}, normalized_content));
    let page = document
        .get_dictionary_mut(page_id)
        .map_err(|error| HtmlOutputError::InvalidPdf(error.to_string()))?;
    let normalized_box = vec![
        Object::Integer(0),
        Object::Integer(0),
        pdf_number(expectation.width_points),
        pdf_number(expectation.height_points),
    ];
    page.set("MediaBox", normalized_box.clone());
    page.set("CropBox", normalized_box);
    page.set("Rotate", 0);
    page.set("Contents", content_id);

    let mut normalized = Vec::new();
    document
        .save_to(&mut normalized)
        .map_err(|error| HtmlOutputError::Io(std::io::Error::other(error.to_string())))?;
    let normalized_document = Document::load_mem(&normalized)
        .map_err(|error| HtmlOutputError::InvalidPdf(error.to_string()))?;
    let mut page_expectation = expectation.clone();
    page_expectation.expected_page_count = 1;
    validate_pdf_structure(&normalized_document, &page_expectation)?;
    Ok(normalized)
}

/// Merge platform captures that each contain exactly one page.
///
/// WKWebView is intentionally captured one validated DOM rectangle at a time;
/// this keeps CSS page geometry from becoming one tall PDF page. Inherited
/// page attributes are materialized before the source page tree is discarded.
pub fn merge_single_page_pdfs(page_pdfs: &[Vec<u8>]) -> Result<Vec<u8>, HtmlOutputError> {
    if page_pdfs.is_empty() {
        return Err(HtmlOutputError::InvalidPdf(
            "cannot merge an empty page list".to_string(),
        ));
    }

    let mut merged = Document::with_version("1.7");
    let pages_root_id = merged.new_object_id();
    let catalog_id = merged.new_object_id();
    let mut next_object_id = catalog_id.0.saturating_add(1);
    let mut merged_pages = BTreeMap::new();

    for (index, page_bytes) in page_pdfs.iter().enumerate() {
        let mut source = Document::load_mem(page_bytes).map_err(|error| {
            HtmlOutputError::InvalidPdf(format!("captured page {}: {error}", index + 1))
        })?;
        if source.get_pages().len() != 1 {
            return Err(HtmlOutputError::InvalidPdf(format!(
                "captured page {} must contain exactly one PDF page",
                index + 1
            )));
        }

        source.renumber_objects_with(next_object_id);
        next_object_id = source.max_id.saturating_add(1);
        let (_, page_id) =
            source.get_pages().into_iter().next().ok_or_else(|| {
                HtmlOutputError::InvalidPdf("captured page disappeared".to_string())
            })?;
        let mut page = source
            .get_dictionary(page_id)
            .map_err(|error| HtmlOutputError::InvalidPdf(error.to_string()))?
            .clone();

        for key in [b"MediaBox".as_slice(), b"CropBox", b"Resources", b"Rotate"] {
            if !page.has(key) {
                if let Some(value) = inherited_page_value(&source, page_id, key) {
                    page.set(key, value.clone());
                }
            }
        }
        page.set("Parent", pages_root_id);
        merged_pages.insert(page_id, Object::Dictionary(page));

        for (object_id, object) in source.objects {
            if object_id == page_id {
                continue;
            }
            match object.type_name().unwrap_or("") {
                "Catalog" | "Pages" | "Page" | "Outlines" | "Outline" => {}
                _ => {
                    merged.objects.insert(object_id, object);
                }
            }
        }
    }

    let page_ids = merged_pages.keys().copied().collect::<Vec<_>>();
    merged.objects.extend(merged_pages);
    merged.objects.insert(
        pages_root_id,
        Object::Dictionary(dictionary! {
            "Type" => "Pages",
            "Kids" => page_ids.iter().copied().map(Object::Reference).collect::<Vec<_>>(),
            "Count" => page_ids.len() as i64,
        }),
    );
    merged.objects.insert(
        catalog_id,
        Object::Dictionary(dictionary! {
            "Type" => "Catalog",
            "Pages" => pages_root_id,
        }),
    );
    merged.trailer.set("Root", catalog_id);
    merged.max_id = merged
        .objects
        .keys()
        .map(|(object_id, _)| *object_id)
        .max()
        .unwrap_or_default();
    merged.renumber_objects();

    let mut bytes = Vec::new();
    merged
        .save_to(&mut bytes)
        .map_err(|error| HtmlOutputError::Io(std::io::Error::other(error.to_string())))?;
    Ok(bytes)
}

/// Stamp, validate, flush, and atomically replace the chosen destination.
///
/// Any failure removes the sibling temporary file and leaves a pre-existing
/// destination untouched.
pub fn finalize_pdf_export(
    temp_path: &Path,
    destination: &Path,
    expectation: &PdfExpectation,
) -> Result<PdfValidationReport, HtmlOutputError> {
    if temp_path == destination {
        return Err(HtmlOutputError::InvalidPath(
            "temporary and destination paths must differ".to_string(),
        ));
    }

    let result = (|| {
        expectation.validate()?;
        validate_export_paths(temp_path, destination)?;

        // Validate the untouched platform output before adding evidence. Keeping
        // the validated document in memory avoids a path-based TOCTOU between
        // validation and stamping.
        let mut document = Document::load(temp_path)
            .map_err(|error| HtmlOutputError::InvalidPdf(error.to_string()))?;
        ensure_reserved_evidence_absent(&document)?;
        let raw_report = validate_pdf_structure(&document, expectation)?;
        let render_binding_hash = render_binding_hash(&document, expectation)?;
        apply_pdf_evidence(&mut document, expectation, &render_binding_hash);
        document
            .save(temp_path)
            .map_err(|error| HtmlOutputError::Io(std::io::Error::other(error.to_string())))?;

        // Reload the exact bytes that will be renamed. This proves the evidence
        // is still bound to the validated page/render graph after serialization.
        let report = validate_pdf_file(temp_path, expectation)?;
        debug_assert_eq!(report, raw_report);
        // Write access is required, not incidental: `sync_all` is
        // `FlushFileBuffers` on Windows, which needs GENERIC_WRITE and fails
        // with ERROR_ACCESS_DENIED on a read-only handle. On Unix `fsync`
        // would accept a read-only descriptor, which is why this only ever
        // failed on Windows - including for real exports, not just tests.
        fs::OpenOptions::new()
            .read(true)
            .write(true)
            .open(temp_path)?
            .sync_all()?;
        atomic_replace(temp_path, destination)?;
        Ok(report)
    })();

    if result.is_err() {
        let _ = discard_pdf_export_temp(temp_path);
    }
    result
}

fn reject_unsupported_wkpdf_state(document: &Document) -> Result<(), HtmlOutputError> {
    let catalog = document
        .catalog()
        .map_err(|error| HtmlOutputError::InvalidPdf(format!("WKPDF catalog: {error}")))?;
    for (key, description) in [
        (b"AcroForm".as_slice(), "catalog AcroForm state"),
        (b"OCProperties".as_slice(), "catalog optional-content state"),
        (b"OutputIntents".as_slice(), "catalog output-intent state"),
        (b"OpenAction".as_slice(), "catalog open action"),
        (b"AA".as_slice(), "catalog additional actions"),
        (
            b"ViewerPreferences".as_slice(),
            "catalog viewer/print preferences",
        ),
    ] {
        if catalog.has(key) {
            return Err(HtmlOutputError::InvalidPdf(format!(
                "WKPDF capture contains unsupported {description}"
            )));
        }
    }
    for (page_number, page_id) in document.get_pages() {
        for (key, description) in [
            (b"Annots".as_slice(), "annotations"),
            (b"AA".as_slice(), "page additional actions"),
            (b"UserUnit".as_slice(), "custom user units"),
            (b"BleedBox".as_slice(), "BleedBox"),
            (b"TrimBox".as_slice(), "TrimBox"),
            (b"ArtBox".as_slice(), "ArtBox"),
            (b"PresSteps".as_slice(), "presentation steps"),
            (b"Trans".as_slice(), "page transitions"),
            (b"Dur".as_slice(), "page duration"),
        ] {
            if inherited_page_value(document, page_id, key).is_some() {
                return Err(HtmlOutputError::InvalidPdf(format!(
                    "WKPDF page {page_number} contains unsupported {description}"
                )));
            }
        }
    }
    if document
        .objects
        .values()
        .chain(document.trailer.iter().map(|(_, value)| value))
        .any(contains_external_stream)
    {
        return Err(HtmlOutputError::InvalidPdf(
            "WKPDF capture contains an unsupported stream backed by external file data".to_string(),
        ));
    }
    Ok(())
}

fn contains_external_stream(root: &Object) -> bool {
    let mut pending = vec![root];
    while let Some(object) = pending.pop() {
        match object {
            Object::Array(values) => pending.extend(values),
            Object::Dictionary(dictionary) => {
                pending.extend(dictionary.iter().map(|(_, value)| value));
            }
            Object::Stream(stream) => {
                if stream.dict.has(b"F")
                    || stream.dict.has(b"FFilter")
                    || stream.dict.has(b"FDecodeParms")
                {
                    return true;
                }
                pending.extend(stream.dict.iter().map(|(_, value)| value));
            }
            Object::Null
            | Object::Boolean(_)
            | Object::Integer(_)
            | Object::Real(_)
            | Object::Name(_)
            | Object::String(_, _)
            | Object::Reference(_) => {}
        }
    }
    false
}

fn validate_export_paths(temp_path: &Path, destination: &Path) -> Result<(), HtmlOutputError> {
    let temp_parent = temp_path.parent().ok_or_else(|| {
        HtmlOutputError::InvalidPath(format!(
            "temporary PDF has no parent directory: {}",
            temp_path.display()
        ))
    })?;
    let destination_parent = destination.parent().ok_or_else(|| {
        HtmlOutputError::InvalidPath(format!(
            "destination PDF has no parent directory: {}",
            destination.display()
        ))
    })?;
    let temp_parent = fs::canonicalize(temp_parent)?;
    let destination_parent = fs::canonicalize(destination_parent)?;
    if temp_parent != destination_parent {
        return Err(HtmlOutputError::InvalidPath(format!(
            "temporary PDF must be a sibling of the destination: {}",
            temp_path.display()
        )));
    }

    let temp_metadata = fs::symlink_metadata(temp_path)?;
    if !temp_metadata.file_type().is_file() {
        return Err(HtmlOutputError::InvalidPath(format!(
            "temporary PDF must be a regular file: {}",
            temp_path.display()
        )));
    }

    if destination.exists() {
        let canonical_temp = fs::canonicalize(temp_path)?;
        let canonical_destination = fs::canonicalize(destination)?;
        if canonical_temp == canonical_destination {
            return Err(HtmlOutputError::InvalidPath(
                "temporary PDF aliases the destination".to_string(),
            ));
        }
        reject_same_file(
            temp_path,
            destination,
            &temp_metadata,
            &fs::metadata(destination)?,
        )?;
    }
    Ok(())
}

#[cfg(unix)]
fn reject_same_file(
    _temp_path: &Path,
    _destination: &Path,
    temp_metadata: &fs::Metadata,
    destination_metadata: &fs::Metadata,
) -> Result<(), HtmlOutputError> {
    use std::os::unix::fs::MetadataExt;
    if temp_metadata.dev() == destination_metadata.dev()
        && temp_metadata.ino() == destination_metadata.ino()
    {
        return Err(HtmlOutputError::InvalidPath(
            "temporary PDF aliases the destination".to_string(),
        ));
    }
    Ok(())
}

#[cfg(windows)]
fn reject_same_file(
    temp_path: &Path,
    destination: &Path,
    _temp_metadata: &fs::Metadata,
    _destination_metadata: &fs::Metadata,
) -> Result<(), HtmlOutputError> {
    use std::os::windows::io::AsRawHandle;
    use windows_sys::Win32::Storage::FileSystem::{
        GetFileInformationByHandle, BY_HANDLE_FILE_INFORMATION,
    };

    fn identity(path: &Path) -> Result<(u32, u64), HtmlOutputError> {
        let file = fs::File::open(path)?;
        let mut information = BY_HANDLE_FILE_INFORMATION::default();
        // SAFETY: `file` owns a valid handle for this synchronous query and
        // `information` is a live, correctly-sized output buffer.
        let succeeded =
            unsafe { GetFileInformationByHandle(file.as_raw_handle().cast(), &mut information) };
        if succeeded == 0 {
            return Err(std::io::Error::last_os_error().into());
        }
        let file_index =
            (u64::from(information.nFileIndexHigh) << 32) | u64::from(information.nFileIndexLow);
        Ok((information.dwVolumeSerialNumber, file_index))
    }

    if identity(temp_path)? == identity(destination)? {
        return Err(HtmlOutputError::InvalidPath(
            "temporary PDF aliases the destination".to_string(),
        ));
    }
    Ok(())
}

#[cfg(not(any(unix, windows)))]
fn reject_same_file(
    _temp_path: &Path,
    _destination: &Path,
    _temp_metadata: &fs::Metadata,
    _destination_metadata: &fs::Metadata,
) -> Result<(), HtmlOutputError> {
    // Fail closed on platforms where std does not expose a stable file identity.
    // Creating a new destination still works; replacing an existing destination
    // requires proving the temporary file is not a hard-link alias.
    Err(HtmlOutputError::InvalidPath(
        "stable file identity is unavailable for PDF replacement on this platform".to_string(),
    ))
}

fn validate_wkpdf_capture_geometry(
    page: u32,
    actual: [f64; 4],
    expected_width: f64,
    expected_height: f64,
) -> Result<(), HtmlOutputError> {
    if actual[0].abs() > GEOMETRY_TOLERANCE_POINTS || actual[1].abs() > GEOMETRY_TOLERANCE_POINTS {
        return Err(HtmlOutputError::PageGeometry {
            page,
            box_name: "MediaBox",
            expected_width,
            expected_height,
            actual,
        });
    }
    let close = |actual: f64, expected: f64| (actual - expected).abs() <= GEOMETRY_TOLERANCE_POINTS;
    let width = actual[2] - actual[0];
    let height = actual[3] - actual[1];
    // createPDF rounds a fractional rectangle out to whole PDF units. Accept either exact fractional
    // geometry (future WebKit) or the next whole-unit rectangle this capture intentionally requests;
    // never accept the smaller floored rectangle, which clips the sheet.
    let width_matches = close(width, expected_width) || close(width, expected_width.ceil());
    let height_matches = close(height, expected_height) || close(height, expected_height.ceil());
    if !width_matches || !height_matches {
        return Err(HtmlOutputError::PageGeometry {
            page,
            box_name: "MediaBox",
            expected_width,
            expected_height,
            actual,
        });
    }
    Ok(())
}

fn pdf_matrix_number(value: f64) -> String {
    let mut text = format!("{value:.12}");
    while text.contains('.') && text.ends_with('0') {
        text.pop();
    }
    if text.ends_with('.') {
        text.pop();
    }
    if text == "-0" {
        "0".to_owned()
    } else {
        text
    }
}

fn pdf_number(value: f64) -> Object {
    if value.fract().abs() <= f64::EPSILON && value <= i64::MAX as f64 {
        Object::Integer(value as i64)
    } else {
        Object::Real(value as f32)
    }
}

#[cfg(not(windows))]
fn atomic_replace(temp_path: &Path, destination: &Path) -> Result<(), HtmlOutputError> {
    fs::rename(temp_path, destination)?;
    Ok(())
}

#[cfg(windows)]
fn atomic_replace(temp_path: &Path, destination: &Path) -> Result<(), HtmlOutputError> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Storage::FileSystem::{
        MoveFileExW, MOVEFILE_REPLACE_EXISTING, MOVEFILE_WRITE_THROUGH,
    };

    let source: Vec<u16> = temp_path
        .as_os_str()
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    let target: Vec<u16> = destination
        .as_os_str()
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    // SAFETY: both arguments are owned, NUL-terminated UTF-16 buffers that
    // remain alive for the duration of this synchronous Win32 call.
    let moved = unsafe {
        MoveFileExW(
            source.as_ptr(),
            target.as_ptr(),
            MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH,
        )
    };
    if moved == 0 {
        return Err(std::io::Error::last_os_error().into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use lopdf::{dictionary, Stream};

    fn expectation(page_count: usize) -> PdfExpectation {
        PdfExpectation {
            form_code: "2551Q".to_string(),
            revision: "2018".to_string(),
            envelope_hash: "a".repeat(64),
            expected_page_count: page_count,
            width_points: 612.0,
            height_points: 936.0,
        }
    }

    fn write_pdf(path: &Path, page_count: usize, width: i64, height: i64, content: &[u8]) {
        let mut document = Document::with_version("1.7");
        let pages_id = document.new_object_id();
        let mut page_ids = Vec::new();
        for _ in 0..page_count {
            let content_id = document.add_object(Stream::new(dictionary! {}, content.to_vec()));
            let page_id = document.add_object(dictionary! {
                "Type" => "Page",
                "Parent" => pages_id,
                "MediaBox" => vec![0.into(), 0.into(), width.into(), height.into()],
                "CropBox" => vec![0.into(), 0.into(), width.into(), height.into()],
                "Resources" => dictionary! {},
                "Contents" => content_id,
            });
            page_ids.push(page_id);
        }
        document.objects.insert(
            pages_id,
            Object::Dictionary(dictionary! {
                "Type" => "Pages",
                "Kids" => page_ids.iter().copied().map(Object::Reference).collect::<Vec<_>>(),
                "Count" => page_count as i64,
            }),
        );
        let catalog_id = document.add_object(dictionary! {
            "Type" => "Catalog",
            "Pages" => pages_id,
        });
        document.trailer.set("Root", catalog_id);
        document.save(path).expect("test PDF should save");
    }

    fn pdf_bytes(page_count: usize, width: i64, height: i64, content: &[u8]) -> Vec<u8> {
        let directory = tempfile::tempdir().expect("test PDF directory");
        let path = directory.path().join("page.pdf");
        write_pdf(&path, page_count, width, height, content);
        fs::read(path).expect("test PDF bytes")
    }

    #[test]
    fn normalizes_exact_wkpdf_css_pixel_page_to_expected_points() {
        let expectation = expectation(2);
        let raw = pdf_bytes(1, 816, 1248, b"0 0 m 100 100 l S");
        let normalized = normalize_wkpdf_page_from_css_pixels(&raw, &expectation)
            .expect("exact WKPDF CSS-pixel capture should normalize");
        let document = Document::load_mem(&normalized).expect("normalized PDF");
        let (page_number, page_id) = document
            .get_pages()
            .into_iter()
            .next()
            .expect("normalized page");
        let media_box = inherited_page_box(&document, page_id, b"MediaBox", page_number)
            .expect("normalized MediaBox");
        let crop_box = parse_page_box(
            &document,
            inherited_page_value(&document, page_id, b"CropBox").expect("normalized CropBox"),
            page_number,
            "CropBox",
        )
        .expect("parse normalized CropBox");
        let content = document
            .get_page_content(page_id)
            .expect("normalized vector content");

        assert_eq!(
            (media_box, crop_box, content),
            (
                [0.0, 0.0, 612.0, 936.0],
                [0.0, 0.0, 612.0, 936.0],
                b"q\n0.75 0 0 0.75 0 0 cm\n0 0 m 100 100 l S\nQ\n".to_vec(),
            )
        );
    }

    #[test]
    fn normalizes_whole_pixel_overshoot_back_to_exact_a4() {
        let mut expectation = expectation(1);
        expectation.width_points = 595.28;
        expectation.height_points = 841.89;
        let raw = pdf_bytes(1, 794, 1123, b"0 0 m 100 100 l S");
        let normalized = normalize_wkpdf_page_from_css_pixels(&raw, &expectation)
            .expect("whole-pixel capture overshoot should normalize to exact A4");
        let document = Document::load_mem(&normalized).expect("normalized PDF");
        let (page_number, page_id) = document
            .get_pages()
            .into_iter()
            .next()
            .expect("normalized page");
        let media_box = inherited_page_box(&document, page_id, b"MediaBox", page_number)
            .expect("normalized MediaBox");
        assert!((media_box[2] - 595.28).abs() < 0.01);
        assert!((media_box[3] - 841.89).abs() < 0.01);
        let content = document
            .get_page_content(page_id)
            .expect("normalized vector content");
        let content = String::from_utf8(content).expect("normalization matrix is ASCII");
        assert!(
            content.starts_with("q\n0.75 0 0 0.75 0 -0.36 cm"),
            "overshoot crop translation is missing: {content:?}"
        );
    }

    #[test]
    fn rejects_floored_fractional_a4_capture_that_would_clip() {
        let mut expectation = expectation(1);
        expectation.width_points = 595.28;
        expectation.height_points = 841.89;
        let error = normalize_wkpdf_page_from_css_pixels(
            &pdf_bytes(1, 793, 1122, b"0 0 m 100 100 l S"),
            &expectation,
        )
        .expect_err("the smaller floored capture clips exact A4 and must fail closed");
        assert!(matches!(error, HtmlOutputError::PageGeometry { .. }));
    }

    #[test]
    fn rejects_already_normalized_wkpdf_page() {
        let error = normalize_wkpdf_page_from_css_pixels(
            &pdf_bytes(1, 612, 936, b"0 0 m 100 100 l S"),
            &expectation(1),
        )
        .expect_err("already-normalized input must not be scaled twice");
        assert!(matches!(error, HtmlOutputError::PageGeometry { .. }));
    }

    #[test]
    fn rejects_wkpdf_page_with_arbitrary_geometry() {
        let error = normalize_wkpdf_page_from_css_pixels(
            &pdf_bytes(1, 800, 1200, b"0 0 m 100 100 l S"),
            &expectation(1),
        )
        .expect_err("arbitrary WKPDF geometry must fail closed");
        assert!(matches!(error, HtmlOutputError::PageGeometry { .. }));
    }

    #[test]
    fn rejects_rotated_wkpdf_page_before_normalization() {
        let raw = pdf_bytes(1, 816, 1248, b"0 0 m 100 100 l S");
        let mut document = Document::load_mem(&raw).expect("raw WKPDF test page");
        let page_id = *document
            .get_pages()
            .values()
            .next()
            .expect("raw WKPDF test page ID");
        document
            .get_dictionary_mut(page_id)
            .expect("raw WKPDF page dictionary")
            .set("Rotate", 90);
        let mut rotated = Vec::new();
        document.save_to(&mut rotated).expect("rotated WKPDF bytes");

        let error = normalize_wkpdf_page_from_css_pixels(&rotated, &expectation(1))
            .expect_err("rotated WKPDF capture must fail closed");
        assert!(matches!(
            error,
            HtmlOutputError::UnexpectedRotation { rotation, .. } if rotation == 90.0
        ));
    }

    #[test]
    fn rejects_wkpdf_catalog_visual_state_before_normalization() {
        let raw = pdf_bytes(1, 816, 1248, b"0 0 m 100 100 l S");
        let mut document = Document::load_mem(&raw).expect("raw WKPDF test page");
        document
            .catalog_mut()
            .expect("raw WKPDF catalog")
            .set("AcroForm", dictionary! {});
        let mut interactive = Vec::new();
        document
            .save_to(&mut interactive)
            .expect("interactive WKPDF bytes");

        let error = normalize_wkpdf_page_from_css_pixels(&interactive, &expectation(1))
            .expect_err("interactive WKPDF capture must fail closed");
        assert!(error.to_string().contains("unsupported catalog AcroForm"));
    }

    fn replace_first_page_content(path: &Path, content: &[u8]) {
        let mut document = Document::load(path).expect("test PDF should load");
        let page_id = document
            .get_pages()
            .into_values()
            .next()
            .expect("test PDF should contain a page");
        let content_id = document
            .get_dictionary(page_id)
            .expect("page dictionary should exist")
            .get(b"Contents")
            .expect("page content should exist")
            .as_reference()
            .expect("test page content should be indirect");
        let stream = document
            .get_object_mut(content_id)
            .expect("content object should exist")
            .as_stream_mut()
            .expect("content should be a stream");
        stream.set_plain_content(content.to_vec());
        document.save(path).expect("mutated PDF should save");
    }

    fn replace_first_page_geometry(path: &Path, width: i64, height: i64) {
        let mut document = Document::load(path).expect("test PDF should load");
        let page_id = document
            .get_pages()
            .into_values()
            .next()
            .expect("test PDF should contain a page");
        let page = document
            .get_dictionary_mut(page_id)
            .expect("page dictionary should exist");
        let page_box = vec![0.into(), 0.into(), width.into(), height.into()];
        page.set("MediaBox", page_box.clone());
        page.set("CropBox", page_box);
        document.save(path).expect("mutated PDF should save");
    }

    fn replace_info_string(path: &Path, key: &[u8], value: &[u8]) {
        let mut document = Document::load(path).expect("test PDF should load");
        let info_id = document
            .trailer
            .get(b"Info")
            .expect("test PDF should have an Info dictionary")
            .as_reference()
            .expect("Info dictionary should be indirect");
        document
            .get_dictionary_mut(info_id)
            .expect("Info dictionary should exist")
            .set(key, Object::string_literal(value));
        document.save(path).expect("mutated PDF should save");
    }

    fn stamped_pdf(page_count: usize) -> (tempfile::TempDir, PathBuf, PdfExpectation) {
        let directory = tempfile::tempdir().expect("temporary directory should be created");
        let path = directory.path().join("form.pdf");
        let expectation = expectation(page_count);
        write_pdf(&path, page_count, 612, 936, b"q 1 0 0 1 0 0 cm Q");
        stamp_pdf_evidence(&path, &expectation).expect("evidence should be stamped");
        (directory, path, expectation)
    }

    #[test]
    fn validates_expected_page_geometry_and_evidence() {
        let (_directory, path, expectation) = stamped_pdf(2);
        let report = validate_pdf_file(&path, &expectation).expect("PDF should validate");
        assert_eq!(report.page_count, 2);
        assert_eq!(report.width_points, 612.0);
        assert_eq!(report.height_points, 936.0);
    }

    #[test]
    fn rejects_incorrect_page_count() {
        let (_directory, path, mut expectation) = stamped_pdf(1);
        expectation.expected_page_count = 2;
        assert!(matches!(
            validate_pdf_file(&path, &expectation),
            Err(HtmlOutputError::PageCount {
                expected: 2,
                actual: 1
            })
        ));
    }

    #[test]
    fn rejects_incorrect_page_geometry() {
        let (_directory, path, expectation) = stamped_pdf(1);
        replace_first_page_geometry(&path, 612, 935);
        assert!(matches!(
            validate_pdf_file(&path, &expectation),
            Err(HtmlOutputError::PageGeometry { .. })
        ));
    }

    #[test]
    fn rejects_empty_page_content() {
        let (_directory, path, expectation) = stamped_pdf(1);
        replace_first_page_content(&path, b" \n\t");
        assert!(matches!(
            validate_pdf_file(&path, &expectation),
            Err(HtmlOutputError::EmptyPage { page: 1 })
        ));
    }

    #[test]
    fn rejects_mismatched_envelope_evidence() {
        let (_directory, path, mut expectation) = stamped_pdf(1);
        expectation.envelope_hash = "b".repeat(64);
        assert!(matches!(
            validate_pdf_file(&path, &expectation),
            Err(HtmlOutputError::EvidenceMismatch {
                field: "envelope hash",
                ..
            })
        ));
    }

    #[test]
    fn render_binding_cryptographically_includes_envelope_identity() {
        let (_directory, path, mut different_expectation) = stamped_pdf(1);
        different_expectation.envelope_hash = "b".repeat(64);
        replace_info_string(
            &path,
            ENVELOPE_HASH_INFO_KEY,
            different_expectation.envelope_hash.as_bytes(),
        );

        assert!(matches!(
            validate_pdf_file(&path, &different_expectation),
            Err(HtmlOutputError::EvidenceMismatch {
                field: "render binding hash",
                ..
            })
        ));
    }

    #[test]
    fn failed_export_preserves_existing_destination() {
        let directory = tempfile::tempdir().expect("temporary directory should be created");
        let destination = directory.path().join("selected.pdf");
        fs::write(&destination, b"existing destination").expect("destination should be written");
        let temp_path = create_pdf_export_temp(&destination).expect("temporary path should exist");
        fs::write(&temp_path, b"not a PDF").expect("invalid PDF should be written");

        assert!(finalize_pdf_export(&temp_path, &destination, &expectation(1)).is_err());
        assert_eq!(
            fs::read(&destination).expect("destination should remain readable"),
            b"existing destination"
        );
        assert!(!temp_path.exists());
    }

    #[test]
    fn raw_pdf_is_validated_before_evidence_is_added() {
        let directory = tempfile::tempdir().expect("temporary directory should be created");
        let destination = directory.path().join("selected.pdf");
        fs::write(&destination, b"existing destination").expect("destination should be written");
        let temp_path = create_pdf_export_temp(&destination).expect("temporary path should exist");
        write_pdf(&temp_path, 1, 612, 936, b"q Q");

        assert!(matches!(
            finalize_pdf_export(&temp_path, &destination, &expectation(2)),
            Err(HtmlOutputError::PageCount {
                expected: 2,
                actual: 1
            })
        ));
        assert_eq!(
            fs::read(&destination).expect("destination should remain readable"),
            b"existing destination"
        );
        assert!(!temp_path.exists());
    }

    #[test]
    fn pre_stamped_platform_pdf_is_rejected_without_rewriting_destination() {
        let directory = tempfile::tempdir().expect("temporary directory should be created");
        let destination = directory.path().join("selected.pdf");
        fs::write(&destination, b"existing destination").expect("destination should be written");
        let temp_path = create_pdf_export_temp(&destination).expect("temporary path should exist");
        write_pdf(&temp_path, 1, 612, 936, b"q Q");
        stamp_pdf_evidence(&temp_path, &expectation(1)).expect("test evidence should be stamped");

        assert!(matches!(
            finalize_pdf_export(&temp_path, &destination, &expectation(1)),
            Err(HtmlOutputError::PreexistingEvidence { .. })
        ));
        assert_eq!(
            fs::read(&destination).expect("destination should remain readable"),
            b"existing destination"
        );
        assert!(!temp_path.exists());
    }

    #[test]
    fn non_sibling_temp_is_rejected_without_rewriting_destination() {
        let destination_directory =
            tempfile::tempdir().expect("destination directory should be created");
        let temp_directory = tempfile::tempdir().expect("temp directory should be created");
        let destination = destination_directory.path().join("selected.pdf");
        let temp_path = temp_directory.path().join("backend.pdf");
        fs::write(&destination, b"existing destination").expect("destination should be written");
        write_pdf(&temp_path, 1, 612, 936, b"q Q");

        assert!(matches!(
            finalize_pdf_export(&temp_path, &destination, &expectation(1)),
            Err(HtmlOutputError::InvalidPath(_))
        ));
        assert_eq!(
            fs::read(&destination).expect("destination should remain readable"),
            b"existing destination"
        );
        assert!(!temp_path.exists());
    }

    #[test]
    fn hard_linked_temp_is_rejected_without_rewriting_destination() {
        let directory = tempfile::tempdir().expect("temporary directory should be created");
        let destination = directory.path().join("selected.pdf");
        let temp_path = directory.path().join("backend.pdf");
        write_pdf(&destination, 1, 612, 936, b"q Q");
        let original_destination =
            fs::read(&destination).expect("destination snapshot should be readable");
        fs::hard_link(&destination, &temp_path).expect("hard link should be created");

        assert!(matches!(
            finalize_pdf_export(&temp_path, &destination, &expectation(1)),
            Err(HtmlOutputError::InvalidPath(_))
        ));
        assert_eq!(
            fs::read(&destination).expect("destination should remain readable"),
            original_destination
        );
        assert!(!temp_path.exists());
    }

    #[test]
    fn valid_export_atomically_replaces_destination() {
        let directory = tempfile::tempdir().expect("temporary directory should be created");
        let destination = directory.path().join("selected.pdf");
        fs::write(&destination, b"old").expect("destination should be written");
        let temp_path = create_pdf_export_temp(&destination).expect("temporary path should exist");
        write_pdf(&temp_path, 1, 612, 936, b"q Q");

        let report = finalize_pdf_export(&temp_path, &destination, &expectation(1))
            .expect("valid export should replace destination");
        assert_eq!(report.page_count, 1);
        assert!(!temp_path.exists());
        validate_pdf_file(&destination, &expectation(1))
            .expect("final destination should remain valid");
    }

    #[test]
    fn finalized_evidence_detects_render_content_tampering() {
        let directory = tempfile::tempdir().expect("temporary directory should be created");
        let destination = directory.path().join("selected.pdf");
        let temp_path = create_pdf_export_temp(&destination).expect("temporary path should exist");
        write_pdf(&temp_path, 1, 612, 936, b"q 1 0 0 1 0 0 cm Q");
        finalize_pdf_export(&temp_path, &destination, &expectation(1))
            .expect("valid export should finalize");

        replace_first_page_content(&destination, b"q 1 0 0 1 4 4 cm Q");
        assert!(matches!(
            validate_pdf_file(&destination, &expectation(1)),
            Err(HtmlOutputError::EvidenceMismatch {
                field: "render binding hash",
                ..
            })
        ));
    }

    #[test]
    fn merges_one_capture_per_page_in_renderer_order() {
        let directory = tempfile::tempdir().expect("temporary directory should be created");
        let first = directory.path().join("first.pdf");
        let second = directory.path().join("second.pdf");
        write_pdf(&first, 1, 612, 936, b"q 1 0 0 1 1 1 cm Q");
        write_pdf(&second, 1, 612, 936, b"q 1 0 0 1 2 2 cm Q");
        let bytes = merge_single_page_pdfs(&[
            fs::read(first).expect("first capture should be readable"),
            fs::read(second).expect("second capture should be readable"),
        ])
        .expect("captures should merge");
        let merged = Document::load_mem(&bytes).expect("merged PDF should load");
        assert_eq!(merged.get_pages().len(), 2);
    }

    #[test]
    fn merges_normalized_wkpdf_pages_without_catalog_id_collision() {
        let expectation = expectation(2);
        let first = normalize_wkpdf_page_from_css_pixels(
            &pdf_bytes(1, 816, 1248, b"q 1 0 0 1 1 1 cm Q"),
            &expectation,
        )
        .expect("normalize first WKPDF page");
        let second = normalize_wkpdf_page_from_css_pixels(
            &pdf_bytes(1, 816, 1248, b"q 1 0 0 1 2 2 cm Q"),
            &expectation,
        )
        .expect("normalize second WKPDF page");

        let bytes =
            merge_single_page_pdfs(&[first, second]).expect("normalized pages should merge");
        let merged = Document::load_mem(&bytes).expect("merged PDF should load");
        assert_eq!(merged.get_pages().len(), 2);
    }
}
