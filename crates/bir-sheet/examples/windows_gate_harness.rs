//! Windows print-gate generator: committed sheets -> fill -> layout -> native PDF
//! and the exact 64-row `rasterize_page_band` output print_to sends, normalized
//! from 600 dpi to 150 dpi for metric comparison. The Python half renders the
//! same native PDFs through pdfium and compares the normalized rasters.

use std::collections::{BTreeMap, BTreeSet};
use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};

use bir_sheet::raster::rasterize_page_band;
use bir_sheet::{embedded_sheet, embedded_slugs, fill_sheet, layout};
use image::RgbaImage;
use serde::Serialize;
use sha2::{Digest, Sha256};

const DPI: f64 = 600.0;
const NORMALIZE: u32 = 4;
const BAND_ROWS: u32 = 64;

#[derive(Serialize)]
struct PageReport {
    stem: String,
    page: usize,
    file: String,
    width600: u32,
    height600: u32,
    width150: u32,
    height150: u32,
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
    error: Option<String>,
}

fn sha256_hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

fn page_dimensions_px(page: &bir_sheet::PageOps, dpi: f64) -> (u32, u32) {
    let scale = dpi / 72.0;
    (
        (page.size_pt[0] * scale).ceil() as u32,
        (page.size_pt[1] * scale).ceil() as u32,
    )
}

/// The exact raster bands print_to sends, stitched only in memory and then
/// downsampled by the same exact 4x4 box filter used for 600->150 metrics.
fn raster_page_normalized(page: &bir_sheet::PageOps) -> Result<(RgbaImage, u32, u32), String> {
    let (width600, height600) = page_dimensions_px(page, DPI);
    let out_width = width600 / NORMALIZE;
    let out_height = height600 / NORMALIZE;
    if out_width == 0 || out_height == 0 {
        return Err(format!("raster page is too small: {width600}x{height600}"));
    }
    let mut out = RgbaImage::new(out_width, out_height);
    let full_source_rows = out_height * NORMALIZE;
    let mut y = 0u32;
    while y < full_source_rows {
        let rows = BAND_ROWS.min(full_source_rows - y);
        let band = rasterize_page_band(page, DPI, y, y + rows)
            .map_err(|error| format!("rasterize_page_band {y}..{}: {error}", y + rows))?;
        if band.width_px != width600 || band.height_px != rows || band.band_y0_px != y {
            return Err("raster band dimensions do not match print_to expectations".to_owned());
        }
        for local_out_y in 0..rows / NORMALIZE {
            let out_y = y / NORMALIZE + local_out_y;
            for out_x in 0..out_width {
                let mut sums = [0u32; 4];
                for sy in 0..NORMALIZE {
                    for sx in 0..NORMALIZE {
                        let source_x = out_x * NORMALIZE + sx;
                        let source_y = local_out_y * NORMALIZE + sy;
                        let at = (source_y as usize * width600 as usize + source_x as usize) * 4;
                        for (channel, sum) in sums.iter_mut().enumerate() {
                            *sum += u32::from(band.rgba[at + channel]);
                        }
                    }
                }
                let pixel = out.get_pixel_mut(out_x, out_y);
                for channel in 0..4 {
                    pixel[channel] = ((sums[channel] + 8) / 16) as u8;
                }
            }
        }
        y += rows;
    }
    Ok((out, width600, height600))
}

fn process_sample(
    stem: &str,
    slug: &str,
    kind: &str,
    input_file: Option<&Path>,
    fields: &BTreeMap<String, String>,
    out: &Path,
) -> Result<(SampleReport, Vec<PageReport>), Box<dyn Error>> {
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
        fs::write(out.join("native-pdfs").join(&pdf_name), &pdf)
            .map_err(|error| format!("write native PDF: {error}"))?;
        sample.pdf_file = Some(pdf_name);
        for (index, page) in pages.iter().enumerate() {
            let (raster, width600, height600) = raster_page_normalized(page)?;
            let name = format!("{}-page-{:02}.png", stem, index + 1);
            raster
                .save(out.join("raster150").join(&name))
                .map_err(|error| format!("write raster PNG: {error}"))?;
            page_reports.push(PageReport {
                stem: stem.to_owned(),
                page: index + 1,
                file: name.clone(),
                width600,
                height600,
                width150: raster.width(),
                height150: raster.height(),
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

fn main() -> Result<(), Box<dyn Error>> {
    let args: Vec<String> = std::env::args().collect();
    if args.len() < 2 || args.len() > 3 {
        eprintln!("usage: windows_gate_harness OUT_DIR [filled-print-input-dir]");
        std::process::exit(2);
    }
    let out = PathBuf::from(&args[1]);
    fs::create_dir_all(out.join("native-pdfs"))?;
    fs::create_dir_all(out.join("raster150"))?;
    let mut samples = Vec::new();
    let mut pages = Vec::new();

    let only: BTreeSet<String> = std::env::var("WINDOWS_GATE_ONLY")
        .ok()
        .map(|value| value.split(',').map(str::to_owned).collect())
        .unwrap_or_default();
    let only = (!only.is_empty()).then_some(only);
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
        let (sample, sample_pages) = process_sample(slug, slug, "blank", None, &empty, &out)?;
        eprintln!(
            "blank {slug}: pages {} pdf_equal {}",
            sample.pages, sample.pdf_bytes_equal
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
            let (sample, sample_pages) =
                process_sample(&stem, &slug, "filled", Some(&input), &fields, &out)?;
            eprintln!(
                "filled {stem}: pages {} pdf_equal {}",
                sample.pages, sample.pdf_bytes_equal
            );
            samples.push(sample);
            pages.extend(sample_pages);
        }
    }

    fs::write(
        out.join(
            std::env::var("WINDOWS_GATE_MANIFEST")
                .unwrap_or_else(|_| "windows-gate-manifest.json".to_owned()),
        ),
        serde_json::to_vec_pretty(&serde_json::json!({
            "dpi": DPI,
            "normalized_dpi": DPI / f64::from(NORMALIZE),
            "band_rows": BAND_ROWS,
            "samples": samples,
            "pages": pages,
        }))?,
    )?;
    Ok(())
}
