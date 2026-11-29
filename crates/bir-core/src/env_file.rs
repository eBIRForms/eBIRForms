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
    let path = find(
        &env::current_dir().map_err(dotenvy::Error::Io)?,
        Path::new(".env"),
    )?;
    load_dotenv_path(&path)?;
    Ok(path)
}

fn load_dotenv_path(path: &Path) -> Result<(), dotenvy::Error> {
    let bytes = fs::read(path).map_err(dotenvy::Error::Io)?;
    let bytes = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(&bytes);
    let skipped: BTreeSet<String> = skip_keys().into_iter().collect();
    for item in dotenvy::from_read_iter(bytes) {
        let (key, value) = item?;
        if skipped.contains(&key) || env::var(&key).is_ok() {
            continue;
        }
        // SAFETY: this replaces dotenvy's own load at the same startup configuration point. The app's callers use it
        // before their worker runtime starts, and applying one parsed key is not synchronized with concurrent env
        // reads in tests only, which temp_env serializes.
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
        temp_env::with_vars(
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
                assert!(env::var_os("BIR_AUTH_BYPASS").is_none());
                assert!(env::var_os("BIR_SFTP_LIVE").is_none());
                assert!(env::var_os("BIR_SFTP_HOST").is_none());
                assert_eq!(
                    env::var(DOTENV_SKIP_ENV).as_deref(),
                    Ok("BIR_AUTH_BYPASS,BIR_SFTP_LIVE BIR_SFTP_HOST,SENTINEL_PINNED")
                );
                assert_eq!(
                    env::var("SENTINEL_PINNED").as_deref(),
                    Ok("invented-launch-pinned")
                );
                assert_eq!(
                    env::var("SENTINEL_FREE").as_deref(),
                    Ok("invented-dotenv-free")
                );
            },
        );
    }
}
