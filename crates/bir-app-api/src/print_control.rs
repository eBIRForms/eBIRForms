//! Process-wide platform print-panel control registered by the desktop shell.
//!
//! `bir-app-api` owns the agent's data plane but must not depend on AppKit or the NSH shell. The shell registers its
//! platform cancellation entry point here; the test-only agent invoke calls it without knowing which platform
//! implements it.

use std::sync::OnceLock;

type CancelPrintPanel = fn() -> bool;
type PrintPanelShown = fn() -> bool;
type PrintPanelShownOn = fn(String) -> bool;
type AssertPrintPdf = fn(String, String) -> Result<(usize, String), String>;
type AssertNativePrintHandoff = fn(String) -> Result<(usize, String), String>;

static CANCEL_PRINT_PANEL: OnceLock<CancelPrintPanel> = OnceLock::new();
static PRINT_PANEL_SHOWN: OnceLock<PrintPanelShown> = OnceLock::new();
static PRINT_PANEL_SHOWN_ON: OnceLock<PrintPanelShownOn> = OnceLock::new();
static ASSERT_PRINT_PDF: OnceLock<AssertPrintPdf> = OnceLock::new();
static ASSERT_NATIVE_PRINT_HANDOFF: OnceLock<AssertNativePrintHandoff> = OnceLock::new();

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

/// Registers the platform print-panel exact-window probe. Registration is idempotent for the one shell module.
pub fn register_print_panel_shown_on(shown: PrintPanelShownOn) {
    let _ = PRINT_PANEL_SHOWN_ON.set(shown);
}

/// Whether the platform print panel is up on `window`; false where this platform has none.
pub fn print_panel_shown_on(window: String) -> bool {
    PRINT_PANEL_SHOWN_ON
        .get()
        .is_some_and(|shown| shown(window))
}

/// Registers the shell's exact saved-PDF assertion. Registration is idempotent for the one shell module.
pub fn register_assert_print_pdf(assert: AssertPrintPdf) {
    let _ = ASSERT_PRINT_PDF.set(assert);
}

/// Asserts the saved PDF of the preview `key` at `path` through the shell's native print path.
pub fn assert_print_pdf(key: String, path: String) -> Result<(usize, String), String> {
    ASSERT_PRINT_PDF.get().map_or_else(
        || Err("this platform has no native print PDF assertion".to_owned()),
        |assert| assert(key, path),
    )
}

/// Registers the shell's exact native handoff assertion. Registration is idempotent for the one shell module.
pub fn register_assert_native_print_handoff(assert: AssertNativePrintHandoff) {
    let _ = ASSERT_NATIVE_PRINT_HANDOFF.set(assert);
}

/// Asserts the private PDF handoff of the preview `key` through the shell's native print path.
pub fn assert_native_print_handoff(key: String) -> Result<(usize, String), String> {
    ASSERT_NATIVE_PRINT_HANDOFF.get().map_or_else(
        || Err("this platform has no native print handoff assertion".to_owned()),
        |assert| assert(key),
    )
}
