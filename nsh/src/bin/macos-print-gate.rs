//! macOS native print-gate generator: committed sheets -> fill -> layout -> native PDF ->
//! production macOS PDFKit `NSPrintSaveJob` (with `WK_ORACLE_MEDIA_BOX_X_PT` / `Y_PT`).
//! The Python half renders both the native PDFs and the PDFKit-printed PDFs through pinned
//! pdfium at 600 dpi -> 150 dpi and compares them via `scripts/windows_gate/compare_gate.py`.

use std::collections::{BTreeMap, BTreeSet};
use std::error::Error;
use std::fs;
use std::path::Path;
#[cfg(all(target_os = "macos", debug_assertions))]
use std::path::PathBuf;

use bir_sheet::{embedded_sheet, embedded_slugs, fill_sheet, layout};
use lopdf::{Document, Object};
use serde::Serialize;
use sha2::{Digest, Sha256};

const DPI: f64 = 600.0;
const NORMALIZE: u32 = 4;
const MEDIA_BOX_TOLERANCE_PT: f64 = 1.0;

#[derive(Serialize)]
struct PageReport {
    stem: String,
    page: usize,
    file: String,
    width_pt: f64,
    height_pt: f64,
}

#[derive(Serialize)]
struct SampleReport {
    stem: String,
    slug: String,
    kind: String,
    input_file: Option<String>,
    pages: usize,
    pdf_file: Option<String>,
    pdf_sha256: Option<String>,
    pdf_repeat_sha256: Option<String>,
    pdf_bytes_equal: bool,
    pdfkit_file: Option<String>,
    pdfkit_sha256: Option<String>,
    error: Option<String>,
}

fn sha256_hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

fn pdf_number(object: &Object) -> Option<f64> {
    match object {
        Object::Integer(v) => Some(*v as f64),
        Object::Real(v) => Some(f64::from(*v)),
        _ => None,
    }
}

fn media_box_size_pt(doc: &Document, page_id: lopdf::ObjectId) -> Result<(f64, f64), String> {
    let mut current = Some(page_id);
    while let Some(id) = current {
        let dict = doc
            .get_dictionary(id)
            .map_err(|error| format!("PDF page dictionary {id:?}: {error}"))?;
        if let Ok(media_box) = dict.get(b"MediaBox") {
            let resolved = match media_box {
                Object::Reference(reference) => doc
                    .get_object(*reference)
                    .map_err(|error| format!("MediaBox reference: {error}"))?,
                other => other,
            };
            let array = resolved
                .as_array()
                .map_err(|_| "MediaBox is not an array".to_owned())?;
            if array.len() != 4 {
                return Err(format!("MediaBox has {} entries, expected 4", array.len()));
            }
            let x0 = pdf_number(&array[0]).ok_or("MediaBox x0 is not numeric")?;
            let y0 = pdf_number(&array[1]).ok_or("MediaBox y0 is not numeric")?;
            let x1 = pdf_number(&array[2]).ok_or("MediaBox x1 is not numeric")?;
            let y1 = pdf_number(&array[3]).ok_or("MediaBox y1 is not numeric")?;
            return Ok(((x1 - x0).abs(), (y1 - y0).abs()));
        }
        current = dict
            .get(b"Parent")
            .ok()
            .and_then(|parent| parent.as_reference().ok());
    }
    Err("PDF page has no MediaBox".to_owned())
}

/// Verifies that the PDFKit-printed PDF has the exact expected page count and that every page's
/// MediaBox matches its expected dimensions within `MEDIA_BOX_TOLERANCE_PT` (Quartz rounds A4
/// `595.28 x 841.89 pt` to `595 x 842 pt`).
fn verify_pdfkit_geometry(
    pdfkit_bytes: &[u8],
    expected_sizes_pt: &[(f64, f64)],
) -> Result<(), String> {
    let doc = Document::load_mem(pdfkit_bytes)
        .map_err(|error| format!("PDFKit output is not a readable PDF: {error}"))?;
    let pages = doc.get_pages();
    if pages.len() != expected_sizes_pt.len() {
        return Err(format!(
            "PDFKit page count {} differs from native page count {}",
            pages.len(),
            expected_sizes_pt.len()
        ));
    }
    for ((page_num, page_id), (expected_w, expected_h)) in
        pages.into_iter().zip(expected_sizes_pt.iter())
    {
        let (actual_w, actual_h) = media_box_size_pt(&doc, page_id)?;
        if (actual_w - expected_w).abs() > MEDIA_BOX_TOLERANCE_PT
            || (actual_h - expected_h).abs() > MEDIA_BOX_TOLERANCE_PT
        {
            return Err(format!(
                "PDFKit page {page_num} MediaBox {actual_w:.2}x{actual_h:.2} pt differs from expected {expected_w:.2}x{expected_h:.2} pt by more than {MEDIA_BOX_TOLERANCE_PT:.2} pt"
            ));
        }
    }
    Ok(())
}

fn process_sample_with<F>(
    stem: &str,
    slug: &str,
    kind: &str,
    input_file: Option<&Path>,
    fields: &BTreeMap<String, String>,
    out: &Path,
    print_pdfkit: &mut F,
) -> Result<(SampleReport, Vec<PageReport>), Box<dyn Error>>
where
    F: FnMut(&Path, &Path) -> Result<(), String>,
{
    let mut sample = SampleReport {
        stem: stem.to_owned(),
        slug: slug.to_owned(),
        kind: kind.to_owned(),
        input_file: input_file.map(|path| path.file_name().unwrap().to_string_lossy().into_owned()),
        pages: 0,
        pdf_file: None,
        pdf_sha256: None,
        pdf_repeat_sha256: None,
        pdf_bytes_equal: false,
        pdfkit_file: None,
        pdfkit_sha256: None,
        error: None,
    };
    let mut page_reports = Vec::new();
    let result = (|| -> Result<(), String> {
        let sheet = embedded_sheet(slug).map_err(|error| format!("embedded sheet: {error}"))?;
        let filled = fill_sheet(&sheet, fields).map_err(|error| format!("fill: {error}"))?;
        let pages = layout(&filled).map_err(|error| format!("layout: {error}"))?;
        sample.pages = pages.len();
        let pdf = bir_sheet::pdf::write_pdf(&pages, &mut bir_sheet::pdf::Fonts::default())
            .map_err(|error| format!("write_pdf: {error}"))?;
        let repeat = bir_sheet::pdf::write_pdf(&pages, &mut bir_sheet::pdf::Fonts::default())
            .map_err(|error| format!("write_pdf repeat: {error}"))?;
        sample.pdf_bytes_equal = pdf == repeat;
        sample.pdf_sha256 = Some(sha256_hex(&pdf));
        sample.pdf_repeat_sha256 = Some(sha256_hex(&repeat));
        let pdf_name = format!("{stem}.pdf");
        let native_path = out.join("native-pdfs").join(&pdf_name);
        fs::write(&native_path, &pdf)
            .map_err(|error| format!("write native PDF: {error}"))?;
        sample.pdf_file = Some(pdf_name.clone());

        let pdfkit_path = out.join("pdfkit-pdfs").join(&pdf_name);
        print_pdfkit(&native_path, &pdfkit_path)?;
        let pdfkit_bytes = fs::read(&pdfkit_path)
            .map_err(|error| format!("read PDFKit PDF: {error}"))?;
        let expected_sizes: Vec<(f64, f64)> = pages
            .iter()
            .map(|page| (page.size_pt[0], page.size_pt[1]))
            .collect();
        verify_pdfkit_geometry(&pdfkit_bytes, &expected_sizes)?;
        sample.pdfkit_file = Some(pdf_name);
        sample.pdfkit_sha256 = Some(sha256_hex(&pdfkit_bytes));

        for (index, page) in pages.iter().enumerate() {
            let name = format!("{stem}-page-{:02}.png", index + 1);
            page_reports.push(PageReport {
                stem: stem.to_owned(),
                page: index + 1,
                file: name,
                width_pt: page.size_pt[0],
                height_pt: page.size_pt[1],
            });
        }
        Ok(())
    })();
    if let Err(error) = result {
        sample.error = Some(error);
    }
    Ok((sample, page_reports))
}

type InputFields = (String, String, BTreeMap<String, String>);

fn fields_from_input(path: &Path) -> Result<InputFields, Box<dyn Error>> {
    let value: serde_json::Value = serde_json::from_slice(&fs::read(path)?)?;
    let stem = value
        .get("stem")
        .and_then(|x| x.as_str())
        .map(str::to_owned)
        .unwrap_or_else(|| {
            path.file_name()
                .unwrap()
                .to_string_lossy()
                .replace(".print-input.json", "")
        });
    let slug = value
        .get("slug")
        .and_then(|x| x.as_str())
        .ok_or_else(|| format!("{} has no slug", path.display()))?
        .to_owned();
    let mut fields = BTreeMap::new();
    for (key, value) in value
        .get("print_map_fields")
        .and_then(|x| x.as_object())
        .ok_or_else(|| format!("{} has no print_map_fields object", path.display()))?
    {
        fields.insert(
            key.clone(),
            value
                .as_str()
                .ok_or_else(|| format!("{key} is not a string"))?
                .to_owned(),
        );
    }
    Ok((stem, slug, fields))
}

fn parse_only_filter(value: Option<&str>) -> Option<BTreeSet<String>> {
    let selected: BTreeSet<String> = value?
        .split(',')
        .map(str::trim)
        .filter(|item| !item.is_empty())
        .map(str::to_owned)
        .collect();
    (!selected.is_empty()).then_some(selected)
}

#[cfg(all(target_os = "macos", debug_assertions))]
fn run_gate() -> Result<(), Box<dyn Error>> {
    let args: Vec<String> = std::env::args().collect();
    if args.len() < 2 || args.len() > 3 {
        eprintln!("usage: macos-print-gate OUT_DIR [filled-print-input-dir]");
        std::process::exit(2);
    }
    let out = PathBuf::from(&args[1]);
    fs::create_dir_all(out.join("native-pdfs"))?;
    fs::create_dir_all(out.join("pdfkit-pdfs"))?;
    let mut samples = Vec::new();
    let mut pages = Vec::new();

    let only_raw = std::env::var("MACOS_GATE_ONLY").ok();
    let only = parse_only_filter(only_raw.as_deref());
    let mut print_pdfkit = |native_path: &Path, pdfkit_path: &Path| {
        nsh_app_ebirforms::macos_print_pdf_to_file_for_test(native_path, pdfkit_path)
    };

    let mut slugs = embedded_slugs();
    slugs.sort();
    for slug in slugs {
        if only
            .as_ref()
            .is_some_and(|selected| !selected.contains(slug))
        {
            continue;
        }
        let empty = BTreeMap::new();
        let (sample, sample_pages) =
            process_sample_with(slug, slug, "blank", None, &empty, &out, &mut print_pdfkit)?;
        eprintln!(
            "blank {slug}: pages {} pdf_equal {} pdfkit_ok {}",
            sample.pages,
            sample.pdf_bytes_equal,
            sample.error.is_none()
        );
        samples.push(sample);
        pages.extend(sample_pages);
    }

    if let Some(input_dir) = args.get(2).map(PathBuf::from) {
        let mut inputs: Vec<PathBuf> = fs::read_dir(&input_dir)?
            .map(|entry| entry.expect("input entry").path())
            .filter(|path| {
                path.file_name()
                    .unwrap()
                    .to_string_lossy()
                    .ends_with(".print-input.json")
            })
            .collect();
        inputs.sort();
        for input in inputs {
            let (stem, slug, fields) = fields_from_input(&input)?;
            if only
                .as_ref()
                .is_some_and(|selected| !selected.contains(&stem))
            {
                continue;
            }
            let (sample, sample_pages) = process_sample_with(
                &stem,
                &slug,
                "filled",
                Some(&input),
                &fields,
                &out,
                &mut print_pdfkit,
            )?;
            eprintln!(
                "filled {stem}: pages {} pdf_equal {} pdfkit_ok {}",
                sample.pages,
                sample.pdf_bytes_equal,
                sample.error.is_none()
            );
            samples.push(sample);
            pages.extend(sample_pages);
        }
    }

    fs::write(
        out.join(
            std::env::var("MACOS_GATE_MANIFEST")
                .unwrap_or_else(|_| "windows-gate-manifest.json".to_owned()),
        ),
        serde_json::to_vec_pretty(&serde_json::json!({
            "dpi": DPI,
            "normalized_dpi": DPI / f64::from(NORMALIZE),
            "samples": samples,
            "pages": pages,
        }))?,
    )?;
    Ok(())
}

#[cfg(all(target_os = "macos", debug_assertions))]
fn main() -> Result<(), Box<dyn Error>> {
    run_gate()
}

#[cfg(not(all(target_os = "macos", debug_assertions)))]
fn main() {
    let _ = (
        DPI,
        NORMALIZE,
        sha256_hex as fn(&[u8]) -> String,
        verify_pdfkit_geometry as fn(&[u8], &[(f64, f64)]) -> Result<(), String>,
        fields_from_input as fn(&Path) -> Result<InputFields, Box<dyn Error>>,
        parse_only_filter as fn(Option<&str>) -> Option<BTreeSet<String>>,
        process_sample_with::<fn(&Path, &Path) -> Result<(), String>>,
        embedded_slugs as fn() -> Vec<&'static str>,
    );
    eprintln!("macos-print-gate runs only on macOS debug builds");
    std::process::exit(2);
}

#[cfg(test)]
mod tests {
    use super::*;
    use lopdf::{Dictionary, dictionary};

    fn make_pdf_with_boxes(boxes: &[(f64, f64)]) -> Vec<u8> {
        let mut doc = Document::with_version("1.5");
        let pages_id = doc.new_object_id();
        let mut kids = Vec::new();
        for &(w, h) in boxes {
            let page_id = doc.add_object(dictionary! {
                "Type" => "Page",
                "Parent" => pages_id,
                "MediaBox" => vec![0.0.into(), 0.0.into(), (w as f32).into(), (h as f32).into()],
            });
            kids.push(Object::Reference(page_id));
        }
        doc.objects.insert(
            pages_id,
            Object::Dictionary(dictionary! {
                "Type" => "Pages",
                "Kids" => kids,
                "Count" => boxes.len() as i64,
            }),
        );
        let catalog_id = doc.add_object(Dictionary::from_iter([
            ("Type", Object::Name(b"Catalog".to_vec())),
            ("Pages", Object::Reference(pages_id)),
        ]));
        doc.trailer.set("Root", catalog_id);
        let mut out = Vec::new();
        doc.save_to(&mut out).expect("save synthetic PDF");
        out
    }

    #[test]
    fn verify_pdfkit_geometry_accepts_exact_and_quartz_rounded_a4() {
        let exact = make_pdf_with_boxes(&[(595.28, 841.89), (595.28, 841.89)]);
        verify_pdfkit_geometry(&exact, &[(595.28, 841.89), (595.28, 841.89)])
            .expect("exact A4 passes");

        let quartz = make_pdf_with_boxes(&[(595.0, 842.0)]);
        verify_pdfkit_geometry(&quartz, &[(595.28, 841.89)])
            .expect("Quartz-rounded A4 passes within 1 pt");
    }

    #[test]
    fn verify_pdfkit_geometry_rejects_wrong_page_count_or_letter_paper() {
        let one_page = make_pdf_with_boxes(&[(595.28, 841.89)]);
        let err = verify_pdfkit_geometry(&one_page, &[(595.28, 841.89), (595.28, 841.89)])
            .expect_err("wrong page count must fail");
        assert!(err.contains("page count"), "{err}");

        let letter = make_pdf_with_boxes(&[(612.0, 792.0)]);
        let err = verify_pdfkit_geometry(&letter, &[(595.28, 841.89)])
            .expect_err("US Letter must fail A4 check");
        assert!(err.contains("MediaBox"), "{err}");
    }

    #[test]
    fn parse_only_filter_trims_and_ignores_empty() {
        assert_eq!(parse_only_filter(None), None);
        assert_eq!(parse_only_filter(Some(" , ")), None);
        let parsed = parse_only_filter(Some("2551q, 1701q-2025 ")).expect("non-empty filter");
        assert!(parsed.contains("2551q"));
        assert!(parsed.contains("1701q-2025"));
        assert_eq!(parsed.len(), 2);
    }

    #[test]
    fn process_sample_with_writes_native_and_pdfkit_and_fails_closed_on_error() {
        let dir = tempfile::tempdir().expect("tempdir");
        fs::create_dir_all(dir.path().join("native-pdfs")).expect("native-pdfs");
        fs::create_dir_all(dir.path().join("pdfkit-pdfs")).expect("pdfkit-pdfs");

        let slug = embedded_slugs()[0];
        let mut ok_printer = |src: &Path, dst: &Path| -> Result<(), String> {
            fs::copy(src, dst).map_err(|e| e.to_string())?;
            Ok(())
        };
        let (sample, pages) = process_sample_with(
            slug,
            slug,
            "blank",
            None,
            &BTreeMap::new(),
            dir.path(),
            &mut ok_printer,
        )
        .expect("process sample");
        assert!(sample.error.is_none(), "{:?}", sample.error);
        assert!(sample.pdf_bytes_equal);
        assert_eq!(sample.pdfkit_file.as_deref(), Some(format!("{slug}.pdf").as_str()));
        assert!(!pages.is_empty());
        assert_eq!(pages.len(), sample.pages);

        let mut failing_printer =
            |_src: &Path, _dst: &Path| -> Result<(), String> { Err("PDFKit failed".to_owned()) };
        let (failed, failed_pages) = process_sample_with(
            slug,
            slug,
            "blank",
            None,
            &BTreeMap::new(),
            dir.path(),
            &mut failing_printer,
        )
        .expect("process sample with error");
        assert_eq!(failed.error.as_deref(), Some("PDFKit failed"));
        assert!(failed_pages.is_empty());
    }
}
