//! Static print markup.
//!
//! The implementation lives in `bir-print` so the app shell and the print
//! proofs share the same print-preparation and static-markup implementation.
//! The proofs render that markup without the desktop print stylesheet the app
//! applies in `nsh/src/print.rs`, so they do not share exactly the same print
//! path; that gap is issue #721.

#[cfg(test)]
pub(crate) use bir_print::print_html::cell_text;
pub use bir_print::print_html::{STATIC_CSS, field_map, staticize, staticize_if_needed};
