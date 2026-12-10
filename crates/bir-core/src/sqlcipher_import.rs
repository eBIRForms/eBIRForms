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

use aes::Aes256;
use pbkdf2::hmac::{Hmac, Mac};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256, Sha512};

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

/// What [`stage`] did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Staged {
    /// No earlier encrypted database there, or this build keeps its own data in that same folder.
    Nothing,
    /// A legacy file is already in the device folder: the claim takes that one first, and this database waits.
    LegacyPresent,
    /// This database, unchanged, was staged before.
    AlreadyStaged,
    /// Decrypted into the device folder's legacy path.
    Staged { source: PathBuf },
}

/// What was staged last: the earlier database's path, size, modification time and content hash.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct Marker {
    source: String,
    len: u64,
    modified: String,
    sha256: String,
}

/// [`stage`] for this install: the first app's folder on this system, the device folder of [`Layout::here`], and the
/// key from where the first app kept it ([`read_key`]). Never in a test build (the tests call [`stage`] with folders
/// of their own), in single-room mode, with the device-folder seam, or while the debug dev database is chosen: none of
/// those is an install's own device folder.
pub fn stage_here() -> Result<Staged, ImportError> {
    if cfg!(any(test, feature = "test-support"))
        || crate::db::single_room_database().is_some()
        || crate::platform::device_dir_override().is_some()
        || crate::dev_mode::dev_database_path().is_some()
    {
        return Ok(Staged::Nothing);
    }
    let Some(source_dir) = crate::platform::sqlcipher_app_dir() else {
        return Ok(Staged::Nothing);
    };
    stage(&source_dir, &Layout::here(), read_key)
}

/// Decrypt `<source_dir>/bir_data.db` (and what its WAL committed) into `layout`'s legacy path, when that path is free
/// and this database was not staged before. `read_key` is asked only when there is something to decrypt. The copy is
/// written beside the legacy path, checked with `PRAGMA integrity_check`, and only then linked into place without
/// replacing anything; a failure leaves the device folder as it was.
pub fn stage(
    source_dir: &Path,
    layout: &Layout,
    read_key: impl FnOnce(&Path) -> Result<String, String>,
) -> Result<Staged, ImportError> {
    if same_folder(source_dir, layout.device_dir()) {
        return Ok(Staged::Nothing);
    }
    let source = source_dir.join(ROOM_DB_FILE);
    let meta = match fs::symlink_metadata(&source) {
        Ok(meta) if meta.is_file() => meta,
        Ok(_) => return Ok(Staged::Nothing),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Staged::Nothing),
        Err(error) => return Err(error.into()),
    };
    if exists(&layout.legacy_database())? {
        return Ok(Staged::LegacyPresent);
    }
    let source_text = source.to_string_lossy().into_owned();
    let modified = modified_text(&meta);
    let marker = read_marker(layout);
    if marker.as_ref().is_some_and(|marker| {
        marker.source == source_text && marker.len == meta.len() && marker.modified == modified
    }) {
        return Ok(Staged::AlreadyStaged);
    }
    let bytes = fs::read(&source)?;
    if bytes.starts_with(SQLITE_HEADER) {
        // A plain file there was never the first app's: it encrypted every database it wrote.
        tracing::info!("the first app's folder holds a plain database; nothing to decrypt");
        return Ok(Staged::Nothing);
    }
    let staged = Marker {
        source: source_text,
        len: meta.len(),
        modified,
        sha256: hex::encode(Sha256::digest(&bytes)),
    };
    if marker
        .as_ref()
        .is_some_and(|marker| marker.source == staged.source && marker.sha256 == staged.sha256)
    {
        // Touched, not changed: the same database, staged before.
        write_marker(layout, &staged)?;
        return Ok(Staged::AlreadyStaged);
    }
    let wal = read_wal(&source)?;
    let key = parse_key(&read_key(source_dir).map_err(ImportError::Key)?)?;
    let plain = decrypt(&bytes, wal.as_deref(), &key)?;
    if !publish(layout, &plain)? {
        return Ok(Staged::LegacyPresent);
    }
    write_marker(layout, &staged)?;
    Ok(Staged::Staged { source })
}

/// The first app's key, as it read it: `bir_key.txt` beside the database first (it exists only because the OS store
/// could not be used), then the OS credential store. Every OS read returns first on
/// [`crate::platform::keychain_disabled`].
pub fn read_key(source_dir: &Path) -> Result<String, String> {
    if let Ok(text) = fs::read_to_string(source_dir.join(KEY_FILE))
        && text.trim().len() == 64
    {
        return Ok(text.trim().to_owned());
    }
    os_key()
}

/// macOS: the login keychain, through the Security framework and then the `security` tool, as the first app read it.
#[cfg(target_os = "macos")]
fn os_key() -> Result<String, String> {
    use crate::keychain::{Lookup, NativeKeychain, SecurityCli, read_with_fallback};
    match read_with_fallback(&NativeKeychain, &SecurityCli, KEY_SERVICE, KEY_ACCOUNT) {
        Lookup::Found(key) => Ok(key),
        Lookup::Missing => Err("the keychain holds no key for it".to_owned()),
        Lookup::Unreadable(error) | Lookup::Unavailable(error) => Err(error),
    }
}

/// Windows and Linux: the credential store through `keyring` (Credential Manager, Secret Service), as the first app
/// read it.
#[cfg(any(target_os = "windows", target_os = "linux"))]
fn os_key() -> Result<String, String> {
    if crate::platform::keychain_disabled() {
        return Err("the OS keychain is switched off".to_owned());
    }
    let entry = keyring::Entry::new(KEY_SERVICE, KEY_ACCOUNT).map_err(|error| error.to_string())?;
    entry.get_password().map_err(|error| error.to_string())
}

#[cfg(not(any(target_os = "macos", target_os = "windows", target_os = "linux")))]
fn os_key() -> Result<String, String> {
    Err("the first app did not run on this system".to_owned())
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
    hmac_key: [u8; 32],
}

impl Codec {
    fn new(key: &[u8; 32], salt: &[u8]) -> Self {
        use aes::cipher::KeyInit;
        let mut hmac_salt = [0u8; SALT_SIZE];
        for (masked, byte) in hmac_salt.iter_mut().zip(salt) {
            *masked = byte ^ HMAC_SALT_MASK;
        }
        let mut hmac_key = [0u8; 32];
        pbkdf2::pbkdf2_hmac::<Sha512>(key, &hmac_salt, HMAC_KDF_ROUNDS, &mut hmac_key);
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
        let mut mac = <Hmac<Sha512> as Mac>::new_from_slice(&self.hmac_key)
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

/// Write `plain` beside the legacy path, check it, then link it into place. `false`: a legacy file appeared
/// meanwhile, and it was left as it is.
fn publish(layout: &Layout, plain: &[u8]) -> Result<bool, ImportError> {
    let device_dir = layout.device_dir();
    fs::create_dir_all(device_dir)?;
    let partial = device_dir.join(PARTIAL_FILE);
    if exists(&partial)? {
        fs::remove_file(&partial)?;
    }
    {
        let mut file = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&partial)?;
        file.write_all(plain)?;
        file.sync_all()?;
    }
    if let Err(error) = check(&partial) {
        let _ = fs::remove_file(&partial);
        return Err(error);
    }
    let legacy = layout.legacy_database();
    // A hard link never replaces a file that is there; where links are not supported, the rename runs only after the
    // path was seen free.
    if fs::hard_link(&partial, &legacy).is_ok() {
        fs::remove_file(&partial)?;
        return Ok(true);
    }
    if exists(&legacy)? {
        fs::remove_file(&partial)?;
        return Ok(false);
    }
    fs::rename(&partial, &legacy)?;
    Ok(true)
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

    fn fixture_key(_: &Path) -> Result<String, String> {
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
        let never = |_: &Path| -> Result<String, String> { panic!("the key is not asked for") };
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
        let scratch = scratch();
        assert!(matches!(
            stage(&scratch.old, &scratch.layout, |_| Err("locked".to_owned())),
            Err(ImportError::Key(_))
        ));
        assert!(matches!(
            stage(&scratch.old, &scratch.layout, |_| Ok("0".repeat(64))),
            Err(ImportError::Decrypt(_))
        ));
        assert!(matches!(
            stage(&scratch.old, &scratch.layout, |_| Ok("not hex".to_owned())),
            Err(ImportError::Key(_))
        ));
        assert!(!scratch.layout.legacy_database().exists());
        assert!(!scratch.layout.device_dir().join(MARKER_FILE).exists());
        assert!(!scratch.layout.device_dir().join(PARTIAL_FILE).exists());
        // The key then found stages it.
        assert!(matches!(
            stage(&scratch.old, &scratch.layout, fixture_key),
            Ok(Staged::Staged { .. })
        ));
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
