//! iOS process logging before the kit's host `main` runs.
//!
//! The generated iOS host registers this crate before it calls the kit host,
//! but the kit's own logger is what writes records to the unified log. This
//! constructor takes the `log` facade earlier still, so a kit record is first
//! redacted with the app's masking and only then written to the same unified
//! log. The record also becomes a tracing event, so the daily file keeps its
//! copy through the same redacting writer as the app's own events.

#[cfg(target_os = "ios")]
use ctor::ctor;
#[cfg(target_os = "ios")]
use log::Metadata;
use log::{Level, Log, Record};
use tracing_log::AsLog;

#[cfg(target_os = "ios")]
struct MaskingLogger;

#[cfg(target_os = "ios")]
fn development() -> bool {
    static DEVELOPMENT: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *DEVELOPMENT.get_or_init(|| bir_core::test_env::var_os("NSH_DEVELOPMENT").is_some())
}

/// Forward one facade record after the app's masking. Tracing sees every
/// record its current maximum accepts, so its own filter (including
/// `RUST_LOG`) decides what reaches the daily file. The unified log keeps the
/// kit's cap at info through the check below: this constructor owns the facade
/// first, so the kit's install returns before it can set that maximum itself.
fn forward_masked(record: &Record<'_>, inner: &dyn Log) {
    forward_masked_with_tracing_max(
        record,
        inner,
        tracing_core::LevelFilter::current().as_log(),
    );
}

fn forward_masked_with_tracing_max(
    record: &Record<'_>,
    inner: &dyn Log,
    tracing_max: log::LevelFilter,
) {
    if record.level() > Level::Info && record.level() > tracing_max {
        return;
    }
    let text = record.args().to_string();
    let message = if record.target() == "js" || record.level() <= Level::Warn {
        bir_core::logging::redact_external_text_for_log(&text)
    } else {
        bir_core::logging::redact_secrets(&text)
    };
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
    if record.level() <= Level::Info {
        inner.log(&redacted);
    }
}

#[cfg(target_os = "ios")]
impl Log for MaskingLogger {
    fn enabled(&self, _metadata: &Metadata<'_>) -> bool {
        // This logger is the facade's only fan-out point. Tracing filtering
        // belongs to the subscriber and unified-log filtering to the kit's
        // logger, so no record is dropped here before either destination.
        true
    }

    fn log(&self, record: &Record<'_>) {
        let mut options = nsh_platform_apple::unified_log::Options::default();
        options.development = development();
        forward_masked(record, nsh_platform_apple::unified_log::logger(options));
    }

    fn flush(&self) {}
}

#[cfg(target_os = "ios")]
static LOGGER: MaskingLogger = MaskingLogger;

/// Take the facade before the kit host can install its unmasked logger.
///
/// # Safety
///
/// The constructor only installs a valueless static as the `log` facade's
/// logger. Allocation, regex compilation and platform logging are deferred
/// until the first record, after process startup; the constructor itself does
/// not depend on Rust runtime services beyond static initialization.
///
/// Unit tests need a process in which no constructor owns the facade (the
/// door's unrouted control child installs its own logger), so the constructor
/// is outside test builds. The simulator release-runner probe proves it in
/// the produced app binary.
#[cfg(all(target_os = "ios", not(test)))]
#[ctor(unsafe)]
fn install_masking_logger() {
    if log::set_logger(&LOGGER).is_ok() {
        // The facade bridge this replaces (`tracing_log::LogTracer`) uses the
        // maximum level. Fine selection is tracing's filter and, for the
        // unified log, `forward_masked` plus the kit logger's own rules.
        // Info, not Trace: the facade maximum must not leave every debug or trace record
        // enabled before tracing's own filter has a chance to refuse it.
        log::set_max_level(log::LevelFilter::Info);
    }
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};

    use log::{Level, Log, Metadata, Record};

    use super::{forward_masked, forward_masked_with_tracing_max};

    struct Capture {
        lines: Mutex<Vec<String>>,
    }

    impl Log for Capture {
        fn enabled(&self, _metadata: &Metadata<'_>) -> bool {
            true
        }

        fn log(&self, record: &Record<'_>) {
            self.lines
                .lock()
                .unwrap_or_else(|error| error.into_inner())
                .push(format!("{} {}", record.level(), record.args()));
        }

        fn flush(&self) {}
    }

    fn forwarded(level: Level, message: &str) -> Vec<String> {
        forwarded_as(level, "nsh_engine", message)
    }

    fn forwarded_as(level: Level, target: &str, message: &str) -> Vec<String> {
        let capture = Capture {
            lines: Mutex::new(Vec::new()),
        };
        let args = format_args!("{message}");
        let record = Record::builder()
            .level(level)
            .target(target)
            .args(args)
            .build();
        forward_masked(&record, &capture);
        capture
            .lines
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .clone()
    }

    #[test]
    fn the_inner_log_gets_the_masked_line_and_control_text() {
        let lines = forwarded(Level::Warn, "kit 123-456-789-000 POSITIVE-CONTROL");
        assert_eq!(lines.len(), 1, "{lines:?}");
        assert!(lines[0].contains("***-***-789-000"), "{lines:?}");
        assert!(lines[0].contains("POSITIVE-CONTROL"), "{lines:?}");
        assert!(!lines[0].contains("123-456-789-000"), "{lines:?}");
    }

    #[test]
    fn js_and_kit_errors_use_the_stricter_external_mask() {
        let js = forwarded_as(Level::Info, "js", "console 1234567890000");
        assert!(js[0].contains("***-***-789-0000"), "{js:?}");
        assert!(!js[0].contains("1234567890000"), "{js:?}");

        let error = forwarded(Level::Error, "kit 1234567890000");
        assert!(error[0].contains("***-***-789-0000"), "{error:?}");
        assert!(!error[0].contains("1234567890000"), "{error:?}");
    }

    #[derive(Clone, Default)]
    struct SharedCapture(Arc<Mutex<Vec<u8>>>);

    impl std::io::Write for SharedCapture {
        fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
            self.0
                .lock()
                .unwrap_or_else(|error| error.into_inner())
                .extend_from_slice(bytes);
            Ok(bytes.len())
        }

        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    #[test]
    fn the_tracing_event_carries_the_masked_message() {
        let capture = SharedCapture::default();
        let writer = capture.clone();
        let subscriber = tracing_subscriber::fmt()
            .with_writer(move || writer.clone())
            .with_ansi(false)
            .without_time()
            .finish();
        tracing::subscriber::with_default(subscriber, || {
            forwarded(Level::Warn, "kit 123-456-789-000 POSITIVE-CONTROL");
        });
        let bytes = capture
            .0
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .clone();
        let text = String::from_utf8(bytes).expect("fmt writes utf8");
        assert!(text.contains("***-***-789-000"), "{text}");
        assert!(text.contains("POSITIVE-CONTROL"), "{text}");
        assert!(!text.contains("123-456-789-000"), "{text}");
    }

    #[test]
    fn the_unified_log_keeps_the_kits_info_cap() {
        // The constructor itself is iOS-only and outside unit tests. With a permissive tracing
        // maximum injected, the emitted destination itself proves the cap: debug and trace produce
        // no inner-log line, info does.
        let forwarded_with_trace_max = |level, message| {
            let capture = Capture {
                lines: Mutex::new(Vec::new()),
            };
            let args = format_args!("{message}");
            let record = Record::builder()
                .level(level)
                .target("nsh_engine")
                .args(args)
                .build();
            forward_masked_with_tracing_max(&record, &capture, log::LevelFilter::Trace);
            capture
                .lines
                .lock()
                .unwrap_or_else(|error| error.into_inner())
                .clone()
        };
        assert!(forwarded_with_trace_max(Level::Debug, "debug detail").is_empty());
        assert!(forwarded_with_trace_max(Level::Trace, "trace detail").is_empty());
        assert_eq!(forwarded_with_trace_max(Level::Info, "info detail").len(), 1);
    }
}
