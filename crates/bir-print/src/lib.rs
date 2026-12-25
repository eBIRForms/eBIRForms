#![recursion_limit = "256"]

//! Validated native PDF output, plus frozen-HTML oracle rendering under `print-oracle` / `test`.

#[cfg(any(test, feature = "print-oracle"))]
pub mod band_continuation;
pub mod certification_observation;
#[cfg(any(test, feature = "print-oracle"))]
pub mod continuation;
#[cfg(any(test, feature = "print-oracle"))]
pub mod frozen_html;
#[cfg(any(test, feature = "print-oracle"))]
pub mod html_output;
pub mod pdf_output;
pub mod pdf_util;
#[cfg(test)]
mod print_bounds_proof;
#[cfg(any(test, feature = "print-oracle"))]
pub mod print_html;

pub use pdf_util::{append_text_pages_to_pdf, build_simple_confirmation_pdf, PdfUtilityError};
