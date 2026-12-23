//! `bir-app-api`: the host functions the app's screens call, with no UI.
//!
//! The `bir` module ([`module`]) and the modules it is assembled from moved
//! here from `bir-shell` unchanged; what they need from a window goes through
//! [`hooks::Hooks`]. `gpui_shell` in this crate is `bir-host-shim`, a
//! UI-free copy of the gpui-shell host types: `bir-shell` adapts the module to
//! the real gpui-shell, and the NSH door calls it directly.

pub mod account_confirmations_module;
pub mod account_gate;
#[cfg(feature = "agent")]
pub mod agent;
pub mod auth_limiter;
pub mod bir_module;
pub mod client_handoff_module;
pub mod client_scope;
pub mod client_session;
pub mod cloud_account;
pub mod cloud_email;
pub mod cloud_pin_reset;
pub mod dashboard_module;
pub mod hooks;
pub mod host_lock;
pub mod hotkey_combo;
pub mod legacy_import_module;
pub mod logging;
pub mod mail_module;
pub mod native_print;
pub mod open_room;
pub mod owner_lock_module;
pub mod print_control;
#[cfg(any(test, feature = "print-oracle"))]
pub mod print_fonts;
#[cfg(any(test, feature = "print-oracle"))]
pub mod print_sheet;
pub mod room_session;
pub mod screen_form_module;
pub mod send_state;
pub mod session;
#[cfg(any(test, feature = "print-oracle"))]
pub mod static_html;
pub mod tax_profile_module;
#[cfg(test)]
pub(crate) mod test_isolation;

pub use bir_module::{module, print_slug_for};
pub use gpui_shell as host;
pub use hooks::{Hooks, hooks, install_hooks};
