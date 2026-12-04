//! The claim's file work: the raw safety zip (step 3), the move (step 4), the offer's "Add", the sweep.

use std::io::{Read, Write};
use std::path::{Path, PathBuf};

use rusqlite::{Connection, OpenFlags, types::ValueRef};
use sha2::{Digest, Sha256};

use super::{
    Added, ClaimRoom, CopyProof, Failure, OfferConsumptionMatch, OfferConsumptionState, Step,
    UnlockedBy,
};
use super::{
    Cut, Permanent, PermanentReason, SCRATCH_DIR, Transient, TransientCause, ZIP_PREFIX, cut,
};
use crate::rooms::{Layout, ROOM_DB_FILE, RoomId};
use crate::safe_fs::FileId;
use crate::safe_fs::Placed;

pub(super) fn with_suffix(path: &Path, suffix: &str) -> PathBuf {
    let mut raw = path.as_os_str().to_os_string();
    raw.push(suffix);
    PathBuf::from(raw)
}

/// Whether `path` names anything (a broken link included). Only a clear "not found" is `false`.
pub(super) fn exists(path: &Path) -> std::io::Result<bool> {
    match std::fs::symlink_metadata(path) {
        Ok(_) => Ok(true),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(error) => Err(error),
    }
}

pub(super) fn is_disk_full(error: &std::io::Error) -> bool {
    if error.kind() == std::io::ErrorKind::StorageFull {
        return true;
    }
    #[cfg(unix)]
    {
        error.raw_os_error() == Some(libc::ENOSPC)
    }
    #[cfg(windows)]
    {
        // ERROR_HANDLE_DISK_FULL, ERROR_DISK_FULL
        matches!(error.raw_os_error(), Some(39) | Some(112))
    }
    #[cfg(not(any(unix, windows)))]
    {
        false
    }
}

pub(super) fn sha256_file(path: &Path) -> std::io::Result<String> {
    let mut file = std::fs::File::open(path)?;
    let mut hash = Sha256::new();
    std::io::copy(&mut file, &mut HashWriter(&mut hash))?;
    Ok(hex::encode(hash.finalize()))
}

struct HashWriter<'a>(&'a mut Sha256);

impl Write for HashWriter<'_> {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.0.update(buf);
        Ok(buf.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

/// A reader that hashes what passes through it.
struct HashReader<R> {
    inner: R,
    hash: Sha256,
}

impl<R: Read> Read for HashReader<R> {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        let read = self.inner.read(buf)?;
        self.hash.update(&buf[..read]);
        Ok(read)
    }
}

#[cfg(test)]
thread_local! {
    /// A test's short Busy/Locked patience for the online backup. Production keeps the
    /// patient five-second budget below; the busy-exhaustion test must not wait it out.
    pub(crate) static BACKUP_BUSY_LIMIT_MS: std::cell::Cell<Option<u64>> =
        const { std::cell::Cell::new(None) };
    /// A test's short whole-copy deadline. Production's ten-minute ceiling is a liveness
    /// bound, not the expected copy time; the deadline test must not wait it out.
    pub(crate) static BACKUP_TIME_LIMIT_MS: std::cell::Cell<Option<u64>> =
        const { std::cell::Cell::new(None) };
}

fn backup_busy_limit() -> std::time::Duration {
    #[cfg(test)]
    if let Some(ms) = BACKUP_BUSY_LIMIT_MS.with(std::cell::Cell::get) {
        return std::time::Duration::from_millis(ms);
    }
    std::time::Duration::from_secs(5)
}

fn backup_time_limit() -> std::time::Duration {
    #[cfg(test)]
    if let Some(ms) = BACKUP_TIME_LIMIT_MS.with(std::cell::Cell::get) {
        return std::time::Duration::from_millis(ms);
    }
    std::time::Duration::from_secs(600)
}

fn transient(cause: TransientCause, copy_saved: bool, detail: impl Into<String>) -> Transient {
    Transient {
        cause,
        copy_saved,
        record_room: false,
        detail: detail.into(),
    }
}

fn io_transient(what: &str, error: &std::io::Error, copy_saved: bool) -> Transient {
    tracing::warn!(what, "legacy claim file operation failed: {error}");
    let cause = if is_disk_full(error) {
        TransientCause::DiskFull
    } else {
        TransientCause::Io
    };
    transient(
        cause,
        copy_saved,
        "the device cannot complete the file operation",
    )
}

fn sqlite_transient(what: &str, error: &rusqlite::Error, copy_saved: bool) -> Transient {
    tracing::warn!(what, "legacy claim database operation failed: {error}");
    let cause = match error {
        rusqlite::Error::SqliteFailure(failure, _) => match failure.code {
            rusqlite::ErrorCode::DiskFull => TransientCause::DiskFull,
            rusqlite::ErrorCode::DatabaseBusy | rusqlite::ErrorCode::DatabaseLocked => {
                TransientCause::WalReturned
            }
            _ => TransientCause::Io,
        },
        _ => TransientCause::Io,
    };
    transient(cause, copy_saved, "the room database cannot be used")
}

/// A `-wal` or `-shm` beside `database`.
pub(super) fn sidecars_present(database: &Path) -> std::io::Result<bool> {
    Ok(exists(&with_suffix(database, "-wal"))? || exists(&with_suffix(database, "-shm"))?)
}

/// A bare connection with no create and no migrations folds the `-wal` into the file and closes, so the main file
/// alone holds every commit. Answers the file's `user_version`. Something else holding the file is a `-wal` that came
/// back (transient, with its cause).
fn checkpoint_and_close(database: &Path, copy_saved: bool) -> Result<i32, Transient> {
    let conn = Connection::open_with_flags(
        database,
        OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )
    .map_err(|error| sqlite_transient("open", &error, copy_saved))?;
    conn.busy_timeout(std::time::Duration::from_secs(2))
        .map_err(|error| sqlite_transient("busy timeout", &error, copy_saved))?;
    let (busy, _, _): (i64, i64, i64) = conn
        .query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |row| {
            Ok((row.get(0)?, row.get(1)?, row.get(2)?))
        })
        .map_err(|error| sqlite_transient("checkpoint", &error, copy_saved))?;
    if busy != 0 {
        return Err(transient(
            TransientCause::WalReturned,
            copy_saved,
            "the checkpoint was held back by another connection",
        ));
    }
    let user_version: i32 = conn
        .query_row("PRAGMA user_version", [], |row| row.get(0))
        .map_err(|error| sqlite_transient("user_version", &error, copy_saved))?;
    conn.close()
        .map_err(|(_, error)| sqlite_transient("close", &error, copy_saved))?;
    if sidecars_present(database).map_err(|error| io_transient("sidecars", &error, copy_saved))? {
        return Err(transient(
            TransientCause::WalReturned,
            copy_saved,
            "a -wal or -shm is still beside the file after its checkpoint",
        ));
    }
    Ok(user_version)
}

/// Step 3's result.
#[derive(Debug, Clone)]
pub(super) struct SafetyCopy {
    pub(super) user_version: i32,
    pub(super) raw_sha256: String,
    pub(super) zip_name: String,
    pub(super) zip_sha256: String,
    pub(super) proof: Option<CopyProof>,
}

pub(super) enum CopyError {
    Permanent(Permanent),
    Transient(Transient),
}

/// Whether `file` is provably a truncated copy of `source`: shorter, and every byte it has is
/// the source's prefix. Only that shape may be restarted as the pre-atomic copy's partial output.
pub(super) fn is_truncated_copy_of(file: &Path, source: &Path) -> bool {
    let (Ok(file_len), Ok(source_len)) = (
        std::fs::metadata(file).map(|metadata| metadata.len()),
        std::fs::metadata(source).map(|metadata| metadata.len()),
    ) else {
        return false;
    };
    if file_len >= source_len {
        return false;
    }
    let (Ok(mut left), Ok(mut right)) = (std::fs::File::open(file), std::fs::File::open(source))
    else {
        return false;
    };
    let mut left_buf = [0_u8; 8192];
    let mut right_buf = [0_u8; 8192];
    loop {
        let read = match left.read(&mut left_buf) {
            Ok(0) => return true,
            Ok(read) => read,
            Err(_) => return false,
        };
        if right.read_exact(&mut right_buf[..read]).is_err() {
            return false;
        }
        if left_buf[..read] != right_buf[..read] {
            return false;
        }
    }
}

/// Step 3 (PLAN §A.3.2, M2): checkpoint with a bare connection, record the version, hash the raw file, and keep one
/// zip per raw file: an existing `…-<sha16>.zip` whose entry is this file is reused once re-checked; otherwise the
/// bytes are written as the single top-level `bir_data.db` of a `.partial`, fsynced, renamed without replacing, the
/// folder fsynced, and read back.
pub(super) fn raw_safety_copy(
    layout: &Layout,
    room: &ClaimRoom,
    legacy: &Path,
) -> Result<SafetyCopy, CopyError> {
    match crate::db::database_file_kind(legacy) {
        Ok(crate::db::DatabaseFileKind::Other) => {
            return Err(CopyError::Permanent(Permanent {
                reason: PermanentReason::NotPlainSqlite,
                detail: "the legacy file is not a plain SQLite database".into(),
            }));
        }
        Ok(_) => {}
        Err(error) => {
            tracing::warn!("legacy claim file kind not read: {error}");
            return Err(CopyError::Transient(transient(
                TransientCause::Io,
                false,
                "the legacy file could not be read",
            )));
        }
    }
    let user_version = checkpoint_and_close(legacy, false).map_err(CopyError::Transient)?;
    let supported = crate::db::current_schema_version().map_err(|error| {
        tracing::warn!("legacy claim schema version not read: {error}");
        CopyError::Transient(transient(
            TransientCause::Io,
            false,
            "the device cannot complete the file operation",
        ))
    })?;
    if user_version > supported {
        return Err(CopyError::Permanent(Permanent {
            reason: PermanentReason::NewerSchema,
            detail: format!("schema {user_version}, this build opens up to {supported}"),
        }));
    }
    let proof = copy_proof_of(legacy, false).map_err(CopyError::Transient)?;
    let io = |what: &str| {
        let what = what.to_owned();
        move |error: std::io::Error| CopyError::Transient(io_transient(&what, &error, false))
    };
    let raw_sha256 = sha256_file(legacy).map_err(io("hash"))?;
    // The copy belongs to the room from the moment it is written: never a
    // device-wide plaintext backup of one account's data.
    let backups = layout.room_dir(&room.room_id);
    let made_backups = !exists(&backups).map_err(io("backups"))?;
    std::fs::create_dir_all(&backups).map_err(io("backups"))?;
    if made_backups {
        crate::safe_fs::sync_dir(&layout.rooms_dir()).map_err(io("fsync"))?;
    }
    remove_partials(&backups);

    let short = &raw_sha256[..16];
    for existing in pre_rooms_zips_in(&backups) {
        // A zip file name, not a taxpayer name: the log line masks the TIN a
        // copied name may carry, and the scanner reads file_name as operational.
        let file_name = existing
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or_default();
        if file_name.ends_with(&format!("-{short}.zip"))
            && zip_entry_sha256(&existing).ok().as_deref() == Some(&*raw_sha256)
        {
            let zip_sha256 = sha256_file(&existing).map_err(io("zip hash"))?;
            tracing::info!(
                zip = %crate::logging::redact_secrets(file_name),
                "legacy claim: the safety copy of this file is already saved; reused"
            );
            return Ok(SafetyCopy {
                user_version,
                raw_sha256,
                zip_name: file_name.to_owned(),
                zip_sha256,
                proof: Some(proof.clone()),
            });
        }
    }

    let stamp = chrono::Utc::now().format("%Y%m%dT%H%M%S%3fZ");
    let zip_name = format!("{ZIP_PREFIX}{stamp}-{short}.zip");
    let final_path = backups.join(&zip_name);
    let partial = with_suffix(&final_path, ".partial");
    if let Some(error) = super::injected(super::Inject::Zip) {
        return Err(CopyError::Transient(io_transient("zip", &error, false)));
    }
    let account = crate::export::ArchiveAccount {
        origin: room.origin.clone(),
        user_id: room.user_id.clone(),
        // A practice account never reaches a claim.
        practice: false,
    };
    let entry_sha256 = write_zip(legacy, &partial, &account).map_err(|error| {
        let _ = std::fs::remove_file(&partial);
        CopyError::Transient(io_transient("zip", &error, false))
    })?;
    if entry_sha256 != raw_sha256 {
        let _ = std::fs::remove_file(&partial);
        return Err(CopyError::Transient(transient(
            TransientCause::FileChanged,
            false,
            "the legacy file changed while it was copied",
        )));
    }
    crate::safe_fs::rename_no_replace(&partial, &final_path).map_err(|error| {
        let _ = std::fs::remove_file(&partial);
        CopyError::Transient(io_transient("zip rename", &error, false))
    })?;
    crate::safe_fs::sync_dir(&backups).map_err(io("fsync"))?;
    cut(Cut::AfterZipWritten);
    // Read back: the entry is the raw file.
    let read_back = zip_entry_sha256(&final_path).map_err(io("zip read-back"))?;
    if read_back != raw_sha256 {
        return Err(CopyError::Transient(transient(
            TransientCause::Io,
            false,
            "the safety copy did not read back as the file",
        )));
    }
    let zip_sha256 = sha256_file(&final_path).map_err(io("zip hash"))?;
    Ok(SafetyCopy {
        user_version,
        raw_sha256,
        zip_name,
        zip_sha256,
        proof: Some(proof),
    })
}

/// Write `database` as the single top-level `bir_data.db` of a zip at `out` (the format the previous version's
/// Settings › Import restores), fsync it, and answer the entry's SHA-256.
fn write_zip(
    database: &Path,
    out: &Path,
    account: &crate::export::ArchiveAccount,
) -> std::io::Result<String> {
    let size = std::fs::metadata(database)?.len();
    let file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(out)?;
    let mut zip = zip::ZipWriter::new(file);
    // Stored keeps the safety copy fast even for a large legacy file in an unoptimized build:
    // deflating one can take minutes, while the copy is the step that must finish before a kill.
    let options = zip::write::SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Stored)
        .large_file(size >= u64::from(u32::MAX) / 2);
    zip.start_file(ROOM_DB_FILE, options)
        .map_err(std::io::Error::other)?;
    let mut reader = HashReader {
        inner: std::fs::File::open(database)?,
        hash: Sha256::new(),
    };
    std::io::copy(&mut reader, &mut zip)?;
    zip.start_file("account.json", options)
        .map_err(std::io::Error::other)?;
    let account_json = serde_json::to_vec_pretty(account).map_err(std::io::Error::other)?;
    zip.write_all(&account_json)?;
    let file = zip.finish().map_err(std::io::Error::other)?;
    file.sync_all()?;
    Ok(hex::encode(reader.hash.finalize()))
}

/// The SHA-256 of the zip's one entry, `bir_data.db`. A zip with any other entry is refused.
pub(super) fn zip_entry_sha256(zip_path: &Path) -> std::io::Result<String> {
    let mut archive =
        zip::ZipArchive::new(std::fs::File::open(zip_path)?).map_err(std::io::Error::other)?;
    let names = (0..archive.len())
        .filter_map(|index| {
            archive
                .by_index(index)
                .ok()
                .map(|entry| entry.name().to_owned())
        })
        .collect::<Vec<_>>();
    let expected_len = if names.iter().any(|name| name == "account.json") {
        2
    } else {
        1
    };
    if names.len() != expected_len
        || !names.iter().any(|name| name == ROOM_DB_FILE)
        || names
            .iter()
            .any(|name| name != ROOM_DB_FILE && name != "account.json")
    {
        return Err(std::io::Error::other(
            "the safety copy has an unexpected entry",
        ));
    }
    let mut entry = archive
        .by_name(ROOM_DB_FILE)
        .map_err(std::io::Error::other)?;
    let mut hash = Sha256::new();
    std::io::copy(&mut entry, &mut HashWriter(&mut hash))?;
    Ok(hex::encode(hash.finalize()))
}

/// The pre-rooms zips in `backups`, by name.
pub(super) fn pre_rooms_zips_in(backups: &Path) -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir(backups) else {
        return Vec::new();
    };
    let mut zips: Vec<PathBuf> = entries
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| {
            path.file_name()
                .and_then(|name| name.to_str())
                .is_some_and(|name| name.starts_with(ZIP_PREFIX) && name.ends_with(".zip"))
        })
        .collect();
    zips.sort();
    zips
}

fn remove_partials(backups: &Path) {
    let Ok(entries) = std::fs::read_dir(backups) else {
        return;
    };
    for path in entries.flatten().map(|entry| entry.path()) {
        if path
            .file_name()
            .and_then(|name| name.to_str())
            .is_some_and(|name| name.starts_with(ZIP_PREFIX) && name.ends_with(".zip.partial"))
            && let Err(error) = std::fs::remove_file(&path)
        {
            tracing::warn!(zip = %path.display(), "partial safety copy not removed: {error}");
        }
    }
}

/// The launch sweep: every probe copy under `scratch/`, and partial zips.
pub(super) fn sweep_scratch(layout: &Layout) {
    let scratch = layout.device_dir().join(SCRATCH_DIR);
    if let Ok(entries) = std::fs::read_dir(&scratch) {
        for path in entries.flatten().map(|entry| entry.path()) {
            let removed = if path.is_dir() {
                std::fs::remove_dir_all(&path)
            } else {
                std::fs::remove_file(&path)
            };
            if let Err(error) = removed {
                tracing::warn!(path = %path.display(), "scratch copy not swept: {error}");
            }
        }
    }
    remove_partials(&layout.backups_dir());
}

/// Whether the room file at `path` is pristine: schema only, with no row a person,
/// a sign-in, an inbox, a calendar, a job or a cache could lose. `schema_feature_gates`
/// is the migration's own schema mark, not room content; SQLite's internal tables are
/// likewise not content. Opened with no create; a file that cannot be read is never
/// empty, so it is never overwritten by the claim.
pub(super) fn room_is_empty(path: &Path) -> bool {
    let Ok(conn) = Connection::open_with_flags(
        path,
        OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    ) else {
        return false;
    };
    let _ = conn.busy_timeout(std::time::Duration::from_secs(2));
    let tables = (|| -> rusqlite::Result<Vec<String>> {
        let mut statement = conn.prepare(
            "SELECT name FROM sqlite_master
             WHERE type = 'table'
               AND name NOT LIKE 'sqlite\\_%' ESCAPE '\\'
               AND name != 'schema_feature_gates'
             ORDER BY name",
        )?;
        statement
            .query_map([], |row| row.get::<_, String>(0))?
            .collect()
    })();
    let Ok(tables) = tables else {
        return false;
    };
    for table in tables {
        // These two rows are this build's client-handoff schema bookkeeping. A locked
        // legacy target can write them before the person answers; they are not room
        // content and must not turn that pristine room into a merge offer. Every other
        // settings row remains content and protects the room exactly as B1 requires.
        let count_sql = if table == "settings" {
            format!(
                "SELECT count(*) FROM {} WHERE key NOT IN ('client_handoff', 'client_handoff_migrated')",
                quoted_table(&table)
            )
        } else {
            format!("SELECT count(*) FROM {}", quoted_table(&table))
        };
        let rows: Result<i64, _> = conn.query_row(&count_sql, [], |row| row.get(0));
        if !matches!(rows, Ok(0)) {
            return false;
        }
    }
    true
}

fn quoted_table(name: &str) -> String {
    format!("\"{}\"", name.replace('"', "\"\""))
}

/// Read the logical identity of a database: schema, table row counts and `user_version`.
/// Byte hashes cannot verify an online-backup copy because SQLite is free to lay the same
/// logical database out differently in the destination file.
fn copy_proof_from(conn: &Connection) -> rusqlite::Result<CopyProof> {
    let user_version: i32 = conn.query_row("PRAGMA user_version", [], |row| row.get(0))?;
    let objects = {
        let mut statement = conn.prepare(
            "SELECT type, name, tbl_name, sql FROM sqlite_master ORDER BY type, name, tbl_name",
        )?;
        statement
            .query_map([], |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, String>(2)?,
                    row.get::<_, Option<String>>(3)?,
                ))
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?
    };
    let mut schema = Sha256::new();
    let mut content = Sha256::new();
    let mut row_counts = std::collections::BTreeMap::new();
    for (kind, name, table, sql) in objects {
        for part in [
            Some(kind.as_str()),
            Some(name.as_str()),
            Some(table.as_str()),
            sql.as_deref(),
        ] {
            match part {
                Some(part) => {
                    schema.update((part.len() as u64).to_be_bytes());
                    schema.update(part.as_bytes());
                }
                None => schema.update([0xff]),
            }
        }
        if kind == "table" {
            let count: i64 = conn.query_row(
                &format!("SELECT count(*) FROM {}", quoted_table(&name)),
                [],
                |row| row.get(0),
            )?;
            row_counts.insert(name.clone(), count.max(0) as u64);
            hash_proof_part(&mut content, Some(name.as_bytes()));
            let mut statement = conn.prepare(&format!("SELECT * FROM {}", quoted_table(&name)))?;
            let columns = statement.column_count();
            let mut rows = statement.query([])?;
            let mut row_hashes = Vec::new();
            while let Some(row) = rows.next()? {
                let mut row_hash = Sha256::new();
                row_hash.update((columns as u64).to_be_bytes());
                for column in 0..columns {
                    hash_proof_value(&mut row_hash, row.get_ref(column)?);
                }
                row_hashes.push(row_hash.finalize().to_vec());
            }
            // Row order is storage order, not logical content. Sorting the row hashes keeps
            // the proof stable when VACUUM or a different insertion history lays the same rows out differently.
            row_hashes.sort();
            for row_hash in row_hashes {
                content.update(row_hash);
            }
        }
    }
    Ok(CopyProof {
        user_version,
        schema_sha256: hex::encode(schema.finalize()),
        row_counts,
        content_sha256: hex::encode(content.finalize()),
    })
}

fn hash_proof_part(hash: &mut Sha256, part: Option<&[u8]>) {
    match part {
        Some(part) => {
            hash.update((part.len() as u64).to_be_bytes());
            hash.update(part);
        }
        None => hash.update([0xff]),
    }
}

fn hash_proof_value(hash: &mut Sha256, value: ValueRef<'_>) {
    match value {
        ValueRef::Null => hash.update([0]),
        ValueRef::Integer(value) => {
            hash.update([1]);
            hash.update(value.to_be_bytes());
        }
        ValueRef::Real(value) => {
            hash.update([2]);
            hash.update(value.to_bits().to_be_bytes());
        }
        ValueRef::Text(value) => {
            hash.update([3]);
            hash_proof_part(hash, Some(value));
        }
        ValueRef::Blob(value) => {
            hash.update([4]);
            hash_proof_part(hash, Some(value));
        }
    }
}

/// The logical proof of `database`, read through a fresh connection.
pub(super) fn copy_proof_of(database: &Path, copy_saved: bool) -> Result<CopyProof, Transient> {
    let conn = Connection::open_with_flags(
        database,
        OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )
    .map_err(|error| sqlite_transient("copy proof open", &error, copy_saved))?;
    copy_proof_from(&conn).map_err(|error| sqlite_transient("copy proof read", &error, copy_saved))
}

#[cfg(test)]
thread_local! {
    static INTEGRITY_CHECKS_FOR_TEST: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

#[cfg(test)]
pub(crate) fn reset_integrity_checks_for_test() {
    INTEGRITY_CHECKS_FOR_TEST.with(|count| count.set(0));
}

#[cfg(test)]
pub(crate) fn integrity_checks_for_test() -> usize {
    INTEGRITY_CHECKS_FOR_TEST.with(|count| count.get())
}

/// SQLite's full integrity check. The test counter makes its cost explicit: a move may need
/// it once, while the credential probe must not pay it on every start.
pub(super) fn integrity_check(conn: &Connection) -> rusqlite::Result<Vec<String>> {
    #[cfg(test)]
    INTEGRITY_CHECKS_FOR_TEST.with(|count| count.set(count.get() + 1));
    let mut statement = conn.prepare("PRAGMA integrity_check")?;
    statement
        .query_map([], |row| row.get::<_, String>(0))?
        .collect()
}

/// Whether `database` is intact and exactly the logical copy `expected` describes.
/// A missing, damaged or differently shaped database is simply not the copy.
pub(super) fn logical_copy_matches(database: &Path, expected: &CopyProof) -> bool {
    (|| -> rusqlite::Result<bool> {
        let conn = Connection::open_with_flags(
            database,
            OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_NO_MUTEX,
        )?;
        let integrity = integrity_check(&conn)?;
        if integrity != ["ok"] {
            return Ok(false);
        }
        Ok(expected.matches(&copy_proof_from(&conn)?))
    })()
    .unwrap_or(false)
}

/// The final copy gate after the backup. Damage isolated to SQLite's derived indexes is
/// repaired in the copy: `quick_check` passing means integrity's failure is in index/table
/// consistency rather than the table pages, and a successful `REINDEX` rebuilds those indexes
/// from the rows. The full check itself is not repeated; the schema and row-count proof is.
pub(super) fn logical_copy_matches_after_backup(database: &Path, expected: &CopyProof) -> bool {
    (|| -> rusqlite::Result<bool> {
        let conn = Connection::open_with_flags(
            database,
            OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_NO_MUTEX,
        )?;
        let integrity = integrity_check(&conn)?;
        if integrity != ["ok"] {
            let quick: String = conn.query_row("PRAGMA quick_check", [], |row| row.get(0))?;
            if quick != "ok" || conn.execute_batch("REINDEX").is_err() {
                return Ok(false);
            }
        }
        Ok(expected.matches(&copy_proof_from(&conn)?))
    })()
    .unwrap_or(false)
}

/// A page-size-normalised scratch copy of the legacy source. Kept until the backup is
/// done; a crash leaves it under `scratch/`, where the launch sweep removes it.
struct NormalizedSource {
    dir: PathBuf,
    file: PathBuf,
}

impl Drop for NormalizedSource {
    fn drop(&mut self) {
        if let Err(error) = std::fs::remove_dir_all(&self.dir)
            && error.kind() != std::io::ErrorKind::NotFound
        {
            tracing::warn!(path = %self.dir.display(), "page-size scratch copy not removed: {error}");
        }
    }
}

fn page_size_of(database: &Path, copy_saved: bool) -> Result<i64, Transient> {
    let conn = Connection::open_with_flags(
        database,
        OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )
    .map_err(|error| sqlite_transient("page size open", &error, copy_saved))?;
    conn.query_row("PRAGMA page_size", [], |row| row.get(0))
        .map_err(|error| sqlite_transient("page size read", &error, copy_saved))
}

/// SQLite cannot change the page size of a WAL destination during a backup: an
/// existing 4096-byte room in WAL mode answers SQLITE_READONLY forever for a
/// non-4096 legacy file. `VACUUM INTO` rewrites only a scratch copy at the room's
/// page size; the legacy file itself is never modified, and the copy is proved to
/// be the same logical database before it becomes the backup source.
fn normalized_backup_source(
    layout: &Layout,
    legacy: &Path,
    room_file: &Path,
    room_exists: bool,
    proof: &CopyProof,
) -> Result<Option<NormalizedSource>, Transient> {
    if !room_exists {
        return Ok(None);
    }
    let source_page_size = page_size_of(legacy, true)?;
    let room_page_size = page_size_of(room_file, true)?;
    if source_page_size == room_page_size {
        return Ok(None);
    }
    let stamp = chrono::Utc::now().format("%Y%m%dT%H%M%S%3fZ");
    let dir = layout
        .device_dir()
        .join(SCRATCH_DIR)
        .join(format!("page-size-{stamp}-{}", std::process::id()));
    std::fs::create_dir_all(&dir)
        .map_err(|error| io_transient("page-size scratch", &error, true))?;
    let file = dir.join(ROOM_DB_FILE);
    let source = Connection::open_with_flags(
        legacy,
        OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )
    .map_err(|error| sqlite_transient("page-size source open", &error, true))?;
    source
        .busy_timeout(std::time::Duration::from_secs(2))
        .map_err(|error| sqlite_transient("page-size source busy timeout", &error, true))?;
    source
        .pragma_update(None, "page_size", room_page_size)
        .map_err(|error| sqlite_transient("page-size source pragma", &error, true))?;
    let file_text = file.to_string_lossy().into_owned();
    source
        .execute("VACUUM INTO ?1", [file_text])
        .map_err(|error| sqlite_transient("page-size copy", &error, true))?;
    drop(source);
    let normalized_proof = copy_proof_of(&file, true)?;
    if normalized_proof != *proof {
        return Err(transient(
            TransientCause::FileChanged,
            true,
            "the page-size copy is not the legacy database",
        ));
    }
    Ok(Some(NormalizedSource { dir, file }))
}

/// Copy `from` logically into `to` through SQLite's online backup, with fresh connections for
/// both sides. The destination is overwritten inside SQLite's own transaction, so a crash can
/// leave only the destination's previous database or the complete copy — never a torn mixture.
fn online_backup(from: &Path, to: &Path) -> Result<(), Transient> {
    let source = Connection::open_with_flags(
        from,
        OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )
    .map_err(|error| sqlite_transient("backup source open", &error, true))?;
    source
        .busy_timeout(std::time::Duration::from_secs(2))
        .map_err(|error| sqlite_transient("backup source busy timeout", &error, true))?;
    let mut destination = Connection::open_with_flags(
        to,
        OpenFlags::SQLITE_OPEN_READ_WRITE
            | OpenFlags::SQLITE_OPEN_CREATE
            | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )
    .map_err(|error| sqlite_transient("backup destination open", &error, true))?;
    destination
        .busy_timeout(std::time::Duration::from_secs(2))
        .map_err(|error| sqlite_transient("backup destination busy timeout", &error, true))?;
    let backup = rusqlite::backup::Backup::new(&source, &mut destination)
        .map_err(|error| sqlite_transient("backup start", &error, true))?;
    let started = std::time::Instant::now();
    loop {
        match backup
            .step(128)
            .map_err(|error| sqlite_transient("backup copy", &error, true))?
        {
            rusqlite::backup::StepResult::Done => break,
            rusqlite::backup::StepResult::More => {
                if started.elapsed() >= backup_time_limit() {
                    return Err(transient(
                        TransientCause::WalReturned,
                        true,
                        "the room database copy did not finish within its deadline",
                    ));
                }
            }
            rusqlite::backup::StepResult::Busy | rusqlite::backup::StepResult::Locked => {
                if started.elapsed() > backup_busy_limit() {
                    return Err(transient(
                        TransientCause::WalReturned,
                        true,
                        "the room database is being written by another connection",
                    ));
                }
            }
            other => {
                tracing::warn!(?other, "unknown SQLite backup step");
                return Err(transient(
                    TransientCause::Io,
                    true,
                    "the room database cannot be used",
                ));
            }
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    Ok(())
}

/// Park a partial copy this claim itself left at the room path. The caller must already have
/// proved its shape (a byte prefix of the legacy file); it is copy output, never room data, and
/// it is preserved under a partial name rather than deleted.
pub(super) fn park_partial_room_copy(
    room_file: &Path,
    room_dir: &Path,
) -> std::io::Result<PathBuf> {
    let stamp = chrono::Utc::now().format("%Y%m%dT%H%M%S%3fZ");
    let parked = room_dir.join(format!("bir_data.partial-{stamp}.db"));
    crate::safe_fs::rename_no_replace(room_file, &parked)?;
    crate::safe_fs::sync_dir(room_dir)?;
    Ok(parked)
}

/// Rename the proven legacy file into the claiming account's room. Nothing is deleted:
/// after this point `bir_data.db` is absent, while the original bytes remain under the aside name.
/// The room is the only plaintext place they may stay: no device-wide copy of one account's data.
pub(super) fn rename_legacy_aside(
    legacy: &Path,
    device_dir: &Path,
    aside_dir: &Path,
) -> Result<String, Transient> {
    #[cfg(any(test, feature = "test-support"))]
    if let Some((dir, parked, release)) = super::LINK_FINISH_PAUSE_FOR_TEST
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .clone()
        && dir == device_dir
    {
        parked.wait();
        release.wait();
    }
    let stamp = chrono::Utc::now().format("%Y%m%dT%H%M%S%3fZ");
    let name = format!("bir_data.migrated-{stamp}.db");
    match crate::safe_fs::rename_no_replace(legacy, &aside_dir.join(&name)) {
        Ok(()) => {}
        Err(error) if cfg!(windows) && matches!(error.raw_os_error(), Some(32) | Some(5)) => {
            // Windows: SQLite opens its files without FILE_SHARE_DELETE, so a live holder — another
            // program, or a connection the test keeps — makes renaming the original aside impossible
            // for anyone. The move's proof is already durable in the room and the zip, so nothing is
            // lost by leaving the original where it is: the move record governs its reappearance, and
            // `finish_deferred_aside` sets it inside the claiming room once the holder lets go.
            tracing::warn!(file = %legacy.display(), "legacy file held open; the aside finishes when it is released: {error}");
            return Ok(String::new());
        }
        Err(error) => return Err(io_transient("legacy aside", &error, true)),
    }
    crate::safe_fs::sync_dir(aside_dir).map_err(|error| io_transient("fsync", &error, true))?;
    crate::safe_fs::sync_dir(device_dir).map_err(|error| io_transient("fsync", &error, true))?;
    Ok(name)
}

/// Set a move-finished legacy file aside inside the claiming room when its original rename fell to
/// the Windows fallback above: the bytes are still exactly the move record's, so the data is provably
/// preserved in the room and the zip and renaming it now loses nothing. Best-effort — a holder still
/// open means the next start tries again; any other outcome leaves the file for the record to govern.
pub(super) fn finish_deferred_aside(
    legacy: &Path,
    device_dir: &Path,
    aside_dir: &Path,
) -> Option<String> {
    let stamp = chrono::Utc::now().format("%Y%m%dT%H%M%S%3fZ");
    let name = format!("bir_data.migrated-{stamp}.db");
    if crate::safe_fs::rename_no_replace(legacy, &aside_dir.join(&name)).is_ok() {
        let _ = crate::safe_fs::sync_dir(aside_dir);
        let _ = crate::safe_fs::sync_dir(device_dir);
        Some(name)
    } else {
        None
    }
}

/// Rows the direct move carries into the room, counted in the units the migration result line
/// reports. Taxpayer rows back their profiles rather than counting as separate imported items.
pub(super) fn moved_item_count(path: &Path) -> u32 {
    const ITEM_TABLES: [&str; 5] = [
        "profiles",
        "form_drafts",
        "submissions",
        "submission_receipts",
        "legacy_filed_returns",
    ];
    let Ok(db) = crate::db::Database::open(path) else {
        return 0;
    };
    let mut total = 0_u32;
    for table in ITEM_TABLES {
        let count: Result<i64, _> =
            db.conn
                .query_row(&format!("SELECT count(*) FROM \"{table}\""), [], |row| {
                    row.get(0)
                });
        total = total.saturating_add(count.unwrap_or(0).max(0) as u32);
    }
    total
}

/// Step 4 (PLAN §A.3.2): the zip re-checked, the room folder made, and the legacy database
/// copied logically into the room through SQLite's online backup. The copy is proved logically
/// (backup completion, destination integrity check, schema, row counts and row content) before the legacy file
/// is renamed aside. The room file itself is never renamed or replaced: a session holding it open
/// underneath the legacy-unlock page keeps the same file and sees the copied schema through SQLite.
/// Answers the name the proven legacy file was set aside under.
pub(super) fn move_into_room(
    layout: &Layout,
    legacy: &Path,
    room: &RoomId,
    copy: &SafetyCopy,
    partial_copy_may_exist: bool,
    mark_verified: &mut dyn FnMut() -> Result<(), Transient>,
) -> Result<(String, crate::db::OwnerLock), Transient> {
    let io = |what: &'static str| move |error: std::io::Error| io_transient(what, &error, true);
    let rooms = layout.rooms_dir();
    let made_rooms = !exists(&rooms).map_err(io("rooms"))?;
    let room_dir = layout.room_dir(room);
    std::fs::create_dir_all(&room_dir).map_err(io("room folder"))?;
    if made_rooms {
        crate::safe_fs::sync_dir(layout.device_dir()).map_err(io("fsync"))?;
    }
    crate::safe_fs::sync_dir(&rooms).map_err(io("fsync"))?;
    let room_file = layout.room_database(room);
    let room_owner_lock = match crate::db::hold_owner_lock(&room_file) {
        Ok(lock) => lock,
        Err(_error) => {
            return Err(transient(
                TransientCause::OwnerLockHeld,
                true,
                "the room database is open elsewhere",
            ));
        }
    };
    cut(Cut::AfterRoomDir);

    // M1: the zip is there and is the one checked.
    let zip = room_dir.join(&copy.zip_name);
    match sha256_file(&zip) {
        Ok(hash) if hash == copy.zip_sha256 => {}
        Ok(_) | Err(_) => {
            return Err(transient(
                TransientCause::FileChanged,
                false,
                "the safety copy is missing or changed since it was checked",
            ));
        }
    }

    // The online backup is safe on a live source, but the file still has to be the one step 3
    // copied: its logical proof must be unchanged before any byte is written into the room.
    let proof = copy_proof_of(legacy, true)?;
    if copy
        .proof
        .as_ref()
        .is_some_and(|before| !before.matches(&proof))
    {
        return Err(transient(
            TransientCause::FileChanged,
            true,
            "the legacy file changed after its safety copy",
        ));
    }

    let mut room_exists = exists(&room_file).map_err(io("room file"))?;
    let copied_already = room_exists && logical_copy_matches(&room_file, &proof);
    if room_exists && !copied_already && !room_is_empty(&room_file) {
        if !partial_copy_may_exist && !is_truncated_copy_of(&room_file, legacy) {
            return Err(transient(
                TransientCause::RoomFileTaken,
                true,
                "a room file with data is already where the legacy file would go",
            ));
        }
        // A real kill in the online-backup window leaves SQLite output that is not a byte prefix
        // of the source (much of it can still be in the room WAL). The durable Copied step is what
        // marks it as this claim's copy output, never pre-claim room data. Park it, never delete it.
        park_partial_room_copy(&room_file, &room_dir)
            .map_err(|error| io_transient("partial room aside", &error, true))?;
        room_exists = false;
    }

    if let Some(error) = super::injected(super::Inject::Link) {
        return Err(io_transient("copy", &error, true));
    }
    let normalized = if copied_already {
        None
    } else {
        normalized_backup_source(layout, legacy, &room_file, room_exists, &proof)?
    };
    if !copied_already {
        let source = normalized
            .as_ref()
            .map(|copy| copy.file.as_path())
            .unwrap_or(legacy);
        online_backup(source, &room_file)?;
    }
    crate::safe_fs::sync_dir(&room_dir).map_err(io("fsync"))?;
    cut(Cut::AfterLink);

    // Logical verification is the copy gate: SQLite reported the backup complete, the copied
    // database passes integrity_check, and its schema plus every table's row count is the source's.
    // Only after all three does the original file leave the old path, and it is renamed aside —
    // never deleted.
    if !logical_copy_matches_after_backup(&room_file, &proof) {
        return Err(transient(
            TransientCause::FileChanged,
            true,
            "the online backup did not verify as the legacy database",
        ));
    }
    // The proof is settled in the durable record before the original leaves its
    // path. A crash in the rename window therefore resumes as already-verified;
    // nothing later proves the live room again.
    mark_verified()?;
    let aside = rename_legacy_aside(legacy, layout.device_dir(), &room_dir)?;
    cut(Cut::AfterUnlink);

    move_safety_files(layout, &room_dir);
    cut(Cut::AfterSafetyFiles);
    Ok((aside, room_owner_lock))
}

/// Move the `bir_data.safety-*.db` import safety copies beside the legacy file into the room folder, the same way:
/// never replacing. One that cannot be moved stays where it is, and is logged.
pub(super) fn move_safety_files(layout: &Layout, room_dir: &Path) {
    let Ok(entries) = std::fs::read_dir(layout.device_dir()) else {
        return;
    };
    let mut moved = false;
    for path in entries.flatten().map(|entry| entry.path()) {
        let Some(name) = path
            .file_name()
            .and_then(|name| name.to_str())
            .map(str::to_owned)
        else {
            continue;
        };
        if !(name.starts_with("bir_data.safety-") && name.ends_with(".db")) {
            continue;
        }
        let target = room_dir.join(&name);
        let result = match crate::safe_fs::link_no_replace(&path, &target) {
            Ok(Placed::Linked) => std::fs::remove_file(&path),
            Ok(Placed::Renamed) => Ok(()),
            Err(error)
                if error.kind() == std::io::ErrorKind::AlreadyExists
                    && crate::safe_fs::file_id(&path).ok()
                        == crate::safe_fs::file_id(&target).ok() =>
            {
                // Linked by a run that was cut before its unlink.
                std::fs::remove_file(&path)
            }
            Err(error) => Err(error),
        };
        match result {
            Ok(()) => moved = true,
            Err(error) => {
                tracing::warn!(file = %crate::logging::redact_secrets(path.file_name().and_then(|part| part.to_str()).unwrap_or_default()), "safety copy not moved into the room: {error}")
            }
        }
    }
    if moved {
        for dir in [room_dir, layout.device_dir()] {
            if let Err(error) = crate::safe_fs::sync_dir(dir) {
                tracing::warn!(folder = %dir.display(), "fsync after the safety copies: {error}");
            }
        }
    }
}

#[cfg(any(test, debug_assertions))]
static FAIL_NEXT_OFFER_RENAME: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);

/// Test seam, debug builds only: the next offered-file rename answers as a sharing/AV failure.
#[cfg(any(test, debug_assertions))]
#[doc(hidden)]
pub fn fail_next_offer_rename_for_test() {
    FAIL_NEXT_OFFER_RENAME.store(true, std::sync::atomic::Ordering::SeqCst);
}

#[cfg(any(test, debug_assertions))]
static CUT_AFTER_IMPORTING_MARK: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);

/// Test seam, debug builds only: the next offer answers as though the process was cut immediately
/// after its `importing` mark and before the import could commit.
#[cfg(any(test, debug_assertions))]
#[doc(hidden)]
pub fn cut_next_offer_after_importing_mark_for_test() {
    CUT_AFTER_IMPORTING_MARK.store(true, std::sync::atomic::Ordering::SeqCst);
}

/// §A.3.6 Add: the whole-profile export imported into `room`, then the legacy file renamed aside.
/// The consumption record is content-keyed, so the same file is never imported twice.
fn database_main_file(room: &crate::db::Database) -> Result<Option<PathBuf>, rusqlite::Error> {
    let mut statement = room.conn.prepare("PRAGMA database_list")?;
    let mut rows = statement.query([])?;
    while let Some(row) = rows.next()? {
        let name: String = row.get(1)?;
        if name == "main" {
            let file: String = row.get(2)?;
            return Ok((!file.is_empty()).then_some(PathBuf::from(file)));
        }
    }
    Ok(None)
}

fn room_is_the_claim_room(
    layout: &Layout,
    room: &crate::db::Database,
    claim_room: &ClaimRoom,
) -> Result<bool, Transient> {
    let opened = database_main_file(room)
        .map_err(|error| sqlite_transient("database list", &error, false))?;
    let expected = layout.room_database(&claim_room.room_id);
    Ok(opened.is_some_and(|opened| {
        match (
            crate::safe_fs::file_id(&expected),
            crate::safe_fs::file_id(&opened),
        ) {
            (Ok(expected), Ok(opened)) => expected == opened,
            _ => false,
        }
    }))
}

pub(super) fn add_offered(
    claim: &super::LegacyClaim,
    room: &crate::db::Database,
    claim_room: &ClaimRoom,
    probed: Option<FileId>,
) -> Result<Added, Failure> {
    let layout = &claim.layout;
    let legacy = layout.legacy_database();
    let fail = |transient: Transient| Failure::Transient(transient);
    if !room_is_the_claim_room(layout, room, claim_room).map_err(fail)? {
        return Err(fail(transient(
            TransientCause::FileChanged,
            false,
            "the verified older data belongs to another account",
        )));
    }
    if crate::safe_fs::file_id(&legacy).ok() != probed || probed.is_none() {
        return Err(fail(transient(
            TransientCause::FileChanged,
            false,
            "the file offered is not the one probed",
        )));
    }
    checkpoint_and_close(&legacy, false).map_err(fail)?;
    let stamp = chrono::Utc::now().format("%Y%m%dT%H%M%S%3fZ");
    let scratch = layout
        .device_dir()
        .join(SCRATCH_DIR)
        .join(format!("offer-{stamp}-{}", std::process::id()));
    let io =
        |what: &'static str| move |error: std::io::Error| fail(io_transient(what, &error, false));
    std::fs::create_dir_all(&scratch).map_err(io("scratch"))?;
    let result = (|| -> Result<Added, Failure> {
        let copy = scratch.join(ROOM_DB_FILE);
        std::fs::copy(&legacy, &copy).map_err(io("copy"))?;
        // The mark keys these exact bytes. Opening the copy may migrate it, so hash before the open.
        let content_sha256 = sha256_file(&copy).map_err(io("hash"))?;
        let source = crate::db::Database::open(&copy).map_err(|error| {
            Failure::Permanent(Permanent {
                reason: PermanentReason::CannotOpen,
                detail: error.to_string(),
            })
        })?;
        let profiles = source
            .list_profiles()
            .map_err(|error| {
                tracing::warn!("offered profiles not read: {error}");
                fail(transient(
                    TransientCause::Io,
                    false,
                    "the offered data could not be read",
                ))
            })?
            .len();
        let archive = scratch.join("profiles.zip");
        crate::export::export_all_profiles_data(&source, &archive).map_err(|error| {
            tracing::warn!("offered profiles not exported: {error}");
            fail(transient(
                TransientCause::Io,
                false,
                "the offered data could not be exported",
            ))
        })?;
        drop(source);
        let probed = probed.expect("the identity was checked above");
        let mut imported = false;
        let mut counts = crate::import::ImportCounts::default();
        match claim
            .offer_consumption_match(&claim_room.room_id, &content_sha256)
            .map_err(super::store_failure)?
        {
            OfferConsumptionMatch::OtherRoom => {
                return Err(fail(transient(
                    TransientCause::FileChanged,
                    false,
                    "the file offered was already added to another account's room",
                )));
            }
            OfferConsumptionMatch::Own(OfferConsumptionState::Imported) => {}
            OfferConsumptionMatch::None
            | OfferConsumptionMatch::Own(OfferConsumptionState::Importing) => {
                claim
                    .write_offer_consumption(
                        &claim_room.room_id,
                        &content_sha256,
                        OfferConsumptionState::Importing,
                    )
                    .map_err(super::store_failure)?;
                #[cfg(any(test, debug_assertions))]
                if CUT_AFTER_IMPORTING_MARK.swap(false, std::sync::atomic::Ordering::SeqCst) {
                    return Err(fail(transient(
                        TransientCause::Io,
                        false,
                        "injected offer-import cut after the importing mark",
                    )));
                }
                counts = crate::import::import_profile_data(room, &archive).map_err(|error| {
                    tracing::warn!("offered profiles not imported: {error}");
                    fail(transient(
                        TransientCause::Io,
                        false,
                        "the offered data could not be imported",
                    ))
                })?;
                claim
                    .write_offer_consumption(
                        &claim_room.room_id,
                        &content_sha256,
                        OfferConsumptionState::Imported,
                    )
                    .map_err(super::store_failure)?;
                imported = true;
            }
        }

        // B2b: the consumed offer leaves a real claim record. Even when the rename is refused, a
        // later sign-in can see which room the file belongs to; the content mark is what stops the
        // offer for every other room.
        let mut record = claim
            .record()
            .map_err(super::store_failure)?
            .unwrap_or_default();
        record.room = Some(claim_room.room_id.as_str().to_owned());
        record.origin = Some(claim_room.origin.clone());
        record.user_id = Some(claim_room.user_id.clone());
        record.email = claim_room.email.clone();
        record.unlocked_by = record.unlocked_by.or(Some(UnlockedBy::NoLock));
        record.legacy_file = Some(probed);
        record.raw_sha256 = Some(content_sha256.clone());
        record.failure = None;
        record.step = Step::Done;
        record.done_at = Some(chrono::Utc::now().to_rfc3339());
        claim.write_record(&record).map_err(super::store_failure)?;

        let restored = counts.restored;
        let kept = counts.kept_newer;
        let skipped = counts.unmatched + counts.skipped_mid_send;
        // §A.3.6's result rule: only a completely consumed file goes aside. Anything
        // kept or skipped means the file still carries evidence the room did not take,
        // so it stays exactly where the person can inspect it.
        let set_aside = kept == 0 && skipped == 0;
        let offered = if set_aside {
            let offered = layout
                .device_dir()
                .join(format!("bir_data.offered-{stamp}.db"));
            #[cfg(any(test, debug_assertions))]
            if FAIL_NEXT_OFFER_RENAME.swap(false, std::sync::atomic::Ordering::SeqCst) {
                return Err(io("rename")(std::io::Error::other(
                    "injected offered-file rename failure",
                )));
            }
            crate::safe_fs::rename_no_replace(&legacy, &offered).map_err(io("rename"))?;
            crate::safe_fs::sync_dir(layout.device_dir()).map_err(io("fsync"))?;
            offered
        } else {
            legacy.clone()
        };
        tracing::info!(
            profiles,
            restored,
            kept,
            skipped,
            set_aside,
            "an older version's tax profiles were added to this account"
        );
        Ok(Added {
            profiles: if imported { profiles } else { 0 },
            restored,
            kept,
            skipped,
            offered_file: offered,
        })
    })();
    if let Err(error) = std::fs::remove_dir_all(&scratch) {
        tracing::warn!(folder = %scratch.display(), "offer scratch not removed (the next launch sweeps it): {error}");
    }
    result
}
