//! Windows-specific implementations for bir-core platform services.

use std::path::PathBuf;

/// Prevents console windows from flashing on screen when spawning subprocesses.
const CREATE_NO_WINDOW: u32 = 0x08000000;

// ── Data Directory ───────────────────────────────────────────────────────────

/// Returns the Windows application data directory.
///
/// Uses `%LOCALAPPDATA%\Taxman\eBIRForms` following Windows conventions.
#[cfg(feature = "sqlcipher")]
pub(super) fn data_dir_path() -> Option<PathBuf> {
    sqlcipher_data_dir_path()
}

/// The data folder of the SQLCipher app (0.1.x): `%LOCALAPPDATA%\Taxman\eBIRForms`. 0.1.x shipped only as Setup.exe
/// and MSI, which both use this exact folder; its MSIX build ran in CI but never shipped, so no packaged private-copy
/// case exists in the field. A packaged full-trust 1.x reads the same real path. The plain build only reads the
/// earlier database there ([`crate::sqlcipher_import`]), never writes it.
pub(super) fn sqlcipher_data_dir_path() -> Option<PathBuf> {
    if let Some(local_app_data) = crate::test_env::var_os("LOCALAPPDATA") {
        return Some(
            PathBuf::from(local_app_data)
                .join("Taxman")
                .join("eBIRForms"),
        );
    }

    // Fallback
    crate::test_env::var_os("USERPROFILE").map(|home| PathBuf::from(home).join(".taxman-ebir"))
}

/// Returns the Windows application data directory of the plain-SQLite (NSH)
/// build: `%LOCALAPPDATA%\dev.goldcoders.bir`.
#[cfg(not(feature = "sqlcipher"))]
pub(super) fn data_dir_path() -> Option<PathBuf> {
    if let Some(local_app_data) = crate::test_env::var_os("LOCALAPPDATA") {
        return Some(PathBuf::from(local_app_data).join(super::NSH_APP_ID));
    }

    // Fallback
    crate::test_env::var_os("USERPROFILE").map(|home| {
        PathBuf::from(home)
            .join("AppData")
            .join("Local")
            .join(super::NSH_APP_ID)
    })
}

/// [`data_dir_path`], created if missing. Without either folder: `.taxman-ebir`, not created.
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
    let mut command = tokio::process::Command::new("cmd");
    command.creation_flags(CREATE_NO_WINDOW).arg("/c").arg(cmd);
    super::run_capped(&mut command, capture_cap).await
}
