//! Linux-specific implementations for bir-core platform services.

use std::path::PathBuf;

// ── Data Directory ───────────────────────────────────────────────────────────

/// Returns the Linux application data directory.
///
/// Uses `$HOME/.taxman-ebir` following XDG-compatible conventions.
#[cfg(feature = "sqlcipher")]
pub(super) fn data_dir_path() -> Option<PathBuf> {
    sqlcipher_data_dir_path()
}

/// The data folder of the SQLCipher app (0.1.x): `$HOME/.taxman-ebir`. The plain build only reads the earlier
/// database there ([`crate::sqlcipher_import`]), never writes it.
pub(super) fn sqlcipher_data_dir_path() -> Option<PathBuf> {
    crate::test_env::var_os("HOME").map(|home| PathBuf::from(home).join(".taxman-ebir"))
}

/// Returns the Linux application data directory of the plain-SQLite (NSH)
/// build: `$XDG_DATA_HOME/dev.goldcoders.bir`, or
/// `$HOME/.local/share/dev.goldcoders.bir` when `XDG_DATA_HOME` is not an
/// absolute path.
#[cfg(not(feature = "sqlcipher"))]
pub(super) fn data_dir_path() -> Option<PathBuf> {
    let base = crate::test_env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .or_else(|| {
            crate::test_env::var_os("HOME")
                .map(|home| PathBuf::from(home).join(".local").join("share"))
        })?;
    Some(base.join(super::NSH_APP_ID))
}

/// [`data_dir_path`], created if missing. Without a home: `.taxman-ebir`, not created.
pub fn data_dir() -> PathBuf {
    super::create_data_dir(data_dir_path())
}

/// Returns the temporary directory.
pub fn temp_dir() -> PathBuf {
    std::env::temp_dir()
}

// ── Shell Execution ──────────────────────────────────────────────────────────

/// Execute a shell command using the platform's native shell.
pub async fn run_shell_command(
    cmd: &str,
    capture_cap: usize,
) -> Result<std::process::Output, std::io::Error> {
    let mut command = tokio::process::Command::new("sh");
    command.arg("-c").arg(cmd);
    super::run_capped(&mut command, capture_cap).await
}
