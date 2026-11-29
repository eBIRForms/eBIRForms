//! iOS process logging before the kit's host `main` runs.
//!
//! The generated iOS host registers this crate before it calls the kit host,
//! but the kit's own logger is what writes records to the unified log. This
//! constructor takes the `log` facade earlier still, so a kit record is first
//! redacted with the app's masking and only then written to the same unified
//! log. The record also becomes a tracing event, so the daily file keeps its
//! copy through the same redacting writer as the app's own events.

use ctor::ctor;
use log::{Level, Log, Metadata, Record};

struct MaskingLogger;

fn development() -> bool {
    std::env::var_os("NSH_DEVELOPMENT").is_some()
}

impl Log for MaskingLogger {
    fn enabled(&self, metadata: &Metadata<'_>) -> bool {
        metadata.level() <= Level::Warn || metadata.target() == "js" || development()
    }

    fn log(&self, record: &Record<'_>) {
        if !self.enabled(record.metadata()) {
            return;
        }
        let message = bir_core::logging::redact_secrets(&record.args().to_string());
        let args = format_args!("{message}");
        let redacted = Record::builder()
            .level(record.level())
            .target(record.target())
            .module_path(record.module_path())
            .file(record.file())
            .line(record.line())
            .args(args)
            .build();
        let _ = tracing_log::format_trace(&redacted);
        let mut options = nsh_platform_apple::unified_log::Options::default();
        options.development = development();
        nsh_platform_apple::unified_log::logger(options).log(&redacted);
    }

    fn flush(&self) {}
}

static LOGGER: MaskingLogger = MaskingLogger;

/// Take the facade before the kit host can install its unmasked logger.
///
/// # Safety
///
/// The constructor only installs a valueless static as the `log` facade's
/// logger. Allocation, regex compilation and platform logging are deferred
/// until the first record, after process startup; the constructor itself does
/// not depend on Rust runtime services beyond static initialization.
#[ctor(unsafe)]
fn install_masking_logger() {
    if log::set_logger(&LOGGER).is_ok() {
        log::set_max_level(log::LevelFilter::Info);
    }
}
