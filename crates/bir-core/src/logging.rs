//! Process logging for painted `bir` and `bir-shell`.
//!
//! Both binaries write the same daily files under [`crate::log_files::log_dir`]
//! (`ebirforms.YYYY-MM-DD.log`). The Logs screen in each UI tails today's
//! file; there is no ring buffer and no log table. A stdout-only subscriber
//! leaves that file missing, which is why `bir-shell`'s Logs tab stayed empty
//! and a shipped build (no console) kept nothing.
//!
//! Lines are scrubbed before they hit the file or the terminal: OAuth tokens,
//! passwords, the database key and taxpayer TINs. A TIN keeps only its last
//! three root digits (and a written branch), enough to correlate one return
//! without exposing the identifier in the Logs tab or a copied log.

use std::io::{self, Write};
use std::path::Path;
use std::sync::{Once, OnceLock};

use regex::Regex;
use tracing_log::AsLog;
use tracing_subscriber::fmt::MakeWriter;
use tracing_subscriber::layer::SubscriberExt;
use tracing_subscriber::{EnvFilter, Registry};

use crate::log_files::{self, LOG_FILE_PREFIX, LOG_FILE_SUFFIX};

/// Level token the Logs tab filters on. Matches the painted classifier:
/// the fmt layer pads `INFO` and `WARN` so the marker is ` INFO ` / ` WARN `,
/// and `ERROR` / `FATAL` are five characters (` ERROR `).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LogLineLevel {
    Error,
    Warn,
    Info,
    Other,
}

pub fn log_line_level(line: &str) -> LogLineLevel {
    if line.contains(" ERROR ") || line.contains(" FATAL ") {
        LogLineLevel::Error
    } else if line.contains(" WARN ") {
        LogLineLevel::Warn
    } else if line.contains(" INFO ") {
        LogLineLevel::Info
    } else {
        LogLineLevel::Other
    }
}

/// `DEVELOPER_MODE=true`, or the Dev Mode "Verbose logs" switch (read here,
/// before the database is open, so it takes effect at startup).
pub fn developer_mode_enabled() -> bool {
    let _ = crate::env_file::load_dotenv();
    crate::test_env::var("DEVELOPER_MODE")
        .map(|value| value.eq_ignore_ascii_case("true"))
        .unwrap_or(false)
        || crate::dev_mode::verbose_logs().value
}

/// Painted `bir` directives when `RUST_LOG` is unset.
pub fn desktop_filter(developer_mode: bool) -> &'static str {
    if developer_mode {
        "bir=debug,bir_shell=debug,bir_print=debug,bir_core=info"
    } else {
        "bir=info,bir_shell=info,bir_print=error,bir_core=info"
    }
}

/// `bir-shell` directives when `RUST_LOG` is unset.
///
/// `bir_core=info` keeps IMAP, confirmation-watcher, SFTP, and cron warnings.
/// `gpui_shell::script=info` is where QuickJS `console.log` / `warn` / `error`
/// are emitted. Unlisted targets stay at error, same as the painted filter.
pub fn shell_filter(developer_mode: bool) -> &'static str {
    // `panic=error` is the hook's target. Painted `bir` has no panic hook, so
    // its directives stay as they were. A directive list with no global level
    // leaves every other target off, same as painted `bir`.
    if developer_mode {
        "bir_shell=debug,bir_core=info,bir_print=debug,gpui_shell::script=debug,panic=error"
    } else {
        "bir_shell=info,bir_core=info,bir_print=error,gpui_shell::script=info,panic=error"
    }
}

#[derive(Debug, Clone, Copy)]
pub struct InstallOptions {
    pub developer_mode: bool,
    pub default_filter: &'static str,
    /// A terminal layer on stdout. GUI apps set it false: nothing they log
    /// may ever write to stdout, where a host tool's protocol can live.
    pub stdout: bool,
}

/// Install the process subscriber and the panic hook. A second call is a no-op
/// and reports whether the first call succeeded.
pub fn install(options: InstallOptions) -> bool {
    static INSTALLED: OnceLock<bool> = OnceLock::new();
    *INSTALLED.get_or_init(
        || match tracing::subscriber::set_global_default(subscriber(options)) {
            Ok(()) => {
                // NSH may already own the log facade; its logger must stay in place.
                let _ = tracing_log::LogTracer::builder()
                    .with_max_level(tracing::level_filters::LevelFilter::current().as_log())
                    .init();
                install_panic_hook();
                tracing::info!(
                    "🔍 Tracing initialized (developer_mode: {})",
                    options.developer_mode
                );
                true
            }
            Err(error) => {
                eprintln!(
                    "logging subscriber not installed: {}",
                    redact_secrets(&error.to_string())
                );
                false
            }
        },
    )
}

/// Run `body` on a thread-local subscriber built the same way as [`install`].
///
/// Tests use this so one case does not capture every later test in the process.
pub fn with_thread_subscriber<T>(options: InstallOptions, body: impl FnOnce() -> T) -> T {
    tracing::subscriber::with_default(subscriber(options), || {
        // Callsite interest and the max level are cached process-wide over the
        // dispatchers alive when they were computed. Other tests creating and
        // dropping their own thread-local dispatchers in parallel (or running
        // under a global one) can leave a callsite cached as disabled for this
        // thread; recompute now that this thread's default is in place.
        tracing::callsite::rebuild_interest_cache();
        body()
    })
}

/// Run `body` against a temporary daily log file and answer that file's text.
/// Tests for external error text use one helper so every assertion is against
/// the real redacting writer, never only a string returned by the code.
#[cfg(test)]
pub(crate) fn log_text_after(body: impl FnOnce()) -> String {
    let dir = tempfile::tempdir().expect("temporary log dir");
    let options = InstallOptions {
        stdout: true,
        developer_mode: false,
        default_filter: shell_filter(false),
    };
    crate::test_env::with_vars(
        [
            ("BIR_LOG_DIR", Some(dir.path().as_os_str())),
            ("RUST_LOG", None),
        ],
        || {
            with_thread_subscriber(options, body);
            let path = log_files::today_log_path(dir.path());
            std::fs::read_to_string(&path)
                .unwrap_or_else(|error| panic!("read {}: {error}", path.display()))
        },
    )
}

fn subscriber(options: InstallOptions) -> impl tracing::Subscriber + Send + Sync {
    let _ = crate::env_file::load_dotenv();
    let env_filter = EnvFilter::try_from_default_env()
        .or_else(|_| EnvFilter::try_new(options.default_filter))
        .unwrap_or_else(|_| EnvFilter::new("error"));
    let file_layer = file_appender(&log_files::log_dir()).map(|appender| {
        tracing_subscriber::fmt::layer()
            .with_writer(RedactingMake::new(appender))
            .with_ansi(false)
            .with_target(true)
            .with_file(options.developer_mode)
            .with_line_number(options.developer_mode)
    });
    let stdout_layer = tracing_subscriber::fmt::layer()
        .with_writer(RedactingMake::new(std::io::stdout))
        // No terminal colour codes: an escape inserted inside a sensitive value can split it
        // before the redacting writer sees the whole token.
        .with_ansi(false)
        .with_target(true)
        .with_file(options.developer_mode)
        .with_line_number(options.developer_mode);
    Registry::default()
        .with(env_filter)
        .with(options.stdout.then_some(stdout_layer))
        .with(file_layer)
}

fn file_appender(dir: &Path) -> Option<tracing_appender::rolling::RollingFileAppender> {
    let _ = std::fs::create_dir_all(dir);
    tracing_appender::rolling::RollingFileAppender::builder()
        .rotation(tracing_appender::rolling::Rotation::DAILY)
        .filename_prefix(LOG_FILE_PREFIX)
        .filename_suffix(LOG_FILE_SUFFIX)
        .build(dir)
        .map_err(|error| {
            eprintln!(
                "log file appender unavailable: {}",
                redact_secrets(&error.to_string())
            )
        })
        .ok()
}

thread_local! {
    static PANIC_HOOK_GUARD: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

fn install_panic_hook() {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        std::panic::set_hook(Box::new(|info| {
            report_panic(info);
            // Detached serves point stderr at the daemon log. The standard
            // hook would print the raw payload there, bypassing the log
            // writer, so this hook writes the same fact through the masker
            // instead of chaining it.
            redacted_stderr(&format!(
                "panic at {}: {}",
                panic_location(info),
                panic_payload(info)
            ));
        }));
    });
}

/// Record a panic on the `panic` target. Re-entry (a subscriber that panics
/// while logging) is ignored.
pub fn report_panic(info: &std::panic::PanicHookInfo<'_>) {
    let entered = PANIC_HOOK_GUARD.with(|guard| {
        if guard.get() {
            false
        } else {
            guard.set(true);
            true
        }
    });
    if !entered {
        return;
    }
    let payload = redact_secrets(&panic_payload(info));
    let location = panic_location(info);
    if let Some(backtrace) = masked_panic_backtrace() {
        tracing::error!(target: "panic", "panic at {location}: {payload}
masked backtrace:
{backtrace}");
    } else {
        tracing::error!(target: "panic", "panic at {location}: {payload}");
    }
    PANIC_HOOK_GUARD.with(|guard| guard.set(false));
}

/// A backtrace is included only when the caller asked Rust for one. Its text is passed through the same
/// secret and TIN masker as the panic message before it reaches the report.
fn masked_panic_backtrace() -> Option<String> {
    let requested = crate::test_env::var("RUST_BACKTRACE").is_ok_and(|value| value != "0");
    requested
        .then(|| mask_backtrace_for_log(&std::backtrace::Backtrace::force_capture().to_string()))
}

fn mask_backtrace_for_log(backtrace: &str) -> String {
    redact_secrets(backtrace)
}

fn panic_location(info: &std::panic::PanicHookInfo<'_>) -> String {
    match info.location() {
        Some(location) => {
            format!(
                "{}:{}:{}",
                location.file(),
                location.line(),
                location.column()
            )
        }
        None => "unknown location".to_string(),
    }
}

fn panic_payload(info: &std::panic::PanicHookInfo<'_>) -> String {
    if let Some(message) = info.payload().downcast_ref::<&str>() {
        (*message).to_string()
    } else if let Some(message) = info.payload().downcast_ref::<String>() {
        message.clone()
    } else {
        "non-string panic payload".to_string()
    }
}

/// Replace credential material and taxpayer identifiers in a log line.
///
/// A TIN is nine root digits plus an optional branch, written solid or in
/// the usual separated three-digit root groups. Dashes, spaces, dots,
/// slashes and underscores are accepted as exact group separators; no-break
/// and thin spaces are normalized for matching, as are full-width digits.
/// Solid runs are masked at 9,
/// 12 (9+3) and 14 (9+5) digits only: a solid 13-digit run can be a
/// millisecond timestamp, so a four-digit branch must be separated. Three
/// space-separated root groups are masked only with a branch or an adjacent
/// word "TIN"; dashed root groups are specific enough on their own. Numbers
/// with decimals are not TINs, nor are punctuated ISO dates/times.
pub fn redact_secrets(input: &str) -> String {
    mask_tins(&redact_secrets_except_tins(input))
}

/// The bearer, labeled-secret, key and email masking of [`redact_secrets`]
/// without the TIN passes. TIN shapes all carry an ASCII digit, so long
/// external text without one cannot hold a TIN and does not need the
/// normalizing copies.
fn redact_secrets_except_tins(input: &str) -> String {
    redact_secret_values_except_tins(input, true, false)
}

/// Secret-value masking without the TIN passes. `with_emails` is the full log
/// mask; notes and alerts keep ordinary addresses readable. `strict_labels`
/// keeps a single ordinary lowercase word after a colon readable as prose
/// (`password: please reset it`) while credential-shaped values still mask.
fn redact_secret_values_except_tins(input: &str, with_emails: bool, strict_labels: bool) -> String {
    let mut text = input.to_string();
    // Bearer and token shapes first. A labeled `Authorization: Bearer …`
    // would otherwise keep only the first word and leave the token behind.
    text = bearer()
        .replace_all(&text, "Bearer [redacted]")
        .into_owned();
    text = google_access_token()
        .replace_all(&text, "[redacted]")
        .into_owned();
    text = google_refresh_token()
        .replace_all(&text, "[redacted]")
        .into_owned();
    text = mask_labeled_secrets(&text, strict_labels);
    // Dev start routes print `recovery key XXXX-XXXX-XXXX-XXXX` with a space,
    // which the labeled form (it wants `=` or `:`) does not catch.
    text = recovery_key_phrase()
        .replace_all(&text, "$1[redacted]")
        .into_owned();
    text = text.replace(TEST_MASTER_KEY, "[redacted]");
    text = labeled_hex_key()
        .replace_all(&text, "$1[redacted]")
        .into_owned();
    if with_emails {
        mask_emails(&text)
    } else {
        text
    }
}

/// Mask a value the caller has already typed as a TIN. Unlike the generic
/// text scanner, this does not have to distinguish the value from a timestamp
/// or count: a compact nine- or twelve-to-fourteen-digit TIN, a compact
/// thirteen-digit TIN, and dashed or spaced groupings all mask the same way.
/// Malformed short values are hidden entirely rather than echoed.
pub fn tin_for_log(tin: &str) -> String {
    let digits: String = tin.chars().filter(|ch| ch.is_ascii_digit()).collect();
    if digits.len() < 9 {
        return "***".to_string();
    }
    let root_end = &digits[6..9];
    let branch = &digits[9..];
    if branch.is_empty() {
        format!("***-***-{root_end}")
    } else {
        format!("***-***-{root_end}-{branch}")
    }
}

/// Mask the leading TIN in a submission filename (`TIN-form-period[#email#].xml`).
/// Filenames are typed artifacts, so a compact thirteen-digit TIN is a TIN here
/// even though the generic log scanner leaves that shape alone as a timestamp.
pub fn submission_filename_for_log(filename: &str) -> String {
    static LEADING_TIN: OnceLock<Regex> = OnceLock::new();
    let pattern = LEADING_TIN.get_or_init(|| {
        Regex::new(r"^([0-9]{9}(?:[0-9]{3,5})?)-").expect("static filename TIN regex")
    });
    let Some(captures) = pattern.captures(filename) else {
        return filename.to_string();
    };
    let tin = captures
        .get(1)
        .expect("the leading TIN capture exists")
        .as_str();
    format!("{}{}", tin_for_log(tin), &filename[tin.len()..])
}

/// Mask the submission filename at the end of a local or remote path.
pub fn submission_path_for_log(path: &str) -> String {
    let filename_start = path.rfind(['/', '\\']).map(|index| index + 1).unwrap_or(0);
    format!(
        "{}{}",
        &path[..filename_start],
        submission_filename_for_log(&path[filename_start..])
    )
}

/// Write one stderr line through the same masker as the log writers. Detached
/// serves connect stderr directly to their log file, so a plain `eprintln!`
/// would bypass every redaction.
pub fn redacted_stderr(line: &str) {
    eprintln!("{}", redact_secrets(line));
}

/// Redact text received from the submission server or relay before logging it.
/// External text has no trusted type information, so unlike the generic log
/// masker this treats an exact compact thirteen-digit run as a TIN too. A
/// millisecond timestamp in such an error is acceptable collateral; a typed
/// TIN in a server refusal is not.
pub fn redact_external_text_for_log(input: &str) -> String {
    mask_compact_external_tins(&redact_secrets(input), true)
}

/// Redact external text for the durable note or alert a person reads in the
/// app. This is deliberately narrower than the log mask: TINs and real secret
/// values are hidden, while ordinary email addresses and alphanumeric
/// reference numbers stay readable. The log file must use
/// [`redact_external_text_for_log`] instead.
pub fn redact_external_text_for_note(input: &str) -> String {
    let secrets = redact_secret_values_except_tins(input, false, true);
    mask_compact_external_tins(&mask_tins(&secrets), false)
}

fn mask_compact_external_tins(redacted: &str, letters_are_boundaries: bool) -> String {
    let compact = compact_external_tin_candidate();
    let bytes = redacted.as_bytes();
    let mut out = String::with_capacity(redacted.len());
    let mut copied = 0usize;
    for found in compact.find_iter(redacted) {
        let (start, end) = (found.start(), found.end());
        let adjacent = |byte: u8| {
            if letters_are_boundaries {
                byte.is_ascii_digit()
            } else {
                byte.is_ascii_alphanumeric()
            }
        };
        if (start > 0 && adjacent(bytes[start - 1])) || (end < bytes.len() && adjacent(bytes[end]))
        {
            continue;
        }
        if (start >= 2 && bytes[start - 1] == b'.' && bytes[start - 2].is_ascii_digit())
            || (end + 1 < bytes.len() && bytes[end] == b'.' && bytes[end + 1].is_ascii_digit())
        {
            continue;
        }
        out.push_str(&redacted[copied..start]);
        out.push_str(&tin_for_log(found.as_str()));
        copied = end;
    }
    out.push_str(&redacted[copied..]);
    out
}

/// The secret and email masking of [`redact_external_text_for_log`] without
/// the TIN passes, for external text that holds no ASCII digit: no TIN shape
/// can match there, and skipping the normalizing copies keeps long captured
/// output cheap. Secret values do not need digits, so those passes still run.
pub(crate) fn redact_secret_text_without_tins_for_log(input: &str) -> String {
    redact_secrets_except_tins(input)
}

/// Redact another program's stderr bytes before they are carried in an error
/// or log line. Kept outside the macOS keychain module so the behavior is
/// testable on every platform.
pub fn redact_external_stderr_bytes_for_log(stderr: &[u8]) -> String {
    let text = String::from_utf8_lossy(stderr);
    redact_external_text_for_log(text.trim())
}

/// Mask every TIN candidate in `text`. The regex names the official shapes;
/// the boundary check supplies what Rust's regex crate has no look-around for:
/// decimal adjacency and larger identifiers. Candidates are exact matches, so
/// a TIN at the start of a receipt filename is still masked before its `-form`
/// suffix.
fn mask_tins(text: &str) -> String {
    let normalized = TinNormalized::new(text);
    let haystack = normalized.text.as_str();
    let mut out = String::with_capacity(text.len());
    let mut copied = 0;
    for candidate in tin_candidate().find_iter(haystack) {
        let start = candidate.start();
        let mut end = candidate.end();
        let tin_near = tin_word_near(haystack, start, end);
        if !tin_boundaries(haystack.as_bytes(), start, end)
            || masked_tin_for_context(&haystack[start..end], tin_near).is_none()
        {
            // A greedy branch-shaped tail can make the real nine-digit TIN look
            // like part of a longer number (`123456789 2551Q`). Retry the root.
            let root_end = start + 9;
            if end <= root_end
                || !haystack[start..root_end]
                    .chars()
                    .all(|c| c.is_ascii_digit())
                || !tin_boundaries(haystack.as_bytes(), start, root_end)
                || masked_tin(&haystack[start..root_end]).is_none()
            {
                continue;
            }
            end = root_end;
        }
        if space_root_needs_context(&haystack[start..end]) && !tin_near {
            continue;
        }
        let Some(masked) = masked_tin_for_context(&haystack[start..end], tin_near) else {
            continue;
        };
        let original_start = normalized.original_pos(start);
        let original_end = normalized.original_pos(end);
        out.push_str(&text[copied..original_start]);
        out.push_str(&masked);
        copied = original_end;
    }
    out.push_str(&text[copied..]);
    out
}

/// TIN matching sees no-break spaces as ordinary spaces and full-width digits
/// as ASCII digits. The output still uses the original spelling outside the
/// masked token; these positions map one normalized byte offset back to the
/// original string.
struct TinNormalized {
    text: String,
    positions: Vec<(usize, usize)>,
}

impl TinNormalized {
    fn new(input: &str) -> Self {
        let mut text = String::with_capacity(input.len());
        let mut positions = vec![(0, 0)];
        for (original_at, original) in input.char_indices() {
            let normalized = match original {
                '\u{00a0}' | '\u{2009}' | '\u{202f}' => ' ',
                '\u{ff10}'..='\u{ff19}' => {
                    char::from_u32(u32::from('0') + u32::from(original) - u32::from('\u{ff10}'))
                        .expect("full-width digit")
                }
                _ => original,
            };
            text.push(normalized);
            positions.push((text.len(), original_at + original.len_utf8()));
        }
        Self { text, positions }
    }

    fn original_pos(&self, normalized_at: usize) -> usize {
        let index = self
            .positions
            .partition_point(|(position, _)| *position <= normalized_at)
            .saturating_sub(1);
        let (normalized_base, original_base) = self.positions[index];
        original_base + normalized_at.saturating_sub(normalized_base)
    }
}

/// Mask the local part of an email address, keeping the domain for
/// operational diagnosis. The regex is compiled once and the regex crate's
/// search is linear in the input size.
pub(crate) fn mask_emails(text: &str) -> String {
    email_candidate()
        .replace_all(text, |captures: &regex::Captures<'_>| {
            let local = &captures[1];
            let tld = captures[3].to_ascii_lowercase();
            if matches!(
                tld.as_str(),
                "png" | "jpg" | "jpeg" | "gif" | "svg" | "webp"
            ) {
                return captures[0].to_owned();
            }
            let visible: String = local.chars().take(2).collect();
            format!("{visible}•••@{}", &captures[2])
        })
        .into_owned()
}

fn compact_external_tin_candidate() -> &'static Regex {
    static PATTERN: OnceLock<Regex> = OnceLock::new();
    PATTERN.get_or_init(|| {
        Regex::new(r"[0-9]{9}(?:[0-9]{3,5})?").expect("static compact external TIN regex")
    })
}

fn email_candidate() -> &'static Regex {
    static PATTERN: OnceLock<Regex> = OnceLock::new();
    PATTERN.get_or_init(|| {
        Regex::new(r"(?-u:\b)([A-Za-z0-9._%+-]+)@([A-Za-z0-9-]+(?:\.[A-Za-z0-9-]+)*\.([A-Za-z]{2,}))(?-u:\b)")
            .expect("static email regex")
    })
}

fn tin_candidate() -> &'static Regex {
    static PATTERN: OnceLock<Regex> = OnceLock::new();
    PATTERN.get_or_init(|| {
        Regex::new(r"[0-9]{3}[- ./_]?[0-9]{3}[- ./_]?[0-9]{3}(?:[- ./_]?[0-9]{3,5})?")
            .expect("static TIN candidate regex")
    })
}

/// A TIN candidate does not touch a word character or a decimal point; what
/// remains adjacent decides whether it was part of a larger identifier or
/// number.
fn tin_boundaries(bytes: &[u8], start: usize, end: usize) -> bool {
    fn word(byte: u8) -> bool {
        byte.is_ascii_alphanumeric()
    }
    fn hex(byte: u8) -> bool {
        byte.is_ascii_hexdigit()
    }
    // URL percent-escapes end in a hex letter (`%3D123…`), and escaped text in
    // Debug/JSON ends in the escape letter (`\\n123…`). Those letters are
    // encoding syntax, not part of a larger identifier.
    let escaped_before = (start >= 3
        && bytes[start - 3] == b'%'
        && hex(bytes[start - 2])
        && hex(bytes[start - 1]))
        || (start >= 2 && bytes[start - 2] == b'\\' && bytes[start - 1].is_ascii_alphanumeric());
    if start > 0 && word(bytes[start - 1]) && !escaped_before {
        return false;
    }
    if end < bytes.len() && word(bytes[end]) {
        return false;
    }
    if end + 1 < bytes.len() && bytes[end] == b'.' && bytes[end + 1].is_ascii_digit() {
        return false;
    }
    if start >= 2 && bytes[start - 1] == b'.' && bytes[start - 2].is_ascii_digit() {
        return false;
    }
    true
}

/// Whether this token is exactly the ambiguous space-separated root shape.
fn space_root_needs_context(token: &str) -> bool {
    token.matches(' ').count() == 2 && !token.contains('-') && token.len() == 11
}

/// Whether the word TIN is adjacent enough to disambiguate spaced root groups.
fn tin_word_near(text: &str, start: usize, end: usize) -> bool {
    fn ascii_word(bytes: &[u8], at: usize, word: &[u8]) -> bool {
        at + word.len() <= bytes.len()
            && bytes[at..at + word.len()].eq_ignore_ascii_case(word)
            && (at == 0 || !bytes[at - 1].is_ascii_alphanumeric())
            && (at + word.len() == bytes.len() || !bytes[at + word.len()].is_ascii_alphanumeric())
    }
    let bytes = text.as_bytes();
    let before = start.saturating_sub(8);
    let after = (end + 8).min(bytes.len());
    (before..start).any(|at| ascii_word(bytes, at, b"tin"))
        || (end..after).any(|at| ascii_word(bytes, at, b"tin"))
}

/// The masked spelling of one token, or `None` when it is not a TIN.
/// A compact 13-digit run is masked only when the adjacent word TIN disambiguates it
/// from a millisecond timestamp or count. Separated TINs are handled by `masked_tin`.
fn masked_tin_for_context(token: &str, tin_word_near: bool) -> Option<String> {
    if let some @ Some(_) = masked_tin(token) {
        return some;
    }
    if tin_word_near && token.len() == 13 && token.bytes().all(|c| c.is_ascii_digit()) {
        return Some(format!("***-***-{}-{}", &token[6..9], &token[9..]));
    }
    None
}

/// Separators are either absent everywhere or in the official grouping (`3-3-3`, plus a
/// 3-, 4- or 5-digit branch); dash, space, dot, slash and underscore kinds may
/// be mixed, while partial or differently placed separators are not TINs.
/// There is no IPv4 exemption: only an address with at least one group shorter
/// than three digits stays visible, because the official grouping never has
/// one. An all-three-digit dotted quad is genuinely ambiguous with a dotted
/// TIN — even when it really is an address, the safe side is to mask it (#639).
fn masked_tin(token: &str) -> Option<String> {
    if token.starts_with('-') || token.ends_with('-') || token.contains("--") {
        return None;
    }
    let digits: String = token.chars().filter(|c| c.is_ascii_digit()).collect();
    let separator_count = token.matches(['-', ' ', '.', '/', '_']).count();
    if digits.len() != token.len() - separator_count {
        return None;
    }
    if separator_count == 0 {
        // A solid 13-digit run is likelier a millisecond timestamp or count
        // than a TIN; a four-digit branch must be written with a separator.
        if !matches!(digits.len(), 9 | 12 | 14) {
            return None;
        }
    } else {
        let parts: Vec<&str> = token.split(['-', ' ', '.', '/', '_']).collect();
        if parts.len() < 3
            || parts.len() > 4
            || !parts[..3].iter().all(|part| part.len() == 3)
            || parts[3..].iter().any(|part| !(3..=5).contains(&part.len()))
        {
            return None;
        }
    }
    let root_end = &digits[6..9];
    let branch = &digits[9..];
    if branch.is_empty() {
        Some(format!("***-***-{root_end}"))
    } else {
        Some(format!("***-***-{root_end}-{branch}"))
    }
}

/// The `EBIR_TEST_ENV` SQLCipher key. It is not a taxpayer secret, but it is
/// the database key and must not land in a log a person might attach to a report.
const TEST_MASTER_KEY: &str = "0000000000000000000000000000000000000000000000000000000000000000";

/// A token that is itself a secret label (`api_key:`): never a value.
fn secret_label_token() -> &'static Regex {
    static PATTERN: OnceLock<Regex> = OnceLock::new();
    PATTERN.get_or_init(|| {
        Regex::new(
            r#"(?i)^(?:password|passwd|pwd|secret|access_token|refresh_token|id_token|client_secret|api_key|master_key|db_key|encryption_key|app_password|imap_app_password|oauth_access_token|oauth_refresh_token|authorization|recovery_key)["']?[=:]$"#,
        )
        .expect("secret label token pattern")
    })
}

/// A labeled value is never the next line's `label:` token. The whitespace after the
/// separator may cross a newline so `password:\nhunter2` is caught, but when what it
/// lands on is itself a secret label the first label has no value: the token is left for
/// its own match, so `password:\napi_key: X` still masks X. The scan position strictly
/// advances — a match never starts before it — so the re-scan cannot loop.
/// A quoted key (`"api_key"` or `'api_key'`) is a label, not a value, when a
/// separator follows the closing quote: leaving it to its own match keeps the
/// key visible and masks its value, instead of masking the key itself.
fn quoted_key_label(input: &str, token: &str, token_end: usize) -> bool {
    let unquoted = token
        .strip_prefix('"')
        .and_then(|inner| inner.strip_suffix('"'))
        .or_else(|| {
            token
                .strip_prefix('\'')
                .and_then(|inner| inner.strip_suffix('\''))
        });
    let Some(word) = unquoted else {
        return false;
    };
    let after = input[token_end..].trim_start();
    (after.starts_with(':') || after.starts_with('='))
        && secret_label_token().is_match(&format!("{word}:"))
}

fn mask_labeled_secrets(input: &str, strict_labels: bool) -> String {
    let pattern = labeled_secret();
    let mut out = String::with_capacity(input.len());
    let mut pos = 0;
    while pos < input.len() {
        let Some(captures) = pattern.captures_at(input, pos) else {
            break;
        };
        let whole = captures.get(0).unwrap();
        let value = captures.get(2).unwrap();
        let label_like = secret_label_token().is_match(value.as_str())
            || quoted_key_label(input, value.as_str(), value.end());
        // A label-looking token is re-scanned as the next label only when a
        // value follows it there; with nothing after it, it is the value
        // itself (a password that happens to spell a label) and is masked.
        if label_like && !input[whole.end()..].trim().is_empty() {
            out.push_str(&input[pos..value.start()]);
            pos = value.start();
        } else {
            out.push_str(&input[pos..whole.start()]);
            let label = captures.get(1).unwrap().as_str();
            let prose_instruction = strict_labels
                && label.trim_end().ends_with(':')
                && input[whole.end()..].chars().any(|ch| !ch.is_whitespace())
                && secret_value_looks_like_prose(value.as_str());
            if prose_instruction {
                out.push_str(label);
                out.push_str(value.as_str());
            } else {
                out.push_str(label);
                out.push_str("[redacted]");
            }
            pos = whole.end();
        }
    }
    out.push_str(&input[pos..]);
    out
}

/// A note masker must not turn an instruction such as `password: please
/// reset it` into a redaction. A single short lowercase word is prose-shaped;
/// credential-shaped values carry length, case variation, digits or symbols.
fn secret_value_looks_like_prose(value: &str) -> bool {
    let unquoted = value
        .strip_prefix('"')
        .and_then(|text| text.strip_suffix('"'))
        .or_else(|| {
            value
                .strip_prefix('\'')
                .and_then(|text| text.strip_suffix('\''))
        })
        .unwrap_or(value);
    unquoted.len() < 8 && !unquoted.is_empty() && unquoted.chars().all(|ch| ch.is_ascii_lowercase())
}

fn labeled_secret() -> &'static Regex {
    static PATTERN: OnceLock<Regex> = OnceLock::new();
    PATTERN.get_or_init(|| {
        Regex::new(
            r#"(?i)(\b(?:password|passwd|pwd|secret|access_token|refresh_token|id_token|client_secret|api_key|master_key|db_key|encryption_key|app_password|imap_app_password|oauth_access_token|oauth_refresh_token|authorization|recovery_key)\b["']?\s*[=:]\s*)("[^"]*"|'[^']*'|\S+)"#,
        )
        .expect("secret redaction pattern")
    })
}

fn recovery_key_phrase() -> &'static Regex {
    static PATTERN: OnceLock<Regex> = OnceLock::new();
    PATTERN.get_or_init(|| {
        Regex::new(r"(?i)(\brecovery[_ ]key\b\s*[=:]?\s*)([0-9A-Z]{4}(?:-[0-9A-Z]{4}){3})")
            .expect("recovery key pattern")
    })
}

fn bearer() -> &'static Regex {
    static PATTERN: OnceLock<Regex> = OnceLock::new();
    PATTERN.get_or_init(|| Regex::new(r"(?i)\bBearer\s+\S+").expect("bearer pattern"))
}

fn google_access_token() -> &'static Regex {
    static PATTERN: OnceLock<Regex> = OnceLock::new();
    PATTERN.get_or_init(|| Regex::new(r"\bya29\.[0-9A-Za-z\-._~+/]+").expect("ya29 pattern"))
}

fn google_refresh_token() -> &'static Regex {
    static PATTERN: OnceLock<Regex> = OnceLock::new();
    PATTERN.get_or_init(|| Regex::new(r"\b1//[A-Za-z0-9_\-./]+").expect("refresh token pattern"))
}

fn labeled_hex_key() -> &'static Regex {
    static PATTERN: OnceLock<Regex> = OnceLock::new();
    PATTERN.get_or_init(|| {
        Regex::new(
            r"(?i)(\b(?:master_key|db_key|encryption_key|bir_key)\b[^0-9A-Fa-f]{0,24})([0-9A-Fa-f]{64})\b",
        )
        .expect("hex key pattern")
    })
}

/// One line as the log keeps it: masked, and on Android with the app's own
/// part under the app's name, as [`LOG_FILE_PREFIX`] names the files there.
fn written_line(line: &str, is_android: bool) -> String {
    let masked = redact_secrets(line);
    if is_android {
        masked.replace("nsh_app_ebirforms", "buwiz_forms")
    } else {
        masked
    }
}

struct RedactingMake<M> {
    inner: M,
}

impl<M> RedactingMake<M> {
    fn new(inner: M) -> Self {
        Self { inner }
    }
}

struct RedactingWriter<W: Write> {
    inner: W,
    pending: Vec<u8>,
}

impl<W: Write> RedactingWriter<W> {
    fn emit(&mut self) -> io::Result<()> {
        if self.pending.is_empty() {
            return Ok(());
        }
        let text = String::from_utf8_lossy(&self.pending);
        let mut redacted = String::new();
        for piece in text.split_inclusive('\n') {
            let (body, newline) = match piece.strip_suffix('\n') {
                Some(body) => (body, true),
                None => (piece, false),
            };
            let body = body.strip_suffix('\r').unwrap_or(body);
            redacted.push_str(&written_line(body, cfg!(target_os = "android")));
            if newline {
                redacted.push('\n');
            }
        }
        self.pending.clear();
        self.inner.write_all(redacted.as_bytes())
    }
}

impl<W: Write> Write for RedactingWriter<W> {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.pending.extend_from_slice(buf);
        Ok(buf.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        self.emit()?;
        self.inner.flush()
    }
}

impl<W: Write> Drop for RedactingWriter<W> {
    fn drop(&mut self) {
        let _ = self.emit();
        let _ = self.inner.flush();
    }
}

impl<'a, M> MakeWriter<'a> for RedactingMake<M>
where
    M: MakeWriter<'a>,
{
    type Writer = RedactingWriter<M::Writer>;

    fn make_writer(&'a self) -> Self::Writer {
        RedactingWriter {
            inner: self.inner.make_writer(),
            pending: Vec::new(),
        }
    }
}

#[cfg(test)]
mod tests {

    /// A labeled value is never the next line's `label:` token: in "password:\napi_key: X"
    /// the newline-crossing whitespace must not swallow `api_key:` as the password's value —
    /// X is masked, and the one-line and value-on-next-line forms keep working.
    /// Invented values only.
    #[test]
    fn a_labeled_value_is_never_the_next_lines_label() {
        let cross = redact_external_text_for_log("password:\napi_key: X");
        assert!(!cross.contains('X'), "the value is masked: {cross}");
        assert!(
            cross.contains("api_key:"),
            "the next line's label survives: {cross}"
        );
        let newline_value = redact_external_text_for_log("password:\nhunter2");
        assert!(
            !newline_value.contains("hunter2"),
            "newline value masked: {newline_value}"
        );
        let one_line = redact_external_text_for_log("password: hunter2");
        assert!(
            !one_line.contains("hunter2"),
            "one-line value masked: {one_line}"
        );
    }

    /// A value that itself spells a secret label is still the value: in
    /// `password: secret:` the password is the literal `secret:`. Masking it
    /// can never re-expose it as a label, and whatever follows is scanned too.
    #[test]
    fn a_value_spelling_a_label_is_masked() {
        let masked = redact_external_text_for_log("password: secret:");
        assert!(
            !masked.contains("secret:"),
            "the label-looking value is masked: {masked}"
        );
        // With a value after it the empty-label reading governs: the token is
        // the next label and what follows it is masked instead.
        let spaced = redact_external_text_for_log("password: secret: hunter3");
        assert!(
            !spaced.contains("hunter3"),
            "the value after the empty labels is masked: {spaced}"
        );
    }

    /// Back-to-back empty labels with a quoted key: the scan must mask the
    /// value, never the quoted key of the next label. Invented values only.
    #[test]
    fn empty_labels_never_mask_a_quoted_key() {
        let masked = redact_external_text_for_log("password: api_key: 'hunter4'");
        assert!(!masked.contains("hunter4"), "the value is masked: {masked}");
        let quoted = redact_external_text_for_log("password: \"api_key\": hunter5");
        assert!(
            !quoted.contains("hunter5"),
            "the value after a quoted key is masked: {quoted}"
        );
    }

    use super::*;

    #[derive(Debug, PartialEq, Eq)]
    struct RawTinHit {
        line: usize,
        excerpt: String,
    }

    #[derive(Debug)]
    struct LexedSource {
        code: String,
        strings: Vec<(usize, usize, String)>,
    }

    fn mask_range(out: &mut [u8], start: usize, end: usize) {
        for byte in &mut out[start..end] {
            if *byte != b'\n' && *byte != b'\r' {
                *byte = b' ';
            }
        }
    }

    fn raw_string_header(bytes: &[u8], at: usize) -> Option<(usize, usize)> {
        let mut cursor = at;
        if bytes.get(cursor) == Some(&b'b') && bytes.get(cursor + 1) == Some(&b'r') {
            cursor += 2;
        } else if bytes.get(cursor) == Some(&b'r') {
            cursor += 1;
        } else {
            return None;
        }
        let mut hashes = 0usize;
        while bytes.get(cursor) == Some(&b'#') {
            hashes += 1;
            cursor += 1;
        }
        if bytes.get(cursor) != Some(&b'"') {
            return None;
        }
        Some((cursor + 1 - at, hashes))
    }

    /// Blank comments and literals while keeping byte positions and newlines.
    /// Format strings are kept separately: the policy has to see inline
    /// `{tin}` captures, but string text must never look like Rust code.
    fn lex_source(source: &str) -> LexedSource {
        let bytes = source.as_bytes();
        let mut out = bytes.to_vec();
        let mut strings = Vec::new();
        let mut at = 0usize;
        while at < bytes.len() {
            if bytes[at] == b'/' && bytes.get(at + 1) == Some(&b'/') {
                let start = at;
                while at < bytes.len() && bytes[at] != b'\n' {
                    at += 1;
                }
                mask_range(&mut out, start, at);
                continue;
            }
            if bytes[at] == b'/' && bytes.get(at + 1) == Some(&b'*') {
                let start = at;
                let mut depth = 1usize;
                at += 2;
                while at + 1 < bytes.len() && depth > 0 {
                    if bytes[at] == b'/' && bytes[at + 1] == b'*' {
                        depth += 1;
                        at += 2;
                    } else if bytes[at] == b'*' && bytes[at + 1] == b'/' {
                        depth -= 1;
                        at += 2;
                    } else {
                        at += 1;
                    }
                }
                mask_range(&mut out, start, at.min(bytes.len()));
                continue;
            }
            if let Some((header, hashes)) = raw_string_header(bytes, at) {
                let content_start = at + header;
                let mut cursor = content_start;
                let mut end = None;
                while cursor < bytes.len() {
                    if bytes[cursor] == b'"'
                        && cursor + hashes < bytes.len()
                        && bytes[cursor + 1..cursor + 1 + hashes]
                            .iter()
                            .all(|byte| *byte == b'#')
                    {
                        end = Some(cursor + 1 + hashes);
                        break;
                    }
                    cursor += 1;
                }
                let end = end.unwrap_or(bytes.len());
                let content_end = end.saturating_sub(1 + hashes);
                strings.push((
                    at,
                    end,
                    source[content_start..content_end.min(source.len())].to_string(),
                ));
                mask_range(&mut out, at, end);
                at = end;
                continue;
            }
            let normal_string =
                bytes[at] == b'"' || (bytes[at] == b'b' && bytes.get(at + 1) == Some(&b'"'));
            if normal_string {
                let start = at;
                at += if bytes[at] == b'b' { 2 } else { 1 };
                let content_start = at;
                let mut content_end = at;
                let mut escaped = false;
                while at < bytes.len() {
                    let ch = bytes[at];
                    if escaped {
                        escaped = false;
                    } else if ch == b'\\' {
                        escaped = true;
                    } else if ch == b'"' {
                        content_end = at;
                        at += 1;
                        break;
                    }
                    at += 1;
                }
                strings.push((
                    start,
                    at,
                    source[content_start..content_end.min(source.len())].to_string(),
                ));
                mask_range(&mut out, start, at);
                continue;
            }
            if bytes[at] == b'\''
                && at + 2 < bytes.len()
                && (bytes[at + 2] == b'\''
                    || (bytes[at + 1] == b'\\' && at + 3 < bytes.len() && bytes[at + 3] == b'\''))
            {
                let start = at;
                at += if bytes[at + 1] == b'\\' { 4 } else { 3 };
                mask_range(&mut out, start, at);
                continue;
            }
            at += 1;
        }
        LexedSource {
            code: String::from_utf8(out).expect("masking leaves UTF-8 boundaries intact"),
            strings,
        }
    }

    fn macro_end(code: &str, mut index: usize) -> usize {
        let bytes = code.as_bytes();
        let mut depth = 1usize;
        while index < bytes.len() && depth > 0 {
            if bytes[index] == b'(' {
                depth += 1;
            } else if bytes[index] == b')' {
                depth -= 1;
            }
            index += 1;
        }
        index
    }

    /// The tree's own masking helpers, by exact name: the suffix alone is no
    /// proof of masking — a format-only helper called `something_for_log`
    /// must not whitewash what it prints. `redact_secret_text_without_tins`
    /// is absent on purpose: it does not mask TINs.
    const MASKING_HELPERS: &[&str] = &[
        "tin_for_log",
        "submission_filename_for_log",
        "submission_path_for_log",
        "redact_external_text_for_log",
        "redact_external_stderr_bytes_for_log",
        "redact_shell_output_for_log",
    ];

    /// The regex fragment matching a call to a trusted masking helper, with
    /// no leading boundary: the caller anchors it as its pattern needs. For
    /// the NAME scan only tin_for_log counts: redact_secrets never masks a
    /// taxpayer name, and the echo helpers (submission_*_for_log,
    /// redact_external_*_for_log, redact_shell_output_for_log) pass most of
    /// their input through, so they mask TINs but never names.
    fn masking_helper_call_pattern(kind: ScanKind) -> String {
        let names = match kind {
            ScanKind::Tin => format!("{}|redact_secrets", MASKING_HELPERS.join("|")),
            ScanKind::Name => "tin_for_log".to_string(),
        };
        format!(r"(?:[A-Za-z_][A-Za-z0-9_]*\s*::\s*)*(?:{names})\s*\(")
    }

    fn safe_call_ranges(code: &str, kind: ScanKind) -> Vec<(usize, usize)> {
        // redact_secrets masks TINs (and secrets) but never taxpayer names,
        // so its calls are safe output for the TIN scan only.
        let helper_call = Regex::new(&format!("\\b{}", masking_helper_call_pattern(kind)))
            .expect("static safe helper call regex");
        let mut ranges = Vec::new();
        for found in helper_call.find_iter(code) {
            let open = found.end() - 1;
            let bytes = code.as_bytes();
            let mut depth = 1usize;
            let mut end = open + 1;
            while end < bytes.len() && depth > 0 {
                if bytes[end] == b'(' {
                    depth += 1;
                } else if bytes[end] == b')' {
                    depth -= 1;
                }
                end += 1;
            }
            ranges.push((found.start(), end));
        }
        ranges
    }

    fn remove_safe_calls(mut text: String, kind: ScanKind) -> String {
        for (start, end) in safe_call_ranges(&text, kind) {
            text.replace_range(start..end, &" ".repeat(end - start));
        }
        if kind == ScanKind::Name {
            text = unwrap_transparent_secret_calls(&text);
        }
        text
    }

    /// redact_secrets masks TINs and secrets but is transparent for taxpayer
    /// names: for the NAME scan the call wrapper comes off (the name, the
    /// opening and the closing parenthesis blank out, the arguments stay), so
    /// a name passed through it still taints. Replacements are same-length,
    /// so every range is found before any is applied.
    fn unwrap_transparent_secret_calls(text: &str) -> String {
        let wrapper = Regex::new(r"\b(?:[A-Za-z_][A-Za-z0-9_]*\s*::\s*)*redact_secrets\s*\(")
            .expect("static redact_secrets wrapper regex");
        let mut out = text.to_string();
        let mut spans = Vec::new();
        for found in wrapper.find_iter(text) {
            let open = found.end() - 1;
            let bytes = text.as_bytes();
            let mut depth = 1usize;
            let mut end = open + 1;
            while end < bytes.len() && depth > 0 {
                if bytes[end] == b'(' {
                    depth += 1;
                } else if bytes[end] == b')' {
                    depth -= 1;
                }
                end += 1;
            }
            if depth == 0 {
                spans.push((found.start(), open + 1));
                spans.push((end - 1, end));
            }
        }
        for (start, end) in spans {
            out.replace_range(start..end, &" ".repeat(end - start));
        }
        out
    }

    fn identifier_occurrences(body: &str) -> Vec<(usize, &str)> {
        let mut occurrences = Vec::new();
        let bytes = body.as_bytes();
        let mut at = 0usize;
        while at < bytes.len() {
            if bytes[at].is_ascii_alphabetic() || bytes[at] == b'_' {
                let start = at;
                at += 1;
                while at < bytes.len() && (bytes[at].is_ascii_alphanumeric() || bytes[at] == b'_') {
                    at += 1;
                }
                occurrences.push((start, &body[start..at]));
            } else {
                at += 1;
            }
        }
        occurrences
    }

    #[derive(Clone, Copy, PartialEq, Eq)]
    enum ScanKind {
        Tin,
        Name,
    }

    fn identifier_words(identifier: &str) -> Vec<String> {
        let mut words = Vec::new();
        for segment in identifier.split('_') {
            if segment.is_empty() {
                continue;
            }
            let chars: Vec<char> = segment.chars().collect();
            let mut start = 0usize;
            for at in 1..chars.len() {
                let previous = chars[at - 1];
                let current = chars[at];
                let next_lower = chars.get(at + 1).is_some_and(|next| next.is_lowercase());
                let camel_boundary = current.is_uppercase()
                    && (previous.is_lowercase()
                        || previous.is_ascii_digit()
                        || (previous.is_uppercase() && next_lower && at > start));
                if camel_boundary {
                    words.push(
                        chars[start..at]
                            .iter()
                            .collect::<String>()
                            .to_ascii_lowercase(),
                    );
                    start = at;
                }
            }
            words.push(
                chars[start..]
                    .iter()
                    .collect::<String>()
                    .to_ascii_lowercase(),
            );
        }
        words
    }

    fn screaming_case(identifier: &str) -> bool {
        identifier.chars().any(|ch| ch.is_ascii_alphabetic())
            && identifier
                .chars()
                .filter(|ch| ch.is_ascii_alphabetic())
                .all(|ch| ch.is_ascii_uppercase())
    }

    fn sensitive_tin_identifier(identifier: &str) -> bool {
        let lower = identifier.to_ascii_lowercase();
        if identifier
            .chars()
            .next()
            .is_some_and(|ch| ch.is_ascii_uppercase())
            && !screaming_case(identifier)
        {
            return false;
        }
        if lower == "tin"
            || lower == "root"
            || lower == "tin_root"
            || lower.ends_with("_tin")
            || lower.ends_with("_tin_root")
            || lower == "filename"
            || lower == "file_name"
            || lower.ends_with("_filename")
            || lower.ends_with("_file_name")
            || lower == "remote_path"
            || lower == "server_error"
            || lower == "relay_error"
            || lower == "server_text"
            || lower == "relay_text"
        {
            return true;
        }
        let words = identifier_words(identifier);
        let has_sequence = |sequence: &[&str]| {
            words.windows(sequence.len()).any(|window| {
                window
                    .iter()
                    .map(String::as_str)
                    .eq(sequence.iter().copied())
            })
        };
        words.iter().enumerate().any(|(at, word)| {
            word == "tin"
                && (at + 1 == words.len()
                    || matches!(
                        words.get(at + 1).map(String::as_str),
                        Some(
                            "number"
                                | "no"
                                | "num"
                                | "id"
                                | "value"
                                | "str"
                                | "text"
                                | "digits"
                                | "raw"
                                | "root"
                                | "full"
                                | "identifier"
                        )
                    ))
        }) || has_sequence(&["tax", "identification", "number"])
            || has_sequence(&["taxpayer", "identification", "number"])
            || words == ["tax", "id"]
            || words == ["taxpayer", "id"]
    }

    fn operational_name_identifier(lower: &str) -> bool {
        matches!(
            lower,
            "form_name"
                | "file_name"
                | "filename"
                | "calendar_name"
                | "job_name"
                | "host_name"
                | "function_name"
                | "rule_name"
                | "kind_name"
                | "dataset_name"
                | "zip_name"
        )
    }

    fn sensitive_name_identifier(identifier: &str) -> bool {
        let lower = identifier.to_ascii_lowercase();
        if identifier
            .chars()
            .next()
            .is_some_and(|ch| ch.is_ascii_uppercase())
        {
            return false;
        }
        let words = identifier_words(identifier);
        let operational = words.iter().any(|word| {
            matches!(
                word.as_str(),
                "sheet" | "table" | "column" | "key" | "field" | "device" | "service" | "file"
            )
        });
        (words
            .last()
            .is_some_and(|word| word == "name" || word == "surname")
            || lower.ends_with("_name")
            || lower.ends_with("_surname"))
            && !operational
            && !operational_name_identifier(&lower)
    }

    fn sensitive_identifier(identifier: &str, kind: ScanKind) -> bool {
        match kind {
            ScanKind::Tin => sensitive_tin_identifier(identifier),
            ScanKind::Name => sensitive_name_identifier(identifier),
        }
    }

    fn error_identifier(identifier: &str) -> bool {
        if identifier
            .chars()
            .next()
            .is_some_and(|ch| ch.is_ascii_uppercase())
        {
            return false;
        }
        let lower = identifier.to_ascii_lowercase();
        matches!(lower.as_str(), "error" | "err" | "e")
            || lower.ends_with("_error")
            || (lower.ends_with("_err") && lower != "map_err")
    }

    fn taxpayer_name_member_access(body: &str) -> bool {
        Regex::new(
            r"\b(?:profile|taxpayer|branch|draft|payee|payor|employer|employee|spouse|seller|buyer|donor|estate|administrator|signatory)(?:\s*\.\s*[A-Za-z_][A-Za-z0-9_]*)*\s*\.\s*(?:full_name|registered_name|name)\b",
        )
        .expect("static taxpayer-name member regex")
        .is_match(body)
    }

    fn scalar_conversion_tail(rest: &str) -> bool {
        let compact: String = rest.chars().filter(|ch| !ch.is_whitespace()).collect();
        let compact = compact.trim_end_matches('?');
        compact.is_empty()
            || matches!(
                compact,
                ".clone()"
                    | ".to_string()"
                    | ".as_str()"
                    | ".as_deref()"
                    | ".clone().to_string()"
                    | ".as_deref().unwrap_or_default()"
                    | ".unwrap_or_default()"
            )
    }

    fn expression_is_sensitive(
        expression: &str,
        kind: ScanKind,
        tainted: &[String],
        _debug_variables: &[String],
    ) -> bool {
        let identifiers = identifier_occurrences(expression);
        let has_sensitive = identifiers.iter().any(|(_, ident)| {
            sensitive_identifier(ident, kind) || tainted.iter().any(|name| name.as_str() == *ident)
        });
        let trimmed = expression.trim_start().trim_start_matches('&').trim_start();
        if has_sensitive && (trimmed.starts_with("format!") || trimmed.contains('+')) {
            return true;
        }
        if identifiers.iter().any(|(_, ident)| {
            (sensitive_identifier(ident, kind)
                || tainted.iter().any(|name| name.as_str() == *ident))
                && trimmed
                    .strip_prefix(*ident)
                    .is_some_and(scalar_conversion_tail)
        }) {
            return true;
        }
        // The echo helpers pass their input through, so a sensitive value
        // inside one of their calls reaches the output unmasked. They are
        // blanked as safe for the TIN scan before this point, so this arm
        // only ever fires where they are not trusted (the NAME scan).
        if has_sensitive
            && Regex::new(
                r"^\s*&?\s*(?:[A-Za-z_][A-Za-z0-9_]*\s*::\s*)*(?:submission_filename_for_log|submission_path_for_log|redact_external_text_for_log|redact_external_stderr_bytes_for_log|redact_shell_output_for_log)\s*\(",
            )
            .expect("static echo helper regex")
            .is_match(trimmed)
        {
            return true;
        }
        match kind {
            ScanKind::Tin => Regex::new(
                r"^\s*&?\s*[A-Za-z_][A-Za-z0-9_]*(?:\s*\.\s*[A-Za-z_][A-Za-z0-9_]*)*\s*\.\s*(?:tin|tin_root)(?:\s*\(\s*\))?(?:\s*\.\s*[A-Za-z_][A-Za-z0-9_]*\s*\([^;]*?\))*\s*\??\s*$",
            )
            .expect("static TIN member-chain regex")
            .is_match(trimmed),
            ScanKind::Name => taxpayer_name_member_access(trimmed),
        }
    }

    fn error_text_expression(expression: &str) -> bool {
        let identifiers = identifier_occurrences(expression);
        let error = identifiers.iter().any(|(_, ident)| error_identifier(ident));
        if !error {
            return false;
        }
        let trimmed = expression.trim_start().trim_start_matches('&').trim_start();
        trimmed.starts_with("format!")
            || identifiers.iter().any(|(_, ident)| {
                error_identifier(ident)
                    && (trimmed == *ident
                        || trimmed
                            .strip_prefix(*ident)
                            .is_some_and(|rest| rest.trim_start().starts_with(".to_string")))
            })
    }

    fn binding_visible_at(code: &str, binding_start: usize, use_start: usize) -> bool {
        let bytes = code.as_bytes();
        let mut open_braces = Vec::new();
        for (index, byte) in bytes.iter().enumerate().take(binding_start) {
            if *byte == b'{' {
                open_braces.push(index);
            } else if *byte == b'}' {
                open_braces.pop();
            }
        }
        let Some(open) = open_braces.last().copied() else {
            return true;
        };
        let mut depth = 1usize;
        let mut close = code.len();
        for (index, byte) in bytes.iter().enumerate().skip(open + 1) {
            if *byte == b'{' {
                depth += 1;
            } else if *byte == b'}' {
                depth -= 1;
                if depth == 0 {
                    close = index;
                    break;
                }
            }
        }
        use_start <= close
    }

    fn redacted_variables(code: &str, kind: ScanKind) -> Vec<String> {
        // redact_secrets masks TINs (and secrets) but never taxpayer names,
        // so its bindings count as redacted for the TIN scan only.
        let assignment = Regex::new(&format!(
            r"\blet\s+(?:mut\s+)?([A-Za-z_][A-Za-z0-9_]*)\s*=\s*{}",
            masking_helper_call_pattern(kind)
        ))
        .expect("static redacted assignment regex");
        assignment
            .captures_iter(code)
            .filter_map(|captures| {
                let start = captures.get(0).expect("assignment match").start();
                binding_visible_at(code, start, code.len()).then(|| captures[1].to_string())
            })
            .collect()
    }

    fn binding_identifiers(pattern: &str) -> Vec<String> {
        identifier_occurrences(pattern)
            .into_iter()
            .filter_map(|(_, ident)| {
                if ident
                    .chars()
                    .next()
                    .is_some_and(|ch| ch.is_ascii_lowercase() || ch == '_')
                    && !matches!(ident, "mut" | "ref" | "in" | "let" | "if" | "while" | "for")
                {
                    Some(ident.to_string())
                } else {
                    None
                }
            })
            .collect()
    }

    fn should_taint_expression(
        name: &str,
        expression: &str,
        kind: ScanKind,
        tainted: &[String],
        debug_variables: &[String],
    ) -> bool {
        if tainted.iter().any(|item| item == name)
            || error_identifier(name)
            || expression.trim_start().starts_with('|')
        {
            return false;
        }
        let expression = remove_safe_calls(expression.to_string(), kind);
        expression_is_sensitive(&expression, kind, tainted, debug_variables)
            || error_text_expression(&expression)
    }

    fn tainted_variables(
        code: &str,
        kind: ScanKind,
        debug_variables: &[String],
        lexed: &LexedSource,
        scope_start: usize,
    ) -> Vec<String> {
        let assignment = Regex::new(
            r"(?s)\blet\s+(?:mut\s+)?([A-Za-z_][A-Za-z0-9_]*)(?:\s*:\s*[^=;]{0,120})?\s*=\s*([^;]{0,400})\s*;",
        )
        .expect("static assignment regex");
        let push_str = Regex::new(
            r"(?s)\b([A-Za-z_][A-Za-z0-9_]*)\s*\.\s*push_str\s*\(\s*([^;]{0,400}?)\s*\)",
        )
        .expect("static push_str regex");
        let append = Regex::new(r"(?s)\b([A-Za-z_][A-Za-z0-9_]*)\s*\+=\s*([^;]{0,400})\s*;")
            .expect("static append regex");
        let write_into = Regex::new(
            r"(?s)\b(?:write|writeln)!\s*\(\s*([A-Za-z_][A-Za-z0-9_]*)\s*,\s*([^;]{0,400})",
        )
        .expect("static write macro regex");
        let conditional_binding =
            Regex::new(r"(?s)\b(?:if|while)\s+let\s+([^=;{]{1,200})=\s*([^;{]{0,400})")
                .expect("static conditional binding regex");
        let for_binding = Regex::new(r"(?s)\bfor\s+(.{1,160}?)\s+in\s+([^;{]{0,400})")
            .expect("static for binding regex");
        let match_scrutinee =
            Regex::new(r"(?s)\bmatch\s+([^;{]{0,400})\s*\{").expect("static match scrutinee regex");
        let redacted = redacted_variables(code, kind);
        let mut tainted: Vec<String> = Vec::new();
        loop {
            let before = tainted.len();
            for found in assignment.captures_iter(code) {
                if should_taint_expression(&found[1], &found[2], kind, &tainted, debug_variables) {
                    tainted.push(found[1].to_string());
                }
                let rhs = found.get(2).expect("assignment rhs");
                let rhs_start = scope_start + rhs.start();
                let rhs_end = scope_start + rhs.end();
                let inline_taint = found[2].trim_start().starts_with("format!")
                    && lexed
                        .strings
                        .iter()
                        .any(|(string_start, string_end, contents)| {
                            *string_start >= rhs_start
                                && *string_end <= rhs_end
                                && inline_sensitive_capture(
                                    std::iter::once(contents.as_str()),
                                    kind,
                                    &tainted,
                                    debug_variables,
                                    &redacted,
                                    true,
                                )
                        });
                if inline_taint && !tainted.iter().any(|item| item == &found[1]) {
                    tainted.push(found[1].to_string());
                }
            }
            for found in push_str.captures_iter(code) {
                if should_taint_expression(&found[1], &found[2], kind, &tainted, debug_variables) {
                    tainted.push(found[1].to_string());
                }
            }
            for found in append.captures_iter(code) {
                if should_taint_expression(&found[1], &found[2], kind, &tainted, debug_variables) {
                    tainted.push(found[1].to_string());
                }
            }
            for found in write_into.captures_iter(code) {
                let expression = remove_safe_calls(found[2].to_string(), kind);
                let argument_is_sensitive =
                    identifier_occurrences(&expression)
                        .iter()
                        .any(|(_, ident)| {
                            sensitive_identifier(ident, kind)
                                || error_identifier(ident)
                                || tainted.iter().any(|name| name.as_str() == *ident)
                        });
                if (argument_is_sensitive
                    || should_taint_expression(
                        &found[1],
                        &found[2],
                        kind,
                        &tainted,
                        debug_variables,
                    ))
                    && !tainted.iter().any(|item| item == &found[1])
                {
                    tainted.push(found[1].to_string());
                }
            }
            for found in conditional_binding.captures_iter(code) {
                if expression_is_sensitive(&found[2], kind, &tainted, debug_variables) {
                    for name in binding_identifiers(&found[1]) {
                        if !tainted.contains(&name) {
                            tainted.push(name);
                        }
                    }
                }
            }
            for found in for_binding.captures_iter(code) {
                if expression_is_sensitive(&found[2], kind, &tainted, debug_variables) {
                    for name in binding_identifiers(&found[1]) {
                        if !tainted.contains(&name) {
                            tainted.push(name);
                        }
                    }
                }
            }
            for found in match_scrutinee.captures_iter(code) {
                if expression_is_sensitive(&found[1], kind, &tainted, debug_variables) {
                    let after = &code[found.get(0).expect("match").end()..];
                    let mut arm_start = 0usize;
                    while let Some(relative) = after[arm_start..].find("=>") {
                        let pattern_start = arm_start
                            + after[arm_start..arm_start + relative]
                                .rfind(['{', ',', '\n'])
                                .map(|at| at + 1)
                                .unwrap_or(0);
                        let pattern = &after[pattern_start..arm_start + relative];
                        for name in binding_identifiers(pattern) {
                            if !tainted.contains(&name) {
                                tainted.push(name);
                            }
                        }
                        arm_start += relative + 2;
                        if arm_start > 1200 {
                            break;
                        }
                    }
                }
            }
            if tainted.len() == before {
                break;
            }
        }
        tainted
    }

    fn brace_end(code: &str, mut index: usize) -> usize {
        let bytes = code.as_bytes();
        let mut depth = 1usize;
        while index < bytes.len() && depth > 0 {
            if bytes[index] == b'{' {
                depth += 1;
            } else if bytes[index] == b'}' {
                depth -= 1;
            }
            index += 1;
        }
        index
    }

    /// Structs declared in this source whose stored fields include a TIN.
    fn tin_bearing_struct_names(code: &str) -> Vec<String> {
        let struct_start =
            Regex::new(r"\bstruct\s+([A-Z][A-Za-z0-9_]*)[^{;]*\{").expect("static struct regex");
        let tin_field = Regex::new(r"\b(?:tin|tin_root)\s*:").expect("static TIN field regex");
        let mut names = Vec::new();
        for found in struct_start.captures_iter(code) {
            let open = found[0]
                .rfind('{')
                .map(|offset| found.get(0).unwrap().start() + offset);
            let Some(open) = open else {
                continue;
            };
            let end = brace_end(code, open + 1);
            if tin_field.is_match(&code[open + 1..end.saturating_sub(1)]) {
                names.push(found[1].to_string());
            }
        }
        names
    }

    /// Variables whose declared type is one of those structs. This is deliberately
    /// small Rust source analysis, not type inference: parameters and typed lets.
    fn variables_of_tin_bearing_types(code: &str, type_names: &[String]) -> Vec<String> {
        let declaration = Regex::new(
            r"\b([a-z_][A-Za-z0-9_]*)\s*:\s*(?:&\s*(?:'[A-Za-z_][A-Za-z0-9_]*\s*)?(?:mut\s*)?)?(?:[A-Za-z_][A-Za-z0-9_]*::)*([A-Z][A-Za-z0-9_]*)\b",
        )
        .expect("static typed variable regex");
        let mut variables = Vec::new();
        for found in declaration.captures_iter(code) {
            if type_names.iter().any(|name| name.as_str() == &found[2]) {
                let name = found[1].to_string();
                if !variables.contains(&name) {
                    variables.push(name);
                }
            }
        }
        variables
    }

    fn debug_variables_in_scope(code: &str, type_names: &[String]) -> Vec<String> {
        let assignment = Regex::new(
            r"(?s)\blet\s+(?:mut\s+)?([A-Za-z_][A-Za-z0-9_]*)(?:\s*:\s*[^=;]{0,120})?\s*=\s*([^;]{0,400})\s*;",
        )
        .expect("static assignment regex");
        let mut variables = variables_of_tin_bearing_types(code, type_names);
        loop {
            let before = variables.len();
            for found in assignment.captures_iter(code) {
                let name = &found[1];
                if variables.iter().any(|item| item == name) {
                    continue;
                }
                if identifier_occurrences(&found[2])
                    .into_iter()
                    .any(|(_, ident)| variables.iter().any(|item| item == ident))
                {
                    variables.push(name.to_string());
                }
            }
            if variables.len() == before {
                break;
            }
        }
        variables
    }

    fn macro_strings<'a>(
        lexed: &'a LexedSource,
        start: usize,
        end: usize,
        safe_ranges: &'a [(usize, usize)],
    ) -> impl Iterator<Item = &'a str> {
        lexed
            .strings
            .iter()
            .filter(move |(string_start, string_end, _)| {
                *string_start >= start
                    && *string_end <= end
                    && !safe_ranges.iter().any(|(safe_start, safe_end)| {
                        string_start >= safe_start && string_end <= safe_end
                    })
            })
            .map(|(_, _, contents)| contents.as_str())
    }

    fn inline_sensitive_capture<'a>(
        mut strings: impl Iterator<Item = &'a str>,
        kind: ScanKind,
        tainted: &[String],
        debug_variables: &[String],
        redacted: &[String],
        print_macro: bool,
    ) -> bool {
        let capture = Regex::new(r"\{\s*([A-Za-z_][A-Za-z0-9_]*)(?:\?|:[^}]*)?\}")
            .expect("static inline capture regex");
        strings.any(|format| {
            capture.captures_iter(format).any(|found| {
                let identifier = &found[1];
                if redacted.iter().any(|name| name.as_str() == identifier) {
                    return false;
                }
                sensitive_identifier(identifier, kind)
                    || (kind == ScanKind::Tin && print_macro && error_identifier(identifier))
                    || tainted.iter().any(|name| name.as_str() == identifier)
                    || (matches!(identifier, "profile" | "draft" | "queued" | "taxpayer")
                        || debug_variables
                            .iter()
                            .any(|name| name.as_str() == identifier))
                        && found[0].contains(":?")
            })
        })
    }

    fn risky_debug_value<'a>(
        body: &str,
        mut strings: impl Iterator<Item = &'a str>,
        tainted: &[String],
        debug_variables: &[String],
    ) -> bool {
        let direct =
            Regex::new(r"\?([A-Za-z_][A-Za-z0-9_]*)\b").expect("static debug shorthand regex");
        if direct.captures_iter(body).any(|found| {
            matches!(&found[1], "profile" | "draft" | "queued" | "taxpayer")
                || tainted.iter().any(|name| name.as_str() == &found[1])
                || debug_variables
                    .iter()
                    .any(|name| name.as_str() == &found[1])
        }) {
            return true;
        }
        strings.any(|format| {
            (format.contains("{:?}") || format.contains("{:#?}"))
                && identifier_occurrences(body).into_iter().any(|(_, ident)| {
                    matches!(ident, "profile" | "draft" | "queued" | "taxpayer")
                        || tainted.iter().any(|name| name.as_str() == ident)
                        || debug_variables.iter().any(|name| name.as_str() == ident)
                })
        })
    }

    /// Test-only items are not production log paths. Blank them after lexing so
    /// their format strings cannot taint same-named production variables, while
    /// byte positions and line numbers stay unchanged.
    fn production_code(source: &str) -> String {
        let mut code = lex_source(source).code;
        let mut search = 0usize;
        while let Some(relative) = code[search..].find("#[cfg(test)]") {
            let start = search + relative;
            let Some(open_relative) = code[start..].find('{') else {
                break;
            };
            let open = start + open_relative;
            // A cfg(test) use or item without a body is not interesting here.
            if code[start..open].contains(';') {
                search = open + 1;
                continue;
            }
            let end = brace_end(&code, open + 1);
            let mut bytes = code.into_bytes();
            mask_range(&mut bytes, start, end);
            code = String::from_utf8(bytes).expect("masking cfg(test) keeps UTF-8");
            search = start + 1;
        }
        code
    }

    fn field_value(body: &str, equals: usize) -> &str {
        let bytes = body.as_bytes();
        let mut depth = 0usize;
        let mut end = body.len();
        for (at, byte) in bytes.iter().enumerate().skip(equals + 1) {
            match byte {
                b'(' | b'[' | b'{' => depth += 1,
                b')' | b']' | b'}' => depth = depth.saturating_sub(1),
                b',' if depth == 0 => {
                    end = at;
                    break;
                }
                _ => {}
            }
        }
        &body[equals + 1..end]
    }

    fn unsafe_sensitive_field_label(body: &str, kind: ScanKind, redacted: &[String]) -> bool {
        identifier_occurrences(body).into_iter().any(|(at, ident)| {
            if !sensitive_identifier(ident, kind) {
                return false;
            }
            let mut after = at + ident.len();
            while after < body.len() && body.as_bytes()[after].is_ascii_whitespace() {
                after += 1;
            }
            if after >= body.len()
                || body.as_bytes()[after] != b'='
                || body.as_bytes().get(after + 1) == Some(&b'=')
            {
                return false;
            }
            let value = field_value(body, after);
            let without_sigil = value.trim_start().trim_start_matches(['%', '?']).trim();
            if without_sigil.is_empty() {
                return false;
            }
            let identifiers = identifier_occurrences(without_sigil);
            if let Some((value_at, value_ident)) = identifiers.first() {
                let redacted_base = redacted.iter().any(|name| name == value_ident)
                    && without_sigil[*value_at + value_ident.len()..]
                        .trim_start()
                        .strip_prefix('.')
                        .is_some_and(|method| {
                            method.trim_start().starts_with("as_str")
                                || method.trim_start().starts_with("to_string")
                        });
                if redacted_base {
                    return false;
                }
            }
            if !identifiers.is_empty()
                && identifiers
                    .iter()
                    .all(|(_, value_ident)| redacted.iter().any(|name| name == value_ident))
                && !without_sigil.bytes().any(|byte| byte.is_ascii_digit())
            {
                return false;
            }
            true
        })
    }

    fn raw_tin_interpolations(source: &str) -> Vec<RawTinHit> {
        let type_names = tin_bearing_struct_names(&production_code(source));
        raw_interpolations_with_types(source, &type_names, ScanKind::Tin)
    }

    fn raw_name_interpolations(source: &str) -> Vec<RawTinHit> {
        raw_interpolations_with_types(source, &[], ScanKind::Name)
    }

    fn raw_interpolations_with_types(
        source: &str,
        type_names: &[String],
        kind: ScanKind,
    ) -> Vec<RawTinHit> {
        let mut lexed = lex_source(source);
        lexed.code = production_code(source);
        // String literals inside a helper call are never the macro's format
        // string, whichever scan runs: the exclusion is lexical, so every
        // helper shape counts here — including redact_secrets.
        let safe_ranges = safe_call_ranges(&lexed.code, ScanKind::Tin);
        let macro_start = Regex::new(
            r"\b((?:info|warn|error|debug|trace|println|eprintln|print|eprint|redacted_eprintln|write|writeln|dbg|panic|log|event))!\s*\(",
        )
        .expect("static output macro regex");
        let agent_say = Regex::new(r"\b(?:[A-Za-z_][A-Za-z0-9_]*::)*agent::say\s*\(")
            .expect("static agent say regex");
        let dot_tin = Regex::new(r"\.(?:tin|tin_root)\b|\.(?:tin|tin_root)\s*\(")
            .expect("static dot-TIN regex");

        let scan_body = |body_source: &str,
                         strings_source: &LexedSource,
                         body_start: usize,
                         body_end: usize,
                         invocation_start: usize,
                         print_macro: bool,
                         redacted_output: bool| {
            if redacted_output && kind == ScanKind::Tin {
                return false;
            }
            let scope_start = lexed.code[..invocation_start]
                .rfind("fn ")
                .map(|at| at + 3)
                .unwrap_or(0);
            let scope = &lexed.code[scope_start..invocation_start];
            let debug_variables = debug_variables_in_scope(scope, type_names);
            let tainted = tainted_variables(scope, kind, &debug_variables, &lexed, scope_start);
            let redacted = redacted_variables(scope, kind);
            let body = remove_safe_calls(body_source.to_string(), kind);
            let strings = macro_strings(strings_source, body_start, body_end, &safe_ranges);
            let inline_capture = inline_sensitive_capture(
                strings,
                kind,
                &tainted,
                &debug_variables,
                &redacted,
                print_macro,
            );
            let strings = macro_strings(strings_source, body_start, body_end, &safe_ranges);
            let debug_value = risky_debug_value(&body, strings, &tainted, &debug_variables);
            let mut found = inline_capture || debug_value;
            if kind == ScanKind::Tin {
                found = found || dot_tin.find(&body).is_some();
            } else {
                found = found || taxpayer_name_member_access(&body);
            }
            found = found || unsafe_sensitive_field_label(&body, kind, &redacted);
            if !found {
                for (at, ident) in identifier_occurrences(&body) {
                    let before_two = at >= 2 && &body[at - 2..at] == "::";
                    let after_two = body[at + ident.len()..].starts_with("::");
                    if before_two || after_two {
                        continue;
                    }
                    if kind == ScanKind::Name && matches!(ident, "name" | "surname") {
                        let member_root = Regex::new(r"([A-Za-z_][A-Za-z0-9_]*)\s*\.\s*$")
                            .expect("static member root regex")
                            .captures(&body[..at])
                            .map(|found| found[1].to_ascii_lowercase());
                        if member_root.is_some_and(|root| {
                            matches!(
                                root.as_str(),
                                "sheet"
                                    | "table"
                                    | "column"
                                    | "key"
                                    | "field"
                                    | "device"
                                    | "service"
                                    | "file"
                                    | "job"
                                    | "form"
                                    | "host"
                                    | "function"
                                    | "rule"
                                    | "kind"
                                    | "dataset"
                                    | "zip"
                                    | "calendar"
                            )
                        }) {
                            continue;
                        }
                    }
                    if redacted.iter().any(|name| name.as_str() == ident) {
                        continue;
                    }
                    let tainted_hit = tainted.iter().any(|name| name.as_str() == ident);
                    let mut after_index = at + ident.len();
                    while after_index < body.len()
                        && body.as_bytes()[after_index].is_ascii_whitespace()
                    {
                        after_index += 1;
                    }
                    let field_label = after_index < body.len()
                        && body.as_bytes()[after_index] == b'='
                        && body.as_bytes().get(after_index + 1) != Some(&b'=');
                    if field_label {
                        continue;
                    }
                    let after_ident = body[at + ident.len()..].trim_start();
                    let helper_call =
                        MASKING_HELPERS.contains(&ident) && after_ident.starts_with('(');
                    if helper_call {
                        continue;
                    }
                    let path_method_use =
                        after_ident.starts_with(".join") || after_ident.starts_with(".display");
                    let safe_tainted_member_use = tainted_hit
                        && after_ident.starts_with('.')
                        && !after_ident.starts_with(".clone")
                        && !after_ident.starts_with(".to_string")
                        && !after_ident.starts_with(".as_str");
                    if safe_tainted_member_use {
                        continue;
                    }
                    if (sensitive_identifier(ident, kind)
                        || (kind == ScanKind::Tin && print_macro && error_identifier(ident))
                        || tainted_hit)
                        && !path_method_use
                    {
                        return true;
                    }
                }
            }
            found
        };

        let mut hits = Vec::new();
        for captures in macro_start.captures_iter(&lexed.code) {
            let macro_match = captures.get(0).expect("the whole macro match");
            let macro_name = &captures[1];
            let end = macro_end(&lexed.code, macro_match.end());
            let body_range = macro_match.end()..end.saturating_sub(1);
            let raw_body = &lexed.code[body_range.clone()];
            let stdio_write = matches!(macro_name, "write" | "writeln")
                && (raw_body.trim_start().starts_with("std::io::stderr()")
                    || raw_body.trim_start().starts_with("std::io::stdout()"));
            if matches!(macro_name, "write" | "writeln") && !stdio_write {
                continue;
            }
            let print_macro = matches!(
                macro_name,
                "print"
                    | "eprint"
                    | "println"
                    | "eprintln"
                    | "redacted_eprintln"
                    | "write"
                    | "writeln"
                    | "dbg"
                    | "panic"
                    | "log"
                    | "event"
            );
            let redacted_output = macro_name == "redacted_eprintln";
            if scan_body(
                raw_body,
                &lexed,
                macro_match.end(),
                end,
                macro_match.start(),
                print_macro,
                redacted_output,
            ) {
                let line = source[..macro_match.start()].matches('\n').count() + 1;
                let excerpt = source[macro_match.start()..end.min(source.len())]
                    .split_whitespace()
                    .collect::<Vec<_>>()
                    .join(" ");
                hits.push(RawTinHit { line, excerpt });
            }
        }
        for found in agent_say.find_iter(&lexed.code) {
            let end = macro_end(&lexed.code, found.end());
            let body_range = found.end()..end.saturating_sub(1);
            if scan_body(
                &lexed.code[body_range.clone()],
                &lexed,
                found.end(),
                end,
                found.start(),
                true,
                true,
            ) {
                let line = source[..found.start()].matches('\n').count() + 1;
                let excerpt = source[found.start()..end.min(source.len())]
                    .split_whitespace()
                    .collect::<Vec<_>>()
                    .join(" ");
                hits.push(RawTinHit { line, excerpt });
            }
        }
        hits.sort_by_key(|hit| hit.line);
        hits
    }

    fn policy_exempt_path(path: &Path) -> bool {
        // This operator tool reads only the public form-evidence corpus, never
        // taxpayer records; its stderr is command output rather than app logs.
        path.ends_with("crates/bir-rules-codegen/src/main.rs")
            // The sheet build script reads only the committed blank form sheets
            // under sheets/, never taxpayer records; its panics are compile
            // errors naming the sheet file and the validation problem.
            || path.ends_with("crates/bir-sheet/build.rs")
            // The fidelity harness reads only the synthetic proof-media
            // corpus, never taxpayer records; its stderr is CI command output
            // naming the sample file and the comparison problem.
            || path.ends_with("crates/bir-pdf-compare/src/bin/fidelity_pixel_batch.rs")
            // The macOS print gate is a debug-only CI tool. It reads only the
            // committed blank sheets and the synthetic print-input samples,
            // never taxpayer records; its stderr is CI command output naming
            // the sample being printed.
            || path.ends_with("nsh/src/bin/macos-print-gate.rs")
    }

    fn crates_test_path(repo_root: &Path, path: &Path) -> bool {
        // Only the path relative to the repository root decides: the
        // checkout's own parent folders (a `tests` or `crates` folder above
        // it, say) are not part of the match at all. Both sides normalize
        // separators as strings first, because a Windows-spelled root is a
        // single component on platforms where `\` is not a separator.
        let root = repo_root.to_string_lossy().replace('\\', "/");
        let text = path.to_string_lossy().replace('\\', "/");
        let root_prefix = format!("{}/", root.trim_end_matches('/'));
        let text = text.strip_prefix(&root_prefix).unwrap_or(&text).to_string();
        if !text.starts_with("crates/") {
            return false;
        }
        let inside = &text;
        inside.contains("/tests/")
            || inside.ends_with("_test.rs")
            || inside.ends_with("_tests.rs")
            || inside.ends_with("/tests.rs")
            || inside.ends_with("/testkit.rs")
            || inside.ends_with("/screen_form_audit.rs")
            || inside.ends_with("/print_bounds_proof.rs")
    }

    #[test]
    fn crates_test_path_accepts_windows_separators() {
        let root = Path::new(r"C:\repo");
        assert!(crates_test_path(
            root,
            Path::new(r"C:\repo\crates\bir-submit\tests\tax_profiles_fixture.rs")
        ));
        assert!(crates_test_path(
            root,
            Path::new(r"C:\repo\crates\bir-print\src\print_bounds_proof.rs")
        ));
    }

    /// The exemption matches the path inside the repository, not every folder
    /// on the way to it: a checkout under a folder named `tests` does not make
    /// crate production files test fixtures. Invented paths only.
    #[test]
    fn crates_test_path_matches_inside_the_checkout() {
        let root = Path::new("C:\\tests\\buwiz-forms");
        assert!(
            !crates_test_path(
                root,
                Path::new("C:\\tests\\buwiz-forms\\crates\\bir-submit\\src\\job.rs")
            ),
            "a production file stays scanned under a tests-named parent"
        );
        assert!(crates_test_path(
            root,
            Path::new("C:\\tests\\buwiz-forms\\crates\\bir-submit\\tests\\fixture.rs")
        ));
    }

    /// The match is the path relative to the repository root, so parent
    /// folders named like source folders never decide: a checkout at
    /// /work/crates/tests/buwiz-forms still scans production files and still
    /// exempts real test fixtures. Invented paths only.
    #[test]
    fn crates_test_path_is_relative_to_the_repository_root() {
        let root = Path::new("/work/crates/tests/buwiz-forms");
        assert!(
            !crates_test_path(
                root,
                Path::new("/work/crates/tests/buwiz-forms/crates/bir-submit/src/job.rs")
            ),
            "a production file stays scanned under crates/tests parents"
        );
        assert!(crates_test_path(
            root,
            Path::new("/work/crates/tests/buwiz-forms/crates/bir-submit/tests/fixture.rs")
        ));
    }

    /// Only the two direct children of nsh/ are skipped: a folder named
    /// target at any other depth is scanned like any other source folder.
    /// The check runs over a temporary tree, never the live checkout, so a
    /// leftover probe can never flake a later run.
    #[test]
    fn policy_sources_scan_nested_target_dirs() {
        let root = tempfile::tempdir().expect("temp tree");
        let plant = |relative: &str| {
            let path = root.path().join(relative);
            std::fs::create_dir_all(path.parent().expect("probe parent")).expect("probe dir");
            std::fs::write(&path, "// probe").expect("probe write");
        };
        plant("crates/bir-core/src/policy_probe_real.rs");
        plant("nsh/shell/policy_probe_shell.rs");
        plant("nsh/.nsh/rust/policy_probe_generated.rs");
        plant("nsh/target/policy_probe_target.rs");
        plant("nsh/screens/target/policy_probe_nested.rs");
        let scanned: Vec<String> = policy_sources(root.path())
            .iter()
            .map(|(path, _)| path.to_string_lossy().replace('\\', "/"))
            .collect();
        assert!(
            scanned
                .iter()
                .any(|path| path.contains("policy_probe_real")),
            "a crate source is scanned"
        );
        assert!(
            scanned
                .iter()
                .any(|path| path.contains("policy_probe_shell")),
            "an nsh source is scanned"
        );
        assert!(
            scanned
                .iter()
                .any(|path| path.contains("policy_probe_nested")),
            "a nested target folder is still scanned"
        );
        assert!(
            !scanned
                .iter()
                .any(|path| path.contains("policy_probe_generated")),
            "nsh/.nsh is skipped"
        );
        assert!(
            !scanned
                .iter()
                .any(|path| path.contains("policy_probe_target")),
            "nsh/target is skipped"
        );
    }

    fn policy_repo_root() -> std::path::PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .expect("crates/bir-core has the crates directory as its parent")
            .parent()
            .expect("crates has the repository root as its parent")
            .to_path_buf()
    }

    fn policy_sources(repo_dir: &Path) -> Vec<(std::path::PathBuf, String)> {
        let crates_dir = repo_dir.join("crates");
        let crates_dir = crates_dir.as_path();
        let mut files = Vec::new();
        let mut stack = vec![crates_dir.to_path_buf(), repo_dir.join("nsh")];
        while let Some(dir) = stack.pop() {
            for entry in std::fs::read_dir(&dir).expect("read policy directory") {
                let path = entry.expect("read policy entry").path();
                if path.is_dir() {
                    // Build output is not a policy source: only the generated
                    // rust under nsh/.nsh and the nsh/target build folder are
                    // skipped; a folder merely named target deeper in the tree
                    // is scanned like any other source folder.
                    if path != repo_dir.join("nsh/.nsh") && path != repo_dir.join("nsh/target") {
                        stack.push(path);
                    }
                } else if path.extension().is_some_and(|extension| extension == "rs") {
                    files.push(path);
                }
            }
        }
        files.sort();
        files
            .into_iter()
            .map(|path| {
                let source = std::fs::read_to_string(&path)
                    .unwrap_or_else(|error| panic!("read {}: {error}", path.display()));
                (path, source)
            })
            .collect()
    }

    #[test]
    fn policy_allows_masked_filename_and_tin_helpers() {
        let source = r#"fn demo(receipt: Receipt, root: String) {
    info!(
        "receipt {}",
        crate::logging::submission_filename_for_log(&receipt.filename)
    );
    info!(tin_root = %crate::logging::tin_for_log(&root), "safe");
}
"#;
        assert!(
            raw_tin_interpolations(source).is_empty(),
            "masked helper calls are safe"
        );
    }

    /// A helper merely NAMED `*_for_log` is not proof of masking: only the
    /// tree's own masking helpers are trusted, and a format-only helper with
    /// the suffix leaves the raw interpolation flagged.
    #[test]
    fn a_format_only_for_log_name_is_not_trusted() {
        let source = r#"fn tin_pretty_for_log(tin: &str) -> String {
    tin.to_string()
}

fn demo(tin: String) {
    info!("{}", tin_pretty_for_log(&tin));
}
"#;
        assert!(
            !raw_tin_interpolations(source).is_empty(),
            "the format-only helper does not hide the raw TIN"
        );
    }

    #[test]
    fn tracing_macros_never_interpolate_a_raw_tin() {
        let planted = r#####"struct Profile {
    tin: String,
}

fn demo(
    draft: Draft,
    stored_tin: String,
    tin: String,
    tin_root: String,
    profile: Profile,
    filename: String,
    error: Error,
) {
    info!("{}", draft.tin);
    warn!(tin = %stored_tin, "bad");
    error!("{}", draft.tin());
    info!("{tin}");
    warn!(tin_root = %tin_root, "bad");
    trace!("{}", tin_root);
    debug!(?profile);
    info!("{:?}", profile);
    let notice_text = format!("server said {}", error);
    info!("{notice_text}");
    warn!("{}", notice_text);
    info!("file {filename}");
    eprintln!("{tin_root}");
    println!("{}", draft.tin);
    let error_text = error.to_string();
    warn!("{error_text}");
    // info!("{}", draft.tin);
    /* warn!("{}", draft.tin); */
    let ch = '\'';
    let raw = r####"info!("{}", draft.tin)"####;
}
"#####;
        let positive = raw_tin_interpolations(planted);
        assert_eq!(
            positive.iter().map(|hit| hit.line).collect::<Vec<_>>(),
            vec![14, 15, 16, 17, 18, 19, 20, 21, 23, 24, 25, 26, 27, 29],
            "the planted raw call sites must be found: {positive:?}"
        );

        let sources = policy_sources(&policy_repo_root());
        let mut type_names = Vec::new();
        for (_, source) in &sources {
            for name in tin_bearing_struct_names(&production_code(source)) {
                if !type_names.contains(&name) {
                    type_names.push(name);
                }
            }
        }
        let repo_root = policy_repo_root();
        let mut failures = Vec::new();
        for (path, source) in &sources {
            if crates_test_path(&repo_root, path) {
                continue;
            }
            for hit in raw_interpolations_with_types(source, &type_names, ScanKind::Tin) {
                if policy_exempt_path(path) {
                    continue;
                }
                failures.push(format!("{}:{}: {}", path.display(), hit.line, hit.excerpt));
            }
        }
        assert!(
            failures.is_empty(),
            "raw taxpayer interpolation in output macros:\n{}",
            failures.join("\n")
        );
    }

    #[test]
    fn policy_catches_widened_tin_print_paths() {
        let planted = r#####"struct Draft {
    tin: String,
}

fn demo(
    draft: Draft,
    tinNumber: String,
    tax_identification_number: String,
    error: Error,
) {
    let alias = draft.tin.clone();
    info!("{alias}");
    let id_number = alias;
    warn!("{id_number}");
    let display = String::new();
    warn!(tin = %display, "bad");
    info!("{tinNumber}");
    warn!("{tax_identification_number}");
    let wrapped = Some(draft);
    debug!("{wrapped:?}");
    let mut built = String::new();
    built.push_str(&alias);
    info!("{built}");
    let mut pieces = format!("safe");
    pieces.push_str("prefix ");
    pieces.push_str(&id_number);
    warn!("{}", pieces);
    eprintln!("failure {error}");
    print!("{alias}");
    eprint!("{alias}");
}
"#####;
        let hits = raw_tin_interpolations(planted);
        assert_eq!(
            hits.iter().map(|hit| hit.line).collect::<Vec<_>>(),
            vec![12, 14, 16, 17, 18, 20, 23, 27, 28, 29, 30],
            "every widened planted TIN path must be found: {hits:?}"
        );
    }

    #[test]
    fn production_policy_scans_after_test_modules() {
        let source = r#"fn before() {}

#[cfg(test)]
mod tests {
    #[test]
    fn test_only_tin_is_not_scanned() {
        let tin = String::new();
        info!("{tin}");
    }
}

fn after_tests(tin: String) {
    warn!("{tin}");
}
"#;
        let hits = raw_tin_interpolations(source);
        assert_eq!(hits.len(), 1, "only the production violation is scanned");
        assert_eq!(hits[0].line, 13);
    }

    #[test]
    fn output_macros_never_interpolate_a_taxpayer_name() {
        let repo_root = policy_repo_root();
        let mut failures = Vec::new();
        for (path, source) in policy_sources(&policy_repo_root()) {
            if crates_test_path(&repo_root, &path) {
                continue;
            }
            for hit in raw_name_interpolations(&source) {
                if policy_exempt_path(&path) {
                    continue;
                }
                failures.push(format!("{}:{}: {}", path.display(), hit.line, hit.excerpt));
            }
        }
        assert!(
            failures.is_empty(),
            "raw taxpayer-name interpolation in output macros:
{}",
            failures.join(
                "
"
            )
        );
    }

    /// The echoing helpers pass most of their input through, so they mask
    /// neither a binding nor an inline call for the NAME scan; only
    /// tin_for_log — which replaces its input wholesale — is name-safe.
    #[test]
    fn echoing_helpers_do_not_mask_names() {
        let bound = r#"fn demo(taxpayer_name: String) {
    let printed = submission_filename_for_log(&taxpayer_name);
    info!("{printed}");
}
"#;
        assert!(
            !raw_name_interpolations(bound).is_empty(),
            "a binding through submission_filename_for_log is flagged"
        );
        let inline = r#"fn demo(taxpayer_name: String) {
    info!("{}", redact_external_text_for_log(&taxpayer_name));
}
"#;
        assert!(
            !raw_name_interpolations(inline).is_empty(),
            "an inline redact_external_text_for_log call is flagged"
        );
    }

    /// redact_secrets masks TINs and secrets, never taxpayer names: a binding
    /// through it stays a raw name to the NAME scan (while the TIN scan keeps
    /// trusting it, because TINs are what it masks).
    #[test]
    fn a_redact_secrets_binding_is_not_a_masked_name() {
        let source = r#"fn demo(name: String) {
    let printed = redact_secrets(&name);
    info!("{printed}");
}
"#;
        assert!(
            !raw_name_interpolations(source).is_empty(),
            "the name binding through redact_secrets is flagged"
        );
    }

    #[test]
    fn policy_catches_taxpayer_name_print_paths() {
        let planted = r#####"fn names(
    profile: TaxpayerProfile,
    branch: Branch,
    taxpayer_name: String,
    registered_name: String,
    form_name: String,
) {
    info!("{taxpayer_name}");
    warn!("{}", profile.full_name);
    error!("{registered_name}");
    info!("{}", branch.name);
    let name_alias = profile.full_name.clone();
    warn!("{name_alias}");
    print!("{taxpayer_name}");
    info!("{form_name}");
}
"#####;
        let hits = raw_name_interpolations(planted);
        assert_eq!(
            hits.iter().map(|hit| hit.line).collect::<Vec<_>>(),
            vec![8, 9, 10, 11, 13, 14],
            "every planted taxpayer-name path must be found, not the form name: {hits:?}"
        );
    }

    #[test]
    fn policy_catches_followup_taint_paths() {
        let planted = r#####"struct Profile {
    tin: Tin,
}

fn demo(
    profile: Profile,
    draft: Draft,
    employer_tin_number: String,
    tin: String,
    tin_source: Option<String>,
    tin_iter: Iterator<Item = String>,
    tin_list: Vec<String>,
) {
    let value = profile.tin.full().to_string();
    info!("{value}");
    let v = draft.tin();
    info!("{v}");
    let mut buffer = String::new();
    write!(buffer, "{}", employer_tin_number).unwrap();
    info!("{buffer}");
    let captured = format!("tin {tin}");
    info!("{captured}");
    if let Some(bound) = tin_value {
        info!("{bound}");
    }
    while let Some(next) = tin_value {
        info!("{next}");
    }
    match tin_value {
        Some(matched) => info!("{matched}"),
        None => {}
    }
    for item in tin_value {
        info!("{item}");
    }
}
"#####;
        let hits = raw_tin_interpolations(planted);
        assert_eq!(
            hits.len(),
            8,
            "every chained, buffered, captured, and control-flow-bound TIN path must be found: {hits:?}"
        );
    }

    #[test]
    fn policy_catches_followup_identifier_spellings() {
        let planted = r#####"fn tin_ids(
    employer_tin_number: String,
    employer_tin_no: String,
    employer_tin_num: String,
    employer_tin_id: String,
    tin_value: String,
    tin_str: String,
    tin_text: String,
    tin_digits: String,
    tin_raw: String,
    payee_tin: String,
    TIN: String,
    EMPLOYER_TIN_NUMBER: String,
) {
    info!("{employer_tin_number}");
    info!("{employer_tin_no}");
    info!("{employer_tin_num}");
    info!("{employer_tin_id}");
    info!("{tin_value}");
    info!("{tin_str}");
    info!("{tin_text}");
    info!("{tin_digits}");
    info!("{tin_raw}");
    info!("{payee_tin}");
    info!("{TIN}");
    info!("{EMPLOYER_TIN_NUMBER}");
}

fn taxpayer_names(
    taxpayer_name: String,
    taxpayerName: String,
    family_surname: String,
    sheet_name: String,
    tableName: String,
    column_name: String,
    keyName: String,
    field_name: String,
    deviceName: String,
    service_name: String,
    fileName: String,
) {
    info!("{taxpayer_name}");
    info!("{taxpayerName}");
    info!("{family_surname}");
    info!("{sheet_name}");
    info!("{tableName}");
    info!("{column_name}");
    info!("{keyName}");
    info!("{field_name}");
    info!("{deviceName}");
    info!("{service_name}");
    info!("{fileName}");
}
"#####;
        let tin_hits = raw_tin_interpolations(planted);
        assert_eq!(
            tin_hits.len(),
            13,
            "every widened TIN identifier must be found, with fileName kept by the existing filename rule: {tin_hits:?}"
        );
        let name_hits = raw_name_interpolations(planted);
        assert_eq!(
            name_hits.len(),
            3,
            "snake/camel names and surnames must be found, operational names excluded: {name_hits:?}"
        );
    }

    #[test]
    fn policy_catches_followup_output_sinks() {
        let planted = r#####"fn sinks(tin: String, taxpayer_name: String) {
    agent::say(&format!("{taxpayer_name}"));
    redacted_eprintln!("{taxpayer_name}");
    write!(std::io::stderr(), "{tin}");
    writeln!(std::io::stdout(), "{taxpayer_name}");
    dbg!(tin);
    panic!("{tin}");
    log!("{tin}");
    event!("{tin}");
}
"#####;
        let tin_hits = raw_tin_interpolations(planted);
        assert_eq!(
            tin_hits.len(),
            5,
            "every widened TIN sink must be found; agent::say and redacted_eprintln redact TINs: {tin_hits:?}"
        );
        let name_hits = raw_name_interpolations(planted);
        assert_eq!(
            name_hits.len(),
            3,
            "agent::say, redacted_eprintln, and stdout names must be found: {name_hits:?}"
        );
    }

    #[test]
    fn codegen_main_exemption_is_justified_by_content() {
        let main = Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .and_then(Path::parent)
            .expect("repository root")
            .join("crates/bir-rules-codegen/src/main.rs");
        let source = std::fs::read_to_string(main).expect("read codegen main");
        let taxpayer_term = Regex::new(r"\b(?:tin|taxpayer|full_name|registered_name|surname)\b")
            .expect("static taxpayer term regex");
        assert!(
            !taxpayer_term.is_match(&source),
            "the whole-file output-policy exemption is only for an operator tool that never names taxpayer data"
        );
    }

    #[test]
    fn policy_allows_literals_inside_redaction_calls() {
        let planted = r#####"fn demo() {
    println!("{}", redact_secrets("tin 123.456.789.000"));
    info!("{}", redact_secrets("name {taxpayer_name}"));
}
"#####;
        assert!(
            raw_tin_interpolations(planted).is_empty(),
            "a literal inside redact_secrets is not an output format string"
        );
        assert!(
            raw_name_interpolations(planted).is_empty(),
            "a literal inside redact_secrets is not an output format string"
        );
    }

    #[test]
    fn policy_scopes_redaction_and_recognizes_only_helper_calls() {
        let planted = r#####"fn first(tin: String) {
    let tin_value = redact_secrets(&tin);
    info!("{tin_value}");
}

fn second(tin_value: String, tin: String) {
    info!("{tin_value}");
    let helper_for_log = tin;
    info!("{helper_for_log}");
    info!("{}", tin_for_log(&tin));
    info!("{}", taxpayer_name_for_log(&tin));
}

fn third(tin_value: String, tin: String) {
    if true {
        let tin_value = redact_secrets(&tin);
        info!("{tin_value}");
    }
    info!("{tin_value}");
}

fn fourth(tin: String) {
    let employer_tin_value = employer_tin_for_log(&tin);
    info!("{employer_tin_value}");
}
"#####;
        let hits = raw_tin_interpolations(planted);
        assert_eq!(
            hits.iter().map(|hit| hit.line).collect::<Vec<_>>(),
            vec![7, 9, 11, 19, 24],
            "a redacted binding must not escape its scope, and only the tree's own masking helpers are safe — a mere *_for_log suffix (taxpayer_name_for_log, employer_tin_for_log) is flagged: {hits:?}"
        );
    }

    #[test]
    fn typed_tins_mask_compact_and_grouped_spellings() {
        for (plain, masked) in [
            ("123456789", "***-***-789"),
            ("123456789000", "***-***-789-000"),
            ("1234567890000", "***-***-789-0000"),
            ("12345678900000", "***-***-789-00000"),
            ("123-456-789", "***-***-789"),
            ("123-456-789-0000", "***-***-789-0000"),
            ("123 456 789 00000", "***-***-789-00000"),
            ("1234", "***"),
        ] {
            assert_eq!(tin_for_log(plain), masked, "{plain}");
        }
    }

    #[test]
    fn submission_filenames_and_paths_mask_their_leading_tin() {
        assert_eq!(
            submission_filename_for_log("1234567890000-1601Cv2018-052024#a@example.com#.xml"),
            "***-***-789-0000-1601Cv2018-052024#a@example.com#.xml"
        );
        assert_eq!(
            submission_path_for_log("/IAF/12345678900000-2551Qv2018-122026Q1#a@example.com#.xml"),
            "/IAF/***-***-789-00000-2551Qv2018-122026Q1#a@example.com#.xml"
        );
        assert_eq!(
            submission_filename_for_log("not-a-return.xml"),
            "not-a-return.xml"
        );
    }

    #[test]
    fn desktop_filter_strings_are_the_painted_directives() {
        assert_eq!(
            desktop_filter(false),
            "bir=info,bir_shell=info,bir_print=error,bir_core=info"
        );
        assert_eq!(
            desktop_filter(true),
            "bir=debug,bir_shell=debug,bir_print=debug,bir_core=info"
        );
    }

    #[test]
    fn shell_filter_keeps_core_warnings_and_script_console() {
        let filter = shell_filter(false);
        assert!(filter.contains("bir_core=info"));
        assert!(filter.contains("gpui_shell::script=info"));
        assert!(filter.contains("bir_shell=info"));
        assert!(filter.contains("panic=error"));
        assert!(shell_filter(true).contains("gpui_shell::script=debug"));
        assert!(EnvFilter::try_new(filter).is_ok());
        assert!(EnvFilter::try_new(shell_filter(true)).is_ok());
    }

    #[test]
    fn line_levels_match_the_painted_logs_tab() {
        assert_eq!(
            log_line_level("2026-09-12T00:00:00Z  WARN x: y"),
            LogLineLevel::Warn
        );
        assert_eq!(
            log_line_level("2026-09-12T00:00:00Z ERROR x: y"),
            LogLineLevel::Error
        );
        assert_eq!(
            log_line_level("2026-09-12T00:00:00Z FATAL x: y"),
            LogLineLevel::Error
        );
        assert_eq!(
            log_line_level("2026-09-12T00:00:00Z  INFO x: y"),
            LogLineLevel::Info
        );
        assert_eq!(
            log_line_level("continuation of a wrapped message"),
            LogLineLevel::Other
        );
    }

    #[test]
    fn a_requested_panic_backtrace_is_included_only_when_asked_and_masked() {
        crate::test_env::with_var("RUST_BACKTRACE", Some("1"), || {
            let masked = mask_backtrace_for_log("frame helper TIN 1234567890000 password=hunter2");
            assert!(masked.contains("***-***-789-0000"), "{masked}");
            assert!(masked.contains("[redacted]"), "{masked}");
            assert!(!masked.contains("1234567890000"), "{masked}");
            assert!(!masked.contains("hunter2"), "{masked}");
        });
        crate::test_env::with_var("RUST_BACKTRACE", None::<&str>, || {
            assert!(masked_panic_backtrace().is_none());
        });
    }

    #[test]
    fn console_and_file_writers_have_no_colour_codes_before_masking() {
        let source = include_str!("logging.rs")
            .split("#[cfg(test)]\nmod tests {")
            .next()
            .expect("production source");
        assert!(
            source.matches(".with_ansi(false)").count() >= 2,
            "both the file writer and the stdout writer must disable ANSI colour escapes"
        );
    }

    /// The emitted daily-file bytes themselves carry no terminal escape: a colour escape inside
    /// a sensitive token would split it before the redacting writer saw the whole token.
    #[test]
    fn an_emitted_file_log_line_has_no_escape_bytes() {
        let dir = tempfile::tempdir().unwrap();
        let options = InstallOptions {
            stdout: false,
            developer_mode: false,
            default_filter: shell_filter(false),
        };
        crate::test_env::with_vars(
            [
                ("BIR_LOG_DIR", Some(dir.path().as_os_str())),
                ("RUST_LOG", None),
            ],
            || {
                with_thread_subscriber(options, || {
                    tracing::error!(target: "bir_core", "ansi escape probe");
                });
                let bytes =
                    std::fs::read(log_files::today_log_path(dir.path())).expect("log bytes");
                assert!(String::from_utf8_lossy(&bytes).contains("ansi escape probe"));
                assert!(
                    !bytes.contains(&0x1b),
                    "the emitted log line carries a terminal escape: {}",
                    String::from_utf8_lossy(&bytes)
                );
            },
        );
    }

    #[test]
    fn redaction_strips_credentials_masks_tins_and_keeps_ordinary_text() {
        let tin = "12345678800000";
        let line = format!(
            "draft tin={tin} password=s3cret-token access_token=\"ya29.SUPERSECRET\" Authorization: Bearer abc.def master_key={TEST_MASTER_KEY} refresh 1//0refreshTOKEN recovery key ABCD-EFGH-IJKL-MNOP Failed to access OS keyring"
        );
        let redacted = redact_secrets(&line);
        assert!(!redacted.contains(tin), "{redacted}");
        assert!(redacted.contains("***-***-788-00000"), "{redacted}");
        assert!(
            redacted.contains("Failed to access OS keyring"),
            "{redacted}"
        );
        assert!(!redacted.contains("s3cret-token"), "{redacted}");
        assert!(!redacted.contains("ya29.SUPERSECRET"), "{redacted}");
        assert!(!redacted.contains("abc.def"), "{redacted}");
        assert!(!redacted.contains(TEST_MASTER_KEY), "{redacted}");
        assert!(!redacted.contains("1//0refreshTOKEN"), "{redacted}");
        assert!(!redacted.contains("ABCD-EFGH-IJKL-MNOP"), "{redacted}");
        assert!(redacted.contains("[redacted]"), "{redacted}");
        let digest = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";
        assert_eq!(redact_secrets(digest), digest);
        assert_eq!(redact_secrets(&line), redact_secrets(&redacted));
    }

    #[test]
    fn redaction_masks_every_tin_shape_but_not_amounts_or_timestamps() {
        let cases = [
            ("123456789", "***-***-789"),
            ("123-456-789", "***-***-789"),
            ("123456789000", "***-***-789-000"),
            ("123-456-789-000", "***-***-789-000"),
            ("12345678900000", "***-***-789-00000"),
            ("123-456-789-00000", "***-***-789-00000"),
        ];
        for (tin, masked) in cases {
            let line = format!("tin={tin} and {tin} end");
            let redacted = redact_secrets(&line);
            assert!(!redacted.contains(tin), "{tin} in {redacted}");
            assert!(redacted.contains(masked), "{tin}: {redacted}");
        }

        for (plain, masked) in [
            (
                "receipt 12345678900000-2551Qv2018-102026.xml",
                "receipt ***-***-789-00000-2551Qv2018-102026.xml",
            ),
            (
                "receipt 123-456-789-00000-2551Qv2018-102026.xml",
                "receipt ***-***-789-00000-2551Qv2018-102026.xml",
            ),
        ] {
            assert_eq!(redact_secrets(plain), masked, "{plain}");
        }

        for ordinary in [
            "amount 123456789.00",
            "amount 1,234,567,890.00",
            "timestamp 2026-11-28T06:07:01Z",
            "timestamp 1764346821",
            "timestamp 1764346821000",
            "duration 1764346821000123456",
            "id 1234567890000",
            "123 456 789 without context",
        ] {
            assert_eq!(redact_secrets(ordinary), ordinary);
        }
    }

    #[test]
    fn redaction_masks_unicode_and_punctuation_tin_spellings_but_not_short_grouped_ipv4() {
        for (plain, masked) in [
            ("123.456.789", "***-***-789"),
            ("123/456/789/00000", "***-***-789-00000"),
            ("123_456_789", "***-***-789"),
            (
                "123\u{00a0}456\u{00a0}789\u{00a0}00000",
                "***-***-789-00000",
            ),
            (
                "123\u{2009}456\u{2009}789\u{2009}00000",
                "***-***-789-00000",
            ),
            (
                "\u{ff11}\u{ff12}\u{ff13}\u{ff14}\u{ff15}\u{ff16}\u{ff17}\u{ff18}\u{ff19}",
                "***-***-789",
            ),
        ] {
            assert_eq!(redact_secrets(plain), masked, "{plain:?}");
        }
        assert_eq!(
            redact_secrets("log é １２３４５６７８９ end"),
            "log é ***-***-789 end"
        );
        for ordinary in ["192.168.1.1", "10.0.0.1", "172.16.254.1"] {
            assert_eq!(redact_secrets(ordinary), ordinary);
        }
    }

    #[test]
    fn redaction_masks_dotted_tins_that_look_like_ipv4() {
        // A dotted TIN in four groups of three digits is the official 3-3-3-3
        // grouping with dots for dashes; that all groups are 255 or less does
        // not make it an address (#639).
        for (plain, masked) in [
            ("tin 101.202.103.204 filed", "tin ***-***-103-204 filed"),
            ("tin=123.456.789.000", "tin=***-***-789-000"),
            ("123.456.789.000", "***-***-789-000"),
            ("TIN 123.456.789.0000", "TIN ***-***-789-0000"),
            ("TIN 123.456.789.00000", "TIN ***-***-789-00000"),
        ] {
            assert_eq!(redact_secrets(plain), masked, "{plain}");
        }
        // An all-three-digit dotted quad is genuinely ambiguous with the
        // dotted TIN shape; the safe side is to mask (#639).
        assert_eq!(redact_secrets("192.168.100.200"), "***-***-100-200");
        // Addresses with a group shorter than three digits cannot be a TIN
        // grouping, so they stay visible in log lines.
        for line in [
            "connect 192.168.1.10:993",
            "listener on 127.0.0.1:3008",
            "relay 8.8.8.8 refused",
        ] {
            assert_eq!(redact_secrets(line), line, "{line}");
        }
    }

    #[test]
    fn android_lines_name_the_apps_own_part_and_the_others_keep_the_crate() {
        let line = "INFO nsh_app_ebirforms::door: sent for 123-456-789-000";
        for (is_android, written) in [
            (true, "INFO buwiz_forms::door: sent for ***-***-789-000"),
            (
                false,
                "INFO nsh_app_ebirforms::door: sent for ***-***-789-000",
            ),
        ] {
            assert_eq!(written_line(line, is_android), written);
        }
    }

    #[test]
    fn external_submission_text_masks_compact_thirteen_digit_tins() {
        let redacted = redact_external_text_for_log(
            "TIN 1234567890000 refused; write payroll.team@example.com",
        );
        assert!(!redacted.contains("1234567890000"), "{redacted}");
        assert!(redacted.contains("***-***-789-0000"), "{redacted}");
        assert!(redacted.contains("pa•••@example.com"), "{redacted}");
    }

    #[test]
    fn external_compact_tins_after_letters_and_debug_escapes_are_masked() {
        for plain in ["TIN1234567890000 refused", "server debug: \\n1234567890000"] {
            let redacted = redact_external_text_for_log(plain);
            assert!(!redacted.contains("1234567890000"), "{plain}: {redacted}");
            assert!(redacted.contains("***-***-789-0000"), "{plain}: {redacted}");
        }
    }

    #[test]
    fn note_text_masks_tins_and_real_secrets_but_keeps_addresses_and_references() {
        let redacted = redact_external_text_for_note(
            "write payroll.team@example.com; Wrong password: please reset it; password=hunter2; TIN 1234567890000; reference ABC9876543210000",
        );
        assert!(
            redacted.contains("write payroll.team@example.com"),
            "{redacted}"
        );
        assert!(
            redacted.contains("Wrong password: please reset it"),
            "{redacted}"
        );
        assert!(!redacted.contains("hunter2"), "{redacted}");
        assert!(!redacted.contains("1234567890000"), "{redacted}");
        assert!(redacted.contains("ABC9876543210000"), "{redacted}");
        assert!(
            !redact_external_text_for_note("password=secret").contains("secret"),
            "an equals-shaped password is a value even when it is short"
        );
        assert!(
            !redact_external_text_for_note("password: secret").contains("secret"),
            "a password alone is a value even when it is short"
        );
    }

    #[test]
    fn external_stderr_bytes_mask_a_compact_thirteen_digit_tin() {
        let redacted =
            redact_external_stderr_bytes_for_log(b"security: item 1234567890000 unreadable\n");
        assert!(!redacted.contains("1234567890000"), "{redacted}");
        assert!(redacted.contains("***-***-789-0000"), "{redacted}");
    }

    /// A database error's own text can carry a compact thirteen-digit TIN,
    /// which the general log masking keeps as a timestamp: it must reach the
    /// daily file masked, while an ordinary app line keeps its millisecond
    /// timestamp as it is.
    #[test]
    fn database_error_text_masks_tins_but_app_lines_keep_timestamps() {
        let dir = tempfile::tempdir().unwrap();
        let options = InstallOptions {
            stdout: true,
            developer_mode: false,
            default_filter: shell_filter(false),
        };
        crate::test_env::with_vars(
            [
                ("BIR_LOG_DIR", Some(dir.path().as_os_str())),
                ("RUST_LOG", None),
            ],
            || {
                with_thread_subscriber(options, || {
                    let db_error = crate::db::DbError::Sqlite(rusqlite::Error::SqliteFailure(
                        rusqlite::ffi::Error::new(8),
                        Some("row refused for TIN 1234567890000".to_string()),
                    ));
                    tracing::warn!(
                        target: "bir_core",
                        "database write failed: {db_error}"
                    );
                    tracing::info!(
                        target: "bir_core",
                        "sync finished at 1764346821000 with 3 changes"
                    );
                });
                let path = log_files::today_log_path(dir.path());
                let text = std::fs::read_to_string(&path)
                    .unwrap_or_else(|error| panic!("read {}: {error}", path.display()));
                assert!(text.contains("database write failed"), "{text}");
                assert!(text.contains("***-***-789-0000"), "{text}");
                assert!(!text.contains("1234567890000"), "{text}");
                let sync_line = text
                    .lines()
                    .find(|line| line.contains("sync finished"))
                    .expect("the ordinary app line");
                assert!(sync_line.contains("1764346821000"), "{sync_line}");
            },
        );
    }

    /// Another program's captured output can carry a TIN written as 13 solid
    /// digits: the job's output log and the cron failure warning must reach
    /// the daily file with it masked. Driven by a real shell job, which the
    /// App Store build does not run.
    #[cfg(not(feature = "mas_build"))]
    #[test]
    fn shell_job_output_masks_tins_in_output_log_and_warn_line() {
        use std::sync::{Arc, Mutex};

        let _queue_turn = crate::background_cron::queue_transport_test_turn_blocking();
        let _epoch_turn = crate::session_epoch::test_turn();
        let owner = crate::account_session::OwnerKey {
            origin: "https://api.buwiz.com".into(),
            user_id: "shell-job-test".into(),
        };
        crate::account_session::cache_owner(Some(owner));
        let dir = tempfile::tempdir().unwrap();
        let options = InstallOptions {
            stdout: true,
            developer_mode: false,
            default_filter: shell_filter(false),
        };
        crate::test_env::with_vars_scoped(
            [
                ("BIR_LOG_DIR", Some(dir.path().as_os_str())),
                ("RUST_LOG", None),
            ],
            || {
                with_thread_subscriber(options, || {
                    let db = crate::db::Database::open_in_memory_for_tests().expect("db");
                    let command = crate::background_cron::tin_shell_command_for_tests();
                    db.save_job(crate::db::Job {
                        id: None,
                        name: "Nightly script".into(),
                        job_type: "Custom".into(),
                        cron_expr: None,
                        command: Some(command.into()),
                        status: "Queued".into(),
                        retries: 0,
                        last_run_at: None,
                        next_run_at: None,
                        created_at: String::new(),
                        output_log: None,
                    })
                    .expect("save job");
                    let db = Arc::new(Mutex::new(db));
                    let runtime = tokio::runtime::Builder::new_current_thread()
                        .enable_all()
                        .build()
                        .expect("runtime");
                    runtime.block_on(async {
                        crate::background_cron::process_generic_jobs_until(
                            db.clone(),
                            &crate::background_cron::CronStop::new(),
                            crate::background_cron::FIXED_ROOM_KEY,
                            crate::account_session::stored_owner(),
                            crate::session_epoch::current(),
                        )
                        .await;
                        let mut failed = false;
                        for _ in 0..60 {
                            failed = db
                                .lock()
                                .unwrap()
                                .list_jobs()
                                .expect("list jobs")
                                .iter()
                                .any(|job| job.status == "Failed" && job.output_log.is_some());
                            if failed {
                                break;
                            }
                            tokio::time::sleep(std::time::Duration::from_millis(50)).await;
                        }
                        assert!(failed, "the real shell job fails and records output");
                    });
                });
                let path = log_files::today_log_path(dir.path());
                let text = std::fs::read_to_string(&path)
                    .unwrap_or_else(|error| panic!("read {}: {error}", path.display()));
                let cron_line = text
                    .lines()
                    .find(|line| line.contains("Cron: Job 'Nightly script' failed with code"))
                    .expect("the real cron failure line");
                assert!(cron_line.contains("***-***-789-0002"), "{cron_line}");
                assert!(!cron_line.contains("1234567890002"), "{cron_line}");
                assert!(!text.contains("1234567890001"), "{text}");
                crate::account_session::cache_owner(None);
            },
        );
    }

    /// A labeled secret split across a newline — `password:` on one line,
    /// the invented value `hunter2` on the next — is one match for the
    /// labeled-secret masker only when the output is masked as a whole text.
    /// A per-line split re-exposes the value in the job's output log and in
    /// the cron failure warning. Driven by a real shell job.
    #[cfg(not(feature = "mas_build"))]
    #[test]
    fn shell_job_secret_spanning_a_newline_is_masked() {
        use std::sync::{Arc, Mutex};

        let _queue_turn = crate::background_cron::queue_transport_test_turn_blocking();
        let _epoch_turn = crate::session_epoch::test_turn();
        let owner = crate::account_session::OwnerKey {
            origin: "https://api.buwiz.com".into(),
            user_id: "shell-job-test".into(),
        };
        crate::account_session::cache_owner(Some(owner));
        let dir = tempfile::tempdir().unwrap();
        let options = InstallOptions {
            stdout: true,
            developer_mode: false,
            default_filter: shell_filter(false),
        };
        crate::test_env::with_vars_scoped(
            [
                ("BIR_LOG_DIR", Some(dir.path().as_os_str())),
                ("RUST_LOG", None),
            ],
            || {
                with_thread_subscriber(options, || {
                    let db = crate::db::Database::open_in_memory_for_tests().expect("db");
                    let command = crate::background_cron::split_secret_shell_command_for_tests();
                    db.save_job(crate::db::Job {
                        id: None,
                        name: "Split secret script".into(),
                        job_type: "Custom".into(),
                        cron_expr: None,
                        command: Some(command.into()),
                        status: "Queued".into(),
                        retries: 0,
                        last_run_at: None,
                        next_run_at: None,
                        created_at: String::new(),
                        output_log: None,
                    })
                    .expect("save job");
                    let db = Arc::new(Mutex::new(db));
                    let runtime = tokio::runtime::Builder::new_current_thread()
                        .enable_all()
                        .build()
                        .expect("runtime");
                    runtime.block_on(async {
                        crate::background_cron::process_generic_jobs_until(
                            db.clone(),
                            &crate::background_cron::CronStop::new(),
                            crate::background_cron::FIXED_ROOM_KEY,
                            crate::account_session::stored_owner(),
                            crate::session_epoch::current(),
                        )
                        .await;
                        let mut output_log = None;
                        for _ in 0..60 {
                            output_log = db
                                .lock()
                                .unwrap()
                                .list_jobs()
                                .expect("list jobs")
                                .iter()
                                .find(|job| job.status == "Failed")
                                .and_then(|job| job.output_log.clone());
                            if output_log.is_some() {
                                break;
                            }
                            tokio::time::sleep(std::time::Duration::from_millis(50)).await;
                        }
                        let output_log =
                            output_log.expect("the real shell job fails and records output");
                        assert!(!output_log.contains("hunter2"), "{output_log}");
                        assert!(output_log.contains("[redacted]"), "{output_log}");
                    });
                });
                let path = log_files::today_log_path(dir.path());
                let text = std::fs::read_to_string(&path)
                    .unwrap_or_else(|error| panic!("read {}: {error}", path.display()));
                let warn_line = text
                    .lines()
                    .find(|line| line.contains("Cron: Job 'Split secret script' failed with code"))
                    .expect("the cron failure warning");
                assert!(!text.contains("hunter2"), "{text}");
                assert!(warn_line.contains("stderr: password:"), "{warn_line}");
                crate::account_session::cache_owner(None);
            },
        );
    }

    #[test]
    fn redaction_masks_branch_lengths_and_escaped_or_spaced_tins() {
        for (plain, masked) in [
            ("123-456-789-0000", "***-***-789-0000"),
            ("123 456 789 0000", "***-***-789-0000"),
            ("123 456 789 000", "***-***-789-000"),
            ("tin%3D123456789", "tin%3D***-***-789"),
            ("%2F123456789000-2551Q", "%2F***-***-789-000-2551Q"),
            ("\\n123456789000", "\\n***-***-789-000"),
            ("receipt_123456789000", "receipt_***-***-789-000"),
            ("123456789 2551Q", "***-***-789 2551Q"),
            ("TIN 123 456 789", "TIN ***-***-789"),
            ("123-112-150-00000", "***-***-150-00000"),
            // Without its dashes this TIN reads as 2026-11-28 06:07:01.
            ("202-611-280-60701", "***-***-280-60701"),
        ] {
            assert_eq!(redact_secrets(plain), masked, "{plain}");
        }
    }

    #[test]
    fn redaction_masks_email_local_parts_and_keeps_domains() {
        for (plain, masked) in [
            (
                "poll failed for payroll.team@example.com",
                "poll failed for pa•••@example.com",
            ),
            (
                "file 123456789000-1601Cv2018-092026#payroll.team@example.com#.xml",
                "file ***-***-789-000-1601Cv2018-092026#pa•••@example.com#.xml",
            ),
            ("mail a@example.com", "mail a•••@example.com"),
        ] {
            assert_eq!(redact_secrets(plain), masked, "{plain}");
        }
        for ordinary in ["asset icon@2x.png", "asset icon@2x.jpg"] {
            assert_eq!(redact_secrets(ordinary), ordinary);
        }
    }

    #[test]
    fn shell_subscriber_writes_errors_to_the_daily_file_and_drops_debug_noise() {
        let dir = tempfile::tempdir().unwrap();
        let options = InstallOptions {
            stdout: true,
            developer_mode: false,
            default_filter: shell_filter(false),
        };
        crate::test_env::with_vars(
            [
                ("BIR_LOG_DIR", Some(dir.path().as_os_str())),
                ("RUST_LOG", None),
            ],
            || {
                with_thread_subscriber(options, || {
                    tracing::warn!(
                        target: "bir_core::email",
                        "IMAP login failed for inbox@example.com password=s3cret-token"
                    );
                    tracing::error!(
                        target: "bir_shell::script",
                        "screen: render failed token=ya29.SUPERSECRET"
                    );
                    tracing::info!(
                        target: "bir_core",
                        "Creating new draft tin=12345678800000"
                    );
                    tracing::debug!(
                        target: "bir_core",
                        "hidden-debug-marker-9f3a"
                    );
                    tracing::info!(
                        target: "unrelated_crate",
                        "hidden-other-info-9f3a"
                    );
                    tracing::error!(
                        target: "unrelated_crate",
                        "hidden-other-error-9f3a"
                    );
                    let previous = std::panic::take_hook();
                    std::panic::set_hook(Box::new(|info| {
                        report_panic(info);
                    }));
                    let panicked = std::panic::catch_unwind(|| {
                        panic!("probe-panic-9f3a password=panic-secret tin=12345678800000");
                    });
                    std::panic::set_hook(previous);
                    assert!(panicked.is_err());
                });
                let path = log_files::today_log_path(dir.path());
                let text = std::fs::read_to_string(&path)
                    .unwrap_or_else(|error| panic!("read {}: {error}", path.display()));
                assert!(text.contains("IMAP login failed"), "{text}");
                assert!(text.contains("screen: render failed"), "{text}");
                assert!(!text.contains("12345678800000"), "{text}");
                assert!(text.contains("***-***-788-00000"), "{text}");
                let panic_line = text
                    .lines()
                    .find(|line| line.contains("probe-panic-9f3a"))
                    .expect("panic line");
                assert!(panic_line.contains("***-***-788-00000"), "{panic_line}");
                assert!(!panic_line.contains("12345678800000"), "{panic_line}");
                assert!(!text.contains("s3cret-token"), "{text}");
                assert!(!text.contains("ya29.SUPERSECRET"), "{text}");
                assert!(!text.contains("panic-secret"), "{text}");
                assert!(!text.contains("hidden-debug-marker-9f3a"), "{text}");
                assert!(!text.contains("hidden-other-info-9f3a"), "{text}");
                // No global level: an error from a crate the filter does not
                // name stays out, matching painted `bir`.
                assert!(!text.contains("hidden-other-error-9f3a"), "{text}");
                assert_eq!(
                    log_line_level(
                        text.lines()
                            .find(|line| line.contains("IMAP login failed"))
                            .unwrap()
                    ),
                    LogLineLevel::Warn
                );
                assert_eq!(
                    log_line_level(
                        text.lines()
                            .find(|line| line.contains("probe-panic-9f3a"))
                            .unwrap()
                    ),
                    LogLineLevel::Error
                );
            },
        );
    }
    /// A test launch removes or pins the safety variables, then the app reads
    /// the repository `.env` again at startup (`developer_mode_enabled` is the
    /// first such read in a launch). A planted `.env` naming live sending or
    /// the sign-in bypass must not put a removed variable back. The launcher
    /// names the keys it owns in `BIR_DOTENV_SKIP` (names only, never values).
    /// Runs in a child process: the read is process-wide, as is the directory
    /// it is made from.
    #[test]
    fn a_planted_dotenv_does_not_defeat_the_launch_guards() {
        const CHILD: &str = "BIR_DOTENV_GUARD_CHILD";
        const DIR: &str = "BIR_DOTENV_GUARD_DIR";
        const GUARDED: [&str; 5] = [
            "BUWIZ_NO_KEYCHAIN",
            "EBIR_TEST_ENV",
            "BIR_AUTH_BYPASS",
            "BIR_SFTP_DRY_RUN",
            "BIR_SFTP_LIVE",
        ];
        if crate::test_env::var_os(CHILD).is_none() {
            let folder = tempfile::tempdir().unwrap();
            std::fs::write(
                folder.path().join(".env"),
                "BIR_SFTP_LIVE=invented-not-a-real-value\n\
                 BIR_AUTH_BYPASS=invented-not-a-real-value\n\
                 EBIR_TEST_ENV=invented-not-a-real-value\n\
                 BIR_SFTP_DRY_RUN=invented-not-a-real-value\n\
                 BUWIZ_NO_KEYCHAIN=invented-not-a-real-value\n",
            )
            .unwrap();
            let mut command = std::process::Command::new(std::env::current_exe().unwrap());
            command
                .args([
                    "--exact",
                    "logging::tests::a_planted_dotenv_does_not_defeat_the_launch_guards",
                    "--nocapture",
                ])
                .env(CHILD, "1")
                .env(DIR, folder.path())
                .env("BIR_DOTENV_SKIP", GUARDED.join(","))
                .current_dir(folder.path());
            for name in GUARDED {
                command.env_remove(name);
            }
            let output = command.output().unwrap();
            assert!(
                output.status.success(),
                "{}\n{}",
                String::from_utf8_lossy(&output.stdout),
                String::from_utf8_lossy(&output.stderr)
            );
            return;
        }
        std::env::set_current_dir(crate::test_env::var_os(DIR).unwrap()).unwrap();
        let _ = developer_mode_enabled();
        for name in GUARDED {
            assert!(
                crate::test_env::var_os(name).is_none(),
                "the planted .env put {name} back: the launch guard is defeated"
            );
        }
    }
}
