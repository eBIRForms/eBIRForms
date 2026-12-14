//! Process-wide platform print-panel control registered by the desktop shell.
//!
//! `bir-app-api` owns the agent's data plane but must not depend on AppKit or the NSH shell. The shell registers its
//! platform cancellation entry point here; the test-only agent invoke calls it without knowing which platform implements it.

use std::sync::OnceLock;

type CancelPrintPanel = fn() -> bool;
type PrintPanelShown = fn() -> bool;

static CANCEL_PRINT_PANEL: OnceLock<CancelPrintPanel> = OnceLock::new();
static PRINT_PANEL_SHOWN: OnceLock<PrintPanelShown> = OnceLock::new();

/// Registers the platform print-panel cancellation entry point. Registration is idempotent for the one shell module.
pub fn register_cancel_print_panel(cancel: CancelPrintPanel) {
    let _ = CANCEL_PRINT_PANEL.set(cancel);
}

/// Cancels the platform print panel when the shell has registered one; false where this platform has none.
pub fn cancel_print_panel() -> bool {
    CANCEL_PRINT_PANEL.get().is_some_and(|cancel| cancel())
}

/// Registers the platform print-panel visibility probe. Registration is idempotent for the one shell module.
pub fn register_print_panel_shown(shown: PrintPanelShown) {
    let _ = PRINT_PANEL_SHOWN.set(shown);
}

/// Whether the platform print panel is up; false where this platform has none.
pub fn print_panel_shown() -> bool {
    PRINT_PANEL_SHOWN.get().is_some_and(|shown| shown())
}
