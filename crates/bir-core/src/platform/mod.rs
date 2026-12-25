//! Platform-specific implementations for OS services.
//!
//! This module hides all `#[cfg(target_os)]` gating behind a clean public API.
//! Consumers call `crate::platform::data_dir()`, `crate::platform::run_shell_command()`,
//! etc. without knowing which OS they are on.

/// App id of the NSH app. In the plain-SQLite build (cargo feature `sqlcipher`
/// off) `data_dir()` is a folder named after it, never the old app's group
/// container, so the two apps run side by side.
pub const NSH_APP_ID: &str = "dev.goldcoders.bir";

/// Environment switch that turns every OS keychain read and write off.
pub const NO_KEYCHAIN_ENV: &str = "BUWIZ_NO_KEYCHAIN";

/// `BUWIZ_NO_KEYCHAIN=1` is set: every keychain/keyring read in bir-core
/// answers "not found" and every write fails, without calling the OS. Dev,
/// test and agent runs always set it. Any value except empty, `0`, `false`,
/// `no` or `off` switches the keychain off, so a typo cannot reach the OS.
///
/// A test build (bir-core's own tests, or another crate's through bir-core's
/// `test-support` feature) has the keychain off whatever the switch says: a
/// test never reads, writes or deletes the person's real keychain items.
pub fn keychain_disabled() -> bool {
    cfg!(any(test, feature = "test-support", target_os = "android"))
        || keychain_switch_is_on(crate::config::var(NO_KEYCHAIN_ENV).ok().as_deref())
}

/// The app's data folder.
///
/// In a test build (bir-core's own tests, or another crate's through
/// bir-core's `test-support` feature, never an app or release build) a data
/// folder outside the system temp folder is never used: a test that did not
/// point `HOME` (`XDG_DATA_HOME`, `LOCALAPPDATA`) at a temp folder of its own
/// gets this process's scratch folder instead, so nothing a test writes,
/// renames or deletes lands in the person's real data folder. Every build
/// that ships answers the system's folder, as before.
pub fn data_dir() -> std::path::PathBuf {
    // The seam first: with BIR_DEVICE_DIR honoured, the device IS the given folder, so the
    // system's folder is never even looked at — nothing is made or written outside it.
    if let Some(overridden) = device_dir_override() {
        return overridden;
    }
    // The system's folder is only looked at here, never created: a test build that does not use it leaves it alone.
    #[cfg(all(any(test, feature = "test-support"), not(target_os = "android")))]
    if !in_temp_folder(&os_data_dir_path()) {
        return test_data_dir();
    }
    os_data_dir()
}

/// The data folder of the SQLCipher app (0.1.x) on this system, not created: the App Group container on macOS,
/// `%LOCALAPPDATA%\Taxman\eBIRForms` on Windows, `~/.taxman-ebir` on Linux. The plain build keeps its own data
/// elsewhere ([`data_dir`]); this folder is only where [`crate::sqlcipher_import`] looks for the earlier database.
/// `None` on a phone (the SQLCipher app never shipped there) or without a home folder.
pub fn sqlcipher_app_dir() -> Option<std::path::PathBuf> {
    #[cfg(any(target_os = "macos", target_os = "windows", target_os = "linux"))]
    {
        os::sqlcipher_data_dir_path()
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows", target_os = "linux")))]
    {
        None
    }
}

/// The system's data folder for this app, without the test-build rule of [`data_dir`].
pub(crate) fn os_data_dir() -> std::path::PathBuf {
    os::data_dir()
}

/// [`os_data_dir`] without creating it.
#[cfg(all(any(test, feature = "test-support"), not(target_os = "android")))]
pub(crate) fn os_data_dir_path() -> std::path::PathBuf {
    os::data_dir_path().unwrap_or_else(|| std::path::PathBuf::from(".taxman-ebir"))
}

/// `dir` created if missing; with no system folder (`None`) the old relative fallback `.taxman-ebir`, not created.
#[cfg(not(target_os = "android"))]
fn create_data_dir(dir: Option<std::path::PathBuf>) -> std::path::PathBuf {
    let Some(dir) = dir else {
        return std::path::PathBuf::from(".taxman-ebir");
    };
    let _ = std::fs::create_dir_all(&dir);
    dir
}

/// Whether `path` is inside the system temp folder. Both are resolved through their nearest existing folder, so a
/// path not made yet (`/var/…` on macOS, really `/private/var/…`) is judged as it will be once made.
#[cfg(all(any(test, feature = "test-support"), not(target_os = "android")))]
fn in_temp_folder(path: &std::path::Path) -> bool {
    fn resolve(path: &std::path::Path) -> std::path::PathBuf {
        let mut rest = Vec::new();
        let mut existing = path;
        loop {
            if let Ok(real) = existing.canonicalize() {
                return rest.iter().rev().fold(real, |dir, name| dir.join(name));
            }
            match (existing.parent(), existing.file_name()) {
                (Some(parent), Some(name)) => {
                    rest.push(name);
                    existing = parent;
                }
                _ => return path.to_path_buf(),
            }
        }
    }
    resolve(path).starts_with(resolve(&std::env::temp_dir()))
}

/// The scratch data folder of a test process: `<temp>/bir-test-data-<pid>`, emptied on its first use in the process.
#[cfg(all(any(test, feature = "test-support"), not(target_os = "android")))]
fn test_data_dir() -> std::path::PathBuf {
    static EMPTIED: std::sync::OnceLock<std::path::PathBuf> = std::sync::OnceLock::new();
    let dir = fresh_scratch_dir(&EMPTIED, "bir-test-data");
    let _ = std::fs::create_dir_all(&dir);
    dir
}

/// `<temp>/<prefix>-<pid>` ([`temp_dir`]), emptied the first time `once` is asked in this process: an earlier
/// process with the same id may have left files there. Only that folder of the temp folder is ever removed, and only
/// when its name is exactly `<prefix>-<pid>`; a link there (a symlink, or on Windows any reparse point such as a
/// junction) is removed as a link, never followed.
pub(crate) fn fresh_scratch_dir(
    once: &std::sync::OnceLock<std::path::PathBuf>,
    prefix: &str,
) -> std::path::PathBuf {
    once.get_or_init(|| {
        let temp = temp_dir();
        let name = format!("{prefix}-{}", std::process::id());
        let dir = temp.join(&name);
        let own_folder = dir.parent() == Some(temp.as_path())
            && dir.file_name() == Some(std::ffi::OsStr::new(&name));
        if own_folder && let Ok(meta) = std::fs::symlink_metadata(&dir) {
            let _ = if meta.file_type().is_symlink() || is_reparse_point(&meta) {
                // A directory link (a Windows junction or directory symlink) goes with remove_dir, any other with
                // remove_file; neither follows it.
                std::fs::remove_dir(&dir).or_else(|_| std::fs::remove_file(&dir))
            } else if meta.is_dir() {
                std::fs::remove_dir_all(&dir)
            } else {
                std::fs::remove_file(&dir)
            };
        }
        dir
    })
    .clone()
}

/// Whether `meta` (from `symlink_metadata`) is a Windows reparse point: a junction, a symlink or another link.
#[cfg(windows)]
fn is_reparse_point(meta: &std::fs::Metadata) -> bool {
    use std::os::windows::fs::MetadataExt;
    const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x400;
    meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0
}

#[cfg(not(windows))]
fn is_reparse_point(_meta: &std::fs::Metadata) -> bool {
    false
}

pub(crate) fn keychain_switch_is_on(value: Option<&str>) -> bool {
    value.is_some_and(|value| {
        !matches!(
            value.trim().to_ascii_lowercase().as_str(),
            "" | "0" | "false" | "no" | "off"
        )
    })
}

/// Opens a web address in the system browser. The embedding app registers
/// one on phones ([`set_url_opener`]), where bir-core cannot reach the
/// browser itself: UIKit on iOS, an `ACTION_VIEW` intent on Android.
pub type UrlOpener = fn(&str) -> Result<(), String>;

static URL_OPENER: std::sync::OnceLock<UrlOpener> = std::sync::OnceLock::new();

/// Registers the app's browser opener, once. `false` when one was already
/// registered (the first one stays).
pub fn set_url_opener(opener: UrlOpener) -> bool {
    URL_OPENER.set(opener).is_ok()
}

/// The registered browser opener, if the app gave one.
pub fn url_opener() -> Option<UrlOpener> {
    URL_OPENER.get().copied()
}

/// Reads the platform's own device id where bir-core cannot: `Settings.Secure.ANDROID_ID` on Android, through the
/// app's Java access. Only ever hashed ([`crate::install_id`]); `None` when it cannot be read.
pub type DeviceIdSource = fn() -> Option<String>;

static DEVICE_ID_SOURCE: std::sync::OnceLock<DeviceIdSource> = std::sync::OnceLock::new();

/// Registers the app's device id reader, once. `false` when one was already registered (the first one stays).
pub fn set_device_id_source(source: DeviceIdSource) -> bool {
    DEVICE_ID_SOURCE.set(source).is_ok()
}

/// The registered device id reader, if the app gave one.
pub fn device_id_source() -> Option<DeviceIdSource> {
    DEVICE_ID_SOURCE.get().copied()
}

/// Whether a registered opener may be handed `url`: an `https://` address
/// with a host, or an `http://` one to this device itself (`localhost`,
/// `127.0.0.0/8`, `::1`) for a local development server. Nothing else (no
/// other scheme, no plain `http://` to the network, no credentials in the
/// address) leaves the app this way.
pub fn browser_url_allowed(url: &str) -> bool {
    if url.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return false;
    }
    let Ok(parsed) = reqwest::Url::parse(url) else {
        return false;
    };
    if !parsed.username().is_empty() || parsed.password().is_some() {
        return false;
    }
    let Some(host) = parsed.host_str().filter(|host| !host.is_empty()) else {
        return false;
    };
    match parsed.scheme() {
        "https" => true,
        "http" => {
            host.eq_ignore_ascii_case("localhost")
                || host
                    .trim_start_matches('[')
                    .trim_end_matches(']')
                    .parse::<std::net::IpAddr>()
                    .is_ok_and(|address| address.is_loopback())
        }
        _ => false,
    }
}

/// The device folder (accounts-and-lock PLAN §A.2): where the device-wide
/// files live, whichever room is open. The saved sign-in, the relay device
/// key, the install id, the pending email sign-in, `device.db` and the
/// one-copy guard's lock are found here, never from the database path.
///
/// - Single-room mode (a debug build or a test environment that named its
///   database, [`crate::db::single_room_database`]): that file's folder, so
///   every test keeps its scratch isolation.
/// - Else [`data_dir`]. On a normal install that is where those files always
///   were, so nothing moves.
///
/// The test seam's one variable (the contract): `BIR_DEVICE_DIR` roots the rooms layout in a
/// given folder — device.db, `rooms/<room id>/bir_data.db` and the saved sign-in all inside it —
/// so a test run can keep two accounts apart. Honoured ONLY in a debug build under the test
/// environment (EBIR_TEST_ENV): anything else ignores it with one warning and writes no marker.
pub const DEVICE_DIR_ENV: &str = "BIR_DEVICE_DIR";

/// The seam's folder when it is set, valid and honoured. An INVALID value exits the process
/// early with one stderr line — never a fall-back to the OS default: a test that mistyped the
/// folder must not write the install's real one. Read once and cached: the answer of a process
/// never changes.
pub fn device_dir_override() -> Option<std::path::PathBuf> {
    // One cached answer for the process, exactly as the runner's real app start sees it: the
    // variable is an input of the process's first moments, never re-read — which is also why
    // the seam's integration tests run the probe as a subprocess, one process per scenario.
    static CACHED: std::sync::OnceLock<Option<std::path::PathBuf>> = std::sync::OnceLock::new();
    CACHED.get_or_init(device_dir_override_inner).clone()
}

fn device_dir_override_inner() -> Option<std::path::PathBuf> {
    let value = crate::config::var(DEVICE_DIR_ENV).ok()?;
    if !(cfg!(debug_assertions) && crate::db::test_environment()) {
        static WARNED: std::sync::Once = std::sync::Once::new();
        WARNED.call_once(|| {
            // stderr, never stdout (the registration rule): this fires at registration,
            // before any tracing subscriber exists, so a tracing call here warns NOBODY.
            eprintln!("BIR_DEVICE_DIR is ignored outside a debug build in the test environment");
        });
        return None;
    }
    match validate_device_dir(&value) {
        Ok(path) => Some(path),
        Err(wrong) => {
            eprintln!("BIR_DEVICE_DIR must be an existing absolute folder: {wrong}");
            std::process::exit(2);
        }
    }
}

/// The seam's validation, pure for the tests: an absolute path to an existing directory.
pub(crate) fn validate_device_dir(value: &str) -> Result<std::path::PathBuf, String> {
    if value.trim().is_empty() {
        return Err("the value is empty".to_owned());
    }
    let path = std::path::PathBuf::from(value);
    if !path.is_absolute() {
        return Err(format!("`{value}` is not an absolute path"));
    }
    match std::fs::metadata(&path) {
        Ok(metadata) if metadata.is_dir() => Ok(path),
        Ok(_) => Err(format!("`{value}` is not a folder")),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            Err(format!("`{value}` does not exist"))
        }
        Err(error) => Err(format!("`{value}` cannot be read: {error}")),
    }
}

/// The seam's marker (contract point 4): `<device dir>/.ebirforms-test-device.json`, written
/// atomically — a temp file in the device folder, then a rename — as the FIRST action of the
/// app's process preparation, before the keychain switch, the storage preparation, the
/// hooks or any device_dir use. The runner waits for the window's hello and then retries the
/// marker briefly, so it must exist before the agent plane answers. Only when the seam is
/// honoured; a release build writes nothing.
pub fn write_device_dir_marker() {
    let Some(dir) = device_dir_override() else {
        return;
    };
    let canonical = std::fs::canonicalize(&dir).unwrap_or_else(|_| dir.clone());
    #[cfg(target_os = "windows")]
    let canonical = {
        let text = canonical.to_string_lossy().to_string();
        std::path::PathBuf::from(text.strip_prefix("\\\\?\\").unwrap_or(&text).to_string())
    };
    let content = serde_json::json!({
        "device_dir": canonical.to_string_lossy(),
        "rooms": true,
        "single_room": false,
        "pid": std::process::id(),
        "seam": 1,
    })
    .to_string();
    let marker = dir.join(".ebirforms-test-device.json");
    let temp = dir.join(format!(
        ".ebirforms-test-device.json.write-{}",
        std::process::id()
    ));
    let written = std::fs::write(&temp, &content).and_then(|()| std::fs::rename(&temp, &marker));
    if let Err(error) = written {
        eprintln!(
            "the test-device marker could not be written: {}",
            crate::logging::redact_secrets(&error.to_string())
        );
    }
}

pub fn device_dir() -> std::path::PathBuf {
    if let Some(overridden) = device_dir_override() {
        return overridden;
    }
    if let Some(named) = test_device_dir_override() {
        return named;
    }
    match crate::db::single_room_database() {
        Some(named) => named
            .parent()
            .filter(|parent| !parent.as_os_str().is_empty())
            .map(std::path::Path::to_path_buf)
            .unwrap_or_else(|| std::path::PathBuf::from(".")),
        None => data_dir(),
    }
}

thread_local! {
    /// A test's device folder (A3a's host tests): rooms, `device.db` and the legacy file of a
    /// scratch install, never the real one. Same thread discipline as the database-path override.
    static DEVICE_DIR_OVERRIDE: std::cell::RefCell<Option<std::path::PathBuf>> =
        const { std::cell::RefCell::new(None) };
}

/// A test's device folder, or None. Test environments only: outside them the override is ignored.
pub fn set_device_dir_override(path: Option<std::path::PathBuf>) {
    DEVICE_DIR_OVERRIDE.with(|slot| *slot.borrow_mut() = path);
}

/// The device-folder override of this thread, captured for a spawned thread to resume — the
/// same discipline as the database-path override's: a worker thread that reads the account file
/// or the device key must read the same install as the thread that asked.
pub struct DeviceDirOverride {
    path: Option<std::path::PathBuf>,
}

impl DeviceDirOverride {
    /// Run `work` with the captured override set on this thread, restoring the thread's own
    /// after. In production there is no override and this is a pass-through.
    pub fn run<T>(&self, work: impl FnOnce() -> T) -> T {
        let previous = DEVICE_DIR_OVERRIDE.with(|slot| slot.borrow().clone());
        DEVICE_DIR_OVERRIDE.with(|slot| *slot.borrow_mut() = self.path.clone());
        let answer = work();
        DEVICE_DIR_OVERRIDE.with(|slot| *slot.borrow_mut() = previous);
        answer
    }
}

/// Capture this thread's device-folder override for a spawned thread.
pub fn capture_device_dir_override() -> DeviceDirOverride {
    DeviceDirOverride {
        path: DEVICE_DIR_OVERRIDE.with(|slot| slot.borrow().clone()),
    }
}

/// Whether a test device-folder override is set (A3a's host tests): then the legacy single-file
/// slot never opens — outside single-room mode the room is the only slot.
pub fn device_dir_override_active() -> bool {
    test_device_dir_override().is_some()
}

fn test_device_dir_override() -> Option<std::path::PathBuf> {
    if !crate::db::test_environment() {
        return None;
    }
    DEVICE_DIR_OVERRIDE.with(|slot| slot.borrow().clone())
}

/// The folder [`prepare_app_storage`] excludes from backups on iOS and gives
/// file protection: the whole [`data_dir`]. Every new folder of the rooms
/// layout (`rooms/`, `backups/`, `previews/`, `device.db`) is made inside it
/// (Lead's review point 1), never beside it.
pub fn backup_excluded_dir() -> std::path::PathBuf {
    data_dir()
}

/// The print-preview hand-off folder: exactly the room layout's `previews/`.
/// In a single-room test or development run the room layout is beside the
/// scratch database that run named, so this can never be the installed app's
/// real data folder; in the ordinary layout it is the device folder's
/// `previews/`.
pub fn print_previews_dir() -> std::path::PathBuf {
    crate::rooms::Layout::here().previews_dir()
}

/// Run once at launch, before the database is opened. iOS excludes the data
/// folder from backups, gives it file protection "complete until first user
/// authentication" (files made in it take it too), and deletes the three
/// Keychain items one earlier build stored once (`bir_submit::ios_storage::
/// remove_old_items`; no Keychain call with `BUWIZ_NO_KEYCHAIN=1`).
///
/// Print previews are swept by [`prepare_print_previews`], separately: the
/// desktop host calls that only after its single-instance guard, so a second
/// launch cannot delete a file the first copy is writing.
pub fn prepare_app_storage() {
    #[cfg(target_os = "ios")]
    {
        let (warn, line) = ios::prepare_ios_storage();
        LAUNCH_STORAGE.record(warn, line);
        // The profile export's temporary copy is removed when the sheet answers; a crash leaves it — sweep those here.
        let exports = temp_dir().join("profile-exports");
        if exports.is_dir() {
            let _ = std::fs::remove_dir_all(&exports);
        }
    }
}

/// Whether the launch sweep may empty `previews`: only a path inside the app's own data directory. A dev
/// single-room run can put its scratch database in Documents, and emptying a "previews" folder there deletes
/// what is not ours.
fn previews_sweep_allowed(previews: &std::path::Path, data: &std::path::Path) -> bool {
    previews.starts_with(data)
}

const PRINT_JOB_OWNER_FILE: &str = ".ebirforms-print-job";

fn print_job_owner_text(folder_name: &str) -> String {
    format!("ebirforms-print-job-v1\n{folder_name}\n")
}

/// Mark a folder as one print job of this app. The launch sweep outside app
/// data deletes only folders carrying this exact positive ownership proof.
pub fn mark_print_job_folder(folder: &std::path::Path) -> std::io::Result<()> {
    use std::io::Write;
    let Some(folder_name) = folder.file_name().and_then(|name| name.to_str()) else {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "a print-job folder has no UTF-8 name",
        ));
    };
    if !folder_name.starts_with("job-") {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "a print-job folder's name does not start with job-",
        ));
    }
    let meta = std::fs::symlink_metadata(folder)?;
    if meta.file_type().is_symlink() || is_reparse_point(&meta) || !meta.is_dir() {
        return Err(std::io::Error::new(
            std::io::ErrorKind::PermissionDenied,
            "a print-job folder is not a real folder",
        ));
    }
    let marker = folder.join(PRINT_JOB_OWNER_FILE);
    let owner = print_job_owner_text(folder_name);
    if std::fs::read_to_string(&marker).is_ok_and(|existing| existing == owner) {
        return Ok(());
    }
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    options.open(marker)?.write_all(owner.as_bytes())
}

/// Whether `folder` is positive proof of one of this app's print jobs: a real
/// `job-*` folder whose marker is a real file naming exactly that folder.
fn marked_print_job_folder(folder: &std::path::Path) -> bool {
    let Some(folder_name) = folder.file_name().and_then(|name| name.to_str()) else {
        return false;
    };
    if !folder_name.starts_with("job-") {
        return false;
    }
    let Ok(meta) = std::fs::symlink_metadata(folder) else {
        return false;
    };
    if meta.file_type().is_symlink() || is_reparse_point(&meta) || !meta.is_dir() {
        return false;
    }
    let marker = folder.join(PRINT_JOB_OWNER_FILE);
    let Ok(marker_meta) = std::fs::symlink_metadata(&marker) else {
        return false;
    };
    if marker_meta.file_type().is_symlink()
        || is_reparse_point(&marker_meta)
        || !marker_meta.is_file()
    {
        return false;
    }
    let expected = print_job_owner_text(folder_name);
    if marker_meta.len() != expected.len() as u64 {
        return false;
    }
    use std::io::Read;
    let Ok(file) = std::fs::File::open(marker) else {
        return false;
    };
    let mut text = String::new();
    file.take(expected.len() as u64 + 1)
        .read_to_string(&mut text)
        .is_ok_and(|_| text == expected)
}

/// Whether the `print` sweep root and the two layout folders above it are the
/// real folders their paths name. A link at `device`, `previews` or `print`
/// must never redirect deletion into another workspace.
fn real_print_job_root(folder: &std::path::Path) -> bool {
    let mut at = Some(folder);
    for _ in 0..3 {
        let Some(path) = at else {
            return true;
        };
        let Ok(meta) = std::fs::symlink_metadata(path) else {
            return false;
        };
        if meta.file_type().is_symlink() || is_reparse_point(&meta) || !meta.is_dir() {
            return false;
        }
        at = path.parent();
    }
    true
}

/// The privacy-safe name of a sweep object: enough to correlate one failure,
/// never the home-bearing folders above it.
fn sweep_object_name(path: &std::path::Path) -> String {
    path.file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| "<root>".to_owned())
}

/// Delete one positively marked print-job folder. Its marker is the last
/// object removed, so a failure leaves ownership proof in place for the next
/// launch's retry.
fn remove_marked_print_job_folder(path: &std::path::Path) -> std::io::Result<()> {
    for entry in std::fs::read_dir(path)? {
        let entry = entry?;
        if entry.file_name() == std::ffi::OsStr::new(PRINT_JOB_OWNER_FILE) {
            continue;
        }
        let child_meta = std::fs::symlink_metadata(entry.path())?;
        remove_preview_object(&entry.path(), &child_meta)?;
    }
    std::fs::remove_file(path.join(PRINT_JOB_OWNER_FILE))?;
    std::fs::remove_dir(path)
}

/// Delete only positively marked print-job folders directly inside `folder`.
/// Every unmarked or doubtfully marked object stays, so a development previews
/// folder outside app data never loses anything the app cannot prove is its own.
fn sweep_marked_print_jobs_in(folder: impl AsRef<std::path::Path>) -> std::io::Result<()> {
    let folder = folder.as_ref();
    let Ok(meta) = std::fs::symlink_metadata(folder) else {
        return Ok(());
    };
    if meta.file_type().is_symlink() || is_reparse_point(&meta) || !meta.is_dir() {
        return Ok(());
    }
    if !real_print_job_root(folder) {
        return Ok(());
    }
    let mut failures: Vec<String> = Vec::new();
    let entries = std::fs::read_dir(folder)?;
    for entry in entries {
        let entry = match entry {
            Ok(entry) => entry,
            Err(error) => {
                failures.push(format!(
                    "{} cannot be listed: {error}",
                    sweep_object_name(folder)
                ));
                continue;
            }
        };
        if !marked_print_job_folder(&entry.path()) {
            continue;
        }
        if let Err(error) = remove_marked_print_job_folder(&entry.path()) {
            // If the folder itself could not be removed after its marker was,
            // put positive ownership proof back so the next launch retries it.
            let _ = mark_print_job_folder(&entry.path());
            failures.push(format!(
                "{} cannot be removed: {error}",
                sweep_object_name(&entry.path())
            ));
        }
    }
    if failures.is_empty() {
        Ok(())
    } else {
        Err(std::io::Error::other(failures.join("; ")))
    }
}

/// Sweep every print-preview hand-off location once at launch. The current
/// private folder is emptied; the retired `$TMPDIR/bir-*-preview.html` and
/// Android `data_dir()/tmp/bir-*-preview.html` files are removed by exact
/// filename pattern. The app's other old files in the OS temp folder go in the
/// same sweep ([`sweep_old_app_files_in`]). Nothing is traversed through a
/// link and a failure is recorded for the launch log, never fatal.
pub fn prepare_print_previews() {
    static SWEPT: std::sync::Once = std::sync::Once::new();
    SWEPT.call_once(|| {
        #[cfg(test)]
        PRINT_SWEEP_RUNS.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        sweep_print_previews_now();
    });
}

/// One launch sweep. The public entry runs this once per process; tests call
/// the named-temp form below so no test reaches into the shared OS temp.
fn sweep_print_previews_now() {
    sweep_print_previews_in(std::env::temp_dir());
}

/// One launch sweep with its retired-file temp folder named. Tests pass their
/// own scratch folder so the full sweep never reaches into the shared OS temp.
fn sweep_print_previews_in(temp_folder: impl AsRef<std::path::Path>) {
    let mut errors = Vec::new();
    // Never empty a previews folder outside the app's own data directory: in a dev single-room run the scratch
    // database can sit in Documents, and emptying a "previews" folder there deletes what is not ours. Only a print-job
    // folder carrying the app's exact ownership marker is removed there.
    if previews_sweep_allowed(&print_previews_dir(), &data_dir()) {
        if let Err(error) = sweep_preview_html_in(print_previews_dir()) {
            errors.push(format!("print previews not swept at launch: {error}"));
        }
    } else if let Err(error) = sweep_marked_print_jobs_in(print_previews_dir().join("print")) {
        errors.push(format!("crashed print jobs not swept at launch: {error}"));
    }
    let temp_folder = temp_folder.as_ref();
    if let Err(error) = sweep_retired_preview_files_in(temp_folder, data_dir()) {
        errors.push(format!(
            "retired print previews not swept at launch: {error}"
        ));
    }
    if let Err(error) = sweep_old_app_files_in(temp_folder) {
        errors.push(format!("old files not swept at launch: {error}"));
    }
    if !errors.is_empty() {
        LAUNCH_STORAGE.record(true, errors.join("; "));
    }
}

/// Empty `folder` without following a link out of it. The folder itself stays
/// when it is a real folder; a link or ordinary file at its name is removed as
/// that object, never traversed. Real folders inside it are removed
/// recursively after their own contents have been checked.
fn sweep_preview_html_in(folder: impl AsRef<std::path::Path>) -> std::io::Result<()> {
    sweep_preview_html_with(folder, remove_preview_object)
}

fn sweep_preview_html_with(
    folder: impl AsRef<std::path::Path>,
    mut remove: impl FnMut(&std::path::Path, &std::fs::Metadata) -> std::io::Result<()>,
) -> std::io::Result<()> {
    let folder = folder.as_ref();
    let Ok(meta) = std::fs::symlink_metadata(folder) else {
        return Ok(());
    };
    if meta.file_type().is_symlink() || is_reparse_point(&meta) || !meta.is_dir() {
        return remove_preview_object(folder, &meta);
    }
    let mut failures: Vec<String> = Vec::new();
    for entry in std::fs::read_dir(folder)? {
        let entry = match entry {
            Ok(entry) => entry,
            Err(error) => {
                failures.push(format!(
                    "{} cannot be listed: {error}",
                    sweep_object_name(folder)
                ));
                continue;
            }
        };
        let result = std::fs::symlink_metadata(entry.path())
            .and_then(|child_meta| remove(&entry.path(), &child_meta));
        if let Err(error) = result {
            failures.push(format!(
                "{} cannot be removed: {error}",
                sweep_object_name(&entry.path())
            ));
        }
    }
    if failures.is_empty() {
        Ok(())
    } else {
        Err(std::io::Error::other(failures.join("; ")))
    }
}

/// Remove exact `bir-*-preview.html` matches in the retired OS temp folder
/// and Android's `data_dir()/tmp`. A matching symlink is removed as a symlink;
/// a matching directory is left alone because these locations only ever held
/// files.
fn sweep_retired_preview_files_in(
    temp_folder: impl AsRef<std::path::Path>,
    app_data: impl AsRef<std::path::Path>,
) -> std::io::Result<()> {
    let mut failures: Vec<String> = Vec::new();
    for folder in [
        temp_folder.as_ref().to_path_buf(),
        app_data.as_ref().join("tmp"),
    ] {
        let Ok(entries) = std::fs::read_dir(&folder) else {
            continue;
        };
        for entry in entries {
            let entry = match entry {
                Ok(entry) => entry,
                Err(error) => {
                    failures.push(format!(
                        "{} cannot be listed: {error}",
                        sweep_object_name(&folder)
                    ));
                    continue;
                }
            };
            let retired = entry
                .file_name()
                .to_str()
                .is_some_and(is_retired_preview_file_name);
            if !retired {
                continue;
            }
            let meta = match std::fs::symlink_metadata(entry.path()) {
                Ok(meta) => meta,
                Err(error) => {
                    failures.push(format!(
                        "{} cannot be inspected: {error}",
                        sweep_object_name(&entry.path())
                    ));
                    continue;
                }
            };
            if meta.is_dir() && !meta.file_type().is_symlink() && !is_reparse_point(&meta) {
                continue;
            }
            if let Err(error) =
                std::fs::remove_file(entry.path()).or_else(|_| std::fs::remove_dir(entry.path()))
            {
                failures.push(format!(
                    "{} cannot be removed: {error}",
                    sweep_object_name(&entry.path())
                ));
            }
        }
    }
    if failures.is_empty() {
        Ok(())
    } else {
        Err(std::io::Error::other(failures.join("; ")))
    }
}

fn is_retired_preview_file_name(name: &str) -> bool {
    name.strip_prefix("bir-")
        .and_then(|rest| rest.strip_suffix("-preview.html"))
        .is_some_and(|middle| !middle.is_empty())
}

/// Remove the app's own old files from the OS temp folder, by their exact
/// name ([`is_old_app_file_name`]) and only ordinary files: a folder, a link
/// and every other name stay.
fn sweep_old_app_files_in(temp_folder: &std::path::Path) -> std::io::Result<()> {
    let Ok(entries) = std::fs::read_dir(temp_folder) else {
        return Ok(());
    };
    let mut failures: Vec<String> = Vec::new();
    for entry in entries.flatten() {
        if !entry.file_name().to_str().is_some_and(is_old_app_file_name) {
            continue;
        }
        let path = entry.path();
        let ordinary_file = std::fs::symlink_metadata(&path)
            .is_ok_and(|meta| meta.is_file() && !is_reparse_point(&meta));
        if ordinary_file && let Err(error) = std::fs::remove_file(&path) {
            failures.push(format!(
                "{} cannot be removed: {error}",
                sweep_object_name(&path)
            ));
        }
    }
    if failures.is_empty() {
        Ok(())
    } else {
        Err(std::io::Error::other(failures.join("; ")))
    }
}

/// `totp_qr_<uuid>.png`, the uuid written as `Uuid` writes it: lower case,
/// with its hyphens.
fn is_old_app_file_name(name: &str) -> bool {
    name.strip_prefix("totp_qr_")
        .and_then(|rest| rest.strip_suffix(".png"))
        .is_some_and(|id| uuid::Uuid::try_parse(id).is_ok_and(|uuid| uuid.to_string() == id))
}

fn remove_preview_object(path: &std::path::Path, meta: &std::fs::Metadata) -> std::io::Result<()> {
    if meta.file_type().is_symlink() || is_reparse_point(meta) {
        return std::fs::remove_file(path).or_else(|_| std::fs::remove_dir(path));
    }
    if !meta.is_dir() {
        return std::fs::remove_file(path);
    }
    for entry in std::fs::read_dir(path)? {
        let entry = entry?;
        let child_meta = std::fs::symlink_metadata(entry.path())?;
        remove_preview_object(&entry.path(), &child_meta)?;
    }
    std::fs::remove_dir(path)
}

#[cfg(test)]
static PRINT_SWEEP_RUNS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

/// The outcome of [`prepare_app_storage`], until it is logged.
static LAUNCH_STORAGE: Pending = Pending::new();

/// Log the outcome of [`prepare_app_storage`], once: call it right after
/// logging is installed. A call before anything was recorded logs nothing
/// and loses nothing; after the line is out, every call is a no-op.
pub fn log_app_storage() {
    LAUNCH_STORAGE.flush(|warn, line| {
        if warn {
            tracing::warn!("{line}");
        } else {
            tracing::info!("{line}");
        }
    });
}

/// Launch lines made before logging exists, logged once when it does.
struct Pending {
    lines: std::sync::Mutex<Vec<(bool, String)>>,
}

impl Pending {
    const fn new() -> Self {
        Self {
            lines: std::sync::Mutex::new(Vec::new()),
        }
    }

    /// Keep `line` (`warn`: at warning level) until [`Pending::flush`]. Lines
    /// accumulate: a sweep warning must not be overwritten by the storage line.
    fn record(&self, warn: bool, line: String) {
        self.lines
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .push((warn, line));
    }

    /// Hand the kept lines to `emit` and forget them: at most once each.
    fn flush(&self, mut emit: impl FnMut(bool, &str)) {
        let taken = std::mem::take(
            &mut *self
                .lines
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner()),
        );
        for (warn, line) in taken {
            emit(warn, &line);
        }
    }
}

// Each system's `data_dir` is shadowed by [`data_dir`] above and reached as `os::data_dir`.
#[cfg(target_os = "macos")]
mod macos;
#[cfg(target_os = "macos")]
use macos as os;
#[cfg(target_os = "macos")]
pub use macos::*;

#[cfg(target_os = "windows")]
mod windows;
#[cfg(target_os = "windows")]
use windows as os;
#[cfg(target_os = "windows")]
pub use windows::*;

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "linux")]
use linux as os;
#[cfg(target_os = "linux")]
pub use linux::*;

#[cfg(target_os = "ios")]
mod ios;
#[cfg(target_os = "ios")]
use ios as os;
#[cfg(target_os = "ios")]
pub use ios::*;

#[cfg(target_os = "android")]
mod android;
#[cfg(target_os = "android")]
use android as os;
#[cfg(target_os = "android")]
pub use android::*;

#[cfg(test)]
mod tests {
    use super::*;

    /// The seam's validation: an absolute path to an existing directory, else refused — a
    /// relative path above all, never a fall-back to the OS default.
    #[test]
    fn the_seam_validation_takes_only_an_absolute_existing_folder() {
        assert_eq!(
            validate_device_dir("").unwrap_err(),
            "the value is empty",
            "an empty value is refused like an invalid one, never a silent fall-back"
        );
        assert_eq!(
            validate_device_dir("   ").unwrap_err(),
            "the value is empty",
            "a blank value likewise"
        );
        let dir = tempfile::tempdir().unwrap();
        let absolute = dir.path().to_str().unwrap();
        assert_eq!(
            validate_device_dir(absolute).as_deref().ok(),
            Some(dir.path()),
            "an absolute existing folder passes"
        );
        assert!(
            validate_device_dir("relative/folder").is_err(),
            "a relative path is refused"
        );
        assert!(
            validate_device_dir(&format!("{absolute}/missing")).is_err(),
            "a missing folder is refused"
        );
        let file = dir.path().join("a-file");
        std::fs::write(&file, "x").unwrap();
        assert!(
            validate_device_dir(file.to_str().unwrap()).is_err(),
            "a file is not a folder"
        );
    }

    /// The seam honoured: device_dir() is the named folder, and single-room is OFF with the
    /// one log line — BIR_DATABASE_PATH is ignored for the room choice.
    #[test]
    fn the_keychain_switch_reads_the_environment_value() {
        assert!(keychain_switch_is_on(Some("1")));
        assert!(keychain_switch_is_on(Some(" 1 ")));
        assert!(keychain_switch_is_on(Some("true")));
        assert!(keychain_switch_is_on(Some("yes")));
        assert!(!keychain_switch_is_on(None));
        assert!(!keychain_switch_is_on(Some("")));
        assert!(!keychain_switch_is_on(Some("0")));
        assert!(!keychain_switch_is_on(Some("false")));
        assert!(!keychain_switch_is_on(Some("Off")));
    }

    /// F8: a previews folder outside the app's data directory is never swept — a dev scratch database in
    /// Documents must not have its sibling "previews" emptied; one inside the data directory is.
    #[test]
    fn the_preview_sweep_is_refused_outside_the_data_directory() {
        let scratch = tempfile::tempdir().unwrap();
        let data = scratch.path().join("data");
        let inside = data.join("previews");
        let outside = scratch.path().join("documents").join("previews");
        assert!(previews_sweep_allowed(&inside, &data));
        assert!(!previews_sweep_allowed(&outside, &data));
        assert!(!previews_sweep_allowed(
            std::path::Path::new("/Users/<name>/Documents/previews"),
            &data
        ));
    }

    /// Marking the same print job twice is idempotent: repeated prints reuse
    /// one artifact folder and must not fail once its marker exists.
    #[test]
    fn marking_the_same_print_job_twice_is_idempotent() {
        let scratch = tempfile::tempdir().unwrap();
        let job = scratch.path().join("job-1601C-repeat");
        std::fs::create_dir_all(&job).unwrap();
        mark_print_job_folder(&job).unwrap();
        let before = std::fs::read_to_string(job.join(".ebirforms-print-job")).unwrap();
        mark_print_job_folder(&job).unwrap();
        assert_eq!(
            std::fs::read_to_string(job.join(".ebirforms-print-job")).unwrap(),
            before
        );
    }

    /// A crashed print job whose folder carries the app's ownership marker is
    /// swept even when a development single-room layout put `previews/` outside
    /// app data.
    #[test]
    fn a_crashed_marked_print_job_outside_app_data_is_swept() {
        let scratch = tempfile::tempdir().unwrap();
        let database = scratch.path().join("room").join("bir_data.db");
        crate::db::capture_database_path_override().run(|| {
            crate::db::set_database_path_override(Some(database.clone()));
            let previews = scratch.path().join("room").join("previews");
            let job = previews.join("print").join("job-1601C-testcrash");
            let profile = job.join("webview2-profile");
            std::fs::create_dir_all(&profile).unwrap();
            std::fs::write(profile.join("cookies"), "browser state").unwrap();
            mark_print_job_folder(&job).unwrap();
            sweep_print_previews_in(scratch.path().join("test-tmp"));
            assert!(!job.exists(), "the marked crashed job is swept");
            assert!(previews.exists(), "the previews folder itself stays");
            crate::db::set_database_path_override(None);
        });
    }

    /// A folder without the app's ownership marker is never deleted by the
    /// outside-app-data sweep, however its name is shaped.
    #[test]
    fn an_unmarked_print_job_outside_app_data_is_never_touched() {
        let scratch = tempfile::tempdir().unwrap();
        let database = scratch.path().join("room").join("bir_data.db");
        crate::db::capture_database_path_override().run(|| {
            crate::db::set_database_path_override(Some(database.clone()));
            let previews = scratch.path().join("room").join("previews");
            let job = previews.join("print").join("job-1601C-notours");
            std::fs::create_dir_all(&job).unwrap();
            std::fs::write(job.join("sheet.html"), "filled").unwrap();
            sweep_print_previews_in(scratch.path().join("test-tmp"));
            assert!(job.exists(), "an unmarked folder is never touched");
            crate::db::set_database_path_override(None);
        });
    }

    /// A marker that names another folder is no ownership proof: the exact
    /// positive match is required before anything outside app data is deleted.
    #[test]
    fn a_mismatched_print_job_marker_outside_app_data_is_never_touched() {
        let scratch = tempfile::tempdir().unwrap();
        let database = scratch.path().join("room").join("bir_data.db");
        crate::db::capture_database_path_override().run(|| {
            crate::db::set_database_path_override(Some(database.clone()));
            let previews = scratch.path().join("room").join("previews");
            let job = previews.join("print").join("job-1601C-mismatched");
            std::fs::create_dir_all(&job).unwrap();
            std::fs::write(
                job.join(".ebirforms-print-job"),
                "ebirforms-print-job-v1\njob-1601C-other\n",
            )
            .unwrap();
            sweep_print_previews_in(scratch.path().join("test-tmp"));
            assert!(job.exists(), "a mismatched marker is never ownership proof");
            crate::db::set_database_path_override(None);
        });
    }

    /// A link at the layout's `previews` component is never followed into
    /// another workspace, even when the target holds a correctly marked job.
    #[cfg(unix)]
    #[test]
    fn a_previews_link_never_redirects_the_marked_job_sweep() {
        let scratch = tempfile::tempdir().unwrap();
        let database = scratch.path().join("room").join("bir_data.db");
        crate::db::capture_database_path_override().run(|| {
            crate::db::set_database_path_override(Some(database.clone()));
            let target = scratch.path().join("other-workspace");
            let job = target.join("print").join("job-1601C-linkedaway");
            std::fs::create_dir_all(&job).unwrap();
            std::fs::write(
                job.join(".ebirforms-print-job"),
                "ebirforms-print-job-v1\njob-1601C-linkedaway\n",
            )
            .unwrap();
            std::fs::create_dir_all(scratch.path().join("room")).unwrap();
            std::os::unix::fs::symlink(&target, scratch.path().join("room").join("previews"))
                .unwrap();
            sweep_print_previews_in(scratch.path().join("test-tmp"));
            assert!(job.exists(), "a linked previews folder is never followed");
            crate::db::set_database_path_override(None);
        });
    }

    /// A marker of the wrong size is no ownership proof and is never read as
    /// an unbounded string.
    #[test]
    fn an_oversized_print_job_marker_is_never_ownership_proof() {
        let scratch = tempfile::tempdir().unwrap();
        let database = scratch.path().join("room").join("bir_data.db");
        crate::db::capture_database_path_override().run(|| {
            crate::db::set_database_path_override(Some(database.clone()));
            let job = scratch
                .path()
                .join("room")
                .join("previews")
                .join("print")
                .join("job-1601C-oversized");
            std::fs::create_dir_all(&job).unwrap();
            std::fs::File::create(job.join(".ebirforms-print-job"))
                .unwrap()
                .set_len(1024 * 1024)
                .unwrap();
            sweep_print_previews_in(scratch.path().join("test-tmp"));
            assert!(job.exists(), "an oversized marker is never ownership proof");
            crate::db::set_database_path_override(None);
        });
    }

    /// A cleanup failure leaves the ownership marker behind, so the next
    /// launch retries the job instead of orphaning its remaining files.
    #[cfg(unix)]
    #[test]
    fn a_failed_marked_job_cleanup_keeps_its_ownership_marker() {
        use std::os::unix::fs::PermissionsExt;
        let scratch = tempfile::tempdir().unwrap();
        let database = scratch.path().join("room").join("bir_data.db");
        crate::db::capture_database_path_override().run(|| {
            crate::db::set_database_path_override(Some(database.clone()));
            let job = scratch
                .path()
                .join("room")
                .join("previews")
                .join("print")
                .join("job-1601C-retry");
            let held = job.join("held");
            std::fs::create_dir_all(&held).unwrap();
            let marker = job.join(".ebirforms-print-job");
            std::fs::write(&marker, "ebirforms-print-job-v1\njob-1601C-retry\n").unwrap();
            std::fs::write(held.join("browser-state"), "locked").unwrap();
            std::fs::set_permissions(&held, std::fs::Permissions::from_mode(0o500)).unwrap();
            sweep_print_previews_in(scratch.path().join("test-tmp"));
            let job_exists = job.exists();
            let marker_exists = marker.exists();
            std::fs::set_permissions(&held, std::fs::Permissions::from_mode(0o700)).unwrap();
            assert!(job_exists, "a failed cleanup leaves the job folder");
            assert!(marker_exists, "a failed cleanup keeps ownership proof");
            sweep_print_previews_in(scratch.path().join("test-tmp"));
            assert!(!job.exists(), "the next sweep retries and removes the job");
            crate::db::set_database_path_override(None);
        });
    }

    /// The one preview folder is the room layout's folder. In a single-room
    /// test it is beside that test's scratch database, never the installed
    /// app's data folder; in the ordinary multi-room layout it is the device
    /// folder's `previews/`.
    #[test]
    fn the_print_preview_folder_is_the_layouts_and_test_scratch_folder() {
        let scratch = tempfile::tempdir().unwrap();
        let database = scratch.path().join("room").join("bir_data.db");
        crate::test_env::with_var("BIR_DATABASE_PATH", None::<&str>, || {
            crate::db::capture_database_path_override().run(|| {
                crate::db::set_database_path_override(Some(database.clone()));
                assert_eq!(
                    print_previews_dir(),
                    scratch.path().join("room").join("previews")
                );
                crate::db::set_database_path_override(None);
            });
        });
    }

    /// Every test gets its own folder: the sweep itself is exercised against
    /// a folder named by the test, not the process-wide scratch data folder.
    #[test]
    fn the_preview_sweep_uses_only_the_folder_it_is_given() {
        let scratch = tempfile::tempdir().unwrap();
        let previews = scratch.path().join("previews");
        std::fs::create_dir_all(&previews).unwrap();
        let leftover = previews.join("leftover-preview.html");
        std::fs::write(&leftover, "<html>filled return</html>").unwrap();
        sweep_preview_html_in(&previews).unwrap();
        assert!(!leftover.exists(), "the launch sweep removes it");
    }

    /// The retired temp-folder locations are swept once by their exact
    /// filename pattern. Other temp files stay, and a match is removed as the
    /// object it is, never traversed.
    #[test]
    fn the_retired_temp_preview_locations_are_swept_by_exact_pattern() {
        let scratch = tempfile::tempdir().unwrap();
        let old_temp = scratch.path().join("tmp");
        let data = scratch.path().join("data");
        std::fs::create_dir_all(&old_temp).unwrap();
        std::fs::create_dir_all(data.join("tmp")).unwrap();
        let retired = old_temp.join("bir-old-preview.html");
        let android_retired = data.join("tmp").join("bir-android-preview.html");
        let keep = old_temp.join("bir-other.txt");
        let keep_prefix = old_temp.join("xbir-old-preview.html");
        std::fs::write(&retired, "filled").unwrap();
        std::fs::write(&android_retired, "filled").unwrap();
        std::fs::write(&keep, "keep").unwrap();
        std::fs::write(&keep_prefix, "keep").unwrap();
        sweep_retired_preview_files_in(&old_temp, &data).unwrap();
        assert!(!retired.exists());
        assert!(!android_retired.exists());
        assert!(keep.exists());
        assert!(keep_prefix.exists());
    }

    /// The start's sweep clears the app's own old files out of the temp folder
    /// by their exact name, and only ordinary files.
    #[test]
    fn the_launch_sweep_clears_the_apps_old_files_and_no_other() {
        let scratch = tempfile::tempdir().unwrap();
        let temp = scratch.path().join("tmp");
        std::fs::create_dir_all(&temp).unwrap();
        let id = "0f8fad5b-d9cb-469f-a165-70867728950e";
        let old = [
            format!("totp_qr_{id}.png"),
            format!("totp_qr_{}.png", uuid::Uuid::new_v4()),
        ];
        let others = [
            "totp_qr_.png".to_string(),
            "totp_qr_notes.png".to_string(),
            format!("totp_qr_{id}.png.txt"),
            format!("totp_qr_{id}.jpg"),
            format!("totp_qr_{id}-2.png"),
            // An id of its own: file names on macOS and Windows ignore case.
            "totp_qr_3F2504E0-4F89-41D3-9A0C-0305E82C3301.png".to_string(),
            format!("totp_qr_{}.png", id.replace('-', "")),
            format!("my_totp_qr_{id}.png"),
            format!("{id}.png"),
        ];
        for name in old.iter().chain(&others) {
            std::fs::write(temp.join(name), "x").unwrap();
        }
        let folder = temp.join("totp_qr_7c9e6679-7425-40de-944b-e07fc1f90ae7.png");
        std::fs::create_dir(&folder).unwrap();
        #[cfg(unix)]
        let (link, target) = {
            let target = scratch.path().join("kept.png");
            let link = temp.join("totp_qr_16fd2706-8baf-433b-82eb-8c7fada847da.png");
            std::fs::write(&target, "x").unwrap();
            std::os::unix::fs::symlink(&target, &link).unwrap();
            (link, target)
        };

        let database = scratch.path().join("room").join("bir_data.db");
        crate::db::capture_database_path_override().run(|| {
            crate::db::set_database_path_override(Some(database.clone()));
            sweep_print_previews_in(&temp);
            crate::db::set_database_path_override(None);
        });

        for name in &old {
            assert!(!temp.join(name).exists(), "{name} is removed");
        }
        for name in &others {
            assert!(temp.join(name).exists(), "{name} stays");
        }
        assert!(folder.is_dir(), "a folder stays");
        #[cfg(unix)]
        {
            assert!(std::fs::symlink_metadata(&link).is_ok(), "a link stays");
            assert!(target.exists(), "and so does its file");
        }
    }

    /// An undeletable retired file is one failure, not the end of the sweep:
    /// later retired files still go and the failure is reported once by the caller.
    #[cfg(unix)]
    #[test]
    fn the_retired_sweep_continues_after_a_file_it_cannot_remove() {
        use std::os::unix::fs::PermissionsExt;
        let scratch = tempfile::tempdir().unwrap();
        let old_temp = scratch.path().join("tmp");
        let data = scratch.path().join("data");
        std::fs::create_dir_all(&old_temp).unwrap();
        std::fs::create_dir_all(data.join("tmp")).unwrap();
        let stuck = old_temp.join("bir-stuck-preview.html");
        let later = data.join("tmp").join("bir-later-preview.html");
        std::fs::write(&stuck, "filled").unwrap();
        std::fs::write(&later, "filled").unwrap();
        std::fs::set_permissions(&old_temp, std::fs::Permissions::from_mode(0o555)).unwrap();
        assert!(sweep_retired_preview_files_in(&old_temp, &data).is_err());
        assert!(stuck.exists());
        assert!(!later.exists());
        std::fs::set_permissions(&old_temp, std::fs::Permissions::from_mode(0o755)).unwrap();
    }

    /// One stuck preview object does not stop the sweep before a later object.
    #[test]
    fn the_preview_sweep_continues_after_a_file_it_cannot_remove() {
        let scratch = tempfile::tempdir().unwrap();
        let previews = scratch.path().join("previews");
        std::fs::create_dir_all(&previews).unwrap();
        let first = previews.join("first.html");
        let later = previews.join("later.html");
        std::fs::write(&first, "first").unwrap();
        std::fs::write(&later, "later").unwrap();
        let attempted = std::cell::RefCell::new(Vec::new());
        let result = sweep_preview_html_with(&previews, |path, _| {
            let mut attempted = attempted.borrow_mut();
            attempted.push(path.to_path_buf());
            if path.file_name() == Some(std::ffi::OsStr::new("first.html")) {
                Err(std::io::Error::other("in use"))
            } else {
                std::fs::remove_file(path)
            }
        });
        let message = result
            .expect_err("the stuck object is reported")
            .to_string();
        assert!(message.contains("first.html"), "{message}");
        assert!(
            !message.contains(&previews.display().to_string()),
            "the failure carries the object name, not its home-bearing path: {message}"
        );
        let attempted = attempted.borrow();
        assert_eq!(
            attempted.len(),
            2,
            "both objects were attempted: {attempted:?}"
        );
        assert!(attempted.iter().any(|path| path == &first), "{attempted:?}");
        assert!(attempted.iter().any(|path| path == &later), "{attempted:?}");
        assert!(first.exists());
        assert!(!later.exists());
    }

    /// The public launch sweep is process-once: repeated Door calls do not
    /// sweep (or repeat its warning) again.
    #[test]
    fn two_launch_sweep_calls_run_one_sweep() {
        let scratch = tempfile::tempdir().unwrap();
        let database = scratch.path().join("room").join("bir_data.db");
        crate::db::capture_database_path_override().run(|| {
            crate::db::set_database_path_override(Some(database));
            prepare_print_previews();
            prepare_print_previews();
            crate::db::set_database_path_override(None);
        });
        assert_eq!(
            PRINT_SWEEP_RUNS.load(std::sync::atomic::Ordering::SeqCst),
            1
        );
    }

    /// A sweep failure and the iOS storage line are both kept, in the order
    /// they happened, instead of one overwriting the other.
    #[test]
    fn pending_launch_storage_lines_do_not_overwrite_each_other() {
        let pending = Pending::new();
        let mut logged = Vec::new();
        pending.record(true, "Print previews not swept at launch: denied".into());
        pending.record(false, "App storage at launch: protected".into());
        pending.flush(|warn, line| logged.push((warn, line.to_owned())));
        assert_eq!(
            logged,
            [
                (
                    true,
                    "Print previews not swept at launch: denied".to_owned()
                ),
                (false, "App storage at launch: protected".to_owned())
            ]
        );
    }

    /// The launch outcome is kept until logging exists and logged exactly
    /// once: a flush before it was recorded loses nothing, and later flushes
    /// log nothing more.
    #[test]
    fn the_launch_outcome_is_logged_once_however_late_logging_starts() {
        let pending = Pending::new();
        let mut logged = Vec::new();
        pending.flush(|warn, line| logged.push((warn, line.to_owned())));
        assert!(logged.is_empty(), "nothing recorded yet, nothing logged");
        pending.record(false, "App storage at launch: …".into());
        for _ in 0..3 {
            pending.flush(|warn, line| logged.push((warn, line.to_owned())));
        }
        assert_eq!(logged, [(false, "App storage at launch: …".to_owned())]);
        pending.record(true, "App storage at launch: warning".into());
        pending.flush(|warn, line| logged.push((warn, line.to_owned())));
        assert_eq!(logged.len(), 2);
        assert!(logged[1].0, "a warning stays a warning");
    }

    #[test]
    fn a_phone_opens_only_https_or_loopback_http_in_the_browser() {
        for allowed in [
            "https://account.buwiz.com/login/device?user_code=ABCD-EFGH",
            "HTTPS://Account.Buwiz.com/",
            "https://203.0.113.7/login",
            "http://localhost:3008/login/device",
            "http://LOCALHOST/",
            "http://127.0.0.1:3008/",
            "http://127.1/",
            "http://[::1]:3008/",
        ] {
            assert!(browser_url_allowed(allowed), "{allowed}");
        }
        for refused in [
            "http://account.buwiz.com/login",
            "http://10.0.2.2:3008/login",
            "http://localhost.evil.example/",
            "https://user:secret@account.buwiz.com/",
            "https://user@account.buwiz.com/",
            "javascript:alert(1)",
            "file:///etc/passwd",
            "intent://scan/#Intent;scheme=zxing;end",
            "mailto:support@buwiz.com",
            "tel:123",
            "https://account.buwiz.com/a b",
            "https://account.buwiz.com/\n",
            "not a url",
            "",
        ] {
            assert!(!browser_url_allowed(refused), "{refused}");
        }
    }

    #[test]
    fn keychain_disabled_follows_buwiz_no_keychain() {
        crate::test_env::with_var(NO_KEYCHAIN_ENV, Some("1"), || {
            assert!(keychain_disabled());
        });
    }

    #[test]
    fn a_test_build_has_the_keychain_off_even_when_the_switch_is_off() {
        crate::test_env::with_var(NO_KEYCHAIN_ENV, Some("0"), || {
            assert!(keychain_disabled());
        });
    }

    /// A test build never uses a data folder outside the system temp folder: with the account's own home it gets a
    /// scratch folder, never the real one; a test that points the home at a temp folder keeps that folder.
    #[cfg(not(target_os = "android"))]
    #[test]
    fn a_test_build_never_uses_the_real_data_folder() {
        let temp = std::env::temp_dir().canonicalize().unwrap();
        let real = os_data_dir_path();
        let dir = data_dir();
        assert!(
            dir.canonicalize().unwrap().starts_with(&temp),
            "{}",
            dir.display()
        );
        assert!(
            in_temp_folder(&real) || (dir != real && !dir.starts_with(&real)),
            "{} is the real data folder {}",
            dir.display(),
            real.display()
        );

        let home = tempfile::tempdir().unwrap();
        crate::test_env::with_vars(
            [
                ("HOME", Some(home.path().as_os_str())),
                ("XDG_DATA_HOME", None),
                ("LOCALAPPDATA", Some(home.path().as_os_str())),
            ],
            || assert_eq!(data_dir(), os_data_dir()),
        );
    }

    /// The system's data folder is named without being made; only [`os_data_dir`] makes it.
    #[cfg(not(target_os = "android"))]
    #[test]
    fn the_system_data_folder_is_named_without_being_made() {
        let home = tempfile::tempdir().unwrap();
        crate::test_env::with_vars(
            [
                ("HOME", Some(home.path().as_os_str())),
                ("XDG_DATA_HOME", None),
                ("LOCALAPPDATA", Some(home.path().as_os_str())),
            ],
            || {
                let path = os_data_dir_path();
                assert!(path.starts_with(home.path()), "{}", path.display());
                assert_eq!(std::fs::read_dir(home.path()).unwrap().count(), 0);
                assert_eq!(os_data_dir(), path);
                assert!(path.is_dir());
            },
        );
    }

    /// A scratch folder an earlier process with this id left is emptied on its first use, and only then; a prefix
    /// that would name a folder deeper in the temp folder removes nothing.
    #[test]
    fn a_scratch_folder_is_emptied_once_per_process() {
        let prefix = "bir-test-scratch-check";
        let dir = temp_dir().join(format!("{prefix}-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("old")).unwrap();
        std::fs::write(dir.join("old").join("install_id"), "stale").unwrap();
        let once = std::sync::OnceLock::new();
        assert_eq!(fresh_scratch_dir(&once, prefix), dir);
        assert!(!dir.exists(), "an earlier process's files are gone");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("now"), "this process").unwrap();
        assert_eq!(fresh_scratch_dir(&once, prefix), dir);
        assert!(dir.join("now").exists(), "emptied only on the first use");
        std::fs::remove_dir_all(&dir).unwrap();

        let other = tempfile::tempdir().unwrap();
        let kept = other.path().join(format!("x-{}", std::process::id()));
        std::fs::create_dir_all(&kept).unwrap();
        let prefix = format!("{}/x", other.path().file_name().unwrap().to_string_lossy());
        fresh_scratch_dir(&std::sync::OnceLock::new(), &prefix);
        assert!(
            kept.is_dir(),
            "a folder not named <prefix>-<pid> in the temp folder stays"
        );
    }

    /// A link at the scratch folder is removed as a link: the folder it points at, and its files, stay.
    #[cfg(unix)]
    #[test]
    fn a_link_at_the_scratch_folder_is_removed_never_followed() {
        let prefix = "bir-test-scratch-link";
        let link = temp_dir().join(format!("{prefix}-{}", std::process::id()));
        let _ = std::fs::remove_file(&link);
        let target = tempfile::tempdir().unwrap();
        std::fs::write(target.path().join("kept"), "not ours").unwrap();
        std::os::unix::fs::symlink(target.path(), &link).unwrap();
        assert_eq!(fresh_scratch_dir(&std::sync::OnceLock::new(), prefix), link);
        assert!(
            std::fs::symlink_metadata(&link).is_err(),
            "the link is gone"
        );
        assert!(
            target.path().join("kept").is_file(),
            "its target is untouched"
        );
    }

    /// A junction at the scratch folder is removed as a link: the folder it points at, and its files, stay.
    #[cfg(windows)]
    #[test]
    fn a_junction_at_the_scratch_folder_is_removed_never_followed() {
        let prefix = "bir-test-scratch-junction";
        let link = temp_dir().join(format!("{prefix}-{}", std::process::id()));
        let _ = std::fs::remove_dir(&link);
        let target = tempfile::tempdir().unwrap();
        std::fs::write(target.path().join("kept"), "not ours").unwrap();
        let made = std::process::Command::new("cmd")
            .args(["/C", "mklink", "/J"])
            .arg(&link)
            .arg(target.path())
            .output()
            .unwrap();
        assert!(made.status.success(), "mklink /J: {made:?}");
        assert!(is_reparse_point(&std::fs::symlink_metadata(&link).unwrap()));
        assert_eq!(fresh_scratch_dir(&std::sync::OnceLock::new(), prefix), link);
        assert!(
            std::fs::symlink_metadata(&link).is_err(),
            "the junction is gone"
        );
        assert!(
            target.path().join("kept").is_file(),
            "its target is untouched"
        );
    }

    #[cfg(target_os = "android")]
    #[test]
    fn android_keychain_is_disabled_even_when_the_switch_is_off() {
        crate::test_env::with_var(NO_KEYCHAIN_ENV, Some("0"), || {
            assert!(keychain_disabled());
        });
    }
}

/// Read a child stream to its end, keeping at most `cap` bytes. The pipe is
/// always drained to the end, so the child never blocks on a full pipe; memory
/// stays bounded by the cap plus one read buffer however much the job prints.
#[cfg(any(
    target_os = "linux",
    windows,
    all(target_os = "macos", not(feature = "mas_build"))
))]
pub(crate) async fn drain_capped<R: tokio::io::AsyncRead + Unpin>(
    mut reader: R,
    cap: usize,
) -> Result<Vec<u8>, std::io::Error> {
    use tokio::io::AsyncReadExt;
    let mut kept = Vec::new();
    let mut buf = [0u8; 8192];
    loop {
        match reader.read(&mut buf).await {
            Ok(0) => break,
            Ok(n) => {
                let room = cap.saturating_sub(kept.len());
                if room > 0 {
                    kept.extend_from_slice(&buf[..n.min(room)]);
                }
            }
            Err(err) => return Err(err),
        }
    }
    Ok(kept)
}

/// Spawn the command with both streams piped and read them incrementally,
/// keeping at most `cap` bytes of each. A job that prints forever cannot fill
/// memory: the pipes are drained but the bytes past the cap are never stored.
#[cfg(any(
    target_os = "linux",
    windows,
    all(target_os = "macos", not(feature = "mas_build"))
))]
pub(crate) async fn run_capped(
    command: &mut tokio::process::Command,
    cap: usize,
) -> Result<std::process::Output, std::io::Error> {
    let mut child = command
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()?;
    let stdout = child.stdout.take().expect("stdout is piped");
    let stderr = child.stderr.take().expect("stderr is piped");
    let (stdout, stderr) = tokio::join!(drain_capped(stdout, cap), drain_capped(stderr, cap));
    // The child is reaped even when a read failed, so no zombie is left.
    let status = child.wait().await?;
    Ok(std::process::Output {
        status,
        stdout: stdout?,
        stderr: stderr?,
    })
}
