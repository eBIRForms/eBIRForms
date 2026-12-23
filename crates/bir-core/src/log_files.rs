//! Application log files on disk: naming, today's file, retention pruning.
//!
//! Painted `bir` and `bir-shell` both write one file per UTC day through
//! `tracing_appender::rolling` (`ebirforms.YYYY-MM-DD.log`) and prune older
//! days on a user-set retention. Before rotation the appender was
//! `rolling::never`: a single `ebirforms.log` that nothing ever truncated,
//! which on a busy machine grows by tens of megabytes a year.

use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use chrono::NaiveDate;

use crate::db::Database;

/// Android's files carry the app's name. The other systems keep the one their
/// files already have.
pub const LOG_FILE_PREFIX: &str = if cfg!(target_os = "android") {
    "buwiz-forms"
} else {
    "ebirforms"
};
pub const LOG_FILE_SUFFIX: &str = "log";
/// The pre-rotation single file. Adopted into the dated scheme on first run.
pub const LEGACY_LOG_FILE: &str = "ebirforms.log";

/// Settings key. Value is a day count as decimal text.
pub const RETENTION_SETTING: &str = "log_retention_days";
pub const DEFAULT_RETENTION_DAYS: u32 = 7;
pub const MIN_RETENTION_DAYS: u32 = 1;
pub const MAX_RETENTION_DAYS: u32 = 365;
/// Offered in Settings. Any value in range is accepted from the database.
pub const RETENTION_CHOICES: [u32; 5] = [3, 7, 14, 30, 90];

static DEFAULT_LOG_DIR: OnceLock<PathBuf> = OnceLock::new();

/// Set an embedder's default before logging starts. An explicit `BIR_LOG_DIR` still takes precedence.
pub fn set_default_log_dir(dir: PathBuf) {
    let _ = DEFAULT_LOG_DIR.set(dir);
}

/// `<data_dir>/logs`, the directory both binaries write under.
///
/// On macOS `data_dir` is the App Group container
/// (`~/Library/Group Containers/group.dev.goldcoders.bir`), so the files land
/// in that container's `logs` folder. `BIR_LOG_DIR`, when set and non-empty,
/// replaces the directory, then an embedder's [`set_default_log_dir`]. A test
/// run that named neither (a test build, or `EBIR_TEST_ENV`) gets a scratch
/// folder of its process, so [`maintain`] never prunes the real logs.
pub fn log_dir() -> PathBuf {
    if let Some(dir) = crate::test_env::var_os("BIR_LOG_DIR")
        && !dir.is_empty()
    {
        return PathBuf::from(dir);
    }
    if let Some(dir) = DEFAULT_LOG_DIR.get() {
        return dir.clone();
    }
    unnamed_log_dir(cfg!(any(test, feature = "test-support")) || crate::db::test_environment())
}

/// The log folder when none is named: for a test run [`fresh_test_log_dir`],
/// else `<data_dir>/logs`.
fn unnamed_log_dir(test_run: bool) -> PathBuf {
    if test_run {
        return fresh_test_log_dir();
    }
    crate::platform::data_dir().join("logs")
}

/// A test run's log folder: `<temp>/ebirforms-logs-<pid>/logs`, the one
/// bir-core and the NSH app both use. `ebirforms-logs-<pid>` is emptied on the
/// first call in the process, so a reused pid never sees old logs.
pub fn fresh_test_log_dir() -> PathBuf {
    static EMPTIED: OnceLock<PathBuf> = OnceLock::new();
    crate::platform::fresh_scratch_dir(&EMPTIED, "ebirforms-logs").join("logs")
}

/// `ebirforms.2026-09-12.log` — the name `tracing_appender` gives a daily
/// file with this prefix and suffix. The date is UTC, as the appender's is.
pub fn dated_file_name(date: NaiveDate) -> String {
    format!(
        "{LOG_FILE_PREFIX}.{}.{LOG_FILE_SUFFIX}",
        date.format("%Y-%m-%d")
    )
}

/// The file the appender is writing right now.
pub fn today_log_path(dir: &Path) -> PathBuf {
    dir.join(dated_file_name(chrono::Utc::now().date_naive()))
}

/// The date encoded in a rotated file name, or `None` for anything else.
pub fn rotated_log_date(file_name: &str) -> Option<NaiveDate> {
    let middle = file_name
        .strip_prefix(LOG_FILE_PREFIX)?
        .strip_prefix('.')?
        .strip_suffix(LOG_FILE_SUFFIX)?
        .strip_suffix('.')?;
    // The appender always writes the padded form; chrono would also accept
    // `2026-9-1`, which is not a file we wrote.
    if middle.len() != "2026-09-12".len() {
        return None;
    }
    NaiveDate::parse_from_str(middle, "%Y-%m-%d").ok()
}

/// Every rotated file in `dir`, oldest first.
pub fn list_rotated_logs(dir: &Path) -> Vec<(NaiveDate, PathBuf)> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut files: Vec<(NaiveDate, PathBuf)> = entries
        .flatten()
        .filter_map(|entry| {
            let path = entry.path();
            let name = path.file_name()?.to_str()?;
            rotated_log_date(name).map(|date| (date, path.clone()))
        })
        .collect();
    files.sort();
    files
}

/// Fold the legacy single `ebirforms.log` into the dated scheme so it is
/// pruned like everything else. It is filed under its last-modified date
/// (UTC); if that day's file already exists the legacy text is prepended to
/// it, since the legacy file is older. Returns the file it went into.
pub fn adopt_legacy_log(dir: &Path) -> Option<PathBuf> {
    let legacy = dir.join(LEGACY_LOG_FILE);
    let metadata = std::fs::metadata(&legacy).ok()?;
    let modified: chrono::DateTime<chrono::Utc> = metadata.modified().ok()?.into();
    let target = dir.join(dated_file_name(modified.date_naive()));
    if target.exists() {
        let mut merged = std::fs::read_to_string(&legacy).ok()?;
        if !merged.ends_with('\n') {
            merged.push('\n');
        }
        merged.push_str(&std::fs::read_to_string(&target).ok()?);
        std::fs::write(&target, merged).ok()?;
        std::fs::remove_file(&legacy).ok()?;
    } else {
        std::fs::rename(&legacy, &target).ok()?;
    }
    Some(target)
}

/// Delete rotated files older than the retention window. `keep_days = 7`
/// keeps today and the six days before it. Returns what was removed.
pub fn prune_rotated_logs(dir: &Path, keep_days: u32, today: NaiveDate) -> Vec<PathBuf> {
    let keep_days = keep_days.clamp(MIN_RETENTION_DAYS, MAX_RETENTION_DAYS);
    let oldest_kept = today - chrono::Duration::days(i64::from(keep_days) - 1);
    let mut removed = Vec::new();
    for (date, path) in list_rotated_logs(dir) {
        if date < oldest_kept && std::fs::remove_file(&path).is_ok() {
            removed.push(path);
        }
    }
    removed
}

/// The user's retention setting, clamped, defaulting to a week. A device-wide
/// setting (accounts-and-lock PLAN §A.2): `device_settings` first, then the
/// same key in `db`, the database the app has open.
pub fn retention_days(db: &Database) -> u32 {
    stored_retention_days(Some(db))
}

/// [`retention_days`] where a database may not be open: `device_settings`
/// first, then `open`'s own key, then a week.
pub fn stored_retention_days(open: Option<&Database>) -> u32 {
    parse_retention(crate::rooms::device_setting_or(RETENTION_SETTING, open).as_deref())
}

/// A stored day count, clamped; anything else (none, blank, not a number) is a week.
pub fn parse_retention(value: Option<&str>) -> u32 {
    value
        .and_then(|value| value.trim().parse::<u32>().ok())
        .map(|days| days.clamp(MIN_RETENTION_DAYS, MAX_RETENTION_DAYS))
        .unwrap_or(DEFAULT_RETENTION_DAYS)
}

/// Adopt the legacy file, then prune to `retention_days` (read it with
/// [`retention_days`], then release the database before calling: this is
/// file work). One call at startup and one a few times a day is enough;
/// rotation itself is the appender's job.
pub fn maintain(dir: &Path, retention_days: u32) -> Vec<PathBuf> {
    let _ = adopt_legacy_log(dir);
    prune_rotated_logs(dir, retention_days, chrono::Utc::now().date_naive())
}

/// The retention the app last read or set ([`remember_retention`]): what the
/// six-hourly round uses while `device_settings` has no value yet.
static KNOWN_RETENTION: std::sync::atomic::AtomicU32 =
    std::sync::atomic::AtomicU32::new(DEFAULT_RETENTION_DAYS);

/// Tell the retention round what the app read at launch (with its database's
/// fallback) or what Settings just set.
pub fn remember_retention(days: u32) {
    KNOWN_RETENTION.store(
        days.clamp(MIN_RETENTION_DAYS, MAX_RETENTION_DAYS),
        std::sync::atomic::Ordering::SeqCst,
    );
}

/// What a retention round prunes to: the `device_settings` value, else the
/// one the app last read or set. Holds no database (I5).
pub fn round_retention_days() -> u32 {
    crate::rooms::device_setting(RETENTION_SETTING).map_or_else(
        || KNOWN_RETENTION.load(std::sync::atomic::Ordering::SeqCst),
        |value| parse_retention(Some(&value)),
    )
}

/// Re-check retention every six hours so a long-running process crosses
/// midnight without growing past the setting.
///
/// The thread holds no database handle (accounts-and-lock I5): it reads the
/// device store ([`round_retention_days`]), so no room is kept open by it.
/// One thread per process; later calls do nothing.
pub fn spawn_retention() {
    static STARTED: std::sync::Once = std::sync::Once::new();
    STARTED.call_once(|| {
        let spawned = std::thread::Builder::new()
            .name("bir-log-retention".into())
            .spawn(move || {
                loop {
                    std::thread::sleep(std::time::Duration::from_secs(6 * 60 * 60));
                    let _ = maintain(&log_dir(), round_retention_days());
                }
            });
        if let Err(error) = spawned {
            eprintln!(
                "log retention thread not started: {}",
                crate::logging::redact_secrets(&error.to_string())
            );
        }
    });
}

/// All kept days concatenated oldest → newest, for Export.
pub fn combined_log_text(dir: &Path) -> String {
    let mut out = String::new();
    for (_, path) in list_rotated_logs(dir) {
        if let Ok(text) = std::fs::read_to_string(&path) {
            out.push_str(&text);
            if !text.ends_with('\n') {
                out.push('\n');
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn day(y: i32, m: u32, d: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(y, m, d).unwrap()
    }

    #[test]
    fn dated_names_round_trip() {
        let name = dated_file_name(day(2026, 9, 12));
        assert_eq!(name, "ebirforms.2026-09-12.log");
        assert_eq!(rotated_log_date(&name), Some(day(2026, 9, 12)));
        assert_eq!(rotated_log_date("ebirforms.log"), None);
        assert_eq!(rotated_log_date("bir-headless.log"), None);
        assert_eq!(rotated_log_date("ebirforms.2026-9-1.log"), None);
    }

    #[test]
    fn prune_keeps_today_and_the_window_before_it() {
        let dir = tempfile::tempdir().unwrap();
        for d in 1..=12 {
            std::fs::write(dir.path().join(dated_file_name(day(2026, 9, d))), "x\n").unwrap();
        }
        std::fs::write(dir.path().join("bir-headless.log"), "keep\n").unwrap();

        let removed = prune_rotated_logs(dir.path(), 7, day(2026, 9, 12));
        assert_eq!(removed.len(), 5, "{removed:?}");

        let kept: Vec<NaiveDate> = list_rotated_logs(dir.path())
            .into_iter()
            .map(|(date, _)| date)
            .collect();
        assert_eq!(kept.first(), Some(&day(2026, 9, 6)));
        assert_eq!(kept.last(), Some(&day(2026, 9, 12)));
        assert!(
            dir.path().join("bir-headless.log").exists(),
            "other files untouched"
        );
    }

    #[test]
    fn prune_clamps_absurd_retention() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join(dated_file_name(day(2026, 9, 12))), "x\n").unwrap();
        assert!(prune_rotated_logs(dir.path(), 0, day(2026, 9, 12)).is_empty());
        assert!(dir.path().join(dated_file_name(day(2026, 9, 12))).exists());
    }

    #[test]
    fn legacy_file_is_adopted_under_its_modified_date() {
        let dir = tempfile::tempdir().unwrap();
        let legacy = dir.path().join(LEGACY_LOG_FILE);
        std::fs::write(&legacy, "old line\n").unwrap();
        let target = adopt_legacy_log(dir.path()).expect("adopted");
        assert!(!legacy.exists());
        assert!(rotated_log_date(target.file_name().unwrap().to_str().unwrap()).is_some());
        assert_eq!(std::fs::read_to_string(&target).unwrap(), "old line\n");
        assert!(
            adopt_legacy_log(dir.path()).is_none(),
            "nothing left to adopt"
        );
    }

    #[test]
    fn legacy_text_goes_before_todays_when_the_day_file_exists() {
        let dir = tempfile::tempdir().unwrap();
        let legacy = dir.path().join(LEGACY_LOG_FILE);
        std::fs::write(&legacy, "older").unwrap();
        let modified: chrono::DateTime<chrono::Utc> = std::fs::metadata(&legacy)
            .unwrap()
            .modified()
            .unwrap()
            .into();
        let today = dir.path().join(dated_file_name(modified.date_naive()));
        std::fs::write(&today, "newer\n").unwrap();
        adopt_legacy_log(dir.path()).unwrap();
        assert_eq!(std::fs::read_to_string(&today).unwrap(), "older\nnewer\n");
    }

    #[test]
    fn combined_text_is_oldest_first() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join(dated_file_name(day(2026, 9, 12))), "b\n").unwrap();
        std::fs::write(dir.path().join(dated_file_name(day(2026, 9, 11))), "a").unwrap();
        assert_eq!(combined_log_text(dir.path()), "a\nb\n");
    }

    #[test]
    fn log_dir_honors_bir_log_dir() {
        let dir = tempfile::tempdir().unwrap();
        let expected = dir.path().join("custom-logs");
        crate::test_env::with_var("BIR_LOG_DIR", Some(expected.as_os_str()), || {
            assert_eq!(log_dir(), expected);
        });
        crate::test_env::with_var("BIR_LOG_DIR", Some(""), || {
            assert_ne!(log_dir(), PathBuf::from(""));
        });
    }

    /// A test run (`cfg(test)`, another crate's tests through `test-support`, or `EBIR_TEST_ENV`) that names no log
    /// folder prunes a scratch one: never `data_dir()/logs`, nor anything under the real data folder.
    #[cfg(not(target_os = "android"))]
    #[test]
    fn a_test_run_never_prunes_the_real_log_folder() {
        for test_env in [None, Some("1")] {
            crate::test_env::with_vars(
                [("BIR_LOG_DIR", None::<&str>), ("EBIR_TEST_ENV", test_env)],
                || {
                    let dir = log_dir();
                    for real in [
                        crate::platform::os_data_dir_path(),
                        crate::platform::data_dir(),
                    ] {
                        assert_ne!(dir, real.join("logs"));
                        assert!(
                            !dir.starts_with(&real),
                            "{} is under the data folder {}",
                            dir.display(),
                            real.display()
                        );
                    }
                },
            );
        }
        // Outside a test run (every build that ships, without EBIR_TEST_ENV): the data folder's logs, as before.
        assert_eq!(
            unnamed_log_dir(false),
            crate::platform::data_dir().join("logs")
        );
    }

    #[test]
    fn retention_setting_is_parsed_clamped_and_defaulted() {
        crate::rooms::use_ephemeral_device_store();
        let db = Database::open_ephemeral().unwrap();
        assert_eq!(retention_days(&db), DEFAULT_RETENTION_DAYS);
        db.set_setting(RETENTION_SETTING, "30").unwrap();
        assert_eq!(retention_days(&db), 30);
        db.set_setting(RETENTION_SETTING, "0").unwrap();
        assert_eq!(retention_days(&db), MIN_RETENTION_DAYS);
        db.set_setting(RETENTION_SETTING, "9999").unwrap();
        assert_eq!(retention_days(&db), MAX_RETENTION_DAYS);
        db.set_setting(RETENTION_SETTING, "soon").unwrap();
        assert_eq!(retention_days(&db), DEFAULT_RETENTION_DAYS);
        crate::rooms::forget_ephemeral_device_store();
    }

    /// Accounts-and-lock A1 (O1, I5): retention is a device setting. The
    /// legacy database's value answers until `device_settings` has one; then
    /// the device value wins. The six-hourly round reads the device store,
    /// else what the app last read, and needs no database handle.
    #[test]
    fn log_retention_reads_the_device_store_and_its_round_holds_no_database() {
        crate::rooms::use_ephemeral_device_store();
        let legacy = Database::open_ephemeral().unwrap();
        legacy.set_setting(RETENTION_SETTING, "30").unwrap();
        assert_eq!(
            stored_retention_days(Some(&legacy)),
            30,
            "the legacy value still answers"
        );
        assert_eq!(stored_retention_days(None), DEFAULT_RETENTION_DAYS);
        remember_retention(stored_retention_days(Some(&legacy)));
        drop(legacy);
        assert_eq!(round_retention_days(), 30, "the round needs no database");

        crate::rooms::set_device_setting(RETENTION_SETTING, "14").unwrap();
        let legacy = Database::open_ephemeral().unwrap();
        legacy.set_setting(RETENTION_SETTING, "30").unwrap();
        assert_eq!(stored_retention_days(Some(&legacy)), 14);
        assert_eq!(round_retention_days(), 14);
        crate::rooms::forget_ephemeral_device_store();
        remember_retention(DEFAULT_RETENTION_DAYS);
    }
}
