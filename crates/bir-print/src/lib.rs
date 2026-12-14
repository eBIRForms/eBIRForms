#![recursion_limit = "256"]

//! Frozen HTML fill/print and validated native PDF output.
//!
//! Rust owns printable values. Frozen HTML in `html-frozen/` is the print
//! surface. Platform WebViews create print/PDF output, validated through
//! [`html_output`].

pub mod band_continuation;
pub mod certification_observation;
pub mod continuation;
pub mod frozen_html;
pub mod html_output;
pub mod pdf_output;
pub mod pdf_util;
#[cfg(test)]
mod print_bounds_proof;
pub mod print_html;

pub use pdf_util::{append_text_pages_to_pdf, build_simple_confirmation_pdf, PdfUtilityError};
