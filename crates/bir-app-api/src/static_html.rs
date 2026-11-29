//! Static print markup.
//!
//! The implementation lives in `bir-print` so the app shell and the print
//! proofs share exactly the same path.

#[cfg(test)]
pub(crate) use bir_print::print_html::cell_text;
pub use bir_print::print_html::{STATIC_CSS, field_map, staticize, staticize_if_needed};
