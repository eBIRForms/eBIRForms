//! The temporary adapter from today's resolved canvas document to the `bir-sheet` print contract.
//!
//! Lane B's committed sheets replace this adapter. The raster painting itself is lane C's
//! `bir_sheet::raster`; this module only translates the canvas `SheetDocument` geometry into `PageOps`.

use bir_sheet::{Op, PageOps, TextAlign};
use serde_json::json;

use crate::print::{SheetDocument, SheetRule, SheetText};

fn affine6(matrix: &[f64]) -> [f64; 6] {
    let mut six = [1.0, 0.0, 0.0, 1.0, 0.0, 0.0];
    for (at, value) in six.iter_mut().zip(matrix.iter().copied()) {
        *at = value;
    }
    six
}

fn multiply(outer: [f64; 6], inner: [f64; 6]) -> [f64; 6] {
    [
        outer[0] * inner[0] + outer[2] * inner[1],
        outer[1] * inner[0] + outer[3] * inner[1],
        outer[0] * inner[2] + outer[2] * inner[3],
        outer[1] * inner[2] + outer[3] * inner[3],
        outer[0] * inner[4] + outer[2] * inner[5] + outer[4],
        outer[1] * inner[4] + outer[3] * inner[5] + outer[5],
    ]
}

fn translation(x: f64, y: f64) -> [f64; 6] {
    [1.0, 0.0, 0.0, 1.0, x, y]
}

fn canvas_text_transform(text: &SheetText) -> [f64; 6] {
    let ox = text.x + text.origin.first().copied().unwrap_or(0.0);
    let oy = text.y + text.origin.get(1).copied().unwrap_or(0.0);
    multiply(
        multiply(translation(ox, oy), affine6(&text.transform)),
        translation(-ox, -oy),
    )
}

fn text_align(align: u32) -> TextAlign {
    match align {
        1 => TextAlign::Center,
        2 => TextAlign::Right,
        _ => TextAlign::Left,
    }
}

/// Build one non-exhaustive contract operation through its schema. This disappears when lane B's
/// committed sheets replace the temporary canvas adapter.
fn contract_op<T: serde::de::DeserializeOwned>(
    value: serde_json::Value,
    what: &str,
) -> Result<T, String> {
    serde_json::from_value(value)
        .map_err(|error| format!("The canvas could not make a sheet {what}: {error}"))
}

fn canvas_text_op(text: &SheetText, page_matrix: [f64; 6]) -> Result<Op, String> {
    let align = text_align(text.align);
    let boxed = text.w > 0.0 && text.h > 0.0;
    let x = match align {
        TextAlign::Center => text.x + text.w / 2.0,
        TextAlign::Right => text.x + text.w,
        _ => text.x,
    };
    let origin_x = text.origin.first().copied().unwrap_or(0.0);
    let origin_y = text.origin.get(1).copied().unwrap_or(0.0);
    let align_name = match align {
        TextAlign::Center => "center",
        TextAlign::Right => "right",
        TextAlign::Justify => "justify",
        _ => "left",
    };
    Ok(Op::Text(contract_op(
        json!({
            "face": text.family,
            "size": text.size,
            "weight": text.weight,
            "italic": text.italic,
            "x": x,
            "box_x": text.x,
            "box_y": text.y,
            "anchor_y": if boxed { text.mid_y } else { text.y + origin_y },
            "anchor": if boxed { "middle" } else { "baseline" },
            "pivot": [text.x + origin_x, text.y + origin_y],
            "w": text.w,
            "h": text.h,
            "align": align_name,
            "matrix": multiply(page_matrix, canvas_text_transform(text)),
            "spacing": { "letter": text.letter_spacing, "word": text.word_spacing },
            "line_height": text.line_height,
            "wrap": text.wrap,
            "clip": boxed,
            "colour": text.color,
            "text": text.text,
        }),
        "text",
    )?))
}

fn canvas_rule_op(rule: &SheetRule, page_matrix: [f64; 6]) -> Result<Op, String> {
    let matrix = multiply(page_matrix, affine6(&rule.matrix));
    if rule.image {
        Ok(Op::Image(contract_op(
            json!({
                "href": rule.href,
                "x": rule.x,
                "y": rule.y,
                "w": rule.w,
                "h": rule.h,
                "matrix": matrix,
            }),
            "image",
        )?))
    } else if !rule.path.is_empty() {
        Ok(Op::Path(contract_op(
            json!({
                "d": rule.path,
                "fill": rule.fill,
                "stroke": rule.stroke,
                "stroke_width": rule.stroke_width,
                "fill_rule": rule.fill_rule,
                "matrix": matrix,
            }),
            "path",
        )?))
    } else {
        Ok(Op::Rect(contract_op(
            json!({
                "x": rule.x,
                "y": rule.y,
                "w": rule.w,
                "h": rule.h,
                "fill": rule.fill,
                "stroke": rule.stroke,
                "stroke_width": rule.stroke_width,
                "matrix": matrix,
            }),
            "rect",
        )?))
    }
}

/// Adapt today's already-resolved canvas document to the print contract. Each `.sheet` is one
/// output paper page; each form page's fit transform is folded into every operation, exactly as
/// the canvas composes it.
pub(crate) fn page_ops_for_sheet_document(
    document: &SheetDocument,
) -> Result<Vec<PageOps>, String> {
    document
        .sheets
        .iter()
        .map(|sheet| {
            let mut ops = Vec::new();
            for page in &sheet.pages {
                let page_matrix = affine6(&page.transform);
                for rule in &page.rules {
                    ops.push(canvas_rule_op(rule, page_matrix)?);
                }
                for text in &page.texts {
                    ops.push(canvas_text_op(text, page_matrix)?);
                }
                for text in &page.fields {
                    ops.push(canvas_text_op(text, page_matrix)?);
                }
            }
            Ok(PageOps {
                size_pt: [sheet.width, sheet.height],
                ops,
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn blank_html(form: &str) -> String {
        let slug = bir_app_api::print_slug_for(form).expect("print slug");
        let fields = std::collections::BTreeMap::new();
        let html = bir_print::frozen_html::filled_document(slug, &fields).expect("filled document");
        bir_app_api::static_html::staticize(&bir_app_api::print_sheet::prepare_html_for(
            slug, &html, true,
        ))
    }

    fn blank_document(form: &str) -> SheetDocument {
        crate::print::sheet_document_for(form, &blank_html(form))
    }

    #[test]
    fn the_proof_forms_rasterize_through_the_contract() {
        for form in ["0605", "1702RT", "2551Q", "2307"] {
            let document = blank_document(form);
            assert!(!document.sheets.is_empty(), "{form} has no native sheets");
            let ops = page_ops_for_sheet_document(&document)
                .unwrap_or_else(|error| panic!("{form}: {error}"));
            assert_eq!(ops.len(), document.sheets.len(), "{form}");
            assert!(
                ops.iter().all(|page| !page.ops.is_empty()),
                "{form} has a blank operation page"
            );
            for page in &ops {
                let image = bir_sheet::raster::rasterize_page(page, 72.0)
                    .unwrap_or_else(|error| panic!("{form}: {error}"));
                assert!(
                    (590..=600).contains(&image.width_px),
                    "{form}: raster width {}",
                    image.width_px
                );
                assert!(
                    image.height_px > 800,
                    "{form}: raster height {}",
                    image.height_px
                );
                let dark = image
                    .rgba
                    .chunks_exact(4)
                    .filter(|px| px[0] < 240 || px[1] < 240 || px[2] < 240)
                    .count();
                assert!(dark > 1000, "{form}: only {dark} dark pixels");
            }
        }
    }

    #[test]
    fn the_proof_forms_write_native_pdfs() {
        for form in ["0605", "1702RT", "2551Q", "2307"] {
            let html = blank_html(form);
            let expected = crate::print::sheet_document_for(form, &html).sheets.len();
            let pdf = crate::print::native_windows_pdf(form, &html)
                .unwrap_or_else(|error| panic!("{form}: {error}"));
            let document = lopdf::Document::load_mem(&pdf)
                .unwrap_or_else(|error| panic!("{form}: not a PDF: {error}"));
            let pages = document.get_pages();
            assert_eq!(pages.len(), expected, "{form}");
            let first = pages.values().next().expect("first page");
            let media = document
                .get_dictionary(*first)
                .and_then(|page| page.get(b"MediaBox"))
                .unwrap_or_else(|error| panic!("{form}: no MediaBox: {error}"));
            let media = media.as_array().expect("MediaBox array");
            let width = media[2].as_float().expect("MediaBox width")
                - media[0].as_float().expect("MediaBox left");
            let height = media[3].as_float().expect("MediaBox height")
                - media[1].as_float().expect("MediaBox bottom");
            assert!(
                (590.0..=600.0).contains(&width),
                "{form}: PDF width {width}"
            );
            assert!(height > 800.0, "{form}: PDF height {height}");
            let content_bytes: usize = pages
                .values()
                .map(|id| {
                    document
                        .get_page_content(*id)
                        .map(|content| content.len())
                        .unwrap_or(0)
                })
                .sum();
            assert!(
                content_bytes > 1000,
                "{form}: only {content_bytes} content bytes"
            );
        }
    }
}
