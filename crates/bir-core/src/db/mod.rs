//! SQLite database for taxpayer data.
//!
//! Stores profiles, form data, submission history.
//!
//! The app ships plain SQLite: no key and no keychain. A file that is not plain
//! SQLite is refused and left in place (see [`database_file_kind`]).
//!
//! This module is split into domain-specific sub-modules:
//! - `profiles` — Taxpayer profile CRUD
//! - `jobs` — Background job queue
//! - `submissions` — Tax form submissions
//! - `drafts` — Form draft lifecycle
//! - `receipts` — Submission receipt tracking
//! - `notices` — BIR notices, announcements, deadlines, penalties

mod alerts;
mod amendment_snapshots;
pub use alerts::{AlertAction, AlertRecordOutcome, AlertSeverity, AppAlert, kinds as alert_kinds};
pub use amendment_snapshots::{AmendmentSnapshot, SnapshotPayloadSource};
mod confirmations;
pub use confirmations::{AccountConfirmation, AccountConfirmationFeedState, SubmittedRelayDraft};
pub(crate) mod drafts;
pub use drafts::{
    ABANDONED_CLAIM_RELEASE_REASON, AbandonedClaimRelease, Claim1601CSubmissionResult,
    Claim2551QSubmissionResult, abandoned_claim_audit,
};
mod form_rule_state;
pub use form_rule_state::{FormFinalCopy, FormRuleIdentity, FormRuleState, FormRuleStateError};
mod forms_set;
mod google_calendar;
mod inbox_oauth;
mod jobs;
mod legacy_amendment;
mod legacy_filed_returns;
mod mail;
pub use mail::{AccountMail, MailContents, ReturnWithoutLetter};
mod migrations;
mod notices;
mod previous_return;
pub use previous_return::PreviousReturn;
mod profiles;
mod providers;
mod queueable;
mod reader;
pub(crate) mod receipts;
mod setups;
pub use queueable::{
    AmendmentBase, ClaimQueueableResult, ReceiptQuestion, ReceiptQuestionReturn,
    RevertedForAmendment, SameSale,
};
pub use receipts::{ReceiptConfirmationOutcome, ReceiptMailBodyReadState};
pub use setups::SetupApplied;
mod submissions;
pub(crate) mod taxpayers;
#[cfg(test)]
mod year_facts_tests;
pub use inbox_oauth::{InboxOAuthPersistResult, InboxOAuthTokens};
pub use legacy_filed_returns::{LegacyFiledReturn, LegacyFiledReturnSummary};
pub use submissions::SubmissionSummary;
pub use taxpayers::{BulkCopyReport, MissingFormPolicy, TemplateConflictPolicy};

use rusqlite::{Connection, ErrorCode, OpenFlags, params};
use std::fs::{File, OpenOptions};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
#[cfg(feature = "sqlcipher")]
use tracing::info;

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub use google_calendar::{
    CalendarEventLink, PostCommitRefreshStatus, PostCommitWrite, ProfileCalendarLink,
};

// =========================================================================
// Data types
// =========================================================================

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Job {
    pub id: Option<i64>,
    pub name: String,
    pub job_type: String, // "System" or "Custom"
    pub cron_expr: Option<String>,
    pub command: Option<String>,
    pub status: String,
    pub retries: i64,
    pub last_run_at: Option<String>,
    pub next_run_at: Option<String>,
    pub created_at: String,
    pub output_log: Option<String>,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct Submission {
    pub id: Option<i64>,
    pub tin: String,
    pub form_type: String,
    pub period: String,
    pub status: String,
    pub form_data: BTreeMap<String, String>,
    pub submitted_at: Option<String>,
    pub filename: Option<String>,
    pub created_at: Option<String>,
    pub updated_at: Option<String>,
}
impl_pii_format!(Submission, tin, form_data, filename);

#[derive(Clone, Serialize, Deserialize)]
pub struct SubmissionReceipt {
    pub id: Option<i64>,
    pub filename: String,
    pub tin: String,
    pub form_type: String,
    pub period: String,
    pub received_date: String,
    pub received_time: String,
    pub source_from: Option<String>,
    pub raw_text: String,
    pub raw_html: Option<String>,
    /// The confirmation email's own `Date` header (RFC 3339), when known.
    pub email_received_at: Option<String>,
    /// Sender-authentication evidence read from the receiving provider's own
    /// Authentication-Results header. `None` is a pre-v28 row, not a pass.
    pub authentication: Option<crate::receipt_auth::ReceiptAuthenticationVerdict>,
    pub created_at: Option<String>,
}
impl_pii_format!(SubmissionReceipt, filename, tin; id, form_type, period, received_date, received_time, email_received_at, created_at);

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TaxDeadline {
    pub id: Option<i64>,
    pub form_type: String,
    pub due_date: String,
    pub description: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Announcement {
    pub id: Option<i64>,
    pub source: String,
    pub title: String,
    pub content: String,
    pub published_at: String,
    pub read_status: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BirNotice {
    pub id: Option<i64>,
    pub external_id: String,
    pub source: String,
    pub source_kind: NoticeSourceKind,
    pub source_url: Option<String>,
    pub title: String,
    pub body: String,
    pub notice_type: NoticeType,
    pub rdo_code: Option<String>,
    pub form_code: Option<String>,
    pub deadline: Option<String>, // NaiveDate format YYYY-MM-DD
    pub image_url: Option<String>,
    pub posted_at: Option<String>,
    pub fetched_at: String,
    pub raw_json: Option<String>,
    pub read_status: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub enum NoticeSourceKind {
    BirCms,
    Rss,
    Manual,
    FacebookGraph,
}

impl NoticeSourceKind {
    pub fn as_str(&self) -> &'static str {
        match self {
            NoticeSourceKind::BirCms => "BirCms",
            NoticeSourceKind::Rss => "Rss",
            NoticeSourceKind::Manual => "Manual",
            NoticeSourceKind::FacebookGraph => "FacebookGraph",
        }
    }

    pub fn from_string(s: &str) -> Self {
        match s {
            "BirCms" => NoticeSourceKind::BirCms,
            "Manual" => NoticeSourceKind::Manual,
            "FacebookGraph" => NoticeSourceKind::FacebookGraph,
            "Rss" => NoticeSourceKind::Rss,
            unknown => {
                tracing::warn!("Unknown NoticeSourceKind '{}', defaulting to Rss", unknown);
                NoticeSourceKind::Rss
            }
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub enum NoticeType {
    EbirFormsVersion,
    Deadline,
    TaxCalendar,
    RdoAdvisory,
    SystemAdvisory,
    General,
}

impl NoticeType {
    pub fn as_str(&self) -> &'static str {
        match self {
            NoticeType::EbirFormsVersion => "EbirFormsVersion",
            NoticeType::Deadline => "Deadline",
            NoticeType::TaxCalendar => "TaxCalendar",
            NoticeType::RdoAdvisory => "RdoAdvisory",
            NoticeType::SystemAdvisory => "SystemAdvisory",
            NoticeType::General => "General",
        }
    }

    pub fn from_string(s: &str) -> Self {
        match s {
            "EbirFormsVersion" => NoticeType::EbirFormsVersion,
            "Deadline" => NoticeType::Deadline,
            "TaxCalendar" => NoticeType::TaxCalendar,
            "RdoAdvisory" => NoticeType::RdoAdvisory,
            "SystemAdvisory" => NoticeType::SystemAdvisory,
            _ => NoticeType::General,
        }
    }
}

#[derive(Clone, Serialize, Deserialize)]
pub struct PenaltyCache {
    pub id: Option<i64>,
    pub tin: String,
    pub form_type: String,
    pub period: String,
    pub penalty_amount: f64,
    pub reason: String,
    pub is_high_risk: bool,
    pub calculated_at: String,
}
impl_pii_format!(PenaltyCache, tin, reason);

// =========================================================================
// Error type
// =========================================================================

/// `security(1)` exit code for "the specified item could not be found".
///
/// macOS-only: the `security` CLI, and the read-then-create dance this guards,
/// exist only on that platform.
#[cfg(target_os = "macos")]
const SECURITY_ERR_ITEM_NOT_FOUND: i32 = 44;

/// Keychain service and account of the SQLCipher master key. Unchanged since
/// the first release: existing installs find their key under these names.
#[cfg(all(feature = "sqlcipher", target_os = "macos", not(test)))]
const MASTER_KEY_SERVICE: &str = "com.ebir.rust";
#[cfg(all(feature = "sqlcipher", target_os = "macos", not(test)))]
const MASTER_KEY_ACCOUNT: &str = "sqlcipher_master_key";

/// The database key of unit tests and of `EBIR_TEST_ENV` runs. Not a secret.
#[cfg(feature = "sqlcipher")]
const TEST_MASTER_KEY_HEX: &str =
    "0000000000000000000000000000000000000000000000000000000000000000";

/// Where the master key comes from, decided by the environment alone.
#[cfg(feature = "sqlcipher")]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum MasterKeyPlan {
    /// `EBIR_TEST_ENV`: the fixed test key, no OS call.
    TestKey,
    /// `BUWIZ_NO_KEYCHAIN=1` and no test env: an error, no OS call, no key.
    KeychainOff,
    /// Ask the OS credential store.
    OsStore,
}

/// The plan the environment dictates now. The test key only under
/// [`test_environment`] (`1`, `true`, `yes`, `on`): `EBIR_TEST_ENV=0`, `false`
/// or empty is not a test run, and keying the real database with the public
/// test key would fail to open it (`NotADatabase`), which
/// [`Database::open_or_recreate`] refuses without renaming the file.
#[cfg(feature = "sqlcipher")]
fn master_key_plan_from_environment() -> MasterKeyPlan {
    master_key_plan(test_environment(), crate::platform::keychain_disabled())
}

/// The plan [`Database::open_or_recreate`] uses for the wrong-file wording:
/// the one that keyed the open. bir-core's own unit tests key every database
/// with the test key whatever the environment (`get_or_create_master_key`
/// under `cfg(test)`), so they judge it as a store key; the integration test
/// (`tests/test_key_never_quarantines_test.rs`, the non-test library) covers
/// this wiring.
#[cfg(feature = "sqlcipher")]
fn key_plan_for_error() -> MasterKeyPlan {
    #[cfg(test)]
    return MasterKeyPlan::OsStore;
    #[cfg(not(test))]
    return master_key_plan_from_environment();
}

#[cfg(feature = "sqlcipher")]
fn master_key_plan(test_env: bool, keychain_off: bool) -> MasterKeyPlan {
    if test_env {
        MasterKeyPlan::TestKey
    } else if keychain_off {
        MasterKeyPlan::KeychainOff
    } else {
        MasterKeyPlan::OsStore
    }
}

/// How long a connection waits for a lock before SQLite answers "busy".
const BUSY_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(5);

/// How long [`Database::checkpoint`] keeps trying while readers hold the log.
const CHECKPOINT_PATIENCE: std::time::Duration = std::time::Duration::from_secs(2);

/// `PRAGMA wal_checkpoint(TRUNCATE)` until every page of the log is in the
/// main file and the log is emptied, for at most [`CHECKPOINT_PATIENCE`].
///
/// SQLite does not report a checkpoint that readers kept from finishing as an
/// error: it answers one row `(busy, log, checkpointed)`, so the row is read.
/// Done is `busy = 0` and `log = checkpointed` (both 0 after a truncate, both
/// -1 for a database that is not in WAL mode). The connection's own busy
/// handler is off while this polls, so the wait is this one bound and not
/// [`BUSY_TIMEOUT`] per try.
fn checkpoint_connection(conn: &Connection) -> Result<(), DbError> {
    conn.busy_timeout(std::time::Duration::ZERO)?;
    let deadline = std::time::Instant::now() + CHECKPOINT_PATIENCE;
    let outcome = loop {
        let answer = conn.query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |row| {
            Ok((
                row.get::<_, i64>(0)?,
                row.get::<_, i64>(1)?,
                row.get::<_, i64>(2)?,
            ))
        });
        let unfinished = match answer {
            Ok((0, log, checkpointed)) if log == checkpointed => break Ok(()),
            Ok((_, log, checkpointed)) => {
                format!("{checkpointed} of {log} log pages reached the file")
            }
            Err(rusqlite::Error::SqliteFailure(failure, _))
                if matches!(
                    failure.code,
                    ErrorCode::DatabaseBusy | ErrorCode::DatabaseLocked
                ) =>
            {
                "the log is locked".to_string()
            }
            Err(error) => break Err(DbError::Sqlite(error)),
        };
        if std::time::Instant::now() >= deadline {
            break Err(DbError::InUseElsewhere(format!(
                "{unfinished} after {} s",
                CHECKPOINT_PATIENCE.as_secs()
            )));
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    };
    conn.busy_timeout(BUSY_TIMEOUT)?;
    outcome
}

/// The first 16 bytes of every plain (unencrypted) SQLite file.
pub const SQLITE_PLAIN_HEADER: &[u8; 16] = b"SQLite format 3\0";

/// What the first bytes of a database file say it is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DatabaseFileKind {
    /// No file, or an empty one: SQLite starts a new database in it.
    Absent,
    /// Starts with [`SQLITE_PLAIN_HEADER`]: a plain SQLite database.
    PlainSqlite,
    /// Anything else: an encrypted database, or not a database at all.
    Other,
}

/// Classify the file at `path` by its header. Reads at most 16 bytes; never
/// writes, renames or opens it as a database.
pub fn database_file_kind(path: &Path) -> Result<DatabaseFileKind, DbError> {
    let mut file = match File::open(path) {
        Ok(file) => file,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            return Ok(DatabaseFileKind::Absent);
        }
        Err(error) => return Err(DbError::Io(error)),
    };
    let mut head = [0u8; 16];
    let mut filled = 0;
    while filled < head.len() {
        let read = file.read(&mut head[filled..])?;
        if read == 0 {
            break;
        }
        filled += read;
    }
    Ok(match filled {
        0 => DatabaseFileKind::Absent,
        16 if &head == SQLITE_PLAIN_HEADER => DatabaseFileKind::PlainSqlite,
        _ => DatabaseFileKind::Other,
    })
}

/// Refuse, before anything is keyed, renamed or created, a file this build
/// cannot open: not plain SQLite in the plain build, plain SQLite in the
/// SQLCipher build. The file is left exactly where and as it is.
pub(crate) fn ensure_openable_file(path: &Path) -> Result<(), DbError> {
    match database_file_kind(path)? {
        DatabaseFileKind::Other if !cfg!(feature = "sqlcipher") => {
            Err(DbError::NotPlainSqlite(path.to_path_buf()))
        }
        DatabaseFileKind::PlainSqlite if cfg!(feature = "sqlcipher") => {
            Err(DbError::NotEncrypted(path.to_path_buf()))
        }
        _ => Ok(()),
    }
}

/// The error for a file SQLite reports as "not a database" once opened.
pub(crate) fn wrong_format_error(path: &Path) -> DbError {
    if cfg!(feature = "sqlcipher") {
        DbError::Encryption
    } else {
        DbError::NotPlainSqlite(path.to_path_buf())
    }
}

/// Whether a failed keychain read means the master key is genuinely absent.
///
/// This single predicate is what stands between a first run and destroying an
/// existing database. `security find-generic-password` fails for several
/// reasons, and only one of them means "no key here":
///
/// - exit 44 - the item is not in the keychain. First run; safe to create one.
/// - anything else - authorization denied, keychain locked, `securityd`
///   unavailable, killed by a signal. A key may well exist and simply not be
///   readable at this moment. Generating a replacement would overwrite it and
///   leave the encrypted database unopenable forever.
///
/// Defaults to `false` for `None` (terminated by a signal), because an unknown
/// failure must never be read as "absent".
#[cfg(target_os = "macos")]
pub(crate) fn keychain_miss_is_genuine(exit_code: Option<i32>) -> bool {
    exit_code == Some(SECURITY_ERR_ITEM_NOT_FOUND)
}

#[derive(thiserror::Error, Debug)]
pub enum DbError {
    // SQLite and the keychain CLI write their own error text, which can carry
    // a TIN written as 13 solid digits; the general log masking keeps that
    // shape as a timestamp. Their display text is TIN-aware masked wherever
    // it surfaces, so a log call cannot leak it.
    #[error(
        "Database error: {}",
        crate::logging::redact_external_text_for_log(.0.to_string().as_str())
    )]
    Sqlite(#[from] rusqlite::Error),
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("Keychain error: {0}")]
    #[cfg(not(target_os = "android"))]
    Keychain(#[from] keyring::Error),
    #[error("Serialization error: {0}")]
    Serialization(#[from] serde_json::Error),
    #[error("Encryption key invalid or database corrupted")]
    Encryption,
    /// Plain-SQLite build: the file's header is not "SQLite format 3". It may
    /// be an encrypted database of the old app. It is never renamed.
    #[error(
        "The database file {} is not a plain SQLite database (it may be encrypted or damaged). \
         It was left in place under its own name.",
        .0.display()
    )]
    NotPlainSqlite(PathBuf),
    /// SQLCipher build: the file has the plain SQLite header, so it is not
    /// encrypted. It is never renamed.
    #[error(
        "The database file {} is not encrypted: it is a plain SQLite database. \
         It was left in place under its own name.",
        .0.display()
    )]
    NotEncrypted(PathBuf),
    /// SQLCipher build, keyed with the public test key (`EBIR_TEST_ENV` is
    /// on): the file does not open with it, which proves it was not made in
    /// a test run. It is never renamed, recreated or deleted.
    #[error(
        "The database file {} does not open with the test key, so it was not made in a test run \
         (EBIR_TEST_ENV is on). It was left in place under its own name. Name another database with \
         BIR_DATABASE_PATH, or unset EBIR_TEST_ENV to open this one.",
        .0.display()
    )]
    NotATestDatabase(PathBuf),
    /// A WAL checkpoint another connection kept from finishing: the main
    /// file alone does not hold every commit. The field is the detail for a
    /// log (how far it got); a page says its own sentence for this case.
    #[error(
        "The database is in use elsewhere, so its recent changes could not be written into the \
         database file ({0})."
    )]
    InUseElsewhere(String),
    #[error(
        "Keychain CLI error: {}",
        crate::logging::redact_external_text_for_log(.0.as_str())
    )]
    KeychainCli(String),
    #[error("Zip error: {0}")]
    Zip(#[from] zip::result::ZipError),
    #[error("Other error: {0}")]
    Other(String),
    /// save-009: Amended Return = No while a filed original exists.
    #[error("{}", crate::forms::queueable::AMENDED_RETURN_ALERT)]
    AmendedReturnRequired,
    #[error(
        "live database {} is already open (painted bir or bir-headless). \
         Single live-DB owner: quit the other process. There is no protocol Op::Yield.",
        .0.display()
    )]
    LiveDatabaseInUse(PathBuf),
    #[error(
        "This database was written by a newer version of Buwiz Forms. Update the app to open it."
    )]
    NewerVersion,
    /// Exporting a profile whose taxpayer has a PIN, without it. The text is
    /// the refusal a caller surfaces as-is.
    #[error("This profile's PIN is required to export it.")]
    PinRequired,
    /// The PIN given for a profile export is not the taxpayer's. The text is
    /// the refusal a caller surfaces as-is.
    #[error("Wrong PIN.")]
    PinMismatch,
}

// =========================================================================
// Core Database struct and lifecycle
// =========================================================================

/// Transactional settings writes supplied by a draft save. The closure runs
/// inside the draft row's transaction after the row id and stored bytes are
/// known, so a clearance notice commits or rolls back with that draft.
#[doc(hidden)]
pub type SettingsWriter<'a> =
    Option<Box<dyn FnOnce(i64, Option<&str>) -> Result<Vec<(String, String)>, String> + 'a>>;

/// Write key/value rows inside an existing transaction.
pub(crate) fn write_settings_in_transaction(
    tx: &rusqlite::Transaction<'_>,
    writes: Vec<(String, String)>,
) -> Result<(), DbError> {
    for (key, value) in writes {
        tx.execute(
            "INSERT INTO settings (key, value) VALUES (?1, ?2)
             ON CONFLICT(key) DO UPDATE SET value = ?2",
            params![key, value],
        )?;
    }
    Ok(())
}

pub struct Database {
    pub(crate) conn: Connection,
    /// Sidecar exclusive lock for painted `bir` / `bir-headless serve`.
    /// `None` for ephemeral fixtures and `Database::open` test helpers.
    _owner_lock: Option<OwnerLock>,
    /// The key [`Database::open`] read, kept so [`Database::open_reader`]
    /// can key a second connection without reading the keychain again.
    /// Every engine thread needs its own reader, so it stays until the writer
    /// closes; zeroed on drop. Never logged: `Database` has no `Debug`.
    /// In the plain build there is no key: the token only keeps the same rule.
    reader_key: Option<ReaderKey>,
}

#[cfg(feature = "sqlcipher")]
type ReaderKey = zeroize::Zeroizing<String>;
#[cfg(not(feature = "sqlcipher"))]
type ReaderKey = ();

/// The schema version this build creates and can open: the `user_version` a
/// new database reaches once every migration has run. A file whose version is
/// higher was written by a newer app.
pub(crate) fn current_schema_version() -> Result<i32, DbError> {
    static CURRENT: std::sync::OnceLock<i32> = std::sync::OnceLock::new();
    if let Some(version) = CURRENT.get() {
        return Ok(*version);
    }
    let fresh = Database::open_ephemeral()?;
    let version: i32 = fresh
        .conn
        .query_row("PRAGMA user_version", [], |row| row.get(0))?;
    Ok(*CURRENT.get_or_init(|| version))
}

pub fn default_database_path() -> std::path::PathBuf {
    crate::platform::data_dir().join("bir_data.db")
}

thread_local! {
    /// The database path this thread's host named in-process, with
    /// [`set_database_path_override`]. Per thread, like the database slot the
    /// host keeps on the same thread: a second engine thread naming its own
    /// scratch database must not repoint the first one's.
    static DATABASE_PATH_OVERRIDE: std::cell::RefCell<Option<PathBuf>> =
        const { std::cell::RefCell::new(None) };
}

fn database_path_override() -> Option<PathBuf> {
    DATABASE_PATH_OVERRIDE.with(|slot| slot.borrow().clone())
}

/// Name the live database file in-process, for **this thread only**:
/// [`app_database_path`] answers it (before `BIR_DATABASE_PATH`) on this
/// thread until it is set to `None`. For a host that gives each of its engine
/// threads a scratch database for a test run: the same effect as setting
/// `BIR_DATABASE_PATH`, without changing the process environment while other
/// threads may be reading it, and without one engine's name reaching another's.
///
/// A thread this thread starts does not inherit the name (a thread-local is
/// read on its own thread). One that goes on to call [`app_database_path`],
/// or anything that does (the Buwiz account file lives next to the database),
/// is given the name explicitly: [`capture_database_path_override`] on this
/// thread, [`DatabasePathOverride::run`] on the new one. The old shell never
/// calls this.
pub fn set_database_path_override(path: Option<PathBuf>) {
    DATABASE_PATH_OVERRIDE.with(|slot| *slot.borrow_mut() = path);
}

/// The database name of one thread, to hand to a thread it starts: see
/// [`capture_database_path_override`].
#[derive(Debug, Clone)]
pub struct DatabasePathOverride(Option<PathBuf>);

/// Take this thread's in-process database name (the one
/// [`set_database_path_override`] set, or none) so a thread started for this
/// one can run its work under it with [`DatabasePathOverride::run`].
pub fn capture_database_path_override() -> DatabasePathOverride {
    DatabasePathOverride(database_path_override())
}

impl DatabasePathOverride {
    /// Run `work` on the current thread with the captured name in force, and
    /// give the thread's own name back afterwards (also when `work` panics).
    pub fn run<T>(self, work: impl FnOnce() -> T) -> T {
        struct Restore(Option<PathBuf>);
        impl Drop for Restore {
            fn drop(&mut self) {
                set_database_path_override(self.0.take());
            }
        }
        let _restore = Restore(database_path_override());
        set_database_path_override(self.0);
        work()
    }
}

/// `EBIR_TEST_ENV` is on (`1`, `true`, `yes` or `on`, any case): a dev,
/// test or agent run. This is how the transport reads the variable when it
/// decides on a dry run (a test checks that the two agree), so a host that asks
/// gets the answer bir-core acts on.
pub fn test_environment() -> bool {
    crate::config::var("EBIR_TEST_ENV").is_ok_and(|value| {
        matches!(
            value.trim().to_ascii_lowercase().as_str(),
            "1" | "true" | "yes" | "on"
        )
    })
}

/// Whether single-room mode may exist in this process: a debug build, or a
/// test environment ([`test_environment`]).
pub fn single_room_allowed() -> bool {
    single_room_allowed_in(cfg!(debug_assertions), test_environment())
}

/// [`single_room_allowed`] with the build kind and the test switch given.
pub(crate) fn single_room_allowed_in(debug_build: bool, test_environment: bool) -> bool {
    debug_build || test_environment
}

/// The database a caller named explicitly: [`set_database_path_override`]
/// on this thread, else `BIR_DATABASE_PATH` (the configuration store first,
/// then the launch environment). Read in every build; obeyed only where
/// [`single_room_allowed`].
fn named_database() -> Option<PathBuf> {
    database_path_override().or_else(|| match crate::config::var("BIR_DATABASE_PATH") {
        Ok(path) if !path.is_empty() => Some(PathBuf::from(path)),
        _ => None,
    })
}

/// A database a caller named ([`set_database_path_override`] or `BIR_DATABASE_PATH`) that this process does
/// **not** obey, because single-room mode is not allowed here (a release build outside a test environment). A host
/// that would otherwise run on the live data instead (`bir-headless serve`) refuses with it.
pub fn ignored_database_path() -> Option<PathBuf> {
    (!single_room_allowed()).then(named_database).flatten()
}

/// Single-room mode: one file, named by an explicit override
/// ([`set_database_path_override`] or `BIR_DATABASE_PATH`), *is* the room.
/// Only in a debug build or a test environment (I3). In a release build
/// outside a test environment the name is ignored, with one warning line, so
/// every account gets its own room.
pub fn single_room_database() -> Option<PathBuf> {
    // The seam's precedence (contract point 3): with BIR_DEVICE_DIR honoured, single-room is
    // OFF ALTOGETHER — the named database and the door's scratch or override are ignored for
    // the room choice, with one log line.
    if crate::platform::device_dir_override().is_some() {
        static WARNED: std::sync::Once = std::sync::Once::new();
        WARNED.call_once(|| {
            tracing::info!(
                "BIR_DEVICE_DIR is set: rooms mode in {}; BIR_DATABASE_PATH ignored",
                crate::platform::device_dir().display()
            );
        });
        return None;
    }
    let named = named_database()?;
    if single_room_allowed() {
        return Some(named);
    }
    static WARNED: std::sync::Once = std::sync::Once::new();
    WARNED.call_once(|| {
        tracing::warn!(
            "BIR_DATABASE_PATH is ignored in a release build outside a test environment (EBIR_TEST_ENV)"
        );
    });
    None
}

#[cfg(any(test, feature = "test-support"))]
static ROOM_PATH_TEST_TURN: std::sync::RwLock<()> = std::sync::RwLock::new(());

// One turn for every test touching the process-wide open-room path: the tests run in parallel in
// one process, and the path is process-wide in production now — never per-thread — so a test that
// sets it holds this turn and resets the path before letting go. This is the whole mechanism: no
// test reads a per-thread shadow of the slot, so a thread-local regression cannot hide (X1).
#[cfg(any(test, feature = "test-support"))]
thread_local! {
    static ROOM_PATH_TEST_WRITE_DEPTH: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// The write side of the test turn. Its drop releases the thread's write-depth marker.
#[cfg(any(test, feature = "test-support"))]
pub struct RoomPathTestTurn {
    _guard: std::sync::RwLockWriteGuard<'static, ()>,
}

#[cfg(any(test, feature = "test-support"))]
impl Drop for RoomPathTestTurn {
    fn drop(&mut self) {
        ROOM_PATH_TEST_WRITE_DEPTH.with(|depth| depth.set(depth.get() - 1));
    }
}

#[cfg(any(test, feature = "test-support"))]
pub fn room_path_test_write_held() -> bool {
    ROOM_PATH_TEST_WRITE_DEPTH.with(|depth| depth.get() > 0)
}

#[cfg(any(test, feature = "test-support"))]
pub fn room_path_test_turn() -> RoomPathTestTurn {
    let guard = ROOM_PATH_TEST_TURN
        .write()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    ROOM_PATH_TEST_WRITE_DEPTH.with(|depth| depth.set(depth.get() + 1));
    RoomPathTestTurn { _guard: guard }
}

/// A victim test's read turn: process-global account and room writers wait while an
/// ephemeral-database test is mid-check. This is the other half of the test turn; production
/// code never takes it.
#[cfg(any(test, feature = "test-support"))]
pub fn room_path_test_read() -> std::sync::RwLockReadGuard<'static, ()> {
    ROOM_PATH_TEST_TURN
        .read()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// The open room's database file, once a room is open: process-wide, never per-thread.
/// The slot is one room for the whole process, so every engine thread — the print preview's included —
/// reads the same room, and a sign-out written on any thread (the account thread's) clears it for all.
static OPEN_ROOM_DATABASE: std::sync::Mutex<Option<PathBuf>> = std::sync::Mutex::new(None);

/// Name the open room's database file (`None`: no room is open). [`app_database_path`] answers it
/// unless single-room mode names a file. The device-wide files never follow it: they live in
/// [`crate::platform::device_dir`].
pub fn set_open_room_database(path: Option<PathBuf>) {
    *OPEN_ROOM_DATABASE
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner()) = path;
}

fn open_room_database() -> Option<PathBuf> {
    OPEN_ROOM_DATABASE
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .clone()
}

/// The open database's path, absent while no room is open (the seam's info
/// answer, contract point 6).
pub fn open_database_path() -> Option<PathBuf> {
    open_room_database()
}

/// rooms_mode COMPUTED from the path actually opened, never echoed from a variable: the
/// `rooms/<room id>/bir_data.db` shape of the room layout.
pub fn path_is_a_room_database(path: &Path) -> bool {
    let Some(folder) = path.parent() else {
        return false;
    };
    let Some(rooms) = folder.parent() else {
        return false;
    };
    rooms
        .file_name()
        .is_some_and(|name| name == crate::rooms::ROOMS_DIR)
        && path.file_name().is_some_and(|name| name == "bir_data.db")
}

/// The id of the open room ([`set_open_room_database`], process-wide): its folder's name under `rooms/`.
/// `None` while no room is open (the legacy file, single-room mode, or before A3a opens one).
pub fn open_room_id() -> Option<crate::rooms::RoomId> {
    let file = open_room_database()?;
    let folder = file.parent()?;
    let rooms = folder.parent()?;
    if rooms.file_name()? != crate::rooms::ROOMS_DIR {
        return None;
    }
    crate::rooms::RoomId::parse(folder.file_name()?.to_str()?)
}

/// The device folder `path` is a room of — `<device>/rooms/<id>/bir_data.db` — or `None` for the
/// legacy file, a single-room file, and everything else. The R1 guards key on this.
pub fn room_device_dir(path: &Path) -> Option<PathBuf> {
    if path.file_name()? != "bir_data.db" {
        return None;
    }
    let room_dir = path.parent()?;
    let rooms = room_dir.parent()?;
    if rooms.file_name()? != crate::rooms::ROOMS_DIR {
        return None;
    }
    Some(rooms.parent()?.to_path_buf())
}

/// Live DB file painted `bir` and `bir-headless serve` open.
///
/// In order:
/// - single-room mode ([`single_room_database`]): the file a debug or test
///   run named with [`set_database_path_override`] or `BIR_DATABASE_PATH`;
/// - debug builds: the Dev Mode "Use a separate dev database" switch picks
///   `bir_data.dev.db` (an explicit name still wins);
/// - the open room's file ([`set_open_room_database`]), once a room is open;
/// - else [`default_database_path`] (`platform::data_dir()/bir_data.db`), the
///   legacy file.
pub fn app_database_path() -> PathBuf {
    if let Some(path) = single_room_database() {
        return path;
    }
    if let Some(path) = crate::dev_mode::dev_database_path() {
        return path;
    }
    open_room_database().unwrap_or_else(default_database_path)
}

/// Create the parent directory and, in the SQLCipher build, copy a non-empty
/// cwd `bir_data.db` when the target is missing (same bootstrap as painted
/// `bir`). The plain (NSH) build never copies: a `bir_data.db` that happens
/// to sit in the folder the app was started from is not its database.
pub fn prepare_app_database_file(path: &Path) {
    prepare_app_database_file_from(path, &std::env::current_dir().unwrap_or_default());
}

/// [`prepare_app_database_file`] with the folder the app was started from given.
fn prepare_app_database_file_from(path: &Path, start_folder: &Path) {
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    #[cfg(feature = "sqlcipher")]
    {
        let legacy_db_path = start_folder.join("bir_data.db");
        if !path.exists()
            && legacy_db_path.exists()
            && legacy_db_path.metadata().map(|m| m.len()).unwrap_or(0) > 0
            && legacy_db_path != path
        {
            let _ = std::fs::copy(&legacy_db_path, path);
        }
    }
    #[cfg(not(feature = "sqlcipher"))]
    let _ = start_folder;
}

/// Sidecar lock next to the SQLCipher file (`bir_data.db.owner.lock`).
pub fn live_owner_lock_path(db_path: &Path) -> PathBuf {
    let mut raw = db_path.as_os_str().to_os_string();
    raw.push(".owner.lock");
    PathBuf::from(raw)
}

/// A taken owner lock (`<database>.owner.lock`). The system lock goes when
/// the last copy of it is dropped (or the process ends).
#[derive(Clone, Debug)]
pub struct OwnerLock {
    _file: std::sync::Arc<File>,
}

/// The owner locks this process holds for a whole stretch of work
/// ([`hold_owner_lock`]), by lock path: the one holder per path. A `Weak`, so
/// the lock goes once every holder dropped it.
static HELD_OWNER_LOCKS: std::sync::Mutex<
    std::collections::BTreeMap<PathBuf, std::sync::Weak<File>>,
> = std::sync::Mutex::new(std::collections::BTreeMap::new());

/// The key of a lock path in [`HELD_OWNER_LOCKS`]: its folder resolved, so two
/// spellings of one file are one key.
fn held_key(lock_path: &Path) -> PathBuf {
    let Some(name) = lock_path.file_name() else {
        return lock_path.to_path_buf();
    };
    // A bare name is in the current folder, as `./name` is.
    let parent = lock_path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    parent
        .canonicalize()
        .map(|parent| parent.join(name))
        .unwrap_or_else(|_| lock_path.to_path_buf())
}

/// The lock this process already holds for `db_path` with
/// [`hold_owner_lock`], if it is still held.
fn held_owner_lock(
    held: &std::collections::BTreeMap<PathBuf, std::sync::Weak<File>>,
    key: &Path,
) -> Option<OwnerLock> {
    held.get(key)
        .and_then(std::sync::Weak::upgrade)
        .map(|file| OwnerLock { _file: file })
}

/// Take `db_path`'s owner lock and register this process as its one holder
/// for a whole stretch of work (the legacy claim's steps 1 to 4, a whole-run
/// hold). While it is held, every take of the same lock in this process
/// ([`try_acquire_live_owner_lock`], [`open_live_database`], a database
/// import's reopen, a second [`hold_owner_lock`]) gets this lock back, never a
/// second system lock, which would refuse the process its own file. Another
/// process is still refused ([`DbError::LiveDatabaseInUse`]).
pub fn hold_owner_lock(db_path: &Path) -> Result<OwnerLock, DbError> {
    let lock_path = live_owner_lock_path(db_path);
    if let Some(parent) = lock_path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let key = held_key(&lock_path);
    let mut held = HELD_OWNER_LOCKS
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    if let Some(lock) = held_owner_lock(&held, &key) {
        return Ok(lock);
    }
    let file = std::sync::Arc::new(take_owner_lock_file(&lock_path, db_path)?);
    held.retain(|_, weak| weak.strong_count() > 0);
    held.insert(key, std::sync::Arc::downgrade(&file));
    Ok(OwnerLock { _file: file })
}

/// The device-wide one-copy guard (#423's review, A3a item 1): one lock file for the whole device
/// folder, `<device>/device.instance.lock`, taken with the same non-blocking exclusive lock as the
/// per-database owner locks. The one-copy rule is device-wide in the rooms world — the databases are
/// many, the app instance is one — so the guard moved off the legacy database file. An older build
/// still finds the new one because the new build also holds the legacy file's owner lock for the whole
/// run ([`hold_owner_lock`] in legacy mode); the new build finds an older one through that same lock.
pub fn device_instance_lock_path(device_dir: &Path) -> PathBuf {
    device_dir.join("device.instance.lock")
}

/// Take the device-wide one-copy guard; `Err(DbError::LiveDatabaseInUse)` while another copy holds it.
/// The returned lock keeps the guard for as long as it is alive — for the whole run, once taken.
pub fn take_device_instance_lock(device_dir: &Path) -> Result<OwnerLock, DbError> {
    let lock_path = device_instance_lock_path(device_dir);
    if let Some(parent) = lock_path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    Ok(OwnerLock {
        _file: std::sync::Arc::new(take_owner_lock_file(&lock_path, device_dir)?),
    })
}

/// Exclusive non-blocking lock so painted `bir` and `bir-headless` cannot
/// both own the live file. There is no protocol `Op::Yield`.
///
/// While this process holds the lock with [`hold_owner_lock`], the held lock
/// is answered. Otherwise each take is a lock of its own, so a second take
/// in this process is refused while the first is alive (two engines of one
/// process never both own the file).
pub fn try_acquire_live_owner_lock(db_path: &Path) -> Result<OwnerLock, DbError> {
    let lock_path = live_owner_lock_path(db_path);
    if let Some(parent) = lock_path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    {
        let held = HELD_OWNER_LOCKS
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if let Some(lock) = held_owner_lock(&held, &held_key(&lock_path)) {
            return Ok(lock);
        }
    }
    Ok(OwnerLock {
        _file: std::sync::Arc::new(take_owner_lock_file(&lock_path, db_path)?),
    })
}

/// A take of the owner lock that skips this process's held registry, as another process's take
/// would: tests of one process play both the running copy and the copy that finds it.
#[cfg(any(test, feature = "test-support"))]
pub fn raw_take_owner_lock_for_test(db_path: &Path) -> Result<OwnerLock, DbError> {
    let lock_path = live_owner_lock_path(db_path);
    if let Some(parent) = lock_path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    Ok(OwnerLock {
        _file: std::sync::Arc::new(take_owner_lock_file(&lock_path, db_path)?),
    })
}

/// Open `lock_path` and take the system lock on it.
fn take_owner_lock_file(lock_path: &Path, db_path: &Path) -> Result<File, DbError> {
    let file = open_live_owner_lock_file(lock_path, db_path)?;
    acquire_exclusive_owner_lock(&file, db_path)?;
    Ok(file)
}

fn open_live_owner_lock_file(lock_path: &Path, db_path: &Path) -> Result<File, DbError> {
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        match OpenOptions::new()
            .create(true)
            .read(true)
            .write(true)
            .truncate(false)
            .share_mode(0)
            .open(lock_path)
        {
            Ok(file) => Ok(file),
            Err(error)
                if error.kind() == std::io::ErrorKind::PermissionDenied
                    || error.raw_os_error() == Some(32) =>
            {
                Err(DbError::LiveDatabaseInUse(db_path.to_path_buf()))
            }
            Err(error) => Err(DbError::Io(error)),
        }
    }
    #[cfg(not(windows))]
    {
        let _ = db_path;
        Ok(OpenOptions::new()
            .create(true)
            .read(true)
            .write(true)
            .truncate(false)
            .open(lock_path)?)
    }
}

fn acquire_exclusive_owner_lock(file: &File, db_path: &Path) -> Result<(), DbError> {
    #[cfg(unix)]
    {
        use std::os::fd::AsRawFd;
        let rc = unsafe { libc::flock(file.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) };
        if rc != 0 {
            return Err(DbError::LiveDatabaseInUse(db_path.to_path_buf()));
        }
        Ok(())
    }
    #[cfg(not(unix))]
    {
        let _ = (file, db_path);
        Ok(())
    }
}

fn append_suffix(path: &Path, suffix: &str) -> PathBuf {
    let mut raw = path.as_os_str().to_owned();
    raw.push(suffix);
    PathBuf::from(raw)
}

/// The durable recovery notice beside `database`.
pub fn recovery_notice_path(database: &Path) -> PathBuf {
    append_suffix(database, ".recovery-notice")
}

fn recovery_notice_paths(database: &Path) -> Vec<PathBuf> {
    let mut paths = vec![recovery_notice_path(database)];
    if let Some(device_dir) = room_device_dir(database) {
        let legacy = recovery_notice_path(&crate::rooms::Layout::at(device_dir).legacy_database());
        if !paths.contains(&legacy) {
            paths.push(legacy);
        }
    }
    paths
}

/// The quarantined copies named by the durable notice, one per line, if one is present.
pub fn recovery_notice(database: &Path) -> Result<Option<String>, DbError> {
    let mut copies = Vec::new();
    for path in recovery_notice_paths(database) {
        match std::fs::read_to_string(path) {
            Ok(text) => copies.extend(text.lines().filter_map(|line| {
                let line = line.trim();
                (!line.is_empty()).then(|| line.to_owned())
            })),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => return Err(DbError::Io(error)),
        }
    }
    Ok((!copies.is_empty()).then(|| copies.join("\n")))
}

/// Dismiss the durable recovery notice. Missing is already dismissed.
pub fn clear_recovery_notice(database: &Path) -> Result<(), DbError> {
    for path in recovery_notice_paths(database) {
        match std::fs::remove_file(&path) {
            Ok(()) => {
                if let Some(parent) = path.parent() {
                    crate::safe_fs::sync_dir(parent)?;
                }
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => return Err(DbError::Io(error)),
        }
    }
    Ok(())
}

/// Whether sending and serving must stay paused for this database. An unreadable
/// notice file still counts as present: its existence is the durable fact.
pub fn recovery_notice_present(database: &Path) -> bool {
    recovery_notice_paths(database)
        .iter()
        .any(|path| path.exists())
}

fn sync_parent_dir(path: &Path) -> Result<(), DbError> {
    if let Some(parent) = path.parent() {
        crate::safe_fs::sync_dir(parent)?;
    }
    Ok(())
}

fn write_recovery_notice(database: &Path, copy: &Path) -> Result<(), DbError> {
    let path = recovery_notice_path(database);
    let copy_text = copy.display().to_string();
    let already = std::fs::read_to_string(&path)
        .map(|text| text.lines().any(|line| line.trim() == copy_text))
        .unwrap_or(false);
    if !already {
        let mut file = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&path)?;
        file.write_all(copy_text.as_bytes())?;
        file.write_all(b"\n")?;
        file.sync_all()?;
    }
    sync_parent_dir(&path)?;
    Ok(())
}

fn recovery_intent_path(database: &Path) -> PathBuf {
    append_suffix(database, ".recovery-intent")
}

#[cfg(any(test, feature = "test-support"))]
static RECOVERY_CRASH_AFTER_STEP: std::sync::atomic::AtomicUsize =
    std::sync::atomic::AtomicUsize::new(usize::MAX);
#[cfg(any(test, feature = "test-support"))]
static RECOVERY_RENAME_FAIL_MOVE: std::sync::atomic::AtomicUsize =
    std::sync::atomic::AtomicUsize::new(usize::MAX);
#[cfg(any(test, feature = "test-support"))]
static RECOVERY_QUICK_CHECK_ERROR: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);
#[cfg(any(test, feature = "test-support"))]
static RECOVERY_QUICK_CHECK_PROBLEMS: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);
#[cfg(any(test, feature = "test-support"))]
thread_local! {
    static RECOVERY_OPEN_FAILURES: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// Test-only crash injection: the next recovery returns just after `step` is durable.
#[cfg(any(test, feature = "test-support"))]
pub fn set_recovery_crash_after_step_for_test(step: Option<usize>) {
    RECOVERY_CRASH_AFTER_STEP.store(
        step.unwrap_or(usize::MAX),
        std::sync::atomic::Ordering::SeqCst,
    );
}

/// Test-only rename failure injection: move 0 is main, 1 is `-wal`, 2 is `-shm`.
#[cfg(any(test, feature = "test-support"))]
pub fn set_recovery_rename_failure_at_for_test(move_index: Option<usize>) {
    RECOVERY_RENAME_FAIL_MOVE.store(
        move_index.unwrap_or(usize::MAX),
        std::sync::atomic::Ordering::SeqCst,
    );
}

/// Test-only quick_check injection: make the check answer as SQLite does when it errors.
#[cfg(any(test, feature = "test-support"))]
pub fn set_recovery_quick_check_error_for_test(error: bool) {
    RECOVERY_QUICK_CHECK_ERROR.store(error, std::sync::atomic::Ordering::SeqCst);
}

/// Test-only quick_check injection: make the check report corruption rows.
#[cfg(any(test, feature = "test-support"))]
pub fn set_recovery_quick_check_problems_for_test(problems: bool) {
    RECOVERY_QUICK_CHECK_PROBLEMS.store(problems, std::sync::atomic::Ordering::SeqCst);
}

/// Test-only damage injection: fail this many database opens as SQLITE_CORRUPT.
#[cfg(any(test, feature = "test-support"))]
pub fn set_recovery_open_failures_for_test(count: usize) {
    RECOVERY_OPEN_FAILURES.with(|left| left.set(count));
}

fn recovery_crash_after(step: usize) -> Result<(), DbError> {
    #[cfg(any(test, feature = "test-support"))]
    if step == RECOVERY_CRASH_AFTER_STEP.load(std::sync::atomic::Ordering::SeqCst) {
        return Err(DbError::Other(
            "test-forced crash after recovery step".to_owned(),
        ));
    }
    #[cfg(not(any(test, feature = "test-support")))]
    let _ = step;
    Ok(())
}

fn recovery_file_identity(database: &Path) -> Result<(u64, Vec<u8>), DbError> {
    let size = std::fs::metadata(database)?.len();
    let mut file = File::open(database)?;
    let mut header = Vec::new();
    (&mut file).take(100).read_to_end(&mut header)?;
    Ok((size, header))
}

fn hex_encode(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

fn hex_decode(text: &str) -> Option<Vec<u8>> {
    if !text.len().is_multiple_of(2) || !text.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return None;
    }
    (0..text.len())
        .step_by(2)
        .map(|at| u8::from_str_radix(&text[at..at + 2], 16).ok())
        .collect()
}

fn write_recovery_intent(database: &Path, copy: &Path, step: usize) -> Result<(), DbError> {
    let path = recovery_intent_path(database);
    if step == 0 {
        let (size, header) = recovery_file_identity(database)?;
        let temp = append_suffix(database, ".recovery-intent.tmp");
        match std::fs::remove_file(&temp) {
            Ok(()) => {}
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => return Err(DbError::Io(error)),
        }
        {
            let mut file = std::fs::OpenOptions::new()
                .create_new(true)
                .write(true)
                .open(&temp)?;
            file.write_all(database.display().to_string().as_bytes())?;
            file.write_all(b"\n")?;
            file.write_all(copy.display().to_string().as_bytes())?;
            file.write_all(b"\n")?;
            file.write_all(size.to_string().as_bytes())?;
            file.write_all(b"\n")?;
            file.write_all(hex_encode(&header).as_bytes())?;
            file.write_all(b"\n0")?;
            file.sync_all()?;
        }
        crate::safe_fs::rename_replace(&temp, &path)?;
    } else {
        // The step is one byte at the end, so updating it cannot interleave with
        // another step line or leave a partial number behind.
        let mut file = std::fs::OpenOptions::new().write(true).open(&path)?;
        file.seek(SeekFrom::End(-1))?;
        file.write_all(&[b'0' + step as u8])?;
        file.sync_all()?;
    }
    sync_parent_dir(&path)?;
    Ok(())
}

fn record_recovery_step(database: &Path, copy: &Path, step: usize) -> Result<(), DbError> {
    write_recovery_intent(database, copy, step)?;
    recovery_crash_after(step)
}

fn clear_recovery_intent(database: &Path) -> Result<(), DbError> {
    let path = recovery_intent_path(database);
    match std::fs::remove_file(&path) {
        Ok(()) => sync_parent_dir(&path),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(DbError::Io(error)),
    }
}

type RecoveryIntent = (PathBuf, usize, u64, Vec<u8>);

fn read_recovery_intent(database: &Path) -> Result<Option<RecoveryIntent>, DbError> {
    let text = match std::fs::read_to_string(recovery_intent_path(database)) {
        Ok(text) => text,
        Err(error)
            if matches!(
                error.kind(),
                std::io::ErrorKind::NotFound | std::io::ErrorKind::InvalidData
            ) =>
        {
            return Ok(None);
        }
        Err(error) => return Err(DbError::Io(error)),
    };
    let lines = text.lines().collect::<Vec<_>>();
    if lines.len() != 5 {
        return Ok(None);
    }
    let original = PathBuf::from(lines[0]);
    if original != database {
        return Err(DbError::Other(
            "The database recovery intent names another database.".to_owned(),
        ));
    }
    let copy = PathBuf::from(lines[1]);
    let (Ok(size), Some(header), Ok(step)) = (
        lines[2].parse::<u64>(),
        hex_decode(lines[3]),
        lines[4].parse::<usize>(),
    ) else {
        return Ok(None);
    };
    if step > 4 {
        return Ok(None);
    }
    Ok(Some((copy, step, size, header)))
}

fn rename_recovery_file(source: &Path, target: &Path, move_index: usize) -> Result<(), DbError> {
    #[cfg(any(test, feature = "test-support"))]
    if move_index == RECOVERY_RENAME_FAIL_MOVE.load(std::sync::atomic::Ordering::SeqCst) {
        return Err(DbError::Other(
            "test-forced quarantine move failure".to_owned(),
        ));
    }
    #[cfg(not(any(test, feature = "test-support")))]
    let _ = move_index;
    crate::safe_fs::rename_no_replace(source, target)?;
    if let Some(parent) = target.parent() {
        crate::safe_fs::sync_dir(parent)?;
    }
    Ok(())
}

fn move_recovery_sidecar(
    database: &Path,
    copy: &Path,
    suffix: &str,
    move_index: usize,
) -> Result<(), DbError> {
    let orphan = append_suffix(database, suffix);
    let target = append_suffix(copy, suffix);
    if !orphan.exists() {
        return Ok(());
    }
    if target.exists() {
        return Err(DbError::Other(
            "The interrupted database recovery has two WAL sidecar copies.".to_owned(),
        ));
    }
    rename_recovery_file(&orphan, &target, move_index)
}

/// Reconcile a crash-interrupted quarantine before any open of this database.
/// Damage was already confirmed when the intent became durable, so the move is
/// finished forward; nothing is deleted and no fresh file is made here.
fn reconcile_recovery_intent(database: &Path) -> Result<(), DbError> {
    let Some((copy, mut step, size, header)) = read_recovery_intent(database)? else {
        return Ok(());
    };

    if !copy.exists() {
        if !database.exists() {
            return Err(DbError::Other(
                "The database recovery intent could not be reconciled.".to_owned(),
            ));
        }
        if recovery_file_identity(database)? != (size, header) {
            return Err(DbError::Other(
                "The database recovery intent names a different file.".to_owned(),
            ));
        }
        rename_recovery_file(database, &copy, 0)?;
        step = step.max(1);
        record_recovery_step(database, &copy, step)?;
    }

    if database.exists() && step < 3 {
        return Err(DbError::Other(
            "The interrupted database recovery has two main database files.".to_owned(),
        ));
    }
    if step < 2 {
        move_recovery_sidecar(database, &copy, "-wal", 1)?;
        step = 2;
        record_recovery_step(database, &copy, step)?;
    }
    if step < 3 {
        move_recovery_sidecar(database, &copy, "-shm", 2)?;
        step = 3;
        record_recovery_step(database, &copy, step)?;
    }

    write_recovery_notice(database, &copy)?;
    clear_recovery_intent(database)?;
    Ok(())
}

/// Open the live SQLCipher database (keychain / file-fallback key), not an
/// ephemeral in-memory fixture. Painted `bir` uses [`Database::open_or_recreate`].
pub fn open_live_database() -> Result<(Database, PathBuf, Option<PathBuf>), DbError> {
    let path = app_database_path();
    // R1(b): the choke point every room open in the app passes. A room's database is never opened
    // before the legacy claim's start() ran for its device folder in this session: the open runs
    // migrations and a checkpoint, and those writes change bytes the move's hash check still needs
    // as evidence. The legacy file and single-room files are not rooms and open as before.
    if let Some(device_dir) = room_device_dir(&path) {
        // R1(b) + G1: the choke point every room open in the app passes, and the one rule for all of
        // them — start() ran this session, and no unchecked move evidence names this room. The legacy
        // file and single-room files are not rooms and open as before.
        if let Some(room_id) = path
            .parent()
            .and_then(|folder| folder.file_name())
            .and_then(|name| name.to_str())
            .and_then(crate::rooms::RoomId::parse)
        {
            crate::legacy_claim::room_open_allowed(
                &crate::rooms::Layout::at(&device_dir),
                &room_id,
            )
            .map_err(|message| DbError::Io(std::io::Error::other(message)))?;
        }
    }
    prepare_app_database_file(&path);
    let lock = try_acquire_live_owner_lock(&path)?;
    let is_room = room_device_dir(&path).is_some()
        && path
            .parent()
            .and_then(|folder| folder.file_name())
            .and_then(|name| name.to_str())
            .and_then(crate::rooms::RoomId::parse)
            .is_some();
    let (db, recovered) = if is_room {
        (Database::open(&path)?, None)
    } else {
        Database::open_or_recreate(&path)?
    };
    // D8a: the shipped holiday lists, on first run and for every new year
    // an update ships. Never fatal: the app runs without them.
    if let Err(error) = db.seed_official_holidays() {
        tracing::warn!(%error, "official holidays not seeded");
    }
    Ok((db.with_owner_lock(lock), path, recovered))
}

/// Open the live SQLCipher file without quarantining. `bir-headless serve`
/// must not recreate a taxpayer DB on a transient key/WAL error.
pub fn open_serve_database() -> Result<(Database, PathBuf), DbError> {
    open_serve_database_at(&app_database_path())
}

/// [`open_serve_database`] on `path`, the file `bir-headless serve` chose.
pub fn open_serve_database_at(path: &Path) -> Result<(Database, PathBuf), DbError> {
    if recovery_notice_present(path) {
        return Err(DbError::Other(
            "The database recovery notice must be dismissed before serving this database."
                .to_owned(),
        ));
    }
    prepare_app_database_file(path);
    let lock = try_acquire_live_owner_lock(path)?;
    let db = Database::open(path)?;
    if recovery_notice_present(path) {
        return Err(DbError::Other(
            "The database recovery notice must be dismissed before serving this database."
                .to_owned(),
        ));
    }
    Ok((db.with_owner_lock(lock), path.to_path_buf()))
}

/// Setting key for [`Database::list_send_grants`].
pub const SEND_GRANTS_KEY: &str = "agent.send_grants";

/// One standing OK for an assistant to file `form` for `tin`.
/// The Queue button does not read this. An assistant send does.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SendGrant {
    pub tin: String,
    pub form: String,
    pub granted_at: String,
}
impl_pii_format!(SendGrant, tin);

fn grant_tin(tin: &str) -> String {
    tin.chars().filter(|c| c.is_ascii_digit()).collect()
}

fn grant_form(form: &str) -> String {
    form.chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .collect::<String>()
        .to_ascii_uppercase()
}

impl Database {
    /// The live connection, for modules whose writes run inside the room's
    /// own transaction discipline (the account-details drain).
    pub fn connection(&self) -> &Connection {
        &self.conn
    }

    fn with_owner_lock(mut self, lock: OwnerLock) -> Self {
        self._owner_lock = Some(lock);
        self
    }

    /// Unencrypted in-memory SQLite for isolated tests and the agent host fixture.
    ///
    /// Does not open the live app-group database path and does not touch the OS
    /// keychain, so automated runs cannot mutate a real user profile.
    pub fn open_ephemeral() -> Result<Self, DbError> {
        let conn = Connection::open_in_memory()?;
        migrations::migrate_database(&conn)?;
        Ok(Self {
            conn,
            _owner_lock: None,
            reader_key: None,
        })
    }

    /// Whether this connection is SQLite's in-memory database. Ephemeral test databases have
    /// no file a safety copy could come from, whatever the process's app database path is.
    pub fn is_in_memory(&self) -> bool {
        self.conn
            .query_row("PRAGMA database_list", [], |row| row.get::<_, String>(2))
            .map(|file: String| file.is_empty())
            .unwrap_or(false)
    }

    #[cfg(test)]
    pub(crate) fn open_in_memory_for_tests() -> Result<Self, DbError> {
        Self::open_ephemeral()
    }

    /// Returns the current SQLite `data_version`, which increments whenever another connection
    /// commits a write to the WAL. Used by the db-watcher in `bir-shell` to detect external
    /// database changes without requiring direct access to the raw `conn` field.
    pub fn data_version(&self) -> Option<i32> {
        self.conn
            .query_row("PRAGMA data_version;", [], |row| row.get(0))
            .ok()
    }

    /// Rows written through this connection, including writes by the submission worker.
    pub fn total_changes(&self) -> u64 {
        self.conn.total_changes()
    }

    /// Opens the database without ever renaming it. SQLCipher cannot tell a
    /// wrong key from encrypted damage, so no error is treated as damage here.
    /// The second tuple field is always `None` in this build.
    ///
    /// A file under the test key (`EBIR_TEST_ENV`) that it cannot open was not
    /// made in a test run ([`DbError::NotATestDatabase`]); it is left in place.
    #[cfg(feature = "sqlcipher")]
    pub fn open_or_recreate<P: AsRef<Path>>(path: P) -> Result<(Self, Option<PathBuf>), DbError> {
        // A wrong key and a damaged encrypted file are indistinguishable to SQLCipher.
        // Because a wrong key must never cost the file, this build never renames one here.
        let path = path.as_ref();
        match Self::open(path) {
            Ok(db) => Ok((db, None)),
            Err(error)
                if Self::unreadable_after_key_error(&error)
                    && key_plan_for_error() == MasterKeyPlan::TestKey =>
            {
                Err(DbError::NotATestDatabase(path.to_path_buf()))
            }
            Err(error) => Err(error),
        }
    }

    /// Opens the database. In the plain-SQLite build, only damage confirmed by
    /// two `SQLITE_NOTADB`/`SQLITE_CORRUPT` opens and a failed `PRAGMA quick_check`
    /// is moved aside with its WAL sidecars before a fresh database is created.
    /// Transient open failures and newer-schema files are errors and are never renamed.
    #[cfg(not(feature = "sqlcipher"))]
    pub fn open_or_recreate<P: AsRef<Path>>(path: P) -> Result<(Self, Option<PathBuf>), DbError> {
        let path = path.as_ref();
        reconcile_recovery_intent(path)?;
        if Self::newer_schema_file(path) {
            return Err(DbError::NewerVersion);
        }
        match Self::open_after_recovery_check(path) {
            Ok(db) => Ok((db, None)),
            Err(first) if path.exists() && Self::damage_candidate(&first) => {
                std::thread::sleep(std::time::Duration::from_millis(150));
                match Self::open_after_recovery_check(path) {
                    Ok(db) => Ok((db, None)),
                    Err(second) if Self::damage_candidate(&second) => {
                        if !Self::quick_check_failed(path)? {
                            return Err(second);
                        }
                        let backup_path = Self::quarantine_database_file(path)?;
                        if let Err(error) = write_recovery_notice(path, &backup_path) {
                            let rollback = Self::rollback_quarantine_move(path, &backup_path);
                            if rollback.is_ok() {
                                let _ = clear_recovery_intent(path);
                            }
                            return Err(match rollback {
                                Ok(()) => error,
                                Err(rollback_error) => DbError::Other(format!(
                                    "The damaged database was moved aside, but its recovery notice could not be written ({error}); putting it back failed too ({rollback_error})"
                                )),
                            });
                        }
                        match Self::open_after_recovery_check(path) {
                            Ok(db) => {
                                record_recovery_step(path, &backup_path, 4)?;
                                clear_recovery_intent(path)?;
                                Ok((db, Some(backup_path)))
                            }
                            Err(error) => Err(error),
                        }
                    }
                    Err(second) => Err(second),
                }
            }
            Err(error) => Err(error),
        }
    }

    #[cfg(not(feature = "sqlcipher"))]
    fn newer_schema_file(path: &Path) -> bool {
        let Ok(mut file) = File::open(path) else {
            return false;
        };
        let mut header = [0u8; 100];
        if std::io::Read::read_exact(&mut file, &mut header).is_err()
            || &header[..16] != SQLITE_PLAIN_HEADER
        {
            return false;
        }
        i32::from_be_bytes(header[60..64].try_into().unwrap_or([0; 4]))
            > migrations::CURRENT_MIGRATION_VERSION
    }

    #[cfg(not(feature = "sqlcipher"))]
    fn damage_candidate(error: &DbError) -> bool {
        matches!(
            error,
            DbError::Sqlite(rusqlite::Error::SqliteFailure(sqlite_error, _))
                if matches!(sqlite_error.code, ErrorCode::NotADatabase | ErrorCode::DatabaseCorrupt)
        )
    }

    #[cfg(not(feature = "sqlcipher"))]
    fn quick_check_failed(path: &Path) -> Result<bool, DbError> {
        let conn = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
        #[cfg(any(test, feature = "test-support"))]
        let forced_error = RECOVERY_QUICK_CHECK_ERROR.load(std::sync::atomic::Ordering::SeqCst);
        #[cfg(any(test, feature = "test-support"))]
        let forced_problems =
            RECOVERY_QUICK_CHECK_PROBLEMS.load(std::sync::atomic::Ordering::SeqCst);
        #[cfg(not(any(test, feature = "test-support")))]
        let forced_error = false;
        #[cfg(not(any(test, feature = "test-support")))]
        let forced_problems = false;
        if forced_error {
            return Err(DbError::Sqlite(rusqlite::Error::InvalidQuery));
        }
        if forced_problems {
            return Ok(true);
        }
        let mut statement = conn.prepare("PRAGMA quick_check")?;
        let mut rows = statement.query([])?;
        let Some(row) = rows.next()? else {
            return Ok(false);
        };
        Ok(row.get::<_, String>(0)? != "ok")
    }

    /// Put back a moved quarantine set when an ordinary rename/notice failure happens
    /// before the copy is durable. Crash-interrupted moves are reconciled instead.
    #[cfg(not(feature = "sqlcipher"))]
    fn rollback_quarantine_move(path: &Path, backup_path: &Path) -> Result<(), DbError> {
        let mut failed = false;
        for suffix in ["-shm", "-wal"] {
            let copied = append_suffix(backup_path, suffix);
            let original = append_suffix(path, suffix);
            if copied.exists() && !original.exists() {
                failed |= crate::safe_fs::rename_no_replace(&copied, &original).is_err();
            }
        }
        if backup_path.exists() && !path.exists() {
            failed |= crate::safe_fs::rename_no_replace(backup_path, path).is_err();
        }
        if failed {
            Err(DbError::Other(
                "one or more database files could not be put back".to_owned(),
            ))
        } else {
            if let Some(parent) = path.parent() {
                crate::safe_fs::sync_dir(parent)?;
            }
            Ok(())
        }
    }

    /// Move a confirmed-damaged plain database and its WAL sidecars aside, recording
    /// each durable step before taking it. An ordinary failure rolls back; the crash
    /// hook returns without rollback so the next open reconciles the real on-disk step.
    #[cfg(not(feature = "sqlcipher"))]
    fn quarantine_database_file(path: &Path) -> Result<PathBuf, DbError> {
        let timestamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs();
        let file_name = path
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_else(|| "bir_data.db".to_owned());
        let mut backup_path = path.with_file_name(format!("{file_name}.corrupt-{timestamp}.bak"));
        for counter in 1.. {
            if !backup_path.exists()
                && !append_suffix(&backup_path, "-wal").exists()
                && !append_suffix(&backup_path, "-shm").exists()
            {
                break;
            }
            backup_path =
                path.with_file_name(format!("{file_name}.corrupt-{timestamp}-{counter}.bak"));
        }

        record_recovery_step(path, &backup_path, 0)?;
        if let Err(error) = rename_recovery_file(path, &backup_path, 0) {
            let _ = clear_recovery_intent(path);
            return Err(error);
        }
        record_recovery_step(path, &backup_path, 1)?;

        for (suffix, move_index, step) in [("-wal", 1, 2), ("-shm", 2, 3)] {
            let sidecar = append_suffix(path, suffix);
            if sidecar.exists()
                && let Err(error) =
                    rename_recovery_file(&sidecar, &append_suffix(&backup_path, suffix), move_index)
            {
                let rollback = Self::rollback_quarantine_move(path, &backup_path);
                if rollback.is_ok() {
                    let _ = clear_recovery_intent(path);
                }
                return Err(match rollback {
                    Ok(()) => error,
                    Err(rollback_error) => DbError::Other(format!(
                        "The damaged database could not be moved aside cleanly: {error}; putting it back failed too ({rollback_error})"
                    )),
                });
            }
            record_recovery_step(path, &backup_path, step)?;
        }
        tracing::warn!("damaged database quarantined");
        Ok(backup_path)
    }

    /// Opens the database. With SQLCipher it is keyed from the OS keychain;
    /// plain SQLite has no key. A file of the wrong kind is refused and left
    /// in place (see [`ensure_openable_file`]).
    pub fn open<P: AsRef<Path>>(path: P) -> Result<Self, DbError> {
        let path = path.as_ref();
        #[cfg(not(feature = "sqlcipher"))]
        reconcile_recovery_intent(path)?;
        Self::open_after_recovery_check(path)
    }

    fn open_after_recovery_check(path: &Path) -> Result<Self, DbError> {
        ensure_openable_file(path)?;
        // The key first: with no key (keychain switched off, store refused)
        // nothing is created at `path`.
        #[cfg_attr(not(feature = "sqlcipher"), allow(clippy::let_unit_value))]
        let key_hex = Self::read_key()?;
        #[cfg(any(test, feature = "test-support"))]
        if RECOVERY_OPEN_FAILURES.with(|left| {
            let count = left.get();
            if count > 0 {
                left.set(count - 1);
            }
            count > 0
        }) {
            return Err(DbError::Sqlite(rusqlite::Error::SqliteFailure(
                rusqlite::ffi::Error::new(11),
                Some("test-forced database corruption".to_owned()),
            )));
        }
        let conn = Connection::open(path)?;

        // Initialize SQLCipher transparent encryption (no-op without it)
        Self::apply_key(&conn, &key_hex)?;

        // Improve concurrency and wait for locks instead of failing immediately (fixes UI freezes)
        conn.busy_timeout(BUSY_TIMEOUT)?;
        conn.execute_batch(
            "PRAGMA journal_mode = WAL;
             PRAGMA synchronous = NORMAL;",
        )?;

        // Verify the key by trying to read from sqlite_master
        {
            let mut check_stmt = conn.prepare("SELECT count(*) FROM sqlite_master")?;
            let _: i64 = check_stmt.query_row([], |r| r.get(0)).map_err(|e| {
                if let rusqlite::Error::SqliteFailure(err, _) = &e {
                    // Only treat it as an encryption error if it's explicitly NotADatabase
                    if err.code == ErrorCode::NotADatabase {
                        return wrong_format_error(path);
                    }
                }
                DbError::Sqlite(e)
            })?;
        }

        // Apply database schema migrations
        migrations::migrate_database(&conn)?;

        // Sync legacy announcements to bir_notices table
        let _ = conn.execute_batch("
            INSERT INTO bir_notices (external_id, source, source_kind, title, body, notice_type, posted_at, read_status)
            SELECT
                'legacy-' || id,
                source,
                'Rss',
                title,
                content,
                'General',
                published_at,
                read_status
            FROM announcements
            WHERE NOT EXISTS (SELECT 1 FROM bir_notices WHERE external_id = 'legacy-' || announcements.id);
        ");

        Ok(Self {
            conn,
            _owner_lock: None,
            reader_key: Some(key_hex),
        })
    }

    /// Opens an existing database without creating, migrating, or recovering it.
    ///
    /// This is intentionally narrower than [`Self::open`]. It exists for read-only diagnostics
    /// and backup export, where a failed audit must never mutate or replace the source database.
    /// The returned connection cannot write to the main database, although SQLite may still
    /// attach a separate output database for `sqlcipher_export`.
    pub fn open_existing_read_only<P: AsRef<Path>>(path: P) -> Result<Self, DbError> {
        let path = path.as_ref();
        if !path.is_file() {
            return Err(DbError::Other(format!(
                "Database does not exist: {}",
                path.display()
            )));
        }

        ensure_openable_file(path)?;
        let conn = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
        Self::unlock_existing(&conn)?;
        conn.busy_timeout(BUSY_TIMEOUT)?;

        let mut check_stmt = conn.prepare("SELECT count(*) FROM sqlite_master")?;
        let _: i64 = check_stmt
            .query_row([], |row| row.get(0))
            .map_err(|error| {
                if let rusqlite::Error::SqliteFailure(sqlite_error, _) = &error {
                    if sqlite_error.code == ErrorCode::NotADatabase {
                        return wrong_format_error(path);
                    }
                }
                DbError::Sqlite(error)
            })?;
        drop(check_stmt);

        Ok(Self {
            conn,
            _owner_lock: None,
            reader_key: None,
        })
    }

    #[cfg(feature = "sqlcipher")]
    fn unreadable_after_key_error(err: &DbError) -> bool {
        match err {
            DbError::Encryption => true,
            DbError::Sqlite(rusqlite::Error::SqliteFailure(sql_err, _)) => {
                sql_err.code == ErrorCode::NotADatabase
            }
            _ => false,
        }
    }

    /// The key [`Database::open`] keys with, kept afterwards so a reader can
    /// be keyed with it later. Plain SQLite has no key.
    #[cfg(feature = "sqlcipher")]
    fn read_key() -> Result<ReaderKey, DbError> {
        Ok(zeroize::Zeroizing::new(Self::get_or_create_master_key()?))
    }

    #[cfg(not(feature = "sqlcipher"))]
    fn read_key() -> Result<ReaderKey, DbError> {
        Ok(())
    }

    #[cfg(feature = "sqlcipher")]
    fn apply_key(conn: &Connection, key_hex: &ReaderKey) -> Result<(), DbError> {
        conn.execute_batch(&zeroize::Zeroizing::new(format!(
            "PRAGMA key = \"x'{}'\";",
            key_hex.as_str()
        )))?;
        Ok(())
    }

    #[cfg(not(feature = "sqlcipher"))]
    fn apply_key(_conn: &Connection, _key: &ReaderKey) -> Result<(), DbError> {
        Ok(())
    }

    /// Like [`Self::unlock`] for an existing database: the key must already
    /// exist, and none is ever created.
    #[cfg(feature = "sqlcipher")]
    fn unlock_existing(conn: &Connection) -> Result<(), DbError> {
        let key_hex = zeroize::Zeroizing::new(Self::get_existing_master_key()?);
        conn.execute_batch(&zeroize::Zeroizing::new(format!(
            "PRAGMA key = \"x'{}'\";",
            key_hex.as_str()
        )))?;
        Ok(())
    }

    #[cfg(not(feature = "sqlcipher"))]
    fn unlock_existing(_conn: &Connection) -> Result<(), DbError> {
        Ok(())
    }

    /// The key the environment dictates without touching the OS: the fixed
    /// test key under `EBIR_TEST_ENV`, an error when the keychain is switched
    /// off (`BUWIZ_NO_KEYCHAIN=1`; a key is never generated), `None` when the
    /// OS store decides.
    #[cfg(all(feature = "sqlcipher", not(test)))]
    fn master_key_from_environment() -> Result<Option<String>, DbError> {
        match master_key_plan_from_environment() {
            MasterKeyPlan::TestKey => Ok(Some(TEST_MASTER_KEY_HEX.to_string())),
            MasterKeyPlan::KeychainOff => Err(DbError::KeychainCli(format!(
                "The OS keychain is switched off ({}=1), so there is no database key. \
                 Not looking one up and not generating one.",
                crate::platform::NO_KEYCHAIN_ENV
            ))),
            MasterKeyPlan::OsStore => Ok(None),
        }
    }

    #[cfg(feature = "sqlcipher")]
    pub fn get_or_create_master_key() -> Result<String, DbError> {
        #[cfg(test)]
        return Ok(TEST_MASTER_KEY_HEX.to_string());

        #[cfg(not(test))]
        {
            if let Some(key) = Self::master_key_from_environment()? {
                return Ok(key);
            }

            // Platform dispatch: macOS uses Security.framework (off the main
            // thread) with a `security` CLI fallback; Linux/Windows use the
            // `keyring` crate directly.
            #[cfg(target_os = "macos")]
            return Self::get_or_create_master_key_macos();

            #[cfg(all(not(target_os = "macos"), not(target_os = "android")))]
            return Self::get_or_create_master_key_keyring();
            #[cfg(target_os = "android")]
            return Err(DbError::KeychainCli(
                "The OS keychain is not available on Android".into(),
            ));
        }
    }

    #[cfg(feature = "sqlcipher")]
    pub(crate) fn get_existing_master_key() -> Result<String, DbError> {
        #[cfg(test)]
        return Ok(TEST_MASTER_KEY_HEX.to_string());

        #[cfg(not(test))]
        {
            if let Some(key) = Self::master_key_from_environment()? {
                return Ok(key);
            }

            #[cfg(target_os = "macos")]
            return Self::get_existing_master_key_macos();

            #[cfg(all(not(target_os = "macos"), not(target_os = "android")))]
            return Self::get_existing_master_key_keyring();
            #[cfg(target_os = "android")]
            return Err(DbError::KeychainCli(
                "The OS keychain is not available on Android".into(),
            ));
        }
    }

    #[cfg(all(feature = "sqlcipher", target_os = "macos", not(test)))]
    fn get_existing_master_key_macos() -> Result<String, DbError> {
        crate::keychain::resolve_master_key(
            &crate::keychain::NativeKeychain,
            &crate::keychain::SecurityCli,
            MASTER_KEY_SERVICE,
            MASTER_KEY_ACCOUNT,
            crate::keychain::KeyMode::ExistingOnly,
            || unreachable!("ExistingOnly never generates a key"),
        )
        .map_err(DbError::KeychainCli)
    }

    #[cfg(all(
        feature = "sqlcipher",
        not(target_os = "macos"),
        not(target_os = "android"),
        not(test)
    ))]
    fn get_existing_master_key_keyring() -> Result<String, DbError> {
        let keyring_error = match keyring::Entry::new("com.ebir.rust", "sqlcipher_master_key") {
            Ok(entry) => match entry.get_password() {
                Ok(hex_key) if hex_key.len() == 64 => return Ok(hex_key),
                Ok(_) => "stored key has an invalid length".to_string(),
                Err(error) => error.to_string(),
            },
            Err(error) => error.to_string(),
        };

        let key_path = crate::platform::data_dir().join("bir_key.txt");
        if let Ok(hex_key) = std::fs::read_to_string(&key_path) {
            if hex_key.len() == 64 {
                return Ok(hex_key);
            }
        }

        Err(DbError::Other(format!(
            "Existing SQLCipher master key was not available: {keyring_error}"
        )))
    }

    /// macOS: Security.framework in-process, falling back to the `security`
    /// CLI that earlier releases used exclusively.
    ///
    /// Native first because the App Store sandbox may not let a child
    /// `security` process reach the keychain, and an unreadable key means the
    /// encrypted database cannot open. The CLI fallback keeps existing installs
    /// working: their item was created by `security`, so its ACL trusts that
    /// tool and a native read may be refused. See `crate::keychain` for the
    /// lookup order and the rules that stop an existing key from ever being
    /// overwritten or replaced by a freshly generated one.
    ///
    /// Native calls run on a helper thread with a timeout: earlier releases
    /// observed `SecKeychainFindGenericPassword` deadlocking GPUI's main run
    /// loop when called on it directly.
    #[cfg(all(feature = "sqlcipher", target_os = "macos", not(test)))]
    fn get_or_create_master_key_macos() -> Result<String, DbError> {
        let hex_key = crate::keychain::resolve_master_key(
            &crate::keychain::NativeKeychain,
            &crate::keychain::SecurityCli,
            MASTER_KEY_SERVICE,
            MASTER_KEY_ACCOUNT,
            crate::keychain::KeyMode::CreateIfMissing,
            || {
                info!("No master key in keychain; generating and storing one");
                hex::encode(rand::random::<[u8; 32]>())
            },
        )
        .map_err(DbError::KeychainCli)?;
        info!("Loaded SQLCipher master key from keychain");
        Ok(hex_key)
    }

    /// Linux/Windows: Use the `keyring` crate directly (no RunLoop deadlock risk).
    ///
    /// A valid `bir_key.txt` in the data dir wins: it only exists because an
    /// earlier launch could not use the OS store, so it holds the key the
    /// database was encrypted with. On a headless Linux box with no Secret
    /// Service on D-Bus, `get_password` fails with `PlatformFailure`, which
    /// routes to the file fallback instead of refusing to start.
    #[cfg(all(
        feature = "sqlcipher",
        not(target_os = "macos"),
        not(target_os = "android")
    ))]
    fn get_or_create_master_key_keyring() -> Result<String, DbError> {
        use keyring::Entry;
        use tracing::info;

        if let Some(hex_key) = Self::read_fallback_key_file() {
            info!("Loaded master key from fallback file");
            return Ok(hex_key);
        }

        let entry = match Entry::new("com.ebir.rust", "sqlcipher_master_key") {
            Ok(e) => e,
            Err(e) => {
                tracing::warn!("Failed to access OS keyring: {e}. Falling back to file-based key.");
                return Self::get_or_create_master_key_file_fallback();
            }
        };

        match classify_keyring_read(entry.get_password()) {
            KeyringRead::Found(hex_key) => {
                info!("Loaded existing master key from native keychain");
                Ok(hex_key)
            }
            // Only NoEntry is a genuine miss: no key exists yet, so
            // generating one is safe.
            KeyringRead::Missing => {
                info!("Generating new master key and storing in native keychain");
                let key: [u8; 32] = rand::random();
                let hex_key = hex::encode(key);
                if let Err(e) = entry.set_password(&hex_key) {
                    tracing::warn!(
                        "Failed to save key to OS keyring: {e}. Falling back to file-based key."
                    );
                    return Self::get_or_create_master_key_file_fallback();
                }
                Ok(hex_key)
            }
            // The credential store itself is unreachable (e.g. no Secret
            // Service on the session bus), so it cannot be holding a key we
            // created: use the file-based key instead.
            KeyringRead::Unavailable(e) => {
                tracing::warn!("OS keyring unavailable: {e}. Falling back to file-based key.");
                Self::get_or_create_master_key_file_fallback()
            }
            // Locked/denied or anything unexpected: the store may still hold
            // a live key we failed to read. Generating a replacement would
            // make the existing database permanently undecryptable - the
            // same failure mode the macOS keychain path refuses to risk.
            KeyringRead::Refuse(e) => Err(DbError::KeychainCli(format!(
                "Could not read the existing SQLCipher master key: {e}. \
                 Refusing to generate a replacement, because that would \
                 make the database permanently unreadable. Fix keyring \
                 access and retry."
            ))),
        }
    }

    #[cfg(all(feature = "sqlcipher", not(target_os = "macos")))]
    fn read_fallback_key_file() -> Option<String> {
        let key_path = crate::platform::data_dir().join("bir_key.txt");
        match std::fs::read_to_string(key_path) {
            Ok(hex_key) if hex_key.len() == 64 => Some(hex_key),
            _ => None,
        }
    }

    #[cfg(all(feature = "sqlcipher", not(target_os = "macos")))]
    fn get_or_create_master_key_file_fallback() -> Result<String, DbError> {
        use tracing::info;
        let key_path = crate::platform::data_dir().join("bir_key.txt");

        if key_path.exists() {
            match std::fs::read_to_string(&key_path) {
                Ok(hex_key) if hex_key.len() == 64 => {
                    info!("Loaded master key from fallback file");
                    return Ok(hex_key);
                }
                _ => {
                    tracing::warn!("Fallback key file invalid or unreadable. Generating new key.");
                }
            }
        }

        info!("Generating new master key and storing in fallback file");
        let key: [u8; 32] = rand::random();
        let hex_key = hex::encode(key);
        std::fs::write(&key_path, &hex_key)?;

        // Try to secure the file on Linux by restricting permissions
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            if let Ok(mut perms) = std::fs::metadata(&key_path).map(|m| m.permissions()) {
                perms.set_mode(0o600);
                let _ = std::fs::set_permissions(&key_path, perms);
            }
        }

        Ok(hex_key)
    }

    /// Checkpoint WAL without consuming self.
    /// Flushes all data from the WAL file into the main database file.
    ///
    /// An error when that did not happen: another connection still reads an
    /// older snapshot (or holds the log) after [`CHECKPOINT_PATIENCE`] of
    /// retries. The main file alone then does not hold every commit, so a
    /// caller that copies it or deletes the log must stop.
    pub fn checkpoint(&self) -> Result<(), DbError> {
        checkpoint_connection(&self.conn)
    }

    /// Consume self and close cleanly after a WAL checkpoint. The connection
    /// closes either way; a checkpoint that could not finish is the error
    /// (the log stays beside the file and SQLite replays it at the next open).
    pub fn close(self) -> Result<(), DbError> {
        let Database {
            conn, _owner_lock, ..
        } = self;
        let checkpointed = checkpoint_connection(&conn);
        let result = conn.close().map_err(|(_, e)| DbError::Sqlite(e));
        drop(_owner_lock);
        checkpointed.and(result)
    }

    /// Factory Reset: Deletes all data from the database.
    pub fn factory_reset(&self) -> Result<(), DbError> {
        self.conn.execute_batch(
            "DELETE FROM tax_deadlines;
             DELETE FROM announcements;
             DELETE FROM bir_notices;
             DELETE FROM penalties_cache;
             DELETE FROM profile_calendar_events;
             DELETE FROM profile_calendar_links;
             DELETE FROM profiles;
             DELETE FROM submissions;
             DELETE FROM legacy_filed_returns;
             DELETE FROM form_drafts;
             DELETE FROM data_providers;
             DELETE FROM submission_receipts;
             DELETE FROM receipt_mail_messages;
             DELETE FROM receipt_mail_skips;
             DELETE FROM job_queue;
             DELETE FROM settings;",
        )?;
        // Also vacuum to reclaim space and shrink file
        self.conn.execute_batch("VACUUM;")?;

        // Clean up temporary PDF directory
        let temp_pdf_dir = std::env::temp_dir().join("taxman-ebir-pdf");
        if temp_pdf_dir.exists() {
            let _ = std::fs::remove_dir_all(&temp_pdf_dir);
        }

        Ok(())
    }

    /// Retrieve a global setting value by key.
    pub fn get_setting(&self, key: &str) -> Result<Option<String>, DbError> {
        let mut stmt = self
            .conn
            .prepare("SELECT value FROM settings WHERE key = ?1")?;
        let mut rows = stmt.query(params![key])?;
        if let Some(row) = rows.next()? {
            Ok(Some(row.get(0)?))
        } else {
            Ok(None)
        }
    }

    /// Replace the setting `key` with `new` only while it still holds `old` (a rehash of the same secret: a value
    /// changed meanwhile is never overwritten). Answers whether it was replaced.
    pub fn replace_setting_if(&self, key: &str, old: &str, new: &str) -> Result<bool, DbError> {
        Ok(self.conn.execute(
            "UPDATE settings SET value = ?3 WHERE key = ?1 AND value = ?2",
            params![key, old, new],
        )? == 1)
    }

    /// Set a global setting value.
    pub fn set_setting(&self, key: &str, value: &str) -> Result<(), DbError> {
        self.conn.execute(
            "INSERT INTO settings (key, value) VALUES (?1, ?2)
             ON CONFLICT(key) DO UPDATE SET value = ?2",
            params![key, value],
        )?;
        Ok(())
    }

    /// Standing send grants, oldest first.
    pub fn list_send_grants(&self) -> Result<Vec<SendGrant>, DbError> {
        let Some(stored) = self.get_setting(SEND_GRANTS_KEY)? else {
            return Ok(Vec::new());
        };
        if stored.trim().is_empty() {
            return Ok(Vec::new());
        }
        serde_json::from_str(&stored).map_err(|error| {
            DbError::Other(format!("agent.send_grants is not a JSON array: {error}"))
        })
    }

    fn write_send_grants(&self, grants: &[SendGrant]) -> Result<(), DbError> {
        let stored = serde_json::to_string(grants)?;
        self.set_setting(SEND_GRANTS_KEY, &stored)
    }

    /// Record a standing OK. A repeat grant for the same taxpayer and form
    /// keeps the original time.
    pub fn grant_send(&self, tin: &str, form: &str) -> Result<SendGrant, DbError> {
        let tin = grant_tin(tin);
        let form = grant_form(form);
        if tin.len() != 14 {
            return Err(DbError::Other("a send grant needs the 14-digit TIN".into()));
        }
        if form.is_empty() {
            return Err(DbError::Other("a send grant needs a form code".into()));
        }
        let mut grants = self.list_send_grants()?;
        if let Some(existing) = grants
            .iter()
            .find(|grant| grant.tin == tin && grant.form == form)
        {
            return Ok(existing.clone());
        }
        let grant = SendGrant {
            tin,
            form,
            // #669: every stored timestamp in the one canonical UTC form, so the
            // places that sort or take the latest by text compare correctly.
            granted_at: chrono::Utc::now().format("%Y-%m-%d %H:%M:%S").to_string(),
        };
        grants.push(grant.clone());
        self.write_send_grants(&grants)?;
        Ok(grant)
    }

    /// Remove one standing OK. Missing grants are fine.
    pub fn revoke_send(&self, tin: &str, form: &str) -> Result<(), DbError> {
        let tin = grant_tin(tin);
        let form = grant_form(form);
        let grants = self.list_send_grants()?;
        let kept: Vec<SendGrant> = grants
            .into_iter()
            .filter(|grant| !(grant.tin == tin && grant.form == form))
            .collect();
        self.write_send_grants(&kept)
    }

    /// Whether the assistant may file `form` for `tin` without asking again.
    pub fn has_send_grant(&self, tin: &str, form: &str) -> Result<bool, DbError> {
        let tin = grant_tin(tin);
        let form = grant_form(form);
        Ok(self
            .list_send_grants()?
            .iter()
            .any(|grant| grant.tin == tin && grant.form == form))
    }

    /// Set a global setting only if it is not set yet, atomically; whether
    /// this call set it (a one-time notice's seen flag: of two callers, one
    /// gets `true`).
    pub fn insert_setting_if_absent(&self, key: &str, value: &str) -> Result<bool, DbError> {
        let inserted = self.conn.execute(
            "INSERT INTO settings (key, value) VALUES (?1, ?2)
             ON CONFLICT(key) DO NOTHING",
            params![key, value],
        )?;
        Ok(inserted == 1)
    }

    /// Delete a global setting value.
    pub fn delete_setting(&self, key: &str) -> Result<(), DbError> {
        self.conn
            .execute("DELETE FROM settings WHERE key = ?1", params![key])?;
        Ok(())
    }

    /// The `(key, value)` pairs of every setting whose key starts with
    /// `prefix` (compared as text: `_` and `%` are not wildcards), in key
    /// order.
    pub fn settings_with_prefix(&self, prefix: &str) -> Result<Vec<(String, String)>, DbError> {
        let mut stmt = self.conn.prepare(
            "SELECT key, value FROM settings WHERE substr(key, 1, length(?1)) = ?1 ORDER BY key",
        )?;
        let rows = stmt
            .query_map(params![prefix], |row| {
                Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
            })?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(rows)
    }

    /// The stored override entries, each as its own stored text (`None` when
    /// none are stored; `Err` when the setting is not a JSON array).
    fn stored_override_entries(&self) -> Result<Option<Vec<String>>, DbError> {
        let Some(stored) = self.get_setting("deadline_overrides")? else {
            return Ok(None);
        };
        split_json_array(&stored)
            .map(|entries| Some(entries.into_iter().map(str::to_string).collect()))
            .ok_or_else(|| DbError::Other("stored deadline overrides are not a JSON array".into()))
    }

    /// Retrieve deadline overrides stored in the settings table. An entry
    /// that cannot be read is skipped (and logged), never the whole list
    /// (decision P5-10); [`Self::damaged_deadline_overrides`] lists it.
    pub fn get_deadline_overrides(&self) -> Vec<crate::calendar_rules::DeadlineOverride> {
        let entries = match self.stored_override_entries() {
            Ok(Some(entries)) => entries,
            Ok(None) => return Vec::new(),
            Err(error) => {
                tracing::warn!(%error, "deadline overrides unreadable");
                return Vec::new();
            }
        };
        entries
            .iter()
            .enumerate()
            .filter_map(|(index, entry)| match serde_json::from_str(entry) {
                Ok(read) => Some(read),
                Err(error) => {
                    tracing::warn!(index, %error, "deadline override entry unreadable; skipped, kept as stored");
                    None
                }
            })
            .collect()
    }

    /// The stored `deadline_overrides` value exists but is not a JSON array
    /// at all: no entry can be listed, and [`Self::set_deadline_overrides`]
    /// refuses to write over it (decision P5-10).
    pub fn deadline_overrides_unreadable(&self) -> bool {
        self.stored_override_entries().is_err()
    }

    /// The stored override entries that cannot be read, each as its stored
    /// text (decision P5-10: shown, and kept as stored by every save).
    pub fn damaged_deadline_overrides(&self) -> Vec<String> {
        self.damaged_deadline_overrides_checked()
            .unwrap_or_default()
    }

    /// Persist deadline overrides to the settings table. An entry stored
    /// before that cannot be read is kept, byte for byte, ahead of the
    /// written ones: a save never drops or rewrites it (decision P5-10). A
    /// stored value that is not a JSON array at all is not overwritten.
    pub fn set_deadline_overrides(
        &self,
        overrides: &[crate::calendar_rules::DeadlineOverride],
    ) -> Result<(), DbError> {
        let mut entries = self.damaged_deadline_overrides_checked()?;
        for entry in overrides {
            entries.push(serde_json::to_string(entry).map_err(|e| DbError::Other(e.to_string()))?);
        }
        self.set_setting("deadline_overrides", &format!("[{}]", entries.join(",")))?;
        self.request_google_calendar_sync()
    }

    /// [`Self::damaged_deadline_overrides`], failing when the stored value is
    /// not an array (so a save refuses rather than overwrite it).
    fn damaged_deadline_overrides_checked(&self) -> Result<Vec<String>, DbError> {
        Ok(self
            .stored_override_entries()?
            .unwrap_or_default()
            .into_iter()
            .filter(|entry| {
                serde_json::from_str::<crate::calendar_rules::DeadlineOverride>(entry).is_err()
            })
            .collect())
    }

    /// Seed the official non-working holidays the app ships
    /// ([`crate::official_holidays::OFFICIAL_HOLIDAY_YEARS`]) into the stored
    /// deadline overrides (decision D8a). Returns how many were added.
    pub fn seed_official_holidays(&self) -> Result<usize, DbError> {
        self.seed_holidays_from(crate::official_holidays::OFFICIAL_HOLIDAY_YEARS)
    }

    /// [`Self::seed_official_holidays`] for an explicit list of years.
    /// Returns how many overrides were appended.
    ///
    /// Per holiday date and form code:
    /// - a code an existing override already covers on that date (its
    ///   `original_deadline` and `affected_form_codes`) keeps that override
    ///   and is not seeded, so one saved override for one form blocks the
    ///   holiday for that form only;
    /// - each (date, code) is offered once, recorded under
    ///   [`HOLIDAY_SEED_LEDGER_KEY`] as `YYYY-MM-DD|CODE`, so a re-run adds
    ///   only new years, dates and codes, and a seed the user deleted is not
    ///   brought back. A pair the user's own override covers is recorded as
    ///   offered too, so deleting that override later does not restore the
    ///   holiday for it. A ledger entry of the earlier format (`YYYY-MM-DD`
    ///   alone) counts as offered for every form on that date;
    /// - what is left for a date is appended as one override.
    ///
    /// Stored overrides are never modified, removed or re-identified: the
    /// stored JSON text is kept byte for byte (unknown keys included) and
    /// the new entries are appended to it. Overrides or a ledger that do
    /// not parse stop the seeding. Both settings are read and written in one
    /// immediate transaction.
    pub fn seed_holidays_from(
        &self,
        years: &[crate::official_holidays::HolidayYear],
    ) -> Result<usize, DbError> {
        use std::collections::BTreeSet;
        let tx = rusqlite::Transaction::new_unchecked(
            &self.conn,
            rusqlite::TransactionBehavior::Immediate,
        )?;
        let stored = self.get_setting("deadline_overrides")?;
        let existing: Vec<serde_json::Value> = match stored.as_deref() {
            None => Vec::new(),
            Some(json) => match serde_json::from_str::<serde_json::Value>(json) {
                Ok(serde_json::Value::Array(entries)) => entries,
                _ => {
                    tracing::warn!("stored deadline overrides do not parse; holidays not seeded");
                    return Ok(0);
                }
            },
        };
        let ledger: BTreeSet<String> = match self.get_setting(HOLIDAY_SEED_LEDGER_KEY)? {
            None => BTreeSet::new(),
            Some(json) => match serde_json::from_str(&json) {
                Ok(ledger) => ledger,
                Err(error) => {
                    tracing::warn!(%error, "the holiday seed ledger does not parse; holidays not seeded");
                    return Ok(0);
                }
            },
        };
        let mut covered: BTreeSet<(String, String)> = BTreeSet::new();
        let mut ids: BTreeSet<String> = BTreeSet::new();
        for entry in &existing {
            if let Some(id) = entry.get("id").and_then(serde_json::Value::as_str) {
                ids.insert(id.to_string());
            }
            let Some(date) = entry
                .get("original_deadline")
                .and_then(serde_json::Value::as_str)
            else {
                continue;
            };
            for code in entry
                .get("affected_form_codes")
                .and_then(serde_json::Value::as_array)
                .into_iter()
                .flatten()
                .filter_map(serde_json::Value::as_str)
            {
                covered.insert((date.to_string(), code.to_string()));
            }
        }
        let mut offered = ledger.clone();
        let mut appended = Vec::new();
        for mut seed in crate::official_holidays::holiday_overrides(years) {
            let date = seed.original_deadline.to_string();
            let legacy = ledger.contains(&date);
            seed.affected_form_codes.retain(|code| {
                let new = offered.insert(format!("{date}|{code}"));
                new && !legacy && !covered.contains(&(date.clone(), code.clone()))
            });
            if seed.affected_form_codes.is_empty() {
                continue;
            }
            let base = seed.id.clone();
            let mut n = 2;
            while ids.contains(&seed.id) {
                seed.id = format!("{base}-{n}");
                n += 1;
            }
            ids.insert(seed.id.clone());
            appended.push(seed);
        }
        if appended.is_empty() && offered == ledger {
            return Ok(0);
        }
        if !appended.is_empty() {
            let json = append_json_entries(stored.as_deref(), existing.is_empty(), &appended)?;
            self.set_setting("deadline_overrides", &json)?;
        }
        if offered != ledger {
            let json =
                serde_json::to_string(&offered).map_err(|e| DbError::Other(e.to_string()))?;
            self.set_setting(HOLIDAY_SEED_LEDGER_KEY, &json)?;
        }
        tx.commit()?;
        if !appended.is_empty() {
            let _ = self.request_google_calendar_sync();
        }
        Ok(appended.len())
    }
}

/// Settings key of the (holiday date, form code) pairs
/// [`Database::seed_holidays_from`] has offered: a JSON array of
/// `YYYY-MM-DD|CODE`.
pub const HOLIDAY_SEED_LEDGER_KEY: &str = "official_holidays_seeded";

/// The top-level elements of a JSON array, each as its exact text (trimmed
/// of the whitespace around it). `None` unless `text` is one well-formed
/// JSON array.
fn split_json_array(text: &str) -> Option<Vec<&str>> {
    if !matches!(
        serde_json::from_str::<serde_json::Value>(text),
        Ok(serde_json::Value::Array(_))
    ) {
        return None;
    }
    let body = text.trim();
    let inner = &body[1..body.len() - 1];
    let (mut depth, mut in_string, mut escaped, mut start) = (0i32, false, false, 0usize);
    let mut out = Vec::new();
    for (index, c) in inner.char_indices() {
        if in_string {
            match (escaped, c) {
                (true, _) => escaped = false,
                (false, '\\') => escaped = true,
                (false, '"') => in_string = false,
                _ => {}
            }
            continue;
        }
        match c {
            '"' => in_string = true,
            '[' | '{' => depth += 1,
            ']' | '}' => depth -= 1,
            ',' if depth == 0 => {
                out.push(inner[start..index].trim());
                start = index + 1;
            }
            _ => {}
        }
    }
    let last = inner[start..].trim();
    if !last.is_empty() {
        out.push(last);
    }
    Some(out)
}

/// `stored` (a JSON array, or nothing) with `entries` appended, every
/// stored byte before the closing bracket kept as it is.
fn append_json_entries<T: serde::Serialize>(
    stored: Option<&str>,
    stored_is_empty: bool,
    entries: &[T],
) -> Result<String, DbError> {
    let items = entries
        .iter()
        .map(serde_json::to_string)
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| DbError::Other(e.to_string()))?
        .join(",");
    let Some(stored) = stored else {
        return Ok(format!("[{items}]"));
    };
    // The array's closing bracket is its last one (only whitespace can
    // follow it in JSON that parsed); the bytes after it are kept too.
    let close = stored
        .rfind(']')
        .ok_or_else(|| DbError::Other("stored deadline overrides are not an array".into()))?;
    let (head, tail) = (&stored[..close], &stored[close + 1..]);
    let separator = if stored_is_empty { "" } else { "," };
    Ok(format!("{head}{separator}{items}]{tail}"))
}

// =========================================================================
// Utility functions
// =========================================================================

pub fn parse_2551q_period(period: &str) -> Option<(u16, u8)> {
    let q_pos = period.rfind('Q')?;
    let quarter = period[q_pos + 1..].parse::<u8>().ok()?;
    let before_q = &period[..q_pos];
    let year_str = before_q.get(before_q.len().saturating_sub(4)..)?;
    let year = year_str.parse::<u16>().ok()?;
    Some((year, quarter))
}

// =========================================================================
// Tests
// =========================================================================

#[cfg(all(test, target_os = "macos"))]
mod keychain_miss_tests {
    use super::{SECURITY_ERR_ITEM_NOT_FOUND, keychain_miss_is_genuine};

    // This predicate decides whether the app may generate a new SQLCipher
    // master key. Say yes when a key actually exists but is merely unreadable
    // and the app overwrites it, making the encrypted database permanently
    // unopenable. Every case below is a real failure mode of `security(1)`.

    #[test]
    fn exit_44_is_the_only_genuine_miss() {
        assert!(keychain_miss_is_genuine(Some(SECURITY_ERR_ITEM_NOT_FOUND)));
        assert_eq!(SECURITY_ERR_ITEM_NOT_FOUND, 44);
    }

    #[test]
    fn authorization_denied_is_not_a_miss() {
        // The user dismissed or denied the keychain prompt. A key exists.
        assert!(!keychain_miss_is_genuine(Some(51)));
        assert!(!keychain_miss_is_genuine(Some(1)));
    }

    #[test]
    fn success_is_not_a_miss() {
        assert!(!keychain_miss_is_genuine(Some(0)));
    }

    #[test]
    fn killed_by_signal_is_not_a_miss() {
        // No exit code at all. An unknown failure must never read as "absent".
        assert!(!keychain_miss_is_genuine(None));
    }

    #[test]
    fn no_other_code_in_a_wide_sweep_is_treated_as_a_miss() {
        for code in -128..=255 {
            if code == SECURITY_ERR_ITEM_NOT_FOUND {
                continue;
            }
            assert!(
                !keychain_miss_is_genuine(Some(code)),
                "exit {code} must not be treated as a missing key"
            );
        }
    }
}

/// Outcome of reading the SQLCipher master key from the OS credential store.
#[cfg(all(
    feature = "sqlcipher",
    not(target_os = "macos"),
    not(target_os = "android")
))]
#[derive(Debug, PartialEq, Eq)]
enum KeyringRead {
    Found(String),
    Missing,
    Unavailable(String),
    Refuse(String),
}

#[cfg(all(
    feature = "sqlcipher",
    not(target_os = "macos"),
    not(target_os = "android")
))]
fn classify_keyring_read(result: Result<String, keyring::Error>) -> KeyringRead {
    match result {
        Ok(hex_key) => KeyringRead::Found(hex_key),
        Err(keyring::Error::NoEntry) => KeyringRead::Missing,
        // keyring maps D-Bus connection/service errors to PlatformFailure;
        // a locked collection or dismissed prompt is NoStorageAccess and
        // must not be treated as "no store".
        Err(e @ keyring::Error::PlatformFailure(_)) => KeyringRead::Unavailable(e.to_string()),
        Err(e) => KeyringRead::Refuse(e.to_string()),
    }
}

#[cfg(feature = "test-support")]
impl Database {
    /// The raw connection, for another crate's test fixtures only (see the
    /// `test-support` feature).
    pub fn conn_for_tests(&self) -> &Connection {
        &self.conn
    }
}

#[cfg(test)]
mod tests {
    /// SQLite writes its own error text (here a trigger's RAISE message),
    /// which can carry a TIN written as 13 solid digits. The general log
    /// masking keeps that shape as a timestamp, so the database error text
    /// must go through the TIN-aware masking. The keychain CLI's stderr is
    /// another program's error output embedded in a database error the same
    /// way.
    /// #669 box 5: every stored timestamp is written in the one canonical UTC form
    /// `YYYY-MM-DD HH:MM:SS`, so text sorting and latest-by-text compare correctly.
    /// A send grant's time must not be an RFC 3339 string with its own shape.
    #[test]
    fn a_send_grants_time_is_stored_in_the_canonical_form() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("grants.db");
        let db = super::Database::open(&path).unwrap();
        let grant = db.grant_send("12345678900000", "1601C").unwrap();
        let canonical = crate::db::taxpayers::canonical_stored_timestamp(&grant.granted_at);
        assert_eq!(
            canonical.as_deref(),
            Some(grant.granted_at.as_str()),
            "granted_at {:?} is not already in the canonical stored form",
            grant.granted_at
        );
        assert!(
            !grant.granted_at.contains('T') && !grant.granted_at.ends_with('Z'),
            "granted_at {:?} carries the RFC 3339 shape",
            grant.granted_at
        );
    }

    #[test]
    fn database_error_text_is_masked_as_tin_bearing() {
        let conn = rusqlite::Connection::open_in_memory().unwrap();
        conn.execute_batch(
            "CREATE TABLE t(x);
             CREATE TRIGGER tin_guard BEFORE INSERT ON t BEGIN
                 SELECT RAISE(ABORT, 'row refused for TIN 1234567890000');
             END;",
        )
        .unwrap();
        let error = conn.execute("INSERT INTO t VALUES (1)", []).unwrap_err();
        let text = super::DbError::from(error).to_string();
        assert!(!text.contains("1234567890000"), "{text}");
        assert!(text.contains("***-***-789-0000"), "{text}");

        let cli = super::DbError::KeychainCli("exit 1: tin 1234567890000 unreadable".to_string());
        let text = cli.to_string();
        assert!(!text.contains("1234567890000"), "{text}");
        assert!(text.contains("***-***-789-0000"), "{text}");
    }

    #[test]
    fn change_counters_stay_idle_for_reads_and_detect_local_and_external_writes() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("changes.db");
        let db = super::Database::open(&path).unwrap();
        let first = (db.total_changes(), db.data_version());
        db.get_setting("theme").unwrap();
        assert_eq!((db.total_changes(), db.data_version()), first);
        db.set_setting("theme", "Dark").unwrap();
        assert!(db.total_changes() > first.0);
        assert_eq!(db.data_version(), first.1);
        let other = super::Database::open(&path).unwrap();
        let before_external = (db.total_changes(), db.data_version());
        other.set_setting("theme", "Light").unwrap();
        assert_eq!(db.total_changes(), before_external.0);
        assert_ne!(db.data_version(), before_external.1);
    }

    #[cfg(all(
        feature = "sqlcipher",
        not(target_os = "macos"),
        not(target_os = "android")
    ))]
    #[test]
    fn keyring_read_falls_back_only_when_store_is_unreachable() {
        use super::{KeyringRead, classify_keyring_read};
        let key = "ab".repeat(32);
        assert_eq!(
            classify_keyring_read(Ok(key.clone())),
            KeyringRead::Found(key)
        );
        assert_eq!(
            classify_keyring_read(Err(keyring::Error::NoEntry)),
            KeyringRead::Missing
        );
        // No Secret Service on the bus surfaces as PlatformFailure.
        let unreachable =
            keyring::Error::PlatformFailure("org.freedesktop.DBus.Error.ServiceUnknown".into());
        assert!(matches!(
            classify_keyring_read(Err(unreachable)),
            KeyringRead::Unavailable(_)
        ));
        // A locked collection may still hold the live key: never regenerate.
        let locked = keyring::Error::NoStorageAccess("locked".into());
        assert!(matches!(
            classify_keyring_read(Err(locked)),
            KeyringRead::Refuse(_)
        ));
    }

    use super::*;
    use crate::naming::Tin;
    use crate::profile::TaxpayerProfile;
    #[cfg(feature = "sqlcipher")]
    use std::io::Write;
    use tempfile::NamedTempFile;

    // A mock keyring can be tricky in CI, so we might encounter issues depending on the runner.
    // Assuming macOS with user session or a mock environment.
    #[test]
    fn test_profile_crud() {
        let db_file = NamedTempFile::new().unwrap();
        // Since keyring depends on OS, this might fail in headless environments without a keychain.
        // For the sake of the test, we'll try to open it and skip if the OS keychain isn't available.
        let db = match Database::open(db_file.path()) {
            Ok(db) => db,
            Err(e) => {
                println!("Skipping test due to keyring unavailability: {:?}", e);
                return;
            }
        };

        let profile = TaxpayerProfile {
            confirmation_email: None,
            copy: None,
            id: None,
            full_name: "Code It Like Miley".into(),
            tin: Tin {
                segment1: "010".into(),
                segment2: "558".into(),
                segment3: "054".into(),
                branch: "000".into(),
            },
            rdo_code: "039".into(),
            line_of_business: "Software".into(),
            registered_address: "QC".into(),
            is_archived: false,
            email_tracking_enabled: false,
            email_auth_method: crate::profile::EmailAuthMethod::AppPassword,
            imap_email: None,
            imap_port: None,
            imap_host: None,
            test_notification_enabled: false,
            imap_app_password: None,
            imap_app_password_credential_id: None,
            imap_app_password_verified_key: None,
            imap_app_password_verified_at: None,
            oauth_access_token: None,
            oauth_refresh_token: None,
            profile_versions: vec![],
            compliance_source_mode: Default::default(),
            per_year_forms: Default::default(),
            zip_code: "1103".into(),
            phone: "0999".into(),
            email: "miley@example.com".into(),
            default_form_type: "2551Qv2018".into(),
            taxpayer_type: crate::profile::TaxpayerType::Individual,
            is_vat_registered: false,
            business_start_date: None,
            birth_date: None,
            tax_classification: None,
            eopt_tier: None,
            is_bmbe: false,
            is_gpp_partner: false,
            is_create_msme: false,
            is_expanded_withholding_agent: false,
            atc_codes: vec![],
            excise_tax_categories: vec![],
            tax_elections: vec![],
            has_employees: false,
            is_dormant: false,
            has_single_employer: false,
            withholds_compensation: false,
            withholds_expanded: false,
            withholds_final: false,
            is_top_withholding_agent: false,
            is_government_withholding_entity: false,
            registration_activity_status: Default::default(),
            profile_pin_hash: None,
            totp_secret: None,
        };

        db.save_profile(profile).expect("Failed to save profile");

        let retrieved = db
            .get_profile("010558054000")
            .expect("Failed to query")
            .expect("Profile not found");
        assert_eq!(retrieved.full_name, "Code It Like Miley");

        let list = db.list_profiles().expect("Failed to list");
        assert_eq!(list.len(), 1);

        db.delete_profile("010558054000").expect("Failed to delete");
        let list_after = db.list_profiles().expect("Failed to list");
        assert_eq!(list_after.len(), 0);
    }

    #[cfg(feature = "sqlcipher")]
    #[test]
    fn test_a_wrong_key_is_never_damage_and_never_quarantines() {
        let _turn = crate::db::room_path_test_turn();
        let db_file = NamedTempFile::new().unwrap();
        let other_key = "11".repeat(32);
        let connection = rusqlite::Connection::open(db_file.path()).unwrap();
        connection
            .execute_batch(&format!(
                "PRAGMA key = \"x'{other_key}'\"; CREATE TABLE wrong_key_probe (id INTEGER);"
            ))
            .unwrap();
        drop(connection);
        let before = std::fs::read(db_file.path()).unwrap();

        let error = match Database::open_or_recreate(db_file.path()) {
            Ok(_) => panic!("a database under another key opened"),
            Err(error) => error,
        };
        assert!(error.to_string().len() > 0);
        assert_eq!(std::fs::read(db_file.path()).unwrap(), before);
        assert_eq!(recovery_notice(db_file.path()).unwrap(), None);
        assert!(
            !db_file
                .path()
                .with_file_name(format!(
                    "{}.corrupt-1",
                    db_file.path().file_name().unwrap().to_string_lossy()
                ))
                .exists(),
            "a wrong key never renames the database"
        );
    }

    #[test]
    fn open_existing_read_only_never_creates_a_missing_database() {
        let directory = tempfile::tempdir().expect("temporary directory");
        let database_path = directory.path().join("missing.db");

        let error = match Database::open_existing_read_only(&database_path) {
            Ok(_) => panic!("a missing source database must fail closed"),
            Err(error) => error,
        };

        assert!(error.to_string().contains("does not exist"));
        assert!(!database_path.exists());
    }

    #[test]
    fn open_existing_read_only_rejects_source_writes() {
        let database_file = NamedTempFile::new().expect("temporary database");
        let database = Database::open(database_file.path()).expect("create encrypted database");
        database
            .set_setting("read_only_probe", "preserved")
            .expect("seed source database");
        database.close().expect("close source database");

        let read_only = Database::open_existing_read_only(database_file.path())
            .expect("open existing database read-only");
        assert_eq!(
            read_only
                .get_setting("read_only_probe")
                .expect("read setting"),
            Some("preserved".to_string())
        );
        assert!(
            read_only.set_setting("read_only_probe", "changed").is_err(),
            "the diagnostic connection must not modify the source database"
        );
    }

    #[test]
    fn app_database_path_defaults_to_data_dir_bir_data() {
        crate::test_env::with_var("BIR_DATABASE_PATH", None::<&str>, || {
            assert_eq!(app_database_path(), default_database_path());
            assert_eq!(
                default_database_path(),
                crate::platform::data_dir().join("bir_data.db")
            );
        });
        crate::test_env::with_var("BIR_DATABASE_PATH", Some(""), || {
            assert_eq!(app_database_path(), default_database_path());
        });
    }

    #[test]
    fn app_database_path_honors_bir_database_path_override() {
        let directory = tempfile::tempdir().expect("temporary directory");
        let override_path = directory.path().join("ci-bir.db");
        crate::test_env::with_var("BIR_DATABASE_PATH", Some(&override_path), || {
            assert_eq!(app_database_path(), override_path);
            assert_ne!(app_database_path(), default_database_path());
        });
    }

    /// Accounts-and-lock A1 (I3): an explicit database path is a single room
    /// only in a debug build or a test environment. Here (a debug test build)
    /// it is obeyed, and the device folder is its folder; the rule itself is
    /// checked for every build kind.
    #[test]
    fn an_explicit_database_path_is_a_single_room_in_debug_and_test_builds_only() {
        assert!(single_room_allowed_in(true, false));
        assert!(single_room_allowed_in(false, true));
        assert!(single_room_allowed_in(true, true));
        assert!(
            !single_room_allowed_in(false, false),
            "a release build outside a test environment has no single-room mode"
        );

        let named = tempfile::tempdir().expect("temporary directory");
        let from_env = named.path().join("env").join("bir_data.db");
        let in_process = named.path().join("thread").join("bir_data.db");
        crate::test_env::with_var("BIR_DATABASE_PATH", Some(&from_env), || {
            if cfg!(debug_assertions) || test_environment() {
                assert_eq!(single_room_database(), Some(from_env.clone()));
                assert_eq!(app_database_path(), from_env);
                assert_eq!(crate::platform::device_dir(), named.path().join("env"));
                set_database_path_override(Some(in_process.clone()));
                assert_eq!(single_room_database(), Some(in_process.clone()));
                assert_eq!(crate::platform::device_dir(), named.path().join("thread"));
                set_database_path_override(None);
            }
        });
    }

    /// Accounts-and-lock A1 (I3): in a release build outside a test
    /// environment, `BIR_DATABASE_PATH` and the in-process name are ignored:
    /// the legacy file and the real data folder answer. As account_gate's
    /// release test, this runs only under `cargo test --release`.
    #[cfg(not(debug_assertions))]
    #[test]
    fn database_path_override_is_ignored_in_release() {
        let named = tempfile::tempdir().expect("temporary directory");
        let path = named.path().join("bir_data.db");
        crate::test_env::with_vars(
            [
                ("EBIR_TEST_ENV", None),
                ("BIR_DATABASE_PATH", Some(path.to_str().expect("utf8"))),
            ],
            || {
                assert!(!single_room_allowed());
                assert_eq!(single_room_database(), None);
                assert_eq!(app_database_path(), default_database_path());
                set_database_path_override(Some(path.clone()));
                assert_eq!(app_database_path(), default_database_path());
                assert_eq!(crate::platform::device_dir(), crate::platform::data_dir());
                set_database_path_override(None);
            },
        );
    }

    /// An open room's file answers `app_database_path` on its thread; an
    /// explicit single-room name still wins, and closing the room gives the
    /// legacy file back.
    #[test]
    fn an_open_room_answers_the_database_path_until_it_closes() {
        let _turn = room_path_test_turn();
        let folder = tempfile::tempdir().expect("temporary directory");
        let room = folder.path().join("rooms").join("a").join("bir_data.db");
        let named = folder.path().join("named.db");
        crate::test_env::with_var("BIR_DATABASE_PATH", None::<&str>, || {
            set_open_room_database(Some(room.clone()));
            assert_eq!(app_database_path(), room);
            set_database_path_override(Some(named.clone()));
            assert_eq!(app_database_path(), named, "single-room mode wins");
            set_database_path_override(None);
            set_open_room_database(None);
            assert_eq!(app_database_path(), default_database_path());
        });
    }

    /// An in-process database path answers on the thread that named it, wins
    /// over `BIR_DATABASE_PATH` there, and clearing it gives the environment
    /// back. (It used to answer for every thread of the process; a second
    /// engine naming its own file repointed the first. Now it is per thread,
    /// like the database slot: another thread sees the environment, and one
    /// that must see the name is handed it, see the next two tests.)
    #[test]
    fn an_in_process_database_path_wins_over_the_environment() {
        let _turn = crate::db::room_path_test_turn();
        let named = tempfile::tempdir().expect("temporary directory");
        let from_env = named.path().join("from-env.db");
        let in_process = named.path().join("in-process.db");
        crate::test_env::with_var("BIR_DATABASE_PATH", Some(&from_env), || {
            assert_eq!(app_database_path(), from_env);
            set_database_path_override(Some(in_process.clone()));
            let seen_elsewhere = std::thread::spawn(|| {
                crate::test_env::inherit_write_scope();
                app_database_path()
            })
            .join()
            .unwrap();
            let seen_here = app_database_path();
            set_database_path_override(None);
            assert_eq!(seen_here, in_process);
            assert_eq!(seen_elsewhere, from_env, "a per-thread setting");
            assert_eq!(app_database_path(), from_env);
        });
    }

    /// Two threads (two engines) each name their own database; neither
    /// repoints the other, in whichever order they name and read.
    #[test]
    fn a_second_thread_naming_its_database_does_not_repoint_the_first() {
        let named = tempfile::tempdir().expect("temporary directory");
        let first_file = named.path().join("first.db");
        let second_file = named.path().join("second.db");
        crate::test_env::with_var_scoped("BIR_DATABASE_PATH", None::<&str>, || {
            let (named_tx, named_rx) = std::sync::mpsc::channel();
            let (go_tx, go_rx) = std::sync::mpsc::channel::<()>();
            let first = {
                let first_file = first_file.clone();
                std::thread::spawn(move || {
                    set_database_path_override(Some(first_file.clone()));
                    named_tx.send(()).unwrap();
                    go_rx.recv().unwrap();
                    let after_the_second = app_database_path();
                    set_database_path_override(None);
                    (after_the_second, app_database_path())
                })
            };
            named_rx.recv().unwrap();
            let second = {
                let second_file = second_file.clone();
                std::thread::spawn(move || {
                    set_database_path_override(Some(second_file));
                    app_database_path()
                })
                .join()
                .unwrap()
            };
            go_tx.send(()).unwrap();
            let (first_after, first_cleared) = first.join().unwrap();

            assert_eq!(second, second_file);
            assert_eq!(
                first_after, first_file,
                "the second thread repointed the first"
            );
            assert_eq!(first_cleared, default_database_path());
            assert_eq!(
                app_database_path(),
                default_database_path(),
                "this thread named nothing"
            );
        });
    }

    /// A thread started by one that named a database is given the name
    /// explicitly, for the length of its work, and keeps its own afterwards.
    #[test]
    fn a_thread_started_for_this_one_runs_under_its_database_name_when_given_it() {
        let named = tempfile::tempdir().expect("temporary directory");
        let mine = named.path().join("mine.db");
        let its_own = named.path().join("its-own.db");
        crate::test_env::with_var_scoped("BIR_DATABASE_PATH", None::<&str>, || {
            set_database_path_override(Some(mine.clone()));
            let handed = capture_database_path_override();
            let uninformed = std::thread::spawn(app_database_path).join().unwrap();
            let informed = {
                let its_own = its_own.clone();
                std::thread::spawn(move || {
                    set_database_path_override(Some(its_own.clone()));
                    let during = handed.run(app_database_path);
                    (during, app_database_path())
                })
                .join()
                .unwrap()
            };
            // The same capture, taken again when this thread names nothing.
            set_database_path_override(None);
            let nothing = capture_database_path_override();
            let named_nothing = std::thread::spawn({
                let its_own = its_own.clone();
                move || {
                    set_database_path_override(Some(its_own));
                    nothing.run(app_database_path)
                }
            })
            .join()
            .unwrap();

            assert_eq!(
                uninformed,
                default_database_path(),
                "a thread does not inherit it"
            );
            assert_eq!(informed.0, mine, "told explicitly, it works under the name");
            assert_eq!(informed.1, its_own, "and keeps its own afterwards");
            assert_eq!(named_nothing, default_database_path());
        });
    }

    /// `test_environment` reads `EBIR_TEST_ENV` the way the transport does when
    /// it decides on a dry run: with a live acknowledgement and nothing else
    /// asking for a dry run, the transport is a dry run exactly when
    /// `test_environment` is true.
    #[test]
    fn test_environment_agrees_with_the_transport() {
        for (value, expected) in [
            (None, false),
            (Some(""), false),
            (Some("1"), true),
            (Some(" TRUE "), true),
            (Some("yes"), true),
            (Some("On"), true),
            (Some("0"), false),
            (Some("false"), false),
            (Some("no"), false),
            (Some("off"), false),
            (Some("2"), false),
            (Some("enabled"), false),
        ] {
            crate::test_env::with_vars(
                [
                    ("EBIR_TEST_ENV", value),
                    ("BIR_SFTP_DRY_RUN", None),
                    ("BIR_SFTP_LIVE", Some("1")),
                    ("BIR_SFTP_HOST", None),
                ],
                || {
                    assert_eq!(test_environment(), expected, "{value:?}");
                    assert_eq!(
                        crate::transport::is_sftp_dry_run(),
                        expected,
                        "the transport reads {value:?} differently"
                    );
                },
            );
        }
    }

    /// The folder the app started in holds a non-empty `bir_data.db` and the
    /// target does not exist yet. The SQLCipher build adopts that file (old
    /// bootstrap, unchanged); the plain build never copies it.
    #[test]
    fn a_database_in_the_start_folder_is_copied_only_by_the_sqlcipher_build() {
        let start = tempfile::tempdir().expect("start folder");
        std::fs::write(start.path().join("bir_data.db"), b"stray bytes").expect("stray file");
        let target_folder = tempfile::tempdir().expect("target folder");
        let target = target_folder.path().join("nested").join("bir_data.db");

        prepare_app_database_file_from(&target, start.path());

        assert!(
            target.parent().unwrap().is_dir(),
            "the parent folder is made"
        );
        if cfg!(feature = "sqlcipher") {
            assert_eq!(std::fs::read(&target).expect("copied"), b"stray bytes");
        } else {
            assert!(!target.exists(), "the plain build copied a stray file");
        }

        // A target that exists is never overwritten, in either build.
        std::fs::write(&target, b"mine").expect("target");
        prepare_app_database_file_from(&target, start.path());
        assert_eq!(std::fs::read(&target).unwrap(), b"mine");
    }

    #[test]
    fn open_live_database_is_file_backed_not_ephemeral() {
        let directory = tempfile::tempdir().expect("temporary directory");
        let db_path = directory.path().join("live.db");
        crate::test_env::with_var("BIR_DATABASE_PATH", Some(db_path.as_os_str()), || {
            let (db, opened, recovered) = open_live_database().expect("open live file db");
            assert_eq!(opened, db_path);
            assert!(recovered.is_none());
            assert!(db_path.is_file());
            db.set_setting("probe", "visible")
                .expect("write through the file-backed connection");
            drop(db);
            let reopened = Database::open(&db_path).expect("reopen file db");
            assert_eq!(
                reopened.get_setting("probe").expect("read"),
                Some("visible".into())
            );
        });
    }

    const EXTRA_YEAR: crate::official_holidays::HolidayYear =
        crate::official_holidays::HolidayYear {
            year: 2027,
            proclamation: Some("Test proclamation 2027"),
            days: &[
                crate::official_holidays::Holiday {
                    month: 1,
                    day: 1,
                    name: "New Year's Day",
                },
                crate::official_holidays::Holiday {
                    month: 6,
                    day: 14,
                    name: "Test Monday holiday",
                },
            ],
        };

    fn ymd(y: i32, m: u32, d: u32) -> chrono::NaiveDate {
        chrono::NaiveDate::from_ymd_opt(y, m, d).unwrap()
    }

    #[test]
    fn first_run_seeds_every_shipped_holiday() {
        let db = Database::open_in_memory_for_tests().unwrap();
        let shipped: usize = crate::official_holidays::OFFICIAL_HOLIDAY_YEARS
            .iter()
            .map(|year| year.days.len())
            .sum();
        assert!(shipped > 0);
        assert_eq!(db.seed_official_holidays().unwrap(), shipped);
        let overrides = db.get_deadline_overrides();
        assert_eq!(overrides.len(), shipped);
        let christmas = overrides
            .iter()
            .find(|o| o.original_deadline == ymd(2026, 12, 25))
            .expect("Christmas 2026 seeded");
        assert_eq!(christmas.id, "official-holiday-2026-12-25");
        assert_eq!(christmas.adjusted_deadline, ymd(2026, 12, 28));
        assert!(!christmas.source_reference.trim().is_empty());
        // A seeded holiday moves a deadline that lands on it: 1702Q Q3 (60
        // days after September 30) is due Sunday November 29, 2026, moved
        // to Monday the 30th, Bonifacio Day, and so on to December 1.
        let rows = crate::calendar_rules::DeadlineResolver::deadlines_for_forms(
            &["1702Q".to_string()],
            2026,
            &overrides,
        );
        let q3 = rows
            .iter()
            .find(|d| d.period.quarter() == Some(3))
            .expect("1702Q Q3");
        assert_eq!(q3.original_deadline_date(), Some(ymd(2026, 11, 29)));
        assert_eq!(q3.final_deadline_date(), Some(ymd(2026, 12, 1)));
    }

    #[test]
    fn a_second_run_adds_nothing() {
        let db = Database::open_in_memory_for_tests().unwrap();
        db.seed_official_holidays().unwrap();
        let first = db.get_setting("deadline_overrides").unwrap();
        assert_eq!(db.seed_official_holidays().unwrap(), 0);
        assert_eq!(db.get_setting("deadline_overrides").unwrap(), first);
    }

    #[test]
    fn a_saved_override_on_a_holiday_is_kept() {
        let db = Database::open_in_memory_for_tests().unwrap();
        let saved = crate::calendar_rules::DeadlineOverride {
            id: "user-christmas".to_string(),
            title: "Saved by the user".to_string(),
            source_reference: "RMC 99-2026".to_string(),
            affected_form_codes: vec!["1601C".to_string()],
            original_deadline: ymd(2026, 12, 25),
            adjusted_deadline: ymd(2027, 1, 4),
            affected_regions: Vec::new(),
            affected_taxpayer_types: Vec::new(),
            effective_from: None,
            effective_until: None,
            expires_at: None,
        };
        db.set_deadline_overrides(std::slice::from_ref(&saved))
            .unwrap();
        let stored = db.get_setting("deadline_overrides").unwrap().unwrap();
        let shipped = crate::official_holidays::OFFICIAL_HOLIDAY_YEARS[0]
            .days
            .len();
        // Every date is seeded: Christmas too, for every form but 1601C.
        assert_eq!(db.seed_official_holidays().unwrap(), shipped);
        let overrides = db.get_deadline_overrides();
        let christmas: Vec<_> = overrides
            .iter()
            .filter(|o| o.original_deadline == ymd(2026, 12, 25))
            .collect();
        assert_eq!(christmas.len(), 2);
        assert_eq!(
            christmas[0].id, "user-christmas",
            "saved overrides stay first"
        );
        assert_eq!(christmas[0].affected_form_codes, ["1601C"]);
        assert_eq!(christmas[0].adjusted_deadline, ymd(2027, 1, 4));
        assert_eq!(christmas[0].source_reference, "RMC 99-2026");
        assert_eq!(christmas[1].id, "official-holiday-2026-12-25");
        assert!(
            !christmas[1]
                .affected_form_codes
                .iter()
                .any(|c| c == "1601C")
        );
        assert!(
            christmas[1]
                .affected_form_codes
                .iter()
                .any(|c| c == "0619E")
        );
        let after = db.get_setting("deadline_overrides").unwrap().unwrap();
        assert!(
            after.starts_with(stored.trim_end().strip_suffix(']').unwrap()),
            "the saved entry's stored text is kept"
        );
        // The user's date moves 1601C; the seed moves the other forms.
        let codes = ["1601C".to_string(), "0619E".to_string()];
        let rows =
            crate::calendar_rules::DeadlineResolver::deadlines_for_forms(&codes, 2026, &overrides);
        assert!(
            rows.iter()
                .all(|d| d.final_deadline_date() != Some(ymd(2026, 12, 25)))
        );
    }

    /// The desktop's former 2026 seed (13 form codes, random ids, cited
    /// "RR 2026-001") as an install holds it: kept byte for byte, and the
    /// holiday added for every form it did not cover.
    #[test]
    fn the_former_desktop_seed_is_kept_and_completed_for_the_other_forms() {
        let db = Database::open_in_memory_for_tests().unwrap();
        let old_codes = [
            "2000", "0619E", "0619F", "1601C", "0620", "1606", "2551Q", "2550Q", "1701Q", "1601EQ",
            "1601FQ", "1602Q", "1603Q",
        ];
        let old = |id: &str, title: &str, original: &str, adjusted: &str| {
            serde_json::json!({
                "id": id, "title": title, "source_reference": "RR 2026-001",
                "affected_form_codes": old_codes, "original_deadline": original,
                "adjusted_deadline": adjusted, "affected_regions": [],
                "affected_taxpayer_types": [], "effective_from": null,
                "effective_until": null, "expires_at": null
            })
        };
        let stored = serde_json::to_string(&[
            old(
                "9b1c0f7e-0000-4000-8000-000000000001",
                "New Year's Day 2026",
                "2026-01-01",
                "2026-01-02",
            ),
            old(
                "9b1c0f7e-0000-4000-8000-000000000002",
                "Maundy Thursday 2026",
                "2026-04-02",
                "2026-04-03",
            ),
            old(
                "9b1c0f7e-0000-4000-8000-000000000003",
                "Good Friday 2026",
                "2026-04-03",
                "2026-04-06",
            ),
        ])
        .unwrap();
        db.set_setting("deadline_overrides", &stored).unwrap();
        let shipped = crate::official_holidays::OFFICIAL_HOLIDAY_YEARS[0]
            .days
            .len();
        assert_eq!(db.seed_official_holidays().unwrap(), shipped);
        let after = db.get_setting("deadline_overrides").unwrap().unwrap();
        assert!(
            after.starts_with(&stored[..stored.len() - 1]),
            "kept byte for byte"
        );
        let overrides = db.get_deadline_overrides();
        let jan1: Vec<_> = overrides
            .iter()
            .filter(|o| o.original_deadline == ymd(2026, 1, 1))
            .collect();
        assert_eq!(jan1.len(), 2);
        assert_eq!(jan1[0].affected_form_codes, old_codes);
        assert!(
            jan1[1]
                .affected_form_codes
                .iter()
                .all(|c| !old_codes.contains(&c.as_str()))
        );
        assert!(jan1[1].affected_form_codes.iter().any(|c| c == "2200C"));
        assert_eq!(db.seed_official_holidays().unwrap(), 0);
    }

    #[test]
    fn one_saved_override_for_one_form_blocks_the_holiday_for_that_form_only() {
        let db = Database::open_in_memory_for_tests().unwrap();
        db.set_setting(
            "deadline_overrides",
            r#"[{"id":"mine","title":"Mine","source_reference":"RMC","affected_form_codes":["2551Q"],"original_deadline":"2026-01-01","adjusted_deadline":"2026-01-05","affected_regions":[],"affected_taxpayer_types":[],"effective_from":null,"effective_until":null,"expires_at":null}]"#,
        )
        .unwrap();
        db.seed_official_holidays().unwrap();
        let overrides = db.get_deadline_overrides();
        let seeded = overrides
            .iter()
            .find(|o| o.id == "official-holiday-2026-01-01")
            .unwrap();
        assert!(!seeded.affected_form_codes.iter().any(|c| c == "2551Q"));
        assert!(seeded.affected_form_codes.iter().any(|c| c == "1601C"));
        let ledger: std::collections::BTreeSet<String> =
            serde_json::from_str(&db.get_setting(HOLIDAY_SEED_LEDGER_KEY).unwrap().unwrap())
                .unwrap();
        assert!(
            ledger.contains("2026-01-01|2551Q"),
            "offered, kept as the user's"
        );
        assert!(ledger.contains("2026-01-01|1601C"));
    }

    /// Review F21: an entry's keys this build does not know survive.
    #[test]
    fn an_override_with_an_extra_key_is_kept_exactly() {
        let db = Database::open_in_memory_for_tests().unwrap();
        let stored = "[ {\"id\":\"x\", \"note\": \"from a newer build\", \"original_deadline\":\"2026-03-03\",\"affected_form_codes\":[\"1601C\"]} ]\n";
        db.set_setting("deadline_overrides", stored).unwrap();
        assert!(db.seed_official_holidays().unwrap() > 0);
        let after = db.get_setting("deadline_overrides").unwrap().unwrap();
        assert!(after.starts_with("[ {\"id\":\"x\", \"note\": \"from a newer build\", \"original_deadline\":\"2026-03-03\",\"affected_form_codes\":[\"1601C\"]} ,{"));
        assert!(after.ends_with("]\n"), "the bytes after the array are kept");
        let parsed: serde_json::Value = serde_json::from_str(&after).unwrap();
        assert_eq!(parsed[0]["note"], "from a newer build");
    }

    /// Round 2, item 4: a ledger of the earlier format (dates alone) counts
    /// a date as offered for every form, so a seed deleted under it stays
    /// deleted, and a date it never offered is still seeded.
    #[test]
    fn a_legacy_ledger_date_keeps_a_deleted_seed_deleted() {
        let db = Database::open_in_memory_for_tests().unwrap();
        db.set_setting(HOLIDAY_SEED_LEDGER_KEY, r#"["2026-06-12"]"#)
            .unwrap();
        db.seed_official_holidays().unwrap();
        let overrides = db.get_deadline_overrides();
        assert!(
            overrides
                .iter()
                .all(|o| o.original_deadline != ymd(2026, 6, 12)),
            "Independence Day stays deleted"
        );
        assert!(
            overrides
                .iter()
                .any(|o| o.original_deadline == ymd(2026, 12, 25))
        );
        let ledger: std::collections::BTreeSet<String> =
            serde_json::from_str(&db.get_setting(HOLIDAY_SEED_LEDGER_KEY).unwrap().unwrap())
                .unwrap();
        assert!(ledger.contains("2026-06-12"), "the old entry is kept");
        assert!(ledger.contains("2026-06-12|1601C"));
        assert_eq!(db.seed_official_holidays().unwrap(), 0);
    }

    /// Round 2, item 13: a pair covered by the user's own override is
    /// recorded as offered, so deleting that override later does not bring
    /// the holiday back for that form.
    #[test]
    fn deleting_a_users_own_override_does_not_restore_the_holiday() {
        let db = Database::open_in_memory_for_tests().unwrap();
        db.set_setting(
            "deadline_overrides",
            r#"[{"id":"mine","title":"Mine","source_reference":"RMC","affected_form_codes":["2551Q"],"original_deadline":"2026-01-01","adjusted_deadline":"2026-01-05","affected_regions":[],"affected_taxpayer_types":[],"effective_from":null,"effective_until":null,"expires_at":null}]"#,
        )
        .unwrap();
        db.seed_official_holidays().unwrap();
        let mut overrides = db.get_deadline_overrides();
        overrides.retain(|o| o.id != "mine");
        db.set_deadline_overrides(&overrides).unwrap();
        assert_eq!(db.seed_official_holidays().unwrap(), 0);
        assert!(db.get_deadline_overrides().iter().all(|o| {
            o.original_deadline != ymd(2026, 1, 1)
                || !o.affected_form_codes.iter().any(|c| c == "2551Q")
        }));
    }

    #[test]
    fn a_ledger_that_does_not_parse_stops_the_seeding() {
        let db = Database::open_in_memory_for_tests().unwrap();
        db.set_setting(HOLIDAY_SEED_LEDGER_KEY, "{not a list")
            .unwrap();
        assert_eq!(db.seed_official_holidays().unwrap(), 0);
        assert_eq!(db.get_setting("deadline_overrides").unwrap(), None);
        assert_eq!(
            db.get_setting(HOLIDAY_SEED_LEDGER_KEY).unwrap().as_deref(),
            Some("{not a list"),
            "not reset to empty"
        );
    }

    /// The overrides and the ledger are written together or not at all.
    #[test]
    fn the_seed_writes_both_settings_in_one_transaction() {
        let db = Database::open_in_memory_for_tests().unwrap();
        db.conn
            .execute_batch(&format!(
                "CREATE TEMP TRIGGER refuse_ledger BEFORE INSERT ON settings
                 WHEN NEW.key = '{HOLIDAY_SEED_LEDGER_KEY}'
                 BEGIN SELECT RAISE(ABORT, 'ledger refused'); END;"
            ))
            .unwrap();
        assert!(db.seed_official_holidays().is_err());
        assert_eq!(
            db.get_setting("deadline_overrides").unwrap(),
            None,
            "the overrides write rolled back with the ledger's"
        );
        db.conn.execute_batch("DROP TRIGGER refuse_ledger").unwrap();
        assert!(db.seed_official_holidays().unwrap() > 0);
    }

    #[test]
    fn a_missing_year_is_added_and_nothing_else() {
        let db = Database::open_in_memory_for_tests().unwrap();
        let shipped = crate::official_holidays::OFFICIAL_HOLIDAY_YEARS;
        db.seed_holidays_from(shipped).unwrap();
        let before = db.get_deadline_overrides();
        let mut with_extra = shipped.to_vec();
        with_extra.push(EXTRA_YEAR);
        assert_eq!(db.seed_holidays_from(&with_extra).unwrap(), 2);
        let after = db.get_deadline_overrides();
        assert_eq!(after.len(), before.len() + 2);
        assert_eq!(
            after[..before.len()]
                .iter()
                .map(|o| (&o.id, o.original_deadline, o.adjusted_deadline))
                .collect::<Vec<_>>(),
            before
                .iter()
                .map(|o| (&o.id, o.original_deadline, o.adjusted_deadline))
                .collect::<Vec<_>>(),
            "the seeded years are unchanged"
        );
        let added: Vec<_> = after[before.len()..]
            .iter()
            .map(|o| (o.original_deadline, o.source_reference.as_str()))
            .collect();
        assert_eq!(
            added,
            [
                (ymd(2027, 1, 1), "Test proclamation 2027"),
                (ymd(2027, 6, 14), "Test proclamation 2027"),
            ]
        );
        assert_eq!(db.seed_holidays_from(&with_extra).unwrap(), 0);
    }

    #[test]
    fn a_seeded_holiday_the_user_deleted_is_not_brought_back() {
        let db = Database::open_in_memory_for_tests().unwrap();
        db.seed_official_holidays().unwrap();
        let mut overrides = db.get_deadline_overrides();
        overrides.retain(|o| o.original_deadline != ymd(2026, 6, 12));
        db.set_deadline_overrides(&overrides).unwrap();
        assert_eq!(db.seed_official_holidays().unwrap(), 0);
        assert!(
            db.get_deadline_overrides()
                .iter()
                .all(|o| o.original_deadline != ymd(2026, 6, 12))
        );
    }

    #[test]
    fn stored_overrides_that_do_not_parse_are_left_alone() {
        let db = Database::open_in_memory_for_tests().unwrap();
        db.set_setting("deadline_overrides", "not json").unwrap();
        assert_eq!(db.seed_official_holidays().unwrap(), 0);
        assert_eq!(
            db.get_setting("deadline_overrides").unwrap().as_deref(),
            Some("not json")
        );
    }

    /// Decision P5-10: three stored entries, the middle one damaged (no
    /// `title`). Two apply and the damaged one is listed; a save adding a
    /// fourth keeps the damaged one's exact bytes; the Calendar and the
    /// penalty clock see the two good ones.
    #[test]
    fn a_damaged_override_is_skipped_listed_and_kept() {
        let db = Database::open_in_memory_for_tests().unwrap();
        let good = |id: &str, code: &str, from: &str, to: &str| {
            format!(
                r#"{{"id":"{id}","title":"Good {id}","source_reference":"RMC","affected_form_codes":["{code}"],"original_deadline":"{from}","adjusted_deadline":"{to}","affected_regions":[],"affected_taxpayer_types":[],"effective_from":null,"effective_until":null,"expires_at":null}}"#
            )
        };
        let damaged = r#"{"id":"broken", "original_deadline":"2026-10-12",  "note":"no title"}"#;
        let stored = format!(
            "[{}, {damaged}, {}]",
            good("a", "1601C", "2026-10-12", "2026-10-20"),
            good("b", "0619E", "2026-11-10", "2026-11-12")
        );
        db.set_setting("deadline_overrides", &stored).unwrap();
        let read = db.get_deadline_overrides();
        assert_eq!(
            read.iter().map(|o| o.id.as_str()).collect::<Vec<_>>(),
            ["a", "b"]
        );
        assert_eq!(db.damaged_deadline_overrides(), [damaged]);
        // The Calendar sees the good entry: 1601C September moves to Oct 20.
        let rows = crate::calendar_rules::DeadlineResolver::deadlines_for_forms(
            &["1601C".to_string()],
            2026,
            &read,
        );
        let september = rows.iter().find(|d| d.period.month() == Some(9)).unwrap();
        assert_eq!(september.final_deadline_date(), Some(ymd(2026, 10, 20)));
        // And so does the penalty clock, which resolves from the same list.
        assert_eq!(
            crate::forms::penalty_items::resolve_due_date(
                "1601C",
                &crate::calendar_rules::DeadlinePeriod::Monthly {
                    taxable_year: 2026,
                    month: 9
                },
                &read
            ),
            Some(ymd(2026, 10, 20))
        );
        // A save adding a fourth keeps the damaged entry's bytes.
        let mut more = read.clone();
        let mut fourth = more[0].clone();
        fourth.id = "d".into();
        more.push(fourth);
        db.set_deadline_overrides(&more).unwrap();
        let after = db.get_setting("deadline_overrides").unwrap().unwrap();
        assert!(after.contains(damaged), "{after}");
        assert_eq!(db.get_deadline_overrides().len(), 3);
        assert_eq!(db.damaged_deadline_overrides(), [damaged]);
    }

    #[test]
    fn a_stored_value_that_is_not_an_array_is_not_overwritten() {
        let db = Database::open_in_memory_for_tests().unwrap();
        assert!(!db.deadline_overrides_unreadable());
        db.set_setting("deadline_overrides", "{not an array")
            .unwrap();
        assert!(db.get_deadline_overrides().is_empty());
        assert!(db.deadline_overrides_unreadable());
        assert!(db.damaged_deadline_overrides().is_empty());
        assert!(db.set_deadline_overrides(&[]).is_err());
        assert_eq!(
            db.get_setting("deadline_overrides").unwrap().as_deref(),
            Some("{not an array")
        );
        // An array again — even a damaged entry inside it — reads fine.
        db.set_setting("deadline_overrides", r#"[{"note":"x"}]"#)
            .unwrap();
        assert!(!db.deadline_overrides_unreadable());
        assert_eq!(db.damaged_deadline_overrides(), [r#"{"note":"x"}"#]);
    }

    #[test]
    fn open_live_database_seeds_the_shipped_holidays() {
        let directory = tempfile::tempdir().expect("temporary directory");
        let db_path = directory.path().join("seeded.db");
        crate::test_env::with_var("BIR_DATABASE_PATH", Some(db_path.as_os_str()), || {
            let (db, _, _) = open_live_database().expect("open live file db");
            assert!(
                db.get_deadline_overrides()
                    .iter()
                    .any(|o| o.id == "official-holiday-2026-01-01")
            );
        });
    }

    #[test]
    fn second_open_live_database_is_refused_until_first_drops() {
        let directory = tempfile::tempdir().expect("temporary directory");
        let db_path = directory.path().join("owned.db");
        crate::test_env::with_var("BIR_DATABASE_PATH", Some(db_path.as_os_str()), || {
            let (first, opened, _) = open_live_database().expect("first live owner");
            assert_eq!(opened, db_path);
            let error = match open_live_database() {
                Ok(_) => panic!("second live owner must fail"),
                Err(error) => error,
            };
            assert!(matches!(error, DbError::LiveDatabaseInUse(_)), "{error}");
            let serve_error = match open_serve_database() {
                Ok(_) => panic!("serve while GUI holds lock must fail"),
                Err(error) => error,
            };
            assert!(
                matches!(serve_error, DbError::LiveDatabaseInUse(_)),
                "{serve_error}"
            );
            drop(first);
            let (second, _, _) = open_live_database().expect("owner after drop");
            drop(second);
            open_serve_database().expect("serve after GUI drop");
        });
    }

    /// X1: the owner lock held for a whole stretch of work (`hold_owner_lock`, the claim's steps 1 to 4 or a
    /// whole-run hold) is the process's one holder. Opening the database in the same process gets it back, never a
    /// second system lock, so the app is not refused its own file; and the lock stays until the last holder goes.
    /// Without a hold, two takes in one process still refuse each other (two engines never both own the file).
    #[test]
    fn owner_lock_taken_twice_in_one_process_reuses_it() {
        let directory = tempfile::tempdir().expect("temporary directory");
        let db_path = directory.path().join("bir_data.db");
        crate::test_env::with_var("BIR_DATABASE_PATH", Some(db_path.as_os_str()), || {
            let hold = hold_owner_lock(&db_path).expect("the whole-run hold");
            let again = hold_owner_lock(&db_path).expect("a second hold is the same lock");
            let (db, opened, _) = open_live_database().expect("the app opens its own file");
            assert_eq!(opened, db_path);
            let (serve, _) = open_serve_database().expect("so does a serve open in this process");
            let take = try_acquire_live_owner_lock(&db_path).expect("a plain take reuses the hold");
            // Another spelling of the same file is the same lock.
            let spelled = directory.path().join(".").join("bir_data.db");
            let spelled =
                try_acquire_live_owner_lock(&spelled).expect("the same file, spelled apart");
            // A database import's reopen: the live file is let go (swapped for a placeholder) and opened again. The hold
            // spans it, so no other process can take the file in between, and the reopen gets the hold back.
            drop(db);
            assert!(
                matches!(
                    take_owner_lock_file(&live_owner_lock_path(&db_path), &db_path),
                    Err(DbError::LiveDatabaseInUse(_))
                ),
                "held between the release and the reopen"
            );
            let (reopened, _, _) = open_live_database().expect("the import's reopen");
            drop((reopened, serve, take, spelled, again));
            assert!(
                matches!(
                    take_owner_lock_file(&live_owner_lock_path(&db_path), &db_path),
                    Err(DbError::LiveDatabaseInUse(_))
                ),
                "the hold is still held"
            );
            drop(hold);

            // Nothing held: each take is its own lock, as before.
            let first = try_acquire_live_owner_lock(&db_path).expect("free once every holder went");
            assert!(matches!(
                try_acquire_live_owner_lock(&db_path),
                Err(DbError::LiveDatabaseInUse(_))
            ));
            drop(first);
            drop(try_acquire_live_owner_lock(&db_path).expect("free again"));
        });
    }

    /// X1: a bare file name and `./name` are one key, as they are one file.
    #[test]
    fn held_key_treats_a_bare_name_as_the_current_folder() {
        assert_eq!(
            held_key(Path::new("bir_data.db.owner.lock")),
            held_key(Path::new("./bir_data.db.owner.lock"))
        );
        assert!(held_key(Path::new("bir_data.db.owner.lock")).is_absolute());
    }

    /// X1: the holder is keyed by lock path, so two files (the legacy file and a room, later each room) are held at
    /// once in one process, each reused by its own takes and neither by the other's.
    #[test]
    fn two_owner_lock_paths_are_held_at_once() {
        let directory = tempfile::tempdir().expect("temporary directory");
        let legacy = directory.path().join("bir_data.db");
        let room = directory.path().join("rooms").join("a").join("bir_data.db");
        let legacy_hold = hold_owner_lock(&legacy).expect("the legacy file");
        let room_hold = hold_owner_lock(&room).expect("a room, at the same time");
        drop(try_acquire_live_owner_lock(&legacy).expect("the legacy hold reused"));
        drop(try_acquire_live_owner_lock(&room).expect("the room hold reused"));
        drop(room_hold);
        let room_again =
            try_acquire_live_owner_lock(&room).expect("the room is free once its hold went");
        assert!(
            matches!(
                try_acquire_live_owner_lock(&room),
                Err(DbError::LiveDatabaseInUse(_))
            ),
            "unheld, a second take refuses as before"
        );
        drop(
            try_acquire_live_owner_lock(&legacy)
                .expect("the legacy file is still held, and reused"),
        );
        drop((room_again, legacy_hold));
    }

    /// X1: a hold refuses every other process. The test runs itself as a child (another process) that tries the
    /// lock each way while this one holds it. (Unix flock here; the Windows share-mode path is proven on a Windows
    /// machine.)
    #[test]
    fn owner_lock_still_refuses_another_process() {
        const CHILD: &str = "BIR_CORE_OWNER_LOCK_CHILD";
        if let Some(path) = crate::test_env::var_os(CHILD) {
            let db_path = PathBuf::from(path);
            assert!(matches!(
                try_acquire_live_owner_lock(&db_path),
                Err(DbError::LiveDatabaseInUse(_))
            ));
            assert!(matches!(
                hold_owner_lock(&db_path),
                Err(DbError::LiveDatabaseInUse(_))
            ));
            assert!(matches!(
                open_serve_database_at(&db_path),
                Err(DbError::LiveDatabaseInUse(_))
            ));
            return;
        }
        let directory = tempfile::tempdir().expect("temporary directory");
        let db_path = directory.path().join("bir_data.db");
        let hold = hold_owner_lock(&db_path).expect("the hold");
        let status = std::process::Command::new(std::env::current_exe().expect("the test binary"))
            .args([
                "--exact",
                "db::tests::owner_lock_still_refuses_another_process",
                "--nocapture",
                "--test-threads=1",
            ])
            .env(CHILD, &db_path)
            .env("EBIR_TEST_ENV", "1")
            .env("BUWIZ_NO_KEYCHAIN", "1")
            .env("BIR_SFTP_DRY_RUN", "1")
            .env_remove("BIR_SFTP_LIVE")
            .env_remove("BIR_DATABASE_PATH")
            .status()
            .expect("the child process");
        assert!(status.success(), "another process took the held lock");
        // A second file handle on the lock file, as another process opens it, is refused too.
        let lock_path = live_owner_lock_path(&db_path);
        assert!(matches!(
            take_owner_lock_file(&lock_path, &db_path),
            Err(DbError::LiveDatabaseInUse(_))
        ));
        drop(hold);
        drop(take_owner_lock_file(&lock_path, &db_path).expect("free once the hold went"));
    }

    #[test]
    fn open_serve_database_does_not_quarantine() {
        let directory = tempfile::tempdir().expect("temporary directory");
        let db_path = directory.path().join("serve.db");
        crate::test_env::with_var("BIR_DATABASE_PATH", Some(db_path.as_os_str()), || {
            {
                let db = Database::open(&db_path).expect("seed");
                db.set_setting("probe", "keep").expect("write");
            }
            let (db, opened) = open_serve_database().expect("serve open");
            assert_eq!(opened, db_path);
            assert_eq!(db.get_setting("probe").expect("read"), Some("keep".into()));
            let corrupt = std::fs::read_dir(directory.path())
                .expect("dir")
                .filter_map(|entry| entry.ok())
                .any(|entry| entry.file_name().to_string_lossy().contains("corrupt"));
            assert!(!corrupt);
        });
    }

    // ---------- file kind: the guard both builds share ----------

    /// A plain SQLite file, made without a key, in either build.
    fn write_plain_sqlite_file(path: &Path) {
        let conn = Connection::open(path).expect("create plain file");
        conn.execute_batch("CREATE TABLE probe (x INTEGER); INSERT INTO probe VALUES (7);")
            .expect("write plain file");
    }

    /// Every entry of `directory`, by name.
    fn entry_names(directory: &Path) -> Vec<String> {
        let mut names: Vec<String> = std::fs::read_dir(directory)
            .expect("read directory")
            .filter_map(|entry| entry.ok())
            .map(|entry| entry.file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        names
    }

    #[test]
    fn a_database_file_is_classified_by_its_header() {
        let directory = tempfile::tempdir().expect("temporary directory");
        let missing = directory.path().join("missing.db");
        let empty = directory.path().join("empty.db");
        let plain = directory.path().join("plain.db");
        let garbage = directory.path().join("garbage.db");
        let short = directory.path().join("short.db");
        std::fs::write(&empty, b"").unwrap();
        write_plain_sqlite_file(&plain);
        std::fs::write(&garbage, vec![0xA7u8; 4096]).unwrap();
        std::fs::write(&short, b"SQLite").unwrap();

        assert_eq!(
            database_file_kind(&missing).unwrap(),
            DatabaseFileKind::Absent
        );
        assert_eq!(
            database_file_kind(&empty).unwrap(),
            DatabaseFileKind::Absent
        );
        assert_eq!(
            database_file_kind(&plain).unwrap(),
            DatabaseFileKind::PlainSqlite
        );
        assert_eq!(
            database_file_kind(&garbage).unwrap(),
            DatabaseFileKind::Other
        );
        assert_eq!(database_file_kind(&short).unwrap(), DatabaseFileKind::Other);
        assert!(!missing.exists(), "classifying never creates a file");
    }

    // ---------- SQLCipher build: the mirror guard ----------

    #[cfg(feature = "sqlcipher")]
    #[test]
    fn the_master_key_plan_never_asks_the_os_while_the_keychain_is_off() {
        assert_eq!(master_key_plan(true, true), MasterKeyPlan::TestKey);
        assert_eq!(master_key_plan(true, false), MasterKeyPlan::TestKey);
        assert_eq!(master_key_plan(false, true), MasterKeyPlan::KeychainOff);
        assert_eq!(master_key_plan(false, false), MasterKeyPlan::OsStore);
    }

    /// SQLite answers a TRUNCATE checkpoint that a reader holds back with a row
    /// (`busy = 1`), not an error, and `checkpoint` used to ignore the row: it
    /// said done while the latest commit was only in the log. Now it is an
    /// error, the log keeps the commit, and once the reader is done the same
    /// call empties the log.
    #[test]
    fn a_checkpoint_a_reader_holds_back_is_an_error_and_loses_nothing() {
        let directory = tempfile::tempdir().expect("temporary directory");
        let path = directory.path().join("bir_data.db");
        let wal = directory.path().join("bir_data.db-wal");
        let mut db = Database::open(&path).expect("open");
        db.set_setting("first", "1").expect("first commit");
        db.checkpoint().expect("nobody reads: done");
        assert_eq!(
            std::fs::metadata(&wal).unwrap().len(),
            0,
            "the log is emptied"
        );

        let reader = db
            .open_reader()
            .expect("reader")
            .expect("a file has a reader");
        reader.conn.execute_batch("BEGIN").unwrap();
        let _: i64 = reader
            .conn
            .query_row("SELECT count(*) FROM settings", [], |row| row.get(0))
            .unwrap();
        db.set_setting("second", "2")
            .expect("a commit after the reader's snapshot");

        let started = std::time::Instant::now();
        let error = db
            .checkpoint()
            .expect_err("the reader holds the log")
            .to_string();
        assert!(error.contains("in use elsewhere"), "{error}");
        assert!(
            started.elapsed() < CHECKPOINT_PATIENCE + std::time::Duration::from_secs(2),
            "bounded: {:?}",
            started.elapsed()
        );
        assert!(
            std::fs::metadata(&wal).unwrap().len() > 0,
            "the commit is still in the log"
        );
        assert_eq!(db.get_setting("second").unwrap().as_deref(), Some("2"));

        reader.conn.execute_batch("COMMIT").unwrap();
        db.checkpoint().expect("the reader is done");
        assert_eq!(
            std::fs::metadata(&wal).unwrap().len(),
            0,
            "the log is emptied"
        );
        drop(reader);
        db.close().expect("close");
        let reopened = Database::open(&path).expect("reopen");
        assert_eq!(
            reopened.get_setting("second").unwrap().as_deref(),
            Some("2")
        );
    }

    /// The key plan reads `EBIR_TEST_ENV` as [`test_environment`] does: only an
    /// "on" value is a test run. `0`, `false` or empty used to pick the public
    /// test key (any value counted), and the real database, keyed with it, does
    /// not open and is quarantined. The keychain stays off here, so the other
    /// answer is `KeychainOff`: nothing reaches the OS.
    #[cfg(feature = "sqlcipher")]
    #[test]
    fn the_master_key_plan_takes_the_test_key_only_in_a_test_environment() {
        for (value, expected) in [
            (None, MasterKeyPlan::KeychainOff),
            (Some(""), MasterKeyPlan::KeychainOff),
            (Some("0"), MasterKeyPlan::KeychainOff),
            (Some("false"), MasterKeyPlan::KeychainOff),
            (Some("1"), MasterKeyPlan::TestKey),
            (Some("true"), MasterKeyPlan::TestKey),
        ] {
            crate::test_env::with_vars(
                [
                    ("EBIR_TEST_ENV", value),
                    (crate::platform::NO_KEYCHAIN_ENV, Some("1")),
                ],
                || assert_eq!(master_key_plan_from_environment(), expected, "{value:?}"),
            );
        }
    }

    #[cfg(feature = "sqlcipher")]
    #[test]
    fn a_plain_sqlite_file_is_refused_as_not_encrypted_and_never_quarantined() {
        let directory = tempfile::tempdir().expect("temporary directory");
        let path = directory.path().join("bir_data.db");
        write_plain_sqlite_file(&path);
        let before = std::fs::read(&path).unwrap();

        let open = Database::open(&path);
        assert!(matches!(open, Err(DbError::NotEncrypted(_))), "open");
        let recreate = Database::open_or_recreate(&path);
        assert!(
            matches!(recreate, Err(DbError::NotEncrypted(_))),
            "open_or_recreate"
        );
        let read_only = Database::open_existing_read_only(&path);
        assert!(
            matches!(read_only, Err(DbError::NotEncrypted(_))),
            "open_existing_read_only"
        );
        let message = DbError::NotEncrypted(path.clone()).to_string();
        assert!(message.contains("not encrypted"), "{message}");

        assert_eq!(std::fs::read(&path).unwrap(), before, "bytes untouched");
        assert_eq!(entry_names(directory.path()), ["bir_data.db"]);
    }

    // ---------- plain build: no key, no rename ----------

    #[cfg(not(feature = "sqlcipher"))]
    #[test]
    fn the_plain_build_opens_a_plain_file_without_a_key() {
        let directory = tempfile::tempdir().expect("temporary directory");
        let path = directory.path().join("bir_data.db");
        {
            let db = Database::open(&path).expect("create a plain database");
            db.set_setting("probe", "plain").expect("write");
            db.close().expect("close");
        }
        assert_eq!(
            database_file_kind(&path).unwrap(),
            DatabaseFileKind::PlainSqlite
        );
        // Any SQLite client reads it: there is no key.
        let raw = Connection::open(&path).expect("open without a key");
        let value: String = raw
            .query_row("SELECT value FROM settings WHERE key = 'probe'", [], |r| {
                r.get(0)
            })
            .expect("read without a key");
        assert_eq!(value, "plain");
        drop(raw);

        let (db, recovered) = Database::open_or_recreate(&path).expect("reopen");
        assert!(recovered.is_none());
        assert_eq!(db.get_setting("probe").unwrap(), Some("plain".to_string()));
    }

    #[cfg(not(feature = "sqlcipher"))]
    #[test]
    fn the_plain_build_starts_a_new_database_in_an_empty_file() {
        let file = NamedTempFile::new().expect("empty temporary file");
        let db = Database::open(file.path()).expect("empty file is a new database");
        db.set_setting("probe", "new").expect("write");
    }

    #[cfg(not(feature = "sqlcipher"))]
    #[test]
    fn the_plain_build_refuses_a_file_that_is_not_plain_sqlite_and_leaves_it_alone() {
        let directory = tempfile::tempdir().expect("temporary directory");
        let path = directory.path().join("bir_data.db");
        // What an encrypted database looks like: no header, high-entropy pages.
        let encrypted_looking: Vec<u8> = (0..8192u32)
            .map(|i| (i.wrapping_mul(2_654_435_761) >> 13) as u8)
            .collect();
        std::fs::write(&path, &encrypted_looking).unwrap();

        let open = Database::open(&path);
        assert!(matches!(open, Err(DbError::NotPlainSqlite(_))), "open");
        let recreate = Database::open_or_recreate(&path);
        assert!(
            matches!(recreate, Err(DbError::NotPlainSqlite(_))),
            "open_or_recreate"
        );
        let read_only = Database::open_existing_read_only(&path);
        assert!(
            matches!(read_only, Err(DbError::NotPlainSqlite(_))),
            "open_existing_read_only"
        );
        let message = DbError::NotPlainSqlite(path.clone()).to_string();
        assert!(message.contains("not a plain SQLite"), "{message}");

        assert_eq!(
            std::fs::read(&path).unwrap(),
            encrypted_looking,
            "bytes untouched"
        );
        assert_eq!(
            entry_names(directory.path()),
            ["bir_data.db"],
            "no .corrupt-*.bak, no new file: it was not renamed"
        );
    }

    #[cfg(all(unix, not(feature = "sqlcipher")))]
    #[test]
    fn the_plain_build_keeps_its_database_in_the_nsh_data_folder() {
        let home = tempfile::tempdir().expect("temporary home");
        crate::test_env::with_vars(
            [
                ("HOME", Some(home.path().as_os_str())),
                ("XDG_DATA_HOME", None),
                ("BIR_DATABASE_PATH", None),
            ],
            || {
                let path = default_database_path();
                assert!(path.starts_with(home.path()), "{}", path.display());
                assert!(
                    path.ends_with("dev.goldcoders.bir/bir_data.db"),
                    "{}",
                    path.display()
                );
                assert!(!path.to_string_lossy().contains("group.dev.goldcoders.bir"));
            },
        );
    }

    /// Review F3: a prefix is matched as text, so `_` and `%` in it are not
    /// wildcards.
    #[test]
    fn settings_with_prefix_matches_the_prefix_exactly() {
        let db = super::Database::open_in_memory_for_tests().expect("database");
        db.set_setting("profile_ask:1_3:2026:rdo_code", "save")
            .unwrap();
        db.set_setting("profile_ask:123:2026:line_of_business", "only")
            .unwrap();
        db.set_setting("profile_ask:1%3x:2026:rdo_code", "only")
            .unwrap();
        assert_eq!(
            db.settings_with_prefix("profile_ask:1_3:").unwrap(),
            vec![(
                "profile_ask:1_3:2026:rdo_code".to_string(),
                "save".to_string()
            )]
        );
        assert_eq!(db.settings_with_prefix("profile_ask:1%").unwrap().len(), 1);
    }

    #[test]
    fn a_room_database_path_is_known_by_its_shape() {
        let device = tempfile::tempdir().unwrap();
        let room = device
            .path()
            .join(crate::rooms::ROOMS_DIR)
            .join("room-1")
            .join("bir_data.db");
        assert!(path_is_a_room_database(&room), "rooms/<id>/bir_data.db");
        let single = device.path().join("bir_data.db");
        assert!(
            !path_is_a_room_database(&single),
            "a flat database is not a room's"
        );
        let wrong_name = device
            .path()
            .join(crate::rooms::ROOMS_DIR)
            .join("room-1")
            .join("other.db");
        assert!(!path_is_a_room_database(&wrong_name), "the name is fixed");
    }
}

#[cfg(all(test, not(feature = "sqlcipher")))]
mod recovery_move_tests {
    use super::*;
    use std::io::{Seek, SeekFrom, Write};

    #[test]
    fn a_half_failed_quarantine_move_rolls_back_through_the_real_open_path() {
        let _turn = crate::db::room_path_test_turn();
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("bir_data.db");
        Database::open(&path).unwrap().close().unwrap();
        std::fs::write(append_suffix(&path, "-wal"), b"wal").unwrap();
        let mut file = std::fs::OpenOptions::new().write(true).open(&path).unwrap();
        file.seek(SeekFrom::Start(100)).unwrap();
        file.write_all(&[0; 2048]).unwrap();
        drop(file);
        set_recovery_rename_failure_at_for_test(Some(1));
        let result = Database::open_or_recreate(&path);
        set_recovery_rename_failure_at_for_test(None);
        assert!(result.is_err(), "the forced half-failed move is an error");
        assert!(path.exists(), "the main file was put back");
        assert!(
            append_suffix(&path, "-wal").exists(),
            "the wal file stayed with it"
        );
        assert!(
            !recovery_notice_present(&path),
            "no fresh database or notice follows a failed move"
        );
    }
}
