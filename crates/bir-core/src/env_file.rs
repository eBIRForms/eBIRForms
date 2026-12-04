//! Repository `.env` loading with the launcher's safety guard.
//!
//! `just` recipes already pin or remove the safety variables in the child environment. A test build then starts in
//! the repository, where a plain `dotenvy::dotenv()` would read `.env` again and could put a removed key back. A
//! launcher names the keys it owns in `BIR_DOTENV_SKIP` (names only, comma- or whitespace-separated, never values);
//! this loader skips those names while preserving dotenvy's ordinary rule that the existing environment wins.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::{env, fs, io};

/// The launch environment variable holding the names a `.env` read may not apply.
pub const DOTENV_SKIP_ENV: &str = "BIR_DOTENV_SKIP";

/// The guarded names in `value`, comma- or whitespace-separated.
pub fn skip_keys_from(value: &str) -> Vec<String> {
    value
        .split(|c: char| c == ',' || c.is_whitespace())
        .filter(|name| !name.is_empty())
        .map(str::to_owned)
        .collect()
}

/// The guarded names this process inherited or its embedder installed, in sorted order for stable reports.
pub fn skip_keys() -> Vec<String> {
    let mut keys: BTreeSet<String> = crate::config::var(DOTENV_SKIP_ENV)
        .ok()
        .map(|value| skip_keys_from(&value).into_iter().collect())
        .unwrap_or_default();
    // The list owns itself: a .env must never replace it on this read nor widen a later one.
    keys.insert(DOTENV_SKIP_ENV.to_owned());
    keys.into_iter().collect()
}

/// Load the nearest `.env`, as `dotenvy::dotenv()` does, except that inherited skip-list names are never applied.
pub fn load_dotenv() -> Result<PathBuf, dotenvy::Error> {
    // A test process must never read a `.env` at all: the test recipes empty the environment they build, but a
    // child a test spawns (the `bir` CLI a headless test starts, say) inherits only what the parent passes, and
    // its own startup read here would put a developer's relay or credential names back from disk. EBIR_TEST_ENV
    // is the test marker every test recipe pins; under it this behaves exactly as if no `.env` existed (#751).
    if crate::test_env::var_os("EBIR_TEST_ENV").is_some() {
        return Err(dotenvy::Error::Io(io::Error::new(
            io::ErrorKind::NotFound,
            ".env reads are refused under EBIR_TEST_ENV",
        )));
    }
    let path = find(
        &env::current_dir().map_err(dotenvy::Error::Io)?,
        Path::new(".env"),
    )?;
    load_dotenv_path(&path)?;
    Ok(path)
}

/// Windows environment variable names are case-insensitive (`bir_sftp_live`
/// is `BIR_SFTP_LIVE` there): the skip set and the existence check compare
/// upper-case names, so a lower-case `.env` key cannot slip a guarded name
/// past either. Everywhere else names are case-sensitive, as the shell's are.
#[cfg(windows)]
fn canon(name: &str) -> String {
    name.to_uppercase()
}

#[cfg(not(windows))]
fn canon(name: &str) -> String {
    name.to_owned()
}

fn env_load_lock() -> &'static std::sync::Mutex<()> {
    static LOCK: std::sync::OnceLock<std::sync::Mutex<()>> = std::sync::OnceLock::new();
    LOCK.get_or_init(|| std::sync::Mutex::new(()))
}

fn load_dotenv_path(path: &Path) -> Result<(), dotenvy::Error> {
    // One load at a time process-wide: the check-then-apply sequence below must never interleave with a second
    // load on another thread, so the race the old note left to the tests' own serialization is closed here (#751).
    let _serialized = env_load_lock()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let bytes = fs::read(path).map_err(dotenvy::Error::Io)?;
    let bytes = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(&bytes);
    let skipped: BTreeSet<String> = skip_keys().iter().map(|name| canon(name)).collect();
    for item in dotenvy::from_read_iter(bytes) {
        let (key, value) = item?;
        // The existence check reads the live environment for every line: the first application of a duplicated
        // key puts the name there, so the second line counts as present and the first duplicate wins, exactly
        // dotenvy's rule. (On Windows the lookup itself is case-insensitive.)
        if skipped.contains(&canon(&key)) || crate::test_env::var_os(&key).is_some() {
            continue;
        }
        // SAFETY: the process-wide lock above serializes every application this loader makes, so no two writes
        // interleave and no write races this loader's own existence reads. What remains is dotenvy's own contract:
        // callers load at startup configuration time, before their worker runtime's threads read the environment —
        // the same point dotenvy's own load is sound at. Tests that read the variables a load applies still
        // serialize through temp_env, because a test's own reads are outside this loader's lock.
        unsafe { env::set_var(key, value) };
    }
    Ok(())
}

fn find(directory: &Path, filename: &Path) -> Result<PathBuf, dotenvy::Error> {
    let candidate = directory.join(filename);
    match fs::metadata(&candidate) {
        Ok(metadata) if metadata.is_file() => return Ok(candidate),
        Ok(_) => {}
        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
        Err(error) => return Err(dotenvy::Error::Io(error)),
    }
    if let Some(parent) = directory.parent() {
        find(parent, filename)
    } else {
        Err(dotenvy::Error::Io(io::Error::new(
            io::ErrorKind::NotFound,
            "path not found",
        )))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn skip_keys_split_commas_and_whitespace() {
        assert_eq!(
            skip_keys_from("BIR_AUTH_BYPASS,BIR_SFTP_LIVE BIR_SFTP_HOST\nSENTINEL_KEY"),
            [
                "BIR_AUTH_BYPASS",
                "BIR_SFTP_LIVE",
                "BIR_SFTP_HOST",
                "SENTINEL_KEY"
            ]
        );
    }

    /// dotenvy's rule for a duplicated key is that the first line wins: the
    /// first application puts the name into the environment, and the second
    /// line then counts as already present. A snapshot taken before the loop
    /// would invert that and let the last duplicate line win — for
    /// BIR_DATABASE_PATH, which database a headless start opens.
    #[test]
    fn the_first_duplicate_line_wins() {
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join(".env");
        fs::write(
            &file,
            "BIR_ENV_FILE_DUP_TEST=invented-first\nBIR_ENV_FILE_DUP_TEST=invented-second\n",
        )
        .unwrap();
        crate::test_env::with_vars([("BIR_ENV_FILE_DUP_TEST", None::<&str>)], || {
            load_dotenv_path(&file).unwrap();
            assert_eq!(
                crate::test_env::var("BIR_ENV_FILE_DUP_TEST").as_deref(),
                Ok("invented-first")
            );
        });
    }

    /// A lower- or mixed-case `.env` spelling of a guarded name must not
    /// restore it where the platform reads names case-insensitively. On
    /// Windows the comparison upper-cases both sides; elsewhere the exact
    /// spelling is a different variable, as the shell treats it.
    #[test]
    fn a_mixed_case_key_follows_the_platforms_case_rule() {
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join(".env");
        fs::write(&file, "bir_sftp_live=invented-not-a-real-value\n").unwrap();
        crate::test_env::with_vars(
            [
                (DOTENV_SKIP_ENV, Some("BIR_SFTP_LIVE")),
                ("BIR_SFTP_LIVE", None),
                ("bir_sftp_live", None),
            ],
            || {
                load_dotenv_path(&file).unwrap();
                if cfg!(windows) {
                    assert!(crate::test_env::var_os("BIR_SFTP_LIVE").is_none());
                    assert!(crate::test_env::var_os("bir_sftp_live").is_none());
                } else {
                    assert!(crate::test_env::var_os("BIR_SFTP_LIVE").is_none());
                    assert_eq!(
                        crate::test_env::var("bir_sftp_live").as_deref(),
                        Ok("invented-not-a-real-value")
                    );
                }
            },
        );
    }

    #[test]
    fn a_guarded_file_read_never_restores_removed_or_replaces_pinned_keys() {
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join(".env");
        fs::write(
            &file,
            "BIR_DOTENV_SKIP=invented-dotenv-skip\n\
             BIR_AUTH_BYPASS=invented-dotenv-auth\n\
             BIR_SFTP_LIVE=invented-dotenv-live\n\
             BIR_SFTP_HOST=invented-dotenv-host\n\
             SENTINEL_PINNED=invented-dotenv-pinned\n\
             SENTINEL_FREE=invented-dotenv-free\n",
        )
        .unwrap();
        crate::test_env::with_vars(
            [
                (
                    DOTENV_SKIP_ENV,
                    Some("BIR_AUTH_BYPASS,BIR_SFTP_LIVE BIR_SFTP_HOST,SENTINEL_PINNED"),
                ),
                ("BIR_AUTH_BYPASS", None),
                ("BIR_SFTP_LIVE", None),
                ("BIR_SFTP_HOST", None),
                ("SENTINEL_PINNED", Some("invented-launch-pinned")),
                ("SENTINEL_FREE", None),
            ],
            || {
                load_dotenv_path(&file).unwrap();
                assert!(crate::test_env::var_os("BIR_AUTH_BYPASS").is_none());
                assert!(crate::test_env::var_os("BIR_SFTP_LIVE").is_none());
                assert!(crate::test_env::var_os("BIR_SFTP_HOST").is_none());
                assert_eq!(
                    crate::test_env::var(DOTENV_SKIP_ENV).as_deref(),
                    Ok("BIR_AUTH_BYPASS,BIR_SFTP_LIVE BIR_SFTP_HOST,SENTINEL_PINNED")
                );
                assert_eq!(
                    crate::test_env::var("SENTINEL_PINNED").as_deref(),
                    Ok("invented-launch-pinned")
                );
                assert_eq!(
                    crate::test_env::var("SENTINEL_FREE").as_deref(),
                    Ok("invented-dotenv-free")
                );
            },
        );
    }
}
