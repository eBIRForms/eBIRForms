//! The database of the first app (0.1.x), which encrypted it with SQLCipher, found and offered like the legacy file.
//!
//! 0.1.x kept one SQLCipher 4 `bir_data.db` (WAL mode) in its own data folder ([`crate::platform::sqlcipher_app_dir`]):
//! the App Group container `~/Library/Group Containers/group.dev.goldcoders.bir` on macOS,
//! `%LOCALAPPDATA%\Taxman\eBIRForms` on Windows, `~/.taxman-ebir` on Linux. Its key is 32 raw bytes, kept as 64 hex
//! characters in the OS credential store under `com.ebir.rust` / `sqlcipher_master_key`, or in `bir_key.txt` beside
//! the database where that store could not be used. The app that ships now is plain SQLite with its own data folder,
//! and its legacy claim ([`crate::legacy_claim`]) looks only at `<device folder>/bir_data.db`, so it never saw that
//! database: an update from 0.1.x showed none of the person's taxpayers.
//!
//! [`stage_here`] closes that gap. It decrypts the earlier database, with the transactions its WAL committed, into the
//! device folder's legacy path ([`Layout::legacy_database`]). From there the claim moves it into the account's room, or
//! offers it to an account whose room already has data, exactly as it does an earlier plain file, with its own unlock
//! and safety copy. The earlier folder is only read: its database, WAL and key file are never written, moved or
//! deleted. A marker in the device folder ([`MARKER_FILE`]) records what was staged, so once the claim has renamed
//! the staged copy aside, the same database is not staged again.

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::Duration;

use aes::Aes256;
use pbkdf2::hmac::{Hmac, Mac};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256, Sha512};
use zeroize::Zeroizing;

use crate::rooms::{Layout, ROOM_DB_FILE};

/// The OS credential that holds the first app's key: its service and account.
pub const KEY_SERVICE: &str = "com.ebir.rust";
pub const KEY_ACCOUNT: &str = "sqlcipher_master_key";
/// The first app's key file, beside its database, written where the OS credential store could not be used.
pub const KEY_FILE: &str = "bir_key.txt";
/// The record of the last staged database, in the device folder.
pub const MARKER_FILE: &str = "sqlcipher-import.json";
/// The staged copy while it is written and checked, in the device folder.
const PARTIAL_FILE: &str = "bir_data.db.sqlcipher-import.partial";

// SQLCipher 4's defaults, which 0.1.x never changed (it set only a raw key).
const PAGE_SIZE: usize = 4096;
const SALT_SIZE: usize = 16;
const IV_SIZE: usize = 16;
const HMAC_SIZE: usize = 64;
/// Each page's reserved tail: the IV, then the HMAC-SHA512 (80 bytes, already a multiple of the AES block).
const RESERVE: usize = IV_SIZE + HMAC_SIZE;
/// The HMAC key is PBKDF2-HMAC-SHA512 of the key, over the file's salt with every byte XORed with this mask.
const HMAC_SALT_MASK: u8 = 0x3a;
const HMAC_KDF_ROUNDS: u32 = 2;
const SQLITE_HEADER: &[u8; 16] = b"SQLite format 3\0";
const WAL_HEADER_SIZE: usize = 32;
const WAL_FRAME_HEADER_SIZE: usize = 24;

#[derive(Debug, thiserror::Error)]
pub enum ImportError {
    #[error("the earlier database could not be read or staged: {0}")]
    Io(#[from] std::io::Error),
    #[error("the earlier database's key could not be read: {0}")]
    Key(String),
    #[error("the earlier database could not be decrypted: {0}")]
    Decrypt(String),
    #[error("the decrypted database failed its check: {0}")]
    Check(String),
}

/// How a key read failure is answered and remembered. Only a definitive answer is recorded against
/// the content's fingerprint: an unavailable store is asked again at the next open.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum KeyError {
    /// The store answered and holds no key, or the key file is malformed: definitive — while the
    /// database is unchanged the store is never asked again (a refusal there can prompt forever).
    Definitive(String),
    /// The store could not be asked or gave no answer — a timeout, an unavailable or unreadable
    /// store, a declined prompt the system does not remember. NOT recorded: the next open asks again,
    /// so a slow or locked keychain at one open never hides the data from every later one.
    Unavailable(String),
}

impl KeyError {
    /// The failure's text for the error chain.
    pub fn message(&self) -> &str {
        match self {
            KeyError::Definitive(text) | KeyError::Unavailable(text) => text,
        }
    }
}

impl std::fmt::Display for KeyError {
    fn fmt(&self, out: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        out.write_str(self.message())
    }
}

/// What [`stage`] did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Staged {
    /// No earlier encrypted database there, or this build keeps its own data in that same folder.
    Nothing,
    /// A legacy file is already in the device folder: the claim takes that one first, and this database waits.
    LegacyPresent,
    /// This database, unchanged, was staged before.
    AlreadyStaged,
    /// This database, unchanged, was tried before and its key could not be read or its content not
    /// decrypted: the refusal is recorded in the marker, and the OS keychain is not asked again while
    /// the database is unchanged — only a person's action ([`retry_here`]) asks again.
    KeyRefused,
    /// Decrypted into the device folder's legacy path.
    Staged { source: PathBuf },
}

/// What the marker records for one fingerprint of the earlier database.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
enum Outcome {
    /// Decrypted into the legacy path.
    #[default]
    Staged,
    /// The key could not be read, or the content could not be decrypted or did not pass its check.
    /// While the database is unchanged the OS keychain is not asked again: a refusal there can prompt
    /// forever, and an account open must never be held up by it.
    Refused { reason: String },
}

/// What was staged or refused last: the earlier database's path, size and modification time, the content
/// hash of the database AND of its WAL (so transactions that exist only in the WAL are offered again),
/// and what came of it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct Marker {
    source: String,
    len: u64,
    modified: String,
    sha256: String,
    #[serde(default)]
    wal_sha256: String,
    /// The WAL's size and modification time, empty when there is no WAL: with the main file's own
    /// length and modification time they are the cheap first comparison — the content hashes are
    /// computed only when a time or length differs.
    #[serde(default)]
    wal_len: u64,
    #[serde(default)]
    wal_modified: String,
    #[serde(default)]
    outcome: Outcome,
}

/// Two account opens in a row can stage at once (staging deliberately runs outside the claim's run
/// lock, so it never holds one open up behind another): this serialises them, so two stagings never
/// write the same partial copy.
static STAGE_RUN: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// [`stage`] for this install: the first app's folder on this system, the device folder of [`Layout::here`], and the
/// key from where the first app kept it ([`read_key`]). Never in a test build (the tests call [`stage`] with folders
/// of their own), in single-room mode, with the device-folder seam, or while the debug dev database is chosen: none of
/// those is an install's own device folder.
pub fn stage_here() -> Result<Staged, ImportError> {
    let Some((source_dir, layout)) = install() else {
        return Ok(Staged::Nothing);
    };
    let _run = STAGE_RUN.lock().unwrap_or_else(|error| error.into_inner());
    stage(&source_dir, &layout, bounded_key(OPEN_KEY_TIMEOUT))
}

/// The retry a person asks for (the palette's "Look again"): a recorded refusal is cleared first,
/// so the key is asked again even though the database is unchanged, and the keychain may take long
/// enough for the person to answer its prompt. It is the ONLY clearer of a refusal: the offer's Add
/// is about the offered file, so an ordinary open after it still finds the refusal recorded and the
/// keychain is never prompted for what nobody asked.
pub fn retry_here() -> Result<Staged, ImportError> {
    let Some((source_dir, layout)) = install() else {
        return Ok(Staged::Nothing);
    };
    let _run = STAGE_RUN.lock().unwrap_or_else(|error| error.into_inner());
    if let Some(marker) = read_marker(&layout)
        && matches!(marker.outcome, Outcome::Refused { .. })
    {
        let _ = fs::remove_file(layout.device_dir().join(MARKER_FILE));
    }
    stage(&source_dir, &layout, bounded_key(MANUAL_KEY_TIMEOUT))
}

/// This install's staging input, or `None` where staging must never run: a test build (the tests call
/// [`stage`] with folders of their own), single-room mode, the device-folder seam, or the debug dev
/// database — none of those is an install's own device folder.
fn install() -> Option<(PathBuf, Layout)> {
    if cfg!(any(test, feature = "test-support"))
        || crate::db::single_room_database().is_some()
        || crate::platform::device_dir_override().is_some()
        || crate::dev_mode::dev_database_path().is_some()
    {
        return None;
    }
    crate::platform::sqlcipher_app_dir().map(|source_dir| (source_dir, Layout::here()))
}

/// How long the OS keychain may take while an account opens. A credential that is there answers in
/// milliseconds; this bound only cuts off a store that prompts or hangs (a locked login keychain, a
/// Linux Secret Service prompt), so the account open is never held up for it.
const OPEN_KEY_TIMEOUT: Duration = Duration::from_secs(5);
/// How long it may take when a person just asked for the retry: long enough to notice the store's
/// prompt and answer it.
const MANUAL_KEY_TIMEOUT: Duration = Duration::from_secs(60);

/// [`read_key`] on a helper thread, bounded: a store that does not answer within `timeout` is an
/// unavailable answer, never a blocked caller — and never a recorded refusal, so the next open asks
/// again. The helper thread is detached; a store that never answers leaves it parked inside the OS
/// call, which writes nothing.
fn bounded_key(timeout: Duration) -> impl FnOnce(&Path) -> Result<String, KeyError> {
    move |source_dir: &Path| {
        let dir = source_dir.to_owned();
        let (send, receive) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let _ = send.send(read_key(&dir));
        });
        match receive.recv_timeout(timeout) {
            Ok(result) => result,
            Err(error) => Err(KeyError::Unavailable(format!(
                "the OS keychain did not answer within {} seconds ({error})",
                timeout.as_secs()
            ))),
        }
    }
}

/// Decrypt `<source_dir>/bir_data.db` (and what its WAL committed) into `layout`'s legacy path, when that path is free
/// and this database was not staged before. `read_key` is asked only when there is something new to decrypt: the
/// marker's fingerprint covers the database AND its WAL, so a change that exists only in the WAL is staged again,
/// while a recorded refusal or failure for unchanged content is never retried here — only [`retry_here`] retries it.
/// The copy is written beside the legacy path, checked with `PRAGMA integrity_check`, and only then linked into place
/// without replacing anything; a failure leaves the device folder as it was.
pub fn stage(
    source_dir: &Path,
    layout: &Layout,
    read_key: impl FnOnce(&Path) -> Result<String, KeyError>,
) -> Result<Staged, ImportError> {
    if same_folder(source_dir, layout.device_dir()) {
        return Ok(Staged::Nothing);
    }
    let source = source_dir.join(ROOM_DB_FILE);
    match fs::symlink_metadata(&source) {
        Ok(meta) if meta.is_file() => {}
        Ok(_) => return Ok(Staged::Nothing),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Staged::Nothing),
        Err(error) => return Err(error.into()),
    }
    if exists(&layout.legacy_database())? {
        return Ok(Staged::LegacyPresent);
    }
    let source_text = source.to_string_lossy().into_owned();
    // Stat first, read never when nothing changed: the marker holds the lengths and modification
    // times of the database AND its WAL, so a match here is the same database — no byte of what can
    // be a large file is read, nothing is hashed, and the marker is not rewritten. Only when the
    // metadata differs is the content read and hashed, so a rewrite of the same bytes (or a marker
    // an older version wrote without the WAL's stat) is still the same database.
    let main_stat = fs::symlink_metadata(&source)?;
    let (wal_len_stat, wal_modified_stat) = wal_stat(&source);
    let marker = read_marker(layout).filter(|marker| marker.source == source_text);
    if let Some(marker) = &marker
        && marker.len == main_stat.len()
        && marker.modified == modified_text(&main_stat)
        && marker.wal_len == wal_len_stat
        && marker.wal_modified == wal_modified_stat
    {
        return Ok(match marker.outcome {
            Outcome::Staged => Staged::AlreadyStaged,
            Outcome::Refused { .. } => Staged::KeyRefused,
        });
    }
    // 0.1.x can still be running and writing: the main file and the WAL are read apart, so the main
    // file is re-checked after the WAL is read and the pair read again when it changed. A database
    // that keeps changing is left for the next open, its committed content never half-read.
    let Some((meta, bytes, wal, wal_len, wal_modified)) = read_snapshot(&source)? else {
        tracing::info!(
            "the first app's database kept changing while it was read; trying again at the next open"
        );
        return Ok(Staged::Nothing);
    };
    if bytes.starts_with(SQLITE_HEADER) {
        // A plain file there was never the first app's: it encrypted every database it wrote.
        tracing::info!("the first app's folder holds a plain database; nothing to decrypt");
        return Ok(Staged::Nothing);
    }
    let hashes = std::sync::OnceLock::new();
    let hashes = |bytes: &[u8], wal: &Option<Vec<u8>>| {
        hashes
            .get_or_init(|| {
                (
                    hex::encode(Sha256::digest(bytes)),
                    wal.as_ref()
                        .map(|wal| hex::encode(Sha256::digest(wal)))
                        .unwrap_or_default(),
                )
            })
            .clone()
    };
    let fingerprint = |outcome| {
        let (sha256, wal_sha256) = hashes(&bytes, &wal);
        Marker {
            source: source_text.clone(),
            len: meta.len(),
            modified: modified_text(&meta),
            sha256,
            wal_sha256,
            wal_len,
            wal_modified: wal_modified.clone(),
            outcome,
        }
    };
    if let Some(marker) = &marker {
        let (sha256, wal_sha256) = hashes(&bytes, &wal);
        if marker.sha256 == sha256 && marker.wal_sha256 == wal_sha256 {
            // The same content under drifted metadata (a rewrite of the same bytes, or an older
            // marker without the WAL's stat). The refresh write brings the marker to the current
            // stat so the next open is stat-only; its failure is only logged — the content answer
            // stands either way.
            match marker.outcome {
                Outcome::Staged => {
                    refresh_marker(layout, &fingerprint(Outcome::Staged));
                    return Ok(Staged::AlreadyStaged);
                }
                Outcome::Refused { .. } => {
                    refresh_marker(layout, &fingerprint(marker.outcome.clone()));
                    return Ok(Staged::KeyRefused);
                }
            }
        }
    }
    // New or changed content: the key is asked for. A definitive answer — no key in the store, a
    // malformed key, content that fails decryption or the integrity check — is recorded against this
    // fingerprint and never retried while it is unchanged. An unavailable store (a timeout, a store
    // that cannot be asked) is recorded NOWHERE: the next open asks again, so one slow or locked
    // keychain never hides the data from every later open. IO errors writing the copy (transient: a
    // full disk, a locked path) are retried at the next open too.
    let key_text = match read_key(source_dir) {
        Ok(text) => Zeroizing::new(text),
        Err(error) => {
            if matches!(error, KeyError::Definitive(_)) {
                let error = ImportError::Key(error.message().to_owned());
                record_refusal(layout, &fingerprint, &error);
                return Err(error);
            }
            tracing::warn!(
                "the first app's key could not be asked this time ({}); the next open asks again",
                error.message()
            );
            return Err(ImportError::Key(error.message().to_owned()));
        }
    };
    let key = match parse_key(&key_text) {
        Ok(key) => key,
        Err(error) => {
            record_refusal(layout, &fingerprint, &error);
            return Err(error);
        }
    };
    let plain = match decrypt(&bytes, wal.as_deref(), &key) {
        Ok(plain) => plain,
        Err(error) => {
            record_refusal(layout, &fingerprint, &error);
            return Err(error);
        }
    };
    match publish(layout, &plain)? {
        Published::Staged => {
            // The copy is already linked into the legacy path: the staging answer stands even when
            // the marker cannot be written. Without the marker the next open decrypts the same
            // content again — wasteful, never wrong — so the failure is only logged.
            if let Err(write) = write_marker(layout, &fingerprint(Outcome::Staged)) {
                tracing::warn!(
                    "the first app's staging could not be recorded; the next open decrypts it again: {write}"
                );
            }
            Ok(Staged::Staged { source })
        }
        Published::LegacyPresent => Ok(Staged::LegacyPresent),
        Published::CheckFailed(error) => {
            let error = ImportError::Check(error);
            record_refusal(layout, &fingerprint, &error);
            Err(error)
        }
    }
}

/// A marker rewrite that only refreshes or upgrades what is already recorded: a failure is logged,
/// never propagated — the answer the marker supported stands either way.
fn refresh_marker(layout: &Layout, marker: &Marker) {
    if let Err(write) = write_marker(layout, marker) {
        tracing::warn!("the first app's marker could not be refreshed: {write}");
    }
}

/// A refusal or failure worth not repeating: recorded in the marker against the content's fingerprint.
/// While the database and its WAL are unchanged the keychain is never asked again. IO errors are not
/// recorded: they are transient and carry no information about the key or the content.
fn record_refusal(layout: &Layout, fingerprint: &impl Fn(Outcome) -> Marker, error: &ImportError) {
    let outcome = Outcome::Refused {
        reason: error.to_string(),
    };
    if let Err(write) = write_marker(layout, &fingerprint(outcome)) {
        tracing::warn!("the refusal of the first app's key could not be recorded: {write}");
    }
}

/// The WAL's length and modification time for the marker's cheap comparison (0 and empty when there
/// is no WAL): a stat only, never a read.
fn wal_stat(source: &Path) -> (u64, String) {
    let mut name = source.as_os_str().to_owned();
    name.push("-wal");
    match fs::symlink_metadata(PathBuf::from(name)) {
        Ok(meta) if meta.is_file() => (meta.len(), modified_text(&meta)),
        _ => (0, String::new()),
    }
}

/// The main file and its WAL as one snapshot, with the WAL's length and modification time for the
/// marker's cheap comparison (empty when there is no WAL): the main file's stat is re-checked after
/// the WAL is read and the pair read again when it changed, up to three times. `None`: it kept
/// changing — nothing is staged this time, and nothing is recorded, so the next open tries again.
#[allow(clippy::type_complexity)]
fn read_snapshot(
    source: &Path,
) -> Result<Option<(fs::Metadata, Vec<u8>, Option<Vec<u8>>, u64, String)>, ImportError> {
    for _ in 0..3 {
        let meta = fs::symlink_metadata(source)?;
        let bytes = fs::read(source)?;
        let wal = read_wal(source)?;
        let (wal_len, wal_modified) = wal_stat(source);
        let after = fs::symlink_metadata(source)?;
        if after.len() == meta.len() && modified_text(&after) == modified_text(&meta) {
            return Ok(Some((meta, bytes, wal, wal_len, wal_modified)));
        }
    }
    Ok(None)
}

/// The first app's key, as it read it: `bir_key.txt` beside the database first (it exists only because the OS store
/// could not be used), then the OS credential store. Every OS read returns first on
/// [`crate::platform::keychain_disabled`].
pub fn read_key(source_dir: &Path) -> Result<String, KeyError> {
    if let Ok(text) = fs::read_to_string(source_dir.join(KEY_FILE))
        && text.trim().len() == 64
    {
        return Ok(text.trim().to_owned());
    }
    os_key()
}

/// macOS: the login keychain, through the Security framework and then the `security` tool, as the first app read it.
#[cfg(target_os = "macos")]
fn os_key() -> Result<String, KeyError> {
    use crate::keychain::{Lookup, NativeKeychain, SecurityCli, read_with_fallback};
    match read_with_fallback(&NativeKeychain, &SecurityCli, KEY_SERVICE, KEY_ACCOUNT) {
        Lookup::Found(key) => Ok(key),
        // The store answered and holds no key: the one definitive answer a read can give.
        Lookup::Missing => Err(KeyError::Definitive(
            "the keychain holds no key for it".to_owned(),
        )),
        // An error answer or a store that cannot be asked at all: neither says anything about the
        // key, so neither is recorded — the next open asks again.
        Lookup::Unreadable(error) | Lookup::Unavailable(error) => Err(KeyError::Unavailable(error)),
    }
}

/// Windows and Linux: the credential store through `keyring` (Credential Manager, Secret Service), as the first app
/// read it.
#[cfg(any(target_os = "windows", target_os = "linux"))]
fn os_key() -> Result<String, KeyError> {
    if crate::platform::keychain_disabled() {
        return Err(KeyError::Unavailable(
            "the OS keychain is switched off".to_owned(),
        ));
    }
    let entry = keyring::Entry::new(KEY_SERVICE, KEY_ACCOUNT)
        .map_err(|error| KeyError::Unavailable(error.to_string()))?;
    entry.get_password().map_err(|error| match error {
        keyring::Error::NoEntry => {
            KeyError::Definitive("the keychain holds no key for it".to_owned())
        }
        other => KeyError::Unavailable(other.to_string()),
    })
}

#[cfg(not(any(target_os = "macos", target_os = "windows", target_os = "linux")))]
fn os_key() -> Result<String, KeyError> {
    Err(KeyError::Definitive(
        "the first app did not run on this system".to_owned(),
    ))
}

fn parse_key(text: &str) -> Result<[u8; 32], ImportError> {
    let wrong = || ImportError::Key("the stored key is not 64 hex characters".to_owned());
    let bytes = hex::decode(text.trim()).map_err(|_| wrong())?;
    <[u8; 32]>::try_from(bytes.as_slice()).map_err(|_| wrong())
}

/// The plain SQLite bytes of a SQLCipher 4 database encrypted with the raw `key`, with the transactions `wal`
/// committed applied as SQLite's own recovery applies them. Every page's HMAC is checked: a wrong key or a damaged page
/// is an error, never a half-read file. The result is in rollback-journal mode, so it opens without a WAL of its own;
/// its pages keep SQLCipher's 80 reserved bytes, zeroed, which plain SQLite reads as unused.
pub fn decrypt(db: &[u8], wal: Option<&[u8]>, key: &[u8; 32]) -> Result<Vec<u8>, ImportError> {
    if db.is_empty() || !db.len().is_multiple_of(PAGE_SIZE) {
        return Err(ImportError::Decrypt(format!(
            "{} bytes is not a whole number of {PAGE_SIZE}-byte pages",
            db.len()
        )));
    }
    let codec = Codec::new(key, &db[..SALT_SIZE]);
    let mut plain = vec![0u8; db.len()];
    let (pages, _) = db.as_chunks::<PAGE_SIZE>();
    let (outs, _) = plain.as_chunks_mut::<PAGE_SIZE>();
    for (index, (page, out)) in pages.iter().zip(outs.iter_mut()).enumerate() {
        codec.decrypt_page(page, page_number(index)?, out)?;
    }
    if let Some(wal) = wal
        && let Some((frames, size)) = committed_frames(wal)
    {
        let highest = frames.iter().map(|(number, _)| *number).max().unwrap_or(0);
        let main_pages = db.len() / PAGE_SIZE;
        let size = usize::try_from(size).unwrap_or(usize::MAX);
        if size > main_pages.max(usize::try_from(highest).unwrap_or(usize::MAX)) {
            return Err(ImportError::Decrypt(
                "the WAL's commit names more pages than the files hold".to_owned(),
            ));
        }
        for (number, page) in frames {
            let index = usize::try_from(number).unwrap_or(usize::MAX) - 1;
            let end = (index + 1) * PAGE_SIZE;
            if plain.len() < end {
                plain.resize(end, 0);
            }
            codec.decrypt_page(page, number, &mut plain[index * PAGE_SIZE..end])?;
        }
        plain.resize(size * PAGE_SIZE, 0);
    }
    // Bytes 18 and 19 of the header, the file format's write and read versions: 2 is WAL, 1 the rollback journal.
    plain[18] = 1;
    plain[19] = 1;
    Ok(plain)
}

fn page_number(index: usize) -> Result<u32, ImportError> {
    u32::try_from(index + 1)
        .map_err(|_| ImportError::Decrypt("the database has too many pages".to_owned()))
}

/// SQLCipher 4's page codec for one database: AES-256-CBC with the raw key, and HMAC-SHA512 over each page's
/// ciphertext, IV and little-endian page number.
struct Codec {
    cipher: Aes256,
    hmac_key: Zeroizing<[u8; 32]>,
}

impl Codec {
    fn new(key: &[u8; 32], salt: &[u8]) -> Self {
        use aes::cipher::KeyInit;
        let mut hmac_salt = [0u8; SALT_SIZE];
        for (masked, byte) in hmac_salt.iter_mut().zip(salt) {
            *masked = byte ^ HMAC_SALT_MASK;
        }
        let mut hmac_key = Zeroizing::new([0u8; 32]);
        pbkdf2::pbkdf2_hmac::<Sha512>(key, &hmac_salt, HMAC_KDF_ROUNDS, hmac_key.as_mut());
        Self {
            cipher: Aes256::new_from_slice(key).expect("AES-256 takes a 32-byte key"),
            hmac_key,
        }
    }

    /// Decrypt page `number` (one-based) into `out`, both [`PAGE_SIZE`] bytes. Page 1's first 16 bytes are the salt
    /// in the file and the SQLite header in the plain copy.
    fn decrypt_page(&self, page: &[u8], number: u32, out: &mut [u8]) -> Result<(), ImportError> {
        use aes::cipher::BlockDecrypt;
        let start = if number == 1 { SALT_SIZE } else { 0 };
        let data_end = PAGE_SIZE - RESERVE;
        let iv_end = data_end + IV_SIZE;
        let mut mac = <Hmac<Sha512> as Mac>::new_from_slice(&self.hmac_key[..])
            .expect("HMAC takes any key length");
        mac.update(&page[start..iv_end]);
        mac.update(&number.to_le_bytes());
        if mac.verify_slice(&page[iv_end..iv_end + HMAC_SIZE]).is_err() {
            if page.iter().all(|byte| *byte == 0) {
                // SQLCipher's own rule: an all-zero page was never written, and reads as zeros.
                out.fill(0);
                return Ok(());
            }
            return Err(ImportError::Decrypt(format!(
                "page {number} does not match its HMAC (a wrong key, or a damaged file)"
            )));
        }
        let mut previous = [0u8; IV_SIZE];
        previous.copy_from_slice(&page[data_end..iv_end]);
        let (chunks, _) = page[start..data_end].as_chunks::<16>();
        let (plains, _) = out[start..data_end].as_chunks_mut::<16>();
        for (chunk, plain) in chunks.iter().zip(plains.iter_mut()) {
            let mut block = aes::cipher::generic_array::GenericArray::clone_from_slice(&chunk[..]);
            self.cipher.decrypt_block(&mut block);
            for ((plain, decrypted), chained) in
                plain.iter_mut().zip(block.iter()).zip(previous.iter())
            {
                *plain = decrypted ^ chained;
            }
            previous.copy_from_slice(chunk);
        }
        if number == 1 {
            out[..SALT_SIZE].copy_from_slice(SQLITE_HEADER);
        }
        out[data_end..].fill(0);
        Ok(())
    }
}

/// WAL frames in log order: each one's page number and (still encrypted) page.
type Frames<'a> = Vec<(u32, &'a [u8])>;

/// The frames up to the WAL's last commit, in order, with the database size in pages that commit recorded; `None`
/// when nothing is committed. SQLite's recovery rules: a frame counts only while its salts match the header's and the
/// running checksum holds, and frames after the last commit frame were never committed.
fn committed_frames(wal: &[u8]) -> Option<(Frames<'_>, u32)> {
    if wal.len() < WAL_HEADER_SIZE {
        return None;
    }
    let word = |at: usize| {
        let mut bytes = [0u8; 4];
        bytes.copy_from_slice(&wal[at..at + 4]);
        u32::from_be_bytes(bytes)
    };
    let magic = word(0);
    if magic & !1 != 0x377F_0682 || word(8) as usize != PAGE_SIZE {
        return None;
    }
    let big_endian = magic & 1 == 1;
    let salts = (word(16), word(20));
    let mut sums = wal_checksum(big_endian, &wal[..24], (0, 0));
    if sums != (word(24), word(28)) {
        return None;
    }
    let mut frames = Vec::new();
    let mut committed = None;
    let mut at = WAL_HEADER_SIZE;
    while at + WAL_FRAME_HEADER_SIZE + PAGE_SIZE <= wal.len() {
        let number = word(at);
        let size = word(at + 4);
        if number == 0 || (word(at + 8), word(at + 12)) != salts {
            break;
        }
        let page = &wal[at + WAL_FRAME_HEADER_SIZE..at + WAL_FRAME_HEADER_SIZE + PAGE_SIZE];
        sums = wal_checksum(big_endian, &wal[at..at + 8], sums);
        sums = wal_checksum(big_endian, page, sums);
        if sums != (word(at + 16), word(at + 20)) {
            break;
        }
        frames.push((number, page));
        if size != 0 {
            committed = Some((frames.len(), size));
        }
        at += WAL_FRAME_HEADER_SIZE + PAGE_SIZE;
    }
    let (count, size) = committed?;
    frames.truncate(count);
    Some((frames, size))
}

/// SQLite's WAL checksum over `data` (a multiple of 8 bytes), continuing from `sums`.
fn wal_checksum(big_endian: bool, data: &[u8], sums: (u32, u32)) -> (u32, u32) {
    let (mut first, mut second) = sums;
    for pair in data.as_chunks::<8>().0 {
        let read = |bytes: &[u8]| {
            let mut word = [0u8; 4];
            word.copy_from_slice(bytes);
            if big_endian {
                u32::from_be_bytes(word)
            } else {
                u32::from_le_bytes(word)
            }
        };
        first = first.wrapping_add(read(&pair[..4])).wrapping_add(second);
        second = second.wrapping_add(read(&pair[4..])).wrapping_add(first);
    }
    (first, second)
}

/// The earlier database's WAL, when there is one: read, never opened through SQLite (that would write its `-shm`).
fn read_wal(source: &Path) -> Result<Option<Vec<u8>>, ImportError> {
    let mut name = source.as_os_str().to_owned();
    name.push("-wal");
    let wal = PathBuf::from(name);
    match fs::symlink_metadata(&wal) {
        Ok(meta) if meta.is_file() => Ok(Some(fs::read(&wal)?)),
        Ok(_) => Ok(None),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error.into()),
    }
}

/// What [`publish`] did. The check's failure is reported apart from IO errors: it says something about
/// the content (recorded against its fingerprint, not retried), where an IO error is transient.
enum Published {
    Staged,
    /// A legacy file appeared meanwhile, and it was left as it is.
    LegacyPresent,
    CheckFailed(String),
}

/// Write `plain` beside the legacy path, check it, then link it into place. The partial copy is created
/// owner-only on unix (0o600, as 0.1.0's key file and the account copies are), and the legacy path keeps
/// the link's or the rename's mode.
fn publish(layout: &Layout, plain: &[u8]) -> Result<Published, ImportError> {
    let device_dir = layout.device_dir();
    fs::create_dir_all(device_dir)?;
    let partial = device_dir.join(PARTIAL_FILE);
    if exists(&partial)? {
        fs::remove_file(&partial)?;
    }
    {
        let mut options = fs::OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        let mut file = options.open(&partial)?;
        file.write_all(plain)?;
        file.sync_all()?;
    }
    if let Err(error) = check(&partial) {
        let _ = fs::remove_file(&partial);
        return Ok(Published::CheckFailed(error.to_string()));
    }
    let legacy = layout.legacy_database();
    // A hard link never replaces a file that is there; where links are not supported, the rename runs only after the
    // path was seen free.
    if fs::hard_link(&partial, &legacy).is_ok() {
        fs::remove_file(&partial)?;
        return Ok(Published::Staged);
    }
    if exists(&legacy)? {
        fs::remove_file(&partial)?;
        return Ok(Published::LegacyPresent);
    }
    fs::rename(&partial, &legacy)?;
    Ok(Published::Staged)
}

/// The staged copy opens read-only (no side files), passes `integrity_check` and has tables.
fn check(path: &Path) -> Result<(), ImportError> {
    let failed = |error: rusqlite::Error| ImportError::Check(error.to_string());
    let conn =
        rusqlite::Connection::open_with_flags(path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)
            .map_err(failed)?;
    let result: String = conn
        .query_row("PRAGMA integrity_check", [], |row| row.get(0))
        .map_err(failed)?;
    if result != "ok" {
        return Err(ImportError::Check(result));
    }
    let tables: i64 = conn
        .query_row(
            "SELECT count(*) FROM sqlite_master WHERE type = 'table'",
            [],
            |row| row.get(0),
        )
        .map_err(failed)?;
    if tables == 0 {
        return Err(ImportError::Check("the database has no tables".to_owned()));
    }
    Ok(())
}

fn read_marker(layout: &Layout) -> Option<Marker> {
    let text = fs::read_to_string(layout.device_dir().join(MARKER_FILE)).ok()?;
    serde_json::from_str(&text).ok()
}

fn write_marker(layout: &Layout, marker: &Marker) -> Result<(), ImportError> {
    fs::create_dir_all(layout.device_dir())?;
    let path = layout.device_dir().join(MARKER_FILE);
    let partial = layout.device_dir().join(format!("{MARKER_FILE}.partial"));
    let text = serde_json::to_string_pretty(marker).map_err(std::io::Error::other)?;
    {
        let mut file = fs::File::create(&partial)?;
        file.write_all(text.as_bytes())?;
        file.sync_all()?;
    }
    fs::rename(&partial, &path)?;
    Ok(())
}

fn modified_text(meta: &fs::Metadata) -> String {
    meta.modified()
        .ok()
        .and_then(|time| time.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|since| format!("{}.{:09}", since.as_secs(), since.subsec_nanos()))
        .unwrap_or_default()
}

fn exists(path: &Path) -> std::io::Result<bool> {
    match fs::symlink_metadata(path) {
        Ok(_) => Ok(true),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(error) => Err(error),
    }
}

fn same_folder(one: &Path, other: &Path) -> bool {
    one == other
        || matches!(
            (fs::canonicalize(one), fs::canonicalize(other)),
            (Ok(one), Ok(other)) if one == other
        )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Made by SQLCipher 4 (the `sqlcipher` shell) as 0.1.x made its database: a raw key, WAL mode. A `taxpayers`
    /// table and an index; 40 rows were checkpointed into the database, and one more transaction (rows 41 to 45, and
    /// row 1 renamed) is only in the WAL, copied while the connection was still open.
    const FIXTURE_DB: &[u8] = include_bytes!("../tests/fixtures/sqlcipher-4/bir_data.sqlcipher");
    const FIXTURE_WAL: &[u8] =
        include_bytes!("../tests/fixtures/sqlcipher-4/bir_data.sqlcipher-wal");
    const FIXTURE_KEY: &str = "ff4b7d2cfbe1bd88a3ba02c2a94eb366565cd1733eed499c4becc98bd967c964";

    fn key() -> [u8; 32] {
        parse_key(FIXTURE_KEY).unwrap()
    }

    fn fixture_key(_: &Path) -> Result<String, KeyError> {
        Ok(FIXTURE_KEY.to_owned())
    }

    /// The row count and row 1's name of a plain database, after its integrity check.
    fn rows(plain: &[u8]) -> (i64, String) {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("plain.db");
        fs::write(&path, plain).unwrap();
        let conn = rusqlite::Connection::open(&path).unwrap();
        let check: String = conn
            .query_row("PRAGMA integrity_check", [], |row| row.get(0))
            .unwrap();
        assert_eq!(check, "ok");
        let count = conn
            .query_row("SELECT count(*) FROM taxpayers", [], |row| row.get(0))
            .unwrap();
        let first = conn
            .query_row("SELECT name FROM taxpayers WHERE id = 1", [], |row| {
                row.get(0)
            })
            .unwrap();
        (count, first)
    }

    #[test]
    fn decrypts_the_database_with_what_its_wal_committed() {
        let plain = decrypt(FIXTURE_DB, Some(FIXTURE_WAL), &key()).unwrap();
        assert!(plain.starts_with(SQLITE_HEADER));
        assert_eq!((plain[18], plain[19]), (1, 1), "rollback-journal mode");
        assert_eq!(rows(&plain), (45, "Renamed in the WAL".to_owned()));
    }

    #[test]
    fn without_its_wal_only_the_checkpointed_rows() {
        let plain = decrypt(FIXTURE_DB, None, &key()).unwrap();
        assert_eq!(rows(&plain), (40, "Taxpayer 1".to_owned()));
        // An empty WAL file (a clean close) is no WAL.
        let plain = decrypt(FIXTURE_DB, Some(&[][..]), &key()).unwrap();
        assert_eq!(rows(&plain), (40, "Taxpayer 1".to_owned()));
    }

    #[test]
    fn a_torn_commit_frame_leaves_its_transaction_out() {
        let torn = &FIXTURE_WAL[..FIXTURE_WAL.len() - 100];
        let plain = decrypt(FIXTURE_DB, Some(torn), &key()).unwrap();
        assert_eq!(rows(&plain), (40, "Taxpayer 1".to_owned()));
        // A frame whose checksum fails ends the log there, as in SQLite's recovery.
        let mut damaged = FIXTURE_WAL.to_vec();
        damaged[WAL_HEADER_SIZE + WAL_FRAME_HEADER_SIZE + 10] ^= 0xff;
        let plain = decrypt(FIXTURE_DB, Some(damaged.as_slice()), &key()).unwrap();
        assert_eq!(rows(&plain), (40, "Taxpayer 1".to_owned()));
    }

    #[test]
    fn a_wrong_key_or_a_damaged_page_is_refused() {
        assert!(matches!(
            decrypt(FIXTURE_DB, Some(FIXTURE_WAL), &[7u8; 32]),
            Err(ImportError::Decrypt(_))
        ));
        let mut damaged = FIXTURE_DB.to_vec();
        damaged[2 * PAGE_SIZE + 100] ^= 0x01;
        assert!(matches!(
            decrypt(&damaged, None, &key()),
            Err(ImportError::Decrypt(_))
        ));
        assert!(matches!(
            decrypt(&FIXTURE_DB[..100], None, &key()),
            Err(ImportError::Decrypt(_))
        ));
    }

    struct Scratch {
        _root: tempfile::TempDir,
        old: PathBuf,
        layout: Layout,
    }

    /// The first app's folder with the fixture (and its WAL), and an empty device folder that does not exist yet.
    fn scratch() -> Scratch {
        let root = tempfile::tempdir().unwrap();
        let old = root.path().join("first-app");
        fs::create_dir_all(&old).unwrap();
        fs::write(old.join(ROOM_DB_FILE), FIXTURE_DB).unwrap();
        fs::write(old.join("bir_data.db-wal"), FIXTURE_WAL).unwrap();
        let layout = Layout::at(root.path().join("device"));
        Scratch {
            _root: root,
            old,
            layout,
        }
    }

    fn folder_names(dir: &Path) -> Vec<String> {
        let mut names: Vec<String> = fs::read_dir(dir)
            .unwrap()
            .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        names
    }

    #[test]
    fn stages_the_earlier_database_into_the_legacy_path_and_leaves_it_as_it_was() {
        let scratch = scratch();
        let staged = stage(&scratch.old, &scratch.layout, fixture_key).unwrap();
        assert_eq!(
            staged,
            Staged::Staged {
                source: scratch.old.join(ROOM_DB_FILE)
            }
        );
        let plain = fs::read(scratch.layout.legacy_database()).unwrap();
        assert_eq!(rows(&plain), (45, "Renamed in the WAL".to_owned()));
        assert_eq!(
            fs::read(scratch.old.join(ROOM_DB_FILE)).unwrap(),
            FIXTURE_DB
        );
        assert_eq!(
            fs::read(scratch.old.join("bir_data.db-wal")).unwrap(),
            FIXTURE_WAL
        );
        assert_eq!(
            folder_names(&scratch.old),
            ["bir_data.db", "bir_data.db-wal"],
            "nothing written beside the earlier database"
        );
        assert_eq!(
            folder_names(scratch.layout.device_dir()),
            ["bir_data.db", MARKER_FILE],
            "no partial copy left"
        );
    }

    #[test]
    fn a_staged_database_is_not_staged_again_once_the_claim_moved_it() {
        let scratch = scratch();
        stage(&scratch.old, &scratch.layout, fixture_key).unwrap();
        // The claim renames the legacy file aside after its move.
        let aside = scratch.layout.device_dir().join("bir_data.db.claimed");
        fs::rename(scratch.layout.legacy_database(), &aside).unwrap();
        let never = |_: &Path| -> Result<String, KeyError> { panic!("the key is not asked for") };
        assert_eq!(
            stage(&scratch.old, &scratch.layout, never).unwrap(),
            Staged::AlreadyStaged
        );
        // Rewritten with the same bytes (a new modification time): still the same database.
        fs::write(scratch.old.join(ROOM_DB_FILE), FIXTURE_DB).unwrap();
        assert_eq!(
            stage(&scratch.old, &scratch.layout, never).unwrap(),
            Staged::AlreadyStaged
        );
        assert!(!scratch.layout.legacy_database().exists());
    }

    /// An unchanged database costs no reading and no marker write: the marker's lengths and
    /// modification times answer before a byte is read. The source files are made unreadable, so
    /// any read fails the staging outright, and the marker's own modification time proves it was
    /// not rewritten.
    #[test]
    fn an_unchanged_database_is_not_read_again_and_the_marker_not_rewritten() {
        let scratch = scratch();
        stage(&scratch.old, &scratch.layout, fixture_key).unwrap();
        let aside = scratch.layout.device_dir().join("bir_data.db.claimed");
        fs::rename(scratch.layout.legacy_database(), &aside).unwrap();
        let marker = scratch.layout.device_dir().join(MARKER_FILE);
        let marker_stamped = fs::metadata(&marker).unwrap().modified().unwrap();
        let mut unreadable = fs::metadata(scratch.old.join(ROOM_DB_FILE))
            .unwrap()
            .permissions();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            unreadable.set_mode(0o000);
        }
        fs::set_permissions(scratch.old.join(ROOM_DB_FILE), unreadable.clone()).unwrap();
        fs::set_permissions(scratch.old.join("bir_data.db-wal"), unreadable).unwrap();
        let never = |_: &Path| -> Result<String, KeyError> { panic!("the key is not asked for") };
        assert_eq!(
            stage(&scratch.old, &scratch.layout, never).unwrap(),
            Staged::AlreadyStaged,
            "the unchanged answer comes from the stat, with the database itself unreadable"
        );
        assert_eq!(
            fs::metadata(&marker).unwrap().modified().unwrap(),
            marker_stamped,
            "an unchanged marker is not rewritten"
        );
    }

    #[test]
    fn a_legacy_file_already_there_is_left_alone() {
        let scratch = scratch();
        fs::create_dir_all(scratch.layout.device_dir()).unwrap();
        fs::write(
            scratch.layout.legacy_database(),
            b"the newer app's legacy file",
        )
        .unwrap();
        assert_eq!(
            stage(&scratch.old, &scratch.layout, fixture_key).unwrap(),
            Staged::LegacyPresent
        );
        assert_eq!(
            fs::read(scratch.layout.legacy_database()).unwrap(),
            b"the newer app's legacy file"
        );
        assert!(!scratch.layout.device_dir().join(MARKER_FILE).exists());
    }

    #[test]
    fn nothing_to_stage_without_an_earlier_database_or_in_the_same_folder() {
        let scratch = scratch();
        let empty = scratch.old.join("empty");
        fs::create_dir_all(&empty).unwrap();
        assert_eq!(
            stage(&empty, &scratch.layout, fixture_key).unwrap(),
            Staged::Nothing
        );
        assert!(
            !scratch.layout.device_dir().exists(),
            "the device folder is not made"
        );
        // The SQLCipher build keeps its data in that folder: it is never staged into itself.
        assert_eq!(
            stage(&scratch.old, &Layout::at(&scratch.old), fixture_key).unwrap(),
            Staged::Nothing
        );
        assert_eq!(
            fs::read(scratch.old.join(ROOM_DB_FILE)).unwrap(),
            FIXTURE_DB
        );
    }

    #[test]
    fn a_key_that_cannot_be_read_or_is_wrong_stages_nothing() {
        // Each definitive failure is its own database: a recorded refusal is never retried for
        // unchanged content, so one scratch answers one failure.
        for key_answer in [
            Err(KeyError::Definitive(
                "the keychain holds no key for it".to_owned(),
            )),
            Ok("0".repeat(64)),
            Ok("not hex".to_owned()),
        ] {
            let scratch = scratch();
            assert!(matches!(
                stage(&scratch.old, &scratch.layout, |_| key_answer.clone()),
                Err(ImportError::Key(_)) | Err(ImportError::Decrypt(_))
            ));
            assert!(!scratch.layout.legacy_database().exists());
            assert!(!scratch.layout.device_dir().join(PARTIAL_FILE).exists());
            // The definitive failure is recorded against the content's fingerprint: while the database
            // is unchanged the key is never asked again, so a refusal cannot prompt on every open.
            assert!(scratch.layout.device_dir().join(MARKER_FILE).exists());
            let never =
                |_: &Path| -> Result<String, KeyError> { panic!("the key is not asked for") };
            assert_eq!(
                stage(&scratch.old, &scratch.layout, never).unwrap(),
                Staged::KeyRefused
            );
        }
        // The database changed: the key is asked again, and the right key stages it.
        let scratch = scratch();
        assert!(matches!(
            stage(&scratch.old, &scratch.layout, |_| Err(
                KeyError::Definitive("the keychain holds no key for it".to_owned())
            )),
            Err(ImportError::Key(_))
        ));
        // Unchanged content: still refused, even with the right key offered — the key is not asked at all.
        assert_eq!(
            stage(&scratch.old, &scratch.layout, fixture_key).unwrap(),
            Staged::KeyRefused
        );
        let mut more = FIXTURE_DB.to_vec();
        more.extend_from_slice(&[0u8; PAGE_SIZE]);
        fs::write(scratch.old.join(ROOM_DB_FILE), &more).unwrap();
        fs::remove_file(scratch.old.join("bir_data.db-wal")).unwrap();
        // The added page is all zeros, which decrypts as never-written; the WAL held the rename, so
        // without it the rows are the checkpointed ones.
        assert!(matches!(
            stage(&scratch.old, &scratch.layout, fixture_key),
            Ok(Staged::Staged { .. })
        ));
        assert_eq!(
            rows(&fs::read(scratch.layout.legacy_database()).unwrap()),
            (40, "Taxpayer 1".to_owned())
        );
    }

    /// Finding 3's pinning test: a store that cannot be asked — a timeout, a locked keychain, a
    /// tool that would not run — is recorded NOWHERE. The next open asks again, and the right key
    /// stages the same unchanged database then. Only definitive answers are remembered.
    #[test]
    fn an_unavailable_keychain_is_not_recorded_and_the_next_open_asks_again() {
        let scratch = scratch();
        assert!(matches!(
            stage(&scratch.old, &scratch.layout, |_| Err(
                KeyError::Unavailable("the OS keychain did not answer within 5 seconds".to_owned())
            )),
            Err(ImportError::Key(_))
        ));
        assert!(!scratch.layout.legacy_database().exists());
        assert!(
            !scratch.layout.device_dir().join(MARKER_FILE).exists(),
            "an unavailable store is never recorded as a refusal"
        );
        // The next open asks the key again for the same unchanged database and stages it.
        assert!(matches!(
            stage(&scratch.old, &scratch.layout, fixture_key),
            Ok(Staged::Staged { .. })
        ));
        assert_eq!(
            rows(&fs::read(scratch.layout.legacy_database()).unwrap()),
            (45, "Renamed in the WAL".to_owned())
        );
    }

    #[test]
    fn a_change_only_in_the_wal_is_staged_again() {
        let scratch = scratch();
        // First staged without the WAL: the checkpointed rows only.
        let wal = fs::read(scratch.old.join("bir_data.db-wal")).unwrap();
        fs::remove_file(scratch.old.join("bir_data.db-wal")).unwrap();
        assert!(matches!(
            stage(&scratch.old, &scratch.layout, fixture_key),
            Ok(Staged::Staged { .. })
        ));
        assert_eq!(
            rows(&fs::read(scratch.layout.legacy_database()).unwrap()),
            (40, "Taxpayer 1".to_owned())
        );
        // The claim renames the staged copy aside; then the WAL appears with the main file unchanged.
        // The fingerprint covers the WAL, so the new content is staged again.
        let aside = scratch.layout.device_dir().join("bir_data.db.claimed");
        fs::rename(scratch.layout.legacy_database(), &aside).unwrap();
        fs::write(scratch.old.join("bir_data.db-wal"), &wal).unwrap();
        assert!(matches!(
            stage(&scratch.old, &scratch.layout, fixture_key),
            Ok(Staged::Staged { .. })
        ));
        assert_eq!(
            rows(&fs::read(scratch.layout.legacy_database()).unwrap()),
            (45, "Renamed in the WAL".to_owned())
        );
    }

    /// The claim path on a copy staged from the fixture. The decrypted copy keeps SQLCipher's 80 zeroed
    /// reserved bytes on every page, and the claim's probe, safety zip, move and room open had never run on
    /// such a file. The fixture's own schema is not the app's (its `taxpayers` table predates the app's
    /// columns), so after staging — the part the fixture is for — the copy is given what a real 0.1.x
    /// database honestly has: the app's schema and one taxpayer, written by the app's own open. Everything
    /// the claim then does runs on the reserve-bytes file itself.
    #[test]
    fn the_claim_moves_a_staged_copy_with_its_reserved_pages() {
        use crate::legacy_claim::{Claimant, LegacyClaim, Outcome, Start};
        let scratch = scratch();
        stage(&scratch.old, &scratch.layout, fixture_key).unwrap();
        let legacy = scratch.layout.legacy_database();
        // The fixture's own table is not the app's schema: a real 0.1.x database never had it. The copy
        // stays the same reserve-bytes file; only the foreign table leaves it.
        {
            let conn = rusqlite::Connection::open(&legacy).unwrap();
            conn.execute_batch("DROP TABLE taxpayers").unwrap();
        }
        // The app's own open writes the schema and one taxpayer into the same file, exactly as a
        // database of the app's own lineage carries them.
        {
            let db = crate::db::Database::open(&legacy).unwrap();
            crate::legacy_claim::fixtures::taxpayer(&db, "100000001", "The First Taxpayer");
            db.close().unwrap();
        }
        let claim = LegacyClaim::at(scratch.layout.clone()).unwrap();
        let who = Claimant {
            server_url: "https://api.buwiz.com".to_owned(),
            user_id: "user-a".to_owned(),
            email: Some("user-a@example.test".to_owned()),
            practice: false,
        };
        let outcome = match claim.start(&who) {
            Start::Ready(ready) => ready.claim(&claim),
            other => panic!("the staged copy was not a ready claim: {other:?}"),
        };
        let room = match outcome {
            Outcome::Done { room, .. } => room,
            other => panic!("the claim did not finish the move: {other:?}"),
        };
        // The file is in the room with its taxpayer; the original is renamed aside; the safety zip is kept.
        let room_file = scratch.layout.room_database(&room);
        assert!(room_file.is_file(), "no room file at {room_file:?}");
        assert!(!legacy.exists(), "the original was not renamed aside");
        let zips: Vec<_> = fs::read_dir(scratch.layout.room_dir(&room))
            .map(|entries| {
                entries
                    .flatten()
                    .filter(|entry| entry.file_name().to_string_lossy().ends_with(".zip"))
                    .collect()
            })
            .unwrap_or_default();
        assert!(!zips.is_empty(), "no safety copy was written");
        let room_db = crate::db::Database::open(&room_file).unwrap();
        let names: Vec<String> = room_db
            .list_taxpayers()
            .unwrap()
            .iter()
            .map(|taxpayer| taxpayer.taxpayer.name.clone())
            .collect();
        assert!(
            names.iter().any(|name| name == "The First Taxpayer"),
            "the room does not carry the moved taxpayer: {names:?}"
        );
        room_db.close().unwrap();
    }

    #[test]
    fn the_snapshot_reads_a_stable_database_and_its_wal() {
        let scratch = scratch();
        let source = scratch.old.join(ROOM_DB_FILE);
        let (meta, bytes, wal, wal_len, wal_modified) = read_snapshot(&source).unwrap().unwrap();
        assert!(wal_len > 0 && !wal_modified.is_empty());
        assert_eq!(meta.len() as usize, FIXTURE_DB.len());
        assert_eq!(bytes, FIXTURE_DB);
        assert_eq!(wal.as_deref(), Some(&FIXTURE_WAL[..]));
    }

    #[test]
    fn the_key_file_beside_the_database_is_read_first() {
        let scratch = scratch();
        fs::write(scratch.old.join(KEY_FILE), FIXTURE_KEY).unwrap();
        assert_eq!(read_key(&scratch.old).unwrap(), FIXTURE_KEY);
        assert_eq!(
            stage(&scratch.old, &scratch.layout, read_key).unwrap(),
            Staged::Staged {
                source: scratch.old.join(ROOM_DB_FILE)
            }
        );
    }

    #[test]
    fn a_test_build_never_stages_this_install() {
        assert_eq!(stage_here().unwrap(), Staged::Nothing);
    }

    #[cfg(any(target_os = "macos", target_os = "linux"))]
    #[test]
    fn the_first_apps_folder_on_this_system() {
        let home = tempfile::tempdir().unwrap();
        crate::test_env::with_var("HOME", Some(home.path()), || {
            let expected = if cfg!(target_os = "macos") {
                home.path()
                    .join("Library")
                    .join("Group Containers")
                    .join("group.dev.goldcoders.bir")
            } else {
                home.path().join(".taxman-ebir")
            };
            assert_eq!(crate::platform::sqlcipher_app_dir(), Some(expected));
        });
    }

    #[cfg(target_os = "windows")]
    #[test]
    fn the_first_apps_folder_on_this_system() {
        let local = tempfile::tempdir().unwrap();
        crate::test_env::with_var("LOCALAPPDATA", Some(local.path()), || {
            assert_eq!(
                crate::platform::sqlcipher_app_dir(),
                Some(local.path().join("Taxman").join("eBIRForms"))
            );
        });
    }
}
